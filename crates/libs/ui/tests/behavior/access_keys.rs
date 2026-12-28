use super::*;

// The access key mode, in which access key tips show, is not observable here, so these tests
// probe it with letters: in the mode a letter that matches nothing is ignored and a letter that
// matches an element invokes it, and outside it a letter types into a focused field and does
// nothing at a button.

/// A field, then Save (S), Open (O), and a disabled Gone (G), each 100 by 40.
fn buttons(cx: &mut ViewContext<App>) -> Element {
    let button = |text: &str, key: char, message: u32| {
        button(text)
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(40.0))
            .access_key(key)
            .on_click(cx.message(message))
    };
    column()
        .align(Align::Start)
        .spacing(30.0)
        .child(
            text_field("")
                .id("field")
                .width(Length::Fixed(100.0))
                .on_change(cx.callback(|_: String| 99)),
        )
        .child(button("Save", 's', 1))
        .child(button("Open", 'O', 2))
        .child(button("Gone", 'G', 3).enabled(false))
        .into()
}

#[track_caller]
fn field_is_focused(harness: &Harness<App>) {
    assert!(harness.find(Query::id("field")).is_focused());
}

#[test]
fn letters_invoke_access_keys_without_typing() {
    let mut harness = app(buttons);
    field_is_focused(&harness);

    // With the tips shown, a key invokes and focuses its element, and the mode ends.
    harness.alt();
    harness.type_text("s");
    assert_eq!(harness.component().clicks, [1]);
    assert_eq!(focused(&harness), "Save");
    harness.type_text("o");
    assert_eq!(harness.component().clicks, [1]);

    // A key that matches nothing is ignored, not typed, and the mode stays.
    harness.click(Query::id("field"));
    harness.alt();
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [1]);
    // A disabled element does not take its key.
    harness.type_text("g");
    assert_eq!(harness.component().clicks, [1]);
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [1]);
    field_is_focused(&harness);

    // Other keys end the mode and act as usual.
    harness.key(VirtualKey::Tab);
    assert_eq!(focused(&harness), "Save");
    harness.type_text("o");
    assert_eq!(harness.component().clicks, [1]);

    // With Alt held, a key invokes without showing the tips.
    harness.alt_key(VirtualKey::Letter(b'O'));
    assert_eq!(harness.component().clicks, [1, 2]);
    assert_eq!(focused(&harness), "Open");
    harness.type_text("s");
    assert_eq!(harness.component().clicks, [1, 2]);

    // Without the mode, letters type.
    harness.click(Query::id("field"));
    harness.type_text("s");
    assert_eq!(harness.component().clicks, [1, 2, 99]);
}

#[test]
fn other_keys_with_alt_do_not_press_buttons() {
    let mut harness = app(buttons);
    harness.focus(Query::name("Save"));
    harness.alt_key(VirtualKey::Enter);
    harness.alt_key(VirtualKey::Space);
    assert!(harness.component().clicks.is_empty());
    harness.key(VirtualKey::Enter);
    assert_eq!(harness.component().clicks, [1]);
}

#[test]
fn escape_and_f10_end_the_mode() {
    let mut harness = app(buttons);
    harness.alt();
    harness.key(VirtualKey::Escape);
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [99]);

    // F10 toggles the mode as Alt does.
    harness.key(VirtualKey::Function(10));
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [99]);
    harness.key(VirtualKey::Function(10));
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [99, 99]);
}

#[test]
fn alt_does_nothing_without_access_keys() {
    let mut harness = app(|cx| text_field("").on_change(cx.callback(|_: String| 99)).into());
    harness.alt();
    harness.type_text("s");
    assert_eq!(harness.component().clicks, [99]);
}

/// File (F) and Edit (E) menus over an Other button (N), whose key New in the File menu shares.
fn bar(cx: &mut ViewContext<App>) -> Element {
    column()
        .align(Align::Start)
        .child(
            menu_bar()
                .menu(
                    menu_item("File").access_key('F'),
                    [
                        menu_item("New").access_key('N').on_click(cx.message(1)),
                        menu_item("Recent")
                            .access_key('R')
                            .submenu([menu_item("One").access_key('1').on_click(cx.message(2))]),
                    ],
                )
                .menu(
                    menu_item("Edit").access_key('E'),
                    [menu_item("Cut").access_key('T')],
                ),
        )
        .child(button("Other").access_key('N').on_click(cx.message(9)))
        .into()
}

