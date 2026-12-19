//! A headless harness for testing components through the input and accessibility a user and
//! assistive technology have, without a native window.
//!
//! A [`Harness`] runs a component in a window painted offscreen with WARP. It finds elements in
//! the accessibility snapshot of the last frame, as assistive technology sees them, and drives
//! them with pointer and keyboard input hit-tested against that frame. After every action it
//! delivers messages, settles focus requests, and paints a frame, so what a test reads is what
//! would be on screen. Time is virtual: timers and tooltips move only with
//! [`advance`](Harness::advance).
//!
//! ```no_run
//! use windows_ui::testing::*;
//! use windows_ui::*;
//!
//! struct Counter(u32);
//!
//! impl Component for Counter {
//!     type Message = ();
//!
//!     fn update(&mut self, _: (), _: &mut Context<Self>) {
//!         self.0 += 1;
//!     }
//!
//!     fn view(&self, cx: &mut ViewContext<Self>) -> Element {
//!         column()
//!             .child(label(format!("Count: {}", self.0)).id("count"))
//!             .child(button("Add").on_click(cx.message(())))
//!             .into()
//!     }
//! }
//!
//! let mut harness = Harness::new(Counter(0));
//! harness.click(Query::name("Add"));
//! assert_eq!(harness.find(Query::id("count")).name(), "Count: 1");
//! ```
//!
//! One window is driven at a time: the first declared, or the one chosen with
//! [`window`](Harness::window) or activated with [`Context::activate`] until it closes. Clipboard
//! contents stay inside the harness, and file dialogs are not shown: each ends as if the user
//! cancelled it. There is no IME.
//!
//! Each turn follows the host's order: deliver messages, run due tasks, resolve focus and text
//! requests, paint, and submit the frame, until nothing is pending. A settle that never goes idle
//! panics after 1000 turns. Animations are not awaited, since a drawing that
//! [requests frames](crate::Draw::request_frame) never stops; use [`advance`](Harness::advance).

use super::*;
use crate::driver::Input;
use std::cell::Ref;
use std::convert::Infallible;
use std::fmt;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::task::Wake;

/// The window size a harness starts with, in device-independent pixels.
const SIZE: Vector2 = Vector2 { x: 800.0, y: 600.0 };

/// How many turns settling may take before the component is assumed never to settle.
const TURNS: usize = 1000;

/// Runs a component headlessly for tests. See the [module](self) documentation.
pub struct Harness<C: Component> {
    shell: Rc<Shell<C, Headless>>,
    /// The key of the window to drive, or `None` for the first.
    target: Option<WindowId>,
    size: Vector2,
    scale: f32,
    wake: Arc<Signal>,
    /// Where the pointer was last moved, so a move is sent only when it changes.
    pointer: Option<Vector2>,
}

impl<C: Component> Harness<C> {
    /// Starts a component in an 800 by 600 window with the light theme, animations off, and a
    /// steady caret, and paints its first frame.
    pub fn new(component: C) -> Self {
        let wake = Arc::new(Signal::default());
        let now = Instant::now();
        let ui = Ui::new(TextSystem, component, now, Waker::from(Arc::clone(&wake)));
        let platform = Headless {
            now,
            offscreen: Offscreen::new().unwrap(),
            driven: None,
            tree: Arc::default(),
            activated: None,
        };
        let app = Application {
            title: String::new(),
            width: SIZE.x,
            height: SIZE.y,
            placement: None,
        };
        let mut harness = Self {
            shell: Rc::new(Shell::new(ui, platform, app)),
            target: None,
            size: SIZE,
            scale: 1.0,
            wake,
            pointer: None,
        };
        harness.settle();
        harness
    }

