fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    windows_bindgen::builder()
        .output(std::path::Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("bindings.rs"))
        .filters([
            "ID2D1DeviceContext::{}",
            "ID2D1PathGeometry1::{}",
            "ID2D1PathGeometry::GetFigureCount",
            "ID2D1RenderTarget::GetPixelSize",
            "ID2D1RenderTarget::PopAxisAlignedClip",
            "ID2D1DeviceContext::CreateBitmap",
            "ID2D1DeviceContext::GetTarget",
            "ID2D1Bitmap::CopyFromBitmap",
            "ID2D1Bitmap::GetPixelFormat",
            "ID2D1Bitmap1::Map",
            "ID2D1Bitmap1::Unmap",
            "D2D1_BITMAP_OPTIONS_CPU_READ",
            "D2D1_BITMAP_OPTIONS_CANNOT_DRAW",
            "D2D1_MAP_OPTIONS_READ",
            "CreateWindowExW",
            "DestroyWindow",
            "IDXGISwapChain1::GetDesc1",
            "IDXGISwapChain::GetLastPresentCount",
            "D2DERR_PUSH_POP_UNBALANCED",
        ])
        .write();
}
