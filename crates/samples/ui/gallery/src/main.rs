#![windows_subsystem = "windows"]

use std::time::{Duration, Instant};
use windows_ui::*;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const TOPPINGS: [&str; 12] = [
    "Cheese",
    "Olives",
    "Peppers",
    "Basil",
    "Mushrooms",
    "Onions",
    "Pineapple",
    "Spinach",
    "Tomatoes",
    "Garlic",
    "Jalapenos",
    "Artichokes",
];
const CRUSTS: [&str; 5] = ["Thin", "Hand tossed", "Deep dish", "Stuffed", "Gluten free"];
const ACTIONS: [&str; 3] = ["Save", "Share", "Reset"];
const TABS: [&str; 3] = ["General", "Privacy", "About"];
const PARAGRAPH: &str = "Labels wrap at word boundaries to fit the width they are given and grow \
    as tall as their lines need. Resize the window to watch this paragraph reflow, the next one \
    stop at two lines with an ellipsis, and the last one stay on a single trimmed line.";

/// The gallery owns one child component per panel and routes each panel's messages to it.
#[derive(Default)]
struct Gallery {
    theme: Theme,
    dense: bool,
    buttons: Buttons,
    choices: Choices,
    tasks: Tasks,
    chart: Chart,
    text: Text,
    sunset: Sunset,
}

/// A gradient made from pixels once, so every frame shows the same source.
struct Sunset(ImageSource);

impl Default for Sunset {
    fn default() -> Self {
        let (width, height) = (128, 64);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
                let [r, g, b] = [255.0, 96.0 + 120.0 * y, 64.0 + 160.0 * x];
                rgba.extend([r as u8, g as u8, b as u8, 255]);
            }
        }
        Self(ImageSource::from_rgba(width as u32, height as u32, &rgba))
    }
}

enum Message {
    Dense(bool),
    Buttons(ButtonsMessage),
    Choices(ChoicesMessage),
    Tasks(TasksMessage),
    Chart(ChartMessage),
    Text(TextMessage),
}

/// The text panel's links count clicks in the buttons panel.
fn text_message(message: TextMessage) -> Message {
    match message {
        TextMessage::CountClick => Message::Buttons(ButtonsMessage::Click),
        message => Message::Text(message),
    }
}

impl Component for Gallery {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Dense(dense) => {
                self.dense = dense;
                self.theme = if dense { dense_theme() } else { Theme::FLUENT };
            }
            Message::Buttons(message) => self
                .buttons
                .update(message, &mut cx.child(Message::Buttons)),
            Message::Choices(message) => self
                .choices
                .update(message, &mut cx.child(Message::Choices)),
            Message::Tasks(message) => self.tasks.update(message, &mut cx.child(Message::Tasks)),
            Message::Chart(message) => self.chart.update(message, &mut cx.child(Message::Chart)),
            Message::Text(message) => self.text.update(message, &mut cx.child(text_message)),
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = column()
            .padding(24.0)
            .spacing(12.0)
            .align(Align::Start)
            .child(
                toggle_switch(self.dense, "Dense branded style")
                    .on_change(cx.callback(Message::Dense)),
            )
            .child(
                self.buttons
                    .view(&mut cx.child(|g: &Self| &g.buttons, Message::Buttons)),
            )
            .child(
                self.choices
                    .view(&mut cx.child(|g: &Self| &g.choices, Message::Choices)),
            )
            .child(
                self.tasks
                    .view(&mut cx.child(|g: &Self| &g.tasks, Message::Tasks)),
            )
            .child(
                self.chart
                    .view(&mut cx.child(|g: &Self| &g.chart, Message::Chart)),
            )
            .child(images(&self.sunset))
            .child(
                self.text
                    .view(&mut cx.child(|g: &Self| &g.text, text_message)),
            );
        scroll_view(content).into()
    }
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
        ..Theme::FLUENT
    }
}

fn heading(text: &'static str) -> Label {
    label(text).size(Metric::SubtitleFontSize)
}

/// A section's parts, spaced and aligned as the gallery lays out its sections.
fn section() -> Stack {
    column().spacing(12.0).align(Align::Start)
}

