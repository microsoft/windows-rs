//! The turn driver: the order in which input, tasks, requests, windows, and frames are handled,
//! shared by every host. A [`Platform`] does quiet work under the driver's borrow and queues native
//! calls that can send messages; [`Shell::step`] performs them once the borrow is released.
//! Input waits in the inbox until the current update and its requests have finished, including
//! native calls made to size new windows.

use super::*;
use std::sync::Arc;

/// Input from a window, read when it is received.
pub(crate) enum Input {
    /// A client size in device-independent pixels at a scale.
    Resize {
        size: Vector2,
        scale: f32,
    },
    /// A new scale. The client size is read when it is applied.
    Rescale(f32),
    /// Refresh the drawable area, which can change without a resize.
    Visibility,
    Paint,
    /// The theme, caret blink, and animation settings.
    Settings,
    /// The theme alone.
    Colors,
    Event(Event),
    /// The IME's view of the focused text field.
    Ime,
    /// One request queued by assistive technology.
    Access,
    Close,
    /// The window was destroyed by other code.
    Destroyed,
}

impl Input {
    fn is_composition(&self) -> bool {
        matches!(
            self,
            Self::Ime | Self::Event(Event::Compose { .. } | Event::Commit(_))
        )
    }
}

/// What the frame loop does after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    /// Runs another frame once pending messages are handled.
    Frame,
    /// Waits for the next message.
    Wait,
    /// Ends the loop.
    Exit,
}

/// What drawing a frame did.
pub(crate) enum Drawn {
    Presented,
    /// The pixels already match. Publish the new hit targets and accessibility snapshot.
    Retained,
    /// The window is waiting for its surface or its owner's first frame.
    Pending,
    /// Nothing was submitted, as when the window has no surface or was destroyed during paint.
    Skipped,
    /// The device was lost and the frame discarded.
    Lost,
}

/// What a new native window starts with.
pub(crate) struct WindowSpec {
    pub owner: Option<WindowId>,
    pub title: String,
    /// The client size in device-independent pixels, used without a placement.
    pub size: Vector2,
    pub placement: Option<Placement>,
    pub style: WindowStyle,
}

/// The native side of a host. Methods run under the driver's borrow and must not send messages;
/// anything that can is queued as a [`Call`](Self::Call) and performed with the driver free.
pub(crate) trait Platform: Sized {
    type Call;

