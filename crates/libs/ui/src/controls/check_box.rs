use super::*;

const CHECK_GLYPH: char = '\u{E73E}';
const MIXED_GLYPH: char = '\u{E73C}';

/// A box that is checked, unchecked, or mixed, with a text label. Created with [`check_box`].
pub struct CheckBox {
    frame: Frame,
    checked: Toggle,
    text: String,
    on_change: Option<Callback<bool>>,
}

/// Creates a check box showing `checked`: a `bool`, or [`Toggle::Indeterminate`] for one that
/// stands for several options of which only some are checked.
pub fn check_box(checked: impl Into<Toggle>, text: impl Into<String>) -> CheckBox {
    CheckBox {
        frame: Frame::default(),
        checked: checked.into(),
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
    /// Sets the handler invoked when the check box is clicked, or activated with Space or Enter,
    /// with whether it should now be checked: `true` if it is unchecked, and `false` if it is
    /// checked or mixed, as in WinUI.
    pub fn on_change(mut self, callback: Callback<bool>) -> Self {
        self.on_change = Some(callback);
        self
    }
}

impl From<CheckBox> for Element {
    fn from(value: CheckBox) -> Self {
        let glyph = match value.checked {
            Toggle::Off => None,
            Toggle::On => Some(CHECK_GLYPH),
            Toggle::Indeterminate => Some(MIXED_GLYPH),
        };
        let indicator = indicator(glyph.is_some(), Metric::CornerRadius)
            .children(glyph.map(|glyph| icon(glyph).size(12.0)));
        let check = value.checked == Toggle::Off;
        let on_click = value
            .on_change
            .map(|callback| Callback::new(move |()| callback.call(check)));
        let stack = labeled(indicator, value.text, on_click)
            .role(Role::CheckBox)
            .toggled(value.checked);
        value.frame.apply(stack)
    }
}
