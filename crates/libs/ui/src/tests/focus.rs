use super::*;

struct Focuser {
    value: String,
    extra: bool,
    task: Option<Task>,
}

#[derive(Clone)]
enum FocusMessage {
    Changed(String),
    Focus(&'static str),
    Add,
    Later(u64, &'static str),
}

impl Component for Focuser {
    type Message = FocusMessage;

    fn update(&mut self, message: FocusMessage, cx: &mut Context<Self>) {
        match message {
            FocusMessage::Changed(value) => self.value = value,
            FocusMessage::Focus(id) => cx.focus(id),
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
                        .child(button("Inner")),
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

fn focuser() -> Ui<Focuser> {
    let mut ui = new_ui(Focuser {
        value: String::new(),
        extra: false,
        task: None,
    });
    ui.resize(MAIN, Vector2::new(300.0, 400.0));
    present(&mut ui);
    ui
}

/// Settles focus requests as the host does after input and tasks.
fn settle(ui: &mut Ui<impl Component>) {
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
}

fn request(ui: &mut Ui<Focuser>, message: FocusMessage) {
    ui.queue(message);
    ui.update();
    settle(ui);
}

/// The focused node's id, or its label for nodes without one.
fn focused_id(ui: &Ui<Focuser>) -> Option<String> {
    let node = ui
        .root(MAIN)
        .find(ui.window(MAIN).input.focused()?)
        .unwrap();
    Some(node.tag.map_or_else(|| label_of(node), str::to_string))
}

#[test]
fn focus_requests_find_the_first_focusable_element_with_the_id() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("go"));
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
    assert!(!ui.window(MAIN).input.focus_visible);

    // An id on a container focuses the first focusable element inside it.
    request(&mut ui, FocusMessage::Focus("panel"));
    assert_eq!(focused_id(&ui).as_deref(), Some("Inner"));
    let mut offset = 0.0;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = scroll.offset;
        }
    });
    assert!(offset > 0.0);

    // Requests that find nothing focusable leave focus alone.
    request(&mut ui, FocusMessage::Focus("plain"));
    request(&mut ui, FocusMessage::Focus("missing"));
    assert_eq!(focused_id(&ui).as_deref(), Some("Inner"));
    assert!(ui.resolve_requests().is_none());
}

#[test]
fn focus_requests_find_elements_declared_by_the_same_update() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Add);
    assert_eq!(focused_id(&ui).as_deref(), Some("extra"));
}

#[test]
fn focus_requests_stay_inside_an_open_popup() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("open"));
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    assert_eq!(focused_id(&ui).as_deref(), Some("A"));

    request(&mut ui, FocusMessage::Focus("go"));
    assert_eq!(focused_id(&ui).as_deref(), Some("A"));
    request(&mut ui, FocusMessage::Focus("b"));
    assert_eq!(focused_id(&ui).as_deref(), Some("b"));
}

#[test]
fn a_caret_focused_by_a_task_blinks_once_synced() {
    let mut ui = focuser();
    send(&mut ui, Event::FocusIn);
    request(&mut ui, FocusMessage::Focus("go"));
    ui.set_caret_blink(Some(Duration::from_millis(500)));
    ui.queue(FocusMessage::Later(100, "name"));
    ui.update();
    ui.tick(base());
    ui.tick(at(100));
    // The request is settled after the tick that ran the task, so the blink has not seen the
    // caret yet and nothing would wake the host to hide it.
    settle(&mut ui);
    assert_eq!(focused_id(&ui).as_deref(), Some("name"));
    assert_eq!(ui.deadline(), None);
    ui.sync_blink();
    assert_eq!(ui.deadline(), Some(at(600)));
}

#[test]
fn moving_focus_by_request_commits_the_composition() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("name"));
    assert_eq!(focused_id(&ui).as_deref(), Some("name"));
    send(
        &mut ui,
        Event::Compose {
            text: "x".to_string(),
            cursor: 1,
        },
    );
    assert_eq!(ui.component().value, "");

    ui.queue(FocusMessage::Focus("go"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [MAIN]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "x");
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
}

