//! Performance test (AUTHORED diagnostics, P12, docs/PERFORMANCE.md "Phone
//! bisection"): presentation switches applied live from the front end's
//! Performance test screen, so one phone run can show which part of the frame
//! costs what. Every `frame_stats` line carries the active switches
//! (`perf_test=...`); with Auto cycle the switches step through [`CYCLE`]
//! every [`CYCLE_SECONDS`], so a single run gives a whole table.
//!
//! Only visibility, shadow casting (`NotShadowCaster`), the 3D camera's
//! settings (MSAA, indirect drawing, environment maps), log lines and which
//! executor runs the schedules change, never the simulation, and nothing is
//! saved: every start is the normal game.
//!
//! The mobile preset's render profile is built from the same switches
//! ([`PerfTest::base`], [`base_for`]): with `mobile::enabled()` every start
//! begins at [`Switches::MOBILE`], `lean` with single-threaded schedules
//! and no crowd coverage replay (F928, F972; owner 2026-11-25: the phone may show less detail and a worse
//! picture), and the screen's or the setting's words add to it; the word
//! `full` starts from [`Switches::NORMAL`] instead, and `main_multi` and
//! `render_multi` drop the executor switches, for A/B runs. On an Adreno GPU
//! the base also draws directly ([`PerfTest::follow_adapter`]; the word
//! `indirect` keeps the GPU-built draws). The desktop base is NORMAL, so the desktop picture is unchanged.
//! The mobile preset's upload-time mip skip follows the same rule
//! (`texture_upload::MipSkip::resolve`; `mipskip0` turns it off).
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{RenderLayers, VisibilityRange};
use bevy::light::{
    CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap, EnvironmentMapLight,
    GeneratedEnvironmentMapLight, NotShadowCaster, ShadowFilteringMethod,
};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::render::get_adreno_model;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::NoIndirectDrawing;
use bevy::ecs::schedule::{
    InternedScheduleLabel, MultiThreadedExecutor, ScheduleLabel, SingleThreadedExecutor,
};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The switches; `true` turns that part off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub shadows: bool,
    pub foliage: bool,
    pub ground: bool,
    pub effects: bool,
    pub hud: bool,
    pub samples: bool,
    pub empty: bool,
    /// 3D view rows (`render_scale`), 0 = the setting in use.
    pub render_rows: u16,
    /// Sun shadows at mobile cost: 1024 map, cascades to 60 m.
    pub light_shadows: bool,
    /// Small meshes (props, signs, foliage) stop casting shadows.
    pub small_casters: bool,
    /// Small meshes beyond `mobile::FAR_PROPS_METRES` are not drawn.
    pub far_props: bool,
    /// Size cull (`cullNNN`, docs/ANDROID_GPU.md section 10): every static
    /// mesh is drawn only within NNN times its bounding radius (at least
    /// `mobile::SIZE_CULL_MIN_METRES`), so the far, small-on-screen part of
    /// a heavy view goes. 0 = off. Car parts never get a range.
    pub cull_factor: u16,
    /// The 3D camera renders without MSAA.
    pub msaa_off: bool,
    /// The cockpit's rear-view mirror stops updating (head-cam only).
    pub mirror: bool,
    /// Mirror-only size cull (`mirror_cullNNN`): the mirror camera skips
    /// every static mesh farther than NNN times its bounding radius; the
    /// driving view keeps it. 0 = off.
    pub mirror_cull: u16,
    /// Mirror visibility distance in metres (`mirror_farNNN`) instead of the
    /// original's 500 m. 0 = the original.
    pub mirror_far: u16,
    /// The mirror renders on every Nth frame (`mirror_everyN`) instead of the
    /// `Mirror` resource's interval. 0 = the resource's.
    pub mirror_every: u8,
    /// The 3D camera renders with 2x MSAA (`msaa_off` wins).
    pub msaa2: bool,
    /// The 3D camera draws without GPU-built indirect draws
    /// (`NoIndirectDrawing`, docs/ANDROID_GPU.md).
    pub no_indirect: bool,
    /// The cars' reflection overlays are hidden and the dynamic cube draws
    /// no faces.
    pub reflections: bool,
    /// Direct and environment light off: every light is hidden and the 3D
    /// camera's environment maps are removed, so the PBR fragment skips the
    /// light loops, shadow lookups and cube samples. The opaque pass then
    /// shows what the rest of the fragment work, the geometry and the
    /// render targets cost (docs/ANDROID_GPU.md).
    pub lighting: bool,
    /// The main world's update schedules ([`main_schedules`]) run on one
    /// thread; parallel queries inside systems still use the compute pool (F915).
    pub main_single: bool,
    /// The render world's schedules ([`render_schedules`]) run on one thread.
    pub render_single: bool,
    /// The 3D cameras filter shadows with one hardware 2x2 compare
    /// (`ShadowFilteringMethod::Hardware2x2`) instead of the Gaussian kernel.
    pub hard_shadows: bool,
    /// Point and spot lights are hidden (the sun and the sky light stay), so
    /// the clustered light loop finds no lights.
    pub local_lights: bool,
    /// The 3D cameras' environment maps (the sky or scene cube every PBR
    /// fragment samples) are removed; the lights stay. With `reflections`
    /// this is the `no_reflections` word: no cube is drawn or sampled.
    pub env_maps: bool,
    /// The hard shadow cut: like `light_shadows` with a 256 map and the
    /// cascades within 25 m (wins over `light_shadows`; set it before the
    /// cut starts, the two do not swap while one is active).
    pub tiny_shadows: bool,
    /// The 3D cameras draw without tonemapping and deband dithering
    /// (`Tonemapping::None`, `DebandDither::Disabled`): the baseline view
    /// tonemaps inside every PBR fragment with a 3D LUT sample (TonyMcMapface),
    /// so this shows that sample's cost. Colours change (docs/ANDROID_GPU.md
    /// section 10).
    pub tonemap: bool,
    /// Android ADPF performance hints (`adpf.rs`): a hint session for the
    /// game's threads reports each frame's work against the frame budget, so
    /// the CPU and, from API 35, the GPU governor see the missed budget
    /// (docs/ANDROID_GPU.md section 10). No effect elsewhere.
    pub adpf: bool,
    /// The spectators' two-lane coverage replay (`crowd_pairs.rs`) is
    /// skipped. Without MSAA it draws the opaque and cutout phases twice more
    /// and adds two full-screen resolves: on the phone 51-57 against 22-24
    /// GPU ms per frame (F1389); the
    /// crowd cards then keep one sample's edges. With MSAA on the replay does
    /// not run anyway.
    pub no_crowd_pairs: bool,
}

