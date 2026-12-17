// Selections are ranges, and a reversed range is one of the cases tested.
#![allow(clippy::single_range_in_vec_init, clippy::reversed_empty_ranges)]

use super::*;

/// A text area that the application searches, beside a query field that holds focus.
struct Finder {
    value: Rope,
    /// Keeps the value when the text area reports a change.
    reject: bool,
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
    Replace(Vec<Range<usize>>, &'static str),
    Set(&'static str),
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
                self.selections.push(selection.range());
                self.last = Some(selection);
            }
            FinderMessage::Select(id, range) => cx.select_text(id, range),
            FinderMessage::Replace(ranges, text) => cx.replace_text("editor", ranges, text),
            FinderMessage::Set(value) => self.value = value.into(),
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
fn finder(value: &str) -> Ui<Finder> {
    let mut ui = new_ui(Finder {
        value: value.into(),
        reject: false,
        selections: Vec::new(),
        last: None,
        changes: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let query = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(query.left + 2.0, query.top + 2.0));
    ui
}

/// Delivers a message and settles its requests as the host does.
fn request(ui: &mut Ui<Finder>, message: FinderMessage) {
    ui.queue(message);
    ui.update();
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
}

fn editor(ui: &mut Ui<Finder>) -> &FieldState {
    ui.prepare();
    let id = editor_id(ui);
    match &ui.root(MAIN).find(id).unwrap().kind {
        NodeKind::TextField(field) => field,
        _ => panic!(),
    }
}

fn editor_id(ui: &Ui<Finder>) -> NodeId {
    let mut found = None;
    ui.root(MAIN).children[1].visit(&mut |node| {
        if let NodeKind::TextField(_) = node.kind {
            found = Some(node.id);
        }
    });
    found.unwrap()
}

fn scroll_offset(ui: &Ui<Finder>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    offset.unwrap()
}

fn ctrl(ui: &mut Ui<Finder>, letter: u8) {
    send(
        ui,
        Event::KeyDown {
            key: VirtualKey::Letter(letter),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
}

fn focus_editor(ui: &mut Ui<Finder>) {
    let id = editor_id(ui);
    let bounds = ui.root(MAIN).find(id).unwrap().bounds;
    click_at(ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
    ui.component_mut().selections.clear();
}

#[test]
fn select_text_selects_and_reveals_the_range_without_moving_focus() {
    let text = "line\n".repeat(40) + "needle";
    let mut ui = finder(&text);
    let query = ui.window(MAIN).input.focused();
    let start = text.len() - "needle".len();
    request(&mut ui, FinderMessage::Select("editor", start..text.len()));
    assert_eq!(editor(&mut ui).selection(), start..text.len());
    assert!(scroll_offset(&ui) > 0.0);
    assert_eq!(ui.window(MAIN).input.focused(), query);
    // Both ends of the range are one report.
    assert_eq!(ui.component().selections, [start..text.len()]);

    // Scrolling up to a range of two lines shows both, not only the line with the caret.
    request(
        &mut ui,
        FinderMessage::Select("editor", 0.."line\nline".len()),
    );
    assert_eq!(scroll_offset(&ui), 0.0);

    // Offsets round down to character boundaries and clamp to the end.
    let mut ui = finder("aé");
    request(&mut ui, FinderMessage::Select("editor", 2..9));
    assert_eq!(editor(&mut ui).selection(), 1..3);

    // A request for no field, or a field's selection again, reports nothing.
    request(&mut ui, FinderMessage::Select("missing", 0..1));
    request(&mut ui, FinderMessage::Select("editor", 1..3));
    assert_eq!(editor(&mut ui).selection(), 1..3);
    assert_eq!(ui.component().selections, [1..3]);
}

#[test]
fn a_request_to_a_composing_field_commits_and_cancels_the_composition() {
    let mut ui = finder("one");
    focus_editor(&mut ui);
    let compose = |ui: &mut Ui<Finder>| {
        send(
            ui,
            Event::Compose {
                text: "x".to_string(),
                cursor: 1,
            },
        );
    };

    // Focus stays in the field, so only the request tells the host to discard the IME's
    // composition, which would otherwise be committed again.
    compose(&mut ui);
    ui.queue(FinderMessage::Select("editor", 0..1));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "xone");
    assert_eq!(editor(&mut ui).selection(), 0..1);

    compose(&mut ui);
    ui.queue(FinderMessage::Replace(vec![1..4], "two"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert!(ui.resolve_requests().is_none());

    // A request without a composition cancels nothing.
    ui.queue(FinderMessage::Select("editor", 0..1));
    ui.update();
    assert!(ui.resolve_requests().unwrap().cancel.is_empty());
}

#[test]
fn replace_text_is_one_undo_step_leaving_the_caret_after_the_last_range() {
    let mut ui = finder("one two one two one");
    focus_editor(&mut ui);
    request(&mut ui, FinderMessage::Select("editor", 4..7));
    request(
        &mut ui,
        FinderMessage::Replace(vec![0..3, 8..11, 16..19], "1"),
    );
    assert_eq!(ui.component().value, "1 two 1 two 1");
    assert_eq!(ui.component().changes, 1);
    assert_eq!(editor(&mut ui).selection(), 13..13);
    assert_eq!(ui.component().selections, [4..7, 13..13]);

    ctrl(&mut ui, b'Z');
    assert_eq!(ui.component().value, "one two one two one");
    assert_eq!(editor(&mut ui).selection(), 4..7);
    ctrl(&mut ui, b'Y');
    assert_eq!(ui.component().value, "1 two 1 two 1");
    assert_eq!(editor(&mut ui).selection(), 13..13);
    ctrl(&mut ui, b'Z');
    assert_eq!(ui.component().value, "one two one two one");
}

#[test]
fn replace_text_skips_ranges_out_of_order_and_ranges_already_replaced() {
    let mut ui = finder("abcdef");
    // The second range overlaps the first and the third is reversed.
    request(
        &mut ui,
        FinderMessage::Replace(vec![1..3, 2..4, 5..4, 4..5], "-"),
    );
    assert_eq!(ui.component().value, "a-d-f");
    assert_eq!(editor(&mut ui).selection(), 4..4);

    // Ranges that already hold the text change nothing and report nothing.
    let changes = ui.component().changes;
    let reported = ui.component().selections.len();
    request(&mut ui, FinderMessage::Replace(vec![1..2, 3..4], "-"));
    assert_eq!(ui.component().changes, changes);
    assert_eq!(ui.component().selections.len(), reported);

    // A range past the end is clamped to it.
    request(&mut ui, FinderMessage::Replace(vec![4..99], "!"));
    assert_eq!(ui.component().value, "a-d-!");
}

#[test]
fn a_rejected_replacement_leaves_nothing_to_undo() {
    let mut ui = finder("one one");
    focus_editor(&mut ui);
    type_editor(&mut ui, "x");
    assert_eq!(ui.component().value, "xone one");
    ui.component_mut().reject = true;
    request(&mut ui, FinderMessage::Replace(vec![1..4, 5..8], "two"));
    assert_eq!(ui.component().changes, 2);
    assert_eq!(editor(&mut ui).text, "xone one");
    assert_eq!(editor(&mut ui).selection(), 1..1);

    // Undo reverts the typing, not the rejected replacement.
    ui.component_mut().reject = false;
    ctrl(&mut ui, b'Z');
    assert_eq!(ui.component().value, "one one");
}

fn type_editor(ui: &mut Ui<Finder>, text: &str) {
    for ch in text.chars() {
        send(ui, Event::Char(ch));
    }
}

#[test]
fn on_select_reports_input_once_per_change_and_not_declarations() {
    let mut ui = finder("abc");
    focus_editor(&mut ui);
    key(&mut ui, VirtualKey::End, true);
    assert_eq!(ui.component().selections, [0..3]);
    // A key that does not move the selection reports nothing.
    key(&mut ui, VirtualKey::End, true);
    assert_eq!(ui.component().selections, [0..3]);
    type_editor(&mut ui, "z");
    assert_eq!(ui.component().selections, [0..3, 1..1]);

    // The application shortens the text, which clamps the caret without a report.
    request(&mut ui, FinderMessage::Set(""));
    assert_eq!(editor(&mut ui).selection(), 0..0);
    assert_eq!(ui.component().selections, [0..3, 1..1]);
}

#[test]
fn on_select_reports_the_caret_of_a_backward_selection() {
    let mut ui = finder("abc");
    focus_editor(&mut ui);
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Left, true);
    key(&mut ui, VirtualKey::Left, true);
    let last = ui.component().last.unwrap();
    assert_eq!((last.anchor, last.caret), (3, 1));
    assert_eq!(last.range(), 1..3);

    // Reversing direction through the anchor keeps it.
    key(&mut ui, VirtualKey::Right, true);
    key(&mut ui, VirtualKey::Right, true);
    key(&mut ui, VirtualKey::Right, true);
    assert_eq!(
        ui.component().last,
        Some(TextSelection {
            anchor: 3,
            caret: 3
        })
    );
    key(&mut ui, VirtualKey::Home, true);
    assert_eq!(
        ui.component().last,
        Some(TextSelection {
            anchor: 3,
            caret: 0
        })
    );
}

#[test]
fn an_unfocused_field_paints_its_selection() {
    let mut ui = finder("WWWWWWWW");
    let id = editor_id(&ui);
    let bounds = ui.root(MAIN).find(id).unwrap().bounds;
    // Between the padding and the glyphs, below the text's top.
    let x = (bounds.left + Metrics::STANDARD.field_padding_x + 1.0) as u32;
    let y = (bounds.top + Metrics::STANDARD.field_padding_y + 1.0) as u32;
    let [before] = colors(&mut ui, [(x, y)]);
    request(&mut ui, FinderMessage::Select("editor", 0..8));
    let [after] = colors(&mut ui, [(x, y)]);
    assert_ne!(before, after);
}