    /// Resizes the window, in device-independent pixels.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Vector2::new(width, height);
        let size = self.size;
        self.step(|driver| {
            if let Some(id) = driver.platform.driven {
                driver.ui.resize(id, size);
            }
        });
        self.settle();
        self
    }

    /// Turns animation on or off, as the host does when the system setting changes. Animations
    /// follow the clock that [`advance`](Self::advance) moves; they are off by default, so
    /// everything is placed at once.
    pub fn set_animate(&mut self, on: bool) {
        self.step(|driver| driver.ui.set_animate(on));
        self.settle();
    }

    /// Sets the device pixels per device-independent pixel, such as 1.5 for 144 DPI.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self.step(|driver| {
            if let Some(id) = driver.platform.driven {
                driver.ui.set_scale(id, scale);
            }
        });
        self.settle();
        self
    }

    /// Drives the window declared with `key` from now on, as if the user activated it: the
    /// window driven before loses focus and the pointer, and this one gets focus. Queries and
    /// input then apply to it until the application activates another window, which the harness
    /// then drives, or the view stops declaring it, when the harness drives the first declared
    /// window. A window declared again with the same key is a new window.
    ///
    /// # Panics
    ///
    /// If the view declares no window with `key`.
    #[track_caller]
    pub fn window(&mut self, key: impl Into<Key>) {
        let key = key.into();
        let id = self.step(|driver| driver.ui.window_with_key(key));
        assert!(id.is_some(), "the view declares no window with {key:?}");
        self.target = id;
        self.settle();
    }

    /// The component's state.
    pub fn component(&self) -> Ref<'_, C> {
        Ref::map(self.shell.driver.borrow(), |driver| driver.ui.component())
    }

    /// Delivers a message to the component, as a task or callback would.
    #[track_caller]
    pub fn send(&mut self, message: C::Message) {
        self.step(|driver| driver.ui.queue(message));
        self.settle();
    }

    /// The one element the query matches.
    ///
    /// # Panics
    ///
    /// If no element or more than one matches. The message lists the window's elements.
    #[track_caller]
    pub fn find(&self, query: impl Into<Query>) -> Found {
        let query = query.into();
        let mut found = self.find_all(&query).into_iter();
        match (found.next(), found.next()) {
            (Some(element), None) => element,
            (None, _) => panic!(
                "no element matches {query}; the window has:\n{}",
                self.dump()
            ),
            (Some(_), Some(_)) => {
                panic!(
                    "more than one element matches {query}; the window has:\n{}",
                    self.dump()
                )
            }
        }
    }

    /// The one element the query matches, or `None` if none does.
    ///
    /// # Panics
    ///
    /// If more than one matches.
    #[track_caller]
    pub fn try_find(&self, query: impl Into<Query>) -> Option<Found> {
        let query = query.into();
        let mut found = self.find_all(&query).into_iter();
        let first = found.next();
        assert!(
            found.next().is_none(),
            "more than one element matches {query}; the window has:\n{}",
            self.dump()
        );
        first
    }

    /// The elements the query matches, in tree order.
    pub fn find_all(&self, query: &Query) -> Vec<Found> {
        let tree = self.tree();
        (1..tree.nodes.len())
            .filter(|&index| (query.test)(&tree, index))
            .map(|index| Found::new(&tree.nodes[index], tree.focus))
            .collect()
    }

    /// The focused element, if any.
    pub fn focused(&self) -> Option<Found> {
        self.elements().find(|element| element.focused)
    }

    fn elements(&self) -> impl Iterator<Item = Found> {
        let tree = self.tree();
        (1..tree.nodes.len()).map(move |index| Found::new(&tree.nodes[index], tree.focus))
    }

    /// The accessibility snapshot of the driven window's last frame.
    fn tree(&self) -> Arc<AccessTree> {
        Arc::clone(&self.shell.driver.borrow().platform.tree)
    }

    /// The window's elements, one per line, indented by depth.
    fn dump(&self) -> String {
        let mut text = String::new();
        let tree = self.tree();
        let nodes = &tree.nodes;
        for (index, node) in nodes.iter().enumerate().skip(1) {
            let mut depth = 0;
            let mut parent = node.parent;
            while let Some(p) = parent.filter(|&p| p != 0) {
                depth += 1;
                parent = nodes[p].parent;
            }
            let element = Found::new(&nodes[index], tree.focus);
            text += &format!("{}{element:?}\n", "  ".repeat(depth));
        }
        text
    }

    /// Moves the pointer over the center of the element's visible part.
    #[track_caller]
    pub fn hover(&mut self, query: impl Into<Query>) {
        let point = self.point(query.into());
        self.move_to(point);
    }

    /// Clicks the element with the primary button: the center of its visible part, or, when
    /// another element is over the center, as for a card partly under the next one, the point
    /// nearest the center that a press reaches.
    ///
    /// # Panics
    ///
    /// If no press would reach the element, as when an open popup, a modal dialog, or another
    /// element is over all of it. Use [`covered_by`](Self::covered_by) to check that something
    /// blocks it, and [`click_over`](Self::click_over) to click there anyway.
    #[track_caller]
    pub fn click(&mut self, query: impl Into<Query>) {
        let point = self.press_point(query.into());
        self.press(point, 1);
    }

    /// Clicks over the center of the element's visible part, whatever is there, as a user clicks
    /// where they see it. A click outside an open popup closes the popup rather than reaching
    /// the element, so this tests light dismiss and presses that only an upper layer takes.
    #[track_caller]
    pub fn click_over(&mut self, query: impl Into<Query>) {
        let point = self.point(query.into());
        self.press(point, 1);
    }

    /// Clicks the element twice in quick succession.
    ///
    /// # Panics
    ///
    /// As for [`click`](Self::click).
    #[track_caller]
    pub fn double_click(&mut self, query: impl Into<Query>) {
        let point = self.press_point(query.into());
        self.press(point, 1);
        self.press(point, 2);
    }

    /// Drags the element with the primary button, from where [`click`](Self::click) would press
    /// it, to the center of the visible part of `to`, and releases it there.
    ///
    /// # Panics
    ///
    /// As for [`click`](Self::click), if no press would reach the dragged element.
    #[track_caller]
    pub fn drag(&mut self, query: impl Into<Query>, to: impl Into<Query>) {
        let from = self.press_point(query.into());
        let to = self.point(to.into());
        self.move_to(from);
        self.dispatch(Self::down(from, 1));
        self.move_to(to);
        self.dispatch(Event::PointerUp(to));
    }

    /// The element that would take a click aimed at the center of the element the query matches,
    /// when no click reaches it: when it is outside the topmost open popup or modal dialog, the
    /// element the click hits there or that content; otherwise another element over it. `None`
    /// if a click reaches some part of it. An open popup's anchor is outside it: a press there
    /// closes the popup.
    #[track_caller]
    pub fn covered_by(&self, query: impl Into<Query>) -> Option<Found> {
        let element = self.find(query);
        let chain = self.reach(&element).err()?;
        let found = chain
            .iter()
            .find_map(|id| self.elements().find(|found| found.id == *id));
        Some(found.unwrap_or_else(|| panic!("the window has no element around {chain:?}")))
    }

    /// Requests a context menu with a secondary click on the element.
    #[track_caller]
    pub fn right_click(&mut self, query: impl Into<Query>) {
        let point = self.point(query.into());
        self.move_to(point);
        self.dispatch(Event::ContextMenu(Some(point)));
    }

    /// Turns the wheel over the element by `notches`, three lines each. Positive notches scroll
    /// toward the start, as rotating the wheel away from the user does.
    #[track_caller]
    pub fn wheel(&mut self, query: impl Into<Query>, notches: f32) {
        let point = self.point(query.into());
        self.move_to(point);
        self.dispatch(Event::Wheel {
            point,
            amount: WheelAmount::Lines(notches * 3.0),
            notches,
            axis: Axis::Vertical,
            ctrl: false,
        });
    }

    /// Presses and releases a key, with the modifiers a [`Shortcut`] names, at the focused
    /// element. Shift+F10 requests a context menu at the focused element instead, as on Windows.
    #[track_caller]
    pub fn key(&mut self, key: impl Into<Shortcut>) {
        let Shortcut { key, ctrl, shift } = key.into();
        if key == VirtualKey::Function(10) && shift {
            self.dispatch(Event::ContextMenu(None));
            return;
        }
        let alt = false;
        self.dispatch(Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        });
        self.dispatch(Event::KeyUp { key });
    }

    /// Presses and releases Alt alone, which shows access keys or hides them.
    #[track_caller]
    pub fn alt(&mut self) {
        self.dispatch(Event::Alt(true));
        self.dispatch(Event::Alt(false));
    }

    /// Presses and releases a key with Alt held, as for an access key.
    #[track_caller]
    pub fn alt_key(&mut self, key: VirtualKey) {
        self.dispatch(Event::Alt(true));
        let (shift, ctrl, alt) = (false, false, true);
        self.dispatch(Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        });
        self.dispatch(Event::KeyUp { key });
        self.dispatch(Event::Alt(false));
    }

    /// Types text at the focused element, a key press and character for each character. Use
    /// [`key`](Self::key) for keys such as Enter and Tab.
    ///
    /// # Panics
    ///
    /// If the text has a control character.
    #[track_caller]
    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            assert!(!ch.is_control(), "type {ch:?} with `key`");
            let key = match ch.to_ascii_uppercase() {
                letter @ 'A'..='Z' => VirtualKey::Letter(letter as u8),
                digit @ '0'..='9' => VirtualKey::Digit(digit as u8),
                ' ' => VirtualKey::Space,
                _ => VirtualKey::Other,
            };
            let shift = ch.is_ascii_uppercase();
            self.dispatch(Event::KeyDown {
                key,
                shift,
                ctrl: false,
                alt: false,
            });
            self.dispatch(Event::Char(ch));
            self.dispatch(Event::KeyUp { key });
        }
    }

    /// Invokes the element as assistive technology does: clicks a button, toggles a check box,
    /// or selects a list item, wherever it is and whatever covers it.
    #[track_caller]
    pub fn invoke(&mut self, query: impl Into<Query>) {
        self.action(query.into(), Action::Click);
    }

    /// Moves keyboard focus to the element as assistive technology does.
    #[track_caller]
    pub fn focus(&mut self, query: impl Into<Query>) {
        self.action(query.into(), Action::Focus);
    }

    /// Sets the value of a slider or spinner as assistive technology does.
    #[track_caller]
    pub fn set_value(&mut self, query: impl Into<Query>, value: f64) {
        self.action(query.into(), Action::SetValue(value));
    }

    #[track_caller]
    fn action(&mut self, query: Query, action: Action) {
        let id = self.find(query).id;
        self.dispatch(Event::Action { id, action });
    }

    /// Moves the clock forward, running each timer and task that comes due on the way in order,
    /// and painting after each. While anything animates, the clock moves a display frame at a
    /// time, as the host presents frames.
    #[track_caller]
    pub fn advance(&mut self, duration: Duration) {
        let end = self.now() + duration;
        // Turns in a row that found work due without moving the clock.
        let mut stalled = 0;
        loop {
            match self.deadline() {
                Some(deadline) if deadline <= end => {
                    if deadline > self.now() {
                        self.set_now(deadline);
                        stalled = 0;
                    } else {
                        stalled += 1;
                    }
                    self.settle();
                    assert!(
                        stalled < TURNS && self.deadline() != Some(deadline),
                        "timers kept coming due without the clock moving"
                    );
                }
                _ => {
                    self.set_now(end);
                    self.settle();
                    return;
                }
            }
        }
    }

    /// Waits, in real time, until `done` holds for the component, delivering the messages that
    /// work on other threads, such as [`background`] work, completes with. The clock does not
    /// move.
    ///
    /// # Panics
    ///
    /// If `done` does not hold within `timeout`.
    #[track_caller]
    pub fn wait_until(&mut self, timeout: Duration, done: impl Fn(&C) -> bool) {
        let end = Instant::now() + timeout;
        loop {
            self.settle();
            if done(&self.component()) {
                return;
            }
            let woken = self.wake.woken.lock().unwrap();
            let remaining = end.saturating_duration_since(Instant::now());
            let (mut woken, _) = self
                .wake
                .ready
                .wait_timeout_while(woken, remaining, |woken| !*woken)
                .unwrap();
            assert!(*woken, "the component did not finish within {timeout:?}");
            *woken = false;
        }
    }

    /// The center of the visible part of the element the query matches.
    #[track_caller]
    fn point(&self, query: Query) -> Vector2 {
        self.center(&self.find(query))
    }

    #[track_caller]
    fn center(&self, element: &Found) -> Vector2 {
        let visible = element.visible;
        assert!(
            visible.width() > 0.0 && visible.height() > 0.0,
            "{element:?} is not visible, so it cannot be pointed at"
        );
        Vector2::new(
            (visible.left + visible.right) / 2.0,
            (visible.top + visible.bottom) / 2.0,
        )
    }

    /// The point a press aims at, checked to reach the element.
    #[track_caller]
    fn press_point(&self, query: Query) -> Vector2 {
        let element = self.find(query.clone());
        if let Ok(point) = self.reach(&element) {
            point
        } else {
            let cover = self.covered_by(query).unwrap();
            panic!("{element:?} is covered by {cover:?}, so a click would not reach it")
        }
    }

    /// The point nearest the center of the element's visible part that a press reaches, tried at
    /// the center and then at the centers of a grid of at most 32 by 32 cells, or what covers the
    /// center if none does.
    #[track_caller]
    fn reach(&self, element: &Found) -> std::result::Result<Vector2, Vec<NodeId>> {
        const CELLS: f32 = 32.0;
        let center = self.center(element);
        let driver = self.shell.driver.borrow();
        let Some(window) = driver.platform.driven else {
            return Ok(center);
        };
        let Some(cover) = driver.ui.covering(window, element.id, center) else {
            return Ok(center);
        };
        let visible = element.visible;
        let (columns, rows) = (
            visible.width().ceil().min(CELLS),
            visible.height().ceil().min(CELLS),
        );
        let (cell_x, cell_y) = (visible.width() / columns, visible.height() / rows);
        let mut points: Vec<Vector2> = (0..rows as usize)
            .flat_map(|row| {
                (0..columns as usize).map(move |column| {
                    Vector2::new(
                        visible.left + (column as f32 + 0.5) * cell_x,
                        visible.top + (row as f32 + 0.5) * cell_y,
                    )
                })
            })
            .collect();
        points.sort_by(|a, b| {
            let distance = |point: &Vector2| (*point - center).length_squared();
            distance(a).total_cmp(&distance(b))
        });
        points
            .into_iter()
            .find(|point| driver.ui.covering(window, element.id, *point).is_none())
            .ok_or(cover)
    }

    #[track_caller]
    fn move_to(&mut self, point: Vector2) {
        if self.pointer != Some(point) {
            self.pointer = Some(point);
            self.dispatch(Event::PointerMove(point));
        }
    }

    #[track_caller]
    fn press(&mut self, point: Vector2, clicks: u32) {
        self.move_to(point);
        self.dispatch(Self::down(point, clicks));
        self.dispatch(Event::PointerUp(point));
    }

    fn down(point: Vector2, clicks: u32) -> Event {
        Event::PointerDown {
            point,
            clicks,
            shift: false,
            // The system's default.
            drag_distance: Vector2::new(4.0, 4.0),
        }
    }

    /// Applies an event as the host does: runs its callbacks, delivers their messages, then
    /// settles.
    #[track_caller]
    fn dispatch(&mut self, event: Event) {
        let Some(id) = self.shell.driver.borrow().platform.driven else {
            panic!("the view declares no window");
        };
        self.shell.deliver(id, Input::Event(event));
        self.settle();
    }

    /// Runs turns until no messages, tasks, or text measurement remain, settling focus and text
    /// requests and painting a frame whenever one is needed.
    #[track_caller]
    fn settle(&mut self) {
        for _ in 0..TURNS {
            if self.shell.driver.borrow().ui.exiting() {
                return;
            }
            if let Err(error) = self.shell.frame() {
                panic!("painting failed: {error}");
            }
            self.follow_window();
            let driver = self.shell.driver.borrow();
            let ui = &driver.ui;
            let frame = driver.platform.driven.is_some_and(|id| ui.needs_frame(id));
            if ui.exiting()
                || !ui.busy() && !ui.measuring() && !frame && self.shell.inbox.borrow().is_empty()
            {
                return;
            }
        }
        panic!("the component kept sending messages after {TURNS} turns");
    }

    /// Follows the window to drive, giving a new one the harness's size, scale, and focus, and
    /// asking for its snapshots. The window driven before, if still declared, loses focus and
    /// the pointer.
    fn follow_window(&mut self) {
        let (target, size, scale) = (self.target, self.size, self.scale);
        let (target, changed) = self.step(|driver| {
            let Driver { ui, platform, .. } = driver;
            let mut target = platform.activated.take().or(target);
            let mut next = target.filter(|&id| ui.declares(id));
            if next.is_none() {
                target = None;
                next = ui.windows().next();
            }
            if next == platform.driven {
                return (target, false);
            }
            if let Some(previous) = platform.driven
                && ui.declares(previous)
            {
                for event in [Event::PointerLeave, Event::FocusOut] {
                    for call in ui.event(previous, event).calls {
                        call();
                    }
                }
                ui.update();
            }
            platform.driven = next;
            platform.tree = Arc::default();
            if let Some(id) = next {
                ui.resize(id, size);
                ui.set_scale(id, scale);
                ui.access(id);
                for call in ui.event(id, Event::FocusIn).calls {
                    call();
                }
                ui.update();
            }
            (target, true)
        });
        self.target = target;
        if changed {
            self.pointer = None;
        }
    }

    fn now(&self) -> Instant {
        self.shell.driver.borrow().platform.now
    }

    fn set_now(&mut self, now: Instant) {
        self.shell.driver.borrow_mut().platform.now = now;
    }

    fn deadline(&self) -> Option<Instant> {
        self.shell.driver.borrow().ui.deadline()
    }

    /// Runs `f` with the driver. The headless platform makes no calls.
    fn step<R>(&self, f: impl FnOnce(&mut Driver<C, Headless>) -> R) -> R {
        self.shell.step(f).unwrap()
    }
}

