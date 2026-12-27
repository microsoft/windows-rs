//! Painting of content scrolled out of view, checked with the internal `animating` state and
//! windows resized to no area, which the public testing harness cannot reach. The rest are in
//! `tests/behavior/cull.rs`.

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
    assert!(!ui.animating());
    ui.tick(at(1300));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(195.0, 10.0));
    ui.tick(at(1400));
    assert_eq!(colors(&mut ui, [(50, 20)]), [[255, 0, 0]]);
    assert!(!ui.animating());
}

/// A canvas that records whether each redraw had a new surface.
struct Recorded(Rc<RefCell<Vec<bool>>>);

impl Component for Recorded {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let changes = Rc::clone(&self.0);
        scrolled(
            crate::canvas::canvas(move |cx| {
                changes.borrow_mut().push(cx.surface_changed());
                Ok(())
            })
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0)),
        )
    }
}

#[test]
fn a_canvas_keeps_its_surface_while_it_is_scrolled_out_of_view() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut ui = new_ui(Recorded(Rc::clone(&changes)));
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let images = Images::default();
    let render = |ui: &mut Ui<Recorded>| {
        // A new view redraws the canvas if it is visible.
        ui.queue(());
        ui.update();
        target
            .draw(|session| {
                Direct2D::draw(session, &device, &images, |surface| ui.paint(MAIN, surface))
            })
            .unwrap();
        ui.submitted(MAIN);
    };
    render(&mut ui);
    click_at(&mut ui, Vector2::new(195.0, 190.0));
    render(&mut ui);
    assert_eq!(*changes.borrow(), [true]);
    click_at(&mut ui, Vector2::new(195.0, 10.0));
    render(&mut ui);
    assert_eq!(*changes.borrow(), [true, false]);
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
