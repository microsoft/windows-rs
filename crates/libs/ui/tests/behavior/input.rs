use super::*;

/// Keyed buttons "Item n", 100 by 40, in a column, which the application reorders and disables.
struct Items {
    items: Vec<u32>,
    disabled: Vec<u32>,
    clicks: Vec<u32>,
}

#[derive(Clone)]
enum ItemsMessage {
    Click(u32),
    Set(Vec<u32>),
    Disable(Vec<u32>),
}

impl Component for Items {
    type Message = ItemsMessage;

    fn update(&mut self, message: ItemsMessage, _: &mut Context<Self>) {
        match message {
            ItemsMessage::Click(item) => self.clicks.push(item),
            ItemsMessage::Set(items) => self.items = items,
            ItemsMessage::Disable(items) => self.disabled = items,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .children(self.items.iter().map(|item| {
                button(format!("Item {item}"))
                    .key(*item)
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .enabled(!self.disabled.contains(item))
                    .on_click(cx.message(ItemsMessage::Click(*item)))
            }))
            .into()
    }
}

fn items(items: &[u32]) -> Harness<Items> {
    Harness::new(Items {
        items: items.to_vec(),
        disabled: Vec::new(),
        clicks: Vec::new(),
    })
    .size(300.0, 300.0)
}

fn item_name(item: u32) -> String {
    format!("Item {item}")
}

#[test]
#[should_panic(expected = "duplicate sibling key")]
fn duplicate_sibling_keys_are_rejected_on_first_view() {
    items(&[2, 1, 2]);
}

#[test]
fn keypad_and_zoom_shortcuts_reach_the_container_with_a_button_focused() {
    struct Keypad(Vec<VirtualKey>);

    impl Component for Keypad {
        type Message = VirtualKey;

        fn update(&mut self, key: VirtualKey, _: &mut Context<Self>) {
            self.0.push(key);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut keys =
                column().child(button("Focused button").on_click(cx.message(VirtualKey::Other)));
            for key in shortcut_keys() {
                keys = keys.on_key(key, cx.message(key));
            }
            keys.into()
        }
    }

    fn shortcut_keys() -> Vec<VirtualKey> {
        (0..10)
            .map(VirtualKey::NumberPad)
            .chain([
                VirtualKey::Add,
                VirtualKey::Subtract,
                VirtualKey::Multiply,
                VirtualKey::Divide,
                VirtualKey::Decimal,
                VirtualKey::Enter,
                VirtualKey::Plus,
                VirtualKey::Minus,
            ])
            .collect()
    }

    let mut harness = Harness::new(Keypad(Vec::new())).size(300.0, 300.0);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Focused button");
    for key in shortcut_keys() {
        harness.key(key);
    }
    assert_eq!(harness.component().0, shortcut_keys());

    // Main-keyboard digits, Num Lock-off navigation, and modified keypad keys are not keypad
    // digit shortcuts.
    harness.key(VirtualKey::Digit(b'1'));
    harness.key(VirtualKey::End);
    harness.key(Shortcut::new(VirtualKey::NumberPad(1)).shift());
    assert_eq!(harness.component().0, shortcut_keys());
}

#[test]
fn a_window_root_keeps_selection_only_for_the_same_key() {
    check_field_key(|_, field| field);
}

#[test]
fn a_list_header_keeps_selection_only_for_the_same_key() {
    check_field_key(|cx, field| {
        cx.list(0, 30.0, |_, _, _| unreachable!())
            .header(field)
            .into()
    });
}

fn check_field_key(wrap: fn(&mut ViewContext<KeyedField>, Element) -> Element) {
    let mut harness = Harness::new(KeyedField { key: 1, wrap });
    harness.send(None);
    harness.send(Some(1));
    assert_eq!(harness.find(Query::id("field")).selection(), Some(1..4));
    harness.send(Some(2));
    assert_eq!(harness.find(Query::id("field")).selection(), Some(0..0));
}

struct KeyedField {
    key: u64,
    wrap: fn(&mut ViewContext<Self>, Element) -> Element,
}

impl Component for KeyedField {
    type Message = Option<u64>;