/// The platform of a harness: one window painted offscreen, on a virtual clock.
struct Headless {
    now: Instant,
    offscreen: Offscreen,
    /// The window being driven, once the view declares one.
    driven: Option<WindowId>,
    /// The accessibility snapshot of the driven window's last frame.
    tree: Arc<AccessTree>,
    /// The window the application last activated, which the harness then drives.
    activated: Option<WindowId>,
}

impl Platform for Headless {
    type Call = Infallible;

    fn perform<C: Component>(_: &Rc<Shell<C, Self>>, call: Infallible) -> Result<()> {
        match call {}
    }

    fn take_calls(&mut self) -> Vec<Infallible> {
        Vec::new()
    }

    fn now(&self) -> Instant {
        self.now
    }

    fn set_deadline(&mut self, _: Option<Instant>) {}

    fn appearance(&self) -> (bool, Option<theme::SystemColors>) {
        (false, None)
    }

    fn motion(&self) -> (Option<Duration>, bool) {
        (None, false)
    }

    fn create(&mut self, _: WindowId, _: WindowSpec) {}

    /// Windows have no area until the harness drives them.
    fn refresh(&mut self, _: WindowId) -> (Vector2, f32) {
        (Vector2::new(0.0, 0.0), 1.0)
    }

    fn show(&mut self, _: WindowId, _: bool) {}

