use crate::harness::Harness;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
};
use windows_core::*;
use windows_webview::{Environment, EnvironmentOptions, WebResourceResponse};
use windows_window::Window;

#[derive(Clone, Default)]
pub(super) struct Trace(Arc<Mutex<Vec<(String, ThreadId)>>>);

impl Trace {
    fn contains(&self, event: &str) -> bool {
        self.0.lock().unwrap().iter().any(|entry| entry.0 == event)
    }

    pub(super) fn check(&self, harness: &Harness, name: &str, calls: usize) {
        let invoke = format!("{name}/invoke");
        let drop = format!("{name}/drop");
        harness.check(&drop, harness.wait(|| self.contains(&drop)));
        let events = self.0.lock().unwrap();
        harness.check(
            &invoke,
            events.iter().filter(|entry| entry.0 == invoke).count() == calls,
        );
        harness.check(
            &format!("{name}/released-once"),
            events.iter().filter(|entry| entry.0 == drop).count() == 1,
        );
        harness.check(
            &format!("{name}/owner-thread"),
            events
                .iter()
                .filter(|entry| entry.0 == invoke || entry.0 == drop)
                .all(|entry| entry.1 == thread::current().id()),
        );
    }
}

pub(super) struct Capture {
    name: &'static str,
    trace: Trace,
    _local: Rc<()>,
}

impl Capture {
    pub(super) fn new(name: &'static str, trace: &Trace) -> Self {
        Self {
            name,
            trace: trace.clone(),
            _local: Rc::new(()),
        }
    }

    pub(super) fn record(&self, phase: &str) {
        self.trace
            .0
            .lock()
            .unwrap()
            .push((format!("{}/{phase}", self.name), thread::current().id()));
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.record("drop");
    }
}

pub fn creation_outside_sta(_harness: &Harness) {
    const RPC_E_CHANGED_MODE: HRESULT = HRESULT(0x80010106_u32 as _);

    thread::spawn(|| {
        let owner = thread::current().id();
        for (init, expected) in [
            (false, imp::CO_E_NOTINITIALIZED),
            (true, RPC_E_CHANGED_MODE),
        ] {
            if init {
                unsafe { imp::CoInitializeEx(std::ptr::null_mut(), 0).ok().unwrap() };
            }
            for options in [None, Some(EnvironmentOptions::new())] {
                let trace = Trace::default();
                let invoked = Rc::new(RefCell::new(None));
                let sink = invoked.clone();
                let capture = Capture::new("environment", &trace);
                let completed = move |result: Result<Environment>| {
                    capture.record("invoke");
                    *sink.borrow_mut() = Some(result);
                };
                match options {
                    None => Environment::create(completed),
                    Some(options) => Environment::create_with_options(&options, completed),
                }
                .unwrap();
                assert_eq!(
                    invoked.borrow_mut().take().unwrap().err().unwrap().code(),
                    expected
                );
                assert_eq!(
                    *trace.0.lock().unwrap(),
                    [
                        ("environment/invoke".into(), owner),
                        ("environment/drop".into(), owner),
                    ]
                );
            }
            if init {
                unsafe { imp::CoUninitialize() };
            }
        }
    })
    .join()
    .unwrap();
}

