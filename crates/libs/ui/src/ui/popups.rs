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
    pub(super) fn sync_declared_popups(&mut self, declared: &[(NodeId, bool)]) {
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
    pub(super) fn set_popup(&mut self, id: NodeId, open: bool, at: Option<Rect>) -> bool {
        let focus = self.input.focus();
        let focused = focus.map(|(id, _)| id);
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        // While a modal overlay is shown, only popups inside it open.
        let outside_modal = open
            && self.modals.last().is_some_and(|&(modal, _)| {
                !root
                    .find(modal)
                    .and_then(Node::popup_content)
                    .is_some_and(|content| content.find(id).is_some())
            });
        let Some(node) = root.find_mut(id) else {
            return false;
        };
        let NodeKind::Popup(state) = &mut node.kind else {
            return false;
        };
        // A modal overlay is shown while it is declared.
        if state.modal || state.open == open || outside_modal {
            return false;
        }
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
    pub(super) fn sync_declarations(&mut self) {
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
            let entry = content.selected_focusable();
            if let Some(entry) = entry.or_else(|| content.focusables().first().copied()) {
                self.input.set_focus(Some((entry, 0)));
                self.focus_reveal = Some(entry);
            }
            false
        });
        self.input.remember(&root);
        self.root = Some(root);
    }

    /// Follows the modal overlays a new view declares. Focus moves into one that appears, and
    /// returns to where it was when one is removed while focus was inside it. Showing a modal
    /// overlay closes the popups outside it.
    pub(super) fn sync_modals(&mut self, root: &mut Node) {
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
}

/// Closes a popup outside of input, as when a modal overlay appears: its content is dropped and
/// focus is not restored, since the overlay takes it.
pub(super) fn close_popup(node: &mut Node) {
    if let NodeKind::Popup(state) = &mut node.kind {
        state.open = false;
        state.at = None;
        state.restore = None;
    }
    node.children.truncate(1);
}
