use super::*;

pub(super) fn item(text: &str, message: u32, cx: &mut ViewContext<App>) -> Element {
    button(text)
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(40.0))
        .on_click(cx.message(message))
        .into()
}

pub(super) fn anchor() -> Element {
    button("Open")
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(40.0))
        .into()
}

/// Before at 0-40, Open at 40-80, Beneath at 80-120. The popup opens below Open with A at 84-124,
/// B at 124-164, and More at 164-204, whose own popup has Deep at 208-248.
fn popups(cx: &mut ViewContext<App>) -> Element {
    let more = popup(item("More", 12, cx), item("Deep", 20, cx));
    column()
        .align(Align::Start)
        .child(item("Before", 1, cx))
        .child(popup(
            anchor(),
            column()
                .name("Items")
                .child(item("A", 10, cx))
                .child(item("B", 11, cx))
                .child(more),
        ))
        .child(item("Beneath", 2, cx))
        .into()
}

/// The names of the anchors whose popups are open, outermost first.
pub(super) fn open<C: Component>(harness: &Harness<C>) -> Vec<String> {
    harness
        .find_all(&Query::matching("open anchor", |found| {
            found.expanded() == Some(true)
        }))
        .iter()
        .map(|found| found.name().to_string())
        .collect()
}

#[test]
fn popup_opens_from_its_anchor_and_closes_when_an_item_is_invoked() {
    let mut harness = app(popups);
    harness.click(Query::name("Open"));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "A");

    // A is drawn over Beneath, so it takes the pointer.
    let cover = harness.covered_by(Query::name("Beneath")).unwrap();
    assert_eq!(cover.name(), "A");

    harness.click(Query::name("B"));
    assert_eq!(harness.component().clicks, [11]);
    assert!(open(&harness).is_empty());
    assert_eq!(focused(&harness), "Open");
}

#[test]
fn popup_with_builds_its_content_only_while_open() {
    use std::sync::atomic::{AtomicU32, Ordering};
    static BUILDS: AtomicU32 = AtomicU32::new(0);
    let mut harness = app(|cx| {
        let deep = item("Deep", 20, cx);
        popup_with(anchor(), move || {
            BUILDS.fetch_add(1, Ordering::Relaxed);
            deep
        })
        .into()
    });
    let builds = || BUILDS.load(Ordering::Relaxed);
    harness.send(0);
    assert_eq!(builds(), 0);
    harness.click(Query::name("Open"));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(builds(), 1);
    harness.click_over(Query::name("Open"));
    harness.send(0);
    assert!(open(&harness).is_empty());
    assert_eq!(builds(), 1);
}

#[test]
fn press_outside_a_popup_only_closes_it() {
    let mut harness = app(popups);
    harness.click(Query::name("Open"));
    harness.click_over(Query::name("Before"));
    assert!(open(&harness).is_empty());
    assert!(harness.component().clicks.is_empty());
    harness.click(Query::name("Before"));
    assert_eq!(harness.component().clicks, [1]);

    // Pressing the anchor closes the popup rather than opening it again, so the press does not
    // reach the anchor.
    harness.click(Query::name("Open"));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(
        harness.covered_by(Query::name("Open")).unwrap().name(),
        "Items"
    );
    harness.click_over(Query::name("Open"));
    assert!(open(&harness).is_empty());
    assert_eq!(harness.component().clicks, [1]);
}

#[test]
fn a_modal_keeps_only_the_popup_whose_content_contains_it() {
    struct Page {
        in_anchor: bool,
        shown: bool,
    }

    impl Component for Page {
        type Message = bool;

        fn update(&mut self, shown: bool, _: &mut Context<Self>) {
            self.shown = shown;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut anchor = column().child(button("Open"));
            let mut content = column().child(button("Item"));
            if self.shown {
                let dialog = modal(column().child(button("First")).child(button("Last")))
                    .on_dismiss(cx.message(false));
                if self.in_anchor {
                    anchor = anchor.child(dialog);
                } else {
                    content = content.child(dialog);
                }
            }
            popup(anchor, content).non_blocking().into()
        }
    }

    for in_anchor in [true, false] {
        let mut ui = Harness::new(Page {
            in_anchor,
            shown: false,
        });
        ui.click(Query::name("Open"));
        assert_eq!(focused(&ui), "Item");
        ui.send(true);
        assert_eq!(focused(&ui), "First");
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "Last");
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "First");
        ui.key(VirtualKey::Escape);
        assert!(!ui.component().shown);
        assert_eq!(ui.try_find(Query::name("Item")).is_some(), !in_anchor);
        assert_eq!(focused(&ui), if in_anchor { "Open" } else { "Item" });
    }
}