impl Switches {
    /// Turns on every switch `other` has on (a word such as `lean` adds to the others).
    pub fn add(&mut self, other: Self) {
        self.shadows |= other.shadows;
        self.foliage |= other.foliage;
        self.ground |= other.ground;
        self.effects |= other.effects;
        self.hud |= other.hud;
        self.samples |= other.samples;
        self.empty |= other.empty;
        self.light_shadows |= other.light_shadows;
        self.small_casters |= other.small_casters;
        self.far_props |= other.far_props;
        self.msaa_off |= other.msaa_off;
        self.mirror |= other.mirror;
        self.msaa2 |= other.msaa2;
        self.no_indirect |= other.no_indirect;
        self.reflections |= other.reflections;
        self.lighting |= other.lighting;
        self.main_single |= other.main_single;
        self.render_single |= other.render_single;
        self.hard_shadows |= other.hard_shadows;
        self.local_lights |= other.local_lights;
        self.env_maps |= other.env_maps;
        self.tiny_shadows |= other.tiny_shadows;
        self.tonemap |= other.tonemap;
        self.adpf |= other.adpf;
        self.no_crowd_pairs |= other.no_crowd_pairs;
        if other.render_rows != 0 {
            self.render_rows = other.render_rows;
        }
        if other.cull_factor != 0 {
            self.cull_factor = match self.cull_factor {
                0 => other.cull_factor,
                mine => mine.min(other.cull_factor),
            };
        }
        // The stronger cut wins: the smaller factor or distance, the longer interval.
        let stronger = |mine: u16, theirs: u16| match (mine, theirs) {
            (0, t) => t,
            (m, 0) => m,
            (m, t) => m.min(t),
        };
        self.mirror_cull = stronger(self.mirror_cull, other.mirror_cull);
        self.mirror_far = stronger(self.mirror_far, other.mirror_far);
        self.mirror_every = self.mirror_every.max(other.mirror_every);
    }
    pub const NORMAL: Self = Self {
        shadows: false,
        foliage: false,
        ground: false,
        effects: false,
        hud: false,
        samples: false,
        empty: false,
        render_rows: 0,
        light_shadows: false,
        small_casters: false,
        far_props: false,
        cull_factor: 0,
        msaa_off: false,
        mirror: false,
        mirror_cull: 0,
        mirror_far: 0,
        mirror_every: 0,
        msaa2: false,
        no_indirect: false,
        reflections: false,
        lighting: false,
        main_single: false,
        render_single: false,
        hard_shadows: false,
        local_lights: false,
        env_maps: false,
        tiny_shadows: false,
        tonemap: false,
        adpf: false,
        no_crowd_pairs: false,
    };
    /// `no_reflections`: what every reflection costs, apart from the other
    /// cuts: no car overlay, no dynamic cube face, no camera environment map.
    pub const NO_REFLECTIONS: Self = Self { reflections: true, env_maps: true, ..Self::NORMAL };
    /// `lean`: every cheaper path at once, the ceiling of the mobile cuts
    /// (docs/ANDROID_GPU.md section 7): no MSAA, a 256 sun shadow map within
    /// 25 m with a 2x2 filter, small props cast no shadows and end at the far-prop range,
    /// no car reflection overlays, no point or spot lights.
    pub const LEAN: Self = Self {
        msaa_off: true,
        light_shadows: true,
        small_casters: true,
        far_props: true,
        reflections: true,
        hard_shadows: true,
        local_lights: true,
        tiny_shadows: true,
        ..Self::NORMAL
    };
    /// The mobile preset's base: [`Switches::LEAN`] with the main and the
    /// render world's schedules on one thread each (phone pair p5, F972:
    /// FPS median 39 -> 42, p10 32 -> 38, main 22.3 -> 20.6 ms, render
    /// 21.9 -> 19.1 ms, docs/ANDROID_CPU.md 5). The words `main_multi` and
    /// `render_multi` give a schedule its multi-threaded executor back.
    /// It also skips the crowd coverage replay (`no_crowd_pairs`; the word
    /// `crowd_pairs` gives it back).
    pub const MOBILE: Self =
        Self { main_single: true, render_single: true, no_crowd_pairs: true, ..Self::LEAN };
    pub const ALL_OFF: Self = Self {
        shadows: true,
        foliage: true,
        ground: true,
        effects: true,
        hud: true,
        samples: true,
        ..Self::NORMAL
    };

    /// `frame_stats` label: the parts turned off, or `normal`.
    pub fn label(&self) -> String {
        let names = [
            (self.shadows, "shadows"),
            (self.foliage, "foliage"),
            (self.ground, "ground"),
            (self.effects, "effects"),
            (self.hud, "hud"),
            (self.samples, "samples"),
            (self.empty, "empty_scene"),
            (self.mirror, "mirror"),
            (self.reflections, "reflections"),
            (self.lighting, "lighting"),
            (self.local_lights, "local_lights"),
            (self.env_maps, "env_maps"),
            (self.tonemap, "tonemap"),
        ];
        let off: Vec<&str> = names.iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
        let mut cheaper: Vec<String> = Vec::new();
        if self.render_rows > 0 {
            cheaper.push(format!("render{}", self.render_rows));
        }
        if self.cull_factor > 0 {
            cheaper.push(format!("cull{}", self.cull_factor));
        }
        if self.mirror_cull > 0 {
            cheaper.push(format!("mirror_cull{}", self.mirror_cull));
        }
        if self.mirror_far > 0 {
            cheaper.push(format!("mirror_far{}", self.mirror_far));
        }
        if self.mirror_every > 1 {
            cheaper.push(format!("mirror_every{}", self.mirror_every));
        }
        for (on, name) in [
            (self.light_shadows, "light_shadows"),
            (self.small_casters, "no_small_casters"),
            (self.far_props, "far_props"),
            (self.msaa_off, "msaa_off"),
            (self.msaa2, "msaa2"),
            (self.no_indirect, "no_indirect"),
            (self.hard_shadows, "hard_shadows"),
            (self.tiny_shadows, "tiny_shadows"),
            (self.adpf, "adpf"),
            (self.no_crowd_pairs, "no_crowd_pairs"),
            (self.main_single, "main_single"),
            (self.render_single, "render_single"),
        ] {
            if on {
                cheaper.push(name.into());
            }
        }
        let mut parts = Vec::new();
        if !off.is_empty() {
            parts.push(format!("off:{}", off.join("+")));
        }
        if !cheaper.is_empty() {
            parts.push(format!("mobile:{}", cheaper.join("+")));
        }
        if parts.is_empty() { "normal".into() } else { parts.join(",") }
    }
}

/// Auto cycle order (docs/ANDROID_GPU.md section 7): the normal frame, each
/// drawn part alone, all of them, the car alone, then the GPU variants: 720
/// rows (F555's phone height), no MSAA, 2x MSAA, no indirect draws, no car
/// reflections, no lighting, the cars alone without lighting, and the normal
/// frame again, so a drift between the first and last steps shows heat. Only
/// switches that can change GPU time are here; Sample logging, the mirror (no
/// mirror in the chase view) and the executors stay screen-only (F915/F925).
/// 16 steps of [`CYCLE_SECONDS`] take 5 min 20 s.
pub const CYCLE: [Switches; 16] = {
    const N: Switches = Switches::NORMAL;
    [
        N,
        Switches { shadows: true, ..N },
        Switches { foliage: true, ..N },
        Switches { ground: true, ..N },
        Switches { effects: true, ..N },
        Switches { hud: true, ..N },
        Switches::ALL_OFF,
        Switches { empty: true, ..Switches::ALL_OFF },
        Switches { render_rows: 720, ..N },
        Switches { msaa_off: true, ..N },
        Switches { msaa2: true, ..N },
        Switches { no_indirect: true, ..N },
        Switches { reflections: true, ..N },
        Switches { lighting: true, ..N },
        Switches { lighting: true, empty: true, ..Switches::ALL_OFF },
        N,
    ]
};
/// Seconds per Auto cycle step: long enough for a phone's GPU clock and the
/// dynamic resolution to settle (owner, 2026-11-25: 20-30 s).
pub const CYCLE_SECONDS: f32 = 20.;

/// The switches every start begins from: [`Switches::MOBILE`] with the
/// mobile preset (the phone's render profile), else [`Switches::NORMAL`].
pub fn base_for(mobile: bool) -> Switches {
    if mobile { Switches::MOBILE } else { Switches::NORMAL }
}

/// Live state, changed by the front end's Performance test screen.
#[derive(Resource, Debug, Default)]
pub struct PerfTest {
    /// The platform's render profile ([`base_for`]); `full` resets it.
    pub base: Switches,
    /// The base takes `no_indirect` once the GPU turns out to be an Adreno.
    pub direct_on_adreno: bool,
    /// The screen's, the setting's or the Auto cycle's switches, added to `base`.
    pub switches: Switches,
    pub auto: bool,
    running: bool,
    step: usize,
    timer: f32,
    applied: Option<Switches>,
    frames: u32,
}

static LABEL: Mutex<Option<String>> = Mutex::new(None);
static QUIET_SAMPLES: AtomicBool = AtomicBool::new(false);

impl PerfTest {
    /// What is in effect: [`PerfTest::base`] plus [`PerfTest::switches`].
    pub fn active(&self) -> Switches {
        let mut s = self.base;
        s.add(self.switches);
        s
    }

    /// Row 912: the phone's 3D camera draws directly on an Adreno GPU. On the
    /// Adreno 740 that saves 0.6 to 0.7 ms of GPU time a frame; other phone
    /// GPUs keep the GPU-built indirect draws, because nobody has measured them.
    fn follow_adapter(&mut self, adreno: bool) {
        self.base.no_indirect |= self.direct_on_adreno && adreno;
    }

