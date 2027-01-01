use super::*;
use layout::*;

/// Places the children of a [`panel`], for arrangements that stacks do not provide, such as
/// wrapping rows of tags, a grid, or a virtualized grid of photos.
///
/// Layout runs in two passes, as in WinUI's `MeasureOverride` and `ArrangeOverride`. `measure`
/// returns the size the panel needs for the width its parent offers, measuring children as
/// needed; `arrange` then places every child within the panel's final size. The children are
/// ordinary elements: they paint, take input and focus, and appear to assistive technology on
/// their own, and focus moves through them in the order they are added.
///
/// Both passes can run more than once per frame and at different widths, so the result should
/// depend only on the layout's fields, the sizes children report, and for an animated layout the
/// clock ([`Arrange::now`]). The panel keeps its layout and hands each later view's declaration
/// to [`update`](Self::update), which replaces the layout unless the layout overrides it. So
/// `measure` can keep what it computes, such as column widths, for `arrange`, and a layout that
/// overrides `update` can keep what it measured across views, such as the heights of rows it
/// does not build. State the component decides, such as where each child's move started, belongs
/// to the component. To animate, an update records where an element is drawn and when it starts
/// moving ([`Context::now`]), keeping nothing while [`Context::animate`] is off, and the layout
/// evaluates the motion at [`Arrange::now`], calling [`Arrange::request_frame`] until it ends.
///
/// A layout that sets [`BUILDS`](Self::BUILDS) builds its children while it arranges them, once
/// it knows its size and which part of it can be seen ([`Arrange::visible`]), with the builders
/// its view gave it ([`ViewContext::builder`]). It can then build only the children that can be
/// seen, as a list builds only its visible rows.
///
/// ```no_run
/// # use windows_ui::*;
/// /// Stacks children so each overlaps the last by `step`.
/// struct Cascade {
///     step: f32,
/// }
///
/// impl Layout for Cascade {
///     type Child = ();
///
///     fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
///         let mut size = Vector2::zero();
///         for index in 0..children.len() {
///             let child = children.measure(index, width);
///             let offset = index as f32 * self.step;
///             size.x = size.x.max(offset + child.x);
///             size.y = size.y.max(offset + child.y);
///         }
///         size
///     }
///
///     fn arrange(&mut self, _size: Vector2, children: &mut Arrange) {
///         for index in 0..children.len() {
///             let child = children.desired(index);
///             let offset = index as f32 * self.step;
///             children.place(index, Rect::from_xywh(offset, offset, child.x, child.y));
///         }
///     }
/// }
///
/// let cards: Element = panel(Cascade { step: 24.0 })
///     .children(["One", "Two", "Three"].map(label))
///     .into();
/// ```
pub trait Layout: 'static {
    /// What the layout needs to know about each child besides its size, such as the cell of a
    /// grid child, given with [`Panel::child_with`]. Children added with [`Panel::child`], and
    /// those a building layout builds, have the default. Layouts that need nothing use `()`.
    type Child: Default + 'static;

    /// Whether the layout builds its own children while it arranges them, with
    /// [`Arrange::rebuild`], rather than placing children the view declares. The panel keeps the
    /// children it last built until the layout builds again, so that children with the same key
    /// keep their state. The layout must build them again on its first arrangement after each
    /// view, since they can show the state the view was built from, and panics otherwise; between
    /// views it can keep them while what can be seen is unchanged.
    const BUILDS: bool = false;

    /// Takes the layout the next [`view`](Component::view) declares for the same panel. The
    /// default replaces this layout with `new`. A layout that keeps what it computed across
    /// views, such as the heights of rows it measured, takes the declared fields from `new` and
    /// keeps its own. The panel is the same one when it is at the same place in the view, or has
    /// the same [key](Framed::key), so a panel of the same layout type that takes the place of
    /// another inherits what it kept unless their keys differ.
    fn update(&mut self, new: Self)
    where
        Self: Sized,
    {
        *self = new;
    }

    /// Returns the size the panel's content needs when the panel is offered `width`, which may
    /// be infinite. The panel's own width, height, and limits are applied to the result.
    fn measure(&mut self, width: f32, children: &mut Measure<Self::Child>) -> Vector2;

    /// Places each child within the panel, whose final size is `size`. Positions are relative
    /// to the panel's top left corner.
    fn arrange(&mut self, size: Vector2, children: &mut Arrange<Self::Child>);
}

