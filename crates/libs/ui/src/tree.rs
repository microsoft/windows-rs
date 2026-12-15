use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId(pub u64);

pub(crate) struct Node {
    pub id: NodeId,
    pub key: Option<Key>,
    /// The id that [Context::focus] requests find.
    pub tag: Option<&'static str>,
    /// Whether the node and all its ancestors are enabled.
    pub enabled: bool,
    pub bindings: Vec<Binding>,
    pub tooltip: Option<String>,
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
    /// A stack and the transition between its interaction styles.
    Stack(StackProps, Fade),
    Grid(Box<GridState>),
    Label {
        text: Text,
        color: Option<Color>,
        links: Vec<Link>,
    },
    List(ListState),
    TextField(Box<FieldState>),
    Scroll(ScrollState),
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
    pub draw: Box<dyn Fn(&Draw)>,
    pub retained: Retained,
}

/// Resources a backend keeps for a drawing between paints, such as an offscreen image. A paint
/// that does not keep them again, or a fully clipped drawing, drops them.
#[derive(Default)]
pub(crate) struct Retained {
    pub resources: Cell<Option<Box<dyn Any>>>,
    /// Whether the drawing was declared again since it was last painted.
    pub declared: Cell<bool>,
}

/// A grid's declaration and the column widths last computed for it.
pub(crate) struct GridState {
    pub props: GridProps,
    pub cells: Vec<GridCell>,
    pub widths: Vec<f32>,
    /// The width inside the padding that `widths` were computed for.
    pub inner: f32,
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
    /// The focus, and focused link, to restore when the popup closes.
    pub restore: Option<(NodeId, usize)>,
}

/// A vertically scrolling viewport over a single child.
#[derive(Default)]
pub(crate) struct ScrollState {
    pub offset: f64,
    pub glide: Option<Glide>,
    /// The height of the child as last arranged.
    pub extent: f32,
}

impl ScrollState {
    pub fn max_offset(&self, viewport: f32) -> f64 {
        (self.extent as f64 - viewport as f64).max(0.0)
    }

    pub fn scrollbar(&self, bounds: Rect) -> Option<Scrollbar> {
        scrollbar(bounds, self.extent as f64, self.offset)
    }
}

/// A wheel scroll easing a viewport's offset toward a target.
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
    /// so the content responds to the wheel at once.
    pub fn step(&mut self, now: Instant) -> (f64, bool) {
        let start = *self.start.get_or_insert(now);
        let t = (now - start).as_secs_f64() / Self::DURATION.as_secs_f64();
        if t >= 1.0 {
            return (self.to, true);
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        (self.from + (self.to - self.from) * eased, false)
    }
}

/// Overlay scrollbar geometry for a viewport, or `None` when the content fits. The same geometry
/// is painted and published for hit testing.
pub(crate) fn scrollbar(bounds: Rect, content: f64, offset: f64) -> Option<Scrollbar> {
    let viewport = bounds.height();
    let max_offset = (content - viewport as f64).max(0.0);
    if max_offset <= 0.0 || viewport <= 0.0 {
        return None;
    }
    let track = Rect::new(
        bounds.right - theme::SCROLLBAR_WIDTH,
        bounds.top,
        bounds.right,
        bounds.bottom,
    );
    let length = ((viewport as f64 / content) * viewport as f64) as f32;
    let length = length.clamp(theme::SCROLLBAR_THUMB_MIN.min(viewport), viewport);
    let top = track.top + ((offset / max_offset) as f32) * (viewport - length);
    Some(Scrollbar {
        track,
        thumb: Rect::new(track.left, top, track.right, top + length),
        max_offset,
    })
}

pub(crate) struct ListState {
    pub count: usize,
    pub row_height: f32,
    pub rows: RowBuilder,
    pub selected: Option<usize>,
    pub on_select: Option<Callback<usize>>,
    /// Distance from the top of the first row to the top of the viewport. `f64` keeps row
    /// positions exact for row counts where `f32` would lose whole pixels.
    pub offset: f64,
    pub glide: Option<Glide>,
    /// The rows currently built as children, or `None` when they must be rebuilt.
    pub realized: Option<Range<usize>>,
}

