//! The guide's voice behind the career's pages (docs/CAREER_GUIDE_SPEECH.md):
//! a page that opens names its speech state, `grid_tools::career::guide`
//! picks the line, and the race engineer's manager plays it, after the
//! player's name, on the Codriver group. Presentation only.
use crate::speech_sound::{self, Command, SpeechSource, Voice};
use bevy::prelude::*;
use grid_tools::{
    audio_mix::{self, Table},
    career::{Career, Catalogue, guide::{Guide, Moment}},
    speech::{LINE_RATE, Line, Manager, Params, Rules},
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc::Sender},
};

/// What every page of the career's screen may use.
#[derive(Resource)]
pub(crate) struct GuideVoice {
    root: PathBuf,
    language: &'static str,
    guide: Guide,
    manager: Manager,
    commands: Sender<Command>,
    /// The message of the line playing, or of the last one.
    message: String,
    /// Seconds left of the line playing [I: taken from its length, as the
    /// race's voice does, so a run without a device still goes on].
    playing: f32,
    /// The open page's voice stops on leaving.
    stops: bool,
    /// A line began since [`GuideVoice::began`] was last asked.
    began: bool,
    /// A recording of [`GARAGE`] that no message names; it waits for the page's
    /// own lines.
    after: Option<&'static str>,
}

/// The folder of the guide's recordings.
const GARAGE: &str = "00_garage";

/// Nothing without the installation's speech files. Without an audio device
/// the rules still run, as they keep the career's best places and counts.
pub(crate) fn install(app: &mut App, root: &Path, speech: u8, who: Voice, career: &Career) {
    let device = !crate::frame_pacing::audio_off() && app.is_plugin_added::<bevy::audio::AudioPlugin>();
    let level = match Table::load(root) {
        // The front end's mix, as the garage's ambience.
        Ok(table) => {
            let trim = audio_mix::slider_db(f32::from(speech) / 100.);
            table.group_db(audio_mix::NORMAL, audio_mix::Camera::FrontEnd, speech_sound::CODRIVER, trim)
        }
        Err(error) => {
            warn!("Audio group mix unavailable; no guide's voice: {error}");
            return;
        }
    };
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |t| t.subsec_nanos());
    match voice(root, level, &who, career, seed) {
        Ok((voice, source)) => {
            if device {
                speech_sound::queue_source(app, source);
            }
            app.insert_resource(voice).add_systems(Update, play);
            log_line!("guide_voice version=1 event=queued device={device} level={level:.1} audio_name={} language={}", who.name.as_deref().unwrap_or("off"), who.language.folder());
        }
        Err(error) => warn!("The guide's voice is unavailable: {error}"),
    }
}

fn voice(
    root: &Path,
    level: f32,
    who: &Voice,
    career: &Career,
    seed: u32,
) -> Result<(GuideVoice, SpeechSource), String> {
    let mut manager = Manager::new(Arc::new(Rules::load(root)?), seed);
    manager.set_guide_player_name(who.name.as_deref());
    for (message, total) in &career.guide.played {
        manager.set_total(message, *total);
    }
    let (commands, source, group_db) = speech_sound::source();
    group_db[0].store(level.to_bits(), Ordering::Relaxed);
    let voice = GuideVoice {
        root: root.to_owned(),
        language: who.language.folder(),
        guide: Guide::load(root)?,
        manager,
        commands,
        message: String::new(),
        playing: 0.,
        stops: false,
        began: false,
        after: None,
    };
    Ok((voice, source))
}

impl GuideVoice {
    /// A page opened: its speech state `id` says what it has to say. A page
    /// may have several; the first line plays, the others wait half a second
    /// and are dropped (`queueValue`). Whether the career changed and needs
    /// saving. The page before is [`GuideVoice::leave`]'s business.
    pub(crate) fn open(&mut self, id: &str, cat: &Catalogue, career: &mut Career, moment: &Moment) -> bool {
        let Some(state) = self.guide.state(id) else { return false };
        let blocking = state.blocking();
        self.stops |= state.stops_on_exit();
        if blocking {
            // 0x57EFA0: a page that waits for its line starts it at once.
            self.silence();
        }
        let before = career.guide.clone();
        let boards = (career.leaderboards.best_driver, career.leaderboards.best_team);
        let line = self.guide.line(id, cat, career, moment);
        let queued = line.as_ref().is_some_and(|line| self.manager.post(line));
        log_line!("guide_voice version=1 event=open state={id} line={} queued={queued}", line.as_deref().unwrap_or("none"));
        before != career.guide || boards != (career.leaderboards.best_driver, career.leaderboards.best_team)
    }

