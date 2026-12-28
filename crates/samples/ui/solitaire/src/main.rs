#![windows_subsystem = "windows"]

mod card;
mod game;
mod motion;

use card::Mark;
use game::*;
use motion::*;
use std::collections::HashMap;
use std::time::Instant;
use windows_ui::*;

const HEADER_PADDING: f32 = 4.0;
const SLOT_TEXT: Color = Color::rgb(220, 230, 220);

const THEME: Theme = Theme {
    appearance: Appearance::Dark,
    dark: Palette {
        background: Rgba::from_rgb8(20, 100, 60),
        ..Palette::DARK
    },
    ..Theme::FLUENT
};

/// Fills the play area and places each child of the board at its design position times `scale`,
/// at its own size, with the board centered across the top. A child that is sliding is placed
/// where its motion is at the window's clock, arranged again each frame until it arrives. Later
/// children are drawn over earlier ones and take the press where they overlap. The panel clips
/// its children, so it covers the whole area a card can be dragged over, not only the board.
struct Board {
    size: Vector2,
    scale: f32,
    positions: Vec<((f32, f32), Option<Motion>)>,
}

impl Layout for Board {
    type Child = ();

    fn measure(&mut self, _: f32, children: &mut Measure) -> Vector2 {
        for index in 0..children.len() {
            children.measure(index, f32::INFINITY);
        }
        self.size
    }

