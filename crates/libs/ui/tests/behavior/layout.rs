use super::*;

const PARAGRAPH: &str =
    "The quick brown fox jumps over the lazy dog and keeps running far beyond the edge";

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
            .child(
                row()
                    .name("row")
                    .child(label("fill").width(Length::Fill(1.0))),
            )
            .child(label("fixed").width(Length::Fixed(50.0)))
            .into()
    }
}

#[test]
fn stacks_stretch_auto_children_across_by_default() {
    let (_, desired) = probe(
        || row().child(label("fill").width(Length::Fill(1.0))).into(),
        300.0,
        Rect::from_xywh(0.0, 0.0, 300.0, 300.0),
        1.0,
    );
    assert!(desired.x < 300.0);
    for align in [None, Some(Align::Stretch), Some(Align::Start)] {
        let harness = Harness::new(Nested { align }).size(300.0, 300.0);
        let width = if align == Some(Align::Start) {
            desired.x
        } else {
            300.0
        };
        assert_eq!(edges(&harness, "row").2, width, "{align:?}");
        assert_eq!(edges(&harness, "fill").2, width, "{align:?}");
        assert_eq!(edges(&harness, "fixed").2, 50.0, "{align:?}");
    }
}

#[test]
fn stacks_justify_pad_and_keep_min_sizes() {
    let mut harness = flag(|fill| {
        let inner = label("x").id("inner").min_width(50.0).min_height(20.0);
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
                    .name("padded")
                    .padding_xy(10.0, 5.0)
                    .child(label("x").id("padded x").min_width(50.0).min_height(20.0)),
            )
            .child(
                row()
                    .name("spaced")
                    .spacing(8.0)
                    .child(column().name("first").width(Length::Fixed(30.0)))
                    .child(column().name("second").width(Length::Fixed(30.0))),
            )
            .into()
    });

    harness.send(false);
    let inner = harness.find(Query::id("inner")).bounds();
    assert_eq!(
        (inner.left, inner.top, inner.width(), inner.height()),
        (75.0, 75.0, 50.0, 20.0)
    );
    // The column places its children at the size they asked for.
    let padded = harness.find(Query::name("padded")).bounds();
    assert_eq!((padded.width(), padded.height()), (70.0, 30.0));
    assert_eq!(edges(&harness, "spaced").2, 68.0);
    let (first, second) = (edges(&harness, "first"), edges(&harness, "second"));
    assert_eq!(second.0 - (first.0 + first.2), 8.0);

    // Justification only places children that do not fill the stack.
    harness.send(true);
    assert_eq!(harness.find(Query::id("inner")).bounds().left, 10.0);
}

#[test]
fn lists_tables_drawings_and_responsive_panels_share_the_remaining_space() {
    fn content(cx: &ViewContext<App>, stack: Stack) -> Element {
        let list = || cx.list(1, 20.0, |_, _, _| label("Item").into());
        let columns = TableColumns::new([table_column("Column", ColumnWidth::Fill(1.0))]);
        stack
            .align(Align::Center)
            .child(sized("fixed", 60.0, 60.0))
            .child(list().name("list"))
            .child(table(&columns, list()).name("table"))
            .child(drawing(|_| {}).name("drawing"))
            .child(cx.responsive(|_, _, _| label("responsive").into()))
            .into()
    }

    let across = app(|cx| content(cx, row()));
    let down = app(|cx| content(cx, column()));
    for (index, name) in ["list", "table", "drawing", "responsive"]
        .into_iter()
        .enumerate()
    {
        let offset = 60.0 * (index + 1) as f32;
        assert_eq!(edges(&across, name), (offset, 0.0, 60.0, 300.0), "{name}");
        assert_eq!(edges(&down, name), (0.0, offset, 300.0, 60.0), "{name}");
    }
}

#[test]
fn explicit_sizes_override_fill_one_axis_at_a_time() {
    let ui = app(|cx| {
        let columns = TableColumns::new([table_column("Column", ColumnWidth::Fill(1.0))]);
        let list = cx
            .list(0, 20.0, |_, _, _| unreachable!())
            .width(Length::Fixed(180.0))
            .height(Length::Fixed(120.0));
        column()
            .align(Align::Start)
            .child(
                table(&columns, list)
                    .name("table")
                    .height(Length::Fixed(90.0)),
            )
            .child(drawing(|_| {}).name("drawing").height(Length::Fill(2.0)))
            .child(
                cx.responsive(|_, _, _| label("responsive").into())
                    .width(Length::Auto)
                    .min_width(80.0),
            )
            .into()
    });
    assert_eq!(edges(&ui, "table"), (0.0, 0.0, 180.0, 90.0));
    assert_eq!(edges(&ui, "drawing"), (0.0, 90.0, 300.0, 140.0));
    assert_eq!(edges(&ui, "responsive"), (0.0, 230.0, 80.0, 70.0));
}

#[test]
fn a_fill_child_takes_the_space_left_after_fixed_children_and_spacing() {
    let harness = built(|| {
        row()
            .spacing(10.0)
            .child(sized("first", 30.0, 10.0))
            .child(column().name("fill").width(Length::Fill(1.0)))
            .child(sized("last", 40.0, 10.0))
            .into()
    });
    // The row fills the 300 DIP window.
    assert_eq!(edges(&harness, "fill").2, 210.0);
    let last = edges(&harness, "last");
    assert_eq!(last.0 + last.2, 300.0);
}