    /// Makes a queued call, with the driver free.
    fn perform<C: Component>(shell: &Rc<Shell<C, Self>>, call: Self::Call);
    fn take_calls(&mut self) -> Vec<Self::Call>;
    fn now(&self) -> Instant;
    /// Wakes the frame loop at `deadline`.
    fn set_deadline(&mut self, deadline: Option<Instant>);
    /// Whether the system app mode is dark, and the high contrast colors if they are on.
    fn appearance(&self) -> (bool, Option<theme::SystemColors>);
    /// The caret blink interval, idle timeout and whether animation is on.
    fn motion(&self) -> (Option<Duration>, Option<Duration>, bool);
    fn create(&mut self, id: WindowId, spec: WindowSpec);
    /// Reads a window's drawable client size in device pixels and its scale.
    fn refresh(&mut self, id: WindowId) -> (Vector2, f32);
    /// Shows a window created hidden.
    fn show(&mut self, id: WindowId, maximized: bool);
    /// Whether the native window can still be used, even before `Destroyed` is delivered.
    fn live(&self, id: WindowId) -> bool;
    /// Releases the window's resources and destroys it if it is still live.
    fn destroy(&mut self, id: WindowId);
    /// Where the system draws in a title bar with content.
    fn caption(&self, id: WindowId) -> Caption;
    fn set_title(&mut self, id: WindowId, title: &str);
    /// Whether applying the style can change the client size.
    fn set_style(&mut self, id: WindowId, style: WindowStyle) -> bool;
    /// Matches the title bar to the theme: whether it is dark, and its color unless the system
    /// chooses it.
    fn set_theme(&mut self, id: WindowId, dark: bool, caption: Option<Rgba>);
    /// Brings a window to the foreground.
    fn activate(&mut self, id: WindowId, owner: Option<WindowId>);
    /// The window that is active, if it is one of the host's.
    fn active(&self) -> Option<WindowId>;
    fn capture(&mut self, id: WindowId, capture: Option<bool>, track_leave: bool);
    /// Gives the IME the focused text field and caret, with the window's scale, and whether to
    /// cancel its composition.
    fn text_input(&mut self, id: WindowId, input: Option<TextInput>, cancel: bool);
    /// Sets the pointer's shape if what is under it changed.
    fn cursor(&mut self, id: WindowId, cursor: Option<Cursor>);
    fn placement(&self, id: WindowId) -> Option<Placement>;
    /// Whether a file dialog the window owns is still open.
    fn dialog_open(&mut self, owner: WindowId) -> bool;
    fn show_dialog(&mut self, owner: WindowId, request: FileRequest);
    /// Whether the window has a surface that keeps its last frame.
    fn has_surface(&self, id: WindowId) -> bool;
    /// Draws and presents a frame. A surface is created only when `create` is set. Device loss is
    /// [Drawn::Lost]; any other failure panics. Pass `true` to `paint` only when the host can
    /// present just the returned pixel rectangles. `None` means the entire frame was painted;
    /// an empty list keeps the last frame without submitting.
    fn draw(
        &mut self,
        id: WindowId,
        size: Vector2,
        scale: f32,
        create: bool,
        paint: &mut dyn FnMut(&Surface, bool) -> Damage,
    ) -> Drawn;
    /// Publishes the accessibility snapshot of a presented frame.
    fn publish(
        &mut self,
        id: WindowId,
        submitted: Option<(Arc<AccessTree>, Vec<AccessEvent>)>,
        scale: f32,
    );
    /// Reports accessibility changes from published frames.
    fn raise(&mut self, id: WindowId);
    /// Takes the oldest request from assistive technology.
    fn action(&mut self, id: WindowId) -> Option<(NodeId, Action)>;
}

/// The driver and the input waiting for it.
pub(crate) struct Shell<C: Component, P: Platform> {
    pub driver: RefCell<Driver<C, P>>,
    pub inbox: RefCell<VecDeque<(WindowId, Input)>>,
    processing: Cell<bool>,
}

struct Hosted {
    id: WindowId,
    owned: bool,
    /// Until first show, whether to show maximized.
    show: Option<bool>,
}

pub(crate) struct Driver<C: Component, P: Platform> {
    pub ui: Ui<C>,
    pub platform: P,
    app: Application,
    /// Windows in creation order, until the platform releases their resources.
    windows: Vec<Hosted>,
    /// File dialogs waiting for their owner's open dialog to close.
    waiting: Vec<(WindowId, FileRequest)>,
    /// Whether a window was created, which takes the application's placement.
    started: bool,
}

impl<C: Component, P: Platform> Shell<C, P> {
    pub fn new(ui: Ui<C>, platform: P, app: Application) -> Self {
        Self {
            driver: RefCell::new(Driver {
                ui,
                platform,
                app,
                windows: Vec::new(),
                waiting: Vec::new(),
                started: false,
            }),
            inbox: RefCell::default(),
            processing: Cell::new(false),
        }
    }

    /// Whether the driver is borrowed, by application code or the platform's quiet work.
    pub fn busy(&self) -> bool {
        self.driver.try_borrow_mut().is_err()
    }

    /// A native call releases the driver borrow, but cannot start another update mid-request.
    pub fn can_process(&self) -> bool {
        !self.processing.get() && !self.busy()
    }

    /// Runs `f` with the driver, then performs the calls it queued with the driver free.
    pub fn step<R>(self: &Rc<Self>, f: impl FnOnce(&mut Driver<C, P>) -> R) -> R {
        let (result, calls) = {
            let mut driver = self.driver.borrow_mut();
            let result = f(&mut driver);
            (result, driver.platform.take_calls())
        };
        for call in calls {
            P::perform(self, call);
        }
        result
    }

