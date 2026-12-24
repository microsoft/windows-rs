use super::*;

/// Documents shown one at a time in one text area in a scroll view, each with its own session.
struct Docs {
    docs: Vec<(Rope, TextSession)>,
    shown: usize,
    /// Turns off wrapping, in a view that scrolls horizontally.
    wide: bool,
}

#[derive(Clone)]
enum DocsMessage {
    Edit(Rope),
    Show(usize),
    Wide,
    /// Replaces the first three bytes of a document through its session.
    Replace(usize),
    Focus,
    /// Delivers the messages in one update.
    Batch(Vec<Self>),
}

impl Component for Docs {
    type Message = DocsMessage;

    fn update(&mut self, message: DocsMessage, cx: &mut Context<Self>) {
        match message {
            DocsMessage::Edit(text) => self.docs[self.shown].0 = text,
            DocsMessage::Show(shown) => self.shown = shown,
            DocsMessage::Wide => self.wide = true,
            DocsMessage::Replace(index) => {
                cx.replace_text(&self.docs[index].1, std::iter::once(0..3), "fox");
            }
            DocsMessage::Focus => cx.focus("editor"),
            DocsMessage::Batch(messages) => {
                for message in messages {
                    self.update(message, cx);
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let (text, session) = &self.docs[self.shown];
        let editor = scroll_view(
            text_area(text.clone())
                .session(session)
                .id("editor")
                .wrap(!self.wide)
                .on_change(cx.callback(DocsMessage::Edit)),
        )
        .horizontal(self.wide)
        .height(Length::Fixed(80.0));
        column().child(editor).into()
    }
}

fn docs(texts: &[&str]) -> Harness<Docs> {
    Harness::new(Docs {
        docs: texts
            .iter()
            .map(|text| (Rope::from(text.to_string()), TextSession::new()))
            .collect(),
        shown: 0,
        wide: false,
    })
    .size(300.0, 300.0)
}

fn text(harness: &Harness<Docs>, index: usize) -> String {
    harness.component().docs[index].0.to_string()
}

/// How far the only scroll view is scrolled, horizontally and vertically, from where its content
/// starts at the editor's top left.
fn offsets(harness: &Harness<Docs>) -> (f32, f32) {
    let view = harness.find(Query::role(Role::ScrollView)).bounds();
    let editor = harness.find(Query::id("editor")).bounds();
    (view.left - editor.left, view.top - editor.top)
}

fn ctrl(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).ctrl()
}

#[test]
fn switching_sessions_keeps_each_documents_horizontal_scroll() {
    let long = format!("{}end\n", "word ".repeat(60)).repeat(20);
    let mut harness = docs(&[&long, "short"]);
    harness.send(DocsMessage::Wide);
    // The editor is the first Tab stop, so it has focus.
    assert_eq!(focused_id(&harness), "editor");
    harness.key(ctrl(VirtualKey::End));
    harness.key(VirtualKey::Up);
    harness.key(VirtualKey::End);
    let (x, y) = offsets(&harness);
    assert!(x > 0.0 && y > 0.0, "{x} {y}");

    harness.send(DocsMessage::Show(1));
    assert_eq!(offsets(&harness), (0.0, 0.0));
    harness.send(DocsMessage::Show(0));
    assert_eq!(offsets(&harness), (x, y));
}

#[test]
fn focusing_a_text_area_keeps_the_part_the_reader_scrolled_to() {
    let long = "line\n".repeat(40);
    let mut harness = docs(&[&long, "short"]);
    assert_eq!(focused_id(&harness), "editor");
    harness.key(ctrl(VirtualKey::End));
    harness.wheel(Query::id("editor"), 400.0 / 3.0);
    assert_eq!(offsets(&harness).1, 0.0);

    harness.send(DocsMessage::Show(1));
    harness.send(DocsMessage::Show(0));
    assert_eq!(offsets(&harness).1, 0.0);
    harness.send(DocsMessage::Focus);
    assert_eq!(offsets(&harness).1, 0.0);
}

#[test]
fn a_text_request_for_a_session_applies_only_to_its_document() {
    let mut harness = docs(&["cat cat", "dog dog"]);
    // The request is made for the first document, and the same update shows the second.
    harness.send(DocsMessage::Batch(vec![
        DocsMessage::Replace(0),
        DocsMessage::Show(1),
    ]));
    assert_eq!(
        (text(&harness, 0), text(&harness, 1)),
        ("cat cat".into(), "dog dog".into())
    );

    harness.send(DocsMessage::Replace(1));
    assert_eq!(text(&harness, 1), "fox dog");
}

/// The automation id of the focused element.
#[track_caller]
fn focused_id<C: Component>(harness: &Harness<C>) -> String {
    let focused = harness.focused().expect("nothing is focused");
    focused.automation_id().unwrap_or_default().to_string()
}

/// A fixed view whose message asks to focus the element with the id "area".
struct Areas(fn(&mut ViewContext<Self>) -> Element);

impl Component for Areas {
    type Message = ();

    fn update(&mut self, _: (), cx: &mut Context<Self>) {
        cx.focus("area");
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.0)(cx)
    }
}

fn areas(view: fn(&mut ViewContext<Areas>) -> Element) -> Harness<Areas> {
    Harness::new(Areas(view)).size(300.0, 300.0)
}

/// The top of the element with `id`.
fn top<C: Component>(harness: &Harness<C>, id: &str) -> f32 {
    harness.find(Query::id(id)).bounds().top
}

#[test]
fn focusing_a_text_area_out_of_view_shows_its_caret_and_a_short_one_whole() {
    fn tall(_: &mut ViewContext<Areas>) -> Element {
        let area = text_area("line\n".repeat(40)).id("area");
        let gap = column().height(Length::Fixed(400.0));
        let view = scroll_view(column().child(area).child(gap).child(button("after")));
        column().child(view.height(Length::Fixed(80.0))).into()
    }
    let mut harness = areas(tall);
    // The area is the first Tab stop, so it has focus.
    assert_eq!(focused_id(&harness), "area");
    let area = harness.find(Query::id("area")).bounds();
    harness.key(ctrl(VirtualKey::End));
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "after");
    let after = area.top - top(&harness, "area");
    assert!(after > area.bottom - area.top, "{after}");
    // Back to the area: its caret is at the end, so the view shows its last lines, not its top.
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    let offset = area.top - top(&harness, "area");
    assert!(offset > 0.0 && offset < after, "{offset} {after}");

