use windows_ui_next::{Event::*, *};

struct Feed {
    built: std::cell::Cell<usize>,
    lookups: std::cell::Cell<usize>,
    rows: Vec<u64>,
    open: Option<u64>,
    find: bool,
    edits: usize,
}
#[derive(Clone)]
enum M {
    Rows(Vec<u64>),
    Open(u64, bool),
    Hit(u64),
}
impl Component for Feed {
    type Message = M;
    fn update(&mut self, m: M, _: &mut Context<Self>) {
        match m {
            M::Rows(r) => self.rows = r,
            M::Open(i, o) => self.open = o.then_some(i),
            M::Hit(i) => self.edits = i as usize,
        }
    }
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let list = cx.list(self.rows.len(), 52.0, |f, i, cx| {
            f.built.set(f.built.get() + 1);
            let id = f.rows[i];
            if id.is_multiple_of(2) {
                return button(format!("r{id}"))
                    .on_click(cx.message(M::Hit(id)))
                    .key(id);
            }
            popup(button(format!("r{id}")), button(format!("in{id}")))
                .open(f.open == Some(id), cx.callback(move |o| M::Open(id, o)))
                .key(id)
        });
        let list = if self.find {
            list.find(|f, key| {
                f.lookups.set(f.lookups.get() + 1);
                f.rows.iter().position(|r| *r == key)
            })
        } else {
            list
        };
        column().child(list.height(Length::Fixed(208.0))).into()
    }
}
fn feed(find: bool) -> Driver<Feed> {
    let mut ui = Driver::new(Feed {
        built: Default::default(),
        lookups: Default::default(),
        rows: (1..=30).collect(),
        open: None,
        find,
        edits: 0,
    });
    ui.dispatch(Resize(300, 400));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui
}
fn focus(ui: &Driver<Feed>) -> String {
    ui.rows()
        .find(|r| r.focused)
        .map_or("none".into(), |r| r.text.into())
}
fn rows(ui: &Driver<Feed>) -> Vec<(String, i32)> {
    ui.rows().map(|r| (r.text.into(), r.top)).collect()
}
fn click(ui: &mut Driver<Feed>, name: &str) {
    let y = ui.rows().find(|r| r.text == name).unwrap().top + 3;
    ui.dispatch(Down(50, y));
    ui.dispatch(Up(50, y));
}
#[test]
fn partial_offset_survives_insert_remove_and_capped_log_updates() {
    let mut ui = feed(true);
    ui.dispatch(Wheel(50, 50, 200));
    let a = rows(&ui);
    ui.update(M::Rows((0..=30).collect()));
    assert_eq!(rows(&ui), a);
    ui.update(M::Rows((100..150).chain(1..=30).collect()));
    assert_eq!(rows(&ui), a);
    ui.update(M::Rows((3..=30).collect()));
    assert_eq!(rows(&ui), a);
    // Same count: a capped log drops one row at the end as it adds one at the start.
    ui.update(M::Rows((90..100).chain(3..=20).collect()));
    assert_eq!(rows(&ui), a);
}
#[test]
fn wheel_keeps_focus() {
    for find in [true, false] {
        let mut ui = feed(find);
        click(&mut ui, "r2");
        ui.component().lookups.set(0);
        assert_eq!(focus(&ui), "r2");
        ui.dispatch(Wheel(50, 50, 1000));
        assert_eq!(focus(&ui), "none");
        ui.dispatch(Wheel(50, 50, -1000));
        assert_eq!(focus(&ui), "r2", "{find}");
        assert_eq!(ui.component().lookups.get(), 0);
    }
}
#[test]
fn insertion_at_zero_shows_new_rows_without_losing_focus() {
    let mut ui = feed(true);
    click(&mut ui, "r4");
    ui.update(M::Rows((100..110).chain(1..=30).collect()));
    assert_eq!(ui.rows().next().unwrap().text, "r100");
    assert_eq!(focus(&ui), "none");
    ui.update(M::Rows((1..=30).collect()));
    assert_eq!(focus(&ui), "r4");
}
#[test]
fn deleted_then_reused_key_is_new() {
    let mut ui = feed(true);
    click(&mut ui, "r2");
    ui.dispatch(Wheel(50, 50, 1000));
    ui.update(M::Rows((3..=30).collect()));
    ui.update(M::Rows((2..=30).collect()));
    ui.dispatch(Wheel(50, 50, -5000));
    assert_eq!(focus(&ui), "none");
}
#[test]
fn enter_on_a_row_out_of_view_activates_and_reveals_it() {
    let mut ui = feed(true);
    click(&mut ui, "r2");
    ui.dispatch(Wheel(50, 50, 1000));
    ui.dispatch(Enter);
    assert_eq!(focus(&ui), "r2");
    assert_eq!(ui.component().edits, 2);
}
#[test]
fn a_moved_anchor_keeps_its_popup_and_current_dismissal_callback() {
    let mut ui = feed(true);
    ui.update(M::Open(3, true));
    assert_eq!(focus(&ui), "in3");
    ui.update(M::Rows((100..150).chain(1..=30).collect()));
    let shown = ui.paint().any(|p| matches!(p, Paint::Popup { .. }));
    assert_eq!(shown, ui.component().open.is_some());
    ui.dispatch(Escape);
    assert_eq!(ui.component().open, None);
    assert_eq!(focus(&ui), "r3");
}

