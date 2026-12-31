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
        // The EngineBay, Cockpit and GearBox offsets of each model, for the
        // damage sounds.
        let emitters: Vec<[[f32; 3]; 3]> = banks
            .iter()
            .map(|b| b.as_ref().map_or(collision_sound::OFFSETS, |b| [b.emitters[0], b.cockpit, b.gearbox]))
            .collect();
        app.insert_resource(exhaust_flame::Engines::of(&banks));
        engine_sound::install(app, banks, mix.clone());
        match grid_tools::collision_audio::Bank::load(root) {
            Ok(mut bank) => {
                if let Some(bank) = std::sync::Arc::get_mut(&mut bank) {
                    own_sounds::add(bank);
                }
                let steel = field.models.iter().map(|m| grid_tools::extra_damage_audio::steel_of(root, m)).collect();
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
                collision_sound::install(app, bank, mix.clone(), heights, emitters, field.car_model.clone(), steel);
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
        // The race's and the replay's music; without the group mix there is none.
        if let Some(mix) = &mix {
            music_sound::install(app, root, mix.clone(), profile.sound_race_music.unwrap_or_default(), profile.race_song);
        }
        match grid_tools::hud_audio::Bank::load(root) {
            Ok(bank) => hud_sound::install(app, bank, mix.clone()),
            Err(error) => warn!("HUD audio unavailable; driving continues: {error}"),
        }
        // The replay's tape sounds, paused bed and crash boom (docs/REPLAY.md §2.7).
        replay_sound::install(app, root.to_path_buf(), mix.clone());
        // Speech needs a race of the shared world (its standings) or a drift event's scorer.
        let discipline = profile.discipline.as_deref();
        let drift = discipline.is_some_and(|d| d.starts_with("drift_"));
        let (japan, downhill) = if drift {
            grid_tools::read_database(root).ok().and_then(|db| grid_tools::speech::drift_track(&db, route.path())).unwrap_or_default()
        } else {
            (false, false)
        };
        let voice = speech_sound::Voice::of(profile, root);
        if (driving.opponents.is_some() || drift)
            && let Err(error) = speech_sound::install(
                app,
                root.to_path_buf(),
                mix.clone(),
                player_slot,
                speech_identities(root, opponent_drivers, profile.teammate),
                voice.clone(),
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
        // A driver offer with an introduction of its own (0x59E302, 0x5A23F9). One of the names
        // is not in the bank (docs/EXTRA_SPEECH.md): silent in the original too.
        let intro = world.get_resource::<race_start::Presentation>().is_some_and(race_start::Presentation::has_intro);
        let offer = profile.career_speech.as_ref().map(|race| race.offer_intro.as_str()).filter(|name| !name.is_empty());
        let cue = offer.filter(|_| intro && !rival_team).or(cue);
        if let Some(cue) = cue
            && let Err(error) = speech_sound::install_intro(app, root, voice.language, mix.clone(), cue, series_seed(profile.series_seed))
        {
            warn!("Intro speech unavailable; starting without it: {error}");
        }
        match grid_tools::tyre_audio::Bank::load(root) {
            Ok(bank) => tyre_sound::install(app, bank, mix),
            Err(error) => warn!("Tyre audio unavailable; driving continues: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone has only the files of the import list, so the races it offers
    /// may load no other sound file. v0.1.4 went out without the track props'
    /// bank on the list and was silent in every collision; the race that
    /// checked the list had run with the sound off.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_phones_races_load_only_sounds_on_its_import_list() {
        let list = include_str!("../../../android/app/src/main/assets/grid-import/import.txt");
        let listed: std::collections::HashSet<String> =
            list.lines().filter_map(|line| line.split('\t').nth(2)).map(str::to_ascii_lowercase).collect();
        let work = move || {
            let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
            for (route, car) in [("tracks/europe/donington/route_0", "lac"), ("tracks/usa/washington/route_0", "vip")] {
                // The speech needs a field of opponents or a drift event.
                for discipline in [None, Some("drift_battle".to_owned())] {
                    let mut app = App::new();
                    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), bevy::audio::AudioPlugin::default()));
                    let field = Field { models: vec![CarModel::new(car).unwrap()], car_model: vec![0] };
                    let driving = Driving {
                        shown: default(),
                        runtime: grid_tools::source_vehicle::Runtime::lacetti(&root, "slot_00", 200_679).unwrap(),
                        geometry: None,
                        paused: false,
                        failure: None,
                        notices: Vec::new(),
                        scripted_ticks: None,
                        scripted: default(),
                        handbrake_from: None,
                        last_controls: None,
                        segment: 0,
                        started: std::time::Instant::now(),
                        opponents: None,
                        auto_reset: default(),
                        reset_line: None,
                        reset_tracker: None,
                    };
                    let profile = settings::Settings { discipline, ..default() };
                    let (_, asked) = grid_formats::game_fs::recorded(|| {
                        install_race_audio(&mut app, &root, &Route::new(route).unwrap(), &field, &driving, &profile, &[], 0);
                    });
                    assert!(app.world().contains_resource::<collision_sound::PropSounds>(), "no collision sounds: {route}");
                    let mut files: Vec<_> = asked.iter().filter(|p| grid_formats::game_fs::is_file(p)).collect();
                    files.sort();
                    files.dedup();
                    let names = files.iter().filter_map(|p| p.strip_prefix(&root).ok()).map(|p| p.to_string_lossy().replace('\\', "/"));
                    // The race only looks whether these two are there; a phone has no music.
                    let signs = grid_tools::music::signs();
                    let names = names.filter(|n| !signs.iter().any(|s| s.eq_ignore_ascii_case(n)));
                    let (known, missing): (Vec<_>, Vec<_>) = names.partition(|n| listed.contains(&n.to_ascii_lowercase()));
                    assert!(known.len() > 15, "{known:?}");
                    assert!(missing.is_empty(), "not on the import list (tools/push_android_data.ps1): {missing:?}");
                }
            }
        };
        std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap();
    }
}
