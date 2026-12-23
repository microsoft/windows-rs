#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Converter {
    celsius: String,
    fahrenheit: String,
}

enum Message {
    Celsius(String),
    Fahrenheit(String),
}

fn convert(text: &str, formula: fn(f64) -> f64) -> String {
    match text.trim().parse().map(formula) {
        Ok(value) if value.is_finite() => format!("{value:.2}"),
        _ => String::new(),
    }
}

impl Component for Converter {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Celsius(text) => {
                self.fahrenheit = convert(&text, |c| c * 1.8 + 32.0);
                self.celsius = text;
            }
            Message::Fahrenheit(text) => {
                self.celsius = convert(&text, |f| (f - 32.0) / 1.8);
                self.fahrenheit = text;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .padding(24.0)
            .spacing(8.0)
            .child(label("Celsius"))
            .child(
                text_field(&self.celsius)
                    .name("Celsius")
                    .on_change(cx.callback(Message::Celsius)),
            )
            .child(label("Fahrenheit"))
            .child(
                text_field(&self.fahrenheit)
                    .name("Fahrenheit")
                    .on_change(cx.callback(Message::Fahrenheit)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Temperature")
        .size(320.0, 220.0)
        .run(Converter::default())
}

#[test]
fn only_the_other_field_is_formatted() {
    use testing::*;

    let mut ui = Harness::new(Converter::default()).size(320.0, 220.0);
    let c = ui.find(Query::name("Celsius").and(Query::role(Role::Edit)));
    let f = ui.find(Query::name("Fahrenheit").and(Query::role(Role::Edit)));
    ui.focus(&c);
    ui.type_text("10.");
    assert_eq!(ui.find(&c).text(), Some("10."));
    assert_eq!(ui.find(&f).text(), Some("50.00"));
    ui.key(VirtualKey::Home);
    ui.type_text("-");
    assert_eq!(ui.find(&c).selection(), Some(1..1));
    assert_eq!(ui.find(&f).text(), Some("14.00"));
    ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
    assert_eq!(ui.find(&c).text(), Some("10."));
    assert_eq!(ui.find(&f).text(), Some("50.00"));
    ui.key(VirtualKey::Tab);
    assert!(ui.find(&f).is_focused());
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.type_text("-");
    assert_eq!(ui.find(&c).text(), Some(""));
    ui.type_text("4");
    assert_eq!(ui.find(&c).text(), Some("-20.00"));
    assert_eq!(ui.find(&f).text(), Some("-4"));
}
