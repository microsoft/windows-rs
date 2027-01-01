#![windows_subsystem = "windows"]

//! Filter and reorder editable tasks. Each row is keyed by the task, not its position,
//! so moving a task keeps its editor's focus, selection and undo history.

use windows_ui::*;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default, PartialEq)]
enum Filter {
    #[default]
    All,
    Active,
    Completed,
}

#[derive(Default)]
struct Todo {
    draft: String,
    filter: Filter,
    next_id: u64,
    items: Vec<Item>,
}

struct Item {
    id: u64,
    title: String,
    done: bool,
    row: FocusHandle,
}

#[derive(Clone)]
enum Message {
    Draft(String),
    Add,
    Filter(Filter),
    Edit(u64, String),
    Complete(u64, bool),
    MoveToTop(u64),
    Remove(u64),
}

impl Component for Todo {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Draft(text) => self.draft = text,
            Message::Filter(filter) => self.filter = filter,
            Message::Add => {
                if !self.draft.trim().is_empty() {
                    if self.filter == Filter::Completed {
                        self.filter = Filter::All;
                    }
                    self.next_id += 1;
                    let item = Item {
                        id: self.next_id,
                        title: std::mem::take(&mut self.draft),
                        done: false,
                        row: FocusHandle::new(),
                    };
                    cx.focus("draft");
                    cx.reveal(&item.row);
                    self.items.push(item);
                }
            }
            Message::Edit(id, title) => {
                if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
                    item.title = title;
                }
            }
            Message::Complete(id, done) => {
                if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
                    item.done = done;
                }
            }
            Message::MoveToTop(id) => {
                if let Some(index) = self.items.iter().position(|item| item.id == id) {
                    self.items[..=index].rotate_right(1);
                    cx.reveal(&self.items[0].row);
                }
            }
            Message::Remove(id) => self.items.retain(|item| item.id != id),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let remaining = self.items.iter().filter(|item| !item.done).count();
        let count = match remaining {
            1 => "1 task left".to_string(),
            n => format!("{n} tasks left"),
        };
        let header = row()
            .align(Align::Center)
            .child(
                label("Tasks")
                    .size(Metric::TitleFontSize)
                    .width(Length::Fill(1.0)),
            )
            .child(
                label(count)
                    .color(Color::TextSecondary)
                    .live(Politeness::Polite),
            );
        let add = row()
            .spacing(8.0)
            .child(
                text_field(&self.draft)
                    .id("draft")
                    .name("New task")
                    .placeholder("What needs doing?")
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
        let filter = |value, name: &'static str| {
            radio_button(self.filter == value, name).on_select(cx.message(Message::Filter(value)))
        };
        let filters = row()
            .spacing(16.0)
            .roving(Roving::Select)
            .child(filter(Filter::All, "All"))
            .child(filter(Filter::Active, "Active"))
            .child(filter(Filter::Completed, "Completed"));
        let page = column()
            .padding(16.0)
            .spacing(12.0)
            .child(header)
            .child(add)
            .child(filters)
            .child(scroll_view(self.tasks(cx)).height(Length::Fill(1.0)));
        window(page).min_width(360.0).min_height(280.0).into()
    }
}

impl Todo {
    fn tasks(&self, cx: &ViewContext<Self>) -> Stack {
        let mut visible = self
            .items
            .iter()
            .filter(|item| match self.filter {
                Filter::All => true,
                Filter::Active => !item.done,
                Filter::Completed => item.done,
            })
            .peekable();
        if visible.peek().is_none() {
            let hint = match self.filter {
                Filter::All => "Add your first task above.",
                Filter::Active => "No active tasks.",
                Filter::Completed => "No completed tasks.",
            };
            return column()
                .padding(16.0)
                .align(Align::Center)
                .child(label(hint).color(Color::TextSecondary));
        }
        column()
            .spacing(6.0)
            .children(visible.map(|item| item.view(cx)))
    }
}

impl Item {
    fn view(&self, cx: &ViewContext<Todo>) -> Stack {
        let id = self.id;
        let promote = cx.message(Message::MoveToTop(id));
        let color = if self.done {
            Color::TextSecondary
        } else {
            Color::Text
        };
        row()
            .key(id)
            .focus_handle(&self.row)
            .padding(6.0)
            .spacing(4.0)
            .align(Align::Center)
            .corner_radius(Metric::OverlayCornerRadius)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke),
            )
            .child(
                check_box(self.done, "")
                    .name(format!("Complete task {id}"))
                    .on_change(cx.callback(move |done| Message::Complete(id, done))),
            )
            .child(
                text_field(&self.title)
                    .name(format!("Task {id}"))
                    .placeholder("Task name")
                    .style(Style::new().foreground(color))
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(move |title| Message::Edit(id, title)))
                    .on_key(Shortcut::new(VirtualKey::Enter).ctrl(), promote.clone()),
            )
            .child(
                icon_button(icon('\u{E74A}'), "Move to top (Ctrl+Enter)")
                    .name(format!("Move task {id} to top"))
                    .on_click(promote),
            )
            .child(
                icon_button(icon('\u{E74D}'), "Remove")
                    .name(format!("Remove task {id}"))
                    .on_click(cx.message(Message::Remove(id))),
            )
    }
}

fn main() -> Result<()> {
    Application::new("To do")
        .size(480.0, 520.0)
        .run(Todo::default())
}
