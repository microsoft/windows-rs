use windows_ui_next::{Event::*, *};

#[derive(Default)]
struct Page {
    open: Option<u64>,
    nested: bool,
    reject: bool,
    reverse: bool,
    generation: usize,
    log: Vec<(u64, usize)>,
    requests: Vec<(u64, bool)>,
}

#[derive(Clone)]
enum Message {
    Open(u64, bool),
    Nested(bool),
    Pick(u64, usize),
    Reject,
    Reverse,
    Refresh,
}
use Message::*;

impl Component for Page {
    type Message = Message;
    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Open(id, open) => {
                self.requests.push((id, open));
                if !self.reject {
                    self.open = open.then_some(id);
                    self.nested = false;
                }
            }
            Nested(open) => self.nested = open,
            Pick(id, generation) => self.log.push((id, generation)),
            Reject => self.reject = !self.reject,
            Reverse => self.reverse = !self.reverse,
            Refresh => self.generation += 1,
        }
    }
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(100, 52.0, |page, i, cx| {
            let id = if page.reverse { 99 - i } else { i } as u64;
            let pick = |name, n| button(name).on_click(cx.message(Pick(n, page.generation)));
            let menu = column().child(pick("Pick", id)).child(
                popup(button("More"), pick("Deep", 500)).open(page.nested, cx.callback(Nested)),
            );
            popup(button(format!("Open {id}")), menu)
                .open(
                    page.open == Some(id),
                    cx.callback(move |open| Open(id, open)),
                )
                .key(id)
        })
        .height(Length::Fixed(260.0))
    }
}

fn page() -> Driver<Page> {
    let mut ui = Driver::new(Page::default());
    ui.dispatch(Resize(320, 320));
    submit(&mut ui);
    ui
}
fn submit(ui: &mut Driver<Page>) {
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
}
fn y(ui: &Driver<Page>, name: &str) -> i32 {
    ui.rows().find(|r| r.text == name).unwrap().top + 10
}
fn focus(ui: &Driver<Page>) -> Option<&str> {
    let mut rows = ui.rows().filter(|r| r.focused);
    let name = rows.next().map(|r| r.text);
    assert!(rows.next().is_none());
    name
}
fn click(ui: &mut Driver<Page>, y: i32) {
    ui.dispatch(Down(30, y));
    ui.dispatch(Up(30, y));
}

#[test]
fn the_top_layer_owns_paint_pointer_wheel_and_keyboard() {
    let mut ui = page();
    click(&mut ui, 30);
    assert_eq!(focus(&ui), Some("Pick"));
    assert_eq!(ui.rows().last().unwrap().text, "More");
    submit(&mut ui);
    let pick = y(&ui, "Pick");
    ui.dispatch(Wheel(30, pick, 104));
    assert_eq!(y(&ui, "Open 0"), 30);
    ui.dispatch(Down(30, pick));
    ui.update(Refresh);
    ui.dispatch(Up(30, pick));
    assert_eq!(ui.component().log, [(0, 1)]);
    ui.dispatch(Tab { reverse: true });
    assert_eq!(focus(&ui), Some("More"));
    ui.dispatch(Enter);
    assert_eq!(focus(&ui), Some("Deep"));
    submit(&mut ui);
    ui.dispatch(Enter);
    assert_eq!(ui.component().log, [(0, 1), (500, 1)]);
    ui.dispatch(Escape);
    assert_eq!(focus(&ui), Some("More"));
    ui.dispatch(Escape);
    assert_eq!(focus(&ui), Some("Open 0"));
    ui.dispatch(Tab { reverse: false });
    assert_eq!(focus(&ui), Some("Open 1"));
}

#[test]
fn refreshing_a_popup_does_not_undo_cleared_focus() {
    let mut ui = page();
    ui.update(Open(0, true));
    submit(&mut ui);
    let gap = y(&ui, "Pick") + 36;
    click(&mut ui, gap);
    assert_eq!(focus(&ui), None);
    ui.update(Refresh);
    ui.dispatch(Resize(300, 300));
    assert_eq!(focus(&ui), None);
}

#[test]
fn programmatic_open_preserves_previous_focus() {
    let mut ui = page();
    ui.dispatch(Tab { reverse: false });
    ui.dispatch(Tab { reverse: false });
    assert_eq!(focus(&ui), Some("Open 1"));
    ui.update(Open(0, true));
    ui.dispatch(Escape);
    assert_eq!(focus(&ui), Some("Open 1"));
}

