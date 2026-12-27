//! The internal `CanvasContext` on a WARP render target: surface reuse, frame requests, device,
//! scale and size changes, and `EndDraw` and callback errors. The rest are in
//! `tests/behavior/canvas.rs`.

use super::*;
use crate::canvas::{CanvasContext, canvas as native_canvas};
use windows_core::{Error, HRESULT};

struct Scene {
    paint: Rc<dyn Fn(&CanvasContext) -> Result<()>>,
    native: bool,
    width: f32,
    padding: f32,
}

impl Component for Scene {
    type Message = (bool, f32, f32);

    fn update(&mut self, (native, width, padding): Self::Message, _: &mut Context<Self>) {
        self.native = native;
        self.width = width;
        self.padding = padding;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let paint = Rc::clone(&self.paint);
        let image: Element = if self.native {
            native_canvas(move |ctx| paint(ctx))
                .height(Length::Fixed(100.0))
                .width(Length::Fixed(self.width))
                .into()
        } else {
            drawing(|_| {})
                .height(Length::Fixed(100.0))
                .width(Length::Fixed(100.0))
                .into()
        };
        column()
            .padding(self.padding)
            .align(Align::Start)
            .child(image)
            .child(
                drawing(|draw| draw.fill(0.0, 0.0, 100.0, 20.0, Color::rgb(0, 255, 0)))
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(20.0)),
            )
            .into()
    }
}

fn scene(paint: impl Fn(&CanvasContext) -> Result<()> + 'static) -> Ui<Scene> {
    let mut ui = new_ui(Scene {
        paint: Rc::new(paint),
        native: true,
        width: 100.0,
        padding: 50.0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

fn render(ui: &mut Ui<impl Component>, device: &GpuDevice, target: &RenderTarget) -> Result<()> {
    target.draw(|session| {
        Direct2D::draw(session, device, &Images::default(), |surface| {
            ui.paint(MAIN, surface);
        })
    })?;
    ui.submitted(MAIN);
    Ok(())
}

#[test]
fn plots_share_one_cached_surface_and_only_redraw_when_invalidated() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let expected_device = device.clone();
    let plots = Rc::new(Cell::new(1));
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut ui = scene({
        let plots = Rc::clone(&plots);
        let log = Rc::clone(&log);
        move |ctx| {
            assert_eq!(ctx.device().d2d_device(), expected_device.d2d_device());
            log.borrow_mut().push(ctx.surface_changed());
            let brush = ctx.create_solid_brush(ColorF::RED)?;
            // The same element can batch dozens of plots without allocating more surfaces.
            for index in 0..plots.get() {
                let left = (index % 8) as f32 * 12.0;
                let top = (index / 8) as f32 * 12.0;
                ctx.draw_rect(&Rect::from_xywh(left, top, 10.0, 10.0), &brush, 1.0);
            }
            Ok(())
        }
    });
    render(&mut ui, &device, &target).unwrap();
    plots.set(64);
    ui.queue((true, 100.0, 50.0));
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    for _ in 0..60 {
        ui.invalidate(MAIN);
        render(&mut ui, &device, &target).unwrap();
    }
    assert_eq!(*log.borrow(), [true, false]);
    assert!(!ui.animating());
    assert!(ui.deadline().is_none());
}

#[test]
fn a_canvas_cannot_inherit_a_retained_drawings_surface() {
    let mut ui = fixed(|native| {
        let image = if native {
            native_canvas(|ctx| {
                assert!(ctx.surface_changed());
                Ok(())
            })
        } else {
            drawing(|_| {}).viewport(|_| {})
        };
        image
            .width(Length::Fixed(100.))
            .height(Length::Fixed(100.))
            .into()
    });
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    render(&mut ui, &device, &target).unwrap();
    ui.queue(false);
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    let other = GpuDevice::new_warp().unwrap();
    let target = other.create_render_target(300, 300).unwrap();
    render(&mut ui, &other, &target).unwrap();
    ui.queue(true);
    ui.update();
    render(&mut ui, &other, &target).unwrap();
}

#[test]
fn theme_changes_redraw_with_resolved_roles() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut ui = scene({
        let log = Rc::clone(&log);
        move |ctx| {
            log.borrow_mut().push(ctx.color(Color::Text));
            Ok(())
        }
    });
    render(&mut ui, &device, &target).unwrap();
    ui.invalidate(MAIN);
    render(&mut ui, &device, &target).unwrap();
    ui.set_appearance(true, None);
    render(&mut ui, &device, &target).unwrap();
    let rgba = |color: Rgba| ColorF::new(color.r, color.g, color.b, color.a);
    assert_eq!(
        *log.borrow(),
        [rgba(Palette::LIGHT.text), rgba(Palette::DARK.text)]
    );
}

#[test]
fn moving_a_drawing_reuses_local_pixels_and_tracks_reduced_motion() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .padding(20.)
            .child(
                drawing(|draw| {
                    assert_ne!(draw.now(), at(40));
                    draw.fill(10., 0., 20., 20., Color::rgb(255, 0, 0));
                })
                .viewport(|view| {
                    let x = if view.animate() {
                        view.request_frame_at(at(80));
                        if view.now() < at(40) {
                            view.request_frame_at(at(40));
                            0.
                        } else {
                            -20.
                        }
                    } else {
                        0.
                    };
                    view.set_offset(x, 0.);
                })
                .width(Length::Fixed(100.))
                .height(Length::Fixed(30.)),
            )
            .into()
    });
    ui.set_animate(true);
    ui.tick(base());
    render(&mut ui, &device, &target).unwrap();
    let before = target.read_pixels().unwrap();
    assert_eq!(ui.deadline(), Some(at(40)));
    ui.tick(at(40));
    render(&mut ui, &device, &target).unwrap();
    let moved = target.read_pixels().unwrap();
    let pixel = |x: usize| (25 * 300 + x) * 4;
    assert_eq!(&moved[pixel(22)..pixel(23)], &[0, 0, 255, 255]);
    assert_eq!(&moved[pixel(15)..pixel(20)], &before[pixel(15)..pixel(20)]);
    assert_eq!(ui.deadline(), Some(at(80)));
    ui.tick(at(50));
    ui.set_animate(false);
    render(&mut ui, &device, &target).unwrap();
    assert!(before == target.read_pixels().unwrap());
    assert_eq!(ui.deadline(), None);
}

