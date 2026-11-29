windows_link::link!("fixture.dll" "system" fn AlreadyConst(value : ConstPointer));
windows_link::link!("fixture.dll" "system" fn Direct(value : *const i32));
windows_link::link!("fixture.dll" "system" fn Direction(value : *mut i32));
windows_link::link!("fixture.dll" "system" fn DirectionAlias(value : Alias));
windows_link::link!("fixture.dll" "system" fn DirectionNarrow(value : PSTR));
windows_link::link!("fixture.dll" "system" fn DirectionWide(value : PWSTR));
windows_link::link!("fixture.dll" "system" fn Indirect(value : Alias));
windows_link::link!("fixture.dll" "system" fn Nested(value : *const *mut i32));
windows_link::link!("fixture.dll" "system" fn NestedAlias(value : Pointers));
windows_link::link!("fixture.dll" "system" fn Nominal(value : Handle));
windows_link::link!("fixture.dll" "system" fn OutputWide(value : PWSTR));
windows_link::link!("fixture.dll" "system" fn PointerToAlias(value : *const Pointer));
windows_link::link!("fixture.dll" "system" fn PointerToHandle(value : *const Handle));
windows_link::link!("fixture.dll" "system" fn PointerToWide(value : *const PWSTR));
windows_link::link!("fixture.dll" "system" fn ReadBString(value : BSTR));
windows_link::link!("fixture.dll" "system" fn ReadHString(value : HSTRING));
windows_link::link!("fixture.dll" "system" fn ReadNarrow(value : PCSTR));
windows_link::link!("fixture.dll" "system" fn ReadWide(value : PCWSTR));
windows_link::link!("fixture.dll" "system" fn String(value : Text));
pub type Alias = Pointer;
pub type BSTR = *const u16;
pub type Callback = Option<unsafe extern "system" fn(value: Pointer)>;
pub type ConstPointer = *const i32;
pub type DirectionCallback = Option<unsafe extern "system" fn(value: Pointer)>;
pub type Handle = *mut Opaque;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Opaque {
    pub unused: i32,
}
pub type PCSTR = *const u8;
pub type PCWSTR = *const u16;
pub type PSTR = *mut u8;
pub type PWSTR = *mut u16;
pub type Pointer = *mut i32;
pub type Pointers = *mut Pointer;
pub type HSTRING = *mut core::ffi::c_void;
pub type StringCallback = Option<unsafe extern "system" fn(value: PCWSTR)>;
pub type Text = *mut u16;
