use super::*;
use CompositionRust::*;
use Windows::Foundation::{IStringable, IStringable_Impl};
use core::ffi::c_void;
use core::ptr::{dangling_mut, null_mut};
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, Ordering};

static DERIVED: AtomicI32 = AtomicI32::new(0);

// Extends `Name` and adds an interface that the base class does not implement.
#[implement(IBaseOverrides, IStringable, Compose = true)]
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

impl IBaseOverrides_Impl for Derived_Impl {
    fn Name(&self) -> Result<HSTRING> {
        let base = self.base::<IBaseOverrides>()?.Name()?;
        Ok(format!("Rust:{}", base.to_string_lossy()).into())
    }
}

impl IStringable_Impl for Derived_Impl {
    fn ToString(&self) -> Result<HSTRING> {
        Ok("Stringable".into())
    }
}

// Derives without overriding anything.
#[implement(Compose = true)]
struct Plain;

struct Declarative;

implement_decl! {
    #[compose]
    impl Declarative as Declarative_Impl: [IBaseOverrides]
}

impl IBaseOverrides_Impl for Declarative_Impl {
    fn Name(&self) -> Result<HSTRING> {
        let base = self.base::<IBaseOverrides>()?.Name()?;
        Ok(format!("Declarative:{}", base.to_string_lossy()).into())
    }
}

pub fn test() -> Result<()> {
    assert_eq!(Base::Instances()?, 0);

    let base = Base::WithValue(5)?;
    assert_eq!(base.Value()?, 5);
    assert_eq!(base.Describe()?, "Base(5)");
    assert_eq!(base.Stringify()?, "");
    assert_eq!(Base::Instances()?, 1);
    drop(base);
    assert_eq!(Base::Instances()?, 0);

    let base = Base::WithValue_compose(7, Derived::new())?;

    // The base calls the override through the outer object.
    assert_eq!(base.Value()?, 7);
    assert_eq!(base.Describe()?, "Rust:Base(7)");
    assert_eq!(base.Stringify()?, "Stringable");

    // Rust has no protected members, so the projection makes them public.
    assert_eq!(base.Doubled()?, 14);

    // QueryInterface reaches the derived and base interfaces from either side, with one identity.
    let stringable: IStringable = base.cast()?;
    assert_eq!(stringable.ToString()?, "Stringable");
    assert_eq!(base.Name()?, "Rust:Base");
    assert_eq!(stringable.cast::<Base>()?.Value()?, 7);
    assert_eq!(base.cast::<IUnknown>()?, stringable.cast::<IUnknown>()?);
    assert!(core::ptr::eq(
        base.cast_object_ref::<Derived>()?,
        stringable.cast_object_ref::<Derived>()?
    ));
    let derived = base.cast_object::<Derived>()?;

    // The base call reaches only the base class's interfaces.
    assert_eq!(derived.base::<Base>()?.Value()?, 7);
    assert!(derived.base::<IStringable>().is_err());

    // The base's own identity would not keep this object alive, so it is not exposed.
    assert_eq!(
        derived.base::<IUnknown>().unwrap_err().code(),
        E_NOINTERFACE
    );
    assert_eq!(
        derived.base::<IInspectable>().unwrap_err().code(),
        E_NOINTERFACE
    );

    assert_eq!(Base::Instances()?, 1);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 1);
    drop(stringable);
    drop(base);
    assert_eq!(Base::Instances()?, 1);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 1);
    drop(derived);
    assert_eq!(Base::Instances()?, 0);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);

    let base = Base::compose(Plain)?;
    assert_eq!(base.Describe()?, "Base(0)");
    assert_eq!(base.Stringify()?, "");
    assert_eq!(base.Name()?, "Base");
    assert!(base.cast::<IStringable>().is_err());
    assert!(base.is_object::<Plain>());
    assert_eq!(Base::Instances()?, 1);
    drop(base);
    assert_eq!(Base::Instances()?, 0);

    let base = Base::WithValue_compose(9, Declarative)?;
    assert_eq!(base.Describe()?, "Declarative:Base(9)");
    assert!(!base.is_object::<Declarative>());
    let overrides: IBaseOverrides = base.cast()?;
    assert_eq!(base.cast::<IUnknown>()?, overrides.cast::<IUnknown>()?);
    drop(base);
    assert_eq!(Base::Instances()?, 1);
    assert_eq!(overrides.cast::<Base>()?.Name()?, "Declarative:Base");
    drop(overrides);
    assert_eq!(Base::Instances()?, 0);

    test_failure()?;
    test_inner()?;
    test_packed_outer()?;
    test_standalone()
}

