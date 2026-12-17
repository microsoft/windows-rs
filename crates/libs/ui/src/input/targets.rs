use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scrollbar {
    pub track: Rect,
    pub thumb: Rect,
    pub max_offset: f64,
    pub axis: Axis,
}

impl Scrollbar {
    /// The start of the track and the start and end of the thumb along the axis.
    pub(super) fn span(&self) -> (f32, f32, f32) {
        match self.axis {
            Axis::Horizontal => (self.track.left, self.thumb.left, self.thumb.right),
            Axis::Vertical => (self.track.top, self.thumb.top, self.thumb.bottom),
        }
    }
}

/// A point's position along an axis.
pub(super) fn along(axis: Axis, point: Vector2) -> f32 {
    match axis {
        Axis::Horizontal => point.x,
        Axis::Vertical => point.y,
    }
}

/// List geometry as it was submitted.
#[derive(Clone, Debug)]
pub(crate) struct ListTarget {
    pub top: f32,
    pub offset: f64,
    pub row_height: f32,
    /// Device pixels per layout unit, to which row edges are rounded.
    pub scale: f32,
    pub count: usize,
    /// The height of the region rows are shown in.
    pub viewport: f32,
    pub width: f32,
    pub scrollbar: Option<Scrollbar>,
    pub scrollbar_x: Option<Scrollbar>,
    /// The index of the first row built, and the keys of the rows built from it.
    pub first: usize,
    pub keys: Rc<[Key]>,
    /// The top and bottom each built row is drawn at, while any of them moves away from its place
    /// ([`Framed::animate_moves`]).
    pub drawn: Option<Rc<[(f32, f32)]>>,
}

impl ListTarget {
    /// The key of the row drawn at `index`.
    pub(super) fn key(&self, index: usize) -> Option<Key> {
        self.keys.get(index.checked_sub(self.first)?).copied()
    }

    pub(super) fn row_at(&self, point: Vector2) -> Option<usize> {
        // Rows scrolled under the header are not shown there.
        if self.row_height <= 0.0 || point.y < self.top || point.y >= self.top + self.viewport {
            return None;
        }
        // A moving row is drawn away from its place, and later rows are drawn over earlier ones.
        if let Some(drawn) = &self.drawn {
            return drawn
                .iter()
                .rposition(|&(top, bottom)| point.y >= top && point.y < bottom)
                .map(|index| self.first + index);
        }
        let y = (point.y - self.top) as f64 + self.offset;
        let index = (y / self.row_height as f64).floor();
        if index < 0.0 || index as usize >= self.count {
            return None;
        }
        // Rows are drawn between edges rounded to device pixels, so a point up to half a pixel
        // from an edge can belong to the neighboring row.
        let mut index = index as usize;
        let edge = |index: usize| {
            let top = self.top + (index as f64 * self.row_height as f64 - self.offset) as f32;
            (top * self.scale).round() / self.scale
        };
        if point.y < edge(index) {
            index = index.checked_sub(1)?;
        } else if point.y >= edge(index + 1) {
            index += 1;
        }
        (index < self.count).then_some(index)
    }

    /// The scrollbar under a point.
    pub(super) fn scrollbar_at(&self, point: Vector2) -> Option<Scrollbar> {
        [self.scrollbar, self.scrollbar_x]
            .into_iter()
            .flatten()
            .find(|scrollbar| contains(&scrollbar.track, point))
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
    pub fn scroll(&self, axis: Axis) -> ScrollTarget {
        match axis {
            Axis::Horizontal => ScrollTarget {
                viewport: self.width,
                line: theme::SCROLL_LINE as f64,
                scrollbar: self.scrollbar_x,
            },
            Axis::Vertical => ScrollTarget {
                viewport: self.viewport,
                line: self.row_height as f64,
                scrollbar: self.scrollbar,
            },
        }
    }
}

#[derive(Clone)]
pub(crate) enum TargetKind {
    /// A pressable stack, with its bounds before clipping.
    Pressable(Rect),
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
        /// The text a password field masked in `layout`.
        password: Option<Rope>,
    },
    /// The text of a label's link on one line, with the link's index in the label.
    Link(usize),
    /// An element with a tooltip. It does not take input, so it does not hide what is beneath.
    Tooltip,
    /// The anchor of a popup that a context request opens. Like a tooltip, it takes no other
    /// input.
    Context,
    /// A stack with a hover handler, with its bounds before clipping. Like a tooltip, it does
    /// not hide what is beneath.
    Hover(Rect),
    /// A focusable stack without a click or drag handler, which a press focuses.
    Focus,
    /// An element with an access key and where its tip is shown. It takes only the key.
    AccessKey {
        key: char,
        placement: KeyTipPlacement,
    },
    /// An element with wheel handlers, with its bounds before clipping. It takes only the wheel.
    Wheel(Rect),
}

