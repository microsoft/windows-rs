use super::*;

struct App {
    texts: Vec<String>,
    text: Rope,
    popup: bool,
    dialog: bool,
    disabled: bool,
    value: f64,
    color: f32,
}

#[derive(Clone)]
enum M {
    Text(usize, String),
    Rows(usize),
    Field(Rope),
    Popup(bool),
    Dialog,
    Disabled,
    Value(f64),
}

impl Component for App {
    type Message = M;

    fn update(&mut self, message: M, _: &mut Context<Self>) {
        match message {
            M::Text(i, text) => {
                let i = i % self.texts.len();
                self.texts[i] = text;
            }
            M::Rows(n) => self.texts = (0..n).map(|i| format!("Row number {i}")).collect(),
            M::Field(text) => self.text = text,
            M::Popup(open) => self.popup = open,
            M::Dialog => self.dialog = !self.dialog,
            M::Disabled => self.disabled = !self.disabled,
            M::Value(value) => (self.value, self.color) = (value, value as f32 / 100.0),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let color = self.color;
        let left = column()
            .spacing(6.0)
            .child(button("Click me").on_click(cx.message(M::Value(30.0))))
            .child(
                popup(
                    button("Open").on_click(cx.message(M::Popup(!self.popup))),
                    surface(column().elevation(16.0))
                        .child(label("In the popup, some text"))
                        .child(button("Popup button")),
                )
                .open(self.popup, cx.callback(M::Popup)),
            )
            .child(
                text_field(self.text.clone())
                    .on_change(cx.callback(M::Field))
                    .width(Length::Fixed(170.0))
                    .height(Length::Fixed(80.0)),
            )
            .child(slider(self.value, 0.0..=100.0).width(Length::Fixed(150.0)))
            .child(raised(row().child(label("A raised card"))).elevation(8.0))
            .child(
                drawing(move |draw| {
                    draw.fill(3.3, 3.0, 40.0 * color, 20.0, Color::Accent);
                    draw.polyline(&[(0.0, 0.0), (30.0, 25.0), (60.5, 2.0)], 2.5, Color::Text);
                    draw.fill_ellipse(80.0, 12.0, 11.3, 9.0, Color::Accent);
                    draw.polygon(&[(90.0, 5.0), (120.0, 9.0), (99.0, 24.5)], Color::Text);
                })
                .width(Length::Fixed(130.0))
                .height(Length::Fixed(28.0)),
            )
            .child(
                crate::canvas::canvas(move |cx| {
                    let brush = cx.create_solid_brush(cx.color(Color::Accent))?;
                    cx.fill_rect(&Rect::new(1.0, 1.0, 10.0 + 60.0 * color, 20.0), &brush);
                    Ok(())
                })
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(24.0)),
            );
        let list = cx
            .list(self.texts.len(), 26.0, |this: &Self, i, _| {
                row()
                    .key(i as u64)
                    .child(label(this.texts[i].clone()))
                    .into()
            })
            .width(Length::Fixed(160.0))
            .height(Length::Fill(1.0));
        let right = column()
            .children(self.texts.iter().take(12).map(|text| label(text.clone())))
            .enabled(!self.disabled)
            .width(Length::Fill(1.0));
        let page = row().spacing(9.3).child(left).child(list).child(right);
        column()
            .child(page)
            .children(self.dialog.then(|| {
                dialog("Are you sure?", label("Something to confirm"))
                    .on_close(cx.message(M::Dialog))
            }))
            .into()
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn app(rows: usize) -> Ui<App> {
    let mut ui = new_ui(App {
        texts: (0..rows).map(|i| format!("Row number {i}")).collect(),
        text: "Some text to edit\nand more".into(),
        popup: false,
        dialog: false,
        disabled: false,
        value: 20.0,
        color: 0.2,
    });
    ui.set_caret_blink(Some(Duration::from_millis(500)), None);
    ui
}

fn draw(device: &GpuDevice, images: &Images, target: &RenderTarget, paint: impl FnOnce(&Surface)) {
    target
        .draw(|session| Direct2D::draw(session, device, images, |surface| paint(surface)))
        .unwrap();
}

fn act(ui: &mut Ui<App>, random: &mut Random, step: i32) -> u64 {
    let point = Vector2::new(random.below(560) as f32, random.below(420) as f32);
    let op = random.below(18);
    match op {
        0..=3 => send(ui, Event::PointerMove(point)),
        4 => send(ui, down(point)),
        5 => send(ui, Event::PointerUp(point)),
        6 | 7 => send(
            ui,
            Event::Wheel {
                point,
                amount: WheelAmount::Lines(random.below(9) as f32 - 4.0),
                notches: 0.0,
                axis: Axis::Vertical,
                ctrl: false,
            },
        ),
        8 => key(ui, VirtualKey::Tab, random.below(2) == 0),
        9 => key(ui, VirtualKey::Down, random.below(2) == 0),
        10 | 11 => send(ui, Event::Char((b'a' + random.below(26) as u8) as char)),
        12 => send(
            ui,
            if random.below(3) == 0 {
                Event::FocusOut
            } else {
                Event::FocusIn
            },
        ),
        13 if random.below(4) == 0 => ui.set_appearance(random.below(2) == 0, None),
        14 => send(ui, Event::Alt(random.below(2) == 0)),
        15 => key(ui, VirtualKey::Escape, false),
        16 => {}
        _ => {
            let message = match random.below(9) {
                0..=2 => M::Text(random.below(20) as usize, format!("Changed {step} text")),
                3 => M::Rows(3 + random.below(50) as usize),
                4 => M::Popup(true),
                5 => M::Dialog,
                6 => M::Disabled,
                _ => M::Value(random.below(100) as f64),
            };
            ui.queue(message);
        }
    }
    op
}

/// A window with random input and changes, drawing only changes, shows the same pixels as a twin
/// that draws every frame whole.
#[test]
fn drawing_only_changes_matches_drawing_everything() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let mut partial = 0;
    for (seed, scale) in [1.0f32, 1.25].into_iter().enumerate() {
        let mut random = Random(0x9e3779b97f4a7c15 + seed as u64);
        let mut twins = Random(random.0);
        let size = Vector2::new(560.0, 420.0);
        let [mut ui, mut twin] = [(); 2].map(|()| {
            let mut ui = app(40);
            ui.resize(MAIN, size);
            ui.set_scale(MAIN, scale);
            ui.set_animate(true);
            ui.set_caption(
                MAIN,
                Caption {
                    top: 0.0,
                    bottom: 32.0,
                    width: 100.0,
                },
            );
            ui.tick(base());
            ui
        });
        let (w, h) = ((size.x * scale) as u32, (size.y * scale) as u32);
        let make = || {
            let dpi = 96.0 * scale;
            device
                .create_render_target_with_dpi(w, h, dpi, dpi)
                .unwrap()
        };
        let (target, reference) = (make(), make());
        for ui in [&mut ui, &mut twin] {
            draw(&device, &images, &target, |surface| ui.paint(MAIN, surface));
            ui.submitted(MAIN);
        }
        let mut screen = target.read_pixels().unwrap();
        let mut now = 0;
        for step in 0..200 {
            let op = act(&mut ui, &mut random, step);
            act(&mut twin, &mut twins, step);
            twins.below(200);
            now += random.below(200);
            for ui in [&mut ui, &mut twin] {
                ui.tick(at(now));
                ui.update();
            }
            draw(&device, &images, &target, |surface| {
                surface.clear(Rgba::from_rgb8(255, 0, 255));
            });
            let mut damage = None;
            draw(&device, &images, &target, |surface| {
                damage = ui.paint_retained(MAIN, surface);
            });
            ui.submitted(MAIN);
            let pixels = target.read_pixels().unwrap();
            partial += damage.is_some() as u32;
            for &[l, t, r, b] in damage.as_deref().unwrap_or(&[[0, 0, w as i32, h as i32]]) {
                for y in t..b {
                    let row = (y as usize * w as usize + l as usize) * 4
                        ..(y as usize * w as usize + r as usize) * 4;
                    screen[row.clone()].copy_from_slice(&pixels[row]);
                }
            }
            draw(&device, &images, &reference, |surface| {
                twin.paint(MAIN, surface);
            });
            twin.submitted(MAIN);
            let expected = reference.read_pixels().unwrap();
            let near = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 1);
            if !near(&screen, &expected) {
                let bad = screen
                    .chunks(4)
                    .zip(expected.chunks(4))
                    .enumerate()
                    .filter(|(_, (a, b))| !near(a, b));
                let bad: Vec<_> = bad
                    .map(|(i, (a, b))| (i as u32 % w, i as u32 / w, a.to_vec(), b.to_vec()))
                    .collect();
                panic!(
                    "scale {scale} step {step} op {op} {damage:?} {} {:?} {:?}",
                    bad.len(),
                    bad[0],
                    bad.last()
                );
            }
        }
    }
    assert!(
        partial > 200,
        "only {partial} frames drew just their changes"
    );
}

