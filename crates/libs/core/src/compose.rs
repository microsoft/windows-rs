use super::*;

/// A storage cell for the inner non-delegating `IInspectable` produced by COM aggregation
/// (composition).
///
/// The wrapper exists to satisfy `Send`/`Sync` for objects that embed it.
///
/// # Safety contract
///
/// The slot is written exactly once, during the call to [`Compose::compose`], before the
/// outer object is shared. After that point it is only read (during `IUnknown::QueryInterface`
/// fall-through) through a shared reference. Any object using this slot must be agile or
/// otherwise guarantee that the inner `IInspectable` may be observed from multiple threads.
#[doc(hidden)]
#[repr(transparent)]
pub struct ComposeBase(Option<IInspectable>);

// SAFETY: see the type-level safety contract above.
unsafe impl Send for ComposeBase {}
// SAFETY: see the type-level safety contract above.
unsafe impl Sync for ComposeBase {}

impl ComposeBase {
    /// Constructs an empty (non-aggregated) base slot.
    #[doc(hidden)]
    pub const fn new() -> Self {
        Self(None)
    }

    /// Returns a shared reference to the underlying `Option<IInspectable>`.
    #[doc(hidden)]
    #[inline]
    pub fn as_option(&self) -> &Option<IInspectable> {
        &self.0
    }

    /// Returns the slot written by a composable factory.
    ///
    /// # Safety
    ///
    /// `this` must be valid for writes and not otherwise accessed during `'a`.
    pub(crate) unsafe fn slot<'a>(this: *mut Self) -> &'a mut Option<IInspectable> {
        unsafe { &mut (*this).0 }
    }
}

/// A composable class, or an instance interface declared by one, that an inner object returns
/// counted on its outer object.
///
/// `windows-bindgen` implements this trait for composable classes and their exclusive instance
/// interfaces, including overridable and protected interfaces. The base calls of
/// `#[implement(..., Compose = true)]` objects require it: the inner object may answer other
/// interfaces, such as `IUnknown` or `IWeakReferenceSource`, with references that do not keep the
/// outer object alive.
///
/// # Safety
///
/// `Self` must be a composable class or an interface that is exclusive to and implemented by a
/// composable class. Composable implementations count references to these interfaces on the
/// outer object, as COM aggregation requires.
pub unsafe trait ComposableInterface: Interface {}

/// A trait used to support aggregation (composition) of WinRT runtime classes.
///
/// Composable WinRT factory methods take an "outer" `IInspectable` (the controlling
/// unknown) and an out-pointer for the "inner" non-delegating `IInspectable`. When a Rust
/// implementation type derives from a composable WinRT class it must hand the runtime an
/// outer `IInspectable` and provide a slot for the runtime to write back the inner.
///
/// The `windows-implement` proc macro implements this trait for types marked with
/// `#[implement(..., Compose = true)]`. The first interface must derive from `IInspectable`.
///
/// # Safety
///
/// `compose` must return the identity of a newly allocated object that owns the returned slot,
/// delegates unrecognized queries to the slot's contents, and releases them on destruction. The
/// identity must be agile: it and every interface it returns from `QueryInterface` must be safe to
/// call from any thread, since a composable base may call them from any thread.
#[doc(hidden)]
pub unsafe trait Compose: Sized {
    /// Returns the outer `IInspectable` for `implementation` together with a mutable
    /// reference to the slot where the runtime should write back the inner non-delegating
    /// `IInspectable`.
    ///
    /// # Safety
    ///
    /// The returned mutable reference points into the heap-allocated outer implementation
    /// object that backs the returned `IInspectable`. Callers must keep the `IInspectable`
    /// alive (so the slot remains valid) for the duration of the composable factory call
    /// that consumes it, and must ensure `'a` does not outlive the returned `IInspectable`.
    unsafe fn compose<'a>(implementation: Self) -> (IInspectable, &'a mut Option<IInspectable>);
}
