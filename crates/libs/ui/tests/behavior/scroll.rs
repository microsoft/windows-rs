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
fn shrinking_a_strip_keeps_the_visible_keyboard_target_in_view() {
    let mut ui = app(|_| {
        scroll_view(row().roving_axis(Roving::Focus).children(
            ["First", "Middle", "Last"].map(|name| button(name).width(Length::Fixed(80.0))),
        ))
        .horizontal(true)
        .into()
    });
    ui.key(VirtualKey::End);
    assert_eq!(focused(&ui), "Last");
    for width in [220.0, 120.0] {
        ui = ui.size(width, 100.0);
        let last = ui.focused().unwrap();
        assert_eq!(last.name(), "Last");
        assert!(last.is_visible() && last.bounds().right <= width);
    }
}

#[test]
fn tab_reveals_the_next_link_in_the_same_label() {
    let mut ui = app(|_| {
        let link = |name| span(name).on_click(Callback::new(|()| {}));
        scroll_view(
            column().child(button("Before")).child(
                label("")
                    .span(link("Start"))
                    .span("\none\ntwo\nthree\nfour\nfive\nsix\nseven\n")
                    .span(link("End"))
                    .wrap(),
            ),
        )
        .into()
    })
    .size(240.0, 80.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Start");
    ui.key(VirtualKey::Tab);
    let link = ui.focused().unwrap();
    assert_eq!(link.name(), "End");
    assert!(link.is_visible() && link.bounds().bottom <= 80.0);
}

#[test]
fn shrinking_keeps_the_focused_link_in_a_tall_label_visible() {
    let mut ui = app(|_| {
        scroll_view(
            column().child(button("Before")).child(
                label("one\ntwo\nthree\nfour\nfive\nsix\nseven\n")
                    .span(span("Help").on_click(Callback::new(|()| {})))
                    .wrap(),
            ),
        )
        .into()
    });
    ui.key(VirtualKey::Tab);
    let link = ui.focused().unwrap();
    assert_eq!(link.name(), "Help");
    assert!(link.is_visible() && link.bounds().top > 80.0);
    ui = ui.size(240.0, 80.0);
    let link = ui.focused().unwrap();
    assert!(link.is_visible() && link.bounds().bottom <= 80.0);
}

#[test]
fn successive_resizes_keep_the_whole_link_in_view_at_the_pixel_boundary() {
    for scale in [1.0, 1.25, 1.5] {
        let mut ui = app(|_| {
            scroll_view(
                column().child(button("Before")).child(
                    label("one\ntwo\nthree\nfour\nfive\nsix\nseven\n")
                        .span(span("Help").on_click(Callback::new(|()| {})))
                        .span("\nmore")
                        .wrap(),
                ),
            )
            .into()
        })
        .scale(scale);
        ui.key(VirtualKey::Tab);
        for height in [80.0, 64.0] {
            ui = ui.size(240.0, height);
            let link = ui.focused().unwrap();
            assert_eq!(link.name(), "Help");
            assert!(link.bounds().top >= 0.0 && link.bounds().bottom <= height);
        }
    }
}

#[test]
fn shrinking_does_not_scroll_a_visible_link_back_to_the_start_of_its_label() {
    let mut ui = app(|_| {
        scroll_view(
            column()
                .child(button("Before"))
                .child(
                    label("one\ntwo\nthree\nfour\nfive\nsix\nseven\n")
                        .span(span("Help").on_click(Callback::new(|()| {})))
                        .wrap(),
                )
                .child(row().height(Length::Fixed(400.0))),
        )
        .id("view")
        .into()
    })
    .size(240.0, 300.0);
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Help");
    ui.wheel(Query::id("view"), -2.0);
    ui.advance(Duration::from_secs(1));
    let before = ui.focused().unwrap().bounds();
    assert!(before.top >= 0.0 && before.bottom < 250.0);
    ui = ui.size(240.0, 250.0);
    assert_eq!(ui.focused().unwrap().bounds(), before);
}

#[test]
fn shrinking_does_not_undo_scrolling_away_from_keyboard_focus() {
    let mut ui = app(|_| {
        scroll_view(
            column()
                .children((0..20).map(|i| button(format!("Item {i}")).height(Length::Fixed(40.0)))),
        )
        .id("view")
        .into()
    });
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Item 1");
    ui.wheel(Query::id("view"), -4.0);
    ui.advance(Duration::from_secs(1));
    let top = ui.focused().unwrap().bounds().top;
    assert!(top < -40.0);
    ui = ui.size(260.0, 180.0);
    assert_eq!(ui.focused().unwrap().bounds().top, top);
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
