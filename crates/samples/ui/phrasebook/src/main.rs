#![windows_subsystem = "windows"]

use windows_ui::*;

struct Phrasebook {
    phrases: Vec<[String; 2]>,
    index: usize,
}

#[derive(Clone)]
enum Message {
    Edit(usize, String),
    Next,
}

impl Component for Phrasebook {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Edit(side, text) => self.phrases[self.index][side] = text,
            Message::Next => self.index = (self.index + 1) % self.phrases.len(),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut card = column().spacing(12.0).key(Key(self.index as u64));
        for (side, text) in self.phrases[self.index].iter().enumerate() {
            let name = if side == 0 { "English" } else { "Hebrew" };
            card = card.child(label(name)).child(
                text_field(text.clone())
                    .name(name)
                    .on_change(cx.callback(move |text| Message::Edit(side, text))),
            );
        }
        column()
            .padding(24.0)
            .spacing(20.0)
            .child(label("At the station").size(Metric::TitleFontSize))
            .child(card)
            .child(
                row().child(
                    button("Next phrase")
                        .accent()
                        .on_click(cx.message(Message::Next)),
                ),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Phrasebook")
        .size(480.0, 340.0)
        .run(Phrasebook {
            phrases: vec![
                ["Where is platform 3?".into(), "איפה רציף 3?".into()],
                [
                    "Does the 10:30 train stop in Haifa?".into(),
                    "האם הרכבת של 10:30 עוצרת בחיפה?".into(),
                ],
                [
                    "Is there Wi-Fi on the train?".into(),
                    "יש Wi-Fi ברכבת?".into(),
                ],
            ],
            index: 0,
        })
}
