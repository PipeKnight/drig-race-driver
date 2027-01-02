//! The replay's own sounds: the tape sounds of rewind, fast forward and slow motion, the paused
//! bed and the boom at the crash (docs/REPLAY.md §2.7).
//!
//! From the original [D]: 0x442B30 (the shuttle and crash cues) and 0x4430C0 (the loops) run once
//! a frame from 0x44E860 and name samples of bank 0x33, `env_swooshzing`, by their index. They
//! play on the HUD group, the paused bed on 3DSpeech: the two groups that the PausedReplay mix
//! leaves at 0 dB. The per-frame steps are taken as steps at 60 frames a second [I].
use crate::audio_mix;
use crate::hud_audio::{Sound, bank_sound};
use grid_formats::audio_dictionary;
use std::{path::Path, sync::Arc};

/// The bank, [`Sample`]'s file, by its name.
pub const BANK: &str = "env_swooshzing";
/// Groups of the tape sounds and of the paused bed (0x5EC and 0x5E8 of the group pointers at 0x5AC).
pub const TAPE_GROUP: usize = 16;
pub const BED_GROUP: usize = 15;

/// The samples used, in the order of [`NAMES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Crash,
    BedLeft,
    BedRight,
    CrashFast,
    FastForward,
    FastForwardClick,
    RewindClick,
    ShuttleIn,
    ShuttleOut,
    Rewind,
    Slow,
    /// The slow crash replay after the wreck, and its rise towards it.
    SlowAfter,
    Rise,
}
/// Indices 0x18, 0x19, 0x1A, 0x1D, 0x20, 0x21, 0x23, 0x24, 0x25, 0x26, 0x29, 0x28 and 0x17 of the bank.
const NAMES: [&str; 13] = [
    "rep_crash", "rep_crsh_paws01", "rep_crsh_paws02", "rep_fast_post", "rep_ffwd", "rep_ffwd_clk", "rep_rew_clk",
    "rep_rewff_in", "rep_rewff_out", "rep_rwd", "rep_slo_pre", "rep_slo_post", "preempt_01b",
];

pub struct Bank {
    sounds: Vec<Sound>,
}
impl Bank {
    pub fn load(root: &Path) -> Result<Arc<Self>, String> {
        let read = |path: &Path| grid_formats::game_fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
        let audio = root.join("audio");
        let dictionary = read(&audio.join("CMSamples.dic"))?;
        let dictionary = audio_dictionary::read(&dictionary).map_err(|e| format!("{e:?}"))?;
        let bank = dictionary.banks.iter().find(|b| b.name == BANK).ok_or_else(|| format!("no bank {BANK}"))?;
        let data = read(&audio.join(format!("{BANK}.{}", bank.extension)))?;
        let sounds = NAMES.iter().map(|name| {
            let index = bank.samples.iter().position(|s| s.name == *name).ok_or_else(|| format!("{BANK}: no {name}"))?;
            bank_sound(bank, index, &data)
        });
        Ok(Arc::new(Self { sounds: sounds.collect::<Result<_, _>>()? }))
    }
}

/// The replay controller's mode (+0xA30) as far as the sounds know it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// 0: no replay.
    #[default]
    Off,
    /// 1.
    Play,
    /// 2, also after a frame step.
    Pause,
    /// 5.
    Slow,
    /// 0xB: paused with rewind or fast forward held.
    Scrub,
    /// The rewind on the black screen with which an Instant Replay opens (+0x9FC set): 0x4430C0
    /// takes it for mode 3, whatever the mode is.
    Opening,
}
/// One frame of the replay.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub mode: Mode,
    /// +0xA7C: 1 at normal speed, negative backwards.
    pub shuttle: f32,
    /// The replay time and the time of the player's wreck (+0xA18), in seconds.
    pub time: f64,
    pub crash: Option<f64>,
}

/// What the mixer does, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// The one tape loop starts, or stops.
    Loop(Sample),
    StopLoop,
    /// The tape loop's level and pitch.
    Tape { db: f32, pitch: f32 },
    Shot { sample: Sample, db: f32, pitch: f32 },
    /// Ends a crash boom.
    StopCrash,
    /// Ends the rise towards the crash.
    StopRise,
    /// The paused bed's level.
    Bed(f32),
    /// The opening rewind's second loop, at this level.
    Sweep(f32),
}

