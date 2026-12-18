use super::*;

/// How far Ctrl+Left and Ctrl+Right resize an element, in DIPs.
const RESIZE_STEP: f32 = 20.0;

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
    /// Shift, Ctrl, Alt, or a Windows key. Bindings to it never match.
    Modifier,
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
        !matches!(key, VirtualKey::Other | VirtualKey::Modifier)
            && (self.key, self.shift, self.ctrl) == (key, shift, ctrl)
    }
}

/// Where an [access key](Framed::access_key) tip is shown, against the element's visible bounds.
/// A tip is kept within the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyTipPlacement {
    /// Below the element, centered.
    #[default]
    Bottom,
    /// Above the element, centered.
    Top,
    /// Left of the element, centered vertically.
    Left,
    /// Right of the element, centered vertically.
    Right,
    /// Over the center of the element.
    Center,
}

impl From<VirtualKey> for Shortcut {
    fn from(key: VirtualKey) -> Self {
        Self::new(key)
    }
}

/// A key press as it is routed, without Alt.
#[derive(Clone, Copy)]
struct Stroke {
    key: VirtualKey,
    shift: bool,
    ctrl: bool,
    repeat: bool,
}

impl Input {
    /// Routes a key press. Each stage either uses the key or passes it to the next: Escape for a
    /// pointer drag, access keys, Escape for the topmost popup or modal, the focused field's
    /// editing keys, resizing, key bindings and handlers from focus outward, F10, roving focus,
    /// and finally the built-in keys of the focused element or popup.
    pub(super) fn key_down(
        &mut self,
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        alt: bool,
        root: &Node,
        effects: &mut Effects,
    ) {
        let repeat = self.held.replace(key) == Some(key);
        let stroke = Stroke {
            key,
            shift,
            ctrl,
            repeat,
        };
        self.bound_key = false;
        if alt {
            self.alt_key(stroke, root, effects);
            return;
        }
        let _ = self.cancel_drag_key(stroke, root, effects)
            || self.access_mode_key(stroke, root, effects)
            || self.dismiss(stroke, root, effects)
            || self.field_key(stroke, root, effects)
            || self.resize_key(stroke, root, effects)
            || self.bound(stroke, root, effects)
            || self.access_toggle(stroke)
            || self.defaults(stroke, root, effects)
            || self.builtin_key(stroke, root, effects);
    }

