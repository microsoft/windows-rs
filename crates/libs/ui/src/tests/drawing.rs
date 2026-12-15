use super::*;

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn red() -> Color {
    Color::rgb(255, 0, 0)
}

/// A 100 by 100 drawing whose top-left corner is at (50, 50).
fn placed(draw: impl Fn(&Draw) + 'static) -> Element {
    column()
        .align(Align::Start)
        .padding(50.0)
        .child(
            drawing(draw)
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(100.0)),
        )
        .into()
}

#[test]
fn drawings_paint_in_local_coordinates_clipped_to_their_bounds() {
    let mut ui = fixed(|_| {
        placed(|draw| {
            assert_eq!((draw.width(), draw.height()), (100.0, 100.0));
            draw.fill(-50.0, -50.0, 400.0, 400.0, red());
            draw.fill(10.0, 10.0, 20.0, 20.0, Color::rgb(0, 0, 255));
            let (right, bottom) = (draw.width(), draw.height());
            draw.fill(
                right - 10.0,
                bottom - 10.0,
                10.0,
                10.0,
                Color::rgb(0, 255, 0),
            );
            draw.stroke(40.0, 40.0, 30.0, 30.0, 4.0, Color::rgb(0, 0, 255));
        })
    });
    let [outside, corner, inner, far, beyond, edge, hollow] = colors(
        &mut ui,
        [
            (45, 45),
            (52, 52),
            (70, 70),
            (145, 145),
            (155, 155),
            (90, 105),
            (105, 105),
        ],
    );
    assert_eq!(
        [corner, inner, far, edge, hollow],
        [RED, BLUE, GREEN, BLUE, RED]
    );
    assert_ne!(outside, RED);
    assert_ne!(beyond, RED);
}

#[test]
fn lines_and_polygons_draw_between_local_points() {
    let mut ui = fixed(|_| {
        placed(|draw| {
            // A triangle over the top-left half, and a bent line along the bottom and right.
            draw.polygon(&[(0.0, 0.0), (80.0, 0.0), (0.0, 80.0)], red());
            draw.polyline(
                &[(10.0, 95.0), (95.0, 95.0), (95.0, 10.0)],
                4.0,
                Color::rgb(0, 0, 255),
            );
            draw.line((90.0, 50.0), (60.0, 50.0), 4.0, Color::rgb(0, 255, 0));
            // Too few points to draw anything.
            draw.polygon(&[(0.0, 0.0), (100.0, 100.0)], Color::rgb(0, 255, 0));
            draw.polyline(&[(50.0, 50.0)], 100.0, Color::rgb(0, 255, 0));
        })
    });
    let [inside, across, bottom, right, line, empty] = colors(
        &mut ui,
        [
            (60, 60),
            (110, 110),
            (100, 145),
            (145, 100),
            (125, 100),
            (100, 125),
        ],
    );
    assert_eq!([inside, bottom, right, line], [RED, BLUE, BLUE, GREEN]);
    assert_ne!(across, RED);
    assert_ne!(empty, GREEN);
}

#[test]
fn drawings_repaint_from_each_view_and_resolve_colors_when_painting() {
    let mut ui = fixed(|flag| {
        placed(move |draw| {
            let color = if flag { red() } else { Color::Text };
            draw.fill(0.0, 0.0, draw.width(), draw.height(), color);
        })
    });
    assert_eq!(colors(&mut ui, [(100, 100)]), [RED]);

    // The view's new callback draws with a theme role, resolved by the palette at paint time.
    ui.queue(false);
    ui.update();
    let [light] = colors(&mut ui, [(100, 100)]);
    ui.set_palette(theme::DARK);
    let [dark] = colors(&mut ui, [(100, 100)]);
    let rgb = |color: Rgba| [color.r, color.g, color.b].map(|c| (c * 255.0).round() as u8);
    assert_eq!(light, rgb(theme::LIGHT.resolve(Color::Text)));
    assert_eq!(dark, rgb(theme::DARK.resolve(Color::Text)));
}

#[test]
fn named_drawings_are_exposed_as_images_with_values() {
    let mut ui = fixed(|_| {
        column()
            .child(
                drawing(|_| {})
                    .name("CPU")
                    .value("42%")
                    .id("chart")
                    .height(Length::Fixed(10.0)),
            )
            .child(drawing(|_| {}).id("plain").height(Length::Fixed(10.0)))
            .into()
    });
    let tree = ui.access(MAIN).unwrap();
    let exposed: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|node| {
            Some((
                node.automation_id?,
                node.role,
                node.name.as_str(),
                node.value.as_deref(),
            ))
        })
        .collect();
    assert_eq!(exposed, [("chart", Some(Role::Image), "CPU", Some("42%"))]);
}
