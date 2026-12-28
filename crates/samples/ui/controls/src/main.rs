#![windows_subsystem = "windows"]

//! WinUI controls that windows-ui does not provide, built in the application from its public
//! stacks, labels, popups, roles, and accessibility state.

mod date;
mod date_picker;
mod number_box;
mod select_all;

use date::Date;
use date_picker::*;
use number_box::*;
use select_all::*;
use windows_ui::*;

const MUTE: [&str; 3] = ["For 1 hour", "Until tomorrow", "Until I turn it back on"];
const EXTRAS: [&str; 3] = ["Gift wrap", "Greeting card", "Printed receipt"];

struct Order {
    quantity: NumberBox,
    delivery: DatePicker,
    notify: bool,
    muted: Option<&'static str>,
    extras: [bool; 3],
    placed: bool,
    dismissed_large: bool,
}

#[derive(Clone)]
enum Message {
    Quantity(NumberBoxMessage),
    Delivery(DatePickerMessage),
    Notify(bool),
    Mute(&'static str),
    Extra(usize, bool),
    AllExtras(bool),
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
            Message::Notify(notify) => {
                self.notify = notify;
                self.muted = None;
            }
            Message::Mute(until) => {
                self.notify = false;
                self.muted = Some(until);
            }
            Message::Extra(index, on) => self.extras[index] = on,
            Message::AllExtras(on) => self.extras = [on; 3],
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
                .action("Unmute", cx.message(Message::Notify(true))),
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
            self.notify,
            "Notify me",
            MUTE.map(|until| menu_item(until).on_click(cx.message(Message::Mute(until)))),
        )
        .icon('\u{EA8F}')
        .on_change(cx.callback(Message::Notify));
        let extras = EXTRAS.iter().enumerate().map(|(index, &name)| {
            check_box(self.extras[index], name)
                .on_change(cx.callback(move |on| Message::Extra(index, on)))
        });
        let extras = column()
            .child(select_all(
                &self.extras,
                "All extras",
                cx.callback(Message::AllExtras),
            ))
            .child(column().padding_xy(28.0, 0.0).children(extras));
        let content = column()
            .padding(24.0)
            .spacing(20.0)
            .child(
                wrap_panel(24.0)
                    .child(
                        self.quantity
                            .view(&mut cx.child(|order: &Self| &order.quantity, Message::Quantity)),
                    )
                    .child(
                        self.delivery
                            .view(&mut cx.child(|order: &Self| &order.delivery, Message::Delivery)),
                    ),
            )
            .child(extras)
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
            .child(bars);
        scroll_view(content).into()
    }
}

impl Order {
    fn new() -> Self {
        Self {
            quantity: NumberBox::new("Quantity", 1.0, 1.0, 99.0),
            delivery: DatePicker::new("Delivery date"),
            notify: true,
            muted: None,
            extras: [false; 3],
            placed: false,
            dismissed_large: false,
        }
    }
}

fn main() -> Result<()> {
    Application::new("Controls")
        .size(560.0, 680.0)
        .run(Order::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    #[test]
    fn the_order_fields_wrap_and_the_commands_remain_reachable() {
        let ui = Harness::new(Order::new()).size(560.0, 680.0);
        let quantity = ui.find(Query::role(Role::Spinner));
        let date = ui.find(Query::role(Role::ComboBox));
        assert!(quantity.bounds().right <= date.bounds().left);

        let mut ui = ui.size(360.0, 240.0);
        assert!(ui.find(&quantity).bounds().bottom <= ui.find(&date).bounds().top);
        ui.wheel(Query::name("All extras"), -3.0);
        assert!(ui.find(Query::name("Place order")).is_visible());
    }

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

    #[test]
    fn all_extras_is_indeterminate_while_some_are_chosen() {
        let mut harness = Harness::new(Order::new());
        let all = || Query::name("All extras");
        let state = |harness: &Harness<Order>| {
            let all = harness.find(all());
            assert_eq!(all.role(), Some(Role::CheckBox));
            all.toggled()
        };
        assert_eq!(state(&harness), Some(Toggle::Off));
        harness.click(Query::name("Greeting card"));
        assert_eq!(state(&harness), Some(Toggle::Indeterminate));
        // Clicking an indeterminate box chooses every option, as WinUI's example does.
        harness.invoke(all());
        assert_eq!(state(&harness), Some(Toggle::On));
        assert_eq!(harness.component().extras, [true; 3]);
        harness.click(all());
        assert_eq!(state(&harness), Some(Toggle::Off));
        assert_eq!(harness.component().extras, [false; 3]);
    }
}
