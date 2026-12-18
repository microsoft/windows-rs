//! Behavior tests through the public [`Harness`]: what a user and assistive technology can do and
//! observe, independent of how the crate implements it. Mechanism such as layout numbers, text
//! storage, and paint stays in the crate's own tests.

use std::time::Duration;
use windows_ui::testing::*;
use windows_ui::*;

mod focus;
mod harness;
mod hover;
mod input;
mod menu;
mod popup;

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