#[test]
fn tasks_request_focus_on_the_window_clock() {
    let mut ui = focuser();
    ui.tick(base());
    request(&mut ui, FocusMessage::Later(100, "go"));
    ui.tick(at(99));
    settle(&mut ui);
    assert_eq!(ui.window(MAIN).input.focused(), None);
    ui.tick(at(100));
    settle(&mut ui);
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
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
    let mut ui = new_ui(Gate {
        enabled: true,
        value: String::new(),
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let gated: Vec<_> = ui.root(MAIN).children[0]
        .children
        .iter()
        .map(|node| (node.id, node.bounds))
        .collect();
    let center = |index: usize| {
        // The link is at the end of its label.
        let bounds = gated[index].1;
        let x = if index == 2 {
            bounds.right - 5.0
        } else {
            bounds.left + 5.0
        };
        Vector2::new(x, (bounds.top + bounds.bottom) / 2.0)
    };

    // Focus the field, then disable the container: focus leaves for the outside button.
    click_at(&mut ui, center(1));
    assert_eq!(ui.window(MAIN).input.focused(), Some(gated[1].0));
    ui.queue(GateMessage::Enable(false));
    ui.update();
    present(&mut ui);
    let outside = ui.root(MAIN).children[1].id;
    assert_eq!(ui.window(MAIN).input.focused(), Some(outside));
    ui.component_mut().log.clear();

    // Disabled controls show no pointer feedback.
    for index in 1..4 {
        send(&mut ui, Event::PointerMove(center(index)));
        assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
        assert_eq!(ui.window(MAIN).input.hovered_row, None);
    }

    for index in 0..4 {
        click_at(&mut ui, center(index));
    }
    send(&mut ui, Event::Char('x'));
    assert_eq!(ui.window(MAIN).input.focused(), Some(outside));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(outside));
    assert!(ui.component().log.is_empty(), "{:?}", ui.component().log);

    // The disabled list still scrolls.
    send(
        &mut ui,
        Event::Wheel {
            point: center(3),
            amount: WheelAmount::Lines(-1.0),
            notches: 0.0,
            axis: Axis::Vertical,
            ctrl: false,
        },
    );
    ui.update();
    let list = &ui.root(MAIN).children[0].children[3];
    assert!(list.scroll_range(Axis::Vertical).unwrap().0 > 0.0);

    ui.queue(GateMessage::Enable(true));
    ui.update();
    present(&mut ui);
    for index in 0..4 {
        click_at(&mut ui, center(index));
        if index == 1 {
            assert_eq!(ui.window(MAIN).input.focused(), Some(gated[1].0));
        }
    }
    let log = &ui.component().log;
    assert!(log.contains(&GateMessage::Click("button")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("row")), "{log:?}");
    assert!(log.contains(&GateMessage::Click("link")), "{log:?}");
}

#[test]
fn disabled_containers_take_the_disabled_style_of_plain_stacks() {
    let mut ui = fixed(|enabled| {
        column()
            .align(Align::Start)
            .enabled(enabled)
            .child(
                row()
                    .width(Length::Fixed(40.0))
                    .height(Length::Fixed(40.0))
                    .style(Style::new().fill(Color::rgb(255, 0, 0)))
                    .disabled(Style::new().fill(Color::rgb(0, 0, 255))),
            )
            .into()
    });
    assert_eq!(colors(&mut ui, [(20, 20)]), [[255, 0, 0]]);
    ui.queue(false);
    ui.update();
    assert_eq!(colors(&mut ui, [(20, 20)]), [[0, 0, 255]]);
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
            .on_key(Shortcut::new(VirtualKey::Letter(b's')).ctrl(), log("save"))
            .on_key(Shortcut::new(VirtualKey::Digit(b'1')).ctrl(), log("one"))
            .on_key(VirtualKey::Other, log("other"))
            .on_key(VirtualKey::Function(5), log("refresh"))
            .on_key(Shortcut::new(VirtualKey::Space).ctrl(), log("pause"))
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
                    .on_key(Shortcut::new(VirtualKey::Enter).ctrl(), log("area submit"))
                    .height(Length::Fixed(60.0)),
            )
            .into()
    }
}

fn shortcut(ui: &mut Ui<Keys>, pressed: (VirtualKey, bool, bool)) -> Vec<&'static str> {
    let (key, shift, ctrl) = pressed;
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt: false,
        },
    );
    send(ui, Event::KeyUp { key });
    std::mem::take(&mut ui.component_mut().log)
}

