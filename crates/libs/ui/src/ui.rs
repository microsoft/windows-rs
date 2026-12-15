use super::*;
use std::sync::Arc;

/// The window-independent part of a running component: view, retained tree, layout, and input.
pub(crate) struct Ui<C: Component> {
    /// `None` once [`end`](Self::end) has taken it.
    component: Option<C>,
    text_system: TextSystem,
    queue: Queue<C::Message>,
    executor: Executor,
    root: Option<Node>,
    ids: Ids,
    size: Vector2,
    pub input: Input,
    pub clipboard: Rc<dyn Clipboard>,
    painted: Vec<Target>,
    /// Popups opened since the last view, which take focus once their content exists.
    opened: Vec<NodeId>,
    /// The modal overlays shown, in tree order, each with the focus to restore when it is removed.
    modals: Vec<(NodeId, Option<(NodeId, usize)>)>,
    palette: theme::Palette,
    scale: f32,
    blink: Blink,
    /// Whether the system allows animation.
    animate: bool,
    /// Whether any viewport has a glide.
    gliding: bool,
    /// Whether the last frame painted a style change in progress.
    fading: bool,
    /// A text field whose caret is scrolled into view after the next layout.
    caret_reveal: Option<NodeId>,
    tip: Tip,
    /// The id passed to the last `Context::focus` call not yet resolved.
    focus_request: Cell<Option<&'static str>>,
    /// Set by `Context::exit`. No messages, input, or tasks are handled afterward.
    exit: Cell<bool>,
    /// The window title declared by the view, if any.
    title: Option<String>,
    /// The close request handler declared by the view, if any.
    on_close: Option<Callback<Placement>>,
    /// The accessibility snapshot last published, once assistive technology has asked for one.
    access: Option<Arc<AccessTree>>,
    /// The snapshot of the last painted frame, published when the frame is submitted.
    painted_access: Option<AccessTree>,
    stale_view: bool,
    stale_layout: bool,
    stale_frame: bool,
}

impl<C: Component> Ui<C> {
    /// Creates the core for a window whose clock reads `now`. Tasks call `waker`, from any
    /// thread, when the host should call [`tick`](Self::tick).
    pub fn new(text_system: TextSystem, component: C, now: Instant, waker: Waker) -> Self {
        let mut ui = Self {
            component: Some(component),
            text_system,
            queue: Rc::default(),
            executor: Executor::new(now, waker),
            root: None,
            ids: Ids::default(),
            size: Vector2::zero(),
            input: Input::default(),
            clipboard: Rc::new(RefCell::new(None::<String>)),
            painted: Vec::new(),
            opened: Vec::new(),
            modals: Vec::new(),
            palette: theme::LIGHT,
            scale: 1.0,
            blink: Blink::default(),
            animate: false,
            gliding: false,
            fading: false,
            caret_reveal: None,
            tip: Tip::default(),
            focus_request: Cell::new(None),
            exit: Cell::new(false),
            title: None,
            on_close: None,
            access: None,
            painted_access: None,
            stale_view: true,
            stale_layout: true,
            stale_frame: true,
        };
        let mut context = Context::new(&ui.executor, &ui.queue, &ui.focus_request, &ui.exit);
        ui.component.as_mut().unwrap().start(&mut context);
        ui
    }

    /// Advances the window's clock, runs tasks that are ready, delivers their messages, and
    /// brings the tree and caret blink up to date.
    pub fn tick(&mut self, now: Instant) {
        if self.exit.get() {
            return;
        }
        self.executor.run(now);
        self.update();
        self.prepare();
        self.sync_tip();
        if self.tip.id.is_some() && !self.tip.shown {
            let now = self.executor.now();
            if now >= *self.tip.due.get_or_insert(now + theme::TOOLTIP_DELAY) {
                self.tip.shown = true;
                self.stale_layout = true;
                self.prepare();
            }
        }
        if self.gliding {
            self.glide();
        }
        if self.fading {
            self.stale_frame = true;
        }
        let caret = self.blinking_caret();
        if self.blink.tick(caret, self.executor.now()) {
            self.stale_frame = true;
        }
    }

