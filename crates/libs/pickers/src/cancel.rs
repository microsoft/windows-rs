use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Closes a picker from any thread, as if the user cancelled it.
///
/// Attach clones of a token to pickers with their `cancellation` methods. Cancelling before a
/// picker is shown returns the cancelled result without showing it; cancelling while it is shown
/// posts `WM_CLOSE` to the dialog. Cancellation does not wait for the dialog to close, and a
/// cancelled token stays cancelled.
#[derive(Clone, Debug, Default)]
pub struct PickerCancel(Arc<Mutex<CancelState>>);

#[derive(Debug, Default)]
struct CancelState {
    cancelled: bool,
    // The shown dialogs' windows, stored as addresses so the state is `Send`.
    windows: Vec<usize>,
}

impl PickerCancel {
    /// Creates a token that is not cancelled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancels every picker that uses this token.
    pub fn cancel(&self) {
        let mut state = self.0.lock().unwrap();
        state.cancelled = true;
        for window in &state.windows {
            close(*window);
        }
    }

    /// Returns whether `cancel` has been called.
    pub fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap().cancelled
    }

    // Shows the dialog unless already cancelled, closing it if the token is cancelled while shown.
    pub(crate) fn show(&self, dialog: &IFileDialog, owner: HWND) -> Option<HRESULT> {
        if self.is_cancelled() {
            return None;
        }
        let window = Arc::new(AtomicUsize::new(0));
        let events: IFileDialogEvents = Events {
            cancel: self.clone(),
            window: Arc::clone(&window),
        }
        .into();
        let mut cookie = 0;
        let result = unsafe { dialog.Advise(&events, &mut cookie) };
        if result.is_err() {
            return Some(result);
        }
        let result = unsafe { dialog.Show(Some(owner)) };
        let window = window.load(Ordering::Relaxed);
        self.0
            .lock()
            .unwrap()
            .windows
            .retain(|shown| *shown != window);
        _ = unsafe { dialog.Unadvise(cookie) };
        Some(result)
    }
}

// Posting under the lock means a token never posts to the window after `show` forgets it.
fn close(window: usize) {
    if window != 0 {
        _ = unsafe { PostMessageW(window as HWND, WM_CLOSE as u32, 0, 0) };
    }
}

struct Events {
    cancel: PickerCancel,
    // This dialog's window once recorded, written under the token's lock.
    window: Arc<AtomicUsize>,
}

implement_decl! {
    impl Events as Events_Impl: [IFileDialogEvents]
}

impl IFileDialogEvents_Impl for Events_Impl {
    fn OnFileOk(&self, _dialog: Ref<IFileDialog>) -> HRESULT {
        HRESULT(0)
    }

    fn OnFolderChanging(&self, _dialog: Ref<IFileDialog>, _folder: Ref<IShellItem>) -> HRESULT {
        HRESULT(0)
    }

    // The dialog reports its initial folder once its window exists, before it takes input.
    fn OnFolderChange(&self, dialog: Ref<IFileDialog>) -> HRESULT {
        let mut state = self.cancel.0.lock().unwrap();
        if self.window.load(Ordering::Relaxed) == 0 {
            let mut window = core::ptr::null_mut();
            if let Some(dialog) = dialog.as_ref()
                && let Ok(dialog) = dialog.cast::<IOleWindow>()
                && unsafe { dialog.GetWindow(&mut window) }.is_ok()
                && !window.is_null()
            {
                self.window.store(window as usize, Ordering::Relaxed);
                state.windows.push(window as usize);
                if state.cancelled {
                    close(window as usize);
                }
            }
        }
        HRESULT(0)
    }

    fn OnSelectionChange(&self, _dialog: Ref<IFileDialog>) -> HRESULT {
        HRESULT(0)
    }

    fn OnShareViolation(
        &self,
        _dialog: Ref<IFileDialog>,
        _item: Ref<IShellItem>,
        _response: *mut FDE_SHAREVIOLATION_RESPONSE,
    ) -> HRESULT {
        E_NOTIMPL
    }

    fn OnTypeChange(&self, _dialog: Ref<IFileDialog>) -> HRESULT {
        HRESULT(0)
    }

    fn OnOverwrite(
        &self,
        _dialog: Ref<IFileDialog>,
        _item: Ref<IShellItem>,
        _response: *mut FDE_OVERWRITE_RESPONSE,
    ) -> HRESULT {
        E_NOTIMPL
    }
}
