#![windows_subsystem = "windows"]

//! Stresses processors and memory, as `crates/samples/reactor/maxcpu` does. The memory worker
//! reports its progress through a channel that keeps only the latest value (`latest.rs`), and
//! the component keeps one wait for it in flight: each report arrives as one message and the
//! next wait starts in `update`, so a worker that reports faster than the window draws costs one
//! update per turn. Dropping the component drops the workers, which join their threads.
//!
//! Not yet ported: the Acrylic backdrop, which windows-ui cannot declare.

mod bindings {
    #![allow(
        non_snake_case,
        non_camel_case_types,
        non_upper_case_globals,
        clippy::all
    )]
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

mod latest;
mod load;
mod memory;

use latest::{Reports, latest};
use load::Load;
use memory::Memory;
use windows_ui::*;

/// What the memory worker last reported.
struct Status {
    blocks: usize,
    error: Option<String>,
}

struct MaxCpu {
    processors: usize,
    load: Load,
    memory: Memory,
    reports: Reports<Status>,
    listening: Option<Task>,
    memory_target: usize,
    memory_allocated: usize,
    memory_error: Option<String>,
    always_on_top: bool,
}

enum Message {
    Processors(usize),
    Memory(usize),
    /// The worker's latest report, or `None` once it has ended.
    Status(Option<Status>),
    AlwaysOnTop(bool),
}

impl MaxCpu {
    fn new(processors: usize) -> Self {
        let (reporter, reports) = latest();
        Self {
            processors,
            load: Load::new(processors),
            memory: Memory::new(move |blocks, error| reporter.set(Status { blocks, error })),
            reports,
            listening: None,
            memory_target: 0,
            memory_allocated: 0,
            memory_error: None,
            always_on_top: false,
        }
    }

    fn listen(&mut self, cx: &mut Context<Self>) {
        let next = self.reports.next();
        self.listening = Some(cx.spawn(async move { Message::Status(next.await) }));
    }
}

impl Component for MaxCpu {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        self.listen(cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Processors(count) => self.load.set(count),
            Message::Memory(blocks) => {
                self.memory_target = blocks;
                self.memory_error = None;
                self.memory.set(blocks);
            }
            Message::Status(Some(status)) => {
                self.memory_allocated = status.blocks;
                self.memory_error = status.error;
                self.listen(cx);
            }
            Message::Status(None) => self.listening = None,
            Message::AlwaysOnTop(value) => self.always_on_top = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let detail = self
            .memory_error
            .as_deref()
            .unwrap_or("0-16 GB in 256 MB steps. Lower to release memory.");
        let content = column()
            .padding(24.0)
            .spacing(16.0)
            .child(
                label("")
                    .size(Metric::SubtitleFontSize)
                    .span(
                        span(format!(
                            "Stressing processors: {} of {}",
                            self.load.active(),
                            self.processors
                        ))
                        .bold(),
                    )
                    .id("status"),
            )
            .child(
                slider(self.load.active() as f64, 0.0..=self.processors as f64)
                    .step(1.0)
                    .on_change(
                        cx.callback(|value: f64| Message::Processors(value.round() as usize)),
                    )
                    .id("processors")
                    .name("Processors to stress"),
            )
            .child(
                label("")
                    .size(Metric::SubtitleFontSize)
                    .span(
                        span(format!(
                            "Memory: {} / {} MB",
                            self.memory_allocated * memory::BLOCK_MB,
                            self.memory_target * memory::BLOCK_MB,
                        ))
                        .bold(),
                    )
                    .id("memory-status"),
            )
            .child(
                slider(
                    (self.memory_target * memory::BLOCK_MB) as f64,
                    0.0..=(memory::MAX_BLOCKS * memory::BLOCK_MB) as f64,
                )
                .step(memory::BLOCK_MB as f64)
                .on_change(cx.callback(|value: f64| {
                    Message::Memory((value / memory::BLOCK_MB as f64).round() as usize)
                }))
                .id("memory")
                .name("Memory to allocate in MB"),
            )
            .child(
                label(detail)
                    .max_lines(2)
                    .tooltip(detail)
                    .id("memory-detail"),
            )
            .child(
                check_box(self.always_on_top, "Always on top")
                    .on_change(cx.callback(Message::AlwaysOnTop))
                    .id("always-on-top"),
            );
        window(content)
            .min_width(440.0)
            .min_height(340.0)
            .max_height(340.0)
            .minimizable(false)
            .maximizable(false)
            .always_on_top(self.always_on_top)
            .into()
    }
}

fn main() -> Result<()> {
    let processors = std::thread::available_parallelism().unwrap().get();
    Application::new("Max CPU")
        .size(440.0, 340.0)
        .run(MaxCpu::new(processors))
}
