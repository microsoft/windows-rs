//! Drives repeated Reactor updates over a large keyed tree to measure framework and binding cost.

use std::time::Instant;
use windows_reactor::*;

const ROWS: u64 = 400;
const ITERATIONS: u64 = 300;
const CHURN: u64 = 10;
const REBUILD_EVERY: u64 = 50;

struct Stress {
    iteration: u64,
    next_id: u64,
    rows: Vec<u64>,
    start: Instant,
}

#[derive(Clone)]
enum Message {
    Tick,
    Finish,
    Clicked(u64),
}

impl Component for Stress {
    type Message = Message;
    type Input = ();

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        Self {
            iteration: 0,
            next_id: ROWS,
            rows: (0..ROWS).collect(),
            start: Instant::now(),
        }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Clicked(id) => self.rows.retain(|row| *row != id),
            Message::Finish => {
                let elapsed = self.start.elapsed();
                println!(
                    "{ITERATIONS} iterations in {:.0} ms ({:.2} ms/iteration)",
                    elapsed.as_secs_f64() * 1000.0,
                    elapsed.as_secs_f64() * 1000.0 / ITERATIONS as f64
                );
                assert!(context.close_window());
            }
            Message::Tick => {
                self.iteration += 1;
                if self.iteration.is_multiple_of(REBUILD_EVERY) {
                    self.rows = (self.next_id..self.next_id + ROWS).collect();
                    self.next_id += ROWS;
                } else {
                    self.rows.rotate_left(1);
                    if self.iteration.is_multiple_of(5) {
                        self.rows.drain(..CHURN as usize);
                        self.rows.extend(self.next_id..self.next_id + CHURN);
                        self.next_id += CHURN;
                    }
                }
            }
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        let iteration = self.iteration;
        // Effects run after the native update, so the last one follows every applied iteration.
        let next = context.message(if iteration < ITERATIONS {
            Message::Tick
        } else {
            Message::Finish
        });
        context.use_effect("tick", iteration, move || {
            next.call(());
            None
        });
        let rows = self.rows.iter().map(|&id| {
            keyed(
                id,
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(4.0)
                    .children((
                        TextBlock::new()
                            .text(format!("Row {id} at {iteration}"))
                            .width(160.0),
                        CheckBox::new()
                            .is_checked((id + iteration) % 2 == 0)
                            .content("Done"),
                        Button::new()
                            .on_click(context.message(Message::Clicked(id)))
                            .content(format!("Open {}", id % 7)),
                        ProgressBar::new()
                            .maximum(100.0)
                            .value(((id + iteration) % 100) as f64)
                            .width(80.0),
                        TextBox::new().text(format!("{}", id + iteration / 4)),
                    )),
            )
        });
        ScrollViewer::new()
            .content(StackPanel::new().keyed_children(rows))
            .into()
    }
}

fn main() {
    App::run_component::<Stress>(()).unwrap();
}
