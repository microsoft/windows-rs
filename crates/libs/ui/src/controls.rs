//! Controls built from public stacks, labels, and styles. Nothing here uses crate internals, so
//! controls defined outside the crate can do the same.

use crate::{
    Align, Callback, Color, Element, Frame, Framed, Length, Stack, Style, column, icon, label,
    popup, row, scroll_view,
};

const CHECK_GLYPH: char = '\u{E73E}';
const CHEVRON_DOWN_GLYPH: char = '\u{E70D}';

/// A push button with a text label. Created with [`button`].
pub struct Button {
    frame: Frame,
    text: String,
    on_click: Option<Callback<()>>,
    enabled: bool,
}

/// Creates a button.
pub fn button(text: impl Into<String>) -> Button {
    Button {
        frame: Frame::default(),
        text: text.into(),
        on_click: None,
        enabled: true,
    }
}

impl Framed for Button {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Button {
    /// Sets the handler invoked when the button is clicked, or activated with Space or Enter.
    pub fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self
    }

    /// Sets whether the button responds to input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<Button> for Element {
    fn from(value: Button) -> Self {
        let stack = raised(row().justify(Align::Center)).child(label(value.text));
        value
            .frame
            .apply(pressable(stack, value.on_click, value.enabled))
    }
}

/// A button that shows the selected item of a list and opens the list to change it. Created with
/// [`combo_box`].
pub struct ComboBox {
    frame: Frame,
    items: Vec<String>,
    selected: Option<usize>,
    placeholder: String,
    on_select: Option<Callback<usize>>,
    enabled: bool,
}

/// Creates a combo box showing the item at `selected`.
pub fn combo_box<T: Into<String>>(
    items: impl IntoIterator<Item = T>,
    selected: Option<usize>,
) -> ComboBox {
    ComboBox {
        frame: Frame::default(),
        items: items.into_iter().map(Into::into).collect(),
        selected,
        placeholder: String::new(),
        on_select: None,
        enabled: true,
    }
}

impl Framed for ComboBox {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl ComboBox {
    /// Sets the handler invoked with the index of an item chosen from the list, including the
    /// selected item.
    pub fn on_select(mut self, callback: Callback<usize>) -> Self {
        self.on_select = Some(callback);
        self
    }

