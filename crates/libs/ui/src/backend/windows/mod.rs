//! The Windows backend: a Win32 window, Direct2D drawing through Canvas, and DirectWrite text.

use super::*;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use windows_canvas::{
    Bitmap, Brush, DrawingSession, GpuDevice, ImageData, Path, PathBuilder, RectShadow,
    RoundedRect, is_device_lost,
};
use windows_core::{Error, HRESULT};
use windows_text::{
    FontStyle, FontWeight, GlyphOrientation, TextFormat, TextLayout, Trimming, WordWrapping,
};

#[expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]
mod bindings;
pub mod canvas;
pub(crate) use canvas::DrawingTarget;
mod files;
mod host;
#[cfg(not(feature = "accessibility"))]
mod no_uia;
#[cfg(not(feature = "accessibility"))]
use no_uia as uia;
#[cfg(feature = "accessibility")]
mod uia;
mod window;

pub(crate) use host::run;
#[cfg(test)]
pub(crate) use host::{Clicks, virtual_key};
#[cfg(all(test, feature = "accessibility"))]
pub(crate) use uia::{Notice, Property, notices};

/// Paints frames into an offscreen target on a WARP device, for [`testing`](crate::testing).
#[cfg(any(test, feature = "testing"))]
pub(crate) struct Offscreen {
    device: GpuDevice,
    images: Images,
    /// The last frame's target, with the width, height and DPI it was created with.
    target: Option<((u32, u32, f32), Rc<windows_canvas::RenderTarget>)>,
}

#[cfg(any(test, feature = "testing"))]
impl Offscreen {
    pub fn new() -> Result<Self> {
        Ok(Self {
            device: GpuDevice::new_warp()?,
            images: Images::default(),
            target: None,
        })
    }

    /// Paints a frame of `size` device-independent pixels at `scale` device pixels each, and
    /// returns the target holding it, which the next frame of that pixel size and scale draws over.
    /// Direct3D frees a dropped target only when the device is flushed, which nothing here does.
    pub fn draw(
        &mut self,
        size: Vector2,
        scale: f32,
        paint: impl FnOnce(&Surface),
    ) -> Result<Rc<windows_canvas::RenderTarget>> {
        let width = (size.x * scale).ceil().max(1.0) as u32;
        let height = (size.y * scale).ceil().max(1.0) as u32;
        let dpi = 96.0 * scale;
        let key = (width, height, dpi);
        let target = match self.target.take().filter(|last| last.0 == key) {
            Some((_, target)) => target,
            None => Rc::new(
                self.device
                    .create_render_target_with_dpi(width, height, dpi, dpi)?,
            ),
        };
        target.draw(|session| {
            Direct2D::draw(session, &self.device, &self.images, |surface| {
                paint(surface);
            })
        })?;
        self.target = Some((key, Rc::clone(&target)));
        Ok(target)
    }
}

/// Runs work on the system thread pool.
pub(crate) fn spawn_background(work: Box<dyn FnOnce() + Send>) {
    windows_threading::submit(work);
}

/// The grapheme cluster boundaries in `text`, from 0 to its length, by the character break
/// iterator of the system's ICU (`icuuc.dll`, Windows 10 1703 and later).
pub(crate) fn graphemes(text: &str) -> Vec<usize> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut offsets = Vec::with_capacity(wide.len() + 1);
    for (offset, ch) in text.char_indices() {
        offsets.extend(std::iter::repeat_n(offset, ch.len_utf16()));
    }
    offsets.push(text.len());
    let mut status = bindings::U_ZERO_ERROR;
    let length = i32::try_from(wide.len()).unwrap();
    unsafe {
        let iterator = bindings::ubrk_open(
            bindings::UBRK_CHARACTER,
            std::ptr::null(),
            wide.as_ptr(),
            length,
            &mut status,
        );
        // Warnings are negative and errors positive.
        assert!(status <= bindings::U_ZERO_ERROR, "{status}");
        let mut boundaries = Vec::new();
        let mut boundary = bindings::ubrk_first(iterator);
        while boundary != bindings::UBRK_DONE {
            boundaries.push(offsets[boundary as usize]);
            boundary = bindings::ubrk_next(iterator);
        }
        bindings::ubrk_close(iterator);
        boundaries
    }
}

