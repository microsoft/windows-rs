#![windows_subsystem = "windows"]

use windows_ui::*;

const COUNT: usize = 10_000;

#[derive(Default)]
struct Rows {
    selected: Option<usize>,
}

#[derive(Clone)]
enum Message {
    Select(usize),
    Clear,
}

impl Component for Rows {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Select(index) => self.selected = Some(index),
            Message::Clear => self.selected = None,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let selected = match self.selected {
            Some(index) => format!("Selected: item {index}"),
            None => "Selected: none".to_string(),
        };

        column()
            .padding(16.0)
            .spacing(12.0)
            .child(
                row()
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(label(selected).width(Length::Fill(1.0)))
                    .child(button("Clear").on_click(cx.message(Message::Clear))),
            )
            .child(
                cx.list(COUNT, Metric::ControlHeight, |_: &Self, index, _| {
                    row()
                        .padding(6.0)
                        .spacing(12.0)
                        .child(label(format!("Item {index}")).width(Length::Fill(1.0)))
                        .child(
                            label(format!("{} KB", index * 37 % 9973)).width(Length::Fixed(80.0)),
                        )
                        .into()
                })
                .name("Items")
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0))
                .selected(self.selected)
                .on_select(cx.callback(Message::Select)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("List")
        .size(480.0, 600.0)
        .run(Rows::default())
}