/// The children of a panel while its [`Layout`] measures it, with the data each was added with.
pub struct Measure<'a, D = ()> {
    children: &'a mut [Node],
    flow: &'a Indices,
    data: &'a [D],
    fit: &'a Fit<'a>,
}

impl<D> Measure<'_, D> {
    /// The number of children.
    pub fn len(&self) -> usize {
        self.flow.len()
    }

    /// Whether the panel has no children.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The data a child was added with.
    pub fn data(&self, index: usize) -> &D {
        &self.data[self.flow.get(index)]
    }

    /// Rounding to whole device pixels at the window's scale.
    pub fn rounding(&self) -> Rounding {
        self.fit.rounding()
    }

    /// Measures a child offered `width`, which may be infinite, and returns its desired size
    /// in whole device pixels.
    pub fn measure(&mut self, index: usize, width: f32) -> Vector2 {
        measure(
            &mut self.children[self.flow.get(index)],
            offered(width),
            self.fit,
        )
    }
}

pub(crate) struct ScrollContent<'a> {
    pub view: &'a mut ScrollViewState,
    pub desired: &'a mut f32,
    pub minimum: f32,
}

/// The children of a panel while its [`Layout`] arranges it, with the data each was added with.
pub struct Arrange<'a, 'b, D = ()> {
    children: &'a mut Vec<Node>,
    flow: Indices,
    data: &'a mut Vec<D>,
    placements: Vec<Option<Placement>>,
    bounds: Rect,
    visible: Rect,
    scroll: Option<ScrollContent<'a>>,
    enabled: bool,
    builds: bool,
    requested: bool,
    /// Whether the layout called [`rebuild`](Self::rebuild).
    rebuilt: bool,
    realize: &'a mut Realize<'b>,
}

#[derive(Clone, Copy)]
struct Placement {
    rect: Rect,
    clip: Option<Rect>,
}

impl<D> Arrange<'_, '_, D> {
    /// The number of children.
    pub fn len(&self) -> usize {
        self.flow.len()
    }

    /// Whether the panel has no children.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The data a child was added with.
    pub fn data(&self, index: usize) -> &D {
        &self.data[self.flow.get(index)]
    }

    /// Rounding to whole device pixels at the window's scale.
    pub fn rounding(&self) -> Rounding {
        self.realize.placement.fit.rounding()
    }

    /// The size a child asked for when it was last measured.
    pub fn desired(&self, index: usize) -> Vector2 {
        self.children[self.flow.get(index)].desired
    }

    /// The part of the panel that can be seen, relative to its top left corner: the panel's
    /// bounds within the window and every enclosing scroll view. It is empty when none of the
    /// panel can be seen. Scrolling arranges the panel again.
    pub fn visible(&self) -> Rect {
        let visible = intersect(self.visible, self.bounds);
        visible.offset(-self.bounds.left, -self.bounds.top)
    }

    /// Refines the estimated height of an auto-height panel that is the direct content of a
    /// [`scroll_view`]. Call after measuring newly built rows and before placing them.
    /// `shift` is the change in height above the row to keep in place, negative if rows
    /// shrank. The viewport moves by that amount, within the new range. A view following
    /// the end stays at the end. Read [`visible`](Self::visible) again for the new bounds.
    ///
    /// Panics if the panel is not the direct, auto-height content of a scroll view.
    pub fn revise_height(&mut self, height: f32, shift: f32) {
        let Some(content) = &mut self.scroll else {
            panic!("only the auto-height content of a scroll view can revise its height");
        };
        let view = &mut content.view;
        let fit = &self.realize.placement.fit;
        let old = view.scroll.max_offset(view.extent as f64);
        *content.desired = fit.ceil(extent(height).max(content.minimum));
        let shift = if shift.is_finite() { shift as f64 } else { 0.0 };
        view.set_height(*content.desired, old, shift, fit);
        self.bounds.top = view.scroll.content_top(0.0);
        self.bounds.bottom = self.bounds.top + view.extent;
    }

    /// The window's clock, for layouts that animate their children. It is the time of the
    /// frame or of the input that led to this arrangement, and never moves backward.
    pub fn now(&self) -> Instant {
        self.realize.placement.now
    }

    /// Whether the system allows animation. Without it, place children where they end up.
    pub fn animate(&self) -> bool {
        self.realize.placement.animate
    }