    fn destroy(&mut self, _: WindowId) {}

    fn forget(&mut self, _: WindowId) {}

    fn set_title(&mut self, _: WindowId, _: &str) {}

    fn set_style(&mut self, _: WindowId, _: WindowStyle) {}

    fn set_dark(&mut self, _: WindowId, _: bool) {}

    fn activate(&mut self, id: WindowId) {
        self.activated = Some(id);
    }

    fn active(&self) -> Option<WindowId> {
        None
    }

    fn capture(&mut self, _: WindowId, _: Option<bool>, _: bool) {}

    fn text_input(&mut self, _: WindowId, _: Option<((NodeId, u64), Rect, f32)>, _: bool) {}

    fn cursor(&mut self, _: WindowId, _: Option<Cursor>) {}

    fn placement(&self, _: WindowId) -> Option<Placement> {
        Some(Placement::default())
    }

    fn dialog_open(&mut self, _: WindowId) -> bool {
        false
    }

    /// File dialogs are not shown; each ends as if the user cancelled it.
    fn show_dialog(&mut self, _: WindowId, request: FileRequest) {
        FileState::complete(&request.state, Ok(None));
    }

    fn has_surface(&self, _: WindowId) -> bool {
        true
    }

    fn draw(
        &mut self,
        id: WindowId,
        size: Vector2,
        scale: f32,
        _: bool,
        paint: &mut dyn FnMut(&dyn Surface),
    ) -> Result<Drawn> {
        if self.driven != Some(id) {
            return Ok(Drawn::Skipped);
        }
        self.offscreen.draw(size, scale, |surface| paint(surface))?;
        Ok(Drawn::Presented)
    }