    /// Applies input in order once the current update and its requests are complete.
    pub fn deliver(self: &Rc<Self>, id: WindowId, input: Input) {
        if matches!(input, Input::Visibility) {
            // The new drawable area supersedes any resize still waiting to run layout.
            self.inbox
                .borrow_mut()
                .retain(|(window, input)| *window != id || !matches!(input, Input::Resize { .. }));
        }
        self.inbox.borrow_mut().push_back((id, input));
        self.drain();
    }

    /// Queue the whole native message before a commit can replace the editor.
    pub fn composition(self: &Rc<Self>, id: WindowId, events: Vec<Event>) {
        self.inbox
            .borrow_mut()
            .extend(events.into_iter().map(|event| (id, Input::Event(event))));
        self.drain();
    }

    pub fn discard_composition(&self, id: WindowId) {
        self.inbox
            .borrow_mut()
            .retain(|(window, input)| *window != id || !input.is_composition());
    }

    /// Drops the input waiting for a window destroyed by other code and delivers `Destroyed`.
    pub fn destroyed(self: &Rc<Self>, id: WindowId) {
        self.inbox.borrow_mut().retain(|(window, _)| *window != id);
        // The platform has already invalidated the window. Keep exit in input order.
        self.deliver(id, Input::Destroyed);
    }

    /// Only the outermost caller drains the inbox. A native call can send another message
    /// between the steps that apply one input and settle its requests.
    fn drain(self: &Rc<Self>) {
        if !self.can_process() {
            return;
        }
        // A request callback can request another edit or move focus. Keep later
        // input in order until a frame has resolved those follow-up requests.
        while !self.inbox.borrow().is_empty() && !self.driver.borrow().ui.has_requests() {
            self.process(|| {
                self.apply_next();
                self.settle();
            });
        }
    }

    fn process<R>(self: &Rc<Self>, update: impl FnOnce() -> R) -> R {
        assert!(!self.processing.replace(true));
        let result = update();
        if self.driver.borrow().ui.stale_text_input {
            self.step(|driver| driver.sync_text_input(&[]));
        }
        self.processing.set(false);
        result
    }

    /// Runs tasks, follows the declared windows, and draws each window that needs a frame.
    pub fn frame(self: &Rc<Self>) -> Next {
        // Input received while the driver was busy is applied before the tasks it can affect.
        self.drain();
        self.process(|| {
            if !self.driver.borrow().ui.has_requests() {
                self.step(Driver::tick);
            }
            self.settle();
        });
        self.drain();
        self.sync_windows();
        self.step(|driver| driver.ui.sync_blink());
        // Calls can append windows. Draw only those present at the start of this pass.
        let count = self.driver.borrow().windows.len();
        for index in 0..count {
            let Some(id) = self.driver.borrow().windows.get(index).map(|w| w.id) else {
                break;
            };
            self.present(id, true);
        }
        // A retry in the regular pass can have shown the requested window.
        self.step(Driver::activate);
        self.step(Driver::finish_frame);
        // Native calls can invalidate a window after its turn or remove it altogether.
        // Decide whether to sleep from the final state, not individual draw results.
        let driver = self.driver.borrow();
        if driver.ui.exiting() {
            Next::Exit
        } else if !self.inbox.borrow().is_empty() || driver.needs_frame() {
            Next::Frame
        } else {
            Next::Wait
        }
    }

    /// Destroys every window, as when the loop ends. Each is removed before any is destroyed, so
    /// input that destroying one causes in another is ignored.
    pub fn close_all(self: &Rc<Self>) {
        self.step(|driver| driver.destroy_windows(true));
    }

    /// Resolve one batch, including the messages that accept or reject its edits.
    /// Apply follow-up requests before the next input or tick, not recursively.
    fn settle(self: &Rc<Self>) {
        while self.driver.borrow().ui.has_requests() {
            // Requests search in declaration order, including rows and panels built by
            // layout. Size new windows before resolving, not after the next input.
            let added = self.step(|driver| {
                driver.ui.prepare_view();
                driver.uncreated()
            });
            if let Some(id) = added {
                self.create(id);
            } else {
                self.step(Driver::settle_once);
                return;
            }
        }
    }

