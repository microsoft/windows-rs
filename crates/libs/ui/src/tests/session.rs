//! Text session checks the public testing harness cannot express: the selection, IME
//! composition, and laid-out text a session keeps, which node holds it, and rows a list builds
//! while a window has no area. The rest are in `tests/behavior/session.rs`.

use super::*;

/// Documents shown one at a time in one text area, each with its own session.
struct Docs {
    docs: Vec<(Rope, TextSession)>,
    shown: Option<usize>,
    /// Places the editor in another parent, so its node is replaced.
    moved: bool,
    /// Declares a second text area with the shown document's session before the editor.
    twin: bool,
}

#[derive(Clone)]
enum DocsMessage {
    Edit(Rope),
    Show(Option<usize>),
    Set(usize, &'static str),
    Move,
    Twin(bool),
    Forget(usize),
    Focus,
}

impl Component for Docs {
    type Message = DocsMessage;

    fn update(&mut self, message: DocsMessage, cx: &mut Context<Self>) {
        match message {
            DocsMessage::Edit(text) => self.docs[self.shown.unwrap()].0 = text,
            DocsMessage::Focus => cx.focus("editor"),
            DocsMessage::Show(shown) => self.shown = shown,
            DocsMessage::Set(index, text) => self.docs[index].0 = text.into(),
            DocsMessage::Move => self.moved = !self.moved,
            DocsMessage::Twin(twin) => self.twin = twin,
            DocsMessage::Forget(index) => self.docs[index].1 = TextSession::new(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut root = column();
        if let Some(shown) = self.shown {
            let (text, session) = &self.docs[shown];
            if self.twin {
                let twin = text_field(text.clone()).session(session).id("twin");
                root = root.child(twin.key(Key(1)));
            }
            let editor = scroll_view(
                text_area(text.clone())
                    .session(session)
                    .id("editor")
                    .on_change(cx.callback(DocsMessage::Edit)),
            )
            .height(Length::Fixed(80.0));
            root = if self.moved {
                root.child(column().child(editor))
            } else {
                root.child(editor)
            };
        }
        root.into()
    }
}

fn docs(texts: &[&str]) -> Ui<Docs> {
    let mut ui = new_ui(Docs {
        docs: texts
            .iter()
            .map(|text| (Rope::from(text.to_string()), TextSession::new()))
            .collect(),
        shown: Some(0),
        moved: false,
        twin: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn message(ui: &mut Ui<Docs>, message: DocsMessage) {
    ui.queue(message);
    settle(ui);
}

/// Delivers queued messages and settles their requests as the host does.
fn settle(ui: &mut Ui<impl Component>) {
    ui.update();
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
    present(ui);
}

fn node<'a>(ui: &'a Ui<Docs>, tag: &str) -> &'a Node {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(tag) {
            found = Some(node.id);
        }
    });
    ui.root(MAIN).find(found.unwrap()).unwrap()
}

fn field<'a>(ui: &'a Ui<Docs>, tag: &str) -> &'a FieldState {
    match &node(ui, tag).kind {
        NodeKind::TextField(field) => field,
        _ => panic!(),
    }
}

fn offset(ui: &Ui<Docs>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(view) = &node.kind {
            offset = Some(view.scroll.offset);
        }
    });
    offset.unwrap()
}

fn focus(ui: &mut Ui<Docs>, tag: &str) {
    let bounds = node(ui, tag).bounds;
    click_at(ui, Vector2::new(bounds.left + 2.0, bounds.top + 2.0));
}