    fn update(&mut self, key: Self::Message, cx: &mut Context<Self>) {
        if let Some(key) = key {
            self.key = key;
        } else {
            cx.select_text("field", 1..4);
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.wrap)(cx, text_field("hello").id("field").key(self.key).into())
    }
}

#[test]
fn focus_follows_unkeyed_position_when_a_sibling_gains_or_loses_a_key() {
    let mut harness = flag(|unkeyed| {
        let first = button("First");
        column()
            .child(if unkeyed { first } else { first.key(1u32) })
            .child(button("Second"))
            .into()
    });
    assert_eq!(focused(&harness), "First");
    harness.send(false);
    assert_eq!(focused(&harness), "Second");
    harness.send(true);
    assert_eq!(focused(&harness), "First");
}

#[test]
fn keyed_children_keep_identity_and_focus_when_reordered() {
    let mut harness = items(&[1, 2, 3]);
    let found: Vec<_> = (1..=3)
        .map(|item| harness.find(Query::name(&item_name(item))))
        .collect();
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 2");

    harness.send(ItemsMessage::Set(vec![3, 2, 1]));
    // Each name still belongs to the element it did before the reorder.
    for (found, item) in found.iter().zip(1..) {
        assert_eq!(harness.find(found).name(), item_name(item));
    }
    let order: Vec<_> = harness
        .find_all(&Query::role(Role::Button))
        .iter()
        .map(|found| found.name().to_string())
        .collect();
    assert_eq!(order, ["Item 3", "Item 2", "Item 1"]);
    assert_eq!(focused(&harness), "Item 2");

    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 1");
}

#[test]
fn removing_the_focused_element_clears_focus() {
    let mut harness = items(&[1, 2]);
    harness.click(Query::name("Item 2"));
    assert_eq!(harness.component().clicks, [2]);
    assert_eq!(focused(&harness), "Item 2");

    harness.send(ItemsMessage::Set(vec![1]));
    assert!(harness.focused().is_none());
}

#[test]
fn fill_divides_remaining_space_by_weight() {
    let harness = app(|_| {
        row()
            .child(label("fixed").width(Length::Fixed(100.0)))
            .child(label("one").width(Length::Fill(1.0)))
            .child(label("two").width(Length::Fill(2.0)))
            .into()
    });
    let widths: Vec<_> = ["fixed", "one", "two"]
        .map(|name| harness.find(Query::name(name)).bounds().width())
        .into();
    // Shares of 200 / 3 and 400 / 3, with edges rounded to whole pixels.
    assert_eq!(widths, [100.0, 67.0, 133.0]);
}

#[test]
fn tab_traverses_in_tree_order_and_wraps() {
    let mut harness = items(&[1, 2, 3]);
    // The window starts with its first element focused.
    let mut forward = vec![focused(&harness)];
    for _ in 0..3 {
        harness.key(VirtualKey::Tab);
        forward.push(focused(&harness));
    }
    assert_eq!(forward, ["Item 1", "Item 2", "Item 3", "Item 1"]);

    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "Item 3");
}

#[test]
fn enter_and_space_click_the_focused_button() {
    let mut harness = items(&[1, 2]);
    assert_eq!(focused(&harness), "Item 1");
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [1]);
    harness.key(VirtualKey::Space);
    assert_eq!(harness.component().clicks, [1, 1]);
}

#[test]
fn pointer_click_requires_release_over_pressed_button() {
    let mut harness = items(&[1, 2]);
    harness.drag(Query::name("Item 1"), Query::name("Item 2"));
    assert!(harness.component().clicks.is_empty());

    harness.click(Query::name("Item 2"));
    assert_eq!(harness.component().clicks, [2]);
}

#[test]
fn disabled_buttons_ignore_input() {
    let mut harness = items(&[1, 2, 3]);
    harness.send(ItemsMessage::Disable(vec![2]));
    assert!(!harness.find(Query::name("Item 2")).is_enabled());

    // Pressing a disabled button neither clicks it nor takes focus from the first button.
    assert_eq!(focused(&harness), "Item 1");
    harness.click(Query::name("Item 2"));
    assert_eq!(focused(&harness), "Item 1");
    assert!(harness.component().clicks.is_empty());

    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 3");
    harness.key(VirtualKey::Space);
    assert_eq!(harness.component().clicks, [3]);
}

#[test]
fn disabling_the_focused_button_moves_focus() {
    let mut harness = items(&[1, 2, 3]);
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 2");

    harness.send(ItemsMessage::Disable(vec![2]));
    assert_eq!(focused(&harness), "Item 3");

    harness.send(ItemsMessage::Disable(vec![2, 3]));
    assert_eq!(focused(&harness), "Item 1");

    harness.send(ItemsMessage::Disable(vec![1, 2, 3]));
    assert!(harness.focused().is_none());

    // Without focus, Tab goes to the first element and Shift+Tab to the last.
    harness.send(ItemsMessage::Disable(Vec::new()));
    assert!(harness.focused().is_none());
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 1");
    harness.send(ItemsMessage::Disable(vec![1, 2, 3]));
    harness.send(ItemsMessage::Disable(Vec::new()));
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    assert_eq!(focused(&harness), "Item 3");
}

