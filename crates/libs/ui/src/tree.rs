use super::*;
use std::cell::OnceCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId(pub u64);

pub(crate) struct Node {
    pub id: NodeId,
    pub key: Option<ElementKey>,
    /// The id that [Context::focus] requests find.
    pub tag: Option<&'static str>,
    /// The handle that requests made with it find.
    pub handle: Option<FocusHandle>,
    /// Whether the node and all its ancestors are enabled.
    pub enabled: bool,
    pub behaviors: Behaviors,
    pub tooltip: Option<String>,
    pub access_key: Option<char>,
    pub key_tip: KeyTipPlacement,
    pub role: Option<Role>,
    pub access: Option<Box<Access>>,
    pub width: Length,
    pub height: Length,
    pub min_width: f32,
    pub min_height: f32,
    pub max_width: f32,

    pub kind: NodeKind,
    pub children: Vec<Self>,
    pub desired: Vector2,
    pub bounds: Rect,
    /// The slot the parent gave, when the node keeps an explicit or minimum size larger than it.
    /// Drawing and input are clipped to it.
    pub clip: Option<Rect>,
}

pub(crate) enum NodeKind {
    /// A stack and the transition between its interaction styles, which paint steps: only
    /// paint reads it.
    Stack(StackProps, Cell<Fade>),
    Panel(Box<dyn Erased>),
    Label {
        text: Text,
        color: Option<Color>,
        links: Vec<Link>,
    },
    List(ListState),
    TextField(Box<FieldState>),
    Scroll(ScrollViewState),
    /// An anchor child, followed by a content child while open.
    Popup(PopupState),
    /// An image and where it is drawn, in whole pixels, as last arranged.
    Image {
        source: ImageSource,
        stretch: Stretch,
        drawn: Rect,
    },
    /// The callback that paints a drawing.
    Drawing(DrawingState),
}

pub(crate) struct DrawingState {
    pub draw: DrawingContent,
    pub retained: Retained,
}

/// Resources a backend keeps for a drawing between paints, such as an offscreen image. They are
/// kept while the drawing is declared, as Win2D keeps a control's resources while it is loaded,
/// and a paint that does not keep them again drops them.
#[derive(Default)]
pub(crate) struct Retained {
    pub resources: Cell<Option<Box<DrawingTarget>>>,
    /// Whether the drawing was declared again since it was last painted.
    pub declared: Cell<bool>,
    /// When the drawing was first painted.
    pub shown: Cell<Option<Instant>>,
}

#[derive(Default)]
pub(crate) struct PopupState {
    pub open: bool,
    /// Whether this is a modal overlay: open while declared, centered over a scrim, and closed
    /// only by removing its declaration.
    pub modal: bool,
    /// Whether a context request in the anchor opens it.
    pub context: bool,
    /// Where a context request opened it: a point, as an empty rectangle, or the focused element.
    /// The content is placed against this rather than the anchor.
    pub at: Option<Rect>,
    /// Whether the content is placed beside the anchor.
    pub side: bool,
    /// What Escape invokes in a modal overlay.
    pub on_dismiss: Option<Callback<()>>,
    /// Receives open and close requests when the application decides.
    pub on_open: Option<Callback<bool>>,
}

#[derive(Default)]
pub(crate) struct ScrollViewState {
    pub scroll: ScrollState,
    pub horizontal: bool,
    pub follow_end: bool,
    pub anchor: Option<ScrollAnchor>,
    /// The height of the child as last arranged.
    pub extent: f32,
}

/// Keep the unclamped offset and the wheel's intent until the panel has its final height.
pub(crate) struct ScrollAnchor {
    pub offset: f64,
    pub following: bool,
}

/// A scrolling viewport over a scroll view's child or a list's rows.
#[derive(Default)]
pub(crate) struct ScrollState {
    pub offset: f64,
    pub glide: Option<Glide>,
    pub offset_x: f64,
    pub glide_x: Option<Glide>,
    pub extent_x: f32,
    /// The area below any pinned header and above any horizontal scrollbar.
    pub viewport: Rect,
    pub scale: f32,
}

impl ScrollState {
    pub fn max_offset(&self, extent: f64) -> f64 {
        (extent - self.viewport.height() as f64).max(0.0)
    }

    pub fn max_offset_x(&self) -> f64 {
        (self.extent_x as f64 - self.viewport.width() as f64).max(0.0)
    }

    /// The vertical scrollbar, over the right edge of the viewport.
    pub fn scrollbar(&self, extent: f64) -> Option<Scrollbar> {
        scrollbar(
            vertical_track(self.viewport),
            Axis::Vertical,
            extent,
            self.offset,
        )
    }

    /// The horizontal scrollbar, under the viewport.
    pub fn scrollbar_x(&self) -> Option<Scrollbar> {
        let viewport = self.viewport;
        let track = Rect::new(
            viewport.left,
            viewport.bottom,
            viewport.right,
            viewport.bottom + theme::SCROLLBAR_WIDTH,
        );
        scrollbar(track, Axis::Horizontal, self.extent_x as f64, self.offset_x)
    }
}

/// The track of a vertical scrollbar over the right edge of a viewport.
fn vertical_track(viewport: Rect) -> Rect {
    Rect::new(
        viewport.right - theme::SCROLLBAR_WIDTH,
        viewport.top,
        viewport.right,
        viewport.bottom,
    )
}

/// A wheel scroll easing a viewport's offset toward a target. Chained notches extend the target;
/// keyboard, scrollbar, and reveal moves are immediate and cancel the glide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glide {
    pub from: f64,
    pub to: f64,
    /// When the glide started, or `None` until the next tick.
    pub start: Option<Instant>,
}

impl Glide {
    pub const DURATION: Duration = Duration::from_millis(150);
    /// The longest wait between glide steps.
    pub const FRAME: Duration = Duration::from_millis(16);

    /// The offset at `now`, and whether the glide has finished. Ease-out cubic: fast at first,
    /// so the content responds to the wheel at once. The first step is one frame in, since the
    /// frame it draws is the first the wheel can change.
    pub fn step(&mut self, now: Instant) -> (f64, bool) {
        match ease_out(&mut self.start, now, Self::DURATION) {
            Some(eased) => (self.from + (self.to - self.from) * eased, false),
            None => (self.to, true),
        }
    }
}

/// The progress at `now` of an animation of `duration` that started at `start`, eased out
/// (cubic: fast at first), or `None` once it has finished. An animation whose `start` is not yet
/// set starts one frame before `now`, so the first frame it draws already moves.
fn ease_out(start: &mut Option<Instant>, now: Instant, duration: Duration) -> Option<f64> {
    let start = *start.get_or_insert(now.checked_sub(Glide::FRAME).unwrap_or(now));
    let t = (now - start).as_secs_f64() / duration.as_secs_f64();
    (t < 1.0).then(|| 1.0 - (1.0 - t).powi(3))
}

