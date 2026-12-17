use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Identifies a declared window for as long as it is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WindowId(pub u32);

/// The window-independent part of a running component: view, retained trees, layout, and input.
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
    palette: Palette,
    /// Whether the system allows animation.
    animate: bool,
    /// The caret blink interval, which new windows start with.
    blink_interval: Option<Duration>,
    requests: Requests,
    /// Text fields whose selection may have changed since it was last reported.
    selections: Vec<(usize, NodeId)>,
    windows: Vec<WindowState>,
    next_window: u32,
    stale_view: bool,
    /// Hover and focus handlers to call for changes found when a frame is submitted, such as
    /// geometry that moved under a still pointer or a focused element the view removed, called
    /// with the requests.
    reports: Vec<Box<dyn FnOnce()>>,
}

/// What resolving application requests leaves for the host.
pub(crate) struct Resolved {
    /// Change and selection handlers to run without the host borrowed.
    pub calls: Vec<Box<dyn FnOnce()>>,
    /// Windows whose focused field committed its composition, so the IME must discard its own.
    pub cancel: Vec<WindowId>,
}

/// A declared window: its retained tree, layout, and input.
pub(crate) struct WindowState {
    id: WindowId,
    key: Option<Key>,
    /// The client size and placement declared for creating the window.
    pub created: (Option<Vector2>, Option<Placement>),
    root: Option<Node>,
    size: Vector2,
    pub input: Input,
    painted: Vec<Target>,
    /// Popups opened since the last view, which take focus once their content exists.
    opened: Vec<NodeId>,
    /// The modal overlays shown, in tree order, each with the focus to restore when it is removed.
    modals: Vec<(NodeId, Option<(NodeId, usize)>)>,
    scale: f32,
    blink: Blink,
    /// Whether any viewport has a glide.
    gliding: bool,
    /// Whether the last frame painted a style change in progress.
    fading: bool,
    /// Whether a drawing requested another paint.
    redraw: bool,
    /// Whether a text field has text not measured yet, which each tick measures more of.
    measuring: bool,
    /// A text field whose caret is scrolled into view after the next layout.
    caret_reveal: Option<NodeId>,
    tip: Tip,
    /// The window title declared by the view, if any.
    title: Option<String>,
    /// The close request handler declared by the view, if any.
    on_close: Option<Callback<Placement>>,
    style: WindowStyle,
    /// The accessibility snapshot last published, once assistive technology has asked for one.
    access: Option<Arc<AccessTree>>,
    /// The snapshot of the last painted frame, published when the frame is submitted.
    painted_access: Option<AccessTree>,
    stale_layout: bool,
    stale_frame: bool,
}

impl WindowState {
    fn new(id: WindowId, blink: Option<Duration>) -> Self {
        Self {
            id,
            key: None,
            created: (None, None),
            root: None,
            size: Vector2::zero(),
            input: Input::default(),
            painted: Vec::new(),
            opened: Vec::new(),
            modals: Vec::new(),
            scale: 1.0,
            blink: Blink {
                interval: blink,
                ..Blink::default()
            },
            gliding: false,
            fading: false,
            redraw: false,
            measuring: false,
            caret_reveal: None,
            tip: Tip::default(),
            title: None,
            on_close: None,
            style: WindowStyle::default(),
            access: None,
            painted_access: None,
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

    /// Opens or closes a popup for input, or asks the application to if it decides. Returns
    /// whether the popup opened or closed.
    fn request_popup(
        &mut self,
        id: NodeId,
        open: bool,
        at: Option<Rect>,
        calls: &mut Vec<Box<dyn FnOnce()>>,
    ) -> bool {
        if let Some(Node {
            kind: NodeKind::Popup(state),
            ..
        }) = self.root.as_mut().and_then(|root| root.find_mut(id))
            && let Some(callback) = &state.on_open
        {
            if open != state.open {
                // Kept for when the application opens it in response.
                if open {
                    state.at = at;
                }
                let callback = callback.clone();
                calls.push(Box::new(move || callback.call(open)));
            }
            return false;
        }
        self.set_popup(id, open, at)
    }

    /// Opens or closes the popups whose application declares them open or closed. Their content
    /// was built if declared open; a popup that stays closed, as outside the top modal overlay,
    /// drops it.
    fn sync_declared_popups(&mut self, declared: &[(NodeId, bool)]) {
        for &(id, open) in declared {
            let at = match self.root.as_ref().and_then(|root| root.find(id)) {
                Some(Node {
                    kind: NodeKind::Popup(state),
                    ..
                }) => state.at,
                _ => None,
            };
            self.set_popup(id, open, at.filter(|_| open));
        }
        for &(id, _) in declared {
            if let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id))
                && let NodeKind::Popup(state) = &node.kind
                && !state.open
            {
                node.children.truncate(1);
            }
        }
    }

