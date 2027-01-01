//! The smoke behind the cars that stand in the race intro: the original's
//! `V_Exhaust_Smoke` (0x645440, docs/FRONT_END_FLOW.md "Smoke of the standing
//! cars"). `race_start` says while which intro; `effect_systems` moves and
//! draws it with the tyre smoke. Presentation only.
use bevy::prelude::*;
use grid_tools::tyre_audio::wheel_anchors;
use std::path::Path;

use crate::{
    effect_systems::{self, EffectSystems, Frame, Start, User},
    race_start::{BLACK_LEFT_OUT, Presentation},
    scene_load::{Field, LowLod},
};

const SYSTEM: &str = "V_Exhaust_Smoke";
/// The part that carries the player's smoke, where the car has it.
const EXHAUST: &str = "x0_exhaust";

#[derive(Resource)]
struct ExhaustSmoke {
    /// The player's exhaust in the frame its car is drawn in.
    exhaust: Option<Mat4>,
    cars: usize,
    held: Vec<u64>,
    on: bool,
    /// The smoke has lived through the black that the start leaves out.
    aged: bool,
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    field: &Field,
    lods: &[LowLod],
) -> Result<(), Box<dyn std::error::Error>> {
    effect_systems::add(app, root, &[SYSTEM])?;
    let exhaust = (field.car_model.first())
        .and_then(|&model| lods.get(model)?.smoke_nodes.iter().find(|(name, _)| *name == EXHAUST))
        .map(|(_, node)| *node);
    println!("exhaust_smoke enabled=true cars={} player_exhaust={}", field.car_model.len(), exhaust.is_some());
    app.insert_resource(ExhaustSmoke { exhaust, cars: field.car_model.len(), held: Vec::new(), on: false, aged: false })
        .add_systems(
            Update,
            update
                .after(super::replay::control)
                .after(super::drive_present)
                .after(crate::ground_effect_assets::validation_camera)
                .before(effect_systems::present),
        );
    Ok(())
}

/// Where a car smokes from: between its rear wheels, along the car. Only the
/// player's car looks for its own exhaust first.
fn source(exhaust: Option<Mat4>, anchors: [[f32; 3]; 4]) -> Mat4 {
    let [left, right, ..] = anchors.map(Vec3::from_array);
    exhaust.unwrap_or_else(|| Mat4::from_translation(left.midpoint(right)))
}

impl ExhaustSmoke {
    /// `source` gives the place in the world a car smokes from. The original
    /// places every system once, when it switches the smoke on.
    fn switch(&mut self, on: bool, effects: &mut EffectSystems, source: impl Fn(usize) -> Option<Mat4>) {
        if self.on == on {
            return;
        }
        self.on = on;
        self.aged = false;
        for id in self.held.drain(..) {
            effects.stop(id);
        }
        if !on {
            return;
        }
        for place in (0..self.cars).filter_map(source) {
            let (_, turn, place) = place.to_scale_rotation_translation();
            self.held.extend(effects.start(Start {
                user: User::Intro,
                effect: SYSTEM,
                // The emitters' own offsets stay in the world's axes (0x898C9A), so
                // the smoke stands beside or behind a car as its grid heads.
                frame: Frame::World,
                place,
                turn,
                // `fake_car_speed`: neither emitter inherits it.
                velocity: Vec3::ZERO,
                strength: 1.,
                // `smoke_emitter_rate` is read and never used: the file's own.
                rate: None,
                lasts: true,
            }));
        }
    }

    /// The start comes [`BLACK_LEFT_OUT`] sooner than in the original (owner's
    /// decision). The smoke lives that time in one frame, which is black, so the
    /// haze is as thin at the lights as the original's.
    fn live_through(&mut self, black: bool, effects: &mut EffectSystems) {
        if black && !self.on && !self.aged {
            self.aged = true;
            effects.age(User::Intro, BLACK_LEFT_OUT);
        }
    }
}

