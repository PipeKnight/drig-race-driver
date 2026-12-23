//! When a car's exhaust shows a flame: the word at vehicle +0x21DC that the
//! backfire (451260) and the rev limiter (414970) raise and 634C70 reads
//! (docs/AUDIO_RESEARCH.md §58). It runs the engine controller's RPM, shift
//! and throttle steps on its own bytes, once per vehicle tick, because the
//! audio mixer stops with the sound: at volume 0 a car still backfires.
use crate::{
    engine_audio::Control,
    engine_audio_continuous::{Bank, exhaust, loads},
    engine_audio_control::{self, CONTROLLER_BYTES, VehicleEngine},
    engine_audio_shift::{self, Shift},
    mech_audio::{Backfire, Pops},
};
use std::sync::Arc;

const DT: f32 = crate::source_vehicle::DELTA;
/// The length of a pop when the car's mechanical bank is not loaded, about
/// that of the shipped detloop samples.
const POP_SECONDS: f32 = 1.;

/// What the trigger needs of a car model's engine bank, without its samples.
#[derive(Debug)]
pub struct Engine {
    shift: engine_audio_shift::Settings,
    maximum: f32,
    idle: f32,
    recorded_idle: f32,
    /// Seconds each Detonations sample plays, at curve position 0 (another
    /// car) and 1 (the focused car, 411120).
    pops: [Vec<f32>; 2],
}
impl Engine {
    pub fn of(bank: &Bank) -> Self {
        let pops = [0., 1.].map(|x| {
            let Some((mech, info)) = bank
                .mech
                .as_ref()
                .and_then(|m| Some((m, m.infos.get("Detonations")?)))
            else {
                return vec![POP_SECONDS];
            };
            let (_, pitch) = info.curve.at(x);
            let seconds = |s: &usize| {
                let sound = &mech.sounds[*s];
                sound.pcm.len() as f32 / sound.rate as f32 / pitch.clamp(0.5, 2.)
            };
            info.samples.iter().map(seconds).collect()
        });
        Self {
            shift: bank.shift,
            maximum: bank.maximum,
            idle: bank.idle,
            recorded_idle: bank.curves[1023],
            pops,
        }
    }
}

/// The backfire's voice without its sound: the time its sample still plays.
#[derive(Clone, Debug)]
struct Silent {
    engine: Arc<Engine>,
    left: f32,
    last: usize,
    random: u32,
}
impl Pops for Silent {
    fn playing(&self) -> bool {
        self.left > 0.
    }
    fn start(&mut self, x: f32) {
        let pops = &self.engine.pops[usize::from(x >= 0.5)];
        // As `Voices` picks: any sample but the previous one.
        let choices: Vec<usize> = (0..pops.len())
            .filter(|&s| s != self.last || pops.len() == 1)
            .collect();
        if choices.is_empty() {
            return;
        }
        self.random = self
            .random
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.last = choices[(self.random >> 8) as usize % choices.len()];
        self.left = pops[self.last];
    }
    fn stop(&mut self) -> bool {
        std::mem::take(&mut self.left) > 0.
    }
}

/// One car's exhaust-flame word.
#[derive(Clone)]
pub struct Trigger {
    controller: [u8; CONTROLLER_BYTES],
    shift: Shift,
    backfire: Backfire,
    voice: Silent,
    /// The focused car's backfire plays at curve position 1 (411120).
    x: f32,
}