    /// Arranges the panel again at the next frame without rebuilding the view, so that a layout
    /// can move its children over time as a function of [`now`](Self::now). Call it on each
    /// arrangement until the children are in their places. Only the panel is arranged again, in
    /// the bounds it has; nothing is measured again, so the motion cannot change its size. A
    /// window without area suspends these requests; turning animation off arranges the panel
    /// again at once.
    pub fn request_frame(&mut self) {
        self.requested = true;
    }

    /// Measures a child again, as [`Measure::measure`] does, when the panel is arranged at a
    /// width other than the one it was measured at, or the child was just built.
    pub fn measure(&mut self, index: usize, width: f32) -> Vector2 {
        let child = &mut self.children[self.flow.get(index)];
        measure(child, offered(width), &self.realize.placement.fit)
    }

    /// Places a child at `rect`, relative to the panel's top left corner. Edges are snapped to
    /// whole device pixels. A child placed smaller than its desired size is clipped to where it
    /// is placed, and a child that extends past the panel is clipped to the panel. A child that
    /// is not placed is given no room. Paint, hit testing, and assistive technology follow the
    /// placed position, so an animated layout moves what the user can click. Only the last
    /// placement of each child in a call to [`Layout::arrange`] takes effect.
    pub fn place(&mut self, index: usize, rect: Rect) {
        self.placements[self.flow.get(index)] = Some(Placement {
            rect: finite(rect).offset(self.bounds.left, self.bounds.top),
            clip: None,
        });
    }

    /// Places a child within `slot`, relative to the panel's top left corner, as a grid places
    /// a child in its cell. `horizontal` and `vertical` align a child that does not fill the slot;
    /// with `Stretch`, an `Auto` child fills it. A `Fill` child always fills the slot and a
    /// `Fixed` child keeps its size. A child keeps its `Fixed` or minimum size when the slot is
    /// smaller, and is clipped to the slot.
    pub fn place_in(&mut self, index: usize, slot: Rect, horizontal: Align, vertical: Align) {
        let slot = finite(slot);
        let fit = self.realize.placement.fit;
        let index = self.flow.get(index);
        let child = &self.children[index];
        let (x, width) = place_in_cell(child, Axis::Horizontal, slot.width(), horizontal, &fit);
        let (y, height) = place_in_cell(child, Axis::Vertical, slot.height(), vertical, &fit);
        let rect = Rect::from_xywh(slot.left + x, slot.top + y, width, height);
        self.placements[index] = Some(Placement {
            rect: finite(rect).offset(self.bounds.left, self.bounds.top),
            clip: (width > slot.width() || height > slot.height())
                .then(|| slot.offset(self.bounds.left, self.bounds.top)),
        });
    }

    /// Builds content with a builder the view gave the layout, for an argument known only now,
    /// such as an index or a size. Pass the elements to [`rebuild`](Self::rebuild).
    pub fn build<T>(&self, builder: &Builder<T>, argument: T) -> Element {
        builder.build(self.realize.component, argument)
    }
}

impl<D: Default> Arrange<'_, '_, D> {
    /// Replaces the panel's children with `children`, as a view declares them: a child with the
    /// key, or else the position among unkeyed children, of one already built keeps its state,
    /// such as focus and text field contents. The new children have the default data and are
    /// not measured; measure and place them as usual. Only a layout that
    /// [`BUILDS`](Layout::BUILDS) its children can call it, and only from `arrange`.
    pub fn rebuild(&mut self, children: impl IntoIterator<Item = Element>) {
        assert!(
            self.builds,
            "only a layout that builds its children can rebuild them"
        );
        self.rebuilt = true;
        let elements = children.into_iter().collect();
        *self.children = reconcile_children(
            std::mem::take(self.children),
            elements,
            self.realize.ids,
            Scope {
                enabled: self.enabled,
                metrics: self.realize.metrics,
            },
        );
        self.realize.changes.built = true;
        self.data.clear();
        self.data.resize_with(self.children.len(), D::default);
        self.flow = Indices::new(self.children, Some(&self.realize.placement.fit));
        self.placements = vec![None; self.children.len()];
    }
}

