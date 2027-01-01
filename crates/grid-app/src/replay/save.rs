//! Saving the race that just ended (docs/REPLAY.md "Saved replays"): the
//! original's Replay Save action (S), which it binds and never reads, while
//! the whole-race replay plays or the results show; with a part marked
//! (clip.rs), that part alone, also of a saved race. An extra: only with
//! `[game] extra_content = on`.
use super::{Kind, Replay, clip, file, scene::Scene};
use crate::input::{Action, Actions};
use bevy::prelude::*;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    thread::JoinHandle,
};

/// The replays of one player, together (AUTHORED). Nothing is deleted for
/// them: a full folder refuses the next save.
pub const FOLDER_BYTES: u64 = 2 << 30;

/// The file the menu asked to play, for the one-window front end.
static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The file played last: its page opens again when the race is left.
static PLAYED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn choose(file: PathBuf) {
    *PLAYED.lock().unwrap_or_else(|e| e.into_inner()) = Some(file.clone());
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
}

/// Once after a saved race was played: the page to come back to.
pub fn take_played() -> Option<PathBuf> {
    PLAYED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub fn take_chosen() -> Option<PathBuf> {
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("replays")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing saved of this recording yet.
    #[default]
    Ready,
    Writing,
    Saved,
    /// The disk or the folder is full.
    Full,
    Failed,
}

/// The save of the race in this program; its thread is waited for when the
/// race is left, so a started save always ends.
#[derive(Resource, Default)]
pub struct Saver {
    state: State,
    /// Segment and last tick of the recording `state` speaks of.
    of: Option<(u64, u64)>,
    job: Option<JoinHandle<Result<u64, file::Error>>>,
    asked: bool,
    /// The clip saved last, until another mark is set; `job` writes it.
    clip: State,
    clipping: bool,
}

impl State {
    /// What the hint on the results says.
    pub fn words(self, labels: &crate::pause_menu::Labels) -> String {
        match self {
            State::Ready => "Save replay".into(),
            State::Writing => "Saving the replay".into(),
            State::Saved => labels.get("ne_sdu_finish_save_ok").into(),
            State::Full => labels.get("ne_sdu_finish_save_err_nospace").into(),
            State::Failed => labels.get("ne_sdu_finish_save_err_failure").into(),
        }
    }

    fn clip_words(self, labels: &crate::pause_menu::Labels) -> String {
        match self {
            State::Ready => "Save clip".into(),
            State::Writing => "Saving the clip".into(),
            other => other.words(labels),
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Saver {
    /// Where the race of `segment` stands; a restart is a race of its own.
    pub fn state(&self, segment: u64) -> State {
        if self.of.is_some_and(|(of, _)| of == segment) { self.state } else { State::Ready }
    }

    /// The hint on the results was used.
    pub fn ask(&mut self) {
        self.asked = true;
    }

    /// The save keys for the replay's panel, and [`Self::status`].
    pub fn hint(&self, session: &super::Session, segment: u64, labels: &crate::pause_menu::Labels) -> String {
        let p = &session.player;
        let mut text = "   I/O clip start/end".to_owned();
        let offered = |state| !matches!(state, State::Writing | State::Saved);
        if session.marks.any() {
            if session.marks.part((p.start, p.end)).is_some() && offered(self.clip) {
                text.push_str("   S: Save clip");
            }
        } else if session.origin == super::Origin::Results && offered(self.state(segment)) {
            text.push_str("   S: Save replay");
        }
        if let Some(status) = self.status(session, segment, labels) {
            text.push_str(&format!("\n{status}"));
        }
        text
    }

    /// The marked part and how the last save goes, without a key's name;
    /// `None` when there is nothing to tell.
    pub fn status(&self, session: &super::Session, segment: u64, labels: &crate::pause_menu::Labels) -> Option<String> {
        let p = &session.player;
        let told = |state: State, words: String| (state != State::Ready).then_some(words);
        let clip = told(self.clip, self.clip.clip_words(labels));
        if !session.marks.any() {
            let race = || told(self.state(segment), self.state(segment).words(labels));
            return clip.map(|words| format!("Clip: {words}")).or_else(race);
        }
        let clock = |s: f64| crate::race_hud::lap_time((s - p.start).max(0.));
        let (start, end) = session.marks.range((p.start, p.end));
        let short = session.marks.part((p.start, p.end)).is_none().then(|| "too short".to_owned());
        let after = short.or(clip).map_or(String::new(), |words| format!(": {words}"));
        Some(format!("Clip {} - {} ({:.1} s){after}", clock(start), clock(end), (end - start).max(0.)))
    }

    fn set(&mut self, state: State) {
        *(if self.clipping { &mut self.clip } else { &mut self.state }) = state;
    }

    /// Takes the result of the thread, waiting for it if need be.
    fn finish(&mut self) {
        let Some(thread) = self.job.take() else { return };
        let result = thread.join().unwrap_or(Err(file::Error::Damaged("the save stopped")));
        let state = match &result {
            Ok(bytes) => {
                log_line!("replay_save version=1 event=saved bytes={bytes} clip={}", self.clipping);
                State::Saved
            }
            Err(error) => {
                error!("Replay not saved: {error}");
                if matches!(error, file::Error::Full) { State::Full } else { State::Failed }
            }
        };
        self.set(state);
    }

    fn begin(&mut self, clip: bool, work: impl FnOnce() -> Result<u64, file::Error> + Send + 'static) {
        self.clipping = clip;
        match std::thread::Builder::new().name("replay save".into()).spawn(work) {
            Ok(thread) => {
                self.job = Some(thread);
                self.set(State::Writing);
            }
            Err(error) => {
                error!("Replay not saved: {error}");
                self.set(State::Failed);
            }
        }
    }
}

impl Saver {
    fn clip(&mut self, path: PathBuf, meta: file::Meta, side: file::Side, source: clip::Source, part: clip::Part) {
        log_line!(
            "replay_save version=1 event=clip from={:.3} to={:.3} frames={}",
            super::seconds(part.ticks.0),
            super::seconds(part.ticks.1),
            part.frames.len(),
        );
        let meta = file::Meta { version: env!("CARGO_PKG_VERSION").into(), ticks: part.ticks, clip: true, ..meta };
        self.begin(true, move || {
            let frames = clip::cut(source, part.frames)?;
            write(&path, &file::Meta { bytes: frames.bytes(), ..meta }, &side, frames)
        });
    }
}

/// `path`, or a sibling with a number: two saves may share a second.
fn free(path: PathBuf) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let sibling = |n| path.with_file_name(format!("{stem}_{n}.{}", file::EXTENSION));
    if path.exists() { (2..).map(sibling).find(|p| !p.exists()).unwrap_or(path) } else { path }
}

fn write(path: &Path, meta: &file::Meta, side: &file::Side, race: super::stream::Export) -> Result<u64, file::Error> {
    let started = std::time::Instant::now();
    let used: u64 = path.parent().map_or(0, |dir| file::list(dir).iter().map(|l| l.size).sum());
    // The compressed size is not known yet; a race takes at least a quarter.
    if used + race.bytes() / 4 > FOLDER_BYTES {
        return Err(file::Error::Full);
    }
    let size = file::write(path, meta, side, race)?;
    log_line!(
        "replay_save version=1 event=written file={} bytes={size} recording={} ms={}",
        path.display(),
        meta.bytes,
        started.elapsed().as_millis()
    );
    Ok(size)
}

/// `2026-12-27_21-05-09_route_0` (UTC): sorts by date in any file manager.
fn name(saved: u64, scene: &Scene, clip: bool) -> String {
    let (y, m, d) = civil(saved / 86_400);
    let s = saved % 86_400;
    let track = scene.route().map_or_else(|| "race".to_owned(), |r| r.track_name().to_owned());
    let track: String = track.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let clip = if clip { "_clip" } else { "" };
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}_{track}{clip}.{}", s / 3600, s / 60 % 60, s % 60, file::EXTENSION)
}

/// Year, month and day of a day since 1970 (the Gregorian calendar).
pub fn civil(days: u64) -> (u64, u64, u64) {
    // Days since 1 March of year 0, in 400-year eras.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn install(app: &mut App) {
    let checks = crate::settings::diagnostics();
    if grid_tools::extra_content::cut_content() || checks.replay_save || checks.replay_clip.is_some() {
        app.init_resource::<Saver>().add_systems(Update, save);
    }
}

/// Whether the recorded race is over and on show.
fn on_show(replay: &Replay, post: &crate::post_race::PostRace) -> bool {
    match &replay.session {
        Some(s) => s.kind == Kind::Full && s.origin == super::Origin::Results,
        None => post.shows_results(),
    }
}

type Events<'w> = (
    Option<Res<'w, crate::drift_event::DriftEvent>>,
    Option<Res<'w, crate::touge_event::TougeEvent>>,
    Option<Res<'w, crate::le_mans_event::LeMansEvent>>,
    Option<Res<'w, crate::crowd_recoil::Feed>>,
);

#[allow(clippy::too_many_arguments)]
fn save(
    mut saver: ResMut<Saver>,
    mut replay: ResMut<Replay>,
    driving: Res<crate::Driving>,
    actions: Res<Actions>,
    scene: Option<Res<Scene>>,
    post: Option<Res<crate::post_race::PostRace>>,
    trial: Option<Res<crate::time_trial::Trial>>,
    (drift, touge, le_mans, crowd): Events,
) {
    if saver.job.as_ref().is_some_and(JoinHandle::is_finished) {
        saver.finish();
        if saver.clip == State::Saved && saver.clipping && let Some(session) = &mut replay.session {
            session.marks = clip::Marks::default();
        }
    }
    let clip_asked = mark(&mut saver, &mut replay, &actions);
    // A pad has no Replay Save; its Jump In (X) does nothing in a whole-race
    // replay and on the results.
    let scripted = crate::settings::diagnostics().replay_save && saver.state == State::Ready;
    let asked = std::mem::take(&mut saver.asked);
    let key = actions.pressed(Action::ReplaySave) || actions.pressed(Action::ReplayJumpIn);
    if !scripted && !asked && !clip_asked && !key || saver.job.is_some() {
        return;
    }
    if let Some(session) = &mut replay.session {
        session.idle = 0.;
    }
    let saved = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let file_of = |scene: &Scene, clip| free(folder(crate::settings::data_dir()).join(name(saved, scene, clip)));
    let go = trial.as_deref().and_then(|t| t.go());
    let crashes = || crowd.as_deref().map(|c| c.log().to_vec()).unwrap_or_default();
    // With a mark set the key means the part; too short a part saves nothing.
    let marked = !scripted && replay.session.as_ref().is_some_and(|s| s.can_mark() && s.marks.any());
    if marked && let Some(played) = &replay.played {
        // What the race was stands in its file.
        let Some((source, part, side)) = replay.clip() else { return };
        let path = file_of(&Scene(played.meta.scene.clone()), true);
        saver.clip(path, file::Meta { saved, ..played.meta.clone() }, side, source, part);
        return;
    }
    let (Some(scene), Some(post)) = (scene, post) else { return };
    let of = Some((driving.segment, driving.runtime.ticks));
    if replay.is_saved() || !marked && ((saver.of == of && saver.state == State::Saved) || !on_show(&replay, &post)) {
        return;
    }
    let mut scene = scene.clone();
    // The second leg of a touge runs the other way.
    scene.0.insert("game.subroute".into(), replay.director_subroute.to_string());
    let rows = crate::post_race::classification(
        &driving, trial.as_deref(), drift.as_deref(), touge.as_deref(), le_mans.as_deref(),
    );
    let player = rows.iter().find(|r| r.car == 0);
    use crate::post_race::Cell;
    let winner = rows.iter().find_map(|r| if let Cell::Total(t) = r.time { Some(t) } else { None });
    let time = player.and_then(|r| match r.time {
        Cell::Total(t) => Some(t),
        Cell::Gap(behind) => winner.map(|t| t + behind),
        _ => None,
    });
    let meta = file::Meta {
        version: env!("CARGO_PKG_VERSION").into(),
        saved,
        ticks: (0, 0),
        clip: false,
        bytes: 0,
        place: player.map(|r| r.position as u32),
        time,
        scene: scene.0.clone(),
    };
    if marked {
        let Some((source, part, side)) = replay.clip() else { return };
        let side = file::Side { go, crashes: crashes(), ..side }.until(part.ticks.1);
        saver.clip(file_of(&scene, true), meta, side, source, part);
        return;
    }
    let Some((side, race, ticks)) = replay.save() else { return };
    let side = file::Side { go, crashes: crashes(), ..side };
    let (path, meta) = (file_of(&scene, false), file::Meta { ticks, bytes: race.bytes(), ..meta });
    log_line!("replay_save version=1 event=begin frames={} recording={}", replay.stream.frames().len(), meta.bytes);
    saver.of = of;
    saver.begin(false, move || write(&path, &meta, &side, race));
}

/// The marks of the shown replay; `true` when diagnostics replay_clip asks to
/// save its part.
fn mark(saver: &mut Saver, replay: &mut Replay, actions: &Actions) -> bool {
    let Some(session) = replay.session.as_mut().filter(|s| s.can_mark()) else { return false };
    if let Some((from, to)) = crate::settings::diagnostics().replay_clip.filter(|_| saver.clip == State::Ready) {
        let first = session.player.start;
        session.marks = clip::Marks { start: Some(first + from), end: Some(first + to) };
        return true;
    }
    let (start, end) = (actions.pressed(Action::ReplayClipStart), actions.pressed(Action::ReplayClipEnd));
    // Not while the clip of the marks is written, nor under black.
    if !(start || end) || saver.job.is_some() || !session.finish_fade.is_none_or(|f| f == super::FinishFade::Play) {
        return false;
    }
    if start {
        session.marks.set_start(session.player.time);
    } else {
        session.marks.set_end(session.player.time);
    }
    session.idle = 0.;
    saver.clip = State::Ready;
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys a player has, on the whole race and then on the clip of it.
    #[test]
    fn marked_with_the_keys_a_part_is_saved_and_played_alone() {
        use crate::input::{ActionMap, Pads, Source};
        use file::tests::{folder, meta, race, side};
        let labels = crate::pause_menu::Labels::default();
        let views = crate::camera::Views::fallback();
        let mut actions = Actions::new(ActionMap::keyboard(), Pads::Any);
        let mut press = |saver: &mut Saver, replay: &mut Replay, key: KeyCode, time: f64| {
            replay.session.as_mut().unwrap().player.time = time;
            actions.update(|_| Some(0.));
            actions.update(|s| Some(f32::from(u8::from(s == Source::Key(key)))));
            assert!(!mark(saver, replay, &actions));
        };
        let (start, end) = (super::super::seconds(4000), super::super::seconds(5000));

        let mut replay = Replay::new(race(3000, None, 1 << 30), None);
        let mut saver = Saver::default();
        // An Instant Replay takes no marks.
        assert!(replay.start(Kind::Instant, super::super::Origin::Race, false, &views));
        press(&mut saver, &mut replay, KeyCode::KeyI, start);
        assert!(!replay.session.as_ref().unwrap().marks.any());
        assert!(replay.start(Kind::Full, super::super::Origin::Results, false, &views));
        let hint = |saver: &Saver, replay: &Replay| saver.hint(replay.session.as_ref().unwrap(), 0, &labels);
        assert!(hint(&saver, &replay).ends_with("S: Save replay"), "{}", hint(&saver, &replay));
        assert_eq!(saver.status(replay.session.as_ref().unwrap(), 0, &labels), None);
        press(&mut saver, &mut replay, KeyCode::KeyI, start);
        press(&mut saver, &mut replay, KeyCode::KeyO, end);
        assert!(hint(&saver, &replay).contains("S: Save clip"), "{}", hint(&saver, &replay));
        let status = |saver: &Saver, replay: &Replay| saver.status(replay.session.as_ref().unwrap(), 0, &labels);
        assert!(status(&saver, &replay).unwrap().ends_with("(16.0 s)"));

        let (source, part, side) = {
            let (source, part, cut) = replay.clip().unwrap();
            (source, part, file::Side { entries: cut.entries, ..side() })
        };
        assert_eq!(part.ticks, (4000, 5000));
        let dir = folder("keys");
        let path = dir.join("a_clip.drigreplay");
        saver.clip(path.clone(), file::Meta { place: Some(2), ..meta(&replay.stream) }, side, source, part);
        assert!(status(&saver, &replay).unwrap().ends_with("(16.0 s): Saving the clip"));
        assert!(!hint(&saver, &replay).contains("S:"));
        saver.finish();
        assert_eq!((saver.clip, saver.state), (State::Saved, State::Ready));

        // The clip shows the part alone; the frames before it are there.
        let mut clip = Replay::new(crate::replay::stream::Stream::new(Default::default(), None), None);
        clip.play(file::open(&path).unwrap());
        assert!(clip.start(Kind::Full, super::super::Origin::Saved, false, &views));
        let player = &clip.session.as_ref().unwrap().player;
        assert_eq!((player.start, player.end, player.time), (start, end, start));
        assert!(clip.stream.tick(clip.stream.frames().start) <= 4000 - clip::LEAD.0);
        assert!(!hint(&saver, &clip).contains("S:"));
        // A part of the clip: its own start stands for the missing mark.
        saver.clip = State::Ready;
        press(&mut saver, &mut clip, KeyCode::KeyO, super::super::seconds(4500));
        assert_eq!(clip.clip().unwrap().1.ticks, (4000, 4500));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(free(PathBuf::from("no/such.drigreplay")), PathBuf::from("no/such.drigreplay"));
    }

    #[test]
    fn a_name_holds_the_date_and_the_track() {
        for (days, date) in [(0, (1970, 1, 1)), (59, (1970, 3, 1)), (11_016, (2000, 2, 29)), (20_814, (2026, 12, 27)), (47_540, (2100, 2, 28)), (47_541, (2100, 3, 1))] {
            assert_eq!(civil(days), date, "{days}");
        }
        let scene = Scene([("game.route".to_owned(), "tracks/japan/haruna/route_1".to_owned())].into());
        assert_eq!(name(20_814 * 86_400 + 3 * 3600 + 5 * 60 + 9, &scene, false), "2026-12-27_03-05-09_haruna.drigreplay");
        assert_eq!(name(0, &Scene::default(), true), "1970-01-01_00-00-00_race_clip.drigreplay");
    }
}
