//! These private, non-agile callbacks rely on WebView2's UI-thread contract and COM apartment rules
//! for calls and destruction, which justify their unsafe Send/Sync implementations.
//! The host keeps the STA alive through native teardown. Startup errors may return directly or
//! invoke completion on the calling thread.
//!
//! WebView2 serializes callbacks and does not support nested modal loops inside them.
//! See <https://learn.microsoft.com/microsoft-edge/webview2/concepts/threading-model> and
//! <https://learn.microsoft.com/windows/win32/com/single-threaded-apartments>.

use super::*;
use std::cell::{Cell, RefCell};

include!("handler_macros.rs");

result_handler!(EnvironmentCompleted / EnvironmentCompleted_Impl, ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler / ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler_Impl, value: Ref<ICoreWebView2Environment> => Environment, Ok(Environment(value.ok()?.clone())));
result_handler!(ControllerCompleted / ControllerCompleted_Impl, ICoreWebView2CreateCoreWebView2ControllerCompletedHandler / ICoreWebView2CreateCoreWebView2ControllerCompletedHandler_Impl, value: Ref<ICoreWebView2Controller> => Controller, Ok(Controller(value.ok()?.clone())));
result_handler!(AddScriptCompleted / AddScriptCompleted_Impl, ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler / ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler_Impl, value: &PCWSTR => String, Ok(unsafe { string::borrow(value) }));
result_handler!(GetCookiesCompleted / GetCookiesCompleted_Impl, ICoreWebView2GetCookiesCompletedHandler / ICoreWebView2GetCookiesCompletedHandler_Impl, value: Ref<ICoreWebView2CookieList> => Vec<Cookie>, cookie::collect(value.ok()?));
event_handler!(DevToolsProtocolEventReceived / DevToolsProtocolEventReceived_Impl, ICoreWebView2DevToolsProtocolEventReceivedEventHandler / ICoreWebView2DevToolsProtocolEventReceivedEventHandler_Impl, ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs => DevToolsProtocolEventReceivedArgs);

include!("generated_handlers.rs");

#[cfg(all(test, windows, feature = "system", not(miri)))]
mod tests {
    use super::*;
    use std::{
        rc::Rc,
        sync::{Arc, Mutex, mpsc},
        thread::{self, ThreadId},
        time::{Duration, Instant},
    };

    struct Capture {
        drops: Arc<Mutex<Vec<ThreadId>>>,
        _local: Rc<()>,
    }

