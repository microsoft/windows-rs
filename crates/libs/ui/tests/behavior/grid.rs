use super::*;

fn square(size: f32) -> Rect {
    Rect::from_xywh(0.0, 0.0, size, size)
}

const LONG: &str =
    "A sentence long enough to wrap onto several lines in a narrow column of a grid.";

/// The size a wrapping label of [`LONG`] asks for at `width`.
fn wrapped(width: f32) -> Vector2 {
    probe(|| label(LONG).wrap().into(), width, square(300.0), 1.0).1
}

/// The edges of the elements named `names`, in order.
fn placed<C: Component>(harness: &Harness<C>, names: &[&str]) -> Vec<(f32, f32, f32, f32)> {
    names.iter().map(|name| edges(harness, name)).collect()
}

const CELLS: [&str; 6] = ["c0", "c1", "c2", "c3", "c4", "c5"];

fn tracks() -> Element {
    grid()
        .columns([
            Length::Fixed(50.0),
            Length::Auto,
            Length::Fill(1.0),
            Length::Fill(2.0),
        ])
        .rows([Length::Auto, Length::Fill(1.0), Length::Fixed(30.0)])
        .spacing(10.0)
        .padding(5.0)
        .cell(0, 0, column().name("c0"))
        .cell(0, 1, sized("c1", 40.0, 20.0))
        .cell(0, 2, column().name("c2"))
        .cell(0, 3, column().name("c3"))
        .cell(1, 0, column().name("c4"))
        .cell(2, 3, column().name("c5"))
        .into()
}

#[test]
fn tracks_size_auto_fixed_and_fill_in_whole_pixels() {
    let (harness, desired) = probe(tracks, 300.0, square(300.0), 1.0);
    // Columns: 50, the 40 the Auto child needs, then 170 shared 1:2 in whole pixels. Rows: the
    // Auto row's 20, the fixed 30, and the Fill row takes the rest of the height.
    assert_eq!(desired, Vector2::new(300.0, 80.0));
    assert_eq!(
        placed(&harness, &CELLS),
        [
            (5.0, 5.0, 50.0, 20.0),
            (65.0, 5.0, 40.0, 20.0),
            (115.0, 5.0, 57.0, 20.0),
            (182.0, 5.0, 113.0, 20.0),
            (5.0, 35.0, 50.0, 220.0),
            (182.0, 265.0, 113.0, 30.0),
        ]
    );

    for scale in [1.25, 1.5, 1.75] {
        let width = 301.0;
        let (harness, _) = probe(tracks, width, square(width), scale);
        for name in CELLS {
            let bounds = harness.find(Query::name(name)).bounds();
            for edge in [bounds.left, bounds.top, bounds.right, bounds.bottom] {
                let pixels = edge * scale;
                assert!((pixels - pixels.round()).abs() < 1e-3, "{scale} {edge}");
            }
        }
        // The Fill columns end at the padding, with no pixel lost to rounding.
        let right = (width - 5.0) * scale;
        assert_eq!(
            (harness.find(Query::name("c3")).bounds().right * scale).round(),
            right.round(),
            "{scale}"
        );
    }
}

#[test]
fn spans_widen_the_last_auto_track_and_cells_add_implicit_tracks() {
    let (harness, desired) = probe(
        || {
            grid()
                .spacing(10.0)
                .cell(0, 0, sized("c0", 40.0, 20.0))
                .cell(1, 1, sized("c1", 30.0, 20.0))
                .cell_span(2, 0, 1, 2, sized("c2", 150.0, 10.0))
                .cell_span(0, 2, 3, 1, sized("c3", 5.0, 100.0))
                .cell_span(0, 3, 0, 0, sized("c4", 5.0, 5.0))
                .into()
        },
        300.0,
        square(300.0),
        1.0,
    );
    // Columns 40, 30 + 70, 5, 5; rows 20, 20, 10 + 30.
    assert_eq!(desired, Vector2::new(180.0, 100.0));
    assert_eq!(
        placed(&harness, &CELLS[..5]),
        [
            (0.0, 0.0, 40.0, 20.0),
            (50.0, 30.0, 30.0, 20.0),
            (0.0, 60.0, 150.0, 10.0),
            (160.0, 0.0, 5.0, 100.0),
            (175.0, 0.0, 5.0, 5.0),
        ]
    );
}