    fn short(_: &mut ViewContext<Areas>) -> Element {
        let gap = column().height(Length::Fixed(60.0));
        let content = column().child(gap).child(text_area("one").id("area"));
        let view = scroll_view(content.child(button("after")));
        // The button before the view takes focus at the start.
        column()
            .child(button("before"))
            .child(view.height(Length::Fixed(80.0)))
            .into()
    }
    let mut harness = areas(short);
    assert_eq!(focused(&harness), "before");
    let start = top(&harness, "area");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused_id(&harness), "area");
    let area = harness.find(Query::id("area")).bounds();
    let offset = start - area.top;
    assert!(area.bottom - area.top < 80.0);
    assert!(
        offset > 0.0 && 60.0 + (area.bottom - area.top) - offset <= 80.0,
        "{offset}"
    );
}

#[test]
fn focusing_a_text_area_hidden_between_nested_views_shows_its_caret() {
    fn nested(_: &mut ViewContext<Areas>) -> Element {
        let inner = scroll_view(text_area("line\n".repeat(40)).id("area"));
        let gap = column().height(Length::Fixed(100.0));
        let content = column().child(button("before").id("before")).child(gap);
        let outer = scroll_view(content.child(inner.height(Length::Fixed(80.0))));
        column().child(outer.height(Length::Fixed(80.0))).into()
    }
    let mut harness = areas(nested);
    assert_eq!(focused(&harness), "before");
    let start = top(&harness, "before");
    let outer = |harness: &Harness<Areas>| start - top(harness, "before");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused_id(&harness), "area");
    harness.key(ctrl(VirtualKey::End));
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "before");
    assert_eq!(outer(&harness), 0.0);
    // The area overlaps each view but none of it shows through both.
    harness.key(VirtualKey::Tab);
    assert!(outer(&harness) > 0.0);
}