impl ListState {
    pub fn content_height(&self) -> f64 {
        self.count as f64 * self.row_height as f64
    }

    pub fn max_offset(&self, viewport: f32) -> f64 {
        (self.content_height() - viewport as f64).max(0.0)
    }

    pub fn scrollbar(&self, bounds: Rect) -> Option<Scrollbar> {
        scrollbar(bounds, self.content_height(), self.offset)
    }

    /// Rows that intersect a viewport of the given height at the current offset.
    pub fn visible(&self, viewport: f32) -> Range<usize> {
        if self.row_height <= 0.0 || self.count == 0 {
            return 0..0;
        }
        let height = self.row_height as f64;
        let first = (self.offset / height).floor() as usize;
        let last = ((self.offset + viewport as f64) / height).ceil() as usize;
        first.min(self.count)..last.min(self.count)
    }

    /// Top of a row relative to the top of the viewport.
    pub fn row_top(&self, index: usize) -> f32 {
        (index as f64 * self.row_height as f64 - self.offset) as f32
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
                | (Self::Grid(_), Kind::Grid(_))
                | (Self::Label { .. }, Kind::Label(_))
                | (Self::List(_), Kind::List(_))
                | (Self::TextField(_), Kind::TextField(_))
                | (Self::Scroll(_), Kind::Scroll(_))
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
    pub flow: Flow,
    pub runs: Vec<Run>,
    line: Option<TextLine>,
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
        flow: Flow,
        runs: Vec<Run>,
    ) {
        // Run colors are applied when painting, so they alone do not change the layout.
        if self.string != string
            || self.size != size
            || self.family != family
            || self.flow != flow
            || self.runs.len() != runs.len()
            || self.runs.iter().zip(&runs).any(|(a, b)| !a.same_shape(b))
        {
            self.string = string;
            self.size = size;
            self.family = family;
            self.flow = flow;
            self.line = None;
            self.width = f32::INFINITY;
        }
        self.runs = runs;
    }