impl TargetKind {
    /// Whether the target is hit by pointer presses and decides hover state and the cursor.
    pub(super) fn takes_pointer(&self) -> bool {
        !matches!(
            self,
            Self::Viewport(_)
                | Self::Layer
                | Self::Tooltip
                | Self::Context
                | Self::AccessKey { .. }
                | Self::Hover(_)
                | Self::Wheel(_)
        )
    }
}

/// The caret offset in a submitted text layout nearest a point, in the text of a password field
/// rather than its masked layout.
pub(super) fn text_hit(
    layout: &Document,
    origin: Vector2,
    password: Option<&Rope>,
    point: Vector2,
) -> (usize, bool) {
    let (offset, upstream) = layout.hit(Vector2::new(point.x - origin.x, point.y - origin.y));
    match password {
        Some(text) => (unmask(text, offset), upstream),
        None => (offset, upstream),
    }
}

/// An interactive region from the last submitted frame, clipped by its ancestors.
#[derive(Clone)]
pub(crate) struct Target {
    pub id: NodeId,
    pub bounds: Rect,
    pub kind: TargetKind,
    /// The list row holding the target, which stays hovered while the pointer is over it.
    pub row: Option<(NodeId, usize)>,
}

pub(crate) fn contains(rect: &Rect, point: Vector2) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

/// Records hit-test targets in paint order, clipped to their ancestors' visible regions. `row`
/// is the list row holding `node`, if any.
pub(crate) fn collect_targets(
    node: &Node,
    clip: Rect,
    targets: &mut Vec<Target>,
    scale: f32,
    row: Option<(NodeId, usize)>,
) {
    let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
    let bounds = intersect(node.bounds, clip);
    let mut push = |bounds: Rect, kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
                row,
            });
        }
    };
    if node.enabled && node.tooltip.is_some() {
        push(bounds, TargetKind::Tooltip);
    }
    if node.enabled
        && let Some(key) = node.access_key
    {
        let placement = node.key_tip;
        push(bounds, TargetKind::AccessKey { key, placement });
    }
    if node.enabled
        && let NodeKind::Stack(props, _) = &node.kind
        && props.on_hover.is_some()
    {
        push(bounds, TargetKind::Hover(node.bounds));
    }
    let wheel = node.enabled
        && node
            .bindings
            .iter()
            .any(|binding| matches!(binding, Binding::Wheel(_)));
    // A list or scroll view offers the wheel to its handlers before it scrolls, so their targets
    // follow its own.
    if wheel && !matches!(node.kind, NodeKind::List(_) | NodeKind::Scroll(_)) {
        push(bounds, TargetKind::Wheel(node.bounds));
    }
    match &node.kind {
        _ if node.is_pressable() => push(bounds, TargetKind::Pressable(node.bounds)),
        NodeKind::Stack(..) if node.is_focusable() => push(bounds, TargetKind::Focus),
        // A disabled field or link takes no pointer input, so the pointer reaches what is beneath.
        _ if !node.enabled && !matches!(node.kind, NodeKind::List(_) | NodeKind::Scroll(_)) => {}
        NodeKind::TextField(field) => {
            let layout = field.painted.clone().unwrap();
            let origin = field.origin(node.bounds, &layout);
            let password = field.password.then(|| field.text.clone());
            push(
                bounds,
                TargetKind::TextField {
                    layout,
                    origin,
                    password,
                },
            );
        }
        NodeKind::Label { text, links, .. } if !links.is_empty() => {
            let line = text.built().unwrap();
            let origin = Text::origin(node.bounds, line);
            for (index, link) in links.iter().enumerate() {
                for rect in line.range_bounds(link.range.clone()) {
                    let rect = intersect(rect.offset(origin.x, origin.y), bounds);
                    push(rect, TargetKind::Link(index));
                }
            }
        }
        NodeKind::List(list) => {
            return collect_list(node, list, bounds, wheel, targets, scale, row);
        }
        NodeKind::Scroll(scroll) => {
            return collect_scroll(node, scroll, bounds, wheel, targets, scale, row);
        }
        NodeKind::Popup(state) => {
            if node.enabled && state.context {
                push(bounds, TargetKind::Context);
            }
            collect_targets(&node.children[0], clip, targets, scale, row);
            return;
        }
        _ => {}
    }
    for child in &node.children {
        collect_targets(child, clip, targets, scale, row);
    }
}

