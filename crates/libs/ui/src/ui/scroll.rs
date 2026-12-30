use super::*;

/// Each ancestor and the child containing the target, innermost first. A popup's
/// content is independent of the views around its anchor.
fn layer_ancestors<'a>(path: &[&'a Node]) -> impl Iterator<Item = (&'a Node, &'a Node)> {
    path.windows(2)
        .rev()
        .map(|pair| (pair[0], pair[1]))
        .take_while(|(node, child)| {
            node.popup_content()
                .is_none_or(|content| content.id != child.id)
        })
}

fn link_bounds(node: &Node, index: usize) -> Option<Rect> {
    let NodeKind::Label { text, links, .. } = &node.kind else {
        return None;
    };
    Some(Text::link_bounds(
        node.bounds,
        text.built()?,
        links.get(index)?.range.clone(),
    ))
}

impl WindowState {
    /// Keep a fully visible keyboard stop in view on shrink. A user may have scrolled away
    /// from it. Text fields reveal their caret and lists manage their own selection.
    pub(super) fn visible_keyboard_target(&self) -> Option<NodeId> {
        let id = self.input.focused()?;
        if !self.input.shows_focus(id) {
            return None;
        }
        let path = self.root.as_ref()?.path(id)?;
        let target = path.last()?;
        let rect = match target.kind {
            NodeKind::Stack(..) => target.bounds,
            _ => link_bounds(target, self.input.focused_link())?,
        };
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let mut scrolling = false;
        for (ancestor, child) in layer_ancestors(&path) {
            if child.clip.is_some_and(|clip| intersect(rect, clip) != rect) {
                return None;
            }
            let viewport = match &ancestor.kind {
                NodeKind::Scroll(view) => view.scroll.viewport,
                NodeKind::List(list) if list.header && ancestor.children[0].id == child.id => {
                    list.header_band(ancestor.bounds)
                }
                NodeKind::List(list) => list.scroll.viewport,
                _ => continue,
            };
            if intersect(rect, viewport) != rect {
                return None;
            }
            scrolling = true;
        }
        scrolling.then_some(id)
    }

    /// Scrolls every scroll view containing a node, innermost first, until `rect`, a region of
    /// the node, is in view or as much of it as fits, starting from its top.
    pub(super) fn reveal_rect(&mut self, id: NodeId, mut rect: Rect) {
        // Without area the window is not laid out, so its geometry is from before the view.
        if !self.has_area() {
            return;
        }
        let root = self.root.as_mut().unwrap();
        let Some(path) = root.path(id) else {
            return;
        };
        let ancestors: Vec<_> = layer_ancestors(&path)
            .filter(|(node, _)| node.scroll().is_some())
            .map(|(node, child)| (node.id, child.id))
            .collect();
        for (ancestor, within) in ancestors {
            let node = root.find_mut(ancestor).unwrap();
            if let NodeKind::List(list) = &mut node.kind {
                let position = node.children.iter().position(|child| child.id == within);
                let position = position.unwrap();
                let viewport = list.scroll.viewport;
                // The header and rows scroll horizontally together.
                let content = node.children[position].bounds;
                self.stale_layout |= reveal_x(&mut list.scroll, content, &mut rect);
                if list.header && position == 0 {
                    // The list does not scroll its header down, so only the part in the band
                    // above the rows, where it is painted, can be shown; the band if none is.
                    let band = list.header_band(node.bounds);
                    let top = rect.top.clamp(band.top, band.bottom);
                    let bottom = rect.bottom.clamp(band.top, band.bottom);
                    rect = if top < bottom {
                        Rect::new(rect.left, top, rect.right, bottom)
                    } else {
                        Rect::new(rect.left, band.top, rect.right, band.bottom)
                    };
                    continue;
                }
                let index = list.row_index(position).unwrap();
                // Rows are placed from their index, so the target is found in content
                // coordinates rather than from rounded bounds.
                let top = index as f64 * list.row_height as f64 + (rect.top - content.top) as f64;
                let extent = list.extent();
                let scroll = &mut list.scroll;
                let offset = reveal_offset(scroll.offset, viewport.height(), top, rect.height());
                let offset = offset.clamp(0.0, scroll.max_offset(extent));
                if offset != scroll.offset {
                    scroll.glide = None;
                    scroll.offset = offset;
                    self.stale_layout = true;
                }
                let top = viewport.top + (top - offset) as f32;
                rect = Rect::new(rect.left, top, rect.right, top + rect.height());
                continue;
            }
            let NodeKind::Scroll(view) = &mut node.kind else {
                continue;
            };
            let scroll = &mut view.scroll;
            let viewport = scroll.viewport;
            let content = node.children[0].bounds;
            if view.horizontal {
                self.stale_layout |= reveal_x(scroll, content, &mut rect);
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
            let offset = offset.clamp(0.0, scroll.max_offset(view.extent as f64));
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
                        list.scroll.offset,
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
    pub(super) fn reveal(&mut self, w: usize, id: NodeId, link: Option<usize>) {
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
        // Layout snaps the scrolled content to pixels. Round out so it cannot clip the link.
        let rect = link
            .and_then(|index| link_bounds(node, index))
            .map_or(node.bounds, |bounds| {
                layout::covering_pixels(bounds, self.windows[w].scale)
            });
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
    layer_ancestors(&root.path(id)?).find_map(|(node, _)| match &node.kind {
        NodeKind::Scroll(view) => Some((node.id, view.scroll.viewport.height())),
        _ => None,
    })
}

/// For `rect`, the bounds of node `id`, taller than a list or scroll view around it, whether
/// part of it shows through all of them; `None` if it fits in each. Views are taken innermost
/// first, as [`WindowState::reveal_rect`] scrolls them: a pinned list header is clipped to the
/// band above the rows, as it is painted, though the list does not scroll it down, and views
/// around a popup do not clip its content.
fn shown_tall(root: &Tree, id: NodeId, rect: Rect) -> Option<bool> {
    let mut tall = false;
    let mut shown = rect;
    for (node, child) in layer_ancestors(&root.path(id)?) {
        if let NodeKind::List(list) = &node.kind
            && list.header
            && node.children[0].id == child.id
        {
            shown = intersect(shown, list.header_band(node.bounds));
        } else if let Some((scroll, _)) = node.scroll() {
            tall |= rect.height() > scroll.viewport.height();
            shown = intersect(shown, scroll.viewport);
        }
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
fn reveal_x(scroll: &mut ScrollState, content: Rect, rect: &mut Rect) -> bool {
    let viewport = scroll.viewport;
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
    let target = target.clamp(0.0, scroll.max_offset_x());
    if target == current {
        return false;
    }
    scroll.glide_x = None;
    scroll.offset_x = target;
    *rect = rect.offset(-(target - current) as f32, 0.0);
    true
}
