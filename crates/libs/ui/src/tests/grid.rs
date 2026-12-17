use super::*;

/// Measures a declaration at `measured` and arranges it in `arranged`, as a window does.
fn laid_out(element: impl Into<Element>, measured: f32, arranged: Rect, scale: f32) -> Node {
    let text_system = TextSystem;
    let fit = crate::layout::Fit {
        text_system: &text_system,
        window: measured,
        scale,
    };
    let mut ids = Ids::default();
    let mut node = reconcile(None, element.into(), &mut ids, Scope::DEFAULT);
    crate::layout::measure(&mut node, measured, &fit);
    let mut realize = crate::layout::Realize {
        component: &(),
        ids: &mut ids,
        metrics: &Metrics::STANDARD,
        fit,
        built: false,
        origin: Vector2::default(),
        animate: false,
        moving: false,
    };
    crate::layout::arrange(&mut node, arranged, &mut realize);
    node
}

fn square(size: f32) -> Rect {
    Rect::from_xywh(0.0, 0.0, size, size)
}

fn sized(width: f32, height: f32) -> Stack {
    column()
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
}

fn edges(node: &Node) -> (f32, f32, f32, f32) {
    let bounds = node.bounds;
    (bounds.left, bounds.top, bounds.width(), bounds.height())
}

const LONG: &str =
    "A sentence long enough to wrap onto several lines in a narrow column of a grid.";

fn tracks() -> Grid {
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
        .cell(0, 0, column())
        .cell(
            0,
            1,
            column()
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        )
        .cell(0, 2, column())
        .cell(0, 3, column())
        .cell(1, 0, column())
        .cell(2, 3, column())
}

#[test]
fn tracks_size_auto_fixed_and_fill_in_whole_pixels() {
    let grid = laid_out(tracks(), 300.0, square(300.0), 1.0);
    // Columns: 50, the 40 the Auto child needs, then 170 shared 1:2 in whole pixels. Rows: the
    // Auto row's 20, the fixed 30, and the Fill row takes the rest of the height.
    assert_eq!(grid.desired, Vector2::new(300.0, 80.0));
    let placed: Vec<_> = grid.children.iter().map(edges).collect();
    assert_eq!(
        placed,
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
        let grid = laid_out(tracks(), width, square(width), scale);
        for child in &grid.children {
            let bounds = child.bounds;
            for edge in [bounds.left, bounds.top, bounds.right, bounds.bottom] {
                let pixels = edge * scale;
                assert!((pixels - pixels.round()).abs() < 1e-3, "{scale} {edge}");
            }
        }
        // The Fill columns end at the padding, with no pixel lost to rounding.
        let right = (width - 5.0) * scale;
        assert_eq!(
            (grid.children[3].bounds.right * scale).round(),
            right.round(),
            "{scale}"
        );
    }
}

#[test]
fn spans_widen_the_last_auto_track_and_cells_add_implicit_tracks() {
    let grid = laid_out(
        grid()
            .spacing(10.0)
            .cell(0, 0, sized(40.0, 20.0))
            .cell(1, 1, sized(30.0, 20.0))
            .cell_span(2, 0, 1, 2, sized(150.0, 10.0))
            .cell_span(0, 2, 3, 1, sized(5.0, 100.0))
            .cell_span(0, 3, 0, 0, sized(5.0, 5.0)),
        300.0,
        square(300.0),
        1.0,
    );
    // Columns 40, 30 + 70, 5, 5; rows 20, 20, 10 + 30.
    assert_eq!(grid.desired, Vector2::new(180.0, 100.0));
    let placed: Vec<_> = grid.children.iter().map(edges).collect();
    assert_eq!(
        placed,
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
        let mut form = grid()
            .rows([Length::Auto, Length::Fill(1.0)])
            .spacing(10.0)
            .cell(0, 0, sized(40.0, 20.0))
            .cell(1, 0, column());
        if open {
            form = form.cell(2, 1, modal(sized(10.0, 10.0)));
        }
        form
    };
    let closed = laid_out(form(false), 300.0, square(300.0), 1.0);
    let open = laid_out(form(true), 300.0, square(300.0), 1.0);
    assert_eq!(open.desired, closed.desired);
    assert_eq!(edges(&open.children[1]), edges(&closed.children[1]));
    assert_eq!(edges(&closed.children[1]), (0.0, 30.0, 40.0, 270.0));
}

