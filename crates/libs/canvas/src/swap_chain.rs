use super::*;

/// Manages a DXGI swap chain.
pub struct SwapChain {
    pub(crate) swap_chain: IDXGISwapChain1,
    d2d_context: ID2D1DeviceContext,
    alpha_mode: D2D1_ALPHA_MODE,
    end_draw_result: Cell<HRESULT>,
    width: u32,
    height: u32,
    dpi_x: f32,
    dpi_y: f32,
}

impl SwapChain {
    pub(crate) fn new(device: &GpuDevice, width: u32, height: u32) -> Result<Self> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };

        let swap_chain = unsafe {
            device
                .dxgi_factory()
                .CreateSwapChainForComposition(device.d3d_device(), &desc, None)?
        };

        Self::from_swap_chain(device, swap_chain, D2D1_ALPHA_MODE_PREMULTIPLIED)
    }

    pub(crate) fn new_for_hwnd(
        device: &GpuDevice,
        hwnd: *mut core::ffi::c_void,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            // Owners resize the buffers to the client area. Stretching would distort the last
            // frame while the window is resized ahead of the next present.
            Scaling: DXGI_SCALING_NONE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            ..Default::default()
        };

        let swap_chain = unsafe {
            device.dxgi_factory().CreateSwapChainForHwnd(
                device.d3d_device(),
                hwnd.cast(),
                &desc,
                None,
                None,
            )?
        };

        // Window buffers are opaque. On premultiplied targets, Direct2D's default text
        // antialiasing falls back to grayscale instead of the system ClearType setting.
        Self::from_swap_chain(device, swap_chain, D2D1_ALPHA_MODE_IGNORE)
    }

    fn from_swap_chain(
        device: &GpuDevice,
        swap_chain: IDXGISwapChain1,
        alpha_mode: D2D1_ALPHA_MODE,
    ) -> Result<Self> {
        let d2d_context = unsafe {
            device
                .d2d_device()
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
        };

        let mut result = Self {
            swap_chain,
            d2d_context,
            alpha_mode,
            end_draw_result: Cell::new(HRESULT(0)),
            width: 0,
            height: 0,
            dpi_x: 96.0,
            dpi_y: 96.0,
        };
        result.set_target()?;
        // DXGI supplies the actual dimensions for an auto-sized HWND swap chain.
        let size = unsafe { result.d2d_context.GetPixelSize() };
        result.width = size.width;
        result.height = size.height;
        Ok(result)
    }

    /// Resizes the swap chain buffers. A zero width or height is ignored.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        unsafe {
            self.d2d_context.SetTarget(None);
            self.swap_chain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, 0)
                .ok()?;
        }
        self.width = width;
        self.height = height;
        self.set_target()
    }

    /// Begins drawing a frame, returning a [`DrawingSession`].
    pub fn begin_draw(&mut self) -> Result<DrawingSession<'_>> {
        self.end_draw_result.set(HRESULT(0));
        DrawingSession::new(&self.d2d_context, &self.end_draw_result)
    }

    /// Presents the last draw pass, or returns its error without presenting.
    ///
    /// Returns `Ok(false)` if drawing or presentation reports device loss.
    pub fn present(&self) -> Result<bool> {
        self.present_frame(None)
    }

    /// Presents a dirty rectangle in device pixels, not DIPs.
    ///
    /// After creation or resize, submit the entire buffer with [`Self::present`] or a
    /// full-buffer rectangle. For a partial frame, redraw every pixel inside
    /// `[left, top, right, bottom]` and do not write outside it. Right and bottom are
    /// exclusive. The back buffer rotates;
    /// do not assume it contains the last displayed frame.
    ///
    /// Drawing errors and device loss take precedence as in [`Self::present`]. An empty or
    /// out-of-bounds rectangle returns `E_INVALIDARG` without submitting a frame. DXGI rejects
    /// a partial first frame with `DXGI_ERROR_INVALID_CALL`.
    pub fn present_rect_pixels(&self, [left, top, right, bottom]: [i32; 4]) -> Result<bool> {
        self.present_frame(Some(RECT {
            left,
            top,
            right,
            bottom,
        }))
    }

    fn present_frame(&self, rect: Option<RECT>) -> Result<bool> {
        if self.is_device_lost() {
            return Ok(false);
        }
        self.end_draw_result()?;
        let result = if let Some(mut rect) = rect {
            if rect.left < 0
                || rect.top < 0
                || rect.right <= rect.left
                || rect.bottom <= rect.top
                || rect.right as u32 > self.width
                || rect.bottom as u32 > self.height
            {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            let parameters = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: 1,
                pDirtyRects: &mut rect,
                ..Default::default()
            };
            unsafe { self.swap_chain.Present1(1, 0, &parameters) }
        } else {
            unsafe { self.swap_chain.Present(1, 0) }
        };
        if is_device_lost(result) {
            return Ok(false);
        }
        result.ok()?;
        Ok(true)
    }

    pub fn create_solid_brush(&self, color: ColorF) -> Result<Brush> {
        let c: D2D1_COLOR_F = color.into();
        unsafe { self.d2d_context.CreateSolidColorBrush(&c, None).map(Brush) }
    }

    pub fn load_bitmap(&self, path: impl AsRef<std::path::Path>) -> Result<Bitmap> {
        Bitmap::load_from_file(&self.d2d_context, path.as_ref())
    }

    /// Borrows the underlying `IDXGISwapChain1` as `T` without a `QueryInterface` call.
    ///
    /// `T` is `IDXGISwapChain1` from other bindings, such as the `windows` crate; other
    /// interfaces fail to build. Use [`to_interface`](Self::to_interface) to query for other
    /// interfaces.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.swap_chain.as_interface()
    }

    /// Casts the underlying `IDXGISwapChain1` to `T`.
    pub fn to_interface<T: Interface>(&self) -> Result<T> {
        self.swap_chain.cast()
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Sets the Direct2D DPI for subsequent rendering.
    pub fn set_dpi(&mut self, dpi_x: f32, dpi_y: f32) {
        self.dpi_x = dpi_x;
        self.dpi_y = dpi_y;
        unsafe { self.d2d_context.SetDpi(dpi_x, dpi_y) }
        let _ = self.set_target();
    }

    /// Applies an inverse composition scale for high-DPI presentation.
    pub fn set_composition_scale(&self, scale_x: f32, scale_y: f32) {
        if let Ok(sc2) = self.swap_chain.cast::<IDXGISwapChain2>() {
            let matrix = DXGI_MATRIX_3X2_F {
                _11: 1.0 / scale_x,
                _12: 0.0,
                _21: 0.0,
                _22: 1.0 / scale_y,
                _31: 0.0,
                _32: 0.0,
            };
            unsafe {
                let _ = sc2.SetMatrixTransform(&matrix);
            }
        }
    }

    /// Returns `true` if the device was lost during the last frame.
    pub fn is_device_lost(&self) -> bool {
        is_device_lost(self.end_draw_result.get())
    }

    pub(crate) fn end_draw_result(&self) -> Result<()> {
        self.end_draw_result.get().ok()
    }

    fn set_target(&mut self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap_chain.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: self.alpha_mode,
                },
                dpiX: self.dpi_x,
                dpiY: self.dpi_y,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bitmap = self
                .d2d_context
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            self.d2d_context.SetTarget(&bitmap);
            self.d2d_context.SetDpi(self.dpi_x, self.dpi_y);
            Ok(())
        }
    }
}
