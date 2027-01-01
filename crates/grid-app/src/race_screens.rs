//! The player's side of a race (controls, force feedback, pause menu, front end, HUD and post-race screens), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The player's controls and screens of a driven race: force feedback,
/// input and touch controls, the pause menu, the loading fade, the Race
/// Options front end, the HUD and the post-race results.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_player_screens(
    app: &mut App,
    actions: input::Actions,
    root: &Path,
    route: &Route,
    #[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(unused_variables, reason = "force feedback only"))]
    field: &Field,
    driving: &mut Driving,
    profile: &settings::Settings,
    input_settings: &input::Settings,
    drive_touch: Option<touch_controls::Setup>,
    entrants: post_race::ResultEntrants<'_>,
    trial_laps: Option<u32>,
    career_result: &Option<PathBuf>,
    #[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(unused_variables, reason = "force feedback only"))]
    interactive: bool,
    windowed: bool,
    from_menu: bool,
    standard_grid: bool,
    touge: Option<touge_event::Format>,
    player_slot: usize,
) {
    #[cfg(any(windows, target_os = "android", target_os = "macos"))]
    if interactive || !cfg!(target_os = "macos") {
        let status = ffb::install(app, root, input_settings, actions.wheel(), field.models[0].stem());
        println!("drive_force_feedback {status}");
    }
    // The original separates Career, Race Day and Test Drive pause menus.
    let mut menu = pause_menu::PauseMenu::new(
        if trial_laps.is_some() && !profile.career_rules.is_some_and(|rules| rules.test_drive()) {
            pause_menu::Variant::FreeRace
        } else {
            pause_menu::Variant::TestDrive
        },
        input_settings.device == input::Device::Wheel,
        driving.reset_tracker.is_some(),
        pause_menu::initial_options(profile, Some(&actions)),
    );
    menu.career = career_result.is_some();
    let rules = profile.career_rules.unwrap_or_default();
    menu.pro_mode = menu.career && rules.pro_mode();
    menu.sponsors = career_result
        .as_deref()
        .filter(|_| !rules.first_race())
        .and_then(std::path::Path::parent)
        .and_then(|dir| career_screen::pause_sponsors(dir, root));
    // The original autosaves its profile when a settings screen is
    // left (docs/PAUSE_MENU.md).
    menu.save_to = Some(settings::data_dir().join("settings.ini"));
    let variant = menu.variant;
    input::install(app, actions);
    #[cfg(target_os = "android")]
    android_pad::install(app);
    if let Some(setup) = drive_touch {
        // device=auto: a connected pad hides the touch zones and their steering.
        touch_controls::install(
            app,
            setup,
            input_settings.device == input::Device::Auto,
        );
    }
    let labels = pause_menu::Labels::load(root);
    let staged = app.world().get_resource::<race_start::drift_stage::Stage>();
    let roster = if staged.is_some() {
        post_race::DriverRoster::with_staged_rival(root, profile, &labels, entrants, staged)
    } else {
        post_race::DriverRoster::load(root, profile, &labels, entrants)
    };
    // The race HUD names the drivers the event's roster put on the
    // grid; a profile alias keeps its place (docs/SERIES.md "Grid fill").
    if let Some(opponents) = driving.opponents.as_mut() {
        for (car, name) in opponents.names.iter_mut().enumerate() {
            if let Some(roster_name) = roster.name(car) {
                *name = roster_name.to_owned();
            }
        }
    }
    app.insert_resource(roster);
    // The original's overlay fade and loading screen
    // (docs/SCREEN_FLOW.md): black with "Loading" until the
    // pipelines are warm, then the race fades in.
    if windowed {
        transition::install(app, labels.get("loading"), transition::Start::Race);
    }
    front_font::install(app, root);
    button_art::install(app, root);
    pause_menu::install(app, menu, labels);
    if let Err(error) = race_start::install_letters(app, root, route, profile, driving, career_result.as_deref()) {
        warn!("Race intro lettering unavailable for {}: {error}", route.path());
    }
    perf_test::install(app);
    adpf::install(app);
    // Android: the mobile preset (lower render resolution).
    mobile::install(app);
    // Phone CPU placement experiments and per-thread scheduler counters
    // (cpu_place.rs, docs/ANDROID_CPU.md); off by default.
    cpu_place::install(app);
    // Phone thermal headroom in frame_stats and the optional thermal
    // governor (thermal.rs, GRID_THERMAL_GOV); the governor is off by default.
    thermal::install(app);
    // The Race Options front end with Driver Aids before the race
    // (docs/DRIVER_AIDS.md); not for scripted runs.
    if profile.front_end != Some(false)
        && driving.scripted_ticks.is_none()
        && !settings::diagnostics().autopilot
    {
        driving.paused = true;
        front_end::install(
            app,
            driving.runtime.assists,
            front_end::Video::from_settings(profile),
            from_menu && career_result.is_none(),
        );
        input_options::install(app, root, input_settings, drive_touch.is_some());
    }
    // The original HUD and post-race screens (docs/RACE_HUD.md): the
    // OSD scene from the install when it loads, else plain panels.
    if let Err(error) = osd_scene::install(app, root) {
        warn!("Original OSD unavailable, plain HUD panels used: {error}");
    }
    race_hud::install(app, touge);
    // Frame-rate counter ([osd] fps; on by default on Android, F9 on the desktop).
    fps_counter::install(
        app,
        profile.osd_fps.unwrap_or(cfg!(target_os = "android")),
    );
    let race_day = from_menu && career_result.is_none();
    // A settings file's Pro Touge has the same boards; a scripted run has
    // nobody to press Continue between the legs (touge_event::tick).
    let own_touge = !from_menu && career_result.is_none() && driving.scripted_ticks.is_none();
    let race_day_touge = (race_day || own_touge) && touge == Some(touge_event::Format::Pro);
    let midnight = touge == Some(touge_event::Format::Midnight);
    let own_midnight = midnight && (race_day || career_result.is_some());
    let race_day_drift = race_day
        && matches!(profile.discipline.as_deref(), Some("drift_battle" | "drift_freestyle" | "drift_grand_prix"));
    let race_day_derby = race_day && profile.discipline.as_deref() == Some("demolition_derby");
    let race_day_endurance = race_day && standard_grid
        && profile.series.as_deref().is_some_and(grid_tools::series::is_le_mans_24);
    let career_touge = profile
        .career_results_more_races
        .filter(|_| career_result.is_some() && touge == Some(touge_event::Format::Pro));
    let touge_legs = race_day_touge || career_touge.is_some();
    let results_mode = if driving.opponents.as_ref().is_some_and(|o| o.online.is_some()) {
        post_race::ResultsMode::Online
    } else if race_day_touge {
        post_race::ResultsMode::RaceDayTouge
    } else if let Some(has_next_race) = career_touge {
        post_race::ResultsMode::CareerTouge { has_next_race }
    } else if race_day_drift {
        post_race::ResultsMode::RaceDayDrift
    } else if race_day_derby || race_day_endurance || (race_day && midnight) {
        post_race::ResultsMode::RaceDayField
    } else if let Some(has_next_race) = profile.career_results_more_races.filter(|_| career_result.is_some()) {
        let pro_mode = rules.pro_mode();
        let drift = profile.discipline.as_deref().is_some_and(|d| d.starts_with("drift_"));
        if drift {
            post_race::ResultsMode::CareerDrift { has_next_race, pro_mode }
        } else if standard_grid && profile.series.is_none() && profile.time_limit.is_none() {
            post_race::ResultsMode::Career { has_next_race, pro_mode }
        } else {
            post_race::ResultsMode::CareerField { has_next_race, pro_mode }
        }
    } else if standard_grid && profile.time_limit.is_none() {
        if career_result.is_none() && from_menu && profile.race_day_circuit_results {
            post_race::ResultsMode::RaceDay
        } else {
            post_race::ResultsMode::Other
        }
    } else {
        post_race::ResultsMode::Other
    };
    let race_day_freestyle = race_day_drift && profile.discipline.as_deref() == Some("drift_freestyle");
    let field_presentation = standard_grid || race_day_derby || (race_day && midnight);
    post_race::install(app, variant, field_presentation || touge_legs || race_day_freestyle, results_mode);
    let mut post = app.world_mut().resource_mut::<post_race::PostRace>();
    post.midnight = own_midnight;
    post.drift_gp = (race_day || career_result.is_some()) && profile.discipline.as_deref() == Some("drift_grand_prix");
    post.player_name = profile.player_name.clone();
    post.wreck_rules = (rules.pro_mode(), rules.first_race());
    if field_presentation {
        match post_race::ResultsCamera::load(
            root, route, driving.runtime.track(), &format!("slot_{player_slot:02}"),
        ) {
            Ok(camera) => { app.insert_resource(camera); }
            Err(error) => warn!("Results camera unavailable for {}: {error}", route.path()),
        }
    }
    // The staged pair is the event's own intro (main.rs). A Midnight Touge
    // links to the head-to-head's scene (`c_post_post_touge_stats_decision` [D]).
    let head_to_head = (own_midnight
        || career_result.is_some()
            && touge.is_none()
            && profile.career_speech.as_ref().is_some_and(|race| race.head_to_head))
        && app.world().contains_resource::<crate::race_start::drift_stage::LoadedPair>();
    let scene = if touge_legs {
        post_race::drift_scene::Kind::Touge
    } else if head_to_head {
        post_race::drift_scene::Kind::HeadToHead
    } else {
        post_race::drift_scene::Kind::DriftGp
    };
    if let Err(error) = post_race::drift_scene::install(app, root, route, driving, profile, scene) {
        warn!("Staged results scene unavailable for {}: {error}", route.path());
    }
    if let Some(result) = career_result {
        crate::career_tree::install(app, root, route, driving, profile, result);
    }
    match post_race::StatsCamera::load(root) {
        Ok(camera) => { app.insert_resource(camera); }
        Err(error) => warn!("stats cameras unavailable: {error}"),
    }
    results_art::install(app, root);
}
