use super::*;
use std::sync::Arc;
use windows_canvas::*;

/// The first declared window.
const MAIN: WindowId = WindowId(0);

mod access;
mod access_keys;
mod canvas;
mod children;
mod contrast;
mod controls;
mod cull;
mod dialog;
mod document;
mod drawing;
mod driver;
mod expand_access;
mod files;
mod find;
mod focus;
mod grid;
#[cfg(feature = "testing")]
mod harness;
mod hover;
mod images;
mod input;
mod labels;
mod layout;
mod list;
mod menu;
mod panel;
mod popup;
mod responsive;
mod rope;
mod scroll;
mod scroll_access;
mod session;
mod table;
mod text;
mod text_access;
mod themes;
mod time;
mod values;
mod window;
mod windows;
mod wrap;

use list::*;
use popup::*;
use scroll::*;
use text::*;
use time::*;

struct Fixture {
    items: Vec<u64>,
    clicks: Vec<u64>,
    disabled: Vec<u64>,
    fill: bool,
}

#[derive(Clone)]
enum Message {
    Click(u64),
    Set(Vec<u64>),
    Disable(Vec<u64>),
}

impl Component for Fixture {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Click(item) => self.clicks.push(item),
            Message::Set(items) => self.items = items,
            Message::Disable(items) => self.disabled = items,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        if self.fill {
            return row()
                .child(label("fixed").width(Length::Fixed(100.0)))
                .child(label("one").width(Length::Fill(1.0)))
                .child(label("two").width(Length::Fill(2.0)))
                .into();
        }

        column()
            .children(self.items.iter().map(|item| {
                button(format!("Item {item}"))
                    .key(*item)
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .enabled(!self.disabled.contains(item))
                    .on_click(cx.message(Message::Click(*item)))
            }))
            .into()
    }
}

fn fixture(items: &[u64]) -> Ui<Fixture> {
    let mut ui = new_ui(Fixture {
        items: items.to_vec(),
        clicks: Vec::new(),
        disabled: Vec::new(),
        fill: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

/// A window core whose clock starts at the returned base and whose waker does nothing.
fn new_ui<C: Component>(component: C) -> Ui<C> {
    Ui::new(TextSystem, component, base(), Waker::noop().clone())
}

/// A fixed clock origin for tests, so timer deadlines are relative to it.
fn base() -> Instant {
    static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *BASE.get_or_init(Instant::now)
}

/// Paints and submits a frame, returning its accessibility snapshot once one was requested.
fn present(ui: &mut Ui<impl Component>) -> Option<(Arc<AccessTree>, Vec<AccessEvent>)> {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| {
            Direct2D::draw(session, &device, &Images::default(), |surface| {
                ui.paint(MAIN, surface);
            })
        })
        .unwrap();
    ui.submitted(MAIN)
}

fn send(ui: &mut Ui<impl Component>, event: Event) {
    for call in ui.event(MAIN, event).calls {
        call();
    }
    ui.update();
}

fn down(point: Vector2) -> Event {
    Event::PointerDown {
        point,
        clicks: 1,
        shift: false,
        drag_distance: Vector2::new(4.0, 4.0),
    }
}

fn click_at(ui: &mut Ui<impl Component>, point: Vector2) {
    send(ui, down(point));
    send(ui, Event::PointerUp(point));
}

fn key(ui: &mut Ui<impl Component>, key: VirtualKey, shift: bool) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl: false,
            alt: false,
        },
    );
    send(ui, Event::KeyUp { key });
}

fn id_of(ui: &Ui<Fixture>, key: u64) -> NodeId {
    ui.root(MAIN)
        .children
        .iter()
        .find(|node| node.key == Some(Key(key)))
        .unwrap()
        .id
}

fn queue(ui: &Ui<Fixture>, message: Message) {
    ui.queue(message);
}

/// Declares a view from a flag that messages set.
struct Static {
    flag: bool,
    view: fn(bool) -> Element,
}

impl Component for Static {
    type Message = bool;

    fn update(&mut self, flag: bool, _: &mut Context<Self>) {
        self.flag = flag;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        (self.view)(self.flag)
    }
}

fn fixed(ui_view: fn(bool) -> Element) -> Ui<Static> {
    let mut ui = new_ui(Static {
        flag: true,
        view: ui_view,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

/// Presents a frame and returns the RGB color of each requested pixel.
fn colors<const N: usize>(ui: &mut Ui<impl Component>, points: [(u32, u32); N]) -> [[u8; 3]; N] {
    let pixels = frame(ui);
    points.map(|(x, y)| pixels[(y * 300 + x) as usize])
}

/// Presents a 300 by 300 frame and returns the RGB color of each pixel, row by row.
fn frame(ui: &mut Ui<impl Component>) -> Vec<[u8; 3]> {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| {
            Direct2D::draw(session, &device, &Images::default(), |surface| {
                ui.paint(MAIN, surface);
            })
        })
        .unwrap();
    ui.submitted(MAIN);
    let pixels = target.read_pixels().unwrap();
    let (pixels, _) = pixels.as_chunks::<4>();
    pixels
        .iter()
        .map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect()
}

fn wheel_at(ui: &mut Ui<impl Component>, point: Vector2, lines: f32) {
    send(
        ui,
        Event::Wheel {
            point,
            amount: WheelAmount::Lines(lines),
            notches: 0.0,
            axis: Axis::Vertical,
            ctrl: false,
        },
    );
    present(ui);
}
