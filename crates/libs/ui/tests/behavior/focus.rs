use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The entries of `log` after the first `seen`, which then counts them too.
fn fresh<T: Clone>(log: &[T], seen: &mut usize) -> Vec<T> {
    let entries = log[*seen..].to_vec();
    *seen = log.len();
    entries
}

/// The role of the focused element.
#[track_caller]
fn focused_role<C: Component>(harness: &Harness<C>) -> Option<Role> {
    harness.focused().expect("nothing is focused").role()
}

/// Whether the focused element is a selected list row.
#[track_caller]
fn focused_selected_row<C: Component>(harness: &Harness<C>) -> bool {
    let focused = harness.focused().expect("nothing is focused");
    (focused.role(), focused.selected()) == (Some(Role::ListItem), Some(true))
}

/// The automation id of the focused element.
#[track_caller]
fn focused_id<C: Component>(harness: &Harness<C>) -> Option<String> {
    harness
        .focused()
        .expect("nothing is focused")
        .automation_id()
        .map(str::to_string)
}

fn ctrl(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).ctrl()
}

fn shift(key: VirtualKey) -> Shortcut {
    Shortcut::new(key).shift()
}

/// Whether the popup of the anchor with this name is open.
#[track_caller]
fn is_open<C: Component>(harness: &Harness<C>, anchor: &str) -> bool {
    harness.find(Query::name(anchor)).expanded() == Some(true)
}

struct Focuser {
    value: String,
    extra: bool,
    task: Option<Task>,
}

