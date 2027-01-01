use super::*;

/// A popup's content is independent of the views around its anchor.
fn layer<'a>(path: &'a [&Node]) -> &'a [&'a Node] {
    let popup = path.array_windows().rposition(|[node, child]| {
        node.popup_content()
            .is_some_and(|content| content.id == child.id)
    });
    &path[popup.map_or(0, |i| i + 1)..]
}

/// Clip to the slots that move with the target. An enclosing scroll view can still
/// move it, so its current intersection is not a limit on the reveal.
fn exposed(path: &[&Node], mut rect: Rect, window: Rect) -> Rect {
    for (i, node) in path.iter().rev().enumerate() {
        if i != 0 && node.scroll().is_some() {
            return rect;
        }
        if let Some(slot) = node.clip {
            rect = intersect(rect, slot);
        }
    }
    intersect(rect, window)
}

/// Each scrolling ancestor, the child holding the target and the exposed viewport,
/// innermost first.
fn views<'a>(path: &'a [&Node], window: Rect) -> impl Iterator<Item = (&'a Node, &'a Node, Rect)> {
    path.array_windows()
        .enumerate()
        .rev()
        .filter_map(move |(i, &[node, child])| {
            let viewport = match &node.kind {
                NodeKind::List(list) if list.header && node.children[0].id == child.id => {
                    list.header_band(node.bounds)
                }
                _ => node.scroll()?.0.viewport,
            };
            Some((node, child, exposed(&path[..=i], viewport, window)))
        })
}

impl WindowState {
    /// Scrolls every scroll view containing a node, innermost first, until `rect`, a region of
    /// the node, is in view or as much of it as fits, starting from its top.
    pub(super) fn reveal_rect(&mut self, id: NodeId, mut rect: Rect) {
        // Without area the window is not laid out, so its geometry is from before the view.
        if !self.has_area() {
            return;
        }
        let window = Rect::from_xywh(0.0, 0.0, self.size.x, self.size.y);
        let root = self.root.as_mut().unwrap();
        let Some(path) = root.path(id) else {
            return;
        };
        let path = layer(&path);
        let target = path.last().unwrap();
        // An empty element can mark a scroll position. Only stop when clipping
        // removes a target's height, not when it started with none.
        let marker = rect.height() == 0.0;
        rect = exposed(path, rect, window);
        // A caret can have zero width. If a slot hides its line, show the part of
        // the field the slot can paint instead.
        if !marker
            && rect.height() <= 0.0
            && matches!(&target.kind, NodeKind::TextField(field) if field.multiline)
        {
            rect = exposed(path, target.bounds, window);
        }
        // Release the path borrow before scrolling. Only nested views need a buffer.
        let mut ancestors =
            views(path, window).map(|(node, child, viewport)| (node.id, child.id, viewport));
        let inner = ancestors.next();
        let outer: Vec<_> = ancestors.collect();
        for (ancestor, within, viewport) in inner.into_iter().chain(outer) {
            if layout::is_empty(viewport) || (!marker && rect.height() <= 0.0) {
                return;
            }
            let node = root.find_mut(ancestor).unwrap();
            if let NodeKind::List(list) = &mut node.kind {
                let position = node.children.iter().position(|child| child.id == within);
                let position = position.unwrap();
                // The header and rows scroll horizontally together.
                let content = node.children[position].bounds;
                self.stale_layout |= reveal_x(&mut list.scroll, content, &mut rect);
                if list.header && position == 0 {
                    // The list does not scroll its header down, so only the part in the band
                    // above the rows, where it is painted, can be shown; the band if none is.
                    rect = intersect(rect, viewport);
                    if rect.height() <= 0.0 {
                        rect.top = viewport.top;
                        rect.bottom = viewport.bottom;
                    }
                    continue;
                }
                let index = list.row_index(position).unwrap();
                let row = list.row_start(index);
                let inset = rect.top - content.top;
                let extent = list.extent();
                let scroll = &mut list.scroll;
                self.stale_layout |=
                    reveal_y(scroll, extent, viewport, row + inset as f64, rect.height());
                let top = scroll.content_top(row) + inset;
                rect = intersect(
                    Rect::new(rect.left, top, rect.right, top + rect.height()),
                    viewport,
                );
                continue;
            }
            let NodeKind::Scroll(view) = &mut node.kind else {
                continue;
            };
            let scroll = &mut view.scroll;
            let content = node.children[0].bounds;
            if view.horizontal {
                self.stale_layout |= reveal_x(scroll, content, &mut rect);
            }
            let pending = scroll.place_y(content, 0.0, rect);
            let top = (rect.top - content.top) as f64;
            let start = top - (viewport.top - scroll.viewport.top) as f64;
            if pending.top >= viewport.top && pending.bottom <= viewport.bottom {
                // Preserve a fractional glide unless it would carry the target out of view.
                if scroll.glide.is_none_or(|glide| {
                    reveal_offset(glide.to, viewport.height(), start, rect.height()) == glide.to
                }) {
                    rect = intersect(pending, viewport);
                    continue;
                }
                scroll.glide = None;
            }
            if reveal_y(scroll, view.extent as f64, viewport, top, rect.height()) {
                self.stale_layout = true;
                // A virtual panel may grow when it builds the destination. Keep the target
                // in view rather than following the newly measured end past it.
                view.anchor = (!marker && scroll.offset == scroll.max_offset(view.extent as f64))
                    .then_some(ScrollAnchor {
                        offset: start,
                        following: false,
                    });
            }
            rect = intersect(scroll.place_y(content, 0.0, rect), viewport);
        }
    }