fn ctrl(ui: &mut Ui<Docs>, key: VirtualKey) {
    send(
        ui,
        Event::KeyDown {
            key,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(ui);
}

fn type_text(ui: &mut Ui<Docs>, text: &str) {
    for ch in text.chars() {
        send(ui, Event::Char(ch));
    }
    present(ui);
}

fn text(ui: &Ui<Docs>, index: usize) -> String {
    ui.component().docs[index].0.to_string()
}

#[test]
fn switching_sessions_keeps_each_documents_history_selection_and_scroll() {
    let long = "line\n".repeat(40);
    let mut ui = docs(&[&long, "short"]);
    focus(&mut ui, "editor");
    let editor = ui.window(MAIN).input.focused();
    ctrl(&mut ui, VirtualKey::End);
    type_text(&mut ui, "x");
    let scrolled = offset(&ui);
    assert!(scrolled > 0.0);
    let painted = field(&ui, "editor").document().unwrap().clone();

    // The other document starts at its own state, in the same field, which keeps focus.
    message(&mut ui, DocsMessage::Show(Some(1)));
    assert_eq!(ui.window(MAIN).input.focused(), editor);
    assert_eq!(field(&ui, "editor").editing.selection(), 0..0);
    assert_eq!(offset(&ui), 0.0);
    ctrl(&mut ui, VirtualKey::End);
    type_text(&mut ui, "y");
    assert_eq!(text(&ui, 1), "shorty");

    // Back again: selection, scroll, undo, and the laid-out text are the first document's.
    message(&mut ui, DocsMessage::Show(Some(0)));
    let end = long.len() + 1;
    assert_eq!(field(&ui, "editor").editing.selection(), end..end);
    assert_eq!(offset(&ui), scrolled);
    assert!(Rc::ptr_eq(
        field(&ui, "editor").document().unwrap(),
        &painted
    ));
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), long);
    assert_eq!(text(&ui, 1), "shorty");

    message(&mut ui, DocsMessage::Show(Some(1)));
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 1), "short");
    assert_eq!(text(&ui, 0), long);

    // Focusing the text area shows its caret, not its first line.
    message(&mut ui, DocsMessage::Show(Some(0)));
    assert_eq!(offset(&ui), scrolled);
    message(&mut ui, DocsMessage::Focus);
    assert_eq!(offset(&ui), scrolled);
}

#[test]
fn a_session_outlives_its_field_and_follows_it_to_another_node() {
    let mut ui = docs(&["one"]);
    focus(&mut ui, "editor");
    type_text(&mut ui, "a");
    let painted = field(&ui, "editor").document().unwrap().clone();

    // Not declared, then declared in another parent: a new node takes the same state and the
    // same laid-out text.
    message(&mut ui, DocsMessage::Show(None));
    message(&mut ui, DocsMessage::Show(Some(0)));
    message(&mut ui, DocsMessage::Move);
    assert_eq!(field(&ui, "editor").editing.selection(), 1..1);
    assert!(Rc::ptr_eq(
        field(&ui, "editor").document().unwrap(),
        &painted
    ));
    focus(&mut ui, "editor");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "one");

    // A text the application changed while the session was hidden starts a new history, as it
    // does while shown; the selection is clamped to it.
    ctrl(&mut ui, VirtualKey::End);
    message(&mut ui, DocsMessage::Show(None));
    message(&mut ui, DocsMessage::Set(0, "n"));
    message(&mut ui, DocsMessage::Show(Some(0)));
    assert_eq!(field(&ui, "editor").editing.selection(), 1..1);
    focus(&mut ui, "editor");
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "n");

    // A new session has none of the old one's state.
    type_text(&mut ui, "b");
    message(&mut ui, DocsMessage::Forget(0));
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "bn");
}

#[test]
fn a_session_declared_twice_is_held_by_the_first_field() {
    let mut ui = docs(&["one"]);
    focus(&mut ui, "editor");
    ctrl(&mut ui, VirtualKey::End);
    type_text(&mut ui, "a");

    // The twin is declared first, so it takes the history and the editor starts again,
    // discarding the composition that belonged to the history. The editor's node is kept, since
    // the twin is keyed.
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    let before = ui.text_input(MAIN).unwrap().editor;
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(field(&ui, "twin").editing.selection(), 4..4);
    assert_eq!(field(&ui, "editor").editing.selection(), 0..0);
    assert!(field(&ui, "editor").composition.is_none());
    assert_ne!(ui.text_input(MAIN).unwrap().editor, before);
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "onea");
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(field(&ui, "editor").editing.selection(), 0..0);

    // Once the twin is gone, the editor is the first field and takes the session's state,
    // discarding the composition it had in its own.
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    let before = ui.text_input(MAIN).unwrap().editor;
    message(&mut ui, DocsMessage::Twin(false));
    assert!(field(&ui, "editor").composition.is_none());
    assert_ne!(ui.text_input(MAIN).unwrap().editor, before);
    assert_eq!(field(&ui, "editor").editing.selection(), 4..4);
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "one");
}

