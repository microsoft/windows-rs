windows_core::imp::define_winrt_interface!(
    Interface,
    Interface_Vtbl,
    0x22aaf2d1_8a32_5453_abcd_181daced421d,
    b"Test.Interface"
);
windows_core::imp::interface_hierarchy!(
    Interface,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl windows_core::RuntimeName for Interface {
    const NAME: &'static str = "Test.Interface";
}
#[repr(C)]
pub struct Interface_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
}