#[derive(Default)]
struct Buttons {
    clicks: u32,
    confirming: bool,
    hide_count: bool,
}

#[derive(Clone)]
enum ButtonsMessage {
    Click,
    Add(u32),
    Confirm(bool),
    Reset,
    HideCount(bool),
}

impl Component for Buttons {
    type Message = ButtonsMessage;

    fn update(&mut self, message: ButtonsMessage, _: &mut Context<Self>) {
        match message {
            ButtonsMessage::Click => self.clicks += 1,
            ButtonsMessage::Add(count) => self.clicks += count,
            ButtonsMessage::Confirm(confirming) => self.confirming = confirming,
            ButtonsMessage::Reset => {
                self.clicks = 0;
                self.confirming = false;
            }
            ButtonsMessage::HideCount(hide) => self.hide_count = hide,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let count = if self.hide_count {
            String::new()
        } else {
            format!("Clicked {} times", self.clicks)
        };
        let buttons = row()
            .spacing(8.0)
            .align(Align::Center)
            .child(
                button("Click me")
                    .tooltip("Counts your clicks")
                    .on_click(cx.message(ButtonsMessage::Click)),
            )
            .child(button("Disabled").enabled(false))
            .child(label(count).wrap());
        section()
            .child(heading("Buttons"))
            // Right-click the buttons, or press Shift+F10 or the Menu key on one.
            .child(context_menu(buttons, self.menu_items(cx)))
            .child(heading("Menus"))
            .child(menu(button("Options"), self.menu_items(cx)))
            .child(
                menu_bar()
                    .menu(menu_item("Clicks").access_key('C'), self.menu_items(cx))
                    .menu(
                        menu_item("Help").access_key('H'),
                        [menu_item("About")
                            .access_key('A')
                            .on_click(cx.message(ButtonsMessage::Click))],
                    ),
            )
            .child(heading("Dialogs"))
            .child(
                button("Reset clicks...")
                    .enabled(self.clicks > 0)
                    .on_click(cx.message(ButtonsMessage::Confirm(true))),
            )
            .children(self.confirming.then(|| {
                dialog(
                    "Reset clicks?",
                    label(format!(
                        "The count of {} clicks goes back to zero. Clicking the button again \
                         starts a new count.",
                        self.clicks
                    ))
                    .wrap(),
                )
                .primary_button("Reset", cx.message(ButtonsMessage::Reset))
                .close_button("Cancel")
                .on_close(cx.message(ButtonsMessage::Confirm(false)))
            }))
            .into()
    }
}

impl Buttons {
    fn menu_items(&self, cx: &mut ViewContext<Self>) -> Vec<MenuItem> {
        vec![
            menu_item("Add a click")
                .icon('\u{E710}')
                .on_click(cx.message(ButtonsMessage::Click)),
            menu_item("Reset clicks")
                .icon('\u{E72C}')
                .enabled(self.clicks > 0)
                .on_click(cx.message(ButtonsMessage::Reset)),
            menu_item("Add").icon('\u{E948}').submenu([
                menu_item("5 clicks").on_click(cx.message(ButtonsMessage::Add(5))),
                menu_item("10 clicks").on_click(cx.message(ButtonsMessage::Add(10))),
            ]),
            menu_separator(),
            menu_item("Hide count")
                .checked(self.hide_count)
                .on_click(cx.message(ButtonsMessage::HideCount(!self.hide_count))),
        ]
    }
}

#[derive(Default)]
struct Choices {
    notify: bool,
    enabled: bool,
    size: usize,
    toppings: Vec<usize>,
    volume: f64,
    tab: usize,
    expanded: bool,
    crust: Option<usize>,
    action: Option<usize>,
}

#[derive(Clone)]
enum ChoicesMessage {
    Notify(bool),
    Enable(bool),
    Size(usize),
    Topping(usize),
    Volume(f64),
    Tab(usize),
    Expand(bool),
    Crust(usize),
    Action(usize),
}

impl Component for Choices {
    type Message = ChoicesMessage;

