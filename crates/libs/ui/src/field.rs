use super::*;

/// Text transfer for cut, copy, and paste.
pub(crate) trait Clipboard {
    fn get(&self) -> Option<String>;
    fn set(&self, text: &str);
}

/// A process-local clipboard, used until a window provides the system clipboard.
impl Clipboard for RefCell<Option<String>> {
    fn get(&self) -> Option<String> {
        self.borrow().clone()
    }

    fn set(&self, text: &str) {
        *self.borrow_mut() = Some(text.to_string());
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Typing,
    Deleting,
}

struct Snapshot {
    text: String,
    anchor: usize,
    caret: usize,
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
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
    /// A caret at a soft line break is drawn at the end of the earlier line rather than the start
    /// of the next.
    pub upstream: bool,
    pub composition: Option<Composition>,
    pub placeholder: Text,
    pub on_change: Option<Callback<String>>,
    /// Whether the field wraps, grows with its lines, and accepts newlines.
    pub multiline: bool,
    /// Horizontal distance the text is scrolled to keep the caret visible.
    pub scroll: f32,
    /// The layout drawn by the last paint, for hit testing once the frame is submitted.
    pub painted: Option<Rc<TextLine>>,
    /// The width a multi-line field wraps at.
    wrap: f32,
    /// The horizontal position kept by consecutive vertical moves.
    column: Option<f32>,
    /// The word or line a press selected, which dragging extends from.
    unit_origin: Option<Range<usize>>,
    /// An edit was reported and its declaration has not been reconciled yet.
    edited: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    group: Option<Group>,
    display: Option<Rc<TextLine>>,
}

fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn is_newline(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// The caret rectangle at an offset of a layout. A caret at the end of the text, or `upstream`
/// of a soft line break, follows the character before it.
fn caret_rect(line: &TextLine, offset: usize, upstream: bool) -> Rect {
    let text = line.text();
    match text[..offset].chars().next_back() {
        Some(previous) if (upstream || offset == text.len()) && !is_newline(previous) => {
            line.caret(offset - previous.len_utf8(), true)
        }
        _ => line.caret(offset, false),
    }
}

impl FieldState {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            anchor: 0,
            caret: 0,
            upstream: false,
            composition: None,
            placeholder: Text::new(String::new(), theme::BODY_SIZE),
            on_change: None,
            multiline: false,
            scroll: 0.0,
            painted: None,
            wrap: f32::INFINITY,
            column: None,
            unit_origin: None,
            edited: false,
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            display: None,
        }
    }