    fn arrange(&mut self, _: Vector2, children: &mut Arrange) {
        let left = (self.size.x - BOARD_W * self.scale) / 2.0;
        let now = children.now();
        for (index, &(place, motion)) in self.positions.iter().enumerate() {
            let drawn = motion
                .filter(|_| children.animate())
                .and_then(|m| m.at(now));
            if drawn.is_some() {
                children.request_frame();
            }
            let (x, y) = drawn.unwrap_or(place);
            let size = children.desired(index);
            let (x, y) = (left + x * self.scale, y * self.scale);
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
    Drag(Grip, Drag),
    NewGame,
}

/// The card a drag started on: what it carries, its key, and its place on the board and at what
/// scale, so the drag's pixels can be turned into board units.
#[derive(Clone, Copy)]
struct Grip {
    source: Source,
    key: u64,
    x: f32,
    y: f32,
    scale: f32,
}

/// Cards following the pointer, in board units: where the press was, how far from its place each
/// card was drawn when the drag started (a sliding card is drawn short of it), and how far the
/// pointer has moved since.
struct Dragging {
    source: Source,
    press: (f32, f32),
    lifts: HashMap<u64, (f32, f32)>,
    moved: (f32, f32),
}

struct Solitaire {
    game: Game,
    dragging: Option<Dragging>,
    motions: Motions,
}

impl Solitaire {
    fn new(seed: u64) -> Self {
        Self::from(Game::new(seed))
    }

    fn from(game: Game) -> Self {
        Self {
            game,
            dragging: None,
            motions: Motions::default(),
        }
    }

    /// Where a card is drawn while it follows the pointer, in board units.
    fn carried(&self, placement: &BoardCard) -> Option<(f32, f32)> {
        drag_source(placement.click).filter(|_| !placement.covered)?;
        let dragging = self
            .dragging
            .as_ref()
            .filter(|dragging| carries(dragging.source, placement.click))?;
        let lift = dragging.lifts.get(&card_key(placement.card));
        let (dx, dy) = lift.copied().unwrap_or_default();
        Some((
            placement.x + dx + dragging.moved.0,
            placement.y + dy + dragging.moved.1,
        ))
    }

    /// Where each card is drawn at `now`, by key.
    fn drawn(&self, now: Instant) -> HashMap<u64, (f32, f32)> {
        board_cards(&self.game)
            .into_iter()
            .map(|placement| {
                let key = card_key(placement.card);
                let place = (placement.x, placement.y);
                let drawn = self.carried(&placement);
                (
                    key,
                    drawn.unwrap_or_else(|| self.motions.drawn(key, place, now)),
                )
            })
            .collect()
    }

    fn drag(&mut self, grip: Grip, drag: Drag, now: Instant) {
        let moved = (drag.dx / grip.scale, drag.dy / grip.scale);
        match drag.phase {
            // At the start the card is still where it was presented, so where it is drawn and
            // the distance moved give the press point. A sliding card is drawn short of its place.
            DragPhase::Start => {
                let (x, y) = self.motions.drawn(grip.key, (grip.x, grip.y), now);
                let lifts = board_cards(&self.game)
                    .into_iter()
                    .filter(|placement| {
                        drag_source(placement.click).is_some()
                            && !placement.covered
                            && carries(grip.source, placement.click)
                    })
                    .map(|placement| {
                        let key = card_key(placement.card);
                        let place = (placement.x, placement.y);
                        let (x, y) = self.motions.drawn(key, place, now);
                        (key, (x - place.0, y - place.1))
                    })
                    .collect();
                self.dragging = Some(Dragging {
                    source: grip.source,
                    press: (
                        x + (drag.x - drag.dx) / grip.scale,
                        y + (drag.y - drag.dy) / grip.scale,
                    ),
                    lifts,
                    moved,
                });
            }
            DragPhase::Move => {
                if let Some(dragging) = &mut self.dragging {
                    dragging.moved = moved;
                }
            }
            DragPhase::End => {
                if let Some(dragging) = self.dragging.take() {
                    let (x, y) = (dragging.press.0 + moved.0, dragging.press.1 + moved.1);
                    if let Some(game) = drop_cards(&self.game, dragging.source, x, y) {
                        self.game = game;
                    }
                }
            }
            DragPhase::Cancel => self.dragging = None,
        }
    }

    fn board(&self, size: Vector2, cx: &ViewContext<Self>) -> Element {
        let scale = fit(size);
        let game = &self.game;
        let click = |click| cx.message(Message::Click(click));
        let mut positions = Vec::new();
        let mut children: Vec<Element> = Vec::new();
        let mut add = |key: u64, x: f32, y: f32, element: Stack| {
            positions.push(((x, y), self.motions.get(key)));
            children.push(element.key(key).into());
        };
        // Cards being dragged follow the pointer at once and are drawn over the rest; once
        // dropped, they slide from where they were drawn to their pile.
        let mut carried = Vec::new();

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
            let mut element = if !placement.face_up {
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
            if let Some(source) = drag_source(placement.click).filter(|_| !placement.covered) {
                let grip = Grip {
                    source,
                    key: card_key(placement.card),
                    x: placement.x,
                    y: placement.y,
                    scale,
                };
                element = element.on_drag(cx.callback(move |drag| Message::Drag(grip, drag)));
                if let Some(at) = self.carried(&placement) {
                    carried.push((card_key(placement.card), at, element));
                    continue;
                }
            }
            add(card_key(placement.card), placement.x, placement.y, element);
        }
        for (key, at, element) in carried {
            positions.push((at, None));
            children.push(element.key(key).into());
        }

        panel(Board {
            size,
            scale,
            positions,
        })
        .children(children)
        .into()
    }
}

impl Component for Solitaire {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        // Without animation the board places cards at once, so nothing is sliding, including
        // motions recorded before animation turned off.
        if !cx.animate() {
            self.motions = Motions::default();
        }
        // Cards whose place changes slide there from where they are drawn now.
        let now = cx.now();
        let drawn = self.drawn(now);
        match message {
            // A click from the keyboard can arrive during a drag. It changes the game the drag's
            // source refers to, so it ends the drag.
            Message::Click(click) => {
                self.game = handle_click(&self.game, click);
                self.dragging = None;
            }
            Message::Drag(grip, drag) => self.drag(grip, drag, now),
            Message::NewGame => {
                self.game = Game::new(current_seed());
                self.dragging = None;
            }
        }
        if !cx.animate() {
            return;
        }
        let places = board_cards(&self.game)
            .into_iter()
            .filter(|placement| self.carried(placement).is_none())
            .map(|placement| (card_key(placement.card), (placement.x, placement.y)))
            .collect::<Vec<_>>();
        self.motions.follow(&drawn, places, now);
    }

    fn theme(&self) -> &Theme {
        &THEME
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let header = row()
            .spacing(12.0)
            .padding_xy(12.0, HEADER_PADDING)
            .align(Align::Center)
            .child(button("New Game").on_click(cx.message(Message::NewGame)))
            .child(
                label(status_line(&self.game))
                    .width(Length::Fill(1.0))
                    .wrap()
                    .live(Politeness::Polite),
            );
        window(cx.responsive(|this: &Self, size, cx| this.board(size, cx)))
            .title_bar(header)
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

    #[test]
    fn status_fits_beside_the_caption_buttons() {
        let mut won = Game::new(1);
        won.tableau = std::array::from_fn(|_| Vec::new());
        won.face_up = [0; PILES];
        won.stock.clear();
        won.foundations = Suit::all().map(|suit| (1..=13).map(|rank| card(rank, suit)).collect());
        for game in [Game::new(42), won] {
            let status = status_line(&game);
            let ui = Harness::new(Solitaire::from(game)).size(360.0, 602.0);
            let bounds = ui.find(Query::name(&status)).bounds();
            assert!(bounds.bottom <= ui.find(Query::name("Empty waste")).bounds().top);
            ui.assert_labels_fit();
        }
    }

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
        let header = harness.find(Query::name("New Game")).bounds().bottom + HEADER_PADDING;
        let stock = harness.find(Query::name("Stock")).bounds();
        let scale = fit(Vector2::new(800.0, 600.0 - header));
        assert!((stock.width() - CARD_W * scale).abs() < 1.0);

        // A window twice as tall and wide fits a board twice the size of the room below the
        // header, and a press still reaches the scaled card.
        let mut harness = harness.size(1600.0, 1200.0);
        let larger = harness.find(Query::name("Stock")).bounds();
        let scale = fit(Vector2::new(1600.0, 1200.0 - header));
        assert!((larger.width() - CARD_W * scale).abs() < 1.0);
        assert!(larger.width() > stock.width() * 1.9);
        harness.click(Query::name("Stock"));
        assert_eq!(harness.component().game.waste.len(), 1);
    }

    /// Two face-up piles and a lone card: nine, eight, seven; nine; eight.
    fn piles() -> Game {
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
        game
    }

    /// The board's scale in a window of `width` by `height`, below the header.
    fn scale(harness: &Harness<Solitaire>, width: f32, height: f32) -> f32 {
        let header = harness.find(Query::name("New Game")).bounds().bottom;
        fit(Vector2::new(width, height - header - HEADER_PADDING))
    }

    fn top_left(harness: &Harness<Solitaire>, name: &str) -> (f32, f32) {
        let bounds = harness.find(Query::name(name)).bounds();
        (bounds.left, bounds.top)
    }

    #[test]
    fn dragging_a_card_carries_the_cards_on_it_to_another_pile() {
        let mut harness = Harness::new(Solitaire::from(piles()));
        let nine = top_left(&harness, "9 of hearts");
        harness.drag(Query::name("8 of clubs"), Query::name("9 of hearts"));
        let game = &harness.component().game;
        assert_eq!(
            game.tableau[1],
            vec![
                card(9, Suit::Hearts),
                card(8, Suit::Clubs),
                card(7, Suit::Hearts)
            ]
        );
        assert_eq!(game.moves, 1);
        assert!(harness.component().dragging.is_none());
        let eight = top_left(&harness, "8 of clubs");
        assert_eq!(eight.0, nine.0);
        assert!(eight.1 > nine.1);
    }

    #[test]
    fn the_waste_and_foundation_tops_drag_between_columns() {
        let mut game = piles();
        let (ace, two, three) = (
            card(1, Suit::Hearts),
            card(2, Suit::Hearts),
            card(3, Suit::Clubs),
        );
        game.waste = vec![two];
        game.tableau[3] = vec![three];
        // The hearts foundation is above the fifth pile, so the ace goes straight up.
        game.tableau[4] = vec![ace];
        let mut harness = Harness::new(Solitaire::from(game));
        harness.drag(
            Query::name(&ace.name()),
            Query::name("Empty hearts foundation"),
        );
        assert!(harness.component().game.tableau[4].is_empty());
        harness.drag(Query::name(&two.name()), Query::name(&ace.name()));
        {
            let game = &harness.component().game;
            assert_eq!(game.foundations[1], vec![ace, two]);
            assert!(game.waste.is_empty());
        }

        harness.drag(Query::name(&two.name()), Query::name(&three.name()));
        let game = &harness.component().game;
        assert_eq!(game.foundations[1], vec![ace]);
        assert_eq!(game.tableau[3], vec![three, two]);
        assert_eq!(game.moves, 3);
    }

    #[test]
    fn the_stock_does_not_drag() {
        let mut game = piles();
        let six = card(6, Suit::Clubs);
        game.stock = vec![card(13, Suit::Spades)];
        game.waste = vec![six];
        let mut harness = Harness::new(Solitaire::from(game));
        harness.drag(Query::name("Stock"), Query::name("7 of hearts"));
        let game = &harness.component().game;
        assert_eq!(game.waste, vec![six]);
        assert_eq!(game.stock.len(), 1);
        assert_eq!(game.moves, 0);
    }

    #[test]
    fn a_card_dragged_beside_the_board_stays_in_view() {
        // A wide window leaves felt on both sides of the board.
        let mut harness = Harness::new(Solitaire::from(piles())).size(1600.0, 600.0);
        let eight = harness.find(Query::name("8 of spades")).bounds();
        let scale = scale(&harness, 1600.0, 600.0);
        let grip = Grip {
            source: Source::Tableau(2, 0),
            key: card_key(card(8, Suit::Spades)),
            x: pile_x(2),
            y: TABLEAU_Y,
            scale,
        };
        let drag = |phase, dx: f32| Drag {
            phase,
            x: 10.0 + dx,
            y: 10.0,
            width: eight.width(),
            height: eight.height(),
            dx,
            dy: 0.0,
            start_width: eight.width(),
            start_height: eight.height(),
            clicks: 1,
            fit: None,
        };
        let left = (1600.0 - BOARD_W * scale) / 2.0;
        assert!((eight.left - left - pile_x(2) * scale).abs() < 1.0);
        let dx = 1500.0 - eight.right;
        harness.send(Message::Drag(grip, drag(DragPhase::Start, 5.0)));
        harness.send(Message::Drag(grip, drag(DragPhase::Move, dx)));
        let found = harness.find(Query::name("8 of spades"));
        assert!((found.bounds().right - 1500.0).abs() < 1.0);
        assert!(found.is_visible());

        // Nothing out there takes the card, so it goes back.
        harness.send(Message::Drag(grip, drag(DragPhase::End, dx)));
        assert_eq!(harness.component().game.tableau, piles().tableau);
        assert_eq!(harness.find(Query::name("8 of spades")).bounds(), eight);
    }

    #[test]
    fn a_click_during_a_drag_ends_it() {
        let mut game = piles();
        let (six, five) = (card(6, Suit::Clubs), card(5, Suit::Hearts));
        game.waste = vec![five, six];
        let mut harness = Harness::new(Solitaire::from(game));
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Waste,
            key: card_key(six),
            x: pile_x(1),
            y: TOP_ROW_Y,
            scale,
        };
        // To the first pile, where the six goes and then the five would.
        let (dx, dy) = (
            (pile_x(0) - pile_x(1)) * scale,
            (TABLEAU_Y + 2.0 * CARD_H - TOP_ROW_Y) * scale,
        );
        let drag = |phase| Drag {
            phase,
            x: 10.0 + dx,
            y: 10.0 + dy,
            width: CARD_W * scale,
            height: CARD_H * scale,
            dx,
            dy,
            start_width: CARD_W * scale,
            start_height: CARD_H * scale,
            clicks: 1,
            fit: None,
        };
        harness.send(Message::Drag(grip, drag(DragPhase::Start)));

        // Enter on the dragged six, which the press focused, moves it onto the seven. The five
        // is now the waste top and must not be dragged or dropped in its place.
        harness.send(Message::Click(Click::Waste));
        assert_eq!(harness.component().game.tableau[0].last(), Some(&six));
        assert!(harness.component().dragging.is_none());
        let five_at = top_left(&harness, &five.name());
        harness.send(Message::Drag(grip, drag(DragPhase::Move)));
        assert_eq!(top_left(&harness, &five.name()), five_at);
        let game = harness.component().game.clone();
        harness.send(Message::Drag(grip, drag(DragPhase::End)));
        assert_eq!(harness.component().game, game);
    }

