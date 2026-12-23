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
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        // While a modal overlay is shown, only popups inside it open.
        let outside_modal = open
            && self
                .modals
                .last()
                .is_some_and(|&(modal, _)| !in_modal(root, modal, id));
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
        if open {
            state.open = true;
            state.at = at;
            // The popup may close with a dialog still taking focus in its content.
            state.restore.set(self.input.focus());
            self.opened.push(id);
        } else {
            close_popup(root, id, &mut self.input);
        }
        true
    }

    /// Follows what the tree declares: modal overlays shown or removed, popups declared open or
    /// closed, and focus moving into popups opened since. Called after each view and after
    /// layout builds content, such as list rows, whose declarations the view did not have.
    pub(super) fn sync_declarations(&mut self) {
        // Return focus through departing dialogs before closing their containing popups.
        let root = self.root.as_ref().unwrap();
        for index in (0..self.modals.len()).rev() {
            let (id, restore) = self.modals[index];
            if root.find(id).is_none() {
                self.modals.remove(index);
                if self
                    .input
                    .focused()
                    .is_none_or(|id| root.find(id).is_none())
                {
                    self.input.set_focus(restore);
                }
            }
        }
        // Drop suppressed popup content before discovering the overlays it declares.
        let declared = root.declared_popups();
        self.sync_declared_popups(&declared);
        let mut root = self.root.take().unwrap();
        self.sync_modals(&mut root);
        // Wait for content built during layout and for any dialog covering the popup to close.
        self.opened.retain(|&id| {
            let Some(node) = root.find(id) else {
                return false;
            };
            let NodeKind::Popup(state) = &node.kind else {
                unreachable!()
            };
            if !state.open {
                return false;
            }
            let Some(content) = node.popup_content() else {
                return true;
            };
            if self
                .modals
                .last()
                .is_some_and(|&(modal, _)| !in_modal(&root, modal, id))
            {
                return true;
            }
            let entry = content.selected_focusable();
            if let Some(entry) = entry.or_else(|| content.focusables().first().copied()) {
                // A containing dialog may have taken focus since the popup opened.
                state.restore.set(self.input.focus());
                self.input.set_focus(Some((entry, 0)));
                self.focus_reveal = Some(entry);
            }
            false
        });
        self.input.remember(&root);
        self.root = Some(root);
    }

    /// Showing a modal overlay closes the popups outside it and takes focus.
    pub(super) fn sync_modals(&mut self, root: &mut Node) {
        let current = root.modals();
        self.modals.retain(|(id, _)| current.contains(id));
        for id in current {
            if self.modals.iter().any(|(shown, _)| *shown == id) {
                continue;
            }
            // An earlier overlay may have closed the popup holding this one.
            let Some(dialog) = root.find(id).and_then(Node::popup_content) else {
                continue;
            };
            let mut outside = Vec::new();
            root.visit_popups(&mut |popup, state, content| {
                if !state.modal && dialog.find(popup).is_none() && content.find(id).is_none() {
                    outside.push(popup);
                }
            });
            // Close from the top down so the dialog saves a surviving focus target.
            for popup in outside.into_iter().rev() {
                let content = root.find(popup).unwrap().popup_content().unwrap();
                self.modals.retain(|(id, _)| content.find(*id).is_none());
                close_popup(root, popup, &mut self.input);
                root.find_mut(popup).unwrap().children.truncate(1);
            }
            let restore = self.input.focus();
            let content = root.find(id).and_then(Node::popup_content).unwrap();
            let first = content.focusables().first().copied();
            self.input.set_focus(first.map(|id| (id, 0)));
            self.modals.push((id, restore));
        }
    }
}

fn in_modal(root: &Tree, modal: NodeId, id: NodeId) -> bool {
    root.find(modal)
        .and_then(Node::popup_content)
        .is_some_and(|content| content.find(id).is_some())
}

fn close_popup(root: &mut Node, id: NodeId, input: &mut Input) {
    let node = root.find_mut(id).unwrap();
    let NodeKind::Popup(state) = &mut node.kind else {
        unreachable!()
    };
    state.open = false;
    state.at = None;
    let restore = state.restore.take();
    let Some(content) = root.find(id).unwrap().popup_content() else {
        return;
    };
    if input.focused().is_none_or(|id| content.find(id).is_some()) {
        input.set_focus(restore);
    }
    // A popup opened later can be below this one. Its return target must survive us.
    root.visit_popups(&mut |_, state, _| {
        if state
            .restore
            .get()
            .is_some_and(|(target, _)| content.find(target).is_some())
        {
            state.restore.set(restore);
        }
    });
}
