#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Base(windows_core::IUnknown);
windows_core::imp::interface_hierarchy!(
    Base,
    windows_core::IUnknown,
    windows_core::IInspectable,
    IOverrides
);
impl Base {
    pub fn compose<T>(compose: T) -> windows_core::Result<Self>
    where
        T: windows_core::Compose,
    {
        Self::IBaseFactory(|this| unsafe {
            let (derived__, base__) = windows_core::Compose::compose(compose);
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).CreateInstance)(
                windows_core::Interface::as_raw(this),
                core::mem::transmute_copy(&derived__),
                base__ as *mut _ as _,
                &mut result__,
            )
            .ok()?;
            let _ = &derived__;
            windows_core::imp::from_abi(result__)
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
        windows_core::imp::ConstBuffer::for_class::<Self, IOverrides>();
}
unsafe impl windows_core::Interface for Base {
    type Vtable = <IOverrides as windows_core::Interface>::Vtable;
    const IID: windows_core::GUID = <IOverrides as windows_core::Interface>::IID;
    const INSPECTABLE: bool = true;
}
impl core::ops::Deref for Base {
    type Target = IOverrides;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
impl windows_core::RuntimeName for Base {
    const NAME: &'static str = "Test.Base";
}
unsafe impl windows_core::ComposableInterface for Base {}
#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Derived(windows_core::IUnknown);
windows_core::imp::interface_hierarchy!(
    Derived,
    windows_core::IUnknown,
    windows_core::IInspectable,
    IDerived
);
windows_core::imp::required_hierarchy!(Derived, Base);
impl Derived {
    pub fn new() -> windows_core::Result<Self> {
        Self::IDerivedFactory(|this| unsafe {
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
    fn IDerivedFactory<R, F: FnOnce(&IDerivedFactory) -> windows_core::Result<R>>(
        callback: F,
    ) -> windows_core::Result<R> {
        static SHARED: windows_core::imp::FactoryCache<Derived, IDerivedFactory> =
            windows_core::imp::FactoryCache::new();
        SHARED.call(callback)
    }
}
impl windows_core::RuntimeType for Derived {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::for_class::<Self, IDerived>();
}
unsafe impl windows_core::Interface for Derived {
    type Vtable = <IDerived as windows_core::Interface>::Vtable;
    const IID: windows_core::GUID = <IDerived as windows_core::Interface>::IID;
    const INSPECTABLE: bool = true;
}
impl core::ops::Deref for Derived {
    type Target = IDerived;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
impl windows_core::RuntimeName for Derived {
    const NAME: &'static str = "Test.Derived";
}
unsafe impl windows_core::ComposableInterface for Derived {}
windows_core::imp::define_winrt_interface!(
    IBaseFactory,
    IBaseFactory_Vtbl,
    0x6550eb04_9c9a_58cf_a6ac_dabfd4cc0be8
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
}
windows_core::imp::define_winrt_interface!(
    IDerived,
    IDerived_Vtbl,
    0x23cf7109_3cfc_56a0_88cb_06d8fd320cc6
);
windows_core::imp::interface_hierarchy!(
    IDerived,
    windows_core::IUnknown,
    windows_core::IInspectable
);
#[repr(C)]
pub struct IDerived_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
}
windows_core::imp::define_winrt_interface!(
    IDerivedFactory,
    IDerivedFactory_Vtbl,
    0xd241b91f_abad_5499_9bdc_ecf7ae1ebe1b
);
windows_core::imp::interface_hierarchy!(
    IDerivedFactory,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl IDerivedFactory {
    pub unsafe fn CreateInstance<P0>(
        &self,
        outer: P0,
        inner: &mut Option<windows_core::IInspectable>,
    ) -> windows_core::Result<Derived>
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
}
#[repr(C)]
pub struct IDerivedFactory_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub CreateInstance: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
    ) -> windows_core::HRESULT,
}
windows_core::imp::define_winrt_interface!(
    IOverrides,
    IOverrides_Vtbl,
    0x858eb145_a276_59fb_b92d_145b1a35d22a,
    b"Test.IOverrides"
);
windows_core::imp::interface_hierarchy!(
    IOverrides,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl windows_core::RuntimeName for IOverrides {
    const NAME: &'static str = "Test.IOverrides";
}
pub trait IOverrides_Impl: windows_core::IUnknownImpl {
    fn OnSomething(&self) -> windows_core::Result<()>;
}
impl IOverrides_Vtbl {
    pub const fn new<Identity: IOverrides_Impl, const OFFSET: isize>() -> Self {
        unsafe extern "system" fn OnSomething<Identity: IOverrides_Impl, const OFFSET: isize>(
            this: *mut core::ffi::c_void,
        ) -> windows_core::HRESULT {
            unsafe {
                let this: &Identity =
                    &*((this as *const *const ()).offset(OFFSET) as *const Identity);
                IOverrides_Impl::OnSomething(this).into()
            }
        }
        Self {
            base__: windows_core::IInspectable_Vtbl::new::<Identity, OFFSET>(),
            OnSomething: OnSomething::<Identity, OFFSET>,
        }
    }
    pub fn matches(iid: &windows_core::GUID) -> bool {
        iid == &<IOverrides as windows_core::Interface>::IID
    }
}
#[repr(C)]
pub struct IOverrides_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub OnSomething: unsafe extern "system" fn(*mut core::ffi::c_void) -> windows_core::HRESULT,
}
