use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VirtualKey {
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
    Other,
}

/// Wheel rotation converted with the system scroll setting. Positive values scroll toward the
/// start of the content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Wheel {
    Lines(f32),
    Pages(f32),
}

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
    Wheel {
        point: Vector2,
        amount: Wheel,
    },
    KeyDown {
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
    },
    KeyUp {
        key: VirtualKey,
    },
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
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scroll {
    /// Glides by a distance when animations are on.
    Wheel(f64),
    By(f64),
    To(f64),
    Reveal(usize),
}

/// Work performed after input state is updated: application callbacks and capture changes run
/// without any borrow of the window state, and scrolling is applied to the current tree.
#[derive(Default)]
pub(crate) struct Effects {
    pub calls: Vec<Box<dyn FnOnce()>>,
    pub scroll: Vec<(NodeId, Scroll)>,
    pub edits: Vec<(NodeId, Edit)>,
    /// Popups to open or close, innermost first when closing several.
    pub popups: Vec<(NodeId, bool)>,
    pub capture: Option<bool>,
    pub track_leave: bool,
    /// A composition was committed locally, so the IME must discard its own.
    pub cancel_composition: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Pointer(NodeId),
    Keyboard(NodeId),
    Thumb {
        id: NodeId,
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
            | Self::Thumb { id, .. }
            | Self::Select { id, .. }
            | Self::Link { id, .. } => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scrollbar {
    pub track: Rect,
    pub thumb: Rect,
    pub max_offset: f64,
}

/// List geometry as it was submitted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListTarget {
    pub top: f32,
    pub offset: f64,
    pub row_height: f32,
    pub count: usize,
    pub viewport: f32,
    pub scrollbar: Option<Scrollbar>,
}

impl ListTarget {
    fn row_at(&self, point: Vector2) -> Option<usize> {
        if self.row_height <= 0.0 {
            return None;
        }
        let y = (point.y - self.top) as f64 + self.offset;
        let index = (y / self.row_height as f64).floor();
        (index >= 0.0 && (index as usize) < self.count).then_some(index as usize)
    }

    fn on_scrollbar(&self, point: Vector2) -> bool {
        self.scrollbar
            .is_some_and(|scrollbar| contains(&scrollbar.track, point))
    }
}

/// Scroll view geometry as it was submitted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollTarget {
    pub viewport: f32,
    /// The distance scrolled by one wheel line.
    pub line: f64,
    pub scrollbar: Option<Scrollbar>,
}

impl ListTarget {
    fn scroll(&self) -> ScrollTarget {
        ScrollTarget {
            viewport: self.viewport,
            line: self.row_height as f64,
            scrollbar: self.scrollbar,
        }
    }
}

#[derive(Clone)]
pub(crate) enum TargetKind {
    Pressable,
    List(ListTarget),
    /// A scroll view's visible region, which receives the wheel but is not hit by the pointer.
    Viewport(ScrollTarget),
    /// A scroll view's scrollbar track, drawn over its content.
    Scrollbar(ScrollTarget),
    /// The content of an open popup. It starts a layer: the targets after it, up to the next
    /// layer, are within the content.
    Layer,
    /// The submitted text layout and the window position of its origin.
    TextField {
        layout: Rc<Document>,
        origin: Vector2,
    },
    /// The text of a label's link on one line, with the link's index in the label.
    Link(usize),
}

/// The pointer's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    Arrow,
    IBeam,
    Hand,
}

/// The caret offset in a submitted text layout nearest a point.
fn text_hit(layout: &Document, origin: Vector2, point: Vector2) -> (usize, bool) {
    layout.hit(Vector2::new(point.x - origin.x, point.y - origin.y))
}

/// An interactive region from the last submitted frame, clipped by its ancestors.
#[derive(Clone)]
pub(crate) struct Target {
    pub id: NodeId,
    pub bounds: Rect,
    pub kind: TargetKind,
}

pub(crate) fn contains(rect: &Rect, point: Vector2) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

#[derive(Default)]
pub(crate) struct Input {
    pub hovered: Option<NodeId>,
    pub hovered_row: Option<(NodeId, usize)>,
    /// The hovered link and its label.
    pub hovered_link: Option<(NodeId, usize)>,
    pub pressed: Option<Press>,
    pub focused: Option<NodeId>,
    /// The link that has focus when a label with links is focused, and zero otherwise.
    pub focused_link: usize,
    pub focus_visible: bool,
    pub window_focused: bool,
    pointer: Option<Vector2>,
    tracking_leave: bool,
    /// Hit-test geometry from the last frame that was submitted to the swap chain.
    submitted: Vec<Target>,
}