#[test]
fn access_keys_open_menus_and_choose_their_items() {
    let mut harness = app(bar);

    // Opening a menu keeps the mode, and its keys replace the window's.
    harness.alt_key(VirtualKey::Letter(b'F'));
    assert_eq!(menus(&harness).len(), 1);
    harness.type_text("n");
    assert_eq!(harness.component().clicks, [1]);
    assert!(menus(&harness).is_empty());
    harness.type_text("n");
    assert_eq!(harness.component().clicks, [1]);

    // A submenu continues the mode, and a digit chooses its item.
    harness.alt();
    harness.type_text("f");
    harness.type_text("r");
    assert_eq!(menus(&harness).len(), 2);
    harness.key(VirtualKey::Digit(b'1'));
    assert_eq!(harness.component().clicks, [1, 2]);
    assert!(menus(&harness).is_empty());

    // Escape closes the open menu and keeps the mode for the window, then ends it.
    harness.alt();
    harness.type_text("e");
    assert_eq!(menus(&harness).len(), 1);
    harness.key(VirtualKey::Escape);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "Edit");
    harness.type_text("e");
    assert_eq!(menus(&harness).len(), 1);
    harness.key(VirtualKey::Escape);
    assert!(menus(&harness).is_empty());
    assert_eq!(focused(&harness), "Edit");
    harness.key(VirtualKey::Escape);
    harness.type_text("n");
    assert_eq!(harness.component().clicks, [1, 2]);

    // The window's N belongs to Other.
    harness.alt_key(VirtualKey::Letter(b'N'));
    assert_eq!(harness.component().clicks, [1, 2, 9]);
}

#[test]
fn bindings_take_f10_and_modals_scope_access_keys() {
    let mut harness = app(|cx| {
        column()
            .child(button("Save").access_key('S').on_click(cx.message(1)))
            .child(modal(
                column()
                    .on_key(VirtualKey::Function(10), cx.message(10))
                    .child(button("Inside").access_key('I').on_click(cx.message(2))),
            ))
            .into()
    });

    // The app's F10 binding wins over the mode.
    harness.key(VirtualKey::Function(10));
    assert_eq!(harness.component().clicks, [10]);
    harness.type_text("i");
    assert_eq!(harness.component().clicks, [10]);

    // Only the modal's content has keys.
    harness.alt_key(VirtualKey::Letter(b'S'));
    assert_eq!(harness.component().clicks, [10]);
    harness.alt_key(VirtualKey::Letter(b'I'));
    assert_eq!(harness.component().clicks, [10, 2]);
}

