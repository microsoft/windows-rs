#![windows_subsystem = "windows"]

use std::time::Duration;
use windows_ui::*;

#[derive(Default)]
struct Timers {
    next_id: u64,
    timers: Vec<Countdown>,
}

struct Countdown {
    id: u64,
    state: State,
}

enum State {
    Ready,
    Running { _task: Task },
    Done,
}

#[derive(Clone)]
enum Action {
    Toggle,
    Finished,
    Close,
}

impl Component for Countdown {
    type Message = Action;

    fn update(&mut self, action: Action, cx: &mut Context<Self>) {
        self.state = match action {
            Action::Toggle if matches!(self.state, State::Running { .. }) => State::Ready,
            Action::Toggle => {
                let delay = cx.timer(Duration::from_secs(3));
                // Leaving Running or closing this child drops the task and cancels the timer.
                State::Running {
                    _task: cx.spawn(async move {
                        delay.await;
                        Action::Finished
                    }),
                }
            }
            Action::Finished => State::Done,
            // The parent handles removal.
            Action::Close => return,
        };
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let (status, action) = match self.state {
            State::Ready => ("Ready", "Start"),
            State::Running { .. } => ("Running", "Cancel"),
            State::Done => ("Done", "Start"),
        };
        row()
            .key(self.id)
            .spacing(12.0)
            .align(Align::Center)
            .width(Length::Fill(1.0))
            .child(label(format!("Timer {}", self.id)))
            .child(label(status).width(Length::Fill(1.0)))
            .child(
                button(action)
                    .name(format!("{action} timer {}", self.id))
                    .on_click(cx.message(Action::Toggle)),
            )
            .child(
                button("Close")
                    .name(format!("Close timer {}", self.id))
                    .on_click(cx.message(Action::Close)),
            )
            .into()
    }
}

#[derive(Clone)]
enum Message {
    Add,
    Reverse,
    Timer(u64, Action),
}

fn route(id: u64) -> impl Fn(Action) -> Message {
    move |action| Message::Timer(id, action)
}

impl Timers {
    fn add(&mut self) {
        self.next_id += 1;
        self.timers.push(Countdown {
            id: self.next_id,
            state: State::Ready,
        });
    }
}

impl Component for Timers {
    type Message = Message;

    fn start(&mut self, _: &mut Context<Self>) {
        self.add();
        self.add();
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Add => self.add(),
            Message::Reverse => self.timers.reverse(),
            Message::Timer(id, action) => {
                let mut matches = self
                    .timers
                    .iter()
                    .enumerate()
                    .filter(|(_, timer)| timer.id == id);
                let Some((index, _)) = matches.next() else {
                    return; // The timer was closed while the message was queued.
                };
                assert!(matches.next().is_none(), "duplicate child id: {id}");
                match action {
                    Action::Close => {
                        self.timers.remove(index);
                    }
                    action => self.timers[index].update(action, &mut cx.child(route(id))),
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .padding(16.0)
            .spacing(12.0)
            .child(label("Each timer runs for three seconds."))
            .child(
                row()
                    .spacing(8.0)
                    .child(button("Add timer").on_click(cx.message(Message::Add)))
                    .child(button("Reverse").on_click(cx.message(Message::Reverse))),
            )
            .child(
                cx.list(self.timers.len(), 48.0, |app, index, cx| {
                    let timer = &app.timers[index];
                    // The index is valid for this view. Messages can outlive it.
                    let mut cx = cx.child(move |app| &app.timers[index], route(timer.id));
                    timer.view(&mut cx)
                })
                .height(Length::Fill(1.0)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Timers")
        .size(480.0, 320.0)
        .run(Timers::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn timers_follow_their_children_across_reorder_and_removal() {
        let mut ui = Harness::new(Timers::default()).size(480.0, 320.0);
        let first = ui.find(Query::name("Start timer 1"));
        ui.click(&first);
        ui.advance(Duration::from_secs(1));
        ui.click(Query::name("Start timer 2"));
        ui.click(Query::name("Reverse"));
        assert!(ui.find(&first).bounds().top > first.bounds().top);
        assert_eq!(ui.find(&first).name(), "Cancel timer 1");
        ui.advance(Duration::from_secs(2));
        assert_eq!(ui.find(&first).name(), "Start timer 1");
        ui.find(Query::name("Cancel timer 2"));
        ui.click(Query::name("Reverse"));
        ui.click(Query::name("Close timer 1"));
        ui.advance(Duration::from_secs(1));
        ui.find(Query::name("Start timer 2"));
        ui.find(Query::name("Done"));
    }

    fn duplicate_timers() -> Harness<Timers> {
        let mut timers = Timers {
            timers: (1..=20)
                .map(|id| Countdown {
                    id,
                    state: State::Ready,
                })
                .collect(),
            next_id: 20,
        };
        timers.timers[19].id = 1;
        Harness::new(timers).size(480.0, 320.0)
    }

    #[test]
    #[should_panic(expected = "duplicate child id")]
    fn a_message_cannot_choose_between_visible_and_offscreen_owners() {
        duplicate_timers().click(Query::name("Start timer 1"));
    }

    #[test]
    #[should_panic(expected = "duplicate child id")]
    fn closing_a_timer_cannot_remove_an_offscreen_duplicate() {
        duplicate_timers().click(Query::name("Close timer 1"));
    }

    #[test]
    fn a_timer_finishes_while_its_row_is_offscreen() {
        let mut ui = Harness::new(Timers::default()).size(480.0, 320.0);
        for _ in 0..10 {
            ui.click(Query::name("Add timer"));
        }
        let first = ui.find(Query::name("Start timer 1"));
        let second = ui.find(Query::name("Start timer 2"));
        ui.click(&second);
        ui.click(&first);
        ui.wheel(&first, -10.0);
        // The focused button stays in the accessibility tree. The other row is evicted.
        assert!(!ui.find(&first).is_visible());
        assert!(ui.try_find(&second).is_none());
        ui.advance(Duration::from_secs(3));
        ui.wheel(Query::name("Start timer 12"), 10.0);
        assert!(ui.find(Query::name("Start timer 1")).is_visible());
        assert!(ui.find(Query::name("Start timer 2")).is_visible());
        assert_eq!(ui.find_all(&Query::name("Done")).len(), 2);
    }

    #[test]
    fn closed_and_cancelled_timers_do_not_report_completion() {
        let mut ui = Harness::new(Timers::default()).size(480.0, 320.0);
        ui.click(Query::name("Start timer 1"));
        ui.click(Query::name("Start timer 2"));
        ui.click(Query::name("Close timer 1"));
        ui.click(Query::name("Add timer"));
        ui.click(Query::name("Cancel timer 2"));
        ui.advance(Duration::from_secs(3));
        assert!(ui.try_find(Query::name("Done")).is_none());
        ui.find(Query::name("Start timer 2"));
        ui.find(Query::name("Start timer 3"));
    }
}
