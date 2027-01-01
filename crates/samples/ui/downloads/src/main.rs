#![windows_subsystem = "windows"]

//! Each download owns one task, even when its row scrolls out of view. The task reports
//! progress as often as it likes but sends just one message when it finishes.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows_ui::*;

mod transfer;

#[cfg(test)]
mod tests;

struct Download {
    id: u64,
    name: String,
    source: transfer::Source,
    state: State,
}

enum State {
    Ready,
    Running { percent: Rc<Cell<u32>>, _task: Task },
    Canceled,
    Failed(&'static str),
    Complete,
}

impl Download {
    fn start(&mut self, cx: &Context<Downloads>) {
        let id = self.id;
        let percent = Rc::new(Cell::new(0));
        let progress = percent.clone();
        let transfer = self.source.download(cx, move |value| progress.set(value));
        self.state = State::Running {
            percent,
            _task: cx.spawn(async move { Message::Finished(id, transfer.await) }),
        };
    }

    fn row(&self, cx: &ViewContext<Downloads>) -> Stack {
        let start = |caption| button(caption).on_click(cx.message(Message::Start(self.id)));
        let status = |text| label(text).color(Color::TextSecondary).into();
        let (action, detail): (_, Element) = match &self.state {
            State::Ready => (start("Download"), status("Ready")),
            State::Canceled => (start("Retry"), status("Canceled")),
            State::Failed(error) => (start("Retry"), label(*error).color(Color::Critical).into()),
            State::Complete => (start("Download again"), status("Completed")),
            State::Running { percent, .. } => {
                let percent = percent.get();
                let progress = row()
                    .align(Align::Center)
                    .spacing(8.0)
                    .child(progress_bar(percent as f32 / 100.0).width(Length::Fill(1.0)))
                    .child(label(format!("{percent}%")).color(Color::TextSecondary));
                let cancel = button("Cancel").on_click(cx.message(Message::Cancel(self.id)));
                (cancel, progress.into())
            }
        };
        let details = column()
            .spacing(6.0)
            .width(Length::Fill(1.0))
            .child(label(&self.name).ellipsis())
            .child(detail);
        row()
            .key(self.id)
            .name(&self.name)
            .padding_xy(12.0, 0.0)
            .spacing(12.0)
            .align(Align::Center)
            .child(details)
            .child(action)
    }
}

#[derive(Default)]
struct Downloads {
    files: Vec<Download>,
    next_id: u64,
    selected: Option<u64>,
    by_name: bool,
    draft: String,
    refresh: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Draft(String),
    Add,
    Select(usize),
    Start(u64),
    Finished(u64, transfer::Outcome),
    Refresh,
    Cancel(u64),
    Sort,
    Clear,
}

impl Downloads {
    fn new() -> Self {
        let mut app = Self::default();
        app.add("Music.mp3".into()).source = transfer::Source::FailOnce;
        app.add("Notes.pdf".into());
        app.add("Photos.zip".into());
        app
    }

    fn add(&mut self, name: String) -> &mut Download {
        let id = self.next_id;
        self.next_id += 1;
        let index = if self.by_name {
            self.files.partition_point(|file| file.name < name)
        } else {
            0
        };
        self.files.insert(
            index,
            Download {
                id,
                name,
                source: transfer::Source::Reliable,
                state: State::Ready,
            },
        );
        &mut self.files[index]
    }

    fn sort(&mut self) {
        if self.by_name {
            self.files.sort_by(|a, b| a.name.cmp(&b.name));
        } else {
            self.files.sort_by_key(|file| std::cmp::Reverse(file.id));
        }
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.files.iter().position(|file| file.id == id)
    }
}

impl Component for Downloads {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Draft(text) => self.draft = text,
            Message::Add => {
                let name = self.draft.trim().to_string();
                if name.is_empty() {
                    return;
                }
                self.draft.clear();
                let file = self.add(name);
                file.start(cx);
                self.selected = Some(file.id);
                cx.focus("draft");
                cx.reveal("files");
            }
            Message::Select(index) => self.selected = Some(self.files[index].id),
            Message::Start(id) => {
                if let Some(index) = self.index(id) {
                    self.files[index].start(cx);
                }
            }
            Message::Cancel(id) => {
                if let Some(index) = self.index(id) {
                    self.files[index].state = State::Canceled;
                }
            }
            Message::Finished(id, result) => {
                if let Some(index) = self.index(id) {
                    self.files[index].state = match result {
                        Ok(()) => State::Complete,
                        Err(error) => State::Failed(error),
                    };
                }
            }
            Message::Refresh => self.refresh = None,
            Message::Sort => {
                self.by_name = !self.by_name;
                self.sort();
            }
            Message::Clear => {
                self.files
                    .retain(|file| !matches!(file.state, State::Complete));
                self.selected = self.selected.filter(|&id| self.index(id).is_some());
            }
        }
        // Sample all transfers in one view update instead of queuing a message per chunk.
        if !self
            .files
            .iter()
            .any(|file| matches!(file.state, State::Running { .. }))
        {
            self.refresh = None;
        } else if self.refresh.is_none() {
            let timer = cx.timer(Duration::from_millis(250));
            self.refresh = Some(cx.spawn(async move {
                timer.await;
                Message::Refresh
            }));
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let add = row()
            .spacing(8.0)
            .child(
                text_field(&self.draft)
                    .id("draft")
                    .name("File name")
                    .placeholder("File name")
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(Message::Draft))
                    .on_key(VirtualKey::Enter, cx.message(Message::Add)),
            )
            .child(
                button("Add")
                    .accent()
                    .enabled(!self.draft.trim().is_empty())
                    .on_click(cx.message(Message::Add)),
            );
        let tools = row()
            .spacing(8.0)
            .child(
                button(if self.by_name {
                    "Newest first"
                } else {
                    "Sort by name"
                })
                .on_click(cx.message(Message::Sort)),
            )
            .child(
                button("Clear completed")
                    .enabled(
                        self.files
                            .iter()
                            .any(|file| matches!(file.state, State::Complete)),
                    )
                    .on_click(cx.message(Message::Clear)),
            );
        let page = column()
            .padding(16.0)
            .spacing(12.0)
            .child(label("Downloads").size(Metric::TitleFontSize))
            .child(
                label("Simulated downloads. Try Music.mp3 to see how retry works.")
                    .wrap()
                    .color(Color::TextSecondary),
            )
            .child(add)
            .child(tools)
            .child(self.list(cx));
        window(page).min_width(360.0).min_height(360.0).into()
    }
}

impl Downloads {
    fn list(&self, cx: &ViewContext<Self>) -> Element {
        if self.files.is_empty() {
            return label("Add a file to start a download.")
                .color(Color::TextSecondary)
                .into();
        }
        cx.list(self.files.len(), 64.0, |app, index, cx| {
            app.files[index].row(cx).into()
        })
        .id("files")
        .name("Files")
        .find(cx.builder(|app, Key(id), _| app.index(id)))
        .selected(self.selected.and_then(|id| self.index(id)))
        .on_select(cx.callback(Message::Select))
        .height(Length::Fill(1.0))
        .into()
    }
}

fn main() -> Result<()> {
    Application::new("Downloads")
        .size(540.0, 480.0)
        .run(Downloads::new())
}
