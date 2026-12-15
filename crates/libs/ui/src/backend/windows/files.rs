//! System file dialogs. Each dialog runs on its own thread, a single-threaded apartment, so the
//! frame loop, tasks, and other windows keep running while it is open. The owner window is on the
//! frame loop's thread; the dialog disables it and enables it again when it closes.

use super::*;
use bindings::*;
use std::path::PathBuf;
use windows_pickers::{OpenFilePicker, SaveFilePicker};

/// A dialog shown for a window.
pub(super) struct Shown {
    state: Arc<Mutex<FileState>>,
}

impl Shown {
    /// Whether the dialog has closed. The thread may still be exiting.
    pub fn finished(&self) -> bool {
        self.state.lock().unwrap().completed
    }

    /// Closes the dialog, which then completes as if the user cancelled.
    pub fn cancel(&self) {
        FileState::cancel(&self.state);
    }
}

/// Shows a dialog owned by `owner` and calls `done` on the dialog's thread after completing it.
pub(super) fn show(
    request: FileRequest,
    owner: HWND,
    done: impl FnOnce() + Send + 'static,
) -> Shown {
    let FileRequest { dialog, state } = request;
    let owner = owner as usize;
    let shared = Arc::clone(&state);
    std::thread::spawn(move || {
        let result = choose(dialog, owner as HWND, &shared);
        FileState::complete(&shared, result);
        done();
    });
    Shown { state }
}

thread_local! {
    /// The owner and request of the dialog this thread is showing, for the creation hook.
    static SHOWING: RefCell<Option<(HWND, Arc<Mutex<FileState>>)>> = const { RefCell::new(None) };
}

fn choose(
    dialog: FileDialog,
    owner: HWND,
    state: &Arc<Mutex<FileState>>,
) -> Result<Option<PathBuf>> {
    let _apartment = windows_core::init_sta()?;
    SHOWING.with(|showing| *showing.borrow_mut() = Some((owner, Arc::clone(state))));
    let hook = unsafe {
        SetWindowsHookExW(
            WH_CBT,
            Some(creating),
            core::ptr::null_mut(),
            GetCurrentThreadId(),
        )
    };
    let result = if hook.is_null() {
        Err(Error::from_thread())
    } else {
        let result = picker(dialog, owner);
        unsafe { UnhookWindowsHookEx(hook).ok().unwrap() };
        result
    };
    SHOWING.with(|showing| showing.borrow_mut().take());
    result
}

fn picker(dialog: FileDialog, owner: HWND) -> Result<Option<PathBuf>> {
    let FileDialog {
        save,
        title,
        filters,
        all_files,
        name,
        folder,
        owner: _,
    } = dialog;
    if save {
        let mut picker = SaveFilePicker::new().overwrite_prompt(true);
        if let Some(title) = title {
            picker = picker.title(title);
        }
        // The dialog changes the default extension to follow the selected type.
        if let Some(extension) = filters
            .first()
            .and_then(|(_, extensions)| extensions.first())
        {
            picker = picker.default_extension(extension.clone());
        }
        for (name, extensions) in filters {
            picker = picker.filter_extensions(name, extensions);
        }
        if all_files {
            picker = picker.filter_all();
        }
        if let Some(name) = name {
            picker = picker.suggested_name(name);
        }
        if let Some(folder) = folder {
            picker = picker.folder(folder);
        }
        picker.show_for_hwnd(owner.cast())
    } else {
        let mut picker = OpenFilePicker::new();
        if let Some(title) = title {
            picker = picker.title(title);
        }
        for (name, extensions) in filters {
            picker = picker.filter_extensions(name, extensions);
        }
        if all_files {
            picker = picker.filter_all();
        }
        if let Some(folder) = folder {
            picker = picker.folder(folder);
        }
        picker.show_for_hwnd(owner.cast())
    }
}

/// Finds the dialog as it is created: the first top-level window owned by the owner. Under the
/// request's lock, it either records how to close the dialog or, if the request was cancelled
/// first, prevents its creation, so a cancellation is never missed.
unsafe extern "system" fn creating(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND {
        let create = unsafe { &*(*(lparam as *const CBT_CREATEWNDW)).lpcs };
        let blocked = SHOWING.with(|showing| {
            let showing = showing.borrow();
            let (owner, state) = showing.as_ref()?;
            if create.style & WS_CHILD != 0 || create.hwndParent != *owner {
                return None;
            }
            let mut state = state.lock().unwrap();
            if state.cancelled {
                return Some(true);
            }
            if state.close.is_none() {
                let dialog = wparam;
                state.close = Some(Box::new(move || {
                    // Fails only if the dialog has closed.
                    _ = unsafe { PostMessageW(dialog as HWND, WM_CLOSE as u32, 0, 0) };
                }));
            }
            Some(false)
        });
        if blocked == Some(true) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam) }
}