/// Scrollbar geometry for a track as long as the viewport along `axis`, or `None` when the
/// content fits. The same geometry is painted and published for hit testing.
pub(crate) fn scrollbar(track: Rect, axis: Axis, content: f64, offset: f64) -> Option<Scrollbar> {
    let (start, viewport) = match axis {
        Axis::Horizontal => (track.left, track.width()),
        Axis::Vertical => (track.top, track.height()),
    };
    let max_offset = (content - viewport as f64).max(0.0);
    if max_offset <= 0.0 || viewport <= 0.0 {
        return None;
    }
    let length = ((viewport as f64 / content) * viewport as f64) as f32;
    let length = length.clamp(theme::SCROLLBAR_THUMB_MIN.min(viewport), viewport);
    let from = start + ((offset / max_offset) as f32) * (viewport - length);
    let thumb = match axis {
        Axis::Horizontal => Rect::new(from, track.top, from + length, track.bottom),
        Axis::Vertical => Rect::new(track.left, from, track.right, from + length),
    };
    Some(Scrollbar {
        track,
        thumb,
        max_offset,
        axis,
    })
}

/// A group header sorts immediately before its first row, without taking a row index.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ListEntry {
    pub index: usize,
    pub part: ListPart,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ListPart {
    Header,
    Row,
}

impl ListEntry {
    fn header(index: usize) -> Self {
        Self {
            index,
            part: ListPart::Header,
        }
    }

    fn row(index: usize) -> Self {
        Self {
            index,
            part: ListPart::Row,
        }
    }
}

pub(crate) struct ListGroup {
    start: usize,
    key: Key,
    pub id: NodeId,
    pub title: String,
}

pub(crate) struct ListState {
    pub count: usize,
    pub row_height: f32,
    pub source: Box<ListRows>,
    pub selected: Option<usize>,
    pub on_select: Option<Callback<usize>>,
    pub on_invoke: Option<Callback<usize>>,
    pub tree: Option<TreeBuilder>,
    pub on_expand: Option<Callback<(usize, bool)>>,
    pub scroll: ScrollState,
    /// Whether the first child is the header rather than a row.
    pub header: bool,
    /// One entry per scrolling child, in list order, even across gaps.
    realized: Vec<ListEntry>,
    groups: Box<[ListGroup]>,
    current: bool,
}

impl ListState {
    /// Only built entries have a group here. A retained row can be many groups away
    /// from the visible ones.
    pub fn group(&self, index: usize) -> Option<&ListGroup> {
        let end = self.groups.partition_point(|group| group.start <= index);
        self.groups[..end].last()
    }

    fn realize_groups(&mut self, entries: &[ListEntry], ids: &mut Ids) {
        let Some(groups) = &self.source.groups else {
            self.groups = Box::default();
            return;
        };
        let mut next = 0;
        let starts = entries.iter().filter_map(move |entry| {
            if entry.index < next {
                return None;
            }
            let end = groups.starts.partition_point(|&i| i <= entry.index);
            next = groups.starts.get(end).copied().unwrap_or(usize::MAX);
            groups.starts[..end].last().copied()
        });
        if self.current
            && starts
                .clone()
                .eq(self.groups.iter().map(|group| group.start))
        {
            return;
        }
        // While scrolling, a retained start still names the same group. A new
        // declaration can move it, so match by key in either case.
        let mut previous = std::mem::take(&mut self.groups);
        let old = previous.iter().map(|g| (g.key, g.id)).collect();
        let mut take = match_siblings(old, |g| Some(g.0), "list group");
        self.groups = starts
            .map(|start| {
                let (key, title) = if self.current
                    && let Ok(i) = previous.binary_search_by_key(&start, |g| g.start)
                {
                    let group = &mut previous[i];
                    (group.key, std::mem::take(&mut group.title))
                } else {
                    (groups.build)(start)
                };
                let id = take(Some(key)).map_or_else(|| ids.next(), |(_, id)| id);
                ListGroup {
                    start,
                    key,
                    id,
                    title,
                }
            })
            .collect();
    }

    fn build_header(&self, index: usize) -> Element {
        let group = self.group(index).unwrap();
        let title = &group.title;
        let mut header: Element = row()
            .role(Role::Text)
            .name(title)
            .align(Align::Center)
            .padding_xy(Metric::ControlPaddingX, 0.0)
            .child(
                label("")
                    .span(span(title).semibold())
                    .color(Color::AccentText)
                    .ellipsis(),
            )
            .into();
        header.key = Some(ElementKey::Group(group.key));
        header
    }

    fn build(&self, component: &dyn Any, index: usize) -> Element {
        let mut row = self
            .source
            .builder
            .build(component, (index, self.tree_row(index)));
        row.key.get_or_insert(ElementKey::Index(index));
        row
    }

    /// A submitted row can move within the built rows or scroll out of view. In the
    /// latter case check only its submitted index, never search by building rows.
    pub fn resolve_row(
        &self,
        children: &[Node],
        component: &dyn Any,
        index: usize,
        key: ElementKey,
    ) -> Option<usize> {
        let mut built = false;
        for (current, row) in self.rows(children) {
            if row.key == Some(key) {
                return Some(current);
            }
            built |= current == index;
        }
        (!built && index < self.count && self.build(component, index).key == Some(key))
            .then_some(index)
    }

