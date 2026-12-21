//! File dialog requests as the host takes and completes them, which the public testing harness
//! always cancels.

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

struct Files {
    tasks: Vec<Task>,
    log: Vec<Result<Option<PathBuf>>>,
}

enum FilesMessage {
    Choose(FileDialog),
    Chosen(Result<Option<PathBuf>>),
    /// Drops the tasks waiting for dialogs.
    Forget,
    /// Chooses a file and exits in the same update.
    ChooseAndExit,
}

impl Component for Files {
    type Message = FilesMessage;

    fn update(&mut self, message: FilesMessage, cx: &mut Context<Self>) {
        match message {
            FilesMessage::Choose(dialog) => {
                let choice = cx.choose_file(dialog);
                self.tasks
                    .push(cx.spawn(async move { FilesMessage::Chosen(choice.await) }));
            }
            FilesMessage::Chosen(result) => self.log.push(result),
            FilesMessage::Forget => self.tasks.clear(),
            FilesMessage::ChooseAndExit => {
                let choice = cx.choose_file(FileDialog::open());
                self.tasks
                    .push(cx.spawn(async move { FilesMessage::Chosen(choice.await) }));
                cx.exit();
            }
        }
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        label("files").into()
    }
}

fn files() -> Ui<Files> {
    new_ui(Files {
        tasks: Vec::new(),
        log: Vec::new(),
    })
}

fn choose(ui: &mut Ui<Files>, dialog: FileDialog) -> FileRequest {
    ui.queue(FilesMessage::Choose(dialog));
    ui.update();
    let mut requests = ui.take_file_requests();
    assert_eq!(requests.len(), 1);
    requests.pop().unwrap()
}

/// Records whether the host was asked to close a shown dialog.
fn shown(request: &FileRequest) -> Arc<AtomicBool> {
    let closed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&closed);
    request.state.lock().unwrap().close =
        Some(Box::new(move || flag.store(true, Ordering::SeqCst)));
    closed
}

#[test]
fn a_chosen_path_arrives_as_a_message() {
    let mut ui = files();
    let request = choose(
        &mut ui,
        FileDialog::save()
            .title("Save As")
            .filter("Text", ["txt"])
            .name("notes.txt")
            .owner(7u64),
    );
    assert!(request.dialog.save);
    assert_eq!(request.dialog.title.as_deref(), Some("Save As"));
    assert_eq!(request.dialog.owner, Some(Key(7)));
    // The host takes each request once.
    assert!(ui.take_file_requests().is_empty());
    FileState::complete(&request.state, Ok(Some(PathBuf::from("notes.txt"))));
    ui.tick(base());
    assert!(
        matches!(&ui.component().log[..], [Ok(Some(path))] if path == std::path::Path::new("notes.txt"))
    );
    assert!(!ui.busy());
}

#[test]
fn dropping_the_task_closes_the_dialog() {
    let mut ui = files();
    // Before the host takes the request, it is not shown at all.
    ui.queue(FilesMessage::Choose(FileDialog::open()));
    ui.queue(FilesMessage::Forget);
    ui.update();
    assert!(ui.take_file_requests().is_empty());

    let request = choose(&mut ui, FileDialog::open());
    let closed = shown(&request);
    ui.queue(FilesMessage::Forget);
    ui.update();
    assert!(closed.load(Ordering::SeqCst));
    assert!(request.state.lock().unwrap().cancelled);
    FileState::complete(&request.state, Ok(None));
    ui.tick(base());
    assert!(ui.component().log.is_empty());
}

#[test]
fn a_dialog_the_host_closes_completes_as_cancelled() {
    let mut ui = files();
    let request = choose(&mut ui, FileDialog::open());
    let closed = shown(&request);
    // The owner window is removed, but the user had already chosen a file.
    FileState::cancel(&request.state);
    assert!(closed.load(Ordering::SeqCst));
    FileState::complete(&request.state, Ok(Some(PathBuf::from("late.txt"))));
    ui.tick(base());
    assert!(matches!(&ui.component().log[..], [Ok(None)]));
}

#[test]
fn no_dialog_is_shown_once_the_application_exits() {
    let mut ui = files();
    ui.queue(FilesMessage::ChooseAndExit);
    ui.update();
    assert!(ui.exiting());
    assert!(ui.take_file_requests().is_empty());
}
