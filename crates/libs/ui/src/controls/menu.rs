use super::*;

const CHECK_GLYPH: char = '\u{E73E}';
const CHEVRON_GLYPH: char = '\u{E76C}';

/// A command in a [`menu`] or [`context_menu`]. Created with [`menu_item`] or
/// [`menu_separator`].
pub struct MenuItem {
    frame: Frame,
    text: String,
    icon: Option<char>,
    shortcut: String,
    checked: Option<bool>,
    on_click: Option<Callback<()>>,
    submenu: Option<Vec<Self>>,
    separator: bool,
}

/// Creates a menu item showing `text`.
pub fn menu_item(text: impl Into<String>) -> MenuItem {
    MenuItem {
        frame: Frame::default(),
        text: text.into(),
        icon: None,
        shortcut: String::new(),
        checked: None,
        on_click: None,
        submenu: None,
        separator: false,
    }
}

/// Creates a line between groups of menu items.
pub fn menu_separator() -> MenuItem {
    MenuItem {
        separator: true,
        ..menu_item(String::new())
    }
}

impl Framed for MenuItem {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl MenuItem {
    /// Sets the handler invoked when the item is chosen. Choosing an item closes the menu.
    pub fn on_click(mut self, callback: Callback<()>) -> Self {
        self.on_click = Some(callback);
        self
    }

    /// Shows the text of the item's keyboard shortcut, such as "Ctrl+C", after its text. This
    /// only shows it: bind the shortcut with [`Framed::on_key`] on an element outside the menu,
    /// since the menu's content exists only while it is open.
    pub fn shortcut(mut self, text: impl Into<String>) -> Self {
        self.shortcut = text.into();
        self
    }

    /// Shows an icon font glyph before the item's text.
    pub fn icon(mut self, glyph: char) -> Self {
        self.icon = Some(glyph);
        self
    }

