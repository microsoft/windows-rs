use super::*;

pub(super) const PARAGRAPH: &str =
    "The quick brown fox jumps over the lazy dog and keeps running far beyond the edge";

fn text_size(flow: Flow, width: f32) -> Vector2 {
    let mut text = Text::new(String::new(), 0.0);
    text.update(
        PARAGRAPH.to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        flow,
        Vec::new(),
    );
    text.measure(&TextSystem, width)
}

#[test]
fn labels_wrap_trim_and_clamp_within_their_width() {
    let line = text_size(Flow::Line, 150.0);
    assert!(line.x > 300.0);

    let mut text = Text::new(String::new(), 0.0);
    text.update(
        PARAGRAPH.to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        Flow::Ellipsis,
        Vec::new(),
    );
    assert_eq!(text.measure(&TextSystem, 150.0).y, line.y);
    let measured = text.line(&TextSystem).size();
    assert!(measured.x <= 150.0);
    // Given more than it measured, the text keeps its layout; given less, it is trimmed again.
    text.fit(&TextSystem, 200.0);
    assert_eq!(text.line(&TextSystem).size(), measured);
    text.fit(&TextSystem, 100.0);
    assert!(text.line(&TextSystem).size().x <= 100.0);

    let wrapped = text_size(Flow::Wrap { max_lines: 0 }, 150.0);
    assert!(wrapped.x <= 150.0);
    assert!(wrapped.y > 3.0 * line.y);
    assert!(text_size(Flow::Wrap { max_lines: 0 }, 300.0).y < wrapped.y);

    let clamped = text_size(Flow::Wrap { max_lines: 2 }, 150.0);
    assert!((clamped.y - 2.0 * line.y).abs() < 0.01);
    assert_eq!(text_size(Flow::Wrap { max_lines: 9 }, 150.0), wrapped);
}

#[test]
fn wrapped_labels_take_the_height_their_width_needs() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                row()
                    .padding_xy(60.0, 0.0)
                    .child(label("fixed").width(Length::Fixed(80.0)))
                    .child(label(PARAGRAPH).wrap().width(Length::Fill(1.0))),
            )
            .child(label(PARAGRAPH).wrap())
            .child(
                column()
                    .width(Length::Fixed(100.0))
                    .child(label(PARAGRAPH).ellipsis().min_width(200.0)),
            )
            .child(label(PARAGRAPH).wrap().width(Length::Fixed(150.0)))
            .into()
    });
    let wrap = Flow::Wrap { max_lines: 0 };

    ui.prepare();
    let root = ui.root(MAIN);
    // A minimum width larger than the column is kept and clipped to the column, so the label
    // trims at the width it measured.
    let trimmed = &root.children[2].children[0];
    let NodeKind::Label { text, .. } = &trimmed.kind else {
        panic!()
    };
    assert_eq!(trimmed.bounds.width(), 200.0);
    assert_eq!(trimmed.clip, Some(root.children[2].bounds));
    let size = text.built().unwrap().size().x;
    assert!(size > 100.0 && size <= 200.0);
    let (shared, full) = (root.children[0].children[1].bounds, root.children[1].bounds);
    assert!(shared.width() <= 100.0);
    assert_eq!(shared.height(), text_size(wrap, 100.0).y.ceil());
    assert_eq!(root.children[0].bounds.height(), shared.height());
    assert_eq!(full.top, shared.bottom);
    assert_eq!(full.height(), text_size(wrap, 300.0).y.ceil());
    assert!(full.width() <= 300.0);
    assert_eq!(
        root.children[3].bounds.height(),
        text_size(wrap, 150.0).y.ceil()
    );

    ui.resize(MAIN, Vector2::new(600.0, 300.0));
    ui.prepare();
    let root = ui.root(MAIN);
    assert_eq!(
        root.children[0].children[1].bounds.height(),
        text_size(wrap, 400.0).y.ceil()
    );
    assert_eq!(
        root.children[1].bounds.height(),
        text_size(wrap, 600.0).y.ceil()
    );
}

