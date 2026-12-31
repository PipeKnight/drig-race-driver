//! Flashback ([research](../../../docs/FLASHBACK.md)): from an Instant
//! Replay the player jumps back into the race at the replay time.
//!
//! The original restores every recordable from the replay frame at or before
//! the replay time and cuts the replay stream there [D 0x93DDA0]. The port's
//! replay frames hold presentation only, so the same state is reached
//! exactly another way (AUTHORED): full simulation checkpoints every
//! [`CHECKPOINT_TICKS`] (and after a car reset from the pause menu), the
//! player's inputs per tick, and on a jump-in the checkpoint at or before the
//! frame's tick restored and the ticks up to it run again with the logged
//! inputs. The simulation is deterministic, so the race then goes on from
//! exactly the state it had at that frame.
//!
//! Rules [D] (`grid_tools::flashback`): the count of the difficulty row (4 at
//! Normal), none in Pro Mode, one used by each jump-in, no jump-in within
//! 0.25 s of the moment the replay was entered, only from the in-memory
//! Instant Replay (in the race, from the pause menu and the wreck screen's
//! replay; not from View Replay). Then `flashback_flash1..3` (1 s each) and
//! `replay_jump_in` (2 frames) before the race resumes.
use crate::input::{Action, Actions};
use crate::replay::{FlashCamera, FlashbackStatus, Kind, Replay};
use bevy::prelude::*;
use grid_tools::flashback::{self as rules, Manager};
use grid_tools::source_vehicle::player_reset::PlayerReset;
use grid_tools::source_vehicle::{Controls, DELTA, Runtime, assists::Shift};
use grid_formats::graphics_grade::Balance;
use grid_world::vehicle_record::Record;
use std::collections::VecDeque;
use std::sync::Arc;

/// AUTHORED checkpoint interval: 4 s of simulation; a jump-in runs at most
/// this many ticks again, spread over frames ([`RUN_BUDGET`]).
pub const CHECKPOINT_TICKS: u64 = 250;

/// AUTHORED real time per frame for running ticks again; the transition's
/// first flash holds until they are done.
pub const RUN_BUDGET: std::time::Duration = std::time::Duration::from_millis(8);

/// The player's inputs of each tick: logged in the race, given back while
/// ticks run again ([`player`]).
#[derive(Resource, Default)]
pub struct Inputs {
    log: VecDeque<(u64, Controls, Option<Shift>)>,
    again: Option<VecDeque<(u64, Controls, Option<Shift>)>>,
}

/// `drive_tick`'s player input for `tick`: the live controls and gear
/// request, logged; or while ticks run again, the logged ones.
pub fn player(
    inputs: Option<&mut Inputs>,
    tick: u64,
    live: Controls,
    shift: Option<Shift>,
) -> (Controls, Option<Shift>) {
    let Some(inputs) = inputs else {
        return (live, shift);
    };
    if let Some(again) = &mut inputs.again {
        while again.front().is_some_and(|e| e.0 < tick) {
            again.pop_front();
        }
        return match again.front() {
            Some(&(t, controls, shift)) if t == tick => {
                again.pop_front();
                (controls, shift)
            }
            _ => (Controls::default(), None),
        };
    }
    inputs.log.push_back((tick, live, shift));
    (live, shift)
}

/// The race's whole simulation state after a tick.
#[derive(Clone)]
struct Checkpoint {
    tick: u64,
    /// Taken after a change outside the tick (a pause-menu car reset) at
    /// this tick: the frame of this tick shows the state before it.
    after_change: bool,
    runtime: Runtime,
    geometry: Option<grid_tools::body_geometry::BodyGeometry>,
    auto_reset: PlayerReset,
    last_controls: Option<Controls>,
    failure: Option<String>,
    notices: Vec<String>,
    opponents: Option<Field>,
    trial: Option<(grid_tools::time_trial::State, Option<u64>, bool)>,
    damage: Option<crate::damage_parts::Saved>,
    drift: Option<(Vec<grid_tools::drift::Entry>, u64, u64)>,
    touge: Option<crate::touge_event::Checkpoint>,
    hud: Option<crate::race_hud::HudState>,
    /// Per car (the player's runtime, then the shared world's cars): the
    /// vehicle words, the deformation owner and the solver rows, moved out
    /// of the copied runtimes ([`Checkpoint::pack`]).
    packed: Vec<[Option<Packed>; 3]>,
}

/// The shared copies [`Packed`] words are stored against, per car: vehicle
/// words, deformation owner, solver rows.
type Bases = Vec<[Option<Arc<[u32]>>; 3]>;

/// Words of a solver row.
const ROW_WORDS: usize = std::mem::size_of::<grid_world::contact_rows::Row>() / 4;

/// A word vector stored as the runs of words that differ from a shared copy
/// (an earlier checkpoint's full copy of the same car's words). A car's
/// vehicle words and deformation owner (0x21000 bytes each) change in few
/// words between checkpoints, and they were most of a checkpoint.
#[derive(Clone)]
struct Packed {
    base: Arc<[u32]>,
    len: usize,
    /// `(start, count)`: `words` replace the base's from `start`.
    runs: Vec<(u32, u32)>,
    words: Vec<u32>,
}

impl Packed {
    /// Equal words that end a run (fewer are stored with it).
    const GAP: usize = 4;
    /// Words compared as one slice while skipping equal words.
    const BLOCK: usize = 64;

    /// `v` as runs against `base`; `v` becomes the new base (stored whole)
    /// when there is none or more than a quarter of it differs.
    fn pack(v: &[u32], base: &mut Option<Arc<[u32]>>) -> Self {
        if let Some(b) = base.as_ref() {
            let same = v.len().min(b.len());
            let differs = |i: usize| i >= same || v[i] != b[i];
            let (mut runs, mut words) = (Vec::new(), Vec::new());
            let mut i = 0;
            while i < v.len() {
                if !differs(i) {
                    i += 1;
                    // Most words are equal: skip them a block at a time.
                    while i + Self::BLOCK <= same && v[i..i + Self::BLOCK] == b[i..i + Self::BLOCK] {
                        i += Self::BLOCK;
                    }
                    continue;
                }
                let mut end = i + 1;
                let mut j = end;
                while j < v.len() && j < end + Self::GAP {
                    if differs(j) {
                        end = j + 1;
                    }
                    j += 1;
                }
                runs.push((i as u32, (end - i) as u32));
                words.extend_from_slice(&v[i..end]);
                i = end;
            }
            if words.len() * 4 <= v.len() {
                return Self { base: b.clone(), len: v.len(), runs, words };
            }
        }
        let b: Arc<[u32]> = v.into();
        *base = Some(b.clone());
        Self { base: b, len: v.len(), runs: Vec::new(), words: Vec::new() }
    }

