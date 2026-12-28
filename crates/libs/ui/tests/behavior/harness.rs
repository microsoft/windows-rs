use super::*;

#[test]
#[should_panic(expected = "120x200 at scale 1.5: \"Too wide\"")]
fn a_failed_fit_check_identifies_the_configuration_and_text() {
    app(|_| {
        column()
            .child(label("Too wide").width(Length::Fixed(12.0)))
            .into()
    })
    .size(120.0, 200.0)
    .scale(1.5)
    .assert_labels_fit();
}

#[test]
#[should_panic(expected = "no current layout")]
fn a_minimized_window_cannot_pass_a_fit_check() {
    app(|_| label("Hello").into())
        .size(0.0, 0.0)
        .assert_labels_fit();
}

#[test]
fn wrapping_does_not_make_the_last_line_reachable() {
    let ui =
        app(|_| column().child(label("First line\nLast line").wrap()).into()).size(140.0, 24.0);
    let hits = ui.label_overflows();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].ink.bottom > hits[0].available.bottom);
}

#[test]
fn fit_checks_include_a_tooltip_only_while_shown() {
    const TIP: &str = "First line\nSecond line\nLast line";
    let mut ui = app(|_| column().child(button("Help").tooltip(TIP)).into()).size(180.0, 64.0);
    ui.hover(Query::name("Help"));
    ui.assert_labels_fit();
    ui.advance(Duration::from_millis(400));
    let hits = ui.label_overflows();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].text, TIP);
    assert!(hits[0].ink.bottom > hits[0].available.bottom);
    ui.pointer(Pointer::Leave);
    ui.assert_labels_fit();
}

#[test]
fn fit_checks_include_access_key_tips_at_the_window_edge() {
    let mut ui = app(|cx| row().access_key('A').on_click(cx.message(1)).into()).size(100.0, 8.0);
    ui.assert_labels_fit();
    ui.alt();
    let hits = ui.label_overflows();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].text, "A");
    assert!(hits[0].ink.bottom > 8.0);
    ui.alt();
    ui.assert_labels_fit();
}

#[test]
fn label_overflows_check_popup_content_outside_the_anchor() {
    let mut ui = app(|_| {
        column()
            .align(Align::Start)
            .child(popup(
                button("Open").width(Length::Fixed(80.0)),
                column()
                    .width(Length::Fixed(160.0))
                    .child(label("Wider than anchor"))
                    .child(label("Too wide").width(Length::Fixed(12.0))),
            ))
            .into()
    });
    assert!(ui.label_overflows().is_empty());
    ui.click(Query::name("Open"));
    assert!(ui.find(Query::name("Wider than anchor")).is_visible());
    let hits = ui.label_overflows();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].text, "Too wide");
}

#[test]
fn a_label_can_overrun_its_row_without_leaving_the_window() {
    let ui = app(|_| {
        row()
            .child(row().width(Length::Fixed(40.0)).child(label("Replace all")))
            .child(label("Next"))
            .into()
    });
    let labels = ui.label_overflows();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].text, "Replace all");
}

#[test]
fn scrolling_cannot_reveal_a_label_in_an_off_window_viewport() {
    for horizontal in [true, false] {
        let ui = built(move || {
            let stack = if horizontal { row() } else { column() };
            stack
                .child(
                    row()
                        .width(Length::Fixed(200.0))
                        .height(Length::Fixed(200.0)),
                )
                .child(
                    scroll_view(
                        column()
                            .width(Length::Fixed(200.0))
                            .height(Length::Fixed(200.0))
                            .child(label("Hidden")),
                    )
                    .horizontal(horizontal)
                    .width(Length::Fixed(80.0))
                    .height(Length::Fixed(80.0)),
                )
                .into()
        })
        .size(120.0, 120.0);
        let hits = ui.label_overflows();
        assert_eq!(hits.len(), 1, "{horizontal}: {hits:?}");
        assert_eq!(hits[0].text, "Hidden");
        assert!(hits[0].available.width() == 0.0 || hits[0].available.height() == 0.0);
        ui.size(300.0, 300.0).assert_labels_fit();
    }
}

