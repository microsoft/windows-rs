pub type ExternFunction = unsafe extern "system" fn() -> u32;
unsafe extern "system" {
    pub fn ExternFunction() -> u32;
}
pub type OnlyVariadic = unsafe extern "C" fn(...) -> u32;
unsafe extern "C" {
    pub fn OnlyVariadic(...) -> u32;
}
