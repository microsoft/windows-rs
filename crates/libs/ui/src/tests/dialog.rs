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

fn by_id(ui: &Ui<Page>, id: &str) -> NodeId {
    let mut found = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some(id) {
            found = Some(node.id);
        }
    });
    found.unwrap_or_else(|| panic!("{id} is not declared"))
}

fn bounds(ui: &Ui<Page>, id: &str) -> Rect {
    ui.root(MAIN).find(by_id(ui, id)).unwrap().bounds
}

fn modals(ui: &Ui<Page>) -> usize {
    ui.root(MAIN).modals().len()
}

#[test]
fn focus_moves_into_a_dialog_stays_there_and_returns() {
    let mut ui = page();
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused(&ui), "Before");

    step(&mut ui, Step::Open);
    assert_eq!(focused(&ui), "One");

    let mut order = Vec::new();
    for _ in 0..4 {
        key(&mut ui, VirtualKey::Tab, false);
        order.push(focused(&ui));
    }
    assert_eq!(order, ["OK", "Close", "One", "OK"]);
    // So do the arrow keys.
    key(&mut ui, VirtualKey::Down, false);
    assert_eq!(focused(&ui), "Close");
    key(&mut ui, VirtualKey::Up, false);
    assert_eq!(focused(&ui), "OK");

    step(&mut ui, Step::Close);
    assert_eq!(modals(&ui), 0);
    assert_eq!(focused(&ui), "Before");
}

#[test]
fn input_outside_a_dialog_does_nothing() {
    let mut ui = page();
    step(&mut ui, Step::Open);

    // Over Before, which the scrim covers.
    click_at(&mut ui, Vector2::new(20.0, 20.0));
    present(&mut ui);
    assert_eq!(modals(&ui), 1);

    // The page's shortcut is hidden while the dialog is shown, with or without focus inside it.
    let save = |ui: &mut Ui<Page>| {
        let key = VirtualKey::Letter(b'S');
        send(
            ui,
            Event::KeyDown {
                key,
                shift: false,
                ctrl: true,
                alt: false,
            },
        );
        send(ui, Event::KeyUp { key });
    };
    save(&mut ui);
    ui.window_mut(MAIN).input.set_focus(None);
    save(&mut ui);
    assert_eq!(ui.component().log, [Step::Open]);

    step(&mut ui, Step::Close);
    save(&mut ui);
    assert_eq!(ui.component().log, [Step::Open, Step::Close, Step::Save]);
}

#[test]
fn escape_asks_the_view_to_close_a_dialog() {
    let mut ui = page();
    ui.component_mut().dismissable = false;
    step(&mut ui, Step::Open);

    // Without a handler the dialog stays.
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(modals(&ui), 1);

    ui.component_mut().dismissable = true;
    step(&mut ui, Step::Primary);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(modals(&ui), 0);
    assert_eq!(ui.component().log, [Step::Open, Step::Primary, Step::Close]);

    // Losing window focus does not close a dialog.
    step(&mut ui, Step::Open);
    send(&mut ui, Event::FocusOut);
    present(&mut ui);
    assert_eq!(modals(&ui), 1);
    assert_eq!(focused(&ui), "One");
}

#[test]
fn buttons_invoke_their_handlers() {
    let mut ui = page();
    step(&mut ui, Step::Open);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.component().log, [Step::Open, Step::Primary]);
    assert_eq!(modals(&ui), 1);

    let close = bounds(&ui, "dialog");
    // The close button is the last in the bottom row, 24 pixels inside the card.
    click_at(
        &mut ui,
        Vector2::new(close.right - 40.0, close.bottom - 40.0),
    );
    present(&mut ui);
    assert_eq!(ui.component().log, [Step::Open, Step::Primary, Step::Close]);
    assert_eq!(modals(&ui), 0);
}

#[test]
fn a_secondary_button_sits_between_the_primary_and_close_buttons() {
    let mut ui = page();
    ui.component_mut().secondary = true;
    step(&mut ui, Step::Open);
    let mut order = Vec::new();
    for _ in 0..3 {
        key(&mut ui, VirtualKey::Tab, false);
        order.push(focused(&ui));
    }
    assert_eq!(order, ["OK", "Other", "Close"]);

    key(&mut ui, VirtualKey::Tab, true);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(ui.component().log, [Step::Open, Step::Secondary]);
    assert_eq!(modals(&ui), 1);
}

#[test]
fn a_dialog_takes_no_space_and_is_centered() {
    let mut ui = page();
    let after = bounds(&ui, "after");
    step(&mut ui, Step::Open);
    assert_eq!(bounds(&ui, "after"), after);

    let card = bounds(&ui, "dialog");
    let center = |low: f32, high: f32| (low + high) / 2.0;
    assert!((center(card.left, card.right) - WINDOW.x / 2.0).abs() <= 1.0);
    assert!((center(card.top, card.bottom) - WINDOW.y / 2.0).abs() <= 1.0);
    assert_eq!(card.right - card.left, 320.0);
}

#[test]
fn a_dialog_wraps_its_content_to_its_maximum_width() {
    let mut ui = page();
    ui.component_mut().long = true;
    step(&mut ui, Step::Open);
    let card = bounds(&ui, "dialog");
    assert!(card.right - card.left > 500.0 && card.right - card.left <= 548.0);
    let body = bounds(&ui, "body");
    assert!(body.right - body.left <= 500.0);
    assert!(body.bottom - body.top > 40.0, "{body:?}");
}

#[test]
fn opening_a_dialog_closes_popups_outside_it() {
    let mut ui = page();
    let combo = bounds(&ui, "page combo");
    click_at(&mut ui, Vector2::new(combo.left + 10.0, combo.top + 10.0));
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);

    step(&mut ui, Step::Open);
    assert_eq!(ui.root(MAIN).open_popups(), ui.root(MAIN).modals());
    assert_eq!(focused(&ui), "One");

    // A popup in the dialog opens over it, and Escape closes it before the dialog.
    let combo = bounds(&ui, "dialog combo");
    click_at(&mut ui, Vector2::new(combo.left + 10.0, combo.top + 10.0));
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 2);
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(ui.root(MAIN).open_popups().len(), 1);
    assert_eq!(modals(&ui), 1);
    assert_eq!(ui.component().log, [Step::Open]);
}

#[test]
fn a_dialog_dims_the_window_and_is_exposed_as_a_dialog() {
    let mut ui = page();
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    let [before] = colors(&mut ui, [(150, 290)]);
    step(&mut ui, Step::Open);
    let [after] = colors(&mut ui, [(150, 290)]);
    assert!(after[0] < before[0] - 40, "{before:?} {after:?}");

    let tree = ui.access(MAIN).unwrap();
    let dialog = tree
        .nodes
        .iter()
        .find(|node| node.automation_id == Some("dialog"))
        .unwrap();
    assert_eq!(dialog.role, Some(Role::Dialog));
    assert_eq!(dialog.name, "Title");

    // Assistive technology reaches only the dialog, as input does.
    let ok = tree.nodes.iter().find(|node| node.name == "OK").unwrap().id;
    for id in [by_id(&ui, "before"), ok] {
        let action = Action::Click;
        send(&mut ui, Event::Action { id, action });
    }
    assert_eq!(ui.component().log, [Step::Open, Step::Primary]);
}
