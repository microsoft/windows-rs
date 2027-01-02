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

/// Creates a menu item showing `text`. Assistive technology names the item by its text alone,
/// not its shortcut.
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

impl From<&str> for MenuItem {
    fn from(text: &str) -> Self {
        menu_item(text)
    }
}

impl From<String> for MenuItem {
    fn from(text: String) -> Self {
        menu_item(text)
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
    /// [`Popup::beside`]. Submenus do not open on hover.
    pub fn submenu(mut self, items: impl IntoIterator<Item = Self>) -> Self {
        self.submenu = Some(items.into_iter().collect());
        self
    }
}

/// Opens a menu below `anchor` when the user invokes it.
///
/// ```
/// # use windows_ui::*;
/// # #[derive(Clone)]
/// # enum Message { Rename, Delete }
/// # fn actions<C: Component<Message = Message>>(cx: &ViewContext<C>) {
/// menu(button("Actions"), [
///     menu_item("Rename").on_click(cx.message(Message::Rename)),
///     menu_item("Delete").on_click(cx.message(Message::Delete)),
/// ]);
/// # }
/// ```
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
/// has declined them, and so does moving the pointer over another title. Focus moves to the new
/// title before the old menu closes, so the new menu returns focus to its own title. Hover
/// switching is the bar's [`Framed::on_pointer_move`] handler, and the keys are its
/// [`Framed::on_key_press`] handlers, which decline keys from a popup nested in a menu's content,
/// such as a combo box's.
pub struct MenuBar {
    frame: Frame,
    menus: Vec<(MenuItem, Vec<MenuItem>)>,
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
    /// Adds a menu of `items` opened from a title: text, or a [`menu_item`] whose text and
    /// [`Framed`] settings, such as an [access key](Framed::access_key), the title takes. The
    /// title reuses the item builder rather than taking a key argument, so it accepts every
    /// frame setting an item does.
    pub fn menu(
        mut self,
        title: impl Into<MenuItem>,
        items: impl IntoIterator<Item = MenuItem>,
    ) -> Self {
        self.menus.push((title.into(), items.into_iter().collect()));
        self
    }
}

impl From<MenuBar> for Element {
    fn from(value: MenuBar) -> Self {
        let menus = value.menus.into_iter().map(|(title, items)| {
            let MenuItem {
                frame, text: title, ..
            } = title;
            let anchor = subtle(
                row()
                    .padding_xy(12.0, 0.0)
                    .align(Align::Center)
                    .min_height(Metric::ControlHeight),
            )
            .child(label(title.clone()));
            let anchor = pressable(anchor, None).role(Role::MenuItem).name(title);
            let anchor = frame.apply(anchor);
            Self::from(popup_with(anchor, move || content(items)).on_key_press(title_keys))
        });
        let bar = row()
            .padding(4.0)
            .spacing(4.0)
            .roving(Roving::Focus)
            .role(Role::MenuBar)
            .children(menus)
            .on_key_press(bar_keys)
            .on_pointer_move(bar_move);
        value.frame.apply(bar)
    }
}

/// Down on a menu bar's title opens its menu. Up does nothing, rather than moving along the bar.
fn title_keys(press: &mut Routed<KeyPress>) -> bool {
    if press.target_child() != Some(0) || press.event().alt {
        return false;
    }
    match press.event().key {
        VirtualKey::Down => press.set_open(true),
        VirtualKey::Up => {}
        _ => return false,
    }
    true
}

/// While focus is in an open menu of the bar or its submenus, Left and Right open the previous or
/// next menu that can take focus, once any submenu has declined them.
fn bar_keys(press: &mut Routed<KeyPress>) -> bool {
    if press.nested_popups() != 1 || press.event().alt {
        return false;
    }
    let step = match press.event().key {
        VirtualKey::Left => press.child_count().saturating_sub(1),
        VirtualKey::Right => 1,
        _ => return false,
    };
    let count = press.child_count();
    let Some(open) = open_menu(press) else {
        return false;
    };
    let mut next = open;
    loop {
        next = (next + step) % count;
        if next == open || press.child_takes_focus(next) {
            break;
        }
    }
    switch(press, open, next);
    true
}

/// While a menu of the bar is open, moving the pointer over another title that can take focus
/// opens its menu instead.
fn bar_move(moved: &mut Routed<PointerMove>) -> bool {
    let (Some(open), Some(next)) = (open_menu(moved), moved.target_child()) else {
        return false;
    };
    if next == open || !moved.child_takes_focus(next) {
        return false;
    }
    switch(moved, open, next);
    true
}

fn open_menu<E>(bar: &Routed<E>) -> Option<usize> {
    (0..bar.child_count()).find(|&menu| bar.is_child_open(menu) == Some(true))
}

/// Focus moves to the next title first, so the closing menu does not restore focus and the
/// opening one returns it there.
fn switch<E>(bar: &mut Routed<E>, open: usize, next: usize) {
    bar.focus_child(next);
    bar.set_child_open(open, false);
    bar.set_child_open(next, true);
}

/// The keys of a submenu: Right in its item opens it, and Left closes it, from its content or,
/// when the content has nothing to focus, from its item. Keys from a popup nested in it are left
/// alone.
fn submenu_keys(press: &mut Routed<KeyPress>) -> bool {
    if press.nested_popups() != 0 || press.event().alt {
        return false;
    }
    match (press.event().key, press.target_child()) {
        (VirtualKey::Right, Some(0)) if press.is_open() == Some(false) => press.set_open(true),
        (VirtualKey::Left, Some(0 | 1)) if press.is_open() == Some(true) => press.set_open(false),
        _ => return false,
    }
    true
}

/// The open menu.
fn content(items: Vec<MenuItem>) -> Element {
    // Items line up their text when any of them shows an icon or check mark.
    let indent = items
        .iter()
        .any(|item| item.icon.is_some() || item.checked.is_some());
    let items = items.into_iter().map(|item| entry(item, indent));
    surface(column().min_width(120.0).elevation(16.0))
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
    let mut stack = subtle(
        row()
            .width(Length::Fill(1.0))
            .spacing(12.0)
            .padding_xy(Metric::ControlPaddingX, 0.0)
            .align(Align::Center)
            .min_height(Metric::ControlHeight),
    );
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
    let mut stack = pressable(stack, item.on_click).role(Role::MenuItem);
    if let Some(checked) = item.checked {
        stack = stack.toggled(checked);
    }
    let stack = stack
        // Named by its text alone, not its shortcut.
        .name(item.text)
        // Below the item, a key tip would cover the next one.
        .key_tip(KeyTipPlacement::Left);
    // A submenu's popup is the menu's child, so it takes the item's key and keeps its open state
    // with it.
    let key = item.submenu.as_ref().and_then(|_| item.frame.take_key());
    let stack = item.frame.apply(stack);
    let Some(items) = item.submenu else {
        return stack;
    };
    let popup = popup_with(stack, move || content(items))
        .beside()
        .on_key_press(submenu_keys);
    match key {
        Some(key) => popup.key(key).into(),
        None => popup.into(),
    }
}