#[test]
fn label_overflows_distinguish_truncation_from_trimming_and_scrolling() {
    let ui = app(|_| {
        column()
            .child(label("Not enough space").width(Length::Fixed(20.0)))
            .child(
                label("Trimmed on purpose")
                    .width(Length::Fixed(20.0))
                    .ellipsis(),
            )
            .child(
                scroll_view(label("Scroll to read the rest").width(Length::Fixed(200.0)))
                    .horizontal(true)
                    .width(Length::Fixed(80.0))
                    .height(Length::Fixed(50.0)),
            )
            .child(row().child(label("Outside the window").width(Length::Fixed(240.0))))
            .into()
    })
    .size(120.0, 200.0);
    let clipped = ui.label_overflows();
    assert_eq!(
        clipped
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        ["Not enough space", "Outside the window"]
    );
    assert!(
        clipped
            .iter()
            .all(|item| item.ink.right > item.available.right)
    );
    let ui = ui.size(400.0, 200.0);
    assert_eq!(ui.label_overflows().len(), 1);
    let ui = ui.size(0.0, 0.0);
    assert!(ui.label_overflows().is_empty());
}

#[test]
fn exiting_from_a_click_completes_an_unshown_file_choice() {
    struct Choose(Cell<Option<FileChoice>>);

    impl Component for Choose {
        type Message = ();

        fn update(&mut self, (): (), cx: &mut Context<Self>) {
            self.0.set(Some(cx.choose_file(FileDialog::open())));
            cx.exit();
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            button("Choose").on_click(cx.message(())).into()
        }
    }

    let mut ui = Harness::new(Choose(Cell::default()));
    ui.click(Query::name("Choose"));
    let mut choice = ui.component().0.take().unwrap();
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(matches!(
        std::pin::Pin::new(&mut choice).poll(&mut cx),
        std::task::Poll::Ready(Ok(None))
    ));
}

#[test]
fn retained_callbacks_do_not_keep_messages_alive_after_teardown() {
    #[derive(Default)]
    struct Receiver(std::cell::OnceCell<Callback<Rc<Cell<bool>>>>);

    impl Component for Receiver {
        type Message = Rc<Cell<bool>>;

        fn update(&mut self, delivered: Self::Message, _: &mut Context<Self>) {
            delivered.set(true);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            self.0.get_or_init(|| cx.callback(|message| message));
            label("Receiver").into()
        }
    }

    let mut harness = Harness::new(Receiver::default());
    let callback = harness.component().0.get().unwrap().clone();
    let delivered = Rc::new(Cell::new(false));
    callback.call(delivered.clone());
    harness.advance(Duration::ZERO);
    assert!(delivered.get());

    callback.call(delivered.clone());
    drop(harness);
    assert_eq!(Rc::strong_count(&delivered), 1);
    callback.call(delivered.clone());
    assert_eq!(Rc::strong_count(&delivered), 1);
}

#[derive(Default)]
struct Counter {
    count: u32,
    confirming: bool,
    task: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Add,
    Set(u32),
    Confirm(bool),
    Later,
    Work,
}

impl Component for Counter {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Add => self.count += 1,
            Message::Set(count) => self.count = count,
            Message::Confirm(confirming) => self.confirming = confirming,
            Message::Later => {
                let timer = cx.timer(Duration::from_secs(1));
                self.task = Some(cx.spawn(async move {
                    timer.await;
                    Message::Add
                }));
            }
            Message::Work => {
                self.task = Some(cx.spawn(async { Message::Set(background(|| 6 * 7).await) }));
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut root = column()
            .child(button("Add").on_click(cx.message(Message::Add)))
            .child(menu(
                button("More"),
                [menu_item("Reset").on_click(cx.message(Message::Set(0)))],
            ))
            .child(button("Later").on_click(cx.message(Message::Later)))
            .child(button("Work").on_click(cx.message(Message::Work)));
        if self.confirming {
            root = root.child(dialog(
                "Confirm",
                button("OK").on_click(cx.message(Message::Confirm(false))),
            ));
        }
        root.into()
    }
}

