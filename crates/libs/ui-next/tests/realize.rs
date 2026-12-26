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
    assert_eq!(rows.scroll_target(&[id], -1), None);
    assert_eq!(rows.scroll_target(&[id], 1), Some(id));
    let second = rows.id(1);
    assert!(rows.update(Scroll(&[(id, 1)]), &page, 200));
    assert_eq!(page.0.get(), 2);
    assert!(!rows.update(Scroll(&[(id, 40)]), &page, 200));
    assert_eq!(page.0.get(), 4);
    assert_eq!(rows.index(second), Some(0));
    assert_eq!(rows.row(0).text(), "1");
}
