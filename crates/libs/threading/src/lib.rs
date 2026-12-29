#![doc = include_str!("../readme.md")]
#![no_std]
#![expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

mod bindings;
use bindings::*;

mod pool;
pub use pool::*;

mod wait;
pub use wait::*;

extern crate alloc;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ops::Range;
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;

/// Submits a closure to the default thread pool.
///
/// The closure must be `Send + 'static`.
///
/// This uses `TrySubmitThreadpoolCallback` and reuses worker threads.
pub fn submit<F: FnOnce() + Send + 'static>(f: F) {
    // SAFETY: the closure has `'static` lifetime.
    assert!(
        unsafe { submit_with_environment(core::ptr::null(), f) },
        "allocation failed"
    );
}

/// The order in which the thread pool runs queued callbacks.
///
/// Callbacks with a higher priority start before queued callbacks with a lower priority. Priority
/// does not change the priority of the thread that runs the callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Priority {
    /// Runs before normal and low priority callbacks, such as for work the user is waiting on.
    High,
    /// The priority used by `submit`.
    #[default]
    Normal,
    /// Runs after high and normal priority callbacks, such as for background indexing.
    Low,
}

impl Priority {
    fn to_raw(self) -> TP_CALLBACK_PRIORITY {
        match self {
            Self::High => TP_CALLBACK_PRIORITY_HIGH,
            Self::Normal => TP_CALLBACK_PRIORITY_NORMAL,
            Self::Low => TP_CALLBACK_PRIORITY_LOW,
        }
    }
}

/// Submits a closure to the default thread pool with the given priority.
///
/// The closure must be `Send + 'static`.
pub fn submit_with_priority<F: FnOnce() + Send + 'static>(priority: Priority, f: F) {
    let environment = environment(core::ptr::null_mut(), core::ptr::null_mut(), priority);

    // SAFETY: the closure has `'static` lifetime, and the thread pool copies the environment.
    assert!(
        unsafe { submit_with_environment(&environment, f) },
        "allocation failed"
    );
}

/// Submits a closure to the default thread pool to run once `delay` has elapsed.
///
/// The closure must be `Send + 'static`. The delay is a minimum: the closure never runs before
/// `delay` has elapsed, but it may run later if the system is busy or the system timer resolution
/// is coarse, which is often about 15 milliseconds.
pub fn submit_after<F: FnOnce() + Send + 'static>(delay: Duration, f: F) {
    struct Delayed<F> {
        deadline: Option<i64>,
        f: F,
    }

    // Thread pool timers can expire before their due time, so the callback checks a monotonic
    // deadline and rearms the one-shot timer until it has passed. The closure is only freed when
    // it runs.
    unsafe extern "system" fn callback<F: FnOnce() + Send>(
        _: PTP_CALLBACK_INSTANCE,
        context: *mut c_void,
        timer: PTP_TIMER,
    ) {
        let delayed = context as *mut Delayed<F>;
        let remaining = match unsafe { (*delayed).deadline } {
            Some(deadline) => ticks_to_duration(deadline.saturating_sub(counter())),
            None => Duration::MAX,
        };

        if remaining.is_zero() {
            unsafe {
                CloseThreadpoolTimer(timer);
                (Box::from_raw(delayed).f)();
            }
        } else {
            set_timer(timer, remaining);
        }
    }

    let context = Box::into_raw(Box::new(Delayed {
        deadline: duration_to_ticks(delay).and_then(|ticks| counter().checked_add(ticks)),
        f,
    }));
    let timer =
        unsafe { CreateThreadpoolTimer(Some(callback::<F>), context as _, core::ptr::null_mut()) };

    if timer.is_null() {
        // SAFETY: the thread pool did not take ownership of the closure.
        drop(unsafe { Box::from_raw(context) });
        panic!("allocation failed");
    }

    set_timer(timer, delay);
}

fn set_timer(timer: PTP_TIMER, delay: Duration) {
    // A negative due time is relative to now, in 100-nanosecond units.
    let ticks = delay.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64;
    let due = (-ticks) as u64;
    let mut due = FILETIME {
        dwLowDateTime: due as u32,
        dwHighDateTime: (due >> 32) as u32,
    };

    unsafe { SetThreadpoolTimer(timer, &mut due, 0, 0) };
}

// The performance counter is the monotonic clock behind `std::time::Instant`.
fn counter() -> i64 {
    let mut value = LARGE_INTEGER::default();
    unsafe {
        QueryPerformanceCounter(&mut value);
        value.QuadPart
    }
}

fn frequency() -> u128 {
    let mut value = LARGE_INTEGER::default();
    unsafe {
        QueryPerformanceFrequency(&mut value);
        value.QuadPart as u128
    }
}

// Both conversions round up so that a deadline is never reported as reached early.
fn duration_to_ticks(duration: Duration) -> Option<i64> {
    i64::try_from((duration.as_nanos() * frequency()).div_ceil(1_000_000_000)).ok()
}

