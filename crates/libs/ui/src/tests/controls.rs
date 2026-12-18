use super::*;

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

fn choices(enabled: bool) -> Ui<Choices> {
    let mut ui = new_ui(Choices {
        checked: false,
        on: false,
        selections: 0,
        enabled,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

#[test]
fn selection_controls_report_changes_from_pointer_and_keyboard() {
    let mut ui = choices(true);
    present(&mut ui);
    let centers: Vec<_> = ui
        .root(MAIN)
        .children
        .iter()
        .map(|node| {
            let bounds = node.bounds;
            Vector2::new(bounds.left + 10.0, (bounds.top + bounds.bottom) / 2.0)
        })
        .collect();

    // Clicking the label selects as well as clicking the indicator.
    click_at(&mut ui, centers[0]);
    click_at(&mut ui, centers[1]);
    click_at(&mut ui, centers[2]);
    let state = ui.component();
    assert_eq!((state.checked, state.on, state.selections), (true, true, 1));

    present(&mut ui);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Space, false);
    let state = ui.component();
    assert_eq!(
        (state.checked, state.on, state.selections),
        (false, false, 2)
    );
}

#[test]
fn disabled_selection_controls_ignore_input() {
    let mut ui = choices(false);
    present(&mut ui);
    for index in 0..3 {
        let bounds = ui.root(MAIN).children[index].bounds;
        click_at(&mut ui, Vector2::new(bounds.left + 10.0, bounds.top + 10.0));
    }
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Space, false);
    let state = ui.component();
    assert_eq!(
        (state.checked, state.on, state.selections),
        (false, false, 0)
    );
    assert_eq!(ui.window(MAIN).input.focused(), None);
}

#[test]
fn combo_box_lists_its_items_at_least_as_wide_as_itself() {
    let mut ui = popper(|cx| {
        column()
            .align(Align::Start)
            .child(
                combo_box(["Red", "Green", "Blue"], Some(0))
                    .width(Length::Fixed(200.0))
                    .on_select(cx.callback(|index: usize| 30 + index as u32)),
            )
            .into()
    });
    click_at(&mut ui, Vector2::new(50.0, 16.0));
    present(&mut ui);
    let bounds = content_bounds(&ui);
    assert_eq!(
        (bounds.left, bounds.top, bounds.width()),
        (0.0, 36.0, 200.0)
    );
    assert_eq!(focused_label(&ui), "Red");

    // Items are 32 high with 2 between, after 4 of padding: Blue is at 108-140.
    click_at(&mut ui, Vector2::new(50.0, 120.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [32]);
    assert_eq!(open_popups(&ui), 0);
}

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

#[derive(Clone, Debug, PartialEq)]
enum GaugeMessage {
    Value(f64),
    Select(usize),
    Toggle(bool),
}

#[derive(Default)]
struct Gauges {
    value: f64,
    tab: usize,
    expanded: bool,
    log: Vec<GaugeMessage>,
}

impl Component for Gauges {
    type Message = GaugeMessage;

    fn update(&mut self, message: GaugeMessage, _: &mut Context<Self>) {
        match message {
            GaugeMessage::Value(value) => self.value = value,
            GaugeMessage::Select(tab) => self.tab = tab,
            GaugeMessage::Toggle(expanded) => self.expanded = expanded,
        }
        self.log.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .align(Align::Start)
            .child(button("Before"))
            .child(
                slider(self.value, 0.0..=100.0)
                    .step(5.0)
                    .width(Length::Fixed(220.0))
                    .on_change(cx.callback(GaugeMessage::Value)),
            )
            .child(progress_bar(0.25).width(Length::Fixed(200.0)))
            .child(progress_bar(1.5).width(Length::Fixed(200.0)))
            .child(tabs(["A", "B", "C"], self.tab).on_select(cx.callback(GaugeMessage::Select)))
            .child(
                expander("More", self.expanded, label("Content"))
                    .on_toggle(cx.callback(GaugeMessage::Toggle)),
            )
            .into()
    }
}

#[test]
fn sliders_progress_tabs_and_expanders() {
    let mut ui = new_ui(Gauges {
        value: 50.0,
        tab: 1,
        ..Gauges::default()
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let log = |ui: &mut Ui<Gauges>| std::mem::take(&mut ui.component_mut().log);
    let values = |ui: &mut Ui<Gauges>| -> Vec<f64> {
        log(ui)
            .into_iter()
            .map(|message| match message {
                GaugeMessage::Value(value) => value,
                message => panic!("{message:?}"),
            })
            .collect()
    };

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

    // Keys step, page, and jump to the ends, clamped to the range.
    for key_ in [
        VirtualKey::Right,
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::Left,
        VirtualKey::End,
        VirtualKey::Up,
        VirtualKey::PageDown,
        VirtualKey::PageUp,
        VirtualKey::Home,
        VirtualKey::Left,
    ] {
        key(&mut ui, key_, false);
    }
    assert_eq!(
        values(&mut ui),
        [55.0, 60.0, 55.0, 50.0, 100.0, 90.0, 100.0, 0.0]
    );

    // Tab enters the tabs at the selected one; arrows select, and selection set by the
    // component decides where Tab enters next.
    let tab = |ui: &Ui<Gauges>, index: usize| ui.root(MAIN).children[4].children[index].id;
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(tab(&ui, 1)));
    key(&mut ui, VirtualKey::Right, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Select(2)]);
    key(&mut ui, VirtualKey::Tab, true);
    ui.queue(GaugeMessage::Select(0));
    ui.update();
    log(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.window(MAIN).input.focused(), Some(tab(&ui, 0)));

    // The expander header toggles its content.
    assert_eq!(ui.root(MAIN).children[5].children.len(), 1);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Space, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Toggle(true)]);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).children[5].children.len(), 2);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(log(&mut ui), [GaugeMessage::Toggle(false)]);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).children[5].children.len(), 1);
}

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
    ui.set_animate(false);

    let tree = ui.access(MAIN).unwrap();
    let bars: Vec<_> = (tree.nodes.iter())
        .filter_map(|node| match node.role {
            Some(Role::ProgressBar(range)) => Some(range),
            _ => None,
        })
        .collect();
    assert_eq!(bars, [None]);
}

