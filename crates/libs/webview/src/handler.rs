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

implement_decl_sta! {
    impl EnvironmentCompleted as pub(crate) EnvironmentCompleted_Impl:
        [ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler]
}
pub(crate) struct EnvironmentCompleted(Cell<Option<Box<dyn FnOnce(Result<Environment>)>>>);

unsafe impl Send for EnvironmentCompleted {}
unsafe impl Sync for EnvironmentCompleted {}

impl EnvironmentCompleted {
    pub(crate) fn create<F: FnOnce(Result<Environment>) + 'static>(
        handler: F,
    ) -> ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler_Impl for EnvironmentCompleted_Impl {
    fn Invoke(&self, errorcode: HRESULT, result: Ref<ICoreWebView2Environment>) -> HRESULT {
        let outcome = errorcode
            .ok()
            .and_then(|()| Ok(Environment(result.ok()?.clone())));
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl ControllerCompleted as pub(crate) ControllerCompleted_Impl:
        [ICoreWebView2CreateCoreWebView2ControllerCompletedHandler]
}
pub(crate) struct ControllerCompleted(Cell<Option<Box<dyn FnOnce(Result<Controller>)>>>);

unsafe impl Send for ControllerCompleted {}
unsafe impl Sync for ControllerCompleted {}

impl ControllerCompleted {
    pub(crate) fn create<F: FnOnce(Result<Controller>) + 'static>(
        handler: F,
    ) -> ICoreWebView2CreateCoreWebView2ControllerCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2CreateCoreWebView2ControllerCompletedHandler_Impl for ControllerCompleted_Impl {
    fn Invoke(&self, errorcode: HRESULT, result: Ref<ICoreWebView2Controller>) -> HRESULT {
        let outcome = errorcode
            .ok()
            .and_then(|()| Ok(Controller(result.ok()?.clone())));
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl ExecuteScriptCompleted as pub(crate) ExecuteScriptCompleted_Impl:
        [ICoreWebView2ExecuteScriptCompletedHandler]
}
pub(crate) struct ExecuteScriptCompleted(Cell<Option<Box<dyn FnOnce(Result<String>)>>>);

unsafe impl Send for ExecuteScriptCompleted {}
unsafe impl Sync for ExecuteScriptCompleted {}

impl ExecuteScriptCompleted {
    pub(crate) fn create<F: FnOnce(Result<String>) + 'static>(
        handler: F,
    ) -> ICoreWebView2ExecuteScriptCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2ExecuteScriptCompletedHandler_Impl for ExecuteScriptCompleted_Impl {
    fn Invoke(&self, errorcode: HRESULT, result: &PCWSTR) -> HRESULT {
        let outcome = errorcode
            .ok()
            .map(|()| unsafe { result.to_string().unwrap_or_default() });
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl AddScriptCompleted as pub(crate) AddScriptCompleted_Impl:
        [ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler]
}
pub(crate) struct AddScriptCompleted(Cell<Option<Box<dyn FnOnce(Result<String>)>>>);

unsafe impl Send for AddScriptCompleted {}
unsafe impl Sync for AddScriptCompleted {}

impl AddScriptCompleted {
    pub(crate) fn create<F: FnOnce(Result<String>) + 'static>(
        handler: F,
    ) -> ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler_Impl
    for AddScriptCompleted_Impl
{
    fn Invoke(&self, errorcode: HRESULT, id: &PCWSTR) -> HRESULT {
        let outcome = errorcode
            .ok()
            .map(|()| unsafe { id.to_string().unwrap_or_default() });
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl GetCookiesCompleted as pub(crate) GetCookiesCompleted_Impl:
        [ICoreWebView2GetCookiesCompletedHandler]
}
pub(crate) struct GetCookiesCompleted(Cell<Option<Box<dyn FnOnce(Result<Vec<Cookie>>)>>>);

unsafe impl Send for GetCookiesCompleted {}
unsafe impl Sync for GetCookiesCompleted {}

impl GetCookiesCompleted {
    pub(crate) fn create<F: FnOnce(Result<Vec<Cookie>>) + 'static>(
        handler: F,
    ) -> ICoreWebView2GetCookiesCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2GetCookiesCompletedHandler_Impl for GetCookiesCompleted_Impl {
    fn Invoke(&self, errorcode: HRESULT, result: Ref<ICoreWebView2CookieList>) -> HRESULT {
        let outcome = errorcode.ok().and_then(|()| cookie::collect(result.ok()?));
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl ClearBrowsingDataCompleted as pub(crate) ClearBrowsingDataCompleted_Impl:
        [ICoreWebView2ClearBrowsingDataCompletedHandler]
}
pub(crate) struct ClearBrowsingDataCompleted(Cell<Option<Box<dyn FnOnce(Result<()>)>>>);

unsafe impl Send for ClearBrowsingDataCompleted {}
unsafe impl Sync for ClearBrowsingDataCompleted {}

impl ClearBrowsingDataCompleted {
    pub(crate) fn create<F: FnOnce(Result<()>) + 'static>(
        handler: F,
    ) -> ICoreWebView2ClearBrowsingDataCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2ClearBrowsingDataCompletedHandler_Impl for ClearBrowsingDataCompleted_Impl {
    fn Invoke(&self, errorcode: HRESULT) -> HRESULT {
        if let Some(handler) = self.0.take() {
            handler(errorcode.ok());
        }
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl CallDevToolsProtocolMethodCompleted as pub(crate) CallDevToolsProtocolMethodCompleted_Impl:
        [ICoreWebView2CallDevToolsProtocolMethodCompletedHandler]
}
pub(crate) struct CallDevToolsProtocolMethodCompleted(
    Cell<Option<Box<dyn FnOnce(Result<String>)>>>,
);

unsafe impl Send for CallDevToolsProtocolMethodCompleted {}
unsafe impl Sync for CallDevToolsProtocolMethodCompleted {}

impl CallDevToolsProtocolMethodCompleted {
    pub(crate) fn create<F: FnOnce(Result<String>) + 'static>(
        handler: F,
    ) -> ICoreWebView2CallDevToolsProtocolMethodCompletedHandler {
        Self(Cell::new(Some(Box::new(handler)))).into()
    }
}

impl ICoreWebView2CallDevToolsProtocolMethodCompletedHandler_Impl
    for CallDevToolsProtocolMethodCompleted_Impl
{
    fn Invoke(&self, errorcode: HRESULT, result: &PCWSTR) -> HRESULT {
        let outcome = errorcode
            .ok()
            .map(|()| unsafe { result.to_string().unwrap_or_default() });
        if let Some(handler) = self.0.take() {
            handler(outcome);
        }
        HRESULT(0)
    }
}

/// Defines adapters from WebView2 event COM interfaces to Rust closures.
macro_rules! event_handler {
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, $args:ident => $wrapper:ident) => {
        event_handler!($name / $impl, $handler / $handler_trait, ICoreWebView2, $args => $wrapper);
    };
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, $sender:ident, $args:ident => $wrapper:ident) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(RefCell<Box<dyn FnMut($wrapper)>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnMut($wrapper) + 'static>(handler: F) -> $handler {
                Self(RefCell::new(Box::new(handler))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, _sender: Ref<$sender>, args: Ref<$args>) -> HRESULT {
                args.ok().map(|args| {
                    let args = $wrapper(args.clone());
                    (*self.0.borrow_mut())(args);
                }).into()
            }
        }
    };
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, sender $sender:ident => $wrapper:ident) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(RefCell<Box<dyn FnMut($wrapper)>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnMut($wrapper) + 'static>(handler: F) -> $handler {
                Self(RefCell::new(Box::new(handler))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, sender: Ref<$sender>, _args: Ref<IUnknown>) -> HRESULT {
                sender.ok().map(|sender| {
                    let value = $wrapper(sender.clone());
                    (*self.0.borrow_mut())(value);
                }).into()
            }
        }
    };
}

