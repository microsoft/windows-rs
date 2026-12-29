use super::*;
use std::time::Duration;
use windows_ui::testing::*;

const TIMEOUT: Duration = Duration::from_secs(10);
const VERSION: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion";

fn write_finished(app: &Browser) -> bool {
    app.edit.as_ref().is_none_or(|edit| edit.write.is_none())
}

pub(super) struct Temporary(String);

impl Drop for Temporary {
    fn drop(&mut self) {
        windows_registry::CURRENT_USER.remove_tree(&self.0).unwrap();
    }
}

pub(super) fn fixture() -> (Temporary, windows_registry::Key, Browser) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = format!(
        r"Software\sample_ui_regedit-{}-{nonce}-{:?}",
        std::process::id(),
        std::thread::current().id()
    );
    let key = windows_registry::CURRENT_USER
        .options()
        .read()
        .write()
        .volatile()
        .create()
        .open(&path)
        .unwrap();
    let temporary = Temporary(path);
    key.set_u32("Count", 17).unwrap();
    key.set_string("Other", "untouched").unwrap();
    let mut app = Browser::new();
    Rc::make_mut(&mut app.keys)[0].path = format!(r"HKEY_CURRENT_USER\{}", temporary.0).into();
    (temporary, key, app)
}

#[test]
fn watch_compares_against_the_start_and_keeps_the_selected_value() {
    let (_temporary, key, app) = fixture();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Count"));
    ui.click(Query::name("Watch"));
    key.set_string("Ahead", "new").unwrap();
    key.set_u32("Count", 42).unwrap();
    key.remove_value("Other").unwrap();
    ui.wait_until(TIMEOUT, |app| {
        app.values.len() == 2
            && app.values[0].name == "Ahead"
            && app.values[1].data == "0x0000002a (42)"
    });
    assert_eq!(
        ui.find(Query::name("Data preview")).text(),
        Some("0x0000002a (42)")
    );
    ui.click(Query::name("Changes (3)"));
    for row in [
        "Added Ahead - REG_SZ: new",
        "Changed Count REG_DWORD: 0x00000011 (17) REG_DWORD: 0x0000002a (42)",
        "Removed Other REG_SZ: untouched -",
    ] {
        assert!(
            ui.find(Query::role(Role::TableRow).and(Query::name(row)))
                .is_visible()
        );
    }
    key.set_u32("Count", 17).unwrap();
    ui.wait_until(TIMEOUT, |app| app.values[1].data == "0x00000011 (17)");
    assert!(ui.find(Query::name("Changes (2)")).is_visible());
    ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
    ui.type_text("other");
    assert!(ui.find(Query::name("Other")).is_visible());
    assert!(ui.try_find(Query::name("Ahead")).is_none());
    ui.key(VirtualKey::Escape);
    ui.click(Query::name("Values"));
    ui.click(Query::name("Watch"));
    assert!(ui.try_find(Query::name("Changes (2)")).is_none());
}

