use super::*;

/// A field, then Save (S), Open (O), and a disabled Gone (G), each 100 by 40.
fn buttons(cx: &mut ViewContext<Popper>) -> Element {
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
                .width(Length::Fixed(100.0))
                .on_change(cx.callback(|_: String| 99)),
        )
        .child(button("Save", 's', 1))
        .child(button("Open", 'O', 2))
        .child(button("Gone", 'G', 3).enabled(false))
        .into()
}

fn bounds_of(ui: &Ui<Popper>, name: &str) -> Rect {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if found.is_none() && node.is_pressable() && label_of(node) == name {
            found = Some(node.bounds);
        }
    });
    found.unwrap_or_else(|| panic!("no {name}"))
}

/// Presses a letter key that types its lowercase letter.
fn letter(ui: &mut Ui<Popper>, letter: u8) {
    let key = VirtualKey::Letter(letter);
    let (shift, ctrl, alt) = (false, false, false);
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        },
    );
    send(ui, Event::Char(letter.to_ascii_lowercase() as char));
    send(ui, Event::KeyUp { key });
}

fn alt_tap(ui: &mut Ui<Popper>) {
    send(ui, Event::Alt(true));
    send(ui, Event::Alt(false));
}

/// Presses a letter with Alt held, which types nothing.
fn alt_letter(ui: &mut Ui<Popper>, letter: u8) {
    let key = VirtualKey::Letter(letter);
    let (shift, ctrl, alt) = (false, false, true);
    send(ui, Event::Alt(true));
    send(
        ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        },
    );
    send(ui, Event::KeyUp { key });
    send(ui, Event::Alt(false));
}

fn mode(ui: &mut Ui<Popper>) -> bool {
    ui.window_mut(MAIN).input.access_mode
}

fn focus_field(ui: &mut Ui<Popper>) {
    send(ui, Event::FocusIn);
    click_at(ui, Vector2::new(50.0, 10.0));
    present(ui);
}

#[test]
fn alt_shows_tips_below_enabled_elements_only() {
    let mut ui = popper(buttons);
    focus_field(&mut ui);
    let before = frame(&mut ui);
    alt_tap(&mut ui);
    assert!(mode(&mut ui));
    let after = frame(&mut ui);

    // Each tip is centered below its element; Gone, which is disabled, has none.
    let tips: Vec<Rect> = ["Save", "Open"]
        .iter()
        .map(|name| {
            let bounds = bounds_of(&ui, name);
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
    for (index, (before, after)) in before.iter().zip(&after).enumerate() {
        if before == after {
            continue;
        }
        let point = Vector2::new((index % 300) as f32 + 0.5, (index / 300) as f32 + 0.5);
        let tip = tips.iter().position(|tip| {
            (tip.left..tip.right).contains(&point.x) && (tip.top..tip.bottom).contains(&point.y)
        });
        let tip = tip.unwrap_or_else(|| panic!("changed outside the tips at {point:?}"));
        hits[tip] = true;
    }
    assert_eq!(hits, [true, true]);

    // Alt again hides them.
    alt_tap(&mut ui);
    assert!(!mode(&mut ui));
    assert!(frame(&mut ui) == before);
}

#[test]
fn letters_invoke_access_keys_without_typing() {
    let mut ui = popper(buttons);
    focus_field(&mut ui);

    // With the tips shown, a key invokes and focuses its element, and the mode ends.
    alt_tap(&mut ui);
    letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(focused_label(&ui), "Save");
    assert!(!mode(&mut ui));

    // A key that matches nothing is ignored, not typed, and the mode stays.
    focus_field(&mut ui);
    alt_tap(&mut ui);
    letter(&mut ui, b'X');
    assert!(mode(&mut ui));
    // A disabled element does not take its key.
    letter(&mut ui, b'G');
    assert!(mode(&mut ui));
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(focused_label(&ui), "");

    // Other keys end the mode and act as usual.
    key(&mut ui, VirtualKey::Tab, false);
    assert!(!mode(&mut ui));
    assert_eq!(focused_label(&ui), "Save");

    // With Alt held, a key invokes without showing the tips.
    alt_letter(&mut ui, b'O');
    assert_eq!(ui.component().clicks, [1, 2]);
    assert_eq!(focused_label(&ui), "Open");
    assert!(!mode(&mut ui));

    // Without the mode, letters type.
    focus_field(&mut ui);
    letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, [1, 2, 99]);
}

#[test]
fn modifiers_keep_the_mode_and_other_keys_end_it() {
    // The host reports Shift, Ctrl, and the Windows keys as modifiers, and punctuation as other.
    use crate::backend::windows::virtual_key;
    for key in [0x10, 0x11, 0x5b, 0x5c, 0xa0, 0xa3] {
        assert_eq!(virtual_key(key), VirtualKey::Modifier, "{key:#x}");
    }
    // VK_OEM_PERIOD.
    assert_eq!(virtual_key(0xbe), VirtualKey::Other);

    let mut ui = popper(buttons);
    focus_field(&mut ui);
    alt_tap(&mut ui);
    let (shift, ctrl, alt) = (true, false, false);
    let key = VirtualKey::Modifier;
    send(
        &mut ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        },
    );
    send(&mut ui, Event::KeyUp { key });
    assert!(mode(&mut ui));

    // Punctuation ends the mode and is typed into the field.
    let (shift, key) = (false, VirtualKey::Other);
    send(
        &mut ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        },
    );
    send(&mut ui, Event::Char('.'));
    send(&mut ui, Event::KeyUp { key });
    assert!(!mode(&mut ui));
    assert_eq!(ui.component().clicks, [99]);
}

