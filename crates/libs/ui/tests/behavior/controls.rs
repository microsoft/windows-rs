use super::*;

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Check(bool),
    Switch(bool),
    Radio,
}

/// A check box, a toggle switch, and a radio button, enabled or not.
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

fn choices(enabled: bool) -> Harness<Choices> {
    Harness::new(Choices {
        checked: false,
        on: false,
        selections: 0,
        enabled,
    })
    .size(300.0, 300.0)
}

fn state(harness: &Harness<Choices>) -> (bool, bool, usize) {
    let state = harness.component();
    (state.checked, state.on, state.selections)
}

#[test]
fn selection_controls_report_changes_from_pointer_and_keyboard() {
    let mut harness = choices(true);
    // The center of each control is over its label, so clicking the label selects.
    for name in ["Check", "Switch", "Radio"] {
        harness.click(Query::name(name));
    }
    assert_eq!(state(&harness), (true, true, 1));

    for _ in 0..3 {
        harness.key(Shortcut::new(VirtualKey::Tab).shift());
        harness.key(VirtualKey::Space);
    }
    assert_eq!(state(&harness), (false, false, 2));
}

#[test]
fn disabled_selection_controls_ignore_input() {
    let mut harness = choices(false);
    assert!(harness.focused().is_none());
    for name in ["Check", "Switch", "Radio"] {
        harness.click_over(Query::name(name));
    }
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Space);
    assert_eq!(state(&harness), (false, false, 0));
    assert!(harness.focused().is_none());
}

#[test]
fn combo_box_lists_its_items_at_least_as_wide_as_itself() {
    let mut harness = app(|cx| {
        column()
            .align(Align::Start)
            .child(
                combo_box(["Red", "Green", "Blue"], Some(0))
                    .width(Length::Fixed(200.0))
                    .on_select(cx.callback(|index: usize| 30 + index as u32)),
            )
            .into()
    });
    harness.click(Query::role(Role::ComboBox));
    assert_eq!(
        harness.find(Query::role(Role::ComboBox)).expanded(),
        Some(true)
    );
    // The list has 4 of padding around its items.
    let red = harness.find(
        Query::role(Role::ListItem)
            .and(Query::selected(true))
            .and(Query::name("Red")),
    );
    let red = red.bounds();
    assert_eq!((red.left, red.top, red.right), (4.0, 40.0, 196.0));
    assert_eq!(focused(&harness), "Red");

    // Items are 32 high with 2 between.
    let blue = harness.find(
        Query::role(Role::ListItem)
            .and(Query::selected(false))
            .and(Query::name("Blue")),
    );
    assert_eq!((blue.bounds().top, blue.bounds().bottom), (108.0, 140.0));
    harness.click(&blue);
    assert_eq!(harness.component().clicks, [32]);
    assert_eq!(
        harness.find(Query::role(Role::ComboBox)).expanded(),
        Some(false)
    );
    assert!(harness.try_find(Query::name("Blue")).is_none());
}

#[derive(Clone, Debug, PartialEq)]
enum GaugeMessage {
    Value(f64),
    Select(usize),
    Toggle(bool),
}

/// A button, a slider, two progress bars, tabs, and an expander.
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
fn sliders_step_by_keys_and_tabs_and_expanders_follow_their_state() {
    let mut harness = Harness::new(Gauges {
        value: 50.0,
        tab: 1,
        ..Gauges::default()
    })
    .size(300.0, 300.0);
    let log = |harness: &Harness<Gauges>| harness.component().log.clone();
    let mut seen = 0;
    let mut take = |harness: &Harness<Gauges>| {
        let log = log(harness);
        let new = log[seen..].to_vec();
        seen = log.len();
        new
    };

    // Keys step, page, and jump to the ends, clamped to the range.
    assert_eq!(focused(&harness), "Before");
    harness.key(VirtualKey::Tab);
    let slider = harness.focused().unwrap().role();
    assert!(matches!(slider, Some(Role::Slider)), "{slider:?}");
    for key in [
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
        harness.key(key);
    }
    let values = [55.0, 60.0, 55.0, 50.0, 100.0, 90.0, 100.0, 0.0];
    assert_eq!(take(&harness), values.map(GaugeMessage::Value));

    // Tab enters the tabs at the selected one; arrows select, and selection set by the
    // component decides where Tab enters next.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "B");
    harness.key(VirtualKey::Right);
    assert_eq!(take(&harness), [GaugeMessage::Select(2)]);
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    harness.send(GaugeMessage::Select(0));
    take(&harness);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "A");

    // The expander header toggles its content.
    assert!(harness.try_find(Query::name("Content")).is_none());
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "More");
    harness.key(VirtualKey::Space);
    assert_eq!(take(&harness), [GaugeMessage::Toggle(true)]);
    assert!(harness.try_find(Query::name("Content")).is_some());
    harness.key(VirtualKey::Enter);
    assert_eq!(take(&harness), [GaugeMessage::Toggle(false)]);
    assert!(harness.try_find(Query::name("Content")).is_none());
}