#[derive(Clone)]
enum FocusMessage {
    Changed(String),
    Focus(&'static str),
    Reveal(&'static str),
    /// Focuses the first and reveals the second in one update.
    FocusReveal(&'static str, &'static str),
    Add,
    Later(u64, &'static str),
}

impl Component for Focuser {
    type Message = FocusMessage;

    fn update(&mut self, message: FocusMessage, cx: &mut Context<Self>) {
        match message {
            FocusMessage::Changed(value) => self.value = value,
            FocusMessage::Focus(id) => cx.focus(id),
            FocusMessage::Reveal(id) => cx.reveal(id),
            FocusMessage::FocusReveal(focus, reveal) => {
                cx.reveal(reveal);
                cx.focus(focus);
            }
            FocusMessage::Add => {
                self.extra = true;
                cx.focus("extra");
            }
            FocusMessage::Later(ms, id) => {
                let timer = cx.timer(Duration::from_millis(ms));
                self.task = Some(cx.spawn(async move {
                    timer.await;
                    FocusMessage::Focus(id)
                }));
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut column = column()
            .child(
                text_field(self.value.clone())
                    .on_change(cx.callback(FocusMessage::Changed))
                    .id("name"),
            )
            .child(button("Go").id("go"))
            .child(
                scroll_view(
                    column()
                        .child(label("x").height(Length::Fixed(200.0)))
                        .child(button("Inner").id("inner"))
                        .child(label("gap").height(Length::Fixed(200.0)))
                        .child(label("Deep").id("deep")),
                )
                .height(Length::Fixed(60.0))
                .id("panel"),
            )
            .child(popup(
                button("Open").id("open"),
                column().child(button("A")).child(button("B").id("b")),
            ))
            .child(label("plain").id("plain"));
        if self.extra {
            column = column.child(button("Extra").id("extra"));
        }
        column.into()
    }
}

fn focuser() -> Harness<Focuser> {
    Harness::new(Focuser {
        value: String::new(),
        extra: false,
        task: None,
    })
    .size(300.0, 400.0)
}

#[test]
fn reveal_requests_scroll_an_element_into_view_without_moving_focus() {
    let mut harness = focuser();
    harness.send(FocusMessage::Focus("name"));
    assert!(!harness.find(Query::name("Inner")).is_visible());
    harness.send(FocusMessage::Reveal("inner"));
    assert!(harness.find(Query::name("Inner")).is_visible());
    assert_eq!(focused_id(&harness).as_deref(), Some("name"));

    // The target need not be focusable.
    assert!(!harness.find(Query::name("Deep")).is_visible());
    harness.send(FocusMessage::Reveal("deep"));
    assert!(harness.find(Query::name("Deep")).is_visible());
    assert!(!harness.find(Query::name("Inner")).is_visible());
    assert_eq!(focused_id(&harness).as_deref(), Some("name"));

    // A request that finds nothing is dropped.
    harness.send(FocusMessage::Reveal("missing"));
    assert_eq!(focused_id(&harness).as_deref(), Some("name"));
}

#[test]
fn a_reveal_request_applies_after_a_focus_request() {
    let mut harness = focuser();
    harness.send(FocusMessage::FocusReveal("inner", "deep"));
    assert_eq!(focused_id(&harness).as_deref(), Some("inner"));
    assert!(harness.find(Query::name("Deep")).is_visible());
    assert!(!harness.find(Query::name("Inner")).is_visible());
}

#[test]
fn a_reveal_can_reverse_a_pending_focus_scroll() {
    let mut ui = focuser();
    ui.send(FocusMessage::Reveal("deep"));
    assert!(ui.find(Query::name("Deep")).is_visible());
    ui.send(FocusMessage::FocusReveal("inner", "deep"));
    assert_eq!(focused_id(&ui).as_deref(), Some("inner"));
    assert!(ui.find(Query::name("Deep")).is_visible());
}

struct Requests(fn(&mut ViewContext<Self>) -> Element);

impl Component for Requests {
    type Message = (&'static str, &'static str);

    fn update(&mut self, (focus, reveal): Self::Message, cx: &mut Context<Self>) {
        cx.focus(focus);
        cx.reveal(reveal);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.0)(cx)
    }
}

#[test]
fn reveal_can_scroll_to_a_zero_height_end_marker() {
    let mut ui = Harness::new(Requests(|_| {
        let items = column()
            .child(button("First").id("first"))
            .child(column().height(Length::Fixed(400.0)))
            .child(button("Last"))
            .child(column().height(Length::Fixed(0.0)).id("end"));
        scroll_view(items).into()
    }))
    .size(300.0, 100.0);
    assert!(!ui.find(Query::name("Last")).is_visible());
    ui.send(("first", "end"));
    assert_eq!(ui.find(Query::name("Last")).bounds().bottom, 100.0);
}

#[test]
fn revealing_an_already_visible_edge_preserves_a_fractional_glide() {
    let mut ui = Harness::new(Requests(|_| {
        scroll_view(
            column()
                .child(button("Before").height(Length::Fixed(74.0)))
                .child(button("Edge").id("edge").height(Length::Fixed(40.0)))
                .child(column().height(Length::Fixed(200.0))),
        )
        .into()
    }))
    .size(300.0, 100.0);
    ui.set_animate(true);
    ui.wheel(Query::name("Before"), -1.0);
    let edge = |ui: &Harness<Requests>| ui.find(Query::id("edge")).bounds().bottom;
    assert_eq!(edge(&ui), 100.0);
    ui.send(("missing", "edge"));
    ui.advance(Duration::from_secs(1));
    assert_eq!(edge(&ui), 66.0);
}

#[test]
fn revealing_a_row_at_a_fractional_list_offset_stops_the_glide() {
    let mut ui = Harness::new(Requests(|cx| {
        cx.list(20, 38.0, |_, i, _| {
            let item = button(format!("Item {i}")).height(Length::Fill(1.0));
            column()
                .child(if i == 2 { item.id("item2") } else { item })
                .into()
        })
        .into()
    }))
    .size(300.0, 81.0);
    ui.set_animate(true);
    ui.wheel(Query::role(Role::List), -1.0);
    assert_eq!(ui.find(Query::id("item2")).bounds().bottom, 81.0);
    ui.send(("missing", "item2"));
    ui.advance(Duration::from_secs(1));
    assert!(ui.find(Query::id("item2")).is_visible());
}

#[test]
fn a_reveal_can_reverse_a_horizontal_focus_scroll() {
    let mut ui = Harness::new(Requests(|_| {
        scroll_view(
            row()
                .child(button("First").id("first").width(Length::Fixed(100.0)))
                .child(button("Last").id("last").width(Length::Fixed(100.0))),
        )
        .horizontal(true)
        .into()
    }))
    .size(100.0, 100.0);
    ui.send(("last", "first"));
    assert_eq!(focused_id(&ui).as_deref(), Some("last"));
    assert_eq!(ui.find(Query::id("first")).bounds().left, 0.0);
}

#[test]
fn reversing_an_outer_scroll_keeps_the_inner_focus_scroll() {
    let mut ui = Harness::new(Requests(|_| {
        let inner = scroll_view(
            column()
                .child(column().height(Length::Fixed(200.0)))
                .child(button("Last").id("last").height(Length::Fixed(100.0))),
        )
        .height(Length::Fixed(100.0));
        scroll_view(
            column()
                .child(button("First").id("first").height(Length::Fixed(100.0)))
                .child(inner),
        )
        .into()
    }))
    .size(300.0, 100.0);
    ui.send(("last", "first"));
    assert_eq!(focused_id(&ui).as_deref(), Some("last"));
    assert_eq!(ui.find(Query::id("first")).bounds().top, 0.0);
    assert_eq!(ui.find(Query::id("last")).bounds().top, 100.0);
}

#[test]
fn a_reveal_checks_the_text_area_at_the_pending_scroll_position() {
    let mut ui = Harness::new(Requests(|_| {
        scroll_view(
            column()
                .child(text_area("line\n".repeat(20)).id("area"))
                .child(column().height(Length::Fixed(200.0)))
                .child(button("After").id("after")),
        )
        .into()
    }))
    .size(320.0, 100.0);
    ui.send(("after", "area"));
    assert_eq!(focused_id(&ui).as_deref(), Some("after"));
    assert!(ui.find(Query::id("area")).is_visible());
}

#[test]
fn a_reveal_after_focus_shows_the_whole_retained_row() {
    let mut ui = Harness::new(Requests(|cx| {
        cx.list(20, 40.0, |_, i, _| {
            let item = button(format!("Item {i}")).height(Length::Fixed(40.0));
            column()
                .key(i + 1)
                .child(match i {
                    2 => item.id("two"),
                    19 => item.id("last"),
                    _ => item,
                })
                .into()
        })
        .into()
    }))
    .size(320.0, 100.0);
    let list = Query::role(Role::List);
    let item = |name| Query::role(Role::Button).and(Query::name(name));
    ui.wheel(list.clone(), -100.0);
    ui.focus(item("Item 19"));
    // Focus keeps the last row built while the list is back at the top.
    ui.wheel(list, 100.0);
    assert_eq!(ui.find(item("Item 0")).bounds().top, 0.0);
    ui.send(("two", "last"));
    assert_eq!(focused_id(&ui).as_deref(), Some("two"));
    assert_eq!(ui.find(item("Item 19")).bounds().bottom, 100.0);
}

#[test]
fn focus_requests_find_the_first_focusable_element_with_the_id() {
    let mut harness = focuser();
    harness.send(FocusMessage::Focus("go"));
    assert_eq!(focused_id(&harness).as_deref(), Some("go"));

    // An id on a container focuses the first focusable element inside it, scrolled into view.
    assert!(!harness.find(Query::name("Inner")).is_visible());
    harness.send(FocusMessage::Focus("panel"));
    assert_eq!(focused(&harness), "Inner");
    assert!(harness.find(Query::name("Inner")).is_visible());

    // Requests that find nothing focusable leave focus alone.
    harness.send(FocusMessage::Focus("plain"));
    harness.send(FocusMessage::Focus("missing"));
    assert_eq!(focused(&harness), "Inner");
}

#[test]
fn focus_requests_find_elements_declared_by_the_same_update() {
    let mut harness = focuser();
    harness.send(FocusMessage::Add);
    assert_eq!(focused_id(&harness).as_deref(), Some("extra"));
}

#[test]
fn focus_requests_stay_inside_an_open_popup() {
    let mut harness = focuser();
    harness.send(FocusMessage::Focus("open"));
    harness.key(VirtualKey::Enter);
    assert!(is_open(&harness, "Open"));
    assert_eq!(focused(&harness), "A");

    harness.send(FocusMessage::Focus("go"));
    assert_eq!(focused(&harness), "A");
    harness.send(FocusMessage::Focus("b"));
    assert_eq!(focused(&harness), "B");
}

#[test]
fn tasks_request_focus_on_the_window_clock() {
    let mut harness = focuser();
    harness.send(FocusMessage::Later(100, "go"));
    harness.advance(Duration::from_millis(99));
    assert_eq!(focused_id(&harness).as_deref(), Some("name"));
    harness.advance(Duration::from_millis(1));
    assert_eq!(focused_id(&harness).as_deref(), Some("go"));
}

#[derive(Clone, Debug, PartialEq)]
enum GateMessage {
    Enable(bool),
    Click(&'static str),
    Edit(String),
    Select(usize),
}

/// Controls of every focusable kind inside a container that can be disabled, then a button
/// outside it.
struct Gate {
    enabled: bool,
    value: String,
    log: Vec<GateMessage>,
}

impl Component for Gate {
    type Message = GateMessage;

    fn update(&mut self, message: GateMessage, _: &mut Context<Self>) {
        match &message {
            GateMessage::Enable(enabled) => self.enabled = *enabled,
            GateMessage::Edit(value) => self.value.clone_from(value),
            _ => {}
        }
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = cx
            .list(10, 30.0, |_: &Self, index, cx| {
                button(format!("Row {index}"))
                    .on_click(cx.message(GateMessage::Click("row")))
                    .into()
            })
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .on_select(cx.callback(GateMessage::Select));
        column()
            .align(Align::Start)
            .child(
                column()
                    .align(Align::Start)
                    .enabled(self.enabled)
                    .child(button("Inner").on_click(cx.message(GateMessage::Click("button"))))
                    .child(
                        text_field(self.value.clone())
                            .width(Length::Fixed(100.0))
                            .on_change(cx.callback(GateMessage::Edit)),
                    )
                    .child(
                        label("Go ")
                            .span(span("there").on_click(cx.message(GateMessage::Click("link")))),
                    )
                    .child(rows),
            )
            .child(button("Outside").on_click(cx.message(GateMessage::Click("outside"))))
            .into()
    }
}

#[test]
fn disabled_containers_disable_everything_inside() {
    let mut harness = Harness::new(Gate {
        enabled: true,
        value: String::new(),
        log: Vec::new(),
    })
    .size(300.0, 300.0);
    let gated = || {
        [
            Query::name("Inner"),
            Query::role(Role::Edit),
            Query::role(Role::Link),
            Query::role(Role::List),
        ]
    };

    // Focus the field, then disable the container: focus leaves for the outside button.
    harness.click(Query::role(Role::Edit));
    assert_eq!(focused_role(&harness), Some(Role::Edit));
    harness.send(GateMessage::Enable(false));
    assert_eq!(focused(&harness), "Outside");
    for query in gated() {
        assert!(!harness.find(query).is_enabled());
    }
    let seen = harness.component().log.len();

    for query in gated() {
        harness.click(query);
    }
    harness.type_text("x");
    assert_eq!(focused(&harness), "Outside");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Outside");
    let log = harness.component().log[seen..].to_vec();
    assert!(log.is_empty(), "{log:?}");

    // The disabled list still scrolls.
    let first =
        || Query::name("Row 0").and(Query::role(Role::ListItem).and(Query::selected(false)));
    let top = harness.find(first()).bounds().top;
    harness.wheel(Query::role(Role::List), -1.0);
    let row = harness.try_find(first());
    assert!(row.is_none_or(|row| row.bounds().top < top));

    harness.send(GateMessage::Enable(true));
    for (index, query) in gated().into_iter().enumerate() {
        assert!(harness.find(query.clone()).is_enabled());
        harness.click(query);
        if index == 1 {
            assert_eq!(focused_role(&harness), Some(Role::Edit));
        }
    }
    let log = harness.component().log.clone();
    assert!(log.contains(&GateMessage::Click("button")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("row")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("link")), "{log:?}");
}

#[derive(Clone, Debug, PartialEq)]
enum KeyMessage {
    Log(&'static str),
    Field(String),
    Area(String),
}

/// Key bindings at several depths, around a field and a text area that use keys themselves.
struct Keys {
    field: String,
    area: String,
    log: Vec<&'static str>,
}

impl Component for Keys {
    type Message = KeyMessage;

    fn update(&mut self, message: KeyMessage, _: &mut Context<Self>) {
        match message {
            KeyMessage::Log(entry) => self.log.push(entry),
            KeyMessage::Field(value) => self.field = value,
            KeyMessage::Area(value) => self.area = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let log = |entry| cx.message(KeyMessage::Log(entry));
        column()
            .on_key(ctrl(VirtualKey::Letter(b's')), log("save"))
            .on_key(ctrl(VirtualKey::Digit(b'1')), log("one"))
            .on_key(VirtualKey::Other, log("other"))
            .on_key(VirtualKey::Function(5), log("refresh"))
            .on_key(ctrl(VirtualKey::Space), log("pause"))
            .child(
                row()
                    .on_key(VirtualKey::Left, log("row left"))
                    .child(
                        button("A")
                            .on_click(log("click a"))
                            .on_key(VirtualKey::Delete, log("a first"))
                            .on_key(VirtualKey::Delete, log("a last")),
                    )
                    .child(button("B").on_key(VirtualKey::Left, log("b left")))
                    .child(
                        text_field(self.field.clone())
                            .on_change(cx.callback(KeyMessage::Field))
                            .on_key(VirtualKey::Enter, log("submit")),
                    ),
            )
            .child(
                text_area(self.area.clone())
                    .on_change(cx.callback(KeyMessage::Area))
                    .on_key(VirtualKey::Enter, log("area enter"))
                    .on_key(ctrl(VirtualKey::Enter), log("area submit"))
                    .height(Length::Fixed(60.0)),
            )
            .into()
    }
}

#[test]
fn key_bindings_route_from_focus_outward() {
    let mut harness = Harness::new(Keys {
        field: "ab".into(),
        area: String::new(),
        log: Vec::new(),
    })
    .size(300.0, 300.0);
    let mut seen = 0;
    let mut press = |harness: &mut Harness<Keys>, key: Shortcut| {
        harness.key(key);
        fresh(&harness.component().log, &mut seen)
    };
    let (left, enter) = (VirtualKey::Left, VirtualKey::Enter);
    let save = ctrl(VirtualKey::Letter(b'S'));

    assert_eq!(focused(&harness), "A");
    // Unrecognized keys can't be told apart, so they never match.
    assert!(press(&mut harness, VirtualKey::Other.into()).is_empty());
    assert_eq!(press(&mut harness, left.into()), ["row left"]);
    assert!(press(&mut harness, shift(left)).is_empty());
    assert!(press(&mut harness, ctrl(left)).is_empty());
    assert_eq!(press(&mut harness, save), ["save"]);
    assert_eq!(press(&mut harness, VirtualKey::Delete.into()), ["a last"]);
    // Unbound keys keep their built-in behavior.
    assert_eq!(press(&mut harness, enter.into()), ["click a"]);

    harness.key(VirtualKey::Tab);
    assert_eq!(press(&mut harness, left.into()), ["b left"]);

    // The field keeps its editing keys but not Enter or Ctrl shortcuts.
    harness.key(VirtualKey::Tab);
    assert!(press(&mut harness, left.into()).is_empty());
    assert!(press(&mut harness, VirtualKey::Home.into()).is_empty());
    assert!(press(&mut harness, VirtualKey::Delete.into()).is_empty());
    assert_eq!(harness.component().field, "b");
    assert_eq!(press(&mut harness, enter.into()), ["submit"]);
    assert_eq!(
        press(&mut harness, VirtualKey::Function(5).into()),
        ["refresh"]
    );
    assert_eq!(press(&mut harness, save), ["save"]);
    assert_eq!(press(&mut harness, ctrl(VirtualKey::Digit(b'1'))), ["one"]);
    assert_eq!(press(&mut harness, ctrl(VirtualKey::Space)), ["pause"]);
    assert_eq!(harness.component().field, "b");
    harness.type_text(" ");
    assert_eq!(harness.component().field, " b");

    // A text area keeps Enter, but not Ctrl+Enter.
    harness.key(VirtualKey::Tab);
    assert!(press(&mut harness, enter.into()).is_empty());
    assert_eq!(harness.component().area, "\n");
    assert_eq!(press(&mut harness, ctrl(enter)), ["area submit"]);
    assert_eq!(harness.component().area, "\n");
}

/// Key handlers on a column of two buttons and on the row around it.
struct Presses {
    log: Vec<&'static str>,
}

impl Component for Presses {
    type Message = &'static str;

    fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = cx.message("inner");
        let dropped = cx.message("dropped");
        let outer = cx.message("outer");
        let shortcut = cx.message("shortcut");
        let buttons = column()
            .child(button("A").on_click(cx.message("a")))
            .child(button("B").on_click(cx.message("b")))
            .on_key_press(move |press| match press.event().key {
                // The requests apply once, in order.
                VirtualKey::Function(3) => {
                    let next = 1 - press.target_child().unwrap();
                    press.focus_child(next);
                    press.call(&inner, ());
                    true
                }
                // Declining drops the requests made.
                VirtualKey::Function(4) => {
                    press.focus_child(1);
                    press.call(&dropped, ());
                    false
                }
                _ => false,
            })
            // Tried before the handler declared earlier on the same element.
            .on_key(VirtualKey::Function(5), shortcut);
        row()
            .child(buttons)
            .on_key_press(move |press| {
                if press.event().key != VirtualKey::Function(4)
                    && press.event().key != VirtualKey::Function(5)
                {
                    return false;
                }
                assert_eq!(press.target_child(), Some(0));
                assert!(!press.has_focus());
                press.call(&outer, ());
                true
            })
            .into()
    }
}

#[test]
fn key_handlers_bubble_until_one_uses_the_key() {
    let mut harness = Harness::new(Presses { log: Vec::new() }).size(300.0, 300.0);
    let mut seen = 0;
    let mut press = |harness: &mut Harness<Presses>, number| {
        harness.key(VirtualKey::Function(number));
        fresh(&harness.component().log, &mut seen)
    };
    assert_eq!(focused(&harness), "A");

    assert_eq!(press(&mut harness, 3), ["inner"]);
    assert_eq!(focused(&harness), "B");
    assert_eq!(press(&mut harness, 3), ["inner"]);
    assert_eq!(focused(&harness), "A");
    assert_eq!(press(&mut harness, 4), ["outer"]);
    assert_eq!(focused(&harness), "A");
    assert_eq!(press(&mut harness, 5), ["shortcut"]);
    assert!(press(&mut harness, 6).is_empty());
    // A key no handler uses keeps its built-in behavior.
    harness.key(VirtualKey::Enter);
    assert_eq!(fresh(&harness.component().log, &mut seen), ["a"]);
}

/// Bindings on Escape and Left around a roving pair, one resizable, and a popup holding a field.
struct Routing {
    field: String,
    log: Vec<&'static str>,
}

impl Component for Routing {
    type Message = std::result::Result<&'static str, String>;

    fn update(
        &mut self,
        message: std::result::Result<&'static str, String>,
        _: &mut Context<Self>,
    ) {
        match message {
            Ok(entry) => self.log.push(entry),
            Err(value) => self.field = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let field = self.field.clone();
        let edit = cx.callback(Err);
        column()
            .on_key(VirtualKey::Escape, cx.message(Ok("bound")))
            .on_key(VirtualKey::Left, cx.message(Ok("bound")))
            .on_key(ctrl(VirtualKey::Right), cx.message(Ok("bound")))
            .child(
                row()
                    .roving(Roving::Focus)
                    .child(
                        button("A")
                            .on_click(cx.message(Ok("a")))
                            .on_set_width(cx.callback(|_| Ok("resized"))),
                    )
                    .child(button("B").on_click(cx.message(Ok("b")))),
            )
            .child(popup_with(button("Open"), move || {
                text_field(field).on_change(edit).into()
            }))
            .into()
    }
}

#[test]
fn keys_route_through_their_stages_in_order() {
    let mut harness = Harness::new(Routing {
        field: "ab".into(),
        log: Vec::new(),
    })
    .size(300.0, 300.0);
    let mut seen = 0;
    let mut log = |harness: &Harness<Routing>| fresh(&harness.component().log, &mut seen);
    assert_eq!(focused(&harness), "A");

    // Resizing the focused element is its default, so a binding around it comes first, and
    // roving focus takes the keys bindings leave.
    harness.key(ctrl(VirtualKey::Right));
    assert_eq!(log(&harness), ["bound"]);
    harness.key(ctrl(VirtualKey::Left));
    assert_eq!(log(&harness), ["resized"]);
    assert_eq!(focused(&harness), "A");
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "B");
    harness.key(VirtualKey::Left);
    assert_eq!(log(&harness), ["bound"]);
    assert_eq!(focused(&harness), "B");

    // A field's editing keys come before bindings.
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert!(is_open(&harness, "Open"));
    assert_eq!(focused_role(&harness), Some(Role::Edit));
    harness.key(VirtualKey::End);
    harness.key(VirtualKey::Left);
    harness.key(VirtualKey::Delete);
    assert!(log(&harness).is_empty());
    assert_eq!(harness.component().field, "a");

    // Escape closes the popup before the bindings see it, and reaches them once none is open.
    harness.key(VirtualKey::Escape);
    assert!(!is_open(&harness, "Open"));
    assert!(log(&harness).is_empty());
    harness.key(VirtualKey::Escape);
    assert_eq!(log(&harness), ["bound"]);
}

/// A popup beside a resizable anchor, then a tree list, in a column with a Ctrl+Left shortcut.
struct Builtins(Vec<&'static str>);

impl Component for Builtins {
    type Message = &'static str;

    fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
        self.0.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let more = button("More").on_set_width(cx.callback(|_| "more"));
        column()
            .on_key(ctrl(VirtualKey::Left), cx.message("outer"))
            .child(popup_with(more, || button("Inner").into()).beside())
            .child(
                cx.list(2, 30.0, |_, index, _| label(index.to_string()).into())
                    .tree(|_| TreeItem {
                        depth: 0,
                        expanded: Some(false),
                    })
                    .selected(Some(0))
                    .on_expand(cx.callback(|_| "expand"))
                    .height(Length::Fixed(100.0)),
            )
            .into()
    }
}

#[test]
fn side_popups_take_no_arrow_keys_and_tree_lists_leave_ctrl_arrows_alone() {
    let mut harness = Harness::new(Builtins(Vec::new())).size(300.0, 300.0);
    let mut seen = 0;
    let mut press = |harness: &mut Harness<Builtins>, key: Shortcut| {
        harness.key(key);
        fresh(&harness.component().0, &mut seen)
    };
    assert_eq!(focused(&harness), "More");

    // Placing a popup beside its anchor gives it no keys: Right and Left are a submenu's, which
    // its menu item adds. Ctrl+Right still resizes the anchor.
    assert_eq!(press(&mut harness, ctrl(VirtualKey::Right)), ["more"]);
    harness.key(VirtualKey::Right);
    assert!(!is_open(&harness, "More"));
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "Inner");
    harness.key(VirtualKey::Left);
    assert!(is_open(&harness, "More"));
    harness.key(VirtualKey::Escape);
    assert_eq!(focused(&harness), "More");

    // A tree list leaves Ctrl+Left and Ctrl+Right to outer bindings and scrolling.
    harness.key(VirtualKey::Tab);
    assert!(focused_selected_row(&harness));
    assert_eq!(press(&mut harness, ctrl(VirtualKey::Left)), ["outer"]);
    assert_eq!(press(&mut harness, VirtualKey::Right.into()), ["expand"]);
}

/// Default key handlers on a roving pair and on the column around it, which binds Right, with an
/// expanded tree list and a field.
struct Defaults {
    field: String,
    log: Vec<&'static str>,
}

impl Component for Defaults {
    type Message = std::result::Result<&'static str, String>;

    fn update(
        &mut self,
        message: std::result::Result<&'static str, String>,
        _: &mut Context<Self>,
    ) {
        match message {
            Ok(entry) => self.log.push(entry),
            Err(value) => self.field = value,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = cx.message(Ok("inner default"));
        let outer = cx.message(Ok("outer default"));
        column()
            .on_key(VirtualKey::Right, cx.message(Ok("bound")))
            .on_key_default(move |press| {
                let space = press.event().key == VirtualKey::Space && press.event().ctrl;
                let claimed = matches!(
                    press.event().key,
                    VirtualKey::Function(2 | 3) | VirtualKey::Down | VirtualKey::Left
                );
                if !space && !claimed {
                    return false;
                }
                press.call(&outer, ());
                true
            })
            .child(
                row()
                    .roving(Roving::Focus)
                    .on_key_default(move |press| {
                        if press.event().key != VirtualKey::Function(2) {
                            return false;
                        }
                        press.call(&inner, ());
                        true
                    })
                    .child(button("A"))
                    .child(button("B")),
            )
            .child(
                cx.list(1, 30.0, |_, index, _| label(index.to_string()).into())
                    .tree(|_| TreeItem {
                        depth: 0,
                        expanded: Some(true),
                    })
                    .selected(Some(0))
                    .on_expand(cx.callback(|_| Ok("expand")))
                    .height(Length::Fixed(100.0)),
            )
            .child(text_field(self.field.clone()).on_change(cx.callback(Err)))
            .into()
    }
}

#[test]
fn default_key_handlers_follow_bindings_from_focus_outward() {
    let mut harness = Harness::new(Defaults {
        field: String::new(),
        log: Vec::new(),
    })
    .size(300.0, 300.0);
    let mut seen = 0;
    let mut press = |harness: &mut Harness<Defaults>, key: Shortcut| {
        harness.key(key);
        fresh(&harness.component().log, &mut seen)
    };
    assert_eq!(focused(&harness), "A");

    // The innermost default that uses a key wins, and one that declines passes it outward.
    assert_eq!(
        press(&mut harness, VirtualKey::Function(2).into()),
        ["inner default"]
    );
    assert_eq!(
        press(&mut harness, VirtualKey::Function(3).into()),
        ["outer default"]
    );
    // Roving focus is the group's default, so it comes before the column's.
    assert!(press(&mut harness, VirtualKey::Down.into()).is_empty());
    assert_eq!(focused(&harness), "B");
    // Bindings come before defaults, even those of the roving group.
    assert_eq!(press(&mut harness, VirtualKey::Right.into()), ["bound"]);
    assert_eq!(focused(&harness), "B");

    // A tree's keys are the list's defaults: an outer binding takes Right, and Left collapses
    // the row before the column's default sees it.
    harness.key(VirtualKey::Tab);
    assert!(focused_selected_row(&harness));
    assert_eq!(press(&mut harness, VirtualKey::Right.into()), ["bound"]);
    assert_eq!(press(&mut harness, VirtualKey::Left.into()), ["expand"]);

    // A field passes a key it does not edit with to the defaults outside it.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused_role(&harness), Some(Role::Edit));
    assert_eq!(
        press(&mut harness, ctrl(VirtualKey::Space)),
        ["outer default"]
    );
    assert_eq!(harness.component().field, "");
}

/// A button, a list wider than its viewport with a button in its header and a default taking End,
/// and a popup whose first item F2 replaces, in a column whose default takes the keys they use.
struct Owned {
    selected: Option<usize>,
    replaced: bool,
    log: Vec<String>,
}

impl Component for Owned {
    type Message = String;

    fn update(&mut self, message: String, _: &mut Context<Self>) {
        if let Some(index) = message.strip_prefix("select ") {
            self.selected = index.parse().ok();
        }
        self.replaced |= message == "replace";
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let outer = cx.callback(|key: VirtualKey| format!("outer {key:?}"));
        let own = cx.message("list End".to_string());
        let replaced = self.replaced;
        column()
            .on_key(VirtualKey::Function(2), cx.message("replace".to_string()))
            .on_key_default(move |press| {
                let key = press.event().key;
                if !matches!(
                    key,
                    VirtualKey::Enter
                        | VirtualKey::Space
                        | VirtualKey::Down
                        | VirtualKey::Left
                        | VirtualKey::Right
                ) {
                    return false;
                }
                press.call(&outer, key);
                true
            })
            .child(button("A").on_click(cx.message("click".to_string())))
            .child(
                cx.list(3, 30.0, |_, index, _| label(index.to_string()).into())
                    .header(
                        row()
                            .width(Length::Fixed(400.0))
                            .height(Length::Fixed(30.0))
                            .child(button("H")),
                    )
                    .selected(self.selected)
                    .on_select(cx.callback(|index| format!("select {index}")))
                    .on_invoke(cx.callback(|index| format!("invoke {index}")))
                    .on_key_default(move |press| {
                        if press.event().key != VirtualKey::End {
                            return false;
                        }
                        press.call(&own, ());
                        true
                    })
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(150.0)),
            )
            .child(popup_with(button("Open"), move || {
                let first: Element = if replaced {
                    label("gone").into()
                } else {
                    button("X").into()
                };
                column().child(first).child(button("Y")).into()
            }))
            .into()
    }
}

#[test]
fn an_elements_own_keys_come_before_outer_defaults() {
    let mut harness = Harness::new(Owned {
        selected: Some(0),
        replaced: false,
        log: Vec::new(),
    })
    .size(300.0, 400.0);
    let mut seen = 0;
    let mut press = |harness: &mut Harness<Owned>, key: VirtualKey| {
        harness.key(key);
        fresh(&harness.component().log, &mut seen)
    };
    // The header scrolls with the rows.
    let left = |harness: &Harness<Owned>| harness.find(Query::name("H")).bounds().left;
    let start = left(&harness);

    // A button's activation keys are its own.
    assert_eq!(focused(&harness), "A");
    assert_eq!(press(&mut harness, VirtualKey::Enter), ["click"]);
    assert_eq!(press(&mut harness, VirtualKey::Space), ["click"]);

    // A list's navigation keys are its own, and so are Left and Right while it can scroll that
    // way; at its edge they pass outward. They are not the keys of an element inside the list.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "H");
    assert_eq!(press(&mut harness, VirtualKey::Down), ["outer Down"]);
    harness.key(VirtualKey::Tab);
    assert!(focused_selected_row(&harness));
    assert_eq!(focused(&harness), "0");
    assert_eq!(press(&mut harness, VirtualKey::Down), ["select 1"]);
    assert_eq!(press(&mut harness, VirtualKey::Enter), ["invoke 1"]);
    // A default declared on the list comes before its own keys.
    assert_eq!(press(&mut harness, VirtualKey::End), ["list End"]);
    assert!(press(&mut harness, VirtualKey::Right).is_empty());
    assert!(left(&harness) < start);
    assert!(press(&mut harness, VirtualKey::Left).is_empty());
    assert_eq!(left(&harness), start);
    assert_eq!(press(&mut harness, VirtualKey::Left), ["outer Left"]);

    // An open popup's arrow keys are its own.
    harness.key(VirtualKey::Tab);
    assert!(press(&mut harness, VirtualKey::Enter).is_empty());
    assert_eq!(focused(&harness), "X");
    assert!(press(&mut harness, VirtualKey::Down).is_empty());
    assert_eq!(focused(&harness), "Y");

    // With its focused item removed, the popup still takes them.
    assert!(press(&mut harness, VirtualKey::Up).is_empty());
    assert_eq!(focused(&harness), "X");
    assert_eq!(press(&mut harness, VirtualKey::Function(2)), ["replace"]);
    assert!(press(&mut harness, VirtualKey::Down).is_empty());
    assert_eq!(focused(&harness), "Y");
}

/// A focusable roving row and a roving row holding a popup, in a column whose default takes Left.
struct Layers(Vec<&'static str>);

impl Component for Layers {
    type Message = &'static str;

    fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
        self.0.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let outer = cx.message("outer");
        column()
            .on_key_default(move |press| {
                if press.event().key != VirtualKey::Left {
                    return false;
                }
                press.call(&outer, ());
                true
            })
            .child(
                row()
                    .roving(Roving::Focus)
                    .focusable(true)
                    .name("Group")
                    .child(button("A"))
                    .child(button("B")),
            )
            .child(
                row()
                    .roving(Roving::Focus)
                    .child(popup_with(button("Open"), || button("Inner").into()))
                    .child(button("C")),
            )
            .into()
    }
}

#[test]
fn roving_moves_only_the_stops_inside_a_group_and_its_layer() {
    let mut harness = Harness::new(Layers(Vec::new())).size(300.0, 300.0);
    let mut seen = 0;
    let mut left = |harness: &mut Harness<Layers>| {
        harness.key(VirtualKey::Left);
        fresh(&harness.component().0, &mut seen)
    };

    // A focused group is not inside itself, so its keys pass outward.
    assert_eq!(focused(&harness), "Group");
    assert_eq!(left(&mut harness), ["outer"]);
    assert_eq!(focused(&harness), "Group");

    // Popup content is another layer, outside the group around its anchor.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Open");
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "Inner");
    assert_eq!(left(&mut harness), ["outer"]);
    assert_eq!(focused(&harness), "Inner");
}

/// A popup whose handler records `Routed::nested_popups` for Q, holding a nested popup.
struct Nesting(Rc<RefCell<Vec<usize>>>);

impl Component for Nesting {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let seen = Rc::clone(&self.0);
        popup_with(button("Open"), || {
            column()
                .child(button("Inner"))
                .child(popup_with(button("Combo"), || button("Choice").into()))
                .into()
        })
        .on_key_press(move |press| {
            if press.event().key == VirtualKey::Letter(b'Q') {
                seen.borrow_mut().push(press.nested_popups());
            }
            false
        })
        .into()
    }
}

#[test]
fn nested_popups_counts_the_popups_holding_focus_below_the_element() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new(Nesting(Rc::clone(&seen))).size(300.0, 300.0);
    let q = VirtualKey::Letter(b'Q');
    // Its anchor and its own content count none; a popup opened inside it counts one.
    assert_eq!(focused(&harness), "Open");
    harness.key(q);
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "Inner");
    harness.key(q);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Combo");
    harness.key(q);
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "Choice");
    harness.key(q);
    assert_eq!(*seen.borrow(), [0, 0, 0, 1]);
}