fn ticks_to_duration(ticks: i64) -> Duration {
    let nanos = (ticks.max(0) as u128 * 1_000_000_000).div_ceil(frequency());
    Duration::from_nanos(nanos.min(u64::MAX as u128) as u64)
}

/// Calls the closure on each item in parallel and waits for completion.
///
/// The items are a `Range<usize>`, a slice, a mutable slice, or a vector, which the closure
/// receives as indexes, shared references, mutable references, or owned values. The calling thread
/// and up to one default pool thread per other processor available to the process take items by
/// index, so items are taken in order but may finish in any order. The closure must be `Sync`.
///
/// Items must not wait for one another, such as on a barrier or a channel fed by another item.
/// No more items run at once than there are processors, and with one processor the calling thread
/// runs every item in turn. Use [`Pool::scope`] for other iterators or for tasks that coordinate.
///
/// A panic in the closure aborts the process, on the calling thread as on pool threads.
pub fn for_each<I, F>(items: I, f: F)
where
    I: Items,
    F: Fn(I::Item) + Sync,
{
    let (source, len) = items.source();

    // A single item runs on the calling thread, without asking how many processors there are.
    let workers = if len > 1 {
        processors().min(len).saturating_sub(1)
    } else {
        0
    };
    let batch = Batch::<I, F>::new(source, len, workers + 1, f);
    let context = &batch as *const Batch<I, F> as *mut c_void;

    // The calling thread also runs this callback, with no work object, so a panic on any thread
    // aborts rather than unwinding, and every index is taken before the batch is dropped.
    unsafe extern "system" fn callback<I: Items, F: Fn(I::Item) + Sync>(
        _: PTP_CALLBACK_INSTANCE,
        context: *mut c_void,
        work: PTP_WORK,
    ) {
        let batch = unsafe { &*(context as *const Batch<I, F>) };
        batch.run();
        if work.is_null() {
            batch.rest();
        }
    }

    let work = if workers > 0 {
        let work = check_ptr(unsafe {
            CreateThreadpoolWork(Some(callback::<I, F>), context, core::ptr::null_mut())
        });
        for _ in 0..workers {
            unsafe { SubmitThreadpoolWork(work) };
        }
        work
    } else {
        core::ptr::null_mut()
    };

    unsafe { callback::<I, F>(core::ptr::null_mut(), context, core::ptr::null_mut()) };

    // Callbacks that have not started have nothing left to take, so they are cancelled.
    if !work.is_null() {
        unsafe {
            WaitForThreadpoolWorkCallbacks(work, 1);
            CloseThreadpoolWork(work);
        }
    }
}

/// Items that [`for_each`] can split among threads by index.
///
/// Implemented for `Range<usize>`, `&[T]`, `&mut [T]`, and `Vec<T>`, whose items the closure
/// receives as `usize`, `&T`, `&mut T`, and `T` respectively.
pub trait Items: items::Split {}

mod items {
    use super::*;

    // `take` is called exactly once per index below the length, from any thread.
    pub trait Split {
        type Item;
        type Source: Sync;

        fn source(self) -> (Self::Source, usize);

        unsafe fn take(source: &Self::Source, index: usize) -> Self::Item;
    }

    // Each index is taken by one thread, so the elements only need to be `Send`. The field is
    // private to the crate because callers can reach `Split::source` through `Items`.
    pub struct Unique<T>(pub(crate) T);

    unsafe impl<T: Send> Sync for Unique<*mut T> {}

    // The vector keeps its allocation but no longer owns its elements, which `take` moves out.
    unsafe impl<T: Send> Sync for Unique<Vec<T>> {}
}

impl items::Split for Range<usize> {
    type Item = usize;
    type Source = usize;

    fn source(self) -> (Self::Source, usize) {
        (self.start, self.len())
    }

    unsafe fn take(start: &Self::Source, index: usize) -> usize {
        start + index
    }
}

impl Items for Range<usize> {}

impl<'a, T: Sync> items::Split for &'a [T] {
    type Item = &'a T;
    type Source = &'a [T];

    fn source(self) -> (Self::Source, usize) {
        (self, self.len())
    }

    unsafe fn take(source: &Self::Source, index: usize) -> &'a T {
        unsafe { source.get_unchecked(index) }
    }
}

impl<T: Sync> Items for &[T] {}

impl<'a, T: Send> items::Split for &'a mut [T] {
    type Item = &'a mut T;
    type Source = items::Unique<*mut T>;

    fn source(self) -> (Self::Source, usize) {
        (items::Unique(self.as_mut_ptr()), self.len())
    }

    unsafe fn take(source: &Self::Source, index: usize) -> &'a mut T {
        unsafe { &mut *source.0.add(index) }
    }
}

impl<T: Send> Items for &mut [T] {}

