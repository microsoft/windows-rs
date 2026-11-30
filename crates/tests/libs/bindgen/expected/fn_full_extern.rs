#[inline]
pub unsafe fn ExternStatusFunction(value: u32) -> windows_core::HRESULT {
    unsafe extern "system" {
        pub fn ExternStatusFunction(value: u32) -> windows_core::HRESULT;
    }
    unsafe { ExternStatusFunction(value) }
}
#[inline]
pub unsafe fn Ordinal(value: i32) -> i32 {
    unsafe extern "system" {
        pub fn Ordinal(value: i32) -> i32;
    }
    unsafe { Ordinal(value) }
}