    /// Between declarations a scroll changes positions but not row data.
    pub fn realize_rows(
        &mut self,
        children: &mut Vec<Node>,
        list: NodeId,
        changes: &mut ContentChanges,
        component: &dyn Any,
        ids: &mut Ids,
        scope: Scope,
    ) {
        let mut wanted = {
            let entries = self.visible_entries();
            if self.current && self.entries().eq(entries.clone()) {
                return;
            }
            let mut wanted = Vec::with_capacity(self.realized.len());
            wanted.extend(entries);
            wanted
        };
        let visible = wanted.first().copied().zip(wanted.last().copied());
        let mut checked = HashMap::new();
        let mut focused_row = None;
        for (&entry, row) in self.realized.iter().zip(self.split(children).1) {
            if entry.part == ListPart::Header
                || self.current
                    && visible.is_some_and(|(first, last)| (first..=last).contains(&entry))
                    && (!self.subpixel_rows() || wanted.binary_search(&entry).is_ok())
            {
                continue;
            }
            let index = entry.index;
            if changes.focused.is_some_and(|id| row.find(id).is_some()) {
                focused_row = row.key;
            } else if row.top_popup().is_none() {
                continue;
            }
            let mut matches = |i| {
                checked
                    .entry(i)
                    .or_insert_with(|| self.build(component, i))
                    .key
                    == row.key
            };
            let index = if self.current || index < self.count && matches(index) {
                index
            } else if let Some(find) = &self.source.find
                && let Some(ElementKey::Explicit(key)) = row.key
                && let Some(found) = find.build(component, key)
            {
                assert!(
                    found < self.count,
                    "list lookup for {key:?} returned index {found} outside the list"
                );
                assert!(
                    matches(found),
                    "list lookup returned the wrong row at index {found}"
                );
                found
            } else {
                continue;
            };
            let entry = ListEntry::row(index);
            if let Err(at) = wanted.binary_search(&entry) {
                wanted.insert(at, entry);
            }
        }
        if self.current && self.realized == wanted {
            return;
        }
        self.realize_groups(&wanted, ids);
        let old = if self.header {
            children.split_off(1)
        } else {
            std::mem::take(children)
        };
        children.reserve_exact(wanted.len());
        let (retained, rebuild) = if self.current {
            (old, Vec::new())
        } else {
            (Vec::new(), old)
        };
        let mut take = match_siblings(rebuild, |node| node.key, "sibling");
        // Peek at the entry, not the whole node. Move a retained child only on a match.
        let mut previous = self.realized[..retained.len()].iter().copied().peekable();
        let mut retained = retained.into_iter();
        for &entry in &wanted {
            while previous.next_if(|&i| i < entry).is_some() {
                retained.next();
            }
            let row = if previous.next_if_eq(&entry).is_some() {
                let row = retained.next().unwrap();
                if matches!(row.key, Some(ElementKey::Explicit(_))) {
                    take(row.key);
                }
                row
            } else {
                let index = entry.index;
                let element = match entry.part {
                    ListPart::Header => self.build_header(index),
                    ListPart::Row => checked
                        .remove(&index)
                        .unwrap_or_else(|| self.build(component, index)),
                };
                reconcile(take(element.key), element, ids, scope)
            };
            if row.key == focused_row {
                focused_row = None;
            }
            children.push(row);
        }
        self.realized = wanted;
        self.current = true;
        changes.built = true;
        if focused_row.is_some() {
            changes.removed_row = Some(list);
        }
    }

    /// Where the row at `index` sits in the tree, if the list is one.
    pub fn tree_item(&self, index: usize) -> Option<TreeItem> {
        self.tree
            .as_ref()
            .filter(|_| index < self.count)
            .map(|tree| tree(index))
    }

    /// The row at `index` as a row of the tree is built with it, if the list is one.
    pub fn tree_row(&self, index: usize) -> Option<TreeRow> {
        let item = self.tree_item(index)?;
        let on_expand = self.on_expand.clone();
        let expand = Callback::new(move |open| {
            if let Some(on_expand) = &on_expand {
                on_expand.call((index, open));
            }
        });
        Some(TreeRow { item, expand })
    }

    /// Rows can change without layout while minimized. Keep their height in f64 so large
    /// lists don't lose whole pixels.
    pub fn extent(&self) -> f64 {
        let room = self.scroll.viewport.height() as f64;
        if self.row_height <= 0.0 {
            return room;
        }
        let height = self.boundary(self.count, self.starts().len()) / self.scroll.scale as f64;
        if (height - room) * self.scroll.scale as f64 >= 0.5 {
            height
        } else {
            room
        }
    }

    /// The part of the list's bounds above the rows, clipped to `bounds`.
    pub fn header_band(&self, bounds: Rect) -> Rect {
        Rect {
            bottom: self.scroll.viewport.top.clamp(bounds.top, bounds.bottom),
            ..bounds
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = ListEntry> + '_ {
        let indices = if self.current {
            self.realized.as_slice()
        } else {
            &[]
        };
        indices.iter().copied()
    }

    pub fn rows<'a>(&'a self, children: &'a [Node]) -> impl Iterator<Item = (usize, &'a Node)> {
        self.entries()
            .zip(self.split(children).1)
            .filter_map(|(entry, child)| {
                (entry.part == ListPart::Row).then_some((entry.index, child))
            })
    }

    pub fn child_start(&self, position: usize) -> Option<f64> {
        let entry = self
            .entries()
            .nth(position.checked_sub(self.header as usize)?)?;
        Some(self.entry_bounds(entry).start)
    }