#[test]
fn indeterminate_progress_has_no_value() {
    let harness = app(|_| {
        progress_bar(0.5)
            .indeterminate()
            .width(Length::Fixed(200.0))
            .into()
    });
    let bars = harness.find_all(&Query::matching("a progress bar", |element| {
        matches!(element.role(), Some(Role::ProgressBar))
    }));
    // An indeterminate bar has no value.
    let ranges: Vec<_> = bars.iter().map(Found::range).collect();
    assert_eq!(ranges, [None]);
}

#[test]
fn info_bars_are_status_messages_with_an_action_and_a_close_button() {
    let mut harness = app(|cx| {
        column()
            .child(info_bar(Severity::Error, "Failed", "Try again."))
            .child(
                info_bar(Severity::Success, "Saved", "All changes are saved.")
                    .action("Open", cx.message(1))
                    .on_close(cx.message(2)),
            )
            .into()
    });
    let bars = harness.find_all(&Query::role(Role::Status));
    let names: Vec<_> = bars.iter().map(Found::name).collect();
    assert_eq!(
        names,
        ["Failed. Try again.", "Saved. All changes are saved."]
    );
    let buttons = |bar: &Found| -> Vec<String> {
        harness
            .find_all(&Query::role(Role::Button).inside(bar))
            .iter()
            .map(|button| button.name().to_string())
            .collect()
    };
    assert!(buttons(&bars[0]).is_empty());
    assert_eq!(buttons(&bars[1]), ["Open", "Close"]);

    harness.click(Query::name("Open"));
    harness.click(Query::name("Close"));
    assert_eq!(harness.component().clicks, [1, 2]);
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

    let mut harness = Harness::new(Split::default()).size(300.0, 300.0);
    let group = |name: &str| Query::role(Role::Group).and(Query::name(name));
    let parts = |harness: &Harness<Split>, name: &str| -> Vec<(Option<Role>, String)> {
        let all = Query::matching("any element", |_| true);
        harness
            .find_all(&all.inside(group(name)))
            .iter()
            .map(|part| (part.role(), part.name().to_string()))
            .collect()
    };
    let chevron = (Some(Role::Button), "More options".to_string());
    assert_eq!(
        parts(&harness, "Save"),
        [(Some(Role::Button), "Save".to_string()), chevron.clone()]
    );
    assert_eq!(
        parts(&harness, "Notify"),
        [(Some(Role::Switch), "Notify".to_string()), chevron]
    );

    harness.click(Query::role(Role::Button).and(Query::name("Save")));
    harness.click(Query::role(Role::Switch).and(Query::toggled(Toggle::On)));
    harness.click(Query::name("More options").inside(group("Save")));
    harness.click(Query::name("Save as"));
    assert_eq!(harness.component().log, ["save", "notify false", "as"]);
}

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

#[test]
fn wrap_panels_start_a_line_when_the_next_child_does_not_fit() {
    let corners = |view: fn(&mut ViewContext<App>) -> Element| {
        app(view)
            .find_all(&Query::role(Role::Button))
            .iter()
            .map(|button| (button.bounds().left, button.bounds().top))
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
