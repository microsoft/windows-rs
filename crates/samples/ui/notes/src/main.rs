#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_ui::*;

type Saved = std::result::Result<(), String>;

const SEPARATOR: char = '\u{1e}';
const SAVE_DELAY: Duration = Duration::from_millis(500);
const WELCOME: &str = "Welcome to Notes\nThe first line of a note is its title. Notes are saved \
as you type, and the most recently edited note moves to the top of the list.";

struct Note {
    id: u64,
    text: String,
}

impl Note {
    fn title(&self) -> &str {
        self.text.lines().next().unwrap_or_default()
    }

    fn preview(&self) -> &str {
        self.text
            .lines()
            .skip(1)
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
    }
}

enum Status {
    Saved,
    Saving,
    Failed(String),
}

struct Notes {
    path: PathBuf,
    notes: Vec<Note>,
    search: String,
    visible: Vec<usize>,
    selected: Option<u64>,
    // Notes opened in their own windows.
    windows: Vec<u64>,
    next_id: u64,
    status: Status,
    // Dropping the task cancels a pending save or discards an older save's result.
    task: Option<Task>,
    generation: u64,
    written: Arc<Mutex<u64>>,
    // The placement to save once the notes are saved, while the main window is closing.
    closing: Option<Placement>,
    // Choosing, reading, or writing a file for import or export.
    file_task: Option<Task>,
    // A failure to report, with its title.
    alert: Option<(String, String)>,
    // Why the notes file could not be read, if it exists. Nothing is saved over it.
    unreadable: Option<String>,
}

#[derive(Clone)]
enum Message {
    Search(String),
    Select(usize),
    Edit(u64, String),
    New,
    Delete,
    Open,
    CloseNote(u64),
    Flush,
    Saved(u64, Saved),
    Close(Placement),
    // Closes without saving after a failed save.
    Discard,
    // Keeps the window open after a failed save.
    KeepOpen,
    Import,
    ImportFrom(Result<Option<PathBuf>>),
    Imported(std::result::Result<String, String>),
    Export,
    ExportTo(u64, Result<Option<PathBuf>>),
    Exported(Saved),
    Dismiss,
}

