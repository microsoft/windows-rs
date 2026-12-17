//! A toggle split button, as in WinUI: a primary part that toggles and a chevron part that opens
//! a menu of related choices, sharing one outline. Assistive technology sees a group holding a
//! toggle button and a menu button.

use crate::style::*;
use windows_ui::*;

pub struct ToggleSplitButton {
    frame: Frame,
    text: String,
    glyph: char,
    checked: bool,
    on_toggle: Option<Callback<()>>,
    items: Vec<MenuItem>,
}

pub fn toggle_split_button(
    glyph: char,
    text: impl Into<String>,
    checked: bool,
    items: impl IntoIterator<Item = MenuItem>,
) -> ToggleSplitButton {
    ToggleSplitButton {
        frame: Frame::default(),
        text: text.into(),
        glyph,
        checked,
        on_toggle: None,
        items: items.into_iter().collect(),
    }
}

impl ToggleSplitButton {
    pub fn on_toggle(mut self, callback: Callback<()>) -> Self {
        self.on_toggle = Some(callback);
        self
    }
}

impl Framed for ToggleSplitButton {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<ToggleSplitButton> for Element {
    fn from(value: ToggleSplitButton) -> Self {
        let (hover, pressed) = if value.checked {
            (Color::AccentHover, Color::AccentPressed)
        } else {
            (Color::ControlFillHover, Color::ControlFillPressed)
        };
        // Each part shows its own hover and press inside the shared outline.
        let part = |stack: Stack| {
            stack
                .align(Align::Center)
                .corner_radius(Metric::CornerRadius)
                .hover(Style::new().fill(hover))
                .pressed(Style::new().fill(pressed))
        };
        let primary = part(
            row()
                .spacing(8.0)
                .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY),
        )
        .role(Role::Switch(value.checked))
        .name(value.text.clone())
        .on_click(value.on_toggle.unwrap_or_else(|| Callback::new(|()| {})))
        .child(icon(value.glyph).size(14.0))
        .child(label(value.text.clone()));
        let chevron = part(row().padding_xy(8.0, 5.0))
            .on_click(Callback::new(|()| {}))
            .name("More options")
            .child(icon('\u{E70D}').size(10.0));
        let divider = row()
            .width(Length::Fixed(1.0))
            .height(Length::Fixed(16.0))
            .style(Style::new().fill(if value.checked {
                Color::AccentPressed
            } else {
                Color::ControlStroke
            }));
        let outline = raised(row())
            .padding_xy(0.0, 0.0)
            .min_height(Metric::ControlHeight);
        let outline = if value.checked {
            outline.style(
                Style::new()
                    .fill(Color::Accent)
                    .stroke(Color::Accent)
                    .foreground(Color::TextOnAccent),
            )
        } else {
            outline
        };
        let stack = outline
            .role(Role::Group)
            .name(value.text)
            .child(primary)
            .child(divider)
            .child(menu(chevron, value.items));
        value.frame.apply(stack)
    }
}
