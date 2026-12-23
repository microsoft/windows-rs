//! Application content in the title bar.

use super::*;

/// What the harness reserves for the system buttons.
const BUTTONS: (f32, f32) = (138.0, 32.0);

#[derive(Clone, Copy, PartialEq)]
enum Strip {
    None,
    Bar,
    Tall,
    Fixed,
}

struct Bars {
    strip: Strip,
    menu: bool,
    dialog: bool,
    context: bool,
    clicks: u32,
    hovers: u32,
    text: String,
}

#[derive(Clone)]
enum Message {
    Strip(Strip),
    Menu(bool),
    Dialog,
    Context(bool),
    Click,
    Hover,
    Text(String),
}

impl Component for Bars {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Strip(strip) => self.strip = strip,
            Message::Menu(open) => self.menu = open,
            Message::Dialog => self.dialog = true,
            Message::Context(open) => self.context = open,
            Message::Click => self.clicks += 1,
            Message::Hover => self.hovers += 1,
            Message::Text(text) => self.text = text,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = column().id("content").role(Role::Group).child(
            text_field(&self.text)
                .id("field")
                .on_change(cx.callback(Message::Text)),
        );
        let window = window(content);
        if self.strip == Strip::None {
            return window.into();
        }
        let mut menu = column().child(label("Menu").id("menu"));
        if self.dialog {
            menu = menu.child(modal(label("Dialog")));
        }
        let height = if self.strip == Strip::Tall {
            48.0
        } else {
            20.0
        };
        let bar = row()
            .id("bar")
            .role(Role::Group)
            .on_hover(cx.callback(|_| Message::Hover))
            .child(label("Title").id("title").width(Length::Fixed(60.0)))
            .child(
                popup(
                    button("Back")
                        .id("back")
                        .width(Length::Fixed(60.0))
                        .height(Length::Fixed(height))
                        .on_click(cx.message(Message::Click)),
                    menu,
                )
                .open(self.menu, cx.callback(Message::Menu)),
            );
        if self.strip == Strip::Fixed {
            return window.title_bar(bar.height(Length::Fixed(48.0))).into();
        }
        let bar = popup(bar, label("Paste"))
            .context()
            .open(self.context, cx.callback(Message::Context));
        window.title_bar(bar).into()
    }
}

#[test]
fn the_outermost_binding_still_works_without_focus_in_a_framed_window() {
    let mut harness = app(|cx| {
        window(column().on_key(VirtualKey::Letter(b'K'), cx.message(1)))
            .title_bar(label("Title"))
            .into()
    });
    assert!(harness.focused().is_none());
    harness.key(VirtualKey::Letter(b'K'));
    assert_eq!(harness.component().clicks, [1]);
}

fn bars(strip: Strip) -> Harness<Bars> {
    Harness::new(Bars {
        strip,
        menu: false,
        dialog: false,
        context: false,
        clicks: 0,
        hovers: 0,
        text: String::new(),
    })
    .size(400.0, 300.0)
}

#[test]
fn title_bar_content_leaves_room_for_the_system_buttons() {
    let harness = bars(Strip::Bar);
    let bar = harness.find(Query::id("bar")).bounds();
    assert_eq!((bar.left, bar.top), (0.0, 0.0));
    assert_eq!((bar.right, bar.bottom), (400.0 - BUTTONS.0, BUTTONS.1));
    let content = harness.find(Query::id("content")).bounds();
    assert_eq!((content.left, content.top), (0.0, BUTTONS.1));
    assert_eq!((content.right, content.bottom), (400.0, 300.0));
}

#[test]
fn taller_content_makes_a_taller_title_bar() {
    let harness = bars(Strip::Tall);
    assert_eq!(harness.find(Query::id("bar")).bounds().bottom, 48.0);
    assert_eq!(harness.find(Query::id("content")).bounds().top, 48.0);
}

#[test]
fn a_declared_height_sets_the_title_bar_height() {
    let harness = bars(Strip::Fixed);
    assert_eq!(harness.find(Query::id("bar")).bounds().bottom, 48.0);
    assert_eq!(harness.find(Query::id("content")).bounds().top, 48.0);
}

