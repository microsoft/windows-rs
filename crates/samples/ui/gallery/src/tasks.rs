use super::*;
use std::time::{Duration, Instant};

/// A stopwatch that records laps, and a prime count on a background thread.
#[derive(Default)]
pub struct Tasks {
    /// When the stopwatch started, and the task that refreshes it.
    stopwatch: Option<(Instant, Task)>,
    elapsed: Duration,
    laps: Vec<Duration>,
    /// The running prime count; dropping the task discards its result.
    counting: Option<Task>,
    primes: Option<usize>,
}

#[derive(Clone)]
pub enum TasksMessage {
    Stopwatch,
    Tick,
    Lap,
    Count,
    Counted(usize),
}

const PRIME_LIMIT: usize = 5_000_000;

/// Counts primes with a sieve: enough work to notice on the UI thread.
fn count_primes(limit: usize) -> usize {
    let mut composite = vec![false; limit];
    let mut count = 0;
    for n in 2..limit {
        if !composite[n] {
            count += 1;
            for multiple in (n.saturating_mul(n)..limit).step_by(n) {
                composite[multiple] = true;
            }
        }
    }
    count
}

fn tick(cx: &Context<Tasks>) -> Task {
    let timer = cx.timer(Duration::from_millis(50));
    cx.spawn(async move {
        timer.await;
        TasksMessage::Tick
    })
}

impl Component for Tasks {
    type Message = TasksMessage;

    fn update(&mut self, message: TasksMessage, cx: &Context<Self>) {
        match message {
            TasksMessage::Stopwatch => {
                if self.stopwatch.take().is_none() {
                    self.stopwatch = Some((Instant::now(), tick(cx)));
                    self.elapsed = Duration::ZERO;
                    self.laps.clear();
                }
            }
            TasksMessage::Tick => {
                if let Some((start, task)) = &mut self.stopwatch {
                    self.elapsed = start.elapsed();
                    *task = tick(cx);
                }
            }
            TasksMessage::Lap => {
                if let Some((start, _)) = &self.stopwatch {
                    self.laps.push(start.elapsed());
                }
            }
            TasksMessage::Count => {
                if self.counting.take().is_none() {
                    let work = background(|| count_primes(PRIME_LIMIT));
                    self.counting =
                        Some(cx.spawn(async move { TasksMessage::Counted(work.await) }));
                    self.primes = None;
                }
            }
            TasksMessage::Counted(primes) => {
                self.counting = None;
                self.primes = Some(primes);
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let running = self.stopwatch.is_some();
        card("Stopwatch")
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if running { "Stop" } else { "Start" })
                            .width(Length::Fixed(80.0))
                            .on_click(cx.message(TasksMessage::Stopwatch)),
                    )
                    .child(
                        button("Lap")
                            .enabled(running)
                            .width(Length::Fixed(80.0))
                            .on_click(cx.message(TasksMessage::Lap)),
                    )
                    .child(label(format!("{:.1} s", self.elapsed.as_secs_f32()))),
            )
            .children((!self.laps.is_empty()).then(|| {
                cx.list(self.laps.len(), 24.0, |tasks: &Self, index, _| {
                    let lap = tasks.laps[index].as_secs_f32();
                    label(format!("Lap {}: {lap:.2} s", index + 1)).into()
                })
                .name("Laps")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(96.0))
            }))
            .into()
    }
}

impl Tasks {
    pub fn background_work(&self, cx: &ViewContext<Self>) -> Element {
        card("Prime numbers")
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if self.counting.is_some() {
                            "Stop waiting"
                        } else {
                            "Count primes"
                        })
                        .width(Length::Fixed(120.0))
                        .on_click(cx.message(TasksMessage::Count)),
                    )
                    .child(
                        label(match (self.primes, &self.counting) {
                            (_, Some(_)) => format!("Counting primes below {PRIME_LIMIT}..."),
                            (Some(primes), None) => {
                                format!("{primes} primes below {PRIME_LIMIT}")
                            }
                            (None, None) => String::new(),
                        })
                        .wrap()
                        .live(Politeness::Polite),
                    ),
            )
            .children(self.counting.is_some().then(|| {
                progress_bar(0.0)
                    .indeterminate()
                    .name("Counting primes")
                    .width(Length::Fixed(240.0))
            }))
            .into()
    }
}

#[test]
fn counts_primes_at_the_gallery_limit() {
    assert_eq!(count_primes(PRIME_LIMIT), 348_513);
}