#[test]
fn key_bindings_route_from_focus_outward() {
    let mut ui = new_ui(Keys {
        field: "ab".into(),
        area: String::new(),
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let (left, enter) = (VirtualKey::Left, VirtualKey::Enter);
    let save = (VirtualKey::Letter(b'S'), false, true);

    // With nothing focused, only the outermost element's bindings apply.
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert!(shortcut(&mut ui, (left, false, false)).is_empty());
    // Unrecognized keys can't be told apart, so they never match.
    assert!(shortcut(&mut ui, (VirtualKey::Other, false, false)).is_empty());

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(shortcut(&mut ui, (left, false, false)), ["row left"]);
    assert!(shortcut(&mut ui, (left, true, false)).is_empty());
    assert!(shortcut(&mut ui, (left, false, true)).is_empty());
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Delete, false, false)),
        ["a last"]
    );
    // Unbound keys keep their built-in behavior.
    assert_eq!(shortcut(&mut ui, (enter, false, false)), ["click a"]);

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(shortcut(&mut ui, (left, false, false)), ["b left"]);

    // The field keeps its editing keys but not Enter or Ctrl shortcuts.
    key(&mut ui, VirtualKey::Tab, false);
    assert!(shortcut(&mut ui, (left, false, false)).is_empty());
    assert!(shortcut(&mut ui, (VirtualKey::Home, false, false)).is_empty());
    assert!(shortcut(&mut ui, (VirtualKey::Delete, false, false)).is_empty());
    assert_eq!(ui.component().field, "b");
    assert_eq!(shortcut(&mut ui, (enter, false, false)), ["submit"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Function(5), false, false)),
        ["refresh"]
    );
    assert_eq!(shortcut(&mut ui, save), ["save"]);
    assert_eq!(
        shortcut(&mut ui, (VirtualKey::Digit(b'1'), false, true)),
        ["one"]
    );
    // A bound key's text is not typed, but text after its release is.
    let (space, ctrl) = (VirtualKey::Space, true);
    send(
        &mut ui,
        Event::KeyDown {
            key: space,
            shift: false,
            ctrl,
            alt: false,
        },
    );
    send(&mut ui, Event::Char(' '));
    send(&mut ui, Event::KeyUp { key: space });
    assert_eq!(std::mem::take(&mut ui.component_mut().log), ["pause"]);
    assert_eq!(ui.component().field, "b");
    send(
        &mut ui,
        Event::KeyDown {
            key: space,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    send(&mut ui, Event::Char(' '));
    send(&mut ui, Event::KeyUp { key: space });
    assert_eq!(ui.component().field, " b");

    // A text area keeps Enter, but not Ctrl+Enter.
    key(&mut ui, VirtualKey::Tab, false);
    assert!(shortcut(&mut ui, (enter, false, false)).is_empty());
    assert_eq!(ui.component().area, "\n");
    assert_eq!(shortcut(&mut ui, (enter, false, true)), ["area submit"]);
    assert_eq!(ui.component().area, "\n");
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
    let mut ui = new_ui(Presses { log: Vec::new() });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let focused = |ui: &Ui<Presses>| {
        label_of(
            ui.root(MAIN)
                .find(ui.window(MAIN).input.focused().unwrap())
                .unwrap(),
        )
    };
    assert_eq!(focused(&ui), "A");
    let press = |ui: &mut Ui<Presses>, number| {
        key(ui, VirtualKey::Function(number), false);
        std::mem::take(&mut ui.component_mut().log)
    };

    assert_eq!(press(&mut ui, 3), ["inner"]);
    assert_eq!(focused(&ui), "B");
    assert_eq!(press(&mut ui, 3), ["inner"]);
    assert_eq!(focused(&ui), "A");
    assert_eq!(press(&mut ui, 4), ["outer"]);
    assert_eq!(focused(&ui), "A");
    assert_eq!(press(&mut ui, 5), ["shortcut"]);
    assert!(press(&mut ui, 6).is_empty());
    // A key no handler uses keeps its built-in behavior.
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().log, ["a"]);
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
            .on_key(
                Shortcut::new(VirtualKey::Right).ctrl(),
                cx.message(Ok("bound")),
            )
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
    let mut ui = new_ui(Routing {
        field: "ab".into(),
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let focused = |ui: &Ui<Routing>| {
        label_of(
            ui.root(MAIN)
                .find(ui.window(MAIN).input.focused().unwrap())
                .unwrap(),
        )
    };
    let log = |ui: &mut Ui<Routing>| std::mem::take(&mut ui.component_mut().log);

    // Resizing the focused element comes before bindings, and roving focus takes the keys
    // bindings leave.
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Right,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    assert_eq!(log(&mut ui), ["resized"]);
    assert_eq!(focused(&ui), "A");
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(focused(&ui), "B");
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(log(&mut ui), ["bound"]);
    assert_eq!(focused(&ui), "B");

    // A field's editing keys come before bindings.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    let id = ui.window(MAIN).input.focused().unwrap();
    assert!(matches!(
        ui.root(MAIN).find(id).unwrap().kind,
        NodeKind::TextField(_)
    ));
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Left, false);
    key(&mut ui, VirtualKey::Delete, false);
    assert!(log(&mut ui).is_empty());
    assert_eq!(ui.component().field, "a");

    // Escape closes the popup before the bindings see it, and reaches them once none is open.
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 0);
    assert!(log(&mut ui).is_empty());
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(log(&mut ui), ["bound"]);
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
            .on_key(Shortcut::new(VirtualKey::Left).ctrl(), cx.message("outer"))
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
    let mut ui = new_ui(Builtins(Vec::new()));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let focused = |ui: &Ui<Builtins>| {
        let node = ui
            .root(MAIN)
            .find(ui.window(MAIN).input.focused().unwrap())
            .unwrap();
        match node.kind {
            NodeKind::List(_) => "list".to_string(),
            _ => label_of(node),
        }
    };
    let ctrl = |ui: &mut Ui<Builtins>, key: VirtualKey| {
        send(
            ui,
            Event::KeyDown {
                key,
                shift: false,
                ctrl: true,
                alt: false,
            },
        );
        std::mem::take(&mut ui.component_mut().0)
    };
    assert_eq!(focused(&ui), "More");

    // Placing a popup beside its anchor gives it no keys: Right and Left are a submenu's, which
    // its menu item adds. Ctrl+Right still resizes the anchor.
    assert_eq!(ctrl(&mut ui, VirtualKey::Right), ["more"]);
    key(&mut ui, VirtualKey::Right, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 0);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(focused(&ui), "Inner");
    key(&mut ui, VirtualKey::Left, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(focused(&ui), "More");

    // A tree list leaves Ctrl+Left and Ctrl+Right to outer bindings and scrolling.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "list");
    assert_eq!(ctrl(&mut ui, VirtualKey::Left), ["outer"]);
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(std::mem::take(&mut ui.component_mut().0), ["expand"]);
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
    let mut ui = new_ui(Defaults {
        field: String::new(),
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let focused = |ui: &Ui<Defaults>| {
        let node = ui
            .root(MAIN)
            .find(ui.window(MAIN).input.focused().unwrap())
            .unwrap();
        match node.kind {
            NodeKind::List(_) => "list".to_string(),
            NodeKind::TextField(_) => "field".to_string(),
            _ => label_of(node),
        }
    };
    let press = |ui: &mut Ui<Defaults>, key: VirtualKey| {
        self::key(ui, key, false);
        std::mem::take(&mut ui.component_mut().log)
    };
    assert_eq!(focused(&ui), "A");

    // The innermost default that uses a key wins, and one that declines passes it outward.
    assert_eq!(press(&mut ui, VirtualKey::Function(2)), ["inner default"]);
    assert_eq!(press(&mut ui, VirtualKey::Function(3)), ["outer default"]);
    // Roving focus is the group's default, so it comes before the column's.
    assert!(press(&mut ui, VirtualKey::Down).is_empty());
    assert_eq!(focused(&ui), "B");
    // Bindings come before defaults, even those of the roving group.
    assert_eq!(press(&mut ui, VirtualKey::Right), ["bound"]);
    assert_eq!(focused(&ui), "B");

    // A tree's keys are the list's defaults: an outer binding takes Right, and Left collapses
    // the row before the column's default sees it.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "list");
    assert_eq!(press(&mut ui, VirtualKey::Right), ["bound"]);
    assert_eq!(press(&mut ui, VirtualKey::Left), ["expand"]);

    // A key a default uses does not also type its text.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "field");
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    send(&mut ui, Event::Char(' '));
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert_eq!(
        std::mem::take(&mut ui.component_mut().log),
        ["outer default"]
    );
    assert_eq!(ui.component().field, "");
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
    let mut ui = new_ui(Owned {
        selected: Some(0),
        replaced: false,
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 400.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let press = |ui: &mut Ui<Owned>, key: VirtualKey| {
        self::key(ui, key, false);
        present(ui);
        std::mem::take(&mut ui.component_mut().log)
    };
    let offset = |ui: &Ui<Owned>| {
        let id = ui.window(MAIN).input.focused().unwrap();
        match &ui.root(MAIN).find(id).unwrap().kind {
            NodeKind::List(list) => list.offset_x,
            _ => panic!("the list is not focused"),
        }
    };
    let focused = |ui: &Ui<Owned>| {
        label_of(
            ui.root(MAIN)
                .find(ui.window(MAIN).input.focused().unwrap())
                .unwrap(),
        )
    };

    // A button's activation keys are its own.
    assert_eq!(focused(&ui), "A");
    assert_eq!(press(&mut ui, VirtualKey::Enter), ["click"]);
    assert_eq!(press(&mut ui, VirtualKey::Space), ["click"]);

    // A list's navigation keys are its own, and so are Left and Right while it can scroll that
    // way; at its edge they pass outward. They are not the keys of an element inside the list.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "H");
    assert_eq!(press(&mut ui, VirtualKey::Down), ["outer Down"]);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(press(&mut ui, VirtualKey::Down), ["select 1"]);
    assert_eq!(press(&mut ui, VirtualKey::Enter), ["invoke 1"]);
    // A default declared on the list comes before its own keys.
    assert_eq!(press(&mut ui, VirtualKey::End), ["list End"]);
    assert!(press(&mut ui, VirtualKey::Right).is_empty());
    assert!(offset(&ui) > 0.0);
    assert!(press(&mut ui, VirtualKey::Left).is_empty());
    assert_eq!(offset(&ui), 0.0);
    assert_eq!(press(&mut ui, VirtualKey::Left), ["outer Left"]);

    // An open popup's arrow keys are its own.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(press(&mut ui, VirtualKey::Enter), Vec::<String>::new());
    assert_eq!(focused(&ui), "X");
    assert!(press(&mut ui, VirtualKey::Down).is_empty());
    assert_eq!(focused(&ui), "Y");

    // With its focused item removed, the popup still takes them.
    assert!(press(&mut ui, VirtualKey::Up).is_empty());
    assert_eq!(focused(&ui), "X");
    assert_eq!(press(&mut ui, VirtualKey::Function(2)), ["replace"]);
    assert!(press(&mut ui, VirtualKey::Down).is_empty());
    assert_eq!(focused(&ui), "Y");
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
    let mut ui = new_ui(Layers(Vec::new()));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    let focused = |ui: &Ui<Layers>| {
        let node = ui
            .root(MAIN)
            .find(ui.window(MAIN).input.focused().unwrap())
            .unwrap();
        match node.kind {
            NodeKind::Stack(..) if node.children.len() == 2 => "group".to_string(),
            _ => label_of(node),
        }
    };
    let left = |ui: &mut Ui<Layers>| {
        key(ui, VirtualKey::Left, false);
        std::mem::take(&mut ui.component_mut().0)
    };

    // A focused group is not inside itself, so its keys pass outward.
    assert_eq!(focused(&ui), "group");
    assert_eq!(left(&mut ui), ["outer"]);

    // Popup content is another layer, outside the group around its anchor.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "Open");
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(focused(&ui), "Inner");
    assert_eq!(left(&mut ui), ["outer"]);
    assert_eq!(focused(&ui), "Inner");

    // Without focus, keys start at the open popup, and the group around it does not rove.
    ui.window_mut(MAIN).input.set_focus(None);
    assert_eq!(left(&mut ui), ["outer"]);
}

/// A popup whose handler records `KeyPress::nested_popups` for Q, holding a nested popup.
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
    let mut ui = new_ui(Nesting(Rc::clone(&seen)));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    // Its anchor and its own content count none; a popup opened inside it counts one.
    key(&mut ui, VirtualKey::Letter(b'Q'), false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    key(&mut ui, VirtualKey::Letter(b'Q'), false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    key(&mut ui, VirtualKey::Letter(b'Q'), false);
    assert_eq!(*seen.borrow(), [0, 0, 1]);
}

#[test]
fn disabled_elements_ignore_their_key_bindings() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PRESSES: AtomicUsize = AtomicUsize::new(0);
    let mut ui = fixed(|enabled| {
        column()
            .enabled(enabled)
            .on_key(
                VirtualKey::Escape,
                Callback::new(|()| {
                    PRESSES.fetch_add(1, Ordering::Relaxed);
                }),
            )
            .into()
    });
    present(&mut ui);
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(PRESSES.load(Ordering::Relaxed), 1);
    ui.queue(false);
    ui.update();
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(PRESSES.load(Ordering::Relaxed), 1);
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
    let mut ui = new_ui(Rover {
        clicks: Vec::new(),
        hide_last: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let ids = |ui: &Ui<Rover>| {
        let root = ui.root(MAIN);
        let select = &root.children[1].children;
        let focus = &root.children[2].children;
        (
            root.children[0].id,
            [select[0].id, select[2].id, select.last().unwrap().id],
            [
                focus[0].id,
                focus[1].id,
                focus[2].id,
                focus[3].children[0].id,
            ],
        )
    };
    let (before, [a, c, d], [f1, f2, list, combo]) = ids(&ui);
    let clicks = |ui: &mut Ui<Rover>| std::mem::take(&mut ui.component_mut().clicks);

    // Tab enters each group once, at its first item.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(before));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(a));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(f1));
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(a));
    assert_eq!(clicks(&mut ui), []);

    // Arrows skip the disabled item, wrap, and select what they focus.
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(c));
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(d));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(a));
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(d));
    key(&mut ui, VirtualKey::Home, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(a));
    key(&mut ui, VirtualKey::Home, false);
    key(&mut ui, VirtualKey::End, false);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(c));
    assert_eq!(clicks(&mut ui), [3, 4, 1, 4, 1, 4, 3]);

    // Tab returns to the item focused last, by keyboard or pointer.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(c));
    let bounds = ui.root(MAIN).find(d).unwrap().bounds;
    click_at(&mut ui, Vector2::new(bounds.left + 5.0, bounds.top + 5.0));
    assert_eq!(clicks(&mut ui), [4]);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(before));
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(d));

    // Focus-only roving moves without clicking.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(f2));
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(f2));
    assert_eq!(clicks(&mut ui), []);

    // A list keeps the keys it uses for its rows, but not Left and Right.
    key(&mut ui, VirtualKey::Right, false);
    key(&mut ui, VirtualKey::Down, false);
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(list));
    assert_eq!(clicks(&mut ui), [20, 22]);
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(f2));

    // An open popup inside a group keeps its own arrow keys.
    key(&mut ui, VirtualKey::End, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(combo));
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    let items = ui.root(MAIN).children[2].children[3].children[1].focusables();
    assert_eq!(ui.window(MAIN).input.focused(), Some(items[0]));
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(items[1]));
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(ui.window(MAIN).input.focused(), Some(combo));

    // Focus moved by the component is remembered too.
    ui.queue(FOCUS);
    ui.update();
    while let Some(effects) = ui.resolve_requests() {
        for call in effects.calls {
            call();
        }
        ui.update();
    }
    assert_eq!(ui.window(MAIN).input.focused(), Some(f2));
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(f2));

    // A removed item is forgotten, so Tab enters at the first.
    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(d));
    key(&mut ui, VirtualKey::Tab, true);
    ui.queue(HIDE);
    ui.update();
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(a));
    assert_eq!(clicks(&mut ui), []);
}

