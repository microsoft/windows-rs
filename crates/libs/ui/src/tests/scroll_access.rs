//! The UI Automation scroll pattern: percents and view sizes, scroll and reveal actions, and scroll
//! events, which the public testing harness does not expose.

use super::*;

struct Scrolling {
    count: usize,
}

impl Component for Scrolling {
    type Message = usize;

    fn update(&mut self, count: usize, _: &mut Context<Self>) {
        self.count = count;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let rows = |cx: &mut ViewContext<Self>, id| {
            cx.list(self.count, 20.0, |_: &Self, index, _| {
                label(format!("Row {index}")).into()
            })
            .id(id)
            .height(Length::Fixed(50.0))
        };
        // The lines are disabled, which does not stop revealing them.
        let lines = column().enabled(false).children((0..20).map(|line| {
            let label = label(format!("Line {line}")).height(Length::Fixed(20.0));
            if line == 15 {
                label.id("line-15")
            } else if line == 19 {
                label
                    .id("line-19")
                    .span(span(" link").on_click(Callback::new(|()| {})))
            } else {
                label
            }
        }));
        let nested = column()
            .child(label("Above").height(Length::Fixed(150.0)))
            .child(rows(cx, "inner"))
            .child(label("Below").height(Length::Fixed(100.0)));
        column()
            .child(rows(cx, "rows"))
            .child(scroll_view(lines).id("view").height(Length::Fixed(60.0)))
            .child(
                scroll_view(label("Short"))
                    .id("short")
                    .height(Length::Fixed(60.0)),
            )
            .child(scroll_view(nested).id("outer").height(Length::Fixed(100.0)))
            .into()
    }
}

fn scrolling() -> Ui<Scrolling> {
    let mut ui = new_ui(Scrolling { count: 100 });
    ui.resize(MAIN, Vector2::new(300.0, 400.0));
    ui.access(MAIN).unwrap();
    ui
}

fn find<'a>(tree: &'a AccessTree, id: &str) -> &'a AccessNode {
    tree.nodes
        .iter()
        .find(|node| node.automation_id == Some(id))
        .unwrap_or_else(|| panic!("{id} is not exposed"))
}

fn request(ui: &mut Ui<Scrolling>, id: NodeId, action: Action) {
    send(ui, Event::Action { id, action });
}

fn percent(tree: &AccessTree, id: &str) -> Option<f64> {
    find(tree, id).scroll.unwrap().vertical.percent
}

/// The rows of a list as exposed: their names and positions.
fn rows(tree: &AccessTree, id: &str) -> Vec<(String, Option<(usize, usize)>)> {
    find(tree, id)
        .children
        .iter()
        .map(|&index| (tree.nodes[index].name.clone(), tree.nodes[index].position))
        .collect()
}

#[test]
fn lists_and_scroll_views_report_and_take_scroll_requests() {
    let mut ui = scrolling();
    let tree = ui.access(MAIN).unwrap();
    let list = find(&tree, "rows");
    assert_eq!(list.role, Some(Role::List));
    let scroll = |percent, view| {
        Some(AccessScroll {
            horizontal: AccessAxis {
                percent: None,
                view: 100.0,
            },
            vertical: AccessAxis { percent, view },
        })
    };
    assert_eq!(list.scroll, scroll(Some(0.0), 2.5));
    let view = find(&tree, "view");
    assert_eq!(view.role, Some(Role::ScrollView));
    assert_eq!(view.scroll, scroll(Some(0.0), 15.0));
    assert_eq!(view.children.len(), 20);
    assert_eq!(find(&tree, "short").scroll, scroll(None, 100.0));
    assert_eq!(find(&tree, "line-15").scroll, None);

    // Percentages are of the furthest offset; lines are rows in a list.
    let (rows, view) = (list.id, view.id);
    let max = 2000.0 - 50.0;
    request(
        &mut ui,
        rows,
        Action::Scroll(Axis::Vertical, Scroll::Percent(50.0)),
    );
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "rows"), Some(50.0));
    // Different rows are built, which changes the list's children too.
    assert_eq!(
        events,
        [
            AccessEvent::Children(rows),
            AccessEvent::Scroll(rows, Axis::Vertical)
        ]
    );
    request(
        &mut ui,
        rows,
        Action::Scroll(Axis::Vertical, Scroll::Lines(1.0)),
    );
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "rows"), Some(995.0 / max * 100.0));
    request(
        &mut ui,
        rows,
        Action::Scroll(Axis::Vertical, Scroll::Pages(-2.0)),
    );
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "rows"), Some(895.0 / max * 100.0));

    // A scroll view's line is a fixed step, and requests stop at the ends.
    request(
        &mut ui,
        view,
        Action::Scroll(Axis::Vertical, Scroll::Lines(2.0)),
    );
    let (tree, _) = present(&mut ui).unwrap();
    let step = 2.0 * theme::SCROLL_LINE as f64;
    assert_eq!(percent(&tree, "view"), Some(step / 340.0 * 100.0));
    request(
        &mut ui,
        view,
        Action::Scroll(Axis::Vertical, Scroll::Pages(10.0)),
    );
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "view"), Some(100.0));

    // More content shrinks the part in view, which moves the same offset's percentage.
    ui.queue(200);
    ui.update();
    let (tree, events) = present(&mut ui).unwrap();
    let list = find(&tree, "rows");
    assert_eq!(list.scroll, scroll(Some(895.0 / 3950.0 * 100.0), 1.25));
    let inner = find(&tree, "inner").id;
    for event in [
        AccessEvent::Scroll(rows, Axis::Vertical),
        AccessEvent::ScrollSize(rows, Axis::Vertical),
        AccessEvent::ScrollSize(inner, Axis::Vertical),
    ] {
        assert!(events.contains(&event), "{events:?}");
    }
}