#[test]
fn info_bars_are_live_status_messages_with_an_action_and_a_close_button() {
    #[derive(Default)]
    struct Bars {
        log: Vec<&'static str>,
    }

    impl Component for Bars {
        type Message = &'static str;

        fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
            self.log.push(message);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(info_bar(Severity::Error, "Failed", "Try again."))
                .child(
                    info_bar(Severity::Success, "Saved", "All changes are saved.")
                        .action("Open", cx.message("open"))
                        .on_close(cx.message("close")),
                )
                .into()
        }
    }

    let mut ui = new_ui(Bars::default());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let bars: Vec<_> = (tree.nodes.iter())
        .filter(|node| node.role == Some(Role::Status))
        .collect();
    let [error, success] = bars[..] else { panic!() };
    assert_eq!(error.name, "Failed. Try again.");
    assert_eq!(error.live, Some(Politeness::Assertive));
    assert_eq!(success.live, Some(Politeness::Polite));
    let buttons = |bar: &AccessNode| -> Vec<String> {
        (bar.children.iter())
            .map(|&child| &tree.nodes[child])
            .filter(|node| node.role == Some(Role::Button))
            .map(|node| node.name.clone())
            .collect()
    };
    assert!(buttons(error).is_empty());
    assert_eq!(buttons(success), ["Open", "Close"]);

    let center = |name: &str| {
        let node = tree.nodes.iter().find(|node| node.name == name).unwrap();
        let bounds = node.bounds;
        Vector2::new(
            (bounds.left + bounds.right) / 2.0,
            (bounds.top + bounds.bottom) / 2.0,
        )
    };
    let (open, close) = (center("Open"), center("Close"));
    click_at(&mut ui, open);
    click_at(&mut ui, close);
    ui.update();
    assert_eq!(ui.component().log, ["open", "close"]);
}