    /// Creates the window hidden. Placement can reenter the driver with a provisional size.
    fn create(self: &Rc<Self>, id: WindowId) {
        self.step(|driver| driver.create(id));
        // The final measurements supersede any intermediate ones sent during placement.
        self.inbox.borrow_mut().retain(|(window, input)| {
            *window != id || !matches!(input, Input::Resize { .. } | Input::Rescale(_))
        });
        self.step(|driver| driver.refresh(id));
    }

    /// Destroys the windows the view no longer declares and creates the ones it newly declares.
    fn sync_windows(self: &Rc<Self>) {
        self.step(Driver::destroy_undeclared);
        // Showing a window can synchronously declare another. Only start windows
        // pending at the start of this pass, so a chain of shows cannot starve drawing.
        let pending: Vec<_> = {
            let driver = self.driver.borrow();
            driver
                .ui
                .windows()
                .filter(|&id| !driver.shown(id))
                .collect()
        };
        for id in pending {
            let mut driver = self.driver.borrow_mut();
            if driver.ui.exiting() {
                break;
            }
            if !driver.ui.declares(id) {
                continue;
            }
            let create = driver.hosted(id).is_none();
            drop(driver);
            if create {
                self.process(|| self.create(id));
                self.drain();
            }
            self.present(id, true);
            self.step(Driver::destroy_undeclared);
        }
    }

    /// A regular frame can create a surface and show the window. A synchronous resize
    /// uses an existing surface. Either can lose the window while applying its style.
    fn present(self: &Rc<Self>, id: WindowId, create: bool) {
        if !self.driver.borrow().can_present(id) {
            return;
        }
        let changed = self.step(|driver| driver.sync_style(id));
        let publish = || self.step(|driver| driver.present(id, create, changed));
        // A resize sent while setting the title must not publish a newer frame ahead
        // of this one's accessibility events. Resize input already runs inside process.
        if !create {
            publish();
            return;
        }
        let reveal = self.process(publish);
        self.drain();
        if reveal {
            self.reveal(id);
        }
    }

    /// Shows a window created hidden once a frame is drawn without losing the device, after the
    /// calls that drawing made, unless they removed the window. A window whose frame was lost stays
    /// hidden until a later frame presents.
    fn reveal(self: &Rc<Self>, id: WindowId) {
        let framed = self.step(|driver| {
            if driver.can_present(id)
                && driver.ui.declares(id)
                && let Some(window) = driver.windows.iter_mut().find(|w| w.id == id)
                && let Some(maximized) = window.show.take()
            {
                driver.platform.show(id, maximized);
                return driver.ui.window_style(id).unwrap().title_bar;
            }
            false
        });
        // Above 100% scale Windows can report the final button size only after ShowWindow.
        if framed {
            self.step(|driver| driver.sync_caption(id));
        }
    }

