use super::*;

/// A page with a combo box and a shortcut, and a dialog shown while `open`.
#[derive(Default)]
struct Page {
    open: bool,
    /// Whether the dialog has a close handler.
    fixed: bool,
    long: bool,
    secondary: bool,
    log: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Open,
    Close,
    Primary,
    Secondary,
    Save,
    Before,
    /// Configure the dialog; not logged.
    Fixed(bool),
    Long,
    WithSecondary,
}

impl Component for Page {
    type Message = Step;

    fn update(&mut self, step: Step, _: &mut Context<Self>) {
        match step {
            Step::Open => self.open = true,
            Step::Close => self.open = false,
            Step::Fixed(fixed) => self.fixed = fixed,
            Step::Long => self.long = true,
            Step::WithSecondary => self.secondary = true,
            _ => {}
        }
        if !matches!(step, Step::Fixed(_) | Step::Long | Step::WithSecondary) {
            self.log.push(step);
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut page = column()
            .align(Align::Start)
            .on_key(
                Shortcut::new(VirtualKey::Letter(b'S')).ctrl(),
                cx.message(Step::Save),
            )
            .child(
                button("Before")
                    .id("before")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .on_click(cx.message(Step::Before)),
            )
            .child(combo_box(["Red", "Green"], Some(0)).id("page combo"));
        if self.open {
            let body = if self.long {
                "A long body that wraps across several lines, since the dialog is no wider than \
                 its maximum width even in a wide window, so the reader does not have to follow \
                 one very long line of text from one side of the screen to the other."
            } else {
                "Body"
            };
            let content = column()
                .spacing(8.0)
                .child(label(body).wrap().id("body"))
                .child(combo_box(["One", "Two"], Some(0)).id("dialog combo"));
            let mut dialog = dialog("Title", content)
                .id("dialog")
                .primary_button("OK", cx.message(Step::Primary));
            if self.secondary {
                dialog = dialog.secondary_button("Other", cx.message(Step::Secondary));
            }
            if !self.fixed {
                dialog = dialog.on_close(cx.message(Step::Close));
            }
            page = page.child(dialog);
        }
        page.child(button("After").id("after").width(Length::Fixed(100.0)))
            .into()
    }
}

/// An 800 by 600 page with the dialog closed and focus on Before.
fn page() -> Harness<Page> {
    let harness = Harness::new(Page::default());
    assert_eq!(focus(&harness), "before");
    harness
}

/// The focused element's automation id, or its name if it has none.
#[track_caller]
fn focus(harness: &Harness<Page>) -> String {
    let focused = harness.focused().expect("nothing is focused");
    focused
        .automation_id()
        .unwrap_or(focused.name())
        .to_string()
}

fn dialogs(harness: &Harness<Page>) -> usize {
    harness.find_all(&Query::role(Role::Dialog)).len()
}

fn ctrl_s() -> Shortcut {
    Shortcut::new(VirtualKey::Letter(b'S')).ctrl()
}

#[test]
fn the_cursor_follows_a_dialog_under_a_stationary_pointer() {
    let mut harness = flag(|open| {
        column()
            .child(text_field("Notes").id("notes"))
            .children(open.then(|| dialog("Discard notes?", label("Body"))))
            .into()
    });
    harness.send(false);
    harness.click(Query::id("notes"));
    assert_eq!(harness.cursor(), Some(Cursor::IBeam));
    harness.send(true);
    assert_eq!(harness.cursor(), Some(Cursor::Arrow));
    harness.send(false);
    assert_eq!(harness.cursor(), Some(Cursor::IBeam));
}

#[test]
fn focus_moves_into_a_dialog_stays_there_and_returns() {
    let mut harness = page();
    harness.send(Step::Open);
    assert_eq!(focus(&harness), "dialog combo");

    let mut order = Vec::new();
    for _ in 0..4 {
        harness.key(VirtualKey::Tab);
        order.push(focus(&harness));
    }
    assert_eq!(order, ["OK", "Close", "dialog combo", "OK"]);

    harness.send(Step::Close);
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(focus(&harness), "before");
}

#[test]
fn inserting_a_secondary_action_keeps_focus_on_cancel() {
    let mut ui = flag(|saving| {
        let mut prompt = dialog("Discard?", label("Body"))
            .primary_button("Save", Callback::new(|()| panic!()))
            .close_button("Cancel")
            .default_button(DialogButton::Close);
        if !saving {
            prompt = prompt.secondary_button("Discard", Callback::new(|()| panic!()));
        }
        column().child(prompt).into()
    })
    .size(600.0, 400.0);
    assert!(ui.find(Query::name("Cancel")).is_focused());
    ui.send(false);
    assert_eq!(ui.focused().unwrap().name(), "Cancel");
    ui.key(VirtualKey::Enter);
    ui.send(true);
    assert_eq!(ui.focused().unwrap().name(), "Cancel");
}

#[test]
fn a_default_close_button_keeps_winui_content_dialog_order() {
    let mut ui = built(|| {
        column()
            .child(
                dialog(
                    "Discard?",
                    sized("reference", 40.0, 20.0).style(Style::new().fill(Color::Accent)),
                )
                .primary_button("Discard", Callback::new(|()| panic!()))
                .close_button("Cancel")
                .default_button(DialogButton::Close),
            )
            .into()
    })
    .size(600.0, 400.0);
    let discard = ui.find(Query::name("Discard")).bounds();
    let cancel = ui.find(Query::name("Cancel")).bounds();
    assert!(discard.right < cancel.left);
    assert_eq!(discard.height(), 32.0);
    assert_eq!(cancel.height(), discard.height());
    assert!(ui.find(Query::name("Cancel")).is_focused());
    let frame = ui.screenshot();
    let fill = |r: Rect| frame.pixel(r.left as u32 + 10, r.top as u32 + 10);
    let accent = fill(ui.find(Query::name("reference")).bounds());
    assert_eq!(fill(cancel), accent);
    assert_ne!(fill(discard), accent);
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Left);
    assert!(ui.find(Query::name("Discard")).is_focused());
}