#[test]
fn auto_columns_fit_their_widest_child_within_the_room_left() {
    let placed = laid_out(
        grid()
            .columns([Length::Fixed(100.0)])
            .column_spacing(10.0)
            .row_spacing(4.0)
            .cell(0, 1, sized(60.0, 10.0))
            .cell(1, 1, sized(30.0, 10.0))
            .cell(0, 2, label(LONG).wrap())
            .cell_span(2, 0, 2, 1, sized(10.0, 50.0)),
        300.0,
        square(300.0),
        1.0,
    );
    let [_, _, text, tall] = &placed.children[..] else {
        panic!();
    };
    // The second column fits its widest child, and the third gets what is left of 300.
    assert_eq!(text.bounds.left, 180.0);
    let wrapped_text = wrapped(120.0);
    assert!(text.bounds.width() <= 120.0);
    assert_eq!(text.bounds.height(), wrapped_text.y);
    // Rows are spaced apart by the row spacing, and a span past the last row adds rows.
    assert_eq!(edges(tall), (0.0, wrapped_text.y + 18.0, 10.0, 50.0));
    assert_eq!(placed.desired.y, wrapped_text.y + 68.0);

    // A child spanning Auto columns is measured against them and the room left after them, and
    // widens the last of them.
    let spanned = laid_out(
        grid()
            .column_spacing(10.0)
            .cell(0, 0, sized(20.0, 10.0))
            .cell(0, 1, sized(20.0, 10.0))
            .cell_span(1, 0, 1, 2, label(LONG).wrap()),
        300.0,
        square(300.0),
        1.0,
    );
    let text = &spanned.children[2];
    let size = wrapped(300.0);
    assert_eq!(edges(text), (0.0, 10.0, size.x, size.y));
    assert_eq!(spanned.desired.x, size.x);

    // With no width limit, Fill columns fit their content.
    let unbounded = laid_out(
        grid()
            .columns([Length::Fill(1.0), Length::Fill(1.0)])
            .column_spacing(10.0)
            .cell(0, 0, sized(30.0, 10.0))
            .cell(0, 1, sized(50.0, 10.0)),
        f32::INFINITY,
        square(300.0),
        1.0,
    );
    assert_eq!(unbounded.desired, Vector2::new(90.0, 10.0));
}

fn wrapped(width: f32) -> Vector2 {
    let text_system = TextSystem;
    let fit = crate::layout::Fit {
        text_system: &text_system,
        window: width,
        scale: 1.0,
    };
    let mut node = reconcile(
        None,
        label(LONG).wrap().into(),
        &mut Ids::default(),
        Scope::DEFAULT,
    );
    crate::layout::measure(&mut node, width, &fit)
}

fn wrapping() -> Grid {
    grid()
        .columns([Length::Fixed(100.0), Length::Fill(1.0)])
        .cell(0, 0, column())
        .cell(0, 1, label(LONG).wrap())
        .cell(1, 0, sized(10.0, 10.0))
}

#[test]
fn text_wraps_to_the_width_of_its_column() {
    let grid = laid_out(wrapping(), 300.0, square(300.0), 1.0);
    let text = &grid.children[1];
    let height = wrapped(200.0).y;
    assert!(height > wrapped(f32::INFINITY).y);
    assert_eq!(edges(text), (100.0, 0.0, 200.0, height));
    assert_eq!(grid.children[2].bounds.top, height);

    // Arranged narrower than it was measured, the Fill column shares the arranged width and the
    // text wraps to it.
    let grid = laid_out(
        wrapping(),
        300.0,
        Rect::from_xywh(0.0, 0.0, 200.0, 300.0),
        1.0,
    );
    let height = wrapped(100.0).y;
    assert_eq!(edges(&grid.children[1]), (100.0, 0.0, 100.0, height));
    assert_eq!(grid.children[2].bounds.top, height);
}

#[test]
fn children_align_in_their_cells_and_clip_to_them() {
    let cells = || {
        grid()
            .columns([Length::Fixed(100.0), Length::Fixed(50.0)])
            .rows([Length::Fixed(100.0)])
            .cell(0, 0, column().width(Length::Fixed(40.0)).min_height(20.0))
            .cell(0, 1, sized(80.0, 20.0))
    };
    let column = laid_out(
        column()
            .child(cells())
            .child(cells().justify(Align::Center).align(Align::End)),
        300.0,
        square(300.0),
        1.0,
    );
    let [stretched, aligned] = [&column.children[0], &column.children[1]];

    assert_eq!(edges(&stretched.children[0]), (0.0, 0.0, 40.0, 100.0));
    assert_eq!(edges(&aligned.children[0]), (30.0, 180.0, 40.0, 20.0));
    assert_eq!(aligned.children[0].clip, None);

    // A child wider than its cell keeps its size and is clipped to the cell.
    for (grid, top) in [(stretched, 0.0), (aligned, 100.0)] {
        let wide = &grid.children[1];
        assert_eq!(wide.bounds.width(), 80.0);
        assert_eq!(wide.clip, Some(Rect::from_xywh(100.0, top, 50.0, 100.0)));
    }
}

fn focused(ui: &Ui<Static>) -> Option<&'static str> {
    ui.root(MAIN)
        .find(ui.window(MAIN).input.focused()?)
        .unwrap()
        .tag
}

#[test]
fn focus_follows_declaration_order_and_input_finds_cells() {
    let mut ui = fixed(|_| {
        grid()
            .columns([Length::Fixed(100.0), Length::Fixed(100.0)])
            .cell(0, 1, button("Right").id("right"))
            .cell(0, 0, button("Left").id("left"))
            .into()
    });
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), Some("right"));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), Some("left"));

    click_at(&mut ui, Vector2::new(150.0, 10.0));
    assert_eq!(focused(&ui), Some("right"));
}

#[test]
fn disabled_grids_dim_their_text() {
    let mut ui = fixed(|enabled| {
        grid()
            .enabled(enabled)
            .cell(0, 0, label("\u{2588}").size(100.0))
            .into()
    });
    let [enabled] = colors(&mut ui, [(30, 60)]);
    ui.queue(false);
    ui.update();
    let [disabled] = colors(&mut ui, [(30, 60)]);
    assert_ne!(enabled, disabled);
}
