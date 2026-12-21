use super::*;
use popup::{anchor, item};

/// Outer, 200 by 100 with 20 of padding, below a gap the application sets, around Inner, a
/// pressable 50 by 50 stack, which holds at its center a 10 by 10 stack with only a hover handler.
/// Each reports its hovers. A modal overlay covers them when `modal` is set.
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
            .name("Inner")
            .width(Length::Fixed(50.0))
            .height(Length::Fixed(50.0))
            .padding(20.0)
            .on_click(cx.message(HoverMessage::Click))
            .on_hover(cx.callback(|hover| HoverMessage::Hover("inner", hover)))
            .child(
                row()
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .on_hover(cx.callback(|hover| HoverMessage::Hover("leaf", hover))),
            );
        let outer = row()
            .name("Outer")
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

fn hovers() -> Harness<Hovers> {
    Harness::new(Hovers {
        top: 0.0,
        modal: false,
        hovers: Vec::new(),
        clicks: 0,
    })
    .size(300.0, 300.0)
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

/// The hovers reported since the last call.
fn take_hovers(harness: &Harness<Hovers>, seen: &mut usize) -> Vec<(&'static str, Hover)> {
    let hovers = harness.component().hovers[*seen..].to_vec();
    *seen += hovers.len();
    hovers
}

#[test]
fn hover_reaches_every_stack_under_the_pointer_and_reports_leaving() {
    use HoverPhase::*;
    let mut harness = hovers();
    let mut seen = 0;
    let outer = |phase, x, y| ("outer", hover(phase, x, y, 200.0, 100.0));
    let inner = |phase, x, y| ("inner", hover(phase, x, y, 50.0, 50.0));

    // The center of Outer, (100, 50), is beside Inner.
    harness.hover(Query::name("Outer"));
    assert_eq!(take_hovers(&harness, &mut seen), [outer(Move, 100.0, 50.0)]);

    // A pressable stack drawn over the outer stack does not hide it, and a stack with only a
    // hover handler does not take presses from the stack around it.
    harness.click(Query::name("Inner"));
    assert_eq!(
        take_hovers(&harness, &mut seen),
        [
            outer(Move, 45.0, 45.0),
            inner(Move, 25.0, 25.0),
            ("leaf", hover(Move, 5.0, 5.0, 10.0, 10.0))
        ]
    );
    assert_eq!(harness.component().clicks, 1);
    harness.click(Query::name("Inner"));
    assert_eq!(take_hovers(&harness, &mut seen), []);
    assert_eq!(harness.component().clicks, 2);

    harness.hover(Query::name("Outer"));
    assert_eq!(
        take_hovers(&harness, &mut seen),
        [
            inner(Leave, 25.0, 25.0),
            ("leaf", hover(Leave, 5.0, 5.0, 10.0, 10.0)),
            outer(Move, 100.0, 50.0)
        ]
    );
}

#[test]
fn hover_follows_stacks_that_move_under_a_still_pointer() {
    use HoverPhase::*;
    let mut harness = hovers();
    let mut seen = 0;
    harness.hover(Query::name("Inner"));
    take_hovers(&harness, &mut seen);

    // The pointer stays at (45, 45), outside Inner once it is lowered.
    harness.send(HoverMessage::Top(30.0));
    assert_eq!(
        take_hovers(&harness, &mut seen),
        [
            ("inner", hover(Leave, 25.0, 25.0, 50.0, 50.0)),
            ("leaf", hover(Leave, 5.0, 5.0, 10.0, 10.0)),
            ("outer", hover(Move, 45.0, 15.0, 200.0, 100.0)),
        ]
    );

    // A modal overlay takes the pointer from the stacks beneath it.
    harness.send(HoverMessage::Modal);
    assert_eq!(
        take_hovers(&harness, &mut seen),
        [("outer", hover(Leave, 45.0, 15.0, 200.0, 100.0))]
    );
}

#[test]
fn hover_reports_leaving_when_the_handler_or_its_stack_goes() {
    use HoverPhase::*;

    /// A stack with a hover handler, which the application can take away or remove with its
    /// stack.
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
                .name("Stack")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(100.0));
            if self.handler {
                stack = stack.on_hover(cx.callback(RemovedMessage::Hover));
            }
            let root = column().align(Align::Start);
            if self.shown { root.child(stack) } else { root }.into()
        }
    }

    let mut harness = Harness::new(Removed {
        handler: true,
        shown: true,
        hovers: Vec::new(),
    })
    .size(300.0, 300.0);
    let at = |phase| hover(phase, 50.0, 50.0, 100.0, 100.0);
    let change = |harness: &mut Harness<Removed>, message| {
        let seen = harness.component().hovers.len();
        harness.send(message);
        harness.component().hovers[seen..].to_vec()
    };

    harness.hover(Query::name("Stack"));
    assert_eq!(harness.component().hovers, [at(Move)]);
    assert_eq!(
        change(&mut harness, RemovedMessage::Handler(false)),
        [at(Leave)]
    );
    assert_eq!(
        change(&mut harness, RemovedMessage::Handler(true)),
        [at(Move)]
    );
    assert_eq!(
        change(&mut harness, RemovedMessage::Shown(false)),
        [at(Leave)]
    );
    assert_eq!(
        change(&mut harness, RemovedMessage::Shown(true)),
        [at(Move)]
    );
}

