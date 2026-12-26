mod effects;
mod popups;
mod scroll;
mod text;

use super::*;
use scroll::*;
use std::sync::Arc;
use text::*;

/// Identifies a declared window for as long as it is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WindowId(pub u32);

pub(crate) type EditorId = (NodeId, u64);

/// The editor owns the composition. Moving its caret or changing DPI only repositions it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct TextInput {
    pub editor: EditorId,
    pub caret: Rect,
    pub scale: f32,
}

/// The window-independent part of a running component: view, retained trees, layout, and input.
///
/// Per-window calls ignore an id the view no longer declares. Calls whose outcome depends on
/// which windows exist (`event`, `declares`, `on_close`, `end_session`) bring the view up to date
/// before resolving the id, since a message can remove or reorder windows before the next frame.
pub(crate) struct Ui<C: Component> {
    /// `None` once [`end`](Self::end) has taken it.
    component: Option<C>,
    text_system: TextSystem,
    queue: Queue<C::Message>,
    executor: Executor,
    ids: Ids,
    pub clipboard: Rc<dyn Clipboard>,
    /// The root component's theme as of the last view.
    theme: Theme,
    /// Whether the system uses the dark app mode, and its high contrast colors if it is on.
    system_dark: bool,
    high_contrast: Option<theme::SystemColors>,
    /// The palette roles resolve to: the high contrast colors, or the theme's palette for the
    /// system mode.
    palette: ActivePalette,
    /// Whether the system allows animation.
    animate: bool,
    /// System settings shared by the windows. Each window keeps its own blink clock.
    blink_interval: Option<Duration>,
    blink_timeout: Option<Duration>,
    requests: Requests,
    /// Text fields whose selection may have changed since it was last reported.
    selections: Vec<(usize, NodeId)>,
    /// Layout can move focus while building popups. Finish those edits with the requests,
    /// after discarding compositions covered by explicit text ranges.
    departures: Vec<(WindowId, NodeId)>,
    windows: Vec<WindowState>,
    next_window: u32,
    stale_view: bool,
    stale_sessions: bool,
    /// A rebuild or layout can change the editor or caret without an input event.
    pub stale_text_input: bool,
    /// Hover and focus handlers to call for changes found when a frame is submitted, such as
    /// geometry that moved under a still pointer or a focused element the view removed, called
    /// with the requests.
    reports: Vec<Box<dyn FnOnce()>>,
}

/// Where the system draws in a title bar with content, in device-independent pixels from the top
/// right of the client area.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Caption {
    /// What the top of a maximized window has above the monitor.
    pub top: f32,
    /// The bottom of the system buttons.
    pub bottom: f32,
    /// The width of the system buttons.
    pub width: f32,
}

/// A declared window: its retained tree, layout, and input.
pub(crate) struct WindowState {
    id: WindowId,
    key: Option<Key>,
    /// The client size and placement declared for creating the window.
    pub created: (Option<Vector2>, Option<Placement>),
    root: Option<Tree>,
    size: Vector2,
    pub caption: Caption,
    pub input: Input,
    painted: Vec<Target>,
    /// Focus in the page and in each open layer, in paint order.
    page_focus: Option<(NodeId, usize)>,
    popup_focus: Vec<(NodeId, Option<(NodeId, usize)>)>,
    scale: f32,
    blink: Blink,
    blink_due: bool,
    caret_bounds: Option<Rect>,
    painted_blink: bool,
    /// The nodes that asked to be arranged again at the next tick, each with the part of the
    /// window it could see.
    animated: Vec<(NodeId, Rect)>,
    /// Earliest time a drawing or fade requested another paint.
    repaint: Option<Instant>,
    /// Whether a text field has text not measured yet, which each tick measures more of.
    measuring: bool,
    /// Layout changed while some text was still estimated.
    check_visible_text: bool,
    /// A text field whose caret is scrolled into view after the next layout.
    caret_reveal: Option<NodeId>,
    /// Focus to reveal once layout has placed the element.
    focus_reveal: Option<NodeId>,
    tip: Tip,
    /// The laid out tips of the access keys the last frame showed.
    pub key_tips: Vec<Node>,
    /// The window title declared by the view, if any.
    title: Option<String>,
    /// The close request handler declared by the view, if any.
    on_close: Option<Callback<Placement>>,
    style: WindowStyle,
    /// The accessibility snapshot last published, once assistive technology has asked for one.
    access: Option<Arc<AccessTree>>,
    /// The snapshot of the last painted frame, published when the frame is submitted.
    painted_access: Option<AccessTree>,
    /// The frames painted, which state fades compare to know whether a stack was in view.
    frames: u64,
    /// The host must apply the window style, title and theme even when minimized.
    pub stale_native: bool,
    stale_layout: bool,
    stale_frame: bool,
}

impl WindowState {
    fn restore_row_focus(&mut self, changes: &ContentChanges) {
        if let Some(list) = changes.removed_row {
            self.input.focus_stop((list, 0));
            self.input.remember(self.root.as_ref().unwrap());
        }
    }

    fn popup_area(&self) -> layout::PopupArea {
        layout::PopupArea {
            visible: Rect::new(0.0, self.caption.top, self.size.x, self.size.y),
            buttons: Rect::new(
                self.size.x - self.caption.width,
                0.0,
                self.size.x,
                self.caption.bottom,
            ),
        }
    }

    /// Whether the window has area to lay out and draw; a minimized window has none.
    fn has_area(&self) -> bool {
        self.size.x > 0.0 && self.size.y > 0.0
    }

    fn repaint_due(&self, now: Instant) -> bool {
        self.repaint.is_some_and(|at| at <= now)
    }