fn shaped(run: impl FnOnce(&mut Run)) -> (Vector2, Text) {
    let mut styled = Run {
        range: 6..11,
        ..Run::default()
    };
    run(&mut styled);
    let mut text = Text::new(String::new(), 0.0);
    text.update(
        "Hello World".to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        Flow::Line,
        vec![styled],
    );
    (text.measure(&TextSystem, f32::INFINITY), text)
}

#[test]
fn spans_shape_their_range_and_colors_do_not_reshape() {
    let mut ui = fixed(|_| label("Hello ").span(span("World").bold()).span("!").into());
    ui.prepare();
    let NodeKind::Label { text, .. } = &ui.root(MAIN).kind else {
        panic!()
    };
    assert_eq!(text.string, "Hello World!");
    // Unstyled spans add text without a run.
    assert_eq!(
        text.runs,
        [Run {
            range: 6..11,
            bold: true,
            ..Run::default()
        }]
    );

    let (plain, _) = shaped(|_| {});
    assert!(shaped(|run| run.bold = true).0.x > plain.x);
    assert_ne!(shaped(|run| run.italic = true).0.x, plain.x);
    assert_ne!(
        shaped(|run| run.font = Some("Consolas".to_string())).0.x,
        plain.x
    );

    let (size, mut text) = shaped(|run| run.bold = true);
    let recolored = vec![Run {
        range: 6..11,
        bold: true,
        color: Some(Color::rgb(255, 0, 0)),
        ..Run::default()
    }];
    text.update(
        "Hello World".to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        Flow::Line,
        recolored.clone(),
    );
    assert!(text.built().is_some());
    assert_eq!(text.runs, recolored);
    let mut italic = recolored;
    italic[0].italic = true;
    text.update(
        "Hello World".to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        Flow::Line,
        italic,
    );
    assert!(text.built().is_none());
    assert_ne!(text.measure(&TextSystem, f32::INFINITY), size);
}

const BLUE: [u8; 3] = [0, 0, 255];

/// The columns of pixels close to `color`.
fn columns_of(pixels: &[[u8; 3]], color: [u8; 3]) -> Vec<usize> {
    let close = |pixel: &[u8; 3]| (0..3).all(|i| pixel[i].abs_diff(color[i]) < 90);
    let mut columns: Vec<_> = (0..pixels.len())
        .filter(|i| close(&pixels[*i]))
        .map(|i| i % 300)
        .collect();
    columns.sort_unstable();
    columns.dedup();
    columns
}

#[test]
fn span_colors_apply_to_their_range_for_each_frame() {
    let mut ui = fixed(|colored| {
        let tail = span("MMM").bold();
        let tail = if colored {
            tail.color(Color::rgb(255, 0, 0))
        } else {
            tail
        };
        column()
            .align(Align::Start)
            .child(
                label("MMM")
                    .size(40.0)
                    .color(Color::rgb(0, 0, 255))
                    .span(tail),
            )
            .into()
    });
    let red = [255, 0, 0];

    let pixels = frame(&mut ui);
    let (blue, red) = (columns_of(&pixels, BLUE), columns_of(&pixels, red));
    assert!(!blue.is_empty() && !red.is_empty());
    assert!(blue.last() < red.first());

    // Removing the color draws the range in the label's color again.
    ui.queue(false);
    ui.update();
    let pixels = frame(&mut ui);
    assert!(columns_of(&pixels, [255, 0, 0]).is_empty());
    assert!(columns_of(&pixels, BLUE).last() > red.first());
}

