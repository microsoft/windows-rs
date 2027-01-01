#![windows_subsystem = "windows"]

#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    dead_code,
    clippy::upper_case_acronyms
)]
mod bindings;
mod dashboard;
mod end;
mod finder;
mod inspect;
mod metadata;
mod model;
mod properties;
mod settings;
mod source;
mod system;

use model::{Arrangement, Column, Model, Selection, Snapshot};
use source::{Options, Source};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_ui::*;

const MAIN_WINDOW: u64 = 0;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

fn parse(mut args: impl Iterator<Item = String>) -> std::result::Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => options.demo = Some(24),
            "--frames" => {
                let value = args.next().ok_or("Missing value for --frames")?;
                options.frames = Some(value.parse().map_err(|_| "Invalid frame count")?);
            }
            _ => return Err(format!("Unknown option {arg}")),
        }
    }
    Ok(options)
}

enum Message {
    Close(Placement),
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
    ClearSearch,
    Search(String),
    Arrange(usize),
    Select(Option<Selection>),
    Properties(model::ProcessId),
    CloseProperties(u64),
    AskEnd(u64, model::ProcessId),
    ConfirmEnd(model::ProcessId),
    DismissEnd,
    CommandLine(u64, Option<String>),
    Inspect(Option<usize>),
    Expand(Selection, bool),
    Sort(Column),
    Resize(usize, ColumnWidth),
}

struct Monitor {
    icon: ImageSource,
    model: Model,
    outline: Option<finder::Outline>,
    finder_point: Rc<Cell<Option<u32>>>,
    unavailable: bool,
    search_generation: u64,
    mode: Mode,
    settings: Option<String>,
    catalog: metadata::Catalog,
    properties: Vec<properties::Properties>,
    end: Option<end::Prompt>,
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
}

impl Monitor {
    fn new(options: Options) -> Self {
        Self {
            icon: ImageSource::decode(include_bytes!(concat!(env!("OUT_DIR"), "/pulse.png")))
                .unwrap(),
            model: Model::default(),
            outline: None,
            finder_point: Rc::default(),
            unavailable: false,
            search_generation: 0,
            mode: if options.demo.is_some() {
                Mode::Demo
            } else {
                Mode::Live
            },
            settings: None,
            catalog: metadata::Catalog::default(),
            properties: Vec::new(),
            end: None,
            history_age: None,
            performance: false,
            resource: dashboard::Resource::Processor,
            smooth: false,
            received: None,
            source: Arc::new(Mutex::new(Source::new(&options))),
            sampling: None,
            reading: Rc::default(),
            paused: false,
            stopped: None,
            widths: dashboard::COLUMNS.map(|(_, width)| width),
        }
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

        for window in &mut self.properties {
            window.update(&self.model);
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

    fn start(&mut self, cx: &mut Context<Self>) {
        self.sample(Duration::ZERO, cx);
    }

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        if !matches!(
            message,
            Message::Sampled(_)
                | Message::Loaded(_)
                | Message::Inspect(_)
                | Message::CommandLine(..)
        ) {
            self.unavailable = false;
        }
        match message {
            Message::Close(placement) => {
                if let Some(path) = &self.settings {
                    _ = settings::save(path, self, placement);
                }
                cx.exit();
            }
            Message::Sampled(result) => self.sampled(result, cx),
            Message::Properties(id) => {
                if id.created.is_some()
                    && let Some(process) = self.model.processes.get(&id)
                {
                    if !self.properties.iter().any(|p| p.process.key == process.key) {
                        self.properties.push(properties::Properties::new(
                            Rc::clone(process),
                            self,
                            cx,
                        ));
                    }
                    cx.activate(process.key);
                }
            }
            Message::CloseProperties(key) => {
                if self.end.as_ref().is_some_and(|prompt| prompt.owner == key) {
                    self.end = None;
                }
                self.properties.retain(|p| p.process.key != key);
            }
            Message::AskEnd(owner, id) => self.ask_end(owner, id),
            Message::ConfirmEnd(id) => self.confirm_end(id),
            Message::DismissEnd => self.end = None,
            Message::CommandLine(key, line) => {
                if let Some(window) = self.properties.iter_mut().find(|p| p.process.key == key) {
                    window.loaded(line);
                }
            }
            Message::Loaded(batch) => {
                for window in &mut self.properties {
                    window.metadata(&batch);
                }
                self.catalog.install(batch, &mut self.model);
                // Processes may have arrived during the read, even on the last sample.
                if self.mode == Mode::Live {
                    self.catalog.load(&self.model, cx);
                }
            }
            Message::Pause => {
                self.paused = !self.paused;
                // An in-flight read advances the sampler even if we discard its result.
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
            Message::ClearSearch => {
                // Clear as an edit so Ctrl+Z restores the query.
                let all = std::iter::once(0..self.model.filter.len());
                cx.replace_text("search", all, "");
                cx.focus("search");
            }
            Message::Search(text) => {
                // A new query starts a fresh viewport. Sampling keeps the current one.
                if text != self.model.filter {
                    self.show_performance(false);
                    self.search_generation += 1;
                    self.catalog.search(&mut self.model, text);
                }
            }
            Message::Arrange(index) => {
                self.model.arrange(Arrangement::ALL[index]);
                cx.reveal("processes");
            }
            Message::Select(item) => self.model.selected = item,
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
    let options = parse(std::env::args().skip(1)).unwrap_or_else(|error| {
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
    let mut app = Monitor::new(options);
    let mut application = Application::new("Pulse").size(1080.0, 720.0);
    if let Some(placement) = settings::load(settings::KEY, &mut app) {
        application = application.placement(placement);
    }
    application.run(app)
}

#[cfg(test)]
mod tests;