#[test]
fn a_drawing_fills_an_image_larger_than_its_element() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                drawing(|draw| {
                    assert_eq!(draw.width(), 100.0);
                    draw.fill(102.0, 0.0, 48.0, 30.0, Color::rgb(255, 0, 0));
                })
                .viewport(|view| {
                    view.set_size(view.width() + 50.0, view.height());
                    view.set_offset(-42.0, 0.0);
                })
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(30.0)),
            )
            .into()
    });
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(
        &target.read_pixels().unwrap()[80 * 4..81 * 4],
        &[0, 0, 255, 255]
    );
}

#[test]
fn an_empty_viewport_image_can_grow_at_its_deadline() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|_| {
        native_canvas(|ctx| {
            assert!(ctx.surface_changed());
            ctx.clear(ColorF::RED);
            Ok(())
        })
        .viewport(|view| {
            if view.now() < at(42) {
                view.request_frame_at(view.now() + Duration::from_millis(42));
                view.set_size(0., 0.);
            }
        })
        .into()
    });
    ui.tick(base());
    render(&mut ui, &device, &target).unwrap();
    ui.tick(at(20));
    ui.invalidate(MAIN);
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(ui.deadline(), Some(at(42)));
    ui.tick(at(42));
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(&target.read_pixels().unwrap()[..4], &[0, 0, 255, 255]);
}

