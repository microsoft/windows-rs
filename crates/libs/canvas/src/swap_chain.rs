use super::*;
use std::os::windows::io::{FromRawHandle, OwnedHandle};

/// Manages a DXGI swap chain.
pub struct SwapChain {
    pub(crate) swap_chain: IDXGISwapChain1,
    d2d_context: ID2D1DeviceContext,
    target: Target,
    end_draw_result: Cell<HRESULT>,
    width: u32,
    height: u32,
    dpi_x: f32,
    dpi_y: f32,
}

enum Target {
    Composition,
    Window {
        resized: Cell<bool>,
        alpha: AlphaMode,
        /// Shows a composition swap chain in the window while it is held.
        composition: Option<WindowComposition>,
    },
}

/// The composition tree that places a swap chain in a window.
struct WindowComposition {
    flags: u32,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual,
    device: IDCompositionDevice,
    pending: Cell<bool>,
}

impl SwapChain {
    pub(crate) fn new(device: &GpuDevice, width: u32, height: u32) -> Result<Self> {
        let swap_chain =
            Self::create_for_composition(device, width, height, AlphaMode::Premultiplied, 0)?;
        Self::from_swap_chain(device, swap_chain, Target::Composition)
    }

    fn create_for_composition(
        device: &GpuDevice,
        width: u32,
        height: u32,
        alpha: AlphaMode,
        flags: u32,
    ) -> Result<IDXGISwapChain1> {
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
            Flags: flags,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: match alpha {
                AlphaMode::Premultiplied => DXGI_ALPHA_MODE_PREMULTIPLIED,
                AlphaMode::Ignore => DXGI_ALPHA_MODE_IGNORE,
            },
            ..Default::default()
        };

