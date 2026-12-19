use windows_ui::*;

const CHECK_GLYPH: char = '\u{E73E}';
const INDETERMINATE_GLYPH: char = '\u{E73C}';

/// A check box for a group of options, as WinUI's three-state `CheckBox`: checked when every
/// option is, unchecked when none is, and indeterminate otherwise. Clicking it checks every
/// option unless all are checked already.
pub fn select_all(options: &[bool], text: &str, on_change: Callback<bool>) -> Stack {
    let state = if options.iter().all(|&on| on) {
        Toggle::On
    } else if options.iter().any(|&on| on) {
        Toggle::Indeterminate
    } else {
        Toggle::Off
    };
    let indicator = row()
        .width(Length::Fixed(20.0))
        .height(Length::Fixed(20.0))
        .corner_radius(Metric::CornerRadius)
        .justify(Align::Center)
        .align(Align::Center);
    let indicator = match state {
        Toggle::Off => indicator
            .style(
                Style::new()
                    .fill(Color::ControlAltFill)
                    .stroke(Color::ControlStrongStroke),
            )
            .hover(Style::new().fill(Color::ControlAltFillHover)),
        _ => indicator
            .style(
                Style::new()
                    .fill(Color::Accent)
                    .stroke(Color::Accent)
                    .foreground(Color::TextOnAccent),
            )
            .hover(
                Style::new()
                    .fill(Color::AccentHover)
                    .stroke(Color::AccentHover),
            )
            .child(
                icon(if state == Toggle::On {
                    CHECK_GLYPH
                } else {
                    INDETERMINATE_GLYPH
                })
                .size(12.0),
            ),
    };
    let all = state == Toggle::On;
    row()
        .spacing(8.0)
        .align(Align::Center)
        .min_height(Metric::ControlHeight)
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().foreground(Color::Text))
        .hover(Style::new().foreground(Color::TextHover))
        .on_click(Callback::new(move |()| on_change.call(!all)))
        .role(Role::CheckBox)
        .toggled(state)
        .child(indicator)
        .child(label(text))
}
