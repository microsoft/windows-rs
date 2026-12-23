#![windows_subsystem = "windows"]

use std::time::Duration;
use windows_ui::*;

const PAUSE: Duration = Duration::from_millis(300);

#[derive(Default)]
struct WordCount {
    text: Rope,
    words: usize,
    pending: Option<Task>,
}

enum Message {
    Edited(Rope),
    Counted(usize),
}

impl Component for WordCount {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Edited(text) => {
                self.text = text.clone();
                // Replacing the task cancels the delay or discards an in-flight result.
                self.pending = if text.is_empty() {
                    self.words = 0;
                    None
                } else {
                    let delay = cx.timer(PAUSE);
                    Some(cx.spawn(async move {
                        delay.await;
                        let words = background(move || {
                            text.slice(0..text.len()).split_whitespace().count()
                        })
                        .await;
                        Message::Counted(words)
                    }))
                };
            }
            Message::Counted(words) => {
                self.pending = None;
                self.words = words;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let status = if self.pending.is_some() {
            row()
                .align(Align::Center)
                .spacing(12.0)
                .child(label("Counting..."))
                .child(
                    progress_bar(0.0)
                        .indeterminate()
                        .name("Counting words")
                        .width(Length::Fill(1.0)),
                )
        } else {
            row().child(label(format!("Words: {}", self.words)))
        };
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(
                scroll_view(
                    text_area(self.text.clone())
                        .name("Text")
                        .on_change(cx.callback(Message::Edited)),
                )
                .height(Length::Fill(1.0)),
            )
            .child(status)
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Word count")
        .size(480.0, 320.0)
        .run(WordCount::default())
}

#[test]
fn edits_replace_pending_counts() {
    use testing::*;

    let mut ui = Harness::new(WordCount::default()).size(480.0, 320.0);
    ui.focus(Query::name("Text"));
    let viewport = ui.find(Query::role(Role::ScrollView)).bounds();
    ui.type_text("one");
    ui.advance(PAUSE / 2);
    ui.type_text(" two");
    ui.advance(PAUSE / 2);
    ui.find(Query::name("Counting words"));
    assert_eq!(ui.find(Query::role(Role::ScrollView)).bounds(), viewport);
    ui.advance(PAUSE / 2);
    ui.wait_until(Duration::from_secs(5), |app| app.pending.is_none());
    ui.find(Query::name("Words: 2"));
    ui.type_text(" three");
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
    ui.key(VirtualKey::Backspace);
    ui.find(Query::name("Words: 0"));
    ui.advance(PAUSE);
    ui.find(Query::name("Words: 0"));
}
