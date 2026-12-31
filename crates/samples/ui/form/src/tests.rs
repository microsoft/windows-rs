use super::*;
use testing::*;

#[test]
fn submit_focuses_the_first_error_and_corrections_update_the_hint() {
    let mut ui = Harness::new(Form::default()).size(400.0, 540.0);
    assert!(ui.try_find(Query::id("error")).is_none());
    ui.click(Query::name("Submit order"));
    assert!(ui.find(Query::id("Name")).is_focused());
    ui.type_text("Ada");
    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::id("Item code")).is_focused());
    ui.type_text("ab12");
    ui.key(VirtualKey::Tab);
    ui.type_text("0");
    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::id("Quantity")).is_focused());
    let error = || Query::name("Enter a quantity from 1 to 99.");
    assert_eq!(ui.find(error()).live(), Some(Politeness::Polite));
    ui.key(VirtualKey::Backspace);
    ui.type_text("3");
    assert!(ui.try_find(error()).is_none());
    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::id("Pickup PIN")).is_focused());
    ui.type_text("012");
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Enter a four-digit PIN."));
    ui.type_text("3");
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("3 x AB12 for Ada"));
    assert!(ui.component().pin.is_empty());
    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::id("Name")).is_focused());
    assert_eq!(ui.find(Query::id("Item code")).text(), Some(""));
}

#[test]
fn a_short_window_shows_the_invalid_field_and_its_error() {
    let mut ui = Harness::new(Form::default()).size(320.0, 240.0);
    ui.type_text("Ada");
    ui.key(VirtualKey::Tab);
    ui.type_text("ab12");
    ui.key(VirtualKey::Tab);
    ui.type_text("3");
    ui.key(VirtualKey::Enter);
    let error = ui.find(Query::name("Enter a four-digit PIN."));
    assert!(error.is_visible() && error.bounds().bottom <= 240.0);
    let pin = ui.find(Query::id("Pickup PIN"));
    assert!(pin.is_focused() && pin.is_visible());

    ui.key(Shortcut::new(VirtualKey::Tab).shift());
    ui.key(VirtualKey::Backspace);
    ui.type_text("100");
    ui.key(VirtualKey::Tab);
    ui.type_text("0123");
    ui.key(VirtualKey::Enter);
    let quantity = ui.find(Query::id("Quantity"));
    assert!(quantity.is_focused() && quantity.is_visible());
    let error = ui.find(Query::name("Enter a quantity from 1 to 99."));
    assert!(error.is_visible() && error.bounds().bottom <= 240.0);
}

#[test]
fn reset_clears_the_masked_pin_and_its_undo_history() {
    let mut ui = Harness::new(Form::default()).size(400.0, 540.0);
    ui.focus(Query::id("Pickup PIN"));
    ui.type_text("01a23");
    let pin = ui.find(Query::id("Pickup PIN"));
    assert_eq!(pin.text(), Some("\u{25cf}\u{25cf}\u{25cf}\u{25cf}"));
    ui.key(VirtualKey::Tab);
    ui.key(VirtualKey::Tab);
    assert!(ui.find(Query::name("Reset")).is_focused());
    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::id("Name")).is_focused());
    assert!(ui.component().pin.is_empty());
    ui.focus(Query::id("Pickup PIN"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.find(Query::id("Pickup PIN")).text(), Some(""));
}

#[test]
fn reset_discards_undo_after_deleting_the_pin() {
    let mut ui = Harness::new(Form::default()).size(400.0, 540.0);
    ui.focus(Query::id("Pickup PIN"));
    ui.type_text("0123");
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.key(VirtualKey::Delete);
    assert!(ui.component().pin.is_empty());

    ui.click(Query::name("Reset"));
    ui.focus(Query::id("Pickup PIN"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.find(Query::id("Pickup PIN")).text(), Some(""));
}

#[test]
fn reset_discards_redo_after_undoing_the_pin() {
    let mut ui = Harness::new(Form::default()).size(400.0, 540.0);
    ui.focus(Query::id("Pickup PIN"));
    ui.type_text("0123");
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert!(ui.component().pin.is_empty());

    ui.click(Query::name("Reset"));
    ui.focus(Query::id("Pickup PIN"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Y')).ctrl());
    assert_eq!(ui.find(Query::id("Pickup PIN")).text(), Some(""));
}

#[test]
fn normalizing_and_rejecting_edits_keep_the_caret_in_place() {
    let mut ui = Harness::new(Form::default()).size(400.0, 540.0);
    ui.focus(Query::id("Item code"));
    ui.type_text("ab12");
    ui.key(VirtualKey::Left);
    ui.key(Shortcut::new(VirtualKey::Left).shift());
    ui.type_text("c");
    let code = ui.find(Query::id("Item code"));
    assert_eq!(code.text(), Some("ABC2"));
    assert_eq!(code.selection(), Some(3..3));
    ui.key(VirtualKey::Tab);
    ui.type_text("12");
    ui.key(VirtualKey::Left);
    ui.type_text("a");
    let quantity = ui.find(Query::id("Quantity"));
    assert_eq!(quantity.text(), Some("12"));
    assert_eq!(quantity.selection(), Some(1..1));
}
