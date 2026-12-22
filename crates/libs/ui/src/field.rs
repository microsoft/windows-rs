use super::*;

/// Text transfer for cut, copy, and paste.
pub(crate) trait Clipboard {
    fn get(&self) -> Option<String>;
    /// Returns whether the clipboard holds the text.
    fn set(&self, text: &str) -> bool;
}

/// A process-local clipboard, used until a window provides the system clipboard.
impl Clipboard for RefCell<Option<String>> {
    fn get(&self) -> Option<String> {
        self.borrow().clone()
    }

    fn set(&self, text: &str) -> bool {
        *self.borrow_mut() = Some(text.to_string());
        true
    }
}

/// A change requested of a text field. Offsets are UTF-8 byte offsets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edit {
    Insert(String),
    Key {
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
    },
    /// Places the caret, or extends the selection to it. `upstream` keeps a caret at a line
    /// break at the end of the earlier line, and means a pointer hit the character before
    /// `offset`. A word or line unit selects the whole unit, and extending keeps the unit first
    /// selected.
    Point {
        offset: usize,
        upstream: bool,
        extend: bool,
        unit: Unit,
    },
    /// Replaces the IME composition. An empty string ends it.
    Compose {
        text: String,
        cursor: usize,
    },
    /// Inserts text committed by the IME and ends the composition.
    Commit(String),
    /// Replaces all of the text, as assistive technology sets a field's value.
    Replace(String),
    /// Replaces each range with `text` in one undo step, as the application requests.
    ReplaceRanges(Vec<Range<usize>>, String),
}

/// The result of applying an [`Edit`].
#[derive(Default)]
pub(crate) struct Outcome {
    /// The text changed and is reported to the application.
    pub changed: bool,
    /// The composition was committed locally, so the IME must discard its own.
    pub cancel_composition: bool,
    /// How far a page key moved the caret down, or up if negative, which the view containing
    /// the field scrolls by.
    pub paged: f32,
}

/// What a pointer press selects: one, two, and three clicks select a caret position, a word, and
/// a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Unit {
    #[default]
    Char,
    Word,
    Line,
}

impl Unit {
    pub fn from_clicks(clicks: u32) -> Self {
        match clicks {
            0 | 1 => Self::Char,
            2 => Self::Word,
            _ => Self::Line,
        }
    }
}

#[derive(Clone, Copy)]
enum Edited {
    Replaced,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Typing,
    Deleting,
}

/// A replacement of `removed` at `start` with `inserted`.
struct Change {
    start: usize,
    removed: String,
    inserted: String,
}

impl Change {
    /// The change from `from` to `to`, replacing only what differs between their common prefix
    /// and suffix.
    fn between(from: &Rope, to: &Rope) -> Self {
        let prefix = floor_boundary(from, from.common_prefix(to));
        let mut suffix = from
            .common_suffix(to)
            .min(from.len() - prefix)
            .min(to.len() - prefix);
        while !from.is_char_boundary(from.len() - suffix) {
            suffix -= 1;
        }
        Self {
            start: prefix,
            removed: from.slice(prefix..from.len() - suffix).into_owned(),
            inserted: to.slice(prefix..to.len() - suffix).into_owned(),
        }
    }

    fn inverse(&self) -> Self {
        Self {
            start: self.start,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
        }
    }
}

/// An undo step: its changes in the order they were made, and the selection to restore when the
/// step is undone or redone.
struct Step {
    changes: Vec<Change>,
    anchor: usize,
    caret: usize,
}

impl Step {
    /// Applies the changes to `text`, or with `undo`, reverses them.
    fn apply(&self, text: &mut Rope, undo: bool) {
        // Changes made from the end of the text, as by replacing many ranges, apply in one pass.
        let descending = (self.changes.windows(2))
            .all(|pair| pair[1].start + pair[1].removed.len() <= pair[0].start);
        if descending && self.changes.len() > 1 {
            let mut shift = 0isize;
            let edits = self.changes.iter().rev().map(|change| {
                if undo {
                    let start = change.start.wrapping_add_signed(shift);
                    shift += change.inserted.len() as isize - change.removed.len() as isize;
                    (start..start + change.inserted.len(), &*change.removed)
                } else {
                    let range = change.start..change.start + change.removed.len();
                    (range, &*change.inserted)
                }
            });
            *text = text.edit(edits);
            return;
        }
        if undo {
            for change in self.changes.iter().rev() {
                let range = change.start..change.start + change.inserted.len();
                *text = text.replace(range, &change.removed);
            }
        } else {
            for change in &self.changes {
                let range = change.start..change.start + change.removed.len();
                *text = text.replace(range, &change.inserted);
            }
        }
    }

    /// The length of `text` after undoing the step.
    fn undone_len(&self, text: &Rope) -> usize {
        let changes = self.changes.iter();
        changes.fold(text.len(), |len, change| {
            len + change.removed.len() - change.inserted.len()
        })
    }
}

/// A field's font and declared padding, resolved in the theme's [`Metrics`].
#[derive(Clone, Copy, PartialEq)]
struct FieldStyle {
    font: Font,
    padding_x: f32,
    padding_y: f32,
}

impl FieldStyle {
    fn of(metrics: &Metrics, chrome: &FieldChrome) -> Self {
        let padding = chrome.padding;
        Self {
            font: Font {
                family: chrome.font.unwrap_or(metrics.font_family),
                ..Font::of(metrics)
            },
            padding_x: metrics.resolve(padding.0),
            padding_y: metrics.resolve(padding.1),
        }
    }
}

pub(crate) struct Composition {
    pub text: String,
    /// Caret position within `text`.
    pub cursor: usize,
}

