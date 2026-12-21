//! The editor's documents and file flow, without the user interface: each message returns the
//! effects to run, such as showing a file dialog or writing a file, so the flow is tested
//! without windows or threads.
//!
//! A request that discards a document (New, Open, Exit) asks about unsaved changes, and one made
//! while a file operation runs waits for it. A failure or a cancelled save drops the pending
//! request, so a failure's alert is seen first. Edits are rejected from choosing a file to open
//! until it is read. Session end delivers the close request, but the app ends before the prompt
//! can be answered, so unsaved edits are lost.

use super::file::{Expect, ReadError, Stamp, WriteError};
use super::find::{Find, FindMessage};
use super::text::{Decoded, Format};
use std::ops::Range;
use std::path::{Path, PathBuf};
use windows_ui::{Rope, TextSelection, TextSession};

/// The id of the active document's text area.
pub const EDITOR: &str = "editor";

/// A request that may need a file dialog, or that discards a document and so asks to save its
/// unsaved changes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    New,
    Open,
    /// Closes the document with this id.
    Close(u64),
    /// Closes every document, asking about each with unsaved changes in turn.
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Open,
    Save,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The text area changed the text of the document with this id.
    Edit(u64, Rope),
    Selected(u64, TextSelection),
    /// Shows the document with this id.
    Activate(u64),
    /// Shows the next document, or the previous one, wrapping around.
    Cycle(bool),
    /// Turns word wrap on or off for every document.
    Wrap,
    Find(FindMessage),
    Request(Intent),
    Save,
    SaveAs,
    // Answers to prompts.
    SaveFirst,
    Discard,
    Overwrite,
    Cancel,
    Dismiss,
    // Completions.
    Chosen(Purpose, Result<Option<PathBuf>, String>),
    Read(PathBuf, Result<(Decoded, Stamp), ReadError>),
    Written(u64, PathBuf, Rope, Result<Stamp, WriteError>),
}

#[derive(Debug, Eq, PartialEq)]
pub enum Effect {
    Choose(Purpose),
    Read(PathBuf),
    Write {
        document: u64,
        path: PathBuf,
        text: Rope,
        format: Format,
        expect: Expect,
    },
    Focus(&'static str),
    /// Selects a range in a text field and scrolls it into view.
    Select(&'static str, Range<usize>),
    /// Replaces ranges of the active document as one undo step.
    Replace(Vec<Range<usize>>, String),
    Exit,
}

/// A question about the target document, which is the active one while it is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Save changes before closing?
    Unsaved,
    /// The file changed since it was read; the reason completes "The file ...".
    Conflict(&'static str),
    Alert(String, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Idle,
    Choosing(Purpose),
    /// `create` makes a missing file a new document, for a path given at startup.
    Reading {
        create: bool,
    },
    Writing,
}

pub struct Document {
    /// Identifies the document to messages and completions, which can arrive after another
    /// document is shown or this one is closed.
    pub id: u64,
    /// The text area's undo history, selection, and scroll while another document is shown.
    pub session: TextSession,
    pub path: Option<PathBuf>,
    pub text: Rope,
    pub format: Format,
    pub dirty: bool,
    /// Whether the text was ever edited, which keeps an untitled document's undo history from
    /// being replaced by a file opened after undoing back to empty.
    edited: bool,
    /// The file mixed line endings, which saving makes consistent.
    pub mixed: bool,
    /// The selection as the text area last reported it.
    selection: TextSelection,
    /// The text last read or written, to tell whether edits are saved.
    saved: Rope,
    expect: Expect,
}

impl Document {
    fn new(id: u64, path: Option<PathBuf>, decoded: Decoded, expect: Expect) -> Self {
        Self {
            id,
            session: TextSession::new(),
            path,
            saved: decoded.text.clone(),
            text: decoded.text,
            format: decoded.format,
            dirty: false,
            edited: false,
            mixed: decoded.mixed,
            selection: TextSelection::default(),
            expect,
        }
    }

    pub fn name(&self) -> String {
        self.path.as_deref().map_or("Untitled".to_string(), name)
    }

    /// The line and column of the caret, counting from one. Columns count
    /// characters (Unicode scalar values) after the line's start.
    pub fn position(&self) -> (usize, usize) {
        let mut caret = self.selection.caret.min(self.text.len());
        while !self.text.is_char_boundary(caret) {
            caret -= 1;
        }
        let (mut line, mut column) = (1, 1);
        for chunk in self.text.chunks_in(0..caret) {
            match chunk.rfind('\n') {
                Some(last) => {
                    line += chunk.bytes().filter(|&byte| byte == b'\n').count();
                    column = chunk[last + 1..].chars().count() + 1;
                }
                None => column += chunk.chars().count(),
            }
        }
        (line, column)
    }

    /// An untitled document that was never changed, which opening a file replaces.
    fn pristine(&self) -> bool {
        self.path.is_none() && !self.edited
    }
}

pub fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn empty() -> Decoded {
    Decoded {
        text: Rope::new(),
        format: Format::default(),
        mixed: false,
    }
}

pub struct Editor {
    /// The open documents, in tab order. There is always at least one.
    pub documents: Vec<Document>,
    pub active: usize,
    pub prompt: Option<Prompt>,
    pub find: Find,
    /// Whether lines wrap to the window, as Notepad's word wrap; otherwise they scroll
    /// horizontally.
    pub wrap: bool,
    /// The document a save, prompt, or close is about.
    target: u64,
    busy: Busy,
    /// The intent to carry out once the current operation or prompt is done.
    next: Option<Intent>,
    ids: u64,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            documents: vec![Document::new(0, None, empty(), Expect::Any)],
            active: 0,
            prompt: None,
            find: Find::default(),
            wrap: true,
            target: 0,
            busy: Busy::Idle,
            next: None,
            ids: 1,
        }
    }
}

impl Editor {
    /// Opens `path` at startup; a path that does not exist yet becomes an empty document saved
    /// there.
    pub fn start(&mut self, path: PathBuf) -> Vec<Effect> {
        self.busy = Busy::Reading { create: true };
        vec![Effect::Read(path)]
    }

