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

    pub(crate) fn matches(&self, key: VirtualKey, shift: bool, ctrl: bool) -> bool {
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

/// Whether the active layer has any access keys and the first match, if any.
fn access_key(root: &Tree, size: Vector2, key: Option<char>) -> (bool, Option<&Node>) {
    let mut any = false;
    let mut target = None;
    let window = Rect::from_xywh(0.0, 0.0, size.x, size.y);
    visit_access_keys(root, window, |node, found, _| {
        any = true;
        if Some(found) == key && target.is_none() {
            target = Some(node);
        }
    });
    (any, target)
}

impl Input {
    /// Routes a key press. Each stage either uses the key or passes it to the next: Escape for a
    /// pointer drag, access keys, Escape for the topmost popup or modal, the focused field's
    /// editing keys, key bindings and handlers from focus outward, F10, defaults from
    /// focus outward (declared, then each element's own keys), and finally Tab.
    ///
    /// Bindings and defaults walk one path (`Node::path`) from the focused node, or without focus
    /// from the topmost popup or modal, to the innermost modal. As in the DOM, every listener
    /// precedes every default action, so an application takes a control's key by binding it
    /// anywhere around the control, and an inner default comes before an outer one, so a default
    /// around a list does not take its arrows.
    pub(super) fn key_down(
        &mut self,
        stroke: KeyPress,
        root: &Tree,
        size: Vector2,
        effects: &mut Effects,
    ) {
        let held = self.held.iter().find(|(key, _)| *key == stroke.key);
        let repeat = held.is_some();
        if let Some((_, owner)) = held {
            // Removing a button must not turn its Enter repeats into another action.
            if stroke.key == VirtualKey::Enter && *owner != self.focused() {
                self.bound_key = true;
                return;
            }
        } else {
            self.held.push((stroke.key, self.focused()));
        }
        self.bound_key = false;
        // As in WinUI, Ctrl+Alt presses do nothing. AltGr reports Ctrl+Alt, and its character
        // arrives on its own.
        if stroke.ctrl && stroke.alt {
            return;
        }
        if !stroke.alt && self.cancel_drag_key(stroke, root, effects) {
            return;
        }
        if (stroke.alt || self.access_mode)
            && self.access_mode_key(stroke, repeat, root, size, effects)
        {
            return;
        }
        if stroke.alt {
            // Alt+Down can open a combo box, but Alt+Enter must not press a button.
            let _ = self.bound(stroke, root, effects) || self.defaults(stroke, root, effects);
            return;
        }
        let _ = self.dismiss(stroke, root, effects)
            || self.field_key(stroke, root, effects)
            || self.bound(stroke, root, effects)
            || self.access_toggle(stroke, repeat, root, size)
            || self.defaults(stroke, root, effects)
            || self.tab_key(stroke, root, effects);
    }

    /// Alt or visible key tips make a letter or digit an access key. A held key invokes once:
    /// its repeats would reach the popup it opened.
    fn access_mode_key(
        &mut self,
        stroke: KeyPress,
        repeat: bool,
        root: &Tree,
        size: Vector2,
        effects: &mut Effects,
    ) -> bool {
        let KeyPress { key, ctrl, alt, .. } = stroke;
        let letter = access_char(key).filter(|_| !ctrl);
        if alt && letter.is_none() {
            return false;
        }
        let (any, target) = access_key(root, size, letter);
        if !alt && !any {
            self.access_mode = false;
        } else if letter.is_some() {
            // A key that matches nothing is ignored rather than typed.
            self.bound_key = true;
            if !repeat && let Some(node) = target {
                self.invoke_access(node, root, effects);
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
    fn cancel_drag_key(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
        if stroke.key == VirtualKey::Escape && self.cancel_drag(root, effects) {
            effects.capture = Some(false);
            return true;
        }
        false
    }

    /// Escape closes the topmost popup, or asks a modal overlay's owner to dismiss it; the view
    /// decides.
    fn dismiss(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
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
    fn field_key(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
        let KeyPress {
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

    /// The nodes a key passes from the focused node outward, or without focus from the topmost
    /// popup or modal overlay or the root, ending at the innermost modal overlay.
    fn key_path<'a>(&self, root: &'a Tree) -> Vec<&'a Node> {
        outward(
            self.focused()
                .or_else(|| root.top_popup().map(|(id, _)| id))
                .and_then(|id| root.path(id))
                .unwrap_or_else(|| vec![root.content()]),
        )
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
    fn bound(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
        let path = self.key_path(root);
        let select: fn(&Behavior) -> Option<&Listener<_>> = |behavior| match behavior {
            Behavior::Key(listener) => Some(listener),
            _ => None,
        };
        self.route(
            &path,
            select,
            |_, _| Some(stroke),
            root,
            effects,
            |_, _, _| false,
        ) && self.used()
    }

    /// Defaults come after every binding, from the focused node outward: those declared on a
    /// node, last first, then the node's own: the focused element's keys, a stack's roving
    /// focus, or an open popup's arrow keys. A group roves the element focused inside it; popup
    /// content is a separate layer, so a group around its anchor does not include it.
    fn defaults(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
        let focused = self.focused();
        let path = self.key_path(root);
        // Roving moves the focused node, so a stale focus or a key routed without focus does
        // not rove.
        let group = path
            .first()
            .filter(|node| Some(node.id) == focused)
            .and_then(|_| roving_group(path.iter().copied()));
        let select: fn(&Behavior) -> Option<&Listener<_>> = |behavior| match behavior {
            Behavior::KeyDefault(listener) => Some(listener),
            _ => None,
        };
        let mut own = false;
        let used = self.route(
            &path,
            select,
            |_, _| Some(stroke),
            root,
            effects,
            |input, node, effects| {
                own = node.enabled
                    && !stroke.alt
                    && (Some(node.id) == focused && input.own_key(stroke, node, root, effects)
                        || group.is_some_and(|(group, roving)| {
                            group.id == node.id
                                && input.rove(stroke, &path, node, roving, root, effects)
                        })
                        || input.popup_key(stroke, node, root));
                own
            },
        );
        used && (own || self.used())
    }

    /// The keys of the focused element: Ctrl+Left and Ctrl+Right resize a resizable element, by a
    /// quarter step with Shift, as Fluent's tables do; Enter and Space press a pressable element,
    /// Enter invokes a link or a list's selected row, and a list's navigation keys move its
    /// selection. Left and Right scroll a list only while it can scroll that way, then pass
    /// outward.
    fn own_key(
        &mut self,
        stroke: KeyPress,
        node: &Node,
        root: &Tree,
        effects: &mut Effects,
    ) -> bool {
        let key = stroke.key;
        match (key, &node.kind) {
            (VirtualKey::Left | VirtualKey::Right, _) if stroke.ctrl && resizable(node) => {
                let step = if stroke.shift {
                    RESIZE_STEP / 4.0
                } else {
                    RESIZE_STEP
                };
                let step = if key == VirtualKey::Left { -step } else { step };
                set_width(node, node.bounds.width() + step, effects);
            }
            (VirtualKey::Enter, _) if node.is_pressable() => click(root, node.id, effects),
            (VirtualKey::Enter, NodeKind::Label { .. }) => {
                invoke_link(root, node.id, self.focused_link(), effects);
            }
            (VirtualKey::Enter, NodeKind::List(list)) => {
                let Some(index) = list.selected else {
                    return false;
                };
                invoke_row(root, node.id, index, effects);
            }
            (VirtualKey::Space, _) if node.is_pressable() => {
                if self.pressed.is_none() {
                    self.pressed = Some(Press::Keyboard(node.id));
                }
            }
            (VirtualKey::Left | VirtualKey::Right, NodeKind::List(list)) => {
                let left = key == VirtualKey::Left;
                let scroll = &list.scroll;
                if left && scroll.offset_x <= 0.0
                    || !left && scroll.offset_x >= scroll.max_offset_x()
                {
                    return false;
                }
                let lines = if left { -1.0 } else { 1.0 };
                effects
                    .scroll
                    .push((node.id, Axis::Horizontal, Scroll::Lines(lines)));
            }
            (
                VirtualKey::Up
                | VirtualKey::Down
                | VirtualKey::PageUp
                | VirtualKey::PageDown
                | VirtualKey::Home
                | VirtualKey::End,
                NodeKind::List(list),
            ) => {
                if let Some(index) = navigate(list, key) {
                    select(root, node.id, index, effects);
                    effects
                        .scroll
                        .push((node.id, Axis::Vertical, Scroll::Reveal(index)));
                }
            }
            _ => return false,
        }
        self.focus_visible = true;
        true
    }

    /// Like a menu, Up and Down move focus through an open popup's content and wrap. In a modal
    /// overlay they do not, as in WinUI's `ContentDialog`.
    fn popup_key(&mut self, stroke: KeyPress, popup: &Node, root: &Tree) -> bool {
        if !matches!(stroke.key, VirtualKey::Up | VirtualKey::Down) || popup.is_modal() {
            return false;
        }
        let Some(content) = popup.popup_content() else {
            return false;
        };
        let order = self.stops(root, content);
        if !order.is_empty() {
            let next = match (self.stop_index(&order), stroke.key) {
                (None, _) => 0,
                (Some(index), VirtualKey::Up) => (index + order.len() - 1) % order.len(),
                (Some(index), _) => (index + 1) % order.len(),
            };
            if let Some(Press::Keyboard(_)) = self.pressed {
                self.pressed = None;
            }
            self.set_focus(Some(order[next]));
            self.focus_visible = true;
        }
        true
    }

    /// F10, like a released Alt, shows or hides access keys.
    fn access_toggle(
        &mut self,
        stroke: KeyPress,
        repeat: bool,
        root: &Tree,
        size: Vector2,
    ) -> bool {
        if stroke.key != VirtualKey::Function(10) || stroke.shift || stroke.ctrl {
            return false;
        }
        if !repeat {
            self.toggle_access(root, size);
        }
        true
    }

    /// The arrow keys, Home, and End move through a group with roving focus.
    fn rove(
        &mut self,
        stroke: KeyPress,
        path: &[&Node],
        group: &Node,
        roving: Roving,
        root: &Tree,
        effects: &mut Effects,
    ) -> bool {
        let key = stroke.key;
        if !matches!(
            key,
            VirtualKey::Left
                | VirtualKey::Right
                | VirtualKey::Up
                | VirtualKey::Down
                | VirtualKey::Home
                | VirtualKey::End
        ) {
            return false;
        }
        let id = path[0].id;
        let items = self.group_stops(path, group);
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

    /// As in WinUI's AutoSuggestBox, Tab can leave a popup that kept focus in the field.
    /// Only the top layer gets a close request. A modal always bounds traversal.
    fn tab_order(&self, root: &Tree, effects: &mut Effects) -> Vec<(NodeId, usize)> {
        for (depth, id) in root.open_popups().into_iter().rev().enumerate() {
            let popup = root.find(id).unwrap();
            let order = self.stops(root, popup.popup_content().unwrap());
            if popup.is_modal() || !order.is_empty() {
                return order;
            }
            if depth == 0 {
                effects.popups.push((id, false));
            }
        }
        self.stops(root, root.root())
    }

    fn tab_key(&mut self, stroke: KeyPress, root: &Tree, effects: &mut Effects) -> bool {
        if stroke.key != VirtualKey::Tab {
            return false;
        }
        let order = self.tab_order(root, effects);
        if !order.is_empty() {
            let next = match (self.stop_index(&order), stroke.shift) {
                (None, false) => 0,
                (None, true) => order.len() - 1,
                (Some(index), false) => (index + 1) % order.len(),
                (Some(index), true) => (index + order.len() - 1) % order.len(),
            };
            self.focus_stop(order[next]);
        }
        self.focus_visible = true;
        true
    }

    /// The position of the focused node, or link, in a focus order.
    fn stop_index(&self, order: &[(NodeId, usize)]) -> Option<usize> {
        order.iter().position(|stop| Some(*stop) == self.focus)
    }

    /// Records the focused element as the one to return to in its layer and in its stack with
    /// roving focus. Called wherever focus may have moved, with the tree it moved in.
    pub fn remember(&mut self, root: &Tree) {
        let Some(stop) = self.focus else {
            return;
        };
        let Some(path) = root.path(stop.0) else {
            return;
        };
        // The innermost popup with the stop in its content, not its anchor.
        let layer = path
            .windows(2)
            .rfind(|pair| {
                let content = pair[0].popup_content();
                content.is_some_and(|content| content.id == pair[1].id)
            })
            .map(|pair| pair[0].id);
        if let Some((_, saved)) = self.layers.iter_mut().find(|(id, _)| *id == layer) {
            *saved = Some(stop);
        }
        if let Some((group, _)) = roving_group(path.into_iter().rev()) {
            self.roving.retain(|(other, _)| *other != group.id);
            self.roving.push((group.id, stop.0));
        }
    }

    /// Shows access keys, if the topmost layer has any, or hides them.
    pub(super) fn toggle_access(&mut self, root: &Tree, size: Vector2) {
        self.access_mode = !self.access_mode && access_key(root, size, None).0;
    }

    /// Invokes the first element in the topmost layer of the current layout with access key `key`,
    /// as Tab and Enter would: focus moves to it, or to the first focusable element inside it, and
    /// it is clicked if it is pressable. A popup's key clicks its anchor, so one on a combo box
    /// opens it; a key on another container only moves focus. Access keys stay shown when it opens
    /// a popup, for the popup's content.
    fn invoke_access(&mut self, node: &Node, root: &Tree, effects: &mut Effects) {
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
        ((list.scroll.viewport.height() / list.row_height).floor() as usize).max(1)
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

/// The same step down the tree for Tab and for the path to a roving group.
fn child_clip(node: &Node, child: &Node, clip: Option<Rect>) -> Option<Rect> {
    let Some(mut area) = clip else {
        return child.clip;
    };
    if node
        .popup_content()
        .is_some_and(|content| content.id == child.id)
    {
        return child.clip;
    }
    if let Some((scroll, extent)) = node.scroll() {
        area = if let NodeKind::List(list) = &node.kind
            && list.header
            && node.children[0].id == child.id
        {
            scroll.reachable(area, list.header_band(node.bounds), None)
        } else {
            scroll.reachable(area, scroll.viewport, Some(extent))
        };
    }
    Some(child.clip.map_or(area, |slot| intersect(area, slot)))
}

/// The focusable nodes within `node` in tree order, with one from each stack with roving focus:
/// the focused one, else the selected one, else the one focused last, else the first.
fn roving_stops(
    node: &Node,
    clip: Option<Rect>,
    focused: Option<NodeId>,
    roving: &[(NodeId, NodeId)],
    stops: &mut Vec<NodeId>,
) {
    if clip.is_some_and(layout::is_empty) {
        return;
    }
    let start = stops.len();
    // A list's header comes before the rows, which the list's own stop stands for.
    let mut children = node.layer_children();
    if let NodeKind::List(list) = &node.kind {
        let (header, rows) = list.split(children);
        if let Some(header) = header {
            roving_stops(
                header,
                child_clip(node, header, clip),
                focused,
                roving,
                stops,
            );
        }
        children = rows;
    }
    if node.is_focusable()
        && clip.is_none_or(|area| !layout::is_empty(intersect(area, node.bounds)))
    {
        stops.push(node.id);
    }
    for child in children {
        roving_stops(child, child_clip(node, child, clip), focused, roving, stops);
    }
    if node.roving().is_some() && node.enabled && stops.len() > start {
        let items = &stops[start..];
        let last = roving
            .iter()
            .find(|(group, _)| *group == node.id)
            .map(|(_, id)| *id);
        let selected = node.selected_focusable();
        let entry = [focused, selected, last]
            .into_iter()
            .flatten()
            .find(|id| items.contains(id))
            .unwrap_or(items[0]);
        stops.truncate(start);
        stops.push(entry);
    }
}

impl Input {
    /// The focus order within `node`: each focusable node, except within stacks with roving
    /// focus, with each link of a label a stop of its own.
    pub(super) fn stops(&self, root: &Tree, node: &Node) -> Vec<(NodeId, usize)> {
        let mut ids = Vec::new();
        roving_stops(node, node.clip, self.focused(), &self.roving, &mut ids);
        stops(root, ids)
    }

    /// The items the arrows move through in `group`: a stack with roving focus inside it is one
    /// item, entered where Tab would enter it.
    fn group_stops(&self, path: &[&Node], group: &Node) -> Vec<NodeId> {
        let mut clip = path.last().unwrap().clip;
        for pair in path.windows(2).rev() {
            if pair[1].id == group.id {
                break;
            }
            clip = child_clip(pair[1], pair[0], clip);
        }
        let mut ids = Vec::new();
        for child in &group.children {
            roving_stops(
                child,
                child_clip(group, child, clip),
                self.focused(),
                &self.roving,
                &mut ids,
            );
        }
        ids
    }
}

fn stops(root: &Tree, ids: Vec<NodeId>) -> Vec<(NodeId, usize)> {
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

/// Whether an element asks to be resized, as a column header does.
fn resizable(node: &Node) -> bool {
    (node.access.as_ref()).is_some_and(|access| access.on_set_width.is_some())
}
