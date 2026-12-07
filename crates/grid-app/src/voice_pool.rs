//! The shared voice pool: every pooled sound of every car asks
//! `grid_tools::voice_pool` for one of the original's 120 channels
//! (docs/AUDIO_RESEARCH.md §25, §45). Loops are held (refreshed by their
//! owner), one-shots start and run for their length; the pool runs once a
//! frame like the original's VoiceManager update (A32B70), after every sound
//! system of the frame, and the owners apply its verdicts.
use bevy::prelude::*;
use grid_tools::voice_pool::{Pool, Request};
use std::collections::BTreeMap;

/// Kinds of pooled sound, the top byte of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Kind {
    Engine = 1,
    Tyre = 2,
    Collision = 3,
    Scrape = 4,
    Ambience = 5,
    Crowd = 6,
    Whine = 7,
}

pub(crate) const KINDS: [Kind; 7] =
    [Kind::Engine, Kind::Tyre, Kind::Collision, Kind::Scrape, Kind::Ambience, Kind::Crowd, Kind::Whine];

/// A pooled sound's key: kind, car (or 0) and the owner's slot.
pub(crate) fn key(kind: Kind, car: usize, slot: u64) -> u64 {
    (kind as u64) << 56 | ((car as u64) & 0xFFFF) << 40 | (slot & 0xFF_FFFF_FFFF)
}

pub(crate) fn kind_of(key: u64) -> u8 {
    (key >> 56) as u8
}

/// A held loop not refreshed for this long is released (its owner went away).
const HELD_FOR: f32 = 0.5;

#[derive(Clone, Copy)]
struct Held {
    request: Request,
    /// Start order, the waiting list's order for equal ranks.
    sequence: u64,
    age: f32,
    /// Not decided yet: a drop now is a failed start.
    fresh: bool,
}

#[derive(Clone, Copy)]
struct Shot {
    request: Request,
    sequence: u64,
    /// Seconds left; the channel frees when it ends.
    remaining: f32,
}

/// Counts for the log and the recorded check.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stats {
    pub updates: u64,
    /// Most requests in one update.
    pub peak_requests: usize,
    /// Updates with more requests than channels.
    pub full_updates: u64,
    /// Steals and failed starts, per kind (index = Kind as usize).
    pub stolen: [u64; 8],
    pub dropped: [u64; 8],
    /// Stolen engine layers by their full level: at or above -30 dB, -30..-45,
    /// -45..-60, below -60.
    pub stolen_engine_db: [u64; 4],
}

#[derive(Resource, Default)]
pub(crate) struct VoicePool {
    pool: Pool,
    held: BTreeMap<u64, Held>,
    shots: BTreeMap<u64, Shot>,
    /// One-shots started since the last update.
    starts: Vec<u64>,
    /// One-shots the last update let start.
    granted: Vec<u64>,
    sequence: u64,
    pub stats: Stats,
    logged_full: bool,
    /// `GRID_VOICE_POOL=0` (developer A/B): every sound plays, nothing is
    /// counted against the 120 channels.
    off: bool,
}

/// The engine mixer's fade for a stolen or restarted layer: its default, or
/// `GRID_VOICE_FADE_MS` (developer A/B; 0 cuts at the block start).
pub(crate) fn mask_fade() -> f32 {
    match crate::dev::var("GRID_VOICE_FADE_MS").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(ms) if ms > 0. => 1. / (ms * 48.),
        Some(_) => 1.,
        None => grid_tools::engine_audio_continuous::MASK_FADE,
    }
}

/// Adds the pool once; every pooled sound module calls it from its install.
/// It runs in `Last`, after every sound system of the frame (the original's
/// VoiceManager update, A32B70, also runs once a frame after the game update).
pub(crate) fn install(app: &mut App) {
    if app.world().contains_resource::<VoicePool>() {
        return;
    }
    let off = crate::dev::var("GRID_VOICE_POOL").is_ok_and(|v| v == "0");
    if off {
        println!("voice_pool version=1 event=off");
    }
    app.insert_resource(VoicePool { off, ..default() })
        .add_systems(Last, (update, summary_on_exit.after(update)));
}