    /// Whether a file is being chosen, read, or written.
    pub fn busy(&self) -> bool {
        self.busy != Busy::Idle
    }

    pub fn document(&self) -> &Document {
        &self.documents[self.active]
    }

    /// The document a save, prompt, or close is about.
    pub fn target(&self) -> &Document {
        self.find(self.target)
            .map_or(self.document(), |index| &self.documents[index])
    }

    fn find(&self, id: u64) -> Option<usize> {
        self.documents.iter().position(|document| document.id == id)
    }

    fn document_mut(&mut self, id: u64) -> Option<&mut Document> {
        self.documents.iter_mut().find(|document| document.id == id)
    }

    pub fn step(&mut self, message: Message) -> Vec<Effect> {
        // An answer applies only to the question it answers.
        let answered = match message {
            Message::SaveFirst | Message::Discard => self.prompt == Some(Prompt::Unsaved),
            Message::Overwrite => matches!(self.prompt, Some(Prompt::Conflict(_))),
            _ => true,
        };
        if !answered {
            return Vec::new();
        }
        match message {
            Message::Edit(id, text) => {
                if let Some(document) = self.document_mut(id) {
                    document.dirty = text != document.saved;
                    document.edited = true;
                    document.text = text;
                }
                Vec::new()
            }
            Message::Selected(id, selection) => {
                if let Some(document) = self.document_mut(id) {
                    document.selection = selection;
                }
                Vec::new()
            }
            Message::Activate(id) => {
                if let Some(index) = self.find(id) {
                    self.activate(index);
                }
                vec![Effect::Focus(EDITOR)]
            }
            Message::Cycle(forward) => {
                let count = self.documents.len();
                let index = if forward {
                    (self.active + 1) % count
                } else {
                    (self.active + count - 1) % count
                };
                self.activate(index);
                Vec::new()
            }
            Message::Wrap => {
                self.wrap = !self.wrap;
                Vec::new()
            }
            Message::Find(message) => {
                let document = &self.documents[self.active];
                self.find
                    .step(message, &document.text, document.selection.range())
            }
            Message::Request(intent) => self.request(intent),
            Message::Save => {
                self.retarget();
                self.save()
            }
            Message::SaveAs => {
                if matches!(self.prompt, Some(Prompt::Conflict(_))) {
                    self.prompt = None;
                } else {
                    self.retarget();
                }
                self.save_as()
            }
            Message::SaveFirst => {
                self.prompt = None;
                self.save()
            }
            Message::Discard => {
                self.prompt = None;
                match self.next.take() {
                    Some(Intent::Close(id)) => {
                        self.close(id);
                        Vec::new()
                    }
                    Some(Intent::Exit) => {
                        self.close(self.target);
                        self.request(Intent::Exit)
                    }
                    Some(intent) => self.perform(intent),
                    None => Vec::new(),
                }
            }
            Message::Overwrite => {
                self.prompt = None;
                match self.target().path.clone() {
                    Some(path) => self.write(path, Expect::Any),
                    None => Vec::new(),
                }
            }
            Message::Cancel => {
                self.prompt = None;
                self.next = None;
                Vec::new()
            }
            Message::Dismiss => {
                self.prompt = None;
                Vec::new()
            }
            Message::Chosen(purpose, result) => {
                self.busy = Busy::Idle;
                match (purpose, result) {
                    (Purpose::Open, Ok(Some(path))) => {
                        // A file already open is shown as it is.
                        if let Some(index) = (self.documents.iter())
                            .position(|document| document.path.as_ref() == Some(&path))
                        {
                            self.activate(index);
                            let mut effects = vec![Effect::Focus(EDITOR)];
                            effects.extend(self.resume());
                            return effects;
                        }
                        self.busy = Busy::Reading { create: false };
                        vec![Effect::Read(path)]
                    }
                    (Purpose::Save, Ok(Some(path))) => self.write(path, Expect::Any),
                    (Purpose::Open, Ok(None)) => self.resume(),
                    (Purpose::Open, Err(error)) => {
                        self.alert("Could not open a file", error);
                        self.resume()
                    }
                    // The next intent waited for this save.
                    (Purpose::Save, Ok(None)) => {
                        self.next = None;
                        Vec::new()
                    }
                    (Purpose::Save, Err(error)) => {
                        self.alert("Could not save the file", error);
                        Vec::new()
                    }
                }
            }
            Message::Read(path, result) => {
                let create = self.busy == (Busy::Reading { create: true });
                self.busy = Busy::Idle;
                let mut effects = match result {
                    Ok((decoded, stamp)) => {
                        self.show(Some(path), decoded, Expect::Unchanged(stamp));
                        vec![Effect::Focus(EDITOR)]
                    }
                    Err(ReadError::NotFound) if create => {
                        self.show(Some(path), empty(), Expect::Missing);
                        vec![Effect::Focus(EDITOR)]
                    }
                    Err(error) => {
                        let error = match error {
                            ReadError::NotFound => "The file was not found.".to_string(),
                            ReadError::Failed(error) => error,
                        };
                        self.alert(&format!("Could not open {}", name(&path)), error);
                        Vec::new()
                    }
                };
                effects.extend(self.resume());
                effects
            }
            Message::Written(id, path, text, result) => {
                self.busy = Busy::Idle;
                let Some(index) = self.find(id) else {
                    return self.resume();
                };
                match result {
                    Ok(stamp) => {
                        let document = &mut self.documents[index];
                        document.dirty = document.text != text;
                        document.saved = text;
                        document.path = Some(path);
                        document.expect = Expect::Unchanged(stamp);
                        document.mixed = false;
                        self.resume()
                    }
                    Err(WriteError::Changed(reason)) => {
                        self.ask(index, Prompt::Conflict(reason));
                        Vec::new()
                    }
                    Err(WriteError::Failed(error)) => {
                        self.activate(index);
                        self.alert(&format!("Could not save {}", name(&path)), error);
                        Vec::new()
                    }
                }
            }
        }
    }

