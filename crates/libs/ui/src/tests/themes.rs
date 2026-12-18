use super::*;
use theme::SystemColors;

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
            .child(
                button("OK")
                    .accent()
                    .id("accent")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                row()
                    .style(Style::new().fill(Color::Accent))
                    .id("reference")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .into()
    }
}

fn themed(theme: Theme) -> Ui<Themed> {
    let mut ui = new_ui(Themed { theme });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn bounds(ui: &Ui<Themed>, tag: &str) -> Rect {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(tag) {
            found = Some(node.bounds);
        }
    });
    found.unwrap()
}

fn height(ui: &Ui<Themed>, tag: &str) -> f32 {
    bounds(ui, tag).height()
}

/// The heights of the table's header line, above its divider, and of its first row.
fn table_heights(ui: &Ui<Themed>) -> (f32, f32) {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some("table") {
            found = Some((
                node.children[0].children[0].bounds.height(),
                node.children[1].bounds.height(),
            ));
        }
    });
    found.unwrap()
}

/// Presents a frame and returns the color at the center of the tagged node, left of any text.
fn color(ui: &mut Ui<Themed>, tag: &str) -> [u8; 3] {
    let bounds = bounds(ui, tag);
    let point = (
        bounds.left as u32 + 8,
        ((bounds.top + bounds.bottom) / 2.0) as u32,
    );
    colors(ui, [point])[0]
}

const RED: Rgba = Rgba::from_rgb8(200, 0, 0);

fn branded() -> Theme {
    let palette = Palette {
        accent: RED,
        ..Palette::LIGHT
    };
    Theme {
        light: palette.clone(),
        dark: palette,
        metrics: Metrics::COMPACT,
        appearance: Appearance::System,
    }
}

