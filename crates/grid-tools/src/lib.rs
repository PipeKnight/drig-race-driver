//! Resource-to-behavior adapters shared by local diagnostics.
pub mod ambience_audio;
pub mod audio_bus;
pub mod audio_mix;
pub mod audio_pacing;
pub mod binaural;
pub mod ai_difficulty;
pub mod ai_driver;
pub mod ai_pacing;
pub mod ai_skills;
pub mod ai_teams;
pub mod body_deformation;
pub mod car;
pub mod car_slabs;
pub mod collision_audio;
pub mod prop_audio;
pub mod contact_effects;
pub mod crowd_audio;
pub mod crowd_flags;
pub mod crowd_selection;
pub mod damage_audio;
pub mod extra_content;
pub mod extra_damage_audio;
pub mod damage_smoke;
pub mod career;
pub mod body_geometry;
pub mod body_impact_parameters;
pub mod body_impacts;
pub mod contact_diagnostic;
pub mod contact_share;
pub mod contact_surfaces;
pub mod cqtc_geometry;
pub mod deformation_parameters;
pub mod drift;
pub mod dynamic_props;
pub mod engine_audio;
pub mod environment;
pub mod engine_audio_continuous;
pub mod engine_audio_control;
pub mod engine_audio_gain;
pub mod engine_audio_publication;
pub mod engine_audio_restart;
pub mod engine_audio_schedule;
pub mod engine_audio_load;
pub mod engine_audio_shift;
pub mod engine_audio_whine;
pub mod mech_audio;
pub mod music;
pub mod garage_audio;
pub mod heat;
pub mod hud_audio;
pub mod entity_geometry;
pub mod exhaust_flame;
pub mod flashback;
pub mod impact_diagnostic;
pub mod install;
pub mod lap_progress;
pub mod parallel;
pub mod perf;
pub mod loose_hinge;
pub mod loose_panel;
pub mod loose_parts;
pub mod loose_wheel;
pub mod net_line;
pub mod net_link;
pub mod net_lobby;
pub mod net_message;
pub mod net_session;
pub mod private_parameters;
pub mod pursuit_driver;
pub mod race;
pub mod race_flags;
pub mod remote_car;
pub mod replay_audio;
pub mod reset_line_crossing;
pub mod reverb;
pub mod route;
pub mod series;
pub mod source_deformation;
pub mod source_physical;
pub mod soak;
pub mod soak_perf;
pub mod source_vehicle;
pub mod speaker_pan;
pub mod speech;
pub mod time_of_day;
pub mod standard_car;
pub mod start_grid;
pub mod start_lights;
pub mod street_lights;
mod standard_car_fields;
pub mod time_trial;
pub mod touge;
pub mod touge_traffic;
pub mod demolition;
pub mod track;
pub mod tyre_audio;
pub mod tyre_smoke;
pub mod tyre_tables;
pub mod vehicle_world_diagnostic;
pub mod virtual_race;
pub mod voice_pool;
pub mod voices;
pub mod wheel_boxes;

/// The installation's NDBS database (`database/schema.bin` with
/// `database/database.bin`). A missing file is named in the error: a bare
/// `os error 2` was all a bundled APK without `database/` showed (F539).
/// The names match in any letter case on case-sensitive storage. With extra
/// content on, its rows are in the result ([`extra_content`]).
pub fn read_database(
    root: &std::path::Path,
) -> Result<grid_formats::database::Database, Box<dyn std::error::Error>> {
    let file = |name: &str| {
        grid_formats::game_fs::read(install::resolve_case(root, name)).map_err(|e| format!("{name}: {e}"))
    };
    let mut db = grid_formats::database::read(&file("database/schema.bin")?, &file("database/database.bin")?)?;
    extra_content::apply(root, &mut db);
    Ok(db)
}