    fn request(&mut self, intent: Intent) -> Vec<Effect> {
        match self.prompt {
            // The prompt decides the pending intent and is modal, so only closing the window
            // can request more meanwhile. Exiting asks about the prompted document anyway, so it
            // replaces the intent; anything else would apply the answer to another document.
            Some(Prompt::Unsaved | Prompt::Conflict(_)) => {
                if intent == Intent::Exit {
                    self.next = Some(intent);
                }
                return Vec::new();
            }
            Some(Prompt::Alert(..)) => self.prompt = None,
            None => {}
        }
        let unsaved = match intent {
            Intent::Close(id) => self.find(id).filter(|&index| self.documents[index].dirty),
            Intent::Exit => self.documents.iter().position(|document| document.dirty),
            Intent::New | Intent::Open => None,
        };
        if self.busy() {
            self.next = Some(intent);
            Vec::new()
        } else if let Some(index) = unsaved {
            self.next = Some(intent);
            self.ask(index, Prompt::Unsaved);
            Vec::new()
        } else {
            self.perform(intent)
        }
    }

    fn perform(&mut self, intent: Intent) -> Vec<Effect> {
        match intent {
            Intent::New => {
                self.show(None, empty(), Expect::Any);
                vec![Effect::Focus(EDITOR)]
            }
            Intent::Open => {
                self.busy = Busy::Choosing(Purpose::Open);
                vec![Effect::Choose(Purpose::Open)]
            }
            Intent::Close(id) => {
                self.close(id);
                Vec::new()
            }
            Intent::Exit => vec![Effect::Exit],
        }
    }

    /// Shows the document at `index`. Find results described the document shown before.
    fn activate(&mut self, index: usize) {
        if index != self.active {
            self.active = index;
            self.find.status.clear();
        }
    }

    /// Asks about the document at `index`, showing it.
    fn ask(&mut self, index: usize, prompt: Prompt) {
        self.activate(index);
        self.target = self.documents[index].id;
        self.prompt = Some(prompt);
    }

    /// Makes the active document the target of a save, unless an operation in progress already
    /// targets one.
    fn retarget(&mut self) {
        if !self.busy() {
            self.target = self.document().id;
        }
    }

    /// Shows a file or a new document in a new tab, in place of an untouched untitled document.
    fn show(&mut self, path: Option<PathBuf>, decoded: Decoded, expect: Expect) {
        let document = Document::new(self.ids, path, decoded, expect);
        self.ids += 1;
        if document.path.is_some() && self.document().pristine() {
            self.documents[self.active] = document;
            self.find.status.clear();
        } else {
            self.documents.insert(self.active + 1, document);
            self.activate(self.active + 1);
        }
    }

    /// Closes a document without asking; closing the last leaves a new untitled one.
    fn close(&mut self, id: u64) {
        let Some(index) = self.find(id) else {
            return;
        };
        self.documents.remove(index);
        if self.documents.is_empty() {
            self.documents
                .push(Document::new(self.ids, None, empty(), Expect::Any));
            self.ids += 1;
        }
        if index < self.active || self.active == self.documents.len() {
            self.active -= 1;
        }
        self.find.status.clear();
    }