#[test]
fn watch_keeps_undo_for_an_unchanged_value_but_not_an_external_edit() {
    let (_temporary, key, app) = fixture();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Watch"));
    ui.click(Query::name("Count"));
    ui.key(VirtualKey::Enter);
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("43");
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert!(ui.find(Query::name("Changes (1)")).is_visible());
    key.set_u32("Ahead", 1).unwrap();
    ui.wait_until(TIMEOUT, |app| app.values.len() == 3);
    ui.click(Query::name("Undo"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 17);
    assert_eq!(key.get_u32("Ahead").unwrap(), 1);
    assert!(ui.find(Query::name("Redo")).is_visible());
    key.set_u32("Count", 45).unwrap();
    ui.wait_until(TIMEOUT, |app| app.values[1].data == "0x0000002d (45)");
    assert!(ui.try_find(Query::name("Redo")).is_none());
}

#[test]
fn unrelated_changes_leave_the_binary_inspector_at_the_same_offset() {
    let (_temporary, key, app) = fixture();
    let mut bytes = vec![0; 4096];
    bytes.extend(b"last");
    key.set_value("Blob", &windows_registry::Value::from(bytes.as_slice()))
        .unwrap();
    let mut ui = Harness::new(app).size(760.0, 360.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Watch"));
    ui.click(Query::name("Blob"));
    ui.focus(Query::name("Binary data"));
    ui.key(VirtualKey::End);
    let line = ui.focused().unwrap();
    assert!(line.name().ends_with("last"));
    key.set_u32("Ahead", 1).unwrap();
    ui.wait_until(TIMEOUT, |app| app.values.len() == 4);
    let after = ui.focused().unwrap();
    assert_eq!(after.name(), line.name());
    assert!(after.is_visible());
    bytes[4000] = 0xab;
    key.set_value("Blob", &windows_registry::Value::from(bytes.as_slice()))
        .unwrap();
    ui.wait_until(TIMEOUT, |app| app.values[1].raw[4000] == 0xab);
    ui.click(Query::name("Changes (2)"));
    assert!(ui.find(Query::name("Byte 4000: AB")).is_visible());
}

#[test]
fn watch_defers_replacement_until_the_draft_closes() {
    let (_temporary, key, app) = fixture();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Watch"));
    ui.click(Query::name("Count"));
    ui.key(VirtualKey::Enter);
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("31");
    key.set_u32("Count", 99).unwrap();
    ui.wait_until(TIMEOUT, |app| app.watch.as_ref().unwrap().task.is_none());
    assert_eq!(ui.focused().unwrap().text(), Some("31"));
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 99);
    assert_eq!(ui.focused().unwrap().text(), Some("31"));
    ui.key(VirtualKey::Escape);
    ui.wait_until(TIMEOUT, |app| app.values[0].data == "0x00000063 (99)");
    assert!(ui.find(Query::name("Changes (1)")).is_visible());
    ui.click(Query::role(Role::TableRow).and(Query::name("HKEY_CURRENT_USER")));
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    assert!(ui.component().watch.is_none());
    assert!(ui.try_find(Query::name("Changes (1)")).is_none());
}

#[test]
fn modify_distinguishes_the_unnamed_value_from_a_literal_default() {
    let (_temporary, key, app) = fixture();
    key.set_u32("", 17).unwrap();
    key.set_u32("(Default)", 17).unwrap();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("\"(Default)\""));
    ui.key(VirtualKey::Enter);
    assert!(
        ui.find(Query::name("\"(Default)\" (REG_DWORD)"))
            .is_visible()
    );
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("42");
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("(Default)").unwrap(), 42);
    assert_eq!(key.get_u32("").unwrap(), 17);
}

#[test]
fn commands_from_a_closed_draft_cannot_save_or_dismiss_its_replacement() {
    let (_temporary, key, app) = fixture();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Count"));
    ui.key(VirtualKey::Enter);
    let id = ui.component().edit.as_ref().unwrap().id;
    ui.key(VirtualKey::Escape);
    ui.send(Message::Edit(id, Action::Save));
    assert!(ui.component().edit.is_none());
    ui.key(VirtualKey::Enter);
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("73");
    ui.send(Message::Edit(id, Action::Draft("99".into())));
    assert_eq!(ui.component().edit.as_ref().unwrap().text, "73");
    ui.send(Message::Edit(id, Action::Save));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 17);
    ui.send(Message::Edit(id, Action::Cancel));
    assert_eq!(ui.find(Query::name("Value data")).text(), Some("73"));
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 73);
}

