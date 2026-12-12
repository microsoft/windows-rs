windows_core::imp::define_interface!(IDerived, IDerived_Vtbl);
impl core::ops::Deref for IDerived {
    type Target = IOverloads;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
windows_core::imp::interface_hierarchy!(IDerived, IOverloads);
impl IDerived {
    pub unsafe fn Get(&self, key: u64) -> i32 {
        unsafe {
            (windows_core::Interface::vtable(self).Get)(windows_core::Interface::as_raw(self), key)
        }
    }
}
#[repr(C)]
pub struct IDerived_Vtbl {
    pub base__: IOverloads_Vtbl,
    pub Get: unsafe extern "system" fn(*mut core::ffi::c_void, u64) -> i32,
}
windows_core::imp::define_interface!(IOverloads, IOverloads_Vtbl);
impl IOverloads {
    pub unsafe fn Get(&self, value: *mut i32) -> i32 {
        unsafe {
            (windows_core::Interface::vtable(self).Get)(
                windows_core::Interface::as_raw(self),
                value as _,
            )
        }
    }
    pub unsafe fn Get3(&self, index: u32, flags: u32, value: *mut i32) -> i32 {
        unsafe {
            (windows_core::Interface::vtable(self).Get3)(
                windows_core::Interface::as_raw(self),
                index,
                flags,
                value as _,
            )
        }
    }
}
#[repr(C)]
pub struct IOverloads_Vtbl {
    pub Get: unsafe extern "system" fn(*mut core::ffi::c_void, *mut i32) -> i32,
    Get2: usize,
    pub Get3: unsafe extern "system" fn(*mut core::ffi::c_void, u32, u32, *mut i32) -> i32,
    Other: usize,
}
