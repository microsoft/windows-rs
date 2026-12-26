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
    /// Where the node and its subtree can draw, in whole device pixels, before `clip`: bounds,
    /// glyphs, focus rings, and shadows. Paint skips a node whose ink is out of view.
    pub ink: Rect,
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
    /// The height of the child as last arranged.
    pub extent: f32,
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
    /// One index per row child, in list order, even across gaps.
    realized: Vec<usize>,
    current: bool,
}

impl ListState {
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

    /// Between declarations a scroll changes positions but not row data. A session can
    /// change owners even when its field stays visible, so reconcile claimants in order.
    pub fn realize_rows(
        &mut self,
        children: &mut Vec<Node>,
        previous: Rect,
        focused: &mut Option<NodeId>,
        component: &dyn Any,
        ids: &mut Ids,
        scope: Scope,
    ) -> bool {
        fn declares_session(node: &Node) -> bool {
            matches!(&node.kind, NodeKind::TextField(field) if field.declares_session())
                || node.children.iter().any(declares_session)
        }

        let visible = self.visible();
        if self.current && self.indices().eq(visible.clone()) {
            return false;
        }
        let mut wanted: Vec<_> = visible.clone().collect();
        let mut checked = Vec::new();
        let mut focused_row = None;
        let find = self.source.find.as_ref().filter(|_| !self.current);
        for (mut index, row) in self.realized.iter().copied().zip(self.split(children).1) {
            if self.current && visible.contains(&index) {
                continue;
            }
            let has_focus = focused.is_some_and(|id| row.find(id).is_some());
            if has_focus
                && visible.contains(&index)
                && row.bounds.bottom > previous.top
                && row.bounds.top < previous.bottom
            {
                focused_row = Some((index, row.key));
            }
            let lookup = match (find, row.key) {
                (Some(find), Some(ElementKey::Explicit(key))) => Some((find, key)),
                _ => None,
            };
            if lookup.is_none() && (visible.contains(&index) || index >= self.count) {
                continue;
            }
            if (!has_focus && row.top_popup().is_none()) || declares_session(row) {
                continue;
            }
            if !self.current {
                if let Some((find, key)) = lookup {
                    let Some(found) = find.build(component, key) else {
                        continue;
                    };
                    assert!(
                        found < self.count,
                        "list lookup for {key:?} returned index {found} outside the list"
                    );
                    index = found;
                }
                let element = self.build(component, index);
                if element.key != row.key {
                    assert!(
                        lookup.is_none(),
                        "list lookup returned the wrong row at index {index}"
                    );
                    continue;
                }
                checked.push((index, element));
            }
            if !visible.contains(&index) {
                wanted.insert(wanted.partition_point(|&i| i < index), index);
            }
        }
        if self.current && self.realized == wanted {
            return false;
        }
        let old = children.split_off(self.header as usize);
        let (retained, rebuild) = if self.current && !old.iter().any(declares_session) {
            (old, Vec::new())
        } else {
            (Vec::new(), old)
        };
        let mut take = match_siblings(release_children(rebuild), |node| node.key, "sibling");
        let mut retained = self.realized.iter().copied().zip(retained).peekable();
        checked.sort_unstable_by_key(|&(index, _)| index);
        let mut checked = checked.into_iter().peekable();
        for &index in &wanted {
            while retained.next_if(|&(i, _)| i < index).is_some() {}
            let row = if let Some((_, row)) = retained.next_if(|&(i, _)| i == index) {
                if matches!(row.key, Some(ElementKey::Explicit(_))) {
                    take(row.key);
                }
                row
            } else {
                let element = checked
                    .next_if(|&(i, _)| i == index)
                    .map_or_else(|| self.build(component, index), |(_, element)| element);
                reconcile(take(element.key), element, ids, scope)
            };
            children.push(row);
        }
        self.realized = wanted;
        self.current = true;
        // A move preserves the row's own focus. Only a missing row leaves its position
        // to the successor, never its node identity or editing state.
        if let Some((index, key)) = focused_row
            && !self.rows(children).any(|(_, row)| row.key == key)
            && let Some((_, row)) = self.rows(children).find(|&(i, _)| i == index)
            && let Some(&id) = row.focusables().first()
        {
            *focused = Some(id);
        }
        true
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
        let height = self.count as f64 * self.row_height as f64;
        let room = self.scroll.viewport.height() as f64;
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

    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        let indices = if self.current {
            self.realized.as_slice()
        } else {
            &[]
        };
        indices.iter().copied()
    }

