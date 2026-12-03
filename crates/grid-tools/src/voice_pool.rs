//! The original's voice pool and voice stealing (docs/AUDIO_RESEARCH.md §25,
//! §45): 120 channels (43EC80, software mixing), the VoiceManager update
//! A32B70 that sorts the waiting voices (A32DE0 with A23530), binds them to
//! free channels (A23630), steals the first playing voice a waiting one
//! outranks (A31E30, A23730) and drops the rest; nothing is virtualised.
//! Presentation only: the pool decides which logical sounds may sound.

/// Channels with software mixing, `hardware_settings_config.xml` `voices="120"`.
pub const CHANNELS: usize = 120;
/// MaxImportantVoices per mix group (433AA0 sets +0x20 = 50 on all 21 groups).
pub const MAX_IMPORTANT: usize = 50;

/// StartVoice's priority (+0x40): 0 = Unimportant, 1 = Important, 2 = Vital.
pub const UNIMPORTANT: u8 = 0;
pub const IMPORTANT: u8 = 1;
pub const VITAL: u8 = 2;

/// One logical sound asking to sound this update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    /// The caller's stable identity of the sound (car, slot, layer…).
    pub key: u64,
    /// The priority given at start; a playing voice keeps the one it got.
    pub priority: u8,
    /// Mix group, for the MaxImportantVoices cap.
    pub group: u8,
    /// The voice's level in dB as A23B70 computes +0xCC: the owner's volume
    /// (+0x14, −48..0) + the group's + the distance and direction term,
    /// at most 0 and at least −96.3. The tie-break among equal priorities, so a
    /// loop held at −47 dB ranks as quiet.
    pub level_db: f32,
    /// A stream that may not steal (IsStreamed, bank ≠ 0x2FED).
    pub stream: bool,
}

/// What happened to a request this update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Holds a channel.
    Playing,
    /// Asked to start and found neither a free channel nor anything less
    /// important ("can't find anything less important"): dropped.
    Dropped,
}

#[derive(Clone, Copy, Debug)]
struct Voice {
    key: u64,
    priority: u8,
    group: u8,
    /// +0x70: ftol(+0xCC × 1000), refreshed every update (A23F10).
    rank: i32,
}

/// +0x70 = ftol(+0xCC × 1000.0) (A23F10, constant 0xCB47E8).
pub fn rank(level_db: f32) -> i32 {
    (level_db.clamp(FLOOR_DB, 0.) * 1000.) as i32
}

/// A23B70's floor for +0xCC.
pub const FLOOR_DB: f32 = -96.3;

/// +0xCC: a voice's full level (owner volume + group + distance) clamped to
/// the floor and 0 dB; silence (`-inf`, NaN) is the floor.
pub fn full_level_db(db: f32) -> f32 {
    if db.is_nan() {
        FLOOR_DB
    } else {
        db.clamp(FLOOR_DB, 0.)
    }
}

/// A23530: `a` outranks `b` (higher priority, then the higher +0x70).
fn outranks(a: (u8, i32), b: (u8, i32)) -> bool {
    b.0 < a.0 || (b.0 == a.0 && b.1 < a.1)
}

/// The pool's channels, in pool order (the order A31E30 searches for a victim).
#[derive(Clone, Debug)]
pub struct Pool {
    channels: Vec<Option<Voice>>,
    /// Voices stolen in the last update, for the callers to release.
    stolen: Vec<u64>,
}

impl Default for Pool {
    fn default() -> Self {
        Self::new(CHANNELS)
    }
}

impl Pool {
    pub fn new(channels: usize) -> Self {
        Self { channels: vec![None; channels], stolen: Vec::new() }
    }

    pub fn capacity(&self) -> usize {
        self.channels.len()
    }

    /// Channels in use.
    pub fn playing(&self) -> usize {
        self.channels.iter().flatten().count()
    }

    pub fn is_playing(&self, key: u64) -> bool {
        self.channels.iter().flatten().any(|v| v.key == key)
    }

    /// The keys a later start took the channel from in the last update.
    pub fn stolen(&self) -> &[u64] {
        &self.stolen
    }

    /// Forget every voice (a new race, a reset).
    pub fn clear(&mut self) {
        self.channels.iter_mut().for_each(|c| *c = None);
        self.stolen.clear();
    }

