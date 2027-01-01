#![windows_subsystem = "windows"]

//! A chat with a long history and a simulated reply stream. The scroll view follows the
//! reply until the reader scrolls away. Only sending or choosing Latest asks to go back.

use std::time::Duration;
use windows_ui::*;

mod builds;
mod transcript;

#[cfg(test)]
mod tests;

const HISTORY: usize = builds::LATEST * 2;

struct Turn {
    question: String,
    answer: String,
    source: Option<usize>,
}

#[derive(Default)]
struct Messages {
    turns: Vec<Turn>,
    draft: String,
    jump: String,
    selected: Option<usize>,
    stream: Option<Task>,
}

#[derive(Clone)]
enum Message {
    Draft(String),
    Number(String),
    Select(usize),
    Jump(Option<usize>),
    Latest,
    Send,
    Next(builds::Reply),
    Stop,
}

impl Messages {
    fn write(&mut self, reply: builds::Reply, cx: &Context<Self>) {
        let turn = self.turns.last_mut().unwrap();
        let rest = &reply.text[turn.answer.len()..];
        // Simulate a stream that delivers a few words per update.
        for word in rest.split_inclusive(char::is_whitespace).take(3) {
            turn.answer.push_str(word);
        }
        self.stream = if turn.answer.len() == reply.text.len() {
            turn.source = reply.source;
            None
        } else {
            let timer = cx.timer(Duration::from_millis(210));
            Some(cx.spawn(async move {
                timer.await;
                Message::Next(reply)
            }))
        };
    }

    fn len(&self) -> usize {
        HISTORY + self.turns.len() * 2
    }

    fn target(&self) -> Option<usize> {
        let number = self.jump.trim().parse::<usize>().ok()?;
        (1..=self.len()).contains(&number).then(|| number - 1)
    }

    fn row(&self, index: usize, cx: &ViewContext<Self>) -> Element {
        let question = index.is_multiple_of(2);
        let (text, source) = if index < HISTORY {
            builds::history(index)
        } else {
            let turn = &self.turns[(index - HISTORY) / 2];
            if question {
                (turn.question.clone(), None)
            } else {
                (turn.answer.clone(), turn.source)
            }
        };
        let selected = self.selected == Some(index);
        let (author, color) = if question {
            ("You", Color::TextSecondary)
        } else {
            ("Assistant", Color::AccentText)
        };
        let heading = row()
            .align(Align::Center)
            .spacing(8.0)
            .child(label("").span(span(author).semibold()).color(color))
            .child(
                label(format!("#{}", index + 1))
                    .size(12.0)
                    .color(Color::TextSecondary),
            );
        let mut body = label(text).wrap();
        if let Some(build) = source {
            let original = (build - 1) * 2;
            body = body.span("\n\nOriginal request: ").span(
                span(format!("Message #{}", original + 1))
                    .on_click(cx.message(Message::Jump(Some(original)))),
            );
        }
        let mut bubble = column()
            .key(index)
            .role(Role::ListItem)
            .name(format!("Message {}", index + 1))
            .selected(selected)
            .padding_xy(20.0, 12.0)
            .spacing(4.0)
            .hover(Style::new().fill(Color::SubtleFillHover))
            .on_click(cx.message(Message::Select(index)))
            .child(heading)
            .child(body);
        if selected {
            bubble = bubble.style(
                Style::new()
                    .fill(Color::SubtleFillSelected)
                    .stroke(Color::Accent),
            );
        } else if question {
            bubble = bubble.style(Style::new().fill(Color::ControlFill));
        }
        bubble.into()
    }
}

impl Component for Messages {
    type Message = Message;

    fn start(&mut self, cx: &Context<Self>) {
        cx.focus("draft");
    }

    fn update(&mut self, message: Message, cx: &Context<Self>) {
        match message {
            Message::Draft(text) => self.draft = text,
            Message::Number(text) => self.jump = text,
            Message::Select(index) => self.selected = Some(index),
            Message::Jump(target) => {
                if let Some(index) = target {
                    self.selected = Some(index);
                    cx.reveal("selected");
                }
            }
            Message::Latest => cx.reveal("end"),
            Message::Send => {
                let question = self.draft.trim();
                if question.is_empty() || self.stream.is_some() {
                    return;
                }
                let reply = builds::reply(question);
                self.turns.push(Turn {
                    question: question.into(),
                    answer: String::new(),
                    source: None,
                });
                self.write(reply, cx);
                self.draft.clear();
                self.selected = None;
                cx.focus("draft");
                cx.reveal("end");
            }
            Message::Next(reply) => self.write(reply, cx),
            Message::Stop => {
                self.stream = None;
                cx.focus("draft");
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let target = self.target();
        let jump = cx.message(Message::Jump(target));
        let tools = row()
            .spacing(8.0)
            .align(Align::Center)
            .child(label("Build chat").size(18.0).width(Length::Fill(1.0)))
            .child(
                text_field(&self.jump)
                    .id("jump")
                    .name("Message number")
                    .placeholder("Message #")
                    .width(Length::Fixed(112.0))
                    .on_change(cx.callback(Message::Number))
                    .on_key(VirtualKey::Enter, jump.clone()),
            )
            .child(button("Jump").enabled(target.is_some()).on_click(jump))
            .child(button("Latest").on_click(cx.message(Message::Latest)));
        let history = transcript::view(self.len(), self.selected, cx.builder(Self::row));
        let action = if self.stream.is_some() {
            button("Stop").on_click(cx.message(Message::Stop))
        } else {
            button("Send")
                .accent()
                .enabled(!self.draft.trim().is_empty())
                .on_click(cx.message(Message::Send))
        };
        let composer = row()
            .spacing(8.0)
            .child(
                text_field(&self.draft)
                    .id("draft")
                    .name("Message")
                    .placeholder("Ask about a build or compare two")
                    .width(Length::Fill(1.0))
                    .on_change(cx.callback(Message::Draft))
                    .on_key(VirtualKey::Enter, cx.message(Message::Send)),
            )
            .child(action);
        let status = if self.stream.is_some() {
            "Replying..."
        } else {
            "Simulated builds 1 to 5000"
        };
        let content = column()
            .padding(16.0)
            .spacing(12.0)
            .child(tools)
            .child(
                scroll_view(history)
                    .follow_end(true)
                    .height(Length::Fill(1.0)),
            )
            .child(composer)
            .child(
                label(format!("{} messages   /   {status}", self.len()))
                    .role(Role::Status)
                    .live(Politeness::Polite)
                    .color(Color::TextSecondary),
            );
        window(content).min_width(400.0).min_height(320.0).into()
    }
}

fn main() -> Result<()> {
    Application::new("Build chat")
        .size(640.0, 760.0)
        .run(Messages::default())
}
