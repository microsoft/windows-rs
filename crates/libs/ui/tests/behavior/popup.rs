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
fn opening_a_popup_skips_a_selected_item_behind_a_fixed_clip() {
    let mut ui = app(|cx| {
        let items = row()
            .clip_overflow()
            .width(Length::Fixed(120.0))
            .child(item("Visible", 1, cx))
            .child(
                sized("Hidden", 120.0, 40.0)
                    .selected(true)
                    .on_click(cx.message(2)),
            );
        column().child(popup(anchor(), items)).into()
    });
    ui.click(Query::name("Open"));
    assert!(!ui.find(Query::name("Hidden")).is_visible());
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().clicks, [1]);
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
fn escape_and_tab_ask_the_layer_that_receives_the_click_to_close() {
    let mut ui = app(|cx| {
        let layer = |name, message| {
            row()
                .name(name)
                .width(Length::Fixed(120.0))
                .height(Length::Fixed(40.0))
                .on_click(cx.message(message))
                .focusable(false)
        };
        let menu = popup(anchor(), layer("Menu", 1)).open(true, cx.callback(|_| 2));
        column()
            .align(Align::Start)
            .child(popup(menu, layer("Top", 3)).open(true, cx.callback(|_| 4)))
            .into()
    });
    assert_eq!(
        ui.find(Query::name("Menu")).bounds(),
        ui.find(Query::name("Top")).bounds()
    );
    ui.click(Query::name("Top"));
    assert_eq!(ui.component().clicks, [3]);
    ui.key(VirtualKey::Escape);
    assert_eq!(ui.component().clicks, [3, 4]);
    // The app leaves both layers open. Neither has Tab stops.
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.component().clicks, [3, 4, 4]);
}

#[test]
fn popup_focus_follows_paint_order_in_both_directions() {
    struct Layers(u8);

    impl Component for Layers {
        type Message = u8;

        fn update(&mut self, depth: u8, _: &mut Context<Self>) {
            self.0 = depth;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let menu = popup(anchor(), button("Menu")).open(self.0 >= 1, cx.callback(|_| 0));
            let top = row().name("Top").focusable(true).selected(true);
            let content = popup(button("Middle"), top).open(self.0 >= 3, cx.callback(|_| 2));
            column()
                .align(Align::Start)
                .child(popup(menu, content).open(self.0 >= 2, cx.callback(|_| 1)))
                .into()
        }
    }

    for depths in [&[1, 2, 3][..], &[2], &[3]] {
        let mut ui = Harness::new(Layers(0));
        let names = ["Open", "Menu", "Middle", "Top"];
        for &depth in depths {
            ui.send(depth);
            assert_eq!(focused(&ui), names[depth as usize]);
        }
        let depth = ui.component().0;
        for depth in (0..depth).rev() {
            ui.key(VirtualKey::Escape);
            assert_eq!(ui.component().0, depth);
            assert_eq!(focused(&ui), names[depth as usize]);
        }
        ui.send(3);
        ui.send(0);
        assert_eq!(focused(&ui), "Open");
    }
}

#[test]
fn changing_a_covered_popup_preserves_focus_and_the_return_path() {
    #[derive(Clone, Copy)]
    enum Upper {
        Closed,
        Hint,
        Button,
    }
    use Upper::*;
    struct Page(bool, Upper);

    impl Component for Page {
        type Message = (bool, Upper);

        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            (self.0, self.1) = message;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let content: Element = match self.1 {
                Button => button("Upper").into(),
                _ => label("Hint").into(),
            };
            column()
                .child(button("Before"))
                .child(
                    popup(button("A"), button("Lower"))
                        .open(self.0, cx.callback(|_| (false, Closed))),
                )
                .child(
                    popup(button("B"), content)
                        .open(!matches!(self.1, Closed), cx.callback(|_| (false, Closed))),
                )
                .into()
        }
    }

    let mut ui = Harness::new(Page(false, Closed));
    for lower in [true, false] {
        ui.send((lower, Button));
        assert_eq!(focused(&ui), "Upper");
        ui.send((!lower, Button));
        assert_eq!(focused(&ui), "Upper");
        ui.send((!lower, Closed));
        assert_eq!(focused(&ui), if lower { "Before" } else { "Lower" });
        ui.send((false, Closed));
        assert_eq!(focused(&ui), "Before");
    }

    ui.send((true, Hint));
    assert_eq!(focused(&ui), "Lower");
    ui.send((false, Hint));
    assert_eq!(focused(&ui), "Before");
    ui.send((false, Closed));

    ui.send((false, Button));
    ui.send((false, Hint));
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Before");
}

