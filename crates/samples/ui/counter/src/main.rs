#![windows_subsystem = "windows"]

use windows_ui::*;

#[derive(Default)]
struct Counter {
    count: i32,
}

#[derive(Clone)]
enum Message {
    Increment,
    Decrement,
    Reset,
}

impl Component for Counter {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Increment => self.count += 1,
            Message::Decrement => self.count -= 1,
            Message::Reset => self.count = 0,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(label(format!("Count: {}", self.count)).size(Metric::TitleFontSize))
            .child(
                row()
                    .spacing(8.0)
                    .child(button("Increment").on_click(cx.message(Message::Increment)))
                    .child(button("Decrement").on_click(cx.message(Message::Decrement)))
                    .child(button("Reset").on_click(cx.message(Message::Reset))),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Counter")
        .size(400.0, 200.0)
        .run(Counter::default())
}