    /// Applies input, unless its window is gone.
    fn apply_next(self: &Rc<Self>) {
        let next = self.step(|driver| {
            let inbox = self.inbox.borrow();
            let &(id, ref input) = inbox.front().unwrap();
            let event = matches!(input, Input::Event(_) | Input::Access);
            drop(inbox);
            if driver.hosted(id).is_none() {
                self.inbox.borrow_mut().pop_front();
                return None;
            }
            driver.ui.advance(driver.platform.now());
            if event {
                // Layout can move focus. Settle the old editor before routing input.
                driver.ui.prepare();
                if driver.ui.has_requests() {
                    return None;
                }
            }
            // Building the view can destroy the window. Keep IME messages queued until
            // the platform has had a chance to retire the previous editor's context.
            self.inbox.borrow_mut().pop_front_if(|(window, input)| {
                *window == id && !(driver.ui.stale_text_input && input.is_composition())
            })
        });
        let Some((id, input)) = next else {
            return;
        };
        match input {
            Input::Resize { size, scale } => {
                // A modal size loop does not return to the frame loop, so tick and draw here to
                // keep the content in step with the frame. Surfaces are created by frames.
                self.step(|driver| {
                    driver.ui.set_scale(id, scale);
                    driver.ui.resize(id, size);
                    driver.tick();
                });
                self.settle();
                self.present(id, false);
                self.step(|driver| driver.platform.set_deadline(driver.ui.deadline()));
            }
            Input::Rescale(scale) => self.step(|driver| {
                let (pixels, _) = driver.platform.refresh(id);
                driver.ui.set_scale(id, scale);
                driver.ui.resize(id, pixels / scale);
                driver.ui.invalidate(id);
                driver.ui.prepare();
            }),
            Input::Visibility => self.step(|driver| driver.refresh(id)),
            Input::Paint => self.step(|driver| driver.ui.invalidate(id)),
            Input::Settings => {
                // Each top-level window receives the change; applying it again changes nothing.
                self.step(Driver::appearance);
                self.step(Driver::motion);
                // Text looks different after a change to font smoothing.
                self.step(|driver| driver.ui.invalidate(id));
            }
            Input::Colors => self.step(Driver::appearance),
            Input::Event(event) => self.dispatch(id, event),
            Input::Ime => self.step(|driver| driver.text_input(id, &[])),
            Input::Access => {
                if let Some((node, action)) = self.step(|driver| driver.platform.action(id)) {
                    self.dispatch(id, Event::Action { id: node, action });
                }
            }
            Input::Close => self.step(|driver| driver.close(id)),
            Input::Destroyed => self.step(|driver| {
                driver.ui.exit();
                driver.windows.retain(|window| window.id != id);
                driver.platform.destroy(id);
            }),
        }
    }

    /// Applies an event and its callbacks, makes its capture changes, then updates the component.
    fn dispatch(self: &Rc<Self>, id: WindowId, event: Event) {
        let cancel = self.step(|driver| {
            let effects = driver.ui.prepared_event(id, event);
            for call in effects.calls {
                call();
            }
            driver
                .platform
                .capture(id, effects.capture, effects.track_leave);
            effects.cancel
        });
        self.step(|driver| {
            driver.ui.update();
            let cursor = driver.ui.cursor(id);
            driver.platform.cursor(id, cursor);
            if driver.ui.stale_text_input {
                driver.sync_text_input(&cancel);
            } else {
                driver.text_input(id, &cancel);
            }
        });
    }
}

impl<C: Component, P: Platform> Driver<C, P> {
    /// Matches the palette and title bars to the system high contrast theme or app mode.
    pub fn appearance(&mut self) {
        let (dark, high_contrast) = self.platform.appearance();
        self.ui.set_appearance(dark, high_contrast);
    }

    /// Follows the system caret blink rate and animation setting.
    pub fn motion(&mut self) {
        let (blink, timeout, animate) = self.platform.motion();
        self.ui.set_caret_blink(blink, timeout);
        self.ui.set_animate(animate);
    }

    /// Advances the clock, running tasks and timers that are due.
    fn tick(&mut self) {
        self.ui.tick(self.platform.now());
    }

    /// Drawing and activation can change the declarations, request dialogs and start timers.
    fn finish_frame(&mut self) {
        self.ui.prepare_view();
        self.show_dialogs();
        self.platform.set_deadline(self.ui.deadline());
    }

    /// Resolves one round of requests, running effects such as a committed composition's change
    /// handler, which can request focus again.
    fn settle_once(&mut self) {
        let Some(requests) = self.ui.resolve_requests() else {
            return;
        };
        if !requests.calls.is_empty() {
            for call in requests.calls {
                call();
            }
            self.ui.deliver();
        }
        // A request that edits a composing field commits the composition, which the IME must
        // discard. Focus moving off a field also cancels it, which each window's sync sees.
        self.sync_text_input(&requests.cancel);
    }

    fn sync_text_input(&mut self, cancel: &[(WindowId, EditorId)]) {
        for index in 0..self.windows.len() {
            let id = self.windows[index].id;
            self.text_input(id, cancel);
        }
        self.ui.stale_text_input = false;
    }