    fn publish(
        &mut self,
        id: WindowId,
        submitted: Option<(Arc<AccessTree>, Vec<AccessEvent>)>,
        _: f32,
    ) {
        if self.driven == Some(id)
            && let Some((tree, _)) = submitted
        {
            self.tree = tree;
        }
    }

    fn raise(&mut self, _: WindowId) {}

    fn action(&mut self, _: WindowId) -> Option<(NodeId, Action)> {
        None
    }
}

/// Wakes [`Harness::wait_until`] when a task can make progress.
#[derive(Default)]
struct Signal {
    woken: Mutex<bool>,
    ready: Condvar,
}

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        *self.woken.lock().unwrap() = true;
        self.ready.notify_all();
    }
}

/// Which elements to find, by what assistive technology sees of them.
#[derive(Clone)]
pub struct Query {
    description: String,
    /// Whether the node at an index in the tree matches.
    test: Rc<dyn Fn(&AccessTree, usize) -> bool>,
}

impl Query {
    fn element(description: String, test: impl Fn(&Found) -> bool + 'static) -> Self {
        Self {
            description,
            test: Rc::new(move |tree, index| test(&Found::new(&tree.nodes[index], tree.focus))),
        }
    }

    /// The element with an automation id, set with [`Framed::id`].
    pub fn id(id: &str) -> Self {
        let id = id.to_string();
        Self::element(format!("id {id:?}"), move |element| {
            element.automation_id == Some(id.as_str())
        })
    }

