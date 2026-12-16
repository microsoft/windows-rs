use super::*;

pub(super) struct Scroller {
    nested: bool,
    count: usize,
    clicks: Vec<usize>,
}

#[derive(Clone)]
pub(super) enum ScrollerMessage {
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
        let items = |range: Range<usize>, cx: &mut ViewContext<Self>| {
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

pub(super) fn scroller(nested: bool) -> Ui<Scroller> {
    let mut ui = new_ui(Scroller {
        nested,
        count: 20,
        clicks: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

pub(super) fn offsets(ui: &Ui<Scroller>) -> Vec<f64> {
    let mut offsets = Vec::new();
    ui.root(MAIN).visit(&mut |node| {
        if let NodeKind::Scroll(scroll) = &node.kind {
            offsets.push(scroll.offset);
        }
    });
    offsets
}

#[test]
fn scroll_view_clips_content_and_input_follows_the_submitted_offset() {
    let mut ui = scroller(false);

    // Items 5 and 6 are laid out under and below the button that follows the view, but clipped.
    click_at(&mut ui, Vector2::new(50.0, 210.0));
    click_at(&mut ui, Vector2::new(50.0, 250.0));
    assert_eq!(ui.component().clicks, [99]);

    wheel_at(&mut ui, Vector2::new(50.0, 100.0), -3.0);
    assert_eq!(offsets(&ui), [3.0 * theme::SCROLL_LINE as f64]);
    click_at(&mut ui, Vector2::new(50.0, 100.0));
    assert_eq!(ui.component().clicks, [99, 3]);

    wheel_at(&mut ui, Vector2::new(50.0, 100.0), -100.0);
    assert_eq!(offsets(&ui), [600.0]);

    // Removing content keeps the offset within the shorter content.
    ui.queue(ScrollerMessage::Count(10));
    ui.update();
    ui.prepare();
    assert_eq!(offsets(&ui), [200.0]);
}

#[test]
fn keyboard_focus_scrolls_into_view() {
    let mut ui = scroller(false);
    for _ in 0..6 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [40.0]);

    // Wrapping from the button after the view back to the first item.
    for _ in 0..15 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [600.0]);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    ui.prepare();
    assert_eq!(offsets(&ui), [0.0]);
}

#[test]
fn keyboard_focus_scrolls_nested_views_innermost_first() {
    let mut ui = scroller(true);
    // The inner view spans 400 to 500 in the outer content. Its last item is at 160 to 200
    // in its own content, so it scrolls by 100 and the outer view then shows 300 to 500.
    for _ in 0..15 {
        key(&mut ui, VirtualKey::Tab, false);
    }
    ui.prepare();
    assert_eq!(offsets(&ui), [300.0, 100.0]);
}

#[test]
fn scroll_view_scrollbar_pages_and_drags() {
    let mut ui = scroller(false);
    // The 50-pixel thumb starts at the top of the 200-pixel track.
    click_at(&mut ui, Vector2::new(295.0, 190.0));
    present(&mut ui);
    assert_eq!(offsets(&ui), [200.0]);

    // At offset 200, the thumb spans 50 to 100. Each move lays out again.
    send(&mut ui, down(Vector2::new(295.0, 60.0)));
    send(&mut ui, Event::PointerMove(Vector2::new(295.0, 85.0)));
    ui.prepare();
    assert_eq!(offsets(&ui), [300.0]);
    send(&mut ui, Event::PointerMove(Vector2::new(295.0, 160.0)));
    send(&mut ui, Event::PointerUp(Vector2::new(295.0, 160.0)));
    ui.prepare();
    assert_eq!(offsets(&ui), [600.0]);
    assert!(ui.component().clicks.is_empty());
    assert_eq!(ui.window(MAIN).input.focused(), None);
}

#[test]
fn wheel_passes_to_the_outer_view_at_the_inner_end() {
    let mut ui = scroller(true);
    // At outer offset 400, the 100-pixel inner view fills the top half of the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 150.0), -25.0);
    assert_eq!(offsets(&ui), [400.0, 0.0]);

    // The inner view is at its start, so scrolling up over it moves the outer view.
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), 1.0);
    assert_eq!(offsets(&ui), [384.0, 0.0]);
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), -1.0);
    assert_eq!(offsets(&ui), [384.0, 16.0]);
}