    /// Applies a declaration.
    pub fn declare(
        &mut self,
        value: String,
        placeholder: String,
        on_change: Option<Callback<String>>,
        multiline: bool,
    ) {
        self.placeholder
            .update(placeholder, theme::BODY_SIZE, None, Flow::Line, Vec::new());
        self.on_change = on_change;
        if self.multiline != multiline {
            self.multiline = multiline;
            self.scroll = 0.0;
            self.display = None;
        }

        if value != self.text {
            let mut rejected = None;
            if self.edited {
                // The application normalized or rejected the reported edit. A rejected edit
                // leaves nothing to undo and returns the selection to where it was.
                if self
                    .undo
                    .last()
                    .is_some_and(|snapshot| snapshot.text == value)
                {
                    rejected = self.undo.pop();
                }
            } else {
                self.undo.clear();
                self.redo.clear();
            }
            self.group = None;
            self.upstream = false;
            self.column = None;
            if let Some(snapshot) = rejected {
                self.restore(snapshot);
            } else {
                self.text = value;
                self.anchor = floor_boundary(&self.text, self.anchor);
                self.caret = floor_boundary(&self.text, self.caret);
                self.display = None;
            }
        }
        self.edited = false;
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// The text as displayed: the composition replaces the selection until it is committed.
    pub fn display(&mut self, text_system: &TextSystem) -> Rc<TextLine> {
        if let Some(line) = &self.display {
            return Rc::clone(line);
        }
        let mut shape = Shape::line(theme::FONT_FAMILY, theme::BODY_SIZE);
        if self.multiline {
            shape.wrap = true;
            shape.width = self.wrap;
        }
        let line = match &self.composition {
            Some(composition) => {
                let selection = self.selection();
                let text = format!(
                    "{}{}{}",
                    &self.text[..selection.start],
                    composition.text,
                    &self.text[selection.end..]
                );
                let underline = selection.start..selection.start + composition.text.len();
                let runs = [Run {
                    range: underline,
                    underline: true,
                    ..Run::default()
                }];
                text_system.shape(&text, &shape, &runs)
            }
            None => text_system.shape(&self.text, &shape, &[]),
        };
        let line = Rc::new(line);
        self.display = Some(Rc::clone(&line));
        line
    }

    /// The caret rectangle relative to the displayed line.
    pub fn caret_bounds(&mut self, text_system: &TextSystem) -> Rect {
        let line = self.display(text_system);
        let upstream = self.upstream && self.composition.is_none();
        caret_rect(&line, self.display_caret(), upstream)
    }

    /// The window position of the origin of `layout`, the displayed text, in a field placed at
    /// `bounds`.
    pub fn origin(&self, bounds: Rect, layout: &TextLine) -> Vector2 {
        if self.multiline {
            return Vector2::new(
                bounds.left + theme::FIELD_PADDING_X,
                bounds.top + theme::FIELD_PADDING_Y,
            );
        }
        Vector2::new(
            bounds.left + theme::FIELD_PADDING_X - self.scroll,
            bounds.top + (bounds.height() - layout.size().y) / 2.0,
        )
    }

    /// The height of a multi-line field whose text wraps at `width`: its lines, but at least
    /// [`theme::AREA_LINES`], and its padding.
    pub fn height(&mut self, width: f32, text_system: &TextSystem) -> f32 {
        self.set_wrap(width);
        let lines = self.display(text_system).lines();
        let first = lines.first().map_or(0.0, |line| line.height);
        let content = lines.last().map_or(0.0, |line| line.top + line.height);
        content.max(first * theme::AREA_LINES as f32) + 2.0 * theme::FIELD_PADDING_Y
    }

    /// Sets the width a multi-line field wraps at.
    pub fn set_wrap(&mut self, width: f32) {
        let width = width.max(0.0);
        if self.wrap != width {
            self.wrap = width;
            if self.multiline {
                self.display = None;
            }
        }
    }

    /// Scrolls horizontally so the caret is visible within `width`.
    pub fn reveal(&mut self, width: f32, text_system: &TextSystem) {
        let width = width.max(0.0);
        let caret = self.caret_bounds(text_system).left;
        let content = self.display(text_system).size().x;
        self.scroll = self.scroll.min((content - width).max(0.0));
        if caret - self.scroll > width {
            self.scroll = caret - width;
        } else if caret < self.scroll {
            self.scroll = caret;
        }
    }

    /// The caret offset within the displayed text.
    pub fn display_caret(&self) -> usize {
        match &self.composition {
            Some(composition) => self.selection().start + composition.cursor,
            None => self.caret,
        }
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
                    let range = self.unit_range(offset, upstream, unit, text_system);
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
            Edit::Compose { text, cursor } => {
                self.composition = (!text.is_empty()).then(|| Composition {
                    cursor: floor_boundary(&text, cursor),
                    text,
                });
                self.display = None;
            }
            Edit::Commit(text) => {
                self.composition = None;
                self.display = None;
                self.group = None;
                if !text.is_empty() {
                    self.replace(&text, None);
                    outcome.changed = true;
                }
            }
        }

        outcome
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

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            anchor: self.anchor,
            caret: self.caret,
        }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.anchor = snapshot.anchor;
        self.caret = snapshot.caret;
        self.upstream = false;
        self.column = None;
        self.unit_origin = None;
        self.display = None;
    }

    /// Replaces the selection, coalescing consecutive edits of the same group into one undo step.
    fn replace(&mut self, text: &str, group: Option<Group>) {
        if group.is_none() || self.group != group {
            self.undo.push(self.snapshot());
        }
        self.redo.clear();
        self.group = group;

        let selection = self.selection();
        self.text.replace_range(selection.clone(), text);
        self.caret = selection.start + text.len();
        self.anchor = self.caret;
        self.upstream = false;
        self.column = None;
        self.unit_origin = None;
        self.display = None;
        self.edited = true;
    }

    fn previous(&mut self, word: bool, text_system: &TextSystem) -> usize {
        let clusters = self.display(text_system).clusters();
        let mut index = clusters
            .iter()
            .rposition(|cluster| cluster.range.start < self.caret);
        if word {
            while let Some(i) = index
                && clusters[i].whitespace
            {
                index = i.checked_sub(1);
            }
            while let Some(i) = index
                && i > 0
                && !clusters[i - 1].whitespace
            {
                index = Some(i - 1);
            }
        }
        index.map_or(0, |i| clusters[i].range.start)
    }

    fn next(&mut self, word: bool, text_system: &TextSystem) -> usize {
        let clusters = self.display(text_system).clusters();
        let Some(mut index) = clusters
            .iter()
            .position(|cluster| cluster.range.end > self.caret)
        else {
            return self.text.len();
        };
        if word {
            while index < clusters.len() && !clusters[index].whitespace {
                index += 1;
            }
            while index < clusters.len() && clusters[index].whitespace {
                index += 1;
            }
            return clusters
                .get(index)
                .map_or(self.text.len(), |cluster| cluster.range.start);
        }
        clusters[index].range.end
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
    fn unit_range(
        &mut self,
        offset: usize,
        upstream: bool,
        unit: Unit,
        text_system: &TextSystem,
    ) -> Range<usize> {
        let text = &self.text;
        if unit == Unit::Line {
            let start = text[..offset]
                .char_indices()
                .rfind(|(_, ch)| is_newline(*ch))
                .map_or(0, |(index, ch)| index + ch.len_utf8());
            let end = text[offset..]
                .find(is_newline)
                .map_or(text.len(), |index| offset + index);
            return start..end;
        }
        let clusters = self.display(text_system).clusters();
        let text = &self.text;
        let newline = |index: usize| text[clusters[index].range.clone()].starts_with(is_newline);
        let after = clusters
            .iter()
            .position(|cluster| cluster.range.start == offset);
        let before = clusters
            .iter()
            .position(|cluster| cluster.range.end == offset);
        // Past the end of a line, the character before the newline is the nearest.
        let index = match (after, before) {
            (Some(after), _) if !upstream && !newline(after) => after,
            (_, Some(before)) if !newline(before) => before,
            _ => return offset..offset,
        };
        let whitespace = clusters[index].whitespace;
        let same = |index: usize| clusters[index].whitespace == whitespace && !newline(index);
        let mut start = index;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        let mut end = index;
        while end + 1 < clusters.len() && same(end + 1) {
            end += 1;
        }
        clusters[start].range.start..clusters[end].range.end
    }

    /// The displayed lines and the index of the one holding the caret.
    fn caret_line(&mut self, text_system: &TextSystem) -> (Vec<LineBox>, usize) {
        let caret = self.caret_bounds(text_system);
        let middle = (caret.top + caret.bottom) / 2.0;
        let lines = self.display(text_system).lines();
        let index = lines
            .iter()
            .position(|line| middle < line.top + line.height)
            .unwrap_or(lines.len().saturating_sub(1));
        (lines, index)
    }

    /// The start or end of the line holding the caret. The end of a line that wraps without a
    /// newline is upstream of the break.
    fn line_edge(&mut self, end: bool, text_system: &TextSystem) -> (usize, bool) {
        let (lines, index) = self.caret_line(text_system);
        let Some(line) = lines.get(index) else {
            return (0, false);
        };
        if !end {
            (line.range.start, false)
        } else if line.newline > 0 {
            (line.range.end - line.newline, false)
        } else if index + 1 == lines.len() {
            (self.text.len(), false)
        } else {
            (line.range.end, true)
        }
    }

    /// Moves the caret distance down, or up if negative, keeping its horizontal position
    /// across consecutive vertical moves. Moving past the first or last line moves to the start
    /// or end of the text.
    fn vertical(&mut self, distance: f32, extend: bool, text_system: &TextSystem) {
        let caret = self.caret_bounds(text_system);
        let column = self.column.unwrap_or(caret.left);
        let line = self.display(text_system);
        let y = (caret.top + caret.bottom) / 2.0 + distance;
        let content = line
            .lines()
            .last()
            .map_or(0.0, |last| last.top + last.height);
        let (offset, upstream) = if y < 0.0 {
            (0, false)
        } else if y >= content {
            (self.text.len(), false)
        } else {
            line.hit(Vector2::new(column, y))
        };
        self.place(offset, upstream, extend);
        self.column = Some(column);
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
            VirtualKey::Left => {
                let offset = if selection.is_empty() || shift || ctrl {
                    self.previous(ctrl, text_system)
                } else {
                    selection.start
                };
                self.move_to(offset, shift);
            }
            VirtualKey::Right => {
                let offset = if selection.is_empty() || shift || ctrl {
                    self.next(ctrl, text_system)
                } else {
                    selection.end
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
                let (lines, index) = self.caret_line(text_system);
                let caret = self.caret_bounds(text_system);
                let middle = (caret.top + caret.bottom) / 2.0;
                let target = if key == VirtualKey::Up {
                    index.checked_sub(1).and_then(|index| lines.get(index))
                } else {
                    lines.get(index + 1)
                };
                let distance = match target {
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
                        self.previous(ctrl, text_system)
                    } else {
                        self.next(ctrl, text_system)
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
                b'C' | b'X' if !selection.is_empty() => {
                    clipboard.set(&self.text[selection]);
                    if letter == b'X' {
                        self.replace("", None);
                        return true;
                    }
                }
                b'V' => {
                    if let Some(text) = clipboard.get() {
                        if self.multiline {
                            self.replace(&text.replace("\r\n", "\n").replace('\r', "\n"), None);
                        } else {
                            // A single-line field takes the first line.
                            self.replace(text.lines().next().unwrap_or_default(), None);
                        }
                        return true;
                    }
                }
                b'Z' | b'Y' => {
                    let current = self.snapshot();
                    let (from, to) = if letter == b'Z' {
                        (&mut self.undo, &mut self.redo)
                    } else {
                        (&mut self.redo, &mut self.undo)
                    };
                    if let Some(snapshot) = from.pop() {
                        to.push(current);
                        self.restore(snapshot);
                        self.group = None;
                        self.edited = true;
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
