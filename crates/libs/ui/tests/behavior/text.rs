use super::*;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Policy {
    Accept,
    Digits,
    Upper,
    /// Keeps the first three characters.
    Short,
}

#[derive(Clone, Copy, PartialEq)]
enum Editor {
    Field,
    /// A text area in a scroll view 200 DIPs tall.
    Area,
    Password,
}

/// An editor whose declaration follows a policy for each edit, a Next button, and a text area
/// for reading and writing the clipboard.
struct Form {
    value: String,
    policy: Policy,
    changes: usize,
    editor: Editor,
    /// The last selection the editor reported.
    selection: Option<TextSelection>,
    scratch: String,
}

#[derive(Clone)]
enum FormMessage {
    Changed(String),
    Set(&'static str),
    Policy(Policy),
    Select(Range<usize>),
    Selected(TextSelection),
    Scratch(String),
}

impl Component for Form {
    type Message = FormMessage;

    fn update(&mut self, message: FormMessage, cx: &mut Context<Self>) {
        match message {
            FormMessage::Changed(value) => {
                self.changes += 1;
                match self.policy {
                    Policy::Accept => self.value = value,
                    Policy::Digits => {
                        if value.chars().all(|ch| ch.is_ascii_digit()) {
                            self.value = value;
                        }
                    }
                    Policy::Upper => self.value = value.to_uppercase(),
                    Policy::Short => self.value = value.chars().take(3).collect(),
                }
            }
            FormMessage::Set(value) => self.value = value.to_string(),
            FormMessage::Policy(policy) => self.policy = policy,
            FormMessage::Select(range) => cx.select_text("field", range),
            FormMessage::Selected(selection) => self.selection = Some(selection),
            FormMessage::Scratch(value) => self.scratch = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let field = match self.editor {
            Editor::Field => text_field(self.value.clone()),
            Editor::Area => text_area(self.value.clone()),
            Editor::Password => text_field(self.value.clone()).password(),
        }
        .id("field")
        .on_change(cx.callback(FormMessage::Changed))
        .on_select(cx.callback(FormMessage::Selected));
        let editor: Element = if self.editor == Editor::Area {
            scroll_view(field).height(Length::Fixed(200.0)).into()
        } else {
            field.into()
        };
        let scratch = text_area(self.scratch.clone())
            .id("scratch")
            .on_change(cx.callback(FormMessage::Scratch));
        column()
            .child(editor)
            .child(button("Next"))
            .child(scratch)
            .into()
    }
}

/// A form whose editor has keyboard focus, as the first Tab stop.
fn form(editor: Editor, policy: Policy) -> Harness<Form> {
    form_with_value(editor, policy, String::new())
}

fn form_with_value(editor: Editor, policy: Policy, value: String) -> Harness<Form> {
    let harness = Harness::new(Form {
        value,
        policy,
        changes: 0,
        editor,
        selection: None,
        scratch: String::new(),
    })
    .size(300.0, 400.0);
    assert_eq!(harness.focused().unwrap().automation_id(), Some("field"));
    harness
}

fn ctrl(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).ctrl()
}

fn shift(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).shift()
}

fn letter(letter: u8) -> Shortcut {
    ctrl(VirtualKey::Letter(letter))
}

fn value(harness: &Harness<Form>) -> String {
    harness.component().value.clone()
}

/// The editor's text as it shows it.
fn shown(harness: &Harness<Form>) -> String {
    harness.find(Query::id("field")).text().unwrap().to_string()
}

/// The anchor and caret the editor last reported.
#[track_caller]
fn selection(harness: &Harness<Form>) -> (usize, usize) {
    let selection = harness
        .component()
        .selection
        .expect("no selection reported");
    (selection.anchor, selection.caret)
}

/// The editor's selection as assistive technology reads it, which includes a selection that the
/// declaration moved and the editor does not report.
#[track_caller]
fn field_selection(harness: &Harness<Form>) -> Range<usize> {
    harness.find(Query::id("field")).selection().unwrap()
}

/// The clipboard's text, read by pasting over the scratch area's text.
#[track_caller]
fn clipboard(harness: &mut Harness<Form>) -> String {
    harness.click(Query::id("scratch"));
    harness.key(letter(b'A'));
    harness.key(letter(b'V'));
    harness.component().scratch.clone()
}

/// Copies `text`, a line at a time, from the scratch area and clicks the editor again.
fn copy(harness: &mut Harness<Form>, text: &str) {
    harness.click(Query::id("scratch"));
    harness.key(letter(b'A'));
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            harness.key(VirtualKey::Enter);
        }
        harness.type_text(line);
    }
    harness.key(letter(b'A'));
    harness.key(letter(b'C'));
    harness.click(Query::id("field"));
}

