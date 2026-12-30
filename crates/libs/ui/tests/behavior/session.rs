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
fn offsets(harness: &Harness<impl Component>) -> (f32, f32) {
    let view = harness.find(Query::role(Role::ScrollView)).bounds();
    let editor = harness.find(Query::id("editor")).bounds();
    (view.left - editor.left, view.top - editor.top)
}

fn ctrl(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).ctrl()
}

#[test]
fn document_history_and_row_identity_survive_mixed_updates() {
    struct Page {
        order: Vec<usize>,
        session: TextSession,
        text: Rope,
        open: bool,
    }

    enum Message {
        Edit(Rope),
        Reverse,
        Remove(usize),
        Open(bool),
    }

    impl Component for Page {
        type Message = Message;

        fn update(&mut self, message: Message, _: &mut Context<Self>) {
            match message {
                Message::Edit(text) => self.text = text,
                Message::Reverse => self.order.reverse(),
                Message::Remove(index) => {
                    self.order.remove(index);
                }
                Message::Open(open) => self.open = open,
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let editor = text_field(self.text.clone())
                .id("edit")
                .session(&self.session)
                .on_change(cx.callback(Message::Edit));
            let list = cx
                .list(self.order.len(), 40.0, |page, index, _| {
                    let key = page.order[index];
                    row()
                        .key(key)
                        .name(format!("Row {key}"))
                        .child(button(format!("Open {key}")))
                        .into()
                })
                .find(
                    cx.builder(|page, key, _| {
                        page.order.iter().position(|&id| Key::from(id) == key)
                    }),
                )
                .height(Length::Fill(1.0))
                .width(Length::Fill(1.0));
            column()
                .child(popup(button("Edit"), editor).open(self.open, cx.callback(Message::Open)))
                .child(list)
                .into()
        }
    }

    for seed in 1..=12u64 {
        let mut state = seed;
        let mut ui = Harness::new(Page {
            order: (0..40).collect(),
            session: TextSession::new(),
            text: "a".to_string().into(),
            open: false,
        })
        .size(300.0, 240.0);
        let mut history = vec!["a".to_string()];
        for step in 0..48 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            match state % 10 {
                0..=2 => {
                    ui.send(Message::Open(true));
                    ui.focus(Query::id("edit"));
                    if state % 10 == 0 && history.len() > 1 {
                        ui.key(ctrl(VirtualKey::Letter(b'Z')));
                        history.pop();
                    } else {
                        ui.key(ctrl(VirtualKey::Letter(b'A')));
                        let text = (step + 1).to_string();
                        ui.type_text(&text);
                        history.push(text);
                    }
                }
                3 => ui.send(Message::Open(false)),
                4 => ui.send(Message::Reverse),
                5 => {
                    let count = ui.component().order.len();
                    ui.send(Message::Remove(state as usize % count));
                }
                6 => ui.key(VirtualKey::Tab),
                7 => ui = ui.size(0.0, 0.0).size(300.0, 240.0),
                8 => ui = ui.size(300.0, 180.0 + (state % 120) as f32),
                _ => {
                    ui.send(Message::Open(false));
                    ui.wheel(
                        Query::role(Role::List),
                        if state & 16 == 0 { -2.0 } else { 2.0 },
                    );
                }
            }
            let page = ui.component();
            assert_eq!(page.text, history.last().unwrap().as_str(), "{seed} {step}");
            for row in ui.find_all(&Query::role(Role::ListItem)) {
                let (position, count) = row.position().unwrap();
                assert_eq!(count, page.order.len());
                assert_eq!(
                    row.name(),
                    format!("Row {}", page.order[position - 1]),
                    "{seed} {step}"
                );
            }
        }
        ui.send(Message::Open(true));
        ui.focus(Query::id("edit"));
        for expected in history.iter().rev().skip(1) {
            ui.key(ctrl(VirtualKey::Letter(b'Z')));
            assert_eq!(ui.component().text, expected.as_str(), "seed {seed}");
        }
    }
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
fn removing_an_editor_keeps_the_scroll_from_the_same_input_or_request() {
    struct Page {
        session: TextSession,
        shown: bool,
        hide: bool,
    }
    enum Message {
        Select,
        Scrolled,
        Show,
    }
    impl Component for Page {
        type Message = Message;
        fn update(&mut self, message: Message, cx: &mut Context<Self>) {
            match message {
                Message::Select => cx.select_text("editor", 150..150),
                Message::Scrolled => self.shown = !self.hide,
                Message::Show => self.shown = true,
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            if !self.shown {
                return label("Hidden").into();
            }
            let wheel = cx.callback(|()| Message::Scrolled);
            column()
                .child(
                    scroll_view(
                        text_area("line\n".repeat(40))
                            .session(&self.session)
                            .id("editor")
                            .on_select(cx.callback(|_| Message::Scrolled)),
                    )
                    .height(Length::Fixed(80.0)),
                )
                .on_wheel(move |_| {
                    // Queue the switch but leave the wheel to the scroll view.
                    wheel.call(());
                    false
                })
                .into()
        }
    }
    for action in ["wheel", "page", "select"] {
        let [visible, restored] = [false, true].map(|hide| {
            let mut ui = Harness::new(Page {
                session: TextSession::new(),
                shown: true,
                hide,
            })
            .size(300.0, 300.0);
            match action {
                "wheel" => ui.wheel(Query::id("editor"), -1.0),
                "page" => ui.key(VirtualKey::PageDown),
                _ => ui.send(Message::Select),
            }
            assert_eq!(ui.component().shown, !hide);
            if hide {
                ui.send(Message::Show);
            }
            offsets(&ui).1
        });
        assert!(visible > 0.0, "{action}");
        assert_eq!(restored, visible, "{action}");
    }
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
fn focusing_an_area_taller_than_the_exposed_view_keeps_the_reading_position() {
    let mut ui = areas(|_| {
        let content = column()
            .child(button("Before").height(Length::Fixed(40.0)))
            .child(
                text_area("line\n".repeat(5))
                    .height(Length::Fixed(160.0))
                    .id("area"),
            )
            .child(column().height(Length::Fixed(300.0)));
        column()
            .child(scroll_view(content).height(Length::Fixed(200.0)))
            .into()
    })
    .size(300.0, 100.0);
    ui.wheel(Query::name("Before"), -80.0 / 48.0);
    assert_eq!(top(&ui, "area"), -40.0);
    ui.send(());
    assert_eq!(top(&ui, "area"), -40.0);
}

#[test]
fn a_tall_area_below_the_window_is_not_visible_in_a_larger_view() {
    let mut ui = areas(|_| {
        let content = column()
            .child(button("Before").height(Length::Fixed(120.0)))
            .child(text_area("line\n".repeat(20)).id("area"));
        column()
            .child(scroll_view(content).height(Length::Fixed(200.0)))
            .into()
    })
    .size(300.0, 100.0);
    assert!(!ui.find(Query::id("area")).is_visible());
    ui.send(());
    assert!(ui.find(Query::id("area")).is_visible());
}

#[test]
fn clipped_overflow_does_not_count_as_a_visible_text_area() {
    let mut ui = areas(|_| {
        let field = text_area("line\n".repeat(20))
            .height(Length::Fixed(300.0))
            .id("area");
        let content = column()
            .child(button("Before").height(Length::Fixed(40.0)))
            .child(row().height(Length::Fixed(40.0)).child(field))
            .child(column().height(Length::Fixed(300.0)));
        column()
            .child(scroll_view(content).height(Length::Fixed(100.0)))
            .into()
    });
    ui.wheel(Query::name("Before"), -2.0);
    let area = ui.find(Query::id("area"));
    assert!(area.bounds().bottom > 100.0 && !area.is_visible());
    ui.send(());
    assert_eq!(focused_id(&ui), "area");
    assert!(ui.find(Query::id("area")).is_visible());

    // The last line is outside the slot. Returning to the field can only show the slot.
    ui.key(ctrl(VirtualKey::End));
    ui.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&ui), "Before");
    ui.wheel(Query::name("Before"), -2.0);
    assert!(!ui.find(Query::id("area")).is_visible());
    ui.send(());
    assert!(ui.find(Query::id("area")).is_visible());
}

#[test]
fn a_caret_beyond_the_right_edge_still_reveals_its_line() {
    let mut ui = areas(|_| {
        let text = "line\n".repeat(40) + &"long ".repeat(80);
        let area = text_area(text)
            .wrap(false)
            .width(Length::Fixed(1200.0))
            .id("area");
        scroll_view(column().child(area)).into()
    })
    .size(300.0, 100.0);
    ui.key(ctrl(VirtualKey::End));
    let field = ui.find(Query::id("area")).bounds();
    assert!(field.right > 300.0 && field.top < 0.0, "{field:?}");
    ui.key(VirtualKey::Home);
    assert_eq!(top(&ui, "area"), field.top);
}

#[test]
fn focusing_an_editor_in_a_list_below_the_window_shows_its_caret() {
    let mut ui = areas(|cx| {
        let list = cx.list(5, 150.0, |_, index, _| {
            if index == 1 {
                text_area("line\n".repeat(20)).id("area").into()
            } else {
                label(format!("Item {index}")).into()
            }
        });
        column().child(list.height(Length::Fixed(300.0))).into()
    })
    .size(300.0, 100.0);
    assert!(!ui.find(Query::id("area")).is_visible());
    ui.send(());
    assert_eq!(focused_id(&ui), "area");
    assert!(ui.find(Query::id("area")).is_visible());
}

#[test]
fn a_fractional_view_origin_does_not_expose_the_editor_below_it() {
    let mut ui = areas(|_| {
        let content = column()
            .child(button("Before").height(Length::Fixed(156.0)))
            .child(text_area("line\n".repeat(20)).id("area"));
        column()
            .child(column().height(Length::Fixed(22.5)))
            .child(scroll_view(content).height(Length::Fixed(100.0)))
            .into()
    })
    .scale(1.5);
    ui.wheel(Query::name("Before"), -56.0 / 48.0);
    assert_eq!(
        top(&ui, "area"),
        ui.find(Query::role(Role::ScrollView)).bounds().bottom
    );
    ui.send(());
    assert!(ui.find(Query::id("area")).is_visible());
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

#[test]
fn a_dialog_closing_a_popup_preserves_its_editors_scroll_position() {
    #[derive(Default)]
    struct Page {
        session: TextSession,
        dialog: bool,
    }

    impl Component for Page {
        type Message = bool;

        fn update(&mut self, dialog: bool, _: &mut Context<Self>) {
            self.dialog = dialog;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let editor = scroll_view(
                text_area("line\n".repeat(40))
                    .id("editor")
                    .session(&self.session),
            )
            .width(Length::Fixed(180.0))
            .height(Length::Fixed(80.0));
            let mut page =
                column().child(popup(button("Open"), editor).open(true, cx.callback(|_| false)));
            if self.dialog {
                page = page.child(modal(button("Done")));
            }
            page.into()
        }
    }

    let mut ui = Harness::new(Page::default()).size(300.0, 300.0);
    ui.wheel(Query::role(Role::ScrollView), -2.0);
    let scrolled = offsets(&ui);
    assert!(scrolled.1 > 0.0);
    ui.send(true);
    assert!(ui.try_find(Query::id("editor")).is_none());
    ui.send(false);
    assert_eq!(offsets(&ui), scrolled);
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

struct Moves {
    docs: [(Rope, TextSession); 2],
    slots: [usize; 2],
    step: usize,
    view: fn(&Self, &mut ViewContext<Self>) -> Element,
}

enum MovesMessage {
    Edit(usize, Rope),
    Place([usize; 2]),
    Step(usize),
    MoveAndReplace,
}

impl Component for Moves {
    type Message = MovesMessage;

    fn update(&mut self, message: MovesMessage, cx: &mut Context<Self>) {
        match message {
            MovesMessage::Edit(doc, text) => self.docs[doc].0 = text,
            MovesMessage::Place(slots) => self.slots = slots,
            MovesMessage::Step(step) => self.step = step,
            MovesMessage::MoveAndReplace => {
                self.step = 1;
                cx.replace_text(&self.docs[0].1, std::iter::once(0..1), "XX");
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(self, cx)
    }
}

impl Moves {
    fn editor(&self, cx: &ViewContext<Self>, id: &'static str, doc: usize) -> Element {
        let (text, session) = &self.docs[doc];
        text_field(text.clone())
            .session(session)
            .id(id)
            .on_change(cx.callback(move |text| MovesMessage::Edit(doc, text)))
            .into()
    }

    /// An editor built during layout, or an empty panel.
    fn fitted(cx: &ViewContext<Self>, id: &'static str, doc: Option<usize>) -> Element {
        cx.responsive(move |page, _, cx| match doc {
            Some(doc) => page.editor(cx, id, doc),
            None => row().into(),
        })
        .height(Length::Fixed(40.0))
        .into()
    }
}

fn moves(view: fn(&Moves, &mut ViewContext<Moves>) -> Element) -> Harness<Moves> {
    Harness::new(Moves {
        docs: ["abc", "xyz"].map(|text| (Rope::from(text.to_string()), TextSession::new())),
        slots: [0, 1],
        step: 0,
        view,
    })
    .size(300.0, 300.0)
}

/// Types at the start of an editor, so that both its caret and its undo history are distinct.
fn type_in(harness: &mut Harness<Moves>, id: &'static str) {
    harness.click(Query::id(id));
    harness.key(VirtualKey::Home);
    harness.type_text("1");
}

/// Checks that an editor has the state `type_in` left, by typing at its caret and undoing all.
fn assert_kept(harness: &mut Harness<Moves>, id: &'static str, doc: usize, original: &str) {
    harness.focus(Query::id(id));
    harness.type_text("2");
    let typed = harness.component().docs[doc].0.to_string();
    assert_eq!(typed, format!("12{original}"));
    harness.key(ctrl(VirtualKey::Letter(b'Z')));
    harness.key(ctrl(VirtualKey::Letter(b'Z')));
    assert_eq!(harness.component().docs[doc].0, original);
}

#[test]
fn document_carets_and_undo_follow_mixed_moves() {
    const IDS: [&str; 2] = ["first", "second"];

    fn editor(page: &Moves, cx: &ViewContext<Moves>, slot: usize) -> Element {
        match page.slots.iter().position(|&s| s == slot) {
            Some(doc) => page.editor(cx, IDS[doc], doc),
            None => row().into(),
        }
    }

    fn view(page: &Moves, cx: &mut ViewContext<Moves>) -> Element {
        let panel = |slot| {
            cx.responsive(move |page, _, cx| editor(page, cx, slot))
                .height(Length::Fixed(40.0))
        };
        let list = cx
            .list(8, 40.0, |page, i, cx| {
                if i < 2 {
                    row().child(editor(page, cx, i + 3)).into()
                } else {
                    label("row").into()
                }
            })
            .height(Length::Fixed(100.0));
        let mut body = column()
            .child(editor(page, cx, 0))
            .child(panel(1))
            .child(panel(2))
            .child(list)
            .child(popup(button("Open"), editor(page, cx, 5)).open(
                page.slots.contains(&5),
                cx.callback(|_| MovesMessage::Step(0)),
            ));
        if page.slots.contains(&6) {
            body = body.child(modal(editor(page, cx, 6)));
        }
        windows([window(body).key(0u64), window(panel(7)).key(1u64)])
    }

    for seed in 1..=32u64 {
        let mut state = seed.wrapping_mul(0x9e3779b97f4a7c15);
        let mut pick = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) as usize % n
        };
        let mut ui = moves(view).size(400.0, 500.0);
        let mut history = ["abc", "xyz"].map(|text| vec![text.to_string()]);
        let mut caret = [None; 2];
        for step in 0..40 {
            let [a, b] = ui.component().slots;
            match pick(8) {
                0..=2 => {
                    let x = pick(8);
                    let y = pick(8);
                    let y = if x == y { (y + 1) % 8 } else { y };
                    let slots = if pick(4) == 0 { [b, a] } else { [x, y] };
                    ui.send(MovesMessage::Place(slots));
                }
                3 => ui.send(MovesMessage::Place([a, b])),
                4 => {
                    ui.window(0u64);
                    ui = ui.size(0.0, 0.0);
                    let x = pick(8);
                    let y = (x + 1 + pick(7)) % 8;
                    ui.send(MovesMessage::Place([x, y]));
                    if pick(2) == 0 {
                        ui.send(MovesMessage::Place([y, x]));
                    }
                    ui = ui.size(400.0, 500.0);
                }
                _ => {
                    let doc = pick(2);
                    let slots = ui.component().slots;
                    let other_window = slots[doc] == 7;
                    if other_window || slots[1 - doc] != 6 {
                        ui.window(u64::from(other_window));
                        ui.focus(Query::id(IDS[doc]));
                        let edits = &mut history[doc];
                        if pick(3) == 0 && edits.len() > 1 {
                            ui.key(ctrl(VirtualKey::Letter(b'Z')));
                            edits.pop();
                            caret[doc] = None;
                        } else {
                            let ch = char::from(b'A' + pick(26) as u8);
                            let at = caret[doc].get_or_insert_with(|| {
                                ui.key(VirtualKey::Home);
                                0
                            });
                            let mut text = edits.last().unwrap().clone();
                            text.insert(*at, ch);
                            ui.type_text(&ch.to_string());
                            // End the undo group without moving the insertion point.
                            ui.key(VirtualKey::Left);
                            ui.key(VirtualKey::Right);
                            *at += 1;
                            edits.push(text);
                        }
                    }
                }
            }
            for (doc, edits) in history.iter().enumerate() {
                assert_eq!(
                    ui.component().docs[doc].0,
                    edits.last().unwrap().as_str(),
                    "seed {seed}, step {step}, doc {doc}"
                );
            }
        }
    }
}

#[test]
fn an_editor_keeps_its_state_when_it_moves_to_an_earlier_panel() {
    for (from, to) in [("first", "second"), ("second", "first")] {
        let mut harness = moves(|page, cx| {
            let first = page.step == 0;
            column()
                .child(Moves::fitted(cx, "first", first.then_some(0)))
                .child(Moves::fitted(cx, "second", (!first).then_some(0)))
                .into()
        });
        let step = |id| usize::from(id == "second");
        harness.send(MovesMessage::Step(step(from)));
        type_in(&mut harness, from);
        harness.send(MovesMessage::Step(step(to)));
        assert_kept(&mut harness, to, 0, "abc");
    }
}

#[test]
#[should_panic(expected = "duplicate text session")]
fn a_session_cannot_appear_in_two_built_panels() {
    moves(|_, cx| {
        column()
            .child(Moves::fitted(cx, "first", Some(0)))
            .child(Moves::fitted(cx, "second", Some(0)))
            .into()
    });
}

#[test]
#[should_panic(expected = "duplicate text session")]
fn a_session_cannot_appear_in_two_windows() {
    moves(|page, cx| {
        windows([
            window(page.editor(cx, "a", 0)),
            window(page.editor(cx, "b", 0)),
        ])
    });
}

#[test]
fn a_request_follows_the_session_out_of_a_minimized_panel() {
    let mut ui = moves(|page, cx| {
        windows([
            window(Moves::fitted(cx, "old", (page.step == 0).then_some(0))).key(0u64),
            window(Moves::fitted(cx, "new", (page.step == 1).then_some(0))).key(1u64),
        ])
    });
    ui.window(0u64);
    let mut ui = ui.size(0.0, 0.0);
    ui.send(MovesMessage::MoveAndReplace);
    assert_eq!(ui.component().docs[0].0, "XXbc");

    let mut ui = moves(|page, cx| {
        let mut root = column().child(Moves::fitted(cx, "old", (page.step == 0).then_some(0)));
        if page.step == 1 {
            root = root.child(page.editor(cx, "new", 0));
        }
        root.into()
    })
    .size(0.0, 0.0);
    ui.send(MovesMessage::MoveAndReplace);
    assert_eq!(ui.component().docs[0].0, "XXbc");
}

#[test]
fn editors_in_panels_keep_their_documents_state_when_they_swap() {
    let mut harness = moves(|page, cx| {
        column()
            .child(Moves::fitted(cx, "first", Some(page.step)))
            .child(Moves::fitted(cx, "second", Some(1 - page.step)))
            .into()
    });
    type_in(&mut harness, "first");
    type_in(&mut harness, "second");
    harness.send(MovesMessage::Step(1));
    assert_kept(&mut harness, "first", 1, "xyz");
    assert_kept(&mut harness, "second", 0, "abc");
}

#[test]
fn a_dialog_takes_the_state_of_an_editor_in_the_popup_it_closes() {
    let mut harness = moves(|page, cx| {
        // The application keeps the popup open, so the dialog closes it on every layout.
        let content = page.editor(cx, "popup", 0);
        let mut column = column().child(
            popup(button("Open"), content).open(true, cx.callback(|_| MovesMessage::Step(1))),
        );
        if page.step == 1 {
            column = column.child(modal(page.editor(cx, "dialog", 0)));
        }
        column.into()
    });
    type_in(&mut harness, "popup");
    harness.send(MovesMessage::Step(1));
    assert_kept(&mut harness, "dialog", 0, "abc");
}

#[test]
fn an_editor_keeps_its_state_when_it_moves_while_minimized() {
    let mut harness = moves(|page, cx| {
        let first = page.step == 0;
        column()
            .child(Moves::fitted(cx, "first", (!first).then_some(0)))
            .child(Moves::fitted(cx, "second", first.then_some(0)))
            .into()
    });
    type_in(&mut harness, "second");
    let mut harness = harness.size(0.0, 0.0);
    harness.send(MovesMessage::Step(1));
    let mut harness = harness.size(300.0, 300.0);
    assert_kept(&mut harness, "first", 0, "abc");
}

/// Stacks an editor and a tall text area, building both again whenever it is arranged.
struct Rebuilt {
    /// Builds each child, given whether the panel is scrolled.
    build: Builder<(usize, bool)>,
}

impl Layout for Rebuilt {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, _: f32, _: &mut Measure) -> Vector2 {
        Vector2::new(200.0, 640.0)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let scrolled = children.visible().top > 0.0;
        let built = [0, 1].map(|index| children.build(&self.build, (index, scrolled)));
        children.rebuild(built);
        for (index, top, height) in [(0, 0.0, 40.0), (1, 40.0, 600.0)] {
            children.measure(index, size.x);
            children.place(index, Rect::from_xywh(0.0, top, size.x, height));
        }
    }
}

/// An editor whose changes the application records and accepts, and requests to make of it.
struct Batch {
    text: Rope,
    session: TextSession,
    changes: Vec<String>,
    accept: bool,
    asked: bool,
    requests: fn(&mut Context<Self>),
    view: fn(&Self, &mut ViewContext<Self>) -> Element,
}

impl Component for Batch {
    type Message = Option<Rope>;

    fn update(&mut self, message: Option<Rope>, cx: &mut Context<Self>) {
        if let Some(text) = message {
            self.changes.push(text.to_string());
            if self.accept {
                self.text = text;
            }
        } else {
            self.asked = true;
            (self.requests)(cx);
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(self, cx)
    }
}

impl Batch {
    fn editor(&self, text: Rope, cx: &ViewContext<Self>) -> Element {
        text_field(text)
            .id("editor")
            .session(&self.session)
            .on_change(cx.callback(Some))
            .height(Length::Fixed(40.0))
            .into()
    }

    /// The editor in a panel that builds it on every layout.
    fn panel(&self, cx: &mut ViewContext<Self>) -> Element {
        let build = cx.builder(|page: &Self, (index, _), cx| match index {
            0 => page.editor(page.text.clone(), cx),
            _ => text_area("line\n".repeat(20)).id("below").into(),
        });
        scroll_view(panel(Rebuilt { build })).into()
    }

    /// The editor in a partly shown row, so that revealing it changes the rows the list builds.
    fn list(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(6, 40.0, |page: &Self, index, cx| match index {
            4 => page.editor(page.text.clone(), cx),
            _ => label("row").into(),
        })
        .id("list")
        .height(Length::Fixed(105.0))
        .into()
    }

    fn new(
        accept: bool,
        view: fn(&Self, &mut ViewContext<Self>) -> Element,
        requests: fn(&mut Context<Self>),
    ) -> Harness<Self> {
        Harness::new(Self {
            text: "abc".to_string().into(),
            session: TextSession::new(),
            changes: Vec::new(),
            accept,
            asked: false,
            requests,
            view,
        })
        .size(300.0, 200.0)
    }
}

#[test]
fn building_an_editor_again_does_not_answer_its_edit() {
    let views: [fn(&Batch, &mut ViewContext<Batch>) -> Element; 2] = [Batch::panel, Batch::list];
    for view in views {
        for accept in [true, false] {
            let mut harness = Batch::new(accept, view, |cx| {
                cx.replace_text("editor", std::iter::once(0..1), "XX");
                cx.select_text("editor", 1..2);
                cx.replace_text("editor", std::iter::once(2..3), "Y");
            });
            if harness.try_find(Query::id("list")).is_some() {
                harness.wheel(Query::id("list"), -0.6);
            }
            harness.send(None);
            assert_eq!(harness.component().changes, ["XXbc", "XXYc"]);
            let text = if accept { "XXYc" } else { "abc" };
            assert_eq!(harness.component().text, text);
            if accept {
                harness.click(Query::id("editor"));
                for undone in ["XXbc", "abc"] {
                    harness.key(ctrl(VirtualKey::Letter(b'Z')));
                    assert_eq!(harness.component().text, undone);
                }
            }
        }
    }
}

#[test]
fn a_different_value_built_before_the_answer_starts_new_history() {
    let mut harness = Batch::new(
        true,
        |_, cx| {
            let build = cx.builder(|page: &Batch, (index, scrolled), cx| match index {
                0 if scrolled && page.text == "abc" => page.editor("Kabc".to_string().into(), cx),
                0 => page.editor(page.text.clone(), cx),
                _ => text_area("line\n".repeat(20)).id("below").into(),
            });
            scroll_view(panel(Rebuilt { build })).into()
        },
        |cx| {
            cx.replace_text("editor", std::iter::once(0..0), "K");
            cx.select_text("below", 90..90);
            cx.replace_text("editor", std::iter::once(1..2), "Z");
        },
    );
    harness.send(None);
    assert_eq!(harness.component().changes, ["Kabc", "KZbc"]);
    harness.focus(Query::id("editor"));
    for _ in 0..2 {
        harness.key(ctrl(VirtualKey::Letter(b'Z')));
        assert_eq!(harness.component().text, "Kabc");
    }
}