#[derive(Clone, Debug, PartialEq)]
enum DragMessage {
    Drag(Drag),
    Click,
    Modal(bool),
    Handle(bool),
}

/// A draggable stack, Moving, 100 by 20 at (10, 0), above a stack, Clickable, 100 by 20 at
/// (0, 20), that clicks and drags.
struct Dragger {
    drags: Vec<Drag>,
    clicks: usize,
    modal: bool,
    handle: bool,
}

impl Component for Dragger {
    type Message = DragMessage;

    fn update(&mut self, message: DragMessage, _: &mut Context<Self>) {
        match message {
            DragMessage::Drag(drag) => self.drags.push(drag),
            DragMessage::Click => self.clicks += 1,
            DragMessage::Modal(open) => self.modal = open,
            DragMessage::Handle(handle) => self.handle = handle,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let moving = row()
            .align(Align::Start)
            .child(row().width(Length::Fixed(10.0)))
            .child(
                row()
                    .name("Moving")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(20.0))
                    .on_drag(cx.callback(DragMessage::Drag)),
            );
        let mut clickable = row()
            .name("Clickable")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(20.0))
            .on_click(cx.message(DragMessage::Click));
        if self.handle {
            clickable = clickable.on_drag(cx.callback(DragMessage::Drag));
        }
        let mut page = column().align(Align::Start).child(moving).child(clickable);
        if self.modal {
            page = page.child(modal(button("Dialog")));
        }
        page.into()
    }
}

fn dragger() -> Harness<Dragger> {
    Harness::new(Dragger {
        drags: Vec::new(),
        clicks: 0,
        modal: false,
        handle: true,
    })
    .size(300.0, 300.0)
}

/// The phase, position, and movement of each drag reported.
fn drags(harness: &Harness<Dragger>) -> Vec<(DragPhase, f32, f32, f32, f32)> {
    harness
        .component()
        .drags
        .iter()
        .map(|drag| (drag.phase, drag.x, drag.y, drag.dx, drag.dy))
        .collect()
}

#[test]
fn drags_report_positions_relative_to_the_stack_and_focus_it() {
    let mut harness = dragger();
    // From the center of Moving, (60, 10), to the center of Clickable, (50, 30).
    harness.drag(Query::name("Moving"), Query::name("Clickable"));
    assert_eq!(
        drags(&harness),
        [
            (DragPhase::Start, 50.0, 10.0, 0.0, 0.0),
            (DragPhase::Move, 40.0, 30.0, -10.0, 20.0),
            (DragPhase::End, 40.0, 30.0, -10.0, 20.0),
        ]
    );
    let fractions: Vec<_> = harness
        .component()
        .drags
        .iter()
        .map(|drag| (drag.fraction_x(), drag.width, drag.height))
        .collect();
    assert_eq!(fractions[0], (0.5, 100.0, 20.0));
    assert_eq!(fractions[2].0, 0.4);
    assert_eq!(harness.component().clicks, 0);
    assert_eq!(focused(&harness), "Moving");
}

#[test]
fn a_clickable_stack_clicks_and_drags_without_clicking() {
    let mut harness = dragger();
    harness.click(Query::name("Clickable"));
    assert!(harness.component().drags.is_empty());
    assert_eq!(harness.component().clicks, 1);
    assert_eq!(focused(&harness), "Clickable");

    // The keyboard clicks.
    harness.key(VirtualKey::Space);
    assert_eq!(harness.component().clicks, 2);

    // Leaving the drag distance starts the drag where the pointer is, here the center of Moving,
    // (60, 10), and the release ends it without a click.
    harness.drag(Query::name("Clickable"), Query::name("Moving"));
    assert_eq!(
        drags(&harness),
        [
            (DragPhase::Start, 60.0, -10.0, 10.0, -20.0),
            (DragPhase::End, 60.0, -10.0, 10.0, -20.0),
        ]
    );
    assert_eq!(harness.component().clicks, 2);
}

#[test]
fn a_modal_ends_the_drag_beneath_it() {
    let mut ui = dragging();
    ui.send(DragMessage::Modal(true));
    ui.pointer(Pointer::Move(Vector2::new(80.0, 30.0)));
    ui.send(DragMessage::Modal(false));
    finish_interrupted_drag(ui);
}

