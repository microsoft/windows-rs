//! The platform contract. A backend provides `run`, which hosts a [`Ui`] in a window,
//! `spawn_background`, which runs work on another thread, and the [`TextSystem`], [`TextLine`],
//! and [`Surface`] implementations below. The rest of the crate uses only these items, so another
//! platform replaces this module rather than the core.

use super::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub(crate) use unsupported::*;

/// Shapes text. Held by the [`Ui`] for the life of a window, so a backend can cache fonts here.
pub(crate) trait Typesetter {
    /// Shapes `text` within `shape.width`, applying the font and decorations of each run.
    /// [`Line::set_max_size`] changes the box later. The colors of runs are applied when the
    /// text is drawn.
    fn shape(&self, text: &str, shape: &Shape, runs: &[Run]) -> TextLine;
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

    /// The grapheme clusters in text order.
    fn clusters(&self) -> Vec<Cluster>;
}

/// A grapheme cluster: the unit the caret moves over.
pub(crate) struct Cluster {
    pub range: Range<usize>,
    pub whitespace: bool,
}

/// Draws a frame in device-independent pixels. Colors have straight, not premultiplied, alpha.
pub(crate) trait Surface {
    fn clear(&self, color: Rgba);

    /// Fills a rectangle with corners of the given radius.
    fn fill(&self, rect: Rect, radius: f32, color: Rgba);

    /// Strokes a rounded rectangle, centering the line of the given width on its edge.
    fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Rgba);

    /// Clips everything drawn by `draw` to a rectangle.
    fn clip(&self, rect: Rect, draw: &mut dyn FnMut());

    /// Draws a line with its top-left corner at `origin`, in `color` except for the given ranges.
    fn text(&self, origin: Vector2, line: &TextLine, color: Rgba, ranges: &[(Range<usize>, Rgba)]);
}