impl VoicePool {
    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    /// A loop asks to sound (or keeps sounding) at `level_db`: the owner's
    /// volume + the group + the distance term in dB.
    pub(crate) fn hold(&mut self, key: u64, priority: u8, group: u8, level_db: f32) {
        let request = Request { key, priority, group, level_db, stream: false };
        match self.held.get_mut(&key) {
            Some(held) => {
                held.request.level_db = level_db;
                held.age = 0.;
            }
            None => {
                let sequence = self.next_sequence();
                self.held.insert(key, Held { request, sequence, age: 0., fresh: true });
            }
        }
    }

    /// The owner stopped the loop.
    pub(crate) fn release(&mut self, key: u64) {
        self.held.remove(&key);
    }

    /// A one-shot of `seconds` asks to start; [`VoicePool::granted`] says after
    /// the next update whether it may.
    pub(crate) fn start_shot(&mut self, key: u64, priority: u8, group: u8, level_db: f32, seconds: f32) {
        let request = Request { key, priority, group, level_db, stream: false };
        let sequence = self.next_sequence();
        self.shots.insert(key, Shot { request, sequence, remaining: seconds.max(0.) });
        self.starts.push(key);
    }

    /// The one-shot started since the last update: the next one decides it.
    pub(crate) fn pending(&self, key: u64) -> bool {
        self.starts.contains(&key)
    }

    /// The one-shots the last update let start.
    pub(crate) fn granted(&self) -> &[u64] {
        &self.granted
    }

    /// The key holds a channel now.
    pub(crate) fn playing(&self, key: u64) -> bool {
        self.off || self.pool.is_playing(key)
    }

    /// A held loop may sound: it holds a channel, or the pool has not
    /// decided on it yet (held since the last update).
    pub(crate) fn allowed(&self, key: u64) -> bool {
        self.off || self.pool.is_playing(key) || self.held.get(&key).is_some_and(|h| h.fresh)
    }

    /// The keys a more important start took the channel from in the last update.
    /// No reset between races is needed: held loops expire after 0.5 s without
    /// a refresh and one-shots free their channels at their end.
    #[cfg(test)]
    pub(crate) fn stolen(&self) -> &[u64] {
        self.pool.stolen()
    }

    /// One VoiceManager update after `seconds`.
    pub(crate) fn decide(&mut self, seconds: f32) {
        if self.off {
            self.granted = std::mem::take(&mut self.starts);
            self.held.clear();
            self.shots.clear();
            return;
        }
        // Held loops whose owner stopped refreshing them, and ended one-shots,
        // free their channels; a one-shot started since the last update has
        // not played yet.
        self.held.retain(|_, h| {
            h.age += seconds;
            h.age <= HELD_FOR
        });
        let starts = std::mem::take(&mut self.starts);
        for (key, shot) in self.shots.iter_mut() {
            if !starts.contains(key) {
                shot.remaining -= seconds;
            }
        }
        self.shots.retain(|_, s| s.remaining > 0.);
        let mut ordered: Vec<(u64, Request)> = self
            .held
            .values()
            .map(|h| (h.sequence, h.request))
            .chain(self.shots.values().map(|s| (s.sequence, s.request)))
            .collect();
        ordered.sort_by_key(|(sequence, _)| *sequence);
        let requests: Vec<Request> = ordered.into_iter().map(|(_, r)| r).collect();
        let verdicts = self.pool.update(&requests);
        self.stats.updates += 1;
        self.stats.peak_requests = self.stats.peak_requests.max(requests.len());
        if requests.len() > self.pool.capacity() {
            self.stats.full_updates += 1;
            if !self.logged_full {
                self.logged_full = true;
                println!(
                    "voice_pool version=1 event=full requests={} channels={}",
                    requests.len(),
                    self.pool.capacity()
                );
            }
        }
        for &key in self.pool.stolen() {
            self.stats.stolen[usize::from(kind_of(key)).min(7)] += 1;
            if kind_of(key) == Kind::Engine as u8
                && let Some(r) = requests.iter().find(|r| r.key == key)
            {
                let bucket = [-30., -45., -60.].iter().take_while(|&&b| r.level_db < b).count();
                self.stats.stolen_engine_db[bucket] += 1;
            }
        }
        self.granted.clear();
        for (request, verdict) in requests.iter().zip(verdicts) {
            let started = starts.contains(&request.key);
            match verdict {
                grid_tools::voice_pool::Verdict::Playing => {
                    if started {
                        self.granted.push(request.key);
                    }
                }
                grid_tools::voice_pool::Verdict::Dropped => {
                    // A dropped one-shot is destroyed; a held loop keeps
                    // asking while its owner holds it.
                    self.shots.remove(&request.key);
                    if started || self.held.get(&request.key).is_some_and(|h| h.fresh) {
                        self.stats.dropped[usize::from(kind_of(request.key)).min(7)] += 1;
                    }
                }
            }
        }
        for held in self.held.values_mut() {
            held.fresh = false;
        }
        // A stolen one-shot is gone.
        for key in self.pool.stolen().to_vec() {
            self.shots.remove(&key);
        }
    }