    fn unpack(&self) -> Vec<u32> {
        let mut v = Vec::with_capacity(self.len);
        v.extend_from_slice(&self.base[..self.len.min(self.base.len())]);
        v.resize(self.len, 0);
        let mut k = 0;
        for &(start, count) in &self.runs {
            let (start, count) = (start as usize, count as usize);
            v[start..start + count].copy_from_slice(&self.words[k..k + count]);
            k += count;
        }
        v
    }

    /// Bytes of its own (the base is shared).
    fn own_bytes(&self) -> usize {
        std::mem::size_of_val(&self.runs[..]) + std::mem::size_of_val(&self.words[..])
    }
}

#[derive(Clone)]
struct Field {
    multi: grid_tools::source_vehicle::multi::MultiRuntime,
    drivers: Vec<grid_tools::ai_driver::AiDriver>,
    standings: grid_tools::race::Standings,
    split_times: crate::race_hud::SplitTimes,
    autopilot: Option<grid_tools::ai_driver::AiDriver>,
    after_finish: Option<grid_tools::ai_driver::AiDriver>,
    throttles: Vec<f32>,
    pacing: grid_tools::ai_pacing::Field,
    /// Marshal flags and the player's yellow-zone state: a flashback rewinds
    /// the flags raised after the target with the rest of the race.
    flags: Option<grid_tools::race_flags::RaceFlags>,
    yellow_flag: bool,
    /// The civilian traffic's manager and drivers.
    traffic: Option<(grid_tools::touge_traffic::Traffic, Vec<grid_tools::ai_driver::AiDriver>)>,
}

/// Per car (the player's runtime, then the shared world's cars).
fn cars_mut(driving: &mut crate::Driving) -> impl Iterator<Item = &mut Runtime> {
    std::iter::once(&mut driving.runtime)
        .chain(driving.opponents.iter_mut().flat_map(|o| o.multi.cars.iter_mut()))
}

/// A car's vehicle words, deformation owner and solver rows.
type Words = (Record, Option<Record>, Vec<grid_world::contact_rows::Row>);

fn take_words(r: &mut Runtime) -> Words {
    (
        std::mem::take(&mut r.state.car.owner.vehicle),
        r.deformation_registration.as_mut().map(|d| std::mem::take(&mut d.owner)),
        std::mem::take(&mut r.state.world.manager.rows),
    )
}

fn put_words(r: &mut Runtime, (vehicle, owner, rows): Words) {
    r.state.car.owner.vehicle = vehicle;
    if let (Some(d), Some(owner)) = (r.deformation_registration.as_mut(), owner) {
        d.owner = owner;
    }
    r.state.world.manager.rows = rows;
}

impl Checkpoint {
    /// A checkpoint of the live state: every car's vehicle words,
    /// deformation owner and solver rows (most of a checkpoint) are moved
    /// aside while the rest is copied, packed straight from the live words
    /// against `bases` and moved back, so they are never copied whole.
    fn take_live(
        driving: &mut crate::Driving,
        trial: Option<&crate::time_trial::Trial>,
        damage: Option<&crate::damage_parts::DamageParts>,
        drift: Option<&crate::drift_event::DriftEvent>,
        touge: Option<&crate::touge_event::TougeEvent>,
        hud: Option<&crate::race_hud::HudState>,
        bases: &mut Bases,
    ) -> Self {
        let words: Vec<Words> = cars_mut(driving).map(take_words).collect();
        let mut c = Self::take(driving, trial, damage, drift, touge, hud, false);
        c.packed = Self::pack_words(&words, bases);
        for (r, w) in cars_mut(driving).zip(words) {
            put_words(r, w);
        }
        c
    }

    fn pack_words(words: &[Words], bases: &mut Bases) -> Vec<[Option<Packed>; 3]> {
        if bases.len() < words.len() {
            bases.resize_with(words.len(), Default::default);
        }
        let car = |((vehicle, owner, rows), [vb, ob, rb]): (&Words, &mut [Option<Arc<[u32]>>; 3])| {
            [
                Some(Packed::pack(vehicle, vb)),
                owner.as_ref().map(|o| Packed::pack(o, ob)),
                Some(Packed::pack(rows.as_flattened(), rb)),
            ]
        };
        // Each car packs against its own bases: the cars run on the compute
        // pool (the scope returns them in spawn order).
        match bevy::tasks::ComputeTaskPool::try_get() {
            Some(pool) if words.len() > 1 => pool.scope(|scope| {
                for job in words.iter().zip(bases.iter_mut()) {
                    scope.spawn(async move { car(job) });
                }
            }),
            _ => words.iter().zip(bases.iter_mut()).map(car).collect(),
        }
    }

    fn take(
        driving: &crate::Driving,
        trial: Option<&crate::time_trial::Trial>,
        damage: Option<&crate::damage_parts::DamageParts>,
        drift: Option<&crate::drift_event::DriftEvent>,
        touge: Option<&crate::touge_event::TougeEvent>,
        hud: Option<&crate::race_hud::HudState>,
        after_change: bool,
    ) -> Self {
        Self {
            tick: driving.runtime.ticks,
            after_change,
            runtime: driving.runtime.clone(),
            geometry: driving.geometry.clone(),
            auto_reset: driving.auto_reset,
            last_controls: driving.last_controls,
            failure: driving.failure.clone(),
            notices: driving.notices.clone(),
            opponents: driving.opponents.as_ref().map(|o| Field {
                multi: o.multi.clone(),
                drivers: o.drivers.clone(),
                standings: o.standings.clone(),
                split_times: o.split_times.clone(),
                autopilot: o.autopilot.clone(),
                after_finish: o.after_finish.clone(),
                throttles: o.throttles.clone(),
                pacing: o.pacing.clone(),
                flags: o.flags.clone(),
                yellow_flag: o.yellow_flag,
                traffic: o.traffic.as_ref().map(|t| (t.manager.clone(), t.drivers.clone())),
            }),
            trial: trial.map(|t| t.checkpoint()),
            damage: damage.map(|d| d.checkpoint()),
            drift: drift.map(|d| d.checkpoint()),
            touge: touge.map(|event| event.checkpoint()),
            hud: hud.cloned(),
            packed: Vec::new(),
        }
    }

