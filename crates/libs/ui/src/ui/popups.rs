use super::*;

impl WindowState {
    /// Opens or closes a popup for input, or asks the application to if it decides. Returns
    /// whether the popup opened or closed.
    pub(super) fn request_popup(
        &mut self,
        id: NodeId,
        open: bool,
        at: Option<Rect>,
        calls: &mut Vec<Box<dyn FnOnce()>>,
    ) -> bool {
        let Some(Node {
            kind: NodeKind::Popup(state),
            ..
        }) = self.root.as_mut().and_then(|root| root.find_mut(id))
        else {
            return false;
        };
        if state.modal || state.open == open {
            return false;
        }
        if let Some(callback) = &state.on_open {
            if open {
                state.at = at;
            }
            let callback = callback.clone();
            calls.push(Box::new(move || callback.call(open)));
            return false;
        }
        state.open = open;
        state.at = at;
        true
    }

    /// A modal ends presses and closes popups outside it. Resolve the outer layer first so a dialog
    /// inside a suppressed popup cannot take focus or close a visible popup.
    pub(super) fn sync_modal_scope(&mut self) {
        fn dialog(node: &Node) -> Option<(&Node, usize)> {
            if node.is_modal() {
                return Some((node, 0));
            }
            let nested = node
                .popup_content()
                .and_then(dialog)
                .map(|(modal, depth)| (modal, depth + 1));
            nested
                .into_iter()
                .chain(node.layer_children().iter().rev().filter_map(dialog))
                .min_by_key(|&(_, depth)| depth)
        }
        // Keep the popup chain containing the dialog.
        fn suppress(node: &mut Node, id: NodeId) -> bool {
            if node.id == id {
                return true;
            }
            let mut contains = false;
            for (index, child) in node.children.iter_mut().enumerate() {
                if suppress(child, id) {
                    contains = true;
                    if index == 1 && matches!(node.kind, NodeKind::Popup(_)) {
                        return true;
                    }
                }
            }
            if let NodeKind::Popup(state) = &mut node.kind
                && !state.modal
            {
                state.open = false;
                state.at = None;
                node.children.truncate(1);
            }
            contains
        }

        let root = self.root.as_mut().unwrap();
        let mut scope = root.root();
        while let Some((modal, _)) = dialog(scope) {
            scope = modal.popup_content().unwrap();
        }
        self.input.retain_press(root, scope);
        let id = scope.id;
        if id != root.id {
            suppress(root, id);
        }
    }

    pub(super) fn settle_content(&mut self, changes: &ContentChanges) -> Option<NodeId> {
        self.restore_row_focus(changes);
        self.sync_modal_scope();
        self.settle_focus();
        self.input.retain(self.root.as_ref().unwrap());
        self.departing_editor(changes.focused)
    }

    /// Follow paint order once layout has built all the layers. A retained popup keeps its
    /// focus even when the layers below it change.
    pub(super) fn settle_focus(&mut self) {
        let root = self.root.as_ref().unwrap();
        let open = root.layers();
        let previous = &self.input.layers;
        // An unchanged layer does not reclaim focus that was moved or cleared.
        // A popup without a stop may have just acquired one.
        let settled = previous.last().is_some_and(|(_, saved)| saved.is_some())
            && previous
                .iter()
                .map(|(id, _)| id)
                .eq(open.iter().map(|(id, _)| id));
        let current = self.input.focused();
        if settled && current.is_none_or(|id| root.find(id).is_some_and(Node::is_focusable)) {
            return;
        }
        let last = open.last().and_then(|(id, _)| *id);
        let mut own = None;
        let mut top = None;
        let mut layers = Vec::new();
        for (id, content) in open {
            let modal = id.is_some_and(|id| root.find(id).unwrap().is_modal());
            let saved = previous
                .iter()
                .find(|(layer, _)| *layer == id)
                .and_then(|(_, stop)| *stop);
            let node = saved.and_then(|(id, _)| content.find(id));
            let stop = match node {
                Some(node) if node.is_focusable() => saved,
                Some(node) => next_stop(content, node),
                None if modal => layer_stop(content, |node| {
                    !node
                        .behaviors
                        .iter()
                        .any(|b| matches!(b, Behavior::DeferModalFocus))
                }),
                None if id.is_some() => layer_stop(content, Node::is_selected),
                None => None,
            };
            if settled && saved.map(|(id, _)| id) == current {
                own = stop;
            }
            // A modal with no stop clears focus rather than falling through to the page.
            if stop.is_some() || modal {
                top = stop;
            }
            // A stop disabled below another layer gets focus back if it is enabled by the time that
            // layer closes. A topmost popup with no stop forgets it, so the first one it gains
            // takes focus.
            let forget = id.is_some() && id == last && stop.is_none();
            let kept = saved.filter(|_| node.is_some() && !forget);
            layers.push((id, kept.or(stop)));
        }
        self.input.layers = layers;
        // While the layers are unchanged, focus stays in its own.
        self.apply_focus(own.or(top));
    }

    fn apply_focus(&mut self, focus: Option<(NodeId, usize)>) {
        if focus != self.input.focus() {
            self.input.set_focus(focus);
            self.focus_reveal = self.input.focused();
        }
        self.input.remember(self.root.as_ref().unwrap());
    }
}

/// A disabled stop advances in its own layer, wrapping to the first stop.
fn next_stop(layer: &Node, node: &Node) -> Option<(NodeId, usize)> {
    let mut seen = false;
    layer_stop(layer, |candidate| {
        seen |= candidate.id == node.id;
        seen
    })
}

/// Find the preferred stop or fall back to the first, without entering another layer.
fn layer_stop(content: &Node, mut prefer: impl FnMut(&Node) -> bool) -> Option<(NodeId, usize)> {
    fn visit(
        node: &Node,
        first: &mut Option<NodeId>,
        prefer: &mut impl FnMut(&Node) -> bool,
    ) -> Option<NodeId> {
        let preferred = prefer(node);
        if node.is_focusable() {
            first.get_or_insert(node.id);
            if preferred {
                return Some(node.id);
            }
        }
        node.layer_children()
            .iter()
            .find_map(|child| visit(child, first, prefer))
    }
    let mut first = None;
    visit(content, &mut first, &mut prefer)
        .or(first)
        .map(|id| (id, 0))
}
