use super::*;

/// One of a set of mutually exclusive options, with a text label. Created with
/// [`radio_button`].
pub struct RadioButton {
    frame: Frame,
    selected: bool,
    text: String,
    on_select: Option<Callback<()>>,
}

/// Creates a radio button showing `selected`.
pub fn radio_button(selected: bool, text: impl Into<String>) -> RadioButton {
    RadioButton {
        frame: Frame::default(),
        selected,
        text: text.into(),
        on_select: None,
    }
}

impl Framed for RadioButton {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl RadioButton {
    /// Sets the handler invoked when the radio button is clicked, or activated with Space or
    /// Enter, including when it is already selected.
    pub fn on_select(mut self, callback: Callback<()>) -> Self {
        self.on_select = Some(callback);
        self
    }
}

impl From<RadioButton> for Element {
    fn from(value: RadioButton) -> Self {
        let indicator = indicator(value.selected, 10.0);
        let indicator = if value.selected {
            indicator.child(dot(10.0, Color::TextOnAccent, Color::TextOnAccent))
        } else {
            indicator
        };
        let stack = labeled(indicator, value.text, value.on_select)
            .selected(value.selected)
            .role(Role::RadioButton(value.selected));
        value.frame.apply(stack)
    }
}
