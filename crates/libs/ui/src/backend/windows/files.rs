//! System file dialogs. Each dialog runs on its own thread, a single-threaded apartment, so the
//! frame loop, tasks, and other windows keep running while it is open; a nested modal loop on the
//! UI thread would stall them all. The owner window is on the frame loop's thread; the dialog
//! disables it and enables it again when it closes.
//!
//! A dialog outlives a destroyed owner (it becomes unowned), so cancellation is explicit: each
//! request gets a `PickerCancel` token before its thread starts. The token skips a dialog
//! cancelled before it is shown and otherwise posts `WM_CLOSE` to the dialog window recorded at
//! its first `OnFolderChange`, which arrives before it takes input.

use super::*;
use bindings::*;
use std::path::PathBuf;
use windows_pickers::{OpenFilePicker, PickerCancel, SaveFilePicker};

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
    let cancel = PickerCancel::new();
    {
        let mut state = state.lock().unwrap();
        if state.cancelled {
            cancel.cancel();
        }
        let cancel = cancel.clone();
        state.close = Some(Box::new(move || cancel.cancel()));
    }
    let owner = owner as usize;
    let shared = Arc::clone(&state);
    std::thread::spawn(move || {
        let result = choose(dialog, owner as HWND, &cancel);
        FileState::complete(&shared, result);
        done();
    });
    Shown { state }
}

fn choose(dialog: FileDialog, owner: HWND, cancel: &PickerCancel) -> Result<Option<PathBuf>> {
    let _apartment = windows_core::init_sta()?;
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
        let mut picker = SaveFilePicker::new()
            .overwrite_prompt(true)
            .cancellation(cancel);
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
        let mut picker = OpenFilePicker::new().cancellation(cancel);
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
