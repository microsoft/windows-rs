use super::*;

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

/// Reports a drag position relative to the stack's frame.
pub(super) fn drag(
    root: &Node,
    id: NodeId,
    phase: DragPhase,
    frame: Rect,
    point: Vector2,
    effects: &mut Effects,
) {
    if let Some(Node {
        kind:
            NodeKind::Stack(
                StackProps {
                    on_drag: Some(callback),
                    ..
                },
                _,
            ),
        ..
    }) = root.find(id)
    {
        let callback = callback.clone();
        let drag = Drag {
            phase,
            x: point.x - frame.left,
            y: point.y - frame.top,
            width: frame.width(),
            height: frame.height(),
        };
        effects.calls.push(Box::new(move || callback.call(drag)));
    }
}

pub(super) fn click(root: &Node, id: NodeId, effects: &mut Effects) {
    if let Some(Node {
        kind:
            NodeKind::Stack(
                StackProps {
                    on_click: Some(callback),
                    ..
                },
                _,
            ),
        ..
    }) = root.find(id)
    {
        let callback = callback.clone();
        effects.calls.push(Box::new(move || callback.call(())));
    }
    invoke_popups(root, id, effects);
}

/// Invoking an element in a popup's anchor opens or closes the popup, unless a context request
/// opens it. Invoking one in its content closes it and every popup containing it.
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