/// A column, which takes the horizontal wheel, around a scroll view of Zoom, a row that zooms with
/// Ctrl+wheel, and Plain, a row that takes the wheel without Ctrl, each 100 high. The scroll view
/// takes Ctrl+wheel itself when `zooms` is set.
struct Wheels {
    wheels: Vec<(&'static str, Wheel)>,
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
                    .name("Zoom")
                    .height(Length::Fixed(100.0))
                    .on_wheel(handler("zoom", |wheel| wheel.ctrl)),
            )
            .child(
                row()
                    .name("Plain")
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

fn wheels(zooms: bool) -> Harness<Wheels> {
    Harness::new(Wheels {
        wheels: Vec::new(),
        zooms,
    })
    .size(300.0, 300.0)
}

/// How far the scroll view has scrolled, from where its first row is.
fn scrolled(harness: &Harness<Wheels>) -> f32 {
    -harness.find(Query::name("Zoom")).bounds().top
}

#[test]
fn wheel_handlers_take_the_wheel_they_declare_ahead_of_scroll_views() {
    let mut harness = wheels(false);

    // Without Ctrl, the wheel passes the Ctrl+wheel stack and scrolls the view.
    harness.wheel(Query::name("Zoom"), -1.0);
    assert!(harness.component().wheels.is_empty());
    assert!(scrolled(&harness) > 0.0);
    harness.wheel(Query::name("Zoom"), 1.0);
    assert_eq!(scrolled(&harness), 0.0);

    // The row that takes the wheel without Ctrl takes it, and the view does not scroll.
    harness.wheel(Query::name("Plain"), -1.0);
    let wheel = Wheel {
        x: 150.0,
        y: 50.0,
        width: 300.0,
        height: 100.0,
        notches: -1.0,
        amount: WheelAmount::Lines(-3.0),
        horizontal: false,
        ctrl: false,
    };
    assert_eq!(harness.component().wheels, [("plain", wheel)]);
    assert_eq!(scrolled(&harness), 0.0);
}

#[test]
fn a_scroll_views_wheel_handler_lets_the_rows_inside_it_go_first() {
    let mut harness = wheels(true);
    harness.wheel(Query::name("Plain"), -1.0);
    let names: Vec<_> = harness
        .component()
        .wheels
        .iter()
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(names, ["plain"]);
    assert_eq!(scrolled(&harness), 0.0);
}

#[test]
fn a_lists_declined_wheel_drops_its_calls_and_scrolls_the_list() {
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

    let mut harness = Harness::new(ListWheels { wheels: Vec::new() }).size(300.0, 300.0);
    let top = |harness: &Harness<ListWheels>| harness.find(Query::name("5")).bounds().top;
    let before = top(&harness);
    harness.wheel(Query::name("1"), -1.0);
    assert!(harness.component().wheels.is_empty());
    assert!(top(&harness) < before);
}

#[test]
fn wheel_handlers_around_a_scroll_view_come_before_its_scrolling() {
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
            let content = column().child(row().name("Content").height(Length::Fixed(1000.0)));
            column()
                .child(scroll_view(content).height(Length::Fixed(200.0)))
                .on_wheel(move |input: &mut Routed<Wheel>| {
                    input.call(&report, ());
                    true
                })
                .into()
        }
    }

