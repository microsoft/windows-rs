use super::*;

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

fn board() -> (Ui<Board>, Rc<RefCell<Vec<Vector2>>>) {
    let builds = Rc::default();
    let mut ui = new_ui(Board {
        builds: Rc::clone(&builds),
        open: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    (ui, builds)
}

fn focused(ui: &Ui<Board>) -> Option<(NodeId, String)> {
    let id = ui.window(MAIN).input.focused()?;
    Some((id, label_of(ui.root(MAIN).find(id).unwrap())))
}

#[test]
fn responsive_content_is_built_for_the_size_it_is_given() {
    let (mut ui, builds) = board();
    assert_eq!(*builds.borrow(), [Vector2::new(300.0, 260.0)]);

    // Layout without a new view or size, as at another scale, does not build it again.
    ui.set_scale(MAIN, 2.0);
    present(&mut ui);
    assert_eq!(builds.borrow().len(), 1);

    ui.resize(MAIN, Vector2::new(400.0, 200.0));
    present(&mut ui);
    assert_eq!(builds.borrow()[1..], [Vector2::new(400.0, 160.0)]);

    // A new view builds it once, at the same size.
    ui.queue(false);
    ui.update();
    present(&mut ui);
    assert_eq!(builds.borrow()[2..], [Vector2::new(400.0, 160.0)]);
}

#[test]
fn responsive_content_keeps_its_state_when_the_size_changes() {
    let (mut ui, _) = board();
    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    let (id, name) = focused(&ui).unwrap();
    assert_eq!(name, "300x260");

    ui.resize(MAIN, Vector2::new(400.0, 200.0));
    present(&mut ui);
    assert_eq!(focused(&ui), Some((id, "400x160".to_string())));
}

#[test]
fn responsive_content_opens_the_popups_it_declares() {
    let (mut ui, _) = board();
    ui.queue(true);
    ui.update();
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    assert_eq!(focused(&ui).unwrap().1, "Inside");
}

#[test]
fn responsive_content_focuses_a_popup_the_user_opens() {
    fn view(cx: &mut ViewContext<Popper>) -> Element {
        cx.responsive(|_: &Popper, _, _| popup(anchor(), button("Inside")).into())
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .into()
    }

    let mut ui = popper(view);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Inside");
}