#[test]
fn a_single_line_field_does_not_show_the_wrapped_layout_of_a_session() {
    let long = "word ".repeat(30);
    let mut ui = docs(&[&long]);
    assert!(field(&ui, "editor").document().unwrap().lines().len() > 1);
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(field(&ui, "twin").document().unwrap().lines().len(), 1);
}

#[test]
fn a_session_rebuilds_the_display_when_the_next_field_changes_masking() {
    let session = TextSession::new();
    let mut ids = Ids::default();
    for password in [false, true, false] {
        let field = text_field("abc").session(&session);
        let field = if password { field.password() } else { field };
        let mut node = reconcile(None, field.into(), &mut ids, Scope::DEFAULT);
        let NodeKind::TextField(field) = &mut node.kind else {
            panic!()
        };
        let shown = field.display(&TextSystem);
        let expected = if password {
            "\u{25cf}\u{25cf}\u{25cf}"
        } else {
            "abc"
        };
        assert_eq!(shown.text(), expected);
    }
}

#[test]
fn switching_sessions_discards_a_composition() {
    let mut ui = docs(&["one", "two"]);
    focus(&mut ui, "editor");
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    let before = ui.text_input(MAIN).unwrap().editor;
    message(&mut ui, DocsMessage::Show(Some(1)));
    assert!(field(&ui, "editor").composition.is_none());
    let after = ui.text_input(MAIN).unwrap().editor;
    // The host cancels the IME's composition when the generation changes.
    assert_eq!(before.0, after.0);
    assert_ne!(before.1, after.1);
    assert_eq!(text(&ui, 0), "one");
    assert_eq!(text(&ui, 1), "two");

    // The layout the session kept was drawn with the composition, which is not part of the text.
    present(&mut ui);
    send(
        &mut ui,
        Event::Compose {
            text: "y".to_string(),
            cursor: 1,
        },
    );
    present(&mut ui);
    message(&mut ui, DocsMessage::Show(Some(0)));
    message(&mut ui, DocsMessage::Show(Some(1)));
    let display = field(&ui, "editor").document().unwrap().clone();
    assert_eq!(display.text().to_string(), "two");
}

/// Rows of fields, each with its own session, reconciled during layout.
struct Rows {
    texts: Vec<Rope>,
    sessions: Vec<TextSession>,
    selections: Vec<usize>,
    count: usize,
    /// A field in the list's header, which is reconciled with the view, and whether a field
    /// before the list also declares its session.
    header: Option<(TextSession, bool)>,
}

#[derive(Clone)]
enum RowsMessage {
    Edit(usize, Rope),
    Count(usize),
    Before(bool),
    /// Removes the rows and shows the first row's text and session in the header.
    Promote,
    /// Selects the first character of a row's text through its session.
    Select(usize),
    Selected(usize),
    Replace(TextTarget),
    /// Swaps the first two rows' texts and sessions.
    Swap,
}

impl Component for Rows {
    type Message = RowsMessage;