    /// The header and the rows among a list's children.
    pub fn split<'a>(&self, children: &'a [Node]) -> (Option<&'a Node>, &'a [Node]) {
        match children.split_first() {
            Some((header, rows)) if self.header => (Some(header), rows),
            _ => (None, children),
        }
    }

    pub fn split_mut<'a>(
        &self,
        children: &'a mut [Node],
    ) -> (Option<&'a mut Node>, &'a mut [Node]) {
        if !self.header || children.is_empty() {
            return (None, children);
        }
        let (header, rows) = children.split_first_mut().unwrap();
        (Some(header), rows)
    }

    fn starts(&self) -> &[usize] {
        self.source.groups.as_ref().map_or(&[], |g| &g.starts)
    }

    fn viewport_pixels(&self) -> Range<f64> {
        let top = self.scroll.content_pixels(self.scroll.offset);
        top..top
            + self
                .scroll
                .content_pixels(self.scroll.viewport.height() as f64)
    }

    fn visible_entries(&self) -> impl Iterator<Item = ListEntry> + Clone + '_ {
        let view = self.viewport_pixels();
        let mut visible = self.visible();
        let subpixel = self.subpixel_rows();
        let mut pixel = view.start;
        std::iter::from_fn(move || {
            if !subpixel && self.source.groups.is_none() {
                return visible.next().map(ListEntry::row);
            }
            if visible.is_empty() || pixel >= view.end {
                return None;
            }
            let index = visible.start;
            let [_, row, end] = self.row_edges(index);
            let entry = if pixel < row {
                pixel = row;
                ListEntry::header(index)
            } else {
                debug_assert!(
                    end > pixel,
                    "row {index} does not advance past pixel {pixel}"
                );
                pixel = end;
                visible.start += 1;
                ListEntry::row(index)
            };
            // Rounding can collapse a whole run of rows between visible headers.
            if subpixel && pixel < view.end {
                visible.start = self.row_at(pixel);
            }
            Some(entry)
        })
    }

    /// The range spanning the first and last painted rows, including their group headers.
    pub fn visible(&self) -> Range<usize> {
        let view = self.viewport_pixels();
        if self.row_height <= 0.0 || self.count == 0 || view.is_empty() {
            return 0..0;
        }
        let first = self.row_at(view.start);
        let last = self.row_at(view.end - 1.0).saturating_add(1);
        first..last.min(self.count)
    }

    fn subpixel_rows(&self) -> bool {
        self.row_height * self.scroll.scale <= 1.0
    }

    /// Find the last header at or above the pixel, then search its uniform row grid.
    /// Pixels inside a header belong to its first row for navigation.
    fn row_at(&self, pixel: f64) -> usize {
        fn partition(mut range: Range<usize>, before: impl Fn(usize) -> bool) -> usize {
            while !range.is_empty() {
                let mid = range.start + range.len() / 2;
                if before(mid) {
                    range.start = mid + 1;
                } else {
                    range.end = mid;
                }
            }
            range.start
        }
        let starts = self.starts();
        if !starts.is_empty() || self.subpixel_rows() {
            let headers = partition(0..starts.len(), |i| self.boundary(starts[i], i) <= pixel);
            let first = starts[..headers].last().copied().unwrap_or(0);
            let end = starts.get(headers).copied().unwrap_or(self.count);
            // Search the rounded bottoms. Subtracting a header's height from the pixel
            // center can lose the difference between adjacent rows.
            return partition(first..end, |i| self.boundary(i + 1, headers) <= pixel);
        }
        // Resolve a pixel-center tie with the same rounding used by layout.
        let mut index =
            ((pixel + 0.5) / (self.row_height as f64 * self.scroll.scale as f64)) as usize;
        if self.boundary(index, 0) > pixel {
            index = index.saturating_sub(1);
        }
        index.min(self.count)
    }

    pub fn page(&self, index: usize, down: bool) -> usize {
        if self.source.groups.is_none() || self.row_height <= 0.0 {
            let rows = if self.row_height > 0.0 {
                ((self.scroll.viewport.height() / self.row_height) as usize).max(1)
            } else {
                1
            };
            return if down {
                index.saturating_add(rows)
            } else {
                index.saturating_sub(rows)
            };
        }
        // With headers, move to the last or first complete row, then by a page.
        let mut view = self.viewport_pixels();
        let page = view.end - view.start;
        // Scrolling can leave the selection a long way outside the viewport. Page
        // from the nearest viewport showing that row, without scrolling twice.
        let [_, top, bottom] = self.row_edges(index);
        if top >= view.end {
            view = bottom - page..bottom;
        } else if bottom <= view.start {
            view = top..top + page;
        }
        if down {
            let last = |bottom| self.row_at(bottom).saturating_sub(1);
            let edge = last(view.end);
            if edge > index {
                edge
            } else {
                last(view.end + page).max(index + 1)
            }
        } else {
            let first = |top| {
                let i = self.row_at(top);
                i + usize::from(self.row_edges(i)[1] < top)
            };
            let edge = first(view.start);
            if edge < index {
                edge
            } else {
                first(view.start - page).min(index.saturating_sub(1))
            }
        }
    }

    /// Round cumulative boundaries, not the row height or the scrolled position.
    fn boundary(&self, rows: usize, headers: usize) -> f64 {
        let inset = self
            .source
            .groups
            .as_ref()
            .map_or(0.0, |g| headers as f64 * g.height as f64);
        self.scroll
            .content_pixels(rows as f64 * self.row_height as f64 + inset)
    }

    /// Header top, row top and row bottom in content pixels. Without a header the tops coincide.
    fn row_edges(&self, index: usize) -> [f64; 3] {
        match self.starts().binary_search(&index) {
            Ok(before) => [
                self.boundary(index, before),
                self.boundary(index, before + 1),
                self.boundary(index + 1, before + 1),
            ],
            Err(before) => {
                let top = self.boundary(index, before);
                [top, top, self.boundary(index + 1, before)]
            }
        }
    }

    pub fn entry_bounds(&self, entry: ListEntry) -> Range<f64> {
        let index = entry.index;
        let scale = self.scroll.scale as f64;
        if self.source.groups.is_none() {
            return self.boundary(index, 0) / scale..self.boundary(index + 1, 0) / scale;
        }
        let [header, row, bottom] = self.row_edges(index);
        if entry.part == ListPart::Header {
            header / scale..row / scale
        } else {
            row / scale..bottom / scale
        }
    }

    pub fn reveal_row(&self, index: usize) -> (f64, f32) {
        let scale = self.scroll.scale as f64;
        let [header, row, bottom] = self.row_edges(index);
        let room = self
            .scroll
            .content_pixels(self.scroll.viewport.height() as f64);
        let top = if bottom - header <= room { header } else { row };
        (top / scale, ((bottom - top) / scale) as f32)
    }
}

impl NodeKind {
    fn same_kind(&self, kind: &Kind) -> bool {
        if let (Self::Popup(state), Kind::Popup(data)) = (self, kind) {
            return state.modal == data.modal;
        }
        matches!(
            (self, kind),
            (Self::Stack(..), Kind::Stack(_))
                | (Self::Panel(_), Kind::Panel(_))
                | (Self::Label { .. }, Kind::Label(_))
                | (Self::List(_), Kind::List(_))
                | (Self::TextField(_), Kind::TextField(_))
                | (Self::Scroll(_), Kind::Scroll(..))
                | (Self::Popup(_), Kind::Popup(_))
                | (Self::Image { .. }, Kind::Image(..))
                | (Self::Drawing(_), Kind::Drawing(_))
        )
    }
}

/// How a label's text fits its width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Flow {
    /// One line, clipped.
    #[default]
    Line,
    /// One line, ending with an ellipsis when it does not fit.
    Ellipsis,
    /// Wrapped at word boundaries, ending with an ellipsis after `max_lines` if it is not zero.
    Wrap { max_lines: usize },
}

/// Text with a layout that is rebuilt only when the string, size, font, flow, or runs change, and
/// broken again only when its width changes.
pub(crate) struct Text {
    pub string: String,
    pub size: f32,
    pub family: Option<String>,
    /// The font used where `family` and the runs do not set one.
    pub base_family: &'static str,
    pub flow: Flow,
    pub runs: Vec<Run>,
    line: Option<Rc<TextLine>>,
    /// The width the layout wraps or trims at.
    width: f32,
    /// The width last measured, which arrange compares to the width it gives.
    measured: f32,
}

impl Text {
    pub fn new(string: String, size: f32) -> Self {
        Self {
            string,
            size,
            family: None,
            base_family: Metrics::STANDARD.font_family,
            flow: Flow::Line,
            runs: Vec::new(),
            line: None,
            width: f32::INFINITY,
            measured: 0.0,
        }
    }

    pub fn update(
        &mut self,
        string: String,
        size: f32,
        family: Option<String>,
        base_family: &'static str,
        flow: Flow,
        runs: Vec<Run>,
    ) {
        // Run colors are applied when painting, so they alone do not change the layout.
        if self.string != string
            || self.size != size
            || self.family != family
            || self.base_family != base_family
            || self.flow != flow
            || self.runs.len() != runs.len()
            || self.runs.iter().zip(&runs).any(|(a, b)| !a.same_shape(b))
        {
            self.string = string;
            self.size = size;
            self.family = family;
            self.base_family = base_family;
            self.flow = flow;
            self.line = None;
            self.width = f32::INFINITY;
        }
        self.runs = runs;
    }

    pub fn line(&mut self, text_system: &TextSystem) -> &TextLine {
        self.line.get_or_insert_with(|| {
            let family = self.family.as_deref().unwrap_or(self.base_family);
            let mut shape = Shape::line(family, self.size);
            match self.flow {
                Flow::Line => {}
                Flow::Ellipsis => shape.trim = true,
                Flow::Wrap { max_lines } => {
                    shape.wrap = true;
                    shape.trim = max_lines > 0;
                }
            }
            Rc::new(text_system.shape(&self.string, &shape, &self.runs))
        })
    }

