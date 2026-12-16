//! The editor's document and file flow, without the user interface: each message returns the
//! effects to run, such as showing a file dialog or writing the file, so the flow is tested
//! without windows or threads.

use super::file::{Expect, ReadError, Stamp, WriteError};
use super::find::{Find, FindMessage};
use super::text::{Decoded, Format};
use std::ops::Range;
use std::path::{Path, PathBuf};
use windows_ui::Rope;

/// The id of the document's text area.
pub const EDITOR: &str = "editor";

/// A request that discards the document, so it asks to save unsaved changes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    New,
    Open,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Open,
    Save,
}

#[derive(Clone, Debug)]
pub enum Message {
    Edit(Rope),
    Selected(Range<usize>),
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
    Written(PathBuf, Rope, Result<Stamp, WriteError>),
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Choose(Purpose),
    Read(PathBuf),
    Write {
        path: PathBuf,
        text: Rope,
        format: Format,
        expect: Expect,
    },
    Focus(&'static str),
    /// Selects a range in a text field and scrolls it into view.
    Select(&'static str, Range<usize>),
    /// Replaces ranges of the document as one undo step.
    Replace(Vec<Range<usize>>, String),
    Exit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Save changes before the next intent?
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
    /// Changes with each document, so the editor's undo history does not carry over.
    pub id: u64,
    pub path: Option<PathBuf>,
    pub text: Rope,
    pub format: Format,
    pub dirty: bool,
    /// The file mixed line endings, which saving makes consistent.
    pub mixed: bool,
    /// The text last read or written, to tell whether edits are saved.
    saved: Rope,
    expect: Expect,
}

impl Document {
    fn new(id: u64, path: Option<PathBuf>, decoded: Decoded, expect: Expect) -> Self {
        Self {
            id,
            path,
            saved: decoded.text.clone(),
            text: decoded.text,
            format: decoded.format,
            dirty: false,
            mixed: decoded.mixed,
            expect,
        }
    }

    pub fn name(&self) -> String {
        self.path.as_deref().map_or("Untitled".to_string(), name)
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
    pub document: Document,
    pub prompt: Option<Prompt>,
    pub find: Find,
    /// The document's selection as the text area last reported it, or as a search moved it.
    selection: Range<usize>,
    busy: Busy,
    /// The intent to carry out once the current operation or prompt is done.
    next: Option<Intent>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            document: Document::new(0, None, empty(), Expect::Any),
            prompt: None,
            find: Find::default(),
            selection: 0..0,
            busy: Busy::Idle,
            next: None,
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

    pub fn step(&mut self, message: Message) -> Vec<Effect> {
        match message {
            Message::Edit(text) => {
                // The document is about to be replaced by the one being opened, so an edit
                // would be lost; rejecting it keeps the text as it was.
                if !matches!(
                    self.busy,
                    Busy::Choosing(Purpose::Open) | Busy::Reading { .. }
                ) {
                    self.document.dirty = text != self.document.saved;
                    self.document.text = text;
                }
                Vec::new()
            }
            Message::Selected(selection) => {
                self.selection = selection;
                Vec::new()
            }
            Message::Find(message) => {
                self.find
                    .step(message, &self.document.text, &mut self.selection)
            }
            Message::Request(intent) => self.request(intent),
            Message::Save => self.save(),
            Message::SaveAs => {
                if matches!(self.prompt, Some(Prompt::Conflict(_))) {
                    self.prompt = None;
                }
                self.save_as()
            }
            Message::SaveFirst => {
                self.prompt = None;
                self.save()
            }
            Message::Discard => {
                self.prompt = None;
                self.next
                    .take()
                    .map_or_else(Vec::new, |intent| self.perform(intent))
            }
            Message::Overwrite => {
                self.prompt = None;
                match self.document.path.clone() {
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
                let id = self.document.id + 1;
                let mut effects = match result {
                    Ok((decoded, stamp)) => {
                        let expect = Expect::Unchanged(stamp);
                        self.show(Document::new(id, Some(path), decoded, expect));
                        vec![Effect::Focus(EDITOR)]
                    }
                    Err(ReadError::NotFound) if create => {
                        self.show(Document::new(id, Some(path), empty(), Expect::Missing));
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
            Message::Written(path, text, result) => {
                self.busy = Busy::Idle;
                match result {
                    Ok(stamp) => {
                        let document = &mut self.document;
                        document.dirty = document.text != text;
                        document.saved = text;
                        document.path = Some(path);
                        document.expect = Expect::Unchanged(stamp);
                        document.mixed = false;
                        self.resume()
                    }
                    Err(WriteError::Changed(reason)) => {
                        self.prompt = Some(Prompt::Conflict(reason));
                        Vec::new()
                    }
                    Err(WriteError::Failed(error)) => {
                        self.alert(&format!("Could not save {}", name(&path)), error);
                        Vec::new()
                    }
                }
            }
        }
    }

    fn request(&mut self, intent: Intent) -> Vec<Effect> {
        match self.prompt {
            // A later request replaces the one the prompt is deciding.
            Some(Prompt::Unsaved | Prompt::Conflict(_)) => {
                self.next = Some(intent);
                return Vec::new();
            }
            Some(Prompt::Alert(..)) => self.prompt = None,
            None => {}
        }
        if self.busy() {
            self.next = Some(intent);
            Vec::new()
        } else if self.document.dirty {
            self.next = Some(intent);
            self.prompt = Some(Prompt::Unsaved);
            Vec::new()
        } else {
            self.perform(intent)
        }
    }

    fn perform(&mut self, intent: Intent) -> Vec<Effect> {
        match intent {
            Intent::New => {
                self.show(Document::new(
                    self.document.id + 1,
                    None,
                    empty(),
                    Expect::Any,
                ));
                vec![Effect::Focus(EDITOR)]
            }
            Intent::Open => {
                self.busy = Busy::Choosing(Purpose::Open);
                vec![Effect::Choose(Purpose::Open)]
            }
            Intent::Exit => vec![Effect::Exit],
        }
    }

    /// Replaces the document. Its text area is new, with the caret at the start.
    fn show(&mut self, document: Document) {
        self.document = document;
        self.selection = 0..0;
    }

    fn resume(&mut self) -> Vec<Effect> {
        self.next
            .take()
            .map_or_else(Vec::new, |intent| self.request(intent))
    }

    fn save(&mut self) -> Vec<Effect> {
        match self.document.path.clone() {
            Some(path) if !self.busy() => self.write(path, self.document.expect),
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
        self.busy = Busy::Writing;
        vec![Effect::Write {
            path,
            text: self.document.text.clone(),
            format: self.document.format,
            expect,
        }]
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

    fn written(text: &str) -> Effect {
        Effect::Write {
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

    #[test]
    fn dirty_follows_the_text_last_saved() {
        let mut editor = Editor::default();
        editor.step(Message::Edit("a".into()));
        assert!(editor.document.dirty);
        editor.step(Message::Edit(Rope::new()));
        assert!(!editor.document.dirty);
        editor.step(Message::Edit("a".into()));

        assert_eq!(editor.step(Message::Save), [Effect::Choose(Purpose::Save)]);
        let path = PathBuf::from("a.txt");
        let effects = editor.step(Message::Chosen(Purpose::Save, Ok(Some(path.clone()))));
        assert_eq!(effects, [written("a")]);
        // Typing continues while the file is written; those edits are not saved.
        editor.step(Message::Edit("ab".into()));
        editor.step(Message::Written(path.clone(), "a".into(), Ok(some_stamp())));
        assert!(editor.document.dirty);
        assert_eq!(editor.document.path.as_deref(), Some(path.as_path()));
        editor.step(Message::Edit("a".into()));
        assert!(!editor.document.dirty);
    }

    #[test]
    fn closing_asks_to_save_changes() {
        let (mut editor, path) = opened("one");
        editor.step(Message::Edit("two".into()));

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
                .step(Message::Written(path.clone(), "two".into(), failed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
        assert_eq!(editor.document.text, "two");
        assert!(editor.document.dirty);
        // The close is dropped: saving later does not exit.
        editor.step(Message::Dismiss);
        editor.step(Message::Save);
        let effects = editor.step(Message::Written(
            path.clone(),
            "two".into(),
            Ok(some_stamp()),
        ));
        assert!(effects.is_empty());
        editor.step(Message::Edit("three".into()));

        // A later request dismisses the alert.
        let failed = Err(WriteError::Failed("denied".into()));
        editor.step(Message::Request(Intent::Exit));
        editor.step(Message::SaveFirst);
        editor.step(Message::Written(path.clone(), "three".into(), failed));
        editor.step(Message::Request(Intent::Exit));
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        editor.step(Message::SaveFirst);
        let effects = editor.step(Message::Written(path, "three".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);

        let (mut editor, _) = opened("one");
        editor.step(Message::Edit("two".into()));
        editor.step(Message::Request(Intent::Exit));
        assert_eq!(editor.step(Message::Discard), [Effect::Exit]);
    }

    #[test]
    fn cancelling_the_save_dialog_cancels_the_close() {
        let mut editor = Editor::default();
        editor.step(Message::Edit("a".into()));
        editor.step(Message::Request(Intent::New));
        assert_eq!(
            editor.step(Message::SaveFirst),
            [Effect::Choose(Purpose::Save)]
        );
        assert!(
            editor
                .step(Message::Chosen(Purpose::Save, Ok(None)))
                .is_empty()
        );
        assert_eq!(editor.document.text, "a");
        // Nothing waits for the next save.
        editor.step(Message::Save);
        let path = PathBuf::from("a.txt");
        editor.step(Message::Chosen(Purpose::Save, Ok(Some(path.clone()))));
        let effects = editor.step(Message::Written(path, "a".into(), Ok(some_stamp())));
        assert!(effects.is_empty());
        assert_eq!(editor.document.text, "a");
    }

    #[test]
    fn a_changed_file_is_replaced_only_when_confirmed() {
        let (mut editor, path) = opened("one");
        let stamp = match editor.document.expect {
            Expect::Unchanged(stamp) => stamp,
            expect => panic!("{expect:?}"),
        };
        editor.step(Message::Edit("two".into()));
        editor.step(Message::Request(Intent::Exit));
        let effects = editor.step(Message::SaveFirst);
        assert!(matches!(
            &effects[..],
            [Effect::Write { expect, .. }] if *expect == Expect::Unchanged(stamp)
        ));
        let changed = Err(WriteError::Changed("was changed by another program"));
        assert!(
            editor
                .step(Message::Written(path.clone(), "two".into(), changed))
                .is_empty()
        );
        assert!(matches!(editor.prompt, Some(Prompt::Conflict(_))));

        assert_eq!(editor.step(Message::Overwrite), [written("two")]);
        let effects = editor.step(Message::Written(path, "two".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);
    }

    #[test]
    fn opening_rejects_edits_until_the_document_is_replaced() {
        let (mut editor, _) = opened("one");
        let id = editor.document.id;
        assert_eq!(
            editor.step(Message::Request(Intent::Open)),
            [Effect::Choose(Purpose::Open)]
        );
        editor.step(Message::Edit("lost".into()));
        assert_eq!(editor.document.text, "one");
        let path = PathBuf::from("b.txt");
        let effects = editor.step(Message::Chosen(Purpose::Open, Ok(Some(path.clone()))));
        assert_eq!(effects, [Effect::Read(path.clone())]);
        editor.step(Message::Edit("lost".into()));
        assert_eq!(editor.document.text, "one");

        let decoded = decode(b"b\r\nc\nd\n").unwrap();
        let effects = editor.step(Message::Read(path.clone(), Ok((decoded, some_stamp()))));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        let document = &editor.document;
        assert_eq!(document.text, "b\nc\nd\n");
        assert!(!document.dirty);
        assert!(document.mixed && document.id != id);

        // A file that cannot be read leaves the document as it was.
        editor.step(Message::Edit("kept".into()));
        editor.step(Message::Request(Intent::Open));
        assert_eq!(editor.prompt, Some(Prompt::Unsaved));
        editor.step(Message::Discard);
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(path.clone()))));
        let failed = Err(ReadError::Failed("not text".into()));
        assert!(editor.step(Message::Read(path.clone(), failed)).is_empty());
        assert!(matches!(&editor.prompt, Some(Prompt::Alert(_, error)) if error == "not text"));
        assert_eq!(editor.document.text, "kept");
        // Outside startup, a missing file is an error rather than a new document.
        editor.step(Message::Dismiss);
        editor.step(Message::Chosen(Purpose::Open, Ok(Some(path.clone()))));
        editor.step(Message::Read(path, Err(ReadError::NotFound)));
        assert!(matches!(editor.prompt, Some(Prompt::Alert(..))));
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
        assert_eq!(editor.document.text, "one");
    }

    #[test]
    fn requests_wait_for_the_operation_in_progress() {
        let (mut editor, path) = opened("one");
        editor.step(Message::Edit("two".into()));
        let effects = editor.step(Message::Save);
        assert_eq!(write_text(&effects), "two");
        assert!(editor.step(Message::Request(Intent::Exit)).is_empty());
        assert!(editor.step(Message::Save).is_empty());
        assert_eq!(editor.prompt, None);
        let effects = editor.step(Message::Written(path, "two".into(), Ok(some_stamp())));
        assert_eq!(effects, [Effect::Exit]);
    }

    #[test]
    fn a_missing_startup_path_is_a_new_document_saved_there() {
        let mut editor = Editor::default();
        let path = PathBuf::from("new.txt");
        assert_eq!(editor.start(path.clone()), [Effect::Read(path.clone())]);
        let effects = editor.step(Message::Read(path.clone(), Err(ReadError::NotFound)));
        assert_eq!(effects, [Effect::Focus(EDITOR)]);
        assert_eq!(editor.document.name(), "new.txt");
        editor.step(Message::Edit("a".into()));
        assert!(matches!(
            &editor.step(Message::Save)[..],
            [Effect::Write { path: written, expect: Expect::Missing, .. }] if *written == path
        ));
        // Once written, the file must still be the one saved.
        let stamp = some_stamp();
        editor.step(Message::Written(path, "a".into(), Ok(stamp)));
        editor.step(Message::Edit("ab".into()));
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
        editor.step(Message::Edit("two".into()));
        editor.step(Message::Request(Intent::Exit));
        editor.step(Message::SaveFirst);
        let changed = Err(WriteError::Changed("was created by another program"));
        editor.step(Message::Written(path, "two".into(), changed));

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
        let effects = editor.step(Message::Written(other.clone(), "two".into(), Ok(stamp)));
        assert_eq!(effects, [Effect::Exit]);
        assert_eq!(editor.document.path.as_deref(), Some(other.as_path()));
        assert_eq!(editor.document.expect, Expect::Unchanged(stamp));
        assert!(!editor.document.dirty);
    }
}
