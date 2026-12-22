//! Platforms without a backend. `run` fails, so no text system or line is ever created; the empty
//! types keep the core compiling against the same contract as a real backend.

use super::*;
use windows_core::{Error, HRESULT};

#[derive(Clone)]
pub(crate) enum TextSystem {}

impl Typesetter for TextSystem {
    fn shape(&self, _: &str, _: &Shape, _: &[Run]) -> TextLine {
        match *self {}
    }
}

pub(crate) enum TextLine {}

impl Line for TextLine {
    fn text(&self) -> &str {
        match *self {}
    }

    fn size(&self) -> Vector2 {
        match *self {}
    }

    fn box_width(&self) -> f32 {
        match *self {}
    }

    fn set_max_size(&mut self, _: f32, _: f32) {
        match *self {}
    }

    fn lines(&self) -> Vec<LineBox> {
        match *self {}
    }

    fn caret(&self, _: usize, _: bool) -> Rect {
        match *self {}
    }

    fn hit(&self, _: Vector2) -> (usize, bool) {
        match *self {}
    }

    fn range_bounds(&self, _: Range<usize>) -> Vec<Rect> {
        match *self {}
    }

    fn segments(&self) -> Vec<Segment> {
        match *self {}
    }

    fn ink(&self) -> Option<Rect> {
        match *self {}
    }
}

pub(crate) struct Surface<'a>(std::convert::Infallible, std::marker::PhantomData<&'a ()>);

impl Render for Surface<'_> {
    fn clear(&self, _: Rgba) {
        match self.0 {}
    }

    fn fill(&self, _: Rect, _: f32, _: Rgba) {
        match self.0 {}
    }

    fn ellipse(&self, _: Vector2, _: Vector2, _: Rgba) {
        match self.0 {}
    }

    fn shadow(&self, _: Rect, _: f32, _: f32, _: Rgba) {
        match self.0 {}
    }

    fn stroke(&self, _: Rect, _: f32, _: f32, _: Rgba) {
        match self.0 {}
    }

    fn clip(&self, _: Rect, _: &mut dyn FnMut()) {
        match self.0 {}
    }

    fn text(&self, _: Vector2, _: &TextLine, _: Rgba, _: &[(Range<usize>, Rgba)]) {
        match self.0 {}
    }

    fn image(&self, _: &ImageSource, _: Rect) {
        match self.0 {}
    }

    fn polyline(&self, _: &[Vector2], _: f32, _: Rgba) {
        match self.0 {}
    }

    fn polygon(&self, _: &[Vector2], _: Rgba) {
        match self.0 {}
    }
}

pub(crate) fn spawn_background(work: Box<dyn FnOnce() + Send>) {
    std::thread::spawn(work);
}

pub(crate) fn reading_order(_: char) -> Option<bool> {
    unreachable!()
}

/// Code point boundaries, where a platform would give grapheme cluster boundaries.
pub(crate) fn graphemes(text: &str) -> Vec<usize> {
    let starts = text.char_indices().map(|(offset, _)| offset);
    starts.chain([text.len()]).collect()
}

pub(crate) fn decode_image(_: &[u8]) -> Result<Pixels> {
    Err(unsupported())
}

pub(crate) fn open_image(_: &std::path::Path) -> Result<Pixels> {
    Err(unsupported())
}

pub(crate) fn run<C: Component>(_: Application, _: C) -> Result<()> {
    Err(unsupported())
}

fn unsupported() -> Error {
    Error::new(
        HRESULT(0x80004001_u32 as i32),
        "windows-ui has no backend for this platform",
    )
}