    /// Moves every car's vehicle words, deformation owner and solver rows
    /// out of the copied runtimes into [`Packed`] form against `bases`. The
    /// row pool keeps its capacity's rows between ticks, and most of them do
    /// not change between checkpoints.
    fn pack(mut self, bases: &mut Bases) -> Self {
        let cars = std::iter::once(&mut self.runtime)
            .chain(self.opponents.iter_mut().flat_map(|f| f.multi.cars.iter_mut()));
        let words: Vec<Words> = cars.map(take_words).collect();
        self.packed = Self::pack_words(&words, bases);
        self
    }

    fn apply(&self, world: &mut World) {
        let mut driving = world.resource_mut::<crate::Driving>();
        let driving = &mut *driving;
        driving.runtime = self.runtime.clone();
        driving.geometry = self.geometry.clone();
        driving.auto_reset = self.auto_reset;
        driving.last_controls = self.last_controls;
        driving.failure = self.failure.clone();
        driving.notices = self.notices.clone();
        if let (Some(o), Some(f)) = (&mut driving.opponents, &self.opponents) {
            o.multi = f.multi.clone();
            o.drivers = f.drivers.clone();
            o.standings = f.standings.clone();
            o.split_times.clone_from(&f.split_times);
            o.autopilot = f.autopilot.clone();
            o.after_finish = f.after_finish.clone();
            o.throttles = f.throttles.clone();
            o.pacing = f.pacing.clone();
            o.flags = f.flags.clone();
            o.yellow_flag = f.yellow_flag;
            if let (Some(fleet), Some((manager, drivers))) = (&mut o.traffic, &f.traffic) {
                fleet.manager = manager.clone();
                fleet.drivers.clone_from(drivers);
            }
        }
        let cars = std::iter::once(&mut driving.runtime)
            .chain(driving.opponents.iter_mut().flat_map(|o| o.multi.cars.iter_mut()));
        for (r, [vehicle, owner, rows]) in cars.zip(&self.packed) {
            if let Some(p) = vehicle {
                r.state.car.owner.vehicle = p.unpack().into();
            }
            if let (Some(d), Some(p)) = (r.deformation_registration.as_mut(), owner) {
                d.owner = p.unpack().into();
            }
            if let Some(p) = rows {
                let words = p.unpack();
                let (whole, rest) = words.as_chunks::<ROW_WORDS>();
                debug_assert!(rest.is_empty(), "whole rows");
                r.state.world.manager.rows = whole.to_vec();
            }
        }
        if let (Some(mut t), Some(saved)) = (world.get_resource_mut::<crate::time_trial::Trial>(), &self.trial) {
            t.restore(saved);
        }
        if let (Some(mut d), Some(saved)) = (world.get_resource_mut::<crate::damage_parts::DamageParts>(), &self.damage) {
            d.restore(saved);
        }
        if let (Some(mut d), Some(saved)) = (world.get_resource_mut::<crate::drift_event::DriftEvent>(), &self.drift) {
            d.restore(saved);
        }
        if let (Some(mut event), Some(saved)) = (world.get_resource_mut::<crate::touge_event::TougeEvent>(), &self.touge) {
            event.restore(saved);
        }
        if let (Some(mut hud), Some(saved)) = (world.get_resource_mut::<crate::race_hud::HudState>(), &self.hud) {
            hud.clone_from(saved);
        }
    }

    /// Approximate size (bytes) of the copied state: [vehicle words,
    /// deformation owners, frames, bodies and contacts, solver rows, other];
    /// the packed parts count their own [`Packed`] bytes (diagnostics).
    fn bytes(&self) -> [usize; 6] {
        fn world(w: &grid_world::grouped_physical_frame::Output, out: &mut [usize; 6]) {
            out[3] += std::mem::size_of_val(&w.groups.bodies[..]) + std::mem::size_of_val(&w.groups.contacts[..]);
            let m = &w.manager;
            out[4] += std::mem::size_of_val(&m.materials[..])
                + std::mem::size_of_val(&m.properties[..])
                + std::mem::size_of_val(&m.workspace[..]);
        }
        fn car(r: &Runtime, out: &mut [usize; 6]) {
            out[2] += std::mem::size_of_val(&r.state.car.frame);
            world(&r.state.world, out);
            out[5] += std::mem::size_of::<Runtime>() + std::mem::size_of_val(&r.state.shapes[..]);
        }
        let mut out = [0; 6];
        car(&self.runtime, &mut out);
        if let Some(f) = &self.opponents {
            for c in &f.multi.cars {
                car(c, &mut out);
            }
            out[3] += std::mem::size_of_val(f.multi.bodies());
        }
        for [vehicle, owner, rows] in &self.packed {
            out[0] += vehicle.as_ref().map_or(0, Packed::own_bytes);
            out[1] += owner.as_ref().map_or(0, Packed::own_bytes);
            out[4] += rows.as_ref().map_or(0, Packed::own_bytes);
        }
        out
    }

