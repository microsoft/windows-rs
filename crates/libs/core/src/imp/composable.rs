use super::*;
use crate::{
    GUID, HRESULT, IInspectable, IInspectable_Vtbl, IUnknown_Vtbl, IUnknownImpl, Interface,
};
use core::ffi::c_void;
use core::ptr::null_mut;

/// The aggregation slot of a composable [`ComCell`]: the controlling outer `IInspectable`, or null
/// for a standalone object, and the object's own composed base, if any.
///
/// The outer is not counted. It owns the inner object, so it outlives every call that reads this
/// slot. The outer is written once by [`ComCell::compose_outer`] before the object is published.
/// `B` is `()`, or [`ComposeBase`](crate::ComposeBase) for an object that also derives from a
/// composable class.
#[doc(hidden)]
#[repr(C)]
pub struct ComposableBase<B = ()> {
    pub(crate) outer: *mut c_void,
    pub(crate) base: B,
}

// SAFETY: the outer is written before the object is published and only read afterward. The
// construction contract requires the outer to be agile, so it and the interfaces it returns are
// safe to call from any thread.
unsafe impl<B: Send> Send for ComposableBase<B> {}
// SAFETY: as above.
unsafe impl<B: Sync> Sync for ComposableBase<B> {}

impl<B> ComposableBase<B> {
    pub const fn new(base: B) -> Self {
        Self {
            outer: null_mut(),
            base,
        }
    }
}

impl<B: ComBase> ComBase for ComposableBase<B> {
    #[inline(always)]
    fn get(&self) -> Option<&IInspectable> {
        self.base.get()
    }
}

/// The identity and base slot of a composable object that derives from another composable class.
///
/// For `#[implement(..., Composable = true, Compose = true)]`, `into_composable` passes this to
/// a closure that passes it to a `_compose` factory method of the base class. The base receives
/// the object's delegating identity as its outer, so its queries reach the outermost object.
pub struct ComposeOuter<'a> {
    identity: IInspectable,
    slot: &'a mut Option<IInspectable>,
}

impl<'a> ComposeOuter<'a> {
    pub(crate) fn new(identity: IInspectable, slot: &'a mut Option<IInspectable>) -> Self {
        Self { identity, slot }
    }
}

// SAFETY: the identity belongs to an object that owns the slot, delegates queries it does not
// answer to the slot's contents, and releases them on destruction. It is agile because the object
// is `Send` and `Sync` and its construction contract requires an agile outer.
unsafe impl crate::Compose for ComposeOuter<'_> {
    unsafe fn compose<'b>(implementation: Self) -> (IInspectable, &'b mut Option<IInspectable>) {
        // SAFETY: the caller keeps the identity, and therefore the slot, alive for `'b`.
        unsafe {
            (
                implementation.identity,
                &mut *core::ptr::from_mut(implementation.slot),
            )
        }
    }
}

/// Non-delegating entry points of an object generated with `#[implement(..., Composable = true)]`.
///
/// # Safety
///
/// The implementation must use the layout of a `ComCell<N, ComposableBase, _>` whose last
/// interface is the inner vtable built by [`inner_vtable`].
#[doc(hidden)]
pub unsafe trait ComposableImpl: IUnknownImpl {
    /// Answers `QueryInterface` on the inner object without consulting the outer.
    unsafe fn inner_query(&self, iid: *const GUID, interface: *mut *mut c_void) -> HRESULT;

    /// Increments the object's own reference count.
    fn inner_add_ref(&self) -> u32;

    /// Decrements the object's own reference count, freeing the object when it reaches zero.
    unsafe fn inner_release(this: *mut Self) -> u32;

    /// Returns the object's own trust level.
    fn inner_trust_level(&self) -> i32;
}

/// Returns the non-delegating `IInspectable` vtable at interface `-OFFSET` of `T`.
pub const fn inner_vtable<T: ComposableImpl, const OFFSET: isize>() -> IInspectable_Vtbl {
    unsafe extern "system" fn QueryInterface<T: ComposableImpl, const OFFSET: isize>(
        this: *mut c_void,
        iid: *const GUID,
        interface: *mut *mut c_void,
    ) -> HRESULT {
        unsafe {
            let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
            (*this).inner_query(iid, interface)
        }
    }
    unsafe extern "system" fn AddRef<T: ComposableImpl, const OFFSET: isize>(
        this: *mut c_void,
    ) -> u32 {
        unsafe {
            let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
            (*this).inner_add_ref()
        }
    }
    unsafe extern "system" fn Release<T: ComposableImpl, const OFFSET: isize>(
        this: *mut c_void,
    ) -> u32 {
        unsafe {
            let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
            T::inner_release(this)
        }
    }
    unsafe extern "system" fn GetTrustLevel<T: ComposableImpl, const OFFSET: isize>(
        this: *mut c_void,
        value: *mut i32,
    ) -> HRESULT {
        unsafe {
            if value.is_null() {
                return E_POINTER;
            }
            let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
            *value = (*this).inner_trust_level();
            HRESULT(0)
        }
    }
    IInspectable_Vtbl {
        base: IUnknown_Vtbl {
            QueryInterface: QueryInterface::<T, OFFSET>,
            AddRef: AddRef::<T, OFFSET>,
            Release: Release::<T, OFFSET>,
        },
        GetIids: crate::inspectable::get_iids,
        GetRuntimeClassName: crate::inspectable::get_runtime_class_name::<T::Identity>,
        GetTrustLevel: GetTrustLevel::<T, OFFSET>,
    }
}

/// Forwards `GetIids` to the outer of a composed object.
pub(crate) unsafe extern "system" fn delegating_get_iids<T: IUnknownImpl, const OFFSET: isize>(
    this: *mut c_void,
    count: *mut u32,
    values: *mut *mut GUID,
) -> HRESULT {
    unsafe {
        let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
        match T::outer(&*this) {
            Some(outer) => (outer.vtable().GetIids)(outer.as_raw(), count, values),
            None => crate::inspectable::get_iids(this.cast(), count, values),
        }
    }
}

/// Forwards `GetRuntimeClassName` to the outer of a composed object.
pub(crate) unsafe extern "system" fn delegating_get_runtime_class_name<
    T: IUnknownImpl,
    const OFFSET: isize,
>(
    this: *mut c_void,
    value: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        let this = (this as *mut *mut c_void).offset(OFFSET) as *mut T;
        match T::outer(&*this) {
            Some(outer) => (outer.vtable().GetRuntimeClassName)(outer.as_raw(), value),
            None => crate::inspectable::get_runtime_class_name::<T::Identity>(this.cast(), value),
        }
    }
}
