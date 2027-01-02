use super::*;

/// The messages that are still open.
pub struct Status([bool; 4]);

impl Default for Status {
    fn default() -> Self {
        Self([true; 4])
    }
}

#[derive(Clone)]
pub enum StatusMessage {
    Close(usize),
    ShowAll,
}

impl Component for Status {
    type Message = StatusMessage;

    fn update(&mut self, message: StatusMessage, cx: &Context<Self>) {
        match message {
            StatusMessage::Close(index) => self.0[index] = false,
            StatusMessage::ShowAll => {
                *self = Self::default();
                cx.focus("messages");
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        let close = |index| cx.message(StatusMessage::Close(index));
        let bars = [
            info_bar(
                Severity::Informational,
                "Update available",
                "Restart to finish installing it.",
            )
            .action("Restart", close(0)),
            info_bar(Severity::Success, "Saved", "Your changes are up to date."),
            info_bar(
                Severity::Warning,
                "Low disk space",
                "Less than 1 GB is free.",
            ),
            info_bar(
                Severity::Error,
                "Cannot connect",
                "Check the network and try again.",
            ),
        ];
        let bars = bars
            .into_iter()
            .enumerate()
            .filter(|(index, _)| self.0[*index])
            .map(|(index, bar)| bar.key(index).on_close(close(index)));
        card("Messages")
            .child(
                column()
                    .id("messages")
                    .spacing(8.0)
                    .width(Length::Fill(1.0))
                    .children(bars),
            )
            .child(
                button("Show all")
                    .enabled(self.0.contains(&false))
                    .on_click(cx.message(StatusMessage::ShowAll)),
            )
            .into()
    }
}
