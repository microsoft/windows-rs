use super::*;

impl WindowState {
    /// Scrolls every scroll view containing a node, innermost first, until `rect`, a region of
    /// the node, is in view or as much of it as fits, starting from its top.
    pub(super) fn reveal_rect(&mut self, id: NodeId, mut rect: Rect) {
        // Without area the window is not laid out, so its geometry is from before the view.
        if self.size.x <= 0.0 || self.size.y <= 0.0 {
            return;
        }
        let root = self.root.as_mut().unwrap();
        let Some(ancestors) = root.ancestors(id) else {
            return;
        };
        let mut child = id;
        for ancestor in ancestors.into_iter().rev() {
            let node = root.find_mut(ancestor).unwrap();
            let within = std::mem::replace(&mut child, ancestor);
            // Popup content is placed over the window, so scroll views around the popup do not
            // move it.
            if node
                .popup_content()
                .is_some_and(|content| content.id == within)
            {
                break;
            }
            if let NodeKind::List(list) = &mut node.kind {
                let position = node.children.iter().position(|child| child.id == within);
                let position = position.unwrap();
                let viewport = list.viewport;
                // The header and rows scroll horizontally together.
                let max = list.max_offset_x();
                let content = node.children[position].bounds;
                if reveal_x(
                    &mut list.offset_x,
                    &mut list.glide_x,
                    max,
                    viewport,
                    content,
                    &mut rect,
                ) {
                    self.stale_layout = true;
                }
                let Some(row) = position.checked_sub(list.header as usize) else {
                    // The list does not scroll its header down, so only the part in the band
                    // above the rows, where it is painted, can be shown; the band if none is.
                    let (band_top, band_bottom) = (node.bounds.top, viewport.top);
                    let top = rect.top.clamp(band_top, band_bottom);
                    let bottom = rect.bottom.clamp(band_top, band_bottom);
                    rect = if top < bottom {
                        Rect::new(rect.left, top, rect.right, bottom)
                    } else {
                        Rect::new(rect.left, band_top, rect.right, band_bottom)
                    };
                    continue;
                };
                // Rows are placed from their index, so the target is found in content
                // coordinates rather than from rounded bounds.
                let index = list.realized.clone().unwrap().start + row;
                let row_top = node.children[position].bounds.top;
                let top = index as f64 * list.row_height as f64 + (rect.top - row_top) as f64;
                let offset = reveal_offset(list.offset, viewport.height(), top, rect.height());
                let offset = offset.clamp(0.0, list.max_offset());
                if offset != list.offset {
                    list.glide = None;
                    list.offset = offset;
                    self.stale_layout = true;
                }
                let top = viewport.top + (top - offset) as f32;
                rect = Rect::new(rect.left, top, rect.right, top + rect.height());
                continue;
            }
            let NodeKind::Scroll(scroll) = &mut node.kind else {
                continue;
            };
            let viewport = scroll.viewport;
            let content = node.children[0].bounds;
            if scroll.horizontal {
                let max = scroll.max_offset_x();
                if reveal_x(
                    &mut scroll.offset_x,
                    &mut scroll.glide_x,
                    max,
                    viewport,
                    content,
                    &mut rect,
                ) {
                    self.stale_layout = true;
                }
            }
            // The content's arranged position, rounded to pixels, rather than the stored offset,
            // so `rect` and the offset agree.
            let current = (viewport.top - content.top) as f64;
            let offset = if rect.top < viewport.top || rect.height() > viewport.height() {
                current + (rect.top - viewport.top) as f64
            } else if rect.bottom > viewport.bottom {
                current + (rect.bottom - viewport.bottom) as f64
            } else {
                continue;
            };
            let offset = offset.clamp(0.0, scroll.max_offset());
            let delta = (offset - current) as f32;
            if offset != scroll.offset {
                scroll.glide = None;
                scroll.offset = offset;
                rect = rect.offset(0.0, -delta);
                self.stale_layout = true;
            }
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
                    Scroll::Reveal(index) => Some(reveal_offset(
                        list.offset,
                        viewport,
                        index as f64 * list.row_height as f64,
                        list.row_height,
                    )),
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
            if animate {
                *glide = Some(Glide {
                    from: *offset,
                    to: target,
                    start: None,
                });
                self.gliding = true;
                return;
            }
            *offset = target;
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
    /// Moves gliding viewports to their offsets for the current time.
    pub(super) fn glide(&mut self, w: usize) {
        fn walk(node: &mut Node, now: Option<Instant>, active: &mut bool) -> bool {
            let mut moved = false;
            for axis in [Axis::Horizontal, Axis::Vertical] {
                if let Some((offset, glide, max)) = node.scroller_mut(axis)
                    && let Some(state) = glide
                {
                    let (next, done) = now.map_or((state.to, true), |now| state.step(now));
                    if done {
                        *glide = None;
                    } else {
                        *active = true;
                    }
                    // The content can shrink during a glide.
                    let next = next.clamp(0.0, max);
                    if next != *offset {
                        *offset = next;
                        moved = true;
                    }
                }
            }
            for child in &mut node.children {
                moved |= walk(child, now, active);
            }
            moved
        }
        // Turning animation off finishes glides at once.
        let now = self.animate.then(|| self.executor.now());
        let mut active = false;
        if let Some(root) = self.windows[w].root.as_mut()
            && walk(root, now, &mut active)
        {
            self.windows[w].stale_layout = true;
            self.layout(w);
        }
        self.windows[w].gliding = active;
    }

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
            && let Some(shown) = shown_tall(root, id, node.bounds)
        {
            if !shown {
                let caret = field.display_caret();
                self.reveal_text(w, id, caret..caret);
            }
            return;
        }
        let rect = node.bounds;
        let selected = match &node.kind {
            NodeKind::List(list) => list.selected.filter(|index| *index < list.count),
            _ => None,
        };
        self.windows[w].reveal_rect(id, rect);
        if let Some(index) = selected {
            self.windows[w].scroll(id, Axis::Vertical, Scroll::Reveal(index), false);
        }
    }
}

/// The innermost scroll view that moves a node. Scroll views around a popup do not move its
/// content.
pub(super) fn scroll_ancestor(root: &Node, id: NodeId) -> Option<NodeId> {
    let ancestors = root.ancestors(id)?;
    let mut child = id;
    for ancestor in ancestors.into_iter().rev() {
        let node = root.find(ancestor)?;
        let within = std::mem::replace(&mut child, ancestor);
        if node
            .popup_content()
            .is_some_and(|content| content.id == within)
        {
            return None;
        }
        if let NodeKind::Scroll(_) = node.kind {
            return Some(ancestor);
        }
    }
    None
}

/// For `rect`, the bounds of node `id`, taller than a list or scroll view around it, whether
/// part of it shows through all of them; `None` if it fits in each. Views are taken innermost
/// first, as [`WindowState::reveal_rect`] scrolls them: a pinned list header is clipped to the
/// band above the rows, as it is painted, though the list does not scroll it down, and views
/// around a popup do not clip its content.
pub(super) fn shown_tall(root: &Node, id: NodeId, rect: Rect) -> Option<bool> {
    let mut child = id;
    let mut tall = false;
    let mut shown = rect;
    for ancestor in root.ancestors(id)?.into_iter().rev() {
        let node = root.find(ancestor).unwrap();
        let within = std::mem::replace(&mut child, ancestor);
        if node
            .popup_content()
            .is_some_and(|content| content.id == within)
        {
            break;
        }
        let view = match &node.kind {
            NodeKind::List(list) => {
                let Some(position) = node.children.iter().position(|child| child.id == within)
                else {
                    continue;
                };
                let viewport = list.viewport;
                if position < list.header as usize {
                    (
                        Rect::new(
                            node.bounds.left,
                            node.bounds.top,
                            node.bounds.right,
                            viewport.top,
                        ),
                        false,
                    )
                } else {
                    (viewport, true)
                }
            }
            NodeKind::Scroll(scroll) => (scroll.viewport, true),
            _ => continue,
        };
        let (view, scrolls) = view;
        tall |= scrolls && rect.height() > view.height();
        shown = Rect::new(
            shown.left.max(view.left),
            shown.top.max(view.top),
            shown.right.min(view.right),
            shown.bottom.min(view.bottom),
        );
    }
    tall.then_some(shown.left < shown.right && shown.top < shown.bottom)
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
/// the viewport, as a whole list row or the lines of a wrapped text area do, and moves `rect`
/// with the content. The current offset comes from `content`, the arranged bounds of the child
/// holding `rect`, rounded to pixels, so `rect` and the offset agree. Returns whether the offset
/// changed.
fn reveal_x(
    offset: &mut f64,
    glide: &mut Option<Glide>,
    max: f64,
    viewport: Rect,
    content: Rect,
    rect: &mut Rect,
) -> bool {
    let current = (viewport.left - content.left) as f64;
    let target = if rect.left <= viewport.left && rect.right >= viewport.right {
        current
    } else if rect.left < viewport.left || rect.width() > viewport.width() {
        current + (rect.left - viewport.left) as f64
    } else if rect.right > viewport.right {
        current + (rect.right - viewport.right) as f64
    } else {
        current
    };
    let target = target.clamp(0.0, max);
    if target == current {
        return false;
    }
    *glide = None;
    *offset = target;
    *rect = rect.offset(-(target - current) as f32, 0.0);
    true
}