    /// The phone's base cuts the sun's shadows to a 256 map within 25 m. That
    /// is its default, not a limit: a level the player chose keeps its own map
    /// size and reach. The words `light_shadows` and `tiny_shadows` still cut.
    fn follow_shadow_choice(&mut self, chosen: bool) {
        if chosen && (self.base.light_shadows || self.base.tiny_shadows) {
            (self.base.light_shadows, self.base.tiny_shadows) = (false, false);
            log_line!("perf_test version=1 event=shadows cut=false reason=chosen");
        }
    }
}

fn follow_adapter(mut test: ResMut<PerfTest>, info: Option<Res<RenderAdapterInfo>>) {
    test.follow_adapter(info.is_some_and(|info| get_adreno_model(&info).is_some()));
}

/// ` perf_test=...` for `frame_stats`, empty while everything is normal.
pub fn stats_suffix() -> String {
    LABEL
        .lock()
        .ok()
        .and_then(|l| l.clone())
        .map_or_else(String::new, |l| format!(" perf_test={l}"))
}

fn follow_shadow_choice(mut test: ResMut<PerfTest>, graphics: Option<Res<crate::graphics::Settings>>) {
    test.follow_shadow_choice(graphics.is_some_and(|g| g.shadow_chosen));
}

/// Periodic `drive_*_sample` lines are skipped (Sample logging off).
pub fn quiet_samples() -> bool {
    QUIET_SAMPLES.load(Ordering::Relaxed)
}

pub fn install(app: &mut App) {
    crate::hide_materials::install(app);
    crate::slow_stretch::install(app);
    let mobile = crate::mobile::enabled();
    let mut test = PerfTest { base: base_for(mobile), direct_on_adreno: mobile, ..default() };
    // Diagnostics `perf_test` (settings) or GRID_PERF_TEST: auto, or the
    // parts to turn off, e.g. shadows,foliage (names as in the label). The
    // phone has no environment, so tools/android_bench.ps1 uses the setting.
    if let Some(value) = crate::settings::diagnostics().perf_test.clone() {
        apply_words(&mut test, &value);
    } else if cfg!(target_os = "macos") && crate::dev::var("GRID_FIXED_SERIAL").as_deref() != Ok("0") {
        // G493. Extraction holds both worlds. Avoid dispatching its short
        // systems between workers at this barrier on Apple silicon.
        if cfg!(target_arch = "aarch64")
            && crate::dev::var("GRID_FRAME_SERIAL").as_deref() != Ok("0")
            && crate::dev::var("GRID_EXTRACT_SERIAL").as_deref() != Ok("0")
            && let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp)
            && let Some(schedule) = render.get_schedule_mut(bevy::render::ExtractSchedule)
        {
            serial_extraction(schedule);
            log_line!("extract_executor serial=true");
        }
        // Run after all race plugins have installed their systems. Explicit
        // perf_test configurations retain their own executor policy.
        app.add_systems(PreStartup, |mut schedules: ResMut<Schedules>| {
            // Avoid handing short systems between workers. Parallel queries
            // inside those systems and the separate render world stay active.
            let frames = crate::dev::var("GRID_FRAME_SERIAL").as_deref() != Ok("0");
            let count = serial_race_schedules(&mut schedules, frames);
            log_line!("fixed_executor serial=true schedules={count} frame_updates={frames}");
        });
    }
    app.insert_resource(test)
        .add_systems(Startup, (follow_adapter, follow_shadow_choice))
        .add_systems(Last, (cycle, apply, main_executors).chain())
        .add_systems(Last, (churn, material_churn));
    // Routes without mapped ornaments never add their material plugin.
    app.add_message::<AssetEvent<crate::mapped_ornament::MappedMaterial>>();
    if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render.add_systems(bevy::render::ExtractSchedule, render_executors);
    }
}

/// Applies the `perf_test` words (diagnostics setting or GRID_PERF_TEST):
/// auto, or the parts to turn off, e.g. shadows,foliage (names as in the label).
pub fn apply_words(test: &mut PerfTest, value: &str) {
    for part in value.split(',').map(str::trim) {
        let s = &mut test.switches;
        match part {
            "auto" => test.auto = true,
            "full" => (test.base, test.direct_on_adreno) = (Switches::NORMAL, false),
            // The off arms of the mobile base's executor switches (F972).
            "main_multi" => test.base.main_single = false,
            "render_multi" => test.base.render_single = false,
            // The mobile base's crowd coverage replay back on (phone A/B).
            "crowd_pairs" => test.base.no_crowd_pairs = false,
            // The GPU-built indirect draws back on an Adreno phone (row 912).
            "indirect" => test.direct_on_adreno = false,
            "shadows" => s.shadows = true,
            "foliage" => s.foliage = true,
            "ground" => s.ground = true,
            "effects" => s.effects = true,
            "hud" => s.hud = true,
            "samples" => s.samples = true,
            "empty_scene" | "empty" => s.empty = true,
            "light_shadows" => s.light_shadows = true,
            "no_small_casters" => s.small_casters = true,
            "far_props" => s.far_props = true,
            "msaa_off" => s.msaa_off = true,
            "mirror" => s.mirror = true,
            "msaa2" => s.msaa2 = true,
            "no_indirect" => s.no_indirect = true,
            "reflections" => s.reflections = true,
            "lighting" => s.lighting = true,
            "main_single" => s.main_single = true,
            "render_single" => s.render_single = true,
            "hard_shadows" => s.hard_shadows = true,
            "local_lights" => s.local_lights = true,
            "env_maps" => s.env_maps = true,
            "tiny_shadows" => s.tiny_shadows = true,
            "tonemap" => s.tonemap = true,
            "adpf" => s.adpf = true,
            "no_crowd_pairs" => s.no_crowd_pairs = true,
            // CPU placement words (cpu_place.rs reads them itself).
            w if crate::cpu_place::is_word(w) => {}
            "lean" => s.add(Switches::LEAN),
            "no_reflections" => s.add(Switches::NO_REFLECTIONS),
            rows if rows.starts_with("render") => {
                s.render_rows = rows[6..].parse().unwrap_or(0);
            }
            m if m.starts_with("mirror_cull") => s.mirror_cull = m[11..].parse().unwrap_or(0),
            m if m.starts_with("mirror_far") => s.mirror_far = m[10..].parse().unwrap_or(0),
            m if m.starts_with("mirror_every") => s.mirror_every = m[12..].parse().unwrap_or(0),
            cull if cull.starts_with("cull") => {
                s.cull_factor = cull[4..].parse().unwrap_or(0);
            }
            // Read at upload time by `texture_upload::mip_skip`.
            skip if skip.starts_with("mipskip") => {}
            _ => warn!("GRID_PERF_TEST: unknown part {part:?}"),
        }
    }
}

/// Main-world schedules `main_single` switches. Bevy gives each the
/// multi-threaded executor; `Main`, `FixedMain` and `RunFixedMainLoop` are
/// single-threaded already, and `Last`, where the switch runs, keeps its own.
fn main_schedules() -> [InternedScheduleLabel; 9] {
    [
        First.intern(),
        PreUpdate.intern(),
        FixedFirst.intern(),
        FixedPreUpdate.intern(),
        FixedUpdate.intern(),
        FixedPostUpdate.intern(),
        FixedLast.intern(),
        Update.intern(),
        PostUpdate.intern(),
    ]
}

/// Bevy stores the final flush policy on the executor. Preserve ExtractPlugin's
/// deferred commands until RenderSystems::ExtractCommands on the render thread.
fn serial_extraction(schedule: &mut Schedule) {
    schedule.set_executor(SingleThreadedExecutor::new()).set_apply_final_deferred(false);
}