    /// Opens or closes a popup. Opening places its content against `at`, or against the anchor
    /// without one. Closing returns focus from its content to where it was before the popup
    /// opened. Returns whether it opened or closed.
    fn set_popup(&mut self, id: NodeId, open: bool, at: Option<Rect>) -> bool {
        let focus = self.input.focus();
        let focused = focus.map(|(id, _)| id);
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return false;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return false;
        };
        // A modal overlay is shown while it is declared, and while one is shown, only popups inside
        // it open.
        if state.modal || state.open == open {
            return false;
        }
        if open
            && let Some(&(modal, _)) = self.modals.last()
            && let Some(root) = self.root.as_ref()
            && !root
                .find(modal)
                .and_then(Node::popup_content)
                .is_some_and(|content| content.find(id).is_some())
        {
            return false;
        }
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return false;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return false;
        };
        state.open = open;
        state.at = at;
        if open {
            state.restore = focus;
            self.opened.push(id);
        } else {
            let restore = state.restore.take();
            let inside = focused.is_none_or(|focused| {
                node.children
                    .get(1)
                    .is_some_and(|content| content.find(focused).is_some())
            });
            if inside {
                self.input.set_focus(restore);
            }
        }
        true
    }

    /// Follows what the tree declares: modal overlays shown or removed, popups declared open or
    /// closed, and focus moving into popups opened since. Called after each view and after
    /// layout builds content, such as list rows, whose declarations the view did not have.
    fn sync_declarations(&mut self) {
        let mut root = self.root.take().unwrap();
        self.sync_modals(&mut root);
        let declared = root.declared_popups();
        self.root = Some(root);
        self.sync_declared_popups(&declared);
        let root = self.root.take().unwrap();
        // A popup opened in content built during layout, such as a list row, has no content
        // until layout builds it again, so it waits for the next sync while it stays open.
        self.opened.retain(|&id| {
            let Some(node) = root.find(id) else {
                return false;
            };
            if !matches!(&node.kind, NodeKind::Popup(state) if state.open) {
                return false;
            }
            let Some(content) = node.popup_content() else {
                return true;
            };
            if let Some(&first) = content.focusables().first() {
                self.input.set_focus(Some((first, 0)));
            }
            false
        });
        self.input.remember(&root);
        self.root = Some(root);
    }

    /// Follows the modal overlays a new view declares. Focus moves into one that appears, and
    /// returns to where it was when one is removed while focus was inside it. Showing a modal
    /// overlay closes the popups outside it.
    fn sync_modals(&mut self, root: &mut Node) {
        let current = root.modals();
        let mut shown = Vec::new();
        for (id, restore) in std::mem::take(&mut self.modals).into_iter().rev() {
            if current.contains(&id) {
                shown.insert(0, (id, restore));
            } else if self
                .input
                .focused()
                .is_none_or(|id| root.find(id).is_none())
            {
                // Innermost first, so a restore target inside an outer overlay that is also
                // removed gives way to the outer overlay's.
                self.input.set_focus(restore);
            }
        }
        for id in current {
            if shown.iter().any(|(shown, _)| *shown == id) {
                continue;
            }
            let restore = self.input.focus();
            for popup in root.open_popups() {
                // A popup inside one closed earlier is already gone.
                let Some(node) = root.find(popup) else {
                    continue;
                };
                let content = root.find(id).and_then(Node::popup_content).unwrap();
                if !node.is_modal() && content.find(popup).is_none() && node.find(id).is_none() {
                    close_popup(root.find_mut(popup).unwrap());
                }
            }
            let content = root.find(id).and_then(Node::popup_content).unwrap();
            let first = content.focusables().first().copied();
            self.input.set_focus(first.map(|id| (id, 0)));
            shown.push((id, restore));
        }
        self.modals = shown;
    }

    /// Scrolls every scroll view containing a node, innermost first, until `rect`, a region of
    /// the node, is in view or as much of it as fits, starting from its top.
    fn reveal_rect(&mut self, id: NodeId, mut rect: Rect) {
        // Without area the window is not laid out, so its geometry is from before the view.
        if self.size.x <= 0.0 || self.size.y <= 0.0 {
            return;
        }
        let root = self.root.as_mut().unwrap();
        let Some(ancestors) = root.ancestors(id) else {
            return;
        };
        let mut child = id;
        for ancestor in ancestors.into_iter().rev() {
            let node = root.find_mut(ancestor).unwrap();
            let within = std::mem::replace(&mut child, ancestor);
            // Popup content is placed over the window, so scroll views around the popup do not
            // move it.
            if node
                .popup_content()
                .is_some_and(|content| content.id == within)
            {
                break;
            }
            if let NodeKind::List(list) = &mut node.kind {
                let Some(position) = node.children.iter().position(|child| child.id == within)
                else {
                    continue;
                };
                let viewport = list.viewport;
                // The header and rows scroll horizontally together. The child's arranged left
                // edge, rounded to pixels, gives the current offset, so `rect` and the offset
                // agree. A rect that spans the viewport, such as a whole row, is already shown.
                let current = (viewport.left - node.children[position].bounds.left) as f64;
                let offset = if rect.left <= viewport.left && rect.right >= viewport.right {
                    current
                } else if rect.left < viewport.left || rect.width() > viewport.width() {
                    current + (rect.left - viewport.left) as f64
                } else if rect.right > viewport.right {
                    current + (rect.right - viewport.right) as f64
                } else {
                    current
                };
                let offset = offset.clamp(0.0, list.max_offset_x());
                if offset != current {
                    list.glide_x = None;
                    list.offset_x = offset;
                    rect = rect.offset(-(offset - current) as f32, 0.0);
                    self.stale_layout = true;
                }
                let Some(row) = position.checked_sub(list.header as usize) else {
                    // The list does not scroll its header down, so only the part in the band
                    // above the rows, where it is painted, can be shown; the band if none is.
                    let (band_top, band_bottom) = (node.bounds.top, viewport.top);
                    let top = rect.top.clamp(band_top, band_bottom);
                    let bottom = rect.bottom.clamp(band_top, band_bottom);
                    rect = if top < bottom {
                        Rect::new(rect.left, top, rect.right, bottom)
                    } else {
                        Rect::new(rect.left, band_top, rect.right, band_bottom)
                    };
                    continue;
                };
                // Rows are placed from their index, so the target is found in content
                // coordinates rather than from rounded bounds.
                let index = list.realized.clone().unwrap().start + row;
                let row_top = node.children[position].bounds.top;
                let top = index as f64 * list.row_height as f64 + (rect.top - row_top) as f64;
                let offset = reveal_offset(list.offset, viewport.height(), top, rect.height());
                let offset = offset.clamp(0.0, list.max_offset());
                if offset != list.offset {
                    list.glide = None;
                    list.offset = offset;
                    self.stale_layout = true;
                }
                let top = viewport.top + (top - offset) as f32;
                rect = Rect::new(rect.left, top, rect.right, top + rect.height());
                continue;
            }
            let NodeKind::Scroll(scroll) = &mut node.kind else {
                continue;
            };
            let viewport = scroll.viewport;
            let content = node.children[0].bounds;
            if scroll.horizontal {
                // As for a list, a rect that spans the viewport, such as the lines of a wrapped
                // text area, is already shown.
                let current = (viewport.left - content.left) as f64;
                let offset = if rect.left <= viewport.left && rect.right >= viewport.right {
                    current
                } else if rect.left < viewport.left || rect.width() > viewport.width() {
                    current + (rect.left - viewport.left) as f64
                } else if rect.right > viewport.right {
                    current + (rect.right - viewport.right) as f64
                } else {
                    current
                };
                let offset = offset.clamp(0.0, scroll.max_offset_x());
                if offset != current {
                    scroll.glide_x = None;
                    scroll.offset_x = offset;
                    rect = rect.offset(-(offset - current) as f32, 0.0);
                    self.stale_layout = true;
                }
            }
            // The content's arranged position, rounded to pixels, rather than the stored offset,
            // so `rect` and the offset agree.
            let current = (viewport.top - content.top) as f64;
            let offset = if rect.top < viewport.top || rect.height() > viewport.height() {
                current + (rect.top - viewport.top) as f64
            } else if rect.bottom > viewport.bottom {
                current + (rect.bottom - viewport.bottom) as f64
            } else {
                continue;
            };
            let offset = offset.clamp(0.0, scroll.max_offset());
            let delta = (offset - current) as f32;
            if offset != scroll.offset {
                scroll.glide = None;
                scroll.offset = offset;
                rect = rect.offset(0.0, -delta);
                self.stale_layout = true;
            }
        }
    }

    /// Changes a list's or scroll view's offset along an axis against its current layout. A
    /// wheel glides when `animate` allows it.
    fn scroll(&mut self, id: NodeId, axis: Axis, scroll: Scroll, animate: bool) {
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let viewport = node.viewport_length(axis);
        let (line, reveal) = match (&node.kind, axis) {
            (NodeKind::List(list), Axis::Vertical) => (
                list.row_height as f64,
                match scroll {
                    Scroll::Reveal(index) => Some(reveal_offset(
                        list.offset,
                        viewport,
                        index as f64 * list.row_height as f64,
                        list.row_height,
                    )),
                    _ => None,
                },
            ),
            _ => (theme::SCROLL_LINE as f64, None),
        };
        let Some((offset, glide, max)) = node.scroller_mut(axis) else {
            return;
        };
        if let Scroll::Wheel(distance) = scroll {
            let current = glide.map_or(*offset, |glide| glide.to);
            let target = (current + distance).clamp(0.0, max);
            if target == current {
                return;
            }
            if animate {
                *glide = Some(Glide {
                    from: *offset,
                    to: target,
                    start: None,
                });
                self.gliding = true;
                return;
            }
            *offset = target;
            self.stale_layout = true;
            return;
        }
        // Keyboard, scrollbar, and reveal moves are immediate.
        *glide = None;
        let target = match scroll {
            Scroll::Wheel(_) => return,
            Scroll::By(distance) => *offset + distance,
            Scroll::To(offset) => offset,
            Scroll::Percent(percent) => max * percent / 100.0,
            Scroll::Lines(lines) => *offset + lines * line,
            Scroll::Pages(pages) => *offset + pages * viewport as f64,
            Scroll::Reveal(_) => match reveal {
                Some(target) => target,
                None => return,
            },
        };
        let target = target.clamp(0.0, max);
        if target != *offset {
            *offset = target;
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
    pub fn new(text_system: TextSystem, component: C, now: Instant, waker: Waker) -> Self {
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
            palette: Palette::LIGHT,
            animate: false,
            blink_interval: None,
            requests: Requests::default(),
            selections: Vec::new(),
            windows: Vec::new(),
            next_window: 0,
            stale_view: true,
            reports: Vec::new(),
        };
        let mut context = Context::new(&ui.executor, &ui.queue, &ui.requests);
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
            if self.windows[w].gliding {
                self.glide(w);
            }
            if self.windows[w].fading || self.windows[w].redraw {
                self.windows[w].stale_frame = true;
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
            if self.windows[w].blink.tick(caret, self.executor.now()) {
                self.windows[w].stale_frame = true;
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
            .filter(|request| !request.state.lock().unwrap().cancelled)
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
            let mut context = Context::new(&self.executor, &self.queue, &self.requests);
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
            [window.blink.next(now), tip]
        });
        [self.executor.deadline(), frame]
            .into_iter()
            .chain(windows)
            .flatten()
            .min()
    }

    /// Allows or disables animation, following the system setting.
    pub fn set_animate(&mut self, animate: bool) {
        self.animate = animate;
        for w in 0..self.windows.len() {
            if !animate && self.windows[w].gliding {
                self.glide(w);
            }
            if !animate && self.windows[w].fading {
                self.windows[w].stale_frame = true;
            }
        }
    }

    /// Whether an animation needs another frame as soon as the display can show it, or text is
    /// still being measured, a batch each tick across all windows.
    pub fn animating(&self) -> bool {
        (self.windows.iter()).any(|window| {
            window.gliding
                || window.measuring
                || window.fading
                || (window.redraw && window.size.x > 0.0 && window.size.y > 0.0)
        })
    }

    /// What would take a press at `point` instead of `element`, with its ancestors, innermost
    /// first: the content of the topmost popup or modal overlay when the element is outside it,
    /// or another target over the element. A press reaches the element when the target is the
    /// element, contains it, or is inside it.
    #[cfg(feature = "testing")]
    pub fn covering(&self, id: WindowId, element: NodeId, point: Vector2) -> Option<Vec<NodeId>> {
        let window = &self.windows[self.find(id)?];
        let root = window.root.as_ref()?;
        let ancestors = root.ancestors(element)?;
        let (layer, target) = window.input.press_target(point);
        let cover = match layer.filter(|layer| *layer != element && !ancestors.contains(layer)) {
            Some(layer) => root.find(layer)?.popup_content()?.id,
            None => target.filter(|target| {
                *target != element
                    && !ancestors.contains(target)
                    && root
                        .ancestors(*target)
                        .is_none_or(|inner| !inner.contains(&element))
            })?,
        };
        let mut chain = root.ancestors(cover)?;
        chain.push(cover);
        chain.reverse();
        Some(chain)
    }

    /// Whether a window's text is still being measured, a batch each tick.
    #[cfg(feature = "testing")]
    pub fn measuring(&self) -> bool {
        self.windows.iter().any(|window| window.measuring)
    }

    /// Measures the next batch of the first text field in the window whose text is not measured
    /// yet, if `batch` is still set, and lays out again, since the estimated height of the rest
    /// changes. Fields after it wait for later ticks. A query can measure the rest of a text after
    /// layout, so a window whose fields are all measured is laid out again.
    fn measure(&mut self, w: usize, batch: &mut bool) {
        fn walk(node: &Node, batch: &mut bool, measured: &mut bool) -> bool {
            let mut measuring = false;
            if let NodeKind::TextField(field) = &node.kind
                && field.measuring()
            {
                if std::mem::take(batch) {
                    field.measure();
                    *measured = true;
                }
                measuring = field.measuring();
            }
            for child in &node.children {
                measuring |= walk(child, batch, measured);
            }
            measuring
        }
        let mut measured = false;
        let window = &mut self.windows[w];
        window.measuring =
            (window.root.as_ref()).is_some_and(|root| walk(root, batch, &mut measured));
        if measured || !window.measuring {
            window.stale_layout = true;
            self.layout(w);
        }
    }

    /// Moves gliding viewports to their offsets for the current time.
    fn glide(&mut self, w: usize) {
        fn walk(node: &mut Node, now: Option<Instant>, active: &mut bool) -> bool {
            let mut moved = false;
            for axis in [Axis::Horizontal, Axis::Vertical] {
                if let Some((offset, glide, max)) = node.scroller_mut(axis)
                    && let Some(state) = glide
                {
                    let (next, done) = now.map_or((state.to, true), |now| state.step(now));
                    if done {
                        *glide = None;
                    } else {
                        *active = true;
                    }
                    // The content can shrink during a glide.
                    let next = next.clamp(0.0, max);
                    if next != *offset {
                        *offset = next;
                        moved = true;
                    }
                }
            }
            for child in &mut node.children {
                moved |= walk(child, now, active);
            }
            moved
        }
        // Turning animation off finishes glides at once.
        let now = self.animate.then(|| self.executor.now());
        let mut active = false;
        if let Some(root) = self.windows[w].root.as_mut()
            && walk(root, now, &mut active)
        {
            self.windows[w].stale_layout = true;
            self.layout(w);
        }
        self.windows[w].gliding = active;
    }

    /// Sets the time the caret spends shown, then hidden, or `None` for a steady caret.
    pub fn set_caret_blink(&mut self, interval: Option<Duration>) {
        let interval = interval.filter(|interval| !interval.is_zero());
        self.blink_interval = interval;
        for window in &mut self.windows {
            if window.blink.interval != interval {
                window.blink.interval = interval;
                window.blink.restart();
                window.stale_frame = true;
            }
        }
    }

    /// The caret that blinks: in the focused text field of a focused window, when no selection
    /// hides it. Its position is part of the key, so moving it restarts the blink.
    fn blinking_caret(&self, w: usize) -> Option<BlinkingCaret> {
        if !self.windows[w].input.window_focused {
            return None;
        }
        let id = self.windows[w].input.focused()?;
        let NodeKind::TextField(field) = &self.windows[w].root.as_ref()?.find(id)?.kind else {
            return None;
        };
        let composing = field
            .composition
            .as_ref()
            .map(|composition| composition.cursor);
        (field.selection().is_empty() || composing.is_some()).then_some((
            id,
            field.caret,
            composing,
        ))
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

    /// Requests a frame without changing the view or layout, for example after `WM_PAINT`.
    pub fn invalidate(&mut self, id: WindowId) {
        let Some(w) = self.find(id) else {
            return;
        };
        self.windows[w].stale_frame = true;
    }

    /// Follows the system app mode and high contrast colors.
    pub fn set_appearance(&mut self, dark: bool, high_contrast: Option<theme::SystemColors>) {
        self.system_dark = dark;
        self.high_contrast = high_contrast;
        self.sync_palette();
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
        let palette = match self.high_contrast {
            Some(colors) => Palette::high_contrast(colors),
            None if self.dark() => self.theme.dark.clone(),
            None => self.theme.light.clone(),
        };
        if self.palette != palette {
            self.palette = palette;
            for window in &mut self.windows {
                window.stale_frame = true;
            }
        }
    }

    pub fn needs_frame(&self, id: WindowId) -> bool {
        let Some(w) = self.find(id) else {
            return false;
        };
        self.stale_view || self.windows[w].stale_layout || self.windows[w].stale_frame
    }

    /// Applies an input event. The caller invokes the returned callbacks after releasing any
    /// borrow of this object, then calls [`update`](Self::update).
    pub fn event(&mut self, id: WindowId, event: Event) -> Effects {
        if self.requests.exit.get() {
            return Effects::default();
        }
        // The view can remove or reorder windows, so the window is found after it is current.
        self.prepare();
        let Some(w) = self.find(id) else {
            return Effects::default();
        };
        // Typing shows the caret even when it does not move it, as with Delete at the end.
        if matches!(
            event,
            Event::KeyDown { .. } | Event::Char(_) | Event::Compose { .. } | Event::Commit(_)
        ) {
            self.windows[w].blink.restart();
        }
        let mut effects = Effects::default();
        let access = match event {
            Event::KeyDown { key, alt, .. } => {
                alt || key == VirtualKey::Function(10) || self.windows[w].input.access_mode
            }
            Event::Alt(false) => true,
            _ => false,
        };
        if access {
            self.windows[w].input.access_keys = self.access_keys(w);
        }
        let window = &mut self.windows[w];
        let root = window.root.as_ref().unwrap();
        let focused = window.input.focused();
        if window.input.event(event, root, &mut effects) {
            window.stale_frame = true;
        }
        window.input.access_keys.clear();
        if focused != self.windows[w].input.focused() {
            if let Some(id) = focused {
                self.edit(w, id, None, &mut effects);
            }
            if self.windows[w].input.focus_visible
                && let Some(id) = self.windows[w].input.focused()
            {
                self.reveal(w, id);
            }
        }
        for (id, axis, scroll) in std::mem::take(&mut effects.scroll) {
            self.windows[w].scroll(id, axis, scroll, self.animate);
        }
        for (id, edit) in std::mem::take(&mut effects.edits) {
            self.edit(w, id, Some(edit), &mut effects);
        }
        for (id, open) in std::mem::take(&mut effects.popups) {
            self.stale_view |= self.windows[w].request_popup(id, open, None, &mut effects.calls);
        }
        if let Some((id, at)) = effects.context.take() {
            self.stale_view |=
                self.windows[w].request_popup(id, true, Some(at), &mut effects.calls);
        }
        for (id, range) in std::mem::take(&mut effects.reveals) {
            self.reveal_text(w, id, range);
        }
        for id in std::mem::take(&mut effects.shows) {
            self.reveal(w, id);
        }
        for (id, drag) in std::mem::take(&mut effects.fits) {
            self.fit(w, id, drag, &mut effects);
        }
        for (list, index, key, invoke) in std::mem::take(&mut effects.rows) {
            let root = self.windows[w].root.as_ref().unwrap();
            if let Some(index) = self.current_row(root, list, index, key) {
                select(root, list, index, &mut effects);
                if invoke {
                    invoke_row(root, list, index, &mut effects);
                }
            }
        }
        self.report_focus(&mut effects);
        self.report_selections(&mut effects);
        effects
    }

    /// Tells focus handlers in every window where focus moved. Focus that moves when the view
    /// removes or disables the focused element is reported once the next frame is submitted.
    fn report_focus(&mut self, effects: &mut Effects) {
        for window in &mut self.windows {
            if let Some(root) = &window.root {
                window.input.report_focus(root, &mut effects.calls);
            }
        }
    }

    /// Reports each edited field's selection to its `on_select` handler if it changed.
    fn report_selections(&mut self, effects: &mut Effects) {
        for (w, id) in std::mem::take(&mut self.selections) {
            let root = self
                .windows
                .get_mut(w)
                .and_then(|window| window.root.as_mut());
            if let Some((field, _)) = root.and_then(|root| text_field(root, id))
                && let Some(call) = field.report_selection()
            {
                effects.calls.push(Box::new(call));
            }
        }
    }

    /// Reports the start of a drag on a stack in a fit group with the widest natural width in
    /// its group, measured within the nearest enclosing list or the window. Measuring changes the
    /// nodes' desired sizes, so the window is laid out again.
    fn fit(&mut self, w: usize, id: NodeId, mut drag: Drag, effects: &mut Effects) {
        let window = &mut self.windows[w];
        let root = window.root.as_mut().unwrap();
        let Some(ancestors) = root.ancestors(id) else {
            return;
        };
        let Some(NodeKind::Stack(
            StackProps {
                fit_group: Some(group),
                on_drag: Some(callback),
                ..
            },
            _,
        )) = root.find(id).map(|node| &node.kind)
        else {
            return;
        };
        let (group, callback) = (*group, callback.clone());
        let scope = ancestors
            .iter()
            .rev()
            .find(|&&ancestor| matches!(root.find(ancestor).unwrap().kind, NodeKind::List(_)))
            .copied();
        let scope = match scope {
            Some(scope) => root.find_mut(scope).unwrap(),
            None => root,
        };
        let fit = layout::Fit {
            text_system: &self.text_system,
            window: window.size.x,
            scale: window.scale,
        };
        drag.fit = Some(layout::widest_in_group(scope, group, &fit));
        window.stale_layout = true;
        effects.calls.push(Box::new(move || callback.call(drag)));
    }

    /// The current index of the row drawn at `index` with `key`, since the model can change
    /// after a frame is submitted: the same index if that row still has the key, otherwise
    /// wherever a built row has it. `None` if neither does.
    fn current_row(&self, root: &Node, list: NodeId, index: usize, key: Key) -> Option<usize> {
        let node = root.find(list)?;
        let NodeKind::List(state) = &node.kind else {
            return None;
        };
        if index < state.count {
            let component: &dyn Any = self.component.as_ref()?;
            let row = (state.rows)(component, (index, state.tree_item(index)));
            if row.key.unwrap_or(Key(index as u64)) == key {
                return Some(index);
            }
        }
        let (_, rows) = state.split(&node.children);
        let position = rows.iter().position(|row| row.key == Some(key))?;
        Some(state.realized.clone()?.start + position)
    }

    /// Scrolls the views around a text field to show the lines of a range of its displayed
    /// text. A single-line field keeps showing its caret.
    fn reveal_text(&mut self, w: usize, id: NodeId, range: Range<usize>) {
        let rect = self.place_in_field(
            w,
            id,
            |field, text_system| field.range_lines(range, text_system),
            |field, bounds, lines, text_system| field.lines_rect(bounds, *lines, text_system),
        );
        if let Some(rect) = rect {
            self.windows[w].reveal_rect(id, rect);
        }
    }

    /// The window rectangle of a text field's caret.
    fn field_caret(&mut self, w: usize, id: NodeId) -> Option<Rect> {
        self.place_in_field(
            w,
            id,
            FieldState::caret_query,
            |field, bounds, caret, text_system| field.window_rect(bounds, *caret, text_system),
        )
    }

    /// Places a region of a text field's displayed text in the window: `query` finds the region
    /// and reports whether the text was still being measured, and `place` positions it in the
    /// field's bounds. Finding the region can measure more of the text, which changes the
    /// field's height, so the window is first laid out again.
    fn place_in_field<T>(
        &mut self,
        w: usize,
        id: NodeId,
        query: impl FnOnce(&mut FieldState, &TextSystem) -> (T, bool),
        place: impl FnOnce(&mut FieldState, Rect, &T, &TextSystem) -> Rect,
    ) -> Option<Rect> {
        let (field, _) = text_field(self.windows[w].root.as_mut()?, id)?;
        let (region, measuring) = query(field, &self.text_system);
        if measuring {
            self.windows[w].stale_layout = true;
            self.layout(w);
        }
        let (field, bounds) = text_field(self.windows[w].root.as_mut()?, id)?;
        Some(place(field, bounds, &region, &self.text_system))
    }

    /// Resolves `Context::focus` and text requests against the current view and layout, or
    /// returns `None` if there are none.
    pub fn resolve_requests(&mut self) -> Option<Resolved> {
        if self.requests.exit.get() {
            return None;
        }
        let focus = self.requests.focus.take();
        let text = std::mem::take(&mut *self.requests.text.borrow_mut());
        if focus.is_none() && text.is_empty() && self.reports.is_empty() {
            return None;
        }
        let mut effects = Effects {
            calls: std::mem::take(&mut self.reports),
            ..Effects::default()
        };
        let mut cancel = Vec::new();
        self.prepare();
        // Each request records the window it resolved in, so a composition it commits is
        // cancelled in that window's IME and no other.
        let mut cancelled = |ui: &Self, w: Option<usize>, effects: &mut Effects| {
            if std::mem::take(&mut effects.cancel_composition)
                && let Some(w) = w
                && !cancel.contains(&ui.windows[w].id)
            {
                cancel.push(ui.windows[w].id);
            }
        };
        if let Some(mark) = focus {
            let w = self.resolve_focus(&mark, &mut effects);
            cancelled(self, w, &mut effects);
        }
        for request in text {
            let w = self.resolve_text(request, &mut effects);
            cancelled(self, w, &mut effects);
        }
        self.report_focus(&mut effects);
        self.report_selections(&mut effects);
        Some(Resolved {
            calls: effects.calls,
            cancel,
        })
    }

    /// Applies a `Context::select_text` or `Context::replace_text` request to the field holding its
    /// session, or to the first text field in any window that has its id or handle or is inside an
    /// element with it.
    fn resolve_text(&mut self, request: TextRequest, effects: &mut Effects) -> Option<usize> {
        let target = match &request {
            TextRequest::Select(target, _) | TextRequest::Replace(target, ..) => target,
        };
        let found = self.windows.iter().enumerate().find_map(|(w, window)| {
            let root = window.root.as_ref()?;
            let id = match target {
                FieldTarget::Mark(mark) => root.field_marked(mark),
                FieldTarget::Session(session) => root.field_holding(session),
            };
            Some((w, id?))
        });
        let (w, id) = found?;
        match request {
            TextRequest::Select(_, range) => {
                for (offset, extend) in [(range.start, false), (range.end, true)] {
                    let point = Edit::Point {
                        offset,
                        upstream: false,
                        extend,
                        unit: Unit::Char,
                    };
                    self.edit(w, id, Some(point), effects);
                }
                self.reveal_text(w, id, range);
            }
            TextRequest::Replace(_, ranges, text) => {
                self.edit(w, id, Some(Edit::ReplaceRanges(ranges, text)), effects);
            }
        }
        self.windows[w].stale_frame = true;
        Some(w)
    }

    /// Returns the window that has the element.
    fn resolve_focus(&mut self, mark: &Mark, effects: &mut Effects) -> Option<usize> {
        let found = self.windows.iter().enumerate().find_map(|(w, window)| {
            let root = window.root.as_ref().unwrap();
            let scope = root.top_popup().map_or(root, |(_, content)| content);
            Some((w, scope.focusable_marked(mark)?))
        });
        let (w, target) = found?;
        let window = &mut self.windows[w];
        let root = window.root.as_ref().unwrap();
        let focused = window.input.focused();
        if window.input.focus() != Some((target, 0)) {
            window.input.focus_stop((target, 0));
            window.input.remember(root);
            window.blink.restart();
            window.stale_frame = true;
            if let Some(id) = focused.filter(|id| *id != target) {
                self.edit(w, id, None, effects);
            }
        }
        self.reveal(w, target);
        Some(w)
    }

    /// Applies an edit to a text field, or commits its composition when `edit` is `None`.
    fn edit(&mut self, w: usize, id: NodeId, edit: Option<Edit>, effects: &mut Effects) {
        let window = &mut self.windows[w];
        let Some(root) = window.root.as_mut() else {
            return;
        };
        // A page is the visible height of the innermost scroll view containing the field, above
        // any horizontal scrollbar.
        let view = scroll_ancestor(root, id);
        let page = view
            .and_then(|view| root.find(view))
            .map_or(window.size.y, |view| view.viewport_length(Axis::Vertical));
        let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = root.find_mut(id)
        else {
            return;
        };
        if !self.selections.contains(&(w, id)) {
            self.selections.push((w, id));
        }
        let outcome = match edit {
            Some(edit) => {
                window.caret_reveal = Some(id);
                field.apply(edit, &*self.clipboard, &self.text_system, page)
            }
            None => field.commit_composition(),
        };
        // Paging scrolls the view with the caret, so the caret stays where it was on screen.
        if outcome.paged != 0.0
            && let Some(view) = view
        {
            self.windows[w].scroll(
                view,
                Axis::Vertical,
                Scroll::By(outcome.paged as f64),
                self.animate,
            );
        }
        let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = self.windows[w]
            .root
            .as_mut()
            .and_then(|root| root.find_mut(id))
        else {
            return;
        };
        if outcome.changed {
            if let Some(callback) = field.on_change.clone() {
                let text = field.text.clone();
                effects.calls.push(Box::new(move || callback.call(text)));
            }
            // The next declaration decides the text, whether or not the application handles it.
            self.stale_view = true;
        }
        effects.cancel_composition |= outcome.cancel_composition;
        self.windows[w].stale_layout = true;
    }

    /// The pointer's shape, or `None` when the pointer is outside the window.
    pub fn cursor(&self, id: WindowId) -> Option<Cursor> {
        let w = self.find(id)?;
        let window = &self.windows[w];
        window.input.cursor(window.root.as_ref())
    }

    /// The focused text field with its session generation, which changes when it switches
    /// sessions, and its caret, which positions IME windows.
    pub fn text_input(&mut self, id: WindowId) -> Option<((NodeId, u64), Rect)> {
        self.prepare();
        let w = self.find(id)?;
        let id = self.windows[w].input.focused()?;
        let (field, bounds) = text_field(self.windows[w].root.as_mut()?, id)?;
        // Password fields turn the IME off, as WinUI's does.
        if field.password {
            return None;
        }
        let generation = field.generation;
        let caret = field.caret_bounds(&self.text_system);
        let caret = field.window_rect(bounds, caret, &self.text_system);
        Some(((id, generation), caret))
    }

    /// Scrolls every scroll view containing a node, innermost first, until the node is in view
    /// or as much of it as fits, starting from its top. A text area taller than its view is
    /// left where it is if any of it shows, as the reader placed it, and otherwise shows its
    /// caret line rather than its first.
    fn reveal(&mut self, w: usize, id: NodeId) {
        let Some(root) = self.windows[w].root.as_ref() else {
            return;
        };
        let Some(node) = root.find(id) else {
            return;
        };
        if let NodeKind::TextField(field) = &node.kind
            && field.multiline
            && let Some(shown) = shown_tall(root, id, node.bounds)
        {
            if !shown {
                let caret = field.display_caret();
                self.reveal_text(w, id, caret..caret);
            }
            return;
        }
        let rect = node.bounds;
        self.windows[w].reveal_rect(id, rect);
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
        self.executor.run(now);
        self.deliver();
    }

    fn deliver(&mut self) {
        let messages = std::mem::take(&mut *self.queue.borrow_mut());
        for queued in messages {
            if self.requests.exit.get() {
                return;
            }
            // Checked here, not when taken: an earlier message in the batch may drop the task.
            let Some(message) = queued.wanted() else {
                continue;
            };
            let mut context = Context::new(&self.executor, &self.queue, &self.requests);
            self.component
                .as_mut()
                .unwrap()
                .update(message, &mut context);
            self.stale_view = true;
        }
    }

    /// Whether messages, tasks, or an activation request are waiting for another
    /// [`update`](Self::update) or frame.
    pub fn busy(&self) -> bool {
        !self.requests.exit.get()
            && (!self.queue.borrow().is_empty()
                || self.executor.busy()
                || !self.reports.is_empty()
                || self.requests.activate.get().is_some())
    }

    /// Brings the retained trees and layouts up to date.
    pub fn prepare(&mut self) {
        if self.component.is_none() {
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
        for w in 0..self.windows.len() {
            self.layout(w);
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
                key: None,
                title: None,
                on_close: None,
                size: None,
                placement: None,
                style: WindowStyle::default(),
            }],
        };
        for root in self
            .windows
            .iter_mut()
            .filter_map(|window| window.root.as_mut())
        {
            release_sessions(root, None);
        }
        let mut keyed = HashMap::new();
        let mut unkeyed = VecDeque::new();
        for window in std::mem::take(&mut self.windows) {
            match window.key {
                Some(key) => {
                    keyed.insert(key, window);
                }
                None => unkeyed.push_back(window),
            }
        }
        for data in &declared {
            let old = match data.key {
                Some(key) => keyed.remove(&key),
                None => unkeyed.pop_front(),
            };
            let window = old.unwrap_or_else(|| {
                let id = WindowId(self.next_window);
                self.next_window += 1;
                let mut window = WindowState::new(id, self.blink_interval);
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
            content: element,
            title,
            on_close,
            style,
            ..
        } = data;
        (window.title, window.on_close, window.style) = (title, on_close, style);
        let scope = Scope {
            enabled: true,
            metrics: &self.theme.metrics,
        };
        let root = reconcile(window.root.take(), element, &mut self.ids, scope);
        let window = &mut self.windows[w];
        window.root = Some(root);
        window.sync_declarations();
        window.stale_layout = true;
    }

    /// Brings a window's layout up to date.
    fn layout(&mut self, w: usize) {
        if self.component.is_none() {
            return;
        }
        let window = &mut self.windows[w];
        // A window without area, such as a minimized one, shows nothing, and laying text out at
        // zero width would wrap every word. It is laid out once it has a size again. Its list
        // rows are not declared again meanwhile, so they take back their sessions until then.
        if window.size.x <= 0.0 || window.size.y <= 0.0 {
            if window.stale_layout
                && let Some(root) = window.root.as_mut()
            {
                reclaim_sessions(root);
            }
            return;
        }
        if window.stale_layout {
            window.stale_layout = false;
            let root = window.root.as_mut().unwrap();
            let fit = layout::Fit {
                text_system: &self.text_system,
                window: window.size.x,
                scale: window.scale,
            };
            layout::measure(root, window.size.x, &fit);
            let mut realize = layout::Realize {
                component: self.component.as_ref().unwrap(),
                ids: &mut self.ids,
                metrics: &self.theme.metrics,
                fit,
                built: false,
            };
            let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
            layout::arrange(root, bounds, &mut realize);
            // Content built during layout declares popups and modal overlays too. Opening one can
            // build more, such as the rows of a list in it, until nothing new is built. This ends:
            // sizes are fixed here, so arranging content again at the same bounds builds nothing,
            // and a later pass builds only in popups the previous sync opened. Each popup opens
            // at most once, so there is at most one pass more than there are open popups.
            let mut passes = 0;
            loop {
                if std::mem::take(&mut realize.built) {
                    window.sync_declarations();
                }
                layout::arrange_popups(window.root.as_mut().unwrap(), bounds, &mut realize);
                passes += 1;
                debug_assert!(passes <= window.root.as_ref().unwrap().open_popups().len() + 1);
                if !realize.built {
                    break;
                }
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
                let place = layout::place(anchor, &node, bounds, theme::POPUP_GAP);
                layout::arrange(&mut node, place, &mut realize);
                node
            });
            // Realizing list rows can retire nodes, so input is checked after layout.
            window.input.retain(root);
            window.measuring = measuring(root);
            window.stale_frame = true;
        }

        if let Some(id) = self.windows[w].caret_reveal.take()
            && let Some(caret) = self.field_caret(w, id)
            && let Some((field, _)) = text_field(self.windows[w].root.as_mut().unwrap(), id)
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
            self.windows[w].reveal_rect(id, rect);
            self.layout(w);
        }
    }

    /// Draws the current tree and records its hit-test geometry for [`submitted`](Self::submitted).
    pub fn paint(&mut self, id: WindowId, surface: &dyn Surface) {
        self.prepare();
        let Some(w) = self.find(id) else {
            return;
        };
        let window = &mut self.windows[w];
        window.stale_frame = false;
        let root = window.root.as_mut().unwrap();
        let painter = paint::Painter {
            surface,
            palette: &self.palette,
            metrics: &self.theme.metrics,
            input: &window.input,
            text_system: &self.text_system,
            caret: window.blink.visible(),
            now: self.executor.now(),
            scale: window.scale,
            animate: self.animate,
            fading: Cell::new(false),
            redraw: Cell::new(false),
            clip: Cell::new(Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y)),
        };
        window.fading = painter.paint(root, window.tip.node.as_mut());
        window.redraw = painter.redraw.get();
        window.painted.clear();
        let clip = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        collect_targets(root, clip, &mut window.painted, window.scale, None);
        collect_popups(root, clip, &mut window.painted, window.scale);
        // Key tips show the access keys input takes: those of the topmost layer.
        if window.input.access_mode {
            painter.paint_key_tips(top_layer(&window.painted));
        }
        if self.windows[w].access.is_some() {
            self.windows[w].painted_access = Some(self.build_access(w));
        }
    }

    /// The access-key targets of the topmost layer of the current layout, which the next frame
    /// shows. Pointer input uses the submitted frame, since the pointer aims at what was drawn;
    /// keys typed ahead of a frame act on the state the earlier keys produced, as Tab does.
    fn access_keys(&self, w: usize) -> Vec<Target> {
        let window = &self.windows[w];
        let Some(root) = window.root.as_ref() else {
            return Vec::new();
        };
        let clip = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        let mut targets = Vec::new();
        collect_targets(root, clip, &mut targets, window.scale, None);
        collect_popups(root, clip, &mut targets, window.scale);
        top_layer(&targets)
            .iter()
            .filter(|target| matches!(target.kind, TargetKind::AccessKey { .. }))
            .cloned()
            .collect()
    }

    /// Publishes the geometry of the last painted frame once it has been submitted. Once
    /// assistive technology has asked for a snapshot, also returns the frame's snapshot and what
    /// changed since the last one.
    pub fn submitted(&mut self, id: WindowId) -> Option<(Arc<AccessTree>, Vec<AccessEvent>)> {
        let w = self.find(id)?;
        let window = &mut self.windows[w];
        let root = window.root.as_ref().unwrap();
        let targets = std::mem::take(&mut window.painted);
        if window.input.submitted(targets, root, &mut self.reports) {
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
            self.windows[w].access = Some(Arc::new(self.build_access(w)));
        }
        self.windows[w].access.clone()
    }

    fn build_access(&self, w: usize) -> AccessTree {
        let input = &self.windows[w].input;
        let focused = input.focus().filter(|_| input.window_focused);
        let window = Rect::from_xywh(0.0, 0.0, self.windows[w].size.x, self.windows[w].size.y);
        AccessTree::build(self.windows[w].root.as_ref().unwrap(), window, focused)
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

fn tooltip(text: String) -> Element {
    row()
        .padding_xy(8.0, 5.0)
        .corner_radius(4.0)
        .elevation(16.0)
        .style(
            Style::new()
                .fill(Color::Surface)
                .stroke(Color::SurfaceStroke),
        )
        .child(label(text).wrap())
        .into()
}

type BlinkingCaret = (NodeId, usize, Option<usize>);

/// The caret blink cycle. It restarts shown whenever the caret moves or the user types.
#[derive(Default)]
struct Blink {
    interval: Option<Duration>,
    caret: Option<BlinkingCaret>,
    /// When the cycle started, or `None` if it restarts at the next tick.
    start: Option<Instant>,
    /// Half-cycles elapsed at the last tick; odd means hidden.
    phase: u128,
}

impl Blink {
    fn restart(&mut self) {
        self.start = None;
        self.phase = 0;
    }

    /// Updates the cycle for the clock and returns whether the caret's visibility changed.
    fn tick(&mut self, caret: Option<BlinkingCaret>, now: Instant) -> bool {
        if self.caret != caret {
            self.caret = caret;
            self.restart();
        }
        let (Some(interval), Some(_)) = (self.interval, self.caret) else {
            return false;
        };
        let start = *self.start.get_or_insert(now);
        let phase = (now - start).as_nanos() / interval.as_nanos();
        let changed = phase % 2 != self.phase % 2;
        self.phase = phase;
        changed
    }

    fn visible(&self) -> bool {
        self.phase.is_multiple_of(2)
    }

    /// When the caret next shows or hides.
    fn next(&self, now: Instant) -> Option<Instant> {
        let (interval, start, _) = (self.interval?, self.start?, self.caret?);
        let phase = (now - start).as_nanos() / interval.as_nanos();
        let nanos = interval.as_nanos() * (phase + 1);
        Some(
            start
                + Duration::new(
                    (nanos / 1_000_000_000) as u64,
                    (nanos % 1_000_000_000) as u32,
                ),
        )
    }
}

/// Whether a text field in a tree has text not measured yet.
fn measuring(node: &Node) -> bool {
    matches!(&node.kind, NodeKind::TextField(field) if field.measuring())
        || node.children.iter().any(measuring)
}

/// A text field in a tree, with its bounds.
fn text_field(root: &mut Node, id: NodeId) -> Option<(&mut FieldState, Rect)> {
    match root.find_mut(id)? {
        Node {
            kind: NodeKind::TextField(field),
            bounds,
            ..
        } => Some((field, *bounds)),
        _ => None,
    }
}

/// Closes a popup outside of input, as when a modal overlay appears: its content is dropped and
/// focus is not restored, since the overlay takes it.
fn close_popup(node: &mut Node) {
    if let NodeKind::Popup(state) = &mut node.kind {
        state.open = false;
        state.at = None;
        state.restore = None;
    }
    node.children.truncate(1);
}

/// The innermost scroll view that moves a node. Scroll views around a popup do not move its
/// content.
fn scroll_ancestor(root: &Node, id: NodeId) -> Option<NodeId> {
    let ancestors = root.ancestors(id)?;
    let mut child = id;
    for ancestor in ancestors.into_iter().rev() {
        let node = root.find(ancestor)?;
        let within = std::mem::replace(&mut child, ancestor);
        if node
            .popup_content()
            .is_some_and(|content| content.id == within)
        {
            return None;
        }
        if let NodeKind::Scroll(_) = node.kind {
            return Some(ancestor);
        }
    }
    None
}

pub(crate) fn intersect(a: Rect, b: Rect) -> Rect {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    Rect::new(
        left,
        top,
        a.right.min(b.right).max(left),
        a.bottom.min(b.bottom).max(top),
    )
}

/// Records hit-test targets in paint order, clipped to their ancestors' visible regions. `row`
/// is the list row holding `node`, if any.
fn collect_targets(
    node: &Node,
    clip: Rect,
    targets: &mut Vec<Target>,
    scale: f32,
    row: Option<(NodeId, usize)>,
) {
    let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
    let bounds = intersect(node.bounds, clip);
    let mut push = |bounds: Rect, kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
                row,
            });
        }
    };
    if node.enabled && node.tooltip.is_some() {
        push(bounds, TargetKind::Tooltip);
    }
    if node.enabled
        && let Some(key) = node.access_key
    {
        let placement = node.key_tip;
        push(bounds, TargetKind::AccessKey { key, placement });
    }
    if node.enabled
        && let NodeKind::Stack(props, _) = &node.kind
        && props.on_hover.is_some()
    {
        push(bounds, TargetKind::Hover(node.bounds));
    }
    let wheel = node.enabled
        && node
            .bindings
            .iter()
            .any(|binding| matches!(binding, Binding::Wheel(_)));
    // A list or scroll view offers the wheel to its handlers before it scrolls, so their targets
    // follow its own.
    if wheel && !matches!(node.kind, NodeKind::List(_) | NodeKind::Scroll(_)) {
        push(bounds, TargetKind::Wheel(node.bounds));
    }
    match &node.kind {
        _ if node.is_pressable() => push(bounds, TargetKind::Pressable(node.bounds)),
        NodeKind::Stack(..) if node.is_focusable() => push(bounds, TargetKind::Focus),
        // A disabled field or link takes no pointer input, so the pointer reaches what is beneath.
        _ if !node.enabled && !matches!(node.kind, NodeKind::List(_) | NodeKind::Scroll(_)) => {}
        NodeKind::TextField(field) => {
            let layout = field.painted.clone().unwrap();
            let origin = field.origin(node.bounds, &layout);
            let password = field.password.then(|| field.text.clone());
            push(
                bounds,
                TargetKind::TextField {
                    layout,
                    origin,
                    password,
                },
            );
        }
        NodeKind::Label { text, links, .. } if !links.is_empty() => {
            let line = text.built().unwrap();
            let origin = Text::origin(node.bounds, line);
            for (index, link) in links.iter().enumerate() {
                for rect in line.range_bounds(link.range.clone()) {
                    let rect = intersect(rect.offset(origin.x, origin.y), bounds);
                    push(rect, TargetKind::Link(index));
                }
            }
        }
        NodeKind::List(list) => {
            let (header, rows) = list.split(&node.children);
            let target = ListTarget {
                top: list.viewport.top,
                offset: list.offset,
                row_height: list.row_height,
                scale,
                count: list.count,
                viewport: list.viewport.height(),
                width: list.viewport.width(),
                scrollbar: list.scrollbar(),
                scrollbar_x: list.scrollbar_x(),
                first: list.realized.clone().unwrap_or_default().start,
                keys: rows.iter().map(|row| row.key.unwrap()).collect(),
            };
            // A disabled list still scrolls, but its rows can't be hovered or selected.
            if node.enabled {
                push(bounds, TargetKind::List(target.clone()));
            } else {
                push(bounds, TargetKind::Viewport(target.scroll(Axis::Vertical)));
            }
            if wheel {
                push(bounds, TargetKind::Wheel(node.bounds));
            }
            if let Some(header) = header {
                let band = Rect::new(bounds.left, bounds.top, bounds.right, list.viewport.top);
                collect_targets(header, intersect(band, bounds), targets, scale, row);
            }
            let shown = intersect(list.viewport, bounds);
            for (index, child) in (target.first..).zip(rows) {
                collect_targets(child, shown, targets, scale, Some((node.id, index)));
            }
            // The scrollbars overlay the rows, so they are hit tested ahead of them.
            for axis in [Axis::Vertical, Axis::Horizontal] {
                if let Some(scrollbar) = target.scroll(axis).scrollbar {
                    targets.push(Target {
                        id: node.id,
                        bounds: intersect(scrollbar.track, bounds),
                        kind: if node.enabled {
                            TargetKind::List(target.clone())
                        } else {
                            TargetKind::Scrollbar(target.scroll(axis))
                        },
                        row,
                    });
                }
            }
            return;
        }
        NodeKind::Scroll(scroll) => {
            let target = ScrollTarget {
                viewport: scroll.viewport.height(),
                line: theme::SCROLL_LINE as f64,
                scrollbar: scroll.scrollbar(),
            };
            push(bounds, TargetKind::Viewport(target));
            if wheel {
                push(bounds, TargetKind::Wheel(node.bounds));
            }
            // The horizontal scrollbar's target covers the content under the viewport.
            collect_targets(&node.children[0], bounds, targets, scale, row);
            let target_x = ScrollTarget {
                viewport: scroll.viewport.width(),
                line: theme::SCROLL_LINE as f64,
                scrollbar: scroll.scrollbar_x(),
            };
            for target in [target, target_x] {
                if let Some(scrollbar) = target.scrollbar {
                    targets.push(Target {
                        id: node.id,
                        bounds: intersect(scrollbar.track, bounds),
                        kind: TargetKind::Scrollbar(target),
                        row,
                    });
                }
            }
            return;
        }
        NodeKind::Popup(state) => {
            if node.enabled && state.context {
                push(bounds, TargetKind::Context);
            }
            collect_targets(&node.children[0], clip, targets, scale, row);
            return;
        }
        _ => {}
    }
    for child in &node.children {
        collect_targets(child, clip, targets, scale, row);
    }
}