    /// A line that a page speaks by its name (0x47B0F0).
    pub(crate) fn say(&mut self, message: &str) {
        let queued = self.manager.post(message);
        log_line!("guide_voice version=1 event=say line={message} queued={queued}");
    }

    /// A recording that no message names, once the page has said its own.
    pub(crate) fn afterwards(&mut self, file: &'static str) {
        self.after = Some(file);
    }

    /// The message, or the file of [`GuideVoice::afterwards`], playing now.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    /// An extra line after an event, only where the original's pages said nothing.
    pub(crate) fn extra_after_event(&mut self, career: &Career, moment: &Moment) {
        if !self.manager.busy()
            && self.playing <= 0.
            && let Some(line) = self.guide.extra_after_event(career, moment)
        {
            let queued = self.manager.post(line);
            log_line!("guide_voice version=1 event=extra line={line} queued={queued}");
        }
    }

    /// The Help of a page (`IBNonQueueingSpeech`, 0x512920): cuts short what
    /// is said, but a line that runs already is not begun again.
    pub(crate) fn help(&mut self, message: &str) {
        if self.playing > 0. && self.message == message {
            return;
        }
        self.silence();
        let queued = self.manager.post(message);
        log_line!("guide_voice version=1 event=help line={message} queued={queued}");
    }

    /// The page is left (0x57EF30).
    pub(crate) fn leave(&mut self) {
        if std::mem::take(&mut self.stops) {
            self.silence();
        }
    }

    /// Whether a line began since the last call.
    pub(crate) fn began(&mut self) -> bool {
        std::mem::take(&mut self.began)
    }

    #[cfg(test)]
    fn speaking(&self) -> bool {
        self.manager.busy() || self.playing > 0.
    }

    /// Stops the voice and forgets what is queued (0x470B60).
    pub(crate) fn silence(&mut self) {
        self.manager.silence();
        self.after = None;
        self.playing = 0.;
        let _ = self.commands.send(Command::Stop);
    }

    /// The play counts into the career, before it is saved; whether one rose.
    pub(crate) fn store(&self, career: &mut Career) -> bool {
        let played = self.manager.totals().map(|(message, n)| (message.to_string(), n)).collect();
        std::mem::replace(&mut career.guide.played, played) != career.guide.played
    }

    fn frame(&mut self, delta: f32) {
        self.playing = (self.playing - delta).max(0.);
        let root = &self.root;
        let exists = |line: &Line| grid_formats::game_fs::is_file(line.path(root, self.language));
        let out = self.manager.frame(delta, &Params::default(), self.playing > 0., false, &exists);
        if out.stop {
            self.playing = 0.;
            let _ = self.commands.send(Command::Stop);
        }
        if let Some(line) = out.play {
            self.speak(&line.message, &line.folder, &line.file);
        } else if self.playing <= 0. && !self.manager.busy() && let Some(file) = self.after.take() {
            self.speak(file, GARAGE, file);
        }
    }

    fn speak(&mut self, message: &str, folder: &str, file: &str) {
        let path = self.root.join("audio/speech").join(self.language).join(folder).join(format!("{file}.raw"));
        match grid_formats::game_fs::read(&path) {
            Ok(bytes) => {
                let samples: Arc<[i16]> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                self.playing = samples.len() as f32 / LINE_RATE as f32;
                self.began = true;
                message.clone_into(&mut self.message);
                let _ = self.commands.send(Command::Play(samples, false));
                log_line!("guide_voice version=1 event=play message={message} file={folder}/{file}");
            }
            Err(error) => warn!("speech line {}: {error}", path.display()),
        }
    }
}