#[test]
fn winui_disabled_button_colors() {
    // A full block gives us solid ink without depending on the shape of a letter.
    let mut ui = built(|| {
        column()
            .child(
                dialog(
                    "Title",
                    button("Block \u{2588}")
                        .accent()
                        .enabled(false)
                        .id("accent"),
                )
                .primary_button("Save \u{2588}", Callback::new(|()| panic!()))
                .primary_enabled(false)
                .secondary_button("Reset \u{2588}", Callback::new(|()| panic!()))
                .secondary_enabled(false),
            )
            .into()
    })
    .size(600.0, 400.0);
    // WinUI AccentButtonStyle and DefaultButtonStyle over the dialog surface:
    // fill, text, top edge, bottom edge.
    for (dark, accent, plain) in [
        (false, [195, 255, 195, 195], [249, 159, 234, 234]),
        (true, [77, 171, 77, 77], [53, 127, 59, 59]),
    ] {
        ui.set_appearance(dark, None);
        let frame = ui.screenshot();
        for (query, expected) in [
            (Query::name("Save \u{2588}"), accent),
            (Query::id("accent"), accent),
            (Query::name("Reset \u{2588}"), plain),
        ] {
            let button = ui.find(query);
            let r = button.bounds();
            let x = r.left as u32 + 8;
            let y = ((r.top + r.bottom) / 2.0) as u32;
            let ink = (x..r.right as u32 - 8)
                .map(|x| frame.pixel(x, y))
                .max_by_key(|pixel| pixel[0].abs_diff(expected[0]))
                .unwrap();
            let actual = [
                frame.pixel(x, y),
                ink,
                frame.pixel(x, r.top as u32),
                frame.pixel(x, r.bottom as u32 - 1),
            ];
            for (pixel, value) in actual.into_iter().zip(expected) {
                assert!(
                    pixel.iter().all(|c| c.abs_diff(value) <= 1),
                    "{} dark={dark}: {actual:?}, expected {expected:?}",
                    button.name()
                );
            }
        }
    }
}

#[test]
fn winui_content_dialog_enables_save_without_disturbing_the_editor() {
    #[derive(Default)]
    struct Edit {
        name: String,
        saved: Option<String>,
    }

    enum Message {
        Name(String),
        Save,
    }

    impl Component for Edit {
        type Message = Message;

        fn update(&mut self, message: Message, _: &mut Context<Self>) {
            match message {
                Message::Name(name) => self.name = name,
                Message::Save => self.saved = Some(self.name.clone()),
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let field = text_field(self.name.clone())
                .id("name")
                .on_change(cx.callback(Message::Name));
            column()
                .child(
                    dialog("Edit", field)
                        .primary_button("Save", cx.callback(|()| Message::Save))
                        .primary_enabled(!self.name.is_empty())
                        .default_button(DialogButton::Primary),
                )
                .into()
        }
    }

    let mut ui = Harness::new(Edit::default());
    let save = ui.find(Query::name("Save"));
    assert!(!save.is_enabled());
    assert!(ui.find(Query::id("name")).is_focused());
    ui.key(VirtualKey::Enter);
    assert!(ui.component().saved.is_none());

    ui.type_text("Ada");
    assert!(ui.find(&save).is_enabled());
    let field = ui.find(Query::id("name"));
    assert!(field.is_focused());
    assert_eq!(field.selection(), Some(3..3));
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().saved.as_deref(), Some("Ada"));

    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.key(VirtualKey::Backspace);
    assert!(!ui.find(&save).is_enabled());
    ui.key(VirtualKey::Enter);
    ui.invoke(&save);
    ui.click_over(&save);
    assert_eq!(ui.component().saved.as_deref(), Some("Ada"));
}