    /// Bytes of the packed words: (stored, unpacked).
    #[cfg(test)]
    fn packed_bytes(&self) -> (usize, usize) {
        self.packed.iter().flatten().flatten().fold((0, 0), |(own, all), p| {
            (own + p.own_bytes(), all + p.len * 4)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Idle,
    /// `flashback_flash1..3`: which and for how long (real seconds).
    Flash { index: usize, elapsed: f32 },
    /// `replay_jump_in frameDelay="2"`: frames waited.
    JumpIn { frames: u32 },
}

#[derive(Resource)]
pub struct Flashback {
    pub manager: Manager,
    /// The manager as the race set it up: the original publishes it to the
    /// data store (`flashback_manager_maximum` / `_used` / `_max_award`,
    /// 0x6AA200, from 0x6AF7C0 and `StateNextRace` 0x58ABC0) and the race
    /// reset 0x65B2C0 reads it back (0x6AA260) [D].
    published: Manager,
    pub stage: Stage,
    checkpoints: VecDeque<Checkpoint>,
    /// The shared copies the checkpoints' packed words refer to.
    bases: Bases,
    segment: Option<u64>,
    /// The player's tick, pose, velocity and reset state after the last
    /// tick (a change outside the tick shows as a difference at the same
    /// tick).
    last: Option<Last>,
    /// The last refusal logged, to log each once.
    refused: Option<&'static str>,
    /// A jump-in still running ticks again.
    pending: Option<Pending>,
    /// Diagnostics `flashback_capture` jumped in.
    diagnostic: bool,
}

impl Flashback {
    pub fn new(manager: Manager) -> Self {
        Self {
            manager,
            published: manager,
            stage: Stage::Idle,
            checkpoints: VecDeque::new(),
            bases: Vec::new(),
            segment: None,
            last: None,
            refused: None,
            pending: None,
            diagnostic: false,
        }
    }

    /// The checkpoint to run again from for a jump-in at `tick`.
    fn base(&self, tick: u64) -> Option<&Checkpoint> {
        self.checkpoints
            .iter()
            .rev()
            .find(|c| c.tick < tick || (c.tick == tick && !c.after_change))
    }

    /// Ticks of a jump-in are still being run again.
    #[cfg(test)]
    pub fn restoring(&self) -> bool {
        self.pending.is_some()
    }

    #[cfg(test)]
    pub fn checkpoint_ticks(&self) -> Vec<u64> {
        self.checkpoints.iter().map(|c| c.tick).collect()
    }

    /// Per checkpoint: the packed words' (stored, unpacked) bytes.
    #[cfg(test)]
    pub fn checkpoint_packed_bytes(&self) -> Vec<(usize, usize)> {
        self.checkpoints.iter().map(Checkpoint::packed_bytes).collect()
    }
}

/// Overlay of the flashback transition where its post effects could not be
/// read.
#[derive(Component)]
struct Whiteout;

/// The transition's post effects (system/states.xml flashback_flash1..3,
/// read by StateFlashbackTransition 0x579FE0): each flash starts at
/// src_effect IG_whiteout (src_duration 0) and blends to dst_effect over
/// dst_duration 1 s, FlashbackFX_01 for the first two and Effect_0000 for
/// the third. The port's ordinary image stands for Effect_0000.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub whiteout: Balance,
    pub flashback: Balance,
    /// TerminalFX_01, the terminal damage's image: `terminal_flash` blends
    /// IG_whiteout to it over 1 s, `terminal_fade` it to Effect_0000 over
    /// 1 s (states.txt 191-195). Its per-corner vignette colours and
    /// vignetteBlendMode reach no shipped shader, so the ColourBalance and
    /// the flat vignette are the whole effect.
    pub terminal: Balance,
    /// TerminalFX_02, which `StateTerminalDamageReplay` sets (0x57F530 [D]):
    /// the final crash in slow motion. The values are FlashbackFX_01's.
    pub crash_slow: Balance,
}

/// The effects as the file has them; [`Effects`] has the player's tint and
/// vignette switches applied (picture.rs changes them live).
#[derive(Resource, Clone, Copy, Debug)]
pub struct Unfiltered(pub Effects);

impl Effects {
    pub fn filtered(mut self, postprocess: crate::graphics::PostprocessOptions) -> Self {
        postprocess.filter_balance(&mut self.whiteout);
        postprocess.filter_balance(&mut self.flashback);
        postprocess.filter_balance(&mut self.terminal);
        postprocess.filter_balance(&mut self.crash_slow);
        self
    }

    pub fn read(bytes: &[u8]) -> grid_formats::Result<Self> {
        use grid_formats::graphics_grade::read_balance;
        Ok(Self {
            whiteout: read_balance(bytes, "IG_whiteout")?,
            flashback: read_balance(bytes, "FlashbackFX_01")?,
            terminal: read_balance(bytes, "TerminalFX_01")?,
            crash_slow: read_balance(bytes, "TerminalFX_02")?,
        })
    }

    /// The wreck's image `elapsed` seconds into `terminal_flash` (then
    /// `terminal_fade`), linear like every PPS transition.
    pub fn wreck(&self, elapsed: f32) -> Balance {
        if elapsed < 1. {
            self.whiteout.lerp(&self.terminal, elapsed)
        } else {
            self.terminal.lerp(&Balance::NEUTRAL, elapsed - 1.)
        }
    }

    /// Flash `index`, `elapsed` seconds in. The PPS transition controller
    /// (0x86A910, curve 0x86A8A0) is linear unless its mode is 1
    /// (smoothstep), which the PPS path never sets [D].
    pub fn balance(&self, index: usize, elapsed: f32) -> Balance {
        let to = if index + 1 < rules::FLASHES {
            self.flashback
        } else {
            Balance::NEUTRAL
        };
        self.whiteout.lerp(&to, elapsed / rules::FLASH_SECONDS)
    }
}

/// The camera each flash selects: flashback_flash1 selectReplayCamera,
/// flash2 selectOnCarCamera ("replay_driver2"), flash3 restoreInGameCamera.
pub fn flash_camera(index: usize) -> Option<FlashCamera> {
    match index {
        0 => None,
        1 => Some(FlashCamera::OnCar),
        _ => Some(FlashCamera::InGame),
    }
}

/// The transition's post effect on the viewer camera; `None` removes it.
fn grade(world: &mut World, balance: Option<Balance>) {
    let cameras: Vec<Entity> = world
        .query_filtered::<Entity, With<crate::ViewerCamera>>()
        .iter(world)
        .collect();
    for camera in cameras {
        let mut camera = world.entity_mut(camera);
        match &balance {
            Some(b) => {
                camera.insert(crate::balance_pass::BalancePass::from(b));
            }
            None => {
                camera.remove::<crate::balance_pass::BalancePass>();
            }
        }
    }
}

pub fn install(
    app: &mut App,
    manager: Manager,
    root: &std::path::Path,
    postprocess: crate::graphics::PostprocessOptions,
) {
    let path = root.join("postprocess/effects.xml");
    match grid_formats::game_fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| Effects::read(&b).map_err(|e| format!("{e:?}")))
    {
        Ok(raw) => {
            let effects = raw.filtered(postprocess);
            log_line!(
                "drive_flashback version=1 event=effects source=postprocess/effects.xml whiteout={:?} flashback={:?} terminal={:?}",
                effects.whiteout,
                effects.flashback,
                effects.terminal
            );
            app.insert_resource(effects).insert_resource(Unfiltered(raw));
            crate::balance_pass::install(app);
        }
        Err(e) => {
            log_line!(
                "drive_flashback version=1 event=effects_unavailable path={} error={e:?} fallback=overlay",
                path.display()
            );
        }
    }
    log_line!(
        "drive_flashback version=1 event=install maximum={} max_award={} checkpoint_ticks={CHECKPOINT_TICKS}",
        manager.maximum,
        manager.max_award
    );
    app.insert_resource(Flashback::new(manager))
        .init_resource::<Inputs>()
        .add_systems(
            FixedUpdate,
            capture
                .after(crate::replay::record)
                .after(crate::race_hud::tick)
                .after(crate::damage_parts::tick)
                .after(crate::drift_event::tick)
                .after(crate::touge_event::tick),
        )
        .add_systems(
            Update,
            (
                watch
                    .after(crate::pause_menu::update)
                    .after(crate::post_race::update),
                update
                    .after(crate::replay::control)
                    .before(crate::replay::frame_camera),
                wreck_grade.after(update).after(crate::post_race::update),
            ),
        );
}

/// The wreck's `terminal_flash`/`terminal_fade` image on the viewer camera,
/// and the slow final crash's, while no Flashback transition grades it; removed when they end.
fn wreck_grade(
    post: Option<Res<crate::post_race::PostRace>>,
    flashback: Res<Flashback>,
    effects: Option<Res<Effects>>,
    replay: Option<Res<crate::replay::Replay>>,
    cameras: Query<(Entity, Option<&crate::balance_pass::BalancePass>), With<crate::ViewerCamera>>,
    mut graded: Local<bool>,
    mut commands: Commands,
) {
    if flashback.stage != Stage::Idle {
        // The transition owns the grade and removes it on resume.
        *graded = false;
        return;
    }
    let want = effects.and_then(|e| {
        if replay.is_some_and(|r| r.crash_slow()) {
            return Some(e.crash_slow);
        }
        post.as_ref().and_then(|p| p.wreck_transition()).map(|t| e.wreck(t))
    });
    let want = want.as_ref().map(crate::balance_pass::BalancePass::from);
    for (camera, current) in &cameras {
        match want {
            Some(w) if current != Some(&w) => {
                commands.entity(camera).insert(w);
            }
            None if *graded => {
                commands.entity(camera).remove::<crate::balance_pass::BalancePass>();
            }
            _ => {}
        }
    }
    *graded = want.is_some();
}

type Last = (u64, [f32; 16], [f32; 4], PlayerReset);

fn last(driving: &crate::Driving) -> Last {
    let r = &driving.runtime;
    (r.ticks, r.pose(), r.velocity(), driving.auto_reset)
}

/// After each tick: a checkpoint every [`CHECKPOINT_TICKS`], kept while the
/// Instant Replay window reaches back to it.
#[allow(clippy::too_many_arguments)]
pub fn capture(
    mut flashback: ResMut<Flashback>,
    mut inputs: ResMut<Inputs>,
    mut driving: ResMut<crate::Driving>,
    trial: Option<Res<crate::time_trial::Trial>>,
    damage: Option<Res<crate::damage_parts::DamageParts>>,
    drift: Option<Res<crate::drift_event::DriftEvent>>,
    touge: Option<Res<crate::touge_event::TougeEvent>>,
    hud: Option<Res<crate::race_hud::HudState>>,
    replay: Option<Res<Replay>>,
) {
    let flashback = &mut *flashback;
    // A jump-in running its ticks again owns the history.
    if flashback.pending.is_some() {
        return;
    }
    let tick = driving.runtime.ticks;
    // Restart Race: `StateRestartRace` (enter 0x59B1B0) posts the race reset
    // message (0x5ACDC0, type 0xCD83B8), whose handler 0x65B2C0 reloads the
    // manager from the data store (0x6AA260): the flashbacks the race was set
    // up with [D].
    if flashback.segment != Some(driving.segment)
        || flashback.last.is_some_and(|(t, ..)| tick < t)
    {
        // The second grid gets a new recording, not another allowance.
        // A restart from either leg returns to the first grid.
        let next_leg = touge.as_ref().is_some_and(|event| event.run == 1)
            && flashback.checkpoints.back().and_then(|c| c.touge.as_ref()).is_some_and(|c| c.run == 0);
        if flashback.segment.is_some() && !next_leg {
            flashback.manager = flashback.published;
        }
        flashback.segment = Some(driving.segment);
        flashback.checkpoints.clear();
        flashback.bases.clear();
        flashback.last = None;
        inputs.log.clear();
    }
    if tick == 0 || flashback.last.is_some_and(|(t, ..)| t == tick) {
        return;
    }
    flashback.last = Some(last(&driving));
    if flashback.checkpoints.is_empty() || tick.is_multiple_of(CHECKPOINT_TICKS) {
        let _timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::Checkpoint);
        // The live words are moved aside and back: not a change of the state.
        let c = Checkpoint::take_live(
            driving.bypass_change_detection(),
            trial.as_deref(),
            damage.as_deref(),
            drift.as_deref(),
            touge.as_deref(),
            hud.as_deref(),
            &mut flashback.bases,
        );
        // The first holds the shared copies of the packed words; the second
        // shows a packed one.
        if flashback.checkpoints.len() < 2 {
            log_line!(
                "drive_flashback version=1 event=checkpoint segment={} tick={tick} approx_bytes={:?}",
                driving.segment,
                c.bytes()
            );
        }
        flashback.checkpoints.push_back(c);
    }
    // Forget checkpoints the in-memory replay window no longer reaches.
    if let Some(replay) = replay {
        let frames = replay.stream.frames();
        let start = replay.stream.memory_start();
        if start < frames.end {
            let oldest = replay.stream.tick(start);
            while flashback.checkpoints.len() > 1 && flashback.checkpoints[1].tick <= oldest {
                flashback.checkpoints.pop_front();
            }
        }
    }
    let first = flashback.checkpoints.front().map_or(0, |c| c.tick);
    while inputs.log.front().is_some_and(|e| e.0 <= first) {
        inputs.log.pop_front();
    }
}

