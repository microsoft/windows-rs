use super::*;

impl WindowState {
    pub(super) fn departing_editor(&self, previous: Option<NodeId>) -> Option<NodeId> {
        let id = previous.filter(|&id| Some(id) != self.input.focused())?;
        let NodeKind::TextField(field) = &self.root.as_ref()?.find(id)?.kind else {
            return None;
        };
        field.composition.as_ref().map(|_| id)
    }

    pub(super) fn reveal_after_rewrap(&mut self, realize: &layout::Placement) {
        if let Some((before, after)) = realize.wrap_widths
            && realize.fit.exceeds((before - after).abs(), 0.0)
            && (self.input.window_focused || self.focus_reveal == realize.focused)
            && self.input.focused() == realize.focused
        {
            self.caret_reveal = realize.focused;
        }
    }
}

impl<C: Component> Ui<C> {
    /// Resolve a drag into estimated text before painting or publishing the first snapshot.
    /// Wait until then so the tick's measurement counts towards the visible range.
    pub(super) fn prepare_visible_text(&mut self, w: usize) {
        let window = &self.windows[w];
        if !window.check_visible_text || !window.has_area() || self.component.is_none() {
            return;
        }
        let bounds = Rect::from_xywh(0.0, 0.0, window.size.x, window.size.y);
        // Shrinking one document can expose another. Continue only while the number of
        // pending documents falls: a panel can replace its children on every pass.
        let mut remaining = usize::MAX;
        while std::mem::take(&mut self.windows[w].check_visible_text) {
            let mut pending = 0;
            let root = self.windows[w].root.as_ref().unwrap();
            if !measure_visible(root, bounds, bounds, &mut pending) {
                break;
            }
            self.windows[w].stale_layout = true;
            self.layout(w);
            if pending == 0 || pending >= remaining {
                break;
            }
            remaining = pending;
        }
    }

    /// Measures the next batch of the first text field in the window whose text is not measured
    /// yet, if `batch` is still set, and lays out again, since the estimated height of the rest
    /// changes. Fields after it wait for later ticks. A query can measure the rest of a text after
    /// layout, so a window whose fields are all measured is laid out again.
    pub(super) fn measure(&mut self, w: usize, batch: &mut bool) {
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

    /// Sets the time the caret spends shown, then hidden, or `None` for a steady caret.
    /// After `timeout` without a restart it stays shown. `None` means no timeout.
    pub fn set_caret_blink(&mut self, interval: Option<Duration>, timeout: Option<Duration>) {
        let interval = interval.filter(|interval| !interval.is_zero());
        if self.blink_interval == interval && self.blink_timeout == timeout {
            return;
        }
        self.blink_interval = interval;
        self.blink_timeout = timeout;
        for window in &mut self.windows {
            window.blink.restart();
            window.stale_frame = true;
        }
    }

    /// The caret that blinks: in the focused text field of a focused window, when no selection
    /// hides it. Its position is part of the key, so moving it restarts the blink.
    pub(super) fn blinking_caret(&self, w: usize) -> Option<BlinkingCaret> {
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
        (field.editing().selection().is_empty() || composing.is_some()).then_some((
            id,
            field.editing().caret,
            field.editing().upstream,
            composing,
        ))
    }

    /// Scrolls the views around a text field to show the lines of a range of its displayed
    /// text. A single-line field keeps showing its caret.
    pub(super) fn reveal_text(&mut self, w: usize, id: NodeId, range: Range<Shown>) {
        let rect = self.place_in_field(
            w,
            id,
            |field, text_system| field.range_lines(range, text_system),
            |field, bounds, lines, text_system| field.lines_rect(bounds, *lines, text_system),
        );
        if let Some(rect) = rect {
            self.reveal_field_rect(w, id, rect);
        }
    }

    pub(super) fn reveal_field_rect(&mut self, w: usize, id: NodeId, mut rect: Rect) {
        // An insertion point in a field without padding still paints a caret.
        rect.right = rect.right.max(rect.left + FieldState::CARET_WIDTH);
        self.windows[w].reveal_text_rect(id, rect);
        self.layout_pass(w, false);
    }

    /// The window rectangle of a text field's caret.
    pub(super) fn field_caret(&mut self, w: usize, id: NodeId) -> Option<Rect> {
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
    pub(super) fn place_in_field<T>(
        &mut self,
        w: usize,
        id: NodeId,
        query: impl FnOnce(&mut FieldState, &TextSystem) -> (T, bool),
        place: impl FnOnce(&mut FieldState, Rect, &T, &TextSystem) -> Rect,
    ) -> Option<Rect> {
        let (field, _) = field_at(self.windows[w].root.as_mut()?, id)?;
        let (region, measuring) = query(field, &self.text_system);
        if measuring {
            self.windows[w].stale_layout = true;
            self.layout_pass(w, false);
        }
        let (field, bounds) = field_at(self.windows[w].root.as_mut()?, id)?;
        Some(place(field, bounds, &region, &self.text_system))
    }

    /// Applies an edit to a text field, or commits its composition when `edit` is `None`.
    pub(super) fn edit(&mut self, w: usize, id: NodeId, edit: Option<Edit>, effects: &mut Effects) {
        let window = &mut self.windows[w];
        let Some(root) = window.root.as_mut() else {
            return;
        };
        // Focus can leave a retained field before layout declares it again. Its old
        // change handler cannot accept a commit on behalf of the new view.
        if edit.is_none() && root.action_target(id).is_none() {
            if let Some((field, _)) = field_at(root, id)
                && field.composition.take().is_some()
            {
                effects.cancel.push((window.id, (id, field.generation)));
            }
            return;
        }
        let view = paging_view(root, id);
        let page = view.map_or(window.size.y, |(_, height)| height);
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
        if outcome.cancel_composition {
            effects.cancel.push((window.id, (id, field.generation)));
        }
        // Paging scrolls the view with the caret, so the caret stays where it was on screen.
        if outcome.paged != 0.0
            && let Some((view, _)) = view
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
                let text = field.editing().text.clone();
                effects.calls.push(Box::new(move || callback.call(text)));
            }
            // The next declaration decides the text, whether or not the application handles it.
            self.stale_view = true;
        }
        self.windows[w].stale_layout = true;
    }