/// A container with an Escape binding that can be disabled.
struct Escapes {
    enabled: bool,
    presses: u32,
}

impl Component for Escapes {
    type Message = Option<bool>;

    fn update(&mut self, message: Option<bool>, _: &mut Context<Self>) {
        match message {
            Some(enabled) => self.enabled = enabled,
            None => self.presses += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .enabled(self.enabled)
            .on_key(VirtualKey::Escape, cx.message(None))
            .into()
    }
}

#[test]
fn disabled_elements_ignore_their_key_bindings() {
    let mut harness = Harness::new(Escapes {
        enabled: true,
        presses: 0,
    });
    harness.key(VirtualKey::Escape);
    assert_eq!(harness.component().presses, 1);
    harness.send(Some(false));
    harness.key(VirtualKey::Escape);
    assert_eq!(harness.component().presses, 1);
}

const HIDE: usize = 99;
const FOCUS: usize = 98;

struct Rover {
    clicks: Vec<usize>,
    hide_last: bool,
}

impl Component for Rover {
    type Message = usize;

    fn update(&mut self, message: usize, cx: &mut Context<Self>) {
        if message == FOCUS {
            cx.focus("f2");
            return;
        }
        if message == HIDE {
            self.hide_last = true;
            return;
        }
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let item = |cx: &mut ViewContext<Self>, n: usize| {
            row()
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(20.0))
                .name(n.to_string())
                .on_click(cx.message(n))
        };
        let mut select = row().roving(Roving::Select);
        for n in 1..=4 {
            if n == 4 && self.hide_last {
                continue;
            }
            select = select.child(item(cx, n).enabled(n != 2));
        }
        let list = cx
            .list(3, 10.0, |_, _, _| row().into())
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(30.0))
            .on_select(cx.callback(|index| 20 + index));
        let focus = row()
            .roving(Roving::Focus)
            .child(item(cx, 11))
            .child(item(cx, 12).id("f2"))
            .child(list)
            .child(combo_box(["X", "Y"], None));
        column()
            .align(Align::Start)
            .child(item(cx, 0))
            .child(select)
            .child(focus)
            .into()
    }
}

