// Stdout lines go through log_out's background writer (F861), so the
// per-tick diagnostics no longer wait for the file stdout is redirected to.
// Defined first, so every module below uses them: `println!` and
// `log_line!` queue a line (a failed write is dropped, never a panic),
// `eprintln!` writes the queued lines before its own.
macro_rules! println {
    () => {
        $crate::log_out::line(format_args!(""))
    };
    ($($arg:tt)*) => {
        $crate::log_out::line(format_args!($($arg)*))
    };
}
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        $crate::log_out::flush();
        ::std::eprintln!($($arg)*)
    }};
}
/// One stdout log line for the per-tick paths.
macro_rules! log_line {
    ($($arg:tt)*) => {{
        let _lap = crate::frame_split::Lap::new(crate::frame_split::lap::STDOUT);
        $crate::log_out::line(format_args!($($arg)*))
    }};
}
mod log_out;
// Android writes its own files (android.rs) and never installs it.
#[cfg_attr(target_os = "android", allow(dead_code))]
mod output_relay;
mod dev;
mod device_profile;
mod display_blend;
// The player command line is desktop only (`main` reads it outside Android);
// the Android library keeps just the quick-start parts.
#[cfg_attr(target_os = "android", allow(dead_code))]
mod player;
// In-app update (docs/UPDATES.md); off on Android.
#[cfg_attr(target_os = "android", allow(dead_code))]
mod update;
mod object_materials;
mod object_samples;
mod vertex_basis;
mod cube_mips;
mod water;
mod water_probe;
mod light_shafts;
mod float_audit;
mod graphics_audit;
#[cfg(not(target_os = "android"))]
mod coverage_probe;
#[cfg(not(target_os = "android"))]
mod coverage_probe_entry;
mod foundation_front;
mod foundation_front_audit;
mod foundation_backing;
mod foundation_backing_audit;
mod contact_sparks;
mod crowd_billboards;
mod crowd_recoil;
mod crowd_pairs;
mod crowd_population;
mod crowd_preview;
mod crowd_rig;
mod crowd_pose;
mod crowd_selected_clip;
mod flash_fixture;
mod flash_preview;
// Source reference viewer and serial driving prototype. A plain comment, not
// `//!`: src/lib.rs includes this file for the Android library (P9).


#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod android_display;
#[cfg(target_os = "android")]
mod android_import;
// Mapping tested on the desktop; the JNI bridge is Android-only.
mod android_pad;
#[cfg(target_os = "android")]
mod android_sensor;
mod asset_counts;
// ADPF hints for the `adpf` perf word; systems only on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod adpf;
mod assists;
mod body_damage;
mod body_occlusion;
#[cfg(feature = "paint-specular")]
mod body_specular;
mod camera;
mod camera_lists;
mod kept_bounds;
mod moved_things;
mod cine;
mod columns;
mod route_audit;
mod route_cloth_cache;
#[allow(dead_code, reason = "cloth preparation and meshes precede the live tick owner")]
mod route_cloth_motion;
mod route_cloth_live;
mod wind_history;
mod scenery_ripple;
mod tethered;
mod player_view_visibility;
mod quiet_ui;
mod cockpit;
mod ambience_sound;
mod car_listener;
mod collision_sound;
mod crowd_sound;
mod car_materials;
mod car_reflection_overlay;
mod pane_slab;
mod car_reflections;
mod lamp_materials;
mod lamp_signals;
mod lamp_association;
mod lamp_sections;
mod paint_environment;
mod window_response;
mod window_phase_audit;
mod window_transitions;
mod car_numbers;
mod career_cards;
mod career_podium;
mod career_reputation;
mod career_screen;
mod career_tree;
#[cfg(not(target_os = "android"))]
mod next_match;
mod clearcoat_prepass;
mod reset_fade;
mod damage_hud;
mod dash;
mod driver;
mod exterior_driver;
mod interior_anim;
mod lean;
mod reach;
mod damage_parts;
mod drift_event;
mod dynamic_props;
mod engine_sound;
mod voice_pool;
// The pure task also builds on platforms without a force feedback backend.
#[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(dead_code))]
mod force_feedback;
#[cfg(any(windows, target_os = "android", target_os = "macos"))]
mod ffb;
#[cfg(target_os = "macos")]
mod macos_pad;
mod event_menu;
mod front_end_host;
mod start_watch;
#[cfg(windows)]
mod win32;
mod loading_screen;
mod loading_stats;
mod camera_noise;
mod camera_spring;
mod fe_graft;
mod fe_shadow;
mod fe_world;
mod film;
mod garage_cars;
mod garage_floor;
mod garage_look;
mod garage_repaint;
mod garage_menu;
mod metal_letters;
mod garage_sound;
mod garage_world;
mod race_start;
mod fe3d;
mod balance_pass;
mod flashback;
mod free_look;
mod hud_sound;
mod geometry_ray;
mod graphics;
mod graphics_options;
mod guide_voice;
mod ground_ao;
mod graphics_benchmark;
mod hide_materials;
mod perf_test;
#[cfg(not(target_os = "android"))]
mod phone_content;
mod perf_timing;
mod blit_prewarm;
mod pipeline_warmup;
mod transition;
mod frame_pacing;
mod latency_trace;
mod gpu_passes;
mod gpu_dred;
mod gpu_loss;
mod shader_errors;
mod gpu_recovery;
mod fixed_ticks;
mod main_systems;
mod frame_split;
mod mesh_upload_probe;
mod section_timing;
#[cfg(feature = "profile")]
mod span_profile;
mod ground_detail;
mod ground_effect_assets;
mod bindings;
mod button_art;
mod input;
mod input_options;
mod lean_pieces;
mod unused_plugins;
mod mesh_stream;
mod mobile;
mod cpu_place;
mod thermal;
mod motion_capture;
mod music_sound;
mod skid_phase_ledger;
mod smoke_ct_neutral;
mod smoke_boundary_core;
mod smoke_boundary;
mod smoke_reduced;
use smoke_boundary::native_diagnostic as native_smoke;
mod ground_skid_pass;
mod ground_skid_pass_core;
mod smoke_pilot;
mod team_livery;
mod temporal_audit;
#[cfg(all(test, windows))]
mod test_crash_report;
#[cfg(test)]
mod gpu_test_process;
#[cfg(feature = "dlaa")]
mod temporal_colour;
mod temporal_upscale;
#[cfg(feature = "dlaa")]
mod thin_motion;
mod name_tag;
mod nationality;
#[cfg(feature = "dlaa")]
mod native_dlaa;
#[cfg(feature = "dlaa")]
mod native_thin_geometry;
#[cfg(feature = "dlaa")]
mod native_glazing;
#[cfg(feature = "dlaa")]
mod opaque_conservative_motion;
mod livery_carousel;
mod particles;
mod menu_panel;
mod text_layers;
mod pause_menu;
mod pc_settings;
mod picture;
mod achievements;
mod post_race;
mod results_art;
mod ornament_lod;
mod osd_scene;
mod scene_letters;
mod own_sounds;
mod shadow_cull;
mod light_clusters;
mod shadow_layout;
mod sun_lists;
mod hud_layout;
mod corner_light;
mod race_hud;
mod rival_arrows;
mod race_osd;
mod drift_osd;
mod render_scale;
mod aa_probe;
mod material_census;
mod material_slabs;
#[cfg(target_os = "macos")]
mod spatial;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
mod sky_filter;
mod refresh_pace;
mod rest_pace;
mod replay;
mod replay_effects;
mod replay_sound;
mod scene_probe;
mod settings;
mod sidewall_filter;
mod skid_banks;
mod skid_color;
mod skid_marks;
mod night_lights;
mod night_shadows;
mod sky;
mod sky_environment;
mod sky_motion_projected;
mod slow_stretch;
mod smaa_display;
mod source_trees;
mod tree_cards;
mod tree_fog;
mod speech_sound;
mod reverb_sound;
mod voice_choice;
mod voice_out;
mod car_baked_shading;
mod car_batch;
mod car_lod;
mod car_motion;
mod static_batch;
mod mapped_ornament;
mod stereo;
mod suit;
mod foliage_mips;
mod fps_counter;
mod heat_hud;
mod front_end;
mod front_font;
mod texture_cache;
mod speed_advice;
mod sponsor_effects;
mod touge_event;
mod demolition_event;
mod le_mans_event;
mod vehicle_lights;
mod headlight_frame;
mod headlight_pilot;
mod source_projector_request;
#[cfg(feature = "source-projector")]
mod source_projector;
#[cfg(feature = "source-projector")]
mod source_projector_present;
mod effective_lighting;
mod source_light_trial;
mod timeline_lighting;
mod texture_overrides;
mod surface_rgb;
mod texture_upload;
mod tilt;
mod time_trial;
mod touch_art;
mod safe_area;
mod touch_controls;
mod touch_editor;
mod touch_fingers;
mod touch_grid;
mod touch_layout;
mod track_environment;
mod track_grade;
mod ordinary_parity_pose;
mod track_surface;
mod track_decals;
mod tyre_smoke;
mod smoke_compositor;
mod oit_capacity_audit;
mod tyre_sound;
mod tyre_visual;
mod ui_font;
mod wheel_debris;
mod effect_systems;
mod damage_smoke;
mod exhaust_flame;
mod exhaust_smoke;
mod wheel_exposure;
mod wheel_ground;
mod wheel_presentation;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::RenderAssetUsages,
    camera::RenderTarget,
    camera::primitives::{Aabb, MeshAabb},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{Face, TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use grid_formats::{binxml, collision, entities, jpk, material, mesh, ornaments, pssg, scene, texture};
use grid_tools::{car::Car as CarModel, route::Route};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

// Areas split out of main.rs (FIDELITY_BACKLOG row 143).
mod planar_frames;
mod scene_load;
use scene_load::*;
mod mem_report;
/// Memory attribution build (backlog row 176): tags every heap block with its load phase.
#[cfg(feature = "mem-attrib")]
#[global_allocator]
static ALLOCATOR: mem_report::Tagged = mem_report::Tagged;
mod car_load;
mod livery_borders;
use car_load::*;
mod ai_seed;
mod driving_state;
use driving_state::*;
mod frame_capture;
mod ornament_phase_witness;
use frame_capture::*;
mod orbit_camera;
mod online;
use orbit_camera::*;
mod scene_setup;
mod sheared_placement;
use scene_setup::*;
mod drive_tick;
mod pair_pilot;
use drive_tick::*;
mod drive_present;
use drive_present::*;
mod enhanced_material;
use enhanced_material::*;
mod headless;
use headless::*;
mod route_lighting;
use route_lighting::*;
mod drive_setup;
use drive_setup::*;
mod scene_actors;
use scene_actors::*;
mod scene_objects;
use scene_objects::*;
mod track_rendering;
use track_rendering::*;
mod capture_research;
use capture_research::*;
mod scene_shadows;
use scene_shadows::*;
mod frame_services;
use frame_services::*;
mod car_surfaces;
mod catch_up;
use car_surfaces::*;
mod scene_environment;
use scene_environment::*;
mod race_audio;
use race_audio::*;
mod race_screens;
use race_screens::*;
mod race_events;
use race_events::*;
mod race_info;
use race_info::*;
mod app_plugins;
use app_plugins::*;
mod scene_args;
use scene_args::*;
mod game_root;
use game_root::*;
mod start_lights;
use start_lights::*;

const BUILD_REVISION: &str = match option_env!("GRID_BUILD_REVISION") {
    Some(value) => value,
    None => "unversioned",
};

#[derive(Component)]
struct ViewerCamera;
#[derive(Component)]
struct DrivingHud;

/// Android's fixed frame cap, `[video] refresh_hz` (F378, refresh_pace.rs);
/// none on the desktop, where the setting is the Android hint only.
pub(crate) fn android_cap(profile: &settings::Settings) -> Option<f32> {
    if cfg!(target_os = "android") { profile.video_refresh_hz() } else { None }
}

#[bevy_main]
fn main() {
    // Before the first thread starts.
    front_end_host::cap_heap_arenas();
    // Queued stdout lines are written when main returns.
    let _flush = log_out::FlushOnDrop;
    // The player command line (player.rs, docs/SETTINGS.md section 6); its
    // output goes to DATA_DIR/drig.log when no terminal started the player
    // build, so this comes before the first line is printed.
    #[cfg(not(target_os = "android"))]
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(not(target_os = "android"))]
    let start = player::start(&args);
    #[cfg(not(target_os = "android"))]
    player::setup_output(&args, &start);
    // The player build runs only player flags (row 133): no silent developer path.
    #[cfg(not(target_os = "android"))]
    if let Some(message) = player::refusal(&args, dev::ENABLED) {
        eprintln!("{message}");
        crate::log_out::exit(player::REFUSED);
    }
    #[cfg(target_os = "android")]
    android::init();
    // Mobile preset: more compute threads, before Bevy creates its pools.
    // Not for the player's text-only answers, whose output launchers read.
    #[cfg(not(target_os = "android"))]
    let text_only = matches!(
        start,
        player::Start::Help | player::Start::Version | player::Start::ListTracks | player::Start::CheckCopy
    );
    #[cfg(target_os = "android")]
    let text_only = false;
    if !text_only {
        // No line waits for a launcher that does not read its pipe.
        #[cfg(not(target_os = "android"))]
        output_relay::install();
        #[cfg(not(target_os = "android"))]
        start_watch::probe();
        mobile::init_threads();
        #[cfg(not(target_os = "android"))]
        player::keep_full_speed();
    }
    // Bundled data still being copied (F451): the copy screen took over.
    #[cfg(target_os = "android")]
    if !android::data_ready() {
        android::log(false, "data not ready: the copy screen opened instead");
        return;
    }
    // No command line on Android: the event menu, or the race it chose.
    #[cfg(target_os = "android")]
    let args = event_menu::android_args();
    if let Err(error)=native_smoke::validate_entry_args(&args) {
        eprintln!("grid-app: {error}");crate::log_out::exit(1);
    }
    #[cfg(not(target_os = "android"))]
    if start != player::Start::Developer {
        let done = |result: Result<i32, Box<dyn std::error::Error>>| -> ! {
            match result {
                Ok(code) => crate::log_out::exit(code),
                Err(error) => {
                    eprintln!("DRIG: {error}");
                    crate::log_out::exit(1);
                }
            }
        };
        let without = |flag: &str| -> Vec<String> { args.iter().filter(|a| *a != flag).cloned().collect() };
        match start {
            player::Start::Help => {
                println!("{}", player::help().trim_end());
                if dev::ENABLED {
                    println!("This is a developer build: --help-dev lists the developer flags.");
                }
                crate::log_out::exit(0);
            }
            player::Start::Version => {
                println!("{}", player::version());
                crate::log_out::exit(0);
            }
            player::Start::CheckCopy => crate::log_out::exit(player::check_game_copy(&args)),
            player::Start::ListTracks => done(event_menu::list_routes(&without("--list-tracks")).map(|()| 0)),
            player::Start::Career => done(career_screen::run(&args).map(|code| update::after_exit(code, &args))),
            _ => {
                player::set_quick_start(&args);
                // The main menu (GRID World, Race Day, Exit) as the original's.
                done(if dev::var("GRID_FRONT_END").is_ok_and(|v| v == "processes") {
                    event_menu::supervise(&args)
                } else {
                    front_end_host::run_main_menu(&args).map(|code| update::after_exit(code, &args))
                })
            }
        }
    }
    // Isolated sample probe branches before menu/settings/game-root discovery.
    #[cfg(not(target_os = "android"))]
    if dev::ENABLED && args.iter().any(|arg| arg == "--coverage-sample-probe") {
        if let Err(error) = coverage_probe_entry::run(&args) {
            eprintln!("grid-app coverage probe: {error}");
            crate::log_out::exit(1);
        }
        return;
    }
    // `--menu`: the event menu and the races it starts in one window
    // (front_end_host.rs); `GRID_FRONT_END=processes`: each its own process
    // (event_menu.rs).
    #[cfg(not(target_os = "android"))]
    if args.first().is_some_and(|a| a == "--menu") {
        let result = if crate::dev::var("GRID_FRONT_END").is_ok_and(|v| v == "processes") {
            event_menu::supervise(&args[1..])
        } else {
            front_end_host::run(&args[1..])
        };
        match result {
            Ok(code) => crate::log_out::exit(code),
            Err(error) => {
                eprintln!("grid-app: {error}");
                crate::log_out::exit(1);
            }
        }
    }
    // `--speech-files`: the speech lines a bundled APK carries (speech_sound.rs).
    #[cfg(not(target_os = "android"))]
    if dev::ENABLED && args.first().is_some_and(|a| a == "--speech-files") {
        if let Err(error) = speech_sound::list_files(&args[1..]) {
            eprintln!("grid-app: {error}");
            crate::log_out::exit(1);
        }
        crate::log_out::exit(0);
    }
    // `--phone-content`: the tracks, cars and events a phone's import offers (phone_content.rs).
    #[cfg(not(target_os = "android"))]
    if dev::ENABLED && args.first().is_some_and(|a| a == "--phone-content") {
        if let Err(error) = phone_content::command(&args[1..]) {
            eprintln!("grid-app: {error}");
            crate::log_out::exit(1);
        }
        crate::log_out::exit(0);
    }
    // `--career`: the career screen and its races (career_screen.rs).
    #[cfg(not(target_os = "android"))]
    if args.first().is_some_and(|a| a == "--career") {
        match career_screen::run(&args[1..]) {
            Ok(code) => crate::log_out::exit(code),
            Err(error) => {
                eprintln!("grid-app: {error}");
                crate::log_out::exit(1);
            }
        }
    }
    // `--menu-routes`: every route the event menu offers, one line each
    // (tools/route_graphics_audit.py, docs/GRAPHICS_ROUTE_AUDIT.md).
    #[cfg(not(target_os = "android"))]
    if dev::ENABLED && args.first().is_some_and(|a| a == "--menu-routes") {
        match event_menu::list_routes(&args[1..]) {
            Ok(()) => crate::log_out::exit(0),
            Err(error) => {
                eprintln!("grid-app: {error}");
                crate::log_out::exit(1);
            }
        }
    }
    let result = if front_end_host::hosts_menu(&args, cfg!(target_os = "android")) {
        // Android: the menu, Loading and the races it starts in the one-window
        // host, in this activity and process (no relaunch per screen, F1019).
        let rest: Vec<String> = args.into_iter().filter(|a| a != "--menu-screen").collect();
        hosted(front_end_host::run(&rest))
    } else if args.iter().any(|a| a == "--menu-screen") {
        let rest: Vec<String> = args.into_iter().filter(|a| a != "--menu-screen").collect();
        event_menu::screen(&rest)
    } else if args.iter().any(|a| a == "--career-screen") {
        let rest: Vec<String> = args.into_iter().filter(|a| a != "--career-screen").collect();
        career_screen::screen(&rest)
    } else if front_end_host::hosts_this_race(&args) {
        // A launcher's race (desktop) and every Android race start: Loading
        // -> Race in the one-window host, whose window and event loop run
        // while the race builds (F1020: GameActivity's surfaceCreated waited
        // for the whole race load).
        hosted(front_end_host::run_race(&args))
    } else {
        #[cfg(not(target_os = "android"))]
        let menu_flags = event_menu::launcher_menu_flags(&args);
        let result = run(args);
        // A launcher's race left to the menu (event_menu::MENU_AFTER).
        #[cfg(not(target_os = "android"))]
        if result.is_ok() && event_menu::MENU_AFTER.load(std::sync::atomic::Ordering::Relaxed) {
            match event_menu::menu_after(&menu_flags) {
                Ok(code) => crate::log_out::exit(code),
                Err(error) => {
                    eprintln!("grid-app: {error}");
                    crate::log_out::exit(1);
                }
            }
        }
        result
    };
    if let Err(error) = result {
        eprintln!("grid-app: {error}");
        #[cfg(target_os = "android")]
        {
            // On screen and in the log file; give the start of the error
            // screen's process a moment before this one exits.
            android::fatal(&format!("grid-app: {error}"));
            std::thread::sleep(Duration::from_millis(500));
        }
        crate::log_out::exit(1);
    }
}
/// The end of a host run in `main`: success at 0; another code ends the
/// process with it on the desktop and is an error on Android, whose activity
/// has no exit code (the menu's Back and a race left without the menu end
/// with 0).
fn hosted(result: Result<i32, Box<dyn std::error::Error>>) -> Result<(), Box<dyn std::error::Error>> {
    match result {
        Ok(0) => {
            // Exit Game in the menu (row 159): the activity would otherwise
            // stay on a dead surface after the game thread returns.
            #[cfg(target_os = "android")]
            crate::android::finish();
            Ok(())
        }
        Ok(code) if cfg!(target_os = "android") => Err(format!("the front end ended with exit code {code}").into()),
        Ok(code) => crate::log_out::exit(code),
        Err(error) => Err(error),
    }
}

