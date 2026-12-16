#![windows_subsystem = "windows"]

mod model;
mod performance;
mod processes;
mod source;
mod system;

mod bindings {
    #![allow(
        non_snake_case,
        non_camel_case_types,
        non_upper_case_globals,
        dead_code,
        clippy::all
    )]
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

use model::{Model, Selection, Snapshot, SortColumn};
use performance::{CpuView, Metric};
use source::Source;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_text::{TextFormat, Trimming, WordWrapping};
use windows_ui::*;

pub struct Options {
    /// Synthetic data for this many logical processors.
    pub demo: Option<u32>,
    pub replay: Option<String>,
    pub record: Option<String>,
    pub interval: Duration,
    /// Stops sampling after this many snapshots.
    pub frames: Option<u64>,
    /// Exits when sampling stops.
    pub exit: bool,
    pub cpu_view: CpuView,
    /// Starts on the Processes page.
    pub processes: bool,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> std::result::Result<Self, String> {
        let mut options = Self {
            demo: None,
            replay: None,
            record: None,
            interval: Duration::from_secs(1),
            frames: None,
            exit: false,
            cpu_view: CpuView::default(),
            processes: false,
        };
        let mut demo = false;
        let mut processors = 8;
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--demo" => demo = true,
                "--processors" => {
                    processors = value()?.parse().map_err(|_| "Invalid processor count")?;
                    if !(1..=2048).contains(&processors) {
                        return Err("--processors must be from 1 to 2048".into());
                    }
                }
                "--replay" => options.replay = Some(value()?),
                "--record" => options.record = Some(value()?),
                "--interval-ms" => {
                    let ms: u64 = value()?.parse().map_err(|_| "Invalid interval")?;
                    options.interval = Duration::from_millis(ms);
                }
                "--frames" => {
                    options.frames = Some(value()?.parse().map_err(|_| "Invalid frame count")?);
                }
                "--exit" => options.exit = true,
                "--logical" => options.cpu_view = CpuView::Logical,
                "--processes" => options.processes = true,
                other => return Err(format!("Unknown option {other}")),
            }
        }
        if demo && options.replay.is_some() {
            return Err("--demo and --replay cannot be combined".into());
        }
        options.demo = demo.then_some(processors);
        Ok(options)
    }
}

enum Message {
    Sampled(std::result::Result<Option<Snapshot>, String>),
    Pause,
    Page(Page),
    Select(Selection),
    Expand(String, bool),
    Sort(SortColumn),
    Resize(usize, Length),
    CpuView(usize),
}

struct TaskManager {
    model: Model,
    /// Locked only by background reads.
    source: Arc<Mutex<Source>>,
    /// Waits for the interval, then reads the next snapshot.
    sampling: Option<Task>,
    /// Set once the current task has started its read. Pausing cancels only the wait, because
    /// a read consumes replay lines and `--frames`, writes the recording, and can fail.
    reading: Rc<Cell<bool>>,
    interval: Duration,
    exit: bool,
    paused: bool,
    finished: bool,
    error: Option<String>,
    failed: Rc<Cell<bool>>,
    page: Page,
    cpu_view: CpuView,
    /// The widths of the process table's columns.
    widths: [Length; 5],
    format: Rc<TextFormat>,
}

impl TaskManager {
    /// Reads the next snapshot after `delay`. One task does both, so each snapshot is one
    /// message and one frame.
    fn acquire(&mut self, delay: Duration, cx: &Context<Self>) {
        let source = Arc::clone(&self.source);
        let timer = cx.timer(delay);
        let reading = Rc::new(Cell::new(false));
        self.reading = Rc::clone(&reading);
        self.sampling = Some(cx.spawn(async move {
            timer.await;
            reading.set(true);
            Message::Sampled(background(move || source.lock().unwrap().next()).await)
        }));
    }

    fn stop(&mut self, error: Option<String>, cx: &Context<Self>) {
        self.finished = true;
        if error.is_some() {
            self.failed.set(true);
        }
        self.error = error;
        if self.exit {
            cx.exit();
        }
    }
}

impl Component for TaskManager {
    type Message = Message;

