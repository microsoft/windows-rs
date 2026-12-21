use super::*;

/// The tooltip the window shows for an element declared with [`Framed::tooltip`], placed below
/// it after the pointer rests on it.
pub fn tooltip(text: impl Into<String>) -> Element {
    surface(row())
        .padding_xy(8.0, 5.0)
        .corner_radius(Metric::CornerRadius)
        .elevation(16.0)
        .child(label(text).wrap())
        .into()
}

/// The tip the window shows for an access key while access keys are shown, placed beside its
/// element as [`Framed::key_tip`] declares.
pub fn key_tip(key: char) -> Element {
    surface(row())
        .padding_xy(5.0, 2.0)
        .min_width(20.0)
        .justify(Align::Center)
        .align(Align::Center)
        .corner_radius(Metric::CornerRadius)
        .child(label(key.to_string()).size(Metric::CaptionFontSize))
        .into()
}
