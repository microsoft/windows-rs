use super::*;

/// A button with a primary part that runs an action and a chevron part that opens a menu of
/// related choices, sharing one outline. Created with [`split_button`].
///
/// Assistive technology sees a group, named by the text, holding a button and a menu button
/// named "More options". WinUI exposes one split button element instead, a button with the
/// ExpandCollapse pattern that F4 or Alt+Down opens; UI Automation has no split button control
/// type, and the two parts give screen readers the same actions. Alt+Down does not open the menu.
pub struct SplitButton {
    frame: Frame,
    text: String,
    icon: Option<char>,
    on_click: Option<Callback<()>>,
    items: Vec<MenuItem>,
}

/// Creates a split button whose chevron opens a menu of `items`.
pub fn split_button(
    text: impl Into<String>,
    items: impl IntoIterator<Item = MenuItem>,
) -> SplitButton {
    SplitButton {
        frame: Frame::default(),
        text: text.into(),
        icon: None,
        on_click: None,
        items: items.into_iter().collect(),
    }
}

impl SplitButton {
    /// Sets the handler invoked when the primary part is clicked, or activated with Space or
    /// Enter.
    pub fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self
    }

    /// Shows an icon from the theme's icon font before the text.
    pub fn icon(mut self, glyph: char) -> Self {
        self.icon = Some(glyph);
        self
    }
}

impl Framed for SplitButton {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<SplitButton> for Element {
    fn from(value: SplitButton) -> Self {
        let primary = pressable(primary(value.icon, &value.text, false), value.on_click);
        value
            .frame
            .apply(split(primary, value.text, false, value.items))
    }
}

/// A split button whose primary part is on or off, as in WinUI. Created with
/// [`toggle_split_button`].
///
/// Assistive technology sees a group, named by the text, holding a toggle button and a menu
/// button named "More options".
pub struct ToggleSplitButton {
    frame: Frame,
    text: String,
    icon: Option<char>,
    checked: bool,
    on_change: Option<Callback<bool>>,
    items: Vec<MenuItem>,
}

/// Creates a toggle split button, on when `checked`, whose chevron opens a menu of `items`.
pub fn toggle_split_button(
    checked: bool,
    text: impl Into<String>,
    items: impl IntoIterator<Item = MenuItem>,
) -> ToggleSplitButton {
    ToggleSplitButton {
        frame: Frame::default(),
        text: text.into(),
        icon: None,
        checked,
        on_change: None,
        items: items.into_iter().collect(),
    }
}

impl ToggleSplitButton {
    /// Sets the handler invoked with the opposite of the declared state when the primary part
    /// is clicked, or activated with Space or Enter.
    pub fn on_change(mut self, callback: Callback<bool>) -> Self {
        self.on_change = Some(callback);
        self
    }

    /// Shows an icon from the theme's icon font before the text.
    pub fn icon(mut self, glyph: char) -> Self {
        self.icon = Some(glyph);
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
        let checked = value.checked;
        let on_click = value
            .on_change
            .map(|callback| Callback::new(move |()| callback.call(!checked)));
        let primary = pressable(primary(value.icon, &value.text, checked), on_click)
            .role(Role::Switch)
            .toggled(checked);
        value
            .frame
            .apply(split(primary, value.text, checked, value.items))
    }
}

/// A part of a split button, showing its own hover and press inside the shared outline.
fn part(stack: Stack, checked: bool) -> Stack {
    let (hover, pressed) = if checked {
        (Color::AccentHover, Color::AccentPressed)
    } else {
        (Color::ControlFillHover, Color::ControlFillPressed)
    };
    stack
        .align(Align::Center)
        .corner_radius(Metric::CornerRadius)
        .hover(Style::new().fill(hover))
        .pressed(Style::new().fill(pressed))
}

fn primary(icon_glyph: Option<char>, text: &str, checked: bool) -> Stack {
    let stack = part(
        row()
            .spacing(8.0)
            .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY),
        checked,
    );
    stack
        .children(icon_glyph.map(|glyph| icon(glyph).size(14.0)))
        .child(label(text.to_string()))
}

fn split(primary: Stack, text: String, checked: bool, items: Vec<MenuItem>) -> Stack {
    let chevron = pressable(part(row().padding_xy(8.0, 5.0), checked), None)
        .name("More options")
        .child(icon(CHEVRON_DOWN_GLYPH).size(10.0));
    let divider = row()
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(16.0))
        .style(Style::new().fill(if checked {
            Color::AccentPressed
        } else {
            Color::ControlStroke
        }));
    let outline = raised(row())
        .padding_xy(0.0, 0.0)
        .min_height(Metric::ControlHeight);
    let outline = if checked {
        outline.style(
            Style::new()
                .fill(Color::Accent)
                .stroke(Color::Accent)
                .foreground(Color::TextOnAccent),
        )
    } else {
        outline
    };
    outline
        .role(Role::Group)
        .name(text)
        .child(primary)
        .child(divider)
        .child(menu(chevron, items))
}
