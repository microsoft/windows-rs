use super::*;

struct Mail {
    sender: &'static str,
    subject: &'static str,
    body: &'static str,
    unread: bool,
}

impl Mail {
    fn row(&self) -> Element {
        let status = if self.unread { "unread" } else { "read" };
        let dot = row()
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .corner_radius(4.0);
        let subject = span(self.subject);
        let (dot, subject) = if self.unread {
            (
                dot.style(Style::new().fill(Color::Accent)),
                subject.semibold(),
            )
        } else {
            (dot, subject)
        };
        row()
            .name(format!("{}, {}, {status}", self.sender, self.subject))
            .padding_xy(Metric::ControlPaddingX, 0.0)
            .align(Align::Center)
            .spacing(8.0)
            .child(dot)
            .child(
                column()
                    .width(Length::Fill(1.0))
                    .child(label(self.sender).color(Color::TextSecondary))
                    .child(label("").span(subject).ellipsis()),
            )
            .into()
    }
}

pub struct Inbox {
    messages: [Mail; 6],
    selected: usize,
    reading: bool,
}

impl Default for Inbox {
    fn default() -> Self {
        let messages = [
            Mail {
                sender: "Alex",
                subject: "Team lunch",
                body: "Meet in the courtyard at noon.",
                unread: true,
            },
            Mail {
                sender: "Rae",
                subject: "Photos",
                body: "I added the trip photos to our shared album.",
                unread: false,
            },
            Mail {
                sender: "Lee",
                subject: "Book club",
                body: "Which book should we read next?",
                unread: false,
            },
            Mail {
                sender: "Jo",
                subject: "Train tickets",
                body: "Our train leaves at nine.",
                unread: false,
            },
            Mail {
                sender: "Sam",
                subject: "Release notes",
                body: "The latest draft is ready to edit.",
                unread: true,
            },
            Mail {
                sender: "Maya",
                subject: "Design review",
                body: "Can we review the new icons on Friday?",
                unread: true,
            },
        ];
        Self {
            selected: messages.len() - 1,
            messages,
            reading: false,
        }
    }
}

#[derive(Clone)]
pub enum InboxMessage {
    Focus,
    Select(usize),
    Open(usize),
    Close,
    ToggleRead(usize),
}

impl Component for Inbox {
    type Message = InboxMessage;

    fn update(&mut self, message: InboxMessage, cx: &mut Context<Self>) {
        match message {
            InboxMessage::Focus => cx.focus("inbox"),
            InboxMessage::Select(index) => self.selected = index,
            InboxMessage::Open(index) => {
                self.selected = index;
                self.messages[index].unread = false;
                self.reading = true;
            }
            InboxMessage::Close => self.reading = false,
            InboxMessage::ToggleRead(index) => {
                let mail = &mut self.messages[index];
                mail.unread = !mail.unread;
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let unread = self.messages.iter().filter(|mail| mail.unread).count();
        let list = cx
            .list(self.messages.len(), 56.0, |inbox, index, _| {
                inbox.messages[index].row()
            })
            .id("inbox")
            .name("Inbox")
            .selected(Some(self.selected))
            .on_select(cx.callback(InboxMessage::Select))
            .on_invoke(cx.callback(InboxMessage::Open));
        let mail = &self.messages[self.selected];
        let mark = menu_item(if mail.unread {
            "Mark as read"
        } else {
            "Mark as unread"
        })
        .on_click(cx.message(InboxMessage::ToggleRead(self.selected)));
        fill_card("Messages")
            .child(
                row()
                    .align(Align::Center)
                    .child(label(format!("{unread} unread")).width(Length::Fill(1.0)))
                    .child(
                        button("Show selected message").on_click(cx.message(InboxMessage::Focus)),
                    ),
            )
            .child(
                context_menu(list, [mark])
                    .height(Length::Fill(1.0))
                    .min_height(168.0),
            )
            .child(
                label("Right-click a message or press Shift+F10 to mark it as read or unread.")
                    .wrap(),
            )
            .children(self.reading.then(|| {
                dialog(
                    mail.subject,
                    column()
                        .spacing(8.0)
                        .child(label(format!("From: {}", mail.sender)))
                        .child(label(mail.body).wrap()),
                )
                .close_button("Close")
                .on_close(cx.message(InboxMessage::Close))
            }))
            .into()
    }
}
