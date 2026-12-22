//! Garage ambience (docs/AUDIO_RESEARCH.md §56): while the garage is shown
//! 0x44A9D0 plays the AutoPlay `fe_garage_<level>` of autoplaybanks.bin (bank
//! `gar_level<level>`). Its looping sample is a flat stereo bed on the Sense Of
//! Speed group; the others are one-shots placed at random around the world
//! origin on the Ambience group, at most five at once. Presentation only.
use crate::{
    ambience_audio::{AutoPlay, Event},
    hud_audio::Sound,
    speaker_pan::{Gains, front},
};
use std::{path::Path, sync::Arc};

/// The bed's mix group (0x5FC in 0x44A9D0).
pub const BED_GROUP: usize = 20;
/// One-shot slots (0x4200F0 stops five).
pub const SLOTS: usize = 5;
/// The bed's mixer slots, left and right channel: the shared mixer pans mono sounds.
pub const BED: [usize; 2] = [SLOTS, SLOTS + 1];
/// The original decides once per frame; the port at 60 frames a second [I].
pub const DELTA: f32 = 1. / 60.;

/// Channel gains of the bed's two sides (no position, no distance).
pub fn bed_pan(side: usize) -> Gains {
    front(if side == 0 { [1., 0.] } else { [0., 1.] })
}

#[derive(Clone, Copy, Debug)]
struct Shot {
    sample: usize,
    position: [f32; 3],
    /// Seconds left of its playback.
    left: f32,
}

/// The five slots and the bed of one garage.
pub struct Garage {
    play: Arc<AutoPlay>,
    /// Every sound the mixer needs: the bank's and the bed's two sides.
    sounds: Arc<[Sound]>,
    bed: Option<([usize; 2], f32)>,
    started: bool,
    /// The slot the next draw is for (starts at 1, advances on every passed draw).
    next: usize,
    shots: [Option<Shot>; SLOTS],
    random: u32,
}

impl Garage {
    /// The garage of `level` (1 to 5, the garage phase); `None` without its AutoPlay.
    pub fn load(root: &Path, level: i32, seed: u32) -> Result<Option<Self>, String> {
        let name = format!("fe_garage_{}", level.clamp(1, 5));
        Ok(AutoPlay::load(root, &name)?.map(|play| Self::new(play, seed)))
    }

    pub fn new(play: Arc<AutoPlay>, seed: u32) -> Self {
        let mut sounds = play.sounds.to_vec();
        // 0x44A9D0 starts the AutoPlay's first sample as the bed.
        let bed = play.samples.first().filter(|s| s.looped).and_then(|s| {
            let stereo = sounds[s.sound?].clone();
            let at = sounds.len();
            for side in 0..2 {
                sounds.push(Sound {
                    pcm: stereo.pcm.chunks_exact(stereo.channels).map(|f| f[side.min(f.len() - 1)]).collect(),
                    channels: 1,
                    rate: stereo.rate,
                    looped: true,
                });
            }
            Some(([at, at + 1], s.min_vol))
        });
        Self { play, sounds: sounds.into(), bed, started: false, next: 1, shots: [None; SLOTS], random: seed | 1 }
    }

    pub fn sounds(&self) -> Arc<[Sound]> {
        self.sounds.clone()
    }

    pub fn name(&self) -> &str {
        &self.play.name
    }

    /// One-shots playing.
    pub fn active(&self) -> usize {
        self.shots.iter().flatten().count()
    }

