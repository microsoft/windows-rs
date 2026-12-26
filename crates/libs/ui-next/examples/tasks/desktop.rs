use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows_canvas::{ColorF, DrawingSession, GpuDevice, Rect, RoundedRect, SwapChain, Vector2};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows_text::{
    FontWeight, ParagraphAlignment, TextFormat, TextLayout, Trimming, WordWrapping,
};
use windows_ui_next::*;
use windows_window::{Result, Window};

struct Input {
    inbox: Inbox,
    interrupted: Cell<bool>,
    high: Cell<Option<u16>>,
    wheel: Cell<i32>,
}

impl Input {
    fn new(inbox: Inbox) -> Self {
        Self {
            inbox,
            interrupted: Cell::default(),
            high: Cell::default(),
            wheel: Cell::default(),
        }
    }

    fn post(&self, event: Event) {
        if !self.interrupted.get() && !self.inbox.post(event) {
            self.interrupted.set(true);
        }
    }

    fn deliver<C: Component>(&self, driver: &mut Driver<C>, recover: impl FnOnce() -> (u32, u32)) {
        if self.interrupted.get() {
            // Synchronous callbacks can still exceed the budget inside a single dispatch.
            eprintln!("Day list: input interrupted; check the last edit");
            driver.dispatch(Event::Cancel);
            let (w, h) = recover();
            driver.dispatch(Event::Resize(w, h));
            self.high.set(None);
            self.wheel.set(0);
            self.interrupted.set(false);
        } else {
            driver.drain();
        }
    }
}

pub(super) fn run<C: Component + 'static>(
    component: C,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let labels = Labels::new();
    let mut driver = labels.driver(component);
    let events = Rc::new(Input::new(driver.inbox()));
    let resize = events.clone();
    let input = events.clone();
    let window = Window::new("Day list")
        .client_size(480, 640)
        .on_resize(move |w, h| {
            resize.post(Event::Resize(w as u32, h as u32));
        })
        .on_message(move |hwnd, message, w, l| {
            let send = |event| input.post(event);
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            match message {
                WM_LBUTTONDOWN => unsafe {
                    SetCapture(hwnd);
                    if GetCapture() == hwnd {
                        send(Event::Down(x, y));
                    }
                },
                WM_LBUTTONUP => unsafe {
                    if GetCapture() == hwnd {
                        send(Event::Up(x, y));
                        ReleaseCapture();
                    }
                },
                WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS => {
                    input.high.set(None);
                    send(Event::Cancel);
                    if message == WM_KILLFOCUS {
                        send(Event::Escape);
                    }
                    unsafe {
                        if message != WM_CAPTURECHANGED && GetCapture() == hwnd {
                            ReleaseCapture();
                        }
                    }
                    return None;
                }
                WM_MOUSEWHEEL => {
                    // Keep fractional pixels from high-resolution wheels.
                    let wheel = input.wheel.get() - (w >> 16) as i16 as i32 * PIXELS_PER_NOTCH;
                    let pixels = wheel / WHEEL_DELTA as i32;
                    input.wheel.set(wheel % WHEEL_DELTA as i32);
                    if pixels != 0 {
                        let mut point = windows_sys::Win32::Foundation::POINT { x, y };
                        if unsafe {
                            windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point)
                        } == 0
                        {
                            input.interrupted.set(true);
                        } else {
                            send(Event::Wheel(point.x, point.y, pixels));
                        }
                    }
                }
                WM_KEYDOWN => match w as u16 {
                    VK_TAB => send(Event::Tab {
                        reverse: unsafe { GetKeyState(VK_SHIFT.into()) < 0 },
                    }),
                    VK_RETURN => send(Event::Enter),
                    VK_ESCAPE => send(Event::Escape),
                    VK_BACK => send(Event::Backspace),
                    _ => return None,
                },
                WM_CHAR => {
                    let unit = w as u16;
                    if (0xd800..=0xdbff).contains(&unit) {
                        input.high.set(Some(unit));
                    } else {
                        for ch in char::decode_utf16(input.high.take().into_iter().chain([unit]))
                            .flatten()
                        {
                            if !ch.is_control() {
                                send(Event::Text(ch));
                            }
                        }
                    }
                }
                _ => return None,
            }
            Some(0)
        })
        .create()?;

    let (w, h) = window.client_size();
    events.post(Event::Resize(w as u32, h as u32));
    let mut chain = None;
    pump(|| {
        // Drawing can dispatch more window messages. Leave those for the next frame.
        if window.hwnd().is_null()
            || (events.inbox.is_empty() && !events.interrupted.get() && chain.is_some())
        {
            return Ok(false);
        }
        events.deliver(&mut driver, || {
            unsafe {
                if GetCapture() == window.hwnd() && !window.hwnd().is_null() {
                    ReleaseCapture();
                }
            }
            let (w, h) = window.client_size();
            (w as u32, h as u32)
        });
        let size = driver.size();
        if size.0 == 0 || size.1 == 0 {
            return Ok(!events.inbox.is_empty());
        }
        let result =
            driver.render(|frame| submit(&window, &mut chain, size, frame.paint(), &labels));
        match result {
            Ok(true) => (),
            result => {
                if let Err(error) = result
                    && !windows_canvas::is_device_lost(error.code())
                {
                    return Err(error);
                }
                chain = None;
                return Ok(true);
            }
        }
        Ok(!events.inbox.is_empty())
    })
}

