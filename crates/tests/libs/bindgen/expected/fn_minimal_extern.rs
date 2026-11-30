pub type ExternStatusFunction = unsafe extern "system" fn(value: u32) -> windows_core::HRESULT;
unsafe extern "system" {
    pub fn ExternStatusFunction(value: u32) -> windows_core::HRESULT;
}
pub type OnlyVariadic = unsafe extern "C" fn(...) -> u32;
unsafe extern "C" {
    pub fn OnlyVariadic(...) -> u32;
}
pub type Ordinal = unsafe extern "system" fn(value: i32) -> i32;
unsafe extern "system" {
    pub fn Ordinal(value: i32) -> i32;
}
pub type sprintf = unsafe extern "C" fn(buffer: *mut i8, format: *const i8, ...) -> i32;
unsafe extern "C" {
    pub fn sprintf(buffer: *mut i8, format: *const i8, ...) -> i32;
}
