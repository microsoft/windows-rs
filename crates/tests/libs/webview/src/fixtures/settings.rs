use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::harness::Harness;

const SETS_TITLE: &str = "<!DOCTYPE html><html><head><title>original</title></head>\
     <body><script>document.title = 'changed';</script></body></html>";

pub fn disable_script_blocks_execution(harness: &Harness) {
    let Ok(settings) = harness.webview().settings() else {
        harness.check("Settings_Get", false);
        return;
    };

    if settings.set_script_enabled(false).is_err() {
        harness.check("Settings_Disable", false);
        return;
    }
    harness.navigate_html(SETS_TITLE);
    harness.check(
        "Settings_ScriptDisabled_TitleUnchanged",
        harness.webview().document_title().unwrap() == "original",
    );

    let _ = settings.set_script_enabled(true);
    harness.navigate_html(SETS_TITLE);
    let changed = harness.wait(|| harness.webview().document_title().unwrap() == "changed");
    harness.check("Settings_ScriptEnabled_TitleChanged", changed);
}

pub fn user_agent_round_trip(harness: &Harness) {
    let Ok(settings) = harness.webview().settings() else {
        harness.check("Settings_UserAgent_Get", false);
        return;
    };

    let original = settings.user_agent().unwrap_or_default();
    if settings.set_user_agent("Selftest/1.0").is_err() {
        harness.check("Settings_UserAgent_Set", false);
        return;
    }
    harness.check(
        "Settings_UserAgent_Getter",
        settings.user_agent().ok().as_deref() == Some("Selftest/1.0"),
    );

    harness.navigate_html("<!DOCTYPE html><html></html>");
    let seen = matches!(
        harness.execute_script("navigator.userAgent"),
        Some(Ok(value)) if value == "\"Selftest/1.0\""
    );
    harness.check("Settings_UserAgent_PageSees", seen);

    let _ = settings.set_user_agent(&original);
}

pub fn web_message_enabled_gates_ipc(harness: &Harness) {
    let Ok(settings) = harness.webview().settings() else {
        harness.check("Settings_WebMessage_Get", false);
        return;
    };

    let received: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let sink = received.clone();
    let Ok(registration) = harness.webview().on_web_message_received(move |args| {
        if let Ok(message) = args.try_web_message_as_string() {
            *sink.borrow_mut() = Some(message);
        }
    }) else {
        harness.check("Settings_WebMessage_Subscribe", false);
        return;
    };

    // The title signals that the page attempted the gated API call.
    const PAGE: &str = "<!DOCTYPE html><html><body><script>\
        try { window.chrome.webview.postMessage('hi'); } catch (e) {}\
        document.title = 'ran';\
        </script></body></html>";

    if settings.set_web_message_enabled(false).is_err() {
        harness.check("Settings_WebMessage_Disable", false);
        drop(registration);
        return;
    }
    *received.borrow_mut() = None;
    harness.navigate_html(PAGE);
    let ran = harness.wait(|| harness.webview().document_title().unwrap() == "ran");
    // Allow time for an erroneously delivered message to arrive.
    harness.pump_until(|| false, Duration::from_millis(500));
    harness.check(
        "Settings_WebMessage_DisabledNotReceived",
        ran && received.borrow().is_none(),
    );

    if settings.set_web_message_enabled(true).is_err() {
        harness.check("Settings_WebMessage_Enable", false);
        drop(registration);
        return;
    }
    *received.borrow_mut() = None;
    harness.navigate_html(PAGE);
    let got = harness.wait(|| received.borrow().is_some());
    harness.check(
        "Settings_WebMessage_EnabledReceived",
        got && received.borrow().as_deref() == Some("hi"),
    );

    drop(registration);
}

// ICoreWebView2Settings, declared by the consumer without the library's private bindings.
#[windows_core::interface("e562e4f0-d7fa-43ac-8d71-c05150499f00")]
unsafe trait NativeSettings: windows_core::IUnknown {
    unsafe fn get_is_script_enabled(&self, value: *mut windows_core::BOOL)
    -> windows_core::HRESULT;
    unsafe fn set_is_script_enabled(&self, value: windows_core::BOOL) -> windows_core::HRESULT;
}

#[windows_core::interface("02fbe237-6e32-43e9-8372-ec9ef1d691c1")]
unsafe trait MissingInterface: windows_core::IUnknown {}

pub fn caller_defined_interfaces(harness: &Harness) {
    let settings = harness.webview().settings().unwrap();
    let borrowed = settings.as_interface::<NativeSettings>();
    unsafe { borrowed.set_is_script_enabled(false.into()).unwrap() };
    harness.check(
        "Settings_Interop_BorrowedWrite",
        !settings.is_script_enabled().unwrap(),
    );

    let missing = settings.to_interface::<MissingInterface>();
    harness.check(
        "Settings_Interop_MissingInterface",
        missing.err().map(|error| error.code())
            == Some(windows_core::HRESULT(0x80004002_u32 as i32)),
    );

    let identity = settings.to_interface::<windows_core::IUnknown>().unwrap();
    drop(settings);
    let owned = windows_core::Interface::cast::<NativeSettings>(&identity).unwrap();
    drop(identity);
    unsafe { owned.set_is_script_enabled(true.into()).unwrap() };
    let mut enabled = windows_core::BOOL::default();
    unsafe { owned.get_is_script_enabled(&mut enabled).unwrap() };
    harness.check("Settings_Interop_OwnedQuery", enabled.as_bool());
}
