#![windows_subsystem = "windows"]

use std::time::{Duration, Instant};
use windows_ui::*;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const TOPPINGS: [&str; 4] = ["Cheese", "Olives", "Peppers", "Basil"];
const CRUSTS: [&str; 5] = ["Thin", "Hand tossed", "Deep dish", "Stuffed", "Gluten free"];
const ACTIONS: [&str; 3] = ["Save", "Share", "Reset"];
const TABS: [&str; 3] = ["General", "Privacy", "About"];
const PARAGRAPH: &str = "Labels wrap at word boundaries to fit the width they are given and grow \
    as tall as their lines need. Resize the window to watch this paragraph reflow, the next one \
    stop at two lines with an ellipsis, and the last one stay on a single trimmed line.";

#[derive(Default)]
struct Gallery {
    clicks: u32,
    notify: bool,
    enabled: bool,
    size: usize,
    toppings: Vec<usize>,
    crust: Option<usize>,
    action: Option<usize>,
    /// When the stopwatch started, and the task that refreshes it.
    stopwatch: Option<(Instant, Task)>,
    elapsed: Duration,
    /// The running prime count; dropping the task discards its result.
    counting: Option<Task>,
    primes: Option<usize>,
    notes: String,
    volume: f64,
    tab: usize,
    expanded: bool,
    confirming: bool,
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

#[derive(Clone)]
enum Message {
    Click,
    Notify(bool),
    Enable(bool),
    Size(usize),
    Topping(usize),
    Crust(usize),
    Action(usize),
    Stopwatch,
    Tick,
    Count,
    Counted(usize),
    Notes(String),
    Volume(f64),
    Tab(usize),
    Expand(bool),
    Confirm(bool),
    Reset,
}

const PRIME_LIMIT: usize = 5_000_000;

/// Counts primes with a sieve: enough work to notice on the UI thread.
fn count_primes(limit: usize) -> usize {
    let mut composite = vec![false; limit];
    let mut count = 0;
    for n in 2..limit {
        if !composite[n] {
            count += 1;
            for multiple in (n * n..limit).step_by(n) {
                composite[multiple] = true;
            }
        }
    }
    count
}

fn tick(cx: &Context<Gallery>) -> Task {
    let timer = cx.timer(Duration::from_millis(50));
    cx.spawn(async move {
        timer.await;
        Message::Tick
    })
}

impl Component for Gallery {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Click => self.clicks += 1,
            Message::Notify(notify) => self.notify = notify,
            Message::Enable(enabled) => self.enabled = enabled,
            Message::Size(size) => self.size = size,
            Message::Topping(topping) => {
                if let Some(index) = self.toppings.iter().position(|t| *t == topping) {
                    self.toppings.remove(index);
                } else {
                    self.toppings.push(topping);
                }
            }
            Message::Crust(crust) => self.crust = Some(crust),
            Message::Action(action) => self.action = Some(action),
            Message::Stopwatch => {
                if self.stopwatch.take().is_none() {
                    self.stopwatch = Some((Instant::now(), tick(cx)));
                    self.elapsed = Duration::ZERO;
                }
            }
            Message::Tick => {
                if let Some((start, task)) = &mut self.stopwatch {
                    self.elapsed = start.elapsed();
                    *task = tick(cx);
                }
            }
            Message::Count => {
                if self.counting.take().is_none() {
                    let work = cx.background(|| count_primes(PRIME_LIMIT));
                    self.counting = Some(cx.spawn(async move { Message::Counted(work.await) }));
                    self.primes = None;
                }
            }
            Message::Counted(primes) => {
                self.counting = None;
                self.primes = Some(primes);
            }
            Message::Notes(notes) => self.notes = notes,
            Message::Volume(volume) => self.volume = volume,
            Message::Tab(tab) => self.tab = tab,
            Message::Expand(expanded) => self.expanded = expanded,
            Message::Confirm(confirming) => self.confirming = confirming,
            Message::Reset => {
                self.clicks = 0;
                self.confirming = false;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let heading = |text| label(text).size(20.0);
        let content = column()
            .padding(24.0)
            .spacing(12.0)
            .align(Align::Start)
            .child(heading("Buttons"))
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button("Click me")
                            .tooltip("Counts your clicks")
                            .on_click(cx.message(Message::Click)),
                    )
                    .child(button("Disabled").enabled(false))
                    .child(label(format!("Clicked {} times", self.clicks))),
            )
            .child(heading("Toggles"))
            .child(
                check_box(self.enabled, "Enable the size options")
                    .on_change(cx.callback(Message::Enable)),
            )
            .child(check_box(true, "Disabled and checked").enabled(false))
            .child(
                toggle_switch(self.notify, "Notifications")
                    .tooltip("Rest the pointer here to see a tooltip")
                    .on_change(cx.callback(Message::Notify)),
            )
            .child(heading("Size"))
            .child(row().spacing(16.0).roving(Roving::Select).children(
                SIZES.iter().enumerate().map(|(index, size)| {
                    radio_button(self.size == index, *size)
                        .enabled(self.enabled)
                        .on_select(cx.message(Message::Size(index)))
                }),
            ))
            .child(heading("Toppings"))
            .child(row().spacing(8.0).roving(Roving::Focus).children(
                TOPPINGS.iter().enumerate().map(|(index, topping)| {
                    chip(self.toppings.contains(&index), topping)
                        .on_click(cx.message(Message::Topping(index)))
                }),
            ))
            .child(heading("Values"))
            .child(
                row()
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(
                        slider(self.volume, 0.0..=100.0)
                            .step(5.0)
                            .name("Volume")
                            .width(Length::Fixed(240.0))
                            .on_change(cx.callback(Message::Volume)),
                    )
                    .child(label(format!("Volume {}", self.volume))),
            )
            .child(progress_bar(self.volume as f32 / 100.0).width(Length::Fixed(240.0)))
            .child(heading("Tabs"))
            .child(tabs(TABS, self.tab).on_select(cx.callback(Message::Tab)))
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
                .width(Length::Fixed(360.0))
                .on_toggle(cx.callback(Message::Expand)),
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
                            .on_select(cx.callback(Message::Crust)),
                    )
                    .child(menu_button("Actions", cx))
                    .child(label(match self.action {
                        Some(action) => format!("Last action: {}", ACTIONS[action]),
                        None => String::new(),
                    })),
            )
            .child(heading("Dialogs"))
            .child(
                button("Reset clicks...")
                    .enabled(self.clicks > 0)
                    .on_click(cx.message(Message::Confirm(true))),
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
                .primary_button("Reset", cx.message(Message::Reset))
                .close_button("Cancel")
                .on_close(cx.message(Message::Confirm(false)))
            }))
            .child(heading("Tasks"))
            .child(
                row()
                    .spacing(8.0)
                    .align(Align::Center)
                    .child(
                        button(if self.stopwatch.is_some() {
                            "Stop"
                        } else {
                            "Start"
                        })
                        .width(Length::Fixed(80.0))
                        .on_click(cx.message(Message::Stopwatch)),
                    )
                    .child(label(format!("{:.1} s", self.elapsed.as_secs_f32()))),
            )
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
                        .on_click(cx.message(Message::Count)),
                    )
                    .child(label(match (self.primes, &self.counting) {
                        (_, Some(_)) => format!("Counting primes below {PRIME_LIMIT}..."),
                        (Some(primes), None) => {
                            format!("{primes} primes below {PRIME_LIMIT}")
                        }
                        (None, None) => String::new(),
                    })),
            )
            .child(heading("Images"))
            .child(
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
                                image(&self.sunset.0)
                                    .stretch(stretch)
                                    .width(Length::Fixed(88.0))
                                    .height(Length::Fixed(88.0))
                                    .tooltip(name),
                            )
                    }),
                ),
            )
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
                    .span(span("count a click").on_click(cx.message(Message::Click)))
                    .span(" or ")
                    .span(
                        span("clear the notes below")
                            .on_click(cx.message(Message::Notes(String::new()))),
                    )
                    .span(", and each is its own Tab stop.")
                    .wrap(),
            )
            .child(
                scroll_view(
                    text_area(self.notes.clone())
                        .name("Notes")
                        .on_change(cx.callback(Message::Notes)),
                )
                .height(Length::Fixed(120.0)),
            );
        scroll_view(content).into()
    }
}

/// A button that opens a menu, built from `popup` outside the library.
fn menu_button(text: &'static str, cx: &mut ViewContext<Gallery>) -> Popup {
    let items = ACTIONS.iter().enumerate().map(|(index, action)| {
        row()
            .padding_xy(12.0, 6.0)
            .min_height(32.0)
            .align(Align::Center)
            .corner_radius(4.0)
            .hover(Style::new().fill(Color::SubtleFillHover))
            .pressed(Style::new().fill(Color::SubtleFillPressed))
            .on_click(cx.message(Message::Action(index)))
            .child(label(*action))
    });
    let menu = column()
        .width(Length::Fill(1.0))
        .padding(4.0)
        .spacing(2.0)
        .corner_radius(8.0)
        .style(
            Style::new()
                .fill(Color::Surface)
                .stroke(Color::SurfaceStroke),
        )
        .children(items);
    popup(button(text), menu)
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
        let stack = stack.role(Role::CheckBox(value.selected));
        value.frame.apply(stack.child(label(value.text)))
    }
}

fn main() -> Result<()> {
    Application::new("Gallery")
        .size(560.0, 640.0)
        .run(Gallery::default())
}