/// A window filled by one of two drawings.
struct Swap(bool, [fn(&Draw); 2]);

impl Component for Swap {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.0 = !self.0;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        drawing(self.1[self.0 as usize])
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
    }
}

fn swap(drawings: [fn(&Draw); 2]) -> Ui<Swap> {
    let mut ui = new_ui(Swap(false, drawings));
    ui.resize(MAIN, Vector2::new(800.0, 600.0));
    ui.tick(base());
    ui
}

#[test]
fn rectangles_with_a_negative_size_are_drawn() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(800, 600).unwrap();
    let [normal, inverted]: [fn(&Draw); 2] = [
        |draw| {
            draw.fill(20.0, 60.0, 30.0, 40.0, Color::Accent);
            draw.stroke(80.0, 60.0, 30.0, 40.0, 4.0, Color::Accent);
        },
        |draw| {
            draw.fill(20.0, 100.0, 30.0, -40.0, Color::Accent);
            draw.stroke(110.0, 100.0, -30.0, -40.0, 4.0, Color::Accent);
        },
    ];
    let pixels = [normal, inverted, |_| {}].map(|drawing| {
        let mut ui = swap([drawing; 2]);
        draw(&device, &images, &target, |surface| ui.paint(MAIN, surface));
        target.read_pixels().unwrap()
    });
    assert!(pixels[0] == pixels[1]);
    assert!(pixels[0] != pixels[2]);
}

