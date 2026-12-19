use super::*;

/// The harness does not read pixels.
#[test]
fn state_styles_resolve_from_the_nearest_pressable_stack() {
    let mut ui = fixed(|enabled| {
        column()
            .align(Align::Start)
            .child(
                row()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .padding(5.0)
                    .align(Align::Start)
                    .style(Style::new().fill(Color::rgb(255, 0, 0)))
                    .hover(Style::new().fill(Color::rgb(0, 255, 0)))
                    .pressed(Style::new().fill(Color::rgb(0, 0, 255)))
                    .disabled(Style::new().fill(Color::rgb(40, 40, 40)))
                    .on_click(Callback::new(|()| {}))
                    .enabled(enabled)
                    .child(
                        row()
                            .width(Length::Fixed(20.0))
                            .height(Length::Fixed(20.0))
                            .style(Style::new().fill(Color::rgb(255, 255, 0)))
                            .hover(Style::new().fill(Color::rgb(0, 255, 255))),
                    ),
            )
            .into()
    });
    let points = [(90, 30), (15, 15)];
    let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    let (yellow, cyan) = ([255, 255, 0], [0, 255, 255]);

    assert_eq!(colors(&mut ui, points), [red, yellow]);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 30.0)));
    assert_eq!(colors(&mut ui, points), [green, cyan]);
    // The inner stack has no pressed style, so it shows its resting style.
    send(&mut ui, down(Vector2::new(90.0, 30.0)));
    assert_eq!(colors(&mut ui, points), [blue, yellow]);
    send(&mut ui, Event::PointerUp(Vector2::new(90.0, 30.0)));

    ui.queue(false);
    ui.update();
    assert_eq!(colors(&mut ui, points), [[40, 40, 40], yellow]);
}

/// The harness does not read pixels.
#[test]
fn combo_box_items_show_their_whole_focus_ring() {
    let mut ui = popper(|_| {
        column()
            .align(Align::Start)
            .child(combo_box(["Red", "Green"], Some(0)).width(Length::Fixed(200.0)))
            .into()
    });
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(focused_label(&ui), "Red");

    // The ring's outer stroke is 1-3 outside the item, inside the list's padding.
    let item = ui
        .root(MAIN)
        .find(ui.window(MAIN).input.focused().unwrap())
        .unwrap()
        .bounds;
    let (x, y) = (item.left as u32, item.top as u32);
    let middle = ((item.top + item.bottom) / 2.0) as u32;
    let center = ((item.left + item.right) / 2.0) as u32;
    let [left, top, right] = colors(
        &mut ui,
        [
            (x - 2, middle),
            (center, y - 2),
            (item.right as u32 + 1, middle),
        ],
    );
    assert_eq!([left, top, right], [[0, 0, 0]; 3]);
}

#[derive(Default)]
struct Gauges {
    value: f64,
    log: Vec<f64>,
}

impl Component for Gauges {
    type Message = f64;

    fn update(&mut self, value: f64, _: &mut Context<Self>) {
        self.value = value;
        self.log.push(value);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Before"))
            .child(
                slider(self.value, 0.0..=100.0)
                    .step(5.0)
                    .width(Length::Fixed(220.0))
                    .on_change(cx.callback(|value| value)),
            )
            .child(progress_bar(0.25).width(Length::Fixed(200.0)))
            .child(progress_bar(1.5).width(Length::Fixed(200.0)))
            .into()
    }
}

