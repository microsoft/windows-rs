use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scrollbar {
    pub track: Rect,
    pub thumb: Rect,
    pub max_offset: f64,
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
    pub viewport: f32,
    pub scrollbar: Option<Scrollbar>,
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
        if self.row_height <= 0.0 {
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

    pub(super) fn on_scrollbar(&self, point: Vector2) -> bool {
        self.scrollbar
            .is_some_and(|scrollbar| contains(&scrollbar.track, point))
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
    pub fn scroll(&self) -> ScrollTarget {
        ScrollTarget {
            viewport: self.viewport,
            line: self.row_height as f64,
            scrollbar: self.scrollbar,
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
    },
    /// The text of a label's link on one line, with the link's index in the label.
    Link(usize),
    /// An element with a tooltip. It does not take input, so it does not hide what is beneath.
    Tooltip,
    /// The anchor of a popup that a context request opens. Like a tooltip, it takes no other
    /// input.
    Context,
}

/// The pointer's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    Arrow,
    IBeam,
    Hand,
}

/// The caret offset in a submitted text layout nearest a point.
pub(super) fn text_hit(layout: &Document, origin: Vector2, point: Vector2) -> (usize, bool) {
    layout.hit(Vector2::new(point.x - origin.x, point.y - origin.y))
}

/// An interactive region from the last submitted frame, clipped by its ancestors.
#[derive(Clone)]
pub(crate) struct Target {
    pub id: NodeId,
    pub bounds: Rect,
    pub kind: TargetKind,
}

pub(crate) fn contains(rect: &Rect, point: Vector2) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}
