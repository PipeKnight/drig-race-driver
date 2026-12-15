//! Career carry-over of cosmetic damage between events (FIDELITY_BACKLOG
//! row 144, docs/CAREER_DAMAGE_CARRY.md).
//!
//! The original keeps a history item per livery (0x622360, 0x30 bytes). At a
//! race end 0x60F950 adds the race distance to +0x18 (distance since the
//! last wash) and the terminal-damage count to +0x1C, but only for an owned
//! car in its `_user` (team) livery [D]. When the next race loads its cars,
//! 0x656F80 turns them into the starting dirt, scratch and dent levels with
//! 0x63D0B0 [D]. Selling the car clears both (0x5E96F0, 0x5E96E0) [D].
//!
//! The same race end packs the player's deformation body into the vehicle
//! history item (0x98A5E0 into +0x68, valid flag +0x394) and 0x656F80
//! restores it in the next race (0x63D380, `deformation`) [D].

use super::data::Vehicle;

/// One owned car's carried wear: livery history +0x18 and +0x1C [D].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Carry {
    /// Metres raced since the last wash (+0x18, a float in the original).
    pub wash_m: f32,
    /// Races that ended in terminal damage (+0x1C) [I: stats +0x98, the
    /// same count the career speech reads as `terminalDamageCount`].
    pub terminal_damage: u32,
    /// The deformation snapshot of the last race in this car (vehicle
    /// history +0x68, valid when +0x394 is set) [D]. A purchase starts
    /// without one (0x656100 clears it) [D].
    pub deformation: Option<Snapshot>,
}

/// A 0x32C-byte deformation snapshot (0x98A5E0).
pub type Snapshot = grid_world::deformation_snapshot::Snapshot;

/// A snapshot as lowercase hex, the form the save and the race profile use.
pub fn snapshot_hex(snapshot: &Snapshot) -> String {
    snapshot.iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads [`snapshot_hex`]; None unless exactly 0x32C bytes of hex.
pub fn snapshot_from_hex(text: &str) -> Option<Snapshot> {
    let text = text.as_bytes();
    if text.len() != 2 * grid_world::deformation_snapshot::BYTES {
        return None;
    }
    let mut out = [0; grid_world::deformation_snapshot::BYTES];
    for (byte, pair) in out.iter_mut().zip(text.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

impl Carry {
    /// 0x60F950 [D]: a race end with this car in its team livery.
    pub fn record_race(&mut self, distance_m: f32, terminal_damage: u32) {
        if distance_m.is_finite() && distance_m > 0. {
            self.wash_m += distance_m;
        }
        self.terminal_damage = self.terminal_damage.saturating_add(terminal_damage);
    }
}

/// The starting cosmetic levels of a carried car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Maintained {
    /// The race's starting dirt, 0..1 (the mud task's per-car scalar).
    pub dirt: f32,
    /// Written to car +0xC7AC as `255 - scratches * 255` (0x997480); no
    /// reader of that byte was found [I: no visible effect].
    pub scratches: f32,
    /// Written to car +0xC7A8 (0x9974A0); no reader found [I].
    pub dents: f32,
}

/// The divisors of the carry object (0x63D040 sets all three to 1.0 and
/// nothing else writes them [D]): one percent per mile, and per crash.
const DIVISORS: [f32; 3] = [1.0; 3];

/// 0x63D0B0 [D]: miles since the wash raise dirt and scratches, terminal
/// crashes raise dents, each to the car's `max_maintained_*` at 100.
pub fn maintained(vehicle: &Vehicle, carry: &Carry) -> Maintained {
    // 0xA7DB90: kilometres to miles.
    let miles = carry.wash_m * 0.001 * 0.621_371_2;
    let level = |n: f32, divisor: f32| (n / divisor * 0.01).clamp(0., 1.);
    Maintained {
        dirt: level(miles, DIVISORS[0]) * vehicle.max_maintained_dirt,
        scratches: level(miles, DIVISORS[1]) * vehicle.max_maintained_scratches,
        dents: level(carry.terminal_damage as f32, DIVISORS[2]) * vehicle.max_maintained_dents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vehicle(dirt: f32, scratches: f32, dents: f32) -> Vehicle {
        Vehicle {
            id: 1,
            stem: "car".into(),
            region: None,
            class_id: 0,
            purchasable: true,
            purchase_price: 0,
            sale_price: 0,
            can_enter_le_mans: false,
            max_maintained_dirt: dirt,
            max_maintained_scratches: scratches,
            max_maintained_dents: dents,
        }
    }

    const MILE: f32 = 1609.344;

    #[test]
    fn levels_rise_one_percent_per_mile_and_per_crash_up_to_the_car_maximum() {
        let v = vehicle(0.8, 0.5, 1.0);
        assert_eq!(maintained(&v, &Carry::default()), Maintained::default());
        let m = maintained(&v, &Carry { wash_m: 25. * MILE, terminal_damage: 3, deformation: None });
        assert!((m.dirt - 0.25 * 0.8).abs() < 1e-5, "{m:?}");
        assert!((m.scratches - 0.25 * 0.5).abs() < 1e-5, "{m:?}");
        assert!((m.dents - 0.03).abs() < 1e-6, "{m:?}");
        let full = maintained(&v, &Carry { wash_m: 400. * MILE, terminal_damage: 250, deformation: None });
        assert_eq!(full, Maintained { dirt: 0.8, scratches: 0.5, dents: 1.0 });
    }

    #[test]
    fn a_car_whose_maxima_are_zero_carries_nothing() {
        let m = maintained(&vehicle(0., 0., 0.), &Carry { wash_m: 1e6, terminal_damage: 9, deformation: None });
        assert_eq!(m, Maintained::default());
    }

    #[test]
    fn races_add_distance_and_terminal_damage() {
        let mut c = Carry::default();
        c.record_race(5000., 0);
        c.record_race(2500.5, 1);
        c.record_race(f32::NAN, 0);
        c.record_race(-3., 0);
        assert_eq!(c, Carry { wash_m: 7500.5, terminal_damage: 1, deformation: None });
    }

    #[test]
    fn a_snapshot_round_trips_through_hex_and_a_bad_one_is_refused() {
        let mut s = [0u8; grid_world::deformation_snapshot::BYTES];
        s.iter_mut().enumerate().for_each(|(i, b)| *b = (i * 7) as u8);
        let hex = snapshot_hex(&s);
        assert_eq!(hex.len(), 2 * s.len());
        assert_eq!(snapshot_from_hex(&hex), Some(s));
        assert_eq!(snapshot_from_hex(&hex[2..]), None);
        assert_eq!(snapshot_from_hex(&hex.replacen("0", "g", 1)), None);
    }
}
