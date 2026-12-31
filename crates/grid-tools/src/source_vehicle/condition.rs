//! The damage of a car that another program drives (row 871,
//! docs/ONLINE_RACE_PLAN.md section 5): its owner alone says what is broken.
//! A contact in this program's world still dents the copy, but its levels,
//! parts, wheels and tyres change only by [`MultiRuntime::take_condition`].
use super::{Runtime, byte, multi::MultiRuntime};
use crate::loose_parts::State;
use grid_world::Error;

/// Damage levels of a car: vehicle +CDF0, driveshaft to brakes
/// (docs/MECHANICAL_DAMAGE.md section 2).
pub const LEVELS: usize = 18;
const FIRST_LEVEL: usize = 0xcdf0;
/// Handling status, 7 while the car runs, and its argument.
const STATUS: usize = 0xd234;
const STATUS_WHEEL: usize = 0xd238;
const RUNNING: u8 = 7;
/// Deformation mode, 1 after an impact that ends the race.
const IMPACT: usize = 0xc7a0;
const FLAT: usize = 0x22e0;

/// What is broken on a car.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    /// In 255ths.
    pub levels: [u8; LEVELS],
    pub status: u8,
    pub wheel: u8,
    /// One bit for each wheel (RL, RR, FL, FR).
    pub flat: u8,
    pub lost: u8,
    /// The model's parts in the order of their names.
    pub parts: Vec<State>,
}

impl Condition {
    pub fn of(car: &Runtime) -> Self {
        let v = &car.state.car.owner.vehicle;
        let at = |o: usize| (v[o / 4] >> (o % 4 * 8)) as u8;
        let bits = |set: [bool; 4]| (0..4).map(|i| u8::from(set[i]) << i).sum();
        Self {
            levels: std::array::from_fn(|k| {
                (f32::from_bits(v[FIRST_LEVEL / 4 + k]).clamp(0., 1.) * 255.).round() as u8
            }),
            status: at(STATUS),
            wheel: at(STATUS_WHEEL),
            flat: bits(std::array::from_fn(|i| at(FLAT + i) != 0)),
            lost: bits(car.detached_wheels()),
            parts: car.parts.states.values().copied().collect(),
        }
    }

    /// Whether something changed that is seen at once, not only a level.
    pub fn differs_in_parts(&self, other: &Self) -> bool {
        (self.status, self.flat, self.lost, &self.parts) != (other.status, other.flat, other.lost, &other.parts)
    }
}

impl MultiRuntime {
    /// Car `i` is driven by another program: from here on its damage comes
    /// from [`Self::take_condition`].
    pub fn set_foreign(&mut self, i: usize) {
        self.cars[i].foreign = true;
    }

