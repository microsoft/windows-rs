use super::*;

#[test]
fn native_keypad_and_zoom_shortcuts_reach_the_container_with_a_button_focused() {
    struct Keypad(Vec<VirtualKey>);

    impl Component for Keypad {
        type Message = VirtualKey;

        fn update(&mut self, key: VirtualKey, _: &mut Context<Self>) {
            self.0.push(key);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut keys =
                column().child(button("Focused button").on_click(cx.message(VirtualKey::Other)));
            for key in (0..10).map(VirtualKey::NumberPad).chain([
                VirtualKey::Add,
                VirtualKey::Subtract,
                VirtualKey::Multiply,
                VirtualKey::Divide,
                VirtualKey::Decimal,
                VirtualKey::Enter,
                VirtualKey::Plus,
                VirtualKey::Minus,
            ]) {
                keys = keys.on_key(key, cx.message(key));
            }
            keys.into()
        }
    }

    let mut ui = new_ui(Keypad(Vec::new()));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert!(ui.window(MAIN).input.focused().is_some());
    for native in (0x60..=0x69).chain([0x6b, 0x6d, 0x6a, 0x6f, 0x6e, 0x0d, 0xbb, 0xbd]) {
        key(&mut ui, virtual_key(native), false);
    }
    let expected: Vec<_> = (0..10)
        .map(VirtualKey::NumberPad)
        .chain([
            VirtualKey::Add,
            VirtualKey::Subtract,
            VirtualKey::Multiply,
            VirtualKey::Divide,
            VirtualKey::Decimal,
            VirtualKey::Enter,
            VirtualKey::Plus,
            VirtualKey::Minus,
        ])
        .collect();
    assert_eq!(ui.component().0, expected);

    // Main-keyboard digits and Num Lock-off navigation are not keypad digit shortcuts.
    key(&mut ui, virtual_key(0x31), false);
    key(&mut ui, virtual_key(0x23), false);
    key(&mut ui, virtual_key(0x61), true);
    assert_eq!(ui.component().0, expected);
}

#[test]
fn keyed_children_keep_identity_and_focus_when_reordered() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    let ids = [id_of(&ui, 1), id_of(&ui, 2), id_of(&ui, 3)];
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(ids[1]));

    queue(&ui, Message::Set(vec![3, 2, 1]));
    ui.update();
    ui.prepare();

    let order: Vec<_> = ui.root(MAIN).children.iter().map(|node| node.id).collect();
    assert_eq!(order, [ids[2], ids[1], ids[0]]);
    assert_eq!(ui.window(MAIN).input.focused(), Some(ids[1]));

    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(ids[0]));
}

#[test]
fn removing_focused_or_pressed_node_clears_input_state() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, down(Vector2::new(10.0, 50.0)));
    assert_eq!(ui.window(MAIN).input.focused(), Some(id_of(&ui, 2)));
    assert!(ui.window(MAIN).input.pressed.is_some());

    queue(&ui, Message::Set(vec![1]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), None);
    assert_eq!(ui.window(MAIN).input.pressed, None);

    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn fill_divides_remaining_space_by_weight() {
    let mut ui = fixture(&[]);
    ui.component_mut().fill = true;
    ui.prepare();

    let widths: Vec<_> = ui
        .root(MAIN)
        .children
        .iter()
        .map(|node| node.bounds.width())
        .collect();
    // Shares of 200 / 3 and 400 / 3, with edges rounded to whole pixels.
    assert_eq!(widths, [100.0, 67.0, 133.0]);
}

#[test]
fn tab_traverses_in_tree_order_and_wraps() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    let ids = [id_of(&ui, 1), id_of(&ui, 2), id_of(&ui, 3)];

    let mut forward = Vec::new();
    for _ in 0..4 {
        key(&mut ui, VirtualKey::Tab, false);
        forward.push(ui.window(MAIN).input.focused().unwrap());
    }
    assert_eq!(forward, [ids[0], ids[1], ids[2], ids[0]]);
    assert!(ui.window(MAIN).input.focus_visible);

    key(&mut ui, VirtualKey::Tab, true);
    assert_eq!(ui.window(MAIN).input.focused(), Some(ids[2]));
}

