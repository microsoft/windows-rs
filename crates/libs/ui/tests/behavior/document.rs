use super::*;

/// A text area in a 200 DIP scroll view that accepts every edit, above a button.
struct Notes {
    value: Rope,
}

#[derive(Clone)]
enum NotesMessage {
    Changed(Rope),
    Set(String),
}

impl Component for Notes {
    type Message = NotesMessage;

    fn update(&mut self, message: NotesMessage, _: &mut Context<Self>) {
        match message {
            NotesMessage::Changed(value) => self.value = value,
            NotesMessage::Set(value) => self.value = value.into(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let area = text_area(self.value.clone()).on_change(cx.callback(NotesMessage::Changed));
        column()
            .child(scroll_view(area).height(Length::Fixed(200.0)))
            .child(button("Next"))
            .into()
    }
}

/// The notes in a 300 by 300 window, with the text area clicked to focus it.
fn notes() -> Harness<Notes> {
    let mut harness = Harness::new(Notes { value: Rope::new() }).size(300.0, 300.0);
    harness.click(Query::role(Role::Edit));
    assert!(harness.find(Query::role(Role::Edit)).is_focused());
    harness
}

fn value(harness: &Harness<Notes>) -> String {
    harness.component().value.to_string()
}

/// The caret's byte offset, with nothing selected.
#[track_caller]
fn caret(harness: &mut Harness<Notes>) -> usize {
    let selection = harness.find(Query::role(Role::Edit)).selection().unwrap();
    assert!(selection.is_empty(), "{selection:?}");
    selection.end
}

#[test]
fn word_and_cluster_moves_cross_paragraphs() {
    let mut harness = notes();
    harness.type_text("one");
    harness.key(VirtualKey::Enter);
    harness.key(VirtualKey::Enter);
    harness.type_text("  two");
    assert_eq!(value(&harness), "one\n\n  two");
    assert_eq!(caret(&mut harness), 10);

    let ctrl = |harness: &mut Harness<Notes>, key: VirtualKey| {
        harness.key(Shortcut::new(key).ctrl());
        caret(harness)
    };
    assert_eq!(ctrl(&mut harness, VirtualKey::Left), 7);
    assert_eq!(ctrl(&mut harness, VirtualKey::Left), 0);
    assert_eq!(ctrl(&mut harness, VirtualKey::Right), 7);
    assert_eq!(ctrl(&mut harness, VirtualKey::Right), 10);

    // A word and a space run, each longer than one segmentation window.
    harness.type_text(&format!(" {}{}b", "a".repeat(200), " ".repeat(100)));
    assert_eq!(caret(&mut harness), 312);
    assert_eq!(ctrl(&mut harness, VirtualKey::Left), 311);
    assert_eq!(ctrl(&mut harness, VirtualKey::Left), 11);
    assert_eq!(ctrl(&mut harness, VirtualKey::Right), 311);
    harness.key(VirtualKey::End);
    for _ in 0..302 {
        harness.key(VirtualKey::Backspace);
    }
    assert_eq!(value(&harness), "one\n\n  two");

    harness.key(Shortcut::new(VirtualKey::Home).ctrl());
    for expected in [1, 2, 3, 4, 5] {
        harness.key(VirtualKey::Right);
        assert_eq!(caret(&mut harness), expected);
    }
    harness.key(VirtualKey::Left);
    harness.key(VirtualKey::Backspace);
    assert_eq!(value(&harness), "one\n  two");
}

#[test]
fn text_areas_rewrap_when_their_width_changes() {
    let mut harness = notes();
    // Taller than the scroll view at both widths, which the area fills when its lines do not.
    let text = "word ".repeat(120);
    harness.send(NotesMessage::Set(text.clone()));
    let area = harness.find(Query::role(Role::Edit));
    assert_eq!(area.text(), Some(text.as_str()));
    assert!(area.bounds().height() > 200.0, "{area:?}");
    let wide = area.bounds();

    // Narrower, the same text wraps to more lines, so the area is taller.
    let harness = harness.size(150.0, 300.0);
    let narrow = harness.find(Query::role(Role::Edit)).bounds();
    assert!(narrow.width() < wide.width(), "{narrow:?} {wide:?}");
    assert!(narrow.height() > wide.height(), "{narrow:?} {wide:?}");
}