fn update(
    mut smoke: ResMut<ExhaustSmoke>,
    mut effects: ResMut<EffectSystems>,
    driving: Res<super::Driving>,
    presentation: Option<Res<Presentation>>,
) {
    let on = presentation.as_ref().is_some_and(|p| p.cars_smoke());
    let exhaust = smoke.exhaust;
    smoke.switch(on, &mut effects, |car| {
        let runtime = match car {
            0 => &driving.runtime,
            k => driving.opponents.as_ref()?.multi.cars.get(k)?,
        };
        let anchors = wheel_anchors(&runtime.state.car.owner.vehicle);
        Some(driving.shown_pose(car)? * source(exhaust.filter(|_| car == 0), anchors))
    });
    smoke.live_through(presentation.is_some_and(|p| p.behind_black()), &mut effects);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANCHORS: [[f32; 3]; 4] = [[0.7, 0.3, -1.3], [-0.7, 0.3, -1.3], [0.7, 0.3, 1.2], [-0.7, 0.3, 1.2]];

    #[test]
    fn a_car_smokes_between_its_rear_wheels_or_from_the_exhaust_it_has() {
        assert_eq!(source(None, ANCHORS), Mat4::from_translation(Vec3::new(0., 0.3, -1.3)));
        let own = Mat4::from_translation(Vec3::new(0.4, 0.2, -2.));
        assert_eq!(source(Some(own), ANCHORS), own);
    }

    #[test]
    #[ignore = "needs the local GRID installation"]
    fn standing_cars_smoke_until_the_intro_ends() {
        let root: std::path::PathBuf = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required").into();
        let mut effects = EffectSystems::of(&root, &[SYSTEM]);
        let mut smoke = ExhaustSmoke { exhaust: None, cars: 3, held: Vec::new(), on: false, aged: false };
        // Two cars on a grid that heads along +X; the third is not there.
        let heading = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let pose = |car: usize| {
            (car < 2).then(|| {
                Mat4::from_rotation_translation(heading, Vec3::new(20. * car as f32, 5., 100.)) * source(None, ANCHORS)
            })
        };
        let run = |smoke: &mut ExhaustSmoke, effects: &mut EffectSystems, on: bool, frames: usize| {
            for _ in 0..frames {
                smoke.switch(on, effects, pose);
                effects.step(1. / 60., |_| None);
            }
        };
        run(&mut smoke, &mut effects, false, 10);
        assert!(effects.is_empty());
        run(&mut smoke, &mut effects, true, 600);
        assert_eq!(effects.names(), [SYSTEM; 2]);
        // Each: 24 a second for 1.4 s and 4 a second for 8 s.
        let count = effects.particles().count();
        assert!((110..150).contains(&count), "{count}");
        let mut hanging = [Vec3::ZERO; 2];
        let mut hung = [0.; 2];
        for p in effects.particles() {
            // Its own car's rear axle is 1.3 m behind the car's middle.
            let car = usize::from(p.position.x > 8.);
            let at = p.position - Vec3::new(20. * car as f32 - 1.3, 5.3, 100.);
            assert!((-9. ..1.6).contains(&at.x) && at.z.abs() < 4.5, "{p:?}");
            if p.life > 5. {
                hanging[car] += at;
                hung[car] += 1.;
            }
        }
        // The hanging smoke drifts backwards from 2 m along the world's -Z, here
        // the car's left.
        for middle in [hanging[0] / hung[0], hanging[1] / hung[1]] {
            assert!((middle.z + 2.).abs() < 0.8 && (-1.8..0.2).contains(&middle.x), "{middle}");
        }
        // The smoke in the air outlives the intro.
        run(&mut smoke, &mut effects, false, 60);
        let left = effects.particles().count();
        assert!(left > 20 && left < count, "{left}");
        // The black ages it once, like 0.8 s of the race; nothing new is born.
        let lived: Vec<(f32, Vec3)> = effects.particles().map(|p| (p.age, p.position)).collect();
        smoke.live_through(false, &mut effects);
        assert_eq!(effects.particles().count(), left);
        smoke.live_through(true, &mut effects);
        smoke.live_through(true, &mut effects);
        let aged: Vec<(f32, Vec3)> = effects.particles().map(|p| (p.age, p.position)).collect();
        assert!(!aged.is_empty() && aged.len() < left, "{} of {left}", aged.len());
        for (age, at) in aged {
            assert!(lived.iter().any(|(was, from)| (age - was - BLACK_LEFT_OUT).abs() < 0.001 && at.distance(*from) < 3.));
        }
        run(&mut smoke, &mut effects, false, 600);
        assert!(effects.is_empty() && smoke.held.is_empty());
    }
}
