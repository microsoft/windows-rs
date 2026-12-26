//! Popup checks on the focus-visible flag, the internal open popup list and content bounds,
//! shadows, and high contrast. The rest are in `tests/behavior/popup.rs`.

use super::*;

pub(super) struct Popper {
    pub(super) view: fn(&mut ViewContext<Self>) -> Element,
    pub(super) clicks: Vec<u32>,
}

impl Component for Popper {
    type Message = u32;

    fn update(&mut self, message: u32, _: &mut Context<Self>) {
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(cx)
    }
}

pub(super) fn popper(view: fn(&mut ViewContext<Popper>) -> Element) -> Ui<Popper> {
    let mut ui = new_ui(Popper {
        view,
        clicks: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

pub(super) fn item(text: &str, message: u32, cx: &mut ViewContext<Popper>) -> Element {
    button(text)
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(40.0))
        .on_click(cx.message(message))
        .into()
}

pub(super) fn anchor() -> Element {
    button("Open")
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(40.0))
        .into()
}

pub(super) fn open_popups(ui: &Ui<Popper>) -> usize {
    ui.root(MAIN).open_popups().len()
}

pub(super) fn label_of(node: &Node) -> String {
    let mut found = None;
    node.visit(&mut |node| {
        if found.is_none()
            && let NodeKind::Label { text, .. } = &node.kind
        {
            found = Some(text.string.clone());
        }
    });
    found.unwrap_or_default()
}

pub(super) fn focused_label(ui: &Ui<Popper>) -> String {
    label_of(
        ui.root(MAIN)
            .find(ui.window(MAIN).input.focused().unwrap())
            .unwrap(),
    )
}

#[test]
fn restoring_a_window_enters_layout_built_content_unless_focus_was_requested() {
    struct Page(bool, bool);

    impl Component for Page {
        type Message = ();

        fn update(&mut self, _: (), cx: &mut Context<Self>) {
            self.0 = true;
            if self.1 {
                cx.focus("day");
            }
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let content = scroll_view(
                column()
                    .child(
                        cx.responsive(|_, _, _| button("Next").id("next").into())
                            .width(Length::Fixed(100.0))
                            .height(Length::Fixed(40.0)),
                    )
                    .child(label("Gap").height(Length::Fixed(80.0)))
                    .child(button("Day").id("day").height(Length::Fixed(40.0))),
            )
            .width(Length::Fixed(180.0))
            .height(Length::Fixed(60.0))
            .id("view");
            column()
                .align(Align::Start)
                .child(popup(anchor(), content).open(self.0, cx.callback(|_| ())))
                .into()
        }
    }

    for explicit in [true, false] {
        let mut ui = new_ui(Page(false, explicit));
        let size = Vector2::new(300.0, 300.0);
        ui.resize(MAIN, size);
        present(&mut ui);
        ui.resize(MAIN, Vector2::zero());
        ui.queue(());
        ui.update();
        ui.prepare();
        if explicit {
            ui.resolve_requests().unwrap();
            let day = ui.root(MAIN).find_marked(&Mark::Id("day")).unwrap();
            assert_eq!(ui.window(MAIN).input.focused(), Some(day));
        }
        ui.resize(MAIN, size);
        present(&mut ui);
        let expected = if explicit { "day" } else { "next" };
        let target = ui.root(MAIN).find_marked(&Mark::Id(expected)).unwrap();
        assert_eq!(ui.window(MAIN).input.focused(), Some(target));
        let root = ui.root(MAIN);
        let bounds = root.find(target).unwrap().bounds;
        let view = root
            .find(root.find_marked(&Mark::Id("view")).unwrap())
            .unwrap()
            .bounds;
        assert!(
            bounds.top >= view.top && bounds.bottom <= view.bottom,
            "{explicit} {bounds:?} {view:?}"
        );
    }
}

fn popup_panel(cx: &ViewContext<Popper>) -> Element {
    cx.responsive(|_, _, cx| {
        popup(anchor(), button("Old"))
            .open(true, cx.callback(|_| 1))
            .into()
    })
    .width(Length::Fixed(180.0))
    .height(Length::Fixed(60.0))
    .into()
}

fn defer_panel(ui: &mut Ui<Popper>) {
    assert_eq!(focused_label(ui), "Old");
    ui.resize(MAIN, Vector2::zero());
    ui.queue(0);
    ui.update();
}

#[test]
fn a_retained_popup_does_not_take_escape_from_the_dialog() {
    let mut ui = popper(|cx| modal(popup_panel(cx)).on_dismiss(cx.message(2)).into());
    defer_panel(&mut ui);
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(ui.component().clicks, [0, 2]);
}

#[test]
fn a_retained_popup_does_not_block_page_shortcuts() {
    let mut ui = popper(|cx| {
        column()
            .on_key(Shortcut::new(VirtualKey::Enter), cx.message(2))
            .child(popup_panel(cx))
            .into()
    });
    defer_panel(&mut ui);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().clicks, [0, 2]);
}

