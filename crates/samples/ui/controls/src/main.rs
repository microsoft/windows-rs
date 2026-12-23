#![windows_subsystem = "windows"]

//! WinUI controls that windows-ui does not provide, built in the application from its public
//! stacks, labels, popups, roles, and accessibility state.

mod date;
mod date_picker;
mod number_box;
mod select_all;
mod suggestions;

use date::Date;
use date_picker::*;
use number_box::*;
use select_all::*;
use suggestions::*;
use windows_ui::*;

const MUTE: [&str; 3] = ["For 1 hour", "Until tomorrow", "Until I turn it back on"];
const EXTRAS: [&str; 3] = ["Gift wrap", "Greeting card", "Printed receipt"];

struct Order {
    product: Suggestions,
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
    Product(SuggestionMessage),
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
            Message::Product(message) => {
                if matches!(
                    message,
                    SuggestionMessage::Edit(_) | SuggestionMessage::Finish(Some(_))
                ) {
                    self.placed = false;
                }
                self.product
                    .update(message, &mut cx.child(Message::Product));
            }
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
        column()
            .padding(24.0)
            .spacing(20.0)
            .child(
                self.product
                    .view(&mut cx.child(|order: &Self| &order.product, Message::Product)),
            )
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
            .child(bars)
            .into()
    }
}

impl Order {
    fn new() -> Self {
        Self {
            product: Suggestions::new("Product", &["Notebook", "Pencil", "Pen", "Ruler"]),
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
    fn focusing_product_does_not_clear_the_order_confirmation() {
        let mut order = Order::new();
        order.delivery.date = Some(Date::today());
        let mut ui = Harness::new(order);
        ui.click(Query::name("Place order"));
        assert!(ui.component().placed);
        ui.click(Query::name("Product").and(Query::role(Role::Edit)));
        assert!(ui.component().placed);
        ui.type_text("p");
        assert!(!ui.component().placed);
    }

    #[test]
    fn winui_suggestions_preview_without_leaving_the_edit() {
        let mut ui = Harness::new(Order::new());
        let field = ui.find(Query::name("Product").and(Query::role(Role::Edit)));
        ui.focus(&field);
        ui.type_text("pe");
        let pencil = ui.find(Query::name("Pencil").and(Query::role(Role::ListItem)));
        assert_eq!(ui.find(&pencil).selected(), Some(false));
        ui.key(VirtualKey::Down);
        assert!(ui.find(&field).is_focused());
        assert_eq!(ui.find(&field).text(), Some("Pencil"));
        assert_eq!(ui.find(&pencil).selected(), Some(true));
        ui.key(VirtualKey::Up);
        assert_eq!(ui.find(&field).text(), Some("pe"));
        ui.key(VirtualKey::Up);
        assert_eq!(ui.find(&field).text(), Some("Pen"));
        ui.key(VirtualKey::Escape);
        assert!(ui.try_find(&pencil).is_none());
        assert_eq!(ui.find(&field).text(), Some("pe"));
        assert!(ui.find(&field).is_focused());
    }

    #[test]
    fn winui_canceling_a_preview_restores_the_query_but_not_its_undo_history() {
        for preview in [false, true] {
            let mut ui = Harness::new(Order::new());
            ui.focus(Query::name("Product").and(Query::role(Role::Edit)));
            ui.type_text("p");
            if preview {
                ui.key(VirtualKey::Down);
                ui.key(VirtualKey::Escape);
            }
            ui.key(Shortcut::new(VirtualKey::Letter(b'Z')).ctrl());
            assert_eq!(
                ui.focused().unwrap().text(),
                Some(if preview { "p" } else { "" })
            );
        }
    }

    #[test]
    fn winui_clicking_in_the_query_keeps_suggestions_and_moves_the_caret() {
        let mut ui = Harness::new(Order::new());
        let field = ui.find(Query::name("Product").and(Query::role(Role::Edit)));
        ui.focus(&field);
        ui.type_text("pe");
        ui.key(VirtualKey::Down);
        let bounds = field.bounds();
        let point = Vector2::new(bounds.left + 24.0, bounds.top + bounds.height() / 2.0);
        ui.pointer(Pointer::Down(point, 1));
        ui.pointer(Pointer::Up(point));
        ui.find(Query::name("Pencil").and(Query::role(Role::ListItem)));
        let selection = ui.find(&field).selection().unwrap();
        assert!(selection.is_empty() && (1.."Pencil".len()).contains(&selection.start));
    }

    #[test]
    fn winui_clicking_elsewhere_keeps_the_preview_and_activates_the_target() {
        let mut ui = Harness::new(Order::new());
        let field = ui.find(Query::name("Product").and(Query::role(Role::Edit)));
        ui.focus(&field);
        ui.type_text("pe");
        ui.key(VirtualKey::Down);
        assert_eq!(ui.find(&field).text(), Some("Pencil"));
        ui.click(Query::name("Gift wrap"));
        assert!(ui.component().extras[0]);
        assert_eq!(ui.find(&field).text(), Some("Pencil"));
        assert!(ui.try_find(Query::role(Role::ListItem)).is_none());
    }

    #[test]
    fn winui_tab_leaves_the_open_suggestions() {
        let mut ui = Harness::new(Order::new());
        ui.focus(Query::name("Product").and(Query::role(Role::Edit)));
        ui.type_text("pe");
        ui.find(Query::role(Role::ListItem).and(Query::name("Pen")));
        ui.key(VirtualKey::Down);
        assert_eq!(ui.focused().unwrap().text(), Some("Pencil"));
        ui.key(VirtualKey::Tab);
        assert!(
            ui.find(Query::name("Quantity").and(Query::role(Role::Edit)))
                .is_focused()
        );
        assert_eq!(
            ui.find(Query::name("Product").and(Query::role(Role::Edit)))
                .text(),
            Some("pe")
        );
        assert!(ui.try_find(Query::role(Role::ListItem)).is_none());
    }

    #[test]
    fn choosing_a_suggestion_by_pointer_or_enter_keeps_the_editable_value() {
        for pointer in [false, true] {
            let mut ui = Harness::new(Order::new());
            let field = ui.find(Query::name("Product").and(Query::role(Role::Edit)));
            ui.focus(&field);
            ui.type_text("pe");
            if pointer {
                ui.click(Query::role(Role::ListItem).and(Query::name("Pencil")));
            } else {
                ui.key(VirtualKey::Down);
                ui.key(VirtualKey::Enter);
            }
            assert!(ui.try_find(Query::role(Role::ListItem)).is_none());
            assert_eq!(ui.find(&field).text(), Some("Pencil"));
            ui.type_text("s");
            assert_eq!(ui.find(&field).text(), Some("Pencils"));
        }
    }

    #[test]
    fn a_draft_commits_when_focus_moves_to_another_control() {
        let mut harness = Harness::new(Order::new());
        let large = Query::matching("the large order bar", |found| {
            found.name().starts_with("Large order.")
        });
        harness.click(Query::name("Quantity").and(Query::role(Role::Edit)));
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
