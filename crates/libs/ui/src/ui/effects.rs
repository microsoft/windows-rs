use super::*;

impl<C: Component> Ui<C> {
    #[cfg(any(test, feature = "testing"))]
    pub fn event(&mut self, id: WindowId, event: Event) -> Effects {
        self.prepare();
        self.prepared_event(id, event)
    }

    /// Applies input after layout and its requests. Run the callbacks before updating the component.
    pub fn prepared_event(&mut self, id: WindowId, event: Event) -> Effects {
        if self.requests.exit.get() {
            return Effects::default();
        }
        debug_assert!(self.departures.is_empty());
        let Some(w) = self.find(id) else {
            return Effects::default();
        };
        // Focus can return before the clock observes its loss. Typing can also leave the
        // caret in place, as with Delete at the end.
        if matches!(
            event,
            Event::FocusIn
                | Event::KeyDown { .. }
                | Event::Char(_)
                | Event::Compose { .. }
                | Event::Commit(_)
        ) {
            self.windows[w].blink.restart();
        }
        let mut effects = Effects::default();
        let window = &mut self.windows[w];
        let root = window.root.as_ref().unwrap();
        let focused = window.input.focused();
        if window.input.event(event, root, window.size, &mut effects) {
            window.stale_frame = true;
        }
        if let Some(id) = window.departing_editor(focused) {
            self.edit(w, id, None, &mut effects);
        }
        if focused != self.windows[w].input.focused()
            && self.windows[w].input.focus_visible
            && let Some(id) = self.windows[w].input.focused()
            // An explicit row request replaces the selection still in the declaration.
            && !effects.scroll.iter().any(|&(target, _, scroll)| {
                target == id && matches!(scroll, Scroll::Reveal(_))
            })
        {
            self.reveal(w, id);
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
            // Record the selection even if the field's old handler cannot receive it.
            if let Some(root) = root
                && let Some((field, _)) = field_at(root, id)
                && let Some(call) = field.report_selection()
                && root.action_target(id).is_some()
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
        let Some(path) = root.path(id) else {
            return;
        };
        let node = path.last().unwrap();
        let (Some(group), Some(callback)) = (node.fit_group(), node.on_drag().cloned()) else {
            return;
        };
        let scope = path
            .iter()
            .rev()
            .skip(1)
            .find(|node| matches!(node.kind, NodeKind::List(_)))
            .map(|node| node.id);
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

    /// Resolves a submitted row against the current layout, which may have scrolled or reordered.
    pub(super) fn current_row(
        &self,
        root: &Node,
        list: NodeId,
        index: usize,
        key: ElementKey,
    ) -> Option<usize> {
        let node = root.find(list)?;
        let NodeKind::List(state) = &node.kind else {
            return None;
        };
        state.resolve_row(&node.children, self.component.as_ref()?, index, key)
    }

    pub fn has_requests(&self) -> bool {
        !self.requests.exit.get()
            && (self.requests.focus.borrow().is_some()
                || self.requests.reveal.borrow().is_some()
                || !self.requests.text.borrow().is_empty()
                || !self.departures.is_empty()
                || !self.reports.is_empty())
    }

    /// Resolves `Context::focus` and text requests against the current view and layout, or
    /// returns `None` if there are none.
    pub fn resolve_requests(&mut self) -> Option<Effects> {
        if !self.has_requests() {
            return None;
        }
        let focus = self.requests.focus.take();
        let reveal = self.requests.reveal.take();
        let text = std::mem::take(&mut *self.requests.text.borrow_mut());
        let mut effects = Effects {
            calls: std::mem::take(&mut self.reports),
            ..Effects::default()
        };
        self.prepare();
        // A field's text never held its composition, so requests that target it discard the
        // composition rather than commit it, which would move the text they name.
        for request in &text {
            if let Some((w, id)) = self.text_target(request)
                && let NodeKind::TextField(field) = &mut self.windows[w]
                    .root
                    .as_mut()
                    .unwrap()
                    .find_mut(id)
                    .unwrap()
                    .kind
                && field.discard_composition()
            {
                let editor = (id, field.generation);
                effects.cancel.push((self.windows[w].id, editor));
            }
        }
        for (window, id) in std::mem::take(&mut self.departures) {
            if let Some(w) = self.find(window) {
                self.edit(w, id, None, &mut effects);
            }
        }
        if let Some(mark) = focus {
            self.resolve_focus(&mark, &mut effects);
        }
        if let Some(mark) = reveal {
            self.resolve_reveal(&mark);
        }
        for request in text {
            self.resolve_text(request, &mut effects);
        }
        self.report_focus(&mut effects);
        self.report_selections(&mut effects);
        Some(effects)
    }

    /// Prefer the live editor across all windows. A minimized panel's old field can still
    /// record a selection, but its change handler must never receive a replacement.
    fn text_target(&self, request: &TextRequest) -> Option<(usize, NodeId)> {
        let target = match request {
            TextRequest::Select(target, _) | TextRequest::Replace(target, ..) => target,
        };
        let find = |current| {
            self.windows.iter().enumerate().find_map(|(w, window)| {
                let root = window.root.as_ref()?;
                let id = match target {
                    FieldTarget::Mark(mark) => root.field_marked(Some(mark))?,
                    FieldTarget::Session(session) => root.session_field(session, current)?,
                };
                Some((w, id))
            })
        };
        find(true).or_else(|| match request {
            TextRequest::Select(FieldTarget::Session(_), _) => find(false),
            _ => None,
        })
    }

    /// Applies a `Context::select_text` or `Context::replace_text` request to the field it
    /// targets.
    fn resolve_text(&mut self, request: TextRequest, effects: &mut Effects) {
        let Some((w, id)) = self.text_target(&request) else {
            return;
        };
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
                let root = self.windows[w].root.as_ref().unwrap();
                let NodeKind::TextField(field) = &root.find(id).unwrap().kind else {
                    unreachable!()
                };
                let range = field.projection().show_range(range);
                self.reveal_text(w, id, range);
            }
            TextRequest::Replace(_, ranges, text) => {
                self.edit(w, id, Some(Edit::ReplaceRanges(ranges, text)), effects);
            }
        }
        self.windows[w].stale_frame = true;
    }