/// Records the targets of open popups after all others, each starting a layer.
fn collect_popups(node: &Node, window: Rect, targets: &mut Vec<Target>, scale: f32) {
    if let (NodeKind::Popup(_), [anchor, content]) = (&node.kind, &node.children[..]) {
        collect_popups(anchor, window, targets, scale);
        let bounds = intersect(content.bounds, window);
        // A modal overlay's layer covers the window, so presses outside its content stay in it.
        let layer = if node.is_modal() { window } else { bounds };
        targets.push(Target {
            id: node.id,
            bounds: layer,
            kind: TargetKind::Layer,
            row: None,
        });
        collect_targets(content, bounds, targets, scale, None);
        collect_popups(content, window, targets, scale);
        return;
    }
    for child in &node.children {
        collect_popups(child, window, targets, scale);
    }
}

/// For `rect`, the bounds of node `id`, taller than a list or scroll view around it, whether
/// part of it shows through all of them; `None` if it fits in each. Views are taken innermost
/// first, as [`Ui::reveal_rect`] scrolls them: a pinned list header is clipped to the band above
/// the rows, as it is painted, though the list does not scroll it down, and views around a popup
/// do not clip its content.
fn shown_tall(root: &Node, id: NodeId, rect: Rect) -> Option<bool> {
    let mut child = id;
    let mut tall = false;
    let mut shown = rect;
    for ancestor in root.ancestors(id)?.into_iter().rev() {
        let node = root.find(ancestor).unwrap();
        let within = std::mem::replace(&mut child, ancestor);
        if node
            .popup_content()
            .is_some_and(|content| content.id == within)
        {
            break;
        }
        let view = match &node.kind {
            NodeKind::List(list) => {
                let Some(position) = node.children.iter().position(|child| child.id == within)
                else {
                    continue;
                };
                let viewport = list.viewport;
                if position < list.header as usize {
                    (
                        Rect::new(
                            node.bounds.left,
                            node.bounds.top,
                            node.bounds.right,
                            viewport.top,
                        ),
                        false,
                    )
                } else {
                    (viewport, true)
                }
            }
            NodeKind::Scroll(scroll) => (scroll.viewport, true),
            _ => continue,
        };
        let (view, scrolls) = view;
        tall |= scrolls && rect.height() > view.height();
        shown = Rect::new(
            shown.left.max(view.left),
            shown.top.max(view.top),
            shown.right.min(view.right),
            shown.bottom.min(view.bottom),
        );
    }
    tall.then_some(shown.left < shown.right && shown.top < shown.bottom)
}

/// The offset that shows a region at `top` of content, `height` tall, in a viewport at `offset`:
/// unchanged if it is in view, otherwise moved the least distance, starting from its top when it
/// does not fit.
fn reveal_offset(offset: f64, viewport: f32, top: f64, height: f32) -> f64 {
    let bottom = top + height as f64;
    if top < offset || height > viewport {
        top
    } else if bottom > offset + viewport as f64 {
        bottom - viewport as f64
    } else {
        offset
    }
}