impl<T: Send> items::Split for Vec<T> {
    type Item = T;
    type Source = items::Unique<Self>;

    fn source(mut self) -> (Self::Source, usize) {
        let len = self.len();
        unsafe { self.set_len(0) };
        (items::Unique(self), len)
    }

    unsafe fn take(source: &Self::Source, index: usize) -> T {
        unsafe { source.0.as_ptr().add(index).read() }
    }
}

impl<T: Send> Items for Vec<T> {}

struct Batch<I: Items, F> {
    source: I::Source,
    len: usize,
    shared: usize,
    next: Counter,
    f: F,
}

// Every thread increments the counter for each item, so it gets its own cache line rather than
// invalidating the fields each item reads.
#[repr(align(128))]
struct Counter(AtomicUsize);

impl<I: Items, F: Fn(I::Item)> Batch<I, F> {
    // Each of the `threads` calls to `run` claims one index past the shared ones before it stops,
    // so the shared indexes stop `threads` short of `usize::MAX` and the counter cannot wrap back
    // to an index that was already taken. `rest` takes the few indexes beyond them.
    fn new(source: I::Source, len: usize, threads: usize, f: F) -> Self {
        Self {
            source,
            len,
            shared: len.min(usize::MAX - threads),
            next: Counter(AtomicUsize::new(0)),
            f,
        }
    }

    fn run(&self) {
        loop {
            let index = self.next.0.fetch_add(1, Ordering::Relaxed);
            if index >= self.shared {
                break;
            }
            (self.f)(unsafe { I::take(&self.source, index) });
        }
    }

    // Called once, by the calling thread after its `run`.
    fn rest(&self) {
        for index in self.shared..self.len {
            (self.f)(unsafe { I::take(&self.source, index) });
        }
    }
}

// A process whose affinity is restricted runs in one processor group, whose affinity mask counts
// its processors. Otherwise, since Windows 11, processes span all processor groups.
fn processors() -> usize {
    let mut process = 0;
    let mut system = 0;
    unsafe {
        if GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) != 0
            && process != system
        {
            process.count_ones() as usize
        } else {
            GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) as usize
        }
    }
}

/// The thread identifier of the calling thread.
pub fn thread_id() -> u32 {
    unsafe { GetCurrentThreadId() }
}

/// Suspends the execution of the current thread until the time-out interval elapses.
pub fn sleep(milliseconds: u32) {
    unsafe {
        Sleep(milliseconds);
    }
}

// Thread-pool allocation failures are unrecoverable here.
fn check<D: Default + PartialEq>(result: D) -> D {
    assert!(result != D::default(), "allocation failed");

    result
}

// As with `check`, but for the thread pool APIs that report failure by returning a null pointer.
fn check_ptr<T>(result: *mut T) -> *mut T {
    assert!(!result.is_null(), "allocation failed");

    result
}

fn environment(
    pool: PTP_POOL,
    cleanup_group: PTP_CLEANUP_GROUP,
    priority: Priority,
) -> TP_CALLBACK_ENVIRON_V3 {
    TP_CALLBACK_ENVIRON_V3 {
        Version: 3,
        Pool: pool,
        CleanupGroup: cleanup_group,
        CallbackPriority: priority.to_raw(),
        Size: size_of::<TP_CALLBACK_ENVIRON_V3>() as u32,
        ..Default::default()
    }
}

// This function is `unsafe` as it cannot ensure that the lifetime of the closure is sufficient or
// whether the `environment` pointer is valid.
unsafe fn submit_with_environment<F: FnOnce() + Send>(
    environment: *const TP_CALLBACK_ENVIRON_V3,
    f: F,
) -> bool {
    unsafe extern "system" fn callback<F: FnOnce() + Send>(
        _: PTP_CALLBACK_INSTANCE,
        callback: *mut c_void,
    ) {
        unsafe {
            Box::from_raw(callback as *mut F)();
        }
    }

    let context = Box::into_raw(Box::new(f));
    if unsafe {
        TrySubmitThreadpoolCallback(Some(callback::<F>), context as _, environment.cast_mut())
    } != 0
    {
        true
    } else {
        // SAFETY: the thread pool rejected the callback and did not take ownership.
        drop(unsafe { Box::from_raw(context) });
        false
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::cell::RefCell;

    // Two threads finish a batch that ends at `usize::MAX`, as if the earlier indexes were taken.
    #[test]
    fn batch_ending_at_usize_max_takes_each_index_once() {
        let first = usize::MAX - 4;
        let taken = RefCell::new(Vec::new());
        let batch = Batch::<Range<usize>, _>::new(0, usize::MAX, 2, |index| {
            assert!(index >= first);
            taken.borrow_mut().push(index);
        });
        batch.next.0.store(first, Ordering::Relaxed);
        batch.run();
        batch.run();
        batch.rest();
        assert_eq!(*taken.borrow(), Vec::from_iter(first..usize::MAX));
    }
}
