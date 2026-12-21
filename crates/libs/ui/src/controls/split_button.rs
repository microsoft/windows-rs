use super::*;

/// A button with a primary part that runs an action and a chevron part that opens a menu of
/// related choices, sharing one outline. Created with [`split_button`].
///
/// As in WinUI, it is one Tab stop: Space and Enter run the primary action, and F4 and Alt+Down
/// open the menu. Assistive technology sees one [split button](Role::SplitButton), named by the
/// text, that is invoked for the primary action and expanded for the menu.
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
        let primary = primary(value.icon, &value.text);
        let split = split(primary, value.on_click, value.text, false, value.items);
        value.frame.apply(split)
    }
}

/// A split button whose primary part is on or off, as in WinUI. Created with
/// [`toggle_split_button`].
///
/// It has the keys of a [`SplitButton`], and assistive technology sees a split button that is
/// toggled rather than invoked.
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
        let primary = primary(value.icon, &value.text);
        let split = split(primary, on_click, value.text, checked, value.items).toggled(checked);
        value.frame.apply(split)
    }
}

/// A part of a split button, showing its own hover and press inside the shared outline. Only the
/// outline takes focus.
fn part(stack: Stack, on_click: Option<Callback<()>>, checked: bool) -> Stack {
    let (hover, pressed) = if checked {
        (Color::AccentHover, Color::AccentPressed)
    } else {
        (Color::ControlFillHover, Color::ControlFillPressed)
    };
    let stack = stack
        .align(Align::Center)
        .corner_radius(Metric::CornerRadius)
        .hover(Style::new().fill(hover))
        .pressed(Style::new().fill(pressed));
    pressable(stack, on_click).focusable(false)
}

fn primary(icon_glyph: Option<char>, text: &str) -> Stack {
    row()
        .spacing(8.0)
        .padding_xy(Metric::ControlPaddingX, Metric::ControlPaddingY)
        .children(icon_glyph.map(|glyph| icon(glyph).size(14.0)))
        .child(label(text.to_string()))
}

/// The outline is the element that takes focus and runs `on_click` for Space and Enter, with
/// the primary part for the pointer, and the menu is its third child, opened by the chevron.
fn split(
    primary: Stack,
    on_click: Option<Callback<()>>,
    text: String,
    checked: bool,
    items: Vec<MenuItem>,
) -> Stack {
    let primary = part(primary, on_click.clone(), checked);
    let chevron =
        part(row().padding_xy(8.0, 5.0), None, checked).child(icon(CHEVRON_DOWN_GLYPH).size(10.0));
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
        .min_height(Metric::ControlHeight)
        .hover(Style::new())
        .pressed(Style::new());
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
    pressable(outline, on_click)
        .role(Role::SplitButton)
        .name(text)
        .child(primary)
        .child(divider)
        .child(menu(chevron, items))
        .on_key_default(|press| {
            let opens = drop_down_key(press.event()) == Some(true);
            if opens && press.has_focus() && press.is_child_open(2) == Some(false) {
                press.set_child_open(2, true);
                return true;
            }
            false
        })
}
