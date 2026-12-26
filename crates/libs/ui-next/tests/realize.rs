//! Realization uses declarations, tree identity and viewport arithmetic, not a driver or layout.
#[path = "../src/component.rs"]
#[allow(
    dead_code,
    reason = "The fixture builds declarations without routing input"
)]
mod component;
#[path = "../src/realize.rs"]
mod realize;
#[path = "../src/shape.rs"]
mod shape;
#[path = "../src/tree.rs"]
mod tree;
#[path = "../src/viewport.rs"]
mod viewport;

use component::*;
use realize::{Change::*, Declarations};
use shape::*;
use std::cell::Cell;
use std::rc::Rc;
use tree::Id;
use viewport::Viewport;
use windows_ui_next::Role;

#[test]
fn label_measurement_depends_on_text_and_width_not_identity_or_other_values() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let mut rows = Declarations::with_label_height(|text, width| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        assert!(width > 0);
        if width < 200 || text == "long" {
            60
        } else {
            30
        }
    });
    let view = |text: &str, value| View(column().child(label(text)).child(button(value)).into());
    assert!(rows.update(view("short", "a"), &(), 0));
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    assert!(rows.update(Resize, &(), 240));
    let id = rows.id(1);
    for _ in 0..32 {
        rows.release();
        assert!(!rows.update(view("short", "b"), &(), 240));
    }
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    rows.release();
    assert!(!rows.update(view("other", "b"), &(), 240));
    assert!(rows.update(view("long", "b"), &(), 240));
    assert_eq!(rows.id(1), id);
    assert!(!rows.update(Resize, &(), 100));
    assert_eq!(CALLS.load(Ordering::Relaxed), 4);
    let mut child = rows.empty_like();
    assert!(child.update(View(label("short")), &(), 100));
    assert!(matches!(child.tracks().next(), Some((0, Span::Row(60)))));
}

#[test]
fn a_popup_is_not_part_of_its_anchors_flow_or_identity() {
    let mut rows = Declarations::default();
    let view =
        |open| View(popup(button("anchor"), button("inside")).open(open, Callback::new(|_| ())));
    assert!(rows.update(view(false), &(), 200));
    let anchor = rows.id(0);
    assert!(!rows.update(view(true), &(), 200));
    assert_eq!(rows.id(0), anchor);
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows.popup(), Some((0, Some(_), _))));
    assert!(!rows.update(Resize, &(), 300));
    assert!(matches!(rows.popup(), Some((0, None, _))));
    assert!(!rows.update(view(false), &(), 300));
    assert!(rows.popup().is_none());
}

#[test]
fn replacing_values_releases_captures_without_matching_or_arranging() {
    let mut rows = Declarations::default();
    let value = Rc::new(Cell::new(0));
    let view = |n: usize| {
        let value = value.clone();
        View(button(n.to_string()).on_click(Callback::new(move |()| value.set(n))))
    };
    assert!(rows.update(view(1), &(), 200));
    let id = rows.id(0);
    rows.release();
    assert_eq!(Rc::strong_count(&value), 1);
    let indexed = rows.indexed();
    assert_eq!(rows.take_matches(), 1);
    assert!(!rows.update(view(2), &(), 200));
    assert_eq!(rows.take_matches(), 0);
    assert_eq!(rows.indexed(), indexed);
    assert_eq!(rows.index(id), Some(0));
    assert_eq!(rows.row(0).text(), "2");
    rows.row(0).activate();
    assert_eq!(value.get(), 2);
}

#[test]
fn building_items_and_invalidating_geometry_are_independent() {
    struct Page(Cell<usize>);
    impl Component for Page {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Context<Self>) {}
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            cx.list(100, 40.0, |page, i, _| {
                page.0.set(page.0.get() + 1);
                button(i.to_string())
            })
            .height(Length::Fixed(60.0))
        }
    }

    let mut rows = Declarations::default();
    let page = Page(Cell::new(0));
    let root = page.view(&mut ViewContext {
        queue: Default::default(),
    });
    assert!(rows.update(View(root), &page, 0));
    assert_eq!(page.0.get(), 0);
    assert!(rows.update(Resize, &page, 200));
    assert_eq!(page.0.get(), 2);
    let Some((0, Span::List { id, .. })) = rows.tracks().next() else {
        panic!()
    };
    assert_eq!(rows.scroll_target(&[id], -1, rows.revision), None);
    assert_eq!(rows.scroll_target(&[id], 1, rows.revision), Some(id));
    let second = rows.id(1);
    let submitted = rows.revision;
    assert!(rows.update(Scroll(&[(id, 1)]), &page, 200));
    assert_eq!(page.0.get(), 2);
    assert!(!rows.update(Scroll(&[(id, 40)]), &page, 200));
    assert_eq!(page.0.get(), 4);
    assert_eq!(rows.index(second), Some(0));
    assert_eq!(rows.row(0).text(), "1");
    rows.focus = Some(second);
    assert!(rows.update(Scroll(&[(id, 400)]), &page, 200));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.id(0), second);
    assert!(rows.update(Show, &page, 200));
    assert!(!rows.current(second, submitted));
    assert!(rows.current(second, rows.revision));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.id(0), second);
}
