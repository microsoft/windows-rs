use super::*;

/// A stack with a hover handler around a pressable stack with one, which holds a small stack
/// with only a hover handler, below a gap the application sets, with a modal overlay over them
/// when `modal` is set.
struct Hovers {
    top: f32,
    modal: bool,
    hovers: Vec<(&'static str, Hover)>,
    clicks: usize,
}

#[derive(Clone)]
enum HoverMessage {
    Hover(&'static str, Hover),
    Top(f32),
    Modal,
    Click,
}

impl Component for Hovers {
    type Message = HoverMessage;

    fn update(&mut self, message: HoverMessage, _: &mut Context<Self>) {
        match message {
            HoverMessage::Hover(name, hover) => self.hovers.push((name, hover)),
            HoverMessage::Top(top) => self.top = top,
            HoverMessage::Modal => self.modal = true,
            HoverMessage::Click => self.clicks += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = row()
            .width(Length::Fixed(50.0))
            .height(Length::Fixed(50.0))
            .on_click(cx.message(HoverMessage::Click))
            .on_hover(cx.callback(|hover| HoverMessage::Hover("inner", hover)))
            .child(
                row()
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .on_hover(cx.callback(|hover| HoverMessage::Hover("leaf", hover))),
            );
        let outer = row()
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .padding(20.0)
            .on_hover(cx.callback(|hover| HoverMessage::Hover("outer", hover)))
            .child(inner);
        let mut root = column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(self.top)))
            .child(outer);
        if self.modal {
            root = root.child(modal(button("Modal")));
        }
        root.into()
    }
}

fn hover(phase: HoverPhase, x: f32, y: f32, width: f32, height: f32) -> Hover {
    Hover {
        phase,
        x,
        y,
        width,
        height,
    }
}

fn take_hovers(ui: &mut Ui<Hovers>) -> Vec<(&'static str, Hover)> {
    std::mem::take(&mut ui.component_mut().hovers)
}

/// Runs the handlers a submitted frame left, as the host does on its next turn.
fn settle(ui: &mut Ui<impl Component>) {
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
        ui.update();
    }
}

#[test]
fn hover_reaches_every_stack_under_the_pointer_and_reports_leaving() {
    use HoverPhase::*;
    let mut ui = new_ui(Hovers {
        top: 0.0,
        modal: false,
        hovers: Vec::new(),
        clicks: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);

    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 10.0)));
    let outer = |phase, x, y| ("outer", hover(phase, x, y, 200.0, 100.0));
    let inner = |phase, x, y| ("inner", hover(phase, x, y, 50.0, 50.0));
    assert_eq!(take_hovers(&mut ui), [outer(Move, 10.0, 10.0)]);

    // A pressable stack drawn over the outer stack does not hide it.
    send(&mut ui, Event::PointerMove(Vector2::new(30.0, 30.0)));
    assert_eq!(
        take_hovers(&mut ui),
        [outer(Move, 30.0, 30.0), inner(Move, 10.0, 10.0)]
    );
    send(&mut ui, Event::PointerMove(Vector2::new(30.0, 30.0)));
    assert_eq!(take_hovers(&mut ui), []);
    click_at(&mut ui, Vector2::new(30.0, 30.0));
    assert_eq!(take_hovers(&mut ui), []);

    // A stack with only a hover handler does not take presses from the stack around it.
    click_at(&mut ui, Vector2::new(25.0, 25.0));
    assert_eq!(
        take_hovers(&mut ui),
        [
            outer(Move, 25.0, 25.0),
            inner(Move, 5.0, 5.0),
            ("leaf", hover(Move, 5.0, 5.0, 10.0, 10.0))
        ]
    );
    assert_eq!(ui.component().clicks, 2);
    send(&mut ui, Event::PointerMove(Vector2::new(30.0, 30.0)));
    take_hovers(&mut ui);

    send(&mut ui, Event::PointerMove(Vector2::new(100.0, 80.0)));
    assert_eq!(
        take_hovers(&mut ui),
        [inner(Leave, 10.0, 10.0), outer(Move, 100.0, 80.0)]
    );
    send(&mut ui, Event::PointerLeave);
    assert_eq!(take_hovers(&mut ui), [outer(Leave, 100.0, 80.0)]);
}

