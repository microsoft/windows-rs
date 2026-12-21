use super::*;
use bitmap::wic_factory;

/// Decoded image pixels in CPU memory: 32-bit premultiplied BGRA, tightly packed row by row
/// (`width * 4` bytes per row).
///
/// Decoding does not need a device, so it can run on any thread before drawing. Pass the pixels to
/// [`DrawingSession::create_bitmap`] to draw them. Decoding uses the Windows Imaging Component,
/// which needs the calling thread to be initialized for COM, or the process to have a
/// multithreaded apartment (see `windows_core::init_mta`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageData {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl ImageData {
    /// Decodes the first frame of an encoded image, such as a PNG, JPEG, BMP, GIF, or TIFF file
    /// read into memory.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let size = u32::try_from(bytes.len()).map_err(|_| Error::from_hresult(E_INVALIDARG))?;
        unsafe {
            let factory = wic_factory()?;
            let stream = factory.CreateStream()?;
            // The stream reads from `bytes` without copying, and is released before returning.
            stream
                .InitializeFromMemory(bytes.as_ptr().cast_mut(), size)
                .ok()?;
            let decoder =
                factory.CreateDecoderFromStream(&stream, None, WICDecodeMetadataCacheOnDemand)?;
            Self::from_decoder(&factory, &decoder)
        }
    }

    /// Decodes the first frame of an image file.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self> {
        let path: Vec<u16> = path
            .as_ref()
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let factory = wic_factory()?;
            let decoder = factory.CreateDecoderFromFilename(
                PCWSTR(path.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            Self::from_decoder(&factory, &decoder)
        }
    }

    unsafe fn from_decoder(
        factory: &IWICImagingFactory,
        decoder: &IWICBitmapDecoder,
    ) -> Result<Self> {
        unsafe {
            let frame = decoder.GetFrame(0)?;
            let converter = factory.CreateFormatConverter()?;
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            let (mut width, mut height) = (0, 0);
            converter.GetSize(&mut width, &mut height).ok()?;
            let stride = width
                .checked_mul(4)
                .ok_or_else(|| Error::from_hresult(E_INVALIDARG))?;
            let size = stride
                .checked_mul(height)
                .ok_or_else(|| Error::from_hresult(E_INVALIDARG))?;
            // The size comes from the image, so a failed allocation is an error, not an abort.
            let mut pixels = Vec::new();
            pixels
                .try_reserve_exact(size as usize)
                .map_err(|_| Error::from_hresult(E_OUTOFMEMORY))?;
            pixels.resize(size as usize, 0);
            converter
                .CopyPixels(None, stride, size, pixels.as_mut_ptr())
                .ok()?;
            Ok(Self {
                width,
                height,
                pixels,
            })
        }
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The premultiplied BGRA pixels, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns the premultiplied BGRA pixels, row by row.
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}