    fn update(&mut self, message: RowsMessage, cx: &mut Context<Self>) {
        match message {
            RowsMessage::Select(index) => cx.select_text(&self.sessions[index], 0..1),
            RowsMessage::Selected(index) => self.selections.push(index),
            RowsMessage::Replace(target) => cx.replace_text(target, vec![0..1, 2..3], "X"),
            RowsMessage::Swap => {
                self.texts.swap(0, 1);
                self.sessions.swap(0, 1);
            }
            // Rows sharing a session show the same text.
            RowsMessage::Edit(index, text) => {
                for row in 0..self.texts.len() {
                    if TextSession::same(Some(&self.sessions[row]), Some(&self.sessions[index])) {
                        self.texts[row] = text.clone();
                    }
                }
            }
            RowsMessage::Count(count) => self.count = count,
            RowsMessage::Before(before) => self.header.as_mut().unwrap().1 = before,
            RowsMessage::Promote => {
                self.count = 0;
                self.header = Some((self.sessions[0].clone(), false));
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut list = cx
            .list(self.count, 40.0, |this: &Self, index, cx| {
                text_field(this.texts[index].clone())
                    .session(&this.sessions[index])
                    .on_change(cx.callback(move |text| RowsMessage::Edit(index, text)))
                    .on_select(cx.callback(move |_| RowsMessage::Selected(index)))
                    .into()
            })
            .id("rows")
            .height(Length::Fill(1.0));
        let mut root = column();
        if let Some((session, before)) = &self.header {
            if *before {
                root = root.child(text_field("header").session(session).id("before"));
            }
            let text = match self.sessions.first() {
                Some(first) if TextSession::same(Some(first), Some(session)) => {
                    self.texts[0].clone()
                }
                _ => "header".into(),
            };
            list = list.header(text_field(text).session(session).id("header"));
        }
        root.child(list).into()
    }
}

#[test]
fn a_session_in_a_removed_list_row_goes_to_the_header() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("row".to_string())],
        sessions: vec![TextSession::new()],
        selections: Vec::new(),
        count: 1,
        header: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let row = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(row.left + 2.0, row.top + 2.0));
    send(&mut ui, Event::Char('a'));
    present(&mut ui);
    assert_eq!(ui.component().texts[0], "arow");

    // The header is declared with the view, before layout removes the row that held the state.
    ui.queue(RowsMessage::Promote);
    ui.update();
    present(&mut ui);
    let header = &ui.root(MAIN).children[0].children[0];
    let NodeKind::TextField(field) = &header.kind else {
        panic!()
    };
    assert_eq!(field.editing.selection(), 1..1);
}

#[test]
fn text_requests_do_not_call_row_handlers_waiting_for_rebuild() {
    let mut ui = new_ui(Rows {
        texts: vec!["one".into(), "two".into()],
        sessions: vec![TextSession::new(), TextSession::new()],
        selections: Vec::new(),
        count: 2,
        header: None,
    });
    let size = Vector2::new(300.0, 300.0);
    ui.resize(MAIN, size);
    present(&mut ui);

    // The old first row still holds "one", but its handler now writes to "two".
    let one = TextTarget::from(&ui.component().sessions[0]);
    ui.resize(MAIN, Vector2::zero());
    ui.queue(RowsMessage::Swap);
    ui.queue(RowsMessage::Select(0));
    settle(&mut ui);
    assert!(ui.component().selections.is_empty());
    ui.queue(RowsMessage::Replace(one.clone()));
    settle(&mut ui);
    assert_eq!(ui.component().texts, ["two", "one"]);
    ui.queue(RowsMessage::Replace("rows".into()));
    settle(&mut ui);
    assert_eq!(ui.component().texts, ["two", "one"]);

    ui.resize(MAIN, size);
    present(&mut ui);
    // The session already holds this selection. Only the next change should notify the row.
    ui.queue(RowsMessage::Select(0));
    settle(&mut ui);
    assert!(ui.component().selections.is_empty());
    ui.queue(RowsMessage::Replace(one));
    settle(&mut ui);
    assert_eq!(ui.component().texts, ["two", "XnX"]);
    assert_eq!(ui.component().selections, [1]);
    ui.queue(RowsMessage::Replace("rows".into()));
    settle(&mut ui);
    assert_eq!(ui.component().texts, ["XwX", "XnX"]);
    assert_eq!(ui.component().selections, [1, 0]);
}

#[test]
fn a_list_row_keeps_its_session_in_a_window_without_area() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("row".to_string())],
        sessions: vec![TextSession::new()],
        selections: Vec::new(),
        count: 1,
        header: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let row = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(row.left + 2.0, row.top + 2.0));
    send(&mut ui, Event::Char('a'));
    present(&mut ui);

    // A minimized window is not laid out, so its rows are not rebuilt after the view is.
    ui.resize(MAIN, Vector2::new(0.0, 0.0));
    ui.queue(RowsMessage::Count(1));
    ui.update();
    present(&mut ui);
    let mut selection = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::TextField(field) = &node.kind {
            selection = Some(field.editing.selection());
        }
    });
    assert_eq!(selection, Some(1..1));

    // A request finds the row's session, though the window has no geometry to reveal it in.
    ui.queue(RowsMessage::Select(0));
    settle(&mut ui);
    let mut selection = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::TextField(field) = &node.kind {
            selection = Some(field.editing.selection());
        }
    });
    assert_eq!(selection, Some(0..1));

    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Letter(b'Z'),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(&mut ui);
    assert_eq!(ui.component().texts[0], "row");
}

