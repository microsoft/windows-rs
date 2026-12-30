use windows_ui::*;

/// A rounded toggle: a raised button, in the accent colors with a check mark while selected.
/// Assistive technology reads it as a check box, so it can tell whether it is selected.
pub fn chip(selected: bool, text: &str) -> Stack {
    let chip = raised(row())
        .min_width(0.0)
        .padding_xy(12.0, 6.0)
        .spacing(6.0)
        .align(Align::Center)
        .corner_radius(16.0)
        .role(Role::CheckBox)
        .toggled(selected);
    let chip = if selected {
        accent(chip).child(icon('\u{E73E}').size(12.0))
    } else {
        chip
    };
    chip.child(label(text))
}