#[test]
fn stale_focus_falls_back_to_a_popup_in_another_branch() {
    let mut ui = popper(|cx| {
        column()
            .child(
                column()
                    .on_key(Shortcut::new(VirtualKey::Enter), cx.message(2))
                    .child(popup(anchor(), label("Tip")).open(true, cx.callback(|_| 1))),
            )
            .child(
                column()
                    .on_key(Shortcut::new(VirtualKey::Enter), cx.message(3))
                    .child(popup_panel(cx)),
            )
            .into()
    });
    defer_panel(&mut ui);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().clicks, [0, 2]);
}

#[test]
fn tab_closes_the_current_popup_below_a_retained_popup() {
    let mut ui = popper(|cx| {
        column()
            .child(popup(anchor(), label("Tip")).open(true, cx.callback(|_| 2)))
            .child(popup_panel(cx))
            .into()
    });
    defer_panel(&mut ui);
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(ui.component().clicks, [0, 2]);
}

#[test]
fn moves_do_not_reach_the_page_until_popup_removal_is_submitted() {
    let mut ui = popper(|cx| {
        let moved = cx.message(1);
        row()
            .child(popup(anchor(), button("Menu")))
            .child(column().child(anchor()).on_pointer_move(
                move |input: &mut Routed<PointerMove>| {
                    input.call(&moved, ());
                    true
                },
            ))
            .into()
    });
    click_at(&mut ui, Vector2::new(5.0, 5.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    let beside = Vector2::new(150.0, 20.0);
    send(&mut ui, Event::PointerMove(beside));
    assert!(ui.component().clicks.is_empty());
    key(&mut ui, VirtualKey::Escape, false);
    ui.prepare();
    assert_eq!(open_popups(&ui), 0);
    send(&mut ui, Event::PointerMove(beside));
    assert!(ui.component().clicks.is_empty());
    present(&mut ui);
    send(&mut ui, Event::PointerMove(beside));
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn wheel_stops_at_the_submitted_popup_before_a_submenu_draws() {
    let mut ui = popper(|cx| {
        let behind = cx.message(2);
        let inside = cx.message(3);
        let content = column()
            .on_wheel(move |input: &mut Routed<Wheel>| {
                input.call(&inside, ());
                input.event().notches > 0.0
            })
            .child(popup(anchor(), button("Nested")));
        column()
            .on_wheel(move |input: &mut Routed<Wheel>| {
                input.call(&behind, ());
                true
            })
            .child(popup(anchor(), content).open(true, cx.callback(|_| 1)))
            .into()
    });
    let bounds = ui.root(MAIN).top_popup().unwrap().1.bounds;
    let point = Vector2::new(bounds.left + 5.0, bounds.top + 5.0);
    click_at(&mut ui, point);
    ui.prepare();
    assert_eq!(open_popups(&ui), 2);
    for notches in [-1.0, 1.0] {
        send(
            &mut ui,
            Event::Wheel {
                point,
                amount: WheelAmount::Lines(notches),
                notches,
                axis: Axis::Vertical,
                ctrl: false,
            },
        );
    }
    assert_eq!(ui.component().clicks, [3]);
}

#[test]
fn deactivation_closes_the_popup_containing_a_dialog() {
    let mut ui = popper(|cx| {
        let content = cx.responsive(|page, _, _| {
            if page.clicks.is_empty() {
                button("Before").into()
            } else {
                modal(button("OK")).into()
            }
        });
        popup(
            anchor(),
            content
                .width(Length::Fixed(180.0))
                .height(Length::Fixed(60.0)),
        )
        .open(true, cx.callback(u32::from))
        .into()
    });
    assert_eq!(open_popups(&ui), 1);
    ui.queue(2);
    ui.update();
    ui.prepare();
    assert_eq!(open_popups(&ui), 2);
    // The submitted frame still offers the containing popup for light dismissal.
    send(&mut ui, Event::FramePress);
    assert_eq!(ui.component().clicks, [2]);
    send(&mut ui, Event::FocusOut);
    assert_eq!(ui.component().clicks, [2, 0]);
}

#[test]
fn neither_a_frame_press_nor_deactivation_closes_a_popup_waiting_for_rebuild() {
    let mut ui = popper(|cx| {
        cx.responsive(|page, _, cx| {
            popup(anchor(), button("Action"))
                .open(page.clicks.is_empty(), cx.callback(|_| 1))
                .into()
        })
        .width(Length::Fixed(180.0))
        .height(Length::Fixed(60.0))
        .into()
    });
    assert_eq!(open_popups(&ui), 1);
    ui.resize(MAIN, Vector2::zero());
    ui.queue(0);
    ui.update();
    send(&mut ui, Event::FramePress);
    send(&mut ui, Event::FocusOut);
    assert_eq!(ui.component().clicks, [0]);
}

#[test]
fn a_minimized_dialog_keeps_its_focus_scope_until_layout_rebuilds_it() {
    struct Page {
        open: bool,
        handler: Option<&'static str>,
        log: Rc<RefCell<Vec<(&'static str, bool)>>>,
    }
    impl Page {
        fn track(&self, name: &'static str) -> Callback<bool> {
            let log = self.log.clone();
            Callback::new(move |inside| log.borrow_mut().push((name, inside)))
        }
    }
    impl Component for Page {
        type Message = Option<&'static str>;
        fn update(&mut self, handler: Self::Message, cx: &mut Context<Self>) {
            self.open = true;
            self.handler = handler;
            cx.focus("last");
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut page = column();
            if let Some(name) = self.handler {
                page = page.on_focus(self.track(name));
            }
            page.child(
                cx.responsive(|page, _, _| {
                    modal(
                        column()
                            .on_focus(page.track("dialog"))
                            .child(
                                column()
                                    .on_focus(page.track("first"))
                                    .child(button("First")),
                            )
                            .child(
                                column()
                                    .on_focus(page.track("last"))
                                    .child(button("Last").id("last")),
                            ),
                    )
                    .into()
                })
                .width(Length::Fixed(180.0))
                .height(Length::Fixed(60.0)),
            )
            .child(popup(anchor(), button("Outside")).open(self.open, cx.callback(|_| None)))
            .into()
        }
    }
    let mut ui = new_ui(Page {
        open: false,
        handler: Some("page"),
        log: Default::default(),
    });
    let changes = |ui: &mut Ui<Page>| {
        for call in ui.resolve_requests().unwrap().calls {
            call();
        }
        ui.component().log.take()
    };
    let size = Vector2::new(300.0, 300.0);
    ui.resize(MAIN, size);
    present(&mut ui);
    assert_eq!(
        changes(&mut ui),
        [("page", true), ("dialog", true), ("first", true)]
    );
    ui.resize(MAIN, Vector2::zero());
    ui.queue(Some("replacement"));
    ui.update();
    ui.prepare();
    // The page and dialog keep focus. Last cannot enter until layout rebuilds it.
    assert_eq!(changes(&mut ui), [("first", false)]);
    ui.queue(None);
    ui.update();
    assert_eq!(changes(&mut ui), [("replacement", false)]);
    ui.resize(MAIN, size);
    present(&mut ui);
    assert_eq!(changes(&mut ui), [("last", true)]);
    let last = ui.root(MAIN).find_marked(&Mark::Id("last")).unwrap();
    assert_eq!(ui.window(MAIN).input.focused(), Some(last));
}

#[test]
fn a_popup_opened_from_the_keyboard_keeps_the_focus_ring() {
    let mut ui = popper(|cx| popup(anchor(), item("A", 10, cx)).into());
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "A"));
    assert!(ui.window(MAIN).input.focus_visible);
}

#[test]
fn raised_popups_cast_shadows_outside_their_bounds_except_in_high_contrast() {
    fn raised(_: &mut ViewContext<Popper>) -> Element {
        let content = column()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .style(Style::new().fill(Color::Surface))
            .elevation(16.0);
        column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .into()
    }
    fn flat(_: &mut ViewContext<Popper>) -> Element {
        let content = column()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .style(Style::new().fill(Color::Surface));
        column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .into()
    }
    // The content opens at 44-104 below the anchor. Below it, the shadow; then the background.
    let points = [(50, 70), (50, 110), (50, 250)];
    let surface = [0xF9; 3];
    let background = [0xF3; 3];

    let mut ui = popper(raised);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    let [inside, below, away] = colors(&mut ui, points);
    assert_eq!((inside, away), (surface, background));
    assert!(below[0] < background[0] - 8, "{below:?}");

    let mut ui = popper(flat);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(colors(&mut ui, points), [surface, background, background]);

    let mut ui = popper(raised);
    let white = Rgba::from_rgb8(0xFF, 0xFF, 0xFF);
    let black = Rgba::from_rgb8(0, 0, 0);
    ui.set_appearance(
        false,
        Some(theme::SystemColors {
            window: white,
            window_text: black,
            highlight: black,
            highlight_text: white,
            hotlight: black,
            gray_text: black,
        }),
    );
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(colors(&mut ui, points), [[0xFF; 3]; 3]);
}