#[test]
fn modal_cells_add_no_tracks() {
    let form = |open: bool| {
        move || {
            let mut form = grid()
                .rows([Length::Auto, Length::Fill(1.0)])
                .spacing(10.0)
                .cell(0, 0, sized("first", 40.0, 20.0))
                .cell(1, 0, column().name("second"));
            if open {
                form = form.cell(2, 1, modal(sized("modal", 10.0, 10.0)));
            }
            form.into()
        }
    };
    let (closed, closed_desired) = probe(form(false), 300.0, square(300.0), 1.0);
    let (open, open_desired) = probe(form(true), 300.0, square(300.0), 1.0);
    assert!(open.try_find(Query::name("modal")).is_some());
    assert_eq!(open_desired, closed_desired);
    assert_eq!(edges(&open, "second"), edges(&closed, "second"));
    assert_eq!(edges(&closed, "second"), (0.0, 30.0, 40.0, 270.0));
}

#[test]
fn auto_columns_fit_their_widest_child_within_the_room_left() {
    let (harness, desired) = probe(
        || {
            grid()
                .columns([Length::Fixed(100.0)])
                .column_spacing(10.0)
                .row_spacing(4.0)
                .cell(0, 1, sized("wide", 60.0, 10.0))
                .cell(1, 1, sized("narrow", 30.0, 10.0))
                .cell(0, 2, label(LONG).wrap())
                .cell_span(2, 0, 2, 1, sized("tall", 10.0, 50.0))
                .into()
        },
        300.0,
        square(300.0),
        1.0,
    );
    let text = harness.find(Query::name(LONG)).bounds();
    // The second column fits its widest child, and the third gets what is left of 300.
    assert_eq!(text.left, 180.0);
    let wrapped_text = wrapped(120.0);
    assert!(text.width() <= 120.0);
    assert_eq!(text.height(), wrapped_text.y);
    // Rows are spaced apart by the row spacing, and a span past the last row adds rows.
    assert_eq!(
        edges(&harness, "tall"),
        (0.0, wrapped_text.y + 18.0, 10.0, 50.0)
    );
    assert_eq!(desired.y, wrapped_text.y + 68.0);

    // A child spanning Auto columns is measured against them and the room left after them, and
    // widens the last of them.
    let (spanned, desired) = probe(
        || {
            grid()
                .column_spacing(10.0)
                .cell(0, 0, sized("first", 20.0, 10.0))
                .cell(0, 1, sized("second", 20.0, 10.0))
                .cell_span(1, 0, 1, 2, label(LONG).wrap())
                .into()
        },
        300.0,
        square(300.0),
        1.0,
    );
    let size = wrapped(300.0);
    assert_eq!(edges(&spanned, LONG), (0.0, 10.0, size.x, size.y));
    assert_eq!(desired.x, size.x);

    // With no width limit, Fill columns fit their content.
    let (_, unbounded) = probe(
        || {
            grid()
                .columns([Length::Fill(1.0), Length::Fill(1.0)])
                .column_spacing(10.0)
                .cell(0, 0, sized("first", 30.0, 10.0))
                .cell(0, 1, sized("second", 50.0, 10.0))
                .into()
        },
        f32::INFINITY,
        square(300.0),
        1.0,
    );
    assert_eq!(unbounded, Vector2::new(90.0, 10.0));
}

fn wrapping() -> Element {
    grid()
        .columns([Length::Fixed(100.0), Length::Fill(1.0)])
        .cell(0, 0, column())
        .cell(0, 1, label(LONG).wrap())
        .cell(1, 0, sized("below", 10.0, 10.0))
        .into()
}