#[test]
fn roving_stacks_are_one_tab_stop_moved_by_arrows() {
    let mut harness = Harness::new(Rover {
        clicks: Vec::new(),
        hide_last: false,
    })
    .size(300.0, 300.0);
    let mut seen = 0;
    let mut clicks = |harness: &Harness<Rover>| fresh(&harness.component().clicks, &mut seen);
    let tab = |harness: &mut Harness<Rover>| harness.key(VirtualKey::Tab);
    let back = |harness: &mut Harness<Rover>| harness.key(shift(VirtualKey::Tab));

    // Tab enters each group once, at its first item.
    assert_eq!(focused(&harness), "0");
    tab(&mut harness);
    assert_eq!(focused(&harness), "1");
    tab(&mut harness);
    assert_eq!(focused(&harness), "11");
    back(&mut harness);
    assert_eq!(focused(&harness), "1");
    assert!(clicks(&harness).is_empty());

    // All four arrows skip disabled items, wrap and select, even with Ctrl.
    harness.key(Shortcut::new(VirtualKey::Right).ctrl());
    assert_eq!(focused(&harness), "3");
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "4");
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "1");
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "4");
    harness.key(VirtualKey::Home);
    assert_eq!(focused(&harness), "1");
    harness.key(VirtualKey::Home);
    harness.key(VirtualKey::End);
    harness.key(VirtualKey::Up);
    assert_eq!(focused(&harness), "3");
    assert_eq!(clicks(&harness), [3, 4, 1, 4, 1, 4, 3]);

    // Tab returns to the item focused last, by keyboard or pointer.
    tab(&mut harness);
    back(&mut harness);
    assert_eq!(focused(&harness), "3");
    harness.click(Query::name("4"));
    assert_eq!(clicks(&harness), [4]);
    back(&mut harness);
    assert_eq!(focused(&harness), "0");
    tab(&mut harness);
    assert_eq!(focused(&harness), "4");

    // Focus-only roving moves without clicking.
    tab(&mut harness);
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "12");
    back(&mut harness);
    tab(&mut harness);
    assert_eq!(focused(&harness), "12");
    assert!(clicks(&harness).is_empty());

    // A list keeps the keys it uses for its rows, but not Left and Right.
    harness.key(VirtualKey::Right);
    harness.key(VirtualKey::Down);
    harness.key(VirtualKey::End);
    assert_eq!(focused_role(&harness), Some(Role::List));
    assert_eq!(clicks(&harness), [20, 22]);
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "12");

    // An open popup inside a group keeps its own arrow keys.
    harness.key(VirtualKey::End);
    assert_eq!(focused_role(&harness), Some(Role::ComboBox));
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "X");
    harness.key(VirtualKey::Down);
    assert_eq!(focused(&harness), "Y");
    harness.key(VirtualKey::Escape);
    assert_eq!(focused_role(&harness), Some(Role::ComboBox));

    // Focus moved by the component is remembered too.
    harness.send(FOCUS);
    assert_eq!(focused(&harness), "12");
    tab(&mut harness);
    back(&mut harness);
    assert_eq!(focused(&harness), "12");

    // A removed item is forgotten, so Tab enters at the first.
    back(&mut harness);
    assert_eq!(focused(&harness), "4");
    back(&mut harness);
    harness.send(HIDE);
    tab(&mut harness);
    assert_eq!(focused(&harness), "1");
    assert!(clicks(&harness).is_empty());
}

