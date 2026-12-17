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
fn ellipses_use_local_centers_radii_and_clipping() {
    let mut ui = fixed(|_| {
        placed(|draw| {
            draw.fill_ellipse(50.0, 50.0, 70.0, 20.0, red());
            for radius in [-1.0, f32::NAN, f32::INFINITY] {
                draw.fill_ellipse(50.0, 50.0, radius, 50.0, Color::rgb(0, 255, 0));
            }
        })
    });
    let [center, left, right, outside, above] = colors(
        &mut ui,
        [(100, 100), (55, 100), (145, 100), (45, 100), (100, 75)],
    );
    assert_eq!([center, left, right], [RED; 3]);
    assert_ne!(outside, RED);
    assert_ne!(above, RED);
}

#[test]
fn requested_frames_advance_time_without_rebuilding_view_or_layout() {
    struct Animated {
        views: Cell<usize>,
        rows: Rc<Cell<usize>>,
        frames: Rc<RefCell<Vec<Instant>>>,
        running: bool,
    }

    impl Component for Animated {
        type Message = bool;

        fn update(&mut self, running: bool, _: &mut Context<Self>) {
            self.running = running;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            self.views.set(self.views.get() + 1);
            let frames = Rc::clone(&self.frames);
            let running = self.running;
            let rows = Rc::clone(&self.rows);
            column()
                .child(
                    drawing(move |draw| {
                        frames.borrow_mut().push(draw.now());
                        if running {
                            draw.request_frame();
                        }
                    })
                    .height(Length::Fixed(100.0)),
                )
                .child(
                    cx.list(1, 30.0, move |_: &Self, _, _| {
                        rows.set(rows.get() + 1);
                        label("retained").into()
                    })
                    .height(Length::Fill(1.0)),
                )
                .into()
        }
    }

    let frames = Rc::default();
    let rows = Rc::new(Cell::new(0));
    let mut ui = new_ui(Animated {
        views: Cell::new(0),
        rows: Rc::clone(&rows),
        frames: Rc::clone(&frames),
        running: true,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let now = Instant::now();
    ui.tick(now);
    frame(&mut ui);
    let views = ui.component().views.get();
    let built = rows.get();
    assert!(built > 0);
    assert!(ui.animating());
    assert!(ui.deadline().is_some());

    ui.tick(now + Duration::from_millis(16));
    assert!(ui.needs_frame(MAIN));
    frame(&mut ui);
    assert_eq!(*frames.borrow(), [now, now + Duration::from_millis(16)]);
    assert_eq!(ui.component().views.get(), views);
    assert_eq!(rows.get(), built);

    ui.resize(MAIN, Vector2::zero());
    assert!(!ui.animating());
    assert!(ui.deadline().is_none());
    ui.tick(now + Duration::from_millis(32));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    frame(&mut ui);
    assert!(ui.animating());

    ui.queue(false);
    ui.tick(now + Duration::from_millis(48));
    frame(&mut ui);
    assert!(!ui.animating());
    assert!(ui.deadline().is_none());
    ui.tick(now + Duration::from_millis(64));
    assert!(!ui.needs_frame(MAIN));
}

#[test]
fn removed_and_fully_clipped_drawings_stop_requesting_frames() {
    for remove in [false, true] {
        let mut ui = new_ui(Static {
            flag: true,
            view: if remove {
                |shown| {
                    if shown {
                        drawing(|draw| draw.request_frame()).into()
                    } else {
                        label("removed").into()
                    }
                }
            } else {
                |shown| {
                    column()
                        .child(label("spacer").height(Length::Fixed(if shown {
                            0.0
                        } else {
                            300.0
                        })))
                        .child(drawing(|draw| draw.request_frame()).height(Length::Fixed(100.0)))
                        .into()
                }
            },
        });
        ui.resize(MAIN, Vector2::new(300.0, 300.0));
        frame(&mut ui);
        assert!(ui.animating());
        ui.queue(false);
        ui.update();
        frame(&mut ui);
        assert!(!ui.animating());
        assert!(ui.deadline().is_none());
    }
}

#[test]
fn drawings_clipped_inside_a_retained_list_row_stop_requesting_frames() {
    struct List;

    impl Component for List {
        type Message = ();

        fn update(&mut self, _: (), _: &mut Context<Self>) {}

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(label("spacer").height(Length::Fixed(100.0)))
                .child(
                    cx.list(3, 100.0, |_: &Self, index, _| {
                        if index == 0 {
                            column()
                                .child(
                                    drawing(|draw| draw.request_frame())
                                        .height(Length::Fixed(20.0)),
                                )
                                .into()
                        } else {
                            label("row").into()
                        }
                    })
                    .height(Length::Fixed(100.0)),
                )
                .into()
        }
    }

    let mut ui = new_ui(List);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    frame(&mut ui);
    assert!(ui.animating());
    send(
        &mut ui,
        Event::Wheel {
            point: Vector2::new(50.0, 150.0),
            amount: WheelAmount::Lines(-0.5),
            notches: 0.0,
            axis: Axis::Vertical,
            ctrl: false,
        },
    );
    frame(&mut ui);
    assert_eq!(ui.root(MAIN).children[1].children[0].bounds.top, 50.0);
    assert!(!ui.animating());
    assert!(ui.deadline().is_none());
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
    ui.set_appearance(true, None);
    let [dark] = colors(&mut ui, [(100, 100)]);
    let rgb = |color: Rgba| [color.r, color.g, color.b].map(|c| (c * 255.0).round() as u8);
    assert_eq!(light, rgb(Palette::LIGHT.resolve(Color::Text)));
    assert_eq!(dark, rgb(Palette::DARK.resolve(Color::Text)));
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
