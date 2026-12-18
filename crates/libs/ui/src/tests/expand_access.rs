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
fn combo_boxes_expose_their_choice_and_expand_to_their_items() {
    let mut ui = picker();
    ui.access(MAIN).unwrap();
    let (tree, _) = present(&mut ui).unwrap();

    // The combo box is its button: the anchor is not exposed separately, and the placeholder
    // is not a value.
    let fruit = named(&tree, "fruit");
    assert_eq!(fruit.role, Some(Role::ComboBox));
    assert_eq!(fruit.name, "Fruit");
    assert_eq!(fruit.value.as_deref(), Some(""));
    assert_eq!(fruit.expanded, Some(false));
    assert!(fruit.children.is_empty());
    assert!(fruit.focusable);
    let id = fruit.id;

    // Without a name, the placeholder names the combo box, as it does a text field.
    let crust = named(&tree, "Pick a crust");
    assert_eq!(crust.role, Some(Role::ComboBox));
    assert_eq!(crust.value.as_deref(), Some(""));

    // Focusing the combo box focuses its button, which is reported as the combo box.
    send(&mut ui, Event::FocusIn);
    send(
        &mut ui,
        Event::Action {
            id,
            action: Action::Focus,
        },
    );
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(tree.focus, Some(id));

    expand(&mut ui, "fruit", true);
    let (tree, events) = present(&mut ui).unwrap();
    let fruit = named(&tree, "fruit");
    assert_eq!(fruit.expanded, Some(true));
    let items: Vec<_> = fruit
        .children
        .iter()
        .map(|&index| (tree.nodes[index].name.as_str(), tree.nodes[index].role))
        .collect();
    let item = |selected| Some(Role::ListItem(selected));
    assert_eq!(items, [("Apple", item(false)), ("Pear", item(false))]);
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
    assert_eq!(named(&tree, "Pear").role, Some(Role::ListItem(true)));
    assert_eq!(named(&tree, "Apple").role, Some(Role::ListItem(false)));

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
    let details = named(&tree, "Details");
    assert_eq!(details.role, Some(Role::Button));
    assert_eq!(details.expanded, Some(false));
    let id = details.id;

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
fn popup_anchors_follow_their_popup() {
    let mut ui = picker();
    ui.access(MAIN).unwrap();
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(false));

    expand(&mut ui, "more", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(true));
    // Content of an open popup does not inherit the anchor's state.
    assert_eq!(named(&tree, "Rename").expanded, None);

    expand(&mut ui, "more", true);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(true));
    expand(&mut ui, "more", false);
    let (tree, _) = present(&mut ui).unwrap();
    assert_eq!(named(&tree, "more").expanded, Some(false));
}