#[test]
fn a_modal_dialog_covers_the_window() {
    let mut harness = Harness::new(Counter::default());
    assert!(harness.covered_by(Query::name("Add")).is_none());
    harness.send(Message::Confirm(true));
    let cover = harness.covered_by(Query::name("Add")).unwrap();
    assert_eq!(cover.name(), "Confirm");
    harness.click(Query::name("OK"));
    assert!(harness.covered_by(Query::name("Add")).is_none());
    harness.click(Query::name("Add"));
    assert_eq!(harness.component().count, 1);
}

#[test]
#[should_panic(expected = "is covered by")]
fn a_click_beneath_an_open_menu_panics() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("More"));
    harness.click(Query::name("Add"));
}

#[test]
fn an_open_menu_takes_clicks_on_its_items_and_closes_from_its_anchor() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Add"));
    harness.click(Query::name("More"));
    assert_eq!(harness.find(Query::name("More")).expanded(), Some(true));
    // The press closes the menu without reaching the anchor.
    assert!(harness.covered_by(Query::name("More")).is_some());
    harness.click_over(Query::name("More"));
    assert_eq!(harness.find(Query::name("More")).expanded(), Some(false));
    harness.click(Query::name("More"));
    harness.click(Query::name("Reset"));
    assert_eq!(harness.component().count, 0);
    assert!(harness.try_find(Query::name("Reset")).is_none());
}

#[test]
fn advance_fires_timers_on_the_virtual_clock() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Later"));
    harness.advance(Duration::from_millis(999));
    assert_eq!(harness.component().count, 0);
    harness.advance(Duration::from_millis(1));
    assert_eq!(harness.component().count, 1);
}

struct Busy;

impl Component for Busy {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        progress_bar(0.0).indeterminate().into()
    }
}

#[test]
fn advance_runs_an_animation_for_as_long_as_asked() {
    let mut harness = Harness::new(Busy);
    harness.set_animate(true);
    harness.advance(Duration::from_secs(20));
}

#[test]
fn wait_until_waits_for_background_work() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Work"));
    harness.wait_until(Duration::from_secs(10), |counter| counter.count == 42);
}

#[derive(Default)]
struct Opener {
    task: Option<Task>,
    chosen: Option<std::result::Result<Option<std::path::PathBuf>, String>>,
}

impl Component for Opener {
    type Message = Option<Result<Option<std::path::PathBuf>>>;

    fn update(&mut self, message: Self::Message, cx: &mut Context<Self>) {
        match message {
            None => {
                let choice = cx.choose_file(FileDialog::open());
                self.task = Some(cx.spawn(async move { Some(choice.await) }));
            }
            Some(result) => self.chosen = Some(result.map_err(|error| error.to_string())),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        button("Open").on_click(cx.message(None)).into()
    }
}

#[test]
fn a_file_dialog_is_answered_as_cancelled() {
    let mut harness = Harness::new(Opener::default());
    harness.click(Query::name("Open"));
    assert_eq!(harness.component().chosen, Some(Ok(None)));
}

struct Rows;

impl Component for Rows {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let row = |name: &str| {
            row().name(name).child(
                column()
                    .child(label(name))
                    .child(button("Go").enabled(name == "B")),
            )
        };
        column().child(row("A")).child(row("B")).into()
    }
}

#[test]
fn a_query_inside_an_ancestor_matches_only_its_descendants() {
    let harness = Harness::new(Rows);
    assert_eq!(harness.find_all(&Query::name("Go")).len(), 2);
    let go = Query::name("Go").inside(Query::name("B"));
    assert!(harness.find(go).is_enabled());
    assert!(
        !harness
            .find(Query::name("Go").inside(Query::name("A")))
            .is_enabled()
    );
    // The row named "A" is not inside itself, so only its label matches.
    let label = Query::name("A").inside(Query::name("A"));
    assert_eq!(harness.find(label).role(), Some(Role::Text));
}

#[derive(Default)]
struct Pair {
    clicks: [u32; 2],
    closed: [bool; 2],
}

#[derive(Clone)]
enum Pairs {
    Click(usize),
    Close(usize),
    Open(usize),
    Activate(usize),
}

impl Component for Pair {
    type Message = Pairs;

