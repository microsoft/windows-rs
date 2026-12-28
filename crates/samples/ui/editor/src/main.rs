#![windows_subsystem = "windows"]

mod editor;
mod file;
mod find;
mod text;

use editor::*;
use find::*;
use std::path::PathBuf;
use windows_ui::*;

const MAIN: u64 = 0;

struct App {
    editor: Editor,
    path: Option<PathBuf>,
}

impl App {
    // The editor waits for each file operation, even on close, so it never needs to cancel one.
    fn run(&self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        for effect in effects {
            match effect {
                Effect::Choose(purpose) => {
                    let document = self.editor.target();
                    let dialog = match purpose {
                        Purpose::Open => FileDialog::open().title("Open"),
                        Purpose::Save => {
                            let name = match &document.path {
                                Some(_) => document.name(),
                                None => "Untitled.txt".to_string(),
                            };
                            let dialog = FileDialog::save().title("Save As").name(name);
                            match document.path.as_deref().and_then(|path| path.parent()) {
                                Some(folder) => dialog.folder(folder),
                                None => dialog,
                            }
                        }
                    };
                    let dialog = dialog
                        .filter("Text documents", ["txt"])
                        .all_files()
                        .owner(MAIN);
                    let choice = cx.choose_file(dialog);
                    cx.spawn(async move {
                        Message::Chosen(purpose, choice.await.map_err(|error| error.to_string()))
                    })
                    .detach();
                }
                Effect::Read(path) => {
                    let work = background(move || {
                        let result = file::read(&path);
                        Message::Read(path, result)
                    });
                    cx.spawn(work).detach();
                }
                Effect::Write {
                    document,
                    path,
                    text,
                    format,
                    expect,
                } => {
                    let work = background(move || {
                        let result = file::write(&path, &text::encode(&text, format), expect);
                        Message::Written(document, path, text, result)
                    });
                    cx.spawn(work).detach();
                }
                Effect::Focus(id) => cx.focus(id),
                // The editor's effects concern the document shown when they were returned. Its
                // session names that document even if a later message in the batch shows another.
                Effect::Select(EDITOR, range) => {
                    cx.select_text(&self.editor.document().session, range);
                }
                Effect::Select(id, range) => cx.select_text(id, range),
                Effect::Replace(ranges, text) => {
                    cx.replace_text(&self.editor.document().session, ranges, text);
                }
                Effect::Exit => cx.exit(),
            }
        }
    }
}

