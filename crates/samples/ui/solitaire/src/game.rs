pub const PILES: usize = 7;
pub const FOUNDATIONS: usize = 4;
pub const DECK_SIZE: usize = 52;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Suit {
    Spades = 0,
    Hearts = 1,
    Diamonds = 2,
    Clubs = 3,
}

impl Suit {
    pub fn all() -> [Self; 4] {
        [Self::Spades, Self::Hearts, Self::Diamonds, Self::Clubs]
    }

    pub fn is_red(self) -> bool {
        matches!(self, Self::Hearts | Self::Diamonds)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Spades => "spades",
            Self::Hearts => "hearts",
            Self::Diamonds => "diamonds",
            Self::Clubs => "clubs",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Spades => "♠",
            Self::Hearts => "♥",
            Self::Diamonds => "♦",
            Self::Clubs => "♣",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    pub rank: u8,
    pub suit: Suit,
}

impl Card {
    pub fn is_red(self) -> bool {
        self.suit.is_red()
    }

    fn rank_label(self) -> &'static str {
        match self.rank {
            1 => "A",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            11 => "J",
            12 => "Q",
            13 => "K",
            _ => "?",
        }
    }

    /// The name assistive technology reads, such as "7 of hearts".
    pub fn name(self) -> String {
        let rank = match self.rank {
            1 => "Ace",
            11 => "Jack",
            12 => "Queen",
            13 => "King",
            _ => self.rank_label(),
        };
        format!("{rank} of {}", self.suit.name())
    }