event_handler!(NavigationCompleted / NavigationCompleted_Impl, ICoreWebView2NavigationCompletedEventHandler / ICoreWebView2NavigationCompletedEventHandler_Impl, ICoreWebView2NavigationCompletedEventArgs => NavigationCompletedArgs);
event_handler!(NavigationStarting / NavigationStarting_Impl, ICoreWebView2NavigationStartingEventHandler / ICoreWebView2NavigationStartingEventHandler_Impl, ICoreWebView2NavigationStartingEventArgs => NavigationStartingArgs);
event_handler!(WebMessageReceived / WebMessageReceived_Impl, ICoreWebView2WebMessageReceivedEventHandler / ICoreWebView2WebMessageReceivedEventHandler_Impl, ICoreWebView2WebMessageReceivedEventArgs => WebMessageReceivedArgs);
event_handler!(ContentLoading / ContentLoading_Impl, ICoreWebView2ContentLoadingEventHandler / ICoreWebView2ContentLoadingEventHandler_Impl, ICoreWebView2ContentLoadingEventArgs => ContentLoadingArgs);
event_handler!(NewWindowRequested / NewWindowRequested_Impl, ICoreWebView2NewWindowRequestedEventHandler / ICoreWebView2NewWindowRequestedEventHandler_Impl, ICoreWebView2NewWindowRequestedEventArgs => NewWindowRequestedArgs);
event_handler!(PermissionRequested / PermissionRequested_Impl, ICoreWebView2PermissionRequestedEventHandler / ICoreWebView2PermissionRequestedEventHandler_Impl, ICoreWebView2PermissionRequestedEventArgs => PermissionRequestedArgs);
event_handler!(DownloadStarting / DownloadStarting_Impl, ICoreWebView2DownloadStartingEventHandler / ICoreWebView2DownloadStartingEventHandler_Impl, ICoreWebView2DownloadStartingEventArgs => DownloadStartingArgs);
event_handler!(DownloadStateChanged / DownloadStateChanged_Impl, ICoreWebView2StateChangedEventHandler / ICoreWebView2StateChangedEventHandler_Impl, sender ICoreWebView2DownloadOperation => DownloadOperation);
event_handler!(BytesReceivedChanged / BytesReceivedChanged_Impl, ICoreWebView2BytesReceivedChangedEventHandler / ICoreWebView2BytesReceivedChangedEventHandler_Impl, sender ICoreWebView2DownloadOperation => DownloadOperation);
event_handler!(ProcessFailed / ProcessFailed_Impl, ICoreWebView2ProcessFailedEventHandler / ICoreWebView2ProcessFailedEventHandler_Impl, ICoreWebView2ProcessFailedEventArgs => ProcessFailedArgs);
event_handler!(DevToolsProtocolEventReceived / DevToolsProtocolEventReceived_Impl, ICoreWebView2DevToolsProtocolEventReceivedEventHandler / ICoreWebView2DevToolsProtocolEventReceivedEventHandler_Impl, ICoreWebView2DevToolsProtocolEventReceivedEventArgs => DevToolsProtocolEventReceivedArgs);
event_handler!(MoveFocusRequested / MoveFocusRequested_Impl, ICoreWebView2MoveFocusRequestedEventHandler / ICoreWebView2MoveFocusRequestedEventHandler_Impl, ICoreWebView2Controller, ICoreWebView2MoveFocusRequestedEventArgs => MoveFocusRequestedArgs);
event_handler!(AcceleratorKeyPressed / AcceleratorKeyPressed_Impl, ICoreWebView2AcceleratorKeyPressedEventHandler / ICoreWebView2AcceleratorKeyPressedEventHandler_Impl, ICoreWebView2Controller, ICoreWebView2AcceleratorKeyPressedEventArgs => AcceleratorKeyPressedArgs);

