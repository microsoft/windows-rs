//! Theme checks that read internal state such as field line heights, tooltips, and hit tests.
//! The rest are in `tests/behavior/themes.rs`.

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
    let line = field.document().unwrap().lines()[0].height;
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
    assert_eq!(state.editing().selection(), 6..11);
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
fn an_invalid_body_font_size_is_the_standard_size_in_fields() {
    let mut ui = fields();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let field = field_metrics(&mut ui, "field");
    for font_size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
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

enum MenuMessage {
    Theme(Box<Theme>),
}

struct Menu {
    theme: Theme,
}

impl Component for Menu {
    type Message = MenuMessage;

    fn update(&mut self, MenuMessage::Theme(theme): MenuMessage, _: &mut Context<Self>) {
        self.theme = *theme;
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(popup(
                button("Open").id("open"),
                column()
                    .child(button("a").id("a"))
                    .child(button("b").id("b")),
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

// The behavior suite checks the popup's geometry and pointer input after a theme switch; the
// assistive-technology point lookup is not part of the testing harness.
#[test]
fn an_open_popup_is_found_by_point_after_a_theme_switch() {
    let mut ui = new_ui(Menu {
        theme: Theme::FLUENT,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let open = menu_bounds(&ui, "open");
    click_at(&mut ui, middle(open));
    present(&mut ui);
    let before = menu_bounds(&ui, "b");
    ui.access(MAIN).unwrap();

    ui.queue(MenuMessage::Theme(Box::new(Theme {
        metrics: Metrics::COMPACT,
        ..Theme::FLUENT
    })));
    ui.update();
    let (tree, _) = present(&mut ui).unwrap();

    let b = menu_bounds(&ui, "b");
    assert_ne!(b, before);
    let node = tree
        .nodes
        .iter()
        .find(|node| node.automation_id == Some("b"))
        .unwrap();
    assert_eq!(tree.hit(middle(b)), Some(node.id));
}

/// A button with a tooltip and access key, in a theme with the given corner radius.
struct Tipped {
    theme: Theme,
}

impl Component for Tipped {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .padding(20.0)
            .child(button("Save").tooltip("Saves the file").access_key('S'))
            .into()
    }
}

fn tipped(corner_radius: f32) -> Ui<Tipped> {
    let metrics = Metrics {
        corner_radius,
        overlay_corner_radius: corner_radius,
        ..Metrics::STANDARD
    };
    let mut ui = new_ui(Tipped {
        theme: Theme {
            metrics,
            ..Theme::FLUENT
        },
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    send(&mut ui, Event::FocusIn);
    ui.tick(at(0));
    present(&mut ui);
    ui
}

/// Whether the top-left corner of `rect` in `pixels` has about the color of its top edge, as a
/// square outline does and a rounded one does not.
fn square(pixels: &[[u8; 3]], rect: Rect) -> bool {
    let pixel = |x: f32, y: f32| pixels[y as usize * 300 + x as usize];
    let (corner, edge) = (
        pixel(rect.left, rect.top),
        pixel((rect.left + rect.right) / 2.0, rect.top),
    );
    corner
        .iter()
        .zip(edge)
        .all(|(&corner, edge)| corner.abs_diff(edge) <= 8)
}

/// The harness does not expose a shown tooltip's bounds.
#[test]
fn tooltips_and_key_tips_take_their_corners_from_the_theme() {
    for (corner_radius, expected) in [(Metrics::STANDARD.corner_radius, false), (0.0, true)] {
        let mut ui = tipped(corner_radius);
        let button = ui.root(MAIN).children[0].bounds;
        let center = Vector2::new(
            (button.left + button.right) / 2.0,
            (button.top + button.bottom) / 2.0,
        );
        send(&mut ui, Event::PointerMove(center));
        ui.tick(at(0));
        ui.tick(at(400));
        let (_, tip) = ui.shown_tooltip(MAIN).unwrap();
        assert_eq!(
            square(&frame(&mut ui), tip),
            expected,
            "tooltip {corner_radius}"
        );

        let mut ui = tipped(corner_radius);
        let before = frame(&mut ui);
        send(&mut ui, Event::Alt(true));
        send(&mut ui, Event::Alt(false));
        let after = frame(&mut ui);
        let changed = (0..before.len()).filter(|&index| before[index] != after[index]);
        let (mut left, mut top) = (f32::MAX, f32::MAX);
        let mut right = 0.0f32;
        for index in changed {
            let (x, y) = ((index % 300) as f32, (index / 300) as f32);
            (left, top, right) = (left.min(x), top.min(y), right.max(x + 1.0));
        }
        let tip = Rect::new(left, top, right, top + 1.0);
        assert_eq!(square(&after, tip), expected, "key tip {corner_radius}");
    }
}

/// Every boxed stock control, with the first list row selected.
struct Stock {
    theme: Theme,
}

impl Component for Stock {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = cx
            .list(2, 30.0, |_: &Self, index, _| {
                let row = row().padding_xy(12.0, 0.0).child(label("Row"));
                if index == 0 { row.id("row") } else { row }.into()
            })
            .selected(Some(0))
            // The stock selected fill is too faint to show its corners.
            .selected_row(Style::new().fill(Color::Accent))
            .width(Length::Fixed(130.0))
            .height(Length::Fixed(64.0));
        let left = column()
            .spacing(6.0)
            .align(Align::Start)
            .child(button("Button").id("button"))
            .child(button("Accent").accent().id("accent"))
            .child(
                combo_box(["One", "Two"], Some(0))
                    .id("combo")
                    .width(Length::Fixed(130.0)),
            )
            .child(
                split_button("Split", [menu_item("One")])
                    .id("split")
                    .width(Length::Fixed(130.0)),
            )
            .child(text_field("Text").id("field").width(Length::Fixed(130.0)));
        let right = column()
            .spacing(6.0)
            .align(Align::Start)
            .child(
                info_bar(Severity::Informational, "Info", "")
                    .id("info")
                    .width(Length::Fixed(130.0)),
            )
            .child(
                expander("Expander", false, label("Content"))
                    .id("expander")
                    .width(Length::Fixed(130.0)),
            )
            .child(list);
        row()
            .padding(8.0)
            .spacing(8.0)
            .align(Align::Start)
            .child(left)
            .child(right)
            .into()
    }
}

/// The exit proof of the open theme: a dense branded theme reshapes every boxed stock control.
/// The boxes are found by internal node tags, which the harness does not expose.
#[test]
fn a_dense_square_theme_reshapes_every_stock_control() {
    let dense = Theme {
        metrics: Metrics {
            corner_radius: 0.0,
            overlay_corner_radius: 0.0,
            ..Metrics::COMPACT
        },
        ..branded()
    };
    let mut heights = Vec::new();
    for (theme, expected) in [(Theme::FLUENT, false), (dense, true)] {
        let mut ui = new_ui(Stock { theme });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        present(&mut ui);
        let pixels = frame(&mut ui);
        let mut boxes = Vec::new();
        ui.root(MAIN).visit(&mut |node| {
            if let Some(tag) = node.tag {
                let bounds = if tag == "row" {
                    paint::inflate(node.bounds, -2.0)
                } else {
                    node.bounds
                };
                boxes.push((tag, bounds));
            }
        });
        assert_eq!(boxes.len(), 8);
        heights.push(
            boxes
                .iter()
                .map(|(_, bounds)| bounds.height())
                .collect::<Vec<_>>(),
        );
        for (tag, bounds) in boxes {
            assert_eq!(square(&pixels, bounds), expected, "{tag}");
            if expected {
                assert!(
                    bounds.right <= 300.0 && bounds.bottom <= 300.0,
                    "{tag} {bounds:?}"
                );
            }
        }
    }
    // Compact metrics shrink the single-line controls; the info bar and expander keep their
    // content height, and list rows their declared height.
    assert_eq!(heights[0], [32.0, 32.0, 32.0, 32.0, 32.0, 48.0, 48.0, 26.0]);
    assert_eq!(heights[1], [24.0, 24.0, 24.0, 24.0, 24.0, 48.0, 48.0, 26.0]);
}