/// A tall text area in a list's pinned header, in a scroll view.
fn pinned(cx: &mut ViewContext<Areas>) -> Element {
    let list = cx.list(0, 30.0, |_: &Areas, _, _| column().into());
    let list = list.height(Length::Fixed(900.0));
    let list = list.header(text_area("line\n".repeat(40)).id("area"));
    let content = column().child(button("before").id("before")).child(list);
    column()
        .child(scroll_view(content).height(Length::Fixed(80.0)))
        .into()
}

#[test]
fn focusing_a_tall_text_area_in_a_list_header_keeps_the_scroll() {
    let mut harness = areas(pinned);
    assert_eq!(focused(&harness), "before");
    let start = top(&harness, "before");
    harness.wheel(Query::id("before"), -10.0 / 3.0);
    let scrolled = start - top(&harness, "before");
    assert!(scrolled > 100.0, "{scrolled}");
    harness.send(());
    assert_eq!(focused_id(&harness), "area");
    assert_eq!(start - top(&harness, "before"), scrolled);
}

/// A tall text area in the pinned header of a short list, with more content after it in a short
/// scroll view.
fn band(cx: &mut ViewContext<Areas>) -> Element {
    let list = cx.list(0, 30.0, |_: &Areas, _, _| column().into());
    let list = list.height(Length::Fixed(80.0));
    let list = list.header(text_area("line\n".repeat(30)).id("area"));
    let after = column().height(Length::Fixed(1000.0));
    let content = column().child(button("before")).child(list).child(after);
    column()
        .child(scroll_view(content).height(Length::Fixed(150.0)))
        .into()
}

/// Scrolls the view in `band` toward its end, three times by 10 lines.
fn scroll_band(harness: &mut Harness<Areas>) {
    for _ in 0..3 {
        harness.wheel(Query::role(Role::ScrollView), -10.0 / 3.0);
    }
}

#[test]
fn a_list_header_only_takes_clicks_inside_the_outer_view() {
    let mut harness = areas(|cx| {
        let list = cx
            .list(0, 30.0, |_: &Areas, _, _| column().into())
            .header(text_area("line\n".repeat(30)).id("area"))
            .height(Length::Fixed(120.0));
        column()
            .child(button("before"))
            .child(scroll_view(list).height(Length::Fixed(60.0)))
            .into()
    });
    let edge = harness.find(Query::role(Role::ScrollView)).bounds().bottom;
    for (y, focused) in [(edge + 5.0, false), (edge - 5.0, true)] {
        let point = Vector2::new(30.0, y);
        harness.pointer(Pointer::Down(point, 1));
        harness.pointer(Pointer::Up(point));
        assert_eq!(harness.find(Query::id("area")).is_focused(), focused);
    }
}

#[test]
fn focusing_a_tall_text_area_clipped_by_its_list_header_shows_its_caret() {
    let mut harness = areas(band);
    let area = harness.find(Query::id("area")).bounds();
    scroll_band(&mut harness);
    let scrolled = area.top - top(&harness, "area");
    // The list is above the view, though the area's own bounds reach into it.
    assert!(scrolled > 200.0 && scrolled < area.bottom, "{scrolled}");
    harness.send(());
    assert_eq!(focused_id(&harness), "area");
    let offset = area.top - top(&harness, "area");
    assert!(offset <= area.top, "{offset}");
}

#[test]
fn focusing_a_text_area_whose_caret_its_list_header_clips_shows_the_header() {
    let mut harness = areas(band);
    let area = harness.find(Query::id("area")).bounds();
    assert_eq!(focused(&harness), "before");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused_id(&harness), "area");
    harness.key(ctrl(VirtualKey::End));
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "before");
    scroll_band(&mut harness);
    let scrolled = area.top - top(&harness, "area");
    assert!(scrolled > 200.0, "{scrolled}");
    // The caret is below the band the header is painted in.
    harness.send(());
    assert_eq!(focused_id(&harness), "area");
    let offset = area.top - top(&harness, "area");
    assert!(offset <= area.top, "{offset}");
}

