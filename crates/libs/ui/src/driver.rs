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
    /// Nothing was drawn, as when the window has no surface yet.
    Skipped,
    /// The device was lost and the frame discarded.
    Lost,
}

/// What a new native window starts with.
pub(crate) struct WindowSpec {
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
    /// Reads a window's client size in device pixels and its scale.
    fn refresh(&mut self, id: WindowId) -> (Vector2, f32);
    /// Shows a window created hidden.
    fn show(&mut self, id: WindowId, maximized: bool);
    /// Destroys a window the view no longer declares.
    fn destroy(&mut self, id: WindowId);
    /// Releases what is left of a window destroyed by other code.
    fn forget(&mut self, id: WindowId);
    /// Where the system draws in a title bar with content.
    fn caption(&self, id: WindowId) -> Caption;
    fn set_title(&mut self, id: WindowId, title: &str);
    /// Whether applying the style can change the client size.
    fn set_style(&mut self, id: WindowId, style: WindowStyle) -> bool;
    /// Matches the title bar to the theme: whether it is dark, and its color unless the system
    /// chooses it.
    fn set_theme(&mut self, id: WindowId, dark: bool, caption: Option<Rgba>);
    /// Brings a window to the foreground.
    fn activate(&mut self, id: WindowId);
    /// The window that is active, if it is one of the host's.
    fn active(&self) -> Option<WindowId>;
    fn capture(&mut self, id: WindowId, capture: Option<bool>, track_leave: bool);
    /// Gives the IME the focused text field and caret, with the window's scale, and whether to
    /// cancel its composition.
    fn text_input(&mut self, id: WindowId, input: Option<((NodeId, u64), Rect, f32)>, cancel: bool);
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
    /// present just the returned pixel rectangle. `None` means the entire frame was painted.
    fn draw(
        &mut self,
        id: WindowId,
        size: Vector2,
        scale: f32,
        create: bool,
        paint: &mut dyn FnMut(&Surface, bool) -> Option<[i32; 4]>,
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

pub(crate) struct Driver<C: Component, P: Platform> {
    pub ui: Ui<C>,
    pub platform: P,
    app: Application,
    /// The windows with a native window, in creation order.
    pub windows: Vec<WindowId>,
    /// Windows created hidden and not yet shown, and whether each is shown maximized.
    hidden: Vec<(WindowId, bool)>,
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
                hidden: Vec::new(),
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
        self.inbox.borrow_mut().push_back((id, input));
        self.drain();
    }

    /// Drops the input waiting for a window destroyed by other code and delivers `Destroyed`.
    pub fn destroyed(self: &Rc<Self>, id: WindowId) {
        self.inbox.borrow_mut().retain(|(window, _)| *window != id);
        // A native call can destroy the window whose size the next step will read.
        // Retire it without draining unrelated input in the middle of an update.
        if self.busy() {
            self.deliver(id, Input::Destroyed);
        } else {
            self.apply(id, Input::Destroyed);
        }
    }

    /// Only the outermost caller drains the inbox. A native call can send another message
    /// between the steps that apply one input and settle its requests.
    fn drain(self: &Rc<Self>) {
        if !self.can_process() {
            return;
        }
        // A request callback can request another edit or move focus. Keep later
        // input in order until a frame has resolved those follow-up requests.
        while !self.driver.borrow().ui.has_requests() {
            let Some((id, input)) = self.inbox.borrow_mut().pop_front() else {
                return;
            };
            self.process(|| {
                self.apply(id, input);
                self.settle();
            });
        }
    }

    fn process(self: &Rc<Self>, update: impl FnOnce()) {
        assert!(!self.processing.replace(true));
        update();
        self.processing.set(false);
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
        // Showing a window can synchronously change focus and declare another window.
        // Leave new IDs for the next frame so existing windows get to draw.
        let limit = self.driver.borrow().ui.next_window_id();
        self.sync_windows(limit);
        if self.driver.borrow().ui.next_window_id() == limit {
            self.step(Driver::activate);
        }
        self.step(Driver::sync_blink);
        let mut more = false;
        let mut index = 0;
        loop {
            let Some(id) = self.driver.borrow().windows.get(index).copied() else {
                break;
            };
            if id.0 >= limit {
                break;
            }
            let (_, again) = self.present(id);
            more |= again;
            // Calls can remove windows; the next window is the one after this one.
            let driver = self.driver.borrow();
            index =
                (driver.windows.iter().position(|window| *window == id)).map_or(index, |i| i + 1);
        }
        // A retry in the regular drawing pass can have revealed a dialog's owner.
        self.step(Driver::show_dialogs);
        // Work and input left by drawing run on the next turn.
        let driver = self.driver.borrow();
        more |= driver.ui.busy()
            || !self.inbox.borrow().is_empty()
            || driver.ui.next_window_id() != limit;
        if driver.ui.exiting() {
            Next::Exit
        } else if more {
            Next::Frame
        } else {
            Next::Wait
        }
    }

    /// Destroys every window, as when the loop ends. Each is removed before any is destroyed, so
    /// input that destroying one causes in another is ignored.
    pub fn close_all(self: &Rc<Self>) {
        self.step(|driver| {
            for id in std::mem::take(&mut driver.windows) {
                driver.platform.destroy(id);
            }
        });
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
    fn sync_windows(self: &Rc<Self>, limit: u32) {
        // A lost first frame stays hidden for the regular drawing pass to retry.
        let mut lost = Vec::new();
        loop {
            // Destroying a window can activate another, whose messages need the driver.
            self.step(Driver::destroy_undeclared);
            let driver = self.driver.borrow();
            if driver.ui.exiting() || driver.ui.next_window_id() != limit {
                return;
            }
            if let Some(&(id, _)) = driver.hidden.iter().find(|(id, _)| !lost.contains(id)) {
                drop(driver);
                let (drawn, _) = self.present(id);
                if matches!(drawn, Drawn::Lost) {
                    lost.push(id);
                }
            } else if let Some(id) = driver.uncreated() {
                drop(driver);
                self.process(|| self.create(id));
                self.drain();
            } else {
                return;
            }
        }
    }

    /// Applies the native style in its own step so any resize it sends runs before drawing.
    fn present(self: &Rc<Self>, id: WindowId) -> (Drawn, bool) {
        self.step(|driver| driver.sync_style(id));
        let (drawn, mut again) = self.step(|driver| driver.present(id));
        if !matches!(drawn, Drawn::Lost) {
            again |= self.reveal(id);
        }
        (drawn, again)
    }

    /// Shows a window created hidden once a frame is drawn without losing the device, after the
    /// calls that drawing made, unless they removed the window. A window whose frame was lost stays
    /// hidden until a later frame presents. Returns whether showing it needs another frame.
    fn reveal(self: &Rc<Self>, id: WindowId) -> bool {
        if self.driver.borrow().hidden.is_empty() {
            return false;
        }
        let framed = self.step(|driver| {
            let Driver {
                ui,
                platform,
                hidden,
                ..
            } = driver;
            if !ui.exiting()
                && ui.declares(id)
                && let Some(index) = hidden.iter().position(|(window, _)| *window == id)
            {
                platform.show(id, hidden.remove(index).1);
                return ui.window_style(id).unwrap().title_bar;
            }
            false
        });
        // Above 100% scale Windows can report the final button size only after ShowWindow.
        framed
            && self.step(|driver| {
                driver.sync_caption(id);
                driver.ui.needs_frame(id)
            })
    }

    /// Applies input, unless its window is gone.
    fn apply(self: &Rc<Self>, id: WindowId, input: Input) {
        let known = self.step(|driver| {
            let known = driver.windows.contains(&id);
            if known {
                let now = driver.platform.now();
                driver.ui.advance(now);
            }
            known
        });
        if !known {
            return;
        }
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
                let changed = self.step(|driver| driver.sync_style(id));
                self.step(|driver| {
                    // A frame change can send a nested WM_SIZE, ignored by the host while it
                    // handles this one. The outer size then belongs to the old frame.
                    if changed {
                        driver.refresh(id);
                    }
                    driver.sync_blink();
                    driver.render(id, false);
                    driver.platform.raise(id);
                });
            }
            Input::Rescale(scale) => self.step(|driver| {
                let (pixels, _) = driver.platform.refresh(id);
                driver.ui.set_scale(id, scale);
                driver.ui.resize(id, pixels / scale);
                driver.ui.invalidate(id);
                driver.ui.prepare();
                // The caret is at another place in pixels, even during a composition.
                driver.text_input(id, false);
            }),
            Input::Paint => self.step(|driver| driver.ui.invalidate(id)),
            Input::Settings => {
                // Each top-level window receives the change; applying it again changes nothing.
                self.step(Driver::appearance);
                self.step(Driver::motion);
            }
            Input::Colors => self.step(Driver::appearance),
            Input::Event(event) => self.dispatch(id, event),
            Input::Ime => self.step(|driver| driver.text_input(id, false)),
            Input::Access => {
                if let Some((node, action)) = self.step(|driver| driver.platform.action(id)) {
                    self.dispatch(id, Event::Action { id: node, action });
                }
            }
            Input::Close => self.step(|driver| driver.close(id)),
            Input::Destroyed => self.step(|driver| {
                driver.ui.exit();
                driver.windows.retain(|window| *window != id);
                driver.hidden.retain(|(window, _)| *window != id);
                driver.platform.forget(id);
            }),
        }
    }