fn vector(value: &str) -> Result<Vec3, Box<dyn std::error::Error>> {
    let coordinates = value
        .split(',')
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()?;
    if coordinates.len() != 3
        || coordinates
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 100_000.)
    {
        return Err("camera vector needs three finite coordinates".into());
    }
    Ok(Vec3::new(coordinates[0], coordinates[1], coordinates[2]))
}

/// A launcher's race that returns to the event menu when it is left
/// (`to_menu` in [`race_app`]); [`run`] then sets `event_menu::MENU_AFTER`.
#[derive(Resource)]
struct LauncherToMenu;

fn run(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut app) = race_app(args, false)? else {
        return Ok(());
    };
    let to_menu = app.world().contains_resource::<LauncherToMenu>();
    let exit = app.run();
    // Leaving an event started from the menu (event_menu::leave).
    if exit == AppExit::from_code(event_menu::BACK_TO_MENU as u8) {
        if to_menu {
            // main() opens the menu once this app is gone.
            event_menu::MENU_AFTER.store(true, std::sync::atomic::Ordering::Relaxed);
            return Ok(());
        }
        crate::log_out::exit(event_menu::BACK_TO_MENU);
    }
    if !matches!(exit, AppExit::Success) {
        return Err("renderer exited with an error".into());
    }
    Ok(())
}

/// The race (or viewer) app of `args`, built but not run; `None` after
/// `--help`. `hosted`: the one-window front end (front_end_host.rs) owns
/// the window and drives this app, so it gets no winit plugin and never
/// exits on a closed window (docs/FRONT_END_FLOW.md).
pub(crate) fn race_app(
    args: Vec<String>,
    hosted: bool,
) -> Result<Option<App>, Box<dyn std::error::Error>> {
    let profile = settings::load_race(&args)?;
    scene_app(args, hosted, profile, None)
}

/// Reuse the normal track scene loader, materials and camera setup for the
/// hosted garage. The menu supplies its own input and event configuration.
pub(crate) fn hosted_garage_app(
    root: &Path,
    profile: &settings::Settings,
    garage: (Route, garage_world::GarageCamera),
    menu: garage_world::HostedMenu,
) -> Result<App, Box<dyn std::error::Error>> {
    let mut scene_profile = settings::Settings::new();
    scene_profile.root = Some(root.to_owned());
    scene_profile.present_mode = profile.present_mode;
    scene_profile.frame_latency = profile.frame_latency;
    scene_profile.render_height = profile.render_height;
    scene_profile.metalfx = profile.metalfx;
    scene_profile.render_height_version = profile.render_height_version;
    scene_profile.refresh_pacing = profile.refresh_pacing;
    scene_profile.fps_limit = profile.fps_limit;
    let (route, camera) = garage;
    scene_app(vec!["--resolution".into(), "1280x800".into()], true, scene_profile, Some((route, camera, menu)))?
        .ok_or_else(|| "could not build the hosted garage app".into())
}

