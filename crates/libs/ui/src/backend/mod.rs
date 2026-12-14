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
}

/// A shaped line of text. Offsets are UTF-8 byte offsets into [`text`](Self::text), and positions
/// are relative to the line origin.
pub(crate) trait Line {
    fn text(&self) -> &str;

    /// The width including trailing whitespace, and the line height.
    fn size(&self) -> Vector2;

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
