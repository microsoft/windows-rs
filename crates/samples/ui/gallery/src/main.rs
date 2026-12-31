#![windows_subsystem = "windows"]

//! The controls windows-ui provides, and others an application can build from the same parts.
//! The `custom` module shows how to build controls outside the library.

mod buttons;
mod custom;
mod drawing;
mod flyouts;
mod images;
mod layout;
mod lists;
mod menus;
mod nav;
mod selection;
mod status;
mod tables;
mod tasks;
mod text;
mod theme;
mod values;

use buttons::*;
use custom::*;
use drawing::*;
use flyouts::*;
use images::*;
use layout::*;
use lists::*;
use menus::*;
use nav::*;
use selection::*;
use status::*;
use tables::*;
use tasks::*;
use text::*;
use theme::*;
use values::*;
use windows_ui::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Page {
    #[default]
    Buttons,
    Menus,
    Flyouts,
    Selection,
    Lists,
    Tables,
    Values,
    Text,
    Status,
    Images,
    Drawing,
    Layout,
    Tasks,
    Theme,
    NumberBox,
    DatePicker,
    SearchBox,
    Chips,
    ProgressRing,
}

/// The pages under each heading of the navigation list.
const SECTIONS: [(&str, &[Page]); 2] = [
    (
        "Controls",
        &[
            Page::Buttons,
            Page::Menus,
            Page::Flyouts,
            Page::Selection,
            Page::Lists,
            Page::Tables,
            Page::Values,
            Page::Text,
            Page::Status,
            Page::Images,
            Page::Drawing,
            Page::Layout,
            Page::Tasks,
            Page::Theme,
        ],
    ),
    (
        "Build your own",
        &[
            Page::NumberBox,
            Page::DatePicker,
            Page::SearchBox,
            Page::Chips,
            Page::ProgressRing,
        ],
    ),
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Buttons => "Buttons",
            Self::Menus => "Menus and dialogs",
            Self::Flyouts => "Popups and flyouts",
            Self::Selection => "Selection",
            Self::Lists => "Lists",
            Self::Tables => "Tables and trees",
            Self::Values => "Values",
            Self::Text => "Text",
            Self::Status => "Status",
            Self::Images => "Images",
            Self::Drawing => "Drawing",
            Self::Layout => "Layout",
            Self::Tasks => "Tasks",
            Self::Theme => "Theme",
            Self::NumberBox => "Number box",
            Self::DatePicker => "Date picker",
            Self::SearchBox => "Search box",
            Self::Chips => "Chips",
            Self::ProgressRing => "Progress ring",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Buttons => "Buttons that run a command, and buttons with a menu of others.",
            Self::Menus => "Menus, popups, and dialogs are declared where they are used.",
            Self::Flyouts => {
                "Choose a format to close the flyout, or press Escape to leave it unchanged."
            }
            Self::Selection => "Controls that turn options on or choose among them.",
            Self::Lists => {
                "The list builds rows as they come into view. Select 5, then filter \
                to see the selection move with it. Double-click or press Enter to open a number."
            }
            Self::Tables => {
                "Select a column header to sort, or drag its divider to resize. \
                 Use the Left and Right arrow keys to collapse and expand folders."
            }
            Self::Values => "Controls that set or show a number.",
            Self::Text => "Text wraps, trims, and mixes styles and links.",
            Self::Status => "Messages about the state of the application.",
            Self::Images => "One image, fitted to its space in four ways.",
            Self::Drawing => "A chart drawn with lines and polygons that also takes input.",
            Self::Layout => {
                "Move the slider or resize the window to see how each layout uses the available width."
            }
            Self::Tasks => "Timers and background work deliver messages to a component.",
            Self::Theme => "A theme sets the colors and sizes of every control.",
            Self::NumberBox => {
                "A text field and two buttons that leave focus in it. The text is a draft until \
                 Enter, a step, or a change of focus commits it."
            }
            Self::DatePicker => {
                "A button and a popup holding a grid of days. The arrow keys, Page Up, and Page \
                 Down move through the days."
            }
            Self::SearchBox => {
                "A text field with an icon and a clear button over its ends. Ctrl+Z restores the \
                 text that was cleared."
            }
            Self::Chips => "Rounded toggles in a wrap panel: one Tab stop, with arrow keys.",
            Self::ProgressRing => "A drawing that repaints itself while it is shown.",
        }
    }
}

