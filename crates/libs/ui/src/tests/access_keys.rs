//! Access key checks the public testing harness cannot express: tip placements, input before the
//! first frame or without one, a window without area, and presses on the title bar. The rest are
//! in `tests/behavior/access_keys.rs`.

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

/// The harness does not expose key tips.
#[test]
fn tips_take_their_placement_within_the_window() {
    let mut ui = popper(|_| {
        let button = |text: &str, key: char, width: f32, placement: KeyTipPlacement| {
            button(text)
                .width(Length::Fixed(width))
                .height(Length::Fixed(40.0))
                .access_key(key)
                .key_tip(placement)
        };
        column()
            .align(Align::Start)
            .spacing(30.0)
            .child(button("Left", 'L', 100.0, KeyTipPlacement::Left))
            .child(button("Top", 'T', 100.0, KeyTipPlacement::Top))
            .child(button("Right", 'R', 300.0, KeyTipPlacement::Right))
            .into()
    });
    send(&mut ui, Event::FocusIn);
    alt_tap(&mut ui);
    present(&mut ui);
    let tips: Vec<Rect> = ui
        .window_mut(MAIN)
        .key_tips
        .iter()
        .map(|tip| tip.bounds)
        .collect();
    let [left, top, right] = tips[..] else {
        panic!("{tips:?}");
    };
    // Tips beside an edge stay inside the window; one above sits on its element's top.
    assert_eq!(left.left, 0.0);
    assert!(left.right < bounds_of(&ui, "Left").right);
    assert_eq!(top.bottom, bounds_of(&ui, "Top").top);
    assert_eq!(right.right, 300.0);
}

/// The harness sends no modifier or punctuation key alone and does not reach the host's key
/// translation.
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

/// The harness draws a frame after each action.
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
fn an_access_key_alone_needs_no_pointer_target() {
    let mut ui = popper(|_| label("Save").access_key('S').into());
    alt_tap(&mut ui);
    present(&mut ui);
    assert_eq!(ui.window(MAIN).key_tips.len(), 1);
    let mut targets = Vec::new();
    let root = ui.root(MAIN);
    collect_targets(root, root.bounds, &mut targets, true);
    assert!(targets.is_empty());
}

/// The harness draws a frame before its first action.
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

/// The harness window always has an area.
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

/// The harness sends no key release alone, holds no Alt across other input, and does not press
/// the frame.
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