/// A rectangle given by a layout as data: non-finite coordinates are zero, and a size below zero
/// is zero.
fn finite(rect: Rect) -> Rect {
    let coordinate = |value: f32| if value.is_finite() { value } else { 0.0 };
    let (left, top) = (coordinate(rect.left), coordinate(rect.top));
    Rect::from_xywh(
        left,
        top,
        extent(coordinate(rect.right) - left),
        extent(coordinate(rect.bottom) - top),
    )
}

/// An offered width as data: NaN and negative widths are zero, and infinity is kept.
fn offered(width: f32) -> f32 {
    if width == f32::INFINITY {
        width
    } else {
        extent(width)
    }
}

/// Layout indices are child indices unless the panel contains modal overlays.
enum Indices {
    All(usize),
    Filtered(Vec<usize>),
}

impl Indices {
    fn new(children: &mut [Node], fit: Option<&Fit>) -> Self {
        let Some(first) = children.iter().position(|child| !child.in_flow()) else {
            return Self::All(children.len());
        };
        let mut indices = Vec::with_capacity(children.len() - 1);
        indices.extend(0..first);
        for (index, child) in children.iter_mut().enumerate().skip(first) {
            if child.in_flow() {
                indices.push(index);
            } else if let Some(fit) = fit {
                measure(child, fit.window, fit);
            }
        }
        Self::Filtered(indices)
    }

    fn len(&self) -> usize {
        match self {
            Self::All(len) => *len,
            Self::Filtered(indices) => indices.len(),
        }
    }

    fn get(&self, index: usize) -> usize {
        match self {
            Self::All(_) => index,
            Self::Filtered(indices) => indices[index],
        }
    }
}

/// Positions children with a [`Layout`]. Created with [`panel`].
///
/// The panel adds no role of its own for assistive technology. Modal overlays among its children
/// are not shown to the layout.
pub struct Panel<L: Layout> {
    frame: Frame,
    layout: Box<Typed<L>>,
    children: Vec<Element>,
}

pub(crate) struct PanelData {
    pub layout: Box<dyn Erased>,
    pub children: Vec<Element>,
}

impl<L: Layout> Framed for Panel<L> {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Creates an empty panel whose children `layout` places.
pub fn panel<L: Layout>(layout: L) -> Panel<L> {
    Panel {
        frame: Frame::default(),
        layout: Typed::new(layout),
        children: Vec::new(),
    }
}

impl<L: Layout> Panel<L> {
    /// Returns the layout being declared, not the layout retained from a previous view.
    pub fn layout_mut(&mut self) -> &mut L {
        &mut self.layout.layout
    }

    /// Appends a child with the default data.
    pub fn child(self, child: impl Into<Element>) -> Self {
        self.child_with(L::Child::default(), child)
    }

    /// Appends a child with the data its layout needs.
    pub fn child_with(mut self, data: L::Child, child: impl Into<Element>) -> Self {
        assert!(
            !L::BUILDS,
            "a layout that builds its children takes none from the view"
        );
        self.layout.data.push(data);
        self.children.push(child.into());
        self
    }

    /// Appends children with the default data.
    pub fn children<I>(self, children: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<Element>,
    {
        children.into_iter().fold(self, Self::child)
    }
}

impl<L: Layout> From<Panel<L>> for Element {
    fn from(value: Panel<L>) -> Self {
        value.frame.build(Kind::Panel(PanelData {
            layout: value.layout,
            children: value.children,
        }))
    }
}
/// A [`Layout`] with its children's data, without its types.
pub(crate) trait Erased: Any {
    /// Measures the content through the layout. Modal overlays take no space and are measured
    /// against the window, as in stacks.
    fn measure(&mut self, width: f32, children: &mut [Node], fit: &Fit) -> Vector2;

    /// Returns whether the layout requested another frame.
    fn arrange(
        &mut self,
        children: &mut Vec<Node>,
        bounds: &mut Rect,
        visible: Rect,
        enabled: bool,
        scroll: Option<ScrollContent>,
        realize: &mut Realize,
    ) -> bool;

    fn builds(&self) -> bool;

    fn needs_rebuild(&self) -> bool;

