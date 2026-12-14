#![windows_subsystem = "windows"]

use windows_ui::*;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const TOPPINGS: [&str; 4] = ["Cheese", "Olives", "Peppers", "Basil"];
const CRUSTS: [&str; 5] = ["Thin", "Hand tossed", "Deep dish", "Stuffed", "Gluten free"];
const ACTIONS: [&str; 3] = ["Save", "Share", "Reset"];

#[derive(Default)]
struct Gallery {
    clicks: u32,
    notify: bool,
    enabled: bool,
    size: usize,
    toppings: Vec<usize>,
    crust: Option<usize>,
    action: Option<usize>,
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
}

impl Component for Gallery {
    type Message = Message;

    fn update(&mut self, message: Message) {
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
                    .child(button("Click me").on_click(cx.message(Message::Click)))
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
                toggle_switch(self.notify, "Notifications").on_change(cx.callback(Message::Notify)),
            )
            .child(heading("Size"))
            .child(
                row()
                    .spacing(16.0)
                    .children(SIZES.iter().enumerate().map(|(index, size)| {
                        radio_button(self.size == index, *size)
                            .enabled(self.enabled)
                            .on_select(cx.message(Message::Size(index)))
                    })),
            )
            .child(heading("Toppings"))
            .child(row().spacing(8.0).children(TOPPINGS.iter().enumerate().map(
                |(index, topping)| {
                    chip(self.toppings.contains(&index), topping)
                        .on_click(cx.message(Message::Topping(index)))
                },
            )))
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
        value.frame.apply(stack.child(label(value.text)))
    }
}

fn main() -> Result<()> {
    Application::new("Gallery")
        .size(560.0, 560.0)
        .run(Gallery::default())
}