#[test]
fn arrows_follow_the_field_not_the_run_like_winui_text_box() {
    for editor in [Editor::Field, Editor::Area] {
        for text in ["אבג ab", "مرحبا ab", "123 אבג", "... مرحبا", "\u{200f}ab"] {
            let mut h = form_with_value(editor, Policy::Accept, text.into());
            h.key(VirtualKey::Home);
            for (at, ch) in text.char_indices() {
                h.key(shift(VirtualKey::Left));
                assert_eq!(field_selection(&h), 0..at + ch.len_utf8(), "{text}");
            }
            h.key(VirtualKey::Right);
            assert_eq!(field_selection(&h), 0..0);
            h.key(ctrl(VirtualKey::Left));
            let next = text.find(' ').map_or(text.len(), |at| at + 1);
            assert_eq!(field_selection(&h), next..next);
            h.key(ctrl(VirtualKey::Right));
            assert_eq!(field_selection(&h), 0..0);
        }
    }
}

#[test]
fn leading_controls_and_emoji_set_left_to_right_order_like_winui_text_box() {
    for editor in [Editor::Area, Editor::Field] {
        for text in [
            "\u{2067}א\u{2069}אבג",
            "\u{202b}אבג",
            "😀 אבג",
            "\u{301}אבג",
            "❤אבג",
        ] {
            let mut h = form_with_value(editor, Policy::Accept, "אבג".into());
            h.send(FormMessage::Set(text));
            h.key(VirtualKey::Home);
            h.key(VirtualKey::Left);
            assert_eq!(field_selection(&h), 0..0, "{text}");
        }
    }
}

#[test]
fn script_marks_and_arabic_digits_set_reading_order_like_winui_text_box() {
    for text in ["\u{5b0}abc", "\u{64b}abc", "١٢abc", "—אבג", "123\nאבג"] {
        let mut h = form_with_value(Editor::Area, Policy::Accept, text.into());
        h.key(ctrl(VirtualKey::Home));
        h.key(VirtualKey::Left);
        let next = text.chars().next().unwrap().len_utf8();
        assert_eq!(field_selection(&h), next..next, "{text}");
    }
}

#[test]
fn editing_the_first_strong_character_changes_direction_like_winui_text_box() {
    let mut h = form_with_value(Editor::Area, Policy::Accept, "aאבג\nab".into());
    h.key(VirtualKey::Home);
    h.key(VirtualKey::Delete);
    h.key(VirtualKey::Left);
    assert_eq!(field_selection(&h), 2..2);
    h.key(VirtualKey::Backspace);
    assert_eq!(value(&h), "בג\nab");
    h.key(ctrl(VirtualKey::End));
    h.key(VirtualKey::Right);
    assert_eq!(field_selection(&h), 6..6);
    h.key(letter(b'A'));
    h.type_text("123");
    h.key(VirtualKey::Right);
    assert_eq!(field_selection(&h), 2..2);
    h.send(FormMessage::Set("ab אבג"));
    h.key(VirtualKey::End);
    h.key(shift(VirtualKey::Left));
    assert_eq!(field_selection(&h), 7..9);
}

#[test]
fn enter_inserts_a_newline_and_vertical_moves_keep_the_column() {
    let mut harness = form(Editor::Area, Policy::Accept);
    harness.type_text("abcdef");
    harness.key(VirtualKey::Enter);
    harness.type_text("xy");
    harness.key(VirtualKey::Enter);
    harness.type_text("abcdefgh");
    assert_eq!(value(&harness), "abcdef\nxy\nabcdefgh");

    harness.key(VirtualKey::Up);
    assert_eq!(selection(&harness), (9, 9));
    harness.key(VirtualKey::Up);
    assert_eq!(selection(&harness), (6, 6));
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::Down);
    assert_eq!(selection(&harness), (18, 18));

    // Past the first or last line goes to the start or end of the text.
    for _ in 0..3 {
        harness.key(VirtualKey::Up);
    }
    assert_eq!(selection(&harness), (0, 0));
    harness.key(VirtualKey::Right);
    for _ in 0..3 {
        harness.key(shift(VirtualKey::Down));
    }
    assert_eq!(selection(&harness), (1, 18));
}

#[test]
fn single_line_fields_ignore_vertical_keys() {
    let mut harness = form(Editor::Field, Policy::Accept);
    harness.type_text("abc");
    harness.key(VirtualKey::Left);
    for key in [
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::PageUp,
        VirtualKey::PageDown,
    ] {
        harness.key(key);
        assert_eq!(selection(&harness), (2, 2), "{key:?}");
    }
    harness.key(VirtualKey::Enter);
    assert_eq!(value(&harness), "abc");
}

