use windows_core::{ComObject, IUnknown, Interface, implement, interface};

#[interface("91617cc4-df1f-42e5-b6c8-7dd820a2698c")]
unsafe trait INumberFactory: IUnknown {
    fn get(&self) -> u32;
}

#[implement(INumberFactory)]
struct MyFactory<T: Copy + Into<u32> + Send + Sync + 'static>(T);

impl<T: Copy + Into<u32> + Send + Sync + 'static> INumberFactory_Impl for MyFactory_Impl<T> {
    unsafe fn get(&self) -> u32 {
        self.0.into()
    }
}

#[test]
fn basic() {
    let object = ComObject::new(MyFactory(42u8));
    let ifactory: INumberFactory = object.cast().unwrap();
    assert_eq!(unsafe { ifactory.get() }, 42);
}

#[test]
fn cast_object() {
    fn is<T>(interface: &INumberFactory) -> bool
    where
        T: windows_core::ComObjectInner,
        T::Outer: windows_core::DynamicCast + windows_core::IUnknownImpl<Impl = T>,
    {
        interface.is_object::<T>()
    }

    let ifactory: INumberFactory = MyFactory(42u8).into();
    assert!(is::<MyFactory<u8>>(&ifactory));
    assert!(!is::<MyFactory<u16>>(&ifactory));
    assert_eq!(ifactory.cast_object_ref::<MyFactory<u8>>().unwrap().0, 42);
    // Constructing the error calls GetErrorInfo, which Windows Miri cannot run.
    #[cfg(not(all(windows, miri)))]
    assert!(ifactory.cast_object::<MyFactory<u16>>().is_err());
    let object: ComObject<MyFactory<u8>> = ifactory.cast_object().unwrap();
    assert_eq!(object.0, 42);
}
