use super::*;

/// A header that shows or hides the content below it. Created with [`expander`].
pub struct Expander {
    frame: Frame,
    header: String,
    expanded: bool,
    content: Element,
    on_toggle: Option<Callback<bool>>,
}

/// Creates an expander showing `content` below `header` while `expanded`.
pub fn expander(
    header: impl Into<String>,
    expanded: bool,
    content: impl Into<Element>,
) -> Expander {
    Expander {
        frame: Frame::default(),
        header: header.into(),
        expanded,
        content: content.into(),
        on_toggle: None,
    }
}

impl Framed for Expander {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Expander {
    /// Sets the handler invoked with the opposite of the declared state when the header is
    /// clicked, or activated with Space or Enter.
    pub fn on_toggle(mut self, callback: Callback<bool>) -> Self {
        self.on_toggle = Some(callback);
        self
    }
}

impl From<Expander> for Element {
    fn from(value: Expander) -> Self {
        let expanded = value.expanded;
        let on_click = value
            .on_toggle
            .map(|callback| Callback::new(move |()| callback.call(!expanded)));
        let chevron = if expanded {
            CHEVRON_UP_GLYPH
        } else {
            CHEVRON_DOWN_GLYPH
        };
        let header = row()
            .padding_xy(16.0, 0.0)
            .spacing(8.0)
            .align(Align::Center)
            .min_height(48.0)
            .corner_radius(Metric::CornerRadius)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke)
                    .foreground(Color::Text),
            )
            .hover(
                Style::new()
                    .fill(Color::ControlFillHover)
                    .stroke(Color::ControlStrokeHover)
                    .foreground(Color::TextHover),
            )
            .pressed(
                Style::new()
                    .fill(Color::ControlFillPressed)
                    .foreground(Color::TextSecondary),
            )
            .disabled(Style::new().foreground(Color::TextDisabled))
            .child(label(value.header).width(Length::Fill(1.0)))
            .child(icon(chevron).size(12.0));
        let mut frame = value.frame;
        let header = frame
            .take_access_key()
            .apply(pressable(header, on_click).expanded(expanded));
        let stack = column().child(header);
        let stack = if expanded {
            stack.child(
                column()
                    .padding(16.0)
                    .corner_radius(Metric::CornerRadius)
                    .style(
                        Style::new()
                            .fill(Color::Surface)
                            .stroke(Color::SurfaceStroke),
                    )
                    .child(value.content),
            )
        } else {
            stack
        };
        frame.apply(stack)
    }
}