#[test]
fn an_unchanged_popup_respects_focus_moved_by_its_key_handler() {
    let mut ui = app(|_| {
        column()
            .child(popup(anchor(), button("Item")))
            .on_key_press(|press| {
                if press.event().key != VirtualKey::Function(3) {
                    return false;
                }
                press.focus_child(0);
                true
            })
            .into()
    });
    ui.key(VirtualKey::Enter);
    assert_eq!(focused(&ui), "Item");
    ui.key(VirtualKey::Function(3));
    assert_eq!(focused(&ui), "Open");
    ui.send(0);
    assert_eq!(open(&ui), ["Open"]);
    assert_eq!(focused(&ui), "Open");
}

#[test]
fn disabling_a_page_button_only_enters_a_popup_that_gains_its_first_stop() {
    struct Page {
        a: bool,
        item: bool,
    }
    impl Component for Page {
        type Message = ();
        fn update(&mut self, _: (), _: &mut Context<Self>) {
            self.a = false;
            self.item = true;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let item = button("Item").enabled(self.item);
            column()
                .child(button("A").enabled(self.a))
                .child(button("B"))
                .child(popup(anchor(), item).open(true, cx.callback(|_| ())))
                .into()
        }
    }
    for (item, expected) in [(true, "B"), (false, "Item")] {
        let mut ui = Harness::new(Page { a: true, item });
        ui.focus(Query::name("A"));
        assert_eq!(focused(&ui), "A");
        ui.send(());
        assert_eq!(open(&ui), ["Open"]);
        assert_eq!(focused(&ui), expected);
    }
}