#[test]
fn sparse_changes_inside_a_viewport_skip_distant_commands() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(256, 256).unwrap();
    let frame = |changed| {
        let bounds = Rect::new(0.0, 0.0, 256.0, 256.0);
        let scene = Scene::new(bounds, 1.0);
        scene.clear(Rgba::from_rgb8(0, 0, 0));
        scene.clip(bounds, &mut || {
            for i in 0..1024 {
                let x = (i % 32 * 8) as f32;
                let y = (i / 32 * 8) as f32;
                let red = if changed && i % 64 == 0 { 255 } else { 0 };
                scene.fill(
                    Rect::from_xywh(x, y, 4.0, 4.0),
                    0.0,
                    Rgba::from_rgb8(red, 0, 0),
                );
            }
        });
        scene
    };
    draw(&device, &images, &target, |surface| {
        let (last, current) = (frame(false), frame(true));
        crate::scene::VISITS.set(0);
        let repairs = current.draw(Some(&last), surface, false).unwrap();
        assert_eq!(repairs.len(), 16);
        // Allow several passes over the grid, but not one per repair.
        let visits = crate::scene::VISITS.get();
        assert!(visits < 4 * 1024, "{visits} command visits");
    });
    let pixels = target.read_pixels().unwrap();
    for y in (0..256).step_by(16) {
        let start = y * 256 * 4;
        assert_eq!(&pixels[start..start + 4], &[0, 0, 255, 255]);
    }
}

#[test]
fn scattered_commands_do_not_force_a_scan_per_repair() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(512, 512).unwrap();
    let frame = |scattered: bool, color| {
        let scene = Scene::new(Rect::new(0.0, 0.0, 512.0, 512.0), 1.0);
        for i in 0..1024 {
            let corner = if scattered { i % 2 } else { i / 512 };
            let x = (corner * 508) as f32;
            scene.fill(
                Rect::from_xywh(x, x, 4.0, 4.0),
                0.0,
                Rgba::from_rgb8(0, 0, 0),
            );
        }
        for i in 0..125 {
            let x = (6 + i * 4) as f32;
            scene.fill(Rect::from_xywh(x, 250.0, 2.0, 2.0), 0.0, color);
        }
        scene
    };
    draw(&device, &images, &target, |surface| {
        for scattered in [false, true] {
            let last = frame(scattered, Rgba::from_rgb8(0, 0, 0));
            let current = frame(scattered, Rgba::from_rgb8(255, 0, 0));
            crate::scene::VISITS.set(0);
            let repairs = current.draw(Some(&last), surface, false);
            let visits = crate::scene::VISITS.get();
            if scattered {
                assert_eq!(visits, 1024 + 125);
                assert!(repairs.is_none());
            } else {
                assert_eq!(repairs.unwrap().len(), 125);
            }
        }
    });
}