type VisualState = (
    Option<NodeId>,
    Option<(NodeId, usize)>,
    Option<(NodeId, usize)>,
    Option<Press>,
    (Option<NodeId>, usize),
    bool,
    bool,
);

impl Input {
    fn visual_state(&self) -> VisualState {
        (
            self.hovered,
            self.hovered_row,
            self.hovered_link,
            self.pressed,
            (self.focused, self.focused_link),
            self.focus_visible,
            self.window_focused,
        )
    }

    /// The targets of the topmost popup, or of the whole window when no popup is open. Input
    /// outside these targets does not reach those beneath.
    fn layer(&self) -> &[Target] {
        let start = self
            .submitted
            .iter()
            .rposition(|target| matches!(target.kind, TargetKind::Layer))
            .unwrap_or(0);
        &self.submitted[start..]
    }

    fn hit(&self, point: Vector2) -> Option<&Target> {
        self.layer().iter().rev().find(|target| {
            !matches!(target.kind, TargetKind::Viewport(_) | TargetKind::Layer)
                && contains(&target.bounds, point)
        })
    }

    /// Closes the popups a press is outside of, innermost first. The press itself reaches only
    /// the topmost popup's targets, so it does nothing else outside them.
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

    fn submitted_scrollbar(&self, id: NodeId) -> Option<Scrollbar> {
        self.submitted.iter().find_map(|target| match &target.kind {
            TargetKind::List(list) if target.id == id => list.scrollbar,
            TargetKind::Scrollbar(scroll) if target.id == id => scroll.scrollbar,
            _ => None,
        })
    }

