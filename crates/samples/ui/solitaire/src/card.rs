use crate::game::*;
use windows_ui::*;

const RED: Color = Color::rgb(192, 0, 32);
const BLACK: Color = Color::rgb(20, 20, 20);

/// How a face-up card shows the result of the last click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    Moved,
    Failed,
}

/// A card-sized stack. Covered cards have no click handler, so they take no input, focus, or
/// role, and presses fall through to the card above them.
fn shape(fill: Color, stroke: Color, on_click: Option<Callback<()>>) -> Stack {
    let shape = column()
        .width(Length::Fixed(CARD_W))
        .height(Length::Fixed(CARD_H))
        .corner_radius(4.0)
        .style(Style::new().fill(fill).stroke(stroke));
    match on_click {
        Some(on_click) => shape.on_click(on_click),
        None => shape,
    }
}

pub fn face(card: Card, mark: Mark, on_click: Option<Callback<()>>) -> Stack {
    let color = if card.is_red() { RED } else { BLACK };
    let (fill, stroke) = match mark {
        Mark::None => (Color::rgb(255, 255, 255), Color::rgb(180, 180, 180)),
        Mark::Moved => (Color::rgb(220, 245, 220), Color::rgb(180, 180, 180)),
        Mark::Failed => (Color::rgb(255, 220, 220), Color::rgb(220, 80, 80)),
    };
    shape(fill, stroke, on_click)
        .padding_xy(4.0, 3.0)
        .name(card.name())
        .child(label(card.label()).size(13.0).color(color))
        .child(
            column()
                .height(Length::Fill(1.0))
                .align(Align::Center)
                .justify(Align::Center)
                .child(label(card.suit.symbol()).size(22.0).color(color)),
        )
}

pub fn back(on_click: Option<Callback<()>>) -> Stack {
    shape(Color::rgb(40, 80, 160), Color::rgb(30, 60, 130), on_click)
        .padding(5.0)
        .child(
            column()
                .height(Length::Fill(1.0))
                .corner_radius(2.0)
                .style(Style::new().fill(Color::rgb(60, 105, 190))),
        )
}

/// The outline of an empty pile, showing what it takes.
pub fn slot(glyph: &str, color: Color, name: &str, on_click: Callback<()>) -> Stack {
    shape(
        Color::Rgba(40, 90, 55, 180),
        Color::rgb(50, 110, 70),
        Some(on_click),
    )
    .align(Align::Center)
    .justify(Align::Center)
    .name(name)
    .child(label(glyph).size(18.0).color(color))
}
