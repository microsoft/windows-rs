#[cfg(windows)]
mod desktop;

use std::rc::Rc;
use windows_ui_next::*;

#[derive(Default)]
struct Day {
    draft: Rc<String>,
    open: Vec<(u64, String)>,
    done: Vec<(u64, String)>,
    next: u64,
    hide_done: bool,
    confirming: bool,
}

#[derive(Clone)]
enum Message {
    Draft(TextEdit),
    Add,
    Toggle(u64),
    Filter,
    Confirm(bool),
    Clear,
}

impl Day {
    fn add(&mut self, name: String) {
        self.next += 1;
        self.open.insert(0, (self.next, name));
    }

    fn toggle(&mut self, id: u64) {
        if let Ok(i) = self.open.binary_search_by(|(key, _)| id.cmp(key)) {
            let task = self.open.remove(i);
            let at = self.done.partition_point(|(key, _)| *key < id);
            self.done.insert(at, task);
        } else {
            let i = self
                .done
                .binary_search_by_key(&id, |(key, _)| *key)
                .unwrap();
            let task = self.done.remove(i);
            let at = self.open.partition_point(|(key, _)| *key > id);
            self.open.insert(at, task);
        }
    }

    fn example() -> Self {
        let mut day = Self::default();
        for name in [
            "Pick up coffee beans",
            "Send the revised floor plan",
            "Book the train to Portland",
            "Water the herbs",
            "Return the library books",
            "Collect prints from the studio",
            "Walk along the river",
            "Pack for the weekend",
        ] {
            day.add(name.into());
        }
        day.toggle(2);
        day
    }
}

impl Component for Day {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Draft(change) => change.apply(&mut self.draft),
            Message::Add => {
                let name = self.draft.trim();
                if !name.is_empty() {
                    self.add(name.to_owned());
                    Rc::make_mut(&mut self.draft).clear();
                }
            }
            Message::Toggle(id) => self.toggle(id),
            Message::Filter => self.hide_done = !self.hide_done,
            Message::Confirm(open) => self.confirming = open,
            Message::Clear => {
                self.confirming = false;
                self.done.clear();
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let done = self.done.len();
        let left = self.open.len();
        let filter = if self.hide_done {
            "Show completed"
        } else {
            "Hide completed"
        };
        let task = |state: &str, (key, name): &(u64, String)| {
            button(format!("{state}     {name}"))
                .key(*key)
                .on_click(cx.message(Message::Toggle(*key)))
        };
        let mut rows = column()
            .child(heading("Today"))
            .child(label("New task   /   Press Enter to add"))
            .child(field(
                &self.draft,
                cx.callback(Message::Draft),
                cx.message(Message::Add),
            ))
            .child(
                button("+   Add task")
                    .on_click(cx.message(Message::Add))
                    .enabled(!self.draft.trim().is_empty()),
            )
            .child(button(format!("{filter} ({done})")).on_click(cx.message(Message::Filter)))
            .child(label(format!(
                "{left} remaining   /   Select a task to mark it done"
            )))
            .children(self.open.iter().map(|item| task("Open", item)));
        if left == 0 {
            rows = rows.child(label("All caught up."));
        }
        if !self.hide_done && done > 0 {
            rows = rows
                .child(label("Completed   /   Select to reopen"))
                .children(self.done.iter().map(|item| task("Done", item)))
                .child(
                    popup(
                        button("Clear completed"),
                        column()
                            .child(label("Remove all completed tasks?"))
                            .child(button("Cancel").on_click(cx.message(Message::Confirm(false))))
                            .child(button("Remove all").on_click(cx.message(Message::Clear))),
                    )
                    .open(self.confirming, cx.callback(Message::Confirm)),
                );
        }
        rows.into()
    }
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    desktop::run(Day::example())
}

#[cfg(not(windows))]
fn main() {
    let mut driver = Driver::new(Day::example());
    driver.dispatch(Event::Resize(480, 640));
    for row in driver.rows() {
        println!("{}", row.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;

    #[test]
    fn type_submit_filter_and_reopen_without_painting_between_keys() {
        let mut ui = Driver::new(Day::default());
        let tab = Tab { reverse: false };
        for event in [
            Resize(480, 640),
            tab,
            Text('A'),
            Text('🍎'),
            Backspace,
            Text('B'),
            Enter,
        ] {
            ui.dispatch(event);
        }
        assert_eq!(ui.component().open[0].1, "AB");
        assert!(ui.component().draft.is_empty());
        for event in [tab, Enter, tab, Enter] {
            ui.dispatch(event);
        }
        assert!(ui.component().hide_done);
        assert_eq!(ui.component().done[0].1, "AB");
        assert!(!ui.rows().any(|r| r.focused || r.text.contains("AB")));
        for event in [Tab { reverse: true }, Enter, tab, Enter] {
            ui.dispatch(event);
        }
        assert_eq!(ui.component().open[0].1, "AB");
        assert!(ui.rows().any(|r| r.focused && r.text.contains("AB")));
    }

    #[test]
    fn edits_and_keyboard_activation_reveal_the_surviving_focus() {
        let mut ui = Driver::new(Day::example());
        let tab = Tab { reverse: false };
        for event in [Resize(480, 240), tab, Scroll(400)] {
            ui.dispatch(event);
        }
        assert!(!ui.rows().any(|r| r.focused));
        ui.dispatch(Text('x'));
        assert!(ui.rows().any(|r| r.focused && r.text == "x"));
        for event in [tab, tab, tab, Enter] {
            ui.dispatch(event);
        }
        assert!(ui.rows().any(|r| r.focused && r.text.starts_with("Done")));
    }

    #[test]
    fn clicking_a_task_twice_before_submission_never_toggles_its_neighbor() {
        let mut ui = Driver::new(Day::example());
        ui.dispatch(Resize(480, 640));
        ui.render(|_| Ok::<_, ()>(true)).unwrap();
        let y = ui.rows().find(|r| r.text.contains("Pack")).unwrap().top + 10;
        for expected in [true, false] {
            ui.dispatch(Down(55, y));
            ui.dispatch(Up(55, y));
            assert_eq!(
                ui.component()
                    .done
                    .iter()
                    .any(|(_, name)| name.starts_with("Pack")),
                expected
            );
            assert!(
                ui.component()
                    .open
                    .iter()
                    .any(|(_, name)| name.starts_with("Walk"))
            );
        }
    }
}
