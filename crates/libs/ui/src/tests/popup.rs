use super::*;

pub(super) struct Popper {
    pub(super) view: fn(&mut ViewContext<Self>) -> Element,
    pub(super) clicks: Vec<u32>,
}

impl Component for Popper {
    type Message = u32;

    fn update(&mut self, message: u32, _: &mut Context<Self>) {
        self.clicks.push(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        (self.view)(cx)
    }
}

pub(super) fn popper(view: fn(&mut ViewContext<Popper>) -> Element) -> Ui<Popper> {
    let mut ui = new_ui(Popper {
        view,
        clicks: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    ui
}

pub(super) fn item(text: &str, message: u32, cx: &mut ViewContext<Popper>) -> Element {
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

/// Before at 0-40, Open at 40-80, Beneath at 80-120. The menu opens below Open with A at 84-124,
/// B at 124-164, and More at 164-204, whose own menu has Deep at 208-248.
pub(super) fn menu(cx: &mut ViewContext<Popper>) -> Element {
    let more = popup(item("More", 12, cx), item("Deep", 20, cx));
    column()
        .align(Align::Start)
        .child(item("Before", 1, cx))
        .child(popup(
            anchor(),
            column()
                .child(item("A", 10, cx))
                .child(item("B", 11, cx))
                .child(more),
        ))
        .child(item("Beneath", 2, cx))
        .into()
}

pub(super) fn open_popups(ui: &Ui<Popper>) -> usize {
    ui.root(MAIN).open_popups().len()
}

pub(super) fn label_of(node: &Node) -> String {
    let mut found = None;
    node.visit(&mut |node| {
        if found.is_none()
            && let NodeKind::Label { text, .. } = &node.kind
        {
            found = Some(text.string.clone());
        }
    });
    found.unwrap_or_default()
}

pub(super) fn focused_label(ui: &Ui<Popper>) -> String {
    label_of(
        ui.root(MAIN)
            .find(ui.window(MAIN).input.focused().unwrap())
            .unwrap(),
    )
}

pub(super) fn content_bounds(ui: &Ui<Popper>) -> Rect {
    let id = *ui.root(MAIN).open_popups().last().unwrap();
    ui.root(MAIN)
        .find(id)
        .unwrap()
        .popup_content()
        .unwrap()
        .bounds
}

#[test]
fn popup_opens_from_its_anchor_and_closes_when_an_item_is_invoked() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "A");

    // A is drawn over Beneath, so it takes the pointer.
    send(&mut ui, Event::PointerMove(Vector2::new(50.0, 100.0)));
    let hovered = ui
        .root(MAIN)
        .find(ui.window(MAIN).input.hovered.unwrap())
        .unwrap();
    assert_eq!(label_of(hovered), "A");

    click_at(&mut ui, Vector2::new(50.0, 140.0));
    present(&mut ui);
    assert_eq!(ui.component().clicks, [11]);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
}

#[test]
fn popup_with_builds_its_content_only_while_open() {
    static BUILDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mut ui = popper(|cx| {
        let deep = item("Deep", 20, cx);
        popup_with(anchor(), move || {
            BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            deep
        })
        .into()
    });
    let builds = || BUILDS.load(std::sync::atomic::Ordering::Relaxed);
    ui.queue(0);
    present(&mut ui);
    assert_eq!(builds(), 0);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(builds(), 1);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    ui.queue(0);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(builds(), 1);
}

#[test]
fn press_outside_a_popup_only_closes_it() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);

    // Between the anchor and the menu, over Beneath.
    click_at(&mut ui, Vector2::new(50.0, 82.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert!(ui.component().clicks.is_empty());
    click_at(&mut ui, Vector2::new(50.0, 82.0));
    assert_eq!(ui.component().clicks, [2]);

    // Pressing the anchor closes the popup rather than opening it again.
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);

    // Losing window focus closes the popup.
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    send(&mut ui, Event::FocusOut);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(ui.component().clicks, [2]);
}

#[test]
fn popup_keeps_keyboard_focus_until_it_closes() {
    let mut ui = popper(menu);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "A");
    assert!(ui.window(MAIN).input.focus_visible);

