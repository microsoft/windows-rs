use super::*;

mod keys;
mod pointer;
mod routed;
mod targets;
mod tree_keys;

pub use keys::*;
pub use pointer::*;
pub use routed::*;
pub(crate) use targets::*;
pub(crate) use tree_keys::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    PointerMove(Vector2),
    PointerLeave,
    /// A primary button press. `clicks` counts presses in quick succession at about the same
    /// place, starting at one. `drag_distance` is how far the pointer can move from the press
    /// along each axis before the press drags a stack that also clicks: the system's
    /// `SM_CXDRAG` and `SM_CYDRAG`, in DIPs.
    PointerDown {
        point: Vector2,
        clicks: u32,
        shift: bool,
        drag_distance: Vector2,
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
    /// A key press. `ctrl` and `alt` are both set for Ctrl+Alt and AltGr, which do nothing;
    /// `alt` alone cannot type text.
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
    /// A press outside the client area, such as on the title bar, which closes popups as any
    /// press outside them does.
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
    /// The window was activated. With nothing focused, its first Tab stop (in the top popup or
    /// modal if one is open) is focused and revealed without a focus ring, as WinUI does, so a
    /// screen reader reads a control and not only the title. Focus already set is kept. A
    /// focused list reveals its selected row, which holds its UIA focus.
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
    pub reveals: Vec<(NodeId, Range<Shown>)>,
    /// Nodes to scroll into view.
    pub shows: Vec<NodeId>,
    pub capture: Option<bool>,
    pub track_leave: bool,
    /// Editors whose composition ended locally while the IME may still hold it.
    pub cancel: Vec<(WindowId, EditorId)>,
    /// Drags starting on stacks in a fit group, reported once the group's width is measured.
    pub fits: Vec<(NodeId, Drag)>,
    /// Rows pressed: the list, the index and key of the row as drawn, which the window finds in
    /// the current rows before selecting, and whether the press opens the row.
    pub rows: Vec<(NodeId, usize, ElementKey, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Pointer(NodeId),
    Keyboard(NodeId),
    /// Dragging from a press on a stack with a drag handler, with the stack's bounds as last
    /// submitted, the last position reported, and the press position and the bounds then. A
    /// stack that also clicks has not `started` until the pointer leaves the drag distance.
    Drag {
        id: NodeId,
        frame: Rect,
        last: Vector2,
        start: DragStart,
        started: bool,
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
    /// The active modal can change before its layer is submitted or focus moves into it.
    modal: Option<NodeId>,
    pub hovered: Option<NodeId>,
    pub hovered_row: Option<(NodeId, usize)>,
    /// The hovered link and its label.
    pub hovered_link: Option<(NodeId, usize)>,
    pub pressed: Option<Press>,
    /// The focused node, and the focused link when it is a label with links (zero otherwise).
    /// Code that sets focus outside this module, such as opening and closing popups, sets the
    /// link with it.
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
    row_press: Option<(NodeId, ElementKey)>,
    /// Hit-test geometry from the last frame that was submitted to the swap chain.
    submitted: Vec<Target>,
    /// The title bar in the same submitted frame as the targets.
    title_bar: Option<Rect>,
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
    hovers: Hovers,
    /// The stacks with focus handlers last told focus is inside them, outermost first, and
    /// their latest handlers.
    focus_within: Vec<(NodeId, Callback<bool>)>,
}

type Hovers = Vec<(NodeId, Hover, Callback<Hover>)>;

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
    fn layer(&self) -> (Option<NodeId>, &[Target]) {
        if let Some(start) = self
            .submitted
            .iter()
            .rposition(|target| matches!(target.kind, TargetKind::Layer { .. }))
        {
            (Some(self.submitted[start].id), &self.submitted[start..])
        } else {
            (None, &self.submitted)
        }
    }

    /// The popup whose layer is topmost, if one is open, and the element on top at `point`.
    #[cfg(feature = "testing")]
    pub fn on_top(&self, point: Vector2, root: &Tree) -> (Option<NodeId>, Option<NodeId>) {
        let hit = self.under(point, root);
        (hit.popup, hit.path.first().map(|node| node.id))
    }

    /// The element under the pointer and its containers, innermost first, up to the innermost
    /// modal overlay. This is the one hit test: presses, hover, the cursor, tooltips, moves, the
    /// wheel, and context requests all go from the element under the pointer outward.
    fn under<'a>(&self, point: Vector2, root: &'a Tree) -> Hit<'_, 'a> {
        let (popup, layer) = self.layer();
        let targets: Vec<_> = layer
            .iter()
            .rev()
            .filter(|target| contains(&target.bounds, point))
            .collect();
        let path = pointer_target(targets.iter().rev().copied(), point, root)
            .and_then(|id| self.input_path(root, id))
            .map(outward)
            .unwrap_or_default();
        Hit {
            popup,
            path,
            targets,
        }
    }

    /// The target a press at `point` reaches: the innermost element under it that takes presses.
    fn hit<'a>(&'a self, point: Vector2, root: &'a Tree) -> Option<&'a Target> {
        self.under(point, root).innermost(TargetKind::takes_pointer)
    }

    /// Closes the popups a press is outside of, innermost first. The press itself reaches only
    /// the topmost popup's targets, so it does nothing else outside them. A modal overlay's layer
    /// covers the window, so nothing beneath it closes, even for a press on the frame, which has
    /// no point.
    fn dismiss_outside(&self, point: Option<Vector2>, root: &Tree, effects: &mut Effects) {
        for target in self.submitted.iter().rev() {
            if let TargetKind::Layer { modal } = target.kind {
                if modal.is_some() || point.is_some_and(|point| contains(&target.bounds, point)) {
                    break;
                }
                if self.input_target(root, target.id).is_some() {
                    effects.popups.push((target.id, false));
                }
            }
        }
    }

    /// Whether a press at `point` in the title bar moves the window. A control beneath a popup or
    /// modal overlay does not, though the press does not reach it, and neither does a disabled
    /// one: a double click on a button that the first click disables must not maximize the window.
    pub fn drags_window(&self, point: Vector2) -> bool {
        self.title_bar.is_some_and(|bar| contains(&bar, point))
            && !self.submitted.iter().any(|target| match target.kind {
                TargetKind::Layer {
                    modal: Some(content),
                } => contains(&content, point),
                TargetKind::Layer { .. } | TargetKind::Disabled => contains(&target.bounds, point),
                _ => target.kind.takes_pointer() && contains(&target.bounds, point),
            })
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

    /// Tells the stacks with focus handlers that hold the focused element that focus entered
    /// them, and those that held it that it left them, innermost first. A stack that was
    /// removed or lost its handler while holding focus is told with its last handler.
    pub fn report_focus(&mut self, root: &Tree, calls: &mut Vec<Box<dyn FnOnce()>>) {
        let path = self.focused().and_then(|id| self.input_path(root, id));
        // Explicit focus can name retained content while minimized. Only entry waits for
        // a current target. Shared stacks can still replace or remove their handlers.
        let can_enter = path.is_some();
        let current = path
            .or_else(|| self.focused().and_then(|id| root.path(id)))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|node| Some((node.id, node.on_focus()?.clone())))
            .filter(|(id, _)| can_enter || self.focus_within.iter().any(|(old, _)| old == id))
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
    fn report_hovers(&mut self, current: Hovers, calls: &mut Vec<Box<dyn FnOnce()>>) {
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

    fn update_hover(&mut self, point: Option<Vector2>, root: &Tree) -> (Option<Target>, Hovers) {
        self.pointer = point;
        let mut hovers = Vec::new();
        let (target, tip) = point.map_or((None, None), |point| {
            let hit = self.under(point, root);
            for node in hit.path.iter().rev() {
                if let Some(handler) = node.on_hover()
                    && let Some(Target {
                        kind: TargetKind::Hover(frame),
                        ..
                    }) = hit.target(node.id, |kind| matches!(kind, TargetKind::Hover(_)))
                {
                    let hover = Hover {
                        phase: HoverPhase::Move,
                        x: point.x - frame.left,
                        y: point.y - frame.top,
                        width: frame.width(),
                        height: frame.height(),
                    };
                    hovers.push((node.id, hover, handler.clone()));
                }
            }
            let target = hit.innermost(TargetKind::takes_pointer).cloned();
            let tip = hit.innermost(|kind| matches!(kind, TargetKind::Tooltip));
            (target, tip.map(|target| target.id))
        });
        self.tip = tip;
        self.hovered = target.as_ref().map(|target| target.id);
        self.hovered_link = target.as_ref().and_then(|target| match target.kind {
            TargetKind::Link(index) => Some((target.id, index)),
            _ => None,
        });
        self.hovered_row =
            point
                .zip(target.as_ref())
                .and_then(|(point, target)| match &target.kind {
                    TargetKind::List(list) if list.scrollbar_at(point).is_none() => {
                        Some((target.id, list.row_at(point)?.0))
                    }
                    TargetKind::List(_) => None,
                    _ => target.row,
                });
        if self.tip_hidden != self.tip {
            self.tip_hidden = None;
        }
        (target, hovers)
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
        title_bar: Option<Rect>,
        root: &Tree,
        calls: &mut Vec<Box<dyn FnOnce()>>,
    ) -> bool {
        let before = self.visual_state();
        self.submitted = targets;
        self.title_bar = title_bar;
        let (_, hovers) = self.update_hover(self.pointer, root);
        self.report_hovers(hovers, calls);
        self.report_focus(root, calls);
        before != self.visual_state()
    }

    fn input_path<'a>(&self, root: &'a Tree, id: NodeId) -> Option<Vec<&'a Node>> {
        let mut path = Vec::new();
        root.input_target(id, self.modal, |node| path.push(node))?;
        Some(path)
    }

    pub fn input_target<'a>(&self, root: &'a Tree, id: NodeId) -> Option<&'a Node> {
        root.input_target(id, self.modal, |_| {})
    }

    /// Choose the top layer after excluding popups retained for a later layout.
    fn input_popups<'a>(&self, root: &'a Tree) -> impl Iterator<Item = &'a Node> {
        root.open_popups()
            .into_iter()
            .rev()
            .filter_map(move |id| self.input_target(root, id))
    }

    /// Set the input boundary after reconciliation or layout. Captured presses bypass hit
    /// testing, so check their owners here even when a minimized window defers layout.
    pub fn set_modal(&mut self, root: &Tree, modal: Option<NodeId>) {
        self.modal = modal;
        self.pressed = self.pressed.filter(|press| {
            let Some(node) = self.input_target(root, press.id()) else {
                return false;
            };
            match *press {
                Press::Drag { .. } => node.enabled && node.on_drag().is_some(),
                Press::Link { index, .. } => {
                    node.enabled && matches!(&node.kind, NodeKind::Label { links, .. } if index < links.len())
                }
                _ => node.accepts_pointer(),
            }
        });
    }

    /// Drops references to nodes that no longer exist or no longer accept input. Focus on a node
    /// that was disabled moves to the nearest focusable node.
    pub fn retain(&mut self, root: &Tree) {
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
    pub fn cursor(&self, root: Option<&Tree>) -> Option<Cursor> {
        let point = self.pointer?;
        let declared = |id: NodeId| root?.find(id)?.cursor();
        match self.pressed {
            Some(Press::Select { .. }) => return Some(Cursor::IBeam),
            Some(Press::Drag { id, .. }) => return Some(declared(id).unwrap_or(Cursor::Arrow)),
            _ => {}
        }
        Some(match root.and_then(|root| self.hit(point, root)) {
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
    pub fn event(
        &mut self,
        event: Event,
        root: &Tree,
        size: Vector2,
        effects: &mut Effects,
    ) -> bool {
        let before = self.visual_state();
        let mut hovers = None;
        // Resolve the point once, but deliver hover changes after the event's own calls.
        let mut hover = |point| {
            let (target, current) = self.update_hover(point, root);
            hovers = Some(current);
            target
        };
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
                hover(Some(point));
                self.pointer_move(point, root, effects);
            }
            Event::PointerLeave => {
                hover(None);
                self.tracking_leave = false;
            }
            Event::PointerDown {
                point,
                clicks,
                shift,
                drag_distance,
            } => {
                let target = hover(Some(point));
                self.pointer_down((point, target), clicks, shift, drag_distance, root, effects);
            }
            Event::PointerUp(point) => {
                hover(Some(point));
                self.pointer_up(point, root, effects);
            }
            Event::PointerCancel => self.pointer_cancel(root, effects),
            Event::Wheel {
                point,
                amount,
                notches,
                axis,
                ctrl,
            } => {
                self.alt_alone = false;
                self.wheel(point, (amount, notches), (axis, ctrl), root, effects);
            }
            Event::KeyDown {
                key,
                shift,
                ctrl,
                alt,
            } => {
                self.alt_alone = false;
                self.key_down(
                    KeyPress {
                        key,
                        shift,
                        ctrl,
                        alt,
                    },
                    root,
                    size,
                    effects,
                );
            }
            Event::Alt(true) => self.alt_alone = true,
            Event::Alt(false) => {
                if std::mem::take(&mut self.alt_alone) {
                    self.toggle_access(root, size);
                }
            }
            Event::Char(_) if self.bound_key => {}
            Event::Char(ch) => self.edit(effects, Edit::Insert(ch.to_string())),
            Event::Compose { text, cursor } => {
                self.edit(effects, Edit::Compose { text, cursor });
            }
            Event::Commit(text) => self.edit(effects, Edit::Commit(text)),
            Event::FramePress => {
                self.dismiss_outside(None, root, effects);
                self.access_mode = false;
                self.alt_alone = false;
            }
            Event::KeyUp { key } => self.key_up(key, root, effects),
            Event::ContextMenu(point) => self.context_menu(point, root, effects),
            Event::Action { id, action } => self.act(id, action, root, effects),
            Event::FocusIn => {
                self.window_focused = true;
                // As in WinUI, a window activated with nothing focused focuses its first Tab
                // stop, so a screen reader reads more than the title.
                if self.focus().is_none() {
                    let scope = self
                        .input_popups(root)
                        .next()
                        .and_then(Node::popup_content)
                        .unwrap_or(root.root());
                    if let Some(&first) = self.stops(root, scope).first() {
                        self.focus_stop(first);
                        effects.shows.push(first.0);
                    }
                }
            }
            Event::FocusOut => self.focus_out(root, effects),
        }

        if let Some(hovers) = hovers {
            self.report_hovers(hovers, &mut effects.calls);
        }
        if hides_tip {
            self.tip_hidden = self.tip;
        }
        self.remember(root);
        before != self.visual_state()
    }

    /// A key release ends a held key, an Alt tap, and a Space press on the focused element.
    fn key_up(&mut self, key: VirtualKey, root: &Tree, effects: &mut Effects) {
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

    /// The window lost focus: popups close and key and access-key state resets.
    fn focus_out(&mut self, root: &Tree, effects: &mut Effects) {
        self.window_focused = false;
        self.access_mode = false;
        self.alt_alone = false;
        self.held = None;
        // Deactivation closes declared popups even when a modal blocks their input.
        for id in root.open_popups().into_iter().rev() {
            effects.popups.push((id, false));
        }
        if let Some(Press::Keyboard(_)) = self.pressed {
            self.pressed = None;
        }
    }

    /// Opens the innermost context popup whose anchor holds the request's target: the element
    /// under the pointer in the topmost layer, placed at the point, or the focused element,
    /// placed against it. As `WM_CONTEXTMENU` does, the request passes from the target to its
    /// containers, so an element drawn over a region but outside it does not open the region's
    /// menu, and popup content does not reach the popups beneath it. A pointer request outside
    /// the topmost popup only closes popups, as a press does. One over a list row first focuses
    /// the list and selects the row, as a press does, so the menu acts on the row.
    fn context_menu(&mut self, point: Option<Vector2>, root: &Tree, effects: &mut Effects) {
        let path = match point {
            Some(point) => {
                self.dismiss_outside(Some(point), root, effects);
                let hit = self.under(point, root);
                let row = hit.context_row(point);
                let path = hit.path;
                if let Some((node, index, key)) = row {
                    if node.is_focusable() {
                        self.set_focus(Some((node.id, 0)));
                        self.focus_visible = false;
                    }
                    self.row_press = None;
                    effects.rows.push((node.id, index, key, false));
                }
                path
            }
            None => self
                .focused()
                .and_then(|id| self.input_path(root, id))
                .map(outward)
                .unwrap_or_default(),
        };
        for pair in path.windows(2) {
            let (child, popup) = (pair[0], pair[1]);
            let NodeKind::Popup(state) = &popup.kind else {
                continue;
            };
            if popup.children[0].id != child.id {
                return;
            }
            if state.context && popup.enabled {
                let bounds = path[0].bounds;
                let at = point.map_or(
                    Rect::new(bounds.left, bounds.top, bounds.left, bounds.bottom),
                    |point| Rect::new(point.x, point.y, point.x, point.y),
                );
                effects.context = Some((popup.id, at));
                return;
            }
        }
    }

    /// Performs a request from assistive technology on an element, if it still accepts it.
    /// Elements outside the innermost modal overlay accept none, as they take no other input.
    fn act(&mut self, id: NodeId, action: Action, root: &Tree, effects: &mut Effects) {
        let link = split_link(id);
        let target = link.map_or(id, |(label, _)| label);
        let Some(node) = self.input_target(root, target) else {
            return;
        };
        // The modal wrapper bounds routing, but its list-item actions belong to the list
        // outside the dialog.
        if node.is_modal() {
            return;
        }
        if let Some((label, link)) = link {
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
        match action {
            // Revealing text is reading, so it applies to disabled fields too.
            Action::RevealText(range) => {
                if let NodeKind::TextField(_) = &node.kind {
                    effects
                        .reveals
                        .push((id, Shown::new(range.start)..Shown::new(range.end)));
                }
            }
            Action::Reveal => effects.shows.push(id),
            _ if !node.enabled => {}
            Action::Scroll(axis, scroll) => {
                if let NodeKind::List(_) | NodeKind::Scroll(_) = &node.kind {
                    effects.scroll.push((id, axis, scroll));
                }
            }
            // Focus follows the selection in a list, so focusing a row selects it. The list
            // shows that row, not the selection the declaration still holds.
            Action::Focus if let Some((list, index)) = list_row(root, id) => {
                self.focus_stop((list, 0));
                self.focus_visible = true;
                select(root, list, index, effects);
                effects
                    .scroll
                    .push((list, Axis::Vertical, Scroll::Reveal(index)));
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
                if let NodeKind::TextField(field) = &node.kind {
                    let projection = field.projection();
                    let range = Shown::new(range.start)..Shown::new(range.end);
                    let range = projection.committed(range.start)..projection.committed(range.end);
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
                    if let Some(row) = state.tree_row(index)
                        && row.item.expanded == Some(!open)
                    {
                        effects.calls.push(Box::new(move || row.expand.call(open)));
                    }
                }
                _ if expanded(root, node) == Some(!open) => click(root, id, effects),
                // An element that opens a popup inside it, as a split button opens its menu,
                // opens the popup without running its own action.
                _ if let Some(popup) = node.held_popup()
                    && let NodeKind::Popup(state) = &popup.kind
                    && state.open != open =>
                {
                    effects.popups.push((popup.id, open));
                }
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

        if let Some((index, key)) = list.row_at(point) {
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

    fn edit(&self, effects: &mut Effects, edit: Edit) {
        if let Some(id) = self.focused() {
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
            Some(Press::Drag {
                id: pressed,
                started,
                ..
            }) => pressed == id && (started || self.hovered == Some(id)),
            _ => false,
        }
    }

    pub fn shows_focus(&self, id: NodeId) -> bool {
        self.window_focused && self.focus_visible && self.focused() == Some(id)
    }
}

/// Whether what an element shows or hides is shown: as it declares, or as the popup whose
/// anchor holds it is open.
fn expanded(root: &Tree, node: &Node) -> Option<bool> {
    if let Some(expanded) = node.access.as_ref().and_then(|access| access.expanded) {
        return Some(expanded);
    }
    match &anchoring_popup(root, node.id)?.kind {
        NodeKind::Popup(state) => Some(state.open),
        _ => None,
    }
}

/// The result of the hit test at a point: the element under it and its containers, innermost
/// first, and the targets in the topmost layer that hold the point, topmost first.
struct Hit<'a, 'tree> {
    popup: Option<NodeId>,
    path: Vec<&'tree Node>,
    targets: Vec<&'a Target>,
}

impl<'a, 'tree> Hit<'a, 'tree> {
    /// A context region does not take the pointer, so a row's own menu acts on that row
    /// unless a control in it takes the press.
    fn context_row(&self, point: Vector2) -> Option<(&'tree Node, usize, ElementKey)> {
        let target = self.innermost(TargetKind::takes_pointer)?;
        let TargetKind::List(list) = &target.kind else {
            return None;
        };
        if list.scrollbar_at(point).is_some() {
            return None;
        }
        let (index, key) = list.row_at(point)?;
        let node = self.path.iter().find(|node| node.id == target.id)?;
        node.accepts_pointer().then_some((*node, index, key))
    }

    /// The topmost target of the innermost element on the path that `wanted` accepts.
    fn innermost(&self, wanted: impl Fn(&TargetKind) -> bool) -> Option<&'a Target> {
        self.path
            .iter()
            .find_map(|node| self.target(node.id, &wanted))
    }

    /// The topmost target of `id` that `wanted` accepts.
    fn target(&self, id: NodeId, wanted: impl Fn(&TargetKind) -> bool) -> Option<&'a Target> {
        self.targets
            .iter()
            .find(|target| target.id == id && wanted(&target.kind))
            .copied()
    }
}

/// The element under `point`: the topmost of `targets` other than an access key's, a context
/// region standing for its popup's anchor. A popup's layer stands for its content, or for the
/// popup itself over a modal overlay's scrim, which only the overlay sees.
fn pointer_target<'a>(
    targets: impl DoubleEndedIterator<Item = &'a Target>,
    point: Vector2,
    root: &Tree,
) -> Option<NodeId> {
    targets.rev().find_map(|target| match target.kind {
        _ if !contains(&target.bounds, point) => None,
        TargetKind::Layer { modal } => {
            let popup = root.find(target.id)?;
            let content = popup.popup_content()?;
            Some(if modal.is_none_or(|bounds| contains(&bounds, point)) {
                content.id
            } else {
                popup.id
            })
        }
        TargetKind::Context => Some(root.find(target.id)?.children.first()?.id),
        TargetKind::Disabled => None,
        _ => Some(target.id),
    })
}

/// The popup that invoking `id` opens or closes: the innermost popup holding it in its anchor,
/// unless it is in that popup's content.
fn anchoring_popup(root: &Tree, id: NodeId) -> Option<&Node> {
    let path = root.path(id)?;
    for pair in path.windows(2).rev() {
        let (popup, child) = (pair[0], pair[1].id);
        if let NodeKind::Popup(state) = &popup.kind {
            // Invoking an element in a context popup's anchor does not open it.
            if state.context && popup.children[0].id == child {
                continue;
            }
            return (popup.children[0].id == child).then_some(popup);
        }
    }
    None
}