#[test]
fn dismissal_is_a_request_and_never_clicks_through() {
    let mut ui = page();
    click(&mut ui, 30);
    submit(&mut ui);
    ui.update(Reject);
    click(&mut ui, 30);
    assert_eq!(ui.component().requests, [(0, true), (0, false)]);
    assert_eq!(focus(&ui), Some("Pick"));
    ui.update(Reject);
    let gap = y(&ui, "Pick") + 36;
    click(&mut ui, gap);
    assert_eq!(ui.component().requests.len(), 2);
    click(&mut ui, 30);
    click(&mut ui, 30);
    assert_eq!(ui.component().requests.len(), 3);
    assert_eq!(focus(&ui), Some("Open 0"));
    submit(&mut ui);
    click(&mut ui, 30);
    assert_eq!(focus(&ui), Some("Pick"));
}

#[test]
fn stale_submissions_cannot_target_a_replacement_or_reopened_layer() {
    let mut ui = page();
    for event in [Down(30, 30), Up(30, 30), Down(30, 82), Up(30, 82)] {
        assert!(ui.inbox().post(event));
    }
    ui.drain();
    assert_eq!(ui.component().requests, [(0, true)]);
    ui.render(|_| Ok::<_, ()>(false)).unwrap();
    click(&mut ui, 82);
    assert_eq!(focus(&ui), Some("Pick"));
    submit(&mut ui);
    let pick = y(&ui, "Pick");
    ui.dispatch(Down(30, pick));
    ui.update(Open(1, true));
    ui.dispatch(Up(30, pick));
    ui.update(Open(1, false));
    ui.update(Open(0, true));
    assert!(ui.render(|_| Err("lost")).is_err());
    click(&mut ui, pick);
    assert!(ui.component().log.is_empty());
    submit(&mut ui);
    click(&mut ui, pick);
    assert_eq!(ui.component().log, [(0, 0)]);
}

#[test]
fn opening_and_resizing_reveal_the_first_target_without_scrolling_the_anchor() {
    struct Long(bool);
    impl Component for Long {
        type Message = bool;
        fn update(&mut self, open: bool, _: &mut Context<Self>) {
            self.0 = open;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let content = column()
                .children((0..8).map(|i| label(i.to_string())))
                .child(button("last"));
            popup(button("anchor"), content).open(self.0, cx.callback(|open| open))
        }
    }
    let mut ui = Driver::new(Long(false));
    ui.dispatch(Resize(240, 180));
    ui.update(true);
    for height in [180, 120, 240] {
        ui.dispatch(Resize(240, height));
        let row = ui.rows().find(|r| r.focused).unwrap();
        assert_eq!(row.text, "last");
        assert!(row.top >= 0 && row.top + row.height <= height as i32);
        assert_eq!(ui.rows().next().unwrap().top, 20);
    }
    ui.dispatch(Resize(0, 0));
    assert_eq!(ui.paint().count(), 0);
    ui.dispatch(Resize(240, 180));
    assert!(ui.rows().any(|r| r.text == "last" && r.focused));
}

#[test]
fn tab_requests_dismissal_when_the_top_layer_has_no_tab_stop() {
    struct Hint(bool);
    impl Component for Hint {
        type Message = bool;
        fn update(&mut self, open: bool, _: &mut Context<Self>) {
            self.0 = open;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(button("before"))
                .child(
                    popup(button("anchor"), label("hint")).open(self.0, cx.callback(|open| open)),
                )
                .child(button("after"))
                .into()
        }
    }
    for (reverse, expected) in [(false, "after"), (true, "before")] {
        let mut ui = Driver::new(Hint(true));
        ui.dispatch(Resize(240, 320));
        ui.dispatch(Enter);
        assert!(ui.component().0);
        ui.dispatch(Tab { reverse });
        assert!(!ui.component().0);
        assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, expected);
    }
}

#[test]
fn tab_does_not_continue_in_a_replacement_parent() {
    struct Replace(bool);
    impl Component for Replace {
        type Message = bool;
        fn update(&mut self, replaced: bool, _: &mut Context<Self>) {
            self.0 = replaced;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let hint = popup(button("hint"), label("no stops")).open(true, cx.callback(|_| true));
            let menu = column().child(button("first")).child(button("second"));
            column()
                .child(popup(button("A"), hint).open(!self.0, cx.callback(|_| false)))
                .child(popup(button("B"), menu).open(self.0, cx.callback(|_| false)))
                .into()
        }
    }
    let mut ui = Driver::new(Replace(false));
    ui.dispatch(Resize(320, 240));
    ui.dispatch(Tab { reverse: false });
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, "first");
}

