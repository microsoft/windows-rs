use super::*;
use CompositionChain::*;
use core::sync::atomic::{AtomicI32, Ordering};

pub fn factory(name: &str) -> Option<IActivationFactory> {
    match name {
        "CompositionChain.Base" => Some(BaseFactory.into()),
        "CompositionChain.Middle" => Some(MiddleFactory.into()),
        _ => None,
    }
}

static BASE_INSTANCES: AtomicI32 = AtomicI32::new(0);
static MIDDLE_INSTANCES: AtomicI32 = AtomicI32::new(0);

#[implement(CompositionChain::Base, IBaseOverrides, Composable = true)]
struct Base(i32);

impl Base {
    fn new(value: i32) -> Self {
        BASE_INSTANCES.fetch_add(1, Ordering::Relaxed);
        Self(value)
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        BASE_INSTANCES.fetch_sub(1, Ordering::Relaxed);
    }
}

impl IBase_Impl for Base_Impl {
    fn Value(&self) -> Result<i32> {
        Ok(self.0)
    }

    fn Describe(&self) -> Result<HSTRING> {
        let name = self.as_interface::<CompositionChain::Base>().Name()?;
        Ok(format!("{}({})", name.to_string_lossy(), self.0).into())
    }
}

impl IBaseOverrides_Impl for Base_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Base".into())
    }
}

// Both composable and composing: the outermost object reaches `Base` through this object.
#[implement(
    CompositionChain::Middle,
    IMiddleOverrides,
    IBaseOverrides,
    Composable = true,
    Compose = true
)]
struct Middle;

impl Middle {
    fn new() -> Self {
        MIDDLE_INSTANCES.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Middle {
    fn drop(&mut self) {
        MIDDLE_INSTANCES.fetch_sub(1, Ordering::Relaxed);
    }
}

impl IMiddle_Impl for Middle_Impl {
    fn Greet(&self) -> Result<HSTRING> {
        let this = self.as_interface::<CompositionChain::Middle>();
        let title = this.Title()?.to_string_lossy();
        let description = this.Describe()?.to_string_lossy();
        Ok(format!("{title}: {description}").into())
    }
}

impl IMiddleOverrides_Impl for Middle_Impl {
    fn Title(&self) -> Result<HSTRING> {
        Ok("Middle".into())
    }
}

impl IBaseOverrides_Impl for Middle_Impl {
    // Extends `Base`'s implementation, which `self.base` reaches without dispatching back to an
    // override.
    fn Name(&self) -> Result<HSTRING> {
        let base = self.base::<IBaseOverrides>()?.Name()?;
        Ok(format!("Middle:{}", base.to_string_lossy()).into())
    }
}

#[implement(IActivationFactory, IBaseFactory, IBaseStatics)]
struct BaseFactory;

impl IActivationFactory_Impl for BaseFactory_Impl {
    fn ActivateInstance(&self) -> Result<IInspectable> {
        Err(E_NOTIMPL.into())
    }
}

impl IBaseFactory_Impl for BaseFactory_Impl {
    // Fails after construction for negative values, so callers can check that the inner object
    // is released.
    unsafe fn WithValue(
        &self,
        value: i32,
        outer: Ref<IInspectable>,
        inner: OutRef<IInspectable>,
    ) -> Result<CompositionChain::Base> {
        let base = unsafe { Base::new(value).into_composable(outer, inner) }?;
        if value < 0 {
            return Err(E_INVALIDARG.into());
        }
        Ok(base)
    }
}

impl IBaseStatics_Impl for BaseFactory_Impl {
    fn Instances(&self) -> Result<i32> {
        Ok(BASE_INSTANCES.load(Ordering::Relaxed))
    }
}

#[implement(IActivationFactory, IMiddleFactory, IMiddleStatics)]
struct MiddleFactory;

impl IActivationFactory_Impl for MiddleFactory_Impl {
    fn ActivateInstance(&self) -> Result<IInspectable> {
        Err(E_NOTIMPL.into())
    }
}

impl IMiddleFactory_Impl for MiddleFactory_Impl {
    // Negative values fail in the base class's factory. Values over 100 fail here, after the base
    // is composed.
    unsafe fn WithValue(
        &self,
        value: i32,
        outer: Ref<IInspectable>,
        inner: OutRef<IInspectable>,
    ) -> Result<CompositionChain::Middle> {
        let middle = unsafe {
            Middle::new().into_composable(outer, inner, |base| {
                CompositionChain::Base::WithValue_compose(value, base)
            })
        }?;
        if value > 100 {
            return Err(E_INVALIDARG.into());
        }
        Ok(middle)
    }
}

impl IMiddleStatics_Impl for MiddleFactory_Impl {
    fn MiddleInstances(&self) -> Result<i32> {
        Ok(MIDDLE_INSTANCES.load(Ordering::Relaxed))
    }
}
