//! Garage ambience (docs/AUDIO_RESEARCH.md §56): the hosted garage plays its
//! level's AutoPlay (`grid_tools::garage_audio`) behind the career and Race Day
//! pages: a stereo bed on the Sense Of Speed group and one-shots around the
//! room on the Ambience group, heard from the garage camera. It ends when the
//! screen fades out. Presentation only.
use crate::{garage_world::GarageCamera, voice_out};
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    ambience_audio::{AMBIENCE, Event, Mixer},
    audio_mix::{self, Table},
    garage_audio::{self, Garage},
    hud_audio::Sound,
};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;
/// Decisions made up at most in one frame after a stall.
const CATCH_UP: f32 = 0.25;

enum Message {
    Start(usize, usize, bool),
    Level(usize, f32, voice_out::Gains),
    Hush,
}

/// The bank is read and decoded beside the opening screen.
#[derive(Resource)]
struct Loading(Mutex<Receiver<Result<Option<Garage>, String>>>);

#[derive(Resource)]
pub(crate) struct GarageSound {
    garage: Garage,
    messages: Sender<Message>,
    /// Levels of the bed's and the one-shots' groups.
    groups: [f32; 2],
    due: f32,
    hushed: bool,
    events: Vec<Event>,
}

#[derive(Resource, Clone, Copy)]
struct Groups([f32; 2]);

#[derive(Asset, TypePath)]
pub(crate) struct GarageSource {
    sounds: Arc<[Sound]>,
    messages: Mutex<Option<Receiver<Message>>>,
}
pub(crate) struct Decoder {
    mixer: Mixer,
    messages: Option<Receiver<Message>>,
    count: usize,
    out: voice_out::Out,
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if !self.out.frame_due() {
            return self.out.sample(|| None);
        }
        if self.count.is_multiple_of(64)
            && let Some(messages) = &self.messages
        {
            while let Ok(message) = messages.try_recv() {
                match message {
                    Message::Start(slot, sound, looped) => self.mixer.start(slot, sound, looped),
                    Message::Level(slot, gain, pan) => self.mixer.level(slot, gain, pan),
                    Message::Hush => self.mixer.hush(),
                }
            }
        }
        self.count = self.count.wrapping_add(1);
        let mixer = &mut self.mixer;
        self.out.sample(|| Some(mixer.sample_frame()))
    }
}
impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.out.channel_count()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for GarageSource {
    type Decoder = Decoder;
    fn decoder(&self) -> Decoder {
        Decoder {
            mixer: voice_out::with_channels(Mixer::new(self.sounds.clone(), RATE), Mixer::set_channels),
            messages: self.messages.lock().ok().and_then(|mut s| s.take()),
            count: 0,
            out: voice_out::Out::spatial("garage"),
        }
    }
}

/// The two groups on a front-end screen (Normal mode, FrontEndCamera).
fn groups(table: &Table, effects: u8) -> [f32; 2] {
    let trim = audio_mix::slider_db(f32::from(effects) / 100.);
    [garage_audio::BED_GROUP, AMBIENCE]
        .map(|group| table.group_db(audio_mix::NORMAL, audio_mix::Camera::FrontEnd, group, trim))
}

/// Nothing without a hosted garage or an audio device.
pub(crate) fn install(app: &mut App, root: &Path, effects: u8) {
    let Some(level) = app.world().get_resource::<GarageCamera>().map(GarageCamera::phase) else { return };
    if crate::frame_pacing::audio_off() || !app.is_plugin_added::<bevy::audio::AudioPlugin>() {
        return;
    }
    let table = match Table::load(root) {
        Ok(table) => table,
        Err(error) => {
            warn!("Audio group mix unavailable; no garage ambience: {error}");
            return;
        }
    };
    let (send, receive) = channel();
    let root = root.to_owned();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |t| t.subsec_nanos());
    std::thread::spawn(move || {
        let _ = send.send(Garage::load(&root, level, seed));
    });
    app.add_audio_source::<GarageSource>()
        .insert_resource(Loading(Mutex::new(receive)))
        .insert_resource(Groups(groups(&table, effects)))
        .add_systems(
            Update,
            (
                start.run_if(resource_exists::<Loading>),
                play.run_if(resource_exists::<GarageSound>).after(crate::garage_world::GarageCameraUpdate),
            ),
        );
}

fn start(
    mut commands: Commands,
    loading: Res<Loading>,
    groups: Res<Groups>,
    mut assets: ResMut<Assets<GarageSource>>,
) {
    use std::sync::mpsc::TryRecvError;
    let received = loading.0.lock().map_or(Err(TryRecvError::Disconnected), |r| r.try_recv());
    let garage = match received {
        Err(TryRecvError::Empty) => return,
        Ok(Ok(Some(garage))) => garage,
        other => {
            commands.remove_resource::<Loading>();
            if let Ok(Err(error)) = other {
                warn!("Garage ambience unavailable: {error}");
            }
            return;
        }
    };
    commands.remove_resource::<Loading>();
    let (sound, source) = voice(garage, groups.0);
    println!("garage_audio event=queued rate={RATE} autoplay={}", sound.garage.name());
    commands.insert_resource(sound);
    // ONCE: the decoder never ends (F482).
    commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
}

fn voice(garage: Garage, groups: [f32; 2]) -> (GarageSound, GarageSource) {
    let (messages, receiver) = channel();
    let source = GarageSource { sounds: garage.sounds(), messages: Mutex::new(Some(receiver)) };
    (GarageSound { garage, messages, groups, due: 0., hushed: false, events: Vec::new() }, source)
}

