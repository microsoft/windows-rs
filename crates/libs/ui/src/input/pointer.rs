use super::*;

/// The pointer's shape, which a stack can set with [`Stack::cursor`]. Elsewhere the pointer is an
/// I-beam over text fields, a hand over links, and an arrow over everything else.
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
    /// The primary button was pressed on the stack, or, on a stack that also clicks, the
    /// pointer then moved beyond the system's drag distance.
    Start,
    /// The pointer moved while the button is held.
    Move,
    /// The button was released.
    End,
    /// Escape was pressed, or the system ended the drag, for example when another window took
    /// the pointer. The position is the last one reported.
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
    /// stack was disabled, removed, or declared without a hover handler, so state kept from
    /// hovering does not go stale. The position is the last one reported, and the stack's last
    /// handler is told.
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

/// Wheel input over an element, offered to its [wheel handler](Framed::on_wheel), with the pointer's
/// position relative to the element as last presented.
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
    /// Whether Ctrl is held.
    pub ctrl: bool,
}

/// Where a drag started: the press position, the stack's bounds then, the press count, and how
/// far the pointer can move from the press before a stack that also clicks drags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DragStart {
    pub point: Vector2,
    pub frame: Rect,
    pub clicks: u32,
    pub distance: Vector2,
}

impl DragStart {
    /// Whether the pointer at `point` has left the drag distance of the press.
    fn left(&self, point: Vector2) -> bool {
        (point.x - self.point.x).abs() > self.distance.x
            || (point.y - self.point.y).abs() > self.distance.y
    }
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

pub(super) fn invoke_link(root: &Tree, id: NodeId, index: usize, effects: &mut Effects) {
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

/// Whether a stack drags, and if so whether it also clicks.
pub(super) fn has_drag(root: &Tree, id: NodeId) -> Option<bool> {
    match root.find(id) {
        Some(Node {
            kind:
                NodeKind::Stack(
                    StackProps {
                        on_drag: Some(_),
                        on_click,
                        ..
                    },
                    _,
                ),
            ..
        }) => Some(on_click.is_some()),
        _ => None,
    }
}

/// Reports a drag position relative to the stack's frame, and the movement since the press
/// relative to the press position and frame.
pub(super) fn drag(
    root: &Tree,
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

pub(super) fn click(root: &Tree, id: NodeId, effects: &mut Effects) {
    if let Some(Node {
        kind: NodeKind::Stack(props, _),
        ..
    }) = root.find(id)
        && let Some(callback) = props.on_click.clone()
    {
        effects.calls.push(Box::new(move || callback.call(())));
    }
    invoke_popups(root, id, effects);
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
fn invoke_popups(root: &Tree, id: NodeId, effects: &mut Effects) {
    let Some(path) = root.path(id) else {
        return;
    };
    let mut closing = false;
    for pair in path.windows(2).rev() {
        let (node, child) = (pair[0], pair[1].id);
        let NodeKind::Popup(state) = &node.kind else {
            continue;
        };
        // A modal overlay stays while it is declared, and so do the popups containing it.
        if state.modal {
            return;
        }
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

pub(crate) fn select(root: &Tree, id: NodeId, index: usize, effects: &mut Effects) {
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
pub(crate) fn row_invoker(root: &Tree, id: NodeId) -> Option<&Callback<usize>> {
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

pub(crate) fn invoke_row(root: &Tree, id: NodeId, index: usize, effects: &mut Effects) {
    if let Some(callback) = row_invoker(root, id) {
        let callback = callback.clone();
        effects.calls.push(Box::new(move || callback.call(index)));
    }
}

impl Input {
    pub(super) fn pointer_move(&mut self, point: Vector2, root: &Tree, effects: &mut Effects) {
        self.pointer = Some(point);
        self.update_hover(root);
        if !self.tracking_leave {
            self.tracking_leave = true;
            effects.track_leave = true;
        }
        self.offer_move(point, root, effects);
        if let Some(Press::Select { id, unit }) = self.pressed
            && let Some(Target {
                kind:
                    TargetKind::TextField {
                        layout,
                        origin,
                        password,
                    },
                ..
            }) = self.submitted.iter().find(|target| {
                target.id == id && matches!(target.kind, TargetKind::TextField { .. })
            })
        {
            let (offset, upstream) = text_hit(layout, *origin, password.as_ref(), point);
            effects.edits.push((
                id,
                Edit::Point {
                    offset,
                    upstream,
                    extend: true,
                    unit,
                },
            ));
        }
        if let Some(Press::Drag {
            id,
            frame,
            start,
            started,
            ..
        }) = self.pressed
            && (started || start.left(point))
        {
            let frame = self.submitted_frame(id).unwrap_or(frame);
            self.pressed = Some(Press::Drag {
                id,
                frame,
                last: point,
                start,
                started: true,
            });
            let phase = if started {
                DragPhase::Move
            } else {
                DragPhase::Start
            };
            drag(root, id, phase, frame, point, start, effects);
        }
        if let Some(Press::Thumb { id, axis, grab }) = self.pressed
            && let Some(scrollbar) = self.submitted_scrollbar(id, axis)
        {
            let (track, start, end) = scrollbar.span();
            let length = match axis {
                Axis::Horizontal => scrollbar.track.width(),
                Axis::Vertical => scrollbar.track.height(),
            };
            let travel = length - (end - start);
            let fraction = if travel > 0.0 {
                ((along(axis, point) - grab - track) / travel).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let offset = fraction as f64 * scrollbar.max_offset;
            effects.scroll.push((id, axis, Scroll::To(offset)));
        }
    }

    /// Offers a move to the move handlers from its target outward: the element pressed during a
    /// press, by pointer or key, or else the element under the pointer in any layer. Beneath the
    /// topmost popup, only the elements holding it are offered the move, so a menu bar sees the
    /// pointer over its other titles while one of its menus is open.
    fn offer_move(&mut self, point: Vector2, root: &Tree, effects: &mut Effects) {
        if !self
            .submitted
            .iter()
            .any(|target| matches!(target.kind, TargetKind::Listener(_)))
        {
            return;
        }
        let target = match self.pressed {
            Some(press) => Some(press.id()),
            None => pointer_target(self.submitted.iter(), point, root),
        };
        let Some(path) = target.and_then(|id| root.path(id)) else {
            return;
        };
        let owners = root.top_popup().and_then(|(top, content)| {
            let beneath = !path.iter().any(|node| node.id == content.id);
            beneath.then(|| root.path(top).unwrap_or_default())
        });
        let select: fn(&Binding) -> Option<&Listener<_>> = |binding| match binding {
            Binding::Move(listener) => Some(listener),
            _ => None,
        };
        let event = |input: &Self, node: &Node| {
            if let Some(owners) = &owners
                && !owners.iter().any(|owner| owner.id == node.id)
            {
                return None;
            }
            let frame = input.listener_frame(node);
            Some(PointerMove {
                x: point.x - frame.left,
                y: point.y - frame.top,
                width: frame.width(),
                height: frame.height(),
            })
        };
        self.route(&outward(path), select, event, root, effects, |_, _, _| {
            false
        });
    }

    /// Routes the wheel from the element under the pointer in the topmost layer outward: first
    /// to the wheel handlers, then to the lists and scroll views, the innermost of which that can
    /// move in the wheel's direction scrolls. The submitted frame decides what is under the
    /// pointer; the current offsets decide whether a viewport can move, since wheel events can
    /// arrive faster than frames.
    pub(super) fn wheel(
        &mut self,
        point: Vector2,
        (amount, notches): (WheelAmount, f32),
        (axis, ctrl): (Axis, bool),
        root: &Tree,
        effects: &mut Effects,
    ) {
        let target = pointer_target(self.layer().iter(), point, root);
        let Some(mut path) = target.and_then(|id| root.path(id)) else {
            return;
        };
        if let Some((_, content)) = root.top_popup()
            && let Some(start) = path.iter().position(|node| node.id == content.id)
        {
            path.drain(..start);
        }
        let path = outward(path);
        let select: fn(&Binding) -> Option<&Listener<_>> = |binding| match binding {
            Binding::Wheel(listener) => Some(listener),
            _ => None,
        };
        let event = |input: &Self, node: &Node| {
            let frame = input.listener_frame(node);
            Some(Wheel {
                x: point.x - frame.left,
                y: point.y - frame.top,
                width: frame.width(),
                height: frame.height(),
                notches,
                amount,
                horizontal: axis == Axis::Horizontal,
                ctrl,
            })
        };
        if self.route(&path, select, event, root, effects, |_, _, _| false) {
            return;
        }
        if let Some((id, distance)) = path
            .iter()
            .find_map(|node| self.wheel_scroll(node, amount, axis))
        {
            effects.scroll.push((id, axis, Scroll::Wheel(distance)));
        }
    }

    /// The distance a list or scroll view scrolls for the wheel, if it can move that way.
    fn wheel_scroll(&self, node: &Node, amount: WheelAmount, axis: Axis) -> Option<(NodeId, f64)> {
        let scroll = self
            .submitted
            .iter()
            .find_map(|target| match (&target.kind, axis) {
                _ if target.id != node.id => None,
                (TargetKind::List(list), _) => Some(list.scroll(axis)),
                (TargetKind::Viewport(scroll), Axis::Vertical) => Some(*scroll),
                // A scroll view, or a disabled list.
                (TargetKind::Viewport(_), Axis::Horizontal) => Some(ScrollTarget {
                    viewport: node.viewport_length(axis),
                    line: theme::SCROLL_LINE as f64,
                    scrollbar: None,
                }),
                _ => None,
            })?;
        let distance = -match amount {
            WheelAmount::Lines(lines) => lines as f64 * scroll.line,
            WheelAmount::Pages(pages) => pages as f64 * scroll.viewport as f64,
        };
        let (offset, max_offset) = node.scroll_range(axis)?;
        let moved = (offset + distance).clamp(0.0, max_offset);
        (moved != offset).then_some((node.id, distance))
    }

    pub(super) fn pointer_down(
        &mut self,
        point: Vector2,
        clicks: u32,
        shift: bool,
        distance: Vector2,
        root: &Tree,
        effects: &mut Effects,
    ) {
        self.pointer = Some(point);
        self.update_hover(root);
        self.access_mode = false;
        self.alt_alone = false;
        self.dismiss_outside(point, effects);
        let target = self.hit(point, root).cloned();
        if let Some(Target {
            id,
            kind: TargetKind::Scrollbar(scroll),
            ..
        }) = &target
            && let Some(scrollbar) = scroll.scrollbar
        {
            self.scrollbar_down(*id, scrollbar, scroll.viewport, point, effects);
        }
        // The submitted geometry can predate a declaration that disabled the target.
        else if let Some(target) = target
            && root
                .find(target.id)
                .is_some_and(|node| node.accepts_pointer())
        {
            // A pointer-only stack leaves focus where it is.
            if root.find(target.id).unwrap().is_focusable() {
                let link = match target.kind {
                    TargetKind::Link(index) => index,
                    _ => 0,
                };
                self.set_focus(Some((target.id, link)));
                self.focus_visible = false;
            }
            match target.kind {
                TargetKind::Link(index) => {
                    self.pressed = Some(Press::Link {
                        id: target.id,
                        index,
                    });
                    effects.capture = Some(true);
                }
                TargetKind::Pressable(frame) => {
                    self.pressed = Some(if let Some(clicks_too) = has_drag(root, target.id) {
                        let start = DragStart {
                            point,
                            frame,
                            clicks,
                            distance,
                        };
                        // A stack that also clicks drags once the pointer leaves the distance.
                        if !clicks_too {
                            drag(
                                root,
                                target.id,
                                DragPhase::Start,
                                frame,
                                point,
                                start,
                                effects,
                            );
                        }
                        Press::Drag {
                            id: target.id,
                            frame,
                            last: point,
                            start,
                            started: !clicks_too,
                        }
                    } else {
                        Press::Pointer(target.id)
                    });
                    effects.capture = Some(true);
                }
                TargetKind::List(list) => {
                    self.list_pointer_down(target.id, &list, point, clicks, effects);
                }
                TargetKind::Viewport(_)
                | TargetKind::Scrollbar(_)
                | TargetKind::Layer
                | TargetKind::Tooltip
                | TargetKind::Context
                | TargetKind::AccessKey { .. }
                | TargetKind::Hover(_)
                | TargetKind::Listener(_)
                | TargetKind::Focus => {}
                TargetKind::TextField {
                    layout,
                    origin,
                    password,
                } => {
                    let unit = Unit::from_clicks(clicks);
                    self.pressed = Some(Press::Select {
                        id: target.id,
                        unit,
                    });
                    effects.capture = Some(true);
                    let (offset, upstream) = text_hit(&layout, origin, password.as_ref(), point);
                    effects.edits.push((
                        target.id,
                        Edit::Point {
                            offset,
                            upstream,
                            extend: shift,
                            unit,
                        },
                    ));
                }
            }
        }
    }

    pub(super) fn pointer_up(&mut self, point: Vector2, root: &Tree, effects: &mut Effects) {
        self.pointer = Some(point);
        self.update_hover(root);
        match self.pressed {
            Some(Press::Pointer(id)) => {
                self.pressed = None;
                effects.capture = Some(false);
                if self.hovered == Some(id) {
                    click(root, id, effects);
                }
            }
            Some(Press::Drag {
                id,
                frame,
                start,
                started,
                ..
            }) => {
                self.pressed = None;
                effects.capture = Some(false);
                if started {
                    let frame = self.submitted_frame(id).unwrap_or(frame);
                    drag(root, id, DragPhase::End, frame, point, start, effects);
                } else if self.hovered == Some(id) {
                    click(root, id, effects);
                }
            }
            Some(Press::Link { id, index }) => {
                self.pressed = None;
                effects.capture = Some(false);
                if self.hovered_link == Some((id, index)) {
                    invoke_link(root, id, index, effects);
                }
            }
            // A press dropped by `retain` still holds capture.
            Some(Press::Thumb { .. } | Press::Select { .. }) | None => {
                self.pressed = None;
                effects.capture = Some(false);
            }
            Some(Press::Keyboard(_)) => {}
        }
    }

    pub(super) fn pointer_cancel(&mut self, root: &Tree, effects: &mut Effects) {
        self.cancel_drag(root, effects);
        if let Some(
            Press::Drag { .. }
            | Press::Pointer(_)
            | Press::Thumb { .. }
            | Press::Select { .. }
            | Press::Link { .. },
        ) = self.pressed
        {
            self.pressed = None;
        }
    }

    /// Ends a press on a stack with a drag handler without a click, reporting `Cancel` if it was
    /// dragging. Returns whether there was one.
    pub(super) fn cancel_drag(&mut self, root: &Tree, effects: &mut Effects) -> bool {
        let Some(Press::Drag {
            id,
            frame,
            last,
            start,
            started,
        }) = self.pressed
        else {
            return false;
        };
        self.pressed = None;
        if started {
            drag(root, id, DragPhase::Cancel, frame, last, start, effects);
        }
        true
    }
}
