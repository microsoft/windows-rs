use super::*;

/// A window whose title bar has a label and a button with a menu, while `shown`.
pub struct TitleBar {
    pub shown: bool,
    pub maximizable: bool,
    pub resizable: bool,
    pub menu: bool,
    pub sheet: bool,
}

#[derive(Clone)]
pub enum Message {
    Show(bool),
    Maximizable(bool),
    Resizable(bool),
    Menu(bool),
    Sheet(bool),
}

impl Component for TitleBar {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Show(shown) => self.shown = shown,
            Message::Maximizable(value) => self.maximizable = value,
            Message::Resizable(value) => self.resizable = value,
            Message::Menu(menu) => self.menu = menu,
            Message::Sheet(sheet) => self.sheet = sheet,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = column().padding(16.0).child(
            check_box(self.shown, "Title bar")
                .id("show")
                .on_change(cx.callback(Message::Show)),
        );
        let content = content
            .child(
                check_box(self.maximizable, "Allow maximize")
                    .id("maximize")
                    .on_change(cx.callback(Message::Maximizable)),
            )
            .child(
                check_box(self.resizable, "Allow resize")
                    .id("resize")
                    .on_change(cx.callback(Message::Resizable)),
            )
            .child(text_field("").id("text"))
            .child(column().height(Length::Fill(1.0)))
            .child(
                popup(
                    button("Sheet")
                        .id("sheet")
                        .on_click(cx.message(Message::Sheet(true))),
                    column()
                        .width(Length::Fixed(1000.0))
                        .height(Length::Fixed(1000.0))
                        .style(Style::new().fill(Color::rgb(20, 100, 60))),
                )
                .open(self.sheet, cx.callback(Message::Sheet)),
            );
        let content = if self.shown {
            content
        } else {
            content.style(Style::new().fill(Color::rgb(120, 40, 80)))
        };
        let window = window(content)
            .min_width(400.0)
            .min_height(200.0)
            .maximizable(self.maximizable)
            .resizable(self.resizable);
        if !self.shown {
            return window.into();
        }
        window
            .title_bar(
                row()
                    .align(Align::Center)
                    .child(
                        popup(
                            button("Menu")
                                .id("menu")
                                .on_click(cx.message(Message::Menu(true))),
                            label("Item").id("item"),
                        )
                        .open(self.menu, cx.callback(Message::Menu)),
                    )
                    .child(label("Heading").id("heading").width(Length::Fill(1.0))),
            )
            .into()
    }
}
