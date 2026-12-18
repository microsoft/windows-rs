use super::*;

/// Handles keys offered to an element with [`Framed::on_key_press`], returning whether it used
/// the key.
pub(crate) type KeyHandler = Rc<dyn Fn(&mut KeyPress) -> bool>;

/// A key offered to an element's [key handler](Framed::on_key_press), with the element's state
/// and the requests the handler makes.
///
/// Children are numbered in declaration order. A popup's children are its anchor, 0, and its
/// content, 1, while it is open. Requests apply in order once the handler returns `true`, and
/// are dropped if it returns `false`.
pub struct KeyPress<'a> {
    key: VirtualKey,
    shift: bool,
    ctrl: bool,
    node: &'a Node,
    focus: Option<NodeId>,
    requests: Vec<Request>,
}

pub(super) enum Request {
    Focus(NodeId),
    Popup(NodeId, bool),
    Select(NodeId, usize),
    Call(Box<dyn FnOnce()>),
}

impl<'a> KeyPress<'a> {
    pub(super) fn new(
        (key, shift, ctrl): (VirtualKey, bool, bool),
        node: &'a Node,
        focus: Option<NodeId>,
    ) -> Self {
        Self {
            key,
            shift,
            ctrl,
            node,
            focus,
            requests: Vec::new(),
        }
    }

    pub(super) fn into_requests(self) -> Vec<Request> {
        self.requests
    }

    /// The key pressed.
    pub fn key(&self) -> VirtualKey {
        self.key
    }

    /// Whether Shift is held.
    pub fn shift(&self) -> bool {
        self.shift
    }

    /// Whether Ctrl is held.
    pub fn ctrl(&self) -> bool {
        self.ctrl
    }

    /// Whether the element itself has focus, rather than something inside it.
    pub fn has_focus(&self) -> bool {
        self.focus == Some(self.node.id)
    }

    /// The number of the child that has focus or holds the focused element.
    pub fn focused_child(&self) -> Option<usize> {
        let focus = self.focus?;
        self.node
            .children
            .iter()
            .position(|child| child.id == focus || child.find(focus).is_some())
    }

    /// How many open popups the focused element is in below the element, not counting popups
    /// placed [`beside`](Popup::beside) their anchor, which continue the popup they open from. A
    /// popup's anchor is outside it. A handler for a menu or popup declines keys from a popup
    /// nested in it, such as a combo box's.
    pub fn nested_popups(&self) -> usize {
        let Some(focus) = self.focus else {
            return 0;
        };
        let mut count = 0;
        let mut node = self.node;
        while node.id != focus
            && let Some((index, child)) = node
                .children
                .iter()
                .enumerate()
                .find(|(_, child)| child.id == focus || child.find(focus).is_some())
        {
            if index == 1
                && node.id != self.node.id
                && matches!(&node.kind, NodeKind::Popup(state) if !state.side)
            {
                count += 1;
            }
            node = child;
        }
        count
    }

    /// The number of children.
    pub fn child_count(&self) -> usize {
        self.node.children.len()
    }

    /// Whether the element's popup is open, or `None` if it is not a [`Popup`].
    pub fn is_open(&self) -> Option<bool> {
        popup_open(self.node)
    }

    /// Whether a child's popup is open, or `None` if the child is not a [`Popup`].
    pub fn is_child_open(&self, child: usize) -> Option<bool> {
        popup_open(self.node.children.get(child)?)
    }

    /// Opens or closes the element's popup, as invoking its anchor or pressing Escape would.
    pub fn set_open(&mut self, open: bool) {
        if popup_open(self.node).is_some() {
            self.requests.push(Request::Popup(self.node.id, open));
        }
    }

    /// Opens or closes a child's popup.
    pub fn set_child_open(&mut self, child: usize, open: bool) {
        if let Some(node) = self.node.children.get(child)
            && popup_open(node).is_some()
        {
            self.requests.push(Request::Popup(node.id, open));
        }
    }

    /// Whether a child is or holds an element that can take focus.
    pub fn child_takes_focus(&self, child: usize) -> bool {
        self.node
            .children
            .get(child)
            .is_some_and(|node| !node.focusables().is_empty())
    }

