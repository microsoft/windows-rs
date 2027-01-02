use super::*;

const MUTE: [&str; 3] = ["For 1 hour", "Until tomorrow", "Until I turn it back on"];

#[derive(Default)]
pub struct Buttons {
    clicks: u32,
    favorite: bool,
    sent: Option<&'static str>,
    notify: bool,
    muted: Option<&'static str>,
}

#[derive(Clone)]
pub enum ButtonsMessage {
    Click,
    ToggleFavorite,
    Send(&'static str),
    Notify(bool),
    Mute(&'static str),
}

impl Component for Buttons {
    type Message = ButtonsMessage;

    fn update(&mut self, message: ButtonsMessage, _: &Context<Self>) {
        match message {
            ButtonsMessage::Click => self.clicks += 1,
            ButtonsMessage::ToggleFavorite => self.favorite = !self.favorite,
            ButtonsMessage::Send(how) => self.sent = Some(how),
            ButtonsMessage::Notify(notify) => {
                self.notify = notify;
                self.muted = None;
            }
            ButtonsMessage::Mute(until) => {
                self.notify = false;
                self.muted = Some(until);
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let click = || cx.message(ButtonsMessage::Click);
        let send = |how| cx.message(ButtonsMessage::Send(how));
        let commands = action_row()
            .child(
                button("Click me")
                    .tooltip("Counts your clicks")
                    .on_click(click()),
            )
            .child(button("Accent").accent().on_click(click()))
            .child(button("Disabled").enabled(false))
            .child(label(format!("Clicks: {}", self.clicks)).live(Politeness::Polite));
        let (star, status) = if self.favorite {
            ('\u{E735}', "In favorites")
        } else {
            ('\u{E734}', "Not in favorites")
        };
        let favorite = action_row()
            .child(
                icon_button(icon(star), "Favorite")
                    .toggled(self.favorite)
                    .on_click(cx.message(ButtonsMessage::ToggleFavorite)),
            )
            .child(label(status));
        let send = split_button(
            "Send",
            [
                menu_item("Send later").on_click(send("Scheduled")),
                menu_item("Save as draft").on_click(send("Saved as a draft")),
            ],
        )
        .on_click(send("Sent"));
        let split = action_row().child(send).child(self.receipt());
        let mute =
            MUTE.map(|until| menu_item(until).on_click(cx.message(ButtonsMessage::Mute(until))));
        let status = match self.muted {
            Some(until) => format!("Muted: {}", until.to_lowercase()),
            None if self.notify => "Notifications are on".to_string(),
            None => "Notifications are off".to_string(),
        };
        let toggle = action_row()
            .child(
                toggle_split_button(self.notify, "Notify me", mute)
                    .icon('\u{EA8F}')
                    .on_change(cx.callback(ButtonsMessage::Notify)),
            )
            .child(label(status).wrap().live(Politeness::Polite));
        cards([
            card("Text and icon buttons")
                .child(commands)
                .child(favorite),
            card("Split and toggle split buttons")
                .child(split)
                .child(toggle),
        ])
    }
}

fn action_row() -> Stack {
    row().spacing(8.0).align(Align::Center)
}

impl Buttons {
    fn receipt(&self) -> Label {
        label(self.sent.unwrap_or("Not sent")).live(Politeness::Polite)
    }

    pub fn tooltips(&self, cx: &ViewContext<Self>) -> Element {
        let send = icon_button(icon('\u{E724}'), "Send")
            .tooltip("Send the message now")
            .access_key('S')
            .on_click(cx.message(ButtonsMessage::Send("Sent")));
        let draft = icon_button(icon('\u{E74E}'), "Save as draft")
            .tooltip("Save the message for later")
            .access_key('D')
            .on_click(cx.message(ButtonsMessage::Send("Saved as a draft")));
        card("Hints and access keys")
            .child(action_row().child(send).child(draft).child(self.receipt()))
            .into()
    }
}
