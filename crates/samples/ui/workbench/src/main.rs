#![windows_subsystem = "windows"]

use std::time::Duration;
use windows_ui::*;

const PAGES: [&str; 2] = ["Projects", "Settings"];
const THEMES: [&str; 3] = ["Use system setting", "Light", "Dark"];
const SYNC_STEPS: u32 = 10;
const SYNC_STEP: Duration = Duration::from_millis(100);

struct Project {
    id: u64,
    name: String,
    revision: u32,
    sync: Option<Sync>,
}

/// A sync in progress: the steps completed and the timer for the next.
struct Sync {
    step: u32,
    _task: Task,
}

#[derive(Clone)]
enum Message {
    Page(usize),
    Draft(String),
    Add,
    Reverse,
    Select(usize),
    Sync(u64),
    Step(u64),
    Theme(usize),
}

struct Workbench {
    page: usize,
    draft: String,
    projects: Vec<Project>,
    next_id: u64,
    selected: Option<u64>,
    mode: usize,
    theme: Theme,
}

impl Workbench {
    fn new() -> Self {
        let mut workbench = Self {
            page: 0,
            draft: String::new(),
            projects: Vec::new(),
            next_id: 0,
            selected: None,
            mode: 0,
            theme: Theme::FLUENT,
        };
        workbench.add("windows");
        workbench.add("windows-core");
        workbench
    }

    fn add(&mut self, name: &str) {
        self.projects.push(Project {
            id: self.next_id,
            name: name.to_string(),
            revision: 0,
            sync: None,
        });
        self.next_id += 1;
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.projects.iter().position(|project| project.id == id)
    }

    fn project(&mut self, id: u64) -> Option<&mut Project> {
        let index = self.index(id)?;
        self.projects.get_mut(index)
    }
}

fn step(id: u64, cx: &Context<Workbench>) -> Task {
    let timer = cx.timer(SYNC_STEP);
    cx.spawn(async move {
        timer.await;
        Message::Step(id)
    })
}

impl Component for Workbench {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Page(page) => {
                if page != self.page {
                    // Leaving the page cancels its pending work.
                    for project in &mut self.projects {
                        project.sync = None;
                    }
                }
                self.page = page;
            }
            Message::Draft(draft) => self.draft = draft,
            Message::Add => {
                let name = self.draft.trim().to_string();
                if !name.is_empty() {
                    self.add(&name);
                    self.draft.clear();
                }
            }
            Message::Reverse => self.projects.reverse(),
            Message::Select(index) => self.selected = Some(self.projects[index].id),
            Message::Sync(id) => {
                if let Some(project) = self.project(id)
                    && project.sync.is_none()
                {
                    project.sync = Some(Sync {
                        step: 0,
                        _task: step(id, cx),
                    });
                }
            }
            Message::Step(id) => {
                let Some(project) = self.project(id) else {
                    return;
                };
                let Some(sync) = &mut project.sync else {
                    return;
                };
                sync.step += 1;
                if sync.step == SYNC_STEPS {
                    project.sync = None;
                    project.revision += 1;
                } else {
                    sync._task = step(id, cx);
                }
            }
            Message::Theme(mode) => {
                self.mode = mode;
                self.theme.appearance = match mode {
                    1 => Appearance::Light,
                    2 => Appearance::Dark,
                    _ => Appearance::System,
                };
            }
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let selected = self.selected.and_then(|id| self.index(id));
        let page = match self.page {
            0 => self.projects(cx, selected),
            _ => column()
                .spacing(8.0)
                .child(label("App theme"))
                .child(
                    combo_box(THEMES, Some(self.mode))
                        .name("App theme")
                        .width(Length::Fixed(240.0))
                        .on_select(cx.callback(Message::Theme)),
                )
                .into(),
        };
        let status = match selected.map(|index| &self.projects[index]) {
            Some(project) => format!(
                "Selected: {} at revision {}",
                project.name, project.revision
            ),
            None => "No project selected".to_string(),
        };
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(tabs(PAGES, self.page).on_select(cx.callback(Message::Page)))
            .child(column().height(Length::Fill(1.0)).child(page))
            .child(label(status).id("status").ellipsis())
            .into()
    }
}

