#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Base(windows_core::IUnknown);
windows_core::imp::interface_hierarchy!(
    Base,
    windows_core::IUnknown,
    windows_core::IInspectable,
    IBase
);
impl Base {
    pub fn new() -> windows_core::Result<Self> {
        Self::IBaseFactory(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).CreateInstance)(
                windows_core::Interface::as_raw(this),
                core::ptr::null_mut(),
                &mut None::<windows_core::IInspectable> as *mut _ as _,
                &mut result__,
            )
            .and_then(|| windows_core::imp::from_abi(result__))
        })
    }
    pub fn CreateWithValue(value: i32) -> windows_core::Result<Self> {
        Self::IBaseFactory(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).CreateWithValue)(
                windows_core::Interface::as_raw(this),
                value,
                core::ptr::null_mut(),
                &mut None::<windows_core::IInspectable> as *mut _ as _,
                &mut result__,
            )
            .and_then(|| windows_core::imp::from_abi(result__))
        })
    }
    fn IBaseFactory<R, F: FnOnce(&IBaseFactory) -> windows_core::Result<R>>(
        callback: F,
    ) -> windows_core::Result<R> {
        static SHARED: windows_core::imp::FactoryCache<Base, IBaseFactory> =
            windows_core::imp::FactoryCache::new();
        SHARED.call(callback)
    }
}
impl windows_core::RuntimeType for Base {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::for_class::<Self, IBase>();
}
unsafe impl windows_core::Interface for Base {
    type Vtable = <IBase as windows_core::Interface>::Vtable;
    const IID: windows_core::GUID = <IBase as windows_core::Interface>::IID;
    const INSPECTABLE: bool = true;
}
impl core::ops::Deref for Base {
    type Target = IBase;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
impl windows_core::RuntimeName for Base {
    const NAME: &'static str = "Test.Base";
}
unsafe impl windows_core::ComposableInterface for Base {}
windows_core::imp::define_winrt_interface!(
    IBase,
    IBase_Vtbl,
    0x5fa5f341_e06d_51b0_b307_c25adde80bc2
);
windows_core::imp::interface_hierarchy!(IBase, windows_core::IUnknown, windows_core::IInspectable);
#[repr(C)]
pub struct IBase_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
}
windows_core::imp::define_winrt_interface!(
    IBaseFactory,
    IBaseFactory_Vtbl,
    0x759c7414_122b_5598_8e7d_72ff9d2dfaf5,
    b"Test.IBaseFactory"
);
windows_core::imp::interface_hierarchy!(
    IBaseFactory,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl IBaseFactory {
    pub unsafe fn CreateInstance<P0>(
        &self,
        outer: P0,
        inner: &mut Option<windows_core::IInspectable>,
    ) -> windows_core::Result<Base>
    where
        P0: windows_core::Param<windows_core::IInspectable>,
    {
        if core::mem::needs_drop::<Option<windows_core::IInspectable>>() {
            *inner = unsafe { core::mem::zeroed() };
        }
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).CreateInstance)(
                windows_core::Interface::as_raw(self),
                outer.param().abi(),
                inner as *mut _ as _,
                &mut result__,
            )
            .and_then(|| windows_core::imp::from_abi(result__))
        }
    }
    pub unsafe fn CreateWithValue<P1>(
        &self,
        value: i32,
        outer: P1,
        inner: &mut Option<windows_core::IInspectable>,
    ) -> windows_core::Result<Base>
    where
        P1: windows_core::Param<windows_core::IInspectable>,
    {
        if core::mem::needs_drop::<Option<windows_core::IInspectable>>() {
            *inner = unsafe { core::mem::zeroed() };
        }
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).CreateWithValue)(
                windows_core::Interface::as_raw(self),
                value,
                outer.param().abi(),
                inner as *mut _ as _,
                &mut result__,
            )
            .and_then(|| windows_core::imp::from_abi(result__))
        }
    }
}
impl windows_core::RuntimeName for IBaseFactory {
    const NAME: &'static str = "Test.IBaseFactory";
}
pub trait IBaseFactory_Impl: windows_core::IUnknownImpl {
    unsafe fn CreateInstance(
        &self,
        outer: windows_core::Ref<windows_core::IInspectable>,
        inner: windows_core::OutRef<windows_core::IInspectable>,
    ) -> windows_core::Result<Base>;
    unsafe fn CreateWithValue(
        &self,
        value: i32,
        outer: windows_core::Ref<windows_core::IInspectable>,
        inner: windows_core::OutRef<windows_core::IInspectable>,
    ) -> windows_core::Result<Base>;
}
impl IBaseFactory_Vtbl {
    pub const fn new<Identity: IBaseFactory_Impl, const OFFSET: isize>() -> Self {
        unsafe extern "system" fn CreateInstance<
            Identity: IBaseFactory_Impl,
            const OFFSET: isize,
        >(
            this: *mut core::ffi::c_void,
            outer: *mut core::ffi::c_void,
            inner: *mut *mut core::ffi::c_void,
            result__: *mut *mut core::ffi::c_void,
        ) -> windows_core::HRESULT {
            unsafe {
                let this: &Identity =
                    &*((this as *const *const ()).offset(OFFSET) as *const Identity);
                if !inner.is_null() {
                    inner.write(core::ptr::null_mut());
                }
                let hresult__ = {
                    match IBaseFactory_Impl::CreateInstance(
                        this,
                        core::mem::transmute_copy(&outer),
                        core::mem::transmute_copy(&inner),
                    ) {
                        Ok(ok__) => {
                            core::ptr::write(result__.cast(), ok__);
                            windows_core::HRESULT(0)
                        }
                        Err(err) => {
                            result__.write_bytes(0, 1);
                            err.into()
                        }
                    }
                };
                if hresult__.is_err() && !inner.is_null() {
                    let inner__ = inner.replace(core::ptr::null_mut());
                    if !inner__.is_null() {
                        _ = <windows_core::IInspectable as windows_core::Interface>::from_raw(
                            inner__,
                        );
                    }
                }
                hresult__
            }
        }
        unsafe extern "system" fn CreateWithValue<
            Identity: IBaseFactory_Impl,
            const OFFSET: isize,
        >(
            this: *mut core::ffi::c_void,
            value: i32,
            outer: *mut core::ffi::c_void,
            inner: *mut *mut core::ffi::c_void,
            result__: *mut *mut core::ffi::c_void,
        ) -> windows_core::HRESULT {
            unsafe {
                let this: &Identity =
                    &*((this as *const *const ()).offset(OFFSET) as *const Identity);
                if !inner.is_null() {
                    inner.write(core::ptr::null_mut());
                }
                let hresult__ = {
                    match IBaseFactory_Impl::CreateWithValue(
                        this,
                        value,
                        core::mem::transmute_copy(&outer),
                        core::mem::transmute_copy(&inner),
                    ) {
                        Ok(ok__) => {
                            core::ptr::write(result__.cast(), ok__);
                            windows_core::HRESULT(0)
                        }
                        Err(err) => {
                            result__.write_bytes(0, 1);
                            err.into()
                        }
                    }
                };
                if hresult__.is_err() && !inner.is_null() {
                    let inner__ = inner.replace(core::ptr::null_mut());
                    if !inner__.is_null() {
                        _ = <windows_core::IInspectable as windows_core::Interface>::from_raw(
                            inner__,
                        );
                    }
                }
                hresult__
            }
        }
        Self {
            base__: windows_core::IInspectable_Vtbl::new::<Identity, OFFSET>(),
            CreateInstance: CreateInstance::<Identity, OFFSET>,
            CreateWithValue: CreateWithValue::<Identity, OFFSET>,
        }
    }
    pub fn matches(iid: &windows_core::GUID) -> bool {
        iid == &<IBaseFactory as windows_core::Interface>::IID
    }
}
#[repr(C)]
pub struct IBaseFactory_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub CreateInstance: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
    ) -> windows_core::HRESULT,
    pub CreateWithValue: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        i32,
        *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
    ) -> windows_core::HRESULT,
}
