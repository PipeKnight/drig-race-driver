//! The fan of car cards of View Cars, Select Car and the Le Mans entry: which
//! card hangs on which magnet of `car_sel_panes`, and the event that brings it
//! there (docs/CAREER_SCREEN.md "The car cards' fan") [D 0x492580, 0x484E80,
//! 0x4924C0, 0x492420].

/// `max_pane_num` of the three screens [D `system/states.bin`].
pub(crate) const CARDS: usize = 21;

/// What a card does when the front changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Move {
    pub event: &'static str,
    /// How far the card folds in the pack, between the event's two frames.
    pub share: f32,
}

/// The cards are a ring; the front one is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fan {
    count: usize,
    front: usize,
    /// The card the last move opened, and whether it went forward: a card
    /// opened the other way lies on the other side of the pack.
    shown: usize,
    forward: bool,
}

impl Fan {
    /// A fan with its first cards; those over [`CARDS`] have no place.
    pub(crate) fn new(count: usize, front: usize) -> Self {
        let count = count.clamp(1, CARDS);
        let front = front.min(count - 1);
        Self { count, front, shown: front, forward: false }
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    pub(crate) fn front(&self) -> usize {
        self.front
    }

    /// The magnet a card hangs on: its distance behind the front one.
    pub(crate) fn magnet(&self, card: usize) -> usize {
        (card + self.count - self.front) % self.count
    }

    /// How far a card folds in the pack: the first behind the front the most.
    pub(crate) fn share(&self, card: usize) -> f32 {
        match self.magnet(card) {
            0 => 0.,
            behind => (1. - (behind - 1) as f32 / (CARDS - 2) as f32).clamp(0., 1.),
        }
    }

    /// Goes to the next card or back to the one before, round the ring; what
    /// each card does then. One card alone stays.
    pub(crate) fn turn(&mut self, forward: bool) -> Vec<Move> {
        let n = self.count;
        if n == 1 {
            return Vec::new();
        }
        self.front = if forward { self.front + 1 } else { self.front + n - 1 } % n;
        // The open card counts as passed when the way turns round.
        if forward != self.forward {
            self.shown = if forward { self.shown + n - 1 } else { self.shown + 1 } % n;
            self.forward = forward;
        }
        let left = (self.shown + n - self.front) % n;
        (0..n)
            .map(|card| {
                let behind = self.magnet(card);
                let passed = left == 0 || if forward { behind > left } else { behind < left };
                let event = match (behind == 0, passed, forward) {
                    (true, _, true) => "next_activate",
                    (true, _, false) => "prev_activate",
                    (_, true, true) => "next_activate_deactivate",
                    (_, true, false) => "prev_activate_deactivate",
                    _ => "play_to_pack",
                };
                Move { event, share: self.share(card) }
            })
            .collect()
    }

    /// The wanted card is open (its event's `next_activated` or
    /// `prev_activated`).
    pub(crate) fn opened(&mut self) {
        self.shown = self.front;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(moves: &[Move]) -> Vec<&str> {
        moves.iter().map(|m| m.event).collect()
    }

    #[test]
    fn cards_hang_behind_the_front_one_round_the_ring() {
        let fan = Fan::new(5, 3);
        assert_eq!([0, 1, 2, 3, 4].map(|card| fan.magnet(card)), [2, 3, 4, 0, 1]);
        assert_eq!((Fan::new(0, 4), Fan::new(40, 30).front()), (Fan::new(1, 0), CARDS - 1));
    }

    #[test]
    fn the_nearest_card_folds_the_most_and_the_last_not_at_all() {
        let fan = Fan::new(CARDS, 0);
        assert_eq!([0, 1, CARDS - 1].map(|card| fan.share(card)), [0., 1., 0.]);
        assert!((1..CARDS - 1).all(|card| fan.share(card) > fan.share(card + 1)));
    }

    #[test]
    fn a_step_opens_one_card_and_folds_the_others() {
        let mut fan = Fan::new(5, 0);
        fan.turn(true);
        fan.opened();
        // Going on the same way, the open card only folds.
        assert_eq!(events(&fan.turn(true)), ["play_to_pack", "play_to_pack", "next_activate", "play_to_pack", "play_to_pack"]);
        fan.opened();
        // Turning round, it goes back over the front.
        assert_eq!(events(&fan.turn(false)), ["play_to_pack", "prev_activate", "prev_activate_deactivate", "play_to_pack", "play_to_pack"]);
        assert_eq!(fan.front(), 1);
    }

    #[test]
    fn a_quick_second_step_takes_the_passed_card_along() {
        let mut fan = Fan::new(5, 0);
        fan.turn(true);
        fan.opened();
        fan.turn(true);
        assert_eq!(events(&fan.turn(true)), ["play_to_pack", "play_to_pack", "next_activate_deactivate", "next_activate", "play_to_pack"]);
    }

    #[test]
    fn the_ring_has_no_end_and_one_card_stays() {
        let mut fan = Fan::new(3, 0);
        assert_eq!((fan.turn(false).len(), fan.front()), (3, 2));
        fan.turn(true);
        assert_eq!(fan.front(), 0);
        assert!(Fan::new(1, 0).turn(true).is_empty());
    }
}
