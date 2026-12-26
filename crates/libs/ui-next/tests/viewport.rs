use std::cell::Cell;
use windows_ui_next::{Event::*, *};

#[test]
fn harness_clicks_the_visible_part_of_a_layout_built_button() {
    use windows_ui_next::testing::*;
    let mut harness = Harness::new(Page::new()).size(300.0, 240.0);
    harness.wheel(Query::name("0:0"), -1.0);
    harness.click(Query::name("0:3"));
    harness.click(Query::name("1:0"));
    assert_eq!(harness.component().clicks, [(0, 3), (1, 0)]);
}

#[test]
fn nested_scroll_targets_the_innermost_submitted_region_and_reveals_inside_out() {
    struct Nested;
    impl Component for Nested {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(10, 80.0, |_, outer, cx| {
                cx.list(10, 40.0, move |_, inner, _| {
                    button(format!("{outer}:{inner}"))
                })
                .height(Length::Fixed(60.0))
            })
            .height(Length::Fixed(80.0))
        }
    }
    let mut ui = Driver::new(Nested);
    ui.dispatch(Resize(240, 200));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 90, 20));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 30, 10));
    let first = ui.rows().next().unwrap();
    assert_eq!((first.top, first.clip), (-10, (20, 60)));
    ui.dispatch(Tab { reverse: false });
    let first = ui.rows().next().unwrap();
    assert_eq!(first.text, "0:0");
    assert!(first.focused);
    assert_eq!((first.top, first.clip), (20, (20, 80)));
}

#[test]
fn wheel_uses_current_limits_along_the_submitted_path_then_the_page() {
    struct Page;
    impl Component for Page {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .child(
                    cx.list(2, 80.0, |_, outer, cx| {
                        cx.list(3, 40.0, move |_, inner, _| {
                            button(format!("{outer}:{inner}"))
                        })
                        .height(Length::Fixed(80.0))
                    })
                    .height(Length::Fixed(80.0)),
                )
                .child(button("tail"))
                .into()
        }
    }
    let mut ui = Driver::new(Page);
    ui.dispatch(Resize(240, 110));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Wheel(30, 30, 40));
    assert_eq!(ui.rows().next().unwrap().text, "0:1");
    ui.dispatch(Wheel(30, 30, 80));
    assert_eq!(ui.rows().next().unwrap().text, "1:0");
    // The new inner list was never submitted and cannot take this wheel event.
    ui.dispatch(Wheel(30, 30, 10));
    let first = ui.rows().next().unwrap();
    assert_eq!((first.text.as_ref(), first.top), ("1:0", 10));
    ui.dispatch(Wheel(30, 30, -80));
    assert_eq!(ui.rows().next().unwrap().text, "0:0");
}

#[test]
fn explicit_item_keys_do_not_alias_implicit_indices() {
    struct Mixed;
    impl Component for Mixed {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(10, 40.0, |_, i, _| match i {
                0 => button("explicit").key(1u64),
                _ => button(i.to_string()),
            })
            .height(Length::Fixed(80.0))
        }
    }
    let mut ui = Driver::new(Mixed);
    ui.dispatch(Resize(320, 200));
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
    ui.dispatch(Down(30, 70));
    ui.dispatch(Wheel(30, 30, 40));
    let first = ui.rows().next().unwrap();
    assert_eq!(first.text, "1");
    assert!(first.pressed && first.focused);
}

struct Page {
    order: Vec<u64>,
    builds: [Cell<usize>; 2],
    views: Cell<usize>,
    panels: Cell<usize>,
    count: usize,
    clicks: Vec<(u64, usize)>,
}

enum Message {
    Order(Vec<u64>),
    Count(usize),
    Click(u64, usize),
}

impl Component for Page {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Order(order) => self.order = order,
            Message::Count(count) => self.count = count,
            Message::Click(key, index) => self.clicks.push((key, index)),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        self.views.set(self.views.get() + 1);
        cx.responsive(|page, _, cx| {
            page.panels.set(page.panels.get() + 1);
            column()
                .children(page.order.iter().map(|&key| {
                    cx.list(page.count, 40.0, move |page, index, cx| {
                        let builds = &page.builds[key as usize];
                        builds.set(builds.get() + 1);
                        button(format!("{key}:{index}"))
                            .on_click(cx.callback(move |()| Message::Click(key, index)))
                    })
                    .height(Length::Fixed(80.0))
                    .key(key)
                }))
                .into()
        })
        .height(Length::Fixed(168.0))
    }
}

impl Page {
    fn new() -> Self {
        Self {
            order: vec![0, 1],
            builds: Default::default(),
            views: Cell::new(0),
            panels: Cell::new(0),
            count: 1_000_000,
            clicks: vec![],
        }
    }
}

fn page() -> Driver<Page> {
    let mut ui = Driver::new(Page::new());
    ui.dispatch(Resize(300, 240));
    submit(&mut ui);
    ui
}

fn submit(ui: &mut Driver<Page>) {
    ui.render(|_| Ok::<_, ()>(true)).unwrap();
}

fn labels(ui: &Driver<Page>) -> Vec<String> {
    ui.rows().map(|r| r.text.into_owned()).collect()
}

