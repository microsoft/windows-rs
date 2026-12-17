use super::*;

/// Documents shown one at a time in one text area, each with its own session.
struct Docs {
    docs: Vec<(Rope, TextSession)>,
    shown: Option<usize>,
    /// Places the editor in another parent, so its node is replaced.
    moved: bool,
    /// Declares a second text area with the shown document's session before the editor.
    twin: bool,
    /// Turns off wrapping, in a view that scrolls horizontally.
    wide: bool,
}

#[derive(Clone)]
enum DocsMessage {
    Edit(Rope),
    Show(Option<usize>),
    Set(usize, &'static str),
    Move,
    Twin(bool),
    Wide,
    Forget(usize),
    /// Replaces the first three bytes of a document through its session.
    Replace(usize),
    Focus,
}

impl Component for Docs {
    type Message = DocsMessage;

    fn update(&mut self, message: DocsMessage, cx: &mut Context<Self>) {
        match message {
            DocsMessage::Edit(text) => self.docs[self.shown.unwrap()].0 = text,
            DocsMessage::Replace(index) => {
                cx.replace_text(&self.docs[index].1, std::iter::once(0..3), "fox");
            }
            DocsMessage::Focus => cx.focus("editor"),
            DocsMessage::Show(shown) => self.shown = shown,
            DocsMessage::Set(index, text) => self.docs[index].0 = text.into(),
            DocsMessage::Move => self.moved = !self.moved,
            DocsMessage::Twin(twin) => self.twin = twin,
            DocsMessage::Wide => self.wide = true,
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
                    .wrap(!self.wide)
                    .on_change(cx.callback(DocsMessage::Edit)),
            )
            .horizontal(self.wide)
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
        wide: false,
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
fn settle(ui: &mut Ui<Docs>) {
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

fn offset_x(ui: &Ui<Docs>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset_x);
        }
    });
    offset.unwrap()
}

