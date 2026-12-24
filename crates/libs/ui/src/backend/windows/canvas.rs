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
    drawing(move |draw| {
        let surface = draw.surface;
        if let Err(error) = draw_canvas(surface, draw, &paint) {
            surface.fail(error);
        }
    })
}

/// A draw pass on an isolated surface. Dereferences to the full Canvas drawing session.
pub struct CanvasContext<'a> {
    session: &'a DrawingSession<'a>,
    device: &'a GpuDevice,
    draw: &'a Draw<'a>,
    changed: bool,
}

impl CanvasContext<'_> {
    pub fn width(&self) -> f32 {
        self.draw.width()
    }

    pub fn height(&self) -> f32 {
        self.draw.height()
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

/// A canvas's offscreen image, kept in its drawing's retained resources.
struct Target {
    device: GpuDevice,
    surface: RenderTarget,
    scale: f32,
    requested: Option<Instant>,
    animate: bool,
    /// The palette at the last draw, which [`CanvasContext::color`] resolved roles from.
    palette: ActivePalette,
}

fn draw_canvas(
    surface: &Direct2D,
    draw: &Draw,
    paint: &dyn Fn(&CanvasContext) -> Result<()>,
) -> Result<()> {
    let declared = draw.retained.declared.replace(false);
    // A failed draw leaves no target, so a context's native error state is never reused.
    let previous = (draw.kept.take()).and_then(|target| target.downcast::<Target>().ok());
    let scale = draw.scale();
    // Layout snaps edges; rounding their difference avoids an extra pixel from DIP noise.
    let width = (draw.bounds.right * scale).round() - (draw.bounds.left * scale).round();
    let height = (draw.bounds.bottom * scale).round() - (draw.bounds.top * scale).round();
    let limit = surface.session.maximum_bitmap_size() as f32;
    // A canvas larger than the device allows is not drawn, like an image.
    if width < 1.0 || height < 1.0 || width > limit || height > limit {
        return Ok(());
    }
    let (width, height) = (width as u32, height as u32);
    let reusable = previous.as_ref().is_some_and(|target| {
        target.device.d2d_device() == surface.device.d2d_device()
            && target.surface.width() == width
            && target.surface.height() == height
            && target.scale == scale
    });
    let (mut target, changed) = if reusable {
        (*previous.unwrap(), false)
    } else {
        drop(previous);
        let dpi = scale * 96.0;
        let image = surface
            .device
            .create_render_target_with_dpi(width, height, dpi, dpi)?;
        let target = Target {
            device: surface.device.clone(),
            surface: image,
            scale,
            requested: None,
            animate: draw.animate(),
            palette: draw.palette.clone(),
        };
        (target, true)
    };
    if changed
        || declared
        || target.requested.is_some_and(|when| when <= draw.now())
        || target.animate != draw.animate()
        || target.palette != *draw.palette
    {
        target.animate = draw.animate();
        target.palette = draw.palette.clone();
        target.surface.draw(|session| {
            session.set_transform(&Matrix3x2::identity());
            session.clear(ColorF::TRANSPARENT);
            paint(&CanvasContext {
                session,
                device: surface.device,
                draw,
                changed,
            })
        })?;
        target.requested = draw.repaint.get();
    } else if let Some(when) = target.requested {
        draw.request_frame_at(when);
    }
    surface
        .session
        .draw_bitmap(&target.surface.bitmap(), &draw.bounds, 1.0);
    draw.retained.resources.set(Some(Box::new(target)));
    Ok(())
}