    fn update(&mut self, message: ChoicesMessage, _: &mut Context<Self>) {
        match message {
            ChoicesMessage::Notify(notify) => self.notify = notify,
            ChoicesMessage::Enable(enabled) => self.enabled = enabled,
            ChoicesMessage::Size(size) => self.size = size,
            ChoicesMessage::Topping(topping) => {
                if let Some(index) = self.toppings.iter().position(|t| *t == topping) {
                    self.toppings.remove(index);
                } else {
                    self.toppings.push(topping);
                }
            }
            ChoicesMessage::Volume(volume) => self.volume = volume,
            ChoicesMessage::Tab(tab) => self.tab = tab,
            ChoicesMessage::Expand(expanded) => self.expanded = expanded,
            ChoicesMessage::Crust(crust) => self.crust = Some(crust),
            ChoicesMessage::Action(action) => self.action = Some(action),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        section()
            .child(heading("Toggles"))
            .child(
                check_box(self.enabled, "Enable the size options")
                    .on_change(cx.callback(ChoicesMessage::Enable)),
            )
            .child(check_box(true, "Disabled and checked").enabled(false))
            .child(
                toggle_switch(self.notify, "Notifications")
                    .tooltip("Rest the pointer here to see a tooltip")
                    .on_change(cx.callback(ChoicesMessage::Notify)),
            )
            .child(heading("Size"))
            .child(row().spacing(16.0).roving(Roving::Select).children(
                SIZES.iter().enumerate().map(|(index, size)| {
                    radio_button(self.size == index, *size)
                        .enabled(self.enabled)
                        .on_select(cx.message(ChoicesMessage::Size(index)))
                }),
            ))
            .child(heading("Toppings"))
            // The chips wrap to the window's width, with arrow keys moving among them.
            .child(
                column()
                    .roving(Roving::Focus)
                    .child(
                        panel(Wrap { spacing: 8.0 }).children(TOPPINGS.iter().enumerate().map(
                            |(index, topping)| {
                                chip(self.toppings.contains(&index), topping)
                                    .on_click(cx.message(ChoicesMessage::Topping(index)))
                            },
                        )),
                    ),
            )
            .child(heading("Values"))
            .child(
                row()
                    .width(Length::Fill(1.0))
                    .max_width(340.0)
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(
                        slider(self.volume, 0.0..=100.0)
                            .step(5.0)
                            .name("Volume")
                            .width(Length::Fill(1.0))
                            .on_change(cx.callback(ChoicesMessage::Volume)),
                    )
                    .child(label(format!("Volume {}", self.volume))),
            )
            .child(
                progress_bar(self.volume as f32 / 100.0)
                    .name("Volume level")
                    .width(Length::Fixed(240.0)),
            )
            .child(heading("Tabs"))
            .child(tabs(TABS, self.tab).on_select(cx.callback(ChoicesMessage::Tab)))
            .child(label(match self.tab {
                0 => "General settings go here.",
                1 => "Privacy settings go here.",
                _ => "A gallery of windows-ui controls.",
            }))
            .child(
                expander(
                    "Advanced",
                    self.expanded,
                    label("Expanders show or hide their content.").wrap(),
                )
                .width(Length::Fill(1.0))
                .max_width(360.0)
                .on_toggle(cx.callback(ChoicesMessage::Expand)),
            )
            .child(heading("Pickers"))
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        combo_box(CRUSTS, self.crust)
                            .placeholder("Pick a crust")
                            .width(Length::Fixed(180.0))
                            .on_select(cx.callback(ChoicesMessage::Crust)),
                    )
                    .child(menu_button("Actions", cx)),
            )
            .children(
                self.action
                    .map(|action| label(format!("Last action: {}", ACTIONS[action]))),
            )
            .into()
    }
}

/// A stopwatch that records laps, and a prime count on a background thread.
#[derive(Default)]
struct Tasks {
    /// When the stopwatch started, and the task that refreshes it.
    stopwatch: Option<(Instant, Task)>,
    elapsed: Duration,
    laps: Vec<Duration>,
    /// The running prime count; dropping the task discards its result.
    counting: Option<Task>,
    primes: Option<usize>,
}

#[derive(Clone)]
enum TasksMessage {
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

