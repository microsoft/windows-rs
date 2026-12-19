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
    Focus(&'static str),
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
            FinderMessage::Focus(id) => cx.focus(id),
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

/// Composes `text` in the focused field, with the caret at its end.
fn compose(ui: &mut Ui<Finder>, text: &str) {
    let text = text.to_string();
    let cursor = text.len();
    send(ui, Event::Compose { text, cursor });
}

#[test]
fn every_request_in_an_update_names_text_without_the_composition() {
    let mut ui = finder("abcd");
    focus_editor(&mut ui);
    for _ in 0..2 {
        key(&mut ui, VirtualKey::Right, false);
    }
    compose(&mut ui, "xy");
    // Moving focus away would commit the composition, before the text requests apply.
    ui.queue(FinderMessage::Focus("query"));
    ui.queue(FinderMessage::Select("editor", 0..0));
    ui.queue(FinderMessage::Replace(vec![3..4], "Z"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "abcZ");
}

#[test]
fn a_request_to_a_composing_field_discards_and_cancels_the_composition() {
    let mut ui = finder("one");
    focus_editor(&mut ui);

    // The component's text never held the composition, so its ranges name text without it.
    // Focus stays in the field, so only the request tells the host to discard the IME's
    // composition, which would otherwise be committed again.
    compose(&mut ui, "x");
    ui.queue(FinderMessage::Select("editor", 0..1));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "one");
    assert_eq!(editor(&mut ui).selection(), 0..1);
    assert!(editor(&mut ui).composition.is_none());

    compose(&mut ui, "x");
    ui.queue(FinderMessage::Replace(vec![1..3], "ld"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert!(ui.resolve_requests().is_none());
    assert_eq!(ui.component().value, "old");

    // A request without a composition cancels nothing.
    ui.queue(FinderMessage::Select("editor", 0..1));
    ui.update();
    assert!(ui.resolve_requests().unwrap().cancel.is_empty());
}

#[test]
fn undoing_a_replacement_restores_the_selection() {
    let mut ui = finder("one two one two one");
    focus_editor(&mut ui);
    request(&mut ui, FinderMessage::Select("editor", 4..7));
    request(
        &mut ui,
        FinderMessage::Replace(vec![0..3, 8..11, 16..19], "1"),
    );
    ctrl(&mut ui, b'Z');
    assert_eq!(editor(&mut ui).selection(), 4..7);
    ctrl(&mut ui, b'Y');
    assert_eq!(editor(&mut ui).selection(), 13..13);
}

#[test]
fn a_rejected_replacement_keeps_the_caret() {
    let mut ui = finder("one one");
    focus_editor(&mut ui);
    type_editor(&mut ui, "x");
    ui.component_mut().reject = true;
    request(&mut ui, FinderMessage::Replace(vec![1..4, 5..8], "two"));
    assert_eq!(editor(&mut ui).selection(), 1..1);
}

fn type_editor(ui: &mut Ui<Finder>, text: &str) {
    for ch in text.chars() {
        send(ui, Event::Char(ch));
    }
}

#[test]
fn shortening_the_value_clamps_the_caret() {
    let mut ui = finder("abc");
    focus_editor(&mut ui);
    type_editor(&mut ui, "z");
    request(&mut ui, FinderMessage::Set(""));
    assert_eq!(editor(&mut ui).selection(), 0..0);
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