/// Short dependent fixed systems can cost more to hand to workers than to
/// execute locally. Parallel queries and the simulation's own pool stay active.
/// Keep the fixed-only policy available for comparisons.
fn serial_race_schedules(schedules: &mut Schedules, frames: bool) -> usize {
    if frames {
        return set_executors(schedules, &main_schedules(), true);
    }
    let labels = [
        FixedFirst.intern(),
        FixedPreUpdate.intern(),
        FixedUpdate.intern(),
        FixedPostUpdate.intern(),
        FixedLast.intern(),
    ];
    set_executors(schedules, &labels, true)
}

/// Render-world schedules `render_single` switches (multi-threaded in Bevy;
/// `ExtractSchedule`, where the switch runs, keeps its own executor).
fn render_schedules() -> [InternedScheduleLabel; 4] {
    [
        bevy::render::Render.intern(),
        bevy::render::renderer::RenderGraph.intern(),
        bevy::core_pipeline::Core3d.intern(),
        bevy::core_pipeline::Core2d.intern(),
    ]
}

/// Gives each schedule in `labels` that exists the single- or the
/// multi-threaded executor; returns how many it changed.
fn set_executors(schedules: &mut Schedules, labels: &[InternedScheduleLabel], single: bool) -> usize {
    let mut changed = 0;
    for &label in labels {
        // The shared view encoder (CAR_REFLECTIONS 4.7) keeps the core
        // schedules single-threaded: it needs the systems' apply order.
        let core = label == bevy::core_pipeline::Core3d.intern() || label == bevy::core_pipeline::Core2d.intern();
        // The normal Render executor routes non-Send surface creation to
        // the main thread. A single-threaded executor would run it on the
        // render thread and panic on NSView access. Leave both arms alone.
        if cfg!(target_os = "macos") && label == bevy::render::Render.intern() {
            continue;
        }
        if !single && core && bevy::render::renderer::view_encoder_enabled() {
            continue;
        }
        if let Some(schedule) = schedules.get_mut(label) {
            if single {
                schedule.set_executor(SingleThreadedExecutor::new());
            } else {
                schedule.set_executor(MultiThreadedExecutor::new());
            }
            changed += 1;
        }
    }
    changed
}

/// `main_single`: a running schedule is out of `Schedules`, so this runs in
/// `Last` and changes the others for the next frame, only when the switch changes.
fn main_executors(world: &mut World, mut applied: Local<bool>) {
    let single = world.get_resource::<PerfTest>().is_some_and(|t| t.active().main_single);
    if single == *applied {
        return;
    }
    *applied = single;
    let changed = set_executors(&mut world.resource_mut::<Schedules>(), &main_schedules(), single);
    log_line!("perf_test version=1 event=executor world=main single={single} schedules={changed}");
}

/// `render_single`: runs in the render world's `ExtractSchedule`, while its
/// render schedules are idle, and reads the switch from the main world.
fn render_executors(world: &mut World, mut applied: Local<bool>) {
    let single = world
        .get_resource::<bevy::render::MainWorld>()
        .and_then(|main| main.get_resource::<PerfTest>())
        .is_some_and(|t| t.active().render_single);
    if single == *applied {
        return;
    }
    *applied = single;
    let changed = set_executors(&mut world.resource_mut::<Schedules>(), &render_schedules(), single);
    log_line!("perf_test version=1 event=executor world=render single={single} schedules={changed}");
}

/// Seconds per `asset_churn` line.
const CHURN_SECONDS: f32 = 10.;

#[derive(Default)]
struct Churn {
    elapsed: f32,
    frames: u32,
    /// Added, modified, removed.
    images: [u32; 3],
    meshes: [u32; 3],
    modified_images: HashMap<AssetId<Image>, u32>,
    modified_meshes: HashMap<AssetId<Mesh>, u32>,
}

fn count<A: Asset>(
    events: &mut MessageReader<AssetEvent<A>>,
    totals: &mut [u32; 3],
    modified: &mut HashMap<AssetId<A>, u32>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Added { .. } => totals[0] += 1,
            AssetEvent::Modified { id } => {
                totals[1] += 1;
                *modified.entry(*id).or_default() += 1;
            }
            AssetEvent::Removed { .. } => totals[2] += 1,
            _ => {}
        }
    }
}

/// `asset_churn` every [`CHURN_SECONDS`]: Image and Mesh assets added,
/// modified and removed per frame, and the most modified ones (meshes named
/// by an entity that draws them). Every change is prepared again on the
/// render thread, so steady churn is per-frame upload cost.
fn churn(
    mut state: Local<Churn>,
    time: Res<Time<Real>>,
    mut image_events: MessageReader<AssetEvent<Image>>,
    mut mesh_events: MessageReader<AssetEvent<Mesh>>,
    images: Res<Assets<Image>>,
    drawn: Query<(&Mesh3d, Option<&Name>, Option<&ChildOf>)>,
    names: Query<&Name>,
) {
    let s = &mut *state;
    count(&mut image_events, &mut s.images, &mut s.modified_images);
    count(&mut mesh_events, &mut s.meshes, &mut s.modified_meshes);
    s.frames += 1;
    s.elapsed += time.delta_secs();
    if s.elapsed < CHURN_SECONDS {
        return;
    }
    let frames = s.frames.max(1) as f32;
    let per = |n: u32| n as f32 / frames;
    let mut top_meshes: Vec<_> = s.modified_meshes.drain().collect();
    top_meshes.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let meshes: Vec<String> = top_meshes
        .iter()
        .take(6)
        .map(|(id, n)| {
            let name = drawn
                .iter()
                .find(|(m, ..)| m.0.id() == *id)
                .map(|(_, name, parent)| {
                    name.map(|n| n.as_str().to_owned())
                        .or_else(|| {
                            parent
                                .and_then(|p| names.get(p.parent()).ok())
                                .map(|n| format!("child_of_{}", n.as_str()))
                        })
                        .unwrap_or_else(|| "unnamed".into())
                })
                .unwrap_or_else(|| "not_drawn".into());
            format!("{:.2}:{}", per(*n), name.replace(' ', "_"))
        })
        .collect();
    let mut top_images: Vec<_> = s.modified_images.drain().collect();
    top_images.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let image_list: Vec<String> = top_images
        .iter()
        .take(6)
        .map(|(id, n)| {
            let size = images.get(*id).map_or("gone".into(), |i| {
                format!("{}x{}:{:?}", i.width(), i.height(), i.texture_descriptor.format)
            });
            format!("{:.2}:{size}", per(*n))
        })
        .collect();
    let list = |v: Vec<String>| if v.is_empty() { "-".into() } else { v.join(",") };
    log_line!(
        "asset_churn version=1 seconds={:.1} frames={} image_added={:.2} image_modified={:.2} image_removed={:.2} mesh_added={:.2} mesh_modified={:.2} mesh_removed={:.2} top_meshes={} top_images={}{}",
        s.elapsed,
        s.frames,
        per(s.images[0]),
        per(s.images[1]),
        per(s.images[2]),
        per(s.meshes[0]),
        per(s.meshes[1]),
        per(s.meshes[2]),
        list(meshes),
        list(image_list),
        stats_suffix()
    );
    *s = Churn::default();
}

#[derive(Default)]
struct MaterialChurn {
    elapsed: f32,
    frames: u32,
    standard: [u32; 3],
    mapped: [u32; 3],
    marked: u32,
    modified_standard: HashMap<AssetId<StandardMaterial>, u32>,
    modified_mapped: HashMap<AssetId<crate::mapped_ornament::MappedMaterial>, u32>,
}