#[test]
fn a_viewport_moves_without_redrawing_or_delaying_the_image() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                native_canvas(|ctx| {
                    assert_ne!(ctx.now(), at(42));
                    let color = if ctx.now() < at(65) {
                        ctx.request_frame_at(at(65));
                        ColorF::RED
                    } else {
                        ColorF::BLUE
                    };
                    let brush = ctx.create_solid_brush(color)?;
                    ctx.fill_rect(&Rect::from_xywh(102., 0., 48., 30.), &brush);
                    Ok(())
                })
                .viewport(|view| {
                    if view.now() < at(42) {
                        view.request_frame_at(at(42));
                        view.request_frame_at(at(80));
                    }
                    let x = view.now().duration_since(base()).as_millis().min(42) as f32;
                    view.set_size(view.width() + 50., view.height());
                    view.set_offset(-x, 0.);
                })
                .width(Length::Fixed(100.))
                .height(Length::Fixed(30.)),
            )
            .into()
    });
    ui.tick(base());
    render(&mut ui, &device, &target).unwrap();
    let before = target.read_pixels().unwrap();
    assert_eq!(ui.deadline(), Some(at(42)));
    ui.tick(at(20));
    ui.invalidate(MAIN);
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(ui.deadline(), Some(at(42)));
    assert!(before == target.read_pixels().unwrap());
    ui.tick(at(42));
    render(&mut ui, &device, &target).unwrap();
    let moved = target.read_pixels().unwrap();
    assert_eq!(&moved[80 * 4..81 * 4], &[0, 0, 255, 255]);
    let (before, _) = before.as_chunks::<1200>();
    let (moved, _) = moved.as_chunks::<1200>();
    for (a, b) in before.iter().zip(moved) {
        assert_eq!(&a[100 * 4..], &b[100 * 4..]);
    }
    assert_eq!(ui.deadline(), Some(at(65)));
    ui.tick(at(65));
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(
        &target.read_pixels().unwrap()[80 * 4..81 * 4],
        &[255, 0, 0, 255]
    );
    assert_eq!(ui.deadline(), None);
}

#[test]
fn canvases_keep_independent_deadlines_across_earlier_paints() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|_| {
        let plot = |due| {
            native_canvas(move |ctx| {
                if ctx.now() == base() {
                    ctx.request_frame_at(at(80));
                    ctx.request_frame_at(at(due));
                    ctx.request_frame_at(at(90));
                    ctx.clear(ColorF::RED);
                } else {
                    assert_eq!(ctx.now(), at(due));
                    ctx.clear(ColorF::BLUE);
                }
                Ok(())
            })
            .height(Length::Fixed(100.0))
            .width(Length::Fixed(100.0))
        };
        column().child(plot(40)).child(plot(70)).into()
    });
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    for (time, next, colors) in [
        (0, Some(at(40)), [red, red]),
        (20, Some(at(40)), [red, red]),
        (40, Some(at(70)), [blue, red]),
        (70, None, [blue, blue]),
    ] {
        ui.tick(at(time));
        if time == 20 {
            assert!(!ui.needs_frame(MAIN));
            ui.invalidate(MAIN);
        }
        assert!(ui.needs_frame(MAIN));
        render(&mut ui, &device, &target).unwrap();
        assert_eq!(ui.deadline(), next);
        assert!(!ui.animating());
        let pixels = target.read_pixels().unwrap();
        for (y, color) in [50, 150].into_iter().zip(colors) {
            let offset = (y * 300 + 50) * 4;
            assert_eq!(&pixels[offset..offset + 4], &color);
        }
    }
}

#[test]
fn changing_motion_preference_replaces_the_canvas_deadline() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = scene(|ctx| {
        if ctx.animate() {
            ctx.request_frame_at(ctx.now() + Duration::from_millis(40));
        }
        Ok(())
    });
    for (time, animate, next) in [
        (0, true, Some(at(40))),
        (10, false, None),
        (20, true, Some(at(60))),
    ] {
        ui.tick(at(time));
        ui.set_animate(animate);
        render(&mut ui, &device, &target).unwrap();
        assert_eq!(ui.deadline(), next);
    }
}

#[test]
fn animation_reuses_the_surface_and_stops_without_another_request() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut ui = scene({
        let log = Rc::clone(&log);
        move |ctx| {
            let mut log = log.borrow_mut();
            log.push((ctx.now(), ctx.surface_changed()));
            if log.len() < 3 {
                ctx.request_frame();
            }
            Ok(())
        }
    });
    let now = Instant::now();
    for frame in 0..5 {
        ui.tick(now + Duration::from_millis(frame * 16));
        render(&mut ui, &device, &target).unwrap();
    }
    assert_eq!(
        *log.borrow(),
        [
            (now, true),
            (now + Duration::from_millis(16), false),
            (now + Duration::from_millis(32), false),
        ]
    );
    assert!(!ui.animating());
}

