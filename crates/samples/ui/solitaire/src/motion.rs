use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a card takes to slide to its new place.
pub const DURATION: Duration = Duration::from_millis(250);

/// A card sliding from where it was drawn to its place, in board units, so a resize scales the
/// slide instead of starting another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub start: Instant,
}

impl Motion {
    /// Where the card is drawn at `now`, easing out, or `None` once it has arrived.
    pub fn at(&self, now: Instant) -> Option<(f32, f32)> {
        let t = now.saturating_duration_since(self.start).as_secs_f32() / DURATION.as_secs_f32();
        if t >= 1.0 {
            return None;
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        let lerp = |from: f32, to: f32| from + (to - from) * eased;
        Some((lerp(self.from.0, self.to.0), lerp(self.from.1, self.to.1)))
    }
}

/// The cards that are sliding, by key.
#[derive(Default)]
pub struct Motions(HashMap<u64, Motion>);

impl Motions {
    pub fn get(&self, key: u64) -> Option<Motion> {
        self.0.get(&key).copied()
    }

    /// Where a card whose place is `to` is drawn at `now`.
    pub fn drawn(&self, key: u64, to: (f32, f32), now: Instant) -> (f32, f32) {
        self.get(key)
            .and_then(|motion| motion.at(now))
            .unwrap_or(to)
    }

    /// Follows new places: a card whose place changed slides there from `drawn`, where it was
    /// drawn before the change, and a card still sliding to its place keeps going. Cards not in
    /// `places`, such as those following the pointer, have no motion.
    pub fn follow(
        &mut self,
        drawn: &HashMap<u64, (f32, f32)>,
        places: impl IntoIterator<Item = (u64, (f32, f32))>,
        now: Instant,
    ) {
        let mut motions = HashMap::new();
        for (key, to) in places {
            let motion = match self.get(key) {
                Some(motion) if motion.to == to => motion,
                _ => match drawn.get(&key) {
                    Some(&from) => Motion {
                        from,
                        to,
                        start: now,
                    },
                    None => continue,
                },
            };
            if motion.from != to && motion.at(now).is_some() {
                motions.insert(key, motion);
            }
        }
        self.0 = motions;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_motion_eases_out_from_its_start_to_its_place() {
        let start = Instant::now();
        let motion = Motion {
            from: (0.0, 100.0),
            to: (100.0, 0.0),
            start,
        };
        assert_eq!(motion.at(start), Some((0.0, 100.0)));
        let (x, y) = motion.at(start + DURATION / 2).unwrap();
        assert!(x > 50.0 && x < 100.0 && (x + y - 100.0).abs() < 1e-3);
        assert_eq!(motion.at(start + DURATION), None);
    }

    #[test]
    fn a_card_slides_from_where_it_was_drawn_and_keeps_going_while_its_place_holds() {
        let start = Instant::now();
        let mut motions = Motions::default();
        let drawn = HashMap::from([(1, (0.0, 0.0)), (2, (5.0, 5.0))]);
        motions.follow(&drawn, [(1, (10.0, 0.0)), (2, (5.0, 5.0))], start);
        assert_eq!(
            motions.get(1),
            Some(Motion {
                from: (0.0, 0.0),
                to: (10.0, 0.0),
                start
            })
        );
        assert_eq!(motions.get(2), None);

        // Later, with the same place, it keeps its motion; drawn positions are not used.
        let later = start + DURATION / 2;
        let moving = motions.drawn(1, (10.0, 0.0), later);
        motions.follow(&HashMap::new(), [(1, (10.0, 0.0))], later);
        assert_eq!(motions.get(1).unwrap().start, start);

        // A new place starts a new slide from where the card is drawn.
        let drawn = HashMap::from([(1, moving)]);
        motions.follow(&drawn, [(1, (20.0, 0.0))], later);
        assert_eq!(
            motions.get(1),
            Some(Motion {
                from: moving,
                to: (20.0, 0.0),
                start: later
            })
        );

        // A card that is not placed, such as one following the pointer, stops sliding, and a
        // slide that has finished is dropped.
        motions.follow(&drawn, [], later);
        assert_eq!(motions.get(1), None);
        motions.follow(&drawn, [(1, (20.0, 0.0))], later);
        motions.follow(&drawn, [(1, (20.0, 0.0))], later + DURATION);
        assert_eq!(motions.get(1), None);
    }
}