/// `material_churn` every [`CHURN_SECONDS`]: StandardMaterial and mapped
/// ornament materials modified per frame, the distinct materials behind them,
/// and the entities whose `Mesh3d` was marked changed (spawns included).
/// Each modified material is prepared again on the render thread, and Bevy
/// marks every mesh that draws it, so its instances are extracted again.
fn material_churn(
    mut state: Local<MaterialChurn>,
    time: Res<Time<Real>>,
    mut standard: MessageReader<AssetEvent<StandardMaterial>>,
    mut mapped: MessageReader<AssetEvent<crate::mapped_ornament::MappedMaterial>>,
    marked: Query<(), Changed<Mesh3d>>,
) {
    let s = &mut *state;
    count(&mut standard, &mut s.standard, &mut s.modified_standard);
    count(&mut mapped, &mut s.mapped, &mut s.modified_mapped);
    s.marked += marked.iter().count() as u32;
    s.frames += 1;
    s.elapsed += time.delta_secs();
    if s.elapsed < CHURN_SECONDS {
        return;
    }
    let per = |n: u32| n as f32 / s.frames.max(1) as f32;
    log_line!(
        "material_churn version=1 seconds={:.1} frames={} standard_modified={:.2} standard_distinct={} mapped_modified={:.2} mapped_distinct={} marked_meshes={:.2}{}",
        s.elapsed,
        s.frames,
        per(s.standard[1]),
        s.modified_standard.len(),
        per(s.mapped[1]),
        s.modified_mapped.len(),
        per(s.marked),
        stats_suffix()
    );
    *s = MaterialChurn::default();
}

fn cycle(mut test: ResMut<PerfTest>, time: Res<Time<Real>>, race: Option<Res<crate::Driving>>) {
    if !test.auto {
        test.running = false;
        return;
    }
    // In a race the cycle starts once the simulation runs, so loading and the
    // Race Options screen do not fill the first step, and it holds while paused.
    if race.is_some_and(|d| d.paused || d.runtime.ticks == 0) {
        return;
    }
    if test.running {
        test.timer += time.delta_secs();
        if test.timer < CYCLE_SECONDS {
            return;
        }
        test.step = (test.step + 1) % CYCLE.len();
    } else {
        test.running = true;
        test.step = 0;
    }
    test.timer = 0.;
    test.switches = CYCLE[test.step];
    log_line!(
        "perf_test version=1 event=step step={} of={} switches={}",
        test.step + 1,
        CYCLE.len(),
        test.switches.label()
    );
}

type Hidden = HashMap<Entity, Visibility>;

/// What the mobile-cost switches changed, to restore it exactly.
#[derive(Default)]
struct Restore {
    /// Entities given `NotShadowCaster` here.
    no_casters: HashSet<Entity>,
    /// Entities given a `VisibilityRange` here, with the range given.
    ranged: HashMap<Entity, VisibilityRange>,
    /// The render height before `render_rows`.
    height: Option<crate::render_scale::RenderHeight>,
    /// The 3D camera's MSAA before `msaa_off` or `msaa2`.
    msaa: Option<Msaa>,
    /// Cameras given `NoIndirectDrawing` here.
    no_indirect: HashSet<Entity>,
    /// The environment maps `lighting` or `env_maps` removed from the 3D cameras.
    environment: HashMap<Entity, (Option<EnvironmentMapLight>, Option<GeneratedEnvironmentMapLight>)>,
    /// Shadow map size and cascades before `light_shadows`.
    shadows: Option<(usize, Vec<(Entity, CascadeShadowConfig)>)>,
    /// Shadow filters `hard_shadows` replaced, per camera.
    filters: HashMap<Entity, Option<ShadowFilteringMethod>>,
    /// Tonemapping and dithering `tonemap` replaced, per camera.
    tonemap: HashMap<Entity, (Tonemapping, Option<DebandDither>)>,
}

/// Marks a mesh of a car, the player's or an opponent's: its own part, a
/// merged batch or a shadow body. The static-prop cuts of [`apply`] leave
/// these alone: `car_batch` refuses a part with a range or a removed shadow
/// that it did not set itself, and then no car is batched or shows its
/// low-detail levels (backlog row 355).
type CarMesh = Or<(
    With<crate::MovingPart>,
    With<crate::OpponentPart>,
    With<crate::car_batch::Batch>,
    With<crate::car_batch::ShadowBody>,
)>;