#[test]
fn hover_follows_stacks_that_move_under_a_still_pointer() {
    use HoverPhase::*;
    let mut ui = new_ui(Hovers {
        top: 0.0,
        modal: false,
        hovers: Vec::new(),
        clicks: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(30.0, 30.0)));
    take_hovers(&mut ui);

    // The new positions are found when the frame that moved the stacks is submitted, and
    // reported once the host runs the handlers, outside the frame.
    ui.queue(HoverMessage::Top(15.0));
    ui.update();
    present(&mut ui);
    assert_eq!(take_hovers(&mut ui), []);
    assert!(ui.busy());
    settle(&mut ui);
    assert!(!ui.busy());
    assert_eq!(
        take_hovers(&mut ui),
        [
            ("inner", hover(Leave, 10.0, 10.0, 50.0, 50.0)),
            ("outer", hover(Move, 30.0, 15.0, 200.0, 100.0)),
        ]
    );

    // A modal overlay takes the pointer from the stacks beneath it.
    ui.queue(HoverMessage::Modal);
    ui.update();
    present(&mut ui);
    settle(&mut ui);
    assert_eq!(
        take_hovers(&mut ui),
        [("outer", hover(Leave, 30.0, 15.0, 200.0, 100.0))]
    );
}

/// A stack with a hover handler, which the application can take away or remove with its stack.
struct Removed {
    handler: bool,
    shown: bool,
    hovers: Vec<Hover>,
}

enum RemovedMessage {
    Hover(Hover),
    Handler(bool),
    Shown(bool),
}

impl Component for Removed {
    type Message = RemovedMessage;

    fn update(&mut self, message: RemovedMessage, _: &mut Context<Self>) {
        match message {
            RemovedMessage::Hover(hover) => self.hovers.push(hover),
            RemovedMessage::Handler(handler) => self.handler = handler,
            RemovedMessage::Shown(shown) => self.shown = shown,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut stack = row()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(100.0));
        if self.handler {
            stack = stack.on_hover(cx.callback(RemovedMessage::Hover));
        }
        let root = column().align(Align::Start);
        if self.shown { root.child(stack) } else { root }.into()
    }
}

#[test]
fn hover_reports_leaving_when_the_handler_or_its_stack_goes() {
    use HoverPhase::*;
    let mut ui = new_ui(Removed {
        handler: true,
        shown: true,
        hovers: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let at = |phase| hover(phase, 10.0, 20.0, 100.0, 100.0);
    let change = |ui: &mut Ui<Removed>, message| {
        ui.queue(message);
        ui.update();
        present(ui);
        settle(ui);
        std::mem::take(&mut ui.component_mut().hovers)
    };

    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 20.0)));
    assert_eq!(ui.component().hovers, [at(Move)]);
    ui.component_mut().hovers.clear();
    assert_eq!(change(&mut ui, RemovedMessage::Handler(false)), [at(Leave)]);
    assert_eq!(change(&mut ui, RemovedMessage::Handler(true)), [at(Move)]);
    assert_eq!(change(&mut ui, RemovedMessage::Shown(false)), [at(Leave)]);
    assert_eq!(change(&mut ui, RemovedMessage::Shown(true)), [at(Move)]);
}