        unsafe {
            device
                .dxgi_factory()
                .CreateSwapChainForComposition(device.d3d_device(), &desc, None)
        }
    }

    pub(crate) fn new_composition_for_hwnd(
        device: &GpuDevice,
        hwnd: *mut core::ffi::c_void,
        width: u32,
        height: u32,
        alpha: AlphaMode,
        flags: u32,
    ) -> Result<Self> {
        let swap_chain = Self::create_for_composition(device, width, height, alpha, flags)?;
        let composition = unsafe {
            let dxgi_device: IDXGIDevice = device.d3d_device().cast()?;
            let mut composition: Option<IDCompositionDevice> = None;
            DCompositionCreateDevice(
                dxgi_device.as_raw(),
                &IDCompositionDevice::IID,
                &mut composition as *mut _ as *mut _,
            )
            .ok()?;
            let composition = composition.unwrap();
            let target = composition.CreateTargetForHwnd(hwnd.cast(), true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap_chain).ok()?;
            target.SetRoot(&visual).ok()?;
            composition.Commit().ok()?;
            WindowComposition {
                flags,
                _target: target,
                visual,
                device: composition,
                pending: Cell::new(false),
            }
        };
        Self::from_swap_chain(
            device,
            swap_chain,
            Target::Window {
                resized: Cell::new(false),
                alpha,
                composition: Some(composition),
            },
        )
    }

    pub(crate) fn with_wait_handle(self) -> Result<(Self, OwnedHandle)> {
        let dxgi: IDXGISwapChain2 = self.to_interface()?;
        let ready = unsafe { dxgi.GetFrameLatencyWaitableObject() };
        if ready.is_null() {
            return Err(Error::from_hresult(E_FAIL));
        }
        // DXGI transfers ownership of the wait handle to the caller.
        Ok((self, unsafe { OwnedHandle::from_raw_handle(ready) }))
    }

    /// Replaces the buffers of a window composition chain with an independent frame queue.
    /// Pass the device that created the chain. The visual keeps its last content until the
    /// first successful presentation. Wait for the handle before each frame, including the
    /// first, and redraw the first frame in full. The new buffers start at 96 DPI.
    pub fn into_waitable(mut self, device: &GpuDevice) -> Result<(Self, OwnedHandle)> {
        self.end_draw_result()?;
        let Target::Window {
            alpha,
            composition: Some(tree),
            ..
        } = &mut self.target
        else {
            return Err(Error::from_hresult(E_INVALIDARG));
        };
        tree.flags = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT as u32;
        let chain =
            Self::create_for_composition(device, self.width, self.height, *alpha, tree.flags)?;
        // Leave the committed visual alone until the replacement has a frame.
        unsafe { tree.visual.SetContent(&chain).ok()? };
        tree.pending.set(true);
        Self::from_swap_chain(device, chain, self.target)?.with_wait_handle()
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

        Self::from_swap_chain(
            device,
            swap_chain,
            Target::Window {
                resized: Cell::new(false),
                alpha: AlphaMode::Ignore,
                composition: None,
            },
        )
    }

    fn from_swap_chain(
        device: &GpuDevice,
        swap_chain: IDXGISwapChain1,
        target: Target,
    ) -> Result<Self> {
        let d2d_context = unsafe {
            device
                .d2d_device()
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
        };

        let mut result = Self {
            swap_chain,
            d2d_context,
            target,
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
    ///
    /// If DXGI rejects the resize without losing the device, Canvas rebinds the original
    /// buffers and returns the resize error. If rebinding fails, it returns that error instead.
    ///
    /// On a window swap chain, the first frame submitted after resizing uses sync interval
    /// zero to keep the content in step with the window frame. Subsequent frames and swap
    /// chains without a window use interval one.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        // ResizeBuffers cannot change whether the chain has a frame latency waitable object.
        let flags = match &self.target {
            Target::Window {
                composition: Some(composition),
                ..
            } => composition.flags,
            _ => 0,
        };
        let result = unsafe {
            self.d2d_context.SetTarget(None);
            self.swap_chain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, flags)
                .ok()
        };
        if let Err(error) = result {
            if !is_device_lost(error.code()) {
                self.set_target()?;
            }
            return Err(error);
        }
        self.width = width;
        self.height = height;
        if let Target::Window { resized, .. } = &self.target {
            resized.set(true);
        }
        self.set_target()
    }

    /// Begins drawing a frame, returning a [`DrawingSession`].
    pub fn begin_draw(&mut self) -> Result<DrawingSession<'_>> {
        self.end_draw_result.set(HRESULT(0));
        if let Target::Window {
            alpha: AlphaMode::Premultiplied,
            ..
        } = self.target
        {
            let mode = if system_cleartype() {
                D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
            } else {
                D2D1_TEXT_ANTIALIAS_MODE_DEFAULT
            };
            unsafe { self.d2d_context.SetTextAntialiasMode(mode) };
        }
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
    pub fn present_rect_pixels(&self, rect: [i32; 4]) -> Result<bool> {
        self.present_rects_pixels(&[rect])
    }

    /// Presents several dirty rectangles in device pixels in one frame.
    ///
    /// The rules for [`Self::present_rect_pixels`] apply to the union of the rectangles.
    /// An empty slice or any invalid rectangle returns `E_INVALIDARG` without submitting.
    pub fn present_rects_pixels(&self, rects: &[[i32; 4]]) -> Result<bool> {
        self.present_frame(Some(rects))
    }

    fn present_frame(&self, rects: Option<&[[i32; 4]]>) -> Result<bool> {
        if self.is_device_lost() {
            return Ok(false);
        }
        self.end_draw_result()?;
        let interval = self.sync_interval();
        let result = if let Some(rects) = rects {
            if rects.is_empty()
                || rects.len() > u32::MAX as usize
                || rects.iter().any(|&[left, top, right, bottom]| {
                    left < 0
                        || top < 0
                        || right <= left
                        || bottom <= top
                        || right as u32 > self.width
                        || bottom as u32 > self.height
                })
            {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            // RECT is four consecutive i32s in this order. Present1 only reads the array.
            let parameters = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: rects.len() as u32,
                pDirtyRects: rects.as_ptr().cast_mut().cast(),
                ..Default::default()
            };
            unsafe { self.swap_chain.Present1(interval, 0, &parameters) }
        } else {
            unsafe { self.swap_chain.Present(interval, 0) }
        };
        if is_device_lost(result) {
            return Ok(false);
        }
        result.ok()?;
        if let Target::Window {
            resized,
            composition,
            ..
        } = &self.target
        {
            if let Some(tree) = composition
                && tree.pending.get()
            {
                let result = unsafe { tree.device.Commit() };
                if is_device_lost(result) {
                    return Ok(false);
                }
                result.ok()?;
                tree.pending.set(false);
            }
            resized.set(false);
        }
        Ok(true)
    }

    fn sync_interval(&self) -> u32 {
        match &self.target {
            Target::Window { resized, .. } if resized.get() => 0,
            _ => 1,
        }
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

    /// Returns the last session's `EndDraw` result without presenting the frame.
    ///
    /// Dropping the session records the result, including device loss. Before the first
    /// session and after the next [`Self::begin_draw`] resets it, the result is `Ok(())`.
    pub fn end_draw_result(&self) -> Result<()> {
        self.end_draw_result.get().ok()
    }

    fn set_target(&mut self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap_chain.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    // Opaque window buffers keep the system ClearType setting. Premultiplied
                    // targets default to grayscale text, which `begin_draw` overrides for windows.
                    alphaMode: match self.target {
                        Target::Window { alpha, .. } => alpha.to_abi(),
                        Target::Composition => D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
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

/// Whether the user's font smoothing setting is ClearType.
fn system_cleartype() -> bool {
    let read = |action: i32| {
        let mut value = 0u32;
        let read = unsafe { SystemParametersInfoW(action as u32, 0, (&raw mut value).cast(), 0) };
        read.as_bool().then_some(value)
    };
    read(SPI_GETFONTSMOOTHING).is_some_and(|on| on != 0)
        && read(SPI_GETFONTSMOOTHINGTYPE) == Some(FE_FONTSMOOTHINGCLEARTYPE as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "system")]
    #[test]
    fn waitable_composition_chain_signals_before_drawing_and_after_resize() {
        use std::os::windows::io::AsRawHandle;

        let window = windows_window::Window::new("")
            .visible(false)
            .create()
            .unwrap();
        let device = GpuDevice::new_warp().unwrap();
        let mut original = unsafe {
            device.create_composition_swap_chain_for_hwnd(window.hwnd(), 64, 64, AlphaMode::Ignore)
        }
        .unwrap();
        original.begin_draw().unwrap().clear(ColorF::BLUE);
        assert!(original.present().unwrap());
        let (mut chain, ready) = original.into_waitable(&device).unwrap();
        assert_eq!(
            unsafe { WaitForSingleObject(ready.as_raw_handle(), 5000) },
            0
        );
        chain.begin_draw().unwrap().clear(ColorF::BLUE);
        assert!(chain.present().unwrap());
        drop(chain);
        drop(ready);

        let (mut chain, ready) = unsafe {
            device.create_waitable_composition_swap_chain_for_hwnd(
                window.hwnd(),
                64,
                64,
                AlphaMode::Ignore,
            )
        }
        .unwrap();
        for size in [64, 80, 80] {
            assert_eq!(
                unsafe { WaitForSingleObject(ready.as_raw_handle(), 5000) },
                0
            );
            if chain.width() != size {
                chain.resize(size, size).unwrap();
            }
            chain.begin_draw().unwrap().clear(ColorF::BLUE);
            assert!(chain.present().unwrap());
        }
    }

    #[cfg(feature = "system")]
    #[test]
    fn composition_drawing_can_end_after_the_window_is_destroyed() {
        let window = windows_window::Window::new("")
            .visible(false)
            .create()
            .unwrap();
        let device = GpuDevice::new_warp().unwrap();
        // SAFETY: the window is live during creation and the chain is never presented.
        let mut chain = unsafe {
            device.create_composition_swap_chain_for_hwnd(window.hwnd(), 64, 64, AlphaMode::Ignore)
        }
        .unwrap();
        let session = chain.begin_draw().unwrap();
        session.clear(ColorF::RED);
        drop(window);
        drop(session);
        chain.end_draw_result().unwrap();
    }

    #[cfg(feature = "system")]
    #[test]
    fn only_the_first_submitted_frame_after_a_window_resize_skips_sync() {
        let window = windows_window::Window::new("")
            .visible(false)
            .create()
            .unwrap();
        let device = GpuDevice::new_warp().unwrap();
        skips_sync_once(
            device
                .create_swap_chain_for_window(&window, 64, 64)
                .unwrap(),
        );
        for alpha in [AlphaMode::Ignore, AlphaMode::Premultiplied] {
            // SAFETY: the chain is dropped before the window.
            skips_sync_once(
                unsafe {
                    device.create_composition_swap_chain_for_hwnd(window.hwnd(), 64, 64, alpha)
                }
                .unwrap(),
            );
        }
    }

    #[cfg(feature = "system")]
    fn skips_sync_once(mut chain: SwapChain) {
        chain.resize(0, 80).unwrap();
        assert_eq!(chain.sync_interval(), 1);
        for (size, rect) in [(80, false), (64, true)] {
            chain.resize(size, size).unwrap();
            {
                let session = chain.begin_draw().unwrap();
                session.clear(ColorF::RED);
                // Defer an unbalanced clip error to EndDraw.
                unsafe {
                    session
                        .as_interface::<ID2D1DeviceContext>()
                        .PopAxisAlignedClip();
                }
            }
            assert!(chain.present().is_err());
            assert_eq!(chain.sync_interval(), 0);
            chain.begin_draw().unwrap().clear(ColorF::BLUE);
            // DXGI rejects a partial first frame after ResizeBuffers.
            assert!(chain.present_rect_pixels([0, 0, 1, 1]).is_err());
            assert_eq!(chain.sync_interval(), 0);
            if rect {
                assert!(chain.present_rect_pixels([0, 0, 64, 64]).unwrap());
            } else {
                assert!(chain.present().unwrap());
            }
            assert_eq!(chain.sync_interval(), 1);
        }
    }

    #[cfg(feature = "system")]
    #[test]
    fn rebuilding_a_failed_target_keeps_the_buffer_resize() {
        let window = windows_window::Window::new("")
            .visible(false)
            .create()
            .unwrap();
        let device = GpuDevice::new_warp().unwrap();
        let mut chain = device
            .create_swap_chain_for_window(&window, 64, 64)
            .unwrap();
        // A context from another device cannot make a bitmap from the resized surface.
        let other = GpuDevice::new_warp().unwrap();
        let foreign = unsafe {
            other
                .d2d_device()
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .unwrap()
        };
        unsafe { chain.d2d_context.SetTarget(None) };
        let context = std::mem::replace(&mut chain.d2d_context, foreign);
        assert!(chain.resize(72, 72).is_err());
        assert_eq!(chain.width(), 72);
        chain.d2d_context = context;
        chain.set_target().unwrap();
        chain.begin_draw().unwrap().clear(ColorF::BLUE);
        assert_eq!(chain.sync_interval(), 0);
        assert!(chain.present().unwrap());
        assert_eq!(chain.sync_interval(), 1);
    }

    #[test]
    fn composition_resize_keeps_sync() {
        let device = GpuDevice::new_warp().unwrap();
        let mut chain = device.create_swap_chain(64, 64).unwrap();
        chain.resize(80, 80).unwrap();
        assert_eq!(chain.sync_interval(), 1);
    }
}