    /// Hands the layout and child data of a declaration of the same layout type to this one, or
    /// returns a declaration of another type.
    fn update(&mut self, new: Box<dyn Erased>) -> Option<Box<dyn Erased>>;
}

/// Applies a panel's new declaration: a layout of the same type updates from it, and a layout of
/// another type is replaced.
pub(crate) fn update_layout(layout: &mut Box<dyn Erased>, new: Box<dyn Erased>) {
    if let Some(new) = layout.update(new) {
        *layout = new;
    }
}

struct Typed<L: Layout> {
    layout: L,
    /// The data of every child, including modal overlays, in order. A layout that builds its
    /// children is declared with none and keeps those it built, which have the default.
    data: Vec<L::Child>,
    /// A layout that builds its children must rebuild them after each view.
    needs_rebuild: bool,
}

impl<L: Layout> Typed<L> {
    fn new(layout: L) -> Box<Self> {
        Box::new(Self {
            layout,
            data: Vec::new(),
            needs_rebuild: L::BUILDS,
        })
    }
}

impl<L: Layout> Erased for Typed<L> {
    fn measure(&mut self, width: f32, children: &mut [Node], fit: &Fit) -> Vector2 {
        self.data.resize_with(children.len(), L::Child::default);
        let flow = Indices::new(children, Some(fit));
        let size = self.layout.measure(
            width,
            &mut Measure {
                children,
                flow: &flow,
                data: &self.data,
                fit,
            },
        );
        Vector2::new(extent(size.x), extent(size.y))
    }

    fn arrange(
        &mut self,
        children: &mut Vec<Node>,
        bounds: &mut Rect,
        visible: Rect,
        enabled: bool,
        scroll: Option<ScrollContent>,
        realize: &mut Realize,
    ) -> bool {
        self.data.resize_with(children.len(), L::Child::default);
        let flow = Indices::new(children, None);
        let mut state = Arrange {
            placements: vec![None; children.len()],
            children,
            flow,
            data: &mut self.data,
            bounds: *bounds,
            visible,
            scroll,
            enabled,
            builds: L::BUILDS,
            requested: false,
            rebuilt: false,
            realize,
        };
        self.layout
            .arrange(Vector2::new(bounds.width(), bounds.height()), &mut state);
        *bounds = state.bounds;
        let bounds = *bounds;
        let Arrange {
            children,
            placements,
            rebuilt,
            requested,
            realize,
            ..
        } = state;
        assert!(
            !self.needs_rebuild || rebuilt,
            "a layout that builds its children must build them again after each view"
        );
        self.needs_rebuild = false;
        // Arranging a subtree can clamp scroll offsets. Do it only at its final placement,
        // after the layout has finished measuring and placing children.
        let origin = Rect::from_xywh(bounds.left, bounds.top, 0.0, 0.0);
        let fit = realize.placement.fit;
        for (child, placement) in children.iter_mut().zip(placements) {
            let Some(placement) = placement else {
                arrange(child, origin, &mut realize.placement);
                continue;
            };
            arrange(child, placement.rect, &mut realize.placement);
            let placed = child.bounds;
            let mut clip = (fit.exceeds(child.desired.x, placed.width())
                || fit.exceeds(child.desired.y, placed.height()))
            .then_some(placed);
            if placed.left < bounds.left
                || placed.top < bounds.top
                || placed.right > bounds.right
                || placed.bottom > bounds.bottom
            {
                clip = Some(clip.map_or(bounds, |clip| intersect(clip, bounds)));
            }
            if let Some(slot) = placement.clip {
                clip = Some(clip.map_or(slot, |clip| intersect(clip, slot)));
            }
            child.clip = clip;
        }
        requested
    }

    fn builds(&self) -> bool {
        L::BUILDS
    }

    fn needs_rebuild(&self) -> bool {
        self.needs_rebuild
    }

    fn update(&mut self, new: Box<dyn Erased>) -> Option<Box<dyn Erased>> {
        if !(&*new as &dyn Any).is::<Self>() {
            return Some(new);
        }
        let new = (new as Box<dyn Any>).downcast::<Self>().unwrap();
        self.layout.update(new.layout);
        self.needs_rebuild = L::BUILDS;
        // A layout that builds its children keeps the data of those it built.
        if !L::BUILDS {
            self.data = new.data;
        }
        None
    }
}

/// The layout of a new panel node, replaced when its declaration is applied.
pub(crate) fn placeholder() -> Box<dyn Erased> {
    struct Placeholder;

    impl Layout for Placeholder {
        type Child = ();

        fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
            Vector2::zero()
        }

        fn arrange(&mut self, _: Vector2, _: &mut Arrange) {}
    }

    Typed::new(Placeholder)
}