impl Notes {
    fn load(path: PathBuf) -> Self {
        let mut unreadable = None;
        let notes: Vec<Note> = match std::fs::read_to_string(&path) {
            Ok(text) if text.is_empty() => Vec::new(),
            Ok(text) => text
                .split(SEPARATOR)
                .enumerate()
                .map(|(id, text)| Note {
                    id: id as u64,
                    text: text.to_string(),
                })
                .collect(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => vec![Note {
                id: 0,
                text: WELCOME.to_string(),
            }],
            Err(error) => {
                unreadable = Some(format!("{} could not be read: {error}", path.display()));
                Vec::new()
            }
        };
        let alert = unreadable.as_ref().map(|error| {
            (
                "Notes could not be opened".to_string(),
                format!("{error}\n\nChanges will not be saved over it."),
            )
        });
        let mut app = Self {
            path,
            next_id: notes.len() as u64,
            selected: notes.first().map(|note| note.id),
            windows: Vec::new(),
            notes,
            search: String::new(),
            visible: Vec::new(),
            status: Status::Saved,
            task: None,
            generation: 0,
            written: Arc::default(),
            closing: None,
            file_task: None,
            alert,
            unreadable,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        let all = fold(&self.search).is_empty();
        self.visible = (0..self.notes.len())
            .filter(|&index| {
                all || find_ignoring_case(&self.notes[index].text, &self.search).is_some()
            })
            .collect();
    }

    fn selected(&self) -> Option<usize> {
        self.index(self.selected?)
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.notes.iter().position(|note| note.id == id)
    }

    fn contents(&self) -> String {
        let texts: Vec<&str> = self.notes.iter().map(|note| note.text.as_str()).collect();
        texts.join(&SEPARATOR.to_string())
    }

    fn changed(&mut self, cx: &Context<Self>) {
        self.generation += 1;
        let timer = cx.timer(SAVE_DELAY);
        self.status = Status::Saving;
        self.task = Some(cx.spawn(async move {
            timer.await;
            Message::Flush
        }));
    }

    fn flush(&mut self, cx: &Context<Self>) {
        if let Some(error) = &self.unreadable {
            self.task = None;
            self.status = Status::Failed(error.clone());
            return;
        }
        let (path, written) = (self.path.clone(), Arc::clone(&self.written));
        let (generation, contents) = (self.generation, self.contents());
        let work = background(move || save(&path, &written, generation, &contents));
        self.status = Status::Saving;
        self.task = Some(cx.spawn(async move { Message::Saved(generation, work.await) }));
    }

    fn finish(&self, placement: Placement, cx: &Context<Self>) {
        save_placement(&self.path, placement);
        cx.exit();
    }

    fn fail(&mut self, title: &str, error: impl ToString) {
        self.file_task = None;
        self.alert = Some((title.to_string(), error.to_string()));
    }

    fn title_label(&self, title: &str) -> Label {
        let title = if title.trim().is_empty() {
            "New note"
        } else {
            title
        };
        let label = match find_ignoring_case(title, &self.search) {
            Some((start, end)) => label(&title[..start])
                .span(span(&title[start..end]).color(Color::AccentText))
                .span(&title[end..]),
            None => label(title),
        };
        label.size(15.0).ellipsis()
    }
}

impl Component for Notes {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Search(search) => self.search = search,
            Message::Select(row) => self.selected = Some(self.notes[self.visible[row]].id),
            Message::Edit(id, text) => {
                if let Some(index) = self.index(id) {
                    let mut note = self.notes.remove(index);
                    note.text = text;
                    self.notes.insert(0, note);
                    self.changed(cx);
                }
            }
            Message::New => {
                let id = self.next_id;
                self.next_id += 1;
                self.notes.insert(
                    0,
                    Note {
                        id,
                        text: String::new(),
                    },
                );
                self.selected = Some(id);
                self.search.clear();
                self.changed(cx);
                cx.focus("editor");
            }
            Message::Delete => {
                if let Some(index) = self.selected() {
                    let note = self.notes.remove(index);
                    self.windows.retain(|id| *id != note.id);
                    let next = index.min(self.notes.len().saturating_sub(1));
                    self.selected = self.notes.get(next).map(|note| note.id);
                    self.changed(cx);
                }
            }
            Message::Open => {
                if let Some(id) = self.selected.filter(|id| !self.windows.contains(id)) {
                    self.windows.push(id);
                }
            }
            Message::CloseNote(id) => self.windows.retain(|open| *open != id),
            Message::Flush => self.flush(cx),
            // The window closes once the notes are saved, saving now rather than after the typing
            // delay. Closing again after a failure retries the save.
            Message::Close(placement) => {
                if matches!(self.status, Status::Saved) {
                    self.finish(placement, cx);
                } else {
                    self.closing = Some(placement);
                    self.flush(cx);
                }
            }
            Message::Discard => {
                if let Some(placement) = self.closing {
                    self.status = Status::Saved;
                    self.finish(placement, cx);
                }
            }
            Message::KeepOpen => self.closing = None,
            Message::Saved(generation, result) => {
                if generation == self.generation {
                    self.task = None;
                    self.status = match result {
                        Ok(()) => Status::Saved,
                        Err(error) => Status::Failed(error),
                    };
                    if let (Status::Saved, Some(placement)) = (&self.status, self.closing) {
                        self.finish(placement, cx);
                    }
                }
            }
            Message::Import => {
                let choice = cx.choose_file(
                    FileDialog::open()
                        .title("Import note")
                        .filter("Text", ["txt"])
                        .all_files()
                        .owner(u64::MAX),
                );
                self.file_task = Some(cx.spawn(async move { Message::ImportFrom(choice.await) }));
            }
            Message::ImportFrom(Ok(Some(path))) => {
                let work = background(move || {
                    std::fs::read_to_string(&path).map_err(|error| error.to_string())
                });
                self.file_task = Some(cx.spawn(async move { Message::Imported(work.await) }));
            }
            Message::ImportFrom(Ok(None)) => self.file_task = None,
            Message::ImportFrom(Err(error)) => self.fail("Could not import a note", error),
            Message::Imported(Ok(text)) => {
                self.file_task = None;
                let id = self.next_id;
                self.next_id += 1;
                self.notes.insert(0, Note { id, text });
                self.selected = Some(id);
                self.search.clear();
                self.changed(cx);
            }
            Message::Imported(Err(error)) => self.fail("Could not import a note", error),
            Message::Export => {
                if let Some(index) = self.selected() {
                    let note = &self.notes[index];
                    let id = note.id;
                    let choice = cx.choose_file(
                        FileDialog::save()
                            .title("Export note")
                            .filter("Text", ["txt"])
                            .name(file_name(note.title()))
                            .owner(u64::MAX),
                    );
                    self.file_task =
                        Some(cx.spawn(async move { Message::ExportTo(id, choice.await) }));
                }
            }
            Message::ExportTo(id, Ok(Some(path))) => match self.index(id) {
                Some(index) => {
                    let text = self.notes[index].text.clone();
                    let work = background(move || {
                        std::fs::write(&path, text).map_err(|error| error.to_string())
                    });
                    self.file_task = Some(cx.spawn(async move { Message::Exported(work.await) }));
                }
                None => self.file_task = None,
            },
            Message::ExportTo(_, Ok(None)) | Message::Exported(Ok(())) => self.file_task = None,
            Message::ExportTo(_, Err(error)) => self.fail("Could not export the note", error),
            Message::Exported(Err(error)) => self.fail("Could not export the note", error),
            Message::Dismiss => self.alert = None,
        }
        self.refresh();
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let selected = self.selected();
        let selected_row = selected.and_then(|index| self.visible.iter().position(|&i| i == index));

        let sidebar = column()
            .width(Length::Fixed(280.0))
            .spacing(8.0)
            .child(
                row()
                    .spacing(8.0)
                    .child(
                        text_field(self.search.clone())
                            .placeholder("Search")
                            .width(Length::Fill(1.0))
                            .on_change(cx.callback(Message::Search)),
                    )
                    .child(button("New").on_click(cx.message(Message::New)))
                    .child(
                        button("Import...")
                            .enabled(self.file_task.is_none())
                            .on_click(cx.message(Message::Import)),
                    ),
            )
            .child(
                cx.list(self.visible.len(), 56.0, |app: &Self, index, _| {
                    let note = &app.notes[app.visible[index]];
                    column()
                        .key(note.id)
                        .padding_xy(8.0, 6.0)
                        .spacing(2.0)
                        .child(app.title_label(note.title()))
                        .child(label(note.preview()).color(Color::TextSecondary).ellipsis())
                        .into()
                })
                .height(Length::Fill(1.0))
                .selected(selected_row)
                .on_select(cx.callback(Message::Select)),
            );

        let editor = match selected {
            Some(index) => {
                let note = &self.notes[index];
                let text = &note.text;
                let status = match &self.status {
                    Status::Saved => "Saved".to_string(),
                    Status::Saving => "Saving...".to_string(),
                    Status::Failed(error) => format!("Not saved: {error}"),
                };
                column()
                    .width(Length::Fill(1.0))
                    .spacing(8.0)
                    .child(note_editor(note, cx).id("editor").height(Length::Fill(1.0)))
                    .child(
                        row()
                            .spacing(8.0)
                            .align(Align::Center)
                            .child(
                                label(format!(
                                    "{} words, {} characters. {status}",
                                    text.split_whitespace().count(),
                                    text.chars().count()
                                ))
                                .color(Color::TextSecondary)
                                .width(Length::Fill(1.0))
                                .ellipsis(),
                            )
                            .child(button("Open in window").on_click(cx.message(Message::Open)))
                            .child(
                                button("Export...")
                                    .enabled(self.file_task.is_none())
                                    .on_click(cx.message(Message::Export)),
                            )
                            .child(button("Delete").on_click(cx.message(Message::Delete))),
                    )
            }
            None => column().width(Length::Fill(1.0)).child(
                label("No note selected. ")
                    .span(span("Create one").on_click(cx.message(Message::New)))
                    .span(" or pick one from the list.")
                    .wrap(),
            ),
        };

        let failed = match (&self.status, self.closing) {
            (Status::Failed(error), Some(_)) => Some(error),
            _ => None,
        };
        let content = row()
            .padding(16.0)
            .spacing(16.0)
            .child(sidebar)
            .child(editor)
            .children(failed.map(|error| {
                dialog(
                    "Notes could not be saved",
                    label(format!(
                        "{error}\n\nClose without saving your latest changes?"
                    ))
                    .wrap(),
                )
                .primary_button("Close without saving", cx.message(Message::Discard))
                .close_button("Keep open")
                .on_close(cx.message(Message::KeepOpen))
            }))
            .children(self.alert.as_ref().map(|(title, error)| {
                dialog(title.clone(), label(error.clone()).wrap())
                    .on_close(cx.message(Message::Dismiss))
            }));
        let title = match selected.map(|index| self.notes[index].title().trim()) {
            Some("") => "New note - Notes".to_string(),
            Some(title) => format!("{title} - Notes"),
            None => "Notes".to_string(),
        };
        let main = window(content)
            .key(u64::MAX)
            .title(title)
            .on_close(cx.callback(Message::Close));
        // Each opened note edits the same model as the main window, so both show every change.
        let notes = self.windows.iter().filter_map(|&id| {
            let note = &self.notes[self.index(id)?];
            let title = match note.title().trim() {
                "" => "New note",
                title => title,
            };
            Some(
                window(
                    column()
                        .padding(16.0)
                        .child(note_editor(note, cx).height(Length::Fill(1.0))),
                )
                .key(id)
                .title(title)
                .size(480.0, 400.0)
                .on_close(cx.callback(move |_| Message::CloseNote(id))),
            )
        });
        windows(std::iter::once(main).chain(notes))
    }
}