#[test]
fn bounded_arrow_preserves_the_focused_link_at_the_end() {
    let mut ui = app(|_| {
        let link = |name| span(name).on_click(Callback::new(|()| {}));
        row()
            .roving_axis(Roving::Focus)
            .child(button("Before"))
            .child(label("").span(link("one")).span(" ").span(link("two")))
            .into()
    });
    ui.key(VirtualKey::Right);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "two");
    ui.key(VirtualKey::Right);
    assert_eq!(focused(&ui), "two");
}

#[test]
fn nested_roving_axes_enter_at_selection_and_leave_on_the_other_axis() {
    let mut ui = app(|_| {
        let choices = column()
            .roving_axis(Roving::Focus)
            .child(button("Top"))
            .child(button("Disabled").enabled(false))
            .child(row().name("Bottom").focusable(true).selected(true));
        column()
            .child(button("Before"))
            .child(
                row()
                    .roving_axis(Roving::Focus)
                    .child(button("Left"))
                    .child(choices)
                    .child(button("Right")),
            )
            .child(button("After"))
            .into()
    });
    ui.focus(Query::name("Left"));
    for (key, expected) in [
        (VirtualKey::Right, "Bottom"),
        (VirtualKey::Up, "Top"),
        (VirtualKey::Up, "Top"),
        (VirtualKey::Right, "Right"),
        (VirtualKey::Left, "Bottom"),
        (VirtualKey::Tab, "After"),
    ] {
        ui.key(key);
        assert_eq!(focused(&ui), expected, "{key:?}");
    }
}

