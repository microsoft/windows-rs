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
    entries: Rc<[EntryTarget]>,
}

#[derive(Debug)]
struct EntryTarget {
    index: usize,
    key: ElementKey,
    top: f32,
    bottom: f32,
}

impl ListTarget {
    /// Hit the submitted row edges, including any rounding to device pixels.
    pub(super) fn row_at(&self, point: Vector2) -> Option<(usize, ElementKey)> {
        self.entry_at(point)
            .filter(|(_, key)| !matches!(key, ElementKey::Group(_)))
    }

    pub(super) fn entry_at(&self, point: Vector2) -> Option<(usize, ElementKey)> {
        if !contains(&self.viewport, point) {
            return None;
        }
        let index = self
            .entries
            .partition_point(|entry| entry.bottom <= point.y);
        let entry = self.entries.get(index)?;
        (entry.top <= point.y).then_some((entry.index, entry.key))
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

/// Walk one input layer in paint order. Keyboard input needs only the visible access keys,
/// not the pointer geometry recorded for a frame.
fn visit_layer<'a>(
    node: &'a Node,
    clip: Rect,
    mut pointer: Option<&mut Vec<Target>>,
    row: Option<(NodeId, usize)>,
    keys: &mut impl FnMut(&'a Node, char, Rect),
) {
    let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
    let bounds = intersect(node.bounds, clip);
    if node.enabled
        && let Some(key) = node.access_key
        && bounds.width() > 0.0
        && bounds.height() > 0.0
    {
        keys(node, key, bounds);
    }
    if let Some(targets) = pointer.as_deref_mut() {
        collect_pointer(node, bounds, targets, row);
    }
    let Some(scroll) = node.scroll() else {
        for child in node.layer_children() {
            visit_layer(child, clip, pointer.as_deref_mut(), row, keys);
        }
        return;
    };
    let mut children = |mut pointer: Option<&mut Vec<Target>>| {
        let mut visit =
            |child, clip, row| visit_layer(child, clip, pointer.as_deref_mut(), row, keys);
        match &node.kind {
            NodeKind::List(list) => {
                let (header, _) = list.split(&node.children);
                if let Some(header) = header {
                    visit(header, list.header_band(bounds), row);
                }
                let shown = intersect(list.scroll.viewport, bounds);
                for (index, child) in list.rows(&node.children) {
                    visit(child, shown, Some((node.id, index)));
                }
            }
            _ => visit(&node.children[0], bounds, row),
        }
    };
    if let Some(targets) = pointer {
        collect_scroll(node, scroll, bounds, targets, row, |targets| {
            children(Some(targets));
        });
    } else {
        children(None);
    }
}

/// Keys typed ahead of a frame act on the layout the earlier keys produced.
pub(crate) fn visit_access_keys<'a>(
    root: &'a Node,
    window: Rect,
    mut visit: impl FnMut(&'a Node, char, Rect),
) {
    if window.width() <= 0.0 || window.height() <= 0.0 {
        return;
    }
    if let Some((_, content)) = root.top_popup() {
        visit_layer(
            content,
            intersect(content.bounds, window),
            None,
            None,
            &mut visit,
        );
    } else {
        visit_layer(root, window, None, None, &mut visit);
    }
}

/// Record the node's own pointer targets.
#[inline]
fn collect_pointer(
    node: &Node,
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
    if node.enabled && node.tooltip.is_some() {
        push(bounds, TargetKind::Tooltip);
    }
    if node.enabled && matches!(node.kind, NodeKind::Stack(..)) && node.on_hover().is_some() {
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
        NodeKind::Stack(..) if node.is_pressable() => {
            push(bounds, TargetKind::Pressable(node.bounds));
        }
        NodeKind::Stack(..) if node.is_focusable() => push(bounds, TargetKind::Focus),
        NodeKind::Stack(..) | NodeKind::TextField(_) if !node.enabled && node.is_control() => {
            push(bounds, TargetKind::Disabled);
        }
        NodeKind::TextField(field) => {
            let layout = field.document().unwrap();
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
        NodeKind::Popup(state) if node.enabled && state.context => {
            push(bounds, TargetKind::Context);
        }
        _ => {}
    }
}

/// A scrolling viewport sits behind its children, and its scrollbars in front of them.
fn collect_scroll(
    node: &Node,
    (scroll, extent): (&ScrollState, f64),
    bounds: Rect,
    targets: &mut Vec<Target>,
    row: Option<(NodeId, usize)>,
    children: impl FnOnce(&mut Vec<Target>),
) {
    let mut push = |kind| {
        if bounds.width() > 0.0 && bounds.height() > 0.0 {
            targets.push(Target {
                id: node.id,
                bounds,
                kind,
                row,
            });
        }
    };
    // A disabled list still scrolls, but its rows can't be hovered or selected.
    let mut list = None;
    let mut vertical = ScrollTarget {
        viewport: scroll.viewport.height(),
        line: theme::SCROLL_LINE as f64,
        scrollbar: scroll.scrollbar(extent),
    };
    let horizontal = ScrollTarget {
        viewport: scroll.viewport.width(),
        line: theme::SCROLL_LINE as f64,
        scrollbar: scroll.scrollbar_x(),
    };
    if let NodeKind::List(state) = &node.kind {
        vertical.line = state.row_height as f64;
        if node.enabled {
            let target = ListTarget::new(state, &node.children, vertical, horizontal);
            push(TargetKind::List(target.clone()));
            list = Some(target);
        } else {
            push(TargetKind::Disabled);
        }
    }
    if list.is_none() {
        push(TargetKind::Viewport(vertical));
    }
    children(targets);
    for target in [vertical, horizontal] {
        if let Some(scrollbar) = target.scrollbar {
            targets.push(Target {
                id: node.id,
                bounds: intersect(scrollbar.track, bounds),
                kind: match &list {
                    Some(list) => TargetKind::List(list.clone()),
                    None => TargetKind::Scrollbar(target),
                },
                row,
            });
        }
    }
}

/// Record pointer targets for all layers and key tips for just the topmost one.
pub(crate) fn collect_targets(
    node: &Node,
    window: Rect,
    targets: &mut Vec<Target>,
    show_tips: bool,
) -> Vec<(char, KeyTipPlacement, Rect)> {
    let mut tips = Vec::new();
    let mut layer = |root: &Node, bounds, targets: &mut Vec<Target>| {
        tips.clear();
        visit_layer(
            root,
            bounds,
            Some(targets),
            None,
            &mut |node, key, bounds| {
                if show_tips {
                    tips.push((key, node.key_tip, bounds));
                }
            },
        );
    };
    layer(node, window, targets);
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
        layer(content, bounds, targets);
    });
    tips
}

impl ListTarget {
    fn new(
        list: &ListState,
        children: &[Node],
        vertical: ScrollTarget,
        horizontal: ScrollTarget,
    ) -> Self {
        Self {
            viewport: list.scroll.viewport,
            row_height: list.row_height,
            scrollbar: vertical.scrollbar,
            scrollbar_x: horizontal.scrollbar,
            entries: list
                .entries()
                .zip(list.split(children).1)
                .map(|(entry, child)| EntryTarget {
                    index: entry.index,
                    key: child.key.unwrap(),
                    top: child.bounds.top,
                    bottom: child.bounds.bottom,
                })
                .collect(),
        }
    }
}
