#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Clone, Copy)]
enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operator {
    fn apply(self, left: f64, right: f64) -> f64 {
        match self {
            Self::Add => left + right,
            Self::Subtract => left - right,
            Self::Multiply => left * right,
            Self::Divide if right != 0.0 => left / right,
            Self::Divide => 0.0,
        }
    }
}

#[derive(Clone)]
enum Message {
    Digit(u8),
    Operate(Operator),
    Percent,
    ClearEntry,
    Clear,
    Backspace,
    Reciprocal,
    Square,
    SquareRoot,
    Negate,
    Decimal,
    Equals,
}

struct Calculator {
    display: String,
    operand: Option<f64>,
    operator: Option<Operator>,
    reset_next: bool,
}

impl Default for Calculator {
    fn default() -> Self {
        Self {
            display: "0".to_string(),
            operand: None,
            operator: None,
            reset_next: false,
        }
    }
}

impl Calculator {
    fn current(&self) -> f64 {
        self.display.parse().unwrap_or(0.0)
    }

    fn show(&mut self, value: f64) {
        self.display = format_result(value);
        self.reset_next = true;
    }
}

impl Component for Calculator {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Digit(digit) => {
                let digit = char::from(b'0' + digit);
                if self.reset_next || self.display == "0" {
                    self.display = digit.to_string();
                    self.reset_next = false;
                } else {
                    self.display.push(digit);
                }
            }
            Message::Operate(next) => {
                let current = self.current();
                if let (Some(left), Some(operator)) = (self.operand, self.operator) {
                    let result = operator.apply(left, current);
                    self.display = format_result(result);
                    self.operand = Some(result);
                } else {
                    self.operand = Some(current);
                }
                self.operator = Some(next);
                self.reset_next = true;
            }
            Message::Percent => self.show(self.operand.unwrap_or(0.0) * self.current() / 100.0),
            Message::ClearEntry => {
                self.display = "0".to_string();
                self.reset_next = false;
            }
            Message::Clear => *self = Self::default(),
            Message::Backspace => {
                if self.display.len() <= 1
                    || self.display.len() == 2 && self.display.starts_with('-')
                {
                    self.display = "0".to_string();
                } else {
                    self.display.pop();
                }
            }
            Message::Reciprocal => {
                let current = self.current();
                if current != 0.0 {
                    self.show(1.0 / current);
                }
            }
            Message::Square => self.show(self.current() * self.current()),
            Message::SquareRoot => {
                let current = self.current();
                if current >= 0.0 {
                    self.show(current.sqrt());
                }
            }
            Message::Negate => {
                if self.display != "0" {
                    if self.display.starts_with('-') {
                        self.display.remove(0);
                    } else {
                        self.display.insert(0, '-');
                    }
                }
            }
            Message::Decimal => {
                if self.reset_next {
                    self.display = "0.".to_string();
                    self.reset_next = false;
                } else if !self.display.contains('.') {
                    self.display.push('.');
                }
            }
            Message::Equals => {
                if let (Some(left), Some(operator)) = (self.operand, self.operator) {
                    self.show(operator.apply(left, self.current()));
                    self.operand = None;
                    self.operator = None;
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        use Message::*;
        let keys = [
            ("%", Percent),
            ("CE", ClearEntry),
            ("C", Clear),
            ("\u{232b}", Backspace),
            ("\u{00b9}\u{2044}\u{2093}", Reciprocal),
            ("x\u{00b2}", Square),
            ("\u{221a}x", SquareRoot),
            ("\u{00f7}", Operate(Operator::Divide)),
            ("7", Digit(7)),
            ("8", Digit(8)),
            ("9", Digit(9)),
            ("\u{00d7}", Operate(Operator::Multiply)),
            ("4", Digit(4)),
            ("5", Digit(5)),
            ("6", Digit(6)),
            ("\u{2212}", Operate(Operator::Subtract)),
            ("1", Digit(1)),
            ("2", Digit(2)),
            ("3", Digit(3)),
            ("+", Operate(Operator::Add)),
            ("\u{00b1}", Negate),
            ("0", Digit(0)),
            (".", Decimal),
            ("=", Equals),
        ];
        let mut keypad = grid()
            .columns([Length::Fill(1.0); 4])
            .rows([Length::Fill(1.0); 6])
            .spacing(4.0)
            .padding(4.0);
        for (index, (text, message)) in keys.into_iter().enumerate() {
            let accent = matches!(message, Equals);
            let mut key = button(text).on_click(cx.message(message));
            if accent {
                key = key.accent();
            }
            keypad = keypad.cell(index / 4, index % 4, key);
        }

        let mut content = grid()
            .columns([Length::Fill(1.0)])
            .rows([Length::Auto, Length::Auto, Length::Fill(1.0)])
            .cell(0, 0, label("Calculator").size(Metric::SubtitleFontSize))
            .cell(
                1,
                0,
                row()
                    .padding(16.0)
                    .justify(Align::End)
                    .child(label(format_display(&self.display)).size(48.0)),
            )
            .cell(2, 0, keypad);
        let shortcuts = (0..10)
            .map(|digit| (VirtualKey::NumberPad(digit), Digit(digit)))
            .chain([
                (VirtualKey::Divide, Operate(Operator::Divide)),
                (VirtualKey::Multiply, Operate(Operator::Multiply)),
                (VirtualKey::Subtract, Operate(Operator::Subtract)),
                (VirtualKey::Add, Operate(Operator::Add)),
                (VirtualKey::Decimal, Decimal),
                (VirtualKey::Enter, Equals),
            ]);
        for (key, message) in shortcuts {
            content = content.on_key(key, cx.message(message));
        }
        // The keypad's buttons and the display fit at this size.
        window(content).min_width(300.0).min_height(360.0).into()
    }
}

/// Groups the integer digits of `value` in thousands.
fn format_display(value: &str) -> String {
    let (integer, decimal) = value.split_at(value.find('.').unwrap_or(value.len()));
    let (sign, digits) = integer
        .strip_prefix('-')
        .map_or(("", integer), |digits| ("-", digits));
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{sign}{grouped}{decimal}")
}

fn format_result(value: f64) -> String {
    if value == value.floor() && value.is_finite() {
        format!("{value:.0}")
    } else {
        format!("{value:.10}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn main() -> Result<()> {
    Application::new("Calculator")
        .size(350.0, 500.0)
        .run(Calculator::default())
}