const SILENT: f32 = -48.;
const BED_DB: f32 = -12.;
const TAPE_DB: f32 = -8.;
const SHUTTLE_DB: f32 = -12.;
/// The rise starts this many real seconds before the wreck, at the latest 0.1 s of the replay's time
/// before it (floats at 0xCB47DC and in 0x442B30), and only up to the slow crash replay's speed.
const RISE: f32 = 4.133_333;
const RISE_LAST: f64 = 0.1;
const RISE_SHUTTLE: f32 = 0.1;
/// Seconds in which the second loop falls evenly to nothing (0x41F460, 0x433990).
const SWEEP_FADE: f32 = 0.5;

/// The state the two functions keep between frames.
#[derive(Clone, Debug)]
pub struct Control {
    /// +0x3A4, the mode the loops follow.
    mode: Mode,
    /// +0x3A8: the loop's sample asked for last frame.
    cue: Option<Sample>,
    playing: bool,
    pitch: f32,
    bed: f32,
    /// +0x378 and the time of the last frame.
    shuttle: f32,
    time: f64,
    /// +0x373: the boom was played for this pass.
    boomed: bool,
    /// The rise (+0x384) was started for this pass.
    rising: bool,
    /// The gain of the opening rewind's second loop (+0x3B0).
    sweep: f32,
}
impl Default for Control {
    fn default() -> Self {
        Self { mode: Mode::Off, cue: None, playing: false, pitch: 1., bed: SILENT, shuttle: 1., time: 0., boomed: false, rising: false, sweep: 0. }
    }
}
impl Control {
    /// Nothing sounds and nothing is fading.
    pub fn idle(&self) -> bool {
        self.mode == Mode::Off && self.bed <= SILENT && self.sweep <= 0.
    }

    /// One frame of `dt` seconds.
    pub fn step(&mut self, input: Input, dt: f32, out: &mut Vec<Command>) {
        let frames = (dt * 60.).clamp(0., 6.);
        self.shuttle_cues(input, out);
        self.crash_cue(input, out);
        self.rise(input, out);
        self.loops(input, frames, dt, out);
        self.sweep(input.mode == Mode::Opening, dt, out);
        (self.shuttle, self.time) = (input.shuttle, input.time);
    }

    /// 0x442180: a second rewind loop, at full level and speed while the opening rewind runs.
    fn sweep(&mut self, opening: bool, dt: f32, out: &mut Vec<Command>) {
        let gain = if opening { 1. } else { (self.sweep - dt / SWEEP_FADE).max(0.) };
        if gain != self.sweep {
            self.sweep = gain;
            out.push(Command::Sweep((20. * gain.log10()).max(SILENT)));
        }
    }

    /// 0x442B30, first part: the shuttle jumps between standing and running.
    fn shuttle_cues(&self, input: Input, out: &mut Vec<Command>) {
        if matches!(input.mode, Mode::Scrub | Mode::Off) {
            return;
        }
        let (now, before) = (input.shuttle.abs(), self.shuttle.abs());
        if now <= 0.2 && before >= 0.9 {
            out.push(Command::Shot { sample: Sample::ShuttleOut, db: SHUTTLE_DB, pitch: 1. });
        }
        if now >= 0.9 && before <= 0.2 {
            out.push(Command::Shot { sample: Sample::ShuttleIn, db: SHUTTLE_DB, pitch: 1. });
        }
    }

    /// 0x442B30, second part: a boom as the picture passes the player's wreck, once until the
    /// replay turns back.
    fn crash_cue(&mut self, input: Input, out: &mut Vec<Command>) {
        let Some(crash) = input.crash.filter(|&t| t > 0. && input.mode != Mode::Off) else {
            self.boomed = false;
            return;
        };
        if input.mode == Mode::Opening {
            self.boomed = false;
            return;
        }
        let left = crash - input.time;
        // The original turns back through its rewind; the port's loop jumps.
        if input.shuttle <= 0.01 || (input.time < self.time && input.shuttle > 0.) {
            self.boomed = false;
            out.push(Command::StopCrash);
        }
        if input.mode == Mode::Pause {
            out.push(Command::StopCrash);
            if left < 0. {
                self.boomed = false;
            }
        } else if (-0.2..=0.066_666_67).contains(&left) && !self.boomed && input.shuttle > 0.01 {
            self.boomed = true;
            let shot = match input.shuttle {
                s if s < 0.04 => return,
                s if s <= 0.5 => (Sample::Crash, 1.),
                s => (Sample::CrashFast, s.clamp(0.5, 2.)),
            };
            out.push(Command::Shot { sample: shot.0, db: 0., pitch: shot.1 });
        }
    }