    /// The innermost viewport under the point that can scroll in the wheel's direction, so the
    /// wheel passes to an outer viewport once an inner one reaches its end. The submitted frame
    /// decides what is under the pointer; the current offsets decide whether a viewport can move,
    /// since wheel events can arrive faster than frames.
    fn wheel_target(&self, point: Vector2, amount: Wheel, root: &Node) -> Option<(NodeId, f64)> {
        self.layer().iter().rev().find_map(|target| {
            let scroll = match &target.kind {
                TargetKind::List(list) => list.scroll(),
                TargetKind::Viewport(scroll) => *scroll,
                _ => return None,
            };
            if !contains(&target.bounds, point) {
                return None;
            }
            let distance = -match amount {
                Wheel::Lines(lines) => lines as f64 * scroll.line,
                Wheel::Pages(pages) => pages as f64 * scroll.viewport as f64,
            };
            let (offset, max_offset) = root.find(target.id)?.scroll_range()?;
            let moved = (offset + distance).clamp(0.0, max_offset);
            (moved != offset).then_some((target.id, distance))
        })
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
            TargetKind::List(list) if !list.on_scrollbar(point) => {
                Some((target.id, list.row_at(point)?))
            }
            _ => None,
        });
    }

    /// Replaces the hit-test geometry once a frame is submitted and re-evaluates hover for a
    /// stationary pointer. Returns `true` if visual state changed.
    pub fn submitted(&mut self, targets: Vec<Target>) -> bool {
        let before = self.visual_state();
        self.submitted = targets;
        self.update_hover();
        before != self.visual_state()
    }

    /// Drops references to nodes that no longer exist or no longer accept input. Focus on a node
    /// that was disabled moves to the nearest focusable node.
    pub fn retain(&mut self, root: &Node) {
        let live = |id: NodeId| {
            root.find(id)
                .is_some_and(|node| node.kind.accepts_pointer())
        };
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
        if let Some(id) = self.focused
            && !root.find(id).is_some_and(|node| node.kind.is_focusable())
        {
            self.focused = if root.find(id).is_some() {
                root.focusable_near(id)
            } else {
                None
            };
        }
        let count = self.focused.map_or(0, links);
        if self.focused_link >= count {
            self.focused_link = count.saturating_sub(1);
        }
    }

    /// The pointer's shape over the window, or None when the pointer is outside it. Selecting
    /// text keeps the I-beam wherever the pointer goes.
    pub fn cursor(&self) -> Option<Cursor> {
        let point = self.pointer?;
        if let Some(Press::Select { .. }) = self.pressed {
            return Some(Cursor::IBeam);
        }
        Some(match self.hit(point).map(|target| &target.kind) {
            Some(TargetKind::TextField { .. }) => Cursor::IBeam,
            Some(TargetKind::Link(_)) => Cursor::Hand,
            _ => Cursor::Arrow,
        })
    }

    /// Applies an event. Returns `true` if visual state changed.
    pub fn event(&mut self, event: Event, root: &Node, effects: &mut Effects) -> bool {
        let before = self.visual_state();

        match event {
            Event::PointerMove(point) => {
                self.pointer = Some(point);
                self.update_hover();
                if !self.tracking_leave {
                    self.tracking_leave = true;
                    effects.track_leave = true;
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
                if let Some(Press::Thumb { id, grab }) = self.pressed
                    && let Some(scrollbar) = self.submitted_scrollbar(id)
                {
                    let travel = scrollbar.track.height() - scrollbar.thumb.height();
                    let fraction = if travel > 0.0 {
                        ((point.y - grab - scrollbar.track.top) / travel).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let offset = fraction as f64 * scrollbar.max_offset;
                    effects.scroll.push((id, Scroll::To(offset)));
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
                        .is_some_and(|node| node.kind.is_focusable())
                {
                    self.focused = Some(target.id);
                    self.focused_link = 0;
                    self.focus_visible = false;
                    match target.kind {
                        TargetKind::Link(index) => {
                            self.focused_link = index;
                            self.pressed = Some(Press::Link {
                                id: target.id,
                                index,
                            });
                            effects.capture = Some(true);
                        }
                        TargetKind::Pressable => {
                            self.pressed = Some(Press::Pointer(target.id));
                            effects.capture = Some(true);
                        }
                        TargetKind::List(list) => {
                            self.list_pointer_down(target.id, &list, point, root, effects);
                        }
                        TargetKind::Viewport(_) | TargetKind::Scrollbar(_) | TargetKind::Layer => {}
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
                if let Some(
                    Press::Pointer(_)
                    | Press::Thumb { .. }
                    | Press::Select { .. }
                    | Press::Link { .. },
                ) = self.pressed
                {
                    self.pressed = None;
                }
            }
            Event::Wheel { point, amount } => {
                if let Some((id, distance)) = self.wheel_target(point, amount, root) {
                    effects.scroll.push((id, Scroll::Wheel(distance)));
                }
            }
            Event::KeyDown { key, shift, ctrl } => self.key_down(key, shift, ctrl, root, effects),
            Event::Char(ch) => self.edit(root, effects, Edit::Insert(ch.to_string())),
            Event::Compose { text, cursor } => {
                self.edit(root, effects, Edit::Compose { text, cursor });
            }
            Event::Commit(text) => self.edit(root, effects, Edit::Commit(text)),
            Event::KeyUp { key } => {
                if key == VirtualKey::Space
                    && let Some(Press::Keyboard(id)) = self.pressed
                {
                    self.pressed = None;
                    if self.focused == Some(id) {
                        click(root, id, effects);
                    }
                }
            }
            Event::FocusIn => self.window_focused = true,
            Event::FocusOut => {
                self.window_focused = false;
                for id in root.open_popups().into_iter().rev() {
                    effects.popups.push((id, false));
                }
                if let Some(Press::Keyboard(_)) = self.pressed {
                    self.pressed = None;
                }
            }
        }

        before != self.visual_state()
    }

    fn list_pointer_down(
        &mut self,
        id: NodeId,
        list: &ListTarget,
        point: Vector2,
        root: &Node,
        effects: &mut Effects,
    ) {
        if let Some(scrollbar) = list.scrollbar
            && contains(&scrollbar.track, point)
        {
            self.scrollbar_down(id, scrollbar, list.viewport, point, effects);
            return;
        }

        if let Some(index) = list.row_at(point) {
            select(root, id, index, effects);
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
        if contains(&scrollbar.thumb, point) {
            self.pressed = Some(Press::Thumb {
                id,
                grab: point.y - scrollbar.thumb.top,
            });
            effects.capture = Some(true);
        } else {
            let page = viewport as f64;
            let by = if point.y < scrollbar.thumb.top {
                -page
            } else {
                page
            };
            effects.scroll.push((id, Scroll::By(by)));
        }
    }

    /// Sends an edit to the focused text field, if any.
    fn edit(&self, root: &Node, effects: &mut Effects, edit: Edit) {
        if let Some(id) = self.focused
            && let Some(Node {
                kind: NodeKind::TextField(_),
                ..
            }) = root.find(id)
        {
            effects.edits.push((id, edit));
        }
    }

    fn key_down(
        &mut self,
        key: VirtualKey,
        shift: bool,
        ctrl: bool,
        root: &Node,
        effects: &mut Effects,
    ) {
        let focused = self.focused.and_then(|id| root.find(id));
        let popup = root.top_popup();

        if key == VirtualKey::Escape
            && let Some((id, _)) = popup
        {
            effects.popups.push((id, false));
            return;
        }

        if let Some(Node {
            kind: NodeKind::TextField(_),
            ..
        }) = focused
            && key != VirtualKey::Tab
        {
            self.edit(root, effects, Edit::Key { key, shift, ctrl });
            return;
        }

        match key {
            VirtualKey::Tab => {
                // Focus stays within an open popup.
                let order = stops(root, popup.map_or(root, |(_, content)| content));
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
                if let Some(node) = focused.filter(|node| node.kind.is_pressable()) {
                    self.focus_visible = true;
                    click(root, node.id, effects);
                } else if let Some(Node {
                    id,
                    kind: NodeKind::Label { .. },
                    ..
                }) = focused
                {
                    self.focus_visible = true;
                    invoke_link(root, *id, self.focused_link, effects);
                }
            }
            VirtualKey::Space => {
                if let Some(node) = focused.filter(|node| node.kind.is_pressable())
                    && self.pressed.is_none()
                {
                    self.focus_visible = true;
                    self.pressed = Some(Press::Keyboard(node.id));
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
                    if let Some(index) = navigate(list, node.bounds.height(), key) {
                        select(root, node.id, index, effects);
                        effects.scroll.push((node.id, Scroll::Reveal(index)));
                    }
                } else if let Some((_, content)) = popup
                    && matches!(key, VirtualKey::Up | VirtualKey::Down)
                {
                    // Like a menu, the arrow keys move focus through the popup and wrap.
                    let order = stops(root, content);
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
                        self.focused = Some(order[next].0);
                        self.focused_link = order[next].1;
                        self.focus_visible = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// The position of the focused node, or link, in a focus order.
    fn stop_index(&self, order: &[(NodeId, usize)]) -> Option<usize> {
        order
            .iter()
            .position(|stop| Some(stop.0) == self.focused && stop.1 == self.focused_link)
    }

    pub fn focus_stop(&mut self, stop: (NodeId, usize)) {
        if (self.focused, self.focused_link) != (Some(stop.0), stop.1)
            && let Some(Press::Keyboard(_)) = self.pressed
        {
            self.pressed = None;
        }
        self.focused = Some(stop.0);
        self.focused_link = stop.1;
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
            _ => false,
        }
    }

    pub fn shows_focus(&self, id: NodeId) -> bool {
        self.window_focused && self.focus_visible && self.focused == Some(id)
    }
}

/// Moves a list selection with the keyboard, using the current layout.
fn navigate(list: &ListState, viewport: f32, key: VirtualKey) -> Option<usize> {
    let last = list.count.checked_sub(1)?;
    let page = if list.row_height > 0.0 {
        ((viewport / list.row_height).floor() as usize).max(1)
    } else {
        1
    };
    let first_visible = list.visible(viewport).start;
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

/// The focus order within `node`: each focusable node, with each link of a label a stop of its
/// own.
fn stops(root: &Node, node: &Node) -> Vec<(NodeId, usize)> {
    node.focusables()
        .into_iter()
        .flat_map(|id| {
            let count = match root.find(id).map(|node| &node.kind) {
                Some(NodeKind::Label { links, .. }) => links.len(),
                _ => 1,
            };
            (0..count).map(move |index| (id, index))
        })
        .collect()
}

fn invoke_link(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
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

fn click(root: &Node, id: NodeId, effects: &mut Effects) {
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

/// Invoking an element in a popup's anchor opens or closes the popup. Invoking one in its
/// content closes it and every popup containing it.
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
        let child = path.get(depth + 1).copied().unwrap_or(id);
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

fn select(root: &Node, id: NodeId, index: usize, effects: &mut Effects) {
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
