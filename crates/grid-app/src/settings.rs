//! The prototype's settings file (P5, docs/SETTINGS.md). One text file holds
//! what the launchers used to pass through `GRID_PLAY_*` variables and the
//! `GRID_*` diagnostic switches; command-line flags still override it.
//!
//! Order: built-in defaults, then `<data dir>/settings.ini` if present, then
//! each `--settings FILE` in order, then the other command-line flags.
//! Relative private-data paths resolve against the data dir.
use grid_tools::extra_content::Content;
use grid_tools::voices::{NameId, Voices};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, PoisonError, RwLock};

pub const HELP: &str = "--settings FILE (repeatable): settings file, applied after DATA_DIR/settings.ini; command-line flags override it (docs/SETTINGS.md). --data-dir DIR: records, renders and the default settings file (default: local/ when the current folder has one, else DRIG-data/ next to the executable, or the per-user folder such as %APPDATA%\\GRID Reassembly when that folder is not writable). --game-root is optional: without it DRIG checks Steam libraries first, then the GOG registry on Windows or GRID.app in Applications on macOS.";

/// Where a private parameter table comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Private {
    File(PathBuf),
    /// Read from the user's GRID executable (grid_tools::private_parameters).
    Derive,
}

impl Private {
    pub fn from_cli(value: String) -> Self {
        if value.eq_ignore_ascii_case("derive") {
            Self::Derive
        } else {
            Self::File(value.into())
        }
    }

    /// The table bytes; `kind` is "BP01", "DF01" or "CD01".
    pub fn bytes(&self, root: &Path, kind: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        use grid_tools::private_parameters as p;
        let mut source = "file";
        let bytes = match self {
            Self::File(path) => grid_formats::game_fs::read(path)
                .map_err(|e| format!("private {kind} file {}: {e}", path.display()))?,
            Self::Derive => {
                let image = grid_tools::install::parameter_image(root);
                source = if image.ends_with("MacOS/GRID") { "derived-from-mac-grid" } else { "derived-from-grid.exe" };
                let exe = grid_formats::game_fs::read(&image)
                    .map_err(|e| format!("private {kind} source {}: {e}", image.display()))?;
                match kind {
                    "BP01" => p::body_impact(&exe)?,
                    "CD01" => p::contact_directions(&exe)?,
                    _ => p::deformation(&exe)?,
                }
            }
        };
        println!(
            "drive_private_parameters kind={kind} source={source} sha256={}",
            p::hex(&p::sha256(&bytes))
        );
        Ok(bytes)
    }
}

/// Validation and capture switches (formerly only `GRID_*` variables).
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostics {
    /// `yaw,pitch` radians: fixed free-look view.
    pub free_look: Option<String>,
    /// `x,y,z,lx,ly,lz`: fixed driving camera.
    pub effects_camera: Option<String>,
    /// Skid marks, wheel debris and ground cover.
    pub ground_effects: bool,
    pub ground_trace: bool,
    /// The ported AI drives the player's car (scripted runs only).
    pub autopilot: bool,
    /// `TEMPLATE:INDEX`: scripted drive into a breakable prop.
    pub prop_script: Option<String>,
    pub prop_script_speed: Option<f64>,
    pub look_back: bool,
    pub damage_zones: bool,
    /// `car,x,y,z[,tx,ty,tz]`: damage camera (car-local eye and target).
    pub damage_camera: Option<String>,
    /// `part=state,...`: the player car's parts and windows drawn in a
    /// forced damage state (`damage_parts::Forced`).
    pub damage_force: Option<String>,
    /// `tick[:wheel]`: in a field race the player car loses `wheel` (bl, br,
    /// fl, fr = 0..3, default 3) at that tick through the field's shared
    /// loose-wheel path (`MultiRuntime::force_wheel_loss`), for offline
    /// lost-wheel checks (AUTHORED diagnostic, F639 row 96).
    pub lose_wheel: Option<String>,
    /// Points added to the player's drift score when it is banked, so that an
    /// unattended career check can win a Drift GP match (AUTHORED diagnostic).
    pub drift_points: Option<f32>,
    /// `tick:part=loose|detached,...`: in a field race these body parts of the
    /// player car come loose or off at their tick through the simulation
    /// (`MultiRuntime::force_part`), for clips of their motion (AUTHORED
    /// diagnostic).
    pub part_state: Option<String>,
    /// `extra_sounds`: a folder of WAV files played in place of the extra damage sounds
    /// (own_sounds.rs).
    pub extra_sounds: Option<PathBuf>,
    /// Forced texture path for P8 checks: `rgba8` (CPU BC decode) or `etc2`
    /// (private ETC2 cache); `None` picks BC, ETC2, RGBA8 by GPU support.
    pub texture_fallback: Option<String>,
    /// The weaker GPU whose device this run imitates (`device_profile`).
    pub device_profile: Option<String>,
    /// Seconds: once a scripted drive ends, play an Instant Replay and delay
    /// the offscreen capture until it has run this long (docs/REPLAY.md).
    pub replay_capture: Option<f64>,
    /// Seconds: in that Instant Replay, Jump In (Flashback) once it has run
    /// this long; the drive goes on from there (docs/FLASHBACK.md).
    pub flashback_capture: Option<f64>,
    /// Every replay starts in slow motion (the Replay Slow Motion action,
    /// docs/REPLAY.md): replay checks of the slow path without key presses.
    pub replay_slow: bool,
    /// The `replay_capture` replay is the terminal-damage replay (the wreck
    /// screen's Replay): TERMINAL cameras without a wreck.
    pub replay_terminal: bool,
    /// The `replay_capture` replay is the whole race from its start, and with
    /// `replay_save` it is saved too (replay/save.rs), as after a race.
    pub replay_full: bool,
    pub replay_save: bool,
    /// `A,B`: seconds of that replay to save as a clip (replay/clip.rs).
    pub replay_clip: Option<(f64, f64)>,
    /// Seconds: in a scripted run, the stats and results screens select
    /// Continue by themselves after this long (unattended career checks,
    /// docs/CAREER_SCREEN.md).
    pub results_continue: Option<f64>,
    /// With `results_continue` in a scripted run: the wreck screen takes
    /// Restart Race (with the next AI base, crate::ai_seed) up to this many
    /// times before it retires, so a bench drive reaches its tick count when
    /// the race wrecks the player's car (row 414, AUTHORED).
    pub wreck_restart: Option<u32>,
    /// Seconds: once the results screen shows its board (with the front-end
    /// art loaded, unless `results_art_off`), save the window as
    /// `window-shot-results.png` in the data directory (docs/RACE_HUD.md §6.7).
    pub results_shot: Option<f64>,
    /// Experimental: the results screen keeps the plain panel instead of the
    /// front-end art (before/after comparisons of row 69 only).
    pub results_art_off: bool,
    /// Validation only: a scripted (`--drive-ticks`, autopilot) race records
    /// achievements as a player race does, and the drive goes on after the
    /// `flashback_capture` jump-in until the race finishes, so a live run in
    /// a scratch data folder can unlock each one (docs/ACHIEVEMENTS.md).
    pub achievements_check: bool,
    /// Experimental: the Team Branding page keeps its text rows only, without
    /// the 3D pill carousel (before/after comparisons, docs/LIVERY_CAROUSEL.md).
    pub livery_carousel_off: bool,
    /// Milliseconds slept in every vehicle tick: a forced slow tick for
    /// frame-rate checks (docs/FRAME_STEPPING.md).
    pub tick_delay_ms: Option<f64>,
    /// Interactive window: `MS,EVERY` sleeps MS milliseconds on the main
    /// thread every EVERY drawn frames, a forced long frame
    /// (frame_pacing.rs, docs/FRAME_STEPPING.md §8). `None`: off.
    pub frame_stall: Option<(f64, u32)>,
    /// Catch-up cap of the interactive app: at most this many fixed ticks per
    /// rendered frame; 0 restores Bevy's 250 ms clamp (docs/FRAME_STEPPING.md).
    pub max_ticks_per_frame: Option<u32>,
    /// Base of the opponents' AI seeds (opponent i gets base + i + 1): fixed
    /// for re-simulations. `None`: a fresh base every race and restart, or
    /// `0x5eed` in a scripted run (crate::ai_seed, docs/START_FORMATION.md §4).
    pub ai_seed: Option<u32>,
    /// Frames per second of simulation time: the cameras step by the
    /// original's per-frame rules at this rate instead of once per tick
    /// (docs/CAMERA_VIEWS.md §3).
    pub camera_fps: Option<f32>,
    /// Interactive window: draw the cars and the camera between the last two
    /// ticks (default on; off draws the last tick, docs/FRAME_STEPPING.md §6).
    pub tick_interpolation: bool,
    /// Interactive window: one `present_frame` / `present_done` line per
    /// frame (frame_pacing.rs, docs/FRAME_STEPPING.md §6).
    pub present_trace: bool,
    /// Interactive window: seconds of real time (after loading) at which to
    /// save what the window shows, the HUD included, as
    /// `<data dir>/window-shot-S.png` (frame_pacing.rs; F737).
    pub window_shots: Vec<f32>,
    /// Interactive window: `START,SECONDS` of real time over which every
    /// frame the window shows is appended, box-averaged by 8, to
    /// `<data dir>/window-frames.rgb` (frame_pacing.rs; row 115,
    /// tools/blink_detect.py). Empty: off.
    pub window_frames: Vec<f32>,
    /// `PERIOD,LOOK` seconds: the phone bench's camera presses without a
    /// touch screen (input.rs `scripted_press`; tools/android_bench.ps1,
    /// F927). Empty: off.
    pub camera_presses: Vec<f32>,
    /// `START,STEP,KEYS`: scripted menu presses for menu smoke runs and
    /// screenshots (input.rs `menu_press`; row 423). Empty: off.
    pub menu_presses: Option<String>,
    /// Performance test switches at start (`auto` or a list such as
    /// `shadows,foliage`; perf_test.rs, docs/ANDROID_GPU.md section 7).
    pub perf_test: Option<String>,
    /// Vulkan swapchain pre-rotation (third_party/wgpu-hal, F927): the swapchain takes
    /// the panel's orientation and the last pass rotates the picture, so the compositor
    /// does not. Test switch for the phone A/B; off by default.
    pub pre_rotation: bool,
    /// Android: `Window.setSustainedPerformanceMode(true)` and the game state "gameplay"
    /// (GameManager) at start-up, for the thermal soak A/B (docs/ANDROID_GPU.md); off by
    /// default, no effect elsewhere.
    pub sustained_performance: bool,
    /// Android: ask for the display mode whose refresh rate is closest to this (same
    /// panel size) through our window's `preferredDisplayModeId`, for the display-mode
    /// A/B (docs/ANDROID_GPU.md); off by default, no effect elsewhere.
    pub display_mode_hz: Option<f32>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            free_look: None,
            effects_camera: None,
            ground_effects: true,
            ground_trace: false,
            autopilot: false,
            prop_script: None,
            prop_script_speed: None,
            look_back: false,
            damage_zones: false,
            damage_camera: None,
            damage_force: None,
            lose_wheel: None,
            drift_points: None,
            part_state: None,
            extra_sounds: None,
            texture_fallback: None,
            device_profile: None,
            replay_capture: None,
            replay_full: false,
            replay_save: false,
            replay_clip: None,
            flashback_capture: None,
            replay_slow: false,
            replay_terminal: false,
            results_continue: None,
            wreck_restart: None,
            results_shot: None,
            results_art_off: false,
            achievements_check: false,
            livery_carousel_off: false,
            tick_delay_ms: None,
            frame_stall: None,
            max_ticks_per_frame: None,
            ai_seed: None,
            camera_fps: None,
            tick_interpolation: true,
            present_trace: false,
            window_shots: Vec::new(),
            window_frames: Vec::new(),
            camera_presses: Vec::new(),
            menu_presses: None,
            perf_test: None,
            pre_rotation: false,
            sustained_performance: false,
            display_mode_hz: None,
        }
    }
}

impl Diagnostics {
    /// The legacy `GRID_*` variables, still honoured on desktop as the base
    /// that the settings file overrides.
    pub fn from_env() -> Self {
        let text = |name| crate::dev::var(name).ok();
        let set = |name| crate::dev::var_os(name).is_some();
        Self {
            free_look: text("GRID_FREE_LOOK"),
            effects_camera: text("GRID_EFFECTS_CAMERA"),
            ground_effects: text("GRID_GROUND_EFFECTS").is_none_or(|v| v != "0"),
            ground_trace: set("GRID_GROUND_TRACE"),
            autopilot: set("GRID_AUTOPILOT"),
            prop_script: text("GRID_PROP_SCRIPT"),
            prop_script_speed: text("GRID_PROP_SCRIPT_SPEED").and_then(|v| v.parse().ok()),
            look_back: set("GRID_LOOK_BACK"),
            damage_zones: set("GRID_DAMAGE_ZONES"),
            damage_camera: text("GRID_DAMAGE_CAMERA"),
            damage_force: text("GRID_DAMAGE_FORCE"),
            lose_wheel: text("GRID_LOSE_WHEEL"),
            drift_points: text("GRID_DRIFT_POINTS").and_then(|v| v.parse().ok()),
            part_state: text("GRID_PART_STATE"),
            extra_sounds: text("GRID_EXTRA_SOUNDS").map(PathBuf::from),
            texture_fallback: text("GRID_TEXTURE_FALLBACK")
                .and_then(|v| texture_path("GRID_TEXTURE_FALLBACK", &v).ok().flatten()),
            device_profile: text("GRID_DEVICE_PROFILE")
                .and_then(|v| device_profile("GRID_DEVICE_PROFILE", &v).ok().flatten()),
            replay_capture: text("GRID_REPLAY_CAPTURE").and_then(|v| v.parse().ok()),
            flashback_capture: text("GRID_FLASHBACK_CAPTURE").and_then(|v| v.parse().ok()),
            replay_slow: text("GRID_REPLAY_SLOW").is_some_and(|v| v == "1"),
            replay_terminal: text("GRID_REPLAY_TERMINAL").is_some_and(|v| v == "1"),
            replay_full: text("GRID_REPLAY_FULL").is_some_and(|v| v == "1"),
            replay_save: text("GRID_REPLAY_SAVE").is_some_and(|v| v == "1"),
            replay_clip: text("GRID_REPLAY_CLIP").and_then(|v| seconds_pair(&v)),
            results_continue: text("GRID_RESULTS_CONTINUE").and_then(|v| v.parse().ok()),
            wreck_restart: text("GRID_WRECK_RESTART").and_then(|v| v.parse().ok()),
            results_shot: text("GRID_RESULTS_SHOT").and_then(|v| v.parse().ok()),
            results_art_off: text("GRID_RESULTS_ART_OFF").is_some_and(|v| v == "1"),
            achievements_check: text("GRID_ACHIEVEMENTS_CHECK").is_some_and(|v| v == "1"),
            livery_carousel_off: text("GRID_LIVERY_CAROUSEL_OFF").is_some_and(|v| v == "1"),
            tick_delay_ms: text("GRID_TICK_DELAY_MS").and_then(|v| v.parse().ok()),
            frame_stall: text("GRID_FRAME_STALL").and_then(|v| frame_stall(&v)),
            max_ticks_per_frame: text("GRID_MAX_TICKS_PER_FRAME").and_then(|v| v.parse().ok()),
            ai_seed: text("GRID_AI_SEED").and_then(|v| crate::ai_seed::parse(&v)),
            camera_fps: text("GRID_CAMERA_FPS").and_then(|v| v.parse().ok()),
            tick_interpolation: text("GRID_TICK_INTERPOLATION").is_none_or(|v| v != "0"),
            present_trace: text("GRID_PRESENT_TRACE").is_some_and(|v| v == "1"),
            window_shots: text("GRID_WINDOW_SHOTS").map_or_else(Vec::new, |v| seconds_list(&v).unwrap_or_default()),
            window_frames: text("GRID_WINDOW_FRAMES").map_or_else(Vec::new, |v| frame_range(&v).unwrap_or_default()),
            camera_presses: text("GRID_CAMERA_PRESSES").map_or_else(Vec::new, |v| seconds_list(&v).unwrap_or_default()),
            menu_presses: text("GRID_MENU_PRESSES").filter(|v| crate::input::menu_presses_valid(v)),
            perf_test: text("GRID_PERF_TEST"),
            pre_rotation: text("GRID_PRE_ROTATION").is_some_and(|v| v == "1"),
            sustained_performance: text("GRID_SUSTAINED_PERFORMANCE").is_some_and(|v| v == "1"),
            display_mode_hz: text("GRID_DISPLAY_MODE_HZ").and_then(|v| v.parse().ok()).filter(|hz: &f32| *hz > 0.),
        }
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let text = || (!value.is_empty() && value != "off").then(|| value.to_string());
        match key {
            "free_look" => self.free_look = text(),
            "effects_camera" => self.effects_camera = text(),
            "ground_effects" => self.ground_effects = on(key, value)?,
            "ground_trace" => self.ground_trace = on(key, value)?,
            "autopilot" => self.autopilot = on(key, value)?,
            "prop_script" => self.prop_script = text(),
            "prop_script_speed" => {
                self.prop_script_speed = Some(value.parse().map_err(|_| number(key))?)
            }
            "look_back" => self.look_back = on(key, value)?,
            "damage_zones" => self.damage_zones = on(key, value)?,
            "damage_camera" => self.damage_camera = text(),
            "damage_force" => self.damage_force = text(),
            "lose_wheel" => self.lose_wheel = text(),
            "drift_points" => self.drift_points = Some(value.parse().map_err(|_| number(key))?),
            "part_state" => self.part_state = text(),
            "extra_sounds" => self.extra_sounds = text().map(PathBuf::from),
            "texture_fallback" => self.texture_fallback = texture_path(key, value)?,
            "device_profile" => self.device_profile = device_profile(key, value)?,
            "replay_capture" => {
                self.replay_capture = Some(value.parse().map_err(|_| number(key))?)
            }
            "flashback_capture" => {
                self.flashback_capture = Some(value.parse().map_err(|_| number(key))?)
            }
            "replay_slow" => self.replay_slow = on(key, value)?,
            "replay_terminal" => self.replay_terminal = on(key, value)?,
            "replay_full" => self.replay_full = on(key, value)?,
            "replay_save" => self.replay_save = on(key, value)?,
            "replay_clip" => self.replay_clip = Some(seconds_pair(value).ok_or_else(|| number(key))?),
            "results_continue" => {
                self.results_continue = Some(value.parse().map_err(|_| number(key))?)
            }
            "wreck_restart" => self.wreck_restart = Some(value.parse().map_err(|_| number(key))?),
            "results_shot" => self.results_shot = Some(value.parse().map_err(|_| number(key))?),
            "results_art_off" => self.results_art_off = on(key, value)?,
            "achievements_check" => self.achievements_check = on(key, value)?,
            "livery_carousel_off" => self.livery_carousel_off = on(key, value)?,
            "tick_delay_ms" => self.tick_delay_ms = Some(value.parse().map_err(|_| number(key))?),
            "frame_stall" => {
                self.frame_stall = match value {
                    "" | "off" => None,
                    _ => Some(frame_stall(value).ok_or_else(|| number(key))?),
                }
            }
            "ai_seed" => {
                self.ai_seed = match value {
                    "" | "off" => None,
                    _ => Some(crate::ai_seed::parse(value).ok_or_else(|| number(key))?),
                }
            }
            "max_ticks_per_frame" => {
                self.max_ticks_per_frame = Some(value.parse().map_err(|_| number(key))?)
            }
            "camera_fps" => self.camera_fps = Some(value.parse().map_err(|_| number(key))?),
            "tick_interpolation" => self.tick_interpolation = on(key, value)?,
            "present_trace" => self.present_trace = on(key, value)?,
            "window_shots" => self.window_shots = seconds_list(value).ok_or_else(|| number(key))?,
            "window_frames" => self.window_frames = frame_range(value).ok_or_else(|| number(key))?,
            "camera_presses" => self.camera_presses = seconds_list(value).ok_or_else(|| number(key))?,
            "menu_presses" => {
                self.menu_presses = text();
                if self.menu_presses.as_deref().is_some_and(|v| !crate::input::menu_presses_valid(v)) {
                    return Err(format!("{key}: START,STEP,KEYS with KEYS of u d l r s b x y p ."));
                }
            }
            "perf_test" => self.perf_test = text(),
            "pre_rotation" => self.pre_rotation = on(key, value)?,
            "sustained_performance" => self.sustained_performance = on(key, value)?,
            "display_mode_hz" => {
                self.display_mode_hz = match value {
                    "" | "off" => None,
                    _ => Some(value.parse::<f32>().ok().filter(|hz| *hz > 0.).ok_or_else(|| number(key))?),
                }
            }
            _ => return Err(format!("unknown diagnostics setting `{key}`")),
        }
        Ok(())
    }
}

