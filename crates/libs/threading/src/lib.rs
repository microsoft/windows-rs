#![doc = include_str!("../readme.md")]
#![no_std]
#![expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

mod bindings;
use bindings::*;

mod pool;
pub use pool::*;

extern crate alloc;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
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
/// The calling thread takes items too, and the rest run on the default thread pool, using at most
/// one thread per active processor. Items are taken in order but may finish in any order. The
/// closure must be `Sync`, and iterator items must be `Send`.
///
/// A panic on a pool thread aborts the process. A panic on the calling thread unwinds once the
/// running pool threads have finished; items that no thread took are dropped.
pub fn for_each<I, F, T>(i: I, f: F)
where
    I: Iterator<Item = T>,
    F: Fn(T) + Sync,
    T: Send,
{
    let mut items: Vec<T> = i.collect();
    let workers = items.len().min(processors()).saturating_sub(1);
    if workers == 0 {
        items.into_iter().for_each(f);
        return;
    }

    // The batch owns the items; `Vec` keeps only the allocation.
    let len = items.len();
    let batch = Batch {
        items: items.as_mut_ptr(),
        len,
        next: AtomicUsize::new(0),
        f,
    };
    unsafe { items.set_len(0) };

    unsafe extern "system" fn callback<T: Send, F: Fn(T) + Sync>(
        _: PTP_CALLBACK_INSTANCE,
        context: *mut c_void,
        _: PTP_WORK,
    ) {
        unsafe { (*(context as *const Batch<T, F>)).run() }
    }

    // The calling thread takes any items left, so callbacks that have not started are cancelled.
    // Running callbacks are waited for before the batch is dropped, including while unwinding.
    struct Wait(PTP_WORK);

    impl Drop for Wait {
        fn drop(&mut self) {
            unsafe {
                WaitForThreadpoolWorkCallbacks(self.0, 1);
                CloseThreadpoolWork(self.0);
            }
        }
    }

    let context = &batch as *const Batch<T, F>;
    let work = check_ptr(unsafe {
        CreateThreadpoolWork(Some(callback::<T, F>), context as _, core::ptr::null_mut())
    });
    let _wait = Wait(work);
    for _ in 0..workers {
        unsafe { SubmitThreadpoolWork(work) };
    }
    batch.run();
}

struct Batch<T, F> {
    items: *mut T,
    len: usize,
    next: AtomicUsize,
    f: F,
}

// Each item is moved out by exactly one thread, and the closure is shared.
unsafe impl<T: Send, F: Sync> Sync for Batch<T, F> {}

impl<T, F: Fn(T)> Batch<T, F> {
    fn run(&self) {
        loop {
            let index = self.next.fetch_add(1, Ordering::Relaxed);
            if index >= self.len {
                break;
            }
            (self.f)(unsafe { self.items.add(index).read() });
        }
    }
}

impl<T, F> Drop for Batch<T, F> {
    fn drop(&mut self) {
        // Items no thread took, after a panic on the calling thread or a failure to create the work.
        let taken = (*self.next.get_mut()).min(self.len);
        for index in taken..self.len {
            unsafe { self.items.add(index).drop_in_place() };
        }
    }
}

fn processors() -> usize {
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS as u16) as usize }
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