    impl Capture {
        fn invoke(&self) {}
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.drops.lock().unwrap().push(thread::current().id());
        }
    }

    fn release_from_another_apartment(create: impl FnOnce(Capture, &StaApartment) -> IUnknown) {
        let apartment = init_sta().unwrap();
        let owner = thread::current().id();
        let drops = Arc::new(Mutex::new(Vec::new()));
        let callback = create(
            Capture {
                drops: drops.clone(),
                _local: Rc::new(()),
            },
            &apartment,
        );
        let reference = AgileReference::new(&callback).unwrap();
        drop(callback);
        let (send, receive) = mpsc::channel();
        let worker = thread::spawn(move || {
            let _apartment = init_sta().unwrap();
            let callback = reference.resolve().unwrap();
            drop(reference);
            drop(callback);
            send.send(()).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            assert!(
                Instant::now() < deadline,
                "cross-apartment release timed out"
            );
            assert!(windows_window::pump());
            match receive.try_recv() {
                Ok(()) => break,
                Err(mpsc::TryRecvError::Empty) => thread::yield_now(),
                Err(error) => panic!("{error}"),
            }
        }
        worker.join().unwrap();
        assert_eq!(*drops.lock().unwrap(), [owner]);
    }

    #[test]
    fn callbacks_do_not_advertise_agility() {
        let _apartment = init_sta().unwrap();
        let callbacks: [IUnknown; 3] = [
            FocusChanged::create(|_| {}).cast().unwrap(),
            ExecuteScriptCompleted::create(|_| {}).cast().unwrap(),
            NavigationCompleted::create(|_| {}).cast().unwrap(),
        ];
        for callback in callbacks {
            for iid in [imp::IAgileObject::IID, imp::IMarshal::IID] {
                let mut result = callback.as_raw();
                assert_eq!(
                    unsafe { callback.query(&iid, &mut result) },
                    imp::E_NOINTERFACE
                );
                assert!(result.is_null());
            }
        }
    }

    #[test]
    fn callback_capture_release_stays_on_owner() {
        release_from_another_apartment(|capture, _| {
            FocusChanged::create(move |_| capture.invoke())
                .cast()
                .unwrap()
        });
    }

    #[test]
    fn pending_completion_capture_release_stays_on_owner() {
        release_from_another_apartment(|capture, _| {
            ExecuteScriptCompleted::create(move |_| capture.invoke())
                .cast()
                .unwrap()
        });
    }

    #[test]
    fn completion_is_taken_before_reentrant_invocation() {
        let _apartment = init_sta().unwrap();
        let slot = Rc::new(RefCell::new(
            None::<ICoreWebView2ExecuteScriptCompletedHandler>,
        ));
        let calls = Rc::new(Cell::new(0));
        let sink = calls.clone();
        let reentrant = slot.clone();
        let callback = ExecuteScriptCompleted::create(move |result| {
            assert_eq!(result.unwrap(), "outer");
            sink.set(sink.get() + 1);
            unsafe {
                let callback = reentrant.borrow();
                let callback = callback.as_ref().unwrap();
                (callback.vtable().Invoke)(callback.as_raw(), HRESULT(0), w!("inner"))
                    .ok()
                    .unwrap();
            }
        });
        *slot.borrow_mut() = Some(callback.clone());
        unsafe {
            (callback.vtable().Invoke)(callback.as_raw(), HRESULT(0), w!("outer"))
                .ok()
                .unwrap();
        };
        assert_eq!(calls.get(), 1);
        slot.borrow_mut().take();
    }

    #[test]
    fn generated_completion_preserves_error_and_releases_capture_once() {
        let _apartment = init_sta().unwrap();
        let capture = Rc::new(());
        let weak = Rc::downgrade(&capture);
        let result = Rc::new(Cell::new(None));
        let sink = result.clone();
        let callback = ClearBrowsingDataCompleted::create(move |outcome| {
            sink.set(Some(outcome.unwrap_err().code()));
            drop(capture);
        });
        let denied = HRESULT(0x80070005_u32 as i32);
        unsafe {
            (callback.vtable().Invoke)(callback.as_raw(), denied)
                .ok()
                .unwrap();
            (callback.vtable().Invoke)(callback.as_raw(), HRESULT(0))
                .ok()
                .unwrap();
        }
        assert_eq!(result.get(), Some(denied));
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn callback_capture_is_released_at_apartment_shutdown() {
        let apartment = init_sta().unwrap();
        let owner = thread::current().id();
        let drops = Arc::new(Mutex::new(Vec::new()));
        let capture = Capture {
            drops: drops.clone(),
            _local: Rc::new(()),
        };
        let callback = FocusChanged::create(move |_| capture.invoke());
        let unknown = callback.cast::<IUnknown>().unwrap();
        let reference = AgileReference::new(&unknown).unwrap();
        drop(unknown);
        drop(callback);
        assert!(drops.lock().unwrap().is_empty());
        drop(apartment);
        assert_eq!(*drops.lock().unwrap(), [owner]);
        thread::spawn(move || {
            let _apartment = init_sta().unwrap();
            let result = reference.resolve();
            drop(result);
            drop(reference);
        })
        .join()
        .unwrap();
        assert_eq!(*drops.lock().unwrap(), [owner]);
    }

    #[test]
    fn callback_shutdown_disconnects_a_live_proxy() {
        let apartment = init_sta().unwrap();
        let owner = thread::current().id();
        let drops = Arc::new(Mutex::new(Vec::new()));
        let capture = Capture {
            drops: drops.clone(),
            _local: Rc::new(()),
        };
        let callback = FocusChanged::create(move |_| capture.invoke());
        let unknown = callback.cast::<IUnknown>().unwrap();
        let reference = AgileReference::new(&unknown).unwrap();
        drop(unknown);
        drop(callback);
        let (ready, receive_ready) = mpsc::channel();
        let (release, receive_release) = mpsc::channel();
        let worker = thread::spawn(move || {
            let _apartment = init_sta().unwrap();
            let callback = reference.resolve().unwrap();
            ready.send(()).unwrap();
            receive_release
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            drop(callback);
            drop(reference);
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            assert!(
                Instant::now() < deadline,
                "cross-apartment resolve timed out"
            );
            assert!(windows_window::pump());
            match receive_ready.try_recv() {
                Ok(()) => break,
                Err(mpsc::TryRecvError::Empty) => thread::yield_now(),
                Err(error) => panic!("{error}"),
            }
        }
        assert!(drops.lock().unwrap().is_empty());
        drop(apartment);
        assert_eq!(*drops.lock().unwrap(), [owner]);
        release.send(()).unwrap();
        worker.join().unwrap();
        assert_eq!(*drops.lock().unwrap(), [owner]);
    }
}