    fn update(&mut self, message: TasksMessage, cx: &mut Context<Self>) {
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

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let running = self.stopwatch.is_some();
        section()
            .child(heading("Tasks"))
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
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if self.counting.is_some() {
                            "Cancel"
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
                        .wrap(),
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

/// A load history drawn as a chart, sampled by a timer while recording. Dragging over the chart or
/// pressing the arrow keys inspects a sample.
#[derive(Default)]
struct Chart {
    samples: Vec<f32>,
    /// The task that takes the next sample while recording.
    recording: Option<Task>,
    /// The inspected sample, or the latest when `None`.
    selected: Option<usize>,
    /// How many samples have been taken.
    taken: u32,
}

#[derive(Clone)]
enum ChartMessage {
    Record,
    Sample,
    Select(usize),
}

const CHART_SAMPLES: usize = 60;
const CHART_WIDTH: f32 = 360.0;
const CHART_HEIGHT: f32 = 120.0;

fn sample(cx: &Context<Chart>) -> Task {
    let timer = cx.timer(Duration::from_millis(200));
    cx.spawn(async move {
        timer.await;
        ChartMessage::Sample
    })
}

impl Chart {
    /// A made-up load percentage: two waves and some noise.
    fn next(&mut self) -> f32 {
        self.taken += 1;
        let t = self.taken as f32 * 0.2;
        let noise = (self.taken.wrapping_mul(2_654_435_761) >> 22) as f32 / 1024.0 - 0.5;
        (50.0 + 25.0 * (t * 0.7).sin() + 12.0 * (t * 2.3).sin() + 10.0 * noise).clamp(0.0, 100.0)
    }
}

impl Component for Chart {
    type Message = ChartMessage;

    fn update(&mut self, message: ChartMessage, cx: &mut Context<Self>) {
        match message {
            ChartMessage::Record => {
                if self.recording.take().is_none() {
                    self.recording = Some(sample(cx));
                }
            }
            ChartMessage::Sample => {
                let value = self.next();
                self.samples.push(value);
                if self.samples.len() > CHART_SAMPLES {
                    self.samples.remove(0);
                    self.selected = self.selected.map(|index| index.saturating_sub(1));
                }
                // Samples arrive only while recording: pausing drops the task.
                self.recording = Some(sample(cx));
            }
            ChartMessage::Select(index) => {
                self.selected = (index + 1 < self.samples.len()).then_some(index);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let count = self.samples.len();
        let selected = self.selected.unwrap_or(count.saturating_sub(1));
        let status = match self.samples.get(selected) {
            Some(value) => format!("Sample {} of {count}: {value:.0}%", selected + 1),
            None => "No samples".to_string(),
        };
        let samples = self.samples.clone();
        let chart = drawing(move |draw| {
            let (width, height) = (draw.width(), draw.height());
            for line in 1..4 {
                let y = (height * line as f32 / 4.0).round() + 0.5;
                draw.line((0.0, y), (width, y), 1.0, Color::ControlStroke);
            }
            let step = width / (CHART_SAMPLES - 1) as f32;
            let start = CHART_SAMPLES - samples.len();
            let points: Vec<_> = samples
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    (
                        (start + index) as f32 * step,
                        height * (1.0 - value / 100.0),
                    )
                })
                .collect();
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                let mut area = points.clone();
                area.extend([(last.0, height), (first.0, height)]);
                draw.polygon(&area, Color::SubtleFillPressed);
                draw.polyline(&points, 2.0, Color::Accent);
                let x = points[selected].0;
                draw.line((x, 0.0), (x, height), 1.0, Color::Text);
            }
            draw.stroke(
                0.5,
                0.5,
                width - 1.0,
                height - 1.0,
                1.0,
                Color::ControlStrongStroke,
            );
        })
        .width(Length::Fixed(CHART_WIDTH))
        .height(Length::Fixed(CHART_HEIGHT));

        let select = |index: usize| cx.message(ChartMessage::Select(index));
        let last = count.saturating_sub(1);
        let mut scrubber = column()
            .child(chart)
            .name("Load history")
            .value(status.clone());
        if count > 0 {
            let start = CHART_SAMPLES - count;
            let pick = cx.callback(move |drag: Drag| {
                let step = CHART_WIDTH / (CHART_SAMPLES - 1) as f32;
                let index = ((drag.x / step).round() as usize).clamp(start, CHART_SAMPLES - 1);
                ChartMessage::Select(index - start)
            });
            scrubber = scrubber
                .role(Role::Slider)
                .range(RangeValue {
                    value: selected as f64,
                    min: 0.0,
                    max: last as f64,
                    small_change: 1.0,
                    large_change: 10.0,
                })
                .on_drag(pick)
                .on_set_value(cx.callback(move |to: f64| {
                    ChartMessage::Select((to.round().max(0.0) as usize).min(last))
                }))
                .on_key(VirtualKey::Left, select(selected.saturating_sub(1)))
                .on_key(VirtualKey::Right, select((selected + 1).min(last)))
                .on_key(VirtualKey::Home, select(0))
                .on_key(VirtualKey::End, select(last));
        }

        section()
            .child(heading("Drawing"))
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if self.recording.is_some() {
                            "Pause"
                        } else {
                            "Record"
                        })
                        .width(Length::Fixed(80.0))
                        .on_click(cx.message(ChartMessage::Record)),
                    )
                    .child(label(status)),
            )
            .child(scrubber)
            .into()
    }
}

