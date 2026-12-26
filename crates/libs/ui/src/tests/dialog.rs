//! Dialog checks that need control over focus or frame submission. The rest are in
//! `tests/behavior/dialog.rs`.

use super::*;

/// A page with a combo box and a shortcut, and a dialog shown while `open`.
struct Page {
    open: bool,
    dismissable: bool,
    long: bool,
    secondary: bool,
    log: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Open,
    Close,
    Primary,
    Secondary,
    Save,
    Before,
}

impl Component for Page {
    type Message = Step;

    fn update(&mut self, step: Step, _: &mut Context<Self>) {
        match step {
            Step::Open => self.open = true,
            Step::Close => self.open = false,
            _ => {}
        }
        self.log.push(step);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut page = column()
            .align(Align::Start)
            .on_key(
                Shortcut::new(VirtualKey::Letter(b'S')).ctrl(),
                cx.message(Step::Save),
            )
            .child(
                button("Before")
                    .id("before")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0))
                    .on_click(cx.message(Step::Before)),
            )
            .child(combo_box(["Red", "Green"], Some(0)).id("page combo"));
        if self.open {
            let body = if self.long {
                "A long body that wraps across several lines, since the dialog is no wider than \
                 its maximum width even in a wide window, so the reader does not have to follow \
                 one very long line of text from one side of the screen to the other."
            } else {
                "Body"
            };
            let content = column()
                .spacing(8.0)
                .child(label(body).wrap().id("body"))
                .child(combo_box(["One", "Two"], Some(0)).id("dialog combo"));
            let mut dialog = dialog("Title", content)
                .id("dialog")
                .primary_button("OK", cx.message(Step::Primary));
            if self.secondary {
                dialog = dialog.secondary_button("Other", cx.message(Step::Secondary));
            }
            if self.dismissable {
                dialog = dialog.on_close(cx.message(Step::Close));
            }
            page = page.child(dialog);
        }
        page.child(button("After").id("after").width(Length::Fixed(100.0)))
            .into()
    }
}

const WINDOW: Vector2 = Vector2 { x: 800.0, y: 600.0 };

fn page() -> Ui<Page> {
    let mut ui = new_ui(Page {
        open: false,
        dismissable: true,
        long: false,
        secondary: false,
        log: Vec::new(),
    });
    ui.resize(MAIN, WINDOW);
    present(&mut ui);
    ui
}

fn step(ui: &mut Ui<Page>, step: Step) {
    ui.queue(step);
    ui.update();
    present(ui);
}

#[test]
fn a_retained_dialog_blocks_the_page_but_cannot_handle_keys() {
    let mut ui = popper(|cx| {
        let panel = cx.responsive(|page, _, cx| {
            if page.clicks.is_empty() {
                modal(button("OK").on_click(cx.message(1)))
                    .on_dismiss(cx.message(2))
                    .into()
            } else {
                label("Closed").into()
            }
        });
        column()
            .on_key(Shortcut::new(VirtualKey::Enter), cx.message(3))
            .child(panel.height(Length::Fixed(80.0)))
            .into()
    });
    ui.resize(MAIN, Vector2::zero());
    ui.queue(0);
    ui.update();
    key(&mut ui, VirtualKey::Enter, false);
    key(&mut ui, VirtualKey::Escape, false);
    assert_eq!(ui.component().clicks, [0]);
}

#[test]
fn minimizing_between_view_and_layout_does_not_bypass_a_dialog() {
    let mut ui = page();
    click_at(&mut ui, Vector2::new(10.0, 10.0));
    ui.queue(Step::Open);
    ui.update();
    ui.prepare_view();
    ui.resize(MAIN, Vector2::zero());
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().log, [Step::Before, Step::Open]);
}

#[test]
fn a_dialog_blocks_page_input_even_when_minimized_before_layout() {
    let mut ui = page();
    let point = Vector2::new(10.0, 10.0);
    click_at(&mut ui, point);
    let before = ui.window(MAIN).input.focused().unwrap();
    send(&mut ui, down(point));
    assert!(ui.window(MAIN).input.is_pressed(before));
    ui.resize(MAIN, Vector2::zero());
    ui.queue(Step::Open);
    ui.update();
    ui.prepare();
    assert!(ui.window(MAIN).input.pressed.is_none());
    send(&mut ui, Event::PointerUp(point));
    send(
        &mut ui,
        Event::Action {
            id: before,
            action: Action::Click,
        },
    );
    assert_eq!(ui.component().log, [Step::Before, Step::Open]);
    key(&mut ui, VirtualKey::Enter, false);
    assert_eq!(ui.component().log, [Step::Before, Step::Open]);
    click_at(&mut ui, point);
    assert_eq!(ui.component().log, [Step::Before, Step::Open]);
}

#[test]
fn a_dialog_blocks_the_submitted_page_before_its_first_frame() {
    let mut ui = page();
    let point = Vector2::new(10.0, 10.0);
    click_at(&mut ui, point);
    ui.queue(Step::Open);
    ui.update();
    ui.prepare();
    let dialog_focus = ui.window(MAIN).input.focused().unwrap();
    click_at(&mut ui, point);
    assert_eq!(ui.component().log, [Step::Before, Step::Open]);
    assert_eq!(ui.window(MAIN).input.focused(), Some(dialog_focus));

    // The page is still the submitted frame if the dialog closes before it draws.
    ui.queue(Step::Close);
    ui.update();
    click_at(&mut ui, point);
    assert_eq!(
        ui.component().log,
        [Step::Before, Step::Open, Step::Close, Step::Before]
    );
}

/// The harness cannot clear focus inside the window.
#[test]
fn shortcuts_outside_a_dialog_stay_hidden_without_focus() {
    let mut ui = page();
    step(&mut ui, Step::Open);
    ui.window_mut(MAIN).input.set_focus(None);
    let key = VirtualKey::Letter(b'S');
    send(
        &mut ui,
        Event::KeyDown {
            key,
            shift: false,
            ctrl: true,
            alt: false,
        },
    );
    send(&mut ui, Event::KeyUp { key });
    assert_eq!(ui.component().log, [Step::Open]);
}