#[test]
fn edit_validates_before_save_and_undo_refuses_an_external_change() {
    let (_temporary, key, app) = fixture();
    let mut ui = Harness::new(app).size(760.0, 360.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.click(Query::name("Other"));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.focused().unwrap().text(), Some("untouched"));
    ui.type_text(" draft");
    ui.key(VirtualKey::Escape);
    assert!(ui.try_find(Query::name("Value data")).is_none());
    ui.right_click(Query::name("Count"));
    ui.click(Query::name("Modify..."));
    assert_eq!(ui.focused().unwrap().text(), Some("17"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("4294967296");
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 17);
    assert!(
        ui.find(Query::name("Enter a 32-bit unsigned integer."))
            .is_visible()
    );
    assert_eq!(ui.focused().unwrap().text(), Some("4294967296"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("42");
    ui.click(Query::name("Save"));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 42);
    let count = ui.component().selected_id().unwrap();
    let undo = ui.component().current_undo().unwrap().id;
    ui.click(Query::name("Other"));
    ui.send(Message::Reverse(undo));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 42);
    ui.click(Query::name("Count"));
    ui.click(Query::name("Undo"));
    ui.wait_until(TIMEOUT, write_finished);
    ui.send(Message::Reverse(undo));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 17);
    ui.click(Query::name("Redo"));
    ui.wait_until(TIMEOUT, write_finished);
    ui.send(Message::Reverse(undo));
    ui.wait_until(TIMEOUT, write_finished);
    assert_eq!(key.get_u32("Count").unwrap(), 42);
    key.set_u32("Count", 73).unwrap();
    ui.click(Query::name("Undo"));
    ui.wait_until(TIMEOUT, write_finished);
    assert!(
        ui.find(Query::name("Value changed. Refresh before editing."))
            .is_visible()
    );
    assert_eq!(key.get_u32("Count").unwrap(), 73);
    assert_eq!(key.get_string("Other").unwrap(), "untouched");
    ui.key(VirtualKey::Escape);
    key.set_string("Ahead", "new first row").unwrap();
    ui.key(VirtualKey::Function(5));
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    assert_eq!(
        ui.find(Query::name("Data preview")).text(),
        Some("0x00000049 (73)")
    );
    ui.send(Message::Modify(count));
    assert!(ui.try_find(Query::name("Value data")).is_none());
    key.remove_value("Count").unwrap();
    ui.key(VirtualKey::Function(5));
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    assert!(ui.try_find(Query::name("Data preview")).is_none());
}

#[test]
fn navigation_matches_windows_for_non_ascii_key_names() {
    let (temporary, key, _) = fixture();
    key.options().create().volatile().open("Café").unwrap();
    key.open("CAFÉ").unwrap();
    let mut ui = Harness::new(Browser::new()).size(1000.0, 600.0);
    ui.key(Shortcut::new(VirtualKey::Letter(b'L')).ctrl());
    ui.type_text(&format!(r"HKCU\{}\CAFÉ", temporary.0));
    ui.key(VirtualKey::Enter);
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty() && app.read.is_none());
    assert_eq!(ui.component().current().name(), "Café");
}

#[test]
fn keyboard_path_to_value_and_parent() {
    let mut ui = Harness::new(Browser::new()).size(760.0, 360.0);
    ui.key(Shortcut::new(VirtualKey::Letter(b'L')).ctrl());
    ui.type_text(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    ui.key(VirtualKey::Enter);
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty() && app.read.is_none());
    assert!(ui.component().current().path.eq_ignore_ascii_case(VERSION));
    ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
    ui.type_text("productname");
    ui.key(VirtualKey::Enter);
    let row = ui.focused().unwrap();
    assert!(row.name().starts_with("ProductName REG_SZ "), "{row:?}");
    assert!(row.is_visible());
    assert_eq!(row.selected(), Some(true));
    ui.click(Query::name("Up"));
    assert_eq!(ui.component().current().name(), "Windows NT");
    assert_eq!(ui.focused().unwrap().selected(), Some(true));
}