#[test]
fn closing_a_popup_for_an_anchor_modal_drops_its_content_modal() {
    let mut ui = flag(|initial| {
        let mut anchor = column().child(button("Open"));
        let mut content = column().child(button("Item"));
        if !initial {
            anchor = anchor.child(modal(button("Stay")));
            content = content.child(modal(button("Removed")));
        }
        popup(anchor, content)
            .open(true, Callback::new(|_| {}))
            .into()
    });
    assert_eq!(focused(&ui), "Item");
    for _ in 0..2 {
        ui.send(false);
        assert_eq!(focused(&ui), "Stay");
        assert!(ui.try_find(Query::name("Removed")).is_none());
    }
}

#[test]
fn a_popup_opening_with_a_modal_still_returns_focus_to_its_anchor() {
    let mut ui = flag(|show| {
        let mut content = column().child(button("Item"));
        if show {
            content = content.child(modal(button("Close")));
        }
        popup(button("Open"), content).into()
    });
    ui.click(Query::name("Open"));
    assert_eq!(focused(&ui), "Close");
    ui.send(false);
    assert_eq!(focused(&ui), "Item");
    ui.focus(Query::name("Item"));
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Open");
}

#[test]
fn closing_a_popup_before_its_dialog_returns_focus_to_the_anchor() {
    let mut ui = flag(|closed| {
        popup(button("Open"), column().child(modal(button("Close"))))
            .open(!closed, Callback::new(|_| {}))
            .into()
    });
    assert_eq!(focused(&ui), "Open");
    ui.send(false);
    assert_eq!(focused(&ui), "Close");
    ui.send(true);
    assert_eq!(focused(&ui), "Open");
}

#[test]
fn focus_returns_through_a_dialog_and_popup_changed_in_the_same_view() {
    let state = Rc::new(Cell::new((false, false)));
    let view = state.clone();
    let mut ui = built(move || {
        let (open, dialog) = view.get();
        let mut anchor = column().child(button("Open"));
        let mut content = column().child(button("Item"));
        if dialog {
            let close = modal(button("Close"));
            if open {
                content = content.child(close);
            } else {
                anchor = anchor.child(close);
            }
        }
        popup(anchor, content)
            .open(open, Callback::new(|_| {}))
            .into()
    });
    assert_eq!(focused(&ui), "Open");
    for (open, dialog, expected) in [
        (false, true, "Close"),
        (true, false, "Item"),
        (false, false, "Open"),
        (true, false, "Item"),
        (true, true, "Close"),
        (false, false, "Open"),
    ] {
        state.set((open, dialog));
        ui.send(());
        assert_eq!(focused(&ui), expected);
    }
}

#[test]
fn escape_closes_the_popup_drawn_over_its_anchors_menu() {
    let mut ui = app(|_| {
        popup(
            row()
                .child(button("Show"))
                .child(popup(button("More"), label("Menu"))),
            label("Hint"),
        )
        .non_blocking()
        .into()
    });
    ui.click(Query::name("Show"));
    ui.click(Query::name("More"));
    ui.find(Query::name("Hint"));
    ui.find(Query::name("Menu"));
    ui.key(VirtualKey::Escape);
    assert!(ui.try_find(Query::name("Hint")).is_none());
    ui.find(Query::name("Menu"));
}

#[test]
fn non_blocking_popup_shields_its_padding_but_not_its_neighbors() {
    let mut ui = app(|cx| {
        column()
            .align(Align::Start)
            .child(popup(button("Neighbor"), button("Menu")).context())
            .child(popup(anchor(), column().padding(24.0).child(button("Hint"))).non_blocking())
            .child(item("Beneath", 1, cx))
            .into()
    });
    ui.click(Query::name("Open"));
    let bounds = ui.find(Query::name("Beneath")).bounds();
    let point = Vector2::new(bounds.left + 8.0, bounds.top + 12.0);
    ui.pointer(Pointer::Down(point, 1));
    ui.pointer(Pointer::Up(point));
    assert!(ui.component().clicks.is_empty());
    ui.right_click(Query::name("Neighbor"));
    assert_eq!(focused(&ui), "Menu");
    ui.find(Query::name("Hint"));
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Menu");
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Open");
}

