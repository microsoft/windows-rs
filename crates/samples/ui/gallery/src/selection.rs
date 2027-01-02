use super::*;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const CRUSTS: [(&str, &str); 5] = [
    ("Thin", "Light and crisp."),
    ("Hand tossed", "A soft center with a chewy edge."),
    ("Deep dish", "A thick crust with a high edge."),
    ("Stuffed", "Cheese baked into the rim."),
    ("Gluten free", "Made with rice flour."),
];
const EXTRAS: [&str; 3] = ["Gift wrap", "Greeting card", "Printed receipt"];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Log {
    #[default]
    Run,
    Sensor,
}

#[derive(Default)]
pub struct Selection {
    choose_size: bool,
    pub extras: [bool; EXTRAS.len()],
    size: usize,
    notify: bool,
    crust: Option<usize>,
    log: Log,
    short_labels: bool,
    reversed: bool,
    expanded: bool,
}

#[derive(Clone)]
pub enum SelectionMessage {
    ChooseSize(bool),
    Extra(usize, bool),
    AllExtras(bool),
    Size(usize),
    Notify(bool),
    Crust(Option<usize>),
    Select(Log),
    ShortLabels(bool),
    Reverse,
    Expand(bool),
}

impl Component for Selection {
    type Message = SelectionMessage;

    fn update(&mut self, message: SelectionMessage, cx: &Context<Self>) {
        match message {
            SelectionMessage::ChooseSize(choose) => self.choose_size = choose,
            SelectionMessage::Extra(index, on) => self.extras[index] = on,
            SelectionMessage::AllExtras(on) => self.extras.fill(on),
            SelectionMessage::Size(size) => self.size = size,
            SelectionMessage::Notify(notify) => self.notify = notify,
            SelectionMessage::Crust(crust) => {
                self.crust = crust;
                if crust.is_none() {
                    cx.focus("crust");
                }
            }
            SelectionMessage::Select(log) => self.log = log,
            SelectionMessage::ShortLabels(short) => self.short_labels = short,
            SelectionMessage::Reverse => self.reversed = !self.reversed,
            SelectionMessage::Expand(expanded) => self.expanded = expanded,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let all = match self.extras.iter().filter(|&&on| on).count() {
            0 => Toggle::Off,
            count if count == EXTRAS.len() => Toggle::On,
            _ => Toggle::Indeterminate,
        };
        let extras = EXTRAS.iter().enumerate().map(|(index, &name)| {
            check_box(self.extras[index], name)
                .on_change(cx.callback(move |on| SelectionMessage::Extra(index, on)))
        });
        card("Gift options")
            .child(check_box(all, "All extras").on_change(cx.callback(SelectionMessage::AllExtras)))
            .child(column().padding_xy(28.0, 0.0).children(extras))
            .child(check_box(true, "Disabled").enabled(false))
            .into()
    }
}

impl Selection {
    pub fn radios(&self, cx: &ViewContext<Self>) -> Element {
        let sizes = SIZES.iter().enumerate().map(|(index, size)| {
            radio_button(self.size == index, *size)
                .on_select(cx.message(SelectionMessage::Size(index)))
        });
        card("Size")
            .child(
                check_box(self.choose_size, "Choose a size")
                    .on_change(cx.callback(SelectionMessage::ChooseSize)),
            )
            .child(
                row()
                    .spacing(16.0)
                    .roving(Roving::Select)
                    .enabled(self.choose_size)
                    .children(sizes),
            )
            .into()
    }

    pub fn switch(&self, cx: &ViewContext<Self>) -> Element {
        card("Preferences")
            .child(
                toggle_switch(self.notify, "Notifications")
                    .on_change(cx.callback(SelectionMessage::Notify)),
            )
            .into()
    }

    pub fn combo(&self, cx: &ViewContext<Self>) -> Element {
        let crust = combo_box(CRUSTS.map(|(name, _)| name), self.crust)
            .id("crust")
            .name("Crust")
            .placeholder("Pick a crust")
            .width(Length::Fixed(200.0))
            .on_select(cx.callback(|index| SelectionMessage::Crust(Some(index))));
        let clear = button("Clear choice")
            .enabled(self.crust.is_some())
            .on_click(cx.message(SelectionMessage::Crust(None)));
        card("Pizza crust")
            .child(row().spacing(8.0).child(crust).child(clear))
            .children(self.crust.map(|index| label(CRUSTS[index].1).wrap()))
            .into()
    }

    pub fn tabs(&self, cx: &ViewContext<Self>) -> Element {
        // Map the index through the order shown, even when both tabs say "Log".
        let mut logs = [Log::Run, Log::Sensor];
        if self.reversed {
            logs.reverse();
        }
        let selected = logs.iter().position(|&log| log == self.log).unwrap();
        let items = logs.map(|log| {
            let (glyph, name) = match log {
                Log::Run => ('\u{E768}', "Run log"),
                Log::Sensor => ('\u{E9D9}', "Sensor log"),
            };
            row()
                .spacing(8.0)
                .align(Align::Center)
                .child(icon(glyph))
                .child(label(if self.short_labels { "Log" } else { name }))
        });
        let select = cx.callback(move |index: usize| SelectionMessage::Select(logs[index]));
        card("Logs")
            .child(tabs(items, selected).on_select(select))
            .child(label(match self.log {
                Log::Run => "Run log: Test started",
                Log::Sensor => "Sensor log: 42 C",
            }))
            .child(
                check_box(self.short_labels, "Use short labels")
                    .on_change(cx.callback(SelectionMessage::ShortLabels)),
            )
            .child(button("Reverse order").on_click(cx.message(SelectionMessage::Reverse)))
            .into()
    }

    pub fn expander(&self, cx: &ViewContext<Self>) -> Element {
        card("Optional content")
            .child(
                expander(
                    "More options",
                    self.expanded,
                    label("An expander shows or hides its content.").wrap(),
                )
                .width(Length::Fill(1.0))
                .on_toggle(cx.callback(SelectionMessage::Expand)),
            )
            .into()
    }
}