fn offset(ui: &Ui<Docs>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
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
    let painted = field(&ui, "editor").painted.clone().unwrap();

    // The other document starts at its own state, in the same field, which keeps focus.
    message(&mut ui, DocsMessage::Show(Some(1)));
    assert_eq!(ui.window(MAIN).input.focused(), editor);
    assert_eq!(field(&ui, "editor").selection(), 0..0);
    assert_eq!(offset(&ui), 0.0);
    ctrl(&mut ui, VirtualKey::End);
    type_text(&mut ui, "y");
    assert_eq!(text(&ui, 1), "shorty");

    // Back again: selection, scroll, undo, and the laid-out text are the first document's.
    message(&mut ui, DocsMessage::Show(Some(0)));
    let end = long.len() + 1;
    assert_eq!(field(&ui, "editor").selection(), end..end);
    assert_eq!(offset(&ui), scrolled);
    assert!(Rc::ptr_eq(
        field(&ui, "editor").painted.as_ref().unwrap(),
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
fn switching_sessions_keeps_each_documents_horizontal_scroll() {
    let long = format!("{}end\n", "word ".repeat(60)).repeat(20);
    let mut ui = docs(&[&long, "short"]);
    message(&mut ui, DocsMessage::Wide);
    focus(&mut ui, "editor");
    ctrl(&mut ui, VirtualKey::End);
    key(&mut ui, VirtualKey::Up, false);
    key(&mut ui, VirtualKey::End, false);
    present(&mut ui);
    let (x, y) = (offset_x(&ui), offset(&ui));
    assert!(x > 0.0 && y > 0.0);

    message(&mut ui, DocsMessage::Show(Some(1)));
    assert_eq!((offset_x(&ui), offset(&ui)), (0.0, 0.0));
    message(&mut ui, DocsMessage::Show(Some(0)));
    assert_eq!((offset_x(&ui), offset(&ui)), (x, y));
}

#[test]
fn focusing_a_text_area_keeps_the_part_the_reader_scrolled_to() {
    let long = "line\n".repeat(40);
    let mut ui = docs(&[&long, "short"]);
    focus(&mut ui, "editor");
    ctrl(&mut ui, VirtualKey::End);
    let bounds = node(&ui, "editor").bounds;
    let point = Vector2::new(bounds.left + 2.0, 40.0);
    wheel_at(&mut ui, point, 400.0);
    ui.tick(base() + Duration::from_secs(1));
    present(&mut ui);
    assert_eq!(offset(&ui), 0.0);

    message(&mut ui, DocsMessage::Show(Some(1)));
    message(&mut ui, DocsMessage::Show(Some(0)));
    assert_eq!(offset(&ui), 0.0);
    message(&mut ui, DocsMessage::Focus);
    assert_eq!(offset(&ui), 0.0);
}

/// The offset of the only scroll view.
fn scroll_offset(ui: &Ui<impl Component>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    offset.unwrap()
}

fn bounds_of(ui: &Ui<impl Component>, tag: &str) -> Rect {
    let mut bounds = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(tag) {
            bounds = Some(node.bounds);
        }
    });
    bounds.unwrap()
}

#[test]
fn focusing_a_text_area_out_of_view_shows_its_caret_and_a_short_one_whole() {
    fn tall(_: bool) -> Element {
        let area = text_area("line\n".repeat(40)).id("area");
        let gap = column().height(Length::Fixed(400.0));
        let view = scroll_view(column().child(area).child(gap).child(button("after")));
        column().child(view.height(Length::Fixed(80.0))).into()
    }
    let mut ui = fixed(tall);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    let area = bounds_of(&ui, "area");
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::End,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    let after = scroll_offset(&ui);
    assert!(after > (area.bottom - area.top) as f64);
    // Back to the area: its caret is at the end, so the view shows its last lines, not its top.
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    let offset = scroll_offset(&ui);
    assert!(offset > 0.0 && offset < after, "{offset} {after}");

    fn short(_: bool) -> Element {
        let gap = column().height(Length::Fixed(60.0));
        let content = column().child(gap).child(text_area("one").id("area"));
        let view = scroll_view(content.child(button("after")));
        column().child(view.height(Length::Fixed(80.0))).into()
    }
    let mut ui = fixed(short);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    let (area, offset) = (bounds_of(&ui, "area"), scroll_offset(&ui));
    assert!(area.bottom - area.top < 80.0);
    assert!(offset > 0.0 && 60.0 + (area.bottom - area.top) as f64 - offset <= 80.0);
}

#[test]
fn focusing_a_text_area_hidden_between_nested_views_shows_its_caret() {
    fn nested(_: bool) -> Element {
        let inner = scroll_view(text_area("line\n".repeat(40)).id("area"));
        let gap = column().height(Length::Fixed(100.0));
        let content = column().child(button("before")).child(gap);
        let outer = scroll_view(content.child(inner.height(Length::Fixed(80.0))));
        column().child(outer.height(Length::Fixed(80.0))).into()
    }
    let outer = |ui: &Ui<Static>| match &ui.root(MAIN).children[0].kind {
        NodeKind::Scroll(scroll) => scroll.offset,
        _ => panic!(),
    };
    let mut ui = fixed(nested);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::End,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    assert_eq!(outer(&ui), 0.0);
    // The area overlaps each view but none of it shows through both.
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    assert!(outer(&ui) > 0.0);
}

/// A tall text area in a list's pinned header, in a scroll view.
struct Pinned;

impl Component for Pinned {
    type Message = ();

    fn update(&mut self, _: (), cx: &mut Context<Self>) {
        cx.focus("area");
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = cx.list(0, 30.0, |_: &Self, _, _| column().into());
        let list = list.height(Length::Fixed(900.0));
        let list = list.header(text_area("line\n".repeat(40)).id("area"));
        let content = column().child(button("before")).child(list);
        column()
            .child(scroll_view(content).height(Length::Fixed(80.0)))
            .into()
    }
}

#[test]
fn focusing_a_tall_text_area_in_a_list_header_keeps_the_scroll() {
    let mut ui = new_ui(Pinned);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    wheel_at(&mut ui, Vector2::new(100.0, 40.0), -10.0);
    ui.tick(base() + Duration::from_secs(1));
    present(&mut ui);
    let scrolled = scroll_offset(&ui);
    assert!(scrolled > 100.0, "{scrolled}");
    ui.queue(());
    ui.update();
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
        ui.update();
    }
    present(&mut ui);
    assert_eq!(scroll_offset(&ui), scrolled);
}