    /// Moves focus to a child, or to the first focusable element inside it.
    pub fn focus_child(&mut self, child: usize) {
        if let Some(node) = self.node.children.get(child)
            && let Some(&id) = node.focusables().first()
        {
            self.requests.push(Request::Focus(id));
        }
    }

    /// The selected row, if the element is a [`List`] and a row is selected.
    pub fn selected_row(&self) -> Option<usize> {
        match &self.node.kind {
            NodeKind::List(list) => list.selected.filter(|&index| index < list.count),
            _ => None,
        }
    }

    /// The number of rows, if the element is a [`List`].
    pub fn row_count(&self) -> Option<usize> {
        match &self.node.kind {
            NodeKind::List(list) => Some(list.count),
            _ => None,
        }
    }

    /// Where a row sits in the tree, if the element is a [`List`] shown as a
    /// [`tree`](List::tree).
    pub fn tree_item(&self, index: usize) -> Option<TreeItem> {
        match &self.node.kind {
            NodeKind::List(list) => list.tree_item(index),
            _ => None,
        }
    }

    /// Selects a row of the element, if it is a [`List`], as the arrow keys do: the list's
    /// [`on_select`](List::on_select) handler is told, and the row is scrolled into view.
    pub fn select_row(&mut self, index: usize) {
        if matches!(&self.node.kind, NodeKind::List(list) if index < list.count) {
            self.requests.push(Request::Select(self.node.id, index));
        }
    }

    /// Calls `callback` with `value` once input handling is done, as the toolkit calls handlers.
    pub fn call<T: 'static>(&mut self, callback: &Callback<T>, value: T) {
        let callback = callback.clone();
        self.requests
            .push(Request::Call(Box::new(move || callback.call(value))));
    }
}

fn popup_open(node: &Node) -> Option<bool> {
    match &node.kind {
        NodeKind::Popup(state) => Some(state.open),
        _ => None,
    }
}

impl Input {
    /// Applies the requests of a key handler that used its key.
    pub(super) fn apply(&mut self, requests: Vec<Request>, root: &Node, effects: &mut Effects) {
        for request in requests {
            match request {
                Request::Focus(id) => self.focus_stop((id, 0)),
                Request::Popup(id, open) => effects.popups.push((id, open)),
                Request::Select(list, index) => {
                    select(root, list, index, effects);
                    effects
                        .scroll
                        .push((list, Axis::Vertical, Scroll::Reveal(index)));
                }
                Request::Call(call) => effects.calls.push(call),
            }
        }
    }
}

/// The keys of a [`List::tree`] with focus. Right expands the selected row, or selects its first
/// child if it is expanded. Left collapses it, or selects its parent: the nearest row before it
/// with a smaller depth. Both are used even when they change nothing, so they never scroll the
/// list horizontally. Ctrl+Left and Ctrl+Right are left to scroll it, as in a Win32 tree view.
pub(crate) fn tree_keys(press: &mut KeyPress, on_expand: Option<&Callback<(usize, bool)>>) -> bool {
    if press.ctrl() {
        return false;
    }
    let right = match press.key() {
        VirtualKey::Right => true,
        VirtualKey::Left => false,
        _ => return false,
    };
    if !press.has_focus() {
        return false;
    }
    let Some(index) = press.selected_row() else {
        return true;
    };
    let Some(item) = press.tree_item(index) else {
        return true;
    };
    match (right, item.expanded) {
        (true, Some(false)) | (false, Some(true)) => {
            if let Some(on_expand) = on_expand {
                press.call(on_expand, (index, right));
            }
        }
        (true, Some(true)) => {
            if press
                .tree_item(index + 1)
                .is_some_and(|child| child.depth > item.depth)
            {
                press.select_row(index + 1);
            }
        }
        (false, _) if item.depth > 0 => {
            if let Some(parent) = (0..index).rev().find(|&row| {
                press
                    .tree_item(row)
                    .is_some_and(|row| row.depth < item.depth)
            }) {
                press.select_row(parent);
            }
        }
        _ => {}
    }
    true
}
