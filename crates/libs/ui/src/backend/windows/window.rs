//! The top-level window and the frame loop.

use super::*;
use bindings::*;
use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use std::ptr::NonNull;
use std::sync::OnceLock;
use windows_core::{Error, PCWSTR};

/// `WM_SETICON` borrows both handles until replacement or window destruction.
pub(super) struct Icons {
    pub dpi: u32,
    pub small: HICON,
    pub large: HICON,
}

impl Icons {
    pub fn load(dpi: u32) -> Option<Self> {
        let path = std::env::current_exe().ok()?;
        let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let small = GetSystemMetricsForDpi(SM_CXSMICON, dpi) as u32;
            let large = GetSystemMetricsForDpi(SM_CXICON, dpi) as u32;
            let mut icons = Self {
                dpi,
                small: core::ptr::null_mut(),
                large: core::ptr::null_mut(),
            };
            // Shell index zero selects the first group, not resource ID 1. S_FALSE means
            // the executable has no icon. An inaccessible file also leaves the default alone.
            let result = SHDefExtractIconW(
                PCWSTR(path.as_ptr()),
                0,
                0,
                &mut icons.large,
                &mut icons.small,
                large | (small << 16),
            );
            (result == HRESULT(0) && !icons.large.is_null() && !icons.small.is_null())
                .then_some(icons)
        }
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        for icon in [self.small, self.large] {
            if !icon.is_null() {
                unsafe { DestroyIcon(icon).ok().unwrap() };
            }
        }
    }
}

/// Receives a window's messages, including those that arrive while it is already handling one.
/// Returns `None` for default processing.
pub(super) trait Handler {
    fn message(&self, hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize>;
}

struct State {
    handler: Rc<dyn Handler>,
    /// The window procedure owns a reference from `WM_NCCREATE` until `WM_NCDESTROY`.
    attached: Cell<bool>,
}

/// Creates a hidden top-level window with the given styles, whose messages, from `WM_NCCREATE`
/// on, go to `handler`.
pub(super) fn create(
    title: &str,
    style: u32,
    ex_style: u32,
    owner: HWND,
    handler: Rc<dyn Handler>,
) -> Result<NonNull<HWND__>> {
    let state = Rc::new(State {
        handler,
        attached: Cell::new(false),
    });
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        // Fails when the manifest or an earlier call already chose the awareness.
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = class();
        let raw = Rc::into_raw(Rc::clone(&state));
        let hwnd = CreateWindowExW(
            ex_style,
            class,
            PCWSTR(title.as_ptr()),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            owner,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            raw.cast_mut().cast(),
        );
        let Some(hwnd) = NonNull::new(hwnd) else {
            let error = Error::from_thread();
            // `WM_NCDESTROY` released the reference if `WM_NCCREATE` took it.
            if !state.attached.get() {
                drop(Rc::from_raw(raw));
            }
            return Err(error);
        };
        Ok(hwnd)
    }
}

/// Creates a message-only window, which receives posted messages and timers and has default
/// processing for everything else.
pub(super) fn create_message_only() -> Result<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class(),
            PCWSTR::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err(Error::from_thread());
        }
        Ok(hwnd)
    }
}

/// Runs the message loop until `WM_QUIT` or until `render` returns [`Next::Exit`], calling
/// `render` whenever no messages are pending, with whether `timer` was signaled since the last
/// call. The wait also returns for messages sent from other threads, which it handles
/// internally, so their effects are drawn. It waits with `MsgWaitForMultipleObjectsEx` rather
/// than `GetMessageW`, which handles such messages (the theme's `WM_SETTINGCHANGE`
/// "ImmersiveColorSet") without returning, so they would not be drawn until the next input.
pub(super) fn run(timer: HANDLE, mut render: impl FnMut(bool) -> Next) {
    unsafe {
        let mut message = MSG::default();
        let mut fired = false;
        loop {
            while PeekMessageW(&mut message, core::ptr::null_mut(), 0, 0, PM_REMOVE as u32)
                .as_bool()
            {
                if message.message == WM_QUIT as u32 {
                    return;
                }
                _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let wait = match render(core::mem::take(&mut fired)) {
                Next::Frame => false,
                Next::Wait => true,
                Next::Exit => return,
            };
            if wait {
                match MsgWaitForMultipleObjectsEx(
                    1,
                    &timer,
                    u32::MAX,
                    QS_ALLINPUT as u32,
                    MWMO_INPUTAVAILABLE as u32,
                ) {
                    WAIT_FAILED => panic!("{:?}", Error::from_thread()),
                    result => fired = result == WAIT_OBJECT_0.0 as u32,
                }
            }
        }
    }
}

fn class() -> PCWSTR {
    static CLASS: OnceLock<Vec<u16>> = OnceLock::new();
    let name = CLASS.get_or_init(|| unsafe {
        let name: Vec<u16> = "windows-ui.Window\0".encode_utf16().collect();
        let class = WNDCLASSW {
            style: (CS_HREDRAW | CS_VREDRAW) as u32,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(core::ptr::null_mut(), IDC_ARROW),
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0, "{}", Error::from_thread());
        name
    });
    PCWSTR(name.as_ptr())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE as u32 {
            let create = &*(lparam as *const CREATESTRUCTW);
            let state = create.lpCreateParams as *const State;
            if !state.is_null() {
                (*state).attached.set(true);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as _);
            }
        }

        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        let mut result = None;
        if !state.is_null() {
            // Holds the state in case the handler destroys the window.
            Rc::increment_strong_count(state);
            let state = Rc::from_raw(state);
            // A panic here unwinds to this `extern "system"` boundary and aborts, rather than
            // crossing the system frames that called the window procedure.
            result = state.handler.message(hwnd, message, wparam, lparam);
        }

        if message == WM_NCDESTROY as u32 && !state.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(state));
        }

        result.unwrap_or_else(|| DefWindowProcW(hwnd, message, wparam, lparam))
    }
}
