use super::*;
use std::sync::Arc;

/// Decoded pixels that [`image`] elements show. Cloning shares the pixels.
///
/// Decoding can take a while for large images, so an application can decode on another thread with
/// [`background`](crate::background) and send the source back in a message. The backend copies the
/// pixels to the GPU the first time they are drawn and releases that copy when the last clone is
/// dropped. Images larger than the GPU allows (16384 pixels on a side on most hardware) are not
/// drawn; other failures to copy them, except device loss, panic. On Windows, decoding uses the
/// Windows Imaging Component and joins the process to the multithreaded apartment, since
/// windows-ui does not otherwise initialize COM.
#[derive(Clone)]
pub struct ImageSource(pub(crate) Arc<Pixels>);

/// 32-bit premultiplied BGRA pixels, tightly packed row by row.
pub(crate) struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl ImageSource {
    /// Decodes the first frame of an encoded image, such as a PNG, JPEG, BMP, GIF, or TIFF file
    /// read into memory.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        decode_image(bytes).map(|pixels| Self(Arc::new(pixels)))
    }

    /// Decodes the first frame of an image file.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self> {
        open_image(path.as_ref()).map(|pixels| Self(Arc::new(pixels)))
    }

    /// Creates a source from 8-bit RGBA pixels with straight, not premultiplied, alpha, packed
    /// row by row.
    ///
    /// # Panics
    ///
    /// Panics if either dimension is zero or `rgba` is not `width * height * 4` bytes.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Self {
        assert!(width > 0 && height > 0);
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        let premultiply = |value: u8, alpha: u8| ((value as u32 * alpha as u32 + 127) / 255) as u8;
        let data = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [premultiply(b, a), premultiply(g, a), premultiply(r, a), a])
            .collect();
        Self(Arc::new(Pixels {
            width,
            height,
            data,
        }))
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// The size an image is shown at by default: one device-independent pixel per pixel.
    pub(crate) fn size(&self) -> Vector2 {
        Vector2::new(self.0.width as f32, self.0.height as f32)
    }
}

impl std::fmt::Debug for ImageSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageSource")
            .field("width", &self.0.width)
            .field("height", &self.0.height)
            .finish()
    }
}

/// How an [`image`] fills its bounds, set with [`Image::stretch`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stretch {
    /// Keeps the image's own size, centered and clipped to the bounds.
    None,
    /// Stretches the image to fill the bounds, changing its aspect ratio if they differ.
    Fill,
    /// Scales the image to fit within the bounds, keeping its aspect ratio, and centers it.
    #[default]
    Uniform,
    /// Scales the image to cover the bounds, keeping its aspect ratio, centered and clipped to
    /// the bounds.
    UniformToFill,
}

impl Stretch {
    /// Where an image of `size` is drawn within `bounds`.
    pub(crate) fn place(self, bounds: Rect, size: Vector2) -> Rect {
        let (width, height) = (bounds.width(), bounds.height());
        let scale = |scale: f32| Vector2::new(size.x * scale, size.y * scale);
        let drawn = match self {
            Self::None => size,
            Self::Fill => return bounds,
            Self::Uniform => scale((width / size.x).min(height / size.y)),
            Self::UniformToFill => scale((width / size.x).max(height / size.y)),
        };
        Rect::from_xywh(
            bounds.left + (width - drawn.x) / 2.0,
            bounds.top + (height - drawn.y) / 2.0,
            drawn.x,
            drawn.y,
        )
    }
}

/// The size of an image's content: its own size, the aspect ratio kept for an explicit width or
/// height, and scaled down to fit the available width.
pub(crate) fn measure_image(
    width: Length,
    height: Length,
    size: Vector2,
    available: f32,
) -> Vector2 {
    match (width, height) {
        (Length::Fixed(width), Length::Fixed(height)) => Vector2::new(width, height),
        (Length::Fixed(width), _) => Vector2::new(width, width * size.y / size.x),
        (_, Length::Fixed(height)) => Vector2::new(height * size.x / size.y, height),
        _ if size.x > available => Vector2::new(available, available * size.y / size.x),
        _ => size,
    }
}
