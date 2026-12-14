#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Form {
    name: String,
    code: String,
    quantity: String,
}

#[derive(Clone)]
enum Message {
    Name(String),
    Code(String),
    Quantity(String),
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
            Message::Clear => *self = Self::default(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let greeting = if self.name.is_empty() {
            "Hello!".to_string()
        } else {
            format!("Hello, {}!", self.name)
        };

        column()
            .padding(24.0)
            .spacing(12.0)
            .child(label(greeting).size(28.0))
            .child(
                text_field(self.name.clone())
                    .placeholder("Name")
                    .on_change(cx.callback(Message::Name)),
            )
            .child(
                text_field(self.code.clone())
                    .placeholder("Code (uppercase)")
                    .on_change(cx.callback(Message::Code)),
            )
            .child(
                text_field(self.quantity.clone())
                    .placeholder("Quantity (digits)")
                    .on_change(cx.callback(Message::Quantity)),
            )
            .child(row().child(button("Clear").on_click(cx.message(Message::Clear))))
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Form")
        .size(400.0, 320.0)
        .run(Form::default())
}
