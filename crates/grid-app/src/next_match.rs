//! The next match of a career Drift GP knockout, in the race that is loaded.
//!
//! The original starts it on the same track without a loading screen: from the
//! tree page flow.bin goes through black and the save to `next_race` and
//! `restart_leg`, and from there to the same pre-race states as any race, with
//! the intro of the new pair [D] (docs/CAREER_RESEARCH.md section 17). Here the
//! cars of the later rivals were loaded with the first match
//! ([`drift_stage::Later`]); a touge loads its next match like any race, in the
//! original too.
use std::{error::Error, path::PathBuf};

use bevy::prelude::*;
use grid_tools::car::Car;

use crate::{
    Driving,
    career_screen::{self, RaceDistance, ResultPath, TopSpeed},
    pause_menu::Labels,
    post_race::{self, DriverRoster, PostRace, ResultsCamera, drift_scene},
    race_start::{self, drift_stage},
    settings::{self, Settings},
    speech_sound, time_trial,
    transition::{Fade, Speed},
};

/// What the race was started with and the next match needs again.
#[derive(Resource, Clone)]
pub(crate) struct Kept {
    pub(crate) root: PathBuf,
    /// The race's arguments: they name the settings and the career's profile.
    pub(crate) args: Vec<String>,
    pub(crate) result: PathBuf,
    pub(crate) player_livery: String,
    pub(crate) characteristics: Option<PathBuf>,
    pub(crate) specials: grid_tools::ai_teams::Specials,
}

/// The stage of the rival `profile` names, if it is the next one that stands by.
fn take_stage(world: &mut World, profile: &Settings, driver: Option<i32>) -> Option<drift_stage::Stage> {
    let car = Car::new(profile.drift_rival_car.as_deref()?).ok()?;
    let livery = drift_stage::livery_name(&car, profile.drift_rival_livery.unwrap_or(0));
    let mut later = world.get_resource_mut::<drift_stage::Later>()?;
    let next = later.0.first()?;
    (next.rival_livery == livery && next.rival_driver == driver).then(|| later.0.remove(0))
}

