#![windows_subsystem = "windows"]

//! The keypad and keyboard send the same messages. The model keeps the number being typed
//! separate from calculated values so rounding the display never changes the next calculation.

mod model;
#[cfg(test)]
mod tests;

use model::*;
use windows_ui::*;

impl Component for Calculator {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        self.press(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        use Message::*;
        use Operator::*;

        let keys = [
            ("%", Percent),
            ("CE", ClearEntry),
            ("C", Clear),
            ("\u{232b}", Backspace),
            ("\u{00b9}\u{2044}\u{2093}", Reciprocal),
            ("x\u{00b2}", Square),
            ("\u{221a}x", SquareRoot),
            (Divide.symbol(), Operate(Divide)),
            ("7", Digit(7)),
            ("8", Digit(8)),
            ("9", Digit(9)),
            (Multiply.symbol(), Operate(Multiply)),
            ("4", Digit(4)),
            ("5", Digit(5)),
            ("6", Digit(6)),
            (Subtract.symbol(), Operate(Subtract)),
            ("1", Digit(1)),
            ("2", Digit(2)),
            ("3", Digit(3)),
            (Add.symbol(), Operate(Add)),
            ("\u{00b1}", Negate),
            ("0", Digit(0)),
            (".", Decimal),
            ("=", Equals),
        ];
        let mut keypad = grid()
            .columns([Length::Fill(1.0); 4])
            .rows([Length::Fill(1.0); 6])
            .spacing(4.0)
            .height(Length::Fill(1.0));
        for (index, (text, message)) in keys.into_iter().enumerate() {
            let key = row()
                .align(Align::Center)
                .justify(Align::Center)
                .role(Role::Button)
                .name(text)
                .on_click(cx.message(message));
            let key = match message {
                Digit(_) | Decimal => raised(key).inner_fill().child(label(text).size(20.0)),
                Equals => accent(raised(key)).child(label(text).size(22.0)),
                _ => subtle(key).child(label(text).size(17.0)),
            };
            let key = match message {
                Clear => key.tooltip("Clear (Esc)"),
                ClearEntry => key.tooltip("Clear entry (Delete)"),
                Backspace => key.tooltip("Backspace"),
                Negate => key.tooltip("Change sign (F9)"),
                Reciprocal => key.tooltip("Reciprocal"),
                Square => key.tooltip("Square"),
                SquareRoot => key.tooltip("Square root"),
                _ => key,
            };
            keypad = keypad.cell(index / 4, index % 4, key);
        }

        let display = cx.responsive(|app, size, _| {
            let text = app.display();
            // Budget just over half an em per digit, including room for separators.
            let font = (size.x / (0.62 * text.len() as f32)).min(46.0);
            let color = if app.has_error() {
                Color::Critical
            } else {
                Color::Text
            };
            row()
                .align(Align::Center)
                .justify(Align::End)
                .child(
                    label(text)
                        .id("display")
                        .size(font)
                        .color(color)
                        .live(Politeness::Polite),
                )
                .into()
        });
        let mut content = column()
            .padding(8.0)
            .spacing(4.0)
            .child(
                row()
                    .height(Length::Fixed(24.0))
                    .justify(Align::End)
                    .child(label(self.expression()).color(Color::TextSecondary)),
            )
            .child(display.height(Length::Fixed(68.0)))
            .child(keypad);
        for digit in 0..10 {
            let press = cx.message(Digit(digit));
            content = content
                .on_key(VirtualKey::Digit(b'0' + digit), press.clone())
                .on_key(VirtualKey::NumberPad(digit), press);
        }
        for (key, message) in [
            (VirtualKey::Divide, Operate(Divide)),
            (VirtualKey::Slash, Operate(Divide)),
            (VirtualKey::Multiply, Operate(Multiply)),
            (VirtualKey::Subtract, Operate(Subtract)),
            (VirtualKey::Minus, Operate(Subtract)),
            (VirtualKey::Add, Operate(Add)),
            (VirtualKey::Decimal, Decimal),
            (VirtualKey::Period, Decimal),
            (VirtualKey::Enter, Equals),
            (VirtualKey::Plus, Equals),
            (VirtualKey::Backspace, Backspace),
            (VirtualKey::Delete, ClearEntry),
            (VirtualKey::Escape, Clear),
            (VirtualKey::Function(9), Negate),
        ] {
            content = content.on_key(key, cx.message(message));
        }
        for (key, message) in [
            (VirtualKey::Plus, Operate(Add)),
            (VirtualKey::Digit(b'8'), Operate(Multiply)),
            (VirtualKey::Digit(b'5'), Percent),
        ] {
            content = content.on_key(Shortcut::new(key).shift(), cx.message(message));
        }
        window(content).min_width(300.0).min_height(360.0).into()
    }
}

fn main() -> Result<()> {
    Application::new("Calculator")
        .size(350.0, 500.0)
        .run(Calculator::default())
}