/// A scrolling editor for a note. The key keeps one note's undo history and scroll position from
/// carrying over to another; they last only while the editor is shown.
fn note_editor(note: &Note, cx: &mut ViewContext<Notes>) -> ScrollView {
    let id = note.id;
    scroll_view(
        text_area(note.text.clone())
            .placeholder("Start typing")
            .on_change(cx.callback(move |text| Message::Edit(id, text))),
    )
    .key(id)
}

impl Drop for Notes {
    fn drop(&mut self) {
        if matches!(self.status, Status::Saving) && self.unreadable.is_none() {
            let _ = save(&self.path, &self.written, self.generation, &self.contents());
        }
    }
}

/// Writes contents unless a newer generation has already been written. Saves run on background
/// threads and at exit, so the lock keeps an older save from replacing a newer one.
fn save(path: &Path, written: &Mutex<u64>, generation: u64, contents: &str) -> Saved {
    let mut written = written.lock().unwrap();
    if *written >= generation {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, contents).map_err(|error| error.to_string())?;
    std::fs::rename(&temp, path).map_err(|error| error.to_string())?;
    *written = generation;
    Ok(())
}

/// Suggests a file name for exporting a note with this title, leaving out characters Windows does
/// not allow in file names.
fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .collect();
    match name.trim().trim_end_matches('.') {
        "" => "Note.txt".to_string(),
        name => format!("{name}.txt"),
    }
}