#[test]
fn measured_labels_reflow_in_the_same_panel_on_the_page_and_in_a_popup() {
    struct Panel {
        popup: bool,
        text: &'static str,
    }
    impl Component for Panel {
        type Message = &'static str;
        fn update(&mut self, text: &'static str, _: &mut Context<Self>) {
            self.text = text;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let panel = cx
                .responsive(|app, _, _| {
                    column()
                        .child(label(app.text))
                        .child(button("inside"))
                        .into()
                })
                .height(Length::Fixed(120.0));
            let content = column().child(panel).child(button("after"));
            if self.popup {
                popup(button("anchor"), content).open(true, cx.callback(|_| "short"))
            } else {
                content.into()
            }
        }
    }
    for popup in [false, true] {
        let mut ui = Driver::with_label_height(
            Panel {
                popup,
                text: "words",
            },
            |text, width| match (text, width) {
                ("long", _) => 160,
                ("words", 140) => 60,
                ("words", 300) => 28,
                _ => panic!("unexpected measurement: {text} at {width}"),
            },
        );
        for (width, height) in [(340, 28), (180, 60), (340, 28)] {
            ui.dispatch(Resize(width, 400));
            let label = ui.rows().find(|r| r.text == "words").unwrap();
            assert_eq!(label.height, height);
            let inside = ui.rows().find(|r| r.text == "inside").unwrap();
            assert_eq!(inside.top, label.top + height + 8);
            assert_eq!(inside.focused, popup);
        }
        ui.update("long");
        assert!(!ui.rows().any(|r| r.text == "inside"));
        let label = ui.rows().find(|r| r.text == "long").unwrap();
        assert_eq!(label.height, 160);
        assert_eq!(label.clip.1, label.top + 120);
        let after = ui.rows().find(|r| r.text == "after").unwrap();
        assert_eq!(after.top, label.top + 128);
        assert_eq!(after.focused, popup);
    }
}

#[test]
fn reflow_follows_visible_focus_but_respects_wheel_scrolling() {
    struct Moving(bool);
    impl Component for Moving {
        type Message = bool;
        fn update(&mut self, moved: bool, _: &mut Context<Self>) {
            self.0 = moved;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut rows = column();
            if self.0 {
                rows = rows
                    .child(button("other"))
                    .children((0..10).map(|i| label(i.to_string())));
            }
            popup(button("anchor"), rows.child(button("chosen").key(1u64)))
                .open(true, cx.callback(|_| false))
        }
    }
    let mut ui = Driver::new(Moving(false));
    ui.dispatch(Resize(320, 240));
    assert!(ui.rows().any(|r| r.focused && r.text == "chosen"));
    ui.update(true);
    assert!(
        ui.rows()
            .any(|r| r.focused && r.text == "chosen" && r.top + r.height <= 240)
    );
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 90, -10));
    let top = ui.rows().find(|r| r.focused).unwrap().top;
    ui.update(true);
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().top, top);
    ui.dispatch(Wheel(30, 90, -1000));
    ui.update(true);
    assert!(!ui.rows().any(|r| r.text == "chosen"));
}

#[test]
fn a_press_cannot_resume_after_a_layer_temporarily_covers_it() {
    let mut ui = page();
    ui.dispatch(Down(30, 30));
    ui.update(Open(0, true));
    ui.update(Open(0, false));
    submit(&mut ui);
    ui.dispatch(Up(30, 30));
    assert_eq!(ui.component().requests, [(0, true), (0, false)]);
    assert!(!ui.rows().any(|r| r.pressed));
}

#[test]
fn popup_list_scroll_is_local_and_retired_hits_do_not_scroll_the_page() {
    struct Lists(bool);
    impl Component for Lists {
        type Message = bool;
        fn update(&mut self, open: bool, _: &mut Context<Self>) {
            self.0 = open;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(100, 40.0, |app, i, cx| {
                if i == 0 {
                    popup(
                        button("anchor"),
                        cx.list(50, 40.0, |_, j, _| button(format!("inner {j}")))
                            .height(Length::Fixed(80.0)),
                    )
                    .open(app.0, cx.callback(|open| open))
                } else {
                    button(format!("outer {i}"))
                }
            })
            .height(Length::Fixed(240.0))
        }
    }
    let mut ui = Driver::new(Lists(true));
    ui.dispatch(Resize(260, 300));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 90, i32::MAX));
    ui.dispatch(Wheel(30, 90, 40));
    assert_eq!(ui.rows().last().unwrap().text, "inner 49");
    assert_eq!(ui.rows().next().unwrap().text, "anchor");
    ui.dispatch(Resize(300, 300));
    assert_eq!(ui.rows().last().unwrap().text, "inner 49");
    ui.dispatch(Escape);
    ui.dispatch(Wheel(30, 90, 120));
    assert_eq!(ui.rows().next().unwrap().text, "anchor");
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 90, 120));
    assert_eq!(ui.rows().next().unwrap().text, "outer 3");
}

