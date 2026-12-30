use super::*;

/// A scroll view 200 high of buttons "Item n", 40 high, over a button After. Nested, the content
/// is Item 0 to 9, an inner scroll view 100 high of Item 100 to 104, then Item 10 to 19.
struct Scroller {
    nested: bool,
    count: usize,
    clicks: Vec<usize>,
}

#[derive(Clone)]
enum ScrollerMessage {
    Click(usize),
    Count(usize),
}

impl Component for Scroller {
    type Message = ScrollerMessage;

    fn update(&mut self, message: ScrollerMessage, _: &mut Context<Self>) {
        match message {
            ScrollerMessage::Click(item) => self.clicks.push(item),
            ScrollerMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let items = |range: std::ops::Range<usize>, cx: &mut ViewContext<Self>| {
            column().children(range.map(|item| {
                button(format!("Item {item}"))
                    .key(item as u64)
                    .height(Length::Fixed(40.0))
                    .on_click(cx.message(ScrollerMessage::Click(item)))
            }))
        };
        let content = if self.nested {
            column()
                .child(items(0..10, cx))
                .child(scroll_view(items(100..105, cx)).height(Length::Fixed(100.0)))
                .child(items(10..20, cx))
        } else {
            items(0..self.count, cx)
        };
        column()
            .child(scroll_view(content).height(Length::Fixed(200.0)))
            .child(button("After").on_click(cx.message(ScrollerMessage::Click(99))))
            .into()
    }
}

fn scroller(nested: bool) -> Harness<Scroller> {
    Harness::new(Scroller {
        nested,
        count: 20,
        clicks: Vec::new(),
    })
    .size(300.0, 300.0)
}

fn inner_view() -> Query {
    Query::role(Role::ScrollView).inside(Query::role(Role::ScrollView))
}

fn fixed_view() -> ScrollView {
    let items =
        column().children((0..10).map(|i| button(format!("Item {i}")).height(Length::Fixed(40.0))));
    scroll_view(items).height(Length::Fixed(240.0))
}

#[test]
fn an_unreachable_view_keeps_its_position() {
    let mut ui = app(|_| {
        column()
            .child(button("Before").height(Length::Fixed(200.0)))
            .child(fixed_view())
            .into()
    })
    .size(320.0, 160.0);
    ui.focus(Query::name("Item 2").and(Query::role(Role::Button)));
    assert_eq!(focused(&ui), "Item 2");
    assert_eq!(ui.focused().unwrap().bounds().top, 280.0);
}

#[test]
fn outer_view_only_reveals_what_the_inner_view_can_paint() {
    let mut ui = app(|_| {
        let inner =
            scroll_view(button("Tall").height(Length::Fixed(120.0))).height(Length::Fixed(80.0));
        let items = column()
            .child(button("Before").height(Length::Fixed(120.0)))
            .child(inner)
            .child(button("After").height(Length::Fixed(200.0)));
        column()
            .child(scroll_view(items).height(Length::Fixed(300.0)))
            .into()
    })
    .size(320.0, 200.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Tall");
    assert_eq!(ui.find(inner_view()).bounds().top, 120.0);
}

fn hidden_button() -> Stack {
    column()
        .height(Length::Fixed(120.0))
        .child(label("Spacer").height(Length::Fixed(80.0)))
        .child(button("Target").height(Length::Fixed(40.0)))
}

#[test]
fn tab_does_not_scroll_to_content_clipped_by_a_fixed_row() {
    fn view(child: impl Into<Element>) -> Element {
        let items = column()
            .child(button("Before").height(Length::Fixed(120.0)))
            .child(row().height(Length::Fixed(80.0)).child(child))
            .child(button("After").height(Length::Fixed(200.0)));
        column()
            .child(scroll_view(items).height(Length::Fixed(300.0)))
            .into()
    }

    for (ui, visible) in [
        (
            app(|_| view(button("Target").height(Length::Fixed(120.0)))),
            true,
        ),
        (app(|_| view(hidden_button())), false),
    ] {
        let mut ui = ui.size(320.0, 200.0);
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "Target");
        assert_eq!(ui.focused().unwrap().is_visible(), visible);
        assert_eq!(ui.find(Query::name("Before")).bounds().top, 0.0);
    }
}

#[test]
fn a_header_does_not_reveal_a_button_hidden_by_its_slot_or_band() {
    fn view(cx: &mut ViewContext<App>, header: Stack, height: f32) -> Element {
        let list = cx
            .list(0, 40.0, |_, _, _| column().into())
            .header(header)
            .height(Length::Fixed(height));
        scroll_view(
            column()
                .child(button("Before").height(Length::Fixed(200.0)))
                .child(list),
        )
        .into()
    }
    for ui in [
        app(|cx| {
            view(
                cx,
                row().height(Length::Fixed(80.0)).child(hidden_button()),
                240.0,
            )
        }),
        app(|cx| view(cx, hidden_button(), 80.0)),
    ] {
        let mut ui = ui.size(320.0, 160.0);
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "Target");
        assert!(!ui.focused().unwrap().is_visible());
        assert_eq!(ui.find(Query::name("Before")).bounds().top, 0.0);
    }
}

