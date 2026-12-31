//! The race HUD's per-route information (recommended speeds, minimap view, world record, team-mate and rival name tags), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The race HUD's route and field data: the minimap brake light's
/// recommended speeds, the minimap view, the world record and the
/// team-mate's and rival's name tags.
pub(crate) fn install_race_info(
    app: &mut App,
    root: &Path,
    route: &Route,
    player_car: &CarModel,
    profile: &settings::Settings,
    driving: &Driving,
    opponent_drivers: &[Option<i32>],
) {
    // The minimap brake light's recommended speeds for the player's
    // AI track class (speed_advice; none on routes without them).
    let advice_class = player_car.vehicle(root).map(|v| v.ai_track).unwrap_or_default();
    let advice = speed_advice::Table::load(root, route.path(), &advice_class).unwrap_or_else(|e| {
        println!("speed_advice version=1 event=error {e}");
        None
    });
    println!(
        "speed_advice version=1 event=table route={} class={advice_class} loaded={}{}",
        route.path(),
        advice.is_some(),
        advice.as_ref().filter(|(_, from)| *from != advice_class).map(|(_, from)| format!(" from={from}")).unwrap_or_default()
    );
    app.insert_resource(speed_advice::SpeedAdvice::new(advice.map(|(table, _)| table)));
    // The minimap camera's per-track values (race_osd::MapView).
    let map_view = race_osd::MapView::load(root, route.path());
    println!(
        "osd_minimap version=1 event=view route={} zoom={} behind={} above={}",
        route.path(),
        map_view.zoom,
        map_view.behind,
        map_view.above
    );
    app.insert_resource(map_view);
    // The line it shows: the route's own points, whichever way a run goes.
    match grid_tools::lap_progress::read_route(root, route) {
        Ok(progress) => {
            app.insert_resource(race_osd::MapLine::from_progress(&progress));
        }
        Err(e) => println!("osd_minimap version=1 event=line_error {e}"),
    }
    // The world record the record pill compares a new best with.
    let world_record = race_hud::WorldRecord::load(root, route.path(), player_car.stem());
    println!(
        "osd_record version=1 event=world_record route={} car={} seconds={:?}",
        route.path(),
        player_car.stem(),
        world_record.0
    );
    app.insert_resource(world_record);
    // The layouts, venues and cars that count for the achievements.
    app.insert_resource(achievements::race::Places::load(root));
    // The team-mate's name tag (name_tag.rs): a race with `[game] teammate` (the career
    // field's team-mate) and that opponent in the field.
    if let Some(k) = profile.teammate.filter(|&k| k > 0)
        && driving.opponents.as_ref().is_some_and(|o| k < o.multi.cars.len())
    {
        let mate = name_tag::TeamMate::load(root, k, opponent_drivers.get(k - 1).copied().flatten());
        println!("osd_tag version=1 event=team_mate car={} flag={:?}", mate.car, mate.flag);
        app.insert_resource(mate);
    }
    // The career rival's name tag: a race with `[game] rival` (written by the career for a
    // race of the player's own event, name_tag.rs `RivalRule`).
    if let Some(rule) = profile.rival
        && driving.opponents.is_some()
    {
        let rival = name_tag::Rival::load(root, rule, opponent_drivers);
        println!("osd_tag version=1 event=rival rule={:?} flags={}", rival.rule, rival.flags.iter().flatten().count());
        app.insert_resource(rival);
    }
    // The team that a driver offer asks to beat (`[game] rival_team`, written by the career).
    if let (Some(team), Some(teams)) = (profile.rival_team, &profile.opponent_teams)
        && driving.opponents.is_some()
    {
        let team = name_tag::TeamToBeat::load(root, team, teams, opponent_drivers);
        println!("osd_tag version=1 event=team_to_beat cars={:?}", team.cars);
        app.insert_resource(team);
    }
}