#[test]
fn restoring_a_drag_handler_while_minimized_does_not_resume_a_drag() {
    let mut ui = dragging().size(0.0, 0.0);
    ui.send(DragMessage::Handle(false));
    ui.send(DragMessage::Handle(true));
    finish_interrupted_drag(ui.size(300.0, 300.0));
}

#[test]
fn restoring_a_drag_handler_does_not_resume_a_drag() {
    let mut ui = dragging();
    ui.send(DragMessage::Handle(false));
    ui.send(DragMessage::Handle(true));
    finish_interrupted_drag(ui);
}

fn dragging() -> Harness<Dragger> {
    let mut ui = dragger();
    ui.pointer(Pointer::Down(Vector2::new(10.0, 30.0), 1));
    ui.pointer(Pointer::Move(Vector2::new(50.0, 30.0)));
    assert_eq!(ui.component().drags[0].phase, DragPhase::Start);
    ui
}

fn finish_interrupted_drag(mut ui: Harness<Dragger>) {
    ui.pointer(Pointer::Up(Vector2::new(90.0, 30.0)));
    assert_eq!(ui.component().drags.len(), 1);
    assert_eq!(ui.component().clicks, 0);
    ui.click(Query::name("Clickable"));
    assert_eq!(ui.component().clicks, 1);
}

#[test]
fn a_grouped_window_root_fits_to_its_content() {
    struct FitRoot {
        drags: Vec<Drag>,
    }

    impl Component for FitRoot {
        type Message = Drag;

        fn update(&mut self, drag: Drag, _: &mut Context<Self>) {
            self.drags.push(drag);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            row()
                .name("Root")
                .width(Length::Fixed(300.0))
                .height(Length::Fixed(40.0))
                .fit_group(0)
                .on_drag(cx.callback(|drag| drag))
                .child(row().width(Length::Fixed(120.0)))
                .into()
        }
    }

    let mut harness = Harness::new(FitRoot { drags: Vec::new() }).size(400.0, 100.0);
    harness.drag(Query::name("Root"), Query::name("Root"));
    let starts: Vec<_> = harness
        .component()
        .drags
        .iter()
        .filter(|drag| drag.phase == DragPhase::Start)
        .map(|drag| drag.fit)
        .collect();
    assert_eq!(starts, [Some(120.0)]);
}

#[test]
fn a_tooltip_does_not_stop_the_pointer_reaching_what_is_inside() {
    struct Tips {
        clicks: usize,
    }

    impl Component for Tips {
        type Message = ();

        fn update(&mut self, (): (), _: &mut Context<Self>) {
            self.clicks += 1;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            column()
                .align(Align::Start)
                .child(
                    row()
                        .padding(10.0)
                        .tooltip("Group")
                        .child(button("Inner").tooltip("Inner"))
                        .child(button("Plain").on_click(cx.message(()))),
                )
                .child(
                    row()
                        .padding(6.0)
                        .on_click(cx.message(()))
                        .child(label("Labeled").tooltip("Label")),
                )
                .into()
        }
    }

    let mut harness = Harness::new(Tips { clicks: 0 }).size(300.0, 300.0);
    for name in ["Labeled", "Plain"] {
        // Rest the pointer so the tooltip shows before the click.
        harness.hover(Query::name(name));
        harness.advance(Duration::from_millis(400));
        harness.click(Query::name(name));
    }
    assert_eq!(harness.component().clicks, 2);
}

#[test]
fn a_space_press_is_cancelled_by_focus_moving_away() {
    let mut harness = items(&[1, 2]);
    assert_eq!(focused(&harness), "Item 1");
    harness.keyboard(Keyboard::Down(VirtualKey::Space.into()));
    harness.keyboard(Keyboard::Down(VirtualKey::Tab.into()));
    harness.keyboard(Keyboard::Up(VirtualKey::Tab));
    assert_eq!(focused(&harness), "Item 2");
    harness.keyboard(Keyboard::Up(VirtualKey::Space));
    assert!(harness.component().clicks.is_empty());
    // Returning focus does not restore the press.
    harness.keyboard(Keyboard::Down(VirtualKey::Space.into()));
    harness.key(Shortcut::new(VirtualKey::Tab).shift());
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Item 2");
    harness.keyboard(Keyboard::Up(VirtualKey::Space));
    assert!(harness.component().clicks.is_empty());
}
