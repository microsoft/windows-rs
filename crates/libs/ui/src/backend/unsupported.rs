//! Platforms without a backend. `run` fails, so no text system or line is ever created; the empty
//! types keep the core compiling against the same contract as a real backend.

use super::*;
use windows_core::{Error, HRESULT};

pub(crate) enum TextSystem {}

impl Typesetter for TextSystem {
    fn line(&self, _: &str, _: &str, _: f32, _: Option<Range<usize>>) -> TextLine {
        match *self {}
    }

    fn paragraph(&self, _: &str, _: &str, _: f32, _: bool, _: bool) -> TextLine {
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

    fn set_max_size(&mut self, _: f32, _: f32) {
        match *self {}
    }

    fn lines(&self) -> Vec<LineBox> {
        match *self {}
    }

    fn caret(&self, _: usize, _: bool) -> Rect {
        match *self {}
    }

    fn offset_at(&self, _: Vector2) -> usize {
        match *self {}
    }

    fn range_bounds(&self, _: Range<usize>) -> Vec<Rect> {
        match *self {}
    }

    fn clusters(&self) -> Vec<Cluster> {
        match *self {}
    }
}

pub(crate) fn spawn_background(work: Box<dyn FnOnce() + Send>) {
    std::thread::spawn(work);
}

pub(crate) fn run<C: Component>(_: Application, _: C) -> Result<()> {
    Err(Error::new(
        HRESULT(0x80004001_u32 as i32),
        "windows-ui has no backend for this platform",
    ))
}