#[test]
fn a_popup_anchor_and_prior_focus_can_move_to_different_offscreen_items() {
    let mut ui = feed(true);
    click(&mut ui, "r2");
    ui.update(M::Open(3, true));
    ui.component().built.set(0);
    ui.update(M::Rows((1..=30).rev().collect()));
    assert_eq!(ui.component().built.get(), 6);
    assert_eq!(focus(&ui), "in3");
    ui.dispatch(Escape);
    assert_eq!(ui.component().open, None);
    assert_eq!(focus(&ui), "r2");
}

#[test]
fn reordering_a_retained_item_reveals_its_current_index() {
    let mut ui = feed(true);
    click(&mut ui, "r2");
    ui.dispatch(Wheel(50, 50, 520));
    let mut order = ui.component().rows.clone();
    order.swap(1, 23);
    ui.update(M::Rows(order));
    assert_eq!(ui.rows().next().unwrap().text, "r11");
    ui.dispatch(Enter);
    assert_eq!(focus(&ui), "r2");
    assert_eq!(ui.rows().nth(1).unwrap().text, "r25");
}

#[test]
fn a_retained_item_can_be_more_than_i32_pixels_away() {
    struct Huge;
    impl Component for Huge {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(100_000_000, 40.0, |_, i, _| button(i.to_string()))
                .height(Length::Fixed(80.0))
        }
    }
    let mut ui = Driver::new(Huge);
    ui.dispatch(Resize(300, 240));
    ui.dispatch(Tab { reverse: false });
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    for _ in 0..2 {
        ui.dispatch(Wheel(50, 50, i32::MAX));
    }
    assert_eq!(ui.rows().last().unwrap().text, "99999999");
    ui.dispatch(Enter);
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, "0");
}
#[test]
fn distant_focus_builds_only_one_extra_item() {
    let mut ui = Driver::new(Feed {
        built: Default::default(),
        lookups: Default::default(),
        rows: (1..=100_000).collect(),
        open: None,
        find: true,
        edits: 0,
    });
    ui.dispatch(Resize(300, 400));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    click(&mut ui, "r2");
    ui.component().built.set(0);
    ui.dispatch(Wheel(50, 50, 52 * 80_000));
    assert_eq!(ui.rows().count(), 4);
    assert_eq!(ui.component().built.get(), 5);
}

#[test]
fn offscreen_focus_builds_only_its_path_through_nested_lists() {
    struct Nested(std::cell::Cell<usize>);
    impl Component for Nested {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(100_000, 400.0, |_, outer, cx| {
                cx.list(100_000, 40.0, move |app, inner, _| {
                    app.0.set(app.0.get() + 1);
                    button(format!("{outer}:{inner}"))
                })
                .height(Length::Fixed(400.0))
            })
            .height(Length::Fixed(400.0))
        }
    }
    let mut ui = Driver::new(Nested(Default::default()));
    ui.dispatch(Resize(300, 480));
    ui.dispatch(Tab { reverse: false });
    ui.dispatch(Tab { reverse: false });
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(40, 40, -400));
    ui.dispatch(Wheel(40, 40, i32::MAX));
    ui.component().0.set(0);
    ui.dispatch(Wheel(40, 40, 400));
    assert_eq!(ui.rows().next().unwrap().text, "1:0");
    assert_eq!(ui.component().0.get(), 11);
    ui.component().0.set(0);
    ui.update(());
    assert_eq!(ui.component().0.get(), 11);
    ui.dispatch(Enter);
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, "0:1");
}

#[test]
fn a_retained_nested_list_cannot_consume_a_wheel_from_its_old_position() {
    struct Nested;
    impl Component for Nested {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(10, 100.0, |_, i, cx| {
                cx.list(10, 40.0, move |_, j, _| button(format!("{i}:{j}")))
                    .height(Length::Fixed(80.0))
            })
            .height(Length::Fixed(100.0))
        }
    }
    let mut ui = Driver::new(Nested);
    ui.dispatch(Resize(300, 300));
    ui.dispatch(Tab { reverse: false });
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 110, 100));
    assert_eq!(ui.rows().next().unwrap().text, "1:0");
    // The inner viewport has retired. Only its surviving ancestor can take the wheel.
    ui.dispatch(Wheel(30, 30, 100));
    assert_eq!(ui.rows().next().unwrap().text, "2:0");
    ui.dispatch(Enter);
    assert_eq!(ui.rows().find(|r| r.focused).unwrap().text, "0:0");
}

#[test]
fn returning_focus_does_not_revive_a_submitted_click() {
    let mut ui = feed(true);
    ui.dispatch(Down(50, 80));
    ui.dispatch(Wheel(50, 50, 520));
    ui.dispatch(Wheel(50, 50, -520));
    assert_eq!(focus(&ui), "r2");
    ui.dispatch(Up(50, 80));
    assert_eq!(ui.component().edits, 0);
    click(&mut ui, "r2");
    assert_eq!(ui.component().edits, 0);
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    click(&mut ui, "r2");
    assert_eq!(ui.component().edits, 2);
}
