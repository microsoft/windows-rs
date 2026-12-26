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
        let Some(root) = &mut self.root else {
            return false;
        };
        // Routed input respects the modal boundary. Window deactivation can also close
        // its ancestors, but neither can call a popup awaiting declaration.
        if root.action_target(id).is_none() {
            return false;
        }
        let Some(state) = root.popup_mut(id) else {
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
        let mut active = None;
        while let Some((modal, _)) = dialog(scope) {
            active = Some(modal.id);
            scope = modal.popup_content().unwrap();
        }
        self.input.set_modal(root, active);
        let id = scope.id;
        if id != root.id {
            suppress(root, id);
        }
    }

    /// Follow paint order once layout has built all the layers. A retained popup keeps its
    /// focus even when the layers below it change.
    pub(super) fn sync_popup_focus(&mut self, open: &[NodeId]) {
        let root = self.root.as_ref().unwrap();
        if self.popup_focus.iter().map(|(id, _)| id).eq(open) {
            let Some(&(_, saved)) = self.popup_focus.last() else {
                return;
            };
            // An unchanged layer does not reclaim focus that was moved or cleared.
            // A layer without a stop may have just acquired one.
            if saved.is_some()
                && self
                    .input
                    .focused()
                    .is_none_or(|id| root.find(id).is_some_and(Node::is_focusable))
            {
                return;
            }
        }
        // A live stop belongs to the innermost content around it, not to a popup
        // around its anchor. Tab may already have moved it back to the page.
        if self.popup_focus.is_empty() {
            self.page_focus = self.input.focus();
        } else if let Some(stop) = self.input.focus()
            && root.find(stop.0).is_some()
        {
            let owner = self.popup_focus.iter_mut().rev().find(|(id, _)| {
                root.find(*id)
                    .and_then(Node::popup_content)
                    .is_some_and(|content| content.find(stop.0).is_some())
            });
            if let Some((_, saved)) = owner {
                *saved = Some(stop);
            } else {
                self.page_focus = Some(stop);
            }
        }
        let previous = std::mem::take(&mut self.popup_focus);
        let mut focus = self.page_focus;
        for &id in open {
            let popup = root.find(id).unwrap();
            let content = popup.popup_content().unwrap();
            let entry = previous
                .iter()
                .find(|(layer, _)| *layer == id)
                .and_then(|(_, stop)| *stop)
                .filter(|&(id, _)| content.find(id).is_some_and(Node::is_focusable))
                .or_else(|| popup_entry(content, popup.is_modal()).map(|id| (id, 0)));
            self.popup_focus.push((id, entry));
            if entry.is_some() || popup.is_modal() {
                focus = entry;
            }
        }
        if focus != self.input.focus() {
            self.input.set_focus(focus);
            self.focus_reveal = self.input.focused();
        }
        self.input.remember(root);
    }
}

/// Prefer the selected item to the first stop, without entering another layer.
fn popup_entry(content: &Node, modal: bool) -> Option<NodeId> {
    fn visit(node: &Node, first: &mut Option<NodeId>, modal: bool) -> Option<NodeId> {
        if node.is_focusable() {
            first.get_or_insert(node.id);
            if modal || node.is_selected() {
                return Some(node.id);
            }
        }
        node.layer_children()
            .iter()
            .find_map(|child| visit(child, first, modal))
    }
    let mut first = None;
    visit(content, &mut first, modal).or(first)
}
