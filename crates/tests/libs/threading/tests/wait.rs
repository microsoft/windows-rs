#![cfg(windows)]

use std::os::windows::io::*;
use std::ptr::null;
use std::sync::mpsc::*;
use std::time::Duration;
use windows_sys::Win32::System::Threading::*;
use windows_threading::Wait;

const LIMIT: Duration = Duration::from_secs(5);

fn event() -> OwnedHandle {
    let handle = unsafe { CreateEventW(null(), 0, 0, null()) };
    assert!(!handle.is_null());
    unsafe { OwnedHandle::from_raw_handle(handle) }
}

fn signal(event: &OwnedHandle) {
    assert_ne!(unsafe { SetEvent(event.as_raw_handle()) }, 0);
}

fn wait(event: &OwnedHandle, callback: impl Fn() + Send + Sync + 'static) -> Wait {
    let handle = event.try_clone().unwrap();
    unsafe { Wait::from_raw_handle(handle.into_raw_handle(), callback) }
}

#[test]
fn rearm_and_cancel() {
    let event = event();
    let (send, recv) = channel();
    let mut wait = wait(&event, move || send.send(()).unwrap());
    wait.arm();
    signal(&event);
    recv.recv_timeout(LIMIT).unwrap();
    wait.arm();
    wait.cancel();
    signal(&event);
    assert!(wait.try_wait());
    assert!(!wait.try_wait());
    signal(&event);
    wait.arm();
    recv.recv_timeout(LIMIT).unwrap();
    drop(wait);
    assert_eq!(recv.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn rearm_while_callback_is_running() {
    let event = event();
    let (send, recv) = channel();
    let mut wait = wait(&event, move || {
        let (release, gate) = channel();
        send.send(release).unwrap();
        gate.recv_timeout(LIMIT).unwrap();
    });
    wait.arm();
    signal(&event);
    let first = recv.recv_timeout(LIMIT).unwrap();
    wait.arm();
    signal(&event);
    first.send(()).unwrap();
    recv.recv_timeout(LIMIT).unwrap().send(()).unwrap();
    wait.cancel();
    assert!(matches!(recv.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn cancel_drains_a_running_callback() {
    drains(false);
}

#[test]
fn drop_drains_a_running_callback() {
    drains(true);
}

fn drains(drop_wait: bool) {
    let event = event();
    let (entered, running) = channel();
    let (start, canceling) = channel();
    let (returned, canceled) = channel();
    let mut wait = wait(&event, move || {
        let (release, gate) = channel();
        entered.send(release).unwrap();
        gate.recv_timeout(LIMIT).unwrap();
    });
    wait.arm();
    signal(&event);
    let release = running.recv_timeout(LIMIT).unwrap();
    let observer = std::thread::spawn(move || {
        canceling.recv_timeout(LIMIT).unwrap();
        let early = canceled.recv_timeout(Duration::from_millis(50));
        release.send(()).unwrap();
        if early.is_err() {
            canceled.recv_timeout(LIMIT).unwrap();
        }
        early
    });
    start.send(()).unwrap();
    if drop_wait {
        drop(wait);
    } else {
        wait.cancel();
    }
    returned.send(()).unwrap();
    assert_eq!(observer.join().unwrap(), Err(RecvTimeoutError::Timeout));
}
