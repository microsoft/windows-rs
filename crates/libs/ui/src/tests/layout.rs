use super::*;

struct Nested {
    align: Option<Align>,
}

impl Component for Nested {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let mut column = column();
        if let Some(align) = self.align {
            column = column.align(align);
        }
        column
            .child(row().child(label("fill").width(Length::Fill(1.0))))
            .child(label("fixed").width(Length::Fixed(50.0)))
            .into()
    }
}

#[test]
fn stacks_stretch_auto_children_across_by_default() {
    for align in [None, Some(Align::Stretch), Some(Align::Start)] {
        let mut ui = new_ui(Nested { align });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        ui.prepare();
        let root = ui.root(MAIN);
        let row = &root.children[0];
        let width = if align == Some(Align::Start) {
            row.desired.x
        } else {
            300.0
        };
        assert!(row.desired.x < 300.0);
        assert_eq!(row.bounds.width(), width);
        assert_eq!(row.children[0].bounds.width(), width);
        assert_eq!(root.children[1].bounds.width(), 50.0);
    }
}

#[test]
fn stacks_justify_pad_and_keep_min_sizes() {
    let mut ui = fixed(|fill| {
        let inner = label("x").min_width(50.0).min_height(20.0);
        let justified = row()
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .padding_xy(10.0, 5.0)
            .justify(Align::Center)
            .align(Align::End)
            .child(inner);
        let justified = if fill {
            justified.child(label("y").width(Length::Fill(1.0)))
        } else {
            justified
        };
        column()
            .align(Align::Start)
            .child(justified)
            .child(
                row()
                    .padding_xy(10.0, 5.0)
                    .child(label("x").min_width(50.0).min_height(20.0)),
            )
            .child(
                row()
                    .spacing(8.0)
                    .child(column().width(Length::Fixed(30.0)))
                    .child(column().width(Length::Fixed(30.0))),
            )
            .into()
    });

    ui.queue(false);
    ui.update();
    ui.prepare();
    let root = ui.root(MAIN);
    let child = root.children[0].children[0].bounds;
    assert_eq!(
        (child.left, child.top, child.width(), child.height()),
        (75.0, 75.0, 50.0, 20.0)
    );
    assert_eq!(root.children[1].desired, Vector2::new(70.0, 30.0));
    let spaced = &root.children[2];
    assert_eq!(spaced.desired.x, 68.0);
    assert_eq!(
        spaced.children[1].bounds.left - spaced.children[0].bounds.right,
        8.0
    );

    // Justification only places children that do not fill the stack.
    ui.queue(true);
    ui.update();
    ui.prepare();
    let child = ui.root(MAIN).children[0].children[0].bounds;
    assert_eq!(child.left, 10.0);
}

#[test]
fn a_stretched_child_keeps_its_maximum_width_unless_its_minimum_is_wider() {
    let mut ui = fixed(|wider_minimum| {
        let minimum = if wider_minimum { 150.0 } else { 0.0 };
        column()
            .child(column().max_width(100.0).min_width(minimum))
            .into()
    });
    for (wider_minimum, width) in [(false, 100.0), (true, 150.0)] {
        ui.queue(wider_minimum);
        ui.update();
        ui.prepare();
        assert_eq!(ui.root(MAIN).children[0].bounds.width(), width);
    }
}

struct Rounding {
    spacer: f32,
}

const ROUNDED: &str = "Ellipsis";

impl Component for Rounding {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column()
            .child(
                row()
                    .child(column().width(Length::Fixed(self.spacer)))
                    .child(label(ROUNDED).ellipsis()),
            )
            .child(
                column()
                    .child(column().height(Length::Fixed(0.8)))
                    .child(column().height(Length::Fixed(4.8))),
            )
            .child(
                row()
                    .child(label("left").width(Length::Fill(1.0)))
                    .child(label("right").width(Length::Fill(1.0))),
            )
            .into()
    }
}