#[test]
fn enter_clicks_on_key_down_and_space_on_key_up() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);

    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Enter,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    assert_eq!(ui.component().clicks, [1]);

    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    assert_eq!(ui.component().clicks, [1]);
    assert!(ui.window(MAIN).input.is_pressed(id_of(&ui, 1)));
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert_eq!(ui.component().clicks, [1, 1]);
}

#[test]
fn space_press_is_cancelled_by_focus_moving_away() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Tab,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn pointer_click_requires_release_over_pressed_button() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    send(&mut ui, down(Vector2::new(10.0, 10.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert!(ui.component().clicks.is_empty());

    send(&mut ui, down(Vector2::new(10.0, 10.0)));
    send(&mut ui, Event::PointerCancel);
    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 10.0)));
    assert!(ui.component().clicks.is_empty());

    click_at(&mut ui, Vector2::new(10.0, 50.0));
    assert_eq!(ui.component().clicks, [2]);
    assert!(!ui.window(MAIN).input.focus_visible);
}

#[test]
fn pointer_resolves_against_submitted_geometry() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    ui.prepare();

    // The reordered layout has not been submitted, so the top slot still shows item 1.
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);

    present(&mut ui);
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1, 2]);
}

#[test]
fn hover_follows_submitted_geometry_under_a_stationary_pointer() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(10.0, 10.0)));
    assert_eq!(ui.window(MAIN).input.hovered, Some(id_of(&ui, 1)));

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.hovered, Some(id_of(&ui, 1)));

    present(&mut ui);
    assert_eq!(ui.window(MAIN).input.hovered, Some(id_of(&ui, 2)));
}

#[test]
fn discarded_frame_does_not_publish_geometry() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);

    queue(&ui, Message::Set(vec![2, 1]));
    ui.update();
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    target
        .draw(|session| {
            Direct2D::draw(session, &device, &Images::default(), |surface| {
                ui.paint(MAIN, surface);
            })
        })
        .unwrap();
    ui.discard(MAIN);
    assert!(ui.needs_frame(MAIN));

    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn disabled_buttons_ignore_input() {
    let mut ui = fixture(&[1, 2]);
    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    present(&mut ui);

    click_at(&mut ui, Vector2::new(10.0, 50.0));
    assert_eq!(ui.window(MAIN).input.hovered, None);
    assert_eq!(ui.window(MAIN).input.focused(), None);

    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(id_of(&ui, 1)));
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(ui.component().clicks, [1]);

    // A pointer press uses the submitted geometry, which predates disabling the first button.
    queue(&ui, Message::Disable(vec![1, 2]));
    ui.update();
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(ui.window(MAIN).input.focused(), None);
}

#[test]
fn disabling_a_pressed_button_cancels_the_click() {
    let mut ui = fixture(&[1, 2]);
    present(&mut ui);
    send(&mut ui, down(Vector2::new(10.0, 50.0)));
    assert!(ui.window(MAIN).input.pressed.is_some());

    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.pressed, None);

    let effects = ui.event(MAIN, Event::PointerUp(Vector2::new(10.0, 50.0)));
    assert_eq!(effects.capture, Some(false));
    assert!(effects.calls.is_empty());

    queue(&ui, Message::Disable(vec![1]));
    ui.update();
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    send(
        &mut ui,
        Event::KeyDown {
            key: VirtualKey::Space,
            shift: false,
            ctrl: false,
            alt: false,
        },
    );
    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Space,
        },
    );
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn disabling_the_focused_button_moves_focus() {
    let mut ui = fixture(&[1, 2, 3]);
    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(id_of(&ui, 2)));

    queue(&ui, Message::Disable(vec![2]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), Some(id_of(&ui, 3)));

    queue(&ui, Message::Disable(vec![2, 3]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), Some(id_of(&ui, 1)));

    queue(&ui, Message::Disable(vec![1, 2, 3]));
    ui.update();
    ui.prepare();
    assert_eq!(ui.window(MAIN).input.focused(), None);
}