    /// The current layout, if one has been built.
    pub fn built(&self) -> Option<&Rc<TextLine>> {
        self.line.as_ref()
    }

    /// Where a label draws its layout: at the left, centered vertically.
    pub fn origin(bounds: Rect, line: &TextLine) -> Vector2 {
        Vector2::new(
            bounds.left,
            bounds.top + (bounds.height() - line.size().y).max(0.0) / 2.0,
        )
    }

    /// The size of the text within `available` width. Wrapped text is as tall as its lines.
    pub fn measure(&mut self, text_system: &TextSystem, available: f32) -> Vector2 {
        self.constrain(text_system, available);
        let size = self.line(text_system).size();
        let size = match self.flow {
            Flow::Line => size,
            _ => Vector2::new(size.x.min(available), size.y),
        };
        self.measured = size.x;
        size
    }

    /// Builds the layout if measure did not, as for a label a panel places without measuring,
    /// and breaks or trims the text again if it is given less width than it measured.
    pub fn fit(&mut self, text_system: &TextSystem, width: f32) {
        self.line(text_system);
        if width < self.measured {
            self.constrain(text_system, width);
        }
    }

    fn constrain(&mut self, text_system: &TextSystem, width: f32) {
        if self.flow == Flow::Line || (self.line.is_some() && self.width == width) {
            return;
        }
        self.width = width;
        let flow = self.flow;
        self.line(text_system);
        // Frames release the text they drew, so nothing else holds it.
        let line = Rc::get_mut(self.line.as_mut().unwrap()).unwrap();
        line.set_max_size(width, f32::INFINITY);
        if let Flow::Wrap { max_lines } = flow
            && max_lines > 0
        {
            let lines = line.lines();
            if lines.len() > max_lines {
                let last = &lines[max_lines - 1];
                line.set_max_size(width, last.top + last.height);
            }
        }
    }
}

/// A window's retained tree, with each node's parent and position, so finding a node or the path
/// to it follows its parents instead of searching the tree. The first lookup after a change
/// records them, and any mutable access to the tree discards them.
pub(crate) struct Tree {
    root: Node,
    framed: bool,
    parents: OnceCell<HashMap<NodeId, (NodeId, usize)>>,
}

impl Tree {
    pub fn new(root: Node, framed: bool) -> Self {
        Self {
            root,
            framed,
            parents: OnceCell::new(),
        }
    }

    /// The application's outermost element, excluding the frame around it and the title bar.
    pub fn content(&self) -> &Node {
        if self.framed {
            &self.root.children[1]
        } else {
            &self.root
        }
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn into_root(self) -> Node {
        self.root
    }

    fn parents(&self) -> &HashMap<NodeId, (NodeId, usize)> {
        fn record(node: &Node, parents: &mut HashMap<NodeId, (NodeId, usize)>) {
            for (position, child) in node.children.iter().enumerate() {
                parents.insert(child.id, (node.id, position));
                record(child, parents);
            }
        }
        self.parents.get_or_init(|| {
            let mut count = 0;
            self.root.visit(&mut |_| count += 1);
            let mut parents = HashMap::with_capacity(count);
            record(&self.root, &mut parents);
            parents
        })
    }

    pub fn find(&self, id: NodeId) -> Option<&Node> {
        let found = self.locate(id, |node| &node.children);
        debug_assert_eq!(
            found.map(|node| node.id),
            self.root.find(id).map(|node| node.id)
        );
        found
    }

    /// Unlike a lookup for retained state, an action needs a current declaration.
    pub fn action_target(&self, id: NodeId) -> Option<&Node> {
        self.locate(id, Node::current_children)
    }

    fn locate(&self, id: NodeId, children: impl Fn(&Node) -> &[Node] + Copy) -> Option<&Node> {
        if id == self.root.id {
            return Some(&self.root);
        }
        let &(parent, position) = self.parents().get(&id)?;
        children(self.locate(parent, children)?).get(position)
    }

    /// The nodes from the root down to `id`, outermost first, or `None` if `id` is not in the
    /// tree.
    pub fn path(&self, id: NodeId) -> Option<Vec<&Node>> {
        let path = self.trace(id);
        debug_assert_eq!(
            path.as_ref()
                .map(|path| path.iter().map(|node| node.id).collect::<Vec<_>>()),
            (self.root.path(id)).map(|path| path.iter().map(|node| node.id).collect())
        );
        path
    }

    fn trace(&self, id: NodeId) -> Option<Vec<&Node>> {
        if id == self.root.id {
            return Some(vec![&self.root]);
        }
        let &(parent, position) = self.parents().get(&id)?;
        let mut path = self.trace(parent)?;
        path.push(&path.last().unwrap().children[position]);
        Some(path)
    }
}

impl std::ops::Deref for Tree {
    type Target = Node;

    fn deref(&self) -> &Node {
        &self.root
    }
}

impl std::ops::DerefMut for Tree {
    fn deref_mut(&mut self) -> &mut Node {
        self.parents.take();
        &mut self.root
    }
}

/// Allocates node identities that are never reused within a window.
#[derive(Default)]
pub(crate) struct Ids {
    node: u64,
    pub view: u64,
}

impl Ids {
    fn next(&mut self) -> NodeId {
        self.node += 1;
        NodeId(self.node)
    }
}

/// What a declaration inherits from its parent while reconciling.
#[derive(Clone, Copy)]
pub(crate) struct Scope<'a> {
    /// Whether the parent is enabled.
    pub enabled: bool,
    /// The sizes metric roles resolve to.
    pub metrics: &'a Metrics,
}

#[cfg(test)]
impl Scope<'static> {
    /// An enabled root with the standard metrics.
    pub const DEFAULT: Self = Self {
        enabled: true,
        metrics: &Metrics::STANDARD,
    };
}

/// Builds a retained node from a declaration, reusing `old` when its key and kind match.
pub(crate) fn reconcile(old: Option<Node>, element: Element, ids: &mut Ids, scope: Scope) -> Node {
    let mut node = match old {
        Some(node) if node.key == element.key && node.kind.same_kind(&element.kind) => node,
        _ => Node::new(ids.next(), NodeKind::empty(&element.kind)),
    };
    apply(&mut node, element, ids, scope);
    node
}

fn apply(node: &mut Node, element: Element, ids: &mut Ids, scope: Scope) {
    let enabled = scope.enabled && element.enabled;
    let metrics = scope.metrics;
    let scope = Scope { enabled, metrics };
    let Element {
        key,
        tag,
        handle,
        enabled: _,
        behaviors,
        tooltip,
        access_key,
        key_tip,
        role,
        access,
        width,
        height,
        min_width,
        min_height,
        max_width,
        kind,
    } = element;

    node.key = key;
    node.tag = tag;
    node.handle = handle;
    node.enabled = enabled;
    node.behaviors = behaviors;
    node.tooltip = tooltip;
    node.access_key = access_key;
    node.key_tip = key_tip;
    node.role = role;
    node.access = access;
    node.width = width;
    node.height = height;
    node.min_width = metrics.resolve(min_width);
    node.min_height = metrics.resolve(min_height);
    node.max_width = max_width;

    node.declare(kind, ids, scope);
}

