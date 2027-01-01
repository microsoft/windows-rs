#[derive(Clone, Copy)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operator {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "\u{2212}",
            Self::Multiply => "\u{00d7}",
            Self::Divide => "\u{00f7}",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Message {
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

#[derive(Default)]
enum Entry {
    #[default]
    Waiting,
    Typing(String),
    Value(f64),
    Error(&'static str),
}

#[derive(Default)]
pub struct Calculator {
    entry: Entry,
    pending: Option<(f64, Operator)>,
}

impl Calculator {
    fn current(&self) -> f64 {
        match &self.entry {
            Entry::Waiting => self.pending.map_or(0.0, |(left, _)| left),
            Entry::Typing(text) => text.parse().unwrap(),
            Entry::Value(value) => *value,
            Entry::Error(_) => unreachable!(),
        }
    }

    pub fn expression(&self) -> String {
        match self.pending {
            Some((left, op)) => format!("{} {}", number(left), op.symbol()),
            None => String::new(),
        }
    }

    pub fn display(&self) -> String {
        match &self.entry {
            Entry::Typing(text) => grouped(text),
            Entry::Error(error) => error.to_string(),
            _ => number(self.current()),
        }
    }

    pub fn has_error(&self) -> bool {
        matches!(self.entry, Entry::Error(_))
    }

    fn input(&mut self, key: char) {
        let Entry::Typing(text) = &mut self.entry else {
            self.entry = Entry::Typing(if key == '.' {
                "0.".into()
            } else {
                key.to_string()
            });
            return;
        };
        if key == '.' {
            if !text.contains('.') {
                text.push('.');
            }
        } else if text.bytes().filter(u8::is_ascii_digit).count() < 15 {
            if text == "0" || text == "-0" {
                text.pop();
            }
            text.push(key);
        }
    }

    fn evaluate(&mut self) {
        let right = self.current();
        let Some((left, op)) = self.pending.take() else {
            return;
        };
        match op {
            Operator::Add => self.show(left + right),
            Operator::Subtract => self.show(left - right),
            Operator::Multiply => self.show(left * right),
            Operator::Divide if right == 0.0 => self.error("Cannot divide by zero"),
            Operator::Divide => self.show(left / right),
        }
    }

    pub fn press(&mut self, message: Message) {
        use Message::*;
        if self.has_error() {
            if !matches!(message, Digit(_) | Decimal | Clear | ClearEntry | Backspace) {
                return;
            }
            *self = Self::default();
        }

        match message {
            Clear => *self = Self::default(),
            ClearEntry => self.entry = Entry::Typing("0".into()),
            Digit(digit) => self.input(char::from(b'0' + digit)),
            Decimal => self.input('.'),
            Backspace => {
                if let Entry::Typing(text) = &mut self.entry {
                    text.pop();
                    if text.is_empty() || text == "-" {
                        *text = "0".into();
                    }
                }
            }
            Negate => {
                if let Entry::Typing(text) = &mut self.entry {
                    if text.starts_with('-') {
                        text.remove(0);
                    } else if text != "0" {
                        text.insert(0, '-');
                    }
                } else {
                    self.entry = Entry::Value(-self.current());
                }
            }
            Operate(op) => {
                // A second operator replaces the first until a new operand is entered.
                if !matches!(self.entry, Entry::Waiting) {
                    self.evaluate();
                }
                if !self.has_error() {
                    self.pending = Some((self.current(), op));
                    self.entry = Entry::Waiting;
                }
            }
            Equals => self.evaluate(),
            Reciprocal if self.current() == 0.0 => self.error("Cannot divide by zero"),
            Reciprocal => self.show(self.current().recip()),
            Square => self.show(self.current().powi(2)),
            SquareRoot if self.current() < 0.0 => self.error("Invalid input"),
            SquareRoot => self.show(self.current().sqrt()),
            Percent => {
                let fraction = self.current() / 100.0;
                self.show(match self.pending {
                    Some((left, Operator::Add | Operator::Subtract)) => left * fraction,
                    _ => fraction,
                });
            }
        }
    }

    fn show(&mut self, value: f64) {
        if value.is_finite() {
            self.entry = Entry::Value(value);
        } else {
            self.error("Overflow");
        }
    }

    fn error(&mut self, message: &'static str) {
        self.pending = None;
        self.entry = Entry::Error(message);
    }
}

fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if !(1e-8..1e15).contains(&value.abs()) {
        let text = format!("{value:.10e}");
        let (digits, exponent) = text.split_once('e').unwrap();
        return format!(
            "{}e{exponent}",
            digits.trim_end_matches('0').trim_end_matches('.')
        );
    }
    let text = format!("{value:.12}");
    grouped(text.trim_end_matches('0').trim_end_matches('.'))
}

fn grouped(text: &str) -> String {
    let (integer, fraction) = text.split_at(text.find('.').unwrap_or(text.len()));
    let (sign, digits) = integer
        .strip_prefix('-')
        .map_or(("", integer), |digits| ("-", digits));
    let mut result = String::from(sign);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            result.push(',');
        }
        result.push(digit);
    }
    result.push_str(fraction);
    result
}
