use super::*;
use testing::*;

fn calculator() -> Harness<Calculator> {
    Harness::new(Calculator::default()).size(300.0, 360.0)
}

#[test]
fn invalid_operations_explain_the_error_and_allow_a_fresh_entry() {
    let mut ui = calculator();
    for key in ["8", "\u{00f7}", "0", "="] {
        ui.click(Query::name(key));
    }
    ui.find(Query::name("Cannot divide by zero"));
    ui.click(Query::name("9"));
    ui.click(Query::name("\u{00b1}"));
    ui.click(Query::name("\u{221a}x"));
    ui.find(Query::name("Invalid input"));
    ui.key(VirtualKey::Escape);
    ui.click(Query::name("\u{00b9}\u{2044}\u{2093}"));
    ui.find(Query::name("Cannot divide by zero"));
    ui.key(VirtualKey::NumberPad(4));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.find(Query::id("display")).name(), "4");
}

#[test]
fn main_keyboard_period_and_slash_do_not_join_adjacent_digits() {
    let mut ui = calculator();
    ui.type_text("1.5");
    assert_eq!(ui.find(Query::id("display")).name(), "1.5");
    ui.key(VirtualKey::Escape);
    ui.type_text("8/2");
    ui.key(VirtualKey::Plus);
    assert_eq!(ui.find(Query::id("display")).name(), "4");
    ui.key(VirtualKey::Divide);
    ui.key(VirtualKey::NumberPad(2));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.find(Query::id("display")).name(), "2");
}

#[test]
fn keyboard_and_buttons_share_the_pending_operation() {
    let mut ui = calculator();
    ui.key(VirtualKey::Digit(b'1'));
    ui.key(VirtualKey::Digit(b'8'));
    ui.key(VirtualKey::Backspace);
    ui.key(VirtualKey::NumberPad(2));
    ui.key(Shortcut::new(VirtualKey::Plus).shift());
    ui.key(VirtualKey::Minus);
    ui.click(Query::name("5"));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.find(Query::id("display")).name(), "7");
    ui.key(Shortcut::new(VirtualKey::Digit(b'8')).shift());
    ui.key(VirtualKey::Digit(b'3'));
    ui.key(VirtualKey::Plus);
    assert_eq!(ui.find(Query::id("display")).name(), "21");
}

#[test]
fn a_small_result_survives_display_rounding() {
    let mut ui = calculator();
    let equals = ui.find(Query::name("=")).bounds();
    assert!(equals.bottom <= 360.0 && equals.right <= 300.0);
    ui.key(VirtualKey::NumberPad(1));
    for _ in 0..12 {
        ui.key(VirtualKey::NumberPad(0));
    }
    let number = ui.find(Query::name("1,000,000,000,000"));
    assert!(number.bounds().left >= 0.0 && number.bounds().right <= 300.0);
    assert_eq!(ui.find(Query::name("=")).bounds(), equals);
    let reciprocal = Query::name("\u{00b9}\u{2044}\u{2093}");
    ui.click(reciprocal.clone());
    ui.find(Query::name("1e-12"));
    ui.click(reciprocal);
    ui.find(Query::name("1,000,000,000,000"));
}

#[test]
fn percent_uses_the_base_for_addition_and_a_fraction_for_multiplication() {
    let mut ui = calculator();
    for (operator, expected) in [(VirtualKey::Add, "220"), (VirtualKey::Multiply, "20")] {
        for digit in [2, 0, 0] {
            ui.key(VirtualKey::NumberPad(digit));
        }
        ui.key(operator);
        ui.key(VirtualKey::NumberPad(1));
        ui.key(VirtualKey::NumberPad(0));
        ui.click(Query::name("%"));
        ui.key(VirtualKey::Enter);
        assert_eq!(ui.find(Query::id("display")).name(), expected);
    }
}

#[test]
fn a_negative_fraction_can_be_edited_back_to_a_whole_number() {
    let mut ui = calculator();
    ui.key(VirtualKey::Decimal);
    ui.key(VirtualKey::NumberPad(5));
    ui.key(VirtualKey::Function(9));
    ui.key(VirtualKey::Backspace);
    ui.key(VirtualKey::Backspace);
    ui.key(VirtualKey::NumberPad(3));
    assert_eq!(ui.find(Query::id("display")).name(), "-3");
}

#[test]
fn overflow_clears_the_pending_operation() {
    let mut ui = calculator();
    ui.key(VirtualKey::NumberPad(3));
    ui.key(VirtualKey::Add);
    ui.key(VirtualKey::NumberPad(9));
    for _ in 0..9 {
        ui.click(Query::name("x\u{00b2}"));
    }
    ui.find(Query::name("Overflow"));
    ui.key(VirtualKey::NumberPad(2));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.find(Query::id("display")).name(), "2");
}
