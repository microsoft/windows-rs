#![windows_subsystem = "windows"]

//! The controls windows-ui provides, and others an application can build from the same parts.
//! The `custom` module shows how to build controls outside the library.

mod buttons;
mod custom;
mod drawing;
mod flyouts;
mod images;
mod inbox;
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
use inbox::*;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Buttons,
    Menus,
    Dialogs,
    Popups,
    Flyouts,
    ContextMenus,
    Checks,
    Radios,
    Switch,
    Combo,
    Tabs,
    Expander,
    Lists,
    Inbox,
    Tables,
    Trees,
    Slider,
    Progress,
    Labels,
    Links,
    Fields,
    Areas,
    Status,
    Images,
    Drawing,
    Grid,
    Panes,
    Wrap,
    Timers,
    Background,
    Theme,
    NumberBox,
    DatePicker,
    SearchBox,
    Chips,
    ProgressRing,
}

/// The pages under each heading of the navigation list.
const SECTIONS: &[(&str, &[Page])] = &[
    (
        "Basic input",
        &[
            Page::Buttons,
            Page::Checks,
            Page::Radios,
            Page::Switch,
            Page::Combo,
            Page::Slider,
        ],
    ),
    (
        "Collections",
        &[Page::Lists, Page::Inbox, Page::Tables, Page::Trees],
    ),
    ("Navigation", &[Page::Tabs, Page::Expander]),
    (
        "Menus and overlays",
        &[
            Page::Menus,
            Page::ContextMenus,
            Page::Dialogs,
            Page::Popups,
            Page::Flyouts,
        ],
    ),
    (
        "Text",
        &[Page::Labels, Page::Links, Page::Fields, Page::Areas],
    ),
    ("Layout", &[Page::Grid, Page::Panes, Page::Wrap]),
    ("Media", &[Page::Images, Page::Drawing]),
    ("Status and feedback", &[Page::Status, Page::Progress]),
    (
        "Application",
        &[Page::Theme, Page::Timers, Page::Background],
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
            Self::Home => "Home",
            Self::Buttons => "Buttons",
            Self::Menus => "Menus",
            Self::ContextMenus => "Context menus",
            Self::Dialogs => "Dialogs",
            Self::Popups => "Popups",
            Self::Flyouts => "Flyouts",
            Self::Checks => "Check boxes",
            Self::Radios => "Radio buttons",
            Self::Switch => "Toggle switch",
            Self::Combo => "Combo box",
            Self::Tabs => "Tabs",
            Self::Expander => "Expander",
            Self::Lists => "Lists",
            Self::Inbox => "Inbox",
            Self::Tables => "Tables",
            Self::Trees => "Trees",
            Self::Slider => "Slider",
            Self::Progress => "Progress bars",
            Self::Labels => "Labels",
            Self::Links => "Spans and links",
            Self::Fields => "Text fields",
            Self::Areas => "Text areas",
            Self::Status => "Info bars",
            Self::Images => "Images",
            Self::Drawing => "Drawing",
            Self::Grid => "Grid",
            Self::Panes => "Responsive panes",
            Self::Wrap => "Wrap panel",
            Self::Timers => "Timers",
            Self::Background => "Background work",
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
            Self::Home => {
                "Explore the controls and layouts in windows-ui. Pick an example below or search by name."
            }
            Self::Buttons => "Buttons that run a command, and buttons with a menu of others.",
            Self::Menus => "Share commands between a menu button, a menu bar and a context menu.",
            Self::ContextMenus => "Act on the row under the pointer or the keyboard selection.",
            Self::Dialogs => "Ask for confirmation before resetting a counter.",
            Self::Popups => "Anchor interactive content to a button. Press Escape to dismiss it.",
            Self::Flyouts => {
                "Choose a format to close the flyout, or press Escape to leave it unchanged."
            }
            Self::Checks => "Change several options together or select them individually.",
            Self::Radios => "Enable the group, then use the arrow keys to choose one size.",
            Self::Switch => "Turn notifications on or off with a click or the Space key.",
            Self::Combo => "Choose an item from a drop-down list.",
            Self::Tabs => {
                "Shorten both labels and reverse the order. The selected log stays the same."
            }
            Self::Expander => "Show additional content without leaving the page.",
            Self::Lists => "Browse 100,000 numbers. Only the visible rows are built.",
            Self::Inbox => {
                "Double-click a message or press Enter to read it. Escape returns to the selected row."
            }
            Self::Tables => "Sort files by name or size and drag a column divider to resize it.",
            Self::Trees => {
                "Select a column header to sort, or drag its divider to resize. \
                 Use the Left and Right arrow keys to collapse and expand folders."
            }
            Self::Slider => "Adjust the volume in steps of five.",
            Self::Progress => "Compare a known fraction with an operation of unknown duration.",
            Self::Labels => "Resize the window to compare wrapping and trimming.",
            Self::Links => "Mix text styles and keyboard-accessible links in a paragraph.",
            Self::Fields => "Enter a single line of text.",
            Self::Areas => "Edit multiple lines and scroll through longer notes.",
            Self::Status => "Messages about the state of the application.",
            Self::Images => "One image, fitted to its space in four ways.",
            Self::Drawing => "A chart drawn with lines and polygons that also takes input.",
            Self::Grid => "Compare fixed, automatic and proportional columns with spanning cells.",
            Self::Panes => "Narrow the preview to stack the reading pane below the inbox.",
            Self::Wrap => "Change the available width to move whole items onto the next line.",
            Self::Timers => "Run a stopwatch and record laps as a timer updates the display.",
            Self::Background => "Start or cancel a calculation without blocking the window.",
            Self::Theme => {
                "Change colors and spacing across the gallery without resetting the controls."
            }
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
    section: Option<usize>,
    filter: SearchBox,
    theme: ThemePage,
    buttons: Buttons,
    menus: Menus,
    flyouts: Flyouts,
    selection: Selection,
    lists: Lists,
    inbox: Inbox,
    tables: Tables,
    trees: Tables,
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
    ToggleSection(usize),
    Filter(SearchBoxMessage),
    Theme(ThemeMessage),
    Buttons(ButtonsMessage),
    Menus(MenusMessage),
    Flyouts(FlyoutsMessage),
    Selection(SelectionMessage),
    Lists(ListsMessage),
    Inbox(InboxMessage),
    Tables(TablesMessage),
    Trees(TablesMessage),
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
            section: None,
            filter: SearchBox::new("Find an example"),
            theme: ThemePage::default(),
            buttons: Buttons::default(),
            menus: Menus::default(),
            flyouts: Flyouts::default(),
            selection: Selection::default(),
            lists: Lists::default(),
            inbox: Inbox::default(),
            tables: Tables::default(),
            trees: Tables::tree(),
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
        let selection = || cx.child(|g: &Self| &g.selection, Message::Selection);
        let menus = || cx.child(|g: &Self| &g.menus, Message::Menus);
        let text = || cx.child(|g: &Self| &g.text, Message::Text);
        let layout = |example| layout_page(self.preview_width, cx, example);
        let width = self.preview_width as f32;
        match self.page {
            Page::Home => home(cx),
            Page::Buttons => self
                .buttons
                .view(&mut cx.child(|g: &Self| &g.buttons, Message::Buttons)),
            Page::Menus => self.menus.view(&mut menus()),
            Page::Dialogs => self.menus.dialog(&menus()),
            Page::Popups => self.menus.popup(&menus()),
            Page::ContextMenus => self
                .flyouts
                .context_menu(&cx.child(|g: &Self| &g.flyouts, Message::Flyouts)),
            Page::Flyouts => self
                .flyouts
                .view(&mut cx.child(|g: &Self| &g.flyouts, Message::Flyouts)),
            Page::Checks => self.selection.view(&mut selection()),
            Page::Radios => self.selection.radios(&selection()),
            Page::Switch => self.selection.switch(&selection()),
            Page::Combo => self.selection.combo(&selection()),
            Page::Tabs => self.selection.tabs(&selection()),
            Page::Expander => self.selection.expander(&selection()),
            Page::Lists => self
                .lists
                .view(&mut cx.child(|g: &Self| &g.lists, Message::Lists)),
            Page::Inbox => self
                .inbox
                .view(&mut cx.child(|g: &Self| &g.inbox, Message::Inbox)),
            Page::Tables => self
                .tables
                .view(&mut cx.child(|g: &Self| &g.tables, Message::Tables)),
            Page::Trees => self
                .trees
                .view(&mut cx.child(|g: &Self| &g.trees, Message::Trees)),
            Page::Slider => self
                .values
                .view(&mut cx.child(|g: &Self| &g.values, Message::Values)),
            Page::Progress => self
                .values
                .progress(&cx.child(|g: &Self| &g.values, Message::Values)),
            Page::Labels => self.text.view(&mut text()),
            Page::Links => self.text.links(&text()),
            Page::Fields => self.text.fields(&text()),
            Page::Areas => self.text.areas(&text()),
            Page::Status => self
                .status
                .view(&mut cx.child(|g: &Self| &g.status, Message::Status)),
            Page::Drawing => self
                .chart
                .view(&mut cx.child(|g: &Self| &g.chart, Message::Chart)),
            Page::Grid => layout(grid_example(width)),
            Page::Panes => layout(panes_example(width, cx)),
            Page::Wrap => layout(wrap_example(width)),
            Page::Timers => self
                .tasks
                .view(&mut cx.child(|g: &Self| &g.tasks, Message::Tasks)),
            Page::Background => self
                .tasks
                .background_work(&cx.child(|g: &Self| &g.tasks, Message::Tasks)),
            Page::Images => images(&self.sunset),
            Page::Theme => self
                .theme
                .view(&mut cx.child(|g: &Self| &g.theme, Message::Theme)),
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
            Message::Navigate(page) => {
                self.page = page;
                self.section = SECTIONS.iter().position(|(_, pages)| pages.contains(&page));
            }
            Message::ToggleSection(index) => {
                self.section = (self.section != Some(index)).then_some(index);
            }
            Message::Filter(m) => self.filter.update(m, &mut cx.child(Message::Filter)),
            Message::Theme(m) => self.theme.update(m, &mut cx.child(Message::Theme)),
            Message::Buttons(m) => self.buttons.update(m, &mut cx.child(Message::Buttons)),
            Message::Menus(m) => self.menus.update(m, &mut cx.child(Message::Menus)),
            Message::Flyouts(m) => self.flyouts.update(m, &mut cx.child(Message::Flyouts)),
            Message::Selection(m) => self.selection.update(m, &mut cx.child(Message::Selection)),
            Message::Lists(m) => self.lists.update(m, &mut cx.child(Message::Lists)),
            Message::Inbox(m) => self.inbox.update(m, &mut cx.child(Message::Inbox)),
            Message::Tables(m) => self.tables.update(m, &mut cx.child(Message::Tables)),
            Message::Trees(m) => self.trees.update(m, &mut cx.child(Message::Trees)),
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
        &self.theme.current
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let page = column()
            .padding(24.0)
            .spacing(16.0)
            .child(
                label(if self.page == Page::Home {
                    "Windows UI Gallery"
                } else {
                    self.page.title()
                })
                .size(Metric::TitleFontSize)
                .wrap(),
            )
            .child(label(self.page.about()).color(Color::TextSecondary).wrap())
            .child(self.content(cx));
        // Changing pages resets the scroll position instead of inheriting the last page's.
        let page = scroll_view(page)
            .key(self.page as usize)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0));
        let content = row()
            .height(Length::Fill(1.0))
            .child(navigation(self, cx))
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

fn fill_card(title: &str) -> Stack {
    card(title).height(Length::Fill(1.0)).align(Align::Stretch)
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
