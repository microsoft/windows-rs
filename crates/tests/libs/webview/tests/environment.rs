use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
};
use windows_core::*;
use windows_webview::*;

#[test]
fn creation_outside_sta_completes_on_caller() {
    const RPC_E_CHANGED_MODE: HRESULT = HRESULT(0x80010106_u32 as _);

    struct Capture {
        drops: Arc<Mutex<Vec<ThreadId>>>,
        _local: Rc<()>,
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.drops.lock().unwrap().push(thread::current().id());
        }
    }

    thread::spawn(|| {
        let owner = thread::current().id();
        let drops = Arc::new(Mutex::new(Vec::new()));
        for (init, expected) in [
            (false, imp::CO_E_NOTINITIALIZED),
            (true, RPC_E_CHANGED_MODE),
        ] {
            if init {
                unsafe { imp::CoInitializeEx(std::ptr::null_mut(), 0).ok().unwrap() };
            }
            for options in [None, Some(EnvironmentOptions::new())] {
                let invoked = Rc::new(RefCell::new(None));
                let sink = invoked.clone();
                let capture = Capture {
                    drops: drops.clone(),
                    _local: Rc::new(()),
                };
                let completed = move |result: Result<Environment>| {
                    let _capture = capture;
                    *sink.borrow_mut() = Some((thread::current().id(), result));
                };
                match options {
                    None => Environment::create(completed),
                    Some(options) => Environment::create_with_options(&options, completed),
                }
                .unwrap();
                let (thread, result) = invoked.borrow_mut().take().unwrap();
                assert_eq!(thread, owner);
                assert_eq!(result.err().unwrap().code(), expected);
            }
            if init {
                unsafe { imp::CoUninitialize() };
            }
        }
        assert_eq!(*drops.lock().unwrap(), [owner; 4]);
    })
    .join()
    .unwrap();
}