    /// Whether the component called [`Context::exit`]. The host closes the window without
    /// drawing another frame.
    pub fn exiting(&self) -> bool {
        self.exit.get()
    }

    /// Ends the app now, as [`Context::exit`] does, and returns the component so the caller can
    /// drop it without the host borrowed. Later calls return `None`.
    pub fn end(&mut self) -> Option<C> {
        self.exit.set(true);
        self.component.take()
    }

    /// The window title the view declares, if any.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The handler for a request to close the window, if the view declares one and the
    /// application is not exiting.
    pub fn on_close(&self) -> Option<Callback<Placement>> {
        self.on_close.clone().filter(|_| !self.exit.get())
    }

    /// When the host should next call [`tick`](Self::tick) if nothing else wakes it.
    pub fn deadline(&self) -> Option<Instant> {
        let now = self.executor.now();
        // Animations normally advance with each presented frame; this keeps them going when a
        // frame is not presented.
        let frame = self.animating().then(|| now + Glide::FRAME);
        let tip = self.tip.due.filter(|_| !self.tip.shown);
        [self.executor.deadline(), self.blink.next(now), frame, tip]
            .into_iter()
            .flatten()
            .min()
    }

    /// Allows or disables animation, following the system setting.
    pub fn set_animate(&mut self, animate: bool) {
        self.animate = animate;
        if !animate && self.gliding {
            self.glide();
        }
        if !animate && self.fading {
            self.stale_frame = true;
        }
    }

    /// Whether an animation needs another frame as soon as the display can show it.
    pub fn animating(&self) -> bool {
        self.gliding || self.fading
    }

    /// Moves gliding viewports to their offsets for the current time.
    fn glide(&mut self) {
        fn walk(node: &mut Node, now: Option<Instant>, active: &mut bool) -> bool {
            let mut moved = false;
            if let Some((offset, glide, max)) = node.scroller_mut()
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
            for child in &mut node.children {
                moved |= walk(child, now, active);
            }
            moved
        }
        // Turning animation off finishes glides at once.
        let now = self.animate.then(|| self.executor.now());
        let mut active = false;
        if let Some(root) = self.root.as_mut()
            && walk(root, now, &mut active)
        {
            self.stale_layout = true;
            self.prepare();
        }
        self.gliding = active;
    }

    /// Sets the time the caret spends shown, then hidden, or `None` for a steady caret.
    pub fn set_caret_blink(&mut self, interval: Option<Duration>) {
        let interval = interval.filter(|interval| !interval.is_zero());
        if self.blink.interval != interval {
            self.blink.interval = interval;
            self.blink.restart();
            self.stale_frame = true;
        }
    }