#[test]
fn split_buttons_run_their_primary_part_and_open_their_menu_from_the_chevron() {
    #[derive(Default)]
    struct Split {
        log: Vec<String>,
    }

    impl Component for Split {
        type Message = String;

        fn update(&mut self, message: String, _: &mut Context<Self>) {
            self.log.push(message);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    split_button(
                        "Save",
                        [menu_item("Save as").on_click(cx.message("as".into()))],
                    )
                    .on_click(cx.message("save".into())),
                )
                .child(
                    toggle_split_button(true, "Notify", [menu_item("Mute")])
                        .on_change(cx.callback(|on: bool| format!("notify {on}"))),
                )
                .into()
        }
    }

    let mut ui = new_ui(Split::default());
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let parts = |name: &str| -> Vec<(Option<Role>, String)> {
        let group = (tree.nodes.iter())
            .find(|node| node.role == Some(Role::Group) && node.name == name)
            .unwrap();
        (group.children.iter())
            .map(|&child| &tree.nodes[child])
            .map(|node| (node.role, node.name.clone()))
            .collect()
    };
    let chevron = (Some(Role::Button), "More options".to_string());
    assert_eq!(
        parts("Save"),
        [(Some(Role::Button), "Save".to_string()), chevron.clone()]
    );
    assert_eq!(
        parts("Notify"),
        [(Some(Role::Switch(true)), "Notify".to_string()), chevron]
    );

    let center = |node: &AccessNode| {
        let bounds = node.bounds;
        Vector2::new(
            (bounds.left + bounds.right) / 2.0,
            (bounds.top + bounds.bottom) / 2.0,
        )
    };
    let named = |name: &str| {
        (tree.nodes.iter())
            .find(|node| node.name == name && node.role != Some(Role::Group))
            .map(center)
            .unwrap()
    };
    let (save, notify) = (named("Save"), named("Notify"));
    let first_chevron = (tree.nodes.iter())
        .find(|node| node.name == "More options")
        .map(center)
        .unwrap();
    click_at(&mut ui, save);
    click_at(&mut ui, notify);
    click_at(&mut ui, first_chevron);
    ui.update();
    present(&mut ui);
    let tree = ui.access(MAIN).unwrap();
    let item = (tree.nodes.iter())
        .find(|node| node.name == "Save as")
        .map(center)
        .unwrap();
    click_at(&mut ui, item);
    ui.update();
    assert_eq!(ui.component().log, ["save", "notify false", "as"]);
}

#[test]
fn wrap_panels_start_a_line_when_the_next_child_does_not_fit() {
    fn chips(spacing: f32) -> Element {
        column()
            .padding(0.0)
            .child(
                wrap_panel(spacing)
                    .width(Length::Fixed(250.0))
                    .children(["a", "b", "c"].map(|name| {
                        button(name)
                            .width(Length::Fixed(100.0))
                            .height(Length::Fixed(40.0))
                    })),
            )
            .into()
    }
    let corners = |view: fn(bool) -> Element| {
        let mut ui = fixed(view);
        let tree = ui.access(MAIN).unwrap();
        (tree.nodes.iter())
            .filter(|node| node.role == Some(Role::Button))
            .map(|node| (node.bounds.left, node.bounds.top))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        corners(|_| chips(10.0)),
        [(0.0, 0.0), (110.0, 0.0), (0.0, 50.0)]
    );
    assert_eq!(
        corners(|_| chips(f32::NAN)),
        [(0.0, 0.0), (100.0, 0.0), (0.0, 40.0)]
    );
}
