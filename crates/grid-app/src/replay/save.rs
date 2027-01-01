//! Saving the race that just ended (docs/REPLAY.md "Saved replays"): the
//! original's Replay Save action (S), which it binds and never reads, while
//! the whole-race replay plays or the results show. An extra: only with
//! `[game] extra_content = on`.
use super::{Kind, Replay, file, scene::Scene};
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

    /// Takes the result of the thread, waiting for it if need be.
    fn finish(&mut self) {
        let Some(thread) = self.job.take() else { return };
        let result = thread.join().unwrap_or(Err(file::Error::Damaged("the save stopped")));
        self.state = match &result {
            Ok(bytes) => {
                log_line!("replay_save version=1 event=saved bytes={bytes}");
                State::Saved
            }
            Err(error) => {
                error!("Replay not saved: {error}");
                if matches!(error, file::Error::Full) { State::Full } else { State::Failed }
            }
        };
    }

    fn begin(&mut self, path: PathBuf, meta: file::Meta, side: file::Side, race: super::stream::Export) {
        let thread =
            std::thread::Builder::new().name("replay save".into()).spawn(move || write(&path, &meta, &side, race));
        match thread {
            Ok(thread) => {
                self.job = Some(thread);
                self.state = State::Writing;
            }
            Err(error) => {
                error!("Replay not saved: {error}");
                self.state = State::Failed;
            }
        }
    }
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
fn name(saved: u64, scene: &Scene) -> String {
    let (y, m, d) = civil(saved / 86_400);
    let s = saved % 86_400;
    let track = scene.route().map_or_else(|| "race".to_owned(), |r| r.track_name().to_owned());
    let track: String = track.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}_{track}.{}", s / 3600, s / 60 % 60, s % 60, file::EXTENSION)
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
    if grid_tools::extra_content::cut_content() || crate::settings::diagnostics().replay_save {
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
    replay: Res<Replay>,
    driving: Res<crate::Driving>,
    actions: Res<Actions>,
    scene: Option<Res<Scene>>,
    post: Option<Res<crate::post_race::PostRace>>,
    trial: Option<Res<crate::time_trial::Trial>>,
    (drift, touge, le_mans, crowd): Events,
) {
    if saver.job.as_ref().is_some_and(JoinHandle::is_finished) {
        saver.finish();
    }
    // A pad has no Replay Save; its Jump In (X) does nothing in a whole-race
    // replay and on the results.
    let scripted = crate::settings::diagnostics().replay_save && saver.state == State::Ready;
    let asked = std::mem::take(&mut saver.asked);
    if !scripted && !asked && !actions.pressed(Action::ReplaySave) && !actions.pressed(Action::ReplayJumpIn) {
        return;
    }
    let (Some(scene), Some(post)) = (scene, post) else { return };
    let of = Some((driving.segment, driving.runtime.ticks));
    if saver.job.is_some() || (saver.of == of && saver.state == State::Saved) || !on_show(&replay, &post) {
        return;
    }
    let Some((mut side, race, ticks)) = replay.save() else { return };
    side.go = trial.as_deref().and_then(|t| t.go());
    side.crashes = crowd.map(|c| c.log().to_vec()).unwrap_or_default();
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
        saved: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        ticks,
        bytes: race.bytes(),
        place: player.map(|r| r.position as u32),
        time,
        scene: scene.0.clone(),
    };
    let path = folder(crate::settings::data_dir()).join(name(meta.saved, &scene));
    log_line!("replay_save version=1 event=begin frames={} recording={}", replay.stream.frames().len(), meta.bytes);
    saver.of = of;
    saver.begin(path, meta, side, race);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_holds_the_date_and_the_track() {
        for (days, date) in [(0, (1970, 1, 1)), (59, (1970, 3, 1)), (11_016, (2000, 2, 29)), (20_814, (2026, 12, 27)), (47_540, (2100, 2, 28)), (47_541, (2100, 3, 1))] {
            assert_eq!(civil(days), date, "{days}");
        }
        let scene = Scene([("game.route".to_owned(), "tracks/japan/haruna/route_1".to_owned())].into());
        assert_eq!(name(20_814 * 86_400 + 3 * 3600 + 5 * 60 + 9, &scene), "2026-12-27_03-05-09_haruna.drigreplay");
        assert_eq!(name(0, &Scene::default()), "1970-01-01_00-00-00_race.drigreplay");
    }
}