/// The gallery owns the state of every page, so a page keeps it while another is shown.
struct Gallery {
    page: Page,
    theme: Theme,
    dense: bool,
    buttons: Buttons,
    menus: Menus,
    flyouts: Flyouts,
    selection: Selection,
    lists: Lists,
    tables: Tables,
    values: Values,
    text: Text,
    status: Status,
    sunset: Sunset,
    chart: Chart,
    preview_width: f64,
    tasks: Tasks,
    quantity: NumberBox,
    weight: NumberBox,
    delivery: DatePicker,
    search: SearchBox,
    toppings: Vec<usize>,
    working: bool,
}

enum Message {
    Navigate(Page),
    Dense(bool),
    Appearance(Appearance),
    Buttons(ButtonsMessage),
    Menus(MenusMessage),
    Flyouts(FlyoutsMessage),
    Selection(SelectionMessage),
    Lists(ListsMessage),
    Tables(TablesMessage),
    Values(ValuesMessage),
    Text(TextMessage),
    Status(StatusMessage),
    Chart(ChartMessage),
    PreviewWidth(f64),
    Tasks(TasksMessage),
    Quantity(NumberBoxMessage),
    Weight(NumberBoxMessage),
    Delivery(DatePickerMessage),
    Search(SearchBoxMessage),
    Topping(usize),
    Working(bool),
}

impl Gallery {
    fn new() -> Self {
        let mut weight = NumberBox::new("Weight", 0.5, 0.0, 5.0);
        weight.small_change = 0.1;
        weight.large_change = 1.0;
        Self {
            page: Page::default(),
            theme: Theme::FLUENT,
            dense: false,
            buttons: Buttons::default(),
            menus: Menus::default(),
            flyouts: Flyouts::default(),
            selection: Selection::default(),
            lists: Lists::default(),
            tables: Tables::default(),
            values: Values::default(),
            text: Text::default(),
            status: Status::default(),
            sunset: Sunset::default(),
            chart: Chart::default(),
            preview_width: 640.0,
            tasks: Tasks::default(),
            quantity: NumberBox::new("Quantity", 1.0, 1.0, 99.0),
            weight,
            delivery: DatePicker::new("Delivery date"),
            search: SearchBox::new("Search toppings"),
            toppings: Vec::new(),
            working: true,
        }
    }

    /// Only the page shown is built, so a hidden chart or progress ring does not paint.
    fn content(&self, cx: &ViewContext<Self>) -> Element {
        match self.page {
            Page::Buttons => self
                .buttons
                .view(&mut cx.child(|g: &Self| &g.buttons, Message::Buttons)),
            Page::Menus => self
                .menus
                .view(&mut cx.child(|g: &Self| &g.menus, Message::Menus)),
            Page::Flyouts => self
                .flyouts
                .view(&mut cx.child(|g: &Self| &g.flyouts, Message::Flyouts)),
            Page::Selection => self
                .selection
                .view(&mut cx.child(|g: &Self| &g.selection, Message::Selection)),
            Page::Lists => self
                .lists
                .view(&mut cx.child(|g: &Self| &g.lists, Message::Lists)),
            Page::Tables => self
                .tables
                .view(&mut cx.child(|g: &Self| &g.tables, Message::Tables)),
            Page::Values => self
                .values
                .view(&mut cx.child(|g: &Self| &g.values, Message::Values)),
            Page::Text => self
                .text
                .view(&mut cx.child(|g: &Self| &g.text, Message::Text)),
            Page::Status => self
                .status
                .view(&mut cx.child(|g: &Self| &g.status, Message::Status)),
            Page::Drawing => self
                .chart
                .view(&mut cx.child(|g: &Self| &g.chart, Message::Chart)),
            Page::Layout => layout_page(self.preview_width, cx),
            Page::Tasks => self
                .tasks
                .view(&mut cx.child(|g: &Self| &g.tasks, Message::Tasks)),
            Page::Images => images(&self.sunset),
            Page::Theme => theme_page(self, cx),
            Page::NumberBox => number_box_page(self, cx),
            Page::DatePicker => date_picker_page(self, cx),
            Page::SearchBox => search_box_page(self, cx),
            Page::Chips => chips_page(self, cx),
            Page::ProgressRing => progress_ring_page(self, cx),
        }
    }
}