#[test]
fn dismissal_reveals_the_surviving_anchor_after_a_covered_reorder() {
    struct Moving {
        open: bool,
        moved: bool,
    }
    impl Component for Moving {
        type Message = Option<bool>;
        fn update(&mut self, message: Option<bool>, _: &mut Context<Self>) {
            match message {
                Some(open) => self.open = open,
                None => self.moved = true,
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut rows = column();
            if self.moved {
                rows = rows.children((0..30).map(|i| label(i.to_string())));
            }
            rows.child(
                popup(button("anchor"), button("inside"))
                    .open(self.open, cx.callback(Some))
                    .key(1u64),
            )
            .into()
        }
    }
    let mut ui = Driver::new(Moving {
        open: true,
        moved: false,
    });
    ui.dispatch(Resize(260, 200));
    ui.update(None);
    assert!(ui.rows().any(|r| r.focused && r.text == "inside"));
    ui.dispatch(Escape);
    assert!(
        ui.rows()
            .any(|r| r.focused && r.text == "anchor" && r.top + r.height <= 200)
    );
}

#[test]
fn a_clipped_anchor_cannot_open_a_layer_or_take_return_focus() {
    struct Small;
    impl Component for Small {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.responsive(|_, size, cx| {
                let mut rows = column();
                if size.x < 300.0 {
                    rows = rows.child(button("fills panel"));
                }
                rows.child(
                    popup(button("anchor"), button("inside")).open(true, cx.callback(|_| ())),
                )
                .into()
            })
            .height(Length::Fixed(44.0))
        }
    }
    let mut ui = Driver::new(Small);
    for w in [400, 200, 400] {
        ui.dispatch(Resize(w, 260));
        assert_eq!(ui.rows().any(|r| r.text == "inside" && r.focused), w == 400);
        if w == 200 {
            assert!(!ui.paint().any(|p| matches!(p, Paint::Popup { .. })));
            ui.dispatch(Tab { reverse: false });
            assert!(ui.rows().any(|r| r.text == "fills panel" && r.focused));
        }
    }
}

#[test]
fn a_nested_return_path_survives_refresh_resize_and_repeated_replacement() {
    let mut ui = page();
    for i in 0..500 {
        let id = i % 5;
        ui.update(Open(id, true));
        ui.dispatch(Tab { reverse: true });
        ui.dispatch(Enter);
        ui.update(Refresh);
        ui.dispatch(Resize(240 + (i % 60) as u32, 320));
        assert_eq!(focus(&ui), Some("Deep"));
        submit(&mut ui);
        let deep = y(&ui, "Deep");
        ui.dispatch(Down(30, deep));
        ui.dispatch(Escape);
        assert_eq!(focus(&ui), Some("More"));
        ui.dispatch(Up(30, deep));
        ui.dispatch(Escape);
        // The first open fell back to its anchor. Later programmatic opens preserve that focus.
        assert_eq!(focus(&ui), Some("Open 0"));
        assert!(ui.component().log.is_empty());
    }
}

#[test]
fn popup_flips_above_and_anchor_retirement_drops_its_entire_branch() {
    let mut ui = page();
    click(&mut ui, 238);
    assert!(y(&ui, "More") < y(&ui, "Open 4"));
    ui.update(Nested(true));
    submit(&mut ui);
    let deep = y(&ui, "Deep");
    ui.dispatch(Down(30, deep));
    ui.update(Reverse);
    assert!(!ui.rows().any(|r| r.text == "Deep" || r.text == "Pick"));
    ui.dispatch(Up(30, deep));
    assert_eq!(focus(&ui), None);
    ui.update(Reverse);
    assert_eq!(focus(&ui), Some("Deep"));
    click(&mut ui, deep);
    assert!(ui.component().log.is_empty());
}