fn placement_path(notes: &Path) -> PathBuf {
    notes.with_file_name("window.txt")
}

/// Best effort: the window opens at its default size when the placement is missing.
fn save_placement(notes: &Path, placement: Placement) {
    let Placement {
        x,
        y,
        width,
        height,
        maximized,
    } = placement;
    _ = std::fs::write(
        placement_path(notes),
        format!("{x} {y} {width} {height} {maximized}"),
    );
}

fn load_placement(notes: &Path) -> Option<Placement> {
    let text = std::fs::read_to_string(placement_path(notes)).ok()?;
    let mut parts = text.split_whitespace();
    let mut next = || parts.next()?.parse::<i32>().ok();
    let (x, y, width, height) = (next()?, next()?, next()?, next()?);
    let maximized = text.ends_with("true");
    Some(Placement {
        x,
        y,
        width,
        height,
        maximized,
    })
}

fn main() -> Result<()> {
    let folder = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = folder.join("windows-ui-notes").join("notes.txt");
    let mut app = Application::new("Notes").size(900.0, 600.0);
    if let Some(placement) = load_placement(&path) {
        app = app.placement(placement);
    }
    app.run(Notes::load(path))
}

/// Lowercases each character on its own, with final sigma as sigma, so the result does not depend
/// on the surrounding text and a search matches inside words as well as at their ends.
fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase()
        .map(|c| if c == '\u{03c2}' { '\u{03c3}' } else { c })
}