/// A car reset from the pause menu changes the player's reset state outside
/// the tick (it requests the reset job, which then runs in the ticks): a
/// checkpoint of the changed state, so ticks run again never cross the
/// change. A changed pose outside the tick is caught the same way.
pub fn watch(
    mut flashback: ResMut<Flashback>,
    driving: Res<crate::Driving>,
    trial: Option<Res<crate::time_trial::Trial>>,
    damage: Option<Res<crate::damage_parts::DamageParts>>,
    drift: Option<Res<crate::drift_event::DriftEvent>>,
    touge: Option<Res<crate::touge_event::TougeEvent>>,
    hud: Option<Res<crate::race_hud::HudState>>,
) {
    let Some(before @ (tick, ..)) = flashback.last else {
        return;
    };
    if flashback.pending.is_some()
        || flashback.segment != Some(driving.segment)
        || driving.runtime.ticks != tick
    {
        return;
    }
    let now = last(&driving);
    if now == before {
        return;
    }
    flashback.last = Some(now);
    log_line!(
        "drive_flashback version=1 event=checkpoint_after_change segment={} tick={tick}",
        driving.segment
    );
    let c = Checkpoint::take(
        &driving,
        trial.as_deref(),
        damage.as_deref(),
        drift.as_deref(),
        touge.as_deref(),
        hud.as_deref(),
        true,
    )
    .pack(&mut flashback.bases);
    flashback.checkpoints.push_back(c);
}