#[test]
fn labels_clip_text_only_when_its_layout_overflows() {
    // A line wider than its column or taller than its label is cut at the label's edge, while
    // italic ink that overhangs a layout that fits is drawn, as in WinUI.
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                column()
                    .width(Length::Fixed(60.0))
                    .child(label("MMMMMMMM").size(40.0).color(Color::rgb(0, 0, 255))),
            )
            .child(
                label("")
                    .size(60.0)
                    .color(Color::rgb(0, 0, 255))
                    .span(span("f").italic()),
            )
            .child(
                label("MM")
                    .size(40.0)
                    .height(Length::Fixed(20.0))
                    .color(Color::rgb(0, 0, 255)),
            )
            .into()
    });
    let pixels = frame(&mut ui);
    let root = ui.root(MAIN);
    let [wide, italic, short] = [0, 1, 2].map(|i| root.children[i].bounds);
    // Blue pixels in the rows from the label's top to the next label's.
    let blue_in = |rect: Rect, bottom: f32| -> Vec<(usize, usize)> {
        (rect.top as usize..bottom as usize)
            .flat_map(|y| (0..300).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                pixels[y * 300 + x]
                    .iter()
                    .zip(BLUE)
                    .all(|(a, b)| a.abs_diff(b) < 90)
            })
            .collect()
    };
    let cut = blue_in(wide, italic.top);
    assert!(!cut.is_empty() && cut.iter().all(|(x, _)| *x < wide.right as usize));
    let overhang = blue_in(italic, short.top);
    assert!(overhang.iter().any(|(x, _)| *x >= italic.right as usize));
    let cut = blue_in(short, 300.0);
    assert!(!cut.is_empty() && cut.iter().all(|(_, y)| *y < short.bottom as usize));
}

#[test]
fn label_ink_covers_every_pixel_its_text_draws() {
    // Italic, synthesized bold and oblique (Segoe UI Symbol has neither), right-to-left and
    // fallback scripts, a trimming ellipsis, and an underline.
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .padding(10.0)
            .child(label("").size(30.0).span(span("jolf").italic()))
            .child(
                label("")
                    .size(30.0)
                    .span(span("jWf").font("Segoe UI Symbol").bold().italic()),
            )
            .child(
                label("\u{645}\u{631}\u{62d}\u{628}\u{627} \u{5e9}\u{5dc}\u{5d5}\u{5dd}")
                    .size(30.0),
            )
            .child(label("\u{6f22}\u{5b57} \u{91e}\u{94d}\u{91c}\u{93f} \u{1f600}").size(30.0))
            // A label taller than its text centers it.
            .child(
                row()
                    .width(Length::Fixed(90.0))
                    .height(Length::Fixed(60.0))
                    .child(label("Trimmed text").size(30.0).ellipsis()),
            )
            .child(label("").size(30.0).span(span("jjj").underline()))
            .into()
    });
    let pixels = frame(&mut ui);
    let background = pixels[299 * 300 + 299];
    let inks: Vec<Rect> = ui
        .root(MAIN)
        .children
        .iter()
        .flat_map(|node| std::iter::once(node).chain(&node.children))
        .filter(|node| matches!(node.kind, NodeKind::Label { .. }))
        .map(|node| node.ink)
        .collect();
    assert_eq!(inks.len(), 6);
    let outside: Vec<(usize, usize)> = (0..300 * 300)
        .filter(|i| pixels[*i] != background)
        .map(|i| (i % 300, i / 300))
        .filter(|&(x, y)| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            !inks
                .iter()
                .any(|ink| x > ink.left && x < ink.right && y > ink.top && y < ink.bottom)
        })
        .collect();
    assert!(outside.is_empty(), "{outside:?} outside {inks:?}");
}

