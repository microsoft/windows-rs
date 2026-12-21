use super::popup::open;
use super::*;

struct Themed {
    theme: Theme,
}

impl Component for Themed {
    type Message = Theme;

    fn update(&mut self, theme: Theme, _: &mut Context<Self>) {
        self.theme = theme;
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = TableColumns::new([table_column("Name", ColumnWidth::Fill(1.0))]);
        let row_columns = columns.clone();
        let list = cx.list(2, Metric::ControlHeight, move |_: &Self, index, _| {
            row_columns.row([label(format!("Row {index}"))]).into()
        });
        column()
            .align(Align::Start)
            .child(button("OK").id("button"))
            .child(label("Text").id("label"))
            .child(label("Title").size(Metric::TitleFontSize).id("title"))
            .child(
                table(&columns, list)
                    .id("table")
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(100.0)),
            )
            .into()
    }
}

fn themed(theme: Theme) -> Harness<Themed> {
    Harness::new(Themed { theme }).size(300.0, 300.0)
}

fn height(harness: &Harness<Themed>, id: &str) -> f32 {
    harness.find(Query::id(id)).bounds().height()
}

/// The heights of the table's header line, above its divider, and of its first row.
fn table_heights(harness: &Harness<Themed>) -> (f32, f32) {
    let table = Query::id("table");
    let header = harness.find(Query::role(Role::Header).inside(table.clone()));
    let rows = harness.find_all(
        &Query::matching("a table row", |found| {
            matches!(found.role(), Some(Role::TableRow))
        })
        .inside(table),
    );
    assert_eq!(rows[0].name(), "Row 0");
    (header.bounds().height(), rows[0].bounds().height())
}

#[test]
fn metric_roles_follow_the_theme_and_its_changes() {
    let mut harness = themed(Theme::FLUENT);
    assert_eq!(height(&harness, "button"), 32.0);
    let label = height(&harness, "label");

    harness.send(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    });
    assert_eq!(height(&harness, "button"), 24.0);
    assert_eq!(height(&harness, "label"), label);

    harness.send(Theme {
        metrics: Metrics {
            font_size: 28.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    });
    assert!(height(&harness, "label") > label * 1.5);
    assert!(height(&harness, "button") > 24.0);
}

#[test]
fn font_size_and_row_height_roles_follow_the_theme() {
    let mut harness = themed(Theme::FLUENT);
    let title = height(&harness, "title");
    assert!(title > height(&harness, "label") * 1.5);
    assert_eq!(table_heights(&harness), (32.0, 32.0));

    harness.send(Theme {
        metrics: Metrics {
            title_font_size: 14.0,
            caption_font_size: 30.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    });
    assert_eq!(height(&harness, "title"), height(&harness, "label"));
    let (header, row) = table_heights(&harness);
    // The header's caption text is taller than the compact control height it is at least.
    assert!(header > 30.0);
    assert_eq!(row, 24.0);

    harness.send(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    });
    assert_eq!(table_heights(&harness), (24.0, 24.0));
}

#[test]
fn an_invalid_body_font_size_is_the_standard_size() {
    let mut harness = themed(Theme::FLUENT);
    let label = height(&harness, "label");
    for font_size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        harness.send(Theme {
            metrics: Metrics {
                font_size,
                ..Metrics::STANDARD
            },
            ..Theme::FLUENT
        });
        assert_eq!(height(&harness, "label"), label, "{font_size}");
    }
}

#[derive(Clone)]
enum MenuMessage {
    Theme(Box<Theme>),
    Click(u32),
}

struct Menu {
    theme: Theme,
    clicks: Vec<u32>,
}

impl Component for Menu {
    type Message = MenuMessage;

