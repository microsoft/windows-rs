use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows_ui_next::testing::*;
use windows_ui_next::*;

#[test]
fn growing_content_stays_inside_the_panel_for_paint_pointer_and_tab() {
    use Event::*;
    struct Panel(usize);
    impl Component for Panel {
        type Message = usize;
        fn update(&mut self, count: usize, _: &mut Context<Self>) {
            self.0 = count;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    cx.responsive(|page, _, _| {
                        column()
                            .children((0..page.0).map(|i| button(i.to_string())))
                            .into()
                    })
                    .height(Length::Fixed(60.0)),
                )
                .child(button("after").on_click(cx.message(1)))
                .into()
        }
    }
    let mut ui = Driver::new(Panel(1));
    ui.dispatch(Resize(300, 200));
    ui.update(4);
    assert_eq!(
        ui.rows()
            .map(|r| (r.text.to_owned(), r.top, r.height, r.clip.1))
            .collect::<Vec<_>>(),
        [
            ("0".into(), 20, 44, 80),
            ("1".into(), 72, 44, 80),
            ("after".into(), 88, 44, i32::MAX)
        ]
    );
    for expected in ["0", "1", "after"] {
        ui.dispatch(Tab { reverse: false });
        assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, expected);
    }
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(30, 125));
    ui.dispatch(Up(30, 125));
    assert_eq!(ui.component().0, 1);
}

#[test]
fn retained_callbacks_do_not_keep_messages_alive_after_teardown() {
    #[derive(Default)]
    struct Receiver(std::cell::OnceCell<Callback<Rc<Cell<bool>>>>);

    impl Component for Receiver {
        type Message = Rc<Cell<bool>>;

        fn update(&mut self, delivered: Self::Message, _: &mut Context<Self>) {
            delivered.set(true);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            self.0.get_or_init(|| cx.callback(|message| message));
            label("Receiver")
        }
    }

    let mut harness = Harness::new(Receiver::default());
    let callback = harness.component().0.get().unwrap().clone();
    let delivered = Rc::new(Cell::new(false));
    callback.call(delivered.clone());
    harness.advance(Duration::ZERO);
    assert!(delivered.get());

    callback.call(delivered.clone());
    drop(harness);
    assert_eq!(Rc::strong_count(&delivered), 1);
    callback.call(delivered.clone());
    assert_eq!(Rc::strong_count(&delivered), 1);
}

struct Board(bool);

impl Component for Board {
    type Message = bool;

    fn update(&mut self, heading: bool, _: &mut Context<Self>) {
        self.0 = heading;
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        if self.0 {
            heading("Title").key(1u64)
        } else {
            button("Title").key(1u64)
        }
    }
}

#[test]
fn same_key_new_role_gets_new_geometry() {
    let mut ui = Driver::new(Board(false));
    ui.dispatch(Event::Resize(300, 180));
    let height = ui.rows().next().unwrap().height;
    ui.update(true);
    assert!(ui.rows().next().unwrap().height > height);
}

#[derive(Default)]
struct Panels {
    views: Cell<usize>,
    builds: Cell<usize>,
    clicks: Vec<u64>,
}

impl Component for Panels {
    type Message = u64;

    fn update(&mut self, key: u64, _: &mut Context<Self>) {
        self.clicks.push(key);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        self.views.set(self.views.get() + 1);
        cx.responsive(|page, size, cx| {
            page.builds.set(page.builds.get() + 1);
            assert_eq!(size.y, 120.0);
            let order = if size.x >= 300.0 { [2, 1] } else { [1, 2] };
            column()
                .children(order.into_iter().map(|key: u64| {
                    column()
                        .child(button(key.to_string()).key(7u64).on_click(cx.message(key)))
                        .key(key)
                }))
                .into()
        })
        .height(Length::Fixed(120.0))
    }
}