#[test]
fn escape_a_press_and_focus_loss_end_the_mode() {
    let mut ui = popper(buttons);
    focus_field(&mut ui);
    alt_tap(&mut ui);
    key(&mut ui, VirtualKey::Escape, false);
    assert!(!mode(&mut ui));

    alt_tap(&mut ui);
    click_at(&mut ui, Vector2::new(250.0, 250.0));
    assert!(!mode(&mut ui));

    alt_tap(&mut ui);
    send(&mut ui, Event::FocusOut);
    assert!(!mode(&mut ui));

    // Alt released after another key is not a tap.
    send(&mut ui, Event::FocusIn);
    send(&mut ui, Event::Alt(true));
    let (shift, ctrl, alt) = (false, false, true);
    let key = VirtualKey::Tab;
    send(
        &mut ui,
        Event::KeyDown {
            key,
            shift,
            ctrl,
            alt,
        },
    );
    send(&mut ui, Event::Alt(false));
    assert!(!mode(&mut ui));

    // F10 toggles the mode as Alt does.
    super::key(&mut ui, VirtualKey::Function(10), false);
    assert!(mode(&mut ui));
    super::key(&mut ui, VirtualKey::Function(10), false);
    assert!(!mode(&mut ui));
}

#[test]
fn alt_does_nothing_without_access_keys() {
    let mut ui = popper(|cx| text_field("").on_change(cx.callback(|_: String| 99)).into());
    send(&mut ui, Event::FocusIn);
    click_at(&mut ui, Vector2::new(50.0, 10.0));
    present(&mut ui);
    alt_tap(&mut ui);
    assert!(!mode(&mut ui));
    letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, [99]);
}

/// File (F) and Edit (E) menus over an Other button (N), whose key New in the File menu shares.
fn bar(cx: &mut ViewContext<Popper>) -> Element {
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
    let mut ui = popper(bar);
    send(&mut ui, Event::FocusIn);

    // Opening a menu keeps the mode, and its keys replace the window's.
    alt_letter(&mut ui, b'F');
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert!(mode(&mut ui));
    letter(&mut ui, b'N');
    present(&mut ui);
    assert_eq!(ui.component().clicks, [1]);
    assert_eq!(open_popups(&ui), 0);
    assert!(!mode(&mut ui));

    // A submenu continues the mode, and a digit chooses its item.
    alt_tap(&mut ui);
    letter(&mut ui, b'F');
    present(&mut ui);
    letter(&mut ui, b'R');
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert!(mode(&mut ui));
    key(&mut ui, VirtualKey::Digit(b'1'), false);
    present(&mut ui);
    assert_eq!(ui.component().clicks, [1, 2]);
    assert_eq!(open_popups(&ui), 0);

    // Escape closes the open menu and keeps the mode for the window, then ends it.
    alt_tap(&mut ui);
    letter(&mut ui, b'E');
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert!(mode(&mut ui));
    assert_eq!(focused_label(&ui), "Edit");
    key(&mut ui, VirtualKey::Escape, false);
    assert!(!mode(&mut ui));

    // The window's N belongs to Other.
    alt_letter(&mut ui, b'N');
    assert_eq!(ui.component().clicks, [1, 2, 9]);
}