#[test]
fn half_the_buffer_stays_partial_at_fractional_scale() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device
        .create_render_target_with_dpi(100, 100, 120.0, 120.0)
        .unwrap();
    let frame = |color| {
        let scene = Scene::new(Rect::new(0.0, 0.0, 80.0, 80.0), 1.25);
        for x in [0.0, 28.0] {
            scene.fill(
                Rect::new(x / 1.25, 0.0, (x + 25.0) / 1.25, 80.0),
                0.0,
                color,
            );
        }
        scene
    };
    draw(&device, &images, &target, |surface| {
        let last = frame(Rgba::from_rgb8(0, 0, 0));
        let current = frame(Rgba::from_rgb8(255, 0, 0));
        let repairs = current.draw(Some(&last), surface, false).unwrap();
        assert_eq!(repairs, [[0, 0, 25, 100], [28, 0, 53, 100]]);
    });
}

#[test]
fn combined_repairs_stop_comparison_above_half_the_window() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(100, 100).unwrap();
    let frame = |width, color| {
        let scene = Scene::new(Rect::new(0.0, 0.0, 100.0, 100.0), 1.0);
        for x in [0.0, 60.0] {
            scene.fill(Rect::from_xywh(x, 0.0, width, 100.0), 0.0, color);
        }
        for i in 0..100 {
            scene.fill(
                Rect::from_xywh(40.0, i as f32, 1.0, 1.0),
                0.0,
                Rgba::TRANSPARENT,
            );
        }
        scene
    };
    draw(&device, &images, &target, |surface| {
        let changed = |width| {
            let last = frame(width, Rgba::from_rgb8(0, 0, 0));
            frame(width, Rgba::from_rgb8(255, 0, 0)).draw(Some(&last), surface, false)
        };
        assert_eq!(changed(25.0).unwrap().len(), 2);
        crate::scene::COMPARES.set(0);
        assert!(changed(26.0).is_none());
        let comparisons = crate::scene::COMPARES.get();
        assert!(comparisons < 100, "{comparisons} comparisons");
    });
}

#[test]
fn distant_changes_leave_the_pixels_between_them_untouched() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(100, 100).unwrap();
    let frame = |color| {
        let scene = Scene::new(Rect::new(0.0, 0.0, 100.0, 100.0), 1.0);
        scene.clear(Rgba::from_rgb8(0, 0, 0));
        for x in [0.0, 18.0, 36.0, 54.0, 72.0, 90.0] {
            let rect = Rect::from_xywh(x, x, 10.0, 10.0);
            // Keep a clip across a replay block boundary.
            scene.clip(rect, &mut || {
                for i in 0..10 {
                    scene.fill(Rect::from_xywh(x, x, 10.0, 1.0 + i as f32), 0.0, color);
                }
            });
        }
        scene
    };
    let red = Rgba::from_rgb8(255, 0, 0);
    let white = Rgba::from_rgb8(255, 255, 255);
    let last = frame(red);
    draw(&device, &images, &target, |surface| {
        surface.clear(red);
        let repairs = frame(white).draw(Some(&last), surface, false).unwrap();
        assert_eq!(repairs.len(), 6);
        for n in 0..6 {
            let x = n * 18;
            assert!(repairs.contains(&[x, x, x + 10, x + 10]));
        }
    });
    let pixels = target.read_pixels().unwrap();
    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 100, i / 100);
        if x / 18 == y / 18 && x % 18 < 10 && y % 18 < 10 {
            assert_eq!(pixel, &[255; 4]);
        } else {
            assert_eq!(pixel, &[0, 0, 255, 255], "({x}, {y})");
        }
    }
}

