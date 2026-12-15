use super::*;

/// A push button with a text label. Created with [`button`].
pub struct Button {
    frame: Frame,
    text: String,
    on_click: Option<Callback<()>>,
}

/// Creates a button.
pub fn button(text: impl Into<String>) -> Button {
    Button {
        frame: Frame::default(),
        text: text.into(),
        on_click: None,
    }
}

impl Framed for Button {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Button {
    /// Sets the handler invoked when the button is clicked, or activated with Space or Enter.
    pub fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self
    }
}

impl From<Button> for Element {
    fn from(value: Button) -> Self {
        let stack = raised(row().justify(Align::Center)).child(label(value.text));
        value.frame.apply(pressable(stack, value.on_click))
    }
}