#[test]
fn layout_rounds_to_device_pixels_without_losing_content() {
    const SCALE: f32 = 1.25;
    let mut natural = Text::new(String::new(), 0.0);
    let flow = Flow::Ellipsis;
    natural.update(
        ROUNDED.to_string(),
        Metrics::STANDARD.font_size,
        None,
        Metrics::STANDARD.font_family,
        flow,
        Vec::new(),
    );
    let natural = natural.measure(&TextSystem, f32::INFINITY).x;

    // A spacer whose right edge rounds right while the label's right edge rounds left, so
    // rounding edges alone would leave the label narrower than its text.
    let fraction = (natural * SCALE).fract();
    assert!(fraction > 0.01);
    let mut ui = new_ui(Rounding {
        spacer: (11.0 - fraction / 2.0) / SCALE,
    });
    ui.set_scale(MAIN, SCALE);
    ui.resize(MAIN, Vector2::new(301.0, 300.0));
    ui.prepare();

    fn edges(node: &Node, out: &mut Vec<f32>) {
        let b = node.bounds;
        out.extend([b.left, b.top, b.right, b.bottom]);
        node.children.iter().for_each(|child| edges(child, out));
    }
    let mut all = vec![];
    edges(ui.root(MAIN), &mut all);
    for edge in all {
        let pixels = edge * SCALE;
        assert!((pixels - pixels.round()).abs() < 1e-3, "{edge}");
    }

    let root = ui.root(MAIN);
    let NodeKind::Label { text, .. } = &root.children[0].children[1].kind else {
        panic!()
    };
    assert_eq!(text.built().unwrap().size().x, natural);
    // Exact sizes do not gain a pixel from rounding error: 1 + 6 pixels sum to 7.0000005.
    assert_eq!((root.children[1].bounds.height() * SCALE).round(), 7.0);
    // Fill shares meet without a gap.
    let row = &root.children[2];
    assert_eq!(row.children[0].bounds.right, row.children[1].bounds.left);
}

struct Columns;

impl Component for Columns {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let paragraph = || {
            column()
                .width(Length::Fill(1.0))
                .padding(0.6)
                .child(column().padding(0.7).child(label(labels::PARAGRAPH).wrap()))
        };
        row()
            .align(Align::Start)
            .padding(0.3)
            .spacing(2.45)
            .child(paragraph())
            .child(paragraph())
            .child(paragraph())
            .child(
                scroll_view(
                    column()
                        .width(Length::Fixed(120.3))
                        .child(label(labels::PARAGRAPH).wrap()),
                )
                .width(Length::Fill(1.0)),
            )
            .child(
                scroll_view(
                    column()
                        .min_width(120.3)
                        .child(label(labels::PARAGRAPH).wrap()),
                )
                .width(Length::Fill(1.0)),
            )
            .into()
    }
}

#[test]
fn wrapped_text_keeps_the_width_it_measured() {
    fn labels<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
        if matches!(node.kind, NodeKind::Label { .. }) {
            out.push(node);
        }
        node.children.iter().for_each(|child| labels(child, out));
    }

    for scale in [1.0, 1.25, 1.75] {
        let mut ui = new_ui(Columns);
        ui.set_scale(MAIN, scale);
        // The host reports sizes in whole device pixels.
        for pixels in (300..700).step_by(7) {
            ui.resize(MAIN, Vector2::new(pixels as f32 / scale, 400.0));
            ui.prepare();
            let mut found = vec![];
            labels(ui.root(MAIN), &mut found);
            assert_eq!(found.len(), 5);
            // Spacing is whole pixels, so every gap matches.
            let columns = &ui.root(MAIN).children;
            let gap =
                |i: usize| ((columns[i + 1].bounds.left - columns[i].bounds.right) * scale).round();
            assert_eq!(gap(0), gap(1), "{scale} {pixels}");
            for node in found {
                let NodeKind::Label { text, .. } = &node.kind else {
                    unreachable!()
                };
                // A label arranged narrower than it measured breaks into more lines than the
                // height it was given.
                assert!(
                    node.bounds.width() >= node.desired.x - 1e-3,
                    "{scale} {pixels}"
                );
                let height = text.built().unwrap().size().y;
                assert!(height <= node.bounds.height() + 1e-3, "{scale} {pixels}");
            }
        }
    }
}