    /// The focused text field with its session generation, which changes when it switches
    /// sessions, and its caret, which positions IME windows.
    pub fn text_input(&mut self, id: WindowId) -> Option<TextInput> {
        self.prepare_view();
        let w = self.find(id)?;
        self.layout(w);
        let window = &mut self.windows[w];
        let id = window.input.focused()?;
        let retained = !window.has_area() && window.root.as_ref()?.action_target(id).is_none();
        let (field, bounds) = field_at(window.root.as_mut()?, id)?;
        if retained {
            // Returning None detaches the IME. The display may already belong to a
            // different field, so discard only this field's composition.
            field.composition = None;
            return None;
        }
        // Password fields turn the IME off, as WinUI's does.
        if field.password {
            return None;
        }
        let caret = field.caret_bounds(&self.text_system);
        Some(TextInput {
            editor: (id, field.generation),
            caret: field.window_rect(bounds, caret, &self.text_system),
            scale: window.scale,
        })
    }
}

// At a soft wrap the same offset can end one line or start the next.
pub(super) type BlinkingCaret = (NodeId, usize, bool, Option<usize>);

/// The caret blink cycle. It restarts shown whenever the caret moves or the user types.
#[derive(Default)]
pub(super) struct Blink {
    caret: Option<BlinkingCaret>,
    /// When the cycle started, or `None` if it restarts at the next tick.
    start: Option<Instant>,
    hidden: bool,
    pub(super) next: Option<Instant>,
}

impl Blink {
    pub(super) fn restart(&mut self) {
        self.start = None;
        self.hidden = false;
        self.next = None;
    }

    /// Updates the cycle for the clock and returns whether the caret's visibility changed.
    pub(super) fn tick(
        &mut self,
        caret: Option<BlinkingCaret>,
        now: Instant,
        interval: Option<Duration>,
        timeout: Option<Duration>,
    ) -> bool {
        if self.caret != caret {
            self.caret = caret;
            self.restart();
        }
        let (Some(interval), Some(_)) = (interval, self.caret) else {
            return false;
        };
        let start = *self.start.get_or_insert(now);
        let elapsed = now - start;
        if timeout.is_some_and(|limit| elapsed >= limit) {
            self.next = None;
            return std::mem::take(&mut self.hidden);
        }
        let phase = elapsed.as_nanos() / interval.as_nanos();
        let nanos = interval.as_nanos() * (phase + 1);
        let next = Duration::new(
            (nanos / 1_000_000_000) as u64,
            (nanos % 1_000_000_000) as u32,
        );
        self.next = Some(start + timeout.map_or(next, |limit| limit.min(next)));
        let hidden = !phase.is_multiple_of(2);
        std::mem::replace(&mut self.hidden, hidden) != hidden
    }

    pub(super) fn visible(&self) -> bool {
        !self.hidden
    }
}

/// Whether a text field in a tree has text not measured yet.
pub(super) fn measuring(node: &Node) -> bool {
    matches!(&node.kind, NodeKind::TextField(field) if field.measuring())
        || node.children.iter().any(measuring)
}

/// Resolve the visible text after slot clips are known. Reaching the end of a document
/// replaces its estimated height, so layout can clamp a scroll past the actual end.
fn measure_visible(node: &Node, clip: Rect, window: Rect, pending: &mut usize) -> bool {
    let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
    if let NodeKind::TextField(field) = &node.kind
        && let Some(document) = field.document()
        && document.pending()
    {
        let visible = intersect(node.bounds, clip);
        if visible.width() > 0.0 && visible.height() > 0.0 {
            document.measure_to(visible.bottom - field.origin(node.bounds, &document).y);
        }
        if !document.pending() {
            return true;
        }
        *pending += 1;
    }
    let mut finished = false;
    for (index, child) in node.children.iter().enumerate() {
        let clip = match &node.kind {
            NodeKind::List(list) if list.header && index == 0 => {
                intersect(clip, list.header_band(node.bounds))
            }
            NodeKind::Popup(_) if index == 1 => intersect(window, child.bounds),
            _ => node
                .scroll()
                .map_or(clip, |(scroll, _)| intersect(clip, scroll.viewport)),
        };
        finished |= measure_visible(child, clip, window, pending);
    }
    finished
}

/// A text field in a tree, with its bounds.
pub(super) fn field_at(root: &mut Node, id: NodeId) -> Option<(&mut FieldState, Rect)> {
    match root.find_mut(id)? {
        Node {
            kind: NodeKind::TextField(field),
            bounds,
            ..
        } => Some((field, *bounds)),
        _ => None,
    }
}