#[test]
fn winui_content_dialog_skips_disabled_actions() {
    let mut ui = flag(|primary| {
        column()
            .child(
                dialog("Save?", label("Body"))
                    .primary_enabled(primary)
                    .primary_button("Save", Callback::new(|()| panic!()))
                    .secondary_button("Other", Callback::new(|()| panic!()))
                    .secondary_enabled(!primary)
                    .default_button(DialogButton::Secondary),
            )
            .into()
    })
    .size(600.0, 400.0);
    assert_eq!(focused(&ui), "Save");
    let other = ui.find(Query::name("Other"));
    assert!(!other.is_enabled());
    ui.key(VirtualKey::Right);
    assert_eq!(focused(&ui), "Close");
    ui.key(VirtualKey::Left);
    assert_eq!(focused(&ui), "Save");
    ui.send(false);
    assert_eq!(focused(&ui), "Other");
    ui.send(true);
    assert_eq!(focused(&ui), "Close");
    ui.invoke(&other);
    ui.click_over(&other);
}

#[test]
fn winui_content_dialog_default_yields_to_focusable_content_and_handled_enter() {
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let mut ui = built(move || {
        let count = count.clone();
        column()
            .child(
                dialog("Edit", text_field("Notes").id("notes"))
                    .primary_button("Save", Callback::new(|()| panic!()))
                    .secondary_button("Other", Callback::new(move |()| count.set(count.get() + 1)))
                    .default_button(DialogButton::Secondary),
            )
            .into()
    })
    .size(600.0, 400.0);
    assert!(ui.find(Query::id("notes")).is_focused());
    ui.key(VirtualKey::Enter);
    assert_eq!(calls.get(), 1);
    ui.key(VirtualKey::Tab);
    assert!(ui.find(Query::name("Save")).is_focused());
    ui.key(VirtualKey::Right);
    ui.key(VirtualKey::Right);
    assert!(ui.find(Query::name("Close")).is_focused());
    ui.key(VirtualKey::Enter);
    assert_eq!(calls.get(), 1);
}

#[test]
fn the_content_fills_the_width_of_the_card() {
    // The card is as wide as its widest part, within its limits, less 24 of padding on each side.
    for (title, width) in [
        ("Edit", 272.0),
        ("A title that is wider than the narrowest card", 0.0),
    ] {
        let ui = built(move || {
            column()
                .child(dialog(title, text_field("").id("field")))
                .into()
        })
        .size(1000.0, 400.0);
        let card = ui.find(Query::role(Role::Dialog)).bounds();
        let field = ui.find(Query::id("field")).bounds();
        assert_eq!(
            (field.left, field.right),
            (card.left + 24.0, card.right - 24.0)
        );
        if width > 0.0 {
            assert_eq!(field.width(), width);
        } else {
            assert!(card.width() > 320.0 && card.width() < 548.0, "{card:?}");
        }
    }
}

#[test]
fn a_short_window_shrinks_the_content_and_keeps_the_buttons() {
    let mut ui = built(|| {
        let fields = column()
            .child(sized("first", 40.0, 400.0))
            .child(sized("last", 40.0, 20.0));
        column()
            .child(dialog(
                "Edit",
                scroll_view(fields).height(Length::Fill(1.0)).id("scroll"),
            ))
            .into()
    })
    .size(600.0, 700.0);
    // With room, the view is as tall as its content.
    assert_eq!(ui.find(Query::id("scroll")).bounds().height(), 420.0);
    ui = ui.size(600.0, 300.0);
    let close = ui.find(Query::name("Close")).bounds();
    assert_eq!((close.height(), close.bottom), (32.0, 276.0));
    assert_eq!(
        ui.find(Query::id("scroll")).bounds().bottom,
        close.top - 24.0
    );
    ui.wheel(Query::id("scroll"), -20.0);
    ui.advance(Duration::from_secs(1));
    assert_eq!(
        ui.find(Query::name("last")).bounds().bottom,
        close.top - 24.0
    );
}

