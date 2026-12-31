use super::*;

#[derive(Default)]
pub struct Menus {
    count: u32,
    hide_count: bool,
    confirming: bool,
}

#[derive(Clone)]
pub enum MenusMessage {
    Add(u32),
    HideCount(bool),
    Confirm(bool),
    Reset,
}

impl Component for Menus {
    type Message = MenusMessage;

    fn update(&mut self, message: MenusMessage, _: &mut Context<Self>) {
        match message {
            MenusMessage::Add(count) => self.count += count,
            MenusMessage::HideCount(hide) => self.hide_count = hide,
            MenusMessage::Confirm(confirming) => self.confirming = confirming,
            MenusMessage::Reset => {
                self.count = 0;
                self.confirming = false;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let add = || cx.message(MenusMessage::Add(1));
        let count = if self.hide_count {
            "The count is hidden".to_string()
        } else {
            format!("The count is {}", self.count)
        };
        let menus = card("Menu")
            .child(menu(button("Options"), self.items(cx)))
            .child(label(count));
        let bar = card("Menu bar").child(
            menu_bar()
                .menu(menu_item("Count").access_key('C'), self.items(cx))
                .menu(
                    menu_item("Help").access_key('H'),
                    [menu_item("Add one").access_key('A').on_click(add())],
                ),
        );
        let target = row()
            .spacing(12.0)
            .align(Align::Center)
            .child(button("Add one").on_click(add()))
            .child(
                label("Right-click here, or press Shift+F10 on the button.")
                    .width(Length::Fill(1.0))
                    .wrap(),
            );
        let context = card("Context menu").child(context_menu(target, self.items(cx)));
        cards([menus, bar, context])
    }
}

impl Menus {
    pub fn popup(&self, cx: &ViewContext<Self>) -> Element {
        let details = surface(column())
            .width(Length::Fixed(260.0))
            .padding(16.0)
            .spacing(12.0)
            .align(Align::Start)
            .child(label("A popup holds any content. Escape or a press outside closes it.").wrap())
            .child(button("Add one").on_click(cx.message(MenusMessage::Add(1))));
        card("Details")
            .child(popup(button("Details"), details))
            .child(label(format!("Count: {}", self.count)))
            .into()
    }

    pub fn dialog(&self, cx: &ViewContext<Self>) -> Element {
        card("Confirmation")
            .child(label(format!("Count: {}", self.count)))
            .child(button("Add one").on_click(cx.message(MenusMessage::Add(1))))
            .child(button("Reset the count...").on_click(cx.message(MenusMessage::Confirm(true))))
            .children(self.confirming.then(|| {
                dialog(
                    "Reset the count?",
                    label(format!(
                        "The count is {} and goes back to zero.",
                        self.count
                    ))
                    .wrap(),
                )
                .primary_button("Reset", cx.message(MenusMessage::Reset))
                .close_button("Cancel")
                .on_close(cx.message(MenusMessage::Confirm(false)))
            }))
            .into()
    }
    fn items(&self, cx: &ViewContext<Self>) -> Vec<MenuItem> {
        vec![
            menu_item("Add one")
                .icon('\u{E710}')
                .on_click(cx.message(MenusMessage::Add(1))),
            menu_item("Reset")
                .icon('\u{E72C}')
                .enabled(self.count > 0)
                .on_click(cx.message(MenusMessage::Reset)),
            menu_item("Add more").icon('\u{E948}').submenu([
                menu_item("Add 5").on_click(cx.message(MenusMessage::Add(5))),
                menu_item("Add 10").on_click(cx.message(MenusMessage::Add(10))),
            ]),
            menu_separator(),
            menu_item("Hide count")
                .checked(self.hide_count)
                .on_click(cx.message(MenusMessage::HideCount(!self.hide_count))),
        ]
    }
}
