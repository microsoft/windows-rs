//! Where a press in the title bar moves the window rather than reaching an element.

use super::panel::Slide;
use super::*;

/// A clickable box of 40 by 20 pixels.
fn control() -> Stack {
    column()
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(20.0))
        .on_click(Callback::new(|()| {}))
}

/// A title bar of a disabled 60-pixel label, then an enabled and a disabled control, beside system
/// buttons of 100. With `false`, a popup from the enabled control is open.
fn bar(closed: bool) -> Element {
    let menu = popup(
        control(),
        column()
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(50.0)),
    )
    .open(!closed, Callback::new(|_| {}));
    window(column().child(label("Content")))
        .title_bar(
            row()
                .child(label("Title").width(Length::Fixed(60.0)).enabled(false))
                .child(menu)
                .child(control().enabled(false)),
        )
        .into()
}

/// A dialog over the same title bar, whose content covers the middle of the window.
fn dialog(open: bool) -> Element {
    let mut content = column().child(label("Content"));
    if open {
        content = content.child(modal(
            column()
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(50.0)),
        ));
    }
    window(content)
        .title_bar(
            row()
                .child(label("Title").width(Length::Fixed(60.0)))
                .child(control()),
        )
        .into()
}

/// Where the system draws with buttons 100 pixels wide.
fn caption(top: f32, bottom: f32) -> Caption {
    Caption {
        top,
        bottom,
        width: 100.0,
    }
}

fn drags(ui: &Ui<Static>, x: f32, y: f32) -> bool {
    ui.drags_window(MAIN, Vector2::new(x, y))
}

#[test]
fn only_submission_changes_where_the_window_drags() {
    let mut ui = fixed(|short| {
        let mut strip = row().height(Length::Fixed(if short { 32.0 } else { 64.0 }));
        if short {
            strip = strip.child(control().enabled(false));
        }
        window(label("Body")).title_bar(strip).into()
    });
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    ui.queue(false);
    ui.update();
    ui.prepare();
    assert!(!drags(&ui, 5.0, 48.0), "the body");
    assert!(!drags(&ui, 5.0, 10.0), "the disabled control");
    present(&mut ui);
    assert!(drags(&ui, 5.0, 48.0));
    assert!(drags(&ui, 5.0, 10.0));
}

#[test]
fn a_press_drags_the_window_where_no_control_is() {
    let mut ui = fixed(bar);
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    assert!(drags(&ui, 5.0, 15.0), "the label");
    assert!(!drags(&ui, 70.0, 15.0), "a control");
    // Pressing a button that has just been disabled again must not move or maximize the window.
    assert!(!drags(&ui, 110.0, 15.0), "a disabled control");
    assert!(drags(&ui, 70.0, 28.0), "below the controls");
    assert!(drags(&ui, 199.0, 15.0), "the empty rest");
    assert!(drags(&ui, 250.0, 15.0), "beneath the system buttons");
    assert!(!drags(&ui, 5.0, 31.0), "the content");
}

#[test]
fn what_takes_a_press_does_not_drag_the_window_while_disabled() {
    fn bar(control: impl Into<Element>, enabled: bool) -> Element {
        window(label("Content"))
            .title_bar(column().enabled(enabled).child(control))
            .into()
    }
    let views: [fn(bool) -> Element; 4] = [
        |enabled| bar(control(), enabled),
        |enabled| {
            let stop = column()
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0))
                .focusable(true);
            bar(stop, enabled)
        },
        |enabled| {
            let link = span("Link").on_click(Callback::new(|()| {}));
            bar(label("").span(link), enabled)
        },
        |enabled| bar(text_field(""), enabled),
    ];
    for (index, view) in views.into_iter().enumerate() {
        let mut ui = fixed(view);
        ui.set_caption(MAIN, caption(0.0, 30.0));
        present(&mut ui);
        assert!(!drags(&ui, 5.0, 5.0), "enabled {index}");
        ui.queue(false);
        ui.update();
        present(&mut ui);
        assert!(!drags(&ui, 5.0, 5.0), "disabled {index}");
    }
}

#[test]
fn disabling_a_link_does_not_take_away_drag_space_beside_it() {
    let mut ui = fixed(|enabled| {
        let link = span("Link").on_click(Callback::new(|()| {}));
        window(label("Body"))
            .title_bar(label("").span(link).enabled(enabled))
            .into()
    });
    ui.set_caption(MAIN, caption(0.0, 30.0));
    for enabled in [true, false] {
        ui.queue(enabled);
        ui.update();
        present(&mut ui);
        assert!(!drags(&ui, 5.0, 10.0));
        assert!(drags(&ui, 150.0, 10.0));
    }
}

#[test]
fn a_wide_menu_from_a_short_title_bar_control_clears_the_system_buttons() {
    let mut ui = fixed(|_| {
        let menu = popup(
            control(),
            column()
                .width(Length::Fixed(250.0))
                .height(Length::Fixed(50.0)),
        )
        .open(true, Callback::new(|_| {}));
        window(label("Body")).title_bar(menu).into()
    });
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    let menu = &ui.root(MAIN).children[0].children[0];
    assert_eq!(menu.popup_content().unwrap().bounds.top, 30.0);
}