/// Records the targets of open popups after all others, each starting a layer.
pub(crate) fn collect_popups(node: &Node, window: Rect, targets: &mut Vec<Target>, scale: f32) {
    if let (NodeKind::Popup(_), [anchor, content]) = (&node.kind, &node.children[..]) {
        collect_popups(anchor, window, targets, scale);
        let bounds = intersect(content.bounds, window);
        // A modal overlay's layer covers the window, so presses outside its content stay in it.
        let layer = if node.is_modal() { window } else { bounds };
        targets.push(Target {
            id: node.id,
            bounds: layer,
            kind: TargetKind::Layer,
            row: None,
        });
        collect_targets(content, bounds, targets, scale, None);
        collect_popups(content, window, targets, scale);
        return;
    }
    for child in &node.children {
        collect_popups(child, window, targets, scale);
    }
}

/// Records a list's targets: the list, its pinned header and rows, then its scrollbars.
fn collect_list(
    node: &Node,
    list: &ListState,
    bounds: Rect,
    wheel: bool,
    targets: &mut Vec<Target>,
    scale: f32,
    row: Option<(NodeId, usize)>,
) {
    let mut push = |bounds: Rect, kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
                row,
            });
        }
    };
    let (header, rows) = list.split(&node.children);
    let target = ListTarget {
        top: list.viewport.top,
        offset: list.offset,
        row_height: list.row_height,
        scale,
        count: list.count,
        viewport: list.viewport.height(),
        width: list.viewport.width(),
        scrollbar: list.scrollbar(),
        scrollbar_x: list.scrollbar_x(),
        first: list.realized.clone().unwrap_or_default().start,
        keys: rows.iter().map(|row| row.key.unwrap()).collect(),
        drawn: rows
            .iter()
            .any(|row| row.moves.is_some_and(|moves| moves.moving))
            .then(|| {
                rows.iter()
                    .map(|row| (row.bounds.top, row.bounds.bottom))
                    .collect()
            }),
    };
    // A disabled list still scrolls, but its rows can't be hovered or selected.
    if node.enabled {
        push(bounds, TargetKind::List(target.clone()));
    } else {
        push(bounds, TargetKind::Viewport(target.scroll(Axis::Vertical)));
    }
    if wheel {
        push(bounds, TargetKind::Wheel(node.bounds));
    }
    if let Some(header) = header {
        let band = Rect::new(bounds.left, bounds.top, bounds.right, list.viewport.top);
        collect_targets(header, intersect(band, bounds), targets, scale, row);
    }
    let shown = intersect(list.viewport, bounds);
    for (index, child) in (target.first..).zip(rows) {
        collect_targets(child, shown, targets, scale, Some((node.id, index)));
    }
    // The scrollbars overlay the rows, so they are hit tested ahead of them.
    for axis in [Axis::Vertical, Axis::Horizontal] {
        if let Some(scrollbar) = target.scroll(axis).scrollbar {
            targets.push(Target {
                id: node.id,
                bounds: intersect(scrollbar.track, bounds),
                kind: if node.enabled {
                    TargetKind::List(target.clone())
                } else {
                    TargetKind::Scrollbar(target.scroll(axis))
                },
                row,
            });
        }
    }
}

/// Records a scroll view's targets: the view, its content, then its scrollbars.
fn collect_scroll(
    node: &Node,
    scroll: &ScrollState,
    bounds: Rect,
    wheel: bool,
    targets: &mut Vec<Target>,
    scale: f32,
    row: Option<(NodeId, usize)>,
) {
    let mut push = |bounds: Rect, kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
                row,
            });
        }
    };
    let target = ScrollTarget {
        viewport: scroll.viewport.height(),
        line: theme::SCROLL_LINE as f64,
        scrollbar: scroll.scrollbar(),
    };
    push(bounds, TargetKind::Viewport(target));
    if wheel {
        push(bounds, TargetKind::Wheel(node.bounds));
    }
    // The horizontal scrollbar's target covers the content under the viewport.
    collect_targets(&node.children[0], bounds, targets, scale, row);
    let target_x = ScrollTarget {
        viewport: scroll.viewport.width(),
        line: theme::SCROLL_LINE as f64,
        scrollbar: scroll.scrollbar_x(),
    };
    for target in [target, target_x] {
        if let Some(scrollbar) = target.scrollbar {
            targets.push(Target {
                id: node.id,
                bounds: intersect(scrollbar.track, bounds),
                kind: TargetKind::Scrollbar(target),
                row,
            });
        }
    }
}
