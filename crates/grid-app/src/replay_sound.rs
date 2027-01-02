//! The replay's tape sounds, paused bed and crash boom (`grid_tools::replay_audio`,
//! docs/REPLAY.md §2.7). The samples are read when the first replay opens.
use crate::replay::{Session, opening::Opening, player};
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix::Table,
    replay_audio::{BED_GROUP, Bank, Command, Control, Input, Mixer, Mode, TAPE_GROUP},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;

enum Message {
    Bank(Arc<Bank>),
    /// The two groups' levels in dB.
    Groups(f32, f32),
    Do(Command),
}

#[derive(Resource)]
struct ReplaySound {
    /// The game folder, until the samples are asked for.
    root: Option<PathBuf>,
    table: Option<Arc<Table>>,
    sender: Sender<Message>,
    control: Control,
    groups: (f32, f32),
    commands: Vec<Command>,
}

#[derive(Asset, TypePath)]
struct ReplaySource(Mutex<Option<Receiver<Message>>>);

#[derive(Resource)]
struct Pending(Option<ReplaySource>);

struct Decoder {
    mixer: Mixer,
    messages: Option<Receiver<Message>>,
    frame: [f32; 2],
    channel: usize,
    count: usize,
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            if self.count.is_multiple_of(64)
                && let Some(messages) = &self.messages
            {
                while let Ok(message) = messages.try_recv() {
                    match message {
                        Message::Bank(bank) => self.mixer.set_bank(bank),
                        Message::Groups(tape, bed) => self.mixer.set_groups(tape, bed),
                        Message::Do(command) => self.mixer.apply(command),
                    }
                }
            }
            self.count = self.count.wrapping_add(1);
            self.frame = self.mixer.frame();
        }
        let value = self.frame[self.channel];
        self.channel ^= 1;
        Some(if value.is_finite() { value } else { 0. })
    }
}
impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for ReplaySource {
    type Decoder = super::voice_out::Tapped<Decoder>;
    fn decoder(&self) -> Self::Decoder {
        super::voice_out::Tapped::new(Decoder {
            mixer: Mixer::new(RATE),
            // One decoder owns the queue; a second decoder plays nothing.
            messages: self.0.lock().ok().and_then(|mut m| m.take()),
            frame: [0.; 2],
            channel: 0,
            count: 0,
        })
    }
}

pub(crate) fn install(app: &mut App, root: PathBuf, table: Option<Arc<Table>>) {
    app.add_audio_source::<ReplaySource>().add_systems(Startup, start);
    let messages = install_systems(app, root, table);
    app.insert_resource(Pending(Some(ReplaySource(Mutex::new(Some(messages))))));
}
/// `install` without the device playback.
fn install_systems(app: &mut App, root: PathBuf, table: Option<Arc<Table>>) -> Receiver<Message> {
    let (sender, receiver) = channel();
    app.insert_resource(ReplaySound {
        root: Some(root),
        table,
        sender,
        control: Control::default(),
        groups: (f32::NAN, f32::NAN),
        commands: Vec::new(),
    })
    .add_systems(Update, update.in_set(super::engine_sound::Hear));
    super::engine_sound::order_hearing(app);
    receiver
}

fn start(mut commands: Commands, mut pending: ResMut<Pending>, mut assets: ResMut<Assets<ReplaySource>>) {
    if let Some(source) = pending.0.take() {
        // ONCE: the decoder never ends (F482).
        commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
    }
}

/// The controller's mode and speed for the sounds. A held frame (a flashback's freeze, a fade)
/// is not driven by the player, so it is silent; the opening rewind has its own sounds.
fn input(session: Option<&Session>, crash: Option<f64>) -> Input {
    let mode = match session.and_then(|s| s.opening) {
        Some(Opening::Cover) => Mode::Pause,
        Some(Opening::Rewind(_)) => Mode::Opening,
        None => Mode::Off,
    };
    if mode != Mode::Off {
        return Input { mode, shuttle: 1., crash, time: session.map_or(0., |s| s.player.time) };
    }
    let Some(s) = session.filter(|s| !s.held) else {
        return Input { shuttle: 1., ..default() };
    };
    let p = &s.player;
    let mode = match p.mode {
        player::Mode::Pause => Mode::Pause,
        player::Mode::Scrub => Mode::Scrub,
        player::Mode::Play if p.slow => Mode::Slow,
        player::Mode::Play => Mode::Play,
    };
    Input { mode, shuttle: p.shuttle, time: p.time, crash }
}