    /// As `ambience_audio::Field`: the game's generator is not reproduced [I].
    fn next(&mut self) -> u32 {
        self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.random >> 8
    }
    fn uniform(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.next() & 0xff_ffff) as f32 / 16_777_216.
    }

    /// One frame of 0x44A9D0. The bed's `Level` carries no position: its slots are [`BED`].
    pub fn tick(&mut self, dt: f32, out: &mut Vec<Event>) {
        if let Some((sounds, _)) = self.bed.filter(|_| !self.started) {
            for (slot, sound) in BED.into_iter().zip(sounds) {
                out.push(Event::Start { slot, sound, looped: true });
            }
            self.started = true;
        }
        for shot in &mut self.shots {
            if let Some(s) = shot {
                s.left -= dt;
                if s.left <= 0. {
                    *shot = None;
                }
            }
        }
        if self.uniform(0., 1.) < self.play.density {
            let slot = self.next;
            self.next = (self.next + 1) % SLOTS;
            if self.shots[slot].is_none() {
                self.shoot(slot, out);
            }
        }
        self.levels(out);
    }

    /// The levels again (the listener moves every drawn frame).
    pub fn levels(&self, out: &mut Vec<Event>) {
        if let Some((_, db)) = self.bed.filter(|_| self.started) {
            for slot in BED {
                out.push(Event::Level { slot, db, position: [0.; 3], min_distance: 0., max_distance: 0. });
            }
        }
        for (slot, shot) in self.shots.iter().enumerate() {
            let Some(shot) = shot else { continue };
            let s = &self.play.samples[shot.sample];
            out.push(Event::Level {
                slot,
                db: s.max_vol,
                position: shot.position,
                min_distance: s.min_distance,
                max_distance: s.max_distance,
            });
        }
    }

    /// 0x444670: one sample drawn over the whole AutoPlay; the looping one and a
    /// draw above its probability leave the slot empty.
    fn shoot(&mut self, slot: usize, out: &mut Vec<Event>) {
        let count = self.play.samples.len() as u32;
        if count == 0 {
            return;
        }
        let odds = (self.next() % 10) as f32 * 0.1;
        let sample = (self.next() % count) as usize;
        let s = &self.play.samples[sample];
        let (Some(sound), false, true) = (s.sound, s.looped, odds <= s.probability) else { return };
        let (min, max) = (s.min_spawn, s.max_spawn);
        // Per axis: a radius, then a place within it on either side of the origin.
        let position = [(); 3].map(|()| {
            let radius = self.uniform(min, max);
            self.uniform(-radius, radius)
        });
        let pcm = &self.sounds[sound];
        let left = (pcm.pcm.len() / pcm.channels.max(1)) as f32 / pcm.rate as f32;
        self.shots[slot] = Some(Shot { sample, position, left });
        out.push(Event::Start { slot, sound, looped: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambience_audio::Sample;

    fn sample(name: &str, sound: usize, looped: bool, probability: f32) -> Sample {
        Sample {
            name: name.into(),
            sound: Some(sound),
            min_speed: 0.,
            max_speed: 0.,
            min_vol: if looped { 0. } else { -48. },
            max_vol: if looped { -48. } else { -3. },
            probability,
            min_distance: 50.,
            max_distance: 100.,
            min_spawn: 50.,
            max_spawn: 100.,
            looped,
        }
    }

    fn garage(density: f32, probability: f32) -> Garage {
        let sound = |channels: usize, looped| Sound {
            pcm: (0..100 * channels).map(|i| (i % channels) as f32).collect(),
            channels,
            rate: 100,
            looped,
        };
        Garage::new(
            Arc::new(AutoPlay {
                name: "fe_garage_1".into(),
                bank: "gar_level1".into(),
                density,
                max_loopers: 0,
                samples: vec![sample("bed", 0, true, 0.), sample("clang", 1, false, probability)],
                master: None,
                sounds: vec![sound(2, true), sound(1, false)].into(),
            }),
            7,
        )
    }

    #[test]
    fn the_bed_starts_once_and_keeps_its_sides() {
        let mut g = garage(0., 1.);
        let mut out = Vec::new();
        for _ in 0..10 {
            g.tick(DELTA, &mut out);
        }
        let starts: Vec<_> = out.iter().filter(|e| matches!(e, Event::Start { .. })).copied().collect();
        assert_eq!(starts, [
            Event::Start { slot: BED[0], sound: 2, looped: true },
            Event::Start { slot: BED[1], sound: 3, looped: true },
        ]);
        let sounds = g.sounds();
        assert!(sounds[2].pcm.iter().all(|v| *v == 0.) && sounds[3].pcm.iter().all(|v| *v == 1.));
        assert_eq!((sounds[2].pcm.len(), sounds[2].channels), (100, 1));
        assert!(out.iter().any(|e| matches!(e, Event::Level { slot, db, .. } if *slot == BED[0] && *db == 0.)));
        assert_eq!(g.active(), 0);
    }

    #[test]
    fn one_shots_fill_five_slots_around_the_origin() {
        let mut g = garage(1., 1.);
        let mut out = Vec::new();
        let mut most = 0;
        for _ in 0..600 {
            g.tick(DELTA, &mut out);
            most = most.max(g.active());
        }
        assert_eq!(most, SLOTS);
        let mut shots = 0;
        for e in &out {
            match e {
                Event::Start { slot, looped: false, sound } => {
                    assert!(*slot < SLOTS && *sound == 1);
                    shots += 1;
                }
                Event::Level { slot, db, position, .. } if *slot < SLOTS => {
                    assert_eq!(*db, -3.);
                    assert!(position.iter().all(|v| v.abs() <= 100.));
                }
                _ => {}
            }
        }
        // One second each, five at once, for ten seconds.
        assert!((35..=55).contains(&shots), "{shots}");
        // A probability of 0.1 passes 2 draws in 10 (the draw is 0, 0.1 ... 0.9).
        let mut rare = garage(1., 0.1);
        out.clear();
        for _ in 0..20_000 {
            rare.tick(1., &mut out);
        }
        let shots = out.iter().filter(|e| matches!(e, Event::Start { looped: false, .. })).count();
        // Half of the draws take the bed's sample.
        assert!((1_800..2_200).contains(&shots), "{shots}");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_garage_has_a_bed_and_one_shots() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        for level in 1..=5 {
            let mut g = Garage::load(&root, level, 1).unwrap().expect("fe_garage AutoPlay");
            assert!(g.bed.is_some(), "level {level}: no bed");
            assert!(g.play.samples.iter().all(|s| s.sound.is_some()), "level {level}: a sample is missing");
            let mut out = Vec::new();
            let mut busy = 0;
            for _ in 0..3600 {
                g.tick(DELTA, &mut out);
                busy += g.active();
            }
            let shots = out.iter().filter(|e| matches!(e, Event::Start { looped: false, .. })).count();
            let rms = |s: &Sound| (s.pcm.iter().map(|v| v * v).sum::<f32>() / s.pcm.len() as f32).sqrt();
            for (s, sound) in g.play.samples.iter().filter_map(|s| Some((s, &g.sounds[s.sound?]))) {
                let peak = sound.pcm.iter().fold(0_f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.005 && rms(sound) < 0.4, "{}: peak {peak} rms {}", s.name, rms(sound));
            }
            let ([left, _], _) = g.bed.unwrap();
            println!(
                "level {level}: {} samples, bed {:.1} s at {:.1} dB, {shots} one-shots a minute, {:.2} at once",
                g.play.samples.len(),
                g.sounds[left].pcm.len() as f32 / g.sounds[left].rate as f32,
                20. * rms(&g.sounds[left]).log10(),
                busy as f32 / 3600.,
            );
            assert!(shots > 0);
        }
    }
}
