#[cfg(target_arch = "x86")]
windows_link::link!("test.dll" "system" fn GetReached(index : Shared, record : RecordCallback) -> Shared);
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "x86_64"
))]
windows_link::link!("test.dll" "system" fn GetReached(index : Shared) -> Wide);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Envelope {
    pub record: RecordPointer,
}
impl Default for Envelope {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[cfg(target_arch = "x86")]
#[derive(Clone, Copy, Default)]
pub struct Record {
    pub value: i32,
}
#[repr(C)]
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "x86_64"
))]
#[derive(Clone, Copy, Default)]
pub struct Record {
    pub value: i64,
}
pub type RecordCallback = Option<unsafe extern "system" fn(value: *const Envelope)>;
pub type RecordPointer = *const Record;
pub type Shared = i32;
pub type Wide = isize;
