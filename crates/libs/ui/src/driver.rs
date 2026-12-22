//! The turn driver: the order in which input, tasks, requests, windows, and frames are handled,
//! shared by every host. A [`Platform`] does quiet work under the driver's borrow and queues native
//! calls that can send messages; [`Shell::step`] performs them once the borrow is released, so
//! input they cause is applied reentrantly as nested steps. Input that arrives while the driver is
//! borrowed, such as during application code or a nested modal loop, waits in the inbox and is
//! applied in order before newer input once the driver is free.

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
    fn set_title(&mut self, id: WindowId, title: &str);
    fn set_style(&mut self, id: WindowId, style: WindowStyle);
    fn set_dark(&mut self, id: WindowId, dark: bool);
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
}

pub(crate) struct Driver<C: Component, P: Platform> {
    pub ui: Ui<C>,
    pub platform: P,
    app: Application,
    /// File dialogs waiting for their owner's open dialog to close.
    waiting: Vec<(WindowId, FileRequest)>,
    /// Whether a window was created, which takes the application's placement.
    started: bool,
    /// Whether the title bars of the existing windows are dark.
    dark: bool,
}

impl<C: Component, P: Platform> Shell<C, P> {
    pub fn new(ui: Ui<C>, platform: P, app: Application) -> Self {
        Self {
            driver: RefCell::new(Driver {
                ui,
                platform,
                app,
                waiting: Vec::new(),
                started: false,
                dark: false,
            }),
            inbox: RefCell::default(),
        }
    }

    /// Whether the driver is borrowed, by application code or the platform's quiet work.
    pub fn busy(&self) -> bool {
        self.driver.try_borrow_mut().is_err()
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

    /// Applies input now, after the input already waiting, unless the driver is busy.
    pub fn deliver(self: &Rc<Self>, id: WindowId, input: Input) {
        self.inbox.borrow_mut().push_back((id, input));
        self.drain();
    }

    /// Drops the input waiting for a window destroyed by other code and delivers `Destroyed`.
    pub fn destroyed(self: &Rc<Self>, id: WindowId) {
        self.inbox.borrow_mut().retain(|(window, _)| *window != id);
        self.deliver(id, Input::Destroyed);
    }

    /// Applies the waiting input in order, until the driver is busy again.
    fn drain(self: &Rc<Self>) {
        while !self.busy() {
            let Some((id, input)) = self.inbox.borrow_mut().pop_front() else {
                return;
            };
            self.apply(id, input);
        }
    }

    /// Runs tasks, follows the declared windows, and draws each window that needs a frame.
    pub fn frame(self: &Rc<Self>) -> Next {
        // Input received while the driver was busy is applied before the tasks it can affect.
        self.drain();
        // Tasks and timers run first, so focus they request is settled before drawing.
        self.step(Driver::tick);
        self.settle();
        self.sync_windows();
        self.step(Driver::sync_dark);
        self.step(Driver::activate);
        self.step(Driver::show_dialogs);
        self.step(Driver::sync_blink);
        let mut more = false;
        let mut index = 0;
        loop {
            let (id, hidden) = {
                let driver = self.driver.borrow();
                let Some(window) = driver.ui.hosted.get(index) else {
                    break;
                };
                (window.id, window.pending_show.is_some())
            };
            self.step(|driver| driver.sync_style(id));
            let (drawn, again) = self.step(|driver| driver.present(id, true));
            more |= again;
            if hidden {
                self.reveal(id, drawn);
            }
            // Calls can remove windows; the next window is the one after this one.
            let driver = self.driver.borrow();
            index = (driver.ui.hosted.iter().position(|window| window.id == id))
                .map_or(index, |i| i + 1);
        }
        // Work left for another turn runs after pending input is handled and the frame is drawn,
        // as does input received while the driver was busy in this frame.
        let driver = self.driver.borrow();
        more |= driver.ui.busy() || !self.inbox.borrow().is_empty();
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
            for window in std::mem::take(&mut driver.ui.hosted) {
                driver.destroy(window);
            }
        });
    }

    /// Resolves focus and text requests until none remain.
    fn settle(self: &Rc<Self>) {
        while self.step(Driver::settle_once) {}
    }

    /// Destroys the windows the view no longer declares and creates the ones it newly declares.
    fn sync_windows(self: &Rc<Self>) {
        loop {
            // Destroying a window can activate another, whose messages need the driver.
            self.step(Driver::destroy_undeclared);
            let added = self.step(|driver| {
                let ui = &driver.ui;
                (!ui.exiting())
                    .then(|| ui.windows().find(|id| !ui.hosts(*id)))
                    .flatten()
            });
            // Creating a window runs the application's handlers, which can change the windows.
            match added {
                Some(id) => self.open(id),
                None => return,
            }
        }
    }

    /// Creates a window, sizes and places it as declared, and shows it after drawing its first
    /// frame, so the system never shows an unpainted window.
    fn open(self: &Rc<Self>, id: WindowId) {
        self.step(|driver| driver.create(id));
        self.step(|driver| driver.created(id));
        self.settle();
        let (drawn, _) = self.step(|driver| driver.present(id, true));
        self.reveal(id, drawn);
    }

    /// Shows a window created hidden once a frame is drawn without losing the device, after the
    /// calls that drawing made, unless they removed the window. A window whose frame was lost stays
    /// hidden until a later frame presents.
    fn reveal(self: &Rc<Self>, id: WindowId, drawn: Drawn) {
        if matches!(drawn, Drawn::Lost) {
            return;
        }
        self.step(|driver| {
            let Driver { ui, platform, .. } = driver;
            if !ui.exiting()
                && ui.declares(id)
                && let Some(window) = ui.hosted.iter_mut().find(|window| window.id == id)
                && let Some(maximized) = window.pending_show.take()
            {
                platform.show(id, maximized);
            }
        });
    }

    /// Applies input, unless its window is gone.
    fn apply(self: &Rc<Self>, id: WindowId, input: Input) {
        let known = self.step(|driver| {
            let known = driver.ui.hosts(id);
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
                self.step(|driver| {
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
                driver.ui.hosted.retain(|window| window.id != id);
                driver.platform.forget(id);
            }),
        }
    }

    /// Applies an event and its callbacks, makes its capture changes, then brings the component
    /// up to date and settles its requests.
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
        self.settle();
    }
}