/// `START,SECONDS` (empty or `off`: none).
/// `MS,EVERY`: a stall of MS milliseconds every EVERY frames (EVERY ≥ 1).
fn frame_stall(value: &str) -> Option<(f64, u32)> {
    let (ms, every) = value.split_once(',')?;
    let ms: f64 = ms.trim().parse().ok()?;
    let every: u32 = every.trim().parse().ok()?;
    (ms >= 0.0 && every >= 1).then_some((ms, every))
}

fn frame_range(value: &str) -> Option<Vec<f32>> {
    seconds_list(value).filter(|v| v.is_empty() || v.len() == 2)
}

/// `S,S,...` seconds (empty or `off`: none).
fn seconds_list(value: &str) -> Option<Vec<f32>> {
    if value.is_empty() || value == "off" {
        return Some(Vec::new());
    }
    value.split(',').map(|s| s.trim().parse().ok()).collect()
}

static DIAGNOSTICS: DiagnosticsSlot = DiagnosticsSlot::new();

/// Who installed the diagnostics in a [`DiagnosticsSlot`], weakest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Source {
    /// [`Diagnostics::from_env`]: read before any settings load.
    Env,
    /// A screen's load (menu, loading screen, career, tools): [`load`].
    Screen,
    /// A race's load: [`load_race`].
    Race,
}

/// The run's diagnostics: one process-wide copy, which a race's settings
/// replace. In the one-window host (front_end_host.rs) the loading screen
/// builds beside the race with the host's flags, without the race's
/// `--settings` files, and its load could land first. With a set-once cell
/// the race's `[diagnostics]` (the phone bench's `perf_test`, bench.ini) were
/// then lost (F-entry "Bench diagnostics reach the hosted race"). So a
/// screen's load installs its diagnostics only over the environment's or
/// none, and a race's load always installs its own. Installed copies are
/// leaked, as the set-once cell's was, so [`diagnostics`] stays `&'static`;
/// equal diagnostics keep the installed copy, so each distinct profile of a
/// process leaks at most once.
pub(crate) struct DiagnosticsSlot(RwLock<Option<(Source, &'static Diagnostics)>>);

impl DiagnosticsSlot {
    pub(crate) const fn new() -> Self {
        Self(RwLock::new(None))
    }

    /// The installed diagnostics, else the environment's (installed).
    pub(crate) fn get(&self) -> &'static Diagnostics {
        if let Some((_, d)) = *self.0.read().unwrap_or_else(PoisonError::into_inner) {
            return d;
        }
        self.install(Source::Env, &Diagnostics::from_env())
    }

    /// A screen's diagnostics: installed only over the environment's or none.
    pub(crate) fn offer(&self, d: &Diagnostics) -> &'static Diagnostics {
        self.install(Source::Screen, d)
    }

    /// A race's diagnostics: installed in place of any earlier ones.
    pub(crate) fn replace(&self, d: &Diagnostics) -> &'static Diagnostics {
        self.install(Source::Race, d)
    }

    fn install(&self, source: Source, d: &Diagnostics) -> &'static Diagnostics {
        let mut slot = self.0.write().unwrap_or_else(PoisonError::into_inner);
        match *slot {
            Some((was, old)) if old == d => {
                *slot = Some((was.max(source), old));
                old
            }
            Some((was, old)) if was >= Source::Screen && source < Source::Race => old,
            _ => {
                let new: &'static Diagnostics = Box::leak(Box::new(d.clone()));
                *slot = Some((source, new));
                new
            }
        }
    }
}
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static MODS_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static EXTRA_CONTENT: OnceLock<Content> = OnceLock::new();

/// What this run offers beyond the original
/// (`[game] extra_content`, grid_tools::extra_content). The first settings of
/// the run decide, so that its menus and races see the same cars. The original's
/// before any settings were read, as in tests.
pub fn extra_content() -> Content {
    EXTRA_CONTENT.get().copied().unwrap_or(Content::Off)
}

/// The mods folder of this run (`[game] mods`, docs/MODS.md): `<data dir>/mods`
/// unless set; None when `off`.
pub fn mods_dir() -> Option<PathBuf> {
    match MODS_DIR.get().cloned().flatten() {
        None => Some(data_dir().join("mods")),
        Some(dir) if dir.as_os_str().is_empty() => None,
        Some(dir) => Some(dir),
    }
}

/// The run's diagnostics (the legacy variables when no settings were loaded,
/// as in unit tests).
pub fn diagnostics() -> &'static Diagnostics {
    DIAGNOSTICS.get()
}

/// The data dir for records, renders and the default settings file.
pub fn data_dir() -> &'static Path {
    DATA_DIR.get_or_init(default_data_dir)
}

/// The portable data folder's name, next to the executable (row 129).
pub const PORTABLE_DIR: &str = "DRIG-data";

/// The longest `[game] player_name` (AUTHORED: the original's name limits
/// were not traced; the results row's driver column holds about this much).
pub const PLAYER_NAME_MAX: usize = 32;

/// The data dir without `--data-dir` (row 129, docs/SETTINGS.md "Data
/// folder"), decided once per process:
/// 1. `local/` when the current folder has one (the owner's checkout: the
///    launchers start in the repository root);
/// 2. Android: the app's own storage;
/// 3. portable: [`PORTABLE_DIR`] next to the executable (macOS: next to the
///    `.app` bundle; Linux AppImage: next to the `.AppImage` file), when that
///    folder is writable;
/// 4. otherwise the per-user folder (`%APPDATA%\GRID Reassembly`,
///    `~/Library/Application Support/GRID Reassembly`,
///    `$XDG_DATA_HOME/grid-reassembly`), with a `data_dir` log line saying why.
pub fn default_data_dir() -> PathBuf {
    static DEFAULT: OnceLock<PathBuf> = OnceLock::new();
    DEFAULT.get_or_init(choose_data_dir).clone()
}

fn choose_data_dir() -> PathBuf {
    if !cfg!(target_os = "android")
        && let Some(dir) = launcher_data_dir(std::env::var_os("RECOMPLAUNCHER_DATA"))
    {
        println!("data_dir mode=recomplauncher dir={}", dir.display());
        return dir;
    }
    if Path::new("local").is_dir() {
        return "local".into();
    }
    if cfg!(target_os = "android") {
        return platform_data_dir().unwrap_or_else(|| "local".into());
    }
    let anchor = std::env::current_exe().ok().and_then(|exe| {
        let appimage = std::env::var_os("APPIMAGE").filter(|_| cfg!(target_os = "linux"));
        portable_anchor(&exe, appimage.as_deref().map(Path::new))
    });
    let fallback = || platform_data_dir().unwrap_or_else(|| "local".into());
    let Some(anchor) = anchor else {
        let dir = fallback();
        println!("data_dir mode=per-user reason=no-executable-path dir={}", dir.display());
        return dir;
    };
    let portable = anchor.join(PORTABLE_DIR);
    match writable(&anchor, &portable) {
        Ok(()) => portable,
        Err(error) => {
            let dir = fallback();
            println!(
                "data_dir mode=per-user reason=not-writable portable={} error=\"{error}\" dir={}",
                portable.display(),
                dir.display()
            );
            dir
        }
    }
}

/// The data folder RecompLauncher gives a game it starts (`RECOMPLAUNCHER_DATA`,
/// its `{data}` = `{install}/recompdata`, made before the start): used when
/// set to an absolute path, so the launcher's install keeps everything DRIG
/// writes even without `--data-dir` and an unpacked AppImage never writes
/// under `{install}/usr/bin`. Unset (every start outside the launcher), the
/// data dir is chosen as before.
fn launcher_data_dir(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|dir| dir.is_absolute())
}