fn fixed_list(cx: &mut ViewContext<App>, selected: usize) -> List {
    cx.list(20, 40.0, |_, i, _| {
        label(format!("Row {i}")).key(i + 1).into()
    })
    .selected(Some(selected))
    .height(Length::Fixed(240.0))
}

fn clipped_list<const ROW: usize>() -> Harness<App> {
    app(|cx| {
        column()
            .child(button("Before").height(Length::Fixed(40.0)))
            .child(fixed_list(cx, ROW))
            .into()
    })
    .size(320.0, 120.0)
}

#[test]
fn a_row_beyond_the_scroll_range_of_a_clipped_list_cannot_move_it() {
    let mut ui = clipped_list::<19>();
    let first = ui.find(Query::role(Role::ListItem).and(Query::name("Row 0")));
    ui.key(VirtualKey::Tab);
    assert!(ui.try_find(&first).is_some_and(|row| row.is_visible()));
}

#[test]
fn entering_a_list_stops_an_outer_glide_away_from_the_selected_row() {
    let mut ui = app(|cx| {
        scroll_view(
            column()
                .child(button("Before").height(Length::Fixed(40.0)))
                .child(fixed_list(cx, 1))
                .child(button("After").height(Length::Fixed(200.0))),
        )
        .into()
    })
    .size(320.0, 160.0);
    ui.set_animate(true);
    ui.wheel(Query::name("Before"), -3.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Row 1");
    assert!(ui.focused().unwrap().is_visible());
    ui.advance(Duration::from_secs(1));
    assert!(ui.focused().unwrap().is_visible());
}

#[test]
fn a_list_glide_cannot_undo_a_reveal_in_an_outer_view() {
    let mut ui = app(|cx| {
        column()
            .child(button("Before"))
            .child(scroll_view(fixed_list(cx, 4)).height(Length::Fixed(80.0)))
            .into()
    });
    ui.set_animate(true);
    ui.wheel(Query::name("Row 0"), -1.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Row 4");
    assert!(ui.focused().unwrap().is_visible());
    ui.advance(Duration::from_secs(1));
    assert!(ui.focused().unwrap().is_visible());
}

#[test]
fn focusing_a_row_reveals_it_instead_of_the_previous_selection() {
    let mut ui = app(|cx| {
        let rows = fixed_list(cx, 4).on_select(cx.callback(|i| i as u32));
        column()
            .child(button("Before").height(Length::Fixed(40.0)))
            .child(scroll_view(rows).height(Length::Fixed(80.0)))
            .into()
    });
    let first = ui.find(Query::role(Role::ListItem).and(Query::name("Row 0")));
    assert!(first.is_visible());
    ui.focus(&first);
    assert_eq!(ui.component().clicks, [0]);
    assert!(ui.find(&first).is_visible());
}

#[test]
fn entering_a_clipped_list_reveals_its_selected_row() {
    let mut ui = clipped_list::<4>();
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Row 4");
    assert!(ui.focused().unwrap().is_visible());
}

#[test]
fn tab_reveals_the_button_in_the_visible_part_of_a_fixed_view() {
    let mut ui = app(|_| row().padding(40.0).child(fixed_view()).into()).size(320.0, 160.0);
    for _ in 0..4 {
        ui.key(VirtualKey::Tab);
    }
    let item = ui.focused().unwrap();
    assert_eq!(focused(&ui), "Item 4");
    assert!(
        item.is_visible() && item.bounds().bottom <= 120.0,
        "{:?}",
        item.bounds()
    );
}

fn spanning_button(animate: bool, lines: f32) -> Harness<App> {
    let mut ui = app(|_| {
        let strip = row()
            .child(button("Target").width(Length::Fixed(240.0)))
            .child(button("Other").width(Length::Fixed(600.0)));
        column()
            .child(button("Before").height(Length::Fixed(40.0)))
            .child(
                scroll_view(strip)
                    .horizontal(true)
                    .height(Length::Fixed(100.0)),
            )
            .into()
    })
    .size(160.0, 160.0);
    ui.set_animate(animate);
    ui.pointer(Pointer::Wheel {
        at: Vector2::new(50.0, 75.0),
        amount: WheelAmount::Lines(lines),
        horizontal: true,
    });
    ui
}

#[test]
fn tab_leaves_a_button_spanning_the_view_at_a_fractional_offset() {
    let mut ui = spanning_button(false, -80.2 / 16.0);
    let bounds = ui
        .find(Query::role(Role::Button).and(Query::name("Target")))
        .bounds();
    assert_eq!(bounds.right, 160.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().bounds(), bounds);
}

#[test]
fn tab_stops_a_horizontal_glide_without_realigning_a_spanning_button() {
    let mut ui = spanning_button(true, -16.0);
    let target = ui.find(Query::role(Role::Button).and(Query::name("Target")));
    let bounds = target.bounds();
    assert!(bounds.left < 0.0 && bounds.right >= 160.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Target");
    assert_eq!(ui.focused().unwrap().bounds(), bounds);
    ui.advance(Duration::from_secs(1));
    assert_eq!(ui.focused().unwrap().bounds(), bounds);
}

#[test]
fn a_vertical_parent_does_not_hide_a_horizontal_reveal() {
    let mut ui = app(|_| {
        let strip = row()
            .roving_axis(Roving::Focus)
            .children((0..8).map(|i| button(format!("Tab {i}")).width(Length::Fixed(80.0))));
        scroll_view(
            scroll_view(strip)
                .horizontal(true)
                .width(Length::Fixed(320.0)),
        )
        .into()
    })
    .size(160.0, 160.0);
    for _ in 0..3 {
        ui.key(VirtualKey::Right);
    }
    let tab = ui.focused().unwrap();
    assert_eq!(focused(&ui), "Tab 3");
    assert!(
        tab.is_visible() && tab.bounds().right <= 160.0,
        "{:?}",
        tab.bounds()
    );
}

/// How far the outer scroll view, at the top of the window, has scrolled, and the inner one if
/// nested.
fn offsets(harness: &Harness<Scroller>) -> Vec<f32> {
    let mut offsets = vec![-harness.find(Query::name("Item 0")).bounds().top];
    if harness.component().nested {
        let inner = harness.find(inner_view()).bounds().top;
        offsets.push(inner - harness.find(Query::name("Item 100")).bounds().top);
    }
    offsets
}

#[test]
fn scroll_view_scrolls_by_wheel_and_keeps_its_offset_within_the_content() {
    let mut harness = scroller(false);
    harness.click(Query::name("After"));
    assert_eq!(harness.component().clicks, [99]);

    // One notch is three lines of 16 DIPs.
    harness.wheel(Query::name("Item 3"), -1.0);
    assert_eq!(offsets(&harness), [48.0]);
    harness.click(Query::name("Item 3"));
    assert_eq!(harness.component().clicks, [99, 3]);

    harness.wheel(Query::name("Item 3"), -100.0);
    assert_eq!(offsets(&harness), [600.0]);
    assert_eq!(harness.find(Query::name("Item 19")).bounds().bottom, 200.0);

    // Removing content keeps the offset within the shorter content.
    harness.send(ScrollerMessage::Count(10));
    assert_eq!(offsets(&harness), [200.0]);
}

#[test]
fn a_wheel_turned_back_during_a_glide_past_the_end_starts_from_the_end() {
    let mut harness = scroller(false);
    harness.set_animate(true);
    let wheel = |harness: &mut Harness<Scroller>, notches: f32| {
        harness.pointer(Pointer::Wheel {
            at: Vector2::new(100.0, 100.0),
            amount: WheelAmount::Lines(notches * 3.0),
            horizontal: false,
        });
    };

    // The glide heads for the end, 600, however far the wheel turns.
    wheel(&mut harness, -100.0);
    wheel(&mut harness, 1.0);
    harness.advance(Duration::from_secs(1));
    assert_eq!(offsets(&harness), [552.0]);
}

#[test]
fn keyboard_focus_scrolls_into_view() {
    let mut harness = scroller(false);
    assert_eq!(focused(&harness), "Item 0");
    for _ in 0..5 {
        harness.key(VirtualKey::Tab);
    }
    assert_eq!(focused(&harness), "Item 5");
    assert_eq!(offsets(&harness), [40.0]);

    // Wrapping from the button after the view back to the first item.
    for _ in 0..15 {
        harness.key(VirtualKey::Tab);
    }
    assert_eq!(focused(&harness), "After");
    assert_eq!(offsets(&harness), [600.0]);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 0");
    assert_eq!(offsets(&harness), [0.0]);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 1");
    assert_eq!(offsets(&harness), [0.0]);
}

#[test]
fn keyboard_focus_scrolls_nested_views_innermost_first() {
    let mut harness = scroller(true);
    // The inner view spans 400 to 500 in the outer content. Its last item is at 160 to 200
    // in its own content, so it scrolls by 100 and the outer view then shows 300 to 500.
    for _ in 0..14 {
        harness.key(VirtualKey::Tab);
    }
    assert_eq!(focused(&harness), "Item 104");
    assert_eq!(offsets(&harness), [300.0, 100.0]);
}

#[test]
fn wheel_passes_to_the_outer_view_at_the_inner_end() {
    let mut harness = scroller(true);
    // At outer offset 384, the 100-pixel inner view spans 16 to 116 of the outer view.
    harness.wheel(Query::name("Item 3"), -8.0);
    assert_eq!(offsets(&harness), [384.0, 0.0]);

    // The inner view is at its start, so scrolling up over it moves the outer view.
    harness.wheel(inner_view(), 1.0 / 3.0);
    assert_eq!(offsets(&harness), [368.0, 0.0]);
    harness.wheel(inner_view(), -1.0 / 3.0);
    assert_eq!(offsets(&harness), [368.0, 16.0]);
}