implement_decl_sta! {
    impl FocusChanged as pub(crate) FocusChanged_Impl: [ICoreWebView2FocusChangedEventHandler]
}
pub(crate) struct FocusChanged(RefCell<Box<dyn FnMut()>>);

unsafe impl Send for FocusChanged {}
unsafe impl Sync for FocusChanged {}

impl FocusChanged {
    pub(crate) fn create<F: FnMut() + 'static>(
        handler: F,
    ) -> ICoreWebView2FocusChangedEventHandler {
        Self(RefCell::new(Box::new(handler))).into()
    }
}

impl ICoreWebView2FocusChangedEventHandler_Impl for FocusChanged_Impl {
    fn Invoke(&self, _sender: Ref<ICoreWebView2Controller>, _args: Ref<IUnknown>) -> HRESULT {
        (*self.0.borrow_mut())();
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl DocumentTitleChanged as pub(crate) DocumentTitleChanged_Impl:
        [ICoreWebView2DocumentTitleChangedEventHandler]
}
pub(crate) struct DocumentTitleChanged(RefCell<Box<dyn FnMut(String)>>);

unsafe impl Send for DocumentTitleChanged {}
unsafe impl Sync for DocumentTitleChanged {}

impl DocumentTitleChanged {
    pub(crate) fn create<F: FnMut(String) + 'static>(
        handler: F,
    ) -> ICoreWebView2DocumentTitleChangedEventHandler {
        Self(RefCell::new(Box::new(handler))).into()
    }
}