    #[test]
    fn a_refused_drop_puts_the_cards_back() {
        let mut harness = Harness::new(Solitaire::from(piles()));
        let before = [
            top_left(&harness, "8 of clubs"),
            top_left(&harness, "7 of hearts"),
        ];
        harness.drag(Query::name("8 of clubs"), Query::name("8 of spades"));
        let game = &harness.component().game;
        assert_eq!(game.tableau, piles().tableau);
        assert_eq!(game.moves, 0);
        assert!(harness.component().dragging.is_none());
        let after = [
            top_left(&harness, "8 of clubs"),
            top_left(&harness, "7 of hearts"),
        ];
        assert_eq!(after, before);
    }

    #[test]
    fn dragged_cards_follow_the_pointer_over_the_others_until_cancelled() {
        let mut harness = Harness::new(Solitaire::from(piles()));
        let home = [
            top_left(&harness, "8 of clubs"),
            top_left(&harness, "7 of hearts"),
        ];
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Tableau(0, 1),
            key: card_key(card(8, Suit::Clubs)),
            x: pile_x(0),
            y: TABLEAU_Y + FACE_UP_OFFSET,
            scale,
        };
        // Exactly over the nine of hearts, which comes after it in the board's children.
        let (dx, dy) = ((pile_x(1) - pile_x(0)) * scale, -FACE_UP_OFFSET * scale);
        let drag = |phase, dx: f32, dy: f32| Drag {
            phase,
            x: 10.0 + dx,
            y: 10.0 + dy,
            width: CARD_W * scale,
            height: CARD_H * scale,
            dx,
            dy,
            start_width: CARD_W * scale,
            start_height: CARD_H * scale,
            clicks: 1,
            fit: None,
        };
        harness.send(Message::Drag(grip, drag(DragPhase::Start, 5.0, 0.0)));
        harness.send(Message::Drag(grip, drag(DragPhase::Move, dx, dy)));
        let moved = |(x, y): (f32, f32)| (x + dx, y + dy);
        let follows = [
            top_left(&harness, "8 of clubs"),
            top_left(&harness, "7 of hearts"),
        ];
        for (follow, home) in follows.into_iter().zip(home) {
            let expected = moved(home);
            assert!((follow.0 - expected.0).abs() < 1.0 && (follow.1 - expected.1).abs() < 1.0);
        }
        // The seven, carried on the eight, is over the nine's center.
        assert_eq!(
            harness
                .covered_by(Query::name("9 of hearts"))
                .unwrap()
                .name(),
            "7 of hearts"
        );

