use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Read, Write};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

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

    webview
        .add_web_resource_requested_filter("https://selftest.example/*")
        .unwrap();
    let Ok(registration) = webview.on_web_resource_requested(move |request| {
        assert!(request.content().unwrap().is_empty());
        // Capture only the first intercepted request: the browser fires
        // follow-up requests (e.g. a favicon) that also match the `/*`
        // filter, and a last-wins sink would race them against the assertion.
        sink.borrow_mut()
            .get_or_insert_with(|| (request.uri().unwrap(), request.method().unwrap()));
        Some(
            WebResourceResponse::new(
                "<!DOCTYPE html><html><head><title>FromMemory</title></head>\
                     <body>served from rust</body></html>",
            )
            .content_type("text/html"),
        )
    }) else {
        harness.check("Protocol_Subscribe", false);
        return;
    };

    let ok = harness.navigate_uri("https://selftest.example/index.html");
    harness.check("Protocol_NavSuccess", ok);

    let titled = harness.wait(|| harness.webview().document_title().unwrap() == "FromMemory");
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
    webview
        .remove_web_resource_requested_filter("https://selftest.example/*")
        .unwrap();
}

pub fn deferred_resource_response(harness: &Harness) {
    for (complete_explicitly, remove_early) in [(true, false), (false, false), (true, true)] {
        let pending = Rc::new(RefCell::new(None));
        let sink = pending.clone();
        let filter = "https://deferred.example/*";
        harness
            .webview()
            .add_web_resource_requested_filter(filter)
            .unwrap();
        let mut registration = Some(
            harness
                .webview()
                .on_web_resource_requested_with_args(move |args| {
                    let request = args.request().unwrap();
                    if request.uri().unwrap() == "https://deferred.example/response" {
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
        assert_eq!(args.request().unwrap().method().unwrap(), "GET");

        if remove_early {
            drop(registration.take());
            harness
                .webview()
                .remove_web_resource_requested_filter(filter)
                .unwrap();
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
        if !remove_early {
            harness
                .webview()
                .remove_web_resource_requested_filter(filter)
                .unwrap();
        }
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
    host.webview()
        .add_web_resource_requested_filter("https://pending.example/page")
        .unwrap();
    host.retain(
        host.webview()
            .on_web_resource_requested_with_args(move |args| {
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
        harness.wait(|| harness.webview().document_title().unwrap() == "VirtualHost"),
    );

    let _ = webview.clear_virtual_host_name_to_folder_mapping("vhost.example");
}

pub fn navigate_with_request_post(harness: &Harness) {
    let payload: Vec<u8> = (0..8209).map(|i| (i % 251) as u8).collect();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let uri = format!("http://{}/submit", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "POST connection timed out");
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("POST /submit HTTP/1.1"));
        let mut length = None;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("Content-Length")
            {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        assert_eq!(length, Some(8209));
        let mut body = vec![0; length.unwrap()];
        reader.read_exact(&mut body).unwrap();
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 21\r\n\
              Connection: close\r\n\r\n<title>Posted</title>",
            )
            .unwrap();
        body
    });
    let webview = harness.webview();
    let request = Rc::new(RefCell::new(None));
    let sink = request.clone();

    webview.add_web_resource_requested_filter(&uri).unwrap();
    let registration = webview
        .on_web_resource_requested(move |request| {
            *sink.borrow_mut() = Some((
                request.method().unwrap(),
                request.content().unwrap(),
                request.content().unwrap(),
            ));
            None
        })
        .unwrap();

    // Prevent this navigation from bleeding into the next fixture.
    let completed: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
    let sink = completed.clone();
    let nav_registration = webview
        .on_navigation_completed(move |args| *sink.borrow_mut() = Some(args.is_success().unwrap()))
        .unwrap();

    let nav = NavigationRequest::new(&uri)
        .method("POST")
        .header("Content-Type", "application/octet-stream")
        .body(payload.clone());
    webview.navigate_with_request(&nav).unwrap();

    let done = harness.wait(|| completed.borrow().is_some());
    harness.check(
        "Post_NavCompleted",
        done && completed.borrow().unwrap_or(false),
    );
    let request = request.borrow();
    let (method, first, second) = request.as_ref().unwrap();
    harness.check("Post_Method", method == "POST");
    harness.check("Post_ReadBody", first == &payload);
    harness.check("Post_ReadBodyAgain", second == &payload);
    harness.check("Post_ForwardedBody", server.join().unwrap() == payload);

    drop(nav_registration);
    drop(registration);
    webview.remove_web_resource_requested_filter(&uri).unwrap();
}

// Filters and subscriptions are independent: every subscription receives every filtered request,
// filters added after subscribing apply, and removing a filter stops its interception.
pub fn filters_are_independent_of_subscriptions(harness: &Harness) {
    let webview = harness.webview();
    let observed: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = observed.clone();

    webview
        .add_web_resource_requested_filter("https://filter-a.example/*")
        .unwrap();
    let served = webview
        .on_web_resource_requested(|request| {
            let title = match request.uri().unwrap().as_str() {
                "https://filter-a.example/index.html" => "FilterA",
                "https://filter-b.example/index.html" => "FilterB",
                _ => return None,
            };
            Some(
                WebResourceResponse::new(format!(
                    "<!DOCTYPE html><html><head><title>{title}</title></head></html>"
                ))
                .content_type("text/html"),
            )
        })
        .unwrap();
    let observer = webview
        .on_web_resource_requested(move |request| {
            sink.borrow_mut().push(request.uri().unwrap());
            None
        })
        .unwrap();

    harness.check(
        "Protocol_Filter_FirstNavigation",
        harness.navigate_uri("https://filter-a.example/index.html")
            && harness.wait(|| harness.webview().document_title().unwrap() == "FilterA"),
    );
    harness.check(
        "Protocol_Filter_EverySubscriptionReceives",
        observed
            .borrow()
            .iter()
            .any(|uri| uri == "https://filter-a.example/index.html"),
    );

    webview
        .add_web_resource_requested_filter("https://filter-b.example/*")
        .unwrap();
    harness.check(
        "Protocol_Filter_AddedAfterSubscribing",
        harness.navigate_uri("https://filter-b.example/index.html")
            && harness.wait(|| harness.webview().document_title().unwrap() == "FilterB"),
    );

    webview
        .remove_web_resource_requested_filter("https://filter-a.example/*")
        .unwrap();
    observed.borrow_mut().clear();
    let _ = harness.navigate_uri("https://filter-a.example/index.html");
    harness.check(
        "Protocol_Filter_RemovedStopsInterception",
        !observed
            .borrow()
            .iter()
            .any(|uri| uri.starts_with("https://filter-a.example/")),
    );

    drop(observer);
    drop(served);
    webview
        .remove_web_resource_requested_filter("https://filter-b.example/*")
        .unwrap();
}