// Leave queued messages in Windows while the driver catches up. A single message
// can produce several events (for example, button up followed by capture loss).
fn pump(
    mut render: impl FnMut() -> Result<bool>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut message = MSG::default();
    loop {
        for _ in 0..64 {
            unsafe {
                if PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if message.message == WM_QUIT {
                    return Ok(());
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if !render()?
            && unsafe {
                MsgWaitForMultipleObjectsEx(
                    0,
                    std::ptr::null(),
                    u32::MAX,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            } == windows_sys::Win32::Foundation::WAIT_FAILED
        {
            return Err(std::io::Error::last_os_error().into());
        }
    }
}

fn submit<'a>(
    window: &Window,
    chain: &mut Option<SwapChain>,
    (width, height): (u32, u32),
    rows: impl Iterator<Item = Paint<'a>>,
    labels: &Labels,
) -> Result<bool> {
    let chain = match chain {
        Some(chain) => {
            if (chain.width(), chain.height()) != (width, height) {
                chain.resize(width, height)?;
            }
            chain
        }
        None => chain
            .insert(GpuDevice::new_or_warp()?.create_swap_chain_for_window(window, width, height)?),
    };
    draw(&chain.begin_draw()?, rows, labels)?;
    chain.present()
}

struct Labels {
    format: TextFormat,
    layouts: RefCell<Vec<(i32, Rc<TextLayout>)>>,
    #[cfg(test)]
    created: Cell<usize>,
    #[cfg(test)]
    requests: Cell<usize>,
}

impl Labels {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            format: TextFormat::new("Segoe UI", 14.0).with_word_wrapping(WordWrapping::Wrap),
            layouts: RefCell::default(),
            #[cfg(test)]
            created: Cell::default(),
            #[cfg(test)]
            requests: Cell::default(),
        })
    }

    fn driver<C: Component>(self: &Rc<Self>, component: C) -> Driver<C> {
        let labels = self.clone();
        Driver::with_label_height(component, move |text, width| {
            (labels.layout(text, width).metrics().height.ceil() as i32).max(28)
        })
    }

    fn layout(&self, text: &str, width: i32) -> Rc<TextLayout> {
        #[cfg(test)]
        self.requests.set(self.requests.get() + 1);
        {
            let mut layouts = self.layouts.borrow_mut();
            if let Some(i) = layouts
                .iter()
                .position(|(w, layout)| *w == width && layout.text() == text)
            {
                let last = layouts.len() - 1;
                layouts[i..].rotate_left(1);
                return layouts[last].1.clone();
            }
        }
        #[cfg(test)]
        self.created.set(self.created.get() + 1);
        let layout = Rc::new(TextLayout::new(text, &self.format, width as f32, f32::MAX));
        // Day list has at most five labels, including the confirmation popup.
        let mut layouts = self.layouts.borrow_mut();
        if layouts.len() == 5 {
            layouts.remove(0);
        }
        layouts.push((width, layout.clone()));
        layout
    }
}

