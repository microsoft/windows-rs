use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;

use windows_webview::{
    HostResourceAccessKind, NavigationRequest, WebResourceResponse, WebViewHost,
};
use windows_window::Window;

use super::callback_lifetime::{Capture, Trace};
use crate::harness::Harness;

pub fn web_resource_served_from_memory(harness: &Harness) {
    let webview = harness.webview();
    let request: Rc<RefCell<Option<(String, String)>>> = Rc::new(RefCell::new(None));
    let sink = request.clone();

    let Ok(registration) =
        webview.on_web_resource_requested("https://selftest.example/*", move |request| {
            // Capture only the first intercepted request: the browser fires
            // follow-up requests (e.g. a favicon) that also match the `/*`
            // filter, and a last-wins sink would race them against the assertion.
            sink.borrow_mut()
                .get_or_insert_with(|| (request.uri(), request.method()));
            Some(
                WebResourceResponse::new(
                    "<!DOCTYPE html><html><head><title>FromMemory</title></head>\
                     <body>served from rust</body></html>",
                )
                .content_type("text/html"),
            )
        })
    else {
        harness.check("Protocol_Subscribe", false);
        return;
    };

    let ok = harness.navigate_uri("https://selftest.example/index.html");
    harness.check("Protocol_NavSuccess", ok);

    let titled = harness.wait(|| harness.webview().document_title() == "FromMemory");
    harness.check("Protocol_Title", titled);

    let request = request.borrow();
    harness.check(
        "Protocol_RequestUri",
        matches!(request.as_ref(), Some((uri, _)) if uri == "https://selftest.example/index.html"),
    );
    harness.check(
        "Protocol_RequestMethod",
        matches!(request.as_ref(), Some((_, method)) if method == "GET"),
    );

    drop(registration);
}

pub fn deferred_resource_response(harness: &Harness) {
    for (complete_explicitly, remove_early) in [(true, false), (false, false), (true, true)] {
        let pending = Rc::new(RefCell::new(None));
        let sink = pending.clone();
        let mut registration = Some(
            harness
                .webview()
                .on_web_resource_requested_with_args("https://deferred.example/*", move |args| {
                    let request = args.request().unwrap();
                    if request.uri() == "https://deferred.example/response" {
                        let deferral = args.defer().unwrap();
                        assert!(sink.borrow_mut().replace((args, deferral)).is_none());
                    } else {
                        args.set_response(
                            WebResourceResponse::new("<!DOCTYPE html><title>Deferred</title>")
                                .content_type("text/html"),
                        )
                        .unwrap();
                    }
                })
                .unwrap(),
        );
        assert!(harness.navigate_uri("https://deferred.example/index.html"));

        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let message = harness
            .webview()
            .on_web_message_received(move |args| {
                *sink.borrow_mut() = Some(args.try_web_message_as_string().unwrap());
            })
            .unwrap();
        assert!(
            harness
                .execute_script(
                    "void fetch('/response', { cache: 'no-store' }).then(async response => {
                        chrome.webview.postMessage(
                            response.status + ':' + response.headers.get('X-Worker') +
                            ':' + await response.text());
                    }).catch(() => chrome.webview.postMessage('fetch rejected'));",
                )
                .unwrap()
                .is_ok()
        );
        assert!(harness.wait(|| pending.borrow().is_some()));
        let (args, deferral) = pending.borrow_mut().take().unwrap();
        assert!(result.borrow().is_none());
        assert_eq!(args.request().unwrap().method(), "GET");

        if remove_early {
            drop(registration.take());
            assert_eq!(Rc::strong_count(&pending), 1);
        }
        let (send, receive) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            send.send(
                WebResourceResponse::new("worker response")
                    .status(201, "Created")
                    .content_type("text/plain")
                    .header("Cache-Control", "no-store")
                    .header("X-Worker", "yes"),
            )
            .unwrap();
        });
        let mut response = None;
        assert!(harness.wait(|| match receive.try_recv() {
            Ok(value) => {
                response = Some(value);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(error) => panic!("{error}"),
        }));
        worker.join().unwrap();

        args.set_response(response.unwrap()).unwrap();
        if complete_explicitly {
            deferral.complete().unwrap();
        } else {
            drop(deferral);
        }
        assert!(harness.wait(|| result.borrow().is_some()));
        // Removal can interrupt delivery, but does not promise to cancel the request.
        if remove_early && result.borrow().as_deref() == Some("fetch rejected") {
            println!("# Deferred request interrupted after registration removal");
        } else {
            assert_eq!(result.borrow().as_deref(), Some("201:yes:worker response"));
        }
        drop(registration);
        assert_eq!(Rc::strong_count(&pending), 1);
        drop(message);
    }
}

