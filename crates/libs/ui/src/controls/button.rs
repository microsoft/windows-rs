use super::*;

/// A push button with a text label. Created with [`button`].
pub struct Button {
    frame: Frame,
    text: String,
    on_click: Option<Callback<()>>,
    accent: bool,
}

/// Creates a button.
pub fn button(text: impl Into<String>) -> Button {
    Button {
        frame: Frame::default(),
        text: text.into(),
        on_click: None,
        accent: false,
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

    /// Draws the button in the accent color, to mark the default or most important action.
    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }
}

impl From<Button> for Element {
    fn from(value: Button) -> Self {
        let stack = button_stack(value.accent).child(label(value.text));
        value.frame.apply(pressable(stack, value.on_click))
    }
}

pub(super) fn button_stack(accented: bool) -> Stack {
    let stack = raised(row().justify(Align::Center));
    if accented {
        accent(stack).disabled(
            Style::new()
                .fill(Color::AccentDisabled)
                .stroke(Color::Rgba(0, 0, 0, 0))
                .foreground(Color::TextOnAccentDisabled),
        )
    } else {
        stack.inner_fill()
    }
}