#[test]
fn changes_to_an_open_popup_keep_enter_in_its_content() {
    struct Page(u8, Vec<u8>);
    impl Component for Page {
        type Message = u8;
        fn update(&mut self, message: u8, _: &mut Context<Self>) {
            match message {
                0..=2 => self.0 = message,
                hit => self.1.push(hit),
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut content = column().child(label("Status"));
            if self.0 != 0 {
                content = content
                    .child(button("Other").on_click(cx.message(3)))
                    .child(button("Save").enabled(self.0 == 1).on_click(cx.message(2)));
            }
            column()
                .child(button("Before"))
                .child(popup(anchor(), content).open(true, cx.callback(|_| 0)))
                .child(button("After").on_click(cx.message(4)))
                .into()
        }
    }
    for initial in [1, 0] {
        let mut ui = Harness::new(Page(initial, Vec::new()));
        ui.send(1);
        assert_eq!(focused(&ui), "Other");
        ui.key(VirtualKey::Tab);
        assert_eq!(focused(&ui), "Save");
        ui.key(VirtualKey::Enter);
        ui.key(VirtualKey::Enter);
        assert_eq!(ui.component().1, [3]);
    }
}

#[test]
fn disabling_the_focused_button_advances_and_wraps_in_the_same_layer() {
    // WinUI 2.6.4: a page, ContentDialog and Flyout all move C to D and D to A.
    struct Page(&'static str, Option<&'static str>);
    impl Component for Page {
        type Message = &'static str;
        fn update(&mut self, name: Self::Message, _: &mut Context<Self>) {
            self.1 = Some(name);
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut body = column();
            for name in ["A", "B", "C", "D"] {
                body = body.child(button(name).enabled(self.1 != Some(name)));
            }
            match self.0 {
                "page" => column()
                    .child(scroll_view(body).height(Length::Fixed(64.0)))
                    .into(),
                "dialog" => column().child(anchor()).child(modal(body)).into(),
                "popup" => column()
                    .child(popup(anchor(), body).open(true, cx.callback(|_| "close")))
                    .into(),
                _ => unreachable!(),
            }
        }
    }
    for layer in ["page", "dialog", "popup"] {
        for (name, next) in [("D", "A"), ("C", "D")] {
            let mut ui = Harness::new(Page(layer, None));
            ui.focus(Query::name(name));
            assert_eq!(focused(&ui), name);
            if layer == "page" && name == "D" {
                assert!(ui.find(Query::name("D")).is_visible());
                assert!(!ui.find(Query::name("A")).is_visible());
            }
            ui.send(name);
            assert_eq!(focused(&ui), next, "layer {layer}, disabled {name}");
            assert!(
                ui.find(Query::name(next)).is_visible(),
                "layer {layer}, disabled {name}, expected {next}"
            );
        }
    }
}

#[test]
fn closing_a_dialog_skips_a_disabled_page_stop() {
    let mut ui = app(|cx| {
        cx.responsive(|page: &App, _, _| {
            let mut body = column()
                .child(button("Before"))
                .child(button("Open").enabled(page.clicks.is_empty()))
                .child(button("After"));
            if page.clicks.len() == 1 {
                body = body.child(modal(button("Done")));
            }
            body.into()
        })
        .into()
    });
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "Open");
    ui.send(1);
    assert_eq!(focused(&ui), "Done");
    ui.send(2);
    assert_eq!(focused(&ui), "After");
}

#[test]
fn a_stop_disabled_below_a_dialog_gets_focus_back_once_enabled() {
    /// Whether the dialog is open, which stops are enabled, and whether the page is a dialog too.
    struct Page(bool, [bool; 3], bool);
    impl Component for Page {
        type Message = (bool, [bool; 3]);
        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            (self.0, self.1) = message;
        }
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            let [save, after, ok] = self.1;
            let mut body = column()
                .child(button("Name").enabled(save || after))
                .child(button("Save").enabled(save))
                .child(button("After").enabled(after));
            if self.0 {
                let buttons = column()
                    .child(button("OK").enabled(ok))
                    .child(button("Cancel"));
                body = body.child(modal(buttons));
            }
            if self.2 {
                return column().child(modal(body)).into();
            }
            body.into()
        }
    }
    let all = [true; 3];
    let cases = [
        &[[false, true, true]][..],
        &[[false, false, true]],
        &[all, [false, true, false], all],
        &[all, [false, false, false], all],
    ];
    for (steps, nested) in cases
        .iter()
        .flat_map(|steps| [(steps, false), (steps, true)])
    {
        let mut ui = Harness::new(Page(false, all, nested));
        ui.focus(Query::name("Save"));
        for &enabled in *steps {
            ui.send((true, enabled));
        }
        assert_ne!(focused(&ui), "Save");
        ui.send((false, all));
        assert_eq!(focused(&ui), "Save", "{steps:?} {nested}");
    }
}

#[test]
fn a_page_disabled_before_a_dialog_opens_gets_focus_back() {
    /// Whether the page is enabled, and whether the dialog is open.
    struct Page(bool, bool);
    impl Component for Page {
        type Message = (bool, bool);
        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            (self.0, self.1) = message;
        }
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            let mut body = column().child(button("Save").enabled(self.0));
            if self.1 {
                body = body.child(modal(button("OK")));
            }
            body.into()
        }
    }
    let mut ui = Harness::new(Page(true, false));
    ui.focus(Query::name("Save"));
    ui.send((false, false));
    assert!(ui.focused().is_none());
    ui.send((false, true));
    assert_eq!(focused(&ui), "OK");
    ui.send((true, false));
    assert_eq!(focused(&ui), "Save");
}