#[test]
fn a_scrollbar_does_not_expose_access_keys_in_the_content_under_it() {
    let mut ui = app(|cx| {
        let content = column()
            .width(Length::Fixed(400.0))
            .child(
                sized("Shown", 80.0, 40.0)
                    .access_key('S')
                    .on_click(cx.message(1)),
            )
            .child(
                sized("Hidden", 80.0, 40.0)
                    .access_key('H')
                    .on_click(cx.message(2)),
            );
        column()
            .child(
                scroll_view(content)
                    .horizontal(true)
                    .height(Length::Fixed(48.0)),
            )
            .into()
    });
    assert!(!ui.find(Query::name("Hidden")).is_visible());
    ui.alt();
    ui.type_text("h");
    assert!(ui.component().clicks.is_empty());
    ui.type_text("s");
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn elements_scrolled_out_of_view_have_no_access_keys() {
    let mut harness = app(|cx| {
        column()
            .child(
                scroll_view(
                    column()
                        .child(button("Top").height(Length::Fixed(40.0)))
                        .child(
                            button("Hidden")
                                .access_key('H')
                                .on_click(cx.message(1))
                                .height(Length::Fixed(40.0)),
                        ),
                )
                .height(Length::Fixed(40.0)),
            )
            .child(column().height(Length::Fill(1.0)))
            .child(
                button("Bottom")
                    .access_key('B')
                    .on_click(cx.message(2))
                    .height(Length::Fixed(40.0)),
            )
            .into()
    });
    harness.alt();
    harness.type_text("h");
    assert!(harness.component().clicks.is_empty());
    harness.type_text("b");
    assert_eq!(harness.component().clicks, [2]);
}

#[test]
fn keys_on_controls_click_and_keys_on_containers_focus() {
    let mut harness = app(|cx| {
        column()
            .child(combo_box(["Red", "Green"], Some(0)).access_key('C'))
            .child(
                row()
                    .access_key('N')
                    .child(label("Notify"))
                    .child(check_box(false, "Email").on_change(cx.callback(|_: bool| 70))),
            )
            .child(
                expander("More", false, label("Content"))
                    .access_key('M')
                    .on_toggle(cx.callback(|expanded: bool| 50 + expanded as u32)),
            )
            .into()
    });

    // The combo box's key is on its popup, which is not pressable; its button is.
    harness.alt_key(VirtualKey::Letter(b'C'));
    assert_eq!(
        harness.find(Query::role(Role::ComboBox)).expanded(),
        Some(true)
    );
    harness.key(VirtualKey::Escape);
    assert_eq!(
        harness.find(Query::role(Role::ComboBox)).expanded(),
        Some(false)
    );

    harness.alt_key(VirtualKey::Letter(b'M'));
    assert_eq!(harness.component().clicks, [51]);
    assert_eq!(focused(&harness), "More");

    // A key on a plain container only moves focus into it.
    harness.alt_key(VirtualKey::Letter(b'N'));
    assert_eq!(harness.component().clicks, [51]);
    assert_eq!(focused(&harness), "Email");
}

/// The centers of the pixels that differ between two frames.
fn changed(before: &Screenshot, after: &Screenshot) -> Vec<Vector2> {
    let width = before.width() as usize;
    let (before, after) = (before.pixels(), after.pixels());
    (0..before.len())
        .filter(|&index| before[index] != after[index])
        .map(|index| Vector2::new((index % width) as f32 + 0.5, (index / width) as f32 + 0.5))
        .collect()
}

#[test]
fn alt_shows_tips_below_enabled_elements_only() {
    let mut harness = app(buttons);
    let before = harness.screenshot();
    harness.alt();
    let after = harness.screenshot();

    // Each tip is centered below its element; Gone, which is disabled, has none.
    let tips: Vec<Rect> = ["Save", "Open"]
        .iter()
        .map(|name| {
            let bounds = harness.find(Query::name(name)).bounds();
            let center = (bounds.left + bounds.right) / 2.0;
            Rect::new(
                center - 15.0,
                bounds.bottom,
                center + 15.0,
                bounds.bottom + 25.0,
            )
        })
        .collect();
    let mut hits = [false; 2];
    for point in changed(&before, &after) {
        let tip = tips.iter().position(|tip| {
            (tip.left..tip.right).contains(&point.x) && (tip.top..tip.bottom).contains(&point.y)
        });
        let tip = tip.unwrap_or_else(|| panic!("changed outside the tips at {point:?}"));
        hits[tip] = true;
    }
    assert_eq!(hits, [true, true]);

    // Alt again hides them.
    harness.alt();
    assert!(changed(&before, &harness.screenshot()).is_empty());
}

#[test]
fn tips_stay_in_the_window() {
    // A button at the window's bottom edge and one scrolled out of view.
    let mut harness = app(|cx| {
        column()
            .child(
                scroll_view(
                    column()
                        .child(button("Top").height(Length::Fixed(40.0)))
                        .child(
                            button("Hidden")
                                .access_key('H')
                                .on_click(cx.message(1))
                                .height(Length::Fixed(40.0)),
                        ),
                )
                .height(Length::Fixed(40.0)),
            )
            .child(column().height(Length::Fill(1.0)))
            .child(button("Bottom").access_key('B').height(Length::Fixed(40.0)))
            .into()
    });
    let before = harness.screenshot();
    harness.alt();

    // The tip below Bottom is moved up into the window, over the button.
    let changed = changed(&before, &harness.screenshot());
    assert!(!changed.is_empty());
    let bottom = harness.find(Query::name("Bottom")).bounds();
    for point in changed {
        assert!(
            point.y > bottom.top && point.y < bottom.bottom,
            "tip at {point:?}"
        );
    }
}

#[test]
fn assistive_technology_reads_access_keys() {
    let harness = app(buttons);
    let key = |name: &str| harness.find(Query::name(name)).access_key();
    assert_eq!((key("Save"), key("Open")), (Some('S'), Some('O')));
}

struct Captioned {
    theme: Theme,
}

impl Component for Captioned {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Context<Self>) {}

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        button("Save").access_key('S').into()
    }
}

