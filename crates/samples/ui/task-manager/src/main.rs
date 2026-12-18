#![windows_subsystem = "windows"]

mod details;
mod inspect;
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

use details::Inspector;
use model::{Arrangement, Column, Model, ProcessId, Selection, Snapshot};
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
    /// Uses a dense branded theme instead of Fluent.
    pub dense: bool,
}

impl Options {
    /// Whether snapshots come from this machine, so processes can be inspected and ended.
    fn live(&self) -> bool {
        self.demo.is_none() && self.replay.is_none()
    }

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
            dense: false,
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
                "--dense" => options.dense = true,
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
    Expand(Selection, bool),
    Sort(Column),
    Resize(Column, ColumnWidth),
    ShowColumn(Column, bool),
    Arrange(usize),
    Filter(String),
    CpuView(usize),
    /// Where the pointer is across the chart's width, if over it.
    Hover(Option<f32>),
    /// Zooms the chart by Ctrl+wheel notches.
    Zoom(f32),
    /// Shows the selected process on the Details page.
    Open,
    /// Shows the selected process beside the one on the Details page.
    Compare,
    /// A message for the panel inspecting a process.
    Inspector(ProcessId, details::Message),
    /// Closes the panel inspecting a process.
    Close(ProcessId),
    /// Asks to end the selected process, or with its descendants.
    End(bool),
    Confirm,
    Cancel,
    Dismiss,
}

/// A request to end processes, waiting for confirmation.
struct Pending {
    name: String,
    tree: bool,
    targets: Vec<ProcessId>,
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
    /// The seconds of history the chart shows.
    span: f64,
    hover: Option<f32>,
    /// The widths of the process table's columns, by `Column`.
    widths: [ColumnWidth; Column::ALL.len()],
    /// Whether processes are read from this machine.
    live: bool,
    /// The panels on the Details page, at most two.
    inspectors: Vec<Inspector>,
    pending: Option<Pending>,
    /// Processes that could not be ended.
    failures: Option<String>,
    format: Rc<TextFormat>,
    theme: Theme,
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