fn play(
    mut voice: ResMut<GuideVoice>,
    time: Res<Time>,
    fade: Option<Res<crate::transition::Fade>>,
    film: Option<Res<crate::film::HoldsInput>>,
) {
    // The screen ends: so does its voice [I]. A film has its own sound.
    if film.is_some() || fade.is_some_and(|f| f.closes()) {
        if voice.playing > 0. || voice.manager.busy() {
            voice.silence();
        }
        return;
    }
    voice.frame(time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;
    use std::time::Duration;

    /// Every licence has a line of its own, which begins at once.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_licence_is_announced() {
        use grid_tools::career::{data::Region, reputation::Licence};
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let regional = [Region::Europe, Region::UnitedStates, Region::Japan].map(|r| [(r, 1), (r, 2)]);
        let mut said = std::collections::BTreeSet::new();
        for (region, rank) in regional.into_iter().flatten().chain([(Region::International, 3)]) {
            // Without the player's name, which is a recording of its own before the line.
            let who = Voice { language: Default::default(), name: None };
            let (mut voice, _source) = voice(&root, 0., &who, &Career::new(), 1).unwrap();
            let line = Licence { region, rank, limit: 0 }.line();
            voice.say(line);
            let mut waited = 0;
            while !voice.began() {
                voice.frame(1. / 30.);
                waited += 1;
                assert!(waited < 10, "{line} is late");
            }
            assert!((3. ..10.).contains(&voice.playing), "{line}: {} s", voice.playing);
            said.insert(line);
        }
        assert_eq!(said.len(), 7);
    }

    /// The whole path the player gets: the page, the system, the messages
    /// and the decoder.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_page_is_heard_on_its_first_visit_only() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let cat = Catalogue::load(&root).unwrap();
        let mut career = Career::new();
        let who = Voice { language: Default::default(), name: Some("M_46".into()) };
        let (voice, source) = voice(&root, 0., &who, &career, 1).unwrap();
        let mut decoder = source.decoder();
        let mut app = App::new();
        app.init_resource::<Time>().insert_resource(voice).add_systems(Update, play);
        let rate = grid_tools::engine_audio::RATE as usize;
        let mut step = |app: &mut App| {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f32(1. / 30.));
            app.update();
            (0..rate / 30 * 2).map(|_| decoder.next().unwrap().abs()).fold(0., f32::max)
        };
        let hear = |app: &mut App, step: &mut dyn FnMut(&mut App) -> f32| {
            let (mut loudest, mut frames) = (0f32, 0);
            while frames < 5 || app.world().resource::<GuideVoice>().speaking() {
                loudest = loudest.max(step(app));
                frames += 1;
                assert!(frames < 30 * 60, "the line never ends");
            }
            (loudest, frames)
        };
        let open = |app: &mut App, career: &mut Career| {
            app.world_mut().resource_mut::<GuideVoice>().open("speech_intro_driver_offers", &cat, career, &Moment::default())
        };
        open(&mut app, &mut career);
        let (loudest, frames) = hear(&mut app, &mut step);
        assert!(loudest > 0.05 && frames > 30, "{loudest} after {frames} frames");
        assert!(app.world().resource::<GuideVoice>().store(&mut career));
        assert_eq!(career.guide.played.get("Driver_Offers_Intro"), Some(&1));
        // The second visit opens at once and is silent.
        open(&mut app, &mut career);
        let (loudest, frames) = hear(&mut app, &mut step);
        assert!(loudest < 0.01 && frames == 5, "{loudest} after {frames} frames");
        assert!(!app.world().resource::<GuideVoice>().store(&mut career));
        // Help cuts another line short, but is not begun again while it runs.
        // Both lines are one recording.
        let mut say = |app: &mut App, help: bool, frames: usize| {
            let mut voice = app.world_mut().resource_mut::<GuideVoice>();
            if help {
                voice.help("Ebay_Buy_Help");
            } else {
                assert!(voice.manager.post("Intro_Ebay_Buy"));
            }
            for _ in 0..frames {
                step(app);
                if frames > 20 && app.world().resource::<GuideVoice>().message == "Ebay_Buy_Help" {
                    break;
                }
            }
            let voice = app.world().resource::<GuideVoice>();
            (voice.message.clone(), voice.playing)
        };
        // The player's name comes first, the line itself is still to come.
        assert_eq!(say(&mut app, false, 20).0, "Intro_Ebay_Buy");
        let (message, first) = say(&mut app, true, 30 * 12);
        assert!(message == "Ebay_Buy_Help" && first > 2., "{message} {first}");
        let (_, second) = say(&mut app, true, 20);
        assert!(second < first - 0.5, "begun again: {first} {second}");
        // A recording without a message waits for the page's own lines.
        {
            let mut voice = app.world_mut().resource_mut::<GuideVoice>();
            voice.silence();
            voice.help("Ebay_Buy_Help");
            voice.afterwards("dirtsave_check");
            voice.began();
        }
        let mut heard = Vec::new();
        for _ in 0..30 * 60 {
            step(&mut app);
            let mut voice = app.world_mut().resource_mut::<GuideVoice>();
            if voice.began() {
                heard.push(voice.message().to_owned());
                heard.dedup(); // the player's name is a recording before the line
            }
            if heard.last().is_some_and(|line| line == "dirtsave_check") && !voice.speaking() {
                break;
            }
        }
        assert_eq!(heard, ["Ebay_Buy_Help", "dirtsave_check"]);
    }
}
