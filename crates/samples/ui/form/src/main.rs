#![windows_subsystem = "windows"]

//! A controlled form. The model accepts, normalizes or rejects each edit. Validation waits
//! for the first submit, then follows the current values without moving focus as you type.

use windows_ui::*;

#[cfg(test)]
mod tests;

const NAME: &str = "Name";
const CODE: &str = "Item code";
const QUANTITY: &str = "Quantity";
const PIN: &str = "Pickup PIN";

#[derive(Default)]
struct Form {
    session: u64,
    name: String,
    code: String,
    quantity: String,
    pin: String,
    show_errors: bool,
    receipt: Option<String>,
}

#[derive(Clone)]
enum Message {
    Name(String),
    Code(String),
    Quantity(String),
    Pin(String),
    Submit,
    Reset,
}

impl Form {
    fn first_error(&self) -> Option<(&'static str, &'static str)> {
        if self.name.trim().is_empty() {
            Some((NAME, "Enter a name for pickup."))
        } else if self.code.len() != 4 || !self.code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            Some((CODE, "Enter four letters or digits."))
        } else if !matches!(self.quantity.parse::<u8>(), Ok(1..=99)) {
            Some((QUANTITY, "Enter a quantity from 1 to 99."))
        } else if self.pin.len() != 4 {
            Some((PIN, "Enter a four-digit PIN."))
        } else {
            None
        }
    }
}

impl Component for Form {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Name(name) => self.name = name,
            Message::Code(mut code) => {
                code.make_ascii_uppercase();
                self.code = code;
            }
            Message::Quantity(text) | Message::Pin(text)
                if !text.bytes().all(|b| b.is_ascii_digit()) => {}
            Message::Quantity(quantity) => self.quantity = quantity,
            Message::Pin(pin) => self.pin = pin,
            Message::Submit => {
                if let Some((field, _)) = self.first_error() {
                    self.show_errors = true;
                    cx.focus(field);
                    cx.reveal("error");
                } else {
                    let summary =
                        format!("{} x {} for {}", self.quantity, self.code, self.name.trim());
                    *self = Self {
                        receipt: Some(summary),
                        ..Self::default()
                    };
                    cx.focus("new");
                }
            }
            Message::Reset => {
                *self = Self {
                    session: self.session + 1,
                    ..Self::default()
                };
                cx.focus(NAME);
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = column().padding(24.0).spacing(16.0).max_width(520.0);
        let reset = cx.message(Message::Reset);
        let page = if let Some(summary) = &self.receipt {
            content
                .child(label("Order summary").size(Metric::TitleFontSize))
                .child(label(summary).wrap().live(Politeness::Polite))
                .child(row().child(button("New order").id("new").accent().on_click(reset)))
        } else {
            let submit = cx.message(Message::Submit);
            content
                .child(label("Store pickup").size(Metric::TitleFontSize))
                .child(
                    label("Try a sample order. Nothing is sent.")
                        .color(Color::TextSecondary)
                        .wrap(),
                )
                .child(self.fields(cx).on_key(VirtualKey::Enter, submit.clone()))
                .child(
                    row()
                        .spacing(8.0)
                        .child(button("Submit order").accent().on_click(submit))
                        .child(button("Reset").on_click(reset)),
                )
        };
        window(scroll_view(page).height(Length::Fill(1.0)))
            .min_width(320.0)
            .min_height(240.0)
            .into()
    }
}

impl Form {
    fn fields(&self, cx: &ViewContext<Self>) -> Stack {
        let error = if self.show_errors {
            self.first_error()
        } else {
            None
        };
        let field = |name: &'static str, input: TextField| {
            let hint = error.filter(|(target, _)| *target == name);
            column()
                .spacing(4.0)
                .child(label(name))
                .child(input.id(name).name(name))
                .children(hint.map(|(_, text)| {
                    label(text)
                        .id("error")
                        .color(Color::Critical)
                        .wrap()
                        .live(Politeness::Polite)
                }))
        };
        // A new key discards undo and redo history even for fields that are already empty.
        column()
            .key(self.session)
            .spacing(12.0)
            .child(field(
                NAME,
                text_field(&self.name).on_change(cx.callback(Message::Name)),
            ))
            .child(field(
                CODE,
                text_field(&self.code)
                    .placeholder("For example, AB12")
                    .on_change(cx.callback(Message::Code)),
            ))
            .child(field(
                QUANTITY,
                text_field(&self.quantity)
                    .placeholder("1 to 99")
                    .on_change(cx.callback(Message::Quantity)),
            ))
            .child(field(
                PIN,
                text_field(&self.pin)
                    .placeholder("Four digits")
                    .password()
                    .on_change(cx.callback(Message::Pin)),
            ))
    }
}

fn main() -> Result<()> {
    Application::new("Pickup order")
        .size(400.0, 540.0)
        .run(Form::default())
}