#[derive(Clone, Debug, PartialEq)]
enum DragMessage {
    Drag(Drag),
    Click,
    Indent,
}

/// A draggable stack that a message moves, a draggable stack partly scrolled out of view, and a
/// stack that clicks and drags.
struct Dragger {
    indent: bool,
    drags: Vec<Drag>,
    clicks: usize,
}

impl Component for Dragger {
    type Message = DragMessage;

    fn update(&mut self, message: DragMessage, _: &mut Context<Self>) {
        match message {
            DragMessage::Drag(drag) => self.drags.push(drag),
            DragMessage::Click => self.clicks += 1,
            DragMessage::Indent => self.indent = !self.indent,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let moving = row()
            .align(Align::Start)
            .child(row().width(Length::Fixed(if self.indent { 60.0 } else { 10.0 })))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(20.0))
                    .on_drag(cx.callback(DragMessage::Drag)),
            );
        let clipped = column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(30.0)))
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .on_drag(cx.callback(DragMessage::Drag)),
            );
        let clickable = row()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(20.0))
            .on_drag(cx.callback(DragMessage::Drag))
            .on_click(cx.message(DragMessage::Click));
        column()
            .align(Align::Start)
            .child(moving)
            .child(scroll_view(clipped).height(Length::Fixed(40.0)))
            .child(clickable)
            .into()
    }
}

#[test]
fn drags_report_positions_relative_to_the_presented_stack() {
    let mut ui = dragger();
    let id = ui.root(MAIN).children[0].children[1].id;
    let positions = |ui: &mut Ui<Dragger>| -> Vec<(DragPhase, f32, f32)> {
        std::mem::take(&mut ui.component_mut().drags)
            .into_iter()
            .map(|drag| (drag.phase, drag.x, drag.fraction_x()))
            .collect()
    };

    send(&mut ui, down(Vector2::new(35.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Start, 25.0, 0.25)]);
    // The drag follows the pointer past the stack and keeps it pressed.
    send(&mut ui, Event::PointerMove(Vector2::new(160.0, 50.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Move, 150.0, 1.0)]);
    assert!(ui.window(MAIN).input.is_pressed(id));
    send(&mut ui, Event::PointerMove(Vector2::new(0.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::Move, -10.0, 0.0)]);

    // Positions use the stack's place in the last presented frame.
    ui.queue(DragMessage::Indent);
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::PointerUp(Vector2::new(80.0, 10.0)));
    assert_eq!(positions(&mut ui), [(DragPhase::End, 20.0, 0.2)]);
    assert!(!ui.window(MAIN).input.is_pressed(id));
    assert_eq!(ui.component().clicks, 0);

    send(&mut ui, down(Vector2::new(90.0, 10.0)));
    ui.queue(DragMessage::Indent);
    ui.update();
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 10.0)));
    send(&mut ui, Event::PointerCancel);
    let phases: Vec<_> = positions(&mut ui)
        .into_iter()
        .map(|(phase, x, _)| (phase, x))
        .collect();
    assert_eq!(
        phases,
        [
            (DragPhase::Start, 30.0),
            (DragPhase::Move, 40.0),
            (DragPhase::Cancel, 40.0)
        ]
    );
    send(&mut ui, Event::PointerUp(Vector2::new(100.0, 10.0)));
    assert!(positions(&mut ui).is_empty());

    // Pressing focuses the stack.
    assert_eq!(ui.window(MAIN).input.focused(), Some(id));

    // A drag-only stack drags, and positions span its whole frame rather than the visible part.
    send(&mut ui, down(Vector2::new(20.0, 55.0)));
    let drags = std::mem::take(&mut ui.component_mut().drags);
    assert_eq!(drags.len(), 1);
    assert_eq!((drags[0].phase, drags[0].y), (DragPhase::Start, 5.0));
    assert_eq!((drags[0].height, drags[0].fraction_y()), (40.0, 0.125));
    send(&mut ui, Event::PointerUp(Vector2::new(20.0, 55.0)));
}