/// The frame with access keys shown, with the caption font size `caption_font_size`.
fn tips_with_caption(caption_font_size: f32) -> Screenshot {
    let mut harness = Harness::new(Captioned {
        theme: Theme {
            metrics: Metrics {
                caption_font_size,
                ..Metrics::STANDARD
            },
            ..Theme::FLUENT
        },
    })
    .size(300.0, 300.0);
    harness.alt();
    harness.screenshot()
}

#[test]
fn tips_with_an_invalid_caption_size_use_the_body_size() {
    let body = tips_with_caption(Metrics::STANDARD.font_size);
    assert!(body.pixels() != tips_with_caption(Metrics::STANDARD.caption_font_size).pixels());
    for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(tips_with_caption(size).pixels() == body.pixels(), "{size}");
    }
}

#[test]
fn a_press_and_focus_loss_end_the_mode() {
    let mut harness = app(buttons);
    let empty = Vector2::new(250.0, 250.0);
    harness.alt();
    harness.pointer(Pointer::Down(empty, 1));
    harness.pointer(Pointer::Up(empty));
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [99]);

    harness.alt();
    harness.set_window_focus(false);
    harness.set_window_focus(true);
    harness.type_text("x");
    assert_eq!(harness.component().clicks, [99, 99]);

    // Alt released after another key is not a tap.
    harness.keyboard(Keyboard::Alt(true));
    harness.keyboard(Keyboard::Down(VirtualKey::Tab.into()));
    harness.keyboard(Keyboard::Alt(false));
    harness.keyboard(Keyboard::Up(VirtualKey::Tab));
    harness.type_text("o");
    assert_eq!(harness.component().clicks, [99, 99, 99]);
}

#[test]
fn held_keys_act_once() {
    // A File menu (F) whose Find shares its key, and an Other button (N) that New shares.
    let mut harness = app(|cx| {
        column()
            .align(Align::Start)
            .child(menu_bar().menu(
                menu_item("File").access_key('F'),
                [
                    menu_item("Find").access_key('F').on_click(cx.message(3)),
                    menu_item("New").access_key('N').on_click(cx.message(1)),
                ],
            ))
            .child(button("Other").access_key('N').on_click(cx.message(9)))
            .into()
    });
    let down = |harness: &mut Harness<App>, key: VirtualKey| {
        harness.keyboard(Keyboard::Down(key.into()));
    };

    // F10 held toggles the mode once.
    down(&mut harness, VirtualKey::Function(10));
    down(&mut harness, VirtualKey::Function(10));
    harness.keyboard(Keyboard::Up(VirtualKey::Function(10)));
    harness.type_text("n");
    assert_eq!(harness.component().clicks, [9]);

    // Alt+N held invokes Other once.
    harness.keyboard(Keyboard::Alt(true));
    down(&mut harness, VirtualKey::Letter(b'N'));
    down(&mut harness, VirtualKey::Letter(b'N'));
    harness.keyboard(Keyboard::Up(VirtualKey::Letter(b'N')));
    assert_eq!(harness.component().clicks, [9, 9]);

    // Alt+F held opens File, and its repeats, with Alt held or released, do not reach Find.
    down(&mut harness, VirtualKey::Letter(b'F'));
    down(&mut harness, VirtualKey::Letter(b'F'));
    assert_eq!(menus(&harness).len(), 1);
    harness.keyboard(Keyboard::Alt(false));
    down(&mut harness, VirtualKey::Letter(b'F'));
    harness.keyboard(Keyboard::Char('f'));
    harness.keyboard(Keyboard::Up(VirtualKey::Letter(b'F')));
    assert_eq!(menus(&harness).len(), 1);
    assert_eq!(harness.component().clicks, [9, 9]);
    harness.type_text("n");
    assert_eq!(harness.component().clicks, [9, 9, 1]);
}
