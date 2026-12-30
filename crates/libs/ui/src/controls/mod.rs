//! Controls built from public stacks, labels, and styles. Nothing here uses crate internals, so
//! controls defined outside the crate can do the same.

use crate::{
    Align, Arrange, Builder, Callback, Color, Component, Cursor, Drag, DragPhase, Draw, Element,
    Frame, Framed, KeyPress, KeyTipPlacement, Layout, Length, List, Measure, Metric, Panel,
    PointerMove, Politeness, Popup, RangeValue, Rect, Role, Rope, Rounding, Routed, Roving, Stack,
    Style, TextField, Toggle, Vector2, ViewContext, VirtualKey, column, drawing, icon, label,
    modal, panel, popup_with, row, scroll_view, span, text_input,
};

mod button;
mod check_box;
mod combo_box;
mod dialog;
mod expander;
mod grid;
mod info_bar;
mod menu;
mod progress_bar;
mod radio_button;
mod responsive;
mod slider;
mod split_button;
mod table;
mod tabs;
mod text_field;
mod toggle_switch;
mod tooltip;
mod wrap_panel;

pub use button::*;
pub use check_box::*;
pub use combo_box::*;
pub use dialog::*;
pub use expander::*;
pub use grid::*;
pub use info_bar::*;
pub use menu::*;
pub use progress_bar::*;
pub use radio_button::*;
pub use responsive::*;
pub use slider::*;
pub use split_button::*;
pub use table::*;
pub use tabs::*;
pub use text_field::*;
pub use toggle_switch::*;
pub use tooltip::*;
pub use wrap_panel::*;

const CHEVRON_DOWN_GLYPH: char = '\u{E70D}';
const CHEVRON_UP_GLYPH: char = '\u{E70E}';
const CHEVRON_RIGHT_GLYPH: char = '\u{E76C}';

/// The padding, size, and colors of a standard button. Recipes such as this one set a stack's
/// state styles and corners from theme roles, so controls built from them follow the app's
/// theme; builders called afterwards override what they set.
///
/// Recipes are functions rather than `Stack` methods so that controls outside the crate can
/// define their own the same way, and the stock controls use them rather than inline copies.
pub fn raised(stack: Stack) -> Stack {
    stack
        .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY)
        .align(Align::Center)
        .min_width(64.0)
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
                .stroke(Color::ControlStrokeDisabled)
                .bottom_stroke(Color::Rgba(0, 0, 0, 0))
                .foreground(Color::TextDisabled),
        )
}

/// Transparent until hovered or pressed, such as a menu item or a spin button.
pub fn subtle(stack: Stack) -> Stack {
    stack
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().foreground(Color::Text))
        .hover(Style::new().fill(Color::SubtleFillHover))
        .pressed(
            Style::new()
                .fill(Color::SubtleFillPressed)
                .foreground(Color::TextSecondary),
        )
        .disabled(Style::new().foreground(Color::TextDisabled))
}

/// The background, outline, corners, and text color of a popup, menu, or dialog.
pub fn surface(stack: Stack) -> Stack {
    stack.corner_radius(Metric::OverlayCornerRadius).style(
        Style::new()
            .fill(Color::Surface)
            .stroke(Color::SurfaceStroke)
            .foreground(Color::Text),
    )
}

/// A square, [`subtle`] button showing only an icon, such as one that closes or clears. `name` is
/// its tooltip and what assistive technology reads.
///
/// ```no_run
/// # use windows_ui::*;
/// # fn clear(on_clear: Callback<()>) -> Stack {
/// icon_button(icon('\u{E711}').size(12.0), "Clear").on_click(on_clear)
/// # }
/// ```
pub fn icon_button(icon: impl Into<Element>, name: impl Into<String>) -> Stack {
    let name = name.into();
    let stack = subtle(row())
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .align(Align::Center)
        .justify(Align::Center)
        .role(Role::Button)
        .name(name.clone())
        .tooltip(name)
        .child(icon);
    pressable(stack, None)
}

/// Makes `stack` respond to input. Without a handler it still takes focus and shows its states,
/// like a control whose handler has not been set.
fn pressable(stack: Stack, on_click: Option<Callback<()>>) -> Stack {
    stack.on_click(on_click.unwrap_or_else(|| Callback::new(|()| {})))
}

/// Whether a key opens or closes the list of a combo box or the menu of a split button, as in
/// WinUI: F4 and Alt+Down open it and Alt+Up closes it. A button that opens a menu, as WinUI's
/// `DropDownButton`, opens with Space or Enter instead.
fn drop_down_key(press: &KeyPress) -> Option<bool> {
    match (press.key, press.shift, press.ctrl, press.alt) {
        (VirtualKey::Function(4), false, false, false) | (VirtualKey::Down, false, false, true) => {
            Some(true)
        }
        (VirtualKey::Up, false, false, true) => Some(false),
        _ => None,
    }
}

/// A control made of an indicator followed by a text label, responding to input as a whole.
fn labeled(indicator: Stack, text: String, on_click: Option<Callback<()>>) -> Stack {
    let stack = row()
        .spacing(8.0)
        .align(Align::Center)
        .min_height(Metric::ControlHeight)
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().foreground(Color::Text))
        .hover(Style::new().foreground(Color::TextHover))
        .disabled(Style::new().foreground(Color::TextDisabled))
        .child(indicator)
        .child(label(text));
    pressable(stack, on_click)
}

/// The square or round box of a check box or radio button.
fn indicator(checked: bool, corner_radius: impl Into<Metric>) -> Stack {
    let stack = if checked {
        accent(row())
    } else {
        recessed(row())
    };
    stack
        .width(Length::Fixed(20.0))
        .height(Length::Fixed(20.0))
        .corner_radius(corner_radius)
        .justify(Align::Center)
        .align(Align::Center)
}

/// The accent colors of a control that is on or most important, such as a checked box, over the
/// colors of a recipe such as [`raised`].
pub fn accent(stack: Stack) -> Stack {
    stack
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
        .pressed(
            Style::new()
                .fill(Color::AccentPressed)
                .stroke(Color::AccentPressed),
        )
        .disabled(
            Style::new()
                .fill(Color::AccentDisabled)
                .stroke(Color::Rgba(0, 0, 0, 0))
                .foreground(Color::TextOnAccentDisabled),
        )
}

/// Recessed colors for the indicator of an unchecked control.
fn recessed(stack: Stack) -> Stack {
    stack
        .style(
            Style::new()
                .fill(Color::ControlAltFill)
                .stroke(Color::ControlStrongStroke),
        )
        .hover(Style::new().fill(Color::ControlAltFillHover))
        .pressed(Style::new().fill(Color::ControlAltFillPressed))
        .disabled(Style::new().stroke(Color::ControlStrongStrokeDisabled))
}

/// A filled circle, using `disabled` for its color while the control is disabled.
fn dot(size: f32, color: Color, disabled: Color) -> Stack {
    row()
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .corner_radius(size / 2.0)
        .style(Style::new().fill(color))
        .disabled(Style::new().fill(disabled))
}
