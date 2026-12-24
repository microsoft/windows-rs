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