#[test]
fn keys_typed_before_a_frame_act_on_the_menu_they_opened() {
    // The host handles every queued message before drawing, so a fast typist's keys arrive with
    // no frame between them.
    let mut ui = popper(bar);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    alt_letter(&mut ui, b'F');
    letter(&mut ui, b'N');
    assert_eq!(ui.component().clicks, [1]);

    present(&mut ui);
    alt_tap(&mut ui);
    letter(&mut ui, b'F');
    letter(&mut ui, b'R');
    key(&mut ui, VirtualKey::Digit(b'1'), false);
    assert_eq!(ui.component().clicks, [1, 2]);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert!(!mode(&mut ui));
}

#[test]
fn access_keys_work_before_the_first_frame() {
    // Targets come from layout, so a text field that was never painted takes part.
    let mut ui = new_ui(Popper {
        view: buttons,
        clicks: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    send(&mut ui, Event::FocusIn);
    alt_letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, [1]);
}

#[test]
fn a_window_without_area_has_no_access_keys() {
    // A window without area, as when minimized, is not laid out, so a link it declares has no
    // layout and nothing in it has a target.
    let mut ui = new_ui(Popper {
        view: |cx| {
            column()
                .child(label("See ").span(span("docs").on_click(cx.message(2))))
                .child(button("Save").access_key('s').on_click(cx.message(1)))
                .into()
        },
        clicks: Vec::new(),
    });
    send(&mut ui, Event::FocusIn);
    alt_letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, []);
}

#[test]
fn assistive_technology_reads_access_keys() {
    let mut ui = popper(buttons);
    let tree = ui.access(MAIN).unwrap();
    let key = |name: &str| {
        tree.nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap()
            .access_key
    };
    assert_eq!((key("Save"), key("Open")), (Some('S'), Some('O')));
}

#[test]
fn bindings_take_f10_and_modals_scope_access_keys() {
    let mut ui = popper(|cx| {
        column()
            .child(button("Save").access_key('S').on_click(cx.message(1)))
            .child(modal(
                column()
                    .on_key(VirtualKey::Function(10), cx.message(10))
                    .child(button("Inside").access_key('I').on_click(cx.message(2))),
            ))
            .into()
    });
    send(&mut ui, Event::FocusIn);
    present(&mut ui);

    // The app's F10 binding wins over the mode.
    key(&mut ui, VirtualKey::Function(10), false);
    assert_eq!(ui.component().clicks, [10]);
    assert!(!mode(&mut ui));

    // Only the modal's content has keys.
    alt_letter(&mut ui, b'S');
    assert_eq!(ui.component().clicks, [10]);
    alt_letter(&mut ui, b'I');
    assert_eq!(ui.component().clicks, [10, 2]);
}

