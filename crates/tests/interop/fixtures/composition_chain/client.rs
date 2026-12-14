use super::*;
use CompositionChain::*;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicI32, Ordering};

static DERIVED: AtomicI32 = AtomicI32::new(0);

// Overrides `Middle`'s `Title` and inherits its override of `Base`'s `Name`.
#[implement(IMiddleOverrides, Compose = true)]
struct Derived;

impl Derived {
    fn new() -> Self {
        DERIVED.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Derived {
    fn drop(&mut self) {
        DERIVED.fetch_sub(1, Ordering::Relaxed);
    }
}

impl IMiddleOverrides_Impl for Derived_Impl {
    fn Title(&self) -> Result<HSTRING> {
        Ok("Rust".into())
    }
}

// Overrides `Base`'s `Name`, extending `Middle`'s override.
#[implement(IBaseOverrides, Compose = true)]
struct Named;

impl IBaseOverrides_Impl for Named_Impl {
    fn Name(&self) -> Result<HSTRING> {
        let base = self.base::<IBaseOverrides>()?.Name()?;
        Ok(format!("Named:{}", base.to_string_lossy()).into())
    }
}

// Derives without overriding anything.
#[implement(Compose = true)]
struct Plain;

pub fn test() -> Result<()> {
    check_instances(0)?;
    test_standalone()?;
    test_derived()?;
    test_inner()?;
    test_failure()
}

fn check_instances(count: i32) -> Result<()> {
    assert_eq!(Base::Instances()?, count);
    assert_eq!(Middle::MiddleInstances()?, count);
    Ok(())
}

// Without an outer object, `Middle` composes `Base` itself and answers for both classes.
fn test_standalone() -> Result<()> {
    let middle = Middle::WithValue(5)?;
    assert_eq!(middle.Value()?, 5);
    assert_eq!(middle.Describe()?, "Middle:Base(5)");
    assert_eq!(middle.Greet()?, "Middle: Middle:Base(5)");
    check_instances(1)?;

    let base: Base = middle.cast()?;
    assert_eq!(base.Name()?, "Middle:Base");
    assert_eq!(base.cast::<IUnknown>()?, middle.cast::<IUnknown>()?);
    let inspectable: &IInspectable = (&base).into();
    assert_eq!(
        inspectable.GetRuntimeClassName()?,
        "CompositionChain.Middle"
    );
    assert_eq!(ref_count(&middle), 2);
    drop(base);
    assert_eq!(ref_count(&middle), 1);

    let weak = middle.downgrade()?;
    assert_eq!(weak.upgrade().unwrap().Greet()?, "Middle: Middle:Base(5)");
    drop(middle);
    assert!(weak.upgrade().is_none());
    check_instances(0)?;

    // The inner object and the result are both references to `Middle`.
    let factory = factory::<Middle, IMiddleFactory>()?;
    let mut inner = null_mut();
    let mut result = null_mut();
    unsafe {
        (factory.vtable().WithValue)(factory.as_raw(), 4, null_mut(), &mut inner, &mut result)
            .ok()?;
    }
    let inner = unsafe { IInspectable::from_raw(inner) };
    let middle = unsafe { Middle::from_raw(result) };
    assert_eq!(inner.cast::<IUnknown>()?, middle.cast::<IUnknown>()?);
    assert_eq!(ref_count(&middle), 2);
    drop(inner);
    assert_eq!(ref_count(&middle), 1);
    drop(middle);
    check_instances(0)
}

// Overrides at each level dispatch through the outermost object, which has one identity.
fn test_derived() -> Result<()> {
    let middle = Middle::WithValue_compose(5, Derived::new())?;
    assert_eq!(middle.Value()?, 5);
    assert_eq!(middle.Describe()?, "Middle:Base(5)");
    assert_eq!(middle.Greet()?, "Rust: Middle:Base(5)");
    assert_eq!(middle.Title()?, "Rust");
    check_instances(1)?;
    assert_eq!(DERIVED.load(Ordering::Relaxed), 1);

    let base: Base = middle.cast()?;
    assert_eq!(base.Describe()?, "Middle:Base(5)");
    assert_eq!(base.cast::<IUnknown>()?, middle.cast::<IUnknown>()?);
    assert_eq!(
        base.cast::<IMiddleOverrides>()?.cast::<Middle>()?.Value()?,
        5
    );
    let derived = base.cast_object::<Derived>()?;
    drop(base);
    drop(middle);
    check_instances(1)?;
    drop(derived);
    check_instances(0)?;
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);

    let middle = Middle::WithValue_compose(3, Named)?;
    assert_eq!(middle.Describe()?, "Named:Middle:Base(3)");
    assert_eq!(middle.Greet()?, "Middle: Named:Middle:Base(3)");
    drop(middle);

    let middle = Middle::WithValue_compose(2, Plain)?;
    assert_eq!(middle.Greet()?, "Middle: Middle:Base(2)");
    assert!(middle.is_object::<Plain>());
    drop(middle);
    check_instances(0)
}

// `Middle`'s inner object answers for `Middle` and `Base`, without the derived interfaces, and
// counts their interfaces on the outermost object.
fn test_inner() -> Result<()> {
    let factory = factory::<Middle, IMiddleFactory>()?;
    let mut result = null_mut();
    let (outer, slot) = unsafe { Derived::compose(Derived::new()) };
    unsafe {
        (factory.vtable().WithValue)(
            factory.as_raw(),
            3,
            outer.as_raw(),
            (&raw mut *slot).cast(),
            &mut result,
        )
        .ok()?;
    }
    let middle = unsafe { Middle::from_raw(result) };

    // The outer object owns the only reference to the inner object, and the result is counted on
    // the outer object.
    assert_eq!(ref_count(slot.as_ref().unwrap()), 1);
    assert_eq!(ref_count(&outer), 2);
    assert_eq!(ref_count(&middle), 2);

    let inner = slot.as_ref().unwrap().clone();
    let outer_identity = outer.cast::<IUnknown>()?;
    assert_eq!(ref_count(&outer), 3);
    assert_eq!(inner.cast::<IUnknown>()?.as_raw(), inner.as_raw());
    assert_ne!(inner.as_raw(), outer_identity.as_raw());
    assert_eq!(inner.GetRuntimeClassName()?, "CompositionChain.Middle");
    assert!(inner.cast::<IWeakReferenceSource>().is_err());

    // `Base`'s interfaces from `Middle`'s inner object are counted on the outer object and share
    // its identity.
    let base = inner.cast::<IBase>()?;
    assert_eq!(ref_count(&outer), 4);
    assert_eq!(base.cast::<IUnknown>()?, outer_identity);
    let mut value = 0;
    unsafe { (base.vtable().Value)(base.as_raw(), &mut value).ok()? };
    assert_eq!(value, 3);
    drop(base);
    assert_eq!(ref_count(&outer), 3);

    // The inner object's `Name` is `Middle`'s override, not the outer object's.
    let overrides = inner.cast::<IBaseOverrides>()?;
    assert_eq!(overrides.Name()?, "Middle:Base");
    drop(overrides);

    drop(inner);
    drop(outer_identity);
    drop(outer);
    check_instances(1)?;
    drop(middle);
    check_instances(0)?;
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);
    Ok(())
}