#[test]
fn typing_reports_each_edit_and_the_declaration_decides_the_text() {
    let mut harness = form(Editor::Field, Policy::Accept);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Next");
    harness.click(Query::id("field"));
    assert_eq!(harness.focused().unwrap().automation_id(), Some("field"));
    harness.type_text("ab");
    assert_eq!(value(&harness), "ab");
    assert_eq!(harness.component().changes, 2);
    assert_eq!(shown(&harness), "ab");
    assert_eq!(selection(&harness), (2, 2));
}

#[test]
fn rejected_edit_restores_text_and_caret() {
    let typed = || {
        let mut harness = form(Editor::Field, Policy::Digits);
        harness.type_text("12");
        harness.key(VirtualKey::Left);
        harness.type_text("a");
        harness
    };
    let mut harness = typed();
    assert_eq!(harness.component().changes, 3);
    assert_eq!(shown(&harness), "12");
    assert_eq!(field_selection(&harness), 1..1);

    // The rejected edit is not an undo step.
    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "");
}

#[test]
fn normalized_edit_keeps_the_caret() {
    let mut harness = form(Editor::Field, Policy::Upper);
    harness.type_text("ab");
    assert_eq!(shown(&harness), "AB");
    assert_eq!(field_selection(&harness), 2..2);

    let mut harness = form(Editor::Field, Policy::Upper);
    harness.type_text("abc");
    assert_eq!(value(&harness), "ABC");

    // Normalizing to text as long as the text before the edit is not a rejection.
    harness.key(shift(VirtualKey::Left));
    harness.type_text("d");
    assert_eq!(shown(&harness), "ABD");
    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "ABC");
}

#[test]
fn undo_and_redo_follow_text_the_app_changed() {
    let mut harness = form(Editor::Field, Policy::Short);
    harness.type_text("a\u{e9}\u{20ac}x");
    assert_eq!(shown(&harness), "a\u{e9}\u{20ac}");
    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "");
    harness.key(letter(b'Y'));
    assert_eq!(value(&harness), "a\u{e9}\u{20ac}");

    // The app also changes the results of undo and redo.
    harness.send(FormMessage::Set(""));
    harness.send(FormMessage::Policy(Policy::Accept));
    harness.type_text("ab");
    harness.key(VirtualKey::Backspace);
    harness.type_text("c");
    harness.send(FormMessage::Policy(Policy::Upper));
    let mut values = Vec::new();
    for letter_key in *b"ZZZYYY" {
        harness.key(letter(letter_key));
        values.push(shown(&harness));
    }
    assert_eq!(values, ["A", "AB", "", "AB", "A", "AC"]);

    harness.send(FormMessage::Set(""));
    harness.send(FormMessage::Policy(Policy::Accept));
    harness.type_text("abcde");
    harness.key(VirtualKey::Backspace);
    harness.send(FormMessage::Policy(Policy::Short));
    harness.key(letter(b'Z'));
    assert_eq!(shown(&harness), "abc");
    harness.key(letter(b'Y'));
    assert_eq!(shown(&harness), "abc");
    harness.key(letter(b'Z'));
    harness.key(letter(b'Z'));
    assert_eq!(shown(&harness), "");
}

#[test]
fn undo_coalesces_typing_and_external_changes_clear_history() {
    let mut harness = form(Editor::Field, Policy::Accept);
    harness.type_text("abc");
    harness.key(VirtualKey::Backspace);
    harness.key(VirtualKey::Backspace);
    assert_eq!(value(&harness), "a");

    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "abc");
    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "");
    harness.key(letter(b'Y'));
    assert_eq!(value(&harness), "abc");

    // Undo restores the selection the edit replaced, and redo the caret after it.
    harness.key(VirtualKey::End);
    harness.key(shift(VirtualKey::Left));
    harness.key(shift(VirtualKey::Left));
    harness.type_text("x");
    assert_eq!(value(&harness), "ax");
    harness.key(letter(b'Z'));
    assert_eq!(
        (shown(&harness), selection(&harness)),
        ("abc".into(), (3, 1))
    );
    harness.key(letter(b'Y'));
    assert_eq!(
        (shown(&harness), selection(&harness)),
        ("ax".into(), (2, 2))
    );

    harness.send(FormMessage::Set("xyz"));
    let changes = harness.component().changes;
    harness.key(letter(b'Z'));
    assert_eq!(value(&harness), "xyz");
    assert_eq!(harness.component().changes, changes);
}

