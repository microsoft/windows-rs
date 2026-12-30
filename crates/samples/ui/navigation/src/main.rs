#![windows_subsystem = "windows"]

mod nav;

use nav::nav_pane;
use windows_ui::*;

const NAMES: [&str; 2] = ["Primary workspace", "Secondary workspace"];
const PAGES: [(char, &str); 2] = [('\u{E80F}', "Home"), ('\u{E70F}', "Editor")];

/// One window's pages. Each workspace keeps its own page, count, and note while its window is
/// open; closing the window drops them.
#[derive(Default)]
struct Workspace {
    page: usize,
    count: u32,
    note: String,
    session: TextSession,
}

#[derive(Clone)]
enum WorkspaceMessage {
    Navigate(usize),
    Increment,
    Note(String),
}

impl Component for Workspace {
    type Message = WorkspaceMessage;

    fn update(&mut self, message: WorkspaceMessage, _: &mut Context<Self>) {
        match message {
            WorkspaceMessage::Navigate(page) => self.page = page,
            WorkspaceMessage::Increment => self.count += 1,
            WorkspaceMessage::Note(note) => self.note = note,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let page: Element = match self.page {
            0 => column()
                .spacing(12.0)
                .child(label(format!("Local count: {}", self.count)))
                .child(button("Increment").on_click(cx.message(WorkspaceMessage::Increment)))
                .child(label("Each workspace keeps its own count, page, and note.").wrap())
                .into(),
            _ => scroll_view(
                text_area(self.note.as_str())
                    .session(&self.session)
                    .placeholder("This note survives navigation, but not closing the window.")
                    .name("Note")
                    .on_change(cx.callback(WorkspaceMessage::Note)),
            )
            .height(Length::Fill(1.0))
            .into(),
        };
        row()
            .height(Length::Fill(1.0))
            .child(nav_pane(
                PAGES,
                self.page,
                cx.callback(WorkspaceMessage::Navigate),
            ))
            .child(column().width(Length::Fill(1.0)).padding(24.0).child(page))
            .into()
    }
}

#[derive(Clone)]
enum Message {
    Open(usize),
    Close(usize),
    ToggleTheme,
    Workspace(usize, WorkspaceMessage),
}

struct Workspaces {
    workspaces: [Option<Workspace>; 2],
    dark: bool,
    theme: Theme,
}

impl Workspaces {
    fn new() -> Self {
        Self {
            workspaces: [Some(Workspace::default()), None],
            dark: false,
            theme: Theme::FLUENT,
        }
    }

    fn window(&self, index: usize, cx: &ViewContext<Self>) -> Window {
        let workspace = self.workspaces[index].as_ref().unwrap();
        let mut child = cx.child(
            move |app: &Self| app.workspaces[index].as_ref().unwrap(),
            move |message| Message::Workspace(index, message),
        );
        let header = row()
            .spacing(8.0)
            .padding(8.0)
            .child(button("Open other workspace").on_click(cx.message(Message::Open(1 - index))))
            .child(
                button(if self.dark {
                    "Use light theme"
                } else {
                    "Use dark theme"
                })
                .on_click(cx.message(Message::ToggleTheme)),
            );
        window(column().child(header).child(workspace.view(&mut child)))
            .key(index)
            .title(NAMES[index])
            .size(760.0, 480.0)
            .on_close(cx.callback(move |_| Message::Close(index)))
    }
}

impl Component for Workspaces {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Open(index) => {
                self.workspaces[index].get_or_insert_default();
                cx.activate(index);
            }
            Message::Close(index) => self.workspaces[index] = None,
            Message::ToggleTheme => {
                self.dark = !self.dark;
                self.theme.appearance = if self.dark {
                    Appearance::Dark
                } else {
                    Appearance::Light
                };
            }
            Message::Workspace(index, message) => {
                // A message from a closed workspace's window has nowhere to go.
                if let Some(workspace) = &mut self.workspaces[index] {
                    workspace.update(
                        message,
                        &mut cx.child(move |m| Message::Workspace(index, m)),
                    );
                }
            }
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        windows(
            (0..self.workspaces.len())
                .filter(|&index| self.workspaces[index].is_some())
                .map(|index| self.window(index, cx)),
        )
    }
}