impl Component for App {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        let effects = match self.path.take() {
            Some(path) => self.editor.start(path),
            None => vec![Effect::Focus(EDITOR)],
        };
        self.run(effects, cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        let effects = self.editor.step(message);
        self.run(effects, cx);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let document = self.editor.document();
        let id = document.id;
        let request = |intent| cx.message(Message::Request(intent));
        let find = |message| cx.message(Message::Find(message));
        let bar = menu_bar()
            .menu(
                menu_item("File").access_key('F'),
                [
                    menu_item("New")
                        .access_key('N')
                        .shortcut("Ctrl+N")
                        .on_click(request(Intent::New)),
                    menu_item("Open...")
                        .access_key('O')
                        .shortcut("Ctrl+O")
                        .on_click(request(Intent::Open)),
                    menu_item("Save")
                        .access_key('S')
                        .shortcut("Ctrl+S")
                        .on_click(cx.message(Message::Save)),
                    menu_item("Save As...")
                        .access_key('A')
                        .shortcut("Ctrl+Shift+S")
                        .on_click(cx.message(Message::SaveAs)),
                    menu_item("Close")
                        .access_key('C')
                        .shortcut("Ctrl+W")
                        .on_click(request(Intent::Close(id))),
                    menu_separator(),
                    menu_item("Exit")
                        .access_key('X')
                        .on_click(request(Intent::Exit)),
                ],
            )
            .menu(
                menu_item("Edit").access_key('E'),
                [
                    menu_item("Find...")
                        .access_key('F')
                        .shortcut("Ctrl+F")
                        .on_click(find(FindMessage::Open { replace: false })),
                    menu_item("Find Next")
                        .access_key('N')
                        .shortcut("F3")
                        .on_click(find(FindMessage::Next)),
                    menu_item("Find Previous")
                        .access_key('P')
                        .shortcut("Shift+F3")
                        .on_click(find(FindMessage::Previous)),
                    menu_item("Replace...")
                        .access_key('R')
                        .shortcut("Ctrl+H")
                        .on_click(find(FindMessage::Open { replace: true })),
                ],
            )
            .menu(
                menu_item("Format").access_key('O'),
                [menu_item("Word Wrap")
                    .access_key('W')
                    .checked(self.editor.wrap)
                    .on_click(cx.message(Message::Wrap))],
            );

        let status = if self.editor.busy() {
            "Working...".to_string()
        } else if document.mixed {
            format!(
                "Mixed line endings: saving uses {}",
                document.format.ending.name()
            )
        } else {
            String::new()
        };
        let secondary = |text: String| label(text).color(Color::TextSecondary);
        let status = row()
            .padding_xy(12.0, 4.0)
            .spacing(24.0)
            .child(secondary(status).width(Length::Fill(1.0)).ellipsis())
            .child(secondary({
                let (line, column) = document.position();
                format!("Ln {line}, Col {column}")
            }))
            .child(secondary(document.format.ending.name().to_string()))
            .child(secondary(document.format.encoding.name().to_string()));

        // The session gives each document its own undo history, selection, and scroll position.
        // Without word wrap, long lines scroll horizontally.
        let area = scroll_view(
            text_area(document.text.clone())
                .id(EDITOR)
                .name(document.name())
                .session(&document.session)
                .wrap(self.editor.wrap)
                .on_change(cx.callback(move |text| Message::Edit(id, text)))
                .on_select(cx.callback(move |selection| Message::Selected(id, selection))),
        )
        .horizontal(!self.editor.wrap)
        .height(Length::Fill(1.0));

        let dirty = |document: &Document| if document.dirty { "*" } else { "" };
        let documents = &self.editor.documents;
        let titles = documents
            .iter()
            .map(|document| format!("{}{}", dirty(document), document.name()));
        let ids: Vec<u64> = documents.iter().map(|document| document.id).collect();
        let strip = row().padding_xy(8.0, 2.0).child(
            tabs(titles, self.editor.active)
                .on_select(cx.callback(move |index: usize| Message::Activate(ids[index]))),
        );

        // A prompt is about the target document, which is shown while it is asked.
        let name = self.editor.target().name();
        let prompt = self.editor.prompt.as_ref().map(|prompt| match prompt {
            Prompt::Unsaved => dialog(
                "Editor",
                label(format!("Do you want to save changes to {name}?")).wrap(),
            )
            .primary_button("Save", cx.message(Message::SaveFirst))
            .secondary_button("Don't save", cx.message(Message::Discard))
            .close_button("Cancel")
            .on_close(cx.message(Message::Cancel)),
            Prompt::Conflict(reason) => dialog(
                format!("The file {reason}"),
                label(format!(
                    "{name} changed since it was opened or saved. Overwrite it with your version?"
                ))
                .wrap(),
            )
            .primary_button("Overwrite", cx.message(Message::Overwrite))
            .secondary_button("Save As...", cx.message(Message::SaveAs))
            .close_button("Cancel")
            .on_close(cx.message(Message::Cancel)),
            Prompt::Alert(title, error) => dialog(title.clone(), label(error.clone()).wrap())
                .close_button("OK")
                .on_close(cx.message(Message::Dismiss)),
        });

        let search = &self.editor.find;
        let find_bar = search.open.then(|| {
            let field = |id, value: &str, placeholder, change: fn(String) -> FindMessage| {
                text_field(value)
                    .id(id)
                    .placeholder(placeholder)
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(move |text: String| Message::Find(change(text))))
            };
            let query = field(FIND, &search.query, "Find", FindMessage::Query)
                .on_key(VirtualKey::Enter, find(FindMessage::Next))
                .on_key(
                    Shortcut::new(VirtualKey::Enter).shift(),
                    find(FindMessage::Previous),
                );
            let first = row()
                .spacing(8.0)
                .child(query)
                .child(button("Previous").on_click(find(FindMessage::Previous)))
                .child(button("Next").on_click(find(FindMessage::Next)));
            let options = row()
                .spacing(8.0)
                .align(Align::Center)
                .child(check_box(search.match_case, "Match case").on_change(
                    cx.callback(|match_case| Message::Find(FindMessage::MatchCase(match_case))),
                ))
                .child(
                    label(search.status.clone())
                        .color(Color::TextSecondary)
                        .width(Length::Fill(1.0))
                        .ellipsis(),
                )
                .child(button("Close").on_click(find(FindMessage::Close)));
            let replace = search.replacing.then(|| {
                let field = field(
                    REPLACE,
                    &search.replacement,
                    "Replace",
                    FindMessage::Replacement,
                )
                .on_key(VirtualKey::Enter, find(FindMessage::Replace));
                row()
                    .spacing(8.0)
                    .child(field)
                    .child(button("Replace").on_click(find(FindMessage::Replace)))
                    .child(button("Replace all").on_click(find(FindMessage::ReplaceAll)))
            });
            column()
                .padding_xy(12.0, 6.0)
                .spacing(6.0)
                .on_key(VirtualKey::Escape, find(FindMessage::Close))
                .child(first)
                .children(replace)
                .child(options)
        });

