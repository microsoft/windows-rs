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

/// Shapes text into single lines. Held by the [`Ui`] for the life of a window, so a backend can
/// cache fonts here.
pub(crate) trait Typesetter {
    /// Shapes `text` without wrapping, underlining the `underline` range if one is given.
    fn line(
        &self,
        text: &str,
        family: &str,
        size: f32,
        underline: Option<Range<usize>>,
    ) -> TextLine;

    /// Shapes `text` for a box set later with [`Line::set_max_size`]. Wrapping breaks lines at
    /// word boundaries within the box width. Trimming ends text that overflows the box with an
    /// ellipsis: at the width when not wrapping, or at the height when wrapping.
    fn paragraph(&self, text: &str, family: &str, size: f32, wrap: bool, trim: bool) -> TextLine;
}

/// A line of laid-out text, relative to the layout origin.
pub(crate) struct LineBox {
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

    /// The caret at the leading or trailing edge of the character starting at `offset`.
    fn caret(&self, offset: usize, trailing: bool) -> Rect;

    /// The caret offset nearest a point.
    fn offset_at(&self, point: Vector2) -> usize;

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

    /// Draws a line with its top-left corner at `origin`.
    fn text(&self, origin: Vector2, line: &TextLine, color: Rgba);
}