    /// Elements with exactly this name: a button's text, a label's text, or a declared name.
    pub fn name(name: &str) -> Self {
        let name = name.to_string();
        Self::element(format!("name {name:?}"), move |element| {
            element.name == name
        })
    }

    /// Elements with this role, such as `Role::CheckBox`.
    pub fn role(role: Role) -> Self {
        Self::element(format!("role {role:?}"), move |element| {
            element.role == Some(role)
        })
    }

    /// Items of a set, such as tabs and list rows, that are selected or not.
    pub fn selected(selected: bool) -> Self {
        Self::element(format!("selected {selected}"), move |element| {
            element.selected == Some(selected)
        })
    }

    /// Elements that toggle and are in this state.
    pub fn toggled(toggle: Toggle) -> Self {
        Self::element(format!("{toggle:?}"), move |element| {
            element.toggle == Some(toggle)
        })
    }

    /// Elements for which `test` holds, described in failure messages by `description`.
    pub fn matching(description: &str, test: impl Fn(&Found) -> bool + 'static) -> Self {
        Self::element(description.to_string(), test)
    }

    /// Elements both queries match.
    pub fn and(self, other: Self) -> Self {
        Self {
            description: format!("{} and {}", self.description, other.description),
            test: Rc::new(move |tree, index| (self.test)(tree, index) && (other.test)(tree, index)),
        }
    }