#[test]
fn a_dialog_enters_its_only_stop_again_once_enabled() {
    struct Page(bool);
    impl Component for Page {
        type Message = bool;
        fn update(&mut self, enabled: bool, _: &mut Context<Self>) {
            self.0 = enabled;
        }
        fn view(&self, _: &mut ViewContext<Self>) -> Element {
            column()
                .child(button("Outside"))
                .child(modal(button("OK").enabled(self.0)))
                .into()
        }
    }
    let mut ui = Harness::new(Page(true));
    assert_eq!(focused(&ui), "OK");
    ui.send(false);
    assert!(ui.focused().is_none());
    ui.send(true);
    assert_eq!(focused(&ui), "OK");
}

#[test]
fn a_dialog_inside_a_popup_blocks_sibling_popups() {
    let ui = app(|cx| {
        column()
            .child(popup(anchor(), modal(button("Done"))).open(true, cx.callback(|_| 0)))
            .child(popup(button("Other"), button("Outside")).open(true, cx.callback(|_| 0)))
            .into()
    });
    assert_eq!(focused(&ui), "Done");
    assert!(ui.try_find(Query::name("Outside")).is_none());
}

#[test]
fn a_dialog_rebuilt_during_layout_keeps_its_popup() {
    let mut ui = app(|cx| {
        column()
            .child(modal(button("First")))
            .child(
                cx.responsive(|_, _, _| modal(popup(anchor(), button("Menu"))).into())
                    .width(Length::Fixed(180.0))
                    .height(Length::Fixed(60.0)),
            )
            .into()
    });
    assert_eq!(focused(&ui), "Open");
    ui.key(VirtualKey::Enter);
    assert_eq!(focused(&ui), "Menu");
    ui.send(0);
    assert_eq!(focused(&ui), "Menu");
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Open");
}

#[test]
fn only_the_top_dialog_can_open_a_popup() {
    struct Page(u8);
    impl Component for Page {
        type Message = u8;
        fn update(&mut self, depth: u8, _: &mut Context<Self>) {
            self.0 = depth;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let mut body = column().child(modal(button("First")));
            if self.0 > 0 {
                body = body.child(
                    modal(
                        popup(button("Second"), button("Menu"))
                            .open(self.0 == 2, cx.callback(|_| 1)),
                    )
                    .on_dismiss(cx.message(0)),
                );
            }
            body.child(
                popup(button("Outside"), modal(button("Suppressed")))
                    .open(self.0 == 2, cx.callback(|_| 0)),
            )
            .into()
        }
    }
    let mut ui = Harness::new(Page(0));
    assert_eq!(focused(&ui), "First");
    ui.send(2);
    assert_eq!(focused(&ui), "Menu");
    assert!(ui.try_find(Query::name("Suppressed")).is_none());
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Second");
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "First");
}

#[test]
fn a_dialog_opened_by_a_popup_returns_to_the_anchor() {
    struct Page(Vec<&'static str>);
    impl Component for Page {
        type Message = &'static str;

        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            self.0.push(message);
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let item = column()
                .on_focus(cx.callback(|inside| if inside { "enter" } else { "leave" }))
                .child(button("Settings").on_click(cx.message("invoke")));
            let mut body = column()
                .align(Align::Start)
                .child(button("Before"))
                .child(popup(anchor(), item));
            if self.0.contains(&"invoke") && !self.0.contains(&"dismiss") {
                body = body.child(modal(button("Done")).on_dismiss(cx.message("dismiss")));
            }
            body.into()
        }
    }
    for pointer in [false, true] {
        let mut ui = Harness::new(Page(Vec::new()));
        ui.key(VirtualKey::Tab);
        ui.key(VirtualKey::Enter);
        assert_eq!(focused(&ui), "Settings");
        if pointer {
            ui.click(Query::name("Settings"));
        } else {
            ui.key(VirtualKey::Enter);
        }
        assert_eq!(focused(&ui), "Done");
        ui.key(VirtualKey::Escape);
        assert_eq!(ui.component().0, ["enter", "invoke", "leave", "dismiss"]);
        assert_eq!(focused(&ui), "Open");
    }
}

