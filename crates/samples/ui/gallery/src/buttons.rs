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
        let buttons = card("Button")
            .child(
                row()
                    .spacing(8.0)
                    .child(
                        button("Click me")
                            .tooltip("Counts your clicks")
                            .on_click(click()),
                    )
                    .child(button("Accent").accent().on_click(click()))
                    .child(button("Disabled").enabled(false)),
            )
            .child(label(format!("Clicks: {}", self.clicks)));
        let (star, status) = if self.favorite {
            ('\u{E735}', "In favorites")
        } else {
            ('\u{E734}', "Not in favorites")
        };
        let favorite = card("Icon button").child(
            row()
                .align(Align::Center)
                .spacing(8.0)
                .child(
                    icon_button(icon(star), "Favorite")
                        .toggled(self.favorite)
                        .on_click(cx.message(ButtonsMessage::ToggleFavorite)),
                )
                .child(label(status)),
        );
        let split = card("Split button")
            .child(
                split_button(
                    "Send",
                    [
                        menu_item("Send later").on_click(send("Scheduled")),
                        menu_item("Save as draft").on_click(send("Saved as a draft")),
                    ],
                )
                .on_click(send("Sent")),
            )
            .child(label(self.sent.unwrap_or("Not sent")));
        let mute =
            MUTE.map(|until| menu_item(until).on_click(cx.message(ButtonsMessage::Mute(until))));
        let status = match self.muted {
            Some(until) => format!("Muted: {}", until.to_lowercase()),
            None if self.notify => "Notifications are on".to_string(),
            None => "Notifications are off".to_string(),
        };
        let toggle = card("Toggle split button").child(
            row()
                .spacing(8.0)
                .align(Align::Center)
                .child(
                    toggle_split_button(self.notify, "Notify me", mute)
                        .icon('\u{EA8F}')
                        .on_change(cx.callback(ButtonsMessage::Notify)),
                )
                .child(label(status).wrap()),
        );
        cards([buttons, favorite, split, toggle])
    }
}