    /// Changes a list's or scroll view's offset along an axis against its current layout. A
    /// wheel glides when `animate` allows it.
    pub(super) fn scroll(&mut self, id: NodeId, axis: Axis, scroll: Scroll, animate: bool) {
        let Some(node) = self.root.as_mut().and_then(|root| root.find_mut(id)) else {
            return;
        };
        let viewport = node.viewport_length(axis);
        let (line, reveal) = match (&node.kind, axis) {
            (NodeKind::List(list), Axis::Vertical) => (
                list.row_height as f64,
                match scroll {
                    Scroll::Reveal(index) => {
                        if index >= list.count {
                            return;
                        }
                        let top = list.row_start(index);
                        let height = (list.row_start(index + 1) - top) as f32;
                        if height <= 0.0 {
                            return;
                        }
                        Some(reveal_offset(list.scroll.offset, viewport, top, height))
                    }
                    _ => None,
                },
            ),
            _ => (theme::SCROLL_LINE as f64, None),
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
        *glide = None;
        let target = match scroll {
            Scroll::Wheel(_) => return,
            Scroll::By(distance) => *offset + distance,
            Scroll::To(offset) => offset,
            Scroll::Percent(percent) => max * percent / 100.0,
            Scroll::Lines(lines) => *offset + lines * line,
            Scroll::Pages(pages) => *offset + pages * viewport as f64,
            Scroll::Reveal(_) => match reveal {
                Some(target) => target,
                None => return,
            },
        };
        let target = target.clamp(0.0, max);
        if target != *offset {
            *offset = target;
            self.stale_layout = true;
        }
    }
}

impl<C: Component> Ui<C> {
    /// Scrolls every scroll view containing a node, innermost first, until the node is in view
    /// or as much of it as fits, starting from its top. A text area taller than its view is
    /// left where it is if any of it shows, as the reader placed it, and otherwise shows its
    /// caret line rather than its first. A list also scrolls to its selected row, which holds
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
            && let Some(shown) = shown_tall(root, id, node.bounds, self.windows[w].size)
        {
            if !shown {
                let caret = field.display_caret();
                self.reveal_text(w, id, caret..caret);
            }
            return;
        }
        let rect = node.bounds;
        let selected = match &node.kind {
            NodeKind::List(list) => list.selected,
            _ => None,
        };
        self.windows[w].reveal_rect(id, rect);
        if let Some(index) = selected {
            self.windows[w].scroll(id, Axis::Vertical, Scroll::Reveal(index), false);
        }
    }
}