impl Node {
    fn new(id: NodeId, kind: NodeKind) -> Self {
        Self {
            id,
            key: None,
            tag: None,
            handle: None,
            enabled: true,
            behaviors: Behaviors::default(),
            tooltip: None,
            access_key: None,
            key_tip: KeyTipPlacement::Bottom,
            role: None,
            access: None,
            width: Length::Auto,
            height: Length::Auto,
            min_width: 0.0,
            min_height: 0.0,
            max_width: f32::INFINITY,

            kind,
            children: Vec::new(),
            desired: Vector2::zero(),
            bounds: Rect::default(),
            clip: None,
        }
    }

    /// Applies a declaration's kind-specific data to a node of the same kind.
    fn declare(&mut self, kind: Kind, ids: &mut Ids, scope: Scope) {
        let metrics = scope.metrics;
        match (kind, &mut self.kind) {
            (Kind::Stack(data), NodeKind::Stack(props, _)) => {
                *props = data.props;
                props.spacing = metrics.resolve(data.spacing);
                let (x, y) = (
                    metrics.resolve(data.padding.0),
                    metrics.resolve(data.padding.1),
                );
                props.padding = Insets {
                    left: x,
                    top: y,
                    right: x,
                    bottom: y,
                };
                props.styles.corner_radius = metrics.resolve(data.corner_radius);
                let old = std::mem::take(&mut self.children);
                self.children = reconcile_children(old, data.children, ids, scope);
            }
            (Kind::Panel(data), NodeKind::Panel(layout)) => {
                update_layout(layout, data.layout);
                // A layout that builds its children builds them during layout, when its size is
                // known. The existing children are kept so the new ones can reuse them.
                if !layout.builds() {
                    let old = std::mem::take(&mut self.children);
                    self.children = reconcile_children(old, data.children, ids, scope);
                }
            }
            (Kind::Label(data), NodeKind::Label { text, color, links }) => {
                text.update(
                    data.text,
                    data.size
                        .map_or(metrics.body_font_size(), |size| metrics.font_size(size)),
                    data.font,
                    metrics.font_family,
                    data.flow,
                    data.runs,
                );
                *color = data.color;
                *links = data.links;
                self.children.clear();
            }
            (Kind::List(data), NodeKind::List(list)) => {
                list.count = data.count;
                list.row_height = metrics.resolve(data.row_height);
                list.source = data.rows;
                list.selected = data.selected;
                list.on_select = data.on_select;
                list.on_invoke = data.on_invoke;
                list.tree = data.tree;
                list.on_expand = data.on_expand;
                // Rows are rebuilt during layout, when the viewport is known. Existing rows are
                // kept so the rebuilt rows can reuse them.
                list.current = false;
                let old = list.header.then(|| self.children.remove(0));
                list.header = data.header.is_some();
                if let Some(header) = data.header {
                    let header = reconcile(old, *header, ids, scope);
                    self.children.insert(0, header);
                }
            }
            (Kind::Scroll(child, horizontal, follow_end), NodeKind::Scroll(view)) => {
                view.horizontal = horizontal;
                view.follow_end = follow_end;
                let old = std::mem::take(&mut self.children);
                self.children = reconcile_children(old, vec![*child], ids, scope);
                if let Some(offset) = restored_offset(&mut self.children) {
                    let scroll = &mut view.scroll;
                    scroll.offset = offset.y;
                    scroll.glide = None;
                    scroll.offset_x = offset.x;
                    scroll.glide_x = None;
                }
            }
            (Kind::Popup(data), NodeKind::Popup(state)) => {
                let PopupData {
                    anchor,
                    content,
                    modal,
                    context,
                    side,
                    on_dismiss,
                    open,
                } = *data;
                state.modal = modal;
                state.context = context;
                state.side = side;
                state.on_dismiss = on_dismiss;
                let (declared, on_open) = open.unzip();
                state.on_open = on_open;
                state.open = modal || declared.unwrap_or(state.open);
                if !state.open {
                    state.at = None;
                }
                let mut elements = vec![anchor];
                if state.open {
                    elements.push(content());
                }
                let old = std::mem::take(&mut self.children);
                self.children = reconcile_children(old, elements, ids, scope);
            }
            (Kind::TextField(data), NodeKind::TextField(field)) => {
                field.declare(data, scope.metrics, ids.view);
                self.children.clear();
            }
            (
                Kind::Image(new_source, new_stretch),
                NodeKind::Image {
                    source, stretch, ..
                },
            ) => {
                *source = new_source;
                *stretch = new_stretch;
            }
            (Kind::Drawing(new_draw), NodeKind::Drawing(state)) => {
                state.draw = new_draw;
                state.retained.declared.set(true);
            }

            _ => unreachable!(),
        }
    }
}

impl NodeKind {
    /// The state of a new node of `kind`, before its declaration is applied.
    fn empty(kind: &Kind) -> Self {
        match kind {
            Kind::Stack(_) => Self::Stack(StackProps::new(Axis::Vertical), Cell::default()),
            Kind::Panel(_) => Self::Panel(placeholder()),

            Kind::Label(_) => Self::Label {
                text: Text::new(String::new(), 0.0),
                color: None,
                links: Vec::new(),
            },
            Kind::List(data) => Self::List(ListState {
                count: 0,
                row_height: 0.0,
                source: data.rows.clone(),
                selected: None,
                on_select: None,
                on_invoke: None,
                tree: None,
                on_expand: None,
                scroll: ScrollState {
                    scale: 1.0,
                    ..Default::default()
                },
                header: false,
                realized: Vec::new(),
                groups: Box::default(),
                current: false,
            }),
            Kind::TextField(_) => Self::TextField(Box::new(FieldState::new())),
            Kind::Scroll(..) => Self::Scroll(ScrollViewState::default()),
            Kind::Popup(_) => Self::Popup(PopupState::default()),
            Kind::Image(source, stretch) => Self::Image {
                source: source.clone(),
                stretch: *stretch,
                drawn: Rect::default(),
            },
            // The callback is set below.
            Kind::Drawing(_) => Self::Drawing(DrawingState {
                draw: DrawingContent {
                    paint: Box::new(|_, _| {}),
                    place: None,
                },
                retained: Retained::default(),
            }),

            Kind::Window(_) | Kind::Windows(_) => {
                panic!("a window must be the root of a view")
            }
        }
    }
}

