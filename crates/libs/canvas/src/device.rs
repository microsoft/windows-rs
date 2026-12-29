use super::*;
use std::os::windows::io::{FromRawHandle, OwnedHandle};

/// Shared Direct3D, Direct2D, and DXGI device state.
#[derive(Clone)]
pub struct GpuDevice {
    d3d_device: ID3D11Device,
    d2d_factory: ID2D1Factory1,
    d2d_device: ID2D1Device,
    dxgi_factory: IDXGIFactory2,
}

impl GpuDevice {
    /// Creates a device backed by the default hardware adapter.
    pub fn new() -> Result<Self> {
        unsafe { Self::create(false) }
    }

    /// Creates a software-rendered device backed by WARP.
    pub fn new_warp() -> Result<Self> {
        unsafe { Self::create(true) }
    }

    /// Creates a hardware device, falling back to WARP if hardware creation fails.
    pub fn new_or_warp() -> Result<Self> {
        Self::new().or_else(|_| Self::new_warp())
    }

    unsafe fn create(software: bool) -> Result<Self> {
        let driver_type = if software {
            D3D_DRIVER_TYPE_WARP
        } else {
            D3D_DRIVER_TYPE_HARDWARE
        };

        let mut d3d_device: Option<ID3D11Device> = None;
        let feature_levels = [D3D_FEATURE_LEVEL_11_0];
        unsafe {
            D3D11CreateDevice(
                std::ptr::null_mut(),
                driver_type,
                std::ptr::null_mut(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT as u32,
                feature_levels.as_ptr(),
                feature_levels.len() as u32,
                D3D11_SDK_VERSION as u32,
                &mut d3d_device as *mut _ as *mut _,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
            .ok()?;
        }
        let d3d_device = d3d_device.unwrap();

        let mut d2d_factory: Option<ID2D1Factory1> = None;
        unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &ID2D1Factory1::IID,
                std::ptr::null(),
                &mut d2d_factory as *mut _ as *mut _,
            )
            .ok()?;
        }
        let d2d_factory = d2d_factory.unwrap();

        let dxgi_device: IDXGIDevice = d3d_device.cast()?;
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device)? };

        let dxgi_adapter: IDXGIAdapter = unsafe { dxgi_device.GetAdapter()? };
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent()? };

        Ok(Self {
            d3d_device,
            d2d_factory,
            d2d_device,
            dxgi_factory,
        })
    }

    /// Creates a composition swap chain with pixel dimensions `width` by `height`.
    pub fn create_swap_chain(&self, width: u32, height: u32) -> Result<SwapChain> {
        SwapChain::new(self, width, height)
    }

    /// Creates an off-screen render target with pixel dimensions `width` by `height`.
    pub fn create_render_target(&self, width: u32, height: u32) -> Result<RenderTarget> {
        RenderTarget::new(self, width, height, 96.0, 96.0)
    }

    /// Creates an off-screen render target with pixel dimensions `width` by `height` and the
    /// given DPI, as if followed by [`RenderTarget::set_dpi`] but without allocating storage
    /// twice.
    pub fn create_render_target_with_dpi(
        &self,
        width: u32,
        height: u32,
        dpi_x: f32,
        dpi_y: f32,
    ) -> Result<RenderTarget> {
        RenderTarget::new(self, width, height, dpi_x, dpi_y)
    }

    /// Creates a window swap chain with pixel dimensions `width` by `height`.
    #[cfg(feature = "system")]
    pub fn create_swap_chain_for_window(
        &self,
        window: &windows_window::Window,
        width: u32,
        height: u32,
    ) -> Result<SwapChain> {
        // SAFETY: `window` owns a live window handle for as long as the borrow
        // lasts.
        unsafe { self.create_swap_chain_for_hwnd(window.hwnd(), width, height) }
    }

    /// Creates an HWND swap chain with pixel dimensions `width` by `height`.
    ///
    /// # Safety
    ///
    /// `hwnd` must be a valid window handle for the lifetime of the returned `SwapChain`.
    pub unsafe fn create_swap_chain_for_hwnd(
        &self,
        hwnd: *mut core::ffi::c_void,
        width: u32,
        height: u32,
    ) -> Result<SwapChain> {
        SwapChain::new_for_hwnd(self, hwnd, width, height)
    }

    /// Creates a swap chain that DirectComposition shows over the window's client area, with
    /// pixel dimensions `width` by `height`.
    ///
    /// With [`AlphaMode::Premultiplied`], transparent pixels show what the system draws behind
    /// the content, such as a frame extended into the client area. Text follows the system
    /// ClearType setting, so draw it over opaque pixels.
    ///
    /// Create the window with `WS_EX_NOREDIRECTIONBITMAP` so that no other surface is behind the
    /// content. The content covers child windows. A window has one composition target, so drop
    /// the swap chain before creating another for the window.
    ///
    /// # Safety
    ///
    /// `hwnd` must be a valid window in the calling process during this call. If the window
    /// is destroyed, finish any active drawing session and drop the chain without presenting.
    /// Unlike a DXGI window swap chain, the buffers belong to a composition surface. Only
    /// DirectComposition uses the handle, to bind the visual tree during creation.
    pub unsafe fn create_composition_swap_chain_for_hwnd(
        &self,
        hwnd: *mut core::ffi::c_void,
        width: u32,
        height: u32,
        alpha: AlphaMode,
    ) -> Result<SwapChain> {
        SwapChain::new_composition_for_hwnd(self, hwnd, width, height, alpha, 0)
    }

    /// Like [`Self::create_composition_swap_chain_for_hwnd`], but with a frame queue independent
    /// of other swap chains on the device.
    ///
    /// Wait for the returned handle before drawing each frame, including the first. A signal
    /// means the chain can accept a frame, not that the previous frame has been displayed.
    /// Keep using the same handle after [`SwapChain::resize`].
    ///
    /// # Safety
    ///
    /// The window must meet the requirements of [`Self::create_composition_swap_chain_for_hwnd`].
    pub unsafe fn create_waitable_composition_swap_chain_for_hwnd(
        &self,
        hwnd: *mut core::ffi::c_void,
        width: u32,
        height: u32,
        alpha: AlphaMode,
    ) -> Result<(SwapChain, OwnedHandle)> {
        let chain = SwapChain::new_composition_for_hwnd(
            self,
            hwnd,
            width,
            height,
            alpha,
            DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT as u32,
        )?;
        let dxgi: IDXGISwapChain2 = chain.to_interface()?;
        let ready = unsafe { dxgi.GetFrameLatencyWaitableObject() };
        if ready.is_null() {
            return Err(Error::from_hresult(E_FAIL));
        }
        // DXGI transfers ownership of the wait handle to the caller.
        Ok((chain, unsafe { OwnedHandle::from_raw_handle(ready) }))
    }

    /// Returns the underlying Direct3D device for interop.
    pub fn d3d_device(&self) -> &ID3D11Device {
        &self.d3d_device
    }

    /// Returns the underlying Direct2D device for interop.
    pub fn d2d_device(&self) -> &ID2D1Device {
        &self.d2d_device
    }

    /// Returns the underlying Direct2D factory for interop.
    pub fn d2d_factory(&self) -> &ID2D1Factory1 {
        &self.d2d_factory
    }

    /// Creates a Direct2D stroke style from `builder`.
    pub fn create_stroke_style(&self, builder: &StrokeStyleBuilder) -> Result<StrokeStyle> {
        let props = builder.to_abi();
        unsafe {
            self.d2d_factory
                .CreateStrokeStyle(&props, None, 0)
                .map(StrokeStyle)
        }
    }

    /// Returns the underlying DXGI factory for interop.
    pub fn dxgi_factory(&self) -> &IDXGIFactory2 {
        &self.dxgi_factory
    }
}