#[test]
fn a_minimized_lists_first_snapshot_uses_the_current_row_count() {
    let mut ui = new_ui(Scrolling { count: 100 });
    ui.resize(MAIN, Vector2::new(300.0, 400.0));
    present(&mut ui);
    ui.resize(MAIN, Vector2::zero());
    ui.queue(200);
    ui.update();

    // The last viewport is still 50 pixels high, but the rows now span 4000 pixels.
    let tree = ui.access(MAIN).unwrap();
    assert_eq!(find(&tree, "rows").scroll.unwrap().vertical.view, 1.25);
}

#[test]
fn rows_report_their_position_in_the_whole_list() {
    let mut ui = scrolling();
    let id = find(&ui.access(MAIN).unwrap(), "rows").id;
    let tree = ui.access(MAIN).unwrap();
    assert_eq!(
        rows(&tree, "rows")[0],
        ("Row 0".to_string(), Some((1, 100)))
    );

    request(
        &mut ui,
        id,
        Action::Scroll(Axis::Vertical, Scroll::Percent(50.0)),
    );
    let (tree, _) = present(&mut ui).unwrap();
    let expected: Vec<_> = (48..52)
        .map(|index| (format!("Row {index}"), Some((index + 1, 100))))
        .collect();
    assert_eq!(rows(&tree, "rows"), expected);
    assert_eq!(find(&tree, "view").children.len(), 20);
    assert!(
        tree.nodes[find(&tree, "view").children[0]]
            .position
            .is_none()
    );
}

#[test]
fn reveal_targets_the_requested_link_without_moving_focus() {
    struct Links;
    impl Component for Links {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            let link = |name| span(name).on_click(Callback::new(|()| {}));
            scroll_view(
                label("")
                    .id("links")
                    .span(link("Start"))
                    .span("\none\ntwo\nthree\nfour\nfive\nsix\nseven\n")
                    .span(link("End"))
                    .wrap(),
            )
            .into()
        }
    }
    let mut ui = new_ui(Links);
    ui.resize(MAIN, Vector2::new(240.0, 80.0));
    let label = find(&ui.access(MAIN).unwrap(), "links").id;
    send(&mut ui, Event::FocusIn);
    send(
        &mut ui,
        Event::Action {
            id: link_id(label, 1),
            action: Action::Focus,
        },
    );
    for index in [1, 0, 1] {
        let id = link_id(label, index);
        send(
            &mut ui,
            Event::Action {
                id,
                action: Action::Reveal,
            },
        );
        let (tree, _) = present(&mut ui).unwrap();
        assert_eq!(tree.focus, Some(link_id(label, 1)));
        let link = tree.get(id).unwrap();
        assert_eq!(link.visible, link.bounds, "{index}");
    }
}

#[test]
fn reveal_scrolls_lists_and_views_to_show_an_element() {
    let mut ui = scrolling();
    let tree = ui.access(MAIN).unwrap();

    // A partly visible row is moved the least distance into view.
    let list = find(&tree, "rows");
    let row = tree.nodes[list.children[2]].id;
    request(&mut ui, row, Action::Reveal);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "rows"), Some(10.0 / 1950.0 * 100.0));
    let row = tree.get(row).unwrap();
    assert_eq!(row.visible, row.bounds);

    // A disabled element can be revealed: it is reading, not acting.
    let line = find(&tree, "line-15");
    assert!(!line.enabled);
    request(&mut ui, line.id, Action::Reveal);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "view"), Some(260.0 / 340.0 * 100.0));
    // So can a link in a disabled label.
    request(
        &mut ui,
        link_id(find(&tree, "line-19").id, 0),
        Action::Reveal,
    );
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "view"), Some(100.0));

    // A row in a list in a scroll view moves both: the list shows the row, and the scroll view
    // shows where the row now is.
    let inner = find(&tree, "inner");
    let row = tree.nodes[inner.children[2]].id;
    request(&mut ui, row, Action::Reveal);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(percent(&tree, "inner"), Some(10.0 / 1950.0 * 100.0));
    // The row ends 200 pixels down the 300 of content, which the 100-pixel view moves to show.
    assert_eq!(percent(&tree, "outer"), Some(50.0));
    let row = tree.get(row).unwrap();
    assert_eq!(row.visible, row.bounds);
}