// Negative values fail in `Base`'s factory while `Middle` composes it; values over 100 fail in
// `Middle`'s factory after `Base` is composed. Either way, every object is released.
fn test_failure() -> Result<()> {
    for value in [-1, 101] {
        assert_eq!(
            Middle::WithValue_compose(value, Derived::new())
                .unwrap_err()
                .code(),
            E_INVALIDARG
        );
        check_instances(0)?;
        assert_eq!(DERIVED.load(Ordering::Relaxed), 0);

        assert_eq!(Middle::WithValue(value).unwrap_err().code(), E_INVALIDARG);
        check_instances(0)?;

        let factory = factory::<Middle, IMiddleFactory>()?;
        let mut result = null_mut();
        let (outer, slot) = unsafe { Derived::compose(Derived::new()) };
        let hr = unsafe {
            (factory.vtable().WithValue)(
                factory.as_raw(),
                value,
                outer.as_raw(),
                (&raw mut *slot).cast(),
                &mut result,
            )
        };
        assert_eq!(hr, E_INVALIDARG);
        assert!(slot.is_none() && result.is_null());
        assert_eq!(ref_count(&outer), 1);
        drop(outer);
        check_instances(0)?;
        assert_eq!(DERIVED.load(Ordering::Relaxed), 0);
    }
    Ok(())
}

// Returns the reference count after a balanced `AddRef` and `Release`.
fn ref_count<T: Interface>(object: &T) -> u32 {
    let unknown: &IUnknown = unsafe { core::mem::transmute(object) };
    unsafe {
        (unknown.vtable().AddRef)(unknown.as_raw());
        (unknown.vtable().Release)(unknown.as_raw())
    }
}