/// Takes the match just won into the career and starts the next one, behind
/// black. On an error nothing has changed for the career, and the race can
/// leave as usual: its host loads the next match.
pub(crate) fn begin(world: &mut World) -> Result<(), Box<dyn Error>> {
    let began = std::time::Instant::now();
    let kept = world.resource::<Kept>().clone();
    let root = &kept.root;
    let dir = kept.result.parent().ok_or("a career without a folder")?;
    let nationality = settings::read(&kept.args)?.nationality;
    let round = career_screen::next_round(dir, root, world.resource::<Labels>(), nationality.as_deref())?;
    let profile = settings::read(&kept.args)?;
    let drivers: Vec<Option<i32>> =
        profile.opponent_drivers.iter().flatten().map(|&driver| (driver > 0).then_some(driver)).collect();
    let skills = grid_tools::ai_skills::Field::load(root, &drivers, kept.characteristics.as_deref())?.with_specials(&kept.specials);
    let performances: Vec<f32> = (1..=drivers.len()).map(|car| skills.value(car, "virtual_performance")).collect();
    let stage = take_stage(world, &profile, drivers.last().copied().flatten()).ok_or("the next rival is not loaded")?;
    let entrants = post_race::ResultEntrants {
        drivers: &drivers,
        liveries: std::slice::from_ref(&kept.player_livery),
        race_day_player_team: false,
    };
    let roster = DriverRoster::with_staged_rival(root, &profile, world.resource::<Labels>(), entrants, Some(&stage));

    world.resource_scope(|world, mut driving: Mut<Driving>| {
        let driving = &mut *driving;
        let route = driving.runtime.route().clone();
        let segment = driving.segment + 1;
        let grid = race_start::Grid {
            route: &route,
            track: driving.runtime.track(),
            cars: 2,
            player_slot: 0,
            introduces: None,
            intro: race_start::Intro::DriftGp(&stage.markers),
        };
        race_start::begin_again(world, root, grid, segment)?;
        round.commit()?;

        // The car starts as the career has it now, with the last match's wear.
        if let Some(dirt) = profile.career_dirt.filter(|_| world.resource::<RaceDistance>().carries_wear()) {
            driving.runtime.set_start_dirt(dirt);
        }
        driving.runtime.reset();
        if let (Some(snapshot), Some(geometry)) = (&profile.career_damage, &mut driving.geometry)
            && driving.runtime.deformation_enabled
            && let Err(error) = driving.runtime.apply_deformation_snapshot(snapshot, geometry)
        {
            warn!("The car's carried damage is unavailable: {error}");
        }
        let mut trial = world.get_resource_mut::<time_trial::Trial>();
        crate::restart(driving, trial.as_deref_mut());
        if let Some(mut pilot) = world.get_resource_mut::<crate::drive_tick::SoloPilot>() {
            pilot.reset();
        }

        world.insert_resource(ResultPath::new(kept.result.clone(), profile.career_rules));
        world.insert_resource(TopSpeed::default());
        world.resource_mut::<RaceDistance>().begin_again();
        world.resource_mut::<PostRace>().next_match(segment, profile.career_results_more_races.unwrap_or(false));
        if let Some(mut event) = world.get_resource_mut::<crate::drift_event::DriftEvent>() {
            event.meet(profile.opponent_names.clone().unwrap_or_default(), &performances);
        }
        match ResultsCamera::behind_the_tree(root, &route, driving.runtime.track(), &stage.markers) {
            Ok(camera) => world.insert_resource(crate::career_tree::Backdrop(camera)),
            Err(error) => warn!("The camera behind the tree page is unavailable: {error}"),
        }
        let rival = stage.rival_driver;
        world.insert_resource(stage);
        world.insert_resource(roster);
        if let Err(error) = race_start::letter(world, root, &route, &profile, driving, Some(&kept.result)) {
            warn!("Race intro lettering unavailable: {error}");
        }
        if let Err(error) = drift_scene::stage(world, root, &route, driving, &profile, drift_scene::Kind::DriftGp) {
            warn!("Staged results scene unavailable: {error}");
        }
        sounds(world, &kept, &profile, &drivers, rival);
        log_line!(
            "career_next_match version=1 event=started segment={segment} rival={rival:?} names={:?} ms={}",
            profile.opponent_names,
            began.elapsed().as_millis()
        );
        Ok::<_, Box<dyn Error>>(())
    })?;
    let mut fade = world.resource_mut::<Fade>();
    fade.stay();
    fade.fade_to_clear(Speed::Normal, "next_match");
    Ok(())
}

/// The race engineer, the intro's voice and the music for the new pair.
fn sounds(world: &mut World, kept: &Kept, profile: &Settings, drivers: &[Option<i32>], rival: Option<i32>) {
    // What the guide still says to the tree page ends with it.
    if let Some(mut guide) = world.get_resource_mut::<crate::guide_voice::GuideVoice>() {
        guide.silence();
    }
    if let Some(mut speech) = world.get_resource_mut::<speech_sound::SpeechSound>() {
        let career = profile.career_speech.clone().map(|mut race| {
            race.points = profile.points.clone().unwrap_or_default();
            race
        });
        speech.next_race(crate::speech_identities(&kept.root, drivers, profile.teammate), career);
    }
    let cue = world.get_resource::<race_start::Presentation>().and_then(|presentation| presentation.intro_cue(rival));
    if let (Some(mut voice), Some(cue)) = (world.get_resource_mut::<speech_sound::IntroVoice>(), cue) {
        let language = speech_sound::Voice::of(profile, &kept.root).language;
        if let Err(error) = voice.prepare(&kept.root, language, cue, crate::series_seed(profile.series_seed)) {
            warn!("Intro speech unavailable; starting without it: {error}");
        }
    }
    if let Some(mut music) = world.get_resource_mut::<crate::music_sound::RaceMusic>() {
        music.next_race(profile.race_song);
    }
}