    fn resolve_focus(&mut self, mark: &Mark, effects: &mut Effects) {
        let found = self.windows.iter().enumerate().find_map(|(w, window)| {
            let root = window.root.as_ref().unwrap().root();
            let scope = root.top_popup().map_or(root, |(_, content)| content);
            Some((w, scope.focusable_marked(mark)?))
        });
        let Some((w, target)) = found else {
            return;
        };
        let window = &mut self.windows[w];
        let focused = window.input.focused();
        // A minimized window skipped layout. Enter its declared popups before applying
        // explicit focus so restoring the window cannot replace it with the first stop.
        if !window.has_area() {
            window.settle_focus();
        }
        let root = window.root.as_ref().unwrap();
        if window.input.focus() != Some((target, 0)) {
            window.input.focus_stop((target, 0));
            window.input.remember(root);
            window.blink.restart();
            window.stale_frame = true;
        }
        if let Some(id) = window.departing_editor(focused) {
            self.edit(w, id, None, effects);
        }
        if self.windows[w].has_area() {
            self.reveal(w, target);
        } else {
            self.windows[w].focus_reveal = Some(target);
        }
    }

    /// Scrolls the first element with `mark`, in any window, into view.
    fn resolve_reveal(&mut self, mark: &Mark) {
        let found = self
            .windows
            .iter()
            .enumerate()
            .find_map(|(w, window)| Some((w, window.root.as_ref()?.find_marked(mark)?)));
        if let Some((w, id)) = found {
            self.reveal(w, id);
        }
    }
}