    fn resume(&mut self) -> Vec<Effect> {
        self.next
            .take()
            .map_or_else(Vec::new, |intent| self.request(intent))
    }

    /// Saves the target document.
    fn save(&mut self) -> Vec<Effect> {
        let document = self.target();
        match document.path.clone() {
            Some(path) if !self.busy() => {
                let expect = document.expect;
                self.write(path, expect)
            }
            _ => self.save_as(),
        }
    }

    fn save_as(&mut self) -> Vec<Effect> {
        if self.busy() {
            return Vec::new();
        }
        self.busy = Busy::Choosing(Purpose::Save);
        vec![Effect::Choose(Purpose::Save)]
    }

    fn write(&mut self, path: PathBuf, expect: Expect) -> Vec<Effect> {
        let document = self.target();
        let effect = Effect::Write {
            document: document.id,
            path,
            text: document.text.clone(),
            format: document.format,
            expect,
        };
        self.busy = Busy::Writing;
        vec![effect]
    }

    /// Reports a failure. The pending request is dropped, so the alert is seen before anything
    /// else happens.
    fn alert(&mut self, title: &str, error: String) {
        self.next = None;
        self.prompt = Some(Prompt::Alert(title.to_string(), error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::decode;

    /// A real stamp, since stamps are opaque. Tests run in parallel, so it is made once.
    fn some_stamp() -> Stamp {
        static STAMP: std::sync::OnceLock<Stamp> = std::sync::OnceLock::new();
        *STAMP.get_or_init(|| {
            let path = std::env::temp_dir().join(format!("editor-flow-{}.txt", std::process::id()));
            std::fs::write(&path, "x").unwrap();
            let stamp = crate::file::read(&path).unwrap().1;
            std::fs::remove_file(&path).unwrap();
            stamp
        })
    }

    fn opened(text: &str) -> (Editor, PathBuf) {
        let mut editor = Editor::default();
        let path = PathBuf::from("a.txt");
        editor.start(path.clone());
        let decoded = decode(text.as_bytes()).unwrap();
        let effects = editor.step(Message::Read(path.clone(), Ok((decoded, some_stamp()))));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        (editor, path)
    }

    /// Opens another file in a new tab.
    fn open(editor: &mut Editor, name: &str, text: &str) -> u64 {
        let path = PathBuf::from(name);
        editor.step(Message::Request(Intent::Open));
        assert_eq!(
            editor.step(Message::Chosen(Purpose::Open, Ok(Some(path.clone())))),
            [Effect::Read(path.clone())]
        );
        let decoded = decode(text.as_bytes()).unwrap();
        editor.step(Message::Read(path, Ok((decoded, some_stamp()))));
        editor.document().id
    }

    /// Types into the active document.
    fn edit(editor: &mut Editor, text: &str) {
        let id = editor.document().id;
        editor.step(Message::Edit(id, text.into()));
    }

    fn written(document: u64, text: &str) -> Effect {
        Effect::Write {
            document,
            path: PathBuf::from("a.txt"),
            text: text.into(),
            format: Format::default(),
            expect: Expect::Any,
        }
    }

    fn write_text(effects: &[Effect]) -> &Rope {
        match effects {
            [Effect::Write { text, .. }] => text,
            _ => panic!("expected a write: {effects:?}"),
        }
    }

    fn names(editor: &Editor) -> Vec<String> {
        editor.documents.iter().map(Document::name).collect()
    }

    #[test]
    fn dirty_follows_the_text_last_saved() {
        let mut editor = Editor::default();
        let id = editor.document().id;
        edit(&mut editor, "a");
        assert!(editor.document().dirty);
        edit(&mut editor, "");
        assert!(!editor.document().dirty);
        edit(&mut editor, "a");

        assert_eq!(editor.step(Message::Save), [Effect::Choose(Purpose::Save)]);
        let path = PathBuf::from("a.txt");
        let effects = editor.step(Message::Chosen(Purpose::Save, Ok(Some(path.clone()))));
        assert_eq!(effects, [written(id, "a")]);
        // Typing continues while the file is written; those edits are not saved.
        edit(&mut editor, "ab");
        editor.step(Message::Written(
            id,
            path.clone(),
            "a".into(),
            Ok(some_stamp()),
        ));
        assert!(editor.document().dirty);
        assert_eq!(editor.document().path.as_deref(), Some(path.as_path()));
        edit(&mut editor, "a");
        assert!(!editor.document().dirty);
    }

    #[test]
    fn exiting_asks_to_save_changes() {
        let (mut editor, path) = opened("one");
        let id = editor.document().id;
        edit(&mut editor, "two");

        assert!(editor.step(Message::Request(Intent::Exit)).is_empty());
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        assert!(editor.step(Message::Cancel).is_empty());
        assert_eq!(editor.prompt, None);

        editor.step(Message::Request(Intent::Exit));
        let effects = editor.step(Message::SaveFirst);
        assert_eq!(write_text(&effects), "two");
        // A failed save keeps the edits and the window.
        let failed = Err(WriteError::Failed("denied".into()));
        assert!(
            editor
                .step(Message::Written(id, path.clone(), "two".into(), failed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert_eq!(editor.document().text, "two");
        assert!(editor.document().dirty);
        // The exit is dropped: saving later does not exit.
        editor.step(Message::Dismiss);
        editor.step(Message::Save);
        let effects = editor.step(Message::Written(
            id,
            path.clone(),
            "two".into(),
            Ok(some_stamp()),
        ));
        assert!(effects.is_empty());
        edit(&mut editor, "three");

        // A later request dismisses the alert.
        let failed = Err(WriteError::Failed("denied".into()));
        editor.step(Message::Request(Intent::Exit));
        editor.step(Message::SaveFirst);
        editor.step(Message::Written(id, path.clone(), "three".into(), failed));
        editor.step(Message::Request(Intent::Exit));
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        editor.step(Message::SaveFirst);
        let effects = editor.step(Message::Written(id, path, "three".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);

        let (mut editor, _) = opened("one");
        edit(&mut editor, "two");
        editor.step(Message::Request(Intent::Exit));
        assert_eq!(editor.step(Message::Discard), [Effect::Exit]);
    }

    #[test]
    fn exiting_asks_about_each_unsaved_document_in_turn() {
        let (mut editor, _) = opened("one");
        let a = editor.document().id;
        edit(&mut editor, "a");
        let b = open(&mut editor, "b.txt", "two");
        let c = open(&mut editor, "c.txt", "three");
        edit(&mut editor, "c");
        editor.step(Message::Activate(b));

        // Each question shows the document it is about, in tab order.
        assert!(editor.step(Message::Request(Intent::Exit)).is_empty());
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        assert_eq!((editor.document().id, editor.target().id), (a, a));
        assert!(editor.step(Message::Discard).is_empty());
        assert_eq!(names(&editor), ["b.txt", "c.txt"]);
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        assert_eq!((editor.document().id, editor.target().id), (c, c));

        let effects = editor.step(Message::SaveFirst);
        assert!(matches!(&effects[..], [Effect::Write { document, .. }] if *document == c));
        let path = PathBuf::from("c.txt");
        let effects = editor.step(Message::Written(c, path, "c".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);
    }

    #[test]
    fn closing_removes_one_document() {
        let (mut editor, _) = opened("one");
        let a = editor.document().id;
        let b = open(&mut editor, "b.txt", "two");
        let c = open(&mut editor, "c.txt", "three");

        // Closing a document before the active one keeps the active one shown.
        assert!(editor.step(Message::Request(Intent::Close(a))).is_empty());
        assert_eq!(names(&editor), ["b.txt", "c.txt"]);
        assert_eq!(editor.document().id, c);
        // Closing the active last document shows the one before it.
        editor.step(Message::Request(Intent::Close(c)));
        assert_eq!(editor.document().id, b);

        // A dirty document asks first; cancelling keeps it.
        edit(&mut editor, "changed");
        editor.step(Message::Request(Intent::Close(b)));
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        editor.step(Message::Cancel);
        assert_eq!(names(&editor), ["b.txt"]);
        // Closing the last document leaves a new untitled one.
        editor.step(Message::Request(Intent::Close(b)));
        assert!(editor.step(Message::Discard).is_empty());
        assert_eq!(names(&editor), ["Untitled"]);
        assert_ne!(editor.document().id, b);
        assert_eq!(editor.document().text, "");
    }

    #[test]
    fn an_answer_applies_to_the_document_asked_about() {
        let (mut editor, _) = opened("one");
        let a = editor.document().id;
        edit(&mut editor, "a");
        let b = open(&mut editor, "b.txt", "two");
        edit(&mut editor, "b");

        // Another close while the question is shown does not take over the answer.
        editor.step(Message::Request(Intent::Close(a)));
        assert_eq!(editor.target().id, a);
        assert!(editor.step(Message::Request(Intent::Close(b))).is_empty());
        assert!(editor.step(Message::Discard).is_empty());
        assert_eq!(names(&editor), ["b.txt"]);
        assert_eq!(editor.prompt, None);

        // Exiting replaces the close and goes on to ask about each document.
        let c = open(&mut editor, "c.txt", "three");
        edit(&mut editor, "c");
        editor.step(Message::Request(Intent::Close(c)));
        editor.step(Message::Request(Intent::Exit));
        assert!(editor.step(Message::Discard).is_empty());
        assert_eq!(names(&editor), ["b.txt"]);
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        assert_eq!(editor.step(Message::Discard), [Effect::Exit]);
    }

    #[test]
    fn an_edited_untitled_document_is_not_replaced_by_opening() {
        let mut editor = Editor::default();
        edit(&mut editor, "a");
        edit(&mut editor, "");
        assert!(!editor.document().dirty);
        open(&mut editor, "a.txt", "one");
        assert_eq!(names(&editor), ["Untitled", "a.txt"]);
    }

    /// Edit, start a save, edit again, ask to close, the save fails, cancel, undo: the document
    /// stays with its latest text, and a later save does not carry out the close.
    #[test]
    fn a_close_requested_during_a_failing_save_keeps_the_latest_edits() {
        let (mut editor, path) = opened("one");
        let id = editor.document().id;
        edit(&mut editor, "two");
        assert_eq!(write_text(&editor.step(Message::Save)), "two");
        edit(&mut editor, "three");
        // The close waits for the save.
        assert!(editor.step(Message::Request(Intent::Close(id))).is_empty());
        assert_eq!(editor.prompt, None);
        let failed = Err(WriteError::Failed("denied".into()));
        assert!(
            editor
                .step(Message::Written(id, path.clone(), "two".into(), failed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert!(editor.step(Message::Cancel).is_empty());
        assert_eq!(editor.prompt, None);
        assert_eq!(names(&editor), ["a.txt"]);
        assert_eq!(editor.document().text, "three");
        assert!(editor.document().dirty);
        // Undo in the text area reports the text before the last edit.
        edit(&mut editor, "two");
        assert!(editor.document().dirty);
        // A later save does not carry out the dropped close.
        assert_eq!(write_text(&editor.step(Message::Save)), "two");
        let effects = editor.step(Message::Written(id, path, "two".into(), Ok(some_stamp())));
        assert!(effects.is_empty());
        assert_eq!(names(&editor), ["a.txt"]);
        assert!(!editor.document().dirty);
    }

    #[test]
    fn cancelling_the_save_dialog_cancels_the_close() {
        let mut editor = Editor::default();
        let id = editor.document().id;
        edit(&mut editor, "a");
        editor.step(Message::Request(Intent::Close(id)));
        assert_eq!(
            editor.step(Message::SaveFirst),
            [Effect::Choose(Purpose::Save)]
        );
        assert!(
            editor
                .step(Message::Chosen(Purpose::Save, Ok(None)))
                .is_empty()
        );
        assert_eq!(editor.document().text, "a");
        // Nothing waits for the next save.
        editor.step(Message::Save);
        let path = PathBuf::from("a.txt");
        editor.step(Message::Chosen(Purpose::Save, Ok(Some(path.clone()))));
        let effects = editor.step(Message::Written(id, path, "a".into(), Ok(some_stamp())));
        assert!(effects.is_empty());
        assert_eq!(editor.document().id, id);
    }

    #[test]
    fn a_changed_file_is_replaced_only_when_confirmed() {
        let (mut editor, path) = opened("one");
        let id = editor.document().id;
        let stamp = match editor.document().expect {
            Expect::Unchanged(stamp) => stamp,
            expect => panic!("{expect:?}"),
        };
        edit(&mut editor, "two");
        editor.step(Message::Request(Intent::Exit));
        let effects = editor.step(Message::SaveFirst);
        assert!(matches!(
            &effects[..],
            [Effect::Write { expect, .. }] if *expect == Expect::Unchanged(stamp)
        ));
        let changed = Err(WriteError::Changed("was changed by another program"));
        assert!(
            editor
                .step(Message::Written(id, path.clone(), "two".into(), changed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Conflict(_))));

        assert_eq!(editor.step(Message::Overwrite), [written(id, "two")]);
        let effects = editor.step(Message::Written(id, path, "two".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);
    }

    #[test]
    fn opening_adds_a_document() {
        // The untouched untitled document is replaced by the first file.
        let (mut editor, path) = opened("one");
        assert_eq!(names(&editor), ["a.txt"]);
        let a = editor.document().id;

        // Edits made while a file is chosen and read stay with their document.
        let b = PathBuf::from("b.txt");
        editor.step(Message::Request(Intent::Open));
        edit(&mut editor, "kept");
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(b.clone()))));
        edit(&mut editor, "kept two");
        let decoded = decode(b"b\r\nc\nd\n").unwrap();
        let effects = editor.step(Message::Read(b, Ok((decoded, some_stamp()))));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        assert_eq!(names(&editor), ["a.txt", "b.txt"]);
        let document = editor.document();
        assert_eq!(document.text, "b\nc\nd\n");
        assert!(!document.dirty);
        assert!(document.mixed);
        assert_eq!(editor.documents[0].text, "kept two");
        assert!(editor.documents[0].dirty);

        // A file already open is shown without reading it again.
        editor.step(Message::Request(Intent::Open));
        let effects = editor.step(Message::Chosen(Purpose::Open, Ok(Some(path))));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        assert_eq!(editor.document().id, a);
        assert_eq!(editor.documents.len(), 2);

        // A file that cannot be read adds nothing.
        let c = PathBuf::from("c.txt");
        editor.step(Message::Request(Intent::Open));
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(c.clone()))));
        let failed = Err(ReadError::Failed("not text".into()));
        assert!(editor.step(Message::Read(c.clone(), failed)).is_empty());
        assert!(matches!(&editor.prompt, Some(Prompt::Alert(_, error)) if error == "not text"));
        assert_eq!(names(&editor), ["a.txt", "b.txt"]);
        // Outside startup, a missing file is an error rather than a new document.
        editor.step(Message::Dismiss);
        editor.step(Message::Request(Intent::Open));
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(c.clone()))));
        editor.step(Message::Read(c, Err(ReadError::NotFound)));
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert_eq!(editor.documents.len(), 2);

        // New adds a document after the active one; the next file then gets its own tab.
        editor.step(Message::Dismiss);
        editor.step(Message::Activate(a));
        editor.step(Message::Request(Intent::New));
        assert_eq!(names(&editor), ["a.txt", "Untitled", "b.txt"]);
        assert_eq!(editor.active, 1);
        edit(&mut editor, "x");
        open(&mut editor, "d.txt", "");
        assert_eq!(names(&editor), ["a.txt", "Untitled", "d.txt", "b.txt"]);
    }

    #[test]
    fn the_position_counts_lines_and_characters_before_the_caret() {
        let (mut editor, _) = opened("one\ncaf\u{E9} \u{1F600}x\n");
        let id = editor.document().id;
        let mut at = |offset| {
            let caret = TextSelection {
                anchor: offset,
                caret: offset,
            };
            editor.step(Message::Selected(id, caret));
            editor.document().position()
        };
        assert_eq!(at(0), (1, 1));
        assert_eq!(at(3), (1, 4));
        assert_eq!(at(4), (2, 1));
        // Two bytes, then four, are one column each.
        assert_eq!(at(9), (2, 5));
        assert_eq!(at(14), (2, 7));
        assert_eq!(at(16), (3, 1));
        // A selection reported against longer text keeps to this text and its characters.
        assert_eq!(at(99), (3, 1));
        assert_eq!(at(8), (2, 4));

        // A selection made backward is at its caret, before the anchor.
        let backward = TextSelection {
            anchor: 9,
            caret: 4,
        };
        editor.step(Message::Selected(id, backward));
        assert_eq!(editor.document().position(), (2, 1));
    }

    #[test]
    fn switching_documents_keeps_each_selection_and_search() {
        let (mut editor, _) = opened("abc abc");
        let a = editor.document().id;
        editor.step(Message::Selected(
            a,
            TextSelection {
                anchor: 4,
                caret: 7,
            },
        ));
        let b = open(&mut editor, "b.txt", "abc");
        assert_eq!(editor.document().selection, TextSelection::default());

        editor.step(Message::Find(FindMessage::Query("abc".into())));
        assert_eq!(
            editor.step(Message::Find(FindMessage::Next)),
            [Effect::Select(EDITOR, 0..3)]
        );
        editor.step(Message::Cycle(true));
        assert_eq!(editor.document().id, a);
        assert_eq!(editor.document().selection.range(), 4..7);
        // The search continues from this document's selection.
        assert_eq!(
            editor.step(Message::Find(FindMessage::Next)),
            [Effect::Select(EDITOR, 0..3)]
        );
        editor.step(Message::Cycle(false));
        assert_eq!(editor.document().id, b);
        // The match is selected once the field reports it, not when it is requested.
        assert_eq!(editor.document().selection, TextSelection::default());
        assert_eq!(editor.step(Message::Activate(a)), [Effect::Focus(EDITOR)]);
        assert_eq!(editor.document().id, a);
    }

    #[test]
    fn completions_apply_to_their_document() {
        let (mut editor, a_path) = opened("one");
        let a = editor.document().id;
        edit(&mut editor, "two");
        editor.step(Message::Save);
        // Another document is shown and saved while the first is written.
        let b = open(&mut editor, "b.txt", "three");
        edit(&mut editor, "four");
        assert!(editor.step(Message::Save).is_empty());
        editor.step(Message::Written(a, a_path, "two".into(), Ok(some_stamp())));
        assert!(!editor.documents[0].dirty);
        assert_eq!(editor.document().id, b);
        assert!(editor.document().dirty);

        // A conflict shows the document it is about, and overwriting writes that document.
        let effects = editor.step(Message::Save);
        assert!(matches!(&effects[..], [Effect::Write { document, .. }] if *document == b));
        editor.step(Message::Activate(a));
        let changed = Err(WriteError::Changed("was changed by another program"));
        let b_path = PathBuf::from("b.txt");
        editor.step(Message::Written(b, b_path.clone(), "four".into(), changed));
        assert!(matches!(editor.prompt, Some(Prompt::Conflict(_))));
        assert_eq!(editor.document().id, b);
        let effects = editor.step(Message::Overwrite);
        assert!(
            matches!(&effects[..], [Effect::Write { document, text, .. }]
            if *document == b && *text == "four")
        );

        // A completion for a closed document is dropped, and requests made meanwhile resume.
        editor.step(Message::Request(Intent::Close(a)));
        assert_eq!(names(&editor), ["a.txt", "b.txt"]);
        editor.step(Message::Written(b, b_path, "four".into(), Ok(some_stamp())));
        assert_eq!(names(&editor), ["b.txt"]);
        edit(&mut editor, "five");
        editor.step(Message::Save);
        editor.step(Message::Request(Intent::Close(b)));
        editor.step(Message::Discard);
        assert!(editor.prompt.is_none());
        assert_eq!(names(&editor), ["b.txt"]);
        let effects = editor.step(Message::Written(
            b,
            PathBuf::from("b.txt"),
            "five".into(),
            Ok(some_stamp()),
        ));
        assert!(effects.is_empty());
        assert_eq!(names(&editor), ["Untitled"]);
        let effects = editor.step(Message::Written(
            b,
            PathBuf::from("b.txt"),
            "five".into(),
            Ok(some_stamp()),
        ));
        assert!(effects.is_empty());

        // The path chosen for an untitled document is its own, whatever is saved meanwhile.
        let untitled = editor.document().id;
        edit(&mut editor, "six");
        editor.step(Message::Save);
        let other = open(&mut editor, "e.txt", "seven");
        edit(&mut editor, "eight");
        assert!(editor.step(Message::Save).is_empty());
        let effects = editor.step(Message::Chosen(Purpose::Save, Ok(Some("f.txt".into()))));
        assert!(
            matches!(&effects[..], [Effect::Write { document, text, .. }]
            if *document == untitled && *text == "six")
        );
        assert_ne!(untitled, other);
    }

    #[test]
    fn a_failed_open_is_reported_before_a_request_made_meanwhile() {
        let (mut editor, _) = opened("one");
        let path = PathBuf::from("b.txt");
        editor.step(Message::Request(Intent::Open));
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(path.clone()))));
        assert!(editor.step(Message::Request(Intent::Exit)).is_empty());
        let failed = Err(ReadError::Failed("not text".into()));
        assert!(editor.step(Message::Read(path, failed)).is_empty());
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert!(editor.step(Message::Dismiss).is_empty());

        editor.step(Message::Request(Intent::Open));
        editor.step(Message::Request(Intent::New));
        let failed = Err("no dialog".to_string());
        assert!(
            editor
                .step(Message::Chosen(Purpose::Open, failed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert_eq!(names(&editor), ["a.txt"]);
    }

    #[test]
    fn requests_wait_for_the_operation_in_progress() {
        let (mut editor, path) = opened("one");
        let id = editor.document().id;
        edit(&mut editor, "two");
        let effects = editor.step(Message::Save);
        assert_eq!(write_text(&effects), "two");
        assert!(editor.step(Message::Request(Intent::Exit)).is_empty());
        assert!(editor.step(Message::Save).is_empty());
        assert_eq!(editor.prompt, None);
        let effects = editor.step(Message::Written(id, path, "two".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);
    }

    #[test]
    fn a_missing_startup_path_is_a_new_document_saved_there() {
        let mut editor = Editor::default();
        let path = PathBuf::from("new.txt");
        assert_eq!(editor.start(path.clone()), [Effect::Read(path.clone())]);
        let effects = editor.step(Message::Read(path.clone(), Err(ReadError::NotFound)));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        assert_eq!(names(&editor), ["new.txt"]);
        let id = editor.document().id;
        edit(&mut editor, "a");
        assert!(matches!(
            &editor.step(Message::Save)[..],
            [Effect::Write { path: written, expect: Expect::Missing, .. }] if *written == path
        ));
        // Once written, the file must still be the one saved.
        let stamp = some_stamp();
        editor.step(Message::Written(id, path, "a".into(), Ok(stamp)));
        edit(&mut editor, "ab");
        assert!(matches!(
            &editor.step(Message::Save)[..],
            [Effect::Write { expect, .. }] if *expect == Expect::Unchanged(stamp)
        ));
    }

    #[test]
    fn a_changed_file_can_be_saved_elsewhere() {
        // A file created at the startup path after it was found missing.
        let mut editor = Editor::default();
        let path = PathBuf::from("new.txt");
        editor.start(path.clone());
        editor.step(Message::Read(path.clone(), Err(ReadError::NotFound)));
        let id = editor.document().id;
        edit(&mut editor, "two");
        editor.step(Message::Request(Intent::Exit));
        editor.step(Message::SaveFirst);
        let changed = Err(WriteError::Changed("was created by another program"));
        editor.step(Message::Written(id, path, "two".into(), changed));

        assert_eq!(
            editor.step(Message::SaveAs),
            [Effect::Choose(Purpose::Save)]
        );
        assert_eq!(editor.prompt, None);
        let other = PathBuf::from("b.txt");
        let effects = editor.step(Message::Chosen(Purpose::Save, Ok(Some(other.clone()))));
        assert!(matches!(
            &effects[..],
            [Effect::Write { path, expect: Expect::Any, .. }] if *path == other
        ));
        let stamp = some_stamp();
        let effects = editor.step(Message::Written(id, other.clone(), "two".into(), Ok(stamp)));
        assert_eq!(effects, [Effect::Exit]);
        assert_eq!(editor.document().path.as_deref(), Some(other.as_path()));
        assert_eq!(editor.document().expect, Expect::Unchanged(stamp));
        assert!(!editor.document().dirty);
    }
}