/// A stateless part of a view is a function rather than a component.
fn images(sunset: &Sunset) -> Stack {
    section().child(heading("Images")).child(
        row().spacing(8.0).children(
            [
                ("Uniform", Stretch::Uniform),
                ("Uniform to fill", Stretch::UniformToFill),
                ("Fill", Stretch::Fill),
                ("None", Stretch::None),
            ]
            .map(|(name, stretch)| {
                column()
                    .padding(4.0)
                    .style(Style::new().stroke(Color::ControlStroke))
                    .child(
                        image(&sunset.0)
                            .stretch(stretch)
                            .width(Length::Fixed(88.0))
                            .height(Length::Fixed(88.0))
                            .tooltip(name),
                    )
            }),
        ),
    )
}

#[derive(Default)]
struct Text {
    notes: String,
}

#[derive(Clone)]
enum TextMessage {
    Notes(String),
    /// Raised by a link; the gallery counts it in the buttons panel.
    CountClick,
}

impl Component for Text {
    type Message = TextMessage;

    fn update(&mut self, message: TextMessage, _: &mut Context<Self>) {
        match message {
            TextMessage::Notes(notes) => self.notes = notes,
            TextMessage::CountClick => {}
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        section()
            .child(heading("Text"))
            .child(label(PARAGRAPH).wrap())
            .child(label(PARAGRAPH).max_lines(2))
            .child(label(PARAGRAPH).ellipsis())
            .child(
                label("Spans can be ")
                    .span(span("bold").bold())
                    .span(", ")
                    .span(span("italic").italic())
                    .span(", ")
                    .span(span("underlined").underline())
                    .span(", ")
                    .span(span("struck").strikethrough())
                    .span(", ")
                    .span(span("accented").color(Color::Accent))
                    .span(", or ")
                    .span(span("monospaced").font("Consolas"))
                    .span(", and they wrap with the rest of the text.")
                    .wrap(),
            )
            .child(
                label("Links can ")
                    .span(span("count a click").on_click(cx.message(TextMessage::CountClick)))
                    .span(" or ")
                    .span(
                        span("clear the notes below")
                            .on_click(cx.message(TextMessage::Notes(String::new()))),
                    )
                    .span(", and each is its own Tab stop.")
                    .wrap(),
            )
            .child(
                scroll_view(
                    text_area(self.notes.clone())
                        .name("Notes")
                        .on_change(cx.callback(TextMessage::Notes)),
                )
                .height(Length::Fixed(120.0)),
            )
            .into()
    }
}

/// A button that opens a menu, built from `popup` outside the library.
fn menu_button(text: &'static str, cx: &mut ViewContext<Choices>) -> Popup {
    let items = ACTIONS.iter().enumerate().map(|(index, action)| {
        subtle(
            row()
                .padding_xy(12.0, 6.0)
                .min_height(Metric::ControlHeight)
                .align(Align::Center),
        )
        .on_click(cx.message(ChoicesMessage::Action(index)))
        .child(label(*action))
    });
    let menu = surface(column().width(Length::Fill(1.0)).padding(4.0).spacing(2.0)).children(items);
    popup(button(text), menu)
}

/// Flows children left to right in lines, starting a line when the next child does not fit: a
/// layout defined outside the library, as WinUI's `WrapPanel` is a `Panel`.
struct Wrap {
    spacing: f32,
}

impl Wrap {
    /// The position of each child of `sizes` within `width`, and the size of all of them.
    fn flow(&self, width: f32, sizes: &[Vector2]) -> (Vec<Vector2>, Vector2) {
        let (mut x, mut y, mut line, mut widest) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut positions = Vec::with_capacity(sizes.len());
        for size in sizes {
            if x > 0.0 && x + size.x > width {
                (x, y, line) = (0.0, y + line + self.spacing, 0.0);
            }
            positions.push(Vector2::new(x, y));
            widest = widest.max(x + size.x);
            line = line.max(size.y);
            x += size.x + self.spacing;
        }
        (positions, Vector2::new(widest, y + line))
    }
}

impl Layout for Wrap {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.measure(index, width))
            .collect();
        self.flow(width, &sizes).1
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let sizes: Vec<_> = (0..children.len())
            .map(|index| children.desired(index))
            .collect();
        let (positions, _) = self.flow(size.x, &sizes);
        for (index, (at, size)) in positions.into_iter().zip(sizes).enumerate() {
            children.place(index, Rect::from_xywh(at.x, at.y, size.x, size.y));
        }
    }
}