    fn theme(&self) -> &Theme {
        &self.theme
    }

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
                    Ok(true) => {
                        let refresh = self.page == Page::Details;
                        for inspector in &mut self.inspectors {
                            let process = self.model.processes.get(&inspector.id);
                            inspector.snapshot(process, refresh, &cx.child(route(inspector.id)));
                        }
                        if !self.paused {
                            self.acquire(self.interval, cx);
                        }
                    }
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
            Message::Hover(hover) => self.hover = hover,
            Message::Zoom(notches) => self.span = performance::zoom(self.span, notches),
            Message::Select(selection) => self.model.selected = Some(selection),
            Message::Expand(row, open) => self.model.expand(&row, open),
            Message::Sort(column) => self.model.sort_by(column),
            Message::Resize(column, width) => self.widths[column as usize] = width,
            Message::ShowColumn(column, shown) => self.model.show_column(column, shown),
            Message::Arrange(index) => self.model.arrange(Arrangement::ALL[index]),
            Message::Filter(text) => self.model.set_filter(text),
            message @ (Message::Open | Message::Compare) => {
                let Some(process) = self.model.selected_process() else {
                    return;
                };
                let id = process.id;
                if !self.inspectors.iter().any(|inspector| inspector.id == id) {
                    let inspector = Inspector::new(process, self.live, &cx.child(route(id)));
                    if matches!(message, Message::Compare) {
                        self.inspectors.truncate(1);
                        self.inspectors.push(inspector);
                    } else {
                        self.inspectors = vec![inspector];
                    }
                }
                self.arrange_inspectors();
                self.page = Page::Details;
                self.focus_inspector(id, cx);
            }
            Message::Inspector(id, message) => {
                if let Some(inspector) = self.inspectors.iter_mut().find(|i| i.id == id) {
                    inspector.update(message, &mut cx.child(route(id)));
                }
            }
            Message::Close(id) => {
                self.inspectors.retain(|inspector| inspector.id != id);
                self.arrange_inspectors();
                if let Some(remaining) = self.inspectors.first() {
                    self.focus_inspector(remaining.id, cx);
                }
            }
            Message::End(tree) => {
                if self.live
                    && let Some(process) = self.model.selected_process()
                {
                    self.pending = Some(Pending {
                        name: process.name.clone(),
                        tree,
                        targets: if tree {
                            self.model.descendants(process.id)
                        } else {
                            vec![process.id]
                        },
                    });
                }
            }
            Message::Confirm => {
                if let Some(pending) = self.pending.take() {
                    self.failures = end(&self.model, &pending.targets);
                }
            }
            Message::Cancel => self.pending = None,
            Message::Dismiss => self.failures = None,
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
            Page::Details,
            Page::Performance(Metric::Cpu),
            Page::Performance(Metric::Memory),
        ]
        .map(|page| {
            let selected = page == self.page;
            let (title, summary) = match page {
                Page::Processes => ("Processes", format!("{}", self.model.processes.len())),
                Page::Details => (
                    "Details",
                    if self.inspectors.is_empty() {
                        "--".into()
                    } else {
                        self.inspectors
                            .iter()
                            .map(|inspector| inspector.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                ),
                Page::Performance(metric) => (metric.label(), metric.summary(history)),
            };
            column()
                .padding_xy(12.0, 8.0)
                .spacing(2.0)
                .corner_radius(windows_ui::Metric::CornerRadius)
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
                .child(label(title).size(windows_ui::Metric::BodyLargeFontSize))
                .child(
                    label(summary)
                        .size(windows_ui::Metric::CaptionFontSize)
                        .color(Color::TextSecondary),
                )
        });
        let status = match (&self.error, self.finished, self.paused) {
            (Some(error), ..) => error.clone(),
            (None, true, _) => "Sampling stopped".into(),
            (None, false, true) => "Paused".into(),
            (None, false, false) => String::new(),
        };
        let mut toolbar = row().spacing(8.0).align(Align::Center);
        match self.page {
            Page::Performance(Metric::Cpu) => {
                toolbar = toolbar.child(
                    tabs(
                        ["Overall", "Logical processors"],
                        usize::from(self.cpu_view == CpuView::Logical),
                    )
                    .on_select(cx.callback(Message::CpuView)),
                );
            }
            Page::Processes => {
                toolbar = toolbar
                    .child(
                        text_field(self.model.filter.clone())
                            .placeholder("Search by name or PID")
                            .name("Search")
                            .width(Length::Fixed(240.0))
                            .on_change(cx.callback(Message::Filter)),
                    )
                    .child(
                        combo_box(
                            Arrangement::ALL.map(Arrangement::label),
                            Arrangement::ALL
                                .iter()
                                .position(|a| *a == self.model.arrangement),
                        )
                        .name("Arrangement")
                        .on_select(cx.callback(Message::Arrange)),
                    )
                    .child(processes::columns_menu(&self.model, cx));
            }
            _ => {}
        }
        toolbar = toolbar.child(label(status).ellipsis().width(Length::Fill(1.0)));
        if self.page == Page::Processes {
            toolbar = toolbar.child(
                button("End task")
                    .enabled(self.live && self.model.selected_process().is_some())
                    .on_click(cx.callback(|()| Message::End(false))),
            );
        }
        let toolbar = toolbar.child(
            button(if self.paused { "Resume" } else { "Pause" })
                .enabled(!self.finished)
                .on_click(cx.callback(|()| Message::Pause)),
        );
        let content = match self.page {
            Page::Processes => column()
                .width(Length::Fill(1.0))
                .spacing(8.0)
                .child(label("Processes").size(windows_ui::Metric::TitleFontSize))
                .child(toolbar)
                .child(processes::table_view(
                    &self.model,
                    &self.widths,
                    self.live,
                    &self
                        .inspectors
                        .iter()
                        .map(|inspector| inspector.id)
                        .collect::<Vec<_>>(),
                    cx,
                )),
            Page::Details => column()
                .width(Length::Fill(1.0))
                .spacing(8.0)
                .child(label("Details").size(windows_ui::Metric::TitleFontSize))
                .child(toolbar)
                .child(if self.inspectors.is_empty() {
                    details::empty()
                } else {
                    row()
                        .spacing(32.0)
                        .width(Length::Fill(1.0))
                        .height(Length::Fill(1.0))
                        .children(self.inspectors.iter().map(|inspector| {
                            let id = inspector.id;
                            let mut cx = cx.child(
                                move |tm: &Self| tm.inspectors.iter().find(|i| i.id == id).unwrap(),
                                route(id),
                            );
                            column()
                                .key(inspector.key)
                                .width(Length::Fill(1.0))
                                .height(Length::Fill(1.0))
                                .child(inspector.view(&mut cx))
                        }))
                        .into()
                }),
            Page::Performance(metric) => self.performance(metric, toolbar, cx),
        };
        let content = content
            .children(self.pending.as_ref().map(|pending| {
                let (title, message, action) = if pending.tree {
                    (
                        format!("End {} and its descendants?", pending.name),
                        format!(
                            "{} processes will be ended. Unsaved data will be lost.",
                            pending.targets.len()
                        ),
                        "End process tree",
                    )
                } else {
                    (
                        format!("End {}?", pending.name),
                        "Unsaved data will be lost.".to_string(),
                        "End process",
                    )
                };
                dialog(title, label(message).wrap())
                    .primary_button(action, cx.callback(|()| Message::Confirm))
                    .close_button("Cancel")
                    .on_close(cx.callback(|()| Message::Cancel))
            }))
            .children(self.failures.as_ref().map(|failures| {
                dialog(
                    "Some processes could not be ended",
                    label(failures.clone()).wrap(),
                )
                .on_close(cx.callback(|()| Message::Dismiss))
            }));

        let title = if self.paused && !self.finished {
            "Task Manager - paused (Ctrl+Space to resume)"
        } else {
            "Task Manager"
        };
        let main = row()
            .padding(16.0)
            .spacing(16.0)
            .on_key(
                Shortcut::new(VirtualKey::Space).ctrl(),
                cx.callback(|()| Message::Pause),
            )
            .child(
                column()
                    .width(Length::Fixed(160.0))
                    .spacing(4.0)
                    .roving(Roving::Select)
                    .role(Role::TabList)
                    .children(pages),
            )
            .child(content);
        window(main).title(title).into()
    }
}