#[test]
fn size_scale_device_and_drawing_replacement_rebuild_resources() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut ui = scene({
        let log = Rc::clone(&log);
        move |ctx| {
            assert!(ctx.surface_changed());
            let bitmap = ctx.create_bitmap_target()?;
            assert_eq!(
                (bitmap.width(), bitmap.height()),
                (ctx.width(), ctx.height())
            );
            log.borrow_mut().push((ctx.width(), ctx.scale()));
            Ok(())
        }
    });
    render(&mut ui, &device, &target).unwrap();
    ui.queue((true, 120.0, 50.0));
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    ui.set_scale(MAIN, 1.5);
    render(&mut ui, &device, &target).unwrap();
    let other = GpuDevice::new_warp().unwrap();
    let other_target = other.create_render_target(300, 300).unwrap();
    render(&mut ui, &other, &other_target).unwrap();
    ui.queue((false, 120.0, 50.0));
    ui.update();
    render(&mut ui, &other, &other_target).unwrap();
    ui.queue((true, 120.0, 50.0));
    ui.update();
    render(&mut ui, &other, &other_target).unwrap();
    // A window without area, as when minimized, is not laid out or painted, so the drawing keeps
    // its resources.
    ui.resize(MAIN, Vector2::zero());
    render(&mut ui, &other, &other_target).unwrap();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    render(&mut ui, &other, &other_target).unwrap();
    assert_eq!(
        *log.borrow(),
        [
            (100.0, 1.0),
            (120.0, 1.0),
            (120.0, 1.5),
            (120.0, 1.5),
            (120.0, 1.5),
        ]
    );
}

#[test]
fn moving_the_viewport_at_fractional_scale_keeps_both_callbacks_idle() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device
        .create_render_target_with_dpi(300, 300, 144., 144.)
        .unwrap();
    let mut ui = fixed(|_| {
        column()
            .align(Align::End)
            .child(
                drawing(|draw| {
                    assert_ne!(draw.now(), at(10));
                    if draw.height() > 100. {
                        draw.request_frame_at(at(60));
                    }
                    draw.fill(0., 0., 10., 10., Color::rgb(255, 0, 0));
                })
                .viewport(|view| {
                    assert_ne!(view.now(), at(10));
                    view.set_size(100., 100.);
                    if view.height() > 100. {
                        view.set_offset(0., 10.);
                    }
                })
                .width(Length::Fixed(100. / 1.5))
                .height(Length::Fill(1.0)),
            )
            .into()
    });
    ui.set_scale(MAIN, 1.5);
    for (ms, width, height, y) in [
        (0, 110., 100., 0),
        (10, 111., 100., 0),
        (20, 111., 110., 15),
    ] {
        ui.tick(at(ms));
        ui.resize(MAIN, Vector2::new(width / 1.5, height));
        render(&mut ui, &device, &target).unwrap();
        let offset = (y * 300 + width as usize - 100) * 4;
        assert_eq!(
            &target.read_pixels().unwrap()[offset..offset + 4],
            &[0, 0, 255, 255]
        );
    }
    assert_eq!(ui.deadline(), Some(at(60)));
}

#[test]
fn a_viewport_sized_strip_keeps_its_paint_deadline_when_moved() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device
        .create_render_target_with_dpi(300, 300, 144., 144.)
        .unwrap();
    let mut ui = fixed(|_| {
        column()
            .align(Align::End)
            .justify(Align::End)
            .child(
                native_canvas(|ctx| {
                    assert_eq!((ctx.width(), ctx.height()), (100., 100.));
                    if ctx.now() == base() {
                        ctx.request_frame_at(at(30));
                        ctx.clear(ColorF::RED);
                    } else {
                        assert_eq!(ctx.now(), at(30));
                        assert!(!ctx.surface_changed());
                        ctx.clear(ColorF::BLUE);
                    }
                    Ok(())
                })
                .viewport(|view| {
                    if view.now() == base() {
                        view.request_frame_at(at(10));
                    } else {
                        assert_eq!(view.now(), at(10));
                        view.set_offset(-1., -1.);
                    }
                    view.set_size(view.width() + 1., view.height() + 1.);
                    assert_eq!((view.width(), view.height()), (100., 100.));
                })
                .width(Length::Fixed(100.))
                .height(Length::Fixed(100.)),
            )
            .into()
    });
    ui.set_scale(MAIN, 1.5);
    // Both axes move one pixel. The 101 DIP strip must still round to 152 pixels.
    for (ms, edge, next, color) in [
        (0, 193., Some(at(10)), [0, 0, 255, 255]),
        (10, 194., Some(at(30)), [0, 0, 255, 255]),
        (30, 194., None, [255, 0, 0, 255]),
    ] {
        ui.tick(at(ms));
        if ms < 30 {
            ui.resize(MAIN, Vector2::new(edge / 1.5, edge / 1.5));
        }
        assert!(ui.needs_frame(MAIN));
        render(&mut ui, &device, &target).unwrap();
        assert_eq!(ui.deadline(), next);
        let offset = (50 * 300 + 50) * 4;
        assert_eq!(&target.read_pixels().unwrap()[offset..offset + 4], &color);
    }
}

