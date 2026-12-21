use super::*;

/// A 200-pixel scroll view at the top of the window holding `first`, then filler to scroll past.
fn scrolled(first: impl Into<Element>) -> Element {
    column()
        .align(Align::Start)
        .child(
            scroll_view(
                column()
                    .align(Align::Start)
                    .child(first)
                    .child(column().height(Length::Fixed(600.0))),
            )
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(200.0)),
        )
        .into()
}

/// Scrolls the view down by `offset`, a fraction of its 200-pixel page.
fn scroll_to<C: Component>(harness: &mut Harness<C>, offset: f32) {
    harness.pointer(Pointer::Wheel {
        at: Vector2::new(50.0, 100.0),
        amount: WheelAmount::Pages(-offset / 200.0),
        horizontal: false,
    });
}

#[test]
fn a_focus_ring_paints_where_its_element_is_scrolled_out() {
    // The column ends where the button does, so only the button's ring reaches the view.
    let mut harness = flag(|_| {
        scrolled(
            column().child(
                button("A")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            ),
        )
    })
    .scale(1.25);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "A");
    // The button ends 3 pixels (2.4) above the view; its ring reaches 3 beyond it, partly
    // covering the first pixel row.
    scroll_to(&mut harness, 42.4);
    let screenshot = harness.screenshot();
    let (ring, below) = (screenshot.pixel(50, 0), screenshot.pixel(50, 5));
    assert_eq!(below, [0xF3; 3]);
    assert!(ring[0] < 0xF3 - 0x40, "{ring:?}");
}

#[test]
fn a_shadow_paints_where_its_stack_is_scrolled_out() {
    let mut harness = flag(|_| {
        scrolled(
            column().child(
                column()
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .style(Style::new().fill(Color::Surface))
                    .elevation(16.0),
            ),
        )
    });
    // The stack ends 10 above the view and its key shadow, 8 lower, ends 2 above it: only the
    // shadow's blur reaches the view.
    scroll_to(&mut harness, 50.0);
    let screenshot = harness.screenshot();
    let (shadow, away) = (screenshot.pixel(50, 0), screenshot.pixel(50, 100));
    assert_eq!(away, [0xF3; 3]);
    assert!(shadow[0] < 0xF3 - 4, "{shadow:?}");
}
