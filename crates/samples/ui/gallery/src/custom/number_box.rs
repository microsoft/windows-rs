//! A number box: a text field for a number in a range, with spin buttons and arrow-key steps, as
//! in WinUI. The text being typed is a draft; it is committed on Enter, on a step, and when focus
//! leaves, and a draft that is not a number is replaced by the last value.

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
}

impl Component for NumberBox {
    type Message = NumberBoxMessage;

    fn update(&mut self, message: NumberBoxMessage, _: &Context<Self>) {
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

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let step = |amount: f64| cx.message(NumberBoxMessage::Step(amount));
        let spin = |glyph: char, name: &str, amount: f64, enabled: bool| {
            // Spin buttons take the pointer but not focus, so the field keeps it.
            icon_button(icon(glyph).size(10.0), name)
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(24.0))
                .focusable(false)
                // A step also commits a draft, even at a limit of the committed value.
                .enabled(self.draft.is_some() || enabled)
                .on_click(step(amount))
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
            .role(Role::Spinner)
            .range(range)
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
                    .name(self.header.clone())
                    .on_change(cx.callback(NumberBoxMessage::Edit))
                    .width(Length::Fill(1.0)),
            )
            .child(spin('\u{E70E}', "Increase", small, self.value < self.max))
            .child(spin('\u{E70D}', "Decrease", -small, self.value > self.min));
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
    use windows_ui::testing::*;

    fn field() -> Query {
        Query::role(Role::Edit)
    }

    fn spinner() -> Query {
        Query::role(Role::Spinner)
    }

    fn value(harness: &Harness<NumberBox>) -> f64 {
        harness.find(spinner()).range().unwrap().value
    }

    /// Replaces the field's text by typing, as a user selecting all and typing does.
    fn retype(harness: &mut Harness<NumberBox>, text: &str) {
        harness.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
        harness.type_text(text);
    }

    #[test]
    fn drafts_commit_on_enter_clamped_or_revert() {
        let mut harness = Harness::new(NumberBox::new("Quantity", 5.0, 1.0, 99.0));
        harness.click(field());
        retype(&mut harness, "12");
        assert_eq!(value(&harness), 5.0);
        assert_eq!(harness.find(field()).text(), Some("12"));
        harness.key(VirtualKey::Enter);
        assert_eq!(value(&harness), 12.0);
        retype(&mut harness, "500");
        harness.key(VirtualKey::Enter);
        assert_eq!(value(&harness), 99.0);
        assert_eq!(harness.find(field()).text(), Some("99"));
        retype(&mut harness, "lots");
        harness.key(VirtualKey::Enter);
        assert_eq!(value(&harness), 99.0);
        assert_eq!(harness.find(field()).text(), Some("99"));
    }

    #[test]
    fn keys_and_spin_buttons_step_within_the_range() {
        let mut harness = Harness::new(NumberBox::new("Quantity", 5.0, 1.0, 99.0));
        harness.click(field());
        retype(&mut harness, "20");
        harness.key(VirtualKey::Up);
        assert_eq!(value(&harness), 21.0);
        harness.key(VirtualKey::PageDown);
        assert_eq!(value(&harness), 11.0);
        let decrease = harness.find(Query::name("Decrease"));
        assert_eq!(decrease.role(), Some(Role::Button));
        harness.click(decrease);
        assert_eq!(value(&harness), 10.0);
        assert!(harness.find(field()).is_focused());
        harness.set_value(spinner(), 98.0);
        harness.click(Query::name("Increase"));
        assert_eq!(value(&harness), 99.0);
        assert!(!harness.find(Query::name("Increase")).is_enabled());
        harness.click(Query::name("Increase"));
        assert_eq!(value(&harness), 99.0);
    }

    #[test]
    fn spin_buttons_step_from_the_draft_at_either_limit() {
        for (limit, button, key, expected) in [
            (1.0, "Decrease", VirtualKey::Down, 19.0),
            (99.0, "Increase", VirtualKey::Up, 21.0),
        ] {
            let mut ui = Harness::new(NumberBox::new("Quantity", limit, 1.0, 99.0));
            ui.click(field());
            retype(&mut ui, "20");
            assert_eq!(value(&ui), limit);
            ui.click(Query::name(button));
            assert_eq!(value(&ui), expected);
            assert!(ui.find(field()).is_focused());

            ui.set_value(spinner(), limit);
            retype(&mut ui, "20");
            ui.key(key);
            assert_eq!(value(&ui), expected);
        }
    }

    #[test]
    fn steps_of_a_tenth_do_not_accumulate_error() {
        let mut tenths = NumberBox::new("Weight", 0.0, 0.0, 1.0);
        tenths.small_change = 0.1;
        let mut harness = Harness::new(tenths);
        harness.click(field());
        for _ in 0..3 {
            harness.key(VirtualKey::Up);
        }
        assert_eq!(harness.find(field()).text(), Some("0.3"));
    }
}
