use super::*;
use core::ffi::c_void;
use core::ptr::null_mut;

/// The base interface for WinRT classes, interfaces, and boxed values.
///
/// See [IInspectable](https://learn.microsoft.com/windows/win32/api/inspectable/).
#[repr(transparent)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IInspectable(pub IUnknown);

interface_hierarchy!(IInspectable, IUnknown);

impl IInspectable {
    /// Returns the canonical type name for the underlying object.
    pub fn GetRuntimeClassName(&self) -> Result<HSTRING> {
        unsafe {
            let mut abi = null_mut();
            (self.vtable().GetRuntimeClassName)(self.as_raw(), &mut abi).ok()?;
            Ok(core::mem::transmute::<*mut c_void, HSTRING>(abi))
        }
    }

    /// Gets the trust level of the current object.
    pub fn GetTrustLevel(&self) -> Result<i32> {
        unsafe {
            let mut value = 0;
            (self.vtable().GetTrustLevel)(self.as_raw(), &mut value).ok()?;
            Ok(value)
        }
    }
}

#[doc(hidden)]
#[repr(C)]
pub struct IInspectable_Vtbl {
    pub base: IUnknown_Vtbl,
    pub GetIids: unsafe extern "system" fn(
        this: *mut c_void,
        count: *mut u32,
        values: *mut *mut GUID,
    ) -> HRESULT,
    pub GetRuntimeClassName:
        unsafe extern "system" fn(this: *mut c_void, value: *mut *mut c_void) -> HRESULT,
    pub GetTrustLevel: unsafe extern "system" fn(this: *mut c_void, value: *mut i32) -> HRESULT,
}

unsafe impl Interface for IInspectable {
    type Vtable = IInspectable_Vtbl;
    const IID: GUID = GUID::from_u128(0xaf86e2e0_b12d_4c6a_9c5a_d7aa65101e90);
    const INSPECTABLE: bool = true;
}

impl RuntimeType for IInspectable {
    const SIGNATURE: imp::ConstBuffer = imp::ConstBuffer::from_slice(b"cinterface(IInspectable)");
    const NAME: imp::ConstBuffer = imp::ConstBuffer::from_slice(b"Object");
}

impl RuntimeName for IInspectable {}

/// Implements `GetIids` for Rust objects, which do not report their interfaces.
pub(crate) unsafe extern "system" fn get_iids(
    _: *mut c_void,
    count: *mut u32,
    values: *mut *mut GUID,
) -> HRESULT {
    unsafe {
        if count.is_null() || values.is_null() {
            return imp::E_POINTER;
        }
        // Interface IDs are type-specific, so this does not need an instance pointer.
        *count = 0;
        *values = null_mut();
        HRESULT(0)
    }
}

/// Implements `GetRuntimeClassName` with the runtime name of `T`.
pub(crate) unsafe extern "system" fn get_runtime_class_name<T: RuntimeName>(
    _: *mut c_void,
    value: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        if value.is_null() {
            return imp::E_POINTER;
        }

        let name = T::RUNTIME_CLASS_NAME;
        let name_str = core::str::from_utf8_unchecked(name.as_slice());
        *value = core::mem::transmute::<HSTRING, *mut c_void>(name_str.into());

        HRESULT(0)
    }
}

impl IInspectable_Vtbl {
    pub const fn new<Identity: IUnknownImpl, const OFFSET: isize>() -> Self {
        unsafe extern "system" fn GetTrustLevel<T: IUnknownImpl, const OFFSET: isize>(
            this: *mut c_void,
            value: *mut i32,
        ) -> HRESULT {
            unsafe {
                if value.is_null() {
                    return imp::E_POINTER;
                }
                let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
                (*this).GetTrustLevel(value)
            }
        }
        // Only composable objects instantiate the delegating functions.
        if Identity::COMPOSABLE {
            Self {
                base: IUnknown_Vtbl::new::<Identity, OFFSET>(),
                GetIids: imp::delegating_get_iids::<Identity, OFFSET>,
                GetRuntimeClassName: imp::delegating_get_runtime_class_name::<Identity, OFFSET>,
                GetTrustLevel: GetTrustLevel::<Identity, OFFSET>,
            }
        } else {
            Self {
                base: IUnknown_Vtbl::new::<Identity, OFFSET>(),
                GetIids: get_iids,
                GetRuntimeClassName: get_runtime_class_name::<Identity::Identity>,
                GetTrustLevel: GetTrustLevel::<Identity, OFFSET>,
            }
        }
    }
}
