//! Controls that windows-ui does not provide, built from its public stacks, fields, popups,
//! drawings, and roles. A control that keeps state of its own, such as a draft or an open popup,
//! is a component the application holds as a field. The others are functions.

use super::*;

mod chip;
mod date;
mod date_picker;
mod number_box;
mod progress_ring;
mod search_box;

pub use chip::*;
pub use date::*;
pub use date_picker::*;
pub use number_box::*;
pub use progress_ring::*;
pub use search_box::*;

const TOPPINGS: [&str; 12] = [
    "Cheese",
    "Olives",
    "Peppers",
    "Basil",
    "Mushrooms",
    "Onions",
    "Pineapple",
    "Spinach",
    "Tomatoes",
    "Garlic",
    "Jalapenos",
    "Artichokes",
];

pub fn number_box_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let boxes = wrap_panel(24.0)
        .child(
            gallery
                .quantity
                .view(&mut cx.child(|g: &Gallery| &g.quantity, Message::Quantity)),
        )
        .child(
            gallery
                .weight
                .view(&mut cx.child(|g: &Gallery| &g.weight, Message::Weight)),
        );
    let (quantity, weight) = (gallery.quantity.value, gallery.weight.value);
    let total = label(format!("{quantity} at {weight} kg each"));
    cards([card("Whole numbers and tenths").child(boxes).child(total)])
}

pub fn date_picker_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let picker = gallery
        .delivery
        .view(&mut cx.child(|g: &Gallery| &g.delivery, Message::Delivery));
    let chosen = match gallery.delivery.date {
        Some(date) if date < Date::today() => format!("{} is in the past", date.long()),
        Some(date) => format!("Delivered on {}", date.long()),
        None => "No date chosen".to_string(),
    };
    cards([card("Delivery").child(picker).child(label(chosen))])
}

pub fn search_box_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let search = gallery
        .search
        .view(&mut cx.child(|g: &Gallery| &g.search, Message::Search));
    let text = gallery.search.text.to_lowercase();
    let found: Vec<_> = TOPPINGS
        .into_iter()
        .filter(|topping| topping.to_lowercase().contains(&text))
        .collect();
    let count = label(format!("{} of {} toppings", found.len(), TOPPINGS.len()))
        .color(Color::TextSecondary)
        .live(Politeness::Polite);
    cards([card("Toppings")
        .child(search)
        .child(count)
        .child(column().spacing(4.0).children(found))])
}

pub fn chips_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let chips = TOPPINGS.into_iter().enumerate().map(|(index, topping)| {
        chip(gallery.toppings.contains(&index), topping)
            .on_click(cx.callback(move |()| Message::Topping(index)))
    });
    let chips = column()
        .roving(Roving::Focus)
        .child(wrap_panel(8.0).children(chips));
    let chosen = format!("{} chosen", gallery.toppings.len());
    cards([card("Toppings").child(chips).child(label(chosen))])
}

pub fn progress_ring_page(gallery: &Gallery, cx: &ViewContext<Gallery>) -> Element {
    let rings = [16.0, 32.0, 64.0].map(|size| progress_ring(size).name("Working"));
    // The row keeps its height, so the page holds still when the rings go.
    let rings = row()
        .spacing(24.0)
        .align(Align::Center)
        .min_height(64.0)
        .children(gallery.working.then_some(rings).into_iter().flatten());
    cards([card("Three sizes")
        .child(toggle_switch(gallery.working, "Working").on_change(cx.callback(Message::Working)))
        .child(rings)])
}