#[test]
fn a_tall_title_stops_above_the_buttons() {
    let ui = built(|| {
        column()
            .child(dialog("Title\n".repeat(12), "Content"))
            .into()
    })
    .size(600.0, 300.0);
    let close = ui.find(Query::name("Close")).bounds();
    let frame = ui.screenshot();
    let surface = frame.pixel(close.right as u32 - 10, close.top as u32 - 12);
    let has_ink = |y| (close.left as u32..close.right as u32).any(|x| frame.pixel(x, y) != surface);
    let gap = close.top as u32 - 24;
    assert!((24..gap).any(has_ink));
    assert!(!(gap..close.top as u32).any(has_ink));
}

#[test]
fn content_that_does_not_scroll_is_cut_off_above_the_buttons() {
    // WinUI's template clips the title and content to the row above the buttons.
    let ui = built(|| {
        let block = || sized("block", 200.0, 100.0).style(Style::new().fill(Color::Accent));
        column()
            .child(dialog("Edit", column().children((0..6).map(|_| block()))))
            .into()
    })
    .size(600.0, 300.0);
    let close = ui.find(Query::name("Close")).bounds();
    assert_eq!((close.height(), close.bottom), (32.0, 276.0));
    let frame = ui.screenshot();
    let x = close.left as u32 + 20;
    let accent = frame.pixel(x, close.top as u32 - 26);
    let gap = frame.pixel(x, close.top as u32 - 12);
    let surface = frame.pixel(close.left as u32 + 260, close.top as u32 - 26);
    assert_ne!(accent, surface);
    assert_eq!(gap, surface);
}

#[test]
fn left_and_right_move_between_the_buttons_without_wrapping() {
    let mut harness = page();
    harness.send(Step::WithSecondary);
    harness.send(Step::Open);
    harness.key(VirtualKey::Tab);
    assert_eq!(focus(&harness), "OK");
    // As in WinUI's `ContentDialog`, Up and Down do not move focus, and no arrow leaves the
    // buttons.
    let mut order = Vec::new();
    for key in [
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::Left,
        VirtualKey::Right,
        VirtualKey::Right,
        VirtualKey::Right,
        VirtualKey::Up,
        VirtualKey::Down,
        VirtualKey::Left,
        VirtualKey::Left,
    ] {
        harness.key(key);
        order.push(focus(&harness));
    }
    assert_eq!(
        order,
        [
            "OK", "OK", "OK", "Other", "Close", "Close", "Close", "Close", "Other", "OK"
        ]
    );
}

#[test]
fn input_outside_a_dialog_does_nothing() {
    let mut harness = page();
    harness.send(Step::Open);

    // Over Before, which the scrim covers.
    harness.click_over(Query::id("before"));
    assert_eq!(dialogs(&harness), 1);

    // The page's shortcut is hidden while the dialog is shown.
    harness.key(ctrl_s());
    assert_eq!(harness.component().log, [Step::Open]);

    harness.send(Step::Close);
    harness.key(ctrl_s());
    assert_eq!(
        harness.component().log,
        [Step::Open, Step::Close, Step::Save]
    );
}

#[test]
fn escape_asks_the_view_to_close_a_dialog() {
    let mut harness = page();
    harness.send(Step::Fixed(true));
    harness.send(Step::Open);

    // Without a handler the dialog stays.
    harness.key(VirtualKey::Escape);
    assert_eq!(dialogs(&harness), 1);

    harness.send(Step::Fixed(false));
    harness.send(Step::Primary);
    harness.key(VirtualKey::Escape);
    assert_eq!(dialogs(&harness), 0);
    let log = [Step::Open, Step::Primary, Step::Close];
    assert_eq!(harness.component().log, log);
}

#[test]
fn buttons_invoke_their_handlers() {
    let mut harness = page();
    harness.send(Step::Open);
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().log, [Step::Open, Step::Primary]);
    assert_eq!(dialogs(&harness), 1);

    // The close button is the last in the bottom row, 24 pixels inside the card.
    let card = harness.find(Query::id("dialog")).bounds();
    let close = harness.find(Query::name("Close")).bounds();
    let (x, y) = (card.right - 40.0, card.bottom - 40.0);
    assert!(close.left <= x && x < close.right, "{close:?} {card:?}");
    assert!(close.top <= y && y < close.bottom, "{close:?} {card:?}");
    harness.click(Query::name("Close"));
    let log = [Step::Open, Step::Primary, Step::Close];
    assert_eq!(harness.component().log, log);
    assert_eq!(dialogs(&harness), 0);
}

