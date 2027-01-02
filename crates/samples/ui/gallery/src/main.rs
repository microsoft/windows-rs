#![windows_subsystem = "windows"]

//! The controls windows-ui provides, and others an application can build from the same parts.
//! The `custom` module shows how to build controls outside the library.

mod buttons;
mod custom;
mod design;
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
    Tooltips,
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
    Stacks,
    ScrollViews,
    Borders,
    Grid,
    Panes,
    Wrap,
    Timers,
    Background,
    Theme,
    Typography,
    Colors,
    Spacing,
    Icons,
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
            Page::Tooltips,
        ],
    ),
    (
        "Text",
        &[Page::Labels, Page::Links, Page::Fields, Page::Areas],
    ),
    (
        "Layout",
        &[
            Page::Stacks,
            Page::Grid,
            Page::Panes,
            Page::Wrap,
            Page::ScrollViews,
            Page::Borders,
        ],
    ),
    ("Media", &[Page::Images, Page::Drawing]),
    ("Status and feedback", &[Page::Status, Page::Progress]),
    (
        "Design",
        &[
            Page::Typography,
            Page::Colors,
            Page::Spacing,
            Page::Icons,
            Page::Theme,
        ],
    ),
    ("Application", &[Page::Timers, Page::Background]),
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
    fn section(self) -> Option<usize> {
        SECTIONS.iter().position(|(_, pages)| pages.contains(&self))
    }

    fn title(self) -> &'static str {
        self.entry().0
    }

    /// The navigation title and other terms a reader might search for.
    fn entry(self) -> (&'static str, &'static str) {
        match self {
            Self::Home => ("Home", ""),
            Self::Buttons => ("Buttons", "favorite icon button split button toggle send"),
            Self::Menus => ("Menus", "menu bar commands"),
            Self::ContextMenus => ("Context menus", "right-click pin report"),
            Self::Dialogs => ("Dialogs", "confirmation reset"),
            Self::Popups => ("Popups", "anchor dismiss"),
            Self::Flyouts => ("Flyouts", "export format"),
            Self::Tooltips => ("Tooltips", "access keys hints send draft"),
            Self::Checks => ("Check boxes", "select all indeterminate"),
            Self::Radios => ("Radio buttons", "size choice"),
            Self::Switch => ("Toggle switch", "notifications"),
            Self::Combo => ("Combo box", "drop-down list pizza crust"),
            Self::Tabs => ("Tabs", "logs reorder selection"),
            Self::Expander => ("Expander", "collapse options"),
            Self::Lists => ("Lists", "virtualized list filter selection"),
            Self::Inbox => ("Inbox", "mail messages unread"),
            Self::Tables => ("Tables", "files sort columns resize"),
            Self::Trees => ("Trees", "tree table folders expand collapse"),
            Self::Slider => ("Slider", "volume"),
            Self::Progress => ("Progress bars", "determinate indeterminate"),
            Self::Labels => ("Labels", "wrap trimming ellipsis"),
            Self::Links => ("Spans and links", "formatted text hyperlink bold italic"),
            Self::Fields => ("Text fields", "password validation pickup code disabled"),
            Self::Areas => ("Text areas", "multiline notes editor"),
            Self::Status => ("Info bars", "status warning error success"),
            Self::Images => ("Images", "stretch pixels"),
            Self::Drawing => ("Drawing", "chart load history"),
            Self::Stacks => ("Stacks", "row column alignment"),
            Self::ScrollViews => ("Scroll views", "conference schedule"),
            Self::Borders => ("Borders", "stroke fill corners"),
            Self::Grid => ("Grid", "columns span cells"),
            Self::Panes => ("Responsive panes", "responsive layout"),
            Self::Wrap => ("Wrap panel", "flow layout"),
            Self::Timers => ("Timers", "stopwatch laps"),
            Self::Background => ("Background work", "async tasks cancel primes"),
            Self::Theme => ("Theme", "appearance palette light dark compact density"),
            Self::Typography => ("Typography", "font size caption title"),
            Self::Colors => ("Colors", "palette accent light dark"),
            Self::Spacing => ("Spacing", "padding gaps compact"),
            Self::Icons => ("Icons", "segoe fluent glyphs unicode"),
            Self::NumberBox => ("Number box", "numeric spinner step"),
            Self::DatePicker => ("Date picker", "calendar delivery"),
            Self::SearchBox => ("Search box", "filter toppings clear undo"),
            Self::Chips => ("Chips", "toppings toggle"),
            Self::ProgressRing => ("Progress ring", "animation working"),
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Home => {
                "Pick an example below or search by control or topic, such as password or calendar."
            }
            Self::Buttons => "Toggle a favorite or open a split button's menu.",
            Self::Menus => {
                "Try the same commands from the menu button, menu bar or by right-clicking Add one."
            }
            Self::ContextMenus => "Act on the row under the pointer or the keyboard selection.",
            Self::Dialogs => "Ask for confirmation before resetting a counter.",
            Self::Popups => "Anchor interactive content to a button. Press Escape to dismiss it.",
            Self::Tooltips => "Hover over a button for a hint, or tap Alt to see its access key.",
            Self::Flyouts => {
                "Choose a format to close the flyout, or press Escape to leave it unchanged."
            }
            Self::Checks => "Change several options together or select them individually.",
            Self::Radios => "Enable the group, then use the arrow keys to choose one size.",
            Self::Switch => "Turn notifications on or off with a click or the Space key.",
            Self::Combo => "Pick a crust to see its description, then clear the choice.",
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
            Self::Progress => "Move the slider to compare determinate and indeterminate progress.",
            Self::Labels => "Resize the window to compare wrapping and trimming.",
            Self::Links => "Mix text styles and keyboard-accessible links in a paragraph.",
            Self::Fields => "Press Enter to check the code. Tab skips the disabled field.",
            Self::Areas => "Edit multiple lines and scroll through longer notes.",
            Self::Status => {
                "Dismiss a warning or error, then select Show all to restore the messages."
            }
            Self::Images => "Compare four ways to stretch an image to fit its frame.",
            Self::Drawing => {
                "Select Record, then drag across the chart or use the arrow keys to inspect a sample."
            }
            Self::Stacks => {
                "Change the width to see how a row aligns its children or shares the space between them."
            }
            Self::ScrollViews => {
                "Scroll or use Up and Down to browse sessions without moving the schedule heading."
            }
            Self::Borders => "Compare a stroke, a fill and rounded corners on the same stack.",
            Self::Grid => "Compare fixed, automatic and proportional columns with spanning cells.",
            Self::Panes => "Narrow the preview to stack the reading pane below the inbox.",
            Self::Wrap => "Change the available width to move whole items onto the next line.",
            Self::Timers => "Run a stopwatch and record laps as a timer updates the display.",
            Self::Background => {
                "Count primes on a background thread. Stop waiting discards the result without stopping the calculation."
            }
            Self::Theme => {
                "Change colors and spacing across the gallery without resetting the controls."
            }
            Self::Typography => "Switch to Compact to compare font sizes across the gallery.",
            Self::Colors => "Switch appearance and palette to see how the same color roles adapt.",
            Self::Spacing => {
                "Compare padding inside a control with the gap between controls. Try Compact."
            }
            Self::Icons => {
                "Use Left and Right to browse the glyphs. Pass a Unicode character to icon() to draw it."
            }
            Self::NumberBox => {
                "Type a number, then press Enter, use a spin button or leave the field to commit it."
            }
            Self::DatePicker => {
                "Open the calendar and use the arrow keys, Page Up or Page Down to move between dates."
            }
            Self::SearchBox => {
                "Filter the toppings, then clear the search. Press Ctrl+Z to restore the text."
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
    first_result: FocusHandle,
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
            first_result: FocusHandle::new(),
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
        let theme = || cx.child(|g: &Self| &g.theme, Message::Theme);
        let buttons = || cx.child(|g: &Self| &g.buttons, Message::Buttons);
        let layout = |example| layout_page(self.preview_width, cx, example);
        let width = self.preview_width as f32;
        match self.page {
            Page::Home => home(cx),
            Page::Buttons => self.buttons.view(&buttons()),
            Page::Menus => self.menus.view(&menus()),
            Page::Dialogs => self.menus.dialog(&menus()),
            Page::Popups => self.menus.popup(&menus()),
            Page::ContextMenus => self
                .flyouts
                .context_menu(&cx.child(|g: &Self| &g.flyouts, Message::Flyouts)),
            Page::Flyouts => cx.view(self, |g| &g.flyouts, Message::Flyouts),
            Page::Checks => self.selection.view(&selection()),
            Page::Radios => self.selection.radios(&selection()),
            Page::Switch => self.selection.switch(&selection()),
            Page::Combo => self.selection.combo(&selection()),
            Page::Tabs => self.selection.tabs(&selection()),
            Page::Expander => self.selection.expander(&selection()),
            Page::Lists => cx.view(self, |g| &g.lists, Message::Lists),
            Page::Inbox => cx.view(self, |g| &g.inbox, Message::Inbox),
            Page::Tables => cx.view(self, |g| &g.tables, Message::Tables),
            Page::Trees => cx.view(self, |g| &g.trees, Message::Trees),
            Page::Slider => cx.view(self, |g| &g.values, Message::Values),
            Page::Progress => self
                .values
                .progress(&cx.child(|g: &Self| &g.values, Message::Values)),
            Page::Tooltips => self.buttons.tooltips(&buttons()),
            Page::Labels => self.text.view(&text()),
            Page::Links => self.text.links(&text()),
            Page::Fields => self.text.fields(&text()),
            Page::Areas => self.text.areas(&text()),
            Page::Status => cx.view(self, |g| &g.status, Message::Status),
            Page::Drawing => cx.view(self, |g| &g.chart, Message::Chart),
            Page::Stacks => layout(stacks_example(width)),
            Page::ScrollViews => scroll_example().into(),
            Page::Borders => borders_example().into(),
            Page::Grid => layout(grid_example(width)),
            Page::Panes => layout(panes_example(width, cx)),
            Page::Wrap => layout(wrap_example(width)),
            Page::Timers => cx.view(self, |g| &g.tasks, Message::Tasks),
            Page::Background => self
                .tasks
                .background_work(&cx.child(|g: &Self| &g.tasks, Message::Tasks)),
            Page::Images => images(&self.sunset),
            Page::Theme => self.theme.view(&theme()),
            Page::Typography => self.theme.typography(&theme()),
            Page::Colors => self.theme.colors(&theme()),
            Page::Spacing => self.theme.spacing(&theme()),
            Page::Icons => design::icons(),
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

    fn update(&mut self, message: Message, cx: &Context<Self>) {
        match message {
            Message::Navigate(page) => {
                self.page = page;
                self.section = page.section();
                cx.reveal(page.title());
            }
            Message::ToggleSection(index) => {
                self.section = (self.section != Some(index)).then_some(index);
            }
            Message::Filter(m) => {
                self.filter.update(m, &cx.child(Message::Filter));
                if self.filter.text.trim().is_empty() {
                    self.section = self.page.section();
                    cx.reveal(self.page.title());
                } else {
                    cx.reveal(&self.first_result);
                }
            }
            Message::Theme(m) => self.theme.update(m, &cx.child(Message::Theme)),
            Message::Buttons(m) => self.buttons.update(m, &cx.child(Message::Buttons)),
            Message::Menus(m) => self.menus.update(m, &cx.child(Message::Menus)),
            Message::Flyouts(m) => self.flyouts.update(m, &cx.child(Message::Flyouts)),
            Message::Selection(m) => self.selection.update(m, &cx.child(Message::Selection)),
            Message::Lists(m) => self.lists.update(m, &cx.child(Message::Lists)),
            Message::Inbox(m) => self.inbox.update(m, &cx.child(Message::Inbox)),
            Message::Tables(m) => self.tables.update(m, &cx.child(Message::Tables)),
            Message::Trees(m) => self.trees.update(m, &cx.child(Message::Trees)),
            Message::Values(m) => self.values.update(m, &cx.child(Message::Values)),
            Message::Text(m) => self.text.update(m, &cx.child(Message::Text)),
            Message::Status(m) => self.status.update(m, &cx.child(Message::Status)),
            Message::Chart(m) => self.chart.update(m, &cx.child(Message::Chart)),
            Message::PreviewWidth(width) => self.preview_width = width,
            Message::Tasks(m) => self.tasks.update(m, &cx.child(Message::Tasks)),
            Message::Quantity(m) => self.quantity.update(m, &cx.child(Message::Quantity)),
            Message::Weight(m) => self.weight.update(m, &cx.child(Message::Weight)),
            Message::Delivery(m) => self.delivery.update(m, &cx.child(Message::Delivery)),
            Message::Search(m) => self.search.update(m, &cx.child(Message::Search)),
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

    fn view(&self, cx: &ViewContext<Self>) -> Element {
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

fn preview(title: &str) -> Stack {
    card(title).focusable(true).role(Role::Group).name(title)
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