#[test]
fn churn_matches_pixel_intersections_in_the_last_submitted_order() {
    let mut ui = page();
    let mut order = [0, 1];
    let mut submitted = order;
    let mut offsets = [0i32; 2];
    let mut count = 1_000_000;
    let mut seed = 481u32;
    for _ in 0..1500 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        match seed >> 29 {
            0 => {
                order.swap(0, 1);
                ui.update(Message::Order(order.to_vec()));
            }
            1 => {
                count = (seed % 32) as i32;
                ui.update(Message::Count(count as usize));
            }
            2 => {
                submit(&mut ui);
                submitted = order;
            }
            _ => {
                let slot = (seed & 1) as usize;
                let delta = (seed % 301) as i32 - 150;
                ui.dispatch(Wheel(30, 30 + 88 * slot as i32, delta));
                offsets[submitted[slot] as usize] += delta;
            }
        }
        for offset in &mut offsets {
            *offset = (*offset).clamp(0, (count * 40 - 80).max(0));
        }
        let mut expected = Vec::new();
        for (slot, key) in order.into_iter().enumerate() {
            let start = 20 + 88 * slot as i32;
            for pixel in 0..80 {
                let source = pixel + offsets[key as usize];
                if source < count * 40 && (pixel == 0 || source % 40 == 0) {
                    expected.push((
                        format!("{key}:{}", source / 40),
                        start + pixel - source % 40,
                    ));
                }
            }
        }
        let actual: Vec<_> = ui.rows().map(|r| (r.text.into_owned(), r.top)).collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn only_the_scrolled_viewport_builds_and_partial_rows_do_not_escape_it() {
    let mut ui = page();
    assert_eq!(labels(&ui), ["0:0", "0:1", "1:0", "1:1"]);
    ui.dispatch(Wheel(30, 30, 20_000_010));
    assert_eq!(
        labels(&ui),
        ["0:500000", "0:500001", "0:500002", "1:0", "1:1"]
    );
    assert_eq!(ui.component().builds.each_ref().map(Cell::get), [5, 2]);
    assert_eq!(ui.component().views.get(), 1);
    assert_eq!(ui.component().panels.get(), 1);
    submit(&mut ui);
    for y in [19, 20, 99, 100, 108] {
        ui.dispatch(Down(30, y));
        ui.dispatch(Up(30, y));
    }
    assert_eq!(ui.component().clicks, [(0, 500000), (0, 500002), (1, 0)]);
}

#[test]
fn wheel_targets_the_submitted_list_across_reorder_but_not_replacement() {
    let mut ui = page();
    ui.update(Message::Order(vec![1, 0]));
    ui.dispatch(Wheel(30, 30, 40));
    assert_eq!(labels(&ui), ["1:0", "1:1", "0:1", "0:2"]);
    ui.update(Message::Order(vec![1]));
    ui.update(Message::Order(vec![0, 1]));
    ui.dispatch(Wheel(30, 30, 40));
    assert_eq!(labels(&ui), ["0:0", "0:1", "1:0", "1:1"]);
}

#[test]
fn high_resolution_wheel_bursts_merge_only_within_one_viewport() {
    let mut ui = page();
    let inbox = ui.inbox();
    for y in [30, 120, 30] {
        for _ in 0..400 {
            assert!(inbox.post(Wheel(30, y, 1)));
        }
    }
    ui.drain();
    assert_eq!(labels(&ui), ["0:20", "0:21", "1:10", "1:11"]);
    assert_eq!(ui.component().builds.each_ref().map(Cell::get), [6, 4]);
}

#[test]
fn scrolling_within_the_same_items_moves_rows_without_rebuilding() {
    let mut ui = page();
    ui.dispatch(Wheel(30, 30, 10));
    let builds = ui.component().builds[0].get();
    ui.dispatch(Wheel(30, 30, 1));
    let first = ui.rows().next().unwrap();
    assert_eq!((first.top, first.clip), (9, (20, 100)));
    assert_eq!(ui.component().builds[0].get(), builds);
    submit(&mut ui);
    ui.dispatch(Down(30, 49));
    ui.dispatch(Up(30, 49));
    assert_eq!(ui.component().clicks, [(0, 1)]);
}

#[test]
fn scrolling_past_the_limit_does_not_rebuild_content() {
    let mut ui = page();
    ui.dispatch(Wheel(30, 30, -40));
    assert_eq!(ui.component().builds.each_ref().map(Cell::get), [2, 2]);
}

#[test]
fn keyboard_reveal_scrolls_the_clipping_viewport_not_its_neighbor() {
    let mut ui = page();
    ui.dispatch(Wheel(30, 30, 10));
    ui.dispatch(Wheel(30, 120, 10));
    ui.dispatch(Tab { reverse: false });
    let focused = ui.rows().find(|row| row.focused).unwrap();
    assert_eq!((focused.top, focused.clip), (20, (20, 100)));
    assert_eq!(labels(&ui), ["0:0", "0:1", "1:0", "1:1", "1:2"]);
    ui.dispatch(Tab { reverse: true });
    let focused = ui.rows().find(|row| row.focused).unwrap();
    assert_eq!(focused.text, "1:2");
    assert_eq!(focused.top + focused.height, 188);
}

#[test]
fn an_evicted_row_cannot_be_clicked_even_if_it_returns_before_release() {
    let mut ui = page();
    ui.dispatch(Down(30, 30));
    ui.dispatch(Wheel(30, 30, 80));
    ui.dispatch(Wheel(30, 30, -80));
    ui.dispatch(Up(30, 30));
    assert!(ui.component().clicks.is_empty());
    ui.dispatch(Wheel(30, 30, i32::MAX));
    assert_eq!(labels(&ui)[0], "0:999998");
    ui.update(Message::Count(3));
    assert_eq!(labels(&ui), ["0:1", "0:2", "1:0", "1:1"]);
    ui.update(Message::Count(0));
    assert!(ui.rows().next().is_none());
    ui.update(Message::Count(20));
    assert_eq!(labels(&ui)[0], "0:0");
}