    /// Elements this query matches inside an element `ancestor` matches, such as the button in
    /// one list row: `Query::role(Role::Button).inside(Query::name("windows"))`.
    pub fn inside(self, ancestor: impl Into<Self>) -> Self {
        let ancestor = ancestor.into();
        Self {
            description: format!("{} inside {}", self.description, ancestor.description),
            test: Rc::new(move |tree, index| {
                if !(self.test)(tree, index) {
                    return false;
                }
                let mut parent = tree.nodes[index].parent;
                while let Some(index) = parent.filter(|&index| index != 0) {
                    if (ancestor.test)(tree, index) {
                        return true;
                    }
                    parent = tree.nodes[index].parent;
                }
                false
            }),
        }
    }
}

impl fmt::Display for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description)
    }
}

impl From<&Found> for Query {
    /// The same element in later frames, while the view keeps declaring it.
    fn from(found: &Found) -> Self {
        let id = found.id;
        Self::element(format!("{found:?}"), move |element| element.id == id)
    }
}

impl From<Found> for Query {
    fn from(found: Found) -> Self {
        Self::from(&found)
    }
}

/// An element as of the frame it was found in.
#[derive(Clone)]
pub struct Found {
    id: NodeId,
    role: Option<Role>,
    name: String,
    automation_id: Option<&'static str>,
    bounds: Rect,
    visible: Rect,
    enabled: bool,
    focused: bool,
    expanded: Option<bool>,
    toggle: Option<Toggle>,
    selected: Option<bool>,
    range: Option<RangeValue>,
    value: Option<String>,
    text: Option<String>,
    selection: Option<Range<usize>>,
}