    /// One line for the log.
    pub(crate) fn summary(&self) -> String {
        let per = |counts: &[u64; 8]| {
            KINDS.iter().map(|k| format!("{:?}:{}", k, counts[*k as usize])).collect::<Vec<_>>().join(",")
        };
        format!(
            "voice_pool version=1 updates={} peak_requests={} full_updates={} stolen={} dropped={} stolen_engine_db={}",
            self.stats.updates,
            self.stats.peak_requests,
            self.stats.full_updates,
            per(&self.stats.stolen),
            per(&self.stats.dropped),
            self.stats.stolen_engine_db.map(|n| n.to_string()).join(",")
        )
    }
}

fn update(mut pool: ResMut<VoicePool>, time: Res<Time>) {
    pool.decide(time.delta_secs());
}

/// Updates between two cumulative summary lines (about a minute at 60 FPS).
const REPORT_UPDATES: u64 = 3600;

/// The run's cumulative summary line every [`REPORT_UPDATES`] updates and once
/// the app exits (the scripted runs leave through `log_out::exit`, which skips
/// destructors; closing the window does not reach `Last` with the exit message,
/// so the periodic line covers those runs).
fn summary_on_exit(pool: Res<VoicePool>, mut exits: MessageReader<AppExit>) {
    let exiting = exits.read().next().is_some();
    let due = pool.stats.updates > 0 && pool.stats.updates.is_multiple_of(REPORT_UPDATES);
    if (exiting && pool.stats.updates > 0) || due {
        println!("{}", pool.summary());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_loop_plays_until_released_or_stale() {
        let mut pool = VoicePool::default();
        let k = key(Kind::Engine, 3, 5);
        pool.hold(k, 0, 1, -10.);
        pool.decide(0.016);
        assert!(pool.playing(k));
        pool.decide(0.3);
        assert!(pool.playing(k));
        pool.decide(0.3);
        assert!(!pool.playing(k), "not refreshed for 0.6 s");
        pool.hold(k, 0, 1, -10.);
        pool.decide(0.016);
        pool.release(k);
        pool.decide(0.016);
        assert!(!pool.playing(k));
    }

    #[test]
    fn a_one_shot_is_granted_once_and_frees_its_channel_when_it_ends() {
        let mut pool = VoicePool::default();
        let k = key(Kind::Collision, 0, 1);
        pool.start_shot(k, 2, 5, -3., 0.05);
        pool.decide(0.016);
        assert_eq!(pool.granted(), &[k]);
        pool.decide(0.016);
        assert!(pool.granted().is_empty() && pool.playing(k));
        pool.decide(0.04);
        assert!(!pool.playing(k));
    }

    #[test]
    fn a_full_pool_takes_the_quietest_opponent_layer_for_an_impact() {
        let mut pool = VoicePool::default();
        for i in 0..120u64 {
            pool.hold(key(Kind::Engine, 1 + i as usize / 12, i % 12), 0, 17, -20. - i as f32 * 0.1);
        }
        pool.decide(0.016);
        // An important impact: the first playing layer in pool order it
        // outranks is the first one, whatever its level.
        let hit = key(Kind::Collision, 0, 7);
        pool.start_shot(hit, 2, 5, -6., 0.3);
        for i in 0..120u64 {
            pool.hold(key(Kind::Engine, 1 + i as usize / 12, i % 12), 0, 17, -20. - i as f32 * 0.1);
        }
        pool.decide(0.016);
        assert_eq!(pool.granted(), &[hit]);
        assert_eq!(pool.stolen(), &[key(Kind::Engine, 1, 0)]);
        assert_eq!(pool.stats.stolen[Kind::Engine as usize], 1);
        // The stolen layer keeps asking (the engine restarts its layers every
        // tick, 436F90) and takes the next channel in pool order it outranks.
        for i in 0..120u64 {
            pool.hold(key(Kind::Engine, 1 + i as usize / 12, i % 12), 0, 17, -20. - i as f32 * 0.1);
        }
        pool.decide(0.016);
        assert!(pool.playing(hit));
        assert!(pool.playing(key(Kind::Engine, 1, 0)));
        assert_eq!(pool.stolen(), &[key(Kind::Engine, 1, 1)]);
    }

    /// A 12-car race asks for far more than 120 voices (the player's twelve
    /// engine layers and twenty tyre voices, eleven opponents' twelve layers
    /// and twelve tyre voices each, further away car by car): the player's
    /// Important voices always sound, the nearest opponent wins its channels
    /// from quieter ones, and the pool stays at 120.
    #[test]
    fn a_twelve_car_race_keeps_the_player_and_the_nearest_opponent() {
        let mut pool = VoicePool::default();
        let hold_all = |pool: &mut VoicePool| {
            for slot in 0..12 {
                pool.hold(key(Kind::Engine, 0, slot), 1, 1, -6.);
            }
            for slot in 0..20 {
                pool.hold(key(Kind::Tyre, 0, slot), 1, 6, -20.);
            }
            for car in 1..12usize {
                let level = -10. - 4. * car as f32;
                for slot in 0..12 {
                    pool.hold(key(Kind::Engine, car, slot), 0, 17, level - slot as f32 * 0.5);
                    pool.hold(key(Kind::Tyre, car, slot), 0, 17, level - 10.);
                }
            }
        };
        for _ in 0..8 {
            hold_all(&mut pool);
            pool.decide(0.016);
        }
        assert_eq!(pool.pool.playing(), 120);
        assert!((0..12).all(|s| pool.playing(key(Kind::Engine, 0, s))));
        assert!((0..20).all(|s| pool.playing(key(Kind::Tyre, 0, s))));
        assert!((0..12).all(|s| pool.playing(key(Kind::Engine, 1, s)) && pool.playing(key(Kind::Tyre, 1, s))));
        assert!(pool.stats.peak_requests == 32 + 11 * 24 && pool.stats.full_updates == 8);
    }

    #[test]
    fn a_dropped_one_shot_is_forgotten() {
        let mut pool = VoicePool::default();
        for i in 0..120u64 {
            pool.hold(key(Kind::Engine, 0, i), 1, 1, -1.);
        }
        pool.decide(0.016);
        let k = key(Kind::Collision, 2, 1);
        pool.start_shot(k, 0, 5, -40., 1.);
        for i in 0..120u64 {
            pool.hold(key(Kind::Engine, 0, i), 1, 1, -1.);
        }
        pool.decide(0.016);
        assert!(pool.granted().is_empty() && !pool.playing(k));
        assert_eq!(pool.stats.dropped[Kind::Collision as usize], 1);
        pool.decide(0.016);
        assert_eq!(pool.stats.dropped[Kind::Collision as usize], 1);
    }
}