        let shortcut = |letter| Shortcut::new(VirtualKey::Letter(letter)).ctrl();
        let content = column()
            .on_key(shortcut(b'N'), request(Intent::New))
            .on_key(shortcut(b'O'), request(Intent::Open))
            .on_key(shortcut(b'S'), cx.message(Message::Save))
            .on_key(shortcut(b'S').shift(), cx.message(Message::SaveAs))
            .on_key(shortcut(b'W'), request(Intent::Close(id)))
            .on_key(
                Shortcut::new(VirtualKey::Tab).ctrl(),
                cx.message(Message::Cycle(true)),
            )
            .on_key(
                Shortcut::new(VirtualKey::Tab).ctrl().shift(),
                cx.message(Message::Cycle(false)),
            )
            .on_key(shortcut(b'F'), find(FindMessage::Open { replace: false }))
            .on_key(shortcut(b'H'), find(FindMessage::Open { replace: true }))
            .on_key(VirtualKey::Function(3), find(FindMessage::Next))
            .on_key(
                Shortcut::new(VirtualKey::Function(3)).shift(),
                find(FindMessage::Previous),
            )
            .child(bar)
            .child(strip)
            .children(find_bar)
            .child(area)
            .child(status)
            .children(prompt);

        window(content)
            .key(MAIN)
            .title(format!("{}{} - Editor", dirty(document), document.name()))
            .on_close(cx.callback(|_| Message::Request(Intent::Exit)))
            .into()
    }
}

fn main() -> Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(|path| std::path::absolute(&path).unwrap_or_else(|_| path.into()));
    let app = App {
        editor: Editor::default(),
        path,
    };
    Application::new("Editor").size(900.0, 640.0).run(app)
}

#[test]
fn saving_after_cancelling_save_as_updates_the_open_file() {
    use std::time::Duration;
    use testing::*;

    let path = std::env::temp_dir().join(format!("editor-save-as-{}.txt", std::process::id()));
    file::write(&path, b"first", file::Expect::Missing).unwrap();
    let mut ui = Harness::new(App {
        editor: Editor::default(),
        path: Some(path.clone()),
    });
    let wait = |ui: &mut Harness<App>| {
        ui.wait_until(Duration::from_secs(10), |app| !app.editor.busy());
    };
    wait(&mut ui);
    assert_eq!(ui.find(Query::id(EDITOR)).text(), Some("first"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("second");
    // The harness cancels file dialogs.
    ui.send(Message::SaveAs);
    wait(&mut ui);
    assert!(ui.component().editor.document().dirty);
    ui.key(Shortcut::new(VirtualKey::Letter(b'S')).ctrl());
    wait(&mut ui);
    assert!(!ui.component().editor.document().dirty);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn find_and_replace_stays_usable_when_the_window_narrows() {
    use testing::*;

    let mut ui = Harness::new(App {
        editor: Editor::default(),
        path: None,
    })
    .size(900.0, 640.0)
    .scale(1.5);
    ui.key(Shortcut::new(VirtualKey::Letter(b'H')).ctrl());
    ui.type_text("needle");
    let mut ui = ui.size(500.0, 480.0);
    assert_eq!(ui.find(Query::id(FIND)).text(), Some("needle"));
    ui.click(Query::id(REPLACE));
    ui.type_text("thread");
    ui.click(Query::name("Replace all"));
    let result = ui.find(Query::name("Cannot find \"needle\""));
    let close = ui.find(Query::name("Close").and(Query::role(Role::Button)));
    assert!(close.bounds().right <= 500.0, "{close:?}");
    assert!(result.is_visible(), "{result:?}");
    ui.click(&close);
    assert!(!ui.component().editor.find.open);
}