fn dragger() -> Ui<Dragger> {
    let mut ui = new_ui(Dragger {
        indent: false,
        drags: Vec::new(),
        clicks: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

fn drag_phases(ui: &mut Ui<Dragger>) -> Vec<(DragPhase, f32, f32)> {
    std::mem::take(&mut ui.component_mut().drags)
        .into_iter()
        .map(|drag| (drag.phase, drag.dx, drag.dy))
        .collect()
}

#[test]
fn a_clickable_stack_clicks_until_the_pointer_leaves_the_drag_distance() {
    let mut ui = dragger();
    let id = ui.root(MAIN).children[2].id;

    // Within the drag distance of the press, on both axes, the press is a click.
    send(&mut ui, down(Vector2::new(50.0, 70.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(54.0, 66.0)));
    assert!(drag_phases(&mut ui).is_empty());
    assert!(ui.window(MAIN).input.is_pressed(id));
    send(&mut ui, Event::PointerUp(Vector2::new(54.0, 66.0)));
    assert!(drag_phases(&mut ui).is_empty());
    assert_eq!(ui.component().clicks, 1);
    assert_eq!(ui.window(MAIN).input.focused(), Some(id));

    // Like a button, a press that has not dragged shows pressed only over the stack, and
    // clicks only when released there.
    send(&mut ui, down(Vector2::new(50.0, 78.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 81.0)));
    assert!(!ui.window(MAIN).input.is_pressed(id));
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 79.0)));
    assert!(ui.window(MAIN).input.is_pressed(id));
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 81.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(50.0, 81.0)));
    assert!(drag_phases(&mut ui).is_empty());
    assert_eq!(ui.component().clicks, 1);

    // Leaving it starts the drag there, and the release ends it without a click.
    send(&mut ui, down(Vector2::new(50.0, 70.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 74.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 75.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(60.0, 80.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(50.0, 70.0)));
    assert_eq!(
        drag_phases(&mut ui),
        [
            (DragPhase::Start, 0.0, 5.0),
            (DragPhase::Move, 10.0, 10.0),
            (DragPhase::End, 0.0, 0.0)
        ]
    );
    assert_eq!(ui.component().clicks, 1);

    // The distance is the system's, which comes with the press.
    send(
        &mut ui,
        Event::PointerDown {
            point: Vector2::new(50.0, 70.0),
            clicks: 1,
            shift: false,
            drag_distance: Vector2::new(10.0, 2.0),
        },
    );
    send(&mut ui, Event::PointerMove(Vector2::new(60.0, 70.0)));
    assert!(drag_phases(&mut ui).is_empty());
    send(&mut ui, Event::PointerMove(Vector2::new(60.0, 73.0)));
    assert_eq!(drag_phases(&mut ui), [(DragPhase::Start, 10.0, 3.0)]);
    send(&mut ui, Event::PointerUp(Vector2::new(60.0, 73.0)));
    drag_phases(&mut ui);

    // A press that the system cancels before it drags reports nothing.
    send(&mut ui, down(Vector2::new(50.0, 70.0)));
    send(&mut ui, Event::PointerCancel);
    send(&mut ui, Event::PointerUp(Vector2::new(50.0, 70.0)));
    assert!(drag_phases(&mut ui).is_empty());
    assert_eq!(ui.component().clicks, 1);

    // The keyboard clicks.
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(ui.component().clicks, 2);
}

#[test]
fn escape_cancels_a_drag() {
    let mut ui = dragger();
    send(&mut ui, down(Vector2::new(20.0, 10.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(40.0, 10.0)));
    key(&mut ui, VirtualKey::Escape, false);
    send(&mut ui, Event::PointerMove(Vector2::new(60.0, 10.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(60.0, 10.0)));
    assert_eq!(
        drag_phases(&mut ui),
        [
            (DragPhase::Start, 0.0, 0.0),
            (DragPhase::Move, 20.0, 0.0),
            (DragPhase::Cancel, 20.0, 0.0)
        ]
    );
    let id = ui.root(MAIN).children[0].children[1].id;
    assert!(!ui.window(MAIN).input.is_pressed(id));

    // A press that has not started dragging ends without a click.
    send(&mut ui, down(Vector2::new(50.0, 70.0)));
    key(&mut ui, VirtualKey::Escape, false);
    send(&mut ui, Event::PointerMove(Vector2::new(80.0, 70.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(50.0, 70.0)));
    assert!(drag_phases(&mut ui).is_empty());
    assert_eq!(ui.component().clicks, 0);
}

/// A window root in a fit group around ungrouped content.
struct FitRoot {
    drags: Vec<Drag>,
}

impl Component for FitRoot {
    type Message = Drag;

    fn update(&mut self, drag: Drag, _: &mut Context<Self>) {
        self.drags.push(drag);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        row()
            .width(Length::Fixed(300.0))
            .height(Length::Fixed(40.0))
            .fit_group(0)
            .on_drag(cx.callback(|drag| drag))
            .child(row().width(Length::Fixed(120.0)))
            .into()
    }
}

#[test]
fn a_grouped_window_root_fits_to_its_content() {
    let mut ui = new_ui(FitRoot { drags: Vec::new() });
    ui.resize(MAIN, Vector2::new(400.0, 100.0));
    present(&mut ui);
    send(&mut ui, down(Vector2::new(10.0, 10.0)));
    let fits: Vec<_> = ui.component().drags.iter().map(|drag| drag.fit).collect();
    assert_eq!(fits, [Some(120.0)]);
    send(&mut ui, Event::PointerUp(Vector2::new(10.0, 10.0)));
}

/// Buttons with tooltips: two side by side, one disabled, a group with its own tooltip around a
/// button with a tooltip and one without, and a button whose label has the tooltip.
struct Tips {
    clicks: usize,
}

impl Component for Tips {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {
        self.clicks += 1;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Alpha").tooltip("First"))
            .child(button("Bravo").tooltip("Second"))
            .child(button("Off").tooltip("Never").enabled(false))
            .child(
                row()
                    .padding(10.0)
                    .tooltip("Group")
                    .child(button("Inner").tooltip("Inner"))
                    .child(button("Plain").on_click(cx.message(()))),
            )
            .child(
                row()
                    .padding(6.0)
                    .on_click(cx.message(()))
                    .child(label("Labeled").tooltip("Label")),
            )
            .into()
    }
}

#[test]
fn tooltips_show_after_the_pointer_rests() {
    let mut ui = new_ui(Tips { clicks: 0 });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(base());
    present(&mut ui);
    let center = |ui: &Ui<Tips>, path: &[usize]| {
        let node = path
            .iter()
            .fold(ui.root(MAIN), |node, &i| &node.children[i]);
        let b = node.bounds;
        Vector2::new((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0)
    };
    let shown = |ui: &Ui<Tips>| ui.shown_tooltip(MAIN).map(|(text, _)| text);
    let mut now = 0;
    let mut wait = |ui: &mut Ui<Tips>, ms: u64| {
        now += ms;
        ui.tick(at(now));
        present(ui);
    };

    // The delay starts at the first tick after the pointer arrives.
    let alpha = center(&ui, &[0]);
    send(&mut ui, Event::PointerMove(alpha));
    wait(&mut ui, 0);
    assert_eq!(ui.deadline(), Some(at(400)));
    wait(&mut ui, 399);
    assert_eq!(shown(&ui), None);
    wait(&mut ui, 1);
    let (text, bounds) = ui.shown_tooltip(MAIN).unwrap();
    assert_eq!(text, "First");
    let anchor = ui.root(MAIN).children[0].bounds;
    assert_eq!(bounds.top, anchor.bottom + theme::POPUP_GAP);
    assert_eq!(bounds.left, anchor.left);
    let inside = ((bounds.left + 4.0) as u32, (bounds.top + 4.0) as u32);
    assert_eq!(colors(&mut ui, [inside]), [[0xF9, 0xF9, 0xF9]]);

    // Moving straight to another element shows its tooltip at once; leaving hides it.
    let bravo = center(&ui, &[1]);
    send(&mut ui, Event::PointerMove(bravo));
    wait(&mut ui, 0);
    assert_eq!(shown(&ui).as_deref(), Some("Second"));
    send(&mut ui, Event::PointerLeave);
    wait(&mut ui, 0);
    assert_eq!(shown(&ui), None);
    assert_ne!(colors(&mut ui, [inside]), [[0xF9, 0xF9, 0xF9]]);

    // Pressing, typing, scrolling, or losing focus hides a tooltip until the pointer leaves.
    let hides = [
        down(alpha),
        Event::KeyDown {
            key: VirtualKey::Other,
            shift: false,
            ctrl: false,
            alt: false,
        },
        Event::Wheel {
            point: alpha,
            amount: WheelAmount::Lines(-1.0),
            notches: 0.0,
            axis: Axis::Vertical,
            ctrl: false,
        },
        Event::FocusOut,
    ];
    for event in hides {
        send(&mut ui, Event::PointerMove(alpha));
        wait(&mut ui, 0);
        wait(&mut ui, 400);
        assert_eq!(shown(&ui).as_deref(), Some("First"));
        send(&mut ui, event);
        send(&mut ui, Event::PointerUp(alpha));
        send(
            &mut ui,
            Event::PointerMove(Vector2::new(alpha.x + 1.0, alpha.y)),
        );
        wait(&mut ui, 0);
        wait(&mut ui, 1000);
        assert_eq!(shown(&ui), None);
        send(&mut ui, Event::PointerLeave);
    }

    // Disabled elements show none; the innermost tooltip wins, and a tooltip doesn't stop the
    // pointer reaching what is inside.
    for (path, expected) in [
        (&[2][..], None),
        (&[3, 0], Some("Inner")),
        (&[3, 1], Some("Group")),
        (&[4, 0], Some("Label")),
    ] {
        send(&mut ui, Event::PointerLeave);
        let point = center(&ui, path);
        send(&mut ui, Event::PointerMove(point));
        wait(&mut ui, 0);
        wait(&mut ui, 400);
        assert_eq!(shown(&ui).as_deref(), expected);
    }
    assert_eq!(
        ui.window(MAIN).input.hovered,
        Some(ui.root(MAIN).children[4].id)
    );
    let labeled = center(&ui, &[4, 0]);
    click_at(&mut ui, labeled);
    let plain = center(&ui, &[3, 1]);
    click_at(&mut ui, plain);
    assert_eq!(ui.component().clicks, 2);

    // No tooltip shows while a press is held.
    send(&mut ui, down(plain));
    let inner = center(&ui, &[3, 0]);
    send(&mut ui, Event::PointerMove(inner));
    wait(&mut ui, 0);
    wait(&mut ui, 1000);
    assert_eq!(shown(&ui), None);
    send(&mut ui, Event::PointerUp(inner));
    wait(&mut ui, 0);
    wait(&mut ui, 400);
    assert_eq!(shown(&ui).as_deref(), Some("Inner"));
}