#[test]
fn repairs_exclude_the_extra_pixel_of_a_rounded_out_window() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device
        .create_render_target_with_dpi(449, 175, 168.0, 168.0)
        .unwrap();
    let frame = |visible, outside| {
        let scene = Scene::new(Rect::new(0.0, 0.0, 449.0 / 1.75, 100.0), 1.75);
        scene.clear(Rgba::from_rgb8(0, 0, 0));
        scene.fill(Rect::from_xywh(4.0, 4.0, 4.0, 4.0), 0.0, visible);
        scene.fill(Rect::from_xywh(257.0, 4.0, 4.0, 4.0), 0.0, outside);
        scene
    };
    let red = Rgba::from_rgb8(255, 0, 0);
    let white = Rgba::from_rgb8(255, 255, 255);
    let last = frame(red, red);
    draw(&device, &images, &target, |surface| {
        let repairs = frame(white, white)
            .draw(Some(&last), surface, false)
            .unwrap();
        assert_eq!(repairs, [[7, 7, 14, 14]]);
        let repairs = frame(red, white).draw(Some(&last), surface, false).unwrap();
        assert!(repairs.is_empty());
    });
}

/// Direct2D keeps the whole of a pixel that a clip's edge rounds to.
#[test]
fn a_fill_past_a_clip_within_its_last_pixel_is_drawn() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(20, 20).unwrap();
    let clip = Rect::new(0.0, 0.0, 10.6, 20.0);
    let fill = Rect::new(10.7, 0.0, 10.9, 20.0);
    let red = Rgba::from_rgb8(255, 0, 0);
    let scene = Scene::new(Rect::new(0.0, 0.0, 20.0, 20.0), 1.0);
    scene.clear(Rgba::from_rgb8(0, 0, 0));
    scene.clip(clip, &mut || scene.fill(fill, 0.0, red));
    draw(&device, &images, &target, |surface| {
        scene.draw(None, surface, false);
    });
    let recorded = target.read_pixels().unwrap();
    draw(&device, &images, &target, |surface| {
        surface.clear(Rgba::from_rgb8(0, 0, 0));
        surface.clip(clip, &mut || surface.fill(fill, 0.0, red));
    });
    let direct = target.read_pixels().unwrap();
    assert_ne!(direct[10 * 4 + 2], 0);
    assert!(recorded == direct);
}

#[test]
fn removing_a_sharp_join_leaves_none_of_it() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(800, 600).unwrap();
    // The cut end of the join is five widths below the corner, and tilted.
    let mut ui = swap([
        |draw| {
            let end = |degrees: f32| {
                let (x, y) = degrees.to_radians().sin_cos();
                (300.0 - 35.0 * x, 40.0 - 35.0 * y)
            };
            draw.polyline(&[end(5.5), (300.0, 40.0), end(5.9)], 40.0, Color::Text);
        },
        |_| {},
    ]);
    draw(&device, &images, &target, |surface| ui.paint(MAIN, surface));
    ui.submitted(MAIN);
    let mut screen = target.read_pixels().unwrap();
    ui.queue(());
    ui.update();
    let mut damage = None;
    draw(&device, &images, &target, |surface| {
        damage = ui.paint_retained(MAIN, surface);
    });
    let pixels = target.read_pixels().unwrap();
    for rect in damage.unwrap() {
        let [l, t, r, b] = rect.map(|edge| edge as usize);
        for y in t..b {
            let row = (y * 800 + l) * 4..(y * 800 + r) * 4;
            screen[row.clone()].copy_from_slice(&pixels[row]);
        }
    }
    assert!(screen.chunks(4).all(|pixel| pixel == &screen[..4]));
}

#[test]
fn identical_pixels_need_no_submission_unless_the_drawing_requests_another_frame() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(800, 600).unwrap();
    let mut ui = swap([|_| {}, |draw| draw.request_frame()]);
    draw(&device, &images, &target, |surface| ui.paint(MAIN, surface));
    ui.submitted(MAIN);
    for animate in [true, false] {
        ui.queue(());
        ui.update();
        draw(&device, &images, &target, |surface| {
            let repairs = ui.paint_retained(MAIN, surface).unwrap();
            assert_eq!(!repairs.is_empty(), animate);
        });
        ui.submitted(MAIN);
    }
}

/// Windows can say that pixels need drawing again though no command changed, such as after a
/// change to font smoothing.
#[test]
fn an_invalidated_window_is_drawn_whole() {
    let device = GpuDevice::new_warp().unwrap();
    let images = Images::default();
    let target = device.create_render_target(800, 600).unwrap();
    let mut ui = swap([|_| {}; 2]);
    draw(&device, &images, &target, |surface| ui.paint(MAIN, surface));
    ui.submitted(MAIN);
    ui.invalidate(MAIN);
    draw(&device, &images, &target, |surface| {
        assert_eq!(ui.paint_retained(MAIN, surface), None);
    });
}
