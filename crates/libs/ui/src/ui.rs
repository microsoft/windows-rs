use super::*;

/// The window-independent part of a running component: view, retained tree, layout, and input.
pub(crate) struct Ui<C: Component> {
    component: C,
    text_system: TextSystem,
    queue: Queue<C::Message>,
    root: Option<Node>,
    ids: Ids,
    size: Vector2,
    pub input: Input,
    pub clipboard: Rc<dyn Clipboard>,
    painted: Vec<Target>,
    /// Popups opened since the last view, which take focus once their content exists.
    opened: Vec<NodeId>,
    dark: bool,
    stale_view: bool,
    stale_layout: bool,
    stale_frame: bool,
}

impl<C: Component> Ui<C> {
    pub fn new(text_system: TextSystem, component: C) -> Self {
        Self {
            component,
            text_system,
            queue: Rc::default(),
            root: None,
            ids: Ids::default(),
            size: Vector2::zero(),
            input: Input::default(),
            clipboard: Rc::new(RefCell::new(None::<String>)),
            painted: Vec::new(),
            opened: Vec::new(),
            dark: false,
            stale_view: true,
            stale_layout: true,
            stale_frame: true,
        }
    }

    /// Sets the client size in device-independent pixels.
    pub fn resize(&mut self, size: Vector2) {
        if self.size != size {
            self.size = size;
            self.stale_layout = true;
        }
    }

    /// Requests a frame without changing the view or layout, for example after `WM_PAINT`.
    pub fn invalidate(&mut self) {
        self.stale_frame = true;
    }