#[test]
fn a_stretched_child_keeps_its_maximum_width_unless_its_minimum_is_wider() {
    let mut harness = flag(|wider_minimum| {
        let minimum = if wider_minimum { 150.0 } else { 0.0 };
        column()
            .child(
                column()
                    .name("stretched")
                    .max_width(100.0)
                    .min_width(minimum),
            )
            .into()
    });
    for (wider_minimum, width) in [(false, 100.0), (true, 150.0)] {
        harness.send(wider_minimum);
        assert_eq!(edges(&harness, "stretched").2, width, "{wider_minimum}");
    }
}

/// The view of the crate's rounding test: a label after a spacer, a column of exact heights,
/// and a row of two `Fill` labels.
fn rounding(_: bool) -> Element {
    column()
        .child(
            row()
                .child(column().width(Length::Fixed(10.0)))
                .child(label("Ellipsis").ellipsis()),
        )
        .child(
            column()
                .name("exact")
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

#[test]
fn layout_rounds_to_device_pixels_without_gaining_or_losing_one() {
    const SCALE: f32 = 1.25;
    let harness = flag(rounding).scale(SCALE).size(301.0, 300.0);
    // Exact sizes do not gain a pixel from rounding error: 1 + 6 pixels sum to 7.0000005.
    assert_eq!((edges(&harness, "exact").3 * SCALE).round(), 7.0);
    // Fill shares meet without a gap.
    let left = harness.find(Query::name("left")).bounds();
    let right = harness.find(Query::name("right")).bounds();
    assert_eq!(left.right, right.left);
}

fn columns(_: bool) -> Element {
    let paragraph = |name: &str| {
        column()
            .name(name)
            .width(Length::Fill(1.0))
            .padding(0.6)
            .child(column().padding(0.7).child(label(PARAGRAPH).wrap()))
    };
    row()
        .align(Align::Start)
        .padding(0.3)
        .spacing(2.45)
        .child(paragraph("p0"))
        .child(paragraph("p1"))
        .child(paragraph("p2"))
        .child(
            scroll_view(
                column()
                    .width(Length::Fixed(120.3))
                    .child(label(PARAGRAPH).wrap()),
            )
            .width(Length::Fill(1.0)),
        )
        .child(
            scroll_view(column().min_width(120.3).child(label(PARAGRAPH).wrap()))
                .width(Length::Fill(1.0)),
        )
        .into()
}

#[test]
fn spacing_between_fill_children_is_whole_pixels() {
    for scale in [1.0, 1.25, 1.75] {
        let mut harness = flag(columns).scale(scale);
        // The host reports sizes in whole device pixels.
        for pixels in (300..700).step_by(7) {
            harness = harness.size(pixels as f32 / scale, 400.0);
            let gap = |left: &str, right: &str| {
                let (left, right) = (edges(&harness, left), edges(&harness, right));
                ((right.0 - (left.0 + left.2)) * scale).round()
            };
            assert_eq!(gap("p0", "p1"), gap("p1", "p2"), "{scale} {pixels}");
        }
    }
}

const CENTER_SCALE: f32 = 1.25;
const CENTER_PIXELS: f32 = 52.0;

#[test]
fn centering_keeps_whole_pixel_widths() {
    for pixels in 1..CENTER_PIXELS as u32 {
        let harness = built(move || {
            let inner = Length::Fixed(CENTER_PIXELS / CENTER_SCALE);
            let child = |name: &str| {
                column()
                    .name(name)
                    .width(Length::Fixed(pixels as f32 / CENTER_SCALE))
            };
            column()
                .align(Align::Start)
                .child(
                    row()
                        .width(inner)
                        .justify(Align::Center)
                        .child(child("justified")),
                )
                .child(
                    column()
                        .width(inner)
                        .align(Align::Center)
                        .child(child("aligned")),
                )
                .into()
        })
        .scale(CENTER_SCALE)
        .size(200.0, 200.0);
        // An odd number of free pixels puts both edges on a half pixel, where rounding error
        // could move them in opposite directions.
        for name in ["justified", "aligned"] {
            let width = edges(&harness, name).2 * CENTER_SCALE;
            assert_eq!(width.round(), pixels as f32, "{name} {pixels}");
        }
    }
}

struct Overflow {
    clicks: u32,
}

impl Component for Overflow {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.clicks += 1;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(
                row().height(Length::Fixed(40.0)).child(
                    column()
                        .name("tall")
                        .width(Length::Fixed(100.0))
                        .height(Length::Fixed(80.0))
                        .justify(Align::End)
                        .on_click(cx.message(()))
                        .child(label("below")),
                ),
            )
            .into()
    }
}

#[test]
fn explicit_sizes_keep_their_size_in_a_smaller_slot() {
    let mut harness = Harness::new(Overflow { clicks: 0 }).size(300.0, 300.0);
    assert_eq!(edges(&harness, "tall").3, 80.0);
    harness.click(Query::name("tall"));
    assert_eq!(harness.component().clicks, 1);
}

#[test]
fn fill_children_keep_their_minimum_and_the_rest_share_what_remains() {
    let mut harness = flag(|vertical| {
        let fill = |name: &str, weight, min: f32| {
            let child = row()
                .name(name)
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
                    .child(fill("a", 2.0, 0.0))
                    .child(fill("b", 1.0, 50.0))
                    .child(fill("c", 1.0, 0.0)),
            )
            .into()
    });
    for vertical in [false, true] {
        harness.send(vertical);
        let length = |name: &str| {
            let (_, _, width, height) = edges(&harness, name);
            if vertical { height } else { width }
        };
        // Weights alone would give 60, 30, and 30 of the 120 left; the second keeps 50, and the
        // others share the remaining 70 by weight.
        assert_eq!(
            (length("a"), length("b"), length("c")),
            (47.0, 50.0, 23.0),
            "{vertical}"
        );
    }
}
