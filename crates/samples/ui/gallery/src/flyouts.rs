use super::*;

const FORMATS: [(&str, &str, &str); 3] = [
    ("PDF", "Keep the page layout for printing", ".pdf"),
    ("CSV", "Open the data in a spreadsheet", ".csv"),
    ("JSON", "Read the records in another app", ".json"),
];
const REPORTS: [&str; 3] = ["Expenses", "Inventory", "Orders"];

#[derive(Default)]
pub struct Flyouts {
    open: bool,
    extensions: bool,
    format: usize,
    selected: usize,
    pinned: Option<usize>,
}

#[derive(Clone)]
pub enum FlyoutsMessage {
    Open(bool),
    Extensions(bool),
    Choose(usize),
    Select(usize),
    Pin(usize),
}

impl Component for Flyouts {
    type Message = FlyoutsMessage;

    fn update(&mut self, message: FlyoutsMessage, _: &mut Context<Self>) {
        match message {
            FlyoutsMessage::Open(open) => self.open = open,
            FlyoutsMessage::Extensions(show) => self.extensions = show,
            FlyoutsMessage::Choose(index) => {
                self.format = index;
                self.open = false;
            }
            FlyoutsMessage::Select(index) => self.selected = index,
            FlyoutsMessage::Pin(index) => self.pinned = Some(index),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let commands = FORMATS
            .iter()
            .enumerate()
            .map(|(index, &(name, detail, extension))| {
                subtle(row())
                    .padding_xy(16.0, 8.0)
                    .align(Align::Center)
                    .child(
                        label("")
                            .span(span(name).semibold())
                            .width(Length::Fixed(72.0)),
                    )
                    .child(label(detail).width(Length::Fill(1.0)))
                    .children(
                        self.extensions
                            .then(|| label(extension).color(Color::TextSecondary)),
                    )
                    .on_click(cx.message(FlyoutsMessage::Choose(index)))
            });
        let picker = surface(column())
            .name("File formats")
            .width(Length::Fixed(522.0))
            .corner_radius(12.0)
            .child(
                row().padding_xy(16.0, 6.0).child(
                    check_box(self.extensions, "Show extensions")
                        .on_change(cx.callback(FlyoutsMessage::Extensions)),
                ),
            )
            .children(commands);
        card("Export format")
            .child(
                row()
                    .spacing(16.0)
                    .align(Align::Center)
                    .child(
                        popup(button("Choose format"), picker)
                            .open(self.open, cx.callback(FlyoutsMessage::Open)),
                    )
                    .child(label(format!("Format: {}", FORMATS[self.format].0))),
            )
            .into()
    }
}

impl Flyouts {
    pub fn context_menu(&self, cx: &ViewContext<Self>) -> Element {
        let reports = cx
            .list(REPORTS.len(), Metric::ControlHeight, |_, index, _| {
                row()
                    .padding_xy(Metric::ControlPaddingX, 0.0)
                    .align(Align::Center)
                    .child(label(REPORTS[index]))
                    .into()
            })
            .name("Reports")
            .selected(Some(self.selected))
            .on_select(cx.callback(FlyoutsMessage::Select))
            .height(Length::Fixed(120.0));
        let pin = menu_item(format!("Pin {}", REPORTS[self.selected]))
            .on_click(cx.message(FlyoutsMessage::Pin(self.selected)));
        card("Pin a report")
            .child(label("Right-click a report or select it and press Shift+F10.").wrap())
            .child(context_menu(reports, [pin]))
            .children(
                self.pinned
                    .map(|index| label(format!("Pinned: {}", REPORTS[index]))),
            )
            .into()
    }
}