impl<C: Component, P: Platform> Driver<C, P> {
    /// Matches the palette and title bars to the system high contrast theme or app mode.
    pub fn appearance(&mut self) {
        let (dark, high_contrast) = self.platform.appearance();
        self.ui.set_appearance(dark, high_contrast);
        self.sync_dark();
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
    /// handler, which can request focus again. Returns whether there were any.
    fn settle_once(&mut self) -> bool {
        let Some(requests) = self.ui.resolve_requests() else {
            return false;
        };
        for call in requests.calls {
            call();
        }
        self.ui.update();
        // A request that edits a composing field commits the composition, which the IME must
        // discard. Focus moving off a field also cancels it, which each window's sync sees.
        for index in 0..self.ui.hosted.len() {
            let id = self.ui.hosted[index].id;
            self.text_input(id, requests.cancel.contains(&id));
        }
        true
    }

    fn text_input(&mut self, id: WindowId, cancel: bool) {
        let input = self.ui.text_input(id).map(|(field, caret)| {
            let (_, scale) = self.ui.metrics(id).unwrap();
            (field, caret, scale)
        });
        self.platform.text_input(id, input, cancel);
    }

    fn destroy_undeclared(&mut self) {
        let mut index = 0;
        while index < self.ui.hosted.len() {
            let id = self.ui.hosted[index].id;
            if self.ui.declares(id) {
                index += 1;
            } else {
                let window = self.ui.hosted.remove(index);
                self.destroy(window);
            }
        }
    }

    fn destroy(&mut self, mut window: HostedWindow) {
        window.save_placement(&self.platform);
        self.platform.destroy(window.id);
    }

    pub fn end_session(&mut self) -> Option<C> {
        let component = self.ui.end_session()?;
        // Windows may end the process as soon as WM_ENDSESSION returns. The normal
        // destruction path can still run, so consume the same handlers here.
        for window in &mut self.ui.hosted {
            window.save_placement(&self.platform);
        }
        Some(component)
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
        self.ui.host(id, placement.is_some_and(|p| p.maximized));
        let spec = WindowSpec {
            title,
            size,
            placement,
            style,
        };
        self.platform.create(id, spec);
    }

    /// Takes the size and scale of a new window, which its placement can move to a monitor with
    /// another DPI.
    fn created(&mut self, id: WindowId) {
        let (pixels, scale) = self.platform.refresh(id);
        self.ui.set_scale(id, scale);
        self.ui.resize(id, pixels / scale);
        let dark = self.ui.dark();
        self.platform.set_dark(id, dark);
    }

    /// Matches the title bars to the theme's appearance after it or the system app mode changes.
    fn sync_dark(&mut self) {
        let dark = self.ui.dark();
        if self.dark == dark {
            return;
        }
        self.dark = dark;
        for window in &self.ui.hosted {
            self.platform.set_dark(window.id, dark);
        }
    }

    /// Brings the window a `Context::activate` request asks for to the foreground.
    fn activate(&mut self) {
        if let Some(id) = self.ui.take_activation()
            && self.ui.hosts(id)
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
                .or_else(|| self.ui.hosted.first().map(|window| window.id));
            match owner {
                Some(owner) => self.waiting.push((owner, request)),
                None => FileState::complete(&request.state, Ok(None)),
            }
        }
        for (owner, request) in std::mem::take(&mut self.waiting) {
            if request.state.lock().unwrap().cancelled {
                continue;
            }
            if !self.ui.hosts(owner) {
                // The owner was removed before its dialog was shown.
                FileState::cancel(&request.state);
                FileState::complete(&request.state, Ok(None));
            } else if self.platform.dialog_open(owner) {
                self.waiting.push((owner, request));
            } else {
                self.platform.show_dialog(owner, request);
            }
        }
    }