/// Whether a jump-in is possible now, and to which tick.
fn target(world: &World) -> Result<u64, &'static str> {
    let flashback = world.resource::<Flashback>();
    let replay = world.get_resource::<Replay>().ok_or("no replay")?;
    let session = replay.session.as_ref().ok_or("no replay")?;
    if session.kind != Kind::Instant {
        return Err("not an instant replay");
    }
    if session.opening.is_some() {
        return Err("rewinding");
    }
    if !flashback.manager.available() {
        return Err("no flashbacks left");
    }
    if world
        .get_resource::<crate::time_trial::Trial>()
        .is_some_and(|t| t.finished())
    {
        return Err("race finished");
    }
    let driving = world.resource::<crate::Driving>();
    let time = session.player.time;
    if !rules::time_allowed(time, crate::replay::seconds(driving.runtime.ticks)) {
        return Err("at the event time");
    }
    let frame = replay
        .stream
        .at_or_before((time / f64::from(DELTA)).max(0.).floor() as u64)
        .ok_or("no frame")?;
    if frame < replay.stream.memory_start() {
        return Err("before the memory window");
    }
    let tick = replay.stream.tick(frame);
    if tick > driving.runtime.ticks {
        return Err("after the live race");
    }
    flashback.base(tick).ok_or("no checkpoint")?;
    Ok(tick)
}