fn update(
    mut sound: ResMut<ReplaySound>,
    listening: super::engine_sound::Listening,
    post: Option<Res<super::post_race::PostRace>>,
    time: Res<Time<Real>>,
) {
    let session = listening.replay_session();
    let sound = &mut *sound;
    // Asked for already while the screen fades to black: the rewind on it sounds.
    if session.is_none() && !listening.replay_asked() && sound.control.idle() {
        return;
    }
    if let Some(root) = sound.root.take() {
        let sender = sound.sender.clone();
        std::thread::spawn(move || match Bank::load(&root) {
            Ok(bank) => drop(sender.send(Message::Bank(bank))),
            Err(error) => warn!("Replay sounds unavailable: {error}"),
        });
    }
    if let Some(table) = &sound.table {
        let (modes, camera) = (listening.modes(), listening.camera());
        let level = |group, trim| modes.group_db(table, camera, group, trim);
        let groups = (level(TAPE_GROUP, listening.trim()), level(BED_GROUP, listening.speech_trim()));
        if groups != sound.groups {
            sound.groups = groups;
            let _ = sound.sender.send(Message::Groups(groups.0, groups.1));
        }
    }
    let crash = post.and_then(|p| p.wreck_tick).map(crate::replay::seconds);
    sound.control.step(input(session, crash), time.delta_secs(), &mut sound.commands);
    for command in sound.commands.drain(..) {
        if crate::voice_out::record::active() && !matches!(command, Command::Tape { .. } | Command::Bed(_)) {
            crate::voice_out::record::note_text("replay", &format!("{command:?}"));
        }
        let _ = sound.sender.send(Message::Do(command));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_sound::AudioMode;
    use crate::replay::{Kind, Origin, Replay, frame, stream};
    use grid_tools::{audio_mix, replay_audio::Sample};

    /// Drives a recorded stream (no game data) through the systems of a race: the mix mode and
    /// the commands sent to the voices follow the player's keys.
    #[test]
    fn the_replay_keys_drive_the_mix_and_the_sounds() {
        let mut recorded = stream::Stream::new(stream::Limits::default(), None);
        let mut encoder = frame::Encoder::default();
        for (n, tick) in (0..=1200u64).step_by(6).enumerate() {
            assert!(recorded.push(tick, &encoder.encode(&frame::tests::snapshot(tick), n as u32)));
        }
        let mut replay = Replay::new(recorded, None);
        assert!(replay.start(Kind::Instant, Origin::PauseMenu, true, &crate::camera::Views::fallback()));
        let mut app = App::new();
        app.insert_resource(Time::<Real>::default()).insert_resource(replay);
        crate::engine_sound::install_systems(&mut app, Vec::new(), None);
        // Only the mix and this module's systems: no race runs here.
        let mut schedule = Schedule::default();
        schedule.add_systems((crate::engine_sound::mix_mode, update).chain());
        let messages = install_systems(&mut app, PathBuf::from("no such folder"), None);
        let mut frames = |app: &mut App, n: usize, set: fn(&mut player::Player)| {
            for _ in 0..n {
                app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_micros(16_667));
                let mut replay = app.world_mut().resource_mut::<Replay>();
                let s = replay.session.as_mut().unwrap();
                s.held = false;
                set(&mut s.player);
                let slowed = if s.player.slow { 0.1 } else { 1. };
                if s.player.mode != player::Mode::Pause {
                    s.player.time += f64::from(s.player.shuttle) * slowed / 60.;
                }
                schedule.run(app.world_mut());
            }
            let mode = app.world().resource::<AudioMode>().0.lock().unwrap().mode();
            let sounds: Vec<Sample> = messages
                .try_iter()
                .filter_map(|m| match m {
                    Message::Do(Command::Loop(s) | Command::Shot { sample: s, .. }) => Some(s),
                    _ => None,
                })
                .collect();
            (mode, sounds)
        };
        use player::Mode;
        assert_eq!(frames(&mut app, 5, |_| ()), (audio_mix::NORMAL, vec![]));
        let rewind = frames(&mut app, 5, |p| p.shuttle = -4.33);
        assert_eq!(rewind, (audio_mix::NORMAL, vec![Sample::Rewind, Sample::RewindClick]));
        let pause = frames(&mut app, 5, |p| (p.mode, p.shuttle) = (Mode::Pause, 1.));
        assert_eq!(pause, (audio_mix::PAUSED_REPLAY, vec![]));
        let scrub = frames(&mut app, 5, |p| (p.mode, p.shuttle) = (Mode::Scrub, 1.));
        assert_eq!(scrub, (audio_mix::PAUSED_REPLAY, vec![Sample::FastForward, Sample::FastForwardClick]));
        let slow = frames(&mut app, 5, |p| (p.mode, p.shuttle, p.slow) = (Mode::Play, 1., true));
        assert_eq!(slow, (audio_mix::PAUSED_REPLAY, vec![Sample::Slow]));
        assert_eq!(frames(&mut app, 5, |p| p.slow = false), (audio_mix::NORMAL, vec![]));
        // The final crash in slow motion: its own loops, and the rise towards the wreck.
        let mut post = crate::post_race::PostRace::new(crate::pause_menu::Variant::FreeRace);
        post.wreck_tick = Some(600);
        let wreck = crate::replay::seconds(600);
        app.insert_resource(post);
        let mut replay = app.world_mut().resource_mut::<Replay>();
        let player = &mut replay.session.as_mut().unwrap().player;
        *player = player::Player::crash(player.start, player.end, wreck);
        player.step(player::Input::default(), 0., &[]);
        let show = frames(&mut app, 60 * 7, |_| ());
        let heard = vec![Sample::ShuttleOut, Sample::Slow, Sample::Rise, Sample::Crash, Sample::SlowAfter];
        assert_eq!(show, (audio_mix::NORMAL, heard));
        app.world_mut().remove_resource::<crate::post_race::PostRace>();
        assert_eq!(frames(&mut app, 5, |p| p.shuttle = 1.).1, [Sample::ShuttleIn]);
        // The rewind on the black screen, and the stand at the end before it.
        app.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().opening = Some(Opening::Cover);
        assert_eq!(frames(&mut app, 5, |_| ()), (audio_mix::PAUSED_REPLAY, vec![]));
        app.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().opening = Some(Opening::Rewind(10.));
        assert_eq!(frames(&mut app, 5, |_| ()), (audio_mix::NORMAL, vec![Sample::Rewind, Sample::RewindClick]));
    }
}