/// A tall text area in the pinned header of a short list, with more content after it in a short
/// scroll view.
struct Band;

impl Component for Band {
    type Message = ();

    fn update(&mut self, _: (), cx: &mut Context<Self>) {
        cx.focus("area");
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = cx.list(0, 30.0, |_: &Self, _, _| column().into());
        let list = list.height(Length::Fixed(80.0));
        let list = list.header(text_area("line\n".repeat(30)).id("area"));
        let after = column().height(Length::Fixed(1000.0));
        let content = column().child(button("before")).child(list).child(after);
        column()
            .child(scroll_view(content).height(Length::Fixed(150.0)))
            .into()
    }
}

#[test]
fn focusing_a_tall_text_area_clipped_by_its_list_header_shows_its_caret() {
    let mut ui = new_ui(Band);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let area = bounds_of(&ui, "area");
    for step in 1..4 {
        wheel_at(&mut ui, Vector2::new(100.0, 10.0), -10.0);
        ui.tick(base() + Duration::from_secs(step));
        present(&mut ui);
    }
    let scrolled = scroll_offset(&ui);
    // The list is above the view, though the area's own bounds reach into it.
    assert!(
        scrolled > 200.0 && (scrolled as f32) < area.bottom,
        "{scrolled}"
    );
    ui.queue(());
    ui.update();
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
        ui.update();
    }
    present(&mut ui);
    assert!(
        scroll_offset(&ui) <= area.top as f64,
        "{}",
        scroll_offset(&ui)
    );
}

#[test]
fn focusing_a_text_area_whose_caret_its_list_header_clips_shows_the_header() {
    let mut ui = new_ui(Band);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let area = bounds_of(&ui, "area");
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::End,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, true);
    present(&mut ui);
    for step in 1..4 {
        wheel_at(&mut ui, Vector2::new(100.0, 10.0), -10.0);
        ui.tick(base() + Duration::from_secs(step));
        present(&mut ui);
    }
    assert!(scroll_offset(&ui) > 200.0, "{}", scroll_offset(&ui));
    // The caret is below the band the header is painted in.
    ui.queue(());
    ui.update();
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
        ui.update();
    }
    present(&mut ui);
    assert!(
        scroll_offset(&ui) <= area.top as f64,
        "{}",
        scroll_offset(&ui)
    );
}

#[test]
fn a_text_request_for_a_session_applies_only_to_its_document() {
    let mut ui = docs(&["cat cat", "dog dog"]);
    // The request is made for the first document, and the same batch shows the second.
    ui.queue(DocsMessage::Replace(0));
    ui.queue(DocsMessage::Show(Some(1)));
    settle(&mut ui);
    assert_eq!(
        (text(&ui, 0), text(&ui, 1)),
        ("cat cat".into(), "dog dog".into())
    );

    message(&mut ui, DocsMessage::Replace(1));
    assert_eq!(text(&ui, 1), "fox dog");
}

