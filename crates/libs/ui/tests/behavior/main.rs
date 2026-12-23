//! Behavior tests through the public [`Harness`]: what a user and assistive technology can do and
//! observe, independent of how the crate implements it. Element bounds and the pixels of the
//! drawn frame are observable, so layout and paint are tested here; mechanism such as text
//! storage, unsubmitted frames, and animation state stays in the crate's own tests.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows_ui::testing::*;
use windows_ui::*;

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
mod expand;
mod find;
mod focus;
mod grid;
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
mod runs;
mod scroll;
mod session;
mod table;
mod text;
mod themes;
mod time;
mod title_bar;
mod window;
mod windows;
mod wrap;

/// A view of buttons and menus that records the messages they send.
struct App {
    view: fn(&mut ViewContext<Self>) -> Element,
    clicks: Vec<u32>,
}

impl Component for App {
    type Message = u32;

    fn update(&mut self, message: u32, _: &mut Context<Self>) {
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(cx)
    }
}

/// Runs `view` in a 300 by 300 window.
fn app(view: fn(&mut ViewContext<App>) -> Element) -> Harness<App> {
    Harness::new(App {
        view,
        clicks: Vec::new(),
    })
    .size(300.0, 300.0)
}

/// The name of the focused element.
#[track_caller]
fn focused<C: Component>(harness: &Harness<C>) -> String {
    harness
        .focused()
        .expect("nothing is focused")
        .name()
        .to_string()
}

/// The open menus, outermost first.
fn menus<C: Component>(harness: &Harness<C>) -> Vec<Found> {
    harness.find_all(&Query::role(Role::Menu))
}

/// The bounds of the innermost open menu.
#[track_caller]
fn top_menu<C: Component>(harness: &Harness<C>) -> Rect {
    menus(harness).last().expect("no menu is open").bounds()
}

/// Shift+F10, which requests a context menu at keyboard focus.
fn shift_f10() -> Shortcut {
    Shortcut::new(VirtualKey::Function(10)).shift()
}

/// The gap between a popup and the element it opens from.
const GAP: f32 = 4.0;

/// A view of one flag, which each message sets.
struct Flag {
    flag: bool,
    view: fn(bool) -> Element,
}

impl Component for Flag {
    type Message = bool;

    fn update(&mut self, flag: bool, _: &mut Context<Self>) {
        self.flag = flag;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        (self.view)(self.flag)
    }
}

/// Runs `view` in a 300 by 300 window with the flag set.
fn flag(view: fn(bool) -> Element) -> Harness<Flag> {
    Harness::new(Flag { flag: true, view }).size(300.0, 300.0)
}

/// A view built by a closure, for views that depend on a test's values.
struct Built(Box<dyn Fn() -> Element>);

impl Component for Built {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        (self.0)()
    }
}

/// Runs the view `build` returns in a 300 by 300 window.
fn built(build: impl Fn() -> Element + 'static) -> Harness<Built> {
    Harness::new(Built(Box::new(build))).size(300.0, 300.0)
}

/// Lays out its one child as a window lays out its content, but measured at one width and placed
/// at a given rectangle, so a test can arrange a child at another width than it measured. It
/// records the size the child asked for.
struct Probe {
    measured: f32,
    arranged: Rect,
    desired: Rc<Cell<Vector2>>,
}

impl Layout for Probe {
    type Child = ();

    fn measure(&mut self, _: f32, children: &mut Measure) -> Vector2 {
        let desired = children.measure(0, self.measured);
        self.desired.set(desired);
        desired
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        children.place(0, self.arranged);
    }
}

/// Lays out the element `build` returns, measured at `measured` and placed at `arranged` at
/// `scale`, and returns the harness and the size the element asked for.
fn probe(
    build: impl Fn() -> Element + 'static,
    measured: f32,
    arranged: Rect,
    scale: f32,
) -> (Harness<Built>, Vector2) {
    let desired = Rc::new(Cell::new(Vector2::zero()));
    let recorded = Rc::clone(&desired);
    let harness = Harness::new(Built(Box::new(move || {
        panel(Probe {
            measured,
            arranged,
            desired: Rc::clone(&recorded),
        })
        .child(build())
        .into()
    })))
    .scale(scale);
    let size = desired.get();
    (harness, size)
}

/// The left, top, width, and height of the one element with `name`.
#[track_caller]
fn edges<C: Component>(harness: &Harness<C>, name: &str) -> (f32, f32, f32, f32) {
    let bounds = harness.find(Query::name(name)).bounds();
    (bounds.left, bounds.top, bounds.width(), bounds.height())
}

/// A stack of a fixed size, named so that tests can find it.
fn sized(name: &str, width: f32, height: f32) -> Stack {
    column()
        .name(name)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
}