#[test]
fn editing_at_the_end_of_a_large_unicode_document() {
    let prefix = "東京 e\u{301} שלום\r\nمرحبا 👩‍💻\n".repeat(6000);
    let word = "漢".repeat(4096);
    let last = "終e\u{301}👩‍💻";
    let original = format!("{prefix}{word}\r\n{last}");
    let mut harness = form_with_value(Editor::Area, Policy::Accept, original.clone());

    harness.key(ctrl(VirtualKey::End));
    let end = original.len();
    assert_eq!(field_selection(&harness), end..end);
    let start = end - last.len();
    let newline = start - "\r\n".len();
    for offset in [end - "👩‍💻".len(), start + "終".len(), start, newline] {
        harness.key(shift(VirtualKey::Left));
        assert_eq!(selection(&harness), (end, offset));
        assert_eq!(field_selection(&harness), offset..end);
    }
    harness.type_text("語");
    assert!(harness.component().value == format!("{prefix}{word}語"));
    harness.key(letter(b'Z'));
    assert!(harness.component().value == original);
    assert_eq!(selection(&harness), (end, newline));

    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::Home);
    assert_eq!(field_selection(&harness), start..start);
    harness.key(ctrl(VirtualKey::Left));
    assert_eq!(field_selection(&harness), prefix.len()..prefix.len());
    harness.key(ctrl(VirtualKey::Right));
    assert_eq!(field_selection(&harness), start..start);
}

#[test]
fn deletion_removes_whole_clusters_and_words() {
    let mut harness = form(Editor::Field, Policy::Accept);
    harness.send(FormMessage::Set("ae\u{301}\u{1f44d}"));
    harness.key(VirtualKey::End);
    harness.key(VirtualKey::Backspace);
    assert_eq!(value(&harness), "ae\u{301}");
    harness.key(VirtualKey::Backspace);
    assert_eq!(value(&harness), "a");

    harness.send(FormMessage::Set("one two"));
    harness.key(VirtualKey::End);
    harness.key(ctrl(VirtualKey::Backspace));
    assert_eq!(value(&harness), "one ");
}

#[test]
fn selection_and_clipboard() {
    let selected = || {
        let mut harness = form(Editor::Field, Policy::Accept);
        harness.type_text("hello world");
        harness.key(VirtualKey::Home);
        for _ in 0..5 {
            harness.key(shift(VirtualKey::Right));
        }
        harness
    };
    let mut harness = selected();
    harness.key(letter(b'C'));
    assert_eq!(clipboard(&mut harness), "hello");

    // Typing replaces the selection.
    let mut harness = selected();
    harness.type_text("J");
    assert_eq!(value(&harness), "J world");

    harness.key(letter(b'A'));
    harness.key(letter(b'X'));
    assert_eq!(value(&harness), "");
    assert_eq!(clipboard(&mut harness), "J world");

    // A single-line field pastes only the first line.
    copy(&mut harness, "one\ntwo");
    harness.key(letter(b'V'));
    assert_eq!(value(&harness), "one");
}

#[test]
fn password_fields_move_over_the_whole_text_by_word() {
    let mut harness = form(Editor::Password, Policy::Accept);
    harness.type_text("a\u{e9} b");
    assert_eq!(value(&harness), "a\u{e9} b");

    harness.key(VirtualKey::Left);
    assert_eq!(selection(&harness), (4, 4));
    harness.key(ctrl(VirtualKey::Left));
    assert_eq!(selection(&harness), (0, 0));
    harness.key(ctrl(VirtualKey::Right));
    assert_eq!(selection(&harness), (5, 5));
    harness.key(ctrl(VirtualKey::Backspace));
    assert_eq!(value(&harness), "");
}

#[test]
fn password_fields_do_not_copy_or_cut_but_paste() {
    let mut harness = form(Editor::Password, Policy::Accept);
    harness.type_text("secret");
    copy(&mut harness, "kept");
    harness.key(letter(b'A'));
    harness.key(letter(b'C'));
    harness.key(letter(b'X'));
    assert_eq!(value(&harness), "secret");
    harness.key(letter(b'V'));
    assert_eq!(value(&harness), "kept");
}

#[test]
fn password_fields_round_select_requests_as_other_fields_do() {
    let mut harness = form(Editor::Password, Policy::Accept);
    harness.type_text("\u{e9}b");
    harness.send(FormMessage::Select(1..100));
    let selection = harness.component().selection.unwrap();
    assert_eq!(selection.range(), 0..3);
}