#[test]
fn layout_reorders_sibling_scopes_without_retargeting_a_press() {
    use Event::*;
    let mut ui = Driver::new(Panels::default());
    ui.dispatch(Resize(320, 240));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(30, 30));
    ui.dispatch(Resize(340, 240));
    ui.dispatch(Resize(340, 250));
    assert_eq!(ui.component().views.get(), 1);
    assert_eq!(ui.component().builds.get(), 2);
    let second = ui.rows().nth(1).unwrap();
    assert_eq!(second.text, "1");
    assert!(second.focused && second.pressed);
    ui.render(|_| Ok::<_, ()>(false)).unwrap();
    ui.dispatch(Up(30, 30));
    assert_eq!(ui.component().clicks, [1]);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(30, 30));
    ui.dispatch(Up(30, 30));
    assert_eq!(ui.component().clicks, [1, 2]);
}

#[test]
fn resize_follows_the_surviving_focus_after_layout_not_its_old_index() {
    use Event::*;
    let mut ui = Driver::new(Panels::default());
    ui.dispatch(Resize(320, 60));
    ui.dispatch(Tab { reverse: false });
    ui.dispatch(Resize(0, 0));
    ui.dispatch(Resize(340, 60));
    assert!(
        ui.rows()
            .any(|r| r.focused && r.text == "1" && r.top + r.height <= 60)
    );
    ui.dispatch(Scroll(-100));
    ui.dispatch(Resize(350, 60));
    assert!(!ui.rows().any(|r| r.focused));
}

#[test]
fn replacing_a_column_with_a_panel_retires_its_children() {
    struct Page(bool);
    impl Component for Page {
        type Message = ();

        fn update(&mut self, (): (), _: &mut Context<Self>) {
            self.0 = true;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let child = || button("action").key(1u64);
            if self.0 {
                cx.responsive(move |_, _, _| child())
                    .height(Length::Fixed(44.0))
                    .key(2u64)
            } else {
                column().child(child()).key(2u64)
            }
        }
    }

    let mut ui = Driver::new(Page(false));
    ui.dispatch(Event::Resize(320, 240));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Event::Down(30, 30));
    assert!(ui.rows().next().unwrap().pressed);
    ui.update(());
    assert!(!ui.rows().next().unwrap().pressed);
}

#[test]
fn a_panel_ends_before_a_sibling_columns_descendants() {
    struct Page;
    impl Component for Page {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    cx.responsive(|_, _, _| label("inside"))
                        .height(Length::Fixed(120.0)),
                )
                .child(column().child(column().child(button("outside"))))
                .into()
        }
    }
    let mut ui = Driver::new(Page);
    for width in [320, 340] {
        ui.dispatch(Event::Resize(width, 240));
        assert_eq!(ui.rows().nth(1).unwrap().top, 148);
    }
}

#[test]
fn disabled_ancestors_apply_to_direct_and_built_children_on_every_refresh() {
    struct Page(bool);
    impl Component for Page {
        type Message = bool;
        fn update(&mut self, enabled: bool, _: &mut Context<Self>) {
            self.0 = enabled;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let group = || column().child(button("action"));
            let panel = cx
                .responsive(move |_, _, _| group().into())
                .height(Length::Fixed(44.0));
            let list = cx
                .list(4, 44.0, move |_, _, _| group().into())
                .height(Length::Fixed(44.0));
            Element::from(column().child(group()).child(panel).child(list)).enabled(self.0)
        }
    }
    let mut ui = Driver::new(Page(false));
    for enabled in [false, true, false] {
        ui.update(enabled);
        for width in [300, 310] {
            ui.dispatch(Event::Resize(width, 240));
            ui.render(|_| Ok::<_, ()>(true)).unwrap();
            ui.dispatch(Event::Wheel(30, 130, 44));
            assert_eq!(
                ui.rows().map(|r| r.enabled).collect::<Vec<_>>(),
                [enabled; 3]
            );
        }
    }
}