#[test]
fn navigating_by_path_reopens_collapsed_branches_and_keeps_history_on_failure() {
    let mut ui = Harness::new(Browser::new()).size(1000.0, 600.0);
    ui.click(Query::name("Key path"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text(&VERSION.to_lowercase());
    ui.key(VirtualKey::Enter);
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty());
    assert!(ui.component().current().path.eq_ignore_ascii_case(VERSION));
    assert!(ui.focused().unwrap().is_visible());
    ui.click(Query::name("Back"));
    assert_eq!(ui.component().selected, 0);
    ui.send(Message::Expand(2, false));
    ui.click(Query::name("Key path"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text(r"HKEY_LOCAL_MACHINE\missing-regedit-test-key");
    ui.key(VirtualKey::Enter);
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty());
    assert_eq!(ui.component().selected, 0);
    ui.click(Query::name("Forward"));
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty());
    assert!(ui.component().current().path.eq_ignore_ascii_case(VERSION));
}

#[test]
fn collapsing_an_ancestor_returns_the_values_pane_to_that_key() {
    let mut ui = Harness::new(Browser::new()).size(1000.0, 600.0);
    let machine = Query::role(Role::TableRow).and(Query::name("HKEY_LOCAL_MACHINE"));
    ui.click(machine.clone());
    ui.key(VirtualKey::Right);
    ui.wait_until(TIMEOUT, |app| app.loads.is_empty());
    assert!(ui.component().keys.len() > registry::HIVES.len());
    ui.key(VirtualKey::Right);
    assert_eq!(ui.component().current().depth, 1);
    ui.expand(machine, false);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    assert_eq!(ui.component().keys.len(), registry::HIVES.len());
    assert_eq!(&*ui.component().current().path, "HKEY_LOCAL_MACHINE");
    assert_eq!(ui.focused().unwrap().selected(), Some(true));
}

#[test]
fn filtering_and_refreshing_values_keeps_the_selected_value() {
    let mut app = Browser::new();
    Rc::make_mut(&mut app.keys)[0].path = VERSION.into();
    let mut ui = Harness::new(app).size(1000.0, 600.0);
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
    ui.type_text("productname");
    ui.click(Query::name("ProductName"));
    assert!(!ui.find(Query::name("Modify")).is_enabled());
    ui.key(VirtualKey::Enter);
    assert!(ui.try_find(Query::name("Value data")).is_none());
    assert!(
        !ui.find(Query::name("Data preview"))
            .text()
            .unwrap()
            .is_empty()
    );
    ui.key(VirtualKey::Function(5));
    ui.wait_until(TIMEOUT, |app| app.read.is_none());
    assert!(ui.find(Query::name("Data preview")).is_visible());
    assert_eq!(ui.focused().unwrap().selected(), Some(true));
    assert!(ui.find(Query::name("ProductName")).is_visible());
    assert_eq!(ui.component().current().id, 0);
}

#[test]
fn sorting_and_filtering_follow_the_value_not_its_position() {
    let mut ui = Harness::new(Browser::new()).size(1000.0, 600.0);
    ui.send(Message::Values(Ok((0..60)
        .map(|i| {
            registry::Item::new(
                format!("Entry {i:02}"),
                windows_registry::Value::from((60 - i) as u32),
            )
        })
        .collect())));
    ui.click(Query::name("Entry 02"));
    ui.click(Query::role(Role::ColumnHeader).and(Query::name("Data")));
    assert!(
        ui.find(Query::name("Entry 02")).bounds().top
            > ui.find(Query::name("Entry 03")).bounds().top
    );
    let selected = ui.find(Query::name("Entry 02 REG_DWORD 0x0000003a (58)"));
    assert!(selected.is_visible());
    assert_eq!(selected.selected(), Some(true));
    ui.key(Shortcut::new(VirtualKey::Letter(b'F')).ctrl());
    ui.type_text("02");
    assert_eq!(
        ui.find(Query::name("Data preview")).text(),
        Some("0x0000003a (58)")
    );
    ui.type_text("x");
    assert!(ui.try_find(Query::name("Data preview")).is_none());
    ui.key(VirtualKey::Escape);
    assert!(ui.find(Query::name("Entry 02")).is_visible());
    assert_eq!(
        ui.find(Query::name("Data preview")).text(),
        Some("0x0000003a (58)")
    );
}

#[test]
fn multi_string_inspector_keeps_entries_beyond_the_table_preview() {
    let mut ui = Harness::new(Browser::new()).size(760.0, 360.0);
    let first = "x".repeat(1100);
    let mut value = windows_registry::Value::from(format!("{first}\0last\0").as_str());
    value.set_ty(windows_registry::Type::MultiString);
    ui.send(Message::Values(Ok(vec![registry::Item::new(
        "Paths".into(),
        value,
    )])));
    ui.click(Query::name("Paths"));
    let preview = ui.find(Query::name("Data preview"));
    assert!(preview.text().unwrap().ends_with("\nlast"));
    assert!(!ui.find(Query::name("Modify")).is_enabled());
}

#[test]
fn binary_inspector_reaches_the_last_partial_line_without_building_the_whole_value() {
    let mut ui = Harness::new(Browser::new()).size(760.0, 360.0);
    let mut bytes = vec![0; 65536];
    bytes.extend(b"A\0Z");
    ui.send(Message::Values(Ok(vec![registry::Item::new(
        "Blob".into(),
        windows_registry::Value::from(bytes.as_slice()),
    )])));
    ui.click(Query::name("Blob"));
    ui.focus(Query::name("Binary data"));
    ui.key(VirtualKey::End);
    let line = ui.focused().unwrap();
    assert!(line.is_visible());
    assert!(line.name().starts_with("00010000  41 00 5A"), "{line:?}");
    assert!(line.name().ends_with("A.Z"));
    assert!(ui.find_all(&Query::role(Role::ListItem)).len() < 20);
}

#[test]
fn opening_the_preview_keeps_the_clicked_value_visible() {
    let mut ui = Harness::new(Browser::new()).size(760.0, 360.0);
    ui.send(Message::Values(Ok((0..50)
        .map(|i| {
            registry::Item::new(
                format!("Setting {i:02}"),
                windows_registry::Value::from(format!("Data {i}").as_str()),
            )
        })
        .collect())));
    ui.click(Query::name("Setting 04"));
    let row = ui.focused().unwrap();
    assert_eq!(row.name(), "Setting 04 REG_SZ Data 4");
    assert!(row.is_visible());
    assert_eq!(row.selected(), Some(true));
    assert_eq!(ui.find(Query::name("Data preview")).text(), Some("Data 4"));
}

#[test]
fn invoking_a_leaf_does_not_turn_it_into_a_branch() {
    let mut app = Browser::new();
    Rc::make_mut(&mut app.keys)[0].expanded = None;
    let mut ui = Harness::new(app);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().current().expanded, None);
}

#[test]
fn switching_keys_discards_a_completed_read_waiting_for_delivery() {
    struct Switch(Browser);

    impl Component for Switch {
        type Message = Message;

        fn start(&mut self, cx: &mut Context<Self>) {
            // Queue both in the same turn, before the first message switches keys.
            cx.spawn(async { Message::Select(1) }).detach();
            self.0.read = Some(cx.spawn(async { Message::Values(Ok(Vec::new())) }));
        }

        fn update(&mut self, message: Message, cx: &mut Context<Self>) {
            self.0.update(message, &mut cx.child(|message| message));
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            self.0.view(&mut cx.child(|app| &app.0, |message| message))
        }
    }

    let mut app = Browser::new();
    Rc::make_mut(&mut app.keys)[1].path = VERSION.into();
    let mut ui = Harness::new(Switch(app));
    ui.wait_until(TIMEOUT, |app| app.0.read.is_none());
    assert!(
        ui.component()
            .0
            .values
            .iter()
            .any(|item| item.name == "ProductName")
    );
}
