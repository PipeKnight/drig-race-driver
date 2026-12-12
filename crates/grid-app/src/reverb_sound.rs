//! Track reverb (FIDELITY_BACKLOG row 142 item 1, docs/AUDIO_RESEARCH.md §39): the zone the
//! player's car last entered picks an effects.bin preset, the cockpit camera forces InCar,
//! and one reverb voice renders the 3D voices' summed send (`voice_out::WET`).
use super::voice_out::{self, Gains, Out};
use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix,
    reverb::{self, Preset, Presets, Reverb, Tracker, Zone},
    speaker_pan::{Layout, MAX_CHANNELS},
};
use std::{
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

/// The reverb voice (an endless asset, as the other mixers).
#[derive(Asset, TypePath)]
pub(crate) struct ReverbSource {
    messages: Mutex<Option<Receiver<Option<Preset>>>>,
}

pub(crate) struct Decoder {
    reverb: Reverb,
    messages: Option<Receiver<Option<Preset>>>,
    out: Out,
    spread: Gains,
    count: u32,
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let Self { reverb, messages, out, spread, count } = self;
        out.sample(|| {
            if *count == 0
                && let Some(messages) = messages
            {
                while let Ok(preset) = messages.try_recv() {
                    reverb.set(preset);
                }
            }
            *count = (*count + 1) % 64;
            let mut wet = [0.];
            voice_out::WET.take(&mut wet);
            let [l, r] = reverb.process(wet[0]);
            let mut frame = [0.; MAX_CHANNELS];
            for (k, value) in frame.iter_mut().enumerate() {
                *value = spread[k] * if k % 2 == 0 { l } else { r };
            }
            Some((frame, 0.))
        })
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        voice_out::WET.stop();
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
        voice_out::sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for ReverbSource {
    type Decoder = Decoder;
    fn decoder(&self) -> Decoder {
        Decoder {
            reverb: Reverb::new(voice_out::RATE),
            messages: self.messages.lock().ok().and_then(|mut m| m.take()),
            out: Out::bed(),
            spread: spread(voice_out::output_layout()),
            count: 0,
        }
    }
}

/// The reverb's left output on the layout's left speakers and its right output on the right
/// ones, each side at equal power; the centre and LFE stay dry [I: the device's own spread of
/// the EAX reverb's output is not in the game]. The channel's parity picks the side (the
/// WAVEFORMATEXTENSIBLE order pairs every left speaker with its right one).
fn spread(layout: Layout) -> Gains {
    let mut gains = [0.; MAX_CHANNELS];
    let side = |a: f32| if a < 0. { Some(0) } else if a > 0. { Some(1) } else { None };
    let mut count = [0usize; 2];
    for a in layout.azimuths().iter().flatten() {
        if let Some(s) = side(*a) {
            count[s] += 1;
        }
    }
    for (k, a) in layout.azimuths().iter().enumerate() {
        if let Some(s) = a.and_then(side) {
            gains[k] = 1. / (count[s] as f32).sqrt();
        }
    }
    gains
}

#[derive(Resource)]
pub(crate) struct ReverbSound {
    zones: Vec<Zone>,
    presets: Presets,
    tracker: Tracker,
    segment: Option<u64>,
    applied: Option<String>,
    messages: Sender<Option<Preset>>,
    filter: audio_mix::CameraFilter,
}
#[derive(Resource)]
struct PendingSource(Option<ReverbSource>);

/// Installs the reverb for the route; a track without reverb boxes still plays DefaultReverb,
/// as the original sets it at every level load.
pub(crate) fn install(app: &mut App, presets: Presets, zones: Vec<Zone>) {
    app.add_audio_source::<ReverbSource>();
    install_systems(app, presets, zones);
}
/// `install` without the device playback (tests).
pub(crate) fn install_systems(app: &mut App, presets: Presets, zones: Vec<Zone>) {
    let (messages, receiver) = channel();
    let tracker = Tracker::new(&zones);
    println!("reverb_audio version=1 event=loaded zones={} presets={}", zones.len(), presets.0.len());
    app.insert_resource(ReverbSound { zones, presets, tracker, segment: None, applied: None, messages, filter: Default::default() })
        .insert_resource(PendingSource(Some(ReverbSource { messages: Mutex::new(Some(receiver)) })))
        .add_systems(Startup, start)
        .add_systems(Update, track.in_set(super::engine_sound::Hear));
    super::engine_sound::order_hearing(app);
}

fn start(mut commands: Commands, mut pending: ResMut<PendingSource>, mut assets: ResMut<Assets<ReverbSource>>) {
    if let Some(source) = pending.0.take() {
        commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
        println!(
            "reverb_audio version=1 event=queued rate={} layout={}",
            voice_out::RATE,
            voice_out::output_layout().name()
        );
    }
}

/// Every frame: the player's car against the boxes (0x9139C0, 0x908A20), then the camera's
/// override (0x43E200). A restart sets DefaultReverb again (the original reloads the level).
fn track(
    mut sound: ResMut<ReverbSound>,
    driving: Res<super::Driving>,
    listening: super::engine_sound::Listening,
    damage: Option<Res<super::damage_parts::DamageParts>>,
) {
    let sound = &mut *sound;
    if sound.segment != Some(driving.segment) {
        sound.segment = Some(driving.segment);
        sound.tracker.reset();
    }
    let pose = match listening.replayed() {
        Some((cars, _)) => cars.first().map(|c| c.pose.to_mat4()),
        None => driving.shown_pose(0),
    }
    .unwrap_or_else(|| Mat4::from_cols_array(&driving.runtime.pose()));
    let zone = sound.tracker.update(&sound.zones, pose.w_axis.truncate().to_array());
    let name = reverb::effective(zone, listening.camera());
    // 0x43E200: the camera filter groups follow the cockpit view, the smashed windows and the
    // zone, every frame.
    let in_car = sound.presets.get(reverb::IN_CAR).map_or(0., |p| p.treble_db);
    let window = audio_mix::window_factor(damage.map_or([false; 6], |d| d.smashed_windows(0)));
    let zone_treble = sound.presets.get(zone).map(|p| p.treble_db);
    sound.filter.update(listening.camera() == audio_mix::Camera::Internal, in_car, window, zone_treble);
    for group in [voice_out::FilterGroup::Main, voice_out::FilterGroup::InCar] {
        voice_out::set_group_gain_hf(group, sound.filter.gain_hf(group));
    }
    if sound.applied.as_deref() == Some(name) {
        return;
    }
    let preset = sound.presets.get(name).copied();
    println!("reverb_audio version=1 event=preset name={name} found={}", preset.is_some());
    let _ = sound.messages.send(preset);
    sound.applied = Some(name.to_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reverb_spreads_each_side_at_equal_power() {
        assert_eq!(spread(Layout::Stereo)[..2], [1., 1.]);
        let quad = spread(Layout::Quad);
        assert!((quad[0] - quad[2]).abs() < 1e-6 && (quad[0] * quad[0] * 2. - 1.).abs() < 1e-5);
        let s51 = spread(Layout::Surround51);
        assert_eq!((s51[2], s51[3]), (0., 0.));
        assert!((s51[0] * s51[0] + s51[4] * s51[4] - 1.).abs() < 1e-5);
        let s71 = spread(Layout::Surround71);
        let left: f32 = [0, 4, 6].iter().map(|&k| s71[k] * s71[k]).sum();
        assert!((left - 1.).abs() < 1e-5 && s71[1] > 0. && s71[7] > 0.);
    }
}