/// The harness does not expose a progress bar's fill or a slider's thumb, and drags only between
/// elements, without a cancel.
#[test]
fn progress_fills_and_slider_drags() {
    let mut ui = new_ui(Gauges {
        value: 50.0,
        ..Gauges::default()
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let values = |ui: &mut Ui<Gauges>| std::mem::take(&mut ui.component_mut().log);

    // Progress bars fill the clamped fraction of their width.
    let width =
        |ui: &Ui<Gauges>, index: usize| ui.root(MAIN).children[index].children[0].bounds.width();
    assert_eq!(width(&ui, 2), 50.0);
    assert_eq!(width(&ui, 3), 200.0);

    // The thumb center travels the track less the thumb, and drags snap to steps, reporting
    // only changes. A cancelled drag reports nothing.
    let bounds = ui.root(MAIN).children[1].bounds;
    let y = (bounds.top + bounds.bottom) / 2.0;
    let at = |x: f32| Vector2::new(bounds.left + x, y);
    let thumb = |ui: &Ui<Gauges>| ui.root(MAIN).children[1].children[1].bounds.left - bounds.left;
    assert_eq!(thumb(&ui), 100.0);
    send(&mut ui, down(at(76.0)));
    send(&mut ui, Event::PointerMove(at(95.0)));
    send(&mut ui, Event::PointerMove(at(97.0)));
    present(&mut ui);
    assert_eq!(thumb(&ui), 90.0);
    send(&mut ui, Event::PointerMove(at(400.0)));
    send(&mut ui, Event::PointerMove(at(-50.0)));
    send(&mut ui, Event::PointerUp(at(-50.0)));
    assert_eq!(values(&mut ui), [35.0, 45.0, 100.0, 0.0]);
    send(&mut ui, down(at(110.0)));
    send(&mut ui, Event::PointerCancel);
    assert_eq!(values(&mut ui), [50.0]);
}
/// The harness does not read pixels.
#[test]
fn accent_buttons_fill_with_the_accent_color() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(
                button("OK")
                    .accent()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                button("OK")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                row()
                    .style(Style::new().fill(Color::Accent))
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .into()
    });
    let [accented, plain, reference] = colors(&mut ui, [(8, 20), (8, 60), (8, 100)]);
    assert_eq!(accented, reference);
    assert_ne!(plain, reference);
}

/// The harness does not read pixels or whether the window animates.
#[test]
fn indeterminate_progress_sweeps_while_animation_is_on_and_holds_still_otherwise() {
    // A 200 wide bar at (50, 50) whose 80 wide segment starts off its left edge, crosses it
    // in two seconds, or stands in the middle, from 110 to 190.
    let view = |_| {
        column()
            .align(Align::Start)
            .padding(50.0)
            .child(
                progress_bar(0.5)
                    .indeterminate()
                    .width(Length::Fixed(200.0)),
            )
            .into()
    };
    let start = Instant::now();
    let at = |ui: &mut Ui<Static>, ms| {
        ui.tick(start + Duration::from_millis(ms));
        let [left, middle] = colors(ui, [(60, 52), (150, 52)]);
        middle != left
    };

    let mut ui = fixed(view);
    ui.set_animate(true);
    assert!(!at(&mut ui, 0));
    assert!(ui.animating());
    assert!(at(&mut ui, 1000));
    assert!(!at(&mut ui, 2000));

    let mut ui = fixed(view);
    ui.set_animate(false);
    assert!(at(&mut ui, 0));
    assert!(!ui.animating());
    assert!(at(&mut ui, 2000));
    ui.set_animate(true);
    assert!(ui.needs_frame(MAIN));
    assert!(!at(&mut ui, 2000));
    assert!(ui.animating());
}

/// The harness does not expose live regions.
#[test]
fn info_bars_announce_errors_assertively() {
    let mut ui = fixed(|_| {
        column()
            .child(info_bar(Severity::Error, "Failed", "Try again."))
            .child(info_bar(
                Severity::Success,
                "Saved",
                "All changes are saved.",
            ))
            .into()
    });
    let tree = ui.access(MAIN).unwrap();
    let live: Vec<_> = (tree.nodes.iter())
        .filter(|node| node.role == Some(Role::Status))
        .map(|node| (node.name.as_str(), node.live))
        .collect();
    assert_eq!(
        live,
        [
            ("Failed. Try again.", Some(Politeness::Assertive)),
            ("Saved. All changes are saved.", Some(Politeness::Polite)),
        ]
    );
}

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Check(bool),
    Switch(bool),
    Radio,
}

struct Choices {
    checked: bool,
    on: bool,
    selections: usize,
    enabled: bool,
}

impl Component for Choices {
    type Message = Choice;