/// Decodes an image with the Windows Imaging Component.
pub(crate) fn decode_image(bytes: &[u8]) -> Result<Pixels> {
    com()?;
    ImageData::decode(bytes).map(pixels)
}

/// Decodes an image file with the Windows Imaging Component.
pub(crate) fn open_image(path: &std::path::Path) -> Result<Pixels> {
    com()?;
    ImageData::open(path).map(pixels)
}

fn pixels(image: ImageData) -> Pixels {
    Pixels {
        width: image.width(),
        height: image.height(),
        data: image.into_pixels(),
    }
}

/// Keeps a multithreaded apartment for the rest of the process, so the Windows Imaging Component
/// works on any thread that has not joined an apartment, such as the thread pool.
fn com() -> Result<()> {
    static MTA: OnceLock<HRESULT> = OnceLock::new();
    MTA.get_or_init(|| windows_core::init_mta().map_or_else(|error| error.code(), |()| HRESULT(0)))
        .ok()
}

/// GPU copies of image sources for one device, keyed by the address of their pixels. Each entry's
/// weak reference keeps that address from being reused while the entry exists. An image larger
/// than the device allows is not drawn: its entry is `None` and not retried. Other failures to
/// create a copy fail the frame and are not kept.
#[derive(Default)]
pub(crate) struct Images(pub(crate) RefCell<HashMap<usize, (Weak<Pixels>, Option<Bitmap>)>>);

/// DirectWrite text. The process shares one DirectWrite factory.
#[derive(Clone, Default)]
pub(crate) struct TextSystem;

impl Typesetter for TextSystem {
    fn shape(&self, text: &str, shape: &Shape, runs: &[Run]) -> TextLine {
        layout(text, &format(shape), shape, runs)
    }

    // DirectWrite shapes on the first query, and the shared factory is thread-safe, so large
    // batches are split into runs of paragraphs that a few pool workers take in turn. Beyond about
    // eight threads, DirectWrite contention adds CPU time without saving wall time.
    fn shape_all<T: Send>(
        &self,
        texts: &[(&str, Vec<Run>)],
        shape: &Shape,
        map: impl Fn(TextLine) -> T + Sync,
    ) -> Vec<T> {
        const CHUNK_BYTES: usize = 16 * 1024;
        const WORKERS: usize = 8;
        let format = &format(shape);
        let mut chunks = vec![];
        let mut start = 0;
        let mut bytes = 0;
        for (index, (text, _)) in texts.iter().enumerate() {
            bytes += text.len();
            if bytes >= CHUNK_BYTES {
                chunks.push(&texts[start..=index]);
                start = index + 1;
                bytes = 0;
            }
        }
        if start < texts.len() {
            chunks.push(&texts[start..]);
        }
        let next = AtomicUsize::new(0);
        let results: Vec<Mutex<Vec<T>>> = chunks.iter().map(|_| Mutex::default()).collect();
        windows_threading::for_each(0..WORKERS.min(chunks.len()), |_| {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(chunk) = chunks.get(index) else {
                    break;
                };
                *results[index].lock().unwrap() = chunk
                    .iter()
                    .map(|(text, runs)| map(layout(text, format, shape, runs)))
                    .collect();
            }
        });
        results
            .into_iter()
            .flat_map(|result| result.into_inner().unwrap())
            .collect()
    }
}

fn format(shape: &Shape) -> TextFormat {
    // DirectWrite builds the ellipsis from the format even when the text fits. Reuse the
    // last two single-line formats so alternating body and caption text can share their signs.
    if shape.trim && !shape.wrap {
        struct Entry {
            family: String,
            size: f32,
            format: TextFormat,
        }
        thread_local! {
            static TRIMMED: RefCell<[Option<Entry>; 2]> = const { RefCell::new([None, None]) };
        }
        return TRIMMED.with_borrow_mut(|entries| {
            if let Some(entry) = entries
                .iter()
                .flatten()
                .find(|entry| entry.size == shape.size && entry.family == shape.family)
            {
                return entry.format.clone();
            }
            let format = new_format(shape);
            entries.rotate_right(1);
            entries[0] = Some(Entry {
                family: shape.family.to_owned(),
                size: shape.size,
                format: format.clone(),
            });
            format
        });
    }
    new_format(shape)
}