#[test]
fn span_decorations_draw_over_their_range() {
    // The spaces draw nothing but their decorations, which take the span's color.
    let mut ui = fixed(|underline| {
        let spaces = span("      ").color(Color::rgb(0, 0, 255));
        let spaces = if underline {
            spaces.underline()
        } else {
            spaces.strikethrough()
        };
        column()
            .align(Align::Start)
            .child(label("x").size(40.0).span(spaces).span("x"))
            .into()
    });
    let rows = |pixels: &[[u8; 3]]| -> Vec<usize> {
        let rows: Vec<_> = (0..pixels.len())
            .filter(|i| pixels[*i] == BLUE)
            .map(|i| i / 300)
            .collect();
        assert!(!rows.is_empty());
        rows
    };

    let underline = rows(&frame(&mut ui));
    ui.queue(false);
    ui.update();
    let strikethrough = rows(&frame(&mut ui));
    assert!(strikethrough.iter().max() < underline.iter().min());
}

struct Links {
    clicks: Vec<usize>,
    /// The number of links shown, at most two.
    count: usize,
}

#[derive(Clone)]
enum LinkMessage {
    Click(usize),
    Count(usize),
}

impl Component for Links {
    type Message = LinkMessage;

    fn update(&mut self, message: LinkMessage, _: &mut Context<Self>) {
        match message {
            LinkMessage::Click(index) => self.clicks.push(index),
            LinkMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let link = |text: &str, index: usize| {
            let text = span(text.to_string());
            if index < self.count {
                text.on_click(cx.message(LinkMessage::Click(index)))
            } else {
                text
            }
        };
        column()
            .align(Align::Start)
            .child(button("A"))
            .child(
                label("See ")
                    .span(link("docs", 0))
                    .span(" or ")
                    .span(link("read the help", 1))
                    .wrap()
                    .width(Length::Fixed(120.0)),
            )
            .child(button("B"))
            .into()
    }
}

fn links() -> Ui<Links> {
    let mut ui = new_ui(Links {
        clicks: Vec::new(),
        count: 2,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn links_label(ui: &Ui<Links>) -> &Node {
    &ui.root(MAIN).children[1]
}

/// The window rectangles of a link's text, one for each line.
fn link_rects(ui: &Ui<Links>, index: usize) -> Vec<Rect> {
    let node = links_label(ui);
    let NodeKind::Label { text, links, .. } = &node.kind else {
        panic!()
    };
    let line = text.built().unwrap();
    let origin = Text::origin(node.bounds, line);
    line.range_bounds(links[index].range.clone())
        .into_iter()
        .map(|rect| rect.offset(origin.x, origin.y))
        .collect()
}

fn center(rect: Rect) -> Vector2 {
    Vector2::new(
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    )
}

#[test]
fn links_are_clicked_where_their_text_is() {
    let mut ui = links();
    let docs = center(link_rects(&ui, 0)[0]);
    let help = link_rects(&ui, 1);
    // The second link wraps, so it is hit on both lines.
    assert_eq!(help.len(), 2);
    let label = links_label(&ui).id;

    send(&mut ui, Event::PointerMove(docs));
    assert_eq!(ui.window(MAIN).input.hovered_link, Some((label, 0)));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::Hand));
    click_at(&mut ui, docs);
    click_at(&mut ui, center(help[1]));
    assert_eq!(ui.component().clicks, [0, 1]);
    assert_eq!(
        (
            ui.window(MAIN).input.focused(),
            ui.window(MAIN).input.focused_link()
        ),
        (Some(label), 1)
    );

    // Text outside the links is not a target.
    let plain = Vector2::new(links_label(&ui).bounds.left + 4.0, docs.y);
    send(&mut ui, Event::PointerMove(plain));
    assert_eq!(ui.window(MAIN).input.hovered_link, None);
    assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
    click_at(&mut ui, plain);

    // A press invokes a link only when released over the same link.
    send(&mut ui, down(docs));
    send(&mut ui, Event::PointerUp(center(help[0])));
    send(&mut ui, down(docs));
    send(&mut ui, Event::PointerMove(plain));
    send(&mut ui, Event::PointerUp(plain));
    assert_eq!(ui.component().clicks, [0, 1]);
}

#[test]
fn each_link_is_a_tab_stop_and_enter_invokes_it() {
    let mut ui = links();
    let label = links_label(&ui).id;
    let (a, b) = (ui.root(MAIN).children[0].id, ui.root(MAIN).children[2].id);
    let mut stops = Vec::new();
    for _ in 0..4 {
        key(&mut ui, VirtualKey::Tab, false);
        stops.push((
            ui.window(MAIN).input.focused().unwrap(),
            ui.window(MAIN).input.focused_link(),
        ));
    }
    assert_eq!(stops, [(a, 0), (label, 0), (label, 1), (b, 0)]);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().clicks, [1, 0]);

    // Clicking another control starts its own stop, not the link the label had focused.
    let (help, b) = (
        center(link_rects(&ui, 1)[0]),
        center(ui.root(MAIN).children[2].bounds),
    );
    click_at(&mut ui, help);
    click_at(&mut ui, b);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(
        (
            ui.window(MAIN).input.focused(),
            ui.window(MAIN).input.focused_link()
        ),
        (Some(label), 1)
    );
}

#[test]
fn links_with_their_own_color_keep_it() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                label("").size(40.0).span(
                    span("MMM")
                        .color(Color::rgb(0, 0, 255))
                        .on_click(Callback::new(|()| {})),
                ),
            )
            .into()
    });
    assert!(!columns_of(&frame(&mut ui), BLUE).is_empty());
}