/// A stack with roving focus whose middle item is another such stack.
struct Nested;

impl Component for Nested {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let item = |name: &str| {
            row()
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(20.0))
                .name(name)
                .on_click(Callback::new(|()| {}))
        };
        let inner = row()
            .roving(Roving::Focus)
            .child(item("X"))
            .child(item("Y"))
            .child(item("Z"));
        column()
            .align(Align::Start)
            .child(item("Before"))
            .child(
                row()
                    .roving(Roving::Focus)
                    .child(item("A"))
                    .child(inner)
                    .child(item("C")),
            )
            .into()
    }
}

#[test]
fn a_nested_roving_stack_is_one_item_of_the_outer_stack() {
    let mut harness = Harness::new(Nested).size(300.0, 300.0);
    assert_eq!(focused(&harness), "Before");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "A");

    // The outer arrows enter the inner stack where Tab would, and the inner stack keeps its own.
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "X");
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "Y");

    // From either side, the outer arrows return to the item focused last in the inner stack.
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "A");
    harness.key(VirtualKey::Right);
    assert_eq!(focused(&harness), "Y");
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "C");
    harness.key(VirtualKey::Left);
    assert_eq!(focused(&harness), "Y");
}

/// A focusable plain stack, such as a chart drawn with a drawing, between two buttons.
struct Chart {
    log: Vec<&'static str>,
}