    fn update(&mut self, message: MenuMessage, _: &mut Context<Self>) {
        match message {
            MenuMessage::Theme(theme) => self.theme = *theme,
            MenuMessage::Click(click) => self.clicks.push(click),
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let item = |text: &'static str, click, cx: &mut ViewContext<Self>| {
            button(text)
                .id(text)
                .on_click(cx.message(MenuMessage::Click(click)))
        };
        column()
            .align(Align::Start)
            .child(button("Before").id("before"))
            .child(popup(
                button("Open").id("open"),
                column().child(item("a", 1, cx)).child(item("b", 2, cx)),
            ))
            .into()
    }
}

#[test]
fn an_open_popup_follows_a_theme_switch() {
    let mut harness = Harness::new(Menu {
        theme: Theme::FLUENT,
        clicks: Vec::new(),
    })
    .size(300.0, 300.0);
    harness.click(Query::id("open"));
    assert_eq!(open(&harness), ["Open"]);
    let focused = harness.focused().unwrap();
    let bounds = |harness: &Harness<Menu>, id| harness.find(Query::id(id)).bounds();
    let (anchor, a) = (bounds(&harness, "open"), bounds(&harness, "a"));
    let gap = a.top - anchor.bottom;

    harness.send(MenuMessage::Theme(Box::new(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    })));

    // The popup stays open with focus where it was, below its smaller anchor.
    assert_eq!(open(&harness), ["Open"]);
    assert!(harness.find(&focused).is_focused());
    let (anchor, b) = (bounds(&harness, "open"), bounds(&harness, "b"));
    assert!(anchor.height() < 32.0, "{anchor:?}");
    assert_eq!(b.height(), anchor.height());
    assert_eq!(bounds(&harness, "a").top - anchor.bottom, gap);

    // The pointer sees the geometry UIA reports.
    harness.click(Query::id("b"));
    assert_eq!(harness.component().clicks, [2]);
}

/// A list whose row chrome is declared, with its first row selected.
struct Rows {
    indicator: Option<Color>,
}

impl Component for Rows {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = cx
            .list(2, 30.0, |_: &Self, _, _| {
                row().padding_xy(12.0, 0.0).child(label("WWWW")).into()
            })
            .selected(Some(0))
            .row_hover(Style::new().fill(Color::CriticalBackground))
            .selected_row(
                Style::new()
                    .fill(Color::CautionBackground)
                    .foreground(Color::Critical),
            )
            .selection_indicator(self.indicator)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0));
        column().align(Align::Start).child(list).into()
    }
}

fn rows(indicator: Option<Color>) -> Harness<Rows> {
    Harness::new(Rows { indicator }).size(300.0, 300.0)
}

fn rgb(color: Rgba) -> [u8; 3] {
    let channel = |value: f32| (value * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

#[test]
fn only_the_selected_row_shows_the_indicator() {
    let harness = rows(Some(Color::Critical));
    let critical = rgb(Palette::LIGHT.critical);
    let screenshot = harness.screenshot();
    let (selected, other) = (screenshot.pixel(3, 15), screenshot.pixel(3, 45));
    assert_eq!(selected, critical);
    assert_ne!(other, critical);
}

#[test]
fn a_list_declares_its_row_chrome() {
    let mut harness = rows(None);
    let light = Palette::LIGHT;
    harness.pointer(Pointer::Move(Vector2::new(150.0, 45.0)));
    // The selected row's fill, where the indicator would be, and the hovered row's fill.
    let screenshot = harness.screenshot();
    let [selected, indicator, hovered] =
        [(150, 15), (3, 15), (150, 45)].map(|(x, y)| screenshot.pixel(x, y));
    assert_eq!(selected, rgb(light.caution_background));
    assert_eq!(indicator, rgb(light.caution_background));
    assert_eq!(hovered, rgb(light.critical_background));
    // The selected row's text takes its foreground.
    let critical = rgb(light.critical);
    let top = (0..30).flat_map(|y| (0..screenshot.width()).map(move |x| (x, y)));
    assert!(top.map(|(x, y)| screenshot.pixel(x, y)).any(|pixel| {
        pixel
            .iter()
            .zip(critical)
            .all(|(&pixel, critical)| pixel.abs_diff(critical) <= 16)
    }));
}