/// A text field in a popup over a scroll view, showing one of two sessions. The button before the
/// view takes focus at the start.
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
        column()
            .child(button("before"))
            .child(scroll_view(scrolled).height(Length::Fixed(100.0)))
            .into()
    }
}

#[test]
fn a_field_in_a_popup_leaves_the_scroll_view_beneath_it() {
    let mut harness = Harness::new(Pop {
        sessions: [TextSession::new(), TextSession::new()],
        shown: 0,
    })
    .size(300.0, 300.0);
    assert_eq!(focused(&harness), "before");
    let start = top(&harness, "open");
    harness.wheel(Query::role(Role::ScrollView), -1.0);
    let scrolled = start - top(&harness, "open");
    assert!(scrolled > 0.0);
    harness.click(Query::id("open"));
    assert!(harness.try_find(Query::id("pop")).is_some());
    assert_eq!(start - top(&harness, "open"), scrolled);
    for shown in [1, 0] {
        harness.send(shown);
        assert_eq!(start - top(&harness, "open"), scrolled);
    }
}

/// A field with a session in responsive content, inside a scroll view. The button before the
/// view takes focus at the start.
struct Fitted {
    session: TextSession,
}

impl Component for Fitted {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = cx
            .responsive(|this: &Self, _, _| {
                text_field("").session(&this.session).id("field").into()
            })
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(40.0));
        let scrolled = column()
            .child(row().height(Length::Fixed(300.0)))
            .child(content)
            .child(row().height(Length::Fixed(300.0)));
        column()
            .child(button("before"))
            .child(scroll_view(scrolled).height(Length::Fixed(100.0)))
            .into()
    }
}

#[test]
fn a_field_built_during_layout_leaves_the_scroll_view_where_it_is() {
    let mut harness = Harness::new(Fitted {
        session: TextSession::new(),
    })
    .size(300.0, 300.0);
    assert_eq!(focused(&harness), "before");
    let start = top(&harness, "field");
    harness.wheel(Query::role(Role::ScrollView), -1.0);
    let scrolled = start - top(&harness, "field");
    assert!(scrolled > 0.0);

    // A view that changes nothing on the page keeps the scroll offset.
    harness.send(());
    assert_eq!(start - top(&harness, "field"), scrolled);
}

/// A list of one row with a field, whose session the application keeps.
struct Rows {
    text: Rope,
    session: TextSession,
    count: usize,
}

enum RowsMessage {
    Edit(Rope),
    Count(usize),
}

impl Component for Rows {
    type Message = RowsMessage;

    fn update(&mut self, message: RowsMessage, _: &mut Context<Self>) {
        match message {
            RowsMessage::Edit(text) => self.text = text,
            RowsMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(self.count, 40.0, |this: &Self, _, cx| {
            text_field(this.text.clone())
                .session(&this.session)
                .on_change(cx.callback(RowsMessage::Edit))
                .into()
        })
        .height(Length::Fill(1.0))
        .into()
    }
}

/// The list's row, which the field fills.
fn list_row() -> Query {
    Query::matching("the row", |found| {
        matches!(found.role(), Some(Role::ListItem))
    })
}

#[test]
fn a_session_in_a_removed_list_row_returns_to_it() {
    let mut harness = Harness::new(Rows {
        text: Rope::from("row".to_string()),
        session: TextSession::new(),
        count: 1,
    })
    .size(300.0, 300.0);
    harness.click(list_row());
    harness.key(VirtualKey::Home);
    harness.type_text("a");
    assert_eq!(harness.component().text, "arow");

    for count in [0, 1] {
        harness.send(RowsMessage::Count(count));
    }
    harness.click(list_row());
    harness.key(ctrl(VirtualKey::Letter(b'Z')));
    assert_eq!(harness.component().text, "row");
}
