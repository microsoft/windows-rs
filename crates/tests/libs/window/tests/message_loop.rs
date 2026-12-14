//! The non-blocking message loop helpers observe quit messages.

use std::cell::Cell;
use std::rc::Rc;
use windows_window::{Window, pump, quit, run_with};

#[test]
fn pump_returns_false_after_quit() {
    assert!(pump());
    quit();
    assert!(!pump());
}

#[test]
fn run_with_stops_when_render_quits() {
    let count = Rc::new(Cell::new(0));
    let calls = count.clone();
    let result = run_with(move || {
        calls.set(calls.get() + 1);
        quit();
        Ok(true)
    });
    assert!(result.is_ok());
    assert_eq!(count.get(), 1);
}

windows_link::link!("user32.dll" "system" fn SendMessageW(hwnd: *mut core::ffi::c_void, msg: u32, wparam: usize, lparam: isize) -> isize);
windows_link::link!("user32.dll" "system" fn PostMessageW(hwnd: *mut core::ffi::c_void, msg: u32, wparam: usize, lparam: isize) -> i32);

// A message sent from another thread is handled inside the wait without a posted
// message, so the loop must still render afterwards rather than keep blocking.
#[test]
fn run_with_renders_after_a_sent_message() {
    const WM_NULL: u32 = 0;
    const WM_APP: u32 = 0x8000;
    let window = Window::new("test").visible(false).create().unwrap();
    let hwnd = window.hwnd() as usize;
    let fallback = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let posted = fallback.clone();
    let (idle, waiting) = std::sync::mpsc::channel();
    let sender = std::thread::spawn(move || unsafe {
        waiting.recv().unwrap();
        SendMessageW(hwnd as _, WM_NULL, 0, 0);
        std::thread::sleep(std::time::Duration::from_secs(2));
        posted.store(true, std::sync::atomic::Ordering::SeqCst);
        PostMessageW(hwnd as _, WM_APP, 0, 0);
    });
    let mut calls = 0;
    let result = run_with(|| {
        calls += 1;
        if calls == 1 {
            idle.send(()).unwrap();
        } else {
            quit();
        }
        Ok(false)
    });
    assert!(result.is_ok());
    assert!(!fallback.load(std::sync::atomic::Ordering::SeqCst));
    drop(window);
    sender.join().unwrap();
}

#[test]
fn normal_close_posts_quit_by_default() {
    assert!(pump());
    let window = Window::new("test").create().unwrap();
    window.close();
    assert!(!pump());
}

#[test]
fn normal_close_can_leave_the_loop_running() {
    assert!(pump());
    let window = Window::new("test").quit_on_close(false).create().unwrap();
    window.close();
    assert!(pump());
}

#[test]
fn dropping_a_window_does_not_post_quit() {
    assert!(pump());
    let window = Window::new("test").create().unwrap();
    drop(window);
    assert!(pump());
}
