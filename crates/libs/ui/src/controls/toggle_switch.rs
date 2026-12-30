use super::*;

/// A switch that is on or off, with a text label. Created with [`toggle_switch`].
pub struct ToggleSwitch {
    frame: Frame,
    on: bool,
    text: String,
    on_change: Option<Callback<bool>>,
}

/// Creates a toggle switch showing `on`.
pub fn toggle_switch(on: bool, text: impl Into<String>) -> ToggleSwitch {
    ToggleSwitch {
        frame: Frame::default(),
        on,
        text: text.into(),
        on_change: None,
    }
}

impl Framed for ToggleSwitch {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl ToggleSwitch {
    /// Sets the handler invoked with the opposite of the declared state when the switch is
    /// clicked, or activated with Space or Enter.
    pub fn on_change(mut self, callback: Callback<bool>) -> Self {
        self.on_change = Some(callback);
        self
    }
}

impl From<ToggleSwitch> for Element {
    fn from(value: ToggleSwitch) -> Self {
        let on = value.on;
        let (track, knob) = if on {
            (
                accent(row()),
                dot(12.0, Color::TextOnAccent, Color::TextOnAccentDisabled),
            )
        } else {
            (
                recessed(row()),
                dot(12.0, Color::TextSecondary, Color::TextDisabled),
            )
        };
        let track = track
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(20.0))
            .padding(4.0)
            .corner_radius(10.0)
            .align(Align::Center)
            .justify(if on { Align::End } else { Align::Start })
            .child(knob);
        let on_click = value
            .on_change
            .map(|callback| Callback::new(move |()| callback.call(!on)));
        let stack = labeled(track, value.text, on_click)
            .role(Role::Switch)
            .toggled(on);
        value.frame.apply(stack)
    }
}