fn main() -> Result<()> {
    Application::new("Workspaces").run(Workspaces::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn page(name: &str) -> Query {
        let item = Query::matching("a list item", |found| {
            matches!(found.role(), Some(Role::ListItem))
        });
        Query::name(name)
            .and(item)
            .inside(Query::name("Navigation"))
    }

    #[test]
    fn winui_side_navigation_moves_focus_until_activation() {
        let mut ui = Harness::new(Workspaces::new()).size(320.0, 480.0);
        ui.focus(page("Home"));
        ui.key(VirtualKey::Right);
        assert!(ui.find(page("Home")).is_focused());
        ui.key(VirtualKey::Down);
        ui.key(VirtualKey::Down);
        assert!(ui.find(page("Editor")).is_focused());
        assert_eq!(ui.find(page("Home")).selected(), Some(true));
        ui.key(VirtualKey::Enter);
        assert_eq!(ui.find(page("Editor")).selected(), Some(true));
    }

    #[test]
    fn the_note_survives_navigation_with_its_caret_and_history() {
        let mut harness = Harness::new(Workspaces::new()).size(320.0, 480.0);
        harness.click(page("Editor"));
        assert_eq!(harness.find(page("Editor")).selected(), Some(true));
        harness.click(Query::name("Note"));
        harness.type_text("first");
        harness.key(VirtualKey::Home);
        harness.key(VirtualKey::Right);

        harness.click(page("Home"));
        harness.click(Query::name("Increment"));
        assert!(harness.try_find(Query::name("Note")).is_none());
        harness.find(Query::name("Local count: 1"));

        harness.click(page("Editor"));
        harness.focus(Query::name("Note"));
        harness.type_text("-");
        let note = |harness: &Harness<Workspaces>| {
            harness.component().workspaces[0]
                .as_ref()
                .unwrap()
                .note
                .clone()
        };
        assert_eq!(note(&harness), "f-irst");
        harness.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
        harness.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
        assert_eq!(note(&harness), "");
    }

    #[test]
    fn reopening_one_workspace_preserves_only_the_surviving_edit_history() {
        let mut ui = Harness::new(Workspaces::new());
        let other = || Query::name("Open other workspace");
        let note = || Query::name("Note");
        let undo = Shortcut::new(VirtualKey::Letter(b'Z')).ctrl();

        ui.click(page("Editor"));
        ui.focus(note());
        ui.type_text("first");
        // Both the closed and reopened editors are empty, but only the old one can undo.
        ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
        ui.key(VirtualKey::Backspace);
        assert_eq!(ui.find(note()).text(), Some(""));
        ui.click(other());
        ui.click(page("Editor"));
        ui.focus(note());
        ui.type_text("second");
        ui.key(VirtualKey::Home);
        ui.key(VirtualKey::Right);
        ui.type_text("-");

        // Closing the first window moves the other to the front of the declaration.
        ui.send(Message::Close(0));
        assert_eq!(ui.find(note()).selection(), Some(2..2));
        ui.click(other());
        ui.click(page("Editor"));
        ui.focus(note());
        ui.key(undo);
        assert_eq!(ui.find(note()).text(), Some(""));

        ui.click(other());
        ui.focus(note());
        assert_eq!(ui.find(note()).text(), Some("s-econd"));
        assert_eq!(ui.find(note()).selection(), Some(2..2));
        ui.key(undo);
        assert_eq!(ui.find(note()).text(), Some("second"));
    }

    #[test]
    fn each_window_keeps_its_own_workspace_until_it_closes() {
        let mut harness = Harness::new(Workspaces::new());
        harness.click(Query::name("Increment"));
        harness.click(Query::name("Open other workspace"));
        harness.find(Query::name("Local count: 0"));
        harness.click(Query::name("Increment"));
        harness.click(Query::name("Increment"));
        harness.find(Query::name("Local count: 2"));
        harness.click(Query::name("Use dark theme"));
        harness.find(Query::name("Use light theme"));

        harness.window(0usize);
        harness.find(Query::name("Local count: 1"));
        harness.find(Query::name("Use light theme"));

        // Opening a workspace that is already open activates its window.
        harness.click(Query::name("Open other workspace"));
        harness.find(Query::name("Local count: 2"));
        harness.send(Message::Close(0));
        assert!(harness.component().workspaces[0].is_none());

        harness.click(Query::name("Open other workspace"));
        harness.find(Query::name("Local count: 0"));
    }
}