    pub fn label(self) -> String {
        format!("{}{}", self.rank_label(), self.suit.symbol())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    Stock,
    Waste,
    Foundation(usize),
    Tableau(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Waste,
    Foundation(usize),
    Tableau(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dest {
    Tableau(usize),
    Foundation(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LastMove {
    ToFoundation(usize),
    ToTableau(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FailedMove {
    Tableau(usize, usize),
    Waste,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub tableau: [Vec<Card>; PILES],
    pub face_up: [usize; PILES],
    pub foundations: [Vec<Card>; FOUNDATIONS],
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    pub last_move: Option<LastMove>,
    pub failed_move: Option<FailedMove>,
    pub moves: u32,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        let mut deck = full_deck();
        shuffle(&mut deck, seed);

        let mut tableau: [Vec<Card>; PILES] = std::array::from_fn(|_| Vec::new());
        for p in 0..PILES {
            for pile in tableau.iter_mut().skip(p) {
                pile.push(deck.pop().unwrap());
            }
        }
        let face_up = std::array::from_fn(|p| tableau[p].len() - 1);

        for (pile, &face_up) in tableau.iter_mut().zip(&face_up) {
            for card in pile.iter_mut().take(face_up) {
                if card.rank == 1
                    && let Some(swap_idx) = deck.iter().position(|c| c.rank != 1)
                {
                    std::mem::swap(card, &mut deck[swap_idx]);
                }
            }
        }

        Self {
            tableau,
            face_up,
            foundations: std::array::from_fn(|_| Vec::new()),
            stock: deck,
            waste: Vec::new(),
            last_move: None,
            failed_move: None,
            moves: 0,
        }
    }

    pub fn is_won(&self) -> bool {
        self.foundations.iter().all(|f| f.len() == 13)
    }
}

pub fn full_deck() -> Vec<Card> {
    let mut deck = Vec::with_capacity(DECK_SIZE);
    for suit in Suit::all() {
        for rank in 1..=13 {
            deck.push(Card { rank, suit });
        }
    }
    deck
}

pub fn shuffle(deck: &mut [Card], seed: u64) {
    let mut rng = Lcg::new(seed);
    for i in (1..deck.len()).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        deck.swap(i, j);
    }
}

pub fn can_stack_on_tableau(moving: Card, top: Option<Card>) -> bool {
    match top {
        None => moving.rank == 13,
        Some(t) => t.rank == moving.rank + 1 && t.is_red() != moving.is_red(),
    }
}

pub fn can_place_on_foundation(moving: Card, foundation: &[Card], f_idx: usize) -> bool {
    if moving.suit as usize != f_idx {
        return false;
    }
    match foundation.last() {
        None => moving.rank == 1,
        Some(t) => t.rank + 1 == moving.rank,
    }
}

pub fn moving_cards(game: &Game, src: Source) -> Option<Vec<Card>> {
    match src {
        Source::Waste => game.waste.last().map(|c| vec![*c]),
        Source::Foundation(f) => game
            .foundations
            .get(f)
            .and_then(|v| v.last().map(|c| vec![*c])),
        Source::Tableau(p, i) => {
            let pile = game.tableau.get(p)?;
            if i >= pile.len() || i < game.face_up[p] {
                return None;
            }
            Some(pile[i..].to_vec())
        }
    }
}

pub fn try_apply(game: &Game, src: Source, dst: Dest) -> Option<Game> {
    let cards = moving_cards(game, src)?;
    match (src, dst) {
        (Source::Tableau(p1, _), Dest::Tableau(p2)) if p1 == p2 => return None,
        (Source::Foundation(f1), Dest::Foundation(f2)) if f1 == f2 => return None,
        _ => {}
    }
    let first = cards[0];
    let valid = match dst {
        Dest::Foundation(f) => {
            cards.len() == 1 && can_place_on_foundation(first, &game.foundations[f], f)
        }
        Dest::Tableau(p) => can_stack_on_tableau(first, game.tableau[p].last().copied()),
    };
    if !valid {
        return None;
    }

    let mut next = game.clone();
    match src {
        Source::Waste => {
            next.waste.pop();
        }
        Source::Foundation(f) => {
            next.foundations[f].pop();
        }
        Source::Tableau(p, i) => {
            next.tableau[p].truncate(i);
            if next.tableau[p].is_empty() {
                next.face_up[p] = 0;
            } else if next.face_up[p] >= next.tableau[p].len() {
                next.face_up[p] = next.tableau[p].len() - 1;
            }
        }
    }
    match dst {
        Dest::Tableau(p) => {
            let was_empty = next.tableau[p].is_empty();
            next.tableau[p].extend_from_slice(&cards);
            if was_empty {
                next.face_up[p] = 0;
            }
        }
        Dest::Foundation(f) => {
            next.foundations[f].push(first);
        }
    }
    next.moves = next.moves.saturating_add(1);
    next.last_move = Some(match dst {
        Dest::Foundation(f) => LastMove::ToFoundation(f),
        Dest::Tableau(p) => LastMove::ToTableau(p),
    });
    Some(next)
}

pub fn draw_stock(game: &Game) -> Game {
    let mut next = game.clone();
    if let Some(c) = next.stock.pop() {
        next.waste.push(c);
        next.moves = next.moves.saturating_add(1);
    } else if !next.waste.is_empty() {
        next.stock.extend(next.waste.drain(..).rev());
        next.moves = next.moves.saturating_add(1);
    }
    next.last_move = None;
    next
}

pub fn auto_move(game: &Game, src: Source) -> Option<Game> {
    let cards = moving_cards(game, src)?;
    let first = cards[0];

    if cards.len() == 1 {
        let f = first.suit as usize;
        if let Some(g) = try_apply(game, src, Dest::Foundation(f)) {
            return Some(g);
        }
    }

    let src_pile = match src {
        Source::Tableau(p, _) => Some(p),
        _ => None,
    };

    let mut best: Option<(usize, Game)> = None;
    for (p, pile) in game.tableau.iter().enumerate() {
        if Some(p) == src_pile || pile.is_empty() {
            continue;
        }
        if let Some(g) = try_apply(game, src, Dest::Tableau(p)) {
            let face_down = game.face_up[p];
            match &best {
                Some((best_face_down, _)) if *best_face_down >= face_down => {}
                _ => best = Some((face_down, g)),
            }
        }
    }
    if let Some((_, g)) = best {
        return Some(g);
    }

    if first.rank == 13 {
        let dominated = matches!(src, Source::Tableau(p, 0) if game.face_up[p] == 0);
        if !dominated {
            for (p, pile) in game.tableau.iter().enumerate() {
                if Some(p) == src_pile || !pile.is_empty() {
                    continue;
                }
                if let Some(g) = try_apply(game, src, Dest::Tableau(p)) {
                    return Some(g);
                }
            }
        }
    }

    None
}

/// The cards a press on `click` can drag: none from the stock, which only deals.
pub fn drag_source(click: Click) -> Option<Source> {
    match click {
        Click::Stock => None,
        Click::Waste => Some(Source::Waste),
        Click::Foundation(f) => Some(Source::Foundation(f)),
        Click::Tableau(p, i) => Some(Source::Tableau(p, i)),
    }
}

/// Whether dragging from `source` carries the uncovered card that `click` names: the waste or
/// foundation top, or a tableau card at or above the one pressed.
pub fn carries(source: Source, click: Click) -> bool {
    match (source, click) {
        (Source::Waste, Click::Waste) => true,
        (Source::Foundation(f), Click::Foundation(g)) => f == g,
        (Source::Tableau(p, i), Click::Tableau(q, j)) => p == q && j >= i,
        _ => false,
    }
}

/// The pile that cards dropped at `(x, y)` on the board land on: the column under the point,
/// a foundation in the top row and a tableau pile below it. Gaps between columns belong to the
/// nearer column.
pub fn drop_target(x: f32, y: f32) -> Option<Dest> {
    let column = ((x - BOARD_LEFT + CARD_GAP_X / 2.0) / (CARD_W + CARD_GAP_X)).floor();
    if !(0.0..PILES as f32).contains(&column) || y < 0.0 || y > BOARD_H {
        return None;
    }
    let column = column as usize;
    if y >= TABLEAU_Y - CARD_GAP_X {
        Some(Dest::Tableau(column))
    } else {
        column
            .checked_sub(PILES - FOUNDATIONS)
            .map(Dest::Foundation)
    }
}

/// Drops the cards from `src` at `(x, y)`, or `None` if they cannot go there.
pub fn drop_cards(game: &Game, src: Source, x: f32, y: f32) -> Option<Game> {
    let mut next = try_apply(game, src, drop_target(x, y)?)?;
    next.failed_move = None;
    Some(next)
}

pub fn handle_click(game: &Game, click: Click) -> Game {
    match click {
        Click::Stock => {
            let mut g = draw_stock(game);
            g.failed_move = None;
            g
        }
        Click::Waste => {
            if game.waste.is_empty() {
                return game.clone();
            }
            if let Some(mut g) = auto_move(game, Source::Waste) {
                g.failed_move = None;
                g
            } else {
                let mut next = game.clone();
                next.last_move = None;
                next.failed_move = Some(FailedMove::Waste);
                next
            }
        }
        Click::Foundation(f) => {
            if game.foundations[f].is_empty() {
                return game.clone();
            }
            if let Some(mut g) = auto_move(game, Source::Foundation(f)) {
                g.failed_move = None;
                g
            } else {
                let mut next = game.clone();
                next.last_move = None;
                next.failed_move = None;
                next
            }
        }
        Click::Tableau(p, i) => {
            let pile = &game.tableau[p];
            if pile.is_empty() || i < game.face_up[p] || i >= pile.len() {
                return game.clone();
            }
            if let Some(mut g) = auto_move(game, Source::Tableau(p, i)) {
                g.failed_move = None;
                g
            } else {
                let mut next = game.clone();
                next.last_move = None;
                next.failed_move = Some(FailedMove::Tableau(p, i));
                next
            }
        }
    }
}

pub struct Lcg {
    state: u64,
}

impl Lcg {
    pub fn new(seed: u64) -> Self {
        Self { state: seed.max(1) }
    }

    fn next(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }
}

pub const CARD_W: f32 = 56.0;
pub const CARD_H: f32 = 80.0;
pub const CARD_GAP_X: f32 = 14.0;
pub const FACE_UP_OFFSET: f32 = 22.0;
pub const FACE_DOWN_OFFSET: f32 = 8.0;
pub const TOP_ROW_Y: f32 = 20.0;
pub const TABLEAU_Y: f32 = 130.0;
pub const BOARD_LEFT: f32 = 20.0;
pub const BOARD_W: f32 = BOARD_LEFT + (CARD_W + CARD_GAP_X) * PILES as f32 + 20.0;
// The tallest pile: six face-down cards under a run from king to ace.
pub const BOARD_H: f32 = TABLEAU_Y + 6.0 * FACE_DOWN_OFFSET + 12.0 * FACE_UP_OFFSET + CARD_H + 20.0;

pub fn current_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0xDEAD_BEEF, |d| d.as_nanos() as u64)
}

pub fn pile_x(p: usize) -> f32 {
    BOARD_LEFT + p as f32 * (CARD_W + CARD_GAP_X)
}

pub fn foundation_x(f: usize) -> f32 {
    pile_x(PILES - FOUNDATIONS + f)
}

pub fn status_line(game: &Game) -> String {
    if game.is_won() {
        "🎉 You won! Press New Game to deal again.".to_string()
    } else {
        format!(
            "Moves: {}    Stock: {}    Waste: {}",
            game.moves,
            game.stock.len(),
            game.waste.len()
        )
    }
}

pub struct BoardCard {
    pub card: Card,
    pub x: f32,
    pub y: f32,
    pub face_up: bool,
    pub highlighted: bool,
    pub failed: bool,
    /// Whether another card hides this one, so clicking it does nothing.
    pub covered: bool,
    pub click: Click,
}

pub fn board_cards(game: &Game) -> Vec<BoardCard> {
    let mut cards = Vec::with_capacity(DECK_SIZE);

    for (index, card) in game.stock.iter().copied().enumerate() {
        cards.push(BoardCard {
            card,
            x: pile_x(0),
            y: TOP_ROW_Y,
            face_up: false,
            highlighted: false,
            failed: false,
            covered: index + 1 < game.stock.len(),
            click: Click::Stock,
        });
    }

    for (index, card) in game.waste.iter().copied().enumerate() {
        cards.push(BoardCard {
            card,
            x: pile_x(1),
            y: TOP_ROW_Y,
            face_up: true,
            highlighted: false,
            failed: index + 1 == game.waste.len()
                && matches!(game.failed_move, Some(FailedMove::Waste)),
            covered: index + 1 < game.waste.len(),
            click: Click::Waste,
        });
    }

    for (f, foundation) in game.foundations.iter().enumerate() {
        for (index, card) in foundation.iter().copied().enumerate() {
            cards.push(BoardCard {
                card,
                x: foundation_x(f),
                y: TOP_ROW_Y,
                face_up: true,
                highlighted: matches!(
                    game.last_move,
                    Some(LastMove::ToFoundation(destination)) if destination == f
                ) && index + 1 == foundation.len(),
                failed: false,
                covered: index + 1 < foundation.len(),
                click: Click::Foundation(f),
            });
        }
    }

    for p in 0..PILES {
        let mut y = 0.0_f32;
        for (i, card) in game.tableau[p].iter().copied().enumerate() {
            let is_face_up = i >= game.face_up[p];
            cards.push(BoardCard {
                card,
                x: pile_x(p),
                y: TABLEAU_Y + y,
                face_up: is_face_up,
                highlighted: is_face_up
                    && matches!(game.last_move, Some(LastMove::ToTableau(destination)) if destination == p)
                    && i == game.tableau[p].len() - 1,
                failed: is_face_up
                    && matches!(game.failed_move, Some(FailedMove::Tableau(pile, index)) if pile == p && index == i),
                covered: !is_face_up,
                click: Click::Tableau(p, i),
            });
            y += if is_face_up {
                FACE_UP_OFFSET
            } else {
                FACE_DOWN_OFFSET
            };
        }
    }

    cards
}

pub fn card_key(card: Card) -> u64 {
    u64::from(card.suit as u8) * 13 + u64::from(card.rank)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(rank: u8, suit: Suit) -> Card {
        Card { rank, suit }
    }

    #[test]
    fn drops_land_on_the_column_under_the_point() {
        let middle = |p| pile_x(p) + CARD_W / 2.0;
        assert_eq!(
            drop_target(middle(0), TABLEAU_Y + 300.0),
            Some(Dest::Tableau(0))
        );
        assert_eq!(drop_target(middle(6), TABLEAU_Y), Some(Dest::Tableau(6)));
        assert_eq!(drop_target(middle(3), TOP_ROW_Y), Some(Dest::Foundation(0)));
        assert_eq!(drop_target(middle(6), TOP_ROW_Y), Some(Dest::Foundation(3)));
        // The stock and the waste take no drops, and neither does the space around the piles.
        assert_eq!(drop_target(middle(1), TOP_ROW_Y), None);
        assert_eq!(drop_target(BOARD_LEFT - CARD_GAP_X, TABLEAU_Y), None);
        assert_eq!(drop_target(BOARD_W, TABLEAU_Y), None);
        assert_eq!(drop_target(middle(2), BOARD_H + 1.0), None);

        // A gap belongs to the nearer column.
        let gap = pile_x(1) - CARD_GAP_X / 2.0;
        assert_eq!(drop_target(gap - 1.0, TABLEAU_Y), Some(Dest::Tableau(0)));
        assert_eq!(drop_target(gap + 1.0, TABLEAU_Y), Some(Dest::Tableau(1)));
        // Below the top row's cards, the tableau begins halfway across the gap.
        assert_eq!(
            drop_target(middle(4), TOP_ROW_Y + CARD_H + 1.0),
            Some(Dest::Foundation(1))
        );
        assert_eq!(
            drop_target(middle(4), TABLEAU_Y - CARD_GAP_X + 1.0),
            Some(Dest::Tableau(4))
        );
    }

    #[test]
    fn a_drag_carries_its_card_and_the_cards_on_it() {
        let tableau = Source::Tableau(2, 3);
        assert!(carries(tableau, Click::Tableau(2, 3)));
        assert!(carries(tableau, Click::Tableau(2, 5)));
        assert!(!carries(tableau, Click::Tableau(2, 2)));
        assert!(!carries(tableau, Click::Tableau(1, 3)));
        assert!(carries(Source::Waste, Click::Waste));
        assert!(carries(Source::Foundation(1), Click::Foundation(1)));
        assert!(!carries(Source::Foundation(1), Click::Foundation(2)));
        assert!(!carries(Source::Waste, Click::Stock));
        assert!(!carries(Source::Waste, Click::Foundation(0)));
    }

    #[test]
    fn a_drop_that_breaks_the_rules_is_refused() {
        let mut game = Game::new(1);
        game.tableau = std::array::from_fn(|_| Vec::new());
        game.face_up = [0; PILES];
        game.tableau[0] = vec![c(9, Suit::Diamonds), c(8, Suit::Clubs)];
        game.tableau[1] = vec![c(9, Suit::Hearts)];
        game.failed_move = Some(FailedMove::Waste);
        let at = |p| (pile_x(p) + CARD_W / 2.0, TABLEAU_Y + 40.0);

        let (x, y) = at(1);
        let next = drop_cards(&game, Source::Tableau(0, 1), x, y).unwrap();
        assert_eq!(next.tableau[1], vec![c(9, Suit::Hearts), c(8, Suit::Clubs)]);
        assert_eq!(next.failed_move, None);
        assert_eq!(next.moves, 1);

        // Its own pile, a card of the same color, and an empty pile for a non-king refuse it.
        for p in [0, 2] {
            let (x, y) = at(p);
            assert_eq!(drop_cards(&game, Source::Tableau(0, 1), x, y), None);
        }
        let (x, y) = at(1);
        assert_eq!(drop_cards(&game, Source::Tableau(0, 0), x, y), None);
        assert_eq!(drop_cards(&game, Source::Tableau(0, 1), x, -1.0), None);
    }

    #[test]
    fn full_deck_has_52_unique_cards() {
        let deck = full_deck();
        assert_eq!(deck.len(), DECK_SIZE);
        let mut seen = std::collections::HashSet::new();
        for card in &deck {
            assert!(seen.insert((card.rank, card.suit as u8)));
            assert!((1..=13).contains(&card.rank));
        }
        assert_eq!(seen.len(), DECK_SIZE);
    }

    #[test]
    fn new_game_deals_28_tableau_and_24_stock() {
        let g = Game::new(1);
        let tableau_count: usize = g.tableau.iter().map(|p| p.len()).sum();
        assert_eq!(tableau_count, 28);
        for (p, pile) in g.tableau.iter().enumerate() {
            assert_eq!(pile.len(), p + 1);
            assert_eq!(g.face_up[p], pile.len() - 1);
        }
        assert_eq!(g.stock.len(), 24);
        assert!(g.waste.is_empty());
        assert!(g.foundations.iter().all(|f| f.is_empty()));
        assert_eq!(g.moves, 0);
        assert!(g.last_move.is_none());
        assert!(!g.is_won());
    }

    #[test]
    fn deal_uses_every_card_exactly_once_and_has_no_face_down_aces() {
        let g = Game::new(0xABCDEF);
        let mut seen = std::collections::HashSet::new();
        for p in 0..PILES {
            let pile = &g.tableau[p];
            for (i, card) in pile.iter().enumerate() {
                assert!(seen.insert((card.rank, card.suit as u8)));
                if i < g.face_up[p] {
                    assert_ne!(card.rank, 1, "Ace should never be face-down");
                }
            }
        }
        for card in &g.stock {
            assert!(seen.insert((card.rank, card.suit as u8)));
        }
        assert_eq!(seen.len(), DECK_SIZE);
    }

    #[test]
    fn new_game_is_deterministic_for_seed() {
        let a = Game::new(42);
        let b = Game::new(42);
        assert_eq!(a, b);
    }

    #[test]
    fn shuffle_actually_reorders() {
        let mut a = full_deck();
        let unshuffled = a.clone();
        shuffle(&mut a, 7);
        assert_ne!(a, unshuffled);
        let mut sorted_a = a.clone();
        sorted_a.sort_by_key(|c| (c.suit as u8, c.rank));
        let mut sorted_b = unshuffled;
        sorted_b.sort_by_key(|c| (c.suit as u8, c.rank));
        assert_eq!(sorted_a, sorted_b);
    }

    #[test]
    fn tableau_stacking_rules() {
        assert!(can_stack_on_tableau(c(13, Suit::Spades), None));
        assert!(!can_stack_on_tableau(c(12, Suit::Spades), None));
        assert!(can_stack_on_tableau(
            c(6, Suit::Hearts),
            Some(c(7, Suit::Clubs))
        ));
        assert!(!can_stack_on_tableau(
            c(6, Suit::Hearts),
            Some(c(7, Suit::Diamonds))
        ));
        assert!(!can_stack_on_tableau(
            c(5, Suit::Hearts),
            Some(c(7, Suit::Clubs))
        ));
    }

    #[test]
    fn foundation_placement_rules() {
        assert!(can_place_on_foundation(
            c(1, Suit::Spades),
            &[],
            Suit::Spades as usize
        ));
        assert!(!can_place_on_foundation(
            c(1, Suit::Hearts),
            &[],
            Suit::Spades as usize
        ));
        assert!(can_place_on_foundation(
            c(2, Suit::Spades),
            &[c(1, Suit::Spades)],
            Suit::Spades as usize
        ));
        assert!(!can_place_on_foundation(
            c(3, Suit::Spades),
            &[c(1, Suit::Spades)],
            Suit::Spades as usize
        ));
        assert!(!can_place_on_foundation(
            c(2, Suit::Spades),
            &[],
            Suit::Spades as usize
        ));
    }

    fn empty_game() -> Game {
        Game {
            tableau: std::array::from_fn(|_| Vec::new()),
            face_up: [0; PILES],
            foundations: std::array::from_fn(|_| Vec::new()),
            stock: Vec::new(),
            waste: Vec::new(),
            last_move: None,
            failed_move: None,
            moves: 0,
        }
    }

    #[test]
    fn moving_ace_from_waste_to_foundation_is_legal() {
        let mut g = empty_game();
        g.waste.push(c(1, Suit::Hearts));
        let next = try_apply(&g, Source::Waste, Dest::Foundation(Suit::Hearts as usize)).unwrap();
        assert!(next.waste.is_empty());
        assert_eq!(
            next.foundations[Suit::Hearts as usize],
            vec![c(1, Suit::Hearts)]
        );
        assert_eq!(next.moves, 1);
    }

    #[test]
    fn draw_stock_moves_top_to_waste() {
        let mut g = empty_game();
        g.stock = vec![c(2, Suit::Clubs), c(5, Suit::Hearts)];
        let next = draw_stock(&g);
        assert_eq!(next.stock, vec![c(2, Suit::Clubs)]);
        assert_eq!(next.waste, vec![c(5, Suit::Hearts)]);
        assert_eq!(next.moves, 1);
    }

    #[test]
    fn draw_stock_recycles_waste_when_empty() {
        let mut g = empty_game();
        g.waste = vec![c(2, Suit::Clubs), c(5, Suit::Hearts), c(9, Suit::Diamonds)];
        let next = draw_stock(&g);
        assert!(next.waste.is_empty());
        assert_eq!(
            next.stock,
            vec![c(9, Suit::Diamonds), c(5, Suit::Hearts), c(2, Suit::Clubs)]
        );
        assert_eq!(next.moves, 1);
    }

    #[test]
    fn clicking_waste_ace_auto_moves_to_foundation() {
        let mut g = empty_game();
        g.waste.push(c(1, Suit::Hearts));
        let g = handle_click(&g, Click::Waste);
        assert!(g.waste.is_empty());
        assert_eq!(
            g.foundations[Suit::Hearts as usize],
            vec![c(1, Suit::Hearts)]
        );
        assert_eq!(g.moves, 1);
    }

    #[test]
    fn auto_move_prefers_destination_with_more_face_down_cards() {
        let mut g = empty_game();
        g.waste.push(c(6, Suit::Hearts));
        g.tableau[0] = vec![c(7, Suit::Spades)];
        g.face_up[0] = 0;
        g.tableau[5] = vec![
            c(2, Suit::Diamonds),
            c(4, Suit::Diamonds),
            c(10, Suit::Hearts),
            c(7, Suit::Clubs),
        ];
        g.face_up[5] = 3;
        let g = handle_click(&g, Click::Waste);
        assert!(g.waste.is_empty());
        assert_eq!(g.tableau[0], vec![c(7, Suit::Spades)]);
        assert_eq!(g.tableau[5].last(), Some(&c(6, Suit::Hearts)));
    }

    #[test]
    fn clicking_waste_card_does_nothing_when_no_move() {
        let mut g = empty_game();
        g.waste.push(c(7, Suit::Hearts));
        let next = handle_click(&g, Click::Waste);
        assert_eq!(next.waste, vec![c(7, Suit::Hearts)]);
        assert_eq!(next.moves, 0);
    }

    #[test]
    fn clicking_tableau_ace_auto_moves_to_foundation() {
        let mut g = empty_game();
        g.tableau[0] = vec![c(1, Suit::Spades)];
        g.face_up[0] = 0;
        let g = handle_click(&g, Click::Tableau(0, 0));
        assert!(g.tableau[0].is_empty());
        assert_eq!(
            g.foundations[Suit::Spades as usize],
            vec![c(1, Suit::Spades)]
        );
    }

    #[test]
    fn board_cards_keep_physical_identity_across_tableau_moves() {
        let moving = c(6, Suit::Hearts);
        let mut game = empty_game();
        game.tableau[0] = vec![c(9, Suit::Diamonds), moving];
        game.face_up[0] = 1;
        game.tableau[1] = vec![c(7, Suit::Spades)];
        game.face_up[1] = 0;

        let before = board_cards(&game)
            .into_iter()
            .find(|placement| placement.card == moving)
            .unwrap();
        let game = try_apply(&game, Source::Tableau(0, 1), Dest::Tableau(1)).unwrap();
        let after = board_cards(&game)
            .into_iter()
            .find(|placement| placement.card == moving)
            .unwrap();

        assert_eq!(card_key(before.card), card_key(after.card));
        assert_eq!(before.click, Click::Tableau(0, 1));
        assert_eq!(after.click, Click::Tableau(1, 1));
        assert_eq!(before.x, pile_x(0));
        assert_eq!(after.x, pile_x(1));
    }

    #[test]
    fn board_projects_every_card_with_a_unique_key() {
        let game = Game::new(42);
        let cards = board_cards(&game);
        let keys = cards
            .iter()
            .map(|placement| card_key(placement.card))
            .collect::<std::collections::HashSet<_>>();

        assert_eq!(cards.len(), DECK_SIZE);
        assert_eq!(keys.len(), cards.len());
    }

    #[test]
    fn king_at_base_does_not_move_to_another_empty() {
        let mut g = empty_game();
        g.tableau[0] = vec![c(13, Suit::Spades)];
        g.face_up[0] = 0;
        let g2 = handle_click(&g, Click::Tableau(0, 0));
        assert_eq!(g2.tableau[0], vec![c(13, Suit::Spades)]);
        assert_eq!(g2.moves, 0);
    }
}