    /// 0x442B30, third part: in the slow crash replay a sound of 4 s rises towards the wreck. A
    /// pause, a scrub, a higher speed and the jump back to the start end it; so does leaving the
    /// replay, where the original's function does nothing [I].
    fn rise(&mut self, input: Input, out: &mut Vec<Command>) {
        let left = input.crash.filter(|&t| t > 0.).map(|t| t - input.time);
        let slow = input.mode == Mode::Play && input.shuttle <= RISE_SHUTTLE && input.time >= self.time;
        if self.rising && (!slow || left.is_none()) {
            self.rising = false;
            out.push(Command::StopRise);
        }
        let near = |left: f64| left > RISE_LAST && left < f64::from(input.shuttle * RISE);
        if slow && !self.rising && left.is_some_and(near) {
            self.rising = true;
            out.push(Command::Shot { sample: Sample::Rise, db: 0., pitch: 1. });
        }
    }

    /// 0x4430C0 after the level of the car groups: one tape loop and the paused bed.
    fn loops(&mut self, input: Input, frames: f32, dt: f32, out: &mut Vec<Command>) {
        let s = input.shuttle;
        let changed = input.mode != self.mode;
        if input.mode == Mode::Pause || changed && input.mode == Mode::Opening {
            self.pitch = 0.5;
        } else if input.mode == Mode::Opening {
            self.pitch = (self.pitch + 0.025 * frames).min(1.);
        }
        if changed {
            self.stop(out);
            self.cue = None;
        }
        self.mode = input.mode;
        let mut db = TAPE_DB;
        let cue = match input.mode {
            Mode::Off | Mode::Pause => None,
            // Asked for once; it plays on until the mode changes.
            Mode::Slow => Some(Sample::Slow),
            Mode::Opening => Some(Sample::Rewind),
            Mode::Play => {
                self.pitch = (self.pitch + 0.05 * frames).min(1.);
                if s < 0. {
                    Some(Sample::Rewind)
                } else if s > 1. {
                    Some(Sample::FastForward)
                } else if s > 0. && s < 1. {
                    // The slow crash replay: one loop up to the wreck, another after it.
                    self.pitch = 1.;
                    let after = input.crash.is_none_or(|crash| crash < input.time);
                    Some(if after { Sample::SlowAfter } else { Sample::Slow })
                } else {
                    None
                }
            }
            Mode::Scrub => {
                db = 20. * (s.abs() * 0.125 + 0.4875).log10();
                self.pitch += (s.abs() * 0.625 + 0.5 - self.pitch) * (1. - 0.96f32.powf(frames));
                // Standing at an end of the replay is silent (0.001 s in a frame).
                let moves = (input.time - self.time).abs() >= f64::from(0.06 * dt);
                match s {
                    _ if !moves => None,
                    s if s < -0.001 => Some(Sample::Rewind),
                    s if s > 0.001 => Some(Sample::FastForward),
                    _ => None,
                }
            }
        };
        if cue != self.cue {
            self.stop(out);
            if let Some(sample) = cue {
                out.push(Command::Loop(sample));
                self.playing = true;
                let click = match sample {
                    Sample::Rewind => Some(Sample::RewindClick),
                    Sample::FastForward => Some(Sample::FastForwardClick),
                    _ => None,
                };
                out.extend(click.map(|sample| Command::Shot { sample, db: 0., pitch: 1. }));
            }
            self.cue = cue;
        }
        if self.playing {
            out.push(Command::Tape { db, pitch: self.pitch.clamp(0.5, 2.) });
        }
        // The net of the steps -0.8, +2 and +4 that one frame of a mode takes.
        let bed = match (input.mode, cue) {
            (Mode::Pause | Mode::Scrub, None) => (self.bed + 1.2 * frames).min(BED_DB),
            (Mode::Scrub, _) => self.bed - 1.6 * frames,
            _ => self.bed - 0.8 * frames,
        };
        let bed = bed.max(SILENT);
        if bed != self.bed {
            self.bed = bed;
            out.push(Command::Bed(bed));
        }
    }

