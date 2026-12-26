//! Find checks on IME composition, the host's composition cancel requests, and the internal
//! `FieldState` selection. The rest are in `tests/behavior/find.rs`.

// Replacements take a list of ranges.
#![allow(clippy::single_range_in_vec_init)]

use super::*;

/// A text area that the application searches, beside a query field that holds focus.
struct Finder {
    value: Rope,
}

#[derive(Clone)]
enum FinderMessage {
    Changed(Rope),
    Select(&'static str, Range<usize>),
    Replace(Vec<Range<usize>>, &'static str),
    Focus(&'static str),
}

impl Component for Finder {
    type Message = FinderMessage;

    fn update(&mut self, message: FinderMessage, cx: &mut Context<Self>) {
        match message {
            FinderMessage::Changed(value) => self.value = value,
            FinderMessage::Select(id, range) => cx.select_text(id, range),
            FinderMessage::Replace(ranges, text) => cx.replace_text("editor", ranges, text),
            FinderMessage::Focus(id) => cx.focus(id),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let editor = text_area(self.value.clone()).on_change(cx.callback(FinderMessage::Changed));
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
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let query = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(query.left + 2.0, query.top + 2.0));
    ui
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

fn focus_editor(ui: &mut Ui<Finder>) {
    let id = editor_id(ui);
    let bounds = ui.root(MAIN).find(id).unwrap().bounds;
    click_at(ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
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
    let owner = ui.text_input(MAIN).unwrap().editor;
    // Moving focus away would commit the composition, before the text requests apply.
    ui.queue(FinderMessage::Focus("query"));
    ui.queue(FinderMessage::Select("editor", 0..0));
    ui.queue(FinderMessage::Replace(vec![3..4], "Z"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [(MAIN, owner)]);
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
    let owner = ui.text_input(MAIN).unwrap().editor;
    ui.queue(FinderMessage::Select("editor", 0..1));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [(MAIN, owner)]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "one");
    assert_eq!(editor(&mut ui).editing().selection(), 0..1);
    assert!(editor(&mut ui).composition.is_none());

    compose(&mut ui, "x");
    ui.queue(FinderMessage::Replace(vec![1..3], "ld"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [(MAIN, owner)]);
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
