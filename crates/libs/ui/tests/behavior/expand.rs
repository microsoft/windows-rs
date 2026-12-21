use super::*;

/// A named combo box of fruit, one named by its placeholder, an expander, and a popup whose
/// anchor wraps its button in a row.
struct Picker {
    fruit: Option<usize>,
    details: bool,
}

#[derive(Clone)]
enum Pick {
    Fruit(usize),
    Details(bool),
}

impl Component for Picker {
    type Message = Pick;

    fn update(&mut self, pick: Pick, _: &mut Context<Self>) {
        match pick {
            Pick::Fruit(index) => self.fruit = Some(index),
            Pick::Details(details) => self.details = details,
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
                column().child(button("Rename")),
            ))
            .into()
    }
}

fn picker() -> Harness<Picker> {
    Harness::new(Picker {
        fruit: None,
        details: false,
    })
    .size(300.0, 300.0)
}

#[test]
fn combo_boxes_expose_their_choice_and_take_focus() {
    let mut harness = picker();

    // The combo box is its button: the anchor is not exposed separately, and the placeholder
    // is not a value.
    let fruit = harness.find(Query::id("fruit"));
    assert_eq!(fruit.role(), Some(Role::ComboBox));
    assert_eq!(fruit.name(), "Fruit");
    assert_eq!(fruit.value(), Some(""));
    assert_eq!(fruit.expanded(), Some(false));
    assert!(
        harness
            .find_all(&Query::matching("anything", |_| true).inside(Query::id("fruit")))
            .is_empty()
    );
    assert!(harness.try_find(Query::name("Choose")).is_none());

    // Without a name, the placeholder names the combo box, as it does a text field.
    let crust = harness.find(Query::name("Pick a crust"));
    assert_eq!(crust.role(), Some(Role::ComboBox));
    assert_eq!(crust.value(), Some(""));

    // Focusing the combo box focuses its button, which is reported as the combo box. The
    // harness starts with it focused as the first Tab stop, so focus another first.
    harness.focus(Query::name("Pick a crust"));
    assert_eq!(focused(&harness), "Pick a crust");
    harness.focus(Query::id("fruit"));
    assert_eq!(
        harness.focused().unwrap().automation_id(),
        Some("fruit"),
        "{:?}",
        harness.focused()
    );
}

#[test]
fn expanders_are_buttons_that_report_their_state() {
    let harness = picker();
    let details = harness.find(Query::name("Details"));
    assert_eq!(details.role(), Some(Role::Button));
    assert_eq!(details.expanded(), Some(false));
}

#[test]
fn combo_boxes_open_with_f4_or_alt_down_and_close_with_alt_up() {
    let mut harness = picker();
    let fruit = |harness: &Harness<Picker>| harness.find(Query::id("fruit")).expanded();
    for open in [
        |harness: &mut Harness<Picker>| harness.key(VirtualKey::Function(4)),
        |harness: &mut Harness<Picker>| harness.alt_key(VirtualKey::Down),
    ] {
        harness.focus(Query::id("fruit"));
        open(&mut harness);
        assert_eq!(fruit(&harness), Some(true));
        assert_eq!(focused(&harness), "Apple");
        harness.alt_key(VirtualKey::Up);
        assert_eq!(fruit(&harness), Some(false));
        assert_eq!(harness.focused().unwrap().automation_id(), Some("fruit"));
    }

    // With other modifiers, and on a button that opens a popup, as WinUI's DropDownButton, they
    // do nothing.
    harness.focus(Query::id("fruit"));
    harness.key(Shortcut::new(VirtualKey::Function(4)).shift());
    assert_eq!(fruit(&harness), Some(false));
    harness.focus(Query::id("more"));
    harness.key(VirtualKey::Function(4));
    harness.alt_key(VirtualKey::Down);
    assert_eq!(harness.find(Query::id("more")).expanded(), Some(false));
}

#[test]
fn popup_anchors_follow_their_popup() {
    let mut harness = picker();
    assert_eq!(harness.find(Query::id("more")).expanded(), Some(false));

    harness.click(Query::id("more"));
    assert_eq!(harness.find(Query::id("more")).expanded(), Some(true));
    // Content of an open popup does not inherit the anchor's state.
    assert_eq!(harness.find(Query::name("Rename")).expanded(), None);

    harness.click_over(Query::id("more"));
    assert_eq!(harness.find(Query::id("more")).expanded(), Some(false));
}
