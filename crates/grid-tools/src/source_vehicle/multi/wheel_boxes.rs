//! Two real cars and the boxes round their wheels (`crate::wheel_boxes`).

use super::MultiRuntime;
use crate::{car::Car, route::Route, source_vehicle::Controls, wheel_boxes::MATERIAL};

/// Two cars side by side on the grid whose bodies do not touch: open
/// wheels meet each other and the box round a closed car's body, push the
/// cars apart, and two closed cars at that distance meet nothing. With damage
/// off and on: with it the words of a car lie elsewhere during the step.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
fn open_wheels_meet_wheels_and_bodies() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = std::path::Path::new(&root);
        let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        let table = read("GRID_CONTACT_DIRECTIONS");
        let events = Some(crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap());
        let damage = crate::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS")).unwrap();
        let car = |stem: &str| Car::new(stem).unwrap();
        // The outer face of a car's wheel boxes, or of its body.
        let reach = |multi: &MultiRuntime, i: usize| match &multi.cars[i].wheel_boxes {
            Some(boxes) => boxes.reach(),
            None => multi.geometry[i].car_box(&multi.bodies()[i]).unwrap().half[0] + multi.geometry[i].query().margin,
        };
        let pairs = [("df3", "df3", true), ("fmj", "df3", true), ("fmj", "lac", true), ("lac", "lac", false)];
        for ((a, b, meets), damage) in pairs.into_iter().flat_map(|p| [(p, None), (p, Some(damage.clone()))]) {
            let dents = damage.is_some();
            let (one, two) = (car(a), car(b));
            let entries = [("slot_00", &one), ("slot_02", &two)];
            let mut multi =
                MultiRuntime::load_deforming_on(root, &Route::default(), &entries, &table, events, damage).unwrap();
            let place = |multi: &MultiRuntime, i: usize| -> [f32; 3] {
                std::array::from_fn(|k| f32::from_bits(multi.bodies()[i][0x200 / 4 + k]))
            };
            let axis = |k: usize| -> [f32; 3] {
                std::array::from_fn(|j| f32::from_bits(multi.bodies()[0][0x1d0 / 4 + k * 4 + j]))
            };
            let (side, ahead, at) = (axis(0), axis(2), place(&multi, 0));
            // Closed cars stand 5 cm apart, open wheels 5 cm into each other.
            let gap = reach(&multi, 0) + reach(&multi, 1) + if meets { -0.05 } else { 0.05 };
            let next = std::array::from_fn(|k| at[k] + side[k] * gap);
            multi.place_at_rest(1, next, ahead).unwrap();
            let apart = |multi: &MultiRuntime| -> f32 {
                let (p, q) = (place(multi, 0), place(multi, 1));
                (0..3).map(|k| (q[k] - p[k]) * side[k]).sum()
            };
            // The step leaves out pairs whose reaches are apart: the reach holds
            // every wheel box, which the hull's own reach does not.
            for i in 0..2 {
                let (body, boxes) = (&multi.bodies()[i], &multi.cars[i].wheel_boxes);
                let hull = multi.geometry[i].reach(body).unwrap();
                let wide = crate::wheel_boxes::reach(hull, &multi.geometry[i], boxes.as_ref(), body).unwrap();
                let inside = |a: [[f32; 3]; 2], b: [[f32; 3]; 2]| (0..3).all(|k| b[0][k] <= a[0][k] && a[1][k] <= b[1][k]);
                assert!(inside(hull, wide));
                if let Some(boxes) = boxes {
                    let wheels: Vec<_> = boxes.parts().iter().map(|part| part.reach(body).unwrap()).collect();
                    assert!(wheels.iter().all(|&w| inside(w, wide)) && !wheels.iter().all(|&w| inside(w, hull)));
                }
            }
            let before = apart(&multi);
            let (mut touched, mut slippery, mut away) = (false, false, true);
            for _ in 0..60 {
                multi.tick(&[Controls::default(); 2]).unwrap();
                touched |= !multi.contact_pairs().is_empty();
                for c in &multi.world.groups.contacts[..multi.last_active] {
                    if c[1] == 0 || c[2] == 0 || c[0x30 / 4] != MATERIAL {
                        continue;
                    }
                    // The normal pushes the record's first car away from the other.
                    let along: f32 = (0..3).map(|k| f32::from_bits(c[0x60 / 4 + k]) * side[k]).sum();
                    if !slippery {
                        eprintln!("  first contact {:?} along {along:.3} depth {:.4}", [c[1], c[2]], f32::from_bits(c[0x38 / 4]));
                    }
                    away &= if c[1] == 1 { along < 0.1 } else { along > -0.1 };
                    slippery = true;
                }
            }
            let after = apart(&multi);
            eprintln!("{a} {b} dents {dents}: gap {gap:.3} m, {before:.3} -> {after:.3}, touched {touched}");
            assert_eq!((touched, slippery), (meets, meets), "{a} {b}");
            assert!((0..2).all(|i| multi.retirement(i).is_none()), "{a} {b}");
            assert!(away && (!meets || after > before), "{a} {b}: {before} {after} {away}");
        }
    }).unwrap().join().unwrap();
}