fn put(c: &mut [u8], at: usize, value: f32) {
    c[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

impl Trigger {
    /// The state after the controller's reset (422470), as `Mixer` resets it.
    pub fn new(engine: &Arc<Engine>, focused: bool) -> Self {
        let mut controller = [0; CONTROLLER_BYTES];
        for at in [0, 0xb0, 0x2f8] {
            put(&mut controller, at, 1.);
        }
        Self {
            controller,
            shift: Shift::new(engine.shift, 0x5eed),
            backfire: Backfire::new(0x5eed),
            voice: Silent {
                engine: engine.clone(),
                left: 0.,
                last: usize::MAX,
                random: 0x2468_ace1,
            },
            x: if focused { 1. } else { 0. },
        }
    }

    /// One vehicle tick; true when the exhausts show a new flame.
    ///
    /// 414970 asks for a flame each time the limiter's cut comes back; a
    /// backfire asks when it starts. 634C70 takes the request (8 → 9), in
    /// neutral without a flame, and the next one needs the backfire to stop
    /// in between (0xB).
    pub fn tick(&mut self, control: Control) -> bool {
        // A failed car's engine speed is not a number; its exhaust stays dark.
        if !control.normalized_rpm.is_finite() || !control.throttle.is_finite() {
            return false;
        }
        let (maximum, idle) = (self.voice.engine.maximum, self.voice.engine.idle);
        let engine = VehicleEngine {
            speed: control.normalized_rpm * maximum,
            maximum,
            idle,
            delta: f64::from(DT),
        };
        let c = &mut self.controller;
        self.voice.left -= DT;
        engine_audio_control::rpm(c, engine, self.voice.engine.recorded_idle);
        let cut = c[0x64] != 0;
        loads(c, &mut self.shift, control, engine);
        if c[0x64] != 0 {
            let since = f32::from_le_bytes(c[0x324..0x328].try_into().unwrap());
            if !cut {
                self.backfire.ask();
            } else if self.backfire.flame == 9 && since > 0.5 {
                self.backfire.flame = 0xb;
                put(c, 0x324, 0.);
            }
        }
        self.backfire
            .frame(exhaust(c, &self.shift), DT, self.x, &mut self.voice);
        if self.backfire.flame != 8 {
            return false;
        }
        self.backfire.flame = 9;
        control.gear != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_audio_continuous::tests::bank;

    fn engine() -> Arc<Engine> {
        Arc::new(Engine::of(&bank()))
    }
    fn control(normalized_rpm: f32, throttle: f32, gear: u32) -> Control {
        Control {
            normalized_rpm,
            throttle,
            audible: true,
            generation: 1,
            gear,
        }
    }

    #[test]
    fn a_lift_shows_one_flame_until_the_backfire_restarts() {
        let mut t = Trigger::new(&engine(), true);
        // The first gear change is an up-shift, which backfires too.
        for _ in 0..100 {
            t.tick(control(0.9, 1., 3));
        }
        assert!((0..200).all(|_| !t.tick(control(0.9, 1., 3))));
        assert!(t.tick(control(0.9, 0., 3)));
        // Held above 0.55 RPM the backfire restarts at random intervals, each
        // with a new flame.
        let held = (0..1000).filter(|_| t.tick(control(0.9, 0., 3))).count();
        assert!((2..40).contains(&held), "{held}");
        // Below it the backfire ends.
        for _ in 0..60 {
            t.tick(control(0.3, 0., 3));
        }
        assert!((0..1000).all(|_| !t.tick(control(0.3, 0., 3))));
    }

    #[test]
    fn neutral_takes_the_request_without_a_flame() {
        let mut t = Trigger::new(&engine(), true);
        for _ in 0..200 {
            assert!(!t.tick(control(0.9, 1., 0)));
        }
        assert!(!t.tick(control(0.9, 0., 0)));
        assert_eq!(t.backfire.flame, 9);
    }

    #[test]
    fn the_limiter_shows_a_flame() {
        let mut t = Trigger::new(&engine(), false);
        assert!((0..100).any(|_| t.tick(control(1.05, 1., 2))));
    }

    /// The trigger's controller is the mixer's: same RPM, throttle and
    /// limiter inputs of the backfire on every frame of a scripted drive.
    #[test]
    fn the_trigger_follows_the_mixers_controller() {
        // A flat curve of 0.5 would put the full RPM outside the mixer's pitch
        // domain (1.5 times the recording).
        let mut bank = bank();
        Arc::get_mut(&mut bank).unwrap().curves.fill(0.68);
        let mut t = Trigger::new(&Arc::new(Engine::of(&bank)), true);
        let mut m = crate::engine_audio_continuous::Mixer::new(bank);
        for k in 0..3000u32 {
            let s = k as f32 * 0.016;
            let c = control(
                (0.65 + 0.4 * (s * 0.9).sin()).max(0.1),
                if (s * 1.7).sin() > -0.3 { 1. } else { 0. },
                1 + (k / 170) % 5,
            );
            // The mixer takes the packed control of the mailbox.
            t.tick(Control::unpack(c.pack()));
            for _ in 0..crate::engine_audio_continuous::BLOCK {
                m.sample(c);
            }
            assert_eq!(m.failure, None, "frame {k}: {c:?}");
            assert_eq!(exhaust(&t.controller, &t.shift), m.exhaust(), "frame {k}");
        }
    }
}