#[test]
fn translating_a_half_pixel_image_keeps_its_pixel_size() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device
        .create_render_target_with_dpi(300, 300, 144., 144.)
        .unwrap();
    let mut ui = fixed(|_| {
        native_canvas(|ctx| {
            assert_eq!(ctx.now(), base());
            ctx.clear(ColorF::RED);
            Ok(())
        })
        .viewport(|view| {
            let x = if view.now() == base() {
                view.request_frame_at(at(10));
                0.
            } else {
                27.01
            };
            view.set_offset(x, 0.);
            view.set_size(101., 10.);
        })
        .into()
    });
    ui.set_scale(MAIN, 1.5);
    ui.resize(MAIN, Vector2::new(200., 200.));
    for (ms, x) in [(0, 10), (10, 170)] {
        ui.tick(at(ms));
        assert!(ui.needs_frame(MAIN));
        render(&mut ui, &device, &target).unwrap();
        assert_eq!(
            &target.read_pixels().unwrap()[x * 4..x * 4 + 4],
            &[0, 0, 255, 255]
        );
    }
}

#[test]
fn fractional_dip_bounds_keep_exact_pixel_dimensions() {
    let scale = 1.5;
    let device = GpuDevice::new_warp().unwrap();
    let mut target = device.create_render_target(300, 300).unwrap();
    target.set_dpi(144.0, 144.0).unwrap();
    let changed = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&changed);
    let mut ui = new_ui(Scene {
        native: true,
        width: 100.0 / scale,
        padding: 10.0 / scale,
        paint: Rc::new(move |ctx| {
            observed.borrow_mut().push(ctx.surface_changed());
            let bitmap = ctx.create_bitmap_target()?;
            assert_eq!((bitmap.width() * scale).round(), 100.0);
            let red = ctx.create_solid_brush(ColorF::RED)?;
            let blue = ctx.create_solid_brush(ColorF::BLUE)?;
            for x in 0..100 {
                ctx.fill_rect(
                    &Rect::from_xywh(x as f32 / scale, 0.0, 1.0 / scale, 100.0),
                    if x % 2 == 0 { &red } else { &blue },
                );
            }
            Ok(())
        }),
    });
    ui.resize(MAIN, Vector2::new(200.0, 200.0));
    ui.set_scale(MAIN, scale);
    render(&mut ui, &device, &target).unwrap();
    let pixels = target.read_pixels().unwrap();
    for x in 10..110 {
        let offset = (30 * 300 + x) * 4;
        let expected = if x % 2 == 0 {
            [0, 0, 255, 255]
        } else {
            [255, 0, 0, 255]
        };
        assert_eq!(&pixels[offset..offset + 4], &expected, "pixel {x}");
    }
    ui.queue((true, 100.0 / scale, 11.0 / scale));
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(*changed.borrow(), [true, false]);
}