/// Match both elements and windows. Keep the large values in their original order and index
/// only the keyed ones. A consumed entry marks a key already declared, even on the first view.
pub(crate) fn match_siblings<T, K: Copy + Eq + std::hash::Hash + std::fmt::Debug>(
    old: Vec<T>,
    key: fn(&T) -> Option<K>,
    scope: &'static str,
) -> impl FnMut(Option<K>) -> Option<T> {
    let mut keyed = HashMap::new();
    for (i, item) in old.iter().enumerate() {
        if let Some(k) = key(item) {
            keyed.insert(k, Some(i));
        }
    }
    let mut unkeyed = 0..old.len();
    let mut old: Vec<_> = old.into_iter().map(Some).collect();
    move |next| {
        let index = match next {
            Some(k) => keyed
                .insert(k, None)?
                .unwrap_or_else(|| panic!("duplicate {scope} key: {k:?}")),
            None => unkeyed.find(|&i| old[i].as_ref().is_some_and(|item| key(item).is_none()))?,
        };
        old[index].take()
    }
}

/// Matches keyed children by key and unkeyed children by their order among unkeyed siblings.
pub(crate) fn reconcile_children(
    mut old: Vec<Node>,
    elements: Vec<Element>,
    ids: &mut Ids,
    scope: Scope,
) -> Vec<Node> {
    // With no keys and the same count, update matching nodes in place.
    if old.len() == elements.len()
        && old.iter().all(|node| node.key.is_none())
        && elements.iter().all(|element| element.key.is_none())
    {
        for (node, element) in old.iter_mut().zip(elements) {
            if node.kind.same_kind(&element.kind) {
                apply(node, element, ids, scope);
            } else {
                *node = reconcile(None, element, ids, scope);
            }
        }
        return old;
    }

    let mut take = match_siblings(old, |node| node.key, "sibling");
    elements
        .into_iter()
        .map(|element| reconcile(take(element.key), element, ids, scope))
        .collect()
}

#[derive(Default)]
pub(crate) struct ContentChanges {
    pub focused: Option<NodeId>,
    pub built: bool,
    /// The list that lost the row containing focus, not just a control inside that row.
    pub removed_row: Option<NodeId>,
}

impl Node {
    fn behavior<'a, T>(&'a self, select: impl Fn(&'a Behavior) -> Option<T>) -> Option<T> {
        self.behaviors.iter().find_map(select)
    }

    pub fn on_click(&self) -> Option<&Callback<()>> {
        self.behavior(|behavior| match behavior {
            Behavior::Click(callback) => Some(callback),
            _ => None,
        })
    }

    pub fn on_drag(&self) -> Option<&Callback<Drag>> {
        self.behavior(|behavior| match behavior {
            Behavior::Drag(callback) => Some(callback),
            _ => None,
        })
    }

    pub fn on_hover(&self) -> Option<&Callback<Hover>> {
        self.behavior(|behavior| match behavior {
            Behavior::Hover(callback) => Some(callback),
            _ => None,
        })
    }

    pub fn on_focus(&self) -> Option<&Callback<bool>> {
        self.behavior(|behavior| match behavior {
            Behavior::Focus(callback) => Some(callback),
            _ => None,
        })
    }

    pub fn fit_group(&self) -> Option<usize> {
        self.behavior(|behavior| match behavior {
            Behavior::FitGroup(group) => Some(*group),
            _ => None,
        })
    }

    pub fn cursor(&self) -> Option<Cursor> {
        self.behavior(|behavior| match behavior {
            Behavior::Cursor(cursor) => Some(*cursor),
            _ => None,
        })
    }

    pub fn roving(&self) -> Option<RovingGroup> {
        self.behavior(|behavior| match behavior {
            Behavior::Roving(roving) => Some(*roving),
            _ => None,
        })
    }

    /// Whether the node is the selected item of a set.
    pub fn is_selected(&self) -> bool {
        self.access
            .as_ref()
            .is_some_and(|access| access.selected == Some(true))
    }

    /// Whether the node has its own interaction state: a click or drag handler.
    pub fn is_interactive(&self) -> bool {
        self.on_click().is_some() || self.on_drag().is_some()
    }

    /// Whether a stack is a Tab stop: interactive stacks are unless declared otherwise.
    pub fn takes_focus(&self) -> bool {
        self.behavior(|behavior| match behavior {
            Behavior::Focusable(focusable) => Some(*focusable),
            _ => None,
        })
        .unwrap_or_else(|| self.is_interactive())
    }

    /// Whether the node responds to clicks and Space or Enter.
    pub fn is_pressable(&self) -> bool {
        self.enabled && self.is_interactive()
    }

    /// Whether the node can be hovered or pressed: focusable and pressable nodes, and scroll
    /// views, whose scrollbars take the pointer without taking focus.
    pub fn accepts_pointer(&self) -> bool {
        self.enabled && self.is_control() || matches!(self.kind, NodeKind::Scroll(_))
    }

    pub fn is_focusable(&self) -> bool {
        self.enabled && self.is_focus_stop()
    }

    /// Whether the node is focusable while it is enabled.
    fn is_focus_stop(&self) -> bool {
        match &self.kind {
            NodeKind::Stack(..) => self.takes_focus(),
            NodeKind::List(_) | NodeKind::TextField(_) => true,
            NodeKind::Label { links, .. } => !links.is_empty(),
            NodeKind::Panel(_)
            | NodeKind::Scroll(_)
            | NodeKind::Popup(_)
            | NodeKind::Image { .. }
            | NodeKind::Drawing(_) => false,
        }
    }

    /// Whether the node takes presses while it is enabled.
    pub fn is_control(&self) -> bool {
        self.is_interactive() || self.is_focus_stop()
    }

    pub fn visit(&self, f: &mut impl FnMut(&Self)) {
        f(self);
        for child in &self.children {
            child.visit(f);
        }
    }