#[test]
fn a_covered_popup_losing_its_item_does_not_send_enter_to_the_page() {
    struct Page(u8, bool, Vec<&'static str>);
    impl Component for Page {
        type Message = &'static str;
        fn update(&mut self, message: Self::Message, _: &mut Context<Self>) {
            match message {
                "open" => self.0 += 1,
                "close" => self.0 -= 1,
                "replace" => self.1 = true,
                hit => self.2.push(hit),
            }
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let lower = column()
                .child(
                    button("Item")
                        .key(u64::from(self.1))
                        .on_click(cx.message("item")),
                )
                .child(button("Other").key(2u64));
            column()
                .child(button("Before").on_click(cx.message("page")))
                .child(popup(button("A"), lower).open(self.0 >= 1, cx.callback(|_| "close")))
                .child(
                    popup(button("B"), button("Upper")).open(self.0 >= 2, cx.callback(|_| "close")),
                )
                .into()
        }
    }
    let mut ui = Harness::new(Page(0, false, Vec::new()));
    ui.send("open");
    assert_eq!(focused(&ui), "Item");
    ui.send("open");
    ui.send("replace");
    assert_eq!(focused(&ui), "Upper");
    ui.key(VirtualKey::Escape);
    assert_eq!(open(&ui), ["A"]);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().2, ["item"]);
}

#[test]
fn a_popup_losing_its_focused_item_returns_to_its_first() {
    // WinUI 2.6.4 moves to the first remaining button.
    let mut ui = app(|cx| {
        cx.responsive(|page: &App, _, _| {
            let mut items = column()
                .child(button("A"))
                .child(popup(button("B"), button("Deep")));
            if page.clicks.is_empty() {
                items = items.child(button("C"));
            }
            column()
                .align(Align::Start)
                .child(popup(anchor(), items))
                .into()
        })
        .into()
    });
    ui.click(open_button());
    ui.key(VirtualKey::Tab);
    ui.key(VirtualKey::Enter);
    assert_eq!(focused(&ui), "Deep");
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "B");
    ui.key(VirtualKey::Tab);
    assert_eq!(focused(&ui), "C");
    ui.send(1);
    assert_eq!(open(&ui), ["Open"]);
    assert_eq!(focused(&ui), "A");
}

#[test]
fn a_stop_removed_below_a_popup_leaves_the_popups_stop() {
    let mut ui = app(|cx| {
        cx.responsive(|page: &App, _, _| {
            let items = column()
                .child(button("A"))
                .child(popup(button("B"), button("Deep")));
            let mut body = column().align(Align::Start).child(popup(anchor(), items));
            if page.clicks.is_empty() {
                body = body.child(button("X"));
            }
            body.into()
        })
        .into()
    });
    ui.click(open_button());
    ui.key(VirtualKey::Tab);
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "B");
    ui.focus(Query::name("X"));
    assert_eq!(focused(&ui), "X");
    ui.send(1);
    assert_eq!(open(&ui), ["Open"]);
    assert_eq!(focused(&ui), "B");
}