/// The folder the portable data folder goes in: the executable's folder;
/// on macOS the folder holding `NAME.app` when the executable is
/// `NAME.app/Contents/MacOS/EXE`; with a Linux AppImage (`$APPIMAGE`) the
/// folder of the `.AppImage` file, since the executable runs from a
/// read-only mount.
pub fn portable_anchor(exe: &Path, appimage: Option<&Path>) -> Option<PathBuf> {
    if let Some(image) = appimage.filter(|p| p.is_absolute()) {
        return image.parent().map(Path::to_path_buf);
    }
    let dir = exe.parent()?;
    let bundle = dir
        .parent()
        .filter(|contents| {
            dir.file_name().is_some_and(|n| n == "MacOS")
                && contents.file_name().is_some_and(|n| n == "Contents")
        })
        .and_then(Path::parent)
        .filter(|app| app.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")));
    match bundle {
        Some(app) => app.parent().map(Path::to_path_buf),
        None => Some(dir.to_path_buf()),
    }
}

/// Whether the portable folder can be used: it exists and takes a file, or
/// it does not exist yet and its parent takes a file (the probe is removed;
/// the folder itself is made by the first writer).
fn writable(anchor: &Path, portable: &Path) -> std::io::Result<()> {
    let probe_dir = if portable.is_dir() { portable } else { anchor };
    let probe = probe_dir.join(format!(".drig-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"")?;
    std::fs::remove_file(&probe)
}

fn platform_data_dir() -> Option<PathBuf> {
    let env = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        env("APPDATA").map(|p| p.join("GRID Reassembly"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/GRID Reassembly"))
    } else if cfg!(target_os = "android") {
        // App-specific external storage from the activity (P9).
        android_data_dir()
    } else {
        env("XDG_DATA_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".local/share")))
            .map(|p| p.join("grid-reassembly"))
    }
}

#[cfg(target_os = "android")]
fn android_data_dir() -> Option<PathBuf> {
    crate::android::data_dir()
}

#[cfg(not(target_os = "android"))]
fn android_data_dir() -> Option<PathBuf> {
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetalFx {
    Off,
    Spatial,
    Temporal,
}

/// `[video] upscaler`: how a phone stretches the scene to the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhoneUpscaler {
    /// A plain stretch.
    #[default]
    Bilinear,
    /// Snapdragon Game Super Resolution 2 (temporal_upscale.rs).
    Gsr2,
}

/// Values from the settings files. `None` keeps the built-in default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// Number of files actually selected by load; diagnostic admission provenance only.
    pub loaded_file_count: usize,
    pub root: Option<PathBuf>,
    /// `[game] mods`: the player's mods folder (docs/MODS.md). None: `<data dir>/mods`;
    /// an empty path: `off`. A relative path is relative to the data dir.
    pub mods: Option<PathBuf>,
    /// `[game] extra_content = off|packs|on`: the player's downloadable packs, and
    /// with `on` what the original holds without offering it (docs/DLC_PACKS.md).
    pub extra_content: Option<Content>,
    /// `[game] opening_film = on|off`: the original's film at the start (docs/FILMS.md). None: on.
    pub opening_film: Option<bool>,
    pub route: Option<String>,
    /// `[game] subroute`: a point-to-point route's direction, 0 (the
    /// `forwards` progress route) or 1 (`reverse`; docs/TOUGE.md).
    pub subroute: Option<u8>,
    /// `[game] car` / `opponent_cars` (docs/CAR_GENERALIZATION.md).
    pub car: Option<String>,
    /// `[game] livery`: the player's livery number (`livery_NN`; default 00).
    /// Numbers past the installation's are mod liveries (docs/MODS.md).
    pub livery: Option<usize>,
    /// The authored non-numbered hero package (`livery = hero`).
    pub livery_hero: bool,
    pub opponent_cars: Option<String>,
    /// `[game] opponent_liveries`: each opponent's livery package index
    /// (`livery_NN`), in car order (the career field, docs/CAREER_SCREEN.md).
    pub opponent_liveries: Option<Vec<usize>>,
    /// `[game] opponent_names`: each opponent's name on the HUD and the
    /// results, comma separated, in car order (the career field).
    pub opponent_names: Option<Vec<String>>,
    /// `[game] opponent_drivers`: each opponent's `driver.id` in car order,
    /// 0 for none (the career field), and `[game] teammate`: the team
    /// mate's opponent number from 1, 0 for none. The race engineer reads
    /// them (docs/SPEECH_AUDIO_RESEARCH.md); older profiles have neither.
    pub opponent_drivers: Option<Vec<i32>>,
    /// Career entrant team IDs in opponent order; 0 uses the driver's team.
    pub opponent_teams: Option<Vec<i32>>,
    /// The player's current team label (also used for a hired teammate).
    pub results_team: Option<String>,
    pub teammate: Option<usize>,
    /// `[game] career_event`: the career race's `event.id`, whose format, discipline and
    /// head-to-head flag set the AI difficulty (`grid_tools::ai_difficulty`).
    pub career_event: Option<i32>,
    /// `[game] team_livery`: the player's team livery, `pattern file,RRGGBB,RRGGBB,RRGGBB,number`
    /// (docs/TEAM_LIVERY.md). The player and the `teammate` car wear it when their model has a
    /// `livery_user` package.
    pub team_livery: Option<crate::team_livery::Design>,
    /// `[game] career_dirt`: the player car's carried starting dirt, 0..1
    /// (FIDELITY_BACKLOG row 144, grid_tools::career::carry). Written by the
    /// career screen for an owned car in the team livery.
    pub career_dirt: Option<f32>,
    /// `[game] career_damage`: the owned car's carried deformation snapshot
    /// as hex (0x32C bytes, 0x98A5E0; FIDELITY_BACKLOG row 144). Written by
    /// the career screen; the race restores it before the start.
    pub career_damage: Option<grid_tools::career::carry::Snapshot>,
    /// `[game] rival`: the career rival whose name tag shows (`leader`, an opponent number
    /// from 1, or 0 for none; name_tag.rs `RivalRule`, docs/RACE_HUD.md "Driver name tags").
    pub rival: Option<crate::name_tag::RivalRule>,
    /// `[game] rival_team`: the team (`team.id`, as in `opponent_teams`) that the driver offer
    /// asks to beat; its cars carry the name tags (name_tag.rs `TeamToBeat`).
    pub rival_team: Option<i32>,
    /// Generated Career profile: this event uses the generic grid reveal.
    pub career_grid_reveal: bool,
    /// What a driver's test offer asks for, for its intro.
    pub(crate) career_test_offer: Option<crate::race_start::TestTarget>,
    /// The car a career race's grid intro introduces (port car index, 0 the
    /// player) and why; the career screen draws it.
    pub career_introduces: Option<(usize, grid_tools::career::intro::Reason)>,
    /// The career race's options and kind, written by the career screen
    /// (`[game] career_mode`, `career_rank`, `career_star`,
    /// `career_pro_mode`, `career_head_camera`, `career_no_team`; docs/CAREER_SCREEN.md).
    pub career_rules: Option<crate::career_screen::Rules>,
    /// Generated by the Career event screen for generic Results.
    pub career_results_more_races: Option<bool>,
    /// Generated by the Race Day menu for the ordinary circuit-race flow.
    pub race_day_circuit_results: bool,
    /// `[game] audio_name`: the profile's audio name the race engineer says,
    /// `M_01`…`M_100`, `F_01`…`F_55` or `N_01`…`N_42` (language ids
    /// `commentary_name_*`), or `off` ("Disable Audio Name"): `Some(None)`.
    /// A name belongs to its language, English unless another stands before it
    /// (`french M_12`). Absent: `speech_sound::Voice::of`.
    pub audio_name: crate::voice_choice::AudioName,
    /// `[game] speech_language`: the voices; `None` (`auto`) is the installed
    /// game's own language.
    pub speech_language: Option<Voices>,
    /// `[game] player_name`: the player's first and last name (the original
    /// profile's `Player_FirstName`, `Player_LastName`, docs/RACE_HUD.md),
    /// shown on the results, the standings and the race HUD. Empty or absent
    /// shows "You".
    pub player_name: Option<String>,
    /// `[game] nationality`: the player's, by the database's name for it
    /// (`english`, `german`, `south_african`): the career's money and the
    /// player's flag follow it. Without one the money is in dollars.
    pub nationality: Option<String>,
    /// The career race's speech values, written by the career screen
    /// (docs/SPEECH_AUDIO_RESEARCH.md §19): `[game] speech_final_race`,
    /// `speech_final_event`, `speech_head_to_head`, `speech_one_two`, `speech_no_damage` (on/off),
    /// `speech_standing` (each car's points before this race, the player
    /// first), `speech_standing_absent` (the best points of the event's
    /// entrants not in this race), `speech_bonus_place`, and the career's
    /// `speech_race_wins` (races won before this one) and `speech_event_wins`
    /// (events won) and `speech_discipline_races` (touge, drift and derby races before this one,
    /// `T,D,B`) and `speech_wrecked_races` (earlier races that ended in a wreck). The points table is `[game] points`. Without any of them the race is not a
    /// career race for speech.
    pub career_speech: Option<grid_tools::speech::CareerRace>,
    /// `[game] race_song`: the song (1 to 8) of a career's key race, written by the career
    /// screen (`grid_tools::career::music`).
    pub race_song: Option<u32>,
    /// `[game] points`: the event's points table by finishing position
    /// (career races), shown in the results' Points column.
    pub points: Option<Vec<i32>>,
    /// `[game] series`: a free-race circuit series (`pro_tuned`, `touring`,
    /// `gt1`, ...; docs/SERIES.md): its cars and grid fill.
    pub series: Option<String>,
    /// `[game] series_seed`: the seed of the series' field and grid (career
    /// Le Mans races; `GRID_SERIES_SEED` overrides it, else the clock).
    pub series_seed: Option<u32>,
    /// A saved race to play instead of driving (`--saved-replay FILE`,
    /// replay/file.rs); the race above is the one it holds.
    pub saved_replay: Option<PathBuf>,
    /// `[game] online_host` or `online_join = ADDRESS:PORT`: a race with
    /// another program (`crate::online`); true for the host. Race Day writes
    /// it for one race.
    pub online: Option<(bool, String)>,
    /// `[game] online_guest = ADDRESS`: only this computer may join.
    pub online_guest: Option<std::net::IpAddr>,
    pub drive: bool,
    pub laps: Option<u32>,
    /// `[drive] time_limit`: seconds of a Freestyle drift event (90 in the
    /// career [D]) or of the Le Mans 24 Hours (`series = le_mans`, 720 in the
    /// career [D], docs/LE_MANS.md).
    pub time_limit: Option<f64>,
    /// `[drive] time_limit = none`: a Freestyle drift run that the player ends
    /// from the pause menu.
    pub no_time_limit: bool,
    /// `[drive] reset = start`: Reset Vehicle puts the car back on its start
    /// place (the Custom Race's drift areas).
    pub reset_to_start: bool,
    /// `[drive] realistic_tyres` and `realistic_brakes`: tyre temperature and
    /// brake fade, off by default (docs/HEAT_MODEL.md).
    pub heat: grid_tools::heat::Options,
    /// `[drive] drift_rivals`: the virtual rivals of a Drift GP or a
    /// freestyle drift (the career field's cars, named by
    /// `[game] opponent_names`); without it a Drift GP takes the free-race
    /// pool's count and a freestyle has none (docs/DISCIPLINES.md).
    pub drift_rivals: Option<usize>,
    /// `[drive] drift_base_result`: the summed `base_result_list` of the
    /// event's race (career drift events); without it the free-race pool's.
    pub drift_base_result: Option<f32>,
    /// `[drive] drift_rival_car`, `drift_rival_livery`: the car and livery
    /// a career Drift GP stages beside the player before and after the race
    /// (its last field driver's); a Race Day Drift GP takes its rival from
    /// the free-race field instead (race_start::drift_stage).
    pub drift_rival_car: Option<String>,
    pub drift_rival_livery: Option<usize>,
    /// `[drive] drift_later_rivals = CAR:LIVERY:DRIVER,...`: the rivals of the
    /// matches after this one in a career knockout, loaded with the race
    /// (crate::next_match).
    pub drift_later_rivals: Vec<(String, usize, i32)>,
    pub opponents: Option<usize>,
    pub grid_position: Option<usize>,
    /// `grid_position = front|middle|back|random`: the original's Race
    /// Options grid choice, placed when the field is known.
    pub grid_option: Option<GridOption>,
    pub ai_characteristics: Option<PathBuf>,
    /// `[drive] discipline`: `race` (default), `drift_battle`, `drift_grand_prix`
    /// or `drift_freestyle`
    /// (docs/DISCIPLINES.md).
    pub discipline: Option<String>,
    pub body_contacts: Option<Private>,
    pub body_events: Option<Private>,
    pub deformation: Option<Private>,
    /// `[assists]` and `[input]` text, in the assists-file grammar.
    pub assists: String,
    pub input: String,
    /// `[ai]` text, in the `--ai` grammar (grid_tools::ai_pacing::Settings).
    pub ai: String,
    /// `[sound] effects`, percent (the pause menu's Effects Volume).
    pub sound_effects: Option<u8>,
    /// `[sound] speech` / `music`, percent (the pause menu's Speech and
    /// Music Volume).
    pub sound_speech: Option<u8>,
    pub sound_music: Option<u8>,
    /// `[sound] race_music`: `off`, `key_events` (the default, as the original) or `on`
    /// (`grid_tools::music::Mode`).
    pub sound_race_music: Option<grid_tools::music::Mode>,
    /// `[sound] speakers`: `auto` (the default, voice_out::DEFAULT_SPEAKERS: the output device's
    /// layout), `mono`, `stereo`, `quad`, `5.1` or `7.1` (voice_out.rs; FIDELITY_BACKLOG rows
    /// 142, 177, 397, 398). The pause menu's Sound Setup has a Speakers row for it.
    pub sound_speakers: Option<String>,
    /// `[sound] hrtf`: on/off, the optional binaural headphone mode (crate grid-tools
    /// binaural.rs, docs/AUDIO_RESEARCH.md §43). Stereo output only; off by default, which
    /// keeps the original-like mix.
    pub sound_hrtf: Option<bool>,
    /// `[sound] extra_damage`: on (default) or off, the extra damage sounds
    /// (`grid_tools::extra_damage_audio`, docs/AUDIO_RESEARCH.md §60). Off is the original.
    pub sound_extra_damage: Option<bool>,
    /// `[osd]` Screen Setup of the pause menu: lap timer, race position,
    /// speed unit mph.
    pub osd_lap_timer: Option<bool>,
    pub osd_position: Option<bool>,
    pub osd_mph: Option<bool>,
    pub osd_minimap: Option<bool>,
    pub osd_dials: Option<bool>,
    /// `[osd] hud_scale`, `hud_margin_x`, `hud_margin_y`: the HUD's size and
    /// margins, percent (hud_layout.rs).
    pub osd_hud_scale: Option<u8>,
    pub osd_hud_margin_x: Option<crate::hud_layout::Margin>,
    pub osd_hud_margin_y: Option<crate::hud_layout::Margin>,
    /// `[osd] drift_meter`: `all` shows the drift meter in every view, not
    /// only in the original's two.
    pub osd_drift_meter_all: Option<bool>,
    /// `[osd] heat_display`: tyre and brake temperatures, off by default.
    pub osd_heat_display: Option<bool>,
    /// `[osd] corner_light`: the light beside the minimap.
    pub osd_corner_light: Option<crate::corner_light::CornerLight>,
    /// `[osd] rival_arrows`: the arrows for close rivals.
    pub osd_rival_arrows: Option<bool>,
    /// `[osd] fps`: the frame-rate counter (default on Android only).
    pub osd_fps: Option<bool>,
    /// `[update] check`: `ask`, `on` or `off` (docs/UPDATES.md; None: the
    /// build's default, update.rs `mode`).
    pub update_check: Option<String>,
    /// `[update] last_check`: Unix seconds of the last update request.
    pub update_last_check: Option<u64>,
    /// `[video] render_height`: `auto`, `native`, a share or rows (render_scale.rs).
    pub render_height: Option<crate::render_scale::RenderHeight>,
    /// `[video] render_height_fixed`: what "Render resolution" was set to
    /// before "Dynamic resolution" was switched on.
    pub render_height_fixed: Option<crate::render_scale::RenderHeight>,
    /// `[video] upscaler` (temporal_upscale.rs); phones only.
    pub upscaler: PhoneUpscaler,
    /// MetalFX for a scaled macOS view. Unset prefers Temporal, then Spatial.
    pub metalfx: Option<MetalFx>,
    /// `[video] render_height_version`: [`RENDER_HEIGHT_VERSION`] once the
    /// Video screen saved the height.
    pub render_height_version: Option<u32>,
    /// `[video] present_mode`, `refresh_hz` (`Some(None)` = system), `frame_latency`.
    pub present_mode: Option<bevy::window::PresentMode>,
    pub refresh_hz: Option<Option<f32>>,
    /// `[video] refresh_hz_version`: [`REFRESH_HZ_VERSION`] once the Video
    /// screen saved the refresh rate.
    pub refresh_hz_version: Option<u32>,
    pub frame_latency: Option<std::num::NonZero<u32>>,
    /// `[video] refresh_pacing`: auto, on or off (refresh_pace.rs).
    pub refresh_pacing: Option<crate::refresh_pace::Mode>,
    /// `[video] fps_limit`: off, below_refresh or frames per second
    /// (refresh_pace.rs `Limit`, docs/VRR.md).
    pub fps_limit: Option<crate::refresh_pace::Limit>,
    /// `[video] heat_protection`: on or off, phones only (thermal.rs).
    pub heat_protection: Option<bool>,
    /// `[video] anti_aliasing`: auto (None), smaa, off, taa or a DLAA/DLSS mode, the
    /// `--aa` names (graphics.rs `aa_code`). Applies at the next race.
    pub anti_aliasing: Option<u8>,
    /// `[video] look`, `track_grade`, `tint`, `bloom`, `vignette`: the
    /// Picture screen (picture.rs, rows 400-402); `None` keeps the default.
    pub look: Option<crate::graphics::Preset>,
    pub track_grade: Option<bool>,
    pub tint: Option<bool>,
    pub bloom: Option<bool>,
    pub vignette: Option<bool>,
    pub light_shafts: Option<crate::picture::Shafts>,
    pub mist: Option<crate::picture::Shafts>,
    /// `[video] shadows`: off, low, medium, high or ultra (shadow_layout.rs).
    pub shadows: Option<crate::shadow_layout::Quality>,
    /// `[graphics]`: the original's graphicsDetail preset and advanced options
    /// (graphics_options.rs, docs/GRAPHICS_OPTIONS.md).
    pub graphics_options: crate::graphics_options::Choice,
    /// `[video] window`: windowed or (borderless) fullscreen; the front end's
    /// window (`--fullscreen`, `--windowed`; docs/SETTINGS.md section 6).
    pub window: Option<WindowMode>,
    /// `[video] resolution = WxH`: the front end's window size (`--resolution`).
    pub window_resolution: Option<(u32, u32)>,
    /// `[diagnostics]` keys the player build ignored (crate::dev).
    pub ignored_diagnostics: usize,
    /// Optional general main-view display preferences; absent preserves current preset.
    pub tone_map: Option<String>,
    pub post_saturation: Option<f32>,
    /// `[camera] cockpit_fov`, `bonnet_fov`, `chase_fov`: degrees added to
    /// the original's FOV (camera::Fov, owner deviation row 103).
    pub cockpit_fov: Option<i32>,
    pub bonnet_fov: Option<i32>,
    pub chase_fov: Option<i32>,
    /// `[front_end] show`: the Race Options front end before the race
    /// (docs/DRIVER_AIDS.md); default on.
    pub front_end: Option<bool>,
    /// `[front_end] event_menu`: Android starts in the event menu
    /// (event_menu.rs); default on. The desktop opens it with `--menu`,
    /// and after a launcher race unless this is off (docs/SCREEN_FLOW.md).
    pub event_menu: Option<bool>,
    /// `[event]`: the event menu's last choice (`type`, `route`, `car`,
    /// `laps`, `opponents`, `time`, `direction`), read only by the menu.
    pub event: Vec<(String, String)>,
    pub diagnostics: Diagnostics,
}

/// `etc2`, `rgba8`, or on (= rgba8) / off (= automatic).
fn texture_path(key: &str, value: &str) -> Result<Option<String>, String> {
    match value.to_ascii_lowercase().as_str() {
        "etc2" => Ok(Some("etc2".into())),
        "rgba8" => Ok(Some("rgba8".into())),
        _ => on(key, value)
            .map(|on| on.then(|| "rgba8".into()))
            .map_err(|_| format!("setting `{key}` needs etc2, rgba8, on or off")),
    }
}

/// A name from `device_profile::NAMES`, or off.
fn device_profile(key: &str, value: &str) -> Result<Option<String>, String> {
    let value = value.to_ascii_lowercase();
    if crate::device_profile::NAMES.contains(&value.as_str()) {
        return Ok(Some(value));
    }
    match on(key, &value) {
        Ok(false) => Ok(None),
        _ => Err(format!("setting `{key}` needs {} or off", crate::device_profile::NAMES.join(", "))),
    }
}

fn on(key: &str, value: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => Err(format!("setting `{key}` needs on or off")),
    }
}

fn number(key: &str) -> String {
    format!("setting `{key}` needs a number")
}

/// `#` starts a comment at the start of a line or after whitespace, so paths
/// may contain `#`.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let cut = (0..bytes.len())
        .find(|&i| bytes[i] == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()));
    &line[..cut.unwrap_or(line.len())]
}

/// `touch = auto` -> `touch=auto`; lists such as `tcs=on, abs=off` stay.
fn joined_item(line: &str) -> String {
    line.split('=').map(str::trim).collect::<Vec<_>>().join("=")
}

impl Settings {
    pub fn new() -> Self {
        Self {
            diagnostics: Diagnostics::from_env(),
            ..Self::default()
        }
    }

    /// Forgets the race the files describe (cars, route, rules, the career's
    /// values) and keeps the player's own settings, for a saved replay.
    pub fn clear_race(&mut self) {
        let Self {
            route,
            subroute,
            car,
            livery,
            livery_hero,
            opponent_cars,
            opponent_liveries,
            opponent_names,
            opponent_drivers,
            opponent_teams,
            results_team,
            teammate,
            career_event,
            team_livery,
            career_dirt,
            career_damage,
            rival,
            career_grid_reveal,
            career_introduces,
            career_test_offer,
            race_song,
            career_rules,
            career_results_more_races,
            race_day_circuit_results,
            career_speech,
            points,
            series,
            series_seed,
            laps,
            time_limit,
            no_time_limit,
            reset_to_start,
            drift_rivals,
            drift_base_result,
            drift_rival_car,
            drift_rival_livery,
            opponents,
            grid_position,
            grid_option,
            discipline,
            online,
            online_guest,
            ..
        } = Self::default();
        *self = Self {
            route,
            subroute,
            car,
            livery,
            livery_hero,
            opponent_cars,
            opponent_liveries,
            opponent_names,
            opponent_drivers,
            opponent_teams,
            results_team,
            teammate,
            career_event,
            team_livery,
            career_dirt,
            career_damage,
            rival,
            career_grid_reveal,
            career_introduces,
            career_test_offer,
            race_song,
            career_rules,
            career_results_more_races,
            race_day_circuit_results,
            career_speech,
            points,
            series,
            series_seed,
            laps,
            time_limit,
            no_time_limit,
            reset_to_start,
            drift_rivals,
            drift_base_result,
            drift_rival_car,
            drift_rival_livery,
            opponents,
            grid_position,
            grid_option,
            discipline,
            online,
            online_guest,
            ..std::mem::take(self)
        };
    }

    /// Applies one settings file's text over the current values.
    pub fn apply(&mut self, text: &str, data_dir: &Path) -> Result<(), String> {
        let private_path = |value: &str| {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                data_dir.join(path)
            }
        };
        let mut section = String::from("assists");
        for (n, raw) in text.lines().enumerate() {
            let at = |e: String| format!("line {}: {e}", n + 1);
            let line = strip_comment(raw).trim();
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name.trim().to_ascii_lowercase();
                if ![
                    "assists",
                    "input",
                    "ai",
                    "game",
                    "drive",
                    "private",
                    "sound",
                    "osd",
                    "front_end",
                    "event",
                    "video",
                    "graphics",
                    "camera",
                    "diagnostics",
                    "update",
                ]
                .contains(&section.as_str())
                {
                    return Err(at(format!("unknown settings section [{name}]")));
                }
                continue;
            }
            let list = match section.as_str() {
                "assists" => Some(&mut self.assists),
                "input" => Some(&mut self.input),
                "ai" => Some(&mut self.ai),
                _ => None,
            };
            if let Some(list) = list {
                // These sections take `key=value` items split at spaces, so
                // the file's `key = value` form is joined first.
                list.push_str(&joined_item(line));
                list.push('\n');
                continue;
            }
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| at(format!("`{line}` needs key = value")))?;
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().trim_matches('"');
            let off = value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("none");
            let count = |v: &str| v.parse::<usize>().map_err(|_| number(&key));
            let private = |v: &str| {
                if off {
                    None
                } else if v.eq_ignore_ascii_case("derive") {
                    Some(Private::Derive)
                } else {
                    Some(Private::File(private_path(v)))
                }
            };
            match (section.as_str(), key.as_str()) {
                ("game", "root") => {
                    self.root = (!value.eq_ignore_ascii_case("auto")).then(|| value.into())
                }
                ("game", "mods") => {
                    self.mods = match value {
                        "auto" => None,
                        "off" => Some(PathBuf::new()),
                        dir_value => Some(data_dir.join(dir_value)),
                    }
                }
                ("game", "extra_content") => {
                    let content = Content::parse(value).ok_or("[game] extra_content must be off, packs or on")?;
                    self.extra_content = Some(content);
                }
                ("game", "opening_film") => self.opening_film = Some(on(&key, value).map_err(at)?),
                ("game", "route") => self.route = Some(value.into()),
                ("game", "subroute") => {
                    self.subroute = Some(
                        value
                            .parse()
                            .ok()
                            .filter(|s| *s <= 1)
                            .ok_or("[game] subroute must be 0 or 1")?,
                    )
                }
                ("game", "car") => self.car = Some(value.into()),
                ("game", "livery") => {
                    if value == "hero" {
                        self.livery_hero = true;
                        self.livery = None;
                    } else {
                        self.livery = Some(value.parse().map_err(|_| "[game] livery must be a livery number or hero")?);
                        self.livery_hero = false;
                    }
                }
                ("game", "opponent_cars") => self.opponent_cars = Some(value.into()),
                ("game", "online_host" | "online_join") => {
                    self.online = Some((key == "online_host", value.into()));
                }
                ("game", "online_guest") => {
                    self.online_guest = Some(value.parse().map_err(|_| "[game] online_guest must be an address")?);
                }
                ("game", "opponent_liveries") => {
                    self.opponent_liveries = Some(
                        value
                            .split(',')
                            .map(|v| v.trim().parse::<usize>())
                            .collect::<Result<_, _>>()
                            .map_err(|_| at("[game] opponent_liveries needs numbers".into()))?,
                    )
                }
                ("game", "points") => {
                    self.points = Some(
                        value
                            .split(',')
                            .map(|v| v.trim().parse::<i32>())
                            .collect::<Result<_, _>>()
                            .map_err(|_| at("[game] points needs numbers".into()))?,
                    )
                }
                ("game", "opponent_names") => {
                    self.opponent_names = Some(value.split(',').map(|v| v.trim().to_owned()).collect())
                }
                ("game", "opponent_drivers") => {
                    self.opponent_drivers = Some(
                        value
                            .split(',')
                            .filter(|v| !v.trim().is_empty())
                            .map(|v| v.trim().parse::<i32>())
                            .collect::<Result<_, _>>()
                            .map_err(|_| at("[game] opponent_drivers needs numbers".into()))?,
                    )
                }
                ("game", "opponent_teams") => {
                    self.opponent_teams = Some(
                        value.split(',').map(|s| s.trim().parse::<i32>())
                            .collect::<Result<Vec<_>, _>>()
                            .map_err(|_| at("[game] opponent_teams needs numbers".into()))?,
                    );
                }
                ("game", "results_team") => self.results_team = Some(value.to_owned()),
                ("game", "rival") => {
                    self.rival = crate::name_tag::RivalRule::parse(value)
                        .ok_or_else(|| at("[game] rival needs leader or an opponent number".into()))?
                }
                ("game", "rival_team") => {
                    self.rival_team =
                        Some(value.parse().map_err(|_| at("[game] rival_team needs a team number".into()))?)
                }
                ("game", "career_dirt") => {
                    let dirt: f32 = value.parse().map_err(|_| at("[game] career_dirt needs a number".into()))?;
                    if !(0. ..=1.).contains(&dirt) {
                        return Err(at("[game] career_dirt must be 0 to 1".into()));
                    }
                    self.career_dirt = Some(dirt);
                }
                ("game", "career_damage") => {
                    self.career_damage = Some(
                        grid_tools::career::carry::snapshot_from_hex(value)
                            .ok_or_else(|| at("[game] career_damage needs a 0x32C-byte hex snapshot".into()))?,
                    );
                }
                ("game", "team_livery") => {
                    self.team_livery = Some(crate::team_livery::Design::parse(value).map_err(|e| at(format!("[game] {e}")))?)
                }
                ("game", "career_introduces") => {
                    use grid_tools::career::intro::Reason;
                    let introduced = value.split_once(' ').and_then(|(car, speech)| {
                        let reason = Reason::ALL.into_iter().find(|reason| reason.speech() == speech.trim())?;
                        Some((car.parse().ok()?, reason))
                    });
                    self.career_introduces =
                        Some(introduced.ok_or_else(|| at("[game] career_introduces needs a car number and a speech event".into()))?);
                }
                ("game", "career_test_offer") => {
                    self.career_test_offer = Some(crate::race_start::TestTarget::parse(value)
                        .ok_or_else(|| at("[game] career_test_offer needs `speed MPH` or `lap SECONDS`".into()))?);
                }
                ("game", "career_grid_reveal") => {
                    self.career_grid_reveal = on(&key, value).map_err(at)?;
                }
                ("game", "career_mode" | "career_rank" | "career_star" | "career_pro_mode" | "career_head_camera"
                    | "career_no_team") => {
                    self.career_rules.get_or_insert_default().set(&key, value).map_err(at)?;
                }
                ("game", "career_results_more_races") => {
                    self.career_results_more_races = Some(on(&key, value).map_err(at)?);
                }
                ("game", "race_day_circuit_results") => {
                    self.race_day_circuit_results = on(&key, value).map_err(at)?;
                }
                ("game", "race_song") => {
                    let song = value.trim().parse().ok().filter(|n| (1..=grid_tools::music::SONGS).contains(n));
                    self.race_song = Some(song.ok_or_else(|| at("[game] race_song needs 1 to 8".into()))?);
                }
                ("game", "career_event") => {
                    self.career_event =
                        Some(value.parse().map_err(|_| at("[game] career_event needs an event id".into()))?)
                }
                ("game", "teammate") => {
                    self.teammate =
                        Some(value.parse().map_err(|_| at("[game] teammate needs an opponent number".into()))?)
                }
                // Before the career's `speech_*` values.
                ("game", "speech_language") => {
                    self.speech_language = if value.trim().eq_ignore_ascii_case("auto") {
                        None
                    } else {
                        Some(Voices::parse(value.trim()).ok_or_else(|| {
                            at("[game] speech_language needs auto, english, french, german, italian or spanish".into())
                        })?)
                    };
                }
                ("game", key) if key.starts_with("speech_") => {
                    let c = self.career_speech.get_or_insert_with(Default::default);
                    let int = |v: &str| v.trim().parse::<i32>().map_err(|_| at(format!("[game] {key} needs a number")));
                    match key {
                        "speech_final_race" => c.final_race = on(key, value).map_err(at)?,
                        "speech_final_event" => c.final_event = on(key, value).map_err(at)?,
                        "speech_intro_race" => c.intro_race = on(key, value).map_err(at)?,
                        "speech_head_to_head" => c.head_to_head = on(key, value).map_err(at)?,
                        "speech_one_two" => c.one_two = on(key, value).map_err(at)?,
                        "speech_no_damage" => c.no_damage = on(key, value).map_err(at)?,
                        "speech_offer_intro" => c.offer_intro = value.to_string(),
                        "speech_sponsor_no_damage" => c.sponsor_no_damage = on(key, value).map_err(at)?,
                        "speech_standing" => {
                            c.standing = value.split(',').filter(|v| !v.trim().is_empty()).map(int).collect::<Result<_, _>>()?
                        }
                        "speech_standing_absent" => c.absent_best = Some(int(value)?),
                        "speech_discipline_races" => {
                            let counts: Vec<u32> = value
                                .split(',')
                                .map(|v| v.trim().parse().map_err(|_| at("[game] speech_discipline_races needs three counts".into())))
                                .collect::<Result<_, _>>()?;
                            let counts = counts.try_into().map_err(|_| at("[game] speech_discipline_races needs three counts".into()))?;
                            c.discipline_races = Some(counts);
                        }
                        "speech_bonus_place" => c.bonus_place = int(value)?,
                        "speech_race_wins" | "speech_event_wins" | "speech_wrecked_races" => {
                            let wins = value
                                .trim()
                                .parse::<u32>()
                                .map_err(|_| at(format!("[game] {key} needs a count")))?;
                            if key == "speech_race_wins" {
                                c.race_wins = Some(wins);
                            } else if key == "speech_wrecked_races" {
                                c.wrecked_races = wins;
                            } else {
                                c.event_wins = Some(wins);
                            }
                        }
                        _ => return Err(at(format!("unknown setting `{key}`"))),
                    }
                }
                ("game", "player_name") => {
                    let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
                    if name.chars().count() > PLAYER_NAME_MAX {
                        return Err(at(format!("[game] player_name needs at most {PLAYER_NAME_MAX} characters")));
                    }
                    self.player_name = (!name.is_empty()).then_some(name);
                }
                ("game", "nationality") => {
                    let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
                    self.nationality = (!name.is_empty()).then_some(name);
                }
                ("game", "audio_name") => {
                    let (language, name) = value.trim().rsplit_once(' ').unwrap_or(("english", value.trim()));
                    let language = Voices::parse(language.trim());
                    self.audio_name = Some(match (language, NameId::parse(name)) {
                        _ if name == "off" => None,
                        (Some(language), Some(id)) => Some((language, id)),
                        _ => return Err(at("[game] audio_name needs M_nn, F_nn, N_nn (french M_nn for another language) or off".into())),
                    });
                }
                ("game", "series") => {
                    // `scene_args::parse` checks the name: the extra content, whose
                    // series count too, is read after the settings.
                    self.series = Some(value.to_ascii_lowercase());
                }
                ("game", "series_seed") => {
                    self.series_seed = Some(value.parse::<u32>().map_err(|_| at(number(&key)))?)
                }
                ("drive", "enabled") => self.drive = on(&key, value).map_err(at)?,
                ("drive", "time_limit") => {
                    self.no_time_limit = value.eq_ignore_ascii_case("none");
                    let seconds = if self.no_time_limit {
                        0.
                    } else {
                        value.parse::<f64>().map_err(|_| at(number(&key)))?
                    };
                    self.time_limit = (seconds > 0.).then_some(seconds);
                }
                ("drive", "reset") => {
                    self.reset_to_start = match value {
                        "start" => true,
                        "track" => false,
                        _ => return Err(at("reset must be start or track".into())),
                    }
                }
                ("drive", "realistic_tyres") => self.heat.tyres = on(&key, value).map_err(at)?,
                ("drive", "realistic_brakes") => self.heat.brakes = on(&key, value).map_err(at)?,
                ("drive", "drift_rivals") => {
                    let n = count(value).map_err(at)?;
                    self.drift_rivals = Some(n);
                }
                ("drive", "drift_rival_car") => self.drift_rival_car = Some(value.to_owned()),
                ("drive", "drift_rival_livery") => {
                    self.drift_rival_livery = Some(value.parse::<usize>().map_err(|_| at(number(&key)))?)
                }
                ("drive", "drift_later_rivals") => {
                    let rival = |text: &str| {
                        let mut parts = text.trim().split(':');
                        let (car, livery, driver) = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
                        (!car.is_empty() && parts.next().is_none()).then(|| (car.to_owned(), livery, driver))
                    };
                    self.drift_later_rivals = value.split(',').map(rival).collect::<Option<_>>()
                        .ok_or_else(|| at("drift_later_rivals needs CAR:LIVERY:DRIVER, separated by commas".into()))?;
                }
                ("drive", "drift_base_result") => {
                    let score = value.parse::<f32>().map_err(|_| at(number(&key)))?;
                    self.drift_base_result = (score > 0.).then_some(score);
                }
                ("drive", "laps") => {
                    let laps = value.parse::<u32>().map_err(|_| at(number(&key)))?;
                    self.laps = (laps > 0).then_some(laps);
                }
                ("drive", "opponents") => {
                    let n = count(value).map_err(at)?;
                    self.opponents = (n > 0).then_some(n);
                }
                ("drive", "grid_position") => {
                    self.grid_option = GridOption::parse(value);
                    self.grid_position = if self.grid_option.is_some() || value == "0" {
                        None
                    } else {
                        Some(count(value).map_err(|_| {
                            at("`grid_position` needs a slot number, front, middle, back or random".into())
                        })?)
                    };
                }
                ("drive", "discipline") => match value.to_ascii_lowercase().as_str() {
                    d @ ("race" | "drift_battle" | "drift_grand_prix" | "drift_freestyle"
                    | "pro_touge" | "midnight_touge" | "demolition_derby") => {
                        self.discipline = Some(d.into())
                    }
                    _ => {
                        return Err(at(
                            "`discipline` needs race, drift_battle, drift_grand_prix, drift_freestyle, pro_touge, midnight_touge or demolition_derby"
                                .into(),
                        ));
                    }
                },
                ("drive", "ai_characteristics") => {
                    self.ai_characteristics = (!off).then(|| private_path(value))
                }
                ("private", "body_contacts") => self.body_contacts = private(value),
                ("private", "body_events") => self.body_events = private(value),
                ("private", "deformation") => self.deformation = private(value),
                ("sound", "speakers") => {
                    if crate::voice_out::Speakers::parse(value).is_none() {
                        return Err(at("`speakers` needs auto, mono, stereo, quad, 5.1 or 7.1".into()));
                    }
                    self.sound_speakers = Some(value.trim().to_string());
                }
                ("sound", "hrtf") => self.sound_hrtf = Some(on(&key, value).map_err(at)?),
                ("sound", "extra_damage") => self.sound_extra_damage = Some(on(&key, value).map_err(at)?),
                ("sound", "race_music") => {
                    self.sound_race_music = Some(
                        grid_tools::music::Mode::parse(value.trim())
                            .ok_or_else(|| at("`race_music` needs off, key_events or on".into()))?,
                    );
                }
                ("sound", "effects" | "speech" | "music") => {
                    let v = count(value).map_err(at)?;
                    if v > 100 {
                        return Err(at(format!("`{key}` must be 0..100")));
                    }
                    *match key.as_str() {
                        "effects" => &mut self.sound_effects,
                        "speech" => &mut self.sound_speech,
                        _ => &mut self.sound_music,
                    } = Some(v as u8);
                }
                ("osd", "lap_timer") => self.osd_lap_timer = Some(on(&key, value).map_err(at)?),
                ("osd", "position") => self.osd_position = Some(on(&key, value).map_err(at)?),
                ("osd", "minimap") => self.osd_minimap = Some(on(&key, value).map_err(at)?),
                ("osd", "dials") => self.osd_dials = Some(on(&key, value).map_err(at)?),
                ("osd", "corner_light") => {
                    let light = crate::corner_light::CornerLight::parse(value);
                    self.osd_corner_light =
                        Some(light.ok_or_else(|| at("`corner_light` needs original, colours or off".into()))?)
                }
                ("osd", "rival_arrows") => self.osd_rival_arrows = Some(on(&key, value).map_err(at)?),
                ("osd", "hud_scale") => {
                    use crate::hud_layout::SCALE;
                    let v = value.trim_end_matches('%').trim().parse::<u8>().ok().filter(|v| SCALE.contains(v));
                    let Some(v) = v else {
                        return Err(at(format!("`{key}` must be {}..{}", SCALE.start(), SCALE.end())));
                    };
                    self.osd_hud_scale = Some(v);
                }
                ("osd", "hud_margin_x" | "hud_margin_y") => {
                    use crate::hud_layout::{MARGIN, Margin};
                    let Some(v) = Margin::parse(value.trim()) else {
                        return Err(at(format!("`{key}` must be original or {}..{}", MARGIN.start(), MARGIN.end())));
                    };
                    *if key == "hud_margin_x" { &mut self.osd_hud_margin_x } else { &mut self.osd_hud_margin_y } = Some(v);
                }
                ("osd", "fps") => self.osd_fps = Some(on(&key, value).map_err(at)?),
                ("video", "present_mode") => {
                    self.present_mode = Some(crate::render_scale::present_mode(value).map_err(at)?)
                }
                ("video", "refresh_hz") => {
                    self.refresh_hz = Some(crate::render_scale::refresh_hz(value).map_err(at)?)
                }
                ("video", "frame_latency") => {
                    self.frame_latency = Some(crate::render_scale::frame_latency(value).map_err(at)?)
                }
                ("video", "refresh_pacing") => {
                    self.refresh_pacing = Some(crate::refresh_pace::Mode::parse(value).map_err(at)?)
                }
                ("video", "fps_limit") => {
                    self.fps_limit = Some(crate::refresh_pace::Limit::parse(value).map_err(at)?)
                }
                ("video", "heat_protection") => self.heat_protection = Some(on(&key, value).map_err(at)?),
                ("video", "anti_aliasing") if value == "auto" => self.anti_aliasing = None,
                ("video", "anti_aliasing") => {
                    self.anti_aliasing = Some(crate::graphics::aa_code(value).ok_or_else(|| {
                        at("anti_aliasing needs auto, smaa, off, taa, dlaa, dlss-quality, dlss-balanced, dlss-performance or dlss-ultra-performance".into())
                    })?)
                }
                ("video", "look") => {
                    self.look = Some(crate::graphics::Preset::parse(value)
                        .map_err(|_| at("look needs enhanced or baseline".into()))?)
                }
                ("video", "track_grade") => self.track_grade = Some(on(&key, value).map_err(at)?),
                ("video", "tint") => self.tint = Some(on(&key, value).map_err(at)?),
                ("video", "bloom") => self.bloom = Some(on(&key, value).map_err(at)?),
                ("video", "vignette") => self.vignette = Some(on(&key, value).map_err(at)?),
                ("video", "light_shafts") => {
                    self.light_shafts = Some(crate::picture::Shafts::parse(value)
                        .ok_or_else(|| at("light_shafts needs original, 0.25, 0.5 or 1".into()))?)
                }
                ("video", "mist") => {
                    self.mist = Some(crate::picture::Shafts::parse(value)
                        .ok_or_else(|| at("mist needs original, 0.25, 0.5 or 1".into()))?)
                }
                ("video", "tone_map") => {
                    let mut display = crate::graphics::Settings::default();
                    display.tone_map(value).map_err(|e| at(e.into()))?;
                    self.tone_map = Some(value.into());
                }
                ("video", "post_saturation") => {
                    let mut display = crate::graphics::Settings::default();
                    display.post_saturation(value).map_err(|e| at(e.into()))?;
                    self.post_saturation = display.post_saturation_override;
                }
                ("video", "shadows") => {
                    self.shadows = Some(crate::shadow_layout::Quality::parse(value).map_err(at)?)
                }
                ("video", "window") => {
                    self.window = Some(match value {
                        "windowed" => WindowMode::Windowed,
                        "fullscreen" => WindowMode::Fullscreen,
                        _ => return Err(at("`window` is windowed or fullscreen".into())),
                    })
                }
                ("video", "resolution") => {
                    self.window_resolution = Some(
                        parse_size(value)
                            .ok_or_else(|| at("`resolution` is WIDTHxHEIGHT, e.g. 1920x1080".into()))?,
                    )
                }
                ("video", "upscaler") => {
                    self.upscaler = match value.to_ascii_lowercase().as_str() {
                        "bilinear" => PhoneUpscaler::Bilinear,
                        "gsr2" => PhoneUpscaler::Gsr2,
                        _ => return Err(at("upscaler needs bilinear or gsr2".into())),
                    };
                }
                ("video", "metalfx") => {
                    self.metalfx = Some(match value.to_ascii_lowercase().as_str() {
                        "temporal" => MetalFx::Temporal,
                        "spatial" | "on" | "true" | "1" | "yes" => MetalFx::Spatial,
                        "off" | "false" | "0" | "no" => MetalFx::Off,
                        _ => return Err(at("metalfx needs spatial, temporal, on or off".into())),
                    });
                }
                ("video", "render_height") => {
                    self.render_height = Some(crate::render_scale::RenderHeight::parse(value).map_err(at)?)
                }
                ("video", "render_height_fixed") => {
                    use crate::render_scale::RenderHeight;
                    let height = RenderHeight::parse(value).ok().filter(|height| *height != RenderHeight::Auto);
                    self.render_height_fixed =
                        Some(height.ok_or_else(|| at("render_height_fixed needs native, 50%..100% or 240..4320 rows".into()))?);
                }
                ("video", "render_height_version") => {
                    self.render_height_version = Some(
                        value
                            .parse()
                            .map_err(|_| at("`render_height_version` needs a number".into()))?,
                    )
                }
                ("video", "refresh_hz_version") => {
                    self.refresh_hz_version = Some(
                        value
                            .parse()
                            .map_err(|_| at("`refresh_hz_version` needs a number".into()))?,
                    )
                }
                ("osd", "drift_meter") => {
                    self.osd_drift_meter_all = Some(match value.to_ascii_lowercase().as_str() {
                        "original" => false,
                        "all" => true,
                        _ => return Err(at("`drift_meter` needs original or all".into())),
                    })
                }
                ("osd", "heat_display") => self.osd_heat_display = Some(on(&key, value).map_err(at)?),
                ("osd", "speed_units") => {
                    self.osd_mph = Some(match value.to_ascii_lowercase().as_str() {
                        "kph" | "km/h" => false,
                        "mph" => true,
                        _ => return Err(at("`speed_units` needs kph or mph".into())),
                    })
                }
                ("front_end", "show") => self.front_end = Some(on(&key, value).map_err(at)?),
                ("update", "check") => {
                    let v = value.to_ascii_lowercase();
                    if !["ask", "on", "off"].contains(&v.as_str()) {
                        return Err(at("`check` needs ask, on or off".into()));
                    }
                    self.update_check = Some(v);
                }
                ("update", "last_check") => {
                    self.update_last_check = Some(value.parse().map_err(|_| at(number(&key)))?)
                }
                ("camera", "cockpit_fov" | "bonnet_fov" | "chase_fov") => {
                    *match key.as_str() {
                        "cockpit_fov" => &mut self.cockpit_fov,
                        "bonnet_fov" => &mut self.bonnet_fov,
                        _ => &mut self.chase_fov,
                    } = Some(crate::camera::Fov::parse(value).map_err(|e| at(format!("`{key}`: {e}")))?);
                }
                ("front_end", "event_menu") => {
                    self.event_menu = Some(on(&key, value).map_err(at)?)
                }
                (
                    "event",
                    "type" | "route" | "car" | "laps" | "opponents" | "time" | "direction" | "difficulty"
                    | "grid" | "livery" | "rivals" | "address",
                ) => {
                    self.event.retain(|(k, _)| *k != key);
                    self.event.push((key.to_string(), value.to_string()));
                }
                ("graphics", key) => self.graphics_options.set(key, value).map_err(at)?,
                ("diagnostics", key) if crate::dev::ENABLED => self.diagnostics.set(key, value).map_err(at)?,
                // The player build runs the default path (row 132).
                ("diagnostics", _) => self.ignored_diagnostics += 1,
                (section, key) => {
                    return Err(at(format!("unknown setting `{key}` in [{section}]")));
                }
            }
        }
        Ok(())
    }

    /// The `[camera]` FOV offsets over [`crate::camera::Fov::DEFAULT`].
    pub fn fov(&self) -> crate::camera::Fov {
        let d = crate::camera::Fov::DEFAULT;
        crate::camera::Fov {
            cockpit: self.cockpit_fov.unwrap_or(d.cockpit),
            bonnet: self.bonnet_fov.unwrap_or(d.bonnet),
            chase: self.chase_fov.unwrap_or(d.chase),
        }
    }

    /// The render height in use. With the mobile preset a height saved before
    /// `auto` existed (no [`RENDER_HEIGHT_VERSION`]) reads as `auto` (F559:
    /// the Video screen offered only fixed heights then).
    pub fn video_render_height(&self) -> crate::render_scale::RenderHeight {
        use crate::render_scale::RenderHeight;
        let current = self.render_height_version.unwrap_or(0) >= RENDER_HEIGHT_VERSION;
        match self.render_height {
            Some(_) if crate::mobile::enabled() && !current => RenderHeight::Auto,
            Some(height) => height,
            None => RenderHeight::platform_default(),
        }
    }

    /// "Render resolution": the height in use, or the one that comes back
    /// when "Dynamic resolution" is switched off.
    pub fn video_fixed_height(&self) -> crate::render_scale::RenderHeight {
        use crate::render_scale::RenderHeight;
        match self.video_render_height() {
            RenderHeight::Auto => self.render_height_fixed.unwrap_or_else(RenderHeight::platform_fixed),
            fixed => fixed,
        }
    }

    /// `[video] refresh_pacing`, default `auto`.
    pub fn video_refresh_pacing(&self) -> crate::refresh_pace::Mode {
        self.refresh_pacing.unwrap_or_default()
    }

    /// `[video] fps_limit`, default off.
    pub fn video_fps_limit(&self) -> crate::refresh_pace::Limit {
        self.fps_limit.unwrap_or_default()
    }

    /// The refresh rate in use, also the frame cap on Android. With the
    /// mobile preset the default is 60 Hz, and `system` saved before the
    /// default existed (no [`REFRESH_HZ_VERSION`]) reads as 60 Hz too.
    pub fn video_refresh_hz(&self) -> Option<f32> {
        self.refresh_hz_for(crate::mobile::enabled())
    }

    fn refresh_hz_for(&self, mobile: bool) -> Option<f32> {
        let current = self.refresh_hz_version.unwrap_or(0) >= REFRESH_HZ_VERSION;
        match self.refresh_hz {
            Some(Some(hz)) => Some(hz),
            Some(None) if current || !mobile => None,
            _ if mobile => Some(MOBILE_REFRESH_HZ),
            _ => None,
        }
    }

    pub fn assists(&self) -> Result<grid_tools::source_vehicle::assists::Assists, String> {
        grid_tools::source_vehicle::assists::Assists::parse(&self.assists)
    }

    pub fn ai(&self) -> Result<grid_tools::ai_pacing::Settings, String> {
        grid_tools::ai_pacing::Settings::parse(&self.ai)
    }

    pub fn input(&self) -> Result<crate::input::Settings, String> {
        crate::input::Settings::parse(&self.input)
    }
}

