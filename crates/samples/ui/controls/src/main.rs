#![windows_subsystem = "windows"]

//! WinUI controls that windows-ui does not provide, built in the application from its public
//! stacks, labels, popups, and roles.

mod date;
mod date_picker;
mod info_bar;
mod number_box;
mod split_button;
mod style;

use date::Date;
use date_picker::*;
use info_bar::*;
use number_box::*;
use split_button::*;
use windows_ui::*;

const MUTE: [&str; 3] = ["For 1 hour", "Until tomorrow", "Until I turn it back on"];

struct Order {
    quantity: NumberBox,
    delivery: DatePicker,
    notify: bool,
    muted: Option<&'static str>,
    placed: bool,
    dismissed_large: bool,
}

#[derive(Clone)]
enum Message {
    Quantity(NumberBoxMessage),
    Delivery(DatePickerMessage),
    Notify,
    Mute(&'static str),
    Place,
    Placed(bool),
    DismissLarge,
}

impl Component for Order {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Quantity(message) => {
                self.quantity
                    .update(message, &mut cx.child(Message::Quantity));
                self.placed = false;
            }
            Message::Delivery(message) => {
                self.delivery
                    .update(message, &mut cx.child(Message::Delivery));
                self.placed = false;
            }
            Message::Notify => {
                self.notify = !self.notify;
                self.muted = None;
            }
            Message::Mute(until) => {
                self.notify = false;
                self.muted = Some(until);
            }
            Message::Place => self.placed = true,
            Message::Placed(placed) => self.placed = placed,
            Message::DismissLarge => self.dismissed_large = true,
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let past = self.delivery.date.is_some_and(|date| date < Date::today());
        let mut bars = column().spacing(8.0);
        if past {
            bars = bars.child(info_bar(
                Severity::Error,
                "Delivery date",
                "Choose a date that is not in the past.",
            ));
        }
        if self.quantity.value > 50.0 && !self.dismissed_large {
            bars = bars.child(
                info_bar(
                    Severity::Warning,
                    "Large order",
                    "Orders over 50 may ship in more than one box.",
                )
                .on_close(cx.message(Message::DismissLarge)),
            );
        }
        if let Some(until) = self.muted {
            bars = bars.child(
                info_bar(
                    Severity::Informational,
                    "Notifications muted",
                    until.to_lowercase(),
                )
                .action("Unmute", cx.message(Message::Notify)),
            );
        }
        if self.placed {
            bars = bars.child(
                info_bar(
                    Severity::Success,
                    "Order placed",
                    "We will email you a receipt.",
                )
                .on_close(cx.message(Message::Placed(false))),
            );
        }
        let ready = self.delivery.date.is_some() && !past;
        let notify = toggle_split_button(
            '\u{EA8F}',
            "Notify me",
            self.notify,
            MUTE.map(|until| menu_item(until).on_click(cx.message(Message::Mute(until)))),
        )
        .on_toggle(cx.message(Message::Notify));
        column()
            .padding(24.0)
            .spacing(20.0)
            .child(
                row()
                    .spacing(24.0)
                    .align(Align::End)
                    .child(
                        self.quantity
                            .view(&mut cx.child(|order: &Self| &order.quantity, Message::Quantity)),
                    )
                    .child(
                        self.delivery
                            .view(&mut cx.child(|order: &Self| &order.delivery, Message::Delivery)),
                    ),
            )
            .child(
                row()
                    .spacing(12.0)
                    .align(Align::Center)
                    .child(notify)
                    .child(
                        button("Place order")
                            .accent()
                            .enabled(ready)
                            .on_click(cx.message(Message::Place)),
                    ),
            )
            .child(bars)
            .into()
    }
}

impl Order {
    fn new() -> Self {
        Self {
            quantity: NumberBox::new("Quantity", 1.0, 1.0, 99.0),
            delivery: DatePicker::new("Delivery date"),
            notify: true,
            muted: None,
            placed: false,
            dismissed_large: false,
        }
    }
}

fn main() -> Result<()> {
    Application::new("Controls")
        .size(560.0, 560.0)
        .run(Order::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn a_draft_commits_when_focus_moves_to_another_control() {
        let mut harness = Harness::new(Order::new());
        let large = Query::matching("the large order bar", |found| {
            found.name().starts_with("Large order.")
        });
        harness.click(Query::role(Role::Edit));
        harness.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
        harness.type_text("60");
        assert_eq!(harness.component().quantity.value, 1.0);
        assert!(harness.try_find(large.clone()).is_none());
        harness.click(Query::role(Role::ComboBox));
        assert_eq!(harness.component().quantity.value, 60.0);
        harness.find(large.clone());
        harness.key(VirtualKey::Escape);
        assert!(harness.find(Query::role(Role::ComboBox)).is_focused());
        harness.find(large);
    }
}