    fn update(&mut self, message: Pairs, cx: &mut Context<Self>) {
        match message {
            Pairs::Click(index) => self.clicks[index] += 1,
            Pairs::Close(index) => self.closed[index] = true,
            Pairs::Open(index) => self.closed[index] = false,
            Pairs::Activate(index) => cx.activate(index),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let open = (0..2usize).filter(|&index| !self.closed[index]);
        windows(open.map(|index| {
            window(
                column()
                    .child(button("Click").on_click(cx.callback(move |()| Pairs::Click(index))))
                    .child(combo_box(["One", "Two"], Some(0)))
                    .child(button("Other").on_click(cx.message(Pairs::Activate(1 - index)))),
            )
            .key(index)
        }))
    }
}

#[test]
fn a_harness_drives_the_window_it_is_told_to() {
    let mut harness = Harness::new(Pair::default());
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().clicks, [1, 0]);

    // Opening a popup, then driving the other window, closes it as deactivation does.
    harness.click(Query::role(Role::ComboBox));
    assert!(
        harness
            .try_find(Query::role(Role::ListItem).and(Query::selected(false)))
            .is_some()
    );
    harness.window(1usize);
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().clicks, [1, 1]);
    harness.window(0usize);
    assert!(
        harness
            .try_find(Query::role(Role::ListItem).and(Query::selected(false)))
            .is_none()
    );

    // Closing the driven window drives the first one left, as Windows activates another window,
    // and reopening it does not drive it again until chosen.
    harness.window(1usize);
    harness.send(Pairs::Close(1));
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().clicks, [2, 1]);
    harness.send(Pairs::Open(1));
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().clicks, [3, 1]);

    // The application activating a window drives it, as on the desktop.
    harness.click(Query::name("Other"));
    harness.click(Query::name("Click"));
    assert_eq!(harness.component().clicks, [3, 2]);
}

#[test]
#[should_panic(expected = "the view declares no window with")]
fn a_harness_rejects_an_undeclared_window() {
    Harness::new(Pair::default()).window(2usize);
}

/// Places each child at its rect, so later children overlap earlier ones.
struct At(Vec<Rect>);

impl Layout for At {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        for index in 0..children.len() {
            children.measure(index, width);
        }
        Vector2::new(240.0, 100.0)
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        for (index, rect) in self.0.iter().enumerate() {
            children.place(index, *rect);
        }
    }
}

/// Two buttons where the second covers most of the first, and two where the second covers all
/// of the first.
#[derive(Default)]
struct Overlap {
    pressed: Vec<&'static str>,
}

impl Component for Overlap {
    type Message = &'static str;

    fn update(&mut self, message: &'static str, _: &mut Context<Self>) {
        self.pressed.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let at = At(vec![
            Rect::from_xywh(0.0, 0.0, 100.0, 60.0),
            Rect::from_xywh(0.0, 24.0, 100.0, 60.0),
            Rect::from_xywh(120.0, 0.0, 100.0, 60.0),
            Rect::from_xywh(120.0, 0.0, 100.0, 60.0),
        ]);
        panel(at)
            .children(
                ["Under", "Over", "Hidden", "Top"]
                    .map(|name| button(name).on_click(cx.message(name))),
            )
            .into()
    }
}

#[test]
fn a_click_reaches_the_part_of_an_element_that_shows() {
    let mut harness = Harness::new(Overlap::default());
    assert!(harness.covered_by(Query::name("Under")).is_none());
    harness.click(Query::name("Under"));
    harness.click(Query::name("Over"));
    assert_eq!(harness.component().pressed, ["Under", "Over"]);
    assert_eq!(
        harness.covered_by(Query::name("Hidden")).unwrap().name(),
        "Top"
    );
}

#[test]
#[should_panic(expected = "is covered by")]
fn a_click_on_an_element_covered_everywhere_panics() {
    let mut harness = Harness::new(Overlap::default());
    harness.click(Query::name("Hidden"));
}

#[test]
fn shift_f10_requests_a_context_menu_at_focus() {
    let mut harness =
        app(|cx| context_menu(button("Inside"), [menu_item("Cut").on_click(cx.message(1))]).into());
    assert_eq!(focused(&harness), "Inside");
    harness.key(shift_f10());
    assert_eq!(focused(&harness), "Cut");
    // F10 alone toggles access keys instead.
    harness.key(VirtualKey::Escape);
    harness.key(VirtualKey::Function(10));
    assert!(menus(&harness).is_empty());
}
