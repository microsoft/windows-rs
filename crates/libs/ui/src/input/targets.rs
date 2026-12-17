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
    pub top: f32,
    pub offset: f64,
    pub row_height: f32,
    /// Device pixels per layout unit, to which row edges are rounded.
    pub scale: f32,
    pub count: usize,
    /// The height of the region rows are shown in.
    pub viewport: f32,
    pub width: f32,
    pub scrollbar: Option<Scrollbar>,
    pub scrollbar_x: Option<Scrollbar>,
    /// The index of the first row built, and the keys of the rows built from it.
    pub first: usize,
    pub keys: Rc<[Key]>,
}

impl ListTarget {
    /// The key of the row drawn at `index`.
    pub(super) fn key(&self, index: usize) -> Option<Key> {
        self.keys.get(index.checked_sub(self.first)?).copied()
    }

    pub(super) fn row_at(&self, point: Vector2) -> Option<usize> {
        // Rows scrolled under the header are not shown there.
        if self.row_height <= 0.0 || point.y < self.top || point.y >= self.top + self.viewport {
            return None;
        }
        let y = (point.y - self.top) as f64 + self.offset;
        let index = (y / self.row_height as f64).floor();
        if index < 0.0 || index as usize >= self.count {
            return None;
        }
        // Rows are drawn between edges rounded to device pixels, so a point up to half a pixel
        // from an edge can belong to the neighboring row.
        let mut index = index as usize;
        let edge = |index: usize| {
            let top = self.top + (index as f64 * self.row_height as f64 - self.offset) as f32;
            (top * self.scale).round() / self.scale
        };
        if point.y < edge(index) {
            index = index.checked_sub(1)?;
        } else if point.y >= edge(index + 1) {
            index += 1;
        }
        (index < self.count).then_some(index)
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
                viewport: self.width,
                line: theme::SCROLL_LINE as f64,
                scrollbar: self.scrollbar_x,
            },
            Axis::Vertical => ScrollTarget {
                viewport: self.viewport,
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
    /// A scroll view's visible region, which receives the wheel but is not hit by the pointer.
    Viewport(ScrollTarget),
    /// A scroll view's scrollbar track, drawn over its content.
    Scrollbar(ScrollTarget),
    /// The content of an open popup. It starts a layer: the targets after it, up to the next
    /// layer, are within the content.
    Layer,
    /// The submitted text layout and the window position of its origin.
    TextField {
        layout: Rc<Document>,
        origin: Vector2,
        /// The text a password field masked in `layout`.
        password: Option<Rope>,
    },
    /// The text of a label's link on one line, with the link's index in the label.
    Link(usize),
    /// An element with a tooltip. It does not take input, so it does not hide what is beneath.
    Tooltip,
    /// The anchor of a popup that a context request opens. Like a tooltip, it takes no other
    /// input.
    Context,
    /// A stack with a hover handler, with its bounds before clipping. Like a tooltip, it does
    /// not hide what is beneath.
    Hover(Rect),
    /// A focusable stack without a click or drag handler, which a press focuses.
    Focus,
    /// An element with an access key and where its tip is shown. It takes only the key.
    AccessKey {
        key: char,
        placement: KeyTipPlacement,
    },
    /// An element with wheel handlers, with its bounds before clipping. It takes only the wheel.
    Wheel(Rect),
}

impl TargetKind {
    /// Whether the target is hit by pointer presses and decides hover state and the cursor.
    pub(super) fn takes_pointer(&self) -> bool {
        !matches!(
            self,
            Self::Viewport(_)
                | Self::Layer
                | Self::Tooltip
                | Self::Context
                | Self::AccessKey { .. }
                | Self::Hover(_)
                | Self::Wheel(_)
        )
    }
}

/// The caret offset in a submitted text layout nearest a point, in the text of a password field
/// rather than its masked layout.
pub(super) fn text_hit(
    layout: &Document,
    origin: Vector2,
    password: Option<&Rope>,
    point: Vector2,
) -> (usize, bool) {
    let (offset, upstream) = layout.hit(Vector2::new(point.x - origin.x, point.y - origin.y));
    match password {
        Some(text) => (unmask(text, offset), upstream),
        None => (offset, upstream),
    }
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
