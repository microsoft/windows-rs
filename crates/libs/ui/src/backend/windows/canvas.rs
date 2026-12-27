//! Windows-specific drawing with `windows-canvas`.
//!
//! A canvas shares its window's GPU device but draws into its own offscreen target. The target
//! is retained while the element is declared and its size, scale, and device stay the same.
//! Unrelated window paints composite the last image without calling the drawing callback.
//! A new declaration redraws it. Request the next frame with [`CanvasContext::request_frame`]
//! or schedule a later draw with [`CanvasContext::request_frame_at`].
//!
//! Batch related plots into one canvas, as in a logical-processor chart. Each canvas owns one
//! target and Direct2D context, not a device or swap chain. Storage scales with pixel area;
//! application-created bitmaps and effects require additional storage.

use super::*;
use windows_canvas::{ColorF, Matrix3x2, RenderTarget};

/// Creates an isolated Canvas drawing. Coordinates are local device-independent pixels.
///
/// The callback must return drawing errors. Device loss follows the host's recovery path; any
/// other error is a failure that should not happen and panics, which aborts the application.
/// Only successfully completed drawings are composited, and a canvas larger than the device's
/// maximum bitmap size is not drawn. The host owns presentation and clips the image to the
/// element and its ancestors.
///
/// Keep application resources across view calls and recreate them when
/// [`CanvasContext::surface_changed`] is true, including after resizing or a DPI change.
/// Replacing the callback alone does not recreate the retained surface.
pub fn canvas(paint: impl Fn(&CanvasContext) -> Result<()> + 'static) -> Drawing {
    Drawing::new(move |draw, place| {
        let surface = draw.target;
        if let Err(error) = draw_canvas(surface, draw, Paint::Canvas(&paint), place) {
            surface.fail(error);
        }
    })
}

impl Direct2D<'_> {
    pub fn maximum_bitmap_size(&self) -> u32 {
        self.session.maximum_bitmap_size()
    }

    pub fn retained(&self, draw: &Draw, place: &Place, paint: &dyn Fn(&Draw)) {
        if let Err(error) = draw_canvas(self, draw, Paint::Drawing(paint), Some(place)) {
            self.fail(error);
        }
    }
}

/// A draw pass on an isolated surface. Dereferences to the full Canvas drawing session.
pub struct CanvasContext<'a> {
    session: &'a DrawingSession<'a>,
    device: &'a GpuDevice,
    draw: &'a Draw<'a>,
    size: Vector2,
    changed: bool,
}

impl CanvasContext<'_> {
    pub fn width(&self) -> f32 {
        self.size.x
    }

    pub fn height(&self) -> f32 {
        self.size.y
    }

    /// The number of device pixels per DIP.
    pub fn scale(&self) -> f32 {
        self.draw.scale()
    }

    /// The window's shared GPU device.
    pub fn device(&self) -> &GpuDevice {
        self.device
    }

    /// True on the first draw and after the target is recreated.
    pub fn surface_changed(&self) -> bool {
        self.changed
    }

    /// The host's time for this frame.
    pub fn now(&self) -> Instant {
        self.draw.now()
    }

    /// Whether the system allows animation. See [`Draw::animate`].
    pub fn animate(&self) -> bool {
        self.draw.animate()
    }

    /// Requests another draw, with the same scheduling and limitations as [`Draw::request_frame`].
    pub fn request_frame(&self) {
        self.draw.request_frame();
    }

    /// Like [`Self::request_frame`], but wakes an idle window at `when` on the clock of
    /// [`Self::now`]. A time at or before `now` requests the next frame.
    ///
    /// The earliest request in this draw wins. Earlier window paints reuse the image and
    /// preserve the request. A new declaration or a change of surface, theme or animation
    /// preference redraws the canvas. Each draw replaces the previous requests.
    pub fn request_frame_at(&self, when: Instant) {
        self.draw.request_frame_at(when);
    }

    /// Resolves a theme color role. A change of theme, such as to dark mode or high contrast,
    /// redraws the canvas.
    pub fn color(&self, color: Color) -> ColorF {
        let color = self.draw.palette.resolve(color);
        ColorF::new(color.r, color.g, color.b, color.a)
    }
}

impl<'a> std::ops::Deref for CanvasContext<'a> {
    type Target = DrawingSession<'a>;