        harness.send(Message::Drag(grip, drag(DragPhase::Cancel, dx, dy)));
        assert_eq!(harness.component().game.tableau, piles().tableau);
        let back = [
            top_left(&harness, "8 of clubs"),
            top_left(&harness, "7 of hearts"),
        ];
        assert_eq!(back, home);
    }

    #[test]
    fn a_refused_drop_slides_the_cards_back_from_where_they_were_dropped() {
        let mut harness = Harness::new(Solitaire::from(piles()));
        harness.set_animate(true);
        let home = top_left(&harness, "8 of clubs");
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Tableau(0, 1),
            key: card_key(card(8, Suit::Clubs)),
            x: pile_x(0),
            y: TABLEAU_Y + FACE_UP_OFFSET,
            scale,
        };
        // Down onto the felt below the piles, where nothing takes the cards.
        let dy = 200.0;
        let drag = |phase, dy: f32| Drag {
            phase,
            x: 10.0,
            y: 10.0 + dy,
            width: CARD_W * scale,
            height: CARD_H * scale,
            dx: 0.0,
            dy,
            start_width: CARD_W * scale,
            start_height: CARD_H * scale,
            clicks: 1,
            fit: None,
        };
        harness.send(Message::Drag(grip, drag(DragPhase::Start, 5.0)));
        harness.send(Message::Drag(grip, drag(DragPhase::Move, dy)));
        let dropped = top_left(&harness, "8 of clubs");
        assert!((dropped.1 - home.1 - dy).abs() < 1.0);

        // The cards start from where they were dropped, are part of the way back halfway, and
        // are home once the slide ends. The seven travels with the eight.
        harness.send(Message::Drag(grip, drag(DragPhase::End, dy)));
        assert_eq!(harness.component().game.tableau, piles().tableau);
        assert_eq!(top_left(&harness, "8 of clubs"), dropped);
        harness.advance(DURATION / 2);
        let halfway = top_left(&harness, "8 of clubs");
        assert!(halfway.1 > home.1 + 1.0 && halfway.1 < dropped.1 - dy / 2.0);
        let seven = top_left(&harness, "7 of hearts");
        assert!((seven.1 - halfway.1 - FACE_UP_OFFSET * scale).abs() < 1.0);
        harness.advance(DURATION / 2);
        assert_eq!(top_left(&harness, "8 of clubs"), home);
    }

    #[test]
    fn the_stock_slides_its_top_card_to_the_waste() {
        let mut harness = Harness::new(Solitaire::new(42));
        harness.set_animate(true);
        let top = *harness.component().game.stock.last().unwrap();
        let stock = top_left(&harness, "Stock");
        harness.click(Query::name("Stock"));
        assert_eq!(top_left(&harness, &top.name()), stock);
        harness.advance(DURATION);
        let waste = top_left(&harness, &top.name());
        let scale = scale(&harness, 800.0, 600.0);
        assert!((waste.0 - stock.0 - (pile_x(1) - pile_x(0)) * scale).abs() < 1.0);
        assert_eq!(waste.1, stock.1);
    }

    #[test]
    fn a_card_grabbed_while_it_slides_stays_under_the_pointer() {
        let mut harness = Harness::new(Solitaire::new(42));
        harness.set_animate(true);
        let top = *harness.component().game.stock.last().unwrap();
        let stock = top_left(&harness, "Stock");
        harness.click(Query::name("Stock"));
        harness.advance(DURATION / 4);
        let sliding = top_left(&harness, &top.name());
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Waste,
            key: card_key(top),
            x: pile_x(1),
            y: TOP_ROW_Y,
            scale,
        };
        let drag = Drag {
            phase: DragPhase::Start,
            x: 15.0,
            y: 10.0,
            width: CARD_W * scale,
            height: CARD_H * scale,
            dx: 5.0,
            dy: 0.0,
            start_width: CARD_W * scale,
            start_height: CARD_H * scale,
            clicks: 1,
            fit: None,
        };
        harness.send(Message::Drag(grip, drag));
        let carried = top_left(&harness, &top.name());
        assert!((carried.0 - sliding.0 - 5.0).abs() < 1.0 && (carried.1 - sliding.1).abs() < 1.0);
        // The press was 10 DIP into the card where it was drawn, partway from the stock. Drawn
        // positions are snapped to pixels.
        let press = harness.component().dragging.as_ref().unwrap().press;
        let expected = pile_x(0) + (sliding.0 - stock.0 + 10.0) / scale;
        assert!(
            (press.0 - expected).abs() < 1.5 && (press.1 - TOP_ROW_Y - 10.0 / scale).abs() < 1.5
        );

        // It keeps its distance from the pointer as the pointer moves.
        let moved = Drag {
            phase: DragPhase::Move,
            x: 30.0,
            dx: 20.0,
            ..drag
        };
        harness.send(Message::Drag(grip, moved));
        let carried = top_left(&harness, &top.name());
        assert!((carried.0 - sliding.0 - 20.0).abs() < 1.0 && (carried.1 - sliding.1).abs() < 1.0);
    }

    #[test]
    fn without_animation_a_card_grabbed_right_after_it_moves_stays_under_the_pointer() {
        let mut harness = Harness::new(Solitaire::new(42));
        let top = *harness.component().game.stock.last().unwrap();
        harness.click(Query::name("Stock"));
        let waste = top_left(&harness, &top.name());
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Waste,
            key: card_key(top),
            x: pile_x(1),
            y: TOP_ROW_Y,
            scale,
        };
        harness.send(Message::Drag(grip, start_drag(scale, 5.0)));
        let carried = top_left(&harness, &top.name());
        assert!((carried.0 - waste.0 - 5.0).abs() < 1.0 && carried.1 == waste.1);
    }

    #[test]
    fn a_card_grabbed_after_animation_turns_off_mid_slide_stays_under_the_pointer() {
        let mut harness = Harness::new(Solitaire::new(42));
        harness.set_animate(true);
        let top = *harness.component().game.stock.last().unwrap();
        harness.click(Query::name("Stock"));
        harness.advance(DURATION / 5);
        harness.set_animate(false);
        let waste = top_left(&harness, &top.name());
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Waste,
            key: card_key(top),
            x: pile_x(1),
            y: TOP_ROW_Y,
            scale,
        };
        harness.send(Message::Drag(grip, start_drag(scale, 5.0)));
        let carried = top_left(&harness, &top.name());
        assert!((carried.0 - waste.0 - 5.0).abs() < 1.0 && carried.1 == waste.1);
    }

    #[test]
    fn cards_carried_on_a_grabbed_card_stay_where_their_own_slides_drew_them() {
        // The eight goes onto the nine, and the seven, sliding separately, onto the eight.
        let mut game = piles();
        game.tableau[0] = vec![card(9, Suit::Diamonds), card(8, Suit::Clubs)];
        game.tableau[2] = vec![card(7, Suit::Hearts)];
        let mut harness = Harness::new(Solitaire::from(game));
        harness.set_animate(true);
        harness.click(Query::name("8 of clubs"));
        harness.advance(DURATION / 5);
        harness.click(Query::name("7 of hearts"));
        assert_eq!(
            harness.component().game.tableau[1],
            [
                card(9, Suit::Hearts),
                card(8, Suit::Clubs),
                card(7, Suit::Hearts)
            ]
        );
        harness.advance(DURATION / 5);
        let seven = top_left(&harness, "7 of hearts");
        let scale = scale(&harness, 800.0, 600.0);
        let grip = Grip {
            source: Source::Tableau(1, 1),
            key: card_key(card(8, Suit::Clubs)),
            x: pile_x(1),
            y: TABLEAU_Y + FACE_UP_OFFSET,
            scale,
        };
        harness.send(Message::Drag(grip, start_drag(scale, 5.0)));
        let carried = top_left(&harness, "7 of hearts");
        assert!((carried.0 - seven.0 - 5.0).abs() < 1.0 && (carried.1 - seven.1).abs() < 1.0);
    }

    /// The start of a drag `dx` to the right, from a press 10 DIP into the card.
    fn start_drag(scale: f32, dx: f32) -> Drag {
        Drag {
            phase: DragPhase::Start,
            x: 10.0 + dx,
            y: 10.0,
            width: CARD_W * scale,
            height: CARD_H * scale,
            dx,
            dy: 0.0,
            start_width: CARD_W * scale,
            start_height: CARD_H * scale,
            clicks: 1,
            fit: None,
        }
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
        let mut harness = Harness::new(Solitaire::from(game));

        // Most of the eight is under the seven, so the press lands on the strip that shows.
        harness.click(Query::name("8 of clubs"));
        {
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
        }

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