/// The view settings the mobile-cost switches change.
#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
struct View<'w, 's> {
    scale: Option<ResMut<'w, crate::render_scale::RenderScale>>,
    shadow_map: Option<ResMut<'w, DirectionalLightShadowMap>>,
    cascades: Query<'w, 's, (Entity, &'static mut CascadeShadowConfig)>,
    cameras: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Msaa,
            Has<NoIndirectDrawing>,
            Option<&'static EnvironmentMapLight>,
            Option<&'static GeneratedEnvironmentMapLight>,
            Option<&'static ShadowFilteringMethod>,
        ),
        With<crate::ViewerCamera>,
    >,
    /// The 3D cameras' display transform, for `tonemap`.
    grade: Query<
        'w,
        's,
        (Entity, &'static mut Tonemapping, Option<&'static mut DebandDither>),
        With<crate::ViewerCamera>,
    >,
    /// Point and spot lights, for `local_lights`.
    local: Query<'w, 's, Entity, Or<(With<PointLight>, With<SpotLight>)>>,
    /// Every light, for `lighting`.
    lights: Query<'w, 's, Entity, Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>>,
    /// The cars' reflection overlays, for `reflections`.
    overlays: Query<'w, 's, Entity, With<crate::car_reflection_overlay::OverlayOf>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply(
    mut test: ResMut<PerfTest>,
    mut hidden: Local<Hidden>,
    mut commands: Commands,
    mut restore: Local<Restore>,
    all_meshes: Query<
        (
            Entity,
            Option<&Aabb>,
            &GlobalTransform,
            Has<NotShadowCaster>,
            Has<VisibilityRange>,
        ),
        (With<Mesh3d>, Without<RenderLayers>),
    >,
    cars: Query<(), CarMesh>,
    mut view: View,
    osd: Option<ResMut<crate::osd_scene::Osd>>,
    mut visible: Query<&mut Visibility>,
    foliage: Query<Entity, With<crate::source_trees::Facing>>,
    named: Query<(Entity, &Name), With<Mesh3d>>,
    meshes: Query<Entity, (With<Mesh3d>, Without<crate::MovingPart>)>,
    hud: Query<Entity, Or<(With<crate::race_hud::Part>, With<crate::damage_hud::DamagePanel>)>>,
    smoke: Option<Res<crate::tyre_smoke::TyreSmoke>>,
    handles: Query<(Entity, &Mesh3d)>,
) {
    let s = test.active();
    test.frames += 1;
    crate::crowd_pairs::SKIP.store(s.no_crowd_pairs, std::sync::atomic::Ordering::Relaxed);
    // New entities (a lost wheel, late assets) follow the switches too.
    if test.applied == Some(s) && !test.frames.is_multiple_of(60) {
        return;
    }
    let first = test.applied != Some(s);
    test.applied = Some(s);
    // Shadows: every mesh (or every small static one) stops casting; the
    // lights keep their shadow maps (toggling `shadow_maps_enabled` at run
    // time panics in Bevy 0.19.1's cascade lookup). Far props get a
    // `VisibilityRange`. Only what was added here is removed again.
    let r = &mut *restore;
    let mut small_count = 0;
    for (entity, aabb, transform, no_cast, ranged) in &all_meshes {
        let car = cars.contains(entity);
        let is_small = !car && aabb.is_some_and(|a| crate::mobile::small(a, transform));
        small_count += usize::from(is_small);
        let want_no_cast = s.shadows || (s.small_casters && is_small);
        if want_no_cast && !no_cast {
            commands.entity(entity).insert(NotShadowCaster);
            r.no_casters.insert(entity);
        } else if !want_no_cast && r.no_casters.remove(&entity) {
            commands.entity(entity).remove::<NotShadowCaster>();
        }
        let want_range = crate::mobile::static_range(
            !car && s.far_props && is_small,
            if car { 0 } else { s.cull_factor },
            aabb.map(|a| crate::mobile::radius(a, transform)),
        );
        match want_range {
            // A range set elsewhere stays.
            Some(_) if ranged && !r.ranged.contains_key(&entity) => {}
            Some(range) => {
                if r.ranged.get(&entity) != Some(&range) {
                    commands.entity(entity).insert(range.clone());
                    r.ranged.insert(entity, range);
                }
            }
            None => {
                if r.ranged.remove(&entity).is_some() {
                    commands.entity(entity).remove::<VisibilityRange>();
                }
            }
        }
    }
    let want_msaa = if s.msaa_off {
        Some(Msaa::Off)
    } else if s.msaa2 {
        Some(Msaa::Sample2)
    } else {
        None
    };
    for (entity, mut m, indirect_off, environment, generated, filter) in &mut view.cameras {
        if s.hard_shadows && filter != Some(&ShadowFilteringMethod::Hardware2x2) {
            r.filters.entry(entity).or_insert(filter.copied());
            commands.entity(entity).insert(ShadowFilteringMethod::Hardware2x2);
        } else if !s.hard_shadows
            && let Some(before) = r.filters.remove(&entity)
        {
            match before {
                Some(f) => commands.entity(entity).insert(f),
                None => commands.entity(entity).remove::<ShadowFilteringMethod>(),
            };
        }
        match want_msaa {
            Some(want) => {
                r.msaa.get_or_insert(*m);
                if *m != want {
                    *m = want;
                }
            }
            None => {
                if let Some(before) = r.msaa
                    && *m != before
                {
                    *m = before;
                }
            }
        }
        if s.no_indirect && !indirect_off {
            commands.entity(entity).insert(NoIndirectDrawing);
            r.no_indirect.insert(entity);
        } else if !s.no_indirect && r.no_indirect.remove(&entity) {
            commands.entity(entity).remove::<NoIndirectDrawing>();
        }
        let no_maps = s.lighting || s.env_maps;
        if no_maps && (environment.is_some() || generated.is_some()) {
            // A map added again later (a sky change) is removed again on the
            // next pass; the first one taken is what comes back.
            r.environment.entry(entity).or_insert((environment.cloned(), generated.cloned()));
            commands
                .entity(entity)
                .remove::<(EnvironmentMapLight, GeneratedEnvironmentMapLight)>();
        } else if !no_maps
            && let Some((environment, generated)) = r.environment.remove(&entity)
        {
            let mut e = commands.entity(entity);
            if let Some(map) = environment {
                e.insert(map);
            }
            if let Some(map) = generated {
                e.insert(map);
            }
        }
    }
    if want_msaa.is_none() {
        r.msaa = None;
    }
    for (entity, mut tone, dither) in &mut view.grade {
        if s.tonemap {
            if *tone != Tonemapping::None {
                r.tonemap.entry(entity).or_insert((*tone, dither.as_deref().copied()));
                *tone = Tonemapping::None;
            }
            if let Some(mut d) = dither
                && *d != DebandDither::Disabled
            {
                r.tonemap.entry(entity).or_insert((*tone, Some(*d)));
                *d = DebandDither::Disabled;
            }
        } else if let Some((before, dither_before)) = r.tonemap.remove(&entity) {
            *tone = before;
            if let (Some(mut d), Some(b)) = (dither, dither_before) {
                *d = b;
            }
        }
    }
    if let Some(scale) = view.scale.as_deref_mut() {
        // The steps compare fixed heights: the dynamic height waits.
        scale.hold = s.render_rows > 0;
        if s.render_rows > 0 {
            r.height.get_or_insert(scale.height);
            scale.set_height(crate::render_scale::RenderHeight::Rows(u32::from(s.render_rows)));
        } else if let Some(height) = r.height.take() {
            scale.set_height(height);
        }
    }
    let cut = s.light_shadows || s.tiny_shadows;
    let (cut_size, cut_first, cut_far) = if s.tiny_shadows { (256, 4., 25.) } else { (1024, 6., 60.) };
    if cut && r.shadows.is_none() {
        let size = view.shadow_map.as_ref().map_or(2048, |m| m.size);
        let saved = view.cascades.iter().map(|(e, c)| (e, c.clone())).collect();
        r.shadows = Some((size, saved));
        if let Some(map) = view.shadow_map.as_deref_mut() {
            map.size = cut_size;
        } else {
            commands.insert_resource(DirectionalLightShadowMap { size: cut_size });
        }
        for (_, mut config) in &mut view.cascades {
            // Same cascade count (changing it at run time is not safe in
            // Bevy 0.19.1), shorter reach.
            *config = CascadeShadowConfigBuilder {
                num_cascades: config.bounds.len().max(1),
                first_cascade_far_bound: cut_first,
                maximum_distance: cut_far,
                ..default()
            }
            .build();
        }
    } else if !cut
        && let Some((size, saved)) = r.shadows.take()
    {
        if let Some(map) = view.shadow_map.as_deref_mut() {
            map.size = size;
        }
        for (entity, config) in saved {
            if let Ok((_, mut c)) = view.cascades.get_mut(entity) {
                *c = config;
            }
        }
    }
    if first {
        // The upload-time mip skip joins the label, so each bench row names it.
        let label = match crate::texture_upload::mip_skip() {
            Some(m) => format!("{},mipskip{}", s.label(), m.label()),
            None => s.label(),
        };
        *LABEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(label);
        QUIET_SAMPLES.store(s.samples, Ordering::Relaxed);
        log_line!(
            "perf_test version=1 event=apply switches={} meshes={} small_static={small_count}",
            s.label(),
            all_meshes.iter().len()
        );
    }
    if let Some(mut o) = osd {
        o.set_active(!s.hud);
    }
    // The entities each switch hides.
    let mut want: Vec<Entity> = Vec::new();
    if s.empty {
        want.extend(meshes.iter());
    }
    if s.foliage {
        want.extend(foliage.iter());
    }
    if s.ground || s.effects {
        for (entity, name) in &named {
            let n = name.as_str();
            if (s.ground && n == "ground cover")
                || (s.effects && (n.starts_with("wheel debris") || n == "skid marks"))
            {
                want.push(entity);
            }
        }
    }
    if s.effects
        && let Some(smoke) = &smoke
    {
        want.extend(
            handles
                .iter()
                .filter(|(_, m)| smoke.mesh_handles().contains(&m.0))
                .map(|(e, _)| e),
        );
    }
    if s.hud {
        want.extend(hud.iter());
    }
    if s.lighting {
        want.extend(view.lights.iter());
    }
    if s.local_lights {
        want.extend(view.local.iter());
    }
    if s.reflections {
        want.extend(view.overlays.iter());
    }
    // Restore what no switch hides any more, then hide the rest.
    let keep: std::collections::HashSet<Entity> = want.iter().copied().collect();
    hidden.retain(|entity, original| {
        if keep.contains(entity) {
            return true;
        }
        if let Ok(mut v) = visible.get_mut(*entity) {
            *v = *original;
        }
        false
    });
    for entity in want {
        if let Ok(mut v) = visible.get_mut(entity) {
            hidden.entry(entity).or_insert(*v);
            *v = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_the_parts_turned_off() {
        assert_eq!(Switches::default().label(), "normal");
        assert_eq!(
            Switches { shadows: true, hud: true, ..Default::default() }.label(),
            "off:shadows+hud"
        );
        assert_eq!(CYCLE[0], Switches::default());
        assert_eq!(CYCLE[CYCLE.len() - 1], Switches::default());
        assert_eq!(
            Switches { main_single: true, render_single: true, ..Default::default() }.label(),
            "mobile:main_single+render_single"
        );
    }

    #[derive(Resource, Default)]
    struct Count(u32);

    fn counter(mut n: ResMut<Count>) {
        n.0 += 1;
    }

    #[test]
    fn serial_extraction_keeps_commands_pending_until_render() {
        let mut world = World::new();
        let mut schedule = Schedule::new(bevy::render::ExtractSchedule);
        schedule.set_apply_final_deferred(false);
        schedule.add_systems(|mut commands: Commands| {
            commands.queue(|world: &mut World| world.resource_mut::<Count>().0 += 1);
        });
        serial_extraction(&mut schedule);
        world.init_resource::<Count>();
        for before in 0..2 {
            schedule.run(&mut world);
            assert_eq!(world.resource::<Count>().0, before);
            schedule.apply_deferred(&mut world);
            assert_eq!(world.resource::<Count>().0, before + 1);
        }
    }

    #[test]
    fn serial_fixed_preserves_order_and_leaves_other_schedules_alone() {
        let mut world = World::new();
        world.init_resource::<Count>();
        let mut schedules = Schedules::default();
        for label in main_schedules() {
            schedules.insert(Schedule::new(label));
        }
        let fixed = schedules.get_mut(FixedUpdate).unwrap();
        fixed.add_systems((counter, |mut n: ResMut<Count>| n.0 *= 2).chain());
        assert_eq!(serial_race_schedules(&mut schedules, false), 5);
        for expected in [2, 6] {
            schedules.get_mut(FixedUpdate).unwrap().run(&mut world);
            assert_eq!(world.resource::<Count>().0, expected);
        }
        let mut other = Schedules::default();
        other.insert(Schedule::new(Update));
        other.insert(Schedule::new(PostUpdate));
        assert_eq!(serial_race_schedules(&mut other, false), 0);
    }

    #[test]
    fn serial_race_includes_frame_updates_but_keeps_last_and_render_independent() {
        let mut schedules = Schedules::default();
        schedules.insert(Schedule::new(Last));
        schedules.insert(Schedule::new(bevy::render::Render));
        assert_eq!(serial_race_schedules(&mut schedules, true), 0);
        schedules.insert(Schedule::new(FixedUpdate));
        schedules.insert(Schedule::new(First));
        schedules.insert(Schedule::new(PreUpdate));
        schedules.insert(Schedule::new(Update));
        schedules.insert(Schedule::new(PostUpdate));
        assert_eq!(serial_race_schedules(&mut schedules, true), 5);
    }

    #[test]
    fn render_single_preserves_main_thread_surface_creation_on_macos() {
        let mut schedules = Schedules::default();
        schedules.insert(Schedule::new(bevy::render::Render));
        let mut graph = Schedules::default();
        graph.insert(Schedule::new(bevy::render::renderer::RenderGraph));
        for single in [true, false] {
            let count = set_executors(&mut schedules, &render_schedules(), single);
            assert_eq!(count, usize::from(!cfg!(target_os = "macos")));
            assert_eq!(set_executors(&mut graph, &render_schedules(), single), 1);
        }
    }

    /// The switch swaps the executors of the main-world schedules and back,
    /// and the systems keep running under either.
    #[test]
    fn main_single_swaps_executors_and_systems_keep_running() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Count>()
            .add_systems(Update, counter)
            .add_systems(PostUpdate, counter)
            .init_resource::<PerfTest>()
            .add_systems(Last, main_executors);
        app.update();
        assert_eq!(app.world().resource::<Count>().0, 2);
        app.world_mut().resource_mut::<PerfTest>().switches.main_single = true;
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Count>().0, 6);
        app.world_mut().resource_mut::<PerfTest>().switches.main_single = false;
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Count>().0, 10);
        let mut schedules = Schedules::default();
        schedules.insert(Schedule::new(Update));
        assert_eq!(set_executors(&mut schedules, &main_schedules(), true), 1);
        assert_eq!(set_executors(&mut schedules, &render_schedules(), true), 0);
    }

