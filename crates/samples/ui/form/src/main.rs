#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Form {
    name: String,
    code: String,
    quantity: String,
    pin: String,
}

#[derive(Clone)]
enum Message {
    Name(String),
    Code(String),
    Quantity(String),
    Pin(String),
    Clear,
}

impl Component for Form {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Name(name) => self.name = name,
            Message::Code(code) => self.code = code.to_uppercase(),
            Message::Quantity(quantity) => {
                if quantity.chars().all(|ch| ch.is_ascii_digit()) {
                    self.quantity = quantity;
                }
            }
            Message::Pin(pin) => self.pin = pin,
            Message::Clear => *self = Self::default(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let greeting = if self.name.is_empty() {
            "Hello!".to_string()
        } else {
            format!("Hello, {}!", self.name)
        };

        grid()
            .columns([Length::Auto, Length::Fill(1.0)])
            .padding(24.0)
            .spacing(12.0)
            .align(Align::Center)
            .cell_span(0, 0, 1, 2, label(greeting).size(Metric::TitleFontSize))
            .cell(1, 0, label("Name"))
            .cell(
                1,
                1,
                text_field(self.name.clone())
                    .name("Name")
                    .on_change(cx.callback(Message::Name)),
            )
            .cell(2, 0, label("Code"))
            .cell(
                2,
                1,
                text_field(self.code.clone())
                    .name("Code")
                    .placeholder("Uppercase")
                    .on_change(cx.callback(Message::Code)),
            )
            .cell(3, 0, label("Quantity"))
            .cell(
                3,
                1,
                text_field(self.quantity.clone())
                    .name("Quantity")
                    .placeholder("Digits")
                    .on_change(cx.callback(Message::Quantity)),
            )
            .cell(4, 0, label("PIN"))
            .cell(
                4,
                1,
                text_field(self.pin.clone())
                    .name("PIN")
                    .password()
                    .on_change(cx.callback(Message::Pin)),
            )
            .cell(
                5,
                1,
                row().child(button("Clear").on_click(cx.message(Message::Clear))),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Form")
        .size(400.0, 360.0)
        .run(Form::default())
}