    fn text_input(&mut self, id: WindowId, cancel: &[(WindowId, EditorId)]) {
        // The platform cancels on an editor switch. A deferred commit must not cancel
        // the replacement if the switch has already happened.
        let input = self.ui.text_input(id);
        let cancel = input.is_some_and(|input| cancel.contains(&(id, input.editor)));
        self.platform.text_input(id, input, cancel);
    }

    fn uncreated(&self) -> Option<WindowId> {
        if self.ui.exiting() {
            return None;
        }
        self.ui.windows().find(|id| self.hosted(*id).is_none())
    }

    fn hosted(&self, id: WindowId) -> Option<&Hosted> {
        self.windows.iter().find(|window| window.id == id)
    }

    fn can_present(&self, id: WindowId) -> bool {
        !self.ui.exiting() && self.platform.live(id)
    }

    fn shown(&self, id: WindowId) -> bool {
        self.hosted(id).is_some_and(|window| window.show.is_none())
    }

    fn needs_frame(&self) -> bool {
        self.ui.needs_turn(|| self.all_shown())
            || self.ui.animating()
            || self.windows.len() != self.ui.windows().count()
            || self.ui.windows().any(|id| {
                let window = self.ui.window(id);
                window.stale_native
                    || !window.waiting && (!self.shown(id) || self.ui.needs_frame(id))
            })
    }

    fn destroy_undeclared(&mut self) {
        self.destroy_windows(false);
    }

    fn destroy_windows(&mut self, all: bool) {
        // DestroyWindow also destroys owned windows. Retire their resources first.
        for owned in [true, false] {
            self.windows.retain(|window| {
                // An externally destroyed window retires with its queued exit.
                if window.owned != owned
                    || (!all && (self.ui.declares(window.id) || !self.platform.live(window.id)))
                {
                    return true;
                }
                self.platform.destroy(window.id);
                false
            });
        }
    }

    /// Creates a hidden window. The first window takes the application's size and placement
    /// unless it declares its own.
    fn create(&mut self, id: WindowId) {
        let first = !std::mem::replace(&mut self.started, true);
        let window = self.ui.window(id);
        let (size, placement) = window.created;
        let owner = window.owner;
        let style = self.ui.window_style(id).unwrap();
        let title = self.ui.title(id).unwrap_or(&self.app.title).to_string();
        let size = size.unwrap_or(Vector2::new(self.app.width, self.app.height));
        let placement = placement.or(self.app.placement.filter(|_| first));
        self.windows.push(Hosted {
            id,
            owned: owner.is_some(),
            show: Some(placement.is_some_and(|p| p.maximized)),
        });
        let spec = WindowSpec {
            owner,
            title,
            size,
            placement,
            style,
        };
        self.platform.create(id, spec);
    }

    /// Takes the client size, scale and caption bounds before layout resolves requests.
    fn refresh(&mut self, id: WindowId) {
        if !self.platform.live(id) {
            return;
        }
        let (pixels, scale) = self.platform.refresh(id);
        self.ui.set_scale(id, scale);
        self.ui.resize(id, pixels / scale);
        self.sync_caption(id);
    }

    fn all_shown(&self) -> bool {
        self.windows.iter().all(|w| w.show.is_none()) && self.uncreated().is_none()
    }

    /// Brings the window a `Context::activate` request asks for to the foreground.
    fn activate(&mut self) {
        self.ui.prepare_view();
        // Showing any new window can take the foreground from the requested one.
        if self.all_shown()
            && let Some(id) = self.ui.take_activation()
        {
            self.platform.activate(id, self.ui.window(id).owner);
        }
    }

    /// Shows the file dialogs the application asked for, each owned by a window that has no
    /// other dialog open: the window with the requested key, else the active window, else the
    /// first. Requests for a window with a dialog open wait, in order, for it to close.
    fn show_dialogs(&mut self) {
        for request in self.ui.take_file_requests() {
            let owner = (request.dialog.owner)
                .and_then(|key| self.ui.window_with_key(key))
                .or_else(|| self.platform.active())
                .or_else(|| self.windows.first().map(|w| w.id));
            if let Some(owner) = owner {
                self.waiting.push((owner, request));
            }
        }
        for (owner, request) in std::mem::take(&mut self.waiting) {
            if self.ui.exiting()
                || !self.ui.declares(owner)
                || request.reply.state.lock().unwrap().cancelled
            {
                continue;
            }
            // Bind the owner now, even if reentry deferred its first frame.
            if !self.shown(owner) || self.platform.dialog_open(owner) {
                self.waiting.push((owner, request));
            } else {
                self.platform.show_dialog(owner, request);
            }
        }
    }