#[test]
fn a_secondary_click_on_the_title_bar_opens_no_context_menu() {
    let mut harness = bars(Strip::Bar);
    harness.right_click(Query::id("title"));
    assert!(!harness.component().context);
    harness.right_click(Query::id("back"));
    assert!(harness.component().context);
}

#[test]
fn only_controls_in_the_title_bar_are_hovered() {
    let mut harness = bars(Strip::Bar);
    harness.hover(Query::id("title"));
    assert_eq!(harness.component().hovers, 0);
    harness.hover(Query::id("back"));
    assert_eq!(harness.component().hovers, 1);
    harness.hover(Query::id("title"));
    assert_eq!(harness.component().hovers, 2, "the pointer left");
    // The system takes the release of a press there too.
    harness.click(Query::id("title"));
    let title = Vector2::new(1.0, 5.0);
    harness.pointer(Pointer::Down(title, 1));
    harness.pointer(Pointer::Up(title));
    assert_eq!(harness.component().hovers, 2);
}

#[test]
fn a_press_on_empty_content_does_not_capture_the_pointer_over_the_title_bar() {
    let mut harness = bars(Strip::Bar);
    let title = Vector2::new(1.0, 5.0);
    harness.pointer(Pointer::Down(Vector2::new(10.0, 200.0), 1));
    harness.pointer(Pointer::Move(title));
    harness.pointer(Pointer::Up(title));
    assert_eq!(harness.component().hovers, 0);
}

#[test]
fn cancelling_selection_returns_the_title_bar_to_the_system() {
    let mut harness = bars(Strip::Bar);
    let field = harness.find(Query::id("field")).bounds();
    let start = Vector2::new(field.left + 5.0, (field.top + field.bottom) / 2.0);
    harness.pointer(Pointer::Down(start, 1));
    harness.pointer(Pointer::Cancel);
    harness.hover(Query::id("title"));
    assert_eq!(harness.component().hovers, 0);
}

#[test]
fn a_drag_from_the_content_continues_over_the_title_bar() {
    let mut harness = bars(Strip::Bar);
    harness.click(Query::id("field"));
    harness.type_text("ab");
    let field = harness.find(Query::id("field")).bounds();
    let end = Vector2::new(field.right - 20.0, (field.top + field.bottom) / 2.0);
    let title = Vector2::new(1.0, 5.0);
    harness.pointer(Pointer::Down(end, 1));
    harness.pointer(Pointer::Move(title));
    harness.pointer(Pointer::Up(title));
    harness.type_text("c");
    assert_eq!(harness.component().text, "c");
}

#[test]
fn the_content_keeps_its_state_when_the_title_bar_comes_and_goes() {
    let mut harness = bars(Strip::None);
    harness.click(Query::id("field"));
    harness.type_text("ab");
    for strip in [Strip::Bar, Strip::None] {
        harness.send(Message::Strip(strip));
        assert!(harness.find(Query::id("field")).is_focused());
        harness.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
        assert_ne!(harness.component().text, "ab", "undo history was lost");
        harness.type_text("ab");
    }
    assert_eq!(harness.find(Query::id("content")).bounds().top, 0.0);
}

#[test]
fn controls_in_the_title_bar_work() {
    let mut harness = bars(Strip::Bar);
    harness.click(Query::id("back"));
    assert_eq!(harness.component().clicks, 1);
}

#[test]
fn a_title_bar_press_closes_an_open_popup() {
    let mut harness = bars(Strip::Bar);
    harness.send(Message::Menu(true));
    harness.click_over(Query::id("title"));
    assert!(!harness.component().menu);
}

#[test]
fn a_title_bar_press_does_not_close_a_popup_with_a_dialog() {
    let mut harness = bars(Strip::Bar);
    harness.send(Message::Menu(true));
    harness.send(Message::Dialog);
    harness.click_over(Query::id("title"));
    assert!(harness.component().menu);
}