    pub fn line(&mut self, text_system: &TextSystem) -> &TextLine {
        self.line.get_or_insert_with(|| {
            let family = self.family.as_deref().unwrap_or(theme::FONT_FAMILY);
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

    /// Breaks or trims the text again if it is given less width than it measured.
    pub fn fit(&mut self, text_system: &TextSystem, width: f32) {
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

/// Allocates node identities that are never reused within a window.
#[derive(Default)]
pub(crate) struct Ids(u64);

impl Ids {
    fn next(&mut self) -> NodeId {
        self.0 += 1;
        NodeId(self.0)
    }
}

/// Builds a retained node from a declaration, reusing `old` when it has the same kind.
/// `enabled` is whether the parent is enabled.
pub(crate) fn reconcile(old: Option<Node>, element: Element, ids: &mut Ids, enabled: bool) -> Node {
    let enabled = enabled && element.enabled;
    let Element {
        key,
        tag,
        enabled: _,
        bindings,
        tooltip,
        access,
        width,
        height,
        min_width,
        min_height,
        max_width,
        kind,
    } = element;

    let mut node = match old {
        Some(node) if node.kind.same_kind(&kind) => node,
        _ => Node {
            id: ids.next(),
            key,
            tag,
            enabled,
            bindings: Vec::new(),
            tooltip: None,
            access: None,
            width,
            height,
            min_width,
            min_height,
            max_width,
            kind: match &kind {
                Kind::Stack(_) => NodeKind::Stack(StackProps::new(Axis::Vertical), Fade::default()),
                Kind::Grid(data) => NodeKind::Grid(Box::new(GridState {
                    props: data.props.clone(),
                    cells: Vec::new(),
                    widths: Vec::new(),
                    inner: f32::NAN,
                })),
                Kind::Label(_) => NodeKind::Label {
                    text: Text::new(String::new(), 0.0),
                    color: None,
                    links: Vec::new(),
                },
                Kind::List(data) => NodeKind::List(ListState {
                    count: 0,
                    row_height: 0.0,
                    rows: Rc::clone(&data.rows),
                    selected: None,
                    on_select: None,
                    offset: 0.0,
                    glide: None,
                    realized: None,
                }),
                Kind::TextField(_) => NodeKind::TextField(Box::new(FieldState::new())),
                Kind::Scroll(_) => NodeKind::Scroll(ScrollState::default()),
                Kind::Popup(_) => NodeKind::Popup(PopupState::default()),
                Kind::Image(source, stretch) => NodeKind::Image {
                    source: source.clone(),
                    stretch: *stretch,
                    drawn: Rect::default(),
                },
                // The callback is set below.
                Kind::Drawing(_) => NodeKind::Drawing(DrawingState {
                    draw: Box::new(|_| {}),
                    retained: Retained::default(),
                }),
                Kind::Window(_) | Kind::Windows(_) => {
                    panic!("a window must be the root of a view")
                }
            },
            children: Vec::new(),
            desired: Vector2::zero(),
            bounds: Rect::default(),
            clip: None,
        },
    };

    node.key = key;
    node.tag = tag;
    node.enabled = enabled;
    node.bindings = bindings;
    node.tooltip = tooltip;
    node.access = access;
    node.width = width;
    node.height = height;
    node.min_width = min_width;
    node.min_height = min_height;
    node.max_width = max_width;

    match (kind, &mut node.kind) {
        (Kind::Stack(data), NodeKind::Stack(props, _)) => {
            *props = data.props;
            let old = std::mem::take(&mut node.children);
            node.children = reconcile_children(old, data.children, ids, enabled);
        }
        (Kind::Grid(data), NodeKind::Grid(grid)) => {
            grid.props = data.props;
            grid.cells = data.cells;
            let old = std::mem::take(&mut node.children);
            node.children = reconcile_children(old, data.children, ids, enabled);
        }
        (Kind::Label(data), NodeKind::Label { text, color, links }) => {
            text.update(data.text, data.size, data.font, data.flow, data.runs);
            *color = data.color;
            *links = data.links;
            node.children.clear();
        }
        (Kind::List(data), NodeKind::List(list)) => {
            list.count = data.count;
            list.row_height = data.row_height;
            list.rows = data.rows;
            list.selected = data.selected;
            list.on_select = data.on_select;
            // Rows are rebuilt during layout, when the viewport is known. Existing rows are kept
            // so the rebuilt rows can reuse them.
            list.realized = None;
        }
        (Kind::Scroll(child), NodeKind::Scroll(_)) => {
            let old = std::mem::take(&mut node.children);
            node.children = reconcile_children(old, vec![*child], ids, enabled);
        }
        (Kind::Popup(data), NodeKind::Popup(state)) => {
            let PopupData {
                anchor,
                content,
                modal,
                context,
                side,
                on_dismiss,
            } = *data;
            state.modal = modal;
            state.context = context;
            state.side = side;
            state.on_dismiss = on_dismiss;
            state.open |= modal;
            let mut elements = vec![anchor];
            if state.open {
                elements.push(content());
            }
            let old = std::mem::take(&mut node.children);
            node.children = reconcile_children(old, elements, ids, enabled);
        }
        (Kind::TextField(data), NodeKind::TextField(field)) => {
            field.declare(data.value, data.placeholder, data.on_change, data.multiline);
            node.children.clear();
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

    node
}

/// Matches keyed children by key and unkeyed children by their order among unkeyed siblings.
pub(crate) fn reconcile_children(
    old: Vec<Node>,
    elements: Vec<Element>,
    ids: &mut Ids,
    enabled: bool,
) -> Vec<Node> {
    let mut keyed = HashMap::new();
    let mut unkeyed = VecDeque::new();

    for node in old {
        match node.key {
            Some(key) => {
                keyed.insert(key, node);
            }
            None => unkeyed.push_back(node),
        }
    }

    elements
        .into_iter()
        .map(|element| {
            let old = match element.key {
                Some(key) => keyed.remove(&key),
                None => unkeyed.pop_front(),
            };
            reconcile(old, element, ids, enabled)
        })
        .collect()
}

impl Node {
    /// Whether the node responds to clicks and Space or Enter.
    pub fn is_pressable(&self) -> bool {
        self.enabled && matches!(&self.kind, NodeKind::Stack(props, _) if props.is_interactive())
    }

    /// Whether the node can be hovered or pressed: focusable nodes and scroll views, whose
    /// scrollbars take the pointer without taking focus.
    pub fn accepts_pointer(&self) -> bool {
        self.is_focusable() || matches!(self.kind, NodeKind::Scroll(_))
    }

    pub fn is_focusable(&self) -> bool {
        self.enabled
            && match &self.kind {
                NodeKind::Stack(props, _) => props.is_interactive(),
                NodeKind::List(_) | NodeKind::TextField(_) => true,
                NodeKind::Label { links, .. } => !links.is_empty(),
                NodeKind::Grid(_)
                | NodeKind::Scroll(_)
                | NodeKind::Popup(_)
                | NodeKind::Image { .. }
                | NodeKind::Drawing(_) => false,
            }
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

    /// The current offset and maximum offset of a list or scroll view.
    /// The offset a viewport is at or gliding to, and its maximum.
    pub fn scroll_range(&self) -> Option<(f64, f64)> {
        let viewport = self.bounds.height();
        let (offset, glide, max) = match &self.kind {
            NodeKind::List(list) => (list.offset, list.glide, list.max_offset(viewport)),
            NodeKind::Scroll(scroll) => (scroll.offset, scroll.glide, scroll.max_offset(viewport)),
            _ => return None,
        };
        Some((glide.map_or(offset, |glide| glide.to), max))
    }

    /// A viewport's offset, glide, and maximum offset.
    pub fn scroller_mut(&mut self) -> Option<(&mut f64, &mut Option<Glide>, f64)> {
        let viewport = self.bounds.height();
        match &mut self.kind {
            NodeKind::List(list) => {
                let max = list.max_offset(viewport);
                Some((&mut list.offset, &mut list.glide, max))
            }
            NodeKind::Scroll(scroll) => {
                let max = scroll.max_offset(viewport);
                Some((&mut scroll.offset, &mut scroll.glide, max))
            }
            _ => None,
        }
    }

    pub fn find(&self, id: NodeId) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    /// The identities of the nodes containing `id`, outermost first, or `None` if `id` is not
    /// in the tree.
    pub fn ancestors(&self, id: NodeId) -> Option<Vec<NodeId>> {
        if self.id == id {
            return Some(Vec::new());
        }
        self.children.iter().find_map(|child| {
            let mut path = child.ancestors(id)?;
            path.insert(0, self.id);
            Some(path)
        })
    }

    /// The content of an open popup.
    pub fn popup_content(&self) -> Option<&Self> {
        match &self.kind {
            NodeKind::Popup(_) => self.children.get(1),
            _ => None,
        }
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

    /// Open popups in tree order, so a popup follows the popups containing it.
    pub fn open_popups(&self) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.visit(&mut |node| {
            if node.popup_content().is_some() {
                result.push(node.id);
            }
        });
        result
    }

    /// The content of the innermost open popup, which holds keyboard focus.
    pub fn top_popup(&self) -> Option<(NodeId, &Self)> {
        let id = *self.open_popups().last()?;
        Some((id, self.find(id)?.popup_content()?))
    }

    /// Returns focusable node identities in tree order.
    /// The innermost enabled stack with roving focus around `id`, and how it roves. Popup content
    /// is a separate layer, so a group around its anchor does not include it.
    pub fn roving_group(&self, id: NodeId) -> Option<(&Self, Roving)> {
        let mut inner = id;
        for ancestor in self.ancestors(id)?.into_iter().rev() {
            let node = self.find(ancestor)?;
            match &node.kind {
                NodeKind::Popup(_) if node.children.get(1).is_some_and(|c| c.id == inner) => {
                    return None;
                }
                NodeKind::Stack(props, _) if node.enabled => {
                    if let Some(roving) = props.roving {
                        return Some((node, roving));
                    }
                }
                _ => {}
            }
            inner = ancestor;
        }
        None
    }

    pub fn focusables(&self) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.visit(&mut |node| {
            if node.is_focusable() {
                result.push(node.id);
            }
        });
        result
    }

    /// The first focusable node, in tree order, that is tagged `tag` or inside such a node.
    pub fn focusable_tagged(&self, tag: &str) -> Option<NodeId> {
        if self.tag == Some(tag) {
            return self.focusables().first().copied();
        }
        self.children
            .iter()
            .find_map(|child| child.focusable_tagged(tag))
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
