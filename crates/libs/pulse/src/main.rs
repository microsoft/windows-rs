#![windows_subsystem = "windows"]

mod dashboard;
mod finder;
mod inspect;
mod metadata;
mod model;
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

use model::{Arrangement, Column, Model, Selection, Snapshot};
use source::{Options, Source};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_ui::*;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

fn parse(mut args: impl Iterator<Item = String>) -> std::result::Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("Missing value for {arg}"))
        };
        match arg.as_str() {
            "--demo" => options.demo = Some(24),
            "--record" => options.record = Some(value()?),
            "--replay" => options.replay = Some(value()?),
            "--frames" => {
                options.frames = Some(value()?.parse().map_err(|_| "Invalid frame count")?);
            }
            _ => return Err(format!("Unknown option {arg}")),
        }
    }
    if options.demo.is_some() && options.replay.is_some() {
        return Err("--demo and --replay cannot be combined".into());
    }
    Ok(options)
}

enum Message {
    Sampled(std::result::Result<Option<Snapshot>, String>),
    Loaded(metadata::Batch),
    Pause,
    Performance(bool),
    Resource(dashboard::Resource),
    Smooth(bool),
    Find,
    Aim(Option<finder::Target>),
    Found(model::ProcessId),
    Unavailable,
    OpenFirst,
    Search(String),
    Arrange(usize),
    Select(Selection),
    CloseDetails,
    Inspect(Option<usize>),
    Expand(Selection, bool),
    Sort(Column),
    Resize(usize, ColumnWidth),
}

struct Monitor {
    model: Model,
    outline: Option<finder::Outline>,
    finder_point: Rc<Cell<Option<u32>>>,
    unavailable: bool,
    search_generation: u64,
    mode: Mode,
    catalog: metadata::Catalog,
    history_age: Option<usize>,
    performance: bool,
    resource: dashboard::Resource,
    smooth: bool,
    received: Option<Instant>,
    source: Arc<Mutex<Source>>,
    sampling: Option<Task>,
    reading: Rc<Cell<bool>>,
    paused: bool,
    stopped: Option<String>,
    widths: [ColumnWidth; dashboard::COLUMNS.len()],
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Live,
    Demo,
    Replay,
}

impl Monitor {
    fn new(options: Options) -> std::result::Result<Self, String> {
        let source = Source::open(&options)?;
        Ok(Self {
            model: Model::default(),
            outline: None,
            finder_point: Rc::default(),
            unavailable: false,
            search_generation: 0,
            mode: if options.demo.is_some() {
                Mode::Demo
            } else if options.replay.is_some() {
                Mode::Replay
            } else {
                Mode::Live
            },
            catalog: metadata::Catalog::default(),
            history_age: None,
            performance: false,
            resource: dashboard::Resource::Processor,
            smooth: false,
            received: None,
            source: Arc::new(Mutex::new(source)),
            sampling: None,
            reading: Rc::default(),
            paused: false,
            stopped: None,
            widths: dashboard::COLUMNS.map(|(_, width)| width),
        })
    }

    fn show_performance(&mut self, show: bool) {
        self.outline = None;
        self.performance = show;
        self.history_age = None;
    }

    fn sample(&mut self, delay: Duration, cx: &Context<Self>) {
        let timer = cx.timer(delay);
        let source = Arc::clone(&self.source);
        let reading = Rc::clone(&self.reading);
        let read = if self.received.is_none() {
            Source::first_snapshot
        } else {
            Source::next_snapshot
        };
        self.sampling = Some(cx.spawn(async move {
            timer.await;
            reading.set(true);
            Message::Sampled(background(move || read(&mut source.lock().unwrap())).await)
        }));
    }

    fn sampled(
        &mut self,
        result: std::result::Result<Option<Snapshot>, String>,
        cx: &Context<Self>,
    ) {
        self.sampling = None;
        self.reading.set(false);
        let mut snapshot = match result {
            Ok(Some(snapshot)) => snapshot,
            Ok(None) => {
                self.stopped = Some("Sampling stopped".into());
                return;
            }
            Err(error) => {
                self.stopped = Some(error);
                return;
            }
        };

        // PID 0 measures unused CPU capacity, not work done by an application.
        snapshot.processes.retain(|p| p.pid != 0);
        let observed = snapshot.system.is_some();
        if let Err(error) = self.model.apply(snapshot) {
            self.stopped = Some(error);
            return;
        }

        let first = self.received.is_none();
        if observed || first {
            self.received = Some(cx.now());
        }
        self.catalog.refresh(&mut self.model, self.mode, cx);
        if !self.paused {
            let delay = if self.mode == Mode::Live && first && !observed {
                Duration::ZERO
            } else {
                SAMPLE_INTERVAL
            };
            self.sample(delay, cx);
        }
    }
}

