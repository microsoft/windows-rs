//! Pointer checks the public testing harness cannot express: a move to the same point, the
//! pointer leaving the window, when hover changes from a frame are reported, Ctrl and horizontal
//! wheels, and points such as a scrollbar that are not an element's center. The rest are in
//! `tests/behavior/hover.rs`.

use super::*;

/// A stack with a hover handler around a smaller one with its own, below a gap the application
/// sets.
struct Hovers {
    top: f32,
    hovers: Vec<(&'static str, Hover)>,
}

#[derive(Clone)]
enum HoverMessage {
    Hover(&'static str, Hover),
    Top(f32),
}

impl Component for Hovers {
    type Message = HoverMessage;

    fn update(&mut self, message: HoverMessage, _: &mut Context<Self>) {
        match message {
            HoverMessage::Hover(name, hover) => self.hovers.push((name, hover)),
            HoverMessage::Top(top) => self.top = top,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let inner = row()
            .width(Length::Fixed(50.0))
            .height(Length::Fixed(50.0))
            .on_click(cx.message(HoverMessage::Top(0.0)))
            .on_hover(cx.callback(|hover| HoverMessage::Hover("inner", hover)));
        let outer = row()
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .padding(20.0)
            .on_hover(cx.callback(|hover| HoverMessage::Hover("outer", hover)))
            .child(inner);
        column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(self.top)))
            .child(outer)
            .into()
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

fn hovers() -> Ui<Hovers> {
    let mut ui = new_ui(Hovers {
        top: 0.0,
        hovers: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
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
fn a_repeated_move_reports_nothing_and_leaving_the_window_reports_leaving() {
    use HoverPhase::*;
    let mut ui = hovers();
    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 10.0)));
    let outer = |phase| ("outer", hover(phase, 10.0, 10.0, 200.0, 100.0));
    assert_eq!(take_hovers(&mut ui), [outer(Move)]);
    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 10.0)));
    assert_eq!(take_hovers(&mut ui), []);
    send(&mut ui, Event::PointerLeave);
    assert_eq!(take_hovers(&mut ui), [outer(Leave)]);
}

#[test]
fn hover_changes_from_a_frame_are_reported_after_it() {
    let mut ui = hovers();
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
            ("inner", hover(HoverPhase::Leave, 10.0, 10.0, 50.0, 50.0)),
            ("outer", hover(HoverPhase::Move, 30.0, 15.0, 200.0, 100.0)),
        ]
    );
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
            expected("outer", 50.0, 300.0, 0.5, true),
        ]
    );
    assert_eq!(scroll_offset(&ui), 0.0);

    // With Ctrl, both rows decline the vertical wheel and the view scrolls.
    send(&mut ui, wheel_event(plain, -1.0, Axis::Vertical, true));
    assert_eq!(ui.component().wheels.len(), 3);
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
    // Over the scrollbar, the handler still comes first.
    send(
        &mut ui,
        wheel_event(Vector2::new(296.0, 50.0), -1.0, Axis::Vertical, true),
    );
    assert_eq!(ui.component().wheels.len(), 2);
    assert_eq!(offset(&ui), 0.0);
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