fn new_format(shape: &Shape) -> TextFormat {
    TextFormat::new(shape.family, shape.size)
        .with_word_wrapping(if shape.wrap {
            WordWrapping::Wrap
        } else {
            WordWrapping::NoWrap
        })
        .with_trimming(if shape.trim {
            Trimming::Character
        } else {
            Trimming::None
        })
}

fn layout(text: &str, format: &TextFormat, shape: &Shape, runs: &[Run]) -> TextLine {
    // DirectWrite rejects infinite sizes; the largest finite value is unbounded in practice.
    let mut layout = TextLayout::new(text, format, shape.width.min(f32::MAX), f32::MAX);
    for run in runs {
        let range = run.range.clone();
        if let Some(family) = &run.font {
            layout.set_font_family(range.clone(), family);
        }
        match run.weight {
            Weight::Normal => {}
            Weight::Semibold => layout.set_font_weight(range.clone(), FontWeight::SEMI_BOLD),
            Weight::Bold => layout.set_font_weight(range.clone(), FontWeight::BOLD),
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
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    TextLine(layout, (id, shape.width, f32::INFINITY), OnceCell::new())
}

pub(crate) struct TextLine(TextLayout, LineId, OnceCell<Option<Rect>>);

impl Line for TextLine {
    fn text(&self) -> &str {
        self.0.text()
    }

    fn size(&self) -> Vector2 {
        let metrics = self.0.metrics();
        Vector2::new(metrics.width_including_trailing_whitespace, metrics.height)
    }

    fn set_max_size(&mut self, width: f32, height: f32) {
        self.1 = (self.1.0, width, height);
        self.2 = OnceCell::new();
        // DirectWrite rejects infinite sizes; the largest finite value is unbounded in practice.
        self.0
            .set_max_size(width.min(f32::MAX), height.min(f32::MAX));
    }

    fn id(&self) -> LineId {
        self.1
    }

    fn lines(&self) -> Vec<LineBox> {
        self.0
            .line_metrics()
            .into_iter()
            .map(|line| LineBox {
                range: line.text_range,
                newline: line.newline_length,
                top: line.bounds.top,
                height: line.height,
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

    fn segments(&self) -> (Vec<Segment>, Vec<f32>) {
        let clusters = self.0.cluster_metrics();
        let mut segments: Vec<Segment> = Vec::new();
        let (mut start, mut word) = (0, 0);
        for (index, cluster) in (1..).zip(&clusters) {
            // Whitespace that no break follows, such as a no-break space, joins the word.
            if !cluster.is_whitespace {
                word = index;
            }
            // The last cluster always allows a break, as text ends with one.
            if cluster.can_wrap_line_after {
                let end = u32::try_from(cluster.text_range.end).unwrap();
                match segments.last_mut() {
                    // Whitespace hangs after a line, so a line never breaks before a segment
                    // of only whitespace; it extends the previous segment's whitespace.
                    Some(last) if word <= start => {
                        last.end = end;
                        last.trailing = index;
                    }
                    _ => segments.push(Segment {
                        end,
                        word,
                        trailing: index,
                    }),
                }
                start = index;
            }
        }
        let advances = clusters.iter().map(|cluster| cluster.width).collect();
        (segments, advances)
    }

    fn bands(&self) -> Option<Vec<Band>> {
        let mut runs = self.0.glyph_runs();
        runs.sort_unstable_by_key(|run| run.text_range.start);
        let mut bands = Vec::new();
        let mut start = 0;
        for run in runs {
            if run.text_range.start != start {
                return None;
            }
            start = run.text_range.end;
            let end = u32::try_from(run.text_range.end).unwrap();
            let metrics = run.font_face.metrics();
            // Multiply before dividing to round as DirectWrite does, since heights must be equal.
            let em = f32::from(metrics.design_units_per_em);
            let scale = |units: f32| units * run.font_size / em;
            // DirectWrite's default horizontal spacing puts the line gap above the baseline.
            let above = scale(f32::from(metrics.ascent) + f32::from(metrics.line_gap));
            let below = scale(f32::from(metrics.descent));
            Band { end, above, below }.append_to(&mut bands);
        }
        (start == self.text().len() && start != 0).then_some(bands)
    }

    fn ink(&self) -> Option<Rect> {
        *self.2.get_or_init(|| self.measure_ink())
    }
}

impl TextLine {
    fn measure_ink(&self) -> Option<Rect> {
        let mut ink: Option<Rect> = None;
        let mut add = |rect: Rect| {
            ink = Some(match ink {
                Some(ink) => Rect::new(
                    ink.left.min(rect.left),
                    ink.top.min(rect.top),
                    ink.right.max(rect.right),
                    ink.bottom.max(rect.bottom),
                ),
                None => rect,
            });
        };
        for run in self.0.glyph_runs() {
            // windows-ui lays out horizontal text only.
            assert!(run.orientation == GlyphOrientation::Degrees0 && !run.is_sideways);
            let scale = run.font_size / f32::from(run.font_face.metrics().design_units_per_em);
            let ids: Vec<u16> = run.glyphs.iter().map(|glyph| glyph.id).collect();
            let metrics = run.font_face.glyph_metrics_many(&ids);
            for (glyph, m) in run.glyphs.iter().zip(metrics) {
                let advance = m.advance_width as f32;
                let (left, right) = (
                    m.left_side_bearing as f32,
                    advance - m.right_side_bearing as f32,
                );
                let top = (m.vertical_origin_y - m.top_side_bearing) as f32;
                let bottom =
                    (m.vertical_origin_y - m.advance_height as i32 + m.bottom_side_bearing) as f32;
                if left < right && bottom < top {
                    let origin = glyph.position;
                    add(Rect::new(
                        origin.x + left * scale,
                        origin.y - top * scale,
                        origin.x + right * scale,
                        origin.y - bottom * scale,
                    ));
                }
            }
        }
        for decoration in self.0.decorations() {
            add(decoration.bounds);
        }
        ink
    }
}

/// The surface frames are drawn on.
pub(crate) type Surface<'a> = Direct2D<'a>;

/// Draws with a Direct2D session through one brush whose color changes per call.
pub(crate) struct Direct2D<'a> {
    session: &'a DrawingSession<'a>,
    device: &'a GpuDevice,
    brush: Brush,
    /// Created by the first shadow in the frame, and reused by the rest.
    shadow: OnceCell<RectShadow>,
    images: &'a Images,
    /// Returned once painting is done since `Render` calls do not fail.
    error: Cell<Option<Error>>,
}

impl<'a> Direct2D<'a> {
    /// Paints with `session` on `device`, using GPU copies of images from `images`, which must
    /// belong to the same device. Device loss takes precedence over the first drawing error.
    /// Copies of images that have been dropped are released.
    pub fn draw(
        session: &'a DrawingSession<'a>,
        device: &'a GpuDevice,
        images: &'a Images,
        paint: impl FnOnce(&Self),
    ) -> Result<()> {
        let brush = session.create_solid_brush(windows_canvas::ColorF::BLACK)?;
        images
            .0
            .borrow_mut()
            .retain(|_, (pixels, _)| pixels.strong_count() > 0);
        let surface = Self {
            session,
            device,
            brush,
            shadow: OnceCell::new(),
            images,
            error: Cell::new(None),
        };
        paint(&surface);
        surface.error.take().map_or(Ok(()), Err)
    }

    fn fail(&self, error: Error) {
        let error = match self.error.take() {
            Some(first) if is_device_lost(first.code()) || !is_device_lost(error.code()) => first,
            _ => error,
        };
        self.error.set(Some(error));
    }

    /// Builds a path through `points`, closed and filled or open and hollow.
    fn path(&self, mut points: impl Iterator<Item = Vector2>, closed: bool) -> Option<Path> {
        let first = points.next()?;
        let built = PathBuilder::new(self.device).and_then(|builder| {
            let mut figure = if closed {
                builder.begin(first)
            } else {
                builder.begin_hollow(first)
            };
            for point in points {
                figure = figure.line_to(point);
            }
            if closed {
                figure.close().build()
            } else {
                figure.end_open().build()
            }
        });
        built.map_err(|error| self.fail(error)).ok()
    }

    fn brush(&self, color: Rgba) -> &Brush {
        self.brush.set_color(windows_canvas::ColorF::new(
            color.r, color.g, color.b, color.a,
        ));
        &self.brush
    }
}

impl Render for Direct2D<'_> {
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

    fn ellipse(&self, center: Vector2, radii: Vector2, color: Rgba) {
        self.session.fill_ellipse(
            &windows_canvas::Ellipse::new(center, radii.x, radii.y),
            self.brush(color),
        );
    }

    fn shadow(&self, rect: Rect, radius: f32, deviation: f32, color: Rgba) {
        let color = windows_canvas::ColorF::new(color.r, color.g, color.b, color.a);
        let shadow = match self.shadow.get() {
            Some(shadow) => shadow,
            None => match self.session.create_rect_shadow() {
                Ok(shadow) => self.shadow.get_or_init(|| shadow),
                Err(error) => return self.fail(error),
            },
        };
        if let Err(error) = self.session.draw_shadow(
            shadow,
            &RoundedRect::uniform(rect, radius),
            deviation,
            color,
        ) {
            self.fail(error);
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
        let brush = self.brush(color);
        if ranges.is_empty() {
            self.session.draw_text_layout(origin, &line.0, brush);
            return;
        }
        let mut brushes = Vec::with_capacity(ranges.len());
        for (_, color) in ranges {
            match self.session.create_solid_brush(windows_canvas::ColorF::new(
                color.r, color.g, color.b, color.a,
            )) {
                Ok(brush) => brushes.push(brush),
                Err(error) => {
                    self.fail(error);
                    return;
                }
            }
        }
        let ranges: Vec<(_, &dyn windows_canvas::Paint)> = ranges
            .iter()
            .zip(&brushes)
            .map(|((range, _), brush)| (range.clone(), brush as _))
            .collect();
        self.session
            .draw_text_layout_ranges(origin, &line.0, brush, &ranges);
    }

    fn image(&self, source: &ImageSource, rect: Rect) {
        let pixels = &source.0;
        let mut images = self.images.0.borrow_mut();
        let key = Arc::as_ptr(pixels) as usize;
        if let std::collections::hash_map::Entry::Vacant(e) = images.entry(key) {
            let bitmap = if pixels.width.max(pixels.height) > self.session.maximum_bitmap_size() {
                None
            } else {
                match self
                    .session
                    .create_bitmap(&pixels.data, pixels.width, pixels.height)
                {
                    Ok(bitmap) => Some(bitmap),
                    Err(error) => {
                        self.fail(error);
                        return;
                    }
                }
            };
            e.insert((Arc::downgrade(pixels), bitmap));
        }
        if let Some(bitmap) = &images[&key].1 {
            self.session.draw_bitmap(bitmap, &rect, 1.0);
        }
    }

    fn polyline(
        &self,
        mut points: impl ExactSizeIterator<Item = Vector2>,
        width: f32,
        color: Rgba,
    ) {
        if points.len() == 2 {
            let from = points.next().unwrap();
            let to = points.next().unwrap();
            self.session.draw_line(from, to, self.brush(color), width);
        } else if let Some(path) = self.path(points, false) {
            self.session.draw_path(&path, self.brush(color), width);
        }
    }

    fn polygon(&self, points: impl Iterator<Item = Vector2>, color: Rgba) {
        if let Some(path) = self.path(points, true) {
            self.session.fill_path(&path, self.brush(color));
        }
    }
}