#[test]
fn non_blocking_popup_passes_presses_only_as_far_as_the_dialog() {
    let mut ui = app(|cx| {
        column()
            .align(Align::Start)
            .child(item("Outside", 1, cx))
            .child(modal(
                column()
                    .child(item("Inside", 2, cx))
                    .child(popup(anchor(), label("Hint")).non_blocking()),
            ))
            .into()
    });
    ui.click(Query::name("Open"));
    ui.click_over(Query::name("Outside"));
    assert!(ui.component().clicks.is_empty());
    ui.click(Query::name("Inside"));
    assert_eq!(ui.component().clicks, [2]);
    ui.find(Query::name("Hint"));
    ui.key(VirtualKey::Escape);
    assert!(ui.try_find(Query::name("Hint")).is_none());
    ui.find(Query::name("Inside"));
}

#[test]
fn non_blocking_popup_does_not_bypass_an_enclosing_menu() {
    let mut ui = app(|cx| {
        column()
            .child(item("Before", 1, cx))
            .child(popup(
                button("Menu"),
                popup(anchor(), label("Hint")).non_blocking(),
            ))
            .into()
    });
    ui.click(Query::name("Menu"));
    ui.click(Query::name("Open"));
    ui.find(Query::name("Hint"));
    ui.click_over(Query::name("Before"));
    assert!(open(&ui).is_empty());
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn non_blocking_popup_keeps_the_wheel_inside_its_content() {
    let mut ui = app(|cx| {
        scroll_view(
            column()
                .child(item("Before", 1, cx))
                .child(popup(anchor(), item("Hint", 2, cx)).non_blocking())
                .child(row().height(Length::Fixed(400.0))),
        )
        .into()
    });
    ui.click(Query::name("Open"));
    let before = ui.find(Query::name("Open")).bounds().top;
    ui.wheel(Query::name("Hint"), -1.0);
    assert_eq!(ui.find(Query::name("Open")).bounds().top, before);
    ui.wheel(Query::name("Before"), -1.0);
    assert!(ui.find(Query::name("Open")).bounds().top < before);
}

#[test]
fn an_open_combo_box_takes_presses_on_its_list() {
    let mut harness = app(|_| combo_box(["One", "Two"], Some(0)).into());
    harness.click(Query::role(Role::ComboBox));
    assert_eq!(
        harness.find(Query::role(Role::ComboBox)).expanded(),
        Some(true)
    );
    assert!(harness.covered_by(Query::role(Role::ComboBox)).is_none());
}

#[test]
fn tab_leaves_a_popup_without_tab_stops_but_not_its_dialog() {
    let mut ui = app(|_| {
        column()
            .child(button("Outside"))
            .child(modal(
                column()
                    .child(popup(anchor(), label("Hint")))
                    .child(button("Next"))
                    .child(button("Last")),
            ))
            .into()
    });
    let tab = Shortcut::new(VirtualKey::Tab);
    for (key, expected, back) in [(tab, "Next", tab.shift()), (tab.shift(), "Last", tab)] {
        assert_eq!(focused(&ui), "Open");
        ui.key(VirtualKey::Enter);
        ui.find(Query::name("Hint"));
        ui.key(key);
        assert_eq!(focused(&ui), expected);
        assert!(ui.try_find(Query::name("Hint")).is_none());
        ui.key(back);
    }
}

#[test]
fn tab_only_asks_the_topmost_popup_to_close() {
    let mut ui = app(|cx| {
        column()
            .child(popup(button("First"), label("First hint")).open(true, cx.callback(|_| 1)))
            .child(popup(button("Second"), label("Second hint")).open(true, cx.callback(|_| 2)))
            .into()
    });
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.component().clicks, [2]);
    assert_eq!(focused(&ui), "First");
}