/// A rounded toggle defined outside the library from the same public parts as its controls.
struct Chip {
    frame: Frame,
    selected: bool,
    text: &'static str,
    on_click: Option<Callback<()>>,
}

fn chip(selected: bool, text: &'static str) -> Chip {
    Chip {
        frame: Frame::default(),
        selected,
        text,
        on_click: None,
    }
}

impl Chip {
    fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self
    }
}

impl Framed for Chip {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<Chip> for Element {
    fn from(value: Chip) -> Self {
        let (rest, hover) = if value.selected {
            (
                Style::new()
                    .fill(Color::Accent)
                    .foreground(Color::TextOnAccent),
                Style::new().fill(Color::AccentHover),
            )
        } else {
            (
                Style::new()
                    .fill(Color::ControlAltFill)
                    .stroke(Color::ControlStroke),
                Style::new().fill(Color::ControlAltFillHover),
            )
        };
        let mut stack = row()
            .padding_xy(12.0, 6.0)
            .spacing(6.0)
            .align(Align::Center)
            .corner_radius(16.0)
            .style(rest)
            .hover(hover)
            .pressed(Style::new().foreground(Color::TextSecondary));
        if value.selected {
            stack = stack.child(icon('\u{E73E}').size(12.0));
        }
        if let Some(callback) = value.on_click {
            stack = stack.on_click(callback);
        }
        // Assistive technology reads a chip as a check box, so it can tell whether it is selected.
        let stack = stack.role(Role::CheckBox).toggled(value.selected);
        value.frame.apply(stack.child(label(value.text)))
    }
}

fn main() -> Result<()> {
    Application::new("Gallery")
        .size(560.0, 640.0)
        .run(Gallery::default())
}

#[test]
fn narrow_gallery() {
    let mut ui = testing::Harness::new(Gallery::default()).size(320.0, 480.0);
    ui.assert_labels_fit();
    ui.send(Message::Choices(ChoicesMessage::Action(0)));
    ui.send(Message::Choices(ChoicesMessage::Volume(100.0)));
    ui.send(Message::Buttons(ButtonsMessage::Add(1000)));
    ui.send(Message::Tasks(TasksMessage::Count));
    ui.assert_labels_fit();
    ui.click(testing::Query::name("Dense branded style"));
    ui.assert_labels_fit();
}

#[test]
fn counts_primes_at_the_gallery_limit() {
    assert_eq!(count_primes(PRIME_LIMIT), 348_513);
}
