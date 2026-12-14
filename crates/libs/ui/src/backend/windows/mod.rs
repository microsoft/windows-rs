//! The Windows backend: a Win32 window, Direct2D drawing through Canvas, and DirectWrite text.

use super::*;
use windows_canvas::{Brush, DrawingSession, RoundedRect};
use windows_text::{FontStyle, FontWeight, TextFormat, TextLayout, Trimming, WordWrapping};

#[expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]
mod bindings;
mod host;
mod window;

#[cfg(test)]
pub(crate) use host::Clicks;
pub(crate) use host::run;

/// Runs work on the system thread pool.
pub(crate) fn spawn_background(work: Box<dyn FnOnce() + Send>) {
    windows_threading::submit(work);
}
/// DirectWrite text. The process shares one DirectWrite factory, so this holds no state.
#[derive(Default)]
pub(crate) struct TextSystem;

impl Typesetter for TextSystem {
    fn shape(&self, text: &str, shape: &Shape, runs: &[Run]) -> TextLine {
        let format = TextFormat::new(shape.family, shape.size)
            .with_word_wrapping(if shape.wrap {
                WordWrapping::Wrap
            } else {
                WordWrapping::NoWrap
            })
            .with_trimming(if shape.trim {
                Trimming::Character
            } else {
                Trimming::None
            });
        // DirectWrite rejects infinite sizes; the largest finite value is unbounded in practice.
        let mut layout = TextLayout::new(text, &format, shape.width.min(f32::MAX), f32::MAX);
        for run in runs {
            let range = run.range.clone();
            if let Some(family) = &run.font {
                layout.set_font_family(range.clone(), family);
            }
            if run.bold {
                layout.set_font_weight(range.clone(), FontWeight::BOLD);
            }
            if run.italic {
                layout.set_font_style(range.clone(), FontStyle::Italic);
            }
            if run.underline {
                layout.set_underline(range.clone(), true);
            }
            if run.strikethrough {
                layout.set_strikethrough(range, true);
            }
        }
        TextLine(layout)
    }
}

pub(crate) struct TextLine(TextLayout);

impl Line for TextLine {
    fn text(&self) -> &str {
        self.0.text()
    }

    fn size(&self) -> Vector2 {
        let metrics = self.0.metrics();
        Vector2::new(metrics.width_including_trailing_whitespace, metrics.height)
    }

    fn set_max_size(&mut self, width: f32, height: f32) {
        // DirectWrite rejects infinite sizes; the largest finite value is unbounded in practice.
        self.0
            .set_max_size(width.min(f32::MAX), height.min(f32::MAX));
    }

    fn lines(&self) -> Vec<LineBox> {
        self.0
            .line_metrics()
            .into_iter()
            .map(|line| LineBox {
                range: line.text_range,
                newline: line.newline_length,
                top: line.bounds.top,
                height: line.bounds.height(),
            })
            .collect()
    }

    fn caret(&self, offset: usize, trailing: bool) -> Rect {
        self.0.caret_bounds(offset, trailing)
    }

    fn hit(&self, point: Vector2) -> (usize, bool) {
        // Past the end of a line ending in a newline, DirectWrite hits the leading edge of the
        // newline, which is the offset before it.
        let hit = self.0.hit_test_point(point);
        (hit.caret_position(), hit.is_trailing_hit)
    }

    fn range_bounds(&self, range: Range<usize>) -> Vec<Rect> {
        self.0.range_bounds(range)
    }

    fn clusters(&self) -> Vec<Cluster> {
        self.0
            .cluster_metrics()
            .into_iter()
            .map(|cluster| Cluster {
                range: cluster.text_range,
                whitespace: cluster.is_whitespace,
            })
            .collect()
    }
}

/// Draws with a Direct2D session through one brush whose color changes per call.
pub(crate) struct Direct2D<'a> {
    session: &'a DrawingSession<'a>,
    brush: Brush,
}

impl<'a> Direct2D<'a> {
    pub fn new(session: &'a DrawingSession<'a>) -> Result<Self> {
        let brush = session.create_solid_brush(windows_canvas::ColorF::BLACK)?;
        Ok(Self { session, brush })
    }

    fn brush(&self, color: Rgba) -> &Brush {
        self.brush.set_color(windows_canvas::ColorF::new(
            color.r, color.g, color.b, color.a,
        ));
        &self.brush
    }
}

impl Surface for Direct2D<'_> {
    fn clear(&self, color: Rgba) {
        self.session.clear(windows_canvas::ColorF::new(
            color.r, color.g, color.b, color.a,
        ));
    }

    fn fill(&self, rect: Rect, radius: f32, color: Rgba) {
        let brush = self.brush(color);
        if radius > 0.0 {
            self.session
                .fill_rounded_rect(&RoundedRect::uniform(rect, radius), brush);
        } else {
            self.session.fill_rect(&rect, brush);
        }
    }

    fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        let brush = self.brush(color);
        self.session
            .draw_rounded_rect(&RoundedRect::uniform(rect, radius), brush, width);
    }

    fn clip(&self, rect: Rect, draw: &mut dyn FnMut()) {
        self.session.with_clip(&rect, draw);
    }

    fn text(&self, origin: Vector2, line: &TextLine, color: Rgba, ranges: &[(Range<usize>, Rgba)]) {
        // Each range draws with its own brush through a drawing effect, removed after drawing
        // so the layout holds no device resources between frames.
        for (range, color) in ranges {
            let brush = self
                .session
                .create_solid_brush(windows_canvas::ColorF::new(
                    color.r, color.g, color.b, color.a,
                ))
                .unwrap();
            line.0
                .set_drawing_effect(range.clone(), Some(&brush.to_interface().unwrap()));
        }
        let brush = self.brush(color);
        self.session.draw_text_layout(origin, &line.0, brush);
        if !ranges.is_empty() {
            line.0.set_drawing_effect(.., None);
        }
    }
}