    /// The GPU switches change the 3D camera, the lights and the reflection
    /// overlays, and everything comes back exactly when they are off.
    #[test]
    fn gpu_switches_change_the_view_and_restore_it() {
        use crate::car_reflection_overlay::OverlayOf;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<PerfTest>()
            .add_systems(Update, apply);
        let camera = app
            .world_mut()
            .spawn((
                crate::ViewerCamera,
                Msaa::Sample4,
                EnvironmentMapLight { intensity: 7., ..default() },
                Tonemapping::TonyMcMapface,
                DebandDither::Enabled,
            ))
            .id();
        let sun = app.world_mut().spawn((DirectionalLight::default(), Visibility::Visible)).id();
        let lamp = app.world_mut().spawn((PointLight::default(), Visibility::Inherited)).id();
        let overlay = app.world_mut().spawn((OverlayOf, Visibility::Inherited)).id();
        app.update();
        let switches = |app: &mut App, s: Switches| {
            app.world_mut().resource_mut::<PerfTest>().switches = s;
            app.update();
        };
        let all = Switches {
            msaa2: true,
            no_indirect: true,
            reflections: true,
            lighting: true,
            tonemap: true,
            adpf: true,
            ..Switches::NORMAL
        };
        assert_eq!(all.label(), "off:reflections+lighting+tonemap,mobile:msaa2+no_indirect+adpf");
        switches(&mut app, all);
        let w = app.world();
        assert_eq!(*w.get::<Tonemapping>(camera).unwrap(), Tonemapping::None);
        assert_eq!(*w.get::<DebandDither>(camera).unwrap(), DebandDither::Disabled);
        assert_eq!(*w.get::<Msaa>(camera).unwrap(), Msaa::Sample2);
        assert!(w.get::<NoIndirectDrawing>(camera).is_some());
        assert!(w.get::<EnvironmentMapLight>(camera).is_none());
        for e in [sun, lamp, overlay] {
            assert_eq!(*w.get::<Visibility>(e).unwrap(), Visibility::Hidden);
        }
        // `msaa_off` wins over `msaa2`.
        switches(&mut app, Switches { msaa_off: true, ..all });
        assert_eq!(*app.world().get::<Msaa>(camera).unwrap(), Msaa::Off);
        switches(&mut app, Switches::NORMAL);
        let w = app.world();
        assert_eq!(*w.get::<Tonemapping>(camera).unwrap(), Tonemapping::TonyMcMapface);
        assert_eq!(*w.get::<DebandDither>(camera).unwrap(), DebandDither::Enabled);
        assert_eq!(*w.get::<Msaa>(camera).unwrap(), Msaa::Sample4);
        assert!(w.get::<NoIndirectDrawing>(camera).is_none());
        assert_eq!(w.get::<EnvironmentMapLight>(camera).unwrap().intensity, 7.);
        assert_eq!(*w.get::<Visibility>(sun).unwrap(), Visibility::Visible);
        assert_eq!(*w.get::<Visibility>(lamp).unwrap(), Visibility::Inherited);
        assert_eq!(*w.get::<Visibility>(overlay).unwrap(), Visibility::Inherited);
        // `hard_shadows` and `local_lights`: the 2x2 filter and the point light go, the sun stays.
        switches(&mut app, Switches { hard_shadows: true, local_lights: true, ..Switches::NO_REFLECTIONS });
        let w = app.world();
        assert!(w.get::<EnvironmentMapLight>(camera).is_none());
        assert_eq!(*w.get::<Visibility>(overlay).unwrap(), Visibility::Hidden);
        assert_eq!(*w.get::<ShadowFilteringMethod>(camera).unwrap(), ShadowFilteringMethod::Hardware2x2);
        assert_eq!(*w.get::<Visibility>(lamp).unwrap(), Visibility::Hidden);
        assert_eq!(*w.get::<Visibility>(sun).unwrap(), Visibility::Visible);
        switches(&mut app, Switches::NORMAL);
        let w = app.world();
        assert!(w.get::<ShadowFilteringMethod>(camera).is_none());
        assert_eq!(w.get::<EnvironmentMapLight>(camera).unwrap().intensity, 7.);
        assert_eq!(*w.get::<Visibility>(lamp).unwrap(), Visibility::Inherited);
    }

