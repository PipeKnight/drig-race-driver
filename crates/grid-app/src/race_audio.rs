//! The race's sound (speaker layout, engines, collisions, ambience, crowds, reverb, HUD, speech, tyres), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The race's sound when the app has an audio plugin: the speaker layout,
/// the original group mix and every voice family. A family whose data
/// fails to load stays silent and the race continues.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_race_audio(
    app: &mut App,
    root: &Path,
    route: &Route,
    field: &Field,
    driving: &Driving,
    profile: &settings::Settings,
    opponent_drivers: &[Option<i32>],
    player_slot: usize,
) {
    if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
        // The speaker layout the 3D voices pan to, before the first voice starts
        // (`[sound] speakers`, default `auto`, HRTF off; docs/AUDIO_RESEARCH.md §40).
        voice_out::set_output(profile.sound_speakers.as_deref(), profile.sound_hrtf);
        println!(
            "audio_output version=1 layout={} speakers={}",
            voice_out::layout().name(),
            voice_out::Speakers::applied().key()
        );
        voice_out::install(app);
        // The original group mix (docs/AUDIO_RESEARCH.md); without it the
        // mixers keep the Normal/Chase levels.
        let mix = match grid_tools::audio_mix::Table::load(root) {
            Ok(table) => Some(std::sync::Arc::new(table)),
            Err(error) => {
                warn!("Audio group mix unavailable; Chase levels used: {error}");
                None
            }
        };
        // A model whose bank fails to load is silent; the other cars
        // keep their engines.
        let banks = engine_sound::load_banks(root, &field.models);
        // The EngineBay and Cockpit offsets of each model, for the
        // player's damage sounds.
        let emitters: Vec<[[f32; 3]; 2]> =
            banks.iter().map(|b| b.as_ref().map_or([[0., 0., 2.], [0., 0.5, 0.]], |b| [b.emitters[0], b.cockpit])).collect();
        app.insert_resource(exhaust_flame::Engines::of(&banks));
        engine_sound::install(app, banks, mix.clone());
        match grid_tools::collision_audio::Bank::load(root) {
            Ok(bank) => {
                let heights: Vec<_> = field
                    .models
                    .iter()
                    .map(|m| {
                        grid_tools::collision_audio::Heights::of(root, m).unwrap_or(grid_tools::collision_audio::Heights {
                            bottom: 0.,
                            roof: 1.,
                        })
                    })
                    .collect();
                collision_sound::install(app, bank, mix.clone(), heights, emitters, field.car_model.clone());
                match grid_tools::prop_audio::Table::load(root) {
                    Ok(props) => {
                        app.insert_resource(collision_sound::PropSounds(props));
                    }
                    Err(error) => warn!("Track prop sounds unavailable: {error}"),
                }
            }
            Err(error) => warn!("Collision audio unavailable; driving continues: {error}"),
        }
        // The track model's location ambience (AUDIO_RESEARCH §30); a
        // location without an AutoPlay is silent, as in the original.
        match grid_tools::ambience_audio::location(root, route)
            .map_err(|e| e.to_string())
            .and_then(|name| name.map_or(Ok(None), |n| grid_tools::ambience_audio::AutoPlay::load(root, &n)))
        {
            Ok(Some(play)) => ambience_sound::install(app, play, mix.clone()),
            Ok(None) => println!("ambience_audio version=1 event=none route={}", route.path()),
            Err(error) => warn!("Ambience audio unavailable; driving continues: {error}"),
        }
        // The crowds on the route's crowd cells (AUDIO_RESEARCH §31).
        match (grid_tools::crowd_audio::Bank::load(root), grid_tools::crowd_audio::Cells::load(root, route)) {
            (Ok(bank), Ok(cells)) => crowd_sound::install(app, bank, cells, mix.clone()),
            (Err(error), _) => warn!("Crowd audio unavailable; driving continues: {error}"),
            (_, Err(error)) => println!("crowd_audio version=1 event=none route={} reason={error}", route.path()),
        }
        // The track's reverb boxes and the software reverb every 3D voice sends to
        // (AUDIO_RESEARCH §39); a track without boxes plays DefaultReverb.
        match grid_tools::reverb::Presets::load(root) {
            Ok(presets) => {
                let path = route.path().to_string();
                let folder = path.rsplit_once('/').map_or(path.as_str(), |(folder, _)| folder);
                let zones = grid_tools::reverb::zones(root, folder).unwrap_or_else(|error| {
                    warn!("Reverb zones unavailable; DefaultReverb only: {error}");
                    Vec::new()
                });
                reverb_sound::install(app, presets, zones);
            }
            Err(error) => warn!("Reverb unavailable; driving continues dry: {error}"),
        }
        match grid_tools::hud_audio::Bank::load(root) {
            Ok(bank) => hud_sound::install(app, bank, mix.clone()),
            Err(error) => warn!("HUD audio unavailable; driving continues: {error}"),
        }
        // Speech needs a race of the shared world (its standings) or a drift event's scorer.
        let discipline = profile.discipline.as_deref();
        let drift = discipline.is_some_and(|d| d.starts_with("drift_"));
        let (japan, downhill) = if drift {
            grid_tools::read_database(root).ok().and_then(|db| grid_tools::speech::drift_track(&db, route.path())).unwrap_or_default()
        } else {
            (false, false)
        };
        if (driving.opponents.is_some() || drift)
            && let Err(error) = speech_sound::install(
                app,
                root.to_path_buf(),
                mix.clone(),
                player_slot,
                speech_identities(root, opponent_drivers, profile.teammate),
                speech_sound::audio_name(profile),
                profile.career_speech.clone().map(|mut c| {
                    c.points = profile.points.clone().unwrap_or_default();
                    c
                }),
                // Model 0 is the player's (`Field`).
                field.models.first().is_some_and(|car| {
                    grid_tools::speech::open_cockpit(root, car).unwrap_or_else(|error| {
                        warn!("Open cockpit flag unavailable; closed assumed: {error}");
                        false
                    })
                }),
                speech_sound::Track { midnight_touge: discipline == Some("midnight_touge"), japan, downhill },
            )
        {
            warn!("Speech unavailable; driving continues: {error}");
        }
        let world = app.world();
        let displayed_driver = world.get_resource::<race_start::drift_stage::Stage>()
            .and_then(|stage| stage.rival_driver);
        let cue = world.get_resource::<race_start::Presentation>()
            .and_then(|presentation| presentation.intro_cue(displayed_driver));
        // A career head-to-head names the rival team in every kind of intro
        // (0x59E021 in the grid intro, 0x5A24AE before the drift cues).
        let rival_team = profile.career_speech.as_ref().is_some_and(|race| race.head_to_head);
        let cue = if rival_team { Some("Ravenwest_H2H") } else { cue };
        if let Some(cue) = cue
            && let Err(error) = speech_sound::install_intro(app, root, mix.clone(), cue, series_seed(profile.series_seed))
        {
            warn!("Intro speech unavailable; starting without it: {error}");
        }
        match grid_tools::tyre_audio::Bank::load(root) {
            Ok(bank) => tyre_sound::install(app, bank, mix),
            Err(error) => warn!("Tyre audio unavailable; driving continues: {error}"),
        }
    }
}
