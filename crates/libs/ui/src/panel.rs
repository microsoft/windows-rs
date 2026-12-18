use super::*;
use layout::*;

/// Places the children of a [`panel`], for arrangements that stacks and grids do not provide,
/// such as wrapping rows of tags.
///
/// Layout runs in two passes, as in WinUI's `MeasureOverride` and `ArrangeOverride`. `measure`
/// returns the size the panel needs for the width its parent offers, measuring children as
/// needed; `arrange` then places every child within the panel's final size. The children are
/// ordinary elements: they paint, take input and focus, and appear to assistive technology on
/// their own, and focus moves through them in the order they are added.
///
/// Both passes can run more than once per frame and at different widths, so the result should
/// depend only on the layout's fields, the sizes children report, and for an animated layout the
/// clock ([`Arrange::now`]). A layout is part of the declaration and replaced by each
/// [`view`](Component::view); state that outlasts a view, such as where each child's move
/// started, belongs to the component. To animate, an update records where an element is drawn
/// and when it starts moving ([`Context::now`]), keeping nothing while [`Context::animate`] is
/// off, and the layout evaluates the motion at [`Arrange::now`], calling
/// [`Arrange::request_frame`] until it ends.
///
/// ```no_run
/// # use windows_ui::*;
/// /// Stacks children so each overlaps the last by `step`.
/// struct Cascade {
///     step: f32,
/// }
///
/// impl Layout for Cascade {
///     fn measure(&self, width: f32, children: &mut Measure) -> Vector2 {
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
///     fn arrange(&self, _size: Vector2, children: &mut Arrange) {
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
    /// Returns the size the panel's content needs when the panel is offered `width`, which may
    /// be infinite. The panel's own width, height, and limits are applied to the result.
    fn measure(&self, width: f32, children: &mut Measure) -> Vector2;

    /// Places each child within the panel, whose final size is `size`. Positions are relative
    /// to the panel's top left corner.
    fn arrange(&self, size: Vector2, children: &mut Arrange);
}

/// The children of a panel while its [`Layout`] measures it.
pub struct Measure<'a> {
    children: Vec<&'a mut Node>,
    fit: &'a Fit<'a>,
}

impl Measure<'_> {
    /// The number of children.
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// Whether the panel has no children.
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// Measures a child offered `width`, which may be infinite, and returns its desired size
    /// in whole device pixels.
    pub fn measure(&mut self, index: usize, width: f32) -> Vector2 {
        measure(self.children[index], offered(width), self.fit)
    }
}

/// The children of a panel while its [`Layout`] arranges it.
pub struct Arrange<'a, 'b> {
    children: Vec<&'a mut Node>,
    placed: Vec<bool>,
    bounds: Rect,
    realize: &'a mut Realize<'b>,
}

impl Arrange<'_, '_> {
    /// The number of children.
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// Whether the panel has no children.
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// The size a child asked for when it was last measured.
    pub fn desired(&self, index: usize) -> Vector2 {
        self.children[index].desired
    }

    /// The window's clock, for layouts that animate their children. It is the time of the
    /// frame or of the input that led to this arrangement, and never moves backward.
    pub fn now(&self) -> Instant {
        self.realize.now
    }

    /// Whether the system allows animation. Without it, place children where they end up.
    pub fn animate(&self) -> bool {
        self.realize.animate
    }

    /// Arranges the panel again at the next frame without rebuilding the view, so that a layout
    /// can move its children over time as a function of [`now`](Self::now). Call it on each
    /// arrangement until the children are in their places. A window without area suspends
    /// these requests; turning animation off arranges the panel again at once.
    pub fn request_frame(&mut self) {
        self.realize.relayout = true;
    }

    /// Measures a child again, as [`Measure::measure`] does, when the panel is arranged at a
    /// width other than the one it was measured at.
    pub fn measure(&mut self, index: usize, width: f32) -> Vector2 {
        measure(self.children[index], offered(width), &self.realize.fit)
    }

