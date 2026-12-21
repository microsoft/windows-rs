#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Todo {
    draft: String,
    next_id: u64,
    items: Vec<Item>,
}

struct Item {
    id: u64,
    title: String,
    done: bool,
}

#[derive(Clone)]
enum Message {
    Draft(String),
    Add,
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
            Message::Add => {
                if !self.draft.trim().is_empty() {
                    self.next_id += 1;
                    self.items.push(Item {
                        id: self.next_id,
                        title: std::mem::take(&mut self.draft),
                        done: false,
                    });
                    cx.focus("draft");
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
                }
            }
            Message::Remove(id) => self.items.retain(|item| item.id != id),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let add = row()
            .spacing(8.0)
            .child(
                text_field(self.draft.clone())
                    .id("draft")
                    .name("New task")
                    .placeholder("What needs doing?")
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(Message::Draft))
                    .on_key(VirtualKey::Enter, cx.message(Message::Add)),
            )
            .child(
                button("Add")
                    .enabled(!self.draft.trim().is_empty())
                    .on_click(cx.message(Message::Add)),
            );
        let tasks = column()
            .spacing(8.0)
            .children(self.items.iter().map(|item| {
                let id = item.id;
                let promote = cx.message(Message::MoveToTop(id));
                // Keep the editor's focus and selection with the task, not its position.
                row()
                    .key(id)
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        check_box(item.done, "")
                            .name(format!("Complete task {id}"))
                            .on_change(cx.callback(move |done| Message::Complete(id, done))),
                    )
                    .child(
                        text_field(item.title.clone())
                            .name(format!("Task {id}"))
                            .width(Length::Fill(1.0))
                            .on_change(cx.callback(move |title| Message::Edit(id, title)))
                            .on_key(Shortcut::new(VirtualKey::Enter).ctrl(), promote.clone()),
                    )
                    .child(
                        button("Move to top")
                            .name(format!("Move task {id} to top"))
                            .on_click(promote),
                    )
                    .child(
                        button("Remove")
                            .name(format!("Remove task {id}"))
                            .on_click(cx.message(Message::Remove(id))),
                    )
            }));
        column()
            .padding(16.0)
            .spacing(12.0)
            .child(add)
            .child(label("Press Ctrl+Enter while editing to move a task to the top.").wrap())
            .child(scroll_view(tasks).height(Length::Fill(1.0)))
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("To do")
        .size(520.0, 360.0)
        .run(Todo::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn editing_follows_the_item_when_it_moves() {
        let mut ui = Harness::new(Todo::default()).size(520.0, 360.0);
        ui.focus(Query::name("New task"));
        for title in ["Milk", "Bread"] {
            ui.type_text(title);
            ui.key(VirtualKey::Enter);
        }
        let bread = ui.find(Query::name("Task 2"));
        ui.focus(&bread);
        ui.key(VirtualKey::Home);
        ui.key(Shortcut::new(VirtualKey::Right).shift());
        ui.key(Shortcut::new(VirtualKey::Enter).ctrl());
        assert_eq!(ui.component().items[0].title, "Bread");
        assert_eq!(ui.find(&bread).name(), "Task 2");
        assert!(ui.find(&bread).is_focused());
        assert_eq!(ui.find(&bread).selection(), Some(0..1));
        ui.type_text("T");
        ui.click(Query::name("Complete task 2"));
        ui.click(Query::name("Remove task 1"));
        let app = ui.component();
        assert_eq!(app.items.len(), 1);
        assert_eq!(app.items[0].title, "Tread");
        assert!(app.items[0].done);
    }
}