#[test]
fn tab_stays_in_a_modal_without_tab_stops() {
    let mut ui = app(|_| {
        column()
            .child(button("Outside"))
            .child(modal(label("Wait")))
            .into()
    });
    ui.key(VirtualKey::Tab);
    assert!(ui.focused().is_none());
    ui.find(Query::name("Wait"));
}

#[test]
fn popup_keeps_keyboard_focus_until_it_closes() {
    let mut harness = app(popups);
    assert_eq!(focused(&harness), "Before");
    harness.key(VirtualKey::Tab);
    harness.key(VirtualKey::Enter);
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "A");

    let mut order = Vec::new();
    for _ in 0..3 {
        harness.key(VirtualKey::Tab);
        order.push(focused(&harness));
    }
    harness.key(VirtualKey::Up);
    order.push(focused(&harness));
    harness.key(VirtualKey::Down);
    order.push(focused(&harness));
    assert_eq!(order, ["B", "More", "A", "More", "A"]);

    harness.key(VirtualKey::Escape);
    assert!(open(&harness).is_empty());
    assert_eq!(focused(&harness), "Open");
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Beneath");
    assert!(harness.component().clicks.is_empty());
}

#[test]
fn nested_popups_close_innermost_first() {
    let mut harness = app(popups);
    harness.click(Query::name("Open"));
    harness.click(Query::name("More"));
    assert_eq!(open(&harness), ["Open", "More"]);
    assert_eq!(focused(&harness), "Deep");

    harness.key(VirtualKey::Escape);
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "More");

    // A press in the outer popup closes only the inner one.
    harness.key(VirtualKey::Enter);
    assert_eq!(open(&harness), ["Open", "More"]);
    harness.click_over(Query::name("A"));
    assert_eq!(open(&harness), ["Open"]);

    // Invoking an item in the inner popup closes both.
    harness.click(Query::name("More"));
    harness.click(Query::name("Deep"));
    assert!(open(&harness).is_empty());
    assert_eq!(focused(&harness), "Open");
    assert_eq!(harness.component().clicks, [12, 12, 12, 20]);
}

#[test]
fn popup_content_blocks_input_beneath_and_does_not_scroll_its_view() {
    // The scroll view ends at 60 and Beneath is at 60-100. The content at 44-164 ends with items
    // at 84-124 and 124-164.
    let mut harness = app(|cx| {
        let content = column()
            .name("Content")
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(120.0))
            .justify(Align::End)
            .child(item("One", 3, cx))
            .child(item("Two", 4, cx));
        let scrolled = column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .child(row().height(Length::Fixed(100.0)));
        column()
            .align(Align::Start)
            .child(scroll_view(scrolled).height(Length::Fixed(60.0)))
            .child(item("Beneath", 2, cx))
            .into()
    });
    let anchor = harness.find(Query::name("Open")).bounds();
    harness.click(Query::name("Open"));
    let content = harness.find(Query::name("Content")).bounds();
    assert_eq!(content, Rect::new(0.0, 44.0, 80.0, 164.0));

    let cover = harness.covered_by(Query::name("Beneath")).unwrap();
    assert_eq!(cover.name(), "Content");
    harness.click_over(Query::name("Beneath"));
    assert!(harness.component().clicks.is_empty());
    assert_eq!(open(&harness), ["Open"]);

    // Focus within the content does not scroll the view around the popup.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Two");
    assert_eq!(harness.find(Query::name("Open")).bounds(), anchor);
}

#[test]
fn popup_opens_above_when_there_is_more_room_and_stays_in_the_window() {
    // The anchor is at 250-350 by 220-260; 36 pixels remain below it and 216 above.
    let mut harness = app(|_| {
        let content = row()
            .name("Content")
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(120.0));
        column()
            .align(Align::Start)
            .child(row().height(Length::Fixed(220.0)))
            .child(
                row()
                    .child(row().width(Length::Fixed(250.0)))
                    .child(popup(anchor(), content)),
            )
            .into()
    });
    harness.click(Query::name("Open"));
    let content = harness.find(Query::name("Content")).bounds();
    assert_eq!(content, Rect::new(220.0, 96.0, 300.0, 216.0));
}