// The component fails after constructing the base for negative values, so the factory must release
// the inner object and leave the outputs null.
fn test_failure() -> Result<()> {
    assert_eq!(
        Base::WithValue_compose(-1, Derived::new())
            .unwrap_err()
            .code(),
        E_INVALIDARG
    );
    assert_eq!(Base::Instances()?, 0);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);

    let factory = factory::<Base, IBaseFactory>()?;
    let call = factory.vtable().WithValue;
    let mut inner = dangling_mut::<c_void>();
    let mut result = dangling_mut::<c_void>();
    unsafe {
        assert_eq!(
            call(factory.as_raw(), 1, null_mut(), null_mut(), &mut result),
            E_POINTER
        );
        assert!(result.is_null());
        assert_eq!(Base::Instances()?, 0);

        let (outer, slot) = Derived::compose(Derived::new());
        let hr = call(
            factory.as_raw(),
            -1,
            outer.as_raw(),
            (&raw mut *slot).cast(),
            &mut result,
        );
        assert_eq!(hr, E_INVALIDARG);
        assert!(slot.is_none() && result.is_null());
        drop(outer);

        result = dangling_mut();
        assert_eq!(
            call(factory.as_raw(), -1, null_mut(), &mut inner, &mut result),
            E_INVALIDARG
        );
        assert!(inner.is_null() && result.is_null());
    }
    assert_eq!(Base::Instances()?, 0);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);
    Ok(())
}

// The non-delegating inner object answers for the base alone: it has its own identity, reports the
// base's class name, and does not reach the derived interfaces.
fn test_inner() -> Result<()> {
    let factory = factory::<Base, IBaseFactory>()?;
    let call = factory.vtable().WithValue;
    let mut result = null_mut();
    let (outer, slot) = unsafe { Derived::compose(Derived::new()) };
    unsafe {
        call(
            factory.as_raw(),
            3,
            outer.as_raw(),
            (&raw mut *slot).cast(),
            &mut result,
        )
        .ok()?;
    }
    let base = unsafe { Base::from_raw(result) };

    // The outer object owns the only reference to the inner object, and the result is counted on
    // the outer object.
    assert_eq!(ref_count(slot.as_ref().unwrap()), 1);
    assert_eq!(ref_count(&outer), 2);
    assert_eq!(ref_count(&base), 2);

    let inner = slot.as_ref().unwrap().clone();
    let outer_identity = outer.cast::<IUnknown>()?;

    assert_eq!(base.cast::<IUnknown>()?, outer_identity);
    assert_eq!(inner.cast::<IUnknown>()?.as_raw(), inner.as_raw());
    assert_ne!(inner.as_raw(), outer_identity.as_raw());
    assert_eq!(inner.GetRuntimeClassName()?, "CompositionRust.Base");
    assert!(inner.cast::<IStringable>().is_err());
    assert!(inner.cast::<IWeakReferenceSource>().is_err());

    // The base's interfaces from the inner object skip the derived override and share the outer
    // identity.
    let overrides = inner.cast::<IBaseOverrides>()?;
    assert_eq!(overrides.Name()?, "Base");
    assert_eq!(base.Name()?, "Rust:Base");
    assert_eq!(overrides.cast::<IUnknown>()?, outer_identity);

    drop(inner);
    drop(overrides);
    drop(outer_identity);
    drop(outer);
    assert_eq!(Base::Instances()?, 1);
    drop(base);
    assert_eq!(Base::Instances()?, 0);
    assert_eq!(DERIVED.load(Ordering::Relaxed), 0);
    Ok(())
}

// COM objects may be packed, so the base must not assume an aligned outer object. This outer owns
// the inner object and forwards queries for other interfaces to it. It is agile, as the composable
// construction contract requires.
#[repr(C, packed)]
struct PackedOuter {
    vtable: *const IInspectable_Vtbl,
    state: *const PackedState,
}

struct PackedState {
    count: AtomicU32,
    inner: AtomicPtr<c_void>,
}

#[repr(C, align(16))]
struct PackedStorage {
    prefix: u8,
    outer: PackedOuter,
}

unsafe fn packed_state<'a>(this: *mut c_void) -> &'a PackedState {
    unsafe { &*this.cast::<PackedOuter>().read_unaligned().state }
}