    /// Applies an event and its callbacks, makes its capture changes, then updates the component.
    fn dispatch(self: &Rc<Self>, id: WindowId, event: Event) {
        let cancel = self.step(|driver| {
            let effects = driver.ui.event(id, event);
            for call in effects.calls {
                call();
            }
            driver
                .platform
                .capture(id, effects.capture, effects.track_leave);
            effects.cancel_composition
        });
        self.step(|driver| {
            driver.ui.update();
            let cursor = driver.ui.cursor(id);
            driver.platform.cursor(id, cursor);
            driver.text_input(id, cancel);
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
        self.platform.set_deadline(self.ui.deadline());
    }

    /// Restarts the caret blink where settled requests or new windows moved the caret, and waits
    /// for its deadline.
    fn sync_blink(&mut self) {
        self.ui.sync_blink();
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
        for index in 0..self.windows.len() {
            let id = self.windows[index];
            self.text_input(id, requests.cancel.contains(&id));
        }
    }

    fn text_input(&mut self, id: WindowId, cancel: bool) {
        let input = self.ui.text_input(id).map(|(field, caret)| {
            let (_, scale) = self.ui.metrics(id).unwrap();
            (field, caret, scale)
        });
        self.platform.text_input(id, input, cancel);
    }

    fn uncreated(&self) -> Option<WindowId> {
        if self.ui.exiting() {
            return None;
        }
        self.ui.windows().find(|id| !self.windows.contains(id))
    }

    fn destroy_undeclared(&mut self) {
        let mut index = 0;
        while index < self.windows.len() {
            let id = self.windows[index];
            if self.ui.declares(id) {
                index += 1;
            } else {
                self.windows.remove(index);
                self.hidden.retain(|(window, _)| *window != id);
                self.platform.destroy(id);
            }
        }
    }

    /// Creates a hidden window. The first window takes the application's size and placement
    /// unless it declares its own.
    fn create(&mut self, id: WindowId) {
        let first = !std::mem::replace(&mut self.started, true);
        let (size, placement) = self.ui.window(id).created;
        let style = self.ui.window_style(id).unwrap();
        let title = self.ui.title(id).unwrap_or(&self.app.title).to_string();
        let size = size.unwrap_or(Vector2::new(self.app.width, self.app.height));
        let placement = placement.or(self.app.placement.filter(|_| first));
        self.windows.push(id);
        let spec = WindowSpec {
            title,
            size,
            placement,
            style,
        };
        self.platform.create(id, spec);
        let maximized = placement.is_some_and(|placement| placement.maximized);
        self.hidden.push((id, maximized));
    }

    /// Takes the client size, scale and caption bounds before layout resolves requests.
    fn refresh(&mut self, id: WindowId) {
        if !self.windows.contains(&id) {
            return;
        }
        let (pixels, scale) = self.platform.refresh(id);
        self.ui.set_scale(id, scale);
        self.ui.resize(id, pixels / scale);
        self.sync_caption(id);
    }

    /// Brings the window a `Context::activate` request asks for to the foreground.
    fn activate(&mut self) {
        if let Some(id) = self.ui.take_activation()
            && self.windows.contains(&id)
        {
            self.platform.activate(id);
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
                .or_else(|| self.windows.first().copied());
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
            if !self.windows.contains(&owner)
                || self.hidden.iter().any(|&(id, _)| id == owner)
                || self.platform.dialog_open(owner)
            {
                self.waiting.push((owner, request));
            } else {
                self.platform.show_dialog(owner, request);
            }
        }
    }

    /// Applies a change to a window's declared style.
    fn sync_style(&mut self, id: WindowId) -> bool {
        self.ui
            .window_style(id)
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
    /// reports its accessibility changes, so clients that see the changes see the title. Returns
    /// what drawing did and whether another frame is needed.
    fn present(&mut self, id: WindowId) -> (Drawn, bool) {
        let drawn = self.render(id, true);
        self.platform
            .set_theme(id, self.ui.dark(), self.ui.caption_color(id));
        let title = self.ui.title(id).unwrap_or(&self.app.title);
        self.platform.set_title(id, title);
        self.platform.raise(id);
        drawn
    }

    /// Draws and presents a window's frame if one is needed. Returns what drawing did and `true`
    /// if another frame is needed immediately.
    fn render(&mut self, id: WindowId, create: bool) -> (Drawn, bool) {
        if self.ui.exiting() || !self.windows.contains(&id) {
            return (Drawn::Skipped, false);
        }
        let Some((size, scale)) = self.ui.metrics(id) else {
            self.ui.prepare();
            return (Drawn::Skipped, false);
        };
        // A minimized window has no area.
        if size.x <= 0.0 || size.y <= 0.0 {
            return (Drawn::Skipped, false);
        }
        // The view can stop declaring the window, which is destroyed before the next frame.
        if !self.ui.declares(id) || !self.ui.needs_frame(id) && self.platform.has_surface(id) {
            return (Drawn::Skipped, false);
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
        match drawn {
            Drawn::Presented => {
                let submitted = ui.submitted(id);
                // A drawing can change the next wake after the frame's tick.
                platform.set_deadline(ui.deadline());
                platform.publish(id, submitted, scale);
                // A frame can move content under a stationary pointer.
                platform.cursor(id, ui.cursor(id));
            }
            Drawn::Skipped => return (drawn, false),
            Drawn::Lost => ui.discard(id),
        }
        // Presenting waits for the display, which paces animation frames.
        let more = ui.needs_frame(id) || ui.animating();
        (drawn, more)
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
