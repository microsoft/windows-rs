use super::*;

fn popup_boundary(node: &Node, child: &Node) -> bool {
    node.popup_content()
        .is_some_and(|popup| popup.id == child.id)
}

/// A popup's content is independent of the views around its anchor.
fn layer_ancestors<'a>(path: &[&'a Node]) -> impl Iterator<Item = (&'a Node, &'a Node)> {
    path.windows(2)
        .rev()
        .map(|pair| (pair[0], pair[1]))
        .take_while(|(node, child)| !popup_boundary(node, child))
}

fn header_band(node: &Node, child: &Node) -> Option<Rect> {
    match &node.kind {
        NodeKind::List(list) if list.header && node.children[0].id == child.id => {
            Some(list.header_band(node.bounds))
        }
        _ => None,
    }
}

impl Reveal {
    /// Pass the reachable area inward and the paintable part of the target back out.
    /// Offsets can change on the way out because bounds stay put until the next layout.
    pub(crate) fn walk(
        &self,
        node: &mut Node,
        path: &[usize],
        client: Rect,
        clip: Rect,
        changed: &mut bool,
    ) -> Option<Rect> {
        let slot = node.clip;
        let clip = slot.map_or(clip, |slot| intersect(slot, clip));
        let Some((&position, rest)) = path.split_last() else {
            return clip_to_slot(self.bounds(node, clip, changed)?, slot);
        };
        let child = &node.children[position];
        if popup_boundary(node, child) {
            self.walk(&mut node.children[position], rest, client, client, changed);
            return None;
        }
        let Some((scroll, extent)) = node.scroll() else {
            let rect = self.walk(&mut node.children[position], rest, client, clip, changed)?;
            return clip_to_slot(rect, slot);
        };
        let header = header_band(node, child);
        let viewport = scroll.viewport;
        let visible = intersect(clip, header.unwrap_or(viewport));
        let content = child.bounds;
        // Use the arranged, pixel-rounded origin on both legs of the walk. A list's
        // vertical origin comes from its row indices, not the first realized child.
        let x = viewport.left - content.left;
        let y = if matches!(node.kind, NodeKind::List(_)) {
            scroll.offset
        } else {
            (viewport.top - content.top) as f64
        };
        let mut reachable = visible;
        if !layout::is_empty(visible) {
            reachable.left -= x;
            reachable.right += scroll.max_offset_x() as f32 - x;
            if header.is_none() {
                reachable.top -= y as f32;
                reachable.bottom += (scroll.max_offset(extent) - y) as f32;
            }
        }
        let child = &mut node.children[position];
        let rect = intersect(
            reachable,
            self.walk(child, rest, client, reachable, changed)?,
        );
        if layout::is_empty(rect) {
            // If a pinned header clips its caret, show the band itself.
            return (header.is_some() && matches!(self, Self::Text(_))).then_some(visible);
        }
        // A spanning row or line stays where it is, even during a wheel glide.
        let axis = node.scroller_mut(Axis::Horizontal).unwrap();
        let left = if rect.left <= visible.left && rect.right >= visible.right {
            let (_, glide, _) = axis;
            *glide = None;
            rect.left
        } else {
            let current = x as f64;
            let left = current + (rect.left - visible.left) as f64;
            visible.left + reveal_axis(axis, current, left, rect.width(), visible.width(), changed)
        };
        let top = if header.is_some() {
            rect.top
        } else if let NodeKind::List(list) = &mut node.kind {
            let index = list.row_index(position)?;
            let inset = rect.top - content.top;
            list.reveal_row(visible, index, inset, rect.height(), changed)?
        } else {
            let top = y + (rect.top - visible.top) as f64;
            let axis = node.scroller_mut(Axis::Vertical).unwrap();
            visible.top + reveal_axis(axis, y, top, rect.height(), visible.height(), changed)
        };
        Some(intersect(
            visible,
            Rect::from_xywh(left, top, rect.width(), rect.height()),
        ))
    }

    fn bounds(&self, node: &mut Node, clip: Rect, changed: &mut bool) -> Option<Rect> {
        match *self {
            Self::Bounds => Some(node.bounds),
            Self::Text(rect) => Some(rect),
            Self::Row(index) => {
                let NodeKind::List(list) = &mut node.kind else {
                    return None;
                };
                let visible = intersect(clip, list.scroll.viewport);
                if layout::is_empty(visible) {
                    return None;
                }
                let height = list.row_height;
                let top = list.reveal_row(visible, index, 0.0, height, changed)?;
                Some(intersect(
                    visible,
                    Rect::from_xywh(visible.left, top, visible.width(), height),
                ))
            }
        }
    }
}

fn clip_to_slot(rect: Rect, slot: Option<Rect>) -> Option<Rect> {
    let rect = slot.map_or(rect, |slot| intersect(slot, rect));
    (!layout::is_empty(rect)).then_some(rect)
}

impl ListState {
    /// Virtual rows are placed from their index, not their rounded bounds.
    fn reveal_row(
        &mut self,
        visible: Rect,
        index: usize,
        inset: f32,
        height: f32,
        changed: &mut bool,
    ) -> Option<f32> {
        let current = self.scroll.offset;
        let top = index as f64 * self.row_height as f64 + inset as f64
            - (visible.top - self.scroll.viewport.top) as f64;
        let max = self.scroll.max_offset(self.extent());
        if top >= max + visible.height() as f64 || top + height as f64 <= 0.0 {
            return None;
        }
        let axis = (&mut self.scroll.offset, &mut self.scroll.glide, max);
        Some(visible.top + reveal_axis(axis, current, top, height, visible.height(), changed))
    }
}