    /// Applies a change to a window's declared style.
    fn sync_style(&mut self, id: WindowId) {
        if let Some(style) = self.ui.window_style(id) {
            self.platform.set_style(id, style);
        }
    }

    /// Draws a window's frame, then shows its title and reports its accessibility changes, so
    /// clients that see the changes see the title. Returns what drawing did and whether another
    /// frame is needed.
    fn present(&mut self, id: WindowId, create: bool) -> (Drawn, bool) {
        let drawn = self.render(id, create);
        let title = self.ui.title(id).unwrap_or(&self.app.title);
        self.platform.set_title(id, title);
        self.platform.raise(id);
        drawn
    }

    /// Draws and presents a window's frame if one is needed. Returns what drawing did and `true`
    /// if another frame is needed immediately.
    fn render(&mut self, id: WindowId, create: bool) -> (Drawn, bool) {
        if self.ui.exiting() || !self.ui.hosts(id) {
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
        self.ui.prepare();
        // The view can stop declaring the window, which is destroyed before the next frame.
        if !self.ui.declares(id) || !self.ui.needs_frame(id) && self.platform.has_surface(id) {
            return (Drawn::Skipped, false);
        }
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

    /// Delivers a close request to the application or ends it. An undeclared window is about to be
    /// destroyed, so closing it does nothing.
    fn close(&mut self, id: WindowId) {
        if !self.ui.declares(id) {
            return;
        }
        if let Some(callback) = self.ui.on_close(id) {
            callback.call(());
            self.ui.update();
        } else {
            self.ui.exit();
        }
    }
}

impl HostedWindow {
    fn save_placement(&mut self, platform: &impl Platform) {
        if self.pending_show.is_none()
            && let Some(save) = self.on_save_placement.take()
            && let Some(placement) = platform.placement(self.id)
        {
            save(placement);
        }
    }
}