    pub fn rows<'a>(&'a self, children: &'a [Node]) -> impl Iterator<Item = (usize, &'a Node)> {
        self.indices().zip(&children[self.header as usize..])
    }

    pub fn row_index(&self, position: usize) -> Option<usize> {
        self.indices()
            .nth(position.checked_sub(self.header as usize)?)
    }

    pub fn visible_positions(&self) -> Range<usize> {
        let visible = self.visible();
        self.realized.partition_point(|&i| i < visible.start)
            ..self.realized.partition_point(|&i| i < visible.end)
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

    /// Rows that intersect the viewport at the current offset.
    pub fn visible(&self) -> Range<usize> {
        if self.row_height <= 0.0 || self.count == 0 {
            return 0..0;
        }
        let height = self.row_height as f64;
        let first = (self.scroll.offset / height).floor() as usize;
        let last =
            ((self.scroll.offset + self.scroll.viewport.height() as f64) / height).ceil() as usize;
        first.min(self.count)..last.min(self.count)
    }

    /// Top of a row relative to the top of the viewport.
    pub fn row_top(&self, index: usize) -> f32 {
        (index as f64 * self.row_height as f64 - self.scroll.offset) as f32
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
    line: Option<TextLine>,
    /// The bounds of the layout's glyphs, once asked for.
    ink: Option<Option<Rect>>,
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
            ink: None,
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
            self.ink = None;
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
            text_system.shape(&self.string, &shape, &self.runs)
        })
    }

    /// The bounds of the built layout's glyphs and decorations, relative to the layout.
    pub fn ink(&mut self) -> Option<Rect> {
        let line = self.line.as_ref().unwrap();
        *self.ink.get_or_insert_with(|| line.ink())
    }

    /// The current layout, if one has been built.
    pub fn built(&self) -> Option<&TextLine> {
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
        self.ink = None;
        let line = self.line.as_mut().unwrap();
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
pub(crate) struct Ids(u64);

impl Ids {
    fn next(&mut self) -> NodeId {
        self.0 += 1;
        NodeId(self.0)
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
        access,
        width,
        height,
        min_width,
        min_height,
        max_width,
        kind,
    } = element;

    let mut node = match old {
        Some(node) if node.key == key && node.kind.same_kind(&kind) => node,
        _ => Node::new(ids.next(), NodeKind::empty(&kind)),
    };

    node.key = key;
    node.tag = tag;
    node.handle = handle;
    node.enabled = enabled;
    node.behaviors = behaviors;
    node.tooltip = tooltip;
    node.access_key = access_key;
    node.key_tip = key_tip;
    node.access = access;
    node.width = width;
    node.height = height;
    node.min_width = metrics.resolve(min_width);
    node.min_height = metrics.resolve(min_height);
    node.max_width = max_width;

    node.declare(kind, ids, scope);
    node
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
            ink: Rect::default(),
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
            (Kind::Scroll(child, horizontal), NodeKind::Scroll(view)) => {
                view.horizontal = horizontal;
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
                field.declare(data, scope.metrics);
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
    old: Vec<Node>,
    elements: Vec<Element>,
    ids: &mut Ids,
    scope: Scope,
) -> Vec<Node> {
    let mut take = match_siblings(old, |node| node.key, "sibling");
    elements
        .into_iter()
        .map(|element| reconcile(take(element.key), element, ids, scope))
        .collect()
}

/// Release sessions before the new declarations claim them.
pub(crate) fn release_children(mut old: Vec<Node>) -> Vec<Node> {
    for child in &mut old {
        release_sessions(child, None);
    }
    old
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

    pub fn roving(&self) -> Option<Roving> {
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
    fn current_children(&self) -> &[Self] {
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

    /// Open popups in paint order.
    pub fn open_popups(&self) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.visit_popups(&mut |popup, _| result.push(popup.id));
        result
    }

    /// The topmost popup and its content.
    pub fn top_popup(&self) -> Option<(NodeId, &Self)> {
        let mut top = None;
        self.visit_popups(&mut |popup, content| top = Some((popup.id, content)));
        top
    }

    /// The innermost stack with roving focus around `id`, and how it roves. Popup content
    /// is a separate layer, so a group around its anchor does not include it.
    pub fn roving_group(&self, id: NodeId) -> Option<(&Self, Roving)> {
        roving_group(self.path(id)?.into_iter().rev())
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

    /// The text field holding `session`'s state.
    pub fn field_holding(&self, session: &TextSession) -> Option<NodeId> {
        let mut found = None;
        self.visit(&mut |node| {
            if found.is_none()
                && let NodeKind::TextField(field) = &node.kind
                && field.holds_session(session)
            {
                found = Some(node.id);
            }
        });
        found
    }

    /// The first focusable node after `id` in tree order, or else the last one before it.
    pub fn focusable_near(&self, id: NodeId) -> Option<NodeId> {
        let mut before = None;
        let mut after = None;
        let mut seen = false;
        self.visit(&mut |node| {
            if node.id == id {
                seen = true;
            } else if node.is_focusable() {
                if seen {
                    after = after.or(Some(node.id));
                } else {
                    before = Some(node.id);
                }
            }
        });
        after.or(before)
    }
}

/// [`Node::roving_group`] for the first node of `path`, which runs from that node outward.
pub(crate) fn roving_group<'a>(
    mut path: impl Iterator<Item = &'a Node>,
) -> Option<(&'a Node, Roving)> {
    let mut inner = path.next()?.id;
    for node in path {
        if node
            .popup_content()
            .is_some_and(|content| content.id == inner)
        {
            return None;
        }
        if let Some(roving) = node.roving() {
            return Some((node, roving));
        }
        inner = node.id;
    }
    None
}