#[test]
fn a_secondary_button_sits_between_the_primary_and_close_buttons() {
    let mut harness = page();
    harness.send(Step::WithSecondary);
    harness.send(Step::Open);
    let mut order = Vec::new();
    for _ in 0..3 {
        harness.key(VirtualKey::Tab);
        order.push(focus(&harness));
    }
    assert_eq!(order, ["OK", "Other", "Close"]);

    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().log, [Step::Open, Step::Secondary]);
    assert_eq!(dialogs(&harness), 1);
}

#[test]
fn a_dialog_takes_no_space_and_is_centered() {
    let mut harness = page();
    let after = harness.find(Query::id("after")).bounds();
    harness.send(Step::Open);
    assert_eq!(harness.find(Query::id("after")).bounds(), after);

    let card = harness.find(Query::id("dialog")).bounds();
    let center = |low: f32, high: f32| (low + high) / 2.0;
    assert!((center(card.left, card.right) - 400.0).abs() <= 1.0);
    assert!((center(card.top, card.bottom) - 300.0).abs() <= 1.0);
    assert_eq!(card.right - card.left, 320.0);
}

#[test]
fn a_dialog_wraps_its_content_to_its_maximum_width() {
    let mut harness = page();
    harness.send(Step::Long);
    harness.send(Step::Open);
    let card = harness.find(Query::id("dialog")).bounds();
    assert!(card.right - card.left > 500.0 && card.right - card.left <= 548.0);
    let body = harness.find(Query::id("body")).bounds();
    assert!(body.right - body.left <= 500.0);
    assert!(body.bottom - body.top > 40.0, "{body:?}");
}

#[test]
fn opening_a_dialog_closes_popups_outside_it() {
    let mut harness = page();
    let expanded = |harness: &Harness<Page>, id: &str| harness.find(Query::id(id)).expanded();
    harness.click(Query::id("page combo"));
    assert_eq!(expanded(&harness, "page combo"), Some(true));

    harness.send(Step::Open);
    assert_eq!(expanded(&harness, "page combo"), Some(false));
    assert_eq!(dialogs(&harness), 1);
    assert_eq!(focus(&harness), "dialog combo");

    // A popup in the dialog opens over it, and Escape closes it before the dialog.
    harness.click(Query::id("dialog combo"));
    assert_eq!(expanded(&harness, "dialog combo"), Some(true));
    harness.key(VirtualKey::Escape);
    assert_eq!(expanded(&harness, "dialog combo"), Some(false));
    assert_eq!(dialogs(&harness), 1);
    assert_eq!(harness.component().log, [Step::Open]);
}

#[test]
fn a_dialog_is_exposed_as_a_dialog_and_takes_all_actions() {
    let mut harness = page();
    harness.send(Step::Open);
    let dialog = harness.find(Query::id("dialog"));
    assert_eq!(dialog.role(), Some(Role::Dialog));
    assert_eq!(dialog.name(), "Title");

    // Assistive technology reaches only the dialog, as input does.
    harness.invoke(Query::id("before"));
    harness.invoke(Query::name("OK"));
    assert_eq!(harness.component().log, [Step::Open, Step::Primary]);
}

#[test]
fn a_dialog_dims_the_window() {
    let mut harness = page().size(300.0, 300.0);
    let before = harness.screenshot().pixel(150, 290);
    harness.send(Step::Open);
    let after = harness.screenshot().pixel(150, 290);
    assert!(after[0] < before[0] - 40, "{before:?} {after:?}");
}

#[test]
fn a_space_press_ends_without_a_click_when_a_dialog_takes_focus() {
    let mut harness = page();
    harness.keyboard(Keyboard::Down(VirtualKey::Space.into()));
    harness.send(Step::Open);
    assert_eq!(focus(&harness), "dialog combo");
    harness.keyboard(Keyboard::Up(VirtualKey::Space));
    assert_eq!(harness.component().log, [Step::Open]);
}

#[test]
fn losing_window_focus_does_not_close_a_dialog() {
    let mut harness = page();
    harness.send(Step::Open);
    harness.key(VirtualKey::Tab);
    assert_eq!(focus(&harness), "OK");
    harness.set_window_focus(false);
    assert_eq!(dialogs(&harness), 1);
    // Focus returns where it was.
    harness.set_window_focus(true);
    assert_eq!(dialogs(&harness), 1);
    assert_eq!(focus(&harness), "OK");
}