fn draw<'a>(
    session: &DrawingSession<'_>,
    rows: impl Iterator<Item = Paint<'a>>,
    labels: &Labels,
) -> Result<()> {
    const INK: ColorF = ColorF::from_rgb8(23, 46, 55);
    const TEAL: ColorF = ColorF::from_rgb8(0, 107, 97);
    const MUTED: ColorF = ColorF::from_rgb8(77, 102, 109);
    let font = |size, weight| {
        TextFormat::new("Segoe UI", size)
            .with_weight(weight)
            .with_word_wrapping(WordWrapping::NoWrap)
            .with_paragraph_alignment(ParagraphAlignment::Center)
    };
    let heading = font(30.0, FontWeight::BOLD).with_trimming(Trimming::Character);
    let button = font(16.0, FontWeight::SEMI_BOLD).with_trimming(Trimming::Character);
    let field = font(16.0, FontWeight::NORMAL);
    session.clear(ColorF::from_rgb8(242, 247, 246));
    let brush = session.create_solid_brush(INK)?;
    for item in rows {
        let row = match item {
            Paint::Popup { top, width, height } => {
                brush.set_color(ColorF::WHITE);
                session.fill_rect(
                    &Rect::from_xywh(0.0, top as f32, width as f32, height as f32),
                    &brush,
                );
                continue;
            }
            Paint::Row(row) => row,
        };
        let bounds = Rect::from_xywh(
            row.left as f32,
            row.top as f32,
            row.width as f32,
            row.height as f32,
        );
        if bounds.width() <= 0.0 {
            continue;
        }
        let paint = || {
            let mut text = bounds;
            let (format, color) = match row.role {
                Role::Heading => {
                    let bar = Rect::from_xywh(bounds.left, bounds.top + 12.0, 5.0, 30.0);
                    brush.set_color(TEAL);
                    session.fill_rounded_rect(&RoundedRect::uniform(bar, 2.5), &brush);
                    text.left += 16.0;
                    (&heading, INK)
                }
                Role::Label => (&labels.format, MUTED),
                Role::Button | Role::Field => {
                    let shape = RoundedRect::uniform(bounds, 9.0);
                    let fill = match row.role {
                        _ if !row.enabled => ColorF::from_rgb8(222, 231, 230),
                        Role::Field => ColorF::WHITE,
                        _ if row.pressed => ColorF::from_rgb8(0, 67, 64),
                        _ => TEAL,
                    };
                    brush.set_color(fill);
                    session.fill_rounded_rect(&shape, &brush);
                    if row.role == Role::Field || row.focused {
                        brush.set_color(if row.focused {
                            INK
                        } else {
                            ColorF::from_rgb8(159, 180, 178)
                        });
                        session.draw_rounded_rect(
                            &shape,
                            &brush,
                            if row.focused { 3.0 } else { 1.0 },
                        );
                    }
                    text.left += 15.0;
                    text.right -= 15.0;
                    if row.role == Role::Field {
                        (&field, INK)
                    } else {
                        if row.focused && bounds.width() > 8.0 {
                            let inner = Rect::new(
                                bounds.left + 3.0,
                                bounds.top + 3.0,
                                bounds.right - 3.0,
                                bounds.bottom - 3.0,
                            );
                            brush.set_color(ColorF::WHITE);
                            session.draw_rounded_rect(
                                &RoundedRect::uniform(inner, 6.0),
                                &brush,
                                1.5,
                            );
                        }
                        if row.pressed {
                            text = text.offset(0.0, 1.0);
                        }
                        (&button, if row.enabled { ColorF::WHITE } else { MUTED })
                    }
                }
            };
            if text.width() <= 2.0 {
                return;
            }
            brush.set_color(color);
            session.with_clip(&text, || {
                if row.role == Role::Label {
                    let layout = labels.layout(row.text, row.width);
                    session.draw_text_layout(Vector2::new(text.left, text.top), &layout, &brush);
                } else if row.role == Role::Field && row.focused {
                    let layout = TextLayout::new(row.text, format, text.width(), text.height());
                    let width = layout.metrics().width_including_trailing_whitespace;
                    let x = (text.right - width - 2.0).min(text.left);
                    session.draw_text_layout(Vector2::new(x, text.top), &layout, &brush);
                    brush.set_color(TEAL);
                    session.draw_line(
                        Vector2::new(x + width + 1.0, text.top + 11.0),
                        Vector2::new(x + width + 1.0, text.bottom - 11.0),
                        &brush,
                        2.0,
                    );
                } else {
                    session.draw_text(row.text, format, &text, &brush);
                }
            });
        };
        if row.clip.1 == i32::MAX {
            paint();
        } else {
            session.with_clip(
                &Rect::new(
                    bounds.left - 2.0,
                    row.clip.0 as f32,
                    bounds.right + 2.0,
                    row.clip.1 as f32,
                ),
                paint,
            );
        }
    }
    Ok(())
}