    fn start(&mut self, cx: &mut Context<Self>) {
        self.acquire(Duration::ZERO, cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Sampled(result) => {
                self.sampling = None;
                match result.and_then(|snapshot| match snapshot {
                    Some(snapshot) => self.model.apply(snapshot).map(|()| true),
                    None => Ok(false),
                }) {
                    Ok(true) if self.paused => {}
                    Ok(true) => self.acquire(self.interval, cx),
                    Ok(false) => self.stop(None, cx),
                    Err(error) => self.stop(Some(error), cx),
                }
            }
            Message::Pause => {
                self.paused = !self.paused;
                if self.paused {
                    if !self.reading.get() {
                        self.sampling = None;
                    }
                } else if !self.finished && self.sampling.is_none() {
                    self.acquire(Duration::ZERO, cx);
                }
            }
            Message::Page(page) => self.page = page,
            Message::Select(selection) => self.model.selected = Some(selection),
            Message::Expand(name, open) => self.model.expand(&name, open),
            Message::Sort(column) => self.model.sort_by(column),
            Message::Resize(column, width) => self.widths[column] = width,
            Message::CpuView(index) => {
                self.cpu_view = if index == 0 {
                    CpuView::Overall
                } else {
                    CpuView::Logical
                };
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let history = &self.model.history;
        let pages = [
            Page::Processes,
            Page::Performance(Metric::Cpu),
            Page::Performance(Metric::Memory),
        ]
        .map(|page| {
            let selected = page == self.page;
            let (title, summary) = match page {
                Page::Processes => ("Processes", format!("{}", self.model.processes.len())),
                Page::Performance(metric) => (metric.label(), metric.summary(history)),
            };
            column()
                .padding_xy(12.0, 8.0)
                .spacing(2.0)
                .corner_radius(4.0)
                .selected(selected)
                .style(if selected {
                    Style::new().fill(Color::SubtleFillPressed)
                } else {
                    Style::new()
                })
                .hover(Style::new().fill(Color::SubtleFillHover))
                .on_click(cx.callback(move |()| Message::Page(page)))
                .role(Role::Tab(selected))
                .name(title)
                .value(summary.clone())
                .child(label(title).size(16.0))
                .child(label(summary).size(12.0).color(Color::TextSecondary))
        });
        let status = match (&self.error, self.finished, self.paused) {
            (Some(error), ..) => error.clone(),
            (None, true, _) => "Sampling stopped".into(),
            (None, false, true) => "Paused".into(),
            (None, false, false) => String::new(),
        };
        let mut toolbar = row().spacing(12.0).align(Align::Center);
        if self.page == Page::Performance(Metric::Cpu) {
            toolbar = toolbar.child(
                tabs(
                    ["Overall", "Logical processors"],
                    usize::from(self.cpu_view == CpuView::Logical),
                )
                .on_select(cx.callback(Message::CpuView)),
            );
        }
        toolbar = toolbar
            .child(label(status).ellipsis().width(Length::Fill(1.0)))
            .child(
                button(if self.paused { "Resume" } else { "Pause" })
                    .enabled(!self.finished)
                    .on_click(cx.callback(|()| Message::Pause)),
            );
        let content = match self.page {
            Page::Processes => column()
                .width(Length::Fill(1.0))
                .spacing(8.0)
                .child(label("Processes").size(28.0))
                .child(toolbar)
                .child(processes::table_view(&self.model, &self.widths, cx)),
            Page::Performance(metric) => self.performance(metric, toolbar),
        };

        row()
            .padding(16.0)
            .spacing(16.0)
            .child(
                column()
                    .width(Length::Fixed(160.0))
                    .spacing(4.0)
                    .roving(Roving::Select)
                    .role(Role::TabList)
                    .children(pages),
            )
            .child(content)
            .into()
    }
}

impl TaskManager {
    fn performance(&self, metric: Metric, toolbar: Stack) -> Stack {
        let history = &self.model.history;
        let caption = |text: &str| label(text).size(12.0).color(Color::TextSecondary);
        column()
            .width(Length::Fill(1.0))
            .spacing(8.0)
            .child(
                row()
                    .child(label(metric.label()).size(28.0).width(Length::Fill(1.0)))
                    .child(label(metric.summary(history)).size(28.0)),
            )
            .child(toolbar)
            .child(
                row()
                    .child(caption("Usage over 60 seconds").width(Length::Fill(1.0)))
                    .child(caption("100%")),
            )
            .child(performance::chart(
                history,
                metric,
                self.cpu_view,
                &self.format,
            ))
            .child(
                row()
                    .child(caption("60 seconds ago").width(Length::Fill(1.0)))
                    .child(caption("Latest sample")),
            )
            .child(label(performance::description(history, metric, self.cpu_view)).wrap())
    }
}

/// The page shown beside the navigation.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Processes,
    Performance(Metric),
}
fn main() -> Result<()> {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => fail(&error),
    };
    let source = Source::open(&options).unwrap_or_else(|error| fail(&error));
    let failed = Rc::new(Cell::new(false));
    let format = TextFormat::new("Segoe UI", 12.0)
        .with_word_wrapping(WordWrapping::NoWrap)
        .with_trimming(Trimming::Character);
    Application::new("Task Manager")
        .size(960.0, 640.0)
        .run(TaskManager {
            model: Model::default(),
            source: Arc::new(Mutex::new(source)),
            sampling: None,
            reading: Rc::default(),
            interval: options.interval,
            exit: options.exit,
            paused: false,
            finished: false,
            error: None,
            failed: Rc::clone(&failed),
            page: if options.processes {
                Page::Processes
            } else {
                Page::Performance(Metric::Cpu)
            },
            cpu_view: options.cpu_view,
            widths: processes::WIDTHS,
            format: Rc::new(format),
        })?;
    if failed.get() {
        std::process::exit(1);
    }
    Ok(())
}

fn fail(error: &str) -> ! {
    eprintln!("{error}");
    std::process::exit(2);
}
