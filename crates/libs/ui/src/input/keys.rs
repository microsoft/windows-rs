use super::*;

/// A key on the keyboard, for [`Framed::on_key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualKey {
    Tab,
    Enter,
    Space,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Left,
    Right,
    Backspace,
    Delete,
    Escape,
    /// A letter key, as an uppercase ASCII letter.
    Letter(u8),
    /// A digit key on the main keyboard, as an ASCII digit.
    Digit(u8),
    /// A numeric keypad digit, from 0 to 9, with Num Lock on.
    NumberPad(u8),
    /// The numeric keypad's addition key.
    Add,
    /// The numeric keypad's subtraction key.
    Subtract,
    /// The numeric keypad's multiplication key.
    Multiply,
    /// The numeric keypad's division key.
    Divide,
    /// The numeric keypad's decimal key.
    Decimal,
    /// The main keyboard's plus key on every layout (the `=` key on US layouts), as zoom
    /// shortcuts such as Ctrl+Plus use.
    Plus,
    /// The main keyboard's minus key on every layout.
    Minus,
    /// A function key, numbered from 1.
    Function(u8),
    /// Any other key. Bindings to it never match.
    Other,
}

/// A key with modifiers, for [`Framed::on_key`]. A shortcut matches only the modifiers it names,
/// so `Shortcut::new(VirtualKey::Delete)` does not match Ctrl+Delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub(crate) key: VirtualKey,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
}

impl Shortcut {
    /// The key without modifiers. Letters are matched without regard to case.
    pub fn new(key: VirtualKey) -> Self {
        let key = match key {
            VirtualKey::Letter(letter) => VirtualKey::Letter(letter.to_ascii_uppercase()),
            key => key,
        };
        Self {
            key,
            ctrl: false,
            shift: false,
        }
    }

    /// Adds the Ctrl key.
    pub fn ctrl(self) -> Self {
        Self { ctrl: true, ..self }
    }

    /// Adds the Shift key.
    pub fn shift(self) -> Self {
        Self {
            shift: true,
            ..self
        }
    }

    fn matches(&self, key: VirtualKey, shift: bool, ctrl: bool) -> bool {
        key != VirtualKey::Other && (self.key, self.shift, self.ctrl) == (key, shift, ctrl)
    }
}

impl From<VirtualKey> for Shortcut {
    fn from(key: VirtualKey) -> Self {
        Self::new(key)
    }
}

