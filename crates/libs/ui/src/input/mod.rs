use super::*;

mod keys;
mod pointer;
mod targets;

pub use keys::*;
pub use pointer::*;
pub(crate) use targets::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    PointerMove(Vector2),
    PointerLeave,
    /// A primary button press. `clicks` counts presses in quick succession at about the same
    /// place, starting at one.
    PointerDown {
        point: Vector2,
        clicks: u32,
        shift: bool,
    },
    PointerUp(Vector2),
    /// Capture was taken away or the system cancelled the pointer interaction.
    PointerCancel,
    /// Wheel rotation, or tilt or Shift+rotation for `Horizontal`. `notches` has the sign of
    /// `amount`.
    Wheel {
        point: Vector2,
        amount: WheelAmount,
        notches: f32,
        axis: Axis,
        ctrl: bool,
    },
    /// A key press. `alt` is held without Ctrl, so the key cannot type text.
    KeyDown {
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        alt: bool,
    },
    KeyUp {
        key: VirtualKey,
    },
    /// The Alt key was pressed (`true`) or released, apart from repeats.
    Alt(bool),
    /// A press outside the client area, such as on the title bar.
    FramePress,
    /// A character typed on the keyboard.
    Char(char),
    /// The IME composition changed. An empty string ends it.
    Compose {
        text: String,
        cursor: usize,
    },
    /// The IME committed text.
    Commit(String),
    FocusIn,
    FocusOut,
    /// A request for a context menu: a secondary click at a point, or a key such as Shift+F10
    /// or the Menu key, which applies to the focused element.
    ContextMenu(Option<Vector2>),
    /// A request from assistive technology.
    Action {
        id: NodeId,
        action: Action,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scroll {
    /// Glides by a distance when animations are on.
    Wheel(f64),
    By(f64),
    To(f64),
    Reveal(usize),
    // Only accessibility clients make the following requests.
    /// Moves to a percentage of the furthest offset.
    #[cfg_attr(not(feature = "accessibility"), allow(dead_code))]
    Percent(f64),
    /// Moves by a number of lines: rows of a list, or a fixed step in a scroll view.
    #[cfg_attr(not(feature = "accessibility"), allow(dead_code))]
    Lines(f64),
    /// Moves by a number of viewport heights.
    #[cfg_attr(not(feature = "accessibility"), allow(dead_code))]
    Pages(f64),
}

/// Work performed after input state is updated: application callbacks and capture changes run
/// without any borrow of the window state, and scrolling is applied to the current tree.
#[derive(Default)]
pub(crate) struct Effects {
    pub calls: Vec<Box<dyn FnOnce()>>,
    pub scroll: Vec<(NodeId, Axis, Scroll)>,
    pub edits: Vec<(NodeId, Edit)>,
    /// Popups to open or close, innermost first when closing several.
    pub popups: Vec<(NodeId, bool)>,
    /// A popup to open for a context request, and where to place it.
    pub context: Option<(NodeId, Rect)>,
    /// Ranges of text fields to scroll into view.
    pub reveals: Vec<(NodeId, Range<usize>)>,
    /// Nodes to scroll into view.
    pub shows: Vec<NodeId>,
    pub capture: Option<bool>,
    pub track_leave: bool,
    /// A composition was committed locally, so the IME must discard its own.
    pub cancel_composition: bool,
    /// Drags starting on stacks in a fit group, reported once the group's width is measured.
    pub fits: Vec<(NodeId, Drag)>,
    /// Rows pressed: the list, the index and key of the row as drawn, which the window finds in
    /// the current rows before selecting, and whether the press opens the row.
    pub rows: Vec<(NodeId, usize, Key, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Pointer(NodeId),
    Keyboard(NodeId),
    /// Dragging from a press on a stack with a drag handler, with the stack's bounds as last
    /// submitted, the last position reported, and the press position and the bounds then.
    Drag {
        id: NodeId,
        frame: Rect,
        last: Vector2,
        start: DragStart,
    },
    /// Dragging a scrollbar thumb, grabbed at a distance from its start along the axis.
    Thumb {
        id: NodeId,
        axis: Axis,
        grab: f32,
    },
    /// Selecting text in a field by dragging, by the unit the press selected.
    Select {
        id: NodeId,
        unit: Unit,
    },
    /// Pressing a link in a label.
    Link {
        id: NodeId,
        index: usize,
    },
}

impl Press {
    fn id(self) -> NodeId {
        match self {
            Self::Pointer(id)
            | Self::Keyboard(id)
            | Self::Drag { id, .. }
            | Self::Thumb { id, .. }
            | Self::Select { id, .. }
            | Self::Link { id, .. } => id,
        }
    }
}

#[derive(Default)]
pub(crate) struct Input {
    pub hovered: Option<NodeId>,
    pub hovered_row: Option<(NodeId, usize)>,
    /// The hovered link and its label.
    pub hovered_link: Option<(NodeId, usize)>,
    pub pressed: Option<Press>,
    /// The focused node, and the focused link when it is a label with links (zero otherwise).
    focus: Option<(NodeId, usize)>,
    /// Whether focus shows its ring: set by keyboard input, including keys an `on_key` binding
    /// handles, and cleared by pointer presses. Focus requests leave it unchanged.
    pub focus_visible: bool,
    pub window_focused: bool,
    pointer: Option<Vector2>,
    /// The innermost element with a tooltip under the pointer.
    tip: Option<NodeId>,
    /// A tooltip hidden by a press, key, or wheel until the pointer leaves its element.
    tip_hidden: Option<NodeId>,
    /// The element last focused in each stack with roving focus.
    roving: Vec<(NodeId, NodeId)>,
    tracking_leave: bool,
    /// The list and key of the row last pressed, which the second press of a double press must
    /// hit to open the row.
    row_press: Option<(NodeId, Key)>,
    /// Hit-test geometry from the last frame that was submitted to the swap chain.
    submitted: Vec<Target>,
    /// The access keys of the topmost layer of the current layout, set by `Ui::event` for the
    /// events that show or invoke them and cleared after. Keys typed before a frame is drawn act
    /// on the layout the earlier keys produced, such as the menu an access key opened.
    pub(crate) access_keys: Vec<Target>,
    /// Whether the key held down ran a binding or an access key, so the text it produces, such
    /// as the space of Ctrl+Space, is not typed.
    bound_key: bool,
    /// Whether access keys are shown and taken without Alt held, after Alt or F10 was pressed
    /// and released.
    pub access_mode: bool,
    /// Whether Alt is held and nothing else was pressed since, so its release toggles
    /// `access_mode`.
    alt_alone: bool,
    /// The key last pressed and not yet released, which repeats while held.
    held: Option<VirtualKey>,
    /// The stacks with hover handlers last told the pointer is over them, what they were told,
    /// and their latest handlers, which are told when the pointer leaves even if the stack or
    /// its handler is gone by then.
    hovers: Vec<(NodeId, Hover, Callback<Hover>)>,
    /// The stacks with focus handlers last told focus is inside them, outermost first, and
    /// their latest handlers.
    focus_within: Vec<(NodeId, Callback<bool>)>,
}

/// What takes a wheel event.
enum WheelTarget {
    /// A list or scroll view, scrolled by a distance.
    Scroll(NodeId, f64),
    /// A stack with a wheel handler, with its submitted bounds before clipping.
    Stack(NodeId, Rect),
}

type VisualState = (
    Option<NodeId>,
    Option<(NodeId, usize)>,
    Option<(NodeId, usize)>,
    Option<Press>,
    (Option<NodeId>, usize),
    bool,
    bool,
    bool,
);

impl Input {
    /// The focused node.
    pub fn focused(&self) -> Option<NodeId> {
        self.focus.map(|(id, _)| id)
    }

    /// The focused link when a label with links is focused, and zero otherwise.
    pub fn focused_link(&self) -> usize {
        self.focus.map_or(0, |(_, link)| link)
    }

    /// The focused node and link, as [`set_focus`](Self::set_focus) restores them.
    pub fn focus(&self) -> Option<(NodeId, usize)> {
        self.focus
    }

    /// Moves focus to a node and link, or removes it, leaving a held key pressed: for focus that
    /// returns or moves into a popup or overlay. [`focus_stop`](Self::focus_stop) is for moves
    /// that end a held key's press.
    pub fn set_focus(&mut self, focus: Option<(NodeId, usize)>) {
        self.focus = focus;
    }

    fn visual_state(&self) -> VisualState {
        (
            self.hovered,
            self.hovered_row,
            self.hovered_link,
            self.pressed,
            (self.focused(), self.focused_link()),
            self.focus_visible,
            self.window_focused,
            self.access_mode,
        )
    }

    /// The targets of the topmost popup, or of the whole window when no popup is open. Input
    /// outside these targets does not reach those beneath.
    fn layer(&self) -> &[Target] {
        top_layer(&self.submitted)
    }

    /// The popup whose layer is topmost, if one is open, and the target a press at `point`
    /// would reach.
    #[cfg(feature = "testing")]
    pub fn press_target(&self, point: Vector2) -> (Option<NodeId>, Option<NodeId>) {
        let layer = self
            .submitted
            .iter()
            .rfind(|target| matches!(target.kind, TargetKind::Layer))
            .map(|target| target.id);
        (layer, self.hit(point).map(|target| target.id))
    }

    fn hit(&self, point: Vector2) -> Option<&Target> {
        self.layer()
            .iter()
            .rev()
            .find(|target| target.kind.takes_pointer() && contains(&target.bounds, point))
    }

    /// Closes the popups a press is outside of, innermost first. The press itself reaches only
    /// the topmost popup's targets, so it does nothing else outside them. A modal overlay's layer
    /// covers the window, so nothing beneath it closes.
    fn dismiss_outside(&self, point: Vector2, effects: &mut Effects) {
        for target in self.submitted.iter().rev() {
            if let TargetKind::Layer = target.kind {
                if contains(&target.bounds, point) {
                    break;
                }
                effects.popups.push((target.id, false));
            }
        }
    }

    fn submitted_frame(&self, id: NodeId) -> Option<Rect> {
        self.submitted.iter().find_map(|target| match target.kind {
            TargetKind::Pressable(frame) if target.id == id => Some(frame),
            _ => None,
        })
    }

    fn submitted_scrollbar(&self, id: NodeId, axis: Axis) -> Option<Scrollbar> {
        self.submitted.iter().find_map(|target| match &target.kind {
            TargetKind::List(list) if target.id == id => list.scroll(axis).scrollbar,
            TargetKind::Scrollbar(scroll) if target.id == id => {
                scroll.scrollbar.filter(|scrollbar| scrollbar.axis == axis)
            }
            _ => None,
        })
    }

    /// The innermost viewport under the point that can scroll in the wheel's direction, so the
    /// wheel passes to an outer viewport once an inner one reaches its end, or the innermost
    /// stack whose wheel handlers take it. The submitted frame decides what is under the
    /// pointer; the current offsets decide whether a viewport can move, since wheel events can
    /// arrive faster than frames.
    fn wheel_target(
        &self,
        point: Vector2,
        amount: WheelAmount,
        axis: Axis,
        ctrl: bool,
        root: &Node,
    ) -> Option<WheelTarget> {
        self.layer().iter().rev().find_map(|target| {
            if let TargetKind::Wheel {
                frame,
                plain,
                ctrl: takes_ctrl,
            } = target.kind
            {
                let takes = if ctrl { takes_ctrl } else { plain };
                return (takes && contains(&target.bounds, point))
                    .then_some(WheelTarget::Stack(target.id, frame));
            }
            let scroll = match (&target.kind, axis) {
                (TargetKind::List(list), _) => list.scroll(axis),
                (TargetKind::Viewport(scroll), Axis::Vertical) => *scroll,
                // A scroll view, or a disabled list.
                (TargetKind::Viewport(_), Axis::Horizontal) => ScrollTarget {
                    viewport: root.find(target.id)?.viewport_length(axis),
                    line: theme::SCROLL_LINE as f64,
                    scrollbar: None,
                },
                _ => return None,
            };
            if !contains(&target.bounds, point) {
                return None;
            }
            let distance = -match amount {
                WheelAmount::Lines(lines) => lines as f64 * scroll.line,
                WheelAmount::Pages(pages) => pages as f64 * scroll.viewport as f64,
            };
            let (offset, max_offset) = root.find(target.id)?.scroll_range(axis)?;
            let moved = (offset + distance).clamp(0.0, max_offset);
            (moved != offset).then_some(WheelTarget::Scroll(target.id, distance))
        })
    }

    /// Tells the stacks with focus handlers that hold the focused element that focus entered
    /// them, and those that held it that it left them, innermost first. A stack that was
    /// removed or lost its handler while holding focus is told with its last handler.
    pub fn report_focus(&mut self, root: &Node, calls: &mut Vec<Box<dyn FnOnce()>>) {
        let path = self.focused().and_then(|id| {
            let mut path = root.ancestors(id)?;
            path.push(id);
            Some(path)
        });
        let current: Vec<_> = path
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| match root.find(id).map(|node| &node.kind) {
                Some(NodeKind::Stack(
                    StackProps {
                        on_focus: Some(callback),
                        ..
                    },
                    _,
                )) => Some((id, callback.clone())),
                _ => None,
            })
            .collect();
        let previous = std::mem::replace(&mut self.focus_within, current);
        let mut report = |callback: &Callback<bool>, inside: bool| {
            let callback = callback.clone();
            calls.push(Box::new(move || callback.call(inside)));
        };
        for (id, callback) in previous.iter().rev() {
            if !self.focus_within.iter().any(|(current, _)| current == id) {
                report(callback, false);
            }
        }
        for (id, callback) in &self.focus_within {
            if !previous.iter().any(|(earlier, _)| earlier == id) {
                report(callback, true);
            }
        }
    }

    /// Tells the stacks with hover handlers in the topmost layer under the pointer where it is
    /// over them, if that changed, and those it left that it has left. A stack that was removed,
    /// disabled, or lost its handler has left, and its last handler is told.
    fn report_hovers(&mut self, root: &Node, calls: &mut Vec<Box<dyn FnOnce()>>) {
        let handler = |id: NodeId| match root.find(id).map(|node| &node.kind) {
            Some(NodeKind::Stack(
                StackProps {
                    on_hover: Some(callback),
                    ..
                },
                _,
            )) => Some(callback.clone()),
            _ => None,
        };
        let current: Vec<_> = match self.pointer {
            Some(point) => self
                .layer()
                .iter()
                .filter_map(|target| match target.kind {
                    TargetKind::Hover(frame) if contains(&target.bounds, point) => {
                        let hover = Hover {
                            phase: HoverPhase::Move,
                            x: point.x - frame.left,
                            y: point.y - frame.top,
                            width: frame.width(),
                            height: frame.height(),
                        };
                        Some((target.id, hover, handler(target.id)?))
                    }
                    _ => None,
                })
                .collect(),
            None => Vec::new(),
        };
        let previous = std::mem::replace(&mut self.hovers, current);
        let mut report = |callback: &Callback<Hover>, hover: Hover| {
            let callback = callback.clone();
            calls.push(Box::new(move || callback.call(hover)));
        };
        for (id, hover, callback) in &previous {
            if !self.hovers.iter().any(|(current, ..)| current == id) {
                let phase = HoverPhase::Leave;
                report(callback, Hover { phase, ..*hover });
            }
        }
        for (id, hover, callback) in &self.hovers {
            if !previous
                .iter()
                .any(|(old, told, _)| old == id && told == hover)
            {
                report(callback, *hover);
            }
        }
    }

    fn update_hover(&mut self) {
        let target = self
            .pointer
            .and_then(|point| Some((point, self.hit(point)?.clone())));
        self.hovered = target.as_ref().map(|(_, target)| target.id);
        self.hovered_link = target.as_ref().and_then(|(_, target)| match target.kind {
            TargetKind::Link(index) => Some((target.id, index)),
            _ => None,
        });
        self.hovered_row = target.and_then(|(point, target)| match &target.kind {
            TargetKind::List(list) if list.scrollbar_at(point).is_none() => {
                Some((target.id, list.row_at(point)?))
            }
            TargetKind::List(_) => None,
            _ => target.row,
        });
        self.tip = self.pointer.and_then(|point| {
            let target = self.layer().iter().rev().find(|target| {
                matches!(target.kind, TargetKind::Tooltip) && contains(&target.bounds, point)
            });
            target.map(|target| target.id)
        });
        if self.tip_hidden != self.tip {
            self.tip_hidden = None;
        }
    }

    /// The element whose tooltip should show, if the pointer rests there.
    pub fn tooltip(&self) -> Option<NodeId> {
        self.tip
            .filter(|_| self.tip_hidden.is_none() && self.pressed.is_none())
    }

    /// Replaces the hit-test geometry once a frame is submitted and re-evaluates hover for a
    /// stationary pointer, adding the hover handlers to call to `calls`. Returns `true` if
    /// visual state changed.
    pub fn submitted(
        &mut self,
        targets: Vec<Target>,
        root: &Node,
        calls: &mut Vec<Box<dyn FnOnce()>>,
    ) -> bool {
        let before = self.visual_state();
        self.submitted = targets;
        self.update_hover();
        self.report_hovers(root, calls);
        self.report_focus(root, calls);
        before != self.visual_state()
    }

    /// Drops references to nodes that no longer exist or no longer accept input. Focus on a node
    /// that was disabled moves to the nearest focusable node.
    pub fn retain(&mut self, root: &Node) {
        let live = |id: NodeId| root.find(id).is_some_and(|node| node.accepts_pointer());
        if self.hovered.is_some_and(|id| !live(id)) {
            self.hovered = None;
        }
        if self.hovered_row.is_some_and(|(id, _)| !live(id)) {
            self.hovered_row = None;
        }
        let links = |id: NodeId| match root.find(id).map(|node| &node.kind) {
            Some(NodeKind::Label { links, .. }) => links.len(),
            _ => 0,
        };
        if self.pressed.is_some_and(|press| match press {
            Press::Link { id, index } => index >= links(id),
            _ => !live(press.id()),
        }) {
            self.pressed = None;
        }
        if let Some(id) = self.focused()
            && !root.find(id).is_some_and(|node| node.is_focusable())
        {
            let near = root.find(id).and_then(|_| root.focusable_near(id));
            self.set_focus(near.map(|id| (id, 0)));
        }
        self.roving
            .retain(|&(group, id)| root.find(group).is_some() && root.find(id).is_some());
        if let Some((id, link)) = &mut self.focus {
            *link = (*link).min(links(*id).saturating_sub(1));
        }
    }

    /// The pointer's shape over the window, or None when the pointer is outside it. Selecting
    /// text keeps the I-beam wherever the pointer goes, and dragging keeps the shape the
    /// dragged stack declares.
    pub fn cursor(&self, root: Option<&Node>) -> Option<Cursor> {
        let point = self.pointer?;
        let declared = |id: NodeId| match root?.find(id).map(|node| &node.kind) {
            Some(NodeKind::Stack(props, _)) => props.cursor,
            _ => None,
        };
        match self.pressed {
            Some(Press::Select { .. }) => return Some(Cursor::IBeam),
            Some(Press::Drag { id, .. }) => return Some(declared(id).unwrap_or(Cursor::Arrow)),
            _ => {}
        }
        Some(match self.hit(point) {
            Some(Target {
                kind: TargetKind::TextField { .. },
                ..
            }) => Cursor::IBeam,
            Some(Target {
                kind: TargetKind::Link(_),
                ..
            }) => Cursor::Hand,
            Some(Target {
                id,
                kind: TargetKind::Pressable(_),
                ..
            }) => declared(*id).unwrap_or(Cursor::Arrow),
            _ => Cursor::Arrow,
        })
    }

    /// Applies an event. Returns `true` if visual state changed.
    pub fn event(&mut self, event: Event, root: &Node, effects: &mut Effects) -> bool {
        let before = self.visual_state();
        let moves = matches!(
            event,
            Event::PointerMove(_)
                | Event::PointerLeave
                | Event::PointerDown { .. }
                | Event::PointerUp(_)
        );
        let hides_tip = matches!(
            event,
            Event::PointerDown { .. }
                | Event::Wheel { .. }
                | Event::KeyDown { .. }
                | Event::ContextMenu(_)
                | Event::FocusOut
        );

        match event {
            Event::PointerMove(point) => {
                self.pointer = Some(point);
                self.update_hover();
                if !self.tracking_leave {
                    self.tracking_leave = true;
                    effects.track_leave = true;
                }
                // Over another element of a menu bar whose menu is open, that element's menu
                // opens instead, unless the open menu or a popup above it covers the point.
                if self.pressed.is_none()
                    && let Some((top, _)) = root.top_popup()
                    && let Some((menu, title, group)) = bar_menu(root, top)
                    && !self
                        .submitted
                        .iter()
                        .skip_while(|target| target.id != menu)
                        .any(|target| {
                            matches!(target.kind, TargetKind::Layer)
                                && contains(&target.bounds, point)
                        })
                    && let Some(target) = self.submitted.iter().rev().find(|target| {
                        matches!(target.kind, TargetKind::Pressable(_))
                            && contains(&target.bounds, point)
                    })
                    && target.id != title
                    && group_items(root, group).contains(&target.id)
                {
                    let id = target.id;
                    self.switch_menu(root, menu, id, effects);
                }
                if let Some(Press::Select { id, unit }) = self.pressed
                    && let Some(Target {
                        kind: TargetKind::TextField { layout, origin },
                        ..
                    }) = self.submitted.iter().find(|target| target.id == id)
                {
                    let (offset, upstream) = text_hit(layout, *origin, point);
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
                    id, frame, start, ..
                }) = self.pressed
                {
                    let frame = self.submitted_frame(id).unwrap_or(frame);
                    self.pressed = Some(Press::Drag {
                        id,
                        frame,
                        last: point,
                        start,
                    });
                    drag(root, id, DragPhase::Move, frame, point, start, effects);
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
            Event::PointerLeave => {
                self.pointer = None;
                self.update_hover();
                self.tracking_leave = false;
            }
            Event::PointerDown {
                point,
                clicks,
                shift,
            } => {
                self.pointer = Some(point);
                self.update_hover();
                self.access_mode = false;
                self.alt_alone = false;
                self.dismiss_outside(point, effects);
                let target = self.hit(point).cloned();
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
                            self.pressed = Some(if has_drag(root, target.id) {
                                let start = DragStart {
                                    point,
                                    frame,
                                    clicks,
                                };
                                drag(
                                    root,
                                    target.id,
                                    DragPhase::Start,
                                    frame,
                                    point,
                                    start,
                                    effects,
                                );
                                Press::Drag {
                                    id: target.id,
                                    frame,
                                    last: point,
                                    start,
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
                        | TargetKind::Wheel { .. }
                        | TargetKind::Focus => {}
                        TargetKind::TextField { layout, origin } => {
                            let unit = Unit::from_clicks(clicks);
                            self.pressed = Some(Press::Select {
                                id: target.id,
                                unit,
                            });
                            effects.capture = Some(true);
                            let (offset, upstream) = text_hit(&layout, origin, point);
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
            Event::PointerUp(point) => {
                self.pointer = Some(point);
                self.update_hover();
                match self.pressed {
                    Some(Press::Pointer(id)) => {
                        self.pressed = None;
                        effects.capture = Some(false);
                        if self.hovered == Some(id) {
                            click(root, id, effects);
                        }
                    }
                    Some(Press::Drag {
                        id, frame, start, ..
                    }) => {
                        self.pressed = None;
                        effects.capture = Some(false);
                        let frame = self.submitted_frame(id).unwrap_or(frame);
                        drag(root, id, DragPhase::End, frame, point, start, effects);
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
            Event::PointerCancel => {
                if let Some(Press::Drag {
                    id,
                    frame,
                    last,
                    start,
                }) = self.pressed
                {
                    drag(root, id, DragPhase::Cancel, frame, last, start, effects);
                }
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
            Event::Wheel {
                point,
                amount,
                notches,
                axis,
                ctrl,
            } => {
                self.alt_alone = false;
                match self.wheel_target(point, amount, axis, ctrl, root) {
                    Some(WheelTarget::Scroll(id, distance)) => {
                        effects.scroll.push((id, axis, Scroll::Wheel(distance)));
                    }
                    Some(WheelTarget::Stack(id, frame)) => {
                        let wheel = Wheel {
                            x: point.x - frame.left,
                            y: point.y - frame.top,
                            width: frame.width(),
                            height: frame.height(),
                            notches,
                            amount,
                            horizontal: axis == Axis::Horizontal,
                        };
                        wheel_stack(root, id, ctrl, wheel, effects);
                    }
                    None => {}
                }
            }
            Event::KeyDown {
                key,
                shift,
                ctrl,
                alt,
            } => {
                self.alt_alone = false;
                self.key_down(key, shift, ctrl, alt, root, effects);
            }
            Event::Alt(true) => self.alt_alone = true,
            Event::Alt(false) => {
                if std::mem::take(&mut self.alt_alone) {
                    self.toggle_access();
                }
            }
            Event::Char(_) if self.bound_key => {}
            Event::Char(ch) => self.edit(root, effects, Edit::Insert(ch.to_string())),
            Event::Compose { text, cursor } => {
                self.edit(root, effects, Edit::Compose { text, cursor });
            }
            Event::Commit(text) => self.edit(root, effects, Edit::Commit(text)),
            Event::FramePress => {
                self.access_mode = false;
                self.alt_alone = false;
            }
            Event::KeyUp { key } => {
                self.bound_key = false;
                // A key that sends only its release, such as Print Screen, ends an Alt tap.
                self.alt_alone = false;
                if self.held == Some(key) {
                    self.held = None;
                }
                if key == VirtualKey::Space
                    && let Some(Press::Keyboard(id)) = self.pressed
                {
                    self.pressed = None;
                    if self.focused() == Some(id) {
                        click(root, id, effects);
                    }
                }
            }
            Event::ContextMenu(point) => self.context_menu(point, root, effects),
            Event::Action { id, action } => self.act(id, action, root, effects),
            Event::FocusIn => self.window_focused = true,
            Event::FocusOut => {
                self.window_focused = false;
                self.access_mode = false;
                self.alt_alone = false;
                self.held = None;
                for id in root.open_popups().into_iter().rev() {
                    effects.popups.push((id, false));
                }
                if let Some(Press::Keyboard(_)) = self.pressed {
                    self.pressed = None;
                }
            }
        }

        if moves {
            self.report_hovers(root, &mut effects.calls);
        }
        if hides_tip {
            self.tip_hidden = self.tip;
        }
        self.remember(root);
        before != self.visual_state()
    }

    /// Opens the innermost context popup whose anchor holds the point, placed at the point. A
    /// request outside the topmost popup only closes popups, as a press does. A request over a
    /// list row first focuses the list and selects the row, as a press does, so the menu acts on
    /// the row under the pointer. A request from the keyboard opens the innermost one holding the
    /// focused element, placed against it.
    fn context_menu(&mut self, point: Option<Vector2>, root: &Node, effects: &mut Effects) {
        if let Some(point) = point {
            self.dismiss_outside(point, effects);
            if let Some(Target {
                id,
                kind: TargetKind::List(list),
                ..
            }) = self.hit(point).cloned()
                && list.scrollbar_at(point).is_none()
                && let Some(index) = list.row_at(point)
                && let Some(key) = list.key(index)
                && let Some(node) = root.find(id)
                && node.accepts_pointer()
            {
                if node.is_focusable() {
                    self.set_focus(Some((id, 0)));
                    self.focus_visible = false;
                }
                self.row_press = None;
                effects.rows.push((id, index, key, false));
            }
            if let Some(target) = self.layer().iter().rev().find(|target| {
                matches!(target.kind, TargetKind::Context) && contains(&target.bounds, point)
            }) {
                let at = Rect::new(point.x, point.y, point.x, point.y);
                effects.context = Some((target.id, at));
            }
            return;
        }
        let Some(focused) = self.focused().and_then(|id| root.find(id)) else {
            return;
        };
        let Some(path) = root.ancestors(focused.id) else {
            return;
        };
        for (depth, ancestor) in path.iter().enumerate().rev() {
            let popup = root.find(*ancestor).unwrap();
            let NodeKind::Popup(state) = &popup.kind else {
                continue;
            };
            // Popups outside the content holding focus are beneath it.
            let child = path.get(depth + 1).copied().unwrap_or(focused.id);
            if popup.children[0].id != child {
                return;
            }
            if state.context && popup.enabled {
                let bounds = focused.bounds;
                let at = Rect::new(bounds.left, bounds.top, bounds.left, bounds.bottom);
                effects.context = Some((popup.id, at));
                return;
            }
        }
    }

    /// Performs a request from assistive technology on an element, if it still accepts it.
    /// Elements outside the innermost modal overlay accept none, as they take no other input.
    fn act(&mut self, id: NodeId, action: Action, root: &Node, effects: &mut Effects) {
        if let Some(&modal) = root.modals().last() {
            let target = split_link(id).map_or(id, |(label, _)| label);
            let content = root.find(modal).and_then(Node::popup_content);
            if content.is_none_or(|content| content.find(target).is_none()) {
                return;
            }
        }
        if let Some((label, link)) = split_link(id) {
            let Some(node) = root.find(label) else {
                return;
            };
            if !matches!(&node.kind, NodeKind::Label { links, .. } if link < links.len()) {
                return;
            }
            match action {
                Action::Reveal => effects.shows.push(label),
                _ if !node.enabled => {}
                Action::Focus => {
                    self.focus_stop((label, link));
                    self.focus_visible = true;
                }
                Action::Click => invoke_link(root, label, link, effects),
                _ => {}
            }
            return;
        }
        let Some(node) = root.find(id) else {
            return;
        };
        match action {
            // Revealing text is reading, so it applies to disabled fields too.
            Action::RevealText(range) => {
                if let NodeKind::TextField(_) = &node.kind {
                    effects.reveals.push((id, range));
                }
            }
            Action::Reveal => effects.shows.push(id),
            _ if !node.enabled => {}
            Action::Scroll(axis, scroll) => {
                if let NodeKind::List(_) | NodeKind::Scroll(_) = &node.kind {
                    effects.scroll.push((id, axis, scroll));
                }
            }
            Action::Focus => {
                let target = focus_target(node);
                if target.is_focusable() {
                    self.focus_stop((target.id, 0));
                    self.focus_visible = true;
                }
            }
            Action::SetValue(value) => {
                if let Some(callback) = node.access.as_ref().and_then(|a| a.on_set_value.clone()) {
                    effects.calls.push(Box::new(move || callback.call(value)));
                }
            }
            Action::SetWidth(width) => set_width(node, width, effects),
            Action::SetText(text) => {
                // As with typing, the declaration decides the text, so read-only fields keep it.
                if let NodeKind::TextField(_) = &node.kind {
                    effects.edits.push((id, Edit::Replace(text)));
                }
            }
            Action::SelectText(range) => {
                if let NodeKind::TextField(_) = &node.kind {
                    for (offset, extend) in [(range.start, false), (range.end, true)] {
                        let unit = Unit::Char;
                        let upstream = false;
                        let point = Edit::Point {
                            offset,
                            upstream,
                            extend,
                            unit,
                        };
                        effects.edits.push((id, point));
                    }
                }
            }
            Action::Expand(open) => match &node.kind {
                NodeKind::Popup(_) => effects.popups.push((id, open)),
                _ if let Some((list, index)) = list_row(root, id)
                    && let Some(NodeKind::List(state)) = root.find(list).map(|list| &list.kind)
                    && state.tree.is_some() =>
                {
                    if state.tree_item(index).and_then(|item| item.expanded) == Some(!open) {
                        expand_row(state, index, open, effects);
                    }
                }
                _ if expanded(root, node) == Some(!open) => click(root, id, effects),
                _ => {}
            },
            Action::Select if let Some((list, index)) = list_row(root, id) => {
                select(root, list, index, effects);
            }
            Action::Click
                if let Some((list, index)) = list_row(root, id)
                    && row_invoker(root, list).is_some() =>
            {
                invoke_row(root, list, index, effects);
            }
            Action::Click | Action::Select => {
                if node.is_pressable() {
                    click(root, id, effects);
                }
            }
        }
    }

    fn list_pointer_down(
        &mut self,
        id: NodeId,
        list: &ListTarget,
        point: Vector2,
        clicks: u32,
        effects: &mut Effects,
    ) {
        let press = self.row_press.take();
        if let Some(scrollbar) = list.scrollbar_at(point) {
            let page = list.scroll(scrollbar.axis).viewport;
            self.scrollbar_down(id, scrollbar, page, point, effects);
            return;
        }

        if let Some(index) = list.row_at(point)
            && let Some(key) = list.key(index)
        {
            self.row_press = Some((id, key));
            let invoke = clicks == 2 && press == self.row_press;
            effects.rows.push((id, index, key, invoke));
        }
    }

    /// Starts dragging the thumb, or pages toward the point on the track.
    fn scrollbar_down(
        &mut self,
        id: NodeId,
        scrollbar: Scrollbar,
        viewport: f32,
        point: Vector2,
        effects: &mut Effects,
    ) {
        let axis = scrollbar.axis;
        let (_, start, _) = scrollbar.span();
        let at = along(axis, point);
        if contains(&scrollbar.thumb, point) {
            self.pressed = Some(Press::Thumb {
                id,
                axis,
                grab: at - start,
            });
            effects.capture = Some(true);
        } else {
            let page = viewport as f64;
            let by = if at < start { -page } else { page };
            effects.scroll.push((id, axis, Scroll::By(by)));
        }
    }

    /// Sends an edit to the focused text field, if any.
    fn edit(&self, root: &Node, effects: &mut Effects, edit: Edit) {
        if let Some(id) = self.focused()
            && let Some(Node {
                kind: NodeKind::TextField(_),
                ..
            }) = root.find(id)
        {
            effects.edits.push((id, edit));
        }
    }

    pub fn is_link_pressed(&self, id: NodeId, index: usize) -> bool {
        self.pressed == Some(Press::Link { id, index }) && self.hovered_link == Some((id, index))
    }

    pub fn shows_link_focus(&self, id: NodeId) -> bool {
        self.shows_focus(id)
    }

    pub fn is_pressed(&self, id: NodeId) -> bool {
        match self.pressed {
            Some(Press::Keyboard(pressed)) => pressed == id,
            Some(Press::Pointer(pressed)) => pressed == id && self.hovered == Some(id),
            Some(Press::Drag { id: pressed, .. }) => pressed == id,
            _ => false,
        }
    }

    pub fn shows_focus(&self, id: NodeId) -> bool {
        self.window_focused && self.focus_visible && self.focused() == Some(id)
    }
}

/// Whether what an element shows or hides is shown: as it declares, or as the popup whose
/// anchor holds it is open.
fn expanded(root: &Node, node: &Node) -> Option<bool> {
    if let Some(expanded) = node.access.as_ref().and_then(|access| access.expanded) {
        return Some(expanded);
    }
    match &anchoring_popup(root, node.id)?.kind {
        NodeKind::Popup(state) => Some(state.open),
        _ => None,
    }
}

/// The menu-bar menu that the popup `id` is, or that it opens from as a submenu, with the element
/// that opens that menu and the `Roving::Menus` stack holding the element.
fn bar_menu(root: &Node, id: NodeId) -> Option<(NodeId, NodeId, &Node)> {
    let mut menu = root.find(id)?;
    while let NodeKind::Popup(state) = &menu.kind
        && state.side
    {
        let path = root.ancestors(menu.id)?;
        menu = path
            .iter()
            .rev()
            .filter_map(|&ancestor| root.find(ancestor))
            .find(|node| matches!(node.kind, NodeKind::Popup(_)))?;
    }
    let title = *menu.children.first()?.focusables().first()?;
    // A popup whose anchor holds a menu bar, such as a context menu, is not one of its menus.
    if anchoring_popup(root, title)?.id != menu.id {
        return None;
    }
    match root.roving_group(title)? {
        (group, Roving::Menus) => Some((menu.id, title, group)),
        _ => None,
    }
}

/// The elements of a roving group, leaving out those in the content of its open popups.
fn group_items(root: &Node, group: &Node) -> Vec<NodeId> {
    let mut items = group.focusables();
    items.retain(|&item| {
        root.roving_group(item)
            .is_some_and(|(found, _)| found.id == group.id)
    });
    items
}

/// The targets of the topmost popup or modal overlay, or of the whole window when none is open.
pub(crate) fn top_layer(targets: &[Target]) -> &[Target] {
    let start = targets
        .iter()
        .rposition(|target| matches!(target.kind, TargetKind::Layer))
        .unwrap_or(0);
    &targets[start..]
}

/// The popup that invoking `id` opens or closes: the innermost popup holding it in its anchor,
/// unless it is in that popup's content.
fn anchoring_popup(root: &Node, id: NodeId) -> Option<&Node> {
    let path = root.ancestors(id)?;
    for (depth, ancestor) in path.iter().enumerate().rev() {
        let popup = root.find(*ancestor)?;
        if let NodeKind::Popup(state) = &popup.kind {
            let child = path.get(depth + 1).copied().unwrap_or(id);
            // Invoking an element in a context popup's anchor does not open it.
            if state.context && popup.children[0].id == child {
                continue;
            }
            return (popup.children[0].id == child).then_some(popup);
        }
    }
    None
}