fn link_pair(first: &str, second: &str, message: u32, cx: &mut ViewContext<Popper>) -> Label {
    label("")
        .span(span(first.to_string()).on_click(cx.message(message)))
        .span(" ")
        .span(span(second.to_string()).on_click(cx.message(message + 1)))
}

#[test]
fn links_open_popups_and_focus_returns_to_the_same_link() {
    let mut ui = popper(|cx| {
        column()
            .align(Align::Start)
            .child(popup(
                link_pair("one", "two", 0, cx),
                link_pair("three", "four", 2, cx),
            ))
            .into()
    });
    let focus = |ui: &mut Ui<Popper>| {
        ui.prepare();
        (
            focused_label(ui),
            ui.window(MAIN).input.focused_link(),
            open_popups(ui),
        )
    };
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    // Focus moves to the first link in the content, not the anchor's link index.
    assert_eq!(focus(&mut ui), ("three four".to_string(), 0, 1));
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(focus(&mut ui), ("one two".to_string(), 1, 0));

    // Invoking a link in the content closes the popup.
    key(&mut ui, VirtualKey::Enter, false);
    ui.prepare();
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(focus(&mut ui), ("one two".to_string(), 1, 0));
    assert_eq!(ui.component().clicks, [1, 1, 3]);
}

#[test]
fn removing_links_drops_their_focus_hover_and_press() {
    let mut ui = links();
    let label = links_label(&ui).id;
    let help = center(link_rects(&ui, 1)[0]);
    send(&mut ui, down(help));
    assert_eq!(ui.window(MAIN).input.focused_link(), 1);
    ui.queue(LinkMessage::Count(1));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), Some(label));
    assert_eq!(ui.window(MAIN).input.focused_link(), 0);
    assert_eq!(ui.window(MAIN).input.pressed, None);
    present(&mut ui);
    assert_eq!(ui.window(MAIN).input.hovered_link, None);
    send(&mut ui, Event::PointerUp(help));

    // A label without links is not focusable.
    ui.queue(LinkMessage::Count(0));
    ui.update();
    ui.prepare();
    assert_ne!(ui.window(MAIN).input.focused(), Some(label));
    assert!(ui.component().clicks.is_empty());
}

/// Two labels with two links each; the first loses its links when `linked` is cleared.
struct LinkedPair {
    linked: bool,
}