/// Text folded with [`fold_char`], for case-insensitive search.
fn fold(text: &str) -> String {
    text.chars().flat_map(fold_char).collect()
}

/// The byte range in `text` of the first case-insensitive match of `search` that starts and ends
/// on character boundaries of `text`. Folding can change the length of a character, so offsets in
/// the folded text are mapped back through the character each came from.
fn find_ignoring_case(text: &str, search: &str) -> Option<(usize, usize)> {
    let search = fold(search);
    if search.is_empty() {
        return None;
    }
    let mut lower = String::with_capacity(text.len());
    // For each character of `text`: its offset in `lower` and in `text`.
    let mut starts = Vec::new();
    for (offset, c) in text.char_indices() {
        starts.push((lower.len(), offset));
        lower.extend(fold_char(c));
    }
    starts.push((lower.len(), text.len()));
    let original = |lowered: usize| {
        starts
            .binary_search_by_key(&lowered, |&(lowered, _)| lowered)
            .ok()
            .map(|index| starts[index].1)
    };
    // Every character boundary is a candidate, so a match rejected for ending inside a character
    // does not hide an overlapping match that starts later.
    starts
        .iter()
        .filter(|&&(lowered, _)| lower[lowered..].starts_with(&search))
        .find_map(|&(lowered, offset)| Some((offset, original(lowered + search.len())?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_matches_map_to_the_original_characters() {
        assert_eq!(find_ignoring_case("Shopping List", "list"), Some((9, 13)));
        assert_eq!(find_ignoring_case("Shopping List", ""), None);
        // Each dotted capital I is two bytes but lowercases to three; the Kelvin sign is three
        // bytes but lowercases to one. The lowercased text has the same length as the original.
        let title = "\u{0130}\u{0130}\u{212a}";
        assert_eq!(find_ignoring_case(title, "k"), Some((4, 7)));
        assert_eq!(&title[4..7], "\u{212a}");
        // A search that matches only part of a character's lowercase form is not a match.
        assert_eq!(find_ignoring_case("\u{0130}", "i"), None);
        assert_eq!(find_ignoring_case("\u{0130}x", "\u{0307}x"), None);
        assert_eq!(find_ignoring_case("\u{0130}", "\u{0130}"), Some((0, 2)));
        // A final sigma matches its own text and a sigma in the middle of a word.
        let road = "\u{039f}\u{0394}\u{039f}\u{03a3}";
        assert_eq!(find_ignoring_case(road, road), Some((0, 8)));
        assert_eq!(find_ignoring_case(road, "\u{03bf}\u{03c2}"), Some((4, 8)));
        // A rejected match does not hide an overlapping one: the first dot comes from the
        // dotted capital I, the pair after it is two combining dots.
        let dots = "\u{0130}\u{0307}\u{0307}";
        assert_eq!(find_ignoring_case(dots, "\u{0307}\u{0307}"), Some((2, 6)));
    }

    #[test]
    fn an_unreadable_notes_file_is_reported_and_not_replaced() {
        let folder = std::env::temp_dir().join(format!("notes-unreadable-{}", std::process::id()));
        // A directory exists but cannot be read as the notes file.
        let path = folder.join("notes.txt");
        std::fs::create_dir_all(&path).unwrap();
        let mut notes = Notes::load(path.clone());
        assert!(notes.notes.is_empty());
        assert!(notes.unreadable.is_some());
        assert!(notes.alert.is_some());
        // Exiting with an edit pending does not write over it.
        notes.status = Status::Saving;
        notes.generation = 1;
        drop(notes);
        assert!(path.is_dir());
        assert!(!path.with_extension("tmp").exists());
        std::fs::remove_dir_all(&folder).unwrap();

        let missing = Notes::load(folder.join("missing.txt"));
        assert_eq!(missing.notes[0].text, WELCOME);
        assert!(missing.unreadable.is_none() && missing.alert.is_none());
    }
}
