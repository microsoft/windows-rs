#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Always(windows_core::IUnknown);
windows_core::imp::interface_hierarchy!(
    Always,
    windows_core::IUnknown,
    windows_core::IInspectable,
    IWidget
);
impl Always {
    pub fn StaticValue() -> windows_core::Result<i32> {
        Self::IAlwaysStatics(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).StaticValue)(
                windows_core::Interface::as_raw(this),
                &mut result__,
            )
            .map(|| result__)
        })
    }
    pub fn Left<P0>(value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<ILeftValue>,
    {
        Self::IAlwaysStatics(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).Left)(
                windows_core::Interface::as_raw(this),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        })
    }
    fn IAlwaysStatics<R, F: FnOnce(&IAlwaysStatics) -> windows_core::Result<R>>(
        callback: F,
    ) -> windows_core::Result<R> {
        static SHARED: windows_core::imp::FactoryCache<Always, IAlwaysStatics> =
            windows_core::imp::FactoryCache::new();
        SHARED.call(callback)
    }
}
impl windows_core::RuntimeType for Always {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::for_class::<Self, IWidget>();
}
unsafe impl windows_core::Interface for Always {
    type Vtable = <IWidget as windows_core::Interface>::Vtable;
    const IID: windows_core::GUID = <IWidget as windows_core::Interface>::IID;
    const INSPECTABLE: bool = true;
}
impl core::ops::Deref for Always {
    type Target = IWidget;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
impl windows_core::RuntimeName for Always {
    const NAME: &'static str = "Windows.Api.Always";
}
windows_core::imp::define_winrt_interface!(
    IAlwaysStatics,
    IAlwaysStatics_Vtbl,
    0xf6c7c16a_ce4d_5525_b4a2_3aa54229c9d3
);
windows_core::imp::interface_hierarchy!(
    IAlwaysStatics,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl IAlwaysStatics {
    pub fn StaticValue(&self) -> windows_core::Result<i32> {
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).StaticValue)(
                windows_core::Interface::as_raw(self),
                &mut result__,
            )
            .map(|| result__)
        }
    }
    pub fn Left<P0>(&self, value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<ILeftValue>,
    {
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).Left)(
                windows_core::Interface::as_raw(self),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        }
    }
}
#[repr(C)]
pub struct IAlwaysStatics_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub StaticValue:
        unsafe extern "system" fn(*mut core::ffi::c_void, *mut i32) -> windows_core::HRESULT,
    pub Left: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut i32,
    ) -> windows_core::HRESULT,
}
windows_core::imp::define_winrt_interface!(
    ILeftValue,
    ILeftValue_Vtbl,
    0x27f37c90_a163_5b32_96af_0d6234248488
);
windows_core::imp::interface_hierarchy!(
    ILeftValue,
    windows_core::IUnknown,
    windows_core::IInspectable
);
#[repr(C)]
pub struct ILeftValue_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
}
windows_core::imp::define_winrt_interface!(
    IRightValue,
    IRightValue_Vtbl,
    0xa0effed1_e7bf_51fd_8193_8322756a2ab5
);
windows_core::imp::interface_hierarchy!(
    IRightValue,
    windows_core::IUnknown,
    windows_core::IInspectable
);
#[repr(C)]
pub struct IRightValue_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
}
windows_core::imp::define_winrt_interface!(
    IStatics,
    IStatics_Vtbl,
    0x0c2dd4b3_c22e_54b2_98bc_2393a59b45f8
);
windows_core::imp::interface_hierarchy!(
    IStatics,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl IStatics {
    pub fn Left<P0>(&self, value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<ILeftValue>,
    {
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).Left)(
                windows_core::Interface::as_raw(self),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        }
    }
    pub fn Right<P0>(&self, value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<IRightValue>,
    {
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).Right)(
                windows_core::Interface::as_raw(self),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        }
    }
}
#[repr(C)]
pub struct IStatics_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub Left: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut i32,
    ) -> windows_core::HRESULT,
    pub Right: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut i32,
    ) -> windows_core::HRESULT,
}
windows_core::imp::define_winrt_interface!(
    IWidget,
    IWidget_Vtbl,
    0x19c2e678_0b76_52ca_aee1_0ae7c2d06ea8
);
windows_core::imp::interface_hierarchy!(
    IWidget,
    windows_core::IUnknown,
    windows_core::IInspectable
);
impl IWidget {
    pub fn Value(&self) -> windows_core::Result<i32> {
        unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(self).Value)(
                windows_core::Interface::as_raw(self),
                &mut result__,
            )
            .map(|| result__)
        }
    }
}
#[repr(C)]
pub struct IWidget_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    pub Value: unsafe extern "system" fn(*mut core::ffi::c_void, *mut i32) -> windows_core::HRESULT,
}
#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Widget(windows_core::IUnknown);
windows_core::imp::interface_hierarchy!(
    Widget,
    windows_core::IUnknown,
    windows_core::IInspectable,
    IWidget
);
impl Widget {
    pub fn Left<P0>(value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<ILeftValue>,
    {
        Self::IStatics(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).Left)(
                windows_core::Interface::as_raw(this),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        })
    }
    pub fn Right<P0>(value: P0) -> windows_core::Result<i32>
    where
        P0: windows_core::Param<IRightValue>,
    {
        Self::IStatics(|this| unsafe {
            let mut result__ = core::mem::zeroed();
            (windows_core::Interface::vtable(this).Right)(
                windows_core::Interface::as_raw(this),
                value.param().abi(),
                &mut result__,
            )
            .map(|| result__)
        })
    }
    fn IStatics<R, F: FnOnce(&IStatics) -> windows_core::Result<R>>(
        callback: F,
    ) -> windows_core::Result<R> {
        static SHARED: windows_core::imp::FactoryCache<Widget, IStatics> =
            windows_core::imp::FactoryCache::new();
        SHARED.call(callback)
    }
}
impl windows_core::RuntimeType for Widget {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::for_class::<Self, IWidget>();
}
unsafe impl windows_core::Interface for Widget {
    type Vtable = <IWidget as windows_core::Interface>::Vtable;
    const IID: windows_core::GUID = <IWidget as windows_core::Interface>::IID;
    const INSPECTABLE: bool = true;
}
impl core::ops::Deref for Widget {
    type Target = IWidget;
    fn deref(&self) -> &Self::Target {
        unsafe { core::mem::transmute(self) }
    }
}
impl windows_core::RuntimeName for Widget {
    const NAME: &'static str = "Windows.Api.Widget";
}