    fn new(id: WindowId) -> Self {
        Self {
            id,
            key: None,
            created: (None, None),
            root: None,
            size: Vector2::zero(),
            caption: Caption::default(),
            input: Input::default(),
            painted: Vec::new(),
            page_focus: None,
            popup_focus: Vec::new(),
            scale: 1.0,
            blink: Blink::default(),
            blink_due: false,
            caret_bounds: None,
            painted_blink: false,
            animated: Vec::new(),
            repaint: None,
            measuring: false,
            check_visible_text: false,
            caret_reveal: None,
            focus_reveal: None,
            tip: Tip::default(),
            key_tips: Vec::new(),
            title: None,
            on_close: None,
            style: WindowStyle::default(),
            access: None,
            painted_access: None,
            frames: 0,
            stale_native: true,
            stale_layout: true,
            stale_frame: true,
        }
    }

    /// Follows the element whose tooltip should show. A shown tooltip hides when the pointer
    /// leaves; moving straight to another element with a tooltip shows its tooltip at once.
    fn sync_tip(&mut self) {
        let id = self.input.tooltip();
        if id == self.tip.id {
            return;
        }
        let shown = self.tip.shown;
        self.tip = Tip {
            id,
            shown: shown && id.is_some(),
            ..Tip::default()
        };
        if shown {
            self.stale_layout = true;
        }
    }
}

impl<C: Component> Ui<C> {
    fn index(&self, id: WindowId) -> usize {
        self.find(id).unwrap()
    }