    pub fn find_mut(&mut self, id: NodeId) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.children
            .iter_mut()
            .find_map(|child| child.find_mut(id))
    }

    pub fn scroll(&self) -> Option<(&ScrollState, f64)> {
        match &self.kind {
            NodeKind::List(list) => Some((&list.scroll, list.extent())),
            NodeKind::Scroll(view) => Some((&view.scroll, view.extent as f64)),
            _ => None,
        }
    }

    /// The offset a viewport is at or gliding to along `axis`, and its maximum.
    pub fn scroll_range(&self, axis: Axis) -> Option<(f64, f64)> {
        let (scroll, extent) = self.scroll()?;
        let (offset, glide, max) = match axis {
            Axis::Vertical => (scroll.offset, scroll.glide, scroll.max_offset(extent)),
            Axis::Horizontal => (scroll.offset_x, scroll.glide_x, scroll.max_offset_x()),
        };
        Some((glide.map_or(offset, |glide| glide.to), max))
    }

    /// A viewport's offset, glide, and maximum offset along `axis`.
    pub fn scroller_mut(&mut self, axis: Axis) -> Option<(&mut f64, &mut Option<Glide>, f64)> {
        let (extent, scroll) = match &mut self.kind {
            NodeKind::List(list) => (list.extent(), &mut list.scroll),
            NodeKind::Scroll(view) => (view.extent as f64, &mut view.scroll),
            _ => return None,
        };
        match axis {
            Axis::Vertical => {
                let max = scroll.max_offset(extent);
                Some((&mut scroll.offset, &mut scroll.glide, max))
            }
            Axis::Horizontal => {
                let max = scroll.max_offset_x();
                Some((&mut scroll.offset_x, &mut scroll.glide_x, max))
            }
        }
    }

    /// The length of a viewport along `axis`: the rows of a list, or a scroll view.
    pub fn viewport_length(&self, axis: Axis) -> f32 {
        let viewport = self
            .scroll()
            .map_or(self.bounds, |(scroll, _)| scroll.viewport);
        match axis {
            Axis::Horizontal => viewport.width(),
            Axis::Vertical => viewport.height(),
        }
    }

    pub fn find(&self, id: NodeId) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    /// The nodes from this one down to `id`, outermost first, or `None` if `id` is not in the
    /// tree.
    pub fn path(&self, id: NodeId) -> Option<Vec<&Self>> {
        fn walk<'a>(node: &'a Node, id: NodeId, path: &mut Vec<&'a Node>) -> bool {
            path.push(node);
            if node.id == id || node.children.iter().any(|child| walk(child, id, path)) {
                return true;
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        walk(self, id, &mut path).then_some(path)
    }

    /// The content of an open popup.
    pub fn popup_content(&self) -> Option<&Self> {
        match &self.kind {
            NodeKind::Popup(_) => self.children.get(1),
            _ => None,
        }
    }

    /// Layout can keep children from the previous view for reuse. Until it rebuilds them,
    /// only the children declared by the view itself, such as a list header, can take actions.
    pub fn current_children(&self) -> &[Self] {
        match &self.kind {
            NodeKind::List(list) if !list.current => &self.children[..list.header as usize],
            NodeKind::Panel(layout) if layout.needs_rebuild() => &[],
            _ => &self.children,
        }
    }

    /// The first popup inside this node that is not a context popup, such as the menu of a split
    /// button, which expanding the node opens.
    pub fn held_popup(&self) -> Option<&Self> {
        self.current_children()
            .iter()
            .find_map(|child| match &child.kind {
                NodeKind::Popup(state) if !state.context => Some(child),
                _ => child.held_popup(),
            })
    }

    /// Whether a stack lays the node out among its siblings. A modal overlay takes no space.
    pub fn in_flow(&self) -> bool {
        !self.is_modal()
    }

    pub fn is_modal(&self) -> bool {
        matches!(&self.kind, NodeKind::Popup(state) if state.modal)
    }

    /// Open modal overlays in tree order.
    pub fn modals(&self) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.visit(&mut |node| {
            if node.is_modal() {
                result.push(node.id);
            }
        });
        result
    }

    /// Children in the same layer. A popup's content starts another layer.
    pub fn layer_children(&self) -> &[Self] {
        if matches!(self.kind, NodeKind::Popup(_)) {
            &self.children[..1]
        } else {
            &self.children
        }
    }

    /// Back to front: a popup covers its anchor's popups but is covered by its content's.
    pub fn visit_popups<'a>(&'a self, f: &mut impl FnMut(&'a Self, &'a Self)) {
        if let (NodeKind::Popup(_), [anchor, content]) = (&self.kind, &self.children[..]) {
            anchor.visit_popups(f);
            f(self, content);
            content.visit_popups(f);
        } else {
            for child in &self.children {
                child.visit_popups(f);
            }
        }
    }

    /// The page, then the content of each open popup with the popup's id, in paint order.
    pub fn layers(&self) -> Vec<(Option<NodeId>, &Self)> {
        let mut result = vec![(None, self)];
        self.visit_popups(&mut |popup, content| result.push((Some(popup.id), content)));
        result
    }

    /// Open popups in paint order.
    pub fn open_popups(&self) -> Vec<NodeId> {
        self.layers().into_iter().filter_map(|(id, _)| id).collect()
    }

    /// The topmost popup and its content.
    pub fn top_popup(&self) -> Option<(NodeId, &Self)> {
        let mut top = None;
        self.visit_popups(&mut |popup, content| top = Some((popup.id, content)));
        top
    }

    /// Returns focusable node identities in tree order.
    pub fn focusables(&self) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.visit(&mut |node| {
            if node.is_focusable() {
                result.push(node.id);
            }
        });
        result
    }

    fn marked(&self, mark: &Mark) -> bool {
        match mark {
            Mark::Id(id) => self.tag == Some(id),
            Mark::Handle(handle) => self.handle.as_ref() == Some(handle),
        }
    }

    /// The first focusable node within this one that is marked as the selected item of a set.
    pub fn selected_focusable(&self) -> Option<NodeId> {
        self.focusables()
            .into_iter()
            .find(|&id| self.find(id).is_some_and(Self::is_selected))
    }

    /// The first focusable node, in tree order, that has `mark` or is inside such a node.
    pub fn focusable_marked(&self, mark: &Mark) -> Option<NodeId> {
        if self.marked(mark) {
            return self.focusables().first().copied();
        }
        self.children
            .iter()
            .find_map(|child| child.focusable_marked(mark))
    }

    /// The first node, in tree order, that has `mark`.
    pub fn find_marked(&self, mark: &Mark) -> Option<NodeId> {
        if self.marked(mark) {
            return Some(self.id);
        }
        self.children
            .iter()
            .find_map(|child| child.find_marked(mark))
    }

    /// The first current text field at or below a matching node.
    pub fn field_marked(&self, mark: Option<&Mark>) -> Option<NodeId> {
        let mark = mark.filter(|mark| !self.marked(mark));
        if mark.is_none() && matches!(self.kind, NodeKind::TextField(_)) {
            return Some(self.id);
        }
        self.current_children()
            .iter()
            .find_map(|child| child.field_marked(mark))
    }

    pub fn session_field(&self, session: &TextSession, current: bool) -> Option<NodeId> {
        if let NodeKind::TextField(field) = &self.kind {
            return field.session.same(session).then_some(self.id);
        }
        let children = if current {
            self.current_children()
        } else {
            &self.children
        };
        children
            .iter()
            .find_map(|child| child.session_field(session, current))
    }
}

/// The innermost group handling this axis, or the innermost group for Tab memory and Home/End.
/// The path runs outward from the focused node. A popup's content is a separate layer.
pub(crate) fn roving_group<'a>(
    mut path: impl Iterator<Item = &'a Node>,
    axis: Option<Axis>,
) -> Option<(&'a Node, RovingGroup)> {
    let mut inner = path.next()?.id;
    for node in path {
        if node
            .popup_content()
            .is_some_and(|content| content.id == inner)
        {
            return None;
        }
        if let Some(roving) = node.roving()
            && (axis.is_none() || roving.axis.is_none() || axis == roving.axis)
        {
            return Some((node, roving));
        }
        inner = node.id;
    }
    None
}