    /// Give car `i` the condition its owner's car has. Call it after every
    /// tick: the tick's contacts and wear have changed the levels.
    pub fn take_condition(&mut self, i: usize, c: &Condition) -> Result<(), Error> {
        let car = &mut self.cars[i];
        let now = Condition::of(car);
        let running = c.status == RUNNING;
        if (now.levels, now.status) != (c.levels, c.status)
            || running && car.state.car.owner.vehicle[IMPACT / 4] == 1
        {
            car.write_vehicle(|b| {
                for (k, &level) in c.levels.iter().enumerate() {
                    b[FIRST_LEVEL / 4 + k] = (f32::from(level) / 255.).to_bits();
                }
                b[STATUS / 4] = u32::from(c.status);
                byte(b, STATUS_WHEEL, c.wheel);
                if running {
                    b[IMPACT / 4] = 0;
                }
            });
        }
        let fresh = |now: u8, new: u8| (0..4).filter(move |w| (new & !now) >> w & 1 != 0);
        for wheel in fresh(now.flat, c.flat) {
            car.blow_tyre(wheel);
        }
        for wheel in fresh(now.lost, c.lost) {
            self.force_wheel_loss(i, wheel)?;
        }
        if now.parts == c.parts || now.parts.len() != c.parts.len() {
            return Ok(());
        }
        let names: Vec<&'static str> = self.cars[i].parts.states.keys().copied().collect();
        let mut closed = false;
        for ((name, was), &is) in names.into_iter().zip(now.parts).zip(&c.parts) {
            if is == State::Attached && was == State::Loose {
                closed |= self.cars[i].parts.close(name);
            } else {
                self.force_part(i, name, is)?;
            }
        }
        if closed {
            self.add_loose_wheels(i, [false; 4])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_vehicle::{
        Controls,
        assists::{Assists, Shift, Transmission},
    };

    fn pair() -> MultiRuntime {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        let events = crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap();
        MultiRuntime::lacetti(
            std::path::Path::new(&root),
            &["slot_00", "slot_05"],
            &read("GRID_CONTACT_DIRECTIONS"),
            Some(events),
        )
        .unwrap()
    }

    fn deep(test: fn()) {
        std::thread::Builder::new().stack_size(64 << 20).spawn(test).unwrap().join().unwrap();
    }

    /// Whatever happens to the copy in its world, it has what its owner has.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_copy_breaks_only_as_its_owner_says() {
        deep(|| {
            let mut owner = pair();
            let mut copy = owner.clone();
            copy.set_foreign(1);
            let go = [Controls { throttle: 1., ..Default::default() }; 2];
            let whole = Condition::of(&copy.cars[1]);
            assert_eq!((whole.status, whole.flat, whole.lost), (RUNNING, 0, 0));
            for tick in 0..240 {
                owner.tick(&go).unwrap();
                copy.tick(&go).unwrap();
                match tick {
                    // Hits in the copy's own world.
                    30 => copy.cars[1].raise_engine_damage(1., 1.),
                    60 => owner.cars[1].raise_engine_damage(0.6, 0.6),
                    90 => owner.cars[1].blow_tyre(2),
                    120 => assert!(owner.force_part(1, "bonnet", State::Loose).unwrap()),
                    150 => assert!(owner.force_part(1, "bonnet", State::Detached).unwrap()),
                    180 => assert!(owner.force_wheel_loss(1, 3).unwrap()),
                    _ => {}
                }
                let said = Condition::of(&owner.cars[1]);
                copy.take_condition(1, &said).unwrap();
                let taken = Condition::of(&copy.cars[1]);
                assert_eq!(taken, said, "tick {tick}");
            }
            let end = Condition::of(&copy.cars[1]);
            assert_eq!((end.flat, end.lost), (1 << 2, 1 << 3));
            assert_eq!(copy.cars[1].parts.state("bonnet"), Some(State::Detached));
        });
    }

    /// The copy of a car with a manual gearbox is always in its owner's gear.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_copy_changes_gear_with_its_owner() {
        deep(|| {
            let mut owner = pair();
            for i in 0..2 {
                let aids = Assists { transmission: Transmission::Manual, ..Default::default() };
                owner.set_assists(i, aids).unwrap();
            }
            let mut copy = owner.clone();
            let mut seen = std::collections::BTreeSet::new();
            for tick in 0..700u32 {
                let brake = f32::from(u8::from(tick > 500));
                let go = [Controls { throttle: 1. - brake, brake, ..Default::default() }; 2];
                match tick {
                    120 | 220 | 330 => owner.cars[1].request_shift(Shift::Up).unwrap(),
                    560 | 620 => owner.cars[1].request_shift(Shift::Down).unwrap(),
                    _ => {}
                }
                owner.tick(&go).unwrap();
                let said = crate::remote_car::State::of(&owner.cars[1], go[1]);
                crate::remote_car::change_gear(&mut copy.cars[1], &said);
                copy.tick(&go).unwrap();
                assert_eq!(copy.cars[1].gear(), owner.cars[1].gear(), "tick {tick}");
                seen.insert(owner.cars[1].gear());
            }
            assert!(seen.len() >= 3, "{seen:?}");
        });
    }
}