    /// Places a child at `rect`, relative to the panel's top left corner. Edges are snapped to
    /// whole device pixels, and a child that extends past the panel is clipped to it. A child
    /// that is not placed is given no room. Paint, hit testing, and assistive technology follow
    /// the placed position, so an animated layout moves what the user can click.
    pub fn place(&mut self, index: usize, rect: Rect) {
        let coordinate = |value: f32| if value.is_finite() { value } else { 0.0 };
        let (left, top) = (coordinate(rect.left), coordinate(rect.top));
        let rect = Rect::from_xywh(
            self.bounds.left + left,
            self.bounds.top + top,
            extent(coordinate(rect.right) - left),
            extent(coordinate(rect.bottom) - top),
        );
        let child = &mut *self.children[index];
        arrange(child, rect, self.realize);
        let bounds = self.bounds;
        if child.bounds.left < bounds.left
            || child.bounds.top < bounds.top
            || child.bounds.right > bounds.right
            || child.bounds.bottom > bounds.bottom
        {
            child.clip = Some(bounds);
        }
        self.placed[index] = true;
    }
}

/// An offered width as data: NaN and negative widths are zero, and infinity is kept.
fn offered(width: f32) -> f32 {
    if width == f32::INFINITY {
        width
    } else {
        extent(width)
    }
}

/// Positions children with a [`Layout`]. Created with [`panel`].
///
/// The panel adds no role of its own for assistive technology. Modal overlays among its children
/// are not shown to the layout. Edges the layout places are snapped to device pixels, a child that
/// extends past the panel is clipped, and a child left unplaced gets no room.
pub struct Panel {
    frame: Frame,
    data: PanelData,
}

pub(crate) struct PanelData {
    pub layout: Rc<dyn Layout>,
    pub children: Vec<Element>,
}

impl Framed for Panel {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Creates an empty panel whose children `layout` places.
pub fn panel(layout: impl Layout) -> Panel {
    Panel {
        frame: Frame::default(),
        data: PanelData {
            layout: Rc::new(layout),
            children: Vec::new(),
        },
    }
}

impl Panel {
    /// Appends a child.
    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.data.children.push(child.into());
        self
    }

    /// Appends children.
    pub fn children<I>(mut self, children: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<Element>,
    {
        self.data
            .children
            .extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Panel> for Element {
    fn from(value: Panel) -> Self {
        value.frame.build(Kind::Panel(value.data))
    }
}

/// Measures a panel's content through its layout. Modal overlays take no space and are measured
/// against the window, as in stacks.
pub(crate) fn measure_panel(
    layout: &dyn Layout,
    children: &mut [Node],
    available: f32,
    fit: &Fit,
) -> Vector2 {
    let mut flow = Vec::new();
    for child in children {
        if child.in_flow() {
            flow.push(child);
        } else {
            measure(child, fit.window, fit);
        }
    }
    let size = layout.measure(
        available,
        &mut Measure {
            children: flow,
            fit,
        },
    );
    Vector2::new(extent(size.x), extent(size.y))
}

pub(crate) fn arrange_panel(
    layout: &dyn Layout,
    children: &mut [Node],
    bounds: Rect,
    realize: &mut Realize,
) {
    let mut flow = Vec::new();
    for child in children {
        if child.in_flow() {
            flow.push(child);
        } else {
            arrange(
                child,
                Rect::from_xywh(bounds.left, bounds.top, 0.0, 0.0),
                realize,
            );
        }
    }
    let placed = vec![false; flow.len()];
    let mut children = Arrange {
        children: flow,
        placed,
        bounds,
        realize,
    };
    layout.arrange(Vector2::new(bounds.width(), bounds.height()), &mut children);
    let Arrange {
        children,
        placed,
        realize,
        ..
    } = children;
    for (child, placed) in children.into_iter().zip(placed) {
        if !placed {
            arrange(
                child,
                Rect::from_xywh(bounds.left, bounds.top, 0.0, 0.0),
                realize,
            );
        }
    }
}
