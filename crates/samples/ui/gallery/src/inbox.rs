use super::*;
use std::collections::BTreeSet;
use std::rc::Rc;

// Three messages a day, newest first. Generate the older notifications on demand.
const PER_DAY: usize = 3;
const COUNT: usize = 1_000 * PER_DAY;

struct Mail {
    sender: &'static str,
    subject: String,
    body: &'static str,
}

fn mail(id: usize) -> Mail {
    let (sender, subject, body) = match id {
        0 => ("Alex", "Team lunch", "Meet in the courtyard at noon."),
        1 => (
            "Rae",
            "Photos",
            "I added the trip photos to our shared album.",
        ),
        2 => ("Lee", "Book club", "Which book should we read next?"),
        3 => ("Jo", "Train tickets", "Our train leaves at nine."),
        4 => ("Sam", "Release notes", "The latest draft is ready to edit."),
        5 => (
            "Maya",
            "Design review",
            "Can we review the new icons on Friday?",
        ),
        _ => match id % PER_DAY {
            0 => (
                "Releases",
                "Preview published",
                "The preview is ready to install.",
            ),
            1 => (
                "Test lab",
                "Tests passed",
                "All tests passed on x64 and Arm64.",
            ),
            _ => (
                "Build service",
                "Build complete",
                "The packages are ready for testing.",
            ),
        },
    };
    let subject = if id < 6 {
        subject.into()
    } else {
        let build = 5000 - id / PER_DAY;
        format!("{subject} - #{build}")
    };
    Mail {
        sender,
        subject,
        body,
    }
}

pub struct Inbox {
    today: Date,
    unread: BTreeSet<usize>,
    unread_only: bool,
    selected: usize,
    reading: bool,
}

impl Default for Inbox {
    fn default() -> Self {
        Self {
            today: Date::today(),
            unread: BTreeSet::from([0, 4, 5]),
            unread_only: false,
            selected: 5,
            reading: false,
        }
    }
}

impl Inbox {
    fn date(&self, id: usize) -> Date {
        self.today.add_days(-((id / PER_DAY) as i64))
    }

    fn list(&self, cx: &ViewContext<Self>, filtered: Option<Rc<[usize]>>) -> List {
        let count = filtered.as_ref().map_or(COUNT, |ids| ids.len());
        let starts: Vec<_> = match &filtered {
            None => (0..COUNT).step_by(PER_DAY).collect(),
            Some(ids) => (0..count)
                .filter(|&i| i == 0 || ids[i] / PER_DAY != ids[i - 1] / PER_DAY)
                .collect(),
        };
        let id = move |i: usize| filtered.as_ref().map_or(i, |ids| ids[i]);
        // Resolve indices in the view that received the input, before the filter can change.
        let action = |message: fn(usize) -> InboxMessage| {
            let id = id.clone();
            cx.callback(move |i| message(id(i)))
        };
        let today = self.today;
        let row_id = id.clone();
        cx.list(count, 56.0, move |inbox, index, _| inbox.row(row_id(index)))
            .id("inbox")
            .name("Inbox")
            .on_select(action(InboxMessage::Select))
            .on_invoke(action(InboxMessage::Open))
            .group_headers(starts, 32.0, move |index| {
                let day = id(index) / PER_DAY;
                let title = match day {
                    0 => "Today".into(),
                    1 => "Yesterday".into(),
                    _ => today.add_days(-(day as i64)).long(),
                };
                (day, title)
            })
    }

    fn row(&self, id: usize) -> Element {
        let mail = mail(id);
        let unread = self.unread.contains(&id);
        let status = if unread { "unread" } else { "read" };
        let dot = row()
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .corner_radius(4.0);
        let subject = span(&mail.subject);
        let (dot, subject) = if unread {
            (
                dot.style(Style::new().fill(Color::Accent)),
                subject.semibold(),
            )
        } else {
            (dot, subject)
        };
        row()
            .key(id)
            .name(format!("{}, {}, {status}", mail.sender, mail.subject))
            .tooltip(self.date(id).long())
            .padding_xy(Metric::ControlPaddingX, 0.0)
            .align(Align::Center)
            .spacing(8.0)
            .child(dot)
            .child(
                column()
                    .width(Length::Fill(1.0))
                    .child(label(mail.sender).color(Color::TextSecondary))
                    .child(label("").span(subject).ellipsis()),
            )
            .into()
    }
}

#[derive(Clone)]
pub enum InboxMessage {
    Filter(bool),
    Focus,
    Select(usize),
    Open(usize),
    Close,
    ToggleRead(usize),
}

impl Component for Inbox {
    type Message = InboxMessage;

    fn update(&mut self, message: InboxMessage, cx: &Context<Self>) {
        match message {
            InboxMessage::Filter(only) => {
                self.unread_only = only;
                if !only || self.unread.contains(&self.selected) {
                    cx.reveal("inbox");
                }
            }
            InboxMessage::Focus => cx.focus("inbox"),
            InboxMessage::Select(id) => self.selected = id,
            InboxMessage::Open(id) => {
                self.selected = id;
                self.unread.remove(&id);
                self.reading = true;
            }
            InboxMessage::Close => self.reading = false,
            InboxMessage::ToggleRead(id) => {
                if !self.unread.remove(&id) {
                    self.unread.insert(id);
                }
            }
        }
        if self.unread_only && self.unread.is_empty() && !self.reading {
            cx.focus("unread");
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let filtered: Option<Rc<[usize]>> = self
            .unread_only
            .then(|| self.unread.iter().copied().collect());
        let selected = filtered.as_ref().map_or(Some(self.selected), |ids| {
            ids.binary_search(&self.selected).ok()
        });
        let card = fill_card(&format!("{} unread", self.unread.len())).child(
            row()
                .align(Align::Center)
                .child(
                    check_box(self.unread_only, "Unread only")
                        .id("unread")
                        .width(Length::Fill(1.0))
                        .on_change(cx.callback(InboxMessage::Filter)),
                )
                .child(
                    button("Show selected message")
                        .enabled(selected.is_some())
                        .on_click(cx.message(InboxMessage::Focus)),
                ),
        );
        let card = if self.unread_only && self.unread.is_empty() {
            card.child(label("No unread messages"))
        } else {
            let mark = menu_item(if self.unread.contains(&self.selected) {
                "Mark as read"
            } else {
                "Mark as unread"
            })
            .enabled(selected.is_some())
            .on_click(cx.message(InboxMessage::ToggleRead(self.selected)));
            card.child(
                context_menu(self.list(cx, filtered).selected(selected), [mark])
                    .height(Length::Fill(1.0))
                    .min_height(168.0),
            )
            .child(
                label("Right-click a message or press Shift+F10 to mark it as read or unread.")
                    .wrap(),
            )
        };
        card.children(self.reading.then(|| {
            let mail = mail(self.selected);
            dialog(
                mail.subject,
                column()
                    .spacing(8.0)
                    .child(label(format!("From: {}", mail.sender)))
                    .child(label(self.date(self.selected).long()).color(Color::TextSecondary))
                    .child(label(mail.body).wrap()),
            )
            .close_button("Close")
            .on_close(cx.message(InboxMessage::Close))
        }))
        .into()
    }
}