unsafe extern "system" fn packed_query(
    this: *mut c_void,
    iid: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        if *iid == IUnknown::IID || *iid == IInspectable::IID {
            *result = this;
            packed_add_ref(this);
            HRESULT(0)
        } else {
            let inner = packed_state(this).inner.load(Ordering::Acquire);
            (IUnknown::from_raw_borrowed(&inner)
                .unwrap()
                .vtable()
                .QueryInterface)(inner, iid, result)
        }
    }
}

unsafe extern "system" fn packed_add_ref(this: *mut c_void) -> u32 {
    unsafe { packed_state(this).count.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn packed_release(this: *mut c_void) -> u32 {
    let state = unsafe { packed_state(this) };
    let remaining = state.count.fetch_sub(1, Ordering::AcqRel) - 1;
    if remaining == 0 {
        drop(unsafe { IInspectable::from_raw(state.inner.swap(null_mut(), Ordering::AcqRel)) });
    }
    remaining
}

unsafe extern "system" fn packed_no_trust_level(_: *mut c_void, _: *mut i32) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn packed_no_iids(
    _: *mut c_void,
    _: *mut u32,
    _: *mut *mut GUID,
) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn packed_no_name(_: *mut c_void, _: *mut *mut c_void) -> HRESULT {
    E_NOTIMPL
}

static PACKED_VTABLE: IInspectable_Vtbl = IInspectable_Vtbl {
    base: IUnknown_Vtbl {
        QueryInterface: packed_query,
        AddRef: packed_add_ref,
        Release: packed_release,
    },
    GetIids: packed_no_iids,
    GetRuntimeClassName: packed_no_name,
    GetTrustLevel: packed_no_trust_level,
};

fn test_packed_outer() -> Result<()> {
    let state = PackedState {
        count: AtomicU32::new(1),
        inner: AtomicPtr::new(null_mut()),
    };
    let mut storage = PackedStorage {
        prefix: 0,
        outer: PackedOuter {
            vtable: &PACKED_VTABLE,
            state: &state,
        },
    };
    let outer = (&raw mut storage.outer).cast::<c_void>();
    assert!(!outer.addr().is_multiple_of(align_of::<usize>()));

    let factory = factory::<Base, IBaseFactory>()?;
    let mut result = null_mut();
    unsafe {
        (factory.vtable().WithValue)(
            factory.as_raw(),
            6,
            outer,
            state.inner.as_ptr(),
            &mut result,
        )
        .ok()?;
    }
    let base = unsafe { Base::from_raw(result) };
    assert_eq!(state.count.load(Ordering::Relaxed), 2);

    // `Describe` queries for the overridable interface through the outer object and releases it.
    assert_eq!(base.Describe()?, "Base(6)");
    assert_eq!(state.count.load(Ordering::Relaxed), 2);
    drop(base);
    assert_eq!(state.count.load(Ordering::Relaxed), 1);

    unsafe { packed_release(outer) };
    assert!(state.inner.load(Ordering::Relaxed).is_null());
    assert_eq!(Base::Instances()?, 0);
    Ok(())
}

// A base without an outer object behaves like any other object, including weak references.
fn test_standalone() -> Result<()> {
    // The inner object and the result are both references to the base.
    let factory = factory::<Base, IBaseFactory>()?;
    let mut inner = null_mut();
    let mut result = null_mut();
    unsafe {
        (factory.vtable().WithValue)(factory.as_raw(), 4, null_mut(), &mut inner, &mut result)
            .ok()?;
    }
    let inner = unsafe { IInspectable::from_raw(inner) };
    let base = unsafe { Base::from_raw(result) };
    assert_eq!(inner.cast::<IUnknown>()?, base.cast::<IUnknown>()?);
    assert_eq!(ref_count(&base), 2);
    drop(inner);
    assert_eq!(ref_count(&base), 1);
    drop(base);
    assert_eq!(Base::Instances()?, 0);

    let base = Base::WithValue(4)?;
    let inspectable: &IInspectable = (&base).into();
    assert_eq!(inspectable.GetRuntimeClassName()?, "CompositionRust.Base");
    let weak = base.downgrade()?;
    assert_eq!(weak.upgrade().unwrap().Describe()?, "Base(4)");
    drop(base);
    assert!(weak.upgrade().is_none());
    assert_eq!(Base::Instances()?, 0);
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
