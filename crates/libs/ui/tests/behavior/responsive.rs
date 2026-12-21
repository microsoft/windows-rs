use super::popup::{anchor, open};
use super::*;
use std::cell::RefCell;

/// A header above content built for the rest of the window, with a keyed button named by the
/// size and a popup the application declares.
struct Board {
    builds: Rc<RefCell<Vec<Vector2>>>,
    open: bool,
}

impl Component for Board {
    type Message = bool;

    fn update(&mut self, open: bool, _: &mut Context<Self>) {
        self.open = open;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let builds = Rc::clone(&self.builds);
        column()
            .child(label("Header").height(Length::Fixed(40.0)))
            .child(
                cx.responsive(move |this: &Self, size, cx| {
                    builds.borrow_mut().push(size);
                    column()
                        .child(button(format!("{}x{}", size.x, size.y)).key(1u64))
                        .child(
                            popup(anchor(), button("Inside"))
                                .key(2u64)
                                .open(this.open, cx.callback(|open| open)),
                        )
                        .into()
                })
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0)),
            )
            .into()
    }
}

/// A board in a 300 by 300 window, and the sizes its content was built for.
fn board() -> (Harness<Board>, Rc<RefCell<Vec<Vector2>>>) {
    let builds = Rc::default();
    let harness = Harness::new(Board {
        builds: Rc::clone(&builds),
        open: false,
    })
    .size(300.0, 300.0);
    (harness, builds)
}

#[test]
fn responsive_content_is_built_for_the_size_it_is_given() {
    let (harness, builds) = board();
    // Once for the harness's first size, and once for the new one.
    assert_eq!(
        *builds.borrow(),
        [Vector2::new(800.0, 560.0), Vector2::new(300.0, 260.0)]
    );

    // Layout without a new view or size, as at another scale, does not build it again.
    let harness = harness.scale(2.0);
    assert_eq!(builds.borrow().len(), 2);

    let mut harness = harness.size(400.0, 200.0);
    assert_eq!(builds.borrow()[2..], [Vector2::new(400.0, 160.0)]);

    // A new view builds it once, at the same size.
    harness.send(false);
    assert_eq!(builds.borrow()[3..], [Vector2::new(400.0, 160.0)]);
}

#[test]
fn responsive_content_keeps_its_state_when_the_size_changes() {
    let (harness, _) = board();
    let button = harness.focused().unwrap();
    assert_eq!(button.name(), "300x260");

    let harness = harness.size(400.0, 200.0);
    let focused = harness.focused().unwrap();
    assert_eq!(focused.name(), "400x160");
    assert!(harness.find(&button).is_focused());
}

#[test]
fn responsive_content_opens_the_popups_it_declares() {
    let (mut harness, _) = board();
    harness.send(true);
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Inside");
}

#[test]
fn responsive_content_focuses_a_popup_the_user_opens() {
    let mut harness = app(|cx| {
        cx.responsive(|_: &App, _, _| popup(anchor(), button("Inside")).into())
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
    });
    harness.click(Query::name("Open"));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Inside");
}