    fn update(&mut self, message: Choice, _: &mut Context<Self>) {
        match message {
            Choice::Check(checked) => self.checked = checked,
            Choice::Switch(on) => self.on = on,
            Choice::Radio => self.selections += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(
                check_box(self.checked, "Check")
                    .enabled(self.enabled)
                    .on_change(cx.callback(Choice::Check)),
            )
            .child(
                toggle_switch(self.on, "Switch")
                    .enabled(self.enabled)
                    .on_change(cx.callback(Choice::Switch)),
            )
            .child(
                radio_button(false, "Radio")
                    .enabled(self.enabled)
                    .on_select(cx.message(Choice::Radio)),
            )
            .into()
    }
}

/// Clicks on each control's indicator, 10 DIPs from its left edge, which the Harness cannot aim
/// at: it clicks an element's center, over the label.
fn click_indicators(enabled: bool) -> (bool, bool, usize) {
    let mut ui = new_ui(Choices {
        checked: false,
        on: false,
        selections: 0,
        enabled,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    for index in 0..3 {
        let bounds = ui.root(MAIN).children[index].bounds;
        click_at(
            &mut ui,
            Vector2::new(bounds.left + 10.0, (bounds.top + bounds.bottom) / 2.0),
        );
    }
    let state = ui.component();
    (state.checked, state.on, state.selections)
}

#[test]
fn selection_controls_take_clicks_on_their_indicators() {
    assert_eq!(click_indicators(true), (true, true, 1));
    assert_eq!(click_indicators(false), (false, false, 0));
}

fn chromed(enabled: bool) -> Element {
    column()
        .align(Align::Start)
        .padding(10.0)
        .child(
            text_input("")
                .id("field")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .style(Style::new().fill(Color::rgb(255, 0, 0)))
                .hover(Style::new().fill(Color::rgb(0, 0, 255)))
                .focused(Style::new().fill(Color::rgb(0, 255, 0)))
                .disabled(Style::new().fill(Color::rgb(0, 255, 255)))
                .enabled(enabled),
        )
        .into()
}

#[test]
fn a_bare_text_input_draws_no_chrome_and_has_no_padding() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(text_input("").id("bare"))
            .into()
    });
    present(&mut ui);
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if let (Some("bare"), NodeKind::TextField(field)) = (node.tag, &node.kind) {
            found = Some((node.bounds, field.document().unwrap().lines()[0].height));
        }
    });
    let (bounds, line) = found.unwrap();
    // Desired sizes round up to whole pixels.
    assert_eq!(bounds.height(), line.ceil());
    let y = (line / 2.0) as u32;
    let [inside, outside] = colors(&mut ui, [(100, y), (250, y)]);
    assert_eq!(inside, outside);
}

#[test]
fn text_input_chrome_follows_hover_focus_and_disabled() {
    let (red, blue, green, cyan) = ([255, 0, 0], [0, 0, 255], [0, 255, 0], [0, 255, 255]);
    let point = [(90, 40)];
    let mut ui = fixed(chromed);
    ui.set_animate(false);
    assert_eq!(colors(&mut ui, point), [red]);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 40.0)));
    assert_eq!(colors(&mut ui, point), [blue]);
    click_at(&mut ui, Vector2::new(90.0, 40.0));
    assert_eq!(colors(&mut ui, point), [green]);
    send(&mut ui, Event::PointerLeave);
    assert_eq!(colors(&mut ui, point), [green]);

    let mut ui = fixed(|_| chromed(false));
    ui.set_animate(false);
    send(&mut ui, Event::PointerMove(Vector2::new(90.0, 40.0)));
    assert_eq!(colors(&mut ui, point), [cyan]);
}

#[test]
fn a_text_field_keeps_the_control_height_unless_its_minimum_is_cleared() {
    let mut ui = fixed(|_| {
        column()
            .align(Align::Start)
            .child(text_field("").id("held").height(Length::Fixed(20.0)))
            .child(
                text_field("")
                    .id("short")
                    .height(Length::Fixed(20.0))
                    .min_height(0.0),
            )
            .into()
    });
    present(&mut ui);
    let height = |tag| {
        let mut found = None;
        ui.root(MAIN).visit(&mut |node| {
            if node.tag == Some(tag) {
                found = Some(node.bounds.height());
            }
        });
        found.unwrap()
    };
    assert_eq!(height("held"), Metrics::STANDARD.control_height);
    assert_eq!(height("short"), 20.0);
}

#[test]
fn a_text_input_lays_out_in_its_declared_font() {
    let mut ui = fixed(|mono| {
        let input = text_input("code").multiline();
        if mono { input.font("Consolas") } else { input }.into()
    });
    let family = |ui: &mut Ui<Static>| {
        present(ui);
        let mut family = None;
        ui.root(MAIN).visit(&mut |node| {
            if let NodeKind::TextField(field) = &node.kind {
                family = Some(field.document().unwrap().font().family);
            }
        });
        family.unwrap()
    };
    assert_eq!(family(&mut ui), "Consolas");
    ui.queue(false);
    ui.update();
    assert_eq!(family(&mut ui), Metrics::STANDARD.font_family);
}
