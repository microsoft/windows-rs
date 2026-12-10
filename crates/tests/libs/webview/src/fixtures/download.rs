use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows_webview::{Deferral, DownloadOperation, DownloadState};

use crate::harness::Harness;

pub fn deferred_download_and_subscriptions(harness: &Harness) {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap()
        .join("target\\webview");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("projection-download-{}.bin", std::process::id()));
    assert!(!path.exists());
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let (release, receive) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return;
                    }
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
        let mut request = [0; 4096];
        assert!(stream.read(&mut request).unwrap() > 0);
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
              Content-Disposition: attachment; filename=\"projection.bin\"\r\n\
              Content-Length: 131072\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        stream.write_all(&vec![0; 65536]).unwrap();
        if receive.recv_timeout(Duration::from_secs(15)).is_ok() {
            stream.write_all(&vec![0; 65536]).unwrap();
        }
    });
    let pending: Rc<RefCell<Option<(DownloadOperation, Deferral)>>> = Rc::default();
    let sink = pending.clone();
    let destination = path.to_str().unwrap().to_string();
    let starting = harness
        .webview()
        .on_download_starting(move |args| {
            args.set_handled(true).unwrap();
            args.set_result_file_path(&destination).unwrap();
            assert!(args.is_handled().unwrap());
            assert!(!args.is_cancelled().unwrap());
            assert_eq!(args.result_file_path().unwrap(), destination);
            let deferral = args.defer().unwrap();
            *sink.borrow_mut() = Some((args.download_operation().unwrap(), deferral));
        })
        .unwrap();
    harness.check(
        "Download_Start",
        harness
            .webview()
            .navigate(&format!("http://{address}/download"))
            .is_ok(),
    );
    if !harness.wait(|| pending.borrow().is_some()) {
        harness.check("Download_Starting", false);
        drop(release);
        server.join().unwrap();
        return;
    }
    let (operation, deferral) = pending.borrow_mut().take().unwrap();
    harness.check(
        "Download_SubscribedBeforeBody",
        operation.bytes_received().unwrap() < 131072,
    );
    let state = Rc::new(Cell::new(None));
    let sink = state.clone();
    let states = operation
        .on_state_changed(move |operation| {
            sink.set(Some(operation.state().unwrap()));
        })
        .unwrap();
    let progress = Rc::new(Cell::new(0));
    let weak = Rc::downgrade(&progress);
    let bytes = operation
        .on_bytes_received_changed(move |operation| {
            progress.set(operation.bytes_received().unwrap());
        })
        .unwrap();
    deferral.complete().unwrap();
    release.send(()).unwrap();
    let complete = harness.wait(|| state.get() == Some(DownloadState::Completed));
    if !complete {
        eprintln!(
            "# Download state {:?}, reason {:?}, bytes {:?}, path {:?}",
            operation.state(),
            operation.interrupt_reason(),
            operation.bytes_received(),
            operation.result_file_path()
        );
    }
    harness.check("Download_StateNotification", complete);
    harness.check(
        "Download_ProgressNotification",
        weak.upgrade().is_some_and(|p| p.get() == 131072),
    );
    harness.check(
        "Download_ByteCount",
        operation.bytes_received() == Ok(131072),
    );
    harness.check(
        "Download_Content",
        std::fs::read(&path).is_ok_and(|bytes| bytes == vec![0; 131072]),
    );
    bytes.remove();
    harness.check("Download_SubscriptionReleased", weak.upgrade().is_none());
    drop(states);
    drop(starting);
    server.join().unwrap();
    if path.exists() {
        std::fs::remove_file(path).unwrap();
    }
}