/// Ends each target, verifying its identity first, and describes the ones that could not be
/// ended. Task Manager refuses to end itself, so a tree containing it ends nothing. Like
/// `Process.Kill(entireProcessTree)`, a failure does not stop the rest of a tree.
fn end(model: &Model, targets: &[ProcessId]) -> Option<String> {
    if targets.iter().any(|id| id.pid == std::process::id()) {
        return Some("Task Manager cannot end itself.".into());
    }
    let failures: Vec<_> = targets
        .iter()
        .filter_map(|&id| {
            let error = inspect::terminate(id).err()?;
            let name = model.processes.get(&id).map_or("", |p| &p.name);
            Some(format!("{name} (PID {}): {error}", id.pid))
        })
        .collect();
    (!failures.is_empty()).then(|| failures.join("\n"))
}

/// Routes a panel's messages to the page, by process rather than position, since the panels
/// can change while its tasks run.
fn route(id: ProcessId) -> impl Fn(details::Message) -> Message {
    move |message| match message {
        details::Message::Close => Message::Close(id),
        message => Message::Inspector(id, message),
    }
}

impl TaskManager {
    fn new(options: &Options, source: Source, theme: Theme) -> Self {
        // The chart's labels are drawn on a canvas, so they take the theme's caption font directly.
        let format = TextFormat::new(theme.metrics.font_family, theme.metrics.caption_font_size)
            .with_word_wrapping(WordWrapping::NoWrap)
            .with_trimming(Trimming::Character);
        Self {
            model: Model::default(),
            source: Arc::new(Mutex::new(source)),
            sampling: None,
            reading: Rc::default(),
            interval: options.interval,
            exit: options.exit,
            paused: false,
            finished: false,
            error: None,
            failed: Rc::default(),
            page: if options.processes {
                Page::Processes
            } else {
                Page::Performance(Metric::Cpu)
            },
            cpu_view: options.cpu_view,
            span: model::HISTORY_SECONDS as f64,
            hover: None,
            widths: processes::widths(),
            live: options.live(),
            inspectors: Vec::new(),
            pending: None,
            failures: None,
            format: Rc::new(format),
            theme,
        }
    }