impl Component for Gallery {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Navigate(page) => self.page = page,
            Message::Dense(dense) => {
                self.dense = dense;
                self.theme = Theme {
                    appearance: self.theme.appearance,
                    ..if dense { dense_theme() } else { Theme::FLUENT }
                };
            }
            Message::Appearance(appearance) => self.theme.appearance = appearance,
            Message::Buttons(m) => self.buttons.update(m, &mut cx.child(Message::Buttons)),
            Message::Menus(m) => self.menus.update(m, &mut cx.child(Message::Menus)),
            Message::Flyouts(m) => self.flyouts.update(m, &mut cx.child(Message::Flyouts)),
            Message::Selection(m) => self.selection.update(m, &mut cx.child(Message::Selection)),
            Message::Lists(m) => self.lists.update(m, &mut cx.child(Message::Lists)),
            Message::Tables(m) => self.tables.update(m, &mut cx.child(Message::Tables)),
            Message::Values(m) => self.values.update(m, &mut cx.child(Message::Values)),
            Message::Text(m) => self.text.update(m, &mut cx.child(Message::Text)),
            Message::Status(m) => self.status.update(m, &mut cx.child(Message::Status)),
            Message::Chart(m) => self.chart.update(m, &mut cx.child(Message::Chart)),
            Message::PreviewWidth(width) => self.preview_width = width,
            Message::Tasks(m) => self.tasks.update(m, &mut cx.child(Message::Tasks)),
            Message::Quantity(m) => self.quantity.update(m, &mut cx.child(Message::Quantity)),
            Message::Weight(m) => self.weight.update(m, &mut cx.child(Message::Weight)),
            Message::Delivery(m) => self.delivery.update(m, &mut cx.child(Message::Delivery)),
            Message::Search(m) => self.search.update(m, &mut cx.child(Message::Search)),
            Message::Topping(topping) => {
                if let Some(index) = self.toppings.iter().position(|&t| t == topping) {
                    self.toppings.remove(index);
                } else {
                    self.toppings.push(topping);
                }
            }
            Message::Working(working) => self.working = working,
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let page = column()
            .padding(24.0)
            .spacing(16.0)
            .max_width(720.0)
            .child(label(self.page.title()).size(Metric::TitleFontSize))
            .child(label(self.page.about()).color(Color::TextSecondary).wrap())
            .child(self.content(cx));
        // Changing pages resets the scroll position instead of inheriting the last page's.
        let page = scroll_view(page)
            .key(self.page as usize)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0));
        let content = row()
            .height(Length::Fill(1.0))
            .child(nav_list(self.page, cx.callback(Message::Navigate)))
            .child(page);
        window(content).min_width(640.0).min_height(400.0).into()
    }
}

/// An example on a page: a heading over the controls it shows.
fn card(title: &str) -> Stack {
    column()
        .padding(16.0)
        .spacing(12.0)
        .align(Align::Start)
        .corner_radius(Metric::OverlayCornerRadius)
        .style(
            Style::new()
                .fill(Color::ControlFill)
                .stroke(Color::ControlStroke),
        )
        .child(label("").span(span(title).semibold()))
}

fn cards(cards: impl IntoIterator<Item = Stack>) -> Element {
    column().spacing(12.0).children(cards).into()
}

fn main() -> Result<()> {
    Application::new("Gallery")
        .size(900.0, 680.0)
        .run(Gallery::new())
}

#[cfg(test)]
mod tests;