    let mut harness = Harness::new(OuterWheel { wheels: 0 }).size(300.0, 300.0);
    harness.wheel(Query::name("Content"), -1.0);
    assert_eq!(harness.component().wheels, 1);
    assert_eq!(harness.find(Query::name("Content")).bounds().top, 0.0);
}

#[test]
fn the_wheel_over_a_modals_scrim_scrolls_nothing() {
    let mut harness = app(|_| {
        let content = column().child(row().name("Content").height(Length::Fixed(1000.0)));
        let view = scroll_view(content)
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(100.0));
        column()
            .child(row().name("Beneath").height(Length::Fixed(50.0)))
            .child(modal(view))
            .into()
    });
    let top = |harness: &Harness<App>| harness.find(Query::name("Content")).bounds().top;
    let before = top(&harness);
    // Beneath is under the scrim, outside the dialog.
    assert!(harness.covered_by(Query::name("Beneath")).is_some());
    harness.wheel(Query::name("Beneath"), -1.0);
    assert_eq!(top(&harness), before);
    // Over the content, the wheel scrolls it.
    harness.wheel(Query::name("Content"), -1.0);
    assert!(top(&harness) < before);
}

/// A row with a move handler around a popup anchor, Open, and a row with its own move handler
/// around B, beside the popup's content, Inside. Each handler reports ten times its number plus
/// the child holding the target, and takes the move.
fn moves(cx: &mut ViewContext<App>) -> Element {
    let report = |number: u32, cx: &mut ViewContext<App>| {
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
    let mut harness = app(moves);
    harness.hover(Query::name("B"));
    harness.click(Query::name("Open"));
    assert_eq!(harness.find(Query::name("Open")).expanded(), Some(true));
    // B is beside the content, so only the row holding the popup sees the pointer over it.
    harness.hover(Query::name("B"));
    harness.hover(Query::name("Inside"));
    // During a press, moves go from the element pressed.
    harness.drag(Query::name("Inside"), Query::name("B"));
    assert_eq!(harness.component().clicks, [20, 10, 11, 10, 10]);
}

#[test]
fn moves_over_an_elements_empty_area_reach_its_handler() {
    let mut harness = app(|cx| {
        let report = cx.callback(|message| message);
        row()
            .name("Row")
            .child(item("A", 0, cx))
            .on_pointer_move(move |moved: &mut Routed<PointerMove>| {
                let child = moved.target_child().map_or(9, |child| child as u32);
                moved.call(&report, child);
                true
            })
            .into()
    });
    harness.hover(Query::name("A"));
    // The center of Row is beside A.
    harness.hover(Query::name("Row"));
    assert_eq!(harness.component().clicks, [0, 9]);
}

#[test]
fn moves_in_a_modal_overlay_do_not_reach_the_elements_outside_it() {
    let mut harness = app(|cx| {
        let report = cx.callback(|message| message);
        column()
            .child(row().name("Beneath").height(Length::Fixed(40.0)))
            .child(modal(item("Inside", 0, cx)))
            .on_pointer_move(move |moved: &mut Routed<PointerMove>| {
                moved.call(&report, 1);
                true
            })
            .into()
    });
    harness.hover(Query::name("Inside"));
    assert!(harness.covered_by(Query::name("Beneath")).is_some());
    harness.hover(Query::name("Beneath"));
    assert!(harness.component().clicks.is_empty());
}

// As Windows hit-tests the topmost window under the pointer and then its parents, an element
// with only a move handler drawn on top of a pressable stack, but not inside it, takes the press
// and hides the stack from hover handlers.
#[test]
fn presses_and_hovers_go_to_the_element_on_top() {
    let mut harness = app(|cx| {
        let under = row()
            .name("Under")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .on_click(cx.message(1))
            .on_hover(cx.callback(|_| 2));
        let cover = row()
            .name("Cover")
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(40.0))
            .on_pointer_move(|_: &mut Routed<PointerMove>| false);
        grid()
            .columns([Length::Auto])
            .rows([Length::Auto])
            .cell(0, 0, under)
            .cell(0, 0, cover)
            .into()
    });
    harness.hover(Query::name("Cover"));
    assert!(harness.component().clicks.is_empty());
    harness.click_over(Query::name("Cover"));
    assert!(harness.component().clicks.is_empty());
    assert_eq!(
        harness
            .covered_by(Query::name("Under"))
            .map(|found| found.name().to_string()),
        None,
        "a press beside Cover still reaches Under"
    );
    harness.click(Query::name("Under"));
    assert_eq!(harness.component().clicks.first(), Some(&2));
    assert_eq!(harness.component().clicks.last(), Some(&1));
}

