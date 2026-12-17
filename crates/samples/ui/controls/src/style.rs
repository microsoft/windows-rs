//! Style recipes for the sample's controls. These copy the private recipes windows-ui uses for its
//! own buttons, since it does not export them. They use the same theme roles, so they follow the
//! app's theme as the stock controls do.

use windows_ui::*;

/// The padding, size, and colors of a standard button.
pub fn raised(stack: Stack) -> Stack {
    stack
        .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY)
        .align(Align::Center)
        .min_height(Metric::ControlHeight)
        .corner_radius(Metric::CornerRadius)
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
        .corner_radius(Metric::CornerRadius)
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
    stack
        .corner_radius(Metric::OverlayCornerRadius)
        .padding(8.0)
        .style(
            Style::new()
                .fill(Color::Surface)
                .stroke(Color::SurfaceStroke),
        )
}
