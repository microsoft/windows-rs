//! Scroll view tests that need arbitrary points or internal state. The rest are in
//! `tests/behavior/scroll.rs`.

use super::*;

pub(super) struct Scroller {
    nested: bool,
    count: usize,
    clicks: Vec<usize>,
}

#[derive(Clone)]
pub(super) enum ScrollerMessage {
    Click(usize),
}

impl Component for Scroller {
    type Message = ScrollerMessage;

    fn update(&mut self, message: ScrollerMessage, _: &Context<Self>) {
        let ScrollerMessage::Click(item) = message;
        self.clicks.push(item);
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let items = |range: Range<usize>, cx: &ViewContext<Self>| {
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
        if let NodeKind::Scroll(view) = &node.kind {
            offsets.push(view.scroll.offset);
        }
    });
    offsets
}

#[test]
fn the_first_paint_shows_the_measured_end_not_the_estimate() {
    struct Log;
    impl Layout for Log {
        type Child = ();

        fn measure(&mut self, width: f32, _: &mut Measure) -> Vector2 {
            Vector2::new(width, 900.0)
        }

        fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
            children.revise_height(1000.0, 0.0);
            children.place(0, Rect::new(0.0, 960.0, size.x, 1000.0));
        }
    }

    let mut ui = fixed(|_| {
        let last = row().style(Style::new().fill(Color::rgb(255, 0, 0)));
        scroll_view(panel(Log).child(last))
            .height(Length::Fill(1.0))
            .follow_end(true)
            .into()
    });
    let [above, inside] = colors(&mut ui, [(50, 250), (50, 290)]);
    assert_ne!(above, [255, 0, 0]);
    assert_eq!(inside, [255, 0, 0]);
}

#[test]
fn scroll_view_clips_input_to_its_bounds() {
    let mut ui = scroller(false);

    // Items 5 and 6 are laid out under and below the button that follows the view, but clipped.
    click_at(&mut ui, Vector2::new(50.0, 210.0));
    click_at(&mut ui, Vector2::new(50.0, 250.0));
    assert_eq!(ui.component().clicks, [99]);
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
