use super::*;

/// Handles an event routed to an element, returning whether it used the event.
pub(crate) type Listener<E> = Rc<dyn Fn(&mut Routed<E>) -> bool>;

/// A key offered to an element's [key handler](Framed::on_key_press). Alt with a letter or digit
/// is an [access key](Framed::access_key) and is not offered; other keys can come with Alt, such
/// as Alt+Down, which opens a combo box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub key: VirtualKey,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A pointer move offered to an element's [move handler](Framed::on_pointer_move), with the
/// pointer's position relative to the element as last presented.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerMove {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// An event routed through an element, offered to its [key](Framed::on_key_press),
/// [wheel](Framed::on_wheel), or [pointer move](Framed::on_pointer_move) handler, with the
/// element's state and the requests the handler makes.
///
/// The event's target is the focused element for keys and the element under the pointer, or
/// pressed, for the pointer. Children are numbered in declaration order. A popup's children are
/// its anchor, 0, and its content, 1, while it is open. Requests apply in order once the handler
/// returns `true`, and are dropped if it returns `false`.
pub struct Routed<'a, E> {
    event: E,
    node: &'a Node,
    target: NodeId,
    child: Option<usize>,
    focus: Option<NodeId>,
    requests: Vec<Request>,
}

pub(super) enum Request {
    Focus(NodeId),
    Popup(NodeId, bool),
    Select(NodeId, usize),
    Call(Box<dyn FnOnce()>),
}

impl<E> Routed<'_, E> {
    /// The event.
    pub fn event(&self) -> &E {
        &self.event
    }

    /// Whether the element itself has focus, rather than something inside it.
    pub fn has_focus(&self) -> bool {
        self.focus == Some(self.node.id)
    }

    /// The number of the child that is or holds the event's target.
    pub fn target_child(&self) -> Option<usize> {
        self.child
    }

    /// How many open popups the event's target is in below the element, not counting popups
    /// placed [`beside`](Popup::beside) their anchor, which continue the popup they open from. A
    /// popup's anchor is outside it. A handler for a menu or popup declines keys from a popup
    /// nested in it, such as a combo box's.
    pub fn nested_popups(&self) -> usize {
        let target = self.target;
        let mut count = 0;
        let mut node = self.node;
        while node.id != target
            && let Some((index, child)) = node
                .children
                .iter()
                .enumerate()
                .find(|(_, child)| child.id == target || child.find(target).is_some())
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
        self.node.current_children().len()
    }

    /// Whether the element's popup is open, or `None` if it is not a [`Popup`].
    pub fn is_open(&self) -> Option<bool> {
        popup_open(self.node)
    }

    /// Whether a child's popup is open, or `None` if the child is not a [`Popup`].
    pub fn is_child_open(&self, child: usize) -> Option<bool> {
        popup_open(self.node.current_children().get(child)?)
    }

    /// Opens or closes the element's popup, as invoking its anchor or pressing Escape would.
    pub fn set_open(&mut self, open: bool) {
        if popup_open(self.node).is_some() {
            self.requests.push(Request::Popup(self.node.id, open));
        }
    }

    /// Opens or closes a child's popup.
    pub fn set_child_open(&mut self, child: usize, open: bool) {
        if let Some(node) = self.node.current_children().get(child)
            && popup_open(node).is_some()
        {
            self.requests.push(Request::Popup(node.id, open));
        }
    }

    /// Whether a child is or holds an element that can take focus.
    pub fn child_takes_focus(&self, child: usize) -> bool {
        self.node
            .current_children()
            .get(child)
            .and_then(|node| node.find_focusable(|_| true))
            .is_some()
    }

    /// Moves focus to a child, or to the first focusable element inside it.
    pub fn focus_child(&mut self, child: usize) {
        if let Some(node) = self.node.current_children().get(child)
            && let Some(id) = node.find_focusable(|_| true)
        {
            self.requests.push(Request::Focus(id));
        }
    }

    /// The selected row, if the element is a [`List`] and a row is selected.
    pub fn selected_row(&self) -> Option<usize> {
        match &self.node.kind {
            NodeKind::List(list) => list.selected,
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

    /// Calls `callback` with `value` once input handling is done, as the library calls handlers.
    pub fn call<T: 'static>(&mut self, callback: &Callback<T>, value: T) {
        let callback = callback.clone();
        self.requests
            .push(Request::Call(Box::new(move || callback.call(value))));
    }
}

/// Reverses a path from the root to run from its target outward, ending at the innermost modal
/// overlay, which hides the nodes outside it.
pub(super) fn outward(mut path: Vec<&Node>) -> Vec<&Node> {
    path.reverse();
    if let Some(modal) = path.iter().position(|node| node.is_modal()) {
        path.truncate(modal + 1);
    }
    path
}

fn popup_open(node: &Node) -> Option<bool> {
    match &node.kind {
        NodeKind::Popup(state) => Some(state.open),
        _ => None,
    }
}

impl Input {
    /// Offers an event to the listeners `select` picks on each enabled node of `path`, from the
    /// target, `path[0]`, outward and last declared first on a node, then to the node's own
    /// behavior, `own`. The first to use the event stops it, and a listener's requests apply
    /// then. `event` gives the event as each node sees it, or `None` if the node does not see it
    /// and its listeners are skipped.
    pub(super) fn route<E: Clone>(
        &mut self,
        path: &[&Node],
        select: fn(&Behavior) -> Option<&Listener<E>>,
        event: impl Fn(&Self, &Node) -> Option<E>,
        root: &Tree,
        effects: &mut Effects,
        mut own: impl FnMut(&mut Self, &Node, &mut Effects) -> bool,
    ) -> bool {
        let Some(target) = path.first().map(|node| node.id) else {
            return false;
        };
        for (index, &node) in path.iter().enumerate() {
            if node.enabled
                && let Some(seen) = event(self, node)
            {
                let child = index.checked_sub(1).and_then(|inner| {
                    let inner = path[inner].id;
                    node.children.iter().position(|child| child.id == inner)
                });
                for listener in node.behaviors.iter().rev().filter_map(select) {
                    let mut routed = Routed {
                        event: seen.clone(),
                        node,
                        target,
                        child,
                        focus: self.focused(),
                        requests: Vec::new(),
                    };
                    if listener(&mut routed) {
                        self.apply(routed.requests, root, effects);
                        return true;
                    }
                }
            }
            if own(self, node, effects) {
                return true;
            }
        }
        false
    }

    /// The element's frame as its listeners were last presented, for pointer positions.
    pub(super) fn listener_frame(&self, node: &Node) -> Rect {
        self.submitted
            .iter()
            .find_map(|target| match target.kind {
                TargetKind::Listener(frame) if target.id == node.id => Some(frame),
                _ => None,
            })
            .unwrap_or(node.bounds)
    }

    /// Applies the requests of a handler that used its event.
    pub(super) fn apply(&mut self, requests: Vec<Request>, root: &Tree, effects: &mut Effects) {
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
