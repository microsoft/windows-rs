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
    viewport: Rect,
    row_height: f32,
    scrollbar: Option<Scrollbar>,
    scrollbar_x: Option<Scrollbar>,
    first: usize,
    rows: Rc<[RowTarget]>,
}

#[derive(Debug)]
struct RowTarget {
    key: ElementKey,
    top: f32,
    bottom: f32,
}

impl ListTarget {
    /// Hit the submitted row edges, including any rounding to device pixels.
    pub(super) fn row_at(&self, point: Vector2) -> Option<(usize, ElementKey)> {
        if !contains(&self.viewport, point) {
            return None;
        }
        let index = self.rows.partition_point(|row| row.bottom <= point.y);
        let row = self.rows.get(index)?;
        (row.top <= point.y).then_some((self.first + index, row.key))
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
                viewport: self.viewport.width(),
                line: theme::SCROLL_LINE as f64,
                scrollbar: self.scrollbar_x,
            },
            Axis::Vertical => ScrollTarget {
                viewport: self.viewport.height(),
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
    /// A scroll view's visible region. It hides what is beneath and receives the wheel, but takes
    /// no presses.
    Viewport(ScrollTarget),
    /// A scroll view's scrollbar track, drawn over its content.
    Scrollbar(ScrollTarget),
    /// The content of an open popup. It starts a layer: the targets after it, up to the next
    /// layer, are within the content. A modal layer covers the window, so keep the bounds of
    /// its content separately from the scrim.
    Layer {
        modal: Option<Rect>,
    },
    /// Takes no input but keeps a second click on a newly disabled control from maximizing.
    Disabled,
    /// The submitted text layout and the window position of its origin.
    TextField {
        layout: Rc<Document>,
        origin: Vector2,
        /// How `layout` displays the field's text.
        projection: Projection,
    },
    /// The text of a label's link on one line, with the link's index in the label.
    Link(usize),
    /// An element with a tooltip. It hides what is beneath; presses over it go to its container.
    Tooltip,
    /// The anchor of a popup that a context request opens. Like a tooltip, it takes no presses.
    Context,
    /// A stack with a hover handler, with its bounds before clipping. Like a tooltip, it takes no
    /// presses.
    Hover(Rect),
    /// A focusable stack without a click or drag handler, which a press focuses.
    Focus,
    /// An element with an access key and where its tip is shown. It takes only the key.
    AccessKey {
        key: char,
        placement: KeyTipPlacement,
    },
    /// An element with wheel or move handlers, with its bounds before clipping. Like a tooltip, it
    /// takes no presses.
    Listener(Rect),
}

impl TargetKind {
    /// Whether the target takes presses and decides hover state and the cursor. These are
    /// searched outward from the element under the pointer.
    pub(super) fn takes_pointer(&self) -> bool {
        !matches!(
            self,
            Self::Viewport(_)
                | Self::Layer { .. }
                | Self::Disabled
                | Self::Tooltip
                | Self::Context
                | Self::AccessKey { .. }
                | Self::Hover(_)
                | Self::Listener(_)
        )
    }
}

/// The caret offset in the text nearest a point in a submitted text layout, mapped by the
/// projection that displayed it.
pub(super) fn text_hit(
    layout: &Document,
    origin: Vector2,
    projection: &Projection,
    point: Vector2,
) -> (usize, bool) {
    let (offset, upstream) = layout.hit(Vector2::new(point.x - origin.x, point.y - origin.y));
    (projection.committed(offset), upstream)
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
    if node.enabled && node.on_hover().is_some() {
        push(bounds, TargetKind::Hover(node.bounds));
    }
    if node.enabled
        && node
            .behaviors
            .iter()
            .any(|behavior| matches!(behavior, Behavior::Wheel(_) | Behavior::Move(_)))
    {
        push(bounds, TargetKind::Listener(node.bounds));
    }
    match &node.kind {
        _ if node.is_pressable() => push(bounds, TargetKind::Pressable(node.bounds)),
        NodeKind::Stack(..) if node.is_focusable() => push(bounds, TargetKind::Focus),
        NodeKind::Stack(..) | NodeKind::TextField(_) if !node.enabled && node.is_control() => {
            push(bounds, TargetKind::Disabled);
        }
        NodeKind::TextField(field) => {
            let layout = Rc::clone(field.document().unwrap());
            let origin = field.origin(node.bounds, &layout);
            let projection = field.projection();
            push(
                bounds,
                TargetKind::TextField {
                    layout,
                    origin,
                    projection,
                },
            );
        }
        NodeKind::Label { text, links, .. } if !links.is_empty() => {
            let line = text.built().unwrap();
            let origin = Text::origin(node.bounds, line);
            for (index, link) in links.iter().enumerate() {
                for rect in line.range_bounds(link.range.clone()) {
                    let rect = intersect(rect.offset(origin.x, origin.y), bounds);
                    push(
                        rect,
                        if node.enabled {
                            TargetKind::Link(index)
                        } else {
                            TargetKind::Disabled
                        },
                    );
                }
            }
        }
        NodeKind::List(list) => {
            return collect_list(node, list, bounds, targets, row);
        }
        NodeKind::Scroll(scroll) => {
            return collect_scroll(node, scroll, bounds, targets, row);
        }
        NodeKind::Popup(state) => {
            if node.enabled && state.context {
                push(bounds, TargetKind::Context);
            }
            collect_targets(&node.children[0], clip, targets, row);
            return;
        }
        _ => {}
    }
    for child in &node.children {
        collect_targets(child, clip, targets, row);
    }
}

/// Records the targets of open popups after all others, each starting a layer.
pub(crate) fn collect_popups(node: &Node, window: Rect, targets: &mut Vec<Target>) {
    node.visit_popups(&mut |popup, content| {
        let bounds = intersect(content.bounds, window);
        // A modal overlay's layer covers the window, so presses outside its content stay in it.
        let modal = popup.is_modal().then_some(bounds);
        targets.push(Target {
            id: popup.id,
            bounds: if modal.is_some() { window } else { bounds },
            kind: TargetKind::Layer { modal },
            row: None,
        });
        collect_targets(content, bounds, targets, None);
    });
}

/// Records a list's targets: the list, its pinned header and rows, then its scrollbars.
fn collect_list(
    node: &Node,
    list: &ListState,
    bounds: Rect,
    targets: &mut Vec<Target>,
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
    let scroll = &list.scroll;
    let target = ListTarget {
        viewport: scroll.viewport,
        row_height: list.row_height,
        scrollbar: scroll.scrollbar(list.extent()),
        scrollbar_x: scroll.scrollbar_x(),
        first: list.realized.clone().unwrap_or_default().start,
        rows: rows
            .iter()
            .map(|row| RowTarget {
                key: row.key.unwrap(),
                top: row.bounds.top,
                bottom: row.bounds.bottom,
            })
            .collect(),
    };
    // A disabled list still scrolls, but its rows can't be hovered or selected.
    if node.enabled {
        push(bounds, TargetKind::List(target.clone()));
    } else {
        push(bounds, TargetKind::Disabled);
        push(bounds, TargetKind::Viewport(target.scroll(Axis::Vertical)));
    }
    if let Some(header) = header {
        collect_targets(header, list.header_band(bounds), targets, row);
    }
    let shown = intersect(scroll.viewport, bounds);
    for (index, child) in (target.first..).zip(rows) {
        collect_targets(child, shown, targets, Some((node.id, index)));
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
    view: &ScrollViewState,
    bounds: Rect,
    targets: &mut Vec<Target>,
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
    let scroll = &view.scroll;
    let target = ScrollTarget {
        viewport: scroll.viewport.height(),
        line: theme::SCROLL_LINE as f64,
        scrollbar: scroll.scrollbar(view.extent as f64),
    };
    push(bounds, TargetKind::Viewport(target));
    // The horizontal scrollbar's target covers the content under the viewport.
    collect_targets(&node.children[0], bounds, targets, row);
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