impl Component for Monitor {
    type Message = Message;

    fn theme(&self) -> &Theme {
        &dashboard::THEME
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.sample(Duration::ZERO, cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        if !matches!(
            message,
            Message::Sampled(_) | Message::Loaded(_) | Message::Inspect(_)
        ) {
            self.unavailable = false;
        }
        match message {
            Message::Sampled(result) => self.sampled(result, cx),
            Message::Loaded(batch) => {
                self.catalog.install(batch, &mut self.model);
                // Processes may have arrived during the read, even on the last sample.
                if self.mode == Mode::Live {
                    self.catalog.load(&self.model, cx);
                }
            }
            Message::Pause => {
                self.paused = !self.paused;
                // A read already in flight consumes a replay line and may write a recording.
                if self.paused && !self.reading.get() {
                    self.sampling = None;
                } else if !self.paused && self.sampling.is_none() && self.stopped.is_none() {
                    // An early live read only updates processes and postpones the next
                    // system reading by a full second, leaving a gap in every chart.
                    let delay = if self.mode == Mode::Live
                        && self.model.history.latest.is_some()
                        && let Some(last) = self.received
                    {
                        (last + SAMPLE_INTERVAL).saturating_duration_since(cx.now())
                    } else {
                        Duration::ZERO
                    };
                    self.sample(delay, cx);
                }
            }
            Message::Performance(show) => self.show_performance(show),
            Message::Smooth(on) => self.smooth = on,
            Message::Resource(resource) => {
                self.resource = resource;
                self.history_age = None;
            }
            Message::Aim(target) => {
                self.outline = target.and_then(finder::Outline::new);
                self.unavailable = target.is_some() && self.outline.is_none();
            }
            Message::Unavailable => {
                self.outline = None;
                self.unavailable = true;
            }
            Message::Found(id) => {
                if self.model.locate(id) {
                    self.show_performance(false);
                    cx.focus("processes");
                    cx.reveal("processes");
                } else {
                    self.outline = None;
                    self.unavailable = true;
                }
            }
            Message::Find => {
                self.show_performance(false);
                cx.focus("search");
                cx.select_text("search", 0..self.model.filter.len());
            }
            Message::OpenFirst => {
                self.show_performance(false);
                if let Some(row) = self.model.rows.iter().find(|row| match &row.item {
                    model::Item::Process(process) => self.model.matches(process),
                    model::Item::Group(_) => true,
                }) {
                    self.model.selected = Some(row.item.selection());
                    cx.focus("processes");
                }
            }
            Message::Search(text) => {
                // A new query starts a fresh viewport. Sampling keeps the current one.
                if text != self.model.filter {
                    self.show_performance(false);
                    if text.is_empty() {
                        cx.focus("search");
                    }
                    self.search_generation += 1;
                    self.catalog.search(&mut self.model, text);
                }
            }
            Message::Arrange(index) => {
                self.model.arrange(Arrangement::ALL[index]);
                cx.reveal("processes");
            }
            Message::Select(item) => {
                self.model.selected = Some(item);
                // Opening details reduces the viewport after the pointer hit the row.
                cx.reveal("processes");
            }
            Message::CloseDetails => {
                self.model.selected = None;
                cx.focus("processes");
            }
            Message::Inspect(age) => self.history_age = age,
            Message::Expand(item, open) => self.model.expand(&item, open),
            Message::Sort(column) => {
                self.model.sort_by(column);
                cx.reveal("processes");
            }
            Message::Resize(index, width) => self.widths[index] = width,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        dashboard::view(self, cx)
    }
}

fn main() -> Result<()> {
    let app = parse(std::env::args().skip(1))
        .and_then(Monitor::new)
        .unwrap_or_else(|error| {
            let text = windows_core::HSTRING::from(error);
            unsafe {
                bindings::MessageBoxW(
                    std::ptr::null_mut(),
                    windows_core::PCWSTR(text.as_ptr()),
                    windows_core::w!("Pulse"),
                    bindings::MB_ICONERROR as u32,
                );
            }
            std::process::exit(2);
        });
    Application::new("Pulse").size(1080.0, 720.0).run(app)
}

#[cfg(test)]
mod tests;