    /// One VoiceManager update (A32B70). `requests` are every logical sound
    /// that wants to sound now: a key already holding a channel keeps playing
    /// (its +0x70 refreshed), a key no longer requested frees its channel (the
    /// owner stopped it), a new key is a start. Returns one verdict per request,
    /// in order. A stolen voice is `Dropped` only if it asks again in a later
    /// update and cannot win a channel back; this update it is reported through
    /// [`Pool::stolen`].
    pub fn update(&mut self, requests: &[Request]) -> Vec<Verdict> {
        self.stolen.clear();
        // Owners that stopped their voice free the channel; playing voices
        // refresh their level rank.
        for c in self.channels.iter_mut() {
            if let Some(v) = c {
                match requests.iter().find(|r| r.key == v.key) {
                    Some(r) => v.rank = rank(r.level_db),
                    None => *c = None,
                }
            }
        }
        let mut verdicts = vec![Verdict::Dropped; requests.len()];
        // Starts, with the group cap applied as StartVoice does: a group whose
        // Important and Vital voices reach the cap starts new ones as
        // Unimportant.
        let mut important = [0usize; 256];
        for v in self.channels.iter().flatten() {
            if v.priority > UNIMPORTANT {
                important[v.group as usize] += 1;
            }
        }
        let mut waiting: Vec<(usize, Voice, bool)> = Vec::new();
        for (i, r) in requests.iter().enumerate() {
            if self.is_playing(r.key) {
                verdicts[i] = Verdict::Playing;
                continue;
            }
            if waiting.iter().any(|w| requests[w.0].key == r.key) {
                continue;
            }
            let mut priority = r.priority;
            if priority > UNIMPORTANT {
                if important[r.group as usize] >= MAX_IMPORTANT {
                    priority = UNIMPORTANT;
                } else {
                    important[r.group as usize] += 1;
                }
            }
            let voice = Voice { key: r.key, priority, group: r.group, rank: rank(r.level_db) };
            waiting.push((i, voice, r.stream));
        }
        // A32DE0: the most important first; equal ones keep the request order.
        waiting.sort_by_key(|a| std::cmp::Reverse((a.1.priority, a.1.rank)));
        for (i, voice, stream) in waiting {
            if let Some(free) = self.channels.iter_mut().find(|c| c.is_none()) {
                *free = Some(voice);
                verdicts[i] = Verdict::Playing;
                continue;
            }
            if stream {
                // "no free channels to play stream".
                continue;
            }
            let me = (voice.priority, voice.rank);
            let victim = self
                .channels
                .iter_mut()
                .find(|c| c.is_some_and(|v| outranks(me, (v.priority, v.rank))));
            if let Some(c) = victim {
                self.stolen.push(c.unwrap().key);
                *c = Some(voice);
                verdicts[i] = Verdict::Playing;
            }
        }
        // A voice that was granted this update and then lost its channel to a
        // later, more important start is not playing either.
        for (i, r) in requests.iter().enumerate() {
            if verdicts[i] == Verdict::Playing && !self.is_playing(r.key) {
                verdicts[i] = Verdict::Dropped;
            }
        }
        verdicts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(key: u64, priority: u8, level_db: f32) -> Request {
        Request { key, priority, group: 0, level_db, stream: false }
    }

    #[test]
    fn free_channels_take_every_start() {
        let mut pool = Pool::new(4);
        let r: Vec<_> = (0..4).map(|k| req(k, 0, -10.)).collect();
        assert!(pool.update(&r).iter().all(|v| *v == Verdict::Playing));
        assert_eq!(pool.playing(), 4);
    }

    #[test]
    fn a_full_pool_steals_the_first_voice_the_start_outranks() {
        let mut pool = Pool::new(3);
        pool.update(&[req(1, 0, -5.), req(2, 0, -30.), req(3, 0, -20.)]);
        // Starts take channels loudest first (A32DE0), so the pool order is
        // 1, 3, 2. A nearer unimportant voice takes the first playing voice it
        // outranks in that order: key 3 (−20 dB), not the quietest key 2.
        let r = [req(1, 0, -5.), req(2, 0, -30.), req(3, 0, -20.), req(4, 0, -10.)];
        let v = pool.update(&r);
        assert_eq!(pool.stolen(), &[3]);
        assert_eq!(v, vec![Verdict::Playing, Verdict::Playing, Verdict::Dropped, Verdict::Playing]);
    }

    #[test]
    fn pool_order_not_the_quietest_decides_the_victim() {
        let mut pool = Pool::new(2);
        pool.update(&[req(1, 0, -20.), req(2, 0, -40.)]);
        pool.update(&[req(1, 0, -20.), req(2, 0, -40.), req(3, 0, -10.)]);
        // Key 1 comes first in pool order and is outranked: A31E30 takes it.
        assert_eq!(pool.stolen(), &[1]);
        assert!(pool.is_playing(2) && pool.is_playing(3));
    }

    #[test]
    fn nothing_less_important_drops_the_start() {
        let mut pool = Pool::new(2);
        pool.update(&[req(1, 1, -20.), req(2, 0, -5.)]);
        let v = pool.update(&[req(1, 1, -20.), req(2, 0, -5.), req(3, 0, -10.)]);
        assert_eq!(v[2], Verdict::Dropped);
        assert!(pool.stolen().is_empty());
        // Priority beats level: an important quiet voice wins over a loud
        // unimportant one.
        let v = pool.update(&[req(1, 1, -20.), req(2, 0, -5.), req(4, 1, -80.)]);
        assert_eq!(v[2], Verdict::Playing);
        assert_eq!(pool.stolen(), &[2]);
    }

    #[test]
    fn waiting_voices_bind_by_priority_then_level() {
        let mut pool = Pool::new(2);
        let v = pool.update(&[req(1, 0, -50.), req(2, 0, -5.), req(3, 2, -90.)]);
        assert_eq!(v, vec![Verdict::Dropped, Verdict::Playing, Verdict::Playing]);
    }

    #[test]
    fn a_stopped_voice_frees_its_channel_and_a_dropped_loop_can_return() {
        let mut pool = Pool::new(1);
        pool.update(&[req(1, 0, -5.)]);
        assert_eq!(pool.update(&[req(1, 0, -5.), req(2, 0, -50.)])[1], Verdict::Dropped);
        assert_eq!(pool.update(&[req(2, 0, -50.)]), vec![Verdict::Playing]);
        assert_eq!(pool.playing(), 1);
    }

    #[test]
    fn the_level_rank_is_refreshed_while_playing() {
        let mut pool = Pool::new(1);
        pool.update(&[req(1, 0, -5.)]);
        // The playing voice drove away: a nearer start now outranks it.
        pool.update(&[req(1, 0, -60.), req(2, 0, -20.)]);
        assert_eq!(pool.stolen(), &[1]);
    }

    #[test]
    fn streams_never_steal_but_can_be_stolen() {
        let mut pool = Pool::new(1);
        pool.update(&[req(1, 0, -5.)]);
        let s = Request { stream: true, ..req(2, 2, 0.) };
        assert_eq!(pool.update(&[req(1, 0, -5.), s])[1], Verdict::Dropped);
        let mut pool = Pool::new(1);
        pool.update(&[Request { stream: true, ..req(2, 0, -40.) }]);
        let v = pool.update(&[Request { stream: true, ..req(2, 0, -40.) }, req(3, 1, -40.)]);
        assert_eq!(v, vec![Verdict::Dropped, Verdict::Playing]);
    }

    #[test]
    fn the_group_cap_demotes_important_starts() {
        let mut pool = Pool::new(MAX_IMPORTANT + 2);
        let mut r: Vec<_> = (0..MAX_IMPORTANT as u64).map(|k| req(k, 1, -10.)).collect();
        pool.update(&r);
        // The 51st Important start in the same group counts as Unimportant, so
        // with one free channel left it binds, and the next one cannot steal
        // from the 50 Important voices but may from the demoted one.
        r.push(req(100, 1, -10.));
        r.push(req(101, 0, -10.));
        pool.update(&r);
        r.push(req(102, 0, -5.));
        let v = pool.update(&r);
        assert_eq!(v[r.len() - 1], Verdict::Playing);
        assert_eq!(pool.stolen(), &[100]);
    }

    #[test]
    fn rank_is_the_truncated_clamped_millibel_level() {
        assert_eq!(rank(-96.3), -96300);
        assert_eq!(rank(-0.0004), 0);
        assert_eq!(rank(-12.3456), -12345);
        assert_eq!(rank(3.), 0);
        assert_eq!(rank(-200.), -96300);
    }
}