    /// Two panels side by side each lay out their sections in one column.
    fn arrange_inspectors(&mut self) {
        let wide = self.inspectors.len() == 1;
        for inspector in &mut self.inspectors {
            inspector.wide = wide;
        }
    }

    fn focus_inspector(&self, id: ProcessId, cx: &Context<Self>) {
        if let Some(inspector) = self.inspectors.iter().find(|i| i.id == id) {
            inspector.focus(&cx.child(route(id)));
        }
    }

    fn performance(&self, metric: Metric, toolbar: Stack, cx: &ViewContext<Self>) -> Stack {
        let history = &self.model.history;
        let caption = |text: &str| {
            label(text)
                .size(windows_ui::Metric::CaptionFontSize)
                .color(Color::TextSecondary)
        };
        let span = self.span.round();
        let overall = metric == Metric::Memory || self.cpu_view == CpuView::Overall;
        let hover = self.hover.filter(|_| overall);
        let readout = hover
            .and_then(|fraction| performance::inspect(history, metric, self.span, fraction))
            .map_or_else(
                || "100%".into(),
                |(age, value)| {
                    let value = value.map_or_else(|| "--".into(), |value| format!("{value:.1}%"));
                    format!("{age:.0} s ago: {value}")
                },
            );
        let mut chart = performance::chart(
            history,
            metric,
            self.cpu_view,
            self.span,
            hover,
            &self.format,
        )
        .focusable(true);
        let zoom = cx.callback(Message::Zoom);
        chart = chart.on_wheel(move |input| {
            input.event().ctrl && {
                input.call(&zoom, input.event().notches);
                true
            }
        });
        for (key, notches) in [
            (VirtualKey::Plus, 1.0),
            (VirtualKey::Add, 1.0),
            (VirtualKey::Minus, -1.0),
            (VirtualKey::Subtract, -1.0),
        ] {
            chart = chart.on_key(key, cx.callback(move |()| Message::Zoom(notches)));
        }
        if overall {
            chart = chart.on_hover(cx.callback(|hover: Hover| {
                Message::Hover((hover.phase == HoverPhase::Move).then(|| hover.fraction_x()))
            }));
        }
        column()
            .width(Length::Fill(1.0))
            .spacing(8.0)
            .child(
                row()
                    .child(
                        label(metric.label())
                            .size(windows_ui::Metric::TitleFontSize)
                            .width(Length::Fill(1.0)),
                    )
                    .child(label(metric.summary(history)).size(windows_ui::Metric::TitleFontSize)),
            )
            .child(toolbar)
            .child(
                row()
                    .child(caption(&format!("Usage over {span} seconds")).width(Length::Fill(1.0)))
                    .child(caption(&readout)),
            )
            .child(chart)
            .child(
                row()
                    .child(caption(&format!("{span} seconds ago")).width(Length::Fill(1.0)))
                    .child(caption("Latest sample")),
            )
            .child(label(performance::description(history, metric, self.cpu_view)).wrap())
    }
}

/// The page shown beside the navigation.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Processes,
    Details,
    Performance(Metric),
}
fn main() -> Result<()> {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => fail(&error),
    };
    let source = Source::open(&options).unwrap_or_else(|error| fail(&error));
    let theme = if options.dense {
        dense_theme()
    } else {
        Theme::FLUENT
    };
    let task_manager = TaskManager::new(&options, source, theme);
    let failed = Rc::clone(&task_manager.failed);
    Application::new("Task Manager")
        .size(960.0, 640.0)
        .run(task_manager)?;
    if failed.get() {
        std::process::exit(1);
    }
    Ok(())
}

/// A dense style in another brand: compact controls, smaller text, square corners, and a teal
/// accent in both modes.
fn dense_theme() -> Theme {
    let teal = |palette: Palette, text: Rgba| Palette {
        accent: Rgba::from_rgb8(0x00, 0x80, 0x80),
        accent_hover: Rgba::from_rgb8(0x00, 0x73, 0x73),
        accent_pressed: Rgba::from_rgb8(0x00, 0x66, 0x66),
        accent_text: text,
        accent_text_hover: text,
        accent_text_pressed: text,
        text_on_accent: Rgba::from_rgb8(0xFF, 0xFF, 0xFF),
        ..palette
    };
    Theme {
        light: teal(Palette::LIGHT, Rgba::from_rgb8(0x00, 0x66, 0x66)),
        dark: teal(Palette::DARK, Rgba::from_rgb8(0x4D, 0xD0, 0xD0)),
        appearance: Appearance::System,
        metrics: Metrics {
            font_size: 12.0,
            caption_font_size: 11.0,
            body_large_font_size: 14.0,
            subtitle_font_size: 16.0,
            title_font_size: 20.0,
            corner_radius: 0.0,
            overlay_corner_radius: 2.0,
            control_padding_x: 8.0,
            field_padding_x: 6.0,
            ..Metrics::COMPACT
        },
    }
}