impl Workbench {
    fn projects(&self, cx: &ViewContext<Self>, selected: Option<usize>) -> Element {
        // A row fits a button and the row's vertical padding.
        let row_height = self.theme.metrics.resolve(Metric::ControlHeight) + 8.0;
        let list = cx
            .list(self.projects.len(), row_height, |app: &Self, index, cx| {
                let project = &app.projects[index];
                let syncing = project.sync.as_ref().map(|sync| sync.step);
                let progress: Element = match syncing {
                    Some(step) => progress_bar(step as f32 / SYNC_STEPS as f32)
                        .min_width(0.0)
                        .width(Length::Fill(1.0))
                        .into(),
                    None => row().width(Length::Fill(1.0)).into(),
                };
                row()
                    .key(project.id)
                    .name(project.name.clone())
                    .padding_xy(8.0, 4.0)
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(
                        label(project.name.clone())
                            .ellipsis()
                            .width(Length::Fill(2.0)),
                    )
                    .child(label(format!("Revision {}", project.revision)))
                    .child(progress)
                    .child(
                        button(if syncing.is_some() {
                            "Syncing..."
                        } else {
                            "Sync"
                        })
                        .enabled(syncing.is_none())
                        .on_click(cx.message(Message::Sync(project.id))),
                    )
                    .into()
            })
            .name("Projects")
            .find(cx.builder(|app, Key(id), _| app.index(id)))
            .height(Length::Fill(1.0))
            .selected(selected)
            .on_select(cx.callback(Message::Select));
        column()
            .spacing(12.0)
            .height(Length::Fill(1.0))
            .child(
                text_field(self.draft.clone())
                    .placeholder("Project name")
                    .on_change(cx.callback(Message::Draft))
                    .on_key(VirtualKey::Enter, cx.message(Message::Add)),
            )
            .child(
                row()
                    .spacing(8.0)
                    .child(
                        button("Add project")
                            .enabled(!self.draft.trim().is_empty())
                            .on_click(cx.message(Message::Add)),
                    )
                    .child(button("Reverse projects").on_click(cx.message(Message::Reverse))),
            )
            .child(
                label(
                    "Sync simulates background work. Reordering keeps each row's progress; \
                     leaving this page cancels its pending work.",
                )
                .wrap(),
            )
            .child(list)
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Project workbench")
        .size(640.0, 480.0)
        .run(Workbench::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn sync(name: &str) -> Query {
        Query::role(Role::Button).inside(Query::name(name))
    }

    fn revision(app: &Workbench, name: &str) -> u32 {
        let project = app.projects.iter().find(|p| p.name == name).unwrap();
        project.revision
    }

    #[test]
    fn narrow_projects() {
        let mut ui = Harness::new(Workbench::new()).size(320.0, 480.0);
        ui.assert_labels_fit();
        ui.click(sync("windows"));
        ui.assert_labels_fit();
    }

    #[test]
    fn reversing_keeps_the_focused_sync_button_separate_from_selection() {
        let mut app = Workbench::new();
        for i in 0..30 {
            app.add(&format!("Project {i}"));
        }
        let mut ui = Harness::new(app).size(640.0, 480.0);
        ui.send(Message::Select(1));
        ui.focus(sync("windows"));
        // Reverse without moving focus to the toolbar.
        ui.send(Message::Reverse);
        assert!(ui.find(sync("Project 29")).is_visible());
        ui.key(VirtualKey::Space);
        ui.advance(SYNC_STEP * SYNC_STEPS);
        assert_eq!(revision(&ui.component(), "windows"), 1);
        assert_eq!(revision(&ui.component(), "windows-core"), 0);
        assert_eq!(ui.component().selected, Some(1));
    }

    #[test]
    fn a_sync_keeps_its_progress_when_the_projects_are_reversed() {
        let mut harness = Harness::new(Workbench::new());
        harness.click(sync("windows"));
        assert_eq!(harness.find(sync("windows")).name(), "Syncing...");
        assert!(!harness.find(sync("windows")).is_enabled());
        assert_eq!(harness.find(sync("windows-core")).name(), "Sync");

        harness.advance(SYNC_STEP * 4);
        harness.click(Query::name("Reverse projects"));
        assert_eq!(harness.find(sync("windows")).name(), "Syncing...");
        assert_eq!(harness.find(sync("windows-core")).name(), "Sync");

        harness.advance(SYNC_STEP * 5);
        assert_eq!(revision(&harness.component(), "windows"), 0);
        harness.advance(SYNC_STEP);
        assert_eq!(revision(&harness.component(), "windows"), 1);
        assert_eq!(revision(&harness.component(), "windows-core"), 0);
        assert_eq!(harness.find(sync("windows")).name(), "Sync");
        assert!(harness.find(sync("windows")).is_enabled());
    }

    #[test]
    fn leaving_the_page_cancels_a_sync() {
        let mut harness = Harness::new(Workbench::new());
        harness.click(sync("windows"));
        harness.advance(SYNC_STEP * 3);
        harness.click(Query::name("Settings"));
        harness.advance(SYNC_STEP * 20);
        harness.click(Query::name("Projects"));
        assert_eq!(revision(&harness.component(), "windows"), 0);
        assert_eq!(harness.find(sync("windows")).name(), "Sync");
    }

    #[test]
    fn enter_adds_the_draft_and_a_row_selects_its_project() {
        let mut harness = Harness::new(Workbench::new());
        assert!(!harness.find(Query::name("Add project")).is_enabled());
        harness.click(Query::role(Role::Edit));
        harness.type_text("windows-ui");
        harness.key(VirtualKey::Enter);
        assert!(
            harness
                .find(
                    Query::role(Role::ListItem)
                        .and(Query::selected(false))
                        .and(Query::name("windows-ui"))
                )
                .is_visible()
        );
        assert!(!harness.find(Query::name("Add project")).is_enabled());

        harness.click(Query::role(Role::Text).and(Query::name("windows-ui")));
        assert_eq!(
            harness.find(Query::id("status")).name(),
            "Selected: windows-ui at revision 0"
        );
        harness.click(Query::name("Reverse projects"));
        harness.click(sync("windows-ui"));
        harness.advance(SYNC_STEP * SYNC_STEPS);
        assert_eq!(
            harness.find(Query::id("status")).name(),
            "Selected: windows-ui at revision 1"
        );
    }
}
