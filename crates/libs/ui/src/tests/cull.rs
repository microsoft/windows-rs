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

fn scroll_to(ui: &mut Ui<impl Component>, offset: f32) {
    wheel_at(ui, Vector2::new(50.0, 100.0), -offset / theme::SCROLL_LINE);
}

#[test]
fn a_focus_ring_paints_where_its_element_is_scrolled_out() {
    // The column ends where the button does, so only the button's ring reaches the view.
    let mut ui = fixed(|_| {
        scrolled(
            column().child(
                button("A")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            ),
        )
    });
    ui.set_scale(MAIN, 1.25);
    present(&mut ui);
    send(&mut ui, Event::FocusIn);
    key(&mut ui, VirtualKey::Tab, false);
    // The button ends 3 pixels (2.4) above the view; its ring reaches 3 beyond it, partly
    // covering the first pixel row.
    scroll_to(&mut ui, 42.4);
    let [ring, below] = colors(&mut ui, [(50, 0), (50, 5)]);
    assert_eq!(below, [0xF3; 3]);
    assert!(ring[0] < 0xF3 - 0x40, "{ring:?}");
}

#[test]
fn a_shadow_paints_where_its_stack_is_scrolled_out() {
    let mut ui = fixed(|_| {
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
    present(&mut ui);
    // The stack ends 10 above the view and its key shadow, 8 lower, ends 2 above it: only the
    // shadow's blur reaches the view.
    scroll_to(&mut ui, 50.0);
    let [shadow, away] = colors(&mut ui, [(50, 0), (50, 100)]);
    assert_eq!(away, [0xF3; 3]);
    assert!(shadow[0] < 0xF3 - 4, "{shadow:?}");
}

#[test]
fn a_stack_shows_its_end_state_when_it_scrolls_back_into_view() {
    let mut ui = fixed(|_| {
        scrolled(
            row()
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .style(Style::new().fill(Color::rgb(255, 0, 0)))
                .hover(Style::new().fill(Color::rgb(0, 0, 255)))
                .on_click(Callback::new(|()| {})),
        )
    });
    ui.set_animate(true);
    ui.tick(at(1000));
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 20.0)));
    ui.tick(at(1000));
    present(&mut ui);
    ui.tick(at(1100));
    assert_eq!(colors(&mut ui, [(50, 20)]), [[0, 0, 255]]);

    // Paging moves at once. The pointer leaves the stack while it is out of view, long enough
    // for a fade to have ended, so it returns at rest, as WinUI shows it.
    click_at(&mut ui, Vector2::new(195.0, 190.0));
    ui.tick(at(1200));
    present(&mut ui);
    ui.tick(at(1300));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(195.0, 10.0));
    ui.tick(at(1400));
    assert_eq!(colors(&mut ui, [(50, 20)]), [[255, 0, 0]]);
    assert!(!ui.animating());
}

#[test]
fn a_stack_shows_its_end_state_after_its_window_had_no_area() {
    let mut ui = fixed(|_| {
        row()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0))
            .style(Style::new().fill(Color::rgb(255, 0, 0)))
            .hover(Style::new().fill(Color::rgb(0, 0, 255)))
            .on_click(Callback::new(|()| {}))
            .into()
    });
    ui.set_animate(true);
    ui.tick(at(1000));
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 20.0)));
    ui.tick(at(1000));
    present(&mut ui);
    ui.tick(at(1100));
    assert_eq!(colors(&mut ui, [(50, 20)]), [[0, 0, 255]]);

    // Minimized, the window paints an empty frame while the pointer leaves.
    ui.resize(MAIN, Vector2::zero());
    present(&mut ui);
    send(&mut ui, Event::PointerLeave);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui.tick(at(1200));
    assert_eq!(colors(&mut ui, [(50, 20)]), [[255, 0, 0]]);
    assert!(!ui.animating());
}
