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

    fn update(&mut self, message: ScrollerMessage, _: &Context<Self>) {
        match message {
            ScrollerMessage::Click(item) => self.clicks.push(item),
            ScrollerMessage::Count(count) => self.count = count,
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let items = |range: std::ops::Range<usize>, cx: &ViewContext<Self>| {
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
fn an_outer_view_uses_the_lists_placed_row_edge() {
    let mut ui = app(|cx| {
        let list = cx
            .list(10, 50.0, |_, i, _| {
                column()
                    .child(button(format!("Item {i}")).height(Length::Fill(1.0)))
                    .into()
            })
            .height(Length::Fixed(100.0));
        scroll_view(
            column()
                .child(button("Before").height(Length::Fixed(39.0)))
                .child(list)
                .child(column().height(Length::Fixed(100.0))),
        )
        .into()
    })
    .size(300.0, 100.0);
    ui.pointer(Pointer::Wheel {
        at: Vector2::new(50.0, 60.0),
        amount: WheelAmount::Lines(-0.01),
        horizontal: false,
    });
    let item = Query::role(Role::Button).and(Query::name("Item 1"));
    assert_eq!(ui.find(item.clone()).bounds().bottom, 139.0);
    ui.focus(item);
    assert_eq!(ui.focused().unwrap().bounds().bottom, 100.0);
}

#[test]
fn moving_a_view_preserves_its_childs_pixel_alignment() {
    let mut ui = app(|_| {
        let inner = scroll_view(
            column()
                .child(button("Target").height(Length::Fixed(100.0)))
                .child(column().height(Length::Fixed(100.0))),
        )
        .height(Length::Fixed(100.0));
        scroll_view(
            column()
                .child(button("Before").height(Length::Fixed(40.0)))
                .child(inner),
        )
        .into()
    })
    .size(300.0, 100.0);
    ui.wheel(Query::name("Target"), -0.5 / 48.0);
    assert_eq!(ui.find(Query::name("Target")).bounds().top, 40.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Target");
    let bounds = ui.focused().unwrap().bounds();
    assert_eq!((bounds.top, bounds.bottom), (0.0, 100.0));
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
fn following_the_end_stops_when_reading_history_and_resumes_at_the_bottom() {
    struct Log(usize);

    impl Component for Log {
        type Message = usize;

        fn update(&mut self, count: usize, _: &Context<Self>) {
            self.0 = count;
        }

        fn view(&self, _: &ViewContext<Self>) -> Element {
            scroll_view(column().children(
                (0..self.0).map(|i| label(format!("Line {i}")).height(Length::Fixed(40.0))),
            ))
            .follow_end(true)
            .height(Length::Fill(1.0))
            .into()
        }
    }

    let mut ui = Harness::new(Log(100));
    let last = |ui: &Harness<Log>| {
        ui.find(Query::name(&format!("Line {}", ui.component().0 - 1)))
            .bounds()
            .bottom
    };
    assert_eq!(last(&ui), 600.0);
    ui.send(101);
    assert_eq!(last(&ui), 600.0);
    ui.wheel(Query::role(Role::ScrollView), 3.0);
    let before = ui.find(Query::name("Line 90")).bounds();
    assert!(before.top > 200.0);
    ui.send(102);
    assert_eq!(ui.find(Query::name("Line 90")).bounds(), before);
    ui.set_animate(true);
    ui.wheel(Query::role(Role::ScrollView), -100.0);
    ui.send(103);
    ui.advance(Duration::from_secs(1));
    assert_eq!(last(&ui), 600.0);
    ui = ui.size(400.0, 300.0);
    assert_eq!(last(&ui), 300.0);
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
fn a_temporary_resize_does_not_shorten_an_ordinary_wheel_glide() {
    let mut ui = scroller(false);
    ui.set_animate(true);
    ui.wheel(Query::name("Item 3"), -10.0);
    ui.send(ScrollerMessage::Count(10));
    ui.send(ScrollerMessage::Count(20));
    ui.advance(Duration::from_secs(1));
    assert_eq!(offsets(&ui), [480.0]);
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