impl Input {
    pub(super) fn key_down(
        &mut self,
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        root: &Node,
        effects: &mut Effects,
    ) {
        let focused = self.focused().and_then(|id| root.find(id));
        let popup = root.top_popup();
        self.bound_key = false;

        if key == VirtualKey::Escape
            && let Some((id, _)) = popup
        {
            // Escape asks a modal overlay's owner to dismiss it; the view decides.
            match root.find(id).map(|node| &node.kind) {
                Some(NodeKind::Popup(state)) if state.modal => {
                    if let Some(callback) = state.on_dismiss.clone() {
                        effects.calls.push(Box::new(move || callback.call(())));
                    }
                }
                _ => effects.popups.push((id, false)),
            }
            return;
        }

        if let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = focused
            && field.uses(key, ctrl)
        {
            self.edit(root, effects, Edit::Key { key, shift, ctrl });
            return;
        }

        // Bindings on the focused node come first, then on each node containing it, up to the
        // innermost modal overlay, which hides the bindings outside it.
        let start = self.focused().or_else(|| root.modals().last().copied());
        let path = match start.and_then(|id| Some((id, root.ancestors(id)?))) {
            Some((id, mut path)) => {
                path.push(id);
                path
            }
            None => vec![root.id],
        };
        for id in path.into_iter().rev() {
            let Some(node) = root.find(id) else {
                continue;
            };
            if node.is_modal() {
                break;
            }
            if !node.enabled {
                continue;
            }
            if let Some(binding) = node
                .bindings
                .iter()
                .rev()
                .find(|binding| binding.shortcut.matches(key, shift, ctrl))
            {
                let callback = binding.callback.clone();
                effects.calls.push(Box::new(move || callback.call(())));
                self.bound_key = true;
                // The user is using the keyboard, so focus the binding moves, as in a calendar's
                // days, shows its ring, as browsers' `:focus-visible` does.
                self.focus_visible |= self.focus.is_some();
                return;
            }
        }

        // A popup placed beside its anchor, such as a submenu, opens with Right and closes with
        // Left.
        if key == VirtualKey::Right
            && let Some(id) = self.focused()
            && let Some(node) = anchoring_popup(root, id)
            && let NodeKind::Popup(state) = &node.kind
            && state.side
            && !state.open
        {
            self.focus_visible = true;
            effects.popups.push((node.id, true));
            return;
        }
        if key == VirtualKey::Left
            && let Some((id, _)) = popup
            && let Some(NodeKind::Popup(state)) = root.find(id).map(|node| &node.kind)
            && state.side
        {
            self.focus_visible = true;
            effects.popups.push((id, false));
            return;
        }

        if matches!(
            key,
            VirtualKey::Left
                | VirtualKey::Right
                | VirtualKey::Up
                | VirtualKey::Down
                | VirtualKey::Home
                | VirtualKey::End
        ) && let Some(id) = self.focused()
            && !(matches!(focused.map(|node| &node.kind), Some(NodeKind::List(_)))
                && !matches!(key, VirtualKey::Left | VirtualKey::Right))
            && let Some((group, roving)) = root.roving_group(id)
        {
            // A menu bar moves along its row; Down opens the focused menu.
            if roving == Roving::Menus && matches!(key, VirtualKey::Up | VirtualKey::Down) {
                if key == VirtualKey::Down
                    && let Some(node) = anchoring_popup(root, id)
                {
                    self.focus_visible = true;
                    effects.popups.push((node.id, true));
                }
                return;
            }
            let items = group.focusables();
            if let Some(index) = items.iter().position(|&item| item == id) {
                let last = items.len() - 1;
                let next = items[match key {
                    VirtualKey::Home => 0,
                    VirtualKey::End => last,
                    VirtualKey::Left | VirtualKey::Up => index.checked_sub(1).unwrap_or(last),
                    _ => (index + 1) % items.len(),
                }];
                self.focus_stop((next, 0));
                self.focus_visible = true;
                if roving == Roving::Select && next != id {
                    click(root, next, effects);
                }
            }
            return;
        }

        // In a menu bar's menu, Left and Right move to the previous or next menu.
        if matches!(key, VirtualKey::Left | VirtualKey::Right)
            && let Some((top, _)) = popup
            && let Some((menu, title, group)) = bar_menu(root, top)
        {
            let items = group_items(root, group);
            if let Some(index) = items.iter().position(|&item| item == title) {
                let next = if key == VirtualKey::Right {
                    (index + 1) % items.len()
                } else {
                    index.checked_sub(1).unwrap_or(items.len() - 1)
                };
                self.focus_visible = true;
                self.switch_menu(root, menu, items[next], effects);
            }
            return;
        }

        match key {
            VirtualKey::Tab => {
                // Focus stays within an open popup.
                let order = self.stops(root, popup.map_or(root, |(_, content)| content));
                if !order.is_empty() {
                    let next = match (self.stop_index(&order), shift) {
                        (None, false) => 0,
                        (None, true) => order.len() - 1,
                        (Some(index), false) => (index + 1) % order.len(),
                        (Some(index), true) => (index + order.len() - 1) % order.len(),
                    };
                    self.focus_stop(order[next]);
                }
                self.focus_visible = true;
            }
            VirtualKey::Enter => {
                if let Some(node) = focused.filter(|node| node.is_pressable()) {
                    self.focus_visible = true;
                    click(root, node.id, effects);
                } else if let Some(Node {
                    id,
                    kind: NodeKind::Label { .. },
                    ..
                }) = focused
                {
                    self.focus_visible = true;
                    invoke_link(root, *id, self.focused_link(), effects);
                } else if let Some(Node {
                    id,
                    kind: NodeKind::List(list),
                    ..
                }) = focused
                    && let Some(index) = list.selected.filter(|&index| index < list.count)
                {
                    self.focus_visible = true;
                    invoke_row(root, *id, index, effects);
                }
            }
            VirtualKey::Space => {
                if let Some(node) = focused.filter(|node| node.is_pressable())
                    && self.pressed.is_none()
                {
                    self.focus_visible = true;
                    self.pressed = Some(Press::Keyboard(node.id));
                }
            }
            // A tree expands and collapses its selected row, or moves between parent and child.
            VirtualKey::Left | VirtualKey::Right
                if let Some(Node {
                    id,
                    kind: NodeKind::List(list),
                    ..
                }) = focused
                    && list.tree.is_some() =>
            {
                self.focus_visible = true;
                if let Some(index) = list.selected
                    && let Some(item) = list.tree_item(index)
                {
                    let next = match (key, item.expanded) {
                        (VirtualKey::Right, Some(false)) | (VirtualKey::Left, Some(true)) => {
                            expand_row(list, index, key == VirtualKey::Right, effects);
                            None
                        }
                        (VirtualKey::Right, Some(true)) => Some(index + 1).filter(|&child| {
                            list.tree_item(child)
                                .is_some_and(|child| child.depth > item.depth)
                        }),
                        (VirtualKey::Left, _) => list.tree_parent(index),
                        _ => None,
                    };
                    if let Some(next) = next {
                        select(root, *id, next, effects);
                        effects
                            .scroll
                            .push((*id, Axis::Vertical, Scroll::Reveal(next)));
                    }
                }
            }
            // A list wider than its viewport scrolls horizontally.
            VirtualKey::Left | VirtualKey::Right => {
                if let Some(Node {
                    id,
                    kind: NodeKind::List(_),
                    ..
                }) = focused
                {
                    self.focus_visible = true;
                    let lines = if key == VirtualKey::Left { -1.0 } else { 1.0 };
                    effects
                        .scroll
                        .push((*id, Axis::Horizontal, Scroll::Lines(lines)));
                }
            }
            VirtualKey::Up
            | VirtualKey::Down
            | VirtualKey::PageUp
            | VirtualKey::PageDown
            | VirtualKey::Home
            | VirtualKey::End => {
                if let Some(
                    node @ Node {
                        kind: NodeKind::List(list),
                        ..
                    },
                ) = focused
                {
                    self.focus_visible = true;
                    if let Some(index) = navigate(list, key) {
                        select(root, node.id, index, effects);
                        effects
                            .scroll
                            .push((node.id, Axis::Vertical, Scroll::Reveal(index)));
                    }
                } else if let Some((_, content)) = popup
                    && matches!(key, VirtualKey::Up | VirtualKey::Down)
                {
                    // Like a menu, the arrow keys move focus through the popup and wrap.
                    let order = self.stops(root, content);
                    if !order.is_empty() {
                        let next = match (self.stop_index(&order), key) {
                            (None, _) => 0,
                            (Some(index), VirtualKey::Up) => {
                                (index + order.len() - 1) % order.len()
                            }
                            (Some(index), _) => (index + 1) % order.len(),
                        };
                        if let Some(Press::Keyboard(_)) = self.pressed {
                            self.pressed = None;
                        }
                        self.set_focus(Some(order[next]));
                        self.focus_visible = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// The position of the focused node, or link, in a focus order.
    fn stop_index(&self, order: &[(NodeId, usize)]) -> Option<usize> {
        order.iter().position(|stop| Some(*stop) == self.focus)
    }

    /// Records the focused element as the one to return to in its stack with roving focus. Called
    /// wherever focus may have moved, with the tree it moved in.
    pub fn remember(&mut self, root: &Node) {
        if let Some(id) = self.focused()
            && let Some((group, _)) = root.roving_group(id)
        {
            self.roving.retain(|(other, _)| *other != group.id);
            self.roving.push((group.id, id));
        }
    }

    /// Closes the menu-bar menu `menu` and moves focus to `title`, opening its menu. Focus moves
    /// first, so the closing menu does not restore it and the opening one returns it to `title`.
    pub(super) fn switch_menu(
        &mut self,
        root: &Node,
        menu: NodeId,
        title: NodeId,
        effects: &mut Effects,
    ) {
        self.focus_stop((title, 0));
        effects.popups.push((menu, false));
        if let Some(node) = anchoring_popup(root, title) {
            effects.popups.push((node.id, true));
        }
    }

    /// Moves focus to a node and link, ending the press of a held key if focus moves.
    pub fn focus_stop(&mut self, stop: (NodeId, usize)) {
        if self.focus != Some(stop)
            && let Some(Press::Keyboard(_)) = self.pressed
        {
            self.pressed = None;
        }
        self.set_focus(Some(stop));
    }
}

/// Moves a list selection with the keyboard, using the current layout.
fn navigate(list: &ListState, key: VirtualKey) -> Option<usize> {
    let last = list.count.checked_sub(1)?;
    let page = if list.row_height > 0.0 {
        ((list.viewport.height() / list.row_height).floor() as usize).max(1)
    } else {
        1
    };
    let first_visible = list.visible().start;
    let index = match (key, list.selected) {
        (VirtualKey::Home, _) => 0,
        (VirtualKey::End, _) => last,
        (_, None) => first_visible,
        (VirtualKey::Up, Some(index)) => index.saturating_sub(1),
        (VirtualKey::Down, Some(index)) => index + 1,
        (VirtualKey::PageUp, Some(index)) => index.saturating_sub(page),
        (VirtualKey::PageDown, Some(index)) => index + page,
        _ => return None,
    };
    Some(index.min(last))
}

/// The focusable nodes within `node` in tree order, with one from each stack with roving focus:
/// the focused one, else the selected one, else the one focused last, else the first.
fn roving_stops(
    node: &Node,
    focused: Option<NodeId>,
    roving: &[(NodeId, NodeId)],
    stops: &mut Vec<NodeId>,
) {
    if let NodeKind::Stack(props, _) = &node.kind
        && props.roving.is_some()
        && node.enabled
    {
        let items = node.focusables();
        let last = roving
            .iter()
            .find(|(group, _)| *group == node.id)
            .map(|(_, id)| *id);
        let selected = items.iter().copied().find(|&id| {
            matches!(node.find(id).map(|item| &item.kind), Some(NodeKind::Stack(props, _)) if props.selected)
        });
        let entry = [focused, selected, last]
            .into_iter()
            .flatten()
            .find(|id| items.contains(id))
            .or(items.first().copied());
        stops.extend(entry);
        return;
    }
    // A list's header comes before the rows, which the list's own stop stands for.
    let header = match &node.kind {
        NodeKind::List(list) => list.header as usize,
        _ => 0,
    };
    for child in &node.children[..header] {
        roving_stops(child, focused, roving, stops);
    }
    if node.is_focusable() {
        stops.push(node.id);
    }
    for child in &node.children[header..] {
        roving_stops(child, focused, roving, stops);
    }
}

impl Input {
    /// The focus order within `node`: each focusable node, except within stacks with roving
    /// focus, with each link of a label a stop of its own.
    fn stops(&self, root: &Node, node: &Node) -> Vec<(NodeId, usize)> {
        let mut ids = Vec::new();
        roving_stops(node, self.focused(), &self.roving, &mut ids);
        stops(root, ids)
    }
}

fn stops(root: &Node, ids: Vec<NodeId>) -> Vec<(NodeId, usize)> {
    ids.into_iter()
        .flat_map(|id| {
            let count = match root.find(id).map(|node| &node.kind) {
                Some(NodeKind::Label { links, .. }) => links.len(),
                _ => 1,
            };
            (0..count).map(move |index| (id, index))
        })
        .collect()
}