impl Component for LinkedPair {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.linked = false;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let pair = |linked: bool| {
            let link = |text: &str| {
                let text = span(text.to_string());
                if linked {
                    text.on_click(Callback::new(|()| {}))
                } else {
                    text
                }
            };
            label("").span(link("one")).span(" ").span(link("two"))
        };
        column()
            .align(Align::Start)
            .child(pair(self.linked))
            .child(pair(true))
            .into()
    }
}

#[test]
fn focus_moving_to_a_nearby_label_starts_at_its_first_link() {
    let mut ui = new_ui(LinkedPair { linked: true });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    let first = ui.root(MAIN).children[0].id;
    assert_eq!(ui.window(MAIN).input.focus(), Some((first, 1)));
    // The focused label stops being focusable, and focus moves to the next label's first link,
    // not to the link index the first label had.
    ui.queue(());
    ui.update();
    ui.prepare();
    let second = ui.root(MAIN).children[1].id;
    assert_eq!(ui.window(MAIN).input.focus(), Some((second, 0)));
}

#[test]
fn links_show_their_state_in_color_and_focus() {
    let mut ui = links();
    let count = |pixels: &[[u8; 3]], color: Rgba| {
        let color = [color.r, color.g, color.b].map(|c| (c * 255.0).round() as u8);
        pixels.iter().filter(|pixel| **pixel == color).count()
    };
    let palette = &Palette::LIGHT;
    let rest = frame(&mut ui);
    assert!(count(&rest, palette.accent_text) > 0);
    assert_eq!(count(&rest, palette.accent_text_hover), 0);

    let docs = center(link_rects(&ui, 0)[0]);
    send(&mut ui, Event::PointerMove(docs));
    let hovered = frame(&mut ui);
    assert!(count(&hovered, palette.accent_text_hover) > 0);
    assert!(count(&hovered, palette.accent_text) < count(&rest, palette.accent_text));

    send(&mut ui, down(docs));
    assert!(count(&frame(&mut ui), palette.accent_text_pressed) > 0);
    send(&mut ui, Event::PointerUp(docs));

    // The focus ring is drawn around the focused link only.
    send(&mut ui, Event::FocusIn);
    let rings = |ui: &mut Ui<Links>| {
        let pixels = frame(ui);
        (0..pixels.len())
            .filter(|i| pixels[*i] == [0, 0, 0])
            .map(|i| Vector2::new((i % 300) as f32, (i / 300) as f32))
            .collect::<Vec<_>>()
    };
    assert!(rings(&mut ui).is_empty());
    key(&mut ui, VirtualKey::Tab, false);
    let ring = rings(&mut ui);
    // The click focused the first link, so Tab moves to the second, which has a ring per line.
    let help = link_rects(&ui, 1);
    let near = |rect: &Rect, point: &Vector2| {
        point.x >= rect.left - 3.0
            && point.x <= rect.right + 3.0
            && point.y >= rect.top - 3.0
            && point.y <= rect.bottom + 3.0
    };
    assert!(
        help.iter()
            .all(|rect| ring.iter().any(|point| near(rect, point)))
    );
    assert!(
        ring.iter()
            .all(|point| help.iter().any(|rect| near(rect, point)))
    );
}
#[test]
fn text_fields_show_the_ibeam_even_while_dragging_away() {
    let mut ui = form(Policy::Accept);
    let bounds = field_node(&ui).bounds;
    let inside = center(bounds);
    let outside = Vector2::new(bounds.right + 20.0, bounds.bottom + 20.0);
    // The fixture clicked the field, so the pointer starts inside the window.
    send(&mut ui, Event::PointerLeave);
    assert_eq!(ui.cursor(MAIN), None);
    send(&mut ui, Event::PointerMove(inside));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::IBeam));
    send(&mut ui, down(inside));
    send(&mut ui, Event::PointerMove(outside));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::IBeam));
    send(&mut ui, Event::PointerUp(outside));
    assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
    send(&mut ui, Event::PointerLeave);
    assert_eq!(ui.cursor(MAIN), None);
}