#[test]
fn list_rows_take_sessions_in_their_order_once_a_window_has_area_again() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("one".to_string()), Rope::from("two".to_string())],
        sessions: vec![TextSession::new(), TextSession::new()],
        selections: Vec::new(),
        count: 2,
        header: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let row = ui.root(MAIN).children[0].children[1].bounds;
    click_at(&mut ui, Vector2::new(row.left + 2.0, row.top + 2.0));
    send(&mut ui, Event::Char('a'));
    present(&mut ui);
    assert_eq!(ui.component().texts[1], "atwo");

    // While minimized, each row takes back the session it held; restored, the first row
    // declares the edited session.
    ui.resize(MAIN, Vector2::new(0.0, 0.0));
    ui.queue(RowsMessage::Swap);
    ui.update();
    present(&mut ui);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let selections: Vec<_> = ui.root(MAIN).children[0]
        .children
        .iter()
        .map(|row| {
            let mut selection = None;
            row.visit(&mut |node| {
                if let NodeKind::TextField(field) = &node.kind {
                    selection = Some(field.editing.selection());
                }
            });
            selection.unwrap()
        })
        .collect();
    assert_eq!(selections, [1..1, 0..0]);
}

#[test]
fn the_first_visible_row_declaring_a_session_takes_it_when_its_owner_scrolls_out() {
    scroll_session(1, 1);
    scroll_session(2, 2);
    scroll_session(2, 1);
}

fn scroll_session(visible: usize, recipient: usize) {
    let mut sessions: Vec<_> = (0..=visible).map(|_| TextSession::new()).collect();
    sessions[recipient] = sessions[0].clone();
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("one".to_string()); sessions.len()],
        count: sessions.len(),
        sessions,
        selections: Vec::new(),
        header: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 40.0 * visible as f32));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(2.0, 2.0));
    send(&mut ui, Event::Char('a'));
    present(&mut ui);
    assert_eq!(ui.component().texts[0], "aone");
    assert_eq!(ui.component().texts[recipient], "aone");

    // The first row leaves and the last enters. With two visible rows the middle row stays.
    wheel_at(&mut ui, Vector2::new(100.0, 20.0), -1.0);
    ui.tick(base() + Duration::from_secs(1));
    present(&mut ui);
    let NodeKind::List(list) = &ui.root(MAIN).children[0].kind else {
        panic!()
    };
    assert_eq!(list.realized, Some(1..visible + 1));
    click_at(
        &mut ui,
        Vector2::new(2.0, 2.0 + 40.0 * (recipient - 1) as f32),
    );
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Letter(b'Z'),
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(&mut ui);
    assert_eq!(ui.component().texts, vec!["one"; visible + 1]);
}

#[test]
fn a_session_in_a_list_header_goes_to_an_earlier_field() {
    let mut ui = new_ui(Rows {
        texts: Vec::new(),
        sessions: Vec::new(),
        selections: Vec::new(),
        count: 0,
        header: Some((TextSession::new(), false)),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    fn tagged<'a>(ui: &'a Ui<Rows>, tag: &str) -> &'a Node {
        let mut found = None;
        ui.root(MAIN).visit(&mut |node| {
            if node.tag == Some(tag) {
                found = Some(node.id);
            }
        });
        ui.root(MAIN).find(found.unwrap()).unwrap()
    }
    let bounds = tagged(&ui, "header").bounds;
    click_at(&mut ui, Vector2::new(bounds.right - 2.0, bounds.top + 2.0));
    present(&mut ui);
    let selection = |ui: &Ui<Rows>, tag: &str| match &tagged(ui, tag).kind {
        NodeKind::TextField(field) => field.editing.selection(),
        _ => panic!(),
    };
    assert_eq!(selection(&ui, "header"), 6..6);

    ui.queue(RowsMessage::Before(true));
    ui.update();
    present(&mut ui);
    assert_eq!(selection(&ui, "before"), 6..6);
    assert_eq!(selection(&ui, "header"), 0..0);
}