impl ICoreWebView2DocumentTitleChangedEventHandler_Impl for DocumentTitleChanged_Impl {
    fn Invoke(&self, sender: Ref<ICoreWebView2>, _args: Ref<IUnknown>) -> HRESULT {
        let title =
            unsafe { string::take_result(sender.ok().and_then(|sender| sender.DocumentTitle())) };
        (*self.0.borrow_mut())(title);
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl ContainsFullScreenElementChanged as pub(crate) ContainsFullScreenElementChanged_Impl:
        [ICoreWebView2ContainsFullScreenElementChangedEventHandler]
}
pub(crate) struct ContainsFullScreenElementChanged(RefCell<Box<dyn FnMut(bool)>>);

unsafe impl Send for ContainsFullScreenElementChanged {}
unsafe impl Sync for ContainsFullScreenElementChanged {}

impl ContainsFullScreenElementChanged {
    pub(crate) fn create<F: FnMut(bool) + 'static>(
        handler: F,
    ) -> ICoreWebView2ContainsFullScreenElementChangedEventHandler {
        Self(RefCell::new(Box::new(handler))).into()
    }
}

impl ICoreWebView2ContainsFullScreenElementChangedEventHandler_Impl
    for ContainsFullScreenElementChanged_Impl
{
    fn Invoke(&self, sender: Ref<ICoreWebView2>, _args: Ref<IUnknown>) -> HRESULT {
        let contains = sender
            .ok()
            .and_then(|sender| unsafe { sender.ContainsFullScreenElement() })
            .is_ok_and(|value| value.as_bool());
        (*self.0.borrow_mut())(contains);
        HRESULT(0)
    }
}

implement_decl_sta! {
    impl WindowCloseRequested as pub(crate) WindowCloseRequested_Impl:
        [ICoreWebView2WindowCloseRequestedEventHandler]
}
pub(crate) struct WindowCloseRequested(RefCell<Box<dyn FnMut()>>);

unsafe impl Send for WindowCloseRequested {}
unsafe impl Sync for WindowCloseRequested {}

impl WindowCloseRequested {
    pub(crate) fn create<F: FnMut() + 'static>(
        handler: F,
    ) -> ICoreWebView2WindowCloseRequestedEventHandler {
        Self(RefCell::new(Box::new(handler))).into()
    }
}

impl ICoreWebView2WindowCloseRequestedEventHandler_Impl for WindowCloseRequested_Impl {
    fn Invoke(&self, _sender: Ref<ICoreWebView2>, _args: Ref<IUnknown>) -> HRESULT {
        (*self.0.borrow_mut())();
        HRESULT(0)
    }
}

/// Defines a subscription method that returns an RAII removal guard.
macro_rules! subscription {
    (
        $(#[$doc:meta])*
        $method:ident($arg:ty) => $handler:ident, $add:ident / $remove:ident
    ) => {
        $(#[$doc])*
        pub fn $method<F: FnMut($arg) + 'static>(&self, handler: F) -> Result<EventRegistration> {
            let handler = crate::handler::$handler::create(handler);
            let mut token = Default::default();
            unsafe { self.0.$add(&handler, &mut token).ok()? };
            let source = self.0.clone();
            Ok(EventRegistration::new(move || {
                let _ = unsafe { source.$remove(token) };
            }))
        }
    };
}

pub(crate) use subscription;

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
            FocusChanged::create(|| {}).cast().unwrap(),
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
            FocusChanged::create(move || capture.invoke())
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
    fn callback_capture_is_released_at_apartment_shutdown() {
        let apartment = init_sta().unwrap();
        let owner = thread::current().id();
        let drops = Arc::new(Mutex::new(Vec::new()));
        let capture = Capture {
            drops: drops.clone(),
            _local: Rc::new(()),
        };
        let callback = FocusChanged::create(move || capture.invoke());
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
        let callback = FocusChanged::create(move || capture.invoke());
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