fn fail(error: &str) -> ! {
    eprintln!("{error}");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::{Column, Item};
    use windows_ui::testing::*;

    fn demo() -> Harness<TaskManager> {
        let options =
            Options::parse(["--demo", "--processes"].map(String::from).into_iter()).unwrap();
        let source = Source::open(&options).unwrap();
        let mut harness =
            Harness::new(TaskManager::new(&options, source, Theme::FLUENT)).size(1200.0, 800.0);
        harness.wait_until(Duration::from_secs(10), |tm| !tm.model.processes.is_empty());
        harness
    }

    /// Selects the `nth` process row and returns its name.
    fn select(harness: &mut Harness<TaskManager>, nth: usize) -> String {
        let (selection, name) = harness
            .component()
            .model
            .rows
            .iter()
            .filter_map(|row| match &row.item {
                Item::Process(process) => Some((row.item.selection(), process.name.clone())),
                Item::Group(_) => None,
            })
            .nth(nth)
            .unwrap();
        harness.send(Message::Select(selection));
        name
    }

    fn focused(harness: &Harness<TaskManager>) -> String {
        harness.focused().unwrap().name().to_string()
    }

    #[test]
    fn inspector_panels_keep_their_own_focus_and_layout() {
        let mut harness = demo();
        let first = select(&mut harness, 0);
        harness.send(Message::Open);
        assert_eq!(focused(&harness), format!("Close {first}"));
        assert!(harness.component().inspectors[0].wide);

        let second = select(&mut harness, 1);
        assert_ne!(first, second);
        harness.send(Message::Compare);
        let names: Vec<_> = harness
            .component()
            .inspectors
            .iter()
            .map(|i| i.name.clone())
            .collect();
        assert_eq!(names, [first.as_str(), second.as_str()]);
        assert!(harness.component().inspectors.iter().all(|i| !i.wide));
        assert_eq!(focused(&harness), format!("Close {second}"));

        harness.click(Query::name(&format!("Close {first}")));
        let names: Vec<_> = harness
            .component()
            .inspectors
            .iter()
            .map(|i| i.name.clone())
            .collect();
        assert_eq!(names, [second.as_str()]);
        assert!(harness.component().inspectors[0].wide);
        assert_eq!(focused(&harness), format!("Close {second}"));
    }

    /// Select, re-sort, open the context menu, take a snapshot that reorders the rows, then
    /// invoke: the command acts on the process that was selected.
    #[test]
    fn a_menu_command_targets_the_process_selected_before_a_snapshot() {
        let mut harness = demo();
        let (selection, target, name) = {
            let rows = &harness.component().model.rows;
            let named = |name: &str| {
                rows.iter()
                    .filter(|row| matches!(&row.item, Item::Process(p) if p.name == name))
                    .count()
            };
            rows.iter()
                .find_map(|row| match &row.item {
                    Item::Process(process) if named(&process.name) == 1 => {
                        Some((row.item.selection(), process.id, process.name.clone()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        harness.send(Message::Select(selection));
        harness.send(Message::Sort(Column::Cpu));
        let before = harness.component().model.selected_row();
        harness.right_click(Query::name(&name));
        let points = harness.component().model.history.points.len();
        harness.advance(Duration::from_secs(1));
        harness.wait_until(Duration::from_secs(10), |tm| {
            tm.model.history.points.len() > points
        });
        assert_ne!(harness.component().model.selected_row(), before);
        harness.click(Query::name("Details").and(Query::role(Role::MenuItem(None))));
        assert_eq!(harness.component().inspectors[0].id, target);
    }
}