    /// Applies a change to a window's declared style.
    fn sync_style(&mut self, id: WindowId) -> bool {
        self.ui
            .begin_window_sync(id)
            .is_some_and(|style| self.platform.set_style(id, style))
    }

    fn sync_caption(&mut self, id: WindowId) {
        let caption = if self
            .ui
            .window_style(id)
            .is_some_and(|style| style.title_bar)
        {
            self.platform.caption(id)
        } else {
            Caption::default()
        };
        self.ui.set_caption(id, caption);
    }

    /// Draws a window's frame, then matches its title bar to the theme, shows its title and
    /// reports its accessibility changes, so clients that see the changes see the title.
    /// Returns whether the window is ready for its first show.
    fn present(&mut self, id: WindowId, create: bool, style_changed: bool) -> bool {
        if !self.can_present(id) {
            return false;
        }
        if !create {
            // A frame change can send a nested WM_SIZE suppressed by the outer resize.
            if style_changed {
                self.refresh(id);
            }
            self.ui.sync_blink();
        }
        let first = create && !self.shown(id);
        let drawn = self.render(id, create, first);
        self.platform
            .set_theme(id, self.ui.dark(), self.ui.caption_color(id));
        let title = self.ui.title(id).unwrap_or(&self.app.title);
        self.platform.set_title(id, title);
        self.platform.raise(id);
        first && !matches!(drawn, Drawn::Lost | Drawn::Pending)
    }

    /// Draws and presents a window's frame if one is needed.
    fn render(&mut self, id: WindowId, create: bool, first: bool) -> Drawn {
        let Some((size, scale)) = self.ui.metrics(id) else {
            self.ui.prepare();
            return Drawn::Skipped;
        };
        // The owner is earlier in both drawing passes. Its retry also retries the inspector.
        if first
            && let Some(owner) = self.ui.window(id).owner
            && !self.shown(owner)
        {
            self.ui.window_mut(id).waiting = true;
            return Drawn::Pending;
        }
        // A hidden or minimized window has no area.
        if size.x <= 0.0 || size.y <= 0.0 {
            return Drawn::Skipped;
        }
        // The view can stop declaring the window, which is destroyed before the next frame.
        if !self.ui.declares(id) || !self.ui.needs_frame(id) && self.platform.has_surface(id) {
            return Drawn::Skipped;
        }
        self.sync_caption(id);
        let Self { ui, platform, .. } = self;
        let drawn = platform.draw(id, size, scale, create, &mut |surface, retained| {
            if retained {
                ui.paint_retained(id, surface)
            } else {
                ui.paint(id, surface);
                None
            }
        });
        ui.window_mut(id).waiting = matches!(drawn, Drawn::Pending);
        match drawn {
            Drawn::Presented | Drawn::Retained => {
                let submitted = ui.submitted(id);
                platform.publish(id, submitted, scale);
                // A frame can move content under a stationary pointer.
                platform.cursor(id, ui.cursor(id));
            }
            Drawn::Skipped | Drawn::Pending => {}
            Drawn::Lost => {
                // The platform retires every surface on the lost device, including idle ones.
                for window in &self.windows {
                    ui.discard(window.id);
                }
            }
        }
        drawn
    }

    /// Delivers a close request to the application with the window's placement if it handles
    /// them, or ends the application. A window the view no longer declares is about to be
    /// destroyed, so closing it does nothing.
    fn close(&mut self, id: WindowId) {
        if !self.ui.declares(id) {
            return;
        }
        match (self.ui.on_close(id), self.platform.placement(id)) {
            (Some(callback), Some(placement)) => {
                callback.call(placement);
                self.ui.update();
            }
            _ => self.ui.exit(),
        }
    }
}