#[test]
fn popup_is_sized_in_the_layout_as_its_anchor() {
    // The anchor fills the height left under a fixed row and keeps its limits.
    let harness = app(|_| {
        let anchor = column()
            .name("Anchor")
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .min_width(320.0);
        column()
            .child(row().height(Length::Fixed(100.0)))
            .child(context_menu(anchor, [menu_item("A")]))
            .into()
    });
    let bounds = harness.find(Query::name("Anchor")).bounds();
    assert_eq!(bounds, Rect::new(0.0, 100.0, 320.0, 300.0));
}

/// A popup the application opens and closes, as a calendar flyout: Next changes the month
/// without closing it, and a day closes it. Requests are recorded and applied unless `deaf`.
/// With `context`, it opens on context requests rather than its anchor.
struct Flyout {
    open: bool,
    deaf: bool,
    context: bool,
    month: u32,
    requests: Vec<bool>,
}

impl Flyout {
    fn new(context: bool) -> Harness<Self> {
        Harness::new(Self {
            open: false,
            deaf: true,
            context,
            month: 0,
            requests: Vec::new(),
        })
        .size(300.0, 300.0)
    }
}

#[derive(Clone)]
enum FlyoutMessage {
    Request(bool),
    /// Applies requests from now on.
    Listen,
    Next,
    Day,
    Show,
    /// Opens it with focus on Day, as a calendar opens on the chosen date.
    ShowDay,
}

impl Component for Flyout {
    type Message = FlyoutMessage;

    fn update(&mut self, message: FlyoutMessage, cx: &mut Context<Self>) {
        match message {
            FlyoutMessage::Request(open) => {
                self.requests.push(open);
                if !self.deaf {
                    self.open = open;
                }
            }
            FlyoutMessage::Listen => self.deaf = false,
            FlyoutMessage::Next => self.month += 1,
            FlyoutMessage::Day => self.open = false,
            FlyoutMessage::Show => self.open = true,
            FlyoutMessage::ShowDay => {
                self.open = true;
                cx.focus("day");
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let button = |text: &'static str, message| {
            button(text)
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(message))
        };
        let content = column()
            .name("Calendar")
            .child(button("Next", FlyoutMessage::Next))
            .child(button("Day", FlyoutMessage::Day).id("day"));
        let mut flyout = popup(anchor(), content);
        if self.context {
            flyout = flyout.context();
        }
        column()
            .align(Align::Start)
            .child(flyout.open(self.open, cx.callback(FlyoutMessage::Request)))
            .into()
    }
}

#[test]
fn application_decides_whether_a_declared_popup_is_open() {
    let mut harness = Flyout::new(false);

    // Invoking the anchor only asks, so an application that does not answer keeps it closed.
    harness.click(Query::name("Open"));
    assert_eq!(harness.component().requests, [true]);
    assert!(open(&harness).is_empty());

    harness.send(FlyoutMessage::Listen);
    harness.click(Query::name("Open"));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Next");

    // Invoking its content does not close it.
    harness.click(Query::name("Next"));
    assert_eq!(harness.component().month, 1);
    assert_eq!(open(&harness), ["Open"]);

    // Declaring it closed closes it, drops its content, and returns focus to the anchor.
    harness.click(Query::name("Day"));
    assert!(open(&harness).is_empty());
    assert!(harness.try_find(Query::name("Next")).is_none());
    assert_eq!(focused(&harness), "Open");
    assert_eq!(harness.component().requests, [true, true]);

    // The application opens it without input, and Escape asks to close it.
    harness.send(FlyoutMessage::Show);
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Next");
    harness.key(VirtualKey::Escape);
    assert_eq!(harness.component().requests, [true, true, false]);
    assert!(open(&harness).is_empty());
    assert!(harness.try_find(Query::name("Next")).is_none());

    // A focus request made with the declaration wins over focusing the first item.
    harness.send(FlyoutMessage::ShowDay);
    assert_eq!(focused(&harness), "Day");
}