    /// Bindings name no Alt modifier, so a key pressed with Alt can only be an access key. A
    /// held key invokes once: its repeats would reach the popup it opened.
    fn alt_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) {
        if let Some(key) = access_char(stroke.key) {
            self.bound_key = true;
            if !stroke.repeat {
                self.invoke_access(key, root, effects);
            }
        }
    }

    /// While access keys are shown, a letter or digit invokes one, and other keys leave the
    /// mode.
    fn access_mode_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        if !self.access_mode {
            return false;
        }
        let Stroke { key, ctrl, .. } = stroke;
        if !self.has_access_keys() {
            self.access_mode = false;
        } else if let Some(key) = access_char(key).filter(|_| !ctrl) {
            // A key that matches nothing is ignored rather than typed.
            self.bound_key = true;
            if !stroke.repeat {
                self.invoke_access(key, root, effects);
            }
            return true;
        } else if key == VirtualKey::Escape {
            // Escape closes the topmost popup, staying in the mode for the layer beneath,
            // and leaves the mode once none is open.
            if root.top_popup().is_none() {
                self.access_mode = false;
                return true;
            }
        } else if key != VirtualKey::Modifier && key != VirtualKey::Function(10) {
            // Other keys, such as Tab or punctuation, leave the mode and act as usual. A
            // modifier alone does not, so Shift can be held for the next key.
            self.access_mode = false;
        }
        false
    }

    /// Escape cancels a drag, as in Windows drag and drop, and releases the pointer.
    fn cancel_drag_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        if stroke.key == VirtualKey::Escape && self.cancel_drag(root, effects) {
            effects.capture = Some(false);
            return true;
        }
        false
    }

    /// Escape closes the topmost popup, or asks a modal overlay's owner to dismiss it; the view
    /// decides.
    fn dismiss(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let Some((id, _)) = root
            .top_popup()
            .filter(|_| stroke.key == VirtualKey::Escape)
        else {
            return false;
        };
        match root.find(id).map(|node| &node.kind) {
            Some(NodeKind::Popup(state)) if state.modal => {
                if let Some(callback) = state.on_dismiss.clone() {
                    effects.calls.push(Box::new(move || callback.call(())));
                }
            }
            _ => effects.popups.push((id, false)),
        }
        true
    }

    /// The focused field keeps the keys it edits with.
    fn field_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let Stroke {
            key, shift, ctrl, ..
        } = stroke;
        if let Some(Node {
            kind: NodeKind::TextField(field),
            ..
        }) = self.focused().and_then(|id| root.find(id))
            && field.uses(key, ctrl)
        {
            self.edit(root, effects, Edit::Key { key, shift, ctrl });
            return true;
        }
        false
    }

    /// The nodes a key passes from the focused node outward, or without focus from the innermost
    /// modal overlay or the root, ending before the innermost modal overlay, which hides the
    /// nodes outside it.
    fn key_path<'a>(&self, root: &'a Node) -> Vec<&'a Node> {
        let start = self.focused().or_else(|| root.modals().last().copied());
        let mut path = start
            .and_then(|id| root.path(id))
            .unwrap_or_else(|| vec![root]);
        path.reverse();
        if let Some(modal) = path.iter().position(|node| node.is_modal()) {
            path.truncate(modal);
        }
        path
    }

    /// Offers a key to a handler on `node`, applying its requests if it uses the key.
    fn offer(
        &mut self,
        handler: &KeyHandler,
        stroke: Stroke,
        node: &Node,
        root: &Node,
        effects: &mut Effects,
    ) -> bool {
        let mut press = KeyPress::new(
            (stroke.key, stroke.shift, stroke.ctrl),
            node,
            self.focused(),
        );
        if !handler(&mut press) {
            return false;
        }
        self.apply(press.into_requests(), root, effects);
        true
    }

    /// Records that a binding or default used the key, so its text is not typed. The user is
    /// using the keyboard, so focus it moves, as in a calendar's days, shows its ring, as
    /// browsers' `:focus-visible` does.
    fn used(&mut self) -> bool {
        self.bound_key = true;
        self.focus_visible |= self.focus.is_some();
        true
    }

    /// Bindings and handlers on the focused node come first, then on each node containing it.
    /// On one node, the binding declared last is tried first.
    fn bound(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let Stroke {
            key, shift, ctrl, ..
        } = stroke;
        for node in self.key_path(root) {
            if !node.enabled {
                continue;
            }
            for binding in node.bindings.iter().rev() {
                match binding {
                    Binding::Shortcut(shortcut, callback) if shortcut.matches(key, shift, ctrl) => {
                        let callback = callback.clone();
                        effects.calls.push(Box::new(move || callback.call(())));
                    }
                    Binding::Handler(handler)
                        if self.offer(handler, stroke, node, root, effects) => {}
                    _ => continue,
                }
                return self.used();
            }
        }
        false
    }

    /// Defaults come after every binding, from the focused node outward: those declared on a
    /// node, last first, then a stack's roving focus. A group roves the element focused inside
    /// it; popup content is a separate layer, so a group around its anchor does not include it.
    fn defaults(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let focused = self.focused();
        let path = self.key_path(root);
        // Roving moves the focused node, so a stale focus or a key routed without focus does
        // not rove.
        let mut rove = path.first().is_some_and(|node| Some(node.id) == focused);
        let mut inner: Option<NodeId> = None;
        for &node in &path {
            if let NodeKind::Popup(_) = node.kind
                && inner.is_some_and(|inner| node.children.get(1).is_some_and(|c| c.id == inner))
            {
                rove = false;
            }
            inner = Some(node.id);
            if !node.enabled {
                continue;
            }
            for binding in node.bindings.iter().rev() {
                if let Binding::Default(handler) = binding
                    && self.offer(handler, stroke, node, root, effects)
                {
                    return self.used();
                }
            }
            if rove
                && Some(node.id) != focused
                && let NodeKind::Stack(props, _) = &node.kind
                && let Some(roving) = props.roving
                && self.rove(stroke, path[0], node, roving, root, effects)
            {
                return true;
            }
        }
        false
    }

    /// F10, like a released Alt, shows or hides access keys.
    fn access_toggle(&mut self, stroke: Stroke) -> bool {
        if stroke.key != VirtualKey::Function(10) || stroke.shift || stroke.ctrl {
            return false;
        }
        if !stroke.repeat {
            self.toggle_access();
        }
        true
    }

    /// Ctrl+Left and Ctrl+Right resize a focused resizable element, by a quarter step with Shift,
    /// as Fluent's tables do. Like a field's editing keys, they come before bindings and handlers.
    fn resize_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let Stroke {
            key, shift, ctrl, ..
        } = stroke;
        if ctrl
            && matches!(key, VirtualKey::Left | VirtualKey::Right)
            && let Some(node) = self.focused().and_then(|id| root.find(id)).filter(|node| {
                node.access
                    .as_ref()
                    .is_some_and(|access| access.on_set_width.is_some())
            })
        {
            let step = if shift {
                RESIZE_STEP / 4.0
            } else {
                RESIZE_STEP
            };
            let step = if key == VirtualKey::Left { -step } else { step };
            self.focus_visible = true;
            set_width(node, node.bounds.width() + step, effects);
            return true;
        }
        false
    }

    /// The arrow keys, Home, and End move through a group with roving focus. A list in the
    /// group keeps Up, Down, Home, and End.
    fn rove(
        &mut self,
        stroke: Stroke,
        focused: &Node,
        group: &Node,
        roving: Roving,
        root: &Node,
        effects: &mut Effects,
    ) -> bool {
        let key = stroke.key;
        let list = matches!(focused.kind, NodeKind::List(_));
        match key {
            VirtualKey::Left | VirtualKey::Right => {}
            VirtualKey::Up | VirtualKey::Down | VirtualKey::Home | VirtualKey::End if !list => {}
            _ => return false,
        }
        let id = focused.id;
        let items = self.group_stops(group);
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
        true
    }

    /// Tab, Enter, Space, and the navigation keys of the focused element or open popup.
    fn builtin_key(&mut self, stroke: Stroke, root: &Node, effects: &mut Effects) -> bool {
        let Stroke { key, shift, .. } = stroke;
        let focused = self.focused().and_then(|id| root.find(id));
        let popup = root.top_popup();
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
        true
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

    /// Whether the topmost layer of the current layout has elements with access keys.
    fn has_access_keys(&self) -> bool {
        !self.access_keys.is_empty()
    }

    /// Shows access keys, if the topmost layer has any, or hides them.
    pub(super) fn toggle_access(&mut self) {
        self.access_mode = !self.access_mode && self.has_access_keys();
    }

    /// Invokes the first element in the topmost layer of the current layout with access key `key`,
    /// as Tab and Enter would: focus moves to it, or to the first focusable element inside it, and
    /// it is clicked if it is pressable. A popup's key clicks its anchor, so one on a combo box
    /// opens it; a key on another container only moves focus. Access keys stay shown when it opens
    /// a popup, for the popup's content.
    fn invoke_access(&mut self, key: char, root: &Node, effects: &mut Effects) {
        let node = self
            .access_keys
            .iter()
            .find_map(|target| match target.kind {
                TargetKind::AccessKey { key: found, .. } if found == key => root
                    .find(target.id)
                    .filter(|node| node.enabled && node.access_key == Some(key)),
                _ => None,
            });
        let Some(node) = node else {
            return;
        };
        let stop = if node.is_focusable() {
            Some(node.id)
        } else {
            node.focusables().first().copied()
        };
        if let Some(stop) = stop {
            self.focus_stop((stop, 0));
            self.focus_visible = true;
        }
        let pressed = if node.is_pressable() {
            Some(node.id)
        } else {
            stop.filter(|&stop| {
                root.find(stop).is_some_and(Node::is_pressable)
                    && anchoring_popup(root, stop).is_some_and(|popup| popup.id == node.id)
            })
        };
        let opens = pressed.is_some_and(|id| {
            anchoring_popup(root, id)
                .is_some_and(|popup| matches!(&popup.kind, NodeKind::Popup(state) if !state.open))
        });
        if let Some(id) = pressed {
            click(root, id, effects);
        }
        self.access_mode = opens;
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

/// The access key a key types: a letter or a digit on the main keyboard.
fn access_char(key: VirtualKey) -> Option<char> {
    match key {
        VirtualKey::Letter(letter) => Some(letter.to_ascii_uppercase() as char),
        VirtualKey::Digit(digit) => Some(digit as char),
        _ => None,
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
        let selected = node.selected_focusable();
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
    pub(super) fn stops(&self, root: &Node, node: &Node) -> Vec<(NodeId, usize)> {
        let mut ids = Vec::new();
        roving_stops(node, self.focused(), &self.roving, &mut ids);
        stops(root, ids)
    }

    /// The items the arrows move through in `group`: a stack with roving focus inside it is one
    /// item, entered where Tab would enter it.
    fn group_stops(&self, group: &Node) -> Vec<NodeId> {
        let mut ids = Vec::new();
        for child in &group.children {
            roving_stops(child, self.focused(), &self.roving, &mut ids);
        }
        ids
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
