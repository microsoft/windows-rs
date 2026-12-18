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

fn focused(ui: &Ui<Page>) -> String {
    ui.window(MAIN)
        .input
        .focused()
        .and_then(|id| ui.root(MAIN).find(id))
        .map(label_of)
        .unwrap_or_default()
}

fn modals(ui: &Ui<Page>) -> usize {
    ui.root(MAIN).modals().len()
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

/// The harness cannot take window focus away.
#[test]
fn losing_window_focus_does_not_close_a_dialog() {
    let mut ui = page();
    step(&mut ui, Step::Open);
    send(&mut ui, Event::FocusOut);
    present(&mut ui);
    assert_eq!(modals(&ui), 1);
    assert_eq!(focused(&ui), "One");
}

/// The harness does not read pixels.
#[test]
fn a_dialog_dims_the_window() {
    let mut ui = page();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let [before] = colors(&mut ui, [(150, 290)]);
    step(&mut ui, Step::Open);
    let [after] = colors(&mut ui, [(150, 290)]);
    assert!(after[0] < before[0] - 40, "{before:?} {after:?}");
}
