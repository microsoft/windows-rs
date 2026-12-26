//! Focus and key checks the public testing harness cannot express: focus-visible state, caret
//! blink, IME composition, pointer feedback, pixels, characters typed with modifiers, and input
//! without focus. The rest are in `tests/behavior/focus.rs`.

use super::*;

#[test]
fn shortcuts_resume_at_the_nearest_declared_ancestor() {
    let mut ui = popper(|cx| {
        let panel = cx.responsive(|_, _, cx| button("Old").on_click(cx.message(3)).into());
        column()
            .on_key(Shortcut::new(VirtualKey::Enter), cx.message(1))
            .child(
                column()
                    .on_key(Shortcut::new(VirtualKey::Enter), cx.message(2))
                    .child(panel.height(Length::Fixed(60.0))),
            )
            .into()
    });
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Old");
    ui.resize(MAIN, Vector2::zero());
    ui.queue(0);
    ui.update();
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().clicks, [0, 2]);
}

#[test]
fn navigation_skips_buttons_waiting_for_rebuild() {
    for (keypress, expected) in [(VirtualKey::Tab, "Next"), (VirtualKey::Right, "Open")] {
        let mut ui = popper(|cx| {
            let pending = || -> Element {
                cx.responsive(|_, _, cx| {
                    column()
                        .on_focus(cx.callback(|_| 1))
                        .child(button("Old").on_click(cx.message(2)))
                        .into()
                })
                .width(Length::Fixed(80.0))
                .height(Length::Fixed(40.0))
                .into()
            };
            column()
                .child(
                    row()
                        .roving(Roving::Select)
                        .child(anchor())
                        .child(pending()),
                )
                .child(pending())
                .child(button("Next"))
                .into()
        });
        key(&mut ui, VirtualKey::Tab, false);
        assert_eq!(focused_label(&ui), "Open");
        ui.resize(MAIN, Vector2::zero());
        ui.queue(0);
        ui.update();
        key(&mut ui, keypress, false);
        assert_eq!(ui.component().clicks, [0], "{keypress:?}");
        assert_eq!(focused_label(&ui), expected);
    }
}

struct Focuser {
    value: String,
    task: Option<Task>,
}

