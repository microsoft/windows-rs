use super::*;

/// The pointer's shape, which a stack can set with [`Stack::cursor`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    IBeam,
    Hand,
    /// A double arrow pointing left and right, over an edge that resizes horizontally.
    ResizeHorizontal,
}

/// The stage of a drag reported to [`Stack::on_drag`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// The primary button was pressed on the stack.
    Start,
    /// The pointer moved while the button is held.
    Move,
    /// The button was released.
    End,
    /// The system ended the drag, for example when another window took the pointer. The
    /// position is the last one reported.
    Cancel,
}

/// A pointer position during a drag, relative to the stack as last presented: `x` and `y` are
/// from its top-left corner and are not limited to its bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub phase: DragPhase,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// How far the pointer has moved since the press, whether or not the stack has moved.
    pub dx: f32,
    pub dy: f32,
    /// The stack's size when it was pressed. Adding `dx` or `dy` resizes something by dragging
    /// its edge.
    pub start_width: f32,
    pub start_height: f32,
    /// The number of presses in quick succession that started the drag: 2 for a double press.
    /// It is the same in every phase of the drag.
    pub clicks: u32,
    /// In the `Start` phase of a drag on a stack in a [fit group](Stack::fit_group), the widest
    /// natural width among the stacks in its group: the width each would take with nothing
    /// constraining it or its own width. The group is searched within the nearest enclosing
    /// list, including its header and the rows it has built, or the window if there is none.
    /// `None` in other phases and for other stacks.
    pub fit: Option<f32>,
}

/// The stage of hovering reported to [`Stack::on_hover`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverPhase {
    /// The pointer is over the stack, or the stack moved under it.
    Move,
    /// The pointer left the stack, the window, or the window or popup the stack is in, or the
    /// stack was disabled. The position is the last one reported.
    Leave,
}

/// The pointer's position over a stack, relative to the stack as last presented: `x` and `y`
/// are from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hover {
    pub phase: HoverPhase,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Hover {
    /// The horizontal position as a fraction of the width, from 0.0 to 1.0.
    pub fn fraction_x(&self) -> f32 {
        fraction(self.x, self.width)
    }

    /// The vertical position as a fraction of the height, from 0.0 to 1.0.
    pub fn fraction_y(&self) -> f32 {
        fraction(self.y, self.height)
    }
}

/// Wheel rotation converted with the system scroll setting, which chooses lines or pages per
/// notch. Positive values scroll toward the start of the content, as `Wheel::notches` does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelAmount {
    Lines(f32),
    Pages(f32),
}

/// Wheel input over a stack, reported to [`Stack::on_wheel`] and [`Stack::on_ctrl_wheel`], with
/// the pointer's position relative to the stack as last presented.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Notches of rotation, positive away from the user, or of tilt, positive to the left. A
    /// precise wheel or touchpad reports fractions of a notch.
    pub notches: f32,
    /// How far the notches scroll by the user's setting, so a scroller built on the wheel
    /// handlers moves as the system's do.
    pub amount: WheelAmount,
    /// Whether the wheel was tilted or rotated with Shift held, which scrolls horizontally.
    pub horizontal: bool,
}

/// Where a drag started: the press position, the stack's bounds then, and the press count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DragStart {
    pub point: Vector2,
    pub frame: Rect,
    pub clicks: u32,
}

impl Drag {
    /// The horizontal position as a fraction of the width, from 0.0 to 1.0.
    pub fn fraction_x(&self) -> f32 {
        fraction(self.x, self.width)
    }

    /// The vertical position as a fraction of the height, from 0.0 to 1.0.
    pub fn fraction_y(&self) -> f32 {
        fraction(self.y, self.height)
    }
}