/// The jump-in, its transition and the resume.
pub fn update(world: &mut World) {
    let dt = world
        .get_resource::<Time<Real>>()
        .map_or(0., |t| t.delta_secs())
        .min(0.1);
    match world.resource::<Flashback>().stage {
        Stage::Idle => {
            let target = target(world);
            let remaining = world.resource::<Flashback>().manager.remaining();
            if let Some(mut replay) = world.get_resource_mut::<Replay>() {
                replay.flashback = Some(FlashbackStatus {
                    remaining,
                    possible: target.is_ok(),
                });
            }
            let mut pressed = world
                .get_resource::<Actions>()
                .is_some_and(|a| a.pressed(Action::ReplayJumpIn));
            // Diagnostics flashback_capture: one jump-in that far into the replay.
            let mut diagnostic_press = false;
            if let Some(after) = crate::settings::diagnostics().flashback_capture
                && !world.resource::<Flashback>().diagnostic
                && world.get_resource::<Replay>().and_then(|r| r.session.as_ref()).is_some_and(|s| s.player.time - s.player.loop_from >= after)
            {
                world.resource_mut::<Flashback>().diagnostic = true;
                pressed = true;
                diagnostic_press = true;
            }
            let in_replay = world
                .get_resource::<Replay>()
                .is_some_and(|r| r.session.is_some());
            if !pressed || !in_replay {
                return;
            }
            match target {
                Ok(tick) => {
                    jump_in(world, tick);
                    // Diagnostics achievements_check: the script's end moves
                    // on, so the resumed race reaches the finish.
                    if diagnostic_press && crate::settings::diagnostics().achievements_check {
                        let mut driving = world.resource_mut::<crate::Driving>();
                        driving.scripted_ticks = driving.scripted_ticks.map(|n| n + 72_000);
                    }
                }
                Err(reason) => {
                    let mut f = world.resource_mut::<Flashback>();
                    if f.refused != Some(reason) {
                        f.refused = Some(reason);
                        log_line!("drive_flashback version=1 event=refused reason={reason:?}");
                    }
                }
            }
        }
        Stage::Flash { index, elapsed } => {
            // The flash holds at full white while ticks run again.
            if world.resource::<Flashback>().pending.is_some() {
                advance(world);
                return;
            }
            let elapsed = elapsed + dt;
            let stage = if elapsed >= rules::FLASH_SECONDS {
                if index + 1 >= rules::FLASHES {
                    Stage::JumpIn { frames: 0 }
                } else {
                    Stage::Flash {
                        index: index + 1,
                        elapsed: 0.,
                    }
                }
            } else {
                Stage::Flash { index, elapsed }
            };
            world.resource_mut::<Flashback>().stage = stage;
            let camera = match stage {
                Stage::Flash { index, .. } => flash_camera(index),
                _ => Some(FlashCamera::InGame),
            };
            world.resource_mut::<Replay>().flash_camera = camera;
            if let Some(effects) = world.get_resource::<Effects>().copied() {
                let balance = match stage {
                    Stage::Flash { index, elapsed } => Some(effects.balance(index, elapsed)),
                    _ => None,
                };
                grade(world, balance);
                return;
            }
            // Without the effects: a white overlay fading out.
            let alpha = match stage {
                Stage::Flash { elapsed, .. } => (1. - elapsed / rules::FLASH_SECONDS).clamp(0., 1.) * 0.85,
                _ => 0.,
            };
            let mut q = world.query_filtered::<&mut BackgroundColor, With<Whiteout>>();
            for mut c in q.iter_mut(world) {
                c.0 = Color::srgba(1., 1., 1., alpha);
            }
        }
        Stage::JumpIn { frames } => {
            if frames + 1 < rules::JUMP_IN_FRAMES {
                world.resource_mut::<Flashback>().stage = Stage::JumpIn { frames: frames + 1 };
                return;
            }
            resume(world);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    base: u64,
    target: u64,
    from: u64,
    started: std::time::Instant,
}

fn jump_in(world: &mut World, tick: u64) {
    let now = world.resource::<crate::Driving>().runtime.ticks;
    let segment = world.resource::<crate::Driving>().segment;
    // StateReplayJumpInPrepare uses one [D 0x59AFA0].
    world.resource_mut::<Flashback>().manager.use_one();
    // The checkpoint at or before the frame, then its ticks run again.
    let base = world.resource::<Flashback>().base(tick).cloned().unwrap();
    base.apply(world);
    let again: VecDeque<_> = world
        .resource::<Inputs>()
        .log
        .iter()
        .filter(|e| e.0 > base.tick && e.0 <= tick)
        .copied()
        .collect();
    world.resource_mut::<Inputs>().again = Some(again);
    if let Some(mut shifts) = world.get_resource_mut::<crate::input::ShiftQueue>() {
        *shifts = Default::default();
    }
    // As the original, the replay is cut at the frame [D 0x93DDA0].
    let mut replay = world.resource_mut::<Replay>();
    let cut = replay.cut(segment, tick);
    replay.freeze(crate::replay::seconds(tick));
    let remaining = {
        let mut f = world.resource_mut::<Flashback>();
        f.stage = Stage::Flash {
            index: 0,
            elapsed: 0.,
        };
        f.refused = None;
        f.pending = Some(Pending {
            base: base.tick,
            target: tick,
            from: now,
            started: std::time::Instant::now(),
        });
        f.manager.remaining()
    };
    log_line!(
        "drive_flashback version=1 event=jump_in segment={segment} from={now} target={tick} checkpoint={} cut={cut} remaining={remaining}",
        base.tick
    );
    let camera = world
        .query_filtered::<Entity, With<crate::ViewerCamera>>()
        .iter(world)
        .next();
    world.resource_mut::<Replay>().flash_camera = flash_camera(0);
    if let Some(effects) = world.get_resource::<Effects>().copied() {
        grade(world, Some(effects.balance(0, 0.)));
    } else if let Some(camera) = camera {
        world.spawn((
            Whiteout,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(Color::srgba(1., 1., 1., 0.85)),
            GlobalZIndex(10),
            UiTargetCamera(camera),
        ));
    }
    advance(world);
}

/// Runs ticks of the pending jump-in again with the logged player inputs
/// (`drive_tick`, damage parts, drift scorers, contact penalties), for up to [`RUN_BUDGET`].
fn advance(world: &mut World) {
    let Some(pending) = world.resource::<Flashback>().pending else {
        return;
    };
    let started = std::time::Instant::now();
    let damage = world.contains_resource::<crate::damage_parts::DamageParts>();
    let drift = world.contains_resource::<crate::drift_event::DriftEvent>();
    let touge = world.contains_resource::<crate::touge_event::TougeEvent>();
    let hud = world.contains_resource::<crate::race_hud::HudState>();
    world.resource_mut::<crate::Driving>().paused = false;
    let mut result = Ok(());
    while world.resource::<crate::Driving>().runtime.ticks < pending.target {
        let before = world.resource::<crate::Driving>().runtime.ticks;
        let mut step = || -> Result<(), String> {
            world.run_system_cached(crate::drive_tick).map_err(|e| e.to_string())?;
            if hud {
                world.run_system_cached(crate::race_hud::tick).map_err(|e| e.to_string())?;
            }
            if damage {
                world
                    .run_system_cached(crate::damage_parts::tick)
                    .map_err(|e| e.to_string())?;
            }
            if drift {
                world
                    .run_system_cached(crate::drift_event::tick)
                    .map_err(|e| e.to_string())?;
            }
            if touge {
                world.resource_scope(|world, mut event: Mut<crate::touge_event::TougeEvent>| {
                    if let Some(trial) = world.get_resource::<crate::time_trial::Trial>() {
                        crate::touge_event::advance_leg(world.resource::<crate::Driving>(), trial, &mut event);
                    }
                });
            }
            Ok(())
        };
        if let Err(e) = step() {
            result = Err(e);
            break;
        }
        if world.resource::<crate::Driving>().runtime.ticks == before {
            result = Err(format!("the race did not tick at {before}"));
            break;
        }
        if started.elapsed() >= RUN_BUDGET {
            break;
        }
    }
    world.resource_mut::<crate::Driving>().paused = true;
    // Parts that come off again on the way were heard when they first did.
    if let Some(mut parts) = world.get_resource_mut::<crate::collision_sound::PartSeparations>() {
        parts.0.clear();
    }
    if let Some(mut parts) = world.get_resource_mut::<crate::collision_sound::LooseParts>() {
        *parts = default();
    }
    let reached = world.resource::<crate::Driving>().runtime.ticks;
    if result.is_ok() && reached < pending.target {
        return;
    }
    // Done (or, not expected, stopped): the race holds at the reached tick.
    let mut inputs = world.resource_mut::<Inputs>();
    inputs.again = None;
    inputs.log.retain(|e| e.0 <= reached);
    let driving = world.resource::<crate::Driving>();
    let segment = driving.segment;
    let now = last(driving);
    let mut f = world.resource_mut::<Flashback>();
    f.pending = None;
    f.checkpoints
        .retain(|c| c.tick < reached || (c.tick == reached && !c.after_change));
    f.last = Some((reached, now.1, now.2, now.3));
    match result {
        Ok(()) => log_line!(
            "drive_flashback version=1 event=restored segment={segment} from={} target={} checkpoint={} ran={} ms={:.1}",
            pending.from,
            pending.target,
            pending.base,
            reached - pending.base,
            pending.started.elapsed().as_secs_f64() * 1000.
        ),
        Err(error) => log_line!(
            "drive_flashback version=1 event=failed segment={segment} target={} reached={reached} error={error:?}",
            pending.target
        ),
    }
}

/// After the transition: the replay ends and the race goes on.
fn resume(world: &mut World) {
    world.resource_mut::<Flashback>().stage = Stage::Idle;
    // The effects as the replay shows them at the jump-in frame; the
    // abandoned future's marks and smoke go.
    crate::replay_effects::adopt(world);
    let origin = world.resource_scope(|world, mut replay: Mut<Replay>| {
        replay.restore_crowd_flag_seed(world.resource::<crate::Driving>());
        replay.finish()
    });
    grade(world, None);
    world.resource_scope(|world, mut driving: Mut<crate::Driving>| {
        if let Some(mut race) = world.get_resource_mut::<crate::achievements::race::RaceAchievements>() {
            race.rewind_to(driving.segment, driving.runtime.ticks, driving.runtime.car().stem());
        }
        driving.paused = false;
    });
    if let Some(mut menu) = world.get_resource_mut::<crate::pause_menu::PauseMenu>()
        && menu.open
    {
        menu.close();
    }
    if let Some(mut post) = world.get_resource_mut::<crate::post_race::PostRace>() {
        post.resume_race();
    }
    let overlays: Vec<Entity> = world
        .query_filtered::<Entity, With<Whiteout>>()
        .iter(world)
        .collect();
    for e in overlays {
        world.despawn(e);
    }
    let driving = world.resource::<crate::Driving>();
    log_line!(
        "drive_flashback version=1 event=resume segment={} tick={} origin={origin:?}",
        driving.segment,
        driving.runtime.ticks
    );
}

#[cfg(test)]
mod race_tests;

#[cfg(test)]
mod transition_tests {
    use super::*;

    fn effects() -> Effects {
        Effects {
            whiteout: Balance {
                contrast: 0.5,
                brightness: 0.75,
                maximum: 0.75,
                ..Balance::NEUTRAL
            },
            flashback: Balance {
                colour: 0.4,
                vignette_amount: 0.6,
                ..Balance::NEUTRAL
            },
            terminal: Balance {
                tint_amount: 0.3,
                ..Balance::NEUTRAL
            },
            crash_slow: Balance::NEUTRAL,
        }
    }

    #[test]
    fn packed_words_unpack_exactly() {
        let mut base = None;
        let start: Vec<u32> = (0..1000).map(|i| i * 7).collect();
        let full = Packed::pack(&start, &mut base);
        assert!(full.runs.is_empty() && full.unpack() == start);
        // A few changed words, one beyond the base, one shorter: runs.
        let mut v = start.clone();
        v[3] = 1;
        v[5] = 2;
        v[900] = 3;
        v.push(4);
        let p = Packed::pack(&v, &mut base);
        assert_eq!(p.runs, [(3, 3), (900, 1), (1000, 1)]);
        assert_eq!(p.unpack(), v);
        assert!(Arc::ptr_eq(&p.base, base.as_ref().unwrap()));
        let short = start[..10].to_vec();
        assert_eq!(Packed::pack(&short, &mut base).unpack(), short);
        // More than a quarter differs: stored whole as the new base.
        let other: Vec<u32> = (0..1000).map(|i| i * 3 + 1).collect();
        let q = Packed::pack(&other, &mut base);
        assert!(q.runs.is_empty() && q.unpack() == other);
        assert!(Arc::ptr_eq(&q.base, base.as_ref().unwrap()));
        // Earlier packs keep their own base.
        assert_eq!(p.unpack(), v);
        // Changes inside, at the edges of and after equal blocks.
        let mut base = None;
        let long: Vec<u32> = (0..1000).map(|i| i ^ 0x55).collect();
        Packed::pack(&long, &mut base);
        let mut w = long.clone();
        for k in [0, 63, 64, 65, 127, 128, 500, 998, 999] {
            w[k] += 1;
        }
        let r = Packed::pack(&w, &mut base);
        assert_eq!(r.runs, [(0, 1), (63, 3), (127, 2), (500, 1), (998, 2)]);
        assert_eq!(r.unpack(), w);
    }

    #[test]
    fn each_flash_starts_white_and_blends_to_its_destination() {
        let e = effects();
        for index in 0..rules::FLASHES {
            assert_eq!(e.balance(index, 0.), e.whiteout);
        }
        assert_eq!(e.balance(0, rules::FLASH_SECONDS), e.flashback);
        assert_eq!(e.balance(1, rules::FLASH_SECONDS), e.flashback);
        // flash3 ends at Effect_0000: the ordinary image.
        assert_eq!(e.balance(2, rules::FLASH_SECONDS), Balance::NEUTRAL);
        assert_eq!(e.balance(0, 0.5 * rules::FLASH_SECONDS).contrast, 0.75);
    }

    #[test]
    fn the_flashes_select_replay_on_car_and_in_game_cameras() {
        assert_eq!(flash_camera(0), None);
        assert_eq!(flash_camera(1), Some(FlashCamera::OnCar));
        assert_eq!(flash_camera(2), Some(FlashCamera::InGame));
    }

    /// The shipped effects and the on-car camera of every car (GRID_GAME_ROOT).
    #[test]
    #[ignore]
    fn shipped_effects_and_every_car_on_car_camera() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let e = Effects::read(&grid_formats::game_fs::read(root.join("postprocess/effects.xml")).unwrap()).unwrap();
        assert_eq!((e.whiteout.contrast, e.whiteout.brightness, e.whiteout.maximum), (0.5, 0.75, 0.75));
        assert_eq!(e.flashback.colour, 0.4156);
        assert_eq!(e.flashback.tint_amount, 0.2987);
        assert_eq!(e.flashback.vignette_amount, 0.6623);
        assert_eq!(e.flashback.vignette_offset, [0.0779, 0.2338]);
        // TerminalFX_01: a strong red tint under a flat black vignette.
        assert_eq!(e.terminal.contrast, 1.7403);
        assert_eq!(e.terminal.tint_amount, 1.);
        assert_eq!(e.terminal.vignette_amount, 0.3247);
        assert_eq!(e.crash_slow, e.flashback);
        assert_eq!(e.wreck(0.), e.whiteout);
        assert_eq!(e.wreck(1.), e.terminal);
        assert_eq!(e.wreck(2.), Balance::NEUTRAL);
        let mut cars = 0;
        for entry in std::fs::read_dir(root.join("cars")).unwrap() {
            let stem = entry.unwrap().file_name().to_string_lossy().into_owned();
            if !grid_formats::game_fs::exists(root.join(format!("cars/{stem}/cameras.xml"))) {
                continue;
            }
            let views = crate::camera::Views::load(&root, &stem).unwrap();
            assert!(views.0.iter().any(|v| v.ident == "replay_driver2"), "{stem}");
            cars += 1;
        }
        assert!(cars >= 40, "{cars}");
    }
}
