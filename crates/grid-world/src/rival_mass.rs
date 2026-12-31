//! Mass scale of the rivals (car `+0x1560`), set once per frame by the
//! original's `car_parts_frame` (0x9EE3E0) before the vehicle jobs. The job's
//! synchronization (`vehicle_sync`, 0x9BD7F0) multiplies the car's mass and
//! inertia by it, so a light rival gives way to the player and loses more
//! speed in a contact.
//!
//! The player's car keeps 1. Every other car gets one of three scales from
//! its place relative to the player's car, with `d = pos_player - pos_rival`
//! (`+0x1610`), `along = d·forward_player` (`+0x1600`) and
//! `reach = length of the player's hull + range`:
//! - outside `reach`, while the player does not move forwards, or with speeds
//!   (`+0x1648`) no more than `difference` apart: `away`;
//! - `-margin < along < reach` (beside or behind the player): `behind`;
//! - `-reach < along < margin` (ahead of the player): `ahead`.
//!
//! The values are those of the car manager's constructor (0xA11CA0). Three
//! switches of 0x5F6420 choose other sets for some kinds of event, by the
//! event's competition format (docs/DISCIPLINES.md, 1.1): format 1, the
//! Demolition Derby; formats 5 and 6, both Touge kinds, and a head to head.
//! The third switch (`+0x44`) is an online session's; whoever runs such a race
//! chooses [`ONLINE`].

/// One set of scales.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// Added to the length of the player's hull (m).
    pub range: f32,
    pub behind: f32,
    pub ahead: f32,
    pub away: f32,
    /// How far ahead of the player's centre a rival still counts as beside (m).
    pub margin: f32,
    /// Both speeds must differ by more than this (m/s); below 0: always so.
    pub difference: f32,
}

/// The set of a normal race (no switch).
pub const RACE: Rule = Rule { range: 8., behind: 0.4, ahead: 0.75, away: 0.75, margin: 0.5, difference: -1. };
/// The set of a Demolition Derby (switch `+0x46`).
pub const DERBY: Rule = Rule { range: 8., behind: 0.4, ahead: 0.6, away: 0.6, margin: 0.5, difference: -1. };
/// The set of a Touge run and of a head to head (switch `+0x45`).
pub const DUEL: Rule = Rule { range: 8., behind: 0.4, ahead: 2., away: 1., margin: 0., difference: -1. };
/// The set of an online session (switch `+0x44`), unless it is a derby. In
/// both games the car in front is the heavy one of a push from behind.
pub const ONLINE: Rule = Rule { range: 8., behind: 0.5, ahead: 2., away: 1., margin: 0., difference: 0. };

fn lanes(b: &[u32], o: usize) -> [f32; 4] {
    std::array::from_fn(|i| f32::from_bits(b[o / 4 + i]))
}

/// The lane order of the original's horizontal sums.
fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    (a[3] * b[3] + a[1] * b[1]) + (a[2] * b[2] + a[0] * b[0])
}

impl Rule {
    /// The set of an event: a Demolition Derby, a Touge run or head to head
    /// (`duel`), or a race.
    pub fn of_event(derby: bool, duel: bool) -> Self {
        match (derby, duel) {
            (true, _) => DERBY,
            (_, true) => DUEL,
            _ => RACE,
        }
    }

    /// The scale of `rival`; `hull_length` is the player's (`+0xED6C - +0xED88`).
    pub fn scale(&self, rival: &[u32], player: &[u32], hull_length: f32) -> f32 {
        let (p, r) = (lanes(player, 0x1610), lanes(rival, 0x1610));
        let d: [f32; 4] = std::array::from_fn(|k| p[k] - r[k]);
        let forward = lanes(player, 0x1600);
        let reach = hull_length + self.range;
        if dot(d, d) >= reach * reach || dot(lanes(player, 0x15c0), forward) <= 0. {
            return self.away;
        }
        let speed = |b: &[u32]| f32::from_bits(b[0x1648 / 4]);
        if (speed(rival) - speed(player)).abs() <= self.difference {
            return self.away;
        }
        let along = dot(d, forward);
        if along < reach && along > -self.margin {
            self.behind
        } else if along > -reach && along < self.margin {
            self.ahead
        } else {
            self.away
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A car at (x, z) that points and drives along +z.
    fn car(x: f32, z: f32, speed: f32) -> Vec<u32> {
        let mut b = vec![0u32; 0x2200 / 4];
        for (o, v) in [(0x15c8, speed), (0x1648, speed), (0x1608, 1.), (0x1610, x), (0x1618, z), (0x161c, 1.)] {
            b[o / 4] = v.to_bits();
        }
        b
    }

    #[test]
    fn a_rival_is_lightest_beside_and_behind_the_player() {
        let player = car(0., 0., 30.);
        let at = |x, z| RACE.scale(&car(x, z, 30.), &player, 4.5);
        assert_eq!(at(0., -12.), 0.4);
        assert_eq!(at(3., 0.4), 0.4);
        // Ahead by more than the margin, and beyond 4.5 + 8 m.
        assert_eq!(at(3., 0.6), 0.75);
        assert_eq!(at(0., -12.6), 0.75);
        assert_eq!(at(0., 40.), 0.75);
    }

    #[test]
    fn a_duel_weighs_the_rival_ahead_down_and_a_derby_lightens_everybody() {
        let player = car(0., 0., 30.);
        let at = |rule: Rule, z| rule.scale(&car(0., z, 30.), &player, 4.5);
        let duel = Rule::of_event(false, true);
        assert_eq!([at(duel, -6.), at(duel, 0.1), at(duel, 6.), at(duel, 40.)], [0.4, 2., 2., 1.]);
        let derby = Rule::of_event(true, false);
        assert_eq!([at(derby, -6.), at(derby, 6.), at(derby, 40.)], [0.4, 0.6, 0.6]);
        assert_eq!(Rule::of_event(false, false), RACE);
    }

    #[test]
    fn online_the_car_in_front_is_heavy_unless_both_are_equally_fast() {
        let player = car(0., 0., 30.);
        let at = |z, speed| ONLINE.scale(&car(0., z, speed), &player, 4.5);
        assert_eq!([at(-6., 31.), at(-0.1, 31.), at(0.1, 29.), at(6., 29.)], [0.5, 0.5, 2., 2.]);
        assert_eq!([at(-6., 30.), at(6., 30.), at(-12.6, 31.), at(12.6, 29.)], [1.; 4]);
        // Only online: elsewhere equal speeds change nothing.
        assert_eq!(RACE.scale(&car(0., -6., 30.), &player, 4.5), 0.4);
    }

    #[test]
    fn a_player_who_stands_or_reverses_lightens_nobody() {
        for speed in [0., -3.] {
            assert_eq!(RACE.scale(&car(0., -6., 30.), &car(0., 0., speed), 4.5), 0.75);
        }
    }
}