#[test]
fn tips_stay_in_the_window_and_clipped_elements_have_none() {
    // A button at the window's bottom edge and one scrolled out of view.
    let mut ui = popper(|cx| {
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
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    let before = frame(&mut ui);
    alt_tap(&mut ui);
    assert!(mode(&mut ui));
    let after = frame(&mut ui);

    // The tip below Bottom is moved up into the window, over the button.
    let changed: Vec<usize> = (0..before.len())
        .filter(|&index| before[index] != after[index])
        .collect();
    assert!(!changed.is_empty());
    let bottom = bounds_of(&ui, "Bottom");
    for index in changed {
        let y = (index / 300) as f32 + 0.5;
        assert!(y > bottom.top && y < bottom.bottom, "tip at {y}");
    }

    letter(&mut ui, b'H');
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn keys_on_controls_click_and_keys_on_containers_focus() {
    let mut ui = popper(|cx| {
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
    send(&mut ui, Event::FocusIn);
    present(&mut ui);

    // The combo box's key is on its popup, which is not pressable; its button is.
    alt_letter(&mut ui, b'C');
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);

    alt_letter(&mut ui, b'M');
    assert_eq!(ui.component().clicks, [51]);
    assert_eq!(focused_label(&ui), "More");

    // A key on a plain container only moves focus into it.
    alt_letter(&mut ui, b'N');
    assert_eq!(ui.component().clicks, [51]);
    assert_eq!(focused_label(&ui), "Email");
}

#[test]
fn only_a_tap_of_alt_alone_enters_the_mode() {
    let mut ui = popper(buttons);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);

    // Alt+Print Screen sends only the release of Print Screen.
    send(&mut ui, Event::Alt(true));
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Other,
        },
    );
    send(&mut ui, Event::Alt(false));
    assert!(!mode(&mut ui));

    send(&mut ui, Event::Alt(true));
    wheel_at(&mut ui, Vector2::new(50.0, 50.0), 1.0);
    send(&mut ui, Event::Alt(false));
    assert!(!mode(&mut ui));

    // Alt with a press on the title bar, and a press there ends the mode.
    send(&mut ui, Event::Alt(true));
    send(&mut ui, Event::FramePress);
    send(&mut ui, Event::Alt(false));
    assert!(!mode(&mut ui));
    alt_tap(&mut ui);
    assert!(mode(&mut ui));
    send(&mut ui, Event::FramePress);
    assert!(!mode(&mut ui));
}

#[test]
fn held_keys_act_once() {
    let mut ui = popper(bar);
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    let press = |ui: &mut Ui<Popper>, letter: u8, alt: bool| {
        let key = VirtualKey::Letter(letter);
        let (shift, ctrl) = (false, false);
        send(
            ui,
            Event::KeyDown {
                key,
                shift,
                ctrl,
                alt,
            },
        );
        present(ui);
    };

    // F10 held toggles once.
    for _ in 0..2 {
        let (key, shift, ctrl, alt) = (VirtualKey::Function(10), false, false, false);
        send(
            &mut ui,
            Event::KeyDown {
                key,
                shift,
                ctrl,
                alt,
            },
        );
    }
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Function(10),
        },
    );
    assert!(mode(&mut ui));
    key(&mut ui, VirtualKey::Function(10), false);
    assert!(!mode(&mut ui));

    // Alt+N held invokes Other once; its repeats do not type.
    send(&mut ui, Event::Alt(true));
    press(&mut ui, b'N', true);
    press(&mut ui, b'N', true);
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Letter(b'N'),
        },
    );
    assert_eq!(ui.component().clicks, [9]);

    // Alt+F held opens File, and the repeated F does not reach its items.
    press(&mut ui, b'F', true);
    assert_eq!(open_popups(&ui), 1);
    send(&mut ui, Event::Alt(false));
    press(&mut ui, b'F', false);
    send(&mut ui, Event::Char('f'));
    assert_eq!(open_popups(&ui), 1);
    assert!(mode(&mut ui));
    send(
        &mut ui,
        Event::KeyUp {
            key: VirtualKey::Letter(b'F'),
        },
    );
    press(&mut ui, b'N', false);
    assert_eq!(ui.component().clicks, [9, 1]);
}

/// A button with access key S, in a theme with the given caption size.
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
fn tips_with_caption(caption_font_size: f32) -> Vec<[u8; 3]> {
    let mut ui = new_ui(Captioned {
        theme: Theme {
            metrics: Metrics {
                caption_font_size,
                ..Metrics::STANDARD
            },
            ..Theme::FLUENT
        },
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    send(&mut ui, Event::FocusIn);
    present(&mut ui);
    send(&mut ui, Event::Alt(true));
    send(&mut ui, Event::Alt(false));
    assert!(ui.window_mut(MAIN).input.access_mode);
    frame(&mut ui)
}

#[test]
fn tips_with_an_invalid_caption_size_use_the_body_size() {
    let body = tips_with_caption(Metrics::STANDARD.font_size);
    assert!(body != tips_with_caption(Metrics::STANDARD.caption_font_size));
    for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(tips_with_caption(size) == body, "{size}");
    }
}
