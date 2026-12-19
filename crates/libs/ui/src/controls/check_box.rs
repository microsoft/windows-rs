use super::*;

const CHECK_GLYPH: char = '\u{E73E}';

/// A box that is checked or unchecked, with a text label. Created with [`check_box`].
pub struct CheckBox {
    frame: Frame,
    checked: bool,
    text: String,
    on_change: Option<Callback<bool>>,
}

/// Creates a check box showing `checked`.
pub fn check_box(checked: bool, text: impl Into<String>) -> CheckBox {
    CheckBox {
        frame: Frame::default(),
        checked,
        text: text.into(),
        on_change: None,
    }
}

impl Framed for CheckBox {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl CheckBox {
    /// Sets the handler invoked with the opposite of the declared state when the check box is
    /// clicked, or activated with Space or Enter.
    pub fn on_change(mut self, callback: Callback<bool>) -> Self {
        self.on_change = Some(callback);
        self
    }
}

impl From<CheckBox> for Element {
    fn from(value: CheckBox) -> Self {
        let indicator = indicator(value.checked, Metric::CornerRadius);
        let indicator = if value.checked {
            indicator.child(icon(CHECK_GLYPH).size(12.0))
        } else {
            indicator
        };
        let checked = value.checked;
        let on_click = value
            .on_change
            .map(|callback| Callback::new(move |()| callback.call(!checked)));
        let stack = labeled(indicator, value.text, on_click)
            .role(Role::CheckBox)
            .toggled(checked);
        value.frame.apply(stack)
    }
}