struct Centered {
    pixels: u32,
}

const CENTER_SCALE: f32 = 1.25;
const CENTER_PIXELS: f32 = 52.0;

impl Component for Centered {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let inner = Length::Fixed(CENTER_PIXELS / CENTER_SCALE);
        let child = || column().width(Length::Fixed(self.pixels as f32 / CENTER_SCALE));
        column()
            .align(Align::Start)
            .child(row().width(inner).justify(Align::Center).child(child()))
            .child(column().width(inner).align(Align::Center).child(child()))
            .into()
    }
}

#[test]
fn centering_keeps_whole_pixel_widths() {
    for pixels in 1..CENTER_PIXELS as u32 {
        let mut ui = new_ui(Centered { pixels });
        ui.set_scale(MAIN, CENTER_SCALE);
        ui.resize(MAIN, Vector2::new(200.0, 200.0));
        ui.prepare();
        // An odd number of free pixels puts both edges on a half pixel, where rounding error
        // could move them in opposite directions.
        for stack in &ui.root(MAIN).children {
            let width = stack.children[0].bounds.width() * CENTER_SCALE;
            assert_eq!(width.round(), pixels as f32, "{pixels}");
        }
    }
}

struct Overflow {
    clicks: u32,
    room: f32,
}

impl Component for Overflow {
    type Message = Option<f32>;