#[test]
fn interruption_delivers_the_prefix_cancels_capture_and_resumes_at_current_size() {
    let mut ui = Labels::new().driver(super::Day::example());
    ui.dispatch(Event::Resize(480, 640));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    let y = ui.rows().find(|r| r.text.contains("Pack")).unwrap().top + 10;
    let input = Input::new(ui.inbox());
    input.post(Event::Tab { reverse: false });
    input.post(Event::Text('x'));
    input.post(Event::Down(55, y));
    for _ in 0..254 {
        input.post(Event::Text(' '));
    }
    assert!(input.interrupted.get());
    input.high.set(Some(0xd800));
    input.wheel.set(30);
    input.post(Event::Up(55, y));
    input.deliver(&mut ui, || (320, 600));
    assert_eq!(ui.component().draft.as_str(), "x");
    assert_eq!(ui.size(), (320, 600));
    assert_eq!(input.high.get(), None);
    assert_eq!(input.wheel.get(), 0);
    assert!(!ui.rows().any(|row| row.pressed));
    input.post(Event::Up(55, y));
    input.deliver(&mut ui, || panic!());
    assert_eq!(ui.component().done.len(), 1);
    input.post(Event::Down(55, y));
    input.post(Event::Up(55, y));
    input.deliver(&mut ui, || panic!());
    assert_eq!(ui.component().done.len(), 2);
}

#[test]
fn native_backlog_yields_before_the_inbox_can_fill()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    // Thread messages exercise the pump without a window or desktop input.
    unsafe {
        let mut message = MSG::default();
        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        for _ in 0..1024 {
            assert_ne!(PostMessageW(std::ptr::null_mut(), WM_APP, 0, 0), 0);
        }
        let mut turns = 0;
        pump(|| {
            turns += 1;
            if PeekMessageW(
                &mut message,
                std::ptr::null_mut(),
                WM_APP,
                WM_APP,
                PM_NOREMOVE,
            ) == 0
            {
                PostQuitMessage(0);
            }
            Ok(true)
        })?;
        assert!(turns >= 4, "only {turns} turn(s)");
    }
    Ok(())
}

#[test]
fn fixed_panel_paints_a_slice_of_the_full_button_on_warp() -> Result<()> {
    struct Panel(f32);
    impl Component for Panel {
        type Message = f32;
        fn update(&mut self, height: f32, _: &mut Context<Self>) {
            self.0 = height;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.responsive(|_, _, _| button("Action"))
                .height(Length::Fixed(self.0))
        }
    }
    let target = GpuDevice::new_warp()?.create_render_target(180, 100)?;
    let mut ui = Driver::new(Panel(44.0));
    let labels = Labels::new();
    ui.dispatch(Event::Resize(180, 100));
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let full = target.read_pixels()?;
    ui.update(22.0);
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let clipped = target.read_pixels()?;
    let end = (20 + 22) * 180 * 4;
    assert!(full[..end] == clipped[..end]);
    assert!(clipped[end..].chunks_exact(4).all(|p| p == &full[..4]));
    Ok(())
}

#[test]
fn wrapped_labels_paint_below_the_first_line_on_warp() -> Result<()> {
    struct Page;
    impl Component for Page {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            label("One two three four five six seven eight nine ten eleven twelve")
        }
    }
    let labels = Labels::new();
    let mut ui = labels.driver(Page);
    ui.dispatch(Event::Resize(640, 240));
    let single = ui.rows().next().unwrap().height;
    ui.dispatch(Event::Resize(140, 240));
    let row = ui.rows().next().unwrap();
    assert!(row.height > single * 2);
    let target = GpuDevice::new_warp()?.create_render_target(140, 240)?;
    assert_eq!(labels.created.get(), 2);
    for _ in 0..2 {
        target.draw(|session| draw(session, ui.paint(), &labels))?;
    }
    assert_eq!(labels.requests.get(), 4);
    assert_eq!(labels.created.get(), 2);
    let pixels = target.read_pixels()?;
    let line = |y: i32| (y * 140 * 4) as usize;
    let ink = |a, b| {
        pixels[line(a)..line(b)]
            .chunks_exact(4)
            .any(|p| p != &pixels[..4])
    };
    assert!(ink(row.top, row.top + single));
    assert!(ink(row.top + row.height - single, row.top + row.height));
    assert!(!ink(row.top + row.height, 240));
    Ok(())
}