    /// The caret that blinks: in the focused text field of a focused window, when no selection
    /// hides it. Its position is part of the key, so moving it restarts the blink.
    fn blinking_caret(&self) -> Option<BlinkingCaret> {
        if !self.input.window_focused {
            return None;
        }
        let id = self.input.focused?;
        let NodeKind::TextField(field) = &self.root.as_ref()?.find(id)?.kind else {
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
    pub fn resize(&mut self, size: Vector2) {
        if self.size != size {
            self.size = size;
            self.stale_layout = true;
        }
    }

    /// Sets the device pixels per device-independent pixel, which layout rounds bounds to.
    pub fn set_scale(&mut self, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.stale_layout = true;
        }
    }

    /// Requests a frame without changing the view or layout, for example after `WM_PAINT`.
    pub fn invalidate(&mut self) {
        self.stale_frame = true;
    }

    /// Selects the colors that roles resolve to.
    pub fn set_palette(&mut self, palette: theme::Palette) {
        if self.palette != palette {
            self.palette = palette;
            self.stale_frame = true;
        }
    }

    pub fn needs_frame(&self) -> bool {
        self.stale_view || self.stale_layout || self.stale_frame
    }

    /// Applies an input event. The caller invokes the returned callbacks after releasing any
    /// borrow of this object, then calls [`update`](Self::update).
    pub fn event(&mut self, event: Event) -> Effects {
        if self.exit.get() {
            return Effects::default();
        }
        // Typing shows the caret even when it does not move it, as with Delete at the end.
        if matches!(
            event,
            Event::KeyDown { .. } | Event::Char(_) | Event::Compose { .. } | Event::Commit(_)
        ) {
            self.blink.restart();
        }
        let mut effects = Effects::default();
        self.prepare();
        let root = self.root.as_ref().unwrap();
        let focused = self.input.focused;
        if self.input.event(event, root, &mut effects) {
            self.stale_frame = true;
        }
        if focused != self.input.focused {
            if let Some(id) = focused {
                self.edit(id, None, &mut effects);
            }
            if self.input.focus_visible
                && let Some(id) = self.input.focused
            {
                self.reveal(id);
            }
        }
        for (id, scroll) in std::mem::take(&mut effects.scroll) {
            self.scroll(id, scroll);
        }
        for (id, edit) in std::mem::take(&mut effects.edits) {
            self.edit(id, Some(edit), &mut effects);
        }
        for (id, open) in std::mem::take(&mut effects.popups) {
            self.set_popup(id, open);
        }
        for (id, range) in std::mem::take(&mut effects.reveals) {
            self.reveal_text(id, range);
        }
        effects
    }

    /// Scrolls the views around a text field to show the lines of a range of its displayed
    /// text. A single-line field keeps showing its caret.
    fn reveal_text(&mut self, id: NodeId, range: Range<usize>) {
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let NodeKind::TextField(field) = &mut node.kind else {
            return;
        };
        let document = field.display(&self.text_system);
        let clamp = |offset: usize| floor_boundary(document.text(), offset);
        let first = document.caret(clamp(range.start), false);
        // The trailing edge of the last character, so a range ending at a line break does not
        // reach the next line.
        let last = match range.end.checked_sub(1).filter(|_| !range.is_empty()) {
            Some(last) => document.caret(clamp(last), true),
            None => first,
        };
        let origin = field.origin(node.bounds, &document);
        // As for the caret, the padding shows the margins of the first and last lines.
        let rect = Rect::new(
            node.bounds.left,
            origin.y + first.top.min(last.top) - theme::FIELD_PADDING_Y,
            node.bounds.right,
            origin.y + first.bottom.max(last.bottom) + theme::FIELD_PADDING_Y,
        );
        self.reveal_rect(id, rect);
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

    /// Resolves a `Context::focus` request against the current view and layout, or returns
    /// `None` if there is none. The caller handles the effects as for [`event`](Self::event).
    pub fn resolve_focus(&mut self) -> Option<Effects> {
        if self.exit.get() {
            return None;
        }
        let tag = self.focus_request.take()?;
        let mut effects = Effects::default();
        self.prepare();
        let root = self.root.as_ref().unwrap();
        let scope = root.top_popup().map_or(root, |(_, content)| content);
        let Some(target) = scope.focusable_tagged(tag) else {
            return Some(effects);
        };
        let focused = self.input.focused;
        if (focused, self.input.focused_link) != (Some(target), 0) {
            self.input.focus_stop((target, 0));
            self.input.remember(root);
            self.blink.restart();
            self.stale_frame = true;
            if let Some(id) = focused.filter(|id| *id != target) {
                self.edit(id, None, &mut effects);
            }
        }
        self.reveal(target);
        Some(effects)
    }

    /// Opens or closes a popup. Closing returns focus from its content to where it was before
    /// the popup opened.
    fn set_popup(&mut self, id: NodeId, open: bool) {
        let focused = self.input.focused;
        let focused_link = self.input.focused_link;
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return;
        };
        // A modal overlay is shown while it is declared, and while one is shown, only popups inside
        // it open.
        if state.modal || state.open == open {
            return;
        }
        if open
            && let Some(&(modal, _)) = self.modals.last()
            && let Some(root) = self.root.as_ref()
            && !root
                .find(modal)
                .and_then(Node::popup_content)
                .is_some_and(|content| content.find(id).is_some())
        {
            return;
        }
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return;
        };
        state.open = open;
        if open {
            state.restore = focused.map(|focused| (focused, focused_link));
            self.opened.push(id);
        } else {
            let restore = state.restore.take();
            let inside = focused.is_none_or(|focused| {
                node.children
                    .get(1)
                    .is_some_and(|content| content.find(focused).is_some())
            });
            if inside {
                self.input.focused = restore.map(|(id, _)| id);
                self.input.focused_link = restore.map_or(0, |(_, link)| link);
            }
        }
        self.stale_view = true;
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
            } else if self.input.focused.is_none_or(|id| root.find(id).is_none()) {
                // Innermost first, so a restore target inside an outer overlay that is also
                // removed gives way to the outer overlay's.
                self.input.focused = restore.map(|(id, _)| id);
                self.input.focused_link = restore.map_or(0, |(_, link)| link);
            }
        }
        for id in current {
            if shown.iter().any(|(shown, _)| *shown == id) {
                continue;
            }
            let restore = self.input.focused.map(|id| (id, self.input.focused_link));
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
            self.input.focused = content.focusables().first().copied();
            self.input.focused_link = 0;
            shown.push((id, restore));
        }
        self.modals = shown;
    }

    /// Applies an edit to a text field, or commits its composition when `edit` is `None`.
    fn edit(&mut self, id: NodeId, edit: Option<Edit>, effects: &mut Effects) {
        let Some(root) = self.root.as_mut() else {
            return;
        };
        // A page is the height of the innermost scroll view containing the field.
        let view = scroll_ancestor(root, id);
        let page = view
            .and_then(|view| root.find(view))
            .map_or(self.size.y, |view| view.bounds.height());
        let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = root.find_mut(id)
        else {
            return;
        };
        let outcome = match edit {
            Some(edit) => {
                self.caret_reveal = Some(id);
                field.apply(edit, &*self.clipboard, &self.text_system, page)
            }
            None => field.commit_composition(),
        };
        // Paging scrolls the view with the caret, so the caret stays where it was on screen.
        if outcome.paged != 0.0
            && let Some(view) = view
        {
            self.scroll(view, Scroll::By(outcome.paged as f64));
        }
        let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = self.root.as_mut().and_then(|root| root.find_mut(id))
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
        self.stale_layout = true;
    }

    /// The pointer's shape, or `None` when the pointer is outside the window.
    pub fn cursor(&self) -> Option<Cursor> {
        self.input.cursor()
    }

    /// The focused text field and its caret, which positions IME windows.
    pub fn text_input(&mut self) -> Option<(NodeId, Rect)> {
        self.prepare();
        let id = self.input.focused?;
        let node = self.root.as_mut()?.find_mut(id)?;
        Some((id, field_caret(node, &self.text_system)?))
    }

    /// Scrolls every scroll view containing a node, innermost first, until the node is in view
    /// or as much of it as fits, starting from its top.
    fn reveal(&mut self, id: NodeId) {
        let Some(rect) = self
            .root
            .as_ref()
            .and_then(|root| root.find(id))
            .map(|node| node.bounds)
        else {
            return;
        };
        self.reveal_rect(id, rect);
    }

    /// Scrolls every scroll view containing a node, innermost first, until `rect`, a region of
    /// the node, is in view or as much of it as fits, starting from its top.
    fn reveal_rect(&mut self, id: NodeId, mut rect: Rect) {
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
            let NodeKind::Scroll(scroll) = &mut node.kind else {
                continue;
            };
            let viewport = node.bounds;
            // The content's arranged position, rounded to pixels, rather than the stored offset,
            // so `rect` and the offset agree.
            let current = (viewport.top - node.children[0].bounds.top) as f64;
            let offset = if rect.top < viewport.top || rect.height() > viewport.height() {
                current + (rect.top - viewport.top) as f64
            } else if rect.bottom > viewport.bottom {
                current + (rect.bottom - viewport.bottom) as f64
            } else {
                continue;
            };
            let offset = offset.clamp(0.0, scroll.max_offset(viewport.height()));
            let delta = (offset - current) as f32;
            if offset != scroll.offset {
                scroll.glide = None;
                scroll.offset = offset;
                rect = rect.offset(0.0, -delta);
                self.stale_layout = true;
            }
        }
    }

    /// Changes a list's or scroll view's offset against its current layout.
    fn scroll(&mut self, id: NodeId, scroll: Scroll) {
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let Some((offset, glide, max)) = node.scroller_mut() else {
            return;
        };
        if let Scroll::Wheel(distance) = scroll {
            let current = glide.map_or(*offset, |glide| glide.to);
            let target = (current + distance).clamp(0.0, max);
            if target == current {
                return;
            }
            if self.animate {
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
        let bounds = node.bounds;
        if let NodeKind::Scroll(state) = &mut node.kind {
            let offset = match scroll {
                Scroll::By(distance) => state.offset + distance,
                Scroll::To(offset) => offset,
                Scroll::Reveal(_) | Scroll::Wheel(_) => return,
            };
            let offset = offset.clamp(0.0, state.max_offset(bounds.height()));
            if offset != state.offset {
                state.offset = offset;
                self.stale_layout = true;
            }
            return;
        }
        let NodeKind::List(list) = &mut node.kind else {
            return;
        };
        let viewport = bounds.height();
        let offset = match scroll {
            Scroll::Wheel(_) => return,
            Scroll::By(distance) => list.offset + distance,
            Scroll::To(offset) => offset,
            Scroll::Reveal(index) => {
                let top = index as f64 * list.row_height as f64;
                let bottom = top + list.row_height as f64;
                if top < list.offset {
                    top
                } else if bottom > list.offset + viewport as f64 {
                    bottom - viewport as f64
                } else {
                    list.offset
                }
            }
        };
        let offset = offset.clamp(0.0, list.max_offset(viewport));
        if offset != list.offset {
            list.offset = offset;
            self.stale_layout = true;
        }
    }

    /// Delivers queued messages to the component, then runs tasks they started until no more
    /// messages arrive.
    pub fn update(&mut self) {
        loop {
            if self.exit.get() {
                return;
            }
            let message = self.queue.borrow_mut().pop_front();
            if let Some(message) = message {
                let mut context =
                    Context::new(&self.executor, &self.queue, &self.focus_request, &self.exit);
                self.component
                    .as_mut()
                    .unwrap()
                    .update(message, &mut context);
                self.stale_view = true;
                continue;
            }
            self.executor.run(self.executor.now());
            if self.queue.borrow().is_empty() {
                break;
            }
        }
    }

    /// Brings the retained tree and layout up to date.
    pub fn prepare(&mut self) {
        if self.component.is_none() {
            return;
        }
        if self.stale_view {
            self.stale_view = false;
            let mut context = ViewContext::new(Rc::clone(&self.queue));
            let mut element = self.component.as_ref().unwrap().view(&mut context);
            (self.title, self.on_close) = (None, None);
            if let Kind::Window(window) = element.kind {
                let WindowData {
                    content,
                    title,
                    on_close,
                } = *window;
                (element, self.title, self.on_close) = (content, title, on_close);
            }
            let mut root = reconcile(self.root.take(), element, &mut self.ids, true);
            self.sync_modals(&mut root);
            for id in std::mem::take(&mut self.opened) {
                let first = root
                    .find(id)
                    .and_then(Node::popup_content)
                    .and_then(|content| content.focusables().first().copied());
                if first.is_some() {
                    self.input.focused = first;
                    self.input.focused_link = 0;
                }
            }
            self.input.remember(&root);
            self.root = Some(root);
            self.stale_layout = true;
        }

        if self.stale_layout {
            self.stale_layout = false;
            let root = self.root.as_mut().unwrap();
            let fit = layout::Fit {
                text_system: &self.text_system,
                window: self.size.x,
                scale: self.scale,
            };
            layout::measure(root, self.size.x, &fit);
            let mut realize = layout::Realize {
                component: self.component.as_ref().unwrap(),
                ids: &mut self.ids,
                fit,
            };
            let window = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
            layout::arrange(root, window, &mut realize);
            layout::arrange_popups(root, window, &mut realize);
            let text = (self.tip.id)
                .filter(|_| self.tip.shown)
                .and_then(|id| root.find(id))
                .and_then(|node| Some((node.bounds, node.tooltip.clone()?)));
            self.tip.node = text.map(|(anchor, text)| {
                let mut node = reconcile(self.tip.node.take(), tooltip(text), realize.ids, true);
                let width = theme::TOOLTIP_MAX_WIDTH.min(self.size.x);
                layout::measure(&mut node, width, &fit);
                let bounds = layout::place(anchor, &node, window);
                layout::arrange(&mut node, bounds, &mut realize);
                node
            });
            // Realizing list rows can retire nodes, so input is checked after layout.
            self.input.retain(root);
            self.stale_frame = true;
        }

        if let Some(id) = self.caret_reveal.take()
            && let Some(caret) = self
                .root
                .as_mut()
                .and_then(|root| root.find_mut(id))
                .and_then(|node| field_caret(node, &self.text_system))
        {
            // Include the field's padding so the first and last lines show their margins.
            let rect = Rect::new(
                caret.left,
                caret.top - theme::FIELD_PADDING_Y,
                caret.right,
                caret.bottom + theme::FIELD_PADDING_Y,
            );
            self.reveal_rect(id, rect);
            if self.stale_layout {
                self.prepare();
            }
        }
    }

    /// Draws the current tree and records its hit-test geometry for [`submitted`](Self::submitted).
    pub fn paint(&mut self, surface: &dyn Surface) {
        self.prepare();
        self.stale_frame = false;
        let root = self.root.as_mut().unwrap();
        let painter = paint::Painter {
            surface,
            palette: &self.palette,
            input: &self.input,
            text_system: &self.text_system,
            caret: self.blink.visible(),
            now: self.executor.now(),
            animate: self.animate,
            fading: Cell::new(false),
            clip: Cell::new(Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y)),
        };
        self.fading = painter.paint(root, self.tip.node.as_mut());
        self.painted.clear();
        let clip = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
        collect_targets(root, clip, &mut self.painted, self.scale);
        collect_popups(root, clip, &mut self.painted, self.scale);
        if self.access.is_some() {
            self.painted_access = Some(self.build_access());
        }
    }

    /// Publishes the geometry of the last painted frame once it has been submitted. Once
    /// assistive technology has asked for a snapshot, also returns the frame's snapshot and what
    /// changed since the last one.
    pub fn submitted(&mut self) -> Option<(Arc<AccessTree>, Vec<AccessEvent>)> {
        if self.input.submitted(std::mem::take(&mut self.painted)) {
            self.stale_frame = true;
        }
        let tree = self.painted_access.take()?;
        let events = tree.changes(self.access.as_ref().unwrap());
        let tree = Arc::new(tree);
        self.access = Some(Arc::clone(&tree));
        Some((tree, events))
    }

    /// Discards the last painted frame after drawing or presentation failed.
    pub fn discard(&mut self) {
        self.painted.clear();
        self.painted_access = None;
        self.stale_frame = true;
    }

    /// The last published accessibility snapshot. The first call builds one from the current
    /// layout; from then on, each painted frame builds one, published when it is submitted.
    pub fn access(&mut self) -> Arc<AccessTree> {
        if self.access.is_none() {
            self.prepare();
            self.access = Some(Arc::new(self.build_access()));
        }
        Arc::clone(self.access.as_ref().unwrap())
    }

    fn build_access(&self) -> AccessTree {
        let focused = self.input.focused.filter(|_| self.input.window_focused);
        let focused = focused.map(|id| (id, self.input.focused_link));
        let window = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
        AccessTree::build(self.root.as_ref().unwrap(), window, focused)
    }

    #[cfg(test)]
    pub fn root(&self) -> &Node {
        self.root.as_ref().unwrap()
    }

    /// The text of the shown tooltip and where it was placed.
    #[cfg(test)]
    pub fn shown_tooltip(&self) -> Option<(String, Rect)> {
        let node = self.tip.node.as_ref()?;
        let NodeKind::Label { text, .. } = &node.children[0].kind else {
            unreachable!();
        };
        Some((text.string.clone(), node.bounds))
    }

    #[cfg(test)]
    pub fn component(&self) -> &C {
        self.component.as_ref().unwrap()
    }

    #[cfg(test)]
    pub fn component_mut(&mut self) -> &mut C {
        self.component.as_mut().unwrap()
    }

    #[cfg(test)]
    pub fn queue(&self, message: C::Message) {
        self.queue.borrow_mut().push_back(message);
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
        self.phase % 2 == 0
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

/// The window rectangle of a text field's caret.
fn field_caret(node: &mut Node, text_system: &TextSystem) -> Option<Rect> {
    let NodeKind::TextField(field) = &mut node.kind else {
        return None;
    };
    let caret = field.caret_bounds(text_system);
    let layout = field.display(text_system);
    let origin = field.origin(node.bounds, &layout);
    Some(caret.offset(origin.x, origin.y))
}

/// Closes a popup outside of input, as when a modal overlay appears: its content is dropped and
/// focus is not restored, since the overlay takes it.
fn close_popup(node: &mut Node) {
    if let NodeKind::Popup(state) = &mut node.kind {
        state.open = false;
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

/// Records hit-test targets in paint order, clipped to their ancestors' visible regions.
fn collect_targets(node: &Node, clip: Rect, targets: &mut Vec<Target>, scale: f32) {
    let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
    let bounds = intersect(node.bounds, clip);
    let mut push = |bounds: Rect, kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
            });
        }
    };
    if node.enabled && node.tooltip.is_some() {
        push(bounds, TargetKind::Tooltip);
    }
    match &node.kind {
        _ if node.is_pressable() => push(bounds, TargetKind::Pressable(node.bounds)),
        // A disabled field or link takes no pointer input, so the pointer reaches what is beneath.
        _ if !node.enabled && !matches!(node.kind, NodeKind::List(_) | NodeKind::Scroll(_)) => {}
        NodeKind::TextField(field) => {
            let layout = field.painted.clone().unwrap();
            let origin = field.origin(node.bounds, &layout);
            push(bounds, TargetKind::TextField { layout, origin });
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
            let target = ListTarget {
                top: node.bounds.top,
                offset: list.offset,
                row_height: list.row_height,
                scale,
                count: list.count,
                viewport: node.bounds.height(),
                scrollbar: list.scrollbar(node.bounds),
            };
            // A disabled list still scrolls, but its rows can't be hovered or selected.
            if node.enabled {
                push(bounds, TargetKind::List(target));
            } else {
                push(bounds, TargetKind::Viewport(target.scroll()));
            }
            for child in &node.children {
                collect_targets(child, bounds, targets, scale);
            }
            // The scrollbar overlays the rows, so it is hit tested ahead of them.
            if let Some(scrollbar) = target.scrollbar {
                targets.push(Target {
                    id: node.id,
                    bounds: intersect(scrollbar.track, bounds),
                    kind: if node.enabled {
                        TargetKind::List(target)
                    } else {
                        TargetKind::Scrollbar(target.scroll())
                    },
                });
            }
            return;
        }
        NodeKind::Scroll(scroll) => {
            let target = ScrollTarget {
                viewport: node.bounds.height(),
                line: theme::SCROLL_LINE as f64,
                scrollbar: scroll.scrollbar(node.bounds),
            };
            push(bounds, TargetKind::Viewport(target));
            collect_targets(&node.children[0], bounds, targets, scale);
            if let Some(scrollbar) = target.scrollbar {
                targets.push(Target {
                    id: node.id,
                    bounds: intersect(scrollbar.track, bounds),
                    kind: TargetKind::Scrollbar(target),
                });
            }
            return;
        }
        NodeKind::Popup(_) => {
            collect_targets(&node.children[0], clip, targets, scale);
            return;
        }
        _ => {}
    }
    for child in &node.children {
        collect_targets(child, clip, targets, scale);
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
        });
        collect_targets(content, bounds, targets, scale);
        collect_popups(content, window, targets, scale);
        return;
    }
    for child in &node.children {
        collect_popups(child, window, targets, scale);
    }
}