#[test]
fn text_wraps_to_the_width_of_its_column() {
    let (harness, _) = probe(wrapping, 300.0, square(300.0), 1.0);
    let height = wrapped(200.0).y;
    assert!(height > wrapped(f32::INFINITY).y);
    assert_eq!(edges(&harness, LONG), (100.0, 0.0, 200.0, height));
    assert_eq!(edges(&harness, "below").1, height);

    // Arranged narrower than it was measured, the Fill column shares the arranged width and the
    // text wraps to it.
    let (harness, _) = probe(
        wrapping,
        300.0,
        Rect::from_xywh(0.0, 0.0, 200.0, 300.0),
        1.0,
    );
    let height = wrapped(100.0).y;
    assert_eq!(edges(&harness, LONG), (100.0, 0.0, 100.0, height));
    assert_eq!(edges(&harness, "below").1, height);
}

#[test]
fn children_align_in_their_cells() {
    let (harness, _) = probe(
        || {
            let cells = |prefix: &'static str| {
                grid()
                    .columns([Length::Fixed(100.0), Length::Fixed(50.0)])
                    .rows([Length::Fixed(100.0)])
                    .cell(
                        0,
                        0,
                        column()
                            .name(format!("{prefix} narrow"))
                            .width(Length::Fixed(40.0))
                            .min_height(20.0),
                    )
                    .cell(0, 1, sized(&format!("{prefix} wide"), 80.0, 20.0))
            };
            column()
                .child(cells("stretched"))
                .child(cells("aligned").justify(Align::Center).align(Align::End))
                .into()
        },
        300.0,
        square(300.0),
        1.0,
    );
    assert_eq!(edges(&harness, "stretched narrow"), (0.0, 0.0, 40.0, 100.0));
    assert_eq!(edges(&harness, "aligned narrow"), (30.0, 180.0, 40.0, 20.0));
    // A child wider than its cell keeps its size.
    for name in ["stretched wide", "aligned wide"] {
        assert_eq!(edges(&harness, name).2, 80.0, "{name}");
    }
}

#[test]
fn cells_and_spans_past_the_largest_grid_are_clamped_to_it() {
    let (harness, desired) = probe(
        || {
            grid()
                .cell(0, 0, sized("near", 10.0, 10.0))
                .cell(usize::MAX, usize::MAX, sized("far", 10.0, 10.0))
                .cell_span(0, 0, usize::MAX, usize::MAX, sized("wide", 10.0, 10.0))
                .into()
        },
        300.0,
        square(300.0),
        1.0,
    );
    // Empty Auto tracks take no room, so the far cell is next to the first.
    assert_eq!(edges(&harness, "near"), (0.0, 0.0, 10.0, 10.0));
    assert_eq!(edges(&harness, "far"), (10.0, 10.0, 10.0, 10.0));
    assert_eq!(desired, Vector2::new(20.0, 20.0));
}

#[test]
fn focus_follows_declaration_order_and_input_finds_cells() {
    let mut harness = flag(|_| {
        grid()
            .columns([Length::Fixed(100.0), Length::Fixed(100.0)])
            .cell(0, 1, button("Right").id("right"))
            .cell(0, 0, button("Left").id("left"))
            .into()
    });
    // The first Tab stop is the first declared cell, not the leftmost.
    assert!(harness.find(Query::id("right")).is_focused());
    harness.key(VirtualKey::Tab);
    assert!(harness.find(Query::id("left")).is_focused());

    let right = harness.find(Query::id("right")).bounds();
    assert!(right.left <= 150.0 && 150.0 < right.right && right.top <= 10.0 && 10.0 < right.bottom);
    harness.click(Query::id("right"));
    assert!(harness.find(Query::id("right")).is_focused());
}

#[test]
fn disabled_grids_dim_their_text() {
    let mut harness = flag(|enabled| {
        grid()
            .enabled(enabled)
            .cell(0, 0, label("\u{2588}").size(100.0))
            .into()
    });
    let enabled = harness.screenshot().pixel(30, 60);
    harness.send(false);
    let disabled = harness.screenshot().pixel(30, 60);
    assert_ne!(enabled, disabled);
}