impl GarageSound {
    /// One drawn frame: the decisions due, then the levels from the camera.
    fn frame(&mut self, delta: f32, rotation: Quat, ear: Vec3) {
        self.due = (self.due + delta).min(CATCH_UP);
        self.events.clear();
        while self.due >= garage_audio::DELTA {
            self.due -= garage_audio::DELTA;
            // Only the last levels count.
            self.events.retain(|e| matches!(e, Event::Start { .. }));
            self.garage.tick(garage_audio::DELTA, &mut self.events);
        }
        self.events.retain(|e| matches!(e, Event::Start { .. }));
        self.garage.levels(&mut self.events);
        for event in self.events.drain(..) {
            let message = match event {
                Event::Start { slot, sound, looped } => Message::Start(slot, sound, looped),
                Event::Stop { .. } => continue,
                Event::Level { slot, db, position, min_distance, max_distance } => {
                    if let Some(side) = garage_audio::BED.iter().position(|s| *s == slot) {
                        let gain = audio_mix::backend_gain(db, self.groups[0], Some(0.));
                        Message::Level(slot, gain, garage_audio::bed_pan(side))
                    } else {
                        let at = Vec3::from_array(position);
                        let distance = audio_mix::distance_db(at.distance(ear), min_distance, max_distance);
                        let gain = audio_mix::backend_gain(db, self.groups[1], distance);
                        Message::Level(slot, gain, crate::stereo::pan_from(rotation, ear, at))
                    }
                }
            };
            let _ = self.messages.send(message);
        }
    }
}

fn play(
    mut sound: ResMut<GarageSound>,
    time: Res<Time>,
    fade: Option<Res<crate::transition::Fade>>,
    film: Option<Res<crate::film::HoldsInput>>,
    camera: Query<&Transform, With<crate::ViewerCamera>>,
) {
    // The original stops the voices as the garage is left (0x4200F0); a film has its own sound.
    if film.is_some() || fade.is_some_and(|f| f.leaving()) {
        if !sound.hushed {
            sound.hushed = true;
            let _ = sound.messages.send(Message::Hush);
        }
        return;
    }
    sound.hushed = false;
    let Ok(camera) = camera.single() else { return };
    let (rotation, ear) = (camera.rotation, camera.translation);
    sound.frame(time.delta_secs(), rotation, ear);
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::ambience_audio::{AutoPlay, Sample};

    fn garage() -> Garage {
        let sample = |name: &str, sound, looped| Sample {
            name: name.into(),
            sound: Some(sound),
            min_speed: 0.,
            max_speed: 0.,
            min_vol: 0.,
            max_vol: -3.,
            probability: 1.,
            min_distance: 50.,
            max_distance: 100.,
            min_spawn: 10.,
            max_spawn: 20.,
            looped,
        };
        // A 500 Hz tone: the output stage removes a constant level.
        let tone = |channels: usize| -> Arc<[f32]> {
            (0..48_000 * channels).map(|i| if i / channels % 96 < 48 { 0.5 } else { -0.5 }).collect()
        };
        let sound = |channels, looped| Sound { pcm: tone(channels), channels, rate: 48_000, looped };
        let play = AutoPlay {
            name: "fe_garage_1".into(),
            bank: "gar_level1".into(),
            density: 1.,
            max_loopers: 0,
            samples: vec![sample("bed", 0, true), sample("clang", 1, false)],
            master: None,
            sounds: vec![sound(2, true), sound(1, false)].into(),
        };
        Garage::new(Arc::new(play), 5)
    }

    /// The whole path the player gets: system, messages and decoder.
    #[test]
    fn the_garage_sounds_until_its_screen_leaves() {
        let (sound, source) = voice(garage(), [-6., -12.]);
        let mut decoder = source.decoder();
        let channels = usize::from(decoder.channels().get());
        let mut app = App::new();
        app.init_resource::<Time>().insert_resource(sound).add_systems(Update, play);
        app.world_mut().spawn((Transform::from_xyz(0., 1., 0.), crate::ViewerCamera));
        let mut step = |app: &mut App| {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f32(1. / 30.));
            app.update();
            let frame: Vec<f32> = (0..RATE as usize / 30 * channels).map(|_| decoder.next().unwrap()).collect();
            (frame.iter().map(|v| v * v).sum::<f32>() / frame.len() as f32).sqrt()
        };
        let mut level = 0.;
        for _ in 0..30 {
            level = step(&mut app);
        }
        assert!(level > 0.05, "{level}");
        assert!(app.world().resource::<GarageSound>().garage.active() > 0);
        let mut fade = crate::transition::Fade::clear();
        fade.leave(crate::transition::Next::Close, crate::transition::Speed::Normal, "test");
        app.insert_resource(fade);
        for _ in 0..10 {
            level = step(&mut app);
        }
        assert!(level < 1e-3, "{level}");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_garage_groups_are_audible_and_follow_the_slider() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let table = Table::load(&root).unwrap();
        let [bed, shots] = groups(&table, 100);
        println!("bed group {bed:.1} dB, one-shots {shots:.1} dB");
        assert!(bed > audio_mix::NOISE_FLOOR && shots > audio_mix::NOISE_FLOOR);
        assert_eq!(groups(&table, 50), [bed - 12., shots - 12.]);
    }
}
