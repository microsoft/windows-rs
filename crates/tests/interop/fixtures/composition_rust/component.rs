use super::*;
use CompositionRust::*;
use Windows::Foundation::IStringable;
use core::sync::atomic::{AtomicI32, Ordering};

pub fn factory(name: &str) -> Option<IActivationFactory> {
    (name == "CompositionRust.Base").then(|| Factory.into())
}

static INSTANCES: AtomicI32 = AtomicI32::new(0);

#[implement(
    CompositionRust::Base,
    IBaseOverrides,
    IBaseProtected,
    Composable = true
)]
struct Base(i32);

impl Base {
    fn new(value: i32) -> Self {
        INSTANCES.fetch_add(1, Ordering::Relaxed);
        Self(value)
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        INSTANCES.fetch_sub(1, Ordering::Relaxed);
    }
}

impl IBase_Impl for Base_Impl {
    fn Value(&self) -> Result<i32> {
        Ok(self.0)
    }

    // Calls `Name` through the outer object, if any, so a derived override wins.
    fn Describe(&self) -> Result<HSTRING> {
        let name = self.as_interface::<CompositionRust::Base>().Name()?;
        Ok(format!("{}({})", name.to_string_lossy(), self.0).into())
    }

    fn Stringify(&self) -> Result<HSTRING> {
        match self
            .as_interface::<CompositionRust::Base>()
            .cast::<IStringable>()
        {
            Ok(stringable) => stringable.ToString(),
            Err(_) => Ok(HSTRING::new()),
        }
    }
}

impl IBaseOverrides_Impl for Base_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Base".into())
    }
}

impl IBaseProtected_Impl for Base_Impl {
    fn Doubled(&self) -> Result<i32> {
        Ok(self.0 * 2)
    }
}

#[implement(IActivationFactory, IBaseFactory, IBaseStatics)]
struct Factory;

impl IActivationFactory_Impl for Factory_Impl {
    fn ActivateInstance(&self) -> Result<IInspectable> {
        Err(E_NOTIMPL.into())
    }
}

impl IBaseFactory_Impl for Factory_Impl {
    unsafe fn CreateInstance(
        &self,
        outer: Ref<IInspectable>,
        inner: OutRef<IInspectable>,
    ) -> Result<CompositionRust::Base> {
        unsafe { Base::new(0).into_composable(outer, inner) }
    }

    // Fails after construction for negative values, so clients can check that the inner object
    // is released.
    unsafe fn WithValue(
        &self,
        value: i32,
        outer: Ref<IInspectable>,
        inner: OutRef<IInspectable>,
    ) -> Result<CompositionRust::Base> {
        let base = unsafe { Base::new(value).into_composable(outer, inner) }?;
        if value < 0 {
            return Err(E_INVALIDARG.into());
        }
        Ok(base)
    }
}

impl IBaseStatics_Impl for Factory_Impl {
    fn Instances(&self) -> Result<i32> {
        Ok(INSTANCES.load(Ordering::Relaxed))
    }
}