impl Found {
    fn new(node: &AccessNode, focus: Option<NodeId>) -> Self {
        Self {
            id: node.id,
            role: node.role,
            name: node.name.clone(),
            automation_id: node.automation_id,
            bounds: node.bounds,
            visible: node.visible,
            enabled: node.enabled,
            focused: focus == Some(node.id),
            expanded: node.expanded,
            toggle: node.toggle,
            selected: node.selected,
            range: node.range,
            value: node.value.clone(),
            text: node.text.as_ref().map(|text| text.text.to_string()),
            selection: node.text.as_ref().map(|text| text.selection.clone()),
        }
    }

    /// What the element is.
    pub fn role(&self) -> Option<Role> {
        self.role
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn automation_id(&self) -> Option<&str> {
        self.automation_id
    }

    /// The element's bounds in the window, even where they are scrolled out of view.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether any part of the element can be seen.
    pub fn is_visible(&self) -> bool {
        self.visible.width() > 0.0 && self.visible.height() > 0.0
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Whether what the element shows or hides is shown, for elements that expand.
    pub fn expanded(&self) -> Option<bool> {
        self.expanded
    }

    /// Whether the element is checked, for elements that toggle.
    pub fn toggled(&self) -> Option<Toggle> {
        self.toggle
    }

    /// Whether the element is selected, for items of a set such as tabs and list rows.
    pub fn selected(&self) -> Option<bool> {
        self.selected
    }

    /// The chosen item of a combo box.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// The text of a text field.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// The selection of a text field as UTF-8 byte offsets into [`text`](Self::text), or the
    /// caret when it is empty, as assistive technology reads it.
    pub fn selection(&self) -> Option<Range<usize>> {
        self.selection.clone()
    }

    /// The value of a slider, spinner, or progress bar.
    pub fn range(&self) -> Option<RangeValue> {
        self.range
    }
}

impl fmt::Debug for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.role {
            Some(role) => write!(f, "{role:?}")?,
            None => f.write_str("Element")?,
        }
        write!(f, " {:?}", self.name)?;
        if let Some(id) = self.automation_id {
            write!(f, " id {id:?}")?;
        }
        if let Some(text) = &self.text {
            write!(f, " text {text:?}")?;
        }
        if let Some(value) = &self.value {
            write!(f, " value {value:?}")?;
        }
        if let Some(toggle) = self.toggle {
            write!(f, " {toggle:?}")?;
        }
        if self.selected == Some(true) {
            f.write_str(" selected")?;
        }
        if !self.enabled {
            f.write_str(" disabled")?;
        }
        if self.focused {
            f.write_str(" focused")?;
        }
        if !self.is_visible() {
            f.write_str(" hidden")?;
        }
        Ok(())
    }
}