#[test]
fn metric_roles_follow_the_theme_and_its_changes() {
    let mut ui = themed(Theme::FLUENT);
    assert_eq!(height(&ui, "button"), 32.0);
    let label = height(&ui, "label");

    ui.queue(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert_eq!(height(&ui, "button"), 24.0);
    assert_eq!(height(&ui, "label"), label);

    ui.queue(Theme {
        metrics: Metrics {
            font_size: 28.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert!(height(&ui, "label") > label * 1.5);
    assert!(height(&ui, "button") > 24.0);
}

#[test]
fn the_theme_palette_follows_the_system_mode_until_high_contrast() {
    let mut ui = themed(branded());
    assert_eq!(color(&mut ui, "accent"), [200, 0, 0]);
    assert_eq!(color(&mut ui, "reference"), [200, 0, 0]);

    ui.set_appearance(true, None);
    assert_eq!(color(&mut ui, "reference"), [200, 0, 0]);

    let colors_hc = SystemColors {
        window: Rgba::from_rgb8(0, 0, 0),
        window_text: Rgba::from_rgb8(255, 255, 255),
        highlight: Rgba::from_rgb8(0, 255, 255),
        highlight_text: Rgba::from_rgb8(0, 0, 0),
        hotlight: Rgba::from_rgb8(255, 255, 0),
        gray_text: Rgba::from_rgb8(0, 255, 0),
    };
    ui.set_appearance(false, Some(colors_hc));
    assert_eq!(color(&mut ui, "reference"), [0, 255, 255]);
    // The metrics still apply.
    assert_eq!(height(&ui, "button"), 24.0);
}

#[test]
fn a_fixed_appearance_ignores_the_system_mode_until_high_contrast() {
    let mut ui = themed(Theme::FLUENT);
    let light = color(&mut ui, "reference");
    assert!(!ui.dark());
    ui.set_appearance(true, None);
    let dark = color(&mut ui, "reference");
    assert_ne!(dark, light);
    assert!(ui.dark());

    ui.queue(Theme {
        appearance: Appearance::Light,
        ..Theme::FLUENT
    });
    ui.update();
    assert_eq!(color(&mut ui, "reference"), light);
    assert!(!ui.dark());

    ui.queue(Theme {
        appearance: Appearance::Dark,
        ..Theme::FLUENT
    });
    ui.update();
    ui.set_appearance(false, None);
    assert_eq!(color(&mut ui, "reference"), dark);
    assert!(ui.dark());

    let colors_hc = SystemColors {
        window: Rgba::from_rgb8(0, 0, 0),
        window_text: Rgba::from_rgb8(255, 255, 255),
        highlight: Rgba::from_rgb8(0, 255, 255),
        highlight_text: Rgba::from_rgb8(0, 0, 0),
        hotlight: Rgba::from_rgb8(255, 255, 0),
        gray_text: Rgba::from_rgb8(0, 255, 0),
    };
    ui.set_appearance(false, Some(colors_hc));
    assert_eq!(color(&mut ui, "reference"), [0, 255, 255]);
}

struct Fields {
    theme: Theme,
    value: Rope,
    session: TextSession,
    /// Whether the area holding the session is declared.
    area: bool,
}

#[derive(Clone)]
enum FieldsMessage {
    Theme(Box<Theme>),
    Changed(Rope),
    Area(bool),
}

impl Component for Fields {
    type Message = FieldsMessage;

    fn update(&mut self, message: FieldsMessage, _: &mut Context<Self>) {
        match message {
            FieldsMessage::Theme(theme) => self.theme = *theme,
            FieldsMessage::Changed(value) => self.value = value,
            FieldsMessage::Area(area) => self.area = area,
        }
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(
                text_field(self.value.clone())
                    .on_change(cx.callback(FieldsMessage::Changed))
                    .id("field"),
            )
            .children(self.area.then(|| {
                text_area(self.value.clone())
                    .session(&self.session)
                    .id("area")
            }))
            .into()
    }
}

fn field_of<'a>(ui: &'a Ui<Fields>, tag: &str) -> (&'a Node, &'a FieldState) {
    let mut found = None;
    fn find<'a>(node: &'a Node, tag: &str, found: &mut Option<&'a Node>) {
        if node.tag == Some(tag) {
            *found = Some(node);
        }
        for child in &node.children {
            find(child, tag, found);
        }
    }
    find(ui.root(MAIN), tag, &mut found);
    let node = found.unwrap();
    match &node.kind {
        NodeKind::TextField(field) => (node, field),
        _ => panic!(),
    }
}

fn fields() -> Ui<Fields> {
    new_ui(Fields {
        theme: Theme::FLUENT,
        value: Rope::new(),
        session: TextSession::new(),
        area: true,
    })
}

fn set_theme(ui: &mut Ui<Fields>, theme: Theme) {
    ui.queue(FieldsMessage::Theme(Box::new(theme)));
    ui.update();
}

fn large() -> Theme {
    Theme {
        metrics: Metrics {
            font_size: 28.0,
            ..Metrics::STANDARD
        },
        ..Theme::FLUENT
    }
}

/// The height of the field's node and of the first line it painted.
fn field_metrics(ui: &mut Ui<Fields>, tag: &str) -> (f32, f32) {
    present(ui);
    let (node, field) = field_of(ui, tag);
    let line = field.painted.as_ref().unwrap().lines()[0].height;
    (node.bounds.height(), line)
}

#[test]
fn fields_follow_the_theme_and_keep_their_editing_state() {
    let mut ui = fields();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let bounds = field_of(&ui, "field").0.bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
    for ch in "hello world".chars() {
        send(&mut ui, Event::Char(ch));
    }
    for _ in 0..5 {
        key(&mut ui, VirtualKey::Left, true);
    }
    let focused = ui.window(MAIN).input.focused();
    let (field, line) = field_metrics(&mut ui, "field");
    let (area, area_line) = field_metrics(&mut ui, "area");
    assert_eq!(field, 32.0);
    assert_eq!(line, area_line);

    ui.queue(FieldsMessage::Theme(Box::new(Theme {
        metrics: Metrics {
            font_size: 28.0,
            ..Metrics::STANDARD
        },
        ..Theme::FLUENT
    })));
    ui.update();
    let (large, large_line) = field_metrics(&mut ui, "field");
    assert!(large_line > line * 1.5);
    assert!((large - (large_line + 2.0 * Metrics::STANDARD.field_padding_y)).abs() < 1.0);
    let (large_area, large_area_line) = field_metrics(&mut ui, "area");
    assert_eq!(large_area_line, large_line);
    assert!(large_area > area * 1.5);
    let (_, state) = field_of(&ui, "field");
    assert_eq!(state.selection(), 6..11);
    assert_eq!(ui.window(MAIN).input.focused(), focused);

    // The edit made in the old theme can still be undone.
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Letter(b'Z'),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    ui.prepare();
    assert_ne!(ui.component().value.to_string(), "hello world");

    ui.queue(FieldsMessage::Theme(Box::new(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    })));
    ui.update();
    let (compact, compact_line) = field_metrics(&mut ui, "field");
    assert_eq!(compact, Metrics::COMPACT.control_height);
    assert_eq!(compact_line, line);
    let (compact_area, _) = field_metrics(&mut ui, "area");
    let padding = Metrics::STANDARD.field_padding_y - Metrics::COMPACT.field_padding_y;
    assert!((area - compact_area - 2.0 * padding).abs() < 0.5);
}

#[test]
fn a_session_shaped_in_another_theme_is_shaped_again() {
    let mut ui = fields();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let (_, line) = field_metrics(&mut ui, "area");

    // The session keeps a document shaped in the large font while no field shows it.
    set_theme(&mut ui, large());
    let (_, large_line) = field_metrics(&mut ui, "area");
    assert!(large_line > line * 1.5);
    ui.queue(FieldsMessage::Area(false));
    ui.update();
    present(&mut ui);

    // A new field in the standard theme adopts it.
    set_theme(&mut ui, Theme::FLUENT);
    ui.queue(FieldsMessage::Area(true));
    ui.update();
    assert_eq!(field_metrics(&mut ui, "area").1, line);
}

#[test]
fn font_size_and_row_height_roles_follow_the_theme() {
    let mut ui = themed(Theme::FLUENT);
    let title = height(&ui, "title");
    assert!(title > height(&ui, "label") * 1.5);
    assert_eq!(table_heights(&ui), (32.0, 32.0));

    ui.queue(Theme {
        metrics: Metrics {
            title_font_size: 14.0,
            caption_font_size: 30.0,
            ..Metrics::COMPACT
        },
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert_eq!(height(&ui, "title"), height(&ui, "label"));
    let (header, row) = table_heights(&ui);
    // The header's caption text is taller than the compact control height it is at least.
    assert!(header > 30.0);
    assert_eq!(row, 24.0);

    ui.queue(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    });
    ui.update();
    present(&mut ui);
    assert_eq!(table_heights(&ui), (24.0, 24.0));
}

#[test]
fn an_invalid_body_font_size_is_the_standard_size() {
    let mut ui = fields();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let field = field_metrics(&mut ui, "field");
    let mut labels = themed(Theme::FLUENT);
    let label = height(&labels, "label");
    for font_size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        labels.queue(Theme {
            metrics: Metrics {
                font_size,
                ..Metrics::STANDARD
            },
            ..Theme::FLUENT
        });
        labels.update();
        present(&mut labels);
        assert_eq!(height(&labels, "label"), label);

        set_theme(
            &mut ui,
            Theme {
                metrics: Metrics {
                    font_size,
                    font_family: "",
                    ..Metrics::STANDARD
                },
                ..Theme::FLUENT
            },
        );
        present(&mut ui);
        assert_eq!(field_metrics(&mut ui, "field"), field);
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

fn menu_bounds(ui: &Ui<Menu>, tag: &str) -> Rect {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(tag) {
            found = Some(node.bounds);
        }
    });
    found.unwrap()
}

fn middle(r: Rect) -> Vector2 {
    Vector2::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0)
}