pub fn close_with_deferred_resource(harness: &Harness) {
    let trace = Trace::default();
    let capture = Capture::new("deferred-close", &trace);
    let window = Window::new("WebView2 deferred resource shutdown")
        .quit_on_close(false)
        .create()
        .unwrap();
    let host = Harness::complete(|completed| {
        WebViewHost::builder().create_for_hwnd(window.hwnd(), completed)
    })
    .unwrap()
    .unwrap();
    let pending = Rc::new(RefCell::new(None));
    let sink = pending.clone();
    let calls = Rc::new(Cell::new(0));
    let called = calls.clone();
    host.retain(
        host.webview()
            .on_web_resource_requested_with_args("https://pending.example/page", move |args| {
                capture.record("invoke");
                called.set(called.get() + 1);
                let deferral = args.defer().unwrap();
                assert!(sink.borrow_mut().replace((args, deferral)).is_none());
            })
            .unwrap(),
    );
    host.webview()
        .navigate("https://pending.example/page")
        .unwrap();
    assert!(harness.wait(|| pending.borrow().is_some()));
    let (args, deferral) = pending.borrow_mut().take().unwrap();
    host.close().unwrap();
    drop(host);
    assert_eq!(calls.get(), 1);
    assert_eq!(Rc::strong_count(&pending), 1);
    trace.check(harness, "deferred-close", 1);
    // The application abandons its pending work on the STA during shutdown.
    drop(deferral);
    drop(args);
    drop(window);
}

pub fn virtual_host_serves_folder(harness: &Harness) {
    let folder = std::env::temp_dir().join("windows-webview-selftest-vhost");
    if std::fs::create_dir_all(&folder).is_err()
        || std::fs::write(
            folder.join("index.html"),
            "<!DOCTYPE html><html><head><title>VirtualHost</title></head></html>",
        )
        .is_err()
    {
        harness.check("VirtualHost_Setup", false);
        return;
    }

    let webview = harness.webview();
    if webview
        .set_virtual_host_name_to_folder_mapping(
            "vhost.example",
            &folder.to_string_lossy(),
            HostResourceAccessKind::Allow,
        )
        .is_err()
    {
        harness.check("VirtualHost_Map", false);
        return;
    }

    harness.check(
        "VirtualHost_Nav",
        harness.navigate_uri("https://vhost.example/index.html"),
    );
    harness.check(
        "VirtualHost_Title",
        harness.wait(|| harness.webview().document_title() == "VirtualHost"),
    );

    let _ = webview.clear_virtual_host_name_to_folder_mapping("vhost.example");
}

pub fn navigate_with_request_post(harness: &Harness) {
    let webview = harness.webview();
    let request: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let sink = request.clone();

    let Ok(registration) =
        webview.on_web_resource_requested("https://selftest.post/*", move |request| {
            *sink.borrow_mut() = Some(request.method());
            Some(
                WebResourceResponse::new(
                    "<!DOCTYPE html><html><head><title>Posted</title></head></html>",
                )
                .content_type("text/html"),
            )
        })
    else {
        harness.check("Post_Subscribe", false);
        return;
    };

    // Prevent this navigation from bleeding into the next fixture.
    let completed: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
    let sink = completed.clone();
    let Ok(nav_registration) =
        webview.on_navigation_completed(move |args| *sink.borrow_mut() = Some(args.is_success()))
    else {
        harness.check("Post_NavSubscribe", false);
        return;
    };

    let nav = NavigationRequest::new("https://selftest.post/submit")
        .method("POST")
        .header("Content-Type", "text/plain")
        .body(b"payload".to_vec());
    if webview.navigate_with_request(&nav).is_err() {
        harness.check("Post_Navigate", false);
        return;
    }

    let done = harness.wait(|| completed.borrow().is_some());
    harness.check(
        "Post_NavCompleted",
        done && completed.borrow().unwrap_or(false),
    );
    harness.check("Post_Method", request.borrow().as_deref() == Some("POST"));

    drop(nav_registration);
    drop(registration);
}
