use super::*;

#[test]
fn high_contrast_uses_each_fallback_but_keeps_fixed_colors() {
    let mut ui = flag(|_| {
        placed(|draw| {
            draw.fill(0.0, 0.0, 30.0, 30.0, red());
            for (i, fallback) in [Contrast::Text, Contrast::Transparent, Contrast::Highlight]
                .into_iter()
                .enumerate()
            {
                draw.fill(
                    30.0 + i as f32 * 20.0,
                    0.0,
                    20.0,
                    30.0,
                    Color::Adaptive(255, 0, 0, 255, fallback),
                );
            }
        })
    });
    let pixels = |ui: &Harness<_>| {
        let frame = ui.screenshot();
        [60, 90, 110, 130].map(|x| frame.pixel(x, 60))
    };
    assert_eq!(pixels(&ui), [RED; 4]);
    let blue = Rgba::from_rgb8(0, 0, 255);
    let green = Rgba::from_rgb8(0, 255, 0);
    ui.set_appearance(
        true,
        Some(SystemColors {
            window: blue,
            window_text: green,
            highlight: Rgba::from_rgb8(255, 255, 255),
            highlight_text: blue,
            hotlight: green,
            gray_text: green,
        }),
    );
    assert_eq!(pixels(&ui), [RED, GREEN, BLUE, [255; 3]]);
    ui.set_appearance(true, None);
    assert_eq!(pixels(&ui), [RED; 4]);
}

#[test]
fn an_earlier_paint_replaces_a_drawings_deadline() {
    let mut ui = flag(|early| {
        placed(move |draw| {
            let delay = Duration::from_millis(if early { 40 } else { 90 });
            let elapsed = draw.elapsed();
            if elapsed < delay {
                draw.request_frame_at(draw.now() + (delay - elapsed));
            }
            let color = Color::rgb(elapsed.as_millis() as u8, 0, 0);
            draw.fill(0.0, 0.0, draw.width(), draw.height(), color);
        })
    });
    ui.advance(Duration::from_millis(20));
    ui.send(false);
    ui.advance(Duration::from_millis(69));
    assert_eq!(ui.screenshot().pixel(60, 60), [20, 0, 0]);
    ui.advance(Duration::from_millis(1));
    assert_eq!(ui.screenshot().pixel(60, 60), [90, 0, 0]);
}

#[test]
fn named_drawings_are_exposed_as_images_with_values() {
    let harness = flag(|_| {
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
    let exposed: Vec<_> = harness
        .find_all(&Query::matching("an automation id", |found| {
            found.automation_id().is_some()
        }))
        .iter()
        .map(|found| {
            (
                found.automation_id().unwrap().to_string(),
                found.role(),
                found.name().to_string(),
                found.value().map(str::to_string),
            )
        })
        .collect();
    assert_eq!(
        exposed,
        [(
            "chart".to_string(),
            Some(Role::Image),
            "CPU".to_string(),
            Some("42%".to_string())
        )]
    );
}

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

/// The colors of the pixels at `points` in the frame `view` paints.
fn colors<const N: usize>(view: fn(bool) -> Element, points: [(u32, u32); N]) -> [[u8; 3]; N] {
    let screenshot = flag(view).screenshot();
    points.map(|(x, y)| screenshot.pixel(x, y))
}

#[test]
fn drawings_paint_in_local_coordinates_clipped_to_their_bounds() {
    let [outside, corner, inner, far, beyond, edge, hollow] = colors(
        |_| {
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
        },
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
    let [inside, across, bottom, right, line, empty] = colors(
        |_| {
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
        },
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
fn ellipses_use_local_centers_radii_and_clipping() {
    let [center, left, right, outside, above] = colors(
        |_| {
            placed(|draw| {
                draw.fill_ellipse(50.0, 50.0, 70.0, 20.0, red());
                for radius in [-1.0, f32::NAN, f32::INFINITY] {
                    draw.fill_ellipse(50.0, 50.0, radius, 50.0, Color::rgb(0, 255, 0));
                }
            })
        },
        [(100, 100), (55, 100), (145, 100), (45, 100), (100, 75)],
    );
    assert_eq!([center, left, right], [RED; 3]);
    assert_ne!(outside, RED);
    assert_ne!(above, RED);
}