    fn deref(&self) -> &Self::Target {
        self.session
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A canvas's offscreen image, kept in its drawing's retained resources.
pub(crate) struct DrawingTarget {
    device: GpuDevice,
    native: bool,
    surface: Option<RenderTarget>,
    scale: f32,
    animate: bool,
    requested: Option<Instant>,
    /// Identifies what the image holds.
    drawn: u64,
    viewport: Vector2,
    placement: Option<Placement>,
    /// The palette at the last draw, which [`CanvasContext::color`] resolved roles from.
    palette: ActivePalette,
}

#[derive(Clone, Copy)]
struct Placement {
    pixels: Vector2,
    offset: Vector2,
    requested: Option<Instant>,
}

impl DrawingTarget {
    // Both callbacks must see the same DIP size even when only the snapped origin moves.
    fn size(&self) -> Vector2 {
        self.viewport / self.scale
    }
}

enum Paint<'a> {
    Canvas(&'a dyn Fn(&CanvasContext) -> Result<()>),
    Drawing(&'a dyn Fn(&Draw)),
}

fn draw_canvas(surface: &Direct2D, draw: &Draw, paint: Paint, place: Option<&Place>) -> Result<()> {
    let scale = draw.scale();
    let native = matches!(paint, Paint::Canvas(_));
    // Compare snapped edges in pixels. Subtracting DIP edges can change the size on translation.
    let r = draw.bounds;
    let viewport = Vector2::new(
        (r.right * scale).round() - (r.left * scale).round(),
        (r.bottom * scale).round() - (r.top * scale).round(),
    );
    let previous = draw.kept.take().filter(|target| {
        target.native == native
            && target.device.d2d_device() == surface.device.d2d_device()
            && target.scale == scale
    });
    let declared = draw.retained.declared.replace(false);
    let fresh = previous.is_none();
    let mut target = previous.unwrap_or_else(|| {
        Box::new(DrawingTarget {
            device: surface.device.clone(),
            native,
            surface: None,
            scale,
            animate: draw.animate(),
            requested: None,
            drawn: 0,
            viewport,
            placement: None,
            palette: draw.palette.clone(),
        })
    });
    let redraw = fresh
        || declared
        || target.palette != *draw.palette
        || target.animate != draw.animate()
        || target.viewport != viewport;
    if redraw && !fresh {
        target.animate = draw.animate();
        target.viewport = viewport;
        target.palette = draw.palette.clone();
    }
    target.placement = place.map(|place| {
        if !redraw
            && let Some(p) = target.placement
            && p.requested.is_none_or(|when| when > draw.now())
        {
            return p;
        }
        let mut view = Viewport {
            draw,
            size: target.size(),
            pixels: viewport,
            offset: Vector2::zero(),
        };
        place(&mut view);
        Placement {
            pixels: view.pixels,
            offset: view.offset,
            // Placement and painting renew their own requests, not each other's.
            requested: draw.repaint.take(),
        }
    });
    // Retain only after EndDraw succeeds so a failed context is never reused.
    draw_image(surface, draw, paint, &mut target, redraw)?;
    if let Some(when) = target.placement.and_then(|p| p.requested) {
        draw.request_frame_at(when);
    }
    if target.surface.is_some() || target.placement.is_some() {
        draw.retained.resources.set(Some(target));
    }
    Ok(())
}

fn draw_image(
    surface: &Direct2D,
    draw: &Draw,
    paint: Paint,
    target: &mut DrawingTarget,
    redraw: bool,
) -> Result<()> {
    let scale = draw.scale();
    let pixels = target.placement.map_or(target.viewport, |p| p.pixels);
    let (width, height) = (pixels.x, pixels.y);
    let limit = surface.session.maximum_bitmap_size() as f32;
    // A canvas larger than the device allows is not drawn, like an image.
    if !(1.0..=limit).contains(&width) || !(1.0..=limit).contains(&height) {
        target.surface = None;
        target.requested = None;
        return Ok(());
    }
    let (width, height) = (width as u32, height as u32);
    let changed = target
        .surface
        .as_ref()
        .is_none_or(|image| image.width() != width || image.height() != height);
    if changed {
        target.surface = None;
        let dpi = scale * 96.0;
        target.surface = Some(
            surface
                .device
                .create_render_target_with_dpi(width, height, dpi, dpi)?,
        );
    }
    let image = target.surface.as_ref().unwrap();
    if changed || redraw || target.requested.is_some_and(|when| when <= draw.now()) {
        let size = target.size();
        image.draw(|session| {
            session.set_transform(&Matrix3x2::identity());
            session.clear(ColorF::TRANSPARENT);
            match paint {
                Paint::Canvas(paint) => paint(&CanvasContext {
                    session,
                    device: surface.device,
                    draw,
                    size,
                    changed,
                })?,
                Paint::Drawing(paint) => {
                    Direct2D::draw(session, surface.device, surface.images, |local| {
                        draw.paint_local(local, size, pixels / scale, paint);
                    })?;
                }
            }
            Ok(())
        })?;
        target.requested = draw.repaint.get();
        target.drawn = NEXT.fetch_add(1, Ordering::Relaxed);
    } else if let Some(when) = target.requested {
        draw.request_frame_at(when);
    }
    let dest = if let Some(p) = target.placement {
        Rect::from_xywh(
            draw.bounds.left + p.offset.x,
            draw.bounds.top + p.offset.y,
            width as f32 / scale,
            height as f32 / scale,
        )
    } else {
        draw.bounds
    };
    let bitmap = image.bitmap();
    draw.surface.kept(dest, target.drawn, move |surface| {
        surface.session.draw_bitmap(&bitmap, &dest, 1.0);
    });
    Ok(())
}