fn scene_app(
    args: Vec<String>,
    hosted: bool,
    mut profile: settings::Settings,
    hosted_garage: Option<(Route, garage_world::GarageCamera, garage_world::HostedMenu)>,
) -> Result<Option<App>, Box<dyn std::error::Error>> {
    let _memory_tag = mem_report::enter(mem_report::Tag::Scene);
    let headlight_lumens = headlight_pilot::requested()?;
    let temporal_pair = temporal_audit::pair_requested()?;
    let source_lighting_units = source_light_trial::requested()?;
    let source_projector_request = source_projector_request::requested(source_lighting_units, headlight_lumens)?;
    println!("prototype_build revision={BUILD_REVISION}");
    let in_hosted_garage = hosted_garage.is_some();
    let garage_menu = hosted_garage.as_ref().map(|(_, _, menu)| *menu);
    // Before the renderer exists: Vulkan pre-rotation test switch (third_party/wgpu-hal, F927).
    #[cfg(not(target_arch = "wasm32"))]
    if settings::diagnostics().pre_rotation {
        wgpu::hal::drig_pre_rotation::ENABLED.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("render_pre_rotation on");
    }
    #[cfg(target_os = "android")]
    if settings::diagnostics().sustained_performance {
        let answer = android::sustained_performance();
        println!("android_sustained_performance on {}", answer.as_deref().unwrap_or("call=failed"));
    }
    #[cfg(target_os = "android")]
    if let Some(hz) = settings::diagnostics().display_mode_hz {
        let answer = android::prefer_display_mode(hz);
        println!("android_display_mode requested_hz={hz} {}", answer.as_deref().unwrap_or("call=failed"));
    }
    #[cfg(not(target_os = "android"))]
    let race_args = args.clone();
    let Some(SceneArgs {
        root, mut route, mut player_car, mut opponent_cars, series, car_chosen, wanted_livery,
        wanted_hero_livery, mut series_liveries, mut opponent_names, mut opponent_drivers, race_points,
        mut car_classes, mut driver_aids, input_settings, ai_settings, output, garage_phase, lod, mut track,
        include_batches, from_menu, career_result, mut reference, mut collision, mut start_view, eye,
        target, drive, audio_check, mut graphics, automatic_aa, graphics_choice, grade_choice, source_haze, sun_authored,
        reflection_calibration, geometry_pixel, render_fixed_step, headless, render_fps, capture_orbit_rate,
        window_phase_target, mut window_sort_current, window_sort_explicit, car_transparent_sort,
        smoke_order, skid_order, ground_skid_pass, skid_reflectance, motion_phase_map, motion_phase_profile,
        smoke_ct, smoke_boundary, smoke_policy_explicit, native_smoke_arm, native_smoke_data_dir_explicit,
        lamp_signals_explicit, native_smoke_capture_profile, native_smoke_script_flags, crowd_preview,
        crowd_actor_context, crowd_actor_target, crowd_bank_coordinate, crowd_actor_performance,
        crowd_actor_draw, crowd_flash_preview, foundation_front, foundation_backing, smoke_compositor,
        oit_capacity_target, window_transition_script, motion_sequence, temporal_audit_tick,
        temporal_colour_tick, temporal_centre, texture_override_path, surface_rgb_override,
        surface_specular_explicit, paint_response_explicit, mut trial_laps, drive_ticks, float_audit_out,
        mut graphics_audit_cfg, graphics_audit_points, body_contacts, body_events, mut deformation, discipline,
        mut opponents, mut grid_position, ai_characteristics, scripted, handbrake_from, online,
    }) = scene_args::parse(args, &profile)? else {
        return Ok(None);
    };
    // Before the first draw of the field: a scripted race repeats (crate::ai_seed).
    profile.series_seed = ai_seed::field(profile.series_seed, settings::diagnostics().ai_seed, drive_ticks.is_some());
    let root = game_root(root)?;
    println!("game_root path={}", root.display());
    let saved_replay = profile.saved_replay.as_deref().map(replay::file::open).transpose()?;
    let mut garage_camera = if let Some((garage_route, camera, _)) = hosted_garage {
        route = garage_route;
        track = true;
        Some(camera)
    } else if let Some(phase) = garage_phase {
        if drive || headless || collision || reference || series.is_some() || eye.is_some() || target.is_some() {
            return Err("--garage-preview requires a static track view without an explicit camera".into());
        }
        let (garage_route, camera) = garage_world::prepare_preview(&root, phase)?;
        route = garage_route;
        track = true;
        println!("garage_preview phase={phase} route={}", route.path());
        Some(camera)
    } else {
        None
    };
    // The first loader's error names only an OS error; say what is missing.
    #[cfg(target_os = "android")]
    if !grid_formats::game_fs::is_dir(root.join("tracks")) {
        return Err(format!(
            "no game data in {}: this APK carries none; start the app again to import your GRID folder, or push the data (docs/ANDROID.md)",
            root.display()
        )
        .into());
    }
    if let Some(name) = &series {
        if !grid_tools::series::is_offered(name) {
            return Err(format!("`{name}` is no race series; one of {}", grid_tools::series::offered()).into());
        }
        // Le Mans Series grid option: the Race Options choice in the
        // original's encoding (0x5BDF10), front of the class group when
        // none is set.
        let mut event = grid_tools::series::Event::prepare_on_grid(
            &root,
            name,
            &route,
            car_chosen.then_some(&player_car),
            opponents,
            opponent_cars.is_none(),
            series_seed(profile.series_seed),
            profile.grid_option.map_or(0, settings::GridOption::code),
        )?;
        event.yield_livery(wanted_livery);
        if let Some(slot) = event.player_slot {
            grid_position = Some(slot + 1);
        }
        player_car = event.player.clone();
        opponents = Some(event.opponent_count);
        if opponent_cars.is_none() {
            opponent_cars = Some(event.cars());
            series_liveries = event.opponents.iter().map(|e| e.livery_index).collect();
            opponent_drivers = event.opponents.iter().map(|e| e.driver).collect();
            car_classes = event.classes.clone();
        } else if let Some(cars) = &opponent_cars {
            car_classes = grid_tools::series::lemans_classes(&root, name, &player_car, cars)?;
        }
        println!("{}", event.log_line());
    }
    // A garage shows the player's team car on its first grid slot.
    let garage_team = garage_camera.as_ref().and_then(|garage| garage.team.clone());
    let garage_car = garage_team.is_some();
    if let Some(team) = &garage_team {
        player_car = team.car.clone();
    }
    let player_livery = choose_player_livery(&root, &player_car, wanted_livery);
    let hero = car_load::hero_livery(&player_car);
    let use_hero = wanted_hero_livery && grid_formats::game_fs::is_file(root.join(&hero));
    if wanted_hero_livery && !use_hero {
        println!("player_livery hero unavailable for {}; using 00", player_car.stem());
    }
    let player_livery_package = if use_hero { hero } else { player_car.livery(player_livery) };
    let playable_race = drive && output.is_none() && !headless && !collision;
    // Persisted play preferences never configure controlled tools, captures or probes.
    // This uses parsed mode state, not car/route/profile identity or a filename whitelist.
    let research_without_grade = reference || smoke_policy_explicit || native_smoke_arm.is_some()
        || source_haze || include_batches || start_view || window_sort_explicit || car_transparent_sort
        || surface_specular_explicit || paint_response_explicit
        || reflection_calibration || graphics.reflection_mode == 3 || graphics.moving_probe
        || graphics.window_pilot != window_response::Mode::Off
        || graphics.object_coverage != object_materials::CoverageMode::Off
        || foundation_front != foundation_front::Mode::Off || foundation_backing != foundation_backing::Mode::Off
        || crowd_preview != crowd_preview::Mode::Off || crowd_flash_preview != flash_preview::Mode::Off
        || geometry_pixel.is_some() || temporal_audit_tick.is_some() || temporal_colour_tick.is_some()
        || window_phase_target.is_some() || oit_capacity_target.is_some() || window_transition_script.is_some()
        || motion_sequence.is_some() || graphics.benchmark_frames.is_some()
        || graphics.dlaa_reset_every_frame || graphics.thin_motion_antenna || graphics.ground_edge_pilot
        || capture_orbit_rate.is_some() || render_fixed_step || eye.is_some() || target.is_some()
        || texture_override_path.is_some() || surface_rgb_override.is_some() || audio_check
        || profile.diagnostics != settings::Diagnostics::default();
    // The Picture screen's preferences (picture.rs, rows 400-402): an
    // ordinary race only, under the command line's --graphics and --grade.
    let picture = picture::Picture::from_settings(&profile);
    let ordinary_picture = graphics::ordinary_display_context(
        drive, output.is_some(), drive_ticks.is_some(), headless, collision, research_without_grade);
    let (graphics_choice, grade_choice) =
        picture.choices(ordinary_picture, mobile::enabled(), graphics_choice, grade_choice);
    let picture_live = ordinary_picture.then_some(picture::Live {
        flags: graphics.postprocess,
        tone_flag: graphics.tone_map_override.is_some(),
        saturation_flag: graphics.post_saturation_override.is_some(),
    });
    picture.apply_postprocess(ordinary_picture, &mut graphics.postprocess);
    if ordinary_picture {
        (graphics.light_shafts, graphics.mist) = (picture.light_shafts, picture.mist);
    }
    println!("{}", picture.log_line(ordinary_picture));
    graphics.preset = graphics::Preset::for_scene(
        graphics_choice,
        playable_race && !reference && !mobile::enabled(),
    );
    // Request DLAA early enough to install its render passes. PreStartup
    // checks the actual adapter and resolves unsupported requests to SMAA.
    if automatic_aa && ordinary_picture && !mobile::enabled() && graphics::native_aa_available() {
        graphics.anti_aliasing = graphics::NativeAaMode::Dlaa as u8;
    }
    graphics.garage = garage_camera.is_some();
    graphics.select_grade(grade_choice, playable_race || graphics.garage);
    let display_research = research_without_grade || graphics.track_grade;
    let ordinary_display_preferences = graphics::ordinary_display_context(
        drive, output.is_some(), drive_ticks.is_some(), headless, collision, display_research);
    graphics.display_preferences(&profile, ordinary_display_preferences)?;
    let nondefault_tone_map = graphics.tone_map_override.is_some_and(|tone|
        tone != bevy::core_pipeline::tonemapping::Tonemapping::AgX);
    // Supervised bounded races use the same GPU Window camera as ordinary driving.
    graphics.validate_display_context(drive, output.is_some(), drive_ticks.is_some(), reference, collision, headless)?;
    graphics.validate_motion_shutter(drive, collision)?;
    night_shadows::choose(graphics.shadow_quality, graphics.enhanced() && !headless);
    if let Ok(aperture) = dev::var("GRID_TYPE2_SWIG_APERTURE") {
        if aperture != "zero" || drive || collision || headless || output.is_none()
            || capture_orbit_rate.is_some() || motion_sequence.is_some()
            || !graphics.enhanced() || !graphics.track_grade
        {
            return Err("GRID_TYPE2_SWIG_APERTURE=zero requires a fixed, no-drive rendered enhanced track-grade capture".into());
        }
        graphics.type2_zero_motion = true;
    }
    if paint_response_explicit && (!graphics.enhanced() || !graphics.layered_car) {
        return Err("paint coat controls require enhanced graphics with layered car materials".into());
    }
    // Only eligible enhanced source-layer track scenes adopt the verified mask.
    // An explicit off/white-control always survives, irrespective of flag order.
    if !surface_specular_explicit
        && graphics.enhanced()
        && graphics.layered_track
        && (track || drive)
        && !collision
    {
        graphics.surface_specular = track_surface::Specular::SourceBase;
    }
    graphics.surface_specular.validate_context(graphics.layered_track, track || drive, collision)?;
    if graphics.asphalt_grazing_gain.is_some()
        && (!graphics.enhanced() || !graphics.layered_track || (!track && !drive)
            || collision || headless || route.path() != "tracks/europe/donington/route_0"
            || route.subroute() != 0
            || graphics.surface_specular != track_surface::Specular::SourceBase
            || graphics.surface_view_mip_bias || graphics.asphalt_soften != 0.
            || graphics.asphalt_filter_strength != 1. || graphics.asphalt_roughness.is_some()
            || graphics.ground_edge_pilot || surface_rgb_override.is_some())
    {
        return Err("--asphalt-grazing requires rendered enhanced Donington route_0/subroute0 standalone source-base road with roughness/RGB/mip/ground pilots off".into());
    }
    if graphics.asphalt_roughness.is_some()
        && (!graphics.enhanced() || !graphics.layered_track || (!track && !drive)
            || collision || headless || route.path() != "tracks/europe/donington/route_0"
            || route.subroute() != 0
            || graphics.surface_specular != track_surface::Specular::SourceBase
            || graphics.surface_view_mip_bias || graphics.asphalt_soften != 0.
            || graphics.asphalt_filter_strength != 1.)
    {
        return Err("--asphalt-roughness requires rendered enhanced Donington route_0/subroute0 source track layers with source-base specular and the RGB/mip filter pilots off".into());
    }
    if (surface_rgb_override.is_some() || graphics.ground_edge_pilot || graphics.surface_view_mip_bias || graphics.asphalt_soften > 0. || graphics.asphalt_filter_strength != 1.)
        && (!graphics.enhanced() || !graphics.layered_track || (!track && !drive) || collision)
    {
        return Err("surface controls (--surface-rgb-overrides/--ground-edges/--surface-mip-bias/--asphalt-soften/--asphalt-filter-strength) require an enhanced non-collision track scene with --track-materials source".into());
    }
    if (graphics.lamp_reflectors != lamp_materials::Mode::Off || graphics.lamp_lenses != lamp_materials::Mode::Off) && (!graphics.enhanced() || !graphics.layered_car || !player_car.is_default() || collision || !(track || drive) || lod != "LOD0_") {
        return Err("lamp optics (--lamp-reflectors/--lamp-lenses) require enhanced layered Lacetti LOD0 rendering".into());
    }
    if graphics.lamp_signals != lamp_signals::Mode::Off && (!graphics.enhanced() || !graphics.layered_car || collision || !(track || drive)) {
        return Err("--lamp-signals requires enhanced layered non-collision car rendering; source receipt admission follows loading".into());
    }
    if let Some(script) = window_transition_script.as_ref()
        && (!drive || drive_ticks.is_none() || render_fps.is_none() || output.is_none()
            || headless || collision
            || ((!player_car.is_default() || route.path() != Route::default().path())
                && !track_grade::history::requested())
            || input_settings.device != input::Device::Keyboard
            || !script.fits(drive_ticks.unwrap_or(0), render_fps.unwrap_or(0)))
    {
        return Err("--window-transitions requires bounded rendered Donington Lacetti drive, explicit keyboard/render FPS and events before the first tick limit".into());
    }
    // Keep bounded diagnostic defaults intact while selecting the existing
    // current-centre adapter for the ordinary playable Lacetti context.
    // Explicit off remains an independent stale-centre control.
    let manual_window_sort = drive && drive_ticks.is_none() && output.is_none() && !reference
        && graphics.enhanced() && graphics.layered_car && player_car.is_default()
        && lod == "LOD0_" && route.path() == Route::default().path() && route.subroute() == 0
        && !collision && !headless && !matches!(graphics.reflection_mode, 1 | 2);
    if !window_sort_explicit && manual_window_sort {
        window_sort_current = true;
    }
    if window_sort_current && (!graphics.enhanced() || !graphics.layered_car
        || !player_car.is_default() || lod != "LOD0_" || route.path() != Route::default().path()
        || collision || headless || matches!(graphics.reflection_mode, 1 | 2)
        || (!manual_window_sort && (output.is_none() || (!reference && !drive)
            || (drive && drive_ticks.is_none()))))
    {
        return Err("--window-sort current requires enhanced forward Donington Lacetti LOD0 ordinary driving or rendered reference/bounded --drive-ticks".into());
    }
    if smoke_compositor != smoke_compositor::Mode::Off && (graphics.enhanced() || !drive
        || drive_ticks.is_none() || headless || collision || output.is_none() || lod != "LOD0_"
        || graphics.width != 640 || graphics.height != 360)
    {
        return Err("--smoke-compositor requires bounded rendered baseline LOD0 drive at640x360; finite-capacity diagnostic only".into());
    }
    if let Some(target) = oit_capacity_target
        && (!matches!(smoke_compositor, smoke_compositor::Mode::Oit16 | smoke_compositor::Mode::Oit32 | smoke_compositor::Mode::Oit32Pruned)
            || target.tick().is_some_and(|tick| drive_ticks.is_none_or(|end| tick.checked_add(8).is_none_or(|n| n > end))))
    {
        return Err("--oit-capacity-audit requires an OIT mode with eight ticks of headroom".into());
    }
    crowd_preview.validate(
        !graphics.enhanced() && !graphics.uses_native_reconstruction(),
        reference && !drive && !headless && !collision && !from_menu
            && smoke_compositor == smoke_compositor::Mode::Off
            && graphics.object_coverage == object_materials::CoverageMode::Off,
        route.path() == "tracks/usa/detroit/route_8" && route.subroute() == 0,
        lod == "LOD0_", output.is_some(), graphics.benchmark_frames,
        crate::dev::var_os("GRID_PERF_TEST").is_none(),
    )?;
    let selected_actor_request=crowd_preview::selected_request_from_cli(
        crowd_preview,crowd_actor_context.as_deref(),crowd_actor_target.as_deref(),
        crowd_bank_coordinate.as_deref(),crowd_actor_performance.as_deref(),crowd_actor_draw.as_deref(),
    )?;
    // Baseline camera retains Bevy's MSAA4; startup asserts the actual component.
    // Existing crowd admission above enforces exact route/static/render/frame scope.
    crowd_flash_preview.validate(crowd_preview, graphics.benchmark_frames,
        !graphics.enhanced() && graphics.anti_aliasing == 0, graphics.reflection_mode == 0)?;
    if crowd_flash_preview != flash_preview::Mode::Off && capture_orbit_rate.is_some() {
        return Err("--crowd-flash-preview frozen fixture rejects scripted camera orbit".into());
    }
    let foundation_context = foundation_front::Context {
        enhanced:graphics.enhanced(), aa:graphics.anti_aliasing, drive, reference, collision, headless,
        render:output.is_some(), route8:route.path()=="tracks/usa/detroit/route_8" && route.subroute()==0,
        lod0:lod=="LOD0_", clean_settings:profile.loaded_file_count==0,
        source_sky:graphics.source_sky, source_track:graphics.layered_track,
        sky_reflections:graphics.reflection_mode==0,
        native1080:graphics.width==1920 && graphics.height==1080,
        other_pilots_off:*settings::diagnostics()==settings::Diagnostics::default()
            && graphics.object_coverage==object_materials::CoverageMode::Off
            && crowd_preview==crowd_preview::Mode::Off && crowd_flash_preview==flash_preview::Mode::Off
            && smoke_compositor==smoke_compositor::Mode::Off && skid_order==skid_marks::OrderMode::Off
            && graphics.window_pilot==window_response::Mode::Off && !window_sort_current && !car_transparent_sort
            && window_phase_target.is_none() && oit_capacity_target.is_none() && temporal_audit_tick.is_none() && temporal_colour_tick.is_none()
            && window_transition_script.is_none() && texture_override_path.is_none() && surface_rgb_override.is_none()
            && !graphics.dlaa_reset_every_frame && !graphics.thin_motion_antenna
            && geometry_pixel.is_none() && !audio_check && !reflection_calibration && !render_fixed_step
            && motion_sequence.is_none() && body_contacts.is_none() && body_events.is_none() && deformation.is_none(),
        no_perf:crate::dev::var_os("GRID_PERF_TEST").is_none() && crate::dev::var_os("GRID_PERF_TIMING").is_none(),
        no_orbit:capture_orbit_rate.is_none(), no_menu:!from_menu, frames:graphics.benchmark_frames,
    };
    foundation_front.validate(foundation_context)?;
    foundation_backing.validate(foundation_context, foundation_front)?;
    if foundation_backing!=foundation_backing::Mode::Off && (ground_skid_pass!=ground_skid_pass::Mode::Off || smoke_ct!=smoke_ct_neutral::Mode::Off || smoke_boundary!=smoke_boundary::Mode::Off || motion_phase_map) {
        return Err("foundation backing composite rejects ground/skid/smoke audit passes".into());
    }
    let coverage_context = object_materials::CoverageContext {
        enhanced: graphics.enhanced(), aa: graphics.anti_aliasing, drive, reference, collision, headless,
        render: output.is_some(), detroit: route.track_file("objects.pssg") == "tracks/usa/detroit/objects.pssg",
        lod0: lod == "LOD0_", perf: crate::dev::var_os("GRID_PERF_TEST").is_some(),
        compositor: smoke_compositor != smoke_compositor::Mode::Off,
        frames: graphics.benchmark_frames,
    };
    if graphics.double_fence_wire {
        object_materials::CoverageMode::Control.validate(coverage_context)?;
        if graphics.object_coverage != object_materials::CoverageMode::Off {
            return Err("fence thickness trial requires unchanged object coverage".into());
        }
    }
    if graphics.object_coverage != object_materials::CoverageMode::Off && drive {
        graphics.object_coverage.validate_moving(object_materials::MovingCoverageContext {
            base:coverage_context,
            exact_route_and_car:car_chosen && route.path()=="tracks/usa/detroit/route_8" && route.subroute()==0 && player_car.is_default(),
            clean_settings:profile.loaded_file_count==0,
            solo:opponents.is_none() && opponent_cars.is_none() && series.is_none() && discipline.is_none() && trial_laps.is_none() && profile.time_limit.is_none() && grid_position.is_none(),
            no_menu:!from_menu,
            no_extra_diagnostics:*settings::diagnostics()==settings::Diagnostics::default()
                && crate::dev::var_os("GRID_PERF_TIMING").is_none()
                && window_phase_target.is_none() && oit_capacity_target.is_none() && temporal_audit_tick.is_none() && temporal_colour_tick.is_none()
                && window_transition_script.is_none() && !window_sort_current && !car_transparent_sort && smoke_order==tyre_smoke::SmokeOrder::Groups && skid_order==skid_marks::OrderMode::Off
                && texture_override_path.is_none() && surface_rgb_override.is_none() && !graphics.dlaa_reset_every_frame && !graphics.thin_motion_antenna
                && geometry_pixel.is_none() && !audio_check && !reflection_calibration
                && input_settings.device==input::Device::Keyboard
                && body_contacts.is_none() && body_events.is_none() && deformation.is_none()
                && graphics.window_pilot==window_response::Mode::Off && !render_fixed_step && capture_orbit_rate.is_none() && eye.is_none() && target.is_none(),
            native_resolution_land_off:graphics.width==1920 && graphics.height==1080 && !graphics.source_land,
            capture_fits:motion_sequence.is_some_and(|c| c.check_fence_window(render_fps,drive_ticks)),
        })?;
    } else {
        graphics.object_coverage.validate(coverage_context)?;
    }
    let validated_coverage_dlaa = graphics.enhanced()
        && graphics.object_coverage.supports_dlaa(graphics.anti_aliasing);

    let ground_skid_profile = ground_skid_pass.validate(ground_skid_pass::Context {
        native_dlaa: cfg!(feature="dlaa") && graphics.enhanced() && graphics.anti_aliasing==3, probe:graphics.reflection_mode==3,
        baseline: !graphics.enhanced(), drive, headless, collision,
        aa0: graphics.anti_aliasing == 0, groups: smoke_order == tyre_smoke::SmokeOrder::Groups,
        ground: ground_effect_assets::enabled(), skid_off: skid_order == skid_marks::OrderMode::Off && skid_reflectance.is_none(),
        composition_off: smoke_compositor == smoke_compositor::Mode::Off && smoke_ct == smoke_ct_neutral::Mode::Off && smoke_boundary == smoke_boundary::Mode::Off,
        other_policy_off: !motion_phase_map && !window_sort_current && !car_transparent_sort && window_phase_target.is_none() && oit_capacity_target.is_none()
            && graphics.window_pilot == window_response::Mode::Off && foundation_front == foundation_front::Mode::Off,
        sky: graphics.reflection_mode == 0,
    })?;
    if skid_order != skid_marks::OrderMode::Off && (graphics.enhanced() || !drive
        || drive_ticks.is_none() || output.is_none() || headless || collision || lod != "LOD0_"
        || !ground_effect_assets::enabled() || smoke_compositor != smoke_compositor::Mode::Off
        || crate::dev::var_os("GRID_PERF_TEST").is_some())
    {
        return Err("--skid-order requires bounded rendered baseline LOD0 drive with ground effects, compositor off and no GRID_PERF_TEST".into());
    }
    // Isolated has already passed the unchanged G248 baseline/bounded guards.
    if skid_reflectance.is_some() && (skid_order != skid_marks::OrderMode::Isolated
        || crate::dev::var_os("GRID_PERF_TIMING").is_some()) {
        return Err("--skid-reflectance requires --skid-order isolated and its bounded rendered baseline ground-effects/noPERF/compositorOff domain; no GRID_PERF_TIMING".into());
    }
    if motion_phase_profile.is_some() && !motion_phase_map {
        return Err("--motion-phase-profile requires --motion-phase-map".into());
    }
    let motion_phase_profile = motion_phase_profile.unwrap_or_default();
    if skid_order == skid_marks::OrderMode::GroundFirst && !motion_phase_map {
        return Err("--skid-order ground-first requires the exact bounded Derby --motion-phase-map pilot".into());
    }
    if smoke_ct != smoke_ct_neutral::Mode::Off
        && (motion_phase_profile != smoke_pilot::Profile::Derby120 || !motion_phase_map || skid_order != skid_marks::OrderMode::GroundFirst)
    {
        return Err("--smoke-ct neutral requires the exact bounded --motion-phase-map GroundFirst pilot; smoke remains in its existing phase".into());
    }
    if smoke_boundary == smoke_boundary::Mode::GroupedLive {
        let mut diagnostics = settings::diagnostics().clone();
        diagnostics.ground_trace = false;
        if graphics.enhanced() || graphics.anti_aliasing != 0 || graphics.reflection_mode != 0
            || !drive || headless || collision || from_menu || lod != "LOD0_"
            || player_car.stem() != grid_tools::car::BMW
            || route.path() != "tracks/europe/istanbul_park/route_0" || route.subroute() != 0
            || opponents.is_some() || opponent_cars.is_some() || series.is_some() || discipline.is_some()
            || trial_laps.is_some() || profile.time_limit.is_some() || grid_position.is_some()
            || smoke_order != tyre_smoke::SmokeOrder::Groups || skid_order != skid_marks::OrderMode::Off
            || ground_skid_pass != ground_skid_pass::Mode::Off || skid_reflectance.is_some()
            || !ground_effect_assets::enabled()
            || body_contacts.is_some() || body_events.is_some() || deformation.is_some()
            || render_fixed_step || capture_orbit_rate.is_some() || eye.is_some() || target.is_some()
            || smoke_ct != smoke_ct_neutral::Mode::Off || smoke_compositor != smoke_compositor::Mode::Off
            || motion_phase_map || motion_phase_profile != smoke_pilot::Profile::Derby120
            || graphics.window_pilot != window_response::Mode::Off || window_sort_current || car_transparent_sort
            || foundation_front != foundation_front::Mode::Off || foundation_backing != foundation_backing::Mode::Off
            || graphics.object_coverage != object_materials::CoverageMode::Off || graphics.double_fence_wire
            || crowd_preview != crowd_preview::Mode::Off || crowd_flash_preview != flash_preview::Mode::Off
            || window_phase_target.is_some() || oit_capacity_target.is_some()
            || temporal_audit_tick.is_some() || temporal_colour_tick.is_some() || window_transition_script.is_some()
            || texture_override_path.is_some() || surface_rgb_override.is_some()
            || input_settings.device != input::Device::Keyboard
            || crate::dev::var_os("GRID_PERF_TEST").is_some() || crate::dev::var_os("GRID_PERF_TIMING").is_some()
            || diagnostics != settings::Diagnostics::default()
            || (output.is_some() && drive_ticks.is_none())
        {
            return Err("--smoke-boundary grouped-live requires solo undamaged baseline AA0/sky BMW Istanbul route_0/sub0 LOD0 keyboard driving, Groups/ground effects, ground-skid-pass/skid-order/compositors/audits/custom camera controls off; captures need --drive-ticks, interactive windows have no screenshot ledger".into());
        }
    }
    let derby_fixture = smoke_boundary::DerbyFixture {
        route: route.path(), subroute: route.subroute(), car: player_car.stem(), opponents,
        opponent_models_stk: opponent_cars.as_ref().is_none_or(|models|
            !models.is_empty() && models.iter().all(|m| m.stem() == "stk")),
        discipline: discipline.as_deref(), laps: trial_laps,
        back_grid: grid_position == Some(12)
            || (grid_position.is_none() && profile.grid_option == Some(settings::GridOption::Back)),
        damage_enabled: body_contacts.is_some() && body_events.is_some() && deformation.is_some(),
        output: output.is_some(), ticks: drive_ticks, fps: render_fps, motion: motion_sequence,
        handbrake: handbrake_from, throttle: scripted.throttle, steering: scripted.steering,
    };
    // Endpoint observations for the exact finite Off/Live Derby fixture only.
    // This marker never arms a render policy or asserts complete world/RNG parity.
    let derby_endpoint = output.is_some() && derby_fixture.admitted()
        && matches!(smoke_boundary, smoke_boundary::Mode::Off | smoke_boundary::Mode::GroupedLiveDerby)
        && !graphics.enhanced() && graphics.anti_aliasing == 1
        && drive && !headless && !collision && !from_menu && lod == "LOD0_"
        && smoke_order == tyre_smoke::SmokeOrder::Groups
        && skid_order == skid_marks::OrderMode::Off
        && ground_skid_pass == ground_skid_pass::Mode::Off;
    if smoke_boundary == smoke_boundary::Mode::GroupedLiveDerby {
        let mut diagnostics = settings::diagnostics().clone();
        diagnostics.ground_trace = false;
        if !derby_fixture.admitted() || graphics.enhanced() || graphics.anti_aliasing != 1 || graphics.reflection_mode != 0
            || (output.is_some() && (graphics.width != 1920 || graphics.height != 1080))
            || !drive || headless || collision || from_menu || lod != "LOD0_"
            || series.is_some() || career_result.is_some() || profile.time_limit.is_some()
            || smoke_order != tyre_smoke::SmokeOrder::Groups || skid_order != skid_marks::OrderMode::Off
            || ground_skid_pass != ground_skid_pass::Mode::Off || skid_reflectance.is_some()
            || !ground_effect_assets::enabled() || render_fixed_step || capture_orbit_rate.is_some() || eye.is_some() || target.is_some()
            || smoke_ct != smoke_ct_neutral::Mode::Off || smoke_compositor != smoke_compositor::Mode::Off
            || motion_phase_map || motion_phase_profile != smoke_pilot::Profile::Derby120
            || graphics.window_pilot != window_response::Mode::Off || window_sort_current || car_transparent_sort
            || foundation_front != foundation_front::Mode::Off || foundation_backing != foundation_backing::Mode::Off
            || graphics.object_coverage != object_materials::CoverageMode::Off || graphics.double_fence_wire
            || crowd_preview != crowd_preview::Mode::Off || crowd_flash_preview != flash_preview::Mode::Off
            || window_phase_target.is_some() || oit_capacity_target.is_some()
            || temporal_audit_tick.is_some() || temporal_colour_tick.is_some() || window_transition_script.is_some()
            || texture_override_path.is_some() || surface_rgb_override.is_some()
            || (input_settings.device != input::Device::Keyboard
                && (output.is_some() || input_settings.device != input::Device::Auto))
            || crate::dev::var_os("GRID_PERF_TEST").is_some() || crate::dev::var_os("GRID_PERF_TIMING").is_some()
            || diagnostics != settings::Diagnostics::default()
        { return Err("--smoke-boundary grouped-live-derby requires baseline AA1/MSAA4/sky STK Detroit8/sub0 six-lap back-grid 11-STK-AI damage keyboard driving; ordinary SkidOff/Groups and other pilots off; bounded image fixture900/30/350x120/HB500 or unforced ordinary Window only".into()); }
    }
    if smoke_boundary == smoke_boundary::Mode::GroupedDirect
        && (!motion_phase_map || !motion_phase_profile.boundary_order(skid_order)
            || smoke_ct != smoke_ct_neutral::Mode::Off)
    {
        return Err("--smoke-boundary grouped-direct requires the selected exact bounded --motion-phase-map profile/order and --smoke-ct off".into());
    }
    if motion_phase_map && motion_phase_profile == smoke_pilot::Profile::Derby120 {
        let mut diagnostics = settings::diagnostics().clone();
        diagnostics.ground_trace = false; // Existing CPU trace is permitted; no timing claims.
        if graphics.enhanced() || !drive || drive_ticks != Some(900) || render_fps != Some(30)
            || !motion_sequence.is_some_and(|c| c.skid_phase_window())
            || output.is_none() || headless || collision || from_menu || lod != "LOD0_"
            || route.path() != "tracks/usa/detroit/route_8" || route.subroute() != 0
            || player_car.stem() != "stk" || discipline.as_deref() != Some("demolition_derby")
            || !matches!(skid_order, skid_marks::OrderMode::Isolated | skid_marks::OrderMode::GroundFirst) || skid_reflectance.is_some()
            || smoke_order != tyre_smoke::SmokeOrder::Groups || smoke_compositor != smoke_compositor::Mode::Off
            || window_phase_target.is_some() || oit_capacity_target.is_some()
            || temporal_audit_tick.is_some() || temporal_colour_tick.is_some() || window_transition_script.is_some()
            || window_sort_current || car_transparent_sort || graphics.window_pilot != window_response::Mode::Off
            || crate::dev::var_os("GRID_PERF_TEST").is_some() || crate::dev::var_os("GRID_PERF_TIMING").is_some()
            || diagnostics != settings::Diagnostics::default() || !ground_effect_assets::enabled()
            || input_settings.device != input::Device::Keyboard
            || !scripted.throttle.is_finite() || !scripted.steering.is_finite()
            || render_fixed_step || capture_orbit_rate.is_some() || eye.is_some() || target.is_some()
            || graphics.width != 1920 || graphics.height != 1080
        { return Err("--motion-phase-map requires the bounded native baseline Derby stk/Isolated|GroundFirst350,120/fps30/900ticks Groups pilot, no other captures/audits/controls/PERF".into()); }
    }
    if motion_phase_map && motion_phase_profile == smoke_pilot::Profile::BmwIstanbul90 {
        let mut diagnostics = settings::diagnostics().clone();
        diagnostics.ground_trace = false;
        let fixture = smoke_pilot::BmwFixture {
            route:route.path(), subroute:route.subroute(), car:player_car.stem(),
            solo:opponents.is_none() && opponent_cars.is_none() && series.is_none()
                && discipline.is_none() && trial_laps.is_none() && profile.time_limit.is_none() && grid_position.is_none(),
            damage_inputs_off:body_contacts.is_none() && body_events.is_none() && deformation.is_none(),
            handbrake_from, throttle:scripted.throttle, steering:scripted.steering,
        };
        if !motion_phase_profile.bmw_fixture(fixture)
            || !motion_phase_profile.check_capture(motion_sequence,render_fps,drive_ticks)
            || graphics.enhanced() || !drive || output.is_none() || headless || collision || from_menu || lod != "LOD0_"
            || skid_order != skid_marks::OrderMode::Off || skid_reflectance.is_some()
            || smoke_order != tyre_smoke::SmokeOrder::Groups || smoke_compositor != smoke_compositor::Mode::Off
            || smoke_ct != smoke_ct_neutral::Mode::Off || graphics.benchmark_frames.is_some()
            || window_phase_target.is_some() || oit_capacity_target.is_some()
            || temporal_audit_tick.is_some() || temporal_colour_tick.is_some() || window_transition_script.is_some()
            || window_sort_current || car_transparent_sort || graphics.window_pilot != window_response::Mode::Off
            || crate::dev::var_os("GRID_PERF_TEST").is_some() || crate::dev::var_os("GRID_PERF_TIMING").is_some()
            || diagnostics != settings::Diagnostics::default() || !ground_effect_assets::enabled()
            || input_settings.device != input::Device::Keyboard
            || render_fixed_step || capture_orbit_rate.is_some() || eye.is_some() || target.is_some()
            || graphics.width != 1920 || graphics.height != 1080
        { return Err("BMW phase profile requires exact native baseline BMW/Istanbul0 solo practice,450ticks/HB190/motion190,90/fps30/Groups/skidOff/CTOff and no competing audits/controls/PERF".into()); }
    }
    if smoke_order == tyre_smoke::SmokeOrder::Sprites && (graphics.enhanced() || !drive
        || drive_ticks.is_none() || headless || collision || output.is_none() || lod != "LOD0_"
        || smoke_compositor != smoke_compositor::Mode::Off
        || !ground_effect_assets::enabled() || crate::dev::var_os("GRID_PERF_TEST").is_some())
    {
        return Err("--smoke-order sprites requires bounded rendered baseline LOD0 drive, ground effects enabled, smoke compositor off and no GRID_PERF_TEST".into());
    }
    if car_transparent_sort && (!drive || drive_ticks.is_none() || headless || collision
        || output.is_none() || lod != "LOD0_" || graphics.window_pilot != window_response::Mode::Off)
    {
        return Err("--car-transparent-sort requires bounded rendered LOD0 drive with --glass-pilot off".into());
    }
    if let Some(target) = window_phase_target
        && (lod != "LOD0_" || collision || headless || output.is_none() || (!reference && !drive)
            || (drive && drive_ticks.is_none())
            || (!drive && graphics.benchmark_frames.is_none())
            || target.tick().is_some_and(|tick| !drive || drive_ticks.is_none_or(|end| tick > end)))
    {
        return Err("--window-phase-audit requires rendered LOD0 reference with --benchmark-frames or bounded --drive-ticks; tick targets require a drive and must not exceed its limit".into());
    }
    let manual_base_mip_zero = manual_base_mip_zero_admitted(
        manual_window_sort, window_sort_current, cfg!(feature = "dlaa"), &graphics,
    );
    if graphics.window_pilot != window_response::Mode::Off && (!graphics.enhanced() || !graphics.layered_car || !graphics.source_ibl || !player_car.is_default()
        || (drive && drive_ticks.is_none() && !manual_base_mip_zero) || (!drive && !reference)
        || collision || (output.is_none() && !manual_base_mip_zero) || lod != "LOD0_"
        || route.path() != Route::default().path() || matches!(graphics.reflection_mode, 1 | 2)) {
        return Err("--glass-pilot requires rendered reference/bounded enhanced forward Donington Lacetti LOD0/source IBL; only explicit base-mip-zero also admits native1920 DLAA ordinary driving with current window sorting".into());
    }
    if graphics.window_pilot.base_mip() && (!cfg!(feature = "dlaa") || graphics.anti_aliasing != 3
        || !drive || (!manual_base_mip_zero && (drive_ticks.is_none() || output.is_none())) || headless || collision
        || !graphics.enhanced() || !graphics.layered_car || !graphics.source_ibl
        || !player_car.is_default() || route.path() != Route::default().path() || route.subroute() != 0
        || lod != "LOD0_" || matches!(graphics.reflection_mode, 1 | 2) || !window_sort_current
        || graphics.width != 1920 || graphics.height != 1080 || graphics.dlaa_reset_every_frame)
    {
        return Err("glass base-mip modes require native1920x1080 DLAA enhanced forward Donington route_0/sub0 Lacetti LOD0/source IBL, current window sorting and normal history; control requires bounded rendered drive, explicit zero also allows ordinary Window driving".into());
    }
    if graphics.paint_environment > 0. && (!cfg!(feature = "paint-specular") || !graphics.enhanced() || !graphics.layered_car || !graphics.source_ibl || !graphics.source_body_specular || matches!(graphics.reflection_mode, 1 | 2) || !(track || drive) || collision) {
        return Err("--paint-environment requires enhanced forward Donington, source IBL/body-specular and paint-specular feature".into());
    }
    if graphics.dlaa_reset_every_frame && (!cfg!(feature = "dlaa") || graphics.anti_aliasing != 3 || !graphics.enhanced() || !drive || drive_ticks.is_none() || output.is_none()) {
        return Err("--dlaa-history reset-every-frame requires enhanced native DLAA scripted driving with --drive-ticks and --render".into());
    }
    #[cfg(feature = "dlaa")]
    let opaque_conservative_requested = {
        let requested = opaque_conservative_motion::requested()?;
        if crate::dev::var_os("GRID_OPAQUE_REPLAY_AUDIT").is_some()
            && (!requested || temporal_audit_tick != Some(1652) || temporal_colour_tick != Some(1652)
                || graphics.width != 1920 || graphics.height != 1080) {
            return Err("replay fragment audit requires candidate On plus both temporal audits1652 at native1920x1080".into());
        }
        if requested && (!drive || collision || headless || drive_ticks.is_none() || output.is_none()
            || graphics.anti_aliasing != 3 || graphics.thin_motion_antenna
            || matches!(graphics.reflection_mode, 1 | 2)) {
            return Err("shared opaque MV diagnostic requires bounded rendered native DLAA forward driving with old thin-motion off".into());
        }
        requested
    };
    #[cfg(not(feature = "dlaa"))]
    if crate::dev::var_os("GRID_OPAQUE_CONSERVATIVE_MOTION").is_some() || crate::dev::var_os("GRID_OPAQUE_REPLAY_AUDIT").is_some() {
        return Err("shared opaque MV diagnostic requires the dlaa feature".into());
    }
    if graphics.thin_motion_antenna && (!cfg!(feature = "dlaa") || graphics.anti_aliasing != 3 || !graphics.enhanced() || !drive) {
        return Err("--thin-motion antenna requires enhanced driving with native --aa dlaa".into());
    }
    if graphics.ground_edge_pilot {
        println!("graphics_ground_edges mode=atlas-pilot authored=true terrain_u=0.60..0.70 scope=four-audited-atlases default=false");
    }
    if graphics.enhanced() && graphics.layered_car {
        println!("graphics_paint clearcoat={} coat_roughness={} scope=player-paint base_mask=independent authored=true",
            graphics.paint_clearcoat, graphics.paint_coat_roughness);
    }
    // Le Mans 24 Hours: a time-limited race (race type 3) of `time_limit`
    // real seconds (720 in the career [D]) running 24 h of day [V 0x669700];
    // the career events' 8 laps only cap the lap count (docs/LE_MANS.md).
    let race_limit = series
        .as_deref()
        .is_some_and(grid_tools::series::is_le_mans_24)
        .then(|| profile.time_limit.unwrap_or(720.));
    if let Some(limit) = race_limit {
        if !drive || opponents.is_none() {
            return Err("the Le Mans 24 Hours needs --drive and opponents (docs/LE_MANS.md)".into());
        }
        trial_laps.get_or_insert(8);
        println!(
            "drive_le_mans version=1 time_limit={limit} clock_scale={} laps={}",
            grid_tools::time_of_day::clock_scale(limit),
            trial_laps.unwrap_or(8)
        );
    }
    let start_sequence = StartSequence::for_view(&root, &route, drive)?;
    // Narrow route exception only after the complete object diagnostic guard passed.
    // This does not enable enhanced Detroit play or arbitrary AA modes.
    let object_coverage_dlaa = validated_coverage_dlaa;
    // This token validates ALL explicitly selected arms, INCLUDING Off. It is
    // source-context admission only; actual native-view readiness remains required.
    if native_smoke_capture_profile.is_some() && native_smoke_arm.is_none() {return Err("--native-smoke-profile requires explicit --native-smoke-boundary".into());}
    let native_smoke_context = native_smoke_arm.map(|arm| {
        let mut diagnostics = settings::diagnostics().clone();
        diagnostics.ground_trace = false; // Existing CPU evidence only, no timing exemption.
        arm.validate(native_smoke::Context {
            feature_dlaa: cfg!(feature="dlaa"), graphics:&graphics,
            explicit_car:car_chosen, car:player_car.stem(), route:route.path(), subroute:route.subroute(),
            scene:native_smoke::Scene {
                drive, track:track || drive, headless, collision, menu:from_menu, lod:&lod,
                solo:opponents.is_none() && opponent_cars.is_none() && series.is_none() && discipline.is_none()
                    && trial_laps.is_none() && profile.time_limit.is_none() && grid_position.is_none() && career_result.is_none(),
                undamaged:body_contacts.is_none() && body_events.is_none() && deformation.is_none(),
                keyboard:input_settings.device==input::Device::Keyboard,
            },
            clean:native_smoke::Clean {
                explicit_data_dir:native_smoke_data_dir_explicit, loaded_files:profile.loaded_file_count,
                diagnostics_clean:diagnostics==settings::Diagnostics::default(),
                no_perf:crate::dev::var_os("GRID_PERF_TEST").is_none() && crate::dev::var_os("GRID_PERF_TIMING").is_none(),
            },
            capture_profile:native_smoke_capture_profile.unwrap_or_default(),
            capture:native_smoke::Capture {
                image:output.is_some(),native_window:matches!(profile.video_render_height(),render_scale::RenderHeight::Native) && !mobile::enabled(),motion:motion_sequence.is_some(),script_flags:native_smoke_script_flags,ticks:drive_ticks,fps:render_fps,
                exact_window:motion_sequence.is_some_and(|c| c.exact_phase_window(190,90,30,450)),
                handbrake:handbrake_from,throttle:scripted.throttle,steering:scripted.steering,
            },
            exclusions:native_smoke::Exclusions {
                phases_off:ground_skid_pass==ground_skid_pass::Mode::Off && smoke_boundary==smoke_boundary::Mode::Off
                    && skid_order==skid_marks::OrderMode::Off && skid_reflectance.is_none()
                    && smoke_compositor==smoke_compositor::Mode::Off && smoke_ct==smoke_ct_neutral::Mode::Off
                    && !motion_phase_map && motion_phase_profile==smoke_pilot::Profile::Derby120,
                scene_pilots_off:source_lighting_units.is_none() && headlight_lumens.is_none() && source_projector_request.is_none() && foundation_front==foundation_front::Mode::Off && foundation_backing==foundation_backing::Mode::Off
                    && crowd_preview==crowd_preview::Mode::Off && crowd_flash_preview==flash_preview::Mode::Off
                    && graphics.object_coverage==object_materials::CoverageMode::Off && !graphics.double_fence_wire
                    && !source_haze && !reflection_calibration && !include_batches && !audio_check
                    && !nondefault_tone_map && graphics.asphalt_grazing_gain.is_none(),
                camera_off:!render_fixed_step && capture_orbit_rate.is_none() && eye.is_none() && target.is_none(),
                groups_ground:smoke_order==tyre_smoke::SmokeOrder::Groups && ground_effect_assets::enabled(),
                overrides_off:window_phase_target.is_none() && oit_capacity_target.is_none() && temporal_audit_tick.is_none()
                    && temporal_colour_tick.is_none() && temporal_centre.is_none() && window_transition_script.is_none()
                    && !window_sort_current && !car_transparent_sort && texture_override_path.is_none()
                    && surface_rgb_override.is_none() && geometry_pixel.is_none(),
            },
            paint_response_explicit,surface_specular_explicit,
        })
    }).transpose()?;
    let native_smoke_route_admitted=native_smoke_context.is_some_and(|c|c.matches_route(route.path(),route.subroute()));
    // The ordinary source-material mechanism is generic. Its actual package,
    // material, texture and signal receipt checks remain downstream; Off and
    // enabled signals must share the SAME renderer/context admission.
    let shared_material_scene = shared_source_material_scene(&graphics, EnhancedMaterialContext {
        track, drive, collision, headless, reflection_calibration,
    });
    // Retain historical compatibility outside the shared source-material scene;
    // separate optic/glass/asphalt/probe diagnostic guards remain untouched.
    if graphics.enhanced() && !shared_material_scene
        && ((!route.is_default() && !object_coverage_dlaa && !native_smoke_route_admitted)
            || (!player_car.is_default() && !native_smoke_route_admitted))
    {
        return Err("enhanced nondefault scene requires shared layered car/track materials, track/driving rendering and no collision/headless; legacy fixture compatibility is otherwise unchanged".into());
    }
    // The Race Options grid choice (0x5B60F0), seeded like the series grid.
    if let (None, Some(option), Some(n)) = (grid_position, profile.grid_option, opponents) {
        let mut rng = grid_tools::series::Mt::new(series_seed(profile.series_seed).wrapping_add(2));
        grid_position = Some(option.slot(n + 1, |cars| rng.range(0, cars)) + 1);
    }
    if audio_check {
        return engine_sound::check(&root).map(|()| None);
    }
    if graphics.benchmark_frames.is_some() && output.is_none() {
        return Err("--benchmark-frames requires --render for bounded unattended exit".into());
    }
    load_route_lighting(
        &mut graphics,
        &root,
        &route,
        track,
        drive,
        collision,
        headless,
        sun_authored,
        source_haze,
    )?;
    if drive_ticks.is_some_and(|n| n > 72_000) || (drive_ticks.is_some() && !drive) {
        return Err("scripted ticks require --drive and must be <=72000".into());
    }
    if trial_laps.is_some_and(|n| !(1..=99).contains(&n)) || (trial_laps.is_some() && !drive) {
        return Err("time trial requires --drive and 1..99 laps".into());
    }
    // A point-to-point route (Haruna) is one run from its start to its
    // finish: touge events run one lap [D event_track_pool num_laps 1].
    if trial_laps.is_some()
        && grid_tools::lap_progress::load_route(&root, &route)
            .is_ok_and(|p| p.progress.kind == grid_formats::progress::TrackKind::PointToPoint)
    {
        trial_laps = Some(1);
    }
    if (body_contacts.is_some() || body_events.is_some()) && !drive {
        return Err("--body-contacts and --body-events require --drive".into());
    }
    if deformation.is_some() && (!drive || body_contacts.is_none()) {
        return Err("--deformation requires --drive and --body-contacts".into());
    }
    if let Some(side) = online {
        if !drive || trial_laps.is_none() || body_contacts.is_none() || series.is_some() || race_limit.is_some()
            || headless || output.is_some() || career_result.is_some() || discipline.as_deref().is_some_and(|d| d != "race")
        {
            return Err("an online race needs --drive, --time-trial-laps and --body-contacts, in a window, and no series or discipline".into());
        }
        // Two players in the same car; damage needs every table of it.
        opponents = Some(1);
        opponent_cars = Some(vec![player_car.clone()]);
        opponent_names = Some(vec!["Other player".into()]);
        // A driver of the database would put its name over the player's.
        opponent_drivers.clear();
        grid_position = Some(online::Setup::grid_position(side));
        use grid_tools::source_vehicle::assists::mechanical_damage::Damage;
        let damage = deformation.is_some() && body_events.is_some() && driver_aids.damage != Damage::Off;
        deformation = deformation.filter(|_| damage);
        driver_aids.damage = if damage { Damage::Realistic } else { Damage::Off };
    }
    if opponents.is_some_and(|n| !(1..=19).contains(&n))
        || (opponents.is_some() && (!drive || body_contacts.is_none()))
    {
        return Err("--opponents 1..19 requires --drive and --body-contacts".into());
    }
    use grid_tools::virtual_race::Format;
    // A Drift GP runs the player alone; its rivals are virtual (docs/DISCIPLINES.md).
    let drift_format = match discipline.as_deref() {
        None | Some("race") => None,
        Some("drift_battle") if trial_laps.is_some() && opponents.is_some() => Some(Format::DriftBattle),
        Some("drift_battle") => return Err("drift_battle needs laps and opponents (docs/DISCIPLINES.md)".into()),
        Some("drift_grand_prix") if trial_laps.is_some() && opponents.is_none() => Some(Format::DriftGrandPrix),
        Some("drift_grand_prix") => {
            return Err("drift_grand_prix needs laps and no opponents (docs/DISCIPLINES.md)".into());
        }
        // Freestyle drift: the player alone for a time limit, no progress.
        Some("drift_freestyle") if drive && opponents.is_none() => Some(Format::DriftFreestyle),
        Some("drift_freestyle") => {
            return Err("drift_freestyle needs --drive and no opponents (docs/DISCIPLINES.md)".into());
        }
        Some("pro_touge" | "midnight_touge" | "demolition_derby") => None,
        Some(other) => {
            return Err(format!("unknown discipline {other}: race, drift_battle, drift_grand_prix, drift_freestyle, pro_touge, midnight_touge or demolition_derby").into());
        }
    };
    let freestyle = drift_format == Some(Format::DriftFreestyle);
    let touge = touge_event::Format::from_discipline(discipline.as_deref());
    // Demolition Derby: a lap race of the field with disqualification
    // (docs/DEMOLITION_DERBY.md).
    let demolition = discipline.as_deref() == Some("demolition_derby");
    if demolition && (opponents.is_none() || trial_laps.is_none()) {
        return Err("demolition_derby needs laps and opponents (docs/DEMOLITION_DERBY.md)".into());
    }
    // The AI config section of the event's format [D ai_driver_config.xml;
    // I: sections are named by format, F290].
    let ai_format = if demolition {
        Some("single_demolition_race")
    } else if touge.is_some() {
        discipline.as_deref()
    } else {
        drift_format.and_then(|f| (f == Format::DriftBattle).then_some("drift_battle"))
    };
    if touge.is_some() && (opponents != Some(1) || !drive) {
        return Err("Touge needs --drive and one opponent (docs/TOUGE.md)".into());
    }
    if freestyle {
        // [V] drift_freestyle ignores race progress (Route::ignoring_progress);
        // the event is one timed run that ends at its time limit.
        route = route.ignoring_progress();
        trial_laps = Some(1);
    }
    // [V] only the drift formats keep the close-drift flags (Route::with_drift_flags).
    if drift_format.is_some() {
        route = route.with_drift_flags();
    }
    if let Some(position) = grid_position
        && !opponents.is_some_and(|n| (1..=n + 1).contains(&position))
    {
        return Err("--grid-position needs --opponents and 1..opponents+1".into());
    }
    // The player's grid slot; the opponents fill the remaining slots in order.
    let player_slot = grid_position.map_or(0, |p| p - 1);
    let contacts = body_contacts
        .map(|source| source.bytes(&root, "CD01"))
        .transpose()?;
    if !scripted.throttle.is_finite()
        || !(0. ..=1.).contains(&scripted.throttle)
        || !scripted.steering.is_finite()
        || !(-1. ..=1.).contains(&scripted.steering)
    {
        return Err("invalid scripted controls".into());
    }
    let trial_mode = {
        use grid_tools::time_trial::Mode;
        if deformation.is_some() {
            Mode::Deformation
        } else if body_events.is_some() {
            Mode::Events
        } else if contacts.is_some() {
            Mode::Body
        } else {
            Mode::Wheels
        }
    };
    let deformation = deformation
        .map(|source| source.bytes(&root, "DF01"))
        .transpose()?;
    let mut drive_input = None;
    // Phone controls (P11): `None` when off, else the tilt settings (if any).
    let mut drive_touch: Option<touch_controls::Setup> = None;
    let mut touge_run = None;
    // The drivers with rules of their own, for the race and the drift event.
    let ai_race = grid_tools::ai_difficulty::Race {
        event: profile.career_event,
        format: ai_format.unwrap_or("single_race"),
        no_team: profile.career_rules.is_some_and(|rules| rules.no_team),
    };
    // The race manager's rules (docs/AI_MISTAKES_PACING_RESEARCH.md §2).
    let rules = profile.career_rules.unwrap_or_default();
    let race_kind = if rules.first_race() {
        grid_tools::ai_pacing::Kind::FirstRace
    } else if rules.test_drive() {
        grid_tools::ai_pacing::Kind::TestDrive
    } else if race_limit.is_some() {
        grid_tools::ai_pacing::Kind::LeMans24
    } else {
        grid_tools::ai_pacing::Kind::Race
    };
    let manager_rules = grid_tools::ai_pacing::rules_name(race_kind, ai_format);
    if drive && opponents.is_some() {
        println!("drive_race_manager version=1 rules={manager_rules}");
    }
    let ai_specials = grid_tools::ai_teams::Specials::load(
        &root,
        ai_race,
        &opponent_drivers,
        profile.teammate,
    )?;
    let online = online
        .map(|side| {
            let events = body_events.as_ref().map(|source| source.bytes(&root, "BP01")).transpose()?;
            let tables = [contacts.as_deref().unwrap_or_default(), events.as_deref().unwrap_or_default()];
            online::note(online::Setup::new(side, &root, &route, &player_car, trial_laps.unwrap_or(1), &driver_aids, &tables), from_menu)
                .map(|setup| setup.named(profile.player_name.as_deref()).heated(profile.heat))
        })
        .transpose()?;
    let mut online = online
        .map(|setup| {
            // The other side has a mod's livery only by chance: it sees the plain car.
            let shipped = use_hero || player_livery < livery_count(&root, &player_car);
            let team = profile.team_livery.clone().filter(|_| shipped && !use_hero && team_livery::available(&root, &player_car));
            let livery = if shipped { player_livery } else { 0 };
            let look = online::Look { livery, hero: use_hero, team, number: graphics.player_race_number };
            online::note(online::Online::open(setup.dressed(&look).agreed(from_menu, profile.online_guest)), from_menu)
        })
        .transpose()?;
    // Before anything is loaded: the other car's paint is part of the scene.
    let other_look = online.as_mut().map(|online| online::note(online.meet(), from_menu)).transpose()?;
    // The team-mate of a career has no place in an online race.
    let teammate = profile.teammate.filter(|_| other_look.is_none());
    let mut driving = if drive {
        let _memory_tag = mem_report::enter(mem_report::Tag::Physics);
        track = true;
        reference = true;
        collision = false;
        start_view = true;
        // The device class decides assisted steering (record +0x33 -> +E6C).
        Some(start_driving(
            &root,
            &route,
            &player_car,
            &opponent_cars,
            &opponent_names,
            &input_settings,
            driver_aids,
            &ai_settings,
            &ai_characteristics,
            &opponent_drivers,
            teammate,
            ai_race,
            &ai_specials,
            ai_format,
            &body_events,
            &contacts,
            &deformation,
            opponents,
            trial_laps,
            race_limit,
            profile.heat,
            demolition,
            manager_rules,
            touge,
            smoke_boundary,
            player_slot,
            drive_ticks,
            scripted,
            handbrake_from,
            &mut drive_input,
            &mut drive_touch,
            &mut touge_run,
        )?)
    } else {
        None
    };
    let online_race = online.is_some();
    if let Some((online, driving)) = online.zip(driving.as_mut()) {
        online::soften_hits(driving);
        if let Some(field) = &mut driving.opponents {
            field.online = Some(online);
        }
    }
    if lod != "LOD0_" && lod != "LOD1_" {
        return Err("unsupported LOD selection".into());
    }
    let output = output
        .map(|path| -> Result<PathBuf, Box<dyn std::error::Error>> {
            if path.extension().is_none_or(|ext| ext != "png") {
                return Err("render output must be PNG".into());
            }
            let parent = path
                .parent()
                .ok_or("output needs a parent directory")?
                .canonicalize()?;
            if !parent.starts_with(settings::data_dir().canonicalize()?) {
                return Err("game-derived renders must stay under the data dir (local/)".into());
            }
            let result = parent.join(path.file_name().ok_or("missing output filename")?);
            if result.exists() {
                return Err("refusing to overwrite an existing render".into());
            }
            Ok(result)
        })
        .transpose()?;
    // A window the player sees (not an offscreen capture or headless run).
    let windowed = output.is_none() && !headless;
    // A race a launcher starts returns to the event menu when it is left
    // (results Continue, Retire, Exit), as the original returns to its
    // front end; not for scripted checks unless the menu loop is driven
    // (GRID_MENU_AUTO, tools/menu_loop_smoke.ps1).
    let to_menu = drive
        && windowed
        && !from_menu
        && career_result.is_none()
        && profile.event_menu != Some(false)
        && (drive_ticks.is_none() || crate::dev::var_os("GRID_MENU_AUTO").is_some());
    let parity_pose = crate::dev::var_os("GRID_ORDINARY_PARITY_POSE")
        .map(|path| {
            if !reference || !track || drive || headless || collision || output.is_none()
                || eye.is_none() || target.is_none()
            {
                return Err("matched parity pose requires an offscreen track reference".into());
            }
            ordinary_parity_pose::Fixture::read(std::path::Path::new(&path))
        })
        .transpose()?;
    if eye.is_some() != target.is_some() {
        return Err("provide both --camera and --look-at".into());
    }
    if start_view && !track {
        return Err("start view requires a track scene".into());
    }
    // Same indices as Field::car_model, including a slot for a custom player.
    let mut livery_origins = vec![None];
    let (mut car, route_cloth) = if collision {
        let _memory_tag = mem_report::enter(mem_report::Tag::Track);
        (
            load_collision(&root, &route)?,
            route_cloth_cache::Loaded::default(),
        )
    } else {
        let _memory_tag = mem_report::enter(mem_report::Tag::Track);
        load_with_livery(&root, &route, (&player_car, &player_livery_package), &lod, track, include_batches)?
    };
    // Distinct car models of the field (0 = the player's) and each car's model.
    let mut field = Field {
        models: vec![player_car.clone()],
        car_model: vec![0],
    };
    if let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref()) {
        for runtime in &opponents.multi.cars[1..] {
            let m = match field.models.iter().position(|c| c == runtime.car()) {
                Some(m) => m,
                None => {
                    field.models.push(runtime.car().clone());
                    field.models.len() - 1
                }
            };
            field.car_model.push(m);
        }
    }
    if source_lighting_units.is_some() {
        let linear_fill = crate::dev::var("GRID_BASELINE_FILL").map_or(true, |v| v == "linear");
        source_light_trial::validate_context(drive, reference, headless, collision, (output.is_some() && track, drive_ticks), &graphics, linear_fill)?;
    }
    #[cfg(feature = "source-projector")]
    let mut source_projector_preparation = if source_projector_request.is_some() {
        // source_lighting_units is required above, so its full context validator
        // has just admitted bounded actual live baseline reference driving.
        Some((headlight_frame::Preparation::load(&root, &field.models, &field.car_model)?, source_projector::load_cookie(&root, &route)?.0))
    } else {None};
    // Night routes: street lights and car beams (docs/NIGHT_LIGHTS.md). The
    // research projector pilots replace the beams, so they exclude the pass.
    // GRID_NIGHT_LIGHTS=off leaves the pass out for matched before/after renders;
    // =force runs it as on a forced-night route on any track route without its
    // own night mode, a diagnostic fixture for the night-only paths (the sun,
    // sky and shadows keep the route's own lighting).
    let night_switch = crate::dev::var("GRID_NIGHT_LIGHTS").ok();
    let night_off = night_switch.as_deref() == Some("off");
    let night_force = night_switch.as_deref() == Some("force");
    // Resolve the track switch before registering the shadow passes or
    // spawning the sun. Contact AO and planar reflections are independent.
    if track && !collision && !headless && !track_sun_shadows(&root, &route) {
        println!("track_shadows source=lod_overrides.xml enabled=false");
        graphics.shadow_quality = shadow_layout::Quality::Off;
    }
    let track_light_mode = (track && !collision)
        .then(|| grid_tools::time_of_day::Mode::for_route(&root, &route).ok())
        .flatten();
    let night_mode = if !headless && !night_off && source_projector_request.is_none() && headlight_lumens.is_none() {
        match track_light_mode {
            Some(mode) if mode != grid_tools::time_of_day::Mode::None => mode,
            Some(_) if night_force => grid_tools::time_of_day::Mode::ForcedNight,
            _ => grid_tools::time_of_day::Mode::None,
        }
    } else {
        grid_tools::time_of_day::Mode::None
    };
    let mut night_preparation = if night_mode != grid_tools::time_of_day::Mode::None && reference && !field.models.is_empty() {
        // A static scene draws model 0 only.
        let loaded = if driving.is_some() {
            headlight_frame::Preparation::load(&root, &field.models, &field.car_model)
        } else {
            headlight_frame::Preparation::load(&root, &field.models[..1], &[0])
        };
        loaded.inspect_err(|error| eprintln!("night_lights headlights skipped: {error}")).ok()
    } else { None };
    let mut headlight_preparation = if let Some(lumens) = headlight_lumens {
        if !drive || !reference || headless || collision || output.is_none()
            || !drive_ticks.is_some_and(|n| (1..=1800).contains(&n)) {
            return Err("headlight pilot requires bounded live reference driving render (1..1800 ticks)".into());
        }
        Some(headlight_pilot::Preparation::load(&root, &field.models, &field.car_model, lumens)?)
    } else { None };
    if track && !collision {
        append_route_split(&root, &route, &player_car, &mut car)?;
    }
    if track && !collision && graphics.source_land {
        append_land(&root, &route, &player_car, &mut car)?;
    }
    if let Some(config) = &mut graphics_audit_cfg {
        config.points = graphics_audit_points;
        if !track || collision || drive || output.is_none() {
            return Err("--graphics-audit requires an offscreen --render of a track scene without driving".into());
        }
        graphics_audit::materials_report(&root, &route, &car.parts, &car.bindings, &car.textures, config)?;
        if let Some(rays) = crate::dev::var_os("GRID_GRAPHICS_AUDIT_RAYS") {
            graphics_audit::ray_report(&root, &route, &car.parts, Path::new(&rays), graphics.width, graphics.height)?;
        }
    }
    if let Some(out) = &float_audit_out {
        if !track || collision {
            return Err("--float-audit requires a track scene".into());
        }
        return float_audit::run(&root, &route, &car.parts, &car.bindings, &car.textures, out).map(|()| None);
    }
    let mut tree_cards = tree_cards::Cards::default();
    // After the audit, which covers the track's own placements; the forest
    // is drawn on every preset (it was an enhanced-only pilot before).
    if track && !collision && graphics.source_trees {
        match source_trees::append(&root, &route, &mut car, &graphics) {
            Ok(cards) => tree_cards = cards,
            // A mod's forest placements (Dirt 3's route trees.bin) may use a
            // layout the reader does not take; the track draws without them.
            Err(error)
                if scene_load::mod_supplied(&root, &[route.track_file("trees.pssg"), route.file("trees.bin")]) =>
            {
                println!("source_trees skipped=mod_placements error={error}");
            }
            Err(error) => return Err(error),
        }
    }
    let anchor = if let Some(driving) = &driving {
        Some(Mat4::from_cols_array(&driving.runtime.pose()))
    } else if let Some(fixture) = &parity_pose {
        Some(fixture.vehicle)
    } else if let Some(team) = &garage_team {
        Some(garage_cars::parked(&root, &route, &team.car, "slot_00")?)
    } else if reference || start_view {
        Some(grid_slot(&root, &route, "slot_00")?)
    } else {
        None
    };
    let mut cockpit = None;
    let mut exterior_drivers = None;
    let mut vehicle_shadow_fit = None;
    let opponent_count = driving.as_ref().and_then(|d| d.opponents.as_ref())
        .map_or(0, |o| o.multi.cars.len().saturating_sub(1));
    let opponent_livery_indices: Vec<_> = (1..=opponent_count).map(|k| {
        let model = &field.models[field.car_model[k]];
        if let Some(look) = &other_look {
            return if look.livery < livery_count(&root, model) { look.livery } else { 0 };
        }
        opponent_livery(&root, model, &series_liveries, k, (&player_car, player_livery))
    }).collect();
    let other_hero = other_look.as_ref().filter(|look| look.hero).map(|_| car_load::hero_livery(&player_car))
        .filter(|package| grid_formats::game_fs::is_file(root.join(package)));
    let race_cars = driving.as_ref().and_then(|d| d.opponents.as_ref()).map_or(1, |o| o.race_cars());
    let player_livery_key = if use_hero {
        format!("{}_hero", player_car.stem())
    } else {
        format!("{}_{player_livery:02}", player_car.stem())
    };
    let mut result_liveries: Vec<_> = std::iter::once(player_livery_key)
        .chain(opponent_livery_indices.iter().enumerate().map(|(i, index)| {
            let model = &field.models[field.car_model[i + 1]];
            // Civilian traffic wears the `_user` rows of `civilian_traffic`: the art of 00, a suit of its own.
            if i + 1 >= race_cars { return format!("{}_user", model.stem()); }
            if other_hero.is_some() { return format!("{}_hero", model.stem()); }
            format!("{}_{index:02}", model.stem())
        })).collect();
    if reference || garage_car {
        let model = if let Some(driving) = &driving {
            model_offset(&driving.runtime)
        } else {
            anchor.unwrap()
        };
        let cars_tag = mem_report::enter(mem_report::Tag::Cars);
        let exterior = append_car(&root, &lod, &mut car, model, &player_car, 0, Some(&player_livery_package))?;
        drop(cars_tag);
        if player_livery != 0 || use_hero {
            println!("player_livery_loaded package={player_livery_package}");
        }
        vehicle_shadow_fit = Some(shadow_layout::VehicleFit { exterior: exterior.union, anchor: model });
        if let Some(p) = &mut headlight_preparation { p.retain_anchor(0, model)?; }
        if let Some(p) = &mut night_preparation {
            p.retain_anchor(0, if driving.is_some() { model } else { Mat4::IDENTITY })?;
        }
        #[cfg(feature = "source-projector")]
        if let Some((p,_)) = &mut source_projector_preparation {p.retain_anchor(0,model)?;}
        // A mod's livery has no suit of its own and keeps 00's.
        let suit_livery = if player_livery < livery_count(&root, &player_car) { player_livery } else { 0 };
        let focus_suit = if use_hero {
            format!("{}_hero", player_car.stem())
        } else {
            format!("{}_{suit_livery:02}", player_car.stem())
        };
        // The cockpit of the player only (0x6138D0), when driving.
        if driving.is_some() {
            let opponents = driving.as_ref().and_then(|d| d.opponents.as_ref()).map_or(&[][..], |o| &o.multi.cars[1..]);
            let stems: Vec<&str> = (1..=opponents.len()).map(|k| field.models[field.car_model[k]].stem()).collect();
            // Each car's suit from its livery (docs/COCKPIT.md "Suit tint").
            let liveries: Vec<String> = std::iter::once(focus_suit)
                .chain(result_liveries.iter().skip(1).cloned())
                .collect();
            let suits = suit::read(&root, &liveries).unwrap_or_else(|error| {
                eprintln!("driver suits skipped: {error}");
                vec![None; liveries.len()]
            });
            println!(
                "driver_suits liveries={liveries:?} tinted={}",
                suits.iter().filter(|s| s.is_some()).count()
            );
            match cockpit::append(&root, player_car.stem(), &mut car, model, suits[0].as_ref(), &exterior) {
                Ok(c) => cockpit = Some(c),
                Err(error) => eprintln!("cockpit skipped: {error}"),
            }
            // The drivers seen from outside, the opponents' included.
            let offsets: Vec<Mat4> = opponents.iter().map(model_offset).collect();
            match exterior_driver::prepare(&root, &stems, &offsets, suits, graphics.options.driver_quality) {
                Ok(p) => exterior_drivers = p,
                Err(error) => eprintln!("exterior drivers skipped: {error}"),
            }
        } else if !garage_car {
            let suit = match suit::read(&root, &[focus_suit]) {
                Ok(suits) => suits.into_iter().next().flatten(),
                Err(error) => {
                    eprintln!("driver suit skipped: {error}");
                    None
                }
            };
            match exterior_driver::prepare_viewer(&root, player_car.stem(), model, suit) {
                Ok(p) => exterior_drivers = p,
                Err(error) => eprintln!("exterior viewer driver skipped: {error}"),
            }
        }
        if let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref()) {
            // Other models are placed by the first opponent that drives them.
            for (m, model) in field.models.iter().enumerate().skip(1) {
                let k = field.car_model.iter().position(|&c| c == m).unwrap();
                let append_anchor = model_offset(&opponents.multi.cars[k]);
                let cars_tag = mem_report::enter(mem_report::Tag::Cars);
                append_car(&root, &lod, &mut car, append_anchor, model, m, None)?;
                drop(cars_tag);
                if let Some(p) = &mut headlight_preparation { p.retain_anchor(m, append_anchor)?; }
                if let Some(p) = &mut night_preparation { p.retain_anchor(m, append_anchor)?; }
                #[cfg(feature = "source-projector")]
                if let Some((p,_)) = &mut source_projector_preparation {p.retain_anchor(m,append_anchor)?;}
            }
            // Each opponent wears its own shipped livery (01, 02, ...); the player keeps 00.
            for (i, &index) in opponent_livery_indices.iter().enumerate() {
                let m = field.car_model[i + 1];
                let model = &field.models[m];
                if let Some(package) = &other_hero {
                    car.liveries.push(car_load::load_livery_package(&root, package, m)?);
                    livery_origins.push(None);
                    continue;
                }
                let high = load_livery(&root, model, m, index)?;
                livery_origins.push(car_load::LiveryOrigin::installed(&root, model, Some(m), index, &high));
                car.liveries.push(high);
            }
            println!(
                "drive_opponent_liveries count={} models={}",
                car.liveries.len(),
                field
                    .models
                    .iter()
                    .map(CarModel::stem)
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
    // A career Drift GP stages the rival its profile names (its last field
    // driver); a Race Day one takes the free-race field's.
    let drift_gp_start = windowed && !cfg!(target_os = "android") && from_menu
        && drift_format == Some(Format::DriftGrandPrix);
    let named_rival = match profile.drift_rival_car.as_deref().map(CarModel::new) {
        Some(Ok(car)) => Some(race_start::drift_stage::Named {
            car,
            livery: profile.drift_rival_livery.unwrap_or(0),
            driver: opponent_drivers.last().copied().flatten(),
        }),
        Some(Err(error)) => {
            warn!("drift_rival_car ignored: {error}");
            None
        }
        None => None,
    };
    let race_day_solo_drift = from_menu && career_result.is_none() && profile.drift_rivals.is_none();
    let drift_seed = series_seed(profile.series_seed);
    let free_drift_field = drift_format
        .filter(|format| matches!(format, Format::DriftGrandPrix | Format::DriftFreestyle))
        .filter(|_| race_day_solo_drift || (drift_gp_start && named_rival.is_none()))
        .and_then(|format| {
            drift_event::FreeRaceField::load(&root, format, &route, &player_car, drift_seed)
                .map_err(|error| warn!("Solo drift field unavailable for {}: {error}", route.path()))
                .ok()
        });
    let virtual_driver_ids: Option<Vec<_>> = free_drift_field.as_ref().filter(|_| race_day_solo_drift)
        .map(|field| {
            result_liveries.extend(field.opponents.iter().map(|opponent| opponent.livery.clone()));
            field.opponents.iter().map(|opponent| opponent.driver).collect()
        });
    let drift_stage = driving.as_ref().filter(|_| drift_gp_start).and_then(|driving| {
        race_start::drift_stage::prepare(
            &root, &route, &driving.runtime, (&mut car, &mut field, &lod),
            drift_seed, (named_rival, free_drift_field.as_ref().map_or(&[], |field| field.opponents.as_slice())),
        ).unwrap_or_else(|error| {
            warn!("Drift GP stage unavailable for {}: {error}", route.path());
            None
        })
    });
    // A knockout's later rivals stand by, so that its next match starts without
    // loading (next_match).
    let mut later_stages = Vec::new();
    for (model, livery, driver) in profile.drift_later_rivals.iter().filter(|_| drift_stage.is_some()) {
        let Some(driving) = &driving else { break };
        let named = CarModel::new(model).map(|car| race_start::drift_stage::Named { car, livery: *livery, driver: (*driver > 0).then_some(*driver) });
        let stage = named.and_then(|named| race_start::drift_stage::prepare(
            &root, &route, &driving.runtime, (&mut car, &mut field, &lod), drift_seed, (Some(named), &[]),
        ));
        match stage {
            Ok(stage) => later_stages.extend(stage),
            // Without this one the matches after it load like any race.
            Err(error) => {
                warn!("The rival {model} of a later match is unavailable: {error}");
                break;
            }
        }
    }
    if !use_hero && (reference || garage_car || !car.track) {
        livery_origins[0] = car_load::LiveryOrigin::installed(
            &root, &player_car, car.track.then_some(0), player_livery, &car.textures,
        );
    }
    let race_day_player_team = from_menu && career_result.is_none()
        && (drift_format.is_some() || touge.is_some() || demolition || !car_classes.is_empty());
    // The career team's livery (docs/TEAM_LIVERY.md) on the player and the team-mate; a model
    // without a livery_user package, or a failed composite, keeps the shipped livery.
    // Whether the player wears the team's user livery: the original carries
    // an owned car's wear only for a `_user` livery (0x60F950, row 144).
    let mut user_livery = false;
    let mut team_painted = Vec::new();
    if let Some(design) = &profile.team_livery {
        // A mod livery the player chose for the car (docs/MODS.md section 5) stays on the player.
        let paint_player = !use_hero && player_livery < livery_count(&root, &player_car);
        match team_livery::apply(&root, &field.models, &field.car_model, &mut car, teammate, paint_player, design) {
            Ok(painted) => {
                user_livery = paint_player && team_livery::available(&root, &field.models[0]);
                if user_livery {
                    result_liveries[0] = format!("{}_user", player_car.stem());
                }
                println!("team_livery_applied cars={}", painted.len());
                team_painted = painted;
            }
            Err(error) => eprintln!("team livery skipped: {error}"),
        }
    }
    if let Some(design) = other_look.as_ref().and_then(|look| look.team.as_ref()) {
        match team_livery::apply(&root, &field.models, &field.car_model, &mut car, Some(1), false, design) {
            Ok(painted) if !painted.is_empty() => {
                result_liveries[1] = format!("{}_user", player_car.stem());
                livery_origins[1] = None;
            }
            Ok(_) => {}
            Err(error) => eprintln!("the other player's team livery skipped: {error}"),
        }
    }
    if let Some(team) = &garage_team {
        if let Err(error) = team.paint_player(&root, &mut car) {
            eprintln!("garage team livery skipped: {error}");
        }
        livery_origins[0] = None;
        match team.park_mate(&root, &route, &lod, &mut car, &mut field) {
            Ok(mate) => println!("garage_cars car={} team_mate={mate}", team.car.stem()),
            Err(error) => eprintln!("garage team-mate's car skipped: {error}"),
        }
    }
    let mut driving = driving;
    if freestyle && profile.reset_to_start && let Some(driving) = &mut driving {
        driving.reset_tracker =
            grid_tools::source_vehicle::player_reset::ResetLine::start_place(&root, &route)?;
    }
    // The owned car's carried dirt starts each run of the race (0x5F87A0 →
    // 0x656F80 when the cars load; docs/CAREER_DAMAGE_CARRY.md).
    if let Some(dirt) = profile.career_dirt.filter(|_| user_livery) {
        for runtime in driving.iter_mut().map(|d| &mut d.runtime).chain(touge_run.iter_mut().map(|r| &mut r.runtime)) {
            runtime.set_start_dirt(dirt);
        }
        println!("drive_career_dirt start={dirt}");
    }
    // The owned car's carried dents and broken parts (0x656F80 →
    // `car_apply_damage_snapshot` 0x63D380 when the cars load, with no
    // livery test [D]). A race without the deformation body ignores it,
    // as 0x63D380 does when the body is inactive.
    if let Some(snapshot) = &profile.career_damage {
        let mut applied = 0;
        let runs = driving
            .iter_mut()
            .map(|d| (&mut d.runtime, &mut d.geometry))
            .chain(touge_run.iter_mut().map(|r| (&mut r.runtime, &mut r.geometry)));
        for (runtime, geometry) in runs {
            if let Some(geometry) = geometry.as_mut().filter(|_| runtime.deformation_enabled) {
                runtime.apply_deformation_snapshot(snapshot, geometry)?;
                applied += 1;
            }
        }
        println!("drive_career_damage applied={applied}");
    }
    let texture_override_keys = if let Some(path) = texture_override_path {
        if !graphics.enhanced() {
            return Err("texture overrides require enhanced graphics".into());
        }
        let used = car
            .parts
            .iter()
            .filter(|p| {
                !p.matrices.is_empty()
                    && (!car.track
                        || p.material.starts_with("objects/")
                        || part_model(&p.material).is_some())
            })
            .filter_map(|p| car.bindings.get(&p.material).cloned())
            .collect();
        let applied = texture_overrides::apply(&path, &mut car.textures, &used)?;
        geometry_ray::describe_texture_usage(&car, &applied);
        Some(applied)
    } else { None };
    if user_livery {
        livery_origins[0] = None;
    }
    if let Some(keys) = &texture_override_keys && let Some(origin) = &mut livery_origins[0] {
        origin.exclude_overrides(keys);
    }
    if garage_team.is_none() && (graphics.source_race_numbers || graphics.player_race_number.is_some()) {
        let race = car_numbers::Race {
            liveries: &result_liveries,
            manual: graphics.player_race_number,
            source: graphics.source_race_numbers,
            team: profile.team_livery.as_ref().and_then(|design| design.number),
            painted: team_painted,
            mate: teammate.filter(|mate| *mate > 0),
            other: other_look.as_ref().map(|look| car_numbers::Other {
                manual: look.number,
                team: look.team.as_ref().and_then(|design| design.number),
            }),
            staged: drift_stage.iter().chain(&later_stages).map(|stage| (stage.rival_livery.as_str(), stage.rival_model)).collect(),
        };
        match car_numbers::apply(&root, &field, &mut car, &race, &mut livery_origins) {
            Ok(cars) => println!("car_race_numbers cars={cars}"),
            Err(error) => eprintln!("race numbers skipped: {error}"),
        }
    }
    #[cfg(feature = "paint-specular")]
    let body_specular = if graphics.source_body_specular {
        if !graphics.enhanced() { return Err("body specular pilot requires enhanced graphics".into()); }
        body_specular::prepare(&car, &field, graphics.white_body_specular)?
    } else { body_specular::Prepared::default() };
    let body_occlusion = if graphics.source_body_occlusion {
        if !graphics.enhanced() { return Err("body occlusion pilot requires enhanced graphics".into()); }
        body_occlusion::prepare(&car, &field)?
    } else { body_occlusion::Prepared::default() };
    // The track's static map is drawn with the track, as the water's cubes;
    // the opt-in local probe and the paint pilot replace it. A race that names
    // no level takes the adapter's default there (owner, 7 December 2026),
    // and none elsewhere; a headless run has no adapter and keeps the map.
    let track_cube = track
        && !collision
        && graphics.source_land
        && graphics.reflection_mode != 3
        && graphics.paint_environment <= 0.;
    let car_reflections_level = match graphics.car_reflections {
        None if !track_cube => car_reflections::Level::Off,
        None if headless => car_reflections::Level::Static,
        None => car_reflections::Level::automatic(),
        Some(car_reflections::Level::Static) if !track_cube => car_reflections::Level::Off,
        Some(level) => level,
    };
    let mut orbit = if track {
        Orbit {
            yaw: -0.4,
            pitch: 0.85,
            distance: car.radius * 2.4,
            target: car.center,
            scale: car.radius,
        }
    } else {
        Orbit {
            yaw: -0.75,
            pitch: 0.25,
            distance: 7.0,
            target: Vec3::new(0., 0.65, 0.),
            scale: 3.0,
        }
    };
    if start_view || reference {
        let anchor = anchor.unwrap();
        let at = anchor.transform_point3(Vec3::new(0., 1.0, 0.));
        let position = anchor.transform_point3(Vec3::new(-8., 6., -12.));
        let offset = position - at;
        orbit = Orbit {
            yaw: offset.x.atan2(offset.z),
            pitch: (offset.y / offset.length()).asin(),
            distance: offset.length(),
            target: at,
            scale: 6.0,
        };
    }
    if let (Some(position), Some(at)) = (eye, target) {
        let offset = position - at;
        if offset.length() < 0.1 {
            return Err("camera and target too close".into());
        }
        orbit = Orbit {
            yaw: offset.x.atan2(offset.z),
            pitch: (offset.y / offset.length()).asin(),
            distance: offset.length(),
            target: at,
            scale: (offset.length() / 2.).max(1.),
        };
    }
    if let Some(pixel) = geometry_pixel {
        let size = Vec2::new(graphics.width as f32, graphics.height as f32);
        if pixel.x >= size.x || pixel.y >= size.y {
            return Err("geometry pixel exceeds resolution".into());
        }
        geometry_ray::audit(&car, camera_transform(&orbit), size, pixel);
        return Ok(None);
    }
    if (render_fixed_step || render_fps.is_some() || capture_orbit_rate.is_some() || motion_sequence.is_some())
        && (!drive || output.is_none())
    {
        return Err("fixed-step/motion-orbit diagnostics require --drive and --render".into());
    }
    if graphics.capture_timeout_seconds.is_some() && output.is_none() {
        return Err("--capture-timeout requires --render".into());
    }
    if render_fixed_step && render_fps.is_some() {
        return Err("choose --render-fixed-step or --render-fps, not both".into());
    }
    if let Some(pixel) = temporal_centre
        && ((temporal_audit_tick.is_none() && temporal_colour_tick.is_none())
            || pixel.x >= graphics.width as f32 || pixel.y >= graphics.height as f32)
    {
        return Err("--temporal-centre requires an audit and a pixel inside the render resolution".into());
    }
    if temporal_pair
        && (!cfg!(feature = "dlaa")
            || temporal_audit_tick.is_none()
            || temporal_audit_tick != temporal_colour_tick
            || temporal_centre.is_none()
            || graphics.anti_aliasing != 3
            || graphics.dlaa_reset_every_frame
            || crate::dev::var_os("GRID_OPAQUE_CONSERVATIVE_MOTION").is_some())
    {
        return Err("consecutive audit needs same raw/HDR tick, explicit ROI centre, normal-history native DLAA and no conservative replay".into());
    }
    let temporal_audit_directory = if let Some(tick) = temporal_audit_tick {
        if !drive || !graphics.enhanced() || output.is_none() || render_fps.is_none()
            || drive_ticks.is_none_or(|end| tick.checked_add(8).is_none_or(|n| n > end))
            || settings::diagnostics().replay_capture.is_some()
            || settings::diagnostics().flashback_capture.is_some()
        {
            return Err("temporal audit needs enhanced live --drive, --render-fps, --render and eight ticks of headroom".into());
        }
        let path = output.as_ref().unwrap();
        Some(path.with_file_name(format!("{}-temporal", path.file_stem().ok_or("audit output stem absent")?.to_string_lossy())))
    } else { None };
    let temporal_colour_directory = if let Some(tick) = temporal_colour_tick {
        if !cfg!(feature = "dlaa") || graphics.anti_aliasing != 3 || !drive || !graphics.enhanced() || output.is_none() || render_fps.is_none() || collision
            || drive_ticks.is_none_or(|end| tick.checked_add(8).is_none_or(|n| n > end))
            || settings::diagnostics().replay_capture.is_some() || settings::diagnostics().flashback_capture.is_some()
        { return Err("temporal colour audit needs enhanced native DLAA live --drive, --render-fps, --render and eight ticks of headroom".into()); }
        let path=output.as_ref().unwrap();
        Some(path.with_file_name(format!("{}-colour",path.file_stem().ok_or("colour output stem absent")?.to_string_lossy())))
    } else {None};
    #[cfg(not(feature = "dlaa"))]
    let _ = temporal_colour_directory;
    let mut app = App::new();
    if derby_endpoint { app.insert_resource(DerbyEndpointReceipt); }
    app.insert_resource(start_sequence.clone());
    if let Some(keys) = texture_override_keys { app.insert_resource(texture_overrides::Active(keys)); }
    if let Some(rate) = capture_orbit_rate {
        app.insert_resource(free_look::CaptureOrbitRate(rate));
    }
    if let Some(laps) = trial_laps {
        // Races with opponents never write the solo time-trial best times.
        let race = driving.as_ref().is_some_and(|d| d.opponents.is_some());
        // The private best-time file is keyed to the default route and car.
        let mut trial = time_trial::Trial::new(
            laps,
            trial_mode,
            output.is_none() && !race && route.is_default() && player_car.is_default(),
        )?;
        trial.race = race;
        // Races and the solo drift events (Drift GP, freestyle) use the shipped
        // start-light sequence time: every race start, the drift ones included,
        // runs the flow's `startseq` state [D flow.bin, docs/DISCIPLINES.md §7].
        if race || drift_format.is_some() {
            trial.state = grid_tools::time_trial::State::new(
                laps,
                f64::from(grid_tools::source_vehicle::DELTA),
                start_sequence.seconds,
            )?;
        }
        if let Some(limit) = race_limit {
            // The player's event ends at the limit, not after its laps.
            trial.state = grid_tools::time_trial::State::new(
                99,
                f64::from(grid_tools::source_vehicle::DELTA),
                start_sequence.seconds,
            )?
            .with_time_limit(limit)?;
        }
        if freestyle {
            if profile.no_time_limit {
                trial.state = trial.state.clone().open_ended();
                println!("drive_freestyle time_limit=none progress=ignored");
            } else {
                let seconds = profile.time_limit.unwrap_or(90.);
                trial.state = trial.state.clone().with_time_limit(seconds)?;
                println!("drive_freestyle time_limit={seconds} progress=ignored");
            }
        }
        app.insert_resource(trial);
    }
    if headless && (output.is_some() || !drive || drive_ticks.is_none()) {
        return Err("--headless requires --drive and --drive-ticks, and no --render".into());
    }
    // A window on the real clock (desktop and Android): the only mode whose
    // fixed ticks catch up with the wall clock. Headless and offscreen
    // captures step a manual duration and keep one tick per frame.
    let interactive = !headless && output.is_none();
    if hosted && !interactive {
        return Err("the one-window front end hosts interactive races only".into());
    }
    add_run_plugins(
        &mut app,
        headless,
        output,
        drive,
        render_fps,
        &root,
        &route,
        &mut graphics_audit_cfg,
        motion_sequence,
        &graphics,
        drive_ticks,
        render_fixed_step,
        from_menu,
        hosted,
        &profile,
        garage_menu,
        in_hosted_garage,
        &career_result,
        &garage_camera,
    )?;
    sky_motion_projected::install(&app);
    smaa_display::install(&app);
    #[cfg(feature = "dlaa")]
    native_dlaa::install(&mut app, !headless, graphics.native_aa_mode());
    #[cfg(feature = "dlaa")]
    if opaque_conservative_requested {
        opaque_conservative_motion::install(&mut app)?;
    }
    if let (Some(tick), Some(directory)) = (temporal_audit_tick, temporal_audit_directory) {
        temporal_audit::install(&mut app, tick, &directory, temporal_centre)?;
    }
    #[cfg(feature = "dlaa")]
    if let (Some(tick), Some(directory)) = (temporal_colour_tick, temporal_colour_directory) {
        temporal_colour::install(&mut app, tick, &directory, temporal_centre)?;
    }
    // The full Fira Mono instead of Bevy's ASCII subset ("Nürburgring").
    ui_font::install(&mut app);
    if let Some(mut driving) = driving {
        let race_scene = replay::scene::Scene::of(&replay::scene::Race {
            route: &route,
            car: &player_car,
            livery: (!use_hero).then_some(player_livery),
            // Not the staged rival of a Drift GP's opening, who never drives.
            cars: std::iter::once(player_car.stem())
                .chain(driving.opponents.iter().flat_map(|o| o.multi.cars[1..].iter().map(|c| c.car().stem())))
                .collect(),
            liveries: &opponent_livery_indices[..race_cars.saturating_sub(1).min(opponent_livery_indices.len())],
            drivers: &opponent_drivers,
            series: series.as_deref(),
            discipline: discipline.as_deref(),
            laps: trial_laps,
            player_slot,
            damage: driver_aids.damage,
            profile: &profile,
        });
        // A race for two has no scenes before it: both start by one clock.
        let offline_grid = windowed && (career_result.is_some() || from_menu) && !online_race
            && trial_laps.is_some() && driving.opponents.is_some();
        let standard_grid = offline_grid && drift_format.is_none() && touge.is_none() && !demolition;
        // Race Day Battle and Derby bypass the reveal and rejoin the ordinary
        // pan/head-cam and lights. Keep their separate Results branches.
        let no_intro_discipline = offline_grid && from_menu && career_result.is_none()
            && (drift_format == Some(Format::DriftBattle) || demolition);
        let touge_intro = touge.filter(|_| offline_grid);
        // flow.bin `head2head_mode`: a career head-to-head takes the drift intro,
        // the Shibuya Drift Battle (event 76) too (0x5A1F0F).
        let head_to_head = offline_grid && touge.is_none() && !demolition && career_result.is_some()
            && profile.career_speech.as_ref().is_some_and(|race| race.head_to_head)
            && driving.opponents.as_ref().is_some_and(|field| field.race_cars() == 2);
        let touge_pair = if touge_intro.is_some() || head_to_head {
            match race_start::drift_stage::LoadedPair::load(&root, &route, &driving) {
                Ok(pair) => Some(pair),
                Err(error) => {
                    warn!("Staged intro pair unavailable for {}: {error}", route.path());
                    None
                }
            }
        } else {
            None
        };
        // A career derby has its own intro; Race Day skips it.
        let derby_start = demolition && offline_grid && career_result.is_some();
        let derby_row = if derby_start && profile.career_grid_reveal {
            race_start::drift_stage::front_row(&root, &route)
                .inspect_err(|error| warn!("Derby intro unavailable for {}: {error}", route.path()))
                .ok()
        } else {
            None
        };
        // A driver's test offer: the player alone, on the ordinary grid slot.
        let test_offer = profile.career_test_offer.filter(|_| {
            windowed && career_result.is_some() && trial_laps.is_some() && driving.opponents.is_none()
        });
        let test_slot = test_offer.filter(|_| profile.career_grid_reveal).and_then(|target| {
            race_start::drift_stage::slot(&root, &route, player_slot)
                .inspect_err(|error| warn!("Test offer intro unavailable for {}: {error}", route.path()))
                .ok()
                .map(|marker| (target, marker))
        });
        if test_offer.is_some() || standard_grid || head_to_head || no_intro_discipline || derby_start || touge_intro.is_some() || drift_gp_start {
            let reveal = drift_stage.as_ref().map(|stage| race_start::Grid {
                route: &route,
                track: driving.runtime.track(),
                cars: 2,
                player_slot: 0,
                introduces: None,
                intro: race_start::Intro::DriftGp(&stage.markers),
            }).or_else(|| test_slot.as_ref().map(|(target, marker)| race_start::Grid {
                route: &route, track: driving.runtime.track(), cars: 1, player_slot, introduces: None,
                intro: race_start::Intro::TestOffer(marker, *target),
            })).or_else(|| driving.opponents.as_ref()
                .filter(|_| touge_intro.is_some() || head_to_head || derby_row.is_some()
                    || !demolition && career_result.is_some() && profile.career_grid_reveal)
                .map(|field| {
                    let cars = field.race_cars();
                    let introduces = profile.career_introduces.filter(|&(car, _)| touge_intro.is_none() && !head_to_head && !demolition && car < cars);
                    race_start::Grid {
                        route: &route, track: driving.runtime.track(), cars, player_slot, introduces,
                        intro: if let Some(format) = touge_intro {
                            race_start::Intro::Touge(format, touge_pair.as_ref().map(|pair| &pair.markers))
                        } else if head_to_head {
                            race_start::Intro::HeadToHead(touge_pair.as_ref().map(|pair| &pair.markers))
                        } else if let Some(row) = &derby_row {
                            race_start::Intro::Derby(row)
                        } else {
                            race_start::Intro::Grid
                        },
                    }
                }));
            let loading = std::time::Instant::now();
            match race_start::install(&mut app, &root, reveal) {
                Ok(()) => {
                    log_line!("race_start_presentation event=loaded ms={}", loading.elapsed().as_millis());
                    if let Some(mut trial) = app.world_mut().get_resource_mut::<time_trial::Trial>() {
                        trial.state = trial.state.clone().with_hold(start_lights::LIGHTS_SECONDS)?;
                    }
                }
                Err(error) => warn!("Grid presentation unavailable; starting with the route's countdown: {error}"),
            }
        }
        if let Some(pair) = touge_pair {
            app.insert_resource(pair);
        }
        if let Some(stage) = drift_stage {
            app.insert_resource(stage);
        }
        #[cfg(not(target_os = "android"))]
        if !later_stages.is_empty() && let Some(result) = &career_result {
            app.insert_resource(next_match::Kept {
                root: root.clone(),
                args: race_args,
                result: result.clone(),
                player_livery: result_liveries[0].clone(),
                characteristics: ai_characteristics.clone(),
                specials: ai_specials.clone(),
            });
        }
        app.insert_resource(race_start::drift_stage::Later(later_stages));
        // Diagnostics prop_script=TEMPLATE:INDEX with --drive-ticks: authored
        // validation drive into a breakable route prop.
        if driving.scripted_ticks.is_some()
            && let Some(target) = crate::settings::diagnostics().prop_script.clone()
        {
            let catalog = driving
                .runtime
                .dynamic_props()
                .ok_or("prop_script needs --body-contacts")?
                .catalog
                .clone();
            let pursuit = grid_tools::dynamic_props::PropPursuit::new(
                &root,
                &route,
                &catalog,
                &target,
                crate::settings::diagnostics()
                    .prop_script_speed
                    .unwrap_or(15.),
            )?;
            println!("drive_prop_script target={target} goal={:?}", pursuit.goal);
            app.insert_resource(dynamic_props::PropScript(pursuit));
        }
        // Offscreen captures never open an audio device or play sound.
        let audio_tag = mem_report::enter(mem_report::Tag::Audio);
        install_race_audio(&mut app, &root, &route, &field, &driving, &profile, &opponent_drivers, player_slot);
        drop(audio_tag);
        // The particle light colours of the lighting preset the route uses.
        let particle_light = grid_tools::environment::Environment::for_route(&root, &route)
            .map(|e| grid_formats::track_lighting::ParticleLight::from_lighting(&e.lighting))
            .unwrap_or_else(|error| {
                warn!("Track particle light unreadable; using defaults: {error}");
                Default::default()
            });
        // `[graphics] particles = off` and `skidmarks = off` (row 92) skip
        // these the way a missing asset does.
        if graphics.options.particles {
            tyre_smoke::install(&mut app, &root, smoke_order, particle_light);
        }
        if ground_effect_assets::enabled() {
            wheel_ground::install(&mut app);
            if graphics.options.skid_marks
                && let Err(error) = skid_marks::install(&mut app, &root, &field.models, &field.car_model, skid_order, skid_reflectance)
            {
                warn!("Skid marks unavailable; driving continues: {error}");
            }
            if graphics.options.particles
                && let Err(error) = wheel_debris::install(&mut app, &root)
            {
                warn!("Wheel debris unavailable; driving continues: {error}");
            }
            if graphics.options.particles
                && let Err(error) = exhaust_flame::install(&mut app, &root, &field, &car.low_lods)
            {
                warn!("Exhaust flames unavailable; driving continues: {error}");
            }
            if graphics.options.particles
                && let Err(error) = contact_sparks::install(&mut app, &root, graphics.enhanced())
            {
                warn!("Contact sparks unavailable; driving continues: {error}");
            }
            if graphics.options.particles
                && let Err(error) = damage_smoke::install(&mut app, &root, &field, &car.low_lods)
            {
                warn!("Smoke of damaged parts unavailable; driving continues: {error}");
            }
            if graphics.options.particles
                && let Err(error) = exhaust_smoke::install(&mut app, &root, &field, &car.low_lods)
            {
                warn!("Smoke of the standing cars unavailable; driving continues: {error}");
            }
        }
        if let Some(actions) = drive_input.take() {
            install_player_screens(
                &mut app,
                actions,
                &root,
                &route,
                &field,
                &mut driving,
                &profile,
                &input_settings,
                drive_touch,
                post_race::ResultEntrants {
                    drivers: virtual_driver_ids.as_deref().unwrap_or(&opponent_drivers),
                    liveries: &result_liveries,
                    race_day_player_team,
                },
                trial_laps,
                &career_result,
                interactive,
                windowed,
                from_menu,
                standard_grid,
                touge,
                player_slot,
            );
        }
        let mode = install_race_events(
            &mut app,
            &root,
            &route,
            &driving,
            (
                drift_format,
                &drift_event::Rivals {
                    count: profile.drift_rivals,
                    base_result: profile.drift_base_result,
                    names: opponent_names.clone().unwrap_or_default(),
                    free_race: free_drift_field.filter(|_| race_day_solo_drift),
                },
            ),
            trial_laps,
            &ai_characteristics,
            &opponent_drivers,
            &ai_specials,
            &ai_settings,
            &mut car_classes,
            &race_points,
            demolition,
            &headlight_preparation,
            &source_projector_request,
            race_limit,
        )?;
        install_race_info(&mut app, &root, &route, &player_car, &profile, &driving, &opponent_drivers);
        let other_route = touge_run.as_ref().map(|next| next.runtime.route().clone());
        if let Some(next) = touge_run.take() {
            app.insert_resource(touge_event::TougeEvent::new(grid_tools::touge::Settings::load(&root)?, next))
            .add_systems(FixedUpdate, touge_event::tick.after(drive_tick));
        }
        install_driving(&mut app, driving, interactive, &root, &route, &field, &profile, mode);
        if let Some(units) = source_lighting_units { source_light_trial::install(&mut app, &graphics, units)?; }
        if let Some(p) = headlight_preparation.take() { headlight_pilot::install(&mut app, p, mode)?; }
        #[cfg(feature = "source-projector")]
        if let Some((p,image)) = source_projector_preparation.take() {
            let request=source_projector_request.expect("admitted explicit request");
            let prepared=p.finish()?;
            let image=app.world_mut().resource_mut::<Assets<Image>>().add(image);
            source_projector_present::install(&mut app,prepared,image,mode,request.range,source_projector::Parameters {working_unit:request.units,global_colour:Vec3::from_array(request.colour)})?;
        }
        damage_hud::install(&mut app);
        heat_hud::install(&mut app);
        reset_fade::install(&mut app);
        if app.world().contains_resource::<input::Actions>() {
            replay::install(&mut app, &root, &route, other_route.as_ref());
            if let Some(saved) = saved_replay {
                if !replay::scene::Scene(saved.meta.scene.clone()).same_cars(&race_scene) {
                    return Err("the saved replay's cars are not all here (docs/REPLAY.md)".into());
                }
                app.world_mut().resource_mut::<Driving>().paused = true;
                if let Some(mut trial) = app.world_mut().get_resource_mut::<time_trial::Trial>() {
                    trial.set_go(saved.side.go);
                }
                if let Some(mut crowd) = app.world_mut().get_resource_mut::<crowd_recoil::Feed>() {
                    crowd.play(saved.side.crashes.clone());
                }
                app.world_mut().resource_mut::<replay::Replay>().play(saved);
            }
            app.insert_resource(race_scene);
            let manager = profile.career_rules.map_or_else(
                || grid_tools::flashback::Manager::new(ai_settings.star_level(), 2, false),
                |rules| rules.flashbacks(),
            );
            if online_race {
                online::install(&mut app);
            } else {
                flashback::install(&mut app, manager, &root, graphics.postprocess);
            }
            // Touge King of Race Day; the career decides it with the payout.
            if touge.is_some() && career_result.is_none() {
                app.insert_resource(achievements::race::TougeLevel(ai_settings.star_level()));
            }
            replay_effects::install(&mut app);
        }
    }
    // Static references also spawn Hidden ornament levels; select them in every
    // scene. The system already skips apps without an ornament Lods resource.
    install_scene_environment(
        &mut app,
        &root,
        &route,
        &graphics,
        &mut tree_cards,
        track,
        collision,
        drive,
        sun_authored,
        anchor,
        night_mode,
        &mut night_preparation,
        track_light_mode,
    )?;
    if !headless {
        cockpit::ownership::install(&mut app)?;
    }
    if drive && !collision && !headless {
        if let Err(error) = cockpit::surface::install(&mut app, &root, &route) {
            eprintln!("cockpit_surface lighting unavailable: {error}");
        }
        cockpit::windscreen::install(&mut app)?;
    }
    if let Some(frames) = graphics.benchmark_frames {
        graphics_benchmark::install(&mut app, frames);
    }
    install_car_lamps(
        &mut app,
        &root,
        &mut car,
        &field,
        &mut graphics,
        lamp_signals_explicit,
        drive,
        collision,
        headless,
        &native_smoke_context,
    )?;
    let forward_track = install_car_reflections(
        &mut app,
        &root,
        &route,
        &graphics,
        car_reflections_level,
        anchor,
        track_cube,
        reference || garage_car,
        drive,
        track,
        collision,
        headless,
    )?;
    #[cfg(feature = "dlaa")]
    native_glazing::install(&mut app, &graphics)?;
    install_frame_services(&mut app, garage_menu, interactive);
    install_scene_shadows(
        &mut app,
        &graphics,
        track,
        collision,
        headless,
        vehicle_shadow_fit,
        track_light_mode,
        &source_projector_request,
        headlight_lumens,
    )?;
    install_capture_research(
        &mut app,
        window_transition_script,
        window_sort_current,
        car_transparent_sort,
        smoke_compositor,
        ground_skid_pass,
        ground_skid_profile,
        oit_capacity_target,
        motion_phase_map,
        motion_phase_profile,
        skid_order,
        smoke_order,
        smoke_ct,
        smoke_boundary,
        smoke_policy_explicit,
        native_smoke_context,
        window_phase_target,
        drive,
        headless,
    )?;
    install_track_rendering(
        &mut app,
        &root,
        &route,
        &graphics,
        &field,
        &car,
        anchor,
        &parity_pose,
        &surface_rgb_override,
        track,
        collision,
        headless,
        reference,
        drive,
        forward_track,
        native_smoke_route_admitted,
        reflection_calibration,
    )?;
    // Either road or marking materials can install the live planar producer.
    // Only then are the player's low tier and reflected cabin inputs needed.
    let planar = app.world().contains_resource::<track_surface::PlanarInputs>();
    let mut reflection_masks = if car_reflections_level != car_reflections::Level::Off || planar {
        car_reflection_overlay::Masks::prepare(&root, &car, &field, &livery_origins, planar)
    } else {
        car_reflection_overlay::Masks::default()
    };
    // The phone prints it too, for the mip skip's bytes (F956).
    if graphics.enhanced() || mobile::enabled() {
        app.add_systems(Last, graphics_texture_state);
    }
    if mem_report::interval().is_some() {
        app.add_systems(Last, mem_report::report);
    }
    #[cfg(feature = "paint-specular")]
    app.insert_resource(body_specular);
    if from_menu || to_menu || profile.saved_replay.is_some() && hosted {
        app.insert_resource(event_menu::FromMenu);
    }
    // A launcher's race starts the menu itself and hands off to it; in the
    // one-window host the host opens the menu (front_end_host::run_race).
    #[cfg(not(target_os = "android"))]
    if to_menu && !hosted {
        app.insert_resource(transition::SelfHandoff::new(event_menu::spawn_menu));
    }
    if let Some(path) = career_result {
        if !drive {
            return Err("--career-result requires a race".into());
        }
        app.insert_resource(career_screen::ResultPath::new(path, profile.career_rules))
            .init_resource::<career_screen::TopSpeed>()
            .insert_resource(career_screen::RaceDistance::new(user_livery))
            .add_systems(Update, (career_screen::track_top_speed, career_screen::track_race_distance))
            .add_systems(Last, career_screen::write_result);
    }
    install_scene_objects(
        &mut app,
        &root,
        &route,
        &graphics,
        crowd_preview,
        &selected_actor_request,
        crowd_flash_preview,
        foundation_front,
        foundation_backing,
        &parity_pose,
        drive,
        track,
        collision,
        headless,
    )?;
    install_drivers_and_cloth(
        &mut app,
        &root,
        &route,
        cockpit,
        exterior_drivers,
        route_cloth,
        &orbit,
        eye,
        capture_orbit_rate,
        render_fixed_step,
        render_fps,
        drive_ticks,
        track,
        collision,
        headless,
        drive,
        interactive,
        graphics.options.cloth,
    )?;
    // After the last use of the liveries' shipped bytes (the masks compare them).
    livery_borders::apply(&mut car, reflection_masks.low_liveries_mut());
    let layer_drawn = car_reflections_level != car_reflections::Level::Off
        && !app.world().get_resource::<perf_test::PerfTest>().is_some_and(|test| test.active().reflections);
    let car_light = car_reflection_overlay::start_light(app.world(), &root, &route)
        .map_or_else(Default::default, |light| car_baked_shading::Light::new(light.terms()));
    let mut sun_tint = car_baked_shading::apply(&mut car, &field, |model| reflection_masks.normal(model), car_light, layer_drawn, garage_car);
    if let Some(team) = garage_team.as_ref().filter(|_| !mobile::enabled()) {
        team.repaintable(&mut app, &root, &car, sun_tint.as_mut());
    }
    if let Some(team) = garage_team.as_ref().filter(|_| garage_menu == Some(garage_world::HostedMenu::MainAndCareer)) {
        let kit = garage_floor::Kit {
            root: root.clone(), route: route.clone(), lod: lod.clone(), graphics, planar, layer_drawn, light: car_light,
            ground: anchor.map(|place| garage_look::Ground::new(&car, place)),
        };
        if let (Some(place), Some(ground), Some(garage)) = (anchor, &kit.ground, &mut garage_camera) {
            garage.limits = ground.limits(&car, place);
        }
        garage_floor::install(&mut app, kit, team.car.stem());
    }
    if let Some(tint) = sun_tint {
        app.insert_resource(tint);
    }
    if let Some(live) = picture_live {
        app.insert_resource(live);
    }
    app.insert_resource(body_occlusion)
        .insert_resource(reflection_masks)
        .insert_resource(field)
        .insert_resource(graphics)
        .insert_resource(car)
        .insert_resource(InitialOrbit(orbit.clone()))
        .insert_resource(orbit)
        // The original's world pass (0x5C8080) keeps the base render pass's
        // clear colour (0.14, 0.11, 0.06) from 0x64BCD0 and clears with it
        // each frame (0x63AEB0); it shows through gaps in the ground data
        // (Detroit, docs/GRAPHICS_AUDIT.md). sRGB reading [I], as the cockpit.
        .insert_resource(ClearColor(Color::srgb(0.14, 0.11, 0.06)))
        // The texture upload path comes from `with_profile` (UploadPlugin).
        .add_systems(Startup, setup)
        .add_systems(Update, object_materials::update_night_emissive);
    if let Some(camera) = garage_camera {
        garage_world::install(&mut app, camera, !in_hosted_garage);
        let race_day = garage_menu == Some(garage_world::HostedMenu::RaceDay);
        let art = garage_menu::install(&mut app, &root, route.track_name(), !in_hosted_garage, race_day);
        if race_day {
            match art {
                Ok(()) => log_line!("raceday_garage event=page_titles_and_rows"),
                Err(error) => eprintln!("Race Day page art unavailable: {error}"),
            }
        } else {
            art?;
        }
        if windowed && !in_hosted_garage {
            frame_pacing::install_window_shots_as(&mut app, "garage");
        }
    }
    if to_menu {
        app.insert_resource(LauncherToMenu);
    }
    Ok(Some(app))
}

#[cfg(test)]
mod driving_tests;

#[cfg(test)]
mod enhanced_material_admission_tests;
