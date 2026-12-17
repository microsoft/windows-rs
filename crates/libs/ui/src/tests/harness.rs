use crate::testing::*;
use crate::*;
use std::time::Duration;

#[derive(Default)]
struct Counter {
    count: u32,
    confirming: bool,
    task: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Add,
    Set(u32),
    Confirm(bool),
    Later,
    Work,
}

impl Component for Counter {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Add => self.count += 1,
            Message::Set(count) => self.count = count,
            Message::Confirm(confirming) => self.confirming = confirming,
            Message::Later => {
                let timer = cx.timer(Duration::from_secs(1));
                self.task = Some(cx.spawn(async move {
                    timer.await;
                    Message::Add
                }));
            }
            Message::Work => {
                self.task = Some(cx.spawn(async { Message::Set(background(|| 6 * 7).await) }));
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut root = column()
            .child(button("Add").on_click(cx.message(Message::Add)))
            .child(menu(
                button("More"),
                [menu_item("Reset").on_click(cx.message(Message::Set(0)))],
            ))
            .child(button("Later").on_click(cx.message(Message::Later)))
            .child(button("Work").on_click(cx.message(Message::Work)));
        if self.confirming {
            root = root.child(dialog(
                "Confirm",
                button("OK").on_click(cx.message(Message::Confirm(false))),
            ));
        }
        root.into()
    }
}

#[test]
fn a_modal_dialog_covers_the_window() {
    let mut harness = Harness::new(Counter::default());
    assert!(harness.covered_by(Query::name("Add")).is_none());
    harness.send(Message::Confirm(true));
    let cover = harness.covered_by(Query::name("Add")).unwrap();
    assert_eq!(cover.name(), "Confirm");
    harness.click(Query::name("OK"));
    assert!(harness.covered_by(Query::name("Add")).is_none());
    harness.click(Query::name("Add"));
    assert_eq!(harness.component().count, 1);
}

#[test]
#[should_panic(expected = "is covered by")]
fn a_click_beneath_an_open_menu_panics() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("More"));
    harness.click(Query::name("Add"));
}

#[test]
fn an_open_menu_takes_clicks_on_its_anchor_and_items() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Add"));
    harness.click(Query::name("More"));
    assert_eq!(harness.find(Query::name("More")).expanded(), Some(true));
    harness.click(Query::name("More"));
    assert_eq!(harness.find(Query::name("More")).expanded(), Some(false));
    harness.click(Query::name("More"));
    harness.click(Query::name("Reset"));
    assert_eq!(harness.component().count, 0);
    assert!(harness.try_find(Query::name("Reset")).is_none());
}

#[test]
fn advance_fires_timers_on_the_virtual_clock() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Later"));
    harness.advance(Duration::from_millis(999));
    assert_eq!(harness.component().count, 0);
    harness.advance(Duration::from_millis(1));
    assert_eq!(harness.component().count, 1);
}

#[test]
fn wait_until_waits_for_background_work() {
    let mut harness = Harness::new(Counter::default());
    harness.click(Query::name("Work"));
    harness.wait_until(Duration::from_secs(10), |counter| counter.count == 42);
}

struct Rows;

impl Component for Rows {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let row = |name: &str| {
            row().name(name).child(
                column()
                    .child(label(name))
                    .child(button("Go").enabled(name == "B")),
            )
        };
        column().child(row("A")).child(row("B")).into()
    }
}

#[test]
fn a_query_inside_an_ancestor_matches_only_its_descendants() {
    let harness = Harness::new(Rows);
    assert_eq!(harness.find_all(&Query::name("Go")).len(), 2);
    let go = Query::name("Go").inside(Query::name("B"));
    assert!(harness.find(go).is_enabled());
    assert!(
        !harness
            .find(Query::name("Go").inside(Query::name("A")))
            .is_enabled()
    );
    // The row named "A" is not inside itself, so only its label matches.
    let label = Query::name("A").inside(Query::name("A"));
    assert_eq!(harness.find(label).role(), Some(Role::Text));
}
