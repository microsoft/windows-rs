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
    /// Places the caret, or extends the selection to it.
    Point {
        offset: usize,
        extend: bool,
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
    pub composition: Option<Composition>,
    pub placeholder: Text,
    pub on_change: Option<Callback<String>>,
    /// Horizontal distance the text is scrolled to keep the caret visible.
    pub scroll: f32,
    /// The layout drawn by the last paint, for hit testing once the frame is submitted.
    pub painted: Option<Rc<TextLine>>,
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

impl FieldState {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            anchor: 0,
            caret: 0,
            composition: None,
            placeholder: Text::new(String::new(), theme::BODY_SIZE),
            on_change: None,
            scroll: 0.0,
            painted: None,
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
    ) {
        self.placeholder
            .update(placeholder, theme::BODY_SIZE, None, Flow::Line, Vec::new());
        self.on_change = on_change;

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
        let (family, size) = (theme::FONT_FAMILY, theme::BODY_SIZE);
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
                text_system.shape(&text, &Shape::line(family, size), &runs)
            }
            None => text_system.shape(&self.text, &Shape::line(family, size), &[]),
        };
        let line = Rc::new(line);
        self.display = Some(Rc::clone(&line));
        line
    }

    /// The caret rectangle relative to the displayed line.
    pub fn caret_bounds(&mut self, text_system: &TextSystem) -> Rect {
        let line = self.display(text_system);
        let offset = self.display_caret();
        // Ask for the trailing edge of the preceding character so the end of the text, which is
        // not a character, is never queried.
        match line.text()[..offset].char_indices().next_back() {
            Some((previous, _)) => line.caret(previous, true),
            None => line.caret(0, false),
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
                    outcome.changed = self.key(key, shift, ctrl, clipboard, text_system);
                }
            }
            Edit::Point { offset, extend } => {
                outcome = self.commit_composition();
                self.caret = floor_boundary(&self.text, offset);
                if !extend {
                    self.anchor = self.caret;
                }
                self.group = None;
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
        self.caret = offset;
        if !extend {
            self.anchor = offset;
        }
        self.group = None;
    }

    /// Applies a key. Returns `true` if the text changed.
    fn key(
        &mut self,
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        clipboard: &dyn Clipboard,
        text_system: &TextSystem,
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
            VirtualKey::Home => self.move_to(0, shift),
            VirtualKey::End => self.move_to(self.text.len(), shift),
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
                    self.anchor = 0;
                    self.caret = self.text.len();
                    self.group = None;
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
                        // A single-line field takes the first line.
                        let line = text.lines().next().unwrap_or_default();
                        self.replace(line, None);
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