    /// `far_props`, `no_small_casters` and the size cull cut a small static
    /// prop and leave every car mesh alone: a range or a removed shadow keeps
    /// a part out of its car's batches (backlog row 355).
    #[test]
    fn prop_cuts_leave_every_car_alone() {
        use crate::car_batch::{Batch, ShadowBody};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<PerfTest>()
            .add_systems(Update, apply);
        let mesh = || {
            (Mesh3d::default(), GlobalTransform::IDENTITY, Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5)))
        };
        let w = app.world_mut();
        let prop = w.spawn(mesh()).id();
        let cars = [
            w.spawn((mesh(), crate::MovingPart { rest: Mat4::IDENTITY, wheel: None, lost_with_wheel: false })).id(),
            w.spawn((
                mesh(),
                crate::OpponentPart { car: 1, rest: Mat4::IDENTITY, wheel: None, lost_with_wheel: false },
            ))
            .id(),
            w.spawn((mesh(), Batch { car: 1, level: 0 })).id(),
            w.spawn((mesh(), ShadowBody { car: 1 })).id(),
        ];
        let cut = |app: &App, e| {
            let w = app.world();
            (w.get::<VisibilityRange>(e).is_some(), w.get::<NotShadowCaster>(e).is_some())
        };
        for switches in [Switches::MOBILE, Switches { cull_factor: 100, ..Switches::MOBILE }] {
            app.world_mut().resource_mut::<PerfTest>().switches = switches;
            app.update();
            assert_eq!(cut(&app, prop), (true, true));
            for car in cars {
                assert_eq!(cut(&app, car), (false, false));
            }
        }
        app.world_mut().resource_mut::<PerfTest>().switches = Switches::NORMAL;
        app.update();
        assert_eq!(cut(&app, prop), (false, false));
    }

    /// `no_reflections` turns off every cube draw and sample, and nothing else.
    #[test]
    fn no_reflections_takes_the_maps_and_keeps_the_lights() {
        let mut s = Switches::NORMAL;
        s.add(Switches::NO_REFLECTIONS);
        assert!(s.reflections && s.env_maps && !s.lighting && !s.local_lights);
        assert_eq!(s.label(), "off:reflections+env_maps");
    }

    /// The mobile preset starts from `lean`, the desktop from normal; the
    /// words add to the base, and `full` drops it.
    #[test]
    fn mobile_base_is_lean_and_words_add_to_it() {
        assert_eq!(base_for(false), Switches::NORMAL);
        assert_eq!(base_for(true), Switches::MOBILE);
        assert_eq!(
            Switches { main_single: false, render_single: false, no_crowd_pairs: false, ..Switches::MOBILE },
            Switches::LEAN
        );
        let mut test = PerfTest { base: base_for(true), ..default() };
        test.switches.hud = true;
        test.switches.render_rows = 360;
        let s = test.active();
        assert!(s.hud && s.msaa_off && s.tiny_shadows && s.reflections);
        assert_eq!(s.render_rows, 360);
        test.base = Switches::NORMAL;
        assert_eq!(test.active(), Switches { hud: true, render_rows: 360, ..Switches::NORMAL });
        assert_eq!(PerfTest::default().active(), Switches::NORMAL);
    }

    /// The mobile base runs the schedules single-threaded; `main_multi` and
    /// `render_multi` give each its multi-threaded executor back (F972), and
    /// the desktop base is untouched by them.
    #[test]
    fn executor_words_clear_the_mobile_base() {
        let mut test = PerfTest { base: base_for(true), ..default() };
        apply_words(&mut test, "lean");
        let s = test.active();
        assert!(s.main_single && s.render_single && s.msaa_off);
        assert!(s.label().ends_with("+main_single+render_single"), "{}", s.label());
        apply_words(&mut test, "main_multi");
        assert!(!test.active().main_single && test.active().render_single);
        apply_words(&mut test, " render_multi ");
        assert_eq!(test.active(), Switches { no_crowd_pairs: true, ..Switches::LEAN });
        let mut desktop = PerfTest { base: base_for(false), ..default() };
        apply_words(&mut desktop, "main_multi,render_multi");
        assert_eq!(desktop.active(), Switches::NORMAL);
        apply_words(&mut desktop, "main_single");
        assert!(desktop.active().main_single);
    }

    /// The mobile base skips the crowd coverage replay; the word
    /// `crowd_pairs` gives it back, and the desktop base never skips it.
    #[test]
    fn crowd_pairs_word_clears_the_mobile_skip() {
        let mut test = PerfTest { base: base_for(true), ..default() };
        assert!(test.active().no_crowd_pairs);
        assert!(test.active().label().contains("+no_crowd_pairs+"), "{}", test.active().label());
        apply_words(&mut test, "crowd_pairs");
        assert!(!test.active().no_crowd_pairs && test.active().msaa_off);
        let mut desktop = PerfTest { base: base_for(false), ..default() };
        assert!(!desktop.active().no_crowd_pairs);
        apply_words(&mut desktop, "no_crowd_pairs");
        assert!(desktop.active().no_crowd_pairs);
    }

    /// Row 912: the mobile base draws directly on an Adreno GPU only; `indirect`
    /// and `full` keep the GPU-built draws, and the desktop never changes.
    #[test]
    fn only_an_adreno_phone_draws_directly() {
        let direct = |mobile: bool, words: &str, adreno: bool| {
            let mut test = PerfTest { base: base_for(mobile), direct_on_adreno: mobile, ..default() };
            apply_words(&mut test, words);
            test.follow_adapter(adreno);
            test.active().no_indirect
        };
        assert!(direct(true, "", true));
        assert!(direct(true, "hud", true));
        assert!(!direct(true, "", false));
        assert!(!direct(true, "indirect", true));
        assert!(!direct(true, "full", true));
        assert!(!direct(false, "", true));
        assert!(direct(false, "no_indirect", false));
    }

    /// `cullNNN` keeps the stronger (smaller) factor and names it.
    #[test]
    fn cull_factor_adds_and_labels() {
        let mut s = Switches::NORMAL;
        s.add(Switches { cull_factor: 200, ..Switches::NORMAL });
        s.add(Switches { cull_factor: 100, ..Switches::NORMAL });
        s.add(Switches { cull_factor: 150, ..Switches::NORMAL });
        assert_eq!(s.cull_factor, 100);
        s.add(Switches::LEAN);
        assert_eq!(s.cull_factor, 100);
        assert!(s.label().contains("mobile:cull100+"), "{}", s.label());
    }

    /// The mirror words keep the stronger cut and name it; none is in `lean`.
    #[test]
    fn mirror_cuts_add_and_label() {
        let mut s = Switches::LEAN;
        assert_eq!((s.mirror_cull, s.mirror_far, s.mirror_every), (0, 0, 0));
        s.add(Switches { mirror_cull: 200, mirror_far: 300, mirror_every: 2, ..Switches::NORMAL });
        s.add(Switches { mirror_cull: 100, mirror_far: 0, mirror_every: 3, ..Switches::NORMAL });
        assert_eq!((s.mirror_cull, s.mirror_far, s.mirror_every), (100, 300, 3));
        let label = s.label();
        for word in ["mirror_cull100", "mirror_far300", "mirror_every3"] {
            assert!(label.contains(word), "{label}");
        }
    }

    /// A level the player chose reaches the phone's shadow maps; without one
    /// the phone keeps its cut, and a word of the test still adds it.
    #[test]
    fn a_chosen_shadow_level_lifts_the_phones_cut() {
        for (chosen, words, size, far) in
            [(false, "", 256, 25.), (true, "", 2048, 227.), (true, "tiny_shadows", 256, 25.)]
        {
            let mut test = PerfTest { base: base_for(true), ..default() };
            if !words.is_empty() {
                apply_words(&mut test, words);
            }
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(test)
                .insert_resource(DirectionalLightShadowMap { size: 2048 })
                .insert_resource(crate::graphics::Settings { shadow_chosen: chosen, ..default() })
                .add_systems(Startup, follow_shadow_choice)
                .add_systems(Update, apply);
            let sun = app.world_mut().spawn(crate::shadow_layout::config(227.)).id();
            app.update();
            app.update();
            let world = app.world();
            assert_eq!(world.resource::<DirectionalLightShadowMap>().size, size, "{chosen} {words}");
            let bounds = &world.get::<CascadeShadowConfig>(sun).unwrap().bounds;
            assert!((bounds.last().unwrap() - far).abs() < 0.01, "{bounds:?}");
            assert!(world.resource::<PerfTest>().active().small_casters);
        }
    }

    /// `lean` adds every cheaper path to the words before and after it.
    #[test]
    fn lean_adds_to_the_other_switches() {
        let mut s = Switches { hud: true, render_rows: 720, ..Switches::NORMAL };
        s.add(Switches::LEAN);
        assert!(s.hud && s.msaa_off && s.tiny_shadows && s.hard_shadows && s.local_lights);
        assert!(s.small_casters && s.far_props && s.reflections && !s.lighting);
        assert_eq!(s.render_rows, 720);
        assert_eq!(
            Switches::LEAN.label(),
            "off:reflections+local_lights,mobile:light_shadows+no_small_casters+far_props+msaa_off+hard_shadows+tiny_shadows"
        );
    }
}