#[test]
fn native_targets_transforms_and_clear_cannot_escape_the_element() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = scene(|ctx| {
        let bitmap = ctx.create_bitmap_target()?;
        ctx.with_target(&bitmap, || ctx.clear(ColorF::RED));
        let shadow = ctx.create_shadow(&bitmap)?;
        ctx.with_transform(&Matrix3x2::translation(5.0, 5.0), || {
            ctx.draw_effect(&shadow);
        });
        ctx.draw_image(&bitmap);
        // Leave this state changed: subsequent UI drawing must not inherit it.
        ctx.set_transform(&Matrix3x2::translation(200.0, 200.0));
        Ok(())
    });
    render(&mut ui, &device, &target).unwrap();
    let pixels = target.read_pixels().unwrap();
    let rgb = |x: usize, y: usize| {
        let offset = (y * 300 + x) * 4;
        [pixels[offset + 2], pixels[offset + 1], pixels[offset]]
    };
    assert_eq!(rgb(75, 75), [255, 0, 0]);
    assert_ne!(rgb(25, 75), [255, 0, 0]);
    assert_ne!(rgb(175, 75), [255, 0, 0]);
    assert_eq!(rgb(152, 75), rgb(175, 75));
    assert_eq!(rgb(75, 160), [0, 255, 0]);
}

#[test]
fn a_canvas_larger_than_the_device_allows_is_not_drawn() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut limit = 0;
    target
        .draw(|session| {
            limit = session.maximum_bitmap_size();
            Ok(())
        })
        .unwrap();
    let painted = Rc::new(Cell::new(0));
    let mut ui = scene({
        let painted = Rc::clone(&painted);
        move |_| {
            painted.set(painted.get() + 1);
            Ok(())
        }
    });
    ui.queue((true, limit as f32 + 1.0, 50.0));
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(painted.get(), 0);
    // The drawing beside it is still drawn.
    let pixels = target.read_pixels().unwrap();
    let offset = (160 * 300 + 75) * 4;
    assert_eq!(&pixels[offset..offset + 3], &[0, 255, 0]);
    ui.queue((true, 100.0, 50.0));
    ui.update();
    render(&mut ui, &device, &target).unwrap();
    assert_eq!(painted.get(), 1);
}

#[test]
fn device_loss_in_any_canvas_takes_precedence_over_other_drawing_errors() {
    const E_FAIL: HRESULT = HRESULT(0x80004005_u32 as i32);
    const E_INVALIDARG: HRESULT = HRESULT(0x80070057_u32 as i32);
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let mut ui = fixed(|lose_device| {
        let failing = |code| {
            native_canvas(move |_| Err(Error::from_hresult(code))).height(Length::Fixed(50.0))
        };
        let mut content = column().child(failing(E_FAIL));
        if lose_device {
            content = content.child(failing(device_lost_error().code()));
        }
        content.child(failing(E_INVALIDARG)).into()
    });
    let error = render(&mut ui, &device, &target).unwrap_err();
    assert_eq!(error.code(), device_lost_error().code());

    ui.queue(false);
    ui.update();
    let error = render(&mut ui, &device, &target).unwrap_err();
    assert_eq!(error.code(), E_FAIL);
}

#[test]
fn callback_and_native_end_draw_errors_fail_the_frame_and_recreate_the_surface() {
    for native_error in [false, true] {
        let device = GpuDevice::new_warp().unwrap();
        let target = device.create_render_target(300, 300).unwrap();
        let foreign = GpuDevice::new_warp().unwrap();
        let foreign_target = foreign.create_render_target(10, 10).unwrap();
        let mut brush = None;
        foreign_target
            .draw(|session| {
                brush = Some(session.create_solid_brush(ColorF::RED)?);
                Ok(())
            })
            .unwrap();
        let brush = brush.unwrap();
        let fail = Rc::new(Cell::new(true));
        let mut ui = scene({
            let fail = Rc::clone(&fail);
            move |ctx| {
                assert!(ctx.surface_changed());
                ctx.clear(ColorF::RED);
                if fail.get() {
                    if native_error {
                        ctx.fill_rect(&Rect::from_xywh(0.0, 0.0, 10.0, 10.0), &brush);
                    } else {
                        return Err(Error::from_hresult(HRESULT(0x80004005_u32 as i32)));
                    }
                }
                Ok(())
            }
        });
        assert!(render(&mut ui, &device, &target).is_err());
        let pixels = target.read_pixels().unwrap();
        let offset = (75 * 300 + 75) * 4;
        assert_ne!(&pixels[offset..offset + 3], &[0, 0, 255]);
        fail.set(false);
        render(&mut ui, &device, &target).unwrap();
    }
}