    fn stop(&mut self, out: &mut Vec<Command>) {
        if std::mem::take(&mut self.playing) {
            out.push(Command::StopLoop);
        }
    }
}

struct Voice {
    sample: Sample,
    position: f64,
    pitch: f32,
    /// Gains per output channel: the voice's own, and where they glide to.
    gain: [f32; 2],
    target: [f32; 2],
    ends: bool,
}

/// Seconds of a gain's glide: only against clicks [I].
const GLIDE: f32 = 0.005;

/// The voices, mixed to interleaved stereo at `rate`.
pub struct Mixer {
    bank: Option<Arc<Bank>>,
    rate: u32,
    tape: Option<Voice>,
    tape_db: f32,
    bed: Option<[Voice; 2]>,
    bed_db: f32,
    sweep: Option<Voice>,
    sweep_db: f32,
    shots: Vec<(Voice, f32)>,
    /// Levels of [`TAPE_GROUP`] and [`BED_GROUP`] in dB.
    groups: [f32; 2],
}
impl Mixer {
    pub fn new(rate: u32) -> Self {
        Self {
            bank: None,
            rate,
            tape: None,
            tape_db: SILENT,
            bed: None,
            bed_db: SILENT,
            sweep: None,
            sweep_db: SILENT,
            shots: Vec::new(),
            groups: [SILENT; 2],
        }
    }
    /// The sounds, once they are read; until then nothing sounds.
    pub fn set_bank(&mut self, bank: Arc<Bank>) {
        self.bank = Some(bank);
    }
    pub fn set_groups(&mut self, tape_db: f32, bed_db: f32) {
        self.groups = [tape_db, bed_db];
        self.level();
    }
    pub fn apply(&mut self, command: Command) {
        let voice = |sample, pitch| Voice { sample, position: 0., pitch, gain: [0.; 2], target: [0.; 2], ends: false };
        match command {
            Command::Loop(sample) => {
                self.stop_tape();
                self.tape = Some(voice(sample, 1.));
            }
            Command::StopLoop => self.stop_tape(),
            Command::Tape { db, pitch } => {
                self.tape_db = db;
                if let Some(tape) = &mut self.tape {
                    tape.pitch = pitch;
                }
            }
            Command::Shot { sample, db, pitch } => {
                // A start at full level: a one-shot begins at silence by itself.
                let mut shot = voice(sample, pitch);
                shot.gain = [audio_mix::backend_gain(db, self.groups[0], Some(0.)); 2];
                self.shots.push((shot, db));
            }
            Command::StopCrash => self.end_shots(&[Sample::Crash, Sample::CrashFast]),
            Command::StopRise => self.end_shots(&[Sample::Rise]),
            Command::Bed(db) => {
                self.bed_db = db;
                if db <= SILENT {
                    self.bed = None;
                } else if self.bed.is_none() {
                    self.bed = Some([voice(Sample::BedLeft, 1.), voice(Sample::BedRight, 1.)]);
                }
            }
            Command::Sweep(db) => {
                self.sweep_db = db;
                if db <= SILENT {
                    self.sweep = None;
                } else {
                    self.sweep.get_or_insert_with(|| voice(Sample::Rewind, 1.));
                }
            }
        }
        self.level();
    }
    fn end_shots(&mut self, samples: &[Sample]) {
        for (shot, _) in &mut self.shots {
            shot.ends |= samples.contains(&shot.sample);
        }
    }
    fn stop_tape(&mut self) {
        if let Some(mut tape) = self.tape.take() {
            tape.ends = true;
            self.shots.push((tape, SILENT));
        }
    }
    fn level(&mut self) {
        let [tape_group, bed_group] = self.groups;
        if let Some(tape) = &mut self.tape {
            tape.target = [audio_mix::backend_gain(self.tape_db, tape_group, Some(0.)); 2];
        }
        if let Some(sweep) = &mut self.sweep {
            sweep.target = [audio_mix::backend_gain(self.sweep_db, tape_group, Some(0.)); 2];
        }
        for (shot, db) in &mut self.shots {
            shot.target = if shot.ends { [0.; 2] } else { [audio_mix::backend_gain(*db, tape_group, Some(0.)); 2] };
        }
        if let Some(bed) = &mut self.bed {
            // Ten metres to the left and right of the listener, full level within nine.
            let gain = audio_mix::backend_gain(self.bed_db, bed_group, audio_mix::distance_db(10., 9., 1000.));
            for (voice, x) in bed.iter_mut().zip([-10., 10.]) {
                voice.target = audio_mix::pan_gains([x, 0., 0.]).map(|g| g * gain);
            }
        }
    }
    /// Voices held.
    pub fn active(&self) -> usize {
        self.shots.len() + usize::from(self.tape.is_some()) + usize::from(self.sweep.is_some()) + if self.bed.is_some() { 2 } else { 0 }
    }
    /// One stereo frame.
    pub fn frame(&mut self) -> [f32; 2] {
        let mut out = [0.; 2];
        let Some(bank) = &self.bank else { return out };
        let slew = 1. / (GLIDE * self.rate as f32);
        for voice in self.tape.iter_mut().chain(&mut self.sweep).chain(self.bed.iter_mut().flatten()) {
            voice.add(bank, self.rate, slew, &mut out);
        }
        self.shots.retain_mut(|(shot, _)| shot.add(bank, self.rate, slew, &mut out));
        out
    }
}
impl Voice {
    /// Adds a frame; false once the voice is over.
    fn add(&mut self, bank: &Bank, rate: u32, slew: f32, out: &mut [f32; 2]) -> bool {
        let sound = &bank.sounds[self.sample as usize];
        let frames = sound.pcm.len() / sound.channels;
        let i = self.position as usize;
        if i + 1 >= frames && !sound.looped || self.ends && self.gain == [0.; 2] {
            return false;
        }
        let part = self.position.fract() as f32;
        for (c, o) in out.iter_mut().enumerate() {
            let at = |k: usize| sound.pcm[(k % frames) * sound.channels + c.min(sound.channels - 1)];
            *o += (at(i) + (at(i + 1) - at(i)) * part) * self.gain[c];
            self.gain[c] += (self.target[c] - self.gain[c]).clamp(-slew, slew);
        }
        self.position += f64::from(sound.rate) / f64::from(rate) * f64::from(self.pitch);
        if sound.looped {
            self.position %= frames as f64;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;

    fn run(control: &mut Control, input: Input, frames: usize) -> Vec<Command> {
        let mut out = Vec::new();
        let mut input = input;
        for _ in 0..frames {
            if !matches!(input.mode, Mode::Pause | Mode::Off | Mode::Opening) {
                input.time += f64::from(input.shuttle * DT);
            }
            control.step(input, DT, &mut out);
        }
        out
    }
    fn at(mode: Mode, shuttle: f32) -> Input {
        Input { mode, shuttle, time: 20., crash: None }
    }
    fn starts(out: &[Command]) -> Vec<Sample> {
        out.iter()
            .filter_map(|c| match c {
                Command::Loop(s) | Command::Shot { sample: s, .. } => Some(*s),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn rewind_and_fast_forward_run_a_loop_with_its_click() {
        let mut c = Control::default();
        assert_eq!(run(&mut c, at(Mode::Play, 1.), 30), []);
        let out = run(&mut c, at(Mode::Play, -4.33), 30);
        assert_eq!(starts(&out), [Sample::Rewind, Sample::RewindClick]);
        assert_eq!(out.last(), Some(&Command::Tape { db: -8., pitch: 1. }));
        // Straight into fast forward: the old loop stops first.
        let out = run(&mut c, at(Mode::Play, 4.33), 30);
        assert_eq!(out[0], Command::StopLoop);
        assert_eq!(starts(&out), [Sample::FastForward, Sample::FastForwardClick]);
        assert_eq!(run(&mut c, at(Mode::Play, 1.), 30), [Command::StopLoop]);
        // The end of the replay stops a loop too.
        run(&mut c, at(Mode::Play, 4.33), 2);
        assert_eq!(run(&mut c, at(Mode::Off, 1.), 30), [Command::StopLoop]);
        assert!(c.idle());
    }

    #[test]
    fn a_pause_raises_the_bed_and_a_scrub_sounds_by_its_speed() {
        let mut c = Control::default();
        run(&mut c, at(Mode::Play, 1.), 5);
        let out = run(&mut c, at(Mode::Pause, 1.), 60);
        assert_eq!(out.last(), Some(&Command::Bed(-12.)));
        assert!((30..=31).contains(&out.len()), "36 dB at 1.2 dB a frame: {}", out.len());
        // Scrubbing: the tape loop from half speed up, the bed leaves.
        let out = run(&mut c, at(Mode::Scrub, -1.), 120);
        assert_eq!(starts(&out), [Sample::Rewind, Sample::RewindClick]);
        let Some(Command::Tape { db, pitch }) = out.last() else { panic!("{out:?}") };
        assert!((db - 20. * 0.6125f32.log10()).abs() < 1e-4 && (1.11..1.125).contains(pitch), "{db} {pitch}");
        assert!(out.contains(&Command::Bed(-48.)));
        // At the end of the recording the time stands: the loop stops.
        let mut standing = Vec::new();
        for _ in 0..3 {
            let input = Input { time: c.time, ..at(Mode::Scrub, -1.) };
            c.step(input, DT, &mut standing);
        }
        assert_eq!(standing[0], Command::StopLoop);
        assert_eq!(starts(&standing), []);
    }

    /// At 144 frames a second as at 30: the loop does not flicker and the fade takes as long.
    #[test]
    fn the_sounds_do_not_depend_on_the_frame_rate() {
        for rate in [30, 144] {
            let (mut c, mut out, dt) = (Control::default(), Vec::new(), 1. / rate as f32);
            let mut input = at(Mode::Pause, 1.);
            for _ in 0..rate / 2 {
                c.step(input, dt, &mut out);
            }
            assert!((c.bed + 12.).abs() < 1.5, "{rate}: {}", c.bed);
            (input.mode, input.shuttle) = (Mode::Scrub, 0.3);
            out.clear();
            for _ in 0..rate {
                input.time += f64::from(input.shuttle * dt);
                c.step(input, dt, &mut out);
            }
            assert_eq!(starts(&out), [Sample::FastForward, Sample::FastForwardClick], "{rate}");
        }
    }

    #[test]
    fn slow_motion_keeps_one_loop() {
        let mut c = Control::default();
        run(&mut c, at(Mode::Play, 1.), 5);
        assert_eq!(starts(&run(&mut c, at(Mode::Slow, 1.), 200)), [Sample::Slow]);
        assert_eq!(run(&mut c, at(Mode::Play, 1.), 5), [Command::StopLoop]);
    }

    #[test]
    fn the_wreck_booms_once_a_pass() {
        let mut c = Control::default();
        let start = Input { mode: Mode::Play, shuttle: 1., time: 10., crash: Some(12.) };
        assert_eq!(starts(&run(&mut c, start, 240)), [Sample::CrashFast]);
        // The loop's jump back arms it again, a fast pass raises its pitch to the cap.
        let out = run(&mut c, Input { shuttle: 4.33, ..start }, 60);
        assert!(out.contains(&Command::Shot { sample: Sample::CrashFast, db: 0., pitch: 2. }), "{out:?}");
        // A slow scrub across it uses the long sample.
        let out = run(&mut c, Input { mode: Mode::Scrub, shuttle: 0.4, time: 11.8, crash: Some(12.) }, 60);
        assert!(starts(&out).contains(&Sample::Crash), "{out:?}");
        // No wreck, no boom.
        assert_eq!(starts(&run(&mut Control::default(), Input { crash: None, ..start }, 240)), []);
    }

    /// The wreck screen's Slow Motion: from 0.6 s before the wreck at a tenth of the speed, the
    /// last second at full speed, and again.
    #[test]
    fn the_slow_crash_has_its_own_sounds() {
        let (wreck, full) = (20., 22.);
        for rate in [30, 60, 144] {
            let (mut c, dt) = (Control::default(), 1. / rate as f32);
            let show = |c: &mut Control| {
                let (mut input, mut heard) = (Input { mode: Mode::Play, shuttle: 0.1, time: wreck - 0.6, crash: Some(wreck) }, Vec::new());
                while input.time < full + 1. {
                    input.shuttle = if input.time < full { 0.1 } else { 1. };
                    let mut out = Vec::new();
                    c.step(input, dt, &mut out);
                    heard.extend(out.into_iter().map(|command| (command, wreck - input.time)));
                    input.time += f64::from(input.shuttle * dt);
                }
                heard
            };
            for _ in 0..2 {
                let heard = show(&mut c);
                let commands: Vec<Command> = heard.iter().map(|h| h.0).collect();
                let order = [Sample::ShuttleOut, Sample::Slow, Sample::Rise, Sample::Crash, Sample::SlowAfter, Sample::ShuttleIn];
                assert_eq!(starts(&commands), order, "{rate}");
                let left = |sample| heard.iter().find(|(c, _)| starts(&[*c]) == [sample]).unwrap().1;
                // 4.13 real seconds before the wreck, which the sound of 4 s all but reaches.
                assert!((0.40..0.4134).contains(&left(Sample::Rise)), "{rate}: {}", left(Sample::Rise));
                assert!((-0.01..=0.).contains(&left(Sample::SlowAfter)), "{rate}: {}", left(Sample::SlowAfter));
                assert!(commands.contains(&Command::Tape { db: -8., pitch: 1. }));
                assert!(commands.iter().all(|c| !matches!(c, Command::Tape { pitch, .. } if *pitch != 1.)));
            }
        }
        // The player takes the controls while it rises: paused, the rise and the loop end.
        let mut c = Control::default();
        let rising = Input { mode: Mode::Play, shuttle: 0.1, time: wreck - 0.4, crash: Some(wreck) };
        assert!(starts(&run(&mut c, rising, 5)).contains(&Sample::Rise));
        let paused = Input { mode: Mode::Pause, time: c.time, ..rising };
        let out = run(&mut c, paused, 3);
        assert_eq!(out.iter().filter(|c| matches!(c, Command::StopRise | Command::StopLoop)).count(), 2, "{out:?}");
        // The ordinary crash replay has none of them.
        let ordinary = Input { mode: Mode::Play, shuttle: 1., time: wreck - 5., crash: Some(wreck) };
        assert_eq!(starts(&run(&mut Control::default(), ordinary, 600)), [Sample::CrashFast]);
        let mut m = Mixer::new(1000);
        m.set_bank(bank());
        m.set_groups(0., 0.);
        m.apply(Command::Shot { sample: Sample::Rise, db: 0., pitch: 1. });
        m.apply(Command::Shot { sample: Sample::Crash, db: 0., pitch: 1. });
        m.apply(Command::StopRise);
        (0..50).for_each(|_| _ = m.frame());
        assert_eq!(m.active(), 1, "the crash sounds on");
    }

    fn bank() -> Arc<Bank> {
        let looped = [false, true, true, false, true, false, false, false, false, true, true, true, false];
        let sounds = looped.map(|looped| Sound { pcm: vec![0.5; 200].into(), channels: 1, rate: 1000, looped });
        Arc::new(Bank { sounds: sounds.into() })
    }

    #[test]
    fn the_mixer_pans_the_bed_and_ends_every_voice() {
        let mut m = Mixer::new(1000);
        m.set_groups(0., 0.);
        m.apply(Command::Loop(Sample::Rewind));
        assert_eq!(m.frame(), [0.; 2], "no bank yet");
        m.set_bank(bank());
        m.apply(Command::Tape { db: -6., pitch: 1. });
        let level = (0..50).map(|_| m.frame()[0]).last().unwrap();
        assert!((level - 0.5 * 10f32.powf(-0.3)).abs() < 1e-4, "{level}");
        m.apply(Command::StopLoop);
        (0..50).for_each(|_| _ = m.frame());
        assert_eq!((m.active(), m.frame()), (0, [0.; 2]));
        // Both sides of the bed sound, a one-shot plays once.
        m.apply(Command::Bed(-12.));
        let side = (0..500).map(|_| m.frame()).last().unwrap();
        assert!(side[0] > 0.05 && (side[0] - side[1]).abs() < 1e-4, "{side:?}");
        m.apply(Command::Bed(-48.));
        m.apply(Command::Shot { sample: Sample::RewindClick, db: 0., pitch: 1. });
        assert_eq!(m.active(), 1);
        (0..300).for_each(|_| _ = m.frame());
        assert_eq!(m.active(), 0);
        // The HUD group's floor silences it.
        m.set_groups(-48., -48.);
        m.apply(Command::Shot { sample: Sample::ShuttleIn, db: 0., pitch: 1. });
        assert_eq!(m.frame(), [0.; 2]);
    }

    /// The rewind that opens an Instant Replay: one loop winds up from half speed in a third of a
    /// second beside one at full speed, which fades in half a second once the replay plays.
    #[test]
    fn the_opening_rewind_runs_two_loops() {
        let mut c = Control::default();
        let opening = Input { mode: Mode::Opening, shuttle: 1., time: 5., crash: Some(5.) };
        let first = run(&mut c, opening, 1);
        let pitch = |out: &[Command]| out.iter().rev().find_map(|c| if let Command::Tape { db, pitch } = c { Some((*db, *pitch)) } else { None });
        assert_eq!(first[0], Command::Loop(Sample::Rewind));
        assert_eq!(first[1], Command::Shot { sample: Sample::RewindClick, db: 0., pitch: 1. });
        assert_eq!((pitch(&first), first.last()), (Some((-8., 0.5)), Some(&Command::Sweep(0.))));
        let later = run(&mut c, opening, 10);
        assert!((pitch(&later).unwrap().1 - 0.75).abs() < 1e-4);
        assert!(later.iter().all(|c| matches!(c, Command::Tape { .. })), "{later:?}");
        assert_eq!(pitch(&run(&mut c, opening, 49)).unwrap().1, 1.);
        // It plays: the first loop ends at once, the second falls to -6 dB in a quarter of a second.
        let play = Input { mode: Mode::Play, shuttle: 1., time: 5., crash: None };
        let out = run(&mut c, play, 15);
        assert_eq!(out[0], Command::StopLoop);
        let sweeps: Vec<f32> = out.iter().filter_map(|c| if let Command::Sweep(db) = c { Some(*db) } else { None }).collect();
        assert!(sweeps.len() == 15 && (sweeps[14] + 6.02).abs() < 0.05, "{sweeps:?}");
        let out = run(&mut c, play, 60);
        assert_eq!(out.last(), Some(&Command::Sweep(SILENT)));
        assert!(!c.idle());
        run(&mut c, Input::default(), 1);
        assert!(c.idle());
        let mut m = Mixer::new(1000);
        m.set_bank(bank());
        m.set_groups(0., 0.);
        m.apply(Command::Sweep(0.));
        assert_eq!(m.active(), 1);
        assert!((0..50).map(|_| m.frame()[0]).last().unwrap() > 0.);
        m.apply(Command::Sweep(SILENT));
        assert_eq!(m.active(), 0);
    }

    /// The indices the original's code names are these samples of the shipped bank.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_shipped_bank_holds_every_sample() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let bytes = grid_formats::game_fs::read(root.join("audio/CMSamples.dic")).unwrap();
        let dictionary = audio_dictionary::read(&bytes).unwrap();
        assert_eq!(dictionary.banks[0x33].name, BANK);
        let used = [0x18, 0x19, 0x1a, 0x1d, 0x20, 0x21, 0x23, 0x24, 0x25, 0x26, 0x29, 0x28, 0x17];
        assert_eq!(used.map(|i| dictionary.banks[0x33].samples[i].name), NAMES);
        let bank = Bank::load(&root).unwrap();
        let loops = [Sample::BedLeft, Sample::BedRight, Sample::FastForward, Sample::Rewind, Sample::Slow, Sample::SlowAfter];
        for (i, sound) in bank.sounds.iter().enumerate() {
            assert_eq!(sound.looped, loops.iter().any(|&s| s as usize == i), "{}", NAMES[i]);
            assert!(sound.pcm.iter().any(|v| v.abs() > 0.5));
        }
        let rise = &bank.sounds[Sample::Rise as usize];
        let seconds = rise.pcm.len() as f32 / rise.channels as f32 / rise.rate as f32;
        assert!((3.2..RISE).contains(&seconds), "the rise ends at the wreck and is not over before its last start: {seconds} s");
    }
}