    /// Selects the dark or light palette.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.stale_frame = true;
        }
    }

    pub fn needs_frame(&self) -> bool {
        self.stale_view || self.stale_layout || self.stale_frame
    }

    /// Applies an input event. The caller invokes the returned callbacks after releasing any
    /// borrow of this object, then calls [`update`](Self::update).
    pub fn event(&mut self, event: Event) -> Effects {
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
        effects
    }

    /// Opens or closes a popup. Closing returns focus from its content to where it was before
    /// the popup opened.
    fn set_popup(&mut self, id: NodeId, open: bool) {
        let focused = self.input.focused;
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return;
        };
        if state.open == open {
            return;
        }
        state.open = open;
        if open {
            state.restore = focused;
            self.opened.push(id);
        } else {
            let restore = state.restore.take();
            let inside = focused.is_none_or(|focused| {
                node.children
                    .get(1)
                    .is_some_and(|content| content.find(focused).is_some())
            });
            if inside {
                self.input.focused = restore;
            }
        }
        self.stale_view = true;
    }

    /// Applies an edit to a text field, or commits its composition when `edit` is `None`.
    fn edit(&mut self, id: NodeId, edit: Option<Edit>, effects: &mut Effects) {
        let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = self.root.as_mut().and_then(|root| root.find_mut(id))
        else {
            return;
        };
        let outcome = match edit {
            Some(edit) => field.apply(edit, &*self.clipboard, &self.text_system),
            None => field.commit_composition(),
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

    /// The focused text field and its caret, which positions IME windows.
    pub fn text_input(&mut self) -> Option<(NodeId, Rect)> {
        self.prepare();
        let id = self.input.focused?;
        let node = self.root.as_mut()?.find_mut(id)?;
        let NodeKind::TextField(field) = &mut node.kind else {
            return None;
        };
        let caret = field.caret_bounds(&self.text_system);
        let origin = field_origin(node.bounds, field.scroll, &field.display(&self.text_system));
        Some((id, caret.offset(origin.x, origin.y)))
    }

    /// Scrolls every scroll view containing a node, innermost first, until the node is in view
    /// or as much of it as fits, starting from its top.
    fn reveal(&mut self, id: NodeId) {
        let root = self.root.as_mut().unwrap();
        let Some(ancestors) = root.ancestors(id) else {
            return;
        };
        let mut rect = root.find(id).unwrap().bounds;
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
            let offset = if rect.top < viewport.top || rect.height() > viewport.height() {
                scroll.offset + (rect.top - viewport.top) as f64
            } else if rect.bottom > viewport.bottom {
                scroll.offset + (rect.bottom - viewport.bottom) as f64
            } else {
                continue;
            };
            let offset = offset.clamp(0.0, scroll.max_offset(viewport.height()));
            let delta = (offset - scroll.offset) as f32;
            if delta != 0.0 {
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
        let bounds = node.bounds;
        if let NodeKind::Scroll(state) = &mut node.kind {
            let offset = match scroll {
                Scroll::By(distance) => state.offset + distance,
                Scroll::To(offset) => offset,
                Scroll::Reveal(_) => return,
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

    /// Delivers queued messages to the component.
    pub fn update(&mut self) {
        loop {
            let message = self.queue.borrow_mut().pop_front();
            let Some(message) = message else {
                break;
            };
            self.component.update(message);
            self.stale_view = true;
        }
    }

    /// Brings the retained tree and layout up to date.
    pub fn prepare(&mut self) {
        if self.stale_view {
            self.stale_view = false;
            let mut context = ViewContext::new(Rc::clone(&self.queue));
            let element = self.component.view(&mut context);
            let root = reconcile(self.root.take(), element, &mut self.ids);
            for id in std::mem::take(&mut self.opened) {
                let first = root
                    .find(id)
                    .and_then(Node::popup_content)
                    .and_then(|content| content.focusables().first().copied());
                if first.is_some() {
                    self.input.focused = first;
                }
            }
            self.root = Some(root);
            self.stale_layout = true;
        }

        if self.stale_layout {
            self.stale_layout = false;
            let root = self.root.as_mut().unwrap();
            layout::measure(root, &self.text_system);
            let mut realize = layout::Realize {
                component: &self.component,
                ids: &mut self.ids,
                text_system: &self.text_system,
            };
            let window = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
            layout::arrange(root, window, &mut realize);
            layout::arrange_popups(root, window, &mut realize);
            // Realizing list rows can retire nodes, so input is checked after layout.
            self.input.retain(root);
            self.stale_frame = true;
        }
    }

    /// Draws the current tree and records its hit-test geometry for [`submitted`](Self::submitted).
    pub fn paint(&mut self, surface: &dyn Surface) {
        self.prepare();
        self.stale_frame = false;
        let root = self.root.as_mut().unwrap();
        let palette = if self.dark {
            &theme::DARK
        } else {
            &theme::LIGHT
        };
        paint::paint(surface, root, &self.input, palette, &self.text_system);
        self.painted.clear();
        let clip = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
        collect_targets(root, clip, &mut self.painted);
        collect_popups(root, clip, &mut self.painted);
    }

    /// Publishes the geometry of the last painted frame once it has been submitted.
    pub fn submitted(&mut self) {
        if self.input.submitted(std::mem::take(&mut self.painted)) {
            self.stale_frame = true;
        }
    }

    /// Discards the last painted frame after drawing or presentation failed.
    pub fn discard(&mut self) {
        self.painted.clear();
        self.stale_frame = true;
    }

    #[cfg(test)]
    pub fn root(&self) -> &Node {
        self.root.as_ref().unwrap()
    }

    #[cfg(test)]
    pub fn component(&self) -> &C {
        &self.component
    }

    #[cfg(test)]
    pub fn component_mut(&mut self) -> &mut C {
        &mut self.component
    }

    #[cfg(test)]
    pub fn queue(&self, message: C::Message) {
        self.queue.borrow_mut().push_back(message);
    }
}

/// The window position of a text field's layout origin.
pub(crate) fn field_origin(bounds: Rect, scroll: f32, layout: &TextLine) -> Vector2 {
    let height = layout.size().y;
    Vector2::new(
        bounds.left + theme::FIELD_PADDING_X - scroll,
        bounds.top + (bounds.height() - height) / 2.0,
    )
}

fn intersect(a: Rect, b: Rect) -> Rect {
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
fn collect_targets(node: &Node, clip: Rect, targets: &mut Vec<Target>) {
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
    match &node.kind {
        kind if kind.is_pressable() => push(bounds, TargetKind::Pressable),
        NodeKind::TextField(field) => {
            let layout = field.painted.clone().unwrap();
            let origin = field_origin(node.bounds, field.scroll, &layout);
            push(bounds, TargetKind::TextField { layout, origin });
        }
        NodeKind::List(list) => {
            let target = ListTarget {
                top: node.bounds.top,
                offset: list.offset,
                row_height: list.row_height,
                count: list.count,
                viewport: node.bounds.height(),
                scrollbar: list.scrollbar(node.bounds),
            };
            push(bounds, TargetKind::List(target));
            for child in &node.children {
                collect_targets(child, bounds, targets);
            }
            // The scrollbar overlays the rows, so it is hit tested ahead of them.
            if let Some(scrollbar) = target.scrollbar {
                targets.push(Target {
                    id: node.id,
                    bounds: intersect(scrollbar.track, bounds),
                    kind: TargetKind::List(target),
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
            collect_targets(&node.children[0], bounds, targets);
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
            collect_targets(&node.children[0], clip, targets);
            return;
        }
        _ => {}
    }
    for child in &node.children {
        collect_targets(child, clip, targets);
    }
}

/// Records the targets of open popups after all others, each starting a layer.
fn collect_popups(node: &Node, window: Rect, targets: &mut Vec<Target>) {
    if let (NodeKind::Popup(_), [anchor, content]) = (&node.kind, &node.children[..]) {
        collect_popups(anchor, window, targets);
        let bounds = intersect(content.bounds, window);
        targets.push(Target {
            id: node.id,
            bounds,
            kind: TargetKind::Layer,
        });
        collect_targets(content, bounds, targets);
        collect_popups(content, window, targets);
        return;
    }
    for child in &node.children {
        collect_popups(child, window, targets);
    }
}
