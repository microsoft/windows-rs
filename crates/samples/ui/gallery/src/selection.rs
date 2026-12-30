use super::*;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const CRUSTS: [&str; 5] = ["Thin", "Hand tossed", "Deep dish", "Stuffed", "Gluten free"];
const EXTRAS: [&str; 3] = ["Gift wrap", "Greeting card", "Printed receipt"];
const TABS: [(char, &str); 3] = [
    ('\u{E715}', "Mail"),
    ('\u{E787}', "Calendar"),
    ('\u{E77B}', "People"),
];

#[derive(Default)]
pub struct Selection {
    choose_size: bool,
    pub extras: [bool; EXTRAS.len()],
    size: usize,
    notify: bool,
    crust: Option<usize>,
    tab: usize,
    expanded: bool,
}

#[derive(Clone)]
pub enum SelectionMessage {
    ChooseSize(bool),
    Extra(usize, bool),
    AllExtras(bool),
    Size(usize),
    Notify(bool),
    Crust(usize),
    Tab(usize),
    Expand(bool),
}

impl Component for Selection {
    type Message = SelectionMessage;

    fn update(&mut self, message: SelectionMessage, _: &mut Context<Self>) {
        match message {
            SelectionMessage::ChooseSize(choose) => self.choose_size = choose,
            SelectionMessage::Extra(index, on) => self.extras[index] = on,
            SelectionMessage::AllExtras(on) => self.extras.fill(on),
            SelectionMessage::Size(size) => self.size = size,
            SelectionMessage::Notify(notify) => self.notify = notify,
            SelectionMessage::Crust(crust) => self.crust = Some(crust),
            SelectionMessage::Tab(tab) => self.tab = tab,
            SelectionMessage::Expand(expanded) => self.expanded = expanded,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let sizes = SIZES.iter().enumerate().map(|(index, size)| {
            radio_button(self.size == index, *size)
                .on_select(cx.message(SelectionMessage::Size(index)))
        });
        let checks = card("Check box and radio buttons")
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
            );
        let all = match self.extras.iter().filter(|&&on| on).count() {
            0 => Toggle::Off,
            count if count == EXTRAS.len() => Toggle::On,
            _ => Toggle::Indeterminate,
        };
        let extras = EXTRAS.iter().enumerate().map(|(index, &name)| {
            check_box(self.extras[index], name)
                .on_change(cx.callback(move |on| SelectionMessage::Extra(index, on)))
        });
        let group = card("Check box for a group")
            .child(check_box(all, "All extras").on_change(cx.callback(SelectionMessage::AllExtras)))
            .child(column().padding_xy(28.0, 0.0).children(extras))
            .child(check_box(true, "Disabled").enabled(false));
        let switch = card("Toggle switch").child(
            toggle_switch(self.notify, "Notifications")
                .on_change(cx.callback(SelectionMessage::Notify)),
        );
        let combo = card("Combo box").child(
            combo_box(CRUSTS, self.crust)
                .name("Crust")
                .placeholder("Pick a crust")
                .width(Length::Fixed(200.0))
                .on_select(cx.callback(SelectionMessage::Crust)),
        );
        let items = TABS.map(|(glyph, name)| {
            row()
                .spacing(8.0)
                .align(Align::Center)
                .child(icon(glyph))
                .child(label(name))
        });
        let tabs = card("Tabs")
            .child(tabs(items, self.tab).on_select(cx.callback(SelectionMessage::Tab)))
            .child(label(format!("{} goes here.", TABS[self.tab].1)));
        let expander = card("Expander").child(
            expander(
                "More options",
                self.expanded,
                label("An expander shows or hides its content.").wrap(),
            )
            .width(Length::Fill(1.0))
            .on_toggle(cx.callback(SelectionMessage::Expand)),
        );
        cards([checks, group, switch, combo, tabs, expander])
    }
}