impl Component for Chart {
    type Message = &'static str;

    fn update(&mut self, entry: &'static str, _: &mut Context<Self>) {
        self.log.push(entry);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("A").on_click(cx.message("a")))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(100.0))
                    .focusable(true)
                    .name("Chart")
                    .on_key(VirtualKey::Up, cx.message("zoom in"))
                    .child(drawing(|_| {}).width(Length::Fill(1.0))),
            )
            .child(button("B").on_click(cx.message("b")))
            .into()
    }
}

#[test]
fn focusable_plain_stacks_are_tab_stops_that_take_keys() {
    let mut harness = Harness::new(Chart { log: Vec::new() }).size(300.0, 300.0);
    assert_eq!(harness.find(Query::name("Chart")).role(), Some(Role::Group));

    assert_eq!(focused(&harness), "A");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Chart");
    harness.key(VirtualKey::Up);
    // Not pressable: Enter and Space do nothing.
    harness.key(VirtualKey::Enter);
    harness.key(VirtualKey::Space);
    assert_eq!(harness.component().log, ["zoom in"]);
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().log, ["zoom in", "b"]);

    // A press focuses it, as it does a button.
    harness.click(Query::name("Chart"));
    assert_eq!(focused(&harness), "Chart");
    harness.key(VirtualKey::Up);
    assert_eq!(harness.component().log, ["zoom in", "b", "zoom in"]);
}

/// A search box declared more than once, finding its own field with a handle while both fields
/// share an id.
#[derive(Default)]
struct Search {
    query: String,
    field: FocusHandle,
}