// A cover that takes no presses still hides the stack beneath it, so the harness cannot press it.
#[test]
fn an_element_on_top_that_takes_no_presses_covers_what_is_beneath() {
    let mut harness = app(|cx| {
        let under = row()
            .name("Under")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .on_click(cx.message(1));
        let cover = row()
            .name("Cover")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .on_pointer_move(|_: &mut Routed<PointerMove>| false);
        grid()
            .columns([Length::Auto])
            .rows([Length::Auto])
            .cell(0, 0, under)
            .cell(0, 0, cover)
            .into()
    });
    assert_eq!(
        harness
            .covered_by(Query::name("Under"))
            .map(|found| found.name().to_string()),
        Some("Cover".to_string())
    );
    harness.click_over(Query::name("Under"));
    assert!(harness.component().clicks.is_empty());
}

/// A stack that declares a hover handler and a focus handler twice, around a button, then
/// replaces its frame, beside a stack that declares only a click handler, twice.
struct Replaced {
    told: Vec<&'static str>,
}

impl Component for Replaced {
    type Message = &'static str;

    fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
        self.told.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut stack = row()
            .on_hover(cx.callback(|_| "first hover"))
            .on_focus(cx.callback(|_| "first focus"))
            .on_hover(cx.callback(|_| "hover"))
            .on_focus(cx.callback(|_| "focus"));
        *stack.frame() = Frame::default();
        let clicked = row()
            .name("Clicked")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(100.0))
            .on_click(cx.message("first click"))
            .on_click(cx.message("click"));
        row()
            .child(
                stack
                    .name("Stack")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(100.0))
                    .child(button("Button")),
            )
            .child(clicked)
            .into()
    }
}

#[test]
fn a_stack_keeps_its_last_handlers_apart_from_its_frame() {
    let mut ui = Harness::new(Replaced { told: Vec::new() }).size(300.0, 300.0);
    ui.focus(Query::name("Button"));
    assert_eq!(ui.component().told, ["focus"]);
    ui.hover(Query::name("Stack"));
    assert_eq!(ui.component().told, ["focus", "hover"]);
    ui.click(Query::name("Clicked"));
    assert_eq!(ui.component().told.last(), Some(&"click"));
}