/// `[assists]` keys the Driver Aids screen owns.
const AID_KEYS: [&str; 14] = [
    "tcs",
    "traction",
    "traction_control",
    "stability",
    "stability_control",
    "scs",
    "esp",
    "braking",
    "braking_assist",
    "brake",
    "abs",
    "gearbox",
    "transmission",
    "gears",
];

/// `text` (a settings file) with the Driver Aids choice saved: earlier
/// traction, stability, braking and gearbox items are removed from the
/// `[assists]` lines and one line with the new values ends the section (later
/// keys win). Everything else, comments included, is kept.
pub fn with_driver_aids(text: &str, aids: &grid_tools::source_vehicle::assists::Assists) -> String {
    use grid_tools::source_vehicle::assists::Transmission;
    let line = format!(
        "tcs={} stability={} braking={} gearbox={}",
        aids.traction_control,
        if aids.stability_control { "on" } else { "off" },
        aids.braking_assist,
        match aids.transmission {
            Transmission::Automatic => "automatic",
            Transmission::Manual => "manual",
        }
    );
    with_items(text, "assists", &AID_KEYS, line)
}

/// `text` with the items of an item-grammar section (`[assists]`,
/// `[input]`: `key=value` items separated by spaces or commas) replaced:
/// every `owned` item is removed from that section's lines and `line` ends
/// the section (later keys win). Everything else, comments included, is
/// kept.
pub fn with_items(text: &str, section: &str, owned: &[&str], line: String) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::from("assists");
    // The new line goes after the section's last line.
    let mut end = None;
    for raw in text.lines() {
        let body = strip_comment(raw);
        let trimmed = body.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current = name.trim().to_ascii_lowercase();
            out.push(raw.to_owned());
            if current == section {
                end = Some(out.len());
            }
            continue;
        }
        if current != section {
            out.push(raw.to_owned());
            continue;
        }
        // `key = value` counts as one item, as the reader joins it (F370).
        let joined = joined_item(trimmed);
        let items: Vec<&str> = joined
            .split([',', ' ', '\t', ';'])
            .filter(|i| !i.is_empty())
            .collect();
        let kept: Vec<&str> = items
            .iter()
            .copied()
            .filter(|i| {
                let key = i.split_once('=').map_or(*i, |(k, _)| k).to_ascii_lowercase();
                !owned.contains(&key.as_str())
            })
            .collect();
        if kept.len() == items.len() {
            out.push(raw.to_owned());
        } else if !kept.is_empty() {
            // A kept comment needs whitespace before its `#`.
            let comment = raw[body.len()..].trim_start();
            out.push(if comment.is_empty() {
                kept.join(" ")
            } else {
                format!("{} {comment}", kept.join(" "))
            });
        } else if body.len() < raw.len() {
            // Only its comment is left.
            out.push(raw[body.len()..].trim_start().to_owned());
        } else {
            continue;
        }
        if !raw.trim().is_empty() {
            end = Some(out.len());
        }
    }
    match end {
        _ if line.is_empty() => {}
        Some(at) => out.insert(at, line),
        None => {
            out.push(format!("[{section}]"));
            out.push(line);
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// `text` with `key = value` lines of one line-grammar section (`[osd]`,
/// `[video]`) set: an existing key line is rewritten in place (its comment
/// kept; later duplicates dropped), a `None` value removes the key, and
/// missing keys go after the section's last line, or into a new section at
/// the end. Everything else, comments included, is kept.
pub fn with_keys(text: &str, section: &str, keys: &[(&str, Option<String>)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::from("assists");
    let mut end = None;
    let mut written = vec![false; keys.len()];
    for raw in text.lines() {
        let body = strip_comment(raw);
        let trimmed = body.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current = name.trim().to_ascii_lowercase();
            out.push(raw.to_owned());
            if current == section {
                end = Some(out.len());
            }
            continue;
        }
        if current == section {
            let key = trimmed
                .split_once('=')
                .map(|(k, _)| k.trim().to_ascii_lowercase());
            if let Some(i) = key.and_then(|k| keys.iter().position(|(name, _)| *name == k)) {
                if let (Some(value), false) = (&keys[i].1, written[i]) {
                    out.push(format!("{} = {value}{}", keys[i].0, &raw[body.trim_end().len()..]));
                    written[i] = true;
                    end = Some(out.len());
                }
                continue;
            }
            out.push(raw.to_owned());
            if !raw.trim().is_empty() {
                end = Some(out.len());
            }
            continue;
        }
        out.push(raw.to_owned());
    }
    let missing: Vec<String> = keys
        .iter()
        .zip(&written)
        .filter_map(|((name, value), done)| match (value, done) {
            (Some(v), false) => Some(format!("{name} = {v}")),
            _ => None,
        })
        .collect();
    if !missing.is_empty() {
        match end {
            Some(at) => {
                for (i, line) in missing.into_iter().enumerate() {
                    out.insert(at + i, line);
                }
            }
            None => {
                out.push(format!("[{section}]"));
                out.extend(missing);
            }
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// `[video] render_height_version` the Video screen writes: 2 since F559
/// added `auto` (older saved heights are migrated once on Android).
pub const RENDER_HEIGHT_VERSION: u32 = 2;

/// `[video] refresh_hz_version` the Video screen writes: 1 since the 60 Hz
/// mobile default (an older saved `system` reads as 60 Hz on Android).
pub const REFRESH_HZ_VERSION: u32 = 1;

/// Default refresh rate and frame cap with the mobile preset (owner, 2026-10-28:
/// target 60 FPS on the phone and do not go above it). AUTHORED.
pub const MOBILE_REFRESH_HZ: f32 = 60.;

/// The Video screen's choice (front_end.rs) as settings keys: `[osd] fps`
/// and `[video] render_height / present_mode / refresh_hz / frame_latency`.
/// Saves a player file (settings, profile, event) by writing a temp file beside it and
/// renaming it over the target. A crash cannot leave half a file, and a file the game may
/// not write in place is still replaced while the folder is the game's own: on Android a
/// file put there by `adb push` belongs to the shell user with mode 644, so writing it in
/// place failed with "Permission denied" and Continue could not start a race (F948). A
/// symbolic link is written through, and where the rename fails the old in-place write
/// is tried.
pub fn write_replacing(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static TEMP: AtomicU32 = AtomicU32::new(0);
    let bytes = bytes.as_ref();
    let link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let Some(name) = path.file_name().filter(|_| !link) else {
        return std::fs::write(path, bytes);
    };
    let temp = path.with_file_name(format!(
        ".{}.{}-{}.tmp",
        name.to_string_lossy(),
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    match std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, path)) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = std::fs::remove_file(&temp);
            std::fs::write(path, bytes)
        }
    }
}

pub fn save_video(path: &Path, video: &crate::front_end::Video) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(path) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let new = with_keys(&old, "osd", &[("fps", Some(if video.fps { "on" } else { "off" }.into()))]);
    let new = with_keys(&new, "video", &video.keys());
    let new = with_keys(&new, "camera", &video.camera_keys());
    let new = with_keys(&new, "graphics", &video.graphics.keys());
    let mut check = Settings::new();
    check.apply(&new, path.parent().unwrap_or(Path::new(".")))?;
    if crate::front_end::Video::from_settings(&check) != *video {
        return Err("saved video settings do not read back".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_replacing(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

/// Saves the Driver Aids choice in the settings file `path`
/// (`<data dir>/settings.ini`).
pub fn save_driver_aids(
    path: &Path,
    aids: &grid_tools::source_vehicle::assists::Assists,
) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(path) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let new = with_driver_aids(&old, aids);
    // The result must still be a valid settings file with these aids.
    let mut check = Settings::new();
    check.apply(&new, path.parent().unwrap_or(Path::new(".")))?;
    let back = check.assists()?;
    let owned = |a: &grid_tools::source_vehicle::assists::Assists| {
        (a.traction_control, a.stability_control, a.braking_assist, a.transmission)
    };
    if owned(&back) != owned(aids) {
        return Err("saved driver aids do not read back".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_replacing(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

/// `[input]` keys the pause menu's Advanced screen owns.
const TUNE_KEYS: [&str; 6] = [
    "steering_deadzone",
    "steering_saturation",
    "accelerate_deadzone",
    "accelerate_saturation",
    "brake_deadzone",
    "brake_saturation",
];

/// The `[input]` keys of [`crate::input::Settings`].
const INPUT_KEYS: [&str; 39] = [
    "device",
    "button_pictures",
    "device_type",
    "steering_deadzone",
    "steering_saturation",
    "accelerate_deadzone",
    "accelerate_saturation",
    "brake_deadzone",
    "brake_saturation",
    "touch",
    "touch_steering",
    "touch_sensitivity",
    "touch_dead_zone",
    "touch_mirrored",
    "touch_layout",
    "tilt",
    "tilt_max_angle",
    "tilt_neutral",
    "tilt_smoothing",
    "force_feedback",
    "feedback_force",
    "feedback_friction",
    "feedback_effects",
    "wheel_accelerate",
    "wheel_brake",
    "wheel_pedals",
    "wheel_gear_up",
    "wheel_gear_down",
    "wheel_handbrake",
    "wheel_view",
    "wheel_gear1",
    "wheel_gear2",
    "wheel_gear3",
    "wheel_gear4",
    "wheel_gear5",
    "wheel_gear6",
    "wheel_gear_reverse",
    "wheel_handbrake_axis",
    "wheel_trace",
];

/// Saves the `[input]` settings in the settings file `path` (PC Settings >
/// Controls, input_options.rs); a default leaves no key.
pub fn save_input(path: &Path, input: &crate::input::Settings) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(path) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let text = input.to_string();
    let items: Vec<&str> = text.split(',').filter(|i| *i != "device=auto").collect();
    let bindings = crate::bindings::Bindings::keys();
    let owned: Vec<&str> = INPUT_KEYS.into_iter().chain(bindings.iter().map(String::as_str)).collect();
    let new = with_items(&old, "input", &owned, items.join(" "));
    // The result must still be a valid settings file with these settings.
    let mut check = Settings::new();
    check.apply(&new, path.parent().unwrap_or(Path::new(".")))?;
    if check.input()? != *input {
        return Err("saved input settings do not read back".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_replacing(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

/// Saves the pause menu's options in the settings file `path`
/// (`<data dir>/settings.ini`), as the original autosaves its profile when
/// a settings screen is left (`*_st_*_autosave`, docs/PAUSE_MENU.md):
/// `[sound] effects / speech / music / race_music / speakers / hrtf / extra_damage` (`speakers` only when not `auto`),
/// `[game] extra_content` (only when not the default), `speech_language`, `audio_name` and `nationality` (only when chosen), `[osd] lap_timer / position / minimap / dials /
/// speed_units` and, with `tunes`, the `[input]` dead zones and saturations.
pub fn save_options(path: &Path, o: &crate::pause_menu::Options, tunes: bool) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(path) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let on = |b: bool| Some(if b { "on" } else { "off" }.to_owned());
    let original = crate::hud_layout::HudLayout::default();
    let mut new = with_keys(
        &old,
        "sound",
        &[
            ("effects", Some(o.effects.to_string())),
            ("speech", Some(o.speech.to_string())),
            ("music", Some(o.music.to_string())),
            ("race_music", Some(o.race_music.key().to_owned())),
            (
                "speakers",
                (o.speakers != crate::voice_out::Speakers::Auto).then(|| o.speakers.key().to_owned()),
            ),
            ("hrtf", on(o.hrtf)),
            ("extra_damage", on(o.extra_damage)),
        ],
    );
    new = with_keys(
        &new,
        "osd",
        &[
            ("lap_timer", on(o.lap_timer)),
            ("position", on(o.position)),
            ("minimap", on(o.minimap)),
            ("dials", on(o.dials)),
            // Only a choice of the player's own is written.
            ("hud_scale", (o.hud.scale != original.scale).then(|| o.hud.scale.to_string())),
            ("hud_margin_x", (o.hud.margin_x != original.margin_x).then(|| o.hud.margin_x.text())),
            ("hud_margin_y", (o.hud.margin_y != original.margin_y).then(|| o.hud.margin_y.text())),
            ("drift_meter", o.drift_meter_all.then(|| "all".to_owned())),
            ("heat_display", o.heat_display.then(|| "on".to_owned())),
            ("corner_light", (o.corner_light != Default::default()).then(|| o.corner_light.text().to_owned())),
            ("rival_arrows", o.rival_arrows.then(|| "on".to_owned())),
            ("speed_units", Some(if o.mph { "mph" } else { "kph" }.into())),
        ],
    );
    // A default needs no line; nor do voices without a choice.
    new = with_keys(
        &new,
        "drive",
        &[
            ("realistic_tyres", o.heat.tyres.then(|| "on".to_owned())),
            ("realistic_brakes", o.heat.brakes.then(|| "on".to_owned())),
        ],
    );
    new = with_keys(
        &new,
        "game",
        &[
            ("extra_content", (o.extra_content != Content::default()).then(|| o.extra_content.name().to_owned())),
            ("speech_language", o.voices.map(|v| v.name().to_owned())),
            ("audio_name", crate::voice_choice::name_text(o.audio_name)),
            ("nationality", o.nationality.map(str::to_owned)),
        ],
    );
    if tunes {
        let items: Vec<String> = TUNE_KEYS
            .iter()
            .enumerate()
            .map(|(i, k)| format!("{k}={}", f32::from(o.tunes[i / 2][i % 2]) / 100.))
            .collect();
        new = with_items(&new, "input", &TUNE_KEYS, items.join(" "));
        // Steering Linearity is an `[assists]` item (`linearity=`).
        new = with_items(
            &new,
            "assists",
            &["linearity", "response"],
            format!("linearity={}", f32::from(o.linearity) / 100.),
        );
    }
    // The result must still be a valid settings file with these options.
    let mut check = Settings::new();
    check.apply(&new, path.parent().unwrap_or(Path::new(".")))?;
    let input = check.input()?;
    let mut back = crate::pause_menu::initial_options(&check, None);
    if tunes {
        let percent = |x: Option<f32>| x.map_or(255, |x| (x * 100.).round() as u8);
        back.tunes = [
            [percent(input.steering.dead_zone), percent(input.steering.saturation)],
            [percent(input.accelerate.dead_zone), percent(input.accelerate.saturation)],
            [percent(input.brake.dead_zone), percent(input.brake.saturation)],
        ];
    } else {
        back.tunes = o.tunes;
        back.linearity = o.linearity;
    }
    if back != *o {
        return Err("saved options do not read back".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_replacing(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

// The bundled APK's event profile (track, discipline, field; replaced on
// every install, docs/ANDROID.md), read first so the owner's settings.ini
// (kept across installs, written by the in-app screens) overrides it.
// Explicit --settings files follow in command-line order.
fn profile_files(args: &[String], dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for name in ["event.ini", "settings.ini"] {
        let path = dir.join(name);
        if path.is_file() { files.push(path); }
    }
    files.extend(args.windows(2).filter(|w| w[0] == "--settings").map(|w| PathBuf::from(&w[1])));
    files
}

/// The front end's window mode (`[video] window`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMode {
    Windowed,
    /// Borderless full screen on the current display.
    Fullscreen,
}

/// The default front-end window size when no `[video] resolution` is set.
pub const WINDOW_SIZE: (u32, u32) = (1280, 800);

/// A desktop window's mode and size from the player's preferences
/// (`[video] window`/`resolution`, `--fullscreen`/`--windowed`/`--resolution`;
/// docs/SETTINGS.md section 6): borderless full screen on the current
/// display, else a window of the chosen size, else `default`. One rule for the
/// one-window host and the standalone windows it does not own (the
/// `--career-screen` and `--menu-screen` processes and a race started by
/// their supervisor; backlog row 147).
pub fn window_shape(
    mode: Option<WindowMode>,
    resolution: Option<(u32, u32)>,
    default: (u32, u32),
) -> (bevy::window::WindowMode, (u32, u32)) {
    let shown = if mode == Some(WindowMode::Fullscreen) {
        bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
    } else {
        bevy::window::WindowMode::Windowed
    };
    (shown, resolution.unwrap_or(default))
}

impl Settings {
    /// The player's name on the standings: `[game] player_name`, else "You".
    pub fn player_label(&self) -> &str {
        self.player_name.as_deref().unwrap_or("You")
    }

    /// [`window_shape`] of these settings (the player flags are already in
    /// them when they came from [`load`]).
    pub fn window_shape(&self, default: (u32, u32)) -> (bevy::window::WindowMode, (u32, u32)) {
        window_shape(self.window, self.window_resolution, default)
    }
}

/// The player's window flags in `args` for a child process (the last mode
/// switch, the last `--resolution`), so a supervised screen or race opens the
/// way the player asked; the child's [`load`] reads them. Desktop only.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn window_flags(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(mode) = args.iter().rfind(|a| *a == "--fullscreen" || *a == "--windowed") {
        out.push(mode.clone());
    }
    if let Some(w) = args.windows(2).rfind(|w| w[0] == "--resolution") {
        out.extend_from_slice(w);
    }
    out
}

/// `WIDTHxHEIGHT` within 320x200 ..= 16384x16384.
pub fn parse_size(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.trim().split_once(['x', 'X'])?;
    let (w, h) = (w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?);
    ((320..=16384).contains(&w) && (200..=16384).contains(&h)).then_some((w, h))
}

/// The front end window's preferences: `settings.ini` in `dir` and the player
/// flags, without the start-up side effects of [`load`]. Desktop only.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn window_preferences(args: &[String], dir: &Path) -> (Option<WindowMode>, Option<(u32, u32)>) {
    let mut settings = Settings::default();
    if let Ok(text) = grid_formats::game_fs::read_to_string(dir.join("settings.ini")) {
        let _ = settings.apply(text.trim_start_matches('\u{feff}'), dir);
    }
    let _ = settings.apply(&crate::player::overrides(args), dir);
    (settings.window, settings.window_resolution)
}

/// `--data-dir DIR` (the last one wins), else [`default_data_dir`].
fn data_dir_flag(args: &[String]) -> PathBuf {
    args.windows(2)
        .rfind(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(default_data_dir)
}

/// The player flags that set settings (player.rs) over the settings files:
/// `--fullscreen`, `--windowed`, `--resolution`, `--render-height`,
/// `--quality`, `--light-shafts` and `--mist` as `[video]` keys, and `--game-root` (the last one wins) as
/// `[game] root`. Every start that builds from [`load`] (menu, career,
/// loading screen, `--list-tracks`) gets them; v0.1.0 applied `--game-root`
/// only on the developer path. Returns the `[video]` override text.
fn apply_player_flags(settings: &mut Settings, args: &[String], dir: &Path) -> Result<String, String> {
    let overrides = crate::player::overrides(args);
    if !overrides.is_empty() {
        settings.apply(&overrides, dir).map_err(|e| format!("command line: {e}"))?;
    }
    if let Some(w) = args.windows(2).rfind(|w| w[0] == "--game-root") {
        settings.root = Some(PathBuf::from(&w[1]));
    }
    Ok(overrides)
}

/// Reads the data dir and selected settings files, then returns merged settings;
/// installs the run's data dir, mods dir and, unless a race installed its own,
/// diagnostics ([`DiagnosticsSlot`]).
pub fn load(args: &[String]) -> Result<Settings, Box<dyn std::error::Error>> {
    let settings = read(args)?;
    DIAGNOSTICS.offer(&settings.diagnostics);
    install_paths(args, &settings);
    Ok(settings)
}

/// [`load`] for a race (main.rs `race_app`): its diagnostics replace those of
/// any screen loaded before or beside it.
pub fn load_race(args: &[String]) -> Result<Settings, Box<dyn std::error::Error>> {
    let mut settings = read(args)?;
    if let Some(file) = args.windows(2).rfind(|w| w[0] == crate::replay::file::FLAG).map(|w| PathBuf::from(&w[1])) {
        crate::replay::file::read_meta(&file)
            .and_then(|meta| crate::replay::scene::Scene(meta.scene).apply(&mut settings, &data_dir_flag(args)))
            .map_err(|e| format!("saved replay {}: {e}", file.display()))?;
        settings.saved_replay = Some(file);
        // No Race Options before it.
        settings.front_end = Some(false);
    }
    DIAGNOSTICS.replace(&settings.diagnostics);
    install_paths(args, &settings);
    Ok(settings)
}

fn install_paths(args: &[String], settings: &Settings) {
    let _ = DATA_DIR.set(data_dir_flag(args));
    let _ = MODS_DIR.set(settings.mods.clone());
    // `GRID_EXTRA_CONTENT` goes before the file, for the tools that compare with
    // the original; the races that this program starts take it over.
    let asked = std::env::var("GRID_EXTRA_CONTENT").ok().and_then(|v| Content::parse(&v));
    let _ = EXTRA_CONTENT.set(asked.or(settings.extra_content).unwrap_or_default());
    crate::nationality::choose(settings.nationality.as_deref().map(crate::nationality::name));
    crate::achievements::launcher::start(data_dir());
}

/// The merged settings of `args`, without installing anything.
pub(crate) fn read(args: &[String]) -> Result<Settings, Box<dyn std::error::Error>> {
    let dir = data_dir_flag(args);
    let files = profile_files(args, &dir);
    if args
        .last()
        .is_some_and(|a| a == "--settings" || a == "--data-dir" || a == "--game-root")
    {
        return Err("--settings, --data-dir and --game-root need a path".into());
    }
    let mut settings = Settings::new();
    for file in &files {
        if grid_formats::game_fs::metadata(file)
            .map_err(|e| format!("settings file {}: {e}", file.display()))?
            .len()
            > 64 * 1024
        {
            return Err(format!("settings file {} exceeds 64 KiB", file.display()).into());
        }
        settings
            // A byte-order mark (Windows editors, PowerShell 5) is not a key.
            .apply(grid_formats::game_fs::read_to_string(file)?.trim_start_matches('\u{feff}'), &dir)
            .map_err(|e| format!("settings file {}: {e}", file.display()))?;
        println!("settings_file path={}", file.display());
    }
    // The player flags override the files for this run.
    let overrides = apply_player_flags(&mut settings, args, &dir)?;
    if !overrides.is_empty() {
        println!("settings_override {}", overrides.lines().skip(1).collect::<Vec<_>>().join(", "));
    }
    // After a lost GPU device with no other backend left (row 198).
    if let crate::gpu_recovery::Recovery::SafeSettings { .. } = crate::gpu_recovery::recovery(&dir) {
        settings
            .apply(crate::gpu_recovery::SAFE_SETTINGS, &dir)
            .map_err(|e| format!("gpu_recovery settings: {e}"))?;
    }
    if settings.ignored_diagnostics > 0 {
        println!("settings_diagnostics ignored={} build=player", settings.ignored_diagnostics);
    }
    settings.loaded_file_count = files.len();
    println!("data_dir path={}", dir.display());
    Ok(settings)
}

/// The player's grid choice of the original's Race Options (`gridpos`,
/// `IBGridPositionSelect`, states.xml `f_m_event_options` [D]). The screen
/// lists Front, Middle, Back, Random (0x5035D0 [D]) with Random the default
/// (`default_index=3` [D]); the race reads the option in the encoding of
/// 0x5D7630 -> 0x5B60F0 (docs/SERIES.md "Grid", [V]): 0 front, 1 back,
/// 2 middle, 3 random. The menu index -> option mapping is that of 0x503670
/// [V]: menu 0 -> 0, 1 -> 2, 2 -> 1, 3 -> 3 (anything else 4), so `MENU`
/// below reads Front, Middle, Back, Random.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridOption {
    Front,
    Back,
    Middle,
    #[default]
    Random,
}

impl GridOption {
    /// The screen's order [D].
    pub const MENU: [GridOption; 4] = [Self::Front, Self::Middle, Self::Back, Self::Random];

    /// The original's option value (0x5B60F0, `lemans_grid`).
    pub fn code(self) -> u8 {
        match self {
            Self::Front => 0,
            Self::Back => 1,
            Self::Middle => 2,
            Self::Random => 3,
        }
    }

    /// The settings value (`[drive] grid_position`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Middle => "middle",
            Self::Random => "random",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::MENU
            .into_iter()
            .find(|o| value.eq_ignore_ascii_case(o.key()))
    }

    /// The language id of its label (`event_options_grid_position_*` [D]).
    pub fn label_id(self) -> &'static str {
        match self {
            Self::Front => "event_options_grid_position_front",
            Self::Back => "event_options_grid_position_back",
            Self::Middle => "event_options_grid_position_middle",
            Self::Random => "event_options_grid_position_random",
        }
    }

    /// The player's slot (0-based) on a grid of `cars` (0x5B60F0 [V]):
    /// back n - 1, middle n / 2, random `draw(n) % n`, else 0; the other
    /// cars fill the remaining slots in order.
    pub fn slot(self, cars: usize, draw: impl FnOnce(u32) -> u32) -> usize {
        let cars = cars.max(1);
        match self {
            Self::Front => 0,
            Self::Back => cars - 1,
            Self::Middle => cars / 2,
            Self::Random => draw(cars as u32) as usize % cars,
        }
    }
}

/// `A,B` with A before B.
fn seconds_pair(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a >= 0. && a < b).then_some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PC Settings > Controls: only `[input]` changes, comments and the other
    /// sections stay, and the defaults leave no key.
    #[test]
    fn input_settings_save_and_read_back() {
        let dir = std::env::temp_dir().join(format!("drig-input-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, "[input]\ndevice=pad steering_deadzone=0.3 # mine\n[video]\nfps_limit = 60\n").unwrap();
        let mut input = crate::input::Settings::parse("device=keyboard,feedback_force=7,force_feedback=off,bind_key_brake=T").unwrap();
        save_input(&path, &input).unwrap();
        let read = || {
            let text = std::fs::read_to_string(&path).unwrap();
            let mut s = Settings::new();
            s.apply(&text, &dir).unwrap();
            (s.input().unwrap(), text)
        };
        let (back, text) = read();
        assert_eq!(back, input);
        assert!(text.contains("# mine") && text.contains("fps_limit = 60") && !text.contains("0.3"), "{text}");
        input = Default::default();
        save_input(&path, &input).unwrap();
        let (back, text) = read();
        assert_eq!(back, input);
        assert!(!text.contains("device=") && !text.contains("feedback") && !text.contains("bind_"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_replacing_swaps_the_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("grid-write-replacing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.ini");
        write_replacing(&file, "[video]\n").unwrap();
        write_replacing(&file, "[event]\nroute = x\n").unwrap();
        assert_eq!(grid_formats::game_fs::read_to_string(&file).unwrap(), "[event]\nroute = x\n");
        // A file the game may not write in place (on Android: pushed by adb as the shell
        // user, mode 644) is replaced through the folder the game owns.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
            write_replacing(&file, "[event]\nroute = y\n").unwrap();
            assert_eq!(grid_formats::game_fs::read_to_string(&file).unwrap(), "[event]\nroute = y\n");
        }
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["settings.ini"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn launcher_data_dir_needs_an_absolute_path() {
        let absolute = std::env::temp_dir().join("recompdata");
        assert_eq!(launcher_data_dir(Some(absolute.clone().into())), Some(absolute));
        assert_eq!(launcher_data_dir(None), None);
        assert_eq!(launcher_data_dir(Some("".into())), None);
        assert_eq!(launcher_data_dir(Some("recompdata".into())), None);
    }

    #[test]
    fn portable_anchor_is_the_executable_folder() {
        let exe = Path::new("/games/DRIG/DRIG.exe");
        assert_eq!(portable_anchor(exe, None), Some(PathBuf::from("/games/DRIG")));
    }

    #[test]
    fn portable_anchor_skips_the_macos_bundle() {
        let exe = Path::new("/Users/p/Games/DRIG.app/Contents/MacOS/drig");
        assert_eq!(portable_anchor(exe, None), Some(PathBuf::from("/Users/p/Games")));
        // Not a bundle: a folder merely named MacOS.
        let exe = Path::new("/opt/Contents/MacOS/drig");
        assert_eq!(portable_anchor(exe, None), Some(PathBuf::from("/opt/Contents/MacOS")));
    }

    #[test]
    fn portable_anchor_uses_the_appimage_file() {
        let exe = Path::new("/tmp/.mount_DRIGx/usr/bin/grid-app");
        let image = std::env::temp_dir().join("Apps").join("DRIG-x86_64.AppImage");
        assert_eq!(portable_anchor(exe, Some(&image)), Some(std::env::temp_dir().join("Apps")));
        // A relative $APPIMAGE is not trusted.
        assert_eq!(
            portable_anchor(exe, Some(Path::new("DRIG.AppImage"))),
            Some(PathBuf::from("/tmp/.mount_DRIGx/usr/bin"))
        );
    }

    #[test]
    fn writable_probe_leaves_no_file() {
        let anchor = std::env::temp_dir().join(format!("drig-writable-{}", std::process::id()));
        std::fs::create_dir_all(&anchor).unwrap();
        let portable = anchor.join(PORTABLE_DIR);
        writable(&anchor, &portable).unwrap();
        assert!(!portable.exists(), "the probe must not create the data folder");
        assert_eq!(std::fs::read_dir(&anchor).unwrap().count(), 0);
        std::fs::remove_dir_all(&anchor).unwrap();
    }

    const RACE: &str = r#"
# A race profile
[game]
root = auto
route = tracks/europe/donington/route_0
car = bmw
opponent_cars = lac,bmw
[drive]
enabled = on
laps = 3
opponents = 11
grid_position = back
ai_characteristics = ai-driver-characteristics.tsv
discipline = Drift_Battle
[private]
body_contacts = body-contact-directions.bin
body_events = derive
deformation = C:\Data#1\df01.bin   # comment after a path with '#'
[assists]
tcs=off,gearbox=manual
[input]
device=pad steering_deadzone=0.1
[diagnostics]
ground_effects = off
autopilot = on
prop_script_speed = 12.5
max_ticks_per_frame = 2
ai_seed = 0x1234
tick_delay_ms = 20
frame_stall = 400, 90
perf_test = auto
pre_rotation = on
sustained_performance = on
display_mode_hz = 30
"#;

    #[test]
    fn heat_extras_are_off_until_asked_for() {
        let mut s = Settings::default();
        assert!(!s.heat.any(), "the original handling by default");
        s.apply("[drive]\nrealistic_tyres = on\n", Path::new(".")).unwrap();
        assert_eq!((s.heat.tyres, s.heat.brakes), (true, false));
        s.apply("[drive]\nrealistic_tyres = off\nrealistic_brakes = on\n", Path::new(".")).unwrap();
        assert_eq!((s.heat.tyres, s.heat.brakes), (false, true));
        assert!(s.apply("[drive]\nrealistic_brakes = hot\n", Path::new(".")).is_err());
    }

    #[test]
    fn grid_options_follow_the_original() {
        use GridOption::*;
        // 0x5B60F0 on a 4-car grid.
        assert_eq!(Front.slot(4, |_| unreachable!()), 0);
        assert_eq!(Middle.slot(4, |_| unreachable!()), 2);
        assert_eq!(Back.slot(4, |_| unreachable!()), 3);
        assert_eq!(Random.slot(4, |n| n + 1), 1);
        assert_eq!(
            GridOption::MENU.map(GridOption::code),
            [0, 2, 1, 3],
            "screen order front, middle, back, random"
        );
        for o in GridOption::MENU {
            assert_eq!(GridOption::parse(o.key()), Some(o));
        }
        let mut s = Settings::default();
        s.apply("[drive]\ngrid_position = Random\n", Path::new(".")).unwrap();
        assert_eq!((s.grid_option, s.grid_position), (Some(Random), None));
        assert!(s.apply("[drive]\ngrid_position = left\n", Path::new(".")).is_err());
    }

    /// The phone bench (tools/android_bench.ps1) in the one-window host: the
    /// loading screen loads with the host's flags, without bench.ini, beside
    /// the race, in either order. The race's `[diagnostics]` (`perf_test`)
    /// must be the run's, as on a desktop start with `--settings`.
    #[cfg(feature = "dev-tools")]
    #[test]
    fn bench_diagnostics_reach_the_hosted_race() {
        let dir = std::env::temp_dir().join(format!("drig-bench-diagnostics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.ini"), "[diagnostics]\nautopilot = off\n").unwrap();
        let bench = dir.join("bench.ini");
        std::fs::write(&bench, "[diagnostics]\nautopilot = on\nperf_test = crowd_pairs\n").unwrap();
        let (data, bench_path) = (dir.to_string_lossy().into_owned(), bench.to_string_lossy().into_owned());
        let host = ["--data-dir", &data].map(String::from);
        let race = ["--data-dir", &data, "--settings", &bench_path, "--drive-ticks", "30000"].map(String::from);
        let screen = read(&host).unwrap().diagnostics;
        let raced = read(&race).unwrap().diagnostics;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(screen.perf_test, None);
        assert_eq!(raced.perf_test.as_deref(), Some("crowd_pairs"));
        for screen_first in [true, false] {
            let slot = DiagnosticsSlot::new();
            if screen_first {
                slot.offer(&screen);
                slot.replace(&raced);
            } else {
                slot.replace(&raced);
                slot.offer(&screen);
            }
            let d = slot.get();
            assert_eq!(d.perf_test.as_deref(), Some("crowd_pairs"), "screen first: {screen_first}");
            assert!(d.autopilot, "screen first: {screen_first}");
        }
        // Read before any load, the environment's give way to a screen's,
        // a screen's to a later screen's only through a race, and a race's
        // to the next race's.
        let slot = DiagnosticsSlot::new();
        let _ = slot.get();
        assert!(!slot.offer(&screen).autopilot);
        assert!(!slot.offer(&raced).autopilot);
        assert!(slot.replace(&raced).autopilot);
        assert!(!slot.replace(&screen).autopilot);
    }

    #[test]
    fn race_profile_parses_with_data_dir_paths() {
        let dir = Path::new("data");
        let mut s = Settings::default();
        s.apply(RACE, dir).unwrap();
        assert_eq!(s.root, None);
        assert_eq!(s.route.as_deref(), Some("tracks/europe/donington/route_0"));
        assert_eq!(s.car.as_deref(), Some("bmw"));
        assert_eq!(s.opponent_cars.as_deref(), Some("lac,bmw"));
        assert!(s.drive && s.grid_option == Some(GridOption::Back));
        assert_eq!(s.discipline.as_deref(), Some("drift_battle"));
        assert_eq!(
            (s.laps, s.opponents, s.grid_position),
            (Some(3), Some(11), None)
        );
        assert_eq!(
            s.body_contacts,
            Some(Private::File(dir.join("body-contact-directions.bin")))
        );
        assert_eq!(s.body_events, Some(Private::Derive));
        let df01 = if cfg!(windows) {
            PathBuf::from(r"C:\Data#1\df01.bin")
        } else {
            dir.join(r"C:\Data#1\df01.bin")
        };
        assert_eq!(s.deformation, Some(Private::File(df01)));
        let aids = s.assists().unwrap();
        assert!(!aids.traction_control.is_on());
        assert_eq!(
            aids.transmission,
            grid_tools::source_vehicle::assists::Transmission::Manual
        );
        assert_eq!(s.input().unwrap().device, crate::input::Device::Pad);
        assert!(!s.diagnostics.ground_effects && s.diagnostics.autopilot);
        assert_eq!(s.diagnostics.prop_script_speed, Some(12.5));
        assert_eq!(s.diagnostics.max_ticks_per_frame, Some(2));
        assert_eq!(s.diagnostics.ai_seed, Some(0x1234));
        assert_eq!(Diagnostics::default().ai_seed, None);
        assert_eq!(s.diagnostics.perf_test.as_deref(), Some("auto"));
        assert!(s.diagnostics.pre_rotation && !Diagnostics::default().pre_rotation);
        assert!(s.diagnostics.sustained_performance && !Diagnostics::default().sustained_performance);
        assert_eq!(s.diagnostics.display_mode_hz, Some(30.));
        assert_eq!(Diagnostics::default().display_mode_hz, None);
        assert_eq!(s.diagnostics.tick_delay_ms, Some(20.));
        assert_eq!(s.diagnostics.frame_stall, Some((400., 90)));
    }

    #[test]
    fn later_files_override_and_off_clears() {
        let dir = Path::new("d");
        let mut s = Settings::default();
        s.apply(RACE, dir).unwrap();
        s.apply(
            "tcs=on\n[game]\nroot = D:\\Games\\Grid\n[drive]\nlaps = 0\nopponents = 0\ngrid_position = 2\n[private]\nbody_contacts = derive\nbody_events = off\ndeformation = derive\n",
            dir,
        )
        .unwrap();
        assert_eq!(s.root, Some(PathBuf::from(r"D:\Games\Grid")));
        assert_eq!(
            (s.laps, s.opponents, s.grid_position),
            (None, None, Some(2))
        );
        assert_eq!(s.grid_option, None);
        assert_eq!(s.body_contacts, Some(Private::Derive));
        assert_eq!(s.body_events, None);
        assert_eq!(s.deformation, Some(Private::Derive));
        // Lines before any header are driver aids, as in the assists file.
        assert!(s.assists().unwrap().traction_control.is_on());
    }

    #[test]
    fn pause_menu_sound_and_screen_options() {
        let dir = Path::new("d");
        let mut s = Settings::default();
        assert_eq!((s.sound_effects, s.osd_mph), (None, None));
        s.apply(
            "[sound]\neffects = 40\n[osd]\nlap_timer = off\nposition = on\nspeed_units = mph\n",
            dir,
        )
        .unwrap();
        assert_eq!(s.sound_effects, Some(40));
        assert_eq!(
            (s.osd_lap_timer, s.osd_position, s.osd_mph),
            (Some(false), Some(true), Some(true))
        );
        let values = crate::pause_menu::initial_options(&s, None);
        assert_eq!(values.effects, 40);
        assert!(!values.lap_timer && values.position && values.mph);
        for text in [
            "[sound]\neffects = 101\n",
            "[osd]\nspeed_units = knots\n",
            "[osd]\nhud_scale = 45\n",
            "[osd]\nhud_margin_x = 21\n",
            "[osd]\ndrift_meter = on\n",
        ] {
            assert!(Settings::default().apply(text, dir).is_err(), "{text}");
        }
    }

    #[test]
    fn bad_settings_are_refused_with_the_line() {
        let dir = Path::new("d");
        for (text, error) in [
            ("[audio]\n", "line 1: unknown settings section [audio]"),
            (
                "[drive]\nspeed = 3\n",
                "line 2: unknown setting `speed` in [drive]",
            ),
            (
                "[drive]\nlaps = many\n",
                "line 2: setting `laps` needs a number",
            ),
            ("[game]\nroot\n", "line 2: `root` needs key = value"),
            (
                "[diagnostics]\nautopilot = maybe\n",
                "line 2: setting `autopilot` needs on or off",
            ),
        ] {
            assert_eq!(Settings::default().apply(text, dir).unwrap_err(), error);
        }
        let mut s = Settings::default();
        s.apply("bogus=1\n", dir).unwrap();
        assert!(s.assists().is_err());
    }

    #[test]
    fn shipped_profiles_parse() {
        let profiles = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../settings");
        let mut n = 0;
        for entry in std::fs::read_dir(profiles).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ini") {
                let mut s = Settings::default();
                s.apply(&grid_formats::game_fs::read_to_string(&path).unwrap(), Path::new("local"))
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                s.assists().unwrap();
                s.input().unwrap();
                assert!(s.drive, "{}", path.display());
                n += 1;
            }
        }
        assert!(n >= 4);
    }

    #[test]
    fn phone_profile_written_by_the_android_scripts_parses() {
        // The settings.ini that push_android_data.ps1 writes, the bundled APK
        // ships and the code-only APK's import writes (one template, P10)
        // uses `key = value` in [input] too.
        let text = grid_formats::game_fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../android/app/src/main/assets/grid-import/settings.ini"),
        )
        .unwrap();
        let text = text.as_str();
        let mut s = Settings::default();
        s.apply(text, Path::new("files")).unwrap();
        let input = s.input().unwrap();
        assert_eq!(input.touch, None);
        assert!(input.touch_active(true));
        assert_eq!(
            input.steering_by_touch(),
            crate::touch_controls::Steering::Tilt(crate::tilt::Settings { max_angle: 30., ..Default::default() })
        );
        s.assists().unwrap();
        s.apply(
            "[assists]\ntcs = off, gearbox = manual\n[ai]\nmistakes = off\n",
            Path::new("d"),
        )
        .unwrap();
        assert!(!s.assists().unwrap().traction_control.is_on());
        s.ai().unwrap();
    }

    #[test]
    fn video_keys_are_set_in_place_and_read_back() {
        use crate::render_scale::RenderHeight;
        use bevy::window::PresentMode;
        let old = "# phone\n[osd]\nminimap = off # mine\nfps = on # counter\n[video]\nrender_height = 900 # cap\nframe_latency = 1\n[assists]\ntcs=on\n";
        let new = with_keys(old, "osd", &[("fps", Some("off".into()))]);
        let video = crate::front_end::Video {
            fps: false,
            dynamic: false,
            render_height: RenderHeight::Share(75),
            present_mode: PresentMode::AutoVsync,
            refresh_hz: Some(120.),
            frame_latency: None,
            fps_limit: crate::refresh_pace::Limit::Off,
            refresh_pacing: crate::refresh_pace::Mode::Auto,
            heat: true,
            anti_aliasing: None,
            upscaler: PhoneUpscaler::Gsr2,
            metalfx: None,
            window: None,
            window_size: None,
            picture: Default::default(),
            fov: crate::camera::Fov::DEFAULT,
            graphics: Default::default(),
            shadows: None,
        };
        let new = with_keys(&new, "video", &video.keys());
        assert_eq!(
            new,
            "# phone\n[osd]\nminimap = off # mine\nfps = off # counter\n[video]\nrender_height = 75% # cap\npresent_mode = auto_vsync\nrefresh_hz = 120\nheat_protection = on\nupscaler = gsr2\nrender_height_version = 2\nrefresh_hz_version = 1\n[assists]\ntcs=on\n"
        );
        let mut s = Settings::new();
        s.apply(&new, Path::new(".")).unwrap();
        assert_eq!(crate::front_end::Video::from_settings(&s), video);
        // A file without the sections gets them at the end.
        let new = with_keys("[drive]\nenabled = on\n", "video", &[("refresh_hz", Some("system".into()))]);
        assert_eq!(new, "[drive]\nenabled = on\n[video]\nrefresh_hz = system\n");
        // save_video writes and reads back.
        let dir = std::env::temp_dir().join(format!("grid-video-save-{}", std::process::id()));
        let file = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, old).unwrap();
        save_video(&file, &video).unwrap();
        let mut s = Settings::new();
        s.apply(&grid_formats::game_fs::read_to_string(&file).unwrap(), &dir).unwrap();
        assert_eq!(crate::front_end::Video::from_settings(&s), video);
        assert_eq!(s.osd_minimap, Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `[graphics]` (row 92): a preset with one override is saved and read
    /// back; picking a preset again drops the override's key.
    #[test]
    fn graphics_options_are_saved_and_read_back() {
        use crate::graphics_options::Opt;
        let dir = std::env::temp_dir().join(format!("grid-graphics-save-{}", std::process::id()));
        let file = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "[video]\nshadows = medium\n").unwrap();
        let mut s = Settings::new();
        s.apply("[video]\nshadows = medium\n", &dir).unwrap();
        let mut video = crate::front_end::Video::from_settings(&s);
        assert_eq!(video.graphics, Default::default());
        video.graphics.pick_detail(4);
        video.graphics.step(Opt::Crowd, true);
        save_video(&file, &video).unwrap();
        let text = grid_formats::game_fs::read_to_string(&file).unwrap();
        assert!(text.contains("[graphics]\ndetail = ultra\ncrowd = off\n"), "{text}");
        let mut s = Settings::new();
        s.apply(&text, &dir).unwrap();
        assert_eq!(s.graphics_options, video.graphics);
        assert_eq!(s.shadows, Some(crate::shadow_layout::Quality::Medium));
        assert!(!s.graphics_options.knobs().crowd);
        // The Shadows row shows the file's level, and a step takes its place.
        assert_eq!(video.option_label(Opt::Shadows), "setting_quantifier_medium");
        video.step_option(Opt::Shadows, true);
        assert_eq!((video.shadows, video.option_label(Opt::Shadows)), (None, "setting_quantifier_high"));
        save_video(&file, &video).unwrap();
        let text = grid_formats::game_fs::read_to_string(&file).unwrap();
        assert!(!text.contains("[video]
shadows") && text.contains("shadows = high
"), "{text}");
        video.graphics.pick_detail(0);
        save_video(&file, &video).unwrap();
        let text = grid_formats::game_fs::read_to_string(&file).unwrap();
        assert!(text.contains("[graphics]\ndetail = ultralow\n") && !text.contains("crowd"), "{text}");
        let mut bad = Settings::new();
        assert!(bad.apply("[graphics]\nwind = on\n", &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mobile_refresh_defaults_to_60_and_migrates_an_old_system() {
        let read = |text: &str| {
            let mut s = Settings::new();
            s.apply(text, Path::new(".")).unwrap();
            (s.refresh_hz_for(true), s.refresh_hz_for(false))
        };
        assert_eq!(read(""), (Some(60.), None));
        // `system` saved before the 60 Hz default, then after it.
        assert_eq!(read("[video]\nrefresh_hz = system\n"), (Some(60.), None));
        assert_eq!(read("[video]\nrefresh_hz = system\nrefresh_hz_version = 1\n"), (None, None));
        // A chosen rate stays, old or new.
        assert_eq!(read("[video]\nrefresh_hz = 120\n"), (Some(120.), Some(120.)));
        assert_eq!(read("[video]\nrefresh_hz = 90\nrefresh_hz_version = 1\n"), (Some(90.), Some(90.)));
    }

    #[test]
    fn pause_options_are_saved_and_read_back() {
        use crate::hud_layout::Margin;
        let mut o = crate::pause_menu::Options {
            effects: 40,
            speech: 30,
            music: 0,
            linearity: 55,
            lap_timer: false,
            mph: true,
            hrtf: true,
            extra_damage: false,
            race_music: grid_tools::music::Mode::On,
            extra_content: Content::Packs,
            voices: Some(Voices::German),
            audio_name: Some(Some((Voices::German, NameId::parse("F_07").unwrap()))),
            nationality: Some("rest of world"),
            speakers: crate::voice_out::Speakers::Mono,
            hud: crate::hud_layout::HudLayout { scale: 70, margin_x: Margin::Percent(4), ..Default::default() },
            ..Default::default()
        };
        o.tunes = [[10, 95], [5, 100], [0, 85]];
        let dir = std::env::temp_dir().join(format!("grid-options-save-{}", std::process::id()));
        let file = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = "# mine\n[input]\ndevice=wheel steering_deadzone=0.3 # wheel\n[osd]\nfps = on\n";
        std::fs::write(&file, old).unwrap();
        // Sound and Screen Setup: the input tunes stay as they were.
        save_options(&file, &o, false).unwrap();
        let text = grid_formats::game_fs::read_to_string(&file).unwrap();
        assert!(text.contains("steering_deadzone=0.3"), "{text}");
        let read = |text: &str| {
            let mut s = Settings::new();
            s.apply(text, &dir).unwrap();
            s
        };
        let s = read(&text);
        let back = crate::pause_menu::initial_options(&s, None);
        assert_eq!((back.effects, back.speech, back.music), (40, 30, 0));
        assert_eq!((s.sound_hrtf, back.hrtf), (Some(true), true));
        assert_eq!((s.sound_extra_damage, back.extra_damage), (Some(false), false));
        assert_eq!(back.race_music, grid_tools::music::Mode::On);
        assert_eq!((s.extra_content, back.extra_content), (Some(Content::Packs), Content::Packs));
        assert_eq!((back.voices, back.audio_name), (o.voices, o.audio_name));
        assert!(text.contains("audio_name = german F_07"), "{text}");
        for (name, line) in [(None, None), (Some(None), Some("off")), (Some(Some((Voices::English, NameId::parse("M_100").unwrap()))), Some("M_100"))] {
            save_options(&file, &crate::pause_menu::Options { audio_name: name, voices: None, ..o }, false).unwrap();
            let text = grid_formats::game_fs::read_to_string(&file).unwrap();
            assert!(!text.contains("speech_language"), "{text}");
            assert_eq!(text.lines().find_map(|l| l.strip_prefix("audio_name = ")), line);
        }
        // The default has no line; what the player chose instead stays, off too.
        for content in Content::ALL {
            save_options(&file, &crate::pause_menu::Options { extra_content: content, ..o }, false).unwrap();
            let text = grid_formats::game_fs::read_to_string(&file).unwrap();
            assert_eq!(text.contains("extra_content"), content != Content::default());
            assert_eq!(crate::pause_menu::initial_options(&read(&text), None).extra_content, content);
        }
        assert_eq!(read("[game]\nextra_content = on\n").extra_content, Some(Content::All));
        assert_eq!((s.nationality.as_deref(), back.nationality), (Some("rest of world"), o.nationality));
        // Without a choice the line goes away.
        save_options(&file, &crate::pause_menu::Options { nationality: None, ..o }, false).unwrap();
        assert!(!grid_formats::game_fs::read_to_string(&file).unwrap().contains("nationality"));
        std::fs::write(&file, &text).unwrap();
        assert_eq!((s.sound_speakers.as_deref(), back.speakers), (Some("mono"), crate::voice_out::Speakers::Mono));
        // Linearity belongs to the Advanced screen: still the default.
        assert_eq!(back.linearity, 70);
        assert_eq!((s.osd_lap_timer, s.osd_mph, s.osd_fps), (Some(false), Some(true), Some(true)));
        assert_eq!(back.hud, o.hud);
        // By hand, and as the first builds with these keys wrote it.
        let s = read("[osd]\nhud_margin_x = Original\nhud_margin_y = 15\n");
        assert_eq!((s.osd_hud_margin_x, s.osd_hud_margin_y), (Some(Margin::Original), Some(Margin::Percent(15))));
        assert!(text.contains("hud_scale = 70") && !text.contains("hud_margin_y"), "{text}");
        // The drift meter's line is there only for the player's own choice.
        assert!(!text.contains("drift_meter") && !back.drift_meter_all, "{text}");
        assert!(!text.contains("corner_light") && !text.contains("rival_arrows") && !back.rival_arrows);
        assert_eq!(back.corner_light, crate::corner_light::CornerLight::Original);
        let all = crate::pause_menu::Options { drift_meter_all: true, corner_light: crate::corner_light::CornerLight::Colours, rival_arrows: true, ..o };
        save_options(&file, &all, false).unwrap();
        let kept = grid_formats::game_fs::read_to_string(&file).unwrap();
        // The heat extras and their display: lines only while they are on.
        assert!(!text.contains("realistic_") && !text.contains("heat_display"), "{text}");
        let heat = grid_tools::heat::Options { tyres: true, brakes: true };
        let hot = crate::pause_menu::Options { heat, heat_display: true, ..o };
        let hot_file = file.with_file_name("heat.ini");
        std::fs::write(&hot_file, &text).unwrap();
        save_options(&hot_file, &hot, false).unwrap();
        let hot_text = grid_formats::game_fs::read_to_string(&hot_file).unwrap();
        let hot_back = crate::pause_menu::initial_options(&read(&hot_text), None);
        assert_eq!((hot_back.heat, hot_back.heat_display), (heat, true), "{hot_text}");
        save_options(&hot_file, &o, false).unwrap();
        assert!(!grid_formats::game_fs::read_to_string(&hot_file).unwrap().contains("realistic_"));
        assert!(kept.contains("corner_light = colours") && kept.contains("rival_arrows = on"), "{kept}");
        let read_back = crate::pause_menu::initial_options(&read(&kept), None);
        assert_eq!((read_back.corner_light, read_back.rival_arrows), (crate::corner_light::CornerLight::Colours, true));
        assert!(kept.contains("drift_meter = all") && crate::pause_menu::initial_options(&read(&kept), None).drift_meter_all, "{kept}");
        std::fs::write(&file, &text).unwrap();
        // Advanced: the tunes replace the old items, the device stays.
        save_options(&file, &o, true).unwrap();
        let text = grid_formats::game_fs::read_to_string(&file).unwrap();
        // Lines before the first header are `[assists]`: linearity goes there.
        assert!(
            text.starts_with("# mine\nlinearity=0.55\n[input]\ndevice=wheel # wheel\nsteering_deadzone=0.1 "),
            "{text}"
        );
        let input = read(&text).input().unwrap();
        assert_eq!(input.device, crate::input::Device::Wheel);
        assert_eq!((input.steering.dead_zone, input.brake.saturation), (Some(0.1), Some(0.85)));
        let s = read(&text);
        assert_eq!(crate::pause_menu::initial_options(&s, None).linearity, 55);
        assert!((s.assists().unwrap().wheel_response - o.wheel_response()).abs() < 1e-6);
        // Saving again changes nothing.
        save_options(&file, &o, true).unwrap();
        assert_eq!(grid_formats::game_fs::read_to_string(&file).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn driver_aids_are_saved_in_the_assists_section() {
        use grid_tools::source_vehicle::assists::{Assists, Level, Transmission};
        let aids = Assists {
            traction_control: Level::new(25).unwrap(),
            stability_control: false,
            braking_assist: Level::ON,
            transmission: Transmission::Manual,
            ..Assists::default()
        };
        let read = |text: &str| {
            let mut s = Settings::new();
            s.apply(text, Path::new("local")).unwrap();
            s
        };
        // No file yet: a new section.
        let text = with_driver_aids("", &aids);
        assert_eq!(text, "[assists]\ntcs=25% stability=off braking=on gearbox=manual\n");
        assert_eq!(read(&text).assists().unwrap(), aids);
        // The aid keys go, other keys, comments and sections stay; the
        // driver aids end the [assists] section.
        let old = "# mine\ntcs=off input=wheel\n[game]\nroot = auto\n[assists]\nabs=off # old\ndamage=normal\n[osd]\nminimap = off\n";
        let text = with_driver_aids(old, &aids);
        assert_eq!(
            text,
            "# mine\ninput=wheel\n[game]\nroot = auto\n[assists]\n# old\ndamage=normal\ntcs=25% stability=off braking=on gearbox=manual\n[osd]\nminimap = off\n"
        );
        let s = read(&text);
        let back = s.assists().unwrap();
        assert_eq!(back.traction_control, aids.traction_control);
        assert!(!back.stability_control);
        assert_eq!(back.transmission, Transmission::Manual);
        assert_eq!(back.input, grid_tools::source_vehicle::assists::Input::Wheel);
        assert_eq!(s.osd_minimap, Some(false));
        // The `key = value` form is understood too.
        assert_eq!(
            with_driver_aids("[assists]\ntcs = off, damage = normal\n", &aids),
            "[assists]\ndamage=normal\ntcs=25% stability=off braking=on gearbox=manual\n"
        );
        // Saving again changes nothing.
        assert_eq!(with_driver_aids(&text, &aids), text);
        assert_eq!(read("[front_end]\nshow = off\n").front_end, Some(false));
    }

    #[test]
    fn comments_need_whitespace_before_hash() {
        assert_eq!(strip_comment("a = b#c # d"), "a = b#c ");
        assert_eq!(strip_comment("# all"), "");
    }
}

#[cfg(test)]
mod coverage_provenance_tests {
    use super::*;
    #[test]
    fn selects_automatic_and_explicit_paths_in_load_order() {
        let dir = std::env::temp_dir().join(format!("grid-fence-provenance-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        assert!(profile_files(&[], &dir).is_empty());
        std::fs::write(dir.join("event.ini"), "").unwrap();
        std::fs::write(dir.join("settings.ini"), "").unwrap();
        let args = vec!["--settings".into(), "private-empty.ini".into()];
        assert_eq!(profile_files(&args,&dir),vec![dir.join("event.ini"),dir.join("settings.ini"),PathBuf::from("private-empty.ini")]);
        // Selection/provenance depends on the loader's actual file list, not file contents.
        std::fs::remove_file(dir.join("event.ini")).unwrap();
        std::fs::remove_file(dir.join("settings.ini")).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert_eq!(Settings::default().loaded_file_count,0);
    }
}

#[cfg(test)]
mod shared_display_preferences_tests {
    use super::*;
    #[test]
    fn actual_preferences_parse_apply_cli_override_and_video_save_preserve_display() {
        let mut profile=Settings::default();
        assert!(profile.tone_map.is_none() && profile.post_saturation.is_none());
        profile.apply("[video]\ntone_map = reinhard\npost_saturation = 0.9\n",Path::new(".")).unwrap();
        let mut graphics=crate::graphics::Settings::default();
        graphics.display_preferences(&profile, true).unwrap();
        assert_eq!(graphics.tone_map_override,Some(bevy::core_pipeline::tonemapping::Tonemapping::Reinhard));
        assert_eq!(graphics.post_saturation_override,Some(0.9));
        graphics.tone_map("agx").unwrap(); graphics.post_saturation("0.7").unwrap();
        assert_eq!(graphics.tone_map_override,Some(bevy::core_pipeline::tonemapping::Tonemapping::AgX));
        assert_eq!(graphics.post_saturation_override,Some(0.7));
        for value in ["NaN","inf","-0.1","2.1","invalid"] {
            assert!(profile.apply(&format!("[video]\npost_saturation={value}\n"),Path::new(".")).is_err());
            assert_eq!(profile.post_saturation,Some(0.9));
        }
        assert!(profile.apply("[video]\ntone_map=invalid\n",Path::new(".")).is_err());
        assert_eq!(profile.tone_map.as_deref(),Some("reinhard"));
        let dir=std::env::temp_dir().join(format!("grid-display75-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap(); let file=dir.join("settings.ini");
        std::fs::write(&file,"[video]\ntone_map=reinhard\npost_saturation=0.9\n").unwrap();
        save_video(&file,&crate::front_end::Video::from_settings(&profile)).unwrap();
        let mut saved=Settings::default(); saved.apply(&grid_formats::game_fs::read_to_string(&file).unwrap(),&dir).unwrap();
        assert_eq!(saved.tone_map,profile.tone_map); assert_eq!(saved.post_saturation,profile.post_saturation);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod player_flag_tests {
    //! One test per player flag that sets settings (player.rs `--help`),
    //! through the helpers [`load`] uses; `load` itself sets the process-wide
    //! data dir, so the tests do not call it.
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    /// Settings from a settings file, then the flags, as `load` applies them.
    #[test]
    fn the_nationality_is_optional() {
        let read = |text: &str| {
            let mut s = Settings::default();
            s.apply(text, Path::new(".")).map(|()| s)
        };
        assert_eq!(read("[game]\nnationality =  rest  of world \n").unwrap().nationality.as_deref(), Some("rest of world"));
        assert_eq!(read("[game]\nnationality =\n").unwrap().nationality, None);
    }

    #[test]
    fn player_name_is_trimmed_and_falls_back_to_you() {
        let read = |text: &str| {
            let mut s = Settings::default();
            s.apply(text, Path::new(".")).map(|()| s)
        };
        let named = read("[game]\nplayer_name =  Jo   Bloggs \n").unwrap();
        assert_eq!((named.player_name.as_deref(), named.player_label()), (Some("Jo Bloggs"), "Jo Bloggs"));
        for text in ["", "[game]\nplayer_name =\n"] {
            let s = read(text).unwrap();
            assert_eq!((s.player_name.as_deref(), s.player_label()), (None, "You"));
        }
        assert!(read(&format!("[game]\nplayer_name = {}\n", "x".repeat(PLAYER_NAME_MAX + 1))).is_err());
    }

    #[test]
    fn a_spoken_name_keeps_its_language() {
        let read = |text: &str| {
            let mut s = Settings::default();
            s.apply(&format!("[game]\n{text}\n"), Path::new(".")).map(|()| (s.speech_language, s.audio_name))
        };
        let named = |language, id: &str| Some(Some((language, NameId::parse(id).unwrap())));
        assert_eq!(read("audio_name = F_03").unwrap().1, named(Voices::English, "F_03"));
        assert_eq!(read("audio_name = French N_42").unwrap().1, named(Voices::French, "N_42"));
        assert_eq!(read("audio_name = off").unwrap().1, Some(None));
        assert_eq!(read("speech_language = italian").unwrap().0, Some(Voices::Italian));
        assert_eq!(read("speech_language = auto").unwrap(), (None, None));
        for wrong in ["audio_name = Jack", "audio_name = dutch M_01", "speech_language = dutch"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }

    fn with_flags(file: &str, flags: &str) -> Settings {
        let mut s = Settings::new();
        s.apply(file, Path::new(".")).unwrap();
        apply_player_flags(&mut s, &args(flags), Path::new(".")).unwrap();
        s
    }

    #[test]
    fn window_shape_follows_the_preferences_and_flags() {
        use bevy::window::{MonitorSelection, WindowMode as Shown};
        // Nothing set: the caller's default size, windowed.
        let s = with_flags("", "");
        assert_eq!(s.window_shape(WINDOW_SIZE), (Shown::Windowed, (1280, 800)));
        // [video] preferences.
        let s = with_flags("[video]
window = fullscreen
resolution = 1600x900
", "");
        assert_eq!(
            s.window_shape(WINDOW_SIZE),
            (Shown::BorderlessFullscreen(MonitorSelection::Current), (1600, 900))
        );
        // Flags over the file.
        let s = with_flags("[video]
window = fullscreen
resolution = 1600x900
", "--windowed --resolution 1024x640");
        assert_eq!(s.window_shape(WINDOW_SIZE), (Shown::Windowed, (1024, 640)));
    }

    #[test]
    fn window_flags_pass_the_last_mode_and_size_on() {
        assert!(window_flags(&args("--career --data-dir d")).is_empty());
        assert_eq!(
            window_flags(&args("--fullscreen --resolution 800x600 --windowed --resolution 1024x640")),
            args("--windowed --resolution 1024x640")
        );
        // What a child gets reads back as the same preferences.
        let s = with_flags("", &window_flags(&args("--fullscreen --resolution 1920x1080")).join(" "));
        assert_eq!(s.window, Some(WindowMode::Fullscreen));
        assert_eq!(s.window_resolution, Some((1920, 1080)));
    }

    #[test]
    fn game_root_flag_overrides_the_settings_file() {
        let file = "[game]
root = /from-file
";
        assert_eq!(with_flags(file, "--fullscreen --track x").root, Some(PathBuf::from("/from-file")));
        assert_eq!(with_flags(file, "--game-root /a --track x").root, Some(PathBuf::from("/a")));
        assert_eq!(with_flags(file, "--game-root /a --game-root /b").root, Some(PathBuf::from("/b")));
    }

    #[test]
    fn data_dir_flag_chooses_the_data_dir() {
        assert_eq!(data_dir_flag(&args("--data-dir /d --career")), PathBuf::from("/d"));
        assert_eq!(data_dir_flag(&args("--data-dir /d --data-dir /e")), PathBuf::from("/e"));
        assert_eq!(data_dir_flag(&args("--career")), default_data_dir());
    }

    #[test]
    fn fullscreen_flag_overrides_the_settings_file() {
        let s = with_flags("[video]
window = windowed
", "--fullscreen");
        assert_eq!(s.window, Some(WindowMode::Fullscreen));
    }

    #[test]
    fn windowed_flag_overrides_the_settings_file() {
        let s = with_flags("[video]
window = fullscreen
", "--windowed");
        assert_eq!(s.window, Some(WindowMode::Windowed));
    }

    #[test]
    fn resolution_flag_overrides_the_settings_file() {
        let s = with_flags("[video]
resolution = 1280x720
", "--resolution 1920x1080");
        assert_eq!(s.window_resolution, Some((1920, 1080)));
    }

    #[test]
    fn spatial_preference_is_optional_and_independent_of_height() {
        let mut settings = Settings::default();
        assert_eq!(settings.metalfx, None);
        settings.apply("[video]\nmetalfx = off\nrender_height = 945", Path::new(".")).unwrap();
        assert_eq!(settings.metalfx, Some(MetalFx::Off));
        settings.apply("[video]\nmetalfx = on", Path::new(".")).unwrap();
        assert_eq!(settings.metalfx, Some(MetalFx::Spatial));
        settings.apply("[video]\nmetalfx = Temporal", Path::new(".")).unwrap();
        assert_eq!(settings.metalfx, Some(MetalFx::Temporal));
        assert!(settings.apply("[video]\nmetalfx = unknown", Path::new(".")).is_err());
        assert_eq!(settings.upscaler, PhoneUpscaler::Bilinear, "the owner's default (Q67)");
        settings.apply("[video]\nupscaler = GSR2", Path::new(".")).unwrap();
        assert_eq!(settings.upscaler, PhoneUpscaler::Gsr2);
        settings.apply("[video]\nupscaler = bilinear", Path::new(".")).unwrap();
        assert_eq!(settings.upscaler, PhoneUpscaler::Bilinear);
        assert!(settings.apply("[video]\nupscaler = fsr", Path::new(".")).is_err());
        assert_eq!(settings.render_height, Some(crate::render_scale::RenderHeight::Rows(945)));
    }

    /// The two resolution lines are one key (owner, 2027-01-01), so every
    /// file from before them means what it meant.
    #[test]
    fn files_from_before_the_resolution_lines_keep_their_meaning() {
        use crate::front_end::Video;
        use crate::render_scale::RenderHeight;
        let read = |text: &str| {
            let mut s = Settings::default();
            s.apply(&format!("[video]\nrender_height_version = 2\n{text}"), Path::new(".")).unwrap();
            Video::from_settings(&s)
        };
        let saved = |video: &Video| {
            let keys = with_keys("[video]\n", "video", &video.keys());
            let lines: Vec<String> = keys.lines().filter(|l| l.starts_with("render_height")).map(str::to_owned).collect();
            lines.into_iter().filter(|l| !l.starts_with("render_height_version")).collect::<Vec<_>>()
        };
        let all_rows = cfg!(windows) && !crate::mobile::enabled();
        let (fixed, default) = (RenderHeight::platform_fixed(), read(""));
        assert_eq!(fixed, if all_rows { RenderHeight::Native } else { RenderHeight::Share(50) });
        assert_eq!((default.dynamic, default.render_height), (!all_rows, fixed));
        assert!(saved(&default).is_empty(), "a saved page does not pin the default: {:?}", saved(&default));
        // A player who chose every row keeps every row, on Linux too.
        for (text, height) in [("native", RenderHeight::Native), ("900", RenderHeight::Rows(900)), ("65%", RenderHeight::Share(65))] {
            let video = read(&format!("render_height = {text}"));
            assert_eq!((video.dynamic, video.render_height, video.height()), (false, height, height));
            let pinned = (height != RenderHeight::platform_default()).then(|| format!("render_height = {text}"));
            assert_eq!(saved(&video), Vec::from_iter(pinned));
        }
        let video = read("render_height = auto");
        assert_eq!((video.dynamic, video.render_height, video.height()), (true, fixed, RenderHeight::Auto));
        // The fixed value survives "Dynamic resolution" and a restart.
        let video = Video { dynamic: true, render_height: RenderHeight::Share(80), ..video };
        let text = saved(&video).join("\n");
        assert!(text.ends_with("render_height_fixed = 80%"), "{text}");
        assert_eq!(read(&text), video);
        let mut s = Settings::default();
        assert!(s.apply("[video]\nrender_height_fixed = auto", Path::new(".")).is_err());
    }

    #[test]
    fn career_event_is_an_id_and_absent_outside_the_career() {
        let mut settings = Settings::default();
        assert_eq!(settings.career_event, None);
        settings.apply("[game]\ncareer_event = 45", Path::new(".")).unwrap();
        assert_eq!(settings.career_event, Some(45));
        assert!(settings.apply("[game]\ncareer_event = pro_touge", Path::new(".")).is_err());
    }

    #[test]
    fn render_height_flag_overrides_the_settings_file() {
        let s = with_flags("[video]
render_height = 1080
", "--render-height 720");
        assert_eq!(s.video_render_height(), crate::render_scale::RenderHeight::parse("720").unwrap());
    }

    #[test]
    fn quality_flag_overrides_the_settings_file() {
        let s = with_flags("[video]
shadows = high
", "--quality low");
        assert_eq!(s.shadows, Some(crate::shadow_layout::Quality::parse("low").unwrap()));
    }

    #[test]
    fn a_bad_flag_value_is_a_command_line_error() {
        let mut s = Settings::new();
        let error = apply_player_flags(&mut s, &args("--quality extreme"), Path::new(".")).unwrap_err();
        assert!(error.starts_with("command line:"), "{error}");
    }
}
