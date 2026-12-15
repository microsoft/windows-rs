//! Controls built from public stacks, labels, and styles. Nothing here uses crate internals, so
//! controls defined outside the crate can do the same.

use crate::{
    Align, Callback, Color, Drag, DragPhase, Element, Frame, Framed, Length, Roving, Stack, Style,
    VirtualKey, column, icon, label, popup, row, scroll_view,
};
use std::ops::RangeInclusive;

const CHECK_GLYPH: char = '\u{E73E}';
const CHEVRON_DOWN_GLYPH: char = '\u{E70D}';
const CHEVRON_UP_GLYPH: char = '\u{E70E}';
const THUMB: f32 = 20.0;

/// A push button with a text label. Created with [`button`].
pub struct Button {
    frame: Frame,
    text: String,
    on_click: Option<Callback<()>>,
}

/// Creates a button.
pub fn button(text: impl Into<String>) -> Button {
    Button {
        frame: Frame::default(),
        text: text.into(),
        on_click: None,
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
}

impl From<Button> for Element {
    fn from(value: Button) -> Self {
        let stack = raised(row().justify(Align::Center)).child(label(value.text));
        value.frame.apply(pressable(stack, value.on_click))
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
        let button = pressable(button, None);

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
}

/// Creates a check box showing `checked`.
pub fn check_box(checked: bool, text: impl Into<String>) -> CheckBox {
    CheckBox {
        frame: Frame::default(),
        checked,
        text: text.into(),
        on_change: None,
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
        value.frame.apply(labeled(indicator, value.text, on_click))
    }
}

/// One of a set of mutually exclusive options, with a text label. Created with
/// [`radio_button`].
pub struct RadioButton {
    frame: Frame,
    selected: bool,
    text: String,
    on_select: Option<Callback<()>>,
}

/// Creates a radio button showing `selected`.
pub fn radio_button(selected: bool, text: impl Into<String>) -> RadioButton {
    RadioButton {
        frame: Frame::default(),
        selected,
        text: text.into(),
        on_select: None,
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
}

impl From<RadioButton> for Element {
    fn from(value: RadioButton) -> Self {
        let indicator = indicator(value.selected, 10.0);
        let indicator = if value.selected {
            indicator.child(dot(10.0, Color::TextOnAccent, Color::TextOnAccent))
        } else {
            indicator
        };
        let stack = labeled(indicator, value.text, value.on_select).selected(value.selected);
        value.frame.apply(stack)
    }
}

/// A switch that is on or off, with a text label. Created with [`toggle_switch`].
pub struct ToggleSwitch {
    frame: Frame,
    on: bool,
    text: String,
    on_change: Option<Callback<bool>>,
}

/// Creates a toggle switch showing `on`.
pub fn toggle_switch(on: bool, text: impl Into<String>) -> ToggleSwitch {
    ToggleSwitch {
        frame: Frame::default(),
        on,
        text: text.into(),
        on_change: None,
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
        value.frame.apply(labeled(track, value.text, on_click))
    }
}

/// A control for choosing a number in a range by dragging a thumb along a track, or with the
/// arrow, Page Up, Page Down, Home, and End keys. Created with [`slider`].
pub struct Slider {
    frame: Frame,
    value: f64,
    range: RangeInclusive<f64>,
    step: Option<f64>,
    on_change: Option<Callback<f64>>,
}

/// Creates a slider showing `value` within `range`.
///
/// # Panics
///
/// Panics if `value` is NaN or `range` is empty.
pub fn slider(value: f64, range: RangeInclusive<f64>) -> Slider {
    assert!(!value.is_nan() && !range.is_empty());
    Slider {
        frame: Frame::default(),
        value,
        range,
        step: None,
        on_change: None,
    }
}

impl Framed for Slider {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Slider {
    /// Restricts the value to multiples of `step` from the start of the range. The arrow keys
    /// move by one step, or by a hundredth of the range without one.
    ///
    /// # Panics
    ///
    /// Panics if `step` is not positive.
    pub fn step(mut self, step: f64) -> Self {
        assert!(step > 0.0);
        self.step = Some(step);
        self
    }

    /// Sets the handler invoked with the new value when dragging or a key changes it.
    pub fn on_change(mut self, callback: Callback<f64>) -> Self {
        self.on_change = Some(callback);
        self
    }
}

impl From<Slider> for Element {
    fn from(value: Slider) -> Self {
        let (min, max) = (*value.range.start(), *value.range.end());
        let span = max - min;
        let current = value.value;
        let step = value.step;
        let snap = move |to: f64| {
            let to = step.map_or(to, |step| min + ((to - min) / step).round() * step);
            to.clamp(min, max)
        };
        let on_change = value.on_change;
        let set = move |to: f64| {
            let to = snap(to);
            if let Some(callback) = &on_change
                && to != current
            {
                callback.call(to);
            }
        };
        let change = |to: f64| {
            let set = set.clone();
            Callback::new(move |()| set(to))
        };
        let on_drag = Callback::new({
            let set = set.clone();
            move |drag: Drag| {
                if drag.phase != DragPhase::Cancel {
                    let fraction = if drag.width > THUMB {
                        ((drag.x - THUMB / 2.0) / (drag.width - THUMB)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    set(min + f64::from(fraction) * span);
                }
            }
        });
        let small = step.unwrap_or(span / 100.0);
        let large = (span / 10.0).max(small);
        let fraction = if span > 0.0 {
            ((current - min) / span).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let track = |weight: f32, fill: Color, disabled: Color| {
            row()
                .width(Length::Fill(weight))
                .height(Length::Fixed(4.0))
                .corner_radius(2.0)
                .style(Style::new().fill(fill))
                .disabled(Style::new().fill(disabled))
        };
        let thumb = row()
            .width(Length::Fixed(THUMB))
            .height(Length::Fixed(THUMB))
            .corner_radius(THUMB / 2.0)
            .justify(Align::Center)
            .align(Align::Center)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke),
            )
            .child(
                dot(12.0, Color::Accent, Color::AccentDisabled)
                    .hover(Style::new().fill(Color::AccentHover))
                    .pressed(Style::new().fill(Color::AccentPressed)),
            );
        let stack = row()
            .align(Align::Center)
            .min_width(120.0)
            .min_height(32.0)
            .corner_radius(4.0)
            .child(track(fraction, Color::Accent, Color::AccentDisabled))
            .child(thumb)
            .child(track(
                1.0 - fraction,
                Color::ControlStrongStroke,
                Color::ControlStrongStrokeDisabled,
            ))
            .on_drag(on_drag)
            .on_key(VirtualKey::Left, change(current - small))
            .on_key(VirtualKey::Down, change(current - small))
            .on_key(VirtualKey::Right, change(current + small))
            .on_key(VirtualKey::Up, change(current + small))
            .on_key(VirtualKey::PageDown, change(current - large))
            .on_key(VirtualKey::PageUp, change(current + large))
            .on_key(VirtualKey::Home, change(min))
            .on_key(VirtualKey::End, change(max));
        value.frame.apply(stack)
    }
}

/// A bar showing how much of a task is done. Created with [`progress_bar`].
pub struct ProgressBar {
    frame: Frame,
    fraction: f32,
}

/// Creates a progress bar showing `fraction` done, from 0.0 to 1.0.
pub fn progress_bar(fraction: f32) -> ProgressBar {
    ProgressBar {
        frame: Frame::default(),
        fraction,
    }
}

impl Framed for ProgressBar {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<ProgressBar> for Element {
    fn from(value: ProgressBar) -> Self {
        let fraction = if value.fraction.is_nan() {
            0.0
        } else {
            value.fraction.clamp(0.0, 1.0)
        };
        let stack = row()
            .align(Align::Center)
            .min_width(100.0)
            .min_height(4.0)
            .child(
                row()
                    .width(Length::Fill(fraction))
                    .height(Length::Fixed(4.0))
                    .corner_radius(2.0)
                    .style(Style::new().fill(Color::Accent))
                    .disabled(Style::new().fill(Color::AccentDisabled)),
            )
            .child(
                row()
                    .width(Length::Fill(1.0 - fraction))
                    .height(Length::Fixed(1.0))
                    .style(Style::new().fill(Color::ControlStrongStroke))
                    .disabled(Style::new().fill(Color::ControlStrongStrokeDisabled)),
            );
        value.frame.apply(stack)
    }
}

/// A row of tabs, one of them selected. The tabs are a single Tab stop, and the arrow keys move
/// the selection. Created with [`tabs`].
pub struct Tabs {
    frame: Frame,
    items: Vec<String>,
    selected: usize,
    on_select: Option<Callback<usize>>,
}

/// Creates a row of tabs with the tab at `selected` selected.
pub fn tabs<T: Into<String>>(items: impl IntoIterator<Item = T>, selected: usize) -> Tabs {
    Tabs {
        frame: Frame::default(),
        items: items.into_iter().map(Into::into).collect(),
        selected,
        on_select: None,
    }
}

impl Framed for Tabs {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Tabs {
    /// Sets the handler invoked with the index of a tab when it is clicked, activated with Space
    /// or Enter, or reached with the arrow keys.
    pub fn on_select(mut self, callback: Callback<usize>) -> Self {
        self.on_select = Some(callback);
        self
    }
}

impl From<Tabs> for Element {
    fn from(value: Tabs) -> Self {
        let tabs = value.items.into_iter().enumerate().map(|(index, text)| {
            let selected = index == value.selected;
            let on_click = value
                .on_select
                .clone()
                .map(|callback| Callback::new(move |()| callback.call(index)));
            let foreground = if selected {
                Color::Text
            } else {
                Color::TextSecondary
            };
            let underline = row()
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(3.0))
                .corner_radius(1.5);
            let underline = if selected {
                underline.style(Style::new().fill(Color::Accent))
            } else {
                underline
            };
            let tab = column()
                .padding_xy(12.0, 6.0)
                .spacing(3.0)
                .align(Align::Center)
                .corner_radius(4.0)
                .selected(selected)
                .style(Style::new().foreground(foreground))
                .hover(
                    Style::new()
                        .fill(Color::SubtleFillHover)
                        .foreground(Color::Text),
                )
                .pressed(
                    Style::new()
                        .fill(Color::SubtleFillPressed)
                        .foreground(Color::TextSecondary),
                )
                .disabled(Style::new().foreground(Color::TextDisabled))
                .child(label(text))
                .child(underline);
            pressable(tab, on_click)
        });
        let stack = row()
            .spacing(4.0)
            .align(Align::Start)
            .roving(Roving::Select)
            .children(tabs);
        value.frame.apply(stack)
    }
}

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
            .corner_radius(4.0)
            .style(
                Style::new()
                    .fill(Color::ControlFill)
                    .stroke(Color::ControlStroke)
                    .foreground(Color::Text),
            )
            .hover(Style::new().fill(Color::ControlFillHover))
            .pressed(
                Style::new()
                    .fill(Color::ControlFillPressed)
                    .foreground(Color::TextSecondary),
            )
            .disabled(Style::new().foreground(Color::TextDisabled))
            .child(label(value.header).width(Length::Fill(1.0)))
            .child(icon(chevron).size(12.0));
        let stack = column().child(pressable(header, on_click));
        let stack = if expanded {
            stack.child(
                column()
                    .padding(16.0)
                    .corner_radius(4.0)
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
        value.frame.apply(stack)
    }
}

/// Makes `stack` respond to input. Without a handler it still takes focus and shows its states,
/// like a control whose handler has not been set.
fn pressable(stack: Stack, on_click: Option<Callback<()>>) -> Stack {
    stack.on_click(on_click.unwrap_or_else(|| Callback::new(|()| {})))
}

/// A control made of an indicator followed by a text label, responding to input as a whole.
fn labeled(indicator: Stack, text: String, on_click: Option<Callback<()>>) -> Stack {
    let stack = row()
        .spacing(8.0)
        .align(Align::Center)
        .min_height(32.0)
        .corner_radius(4.0)
        .style(Style::new().foreground(Color::Text))
        .disabled(Style::new().foreground(Color::TextDisabled))
        .child(indicator)
        .child(label(text));
    pressable(stack, on_click)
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
