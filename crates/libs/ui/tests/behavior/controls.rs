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
fn winui_selector_bar_stops_at_the_ends_and_ctrl_moves_only_focus() {
    let mut ui = app(|cx| {
        let names = ["First", "Middle", "Last"].map(String::from);
        tabs(&names, 0)
            .on_select(cx.callback(|index| index as u32))
            .into()
    });
    for key in [VirtualKey::Left, VirtualKey::Down, VirtualKey::Up] {
        ui.key(key);
        assert_eq!(focused(&ui), "First");
    }
    ui.key(Shortcut::new(VirtualKey::Right).ctrl());
    assert_eq!(focused(&ui), "Middle");
    assert!(ui.component().clicks.is_empty());
    ui.key(VirtualKey::Space);
    ui.key(VirtualKey::End);
    ui.key(VirtualKey::Right);
    assert_eq!(focused(&ui), "Last");
    ui.key(Shortcut::new(VirtualKey::Home).ctrl());
    assert_eq!(focused(&ui), "First");
    assert_eq!(ui.component().clicks, [1, 2]);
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
fn split_buttons_are_one_element_that_runs_its_action_or_opens_its_menu() {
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
                .align(Align::Start)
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
    let split = |name: &str| Query::role(Role::SplitButton).and(Query::name(name));
    let all = Query::matching("any element", |_| true);

    // As in WinUI, each is one element and one Tab stop, expandable, with nothing inside it.
    for name in ["Save", "Notify"] {
        let found = harness.find(split(name));
        assert!(found.is_focusable());
        assert_eq!(found.expanded(), Some(false));
        assert!(
            harness
                .find_all(&all.clone().inside(split(name)))
                .is_empty()
        );
    }
    assert_eq!(harness.find(split("Notify")).toggled(), Some(Toggle::On));
    harness.focus(split("Save"));
    harness.key(VirtualKey::Tab);
    assert!(harness.find(split("Notify")).is_focused());

    // Space and Enter run the primary action, and so do clicks on the primary part.
    harness.focus(split("Save"));
    harness.key(VirtualKey::Space);
    harness.key(VirtualKey::Enter);
    let bounds = harness.find(split("Save")).bounds();
    let middle = (bounds.top + bounds.bottom) / 2.0;
    click_at(&mut harness, Vector2::new(bounds.left + 10.0, middle));
    harness.focus(split("Notify"));
    harness.key(VirtualKey::Space);
    assert_eq!(
        harness.component().log,
        ["save", "save", "save", "notify false"]
    );
    assert_eq!(harness.find(split("Save")).expanded(), Some(false));

    // F4 and Alt+Down open the menu with focus on its first item, and Escape returns focus.
    for open in [
        |harness: &mut Harness<Split>| harness.key(VirtualKey::Function(4)),
        |harness: &mut Harness<Split>| harness.alt_key(VirtualKey::Down),
    ] {
        harness.focus(split("Save"));
        open(&mut harness);
        assert_eq!(harness.find(split("Save")).expanded(), Some(true));
        assert!(harness.find(Query::name("Save as")).is_focused());
        harness.key(VirtualKey::Escape);
        assert_eq!(harness.find(split("Save")).expanded(), Some(false));
        assert!(harness.find(split("Save")).is_focused());
    }

    // Assistive technology expands it without running the primary action.
    harness.expand(split("Save"), true);
    assert_eq!(harness.find(split("Save")).expanded(), Some(true));
    harness.expand(split("Save"), false);
    assert_eq!(harness.find(split("Save")).expanded(), Some(false));

    // The chevron opens the menu.
    click_at(&mut harness, Vector2::new(bounds.right - 5.0, middle));
    harness.click(Query::name("Save as"));
    assert_eq!(
        harness.component().log,
        ["save", "save", "save", "notify false", "as"]
    );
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

/// Presses and releases the primary button at a point.
fn click_at<C: Component>(harness: &mut Harness<C>, point: Vector2) {
    harness.pointer(Pointer::Down(point, 1));
    harness.pointer(Pointer::Up(point));
}

#[test]
fn state_styles_resolve_from_the_nearest_pressable_stack() {
    let mut harness = flag(|enabled| {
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
    let colors = |harness: &Harness<Flag>| {
        let screenshot = harness.screenshot();
        [screenshot.pixel(90, 30), screenshot.pixel(15, 15)]
    };
    let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    let (yellow, cyan) = ([255, 255, 0], [0, 255, 255]);
    let point = Vector2::new(90.0, 30.0);

    assert_eq!(colors(&harness), [red, yellow]);
    harness.pointer(Pointer::Move(point));
    assert_eq!(colors(&harness), [green, cyan]);
    // The inner stack has no pressed style, so it shows its resting style.
    harness.pointer(Pointer::Down(point, 1));
    assert_eq!(colors(&harness), [blue, yellow]);
    harness.pointer(Pointer::Up(point));

    harness.send(false);
    assert_eq!(colors(&harness), [[40, 40, 40], yellow]);
}

#[test]
fn combo_box_items_show_their_whole_focus_ring() {
    let mut harness = flag(|_| {
        column()
            .align(Align::Start)
            .child(combo_box(["Red", "Green"], Some(0)).width(Length::Fixed(200.0)))
            .into()
    });
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(focused(&harness), "Red");

    // The ring's outer stroke is 1-3 outside the item, inside the list's padding.
    let item = harness.focused().unwrap().bounds();
    let (x, y) = (item.left as u32, item.top as u32);
    let middle = ((item.top + item.bottom) / 2.0) as u32;
    let center = ((item.left + item.right) / 2.0) as u32;
    let screenshot = harness.screenshot();
    let ring = [
        screenshot.pixel(x - 2, middle),
        screenshot.pixel(center, y - 2),
        screenshot.pixel(item.right as u32 + 1, middle),
    ];
    assert_eq!(ring, [[0, 0, 0]; 3]);
}

#[test]
fn accent_buttons_fill_with_the_accent_color() {
    let harness = flag(|_| {
        column()
            .align(Align::Start)
            .child(
                button("OK")
                    .id("accented")
                    .accent()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(
                button("OK")
                    .id("plain")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            )
            .child(sized("reference", 100.0, 40.0).style(Style::new().fill(Color::Accent)))
            .into()
    });
    let screenshot = harness.screenshot();
    let [accented, plain, reference] = [20, 60, 100].map(|y| screenshot.pixel(8, y));
    assert_eq!(accented, reference);
    assert_ne!(plain, reference);
    // The pixels are inside the buttons and the reference.
    for (id, y) in [("accented", 20.0), ("plain", 60.0)] {
        let bounds = harness.find(Query::id(id)).bounds();
        assert!(bounds.top < y && y < bounds.bottom);
    }
}

#[test]
fn selection_controls_take_clicks_on_their_indicators() {
    // Clicks 10 from each control's left edge, on its indicator rather than its label.
    let click_indicators = |enabled| {
        let mut harness = choices(enabled);
        for name in ["Check", "Switch", "Radio"] {
            let bounds = harness.find(Query::name(name)).bounds();
            let point = Vector2::new(bounds.left + 10.0, (bounds.top + bounds.bottom) / 2.0);
            click_at(&mut harness, point);
        }
        state(&harness)
    };
    assert_eq!(click_indicators(true), (true, true, 1));
    assert_eq!(click_indicators(false), (false, false, 0));
}

#[test]
fn a_bare_text_input_draws_no_chrome_and_has_no_padding() {
    let harness = flag(|_| {
        column()
            .align(Align::Start)
            .child(text_input("").id("bare"))
            .child(label("Line").name("line"))
            .into()
    });
    // A bare input is one line of text high, as a label in the same font is.
    let bounds = harness.find(Query::id("bare")).bounds();
    assert_eq!(
        bounds.height(),
        harness.find(Query::name("line")).bounds().height()
    );
    let y = (bounds.height() / 2.0) as u32;
    let screenshot = harness.screenshot();
    assert_eq!(screenshot.pixel(100, y), screenshot.pixel(250, y));
}

#[test]
fn scrolling_a_single_line_keeps_text_and_selection_out_of_the_padding() {
    // WinUI TextBox clips the scrolling text to the presenter inside its horizontal padding.
    let mut ui =
        flag(|_| text_input("W".repeat(80)).padding_xy(28.0, 0.0).into()).size(200.0, 40.0);
    for (key, caret) in [
        (Shortcut::new(VirtualKey::End), Some(171)),
        (Shortcut::new(VirtualKey::Home), Some(28)),
        (Shortcut::new(VirtualKey::Letter(b'A')).ctrl(), None),
    ] {
        ui.key(key);
        let image = ui.screenshot();
        let background = image.pixel(0, 0);
        for y in 0..40 {
            for x in (0..28).chain(172..200) {
                assert_eq!(image.pixel(x, y), background, "{key:?} at {x},{y}");
            }
        }
        if let Some(x) = caret {
            assert!((17..23).all(|y| image.pixel(x, y) != background), "{key:?}");
        }
    }
}

/// A styled input after a button, which takes focus when the window does.
fn chromed(enabled: bool) -> Element {
    column()
        .align(Align::Start)
        .padding(10.0)
        .child(button("Before"))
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
fn text_input_chrome_follows_hover_focus_and_disabled() {
    let (red, blue, green, cyan) = ([255, 0, 0], [0, 0, 255], [0, 255, 0], [0, 255, 255]);
    // 80 right of and 30 below the input's top left.
    let point = |harness: &Harness<Flag>| {
        let field = harness.find(Query::id("field")).bounds();
        Vector2::new(field.left + 80.0, field.top + 30.0)
    };
    let color = |harness: &Harness<Flag>| {
        let point = point(harness);
        harness.screenshot().pixel(point.x as u32, point.y as u32)
    };
    let mut harness = flag(chromed);
    let point = point(&harness);
    assert_eq!(color(&harness), red);
    harness.pointer(Pointer::Move(point));
    assert_eq!(color(&harness), blue);
    click_at(&mut harness, point);
    assert_eq!(color(&harness), green);
    harness.pointer(Pointer::Leave);
    assert_eq!(color(&harness), green);

    let mut harness = flag(|_| chromed(false));
    harness.pointer(Pointer::Move(point));
    assert_eq!(color(&harness), cyan);
}

#[test]
fn a_text_field_keeps_the_control_height_unless_its_minimum_is_cleared() {
    let harness = flag(|_| {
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
    let height = |id| harness.find(Query::id(id)).bounds().height();
    assert_eq!(height("held"), Metrics::STANDARD.control_height);
    assert_eq!(height("short"), 20.0);
}

#[test]
fn a_text_input_lays_out_in_its_declared_font() {
    // A click halfway across the drawn "iiiiMMMM" puts the caret after the fourth letter in
    // Consolas, which is monospaced, and further on in a proportional font.
    let mut harness = flag(|mono| {
        let input = text_input("iiiiMMMM").id("input").multiline();
        column()
            .align(Align::Start)
            .child(button("Before"))
            .child(if mono { input.font("Consolas") } else { input })
            .into()
    });
    let caret = |harness: &mut Harness<Flag>| {
        harness.focus(Query::name("Before"));
        let bounds = harness.find(Query::id("input")).bounds();
        let screenshot = harness.screenshot();
        let background = screenshot.pixel(299, bounds.top as u32);
        let inked: Vec<_> = (0..300)
            .filter(|&x| {
                (bounds.top as u32..bounds.bottom as u32)
                    .any(|y| screenshot.pixel(x, y) != background)
            })
            .collect();
        let middle = (inked[0] + inked[inked.len() - 1] + 1) as f32 / 2.0;
        let y = (bounds.top + bounds.bottom) / 2.0;
        click_at(harness, Vector2::new(middle, y));
        harness.find(Query::id("input")).selection().unwrap()
    };
    assert_eq!(caret(&mut harness), 4..4);
    harness.send(false);
    assert!(caret(&mut harness).start > 4);
}

#[test]
fn a_mixed_check_box_shows_its_state_and_asks_to_be_unchecked() {
    let mut ui = app(|cx| {
        column()
            .children(
                [Toggle::Off, Toggle::Indeterminate, Toggle::On].map(|state| {
                    check_box(state, format!("{state:?}")).on_change(cx.callback(|on| on as u32))
                }),
            )
            .into()
    });
    for (name, state) in [
        ("Off", Toggle::Off),
        ("Indeterminate", Toggle::Indeterminate),
        ("On", Toggle::On),
    ] {
        assert_eq!(ui.find(Query::name(name)).toggled(), Some(state));
        ui.click(Query::name(name));
    }
    assert_eq!(ui.component().clicks, [1, 0, 0]);

    // The mark is a dash, which spans the same rows at both ends, unlike a check mark.
    let bounds = ui.find(Query::name("Indeterminate")).bounds();
    let (x, y) = (
        bounds.left as u32 + 10,
        (bounds.top + bounds.bottom) as u32 / 2,
    );
    let shot = ui.screenshot();
    let marked = |x| {
        let blank = shot.pixel(x, y - 7);
        (y - 7..y + 7)
            .filter(|&y| shot.pixel(x, y) != blank)
            .collect::<Vec<_>>()
    };
    assert!(!marked(x).is_empty());
    assert_eq!(marked(x - 3), marked(x + 3));
}

#[test]
fn a_disabled_check_mark_stands_out_in_the_dark_theme() {
    let mut ui = app(|_| {
        check_box(Toggle::Indeterminate, "Off")
            .enabled(false)
            .into()
    });
    ui.set_appearance(true, None);
    let shot = ui.screenshot();
    // WinUI's disabled mark is light on a dim box, though the enabled one is black on the accent.
    let bounds = ui.find(Query::name("Off")).bounds();
    let (x, y) = (
        bounds.left as u32 + 10,
        (bounds.top + bounds.bottom) as u32 / 2,
    );
    let light = |y| shot.pixel(x, y).iter().map(|&c| c as i32).sum::<i32>();
    let mark = (y - 5..y + 5).map(light).max().unwrap();
    assert!(mark > light(y - 6) + 50, "{mark} {}", light(y - 6));
}

#[test]
fn a_disabled_switch_that_is_on_has_a_light_knob_in_the_dark_theme() {
    let mut ui = app(|_| toggle_switch(true, "Off").enabled(false).into());
    ui.set_appearance(true, None);
    let shot = ui.screenshot();
    let bounds = ui.find(Query::name("Off")).bounds();
    let y = (bounds.top + bounds.bottom) as u32 / 2;
    let light = |x| {
        let x = bounds.left as u32 + x;
        shot.pixel(x, y).iter().map(|&c| c as i32).sum::<i32>()
    };
    assert!(light(30) > light(12) + 50, "{} {}", light(30), light(12));
}

#[test]
fn tabs_hold_any_content_and_are_named_by_its_text() {
    let mut ui = app(|cx| {
        let tab = |glyph, text| row().child(icon(glyph)).child(label(text));
        tabs([tab('\u{E715}', "Mail"), tab('\u{E77B}', "People")], 0)
            .on_select(cx.callback(|index| index as u32))
            .into()
    });
    assert_eq!(ui.find(Query::name("Mail")).selected(), Some(true));
    ui.click(Query::name("People"));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn icon_buttons_take_focus_even_without_a_handler() {
    let mut ui = app(|cx| {
        row()
            .child(button("Start"))
            .child(icon_button(icon('\u{E711}'), "Clear"))
            .child(icon_button(icon('\u{E72C}'), "Refresh").on_click(cx.message(1)))
            .into()
    });
    ui.focus(Query::name("Start"));
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Clear");
    ui.key(VirtualKey::Space);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Refresh");
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn icon_buttons_are_named_once_for_assistive_technology() {
    let ui = app(|_| {
        row()
            .child(icon_button(icon('\u{E711}'), "Clear"))
            .child(icon_button(icon('\u{E72C}'), "Refresh").tooltip("Refresh the list"))
            .into()
    });
    let clear = ui.find(Query::name("Clear"));
    assert_eq!((clear.role(), clear.help_text()), (Some(Role::Button), ""));
    assert_eq!(
        ui.find(Query::name("Refresh")).help_text(),
        "Refresh the list"
    );
}