/// A stack with roving focus whose middle item is another such stack.
struct Nested;

impl Component for Nested {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let item = || {
            row()
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(20.0))
                .on_click(Callback::new(|()| {}))
        };
        let inner = row()
            .roving(Roving::Focus)
            .child(item())
            .child(item())
            .child(item());
        column()
            .align(Align::Start)
            .child(item())
            .child(
                row()
                    .roving(Roving::Focus)
                    .child(item())
                    .child(inner)
                    .child(item()),
            )
            .into()
    }
}

#[test]
fn a_nested_roving_stack_is_one_item_of_the_outer_stack() {
    let mut ui = new_ui(Nested);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let root = ui.root(MAIN);
    let outer = &root.children[1].children;
    let (a, c) = (outer[0].id, outer[2].id);
    let [x, y, _] = [0, 1, 2].map(|n| outer[1].children[n].id);
    let focused = |ui: &Ui<Nested>| ui.window(MAIN).input.focused();

    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), Some(a));

    // The outer arrows enter the inner stack where Tab would, and the inner stack keeps its own.
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(focused(&ui), Some(x));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(focused(&ui), Some(y));

    // From either side, the outer arrows return to the item focused last in the inner stack.
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), Some(a));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(focused(&ui), Some(y));
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(focused(&ui), Some(c));
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(focused(&ui), Some(y));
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
    let mut ui = new_ui(Chart { log: Vec::new() });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let chart = tree.nodes.iter().find(|node| node.name == "Chart").unwrap();
    assert_eq!((chart.role, chart.focusable), (Some(Role::Group), true));

    // Activation focuses A without a focus ring; Tab moves to the chart and shows its ring.
    send(&mut ui, Event::FocusIn);
    let unfocused = frame(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_ne!(frame(&mut ui), unfocused);
    key(&mut ui, VirtualKey::Up, false);
    // Not pressable: Enter and Space do nothing.
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(ui.component().log, ["zoom in"]);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().log, ["zoom in", "b"]);

    // A press focuses it, as it does a button.
    ui.component_mut().log.clear();
    let point = Vector2::new(50.0, 80.0);
    click_at(&mut ui, point);
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(ui.component().log, ["zoom in"]);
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
    let mut ui = new_ui(Searches::default());
    ui.resize(MAIN, Vector2::new(300.0, 200.0));
    present(&mut ui);
    let focused_handle = |ui: &Ui<Searches>| {
        let id = ui.window(MAIN).input.focused().unwrap();
        ui.root(MAIN).find(id).unwrap().handle.clone()
    };

    ui.queue(Side::Right(SearchMessage::Clear));
    ui.update();
    settle(&mut ui);
    assert_eq!(
        focused_handle(&ui),
        Some(ui.component().right.field.clone())
    );
    ui.queue(Side::Left(SearchMessage::Clear));
    ui.update();
    settle(&mut ui);
    assert_eq!(focused_handle(&ui), Some(ui.component().left.field.clone()));

    // Text requests find the instance's field too, and the edit reaches only its handler.
    ui.queue(Side::Right(SearchMessage::Prefix));
    ui.update();
    settle(&mut ui);
    let searches = ui.component();
    assert_eq!(
        (searches.left.query.as_str(), searches.right.query.as_str()),
        ("", "#")
    );
    assert_eq!(focused_handle(&ui), Some(ui.component().left.field.clone()));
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
    let mut ui = new_ui(Within {
        second: true,
        reports: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let take = |ui: &mut Ui<Within>| std::mem::take(&mut ui.component_mut().reports);

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(take(&mut ui), [("outer", true), ("inner", true)]);
    // Moving within the outer group leaves only the inner one.
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(take(&mut ui), [("inner", false)]);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(take(&mut ui), [("outer", false)]);

    // A focus request is reported with the request's other effects.
    ui.queue(WithinMessage::Request("second"));
    ui.update();
    settle(&mut ui);
    assert_eq!(take(&mut ui), [("outer", true)]);

    // Removing the focused element leaves its group once the next frame is submitted.
    ui.queue(WithinMessage::Remove);
    ui.update();
    present(&mut ui);
    settle(&mut ui);
    assert_eq!(take(&mut ui), [("outer", false)]);
}

/// Days moved by the application's arrow-key binding, as a calendar does.
struct Days;

#[derive(Clone)]
enum DaysMessage {
    Next,
}

impl Component for Days {
    type Message = DaysMessage;

    fn update(&mut self, DaysMessage::Next: DaysMessage, cx: &mut Context<Self>) {
        cx.focus("second");
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .align(Align::Start)
            .on_key(VirtualKey::Right, cx.message(DaysMessage::Next))
            .child(button("1").id("first").width(Length::Fixed(40.0)))
            .child(button("2").id("second").width(Length::Fixed(40.0)))
            .into()
    }
}

#[test]
fn keys_handled_by_bindings_show_the_focus_they_move() {
    let mut ui = new_ui(Days);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert!(!ui.window(MAIN).input.focus_visible);

    key(&mut ui, VirtualKey::Right, false);
    settle(&mut ui);
    let focused = ui.window(MAIN).input.focused().unwrap();
    assert_eq!(ui.root(MAIN).find(focused).unwrap().tag, Some("second"));
    assert!(ui.window(MAIN).input.focus_visible);
}