#[test]
fn an_open_popup_follows_a_theme_switch() {
    let mut ui = new_ui(Menu {
        theme: Theme::FLUENT,
        clicks: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let open = menu_bounds(&ui, "open");
    click_at(&mut ui, middle(open));
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    let focused = ui.window(MAIN).input.focused();
    let (open, a) = (menu_bounds(&ui, "open"), menu_bounds(&ui, "a"));
    let gap = a.top - open.bottom;
    ui.access(MAIN).unwrap();

    ui.queue(MenuMessage::Theme(Box::new(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    })));
    ui.update();
    let (tree, _) = present(&mut ui).unwrap();

    // The popup stays open with focus where it was, below its smaller anchor.
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    assert_eq!(ui.window(MAIN).input.focused(), focused);
    let (open, b) = (menu_bounds(&ui, "open"), menu_bounds(&ui, "b"));
    assert!(open.height() < 32.0, "{open:?}");
    assert_eq!(b.height(), open.height());
    assert_eq!(menu_bounds(&ui, "a").top - open.bottom, gap);

    // UIA and the pointer see the new geometry.
    let node = tree
        .nodes
        .iter()
        .find(|node| node.automation_id == Some("b"))
        .unwrap();
    assert_eq!(node.bounds, b);
    assert_eq!(tree.hit(middle(b)), Some(node.id));
    click_at(&mut ui, middle(b));
    assert_eq!(ui.component().clicks, [2]);
}