#[derive(Clone)]
enum FocusMessage {
    Changed(String),
    Focus(&'static str),
    Later(u64, &'static str),
}

impl Component for Focuser {
    type Message = FocusMessage;

    fn update(&mut self, message: FocusMessage, cx: &mut Context<Self>) {
        match message {
            FocusMessage::Changed(value) => self.value = value,
            FocusMessage::Focus(id) => cx.focus(id),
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
        column()
            .child(
                text_field(self.value.clone())
                    .on_change(cx.callback(FocusMessage::Changed))
                    .id("name"),
            )
            .child(button("Go").id("go"))
            .child(label("plain").id("plain"))
            .into()
    }
}

fn focuser() -> Ui<Focuser> {
    let mut ui = new_ui(Focuser {
        value: String::new(),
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
fn focus_requests_hide_the_focus_ring_and_do_not_linger() {
    let mut ui = focuser();
    request(&mut ui, FocusMessage::Focus("go"));
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
    assert!(!ui.window(MAIN).input.focus_visible);

    // Requests that find nothing focusable leave focus alone and are not kept for later.
    request(&mut ui, FocusMessage::Focus("plain"));
    request(&mut ui, FocusMessage::Focus("missing"));
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
    assert!(ui.resolve_requests().is_none());
}

#[test]
fn a_caret_focused_by_a_task_blinks_once_synced() {
    let mut ui = focuser();
    send(&mut ui, Event::FocusIn);
    request(&mut ui, FocusMessage::Focus("go"));
    ui.set_caret_blink(Some(Duration::from_millis(500)), None);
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

    let owner = ui.text_input(MAIN).unwrap().editor;
    ui.queue(FocusMessage::Focus("go"));
    ui.update();
    let requests = ui.resolve_requests().unwrap();
    assert_eq!(requests.cancel, [(MAIN, owner)]);
    for call in requests.calls {
        call();
    }
    ui.update();
    assert_eq!(ui.component().value, "x");
    assert_eq!(focused_id(&ui).as_deref(), Some("go"));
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

/// A field, a link, and a list inside a container that can be disabled.
struct Gate(bool);

impl Component for Gate {
    type Message = bool;

    fn update(&mut self, enabled: bool, _: &mut Context<Self>) {
        self.0 = enabled;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = cx
            .list(10, 30.0, |_: &Self, index, _| {
                button(format!("Row {index}")).into()
            })
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0));
        column()
            .align(Align::Start)
            .enabled(self.0)
            .child(text_field(String::new()).width(Length::Fixed(100.0)))
            .child(label("Go ").span(span("there").on_click(cx.message(true))))
            .child(rows)
            .into()
    }
}

#[test]
fn disabled_containers_show_no_pointer_feedback() {
    let mut ui = new_ui(Gate(true));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let bounds: Vec<_> = ui
        .root(MAIN)
        .children
        .iter()
        .map(|node| node.bounds)
        .collect();
    let point = |index: usize| {
        // The link is at the end of its label.
        let bounds = bounds[index];
        let x = if index == 1 {
            bounds.right - 5.0
        } else {
            bounds.left + 5.0
        };
        Vector2::new(x, (bounds.top + bounds.bottom) / 2.0)
    };
    let expected = [Cursor::IBeam, Cursor::Hand, Cursor::Arrow];
    for (index, cursor) in expected.into_iter().enumerate() {
        send(&mut ui, Event::PointerMove(point(index)));
        assert_eq!(ui.cursor(MAIN), Some(cursor));
    }
    assert!(ui.window(MAIN).input.hovered_row.is_some());

    ui.queue(false);
    ui.update();
    present(&mut ui);
    for index in 0..3 {
        send(&mut ui, Event::PointerMove(point(index)));
        assert_eq!(ui.cursor(MAIN), Some(Cursor::Arrow));
        assert_eq!(ui.window(MAIN).input.hovered_row, None);
    }
}

/// A field inside a row with a Left binding, inside a column that takes Ctrl+S, unrecognized
/// keys, and Ctrl+Space with a binding or with a default handler.
struct Keys {
    bound: bool,
    field: String,
    log: Vec<&'static str>,
}

impl Component for Keys {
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
        let log = |entry| cx.message(Ok(entry));
        let pause = log("pause");
        let space = Shortcut::new(VirtualKey::Space).ctrl();
        let column = column()
            .on_key(Shortcut::new(VirtualKey::Letter(b's')).ctrl(), log("save"))
            .on_key(VirtualKey::Other, log("other"));
        let column = if self.bound {
            column.on_key(space, pause)
        } else {
            column.on_key_default(move |press| {
                if press.event().key != VirtualKey::Space || !press.event().ctrl {
                    return false;
                }
                press.call(&pause, ());
                true
            })
        };
        column
            .child(
                row()
                    .on_key(VirtualKey::Left, log("row left"))
                    .child(text_field(self.field.clone()).on_change(cx.callback(Err))),
            )
            .into()
    }
}

fn keys(bound: bool) -> Ui<Keys> {
    let mut ui = new_ui(Keys {
        bound,
        field: String::new(),
        log: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn stroke(ui: &mut Ui<Keys>, key: VirtualKey, ctrl: bool, text: Option<char>) -> Vec<&'static str> {
    send(
        ui,
        Event::KeyDown {
            key,
            shift: false,
            ctrl,
            alt: false,
        },
    );
    if let Some(text) = text {
        send(ui, Event::Char(text));
    }
    send(ui, Event::KeyUp { key });
    std::mem::take(&mut ui.component_mut().log)
}

#[test]
fn without_focus_only_the_outermost_key_bindings_apply() {
    let mut ui = keys(true);
    let save = VirtualKey::Letter(b'S');
    assert_eq!(stroke(&mut ui, save, true, None), ["save"]);
    assert!(stroke(&mut ui, VirtualKey::Left, false, None).is_empty());
    // Unrecognized keys can't be told apart, so they never match.
    assert!(stroke(&mut ui, VirtualKey::Other, false, None).is_empty());
}

#[test]
fn keys_used_by_bindings_and_defaults_do_not_type_their_text() {
    for bound in [true, false] {
        let mut ui = keys(bound);
        send(&mut ui, Event::FocusIn);
        let space = VirtualKey::Space;
        assert_eq!(stroke(&mut ui, space, true, Some(' ')), ["pause"]);
        assert_eq!(ui.component().field, "");
        // Text after the key's release is typed.
        assert!(stroke(&mut ui, space, false, Some(' ')).is_empty());
        assert_eq!(ui.component().field, " ");
    }
}

/// A column whose default takes Left, around a roving row holding a popup anchor.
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
                    .child(popup_with(button("Open"), || button("Inner").into()))
                    .child(button("C")),
            )
            .into()
    }
}

#[test]
fn without_focus_keys_start_at_the_open_popup() {
    let mut ui = new_ui(Layers(Vec::new()));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);

    // The group around the popup's anchor does not rove.
    ui.window_mut(MAIN).input.set_focus(None);
    key(&mut ui, VirtualKey::Left, false);
    assert_eq!(ui.component().0, ["outer"]);
    assert_eq!(ui.window(MAIN).input.focused(), None);
}

/// A button before a focusable plain stack named Chart.
struct Chart;

impl Component for Chart {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("A"))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(100.0))
                    .focusable(true)
                    .name("Chart")
                    .child(drawing(|_| {}).width(Length::Fill(1.0))),
            )
            .into()
    }
}

#[test]
fn focusable_plain_stacks_report_focusable_and_show_a_focus_ring() {
    let mut ui = new_ui(Chart);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let chart = tree.nodes.iter().find(|node| node.name == "Chart").unwrap();
    assert!(chart.focusable);
    send(&mut ui, Event::FocusIn);
    let unfocused = frame(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_ne!(frame(&mut ui), unfocused);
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