#[test]
fn a_dialog_action_cannot_hide_behind_the_close_button() {
    let mut ui = fixed(|_| {
        let fill = Length::Fill(1.0);
        let sheet = column()
            .width(fill)
            .height(fill)
            .align(Align::End)
            .child(control());
        window(column().child(modal(sheet)))
            .title_bar(label("Title"))
            .into()
    });
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    let root = ui.root(MAIN);
    let dialog = root
        .find(root.modals()[0])
        .unwrap()
        .popup_content()
        .unwrap();
    let action = dialog.children[0].bounds;
    assert_eq!(action.right, 300.0);
    assert!(action.top >= 30.0, "{action:?}");
}

#[test]
fn a_maximized_title_bar_is_inset_by_what_is_above_the_monitor() {
    let mut ui = fixed(bar);
    ui.set_caption(MAIN, caption(8.0, 30.0));
    present(&mut ui);
    let root = ui.root(MAIN);
    let [strip, content] = &root.children[..] else {
        panic!("the frame holds the title bar and the content");
    };
    assert_eq!((strip.bounds.top, strip.bounds.bottom), (0.0, 30.0));
    assert_eq!(content.bounds.top, 30.0);
    assert!(drags(&ui, 70.0, 7.0), "above the control");
    assert!(!drags(&ui, 70.0, 9.0), "the control");

    // A declared height is below the inset.
    let mut ui = fixed(|_| {
        let bar = row().height(Length::Fixed(48.0));
        window(label("Content")).title_bar(bar).into()
    });
    ui.set_caption(MAIN, caption(8.0, 30.0));
    present(&mut ui);
    assert_eq!(ui.root(MAIN).children[1].bounds.top, 56.0);
}

#[test]
fn a_dialog_in_a_maximized_window_stays_on_the_monitor() {
    let mut ui = fixed(|_| {
        let slide = panel(Slide {
            start: at(1000),
            to: 100.0,
        });
        let fill = Length::Fill(1.0);
        window(slide.child(column().child(modal(column().width(fill).height(fill)))))
            .title_bar(label("Title"))
            .into()
    });
    ui.set_animate(true);
    ui.set_caption(MAIN, caption(8.0, 30.0));
    // The second frame arranges only the animated layout again.
    for now in [1000, 1010] {
        ui.tick(at(now));
        present(&mut ui);
        let root = ui.root(MAIN);
        let dialog = root.find(root.modals()[0]).unwrap();
        assert_eq!(dialog.popup_content().unwrap().bounds.top, 30.0, "{now}");
    }
    // The dialog fills the window below the system buttons, leaving the strip draggable.
    assert!(drags(&ui, 5.0, 15.0));
    assert!(drags(&ui, 5.0, 4.0));
}

#[test]
fn popups_and_tooltips_in_a_maximized_window_stay_on_the_monitor() {
    let mut ui = fixed(|closed| {
        let tall = column()
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(200.0));
        let menu = popup(control().tooltip("Menu"), tall).open(!closed, Callback::new(|_| {}));
        window(column().child(menu))
            .title_bar(label("Title"))
            .into()
    });
    // There is more room above the control than below, but not enough.
    ui.resize(MAIN, Vector2::new(300.0, 52.0));
    ui.set_caption(MAIN, caption(8.0, 30.0));
    present(&mut ui);
    send(&mut ui, Event::PointerMove(Vector2::new(5.0, 40.0)));
    ui.tick(at(0));
    ui.tick(at(400));
    present(&mut ui);
    assert_eq!(ui.shown_tooltip(MAIN).unwrap().1.top, 8.0);

    ui.queue(false);
    ui.update();
    present(&mut ui);
    let root = ui.root(MAIN);
    let popup = root.find(root.open_popups()[0]).unwrap();
    assert_eq!(popup.popup_content().unwrap().bounds.top, 8.0);
}

#[test]
fn a_key_tip_in_a_maximized_window_stays_on_the_monitor() {
    let mut ui = fixed(|_| {
        let file = button("File")
            .height(Length::Fixed(20.0))
            .access_key('F')
            .key_tip(KeyTipPlacement::Top);
        window(label("Content")).title_bar(file).into()
    });
    ui.set_caption(MAIN, caption(8.0, 30.0));
    send(&mut ui, Event::FocusIn);
    ui.window_mut(MAIN).input.access_mode = true;
    present(&mut ui);
    let tips = &ui.window_mut(MAIN).key_tips;
    assert_eq!(tips.len(), 1);
    assert_eq!(tips[0].bounds.top, 8.0);
}

#[test]
fn an_open_popup_does_not_drag_the_window() {
    let mut ui = fixed(bar);
    ui.set_caption(MAIN, caption(0.0, 60.0));
    ui.queue(false);
    ui.update();
    present(&mut ui);
    assert!(!drags(&ui, 65.0, 40.0), "the popup");
    assert!(!drags(&ui, 70.0, 15.0), "its anchor");
    assert!(drags(&ui, 5.0, 15.0), "the label");
}

#[test]
fn the_title_bar_drags_the_window_while_a_dialog_is_open() {
    let mut ui = fixed(dialog);
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    assert!(drags(&ui, 5.0, 15.0));
    assert!(!drags(&ui, 70.0, 15.0), "a control the dialog blocks");
    let modals = ui.root(MAIN).modals();
    assert_eq!(modals.len(), 1);
    send(&mut ui, Event::FramePress);
    assert_eq!(ui.root(MAIN).modals(), modals);
}

#[test]
fn a_window_without_a_title_bar_is_not_dragged() {
    let mut ui = fixed(|_| label("Content").into());
    ui.set_caption(MAIN, caption(0.0, 30.0));
    present(&mut ui);
    assert!(!drags(&ui, 5.0, 15.0));
}
