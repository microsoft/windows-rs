use super::*;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as PollContext, Poll};

/// Describes a system dialog that chooses a file to open or a path to save to. Pass it to
/// [`Context::choose_file`].
#[derive(Clone, Debug)]
pub struct FileDialog {
    pub(crate) save: bool,
    pub(crate) title: Option<String>,
    pub(crate) filters: Vec<(String, Vec<String>)>,
    pub(crate) all_files: bool,
    pub(crate) name: Option<String>,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) owner: Option<Key>,
}

impl FileDialog {
    fn new(save: bool) -> Self {
        Self {
            save,
            title: None,
            filters: Vec::new(),
            all_files: false,
            name: None,
            folder: None,
            owner: None,
        }
    }

    /// A dialog that chooses an existing file.
    pub fn open() -> Self {
        Self::new(false)
    }

    /// A dialog that chooses a path to save to. It confirms before replacing an existing file.
    pub fn save() -> Self {
        Self::new(true)
    }

    /// Sets the dialog title. Without one, the system's title for opening or saving applies.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Adds a file type, such as `filter("Text", ["txt"])`, listed in the order added. The first
    /// is selected initially. When saving, a name entered without an extension gets the selected
    /// type's first extension.
    pub fn filter<I, S>(mut self, name: impl Into<String>, extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let extensions = extensions.into_iter().map(Into::into).collect();
        self.filters.push((name.into(), extensions));
        self
    }

    /// Adds a file type that matches every file, after the other types.
    pub fn all_files(mut self) -> Self {
        self.all_files = true;
        self
    }

    /// Sets the file name the save dialog starts with. An open dialog ignores it.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the folder the dialog starts in. Without one, the system chooses, usually the folder
    /// last used.
    pub fn folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folder = Some(folder.into());
        self
    }

    /// Makes the window with this [key](Window::key) the dialog's owner. Without one, the owner
    /// is the application's active window, or its first window when another application is
    /// active. A key that no declared window has is treated as no owner.
    pub fn owner(mut self, key: impl Into<Key>) -> Self {
        self.owner = Some(key.into());
        self
    }
}

/// The path a [`FileDialog`] chooses: `Ok(None)` when the user cancels, or an error if the
/// dialog cannot be shown.
///
/// Dropping the future closes the dialog if it is open. The dialog is also closed, and the
/// future completes with `Ok(None)`, when its owner window is removed or the application exits.
pub struct FileChoice {
    state: Arc<Mutex<FileState>>,
}

/// Shared between a [`FileChoice`] and the host showing its dialog.
#[derive(Default)]
pub(crate) struct FileState {
    result: Option<Result<Option<PathBuf>>>,
    waker: Option<Waker>,
    /// Set when the future is dropped or the host closes the dialog. The host does not show the
    /// dialog afterward, and a dialog that was shown ends as if the user cancelled.
    pub cancelled: bool,
    /// Closes the dialog, or keeps it from showing. The host sets it when it starts the dialog.
    pub close: Option<Box<dyn FnOnce() + Send>>,
    /// Set when the dialog has closed, before the host is woken, so the host can show the next
    /// dialog for its owner.
    pub completed: bool,
}

impl FileState {
    /// Requests that the dialog close, or not be shown.
    pub fn cancel(state: &Mutex<Self>) {
        let close = {
            let mut state = state.lock().unwrap();
            state.cancelled = true;
            state.close.take()
        };
        if let Some(close) = close {
            close();
        }
    }
}

/// Travels with the request from the application queue to the owner queue to the picker thread.
/// Dropping either queue must also complete a choice held outside the application.
pub(crate) struct FileReply {
    pub state: Arc<Mutex<FileState>>,
}

impl FileReply {
    pub fn complete(&self, result: Result<Option<PathBuf>>) {
        let waker = {
            let mut state = self.state.lock().unwrap();
            if state.completed {
                return;
            }
            state.close = None;
            state.completed = true;
            state.result = Some(if state.cancelled { Ok(None) } else { result });
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl Drop for FileReply {
    fn drop(&mut self) {
        self.complete(Ok(None));
    }
}

/// A dialog that [`Context::choose_file`] asked for and the host has not yet shown.
pub(crate) struct FileRequest {
    pub dialog: FileDialog,
    pub reply: FileReply,
}

pub(crate) type FileRequests = RefCell<Vec<FileRequest>>;

impl FileChoice {
    pub(crate) fn new(dialog: FileDialog, requests: &FileRequests) -> Self {
        let state = Arc::new(Mutex::new(FileState::default()));
        requests.borrow_mut().push(FileRequest {
            dialog,
            reply: FileReply {
                state: Arc::clone(&state),
            },
        });
        Self { state }
    }
}

impl Future for FileChoice {
    type Output = Result<Option<PathBuf>>;

    fn poll(self: Pin<&mut Self>, cx: &mut PollContext) -> Poll<Self::Output> {
        let mut state = self.state.lock().unwrap();
        if let Some(result) = state.result.take() {
            return Poll::Ready(result);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl Drop for FileChoice {
    fn drop(&mut self) {
        FileState::cancel(&self.state);
    }
}