/// Editing state retained by a text field node. The declared value is authoritative: each edit
/// reports a new value and re-renders the view, and the next declaration replaces the buffer if
/// the application accepted something else.
pub(crate) struct FieldState {
    /// The text, shared with the displayed layout.
    pub text: Rope,
    pub anchor: usize,
    pub caret: usize,
    /// A caret at a soft line break is drawn at the end of the earlier line rather than the start
    /// of the next.
    pub upstream: bool,
    pub composition: Option<Composition>,
    pub placeholder: Text,
    /// The theme's font and the declared padding.
    style: FieldStyle,
    /// The declared styles, with corner radii resolved.
    pub styles: FieldStyles,
    /// The change between the styles painted in successive frames.
    pub fade: Cell<Fade>,
    /// The declared colors and fills for ranges of the text.
    pub runs: Option<RunBuilder>,
    pub on_change: Option<Callback<Rope>>,
    pub on_select: Option<Callback<TextSelection>>,
    /// The selection last reported to `on_select`.
    reported: TextSelection,
    /// Whether the field grows with its lines and accepts newlines.
    pub multiline: bool,
    /// Whether a multi-line field wraps its lines at `wrap`.
    pub wraps: bool,
    /// Whether the field displays a mask character for each character.
    pub password: bool,
    /// Horizontal distance the text is scrolled to keep the caret visible.
    pub scroll: f32,
    /// What snapshots for assistive technology reuse while the displayed layout is unchanged.
    pub access: RefCell<TextCache>,
    /// The width a multi-line field wraps at.
    wrap: f32,
    /// The horizontal position kept by consecutive vertical moves.
    column: Option<f32>,
    /// The word or line a press selected, which dragging extends from.
    unit_origin: Option<Range<usize>>,
    /// An edit was reported and its declaration has not been reconciled yet: a replacement
    /// recorded as the last undo step, or an undo or redo.
    edited: Option<Edited>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    group: Option<Group>,
    /// The last displayed layout, whose unchanged paragraphs the next one reuses.
    display: Option<Rc<Document>>,
    /// Whether `display` no longer matches the text, composition, or wrap width.
    stale: bool,
    /// The session last declared.
    session: Option<TextSession>,
    /// Whether the field holds its session's state.
    holds: bool,
    /// Whether [`release_sessions`] returned the field's own state, which it takes back if no
    /// earlier field takes it.
    resumes: bool,
    /// The offset for the enclosing scroll view, after adopting another session.
    pub restore: Option<ScrollOffset>,
    /// Changes when the field switches sessions, so the IME discards a composition.
    pub generation: u64,
}

/// The part of a field's state a [`TextSession`] keeps.
pub(crate) struct Editing {
    text: Rope,
    anchor: usize,
    caret: usize,
    upstream: bool,
    reported: TextSelection,
    scroll: f32,
    wrap: f32,
    column: Option<f32>,
    unit_origin: Option<Range<usize>>,
    edited: Option<Edited>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    group: Option<Group>,
    display: Option<Rc<Document>>,
    stale: bool,
    /// The offset of the enclosing scroll view when the state was released.
    outer: Option<ScrollOffset>,
    /// Whether `display` was laid out for a multi-line field.
    multiline: bool,
    /// Whether `display` was laid out masked.
    password: bool,
}

impl Default for Editing {
    fn default() -> Self {
        Self {
            text: Rope::default(),
            anchor: 0,
            caret: 0,
            upstream: false,
            reported: TextSelection::default(),
            scroll: 0.0,
            wrap: f32::INFINITY,
            column: None,
            unit_origin: None,
            edited: None,
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            display: None,
            stale: true,
            outer: None,
            multiline: false,
            password: false,
        }
    }
}

impl Drop for FieldState {
    fn drop(&mut self) {
        self.release(None);
    }
}

/// A grapheme cluster, the unit the caret moves over.
struct Cluster {
    range: Range<usize>,
    whitespace: bool,
}

impl Cluster {
    fn new(text: &Rope, range: Range<usize>) -> Self {
        let whitespace = text
            .char_after(range.start)
            .is_some_and(char::is_whitespace);
        Self { range, whitespace }
    }
}

/// The clusters of `text` ending at or before `offset`, a cluster boundary, nearest first.
fn clusters_before(text: &Rope, offset: usize) -> impl Iterator<Item = Cluster> + '_ {
    let mut boundaries = Vec::new().into_iter();
    let mut end = offset;
    std::iter::from_fn(move || {
        if boundaries.as_slice().is_empty() {
            let before = text.char_before(end)?;
            boundaries = text.graphemes(end - before.len_utf8()).into_iter();
        }
        let start = boundaries.rfind(|&boundary| boundary < end).unwrap();
        let cluster = Cluster::new(text, start..end);
        end = start;
        Some(cluster)
    })
}

/// The clusters of `text` starting at or after `offset`, a cluster boundary, nearest first.
fn clusters_after(text: &Rope, offset: usize) -> impl Iterator<Item = Cluster> + '_ {
    let mut boundaries = Vec::new().into_iter();
    let mut start = offset;
    std::iter::from_fn(move || {
        if boundaries.as_slice().is_empty() {
            text.char_after(start)?;
            boundaries = text.graphemes(start).into_iter();
        }
        let end = boundaries.find(|&boundary| boundary > start).unwrap();
        let cluster = Cluster::new(text, start..end);
        start = end;
        Some(cluster)
    })
}

