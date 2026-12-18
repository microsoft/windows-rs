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
fn a_popup_opened_from_the_keyboard_keeps_the_focus_ring() {
    let mut ui = popper(|cx| popup(anchor(), item("A", 10, cx)).into());
    key(&mut ui, VirtualKey::Tab, false);
    key(&mut ui, VirtualKey::Enter, false);
    present(&mut ui);
    assert_eq!((open_popups(&ui), focused_label(&ui).as_str()), (1, "A"));
    assert!(ui.window(MAIN).input.focus_visible);
}

#[test]
fn popup_content_is_drawn_over_scroll_views() {
    // The scroll view ends at 60, and the red content opens at 44-164 over it and Beneath.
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