#[test]
fn a_session_outlives_its_field_and_follows_it_to_another_node() {
    let mut ui = docs(&["one"]);
    focus(&mut ui, "editor");
    type_text(&mut ui, "a");
    let painted = field(&ui, "editor").painted.clone().unwrap();

    // Not declared, then declared in another parent: a new node takes the same state and the
    // same laid-out text.
    message(&mut ui, DocsMessage::Show(None));
    message(&mut ui, DocsMessage::Show(Some(0)));
    message(&mut ui, DocsMessage::Move);
    assert_eq!(field(&ui, "editor").selection(), 1..1);
    assert!(Rc::ptr_eq(
        field(&ui, "editor").painted.as_ref().unwrap(),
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
    assert_eq!(field(&ui, "editor").selection(), 1..1);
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
    let (before, _) = ui.text_input(MAIN).unwrap();
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(field(&ui, "twin").selection(), 4..4);
    assert_eq!(field(&ui, "editor").selection(), 0..0);
    assert!(field(&ui, "editor").composition.is_none());
    assert_ne!(ui.text_input(MAIN).unwrap().0, before);
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "onea");
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(field(&ui, "editor").selection(), 0..0);

    // Once the twin is gone, the editor is the first field and takes the session's state,
    // discarding the composition it had in its own.
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    let (before, _) = ui.text_input(MAIN).unwrap();
    message(&mut ui, DocsMessage::Twin(false));
    assert!(field(&ui, "editor").composition.is_none());
    assert_ne!(ui.text_input(MAIN).unwrap().0, before);
    assert_eq!(field(&ui, "editor").selection(), 4..4);
    ctrl(&mut ui, VirtualKey::Letter(b'Z'));
    assert_eq!(text(&ui, 0), "one");
}

#[test]
fn a_single_line_field_does_not_show_the_wrapped_layout_of_a_session() {
    let long = "word ".repeat(30);
    let mut ui = docs(&[&long]);
    assert!(field(&ui, "editor").painted.as_ref().unwrap().lines().len() > 1);
    message(&mut ui, DocsMessage::Twin(true));
    assert_eq!(
        field(&ui, "twin").painted.as_ref().unwrap().lines().len(),
        1
    );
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
    let (before, _) = ui.text_input(MAIN).unwrap();
    message(&mut ui, DocsMessage::Show(Some(1)));
    assert!(field(&ui, "editor").composition.is_none());
    let (after, _) = ui.text_input(MAIN).unwrap();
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
    let display = field(&ui, "editor").painted.clone().unwrap();
    assert_eq!(display.text().to_string(), "two");
}

/// A text field in a popup over a scroll view, showing one of two sessions.
struct Pop {
    sessions: [TextSession; 2],
    shown: usize,
}

impl Component for Pop {
    type Message = usize;

    fn update(&mut self, shown: usize, _: &mut Context<Self>) {
        self.shown = shown;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let content = text_field("")
            .session(&self.sessions[self.shown])
            .id("pop")
            .width(Length::Fixed(100.0));
        let anchor = button("Open")
            .id("open")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0));
        let scrolled = column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(120.0)))
            .child(popup(anchor, content))
            .child(row().height(Length::Fixed(300.0)));
        scroll_view(scrolled).height(Length::Fixed(100.0)).into()
    }
}

#[test]
fn a_field_in_a_popup_leaves_the_scroll_view_beneath_it() {
    let mut ui = new_ui(Pop {
        sessions: [TextSession::new(), TextSession::new()],
        shown: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    wheel_at(&mut ui, Vector2::new(10.0, 10.0), -3.0);
    let mut anchor = None;
    let mut scrolled = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some("open") {
            anchor = Some(node.bounds);
        }
        if let NodeKind::Scroll(scroll) = &node.kind {
            scrolled = Some(scroll.offset);
        }
    });
    let (anchor, scrolled) = (anchor.unwrap(), scrolled.unwrap());
    assert!(scrolled > 0.0);
    click_at(
        &mut ui,
        Vector2::new(anchor.left + 10.0, (anchor.top + anchor.bottom) / 2.0),
    );
    present(&mut ui);
    let offset = |ui: &Ui<Pop>| {
        let mut offset = None;
        ui.root(MAIN).visit(&mut |node| {
            if let NodeKind::Scroll(scroll) = &node.kind {
                offset = Some(scroll.offset);
            }
        });
        offset.unwrap()
    };
    let mut open = false;
    ui.root(MAIN)
        .visit(&mut |node| open |= node.tag == Some("pop"));
    assert!(open);
    assert_eq!(offset(&ui), scrolled);
    for shown in [1, 0] {
        ui.queue(shown);
        ui.update();
        present(&mut ui);
        assert_eq!(offset(&ui), scrolled);
    }
}

/// A field with a session in responsive content, inside a scroll view.
struct Fitted {
    session: TextSession,
}

impl Component for Fitted {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = cx
            .responsive(|this: &Self, _, _| text_field("").session(&this.session).into())
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(40.0));
        let scrolled = column()
            .child(row().height(Length::Fixed(300.0)))
            .child(content)
            .child(row().height(Length::Fixed(300.0)));
        scroll_view(scrolled).height(Length::Fixed(100.0)).into()
    }
}