pub(crate) fn floor_boundary(text: &Rope, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

pub(crate) fn floor_str_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

impl FieldState {
    pub fn new() -> Self {
        Self {
            text: Rope::default(),
            anchor: 0,
            caret: 0,
            upstream: false,
            composition: None,
            placeholder: Text::new(String::new(), Metrics::STANDARD.font_size),
            style: FieldStyle::of(&Metrics::STANDARD, &FieldChrome::default()),
            styles: FieldStyles::default(),
            fade: Cell::default(),
            runs: None,
            on_change: None,
            on_select: None,
            reported: TextSelection::default(),
            multiline: false,
            wraps: true,
            password: false,
            scroll: 0.0,
            access: RefCell::default(),
            wrap: f32::INFINITY,
            column: None,
            unit_origin: None,
            edited: None,
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            display: None,
            stale: true,
            session: None,
            holds: false,
            resumes: false,
            restore: None,
            generation: 0,
        }
    }

    /// Exchanges the state a session keeps with `editing`.
    fn swap_editing(&mut self, mut editing: Editing) -> Editing {
        let Self {
            text,
            anchor,
            caret,
            upstream,
            composition: _,
            placeholder: _,
            style: _,
            styles: _,
            fade: _,
            runs: _,
            on_change: _,
            on_select: _,
            reported,
            multiline: _,
            wraps: _,
            password: _,
            scroll,
            access: _,
            wrap,
            column,
            unit_origin,
            edited,
            undo,
            redo,
            group,
            display,
            stale,
            session: _,
            holds: _,
            resumes: _,
            restore: _,
            generation: _,
        } = self;
        let Editing {
            text: other_text,
            anchor: other_anchor,
            caret: other_caret,
            upstream: other_upstream,
            reported: other_reported,
            scroll: other_scroll,
            wrap: other_wrap,
            column: other_column,
            unit_origin: other_unit_origin,
            edited: other_edited,
            undo: other_undo,
            redo: other_redo,
            group: other_group,
            display: other_display,
            stale: other_stale,
            outer: _,
            multiline: _,
            password: _,
        } = &mut editing;
        std::mem::swap(text, other_text);
        std::mem::swap(anchor, other_anchor);
        std::mem::swap(caret, other_caret);
        std::mem::swap(upstream, other_upstream);
        std::mem::swap(reported, other_reported);
        std::mem::swap(scroll, other_scroll);
        std::mem::swap(wrap, other_wrap);
        std::mem::swap(column, other_column);
        std::mem::swap(unit_origin, other_unit_origin);
        std::mem::swap(edited, other_edited);
        std::mem::swap(undo, other_undo);
        std::mem::swap(redo, other_redo);
        std::mem::swap(group, other_group);
        std::mem::swap(display, other_display);
        std::mem::swap(stale, other_stale);
        editing
    }

    pub fn holds_session(&self, session: &TextSession) -> bool {
        self.holds && TextSession::same(self.session.as_ref(), Some(session))
    }

    /// Returns the state to the session the field holds, with the offset of the enclosing
    /// scroll view, leaving the field with an empty state.
    pub fn release(&mut self, outer: Option<ScrollOffset>) {
        if !self.holds {
            return;
        }
        self.holds = false;
        self.resumes = true;
        let session = self.session.clone().unwrap();
        let mut editing = self.swap_editing(Editing::default());
        editing.outer = outer;
        editing.multiline = self.multiline;
        editing.password = self.password;
        // The layout shows the composition, which stays with the field.
        editing.stale |= self.composition.is_some();
        let mut slot = session.0.borrow_mut();
        slot.saved = Some(Box::new(editing));
        slot.held = false;
    }

    /// Takes back the state [`release_sessions`] returned if the field was not declared since,
    /// as [`adopt`](Self::adopt) does when it is.
    pub fn reclaim(&mut self) {
        if self.resumes {
            self.adopt(self.session.clone(), self.multiline, self.password);
        }
    }

    /// Replaces the state a session keeps, discarding a composition, which belonged to the old
    /// state.
    fn replace_editing(&mut self, editing: Editing) {
        self.swap_editing(editing);
        self.composition = None;
        self.generation += 1;
    }

    /// Takes the declared session's state if no earlier field in this declaration holds it,
    /// after [`release_sessions`] returned it. A field resuming its own state keeps it as it
    /// was. One taking the state from elsewhere, by switching sessions or because the field
    /// that held it is gone, asks the enclosing scroll view for the offset it had; a field whose
    /// session another field holds starts empty, discarding its composition.
    fn adopt(&mut self, session: Option<TextSession>, multiline: bool, password: bool) {
        let resumes = std::mem::take(&mut self.resumes);
        let switched = !TextSession::same(self.session.as_ref(), session.as_ref());
        if switched {
            // A field in a list row still holds its previous session.
            self.release(None);
            self.resumes = false;
            self.session = session;
            self.replace_editing(Editing::default());
        }
        self.restore = None;
        if self.holds {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let mut slot = session.0.borrow_mut();
        if slot.held {
            drop(slot);
            if resumes && !switched {
                // An earlier field took the state this field returned.
                self.replace_editing(Editing::default());
            }
            return;
        }
        slot.held = true;
        let mut editing = slot
            .saved
            .take()
            .map_or_else(Editing::default, |saved| *saved);
        drop(slot);
        self.holds = true;
        if resumes && !switched {
            self.swap_editing(editing);
            return;
        }
        if editing.multiline != multiline || editing.password != password {
            editing.stale = true;
            editing.scroll = 0.0;
        }
        self.restore = Some(editing.outer.unwrap_or_default());
        self.replace_editing(editing);
        // The state is laid out for the declared mode.
        self.multiline = multiline;
        self.password = password;
    }

    /// Applies a declaration in a theme with `metrics`.
    pub fn declare(&mut self, data: TextFieldData, metrics: &Metrics) {
        let TextFieldData {
            value,
            placeholder,
            on_change,
            on_select,
            multiline,
            password,
            wrap,
            session,
            chrome,
            runs,
        } = data;
        self.adopt(session, multiline, password);
        let chrome = chrome.map_or_else(FieldChrome::default, |chrome| *chrome);
        // A document in another font is shaped again when it is displayed.
        self.style = FieldStyle::of(metrics, &chrome);
        self.styles = FieldStyles {
            styles: Styles {
                rest: chrome.rest,
                hover: chrome.hover,
                pressed: Style::new(),
                disabled: chrome.disabled,
                corner_radius: metrics.resolve(chrome.corner_radius),
            },
            focused: chrome.focused,
        };
        self.placeholder.update(
            placeholder,
            self.style.font.size,
            None,
            self.style.font.family,
            Flow::Line,
            Vec::new(),
        );
        self.runs = runs;
        self.on_change = on_change;
        self.on_select = on_select;
        if self.multiline != multiline || self.password != password {
            self.multiline = multiline;
            self.password = password;
            self.scroll = 0.0;
            self.stale = true;
            // A password field has no IME.
            if password {
                self.composition = None;
            }
        }
        self.wraps = wrap;

        if value != self.text {
            let mut rejected = None;
            match self.edited {
                // The application rejected the reported replacement, which leaves nothing to
                // undo and returns the selection to where it was.
                Some(Edited::Replaced)
                    if self.undo.last().is_some_and(|step| {
                        step.undone_len(&self.text) == value.len() && {
                            let mut undone = self.text.clone();
                            step.apply(&mut undone, true);
                            undone == value
                        }
                    }) =>
                {
                    rejected = self.undo.pop();
                }
                // The application changed the reported text. The last undo step ends at the
                // current text and the next redo step starts from it, so both take in the change.
                Some(_) => {
                    let change = Change::between(&self.text, &value);
                    if let Some(step) = self.redo.last_mut() {
                        step.changes.insert(0, change.inverse());
                    }
                    if let Some(step) = self.undo.last_mut() {
                        step.changes.push(change);
                    }
                }
                None => {
                    self.undo.clear();
                    self.redo.clear();
                }
            }
            self.group = None;
            self.upstream = false;
            self.column = None;
            if let Some(step) = rejected {
                self.step(&step, true);
            } else {
                self.text = value;
                self.anchor = floor_boundary(&self.text, self.anchor);
                self.caret = floor_boundary(&self.text, self.caret);
                self.stale = true;
            }
        }
        self.edited = None;
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// The text outside a composition as displayed, which masks each character of a password.
    pub fn display_text(&self) -> Rope {
        if self.password {
            mask(&self.text)
        } else {
            self.text.clone()
        }
    }

    /// How the displayed text maps to the text: the one place offsets cross between them.
    pub fn projection(&self) -> Projection {
        match &self.composition {
            Some(composition) => Projection::Composing {
                replaced: self.selection(),
                inserted: composition.text.len(),
                cursor: composition.cursor,
            },
            None if self.password => Projection::Masked(self.text.clone()),
            None => Projection::Plain,
        }
    }

    /// The text as displayed: the composition replaces the selection until it is committed. A
    /// document shaped in another theme or wrapping mode, as from a session, is shaped again.
    pub fn display(&mut self, text_system: &TextSystem) -> Rc<Document> {
        if !self.stale
            && let Some(document) = &self.display
            && document.font() == self.style.font
            && document.wraps() == (self.multiline && self.wraps)
        {
            return Rc::clone(document);
        }
        let (text, underline) = match &self.composition {
            Some(composition) => {
                let selection = self.selection();
                let text = self.text.replace(selection.clone(), &composition.text);
                let underline = selection.start..selection.start + composition.text.len();
                (text, Some(underline))
            }
            None => (self.display_text(), None),
        };
        let (wrap, width) = if self.multiline && self.wraps {
            (true, self.wrap)
        } else {
            (false, f32::INFINITY)
        };
        let document = Rc::new(Document::new(
            self.display
                .as_deref()
                .filter(|old| !self.password || !old.rtl()),
            text,
            underline,
            wrap,
            width,
            self.style.font,
            text_system,
        ));
        self.display = Some(Rc::clone(&document));
        self.stale = false;
        document
    }

    /// Shapes the displayed text and the placeholder, which paint, hit testing, and assistive
    /// technology read from layout.
    pub fn shape(&mut self, text_system: &TextSystem) {
        self.display(text_system);
        self.placeholder.line(text_system);
    }

    /// The displayed text as layout shaped it, or `None` if layout has not shaped the current
    /// text, as in a window without area.
    pub fn document(&self) -> Option<&Rc<Document>> {
        self.display.as_ref().filter(|_| !self.stale)
    }

    /// Whether the displayed text is still being measured, so its height is partly estimated.
    pub fn measuring(&self) -> bool {
        (self.display.as_ref()).is_some_and(|document| document.pending())
    }

    /// Measures more of the displayed text, if part of it is not measured yet.
    pub fn measure(&self) {
        if let Some(document) = &self.display {
            document.measure();
        }
    }

    /// The caret rectangle relative to the displayed line.
    pub fn caret_bounds(&mut self, text_system: &TextSystem) -> Rect {
        let document = self.display(text_system);
        self.caret_in(&document)
    }

    /// The caret rectangle relative to `document`, the displayed text.
    pub fn caret_in(&self, document: &Document) -> Rect {
        let upstream = self.upstream && self.composition.is_none();
        document.caret_at(self.projection().caret(self.caret), upstream)
    }

    /// The caret rectangle relative to the displayed text, and whether that text was still being
    /// measured: finding the caret can measure more of it, which changes the field's height.
    pub fn caret_query(&mut self, text_system: &TextSystem) -> (Rect, bool) {
        let measuring = self.display(text_system).pending();
        (self.caret_bounds(text_system), measuring)
    }

    /// The rectangle from the top of the first to the bottom of the last line holding `range` of
    /// the displayed text, and horizontally across an unwrapped selection, relative to that
    /// text, and whether it was still being measured: finding the lines can measure more of it,
    /// which changes the field's height.
    pub fn range_lines(
        &mut self,
        range: Range<Shown>,
        upstream: bool,
        text_system: &TextSystem,
    ) -> (Rect, bool) {
        let document = self.display(text_system);
        let measuring = document.pending();
        let range = document.floor(range.start)..document.floor(range.end);
        if range.is_empty() {
            return (document.caret_at(range.start, upstream), measuring);
        }
        let first = document.caret(range.start, false);
        // The trailing edge of the last character, so a range ending at a line break does not
        // reach the next line.
        let last = document.caret(document.floor(Shown::new(range.end.get() - 1)), true);
        let mut lines = Rect::new(
            first.left.min(last.left),
            first.top.min(last.top),
            first.right.max(last.right),
            first.bottom.max(last.bottom),
        );
        if self.multiline && !self.wraps {
            let (left, right) = document.span(range.start.get()..range.end.get());
            lines.left = lines.left.min(left);
            lines.right = lines.right.max(right);
        }
        (lines, measuring)
    }

    /// The window rectangle in a field placed at `bounds` that covers `lines` of its displayed
    /// text, as found by [`range_lines`](Self::range_lines). As for the caret, the padding shows
    /// the margins of the lines. The rectangle spans the field unless its lines do not wrap, so
    /// that only a field wider than its view scrolls horizontally to the range.
    pub fn lines_rect(&mut self, bounds: Rect, lines: Rect, text_system: &TextSystem) -> Rect {
        let rect = self.window_rect(bounds, lines, text_system);
        let (left, right) = if self.multiline && !self.wraps {
            (
                rect.left - self.style.padding_x,
                rect.right + self.style.padding_x,
            )
        } else {
            (bounds.left, bounds.right)
        };
        Rect::new(
            left,
            rect.top - self.style.padding_y,
            right,
            rect.bottom + self.style.padding_y,
        )
    }

    /// The window rectangle of `rect`, relative to the displayed text, in a field placed at
    /// `bounds`.
    pub fn window_rect(&mut self, bounds: Rect, rect: Rect, text_system: &TextSystem) -> Rect {
        let document = self.display(text_system);
        let origin = self.origin(bounds, &document);
        rect.offset(origin.x, origin.y)
    }

    /// The selection to report to `on_select` if it changed since it was last reported, which
    /// it then is, as a call to make outside the tree.
    pub fn report_selection(&mut self) -> Option<impl FnOnce() + 'static> {
        let selection = TextSelection {
            anchor: self.anchor,
            caret: self.caret,
        };
        if self.reported == selection {
            return None;
        }
        self.reported = selection;
        let callback = self.on_select.clone()?;
        Some(move || callback.call(selection))
    }

    /// The window position of the origin of `layout`, the displayed text, in a field placed at
    /// `bounds`.
    pub fn origin(&self, bounds: Rect, layout: &Document) -> Vector2 {
        let x = if layout.rtl() {
            bounds.right - self.style.padding_x + self.scroll
        } else {
            bounds.left + self.style.padding_x - self.scroll
        };
        if self.multiline {
            return Vector2::new(x, bounds.top + self.style.padding_y);
        }
        Vector2::new(x, bounds.top + (bounds.height() - layout.size().y) / 2.0)
    }

    /// The height of a multi-line field whose text wraps at `width`: its lines, but at least
    /// [`theme::AREA_LINES`], and its padding. A single-line field is its line and padding.
    pub fn height(&mut self, width: f32, text_system: &TextSystem) -> f32 {
        let padding = 2.0 * self.style.padding_y;
        if !self.multiline {
            return self.display(text_system).first_line_height() + padding;
        }
        self.set_wrap(width);
        let document = self.display(text_system);
        let first = document.first_line_height();
        let content = document.size().y;
        content.max(first * theme::AREA_LINES as f32) + padding
    }

    /// The width of the displayed text's widest measured line.
    pub fn content_width(&mut self, text_system: &TextSystem) -> f32 {
        self.display(text_system).size().x
    }

    /// The space between the field's edges and its text, horizontally and vertically.
    pub fn padding(&self) -> Vector2 {
        Vector2::new(self.style.padding_x, self.style.padding_y)
    }

    /// Sets the width a multi-line field wraps at, if it wraps.
    pub fn set_wrap(&mut self, width: f32) {
        let width = width.max(0.0);
        if self.wrap != width {
            self.wrap = width;
            if self.multiline && self.wraps {
                self.stale = true;
            }
        }
    }

    /// Scrolls horizontally so the caret is visible within `width`.
    pub fn reveal(&mut self, width: f32, text_system: &TextSystem) {
        let width = width.max(0.0);
        let caret = self.caret_bounds(text_system).left.abs();
        let content = self.display(text_system).size().x;
        self.scroll = self.scroll.min((content - width).max(0.0));
        if caret - self.scroll > width {
            self.scroll = caret - width;
        } else if caret < self.scroll {
            self.scroll = caret;
        }
    }

    /// The displayed caret.
    pub fn display_caret(&self) -> Shown {
        self.projection().caret(self.caret)
    }

    pub fn apply(
        &mut self,
        edit: Edit,
        clipboard: &dyn Clipboard,
        text_system: &TextSystem,
        page: f32,
    ) -> Outcome {
        let mut outcome = Outcome::default();

        match edit {
            Edit::Insert(text) => {
                if self.composition.is_none() {
                    self.replace(&text, Some(Group::Typing));
                    outcome.changed = true;
                }
            }
            Edit::Key { key, shift, ctrl } => {
                if self.composition.is_none() {
                    let before = self.caret_bounds(text_system).top;
                    outcome.changed = self.key(key, shift, ctrl, clipboard, text_system, page);
                    if matches!(key, VirtualKey::PageUp | VirtualKey::PageDown) {
                        outcome.paged = self.caret_bounds(text_system).top - before;
                    }
                }
            }
            Edit::Point {
                offset,
                upstream,
                extend,
                unit,
            } => {
                outcome = self.commit_composition();
                let offset = floor_boundary(&self.text, offset);
                if unit == Unit::Char {
                    self.place(offset, upstream, extend);
                } else {
                    let range = self.unit_range(offset, upstream, unit);
                    let origin = if extend {
                        self.unit_origin.clone().unwrap_or(self.anchor..self.anchor)
                    } else {
                        range.clone()
                    };
                    // The caret is on the side the pointer moved toward.
                    if range.start < origin.start {
                        self.place(origin.end, false, false);
                        self.place(range.start, false, true);
                    } else {
                        self.place(origin.start, false, false);
                        self.place(range.end.max(origin.end), false, true);
                    }
                    self.unit_origin = Some(origin);
                }
            }
            // A password field has no IME; see `Ui::text_input`.
            Edit::Compose { .. } if self.password => {}
            Edit::Compose { text, cursor } => {
                self.composition = (!text.is_empty()).then(|| Composition {
                    cursor: floor_str_boundary(&text, cursor),
                    text,
                });
                self.stale = true;
            }
            Edit::Replace(text) => {
                outcome = self.commit_composition();
                let text = self.accept(&text);
                if self.text != text {
                    self.group = None;
                    self.anchor = 0;
                    self.caret = self.text.len();
                    self.replace(&text, None);
                    outcome.changed = true;
                }
            }
            Edit::ReplaceRanges(ranges, text) => {
                outcome = self.commit_composition();
                outcome.changed |= self.replace_ranges(ranges, &self.accept(&text));
            }
            Edit::Commit(text) => {
                self.composition = None;
                self.stale = true;
                self.group = None;
                if !text.is_empty() {
                    self.replace(&text, None);
                    outcome.changed = true;
                }
            }
        }

        outcome
    }

    /// Drops a pending composition without committing it, returning whether there was one.
    pub fn discard_composition(&mut self) -> bool {
        self.stale |= self.composition.is_some();
        self.composition.take().is_some()
    }

    /// Commits a pending composition as typed text, for example when focus leaves the field.
    pub fn commit_composition(&mut self) -> Outcome {
        match self.composition.take() {
            Some(composition) => {
                self.group = None;
                self.replace(&composition.text, None);
                Outcome {
                    changed: true,
                    cancel_composition: true,
                    ..Outcome::default()
                }
            }
            None => Outcome::default(),
        }
    }

    /// Applies or undoes an undo step, restoring its selection.
    fn step(&mut self, step: &Step, undo: bool) {
        let mut text = self.text.clone();
        step.apply(&mut text, undo);
        self.text = text;
        self.anchor = step.anchor;
        self.caret = step.caret;
        self.upstream = false;
        self.column = None;
        self.unit_origin = None;
        self.stale = true;
    }

    /// The part of `text` the field takes as input, from paste or UI Automation: a text area
    /// normalizes CRLF and CR to `\n`, which Enter inserts, and a single-line field takes the
    /// first line.
    fn accept(&self, text: &str) -> String {
        if self.multiline {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.split(['\r', '\n'])
                .next()
                .unwrap_or_default()
                .to_string()
        }
    }

    /// Replaces the selection, coalescing consecutive edits of the same group into one undo step.
    fn replace(&mut self, text: &str, group: Option<Group>) {
        if group.is_none() || self.group != group {
            self.undo.push(Step {
                changes: Vec::new(),
                anchor: self.anchor,
                caret: self.caret,
            });
        }
        self.redo.clear();
        self.group = group;

        let selection = self.selection();
        let changes = &mut self.undo.last_mut().unwrap().changes;
        match changes.last_mut() {
            // Typing extends the previous insertion.
            Some(last)
                if selection.is_empty() && last.start + last.inserted.len() == selection.start =>
            {
                last.inserted.push_str(text);
            }
            _ => changes.push(Change {
                start: selection.start,
                removed: self.text.slice(selection.clone()).into_owned(),
                inserted: text.to_string(),
            }),
        }
        // The displayed layout shares the text, so the edit makes a new one rather than copying it
        // and then moving the rest of it.
        let edited = self.text.replace(selection.clone(), text);
        self.text = edited;
        self.caret = selection.start + text.len();
        self.anchor = self.caret;
        self.upstream = false;
        self.column = None;
        self.unit_origin = None;
        self.stale = true;
        self.edited = Some(Edited::Replaced);
    }

    /// Replaces the ranges that are in order, do not overlap, and end within the text, rounded
    /// down to character boundaries, as one undo step, leaving the caret after the last
    /// replacement. Returns whether the text changed.
    fn replace_ranges(&mut self, ranges: Vec<Range<usize>>, text: &str) -> bool {
        let mut kept: Vec<Range<usize>> = Vec::new();
        for range in ranges {
            let range =
                floor_boundary(&self.text, range.start)..floor_boundary(&self.text, range.end);
            if range.start <= range.end && kept.last().is_none_or(|last| last.end <= range.start) {
                kept.push(range);
            }
        }
        let changes: Vec<Change> = kept
            .iter()
            .rev()
            .filter(|range| self.text.slice((*range).clone()) != text)
            .map(|range| Change {
                start: range.start,
                removed: self.text.slice(range.clone()).into_owned(),
                inserted: text.to_string(),
            })
            .collect();
        if changes.is_empty() {
            return false;
        }
        let edited = (self.text).edit(changes.iter().rev().map(|change| {
            let range = change.start..change.start + change.removed.len();
            (range, &*change.inserted)
        }));
        // The last replacement in the text is the first change, made from the end.
        let first = &changes[0];
        let shift: isize = changes[1..]
            .iter()
            .map(|change| change.inserted.len() as isize - change.removed.len() as isize)
            .sum();
        let caret = (first.start + first.inserted.len()).wrapping_add_signed(shift);
        self.undo.push(Step {
            changes,
            anchor: self.anchor,
            caret: self.caret,
        });
        self.redo.clear();
        self.group = None;
        self.text = edited;
        self.caret = caret;
        self.anchor = caret;
        self.upstream = false;
        self.column = None;
        self.unit_origin = None;
        self.stale = true;
        self.edited = Some(Edited::Replaced);
        true
    }

    /// The start of the cluster before the caret, or with `word`, of the word before it,
    /// skipping whitespace.
    fn previous(&self, word: bool) -> usize {
        let (text, projection) = (self.display_text(), self.projection());
        let mut clusters = clusters_before(&text, projection.show(self.caret).get()).peekable();
        let offset = if word {
            while clusters.next_if(|cluster| cluster.whitespace).is_some() {}
            let mut start = clusters.next().map(|cluster| cluster.range.start);
            while let Some(previous) = clusters.next_if(|cluster| !cluster.whitespace) {
                start = Some(previous.range.start);
            }
            start
        } else {
            clusters.next().map(|cluster| cluster.range.start)
        };
        offset.map_or(0, |offset| projection.committed(Shown::new(offset)))
    }

    /// The end of the cluster after the caret, or with `word`, the start of the word after the
    /// one holding it.
    fn next(&self, word: bool) -> usize {
        let (text, projection) = (self.display_text(), self.projection());
        let mut clusters = clusters_after(&text, projection.show(self.caret).get()).peekable();
        let offset = if word {
            while clusters.next_if(|cluster| !cluster.whitespace).is_some() {}
            while clusters.next_if(|cluster| cluster.whitespace).is_some() {}
            clusters.peek().map(|cluster| cluster.range.start)
        } else {
            clusters.next().map(|cluster| cluster.range.end)
        };
        offset.map_or(self.text.len(), |offset| {
            projection.committed(Shown::new(offset))
        })
    }

    fn move_to(&mut self, offset: usize, extend: bool) {
        self.place(offset, false, extend);
    }

    fn place(&mut self, offset: usize, upstream: bool, extend: bool) {
        self.caret = offset;
        self.upstream = upstream;
        if !extend {
            self.anchor = offset;
        }
        self.column = None;
        self.unit_origin = None;
        self.group = None;
    }

    /// The word or line holding the character at `offset`, or before it if `upstream`. A word
    /// is a run of whitespace or non-whitespace clusters, as for Ctrl+Left and Ctrl+Right. A
    /// line runs between newlines and excludes them.
    fn unit_range(&self, offset: usize, upstream: bool, unit: Unit) -> Range<usize> {
        // A password field is one word, so its words are not revealed.
        if self.password {
            return 0..self.text.len();
        }
        let text = &self.text;
        if unit == Unit::Line {
            let start = text.rfind(offset, is_newline).map_or(0, |index| {
                index + text.char_after(index).unwrap().len_utf8()
            });
            let end = text.find(offset, is_newline).unwrap_or(text.len());
            return start..end;
        }
        let newline =
            |cluster: &Cluster| text.char_after(cluster.range.start).is_some_and(is_newline);
        let after = clusters_after(text, offset).next();
        let before = clusters_before(text, offset).next();
        // Past the end of a line, the character before the newline is the nearest.
        let cluster = match (after, before) {
            (Some(after), _) if !upstream && !newline(&after) => after,
            (_, Some(before)) if !newline(&before) => before,
            _ => return offset..offset,
        };
        let same = |other: &Cluster| other.whitespace == cluster.whitespace && !newline(other);
        let start = clusters_before(text, cluster.range.start)
            .take_while(same)
            .last()
            .map_or(cluster.range.start, |cluster| cluster.range.start);
        let end = clusters_after(text, cluster.range.end)
            .take_while(same)
            .last()
            .map_or(cluster.range.end, |cluster| cluster.range.end);
        start..end
    }

    /// The displayed layout and the line holding the caret.
    fn caret_line(&mut self, text_system: &TextSystem) -> (Rc<Document>, LineIndex) {
        let caret = self.caret_bounds(text_system);
        let middle = (caret.top + caret.bottom) / 2.0;
        let document = self.display(text_system);
        let index = document.line_at(middle);
        (document, index)
    }

    /// The start or end of the line holding the caret. The end of a line that wraps without a
    /// newline is upstream of the break.
    fn line_edge(&mut self, end: bool, text_system: &TextSystem) -> (usize, bool) {
        let (document, index) = self.caret_line(text_system);
        let (offset, upstream) = document.line_edge(index, end);
        (self.projection().committed(offset), upstream)
    }

    /// Moves the caret distance down, or up if negative, keeping its horizontal position
    /// across consecutive vertical moves. Moving past the first or last line moves to the start
    /// or end of the text.
    fn vertical(&mut self, distance: f32, extend: bool, text_system: &TextSystem) {
        let caret = self.caret_bounds(text_system);
        let column = self.column.unwrap_or(caret.left);
        let document = self.display(text_system);
        let y = (caret.top + caret.bottom) / 2.0 + distance;
        let (offset, upstream) = if y < 0.0 {
            (0, false)
        } else if y >= document.size().y {
            (self.text.len(), false)
        } else {
            let (offset, upstream) = document.hit(Vector2::new(column, y));
            (self.projection().committed(offset), upstream)
        };
        self.place(offset, upstream, extend);
        self.column = Some(column);
    }

    /// Whether the field handles a key itself, rather than leaving it to bindings and the
    /// built-in keys. Keys without Ctrl type text, so the field keeps them other than those that
    /// move focus or close, and the vertical keys and Enter of a single-line field.
    pub fn uses(&self, key: VirtualKey, ctrl: bool) -> bool {
        match key {
            VirtualKey::Tab | VirtualKey::Escape => false,
            VirtualKey::Left
            | VirtualKey::Right
            | VirtualKey::Home
            | VirtualKey::End
            | VirtualKey::Backspace
            | VirtualKey::Delete => true,
            VirtualKey::Up | VirtualKey::Down | VirtualKey::PageUp | VirtualKey::PageDown => {
                self.multiline
            }
            // Ctrl+Enter is left for bindings, such as submitting a multi-line field.
            VirtualKey::Enter => self.multiline && !ctrl,
            VirtualKey::Letter(letter) if ctrl => b"ACVXYZ".contains(&letter),
            VirtualKey::Function(_) | VirtualKey::Modifier | VirtualKey::Other => false,
            _ => !ctrl,
        }
    }

    /// Applies a key. Returns `true` if the text changed.
    fn key(
        &mut self,
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        clipboard: &dyn Clipboard,
        text_system: &TextSystem,
        page: f32,
    ) -> bool {
        let selection = self.selection();

        match key {
            VirtualKey::Left | VirtualKey::Right => {
                let forward = (key == VirtualKey::Right) != self.display(text_system).rtl();
                let offset = if !selection.is_empty() && !shift && !ctrl {
                    if forward {
                        selection.end
                    } else {
                        selection.start
                    }
                } else if forward {
                    self.next(ctrl)
                } else {
                    self.previous(ctrl)
                };
                self.move_to(offset, shift);
            }
            VirtualKey::Home if ctrl => self.move_to(0, shift),
            VirtualKey::End if ctrl => self.move_to(self.text.len(), shift),
            VirtualKey::Home | VirtualKey::End => {
                let (offset, upstream) = self.line_edge(key == VirtualKey::End, text_system);
                let column = self.column;
                self.place(offset, upstream, shift);
                // Home and End do not change the column that vertical moves return to.
                self.column = column;
            }
            VirtualKey::Up | VirtualKey::Down if self.multiline => {
                let (document, index) = self.caret_line(text_system);
                let caret = self.caret_bounds(text_system);
                let middle = (caret.top + caret.bottom) / 2.0;
                let target = if key == VirtualKey::Up {
                    document.previous_line(index)
                } else {
                    document.next_line(index)
                };
                let distance = match target.map(|index| document.line(index)) {
                    Some(line) => line.top + line.height / 2.0 - middle,
                    None if key == VirtualKey::Up => f32::NEG_INFINITY,
                    None => f32::INFINITY,
                };
                self.vertical(distance, shift, text_system);
            }
            VirtualKey::PageUp if self.multiline => self.vertical(-page, shift, text_system),
            VirtualKey::PageDown if self.multiline => self.vertical(page, shift, text_system),
            VirtualKey::Enter if self.multiline => {
                self.replace("\n", Some(Group::Typing));
                return true;
            }
            VirtualKey::Backspace | VirtualKey::Delete => {
                if selection.is_empty() {
                    let offset = if key == VirtualKey::Backspace {
                        self.previous(ctrl)
                    } else {
                        self.next(ctrl)
                    };
                    if offset == self.caret {
                        return false;
                    }
                    self.anchor = offset;
                }
                self.replace("", Some(Group::Deleting));
                return true;
            }
            VirtualKey::Letter(letter) if ctrl => match letter {
                b'A' => {
                    self.move_to(0, false);
                    self.move_to(self.text.len(), true);
                }
                b'C' | b'X' if !selection.is_empty() && !self.password => {
                    // Cut keeps the text if it could not be placed on the clipboard.
                    if clipboard.set(&self.text.slice(selection)) && letter == b'X' {
                        self.replace("", None);
                        return true;
                    }
                }
                b'V' => {
                    if let Some(text) = clipboard.get() {
                        self.replace(&self.accept(&text), None);
                        return true;
                    }
                }
                b'Z' | b'Y' => {
                    let undo = letter == b'Z';
                    let from = if undo { &mut self.undo } else { &mut self.redo };
                    if let Some(mut step) = from.pop() {
                        let selection = (self.anchor, self.caret);
                        self.step(&step, undo);
                        (step.anchor, step.caret) = selection;
                        let to = if undo { &mut self.redo } else { &mut self.undo };
                        to.push(step);
                        self.group = None;
                        self.edited = Some(Edited::History);
                        return true;
                    }
                }
                _ => {}
            },
            _ => {}
        }

        false
    }
}
