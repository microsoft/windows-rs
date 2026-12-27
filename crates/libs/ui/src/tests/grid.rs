//! Grid checks that read node clip rects from measure and arrange. The rest are in
//! `tests/behavior/grid.rs`.

use super::*;

/// Measures a declaration at `measured` and arranges it in `arranged`, as a window does.
pub(super) fn laid_out(
    element: impl Into<Element>,
    measured: f32,
    arranged: Rect,
    scale: f32,
) -> Node {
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
        changes: Default::default(),
        placement: crate::layout::Placement {
            fit,
            focused: None,
            wrap_widths: None,
            now: base(),
            frame: false,
            animate: false,
        },
        frames: Vec::new(),
        window: Rect::from_xywh(0.0, 0.0, 10000.0, 10000.0),
        popup_area: crate::layout::PopupArea {
            visible: arranged,
            buttons: Rect::default(),
        },
    };
    crate::layout::place_and_fill(&mut node, arranged, &mut realize);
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

#[test]
fn children_clip_to_their_cells() {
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
    assert_eq!(aligned.children[0].clip, None);

    // A child wider than its cell is clipped to the cell.
    for (grid, top) in [(stretched, 0.0), (aligned, 100.0)] {
        let wide = &grid.children[1];
        assert_eq!(wide.clip, Some(Rect::from_xywh(100.0, top, 50.0, 100.0)));
    }
}
