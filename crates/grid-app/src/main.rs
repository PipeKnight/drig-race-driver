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
mod dev;
// The player command line is desktop only (`main` reads it outside Android);
// the Android library keeps just the quick-start parts.
#[cfg_attr(target_os = "android", allow(dead_code))]
mod player;
mod object_materials;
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
mod crowd_billboards;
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
mod cine;
mod route_audit;
mod route_cloth_cache;
mod player_view_visibility;
mod cockpit;
mod ambience_sound;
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
mod career_screen;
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
// The pure task also builds on platforms without a force feedback backend.
#[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(dead_code))]
mod force_feedback;
#[cfg(any(windows, target_os = "android", target_os = "macos"))]
mod ffb;
#[cfg(target_os = "macos")]
mod macos_pad;
mod event_menu;
mod front_end_host;
mod loading_screen;
mod loading_stats;
mod camera_noise;
mod camera_spring;
mod fe_world;
mod fe3d;
mod balance_pass;
mod flashback;
mod free_look;
mod hud_sound;
mod geometry_ray;
mod graphics;
mod ground_ao;
mod graphics_benchmark;
mod perf_test;
mod perf_timing;
mod blit_prewarm;
mod pipeline_warmup;
mod transition;
mod frame_pacing;
mod gpu_passes;
mod fixed_ticks;
mod frame_split;
mod mesh_upload_probe;
#[cfg(feature = "profile")]
mod span_profile;
mod ground_detail;
mod ground_effect_assets;
mod input;
mod lean_pieces;
mod mesh_stream;
mod mobile;
mod cpu_place;
mod thermal;
mod motion_capture;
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
#[cfg(feature = "dlaa")]
mod thin_motion;
mod name_tag;
#[cfg(feature = "dlaa")]
mod native_dlaa;
#[cfg(feature = "dlaa")]
mod native_glazing;
#[cfg(feature = "dlaa")]
mod opaque_conservative_motion;
mod livery_carousel;
mod particles;
mod pause_menu;
mod post_race;
mod results_art;
mod ornament_lod;
mod osd_scene;
mod shadow_cull;
mod light_clusters;
mod shadow_layout;
mod race_hud;
mod race_osd;
mod drift_osd;
mod render_scale;
mod refresh_pace;
mod replay;
mod replay_effects;
mod scene_probe;
mod settings;
mod sidewall_filter;
mod skid_banks;
mod skid_color;
mod skid_marks;
mod night_lights;
mod sky;
mod sky_environment;
mod sky_motion_projected;
mod source_trees;
mod tree_cards;
mod speech_sound;
mod car_batch;
mod car_lod;
mod static_batch;
mod stereo;
mod suit;
mod foliage_mips;
mod fps_counter;
mod front_end;
mod texture_cache;
mod speed_advice;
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
mod touch_controls;
mod track_environment;
mod track_grade;
mod track_surface;
mod track_decals;
mod tyre_smoke;
mod smoke_compositor;
mod oit_capacity_audit;
mod tyre_sound;
mod tyre_visual;
mod ui_font;
mod wheel_debris;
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

const BUILD_REVISION: &str = match option_env!("GRID_BUILD_REVISION") {
    Some(value) => value,
    None => "unversioned",
};

#[derive(Resource)]
struct Car {
    parts: Vec<Part>,
    textures: BTreeMap<String, Vec<u8>>,
    bindings: BTreeMap<String, String>,
    decal_materials: std::collections::BTreeSet<String>,
    object_glass_materials: std::collections::BTreeSet<String>,
    object_two_sided_materials: std::collections::BTreeSet<String>,
    object_opaque_csm_materials: std::collections::BTreeSet<String>,
    /// Object materials whose original adds an emissive map (object_materials::emissive_materials).
    object_emissive_materials: BTreeMap<String, object_materials::Emissive>,
    /// `EmissiveTime` when the route loads (object_materials::emissive_time).
    emissive_time: f32,
    center: Vec3,
    radius: f32,
    track: bool,
    /// Opponent livery textures (car k uses entry k-1), keyed like `textures`.
    liveries: Vec<BTreeMap<String, Vec<u8>>>,
    /// Per field model: the opponents' low-detail levels (docs/CAR_LOD.md).
    low_lods: Vec<LowLod>,
    /// Track ornaments' levels of detail (docs/TRACK_LOD.md).
    ornament_lods: ornament_lod::Levels,
    /// Reflecting materials' saved controls, keyed like the parts' materials
    /// (docs/CAR_REFLECTIONS.md).
    reflections: BTreeMap<String, car_reflection_overlay::Controls>,
    /// Source-table general-bank associations; no live lamp-state policy.
    lamp_associations: Vec<lamp_association::Package>,
    /// Skinned breakable pieces' joints, by part name (`dynamic_props::attach_skin`).
    piece_skins: BTreeMap<String, dynamic_props::PieceSkin>,
}
/// A model's `_lowLOD.pssg` for its opponents.
#[derive(Default)]
struct LowLod {
    /// Own low geometry/general-bank provenance; never substituted from high.
    lamp_association: Option<lamp_association::Package>,
    /// The shadow mesh: the coarsest level merged in the parts' rest frame
    /// ("Shadows").
    shadow: Option<Mesh>,
    /// Levels 2..5 with their parts, materials prefixed and matrices placed
    /// like the model's LOD0 parts ("Selection").
    parts: Vec<(u8, Part)>,
}
/// Material/texture key prefix of the field's car model `m` (0 = the
/// player's model; `Field::models` order).
fn model_prefix(m: usize) -> String {
    format!("car{m}/")
}
/// The model index of a prefixed car material, e.g. `car1/Wheel` -> 1.
fn part_model(material: &str) -> Option<usize> {
    let rest = material.strip_prefix("car")?;
    let (index, _) = rest.split_once('/')?;
    index.parse().ok()
}
struct Part {
    name: String,
    /// Source joint (car draws only), e.g. `x0_bonnet`.
    joint: String,
    material: String,
    mesh: Mesh,
    matrices: Vec<Mat4>,
    wheel: Option<usize>,
}
/// The field's distinct car models (0 = the player's) and each car's model
/// index (car 0 is the player, car k opponent k).
#[derive(Resource)]
struct Field {
    models: Vec<CarModel>,
    car_model: Vec<usize>,
}
/// Prepared from the already loaded per-model car namespaces. No asset fallback.
#[derive(Debug, PartialEq, Eq)]
struct TreadSource {
    key: String,
    parts: usize,
    missing_tangents: usize,
    texture_present: bool,
}
impl TreadSource {
    fn ready(&self) -> bool {
        self.parts > 0 && self.missing_tangents == 0 && self.texture_present
    }
}
/// Aggregate car identity comes only from append_car's carN namespace.
/// A standalone car scene has one explicitly unnamespaced player model0.
fn tread_part_model(track: bool, material: &str) -> Option<usize> {
    if material.rsplit('/').next()?.trim() != "Tyre Tread" {
        return None;
    }
    if track {
        part_model(material)
    } else {
        (material.trim() == "Tyre Tread").then_some(0)
    }
}
fn tread_sources(car: &Car, field: &Field) -> Result<Vec<TreadSource>, String> {
    let mut sources: Vec<_> = field
        .models
        .iter()
        .enumerate()
        .map(|(m, model)| {
            let texture = model.texture("tread_tm_nm");
            let key = if car.track || m != 0 {
                format!("{}{texture}", model_prefix(m))
            } else {
                texture
            };
            let texture_present = car.textures.contains_key(&key);
            TreadSource {
                key,
                parts: 0,
                missing_tangents: 0,
                texture_present,
            }
        })
        .collect();
    for part in &car.parts {
        let Some(m) = tread_part_model(car.track, &part.material) else {
            continue;
        };
        let source = sources.get_mut(m).ok_or_else(|| {
            format!(
                "Tyre Tread model index {m} absent from Field: {:?}",
                part.material
            )
        })?;
        source.parts += 1;
        source.missing_tangents +=
            usize::from(part.mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());
    }
    Ok(sources)
}

/// Prepare the same per-model linear images used by the material consumer.
fn upload_tread_normals(
    car: &Car,
    field: &Field,
    graphics: &graphics::Settings,
    images: &mut Assets<Image>,
) -> Vec<Option<Handle<Image>>> {
    let tread_sources =
        tread_sources(car, field).expect("loaded tread namespaces must reference Field models");
    tread_sources.iter().enumerate().map(|(model, source)| {
        if !graphics.enhanced() || !graphics.tread_normals { return None; }
        if !source.ready() {
            println!("tread_normal active=false model={model} key={:?} parts={} missing_tangents={} texture_present={} reason=source-not-ready",source.key,source.parts,source.missing_tangents,source.texture_present);
            return None;
        }
        let dds = car.textures.get(&source.key).expect("prepared tread texture remains present");
        let image=texture_upload::image_linear(dds,graphics.sampler(false),RenderAssetUsages::default()).expect("validated linear tread normal DDS");
        println!("tread_normal active=true srgb=false format={:?} frame=orthonormalized-source approximate=true model={model} key={:?}",image.texture_descriptor.format,source.key);
        Some(images.add(image))
    }).collect()
}
fn bind_tread_normal(
    track: bool,
    material_name: &str,
    normals: &[Option<Handle<Image>>],
    material: &mut StandardMaterial,
) {
    if let Some(model) = tread_part_model(track, material_name) {
        material.normal_map_texture = normals.get(model).cloned().flatten();
    }
}

#[derive(Resource)]
struct Capture {
    path: PathBuf,
    target: Option<Handle<Image>>,
    frames: u32,
    requested: bool,
    started: Instant,
}
#[derive(Resource, Clone)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target: Vec3,
    scale: f32,
}
#[derive(Resource)]
struct InitialOrbit(Orbit);
#[derive(Component)]
struct ViewerCamera;
#[derive(Component)]
struct DrivingHud;

/// What the cars are drawn at between two fixed ticks (row 116, F729). The
/// simulation steps in fixed 16 ms ticks (62.5 Hz, F544); a frame drew the
/// last tick's pose as it was, so at 80-100 FPS the cars and the camera moved
/// one tick on some frames and none on others (the original steps its world
/// once per rendered frame by the frame time, docs/FRAME_STEPPING.md). A frame
/// now draws each car between its pose before the latest tick and its pose
/// after it, by the fixed clock's overstep (`alpha`), one tick behind the
/// simulation. `[diagnostics] tick_interpolation = off` (`GRID_TICK_INTERPOLATION=0`)
/// draws the last tick, for comparisons.
struct ShownPoses {
    /// Per car (0 the player), the pose before its latest tick.
    previous: Vec<[f32; 16]>,
    /// The frame's position between the last two ticks, 0..=1.
    alpha: f32,
    /// Fixed steps run, a tick or not (a step that does not advance stops the
    /// drawn motion: pause, a stopped simulation).
    steps: u64,
}

impl Default for ShownPoses {
    /// Without `shown_alpha` (captures, headless runs, tests) the last tick
    /// is drawn.
    fn default() -> Self {
        Self { previous: Vec::new(), alpha: 1., steps: 0 }
    }
}

/// Translation lerped, rotation slerped; a move of more than
/// `ornament_lod::CUT_METRES` (a reset, a teleport) is drawn at once.
pub(crate) fn between_poses(previous: Mat4, now: Mat4, alpha: f32) -> Mat4 {
    let (scale, r0, t0) = previous.to_scale_rotation_translation();
    let (_, r1, t1) = now.to_scale_rotation_translation();
    if alpha >= 1. || t0.distance(t1) > ornament_lod::CUT_METRES || !t0.is_finite() || !r0.is_finite() {
        return now;
    }
    Mat4::from_scale_rotation_translation(scale, r0.slerp(r1, alpha), t0.lerp(t1, alpha))
}

fn tick_interpolation() -> bool {
    settings::diagnostics().tick_interpolation
}

/// The frame's position between the last two fixed ticks (after the fixed loop).
fn shown_alpha(driving: Option<ResMut<Driving>>, fixed: Option<Res<Time<Fixed>>>) {
    if let (Some(mut driving), Some(fixed)) = (driving, fixed) {
        driving.shown.alpha = if tick_interpolation() { fixed.overstep_fraction().clamp(0., 1.) } else { 1. };
    }
}

#[derive(Resource)]
struct Driving {
    shown: ShownPoses,
    runtime: grid_tools::source_vehicle::Runtime,
    geometry: Option<grid_tools::body_geometry::BodyGeometry>,
    paused: bool,
    failure: Option<String>,
    /// Cars retired after their own tick stage failed (HUD; cleared by R).
    notices: Vec<String>,
    scripted_ticks: Option<u64>,
    scripted: grid_tools::source_vehicle::Controls,
    /// Scripted handbrake from this tick on (validation renders).
    handbrake_from: Option<u64>,
    last_controls: Option<grid_tools::source_vehicle::Controls>,
    segment: u64,
    started: Instant,
    opponents: Option<Opponents>,
    /// The player's reset job (ResetLinesManager): the auto trigger and the
    /// pause menu's Reset Vehicle, the fade, the placement and the collision
    /// ghost (docs/RESET_AND_RESPAWN_RESEARCH.md 6).
    auto_reset: grid_tools::source_vehicle::player_reset::PlayerReset,
    /// The route's AI racing line (minimap, OSD, off-track speech, drift
    /// scoring); None in unit tests.
    reset_line: Option<grid_tools::ai_driver::Line>,
    /// The track tracker's line the reset job places the car on (the
    /// route's progress line); None disables resets (unit tests).
    reset_tracker: Option<grid_tools::source_vehicle::player_reset::ResetLine>,
}
/// Shared-world opponents. Car 0 of `multi` is a placeholder that is swapped
/// with the player runtime for each common tick.
struct Opponents {
    multi: grid_tools::source_vehicle::multi::MultiRuntime,
    drivers: Vec<grid_tools::ai_driver::AiDriver>,
    ai: grid_tools::ai_driver::AiData,
    /// Race positions during a timed event (authored classification).
    standings: grid_tools::race::Standings,
    names: Vec<String>,
    /// Each car's race time at the split points it passed (the split pills).
    split_times: race_hud::SplitTimes,
    /// Scripted validation only (diagnostics autopilot with --drive-ticks): the
    /// ported AI drives the player's car.
    autopilot: Option<grid_tools::ai_driver::AiDriver>,
    /// Drives the player's car after the finish while the opponents race on
    /// (the original enables AI control of the finished car [I]).
    after_finish: Option<grid_tools::ai_driver::AiDriver>,
    /// Last throttle of each opponent (car k at k-1), for engine sound.
    throttles: Vec<f32>,
    /// Original race manager: catch-up and choreographer (`--ai`).
    pacing: grid_tools::ai_pacing::Field,
    /// The choreographer's messages of the last ticks with their segment and tick, for the
    /// race engineer (speech_sound), which runs once per frame.
    ai_messages: Vec<(u64, u64, grid_tools::ai_pacing::Message)>,
    /// Each opponent's AI data with its own car's statistics (car k at k-1).
    car_ai: Vec<grid_tools::ai_driver::AiData>,
    /// Marshal flags of a lap race (rules.xml; docs/RACE_RULES_RESEARCH.md
    /// section 3).
    flags: Option<grid_tools::race_flags::RaceFlags>,
    /// The player is inside an active yellow flag's zone (the HUD minimap
    /// flag, 0x6BA460).
    yellow_flag: bool,
}
impl Opponents {
    /// Positions of every car; car 0 is the player runtime held outside `multi`.
    fn positions(&self, player: &grid_tools::source_vehicle::Runtime) -> Vec<[f32; 3]> {
        std::iter::once(player)
            .chain(self.multi.cars.iter().skip(1))
            .map(|c| {
                let p = c.pose();
                [p[12], p[13], p[14]]
            })
            .collect()
    }
    /// Speed (m/s) of every car; car 0 is the player runtime.
    fn speeds(&self, player: &grid_tools::source_vehicle::Runtime) -> Vec<f64> {
        std::iter::once(player)
            .chain(self.multi.cars.iter().skip(1))
            .map(|c| {
                let v = c.velocity();
                f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            })
            .collect()
    }
}
#[derive(Component)]
struct OpponentPart {
    car: usize,
    rest: Mat4,
    wheel: Option<usize>,
    /// Wheel rim or tyre: drawn in flight once the wheel is lost.
    lost_with_wheel: bool,
}
impl Driving {
    /// The pose of car `car` (0 the player) now.
    fn pose_of(&self, car: usize) -> Option<[f32; 16]> {
        match car {
            0 => Some(self.runtime.pose()),
            k => self.opponents.as_ref().and_then(|o| o.multi.cars.get(k)).map(|c| c.pose()),
        }
    }

    /// The pose car `car` (0 the player) is drawn at this frame ([`ShownPoses`]).
    pub(crate) fn shown_pose(&self, car: usize) -> Option<Mat4> {
        let now = Mat4::from_cols_array(&self.pose_of(car)?);
        Some(match self.shown.previous.get(car) {
            Some(previous) => between_poses(Mat4::from_cols_array(previous), now, self.shown.alpha),
            None => now,
        })
    }

    /// Every car's pose before the tick about to run (or not run: then the
    /// drawn pose stays still).
    fn keep_previous_poses(&mut self) {
        let cars = self.opponents.as_ref().map_or(1, |o| o.multi.cars.len().max(1));
        self.shown.previous = (0..cars).filter_map(|car| self.pose_of(car)).collect();
        self.shown.steps += 1;
    }

    fn report(&self, event: &str, controls: grid_tools::source_vehicle::Controls) {
        // Performance test: Sample logging off drops the periodic samples only.
        if event == "tick" && perf_test::quiet_samples() {
            return;
        }
        let b = &self.runtime.state.car.owner.vehicle;
        let brakes: [f32; 4] = std::array::from_fn(|i| {
            f32::from_bits(self.runtime.state.car.frame.view[0x28 / 4 + i])
        });
        let hits = (0..4)
            .filter(|i| b[(0x1990 + i * 0x150 + 0xc0) / 4] != 0)
            .count();
        let damage_levels = [0, 4, 8, 0x10, 0x14, 0x28, 0x2c, 0x30, 0x34]
            .map(|o| f32::from_bits(b[(0xcdf0 + o) / 4]));
        log_line!(
            "drive_sample version=1 event={event} segment={} tick={} seconds={:.6} wall_seconds={:.6} throttle={} brake={} steering={} handbrake={} gear={} wheel_hits={hits} pose={:?} velocity={:?} wheel_brakes={brakes:?} body_geometry={} body_contacts={} body_events={} damage_rng_owned={} damage_rng={:08x} impact_flag={} suspension_gain={} damage_levels={damage_levels:?}",
            self.segment,
            self.runtime.ticks,
            self.runtime.ticks as f64 * f64::from(grid_tools::source_vehicle::DELTA),
            self.started.elapsed().as_secs_f64(),
            controls.throttle,
            controls.brake,
            controls.steering,
            controls.handbrake,
            b[0x196c / 4],
            self.runtime.pose(),
            self.runtime.velocity(),
            self.geometry.is_some(),
            self.runtime.last_body_contacts,
            self.runtime.body_events.is_some(),
            self.runtime.state.car.owner.damage_random_state.is_some(),
            self.runtime
                .state
                .car
                .owner
                .damage_random_state
                .unwrap_or(0),
            (b[0xba5 / 4] >> 8) & 255,
            f32::from_bits(b[0x3d0 / 4])
        );
        let m = 0xcdf0;
        let effects = (0..8)
            .map(|i| f32::from_bits(b[(m + 0x3a0) / 4 + i]))
            .collect::<Vec<_>>();
        let wheel_levels =
            std::array::from_fn::<_, 4, _>(|i| f32::from_bits(b[(m + 0x18) / 4 + i]));
        log_line!(
            "drive_handling_sample version=1 event={event} segment={} tick={} status={} terminal_wheel={} effects_3a0_3bc={effects:?} wheel_levels={wheel_levels:?} controls_disabled={}",
            self.segment,
            self.runtime.ticks,
            b[0xd234 / 4],
            self.runtime
                .terminal_wheel()
                .map_or_else(|| "none".into(), |i| i.to_string()),
            f32::from_bits(b[0x226c / 4])
        );
        if let Some(registration) = &self.runtime.deformation_registration {
            let count = (0..3)
                .map(|i| b[0xc714 / 4 + i] as usize)
                .product::<usize>();
            let moved = (0..count)
                .filter(|&i| {
                    (0..3).any(|a| b[0x4880 / 4 + i * 20 + a] != b[0x4890 / 4 + i * 20 + a])
                })
                .count();
            let maximum = (0..count)
                .map(|i| {
                    (0..3)
                        .map(|a| {
                            let d = f32::from_bits(b[0x4880 / 4 + i * 20 + a])
                                - f32::from_bits(b[0x4890 / 4 + i * 20 + a]);
                            d * d
                        })
                        .sum::<f32>()
                        .sqrt()
                })
                .fold(0f32, f32::max);
            log_line!(
                "drive_deformation_sample version=1 event={event} segment={} tick={} bulk_calls={} records={} crt_seed={:08x} mode={} pending_geometry={} moved_positions={moved} maximum_displacement={maximum}",
                self.segment,
                self.runtime.ticks,
                registration.bulk_calls,
                registration.records,
                registration.random_seed,
                b[0xc7a0 / 4],
                b[0xc7f0 / 4] >> 16 & 255
            );
        }
        if let Some(lap) = &self.runtime.lap {
            let elapsed = lap
                .elapsed()
                .map_or_else(|| "none".into(), |s| format!("{s:.9}"));
            let best = lap
                .best_lap
                .map_or_else(|| "none".into(), |s| format!("{s:.9}"));
            let status = if lap.elapsed().is_none() {
                "waiting"
            } else if lap.current_valid {
                "running"
            } else {
                "invalid"
            };
            log_line!(
                "drive_lap_sample version=1 event={event} segment={} tick={} lap={} status={status} elapsed={elapsed} next_gate={} passed_gates={} total_gates={} required_gates={} valid_laps={} attempts={} best={best}",
                self.segment,
                self.runtime.ticks,
                lap.lap_number(),
                lap.next_gate,
                lap.passed_gates(),
                self.runtime.lap_gate_count(),
                self.runtime.lap_required_gate_count(),
                lap.valid_laps,
                lap.attempts
            );
        }
    }
}
#[derive(Component)]
struct MovingPart {
    rest: Mat4,
    wheel: Option<usize>,
    /// Wheel rim or tyre: drawn in flight once the wheel is lost.
    lost_with_wheel: bool,
}
#[derive(Component)]
struct DeformingPart {
    source: Mesh,
    raw_bind: Mat4,
    /// The fixed data of its projections (F864).
    dents: body_damage::Dents,
}
/// The deformation keys drive_present last projected: the player's, then
/// each opponent's (cleared when a replay hands the meshes back).
#[derive(Resource, Default)]
struct DeformationPresentation(Option<Vec<u32>>, Vec<Option<Vec<u32>>>);
/// Opponent dents leave the frames that run a physics tick (F887): such a
/// frame already carries the tick, so a changed opponent field is projected
/// in the next frame, which usually runs none. Never more than one frame
/// late: a frame after a deferring one projects whether it ticked or not.
/// Only the drawn meshes of the opponents wait; the simulation's damage and
/// the player's dents are as before. `GRID_DENT_SPREAD=0` projects at once.
#[derive(Default)]
struct DentSpread {
    enabled: Option<bool>,
    ticks: u64,
    /// The last frame left a changed field for this one.
    deferred: bool,
}

impl DentSpread {
    /// Whether this frame defers opponent dents; `ticks` is the run's fixed
    /// tick count, so a change since the last frame means a tick ran.
    fn defer(&mut self, ticks: u64) -> bool {
        let enabled = *self
            .enabled
            .get_or_insert_with(|| crate::dev::var("GRID_DENT_SPREAD").map_or(true, |v| v != "0"));
        let ticked = std::mem::replace(&mut self.ticks, ticks) != ticks;
        let defer = enabled && ticked && !self.deferred;
        // Reset here: a frame without opponents (or one that projects) leaves nothing waiting.
        self.deferred = false;
        defer
    }
}
/// Start-light board of the route's track (`start_lights.xml`). The emissive
/// texture is swapped per stage; `stage` 0 is the idle board.
#[derive(Resource)]
struct StartLights {
    material: Handle<StandardMaterial>,
    /// Idle, then the shipped stages.
    textures: Vec<Handle<Image>>,
    stage: usize,
}
/// The route's shipped start-light sequence: stage textures after the idle
/// board and its time, which is also the race countdown. Defaults to
/// Donington (startlights_lights_horizontal, 6 stages over 4.0 s); Nürburgring
/// and Istanbul Park ship 7 stages over 5.0 s.
#[derive(Resource, Clone, Debug)]
struct StartSequence {
    textures: Vec<String>,
    seconds: f64,
}
impl Default for StartSequence {
    fn default() -> Self {
        Self {
            textures: START_LIGHT_TEXTURES.map(String::from).to_vec(),
            seconds: START_SEQUENCE_SECONDS,
        }
    }
}
impl StartSequence {
    fn load(root: &Path, route: &Route) -> Result<Self, Box<dyn std::error::Error>> {
        let shipped = grid_tools::start_lights::load(root, route)?;
        Ok(Self {
            textures: std::iter::once(START_LIGHT_TEXTURES[0].to_owned())
                .chain(shipped.stages)
                .collect(),
            seconds: f64::from(shipped.seconds),
        })
    }
}
const START_LIGHT_TEXTURES: [&str; 7] = [
    "start_lights_e.tga",
    "start_lights_1_e.tga",
    "start_lights_2_e.tga",
    "start_lights_3_e.tga",
    "start_lights_4_e.tga",
    "start_lights_5_e.tga",
    "start_lights_7_e.tga",
];
const START_SEQUENCE_SECONDS: f64 = 4.0;
/// Body dents of one opponent part, projected from that car's own field.
#[derive(Component)]
struct OpponentDeforming(DeformingPart);
/// `project` over `inputs` on the compute pool, one task per input (better
/// balanced than one chunk per thread: part sizes differ widely); the results
/// keep the input order. Body dents of the player's car and of the opponents.
fn on_compute_pool<T: Sync, R: Send + 'static>(inputs: &[T], project: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let project = &project;
    bevy::tasks::ComputeTaskPool::get().scope(|scope| {
        for input in inputs {
            scope.spawn(async move { project(input) });
        }
    })
}
/// Writes a dented part's projection, for the player's car and the
/// opponents alike. A batched part (`hidden`) is drawn by its batch: its own
/// mesh stays in the main world until it leaves (car_batch::Demoted), and its
/// change event makes the batch stream the moved vertices. Any other part
/// streams its moved vertices over its own GPU buffer (mesh_stream::replace)
/// instead of being prepared and uploaded whole. `fast` false (comparisons)
/// replaces every mesh as before.
#[allow(clippy::too_many_arguments)]
fn write_dent(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    mut mesh: Mesh,
    entity: Entity,
    hidden: bool,
    demoted: Option<&mut car_batch::Demoted>,
    stream: Option<&mesh_stream::MeshStream>,
    bounds: Aabb,
    fast: bool,
) {
    if fast && hidden && let Some(demoted) = demoted {
        mesh.asset_usage = RenderAssetUsages::MAIN_WORLD;
        demoted.0.insert(entity, handle.id());
    } else if fast {
        mesh_stream::replace(meshes, handle, mesh, stream, bounds.center.into());
        return;
    }
    // A later stream of the mesh sorts by this write's centre (replace).
    if let Some(stream) = stream {
        stream.mesh_sort_centre(handle.id(), bounds.center.into());
    }
    if let Some(mut target) = meshes.get_mut(handle) {
        *target = mesh;
    }
}

/// One opponent part's dents: its mesh and bounds, none when the field is
/// refused (the part keeps its mesh).
fn project_dent(
    &(entity, source, field): &(Entity, &DeformingPart, &grid_tools::body_deformation::Field),
) -> (Entity, Option<(Mesh, Aabb)>) {
    let projected = body_damage::project(&source.source, source.raw_bind, field)
        .ok()
        .and_then(|mesh| mesh.compute_aabb().map(|bounds| (mesh, bounds)));
    (entity, projected)
}

/// Wheel rim and tyre joints leave with a detached wheel (9FA6E0 detaches the
/// wheel part; 9D9F80 sizes its body by the tyre); discs stay on the hub.
fn lost_with_wheel(joint: &str) -> bool {
    joint
        .split_once('_')
        .is_some_and(|(_, name)| name.starts_with("wheel_") || name.starts_with("tyre_"))
}

fn wheel_joint(joint: &[u8]) -> Option<usize> {
    let name = std::str::from_utf8(joint).ok()?;
    let (_, name) = name.split_once('_')?;
    let (kind, side) = name.split_once('_')?;
    if !matches!(kind, "wheel" | "tyre" | "disc") {
        return None;
    }
    match side {
        "bl" => Some(0),
        "br" => Some(1),
        "fl" => Some(2),
        "fr" => Some(3),
        _ => None,
    }
}

/// Authored presentation composition using source wheel state. Retain each
/// mesh's bind offset around the shared physics pivot; never animate by input
/// command or integrate a second wheel clock. Deformation uses the owned whole
/// wheel kernel; this render composition remains an independent presentation.
fn wheel_motion(wheel: grid_tools::source_vehicle::WheelPose) -> Mat4 {
    let anchor = Vec3::from_array(wheel.anchor);
    let center = anchor
        + Vec3::from_array(wheel.deformation_translation)
        + Vec3::from_array(wheel.axis) * wheel.displacement;
    let yaw = wheel.steering[1].atan2(wheel.steering[0]);
    Mat4::from_translation(center)
        * Mat4::from_cols_array_2d(&wheel.deformation_orientation)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_rotation_x(wheel.phase)
        * Mat4::from_translation(-anchor)
}

// Provisional diffuse bindings recovered from executable static tuples. The
// texture names are per model (`lac_main.tga`, `bmw_main.tga`, ...).
fn diffuse(material: &str, model: &CarModel) -> Option<String> {
    let name = match material.trim() {
        "Car Body Paint" | "Matt" | "Shiny Metal" | "Bare Metal" | "Aerials" => "main",
        "Window Glass" | "Grills Glass" => "glass",
        "Cabin" => "cabin",
        "Wheel" | "Tyre Wall" => "wheel_tm",
        "Tyre Tread" => "tread_tm",
        "Suspension" => "susp",
        "Head Lights Pod" | "Rear Lights Pod" | "Lights Pod Matt" | "Head Lights Glass"
        | "Rear Lights Glass" | "Discs" | "Grills" => "lights",
        _ => return None,
    };
    Some(model.texture(name))
}
fn read(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    use std::io::Read;
    // The path in the error: on a phone a missing pushed file must be named.
    let file = grid_formats::game_fs::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let limit = 256 * 1024 * 1024;
    if file.metadata()?.len() > limit {
        return Err("resource exceeds viewer limit".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("resource grew beyond viewer limit".into());
    }
    Ok(bytes)
}
/// HUD name of a route's track folder, e.g. `istanbul_park` -> `Istanbul Park`.
fn track_label(route: &Route) -> String {
    route
        .track_name()
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| {
                f.to_ascii_uppercase().to_string() + c.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn load(
    root: &Path,
    route: &Route,
    (model, livery): (&CarModel, usize),
    lod: &str,
    track: bool,
    include_batches: bool,
) -> Result<Car, Box<dyn std::error::Error>> {
    let mesh_path = if track {
        route.track_file("tracksplit.pssg")
    } else {
        model.file("_highLOD.pssg")
    };
    load_package(
        root,
        (route, model, livery),
        lod,
        track,
        include_batches,
        &mesh_path,
        track,
    )
}

fn load_package(
    root: &Path,
    (route, model, livery): (&Route, &CarModel, usize),
    lod: &str,
    track: bool,
    include_batches: bool,
    mesh_path: &str,
    objects: bool,
) -> Result<Car, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(mesh_path))?;
    let tree = pssg::read_tree(&bytes)?;
    let sources = mesh::read_meshes(&tree)?;
    let draws = if track {
        scene::read_static_draws(&tree, &sources)?
    } else {
        scene::read_draws(&tree, &sources, lod.as_bytes())?
    };
    let lamp_sections = if track { Ok(Vec::new()) } else {
        lamp_sections::read(&tree, &sources, &draws, lod.as_bytes())
    };
    let mut bindings = BTreeMap::new();
    // A route's routesplit.pssg names the track's textures
    // (`tracksplit.pssg#...`); append_route_split resolves them.
    let mut shared = std::collections::BTreeSet::new();
    if track {
        for binding in material::read_texture_bindings(&tree)? {
            if binding.sampler == b"TDiffuseAlphaMap"
                && binding.container == Some(b"tracksplit.pssg".as_slice())
            {
                shared.insert(String::from_utf8(binding.texture.to_vec())?);
            }
            if binding.sampler == b"TDiffuseAlphaMap"
                && bindings
                    .insert(
                        String::from_utf8(binding.shader.to_vec())?,
                        String::from_utf8(binding.texture.to_vec())?,
                    )
                    .is_some()
            {
                return Err("duplicate diffuse binding".into());
            }
        }
    }
    let decal_materials = if track { track_decals::materials(&tree)? } else { Default::default() };
    let mut parts = Vec::new();
    let mut bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut triangle_count = 0;
    let mut fallback_count = 0;
    let mut omitted_draws = 0;
    // `water.fx` (land.pssg sea and lakes: a normal map and constants, no
    // diffuse) is drawn by water.rs; its draws are counted here.
    let water: std::collections::BTreeSet<&[u8]> = if track {
        (material::read_constants(&tree)?.into_iter())
            .filter(|s| s.group == b"water.fx")
            .map(|s| s.shader)
            .collect()
    } else {
        Default::default()
    };
    let mut omitted_water = 0;
    let mut water_bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for draw in draws {
        if track && !include_batches && draw.material == b"batchmaterial" {
            omitted_draws += 1;
            continue;
        }
        if water.contains(draw.material) {
            omitted_water += 1;
            for p in &sources[draw.source].positions[draw.vertices.clone()] {
                water_bounds.0 = water_bounds.0.min(Vec3::from_array(*p));
                water_bounds.1 = water_bounds.1.max(Vec3::from_array(*p));
            }
            continue;
        }
        let source = &sources[draw.source];
        let positions = source.positions[draw.vertices.clone()].to_vec();
        let normals = if source.normals.is_empty() {
            vec![]
        } else {
            source.normals[draw.vertices.clone()].to_vec()
        };
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        for p in &positions {
            let p = Vec3::from_array(scene::transform_point(&draw.transform, *p));
            bounds.0 = bounds.0.min(p);
            bounds.1 = bounds.1.max(p);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        if !source.texcoords.is_empty() {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_UV_0,
                source.texcoords[draw.vertices.clone()].to_vec(),
            );
        }
        if track
            && decal_materials.contains(std::str::from_utf8(draw.material)?)
            && !source.colors_argb.is_empty()
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR,
                track_decals::colours(&source.colors_argb[draw.vertices.clone()]));
        }
        triangle_count += draw.indices.len() / 3;
        mesh.insert_indices(Indices::U16(draw.indices));
        if normals.is_empty() || normals.iter().any(|n| n.iter().any(|v| !v.is_finite())) {
            mesh.compute_smooth_normals();
            fallback_count += 1;
        } else {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        }
        if !track
            && let Some(controls) = car_materials::shader_controls(source, draw.vertices.clone())
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, controls);
        }
        if !track
            && lod == "LOD0_"
            && matches!(draw.material, b"Tyre Tread" | b"Head Lights Pod" | b"Rear Lights Pod" | b"Head Lights Glass" | b"Rear Lights Glass")
            && let Some(tangents) = car_materials::tread_tangents(source, draw.vertices.clone())
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
        }
        parts.push(Part {
            name: String::from_utf8(draw.id.to_vec())?,
            joint: String::from_utf8(draw.joint.to_vec())?,
            material: String::from_utf8(draw.material.to_vec())?,
            mesh,
            matrices: vec![Mat4::from_cols_array(&draw.transform)],
            wheel: if track { None } else { wheel_joint(draw.joint) },
        });
    }
    let mut textures = BTreeMap::new();
    let mut lamp_general = None;
    let texture_paths = if track {
        vec![mesh_path.to_owned()]
    } else {
        vec![model.livery(livery), model.file("_gen_high.pssg")]
    };
    for path in texture_paths {
        let bytes = read(&root.join(&path))?;
        let tree = pssg::read_tree(&bytes)?;
        let is_general = !track && path == model.file("_gen_high.pssg");
        let mut general_ids = Vec::new();
        for texture in texture::read_textures(&tree)? {
            let id = String::from_utf8(texture.id.to_vec())?;
            if is_general { general_ids.push(id.clone()); }
            let (dds, levels) = texture.validated_dds();
            println!(
                "texture {:?} validated_mip_levels={levels}",
                String::from_utf8_lossy(texture.id)
            );
            if textures
                .insert(id, dds)
                .is_some()
            {
                return Err("duplicate texture ID".into());
            }
        }
        if is_general {
            lamp_general = Some(lamp_association::Bank::from_ids(&path, general_ids));
        }
    }
    for part in &parts {
        if !track {
            let name = diffuse(&part.material, model)
                .ok_or_else(|| format!("unknown car material {:?}", part.material))?;
            bindings.insert(part.material.clone(), name);
        }
        let Some(name) = bindings.get(&part.material) else {
            if track && part.material == "batchmaterial" {
                continue;
            }
            return Err(format!("unresolved diffuse material {:?}", part.material).into());
        };
        if !textures.contains_key(name) && !shared.contains(name) {
            return Err(format!("missing diffuse texture: {name}").into());
        }
    }
    println!(
        "scene track={track} LOD={lod} draws={} omitted_unresolved_batch_draws={omitted_draws} omitted_water_draws={omitted_water} water_bounds={water_bounds:?} triangles={triangle_count} normal_fallback_draws={fallback_count} bounds={:?}..{:?} textures={}",
        parts.len(),
        bounds.0,
        bounds.1,
        textures.len()
    );
    let mut car = Car {
        parts,
        textures,
        bindings,
        decal_materials,
        object_glass_materials: Default::default(),
        object_two_sided_materials: Default::default(),
        object_opaque_csm_materials: Default::default(),
        object_emissive_materials: Default::default(),
        emissive_time: 0.,
        center: (bounds.0 + bounds.1) * 0.5,
        radius: (bounds.1 - bounds.0).length() * 0.5,
        track,
        liveries: Vec::new(),
        low_lods: Vec::new(),
        ornament_lods: Default::default(),
        reflections: Default::default(),
        piece_skins: Default::default(),
        lamp_associations: Vec::new(),
    };
    if !track {
        let bank = lamp_general.ok_or("actual general-bank metadata absent")?;
        let association = lamp_association::Package::read(&tree, mesh_path, bank)
            .with_sections(lamp_sections);
        association.report();
        car.lamp_associations.push(association);
        // The original's material tuning, read once (car_reflection_overlay::Tuning).
        static TUNING: std::sync::OnceLock<Option<car_reflection_overlay::Tuning>> =
            std::sync::OnceLock::new();
        let tuning = TUNING.get_or_init(|| match car_reflection_overlay::Tuning::read(root) {
            Ok(tuning) => {
                println!("car_reflections tuning=raceload.jpk#materials.xml");
                Some(tuning)
            }
            Err(error) => {
                eprintln!("car_reflections tuning unavailable: {error}");
                None
            }
        });
        for shader in material::read_constants(&tree)? {
            let name = String::from_utf8_lossy(shader.shader);
            let tuned = tuning.as_ref().and_then(|t| t.record(&name));
            if let Some(controls) =
                car_reflection_overlay::Controls::from_constants(shader.group, &shader.values, tuned)
            {
                car.reflections
                    .insert(String::from_utf8(shader.shader.to_vec())?, controls);
            }
        }
    }
    if objects {
        append_objects(root, route, &mut car)?;
    }
    Ok(car)
}
fn append_land(
    root: &Path,
    route: &Route,
    model: &CarModel,
    car: &mut Car,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = route.track_file("land.pssg");
    let bytes = read(&root.join(&file))?;
    let tree = pssg::read_tree(&bytes)?;
    if scene::is_empty_optional_static_package(&tree)? {
        println!("source_land appended=false draws=0 source={file} reason=valid-empty-optional-package physics=unchanged");
        return Ok(());
    }
    let land = load_package(root, (route, model, 0), "LOD0_", true, false, &file, false)?;
    let draws = land.parts.len();
    for mut part in land.parts {
        part.name = format!("land/{}", part.name);
        part.material = format!("land/{}", part.material);
        car.parts.push(part);
    }
    for name in land.decal_materials {
        car.decal_materials.insert(format!("land/{name}"));
    }
    for (name, texture) in land.bindings {
        car.bindings
            .insert(format!("land/{name}"), format!("land/{texture}"));
    }
    for (name, texture) in land.textures {
        car.textures.insert(format!("land/{name}"), texture);
    }
    println!(
        "source_land appended=true draws={draws} source=land.pssg namespace=land physics=unchanged"
    );
    Ok(())
}
/// The route's own pieces (`route_N/routesplit.pssg`, docs/SKY.md section 8):
/// on the street tracks the layout's road and kerbs (Washington route 0:
/// 214 draws), on the circuits shadow proxies and a decal. Its diffuse maps
/// are the track's (`tracksplit.pssg#...`), already in `car`.
fn append_route_split(
    root: &Path,
    route: &Route,
    model: &CarModel,
    car: &mut Car,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = route.file("routesplit.pssg");
    if !grid_formats::game_fs::is_file(root.join(&file)) {
        return Ok(());
    }
    let split = load_package(root, (route, model, 0), "LOD0_", true, false, &file, false)?;
    let draws = split.parts.len();
    for mut part in split.parts {
        part.name = format!("route/{}", part.name);
        part.material = format!("route/{}", part.material);
        car.parts.push(part);
    }
    for (name, texture) in split.bindings {
        let texture = if split.textures.contains_key(&texture) {
            format!("route/{texture}")
        } else if car.textures.contains_key(&texture) {
            texture
        } else {
            return Err(format!("{file}: missing shared diffuse texture {texture}").into());
        };
        car.bindings.insert(format!("route/{name}"), texture);
    }
    for (name, texture) in split.textures {
        car.textures.insert(format!("route/{name}"), texture);
    }
    println!(
        "source_route_split appended=true draws={draws} source={file} namespace=route physics=unchanged"
    );
    Ok(())
}
/// `sscanf(value, "%f")` as 0x9522F0 reads `lod_distance_0N`: the longest
/// leading number (Okutama route 4 has `150.0.00`, read as 150); none
/// leaves the field unchanged.
fn scan_f32(value: &str) -> Option<f32> {
    let v = value.trim_start();
    let end = v
        .find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c)))
        .unwrap_or(v.len());
    (1..=end).rev().find_map(|i| v[..i].parse::<f32>().ok())
}

/// The ornament types and instances of a route (docs/TRACK_LOD.md): level
/// counts from the library, distances from `ornament_attributes.xml`, the
/// `scenery` category from `ornaments.bin` and each instance's world box.
fn ornament_types(
    root: &Path,
    route: &Route,
    placement_bytes: &[u8],
    placements: &ornaments::Ornaments,
    draws: &[(u8, scene::Draw)],
) -> Result<ornament_lod::Levels, Box<dyn std::error::Error>> {
    let mut distances: BTreeMap<String, [f32; 3]> = BTreeMap::new();
    let path = root.join(route.file("ornament_attributes.xml"));
    if grid_formats::game_fs::is_file(&path) {
        let bytes = read(&path)?;
        let document = binxml::read(&bytes)?;
        for element in document.elements.iter().filter(|e| e.name == "ornament_attributes") {
            let field = |key: &str| element.attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
            let Some(name) = field("name") else { continue };
            let mut d = ornament_lod::DEFAULT_DISTANCES;
            for (i, value) in d.iter_mut().enumerate() {
                if let Some(v) = field(&format!("lod_distance_0{i}")).and_then(scan_f32) {
                    *value = v;
                }
            }
            distances.insert(name.to_owned(), d);
        }
    }
    let mut levels: BTreeMap<&[u8], u8> = BTreeMap::new();
    for (level, draw) in draws {
        if let Some(p) = draw.prototype {
            let n = levels.entry(p).or_default();
            *n = (*n).max(level + 1);
        }
    }
    let mut result = ornament_lod::Levels::default();
    let mut missing = 0;
    for p in &placements.prototypes {
        let root_name = [p.name, b" Root".as_slice()].concat();
        // +44: offset of the category string, 0xFFFFFFFF for none (0x980830).
        let category = placement_bytes
            .get(p.opaque_words[0] as usize..)
            .and_then(|b| b.split(|&c| c == 0).next());
        let name = String::from_utf8_lossy(p.name);
        let d = distances.get(name.as_ref()).copied().unwrap_or_else(|| {
            missing += 1;
            ornament_lod::DEFAULT_DISTANCES
        });
        let kind = result.types.len() as u32;
        result.types.push(ornament_lod::Type {
            distances: d,
            levels: levels.get(root_name.as_slice()).copied().unwrap_or(1),
            scenery: category == Some(b"scenery".as_slice()),
            impostor: false,
        });
        let [x0, y0, z0, x1, y1, z1] = p.bounds;
        let (a, b) = (Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1));
        let (lo, hi) = (a.min(b), a.max(b));
        for placement in &p.transforms {
            let m = Mat4::from_cols_array(placement);
            let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for c in 0..8 {
                let corner = Vec3::select(BVec3::new(c & 1 != 0, c & 2 != 0, c & 4 != 0), hi, lo);
                let w = m.transform_point3(corner);
                min = min.min(w);
                max = max.max(w);
            }
            result.instances.push(ornament_lod::Instance { kind, min, max });
        }
    }
    println!(
        "ornament_types types={} instances={} scenery={} without_attributes={missing}",
        result.types.len(),
        result.instances.len(),
        result.types.iter().filter(|t| t.scenery).count()
    );
    Ok(result)
}
fn append_objects(
    root: &Path,
    route: &Route,
    car: &mut Car,
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = read(&root.join(route.track_file("objects.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    // Static meshes plus the skinned damage meshes broken pieces draw (F566).
    let sources = mesh::read_object_meshes(&tree)?;
    let lod = ornament_lod::enabled();
    let draws: Vec<(u8, scene::Draw)> = if lod {
        scene::read_object_level_draws(&tree, &sources)?
    } else {
        scene::read_object_draws(&tree, &sources)?
            .into_iter()
            .map(|d| (0, d))
            .collect()
    };
    car.object_glass_materials.extend(object_materials::glass_materials(&tree)?);
    car.object_two_sided_materials.extend(object_materials::two_sided_materials(&tree)?);
    car.object_opaque_csm_materials.extend(object_materials::opaque_csm_materials(&tree)?);
    // A shader table the constants reader rejects keeps the objects drawn
    // without their maps, and says so.
    match object_materials::emissive_materials(&tree) {
        Ok(emissive) => car.object_emissive_materials.extend(emissive),
        Err(error) => println!("object_emissive error={error}"),
    }
    let mode = grid_tools::time_of_day::Mode::for_route(root, route).unwrap_or(grid_tools::time_of_day::Mode::None);
    let timeline = match mode {
        grid_tools::time_of_day::Mode::Timeline => grid_tools::time_of_day::Timeline::load(root, route).ok().flatten(),
        _ => None,
    };
    car.emissive_time =
        object_materials::emissive_time(mode, timeline.as_ref(), sky::static_start());
    let light_shafts = object_materials::light_shaft_materials(&tree)?;
    let mut light_shaft_draws = 0;
    let placement_bytes = read(&root.join(route.file("ornaments.bin")))?;
    let placements = ornaments::read(&placement_bytes)?;
    // First instance index of each prototype.
    let mut lod_first: BTreeMap<String, u32> = BTreeMap::new();
    if lod {
        car.ornament_lods = ornament_types(root, route, &placement_bytes, &placements, &draws)?;
        let mut first = 0u32;
        for p in &placements.prototypes {
            lod_first.insert(format!("{} Root", String::from_utf8_lossy(p.name)), first);
            first += p.transforms.len() as u32;
        }
    }
    let transforms: BTreeMap<_, _> = placements
        .prototypes
        .iter()
        .map(|p| {
            (
                format!("{} Root", String::from_utf8_lossy(p.name)),
                &p.transforms,
            )
        })
        .collect();
    let mut selected = std::collections::BTreeSet::new();
    let mut unplaced = std::collections::BTreeSet::new();
    let mut draw_count = 0;
    let mut triangles = 0;
    for binding in material::read_texture_bindings(&tree)? {
        if binding.sampler == b"TDiffuseAlphaMap" {
            let name = format!("objects/{}", String::from_utf8(binding.shader.to_vec())?);
            let container = binding
                .container
                .ok_or("object diffuse binding needs a container")?;
            if ![
                b"objectstextures.pssg".as_slice(),
                b"lemans_sponsors.pssg",
                b"sponsor_minor.pssg",
                b"sponsor_event.pssg",
            ]
            .contains(&container)
            {
                return Err("unsupported object texture container".into());
            }
            if car
                .bindings
                .insert(
                    name,
                    format!(
                        "{}#{}",
                        String::from_utf8(container.to_vec())?,
                        String::from_utf8(binding.texture.to_vec())?
                    ),
                )
                .is_some()
            {
                return Err("duplicate object diffuse binding".into());
            }
        }
    }
    for (level, draw) in draws {
        let prototype =
            String::from_utf8(draw.prototype.ok_or("object prototype absent")?.to_vec())?;
        let Some(placements) = transforms.get(&prototype) else {
            unplaced.insert(prototype);
            continue;
        };
        selected.insert(prototype.clone());
        if placements.is_empty() {
            continue;
        }
        let source = &sources[draw.source];
        let name = format!("objects/{}", String::from_utf8(draw.material.to_vec())?);
        if !car.bindings.contains_key(&name) {
            return Err(format!("unresolved object diffuse binding {name}").into());
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
        if !source.texcoords.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, source.texcoords.clone());
        }
        // light_shafts.rs scrolls dust on UV1 and fades by vertex alpha.
        if light_shafts.contains(&name) {
            light_shaft_draws += 1;
            let dust = source.additional_texcoords.first().cloned()
                .unwrap_or_else(|| source.texcoords.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, dust);
            let alpha: Vec<[f32; 4]> = if source.colors_argb.is_empty() {
                vec![[1.; 4]; source.positions.len()]
            } else {
                source.colors_argb.iter().map(|&[a, r, g, b]| [r, g, b, a].map(|c| f32::from(c) / 255.)).collect()
            };
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, alpha);
        }
        mesh.insert_indices(Indices::U16(draw.indices));
        if source.normals.is_empty() || source.nonfinite_normals != 0 {
            mesh.compute_smooth_normals();
        } else {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, source.normals.clone());
        }
        let matrices = placements
            .iter()
            .map(|placement| Mat4::from_cols_array(&scene::compose(&draw.transform, placement)))
            .collect::<Vec<_>>();
        draw_count += matrices.len();
        triangles += mesh.count_vertices();
        let part_name = if lod {
            let name = format!("ornament/{level}/{}", String::from_utf8_lossy(draw.id));
            let first = lod_first[&prototype];
            let instances = (first..first + matrices.len() as u32).collect();
            if car.ornament_lods.parts.insert(name.clone(), (level, instances)).is_some() {
                return Err(format!("duplicate ornament level draw {name}").into());
            }
            name
        } else {
            String::from_utf8(draw.id.to_vec())?
        };
        car.parts.push(Part {
            name: part_name,
            joint: String::new(),
            material: name,
            mesh,
            matrices,
            wheel: None,
        });
    }
    for prototype in &placements.prototypes {
        let name = format!("{} Root", String::from_utf8_lossy(prototype.name));
        if !prototype.transforms.is_empty() && !selected.contains(&name) {
            return Err(format!("static prototype has no selected geometry {name}").into());
        }
    }
    for (container, path) in [
        ("objectstextures.pssg", route.track_file("patchup_ot.pssg")),
        (
            "lemans_sponsors.pssg",
            route.track_file("lemans_sponsors.pssg"),
        ),
        (
            "sponsor_minor.pssg",
            "track_sponsors/tag_heuer/sponsor_minor.pssg".into(),
        ),
        (
            "sponsor_event.pssg",
            "track_sponsors/bridgestone/sponsor_event.pssg".into(),
        ),
    ] {
        // Not every track ships the Le Mans sponsor package (Long Beach has
        // none); a binding that needs it still fails as unresolved below.
        if container == "lemans_sponsors.pssg" && !grid_formats::game_fs::is_file(root.join(&path)) {
            continue;
        }
        let bytes = read(&root.join(path))?;
        let tree = pssg::read_tree(&bytes)?;
        for texture in texture::read_textures(&tree)? {
            let name = format!("{container}#{}", String::from_utf8(texture.id.to_vec())?);
            let (dds, _) = texture.validated_dds();
            if let Some(existing) = car.textures.get(&name) {
                if existing != &dds {
                    return Err(format!("conflicting shared texture {name}").into());
                }
            } else {
                car.textures.insert(name, dds);
            }
        }
    }
    for (material, texture) in &car.bindings {
        if material.starts_with("objects/") && !car.textures.contains_key(texture) {
            return Err(format!("object texture unresolved {texture}").into());
        }
    }
    println!(
        "objects static_sources={} placed_draws={draw_count} light_shaft_draws={light_shaft_draws} unique_geometry_vertices={triangles} static_placements={} total_header_instances={} omitted_entity_instances={} textures={}",
        sources.len(),
        placements
            .prototypes
            .iter()
            .map(|p| p.transforms.len())
            .sum::<usize>(),
        placements.total_instances,
        placements.total_instances as usize
            - placements
                .prototypes
                .iter()
                .map(|p| p.transforms.len())
                .sum::<usize>(),
        car.textures.len()
    );
    println!("unplaced library prototypes={unplaced:?}");
    append_entities(root, route, car, &tree, &sources)?;
    Ok(())
}
fn append_entities(
    root: &Path,
    route: &Route,
    car: &mut Car,
    objects: &pssg::Tree<'_>,
    sources: &[mesh::Mesh<'_>],
) -> Result<(), Box<dyn std::error::Error>> {
    let placement_bytes = read(&root.join(route.file("objects.ens")))?;
    let type_bytes = read(&root.join(route.track_file("objecttypes.pssg")))?;
    let placement_tree = pssg::read_tree(&placement_bytes)?;
    let type_tree = pssg::read_tree(&type_bytes)?;
    let entities = entities::read(&placement_tree, &type_tree)?;
    if let Err(error) = route_cloth_cache::append(root, route, car, &type_tree, objects, &entities) {
        eprintln!("route cloth unavailable: {error}");
    }
    // Breakable entities draw their intact state as their own parts.
    let catalog = dynamic_props::catalog(root, route);
    let breakables = catalog
        .as_ref()
        .map(dynamic_props::by_entity)
        .unwrap_or_default();
    let mut placements: BTreeMap<&[u8], Vec<dynamic_props::Placement>> = BTreeMap::new();
    let mut cloth = 0;
    let mut boxes = 0;
    let mut cylinders = 0;
    let mut spheres = 0;
    let mut links = 0;
    for (index, entity) in entities.iter().enumerate() {
        cloth += entity.cloth.len();
        links += entity.links;
        for renderable in &entity.renderables {
            if renderable.container != b"objects.pssg" {
                return Err("unsupported entity renderable container".into());
            }
            placements
                .entry(renderable.node)
                .or_default()
                .push((entity.transform, breakables.get(&index).copied()));
            for shape in &renderable.shapes {
                match shape.primitive {
                    entities::Primitive::Box { .. } => boxes += 1,
                    entities::Primitive::Cylinder { .. } => cylinders += 1,
                    entities::Primitive::Sphere { .. } => spheres += 1,
                }
            }
        }
    }
    let mut draw_count = 0;
    let mut triangles = 0;
    let closest_lod = scene::read_object_draws(objects, sources)?;
    let mut provisional_lod_instances = 0;
    let mut omitted_empty = 0;
    let mut omitted_unbound = 0;
    for (node, placements) in &placements {
        let mut draws = scene::read_renderable_draws(objects, sources, node)?;
        if draws.is_empty() {
            // A startup renderable holding anchors but no mesh (armco, tyre
            // stacks, cushions): draw its object's intact closest LOD, the
            // enclosing ROOTNODE's (F702). Until F702 the root was guessed
            // from a `<stem>_default_NN` name, which missed every armco
            // section and end (`armco_main_section_default`) and the
            // cushions: invisible barriers, on Washington 1,042 of 1,479
            // entities. Runtime substitution itself remains untraced [I].
            let Some(prototype) = scene::enclosing_root(objects, node) else {
                if route.is_default() {
                    return Err(format!(
                        "empty entity renderable {}",
                        String::from_utf8_lossy(node)
                    )
                    .into());
                }
                omitted_empty += placements.len();
                continue;
            };
            draws = closest_lod
                .iter()
                .filter(|d| d.prototype == Some(prototype))
                .cloned()
                .collect();
            if draws.is_empty() && !route.is_default() {
                omitted_empty += placements.len();
                continue;
            }
            if draws.is_empty() {
                return Err("provisional intact LOD unavailable".into());
            }
            provisional_lod_instances += placements.len();
            println!(
                "provisional entity intact LOD {:?} instances={}",
                String::from_utf8_lossy(prototype),
                placements.len()
            );
        }
        for draw in draws {
            let source = &sources[draw.source];
            let material = format!("objects/{}", String::from_utf8(draw.material.to_vec())?);
            if !car.bindings.contains_key(&material) {
                // Haruna's flag_a_01 has no diffuse binding; other routes omit
                // the draw (counted), the default route stays strict.
                if route.is_default() {
                    return Err(format!("unresolved entity material {material}").into());
                }
                omitted_unbound += 1;
                continue;
            }
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
            if !source.texcoords.is_empty() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, source.texcoords.clone());
            }
            triangles += draw.indices.len() / 3;
            mesh.insert_indices(Indices::U16(draw.indices));
            if source.normals.is_empty() || source.nonfinite_normals != 0 {
                mesh.compute_smooth_normals();
            } else {
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, source.normals.clone());
            }
            for (placement, breakable) in placements {
                if let Some(b) = breakable {
                    draw_count += 1;
                    car.parts.push(Part {
                        name: dynamic_props::intact_name(*b, node, draw.id),
                        material: material.clone(),
                        mesh: mesh.clone(),
                        matrices: vec![Mat4::from_cols_array(&scene::compose(
                            &draw.transform,
                            placement,
                        ))],
                        wheel: None,
                        joint: String::new(),
                    });
                }
            }
            let matrices = placements
                .iter()
                .filter(|(_, breakable)| breakable.is_none())
                .map(|(placement, _)| {
                    Mat4::from_cols_array(&scene::compose(&draw.transform, placement))
                })
                .collect::<Vec<_>>();
            if matrices.is_empty() {
                continue;
            }
            draw_count += matrices.len();
            car.parts.push(Part {
                name: format!(
                    "entity/{}/{}",
                    String::from_utf8_lossy(node),
                    String::from_utf8_lossy(draw.id)
                ),
                joint: String::new(),
                material,
                mesh,
                matrices,
                wheel: None,
            });
        }
    }
    println!(
        "entities placements={} initial_renderables={} unique_renderables={} placed_draws={draw_count} unique_geometry_triangles={triangles} collision_boxes={boxes} collision_cylinders={cylinders} omitted_cloth_components={cloth} unimplemented_entity_links={links} provisional_lod_instances={provisional_lod_instances}",
        entities.len(),
        placements.values().map(Vec::len).sum::<usize>(),
        placements.len()
    );
    if omitted_unbound > 0 {
        println!("entities omitted_unbound_material_draws={omitted_unbound}");
    }
    if spheres > 0 {
        // Static spheres (Milan and Detroit balloons) are route collision.
        println!("entities collision_spheres={spheres}");
    }
    if omitted_empty > 0 {
        println!("entities omitted_empty_renderable_instances={omitted_empty}");
    }
    if let Some(catalog) = &catalog {
        dynamic_props::append_pieces(car, catalog, objects, sources)?;
    }
    Ok(())
}
/// Structural admission for the shared source-material renderer. No model,
/// route, lamp mode, diagnostic token, slot count or new option participates.
#[derive(Clone, Copy)]
struct EnhancedMaterialContext {
    reflection_calibration: bool,
    track: bool,
    drive: bool,
    collision: bool,
    headless: bool,
}
fn shared_source_material_scene(settings: &graphics::Settings, scene: EnhancedMaterialContext) -> bool {
    settings.enhanced()
        && settings.layered_car
        && settings.layered_track
        // These unrelated pilots still select diagnostic-specific sources/context.
        && settings.paint_environment == 0.
        && !scene.reflection_calibration
        && (scene.track || scene.drive)
        && !scene.collision
        && !scene.headless
}
/// Android's fixed frame cap, `[video] refresh_hz` (F378, refresh_pace.rs);
/// none on the desktop, where the setting is the Android hint only.
pub(crate) fn android_cap(profile: &settings::Settings) -> Option<f32> {
    if cfg!(target_os = "android") { profile.video_refresh_hz() } else { None }
}

#[bevy_main]
fn main() {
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
    #[cfg(target_os = "android")]
    android::init();
    // Mobile preset: more compute threads, before Bevy creates its pools.
    // Not for the player's text-only answers, whose output launchers read.
    #[cfg(not(target_os = "android"))]
    let text_only = matches!(
        start,
        player::Start::Help | player::Start::Version | player::Start::ListTracks
    );
    #[cfg(target_os = "android")]
    let text_only = false;
    if !text_only {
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
            player::Start::ListTracks => done(event_menu::list_routes(&without("--list-tracks")).map(|()| 0)),
            player::Start::Career => done(career_screen::supervise(&args)),
            _ => {
                player::set_quick_start(&args);
                done(if dev::var("GRID_FRONT_END").is_ok_and(|v| v == "processes") {
                    event_menu::supervise(&args)
                } else {
                    front_end_host::run(&args)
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
    // `--career`: the career screen and its races (career_screen.rs).
    #[cfg(not(target_os = "android"))]
    if args.first().is_some_and(|a| a == "--career") {
        match career_screen::supervise(&args[1..]) {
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

/// The game folder: `[game] root` / `--game-root`, else on Android the data
/// pushed or imported into the app's storage (docs/ANDROID.md), else the
/// Steam libraries.
fn game_root(root: Option<PathBuf>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = match root {
        Some(root) => root,
        None if cfg!(target_os = "android") => settings::data_dir().join("Grid"),
        None => grid_tools::install::discover(&grid_tools::install::steam_roots()).map_err(
            GameInstallNotFound,
        )?,
    };
    install_mods(&root);
    Ok(root)
}

#[derive(Debug)]
struct GameInstallNotFound(Vec<PathBuf>);

impl std::fmt::Display for GameInstallNotFound {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "GRID was not found in the Steam libraries ({:?}); set [game] root in the settings file or pass --game-root", self.0)
    }
}

impl std::error::Error for GameInstallNotFound {}

/// Applies the player's mods folder over `root` once per process (docs/MODS.md),
/// with one `mods ...` summary line. Without mod files nothing is installed and
/// every read takes the original path.
fn install_mods(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(dir) = settings::mods_dir() else {
            println!("mods off");
            return;
        };
        match grid_formats::game_fs::Overlay::scan(root, &dir) {
            Ok(overlay) => {
                println!("{}", overlay.report().line());
                grid_formats::game_fs::install(overlay);
            }
            Err(error) => eprintln!("mods dir={}: {error}; running without mods", dir.display()),
        }
    });
}
fn load_collision(root: &Path, route: &Route) -> Result<Car, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(route.file("track.jpk")))?;
    let archive = jpk::inspect(&bytes)?;
    let mut parts = Vec::new();
    let mut bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut vertices = 0;
    let mut triangles = 0;
    let mut materials = std::collections::BTreeSet::new();
    for entry in &archive.entries {
        if !entry.name.ends_with(b".vcqtc")
            || entry.uncompressed_size as usize != entry.stored_data.len()
        {
            return Err("unsupported track collision entry".into());
        }
        let chunk = collision::read_vcqtc(&bytes[entry.stored_data.clone()])?;
        vertices += chunk.positions.len();
        triangles += chunk.triangles.len();
        for &p in &chunk.positions {
            let p = Vec3::from_array(p);
            bounds.0 = bounds.0.min(p);
            bounds.1 = bounds.1.max(p);
        }
        for (i, material) in chunk.materials.iter().enumerate() {
            let indices: Vec<u16> = chunk
                .triangles
                .iter()
                .filter(|t| t.material as usize == i)
                .flat_map(|t| t.indices)
                .collect();
            if indices.is_empty() {
                continue;
            }
            let material = format!(
                "collision/{}",
                std::str::from_utf8(material)?.trim_end_matches('\0')
            );
            materials.insert(material.clone());
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, chunk.positions.clone());
            mesh.insert_indices(Indices::U16(indices));
            mesh.compute_smooth_normals();
            parts.push(Part {
                name: format!("collision/{}", String::from_utf8_lossy(entry.name)),
                joint: String::new(),
                material,
                mesh,
                matrices: vec![Mat4::IDENTITY],
                wheel: None,
            });
        }
    }
    println!(
        "collision chunks={} vertices={vertices} triangles={triangles} material_groups={} codes={materials:?} bounds={:?}..{:?}",
        archive.entries.len(),
        parts.len(),
        bounds.0,
        bounds.1
    );
    Ok(Car {
        parts,
        textures: BTreeMap::new(),
        bindings: BTreeMap::new(),
        decal_materials: Default::default(),
        object_glass_materials: Default::default(),
        object_two_sided_materials: Default::default(),
        object_opaque_csm_materials: Default::default(),
        object_emissive_materials: Default::default(),
        emissive_time: 0.,
        center: (bounds.0 + bounds.1) * 0.5,
        radius: (bounds.1 - bounds.0).length() * 0.5,
        track: true,
        liveries: Vec::new(),
        low_lods: Vec::new(),
        ornament_lods: Default::default(),
        reflections: Default::default(),
        piece_skins: Default::default(),
        lamp_associations: Vec::new(),
    })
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
fn grid_slot(root: &Path, route: &Route, name: &str) -> Result<Mat4, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(route.file("grids.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let marker = grid_formats::grid::read_slot(&tree, name.as_bytes(), route.subroute())?;
    let transform = marker.horizontal_preview()?;
    println!(
        "grid marker {name} raw_matrix={:?} corners={:?} forward={:?}; horizontal preview only, final contact height/offset pending",
        marker.raw_transform, marker.corners, marker.forward
    );
    Ok(Mat4::from_cols_array(&transform))
}
/// Append field model `m`'s parts, materials and textures under
/// [`model_prefix`]; `anchor` places that model's NED coordinates.
fn append_car(
    root: &Path,
    lod: &str,
    car: &mut Car,
    anchor: Mat4,
    model: &CarModel,
    m: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let prefix = model_prefix(m);
    let mut source = load(root, &Route::default(), (model, 0), lod, false, false)?;
    for part in &mut source.parts {
        part.material = format!("{prefix}{}", part.material);
        for matrix in &mut part.matrices {
            *matrix = anchor * *matrix;
        }
    }
    for (name, data) in source.textures {
        car.textures.insert(format!("{prefix}{name}"), data);
    }
    for (name, texture) in source.bindings {
        car.bindings
            .insert(format!("{prefix}{name}"), format!("{prefix}{texture}"));
    }
    for association in source.lamp_associations {
        let association = association.in_namespace(&prefix);
        association.report();
        car.lamp_associations.push(association);
    }
    for (name, controls) in source.reflections {
        car.reflections.insert(format!("{prefix}{name}"), controls);
    }
    car.parts.extend(source.parts);
    while car.low_lods.len() <= m {
        car.low_lods.push(LowLod::default());
    }
    let low = low_lod(root, model, anchor, &prefix, &car.bindings);
    if let Some(association) = &low.lamp_association { association.report(); }
    println!(
        "car_lod model={m} low_file={} shadow_triangles={} parts={}",
        model.file("_lowLOD.pssg"),
        low.shadow
            .as_ref()
            .and_then(|m| m.indices())
            .map_or(0, |i| i.len() / 3),
        low.parts.len()
    );
    car.low_lods[m] = low;
    Ok(())
}
/// A model's low-detail file for its opponents (docs/CAR_LOD.md): levels 2..5
/// as parts placed like the LOD0 parts (`anchor` times the draw matrix,
/// materials under `prefix`, only materials the LOD0 parts have), and the
/// shadow caster as in the original (0x9CB5B0 pass 0x401), the coarsest level
/// (LOD5 `main_body`) merged into one position mesh. Empty without a low file;
/// that model keeps LOD0 and its parts' own shadows.
fn low_lod(
    root: &Path,
    model: &CarModel,
    anchor: Mat4,
    prefix: &str,
    bindings: &BTreeMap<String, String>,
) -> LowLod {
    let mut low = LowLod::default();
    let Ok(bytes) = read(&root.join(model.file("_lowLOD.pssg"))) else {
        return low;
    };
    let Ok(tree) = pssg::read_tree(&bytes) else {
        return low;
    };
    low.lamp_association = Some(
        lamp_association::Package::read(
            &tree, &model.file("_lowLOD.pssg"),
            lamp_association::Bank::load(root, &model.file("_gen_low.pssg")),
        ).in_namespace(prefix),
    );
    let sources = match mesh::read_meshes(&tree) {
        Ok(sources) => sources,
        Err(error) => {
            low.lamp_association = low.lamp_association.take().map(|package|
                package.with_sections(Err(format!("low mesh reader unavailable: {error}"))));
            return low;
        }
    };
    let mut section_metadata = Vec::new();
    let mut section_errors = Vec::new();
    for level in 2..=5u8 {
        let bundle = format!("LOD{level}_");
        let draws = match scene::read_draws(&tree, &sources, bundle.as_bytes()) {
            Ok(draws) => draws,
            Err(error) => {
                if (0..tree.nodes.len()).any(|i| tree.name(i) == b"MATRIXPALETTEBUNDLENODE"
                    && tree.string(i, b"id").is_ok_and(|id| id == bundle.as_bytes())) {
                    section_errors.push(format!("{bundle}: present bundle reader unavailable: {error}"));
                }
                continue;
            }
        };
        match lamp_sections::read(&tree, &sources, &draws, format!("LOD{level}_").as_bytes()) {
            Ok(mut sections) => section_metadata.append(&mut sections),
            Err(error) => section_errors.push(format!("LOD{level}_: {error}")),
        }
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        for draw in &draws {
            let source = &sources[draw.source];
            let matrix = anchor * Mat4::from_cols_array(&draw.transform);
            let base = positions.len() as u32;
            positions.extend(
                source.positions[draw.vertices.clone()]
                    .iter()
                    .map(|p| matrix.transform_point3(Vec3::from_array(*p)).to_array()),
            );
            indices.extend(draw.indices.iter().map(|&i| base + u32::from(i)));
            let Ok(name) = std::str::from_utf8(draw.material) else {
                continue;
            };
            let material = format!("{prefix}{name}");
            if !bindings.contains_key(&material) {
                continue;
            }
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                source.positions[draw.vertices.clone()].to_vec(),
            );
            if !source.texcoords.is_empty() {
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_UV_0,
                    source.texcoords[draw.vertices.clone()].to_vec(),
                );
            }
            mesh.insert_indices(Indices::U16(draw.indices.clone()));
            let normals = if source.normals.is_empty() {
                vec![]
            } else {
                source.normals[draw.vertices.clone()].to_vec()
            };
            if normals.is_empty() || normals.iter().any(|n| n.iter().any(|v| !v.is_finite())) {
                mesh.compute_smooth_normals();
            } else {
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            }
            if let Some(controls) = car_materials::shader_controls(source, draw.vertices.clone()) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, controls);
            }
            if name == "Tyre Tread"
                && let Some(tangents) = car_materials::tread_tangents(source, draw.vertices.clone())
            {
                mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
            }
            low.parts.push((
                level,
                Part {
                    name: String::from_utf8_lossy(draw.id).into_owned(),
                    joint: String::from_utf8_lossy(draw.joint).into_owned(),
                    material,
                    mesh,
                    matrices: vec![matrix],
                    wheel: wheel_joint(draw.joint),
                },
            ));
        }
        // The coarsest level present casts the shadow.
        if !indices.is_empty() {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_indices(Indices::U32(indices));
            mesh.compute_smooth_normals();
            low.shadow = Some(mesh);
        }
    }
    if let Some(package) = low.lamp_association.take() {
        let sections = if section_errors.is_empty() { Ok(section_metadata) } else { Err(section_errors.join("; ")) };
        let package = package.with_sections(sections);
        package.report();
        low.lamp_association = Some(package);
    }
    low
}
/// Shipped high-detail liveries `livery_00..` of a model (Lacetti 10, BMW 13).
/// The installation's own: liveries a mod adds are the player's choice only
/// (docs/MODS.md section 5), so the opponents' field stays the original's.
fn livery_count(root: &Path, model: &CarModel) -> usize {
    (0..100)
        .take_while(|&i| root.join(model.livery(i)).is_file())
        .count()
}
/// Opponent `k`'s livery index: the series entry's, else its own shipped
/// livery (01, 02, ...; the player keeps 00). An opponent in the player's
/// car whose own livery is the player's chosen one wears 00 instead.
fn opponent_livery(
    root: &Path,
    model: &CarModel,
    series_liveries: &[Option<usize>],
    k: usize,
    player: (&CarModel, usize),
) -> usize {
    let count = livery_count(root, model).max(1);
    series_liveries.get(k - 1).copied().flatten().filter(|&i| i < count).unwrap_or_else(|| {
        let own = k % count;
        if own != 0 && own == player.1 && model.stem() == player.0.stem() { 0 } else { own }
    })
}
/// The player's livery number: `wanted` when its high-detail package
/// exists (from the installation or a mod), else 00. Logs the choice when it
/// is not the default.
fn choose_player_livery(root: &Path, model: &CarModel, wanted: usize) -> usize {
    if wanted == 0 {
        return 0;
    }
    if !grid_formats::game_fs::is_file(root.join(model.livery(wanted))) {
        println!("player_livery wanted={wanted:02} car={} missing; using 00", model.stem());
        return 0;
    }
    let source = grid_formats::game_fs::extra_liveries(model.stem())
        .into_iter()
        .find(|(n, _)| *n == wanted)
        .map_or_else(|| "install".to_owned(), |(_, m)| format!("mod:{m}"));
    println!("player_livery index={wanted:02} car={} source={source}", model.stem());
    wanted
}

/// Livery package `livery_NN` of field model `m`, keyed like its textures.
fn load_livery(
    root: &Path,
    model: &CarModel,
    m: usize,
    index: usize,
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(model.livery(index)))?;
    let tree = pssg::read_tree(&bytes)?;
    let mut out = BTreeMap::new();
    for texture in texture::read_textures(&tree)? {
        let (dds, _) = texture.validated_dds();
        out.insert(
            format!(
                "{}{}",
                model_prefix(m),
                String::from_utf8(texture.id.to_vec())?
            ),
            dds,
        );
    }
    Ok(out)
}
/// NED-to-physical translation of a runtime's car model: model wheel
/// coordinates are NED coordinates and the constructor shifts them into its
/// local physical frame.
fn model_offset(runtime: &grid_tools::source_vehicle::Runtime) -> Mat4 {
    let owner = &runtime.state.car.owner.vehicle;
    Mat4::from_translation(Vec3::new(
        f32::from_bits(owner[0x1630 / 4]),
        f32::from_bits(owner[0x1634 / 4]) - f32::from_bits(owner[0x1564 / 4]),
        f32::from_bits(owner[0x1638 / 4]),
    ))
}
/// Grid-fill seed of a series event: GRID_SERIES_SEED, else the clock
/// (docs/SERIES.md "Grid fill").
fn series_seed(profile: Option<u32>) -> u32 {
    crate::dev::var("GRID_SERIES_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(profile)
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u32)
        })
}
/// The race engineer's drivers: entry 0 is the player, entry k opponent k. `teammate` is the
/// career profile's opponent number (0 none); a career race has it, others do not.
fn speech_identities(root: &Path, opponents: &[Option<i32>], teammate: Option<usize>) -> grid_tools::speech::Identities {
    if opponents.iter().all(Option::is_none) {
        return grid_tools::speech::Identities { teammate_number: if teammate.is_some() { 0 } else { -1 }, ..Default::default() };
    }
    let drivers: Vec<Option<i32>> = std::iter::once(None).chain(opponents.iter().copied()).collect();
    match grid_tools::read_database(root) {
        Ok(db) => grid_tools::speech::Identities::load(&db, &drivers, teammate.filter(|&t| t > 0), teammate.is_some()),
        Err(error) => {
            warn!("Speech drivers unavailable: {error}");
            grid_tools::speech::Identities { teammate_number: -1, ..Default::default() }
        }
    }
}

// Only the explicit zero-bias treatment gets a manual branch. The caller's
// manual_window_sort cohort already fixes Window/Lacetti/Don0/sub0/LOD0/forward.
fn manual_base_mip_zero_admitted(
    manual_window_sort: bool,
    current_sort: bool,
    native_dlaa_build: bool,
    graphics: &graphics::Settings,
) -> bool {
    manual_window_sort && current_sort && native_dlaa_build
        && graphics.window_pilot == window_response::Mode::BaseMipZero
        && graphics.source_ibl && graphics.anti_aliasing == 3
        && graphics.width == 1920 && graphics.height == 1080
        && !graphics.dlaa_reset_every_frame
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
    let headlight_lumens = headlight_pilot::requested()?;
    let temporal_pair = temporal_audit::pair_requested()?;
    let source_lighting_units = source_light_trial::requested()?;
    let source_projector_request = source_projector_request::requested(source_lighting_units, headlight_lumens)?;
    println!("prototype_build revision={BUILD_REVISION}");
    // Settings files first (docs/SETTINGS.md); the flags below override them.
    let profile = settings::load(&args)?;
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
    let mut root = profile.root.clone();
    let mut route = match &profile.route {
        Some(path) => Route::new(path)?,
        None => Route::default(),
    }
    .with_subroute(profile.subroute.unwrap_or(0))?;
    let mut player_car = match &profile.car {
        Some(stem) => CarModel::new(stem)?,
        None => CarModel::default(),
    };
    let mut opponent_cars = profile
        .opponent_cars
        .as_deref()
        .map(CarModel::list)
        .transpose()?;
    let mut series = profile.series.clone();
    let mut car_chosen = profile.car.is_some();
    let mut wanted_livery = profile.livery.unwrap_or(0);
    // Opponent k's livery package in a series event (docs/SERIES.md).
    let mut series_liveries: Vec<Option<usize>> = profile
        .opponent_liveries
        .as_ref()
        .map(|v| v.iter().map(|&i| Some(i)).collect())
        .unwrap_or_default();
    let opponent_names = profile.opponent_names.clone();
    // Opponent k's `driver.id` (0 none) for the race engineer: the career field's, or a series
    // event's (docs/SPEECH_AUDIO_RESEARCH.md §15). Other races have no drivers.
    let mut opponent_drivers: Vec<Option<i32>> = profile
        .opponent_drivers
        .as_ref()
        .map(|v| v.iter().map(|&d| (d > 0).then_some(d)).collect())
        .unwrap_or_default();
    let race_points = profile.points.clone();
    // A Le Mans Series race's class name keys by car (results Class column).
    let mut car_classes: Vec<String> = Vec::new();
    let mut driver_aids = profile.assists()?;
    let mut input_settings = profile.input()?;
    let mut ai_settings = profile.ai()?;
    let mut output = None;
    let mut lod = String::from("LOD0_");
    let mut track = false;
    let mut include_batches = false;
    let mut from_menu = false;
    let mut career_result: Option<PathBuf> = None;
    let mut reference = false;
    let mut collision = false;
    let mut start_view = false;
    let mut eye = None;
    let mut target = None;
    let mut drive = profile.drive;
    let mut audio_check = false;
    let mut graphics = graphics::Settings {
        shadow_quality: profile.shadows.unwrap_or_else(|| shadow_layout::Quality::default_for(mobile::enabled())),
        ..default()
    };
    let mut source_haze = false;
    let mut sun_authored = false;
    let mut reflection_calibration = false;
    let mut geometry_pixel = None;
    let mut render_fixed_step = false;
    let mut headless = false;
    let mut render_fps = None;
    let mut capture_orbit_rate = None;
    let mut window_phase_target = None;
    let mut window_sort_current = false;
    let mut window_sort_explicit = false;
    let mut car_transparent_sort = false;
    let mut smoke_order = tyre_smoke::SmokeOrder::Groups;
    let mut skid_order = skid_marks::OrderMode::Off;
    let mut ground_skid_pass = ground_skid_pass::Mode::Off;
    let mut skid_reflectance = None;
    let mut motion_phase_map = false;
    let mut motion_phase_profile = None;
    let mut smoke_ct = smoke_ct_neutral::Mode::Off;
    let mut smoke_boundary = smoke_boundary::Mode::Off;
    let mut smoke_policy_explicit=false;
    let mut native_smoke_arm: Option<native_smoke::Arm> = None;
    let mut native_smoke_data_dir_explicit = false;
    let mut lamp_signals_explicit = false;
    let mut native_smoke_capture_profile = None;
    let mut native_smoke_script_flags = native_smoke::ScriptFlags::default();
    let mut crowd_preview = crowd_preview::Mode::Off;
    let mut crowd_actor_context:Option<String>=None;
    let mut crowd_actor_target:Option<String>=None;
    let mut crowd_bank_coordinate:Option<String>=None;
    let mut crowd_actor_performance:Option<String>=None;
    let mut crowd_actor_draw:Option<String>=None;
    let mut crowd_flash_preview = flash_preview::Mode::Off;
    let mut foundation_front = foundation_front::Mode::Off;
    let mut foundation_backing = foundation_backing::Mode::Off;
    let mut smoke_compositor = smoke_compositor::Mode::Off;
    let mut oit_capacity_target = None;
    let mut window_transition_script = None;
    let mut motion_sequence = None;
    let mut temporal_audit_tick = None;
    let mut temporal_colour_tick = None;
    let mut temporal_centre = None;
    let mut texture_override_path = None;
    let mut surface_rgb_override = None;
    let mut surface_specular_explicit = false;
    let mut paint_response_explicit = false;
    let mut trial_laps = profile.laps;
    let mut drive_ticks = None;
    let mut float_audit_out: Option<PathBuf> = None;
    let mut graphics_audit_cfg: Option<graphics_audit::Config> = None;
    let mut graphics_audit_points = 24usize;
    let mut body_contacts = profile.body_contacts.clone();
    let mut body_events = profile.body_events.clone();
    let mut deformation = profile.deformation.clone();
    let mut discipline = profile.discipline.clone();
    let mut opponents = profile.opponents;
    let mut grid_position = profile.grid_position;
    // A settings-file table is optional: used when the private file exists.
    let mut ai_characteristics = profile.ai_characteristics.clone().filter(|p| p.is_file());
    let mut scripted = grid_tools::source_vehicle::Controls::default();
    let mut handbrake_from = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        native_smoke_script_flags.note_arg(&arg);
        smoke_policy_explicit |= smoke_boundary::explicit_policy_arg(&arg);
        match arg.as_str() {
            // Already read by settings::load.
            // Already read by settings::load (player.rs overrides).
            "--render-height" | "--quality" => {
                args.next();
            }
            "--settings" | "--data-dir" => {
                if arg == "--data-dir" { native_smoke_data_dir_explicit = true; }
                args.next();
            }
            "--drive" => drive = true,
            // Started by the event menu: leaving the event goes back to it.
            "--from-menu" => from_menu = true,
            // A career race: its result goes to this file (career_screen.rs).
            "--career-result" => {
                career_result = Some(PathBuf::from(args.next().ok_or("missing career result path")?));
            }
            "--audio-check" => audio_check = true,
            "--graphics" => {
                graphics.preset =
                    graphics::Preset::parse(&args.next().ok_or("missing graphics preset")?)?;
            }
            "--resolution" => graphics.resolution(&args.next().ok_or("missing resolution")?)?,
            "--clearcoat-prepass" => {
                graphics.clearcoat_prepass_fix = match args.next().as_deref() {
                    Some("fixed") => true,
                    Some("stock") => false,
                    _ => return Err("--clearcoat-prepass needs fixed or stock".into()),
                }
            }
            "--normal-detail" => {
                graphics.tread_normals = match args.next().as_deref() {
                    Some("off") => false,
                    Some("tread") => true,
                    _ => return Err("--normal-detail needs off or tread".into()),
                }
            }
            "--car-materials" => {
                graphics.layered_car = match args.next().as_deref() {
                    Some("legacy") => false,
                    Some("layered") => true,
                    _ => return Err("--car-materials needs legacy or layered".into()),
                }
            }
            "--ibl" => {
                graphics.source_ibl = match args.next().as_deref() {
                    Some("source") => true,
                    Some("procedural") => false,
                    _ => return Err("--ibl needs source or procedural".into()),
                }
            }
            "--tyre-detail" => {
                graphics.smooth_tyres = match args.next().as_deref() {
                    Some("source") => false,
                    Some("smooth") => true,
                    _ => return Err("--tyre-detail needs source or smooth".into()),
                }
            }
            "--grade" => {
                graphics.track_grade = match args.next().as_deref() {
                    Some("authored") => false,
                    Some("track") => true,
                    _ => return Err("--grade needs authored or track".into()),
                }
            }
            "--benchmark-frames" => {
                let count = args
                    .next()
                    .ok_or("missing benchmark frame count")?
                    .parse::<u32>()?;
                if !(1..=3600).contains(&count) {
                    return Err("benchmark frame count must be 1..3600".into());
                }
                graphics.benchmark_frames = Some(count);
            }
            "--sun" => {
                let (direction, colour) = match args.next().as_deref() {
                    Some("authored") => (false, false),
                    Some("source") => (true, false),
                    Some("source-colour") => (true, true),
                    _ => return Err("--sun needs authored, source or source-colour".into()),
                };
                graphics.source_sun = direction;
                graphics.source_sun_colour = colour;
                sun_authored = !direction;
            }
            "--sky-tone" => {
                graphics.source_sky_tone = match args.next().as_deref() {
                    Some("raw") => false,
                    Some("source") => true,
                    _ => return Err("--sky-tone needs raw or source".into()),
                };
            }
            "--sky" => {
                graphics.source_sky = match args.next().as_deref() {
                    Some("source") => true,
                    Some("procedural") => false,
                    _ => return Err("--sky needs source or procedural".into()),
                }
            }
            "--time-trial-laps" => {
                trial_laps = Some(
                    args.next()
                        .ok_or("--time-trial-laps needs 1..99")?
                        .parse::<u32>()?,
                )
            }
            "--deformation" => {
                deformation = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--deformation needs a private DF01 path or derive")?,
                ))
            }
            "--discipline" => discipline = Some(args.next().ok_or("--discipline needs race, drift_battle or drift_grand_prix")?),
            "--opponents" => {
                opponents = Some(
                    args.next()
                        .ok_or("--opponents needs 1..19")?
                        .parse::<usize>()?,
                )
            }
            "--ai-characteristics" => {
                ai_characteristics = Some(PathBuf::from(
                    args.next()
                        .ok_or("--ai-characteristics needs a private TSV path")?,
                ))
            }
            "--grid-position" => {
                grid_position = Some(
                    args.next()
                        .ok_or("--grid-position needs 1..opponents+1")?
                        .parse::<usize>()?,
                )
            }
            "--body-events" => {
                body_events = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--body-events needs a private BP01 path or derive")?,
                ));
            }
            "--body-contacts" => {
                body_contacts = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--body-contacts needs a private CD01 path or derive")?,
                ));
            }
            "--float-audit" => {
                float_audit_out = Some(args.next().ok_or("--float-audit needs local/OUT.tsv")?.into())
            }
            // docs/GRAPHICS_AUDIT.md: materials report plus a camera sweep along the route.
            "--graphics-audit" => {
                graphics_audit_cfg = Some(graphics_audit::Config {
                    directory: args.next().ok_or("--graphics-audit needs local/DIR")?.into(),
                    points: 0,
                })
            }
            "--graphics-audit-points" => {
                graphics_audit_points = args.next().ok_or("--graphics-audit-points needs N")?.parse()?;
                if graphics_audit_points > 200 {
                    return Err("--graphics-audit-points must be 0..200 (0: materials only)".into());
                }
            }
            "--drive-ticks" => {
                drive_ticks = Some(args.next().ok_or("missing tick count")?.parse::<u64>()?)
            }
            "--throttle" => scripted.throttle = args.next().ok_or("missing throttle")?.parse()?,
            "--steering" => scripted.steering = args.next().ok_or("missing steering")?.parse()?,
            "--handbrake" => {
                handbrake_from = Some(args.next().ok_or("--handbrake needs a tick")?.parse()?)
            }
            "--game-root" => root = Some(args.next().ok_or("--game-root needs a path")?.into()),
            "--assists" => {
                driver_aids = grid_tools::source_vehicle::assists::Assists::parse(
                    &args.next().ok_or("--assists needs key=value items")?,
                )?
            }
            "--assists-file" => {
                (driver_aids, input_settings) =
                    assists::read_file(&args.next().ok_or("--assists-file needs a path")?)?
            }
            "--input" => {
                input_settings =
                    input::Settings::parse(&args.next().ok_or("--input needs key=value items")?)?
            }
            "--ai" => {
                ai_settings = grid_tools::ai_pacing::Settings::parse(
                    &args.next().ok_or("--ai needs key=value items")?,
                )?
            }
            "--car" => {
                player_car = CarModel::new(&args.next().ok_or("--car needs a cars/<stem> name")?)?;
                car_chosen = true;
            }
            "--livery" => {
                wanted_livery = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--livery needs a livery number")?
            }
            "--series" => {
                let name = args.next().ok_or("--series needs a series name")?.to_ascii_lowercase();
                if !grid_tools::series::is_offered(&name) {
                    return Err(format!(
                        "--series needs one of {}",
                        grid_tools::series::offered()
                    )
                    .into());
                }
                series = Some(name);
            }
            "--opponent-cars" => {
                opponent_cars = Some(CarModel::list(
                    &args.next().ok_or("--opponent-cars needs STEM[,STEM...]")?,
                )?)
            }
            "--route" => {
                let subroute = route.subroute();
                route = Route::new(
                    &args
                        .next()
                        .ok_or("--route needs tracks/<region>/<track>/<route>")?,
                )?
                .with_subroute(subroute)?
            }
            "--subroute" => {
                let subroute = args.next().ok_or("--subroute needs 0 or 1")?.parse()?;
                route = route.with_subroute(subroute)?
            }
            "--render" => {
                output = Some(PathBuf::from(
                    args.next().ok_or("--render needs a PNG path")?,
                ))
            }
            "--texture-overrides" => {
                texture_override_path = Some(PathBuf::from(
                    args.next().ok_or("missing private texture manifest")?,
                ))
            }
            "--temporal-colour-audit" => {
                let tick: u64 = args.next().ok_or("--temporal-colour-audit needs a positive tick")?.parse()?;
                if !(1..=1_000_000).contains(&tick) { return Err("temporal colour tick must be 1..1000000".into()); }
                temporal_colour_tick = Some(tick);
            }
            "--temporal-centre" => {
                let value = args.next().ok_or("--temporal-centre needs X,Y")?;
                let (x, y) = value.split_once(',').ok_or("--temporal-centre needs X,Y")?;
                let pixel = Vec2::new(x.parse()?, y.parse()?);
                if !pixel.is_finite() || pixel.min_element() < 0. {
                    return Err("invalid temporal centre".into());
                }
                temporal_centre = Some(pixel);
            }
            "--temporal-audit" => {
                let tick: u64 = args.next().ok_or("--temporal-audit needs a positive tick")?.parse()?;
                if !(1..=1_000_000).contains(&tick) {
                    return Err("temporal audit tick must be 1..1000000".into());
                }
                temporal_audit_tick = Some(tick);
            }
            "--motion-capture" => {
                motion_sequence = Some(motion_capture::Config::parse(
                    &args.next().ok_or("missing motion capture window")?,
                )?)
            }
            "--reflection-calibration" => reflection_calibration = true,
            "--render-fixed-step" => render_fixed_step = true,
            "--headless" => headless = true,
            "--render-fps" => {
                let fps: u32 = args.next().ok_or("missing render FPS")?.parse()?;
                if !(30..=300).contains(&fps) {
                    return Err("diagnostic render FPS must be 30..300".into());
                }
                render_fps = Some(fps);
            }
            "--motion-orbit-rate" => {
                let rate: f32 = args.next().ok_or("missing motion orbit rate")?.parse()?;
                if !rate.is_finite() || rate.abs() > 3. {
                    return Err("motion orbit rate must be finite, -3..3 rad/s".into());
                }
                capture_orbit_rate = Some(rate);
            }
            "--haze" => {
                source_haze = match args.next().as_deref() {
                    Some("source") => true,
                    Some("off") => false,
                    _ => return Err("--haze needs source or off".into()),
                };
            }
            "--shadow-distance" => {
                graphics.shadow_distance(&args.next().ok_or("--shadow-distance needs metres")?)?;
            }
            "--capture-timeout" => {
                graphics.capture_timeout(&args.next().ok_or("--capture-timeout needs seconds")?)?;
            }
            "--grass-alpha" => {
                graphics.grass_soft_alpha = match args.next().as_deref() {
                    Some("mask") => false,
                    Some("blend") => true,
                    _ => return Err("--grass-alpha needs mask or blend".into()),
                };
            }
            "--ao" | "--grass-shadows" => {
                let enabled = match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--ao/--grass-shadows needs on or off".into()),
                };
                if arg == "--ao" {
                    graphics.ambient_occlusion = enabled;
                } else {
                    graphics.grass_receive_shadows = enabled;
                }
            }
            "--aa" => {
                graphics.anti_aliasing = match args.next().as_deref() {
                    Some("taa") => 0,
                    Some("smaa") => 1,
                    Some("off") => 2,
                    Some("dlaa") if cfg!(feature = "dlaa") => 3,
                    Some("dlaa") => return Err("DLAA needs an optional --features dlaa native SDK build".into()),
                    _ => return Err("--aa needs taa, smaa, dlaa or off".into()),
                };
            }
            "--wheel-motion" => {
                graphics.smooth_wheel_motion = match args.next().as_deref() {
                    Some("smooth") => true,
                    Some("source") => false,
                    _ => return Err("--wheel-motion needs smooth or source".into()),
                };
            }
            "--wheel-shutter" => {
                let ms: f32 = args
                    .next()
                    .ok_or("missing wheel shutter milliseconds")?
                    .parse()?;
                if !ms.is_finite() || !(0.0..=33.333).contains(&ms) {
                    return Err("wheel shutter must be finite, 0..33.333 milliseconds".into());
                }
                graphics.wheel_shutter_seconds = ms * 0.001;
            }
            "--wheel-geometry-shutter" => {
                let ms: f32 = args
                    .next()
                    .ok_or("missing geometry shutter milliseconds")?
                    .parse()?;
                if !ms.is_finite() || !(0.0..=33.333).contains(&ms) {
                    return Err("geometry shutter must be finite, 0..33.333 milliseconds".into());
                }
                graphics.wheel_geometry_shutter_seconds = ms * 0.001;
            }
            "--wheel-max-arc" => {
                let degrees: f32 = args.next().ok_or("missing wheel maximum arc degrees")?.parse()?;
                if !degrees.is_finite() || !(0.0..=90.0).contains(&degrees) {
                    return Err("wheel maximum arc must be finite,0..90 degrees".into());
                }
                graphics.wheel_max_arc = Some(degrees.to_radians());
                println!("wheel_max_arc degrees={degrees} scope=sidewall-and-player-hull authored=true tradeoff=detail-over-alias-suppression");
            }
            "--wheel-filter-floor" => {
                let floor: f32 = args.next().ok_or("missing wheel filter floor")?.parse()?;
                if !floor.is_finite() || !(0.0..=0.5).contains(&floor) { return Err("wheel filter floor must be0..0.5 of frame seconds".into()); }
                graphics.wheel_filter_floor = floor;
                println!("wheel_filter_floor sigma_frame_fraction={floor} scope=adaptive-only authored=true");
            }
            "--wheel-exposure" => {
                graphics.adaptive_wheel_exposure = match args.next().as_deref() {
                    Some("fixed") => false,
                    Some("adaptive") => true,
                    _ => return Err("--wheel-exposure needs fixed or adaptive".into()),
                };
            }
            "--body-specular" => {
                let value = args.next().ok_or("--body-specular needs off, source-base or white-control")?;
                graphics.source_body_specular = match value.as_str() {
                    "off" => false,
                    "source-base" | "white-control" if cfg!(feature = "paint-specular") => true,
                    "source-base" | "white-control" => return Err("body specular masks need a build with --features paint-specular".into()),
                    _ => return Err("--body-specular needs off, source-base or white-control".into()),
                };
                graphics.white_body_specular = value == "white-control";
            }
            "--body-occlusion" => {
                graphics.source_body_occlusion = match args.next().as_deref() {
                    Some("source-ambient") => true,
                    Some("off") => false,
                    _ => return Err("--body-occlusion needs source-ambient or off".into()),
                };
            }
            "--numbers" => {
                graphics.source_race_numbers = match args.next().as_deref() {
                    Some("source") => true, Some("off") => false,
                    _ => return Err("--numbers needs source or off".into()),
                };
            }
            "--race-number" => {
                graphics.race_number(&args.next().ok_or("--race-number needs 0..999")?)?;
            }
            "--lamp-signals" => {
                graphics.lamp_signals = lamp_signals::Mode::parse(&args.next().ok_or("--lamp-signals needs a mode")?)?;
                lamp_signals_explicit = true;
            }
            "--lamp-lenses" => {
                graphics.lamp_lenses = lamp_materials::Mode::parse(&args.next().ok_or("--lamp-lenses needs off, pbr, normals or combined")?)
                    .map_err(|_| "--lamp-lenses needs off, pbr, normals or combined")?;
            }
            "--lamp-reflectors" => {
                graphics.lamp_reflectors = lamp_materials::Mode::parse(&args.next().ok_or("--lamp-reflectors needs off, pbr, normals or combined")?)?;
            }
            "--paint-environment" => {
                let value: f32 = args.next().ok_or("--paint-environment needs 0..1")?.parse()?;
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("--paint-environment needs finite 0..1".into());
                }
                graphics.paint_environment = value;
            }
            "--paint-clearcoat" => {
                graphics.paint_clearcoat(&args.next().ok_or("--paint-clearcoat needs 0..1")?)?;
                paint_response_explicit = true;
            }
            "--paint-coat-roughness" => {
                graphics.paint_coat_roughness(&args.next().ok_or("--paint-coat-roughness needs 0.04..1")?)?;
                paint_response_explicit = true;
            }
            "--window-transitions" => {
                window_transition_script = Some(window_transitions::Script::parse(
                    &args.next().ok_or("--window-transitions needs FRAME:C,FRAME:R,...")?,
                )?);
            }
            "--crowd-actor-context" => {
                if crowd_actor_context.is_some(){return Err("duplicate --crowd-actor-context".into());}
                crowd_actor_context=Some(args.next().ok_or("--crowd-actor-context needs an explicit value")?);
            }
            "--crowd-actor-target" => {
                if crowd_actor_target.is_some(){return Err("duplicate --crowd-actor-target".into());}
                crowd_actor_target=Some(args.next().ok_or("--crowd-actor-target needs an explicit value")?);
            }
            "--crowd-bank-coordinate" => {
                if crowd_bank_coordinate.is_some(){return Err("duplicate --crowd-bank-coordinate".into());}
                crowd_bank_coordinate=Some(args.next().ok_or("--crowd-bank-coordinate needs an explicit value")?);
            }
            "--crowd-actor-performance" => {
                if crowd_actor_performance.is_some(){return Err("duplicate --crowd-actor-performance".into());}
                crowd_actor_performance=Some(args.next().ok_or("--crowd-actor-performance needs an explicit value")?);
            }
            "--crowd-actor-draw" => {
                if crowd_actor_draw.is_some(){return Err("duplicate --crowd-actor-draw".into());}
                crowd_actor_draw=Some(args.next().ok_or("--crowd-actor-draw needs an explicit value")?);
            }
            "--crowd-preview" => {
                crowd_preview = crowd_preview::Mode::parse(&args.next().ok_or("--crowd-preview needs a mode")?)?;
            }
            "--crowd-flash-preview" => {
                crowd_flash_preview = flash_preview::Mode::parse(&args.next().ok_or("--crowd-flash-preview needs off, control or frozen-pulse")?)?;
            }
            "--foundation-backing" => {
                foundation_backing=foundation_backing::Mode::parse(&args.next().ok_or("--foundation-backing needs off, control or raw-a2c")?)?;
            }
            "--foundation-front" => {
                foundation_front = foundation_front::Mode::parse(&args.next().ok_or("--foundation-front needs off, control or source-front")?)?;
            }
            "--fence-wire-scale" => {
                graphics.double_fence_wire = match args.next().as_deref() {
                    Some("1") => false, Some("2") => true,
                    _ => return Err("--fence-wire-scale needs 1 or 2".into()),
                };
            }
            "--object-coverage" => {
                graphics.object_coverage = object_materials::CoverageMode::parse(
                    &args.next().ok_or("--object-coverage needs off, control, a2c or mask35")?,
                )?;
            }
            "--window-sort" => {
                window_sort_explicit = true;
                window_sort_current = match args.next().as_deref() {
                    Some("off") => false,
                    Some("current") => true,
                    _ => return Err("--window-sort needs off or current".into()),
                };
            }
            "--oit-capacity-audit" => {
                oit_capacity_target = Some(window_phase_audit::Target::parse(
                    &args.next().ok_or("--oit-capacity-audit needs tick:N or frame:N")?
                ).map_err(|e| e.replace("--window-phase-audit", "--oit-capacity-audit"))?);
            }
            "--smoke-compositor" => {
                smoke_compositor = smoke_compositor::Mode::parse(&args.next().ok_or("--smoke-compositor needs a mode")?)?;
            }
            "--skid-reflectance" => {
                skid_reflectance = Some(skid_marks::parse_reflectance(
                    &args.next().ok_or("--skid-reflectance needs 0.5 or 0")?)?);
            }
            "--ground-skid-pass" => {
                ground_skid_pass = ground_skid_pass::Mode::parse(&args.next().ok_or("--ground-skid-pass needs off, control or before-transparent")?)?;
            }
            "--skid-order" => {
                skid_order = skid_marks::OrderMode::parse(
                    &args.next().ok_or("--skid-order needs off, control, isolated or ground-first")?,
                )?;
            }
            "--smoke-order" => {
                smoke_order = match args.next().as_deref() {
                    Some("groups") => tyre_smoke::SmokeOrder::Groups,
                    Some("sprites") => tyre_smoke::SmokeOrder::Sprites,
                    _ => return Err("--smoke-order needs groups or sprites".into()),
                };
            }
            "--car-transparent-sort" => {
                car_transparent_sort = match args.next().as_deref() {
                    Some("off") => false,
                    Some("current") => true,
                    _ => return Err("--car-transparent-sort needs off or current".into()),
                };
            }
            "--motion-phase-map" => motion_phase_map = true,
            "--motion-phase-profile" => {
                motion_phase_profile = Some(smoke_pilot::Profile::parse(&args.next().ok_or("--motion-phase-profile needs an exact profile")?)?);
            }
            "--native-smoke-profile" => {
                let selected=native_smoke::CaptureProfile::parse(&args.next().ok_or("--native-smoke-profile needs image450 or manual")?)?;
                if native_smoke_capture_profile.replace(selected).is_some(){return Err("--native-smoke-profile must occur once".into());}
            }
            "--native-smoke-boundary" => {
                let selected = native_smoke::Arm::parse(&args.next().ok_or("--native-smoke-boundary needs off, control or late")?)?;
                if native_smoke_arm.replace(selected).is_some() { return Err("--native-smoke-boundary must occur once".into()); }
            }
            "--smoke-boundary" => {
                smoke_boundary = smoke_boundary::Mode::parse(&args.next().ok_or("--smoke-boundary needs off, grouped-direct, grouped-live or grouped-live-derby")?)?;
            }
            "--smoke-ct" => {
                smoke_ct = smoke_ct_neutral::Mode::parse(&args.next().ok_or("--smoke-ct needs off or neutral")?)?;
            }
            "--window-phase-audit" => {
                window_phase_target = Some(window_phase_audit::Target::parse(
                    &args.next().ok_or("--window-phase-audit needs tick:N or frame:N")?,
                )?);
            }
            "--glass-pilot" => {
                graphics.window_pilot = window_response::Mode::parse(&args.next().ok_or("--glass-pilot needs off, control, environment, depth, combined, fresnel, base-mip-control or base-mip-zero")?)?;
            }
            "--glass-reflectance" => {
                graphics.glass_reflectance(&args.next().ok_or("--glass-reflectance needs 0..1")?)?;
            }
            "--glass-roughness" => {
                graphics.glass_roughness(&args.next().ok_or("--glass-roughness needs 0.04..1")?)?;
            }
            "--tone-map" => {
                graphics.tone_map(&args.next().ok_or("--tone-map needs agx or reinhard")?)?;
            }
            "--post-saturation" => {
                graphics.post_saturation(&args.next().ok_or("--post-saturation needs 0..2")?)?;
            }
            "--exposure" => {
                graphics.exposure(&args.next().ok_or("--exposure needs EV100")?)?;
            }
            "--trees" => {
                let mode = args.next().ok_or("--trees needs source, coverage, coverage-shaded or off")?;
                graphics.source_trees = match mode.as_str() {
                    "source" | "coverage" | "coverage-shaded" => true,
                    "off" => false,
                    _ => return Err("--trees needs source, coverage, coverage-shaded or off".into()),
                };
                graphics.foliage_coverage = matches!(mode.as_str(), "coverage" | "coverage-shaded");
                graphics.tree_sheet_colours = mode == "coverage-shaded";
            }
            "--land" => {
                graphics.source_land = match args.next().as_deref() {
                    Some("source") => true,
                    Some("off") => false,
                    _ => return Err("--land needs source or off".into()),
                };
            }
            "--geometry-ray" => {
                let value = args.next().ok_or("--geometry-ray needs X,Y")?;
                let (x, y) = value.split_once(',').ok_or("--geometry-ray needs X,Y")?;
                let pixel = Vec2::new(x.parse()?, y.parse()?);
                if !pixel.is_finite() || pixel.min_element() < 0. {
                    return Err("invalid geometry pixel".into());
                }
                geometry_pixel = Some(pixel);
            }
            "--car-reflections" => {
                graphics.car_reflections = car_reflections::Level::parse(&args.next().unwrap_or_default())
                    .ok_or("--car-reflections needs off, static, original, high or ultra")?;
            }
            "--probe-update" => {
                graphics.moving_probe = match args.next().as_deref() {
                    Some("static") => false,
                    Some("moving") => true,
                    _ => return Err("--probe-update needs static or moving".into()),
                };
            }
            "--probe-size" => {
                let size = args
                    .next()
                    .ok_or("--probe-size needs 256, 512 or 1024")?
                    .parse()?;
                if !matches!(size, 256 | 512 | 1024) {
                    return Err("--probe-size needs 256, 512 or 1024".into());
                }
                graphics.probe_size = size;
            }
            "--ssr-thickness" => {
                let value: f32 = args
                    .next()
                    .ok_or("--ssr-thickness needs 0.005..1")?
                    .parse()?;
                if !value.is_finite() || !(0.005..=1.).contains(&value) {
                    return Err("--ssr-thickness needs a finite value in 0.005..1".into());
                }
                graphics.ssr_thickness = value;
            }
            "--reflections" => {
                graphics.reflection_mode = match args.next().as_deref() {
                    Some("sky") => 0,
                    Some("deferred") => 1,
                    Some("ssr") => 2,
                    Some("probe") => 3,
                    _ => return Err("--reflections needs sky, deferred, ssr or probe".into()),
                };
            }
            "--surface-rgb-overrides" => {
                surface_rgb_override = Some(PathBuf::from(args.next().ok_or("--surface-rgb-overrides needs a private manifest")?));
            }
            "--thin-motion" => {
                graphics.thin_motion_antenna = match args.next().as_deref() {
                    Some("off") => false,
                    Some("antenna") => true,
                    _ => return Err("--thin-motion needs off or antenna".into()),
                };
            }
            "--ground-edges" => {
                graphics.ground_edge_pilot = match args.next().as_deref() {
                    Some("off") => false,
                    Some("atlas-pilot") => true,
                    _ => return Err("--ground-edges needs off or atlas-pilot".into()),
                };
            }
            "--dlaa-history" => {
                graphics.dlaa_reset_every_frame = match args.next().as_deref() {
                    Some("normal") => false,
                    Some("reset-every-frame") => true,
                    _ => return Err("--dlaa-history needs normal or reset-every-frame".into()),
                };
            }
            "--asphalt-soften" => {
                let value: f32 = args.next().ok_or("--asphalt-soften needs 0..4")?.parse()?;
                if !value.is_finite() || !(0.0..=4.0).contains(&value) {
                    return Err("asphalt softness must be finite 0..4".into());
                }
                graphics.asphalt_soften = value;
            }
            "--motion-shutter" => {
                let value: f32 = args.next().ok_or("--motion-shutter needs 0..0.5")?.parse()?;
                if !value.is_finite() || !(0.0..=0.5).contains(&value) {
                    return Err("motion shutter must be finite 0..0.5".into());
                }
                graphics.motion_shutter = value;
            }
            "--asphalt-grazing" => {
                graphics.asphalt_grazing_gain = match args.next().as_deref() {
                    Some("off") => None,
                    Some("gain2") => Some(2.),
                    _ => return Err("--asphalt-grazing needs off or gain2".into()),
                };
            }
            "--asphalt-roughness" => {
                graphics.asphalt_roughness = match args.next().as_deref() {
                    Some("off") => None,
                    Some("0.70") => Some(0.70),
                    Some("0.65") => Some(0.65),
                    _ => return Err("--asphalt-roughness needs off, 0.70 or 0.65".into()),
                };
            }
            "--asphalt-filter-strength" => {
                let value: f32 = args.next().ok_or("--asphalt-filter-strength needs 0..1")?.parse()?;
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("asphalt filter strength must be finite 0..1".into());
                }
                graphics.asphalt_filter_strength = value;
            }
            "--surface-mip-bias" => {
                graphics.surface_view_mip_bias = match args.next().as_deref() {
                    Some("off") => false,
                    Some("view") => true,
                    _ => return Err("--surface-mip-bias needs off or view".into()),
                };
            }
            "--surface-specular" => {
                graphics.surface_specular = track_surface::Specular::parse(
                    &args.next().ok_or("--surface-specular needs off, source-base or white-control")?,
                )?;
                surface_specular_explicit = true;
            }
            "--track-materials" => {
                graphics.layered_track = match args.next().as_deref() {
                    Some("source") => true,
                    Some("single") => false,
                    _ => return Err("--track-materials needs source or single".into()),
                };
            }
            "--lod" => lod = args.next().ok_or("--lod needs LOD0_ or LOD1_")?,
            "--include-batches" => include_batches = true,
            "--camera" => eye = Some(vector(&args.next().ok_or("--camera needs X,Y,Z")?)?),
            "--look-at" => target = Some(vector(&args.next().ok_or("--look-at needs X,Y,Z")?)?),
            "--view" => {
                start_view = match args
                    .next()
                    .ok_or("--view needs overview or start")?
                    .as_str()
                {
                    "overview" => false,
                    "start" => true,
                    _ => return Err("unknown view".into()),
                };
            }
            "--scene" => {
                let scene = args.next().ok_or("--scene needs car or donington")?;
                track = match scene.as_str() {
                    "car" | "lacetti" => {
                        collision = false;
                        reference = false;
                        false
                    }
                    "donington" => {
                        collision = false;
                        reference = false;
                        true
                    }
                    "reference" => {
                        collision = false;
                        reference = true;
                        true
                    }
                    "collision" => {
                        collision = true;
                        reference = false;
                        true
                    }
                    _ => return Err("unknown scene".into()),
                };
            }
            "--help" | "--help-dev" if dev::ENABLED => {
                println!("--lamp-signals off|live|brake|reverse|headlights: ordinary races use source main-lamp activation. off disables exterior lamp emission. Other modes are enhanced layered test controls.");
                println!("--lamp-lenses off|pbr|normals|combined: independent default-off authored Lacetti cover pilot; source alpha/emission unchanged.");
                println!("--lamp-reflectors off|pbr|normals|combined: default-off authored Lacetti inner-reflector pilot; covers/matt unchanged.");
                #[cfg(feature = "paint-specular")]
                println!("--paint-environment 0..1: default-off authored environment-only player-paint layer, requires enhanced forward/source IBL/source body mask; not original shader parity.");
                println!("--body-specular off|source-base|white-control: authored source-alpha base dielectric F0 mask; coat unchanged, off default, not original shader parity.");
                println!("--paint-clearcoat 0..1 --paint-coat-roughness 0.04..1: authored player-paint lacquer controls; defaults 0.35/0.18, enhanced layered materials only.");
                println!("--surface-rgb-overrides PRIVATE_MANIFEST: experimental 2x/4x surface RGB derivatives; purchased alpha restored, off by default.");
                println!("--ground-edges off|atlas-pilot: optional authored dry ground band in four audited edge atlases.\n--surface-specular off|source-base|white-control: optional source blended-alpha surface base-F0 adaptation; source-base defaults on enhanced source-layer track scenes; explicit off disables; not original Phong parity.");
                println!("--post-saturation 0..2: optional main-view display preference; baseline opts into HDR, exposure/temperature/tint unchanged; no track grade.");
                println!("--tone-map agx|reinhard: main-view display preference; absent preserves preset, explicit baseline opts into HDR; rendered reference/bounded driving or ordinary interactive driving. Not original GRID grading.");
                println!("--temporal-centre X,Y: bounded diagnostic ROI centre; default tracks the car, requires a temporal audit.");
                println!("--temporal-colour-audit TICK: bounded paired main-view HDR evidence before/after early postprocessing; native DLAA capture only.");
                println!("--dlaa-history normal|reset-every-frame: diagnostic history control; reset requires bounded enhanced DLAA driving/render, normal default.");
                println!("--asphalt-soften 0..4: default-off Donington asphalt RGB low-pass at speed; preserves masks, markings, kerbs and macro/skid layers.");
                println!("--asphalt-grazing off|gain2: default-off authored view-dependent F0 gain on standalone Donington SourceBase road only; NdotV0.10..0.35, inherited roughness, no independent physical F90 or original parity.");
                println!("--asphalt-roughness off|0.70|0.65: authored standalone Donington road-lobe comparison; enhanced source layers/source-base mask, no RGB-filter pilot; default off.");
                println!("--asphalt-filter-strength 0..1: mix original/filtered asphalt RGB; default1 retains the mip pilot,0 disables RGB filtering.");
                println!("--window-transitions FRAME:C,FRAME:R,...: default-off bounded offscreen raw keyboard pulses; expected Extract frame clock; at most8events and one R; explicit --input device=keyboard/--render-fps required.");
                println!("--window-sort off|current: automatic current centres for ordinary enhanced forward Donington Lacetti LOD0 driving; explicit off preserves stale-centre control. Bounded rendered diagnostics remain defaultoff; source textures/PBR/alpha/depth unchanged.");
                println!("--native-smoke-boundary off|control|late: explicit BMW Don0/Istanbul0 HDR1 scope; all arms share native DLAA/probe3/clean-data/legacy-source-stock guards. Control registers no boundary. --native-smoke-profile image450|manual (default image450); manual uses direct --drive Race Options/Go To Race in the same process and forbids ALL explicit script/capture/clock flags, even neutral values.");
                println!("--oit-capacity-audit tick:N|frame:N: one pre-resolve GPU attempted-fragment/capacity snapshot for bounded OIT modes only; final capture waits for verified readback.");
                println!("--smoke-compositor off|control|oit16|oit32|oit32-pruned: default-off bounded baseline640x360 fragment transparency diagnostic; all trials MSAAoff, finite capacity not validated for production.");
                println!("--crowd-preview off|control|static-billboards|one-neutral-actor|one-arm-pose|one-key-hypothesis|one-key-left|one-key-mid|one-key-right|one-key-sweep: default-off bounded static Detroit route_8 USA grandstand preview, baseline MSAA4/LOD0/reference/render/benchmark1..600 only; fixed source scale/palette fixture; one-neutral-actor selects USA female!C row4275 saved bind pose with authored yaw/foot alignment and near PBR material; one-arm-pose adds fixed authored20deg localZ left forearm using neutral placement, one-key-hypothesis replaces only forearm3x3 from packet235 firststoredS4 key as absolute-local HYPOTHESIS (cacheDeltaYes/reference unresolved), root/translation/neutralfoot retained (whole bank read; root L4 values not decoded/applied); one-key-left/mid/right select only stored forearm keys1/2 raw spherical diagnostic with same unresolved receiver, one-key-sweep runs exactly31 authored Extract-frame steps through the same interval then holdsRight, captures0/15/30 only; no seconds/native timer/animation/flash or source parity.");
                println!("--motion-phase-map: default absent; exact baseline Derby Isolated|GroundFirst350,120/fps30/900ticks screenshot-to-phase ledger; no sorting changes.");
                println!("--skid-reflectance 0.5|0: default absent; bounded baseline skid-orderIsolated only, compositorOff/noPERF; one litPBR scalar diagnostic, not source parity");
                println!("--foundation-front off|control|source-front: defaultoff exact Detroit front grandstand sheet only, static route8/sub0 LOD0 reference baseline/native1080/configAA0/actualMSAA4/source sky+track, clean settings, benchmark1..600/no other pilots. SourceFront uses inherited PBR with saved colour/separate-alpha/depth states; existing cull retained, no original shadow/auxiliary/source shader parity. BackingOpaque/fence unchanged.");
                println!("--foundation-backing off|control|raw-a2c: defaultOff exact Detroit backing sheet; static baseline MSAA4, requires same SourceFront composite; matched NoAuto/NoShadow Control, raw GT0 hardwareA2C. Not source level2/shadow/cull parity.");
                println!("--fence-wire-scale 1|2: default1; approximately double the exact Detroit wire alpha, static baseline trial only. Atlas RGB, rails and concrete preserved.");
                println!("--object-coverage off|control|a2c|mask35: defaultoff exact Detroit concrete_fence_white_end_01 only; static LOD0 rendered reference, benchmark1..600, baseline MSAA4; Control/Mask35 also enhanced native DLAA/MSAAoff. Moving Control/Mask35 requires isolated solo Lacetti Detroit route_8, land off/native1080, clean settings, drive1..600ticks and30..60frame bounded capture; no interactive admission or GRID_PERF_TEST. A2C is Bevy .5/fwidth remap; mask35 modestly thickens edges at cutoff .35. NOT source parity.");
                println!("--ground-skid-pass off|control|before-transparent: default-off experimental skid-only pass before ALL transparency. Profiles: ordinary baseline AA0/sky/MSAA4, or enhanced native --aa dlaa --reflections probe with HDR/sample1 and equal native resolution. Groups/ground and other phase policies off; current typed main-view readiness required, unsupported views use ordinary fallback. Off installs nothing; Control isolates owned-skid NoAutomaticBatching. Not source compositor parity.");
                println!("--skid-order off|control|isolated|ground-first: isolated sort0; ground-first sort-1024 requires exact --motion-phase-map pilot and per-PNG priority proof; raster50, physics/emission/atlas unchanged.");
                println!("--smoke-ct off|neutral: default off; exact mapped GroundFirst pilot only; neutral fullres C/T plus GPU blend-contract probe, smoke draws unchanged; no source parity");
                println!("--smoke-boundary grouped-live: opt-in solo baseline AA0/sky BMW Istanbul route_0 keyboard fix using existing five smoke groups after transparency; interactive Window or bounded --render, no screenshot ledger/native DLAA/general-car admission. Cold/empty/unsupported frames retain ordinary draws; unexpected post-mask skip is a reported failure.");
                println!("--smoke-boundary grouped-live-derby: explicit baseline AA1/MSAA4 STK Detroit route_8/sub0 11AI/six laps/back-grid/damage only; ordinary Window or exact900/30/350x120 image fixture, SkidOff, other pilots off; no default promotion/native-AA/menu admission.");
                println!("--smoke-order groups|sprites: default groups; bounded baseline per-sprite sorting diagnostic without material or simulation changes.");
                println!("--crowd-preview selected-source-control|selected-source-pose: general explicit-source actor diagnostic through existing renderer, bounded baseline/reference/LOD0/MSAA4. Requires ALL: --crowd-actor-context PRIMARY,FALLBACK,MAPGROUP,BILLBOARD_USERDATA (- explicitly absent set); --crowd-actor-target GROUP,MAP,PLACEMENT,SKIN,MODIFIER,VARIANT,COLOURSET; --crowd-bank-coordinate FLOAT; --crowd-actor-performance default|0..15; --crowd-actor-draw U32. No source clock, Delta/mirror or orientation parity. Quote comma values containing spaces.");
                println!("--crowd-flash-preview off|control|frozen-pulse: default-off authored three-anchor static Detroit crowd flash diagnostic; requires --crowd-preview static-billboards, baseline MSAA4, --reflections sky and bounded rendered reference. No source clock or scene lights.");
                println!("--car-transparent-sort off|current: default-off bounded rendered drive diagnostic for current car0 StandardMaterial blend sort centres; glass-pilot must be off.");
                println!("--window-phase-audit tick:N|frame:N: default-off one-main-view transparent-order log before batching; rendered LOD0 reference or bounded drive on supported cars/routes; writes CAPTURE-window-phase.txt under ignored local/.");
                println!("--motion-shutter 0..0.5: optional directional scene blur; frame fraction, 8 samples per direction, default0/off; enhanced driving only.");
                println!("--surface-mip-bias off|view: default-off diagnostic; source surface samples follow the camera mip bias.");
                println!("--body-occlusion off|source-ambient: optional source green paint mask adapted to PBR ambient occlusion; off default, not the original full lighting model.");
                println!(
                    "--numbers source|off: compose saved per-livery race numbers in enhanced graphics; off default.\n--race-number DIGITS: override the player's number with 1..3 decimal digits; leading zeroes are preserved."
                );
                println!(
                    "--grade authored|track: enhanced color treatment; track reads saved exterior controls, with an authored display-domain mapping (not 1:1 original postprocessing)."
                );
                println!(
                    "--benchmark-frames 1..3600: main-schedule wall intervals after 240 warmup frames; requires --render; stops scripted driving early at benchmark completion. Not GPU/presentation FPS."
                );
                println!(
                    "--sky source|procedural: the route's own sky dome on every track and preset (source is default; sky IBL remains procedural).\n--sky-tone raw|source: the route's saved sky scale/exponent (Le Mans: its daynight curves) for the sky and source IBL; source default.\n--sun authored|source|source-colour: authored direction, route direction, or route direction with saved colour ratios. Enhanced track scenes use the route direction by default."
                );
                println!(
                    "--graphics baseline|enhanced: independent rendering presets; baseline is the current prototype.\n--resolution WIDTHxHEIGHT: window or offscreen size, e.g. 3840x2160.\n--glass-pilot off|control|environment|depth|combined|fresnel: static reference or bounded rendered driving experiment. base-mip-control|base-mip-zero: bounded native1920-DLAA Don0 Lacetti with current window sorting; explicit base-mip-zero also admits ordinary Window driving in that same context. Changes base RGBA filtering, including filtered border/crack alpha; default off, no automatic bias change."
                );
                println!(
                    "--reflections sky|deferred|ssr|probe: experimental reflections; sky is default.\n--probe-size 256|512|1024: HDR capture/specular face size (1024 default for probe).\n--probe-update static|moving: freeze near start or follow the player; static default.\n--reflection-calibration: diagnostic mirror sphere, excluded from probe and physics."
                );
                println!(
                    "grid-app [--game-root PATH] [--route tracks/REGION/TRACK/ROUTE] [--car STEM] [--scene car|donington|reference|collision] [--lod LOD0_|LOD1_] [--view overview|start] [--camera X,Y,Z --look-at X,Y,Z] [--include-batches] [--render local/PATH.png]\n--drive: source driving prototype of the selected car and route. Arrows/WASD drive; Space handbrake; Escape/P (pad Start) pause menu: Continue, Restart, Options, Retire from Race (races) or Finish Test Drive (practice); R restarts. Free practice is the default.\n--time-trial-laps 1..99: independent finite event, 3-second countdown, results and private personal bests.\n--body-contacts PRIVATE_CD01|derive: experimental Donington packed-track and CQTC boundary contacts with selected collision damage; shared material and boundary-first order. Terminal wheel damage disables driving; R resets.\n--drive-ticks N --throttle 0..1 --steering -1..1 [--handbrake FROM_TICK]: bounded scripted render validation.\n--headless (with --drive-ticks): no window, GPU or audio; one fixed tick per frame as fast as the CPU allows; exits when the race is over, at a driving pause or at the tick limit (docs/SOAK_TESTING.md).\nStatic viewer: arrows orbit; WASD pan; Q/E vertical; Shift faster; PageUp/PageDown zoom; Home reset."
                );
                println!(
                    "--route: purchased circuit route folder (default tracks/europe/donington/route_0); the donington/reference/collision scenes and driving use it. Time-trial bests are kept for the default route and car only."
                );
                println!(
                    "--car STEM: purchased car folder cars/STEM for the player and the car scene (default lac; bmw is the other Touring_cars model). --opponent-cars STEM[,STEM...]: opponent models, cycled over the field (default: the player's car; bmw,lac alternates as in the euro_touring 6+6 roster)."
                );
                println!("--thin-motion off|antenna: optional conservative antenna motion pass; native DLAA driving only.\n--aa taa|smaa|dlaa|off: SMAA default; experimental native DLAA requires optional dlaa SDK feature and Vulkan RTX, otherwise runtime SMAA fallback. No sharpening added.");
                println!("--temporal-audit TICK: bounded raw main-view motion/depth plus frozen matrices; live enhanced offscreen --drive/--render-fps only; evidence under ignored local/.");
                println!("{}", settings::HELP);
                println!("{}", assists::HELP);
                println!("{}", input::HELP);
                println!("{}", grid_tools::ai_pacing::Settings::HELP);
                println!(
                    "--opponents 1..19: AI cars in the shared world (needs --body-contacts); --grid-position N: player grid slot (1 = pole)."
                );
                println!(
                    "--body-events PRIVATE_BP01: experimental registered impacts after solving, including wheel contacts. Single car/static peers and empty notifications; EVENTS appears in the title."
                );
                println!(
                    "--deformation PRIVATE_DF01: experimental source grid, wheel/shape rebuilding, physical callbacks and independently mapped body dents. Requires --drive and --body-contacts."
                );
                return Ok(None);
            }
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    let root = game_root(root)?;
    println!("game_root path={}", root.display());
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
        // Le Mans Series grid option: the Race Options choice in the
        // original's encoding (0x5BDF10), front of the class group when
        // none is set.
        let event = grid_tools::series::Event::prepare_on_grid(
            &root,
            name,
            &route,
            car_chosen.then_some(&player_car),
            opponents,
            opponent_cars.is_none(),
            series_seed(profile.series_seed),
            profile.grid_option.map_or(0, settings::GridOption::code),
        )?;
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
        }
        println!("{}", event.log_line());
    }
    let player_livery = choose_player_livery(&root, &player_car, wanted_livery);
    // Persisted play preferences never configure controlled tools, captures or probes.
    // This uses parsed mode state, not car/route/profile identity or a filename whitelist.
    let display_research = reference || smoke_policy_explicit || native_smoke_arm.is_some()
        || source_haze || include_batches || start_view || window_sort_explicit || car_transparent_sort
        || surface_specular_explicit || paint_response_explicit
        || reflection_calibration || graphics.reflection_mode == 3 || graphics.moving_probe
        || graphics.track_grade || graphics.window_pilot != window_response::Mode::Off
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
    let ordinary_display_preferences = graphics::ordinary_display_context(
        drive, output.is_some(), drive_ticks.is_some(), headless, collision, display_research);
    graphics.display_preferences(&profile, ordinary_display_preferences)?;
    let nondefault_tone_map = graphics.tone_map_override.is_some_and(|tone|
        tone != bevy::core_pipeline::tonemapping::Tonemapping::AgX);
    // Supervised bounded races use the same GPU Window camera as ordinary driving.
    graphics.validate_display_context(drive, output.is_some(), drive_ticks.is_some(), reference, collision, headless)?;
    if graphics.motion_shutter > 0. && (!graphics.enhanced() || !drive || collision) {
        return Err("--motion-shutter requires enhanced non-collision driving".into());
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
            || headless || collision || !player_car.is_default() || route.path() != Route::default().path()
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
        !graphics.enhanced() && graphics.anti_aliasing != 3,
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
    let start_sequence = StartSequence::load(&root, &route)?;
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
    if graphics.source_sun {
        if !graphics.enhanced() || (!track && !drive) {
            return Err("--sun source requires an enhanced track scene".into());
        }
        // The route's own lighting file where it has one (Haruna's night
        // routes), as the sky and water read it.
        let environment = grid_tools::environment::Environment::for_route(&root, &route)?;
        let bytes = read(&root.join(&environment.lighting_file))?;
        let sun = grid_formats::track_lighting::read_sun(&bytes)?;
        println!("source_sun angles={sun:?} direction_to_light={:?} mapping=source-basis radiometry=authored", sun.direction_to_light());
        graphics.saved_sun = Some(sun);
        if graphics.source_sun_colour {
            let rgb = environment.lighting.rgb("backlight_suncolour")
                .and_then(graphics::relative_sun_colour)
                .ok_or("source sun colour absent or outside supported range")?;
            println!("source_sun_colour normalized_rgb={rgb:?} radiometry=authored colour_space=assumed-linear");
            graphics.saved_sun_colour = Some(rgb);
        }
    } else if !graphics.enhanced() && !sun_authored && (track || drive) && !collision {
        // Baseline track scenes light from the track's own sun direction
        // (lighting.xml), not one authored direction for every track: faces
        // the original lights stood in shade (row 109, the Washington kerb).
        // Direction only; colour and lux stay the baseline's.
        // The route's own lighting.xml where it has one (Haruna's night
        // routes), with the lighting the fill also reads.
        let environment = grid_tools::environment::Environment::for_route(&root, &route)?;
        let [height_degrees, rotation_degrees] = environment.lighting.sun().ok_or("lighting.xml sun angles missing")?;
        let sun = grid_formats::track_lighting::Sun { height_degrees, rotation_degrees };
        println!("baseline_sun angles={sun:?} direction_to_light={:?} source={} radiometry=baseline", sun.direction_to_light(), environment.lighting_file);
        graphics.saved_sun = Some(sun);
        // GRID_BASELINE_FILL: linear (default), gamma or off (owner review);
        // linear-bevy is the fill before row 125, at Bevy's 0.45 ambient response.
        let mode = crate::dev::var("GRID_BASELINE_FILL").unwrap_or_else(|_| "linear".into());
        graphics.baseline_fill = match mode.as_str() {
            "off" => None,
            "linear" | "gamma" => graphics::Fill::from_lighting(&environment.lighting, graphics.sun_illuminance(), mode == "gamma"),
            "linear-bevy" => graphics::Fill::from_lighting(&environment.lighting, graphics.sun_illuminance(), false)
                .map(|f| graphics::Fill { ambient_brightness: f.ambient_brightness * graphics::BEVY_DIFFUSE_AMBIENT, ..f }),
            _ => return Err("GRID_BASELINE_FILL needs linear, gamma, linear-bevy or off".into()),
        };
        println!("baseline_fill mode={mode} fill={:?}", graphics.baseline_fill);
        // GRID_SURFACE_AO_SCALE=N overrides it for review (1: the earlier full AO).
        graphics.surface_ao_scale = crate::dev::var("GRID_SURFACE_AO_SCALE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .or_else(|| environment.lighting.scalar("sao_scale"))
            .filter(|s| s.is_finite() && (0. ..=1.).contains(s))
            .unwrap_or(graphics::SAO_SCALE_DEFAULT);
        println!("surface_ao_scale sao_scale={}", graphics.surface_ao_scale);
        // GRID_BASELINE_SPECULAR: source (default) or bevy, Bevy's own
        // reflectance (owner review). Same colour decoding as the fill.
        graphics.baseline_specular = match crate::dev::var("GRID_BASELINE_SPECULAR").as_deref() {
            Ok("bevy") => None,
            Ok("source") | Err(_) => graphics::Phong::from_lighting(&environment.lighting, graphics.sun_illuminance(), mode == "gamma"),
            _ => return Err("GRID_BASELINE_SPECULAR needs source or bevy".into()),
        };
        println!("baseline_specular phong={:?}", graphics.baseline_specular);
        if mode != "off" {
            graphics.emissive_unit = graphics::light_unit(&environment.lighting, graphics.sun_illuminance(), mode == "gamma");
            graphics.sun_level = graphics::sun_level(&environment.lighting, mode == "gamma").unwrap_or(1.);
            println!("baseline_sun_level level={:.4} reference={:.3}", graphics.sun_level,
                environment.lighting.rgb("backlight_suncolour").map_or(0., |sun| graphics::sun_reference(sun, false)));
        }
    }
    if graphics.enhanced() && (track || drive) && !collision && !headless {
        let environment = grid_tools::environment::Environment::for_route(&root, &route)?;
        // The lighting preset can be dark even when the route has no
        // time-of-day controller or forced headlight projectors.
        graphics.sun_level = graphics::sun_level(&environment.lighting, false).unwrap_or(1.);
        if !sun_authored {
            graphics.apply_route_sun_direction(&environment.lighting);
        }
        println!(
            "enhanced_sun_level level={:.4} illuminance={:.1} source={}",
            graphics.sun_level,
            graphics.sun_illuminance() * graphics.sun_level,
            environment.lighting_file,
        );
        if !graphics.source_sun && let Some(sun) = graphics.saved_sun {
            println!("enhanced_route_sun direction_to_light={:?} source={}",
                sun.direction_to_light(), environment.lighting_file);
        }
        if environment.mode() != grid_tools::time_of_day::Mode::None {
            graphics.emissive_unit = graphics::light_unit(&environment.lighting, graphics.sun_illuminance(), false);
        }
    }
    if source_haze {
        if !graphics.enhanced() || (!track && !drive) {
            return Err("--haze source requires an enhanced track scene".into());
        }
        let bytes = read(&root.join(route.track_file("lighting.xml")))?;
        graphics.saved_fog = Some(grid_formats::track_lighting::read_fog(&bytes)?);
    }
    if graphics.track_grade {
        if !graphics.enhanced() {
            return Err("--grade track requires --graphics enhanced".into());
        }
        graphics.saved_grade = Some(track_grade::load(&root, &route)?);
    }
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
        Some("pro_touge" | "demolition_derby") => None,
        Some(other) => {
            return Err(format!("unknown discipline {other}: race, drift_battle, drift_grand_prix, drift_freestyle or pro_touge").into());
        }
    };
    let freestyle = drift_format == Some(Format::DriftFreestyle);
    // Pro Touge: two runs against one AI car on a point-to-point road.
    let pro_touge = discipline.as_deref() == Some("pro_touge");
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
    } else if pro_touge {
        Some("pro_touge")
    } else {
        drift_format.and_then(|f| (f == Format::DriftBattle).then_some("drift_battle"))
    };
    if pro_touge && (opponents != Some(1) || !drive) {
        return Err("pro_touge needs --drive and one opponent (docs/TOUGE.md)".into());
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
    let drift = drift_format == Some(Format::DriftBattle);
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
    let mut drive_touch: Option<Option<tilt::Settings>> = None;
    let mut touge_run = None;
    let driving = if drive {
        track = true;
        reference = true;
        collision = false;
        start_view = true;
        // The device class decides assisted steering (record +0x33 -> +E6C).
        input_settings.apply_class(&mut driver_aids);
        #[cfg(target_os = "android")]
        let touch_screen = android::touch_screen();
        #[cfg(not(target_os = "android"))]
        let touch_screen = false;
        let touch = input_settings.touch_active(touch_screen);
        let (actions, pad) = input::load(&root, &input_settings, touch)?;
        // device=auto with a DirectInput wheel bound: the wheel class.
        input_settings.apply_wheel(&mut driver_aids, actions.wheel());
        if touch {
            let tilt = input_settings.tilt_settings();
            println!(
                "drive_input {input_settings} pad_preset={pad} touch=on touch_screen={touch_screen} tilt={tilt:?}"
            );
            drive_touch = Some(tilt);
        } else {
            println!("drive_input {input_settings} pad_preset={pad}");
        }
        drive_input = Some(actions);
        // One race of the event: the player's runtime and the AI field on
        // `route` from `player_slot` (built again for a Pro Touge's second
        // run, docs/TOUGE.md).
        #[allow(clippy::type_complexity)]
        let build_race = |route: &Route,
                          player_slot: usize|
         -> Result<
            (
                grid_tools::source_vehicle::Runtime,
                Option<grid_tools::body_geometry::BodyGeometry>,
                Option<Opponents>,
            ),
            Box<dyn std::error::Error>,
        > {
        let mut runtime = grid_tools::source_vehicle::Runtime::load(
            &root,
            route,
            &player_car,
            &format!("slot_{player_slot:02}"),
            200679,
        )?;
        println!("drive_car car={player_car} label={:?}", player_car.label());
        runtime.set_assists(driver_aids)?;
        println!("drive_assists {driver_aids}");
        runtime.enable_lap_timing(&root)?;
        if route.ignores_progress() {
            println!("drive_lap_timing enabled=false reason=progress-ignored");
        } else {
            println!(
                "drive_lap_timing enabled=true gates={} required_gates={} finish=0 clock=successful-simulation-ticks policy=independent-ordered-route-splits",
                runtime.lap_gate_count(),
                runtime.lap_required_gate_count()
            );
        }
        if let Some(source) = &body_events {
            let bytes = source.bytes(&root, "BP01")?;
            if bytes.len() != 28 {
                return Err("invalid private body event parameter extent".into());
            }
            runtime.body_events = Some(grid_tools::body_impact_parameters::read(&bytes)?);
            println!(
                "drive_body_events enabled=true scope=static-and-car-peers notifications=empty persistent-chains=absent"
            );
        }
        let geometry = contacts.as_ref().map(|table| -> Result<_, Box<dyn std::error::Error>> {
            if table.len() != 712 {
                return Err("invalid private body sampling extent".into());
            }
            let mut geometry = runtime.prepare_body_geometry(&root, table)?;
            if let Some(bytes)=&deformation {
                if bytes.len()!=252{return Err("invalid private deformation parameter extent".into());}
                let (limit,bulk)=grid_tools::deformation_parameters::read(bytes)?;
                runtime.enable_deformation(&root,&mut geometry)?;
                runtime.register_deformation_callbacks(limit,bulk,1)?;
                println!("drive_deformation enabled=true scope=static-and-car-peers source=player-lod1 wheel-view=source-wheel-anchors crt_seed=00000001 body_graphics=independent-grid-projection");
            }
            println!("drive_body_geometry enabled=true pool=20 boundary=cqtc order=boundary-first-then-archive materials=shared damage=owned-rng notifications=guarded");
            runtime.enable_dynamic_props(&root)?;
            println!("drive_dynamic_props enabled=true scope=constraint-free-breakables thresholds=physparams pieces=shared-world-bodies");
            Ok(geometry)
        }).transpose()?;
        let opponents = opponents
            .map(|n| -> Result<Opponents, Box<dyn std::error::Error>> {
                let table = contacts.as_deref().ok_or("missing CD01")?;
                let slots: Vec<String> = std::iter::once(player_slot)
                    .chain((0..=n).filter(|&i| i != player_slot))
                    .map(|i| format!("slot_{i:02}"))
                    .collect();
                let refs: Vec<&str> = slots.iter().map(String::as_str).collect();
                let parameters = deformation
                    .as_ref()
                    .map(|bytes| grid_tools::deformation_parameters::read(bytes))
                    .transpose()?;
                // Car 0 is the player's model; opponent k cycles the list.
                let field: Vec<CarModel> = std::iter::once(player_car.clone())
                    .chain((0..n).map(|i| {
                        opponent_cars.as_ref().map_or_else(
                            || player_car.clone(),
                            |list| list[i % list.len()].clone(),
                        )
                    }))
                    .collect();
                let entries: Vec<(&str, &CarModel)> =
                    refs.iter().copied().zip(field.iter()).collect();
                let mut multi = grid_tools::source_vehicle::multi::MultiRuntime::load_deforming_on(
                    &root,
                    route,
                    &entries,
                    table,
                    runtime.body_events,
                    parameters,
                )?;
                multi.enable_dynamic_props(&root)?;
                use grid_tools::ai_driver::{AiData, AiDriver, Parameters};
                // Every model's own AI classes and statistics (database vehicle row).
                let mut by_model = BTreeMap::new();
                for model in &field {
                    if !by_model.contains_key(model) {
                        // A Drift Battle reads the drift_battle AI config (docs/DISCIPLINES.md).
                        let data = AiData::load_route(
                            &root,
                            route,
                            model,
                            ai_format,
                        )?;
                        by_model.insert(model.clone(), data);
                    }
                }
                let ai = by_model[&player_car].clone();
                let car_ai: Vec<AiData> = field[1..].iter().map(|m| by_model[m].clone()).collect();
                let difficulty = ai_settings.difficulty;
                let parameters = Parameters::new(&ai, difficulty, |_| 1.)?;
                let characteristics = match &ai_characteristics {
                    Some(path) => grid_tools::ai_driver::read_characteristics(
                        &grid_formats::game_fs::read_to_string(path)?,
                    )?,
                    None => Vec::new(),
                };
                // Opponent k uses driver row k (row 0 is the player's slot).
                let drivers = (0..n)
                    .map(|i| -> Result<AiDriver, String> {
                        let row = characteristics.get((i + 1) % characteristics.len().max(1));
                        let p = Parameters::new(&car_ai[i], difficulty, |name| {
                            row.and_then(|r| r.get(name).copied()).unwrap_or(1.)
                        })?;
                        Ok(AiDriver::new(p, 0x5eed + i as u32 + 1))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let mistakes = (0..=n)
                    .map(|k| {
                        characteristics
                            .get(k % characteristics.len().max(1))
                            .and_then(|r| r.get("mistakes").copied())
                            .unwrap_or(1.)
                    })
                    .collect();
                if !characteristics.is_empty() {
                    println!(
                        "drive_ai_characteristics drivers={} source=private-table",
                        characteristics.len()
                    );
                }
                println!(
                    "drive_opponents enabled=true count={n} world=shared car_contacts=two-body driver=original-ai-port difficulty={difficulty} deformation={}",
                    if deformation.is_some() { "per-car-static-peers" } else { "disabled" }
                );
                println!("drive_ai_pacing {ai_settings}");
                let progress = grid_tools::lap_progress::load_route(&root, route)?.progress;
                let centre = |gate: &grid_formats::progress::Gate| -> [f32; 3] {
                    std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5)
                };
                let start = centre(&progress.gates[0]);
                // A point-to-point run (Haruna) finishes at its last gate.
                let run_finish = (progress.kind
                    == grid_formats::progress::TrackKind::PointToPoint)
                    .then(|| centre(progress.gates.last().unwrap()));
                let mut positions = vec![{
                    let p = runtime.pose();
                    [p[12], p[13], p[14]]
                }];
                positions.extend(multi.cars.iter().skip(1).map(|c| {
                    let p = c.pose();
                    [p[12], p[13], p[14]]
                }));
                let standings = match run_finish {
                    Some(finish) => {
                        grid_tools::race::Standings::new_run(&ai.line, start, finish, &positions)
                    }
                    None => {
                        let standings = grid_tools::race::Standings::new(
                            &ai.line,
                            trial_laps.unwrap_or(1),
                            start,
                            &positions,
                        )
                        .with_estimator(grid_tools::virtual_race::circuit_estimator(
                            &root,
                            route.path(),
                            difficulty,
                        )?);
                        match race_limit {
                            Some(limit) => standings.with_time_limit(limit),
                            None => standings,
                        }
                    }
                };
                // Lap races run the marshals' rules (race_start, serious_incident,
                // end_race); point-to-point runs have no flags [I].
                let flags = match run_finish {
                    Some(_) => None,
                    None => Some(grid_tools::race_flags::RaceFlags::load(
                        &root,
                        demolition,
                        &ai.line,
                        positions.len(),
                    )?),
                };
                let pacing = grid_tools::ai_pacing::Field::new(
                    grid_tools::ai_pacing::Data::load_for(
                        &root,
                        &ai_settings,
                        if drift { "drift_battle" } else { "circuit" },
                    )?,
                    ai_settings.clone(),
                    &ai.line,
                    trial_laps.unwrap_or(1),
                    start,
                    &positions,
                    0,
                    mistakes,
                    0x5eed,
                );
                let names = std::iter::once("You".to_string())
                    .chain((1..=n).map(|i| {
                        opponent_names
                            .as_ref()
                            .and_then(|v| v.get(i - 1))
                            .filter(|s| !s.is_empty())
                            .cloned()
                            .unwrap_or_else(|| format!("AI {i}"))
                    }))
                    .collect();
                let autopilot = (drive_ticks.is_some()
                    && crate::settings::diagnostics().autopilot)
                .then(|| AiDriver::new(parameters.clone(), 0x5eed));
                if autopilot.is_some() {
                    println!("drive_autopilot enabled=true scope=scripted-validation");
                }
                Ok(Opponents {
                    multi,
                    drivers,
                    ai,
                    standings,
                    names,
                    split_times: Default::default(),
                    autopilot,
                    after_finish: None,
                    throttles: vec![0.; n],
                    pacing,
                    ai_messages: Vec::new(),
                    car_ai,
                    flags,
                    yellow_flag: false,
                })
            })
            .transpose()?;
            Ok((runtime, geometry, opponents))
        };
        let (runtime, geometry, opponents) = build_race(&route, player_slot)?;
        if smoke_boundary == smoke_boundary::Mode::GroupedLiveDerby {
            let valid_runtime = |r: &grid_tools::source_vehicle::Runtime| r.car().stem() == "stk"
                && r.route().path() == "tracks/usa/detroit/route_8" && r.route().subroute() == 0
                && r.body_events.is_some() && r.deformation_enabled && r.deformation_registration.is_some();
            if player_slot != 11 || geometry.is_none() || !valid_runtime(&runtime)
                || opponents.as_ref().is_none_or(|o| o.drivers.len() != 11
                    || o.multi.cars.len() != 12 || !o.multi.cars.iter().all(valid_runtime))
            { return Err("Derby live actual 12-STK/11-driver/back-grid/damage runtime cohort differs".into()); }
            println!("smoke_boundary_derby cohort=12 all_stk=true ai_drivers=11 player_slot=11 damage=true ai_seed_base=0x5eed renderer=Baseline4 full_world_state_proof=false");
        }
        // A Pro Touge's second run: the reverse subroute, the slots swapped
        // [I] (docs/TOUGE.md §7).
        if pro_touge {
            let reverse = route.clone().with_subroute(1)?;
            let (runtime, geometry, opponents) = build_race(&reverse, 1 - player_slot)?;
            let length = |r: &Route| -> Result<f64, Box<dyn std::error::Error>> {
                Ok(f64::from(grid_tools::lap_progress::load_route(&root, r)?.progress.total_distance))
            };
            touge_run = Some((
                touge_event::NextRun {
                    runtime,
                    geometry,
                    opponents,
                    reset_line: Some(grid_tools::ai_driver::Line::load_route(&root, &reverse)?),
                    reset_tracker: grid_tools::source_vehicle::player_reset::ResetLine::load(&root, &reverse)?,
                    length: length(&reverse)?,
                },
                length(&route)?,
            ));
            println!("drive_touge version=1 event=setup runs=2 run2=subroute_1 slots=swapped");
        }
        // Set-up for headless replays of this log (grid-soak replay-log).
        println!(
            "drive_replay version=1 route={} opponents={} grid_position={}{}",
            route.path(),
            opponents.as_ref().map_or(0, |o| o.drivers.len()),
            player_slot + 1,
            // Only a non-default field is named, so default logs keep their form.
            match (&opponent_cars, player_car.is_default()) {
                (None, true) => String::new(),
                (list, _) => format!(
                    " car={player_car} opponent_cars={}",
                    list.as_ref().map_or(player_car.to_string(), |l| l
                        .iter()
                        .map(CarModel::stem)
                        .collect::<Vec<_>>()
                        .join(","))
                ),
            }
        );
        Some(Driving {
            shown: ShownPoses::default(),
            runtime,
            geometry,
            paused: false,
            failure: None,
            notices: Vec::new(),
            scripted_ticks: drive_ticks,
            scripted,
            handbrake_from,
            last_controls: None,
            segment: 0,
            started: Instant::now(),
            opponents,
            // A derby disqualifies a flipped player instead (0x60D590).
            auto_reset: grid_tools::source_vehicle::player_reset::PlayerReset::new(demolition),
            // The Yokohama arenas have no AI line.
            reset_line: if route.ignores_progress() {
                grid_tools::ai_driver::Line::load_route(&root, &route).ok()
            } else {
                Some(grid_tools::ai_driver::Line::load_route(&root, &route)?)
            },
            // Every route has a progress line, the arenas a placeholder one.
            reset_tracker: grid_tools::source_vehicle::player_reset::ResetLine::load(&root, &route)?,
        })
    } else {
        None
    };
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
    if eye.is_some() != target.is_some() {
        return Err("provide both --camera and --look-at".into());
    }
    if start_view && !track {
        return Err("start view requires a track scene".into());
    }
    let mut car = if collision {
        load_collision(&root, &route)?
    } else {
        load(&root, &route, (&player_car, player_livery), &lod, track, include_batches)?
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
    // GRID_NIGHT_LIGHTS=off leaves the pass out for matched before/after renders.
    let night_off = crate::dev::var("GRID_NIGHT_LIGHTS").is_ok_and(|v| v == "off");
    let night_mode = if track && !collision && !headless && !night_off && source_projector_request.is_none() && headlight_lumens.is_none() {
        grid_tools::time_of_day::Mode::for_route(&root, &route).unwrap_or(grid_tools::time_of_day::Mode::None)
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
        tree_cards = source_trees::append(&root, &route, &mut car, graphics.foliage_coverage, graphics.tree_sheet_colours)?;
    }
    let anchor = if let Some(driving) = &driving {
        Some(Mat4::from_cols_array(&driving.runtime.pose()))
    } else if reference || start_view {
        Some(grid_slot(&root, &route, "slot_00")?)
    } else {
        None
    };
    let mut cockpit = None;
    let mut exterior_drivers = None;
    if reference {
        let model = if let Some(driving) = &driving {
            model_offset(&driving.runtime)
        } else {
            anchor.unwrap()
        };
        append_car(&root, &lod, &mut car, model, &player_car, 0)?;
        if let Some(p) = &mut headlight_preparation { p.retain_anchor(0, model)?; }
        if let Some(p) = &mut night_preparation {
            p.retain_anchor(0, if driving.is_some() { model } else { Mat4::IDENTITY })?;
        }
        #[cfg(feature = "source-projector")]
        if let Some((p,_)) = &mut source_projector_preparation {p.retain_anchor(0,model)?;}
        // The cockpit of the player only (0x6138D0), when driving.
        if driving.is_some() {
            let opponents = driving.as_ref().and_then(|d| d.opponents.as_ref()).map_or(&[][..], |o| &o.multi.cars[1..]);
            let stems: Vec<&str> = (1..=opponents.len()).map(|k| field.models[field.car_model[k]].stem()).collect();
            // Each car's suit from its livery (docs/COCKPIT.md "Suit tint"):
            // the player wears the chosen livery; a mod's livery has no suit
            // of its own and keeps 00's.
            let suit_livery = if player_livery < livery_count(&root, &player_car) { player_livery } else { 0 };
            let liveries: Vec<String> = std::iter::once(format!("{}_{suit_livery:02}", player_car.stem()))
                .chain((1..=opponents.len()).map(|k| {
                    let model = &field.models[field.car_model[k]];
                    let index = opponent_livery(&root, model, &series_liveries, k, (&player_car, player_livery));
                    format!("{}_{index:02}", model.stem())
                }))
                .collect();
            let suits = suit::read(&root, &liveries).unwrap_or_else(|error| {
                eprintln!("driver suits skipped: {error}");
                vec![None; liveries.len()]
            });
            println!(
                "driver_suits liveries={liveries:?} tinted={}",
                suits.iter().filter(|s| s.is_some()).count()
            );
            match cockpit::append(&root, player_car.stem(), &mut car, model, suits[0].as_ref()) {
                Ok(c) => cockpit = Some(c),
                Err(error) => eprintln!("cockpit skipped: {error}"),
            }
            // The drivers seen from outside, the opponents' included.
            let offsets: Vec<Mat4> = opponents.iter().map(model_offset).collect();
            match exterior_driver::prepare(&root, &stems, &offsets, suits) {
                Ok(p) => exterior_drivers = p,
                Err(error) => eprintln!("exterior drivers skipped: {error}"),
            }
        }
        if let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref()) {
            // Other models are placed by the first opponent that drives them.
            for (m, model) in field.models.iter().enumerate().skip(1) {
                let k = field.car_model.iter().position(|&c| c == m).unwrap();
                let append_anchor = model_offset(&opponents.multi.cars[k]);
                append_car(&root, &lod, &mut car, append_anchor, model, m)?;
                if let Some(p) = &mut headlight_preparation { p.retain_anchor(m, append_anchor)?; }
                if let Some(p) = &mut night_preparation { p.retain_anchor(m, append_anchor)?; }
                #[cfg(feature = "source-projector")]
                if let Some((p,_)) = &mut source_projector_preparation {p.retain_anchor(m,append_anchor)?;}
            }
            // Each opponent wears its own shipped livery (01, 02, ...); the player keeps 00.
            for k in 1..opponents.multi.cars.len() {
                let m = field.car_model[k];
                let model = &field.models[m];
                let index = opponent_livery(&root, model, &series_liveries, k, (&player_car, player_livery));
                car.liveries.push(load_livery(&root, model, m, index)?);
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
    // The career team's livery (docs/TEAM_LIVERY.md) on the player and the team-mate; a model
    // without a livery_user package, or a failed composite, keeps the shipped livery.
    if let Some(design) = &profile.team_livery {
        match team_livery::apply(&root, &field.models, &field.car_model, &mut car, profile.teammate, design) {
            Ok(painted) => println!("team_livery_applied cars={painted}"),
            Err(error) => eprintln!("team livery skipped: {error}"),
        }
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
    if graphics.source_race_numbers || graphics.player_race_number.is_some() {
        if !graphics.enhanced() { return Err("race-number pilot requires enhanced graphics".into()); }
        if graphics.source_race_numbers {
            car_numbers::apply_source(&root, &field, &mut car, graphics.player_race_number)?;
        } else if let Some(number) = graphics.player_race_number {
            car_numbers::apply(&root, &player_car, &mut car, number)?;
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
    // the opt-in local probe and the paint pilot replace it.
    let car_reflections_level = match graphics.car_reflections {
        car_reflections::Level::Static
            if !(track && !collision && graphics.source_land)
                || graphics.reflection_mode == 3
                || graphics.paint_environment > 0. =>
        {
            car_reflections::Level::Off
        }
        level => level,
    };
    let reflection_masks = if car_reflections_level != car_reflections::Level::Off {
        car_reflection_overlay::Masks::prepare(&car, &field)
    } else {
        car_reflection_overlay::Masks::default()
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
        if race {
            // Races use the shipped start-light sequence time.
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
            let seconds = profile.time_limit.unwrap_or(90.);
            trial.state = trial.state.clone().with_time_limit(seconds)?;
            println!("drive_freestyle time_limit={seconds} progress=ignored");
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
    if headless {
        // The app's own simulation without a window, GPU or audio: the
        // renderer is never created (no wgpu backend) and every frame
        // advances exactly one fixed tick, as fast as the CPU allows.
        app.add_plugins(with_profile(
            DefaultPlugins
                .set(bevy::render::RenderPlugin {
                    render_creation: bevy::render::settings::RenderCreation::Automatic(
                        Box::new(bevy::render::settings::WgpuSettings {
                            backends: None,
                            ..default()
                        }),
                    ),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        ))
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)),
        ))
        .add_systems(FixedLast, headless_exit)
        // Presentation systems that need the renderer's resources are
        // skipped (each distinct error is logged once); the simulation
        // systems need none.
        .set_error_handler(headless_error);
        println!("drive_headless version=1 dt={}", grid_tools::source_vehicle::DELTA);
    } else if let Some(path) = output {
        if drive && let Some(cine) = cine::Cine::from_env(render_fps)? {
            app.insert_resource(cine)
                .add_systems(First, cine::pace.before(bevy::time::TimeSystems))
                .add_systems(PostUpdate, cine::shoot.before(bevy::transform::TransformSystems::Propagate))
                .add_systems(RunFixedMainLoop, shown_alpha.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
        }
        if drive && let Some(audit) = route_audit::Audit::from_env(
            grid_tools::lap_progress::load_route(&root, &route).ok().map(|p| p.progress.total_distance),
        )? {
            app.insert_resource(audit)
                .add_systems(PostUpdate, route_audit::shoot.before(bevy::transform::TransformSystems::Propagate));
        }
        if let Some(config) = graphics_audit_cfg.take().filter(|c| c.points > 0) {
            graphics_audit::install(&mut app, &root, &route, config)?;
        }
        if let Some(config) = motion_sequence {
            motion_capture::install(
                &mut app,
                config,
                &path,
                render_fps,
                drive_ticks,
                (graphics.width, graphics.height),
            )?;
        }
        let synchronous = !pipeline_warmup::capture_async();
        println!("capture_pipeline_compilation synchronous={synchronous} scope=offscreen-only");
        app.add_plugins(with_profile(
            DefaultPlugins
                // A capture's frame counter must not outrun background shader
                // compilation. Interactive windows keep Bevy's async default.
                .set(bevy::render::RenderPlugin {
                    render_creation: texture_upload::render_creation(),
                    synchronous_pipeline_compilation: synchronous,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        ))
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(Capture {
            path,
            target: None,
            frames: 0,
            requested: false,
            started: Instant::now(),
        })
        .add_systems(Update, capture);
        if render_fixed_step {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)),
            ));
            println!(
                "capture_fixed_step=true dt={} scope=offscreen-only",
                grid_tools::source_vehicle::DELTA
            );
        }
        if let Some(fps) = render_fps {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(1. / f64::from(fps)),
            ));
            println!("capture_render_clock virtual_fps={fps} measured_display_fps=false");
        }
    } else {
        let plugins = with_profile(
            DefaultPlugins
                .set(bevy::render::RenderPlugin {
                    render_creation: texture_upload::render_creation(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(transition::window(Window {
                        title: if drive {
                            "GRID independent driving prototype"
                        } else {
                            "GRID independent static resource viewer"
                        }
                        .into(),
                        resolution: (graphics.width, graphics.height).into(),
                        // [video] present_mode / frame_latency (default Bevy's Fifo, wgpu's 2).
                        present_mode: profile.present_mode.unwrap_or_default(),
                        desired_maximum_frame_latency: profile.frame_latency,
                        ..default()
                    }, windowed && drive_input.is_some())),
                    // Hosted: the front end's window stays when a race ends.
                    exit_condition: if hosted {
                        ExitCondition::DontExit
                    } else {
                        ExitCondition::OnAllClosed
                    },
                    ..default()
                }),
        );
        let plugins = if hosted { front_end_host::hosted(plugins, front_end_host::Gpu::Race) } else { plugins };
        #[cfg(target_os = "macos")]
        let plugins = if hosted { plugins } else { plugins.disable::<bevy::gilrs::GilrsPlugin>() };
        // Diagnostics GRID_MENU_LOOPS (front_end_host.rs): the scripted race
        // ends at its tick limit and goes back to the menu, as headless.
        if hosted && drive && crate::dev::var_os("GRID_MENU_LOOPS").is_some() {
            app.add_systems(FixedLast, headless_exit);
        }
        // GRID_AUDIO=off: silent research runs (frame_pacing.rs).
        app.add_plugins(if frame_pacing::audio_off() {
            plugins.disable::<bevy::audio::AudioPlugin>()
        } else {
            plugins
        });
        #[cfg(target_os = "macos")]
        if !hosted {
            macos_pad::install(&mut app);
        }
        if !drive {
            app.add_systems(Update, update_orbit);
        }
        // [video] render_height: the 3D view renders at most that many rows
        // and is stretched over the window; Android default auto (480-720
        // rows by the frame time).
        render_scale::install(&mut app, profile.video_render_height());
        // [video] refresh_pacing: frames paced to an even share of the
        // display's refresh, under Android's fixed cap (refresh_pace.rs).
        refresh_pace::install(&mut app, profile.video_refresh_pacing(), android_cap(&profile));
        // Window size from the native surface, optional refresh-rate hint.
        #[cfg(target_os = "android")]
        android_display::install(&mut app, profile.video_refresh_hz());
    }
    sky_motion_projected::install(&app);
    #[cfg(feature = "dlaa")]
    native_dlaa::install(&mut app);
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
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            // The original group mix (docs/AUDIO_RESEARCH.md); without it the
            // mixers keep the Normal/Chase levels.
            let mix = match grid_tools::audio_mix::Table::load(&root) {
                Ok(table) => Some(std::sync::Arc::new(table)),
                Err(error) => {
                    warn!("Audio group mix unavailable; Chase levels used: {error}");
                    None
                }
            };
            // A model whose bank fails to load is silent; the other cars
            // keep their engines.
            let banks = engine_sound::load_banks(&root, &field.models);
            // The EngineBay and Cockpit offsets of each model, for the
            // player's damage sounds.
            let emitters: Vec<[[f32; 3]; 2]> =
                banks.iter().map(|b| b.as_ref().map_or([[0., 0., 2.], [0., 0.5, 0.]], |b| [b.emitters[0], b.cockpit])).collect();
            engine_sound::install(&mut app, banks, mix.clone());
            match grid_tools::collision_audio::Bank::load(&root) {
                Ok(bank) => {
                    let heights: Vec<_> = field
                        .models
                        .iter()
                        .map(|m| {
                            grid_tools::collision_audio::Heights::of(&root, m).unwrap_or(grid_tools::collision_audio::Heights {
                                bottom: 0.,
                                roof: 1.,
                            })
                        })
                        .collect();
                    collision_sound::install(&mut app, bank, mix.clone(), heights, emitters, field.car_model.clone());
                }
                Err(error) => warn!("Collision audio unavailable; driving continues: {error}"),
            }
            // The track model's location ambience (AUDIO_RESEARCH §30); a
            // location without an AutoPlay is silent, as in the original.
            match grid_tools::ambience_audio::location(&root, &route)
                .map_err(|e| e.to_string())
                .and_then(|name| name.map_or(Ok(None), |n| grid_tools::ambience_audio::AutoPlay::load(&root, &n)))
            {
                Ok(Some(play)) => ambience_sound::install(&mut app, play, mix.clone()),
                Ok(None) => println!("ambience_audio version=1 event=none route={}", route.path()),
                Err(error) => warn!("Ambience audio unavailable; driving continues: {error}"),
            }
            // The crowds on the route's crowd cells (AUDIO_RESEARCH §31).
            match (grid_tools::crowd_audio::Bank::load(&root), grid_tools::crowd_audio::Cells::load(&root, &route)) {
                (Ok(bank), Ok(cells)) => crowd_sound::install(&mut app, bank, cells, mix.clone()),
                (Err(error), _) => warn!("Crowd audio unavailable; driving continues: {error}"),
                (_, Err(error)) => println!("crowd_audio version=1 event=none route={} reason={error}", route.path()),
            }
            match grid_tools::hud_audio::Bank::load(&root) {
                Ok(bank) => hud_sound::install(&mut app, bank, mix.clone()),
                Err(error) => warn!("HUD audio unavailable; driving continues: {error}"),
            }
            // Speech needs a race of the shared world (its standings).
            if driving.opponents.is_some()
                && let Err(error) = speech_sound::install(
                    &mut app,
                    root.clone(),
                    mix.clone(),
                    player_slot,
                    speech_identities(&root, &opponent_drivers, profile.teammate),
                    speech_sound::audio_name(&profile),
                    profile.career_speech.clone().map(|mut c| {
                        c.points = profile.points.clone().unwrap_or_default();
                        c
                    }),
                )
            {
                warn!("Speech unavailable; driving continues: {error}");
            }
            match grid_tools::tyre_audio::Bank::load(&root) {
                Ok(bank) => tyre_sound::install(&mut app, bank, mix),
                Err(error) => warn!("Tyre audio unavailable; driving continues: {error}"),
            }
        }
        // The track's particle light colours; absent keys or file keep the
        // original's (1, 1, 1).
        let particle_light = match read(&root.join(route.track_file("lighting.xml"))) {
            Ok(bytes) => grid_formats::track_lighting::read_particle_light(&bytes)
                .unwrap_or_else(|error| {
                    warn!("Track particle light unreadable; using defaults: {error}");
                    Default::default()
                }),
            Err(_) => Default::default(),
        };
        tyre_smoke::install(&mut app, &root, smoke_order, particle_light);
        if ground_effect_assets::enabled() {
            wheel_ground::install(&mut app);
            if let Err(error) = skid_marks::install(&mut app, &root, &field.models, &field.car_model, skid_order, skid_reflectance) {
                warn!("Skid marks unavailable; driving continues: {error}");
            }
            if let Err(error) = wheel_debris::install(&mut app, &root) {
                warn!("Wheel debris unavailable; driving continues: {error}");
            }
        }
        if let Some(actions) = drive_input.take() {
            #[cfg(any(windows, target_os = "android", target_os = "macos"))]
            if interactive || !cfg!(target_os = "macos") {
                let status = ffb::install(&mut app, &root, &input_settings, actions.wheel(), field.models[0].stem());
                println!("drive_force_feedback {status}");
            }
            // The original's pause menu (docs/PAUSE_MENU.md): Race Day free
            // race for timed events, test drive for free practice.
            let mut menu = pause_menu::PauseMenu::new(
                if trial_laps.is_some() {
                    pause_menu::Variant::FreeRace
                } else {
                    pause_menu::Variant::TestDrive
                },
                input_settings.device == input::Device::Wheel,
                driving.reset_tracker.is_some(),
                pause_menu::initial_options(&profile, Some(&actions)),
            );
            // The original autosaves its profile when a settings screen is
            // left (docs/PAUSE_MENU.md).
            menu.save_to = Some(settings::data_dir().join("settings.ini"));
            let variant = menu.variant;
            input::install(&mut app, actions);
            #[cfg(target_os = "android")]
            android_pad::install(&mut app);
            if let Some(tilt) = drive_touch {
                // device=auto: a connected pad hides the touch zones and tilt.
                touch_controls::install(
                    &mut app,
                    tilt,
                    input_settings.device == input::Device::Auto,
                );
            }
            let labels = pause_menu::Labels::load(&root);
            // The original's overlay fade and loading screen
            // (docs/SCREEN_FLOW.md): black with "Loading" until the
            // pipelines are warm, then the race fades in.
            if windowed {
                transition::install(&mut app, labels.get("loading"), transition::Start::Race);
            }
            pause_menu::install(&mut app, menu, labels);
            perf_test::install(&mut app);
            adpf::install(&mut app);
            // Android: the mobile preset (lower render resolution).
            mobile::install(&mut app);
            // Phone CPU placement experiments and per-thread scheduler counters
            // (cpu_place.rs, docs/ANDROID_CPU.md); off by default.
            cpu_place::install(&mut app);
            // Phone thermal headroom in frame_stats and the optional thermal
            // governor (thermal.rs, GRID_THERMAL_GOV); the governor is off by default.
            thermal::install(&mut app);
            // The Race Options front end with Driver Aids before the race
            // (docs/DRIVER_AIDS.md); not for scripted runs.
            if profile.front_end != Some(false)
                && driving.scripted_ticks.is_none()
                && !settings::diagnostics().autopilot
            {
                driving.paused = true;
                front_end::install(&mut app, driving.runtime.assists, front_end::Video::from_settings(&profile));
            }
            // The original HUD and post-race screens (docs/RACE_HUD.md): the
            // OSD scene from the install when it loads, else plain panels.
            if let Err(error) = osd_scene::install(&mut app, &root) {
                warn!("Original OSD unavailable, plain HUD panels used: {error}");
            }
            race_hud::install(&mut app);
            // Frame-rate counter ([osd] fps; on by default on Android, F9 on the desktop).
            fps_counter::install(
                &mut app,
                profile.osd_fps.unwrap_or(cfg!(target_os = "android")),
            );
            post_race::install(&mut app, variant);
            results_art::install(&mut app, &root);
        }
        // Drift Battle on top of the race, Drift GP on top of the solo run
        // (docs/DISCIPLINES.md).
        if let Some(format) = drift_format {
            let cars = driving.opponents.as_ref().map_or(1, |o| o.multi.cars.len());
            // The virtual race's driver skill: the player 1.0 (0x62B170 without a
            // driver row), opponent k its characteristics row's virtual_performance.
            let characteristics = match &ai_characteristics {
                Some(path) => grid_tools::ai_driver::read_characteristics(&grid_formats::game_fs::read_to_string(path)?)?,
                None => Vec::new(),
            };
            let performances: Vec<f32> = (0..12)
                .map(|k| {
                    characteristics
                        .get(k % characteristics.len().max(1))
                        .filter(|_| k > 0)
                        .and_then(|r| r.get("virtual_performance").copied())
                        .unwrap_or(1.)
                })
                .collect();
            drift_event::install(
                &mut app,
                &root,
                &route,
                (format, cars, trial_laps.unwrap_or(1)),
                ai_settings.difficulty,
                &performances,
            )?;
            if let Some(mut post) = app.world_mut().get_resource_mut::<post_race::PostRace>() {
                post.drift = true;
            }
        }
        if !car_classes.is_empty() {
            app.insert_resource(post_race::CarClasses(std::mem::take(&mut car_classes)));
        }
        if let Some(points) = &race_points {
            app.insert_resource(post_race::RacePoints(points.clone()));
        }
        if demolition {
            let cars = driving.opponents.as_ref().map_or(1, |o| o.multi.cars.len());
            let settings = grid_tools::demolition::Settings::load(&root)?;
            println!("drive_demolition version=1 event=setup cars={cars} settings={settings:?}");
            app.insert_resource(demolition_event::DemolitionEvent::new(settings, cars))
                .add_systems(FixedUpdate, demolition_event::tick.after(drive_tick));
        }
        // Le Mans: the time-limited race, its class results and the time of
        // day on the route that has one (docs/LE_MANS.md).
        let mode_result = grid_tools::time_of_day::Mode::for_route(&root, &route);
        let mode = if headlight_preparation.is_some() || source_projector_request.is_some() {
            mode_result.map_err(|e| format!("requested headlight pilot: source route mode unavailable: {e}"))?
        } else {
            mode_result.unwrap_or(grid_tools::time_of_day::Mode::None)
        };
        if race_limit.is_some() || mode == grid_tools::time_of_day::Mode::Timeline {
            let db = grid_tools::read_database(&root)?;
            let mut cars = vec![driving.runtime.car().clone()];
            if let Some(o) = &driving.opponents {
                cars.extend(o.multi.cars.iter().skip(1).map(|c| c.car().clone()));
            }
            let classes = cars
                .iter()
                .map(|c| grid_tools::series::lemans_class(&db, c))
                .collect::<Result<Vec<_>, _>>()?;
            let timeline = grid_tools::time_of_day::Timeline::load(&root, &route)?;
            println!(
                "drive_time_of_day version=1 event=setup mode={mode:?} curves={} classes={}",
                timeline.as_ref().map_or(0, |t| t.curves.len()),
                classes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(",")
            );
            app.insert_resource(le_mans_event::LeMansEvent::new(race_limit, mode, classes, timeline))
                .add_systems(Startup, le_mans_event::spawn_hud)
                .add_systems(Update, le_mans_event::show_hud)
                .add_systems(FixedUpdate, le_mans_event::tick.after(drive_tick));
        }
        // The minimap brake light's recommended speeds for the player's
        // AI track class (speed_advice; none on routes without them).
        let advice_class = player_car.vehicle(&root).map(|v| v.ai_track).unwrap_or_default();
        let advice = speed_advice::Table::load(&root, route.path(), &advice_class).unwrap_or_else(|e| {
            println!("speed_advice version=1 event=error {e}");
            None
        });
        println!(
            "speed_advice version=1 event=table route={} class={advice_class} loaded={}",
            route.path(),
            advice.is_some()
        );
        app.insert_resource(speed_advice::SpeedAdvice::new(advice));
        // The minimap camera's per-track values (race_osd::MapView).
        let map_view = race_osd::MapView::load(&root, route.path());
        println!(
            "osd_minimap version=1 event=view route={} zoom={} behind={} above={}",
            route.path(),
            map_view.zoom,
            map_view.behind,
            map_view.above
        );
        app.insert_resource(map_view);
        // The world record the record pill compares a new best with.
        let world_record = race_hud::WorldRecord::load(&root, route.path(), player_car.stem());
        println!(
            "osd_record version=1 event=world_record route={} car={} seconds={:?}",
            route.path(),
            player_car.stem(),
            world_record.0
        );
        app.insert_resource(world_record);
        // The team-mate's name tag (name_tag.rs): a race with `[game] teammate` (the career
        // field's team-mate) and that opponent in the field.
        if let Some(k) = profile.teammate.filter(|&k| k > 0)
            && driving.opponents.as_ref().is_some_and(|o| k < o.multi.cars.len())
        {
            let mate = name_tag::TeamMate::load(&root, k, opponent_drivers.get(k - 1).copied().flatten());
            println!("osd_tag version=1 event=team_mate car={} flag={:?}", mate.car, mate.flag);
            app.insert_resource(mate);
        }
        // The career rival's name tag: a race with `[game] rival` (written by the career for a
        // race of the player's own event, name_tag.rs `RivalRule`).
        if let Some(rule) = profile.rival
            && driving.opponents.is_some()
        {
            let rival = name_tag::Rival::load(&root, rule, &opponent_drivers);
            println!("osd_tag version=1 event=rival rule={:?} flags={}", rival.rule, rival.flags.iter().flatten().count());
            app.insert_resource(rival);
        }
        if let Some((next, length)) = touge_run.take() {
            app.insert_resource(touge_event::TougeEvent::new(
                grid_tools::touge::Settings::load(&root)?,
                length,
                next,
            ))
            .add_systems(FixedUpdate, touge_event::tick.after(drive_tick));
        }
        if interactive {
            cap_catch_up(&mut app);
            // Captures step whole ticks and draw the last one as before.
            app.add_systems(RunFixedMainLoop, shown_alpha.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
            frame_pacing::install(&mut app);
        }
        app.insert_resource(driving)
            .insert_resource(Time::<Fixed>::from_seconds(f64::from(
                grid_tools::source_vehicle::DELTA,
            )))
            .add_systems(FixedUpdate, drive_tick)
            .add_systems(Last, drive_exit_log)
            .init_resource::<DeformationPresentation>()
            .init_resource::<free_look::FreeLook>()
            .add_systems(
                Update,
                (
                    drive_actions,
                    free_look::update,
                    drive_present,
                    dynamic_props::present,
                    dynamic_props::float_check,
                )
                    .chain(),
            )
            .add_systems(Update, update_start_lights);
        damage_parts::install(&mut app, &root, &field.models, &field.car_model);
        // Hidden pieces of unbroken props skip the per-entity passes (F574).
        lean_pieces::install(&mut app);
        // Static track parts and intact props drawn as merged meshes (F576).
        static_batch::install(&mut app);
        // Car parts drawn as one mesh per car and material (F584), opponents
        // at the original's levels of detail (docs/CAR_LOD.md).
        car_lod::load(&root);
        car_batch::install(&mut app);
        camera::install(&mut app, &root, field.models[0].stem(), profile.fov());
        player_view_visibility::install(&mut app);
        cockpit::install(&mut app);
        exterior_driver::install(&mut app);
        track_environment::install(&mut app, &root, &route);
        vehicle_lights::install(&mut app, mode, field.car_model.len());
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
        reset_fade::install(&mut app);
        if app.world().contains_resource::<input::Actions>() {
            replay::install(&mut app, &root, &route);
            flashback::install(&mut app, ai_settings.difficulty, &root);
            replay_effects::install(&mut app);
        }
    }
    // Static references also spawn Hidden ornament levels; select them in every
    // scene. The system already skips apps without an ornament Lods resource.
    ornament_lod::install(&mut app);
    if track && graphics.source_trees {
        source_trees::install(&mut app);
        tree_cards::install(&mut app, std::mem::take(&mut tree_cards));
    }
    #[cfg(feature = "dlaa")]
    if graphics.thin_motion_antenna {
        thin_motion::install(&mut app)?;
    }

    if track
        && !collision
        && ground_effect_assets::enabled()
        && let Err(error) = ground_detail::install(&mut app, &root, &route)
    {
        warn!("Ground cover unavailable; continuing: {error}");
    }
    if graphics.source_ibl && (!graphics.enhanced() || !graphics.source_sky || !track) {
        return Err(
            "--ibl source requires enhanced graphics and a source-sky track scene".into(),
        );
    }
    // The route's own sky on every track and preset (docs/SKY.md).
    if graphics.source_sky && track {
        sky::install(&mut app, &root, &route, graphics.source_ibl, graphics.source_sky_tone)?;
    }
    if night_mode != grid_tools::time_of_day::Mode::None {
        let (street, cookie, timeline) = night_lights::load(&root, &route);
        let headlights = night_preparation
            .take()
            .map(headlight_frame::Preparation::finish)
            .transpose()
            .unwrap_or_else(|error| {
                eprintln!("night_lights headlights skipped: {error}");
                None
            });
        night_lights::install(&mut app, night_lights::Setup {
            mode: night_mode,
            unit: graphics.emissive_unit.unwrap_or(graphics.sun_illuminance() / std::f32::consts::PI),
            street,
            headlights,
            still: (!drive).then(|| anchor.unwrap_or(Mat4::IDENTITY)),
            cookie,
            timeline,
        })?;
    }
    // Time-of-day routes: the scene lights follow the timeline
    // (docs/TRACK_ENVIRONMENT.md "Night level").
    if track && !collision && grid_tools::time_of_day::Mode::for_route(&root, &route).ok() == Some(grid_tools::time_of_day::Mode::Timeline) {
        let environment = grid_tools::environment::Environment::for_route(&root, &route)?;
        let timeline = grid_tools::time_of_day::Timeline::load(&root, &route).ok().flatten();
        timeline_lighting::install(&mut app, &environment.lighting, timeline, &graphics, !sun_authored);
    }
    if let Some(frames) = graphics.benchmark_frames {
        graphics_benchmark::install(&mut app, frames);
    }
    if !lamp_signals_explicit && drive && !collision && !headless && native_smoke_context.is_none() {
        // The isolated native smoke diagnostic requires lamps off in all three arms.
        graphics.lamp_signals = lamp_signals::Mode::from_authored_state(
            app.world().get_resource::<vehicle_lights::State>(),
        );
    }
    if graphics.lamp_signals != lamp_signals::Mode::Off {
        match lamp_signals::prepare(&root, &car, field.car_model.len().max(1)) {
            Ok(prepared) => {
                app.insert_resource(prepared);
                lamp_signals::install(&mut app, graphics.track_grade)?;
            }
            Err(error) if graphics.lamp_signals == lamp_signals::Mode::Authored => {
                eprintln!("lamp_signals authored source unavailable: {error}; using scene materials");
                graphics.lamp_signals = lamp_signals::Mode::Off;
            }
            Err(error) => return Err(error.into()),
        }
    }
    lamp_materials::prepare_frames(&mut car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
    lamp_materials::validate(&car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
    if graphics.lamp_reflectors != lamp_materials::Mode::Off || graphics.lamp_lenses != lamp_materials::Mode::Off || graphics.lamp_signals != lamp_signals::Mode::Off {
        lamp_materials::install(&mut app);
    }
    if !matches!(car_reflections_level, car_reflections::Level::Off | car_reflections::Level::Static)
        && graphics.reflection_mode == 3
    {
        return Err("--car-reflections replaces --reflections probe; choose one".into());
    }
    car_reflections::install(&mut app, car_reflections_level, &root, &route);
    if car_reflections_level != car_reflections::Level::Off {
        car_reflection_overlay::install(&mut app)?;
        pane_slab::install(&mut app);
    }
    if graphics.paint_environment > 0. {
        paint_environment::install(&mut app)?;
    }
    if graphics.window_pilot != window_response::Mode::Off {
        window_response::install(&mut app, graphics.window_pilot)?;
    }
    #[cfg(feature = "dlaa")]
    native_glazing::install(&mut app, &graphics)?;
    perf_timing::install(&mut app);
    asset_counts::install(&mut app);
    pipeline_warmup::install(&mut app);
    if interactive {
        pipeline_warmup::StartHold::install(&mut app);
    }
    #[cfg(feature = "profile")]
    span_profile::install(&mut app);
    if gpu_passes::enabled() {
        gpu_passes::install(&mut app);
    }
    frame_split::install(&mut app);
    fixed_ticks::install(&mut app, |world| world.get_resource::<Driving>().map(|d| d.runtime.ticks), BUILD_REVISION);
    mesh_upload_probe::install(&mut app);
    mesh_stream::install(&mut app);
    shadow_cull::install(&mut app);
    if track && !headless {
        app.add_systems(Update, object_materials::patch_csm_coverage);
    }
    light_clusters::install(&mut app, graphics.reflection_mode == 3);
    if shadow_layout::enabled() && graphics.shadow_quality.map_size().is_some() {
        shadow_layout::install(&mut app, graphics.shadow_quality);
    }
    if let Some(script) = window_transition_script {
        window_transitions::install(&mut app, script);
    }
    if window_sort_current {
        window_response::install_current_sort(&mut app);
    }
    smoke_compositor::install(&mut app, smoke_compositor);
    ground_skid_pass::install_profile(&mut app, ground_skid_pass, ground_skid_profile)?;
    if let Some(target) = oit_capacity_target {
        let directory = app.world().resource::<Capture>().path.with_file_name("oit-capacity");
        oit_capacity_audit::install(&mut app, target, &directory)?;
    }
    if car_transparent_sort {
        window_response::install_current_car_sort(&mut app);
    }
    if motion_phase_map {
        let path = app.world().resource::<Capture>().path.clone();
        skid_phase_ledger::install(&mut app, &path, skid_order, motion_phase_profile)?;
    }
    if smoke_ct != smoke_ct_neutral::Mode::Off {
        let path = app.world().resource::<Capture>().path.clone();
        smoke_ct_neutral::install(&mut app, smoke_ct, Some(&path))?;
    }
    if smoke_boundary != smoke_boundary::Mode::Off {
        let path = (smoke_boundary == smoke_boundary::Mode::GroupedDirect)
            .then(|| app.world().resource::<Capture>().path.clone());
        smoke_boundary::install(&mut app, smoke_boundary, path.as_deref(), motion_phase_profile)?;
    }
    if let Some(context) = native_smoke_context {
        smoke_boundary::install_native_diagnostic(&mut app, context)?;
    }
    if smoke_boundary::automatic_selected(drive,!headless,ground_effect_assets::enabled(),
        smoke_order==tyre_smoke::SmokeOrder::Groups,smoke_policy_explicit) {
        smoke_boundary::install_automatic(&mut app)?;
    } else if drive {
        println!("smoke_boundary mode=ordinary_existing explicit_policy={} ground_effects={} groups={} rendered={} automatic_not_installed=true",
            smoke_policy_explicit,ground_effect_assets::enabled(),smoke_order==tyre_smoke::SmokeOrder::Groups,!headless);
    }
    if let Some(target) = window_phase_target {
        let path = app.world().resource::<Capture>().path.clone();
        window_phase_audit::install(&mut app, target, &path)?;
    }
    if graphics.track_grade {
        track_grade::install(&mut app);
    }
    if matches!(graphics.reflection_mode, 1 | 2) {
        if !graphics.enhanced() {
            return Err("deferred/SSR reflections require enhanced graphics".into());
        }
        app.insert_resource(bevy::pbr::DefaultOpaqueRendererMethod::deferred());
    }
    // The route's layered road and infield on every preset (docs/SKY.md);
    // land.pssg and its layered infield on every preset too (ground cover
    // lies on it, F699).
    if graphics.layered_track && track && !collision {
        if !matches!(graphics.reflection_mode, 1 | 2)
            && ground_ao::enabled()
            && let Some(anchor) = anchor
        {
            ground_ao::install(&mut app, &root, &route, &field, anchor)?;
        }
        let land = graphics.source_land;
        track_surface::install(&mut app, &root, &route, land, surface_rgb_override.as_deref())?;
    }
    // land.pssg's water.fx draws, which load_package leaves out (row 108).
    if track && !collision && graphics.source_land {
        water::install(&mut app, &root, &route)?;
    }
    // objects.pssg's god-ray cards (row 107).
    if track {
        light_shafts::install(&mut app, &root, &route)?;
    }
    if graphics.reflection_mode == 3 {
        if !graphics.enhanced()
            || !graphics.source_ibl
            || !track
            || collision
            || !(reference || drive)
            || (!route.is_default() && !native_smoke_route_admitted)
        {
            return Err("--reflections probe requires enhanced source IBL and default Donington or the exact validated native BMW route".into());
        }
        scene_probe::install(&mut app, &root, &route)?;
    }
    if graphics.moving_probe && graphics.reflection_mode != 3 {
        return Err("--probe-update moving requires --reflections probe".into());
    }
    if reflection_calibration {
        if !track || collision || !(reference || drive) {
            return Err("reflection calibration requires Donington reference/drive".into());
        }
        scene_probe::install_calibration(&mut app, &root, &route)?;
    }
    if graphics.enhanced() && graphics.clearcoat_prepass_fix {
        clearcoat_prepass::install(&mut app);
    }
    if graphics.enhanced() && graphics.wheel_shutter_seconds > 0. {
        sidewall_filter::install(&mut app);
    }
    if graphics.enhanced() && drive && graphics.wheel_geometry_shutter_seconds > 0. {
        wheel_exposure::install(&mut app);
    }
    // The phone prints it too, for the mip skip's bytes (F956).
    if graphics.enhanced() || mobile::enabled() {
        app.add_systems(Last, graphics_texture_state);
    }
    #[cfg(feature = "paint-specular")]
    app.insert_resource(body_specular);
    if from_menu || to_menu {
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
        app.insert_resource(career_screen::ResultPath(path))
            .init_resource::<career_screen::TopSpeed>()
            .add_systems(Update, career_screen::track_top_speed)
            .add_systems(Last, career_screen::write_result);
    }
    if graphics.object_coverage != object_materials::CoverageMode::Off {
        println!("object_coverage mode={:?} target={} mapping=Bevy-A2c-remap-or-Mask35-authored-thickness source_parity=false samples_required={} aa={}", graphics.object_coverage, object_materials::COVERAGE_TARGET, if graphics.enhanced() { 1 } else { 4 }, graphics.anti_aliasing);
        app.add_systems(PostStartup, object_materials::assert_coverage_msaa);
    }
    if crowd_preview != crowd_preview::Mode::Off {
        let prepared = if let Some(request)=selected_actor_request.as_ref() {
            crowd_preview::prepare_with_request(&root, &route, crowd_preview, Some(request))?
        } else {
            crowd_preview::prepare(&root, &route, crowd_preview)?
        };
        let flash = if crowd_flash_preview != flash_preview::Mode::Off {
            let anchors = crowd_preview::flash_fixture_anchors(&root, &prepared)?;
            Some(flash_preview::prepare(&root, crowd_flash_preview, &anchors)?)
        } else { None };
        crowd_preview::install(&mut app, prepared)?;
        if let Some(flash) = flash { flash_preview::install(&mut app, flash)?; }
    } else if drive && !headless && track && !collision
        && let Err(error) = crowd_billboards::install_route(&mut app, &root, &route)
    {
        warn!("Crowd population unavailable on {}: {error}", route.path());
    }
    // Private trial integration: historic target adapters require their old artifact.
    if foundation_front != foundation_front::Mode::Off || foundation_backing != foundation_backing::Mode::Off
        || graphics.object_coverage != object_materials::CoverageMode::Off || graphics.double_fence_wire {
        return Err("normal source-coverage trial cannot combine with legacy panel/fence diagnostics".into());
    }
    foundation_backing::register_source_material(&mut app)?;
    foundation_front::install(&mut app, foundation_front);
    foundation_front_audit::install(&mut app, foundation_front);
    foundation_backing::install(&mut app, foundation_backing)?;
    if let Some(cockpit) = cockpit {
        app.insert_resource(cockpit);
    }
    if let Some(pending) = exterior_drivers {
        app.insert_resource(pending);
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
        // The upload path, then the BC images made while the app was built
        // (the OSD scene) and any added later on it (F603).
        .add_systems(
            PreStartup,
            (texture_upload::configure, texture_upload::convert_existing).chain(),
        )
        .add_systems(Last, texture_upload::convert_added)
        .add_systems(Startup, setup)
        .add_systems(Update, object_materials::update_night_emissive);
    if to_menu {
        app.insert_resource(LauncherToMenu);
    }
    Ok(Some(app))
}
fn camera_transform(orbit: &Orbit) -> Transform {
    let target = orbit.target;
    let offset = Vec3::new(
        orbit.yaw.sin() * orbit.pitch.cos(),
        orbit.pitch.sin(),
        orbit.yaw.cos() * orbit.pitch.cos(),
    ) * orbit.distance;
    Transform::from_translation(target + offset).looking_at(target, Vec3::Y)
}
fn graphics_texture_state(images: Res<Assets<Image>>, mut emitted: Local<bool>) {
    if *emitted {
        return;
    }
    *emitted = true;
    let bc = images
        .iter()
        .filter(|(_, image)| {
            matches!(
                image.texture_descriptor.format,
                TextureFormat::Bc1RgbaUnorm
                    | TextureFormat::Bc1RgbaUnormSrgb
                    | TextureFormat::Bc3RgbaUnorm
                    | TextureFormat::Bc3RgbaUnormSrgb
            )
        })
        .count();
    println!(
        "graphics_texture_state poststartup=true bc1_bc3_assets={bc} {}",
        texture_upload::summary()
    );
}

#[derive(bevy::ecs::system::SystemParam)]
struct PaintMaskResources<'w> {
    occlusion: ResMut<'w, body_occlusion::Prepared>,
    reflection: ResMut<'w, car_reflection_overlay::Masks>,
    lamp_prepared: Option<Res<'w, lamp_signals::Prepared>>,
    #[cfg(feature = "paint-specular")]
    specular: ResMut<'w, body_specular::Prepared>,
    #[cfg(feature = "dlaa")]
    glazing: Option<Res<'w, native_glazing::Sampling>>,
}

// Bevy system parameters are separate ECS borrows, not a public call interface.
#[allow(clippy::too_many_arguments)]
fn setup(
    mut commands: Commands,
    mut car: ResMut<Car>,
    mut meshes: ResMut<Assets<Mesh>>,
    material_assets: foundation_backing::SourceAssets,
    mut images: ResMut<Assets<Image>>,
    orbit: Res<Orbit>,
    capture: Option<ResMut<Capture>>,
    adapter: Res<bevy::render::renderer::RenderAdapterInfo>,
    device: Res<bevy::render::renderer::RenderDevice>,
    driving: Option<Res<Driving>>,
    field: Res<Field>,
    graphics: Res<graphics::Settings>,
    mut scattering_media: ResMut<Assets<bevy::light::atmosphere::ScatteringMedium>>,
    overrides: Option<Res<texture_overrides::Active>>,
    start: Option<Res<StartSequence>>,
    mut paint_masks: PaintMaskResources,
) {
    println!(
        "renderer adapter={:?} backend={:?} driver={:?} driver_info={:?} features={:?}",
        adapter.name,
        adapter.backend,
        adapter.driver,
        adapter.driver_info,
        device.features()
    );
    #[cfg(feature = "dlaa")]
    let native_glazing = paint_masks.glazing.is_some();
    // One grouped SystemParam preserves setup's existing argument count.
    let foundation_backing::SourceAssets { standard: mut materials, raw: mut source_materials, decals } = material_assets;
    let mut source_handles = std::collections::HashMap::new();
    let mut source_coverage_parts = 0usize;
    let body_occlusion_handles = body_occlusion::upload(&mut paint_masks.occlusion, &mut images, graphics.sampler(false));
    let reflection_masks = paint_masks.reflection.upload(&mut images, graphics.sampler(false));
    #[cfg(feature = "paint-specular")]
    let body_specular_handles = body_specular::upload(&mut paint_masks.specular, &mut images, graphics.sampler(false));
    let mut occluded_liveries = BTreeMap::new();
    let mut texture_handles = BTreeMap::new();
    for (name, dds) in &car.textures {
        let image = texture_upload::image(
            dds,
            graphics.sampler(car.track),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .expect("validated DDS image");
        if overrides.as_ref().is_some_and(|o| o.0.contains(name)) {
            println!("texture_override_image key={name:?} format={:?} size={:?} mip_levels={} scope=after-device-selection-shared-helper",image.texture_descriptor.format,image.texture_descriptor.size,image.texture_descriptor.mip_level_count);
        }
        texture_handles.insert(name.clone(), images.add(image));
    }
    let mut material_handles = BTreeMap::new();
    let tread_normals = upload_tread_normals(&car, &field, &graphics, &mut images);
    let lamp_normal = lamp_materials::upload_normal(&car, graphics.lamp_reflectors, graphics.lamp_lenses, &mut images, graphics.sampler(false));
    commands.insert_resource(lamp_materials::Prepared(lamp_normal));
    if graphics.lamp_signals != lamp_signals::Mode::Off {
        commands.insert_resource(lamp_signals::upload(paint_masks.lamp_prepared.as_deref().expect("prepared actual lamp banks"), &mut images, graphics.sampler(false)));
    }
    let liveries = std::mem::take(&mut car.liveries);
    let mut livery_images: BTreeMap<(usize, String), Handle<Image>> = BTreeMap::new();
    let mut livery_materials: BTreeMap<(usize, String), Handle<StandardMaterial>> = BTreeMap::new();
    let bindings = car.bindings.clone();
    let track = car.track;
    let start = start.map(|s| s.clone()).unwrap_or_default();
    let start_light_images: Vec<Option<Handle<Image>>> = start
        .textures
        .iter()
        .map(|name| {
            texture_handles
                .get(&format!("objectstextures.pssg#{name}"))
                .cloned()
        })
        .collect();
    if graphics.object_coverage != object_materials::CoverageMode::Off {
        assert!(car.parts.iter().any(|part| part.material == object_materials::COVERAGE_TARGET),
            "object coverage target absent: refusing misleading control/candidate");
    }
    let decal_materials = car.decal_materials.clone();
    let object_glass_materials = car.object_glass_materials.clone();
    let object_two_sided_materials = car.object_two_sided_materials.clone();
    let object_opaque_csm_materials = car.object_opaque_csm_materials.clone();
    // GRID_OBJECT_EMISSIVE=off leaves the maps out (matched before/after review).
    let object_emissive_materials = if crate::dev::var("GRID_OBJECT_EMISSIVE").as_deref() == Ok("off") {
        Default::default()
    } else {
        car.object_emissive_materials.clone()
    };
    let emissive_unit = graphics.emissive_unit.unwrap_or(graphics.sun_illuminance() / std::f32::consts::PI);
    let emissive_time = car.emissive_time;
    let mut emissive_drawn = 0;
    let mut emissive_missing = std::collections::BTreeSet::new();
    // Breakable-prop pieces of one library draw share a mesh asset.
    // Keyed by source mesh, draw and material, plus a hash of the indices;
    // each key keeps every distinct index list.
    let mut piece_meshes: std::collections::HashMap<(String, String, u64), Vec<Handle<Mesh>>> =
        std::collections::HashMap::new();
    let mut piece_parts = 0;
    let ornament_levels = std::mem::take(&mut car.ornament_lods);
    let piece_skins = std::mem::take(&mut car.piece_skins);
    let ornament_shadows = !ornament_levels.parts.is_empty();
    // Resolve against immutable source metadata before draining/moving mesh fields.
    let admitted_lamp_sections: Vec<_> = car.parts.iter().map(|part| {
        if graphics.lamp_signals == lamp_signals::Mode::Off { None }
        else { lamp_signals::receipt_for(&car, part).expect("preflight source lamp receipt") }
    }).collect();
    for (mut part, lamp_section) in car.parts.drain(..).zip(admitted_lamp_sections) {
        if graphics.enhanced()
            && graphics.smooth_tyres
            && part.wheel.is_some()
            && matches!(
                part.material
                    .strip_prefix("car0/")
                    .unwrap_or(&part.material)
                    .trim(),
                "Tyre Wall" | "Tyre Tread"
            )
        {
            match tyre_visual::refine(&mut part.mesh) {
                Ok((before, after)) => println!(
                    "tyre_visual part={:?} triangles={before}->{after} physics=unchanged",
                    part.name
                ),
                Err(error) => eprintln!("tyre_visual skipped part={:?}: {error}", part.name),
            }
        }
        let material = material_handles
            .entry(part.material.clone())
            .or_insert_with(|| {
                let name = match part_model(&part.material) {
                    Some(_) => part.material.split_once('/').unwrap().1,
                    None => &part.material,
                }
                .trim();
                let glass = matches!(
                    name,
                    "Window Glass" | "Grills Glass" | "Head Lights Glass" | "Rear Lights Glass"
                ) || name.starts_with("interior/glass/");
                let mut material = StandardMaterial {
                    base_color_texture: bindings
                        .get(&part.material)
                        .map(|texture| texture_handles[texture].clone()),
                    base_color: if name.starts_with("collision/") {
                        let rgb = match name.strip_prefix("collision/").unwrap() {
                            "STDR" => [0.23, 0.25, 0.28],
                            "GRAS" => [0.3, 0.47, 0.17],
                            "LGDR" => [0.63, 0.49, 0.32],
                            "MPDR" => [0.48, 0.51, 0.56],
                            "RMBL" => [0.82, 0.25, 0.23],
                            "ROCK" => [0.55, 0.47, 0.39],
                            "MUD" => [0.27, 0.18, 0.12],
                            "CONC" => [0.67, 0.68, 0.68],
                            _ => [1., 0., 1.],
                        };
                        Color::srgb(rgb[0], rgb[1], rgb[2])
                    } else if track && name == "batchmaterial" {
                        Color::srgb(0.28, 0.32, 0.38)
                    } else {
                        Color::WHITE
                    },
                    perceptual_roughness: if name == "Car Body Paint" { 0.32 } else { 0.7 },
                    metallic: if matches!(name, "Wheel" | "Bare Metal" | "Shiny Metal" | "Discs") {
                        0.6
                    } else {
                        0.0
                    },
                    alpha_mode: if name.starts_with("objects/")
                        || name.starts_with("trees/")
                        || name.starts_with("interior/alpha/")
                    {
                        AlphaMode::Mask(0.5)
                    } else if name.starts_with(route_cloth_cache::MATERIAL_PREFIX) {
                        // The source cloth draw passes alpha values greater than 25.
                        AlphaMode::Mask((25.0_f32 / 255.0).next_up())
                    } else if glass {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    unlit: name.starts_with("collision/"),
                    double_sided: glass || name.starts_with("collision/") || name.starts_with("trees/"),
                    cull_mode: if glass || name.starts_with("collision/") || name.starts_with("trees/") {
                        None
                    } else {
                        Some(Face::Back)
                    },
                    ..default()
                };
                if name == "Car Body Paint" && (!track || part_model(&part.material) == Some(0)) {
                    material.occlusion_texture = body_occlusion_handles.get(&0).cloned();
                    #[cfg(feature = "paint-specular")]
                    body_specular::apply(&mut material, body_specular_handles.get(&0));
                }
                if decal_materials.contains(&part.material) {
                    track_decals::configure(&mut material);
                }
                if graphics.double_fence_wire && name == object_materials::COVERAGE_TARGET {
                    let original = material.base_color_texture.as_ref().expect("fence diffuse required");
                    let mut image = images.get(original).expect("loaded fence image").clone();
                    object_materials::double_wire(&mut image).expect("audited fence atlas");
                    material.base_color_texture = Some(images.add(image));
                }
                object_materials::configure(name, &object_glass_materials, &mut material);
                object_materials::configure_sidedness(name, &object_two_sided_materials, &mut material);
                object_materials::configure_coverage(graphics.object_coverage, name, &mut material);
                if let Some(emissive) = object_emissive_materials.get(name) {
                    match texture_handles.get(&emissive.texture) {
                        Some(texture) => {
                            object_materials::configure_emissive(emissive, texture.clone(), emissive_unit, emissive_time, &mut material);
                            emissive_drawn += 1;
                        }
                        None => {
                            emissive_missing.insert(emissive.texture.clone());
                        }
                    }
                }
                source_trees::configure_material(name, &mut material);
                if graphics.enhanced()
                    && graphics.layered_car
                    && (!track || part.material.starts_with("car0/"))
                {
                    car_materials::apply(name, &mut material);
                    if name == "Car Body Paint" {
                        material.clearcoat = graphics.paint_clearcoat;
                        material.clearcoat_perceptual_roughness = graphics.paint_coat_roughness;
                    }
                    if name == "Window Glass" {
                        material.perceptual_roughness = graphics.window_roughness;
                        material.reflectance = graphics.window_reflectance;
                    }
                }
                bind_tread_normal(track, &part.material, &tread_normals, &mut material);
                materials.add(material)
            })
            .clone();
        let source_material = if object_two_sided_materials.contains(&part.material) {
            assert!(decals.is_empty(), "source raw coverage has not admitted clustered decals");
            Some(source_handles.entry(material.id()).or_insert_with(|| {
                let base = materials.get(&material).expect("loaded source object base");
                source_materials.add(foundation_backing::source_material(base).unwrap_or_else(|error| panic!("source object material {:?}: {error}", part.material)))
            }).clone())
        } else { None };
        if source_material.is_some() { source_coverage_parts += 1; }
        let model = part_model(&part.material);
        let interior = part.material.starts_with("car0/interior/");
        // Deforming body parts own their mesh per car (any car of the model).
        let deformable = driving.as_ref().is_some_and(|d| {
            d.runtime.deformation_enabled
                || d.opponents
                    .as_ref()
                    .is_some_and(|o| o.multi.cars.iter().any(|c| c.deformation_enabled))
        }) && model.is_some()
            && part.wheel.is_none()
            && part.material.split_once('/').map(|x| x.1) != Some("Aerials")
            && !interior;
        // The player's model is drawn on the player; other models only on
        // the opponents that drive them.
        let player_part = model.is_none_or(|m| m == 0);
        let original = deformable.then(|| part.mesh.clone());
        let facing = source_trees::FacingSource::from_mesh(&part.name, &part.mesh);
        let mut initial_bounds = part
            .mesh
            .compute_aabb()
            .expect("validated source mesh bounds");
        if let Some(source) = &facing {
            initial_bounds.half_extents += source.radius();
        }
        let shared = if deformable {
            None
        } else if let Some(key) = dynamic_props::piece_draw(&part.name) {
            piece_parts += 1;
            let indices = {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                if let Some(indices) = part.mesh.indices() {
                    indices.iter().for_each(|i| i.hash(&mut hasher));
                }
                hasher.finish()
            };
            let key = (key.to_owned(), part.material.clone(), indices);
            // The source fixes the vertices; shared only with equal indices.
            let same = |a: &Mesh| match (a.indices(), part.mesh.indices()) {
                (Some(x), Some(y)) => x.iter().eq(y.iter()),
                (x, y) => x.is_none() && y.is_none(),
            };
            let candidates = piece_meshes.entry(key).or_default();
            match candidates.iter().find(|h| meshes.get(*h).is_some_and(same)) {
                Some(handle) => Some(handle.clone()),
                None => {
                    let handle = meshes.add(part.mesh);
                    candidates.push(handle.clone());
                    Some(handle)
                }
            }
        } else {
            Some(meshes.add(part.mesh))
        };
        let ornament = ornament_levels.parts.get(&part.name);
        for (index, matrix) in part.matrices.into_iter().enumerate() {
            let mesh = shared
                .clone()
                .unwrap_or_else(|| meshes.add(original.as_ref().unwrap().clone()));
            let mesh = if facing.is_some() {
                let own = meshes.get(&mesh).expect("source foliage mesh").clone();
                meshes.add(own)
            } else {
                mesh
            };
            let moving = driving.is_some() && model.is_some();
            let transform = if moving {
                let runtime = &driving.as_ref().unwrap().runtime;
                let motion = part
                    .wheel
                    .map_or(Mat4::IDENTITY, |i| wheel_motion(runtime.wheels()[i]));
                Mat4::from_cols_array(&runtime.pose()) * motion * matrix
            } else {
                matrix
            };
            let player_deforms = driving
                .as_ref()
                .is_some_and(|d| d.runtime.deformation_enabled);
            let mut entity = if player_part {
                Some(commands.spawn((
                    Name::new(part.name.clone()),
                    Mesh3d(mesh.clone()),
                    Transform::from_matrix(transform),
                    initial_bounds,
                )))
            } else {
                None
            };
            if let Some(entity) = &mut entity
                && let Some(skin) = piece_skins.get(&part.name)
            {
                let id = entity.id();
                dynamic_props::attach_skin(&mut entity.commands(), id, skin);
            }
            if let Some(entity) = &mut entity {
                dynamic_props::tag(entity, &part.name, &Transform::from_matrix(transform));
            }
            if let Some(entity) = &mut entity {
                if let Some(source_material) = &source_material {
                    entity.insert(MeshMaterial3d(source_material.clone()));
                } else {
                    entity.insert(MeshMaterial3d(material.clone()));
                }
            }
            if let Some(source) = &facing
                && let Some(entity) = &mut entity
            {
                // The drawn quads reach `radius` past the collapsed centres in
                // the mesh asset; Bevy would recompute the bounds from those
                // centres on every `Mesh3d` change (spawn, ornament fades)
                // and cull a tree whose centre leaves the frustum.
                entity.insert((source.placed(matrix), bevy::camera::visibility::NoAutoAabb));
            }
            // Cached cloth draws contribute to colour, outside the static caster list.
            if (part.material.starts_with(route_cloth_cache::MATERIAL_PREFIX)
                || decal_materials.contains(&part.material)
                || !source_trees::casts_sun_shadow(&part.name))
                && let Some(entity) = &mut entity
            {
                entity.insert(bevy::light::NotShadowCaster);
            }
            if track && let Some(entity) = &mut entity {
                entity.insert(track_surface::SourcePart(part.material.clone()));
                if object_opaque_csm_materials.contains(&part.material) {
                    entity.insert(bevy::mesh::MeshTag(object_materials::OPAQUE_CSM_TAG));
                }
            }
            #[cfg(feature = "dlaa")]
            if native_glazing
                && native_glazing::is_window(&part.material)
                && let Some(entity) = &mut entity
            {
                entity.insert(native_glazing::Pane);
            }
            if graphics.lamp_signals != lamp_signals::Mode::Off
                && let Some(entity) = &mut entity
                && let Some(section) = lamp_section.clone()
            {
                entity.insert(lamp_signals::runtime::Receiver::from_receipt(0,&section).expect("preflight source lamp member"));
                lamp_signals::audit::spawned(entity,0,&section);
            }
            if let Some((level, instances)) = ornament
                && let Some(entity) = &mut entity
            {
                let instance = instances[index];
                entity.insert((
                    ornament_lod::OrnamentLevel { instance, level: *level },
                    Visibility::Hidden,
                ));
                if *level == ornament_levels.shadow_level(instance) {
                    entity.insert(bevy::camera::visibility::RenderLayers::layer(0));
                } else {
                    entity.insert(bevy::light::NotShadowCaster);
                }
            }
            if moving && let Some(entity) = &mut entity {
                entity.insert((
                    MovingPart {
                        rest: matrix,
                        wheel: part.wheel,
                        lost_with_wheel: lost_with_wheel(&part.joint),
                    },
                    damage_parts::Joint::new(&part.joint),
                ));
                if interior {
                    entity.insert((
                        cockpit::InteriorPart,
                        Visibility::Hidden,
                        bevy::camera::visibility::RenderLayers::layer(cockpit::LAYER),
                    ));
                    if part.material.starts_with("car0/interior/mirror/") {
                        entity.insert(cockpit::MirrorGlass);
                    }
                }
                if part.material == "car0/Tyre Wall"
                    && let Some(wheel) = part.wheel
                {
                    entity.insert(sidewall_filter::Sidewall { car: 0, wheel });
                }
                if let Some(source) = original.as_ref().filter(|_| player_deforms) {
                    let model = model_offset(&driving.as_ref().unwrap().runtime);
                    entity.insert(DeformingPart {
                        source: source.clone(),
                        raw_bind: model.inverse() * matrix,
                        dents: Default::default(),
                    });
                }
            }
            if moving
                && !interior
                && let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref())
            {
                for car in 1..opponents.multi.cars.len() {
                    if model != Some(field.car_model[car]) {
                        continue;
                    }
                    let runtime = &opponents.multi.cars[car];
                    let motion = part
                        .wheel
                        .map_or(Mat4::IDENTITY, |i| wheel_motion(runtime.wheels()[i]));
                    // Deforming body parts own their mesh per car; others share it.
                    let own = original.as_ref().filter(|_| runtime.deformation_enabled);
                    let opponent_mesh = own.map_or_else(|| mesh.clone(), |m| meshes.add(m.clone()));
                    // Swap in this car's livery texture where the package has it.
                    let opponent_material = bindings
                        .get(&part.material)
                        .and_then(|texture| {
                            let dds = liveries.get(car - 1)?.get(texture)?;
                            Some((texture, dds))
                        })
                        .map_or_else(
                            || material.clone(),
                            |(texture, dds)| {
                                let image = livery_images
                                    .entry((car, texture.clone()))
                                    .or_insert_with(|| {
                                        images.add(
                                            texture_upload::image(
                                                dds,
                                                graphics.sampler(false),
                                                RenderAssetUsages::MAIN_WORLD
                                                    | RenderAssetUsages::RENDER_WORLD,
                                            )
                                            .expect("validated livery DDS image"),
                                        )
                                    })
                                    .clone();
                                livery_materials
                                    .entry((car, part.material.clone()))
                                    .or_insert_with(|| {
                                        let mut m = materials
                                            .get(&material)
                                            .expect("part material")
                                            .clone();
                                        m.base_color_texture = Some(image);
                                        materials.add(m)
                                    })
                                    .clone()
                            },
                        );
                    let opponent_material = if (graphics.source_body_occlusion || graphics.source_body_specular)
                        && part.material.rsplit('/').next() == Some("Car Body Paint")
                    {
                        occluded_liveries.entry((car, part.material.clone())).or_insert_with(|| {
                            let mut own = materials.get(&opponent_material).expect("opponent material").clone();
                            own.occlusion_texture = body_occlusion_handles.get(&car).cloned();
                            #[cfg(feature = "paint-specular")]
                            body_specular::apply(&mut own, body_specular_handles.get(&car));
                            materials.add(own)
                        }).clone()
                    } else { opponent_material };
                    let mut opponent = commands.spawn((
                        Name::new(format!("opponent{car} {}", part.name)),
                        Mesh3d(opponent_mesh),
                        MeshMaterial3d(opponent_material),
                        Transform::from_matrix(
                            Mat4::from_cols_array(&runtime.pose()) * motion * matrix,
                        ),
                        initial_bounds,
                        OpponentPart {
                            car,
                            rest: matrix,
                            wheel: part.wheel,
                            lost_with_wheel: lost_with_wheel(&part.joint),
                        },
                        damage_parts::Joint::new(&part.joint),
                    ));
                    #[cfg(feature = "dlaa")]
                    if native_glazing && native_glazing::is_window(&part.material) {
                        opponent.insert(native_glazing::Pane);
                    }
                    if let Some(receipt)=lamp_section.as_ref() {
                        opponent.insert(lamp_signals::runtime::Receiver::from_receipt(car,receipt).expect("preflight source lamp member"));
                        lamp_signals::audit::spawned(&mut opponent,car,receipt);
                    }
                    if part.material == "car0/Tyre Wall"
                        && let Some(wheel) = part.wheel
                    {
                        opponent.insert(sidewall_filter::Sidewall { car, wheel });
                    }
                    if let Some(source) = own {
                        let model = model_offset(runtime);
                        opponent.insert(OpponentDeforming(DeformingPart {
                            source: source.clone(),
                            raw_bind: model.inverse() * matrix,
                            dents: Default::default(),
                        }));
                    }
                }
            }
        }
    }
    println!("source_object_coverage prepared_parts={source_coverage_parts} materials={} family=object_simple_mesh backend=actual_samples scope=prepared_materials_not_queued_draws", source_handles.len());
    if piece_parts > 0 {
        println!(
            "piece_meshes parts={piece_parts} draws={} meshes={}",
            piece_meshes.len(),
            piece_meshes.values().map(Vec::len).sum::<usize>()
        );
    }
    // Opponents cast their shadow with their model's coarsest level and draw
    // its low-detail levels as the original selects them; car_batch poses the
    // shadow body, merges the levels and shows one per car (docs/CAR_LOD.md).
    let low_lods = std::mem::take(&mut car.low_lods);
    let mut shadow_bodies_spawned = false;
    if car_batch::enabled()
        && let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref())
    {
        let shadow_material = materials.add(StandardMaterial::default());
        for (m, low) in low_lods.into_iter().enumerate() {
            let cars: Vec<usize> = (1..opponents.multi.cars.len())
                .filter(|&k| field.car_model[k] == m)
                .collect();
            if let Some(shadow) = low.shadow.filter(|_| !cars.is_empty()) {
                let mesh = meshes.add(shadow);
                for &k in &cars {
                    commands.spawn((
                        Name::new(format!("opponent{k} shadow body")),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(shadow_material.clone()),
                        Transform::from_matrix(Mat4::from_cols_array(&opponents.multi.cars[k].pose())),
                        car_batch::shadow_layer(),
                        car_batch::ShadowBody { car: k },
                    ));
                    shadow_bodies_spawned = true;
                }
            }
            if car_lod::setting().is_none() || cars.is_empty() {
                continue;
            }
            for (level, part) in low.parts {
                let lamp_receipt=if graphics.lamp_signals==lamp_signals::Mode::Off {None} else {lamp_signals::low_receipt(low.lamp_association.as_ref(),&part).expect("preflight low source lamp receipt")};
                let bounds = part.mesh.compute_aabb().unwrap_or_default();
                // Body parts deform with the car's field, as its LOD0 parts.
                let deformable = part.wheel.is_none()
                    && part.material.split_once('/').map(|x| x.1) != Some("Aerials");
                let shared = meshes.add(part.mesh.clone());
                let matrix = part.matrices[0];
                for &k in &cars {
                    let runtime = &opponents.multi.cars[k];
                    let motion = part
                        .wheel
                        .map_or(Mat4::IDENTITY, |i| wheel_motion(runtime.wheels()[i]));
                    // The material the car's LOD0 part of this name wears.
                    let key = (k, part.material.clone());
                    let Some(material) = occluded_liveries
                        .get(&key)
                        .or_else(|| livery_materials.get(&key))
                        .or_else(|| material_handles.get(&part.material))
                        .cloned()
                    else {
                        continue;
                    };
                    let own = deformable && runtime.deformation_enabled;
                    let mesh = if own { meshes.add(part.mesh.clone()) } else { shared.clone() };
                    let mut entity = commands.spawn((
                        Name::new(format!("opponent{k} LOD{level} {}", part.name)),
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        Transform::from_matrix(
                            Mat4::from_cols_array(&runtime.pose()) * motion * matrix,
                        ),
                        bounds,
                        OpponentPart {
                            car: k,
                            rest: matrix,
                            wheel: part.wheel,
                            lost_with_wheel: lost_with_wheel(&part.joint),
                        },
                        car_batch::LodPart { level },
                        car_batch::hidden_layer(),
                        bevy::light::NotShadowCaster,
                    ));
                    #[cfg(feature = "dlaa")]
                    if native_glazing && native_glazing::is_window(&part.material) {
                        entity.insert(native_glazing::Pane);
                    }
                    if let Some(receipt)=lamp_receipt.as_ref() {
                        entity.insert(lamp_signals::runtime::Receiver::from_receipt(k,receipt).expect("preflight low source lamp member"));
                        lamp_signals::audit::spawned(&mut entity,k,receipt);
                    }
                    if own {
                        entity.insert(OpponentDeforming(DeformingPart {
                            source: part.mesh.clone(),
                            raw_bind: model_offset(runtime).inverse() * matrix,
                            dents: Default::default(),
                        }));
                    }
                }
            }
        }
    }
    // The reflecting car materials' saved controls (docs/CAR_REFLECTIONS.md).
    // Opponents' livery copies keep their part's controls and take their own
    // car's paint map; a shared material takes the first car of its model's.
    let first_of_model = |key: &str| {
        part_model(key)
            .and_then(|m| field.car_model.iter().position(|&c| c == m))
            .unwrap_or(0)
    };
    let reflective = material_handles
        .iter()
        .map(|(key, handle)| (first_of_model(key), key, handle))
        .chain(livery_materials.iter().map(|((k, key), handle)| (*k, key, handle)))
        .chain(occluded_liveries.iter().map(|((k, key), handle)| (*k, key, handle)))
        .filter_map(|(k, key, handle)| {
            let controls = *car.reflections.get(key)?;
            let glass = materials
                .get(handle)
                .is_some_and(|m| matches!(m.alpha_mode, AlphaMode::Blend));
            let mask = controls.paint.and_then(|_| reflection_masks.get(&k).cloned());
            Some((handle.id(), car_reflection_overlay::Response { controls, glass, mask }))
        })
        .collect();
    commands.insert_resource(car_reflection_overlay::Reflective(reflective));
    let night_emissive: Vec<_> = object_emissive_materials
        .iter()
        .filter(|(_, e)| e.night && !emissive_missing.contains(&e.texture))
        .filter_map(|(name, e)| Some((material_handles.get(name)?.clone(), e.clone())))
        .collect();
    println!(
        "object_emissive drawn={emissive_drawn} night={} emissive_time={emissive_time} unit={emissive_unit:.1} missing={emissive_missing:?}",
        night_emissive.len()
    );
    commands.insert_resource(object_materials::NightEmissive { materials: night_emissive, unit: emissive_unit, time: emissive_time });
    if let Some(material) = material_handles.get("objects/start_lights").cloned()
        && start_light_images.iter().all(Option::is_some)
    {
        let textures: Vec<Handle<Image>> = start_light_images.into_iter().flatten().collect();
        if let Some(mut m) = materials.get_mut(&material) {
            m.emissive = LinearRgba::rgb(3., 3., 3.);
            m.emissive_exposure_weight = 0.;
            m.emissive_texture = Some(textures[0].clone());
        }
        commands.insert_resource(StartLights {
            material,
            textures,
            stage: 0,
        });
        println!(
            "start_lights enabled=true stages={} sequence_seconds={}",
            start.textures.len() - 1,
            start.seconds
        );
    }
    if !track {
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.19, 0.23),
                perceptual_roughness: 0.9,
                ..default()
            })),
            Transform::from_xyz(0.0, -0.05, 0.0),
        ));
    }
    let sun = commands
        .spawn((
            DirectionalLight {
                illuminance: graphics.sun_illuminance() * graphics.sun_level,
                color: graphics.sun_colour(),
                shadow_maps_enabled: !shadow_layout::enabled()
                    || graphics.shadow_quality.map_size().is_some(),
                ..default()
            },
            graphics.sun_transform(),
            if shadow_layout::enabled() {
                shadow_layout::config(graphics.shadow_layout_far())
            } else {
                graphics.cascades()
            },
        ))
        .id();
    commands.entity(sun).insert(source_light_trial::SourceSun);
    if ornament_shadows {
        commands.insert_resource(ornament_lod::Lods::new(ornament_levels));
    }
    // The sun also takes casters from the cockpit's layer and, with shadow
    // bodies or ornament shadow levels, theirs, which no camera draws.
    commands.entity(sun).insert(if shadow_bodies_spawned || ornament_shadows {
        car_batch::sun_layers().with(cockpit::LAYER)
    } else {
        bevy::camera::visibility::RenderLayers::from_layers(&[0, cockpit::LAYER])
    });
    if let Some(fill) = graphics.baseline_fill {
        commands.insert_resource(GlobalAmbientLight {
            color: Color::linear_rgb(fill.ambient[0], fill.ambient[1], fill.ambient[2]),
            brightness: fill.ambient_brightness,
            ..default()
        });
        // From opposite the sun, without shadows.
        let sun = graphics.sun_transform();
        commands.spawn((
            DirectionalLight {
                illuminance: fill.back_lux,
                color: Color::linear_rgb(fill.back[0], fill.back[1], fill.back[2]),
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_rotation(sun.rotation * Quat::from_rotation_x(std::f32::consts::PI)),
            source_light_trial::SourceBack,
        ));
    } else {
        commands.insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 450.0,
            ..default()
        });
    }
    let camera = commands
        .spawn((
            Camera3d::default(),
            camera_transform(&orbit),
            ViewerCamera,
            bevy::camera::visibility::RenderLayers::from_layers(&[0, cockpit::LAYER]),
        ))
        .id();
    graphics::configure(&mut commands, camera, &graphics, &mut scattering_media);
    if shadow_layout::enabled() {
        let size = graphics.shadow_quality.map_size();
        // After `configure`, which sets the enhanced profile's own size.
        commands.insert_resource(bevy::light::DirectionalLightShadowMap { size: size.unwrap_or(1024) });
        println!("shadow_layout quality={:?} map_size={} maps={} world_far={}", graphics.shadow_quality,
            size.unwrap_or(0), if size.is_some() { 3 } else { 0 }, graphics.shadow_layout_far());
    }
    if driving.is_some() {
        commands.spawn((
            DrivingHud,
            Text::new(format!(
                "{} / {}\nPreparing practice timer",
                driving.as_ref().map_or("", |d| d.runtime.car().label()),
                driving
                    .as_ref()
                    .map_or_else(String::new, |d| track_label(d.runtime.route()))
            )),
            TextFont {
                font_size: FontSize::Px(22.),
                ..default()
            },
            TextColor(Color::srgb(0.93, 0.96, 1.)),
            BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.9)),
            Node {
                position_type: PositionType::Absolute,
                top: px(18.),
                left: px(18.),
                width: px(360.),
                padding: UiRect::all(px(14.)),
                ..default()
            },
            UiTargetCamera(camera),
        ));
    }
    if let Some(mut capture) = capture {
        let mut image = Image::new_target_texture(
            graphics.width,
            graphics.height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = images.add(image);
        commands
            .entity(camera)
            .insert(RenderTarget::Image(target.clone().into()));
        capture.target = Some(target);
    }
}
/// The crowd and graphics-audit camera sweeps that hold the capture open.
type Sweeps<'w> = (Option<Res<'w, crowd_preview::Sweep>>, Option<Res<'w, graphics_audit::Sweep>>);

// Separate ECS borrows for the bounded offscreen capture system.
#[allow(clippy::too_many_arguments)]
fn capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
    driving: Option<Res<Driving>>,
    benchmark: Option<Res<graphics_benchmark::Benchmark>>,
    (probe, warmup): (Option<Res<scene_probe::Cube>>, Option<Res<pipeline_warmup::Warmup>>),
    graphics: Res<graphics::Settings>,
    (motion, (crowd_sweep, audit_sweep)): (Option<Res<motion_capture::Motion>>, Sweeps<'_>),
    motion_phase: Option<Res<skid_phase_ledger::Audit>>,
    smoke_ct: Option<Res<smoke_ct_neutral::Audit>>,
    (smoke_boundary, smoke_boundary_live): (Option<Res<smoke_boundary::Audit>>, Option<Res<smoke_boundary::LiveState>>),
    temporal: Option<Res<temporal_audit::Audit>>,
    oit_capacity: Option<Res<oit_capacity_audit::Audit>>,
    #[cfg(feature = "dlaa")] native: Option<Res<native_dlaa::State>>,
    #[cfg(feature = "dlaa")] colour: Option<Res<temporal_colour::Audit>>,
    replay: Option<Res<replay::Replay>>,
) {
    capture.frames += 1;
    if crowd_sweep.as_ref().is_some_and(|s| s.failed()) { exit.write(AppExit::error()); return; }
    if audit_sweep.as_ref().is_some_and(|s| s.failed()) { exit.write(AppExit::error()); return; }
    if smoke_boundary.as_ref().is_some_and(|audit| audit.failed())
        || smoke_boundary_live.as_ref().is_some_and(|state| state.failed()) {
        exit.write(AppExit::error()); return;
    }
    // Diagnostics replay_capture: the replay plays first.
    if replay.is_some_and(|r| r.capture_pending()) {
        return;
    }
    // Scripted drives tick in real time; allow their length plus headroom.
    let limit = driving
        .as_ref()
        .and_then(|d| d.scripted_ticks)
        .map_or(120., |t| {
            (t as f64 * f64::from(grid_tools::source_vehicle::DELTA) * 1.5 + 30.).max(120.)
        });
    let limit = if graphics.reflection_mode == 3 {
        limit.max(300.)
    } else {
        limit
    };
    let limit = graphics.capture_timeout_seconds.map_or(limit, |extra| limit.max(extra));
    let limit = audit_sweep.as_ref().map_or(limit, |s| limit + s.budget_seconds());
    if capture.frames == 1
        && (graphics.reflection_mode != 3 || probe.as_ref().is_some_and(|p| p.ready()))
    {
        println!("render_capture_budget seconds={limit} explicit_extension={:?} scope=offscreen-only", graphics.capture_timeout_seconds);
    }
    if capture.started.elapsed() > Duration::from_secs_f64(limit) {
        error!("render capture timed out");
        exit.write(AppExit::error());
        return;
    }
    #[cfg(feature = "dlaa")]
    if native.as_ref().is_some_and(|state| state.failed()) {
        exit.write(AppExit::error());
        return;
    }
    #[cfg(feature = "dlaa")]
    if native.as_ref().is_some_and(|state| !state.ready()) {
        return;
    }
    #[cfg(feature = "dlaa")]
    if colour.as_ref().is_some_and(|audit| audit.failed()) { exit.write(AppExit::error()); return; }
    #[cfg(feature = "dlaa")]
    let colour_ready = colour.as_ref().is_none_or(|audit| audit.ready());
    #[cfg(not(feature = "dlaa"))]
    let colour_ready = true;
    if smoke_ct.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error()); return;
    }
    if oit_capacity.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error()); return;
    }
    if temporal.as_ref().is_some_and(|audit| audit.failed()) {
        exit.write(AppExit::error());
        return;
    }
    if graphics.reflection_mode == 3 && probe.as_ref().is_none_or(|p| !p.ready()) {
        // Keep the normal warm-up after activation as well, so TAA/shadows do
        // not retain the pre-probe state in the comparison image.
        capture.frames = 0;
        return;
    }
    if let Some(driving) = &driving {
        if driving.failure.is_some() {
            exit.write(AppExit::error());
            return;
        }
        // A finished race freezes before the scripted tick count.
        if benchmark.is_none()
            && driving
                .scripted_ticks
                .is_some_and(|n| driving.runtime.ticks < n)
            && !driving
                .opponents
                .as_ref()
                .is_some_and(|o| o.standings.over())
        {
            return;
        }
    }
    if benchmark.as_ref().is_some_and(|b| !b.finished) {
        return;
    }
    if capture.frames >= 180 && !capture.requested && motion.as_ref().is_none_or(|m| m.finished())
        && warmup.as_ref().is_none_or(|warm| warm.ready())
        && crowd_sweep.as_ref().is_none_or(|s| s.finished())
        && audit_sweep.as_ref().is_none_or(|s| s.finished())
        && temporal.as_ref().is_none_or(|audit| audit.ready()) && colour_ready
        && oit_capacity.as_ref().is_none_or(|audit| audit.ready())
        && motion_phase.as_ref().is_none_or(|audit| audit.ready())
        && smoke_ct.as_ref().is_none_or(|audit| audit.ready())
        && smoke_boundary.as_ref().is_none_or(|audit| audit.ready())
    {
        capture.requested = true;
        let path = capture.path.clone();
        commands
            .spawn(Screenshot::image(capture.target.as_ref().unwrap().clone()))
            .observe(
                move |event: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    let result = event
                        .image
                        .clone()
                        .try_into_dynamic()
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|image| image.to_rgb8().save(&path).map_err(|e| e.to_string()));
                    match result {
                        Ok(()) => {
                            println!("saved {}", path.display());
                            println!("{}", texture_upload::summary());
                            exit.write(AppExit::Success);
                        }
                        Err(e) => {
                            error!("capture: {e}");
                            exit.write(AppExit::error());
                        }
                    }
                },
            );
    }
}
/// Default catch-up cap of the interactive app, in fixed ticks per frame.
const MAX_TICKS_PER_FRAME: u32 = 4;

/// Interactive play: at most `MAX_TICKS_PER_FRAME` fixed ticks per rendered
/// frame (owner's choice, docs/FRAME_STEPPING.md option 2). Bevy's default
/// clamp of 250 ms let one slow frame run about 15 catch-up ticks, so a tick
/// near 16 ms collapsed the frame rate (F540). Beyond the cap the game time
/// runs slower than the wall clock. The original takes one step of the frame
/// time per frame instead (A72930); the port keeps its fixed 16 ms tick.
fn cap_catch_up(app: &mut App) {
    let ticks = settings::diagnostics()
        .max_ticks_per_frame
        .unwrap_or(MAX_TICKS_PER_FRAME);
    let mut time = app.world_mut().resource_mut::<Time<Virtual>>();
    // 0: Bevy's own clamp, for comparisons.
    if ticks > 0 {
        // A whole number of fixed timesteps (the same Duration as
        // `Time::<Fixed>::from_seconds(DELTA)`).
        time.set_max_delta(
            Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)) * ticks,
        );
    }
    println!(
        "frame_catch_up max_ticks_per_frame={ticks} max_delta_ms={:.1}",
        time.max_delta().as_secs_f64() * 1000.
    );
}

#[allow(clippy::too_many_arguments)]
fn drive_tick(
    mut driving: ResMut<Driving>,
    actions: Res<input::Actions>,
    mut shifts: ResMut<input::ShiftQueue>,
    mut trial: Option<ResMut<time_trial::Trial>>,
    mut prop_script: Option<ResMut<dynamic_props::PropScript>>,
    start: Option<Res<StartSequence>>,
    // Last `drive_input` record (segment, controls, hold) for `grid-soak replay-log`.
    mut recorded: Local<Option<(u64, grid_tools::source_vehicle::Controls, bool)>>,
    // The player's inputs for Flashback (logged, or given back when ticks run again).
    mut inputs: Option<ResMut<flashback::Inputs>>,
    cine: Option<Res<cine::Cine>>,
    // Window runs: the race starts once the pipeline warm-up is done.
    mut start_hold: Option<ResMut<pipeline_warmup::StartHold>>,
    warmup: Option<Res<pipeline_warmup::Warmup>>,
) {
    let _tick_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::DriveTick);
    let _lap = frame_split::Lap::new(frame_split::lap::DRIVE_TICK);
    driving.keep_previous_poses();
    // One queued gear edge per fixed tick, dropped when the tick does not run.
    let shift = shifts.pop();
    if driving.paused
        || driving.failure.is_some()
        || driving
            .scripted_ticks
            .is_some_and(|n| driving.runtime.ticks >= n)
    {
        return;
    }
    if start_hold
        .as_mut()
        .is_some_and(|h| h.hold(driving.runtime.ticks == 0, warmup.as_ref().is_none_or(|w| w.ready())))
    {
        return;
    }
    // Diagnostics tick_delay_ms: a forced slow tick (docs/FRAME_STEPPING.md).
    if let Some(ms) = settings::diagnostics().tick_delay_ms.filter(|ms| *ms > 0.) {
        std::thread::sleep(Duration::from_secs_f64(ms / 1000.));
    }
    // During the countdown the engine keeps running and the player may rev.
    // Authored grid hold, not a recovered original race-start rule: the
    // reconstructed controls engage the clutch with the handbrake (1640 ->
    // E34), so the car stays put and releasing it at GO launches with wheelspin.
    // Race over (every car finished or out, or ended with F): frozen result.
    if trial.is_some()
        && driving
            .opponents
            .as_ref()
            .is_some_and(|o| o.standings.over())
    {
        return;
    }
    // After the player's finish the opponents race on until every car has
    // finished [V: a single-player lap race ends when all cars complete the
    // laps, docs/RACE_RULES_RESEARCH.md].
    let cooldown = trial.as_ref().is_some_and(|t| t.finished()) && driving.opponents.is_some();
    let held = trial.as_ref().is_some_and(|t| !t.driving()) && !cooldown;
    if let Some(trial) = trial.as_mut()
        && held
    {
        if trial.finished() {
            return;
        }
        trial.countdown();
    }
    let driving = &mut *driving;
    let autopilot = if !held
        && let Some(opponents) = &mut driving.opponents
        && let Some(pilot) = match &mut opponents.autopilot {
            Some(pilot) => Some(pilot),
            None if cooldown => Some(opponents.after_finish.get_or_insert_with(|| {
                let mut pilot = opponents.drivers[0].clone();
                pilot.reset();
                pilot
            })),
            None => None,
        } {
        use grid_tools::ai_driver::{Other, View};
        let car = &driving.runtime;
        let others: Vec<Other> = opponents
            .multi
            .cars
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, c)| Other::of(i as u32 + 1, c))
            .collect();
        let view = View::of(car, opponents.multi.obstruction(0));
        pilot.race = grid_tools::ai_driver::RaceView {
            place: opponents.standings.position(0).saturating_sub(1) as u32,
            cars: opponents.standings.len() as u32,
            progress: opponents.standings.laps_covered(0) as f32,
        };
        let controls = pilot.controls(
            &opponents.ai,
            &view,
            &others,
            grid_tools::source_vehicle::DELTA,
        );
        driving.runtime.set_ai_packet(pilot.reverse_request());
        Some(controls)
    } else {
        None
    };
    let mut applied = None;
    let mut controls = if let Some(controls) = autopilot {
        controls
    } else if let Some(controls) = cine.as_ref().and_then(|c| c.controls(driving.runtime.ticks + 1)) {
        controls
    } else if driving.scripted_ticks.is_some()
        && let Some(script) = prop_script.as_mut()
    {
        let broken_at = driving
            .opponents
            .as_ref()
            .map_or(driving.runtime.dynamic_props(), |o| o.multi.dynamic_props())
            .and_then(|p| p.events.first())
            .map(|e| e.tick);
        script.0.controls(
            driving.runtime.pose(),
            driving.runtime.velocity(),
            broken_at,
            driving.runtime.ticks,
        )
    } else if driving.scripted_ticks.is_some() {
        grid_tools::source_vehicle::Controls {
            handbrake: driving
                .handbrake_from
                .is_some_and(|t| driving.runtime.ticks >= t),
            ..driving.scripted
        }
    } else {
        let (controls, shift) = flashback::player(
            inputs.as_deref_mut(),
            driving.runtime.ticks + 1,
            actions.controls(),
            shift,
        );
        // The request reaches the car only with a manual gearbox; it is
        // recorded for grid-soak replay-log.
        if driving.runtime.assists.transmission
            == grid_tools::source_vehicle::assists::Transmission::Manual
        {
            applied = shift;
        }
        assists::request_shift(shift, &mut driving.runtime);
        controls
    };
    if held {
        controls = grid_tools::source_vehicle::Controls {
            throttle: controls.throttle,
            handbrake: true,
            ..Default::default()
        };
    }
    // A reset job ignores the car's input from the fade start until the
    // placement (0x606990), whoever drives it.
    controls = driving.auto_reset.controls(controls);
    // Player input record: every change, gear request and segment start.
    let now = (driving.segment, controls, held);
    if *recorded != Some(now) || applied.is_some() {
        log_line!(
            "drive_input version=1 segment={} tick={} throttle={} brake={} steering={} handbrake={} shift={} hold={}",
            driving.segment,
            driving.runtime.ticks + 1,
            controls.throttle,
            controls.brake,
            controls.steering,
            controls.handbrake,
            grid_tools::soak::shift_name(applied),
            u8::from(held)
        );
        *recorded = Some(now);
    }
    let driving = &mut *driving;
    let result = if let Some(opponents) = &mut driving.opponents {
        // One common shared-world tick: the player runtime occupies car slot 0.
        use grid_tools::ai_driver::{Other, View};
        let mut all = vec![controls];
        // Car 0 of the shared world is the player runtime, held outside it here.
        let cars: Vec<Other> = std::iter::once(&driving.runtime)
            .chain(opponents.multi.cars.iter().skip(1))
            .enumerate()
            .map(|(i, c)| Other::of(i as u32 + 1, c))
            .collect();
        // Start state while held [I]: gentle blips first, hard revving in the
        // second half of the countdown.
        let rev_state = match trial.as_ref().map(|t| t.state.phase()) {
            Some(grid_tools::time_trial::Phase::Countdown(left))
                if f64::from(*left) * f64::from(grid_tools::source_vehicle::DELTA)
                    > start.as_ref().map_or(START_SEQUENCE_SECONDS, |s| s.seconds) / 2. =>
            {
                2
            }
            _ => 3,
        };
        let ai_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::AiDrivers);
        // Race manager (catch-up, choreographer) before the AI update.
        if !held {
            use grid_tools::race::Status;
            let racing: Vec<bool> = (0..opponents.standings.len())
                .map(|i| {
                    opponents.standings.status(i) == Status::Racing
                        && opponents.multi.retirement(i).is_none()
                })
                .collect();
            opponents.pacing.tick_with_player(
                &opponents.ai.line,
                &driving.runtime,
                &mut opponents.multi,
                &mut opponents.drivers,
                &racing,
                grid_tools::source_vehicle::DELTA,
            );
            let tick = driving.runtime.ticks + 1;
            opponents.ai_messages.retain(|&(segment, t, _)| segment == driving.segment && t + 60 > tick);
            opponents
                .ai_messages
                .extend(opponents.pacing.messages.iter().map(|&m| (driving.segment, tick, m)));
            for line in &opponents.pacing.log {
                log_line!(
                    "drive_ai_event version=1 segment={} tick={} {line}",
                    driving.segment,
                    driving.runtime.ticks + 1
                );
            }
        }
        for (i, driver) in opponents.drivers.iter_mut().enumerate() {
            let car = &opponents.multi.cars[i + 1];
            all.push(if held {
                grid_tools::source_vehicle::Controls {
                    throttle: driver.grid_rev(rev_state, grid_tools::source_vehicle::DELTA),
                    handbrake: true,
                    ..Default::default()
                }
            } else {
                let others: Vec<Other> = cars
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i + 1)
                    .map(|(_, o)| *o)
                    .collect();
                let view = View::of(car, opponents.multi.obstruction(i + 1));
                // Race place for the drift test (read only in drift events).
                driver.race = grid_tools::ai_driver::RaceView {
                    place: opponents.standings.position(i + 1).saturating_sub(1) as u32,
                    cars: opponents.standings.len() as u32,
                    progress: opponents.standings.laps_covered(i + 1) as f32,
                };
                driver.controls(
                    &opponents.car_ai[i],
                    &view,
                    &others,
                    grid_tools::source_vehicle::DELTA,
                )
            });
        }
        if !held {
            for (car, driver) in opponents.multi.cars[1..].iter_mut().zip(&opponents.drivers) {
                car.set_ai_packet(driver.reverse_request());
            }
        }
        drop(ai_timer);
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        let multi_lap = frame_split::Lap::new(frame_split::lap::MULTI);
        let result = opponents.multi.tick(&all);
        drop(multi_lap);
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        if result.is_ok() {
            // The player's own records: the report follows the player's
            // contacts, not every contact in the field.
            driving.runtime.last_body_contacts = opponents.multi.body_contacts_of(0);
            // A car whose own stage failed is held and out of the race; the
            // rest of the field races on (S3, docs/RUNTIME_LIMITS_AUDIT.md).
            for &i in opponents.multi.newly_retired() {
                let Some(retirement) = opponents.multi.retirement(i) else {
                    continue;
                };
                let name = opponents.names.get(i).map_or("car", String::as_str);
                log_line!(
                    "drive_car_retired version=1 segment={} tick={} car={i} name={name:?} error={:?}",
                    driving.segment,
                    retirement.tick,
                    retirement.error.0
                );
                opponents
                    .standings
                    .retire(i, grid_tools::race::Out::Retired);
                driving.notices.push(if i == 0 {
                    format!("Your car retired: {}. R restarts", retirement.error)
                } else {
                    format!("{name} retired: {}", retirement.error)
                });
            }
        }
        opponents.throttles = all[1..]
            .iter()
            .enumerate()
            .map(|(k, c)| {
                if opponents.multi.retirement(k + 1).is_some() {
                    0.
                } else {
                    c.throttle
                }
            })
            .collect();
        result
    } else if let Some(geometry) = &mut driving.geometry {
        if driving.runtime.deformation_enabled {
            driving
                .runtime
                .tick_with_deforming_body_geometry(controls, geometry)
        } else {
            driving.runtime.tick_with_body_geometry(controls, geometry)
        }
    } else {
        driving.runtime.tick(controls)
    };
    let _race_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::RaceUpdate);
    if let Err(error) = result {
        let text = format!("tick {}: {error}; R resets", driving.runtime.ticks + 1);
        error!("driving paused: {text}");
        driving.failure = Some(text);
        driving.report("failure", controls);
    } else {
        // The reset job: the auto trigger (nearly still on the side or roof
        // for 2 s) or the pause menu's request, the fade, the placement and
        // the ghost tail. A failed placement is logged, the job ends and the
        // car drives on where it is.
        let clock = trial
            .as_ref()
            .and_then(|t| t.race_time(driving.runtime.ticks))
            .map_or(
                driving.runtime.ticks as f32 * grid_tools::source_vehicle::DELTA,
                |t| t as f32,
            );
        let player = &mut driving.runtime;
        let shared = driving.opponents.as_mut().map(|o| &mut o.multi);
        let line = driving.reset_tracker.as_ref();
        match driving.auto_reset.update(player, shared, line, clock) {
            Ok(Some(event)) => log_reset(driving.segment, driving.runtime.ticks, &event),
            Ok(None) => {}
            Err(error) => {
                driving.auto_reset.job = None;
                if let Some(o) = &mut driving.opponents {
                    o.multi.set_ghost(0, false);
                }
                log_line!(
                    "drive_reset version=2 segment={} tick={} error={:?}",
                    driving.segment,
                    driving.runtime.ticks,
                    error.0
                );
            }
        }
        // Trial bookkeeping never stops physics: a refused tick invalidates
        // the lap and the trial clock runs on.
        if !held
            && let Some(trial) = trial.as_mut()
            && trial.driving()
            && let Err(error) = trial.tick(driving.runtime.ticks, &driving.runtime.lap_events)
        {
            log_line!(
                "drive_trial_event version=1 type=refused tick={} error={:?}",
                driving.runtime.ticks,
                error.message
            );
            if !trial.invalidate(driving.runtime.ticks, &driving.runtime.lap_events)
                && let Some(lap) = &mut driving.runtime.lap
                && lap.elapsed().is_some()
            {
                lap.current_valid = false;
            }
        }
        if !held
            && let (Some(trial), Some(opponents)) = (trial.as_ref(), driving.opponents.as_mut())
        {
            let positions = opponents.positions(&driving.runtime);
            let time = trial.race_time(driving.runtime.ticks).unwrap_or(0.);
            // The player finishes through the trial, an opponent with lap
            // timing on its own line crossing (0x912170).
            let external: Vec<usize> = std::iter::once(0)
                .chain((1..opponents.multi.cars.len()).filter(|&k| opponents.multi.cars[k].lap.is_some()))
                .collect();
            opponents
                .standings
                .update(&opponents.ai.line, &positions, time, &external);
            for k in 0..opponents.multi.cars.len() {
                // Car 0 of `multi` is the placeholder: the player's events.
                let events = if k == 0 { &driving.runtime.lap_events } else { &opponents.multi.cars[k].lap_events };
                for event in events {
                    use grid_world::lap_timing::Event;
                    if let Event::Finished(completed) = event
                        && k > 0
                    {
                        opponents.standings.line_crossing(k, completed.number, time);
                    }
                    if matches!(event, Event::Sector { .. } | Event::Finished(_)) {
                        opponents.split_times.record(k, time);
                    }
                }
            }
            if let grid_tools::time_trial::Phase::Finished(result) = trial.state.phase() {
                opponents.standings.finish(0, result.seconds);
            }
            // Terminal damage: the player's race is over (the original's
            // wrecked screen retires and ends the race [V]). An opponent's
            // AI stops on the spot first (retire drive 0x79C6E0) and leaves
            // through its removal request below.
            use grid_tools::race::{Out, Status};
            if driving.runtime.terminal_wheel().is_some()
                && opponents.standings.status(0) == Status::Racing
            {
                opponents.standings.retire(0, Out::Wrecked);
                let speeds = opponents.speeds(&driving.runtime);
                opponents.standings.finalize(&speeds, time, &[0]);
            }
            // The autopilot's retire drive stopped the player's car (stuck or
            // failure, removal request req+0x38): its race ends as on
            // terminal damage (AUTHORED; the original has no AI-driven
            // player car).
            if opponents.autopilot.as_ref().is_some_and(|p| p.removal_requested())
                && opponents.standings.status(0) == Status::Racing
            {
                opponents.standings.retire(0, Out::Wrecked);
                let speeds = opponents.speeds(&driving.runtime);
                opponents.standings.finalize(&speeds, time, &[0]);
                log_line!(
                    "drive_ai_event version=1 segment={} tick={} car=0 retired=removal",
                    driving.segment,
                    driving.runtime.ticks
                );
            }
            for i in 1..opponents.standings.len() {
                // Stopped by the AI's retire drive: terminal damage, stuck,
                // failure or damage (AUTHORED: the original keeps the entry
                // racing until the race is finalised).
                if opponents.drivers[i - 1].removal_requested()
                    && opponents.standings.status(i) == Status::Racing
                {
                    opponents.standings.retire(i, Out::Wrecked);
                    log_line!(
                        "drive_ai_event version=1 segment={} tick={} car={i} retired=removal",
                        driving.segment,
                        driving.runtime.ticks
                    );
                    driving
                        .notices
                        .push(format!("{} retired", opponents.names[i]));
                }
            }
            if let Some(flags) = opponents.flags.as_mut() {
                let cars: Vec<_> = std::iter::once(&driving.runtime)
                    .chain(opponents.multi.cars.iter().skip(1))
                    .map(|c| (c.pose(), c.velocity()))
                    .collect();
                let raised = flags.step(
                    grid_tools::source_vehicle::DELTA,
                    trial.race_time(driving.runtime.ticks).is_some(),
                    &opponents.ai.line,
                    &opponents.standings,
                    &cars,
                );
                for flag in raised {
                    log_line!(
                        "drive_race_flag version=1 segment={} tick={} flag={} car={} position={:.1}",
                        driving.segment,
                        driving.runtime.ticks,
                        flag.flag,
                        flag.car.map_or_else(|| "none".into(), |c| c.to_string()),
                        flag.position
                    );
                }
                let p = &cars[0].0;
                opponents.yellow_flag =
                    flags.yellow(f64::from(opponents.ai.line.arc([p[12], p[13], p[14]])));
            }
            if opponents.standings.over() {
                for line in opponents.standings.classification(&opponents.names) {
                    log_line!("drive_race_result {line}");
                }
            }
        }
        for event in &driving.runtime.lap_events {
            use grid_tools::lap_progress::Event;
            let lap = driving.runtime.lap.as_ref().unwrap().lap_number();
            let segment = driving.segment;
            let tick = driving.runtime.ticks;
            match event {
                Event::Started { when } => {
                    log_line!(
                        "drive_lap_event version=1 segment={segment} tick={tick} type=start lap={lap} when={when:.9}"
                    )
                }
                Event::Checkpoint { gate, when } => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=checkpoint lap={lap} gate={gate} when={when:.9}"
                ),
                Event::Sector { sector, seconds } => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=sector lap={lap} sector={} seconds={seconds:.9}",
                    sector + 1
                ),
                Event::Finished(result) => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=finish lap={} seconds={:.9} valid={} missed_gate={} sectors={}",
                    result.number,
                    result.seconds,
                    result.valid,
                    result
                        .missed_gate
                        .map_or_else(|| "none".into(), |g| g.to_string()),
                    result
                        .sectors
                        .iter()
                        .map(|s| s.map_or_else(|| "none".into(), |s| format!("{s:.9}")))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                Event::JumpInvalidated => {
                    log_line!(
                        "drive_lap_event version=1 segment={segment} tick={tick} type=position-jump lap={lap}"
                    )
                }
            }
        }
        // Bounded reports: every 16th tick, the player's control changes (not
        // the after-finish AI's continuous ones) and contacts while still
        // racing, and the end of a script.
        let player_out = driving
            .opponents
            .as_ref()
            .is_some_and(|o| o.multi.retirement(0).is_some());
        if (!cooldown && driving.last_controls != Some(controls))
            || driving.runtime.ticks.is_multiple_of(16)
            || (!player_out && driving.runtime.last_body_contacts > 0)
            || driving.scripted_ticks == Some(driving.runtime.ticks)
        {
            driving.report("tick", controls);
        }
        driving.last_controls = Some(controls);
    }
    if driving.failure.is_none() && driving.scripted_ticks == Some(driving.runtime.ticks) {
        log_line!(
            "drive_script_complete ticks={} pose={:?} velocity={:?}",
            driving.runtime.ticks,
            driving.runtime.pose(),
            driving.runtime.velocity()
        );
    }
}
fn drive_actions(
    mut driving: ResMut<Driving>,
    input: Res<ButtonInput<KeyCode>>,
    actions: Option<Res<input::Actions>>,
    mut exit: MessageWriter<AppExit>,
    mut trial: Option<ResMut<time_trial::Trial>>,
    replay: Option<Res<replay::Replay>>,
    front: Option<Res<front_end::FrontEnd>>,
) {
    // A replay owns the keys while it plays, the front end before the race.
    if replay.is_some_and(|r| r.owns_input()) || front.is_some_and(|f| f.open) {
        return;
    }
    if input.just_pressed(KeyCode::KeyR) {
        restart(&mut driving, trial.as_deref_mut());
    }
    // F after the player's finish: "Finish Race" ends the race now; cars
    // still racing are estimated or, below 5 mph, retired [V 0x90FCD0].
    if input.just_pressed(KeyCode::KeyF)
        && let Some(trial) = trial.as_ref()
        && trial.finished()
    {
        let driving = &mut *driving;
        if let Some(opponents) = &mut driving.opponents
            && !opponents.standings.over()
        {
            let speeds = opponents.speeds(&driving.runtime);
            let time = trial.race_time(driving.runtime.ticks).unwrap_or(0.);
            opponents.standings.finalize(&speeds, time, &[0]);
            for line in opponents.standings.classification(&opponents.names) {
                log_line!("drive_race_result {line}");
            }
        }
    }
    // Without the pause menu (no input layer) Escape still exits.
    if actions.is_none() && input.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}
/// One `drive_reset` log line per reset job event.
fn log_reset(segment: u64, tick: u64, event: &grid_tools::source_vehicle::player_reset::Event) {
    use grid_tools::source_vehicle::player_reset::Event;
    match event {
        Event::Started { auto, target } => log_line!(
            "drive_reset version=2 segment={segment} tick={tick} event=start trigger={} target={target}",
            if *auto { "auto" } else { "menu" }
        ),
        Event::Placed(r) => log_line!(
            "drive_reset version=2 segment={segment} tick={tick} event=place point={:?} heading={:?} distance={} retries={}",
            r.point,
            r.heading,
            r.distance,
            r.retries
        ),
        Event::Ended => log_line!("drive_reset version=2 segment={segment} tick={tick} event=end"),
        Event::Disqualified => {
            log_line!("drive_reset version=2 segment={segment} tick={tick} event=disqualified")
        }
    }
}
/// Restart Race / R: the whole event from its start (`StateRestartRace`):
/// every car, the shared world with its props, damage, the AI field and
/// race manager, timing and the countdown.
fn restart(driving: &mut Driving, trial: Option<&mut time_trial::Trial>) {
    driving.report("reset", driving.last_controls.unwrap_or_default());
    driving.runtime.reset();
    driving.auto_reset.reset();
    if let Some(opponents) = &mut driving.opponents {
        opponents.multi.reset();
        for driver in &mut opponents.drivers {
            driver.reset();
        }
        let positions = opponents.positions(&driving.runtime);
        opponents.standings.reset(&opponents.ai.line, &positions);
        if let Some(flags) = &mut opponents.flags {
            flags.reset();
        }
        opponents.yellow_flag = false;
        opponents.split_times.clear();
        opponents.pacing.reset(&opponents.ai.line, &positions);
        opponents.after_finish = None;
        if let Some(pilot) = &mut opponents.autopilot {
            pilot.reset();
        }
        opponents.throttles.iter_mut().for_each(|t| *t = 0.);
    }
    driving.segment += 1;
    driving.last_controls = None;
    driving.failure = None;
    driving.notices.clear();
    driving.paused = false;
    if let Some(trial) = trial {
        trial.reset();
    }
}
#[derive(Resource)]
struct DerbyEndpointReceipt;

/// Selected public state only: not a complete simulation/AI/particle RNG digest.
fn report_derby_car_endpoint(
    segment: u64,
    car: usize,
    runtime: &grid_tools::source_vehicle::Runtime,
    retirement: Option<&grid_tools::source_vehicle::multi::Retirement>,
) {
    let vehicle = &runtime.state.car.owner.vehicle;
    // Same established damage/status words as Driving::report, retained as raw bits.
    let damage_words = [0, 4, 8, 0x10, 0x14, 0x28, 0x2c, 0x30, 0x34]
        .map(|offset| vehicle[(0xcdf0 + offset) / 4]);
    let deformation = runtime.deformation_registration.as_ref()
        .map(|d| (d.bulk_calls, d.records, d.random_seed, d.owner_toggle));
    let retirement = retirement.map(|r| (r.tick, &r.error.0));
    log_line!(
        "derby_endpoint version=1 segment={segment} car={car} tick={} pose_bits={:?} velocity_bits={:?} angular_bits={:?} damage_words={damage_words:?} handling_status_word={} terminal_wheel={:?} disqualified={} damage_rng={:?} deformation={deformation:?} retirement={retirement:?} complete_rng_proof=false",
        runtime.ticks,
        runtime.pose().map(f32::to_bits),
        runtime.velocity().map(f32::to_bits),
        runtime.angular_velocity().map(f32::to_bits),
        vehicle[0xd234 / 4],
        runtime.terminal_wheel(),
        runtime.disqualified(),
        runtime.state.car.owner.damage_random_state,
    );
}

fn drive_exit_log(
    driving: Res<Driving>,
    mut exits: MessageReader<AppExit>,
    derby: Option<Res<DerbyEndpointReceipt>>,
) {
    if exits.read().next().is_some() {
        driving.report("exit", driving.last_controls.unwrap_or_default());
        if derby.is_some() {
            // Car0 is held outside MultiRuntime between ticks; its slot is a placeholder.
            let opponents = driving.opponents.as_ref();
            let count = 1 + opponents.map_or(0, |o| o.multi.cars.len().saturating_sub(1));
            log_line!("derby_endpoint_header version=1 segment={} tick={} cars={count} expected_cars=12 scope=selected-public-state complete_world_proof=false ai_rng=unavailable particle_rng=unavailable", driving.segment, driving.runtime.ticks);
            report_derby_car_endpoint(driving.segment, 0, &driving.runtime,
                opponents.and_then(|o| o.multi.retirement(0)));
            if let Some(opponents) = opponents {
                for (car, runtime) in opponents.multi.cars.iter().enumerate().skip(1) {
                    report_derby_car_endpoint(driving.segment, car, runtime,
                        opponents.multi.retirement(car));
                }
            }
        }
    }
}
/// The camera's shots of the last two ticks: a frame draws between them by
/// the same `alpha` as the cars ([`ShownPoses`]), so the camera and the car it
/// follows move together on every frame.
#[derive(Default)]
struct ShownShots {
    /// The segment, tick and fixed step of `now`.
    clock: Option<(u64, u64, u64)>,
    previous: Option<camera::Shot>,
    now: Option<camera::Shot>,
}

impl ShownShots {
    /// `clock`: the segment, the tick and the fixed steps run
    /// ([`ShownPoses::steps`]).
    fn show(&mut self, shot: camera::Shot, clock: (u64, u64, u64), view_change: bool, alpha: f32) -> camera::Shot {
        let (segment, ticks, steps) = clock;
        let lerp = |a: &camera::Shot, b: &camera::Shot, t: f32| camera::Shot {
            eye: a.eye.lerp(b.eye, t),
            rotation: a.rotation.slerp(b.rotation, t),
            fov: a.fov + (b.fov - a.fov) * t,
            near: b.near,
        };
        let cut = |a: &camera::Shot| a.eye.distance(shot.eye) > ornament_lod::CUT_METRES;
        match (self.clock, self.now) {
            (Some((s, t, _)), Some(now)) if s == segment && ticks > t && !view_change && !cut(&now) => {
                // Several ticks in one frame: the shot one tick back lies on
                // the line from the last frame's.
                let k = (ticks - t) as f32;
                self.previous = Some(lerp(&now, &shot, (k - 1.) / k));
            }
            // No fixed step since the last frame: between the same two ticks.
            (Some((s, t, n)), Some(_)) if s == segment && ticks == t && steps == n && !view_change => {}
            // A step that did not advance (pause, race over, scripted end:
            // drawn still, as the cars are), a reset or a view change.
            _ => self.previous = Some(shot),
        }
        self.clock = Some(clock);
        self.now = Some(shot);
        let previous = self.previous.unwrap_or(shot);
        if alpha >= 1. || cut(&previous) { shot } else { lerp(&previous, &shot, alpha) }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)] // Explicit Bevy resource/component ownership.
fn drive_present(
    driving: Res<Driving>,
    mut parts: Query<
        (
            &MovingPart,
            &mut Transform,
            Option<&DeformingPart>,
            &Mesh3d,
            &mut Aabb,
            Entity,
            Option<&bevy::camera::visibility::RenderLayers>,
        ),
        Without<ViewerCamera>,
    >,
    mut opponent_parts: Query<
        (
            Entity,
            &OpponentPart,
            &mut Transform,
            Option<&OpponentDeforming>,
            &Mesh3d,
            &mut Aabb,
            Has<car_batch::Unposed>,
            Option<&bevy::camera::visibility::RenderLayers>,
        ),
        (Without<MovingPart>, Without<ViewerCamera>),
    >,
    mut camera: Single<(&mut Transform, Option<&mut Projection>), With<ViewerCamera>>,
    mut windows: Query<&mut Window>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut presentation: ResMut<DeformationPresentation>,
    mut hud: Query<&mut Text, With<DrivingHud>>,
    sound: Option<Res<engine_sound::EngineSound>>,
    trial: Option<Res<time_trial::Trial>>,
    actions: Option<Res<input::Actions>>,
    mut look_back: Local<Option<bool>>,
    (mut free_look, mut cameras): (
        Option<ResMut<free_look::FreeLook>>,
        Option<ResMut<camera::Cameras>>,
    ),
    mut refused: Local<Option<&'static str>>,
    (mut dent_fast, mut dent_counts, mut demoted, mut shots, stream, mut dent_spread): (
        Local<Option<bool>>,
        Local<[u64; 4]>,
        Option<ResMut<car_batch::Demoted>>,
        Local<ShownShots>,
        Option<Res<mesh_stream::MeshStream>>,
        Local<DentSpread>,
    ),
    render_clock: (
        Option<Res<Time<Fixed>>>,
        Option<Res<graphics::Settings>>,
        Option<Res<pause_menu::PauseMenu>>,
        Option<Res<race_hud::Active>>,
        Option<Res<drift_event::DriftEvent>>,
        headlight_pilot::Context<'_, '_>,
        source_projector_request::Context<'_, '_>,
        Option<Res<Time<Real>>>,
        Option<ResMut<frame_pacing::Drawn>>,
    ),
) {
    let _lap = frame_split::Lap::new(frame_split::lap::DRIVE_PRESENT);
    let (fixed, graphics, menu, race_hud, drift, mut headlight_context, mut source_projector_context, real, mut drawn) = render_clock;
    headlight_pilot::begin(&mut headlight_context);
    source_projector_request::begin(&mut source_projector_context);
    // Pause menu Screen Setup (lap timer, race position, speed unit).
    let osd = menu
        .as_ref()
        .map_or_else(pause_menu::Options::default, |m| m.values);
    // `GRID_DENT_FAST=0` projects the dents of every car one by one on this
    // thread and writes every opponent part as before (comparisons).
    let fast = *dent_fast.get_or_insert_with(|| crate::dev::var("GRID_DENT_FAST").map_or(true, |v| v != "0"));
    let defer_opponent_dents = dent_spread.defer(driving.runtime.ticks);
    if driving.runtime.deformation_enabled && driving.failure.is_none() {
        let update = (|| -> Result<(), &'static str> {
            let owner = &driving.runtime.state.car.owner.vehicle;
            if presentation
                .0
                .as_ref()
                .is_some_and(|key| grid_tools::body_deformation::Field::unchanged(owner, key))
            {
                return Ok(());
            }
            let field = grid_tools::body_deformation::Field::read(owner).map_err(|e| e.0)?;
            let key = field.key();
            if presentation.0.as_ref() == Some(&key) {
                return Ok(());
            }
            // A refused field is not projected again until it changes.
            presentation.0 = Some(key);
            let start = Instant::now();
            let _lap = frame_split::Lap::new(frame_split::lap::OWN_DENTS);
            let mut sources: Vec<(&Handle<Mesh>, &DeformingPart)> = Vec::new();
            for (_, _, source, handle, ..) in &parts {
                if let Some(source) = source {
                    if meshes.get(&handle.0).is_none() || sources.iter().any(|(h, _)| *h == &handle.0) {
                        return Err("body damage mesh ownership differs");
                    }
                    sources.push((&handle.0, source));
                }
            }
            // The parts are projected on the compute pool, as the
            // opponents' are: the same bits as one by one, without holding
            // this thread for the whole car (about 4 ms in a derby contact).
            // A part keeps where its points sample the lattice (F864), so a
            // field samples only the current nodes; its projection is none
            // when its mesh already shows it.
            let drawn: &Assets<Mesh> = &meshes;
            let project = |&(handle, source): &(&Handle<Mesh>, &DeformingPart)| {
                if fast {
                    return source.dents.project(&source.source, source.raw_bind, &field, drawn.get(handle));
                }
                let mesh = body_damage::project(&source.source, source.raw_bind, &field)?;
                let moved = mesh.attribute(Mesh::ATTRIBUTE_POSITION) != source.source.attribute(Mesh::ATTRIBUTE_POSITION);
                let bounds = mesh.compute_aabb().ok_or("invalid projected body bounds")?;
                let mesh = (!drawn.get(handle).is_some_and(|m| body_damage::same_shape(m, &mesh))).then_some(mesh);
                Ok::<_, &'static str>(body_damage::Projection { mesh, bounds, moved })
            };
            let projected = if fast {
                on_compute_pool(&sources, project)
            } else {
                sources.iter().map(project).collect()
            };
            // The first refusal in part order refuses the field.
            let mut staged: Vec<(Handle<Mesh>, Option<Mesh>, Aabb)> = Vec::with_capacity(sources.len());
            let mut changed = 0;
            for ((handle, _), result) in sources.iter().zip(projected) {
                let body_damage::Projection { mesh, bounds, moved } = result?;
                changed += usize::from(moved);
                staged.push(((*handle).clone(), mesh, bounds));
            }
            let count = staged.len();
            let mut owners = Vec::with_capacity(count);
            for (_, _, _, handle, mut bounds, entity, layers) in &mut parts {
                if let Some((_, _, next)) = staged.iter().find(|(h, _, _)| h == &handle.0) {
                    *bounds = *next;
                    owners.push((handle.0.id(), entity, car_batch::hidden(layers)));
                }
            }
            // A part the change left as drawn keeps its mesh: rewriting it
            // would upload it again.
            for (handle, mesh, next) in staged {
                let Some(mesh) = mesh else {
                    continue;
                };
                let Some(&(_, entity, hidden)) = owners.iter().find(|(id, ..)| *id == handle.id()) else {
                    continue;
                };
                write_dent(&mut meshes, &handle, mesh, entity, hidden, demoted.as_deref_mut(), stream.as_deref(), next, fast);
            }
            log_line!(
                "drive_body_projection event=update tick={} meshes={count} changed_meshes={changed} policy=independent-current-minus-rest ms={:.3}",
                driving.runtime.ticks,
                start.elapsed().as_secs_f64() * 1e3
            );
            Ok(())
        })();
        // Presentation never stops physics: a refused field keeps the
        // previous mesh, as for the opponents, with one log line.
        match update {
            Ok(()) => *refused = None,
            Err(error) if *refused != Some(error) => {
                *refused = Some(error);
                log_line!(
                    "drive_body_projection event=refused tick={} error={error:?} policy=keep-previous-mesh",
                    driving.runtime.ticks
                );
            }
            Err(_) => {}
        }
    }
    let pose = driving.shown_pose(0).unwrap_or_else(|| Mat4::from_cols_array(&driving.runtime.pose()));
    headlight_pilot::present(&mut headlight_context, 0, pose);
    source_projector_request::present(&mut source_projector_context, 0, pose);
    let remainder = if graphics.is_some_and(|g| g.enhanced() && g.smooth_wheel_motion)
        && !driving.paused
        && driving.failure.is_none()
        && !driving
            .scripted_ticks
            .is_some_and(|n| driving.runtime.ticks >= n)
    {
        fixed.map_or(0., |t| t.overstep().as_secs_f32())
    } else {
        0.
    };
    let wheels = wheel_presentation::wheels(&driving.runtime, remainder).map(wheel_motion);
    for (part, mut transform, ..) in &mut parts {
        let motion = part.wheel.map_or(Mat4::IDENTITY, |i| wheels[i]);
        *transform = Transform::from_matrix(pose * motion * part.rest);
    }
    if let Some(opponents) = &driving.opponents {
        let cars: Vec<(Mat4, [Mat4; 4])> = opponents
            .multi
            .cars
            .iter()
            .enumerate()
            .map(|(k, car)| {
                (
                    driving.shown_pose(k).unwrap_or_else(|| Mat4::from_cols_array(&car.pose())),
                    wheel_presentation::wheels(car, remainder).map(wheel_motion),
                )
            })
            .collect();
        for (slot, (pose, _)) in cars.iter().enumerate().skip(1) {
            headlight_pilot::present(&mut headlight_context, slot, *pose);
            source_projector_request::present(&mut source_projector_context, slot, *pose);
        }
        // Opponent body dents: re-project a car's parts when its field
        // changes. The parts are projected on the compute pool (the same
        // bits as one by one), and a projection equal to the mesh a part
        // has is not written: that would re-upload the mesh and rebuild its
        // car batch for nothing. A batched part's mesh is written for the
        // main world only (car_batch::Demoted).
        let opponent_keys = &mut presentation.1;
        opponent_keys.resize(opponents.multi.cars.len(), None);
        let mut dirty = Vec::new();
        let mut deferred = false;
        for (car, runtime) in opponents.multi.cars.iter().enumerate().skip(1) {
            if !runtime.deformation_enabled {
                continue;
            }
            let owner = &runtime.state.car.owner.vehicle;
            if opponent_keys[car]
                .as_ref()
                .is_some_and(|key| grid_tools::body_deformation::Field::unchanged(owner, key))
            {
                continue;
            }
            // Its key stays: the next frame finds the change again and shows it.
            if defer_opponent_dents {
                deferred = true;
                continue;
            }
            if let Ok(field) = grid_tools::body_deformation::Field::read(owner)
                && opponent_keys[car].as_ref() != Some(&field.key())
            {
                opponent_keys[car] = Some(field.key());
                dirty.push((car, field));
            }
        }
        dent_spread.deferred = deferred;
        let mut jobs = Vec::new();
        for (entity, part, mut transform, deforming, _, _, unposed, _) in &mut opponent_parts {
            let (pose, wheels) = &cars[part.car];
            let motion = part.wheel.map_or(Mat4::IDENTITY, |i| wheels[i]);
            // A part car_batch does not draw on its own keeps no pose.
            if !unposed {
                *transform = Transform::from_matrix(*pose * motion * part.rest);
            }
            if deforming.is_some()
                && let Some(field) = dirty.iter().position(|(car, _)| *car == part.car)
            {
                jobs.push((entity, field));
            }
        }
        if !jobs.is_empty() {
            let start = Instant::now();
            let _lap = frame_split::Lap::new(frame_split::lap::OPPONENT_DENTS);
            let drawn: &Assets<Mesh> = &meshes;
            let inputs: Vec<(Entity, &DeformingPart, &grid_tools::body_deformation::Field, Option<&Mesh>)> = jobs
                .iter()
                .filter_map(|&(entity, field)| match opponent_parts.get(entity) {
                    Ok((_, _, _, Some(OpponentDeforming(source)), handle, ..)) => {
                        Some((entity, source, &dirty[field].1, drawn.get(&handle.0)))
                    }
                    _ => None,
                })
                .collect();
            // Projected from each part's fixed data (F864); none when its
            // mesh already shows the projection.
            let results: Vec<(Entity, Option<(Option<Mesh>, Aabb)>)> = if fast {
                on_compute_pool(&inputs, |&(entity, source, field, drawn)| {
                    let projected = source.dents.project(&source.source, source.raw_bind, field, drawn);
                    (entity, projected.ok().map(|p| (p.mesh, p.bounds)))
                })
            } else {
                inputs
                    .iter()
                    .map(|&(entity, source, field, _)| {
                        let (entity, projected) = project_dent(&(entity, source, field));
                        (entity, projected.map(|(mesh, bounds)| (Some(mesh), bounds)))
                    })
                    .collect()
            };
            dent_counts[1] += inputs.len() as u64;
            drop(inputs);
            for (entity, projected) in results {
                let Some((Some(mesh), next)) = projected else { continue };
                let Ok((_, _, _, _, handle, mut bounds, _, layers)) = opponent_parts.get_mut(entity) else {
                    continue;
                };
                if meshes.contains(&handle.0) {
                    dent_counts[2] += 1;
                    *bounds = next;
                    let hidden = car_batch::hidden(layers);
                    let handle = handle.0.clone();
                    write_dent(&mut meshes, &handle, mesh, entity, hidden, demoted.as_deref_mut(), stream.as_deref(), next, fast);
                }
            }
            dent_counts[0] += start.elapsed().as_micros() as u64;
            dent_counts[3] += 1;
            if dent_counts[3].is_power_of_two() || dent_counts[3].is_multiple_of(500) {
                log_line!(
                    "opponent_dents version=1 updates={} parts_projected={} meshes_written={} total_ms={:.1} fast={fast}",
                    dent_counts[3],
                    dent_counts[1],
                    dent_counts[2],
                    dent_counts[0] as f64 / 1e3
                );
            }
        }
    }
    // Change View (C, pad LB) cycles the car's views; Look Back (End, pad Y)
    // holds the view's reverse camera; diagnostics look_back forces it.
    let back = actions.as_ref().is_some_and(|a| a.down(input::Action::LookBack))
        || *look_back.get_or_insert_with(|| crate::settings::diagnostics().look_back);
    let mut fallback = None;
    let cameras = match cameras.as_deref_mut() {
        Some(c) => c,
        None => fallback.insert(camera::Cameras::new(camera::Views::fallback(), "", None)),
    };
    // [I] The cameras restart their history at a reset placement, as at a
    // new segment: the car moved in the dark of the fade (row 43).
    let continuity = driving.segment << 32 | u64::from(driving.auto_reset.placements);
    let sample = camera::Sample::of(&driving.runtime, continuity);
    if actions.as_ref().is_some_and(|a| a.pressed(input::Action::ChangeView)) {
        // The blend's lift clears the car's collision box (0x7F9CA0).
        let car = driving
            .geometry
            .as_ref()
            .and_then(|g| g.car_box(&driving.runtime.state.world.groups.bodies[0]).ok());
        if let Some(t) = cameras.change_view(&sample, car.as_ref()) {
            log_line!(
                "drive_camera event=change view={} from={} duration={} lift={} tick={}",
                cameras.views.0[t.to].ident,
                cameras.views.0[t.from].ident,
                t.duration,
                t.lift,
                driving.runtime.ticks
            );
        }
    }
    // Look Left/Right/Up/Down (Delete/PageDown, pad right stick) turn the
    // view as in the original (0x8348F0, docs/CAMERA_VIEWS.md "Look input").
    let look = actions.as_ref().map_or_else(camera::Look::default, |a| camera::Look {
        x: a.value(input::Action::LookLeft) - a.value(input::Action::LookRight),
        y: a.value(input::Action::LookUp) - a.value(input::Action::LookDown),
    });
    // Right mouse button orbits a chase view (AUTHORED free look).
    let side = if back { -1. } else { 1. };
    let shot = cameras.frame(&sample, back, look, |o| free_look::offset(free_look.as_deref(), o, side));
    let view_change = actions.as_ref().is_some_and(|a| a.pressed(input::Action::ChangeView));
    let clock = (driving.segment, driving.runtime.ticks, driving.shown.steps);
    let shot = shots.show(shot, clock, view_change, driving.shown.alpha);
    frame_pacing::drawn(
        drawn.as_deref_mut(),
        frame_pacing::Frame {
            frame_ms: real.as_ref().map_or(0., |r| r.delta_secs_f64() * 1e3),
            ticks: driving.runtime.ticks,
            alpha: driving.shown.alpha,
            view: cameras.ident(),
            car: driving.shown_pose(0),
            eye: shot.eye,
            rotation: shot.rotation,
        },
    );
    // The same gesture turns the driver's view in the head-cam (AUTHORED,
    // owner request: backlog row 101), up to 90 degrees either way.
    let inside = cameras.own_car() == camera::OwnCar::Interior;
    if inside && let Some(l) = free_look.as_mut().filter(|l| l.yaw.abs() > free_look::HEAD_YAW) {
        free_look::hold_head(l);
    }
    let rotation = match inside {
        true => free_look::turn_head(free_look.as_deref(), sample.pose.y_axis.truncate().normalize(), shot.rotation),
        false => shot.rotation,
    };
    let (transform, projection) = &mut *camera;
    **transform = Transform::from_translation(shot.eye).with_rotation(rotation);
    if let Some(Projection::Perspective(p)) = projection.as_deref_mut() {
        p.fov = shot.fov;
        p.near = shot.near.unwrap_or(PerspectiveProjection::default().near);
    }
    let v = driving.runtime.velocity();
    let speed = Vec3::new(v[0], v[1], v[2]).length() * 3.6;
    let gear = driving.runtime.state.car.owner.vehicle[0x196c / 4];
    let gear = match gear {
        0 => "N".into(),
        9 => "R".into(),
        n => n.to_string(),
    };
    let handbrake = if driving.last_controls.is_some_and(|c| c.handbrake) {
        " | HB"
    } else {
        ""
    };
    let mut geometry = if driving.geometry.is_some() {
        format!(" | BODY {}", driving.runtime.last_body_contacts)
    } else {
        String::new()
    };
    if driving.runtime.body_events.is_some() {
        geometry.push_str(" | EVENTS");
    }
    if driving.runtime.deformation_enabled {
        geometry.push_str(" | DAMAGE");
    }
    let terminal = terminal_damage_message(&driving.runtime);

    let lap = driving
        .runtime
        .lap
        .as_ref()
        .map_or_else(String::new, |lap| {
            let time = lap.elapsed().map_or_else(
                || "Cross start line".into(),
                |s| {
                    format!(
                        "LAP {} {} | SECTOR {}/{}{}",
                        lap.lap_number(),
                        lap_time(s),
                        lap.passed_gates(),
                        driving.runtime.lap_required_gate_count(),
                        if lap.current_valid { "" } else { " INVALID" }
                    )
                },
            );
            format!(
                " | {time}{}",
                lap.best_lap
                    .map_or_else(String::new, |s| format!(" | BEST {}", lap_time(s)))
            )
        });
    let progress = driving
        .runtime
        .lap
        .as_ref()
        .map_or_else(String::new, |lap| {
            let current = lap.elapsed().map_or_else(
                || "Cross the start line".into(),
                |s| {
                    format!(
                        "Lap {}   {}\nSector {}/{}{}",
                        lap.lap_number(),
                        lap_time(s),
                        lap.passed_gates(),
                        driving.runtime.lap_required_gate_count(),
                        if lap.current_valid {
                            ""
                        } else {
                            " - invalid lap"
                        }
                    )
                },
            );
            let last = lap.last_lap.as_ref().map_or_else(
                || "Last  --".into(),
                |s| {
                    format!(
                        "Last  {}{}",
                        lap_time(s.seconds),
                        if s.valid { "" } else { " (invalid)" }
                    )
                },
            );
            let best = lap
                .best_lap
                .map_or_else(|| "Best  --".into(), |s| format!("Best  {}", lap_time(s)));
            format!("{current}\n{last}\n{best}")
        });
    let status = if let Some(failure) = &driving.failure {
        format!("Simulation paused: {failure}")
    } else if driving.paused {
        String::new()
    } else {
        terminal
            .as_deref()
            .unwrap_or(
                "Space: handbrake | C: view | End: look back | RMB: look around | Esc/P: pause | R: restart",
            )
            .into()
    };
    // The latest retirements after a car's own tick stage failed.
    let skip = driving.notices.len().saturating_sub(3);
    let status: String = driving.notices[skip..]
        .iter()
        .map(|n| format!("{n}\n"))
        .chain(std::iter::once(status))
        .collect();
    let audio = sound.map_or("", |s| {
        if s.muted {
            "\nSound muted - M enables"
        } else {
            "\nM: mute engine sound"
        }
    });
    let heading = format!(
        "{} / {} {}",
        driving.runtime.car().label(),
        track_label(driving.runtime.route()),
        if let Some(d) = &drift {
            match d.format {
                grid_tools::virtual_race::Format::DriftGrandPrix => "drift gp",
                _ => "drift battle",
            }
        } else if trial.as_ref().is_some_and(|t| t.race) {
            "race"
        } else if trial.is_some() {
            "time trial"
        } else {
            "practice"
        }
    );
    // Race position or classification above the event HUD.
    let race = match (&driving.opponents, &trial) {
        (Some(o), Some(t)) if t.finished() || o.standings.over() => format!(
            "RACE RESULT{}\n{}\n\n",
            if o.standings.over() {
                ""
            } else {
                " - racing on, F: finish race"
            },
            o.standings.classification(&o.names).join("\n")
        ),
        (Some(_), Some(t)) if !osd.position && t.driving() => String::new(),
        (Some(o), Some(t)) if t.driving() => {
            // Gaps as time at the player's speed (floor 10 m/s).
            let v = driving.runtime.velocity();
            let speed = f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).max(10.);
            let (ahead, behind) = o.standings.neighbour_gaps(0);
            let gap = |label: &str, sign: &str, d: Option<f64>| {
                d.map_or_else(String::new, |d| {
                    format!("\n{label} {sign}{:.1} s", d / speed)
                })
            };
            format!(
                "Position {}/{}{}{}{}\n",
                o.standings.position(0),
                o.standings.len(),
                gap("Ahead ", "-", ahead),
                gap("Behind", "+", behind),
                if o.yellow_flag {
                    "\nYellow flag"
                } else if o.standings.leader_flag().is_some() {
                    "\nChequered flag"
                } else {
                    ""
                }
            )
        }
        (Some(o), Some(_)) => format!("Grid {}/{}\n", o.standings.position(0), o.standings.len()),
        _ => String::new(),
    };
    let progress = trial.as_ref().map_or_else(
        || progress.clone(),
        |t| {
            if t.finished() || !t.driving() {
                format!("{race}{}", t.hud())
            } else if !osd.lap_timer {
                race
            } else {
                format!("{race}{}\n\n{progress}", t.hud())
            }
        },
    );
    let progress = if osd.lap_timer || trial.is_some() {
        progress
    } else {
        String::new()
    };
    let (shown_speed, unit) = if osd.mph {
        (speed / 1.609_344, "mph")
    } else {
        (speed, "km/h")
    };
    // The original-layout HUD shows speed, laps and position itself.
    let text = if race_hud.is_some() {
        format!("{heading}{handbrake}\n{status}{audio}")
    } else {
        format!(
            "{heading}\n{shown_speed:.0} {unit}   Gear {gear}{handbrake}\n\n{progress}\n\n{status}{audio}"
        )
    };
    for mut value in &mut hud {
        if value.0 != text {
            value.0.clone_from(&text);
        }
    }
    let lap = trial.as_ref().map_or(lap.clone(), |t| t.title());
    for mut window in &mut windows {
        window.title = format!(
            "GRID prototype {BUILD_REVISION} | {speed:.1} km/h | gear {gear}{handbrake}{geometry}{lap} | tick {} | {}",
            driving.runtime.ticks,
            driving.failure.as_deref().unwrap_or(if driving.paused {
                "Paused"
            } else if let Some(message) = terminal.as_deref() {
                message
            } else {
                "Arrows drive; Space handbrake; Esc/P pause; R restart"
            })
        );
    }
}
fn terminal_damage_message(runtime: &grid_tools::source_vehicle::Runtime) -> Option<String> {
    runtime.terminal_wheel().map(|i| {
        let wheel = ["rear-left", "rear-right", "front-left", "front-right"]
            .get(i)
            .copied()
            .unwrap_or("unknown");
        if runtime.lost_wheel() {
            format!("Lost the {wheel} wheel; controls disabled; R resets")
        } else {
            format!("Terminal {wheel} wheel damage; controls disabled; R resets")
        }
    })
}
/// Stage of the start-light board: stages 1..n-1 come on across the race
/// countdown, the last stage (the green row) shows for 3 s from GO, otherwise
/// idle. Mapping of the shipped "n stages over t s" to the countdown is [I]:
/// Donington 1..5 then texture 7, Nürburgring and Istanbul Park 1..6 then 7.
fn start_light_stage(
    phase: Option<(&grid_tools::time_trial::Phase, f64)>,
    seconds: f64,
    stages: usize,
) -> usize {
    use grid_tools::time_trial::Phase;
    let lit = stages.saturating_sub(1).max(1);
    match phase {
        Some((Phase::Countdown(left), _)) => {
            let remaining = f64::from(*left) * f64::from(grid_tools::source_vehicle::DELTA);
            let elapsed = (seconds - remaining).max(0.);
            ((elapsed / (seconds / lit as f64)) as usize + 1).min(lit)
        }
        Some((Phase::Running, elapsed)) if elapsed < 3. => stages,
        _ => 0,
    }
}
fn update_start_lights(
    trial: Option<Res<time_trial::Trial>>,
    lights: Option<ResMut<StartLights>>,
    start: Option<Res<StartSequence>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut lights) = lights else {
        return;
    };
    let seconds = start.map_or(START_SEQUENCE_SECONDS, |s| s.seconds);
    let stage = start_light_stage(
        trial.as_ref().map(|t| (t.state.phase(), t.state.elapsed())),
        seconds,
        lights.textures.len() - 1,
    );
    if stage != lights.stage {
        lights.stage = stage;
        if let Some(mut m) = materials.get_mut(&lights.material) {
            m.emissive_texture = Some(lights.textures[stage].clone());
        }
    }
}
fn lap_time(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.) * 1000.).round() as u64;
    format!(
        "{}:{:02}.{:03}",
        milliseconds / 60000,
        milliseconds / 1000 % 60,
        milliseconds % 1000
    )
}
fn update_orbit(
    input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut orbit: ResMut<Orbit>,
    mut camera: Single<&mut Transform, With<ViewerCamera>>,
    mut exit: MessageWriter<AppExit>,
    initial: Res<InitialOrbit>,
) {
    let dt = time.delta_secs().min(0.1);
    let speed = dt
        * orbit.scale.clamp(1.0, 80.0)
        * if input.pressed(KeyCode::ShiftLeft) || input.pressed(KeyCode::ShiftRight) {
            5.0
        } else {
            1.0
        };
    let forward = *camera.forward();
    let right = *camera.right();
    if input.pressed(KeyCode::KeyW) {
        orbit.target += forward * speed;
    }
    if input.pressed(KeyCode::KeyS) {
        orbit.target -= forward * speed;
    }
    if input.pressed(KeyCode::KeyD) {
        orbit.target += right * speed;
    }
    if input.pressed(KeyCode::KeyA) {
        orbit.target -= right * speed;
    }
    if input.pressed(KeyCode::KeyE) {
        orbit.target.y += speed;
    }
    if input.pressed(KeyCode::KeyQ) {
        orbit.target.y -= speed;
    }
    if input.pressed(KeyCode::ArrowLeft) {
        orbit.yaw -= dt;
    }
    if input.pressed(KeyCode::ArrowRight) {
        orbit.yaw += dt;
    }
    if input.pressed(KeyCode::ArrowUp) {
        orbit.pitch += dt;
    }
    if input.pressed(KeyCode::ArrowDown) {
        orbit.pitch -= dt;
    }
    if input.pressed(KeyCode::PageUp) {
        orbit.distance -= dt * orbit.scale;
    }
    if input.pressed(KeyCode::PageDown) {
        orbit.distance += dt * orbit.scale;
    }
    orbit.pitch = orbit.pitch.clamp(-0.1, 1.4);
    orbit.distance = orbit.distance.clamp(orbit.scale * 0.5, orbit.scale * 8.0);
    if input.just_pressed(KeyCode::Home) {
        *orbit = initial.0.clone();
    }
    if input.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    **camera = camera_transform(&orbit);
}

/// Bevy's plugins; with the `profile` feature its log plugin also carries the
/// per-system span profile (docs/PERFORMANCE.md "Phone bisection").
/// `--headless` error handler: log each distinct system error once, then skip.
fn headless_error(error: bevy::ecs::error::BevyError, ctx: bevy::ecs::error::ErrorContext) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let text = format!("{} {error}", ctx.name());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !seen.contains(&text) {
        println!("drive_headless version=1 event=skipped_system error={:?}", text);
        seen.push(text);
    }
}

/// `--headless`: leave when the race is over (every car finished or out),
/// at a driving pause or at the scripted tick limit. A race started from the
/// menu leaves as `event_menu::leave` does, so `--career-result` is written.
fn headless_exit(
    driving: Res<Driving>,
    trial: Option<Res<time_trial::Trial>>,
    from_menu: Option<Res<event_menu::FromMenu>>,
    mut exit: MessageWriter<AppExit>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let over = match &driving.opponents {
        Some(o) => o.standings.over(),
        None => trial.as_ref().is_some_and(|t| t.finished()),
    };
    let limit = driving
        .scripted_ticks
        .is_some_and(|n| driving.runtime.ticks >= n);
    let reason = if driving.failure.is_some() {
        "pause"
    } else if over {
        "race_over"
    } else if limit {
        "tick_limit"
    } else {
        return;
    };
    *done = true;
    println!(
        "drive_headless version=1 event=exit reason={reason} tick={}",
        driving.runtime.ticks
    );
    if reason == "pause" {
        exit.write(AppExit::from_code(2));
    } else {
        event_menu::leave(&mut exit, from_menu.is_some());
    }
}

fn with_profile(plugins: bevy::app::PluginGroupBuilder) -> bevy::app::PluginGroupBuilder {
    #[cfg(feature = "dlaa")]
    let plugins = native_dlaa::plugins(plugins);
    #[cfg(feature = "profile")]
    let plugins = plugins.set(bevy::log::LogPlugin {
        custom_layer: |_| Some(Box::new(span_profile::SpanProfile)),
        ..default()
    });
    plugins
}

#[cfg(test)]
mod driving_tests {
    use super::*;

    #[test]
    fn opponent_dents_leave_tick_frames_by_at_most_one_frame() {
        let mut spread = DentSpread { enabled: Some(true), ..Default::default() };
        assert!(!spread.defer(0), "no tick ran");
        assert!(spread.defer(1), "a tick ran: wait");
        spread.deferred = true;
        assert!(!spread.defer(1), "next frame, no tick: show");
        assert!(spread.defer(2), "tick, nothing waiting: wait");
        spread.deferred = true;
        assert!(!spread.defer(3), "tick again, but a change waited a frame: show now");
        assert!(spread.defer(4), "a tick after a frame that waited for nothing: wait");
        let mut off = DentSpread { enabled: Some(false), ..Default::default() };
        assert!(!off.defer(1), "GRID_DENT_SPREAD=0");
    }

    #[test]
    fn cars_are_drawn_between_their_last_two_ticks() {
        let at = |x: f32| Mat4::from_translation(Vec3::new(x, 0., 0.));
        let x = |m: Mat4| m.w_axis.x;
        assert_eq!(x(between_poses(at(0.), at(1.), 0.)), 0.);
        assert!((x(between_poses(at(0.), at(1.), 0.25)) - 0.25).abs() < 1e-6);
        assert_eq!(x(between_poses(at(0.), at(1.), 1.)), 1.);
        // A reset or a teleport is drawn where the car now is.
        assert_eq!(x(between_poses(at(0.), at(30.), 0.5)), 30.);
        // Without the per-frame alpha (tests, tools) the last tick is drawn.
        assert_eq!(ShownPoses::default().alpha, 1.);
    }

    #[test]
    fn the_camera_is_drawn_between_the_shots_of_the_last_two_ticks() {
        let shot = |x: f32| camera::Shot { eye: Vec3::new(x, 0., 0.), rotation: Quat::IDENTITY, fov: 1., near: None };
        let mut shots = ShownShots::default();
        assert_eq!(shots.show(shot(0.), (0, 10, 10), false, 0.5).eye.x, 0.);
        // A tick: between the two shots by alpha.
        assert_eq!(shots.show(shot(1.), (0, 11, 11), false, 0.25).eye.x, 0.25);
        // A frame without a fixed step stays between the same two shots.
        assert_eq!(shots.show(shot(1.), (0, 11, 11), false, 0.75).eye.x, 0.75);
        // Two ticks in one frame: the previous shot is one tick back.
        assert_eq!(shots.show(shot(3.), (0, 13, 13), false, 0.5).eye.x, 2.5);
        // A step without a tick (pause, a stopped simulation) holds the shot,
        // and so does the next frame.
        assert_eq!(shots.show(shot(3.), (0, 13, 14), false, 0.5).eye.x, 3.);
        assert_eq!(shots.show(shot(3.), (0, 13, 14), false, 0.9).eye.x, 3.);
        // A camera moving while the car stands (the ticks run): blended.
        assert_eq!(shots.show(shot(4.), (0, 14, 15), false, 0.5).eye.x, 3.5);
        // A view change and a cut show the shot as it is.
        assert_eq!(shots.show(shot(5.), (0, 15, 16), true, 0.5).eye.x, 5.);
        assert_eq!(shots.show(shot(40.), (0, 16, 17), false, 0.5).eye.x, 40.);
        // A new segment (a restart) starts from its first shot.
        assert_eq!(shots.show(shot(41.), (1, 1, 18), false, 0.5).eye.x, 41.);
    }

    #[test]
    fn ornament_distances_read_like_sscanf() {
        assert_eq!(scan_f32("150.0.00"), Some(150.));
        assert_eq!(scan_f32(" 1500.00"), Some(1500.));
        assert_eq!(scan_f32("-10"), Some(-10.));
        assert_eq!(scan_f32("2e3x"), Some(2000.));
        assert_eq!(scan_f32("abc"), None);
        assert_eq!(scan_f32(""), None);
    }

    #[test]
    fn only_explicit_zero_can_use_the_narrow_manual_glass_branch() {
        let settings = graphics::Settings {
            preset: graphics::Preset::Enhanced,
            window_pilot: window_response::Mode::BaseMipZero,
            source_ibl: true,
            anti_aliasing: 3,
            width: 1920,
            height: 1080,
            ..default()
        };
        assert!(manual_base_mip_zero_admitted(true, true, true, &settings));
        for (manual, sort, native) in [(false, true, true), (true, false, true), (true, true, false)] {
            assert!(!manual_base_mip_zero_admitted(manual, sort, native, &settings));
        }
        for mode in [window_response::Mode::Off, window_response::Mode::Control,
            window_response::Mode::Environment, window_response::Mode::Depth,
            window_response::Mode::Combined, window_response::Mode::Fresnel,
            window_response::Mode::BaseMipControl] {
            assert!(!manual_base_mip_zero_admitted(true, true, true,
                &graphics::Settings { window_pilot: mode, ..settings }));
        }
        for unsupported in [
            graphics::Settings { source_ibl: false, ..settings },
            graphics::Settings { anti_aliasing: 1, ..settings },
            graphics::Settings { width: 3840, ..settings },
            graphics::Settings { height: 2160, ..settings },
            graphics::Settings { dlaa_reset_every_frame: true, ..settings },
        ] {
            assert!(!manual_base_mip_zero_admitted(true, true, true, &unsupported));
        }
    }

    #[test]
    fn start_light_stages_follow_the_shipped_sequence() {
        use grid_tools::time_trial::Phase;
        let ticks = |seconds: f64| (seconds / f64::from(grid_tools::source_vehicle::DELTA)) as u32;
        let at = |left: f64, seconds, stages| {
            start_light_stage(Some((&Phase::Countdown(ticks(left)), 0.)), seconds, stages)
        };
        // Donington: 6 stages over 4.0 s, lights 1..5 across the countdown.
        assert_eq!([4.0, 3.1, 2.3, 1.5, 0.7, 0.].map(|l| at(l, 4.0, 6)), [1, 2, 3, 4, 5, 5]);
        // Nürburgring and Istanbul Park: 7 stages over 5.0 s, lights 1..6.
        assert_eq!([5.0, 4.1, 3.1, 2.1, 1.1, 0.1].map(|l| at(l, 5.0, 7)), [1, 2, 3, 4, 5, 6]);
        assert_eq!(start_light_stage(Some((&Phase::Running, 1.)), 5.0, 7), 7);
        assert_eq!(start_light_stage(Some((&Phase::Running, 3.5)), 5.0, 7), 0);
        assert_eq!(start_light_stage(None, 4.0, 6), 0);
        let default = StartSequence::default();
        assert_eq!((default.textures.len(), default.seconds), (7, 4.0));
    }

    #[test]
    fn only_rims_and_tyres_leave_with_a_lost_wheel() {
        assert!(lost_with_wheel("x0_wheel_fl"));
        assert!(lost_with_wheel("x1_tyre_br"));
        assert!(!lost_with_wheel("x0_disc_fl"));
        assert!(!lost_with_wheel("x0_hub_caliper_fl"));
        assert!(!lost_with_wheel("x0_bonnet"));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn bmw_wheel_meshes_sit_on_its_source_wheel_anchors() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let bmw = CarModel::new(grid_tools::car::BMW).unwrap();
        let car = load(root, &Route::default(), (&bmw, 0), "LOD0_", false, false).unwrap();
        let runtime =
            grid_tools::source_vehicle::Runtime::load(root, &Route::default(), &bmw, "slot_00", 1)
                .unwrap();
        let mut counts = [0; 4];
        for part in &car.parts {
            if let Some(i) = part.wheel {
                counts[i] += 1;
                let pivot = (model_offset(&runtime) * part.matrices[0])
                    .w_axis
                    .truncate();
                // The BMW meshes sit about 11 mm inboard of the NED wheel
                // positions (the Lacetti's within 3 mm); height and axle agree.
                let anchor = Vec3::from_array(runtime.wheels()[i].anchor);
                let d = pivot - anchor;
                assert!(d.y.abs() < 0.003 && d.z.abs() < 0.003, "wheel {i} {d}");
                assert!(
                    pivot.x * anchor.x > 0. && d.x.abs() < 0.015,
                    "wheel {i} {d}"
                );
            }
        }
        assert!(counts.iter().all(|&n| n > 0), "{counts:?}");
        assert_eq!(livery_count(root, &bmw), 13);
        assert_eq!(livery_count(root, &CarModel::default()), 10);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn wheel_render_remainder_pause_reset_and_source_control() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
                .unwrap();
        for _ in 0..160 {
            runtime
                .tick(grid_tools::source_vehicle::Controls {
                    throttle: 1.,
                    ..Default::default()
                })
                .unwrap();
        }
        let mut fixed = Time::<Fixed>::from_seconds(0.016);
        fixed.accumulate_overstep(Duration::from_secs_f32(0.008));
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default())
            .insert_resource(fixed)
            .insert_resource(graphics::Settings {
                preset: graphics::Preset::Enhanced,
                ..default()
            })
            .init_resource::<DeformationPresentation>()
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry: None,
                paused: false,
                failure: None,
                notices: Vec::new(),
                handbrake_from: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
                scripted_ticks: None,
                scripted: Default::default(),
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
            })
            .add_systems(Update, drive_present);
        app.world_mut().spawn((ViewerCamera, Transform::default()));
        let part = app
            .world_mut()
            .spawn((
                MovingPart {
                    rest: Mat4::IDENTITY,
                    wheel: Some(0),
                    lost_with_wheel: true,
                },
                Transform::default(),
                Mesh3d::default(),
                Aabb::default(),
            ))
            .id();
        let before = app
            .world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle
            .clone();
        app.update();
        let moving = *app.world().get::<Transform>(part).unwrap();
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .state
                .car
                .owner
                .vehicle,
            before
        );
        app.world_mut().resource_mut::<Driving>().paused = true;
        app.update();
        let paused = *app.world().get::<Transform>(part).unwrap();
        assert_ne!(moving, paused);
        app.update();
        assert_eq!(*app.world().get::<Transform>(part).unwrap(), paused);
        app.world_mut().resource_mut::<Driving>().paused = false;
        app.world_mut()
            .resource_mut::<graphics::Settings>()
            .smooth_wheel_motion = false;
        app.update();
        assert_eq!(*app.world().get::<Transform>(part).unwrap(), paused);
        app.world_mut().resource_mut::<Driving>().runtime.reset();
        app.world_mut()
            .resource_mut::<graphics::Settings>()
            .smooth_wheel_motion = true;
        app.update();
        let reset = *app.world().get::<Transform>(part).unwrap();
        assert_ne!(reset, moving);
        app.update();
        assert_eq!(*app.world().get::<Transform>(part).unwrap(), reset);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_route_splits_resolve_on_every_route() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let model = CarModel::default();
        let mut routes = 0;
        let mut drawn = BTreeMap::new();
        for region in ["europe", "japan", "usa"] {
            for track in std::fs::read_dir(root.join("tracks").join(region)).unwrap() {
                let track = track.unwrap().file_name().into_string().unwrap();
                let mut track_car = None;
                for r in 0..10 {
                    let route = Route::new(&format!("tracks/{region}/{track}/route_{r}")).unwrap();
                    if !grid_formats::game_fs::is_file(root.join(route.file("routesplit.pssg"))) {
                        continue;
                    }
                    let car = track_car.get_or_insert_with(|| {
                        let file = route.track_file("tracksplit.pssg");
                        load_package(root, (&route, &model, 0), "LOD0_", true, false, &file, false)
                            .unwrap()
                    });
                    let mut car = Car {
                        parts: Vec::new(),
                        textures: car.textures.clone(),
                        bindings: car.bindings.clone(),
                        decal_materials: Default::default(),
                        object_glass_materials: Default::default(),
                        object_two_sided_materials: Default::default(),
                        object_opaque_csm_materials: Default::default(),
                        object_emissive_materials: Default::default(),
                        emissive_time: 0.,
                        center: car.center,
                        radius: car.radius,
                        track: true,
                        liveries: Vec::new(),
                        low_lods: Vec::new(),
                        ornament_lods: Default::default(),
                        reflections: Default::default(),
                        piece_skins: Default::default(),
                        lamp_associations: Vec::new(),
                    };
                    append_route_split(root, &route, &model, &mut car)
                        .unwrap_or_else(|e| panic!("{}: {e}", route.path()));
                    for part in &car.parts {
                        assert!(car.bindings.contains_key(&part.material), "{}", part.name);
                    }
                    drawn.insert(route.path().to_owned(), car.parts.len());
                    routes += 1;
                }
            }
        }
        println!("route_split routes={routes} draws={drawn:?}");
        assert_eq!(routes, 62);
        // The missing Washington main straight (docs/SKY.md section 8) and a circuit's
        // decals only (the grid boxes); the shadow proxies stay omitted.
        assert_eq!(drawn["tracks/usa/washington/route_0"], 185);
        assert_eq!(drawn["tracks/europe/donington/route_0"], 4);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn source_wheel_joints_follow_physics_without_feedback() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let car = load(
            root,
            &Route::default(),
            (&CarModel::default(), 0),
            "LOD0_",
            false,
            false,
        )
        .unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut counts = [0; 4];
        for part in &car.parts {
            if let Some(i) = part.wheel {
                counts[i] += 1;
            }
        }
        // Rim, two tyre materials and rotating brake disc per corner.
        assert_eq!(counts, [4; 4]);
        let initial = runtime.wheels().map(wheel_motion);
        let b = &runtime.state.car.owner.vehicle;
        let model_offset = Mat4::from_translation(Vec3::new(
            f32::from_bits(b[0x1630 / 4]),
            f32::from_bits(b[0x1634 / 4]) - f32::from_bits(b[0x1564 / 4]),
            f32::from_bits(b[0x1638 / 4]),
        ));
        for part in &car.parts {
            if let Some(i) = part.wheel {
                // Source NED and PSSG were authored with small distinct pivot
                // offsets. Preserve them, while detecting ordinal/axis swaps.
                let pivot = (model_offset * part.matrices[0]).w_axis.truncate();
                assert!(pivot.distance(Vec3::from_array(runtime.wheels()[i].anchor)) < 0.003);
            }
        }
        let mut moved = [false; 4];
        for tick in 0..160 {
            runtime
                .tick(grid_tools::source_vehicle::Controls {
                    throttle: 1.,
                    steering: 0.2,
                    ..Default::default()
                })
                .unwrap();
            let owner_before = runtime.state.car.owner.vehicle.clone();
            let body_before = runtime.state.car.owner.physical;
            // Render-time samples must never mutate the source wheel clock,
            // even with several display frames per physics step.
            for fps in [30_f32, 60., 144., 300.] {
                let shown = wheel_presentation::wheels(&runtime, (1. / fps).min(0.016));
                for (i, wheel) in shown.into_iter().enumerate() {
                    assert!(wheel_motion(wheel).is_finite());
                    assert_eq!(wheel.anchor, runtime.wheels()[i].anchor);
                    assert_eq!(wheel.displacement, runtime.wheels()[i].displacement);
                    assert_eq!(wheel.steering, runtime.wheels()[i].steering);
                }
            }
            for (i, wheel) in runtime.wheels().into_iter().enumerate() {
                let motion = wheel_motion(wheel);
                assert!(motion.is_finite());
                let anchor = Vec3::from_array(wheel.anchor);
                let center = anchor + Vec3::from_array(wheel.axis) * wheel.displacement;
                assert!((motion.transform_point3(anchor) - center).length() < 1e-5);
                // Spin leaves the axle invariant; steered axle is the source
                // [cos,0,-sin] used by the tyre frame, after normalization.
                let expected = Vec3::new(wheel.steering[0], 0., -wheel.steering[1]).normalize();
                assert!((motion.transform_vector3(Vec3::X) - expected).length() < 1e-5);
                assert!((motion.determinant() - 1.).abs() < 1e-5);
                moved[i] |= motion != initial[i];
                // Rim and tyre bind offsets must rotate around the common
                // physics center rather than orbit around the car origin.
                if tick == 159 {
                    for part in car.parts.iter().filter(|p| p.wheel == Some(i)) {
                        let bind = model_offset * part.matrices[0];
                        let before = bind.w_axis.truncate().distance(anchor);
                        let after = (motion * bind).w_axis.truncate().distance(center);
                        assert!((before - after).abs() < 1e-5);
                    }
                }
            }
            assert_eq!(runtime.state.car.owner.vehicle, owner_before);
            assert_eq!(runtime.state.car.owner.physical, body_before);
        }
        assert_eq!(moved, [true; 4]);
        runtime.reset();
        assert_eq!(runtime.wheels().map(wheel_motion), initial);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn keyboard_pause_reset_and_failure_recovery() {
        exercise_keyboard_recovery(None, false);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn body_geometry_keyboard_pause_reset_and_failure_recovery() {
        let table = grid_formats::game_fs::read(crate::dev::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        exercise_keyboard_recovery(Some(&table), false);
    }
    #[test]
    #[ignore = "requires purchased sources and private body/deformation inputs"]
    fn deformation_keyboard_pause_reset_and_failure_recovery() {
        let table = grid_formats::game_fs::read(crate::dev::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        exercise_keyboard_recovery(Some(&table), true);
    }
    /// F864: each field's dents projected from a part's fixed data have the bits
    /// of a whole projection, for every body part of a car that hits the
    /// barriers; prints both costs and how much of the lattice each update
    /// moves.
    #[test]
    #[ignore = "requires purchased sources and private body/deformation inputs"]
    fn deformation_dents_have_the_bits_of_whole_projections() {
        use std::time::Instant;
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut geometry = runtime
            .prepare_body_geometry(root, &read_env("GRID_CONTACT_DIRECTIONS"))
            .unwrap();
        runtime.enable_deformation(root, &mut geometry).unwrap();
        let (limit, bulk) =
            grid_tools::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS"))
                .unwrap();
        runtime.register_deformation_callbacks(limit, bulk, 1).unwrap();
        runtime.body_events = Some(
            grid_tools::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS"))
                .unwrap(),
        );
        let car = load(root, &Route::default(), (&CarModel::default(), 0), "LOD0_", false, false)
            .unwrap();
        let selected: Vec<_> = car
            .parts
            .iter()
            .filter(|p| p.wheel.is_none() && p.material != "Aerials")
            .collect();
        let dents: Vec<body_damage::Dents> = selected.iter().map(|_| Default::default()).collect();
        let mut shown: Vec<Mesh> = selected.iter().map(|p| p.mesh.clone()).collect();
        let bits = |mesh: &Mesh, attribute| {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) = mesh.attribute(attribute)
            else {
                panic!()
            };
            v.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>()
        };
        let mut last: Option<grid_tools::body_deformation::Field> = None;
        let (mut updates, mut dented, mut written) = (0, 0, 0);
        let (mut whole_ms, mut step_ms, mut whole_max, mut step_max) = (0f64, 0f64, 0f64, 0f64);
        let mut moved_nodes = Vec::new();
        for _ in 0..1500 {
            runtime
                .tick_with_deforming_body_geometry(
                    grid_tools::source_vehicle::Controls {
                        throttle: 1.,
                        steering: 0.25,
                        ..Default::default()
                    },
                    &mut geometry,
                )
                .unwrap();
            let field =
                grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle)
                    .unwrap();
            if last.as_ref().is_some_and(|l| l.key() == field.key()) {
                continue;
            }
            if let Some(last) = &last {
                let (a, b) = (last.current().0, field.current().0);
                moved_nodes.push(a.iter().zip(b).filter(|(a, b)| a != b).count());
            }
            let (mut whole_update, mut step_update) = (0f64, 0f64);
            for ((part, dents), shown) in selected.iter().zip(&dents).zip(&mut shown) {
                // The whole path as drive_present ran it: project, bounds,
                // and the compare with the drawn mesh.
                let s0 = Instant::now();
                let whole = body_damage::project(&part.mesh, part.matrices[0], &field).unwrap();
                let bounds = whole.compute_aabb().unwrap();
                let same = body_damage::same_shape(shown, &whole);
                let s1 = Instant::now();
                let step = dents
                    .project(&part.mesh, part.matrices[0], &field, Some(shown))
                    .unwrap();
                let s2 = Instant::now();
                whole_update += (s1 - s0).as_secs_f64() * 1e3;
                step_update += (s2 - s1).as_secs_f64() * 1e3;
                assert_eq!(step.bounds, bounds);
                assert_eq!(
                    step.moved,
                    whole.attribute(Mesh::ATTRIBUTE_POSITION)
                        != part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                );
                assert_eq!(step.mesh.is_none(), same);
                if let Some(mesh) = step.mesh {
                    assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_POSITION), bits(&whole, Mesh::ATTRIBUTE_POSITION));
                    assert_eq!(bits(&mesh, Mesh::ATTRIBUTE_NORMAL), bits(&whole, Mesh::ATTRIBUTE_NORMAL));
                    assert_eq!(mesh.indices(), whole.indices());
                    *shown = mesh;
                    written += 1;
                }
                dented += usize::from(step.moved);
            }
            updates += 1;
            whole_ms += whole_update;
            step_ms += step_update;
            whole_max = whole_max.max(whole_update);
            step_max = step_max.max(step_update);
            last = Some(field);
        }
        moved_nodes.sort_unstable();
        let nodes = last.unwrap().current().0.len();
        eprintln!(
            "DENTS parts={} updates={updates} dented_parts={dented} written={written}              whole_ms_mean={:.3} max={whole_max:.3} step_ms_mean={:.3} max={step_max:.3}              moved_nodes median={} p90={} max={} of {nodes}",
            selected.len(),
            whole_ms / updates as f64,
            step_ms / updates as f64,
            moved_nodes[moved_nodes.len() / 2],
            moved_nodes[moved_nodes.len() * 9 / 10],
            moved_nodes.last().unwrap(),
        );
        assert!(updates > 10 && dented > 0 && written > 0);
    }

    #[test]
    #[ignore = "requires purchased sources and private body/deformation inputs"]
    fn deformation_wheel_presentation_keeps_pivots_and_reset() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut geometry = runtime
            .prepare_body_geometry(root, &read_env("GRID_CONTACT_DIRECTIONS"))
            .unwrap();
        runtime.enable_deformation(root, &mut geometry).unwrap();
        let (limit, bulk) =
            grid_tools::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS"))
                .unwrap();
        runtime
            .register_deformation_callbacks(limit, bulk, 1)
            .unwrap();
        runtime.body_events = Some(
            grid_tools::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS"))
                .unwrap(),
        );
        let initial = runtime.wheels().map(wheel_motion);
        let car = load(
            root,
            &Route::default(),
            (&CarModel::default(), 0),
            "LOD0_",
            false,
            false,
        )
        .unwrap();
        let pristine_field =
            grid_tools::body_deformation::Field::read(&runtime.state.car.owner.vehicle).unwrap();
        let selected: Vec<_> = car
            .parts
            .iter()
            .filter(|p| p.wheel.is_none() && p.material != "Aerials")
            .collect();
        assert!(!selected.is_empty());
        for part in &selected {
            assert_eq!(
                body_damage::project(&part.mesh, part.matrices[0], &pristine_field).unwrap(),
                part.mesh
            );
        }
        let mut damaged = false;
        for _ in 0..600 {
            runtime
                .tick_with_deforming_body_geometry(
                    grid_tools::source_vehicle::Controls {
                        throttle: 1.,
                        steering: 0.25,
                        ..Default::default()
                    },
                    &mut geometry,
                )
                .unwrap();
            let before = runtime.state.car.owner.vehicle.clone();
            for wheel in runtime.wheels() {
                let motion = wheel_motion(wheel);
                assert!(motion.is_finite());
                let anchor = Vec3::from_array(wheel.anchor);
                let center = anchor
                    + Vec3::from_array(wheel.deformation_translation)
                    + Vec3::from_array(wheel.axis) * wheel.displacement;
                assert!((motion.transform_point3(anchor) - center).length() < 1e-5);
                assert!((motion.determinant() - 1.).abs() < 1e-4);
                damaged |= wheel
                    .deformation_translation
                    .into_iter()
                    .any(|v| v.abs() > 1e-5);
            }
            assert_eq!(runtime.state.car.owner.vehicle, before);
        }
        assert!(damaged);
        let before = runtime.state.car.owner.vehicle.clone();
        let field = grid_tools::body_deformation::Field::read(&before).unwrap();
        let mut changed = 0;
        for part in &selected {
            let mesh = body_damage::project(&part.mesh, part.matrices[0], &field).unwrap();
            changed += usize::from(
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    != part.mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            );
            assert_eq!(mesh.indices(), part.mesh.indices());
            assert_eq!(
                mesh.attribute(Mesh::ATTRIBUTE_UV_0),
                part.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            );
            assert!(mesh.compute_aabb().is_some());
        }
        assert!(changed > 0);
        assert_eq!(runtime.state.car.owner.vehicle, before);
        // Exercise actual asset publication: a bad second bind fails after a
        // valid first projection, retaining both meshes/bounds and owner state.
        let mut assets = Assets::<Mesh>::default();
        let mut entries = Vec::new();
        for part in selected.iter().take(2) {
            entries.push((
                assets.add(part.mesh.clone()),
                part.mesh.clone(),
                part.matrices[0],
            ));
        }
        assert_eq!(entries.len(), 2);
        let mut app = App::new();
        app.insert_resource(assets)
            .init_resource::<DeformationPresentation>()
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry: Some(geometry),
                paused: false,
                failure: None,
                notices: Vec::new(),
                scripted_ticks: None,
                scripted: Default::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .add_systems(Update, drive_present);
        app.world_mut().spawn((ViewerCamera, Transform::default()));
        let mut ids = Vec::new();
        for (i, (handle, source, bind)) in entries.iter().enumerate() {
            ids.push(
                app.world_mut()
                    .spawn((
                        MovingPart {
                            rest: *bind,
                            wheel: None,
                            lost_with_wheel: false,
                        },
                        Transform::default(),
                        Mesh3d(handle.clone()),
                        source.compute_aabb().unwrap(),
                        DeformingPart {
                            source: source.clone(),
                            raw_bind: if i == 1 {
                                Mat4::from_cols_array(&[f32::NAN; 16])
                            } else {
                                *bind
                            },
                            dents: Default::default(),
                        },
                    ))
                    .id(),
            );
        }
        app.update();
        // A refused projection keeps the previous meshes and never pauses
        // physics (S3); the refused field is not projected again.
        assert!(app.world().resource::<Driving>().failure.is_none());
        app.update();
        for (handle, source, _) in &entries {
            assert_eq!(
                app.world().resource::<Assets<Mesh>>().get(handle).unwrap(),
                source
            );
        }
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .state
                .car
                .owner
                .vehicle,
            before
        );
        app.world_mut()
            .entity_mut(ids[1])
            .get_mut::<DeformingPart>()
            .unwrap()
            .raw_bind = entries[1].2;
        // The next field change projects again.
        app.world_mut().resource_mut::<DeformationPresentation>().0 = None;
        app.update();
        assert!(app.world().resource::<Driving>().failure.is_none());
        assert!(entries.iter().any(|(handle, source, _)| {
            app.world().resource::<Assets<Mesh>>().get(handle).unwrap() != source
        }));
        app.world_mut().resource_mut::<Driving>().runtime.reset();
        app.update();
        for (handle, source, _) in &entries {
            assert_eq!(
                app.world().resource::<Assets<Mesh>>().get(handle).unwrap(),
                source
            );
        }
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .wheels()
                .map(wheel_motion),
            initial
        );
        eprintln!(
            "source_body_projection source_parts={} changed_parts={changed} pristine_mesh_exact=1 indices_uv_preserved=1 late_second_mesh_failure_atomic=1 reset_mesh_exact=1 physics_feedback=0",
            selected.len()
        );
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source; completion events are authored"]
    fn trial_countdown_pause_failure_finish_freeze_and_restart() {
        use grid_tools::time_trial::{Mode, Phase};
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
                .unwrap();
        runtime.enable_lap_timing(Path::new(&root)).unwrap();
        let initial = runtime.pose();
        let mut app = App::new();
        app.add_message::<AppExit>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(time_trial::Trial::new(1, Mode::Wheels, false).unwrap())
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry: None,
                paused: false,
                failure: None,
                notices: Vec::new(),
                scripted_ticks: None,
                scripted: Default::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .insert_resource(input::Actions::new(
                input::ActionMap::keyboard(),
                input::Pads::Off,
            ))
            .init_resource::<input::ShiftQueue>()
            .insert_resource(pause_menu::PauseMenu::new(
                pause_menu::Variant::FreeRace,
                false,
                false,
                Default::default(),
            ))
            .add_systems(
                Update,
                (input::sample, pause_menu::update, drive_actions, drive_tick).chain(),
            );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        app.update();
        // The countdown ticks the held car: the engine runs and revs, the car
        // stays on its grid slot and the event clock has not started.
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        let held_distance = |app: &App| {
            let pose = app.world().resource::<Driving>().runtime.pose();
            (12..15)
                .map(|i| (pose[i] - initial[i]).powi(2))
                .sum::<f32>()
                .sqrt()
        };
        assert!(held_distance(&app) < 0.01);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyP);
        app.update();
        let frozen = app.world().resource::<time_trial::Trial>().state.clone();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<time_trial::Trial>().state, frozen);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyP);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        let mut count = 2;
        while !app.world().resource::<time_trial::Trial>().driving() {
            app.update();
            count += 1;
            assert!(count <= 188);
        }
        assert_eq!(count, 188);
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 188);
        assert!(held_distance(&app) < 0.01);
        assert_eq!(
            app.world().resource::<time_trial::Trial>().state.elapsed(),
            0.
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        app.update();
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 189);
        assert_eq!(
            app.world().resource::<time_trial::Trial>().state.elapsed(),
            f64::from(grid_tools::source_vehicle::DELTA)
        );
        // Successful physics and event clocks advance together. A physics failure
        // preserves the event clock; R resets both and restores the countdown.
        app.world_mut()
            .resource_mut::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle[0x15a0 / 4] = 0;
        let before_failure = app.world().resource::<time_trial::Trial>().state.clone();
        app.update();
        assert!(app.world().resource::<Driving>().failure.is_some());
        assert_eq!(
            app.world().resource::<time_trial::Trial>().state,
            before_failure
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        assert!(app.world().resource::<Driving>().failure.is_none());
        // The reset frame already performs the first held countdown tick.
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        assert!(held_distance(&app) < 0.01);
        while !app.world().resource::<time_trial::Trial>().driving() {
            app.update();
        }
        // Inject valid authored crossing events only to exercise the Bevy finish
        // gate. Real three-lap physics is checked separately by the diagnostic.
        {
            use grid_tools::lap_progress::Event;
            let mut trial = app.world_mut().resource_mut::<time_trial::Trial>();
            trial.tick(1, &[Event::Started { when: 0.008 }]).unwrap();
            trial
                .tick(
                    2,
                    &[Event::Finished(grid_tools::time_trial::Completed {
                        number: 1,
                        seconds: 0.016,
                        sectors: vec![Some(0.016)],
                        valid: true,
                        missed_gate: None,
                    })],
                )
                .unwrap();
            assert!(matches!(trial.state.phase(), Phase::Finished(_)));
            assert!(trial.hud().contains("FINISHED"));
        }
        let car = app
            .world()
            .resource::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle
            .clone();
        let finished_ticks = app.world().resource::<Driving>().runtime.ticks;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<Driving>().runtime.ticks,
            finished_ticks
        );
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .state
                .car
                .owner
                .vehicle,
            car
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        assert!(!app.world().resource::<time_trial::Trial>().finished());
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        assert!(held_distance(&app) < 0.01);
        // A refused trial tick (here an event clock pushed one tick ahead)
        // invalidates the lap and never pauses physics (S3).
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        while !app.world().resource::<time_trial::Trial>().driving() {
            app.update();
        }
        app.update();
        let ticks = app.world().resource::<Driving>().runtime.ticks;
        app.world_mut()
            .resource_mut::<time_trial::Trial>()
            .tick(ticks + 1, &[])
            .unwrap();
        app.update();
        app.update();
        assert!(app.world().resource::<Driving>().failure.is_none());
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, ticks + 2);
        let trial = app.world().resource::<time_trial::Trial>();
        assert!(trial.driving());
        assert!((trial.state.elapsed() - trial.race_time(ticks + 2).unwrap()).abs() < 1e-9);
    }

    fn exercise_keyboard_recovery(table: Option<&[u8]>, deformation: bool) {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let mut runtime =
            grid_tools::source_vehicle::Runtime::lacetti(Path::new(&root), "slot_00", 200679)
                .unwrap();
        runtime.enable_lap_timing(Path::new(&root)).unwrap();
        let mut geometry = table.map(|table| {
            runtime
                .prepare_body_geometry(Path::new(&root), table)
                .unwrap()
        });
        if table.is_some() {
            let parameters =
                grid_formats::game_fs::read(crate::dev::var_os("GRID_BODY_EVENT_PARAMETERS").unwrap()).unwrap();
            runtime.body_events =
                Some(grid_tools::body_impact_parameters::read(&parameters).unwrap());
        }
        if deformation {
            let (limit, bulk) = grid_tools::deformation_parameters::read(
                &grid_formats::game_fs::read(crate::dev::var_os("GRID_DEFORMATION_PARAMETERS").unwrap()).unwrap(),
            )
            .unwrap();
            runtime
                .enable_deformation(Path::new(&root), geometry.as_mut().unwrap())
                .unwrap();
            runtime
                .register_deformation_callbacks(limit, bulk, 1)
                .unwrap();
        }
        let mut app = App::new();
        app.add_message::<AppExit>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry,
                paused: false,
                failure: None,
                notices: Vec::new(),
                scripted_ticks: None,
                scripted: Default::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .insert_resource(input::Actions::new(
                input::ActionMap::keyboard(),
                input::Pads::Off,
            ))
            .init_resource::<input::ShiftQueue>()
            .insert_resource(pause_menu::PauseMenu::new(
                pause_menu::Variant::FreeRace,
                false,
                false,
                Default::default(),
            ))
            .add_systems(
                Update,
                (input::sample, pause_menu::update, drive_actions, drive_tick).chain(),
            );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 120);
        assert!(
            app.world().resource::<Driving>().runtime.velocity()[..3]
                .iter()
                .map(|v| v * v)
                .sum::<f32>()
                > 1.
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowLeft);
        app.update();
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .state
                .car
                .owner
                .vehicle[0xe30 / 4],
            1f32.to_bits()
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::ArrowLeft);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowRight);
        app.update();
        assert_eq!(
            app.world()
                .resource::<Driving>()
                .runtime
                .state
                .car
                .owner
                .vehicle[0xe30 / 4],
            (-1f32).to_bits()
        );
        let before_pause = app.world().resource::<Driving>().runtime.lap.clone();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyP);
        app.update();
        assert!(app.world().resource::<Driving>().paused);
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 122);
        // This minimal test app has no input plugin to clear just-pressed P
        // between updates; model the release rather than toggling each frame.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(app.world().resource::<Driving>().runtime.lap, before_pause);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        assert!(
            app.world()
                .resource::<Driving>()
                .runtime
                .lap
                .as_ref()
                .unwrap()
                .elapsed()
                .is_none()
        );
        assert!(
            app.world()
                .resource::<Driving>()
                .runtime
                .lap
                .as_ref()
                .unwrap()
                .best_lap
                .is_none()
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        // An inconsistent authoritative owner must pause, preserve its tick,
        // and allow the same R path to restore a valid source world.
        app.world_mut()
            .resource_mut::<Driving>()
            .runtime
            .state
            .car
            .owner
            .vehicle[0x15a0 / 4] = 0;
        let before_failure = app.world().resource::<Driving>().runtime.lap.clone();
        app.update();
        assert!(app.world().resource::<Driving>().failure.is_some());
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        app.update();
        assert_eq!(
            app.world().resource::<Driving>().runtime.lap,
            before_failure
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        assert!(app.world().resource::<Driving>().failure.is_none());
        assert_eq!(app.world().resource::<Driving>().runtime.ticks, 1);
        // Exercise the actual keyboard path, not just the runtime control flag.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        for _ in 0..120 {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        let driving = app.world().resource::<Driving>();
        assert!(driving.last_controls.unwrap().handbrake);
        assert!(
            driving.runtime.state.car.frame.view[0x28 / 4..0x30 / 4]
                .iter()
                .all(|v| f32::from_bits(*v) > 1000.)
        );
        // The idling engine launches immediately, so 120 throttle ticks reach a
        // higher speed than the former zero-RPM crank; allow a bounded stop.
        let speed_squared = |app: &App| {
            app.world().resource::<Driving>().runtime.velocity()[..3]
                .iter()
                .map(|v| v * v)
                .sum::<f32>()
        };
        let mut stop_ticks = 1;
        while speed_squared(&app) >= 0.01 {
            app.update();
            stop_ticks += 1;
            assert!(stop_ticks <= 300, "handbrake did not stop the car");
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        for _ in 0..120 {
            app.update();
        }
        let driving = app.world().resource::<Driving>();
        assert_eq!(driving.segment, 3);
        assert_eq!(driving.runtime.state.car.owner.vehicle[0x196c / 4], 9);
        let p = driving.runtime.pose();
        let v = driving.runtime.velocity();
        assert!(v[0] * p[8] + v[1] * p[9] + v[2] * p[10] < -1.);
        // A terminal car keeps advancing instead of entering the failure pause.
        // Original terminal production is separately compared against 9F3E80;
        // here exercise the actual app controls, source sync and reset consumer.
        {
            let mut driving = app.world_mut().resource_mut::<Driving>();
            driving.runtime.state.car.owner.vehicle[0xd234 / 4] = 3;
            driving.runtime.state.car.owner.vehicle[0xd238 / 4] = 2;
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        let before = app.world().resource::<Driving>().runtime.ticks;
        for _ in 0..3 {
            app.update();
        }
        let driving = app.world().resource::<Driving>();
        assert!(driving.failure.is_none());
        assert_eq!(driving.runtime.ticks, before + 3);
        assert_eq!(
            driving.runtime.state.car.owner.vehicle[0x226c / 4],
            1f32.to_bits()
        );
        assert_eq!(
            driving.runtime.state.car.owner.vehicle[0xe1c / 4],
            0f32.to_bits()
        );
        assert_eq!(
            terminal_damage_message(&driving.runtime).as_deref(),
            Some("Terminal front-left wheel damage; controls disabled; R resets")
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        let driving = app.world().resource::<Driving>();
        assert!(driving.failure.is_none());
        assert_eq!(driving.runtime.ticks, 1);
        assert_eq!(driving.runtime.terminal_wheel(), None);
        assert_eq!(terminal_damage_message(&driving.runtime), None);
    }

    /// The race start as heard, offline: the real engine, tyre, HUD and
    /// collision sources fed by their grid-app systems and drive_tick
    /// through the start-light countdown and 3 s of full throttle, each
    /// decoder pulled one 16 ms block per vehicle tick (no audio device).
    /// The player's engine idles and revs on the grid, the lights beep, the
    /// tyres sound after GO and a solo start makes no collision sound. F515:
    /// every BMW engine decoder failed in the first ticks (a pair restart's
    /// raw pitch 0.4955 failed the controller's input check) and the
    /// prototype raced in silence.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_start_audio_mix_is_audible() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
                let route = Route::new("tracks/japan/shibuya/route_0").unwrap();
                // The failing car and the default car; every failure of both
                // is reported.
                let failures: Vec<String> = ["bmw", "lac"]
                    .into_iter()
                    .flat_map(|stem| race_start_mix(Path::new(&root), &route, stem))
                    .collect();
                assert!(failures.is_empty(), "{failures:#?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Backlog row 70: the location ambience (AUDIO_RESEARCH §30) and the crowds (§31) at
    /// Washington (loc_usa). Parked on the grid the field fills and its loops
    /// play near their minVol; a pause and a drive failure silence them and
    /// they return after each. Prints each window's RMS beside the engine's.
    /// (The speed fade is `ambience_audio`'s field test: this harness has no
    /// track geometry, so the car cannot drive here.)
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn location_ambience_plays_fades_and_pauses() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
                let failures = ambience_windows(Path::new(&root));
                assert!(failures.is_empty(), "{failures:#?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    fn ambience_audio_fixture(root: &Path) -> App {
        use grid_tools::{
            source_vehicle::{Controls, DELTA},
            time_trial::State,
        };
        let route = Route::new("tracks/usa/washington/route_0").unwrap();
        let model = CarModel::new("lac").unwrap();
        let mut runtime = grid_tools::source_vehicle::Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        runtime.enable_lap_timing(root).unwrap();
        let start = StartSequence::load(root, &route).unwrap();
        let mut trial = time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
        trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
        let mix = Some(std::sync::Arc::new(grid_tools::audio_mix::Table::load(root).unwrap()));
        let location = grid_tools::ambience_audio::location(root, &route).unwrap().unwrap();
        let play = grid_tools::ambience_audio::AutoPlay::load(root, &location).unwrap().unwrap();
        let step = Duration::from_secs_f64(f64::from(DELTA));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
            .insert_resource(Time::<Fixed>::from_duration(step))
            .insert_resource(start)
            .insert_resource(trial)
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry: None,
                paused: false,
                failure: None,
                notices: Vec::new(),
                scripted_ticks: Some(72_000),
                scripted: Controls::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .insert_resource(input::Actions::new(input::ActionMap::keyboard(), input::Pads::Off))
            .init_resource::<input::ShiftQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(FixedUpdate, drive_tick)
            .init_asset::<engine_sound::EngineSource>()
            .init_asset::<ambience_sound::AmbienceSource>()
            .init_asset::<crowd_sound::CrowdSource>();
        let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
        engine_sound::install_systems(&mut app, vec![Some(bank)], mix.clone());
        ambience_sound::install_systems(&mut app, play, mix.clone());
        let cells = grid_tools::crowd_audio::Cells::load(root, &route).unwrap();
        crowd_sound::install_systems(&mut app, grid_tools::crowd_audio::Bank::load(root).unwrap(), cells, mix);
        app
    }

    fn fixture_decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
        let world = app.world_mut();
        let handle = world.query::<&AudioPlayer<T>>().single(world).unwrap().0.clone();
        world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
    }

    fn ambience_windows(root: &Path) -> Vec<String> {
        use grid_tools::{engine_audio_continuous::BLOCK, source_vehicle::DELTA};

        let mut app = ambience_audio_fixture(root);
        app.update();
        let mut sources: [Box<dyn Iterator<Item = f32>>; 3] = [
            Box::new(fixture_decoder::<engine_sound::EngineSource>(&mut app)),
            Box::new(fixture_decoder::<ambience_sound::AmbienceSource>(&mut app)),
            Box::new(fixture_decoder::<crowd_sound::CrowdSource>(&mut app)),
        ];
        let mut frame = |app: &mut App, throttle: f32| -> [f64; 3] {
            app.world_mut().resource_mut::<Driving>().scripted.throttle = throttle;
            app.update();
            let mut sums = [0f64; 3];
            for _ in 0..BLOCK * 2 {
                for (k, source) in sources.iter_mut().enumerate() {
                    let v = f64::from(source.next().unwrap_or(f32::NAN));
                    sums[k] += v * v;
                }
            }
            sums
        };
        let second = (1. / DELTA) as usize;
        let rms = |frames: &[[f64; 3]], k: usize| {
            (frames.iter().map(|f| f[k]).sum::<f64>() / (frames.len() * BLOCK * 2).max(1) as f64).sqrt()
        };
        let active = |app: &App| ambience_sound::active(app.world().resource::<ambience_sound::AmbienceSound>());
        let mut failures = Vec::new();
        let mut window = |app: &mut App, name: &str, seconds: usize, throttle: f32| -> [f64; 2] {
            let frames: Vec<_> = (0..seconds * second).map(|_| frame(app, throttle)).collect();
            let last = &frames[frames.len() - second..];
            let (engine, ambience, crowd) = (rms(last, 0), rms(last, 1), rms(last, 2));
            let (voices, excitement) = crowd_sound::state(app.world().resource::<crowd_sound::CrowdSound>());
            let pose = app.world().resource::<Driving>().runtime.pose();
            let nearest = crowd_sound::nearest(app.world().resource::<crowd_sound::CrowdSound>(), [pose[12], pose[13], pose[14]]);
            let speed = grid_tools::ambience_audio::Listener::of(
                &app.world().resource::<Driving>().runtime.pose(),
                app.world().resource::<Driving>().runtime.velocity(),
            )
            .speed;
            println!(
                "ambience_windows version=2 window={name} speed={speed:.1} active={} engine={engine:.5} ambience={ambience:.5} crowd={crowd:.5} crowd_voices={voices} excitement={excitement} car={:?} nearest_cell={nearest:?}",
                active(app),
                [pose[12], pose[13], pose[14]]
            );
            [ambience, crowd]
        };
        let [parked, crowd] = window(&mut app, "parked", 12, 0.);
        if parked < 1e-4 {
            failures.push(format!("parked: the ambience is silent: rms {parked:.5}"));
        }
        if crowd < 1e-4 {
            failures.push(format!("parked: the crowd is silent: rms {crowd:.5}"));
        }
        // A hard wall hit beside the nearest crowd (AUDIO_RESEARCH §34): the recoil broadcasts
        // on the next tick and the gasp walks the 35 query entries, one start per tick.
        let pose = app.world().resource::<Driving>().runtime.pose();
        crowd_sound::hit_wall_near(&mut app.world_mut().resource_mut::<crowd_sound::CrowdSound>(), [pose[12], pose[13], pose[14]]);
        app.update();
        if !crowd_sound::gasping(app.world().resource::<crowd_sound::CrowdSound>()) {
            failures.push("recoil: a hard wall hit beside the crowd starts no gasp".to_owned());
        }
        window(&mut app, "gasp", 1, 0.);
        if crowd_sound::gasping(app.world().resource::<crowd_sound::CrowdSound>()) {
            failures.push("recoil: the gasp still runs after a second".to_owned());
        }
        type Stop = fn(&mut Driving, bool);
        let stops: [(&str, Stop); 2] = [
            ("paused", |d, on| d.paused = on),
            ("failure", |d, on| d.failure = on.then(|| "test".to_owned())),
        ];
        for (name, stop) in stops {
            stop(&mut app.world_mut().resource_mut::<Driving>(), true);
            let held = window(&mut app, name, 2, 0.);
            if held.iter().any(|&v| v > 1e-4) {
                failures.push(format!("{name}: ambience or crowd still sounds: rms {held:?}"));
            }
            stop(&mut app.world_mut().resource_mut::<Driving>(), false);
            let back = window(&mut app, &format!("{name}_resumed"), 4, 0.);
            if back.iter().any(|&v| v < 1e-4) {
                failures.push(format!("{name}: ambience or crowd does not return: rms {back:?}"));
            }
        }
        failures
    }

    /// Device-free mixer coverage for ordinary replay on the purchased Washington grid.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn crowd_replay_audio_follows_flow_and_drops_stale_output() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
                replay_crowd_windows(Path::new(&root));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    fn replay_crowd_windows(root: &Path) {
        use crate::replay::{Kind, Origin, Replay, frame, seconds, stream};
        use grid_tools::{
            audio_mix,
            engine_audio_continuous::BLOCK,
            source_vehicle::DELTA,
        };

        let mut app = ambience_audio_fixture(root);
        app.world_mut().remove_resource::<time_trial::Trial>();
        // Hold the live engine at the grid. Sound now requires a shown replay car.
        app.world_mut().resource_mut::<Driving>().paused = true;
        let near = Mat4::from_cols_array(&app.world().resource::<Driving>().runtime.pose());
        let mut far = near;
        far.w_axis.y += 1000.;
        let mut encoder = frame::Encoder::default();
        let mut recording = stream::Stream::new(stream::Limits::default(), None);
        for (tick, pose) in [(100, far), (200, near)] {
            let mut car = frame::tests::car(0., 0.);
            car.pose = frame::Pose::from_mat4(pose);
            car.velocity = Vec3::ZERO;
            let sample = frame::Snapshot {
                tick,
                cars: vec![car],
                props: None,
                shots: Vec::new(),
            };
            let bytes = encoder.encode(&sample, recording.next());
            assert!(recording.push(tick, &bytes));
        }
        app.insert_resource(Replay::new(recording, None));
        app.update();

        let mut decoder = fixture_decoder::<crowd_sound::CrowdSource>(&mut app);
        let second = (1. / DELTA).round() as usize;
        // Measure the last second after the mode and mixer gain glide settle.
        let mut rms = |app: &mut App, duration: usize| {
            let mut energy = 0.;
            for tick in 0..duration * second {
                app.update();
                for _ in 0..BLOCK * 2 {
                    let sample = f64::from(decoder.next().unwrap());
                    if tick >= (duration - 1) * second {
                        energy += sample * sample;
                    }
                }
            }
            (energy / (second * BLOCK * 2) as f64).sqrt()
        };
        let show_near = |app: &mut App, origin: Origin| {
            let mut replay = app.world_mut().resource_mut::<Replay>();
            replay.finish();
            let views = crate::camera::Views::fallback();
            assert!(replay.start(Kind::Instant, origin, true, &views));
            let shown = replay.snapshot(1).expect("recorded near-grid sample");
            replay.session.as_mut().unwrap().shown = Some(shown);
        };
        let mode = |app: &App| {
            app.world().resource::<engine_sound::AudioMode>().0.lock().unwrap().mode()
        };

        show_near(&mut app, Origin::Race);
        let live_replay = rms(&mut app, 12);
        assert_eq!(mode(&app), audio_mix::NORMAL);
        assert!(live_replay > 1e-4, "ordinary replay crowd RMS {live_replay}");

        show_near(&mut app, Origin::PauseMenu);
        let paused_replay = rms(&mut app, 3);
        assert_eq!(mode(&app), audio_mix::PAUSED);
        assert!(
            paused_replay < live_replay * 0.1,
            "pause-origin replay crowd RMS {paused_replay}, race-origin {live_replay}"
        );

        show_near(&mut app, Origin::Results);
        let results_replay = rms(&mut app, 3);
        assert_eq!(mode(&app), audio_mix::NORMAL);
        assert!(results_replay > 1e-4, "results replay crowd RMS {results_replay}");
        assert_eq!(app.world_mut().resource_mut::<Replay>().finish(), Some(Origin::Results));
        let exited = rms(&mut app, 2);
        assert!(exited < 1e-4, "held simulation after Replay Exit still sounds: RMS {exited}");

        show_near(&mut app, Origin::Race);
        let before_cut = rms(&mut app, 3);
        assert!(before_cut > 1e-4, "reopened replay crowd RMS {before_cut}");
        // Abandon the near-grid future and hold the recorded far-away frame.
        {
            let mut replay = app.world_mut().resource_mut::<Replay>();
            assert!(replay.cut(0, 100));
            replay.freeze(seconds(100));
            let shown = replay.snapshot(0).expect("retained far sample");
            replay.session.as_mut().unwrap().shown = Some(shown);
            assert!(replay.snapshot(1).is_none());
        }
        let after_cut = rms(&mut app, 2);
        assert_eq!(mode(&app), audio_mix::NORMAL);
        println!(
            "crowd_replay_pcm race={live_replay:.6} pause={paused_replay:.6} results={results_replay:.6} exit={exited:.6} before_cut={before_cut:.6} after_cut={after_cut:.6}"
        );
        assert!(after_cut < 1e-4, "replay cut kept discarded crowd output: RMS {after_cut}");
    }

    /// Backlog row 95: a loop must not hold its last level once the vehicle
    /// ticks stop (pause, a drive failure, the frozen race end after a wreck).
    /// The Lacetti at Shibuya drives off the grid while a loop plays on the
    /// collision source, its level re-sent on every tick as a scrape or a
    /// damage loop is (the engine-damage word is rewritten each tick, so it
    /// is fed directly). Each stop runs 2 s and every decoder's last second
    /// is measured; the loop returns when the ticks run again.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn looping_voices_fall_silent_when_the_ticks_stop() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
                let failures = held_loops(Path::new(&root));
                assert!(failures.is_empty(), "{failures:#?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    fn held_loops(root: &Path) -> Vec<String> {
        use grid_tools::{
            engine_audio_continuous::BLOCK,
            source_vehicle::{Controls, DELTA},
            time_trial::State,
        };
        let route = Route::new("tracks/japan/shibuya/route_0").unwrap();
        let model = CarModel::new("lac").unwrap();
        let mut runtime = grid_tools::source_vehicle::Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        runtime.enable_lap_timing(root).unwrap();
        let start = StartSequence::load(root, &route).unwrap();
        let mut trial = time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
        trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
        let mix = Some(std::sync::Arc::new(grid_tools::audio_mix::Table::load(root).unwrap()));
        let step = Duration::from_secs_f64(f64::from(DELTA));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
            .insert_resource(Time::<Fixed>::from_duration(step))
            .insert_resource(start)
            .insert_resource(trial)
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry: None,
                paused: false,
                failure: None,
                notices: Vec::new(),
                scripted_ticks: Some(72_000),
                scripted: Controls::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .insert_resource(input::Actions::new(input::ActionMap::keyboard(), input::Pads::Off))
            .init_resource::<input::ShiftQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(FixedUpdate, drive_tick)
            .init_asset::<engine_sound::EngineSource>()
            .init_asset::<tyre_sound::TyreSource>()
            .init_asset::<collision_sound::CollisionSource>();
        let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
        engine_sound::install_systems(&mut app, vec![Some(bank)], mix.clone());
        collision_sound::install_systems(
            &mut app,
            grid_tools::collision_audio::Bank::load(root).unwrap(),
            mix.clone(),
            vec![grid_tools::collision_audio::Heights::of(root, &model).unwrap()],
            vec![[[0., 0., 2.], [0., 0.5, 0.]]],
            vec![0],
        );
        tyre_sound::install_systems(&mut app, grid_tools::tyre_audio::Bank::load(root).unwrap(), mix);
        app.update();
        fn decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
            let world = app.world_mut();
            let handle = world.query::<&AudioPlayer<T>>().single(world).unwrap().0.clone();
            world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
        }
        let mut sources: [Box<dyn Iterator<Item = f32>>; 3] = [
            Box::new(decoder::<engine_sound::EngineSource>(&mut app)),
            Box::new(decoder::<tyre_sound::TyreSource>(&mut app)),
            Box::new(decoder::<collision_sound::CollisionSource>(&mut app)),
        ];
        const NAMES: [&str; 3] = ["engine", "tyres", "collision"];
        // One frame: one update and one 16 ms block of every source; the
        // sources' sums of squares.
        let mut frame = |app: &mut App, looping: bool| -> [f64; 3] {
            app.world_mut().resource_mut::<Driving>().scripted.throttle = 1.;
            let driving = app.world().resource::<Driving>();
            if looping && !driving.paused && driving.failure.is_none() {
                collision_sound::test_loop(app.world().resource::<collision_sound::CollisionSound>(), 0.3);
            }
            app.update();
            let mut sums = [0f64; 3];
            for _ in 0..BLOCK * 2 {
                for (k, source) in sources.iter_mut().enumerate() {
                    let v = f64::from(source.next().unwrap_or(f32::NAN));
                    sums[k] += v * v;
                }
            }
            sums
        };
        let second = (1. / DELTA) as usize;
        let rms = |frames: &[[f64; 3]], k: usize| {
            (frames.iter().map(|f| f[k]).sum::<f64>() / (frames.len() * BLOCK * 2).max(1) as f64).sqrt()
        };
        // The countdown, then 2 s driving with the loop.
        let mut n = 0;
        while !app.world().resource::<time_trial::Trial>().driving() {
            frame(&mut app, false);
            n += 1;
            assert!(n < 2000, "no green light");
        }
        let driving: Vec<_> = (0..2 * second).map(|_| frame(&mut app, true)).collect();
        let level = rms(&driving[second..], 2);
        println!("held_loops version=1 window=driving engine={:.5} tyres={:.5} collision={level:.5}", rms(&driving[second..], 0), rms(&driving[second..], 1));
        let mut failures = Vec::new();
        if level < 1e-3 {
            failures.push(format!("the loop is not audible while driving: rms {level:.5}"));
        }
        type Stop = fn(&mut Driving, bool);
        let stops: [(&str, Stop); 2] = [
            ("pause", |d, on| d.paused = on),
            ("failure", |d, on| d.failure = on.then(|| "test".to_owned())),
        ];
        for (name, stop) in stops {
            stop(&mut app.world_mut().resource_mut::<Driving>(), true);
            let held: Vec<_> = (0..2 * second).map(|_| frame(&mut app, true)).collect();
            let levels: Vec<f64> = (0..3).map(|k| rms(&held[second..], k)).collect();
            println!(
                "held_loops version=1 window={name} engine={:.5} tyres={:.5} collision={:.5}",
                levels[0], levels[1], levels[2]
            );
            for (k, l) in levels.iter().enumerate() {
                if *l > 1e-4 {
                    failures.push(format!("{name}: {} still sounds after 1 s: rms {l:.5}", NAMES[k]));
                }
            }
            stop(&mut app.world_mut().resource_mut::<Driving>(), false);
            let back: Vec<_> = (0..second).map(|_| frame(&mut app, true)).collect();
            let back = rms(&back[second / 2..], 2);
            println!("held_loops version=1 window={name}_resumed collision={back:.5}");
            if back < 1e-3 {
                failures.push(format!("{name}: the loop does not return: rms {back:.5}"));
            }
        }
        failures
    }

    /// One car's race start (see `race_start_audio_mix_is_audible`); the
    /// failed checks.
    fn race_start_mix(root: &Path, route: &Route, stem: &str) -> Vec<String> {
        use bevy::audio::Source;
        use grid_tools::{
            engine_audio::RATE,
            engine_audio_continuous::BLOCK,
            source_vehicle::{Controls, DELTA},
            time_trial::State,
        };
        let model = CarModel::new(stem).unwrap();
        let mut runtime =
            grid_tools::source_vehicle::Runtime::load(root, route, &model, "slot_00", 200679)
                .unwrap();
        runtime.enable_lap_timing(root).unwrap();
        // Track and prop contacts as in the owner's build, when available.
        let geometry = crate::dev::var_os("GRID_CONTACT_DIRECTIONS").map(|path| {
            runtime
                .prepare_body_geometry(root, &grid_formats::game_fs::read(path).unwrap())
                .unwrap()
        });
        let start = StartSequence::load(root, route).unwrap();
        let mut trial =
            time_trial::Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
        // The race countdown: the route's start-light time.
        trial.state = State::new(1, f64::from(DELTA), start.seconds).unwrap();
        let mix = Some(std::sync::Arc::new(
            grid_tools::audio_mix::Table::load(root).unwrap(),
        ));
        let step = Duration::from_secs_f64(f64::from(DELTA));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
            .insert_resource(Time::<Fixed>::from_duration(step))
            .insert_resource(start.clone())
            .insert_resource(trial)
            .insert_resource(Driving {
                shown: ShownPoses::default(),
                runtime,
                geometry,
                paused: false,
                failure: None,
                notices: Vec::new(),
                // `--drive-ticks N --throttle T`: the scripted controls.
                scripted_ticks: Some(72_000),
                scripted: Controls::default(),
                handbrake_from: None,
                last_controls: None,
                segment: 0,
                started: Instant::now(),
                opponents: None,
                auto_reset: Default::default(),
                reset_line: None,
                reset_tracker: None,
            })
            .insert_resource(input::Actions::new(
                input::ActionMap::keyboard(),
                input::Pads::Off,
            ))
            .init_resource::<input::ShiftQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(FixedUpdate, drive_tick)
            .init_asset::<engine_sound::EngineSource>()
            .init_asset::<tyre_sound::TyreSource>()
            .init_asset::<hud_sound::HudSource>()
            .init_asset::<collision_sound::CollisionSource>();
        let bank = grid_tools::engine_audio_continuous::Bank::load(root, &model).unwrap();
        engine_sound::install_systems(&mut app, vec![Some(bank.clone())], mix.clone());
        // An opponent of the same model on the next grid slot, 3 m to the
        // side, driven with the player's controls: its engine voice on the AI
        // group (4223D0), within the 10 m Engine/Exhaust minimum distance
        // (0 dB), panned from the chase_close camera behind the player
        // (position (0, 1.72, -4.74) in the car). AUDIO_RESEARCH §11/§19.
        let beside = [3f32, 0., 0.];
        let chase_close = [0f32, 1.7227, -4.7393];
        let opponent_pan = stereo::Pan::centre();
        opponent_pan.set(grid_tools::audio_mix::pan_gains(std::array::from_fn(|k| beside[k] - chase_close[k])));
        let mut opponent = engine_sound::TestVoice::new(bank, opponent_pan);
        collision_sound::install_systems(
            &mut app,
            grid_tools::collision_audio::Bank::load(root).unwrap(),
            mix.clone(),
            vec![grid_tools::collision_audio::Heights::of(root, &model).unwrap()],
            vec![[[0., 0., 2.], [0., 0.5, 0.]]],
            vec![0],
        );
        hud_sound::install_systems(&mut app, grid_tools::hud_audio::Bank::load(root).unwrap(), mix.clone());
        tyre_sound::install_systems(&mut app, grid_tools::tyre_audio::Bank::load(root).unwrap(), mix);
        // Startup spawns the players; their decoders play from here on.
        app.update();
        fn decoder<T: Asset + Decodable>(app: &mut App) -> T::Decoder {
            let world = app.world_mut();
            let handle = world.query::<&AudioPlayer<T>>().single(world).unwrap().0.clone();
            world.resource::<Assets<T>>().get(&handle).unwrap().decoder()
        }
        let mut engine = decoder::<engine_sound::EngineSource>(&mut app);
        let mut others: [Box<dyn Iterator<Item = f32>>; 3] = [
            Box::new(decoder::<tyre_sound::TyreSource>(&mut app)),
            Box::new(decoder::<hud_sound::HudSource>(&mut app)),
            Box::new(decoder::<collision_sound::CollisionSource>(&mut app)),
        ];
        assert_eq!((engine.channels().get(), engine.sample_rate().get()), (2, RATE));
        const NAMES: [&str; 4] = ["engine", "tyres", "hud", "collision"];
        // Per vehicle tick and source: sum of squares, peak, samples.
        let mut blocks: Vec<[(f64, f32, usize); 4]> = Vec::new();
        // Per vehicle tick: the opponent's left and right sums of squares.
        let mut opponent_blocks: Vec<[f64; 2]> = Vec::new();
        // (player engine/exhaust, opponent AI) group levels in dB, sampled
        // on the last countdown tick and at the end.
        let mut levels = [([f32::NAN; 2], [f32::NAN; 2]); 2];
        let opponent_bus = |app: &App| {
            let table = app.world().resource::<engine_sound::EngineSound>().table.clone().unwrap();
            let modes = app.world().resource::<engine_sound::AudioMode>().0.lock().unwrap().clone();
            engine_sound::bus_levels(
                Some(&table),
                &modes,
                grid_tools::audio_mix::Camera::Chase,
                [grid_tools::audio_mix::AI; 2],
                0.,
                [beside[0]; 2],
            )
        };
        let mut failures = Vec::new();
        let mut green = None;
        let idle = (1. / DELTA) as u64;
        let after = (3. / DELTA) as u64;
        while green.is_none_or(|g| (blocks.len() as u64) < g + after) {
            let tick = app.world().resource::<Driving>().runtime.ticks;
            // Idle on the grid for a second, then the throttle held through
            // the countdown and after GO.
            app.world_mut().resource_mut::<Driving>().scripted.throttle =
                if tick < idle { 0. } else { 1. };
            app.update();
            let driving = app.world().resource::<Driving>();
            if let Some(failure) = &driving.failure {
                failures.push(format!("{stem}: drive failure {failure}"));
                break;
            }
            let ticks = driving.runtime.ticks;
            let control = app.world().resource::<engine_sound::EngineSound>().control(driving);
            opponent.push(control);
            let bus = opponent_bus(&app);
            opponent.set_bus(bus);
            let player_bus = app.world().resource::<engine_sound::EngineSound>().bus_db();
            if green.is_none() && app.world().resource::<time_trial::Trial>().driving() {
                green = Some(ticks);
            }
            levels[usize::from(green.is_some())] = (player_bus, bus);
            for _ in blocks.len() as u64..ticks {
                let mut block = [(0., 0f32, 0); 4];
                for _ in 0..BLOCK * 2 {
                    let mut add = |k: usize, value: Option<f32>| {
                        let value = value.unwrap_or(f32::NAN);
                        let b: &mut (f64, f32, usize) = &mut block[k];
                        b.0 += f64::from(value) * f64::from(value);
                        b.1 = b.1.max(value.abs());
                        b.2 += 1;
                    };
                    add(0, engine.next());
                    for (k, source) in others.iter_mut().enumerate() {
                        add(k + 1, source.next());
                    }
                }
                blocks.push(block);
                let mut pair = [0f64; 2];
                for _ in 0..BLOCK {
                    for value in &mut pair {
                        let v = f64::from(opponent.decoder.next().unwrap_or(f32::NAN));
                        *value += v * v;
                    }
                }
                opponent_blocks.push(pair);
                if let Some(error) = engine.inner.failure()
                    && !failures.iter().any(|f: &String| f.contains("decoder failed"))
                {
                    failures.push(format!("{stem}: engine decoder failed at tick {}: {error}", blocks.len()));
                }
            }
            assert!(blocks.len() < 2000, "{stem}: no green light");
        }
        if app.world().resource::<engine_sound::EngineSound>().muted {
            failures.push(format!("{stem}: engine muted after a decoder failure"));
        }
        let green = green.unwrap_or(blocks.len() as u64) as usize;
        let second = (1. / DELTA) as usize;
        // (window, from tick, to tick, sources with their minimum RMS and
        // peak). The minima are about 10x below the levels measured on
        // Shibuya route 0 (BMW / Lacetti, F515): engine idle RMS 0.058 /
        // 0.050, revving 0.27 / 0.22, after GO 0.20 / 0.19; lights 0.055,
        // green light 0.125; tyres after GO 0.099 / 0.082.
        type Window<'a> = (&'a str, usize, usize, &'a [(usize, f64, f32)]);
        let windows: [Window; 5] = [
            ("idle", 8, idle as usize, &[(0, 5e-3, 1e-2)]),
            ("countdown_throttle", idle as usize, green, &[(0, 2e-2, 5e-2)]),
            ("countdown_lights", 0, green, &[(2, 5e-3, 3e-2)]),
            ("green_light", green, green + second / 2, &[(2, 1e-2, 3e-2)]),
            ("full_throttle", green + second / 2, blocks.len(), &[(0, 1.5e-2, 5e-2), (1, 8e-3, 4e-2)]),
        ];
        for (name, from, to, checks) in windows {
            let from = from.min(blocks.len());
            let to = to.min(blocks.len());
            for k in 0..4 {
                let (sum, peak, count) = blocks[from..to]
                    .iter()
                    .fold((0., 0f32, 0), |a, b| (a.0 + b[k].0, a.1.max(b[k].1), a.2 + b[k].2));
                let rms = (sum / count.max(1) as f64).sqrt();
                println!(
                    "race_start_audio car={stem} window={name} ticks={from}..{to} source={} rms={rms:.6} peak={peak:.6}",
                    NAMES[k]
                );
                if let Some(&(_, min_rms, min_peak)) = checks.iter().find(|c| c.0 == k)
                    && (rms < min_rms || rms.is_nan() || peak < min_peak)
                {
                    failures.push(format!(
                        "{stem}: {} silent in {name} (rms {rms} < {min_rms} or peak {peak} < {min_peak})",
                        NAMES[k]
                    ));
                }
            }
        }
        // The original's group table (Chase, PC): player Engine -14, Exhaust
        // -7, every AI voice -9 in Normal and -12 in StartLine (after its
        // 1.5 s fade, F493). Sampled on the last countdown tick and the last.
        let expected = [([-14f32, -7.], [-12f32, -12.]), ([-14., -7.], [-9., -9.])];
        for ((name, (player, ai)), (want_player, want_ai)) in
            ["countdown_end", "full_throttle_end"].iter().zip(&levels).zip(expected)
        {
            println!(
                "race_start_audio car={stem} levels={name} player_engine_db={} player_exhaust_db={} opponent_engine_db={} opponent_exhaust_db={}",
                player[0], player[1], ai[0], ai[1]
            );
            let close = |a: [f32; 2], b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05);
            if !close(*player, want_player) || !close(*ai, want_ai) {
                failures.push(format!(
                    "{stem}: {name} group levels {player:?}/{ai:?}, the table gives {want_player:?}/{want_ai:?}"
                ));
            }
        }
        // The opponent beside the player against the player's own engine, as
        // heard: each channel and the power of both (the pan keeps the power
        // of a centred voice).
        for (name, from, to) in [
            ("countdown_throttle", idle as usize, green),
            ("full_throttle", green + second / 2, blocks.len()),
        ] {
            let to = to.min(blocks.len()).min(opponent_blocks.len());
            let frames = ((to - from.min(to)) * BLOCK).max(1) as f64;
            let player: f64 = blocks[from.min(to)..to].iter().map(|b| b[0].0).sum::<f64>() / (2. * frames);
            let [left, right] = opponent_blocks[from.min(to)..to]
                .iter()
                .fold([0f64; 2], |a, b| [a[0] + b[0], a[1] + b[1]])
                .map(|s| s / frames);
            let db = |x: f64| 10. * x.max(1e-30).log10();
            let power = db((left + right) / 2.) - db(player);
            println!(
                "race_start_audio car={stem} window={name} opponent_vs_player_db power={power:.2} left={:.2} right={:.2}",
                db(left) - db(player),
                db(right) - db(player)
            );
            if !power.is_finite() || left + right <= 0. {
                failures.push(format!("{stem}: opponent engine silent in {name}"));
            }
        }
        // No contact on a solo start: the collision source stays silent.
        let collision = blocks.iter().map(|b| b[3].1).fold(0f32, f32::max);
        if collision > 1e-6 {
            failures.push(format!("{stem}: collision sound without contact, peak {collision}"));
        }
        failures
    }

    #[test]
    #[ignore = "requires purchased absolute GRID_GAME_ROOT; real car namespaces, CPU only"]
    fn purchased_mixed_model_tread_sources_do_not_leak_keys_or_readiness() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required; never skip"),
        );
        assert!(root.is_absolute() && root.is_dir());
        let models = vec![
            CarModel::default(),
            CarModel::new("bmw").unwrap(),
            CarModel::new("stk").unwrap(),
        ];
        let mut car = load(&root, &Route::default(), (&models[0], 0), "LOD0_", false, false).unwrap();
        let bare = tread_sources(
            &car,
            &Field {
                models: vec![models[0].clone()],
                car_model: vec![0],
            },
        )
        .unwrap();
        assert_eq!(bare.len(), 1);
        assert_eq!(bare[0].key, "lac_tread_tm_nm.tga");
        assert!(
            bare[0].ready(),
            "existing bare Lacetti source must remain ready"
        );
        // Reuse a real loaded Car allocation, then construct the aggregate with
        // the actual append_car producer rather than hand-authored part names.
        car.parts.clear();
        car.textures.clear();
        car.bindings.clear();
        car.low_lods.clear();
        car.reflections.clear();
        car.track = true;
        for (m, model) in models.iter().enumerate() {
            append_car(&root, "LOD0_", &mut car, Mat4::IDENTITY, model, m).unwrap();
        }
        let field = Field {
            models,
            car_model: vec![0, 1, 2, 1],
        };
        let original = tread_sources(&car, &field).unwrap();
        assert_eq!(original.len(), field.models.len()); // three models, four slots
        assert_eq!(
            original.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
            [
                "car0/lac_tread_tm_nm.tga",
                "car1/bmw_tread_tm_nm.tga",
                "car2/stk_tread_tm_nm.tga"
            ]
        );
        assert!(
            original[0].ready(),
            "existing aggregate Lacetti source must remain ready"
        );
        assert!(original.iter().all(|s| s.parts > 0 && s.texture_present));
        // Keep source admission visible; the consumer controls below require
        // the verified Lac/BMW positives and unchanged STK refusal.
        eprintln!("actual mixed-model tread sources: {original:?}");

        // These invoke both production consumers with actual Assets in a CPU
        // World. No renderer/window/plugins or copied binding formula.
        fn consume(car: &Car, field: &Field, settings: &graphics::Settings) -> App {
            let mut app = App::new();
            app.insert_resource(Assets::<Image>::default())
                .insert_resource(Assets::<StandardMaterial>::default());
            let normals = upload_tread_normals(
                car,
                field,
                settings,
                &mut app.world_mut().resource_mut::<Assets<Image>>(),
            );
            let names: std::collections::BTreeSet<_> = car
                .parts
                .iter()
                .filter(|p| {
                    tread_part_model(car.track, &p.material).is_some()
                        || p.material == "car0/Tyre Wall"
                })
                .map(|p| p.material.as_str())
                .collect();
            for name in names {
                // A ready peer's seeded handle must be cleared for an
                // unready tread, but untouched for an unrelated material.
                let mut material = StandardMaterial {
                    normal_map_texture: normals[0].clone(),
                    ..default()
                };
                bind_tread_normal(car.track, name, &normals, &mut material);
                let handle = app
                    .world_mut()
                    .resource_mut::<Assets<StandardMaterial>>()
                    .add(material);
                app.world_mut()
                    .spawn((Name::new(name.to_owned()), MeshMaterial3d(handle)));
            }
            app
        }
        fn bound(app: &mut App, name: &str) -> Option<Handle<Image>> {
            let world = app.world_mut();
            let handle = world
                .query::<(&Name, &MeshMaterial3d<StandardMaterial>)>()
                .iter(world)
                .find(|(n, _)| n.as_str() == name)
                .unwrap()
                .1
                .0
                .clone();
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&handle)
                .unwrap()
                .normal_map_texture
                .clone()
        }
        let enhanced = graphics::Settings {
            preset: graphics::Preset::Enhanced,
            tread_normals: true,
            ..default()
        };
        // Decode each own source independently: equal consumer output alone
        // could itself be the leakage bug, so cannot establish this control.
        let source_base = |key: &str| {
            let image = Image::from_buffer(
                &car.textures[key],
                bevy::image::ImageType::Extension("dds"),
                bevy::image::CompressedImageFormats::BC,
                false,
                bevy::image::ImageSampler::Default,
                RenderAssetUsages::default(),
            )
            .unwrap();
            assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
            assert_eq!((image.width(), image.height()), (512, 256));
            image.data.unwrap()[..65536].to_vec()
        };
        let source_lac_base = source_base(&original[0].key);
        let source_bmw_base = source_base(&original[1].key);
        assert_eq!(
            source_lac_base, source_bmw_base,
            "own source base maps really match"
        );
        let mut actual = consume(&car, &field, &enhanced);
        let lac = bound(&mut actual, "car0/Tyre Tread").expect("Lac source admitted");
        let bmw = bound(&mut actual, "car1/Tyre Tread").expect("BMW source admitted");
        assert_ne!(lac.id(), bmw.id());
        assert!(
            bound(&mut actual, "car2/Tyre Tread").is_none(),
            "STK source frame refusal unchanged"
        );
        assert_eq!(bound(&mut actual, "car0/Tyre Wall"), Some(lac.clone()));
        let images = actual.world().resource::<Assets<Image>>();
        assert_eq!(images.len(), 2);
        let lac_image = images.get(&lac).unwrap();
        let bmw_image = images.get(&bmw).unwrap();
        assert_eq!(
            lac_image.texture_descriptor.format,
            TextureFormat::Bc1RgbaUnorm
        );
        assert_eq!(
            bmw_image.texture_descriptor.format,
            TextureFormat::Bc1RgbaUnorm
        );
        assert_eq!((lac_image.width(), lac_image.height()), (512, 256));
        assert_eq!((bmw_image.width(), bmw_image.height()), (512, 256));
        // Actual source base maps are identical, so a byte-only positive
        // comparison could hide a cross-model leak. Distinguish below.
        assert_eq!(&lac_image.data.as_ref().unwrap()[..65536], &source_lac_base);
        assert_eq!(&bmw_image.data.as_ref().unwrap()[..65536], &source_bmw_base);
        let lac_data = lac_image.data.clone();
        let lac_mips = lac_image.texture_descriptor.mip_level_count;
        let block = [0x00, 0xf8, 0, 0, 0, 0, 0, 0]; // authored red BC1
        let sentinel = texture::Texture {
            id: b"authored-namespace-control",
            width: 4,
            height: 4,
            format: texture::Format::Bc1,
            declared_mip_levels: 1,
            base_blocks: &block,
            remaining_data: &block,
        }
        .validated_dds()
        .0;
        let saved_bmw = car
            .textures
            .insert(original[1].key.clone(), sentinel)
            .unwrap();
        let mut distinct = consume(&car, &field, &enhanced);
        let own_lac = bound(&mut distinct, "car0/Tyre Tread").unwrap();
        let own_bmw = bound(&mut distinct, "car1/Tyre Tread").unwrap();
        assert_ne!(own_lac.id(), own_bmw.id());
        let images = distinct.world().resource::<Assets<Image>>();
        assert_eq!(images.len(), 2);
        assert_eq!(images.get(&own_lac).unwrap().data, lac_data);
        assert_eq!(
            images
                .get(&own_lac)
                .unwrap()
                .texture_descriptor
                .mip_level_count,
            lac_mips
        );
        let image = images.get(&own_bmw).unwrap();
        assert_eq!((image.width(), image.height()), (4, 4));
        assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
        assert_eq!(image.texture_descriptor.mip_level_count, 2);
        assert_eq!(&image.data.as_ref().unwrap()[..8], &block);
        car.textures.insert(original[1].key.clone(), saved_bmw);
        for settings in [
            graphics::Settings {
                preset: graphics::Preset::Baseline,
                ..enhanced
            },
            graphics::Settings {
                tread_normals: false,
                ..enhanced
            },
        ] {
            let mut disabled = consume(&car, &field, &settings);
            assert_eq!(disabled.world().resource::<Assets<Image>>().len(), 0);
            for name in ["car0/Tyre Tread", "car1/Tyre Tread", "car2/Tyre Tread"] {
                assert!(bound(&mut disabled, name).is_none());
            }
        }

        // Losing only BMW's image cannot bind Lacetti's or change either peer.
        assert!(car.textures.remove(&original[1].key).is_some());
        let missing_texture = tread_sources(&car, &field).unwrap();
        assert_eq!(missing_texture[0], original[0]);
        assert_eq!(missing_texture[2], original[2]);
        let mut missing = consume(&car, &field, &enhanced);
        assert!(bound(&mut missing, "car0/Tyre Tread").is_some());
        assert!(bound(&mut missing, "car1/Tyre Tread").is_none());
        assert!(bound(&mut missing, "car2/Tyre Tread").is_none());
        assert_eq!(missing.world().resource::<Assets<Image>>().len(), 1);
        assert!(!missing_texture[1].ready());
        assert!(!missing_texture[1].texture_present);
        assert_eq!(missing_texture[1].parts, original[1].parts);
        assert_eq!(
            missing_texture[1].missing_tangents,
            original[1].missing_tangents
        );
        // Remove STK frames without assuming its original source admitted any.
        for part in car
            .parts
            .iter_mut()
            .filter(|p| tread_part_model(true, &p.material) == Some(2))
        {
            part.mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        }
        let missing_frame = tread_sources(&car, &field).unwrap();
        assert_eq!(missing_frame[0], original[0]);
        assert_eq!(missing_frame[1], missing_texture[1]);
        assert!(!missing_frame[2].ready());
        assert!(missing_frame[2].texture_present);
        assert_eq!(missing_frame[2].parts, original[2].parts);
        assert_eq!(missing_frame[2].missing_tangents, missing_frame[2].parts);
        car.parts
            .retain(|p| tread_part_model(true, &p.material) != Some(2));
        let no_parts = tread_sources(&car, &field).unwrap();
        assert_eq!(no_parts[2].parts, 0);
        assert!(!no_parts[2].ready());
        assert!(no_parts[2].texture_present); // no vacuous all() readiness
        // A car namespace outside Field is an explicit error, never model0.
        car.parts
            .iter_mut()
            .find(|p| tread_part_model(true, &p.material) == Some(0))
            .unwrap()
            .material = "car99/Tyre Tread".into();
        assert!(
            tread_sources(&car, &field)
                .unwrap_err()
                .contains("model index 99 absent")
        );
    }
}

#[cfg(test)]
mod enhanced_material_admission_tests {
    use super::*;
    fn settings() -> graphics::Settings {
        graphics::Settings {
            preset: graphics::Preset::Enhanced,
            layered_car: true,
            layered_track: true,
            ..default()
        }
    }
    fn scene() -> EnhancedMaterialContext {
        EnhancedMaterialContext { track: true, drive: true, collision: false, headless: false, reflection_calibration: false }
    }
    #[test]
    fn actual_shared_context_is_identical_for_off_and_live_without_model_or_route_inputs() {
        let mut graphics=settings();
        let ordinary=scene();
        for mode in [lamp_signals::Mode::Off,lamp_signals::Mode::Live,
            lamp_signals::Mode::Headlights,lamp_signals::Mode::Brake,lamp_signals::Mode::Reverse]
        {
            graphics.lamp_signals=mode;
            assert!(shared_source_material_scene(&graphics,ordinary));
            assert!(shared_source_material_scene(&graphics,EnhancedMaterialContext {track:false,..ordinary}));
            assert!(shared_source_material_scene(&graphics,EnhancedMaterialContext {drive:false,..ordinary}));
        }
        // BMW/Haruna and DBR/LeMans require NO special model/route/native-smoke
        // token: there is deliberately no such input to this actual predicate.
    }
    #[test]
    fn actual_shared_context_refuses_missing_capabilities_without_mutating_settings() {
        let graphics=settings();let ordinary=scene();
        assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {collision:true,..ordinary}));
        assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {headless:true,..ordinary}));
        assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {track:false,drive:false,..ordinary}));
        let mut changed=graphics;changed.layered_car=false;
        assert!(!shared_source_material_scene(&changed,ordinary));
        changed=graphics;changed.layered_track=false;
        assert!(!shared_source_material_scene(&changed,ordinary));
        changed=graphics;changed.preset=graphics::Preset::Baseline;
        assert!(!shared_source_material_scene(&changed,ordinary));
        changed=graphics;changed.track_grade=true;
        assert!(shared_source_material_scene(&changed,ordinary));
        changed=graphics;changed.paint_environment=0.5;
        assert!(!shared_source_material_scene(&changed,ordinary));
        assert!(!shared_source_material_scene(&graphics,EnhancedMaterialContext {reflection_calibration:true,..ordinary}));
        assert_eq!(graphics.preset,graphics::Preset::Enhanced);
        assert!(graphics.layered_car&&graphics.layered_track);
    }
}