/// A column, which takes the horizontal wheel, around a scroll view of a row that zooms with
/// Ctrl+wheel and a row that takes the wheel without Ctrl.
struct Wheels {
    wheels: Vec<(&'static str, Wheel)>,
    // Whether the scroll view itself zooms with Ctrl+wheel.
    zooms: bool,
}

impl Component for Wheels {
    type Message = (&'static str, Wheel);

    fn update(&mut self, message: (&'static str, Wheel), _: &mut Context<Self>) {
        self.wheels.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let report = cx.callback(|message| message);
        let handler = move |name, takes: fn(&Wheel) -> bool| {
            let report = report.clone();
            move |input: &mut Routed<Wheel>| {
                // Calls made by a handler that then declines the wheel are dropped.
                let wheel = *input.event();
                input.call(&report, (name, wheel));
                takes(&wheel)
            }
        };
        let content = column()
            .child(
                row()
                    .height(Length::Fixed(100.0))
                    .on_wheel(handler("zoom", |wheel| wheel.ctrl)),
            )
            .child(
                row()
                    .height(Length::Fixed(100.0))
                    .on_wheel(handler("plain", |wheel| !wheel.ctrl))
                    .on_wheel(handler("tilt", |wheel| !wheel.ctrl && wheel.horizontal)),
            )
            .child(row().height(Length::Fixed(400.0)));
        let mut view = scroll_view(content).height(Length::Fixed(200.0));
        if self.zooms {
            view = view.on_wheel(handler("view", |wheel| wheel.ctrl));
        }
        column()
            .child(view)
            .on_wheel(handler("outer", |wheel| wheel.horizontal))
            .into()
    }
}

fn wheel_event(point: Vector2, notches: f32, axis: Axis, ctrl: bool) -> Event {
    Event::Wheel {
        point,
        amount: WheelAmount::Lines(notches * 3.0),
        notches,
        axis,
        ctrl,
    }
}

fn scroll_offset(ui: &Ui<Wheels>) -> f64 {
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    offset.unwrap()
}

#[test]
fn wheel_handlers_take_the_wheel_they_declare_ahead_of_scroll_views() {
    let mut ui = new_ui(Wheels {
        wheels: Vec::new(),
        zooms: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let zoom = Vector2::new(50.0, 50.0);
    let plain = Vector2::new(50.0, 150.0);

    // Without Ctrl, the wheel passes the Ctrl+wheel stack and scrolls the view.
    send(&mut ui, wheel_event(zoom, -1.0, Axis::Vertical, false));
    assert!(ui.component().wheels.is_empty());
    let scrolled = scroll_offset(&ui);
    assert!(scrolled > 0.0);
    send(&mut ui, wheel_event(zoom, 1.0, Axis::Vertical, false));
    present(&mut ui);
    assert_eq!(scroll_offset(&ui), 0.0);

    send(&mut ui, wheel_event(zoom, 1.0, Axis::Vertical, true));
    // The handler declared last on an element is tried first.
    send(&mut ui, wheel_event(plain, -0.5, Axis::Horizontal, false));
    send(&mut ui, wheel_event(plain, -1.0, Axis::Vertical, false));
    // A wheel that the zoom row and the scroll view decline reaches the column around them.
    send(&mut ui, wheel_event(zoom, 0.5, Axis::Horizontal, false));
    let expected = |name, y, height, notches, horizontal| {
        let wheel = Wheel {
            x: 50.0,
            y,
            width: 300.0,
            height,
            notches,
            amount: WheelAmount::Lines(notches * 3.0),
            horizontal,
            ctrl: name == "zoom",
        };
        (name, wheel)
    };
    assert_eq!(
        ui.component().wheels,
        [
            expected("zoom", 50.0, 100.0, 1.0, false),
            expected("tilt", 50.0, 100.0, -0.5, true),
            expected("plain", 50.0, 100.0, -1.0, false),
            expected("outer", 50.0, 300.0, 0.5, true),
        ]
    );
    assert_eq!(scroll_offset(&ui), 0.0);

    // With Ctrl, both rows decline the vertical wheel and the view scrolls.
    send(&mut ui, wheel_event(plain, -1.0, Axis::Vertical, true));
    assert_eq!(ui.component().wheels.len(), 4);
    assert_eq!(scroll_offset(&ui), scrolled);
}

#[test]
fn a_scroll_views_wheel_handler_comes_before_its_scrolling() {
    let mut ui = new_ui(Wheels {
        wheels: Vec::new(),
        zooms: true,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let plain = Vector2::new(50.0, 150.0);

    // The view could scroll, but its handler takes Ctrl+wheel first, after the rows inside it.
    send(&mut ui, wheel_event(plain, -1.0, Axis::Vertical, true));
    let names: Vec<_> = ui
        .component()
        .wheels
        .iter()
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(names, ["view"]);
    assert_eq!(scroll_offset(&ui), 0.0);
    send(&mut ui, wheel_event(plain, -1.0, Axis::Vertical, false));
    assert_eq!(ui.component().wheels.len(), 2);
    assert_eq!(ui.component().wheels[1].0, "plain");
}

/// A list that zooms with Ctrl+wheel.
struct ListWheels {
    wheels: Vec<Wheel>,
}

impl Component for ListWheels {
    type Message = Wheel;

    fn update(&mut self, message: Wheel, _: &mut Context<Self>) {
        self.wheels.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let report = cx.callback(|wheel| wheel);
        cx.list(20, 30.0, |_: &Self, index, _| {
            label(index.to_string()).into()
        })
        .on_wheel(move |input: &mut Routed<Wheel>| {
            let wheel = *input.event();
            input.call(&report, wheel);
            wheel.ctrl
        })
        .into()
    }
}

#[test]
fn a_lists_wheel_handler_comes_before_its_scrolling() {
    let mut ui = new_ui(ListWheels { wheels: Vec::new() });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let offset = |ui: &Ui<ListWheels>| match &ui.root(MAIN).kind {
        NodeKind::List(list) => list.offset,
        _ => panic!(),
    };
    let point = Vector2::new(50.0, 50.0);
    send(&mut ui, wheel_event(point, -1.0, Axis::Vertical, true));
    assert_eq!(ui.component().wheels.len(), 1);
    assert_eq!(offset(&ui), 0.0);
    send(&mut ui, wheel_event(point, -1.0, Axis::Vertical, false));
    // The declined wheel's call is dropped, and the list scrolls.
    assert_eq!(ui.component().wheels.len(), 1);
    let scrolled = offset(&ui);
    assert!(scrolled > 0.0);
    // Over the scrollbar, the handler still comes first.
    send(
        &mut ui,
        wheel_event(Vector2::new(296.0, 50.0), -1.0, Axis::Vertical, true),
    );
    assert_eq!(ui.component().wheels.len(), 2);
    assert_eq!(offset(&ui), scrolled);
}

/// A column whose wheel handler takes every wheel, around a scroll view that can scroll.
struct OuterWheel {
    wheels: usize,
}

impl Component for OuterWheel {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {
        self.wheels += 1;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let report = cx.callback(|()| ());
        let content = column().child(row().height(Length::Fixed(1000.0)));
        column()
            .child(scroll_view(content).height(Length::Fixed(200.0)))
            .on_wheel(move |input: &mut Routed<Wheel>| {
                input.call(&report, ());
                true
            })
            .into()
    }
}

#[test]
fn wheel_handlers_around_a_scroll_view_come_before_its_scrolling() {
    let mut ui = new_ui(OuterWheel { wheels: 0 });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    send(
        &mut ui,
        wheel_event(Vector2::new(50.0, 50.0), -1.0, Axis::Vertical, false),
    );
    assert_eq!(ui.component().wheels, 1);
    let mut offset = None;
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offset = Some(scroll.offset);
        }
    });
    assert_eq!(offset, Some(0.0));
}

#[test]
fn the_wheel_over_a_modals_scrim_scrolls_nothing() {
    let mut ui = popper(|_| {
        let content = column().child(row().height(Length::Fixed(1000.0)));
        let view = scroll_view(content)
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(100.0));
        column()
            .child(row().height(Length::Fixed(50.0)))
            .child(modal(view))
            .into()
    });
    let offset = |ui: &Ui<Popper>| {
        let mut offset = None;
        ui.root(MAIN).visit(&mut |node| {
            if let NodeKind::Scroll(scroll) = &node.kind {
                offset = Some((scroll.offset, node.bounds));
            }
        });
        offset.unwrap()
    };
    let (_, bounds) = offset(&ui);
    let scrim = Vector2::new(bounds.left - 10.0, bounds.top - 10.0);
    assert!(scrim.x > 0.0 && scrim.y > 0.0);
    send(&mut ui, wheel_event(scrim, -1.0, Axis::Vertical, false));
    assert_eq!(offset(&ui).0, 0.0);
    // Over the content, the wheel scrolls it.
    let inside = Vector2::new(bounds.left + 10.0, bounds.top + 10.0);
    send(&mut ui, wheel_event(inside, -1.0, Axis::Vertical, false));
    assert!(offset(&ui).0 > 0.0);
}

/// A row with a move handler around a popup anchor, Open, and a row with its own move handler
/// around B, beside the popup's content. Each handler reports ten times its number plus the
/// child holding the target, and takes the move.
fn moves(cx: &mut ViewContext<Popper>) -> Element {
    let report = |number: u32, cx: &mut ViewContext<Popper>| {
        let report = cx.callback(|message| message);
        move |moved: &mut Routed<PointerMove>| {
            let child = moved.target_child().map_or(9, |child| child as u32);
            moved.call(&report, number * 10 + child);
            true
        }
    };
    let beside = row().child(item("B", 0, cx)).on_pointer_move(report(2, cx));
    row()
        .align(Align::Start)
        .child(popup(anchor(), item("Inside", 0, cx)))
        .child(beside)
        .on_pointer_move(report(1, cx))
        .into()
}

#[test]
fn moves_go_from_their_target_outward_and_beneath_a_popup_only_to_its_owners() {
    let mut ui = popper(moves);
    let center = |ui: &Ui<Popper>, name: &str| {
        let mut bounds = None;
        ui.root(MAIN).visit(&mut |node| {
            if node.is_pressable() && label_of(node) == name {
                bounds = Some(node.bounds);
            }
        });
        let bounds = bounds.unwrap();
        Vector2::new(
            (bounds.left + bounds.right) / 2.0,
            (bounds.top + bounds.bottom) / 2.0,
        )
    };
    let b = center(&ui, "B");
    send(&mut ui, Event::PointerMove(b));
    let open = center(&ui, "Open");
    click_at(&mut ui, open);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    // B is beside the content, so only the row holding the popup sees the pointer over it.
    send(&mut ui, Event::PointerMove(b));
    let inside = center(&ui, "Inside");
    send(&mut ui, Event::PointerMove(inside));
    // During a press, moves go from the element pressed.
    send(
        &mut ui,
        Event::PointerDown {
            point: inside,
            clicks: 1,
            shift: false,
            drag_distance: Vector2::new(4.0, 4.0),
        },
    );
    send(&mut ui, Event::PointerMove(b));
    assert_eq!(ui.component().clicks, [20, 11, 10, 10]);
}

#[test]
fn moves_over_an_elements_empty_area_reach_its_handler() {
    let mut ui = popper(|cx| {
        let report = cx.callback(|message| message);
        row()
            .child(item("A", 0, cx))
            .on_pointer_move(move |moved: &mut Routed<PointerMove>| {
                let child = moved.target_child().map_or(9, |child| child as u32);
                moved.call(&report, child);
                true
            })
            .into()
    });
    send(&mut ui, Event::PointerMove(Vector2::new(20.0, 20.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(250.0, 20.0)));
    assert_eq!(ui.component().clicks, [0, 9]);
}

#[test]
fn moves_pass_disabled_elements() {
    let mut ui = popper(|cx| {
        let handler = |number: u32, cx: &mut ViewContext<Popper>| {
            let report = cx.callback(|message| message);
            move |moved: &mut Routed<PointerMove>| {
                moved.call(&report, number);
                true
            }
        };
        // A disabled scroll view's scrollbar still takes the pointer, so the move starts inside
        // the disabled column.
        let content = column().height(Length::Fixed(1000.0));
        let list = scroll_view(content).height(Length::Fixed(100.0));
        let disabled = column()
            .child(list)
            .enabled(false)
            .on_pointer_move(handler(2, cx));
        column()
            .child(disabled)
            .on_pointer_move(handler(1, cx))
            .into()
    });
    send(&mut ui, Event::PointerMove(Vector2::new(296.0, 20.0)));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn moves_in_a_modal_overlay_do_not_reach_the_elements_outside_it() {
    let mut ui = popper(|cx| {
        let report = cx.callback(|message| message);
        column()
            .child(modal(item("Inside", 0, cx)))
            .on_pointer_move(move |moved: &mut Routed<PointerMove>| {
                moved.call(&report, 1);
                true
            })
            .into()
    });
    send(&mut ui, Event::PointerMove(Vector2::new(150.0, 150.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(5.0, 5.0)));
    assert!(ui.component().clicks.is_empty());
}