/// The innermost scroll view and the height available above its horizontal scrollbar.
pub(super) fn paging_view(root: &Node, id: NodeId) -> Option<(NodeId, f32)> {
    layer(&root.path(id)?)
        .array_windows()
        .rev()
        .find_map(|[node, _]| match &node.kind {
            NodeKind::Scroll(view) => Some((node.id, view.scroll.viewport.height())),
            _ => None,
        })
}

/// Whether a tall editor shows through all its clips at the pending offsets.
/// `None` if it fits in each exposed viewport.
fn shown_tall(root: &Tree, id: NodeId, rect: Rect, size: Vector2) -> Option<bool> {
    let window = Rect::from_xywh(0.0, 0.0, size.x, size.y);
    let path = root.path(id)?;
    let path = layer(&path);
    let mut tall = false;
    let mut shown = exposed(path, rect, window);
    for (node, child, viewport) in views(path, window) {
        let (scroll, row) = match &node.kind {
            NodeKind::Scroll(view) => (&view.scroll, Some(0.0)),
            NodeKind::List(list) if list.header && node.children[0].id == child.id => {
                (&list.scroll, None)
            }
            NodeKind::List(list) => {
                let position = node.children.iter().position(|c| c.id == child.id)?;
                let row = list.row_start(list.row_index(position)?);
                (&list.scroll, Some(row))
            }
            _ => continue,
        };
        shown = scroll.place_x(child.bounds, shown);
        if let Some(row) = row {
            tall |= rect.height() > viewport.height();
            shown = scroll.place_y(child.bounds, row, shown);
        }
        shown = intersect(shown, viewport);
    }
    tall.then_some(!layout::is_empty(shown))
}

/// Aim for the exposed part of the viewport without changing the layout's scroll range.
fn reveal_y(scroll: &mut ScrollState, extent: f64, viewport: Rect, top: f64, height: f32) -> bool {
    let top = top - (viewport.top - scroll.viewport.top) as f64;
    let offset = reveal_offset(scroll.offset, viewport.height(), top, height)
        .clamp(0.0, scroll.max_offset(extent));
    if offset == scroll.offset {
        return false;
    }
    scroll.glide = None;
    scroll.offset = offset;
    true
}

/// The offset that shows a region at `top` of content, `height` tall, in a viewport at `offset`:
/// unchanged if it is in view, otherwise moved the least distance, starting from its top when it
/// does not fit.
pub(super) fn reveal_offset(offset: f64, viewport: f32, top: f64, height: f32) -> f64 {
    let bottom = top + height as f64;
    if top < offset || height > viewport {
        top
    } else if bottom > offset + viewport as f64 {
        bottom - viewport as f64
    } else {
        offset
    }
}

/// Scrolls a viewport horizontally the least distance that shows `rect`, unless `rect` spans
/// the viewport, as a whole list row or the lines of a wrapped text area do.
fn reveal_x(scroll: &mut ScrollState, content: Rect, rect: &mut Rect) -> bool {
    let viewport = scroll.viewport;
    let arranged = *rect;
    *rect = scroll.place_x(content, arranged);
    if (rect.left <= viewport.left && rect.right >= viewport.right)
        || (rect.left >= viewport.left && rect.right <= viewport.right)
    {
        return false;
    }
    let left = (arranged.left - content.left) as f64;
    let target = reveal_offset(scroll.offset_x, viewport.width(), left, arranged.width())
        .clamp(0.0, scroll.max_offset_x());
    if target == scroll.offset_x {
        return false;
    }
    scroll.glide_x = None;
    scroll.offset_x = target;
    *rect = scroll.place_x(content, arranged);
    true
}