pub fn creation_and_failure(harness: &Harness) {
    let trace = Trace::default();
    let capture = Capture::new("environment", &trace);
    let environment = Harness::complete(|completed| {
        Environment::create(move |result| {
            capture.record("invoke");
            completed(result);
        })
    })
    .unwrap()
    .unwrap();
    trace.check(harness, "environment", 1);

    let capture = Capture::new("failed-completion", &trace);
    let result = Harness::complete(|completed| {
        harness.webview().call_dev_tools_protocol_method(
            "WindowsWebViewFixture.NoSuchMethod",
            "{}",
            move |result| {
                capture.record("invoke");
                completed(result);
            },
        )
    });
    harness.check(
        "Lifetime_NativeCompletionFailed",
        matches!(result, Some(Err(_))),
    );
    trace.check(harness, "failed-completion", 1);

    let window = Window::new("WebView2 creation lifetime")
        .quit_on_close(false)
        .create()
        .unwrap();
    let capture = Capture::new("controller", &trace);
    let controller = Harness::complete(|completed| {
        environment.create_controller_for_hwnd(window.hwnd(), move |result| {
            capture.record("invoke");
            completed(result);
        })
    })
    .unwrap()
    .unwrap();
    trace.check(harness, "controller", 1);
    let webview = controller.webview().unwrap();
    let capture = Capture::new("close-event", &trace);
    let registration = webview
        .on_navigation_completed(move |_| capture.record("invoke"))
        .unwrap();
    harness.check(
        "Lifetime_EventRetained",
        !trace.contains("close-event/drop"),
    );
    controller.close().unwrap();
    // Keep the registration and WebView alive to observe Close's native release, not Rust cleanup.
    trace.check(harness, "close-event", 0);

    let capture = Capture::new("closed-script", &trace);
    let result = webview.execute_script("1", move |_| capture.record("invoke"));
    harness.check("Lifetime_ClosedScriptRejected", result.is_err());
    trace.check(harness, "closed-script", 0);

    let capture = Capture::new("closed-event", &trace);
    let result = webview.on_navigation_completed(move |_| capture.record("invoke"));
    harness.check("Lifetime_ClosedSubscriptionRejected", result.is_err());
    drop(result);
    trace.check(harness, "closed-event", 0);
    drop(registration);
    drop(webview);
    drop(controller);
    drop(window);
    drop(environment);

    let missing = std::env::temp_dir().join(format!(
        "windows-webview-missing-runtime-{}",
        std::process::id()
    ));
    assert!(!missing.exists());
    let options = EnvironmentOptions::new().browser_executable_folder(missing.to_str().unwrap());
    let capture = Capture::new("failed-environment", &trace);
    let result = Environment::create_with_options(&options, move |_| capture.record("invoke"));
    harness.check("Lifetime_MissingRuntimeRejected", result.is_err());
    trace.check(harness, "failed-environment", 0);

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--headless", "--filter", "Script_ExecuteReturnsValue"])
        .env("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &missing)
        .output()
        .unwrap();
    harness.check("Runner_BootstrapFailureExit", !output.status.success());
    harness.check(
        "Runner_BootstrapFailureDiagnostic",
        String::from_utf8_lossy(&output.stdout).contains("Bail out! WebView2 bootstrap failed:"),
    );
}

pub fn native_capture_lifetime(harness: &Harness) {
    let owner = thread::current().id();
    let trace = Trace::default();
    let capture = Capture::new("script", &trace);
    let result = Harness::complete(|completed| {
        harness.webview().execute_script("1 + 2", move |result| {
            capture.record("invoke");
            completed(result);
        })
    });
    harness.check(
        "Lifetime_ScriptResult",
        matches!(result, Some(Ok(value)) if value == "3"),
    );
    harness.check(
        "Lifetime_ScriptDrop",
        harness.wait(|| trace.contains("script/drop")),
    );

    let capture = Capture::new("navigation", &trace);
    let registration = harness
        .webview()
        .on_navigation_completed(move |_| {
            capture.record("invoke");
        })
        .unwrap();
    harness.check(
        "Lifetime_Navigation",
        harness.navigate_html("<!DOCTYPE html><title>lifetime</title>"),
    );
    harness.check(
        "Lifetime_NavigationDelivered",
        trace.contains("navigation/invoke"),
    );
    drop(registration);
    harness.check(
        "Lifetime_UnsubscribeDrop",
        harness.wait(|| trace.contains("navigation/drop")),
    );

    let capture = Capture::new("protocol", &trace);
    harness
        .webview()
        .add_web_resource_requested_filter("https://lifetime.example/*")
        .unwrap();
    let registration = harness
        .webview()
        .on_web_resource_requested(move |_| {
            capture.record("invoke");
            Some(
                WebResourceResponse::new("<!DOCTYPE html><title>lifetime</title>")
                    .content_type("text/html"),
            )
        })
        .unwrap();
    harness.check(
        "Lifetime_ProtocolNavigation",
        harness.navigate_uri("https://lifetime.example/"),
    );
    harness.check(
        "Lifetime_ProtocolDelivered",
        trace.contains("protocol/invoke"),
    );
    drop(registration);
    harness
        .webview()
        .remove_web_resource_requested_filter("https://lifetime.example/*")
        .unwrap();
    harness.check(
        "Lifetime_ProtocolDrop",
        harness.wait(|| trace.contains("protocol/drop")),
    );

    let window = Window::new("WebView2 pending completion lifetime")
        .size(320, 240)
        .quit_on_close(false)
        .create()
        .unwrap();
    let Some(Ok(controller)) = Harness::complete(|completed| {
        harness
            .environment()
            .create_controller_for_hwnd(window.hwnd(), completed)
    }) else {
        harness.check("Lifetime_ControllerCreated", false);
        return;
    };
    let webview = controller.webview().unwrap();
    let controller = Rc::new(controller);
    let retained_controller = controller.clone();
    let capture = Capture::new("pending-close", &trace);
    webview
        .execute_script("1 + 2", move |_| {
            let _retained_controller = retained_controller;
            capture.record("invoke");
        })
        .unwrap();
    harness.check(
        "Lifetime_ScriptPendingAtClose",
        !trace.contains("pending-close/invoke") && !trace.contains("pending-close/drop"),
    );
    controller.close().unwrap();
    drop(webview);
    harness.check(
        "Lifetime_PendingCloseDrop",
        harness.wait(|| trace.contains("pending-close/drop")),
    );
    harness.check(
        "Lifetime_RetainedControllerDrop",
        Rc::strong_count(&controller) == 1,
    );
    drop(controller);
    drop(window);

    let events = trace.0.lock().unwrap();
    for (event, thread) in events.iter() {
        println!("# {event}: {thread:?}, owner {owner:?}");
    }
    harness.check(
        "Lifetime_OwnerThread",
        events.iter().all(|entry| entry.1 == owner),
    );
}