    /// Makes the item checkable, showing a check mark before its text while `checked`.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Makes the item open a submenu of `items` beside it, shown with a chevron after its text.
    /// Invoking the item or pressing Right opens the submenu; Left or Escape closes it, and
    /// choosing one of its items closes every menu. The submenu is placed by
    /// [`Popup::beside`].
    pub fn submenu(mut self, items: impl IntoIterator<Item = Self>) -> Self {
        self.submenu = Some(items.into_iter().collect());
        self
    }
}

/// Creates a button-like `anchor` that opens a menu of `items` below it when invoked.
pub fn menu(anchor: impl Into<Element>, items: impl IntoIterator<Item = MenuItem>) -> Popup {
    let items: Vec<MenuItem> = items.into_iter().collect();
    popup_with(anchor, move || content(items))
}

/// Opens a menu of `items` on a context request within `target`: a secondary click, Shift+F10,
/// or the Menu key. The menu is placed at the pointer, or at the focused element for a key.
pub fn context_menu(
    target: impl Into<Element>,
    items: impl IntoIterator<Item = MenuItem>,
) -> Popup {
    let items: Vec<MenuItem> = items.into_iter().collect();
    popup_with(target, move || content(items)).context()
}

/// A row of menus, each opened from its title, as at the top of a window. Created with
/// [`menu_bar`].
///
/// The titles are one Tab stop: Left and Right move between them and Down, Enter, or Space opens
/// a menu. While a menu is open, Left and Right open the previous or next menu, after any submenu
/// has handled them, and so does moving the pointer over another title. See [`Roving::Menus`].
pub struct MenuBar {
    frame: Frame,
    menus: Vec<(String, Vec<MenuItem>)>,
}

/// Creates an empty menu bar.
pub fn menu_bar() -> MenuBar {
    MenuBar {
        frame: Frame::default(),
        menus: Vec::new(),
    }
}

impl Framed for MenuBar {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl MenuBar {
    /// Adds a menu of `items` opened from a title showing `title`.
    pub fn menu(
        mut self,
        title: impl Into<String>,
        items: impl IntoIterator<Item = MenuItem>,
    ) -> Self {
        self.menus.push((title.into(), items.into_iter().collect()));
        self
    }
}

impl From<MenuBar> for Element {
    fn from(value: MenuBar) -> Self {
        let menus = value.menus.into_iter().map(|(title, items)| {
            let anchor = row()
                .padding_xy(12.0, 0.0)
                .align(Align::Center)
                .min_height(Metric::ControlHeight)
                .corner_radius(Metric::CornerRadius)
                .style(Style::new().foreground(Color::Text))
                .hover(Style::new().fill(Color::SubtleFillHover))
                .pressed(
                    Style::new()
                        .fill(Color::SubtleFillPressed)
                        .foreground(Color::TextSecondary),
                )
                .disabled(Style::new().foreground(Color::TextDisabled))
                .child(label(title.clone()));
            let anchor = pressable(anchor, None)
                .role(Role::MenuItem(None))
                .name(title);
            Self::from(popup_with(anchor, move || content(items)))
        });
        let bar = row()
            .padding(4.0)
            .spacing(4.0)
            .roving(Roving::Menus)
            .role(Role::MenuBar)
            .children(menus);
        value.frame.apply(bar)
    }
}

/// The open menu.
fn content(items: Vec<MenuItem>) -> Element {
    // Items line up their text when any of them shows an icon or check mark.
    let indent = items
        .iter()
        .any(|item| item.icon.is_some() || item.checked.is_some());
    let items = items.into_iter().map(|item| entry(item, indent));
    column()
        .min_width(120.0)
        .corner_radius(Metric::OverlayCornerRadius)
        .style(
            Style::new()
                .fill(Color::Surface)
                .stroke(Color::SurfaceStroke),
        )
        .role(Role::Menu)
        // The padding is inside the scroll view, so it does not clip the items' focus rings.
        .child(
            scroll_view(column().padding(4.0).spacing(2.0).children(items))
                .height(Length::Fill(1.0)),
        )
        .into()
}

fn entry(mut item: MenuItem, indent: bool) -> Element {
    if item.separator {
        let line = row()
            .width(Length::Fill(1.0))
            .height(Length::Fixed(1.0))
            .style(Style::new().fill(Color::SurfaceStroke));
        let separator = column()
            .width(Length::Fill(1.0))
            .padding_xy(0.0, 1.0)
            .role(Role::Separator)
            .child(line);
        return item.frame.apply(separator);
    }
    let mut stack = row()
        .width(Length::Fill(1.0))
        .spacing(12.0)
        .padding_xy(Metric::ControlPaddingX, 0.0)
        .align(Align::Center)
        .min_height(Metric::ControlHeight)
        .corner_radius(Metric::CornerRadius)
        .style(Style::new().foreground(Color::Text))
        .hover(Style::new().fill(Color::SubtleFillHover))
        .pressed(
            Style::new()
                .fill(Color::SubtleFillPressed)
                .foreground(Color::TextSecondary),
        )
        .disabled(Style::new().foreground(Color::TextDisabled));
    if indent {
        let glyph = match item.checked {
            Some(true) => Some(CHECK_GLYPH),
            Some(false) => None,
            None => item.icon,
        };
        let slot = row()
            .width(Length::Fixed(16.0))
            .justify(Align::Center)
            .align(Align::Center);
        stack = stack.child(match glyph {
            Some(glyph) => slot.child(icon(glyph).size(16.0)),
            None => slot,
        });
    }
    stack = stack.child(label(item.text.clone()).width(Length::Fill(1.0)));
    if !item.shortcut.is_empty() {
        stack = stack.child(label(item.shortcut).color(Color::TextSecondary));
    }
    if item.submenu.is_some() {
        stack = stack.child(icon(CHEVRON_GLYPH).size(12.0).color(Color::TextSecondary));
    }
    let stack = pressable(stack, item.on_click)
        .role(Role::MenuItem(item.checked))
        // Named by its text alone, not its shortcut.
        .name(item.text);
    // A submenu's popup is the menu's child, so it takes the item's key and keeps its open state
    // with it.
    let key = item.submenu.as_ref().and_then(|_| item.frame.take_key());
    let stack = item.frame.apply(stack);
    let Some(items) = item.submenu else {
        return stack;
    };
    let popup = popup_with(stack, move || content(items)).beside();
    match key {
        Some(key) => popup.key(key).into(),
        None => popup.into(),
    }
}