    fn update(&mut self, room: Option<f32>, _: &mut Context<Self>) {
        match room {
            Some(room) => self.room = room,
            None => self.clicks += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(
                row().height(Length::Fixed(self.room)).child(
                    column()
                        .width(Length::Fixed(100.0))
                        .height(Length::Fixed(80.0))
                        .justify(Align::End)
                        .style(Style::new().fill(Color::rgb(255, 0, 0)))
                        .on_click(cx.message(None))
                        .child(label("below")),
                ),
            )
            .into()
    }
}

#[test]
fn explicit_sizes_overflow_their_slot_clipped() {
    let mut ui = new_ui(Overflow {
        clicks: 0,
        room: 40.0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.prepare();
    let row = &ui.root(MAIN).children[0];
    let tall = &row.children[0];
    assert_eq!(tall.bounds.height(), 80.0);
    assert_eq!(tall.clip, Some(row.bounds));
    let id = tall.id;

    let [inside, outside] = colors(&mut ui, [(50, 20), (50, 60)]);
    assert_eq!(inside, [255, 0, 0]);
    assert_ne!(outside, [255, 0, 0]);

    click_at(&mut ui, Vector2::new(50.0, 60.0));
    assert_eq!(ui.component().clicks, 0);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(ui.component().clicks, 1);

    let tree = ui.access(MAIN).unwrap();
    let tall = tree.nodes.iter().find(|node| node.id == id).unwrap();
    assert_eq!(tall.bounds.height(), 80.0);
    assert_eq!(tall.visible.height(), 40.0);

    // Given room, the stack is no longer clipped.
    ui.queue(Some(80.0));
    ui.update();
    present(&mut ui);
    assert_eq!(ui.root(MAIN).children[0].children[0].clip, None);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    assert_eq!(ui.component().clicks, 2);
}

#[test]
fn fill_children_keep_their_minimum_and_the_rest_share_what_remains() {
    let mut ui = fixed(|vertical| {
        let fill = |weight, min: f32| {
            let child = row()
                .width(Length::Fill(weight))
                .height(Length::Fill(weight));
            if vertical {
                child.min_height(min)
            } else {
                child.min_width(min)
            }
        };
        let (stack, width, height) = if vertical {
            (column(), 40.0, 170.0)
        } else {
            (row(), 170.0, 40.0)
        };
        column()
            .align(Align::Start)
            .child(
                stack
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(height))
                    .child(row().width(Length::Fixed(50.0)).height(Length::Fixed(50.0)))
                    .child(fill(2.0, 0.0))
                    .child(fill(1.0, 50.0))
                    .child(fill(1.0, 0.0)),
            )
            .into()
    });
    for vertical in [false, true] {
        ui.queue(vertical);
        ui.update();
        ui.prepare();
        let stack = &ui.root(MAIN).children[0];
        let length = |index: usize| {
            let bounds = stack.children[index].bounds;
            if vertical {
                bounds.height()
            } else {
                bounds.width()
            }
        };
        // Weights alone would give 60, 30, and 30 of the 120 left; the second keeps 50, and the
        // others share the remaining 70 by weight.
        assert_eq!(
            (length(1), length(2), length(3)),
            (47.0, 50.0, 23.0),
            "{vertical}"
        );
    }
}

#[test]
fn windows_without_area_are_not_laid_out() {
    fn height(ui: &Ui<Static>) -> Option<f32> {
        let NodeKind::Label { text, .. } = &ui.root(MAIN).kind else {
            unreachable!()
        };
        text.built().map(|layout| layout.size().y)
    }

    let mut ui = new_ui(Static {
        flag: true,
        view: |_| label(labels::PARAGRAPH).wrap().into(),
    });
    // At zero width every word would be a line of its own.
    assert_eq!(height(&ui), None);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.prepare();
    let laid_out = height(&ui).unwrap();
    // A minimized window reports a zero size and keeps its layout.
    for size in [
        Vector2::zero(),
        Vector2::new(300.0, 0.0),
        Vector2::new(0.0, 300.0),
    ] {
        ui.resize(MAIN, size);
        ui.prepare();
        assert_eq!(height(&ui), Some(laid_out));
    }
    ui.resize(MAIN, Vector2::new(600.0, 300.0));
    ui.prepare();
    assert!(height(&ui).unwrap() < laid_out);
}

/// Content at a fractional origin: a context region, a scroll view one device pixel too short
/// for its content, horizontal scroll views whose content is wider than their column or whose
/// minimum width is, and a list whose rows and header exactly fill it.
struct Sweep {
    origin: f32,
    scale: f32,
}

impl Component for Sweep {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let items = ["Open", "Rename", "Delete", "Properties"].map(menu_item);
        // Rows of whole device pixels whose height in DIPs is inexact as a float.
        let row_height = 31.0 / self.scale;
        let rows = cx
            .list(4, row_height, |_: &Self, index, _| {
                label(format!("{index}")).into()
            })
            .header(
                row()
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(row_height))
                    .child(label("Name")),
            )
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(5.0 * row_height));
        let wide = (0..6).fold(row().spacing(8.0), |row, _| row.child(label(ROUNDED)));
        column()
            .align(Align::Start)
            .padding_xy(self.origin, self.origin)
            .spacing(self.origin)
            .child(context_menu(
                column()
                    .width(Length::Fixed(300.0))
                    .height(Length::Fixed(100.0)),
                items,
            ))
            .child(
                scroll_view(column().height(Length::Fixed(40.0 + 1.0 / self.scale)))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                column()
                    .width(Length::Fixed(120.0))
                    .child(scroll_view(wide).horizontal(true))
                    // Wider than its column by its minimum, which its content fits.
                    .child(
                        scroll_view(
                            row()
                                .width(Length::Fixed(200.0))
                                .height(Length::Fixed(20.0)),
                        )
                        .horizontal(true)
                        .min_width(240.0),
                    ),
            )
            .child(label(labels::PARAGRAPH).wrap().width(Length::Fixed(150.3)))
            // Indented far enough for its snapped width to come out a float step from 200.
            .child(row().padding_xy(56.0 + 10.0 * self.origin, 0.0).child(rows))
            .into()
    }
}