#[test]
fn a_field_built_during_layout_leaves_the_scroll_view_where_it_is() {
    let mut ui = new_ui(Fitted {
        session: TextSession::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    wheel_at(&mut ui, Vector2::new(10.0, 10.0), -3.0);
    let scrolled = scroll_offset(&ui);
    assert!(scrolled > 0.0);

    // A view that changes nothing on the page keeps the scroll offset.
    ui.queue(());
    ui.update();
    present(&mut ui);
    assert_eq!(scroll_offset(&ui), scrolled);
}

/// Rows of fields, each with its own session, reconciled during layout.
struct Rows {
    texts: Vec<Rope>,
    sessions: Vec<TextSession>,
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
    /// Swaps the first two rows' texts and sessions.
    Swap,
}

impl Component for Rows {
    type Message = RowsMessage;

    fn update(&mut self, message: RowsMessage, cx: &mut Context<Self>) {
        match message {
            RowsMessage::Select(index) => cx.select_text(&self.sessions[index], 0..1),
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
                    .into()
            })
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
fn a_session_in_a_removed_list_row_returns_to_it() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("row".to_string())],
        sessions: vec![TextSession::new()],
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

    for count in [0, 1] {
        ui.queue(RowsMessage::Count(count));
        ui.update();
        present(&mut ui);
    }
    let row = ui.root(MAIN).children[0].bounds;
    click_at(&mut ui, Vector2::new(row.left + 2.0, row.top + 2.0));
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
fn a_session_in_a_removed_list_row_goes_to_the_header() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("row".to_string())],
        sessions: vec![TextSession::new()],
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
    assert_eq!(field.selection(), 1..1);
}

#[test]
fn a_list_row_keeps_its_session_in_a_window_without_area() {
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("row".to_string())],
        sessions: vec![TextSession::new()],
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
            selection = Some(field.selection());
        }
    });
    assert_eq!(selection, Some(1..1));

    // A request finds the row's session, though the window has no geometry to reveal it in.
    ui.queue(RowsMessage::Select(0));
    ui.update();
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
        ui.update();
    }
    let mut selection = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::TextField(field) = &node.kind {
            selection = Some(field.selection());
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
                    selection = Some(field.selection());
                }
            });
            selection.unwrap()
        })
        .collect();
    assert_eq!(selections, [1..1, 0..0]);
}

#[test]
fn a_row_scrolled_into_view_takes_the_session_of_a_row_scrolled_out() {
    let session = TextSession::new();
    let mut ui = new_ui(Rows {
        texts: vec![Rope::from("one".to_string()); 2],
        sessions: vec![session.clone(), session],
        count: 2,
        header: None,
    });
    // One row shows at a time.
    ui.resize(MAIN, Vector2::new(300.0, 40.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(2.0, 2.0));
    send(&mut ui, Event::Char('a'));
    present(&mut ui);
    assert_eq!(ui.component().texts, ["aone", "aone"]);

    // Layout alone replaces the first row with the second.
    wheel_at(&mut ui, Vector2::new(100.0, 20.0), -1.0);
    ui.tick(base() + Duration::from_secs(1));
    present(&mut ui);
    let NodeKind::List(list) = &ui.root(MAIN).children[0].kind else {
        panic!()
    };
    assert_eq!(list.realized, Some(1..2));
    click_at(&mut ui, Vector2::new(2.0, 2.0));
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
    assert_eq!(ui.component().texts, ["one", "one"]);
}

#[test]
fn a_session_in_a_list_header_goes_to_an_earlier_field() {
    let mut ui = new_ui(Rows {
        texts: Vec::new(),
        sessions: Vec::new(),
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
        NodeKind::TextField(field) => field.selection(),
        _ => panic!(),
    };
    assert_eq!(selection(&ui, "header"), 6..6);

    ui.queue(RowsMessage::Before(true));
    ui.update();
    present(&mut ui);
    assert_eq!(selection(&ui, "before"), 6..6);
    assert_eq!(selection(&ui, "header"), 0..0);
}