#[test]
fn a_stop_removed_as_the_popup_above_it_closes_is_not_replaced_by_an_older_one() {
    /// Whether the stops are in a popup, and whether the hint is open.
    struct Page(bool, bool);
    impl Component for Page {
        type Message = bool;
        fn update(&mut self, hint: bool, _: &mut Context<Self>) {
            self.1 = hint;
        }
        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let hint = popup(button("B"), label("Hint")).open(self.1, cx.callback(|_| false));
            let mut stops = column().child(button("A")).child(hint);
            if self.1 {
                stops = stops.child(button("C"));
            }
            if self.0 {
                let menu = popup(anchor(), stops).open(true, cx.callback(|_| true));
                column().child(menu).into()
            } else {
                stops.into()
            }
        }
    }
    for (inside, expected) in [(false, None), (true, Some("A"))] {
        let mut ui = Harness::new(Page(inside, false));
        ui.focus(Query::name("B"));
        ui.send(true);
        assert_eq!(focused(&ui), "B");
        ui.key(VirtualKey::Tab);
        assert!(!ui.component().1);
        let focused = ui.focused().map(|found| found.name().to_string());
        assert_eq!(focused.as_deref(), expected);
    }
}

#[test]
fn a_popup_above_a_row_menu_restores_the_selected_item_in_view() {
    struct Page(u8);

    impl Component for Page {
        type Message = u8;

        fn update(&mut self, depth: u8, _: &mut Context<Self>) {
            self.0 = depth;
        }

        fn view(&self, cx: &mut ViewContext<Self>) -> Element {
            let list = cx
                .list(1, 40.0, |this: &Self, _, cx| {
                    let menu = scroll_view(
                        column()
                            .child(button("First").height(Length::Fixed(100.0)))
                            .child(
                                row()
                                    .name("Selected")
                                    .selected(true)
                                    .focusable(true)
                                    .height(Length::Fixed(40.0)),
                            ),
                    )
                    .width(Length::Fixed(160.0))
                    .height(Length::Fixed(60.0));
                    popup(anchor(), menu)
                        .open(this.0 >= 1, cx.callback(|_| 0))
                        .into()
                })
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(60.0));
            let content = cx
                .responsive(|_, _, _| button("Top").into())
                .width(Length::Fixed(160.0))
                .height(Length::Fixed(40.0));
            column()
                .child(popup(list, content).open(self.0 >= 2, cx.callback(|_| 1)))
                .into()
        }
    }

    let mut ui = Harness::new(Page(0)).size(300.0, 300.0);
    ui.focus(open_button());
    ui.send(2);
    assert_eq!(focused(&ui), "Top");
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Selected");
    assert!(ui.find(Query::name("Selected")).is_visible());
    ui.key(VirtualKey::Escape);
    assert_eq!(focused(&ui), "Open");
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
fn a_modal_without_tab_stops_takes_focus_from_the_page_and_keeps_tab() {
    let mut ui = app(|cx| {
        cx.responsive(|page: &App, _, _| {
            let mut body = column().child(button("Outside"));
            if !page.clicks.is_empty() {
                body = body.child(modal(label("Wait")));
            }
            body.into()
        })
        .into()
    });
    ui.focus(Query::name("Outside"));
    ui.send(1);
    assert!(ui.focused().is_none());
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
fn tab_scrolls_the_popup_content_but_not_the_anchor() {
    let mut harness = app(|cx| {
        let items = column()
            .child(item("First", 1, cx))
            .child(row().height(Length::Fixed(100.0)))
            .child(item("Last", 2, cx));
        let content = scroll_view(items)
            .width(Length::Fixed(140.0))
            .height(Length::Fixed(80.0));
        let outer = column()
            .child(popup(anchor(), content))
            .child(row().height(Length::Fixed(100.0)));
        column()
            .child(scroll_view(outer).height(Length::Fixed(60.0)))
            .into()
    });
    let anchor = harness.find(Query::name("Open")).bounds();
    harness.click(Query::name("Open"));
    assert_eq!(focused(&harness), "First");
    assert!(!harness.find(Query::name("Last")).is_visible());
    harness.assert_labels_fit();
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Last");
    assert!(harness.find(Query::name("Last")).is_visible());
    harness.assert_labels_fit();
    assert_eq!(harness.find(Query::name("Open")).bounds(), anchor);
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
