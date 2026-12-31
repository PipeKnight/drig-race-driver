//! Which cars' bodies give way in a crash: the original's 0x5BB5C0.
//!
//! Once per frame it removes the deformation callbacks of every car and
//! registers them again (0xA06A10) for the four cars nearest to the player's,
//! his own included, within 200 m. A car without them takes a push whole, as
//! a rigid body: it loses wheels more easily, but its body bends no wheel and
//! no impact destroys its engine. docs/RIVAL_CONTACT_RULES.md section 2.
//!
//! The port dents the far cars too (`deforming_group_frame`, `rigid` owners),
//! so every car shows what it went through.

/// Cars that give way, the player's included.
pub const CARS: usize = 4;
/// Squared distance limit, m^2 (0xCE0638).
pub const DISTANCE_SQUARED: f32 = 40000.;

/// Whether each car's body gives way, by its distance to the car `player`.
pub fn give_way(player: usize, positions: &[[f32; 3]]) -> Vec<bool> {
    let player = positions[player];
    let squared = |p: &[f32; 3]| (0..3).map(|k| (p[k] - player[k]).powi(2)).sum::<f32>();
    let mut order: Vec<(f32, usize)> = positions.iter().map(squared).zip(0..).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut near = vec![false; positions.len()];
    for (distance, i) in order.into_iter().take(CARS) {
        near[i] = distance < DISTANCE_SQUARED;
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_nearest_cars_within_200_m_give_way() {
        let at = |x: f32| [x, 0., 0.];
        assert_eq!(
            give_way(1, &[at(90.), at(0.), at(-10.), at(30.), at(50.), at(-60.)]),
            [false, true, true, true, true, false]
        );
        assert_eq!(give_way(0, &[at(5.), at(204.), at(206.)]), [true, true, false]);
    }
}
