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
            Message::Sampled(result) => {
                self.sampling = None;
                self.reading.set(false);
                match result.and_then(|sample| {
                    sample
                        .map(|mut snapshot| {
                            // PID 0 measures unused CPU capacity, not work done by an application.
                            snapshot.processes.retain(|p| p.pid != 0);
                            let observed = snapshot.system.is_some();
                            self.model.apply(snapshot)?;
                            Ok(observed)
                        })
                        .transpose()
                }) {
                    Ok(Some(observed)) => {
                        let preview =
                            self.mode == Mode::Live && self.received.is_none() && !observed;
                        if observed || self.received.is_none() {
                            self.received = Some(cx.now());
                        }
                        self.catalog.refresh(&mut self.model, self.mode, cx);
                        if !self.paused {
                            self.sample(
                                if preview {
                                    Duration::ZERO
                                } else {
                                    SAMPLE_INTERVAL
                                },
                                cx,
                            );
                        }
                    }
                    Ok(None) => self.stopped = Some("Sampling stopped".into()),
                    Err(error) => self.stopped = Some(error),
                }
            }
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
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn demo() -> Harness<Monitor> {
        let options = Options {
            demo: Some(8),
            ..Default::default()
        };
        let mut ui = Harness::new(Monitor::new(options).unwrap()).size(1000.0, 680.0);
        ui.wait_until(Duration::from_secs(10), |app| {
            !app.model.processes.is_empty()
        });
        ui
    }

    #[test]
    fn finding_a_window_reveals_its_process_through_search_and_collapsed_rows() {
        let mut ui = demo();
        assert!(ui.try_find(Query::name("Find window's process")).is_none());
        let id = |pid| {
            *ui.component()
                .model
                .processes
                .keys()
                .find(|id| id.pid == pid)
                .unwrap()
        };
        let (root, edge, child) = (id(100), id(104), id(184));
        ui.click(Query::name("Tree"));
        for parent in [edge, root] {
            ui.send(Message::Expand(Selection::Process(parent), false));
        }
        ui.send(Message::Search("no matches".into()));
        ui.click(Query::name("Performance"));
        ui.send(Message::Found(child));
        assert!(ui.component().model.filter.is_empty());
        assert!(ui.find(Query::name("PID 184")).is_visible());
        assert_eq!(ui.focused().unwrap().selected(), Some(true));

        ui.click(Query::name("Groups"));
        ui.send(Message::Found(edge));
        assert!(ui.find(Query::name("PID 104")).is_visible());
        assert_eq!(ui.focused().unwrap().selected(), Some(true));
        ui.send(Message::Search("104".into()));
        ui.send(Message::Found(edge));
        assert_eq!(ui.component().model.filter, "104");
        ui.click(Query::name("Performance"));
        ui.send(Message::Found(model::ProcessId {
            created: Some(999),
            ..child
        }));
        assert!(ui.find(Query::name("Smooth graphs")).is_visible());
        assert!(ui.find(Query::name("Unavailable")).is_visible());
        assert_eq!(ui.component().model.filter, "104");
        assert_eq!(
            ui.component().model.selected,
            Some(Selection::Process(edge))
        );
    }

    #[test]
    fn the_live_finder_cancels_without_changing_the_page_or_search() {
        let mut ui = Harness::new(Monitor::new(Options::default()).unwrap())
            .size(800.0, 420.0)
            .scale(1.5);
        ui.send(Message::Search("no matches".into()));
        assert!(ui.try_find(Query::name("Live")).is_none());
        let search = ui.find(Query::name("Search processes")).bounds();
        let pause = ui.find(Query::name("Pause")).bounds();
        let initial = ui.find(Query::name("Find window's process")).bounds();
        assert!(search.right <= initial.left && initial.right <= pause.left);
        assert_eq!((initial.top, initial.bottom), (search.top, search.bottom));
        assert_eq!((pause.top, pause.bottom), (search.top, search.bottom));
        assert_eq!(pause.width(), initial.width());
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Pause"));
        assert_eq!(ui.find(Query::name("Search processes")).bounds(), search);
        let resume = ui.find(Query::name("Resume"));
        assert_eq!(resume.role(), Some(Role::Button));
        assert_eq!(resume.bounds(), pause);
        let finder = ui.find(Query::name("Find window's process"));
        let bounds = finder.bounds();
        assert_eq!(bounds, initial);
        assert!(ui.find(Query::name("Paused")).bounds().width() >= 48.0);
        let point = Vector2::new(bounds.left + 10.0, bounds.top + 10.0);
        ui.pointer(Pointer::Down(point, 1));
        assert_eq!(ui.cursor(), Some(Cursor::Crosshair));
        ui.key(VirtualKey::Escape);
        ui.pointer(Pointer::Up(point));
        assert_eq!(ui.component().model.filter, "no matches");
        assert!(ui.find(Query::name("Smooth graphs")).is_visible());
    }

    #[test]
    fn typing_on_performance_switches_pages_without_interrupting_search() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-123");
        assert!(ui.find(Query::name("worker-123.exe")).is_visible());
        assert!(ui.find(Query::name("Search processes")).is_focused());
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Search processes"));
        ui.key(VirtualKey::Enter);
        assert!(ui.find(Query::name("PID 592")).is_visible());
    }

    #[test]
    fn a_short_live_pause_keeps_the_next_system_sample_due() {
        let mut ui = Harness::new(Monitor::new(Options::default()).unwrap());
        ui.wait_until(Duration::from_secs(10), |app| {
            app.model.history.latest.is_some()
        });
        // Hold the worker at the source so the test observes the start of the read.
        let source = Arc::clone(&ui.component().source);
        let guard = source.lock().unwrap();
        ui.advance(Duration::from_millis(600));
        ui.send(Message::Pause);
        ui.advance(Duration::from_millis(120));
        ui.send(Message::Pause);
        ui.advance(Duration::from_millis(279));
        let early = ui.component().reading.get();
        ui.advance(Duration::from_millis(1));
        let due = ui.component().reading.get();
        drop(guard);
        ui.wait_until(Duration::from_secs(10), |app| !app.reading.get());
        assert!(!early);
        assert!(due);
    }

    #[test]
    fn first_system_sample_already_has_process_cpu_intervals() {
        let mut ui = Harness::new(Monitor::new(Options::default()).unwrap());
        ui.wait_until(Duration::from_secs(10), |app| {
            app.model.history.latest.is_some()
        });
        assert!(
            ui.component()
                .model
                .processes
                .values()
                .any(|p| p.cpu_tenths.is_some())
        );
    }

    #[test]
    fn page_tabs_align_with_search_and_select_with_the_arrow_keys() {
        let mut ui = demo().size(800.0, 420.0).scale(1.5);
        let tab = |name| Query::role(Role::Tab).and(Query::name(name));
        let search = ui.find(Query::name("Search processes")).bounds();
        let first = ui.find(tab("Processes")).bounds();
        let second = ui.find(tab("Performance")).bounds();
        assert_eq!((first.top, first.bottom), (search.top, search.bottom));
        assert_eq!((second.top, second.bottom), (search.top, search.bottom));
        assert!(first.width() < second.width() && first.right < second.left);
        ui.set_appearance(true, None);
        ui.hover(tab("Performance"));
        let image = ui.screenshot();
        let middle = ((first.top + first.bottom) * 0.5 * 1.5) as u32;
        let fill = |left: f32| image.pixel(((left + 7.0) * 1.5) as u32, middle);
        assert_ne!(fill(first.left), fill(second.left));
        for bounds in [first, second] {
            let corner = image.pixel(
                (bounds.left * 1.5) as u32 + 1,
                (bounds.top * 1.5) as u32 + 1,
            );
            assert_eq!(corner, fill(bounds.left));
        }
        ui.focus(tab("Processes"));
        ui.key(VirtualKey::Right);
        assert!(ui.find(tab("Performance")).is_focused());
        assert_eq!(ui.find(tab("Performance")).selected(), Some(true));
        assert_eq!(ui.find(tab("Processes")).selected(), Some(false));
        assert!(ui.find(Query::name("Smooth graphs")).is_visible());
        ui.key(VirtualKey::Tab);
        assert!(ui.find(Query::name("Search processes")).is_focused());
    }

    #[test]
    fn title_search_grows_and_clears_without_losing_keyboard_input() {
        let mut ui = demo().size(800.0, 420.0);
        let search = Query::name("Search processes");
        let narrow = ui.find(search.clone()).bounds();
        ui.click_over(Query::name("Ctrl+F"));
        ui.type_text("worker-123");
        assert!(ui.find(Query::name("worker-123.exe")).is_visible());
        assert!(ui.try_find(Query::name("Ctrl+F")).is_none());
        ui.click(Query::name("Clear search"));
        assert!(ui.component().model.filter.is_empty());
        assert!(ui.find(search.clone()).is_focused());
        assert_eq!(ui.find(search.clone()).bounds(), narrow);
        ui.type_text("worker-009");
        assert!(ui.find(Query::name("worker-009.exe")).is_visible());
        let ui = ui.size(1280.0, 720.0);
        let wide = ui.find(search.clone()).bounds();
        assert!(wide.width() > narrow.width());
        let ui = ui.size(1920.0, 720.0);
        assert_eq!(ui.find(search).bounds().width(), wide.width());
    }

    #[test]
    fn the_title_bar_keeps_the_commands_and_a_drag_area_at_minimum_width() {
        let mut ui = demo().size(800.0, 420.0).scale(1.5);
        ui.click(Query::name("Pause"));
        let status = ui.find(Query::name("Paused")).bounds();
        let search = ui.find(Query::name("Search processes")).bounds();
        assert!(status.width() >= 48.0 && status.right <= search.left);
        assert!(search.top < 16.0);
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Resume"));
        ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
        assert!(ui.find(Query::name("Search processes")).is_focused());
    }

    #[test]
    fn search_from_the_keyboard_opens_a_result_and_returns_to_the_filter() {
        let mut ui = demo();
        let find = Shortcut::new(VirtualKey::Letter(b'F')).ctrl();
        ui.click(Query::name("Performance"));
        ui.key(find);
        assert!(ui.find(Query::name("Search processes")).is_focused());
        ui.type_text("worker-123");
        ui.key(VirtualKey::Enter);
        assert!(ui.find(Query::name("PID 592")).is_visible());
        assert_eq!(ui.focused().unwrap().role(), Some(Role::TableRow));
        ui.key(VirtualKey::Escape);
        assert!(ui.try_find(Query::name("Close details")).is_none());
        assert_eq!(ui.focused().unwrap().role(), Some(Role::Table));
        ui.key(find);
        ui.type_text("worker-009");
        assert_eq!(ui.component().model.filter, "worker-009");
        ui.key(VirtualKey::Escape);
        assert!(ui.component().model.filter.is_empty());
        ui.type_text("no such worker");
        ui.key(VirtualKey::Enter);
        assert!(ui.find(Query::name("Search processes")).is_focused());
        assert!(ui.find(Query::name("No matching processes")).is_visible());
    }

    fn first_row(ui: &Harness<Monitor>) -> Found {
        let top = ui.find(Query::role(Role::Header)).bounds().bottom;
        ui.find_all(&Query::role(Role::TableRow))
            .into_iter()
            .find(|row| row.is_visible() && row.bounds().top >= top)
            .unwrap()
    }

    #[test]
    fn a_new_filter_starts_at_the_first_match_not_the_previous_scroll_offset() {
        let mut ui = demo();
        ui.click(Query::name("List"));
        ui.click(Query::name("PID"));
        ui.wheel(first_row(&ui), -18.0);
        assert_ne!(first_row(&ui).position().unwrap().0, 1);
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-1");
        assert_eq!(first_row(&ui).position().unwrap().0, 1);
        assert!(ui.find(Query::name("worker-100.exe")).is_visible());
    }

    #[test]
    fn search_and_selection_during_churn() {
        let mut ui = demo().size(800.0, 520.0);
        ui.click(Query::name("List"));
        ui.click(Query::name("PID"));
        ui.click(Query::name("Search processes"));
        for (sequence, ch) in (2..).zip("worker-2".chars()) {
            ui.type_text(&ch.to_string());
            ui.send(Message::Sampled(Ok(Some(source::demo(sequence, 8)))));
            assert!(ui.find(Query::name("Search processes")).is_focused());
        }
        ui.wheel(first_row(&ui), -6.0);
        let position = first_row(&ui).position().unwrap().0;
        assert!(position > 1);
        for sequence in 10..=30 {
            ui.send(Message::Sampled(Ok(Some(source::demo(sequence, 8)))));
            assert_eq!(first_row(&ui).position().unwrap().0, position);
        }
        ui.key(VirtualKey::Enter);
        assert!(ui.find(Query::name("PID 900")).is_visible());
        assert_eq!(first_row(&ui).selected(), Some(true));
        assert!(first_row(&ui).name().contains("worker-200.exe"));
    }

    #[test]
    fn enter_in_tree_search_opens_the_match_not_its_ancestor() {
        let mut ui = demo();
        ui.click(Query::name("Tree"));
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-123");
        ui.send(Message::Sampled(Ok(Some(source::demo(2, 8)))));
        assert!(first_row(&ui).name().contains("msedge.exe"));
        ui.key(VirtualKey::Enter);
        assert!(ui.find(Query::name("PID 592")).is_visible());
        assert!(ui.focused().unwrap().name().contains("worker-123.exe"));

        ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
        ui.type_text("Service Host");
        ui.key(VirtualKey::Enter);
        assert!(ui.focused().unwrap().name().contains("svchost.exe"));
    }

    #[test]
    fn a_press_follows_its_process_through_a_reorder_but_not_pid_reuse() {
        let mut ui = demo().size(800.0, 520.0);
        ui.click(Query::name("List"));
        ui.click(Query::name("PID"));
        ui.wheel(first_row(&ui), -10.0);
        let row = first_row(&ui);
        let position = row.position().unwrap().0;
        assert!(position > 1);
        let pid = ui.component().model.rows[position - 1]
            .item
            .value(Column::Pid)
            .unwrap() as u32;
        let point = Vector2::new(120.0, row.bounds().top + 20.0);
        ui.pointer(Pointer::Down(point, 1));
        let mut next = source::demo(2, 8);
        next.processes.remove(0);
        ui.send(Message::Sampled(Ok(Some(next))));
        ui.pointer(Pointer::Up(point));
        assert_eq!(first_row(&ui).position().unwrap().0, position);
        assert_eq!(ui.component().model.selected_row(), Some(position - 2));
        assert!(ui.find(Query::name(&format!("PID {pid}"))).is_visible());
        let mut next = source::demo(3, 8);
        next.processes
            .iter_mut()
            .find(|p| p.pid == pid)
            .unwrap()
            .created = Some(99999);
        ui.send(Message::Sampled(Ok(Some(next))));
        assert!(ui.try_find(Query::name("Close details")).is_none());
        assert!(ui.component().model.selected.is_none());
        ui.key(VirtualKey::Down);
        assert!(ui.find(Query::name("Close details")).is_visible());
    }

    #[test]
    fn flat_rows_have_no_tree_level_and_resizing_survives_samples() {
        let mut ui = demo();
        ui.click(Query::name("List"));
        let header = ui.find(Query::name("Name")).bounds();
        let mut point = Vector2::new(header.right + 3.0, header.top + 10.0);
        ui.pointer(Pointer::Down(point, 1));
        for sequence in 2..=4 {
            ui.send(Message::Sampled(Ok(Some(source::demo(sequence, 8)))));
            point.x += 12.0;
            ui.pointer(Pointer::Move(point));
            assert_eq!(ui.find(Query::name("Name")).bounds().right, point.x - 3.0);
        }
        ui.pointer(Pointer::Up(point));
        ui.click(Query::name("PID"));
        assert!(ui.find(Query::name("100")).is_visible());
        assert_eq!(first_row(&ui).level(), None);
        ui.click(Query::name("Tree"));
        assert_eq!(first_row(&ui).level(), Some(1));
    }

    #[test]
    fn sorting_reveals_the_selected_process_without_taking_header_focus() {
        let mut ui = demo();
        ui.click(Query::name("List"));
        ui.click(Query::name("PID"));
        ui.wheel(first_row(&ui), -10.0);
        ui.click(Query::name("worker-032.exe"));
        ui.click(Query::name("PID, sorted ascending"));
        let check_selection = |ui: &Harness<Monitor>| {
            assert!(ui.find(Query::name("PID 228")).is_visible());
            assert!(
                ui.find_all(&Query::role(Role::TableRow))
                    .iter()
                    .any(|row| row.selected() == Some(true)
                        && row.is_visible()
                        && row.name().contains("worker-032.exe"))
            );
        };
        check_selection(&ui);
        assert_eq!(ui.focused().unwrap().role(), Some(Role::ColumnHeader));
        ui.click(Query::name("Tree"));
        check_selection(&ui);
    }

    #[test]
    fn search_filters_the_table_not_the_system_totals() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-123");
        assert!(ui.find(Query::name("worker-123.exe")).is_visible());
        let frame = source::demo(1, 8);
        let total = frame.processes.len();
        let threads: u32 = frame.processes.iter().map(|p| p.threads).sum();
        let groups = ui.find(Query::name("Groups")).bounds();
        for name in [format!("{total} processes"), format!("{threads} threads")] {
            let bounds = ui.find(Query::name(&name)).bounds();
            assert!(bounds.bottom > groups.top && bounds.top < groups.bottom);
            assert!(bounds.right <= groups.left);
        }
        ui.type_text("x");
        assert!(ui.find(Query::name("No matching processes")).is_visible());
    }

    #[test]
    fn short_window_keeps_room_for_keyboard_navigation_with_details_open() {
        let mut ui = demo();
        ui.click(Query::name("List"));
        ui.click(Query::name("PID"));
        ui.click(first_row(&ui));
        let mut ui = ui.size(800.0, 420.0);
        let top = ui.find(Query::role(Role::Header)).bounds().bottom;
        let bottom = ui.find(Query::role(Role::Table)).bounds().bottom;
        let complete = ui
            .find_all(&Query::role(Role::TableRow))
            .into_iter()
            .filter(|row| {
                row.is_visible() && row.bounds().top >= top && row.bounds().bottom <= bottom
            })
            .count();
        assert!(complete >= 5, "only {complete} complete rows");
        for _ in 0..complete {
            ui.key(VirtualKey::Down);
        }
        let selected = ui.focused().unwrap();
        assert_eq!(selected.position().unwrap().0, complete + 1);
        assert!(selected.bounds().bottom <= bottom);
        assert!(ui.find(Query::name("Close details")).is_visible());
        let mut ui = ui.size(1080.0, 720.0);
        assert_eq!(ui.focused().unwrap().name(), selected.name());
        ui.key(VirtualKey::Escape);
        assert!(ui.try_find(Query::name("Close details")).is_none());
    }

    #[test]
    fn compact_table_shows_seventeen_full_rows_at_the_comparison_size() {
        let ui = demo().size(1240.0, 800.0).scale(1.5);
        let top = ui.find(Query::role(Role::Header)).bounds().bottom;
        let visible = ui
            .find_all(&Query::role(Role::TableRow))
            .into_iter()
            .filter(|row| {
                row.is_visible() && row.bounds().top >= top && row.bounds().bottom <= 776.0
            })
            .count();
        assert!(visible >= 17, "only {visible} complete rows");
    }

    #[test]
    fn memory_columns_show_units_and_sort_by_bytes() {
        let mut ui = demo().size(800.0, 420.0);
        let mut frame = source::demo(2, 8);
        frame.processes.truncate(2);
        frame.processes[0].working_set = Some(900 << 20);
        frame.processes[1].working_set = Some(1536 << 20);
        frame.processes[1].private_bytes = Some(512 << 10);
        ui.send(Message::Sampled(Ok(Some(frame))));
        ui.click(Query::name("List"));
        ui.click(Query::name("Working set"));
        let big = ui.find(Query::name("1.5 GiB")).bounds();
        assert!(big.top < ui.find(Query::name("900.0 MiB")).bounds().top);
        assert!(big.right <= ui.find(Query::name("512.0 KiB")).bounds().left);
        for dark in [false, true] {
            ui.set_appearance(dark, None);
            let frame = ui.screenshot();
            let [r, g, b] = frame.pixel((big.left + 8.0) as u32, (big.top + 15.0) as u32);
            assert!(
                b > r && r > g,
                "expected purple working-set heat: {r} {g} {b}"
            );
        }
    }

    #[test]
    fn friendly_names_are_searchable_and_keep_the_executable_visible() {
        let mut ui = demo();
        ui.click(Query::name("Search processes"));
        ui.type_text("Microsoft Edge");
        assert!(
            ui.find(Query::name("Microsoft Edge msedge.exe 6"))
                .is_visible()
        );
    }

    #[test]
    fn a_late_title_matches_the_same_way_as_a_typed_query() {
        let mut ui = demo();
        ui.send(Message::Search("σ".into()));
        assert!(ui.component().model.rows.is_empty());
        let id = ui
            .component()
            .model
            .processes
            .values()
            .find(|p| p.name == "worker-010.exe")
            .unwrap()
            .id;
        // Whole-string lowercasing treats a final sigma differently from a standalone one.
        let app = metadata::App {
            path: "worker-010.exe".into(),
            title: Some("Editor ΟΣ".into()),
            icon: None,
        };
        ui.send(Message::Loaded([(id, Some(Arc::new(app)))].into()));
        assert!(
            ui.find(Query::name("Editor ΟΣ worker-010.exe"))
                .is_visible()
        );
        ui.send(Message::Search("EDITOR".into()));
        assert!(
            ui.find(Query::name("Editor ΟΣ worker-010.exe"))
                .is_visible()
        );
    }

    #[test]
    fn late_batch_loads_metadata_for_the_final_sample() {
        let mut app = Monitor::new(Options {
            frames: Some(0),
            ..Default::default()
        })
        .unwrap();
        let pid = std::process::id();
        let created = inspect::created(&inspect::open(pid).unwrap()).unwrap();
        let mut snapshot = source::demo(1, 8);
        snapshot.processes.truncate(1);
        snapshot.processes[0].pid = pid;
        snapshot.processes[0].created = Some(created);
        app.model.apply(snapshot).unwrap();
        let id = *app.model.processes.keys().next().unwrap();
        let old = model::ProcessId {
            created: Some(created - 1),
            ..id
        };
        let mut ui = Harness::new(app);
        ui.wait_until(Duration::from_secs(10), |app| app.stopped.is_some());
        // The batch started before the final sample replaced the process.
        ui.send(Message::Loaded([(old, None)].into()));
        ui.wait_until(Duration::from_secs(10), |app| {
            app.catalog.entries.contains_key(&id)
        });
        let app = ui.component();
        assert!(!app.catalog.entries.contains_key(&old));
        assert_eq!(
            std::path::Path::new(&app.catalog.entries[&id].as_ref().unwrap().path),
            std::env::current_exe().unwrap()
        );
    }

    #[test]
    fn late_metadata_cannot_label_a_reused_pid() {
        let mut ui = demo();
        let old = ui
            .component()
            .model
            .processes
            .keys()
            .find(|id| id.pid == 592)
            .copied()
            .unwrap();
        let mut next = source::demo(2, 8);
        next.processes[123].created = Some(99999);
        ui.send(Message::Sampled(Ok(Some(next))));
        let old_app = metadata::App {
            path: "old.exe".into(),
            title: Some("Previous owner".into()),
            icon: None,
        };
        ui.send(Message::Loaded([(old, Some(Arc::new(old_app)))].into()));
        assert!(!ui.component().catalog.entries.contains_key(&old));
        ui.click(Query::name("Search processes"));
        ui.type_text("592");
        assert!(ui.find(Query::name("worker-123.exe")).is_visible());
    }

    #[test]
    fn idle_time_is_not_a_workload() {
        let mut ui = demo();
        let mut next = source::demo(2, 8);
        next.processes[0].pid = 0;
        ui.send(Message::Sampled(Ok(Some(next))));
        assert!(ui.component().model.processes.keys().all(|id| id.pid != 0));
    }

    #[test]
    fn selection_shows_details_and_follows_the_process() {
        let mut ui = demo().size(800.0, 520.0);
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-123");
        ui.click(Query::name("worker-123.exe"));
        assert!(ui.find(Query::name("PID 592")).is_visible());
        ui.advance(Duration::from_secs(1));
        ui.wait_until(Duration::from_secs(10), |app| {
            app.model.history.points.len() == 2
        });
        assert!(ui.find(Query::name("PID 592")).is_visible());
        ui.click(Query::name("Close details"));
        assert!(ui.find_all(&Query::name("PID 592")).is_empty());
    }

    #[test]
    fn long_process_details_fit_at_minimum_size() {
        let mut app = Monitor::new(Options {
            demo: Some(8),
            frames: Some(0),
            ..Default::default()
        })
        .unwrap();
        app.mode = Mode::Live;
        let mut sample = source::demo(1, 8);
        sample.processes.truncate(1);
        let name = format!("{}service.exe", "background-".repeat(12));
        let path = format!(r"C:\Program Files\Example\{name}");
        sample.processes[0].name = name.clone();
        app.model.apply(sample).unwrap();
        let id = *app.model.processes.keys().next().unwrap();
        app.catalog.entries = Arc::new(
            [(
                id,
                Some(Arc::new(metadata::App {
                    path: path.clone(),
                    title: None,
                    icon: None,
                })),
            )]
            .into(),
        );
        let mut ui = Harness::new(app).size(800.0, 420.0).scale(1.5);
        ui.wait_until(Duration::from_secs(10), |app| app.stopped.is_some());
        ui.click(Query::name(&name));
        let row = ui.find(Query::role(Role::TableRow));
        let close = ui.find(Query::name("Close details"));
        let pid = ui.find(Query::name("PID 100"));
        let file = ui.find(Query::name(&path));
        let title = ui
            .find_all(&Query::name(&name))
            .into_iter()
            .find(|label| label.bounds().top >= row.bounds().bottom)
            .unwrap();
        assert_eq!(title.help_text(), name);
        assert!(title.bounds().right <= pid.bounds().left);
        assert!(
            row.is_visible()
                && row.bounds().top >= ui.find(Query::role(Role::Header)).bounds().bottom
        );
        assert!(
            row.bounds().bottom <= pid.bounds().top,
            "{:?} {:?}",
            row.bounds(),
            pid.bounds()
        );
        assert!(close.bounds().right <= 800.0 && close.bounds().bottom <= 420.0);
        assert!(file.bounds().right <= ui.find(Query::name("Handles")).bounds().left);
        assert_eq!(file.help_text(), path);
        ui.click(close);
        assert!(ui.try_find(Query::name("Close details")).is_none());
    }

    #[test]
    fn opening_details_keeps_the_last_visible_row_in_view() {
        let mut ui = demo().size(800.0, 520.0);
        let name = ui
            .find_all(&Query::role(Role::TableRow))
            .into_iter()
            .rfind(|r| r.is_visible() && r.bounds().bottom <= 490.0)
            .unwrap()
            .name()
            .to_string();
        ui.click(Query::name(&name));
        assert!(ui.find(Query::name(&name)).is_visible());
        assert!(ui.find(Query::name("Close details")).is_visible());
    }

    #[test]
    fn scrubbing_the_resource_strip_reads_all_five_at_the_same_time() {
        let mut ui = demo().size(800.0, 420.0);
        for sequence in 2..=31 {
            let mut frame = source::demo(sequence, 8);
            if sequence == 16 {
                let system = frame.system.as_mut().unwrap();
                system.disk = Some(model::Reading::Value(model::DiskRates {
                    read_bytes_per_second: 1024,
                    write_bytes_per_second: 512,
                }));
                system.network = Some(model::Reading::Value(model::NetworkRates {
                    received_bytes_per_second: 400,
                    sent_bytes_per_second: 200,
                }));
                system.gpu = Some(model::Reading::Value(73.5));
            }
            ui.send(Message::Sampled(Ok(Some(frame))));
        }
        ui.hover(Query::name("Processor history"));
        assert!(ui.find(Query::name("Processor, 15 s ago")).is_visible());
        assert!(ui.find(Query::name("Memory, 15 s ago")).is_visible());
        for name in [
            "Disk, 15 s ago",
            "Network, 15 s ago",
            "GPU, 15 s ago",
            "1.5 KiB/s",
            "600 B/s",
            "73.5%",
        ] {
            assert!(ui.find(Query::name(name)).is_visible());
        }
        let point = source::demo(16, 8).system.unwrap();
        let cpu = format!("{:.1}%", point.cpu_percent.unwrap());
        assert!(ui.find(Query::name(&cpu)).is_visible());
        ui.hover(Query::name("Memory history"));
        assert!(ui.find(Query::name("Processor, 15 s ago")).is_visible());
        assert!(ui.find(Query::name("Memory, 15 s ago")).is_visible());
        ui.hover(Query::name("GPU history"));
        assert!(ui.find(Query::name("1.5 KiB/s")).is_visible());
        ui.hover(Query::name("Pause"));
        assert!(ui.find(Query::name("Processor")).is_visible());
        assert!(ui.try_find(Query::name("73.5%")).is_none());
    }

    #[test]
    fn missing_throughput_is_not_a_measured_zero() {
        let mut ui = demo();
        let mut frame = source::demo(2, 8);
        let system = frame.system.as_mut().unwrap();
        system.disk = Some(model::Reading::Value(model::DiskRates {
            read_bytes_per_second: 0,
            write_bytes_per_second: 0,
        }));
        system.network = Some(model::Reading::Unavailable("Offline".into()));
        ui.send(Message::Sampled(Ok(Some(frame))));
        let disk = ui.find(Query::name("Disk history")).bounds();
        let network = ui.find(Query::name("Network history")).bounds();
        let zero = ui.find(Query::name("0 B/s")).bounds();
        assert!(zero.left >= disk.left && zero.right <= disk.right);
        assert!(ui.find_all(&Query::name("--")).iter().any(|label| {
            let bounds = label.bounds();
            bounds.bottom <= network.top
                && bounds.left >= network.left
                && bounds.right <= network.right
        }));
    }

    #[test]
    fn a_late_sample_connects_but_an_unavailable_reading_breaks_the_trace() {
        let mut ui = demo();
        ui.click(Query::name("Performance"));
        for sequence in [14, 16, 17, 18, 19, 30] {
            let mut sample = source::demo(sequence, 8);
            let system = sample.system.as_mut().unwrap();
            system.cpu_percent = (sequence != 18).then_some(50.0);
            ui.send(Message::Sampled(Ok(Some(sample))));
        }
        let bounds = ui.find(Query::name("Processor history")).bounds();
        let frame = ui.screenshot();
        let ink = |age: f32| {
            let x = bounds.right - 3.0 - (bounds.width() - 6.0) * age / 30.0;
            let y = (bounds.top + bounds.bottom) / 2.0;
            let [red, green, _] = frame.pixel(x as u32, y as u32);
            green > red.saturating_add(50)
        };
        assert!(ink(15.0));
        assert!(!ink(12.0));
        ui.hover(Query::name("Processor history"));
        assert!(ui.find_all(&Query::name("--")).iter().any(|label| {
            label.is_visible()
                && label.bounds().left >= bounds.left
                && label.bounds().bottom <= bounds.top
        }));
    }

    #[test]
    fn an_offscreen_sample_extends_the_line_but_does_not_set_the_peak() {
        let mut ui = demo();
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Disk"));
        for sequence in [2, 4, 33, 90] {
            let mut sample = source::demo(sequence, 8);
            sample.system.as_mut().unwrap().disk = Some(model::Reading::Value(model::DiskRates {
                read_bytes_per_second: if sequence == 2 { 900 } else { 400 },
                write_bytes_per_second: 0,
            }));
            ui.send(Message::Sampled(Ok(Some(sample))));
            if sequence == 33 {
                assert!(ui.find(Query::name("30 s peak  400 B/s")).is_visible());
                let bounds = ui.find(Query::name("Disk history")).bounds();
                let [r, _, b] = ui
                    .screenshot()
                    .pixel((bounds.left + 6.) as u32, (bounds.top + 3.) as u32);
                assert!(r > b.saturating_add(70));
            }
        }
        let bounds = ui.find(Query::name("Disk history")).bounds();
        let [r, _, b] = ui.screenshot().pixel(
            ((bounds.left + bounds.right) / 2.) as u32,
            (bounds.top + 3.) as u32,
        );
        assert!(r.abs_diff(b) < 70);
    }

    #[test]
    fn a_second_boundary_does_not_split_a_continuous_graph() {
        let mut ui = demo();
        ui.click(Query::name("Performance"));
        for sequence in 2..=31 {
            let mut sample = source::demo(sequence, 8);
            let system = sample.system.as_mut().unwrap();
            // 15.99 s and 17.01 s are one reading apart, not a missing reading at 16 s.
            let jitter = model::SECOND / 100;
            if sequence <= 16 {
                system.sampled_at -= jitter;
            } else {
                system.sampled_at += jitter;
            }
            system.cpu_percent = Some(50.0);
            ui.send(Message::Sampled(Ok(Some(sample))));
        }
        let bounds = ui.find(Query::name("Processor history")).bounds();
        let frame = ui.screenshot();
        let x = ((bounds.left + bounds.right) / 2.0) as u32;
        let y = ((bounds.top + bounds.bottom) / 2.0) as u32;
        let [red, green, _] = frame.pixel(x, y);
        assert!(green > red.saturating_add(50), "missing line at 15 s");
        ui.hover(Query::name("Processor history"));
        assert!(ui.find_all(&Query::name("50.0%")).iter().any(|label| {
            label.is_visible()
                && label.bounds().left >= bounds.left
                && label.bounds().bottom <= bounds.top
        }));
    }

    #[test]
    fn contrast_changes_preserve_the_trace_when_the_window_matches_its_color() {
        let mut ui = demo();
        ui.click(Query::name("Performance"));
        for sequence in 2..=31 {
            let mut sample = source::demo(sequence, 8);
            sample.system.as_mut().unwrap().cpu_percent = Some(60.0);
            ui.send(Message::Sampled(Ok(Some(sample))));
        }
        let bounds = ui.find(Query::name("Processor history")).bounds();
        let x = (bounds.left + bounds.width() * 0.4) as u32;
        let y = (bounds.top + 3.0 + (bounds.height() - 6.0) * 0.4) as u32;
        let [r, g, b] = ui.screenshot().pixel(x, y);
        let teal = Rgba::from_rgb8(r, g, b);
        let black = Rgba::from_rgb8(0, 0, 0);
        let white = Rgba::from_rgb8(255, 255, 255);
        ui.set_appearance(
            false,
            Some(SystemColors {
                window: teal,
                window_text: black,
                highlight: Rgba::from_rgb8(120, 20, 0),
                highlight_text: white,
                hotlight: black,
                gray_text: black,
            }),
        );
        let frame = ui.screenshot();
        assert_eq!(frame.pixel(x, y), [0, 0, 0]);
        assert_eq!(frame.pixel(x, y + 8), [r, g, b]);
        // Task Manager in Desert keeps the grid in highlight and removes the area fill.
        let grid = (bounds.top + bounds.height() / 2.0).floor() as u32;
        assert!((grid - 1..=grid + 1).any(|line| {
            let [r, g, b] = frame.pixel(x, line);
            r > g && r > b
        }));
        fn luminance(rgb: [u8; 3]) -> f64 {
            let [r, g, b] = rgb.map(|channel| {
                let c = f64::from(channel) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for dark in [true, false] {
            ui.set_appearance(dark, None);
            let frame = ui.screenshot();
            assert_eq!(frame.pixel(x, y), [r, g, b]);
            let trace = luminance(frame.pixel(x, y));
            for side in [y - 8, y + 8] {
                let background = luminance(frame.pixel(x, side));
                let ratio = (trace.max(background) + 0.05) / (trace.min(background) + 0.05);
                assert!(ratio >= 3.0, "dark={dark}, trace contrast {ratio:.2}:1");
            }
            assert_ne!(frame.pixel(x, y - 8), frame.pixel(x, y + 8));
        }
    }

    #[test]
    fn processor_sparklines_show_the_trace_without_area_fill() {
        let mut ui = demo();
        ui.click(Query::name("Performance"));
        for sequence in 2..=31 {
            let mut sample = source::demo(sequence, 8);
            let system = sample.system.as_mut().unwrap();
            system.cpu_percent = Some(50.0);
            system.logical_cpus.as_mut().unwrap()[0].percent = Some(50.0);
            ui.send(Message::Sampled(Ok(Some(sample))));
        }
        let frame = ui.screenshot();
        let row = ui.find(Query::name("N0:0   50.0%")).bounds();
        let y = ((row.top + row.bottom) / 2.0) as u32;
        let trace = |x| {
            let [r, g, _] = frame.pixel(x, y);
            g > r.saturating_add(50)
        };
        let x = (row.right as u32..frame.width())
            .find(|&x| trace(x))
            .unwrap()
            + 10;
        assert!(trace(x));
        assert_eq!(frame.pixel(x, y - 6), frame.pixel(x, y + 6));
        let plot = ui.find(Query::name("Processor history")).bounds();
        let x = (plot.left + plot.width() * 0.4) as u32;
        let y = ((plot.top + plot.bottom) / 2.0) as u32;
        assert_ne!(frame.pixel(x, y - 6), frame.pixel(x, y + 6));
    }

    #[test]
    fn processor_groups_follow_reported_classes_not_processor_order() {
        let mut ui = demo().size(800.0, 520.0);
        ui.click(Query::name("Performance"));
        let mut sample = source::demo(2, 8);
        let system = sample.system.as_mut().unwrap();
        for cpu in system.logical_cpus.as_mut().unwrap() {
            cpu.percent = Some(25.0);
        }
        system.topology = Some(model::Reading::Value(
            (0..8)
                .map(|core| model::ProcessorCore {
                    core,
                    class: core % 3,
                })
                .collect(),
        ));
        ui.send(Message::Sampled(Ok(Some(sample))));
        let first = ui.find(Query::name("Performance cores, CPU 2, core 2, 25.0%"));
        let middle = ui.find(Query::name("Core class 1"));
        let last = ui.find(Query::name("Efficiency cores, CPU 0, core 0, 25.0%"));
        assert!(first.bounds().bottom <= middle.bounds().top);
        assert!(middle.bounds().bottom <= last.bounds().top);
        let mut flat = source::demo(3, 8);
        flat.system.as_mut().unwrap().topology = Some(model::Reading::Value(
            (0..8)
                .map(|core| model::ProcessorCore { core, class: 2 })
                .collect(),
        ));
        ui.send(Message::Sampled(Ok(Some(flat))));
        assert!(ui.try_find(Query::name("Performance cores")).is_none());
        assert!(ui.try_find(Query::name("Efficiency cores")).is_none());
    }

    #[test]
    fn hybrid_history_groups_smt_threads_and_leaves_incomplete_classes_blank() {
        let mut ui = demo().size(1080.0, 720.0);
        ui.click(Query::name("Performance"));
        let mut frame = source::demo(2, 24);
        let system = frame.system.as_mut().unwrap();
        for cpu in system.logical_cpus.as_mut().unwrap() {
            cpu.percent = Some(match cpu.id.number {
                0..16 => {
                    if cpu.id.number % 2 == 0 {
                        80.0
                    } else {
                        20.0
                    }
                }
                _ => 10.0,
            });
        }
        ui.send(Message::Sampled(Ok(Some(frame))));
        let p = ui.find(Query::name("Performance cores")).bounds();
        let e = ui.find(Query::name("Efficiency cores")).bounds();
        assert!(p.bottom < e.top);
        ui.find(Query::name("8 cores, 16 threads"));
        ui.find(Query::name("8 cores, 8 threads"));
        ui.find(Query::name("Performance cores, 50.0%"));
        assert!(
            ui.find(Query::name("Efficiency cores, CPU 23, core 23, 10.0%"))
                .is_visible()
        );
        let mut next = source::demo(3, 24);
        let cpus = next.system.as_mut().unwrap().logical_cpus.as_mut().unwrap();
        for cpu in cpus {
            cpu.percent = match cpu.id.number {
                0 => None,
                1..16 => Some(50.0),
                _ => Some(10.0),
            };
        }
        ui.send(Message::Sampled(Ok(Some(next))));
        ui.find(Query::name("Performance cores, --"));
        ui.find(Query::name("Efficiency cores, 10.0%"));
        ui.send(Message::Inspect(Some(1)));
        ui.find(Query::name("Performance cores, 50.0%"));
    }

    #[test]
    fn logical_processors_fit_the_default_window_and_reflow_at_minimum_width() {
        let mut ui = demo().size(1080.0, 720.0);
        ui.click(Query::name("Performance"));
        let mut frame = source::demo(2, 24);
        let system = frame.system.as_mut().unwrap();
        for cpu in system.logical_cpus.as_mut().unwrap() {
            cpu.percent = Some(50.0);
        }
        ui.send(Message::Sampled(Ok(Some(frame))));
        let first = ui
            .find(Query::name("Performance cores, CPU 0, core 0, 50.0%"))
            .bounds();
        let fourth = ui
            .find(Query::name("Performance cores, CPU 3, core 1, 50.0%"))
            .bounds();
        assert_eq!(first.top, fourth.top);
        let last = ui.find(Query::name("Efficiency cores, CPU 23, core 23, 50.0%"));
        assert!(last.is_visible());
        let mut ui = ui.size(800.0, 420.0);
        let first = ui
            .find(Query::name("Performance cores, CPU 0, core 0, 50.0%"))
            .bounds();
        let fourth = ui
            .find(Query::name("Performance cores, CPU 3, core 1, 50.0%"))
            .bounds();
        assert!(first.bottom <= fourth.top);
        let efficiency = ui.find(Query::name("Efficiency cores, 50.0%"));
        assert!(efficiency.is_visible());
        let last = ui.find(Query::name("Efficiency cores, CPU 23, core 23, 50.0%"));
        assert!(!last.is_visible());
        ui.wheel(
            Query::name("Efficiency cores, CPU 16, core 16, 50.0%"),
            -10.0,
        );
        assert!(ui.find(&last).is_visible());
        assert!(ui.find(&efficiency).is_visible());
        assert!(
            ui.find(Query::name("Performance cores, 50.0%"))
                .is_visible()
        );
    }

    #[test]
    fn processor_groups_share_the_fewest_columns_without_adding_rows() {
        let mut ui = demo().size(1288.0, 886.0);
        ui.click(Query::name("Performance"));
        let mut frame = source::demo(2, 24);
        for cpu in frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap()
        {
            cpu.percent = Some(50.0);
        }
        ui.send(Message::Sampled(Ok(Some(frame))));
        let bounds = |ui: &Harness<Monitor>, number| {
            let (class, core) = if number < 16 {
                ("Performance", number / 2)
            } else {
                ("Efficiency", number)
            };
            ui.find(Query::name(&format!(
                "{class} cores, CPU {number}, core {core}, 50.0%"
            )))
            .bounds()
        };
        // Five columns fit, but four fill both grids in the same four and two rows.
        for first in [0, 4, 8, 12, 16, 20] {
            assert_eq!(bounds(&ui, first).left, bounds(&ui, 0).left);
            assert_eq!(bounds(&ui, first).top, bounds(&ui, first + 3).top);
        }
        // Six columns save a row in the larger group.
        let ui = ui.size(1440.0, 900.0);
        assert_eq!(bounds(&ui, 0).top, bounds(&ui, 5).top);
        assert_eq!(bounds(&ui, 0).left, bounds(&ui, 6).left);
    }

    #[test]
    fn short_processor_panels_support_keyboard_and_wheel_navigation() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        let resources = ui.find(Query::name("Resources")).bounds();
        let smooth = ui.find(Query::name("Smooth graphs"));
        assert!(smooth.is_visible() && smooth.bounds().top >= resources.bottom);
        let mut frame = source::demo(2, 24);
        for cpu in frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap()
        {
            cpu.percent = Some(50.0);
        }
        ui.send(Message::Sampled(Ok(Some(frame))));
        let first = ui.find(Query::name("Performance cores, CPU 0, core 0, 50.0%"));
        assert!(
            ui.find(Query::name("Performance cores, CPU 2, core 1, 50.0%"))
                .is_visible()
        );
        ui.wheel(&first, -1.0);
        assert!(
            ui.find(Query::name("Performance cores, CPU 4, core 2, 50.0%"))
                .is_visible()
        );
        ui.focus(Query::name("Resources"));
        for name in [
            "Performance cores, CPU 15, core 7, 50.0%",
            "Efficiency cores, CPU 23, core 23, 50.0%",
        ] {
            ui.key(VirtualKey::Tab);
            ui.key(VirtualKey::End);
            let focused = ui.focused().unwrap();
            assert_eq!(focused.name(), name);
            assert!(focused.is_visible());
        }
    }

    #[test]
    fn logical_processors_use_the_available_height_on_tall_windows() {
        let mut ui = demo().size(1240.0, 800.0);
        ui.click(Query::name("Performance"));
        let mut frame = source::demo(2, 24);
        frame
            .system
            .as_mut()
            .unwrap()
            .logical_cpus
            .as_mut()
            .unwrap()[23]
            .percent = Some(42.0);
        ui.send(Message::Sampled(Ok(Some(frame))));
        let last = ui.find(Query::name("Efficiency cores, CPU 23, core 23, 42.0%"));
        assert!(
            last.is_visible() && last.bounds().bottom > 720.0,
            "{:?}",
            last.bounds()
        );
    }

    #[test]
    fn performance_navigation_keeps_the_selected_resource_across_samples_and_pages() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        let resources = ui.find_all(&Query::role(Role::ListItem));
        assert_eq!(resources.len(), 5);
        assert_eq!(resources[0].selected(), Some(true));
        assert!(resources[4].is_visible());
        ui.click(resources[1].clone());
        assert!(ui.find(Query::name("Physical memory now")).is_visible());
        assert!(ui.try_find(Query::name("Logical processors")).is_none());
        ui.key(VirtualKey::Down);
        assert!(ui.find(Query::name("Disk history")).is_visible());
        ui.key(VirtualKey::Down);
        assert!(ui.find(Query::name("Network history")).is_visible());
        ui.key(VirtualKey::Down);
        ui.send(Message::Sampled(Ok(Some(source::demo(2, 8)))));
        ui.click(Query::name("Processes"));
        ui.click(Query::name("Performance"));
        assert!(ui.find(Query::name("GPU history")).is_visible());
        assert_eq!(
            ui.find_all(&Query::role(Role::ListItem))[4].selected(),
            Some(true)
        );
    }

    #[test]
    fn throughput_uses_one_scale_for_both_directions() {
        let mut ui = demo().size(800.0, 420.0);
        for n in 2..=32 {
            let mut frame = source::demo(n, 8);
            let system = frame.system.as_mut().unwrap();
            system.disk = Some(model::Reading::Value(model::DiskRates {
                read_bytes_per_second: 4000,
                write_bytes_per_second: 1000,
            }));
            system.network = Some(model::Reading::Value(model::NetworkRates {
                received_bytes_per_second: 1000,
                sent_bytes_per_second: 4000,
            }));
            ui.send(Message::Sampled(Ok(Some(frame))));
        }
        ui.click(Query::name("Performance"));
        for (name, dashed) in [("Disk", true), ("Network", false)] {
            ui.click(Query::name(name));
            let rect = ui.find(Query::name(&format!("{name} history"))).bounds();
            let frame = ui.screenshot();
            let y = (rect.top + 3.0 + (rect.height() - 6.0) * 0.75) as u32;
            let x = rect.left as u32 + 20;
            let ink = (x..x + 100)
                .filter(|x| {
                    let [r, _, b] = frame.pixel(*x, y);
                    r.abs_diff(b) > 70
                })
                .count();
            assert!(
                if dashed {
                    (30..85).contains(&ink)
                } else {
                    ink > 90
                },
                "{name}: {ink}"
            );
        }
    }

    #[test]
    fn throughput_charts_scrub_both_directions_without_changing_current_rates() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        let mut frame = source::demo(2, 8);
        frame.system.as_mut().unwrap().disk = Some(model::Reading::Value(model::DiskRates {
            read_bytes_per_second: 123,
            write_bytes_per_second: 456,
        }));
        ui.send(Message::Sampled(Ok(Some(frame))));
        ui.send(Message::Sampled(Ok(Some(source::demo(17, 8)))));
        ui.click(Query::name("Disk"));
        ui.hover(Query::name("Disk history"));
        for name in [
            "Disk, 15 s ago",
            "Read",
            "Write",
            "123 B/s",
            "456 B/s",
            "Read now",
        ] {
            assert!(ui.find(Query::name(name)).is_visible());
        }
    }

    #[test]
    fn physical_disk_rates_distinguish_warmup_zero_and_missing_data() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Disk"));
        assert!(
            ui.find(Query::name("Disk: awaiting second sample"))
                .is_visible()
        );
        let mut next = source::demo(2, 8);
        next.system.as_mut().unwrap().disk = Some(model::Reading::Value(model::DiskRates {
            read_bytes_per_second: 0,
            write_bytes_per_second: 1_572_864,
        }));
        ui.send(Message::Sampled(Ok(Some(next))));
        ui.hover(Query::name("Disk history"));
        for name in ["Read now", "Write now", "0 B/s", "1.5 MiB/s"] {
            assert!(ui.find(Query::name(name)).is_visible());
        }
        let mut next = source::demo(3, 8);
        next.system.as_mut().unwrap().disk =
            Some(model::Reading::Unavailable("Counter offline".into()));
        ui.send(Message::Sampled(Ok(Some(next))));
        assert!(ui.find(Query::name("Disk: unavailable")).is_visible());
        assert!(ui.try_find(Query::name("1.5 MiB/s")).is_none());
        let mut legacy = source::demo(4, 8);
        legacy.version = 3;
        legacy.system.as_mut().unwrap().disk = None;
        legacy.system.as_mut().unwrap().network = None;
        legacy.system.as_mut().unwrap().gpu = None;
        ui.send(Message::Sampled(Ok(Some(legacy))));
        assert!(ui.find(Query::name("Disk: not recorded")).is_visible());
        ui.click(Query::name("Network"));
        assert!(ui.find(Query::name("Network: not recorded")).is_visible());
        ui.click(Query::name("GPU"));
        assert!(ui.find(Query::name("GPU: not recorded")).is_visible());
    }

    #[test]
    fn network_and_gpu_show_latest_values_and_clear_stale_readings() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Performance"));
        let mut next = source::demo(2, 8);
        let system = next.system.as_mut().unwrap();
        system.network = Some(model::Reading::Value(model::NetworkRates {
            received_bytes_per_second: 1536,
            sent_bytes_per_second: 256,
        }));
        system.gpu = Some(model::Reading::Value(72.5));
        ui.send(Message::Sampled(Ok(Some(next))));
        ui.click(Query::name("Network"));
        ui.hover(Query::name("Network history"));
        for name in ["1.5 KiB/s", "256 B/s"] {
            assert!(ui.find(Query::name(name)).is_visible());
        }
        ui.click(Query::name("GPU"));
        ui.hover(Query::name("GPU history"));
        assert!(ui.find(Query::name("72.5%")).is_visible());
        let mut next = source::demo(3, 8);
        let system = next.system.as_mut().unwrap();
        system.network = Some(model::Reading::Pending);
        system.gpu = Some(model::Reading::Unavailable("No counter".into()));
        ui.send(Message::Sampled(Ok(Some(next))));
        assert!(ui.try_find(Query::name("72.5%")).is_none());
        assert!(ui.find(Query::name("GPU: unavailable")).is_visible());
        ui.click(Query::name("Network"));
        assert!(ui.try_find(Query::name("256 B/s")).is_none());
        assert!(
            ui.find(Query::name("Network: awaiting second sample"))
                .is_visible()
        );
        let mut next = source::demo(4, 8);
        let system = next.system.as_mut().unwrap();
        system.network = Some(model::Reading::Unavailable("Offline".into()));
        system.gpu = Some(model::Reading::Value(0.0));
        ui.send(Message::Sampled(Ok(Some(next))));
        assert!(ui.find(Query::name("Network: unavailable")).is_visible());
        ui.click(Query::name("GPU"));
        ui.hover(Query::name("GPU history"));
        assert!(ui.find(Query::name("0.0%")).is_visible());
    }

    #[test]
    fn performance_scrubs_logical_processors_and_preserves_search() {
        let mut ui = demo().size(800.0, 420.0);
        ui.click(Query::name("Search processes"));
        ui.type_text("worker-123");
        ui.click(Query::name("Performance"));
        for sequence in [2, 17] {
            ui.send(Message::Sampled(Ok(Some(source::demo(sequence, 8)))));
        }
        ui.hover(Query::name("Processor history"));
        let observation = source::demo(2, 8).system.unwrap();
        let cpu = observation.logical_cpus.unwrap()[0].percent.unwrap();
        assert!(
            ui.find(Query::name(&format!("N0:0   {cpu:.1}%")))
                .is_visible()
        );
        assert!(ui.find(Query::name("Processor, 15 s ago")).is_visible());
        ui.send(Message::Sampled(Ok(Some(source::demo(18, 8)))));
        assert!(ui.find(Query::name("N0:0   --")).is_visible());
        ui.click(Query::name("Processes"));
        assert!(ui.find(Query::name("worker-123.exe")).is_visible());
        assert_eq!(ui.component().model.filter, "worker-123");
        assert!(ui.find(Query::name("Memory")).is_visible());
    }

    #[test]
    fn smooth_processor_traces_move_left_and_stop_for_reduced_motion() {
        let mut ui = demo().size(1080.0, 720.0);
        ui.set_animate(true);
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Smooth graphs"));
        for sequence in 2..=4 {
            let mut frame = source::demo(sequence, 24);
            frame
                .system
                .as_mut()
                .unwrap()
                .logical_cpus
                .as_mut()
                .unwrap()[0]
                .percent = Some(50.);
            ui.send(Message::Sampled(Ok(Some(frame))));
        }
        let bounds = ui
            .find(Query::name("Performance cores, CPU 0, core 0, 50.0%"))
            .bounds();
        let tip = |ui: &Harness<Monitor>| {
            let frame = ui.screenshot();
            let y = ((bounds.top + bounds.bottom) / 2.) as u32;
            (bounds.left as u32 + 102..bounds.right as u32)
                .rev()
                .find(|&x| {
                    let [_, g, b] = frame.pixel(x, y);
                    b.saturating_sub(g) > 60
                })
                .unwrap()
        };
        let start = tip(&ui);
        ui.advance(Duration::from_millis(500));
        assert!(tip(&ui) < start);
        ui.set_animate(false);
        assert_eq!(tip(&ui), start);
        ui.advance(Duration::from_millis(200));
        assert_eq!(tip(&ui), start);
    }

    #[test]
    fn performance_motion_does_not_sample_and_stops_when_paused() {
        let mut ui = demo();
        ui.set_animate(true);
        ui.click(Query::name("Performance"));
        ui.click(Query::name("Memory"));
        ui.send(Message::Sampled(Ok(Some(source::demo(2, 8)))));
        let bounds = ui.find(Query::name("Memory history")).bounds();
        let plot = |ui: &Harness<Monitor>| {
            let frame = ui.screenshot();
            let mut pixels = Vec::new();
            for y in bounds.top as u32..bounds.bottom as u32 {
                for x in bounds.left as u32..bounds.right as u32 {
                    pixels.push(frame.pixel(x, y));
                }
            }
            pixels
        };
        // Task Manager steps once per sample in dark mode and in the Desert contrast theme.
        let stepped = plot(&ui);
        ui.advance(Duration::from_millis(200));
        assert!(stepped == plot(&ui));
        ui.click(Query::name("Smooth graphs"));
        ui.send(Message::Sampled(Ok(Some(source::demo(3, 8)))));
        // The switch fade can paint before the graph's next deadline.
        let initial = plot(&ui);
        ui.advance(Duration::from_millis(16));
        assert!(initial != plot(&ui));
        ui.advance(Duration::from_millis(184));
        let before = plot(&ui);
        ui.advance(Duration::from_millis(32));
        assert!(before == plot(&ui));
        ui.advance(Duration::from_millis(2));
        assert!(before != plot(&ui));
        ui.advance(Duration::from_millis(366));
        assert!(before != plot(&ui));
        assert_eq!(ui.component().model.history.points.len(), 3);
        ui.click(Query::name("Smooth graphs"));
        let still = plot(&ui);
        ui.advance(Duration::from_millis(200));
        assert!(still == plot(&ui));
        ui.send(Message::Sampled(Ok(Some(source::demo(4, 8)))));
        assert!(still != plot(&ui));
        ui.click(Query::name("Smooth graphs"));
        ui.set_animate(false);
        let reduced = plot(&ui);
        ui.advance(Duration::from_millis(200));
        assert!(reduced == plot(&ui));
        ui.set_animate(true);
        ui.click(Query::name("Pause"));
        let paused = plot(&ui);
        ui.advance(Duration::from_secs(2));
        assert!(paused == plot(&ui));
    }

    #[test]
    fn pause_keeps_the_snapshot_until_resume() {
        let mut ui = demo();
        ui.click(Query::name("Pause"));
        ui.advance(Duration::from_secs(3));
        assert_eq!(ui.component().model.history.points.len(), 1);
        ui.click(Query::name("Resume"));
        ui.wait_until(Duration::from_secs(10), |app| {
            app.model.history.points.len() == 2
        });
    }
}
