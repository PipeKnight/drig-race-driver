//! The heat extras on a real car (docs/HEAT_MODEL.md): nothing changes while
//! they are off, and a restart takes everything back.
use super::*;
use crate::heat::{Class, Options};

const BOTH: Options = Options { tyres: true, brakes: true };

fn car(options: Options) -> Runtime {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let route = Route::new(crate::route::DONINGTON).unwrap();
    let mut car = Runtime::load(Path::new(&root), &route, &Car::new("lac").unwrap(), "slot_00", 200679).unwrap();
    car.set_heat(options, Class::Race);
    car
}

/// Full throttle, then full brake, with a little steering.
fn drive(car: &mut Runtime) {
    for tick in 0..400 {
        let braking = tick >= 300;
        let controls = Controls {
            throttle: if braking { 0. } else { 1. },
            brake: if braking { 1. } else { 0. },
            steering: 0.05,
            ..Controls::default()
        };
        car.tick(controls).unwrap();
    }
}

fn wheel_words(car: &Runtime, offset: usize) -> [f32; 4] {
    std::array::from_fn(|i| f32::from_bits(car.state.car.owner.vehicle[(0x1990 + i * 0x150 + offset) / 4]))
}

fn on_a_big_stack(test: fn()) {
    std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(test).unwrap().join().unwrap();
}

#[test]
#[ignore = "requires GRID_GAME_ROOT"]
fn switched_off_the_car_is_the_same_in_every_word() {
    on_a_big_stack(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut plain =
            Runtime::load(Path::new(&root), &route, &Car::new("lac").unwrap(), "slot_00", 200679).unwrap();
        let mut off = car(Options::default());
        assert!(off.heat().is_none());
        drive(&mut plain);
        drive(&mut off);
        assert!(plain.state.car.owner.vehicle == off.state.car.owner.vehicle);
        assert!(plain.state.car.owner.physical == off.state.car.owner.physical);
    });
}

/// The rest of the vehicle's record keeps its mark, so that the next tick does
/// not copy it (`vehicle_record.rs`).
#[test]
#[ignore = "requires GRID_GAME_ROOT"]
fn a_step_of_the_heat_writes_only_the_front_of_the_record() {
    on_a_big_stack(|| {
        let mut car = car(BOTH);
        car.state.car.owner.vehicle.seal();
        let before = car.state.car.owner.vehicle.clone();
        for _ in 0..50 {
            car.step_heat();
        }
        assert!(car.state.car.owner.vehicle != before, "the heat writes something");
        assert!(car.state.car.owner.vehicle.same_rest(&before));
    });
}

#[test]
#[ignore = "requires GRID_GAME_ROOT"]
fn switched_on_it_acts_on_grip_and_brakes_only_and_a_restart_takes_it_back() {
    on_a_big_stack(|| {
        let plain = car(Options::default());
        let mut hot = car(BOTH);
        let start = hot.heat().unwrap().clone();
        for offset in [0xe4, 0x108] {
            for (now, own) in wheel_words(&hot, offset).into_iter().zip(wheel_words(&plain, offset)) {
                assert!(now < own && now > own * 0.8, "{offset:x}: {now} of {own}");
            }
        }
        let words = hot.state.car.owner.vehicle.clone();
        let mut changed: Vec<usize> = (0..words.len())
            .filter(|&k| words[k] != plain.state.car.owner.vehicle[k])
            .map(|k| (k * 4 - 0x1990) % 0x150)
            .collect();
        changed.sort_unstable();
        changed.dedup();
        assert_eq!(changed, [0xe4, 0x108]);
        drive(&mut hot);
        let after = hot.heat().unwrap().clone();
        for (before, now) in start.wheels.iter().zip(&after.wheels) {
            assert!(now.disc > before.disc + 20. && now.surface != before.surface, "{now:?}");
            assert_eq!(now.build, before.build, "the car's own values never move");
        }
        hot.reset();
        assert_eq!(hot.heat(), Some(&start));
        assert!(hot.state.car.owner.vehicle == words || hot.deformation_enabled);
    });
}