#[test]
fn a_declined_context_request_does_not_place_a_later_opening() {
    let mut harness = Flyout::new(true);
    let open_at = |harness: &Harness<Flyout>| {
        let bounds = harness.find(Query::name("Calendar")).bounds();
        (bounds.left, bounds.top)
    };

    // The application declines a request at the pointer, then opens the popup itself, which
    // places it against its anchor.
    harness.right_click(Query::name("Open"));
    assert_eq!(harness.component().requests, [true]);
    assert!(harness.try_find(Query::name("Calendar")).is_none());
    harness.send(FlyoutMessage::Show);
    assert_eq!(open_at(&harness), (0.0, 40.0 + GAP));

    // An answered request opens at the pointer.
    harness.send(FlyoutMessage::Day);
    harness.send(FlyoutMessage::Listen);
    harness.right_click(Query::name("Open"));
    assert_eq!(open_at(&harness), (50.0, 20.0));
}

/// The anchor button, not the list row named by it.
fn open_button() -> Query {
    Query::name("Open").and(Query::role(Role::Button))
}

/// A list whose row declares a popup and, optionally, a modal overlay. Messages declare the
/// popup open and the overlay shown.
struct RowPopup {
    open: bool,
    modal: bool,
}

impl Component for RowPopup {
    type Message = (bool, bool);

    fn update(&mut self, (open, modal): (bool, bool), _: &mut Context<Self>) {
        (self.open, self.modal) = (open, modal);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(1, 40.0, |this: &Self, _, cx| {
            let shown = this.modal;
            let mut row = column().child(
                popup(anchor(), button("Inside"))
                    .open(this.open, cx.callback(move |open| (open, shown))),
            );
            if this.modal {
                row = row.child(modal(button("Modal")));
            }
            row.into()
        })
        .height(Length::Fill(1.0))
        .width(Length::Fill(1.0))
        .into()
    }
}

#[test]
fn rows_built_during_layout_open_the_popups_and_modals_they_declare() {
    let mut harness = Harness::new(RowPopup {
        open: false,
        modal: false,
    })
    .size(300.0, 300.0);
    harness.focus(open_button());

    // The row is built after the view, in the same frame, and its popup opens with focus.
    harness.send((true, false));
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Inside");

    // Declaring it closed returns focus to the anchor.
    harness.send((false, false));
    assert!(open(&harness).is_empty());
    assert_eq!(focused(&harness), "Open");

    // A modal overlay a row declares takes focus, and the popup outside it stays closed.
    harness.send((true, true));
    assert!(open(&harness).is_empty());
    assert!(harness.try_find(Query::name("Inside")).is_none());
    assert_eq!(focused(&harness), "Modal");

    // Removing it returns focus to where it was.
    harness.send((false, false));
    assert!(harness.try_find(Query::name("Modal")).is_none());
    assert_eq!(focused(&harness), "Open");
}

#[test]
fn popups_opened_by_the_user_in_rows_take_focus() {
    let mut harness = app(|cx| {
        cx.list(1, 40.0, |_: &App, _, _| {
            popup(anchor(), button("Inside")).into()
        })
        .height(Length::Fill(1.0))
        .width(Length::Fill(1.0))
        .into()
    });
    harness.click(open_button());
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Inside");

    harness.key(VirtualKey::Escape);
    assert!(open(&harness).is_empty());
    assert_eq!(focused(&harness), "Open");

    harness.key(VirtualKey::Enter);
    assert_eq!(open(&harness), ["Open"]);
    assert_eq!(focused(&harness), "Inside");
}

#[test]
fn popup_content_is_drawn_over_scroll_views() {
    // The scroll view ends at 60, and the red content opens at 44-164 over it and Beneath.
    let mut harness = app(|cx| {
        let content = column()
            .name("Content")
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(120.0))
            .style(Style::new().fill(Color::rgb(255, 0, 0)))
            .justify(Align::End)
            .child(item("One", 3, cx))
            .child(item("Two", 4, cx));
        let scrolled = column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .child(row().height(Length::Fixed(100.0)));
        column()
            .align(Align::Start)
            .child(scroll_view(scrolled).height(Length::Fixed(60.0)))
            .child(item("Beneath", 2, cx))
            .into()
    });
    harness.click(Query::name("Open"));
    let screenshot = harness.screenshot();
    let (inside, outside) = (screenshot.pixel(40, 70), screenshot.pixel(90, 70));
    assert_eq!(
        harness.find(Query::name("Content")).bounds(),
        Rect::new(0.0, 44.0, 80.0, 164.0)
    );
    assert_eq!(inside, [255, 0, 0]);
    assert_ne!(outside, [255, 0, 0]);
}