    /// Sets the text shown when no item is selected.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Sets whether the combo box responds to input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<ComboBox> for Element {
    fn from(value: ComboBox) -> Self {
        let text = value
            .selected
            .and_then(|index| value.items.get(index).cloned());
        let shown = match text {
            Some(text) => label(text),
            None => label(value.placeholder).color(Color::TextSecondary),
        };
        let button = raised(row().spacing(8.0))
            .min_width(120.0)
            .child(shown.width(Length::Fill(1.0)))
            .child(icon(CHEVRON_DOWN_GLYPH).size(12.0));
        let button = pressable(button, None, value.enabled);

        let items = value.items.into_iter().enumerate().map(|(index, text)| {
            let selected = value.selected == Some(index);
            let item = row()
                .spacing(8.0)
                .padding_xy(0.0, 5.0)
                .align(Align::Center)
                .min_height(32.0)
                .corner_radius(4.0)
                .style(Style::new().foreground(Color::Text))
                .hover(Style::new().fill(Color::SubtleFillHover))
                .pressed(
                    Style::new()
                        .fill(Color::SubtleFillPressed)
                        .foreground(Color::TextSecondary),
                )
                .child(pill(selected))
                .child(label(text));
            let item = if selected {
                item.style(
                    Style::new()
                        .fill(Color::SubtleFillPressed)
                        .foreground(Color::Text),
                )
            } else {
                item
            };
            let on_select = value.on_select.clone();
            item.on_click(Callback::new(move |()| {
                if let Some(callback) = &on_select {
                    callback.call(index);
                }
            }))
        });
        let list = column()
            .width(Length::Fill(1.0))
            .padding(4.0)
            .corner_radius(8.0)
            .style(
                Style::new()
                    .fill(Color::Surface)
                    .stroke(Color::SurfaceStroke),
            )
            .child(scroll_view(column().spacing(2.0).children(items)).height(Length::Fill(1.0)));
        value.frame.apply(popup(button, list))
    }
}

/// The accent mark beside a selected item, or the same space for others.
fn pill(selected: bool) -> Stack {
    let pill = row()
        .width(Length::Fixed(3.0))
        .height(Length::Fixed(16.0))
        .corner_radius(1.5);
    if selected {
        pill.style(Style::new().fill(Color::Accent))
    } else {
        pill
    }
}

/// Padding, size, and colors shared by buttons.
fn raised(stack: Stack) -> Stack {
    stack
        .padding_xy(11.0, 5.0)
        .align(Align::Center)
        .min_width(64.0)
        .min_height(32.0)
        .corner_radius(4.0)
        .style(
            Style::new()
                .fill(Color::ControlFill)
                .stroke(Color::ControlStroke)
                .bottom_stroke(Color::ControlStrokeBottom)
                .foreground(Color::Text),
        )
        .hover(Style::new().fill(Color::ControlFillHover))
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

/// A box that is checked or unchecked, with a text label. Created with [`check_box`].
pub struct CheckBox {
    frame: Frame,
    checked: bool,
    text: String,
    on_change: Option<Callback<bool>>,
    enabled: bool,
}

/// Creates a check box showing `checked`.
pub fn check_box(checked: bool, text: impl Into<String>) -> CheckBox {
    CheckBox {
        frame: Frame::default(),
        checked,
        text: text.into(),
        on_change: None,
        enabled: true,
    }
}

impl Framed for CheckBox {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl CheckBox {
    /// Sets the handler invoked with the opposite of the declared state when the check box is
    /// clicked, or activated with Space or Enter.
    pub fn on_change(mut self, callback: Callback<bool>) -> Self {
        self.on_change = Some(callback);
        self
    }

    /// Sets whether the check box responds to input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<CheckBox> for Element {
    fn from(value: CheckBox) -> Self {
        let indicator = indicator(value.checked, 4.0);
        let indicator = if value.checked {
            indicator.child(icon(CHECK_GLYPH).size(12.0))
        } else {
            indicator
        };
        let checked = value.checked;
        let on_click = value
            .on_change
            .map(|callback| Callback::new(move |()| callback.call(!checked)));
        value
            .frame
            .apply(labeled(indicator, value.text, on_click, value.enabled))
    }
}

/// One of a set of mutually exclusive options, with a text label. Created with
/// [`radio_button`].
pub struct RadioButton {
    frame: Frame,
    selected: bool,
    text: String,
    on_select: Option<Callback<()>>,
    enabled: bool,
}

/// Creates a radio button showing `selected`.
pub fn radio_button(selected: bool, text: impl Into<String>) -> RadioButton {
    RadioButton {
        frame: Frame::default(),
        selected,
        text: text.into(),
        on_select: None,
        enabled: true,
    }
}

impl Framed for RadioButton {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl RadioButton {
    /// Sets the handler invoked when the radio button is clicked, or activated with Space or
    /// Enter, including when it is already selected.
    pub fn on_select(mut self, callback: Callback<()>) -> Self {
        self.on_select = Some(callback);
        self
    }

    /// Sets whether the radio button responds to input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<RadioButton> for Element {
    fn from(value: RadioButton) -> Self {
        let indicator = indicator(value.selected, 10.0);
        let indicator = if value.selected {
            indicator.child(dot(10.0, Color::TextOnAccent, Color::TextOnAccent))
        } else {
            indicator
        };
        value.frame.apply(labeled(
            indicator,
            value.text,
            value.on_select,
            value.enabled,
        ))
    }
}

/// A switch that is on or off, with a text label. Created with [`toggle_switch`].
pub struct ToggleSwitch {
    frame: Frame,
    on: bool,
    text: String,
    on_change: Option<Callback<bool>>,
    enabled: bool,
}

/// Creates a toggle switch showing `on`.
pub fn toggle_switch(on: bool, text: impl Into<String>) -> ToggleSwitch {
    ToggleSwitch {
        frame: Frame::default(),
        on,
        text: text.into(),
        on_change: None,
        enabled: true,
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

    /// Sets whether the switch responds to input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<ToggleSwitch> for Element {
    fn from(value: ToggleSwitch) -> Self {
        let on = value.on;
        let (track, knob) = if on {
            (
                accent(row()),
                dot(12.0, Color::TextOnAccent, Color::TextOnAccent),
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
        value
            .frame
            .apply(labeled(track, value.text, on_click, value.enabled))
    }
}

/// Makes `stack` respond to input. Without a handler it still takes focus and shows its states,
/// like a control whose handler has not been set.
fn pressable(stack: Stack, on_click: Option<Callback<()>>, enabled: bool) -> Stack {
    stack
        .on_click(on_click.unwrap_or_else(|| Callback::new(|()| {})))
        .enabled(enabled)
}

/// A control made of an indicator followed by a text label, responding to input as a whole.
fn labeled(indicator: Stack, text: String, on_click: Option<Callback<()>>, enabled: bool) -> Stack {
    let stack = row()
        .spacing(8.0)
        .align(Align::Center)
        .min_height(32.0)
        .corner_radius(4.0)
        .style(Style::new().foreground(Color::Text))
        .disabled(Style::new().foreground(Color::TextDisabled))
        .child(indicator)
        .child(label(text));
    pressable(stack, on_click, enabled)
}

/// The square or round box of a check box or radio button.
fn indicator(checked: bool, corner_radius: f32) -> Stack {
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

/// Accent colors for the indicator of a checked control.
fn accent(stack: Stack) -> Stack {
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
                .stroke(Color::AccentDisabled),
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
