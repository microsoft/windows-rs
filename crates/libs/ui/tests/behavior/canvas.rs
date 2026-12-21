use super::*;
use std::cell::RefCell;
use windows_ui::canvas::canvas;

/// A canvas below padding that can push it out of the window.
struct Scene {
    log: Rc<RefCell<Vec<bool>>>,
    padding: f32,
}

impl Component for Scene {
    type Message = f32;

    fn update(&mut self, padding: f32, _: &mut Context<Self>) {
        self.padding = padding;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let log = Rc::clone(&self.log);
        column()
            .padding(self.padding)
            .align(Align::Start)
            .child(
                canvas(move |ctx| {
                    log.borrow_mut().push(ctx.surface_changed());
                    Ok(())
                })
                .height(Length::Fixed(100.0))
                .width(Length::Fixed(100.0)),
            )
            .into()
    }
}

#[test]
fn a_canvas_keeps_its_surface_while_out_of_view() {
    let log = Rc::default();
    let mut harness = Harness::new(Scene {
        log: Rc::clone(&log),
        padding: 50.0,
    })
    .size(300.0, 300.0);
    harness.send(400.0);
    harness.send(50.0);
    assert_eq!(*log.borrow(), [true, false]);
}