fn set_offset(offset: &mut f64, glide: &mut Option<Glide>, target: f64) -> bool {
    *glide = None;
    let changed = target != *offset;
    *offset = target;
    changed
}

impl WindowState {
    pub(super) fn reveal_text_rect(&mut self, id: NodeId, rect: Rect) {
        self.reveal_target(id, Reveal::Text(rect));
    }

    fn reveal_target(&mut self, id: NodeId, target: Reveal) {
        // Without area the window is not laid out, so its geometry is from before the view.
        if !self.has_area() {
            return;
        }
        let root = self.root.as_mut().unwrap();
        let client = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
        self.stale_layout |= root.reveal(id, target, client);
    }

    /// Changes a list's or scroll view's offset along an axis against its current layout. A
    /// wheel glides when `animate` allows it.
    pub(super) fn scroll(&mut self, id: NodeId, axis: Axis, scroll: Scroll, animate: bool) {
        if let Scroll::Reveal(index) = scroll {
            return self.reveal_target(id, Reveal::Row(index));
        }
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let viewport = node.viewport_length(axis);
        let line = match (&node.kind, axis) {
            (NodeKind::List(list), Axis::Vertical) => list.row_height as f64,
            _ => theme::SCROLL_LINE as f64,
        };
        let Some((offset, glide, max)) = node.scroller_mut(axis) else {
            return;
        };
        if let Scroll::Wheel(distance) = scroll {
            let current = glide.map_or(*offset, |glide| glide.to);
            let target = (current + distance).clamp(0.0, max);
            if target == current {
                return;
            }
            // Layout finds a glide and requests the frame that starts it.
            if animate {
                *glide = Some(Glide {
                    from: *offset,
                    to: target,
                    start: None,
                });
            } else {
                *offset = target;
            }
            self.stale_layout = true;
            return;
        }
        // Keyboard, scrollbar, and reveal moves are immediate.
        let target = match scroll {
            Scroll::Wheel(_) | Scroll::Reveal(_) => unreachable!(),
            Scroll::By(distance) => *offset + distance,
            Scroll::To(offset) => offset,
            Scroll::Percent(percent) => max * percent / 100.0,
            Scroll::Lines(lines) => *offset + lines * line,
            Scroll::Pages(pages) => *offset + pages * viewport as f64,
        };
        self.stale_layout |= set_offset(offset, glide, target.clamp(0.0, max));
    }
}

impl<C: Component> Ui<C> {
    /// Scrolls every scroll view containing a node, innermost first, until the node is in view
    /// or as much of it as fits, starting from its top. A text area taller than its view is
    /// left where it is if any of it shows, as the reader placed it, and otherwise shows its
    /// caret line rather than its first. A list reveals its selected row, which holds
    /// its focus for assistive technology.
    pub(super) fn reveal(&mut self, w: usize, id: NodeId) {
        let Some(root) = self.windows[w].root.as_ref() else {
            return;
        };
        let Some(node) = root.find(id) else {
            return;
        };
        if let NodeKind::TextField(field) = &node.kind
            && field.multiline
            && let Some(shown) = shown_tall(root, id, node.bounds)
        {
            if !shown {
                let caret = field.display_caret();
                self.reveal_text(w, id, caret..caret);
            }
            return;
        }
        let target = match &node.kind {
            NodeKind::List(list) if let Some(index) = list.selected => Reveal::Row(index),
            _ => Reveal::Bounds,
        };
        self.windows[w].reveal_target(id, target);
    }
}

/// The innermost scroll view and the height available above its horizontal scrollbar.
pub(super) fn paging_view(root: &Node, id: NodeId) -> Option<(NodeId, f32)> {
    layer_ancestors(&root.path(id)?).find_map(|(node, _)| match &node.kind {
        NodeKind::Scroll(view) => Some((node.id, view.scroll.viewport.height())),
        _ => None,
    })
}

/// For `rect`, the bounds of node `id`, taller than a list or scroll view around it, whether
/// part of it shows through all of them; `None` if it fits in each. Views are taken innermost
/// first, as [`WindowState::reveal_target`] scrolls them: a pinned list header is clipped to the
/// band above the rows, as it is painted, though the list does not scroll it down, and views
/// around a popup do not clip its content.
fn shown_tall(root: &Tree, id: NodeId, rect: Rect) -> Option<bool> {
    let mut tall = false;
    let mut shown = rect;
    for (node, child) in layer_ancestors(&root.path(id)?) {
        if let Some(band) = header_band(node, child) {
            shown = intersect(shown, band);
        } else if let Some((scroll, _)) = node.scroll() {
            tall |= rect.height() > scroll.viewport.height();
            shown = intersect(shown, scroll.viewport);
        }
    }
    tall.then_some(shown.left < shown.right && shown.top < shown.bottom)
}

/// Move as little as possible, aligning the start if the target does not fit. Return its
/// new position relative to the visible edge. The arranged offset can be rounded to pixels.
fn reveal_axis(
    (offset, glide, max): (&mut f64, &mut Option<Glide>, f64),
    current: f64,
    start: f64,
    length: f32,
    viewport: f32,
    changed: &mut bool,
) -> f32 {
    let end = start + length as f64;
    let target = if start < current || length > viewport {
        start
    } else if end > current + viewport as f64 {
        end - viewport as f64
    } else {
        current
    }
    .clamp(0.0, max);
    if target == current {
        // An outer view may show only this region. Stop the glide without writing
        // the pixel-rounded position back to the stored offset.
        *glide = None;
    } else {
        *changed |= set_offset(offset, glide, target);
    }
    (start - target) as f32
}
