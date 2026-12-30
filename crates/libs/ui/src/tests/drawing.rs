//! Drawing checks on frame requests against view and layout rebuilds, read from `animating`,
//! `deadline`, and `needs_frame`, and on colors resolved under a dark appearance, which the public
//! testing harness does not expose. The rest are in `tests/behavior/drawing.rs`.

use super::*;

const RED: [u8; 3] = [255, 0, 0];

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
fn a_due_request_needs_one_paint_even_if_the_host_skips_it() {
    let mut ui = fixed(|_| {
        placed(|draw| {
            if draw.now() < at(40) {
                draw.request_frame_at(at(40));
            }
        })
    });
    ui.tick(base());
    present(&mut ui);
    assert_eq!(ui.deadline(), Some(at(40)));

    // An undriven Harness window remains declared but does not paint.
    ui.tick(at(40));
    assert!(ui.needs_frame(MAIN));
    assert_eq!(ui.deadline(), None);
    ui.tick(at(100));
    assert!(ui.needs_frame(MAIN));
    present(&mut ui);
    assert!(!ui.needs_frame(MAIN));
    assert_eq!(ui.deadline(), None);
}

#[test]
fn drawing_frames_reuse_the_access_snapshot_until_input_or_layout_changes() {
    let mut ui = fixed(|_| {
        column()
            .child(button("First"))
            .child(button("Second"))
            .child(drawing(|draw| draw.request_frame()).height(Length::Fixed(50.0)))
            .into()
    });
    ui.tick(base());
    send(&mut ui, Event::FocusIn);
    ui.access(MAIN).unwrap();
    let (first, _) = present(&mut ui).unwrap();
    ui.tick(at(16));
    assert!(ui.needs_frame(MAIN));
    assert!(present(&mut ui).is_none());
    assert!(Arc::ptr_eq(&first, &ui.access(MAIN).unwrap()));

    ui.tick(at(32));
    key(&mut ui, VirtualKey::Tab, false);
    let (second, events) = present(&mut ui).unwrap();
    let focus = second.focus.unwrap();
    assert_eq!(second.get(focus).unwrap().name, "Second");
    assert!(events.contains(&AccessEvent::Focus(focus)));

    ui.tick(at(48));
    ui.resize(MAIN, Vector2::new(180.0, 300.0));
    let (resized, _) = present(&mut ui).unwrap();
    assert!(resized.get(focus).unwrap().bounds.right < second.get(focus).unwrap().bounds.right);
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
    assert_eq!(light, rgb(Palette::LIGHT.text));
    assert_eq!(dark, rgb(Palette::DARK.text));
}

/// Direct3D frees a dropped target only when the device is flushed, which offscreen frames never
/// do, so a long test would keep the memory of every frame it draws.
#[test]
fn offscreen_frames_share_a_target() {
    let mut offscreen = Offscreen::new().unwrap();
    let mut draw = |width, height, scale| {
        let size = Vector2::new(width, height);
        offscreen.draw(size, scale, |_| {}).unwrap()
    };
    let first = draw(200.0, 100.0, 1.0);
    assert!(Rc::ptr_eq(&first, &draw(200.0, 100.0, 1.0)));
    // A fraction of a pixel rounds up to the same target.
    assert!(Rc::ptr_eq(&first, &draw(199.25, 99.75, 1.0)));

    // The same pixels at another scale need another DPI.
    let scaled = draw(100.0, 50.0, 2.0);
    assert!(!Rc::ptr_eq(&first, &scaled));
    assert_eq!(scaled.bitmap().width(), 100.0);
    assert_eq!(draw(300.0, 100.0, 2.0).width(), 600);
}
