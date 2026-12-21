use super::*;

/// Creates a single-line text field displaying `value`: a [`text_input`] styled by
/// [`text_control`], at least the theme's control height. As with WinUI's `MinHeight`, the minimum
/// holds against a smaller fixed height; set `min_height(0.0)` to make it shorter.
pub fn text_field(value: impl Into<Rope>) -> TextField {
    text_control(text_input(value)).min_height(Metric::ControlHeight)
}

/// Creates a multi-line text field displaying `value`: a [`multiline`](TextField::multiline)
/// [`text_input`] styled by [`text_control`].
pub fn text_area(value: impl Into<Rope>) -> TextField {
    text_control(text_input(value).multiline())
}

/// The fill, outline, underline, corners, and padding of WinUI's text controls: the underline
/// turns to the accent color with focus, and the fill follows hover and focus. Builders called
/// afterwards override what it sets.
pub fn text_control(field: TextField) -> TextField {
    field
        .padding_xy(Metric::FieldPaddingX, Metric::FieldPaddingY)
        .corner_radius(Metric::CornerRadius)
        .style(
            Style::new()
                .fill(Color::FieldFill)
                .stroke(Color::ControlStroke)
                .bottom_stroke(Color::ControlStrongStroke),
        )
        .hover(Style::new().fill(Color::FieldFillHover))
        .focused(
            Style::new()
                .fill(Color::FieldFillFocused)
                .bottom_stroke(Color::Accent),
        )
        .disabled(
            Style::new()
                .fill(Color::ControlFillDisabled)
                .bottom_stroke(Color::ControlStrongStrokeDisabled),
        )
}