    let mut order = Vec::new();
    for _ in 0..3 {
        key(&mut ui, VirtualKey::Tab, false);
        order.push(focused_label(&ui));
    }
    key(&mut ui, VirtualKey::Up, false);
    order.push(focused_label(&ui));
    key(&mut ui, VirtualKey::Down, false);
    order.push(focused_label(&ui));
    assert_eq!(order, ["B", "More", "A", "More", "A"]);

    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
    key(&mut ui, VirtualKey::Tab, false);
    assert_eq!(focused_label(&ui), "Beneath");
    assert!(ui.component().clicks.is_empty());
}

#[test]
fn nested_popups_close_innermost_first() {
    let mut ui = popper(menu);
    click_at(&mut ui, Vector2::new(50.0, 60.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 184.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    assert_eq!(focused_label(&ui), "Deep");

    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "More");

    // A press in the outer menu closes only the inner one.
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 2);
    click_at(&mut ui, Vector2::new(50.0, 100.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);

    // Invoking an item in the inner menu closes both.
    click_at(&mut ui, Vector2::new(50.0, 184.0));
    present(&mut ui);
    click_at(&mut ui, Vector2::new(50.0, 228.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");
    assert_eq!(ui.component().clicks, [12, 12, 12, 20]);
}

#[test]
fn popup_content_is_drawn_over_scroll_views_and_blocks_input_beneath() {
    // The scroll view ends at 60, Beneath is at 60-100, and the red content at 44-164 ends with
    // items at 84-124 and 124-164.
    let mut ui = popper(|cx| {
        let content = column()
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
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    let [inside, outside] = colors(&mut ui, [(40, 70), (90, 70)]);
    assert_eq!(content_bounds(&ui), Rect::new(0.0, 44.0, 80.0, 164.0));
    assert_eq!(inside, [255, 0, 0]);
    assert_ne!(outside, [255, 0, 0]);

    click_at(&mut ui, Vector2::new(40.0, 70.0));
    send(&mut ui, Event::PointerMove(Vector2::new(40.0, 70.0)));
    assert_eq!(ui.window(MAIN).input.hovered, None);
    assert!(ui.component().clicks.is_empty());
    assert_eq!(open_popups(&ui), 1);

    // Focus within the content does not scroll the view around the popup.
    key(&mut ui, VirtualKey::Tab, false);
    ui.prepare();
    assert_eq!(focused_label(&ui), "Two");
    let scroll = ui.root(MAIN).children[0].id;
    let Some(NodeKind::Scroll(state)) = ui.root(MAIN).find(scroll).map(|node| &node.kind) else {
        panic!();
    };
    assert_eq!(state.offset, 0.0);
}

#[test]
fn popup_opens_above_when_there_is_more_room_and_stays_in_the_window() {
    // The anchor is at 250-350 by 220-260; 36 pixels remain below it and 216 above.
    let mut ui = popper(|_| {
        let content = row()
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
    click_at(&mut ui, Vector2::new(270.0, 240.0));
    present(&mut ui);
    assert_eq!(content_bounds(&ui), Rect::new(220.0, 96.0, 300.0, 216.0));
}

#[test]
fn popup_is_sized_in_the_layout_as_its_anchor() {
    // The anchor fills the height left under a fixed row and keeps its limits.
    let mut ui = popper(|_| {
        let anchor = column()
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .min_width(320.0)
            .id("anchor");
        column()
            .child(row().height(Length::Fixed(100.0)))
            .child(context_menu(anchor, [menu_item("A")]))
            .into()
    });
    present(&mut ui);
    let mut bounds = None;
    ui.root(MAIN).visit(&mut |node| {
        if node.tag == Some("anchor") {
            bounds = Some(node.bounds);
        }
    });
    assert_eq!(bounds, Some(Rect::new(0.0, 100.0, 320.0, 300.0)));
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

#[derive(Clone)]
enum FlyoutMessage {
    Request(bool),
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
    let mut ui = new_ui(Flyout {
        open: false,
        deaf: true,
        context: false,
        month: 0,
        requests: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let open = |ui: &Ui<Flyout>| ui.root(MAIN).open_popups().len();
    let focused = |ui: &Ui<Flyout>| {
        label_of(
            ui.root(MAIN)
                .find(ui.window(MAIN).input.focused().unwrap())
                .unwrap(),
        )
    };

    // Invoking the anchor only asks, so an application that does not answer keeps it closed.
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(ui.component().requests, [true]);
    assert_eq!(open(&ui), 0);

    ui.component_mut().deaf = false;
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(open(&ui), 1);
    assert_eq!(focused(&ui), "Next");

    // Invoking its content does not close it.
    click_at(&mut ui, Vector2::new(50.0, 64.0));
    present(&mut ui);
    assert_eq!((ui.component().month, open(&ui)), (1, 1));

    // Declaring it closed closes it and returns focus to the anchor.
    click_at(&mut ui, Vector2::new(50.0, 104.0));
    present(&mut ui);
    assert_eq!(open(&ui), 0);
    assert_eq!(focused(&ui), "Open");
    assert_eq!(ui.component().requests, [true, true]);

    // The application opens it without input, and Escape asks to close it.
    ui.queue(FlyoutMessage::Show);
    ui.update();
    present(&mut ui);
    assert_eq!(open(&ui), 1);
    assert_eq!(focused(&ui), "Next");
    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(ui.component().requests, [true, true, false]);
    assert_eq!(open(&ui), 0);

    // A focus request made with the declaration wins over focusing the first item.
    ui.queue(FlyoutMessage::ShowDay);
    ui.update();
    while let Some(requests) = ui.resolve_requests() {
        for call in requests.calls {
            call();
        }
    }
    present(&mut ui);
    assert_eq!(focused(&ui), "Day");
}

#[test]
fn a_declined_context_request_does_not_place_a_later_opening() {
    let mut ui = new_ui(Flyout {
        open: false,
        deaf: true,
        context: true,
        month: 0,
        requests: Vec::new(),
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let content = |ui: &Ui<Flyout>| {
        let id = *ui.root(MAIN).open_popups().last().unwrap();
        ui.root(MAIN)
            .find(id)
            .unwrap()
            .popup_content()
            .unwrap()
            .bounds
    };

    // The application declines a request at the pointer, then opens the popup itself, which
    // places it against its anchor.
    send(&mut ui, Event::ContextMenu(Some(Vector2::new(60.0, 30.0))));
    present(&mut ui);
    assert_eq!(ui.component().requests, [true]);
    assert!(ui.root(MAIN).open_popups().is_empty());
    ui.queue(FlyoutMessage::Show);
    ui.update();
    present(&mut ui);
    let bounds = content(&ui);
    assert_eq!((bounds.left, bounds.top), (0.0, 40.0 + theme::POPUP_GAP));

    // An answered request opens at the pointer.
    ui.queue(FlyoutMessage::Day);
    ui.update();
    present(&mut ui);
    ui.component_mut().deaf = false;
    send(&mut ui, Event::ContextMenu(Some(Vector2::new(60.0, 30.0))));
    present(&mut ui);
    let bounds = content(&ui);
    assert_eq!((bounds.left, bounds.top), (60.0, 30.0));
}

#[test]
fn raised_popups_cast_shadows_outside_their_bounds_except_in_high_contrast() {
    fn raised(_: &mut ViewContext<Popper>) -> Element {
        let content = column()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .style(Style::new().fill(Color::Surface))
            .elevation(16.0);
        column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .into()
    }
    fn flat(_: &mut ViewContext<Popper>) -> Element {
        let content = column()
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .style(Style::new().fill(Color::Surface));
        column()
            .align(Align::Start)
            .child(popup(anchor(), content))
            .into()
    }
    // The content opens at 44-104 below the anchor. Below it, the shadow; then the background.
    let points = [(50, 70), (50, 110), (50, 250)];
    let surface = [0xF9; 3];
    let background = [0xF3; 3];

    let mut ui = popper(raised);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    let [inside, below, away] = colors(&mut ui, points);
    assert_eq!((inside, away), (surface, background));
    assert!(below[0] < background[0] - 8, "{below:?}");

    let mut ui = popper(flat);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(colors(&mut ui, points), [surface, background, background]);

    let mut ui = popper(raised);
    let white = Rgba::from_rgb8(0xFF, 0xFF, 0xFF);
    let black = Rgba::from_rgb8(0, 0, 0);
    ui.set_appearance(
        false,
        Some(theme::SystemColors {
            window: white,
            window_text: black,
            highlight: black,
            highlight_text: white,
            hotlight: black,
            gray_text: black,
        }),
    );
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    assert_eq!(colors(&mut ui, points), [[0xFF; 3]; 3]);
}

/// A list whose row declares a popup and, optionally, a modal overlay.
struct RowPopup {
    open: bool,
    modal: bool,
}

impl Component for RowPopup {
    type Message = bool;

    fn update(&mut self, open: bool, _: &mut Context<Self>) {
        self.open = open;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        cx.list(1, 40.0, |this: &Self, _, cx| {
            let mut row = column()
                .child(popup(anchor(), button("Inside")).open(this.open, cx.callback(|open| open)));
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
    let mut ui = new_ui(RowPopup {
        open: false,
        modal: false,
    });
    ui.resize(MAIN, Vector2::new(300.0, 300.0));
    present(&mut ui);
    let opened = |ui: &Ui<RowPopup>| {
        let mut open = Vec::new();
        ui.root(MAIN).visit(&mut |node| {
            if let NodeKind::Popup(state) = &node.kind {
                open.push(state.open);
            }
        });
        open
    };
    let focused = |ui: &Ui<RowPopup>| {
        let id = ui.window(MAIN).input.focused()?;
        Some(label_of(ui.root(MAIN).find(id).unwrap()))
    };

    key(&mut ui, VirtualKey::Tab, false);
    present(&mut ui);
    assert_eq!(focused(&ui).as_deref(), Some("Open"));

    // The row is built after the view, in the same frame, and its popup opens with focus.
    ui.queue(true);
    ui.update();
    present(&mut ui);
    assert_eq!(opened(&ui), [true]);
    assert_eq!(focused(&ui).as_deref(), Some("Inside"));

    // Declaring it closed returns focus to the anchor.
    ui.queue(false);
    ui.update();
    present(&mut ui);
    assert_eq!(opened(&ui), [false]);
    assert_eq!(focused(&ui).as_deref(), Some("Open"));

    // A modal overlay a row declares takes focus, and the popup outside it stays closed.
    ui.component_mut().modal = true;
    ui.queue(true);
    ui.update();
    present(&mut ui);
    assert_eq!(opened(&ui), [false, true]);
    assert_eq!(focused(&ui).as_deref(), Some("Modal"));

    // Removing it returns focus to where it was.
    ui.component_mut().modal = false;
    ui.queue(false);
    ui.update();
    present(&mut ui);
    assert_eq!(opened(&ui), [false]);
    assert_eq!(focused(&ui).as_deref(), Some("Open"));
}

#[test]
fn popups_opened_by_the_user_in_rows_take_focus() {
    fn rows(cx: &mut ViewContext<Popper>) -> Element {
        cx.list(1, 40.0, |_: &Popper, _, _| {
            popup(anchor(), button("Inside")).into()
        })
        .height(Length::Fill(1.0))
        .width(Length::Fill(1.0))
        .into()
    }

    let mut ui = popper(rows);
    click_at(&mut ui, Vector2::new(50.0, 20.0));
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Inside");

    key(&mut ui, VirtualKey::Escape, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 0);
    assert_eq!(focused_label(&ui), "Open");

    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!(open_popups(&ui), 1);
    assert_eq!(focused_label(&ui), "Inside");
}
