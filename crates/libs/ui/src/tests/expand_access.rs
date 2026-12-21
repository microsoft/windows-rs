//! Expand, collapse, and select actions, which the testing harness does not send, and the events
//! they raise. Exposed roles and states are in `tests/behavior/expand.rs`.

use super::*;

struct Picker {
    fruit: Option<usize>,
    details: bool,
    toggles: usize,
    menu: usize,
}

#[derive(Clone)]
enum Pick {
    Fruit(usize),
    Details(bool),
    Menu,
}

impl Component for Picker {
    type Message = Pick;

    fn update(&mut self, pick: Pick, _: &mut Context<Self>) {
        match pick {
            Pick::Fruit(index) => self.fruit = Some(index),
            Pick::Details(details) => {
                self.details = details;
                self.toggles += 1;
            }
            Pick::Menu => self.menu += 1,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .child(
                combo_box(["Apple", "Pear"], self.fruit)
                    .id("fruit")
                    .name("Fruit")
                    .placeholder("Choose")
                    .on_select(cx.callback(Pick::Fruit)),
            )
            .child(combo_box(["Thin"], None).placeholder("Pick a crust"))
            .child(
                expander("Details", self.details, label("Hidden"))
                    .on_toggle(cx.callback(Pick::Details)),
            )
            // State passes through containers in the anchor that are not exposed.
            .child(popup(
                row().child(button("More").id("more")),
                column().child(button("Rename").on_click(cx.message(Pick::Menu))),
            ))
            .into()
    }
}

fn picker() -> Ui<Picker> {
    let mut ui = new_ui(Picker {
        fruit: None,
        details: false,
        toggles: 0,
        menu: 0,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    ui
}

fn named<'a>(tree: &'a AccessTree, name: &str) -> &'a AccessNode {
    tree.nodes
        .iter()
        .find(|node| node.name == name || node.automation_id == Some(name))
        .unwrap_or_else(|| panic!("{name} is not exposed"))
}

fn expand(ui: &mut Ui<Picker>, name: &str, open: bool) {
    let id = named(&ui.access(MAIN).unwrap(), name).id;
    send(
        ui,
        Event::Action {
            id,
            action: Action::Expand(open),
        },
    );
}

#[test]
fn combo_boxes_expand_to_their_items() {
    let mut ui = picker();
    ui.access(MAIN).unwrap();
    let (tree, _) = present(&mut ui).unwrap();
    assert!(named(&tree, "fruit").focusable);
    let id = named(&tree, "fruit").id;
    send(&mut ui, Event::FocusIn);
    send(
        &mut ui,
        Event::Action {
            id,
            action: Action::Focus,
        },
    );
    present(&mut ui);

    expand(&mut ui, "fruit", true);
    let (tree, events) = present(&mut ui).unwrap();
    let fruit = named(&tree, "fruit");
    assert_eq!(fruit.expanded, Some(true));
    let items: Vec<_> = fruit
        .children
        .iter()
        .map(|&index| {
            let node = &tree.nodes[index];
            (node.name.as_str(), node.role, node.selected)
        })
        .collect();
    let item = |name, selected| (name, Some(Role::ListItem), Some(selected));
    assert_eq!(items, [item("Apple", false), item("Pear", false)]);
    assert!(events.contains(&AccessEvent::Expanded(id)), "{events:?}");

    // Expanding an expanded combo box leaves it open.
    expand(&mut ui, "fruit", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "fruit").expanded, Some(true));

    let pear = named(&tree, "Pear").id;
    send(
        &mut ui,
        Event::Action {
            id: pear,
            action: Action::Select,
        },
    );
    let (tree, events) = present(&mut ui).unwrap();
    let fruit = named(&tree, "fruit");
    assert_eq!(fruit.value.as_deref(), Some("Pear"));
    assert_eq!(fruit.expanded, Some(false));
    assert!(events.contains(&AccessEvent::Value(id)), "{events:?}");
    assert!(events.contains(&AccessEvent::Expanded(id)), "{events:?}");

    // The chosen item is selected when the list opens again.
    expand(&mut ui, "fruit", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "Pear").selected, Some(true));
    assert_eq!(named(&tree, "Apple").selected, Some(false));

    // Opening focuses the selected item, as WinUI does, rather than the first, and closing
    // returns focus to the combo box, each reported to the screen reader.
    expand(&mut ui, "fruit", false);
    present(&mut ui);
    expand(&mut ui, "fruit", true);
    let (tree, events) = present(&mut ui).unwrap();
    let pear = named(&tree, "Pear").id;
    assert_eq!(tree.focus, Some(pear));
    assert!(events.contains(&AccessEvent::Focus(pear)), "{events:?}");
    expand(&mut ui, "fruit", false);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "fruit").expanded, Some(false));
    assert_eq!(tree.focus, Some(id));
    assert!(events.contains(&AccessEvent::Focus(id)), "{events:?}");
}

/// The selected item of a long list is scrolled into view when the list opens.
#[test]
fn combo_boxes_open_at_their_selected_item() {
    struct Long;
    impl Component for Long {
        type Message = ();
        fn update(&mut self, _: (), _: &mut Context<Self>) {}
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            let items = (0..40).map(|index| format!("Item {index}"));
            column().child(combo_box(items, Some(35)).id("long")).into()
        }
    }
    let mut ui = new_ui(Long);
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let id = named(&ui.access(MAIN).unwrap(), "long").id;
    send(&mut ui, Event::FocusIn);
    send(
        &mut ui,
        Event::Action {
            id,
            action: Action::Expand(true),
        },
    );
    let (tree, _) = present(&mut ui).unwrap();
    let item = named(&tree, "Item 35");
    assert_eq!(tree.focus, Some(item.id));
    assert_eq!(
        item.visible.height(),
        item.bounds.height(),
        "{:?}",
        item.visible
    );
}

#[test]
fn expanding_clicks_only_when_the_state_differs() {
    let mut ui = picker();
    ui.access(MAIN).unwrap();
    let (tree, _) = present(&mut ui).unwrap();
    let id = named(&tree, "Details").id;

    expand(&mut ui, "Details", false);
    assert_eq!(ui.component().toggles, 0);
    expand(&mut ui, "Details", true);
    let (tree, events) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "Details").expanded, Some(true));
    assert!(events.contains(&AccessEvent::Expanded(id)), "{events:?}");
    expand(&mut ui, "Details", true);
    assert_eq!(ui.component().toggles, 1);
    expand(&mut ui, "Details", false);
    assert_eq!((ui.component().details, ui.component().toggles), (false, 2));
}

#[test]
fn expanding_a_popup_anchor_is_idempotent() {
    let mut ui = picker();
    ui.access(MAIN).unwrap();
    present(&mut ui);

    expand(&mut ui, "more", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(true));

    // Expanding an open popup leaves it open.
    expand(&mut ui, "more", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(true));
    expand(&mut ui, "more", false);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(false));
}
