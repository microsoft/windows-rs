//! A number box: a text field for a number in a range, with spin buttons and arrow-key steps, as
//! in WinUI. The text being typed is a draft; it is committed on Enter, on a step, and when focus
//! leaves, and a draft that is not a number is replaced by the last value.

use crate::style::*;
use windows_ui::*;

pub struct NumberBox {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub small_change: f64,
    pub large_change: f64,
    header: String,
    draft: Option<String>,
}

#[derive(Clone)]
pub enum NumberBoxMessage {
    Edit(String),
    Focus(bool),
    Commit,
    /// Commits the draft, then adds this amount.
    Step(f64),
    /// Sets the value, as assistive technology does.
    Set(f64),
}

impl NumberBox {
    pub fn new(header: impl Into<String>, value: f64, min: f64, max: f64) -> Self {
        let mut number_box = Self {
            value: 0.0,
            min,
            max,
            small_change: 1.0,
            large_change: 10.0,
            header: header.into(),
            draft: None,
        };
        number_box.set(value);
        number_box
    }

    fn set(&mut self, value: f64) {
        // Rounding hides the binary error that repeated steps of 0.1 accumulate.
        self.value = (value.clamp(self.min, self.max) * 1e9).round() / 1e9;
    }

    fn commit(&mut self) {
        if let Some(draft) = self.draft.take()
            && let Ok(value) = draft.trim().parse::<f64>()
            && value.is_finite()
        {
            self.set(value);
        }
    }

    pub fn text(&self) -> String {
        self.draft.clone().unwrap_or_else(|| self.value.to_string())
    }

    /// Applies a message. Separate from `update`, which needs a `Context`, so tests can call it.
    fn apply(&mut self, message: NumberBoxMessage) {
        match message {
            NumberBoxMessage::Edit(text) => self.draft = Some(text),
            NumberBoxMessage::Focus(true) => {}
            NumberBoxMessage::Focus(false) | NumberBoxMessage::Commit => self.commit(),
            NumberBoxMessage::Step(amount) => {
                self.commit();
                self.set(self.value + amount);
            }
            NumberBoxMessage::Set(value) => {
                self.draft = None;
                self.set(value);
            }
        }
    }
}

impl Component for NumberBox {
    type Message = NumberBoxMessage;

    fn update(&mut self, message: NumberBoxMessage, _: &mut Context<Self>) {
        self.apply(message);
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let step = |amount: f64| cx.message(NumberBoxMessage::Step(amount));
        let spin = |glyph: char, amount: f64, enabled: bool| {
            // Spin buttons take the pointer but not focus, so the field keeps it.
            subtle(row())
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(24.0))
                .focusable(false)
                .enabled(enabled)
                .on_click(step(amount))
                .child(icon(glyph).size(10.0))
        };
        let (small, large) = (self.small_change, self.large_change);
        let range = RangeValue {
            value: self.value,
            min: self.min,
            max: self.max,
            small_change: small,
            large_change: large,
        };
        let field = row()
            .spacing(2.0)
            .align(Align::Center)
            .role(Role::Spinner(range))
            .name(self.header.clone())
            .on_set_value(cx.callback(NumberBoxMessage::Set))
            .on_focus(cx.callback(NumberBoxMessage::Focus))
            .on_key(VirtualKey::Up, step(small))
            .on_key(VirtualKey::Down, step(-small))
            .on_key(VirtualKey::PageUp, step(large))
            .on_key(VirtualKey::PageDown, step(-large))
            .on_key(VirtualKey::Enter, cx.message(NumberBoxMessage::Commit))
            .child(
                text_field(self.text())
                    .on_change(cx.callback(NumberBoxMessage::Edit))
                    .width(Length::Fill(1.0)),
            )
            .child(spin('\u{E70E}', small, self.value < self.max))
            .child(spin('\u{E70D}', -small, self.value > self.min));
        column()
            .spacing(4.0)
            .width(Length::Fixed(160.0))
            .child(label(self.header.clone()))
            .child(field)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(number_box: &mut NumberBox, message: NumberBoxMessage) {
        number_box.apply(message);
    }

    #[test]
    fn drafts_commit_clamped_or_revert() {
        let mut number_box = NumberBox::new("Quantity", 5.0, 1.0, 99.0);
        apply(&mut number_box, NumberBoxMessage::Edit("12".into()));
        assert_eq!((number_box.value, number_box.text()), (5.0, "12".into()));
        apply(&mut number_box, NumberBoxMessage::Commit);
        assert_eq!((number_box.value, number_box.text()), (12.0, "12".into()));
        apply(&mut number_box, NumberBoxMessage::Edit("500".into()));
        apply(&mut number_box, NumberBoxMessage::Focus(false));
        assert_eq!(number_box.value, 99.0);
        apply(&mut number_box, NumberBoxMessage::Edit("lots".into()));
        apply(&mut number_box, NumberBoxMessage::Commit);
        assert_eq!((number_box.value, number_box.text()), (99.0, "99".into()));
    }

    #[test]
    fn steps_commit_the_draft_first_and_stay_in_range() {
        let mut number_box = NumberBox::new("Quantity", 5.0, 1.0, 99.0);
        apply(&mut number_box, NumberBoxMessage::Edit("20".into()));
        apply(&mut number_box, NumberBoxMessage::Step(1.0));
        assert_eq!(number_box.value, 21.0);
        apply(&mut number_box, NumberBoxMessage::Step(100.0));
        assert_eq!(number_box.value, 99.0);
        let mut tenths = NumberBox::new("Weight", 0.0, 0.0, 1.0);
        for _ in 0..3 {
            apply(&mut tenths, NumberBoxMessage::Step(0.1));
        }
        assert_eq!(tenths.text(), "0.3");
    }
}