#[derive(Clone)]
enum SearchMessage {
    Changed(String),
    Clear,
    Prefix,
}

impl Component for Search {
    type Message = SearchMessage;

    fn update(&mut self, message: SearchMessage, cx: &mut Context<Self>) {
        match message {
            SearchMessage::Changed(query) => self.query = query,
            SearchMessage::Clear => {
                self.query.clear();
                cx.focus(&self.field);
            }
            SearchMessage::Prefix => cx.replace_text(&self.field, std::iter::once(0..0), "#"),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .child(
                text_field(self.query.clone())
                    .id("query")
                    .focus_handle(&self.field)
                    .on_change(cx.callback(SearchMessage::Changed)),
            )
            .child(button("Clear").on_click(cx.message(SearchMessage::Clear)))
            .into()
    }
}

#[derive(Default)]
struct Searches {
    left: Search,
    right: Search,
}

enum Side {
    Left(SearchMessage),
    Right(SearchMessage),
}

impl Component for Searches {
    type Message = Side;

    fn update(&mut self, side: Side, cx: &mut Context<Self>) {
        match side {
            Side::Left(message) => self.left.update(message, &mut cx.child(Side::Left)),
            Side::Right(message) => self.right.update(message, &mut cx.child(Side::Right)),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .child(
                self.left
                    .view(&mut cx.child(|s: &Self| &s.left, Side::Left)),
            )
            .child(
                self.right
                    .view(&mut cx.child(|s: &Self| &s.right, Side::Right)),
            )
            .into()
    }
}

#[test]
fn handles_find_each_instance_of_a_component() {
    let mut harness = Harness::new(Searches::default()).size(300.0, 200.0);
    // The fields in declaration order: the left search, then the right.
    let fields = |harness: &Harness<Searches>| harness.find_all(&Query::id("query"));
    let focused_field = |harness: &Harness<Searches>| {
        fields(harness)
            .iter()
            .map(Found::is_focused)
            .collect::<Vec<_>>()
    };

    harness.send(Side::Right(SearchMessage::Clear));
    assert_eq!(focused_field(&harness), [false, true]);
    harness.send(Side::Left(SearchMessage::Clear));
    assert_eq!(focused_field(&harness), [true, false]);

    // Text requests find the instance's field too, and the edit reaches only its handler.
    harness.send(Side::Right(SearchMessage::Prefix));
    let searches = harness.component();
    assert_eq!(
        (searches.left.query.as_str(), searches.right.query.as_str()),
        ("", "#")
    );
    drop(searches);
    let texts: Vec<_> = fields(&harness)
        .iter()
        .map(|field| field.text().unwrap().to_string())
        .collect();
    assert_eq!(texts, ["", "#"]);
    assert_eq!(focused_field(&harness), [true, false]);
}

/// A group with a focus handler around two buttons, the second of them removable, and a nested
/// group with its own handler around the first, before a button outside both.
struct Within {
    second: bool,
    reports: Vec<(&'static str, bool)>,
}

#[derive(Clone)]
enum WithinMessage {
    Focus(&'static str, bool),
    Remove,
    Request(&'static str),
}

impl Component for Within {
    type Message = WithinMessage;

    fn update(&mut self, message: WithinMessage, cx: &mut Context<Self>) {
        match message {
            WithinMessage::Focus(name, inside) => self.reports.push((name, inside)),
            WithinMessage::Remove => self.second = false,
            WithinMessage::Request(id) => cx.focus(id),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = row()
            .on_focus(cx.callback(|inside| WithinMessage::Focus("inner", inside)))
            .child(button("First").id("first"));
        let mut outer = column()
            .on_focus(cx.callback(|inside| WithinMessage::Focus("outer", inside)))
            .child(inner);
        if self.second {
            outer = outer.child(button("Second").id("second"));
        }
        column()
            .child(outer)
            .child(button("After").id("after"))
            .into()
    }
}

#[test]
fn focus_handlers_report_focus_entering_and_leaving_their_stacks() {
    let mut harness = Harness::new(Within {
        second: true,
        reports: Vec::new(),
    })
    .size(300.0, 300.0);
    let mut seen = 0;
    let mut take = |harness: &Harness<Within>| fresh(&harness.component().reports, &mut seen);

    // Activating the window focuses First, inside both groups.
    assert_eq!(focused(&harness), "First");
    assert_eq!(take(&harness), [("outer", true), ("inner", true)]);
    // Moving within the outer group leaves only the inner one.
    harness.key(VirtualKey::Tab);
    assert_eq!(take(&harness), [("inner", false)]);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "After");
    assert_eq!(take(&harness), [("outer", false)]);

    // A focus request is reported with the request's other effects.
    harness.send(WithinMessage::Request("second"));
    assert_eq!(focused(&harness), "Second");
    assert_eq!(take(&harness), [("outer", true)]);

    // Removing the focused element leaves its group.
    harness.send(WithinMessage::Remove);
    assert_eq!(take(&harness), [("outer", false)]);
}

/// A roving group whose second item declares itself selected and then not.
struct Unselected;

impl Component for Unselected {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let click = cx.message(());
        let item = |name| {
            row()
                .name(name)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0))
                .on_click(click.clone())
        };
        row()
            .child(item("Before"))
            .child(
                row()
                    .roving(Roving::Focus)
                    .child(item("A"))
                    .child(item("B").selected(true).selected(false))
                    .child(item("C").selected(true)),
            )
            .into()
    }
}

#[test]
fn a_stack_is_selected_only_if_its_last_declaration_says_so() {
    let mut harness = Harness::new(Unselected).size(300.0, 100.0);
    assert_eq!(focused(&harness), "Before");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "C");
}

/// A set of options declared by the application, one of them selected.
struct Options(usize);

impl Component for Options {
    type Message = usize;

    fn update(&mut self, selected: usize, _: &mut Context<Self>) {
        self.0 = selected;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let options = ["Small", "Medium", "Large"].into_iter().enumerate();
        let options = options.map(|(index, name)| {
            row()
                .role(Role::RadioButton)
                .selected(index == self.0)
                .on_click(cx.message(index))
                .child(label(name))
        });
        column()
            .child(button("Before"))
            .child(row().roving(Roving::Focus).children(options))
            .into()
    }
}

/// Selection is declared once: it is what assistive technology reads and where Tab enters the
/// set.
#[test]
fn tab_enters_a_set_at_the_item_it_exposes_as_selected() {
    let mut harness = Harness::new(Options(1));
    let selected = |harness: &Harness<Options>| {
        let selected = Query::role(Role::RadioButton).and(Query::selected(true));
        let all = harness.find_all(&selected);
        all.iter()
            .map(|item| item.name().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(selected(&harness), ["Medium"]);
    harness.focus(Query::name("Before"));
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Medium");

    harness.send(2);
    assert_eq!(selected(&harness), ["Large"]);
    harness.focus(Query::name("Before"));
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Large");
}
