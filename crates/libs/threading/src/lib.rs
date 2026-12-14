#![doc = include_str!("../readme.md")]
#![no_std]
#![expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

mod bindings;
use bindings::*;

mod pool;
pub use pool::*;

extern crate alloc;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use core::cell::UnsafeCell;
use core::ffi::c_void;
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
/// The calling thread advances the iterator, handing items to the default thread pool as they
/// arrive, using at most one thread per active processor. Once the iterator is exhausted, the
/// calling thread takes the remaining items too. Items are taken in order but may finish in any
/// order. The closure must be `Sync`, and iterator items must be `Send`.
///
/// A panic on a pool thread aborts the process. A panic on the calling thread unwinds once the
/// running pool threads have finished; items that no thread took are dropped.
pub fn for_each<I, F, T>(i: I, f: F)
where
    I: Iterator<Item = T>,
    F: Fn(T) + Sync,
    T: Send,
{
    let workers = processors()
        .min(i.size_hint().1.unwrap_or(usize::MAX))
        .saturating_sub(1);
    if workers == 0 {
        i.for_each(f);
        return;
    }

    let batch = Batch {
        lock: UnsafeCell::new(RTL_SRWLOCK::default()),
        queue: UnsafeCell::new(Queue {
            items: VecDeque::new(),
            running: 0,
            workers,
        }),
        f,
    };

    unsafe extern "system" fn callback<T: Send, F: Fn(T) + Sync>(
        _: PTP_CALLBACK_INSTANCE,
        context: *mut c_void,
        _: PTP_WORK,
    ) {
        unsafe { (*(context as *const Batch<T, F>)).work() }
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

    let mut wait = None;
    for item in i {
        if batch.push(item) {
            let work = wait.get_or_insert_with(|| {
                let context = &batch as *const Batch<T, F>;
                Wait(check_ptr(unsafe {
                    CreateThreadpoolWork(
                        Some(callback::<T, F>),
                        context as _,
                        core::ptr::null_mut(),
                    )
                }))
            });
            unsafe { SubmitThreadpoolWork(work.0) };
        }
    }
    batch.run();
}

struct Batch<T, F> {
    lock: UnsafeCell<RTL_SRWLOCK>,
    queue: UnsafeCell<Queue<T>>,
    f: F,
}

struct Queue<T> {
    items: VecDeque<T>,
    // Pool callbacks submitted and not yet finished.
    running: usize,
    workers: usize,
}

// The queue is only accessed under the lock, and the closure is shared.
unsafe impl<T: Send, F: Sync> Sync for Batch<T, F> {}

impl<T, F: Fn(T)> Batch<T, F> {
    fn locked<R>(&self, f: impl FnOnce(&mut Queue<T>) -> R) -> R {
        struct Release(*mut RTL_SRWLOCK);

        impl Drop for Release {
            fn drop(&mut self) {
                unsafe { ReleaseSRWLockExclusive(self.0) }
            }
        }

        unsafe { AcquireSRWLockExclusive(self.lock.get()) };
        let _release = Release(self.lock.get());
        f(unsafe { &mut *self.queue.get() })
    }

    // Queues an item, returning whether to submit another pool callback.
    fn push(&self, item: T) -> bool {
        self.locked(|queue| {
            queue.items.push_back(item);
            let submit = queue.running < queue.workers;
            queue.running += submit as usize;
            submit
        })
    }

    // The calling thread takes the items left once the iterator is exhausted.
    fn run(&self) {
        while let Some(item) = self.locked(|queue| queue.items.pop_front()) {
            (self.f)(item);
        }
    }

    // A pool callback stops when the queue is empty, under the same lock as `push`, so an item
    // queued afterward always submits another callback.
    fn work(&self) {
        while let Some(item) = self.locked(|queue| {
            let item = queue.items.pop_front();
            queue.running -= item.is_none() as usize;
            item
        }) {
            (self.f)(item);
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
