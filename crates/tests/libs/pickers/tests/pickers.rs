use std::path::{Path, PathBuf};
use test_pickers::{Action, show};
use windows_pickers::{FolderPicker, OpenFilePicker, PickerCancel, SaveFilePicker};

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("test_pickers-{name}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn same_folder(left: &Path, right: &Path) -> bool {
    left.canonicalize().unwrap() == right.canonicalize().unwrap()
}

#[test]
fn save_from_canonical_folder() {
    let folder = scratch("save");
    let canonical = folder.canonicalize().unwrap();
    let (result, dialog) = show("test_pickers save", true, Action::Accept, move |owner| {
        SaveFilePicker::new()
            .title("test_pickers save")
            .commit_label("Export")
            .filter_extensions("Text", ["txt"])
            .default_extension("txt")
            .suggested_name("notes")
            .folder(canonical)
            .show_for_hwnd(owner)
    });

    assert!(dialog.owner_matches);
    assert_eq!(dialog.commit_label, "Export");
    let path = result.unwrap().unwrap();
    assert_eq!(path.file_name().unwrap(), "notes.txt");
    assert!(same_folder(path.parent().unwrap(), &folder));
}

#[test]
fn folder_from_relative_path() {
    let (result, dialog) = show("test_pickers folder", true, Action::Accept, |owner| {
        FolderPicker::new()
            .title("test_pickers folder")
            .folder("tests")
            .show_multiple_for_hwnd(owner)
    });

    assert!(dialog.owner_matches);
    let paths = result.unwrap();
    assert_eq!(paths.len(), 1);
    assert!(same_folder(
        &paths[0],
        &std::env::current_dir().unwrap().join("tests")
    ));
}

#[test]
fn unowned_with_missing_folder() {
    let missing = std::env::temp_dir().join("test_pickers-missing");
    let (result, dialog) = show(
        "test_pickers unowned",
        false,
        Action::Cancel,
        move |owner| {
            OpenFilePicker::new()
                .title("test_pickers unowned")
                .folder(missing)
                .show_for_hwnd(owner)
        },
    );

    assert!(dialog.owner_matches);
    assert_eq!(result.unwrap(), None);
}

#[test]
fn cancel_multiple() {
    let (result, dialog) = show("test_pickers cancel", true, Action::Cancel, |owner| {
        OpenFilePicker::new()
            .title("test_pickers cancel")
            .filter_all()
            .show_multiple_for_hwnd(owner)
    });

    assert!(dialog.owner_matches);
    assert!(result.unwrap().is_empty());
}

#[test]
fn cancellation_closes_owned_dialog() {
    let token = PickerCancel::new();
    let cancel = token.clone();
    let action = Action::Call(Box::new(move || cancel.cancel()));
    let (result, dialog) = show("test_pickers token", true, action, move |owner| {
        SaveFilePicker::new()
            .title("test_pickers token")
            .cancellation(&token)
            .show_for_hwnd(owner)
    });

    assert!(dialog.owner_matches);
    assert_eq!(result.unwrap(), None);
}

#[test]
fn cancellation_closes_unowned_multiple() {
    let token = PickerCancel::new();
    let cancel = token.clone();
    let action = Action::Call(Box::new(move || cancel.cancel()));
    let (result, dialog) = show("test_pickers unowned token", false, action, move |owner| {
        FolderPicker::new()
            .title("test_pickers unowned token")
            .cancellation(&token)
            .show_multiple_for_hwnd(owner)
    });

    assert!(dialog.owner_matches);
    assert!(result.unwrap().is_empty());
}

#[test]
fn cancellation_before_show() {
    let _sta = windows_core::init_sta();
    let token = PickerCancel::new();
    token.cancel();
    let result = OpenFilePicker::new()
        .title("test_pickers cancelled")
        .cancellation(&token)
        .show_for_hwnd(core::ptr::null_mut());

    assert!(token.is_cancelled());
    assert_eq!(result.unwrap(), None);
}

#[test]
fn cancellation_closes_every_dialog_sharing_a_token() {
    let token = PickerCancel::new();
    let cancel = token.clone();
    let action = Action::Call(Box::new(move || cancel.cancel()));
    let (result, dialog) = show("test_pickers shared token", true, action, move |owner| {
        let other = token.clone();
        let other = std::thread::spawn(move || {
            let _sta = windows_core::init_sta();
            OpenFilePicker::new()
                .title("test_pickers other token")
                .cancellation(&other)
                .show_for_hwnd(core::ptr::null_mut())
        });
        let first = OpenFilePicker::new()
            .title("test_pickers shared token")
            .cancellation(&token)
            .show_for_hwnd(owner);
        (first, other.join().unwrap())
    });

    assert!(dialog.owner_matches);
    assert_eq!(result.0.unwrap(), None);
    assert_eq!(result.1.unwrap(), None);
}
