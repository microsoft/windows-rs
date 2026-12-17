#![windows_subsystem = "windows"]

mod card;
mod game;

use card::Mark;
use game::*;
use windows_ui::*;

const FELT: Color = Color::rgb(20, 100, 60);
const SLOT_TEXT: Color = Color::rgb(220, 230, 220);

const THEME: Theme = Theme {
    light: Palette::DARK,
    dark: Palette::DARK,
    metrics: Metrics::STANDARD,
};

/// Places each child of the board at its design position times `scale`, at its own size. Later
/// children are drawn over earlier ones and take the press where they overlap.
struct Board {
    scale: f32,
    positions: Vec<(f32, f32)>,
}

impl Layout for Board {
    fn measure(&self, _: f32, children: &mut Measure) -> Vector2 {
        for index in 0..children.len() {
            children.measure(index, f32::INFINITY);
        }
        Vector2::new(BOARD_W, BOARD_H) * self.scale
    }

    fn arrange(&self, _: Vector2, children: &mut Arrange) {
        for (index, &(x, y)) in self.positions.iter().enumerate() {
            let size = children.desired(index);
            let (x, y) = (x * self.scale, y * self.scale);
            children.place(index, Rect::from_xywh(x, y, size.x, size.y));
        }
    }
}

/// The scale that fits the whole board in `size`, as a viewbox would.
fn fit(size: Vector2) -> f32 {
    (size.x / BOARD_W).min(size.y / BOARD_H)
}

#[derive(Clone)]
enum Message {
    Click(Click),
    NewGame,
}

struct Solitaire {
    game: Game,
}

impl Solitaire {
    fn new(seed: u64) -> Self {
        Self {
            game: Game::new(seed),
        }
    }

    fn board(&self, scale: f32, cx: &ViewContext<Self>) -> Element {
        let game = &self.game;
        let click = |click| cx.message(Message::Click(click));
        let mut positions = Vec::new();
        let mut children: Vec<Element> = Vec::new();
        let mut add = |key: u64, x: f32, y: f32, element: Stack| {
            positions.push((x, y));
            children.push(element.key(key).into());
        };

        if game.stock.is_empty() {
            let (glyph, name) = if game.waste.is_empty() {
                ("\u{B7}", "Empty stock")
            } else {
                ("\u{21BB}", "Recycle waste")
            };
            add(
                100,
                pile_x(0),
                TOP_ROW_Y,
                card::slot(scale, glyph, SLOT_TEXT, name, click(Click::Stock)),
            );
        }
        if game.waste.is_empty() {
            add(
                101,
                pile_x(1),
                TOP_ROW_Y,
                card::slot(
                    scale,
                    "\u{B7}",
                    SLOT_TEXT,
                    "Empty waste",
                    click(Click::Waste),
                ),
            );
        }
        for (f, foundation) in game.foundations.iter().enumerate() {
            if foundation.is_empty() {
                let suit = Suit::all()[f];
                let color = if suit.is_red() {
                    Color::rgb(180, 120, 120)
                } else {
                    Color::rgb(180, 180, 180)
                };
                let name = format!("Empty {} foundation", suit.name());
                add(
                    110 + f as u64,
                    foundation_x(f),
                    TOP_ROW_Y,
                    card::slot(
                        scale,
                        suit.symbol(),
                        color,
                        &name,
                        click(Click::Foundation(f)),
                    ),
                );
            }
        }
        for (p, pile) in game.tableau.iter().enumerate() {
            if pile.is_empty() {
                let name = format!("Empty pile {}", p + 1);
                add(
                    120 + p as u64,
                    pile_x(p),
                    TABLEAU_Y,
                    card::slot(
                        scale,
                        "K",
                        Color::rgb(180, 200, 180),
                        &name,
                        click(Click::Tableau(p, 0)),
                    ),
                );
            }
        }

        for placement in board_cards(game) {
            let on_click = (!placement.covered).then(|| click(placement.click));
            let element = if !placement.face_up {
                let back = card::back(scale, on_click);
                if placement.click == Click::Stock && !placement.covered {
                    back.name("Stock")
                } else {
                    back
                }
            } else {
                let mark = if placement.failed {
                    Mark::Failed
                } else if placement.highlighted {
                    Mark::Moved
                } else {
                    Mark::None
                };
                card::face(scale, placement.card, mark, on_click)
            };
            add(card_key(placement.card), placement.x, placement.y, element);
        }

        panel(Board { scale, positions }).children(children).into()
    }
}

