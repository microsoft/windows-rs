// Selections are ranges, and a reversed range is one of the cases tested.
#![allow(clippy::single_range_in_vec_init, clippy::reversed_empty_ranges)]

use super::*;
use std::ops::Range;

/// A text area that the application searches, beside a query field that holds focus.
struct Finder {
    value: Rope,
    /// Keeps the value when the text area reports a change.
    reject: bool,
    replace_selection: Option<&'static str>,
    selections: Vec<Range<usize>>,
    /// The last selection reported, with its direction.
    last: Option<TextSelection>,
    changes: usize,
}

#[derive(Clone)]
enum FinderMessage {
    Changed(Rope),
    Selected(TextSelection),
    Select(&'static str, Range<usize>),
    SelectAndReplace(Range<usize>, &'static str),
    Replace(Vec<Range<usize>>, &'static str),
    Set(&'static str),
    Reject(bool),
}

impl Component for Finder {
    type Message = FinderMessage;

    fn update(&mut self, message: FinderMessage, cx: &mut Context<Self>) {
        match message {
            FinderMessage::Changed(value) => {
                self.changes += 1;
                if !self.reject {
                    self.value = value;
                }
            }
            FinderMessage::Selected(selection) => {
                if let Some(text) = self.replace_selection.take() {
                    cx.replace_text("editor", [selection.range()], text);
                }
                self.selections.push(selection.range());
                self.last = Some(selection);
            }
            FinderMessage::Select(id, range) => cx.select_text(id, range),
            FinderMessage::SelectAndReplace(range, text) => {
                self.replace_selection = Some(text);
                cx.select_text("editor", range);
            }
            FinderMessage::Replace(ranges, text) => cx.replace_text("editor", ranges, text),
            FinderMessage::Set(value) => self.value = value.into(),
            FinderMessage::Reject(reject) => self.reject = reject,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let editor = text_area(self.value.clone())
            .on_change(cx.callback(FinderMessage::Changed))
            .on_select(cx.callback(FinderMessage::Selected));
        column()
            .child(text_field("").id("query"))
            .child(scroll_view(editor).id("editor").height(Length::Fixed(60.0)))
            .into()
    }
}

/// A finder whose query field has focus.
fn finder(value: &str) -> Harness<Finder> {
    let harness = Harness::new(Finder {
        value: value.into(),
        reject: false,
        replace_selection: None,
        selections: Vec::new(),
        last: None,
        changes: 0,
    })
    .size(300.0, 300.0);
    assert!(query_focused(&harness));
    harness
}

fn query_focused(harness: &Harness<Finder>) -> bool {
    harness.find(Query::id("query")).is_focused()
}

/// The text area.
fn editor() -> Query {
    Query::role(Role::Edit).inside(Query::id("editor"))
}

/// Moves focus to the text area with its caret at the start, and returns how many selections
/// were reported before then.
fn focus_editor(harness: &mut Harness<Finder>) -> usize {
    harness.key(VirtualKey::Tab);
    assert!(harness.find(editor()).is_focused());
    harness.key(Shortcut::new(VirtualKey::Home).ctrl());
    harness.component().selections.len()
}

fn ctrl(letter: u8) -> Shortcut {
    Shortcut::new(VirtualKey::Letter(letter)).ctrl()
}

fn shift(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).shift()
}

#[test]
fn select_text_selects_and_reveals_the_range_without_moving_focus() {
    let text = "line\n".repeat(40) + "needle";
    let mut harness = finder(&text);
    let top = harness.find(editor()).bounds().top;
    let start = text.len() - "needle".len();
    harness.send(FinderMessage::Select("editor", start..text.len()));
    // The text area scrolls up to show the range.
    assert!(harness.find(editor()).bounds().top < top);
    assert!(query_focused(&harness));
    // Both ends of the range are one report.
    assert_eq!(harness.component().selections, [start..text.len()]);

    // Scrolling up to a range of two lines shows both, not only the line with the caret.
    harness.send(FinderMessage::Select("editor", 0.."line\nline".len()));
    assert_eq!(harness.find(editor()).bounds().top, top);

    // Offsets round down to character boundaries and clamp to the end.
    let mut harness = finder("a\u{e9}");
    harness.send(FinderMessage::Select("editor", 2..9));
    assert_eq!(harness.component().selections, [1..3]);

    // A request for no field, or a field's selection again, reports nothing.
    harness.send(FinderMessage::Select("missing", 0..1));
    harness.send(FinderMessage::Select("editor", 1..3));
    assert_eq!(harness.component().selections, [1..3]);
}

#[test]
fn a_replacement_requested_by_a_selection_handler_keeps_its_undo_step() {
    let mut harness = finder("abc");
    focus_editor(&mut harness);
    harness.send(FinderMessage::SelectAndReplace(1..2, "X"));
    assert_eq!(harness.find(editor()).text(), Some("aXc"));
    harness.key(ctrl(b'Z'));
    assert_eq!(harness.find(editor()).text(), Some("abc"));
}

#[test]
fn replace_text_is_one_undo_step() {
    let mut harness = finder("one two one two one");
    let before = focus_editor(&mut harness);
    harness.send(FinderMessage::Select("editor", 4..7));
    harness.send(FinderMessage::Replace(vec![0..3, 8..11, 16..19], "1"));
    assert_eq!(harness.component().value, "1 two 1 two 1");
    assert_eq!(harness.component().changes, 1);
    assert_eq!(harness.component().selections[before..], [4..7, 13..13]);

    harness.key(ctrl(b'Z'));
    assert_eq!(harness.component().value, "one two one two one");
    harness.key(ctrl(b'Y'));
    assert_eq!(harness.component().value, "1 two 1 two 1");
    harness.key(ctrl(b'Z'));
    assert_eq!(harness.component().value, "one two one two one");
}

#[test]
fn replace_text_skips_ranges_out_of_order_and_ranges_already_replaced() {
    let mut harness = finder("abcdef");
    // The second range overlaps the first and the third is reversed.
    harness.send(FinderMessage::Replace(vec![1..3, 2..4, 5..4, 4..5], "-"));
    assert_eq!(harness.component().value, "a-d-f");
    assert_eq!(harness.component().selections, [4..4]);

    // Ranges that already hold the text change nothing and report nothing.
    let changes = harness.component().changes;
    let reported = harness.component().selections.len();
    harness.send(FinderMessage::Replace(vec![1..2, 3..4], "-"));
    assert_eq!(harness.component().changes, changes);
    assert_eq!(harness.component().selections.len(), reported);

    // A range past the end is clamped to it.
    harness.send(FinderMessage::Replace(vec![4..99], "!"));
    assert_eq!(harness.component().value, "a-d-!");
}

#[test]
fn a_rejected_replacement_leaves_nothing_to_undo() {
    let mut harness = finder("one one");
    focus_editor(&mut harness);
    harness.type_text("x");
    assert_eq!(harness.component().value, "xone one");
    harness.send(FinderMessage::Reject(true));
    harness.send(FinderMessage::Replace(vec![1..4, 5..8], "two"));
    assert_eq!(harness.component().changes, 2);
    assert_eq!(harness.find(editor()).text(), Some("xone one"));

    // Undo reverts the typing, not the rejected replacement.
    harness.send(FinderMessage::Reject(false));
    harness.key(ctrl(b'Z'));
    assert_eq!(harness.component().value, "one one");
}

#[test]
fn on_select_reports_input_once_per_change_and_not_declarations() {
    let mut harness = finder("abc");
    let before = focus_editor(&mut harness);
    let reported = |harness: &Harness<Finder>| harness.component().selections[before..].to_vec();
    harness.key(shift(VirtualKey::End));
    assert_eq!(reported(&harness), [0..3]);
    // A key that does not move the selection reports nothing.
    harness.key(shift(VirtualKey::End));
    assert_eq!(reported(&harness), [0..3]);
    harness.type_text("z");
    assert_eq!(reported(&harness), [0..3, 1..1]);

    // The application shortens the text, which clamps the caret without a report.
    harness.send(FinderMessage::Set(""));
    assert_eq!(reported(&harness), [0..3, 1..1]);
}

#[test]
fn on_select_reports_the_caret_of_a_backward_selection() {
    let mut harness = finder("abc");
    focus_editor(&mut harness);
    harness.key(VirtualKey::End);
    harness.key(shift(VirtualKey::Left));
    harness.key(shift(VirtualKey::Left));
    let last = harness.component().last.unwrap();
    assert_eq!((last.anchor, last.caret), (3, 1));
    assert_eq!(last.range(), 1..3);

    // Reversing direction through the anchor keeps it.
    for _ in 0..3 {
        harness.key(shift(VirtualKey::Right));
    }
    assert_eq!(
        harness.component().last,
        Some(TextSelection {
            anchor: 3,
            caret: 3
        })
    );
    harness.key(shift(VirtualKey::Home));
    assert_eq!(
        harness.component().last,
        Some(TextSelection {
            anchor: 3,
            caret: 0
        })
    );
}

#[test]
fn undoing_a_replacement_restores_the_selection() {
    let mut harness = finder("one two one two one");
    focus_editor(&mut harness);
    harness.send(FinderMessage::Select("editor", 4..7));
    harness.send(FinderMessage::Replace(vec![0..3, 8..11, 16..19], "1"));
    harness.key(ctrl(b'Z'));
    assert_eq!(harness.find(editor()).selection(), Some(4..7));
    harness.key(ctrl(b'Y'));
    assert_eq!(harness.find(editor()).selection(), Some(13..13));
}

#[test]
fn a_rejected_replacement_keeps_the_caret() {
    let mut harness = finder("one one");
    focus_editor(&mut harness);
    harness.type_text("x");
    harness.send(FinderMessage::Reject(true));
    harness.send(FinderMessage::Replace(vec![1..4, 5..8], "two"));
    assert_eq!(harness.find(editor()).selection(), Some(1..1));
}

#[test]
fn shortening_the_value_clamps_the_caret() {
    let mut harness = finder("abc");
    focus_editor(&mut harness);
    harness.type_text("z");
    harness.send(FinderMessage::Set(""));
    assert_eq!(harness.find(editor()).selection(), Some(0..0));
}

#[test]
fn an_unfocused_field_paints_its_selection() {
    let mut harness = finder("WWWWWWWW");
    let bounds = harness.find(editor()).bounds();
    // Between the padding and the glyphs, below the text's top.
    let x = (bounds.left + Metrics::STANDARD.field_padding_x + 1.0) as u32;
    let y = (bounds.top + Metrics::STANDARD.field_padding_y + 1.0) as u32;
    let before = harness.screenshot().pixel(x, y);
    harness.send(FinderMessage::Select("editor", 0..8));
    let after = harness.screenshot().pixel(x, y);
    assert_ne!(before, after);
}