fn fraction(position: f32, length: f32) -> f32 {
    if length > 0.0 {
        (position / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn invoke_link(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
    if let Some(Node {
        kind: NodeKind::Label { links, .. },
        ..
    }) = root.find(id)
        && let Some(link) = links.get(index)
    {
        let callback = link.on_click.clone();
        effects.calls.push(Box::new(move || callback.call(())));
        invoke_popups(root, id, effects);
    }
}

pub(super) fn has_drag(root: &Node, id: NodeId) -> bool {
    matches!(
        root.find(id),
        Some(Node {
            kind: NodeKind::Stack(
                StackProps {
                    on_drag: Some(_),
                    ..
                },
                _
            ),
            ..
        })
    )
}

/// Reports a drag position relative to the stack's frame, and the movement since the press
/// relative to the press position and frame.
pub(super) fn drag(
    root: &Node,
    id: NodeId,
    phase: DragPhase,
    frame: Rect,
    point: Vector2,
    start: DragStart,
    effects: &mut Effects,
) {
    if let Some(Node {
        kind:
            NodeKind::Stack(
                props @ StackProps {
                    on_drag: Some(callback),
                    ..
                },
                _,
            ),
        ..
    }) = root.find(id)
    {
        let drag = Drag {
            phase,
            x: point.x - frame.left,
            y: point.y - frame.top,
            width: frame.width(),
            height: frame.height(),
            dx: point.x - start.point.x,
            dy: point.y - start.point.y,
            start_width: start.frame.width(),
            start_height: start.frame.height(),
            clicks: start.clicks,
            fit: None,
        };
        if phase == DragPhase::Start && props.fit_group.is_some() {
            effects.fits.push((id, drag));
        } else {
            let callback = callback.clone();
            effects.calls.push(Box::new(move || callback.call(drag)));
        }
    }
}

/// Asks the application to resize an element, if it is resizable.
pub(super) fn set_width(node: &Node, width: f32, effects: &mut Effects) {
    if let Some(callback) = node.access.as_ref().and_then(|a| a.on_set_width.clone()) {
        effects.calls.push(Box::new(move || callback.call(width)));
    }
}

/// Reports wheel input to a stack's handler for it, without or with Ctrl held.
pub(super) fn wheel_stack(
    root: &Node,
    id: NodeId,
    ctrl: bool,
    wheel: Wheel,
    effects: &mut Effects,
) {
    if let Some(NodeKind::Stack(props, _)) = root.find(id).map(|node| &node.kind)
        && let Some(callback) = if ctrl {
            &props.on_ctrl_wheel
        } else {
            &props.on_wheel
        }
    {
        let callback = callback.clone();
        effects.calls.push(Box::new(move || callback.call(wheel)));
    }
}

pub(super) fn click(root: &Node, id: NodeId, effects: &mut Effects) {
    if let Some(Node {
        kind: NodeKind::Stack(props, _),
        ..
    }) = root.find(id)
    {
        if let Some(callback) = props.on_click.clone() {
            effects.calls.push(Box::new(move || callback.call(())));
        }
        if props.expands_row
            && let Some((list, index)) = enclosing_row(root, id)
        {
            toggle_row(root, list, index, effects);
        }
    }
    invoke_popups(root, id, effects);
}

/// The list and row index of the row holding an element.
fn enclosing_row(root: &Node, id: NodeId) -> Option<(NodeId, usize)> {
    let mut path = root.ancestors(id)?;
    path.push(id);
    path.into_iter().rev().find_map(|id| list_row(root, id))
}

/// Expands a collapsed row of a tree, or collapses an expanded one.
fn toggle_row(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
    if let Some(NodeKind::List(list)) = root.find(id).map(|node| &node.kind)
        && let Some(expanded) = list.tree_item(index).and_then(|item| item.expanded)
    {
        expand_row(list, index, !expanded, effects);
    }
}

/// Asks the application to expand or collapse a row of a tree.
pub(crate) fn expand_row(list: &ListState, index: usize, open: bool, effects: &mut Effects) {
    if let Some(callback) = list.on_expand.clone() {
        effects
            .calls
            .push(Box::new(move || callback.call((index, open))));
    }
}

/// Invoking an element in a popup's anchor opens or closes the popup, unless a context request
/// opens it. Invoking one in its content closes it and every popup containing it, up to one the
/// application opens and closes.
fn invoke_popups(root: &Node, id: NodeId, effects: &mut Effects) {
    let Some(path) = root.ancestors(id) else {
        return;
    };
    let mut closing = false;
    for (depth, ancestor) in path.iter().enumerate().rev() {
        let node = root.find(*ancestor).unwrap();
        let NodeKind::Popup(state) = &node.kind else {
            continue;
        };
        // A modal overlay stays while it is declared, and so do the popups containing it.
        if state.modal {
            return;
        }
        let child = path.get(depth + 1).copied().unwrap_or(id);
        if state.context && node.children[0].id == child {
            continue;
        }
        if node.children[0].id == child {
            // Within an anchor, only the innermost popup responds.
            if !closing {
                effects.popups.push((node.id, !state.open));
            }
            return;
        }
        if state.declared.is_some() {
            return;
        }
        effects.popups.push((node.id, false));
        closing = true;
    }
}

pub(crate) fn select(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
    if let Some(Node {
        kind:
            NodeKind::List(ListState {
                on_select: Some(callback),
                ..
            }),
        ..
    }) = root.find(id)
    {
        let callback = callback.clone();
        effects.calls.push(Box::new(move || callback.call(index)));
    }
}

/// The handler that opens the rows of a list, if it has one.
pub(crate) fn row_invoker(root: &Node, id: NodeId) -> Option<&Callback<usize>> {
    match root.find(id) {
        Some(Node {
            kind:
                NodeKind::List(ListState {
                    on_invoke: Some(callback),
                    ..
                }),
            ..
        }) => Some(callback),
        _ => None,
    }
}

pub(crate) fn invoke_row(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
    if let Some(callback) = row_invoker(root, id) {
        let callback = callback.clone();
        effects.calls.push(Box::new(move || callback.call(index)));
    }
}
