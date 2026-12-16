//! Style recipes for the sample's controls. These copy the private recipes windows-ui uses for its
//! own buttons, since it does not export them.

use windows_ui::*;

/// The padding, size, and colors of a standard button.
pub fn raised(stack: Stack) -> Stack {
    stack
        .padding_xy(11.0, 5.0)
        .align(Align::Center)
        .min_height(32.0)
        .corner_radius(4.0)
        .style(
            Style::new()
                .fill(Color::ControlFill)
                .stroke(Color::ControlStroke)
                .bottom_stroke(Color::ControlStrokeBottom)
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
                .bottom_stroke(Color::ControlStroke)
                .foreground(Color::TextSecondary),
        )
        .disabled(
            Style::new()
                .fill(Color::ControlFillDisabled)
                .bottom_stroke(Color::ControlStroke)
                .foreground(Color::TextDisabled),
        )
}

/// A transparent part that shows its states, such as a spin button or a calendar day.
pub fn subtle(stack: Stack) -> Stack {
    stack
        .corner_radius(4.0)
        .align(Align::Center)
        .justify(Align::Center)
        .style(Style::new().foreground(Color::Text))
        .hover(Style::new().fill(Color::SubtleFillHover))
        .pressed(
            Style::new()
                .fill(Color::SubtleFillPressed)
                .foreground(Color::TextSecondary),
        )
        .disabled(Style::new().foreground(Color::TextDisabled))
}

/// The background and outline of a flyout.
pub fn surface(stack: Stack) -> Stack {
    stack.corner_radius(8.0).padding(8.0).style(
        Style::new()
            .fill(Color::Surface)
            .stroke(Color::SurfaceStroke),
    )
}
