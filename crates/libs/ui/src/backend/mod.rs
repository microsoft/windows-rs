//! The platform contract. A backend provides `run`, which hosts a [`Ui`] in a window,
//! `spawn_background`, which runs work on another thread, `graphemes`, which finds grapheme cluster
//! boundaries on any thread, `decode_image` and `open_image`, and the [`TextSystem`],
//! [`TextLine`], and [`Surface`] types, which implement the traits below. The rest of the crate
//! uses only these items, so another platform replaces this module rather than the core.

use super::*;

#[cfg(windows)]
pub(crate) mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub(crate) use unsupported::*;

/// Shapes text. Held by the [`Ui`] for the life of a window, so a backend can cache fonts here.
/// Clones share those caches; a document keeps one to shape paragraphs again when needed.
pub(crate) trait Typesetter: Clone {
    /// Shapes `text` within `shape.width`, applying the font and decorations of each run.
    /// [`Line::set_max_size`] changes the box later. The colors of runs are applied when the
    /// text is drawn.
    fn shape(&self, text: &str, shape: &Shape, runs: &[Run]) -> TextLine;

    /// Shapes several texts in the same way and maps each line, in order. A backend may shape
    /// and map them in parallel.
    fn shape_all<T: Send>(
        &self,
        texts: &[(&str, Vec<Run>)],
        shape: &Shape,
        map: impl Fn(TextLine) -> T + Sync,
    ) -> Vec<T> {
        texts
            .iter()
            .map(|(text, runs)| map(self.shape(text, shape, runs)))
            .collect()
    }
}

/// How text is shaped.
pub(crate) struct Shape<'a> {
    pub family: &'a str,
    pub size: f32,
    /// Breaks lines at word boundaries within the box width.
    pub wrap: bool,
    /// Ends text that overflows the box with an ellipsis: at the width when not wrapping, or at
    /// the height when wrapping.
    pub trim: bool,
    /// The width of the box. `f32::INFINITY` is unbounded.
    pub width: f32,
}

impl<'a> Shape<'a> {
    /// One line that neither wraps nor trims.
    pub fn line(family: &'a str, size: f32) -> Self {
        Self {
            family,
            size,
            wrap: false,
            trim: false,
            width: f32::INFINITY,
        }
    }
}

/// A line of laid-out text, relative to the layout origin.
pub(crate) struct LineBox {
    /// The text of the line, including trailing whitespace and the newline.
    pub range: Range<usize>,
    /// The length of the newline ending the line, or zero.
    pub newline: usize,
    pub top: f32,
    pub height: f32,
}

/// Shaped text: one line, or a paragraph broken into lines. Offsets are UTF-8 byte offsets into
/// [`text`](Self::text), and positions are relative to the layout origin.
pub(crate) trait Line {
    fn text(&self) -> &str;

    /// The width of the widest line including trailing whitespace, and the height of all lines.
    fn size(&self) -> Vector2;

    /// Sets the box that a paragraph wraps and trims within. `f32::INFINITY` is unbounded.
    fn set_max_size(&mut self, width: f32, height: f32);

    /// The lines in text order.
    fn lines(&self) -> Vec<LineBox>;

    /// The caret at the leading or trailing edge of the character starting at `offset`. The
    /// leading edge of the end of the text is after the last character, on the last line.
    fn caret(&self, offset: usize, trailing: bool) -> Rect;

    /// The caret offset nearest a point, and whether the point is on the trailing side of the
    /// character before that offset. Drawing such a caret after that character keeps it at the
    /// end of a wrapped line rather than at the start of the next. A point past a newline gives
    /// the offset before it.
    fn hit(&self, point: Vector2) -> (usize, bool);

    /// The rectangles covering a range of text.
    fn range_bounds(&self, range: Range<usize>) -> Vec<Rect>;

    /// The text split after each line break opportunity, and the advance of each cluster, both in
    /// text order. The backend breaks lines greedily, adding advances one at a time in `f32` from
    /// the start of each line. Adding them in another order rounds differently.
    fn segments(&self) -> (Vec<Segment>, Vec<f32>);

    /// The vertical metrics of consecutive runs in text order, if available for reflow.
    fn bands(&self) -> Option<Vec<Band>>;

    /// Identifies the layout and the box it is in. Lines with one identity draw the same glyphs.
    fn id(&self) -> LineId;

    /// The bounds of the outlines of the drawn glyphs and decorations, relative to the layout
    /// box, or `None` if nothing is drawn. Rasterization can touch the pixels these bounds
    /// partly cover and their neighbors.
    fn ink(&self) -> Option<Rect>;
}

/// See [`Line::id`].
pub(crate) type LineId = (u64, f32, f32);

/// Runs with the same distances above and below the baseline.
#[derive(Clone, Copy)]
pub(crate) struct Band {
    pub end: u32,
    pub above: f32,
    pub below: f32,
}

impl Band {
    pub fn append_to(self, bands: &mut Vec<Self>) {
        if let Some(last) = bands.last_mut()
            && last.above == self.above
            && last.below == self.below
        {
            last.end = self.end;
        } else {
            bands.push(self);
        }
    }
}

/// Text up to and including a line break opportunity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    /// The end of the segment, relative to the start of the text.
    pub end: u32,
    /// The index of the cluster after its last one that is not trailing whitespace.
    pub word: u32,
    /// The index of the cluster after its trailing whitespace, including a newline.
    pub trailing: u32,
}

/// Draws a frame in device-independent pixels. Colors have straight, not premultiplied, alpha.
pub(crate) trait Render {
    fn clear(&self, color: Rgba);

    /// Fills a rectangle with corners of the given radius.
    fn fill(&self, rect: Rect, radius: f32, color: Rgba);

    fn ellipse(&self, center: Vector2, radii: Vector2, color: Rgba);

    /// Draws the shadow a rounded rectangle casts: the rectangle in `color`, blurred with a
    /// Gaussian of standard deviation `deviation`. The blur reaches up to three deviations
    /// beyond the rectangle, as Direct2D's shadow and Gaussian blur effects do.
    fn shadow(&self, rect: Rect, radius: f32, deviation: f32, color: Rgba);

    /// Strokes a rounded rectangle, centering the line of the given width on its edge.
    fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Rgba);

    /// Clips everything drawn by `draw` to a rectangle.
    fn clip(&self, rect: Rect, draw: &mut dyn FnMut());

    /// Draws a line with its top-left corner at `origin`, in `color` except for the given ranges.
    fn text(&self, origin: Vector2, line: &TextLine, color: Rgba, ranges: &[(Range<usize>, Rgba)]);

    /// Draws an image scaled to a rectangle.
    fn image(&self, source: &ImageSource, rect: Rect);

    /// Strokes connected straight segments through `points`, centering the line of the given
    /// width on them.
    fn polyline(&self, points: impl ExactSizeIterator<Item = Vector2>, width: f32, color: Rgba);

    /// Fills the polygon with corners at `points`.
    fn polygon(&self, points: impl Iterator<Item = Vector2>, color: Rgba);
}