#[test]
fn changing_one_count_shapes_only_that_label_including_paint() -> Result<()> {
    let labels = Labels::new();
    let mut ui = labels.driver(super::Day::example());
    let target = GpuDevice::new_warp()?.create_render_target(480, 960)?;
    ui.dispatch(Event::Resize(480, 960));
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    assert_eq!(labels.created.get(), 3);
    for id in [1, 3, 4, 5, 6, 7] {
        let before = labels.created.get();
        ui.update(super::Message::Toggle(id));
        target.draw(|session| draw(session, ui.paint(), &labels))?;
        assert_eq!(labels.created.get() - before, 1, "toggling task {id}");
    }
    Ok(())
}

#[test]
fn typing_changes_the_focused_field_on_warp() -> Result<()> {
    let target = GpuDevice::new_warp()?.create_render_target(480, 640)?;
    let labels = Labels::new();
    let mut ui = labels.driver(super::Day::example());
    ui.dispatch(Event::Resize(480, 640));
    ui.dispatch(Event::Tab { reverse: false });
    let field = ui.rows().find(|r| r.focused).unwrap();
    let start = field.top as usize * 480 * 4;
    let end = start + field.height as usize * 480 * 4;
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let before = target.read_pixels()?;
    ui.dispatch(Event::Text('A'));
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let after = target.read_pixels()?;
    assert!(before[start..end] != after[start..end]);
    Ok(())
}

#[test]
fn popup_background_covers_list_pixels_between_actions() -> Result<()> {
    struct Page(bool);
    impl Component for Page {
        type Message = bool;
        fn update(&mut self, open: bool, _: &mut Context<Self>) {
            self.0 = open;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    popup(
                        button("Open"),
                        column().child(button("A")).child(button("B")),
                    )
                    .open(self.0, cx.callback(|open| open)),
                )
                .child(
                    cx.list(10, 40.0, |_, _, _| button("beneath"))
                        .height(Length::Fixed(160.0)),
                )
                .into()
        }
    }
    let mut ui = Driver::new(Page(false));
    ui.dispatch(Event::Resize(240, 260));
    let target = GpuDevice::new_warp()?.create_render_target(240, 260)?;
    let labels = Labels::new();
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let before = target.read_pixels()?;
    ui.update(true);
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let after = target.read_pixels()?;
    let pixel = |x, y| {
        let start = (y * 240usize + x) * 4;
        start..start + 4
    };
    // A ends at 128; B starts at 136. The popup ends at 200.
    assert_ne!(before[pixel(120, 132)], after[pixel(120, 132)]);
    assert_eq!(after[pixel(120, 132)], [255; 4]);
    assert_ne!(after[pixel(120, 145)], [255; 4]);
    assert_eq!(before[pixel(120, 210)], after[pixel(120, 210)]);
    Ok(())
}

#[test]
fn list_paint_is_clipped_at_both_viewport_edges() -> Result<()> {
    struct ListPage;
    impl Component for ListPage {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(20, 40.0, |_, _, _| button("row"))
                .height(Length::Fixed(80.0))
        }
    }

    let mut ui = Driver::new(ListPage);
    ui.dispatch(Event::Resize(180, 120));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Event::Wheel(30, 30, 20));
    let target = GpuDevice::new_warp()?.create_render_target(180, 120)?;
    let labels = Labels::new();
    target.draw(|session| draw(session, std::iter::empty(), &labels))?;
    let blank = target.read_pixels()?;
    target.draw(|session| draw(session, ui.paint(), &labels))?;
    let painted = target.read_pixels()?;
    for y in 0..120 {
        let range = y * 180 * 4..(y + 1) * 180 * 4;
        assert_eq!(
            blank[range.clone()] != painted[range],
            (20..100).contains(&y),
            "line {y}"
        );
    }
    Ok(())
}

#[test]
fn button_focus_and_press_are_visible() -> Result<()> {
    let target = GpuDevice::new_warp()?.create_render_target(180, 60)?;
    let labels = Labels::new();
    let render = |focused, pressed| {
        let row = Row {
            role: Role::Button,
            text: "Add task".into(),
            enabled: true,
            focused,
            pressed,
            left: 8,
            top: 8,
            width: 164,
            height: 44,
            clip: (0, i32::MAX),
        };
        target.draw(|session| draw(session, std::iter::once(Paint::Row(row)), &labels))?;
        target.read_pixels()
    };
    let focused = render(true, false)?;
    assert!(render(false, false)? != focused);
    assert!(render(true, true)? != focused);
    Ok(())
}
