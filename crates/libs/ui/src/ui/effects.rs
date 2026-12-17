use super::*;

impl<C: Component> Ui<C> {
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
    pub(super) fn report_focus(&mut self, effects: &mut Effects) {
        for window in &mut self.windows {
            if let Some(root) = &window.root {
                window.input.report_focus(root, &mut effects.calls);
            }
        }
    }

    /// Reports each edited field's selection to its `on_select` handler if it changed.
    pub(super) fn report_selections(&mut self, effects: &mut Effects) {
        for (w, id) in std::mem::take(&mut self.selections) {
            let root = self
                .windows
                .get_mut(w)
                .and_then(|window| window.root.as_mut());
            if let Some((field, _)) = root.and_then(|root| field_at(root, id))
                && let Some(call) = field.report_selection()
            {
                effects.calls.push(Box::new(call));
            }
        }
    }

    /// Reports the start of a drag on a stack in a fit group with the widest natural width in
    /// its group, measured within the nearest enclosing list or the window. Measuring changes the
    /// nodes' desired sizes, so the window is laid out again.
    pub(super) fn fit(&mut self, w: usize, id: NodeId, mut drag: Drag, effects: &mut Effects) {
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
    pub(super) fn current_row(
        &self,
        root: &Node,
        list: NodeId,
        index: usize,
        key: Key,
    ) -> Option<usize> {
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
    pub(super) fn resolve_text(
        &mut self,
        request: TextRequest,
        effects: &mut Effects,
    ) -> Option<usize> {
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
    pub(super) fn resolve_focus(&mut self, mark: &Mark, effects: &mut Effects) -> Option<usize> {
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
}

/// What resolving application requests leaves for the host.
pub(crate) struct Resolved {
    /// Change and selection handlers to run without the host borrowed.
    pub calls: Vec<Box<dyn FnOnce()>>,
    /// Windows whose focused field committed its composition, so the IME must discard its own.
    pub cancel: Vec<WindowId>,
}
