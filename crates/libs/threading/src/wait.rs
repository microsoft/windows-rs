use super::*;
use alloc::sync::Arc;
use core::ptr::null_mut;

/// A reusable one-shot wait on the default Windows thread pool.
///
/// Call [`arm`](Self::arm) once for each signal you want to receive. The callback runs
/// on a worker thread. A panic in the callback aborts the process.
///
/// Dropping the wait cancels it and waits for running callbacks before closing the handle.
/// Do not cancel or drop it from its callback or while holding a lock the callback needs.
pub struct Wait {
    wait: PTP_WAIT,
    handle: Handle,
    _callback: Arc<dyn Fn() + Send + Sync>,
}

impl Wait {
    /// Takes ownership of a handle and starts idle. Use `IntoRawHandle::into_raw_handle`
    /// to transfer an `OwnedHandle`.
    ///
    /// # Safety
    ///
    /// `handle` must be a valid waitable handle with `SYNCHRONIZE` access, not a mutex.
    /// It must be owned by the caller and closable with `CloseHandle`. Do not close it
    /// or transfer ownership again, even if construction panics.
    pub unsafe fn from_raw_handle<F: Fn() + Send + Sync + 'static>(
        handle: *mut c_void,
        callback: F,
    ) -> Self {
        unsafe extern "system" fn invoke<F: Fn()>(
            _: PTP_CALLBACK_INSTANCE,
            context: PVOID,
            _: PTP_WAIT,
            _: TP_WAIT_RESULT,
        ) {
            // The allocation stays live until Drop has drained all callbacks.
            unsafe { (*context.cast::<F>())() };
        }

        let handle = Handle(handle);
        let callback = Arc::new(callback);
        let wait = check_ptr(unsafe {
            CreateThreadpoolWait(
                Some(invoke::<F>),
                Arc::as_ptr(&callback).cast_mut().cast(),
                null_mut(),
            )
        });
        Self {
            wait,
            handle,
            _callback: callback,
        }
    }

    /// Queues one callback when the handle is signaled. Replaces a pending wait without
    /// canceling already queued callbacks. Callbacks from different arms can overlap.
    pub fn arm(&mut self) {
        unsafe { SetThreadpoolWait(self.wait, self.handle.0, null_mut()) };
    }

    /// Tries to acquire the signal on the calling thread without blocking or invoking the
    /// callback. Success can consume the signal, for example by resetting an auto-reset event.
    /// This competes with an armed wait, so call it before arming, not to check whether a
    /// callback is pending.
    pub fn try_wait(&self) -> bool {
        match unsafe { WaitForSingleObject(self.handle.0, 0) } {
            result if result == WAIT_OBJECT_0 as u32 => true,
            result if result == WAIT_TIMEOUT as u32 => false,
            _ => panic!("WaitForSingleObject failed: {}", unsafe { GetLastError() }),
        }
    }

    /// Disarms the wait, cancels queued callbacks and waits for running callbacks to return.
    /// The wait can be armed again.
    pub fn cancel(&mut self) {
        unsafe {
            SetThreadpoolWait(self.wait, null_mut(), null_mut());
            WaitForThreadpoolWaitCallbacks(self.wait, 1);
        }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        self.cancel();
        unsafe { CloseThreadpoolWait(self.wait) };
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