    /// The position of a window, or `None` once the view no longer declares it. The host's native
    /// window outlives it until the next frame, so per-window calls ignore such a window.
    fn find(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|window| window.id == id)
    }

    /// Creates the core for a window whose clock reads `now`. Tasks call `waker`, from any
    /// thread, when the host should call [`tick`](Self::tick).
    pub fn new(
        text_system: TextSystem,
        component: C,
        now: Instant,
        waker: Waker,
        (blink, timeout, animate): (Option<Duration>, Option<Duration>, bool),
    ) -> Self {
        let mut ui = Self {
            component: Some(component),
            text_system,
            queue: Rc::default(),
            executor: Executor::new(now, waker),
            ids: Ids::default(),
            clipboard: Rc::new(RefCell::new(None::<String>)),
            theme: Theme::FLUENT,
            system_dark: false,
            high_contrast: None,
            palette: ActivePalette {
                colors: Palette::LIGHT,
                high_contrast: false,
            },
            animate,
            blink_interval: None,
            blink_timeout: None,
            requests: Requests::default(),
            selections: Vec::new(),
            departures: Vec::new(),
            windows: Vec::new(),
            next_window: 0,
            stale_view: true,
            stale_sessions: false,
            stale_text_input: false,
            reports: Vec::new(),
        };
        ui.set_caret_blink(blink, timeout);
        let mut context = Context::new(&ui.executor, &ui.queue, &ui.requests, ui.animate);
        ui.component.as_mut().unwrap().start(&mut context);
        ui.update();
        ui.prepare();
        ui
    }

    /// Advances the window's clock, runs tasks that are ready, delivers their messages, and
    /// brings the tree and caret blink up to date.
    pub fn tick(&mut self, now: Instant) {
        if self.requests.exit.get() {
            return;
        }
        self.turn(now);
        if self.exiting() {
            return;
        }
        self.prepare();
        // One batch of measurement per tick, however many fields and windows are measuring.
        let mut batch = true;
        for w in 0..self.windows.len() {
            self.windows[w].sync_tip();
            if self.windows[w].tip.id.is_some() && !self.windows[w].tip.shown {
                let now = self.executor.now();
                if now
                    >= *self.windows[w]
                        .tip
                        .due
                        .get_or_insert(now + theme::TOOLTIP_DELAY)
                {
                    self.windows[w].tip.shown = true;
                    self.windows[w].stale_layout = true;
                    self.layout(w);
                }
            }
            if self.windows[w].measuring {
                self.measure(w, &mut batch);
            }
            if !self.windows[w].animated.is_empty() {
                self.rearrange(w);
            }
            let window = &mut self.windows[w];
            if window.repaint_due(self.executor.now()) {
                // The frame stays stale until painted, even if the host skips it.
                window.repaint = None;
                window.stale_frame = true;
            }
        }
        self.sync_blink();
    }

    /// Brings each window's caret blink up to date with its focus and the clock, without running
    /// tasks. Requests settled after a tick can move the caret, so the host calls this before
    /// waiting, to wait for the blink's next deadline.
    pub fn sync_blink(&mut self) {
        for w in 0..self.windows.len() {
            let caret = self.blinking_caret(w);
            let window = &mut self.windows[w];
            if window.blink.tick(
                caret,
                self.executor.now(),
                self.blink_interval,
                self.blink_timeout,
            ) && window.caret_bounds.is_some()
            {
                window.blink_due = true;
            }
        }
    }

    /// The declared windows, in declaration order.
    pub fn windows(&self) -> impl Iterator<Item = WindowId> + '_ {
        self.windows.iter().map(|window| window.id)
    }

    /// Whether the current view declares a window.
    pub fn declares(&mut self, id: WindowId) -> bool {
        self.prepare();
        self.find(id).is_some()
    }

    /// The state of a declared window.
    pub fn window(&self, id: WindowId) -> &WindowState {
        &self.windows[self.index(id)]
    }

    /// The state of a declared window.
    #[cfg(test)]
    pub fn window_mut(&mut self, id: WindowId) -> &mut WindowState {
        let w = self.index(id);
        &mut self.windows[w]
    }

    /// Whether the component called [`Context::exit`]. The host closes the window without
    /// drawing another frame.
    pub fn exiting(&self) -> bool {
        self.requests.exit.get()
    }

    /// Takes the file dialogs requested since the last call, except those whose futures were
    /// dropped. Returns none once the application is exiting.
    pub fn take_file_requests(&mut self) -> Vec<FileRequest> {
        let requests = std::mem::take(&mut *self.requests.files.borrow_mut());
        if self.requests.exit.get() {
            return Vec::new();
        }
        requests
            .into_iter()
            .filter(|request| !request.reply.state.lock().unwrap().cancelled)
            .collect()
    }

    /// The declared window with this key.
    pub fn window_with_key(&self, key: Key) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|window| window.key == Some(key))
            .map(|window| window.id)
    }

    /// Takes the window a `Context::activate` request asks for, once the view is up to date, if
    /// the view declares it.
    pub fn take_activation(&mut self) -> Option<WindowId> {
        let key = self.requests.activate.take()?;
        if self.requests.exit.get() {
            return None;
        }
        self.prepare();
        self.window_with_key(key)
    }

    /// Ends the app as [`Context::exit`] does, for a close request the view does not handle.
    pub fn exit(&mut self) {
        self.requests.exit.set(true);
    }

    /// Ends the app now, as [`Context::exit`] does, and returns the component so the caller can
    /// drop it without the host borrowed. Later calls return `None`.
    pub fn end(&mut self) -> Option<C> {
        self.requests.exit.set(true);
        self.component.take()
    }

    /// Ends the app for the end of the session: delivers a close request to every declared window
    /// that handles them and has a placement (a window not yet created has none), and the
    /// messages they raise, even after one asks to exit, since each window's state is saved only
    /// now. Returns the component as [`end`](Self::end) does.
    pub fn end_session(&mut self, placement: impl Fn(WindowId) -> Option<Placement>) -> Option<C> {
        self.component.as_ref()?;
        self.prepare();
        let component = self.component.as_mut()?;
        let requests: Vec<_> = self
            .windows
            .iter()
            .filter_map(|window| Some((window.id, window.on_close.clone()?)))
            .collect();
        for (id, callback) in requests {
            if let Some(placement) = placement(id) {
                callback.call(placement);
            }
        }
        loop {
            let queued = self.queue.borrow_mut().pop_front();
            let Some(queued) = queued else {
                break;
            };
            let Some(message) = queued.wanted() else {
                continue;
            };
            let mut context =
                Context::new(&self.executor, &self.queue, &self.requests, self.animate);
            component.update(message, &mut context);
        }
        self.end()
    }

    /// The window title the view declares, if any.
    pub fn title(&self, id: WindowId) -> Option<&str> {
        let w = self.find(id)?;
        self.windows[w].title.as_deref()
    }

    /// The size limits and frame the view declares for a window.
    pub fn window_style(&self, id: WindowId) -> Option<WindowStyle> {
        let w = self.find(id)?;
        Some(self.windows[w].style)
    }

    /// Begins applying the native properties. A reentrant change marks them stale again.
    pub fn begin_window_sync(&mut self, id: WindowId) -> Option<WindowStyle> {
        let w = self.find(id)?;
        self.windows[w].stale_native = false;
        Some(self.windows[w].style)
    }

    /// The handler for a request to close the window, if the current view declares one and the
    /// application is not exiting.
    pub fn on_close(&mut self, id: WindowId) -> Option<Callback<Placement>> {
        self.prepare();
        let w = self.find(id)?;
        self.windows[w]
            .on_close
            .clone()
            .filter(|_| !self.requests.exit.get())
    }

    /// When the host should next call [`tick`](Self::tick) if nothing else wakes it.
    pub fn deadline(&self) -> Option<Instant> {
        let now = self.executor.now();
        // Animations normally advance with each presented frame; this keeps them going when a
        // frame is not presented.
        let frame = self.animating().then(|| now + Glide::FRAME);
        let windows = self.windows.iter().flat_map(|window| {
            let tip = window.tip.due.filter(|_| !window.tip.shown);
            let blink =
                if window.caret_bounds.is_some() || window.stale_frame || window.stale_layout {
                    window.blink.next
                } else {
                    None
                };
            let paint = window.repaint.filter(|&at| window.has_area() && at > now);
            [blink, tip, paint]
        });
        [self.executor.deadline(), frame]
            .into_iter()
            .chain(windows)
            .flatten()
            .min()
    }

    /// Allows or disables animation, following the system setting. Layouts and drawings read
    /// the setting, so a change arranges and paints every window again.
    pub fn set_animate(&mut self, animate: bool) {
        if self.animate == animate {
            return;
        }
        self.animate = animate;
        for w in 0..self.windows.len() {
            self.windows[w].stale_layout = true;
            self.layout(w);
            self.windows[w].stale_frame = true;
        }
    }

    /// Whether an animation needs another frame as soon as the display can show it, or text is
    /// still being measured, a batch each tick across all windows.
    pub fn animating(&self) -> bool {
        (self.windows.iter()).any(|window| {
            window.measuring
                || ((window.repaint_due(self.executor.now()) || !window.animated.is_empty())
                    && window.has_area())
        })
    }

    /// What would take a press at `point` instead of `element`, with its ancestors, innermost
    /// first: when the element neither is inside nor contains the content of the topmost popup or
    /// modal overlay, the element on top in that content, or the content itself if there is
    /// none; otherwise another element on top of the element. A popup's anchor is outside its
    /// content. A press reaches the element when the element on top is the element, contains it,
    /// or is inside it.
    #[cfg(feature = "testing")]
    pub fn covering(&self, id: WindowId, element: NodeId, point: Vector2) -> Option<Vec<NodeId>> {
        let window = &self.windows[self.find(id)?];
        let root = window.root.as_ref()?;
        root.find(element)?;
        let (layer, target) = window.input.on_top(point, root);
        let holds = |inner: NodeId, outer: NodeId| {
            root.path(inner)
                .is_some_and(|path| path.iter().any(|node| node.id == outer))
        };
        let cover = match layer.filter(|layer| {
            root.find(*layer)
                .and_then(Node::popup_content)
                .is_none_or(|content| !holds(element, content.id) && !holds(content.id, element))
        }) {
            // The element on top in the topmost layer, or the layer's content around it.
            Some(layer) => {
                let content = root.find(layer)?.popup_content()?.id;
                target
                    .filter(|target| holds(*target, content))
                    .unwrap_or(content)
            }
            None => target.filter(|target| !holds(element, *target) && !holds(*target, element))?,
        };
        Some(
            root.path(cover)?
                .into_iter()
                .rev()
                .map(|node| node.id)
                .collect(),
        )
    }

    /// Whether a window's text is still being measured, a batch each tick.
    #[cfg(feature = "testing")]
    pub fn measuring(&self) -> bool {
        self.windows.iter().any(|window| window.measuring)
    }

    /// Sets the client size in device-independent pixels.
    pub fn resize(&mut self, id: WindowId, size: Vector2) {
        let Some(w) = self.find(id) else {
            return;
        };
        if self.windows[w].size != size {
            self.windows[w].size = size;
            self.windows[w].stale_layout = true;
        }
    }

    /// A declared window's client size in device-independent pixels and its scale.
    pub fn metrics(&self, id: WindowId) -> Option<(Vector2, f32)> {
        let window = &self.windows[self.find(id)?];
        Some((window.size, window.scale))
    }

    /// Sets the device pixels per device-independent pixel, which layout rounds bounds to.
    pub fn set_scale(&mut self, id: WindowId, scale: f32) {
        let Some(w) = self.find(id) else {
            return;
        };
        if self.windows[w].scale != scale {
            self.windows[w].scale = scale;
            self.windows[w].stale_layout = true;
        }
    }

    /// Sets where the system draws in a title bar with content, which the content leaves clear.
    /// Other windows have the default.
    pub fn set_caption(&mut self, id: WindowId, caption: Caption) {
        let Some(w) = self.find(id) else {
            return;
        };
        if self.windows[w].caption != caption {
            self.windows[w].caption = caption;
            self.windows[w].stale_layout = true;
        }
    }

    /// Whether a press at `point` in the last submitted frame moves the window: in the title bar,
    /// where neither a control nor a popup is.
    pub fn drags_window(&self, id: WindowId, point: Vector2) -> bool {
        self.find(id)
            .is_some_and(|w| self.windows[w].input.drags_window(point))
    }

    /// The color behind the system buttons of a title bar with content: the background the content
    /// is drawn over. High contrast keeps the system's.
    pub fn caption_color(&self, id: WindowId) -> Option<Rgba> {
        let style = self.window_style(id)?;
        (style.title_bar && !self.palette.high_contrast).then_some(self.palette.background)
    }

    /// Requests a frame without changing the view or layout, for example after `WM_PAINT`.
    pub fn invalidate(&mut self, id: WindowId) {
        let Some(w) = self.find(id) else {
            return;
        };
        self.windows[w].stale_frame = true;
    }

    /// Follows the system app mode and high contrast colors.
    pub fn set_appearance(&mut self, dark: bool, high_contrast: Option<theme::SystemColors>) {
        let was_dark = self.dark();
        self.system_dark = dark;
        self.high_contrast = high_contrast;
        self.sync_palette();
        // The system title bar follows app mode independently of the content palette.
        if self.dark() != was_dark {
            for window in &mut self.windows {
                window.stale_native = true;
            }
        }
    }

    /// Whether the theme's appearance, or the system app mode it follows, is dark. Title bars
    /// follow it.
    pub fn dark(&self) -> bool {
        match self.theme.appearance {
            Appearance::System => self.system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// Selects the colors that roles resolve to, repainting if they changed.
    fn sync_palette(&mut self) {
        let colors = match self.high_contrast {
            Some(colors) => Palette::high_contrast(colors),
            None if self.dark() => self.theme.dark.clone(),
            None => self.theme.light.clone(),
        };
        let palette = ActivePalette {
            colors,
            high_contrast: self.high_contrast.is_some(),
        };
        if self.palette != palette {
            self.palette = palette;
            for window in &mut self.windows {
                window.stale_native = true;
                window.stale_frame = true;
            }
        }
    }

    pub fn needs_frame(&self, id: WindowId) -> bool {
        let Some(w) = self.find(id) else {
            return false;
        };
        let window = &self.windows[w];
        window.has_area()
            && (self.stale_view || window.stale_layout || window.stale_frame || window.blink_due)
    }

    /// The pointer's shape, or `None` when the pointer is outside the window.
    pub fn cursor(&self, id: WindowId) -> Option<Cursor> {
        let w = self.find(id)?;
        let window = &self.windows[w];
        window.input.cursor(window.root.as_ref())
    }

    /// Moves the clock forward to `now` without running tasks. The host calls this before
    /// applying input, so that timers the input starts and layouts it changes measure from the
    /// input rather than from the last [`tick`](Self::tick), which is seconds old after the
    /// window has been idle.
    pub fn advance(&mut self, now: Instant) {
        self.executor.advance(now);
    }

    /// Delivers the queued messages, polls the tasks that are ready once, and delivers the
    /// messages they complete with. Work this raises waits for the next call, so a chain of
    /// messages or a task that keeps waking does not starve input and drawing;
    /// [`busy`](Self::busy) tells the host to call again after handling them.
    pub fn update(&mut self) {
        self.turn(self.executor.now());
    }

    fn turn(&mut self, now: Instant) {
        self.deliver();
        if !self.exiting() {
            self.executor.run(now);
            self.deliver();
        }
    }

    pub fn deliver(&mut self) {
        let messages = std::mem::take(&mut *self.queue.borrow_mut());
        for queued in messages {
            if self.requests.exit.get() {
                return;
            }
            // Checked here, not when taken: an earlier message in the batch may drop the task.
            let Some(message) = queued.wanted() else {
                continue;
            };
            let mut context =
                Context::new(&self.executor, &self.queue, &self.requests, self.animate);
            self.component
                .as_mut()
                .unwrap()
                .update(message, &mut context);
            self.stale_view = true;
            self.stale_text_input = true;
        }
    }

    /// Whether messages, tasks, or an activation request are waiting for another
    /// [`update`](Self::update) or frame.
    pub fn busy(&self) -> bool {
        !self.requests.exit.get()
            && (!self.queue.borrow().is_empty()
                || self.executor.busy()
                || self.has_requests()
                || !self.requests.files.borrow().is_empty()
                || self.requests.activate.get().is_some())
    }

    /// Brings the retained trees and layouts up to date.
    pub fn prepare(&mut self) {
        self.prepare_view();
        for w in 0..self.windows.len() {
            self.layout(w);
        }
        if std::mem::take(&mut self.stale_sessions) {
            settle_sessions(
                self.windows
                    .iter()
                    .filter_map(|window| window.root.as_deref()),
            );
        }
    }

    /// Brings the window declarations up to date before the host supplies their sizes.
    pub fn prepare_view(&mut self) {
        if self.exiting() {
            return;
        }
        if self.stale_view {
            self.stale_view = false;
            let mut context = ViewContext::new(&self.queue);
            let component = self.component.as_ref().unwrap();
            let element = component.view(&mut context);
            if *component.theme() != self.theme {
                self.theme = component.theme().clone();
                self.sync_palette();
            }
            self.reconcile_windows(element);
        }
    }

    /// Matches the declared windows with the existing ones by key, or by position among those
    /// without one, creating and dropping windows to follow the declaration.
    fn reconcile_windows(&mut self, element: Element) {
        let declared = match element.kind {
            Kind::Windows(windows) => windows,
            Kind::Window(window) => vec![*window],
            _ => vec![WindowData {
                content: element,
                title_bar: None,
                key: None,
                title: None,
                on_close: None,
                size: None,
                placement: None,
                style: WindowStyle::default(),
            }],
        };
        self.ids.view += 1;
        self.stale_sessions = true;
        let mut take = match_siblings(std::mem::take(&mut self.windows), |w| w.key, "window");
        for data in &declared {
            let window = take(data.key).unwrap_or_else(|| {
                let id = WindowId(self.next_window);
                self.next_window += 1;
                let mut window = WindowState::new(id);
                window.created = (data.size, data.placement);
                window
            });
            self.windows.push(window);
        }
        for (w, data) in declared.into_iter().enumerate() {
            self.windows[w].key = data.key;
            self.reconcile_window(w, data);
        }
        if self.windows.is_empty() {
            self.requests.exit.set(true);
        }
    }

    /// Reconciles a window's tree with its declaration.
    fn reconcile_window(&mut self, w: usize, data: WindowData) {
        let window = &mut self.windows[w];
        let WindowData {
            mut content,
            title_bar,
            title,
            on_close,
            mut style,
            ..
        } = data;
        let framed = window.style.title_bar;
        style.title_bar = title_bar.is_some();
        (window.title, window.on_close, window.style) = (title, on_close, style);
        window.stale_native = true;
        let scope = Scope {
            enabled: true,
            metrics: &self.theme.metrics,
        };
        // Only a change of frame moves the content between levels. Otherwise the title bar
        // and body reconcile as ordinary children.
        let mut old = window.root.take().map(Tree::into_root);
        if let Some(mut title_bar) = title_bar {
            if !framed && let Some(body) = old.take() {
                let mut frame = reconcile(None, column().child(row()).into(), &mut self.ids, scope);
                frame.children.push(body);
                old = Some(frame);
            }
            let fill = Length::Fill(1.0);
            title_bar.width = fill;
            (content.width, content.height) = (fill, fill);
            content = column().child(row().child(title_bar)).child(content).into();
        } else if framed {
            old = old.and_then(|mut frame| frame.children.pop());
        }
        let root = reconcile(old, content, &mut self.ids, scope);
        window.root = Some(Tree::new(root, style.title_bar));
        if !window.has_area() {
            window.sync_modal_scope();
            // Layout cannot replace retained children yet. Retire their IME state before
            // another window lays out the same session.
            let root = window.root.as_mut().unwrap();
            if let Some(id) = window.input.focused()
                && root.action_target(id).is_none()
                && let Some((field, _)) = field_at(root, id)
            {
                field.discard_composition();
            }
        }
        window.stale_layout = true;
    }

    /// Brings a window's layout up to date.
    fn layout(&mut self, w: usize) {
        self.layout_pass(w, true);
    }

    // A panel can choose a width from its visible area. Scrolling to the caret or a text
    // range must not request another reveal if the scroll position changes that width.
    fn layout_pass(&mut self, w: usize, reveal_on_rewrap: bool) {
        if self.exiting() {
            return;
        }
        let window = &mut self.windows[w];
        // A window without area, such as a minimized one, shows nothing, and laying text out at
        // zero width would wrap every word. It is laid out once it has a size again.
        if !window.has_area() {
            return;
        }
        if window.stale_layout {
            // Layout can give focus to a newly built popup's first editor.
            self.stale_text_input = true;
            window.stale_layout = false;
            self.stale_sessions = true;
            let root = window.root.as_mut().unwrap();
            if window.style.title_bar {
                let strip = &mut root.children[0];
                strip.min_height = window.caption.bottom;
                let NodeKind::Stack(props, _) = &mut strip.kind else {
                    unreachable!()
                };
                props.padding.top = window.caption.top;
                props.padding.right = window.caption.width;
            }
            let fit = layout::Fit {
                text_system: &self.text_system,
                window: window.size.x,
                scale: window.scale,
            };
            layout::measure(root, window.size.x, &fit);
            let focused = window.input.focused();
            let mut realize = layout::Realize {
                component: self.component.as_ref().unwrap(),
                ids: &mut self.ids,
                metrics: &self.theme.metrics,
                fit,
                changes: ContentChanges {
                    focused,
                    ..Default::default()
                },
                wrap_widths: None,
                now: self.executor.now(),
                frame: false,
                animate: self.animate,
                requested: false,
                frames: Vec::new(),
                visible: Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y),
            };
            let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
            layout::arrange(root, bounds, &mut realize);
            let area = window.popup_area();
            // Arrangement descends into newly built popup content, including rows and panels.
            // Only then are all dialogs known and their focus targets placed.
            layout::arrange_popups(window.root.as_mut().unwrap(), area, &mut realize);
            if let Some(id) = window.settle_content(&realize.changes) {
                self.departures.push((window.id, id));
            }
            let root = window.root.as_mut().unwrap();
            let text = (window.tip.id)
                .filter(|_| window.tip.shown)
                .and_then(|id| root.find(id))
                .and_then(|node| Some((node.bounds, node.tooltip.clone()?)));
            window.tip.node = text.map(|(anchor, text)| {
                let scope = Scope {
                    enabled: true,
                    metrics: realize.metrics,
                };
                let mut node = reconcile(window.tip.node.take(), tooltip(text), realize.ids, scope);
                let width = theme::TOOLTIP_MAX_WIDTH.min(window.size.x);
                layout::measure(&mut node, width, &fit);
                let place =
                    area.place(|window| layout::place(anchor, &node, window, theme::POPUP_GAP));
                layout::arrange(&mut node, place, &mut realize);
                node
            });
            window.measuring = measuring(root);
            window.check_visible_text = window.measuring;
            if reveal_on_rewrap {
                window.reveal_after_rewrap(&realize);
            }
            window.animated = realize.frames;
            window.stale_frame = true;
        }

        if let Some(id) = window.focus_reveal.take()
            && window.input.focused() == Some(id)
        {
            self.reveal(w, id);
            self.layout_pass(w, reveal_on_rewrap);
        }
        if let Some(id) = self.windows[w].caret_reveal.take()
            && let Some(caret) = self.field_caret(w, id)
            && let Some((field, _)) = field_at(self.windows[w].root.as_mut().unwrap(), id)
        {
            // Include the field's padding so the first and last lines, and the ends of lines in
            // a field that scrolls horizontally, show their margins.
            let padding = field.padding();
            let rect = Rect::new(
                caret.left - padding.x,
                caret.top - padding.y,
                caret.right + padding.x,
                caret.bottom + padding.y,
            );
            self.reveal_field_rect(w, id, rect);
        }
    }

    /// Arranges again the nodes that requested a frame, layouts and gliding viewports, within the
    /// bounds they have; the rest of the window keeps its layout. Content they build lays the
    /// whole window out again, since it can declare and open popups.
    fn rearrange(&mut self, w: usize) {
        let window = &mut self.windows[w];
        let Some(component) = self.component.as_ref() else {
            return;
        };
        if window.stale_layout || !window.has_area() {
            return;
        }
        let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        let mut realize = layout::Realize {
            component,
            ids: &mut self.ids,
            metrics: &self.theme.metrics,
            fit: layout::Fit {
                text_system: &self.text_system,
                window: window.size.x,
                scale: window.scale,
            },
            changes: ContentChanges {
                focused: window.input.focused(),
                ..Default::default()
            },
            wrap_widths: None,
            now: self.executor.now(),
            frame: true,
            animate: self.animate,
            requested: false,
            frames: Vec::new(),
            visible: bounds,
        };
        let area = window.popup_area();
        let root = window.root.as_mut().unwrap();
        for (id, visible) in std::mem::take(&mut window.animated) {
            realize.visible = visible;
            layout::rearrange(root, id, area, &mut realize);
        }
        window.check_visible_text = window.measuring;
        window.reveal_after_rewrap(&realize);
        window.animated = realize.frames;
        window.stale_frame = true;
        window.restore_row_focus(&realize.changes);
        window.stale_layout = realize.changes.built;
        self.stale_text_input |= window.input.focused().is_some();
        if window.stale_layout || window.caret_reveal.is_some() {
            self.layout(w);
        }
    }

    /// A blink changes no geometry. Reconstruct every pixel in its outward-rounded rectangle
    /// from the background up, without reading the contents of a rotating back buffer.
    /// Every other pixel change must invalidate the frame. A callback can change its output
    /// without invalidation, so overlap with one requires a full paint. A repair reuses the
    /// frame number only with fades at rest and publishes no new hit targets or access tree.
    pub fn paint_retained(&mut self, id: WindowId, surface: &Surface) -> Option<[i32; 4]> {
        self.prepare();
        let w = self.find(id)?;
        let window = &mut self.windows[w];
        if window.blink_due
            && !window.stale_frame
            && !window.stale_layout
            && !window.repaint_due(self.executor.now())
            && let Some(rect) = window.caret_bounds
        {
            let scale = window.scale;
            let left = (rect.left * scale).floor().max(0.0);
            let top = (rect.top * scale).floor().max(0.0);
            let right = (rect.right * scale)
                .ceil()
                .min((window.size.x * scale).round());
            let bottom = (rect.bottom * scale)
                .ceil()
                .min((window.size.y * scale).round());
            if left < right && top < bottom {
                let damage = Rect::new(left / scale, top / scale, right / scale, bottom / scale);
                if paint::calls_app(window.root.as_ref().unwrap(), damage) {
                    self.paint(id, surface);
                    return None;
                }
                window.blink_due = false;
                window.painted_blink = true;
                surface.clip(damage, &mut || self.paint_tree(w, surface, Some(damage)));
                return Some([left as i32, top as i32, right as i32, bottom as i32]);
            }
        }
        self.paint(id, surface);
        None
    }

    /// Draws the current tree and records its hit-test geometry for [`submitted`](Self::submitted).
    pub fn paint(&mut self, id: WindowId, surface: &Surface) {
        self.prepare();
        let Some(w) = self.find(id) else {
            return;
        };
        self.prepare_visible_text(w);
        let window = &mut self.windows[w];
        window.stale_frame = false;
        window.blink_due = false;
        window.painted_blink = false;
        window.painted.clear();
        window.painted_access = None;
        window.frames += 1;
        // A window without area is not laid out, so its frame is empty.
        if !window.has_area() {
            surface.clear(self.palette.background);
            return;
        }
        let root = window.root.as_ref().unwrap();
        let clip = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        let keys = collect_targets(root, clip, &mut window.painted, window.input.access_mode);
        // Key tips show the access keys input takes: those of the topmost layer. An ended UI
        // keeps the tips it last laid out, as it keeps the rest of its last tree.
        let area = window.popup_area();
        let old = std::mem::take(&mut window.key_tips);
        window.key_tips = match &self.component {
            _ if !window.input.access_mode => Vec::new(),
            None => old,
            Some(component) => {
                let mut realize = layout::Realize {
                    component,
                    ids: &mut self.ids,
                    metrics: &self.theme.metrics,
                    fit: layout::Fit {
                        text_system: &self.text_system,
                        window: window.size.x,
                        scale: window.scale,
                    },
                    changes: ContentChanges::default(),
                    wrap_widths: None,
                    now: self.executor.now(),
                    frame: false,
                    animate: self.animate,
                    requested: false,
                    frames: Vec::new(),
                    visible: clip,
                };
                key_tips(keys, old, area, &mut realize)
            }
        };
        self.paint_tree(w, surface, None);
        if self.windows[w].access.is_some() {
            self.windows[w].painted_access = Some(self.build_access(w));
        }
    }

    fn paint_tree(&mut self, w: usize, surface: &Surface, damage: Option<Rect>) {
        let window = &mut self.windows[w];
        let root = window.root.as_ref().unwrap();
        let clip = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        let painter = paint::Painter {
            surface,
            palette: &self.palette,
            metrics: &self.theme.metrics,
            input: &window.input,
            component: self
                .component
                .as_ref()
                .map(|component| component as &dyn Any),
            caret: window.blink.visible(),
            caret_bounds: Cell::new(None),
            damage,
            now: self.executor.now(),
            frame: window.frames,
            scale: window.scale,
            animate: self.animate,
            // A caret repair skips drawings, so it cannot renew their requests.
            repaint: Cell::new(window.repaint.filter(|_| damage.is_some())),
            clip: Cell::new(clip),
        };
        let overlays = window.tip.node.iter().chain(&window.key_tips);
        window.repaint = painter.paint(root, overlays);
        // The system buttons show through even over popups. Keep the cutout inside the same
        // damage clip as the rest of the frame, including on a rotating back buffer.
        let buttons = intersect(window.popup_area().buttons, damage.unwrap_or(clip));
        if buttons.width() > 0.0 && buttons.height() > 0.0 {
            surface.clip(buttons, &mut || surface.clear(Rgba::TRANSPARENT));
        }
        if damage.is_none() {
            window.caret_bounds = painter.caret_bounds.get();
        }
    }

    /// Publishes the geometry of the last painted frame once it has been submitted. Once
    /// assistive technology has asked for a snapshot, also returns the frame's snapshot and what
    /// changed since the last one.
    pub fn submitted(&mut self, id: WindowId) -> Option<(Arc<AccessTree>, Vec<AccessEvent>)> {
        let w = self.find(id)?;
        let window = &mut self.windows[w];
        if std::mem::take(&mut window.painted_blink) {
            return None;
        }
        let root = window.root.as_ref().unwrap();
        let targets = std::mem::take(&mut window.painted);
        let title_bar = window.style.title_bar.then(|| root.children[0].bounds);
        if window
            .input
            .submitted(targets, title_bar, root, &mut self.reports)
        {
            window.stale_frame = true;
        }
        let tree = self.windows[w].painted_access.take()?;
        let events = tree.changes(self.windows[w].access.as_ref().unwrap());
        let tree = Arc::new(tree);
        self.windows[w].access = Some(Arc::clone(&tree));
        Some((tree, events))
    }

    /// Discards the last painted frame after drawing or presentation failed.
    pub fn discard(&mut self, id: WindowId) {
        let Some(w) = self.find(id) else {
            return;
        };
        self.windows[w].painted.clear();
        self.windows[w].painted_access = None;
        self.windows[w].stale_frame = true;
    }

    /// The last published accessibility snapshot. The first call builds one from the current
    /// layout; from then on, each painted frame builds one, published when it is submitted.
    pub fn access(&mut self, id: WindowId) -> Option<Arc<AccessTree>> {
        self.prepare();
        let w = self.find(id)?;
        if self.windows[w].access.is_none() {
            self.prepare_visible_text(w);
            self.windows[w].access = Some(Arc::new(self.build_access(w)));
        }
        self.windows[w].access.clone()
    }

    fn build_access(&self, w: usize) -> AccessTree {
        let window = &self.windows[w];
        let root = window.root.as_ref().unwrap();
        let focused = window.input.focus().filter(|_| window.input.window_focused);
        let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        AccessTree::build(root, bounds, focused, window.access.as_deref())
    }

    #[cfg(all(feature = "testing", windows))]
    pub fn check_settled(&self, driven: Option<WindowId>, published: &Arc<AccessTree>) {
        for window in &self.windows {
            let root = window.root.as_ref().unwrap();
            let mut live = std::collections::HashSet::new();
            root.visit(&mut |node| {
                assert!(live.insert(node.id));
                if let NodeKind::List(list) = &node.kind
                    && !window.stale_layout
                {
                    assert_eq!(list.indices().count(), list.split(&node.children).1.len());
                    let mut previous = None;
                    for (index, row) in list.rows(&node.children) {
                        assert!(index < list.count && previous.is_none_or(|i| i < index));
                        if let ElementKey::Index(key) = row.key.unwrap() {
                            assert_eq!(key, index);
                        }
                        previous = Some(index);
                    }
                }
            });
            // A minimized window keeps the last submission until it has geometry again.
            if !window.has_area() || window.stale_layout {
                continue;
            }
            if let Some(id) = window.input.focused() {
                assert!(root.find(id).is_some_and(Node::is_focusable));
            }
            assert!(
                window
                    .popup_focus
                    .iter()
                    .map(|(id, _)| *id)
                    .eq(root.open_popups())
            );
            if driven == Some(window.id) {
                assert!(Arc::ptr_eq(window.access.as_ref().unwrap(), published));
                let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
                window.input.check_targets(root, bounds);
                for node in published.nodes.iter().skip(1) {
                    let id = split_link(node.id).map_or(node.id, |(id, _)| id);
                    assert!(live.contains(&id));
                }
            }
        }
    }

    #[cfg(test)]
    pub fn root(&self, id: WindowId) -> &Node {
        let w = self.index(id);
        self.windows[w].root.as_ref().unwrap()
    }

    /// The text of the shown tooltip and where it was placed.
    #[cfg(test)]
    pub fn shown_tooltip(&self, id: WindowId) -> Option<(String, Rect)> {
        let w = self.index(id);
        let node = self.windows[w].tip.node.as_ref()?;
        let NodeKind::Label { text, .. } = &node.children[0].kind else {
            unreachable!();
        };
        Some((text.string.clone(), node.bounds))
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn component(&self) -> &C {
        self.component.as_ref().unwrap()
    }

    #[cfg(test)]
    pub fn component_mut(&mut self) -> &mut C {
        self.stale_view = true;
        self.component.as_mut().unwrap()
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn queue(&self, message: C::Message) {
        self.queue.borrow_mut().push_back(Queued::new(message));
    }
}

/// The tooltip that is pending or shown.
#[derive(Default)]
struct Tip {
    id: Option<NodeId>,
    /// When the tooltip shows, set at the first tick after the pointer arrives.
    due: Option<Instant>,
    shown: bool,
    /// The laid out tooltip while it shows.
    node: Option<Node>,
}

/// Lays out the tip of each access key in the topmost layer of the frame, reusing
/// the nodes of `old`. Each is placed beside its element and kept within `area`.
fn key_tips(
    keys: Vec<(char, KeyTipPlacement, Rect)>,
    old: Vec<Node>,
    area: layout::PopupArea,
    realize: &mut layout::Realize,
) -> Vec<Node> {
    let mut old = old.into_iter();
    let scope = Scope {
        enabled: true,
        metrics: realize.metrics,
    };
    let mut tips = Vec::new();
    for (key, placement, bounds) in keys {
        let mut node = reconcile(old.next(), key_tip(key), realize.ids, scope);
        layout::measure(&mut node, area.visible.width(), &realize.fit);
        let Vector2 {
            x: width,
            y: height,
        } = node.desired;
        let center_x = (bounds.left + bounds.right) / 2.0;
        let center_y = (bounds.top + bounds.bottom) / 2.0;
        let (left, top) = match placement {
            KeyTipPlacement::Bottom => (center_x - width / 2.0, bounds.bottom),
            KeyTipPlacement::Top => (center_x - width / 2.0, bounds.top - height),
            KeyTipPlacement::Left => (bounds.left - width, center_y - height / 2.0),
            KeyTipPlacement::Right => (bounds.right, center_y - height / 2.0),
            KeyTipPlacement::Center => (center_x - width / 2.0, center_y - height / 2.0),
        };
        let bounds = area.place(|area| {
            let left = left.min(area.right - width).max(area.left);
            let top = top.min(area.bottom - height).max(area.top);
            Rect::from_xywh(left, top, width, height)
        });
        layout::arrange(&mut node, bounds, realize);
        tips.push(node);
    }
    tips
}