/// Checks the layout rules for every node: edges on whole device pixels, labels at least as wide
/// as they measured, and scroll views whose extents cover their content and that scroll exactly
/// when the content does not fit.
fn check_layout(node: &Node, scale: f32, case: &str) {
    let pixels = |value: f32| (value * scale).round();
    let b = node.bounds;
    for edge in [b.left, b.top, b.right, b.bottom] {
        let edge = edge * scale;
        assert!((edge - edge.round()).abs() < 1e-3, "{case}: edge {edge}");
    }
    if matches!(node.kind, NodeKind::Label { .. }) {
        assert!(b.width() >= node.desired.x - 1e-3, "{case}: label width");
    }
    if let NodeKind::Scroll(scroll) = &node.kind {
        let content = node.children[0].desired;
        assert!(scroll.extent >= content.y - 1e-3, "{case}: extent");
        let fits = pixels(content.y) <= pixels(scroll.viewport.height());
        let range = scroll.max_offset() as f32 * scale;
        if fits {
            assert_eq!(range, 0.0, "{case}: content that fits scrolls");
        } else {
            assert!(
                range >= 1.0 - 1e-3,
                "{case}: content that does not fit scrolls {range}"
            );
        }
        if scroll.horizontal {
            assert!(scroll.extent_x >= content.x - 1e-3, "{case}: extent_x");
            let fits = pixels(content.x) <= pixels(scroll.viewport.width());
            assert_eq!(
                scroll.max_offset_x() == 0.0,
                fits,
                "{case}: horizontal range"
            );
            // A view with no horizontal range asks for no scrollbar room.
            if fits && node.height == Length::Auto {
                assert_eq!(
                    pixels(node.desired.y),
                    pixels(content.y),
                    "{case}: horizontal scrollbar room"
                );
            }
        }
        // A view given the height it asked for shows all of its content.
        if node.height == Length::Auto && pixels(b.height()) >= pixels(node.desired.y) {
            assert_eq!(range, 0.0, "{case}: auto height scrolls");
        }
    }
    if let NodeKind::List(list) = &node.kind {
        let fits =
            (list.content_height() * scale as f64).round() <= pixels(list.viewport.height()) as f64;
        let range = list.max_offset() as f32 * scale;
        if fits {
            assert_eq!(range, 0.0, "{case}: rows that fit scroll");
        } else {
            assert!(
                range >= 1.0 - 1e-3,
                "{case}: rows that do not fit scroll {range}"
            );
        }
        // The header is exactly as wide as the list.
        assert_eq!(list.max_offset_x(), 0.0, "{case}: header that fits scrolls");
    }
    for child in &node.children {
        check_layout(child, scale, case);
    }
}

#[test]
fn layout_rules_hold_at_every_scale_and_origin() {
    for step in 0..=6 {
        let scale = 1.0 + step as f32 * 0.25;
        for origin in [0.0, 0.3, 0.55, 0.8] {
            let mut ui = new_ui(Sweep { origin, scale });
            ui.set_scale(MAIN, scale);
            ui.resize(MAIN, Vector2::new(480.0, 420.0));
            present(&mut ui);
            check_layout(ui.root(MAIN), scale, &format!("{scale} {origin}"));
            assert!(scroll_ranges(ui.root(MAIN), scale).contains(&1.0));

            // Menus opened at positions a tenth of a DIP apart land on fractional pixels.
            if origin != 0.0 {
                continue;
            }
            for tenth in 0..20 {
                let point = Vector2::new(20.0, 20.0 + tenth as f32 / 10.0);
                send(&mut ui, Event::ContextMenu(Some(point)));
                present(&mut ui);
                assert_eq!(ui.root(MAIN).open_popups().len(), 1);
                check_layout(
                    ui.root(MAIN),
                    scale,
                    &format!("{scale} {origin} menu {tenth}"),
                );
                key(&mut ui, VirtualKey::Escape, false);
                present(&mut ui);
            }
        }
    }
}

/// The vertical scroll range of each scroll view, in device pixels.
fn scroll_ranges(node: &Node, scale: f32) -> Vec<f32> {
    let mut ranges = vec![];
    node.visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            ranges.push((scroll.max_offset() as f32 * scale).round());
        }
    });
    ranges
}