impl Component for Solitaire {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Click(click) => self.game = handle_click(&self.game, click),
            Message::NewGame => self.game = Game::new(current_seed()),
        }
    }

    fn theme(&self) -> &Theme {
        &THEME
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let header = row()
            .spacing(12.0)
            .padding_xy(12.0, 8.0)
            .align(Align::Center)
            .child(button("New Game").on_click(cx.message(Message::NewGame)))
            .child(label(status_line(&self.game)).live(Politeness::Polite));
        column()
            .height(Length::Fill(1.0))
            .style(Style::new().fill(FELT))
            .child(header)
            .child(
                cx.responsive(|this: &Self, size, cx| {
                    column()
                        .align(Align::Center)
                        .child(this.board(fit(size), cx))
                        .into()
                })
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0)),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Solitaire")
        .size(BOARD_W + 40.0, BOARD_H + 60.0)
        .run(Solitaire::new(current_seed()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn card(rank: u8, suit: Suit) -> Card {
        Card { rank, suit }
    }

    fn buttons(harness: &Harness<Solitaire>) -> Vec<String> {
        let button = Query::matching("a button", |found| found.role() == Some(Role::Button));
        harness
            .find_all(&button)
            .into_iter()
            .map(|found| found.name().to_string())
            .collect()
    }

    #[test]
    fn only_the_cards_a_click_can_move_are_buttons() {
        let harness = Harness::new(Solitaire::new(42));
        let game = &harness.component().game;
        let mut expected = vec!["New Game".to_string(), "Stock".to_string()];
        expected.push("Empty waste".to_string());
        expected.extend(Suit::all().map(|suit| format!("Empty {} foundation", suit.name())));
        expected.extend(game.tableau.iter().map(|pile| pile.last().unwrap().name()));
        let mut found = buttons(&harness);
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn the_stock_turns_its_top_card_onto_the_waste() {
        let mut harness = Harness::new(Solitaire::new(42));
        let top = *harness.component().game.stock.last().unwrap();
        harness.click(Query::name("Stock"));
        assert_eq!(harness.component().game.waste, vec![top]);
        harness.find(Query::name(&top.name()));
        assert!(harness.try_find(Query::name("Empty waste")).is_none());
        harness.find(Query::name("Moves: 1    Stock: 23    Waste: 1"));
    }

    #[test]
    fn the_board_scales_to_fit_the_window() {
        let harness = Harness::new(Solitaire::new(42));
        let header = harness.find(Query::name("New Game")).bounds().bottom;
        let stock = harness.find(Query::name("Stock")).bounds();
        let scale = fit(Vector2::new(800.0, 600.0 - header - 8.0));
        assert!((stock.width() - CARD_W * scale).abs() < 1.0);

        // A window twice as tall and wide fits a board twice the size of the room below the
        // header, and a press still reaches the scaled card.
        let mut harness = harness.size(1600.0, 1200.0);
        let larger = harness.find(Query::name("Stock")).bounds();
        let scale = fit(Vector2::new(1600.0, 1200.0 - header - 8.0));
        assert!((larger.width() - CARD_W * scale).abs() < 1.0);
        assert!(larger.width() > stock.width() * 1.9);
        harness.click(Query::name("Stock"));
        assert_eq!(harness.component().game.waste.len(), 1);
    }

    #[test]
    fn a_press_takes_the_card_drawn_over_the_others() {
        let mut game = Game::new(1);
        game.tableau = std::array::from_fn(|_| Vec::new());
        game.face_up = [0; PILES];
        game.stock.clear();
        game.tableau[0] = vec![
            card(9, Suit::Diamonds),
            card(8, Suit::Clubs),
            card(7, Suit::Hearts),
        ];
        game.tableau[1] = vec![card(9, Suit::Hearts)];
        game.tableau[2] = vec![card(8, Suit::Spades)];
        let mut harness = Harness::new(Solitaire { game });

        // Most of the eight is under the seven, so the press lands on the strip that shows.
        harness.click(Query::name("8 of clubs"));
        let game = &harness.component().game;
        assert_eq!(game.tableau[0], vec![card(9, Suit::Diamonds)]);
        assert_eq!(
            game.tableau[1],
            vec![
                card(9, Suit::Hearts),
                card(8, Suit::Clubs),
                card(7, Suit::Hearts)
            ]
        );

        // The seven is drawn over the eight, so a press on it moves the seven alone.
        harness.click(Query::name("7 of hearts"));
        let game = &harness.component().game;
        assert_eq!(
            game.tableau[1],
            vec![card(9, Suit::Hearts), card(8, Suit::Clubs)]
        );
        assert_eq!(
            game.tableau[2],
            vec![card(8, Suit::Spades), card(7, Suit::Hearts)]
        );
    }
}
