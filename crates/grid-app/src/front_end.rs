//! Front end before the race ([research and layout](../../../docs/DRIVER_AIDS.md)):
//! the original's Race Options screen (`event_options`) with its Driver
//! Assists and Go To Race items, and the Driver Aids screen
//! (`driveraids_optionsscreen`).
//!
//! - Driver Aids [D states.bin]: items traction, gearbox, brake, steering in
//!   that order (`itemflow wrapV="true"`), each a wrapping left/right combo
//!   (`IBComboTextSimple wrap="true"`): Off/On, Automatic/Manual; the help
//!   text of the selected item (`IBHelpInfo`); overlay Back and Button3 =
//!   Undo. Traction Control and Braking Assist also have 25 % and 50 %
//!   (AUTHORED, `grid_world::driver_aids`).
//! - The choice applies to the player's car before the first tick
//!   (`Runtime::set_assists`, as FUN_00654C20 at race set-up) and is saved in
//!   `<data dir>/settings.ini` `[assists]` when the screen is left (the
//!   original saves its profile).
//! - Not reachable in the race: the pause menu's Options have Sound, Screen
//!   Setup and Advanced only (docs/PAUSE_MENU.md).
//! - The race is held while the front end is open; keys and pad, and on a
//!   phone the touch menu zones, navigate it (P11).
use crate::input::Actions;
use crate::menu_panel::{Applies, Key, Kind, Line, Owner, Page, Painter, Pointer, Prompt};
use crate::pause_menu::{Labels, Nav, Options, Repeat, View};
use crate::pc_settings::{self, Category, Context, Entry, Setting, Values};
use crate::refresh_pace::{Limit, Mode};
use crate::render_scale::{LEAST_SHARE, RenderHeight, Rows, SHARE_STEP, window_rows};
use crate::settings::{MetalFx, PhoneUpscaler};
use bevy::prelude::*;
use bevy::window::PresentMode;
use grid_tools::source_vehicle::assists::{Assists, Level, Transmission};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    RaceOptions,
    DriverAids,
    PerfTest,
    /// The PC Settings hub (pc_settings.rs, row 423).
    PcSettings,
    /// One of its categories.
    Settings(Category),
    /// The question before a reset to default: the category's, or of
    /// everything (row 429).
    Reset(Option<Category>),
    /// PC Settings was left in a race: which of the changed rows wait
    /// ([`pc_settings::told`]); any answer goes on.
    Told,
}

/// Race Options items [D `event_options` itemflow, the ported subset].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    PerfTest,
    DriverAids,
    Settings,
    Race,
}
/// PC Settings is AUTHORED; its strings are not in the game's language file,
/// so the labels fall back to the plain English ids. Performance test (AUTHORED
/// diagnostics, `perf_test`) comes first, so Go To Race stays the default and
/// last item.
const ITEMS: [(Item, &str, &str); 4] = [
    (
        Item::PerfTest,
        "Performance test",
        "Diagnostics: turn parts of the frame off live; the FPS log line names them (not saved).",
    ),
    (
        Item::DriverAids,
        "event_options_driver_aids_button_title",
        "help_info_event_options_driver_aids_button",
    ),
    (
        Item::Settings,
        pc_settings::TITLE,
        "Display, graphics, performance, sound and the other options of this port.",
    ),
    (
        Item::Race,
        "event_options_exit_to_race_button_title",
        "help_info_event_options_race_button",
    ),
];

/// Driver Aids items in the screen's order [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aid {
    Traction,
    Gearbox,
    Brake,
    Steering,
}
pub(crate) const AIDS: [(Aid, &str, &str); 4] = [
    (
        Aid::Traction,
        "driver_aids_traction_control_toggle_title",
        "help_info_driver_aids_traction_toggle",
    ),
    (
        Aid::Gearbox,
        "driver_aids_transmission_control_toggle_title",
        "",
    ),
    (
        Aid::Brake,
        "driver_aids_braking_assist_toggle_title",
        "help_info_driver_aids_breaking_toggle",
    ),
    (
        Aid::Steering,
        "driver_aids_steering_assist_toggle_title",
        "help_info_driver_aids_steering_toggle",
    ),
];

impl Aid {
    pub(crate) fn row(self) -> &'static (Aid, &'static str, &'static str) {
        AIDS.iter().find(|a| a.0 == self).expect("every aid is listed")
    }

    pub(crate) fn step(self, v: &mut Assists, up: bool) {
        match self {
            Aid::Traction => v.traction_control = v.traction_control.step(up),
            Aid::Brake => v.braking_assist = v.braking_assist.step(up),
            Aid::Steering => v.stability_control = !v.stability_control,
            Aid::Gearbox => {
                v.transmission = match v.transmission {
                    Transmission::Automatic => Transmission::Manual,
                    Transmission::Manual => Transmission::Automatic,
                };
            }
        }
    }

    pub(crate) fn copy(self, from: &Assists, to: &mut Assists) {
        match self {
            Aid::Traction => to.traction_control = from.traction_control,
            Aid::Brake => to.braking_assist = from.braking_assist,
            Aid::Steering => to.stability_control = from.stability_control,
            Aid::Gearbox => to.transmission = from.transmission,
        }
    }

    pub(crate) fn value(self, v: &Assists, labels: &Labels) -> String {
        let l = |id: &str| labels.get(id).to_owned();
        let level = |v: Level| match v.percent() {
            100 => l("on_off_on"),
            0 => l("on_off_off"),
            p => format!("{p}%"),
        };
        match self {
            Aid::Traction => level(v.traction_control),
            Aid::Brake => level(v.braking_assist),
            Aid::Steering => l(if v.stability_control { "on_off_on" } else { "on_off_off" }),
            Aid::Gearbox => l(match v.transmission {
                Transmission::Automatic => "transmission_automatic",
                Transmission::Manual => "transmission_manual",
            }),
        }
    }
}

/// The Driver Assists page can edit a setup without a live race. Its caller
/// owns the surrounding page, settings persistence and application to the car.
#[derive(Clone, Debug)]
pub(crate) struct DriverAids {
    pub(crate) values: Assists,
    undo: Assists,
    row: usize,
}

impl DriverAids {
    pub(crate) fn new(values: Assists) -> Self {
        Self { values, undo: values, row: 0 }
    }

    /// Returns true when Back leaves the page.
    pub(crate) fn step(&mut self, nav: Nav) -> bool {
        let n = AIDS.len();
        if nav.up {
            self.row = (self.row + n - 1) % n;
        }
        if nav.down {
            self.row = (self.row + 1) % n;
        }
        if nav.left || nav.right {
            AIDS[self.row].0.step(&mut self.values, nav.right);
        }
        if nav.button3 {
            self.values = self.undo;
        }
        nav.back
    }

    pub(crate) fn click(&mut self, row: usize) {
        if row == self.row {
            self.step(Nav { right: true, ..default() });
        } else if row < AIDS.len() {
            self.row = row;
        }
    }

    pub(crate) fn values(&self) -> Assists {
        self.values
    }

    pub(crate) fn focused(&self) -> usize {
        self.row
    }

    pub(crate) fn focus(&mut self, row: usize) {
        self.row = row.min(AIDS.len() - 1);
    }

    pub(crate) fn changed(&self) -> bool {
        self.values != self.undo
    }

    pub(crate) fn view(&self, labels: &Labels) -> View {
        let l = |id: &str| labels.get(id).to_owned();
        View {
            title: l("driver_aids_screen_title"),
            subtitle: match AIDS[self.row].2 {
                "" => String::new(),
                id => l(id),
            },
            rows: AIDS
                .iter()
                .enumerate()
                .map(|(i, (aid, id, _))| (l(id), aid.value(&self.values, labels), true, i == self.row))
                .collect(),
            // The original's strip has no hint for changing a value.
            prompts: change_prompts(labels, l("default_buttontext_undo")).split_off(1),
            ..View::default()
        }
    }
}

/// The prompts of a page whose rows change left and right.
fn change_prompts(labels: &Labels, button3: String) -> Vec<Prompt> {
    vec![
        Prompt::new(Key::Change, "Change"),
        Prompt::new(Key::Back, labels.get("default_buttontext_back")),
        Prompt::new(Key::Button3, button3),
    ]
}

/// Performance test rows (AUTHORED diagnostics, `perf_test`): On = that part is
/// drawn, as in the normal game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfRow {
    Shadows,
    Foliage,
    Ground,
    Effects,
    Hud,
    Samples,
    Msaa2,
    MsaaOff,
    Indirect,
    Reflections,
    Lighting,
    MainThreads,
    RenderThreads,
    Empty,
}
/// The Auto cycle row was removed (owner, 2026-10-23, F559); `GRID_PERF_TEST=auto`
/// still runs it.
const PERF_ROWS: [(PerfRow, &str, &str); 14] = [
    (PerfRow::Shadows, "Shadows", "Shadow casting of every mesh (the sun keeps its shadow maps, empty)."),
    (PerfRow::Foliage, "Foliage", "Camera-facing tree and bush billboards."),
    (PerfRow::Ground, "Ground cover", "Grass and ground detail sprites."),
    (PerfRow::Effects, "Smoke, debris, skid marks", "Tyre smoke, wheel debris and skid marks."),
    (PerfRow::Hud, "HUD", "The race HUD and its OSD camera (touch zones stay)."),
    (PerfRow::Samples, "Sample logging", "The periodic drive_*_sample log lines."),
    (PerfRow::Msaa2, "Anti-aliasing 4x", "Off: 2x MSAA instead of 4x (docs/ANDROID_GPU.md)."),
    (PerfRow::MsaaOff, "Anti-aliasing", "Off: no MSAA."),
    (PerfRow::Indirect, "GPU-built draws", "Off: no indirect drawing, the CPU builds every draw."),
    (PerfRow::Reflections, "Car reflections", "Off: the cars' reflection overlays and dynamic cube."),
    (PerfRow::Lighting, "Lighting", "Off: no sun, lamps or sky light; shows the rest of the shading cost."),
    (PerfRow::MainThreads, "Game systems in parallel", "Off: game update systems run one after another on one thread."),
    (PerfRow::RenderThreads, "Render systems in parallel", "Off: render systems run one after another on one thread."),
    (PerfRow::Empty, "Whole scene", "Off: only your car is drawn."),
];

/// The port's own video settings (`[osd] fps`, `[video]`, `[camera]`) and the
/// original's detail preset; pc_settings.rs puts them on its pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoRow {
    Fps,
    /// `[video] window` and `resolution`: the desktop window (row 399).
    DisplayMode,
    WindowSize,
    /// `[video] render_height = auto`.
    Dynamic,
    /// `[video] render_height`: a share of the window's rows.
    RenderHeight,
    PresentMode,
    Refresh,
    Latency,
    /// `[video] fps_limit` (docs/VRR.md).
    FpsLimit,
    /// `[video] refresh_pacing`.
    Pacing,
    /// `[video] heat_protection` (thermal.rs).
    Heat,
    /// `[video] anti_aliasing`: SMAA, DLAA and DLSS (row 396).
    AntiAliasing,
    /// How a scaled picture reaches the screen: a phone's `[video] upscaler`
    /// (row 464, Q67), a Mac's `metalfx`.
    Upscaler,
    CockpitFov,
    BonnetFov,
    ChaseFov,
    /// The original's `graphicsDetail` preset (row 92).
    Detail,
}
/// (row, label, help line); the help says what the row does, the page adds
/// when it applies.
pub(crate) const VIDEO_ROWS: [(VideoRow, &str, &str); 17] = [
    (
        VideoRow::Fps,
        "FPS counter",
        "Shows frames per second, the average and the slowest frame of the last second at the top of the screen, and writes them to the log once a second.",
    ),
    (
        VideoRow::DisplayMode,
        "Display mode",
        "Windowed, or Full screen: borderless over the whole display the game starts on.",
    ),
    (
        VideoRow::WindowSize,
        "Window size",
        "The window's size when windowed. Default: 1280x800.",
    ),
    (
        VideoRow::Dynamic,
        "Dynamic resolution",
        "Draws the 3D picture with fewer rows while the game is slower than 60 frames per second, or than your own lower limit, down to half. Off: the render resolution below.",
    ),
    (
        VideoRow::RenderHeight,
        "Render resolution",
        "How many of the screen's rows the 3D picture is drawn with. Fewer rows: faster, softer.",
    ),
    (
        VideoRow::PresentMode,
        "Present mode",
        "Fifo: classic vsync, no tearing; a late frame waits for the next refresh (60 can drop to 30). Auto vsync: a late frame is shown at once, with possible tearing. Auto no vsync: no waiting at all.",
    ),
    (
        VideoRow::Refresh,
        "Refresh rate",
        "Asks Android for this screen refresh rate (a hint the phone may ignore). System: let the phone decide.",
    ),
    (
        VideoRow::Latency,
        "Frame latency",
        "Frames prepared ahead of the screen. 1: less input lag; 3: smoother when frames are uneven. Default is 2.",
    ),
    (
        VideoRow::FpsLimit,
        "Frame rate limit",
        if cfg!(target_os = "android") {
            "Holds the frame rate at or below this number. At 40 the screen runs at 120 Hz; if you chose 90 Hz or System as its rate, the nearest even number of frames is used."
        } else {
            "Holds the frame rate at or below this number. Below refresh: a few frames under the screen's rate, for G-Sync and FreeSync screens, so frames never wait for vsync. Off: no limit."
        },
    ),
    (
        VideoRow::Pacing,
        "Refresh pacing",
        "On: when frames cannot keep up with the screen, holds them to an even share of its rate (165 Hz: 82.5, 55) instead of an uneven mix. Off: frames are shown as they come, best with G-Sync or FreeSync. Auto: on for phones and Macs, off on Windows and Linux.",
    ),
    (
        VideoRow::Heat,
        "Heat protection",
        "While the phone is hot: a lower resolution first, then 40 and at last 30 frames per second. All comes back when it has cooled.",
    ),
    (
        VideoRow::AntiAliasing,
        "Anti-aliasing",
        "How edges are smoothed. Auto uses DLAA on supported RTX cards and SMAA otherwise. DLSS draws fewer pixels than the render resolution and rebuilds the picture from several frames. Needs Multisampling on.",
    ),
    (
        VideoRow::Upscaler,
        "Upscaling",
        if cfg!(target_os = "macos") {
            "How a 3D picture with fewer rows is stretched to the screen. Auto: MetalFX Temporal, or Spatial where the Mac cannot use it. Temporal: builds the picture from several frames. Spatial: sharpens each frame on its own. Standard: a plain stretch. No effect at a render resolution of 100%."
        } else {
            "Standard: a plain stretch, fastest. GSR 2: calmer and finer lines from several frames, for up to 4 frames per second less."
        },
    ),
    (
        VideoRow::CockpitFov,
        "Cockpit view FOV",
        "Degrees added to the car's original field of view in the cockpit view and its look-back (up and down; the sides follow the screen shape). Default +10: wider than the original.",
    ),
    (
        VideoRow::BonnetFov,
        "Bonnet and bumper FOV",
        "Degrees added to the car's original field of view in the bonnet and bumper views. Default: Original.",
    ),
    (
        VideoRow::ChaseFov,
        "Chase view FOV",
        "Degrees added to the car's original field of view in the chase views. Default: Original.",
    ),
    (
        VideoRow::Detail,
        "pc_gfx_title_overall",
        "The original's graphics detail preset: it sets all the quality options below. Custom: the options match no preset (this port's default).",
    ),
];

pub(crate) fn video_row(row: VideoRow) -> &'static (VideoRow, &'static str, &'static str) {
    VIDEO_ROWS.iter().find(|r| r.0 == row).expect("every Video row is listed")
}

/// Help for the original's advanced graphics options (AUTHORED: the port's
/// own; docs/GRAPHICS_OPTIONS.md lists what is not ported).
pub(crate) const ADVANCED_HELP: &str = "One of the original's advanced graphics options.";

/// The FOV offsets the sliders step through (the settings file takes
/// any whole degree in `camera::Fov::RANGE`).
const FOV_STEPS: [i32; 9] = [-10, -5, 0, 5, 10, 15, 20, 25, 30];

/// A Mac's ways to stretch the picture (`[video] metalfx`).
const METALFX: [Option<MetalFx>; 4] = [None, Some(MetalFx::Temporal), Some(MetalFx::Spatial), Some(MetalFx::Off)];
const PRESENT_MODES: [PresentMode; 3] = [
    PresentMode::Fifo,
    PresentMode::AutoVsync,
    PresentMode::AutoNoVsync,
];
const REFRESH: [Option<f32>; 4] = [None, Some(60.), Some(90.), Some(120.)];
const LATENCY: [Option<u32>; 4] = [None, Some(1), Some(2), Some(3)];
const FPS_LIMITS: [Limit; 13] = [
    Limit::Off,
    Limit::BelowRefresh,
    Limit::Hz(30),
    Limit::Hz(40),
    Limit::Hz(60),
    Limit::Hz(72),
    Limit::Hz(90),
    Limit::Hz(100),
    Limit::Hz(120),
    Limit::Hz(144),
    Limit::Hz(160),
    Limit::Hz(200),
    Limit::Hz(240),
];

/// The limits on offer: a phone with these display modes has only such rates
/// below 60 as its screen shows evenly.
fn fps_limits(phone_modes: Option<&[f32]>) -> Vec<Limit> {
    let Some(modes) = phone_modes else { return FPS_LIMITS.to_vec() };
    let between = crate::refresh_pace::between(modes).map(Limit::Hz);
    FPS_LIMITS.iter().filter_map(|limit| if *limit == Limit::Hz(40) { between } else { Some(*limit) }).collect()
}

const PACING: [Mode; 3] = [Mode::Auto, Mode::On, Mode::Off];
const DISPLAY_MODES: [Option<crate::settings::WindowMode>; 2] =
    [None, Some(crate::settings::WindowMode::Fullscreen)];
/// Common 16:10 and 16:9 window sizes; a size set in the file that is not
/// listed shows as it is and the next step goes to the default.
const WINDOW_SIZES: [Option<(u32, u32)>; 8] = [
    None,
    Some((1280, 720)),
    Some((1440, 900)),
    Some((1600, 900)),
    Some((1680, 1050)),
    Some((1920, 1080)),
    Some((2560, 1440)),
    Some((3840, 2160)),
];

/// The next value in `list` (wrapping); a value not in the list goes to the
/// first entry.
pub(crate) fn cycle<T: PartialEq + Copy>(list: &[T], current: T, up: bool) -> T {
    let n = list.len();
    match list.iter().position(|v| *v == current) {
        Some(i) if up => list[(i + 1) % n],
        Some(i) => list[(i + n - 1) % n],
        None => list[0],
    }
}

/// The Video screen's values; defaults are the settings' defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Video {
    pub fps: bool,
    /// "Dynamic resolution", and "Render resolution" without it, which is
    /// never `Auto`; both are `[video] render_height` ([`Self::height`]).
    pub dynamic: bool,
    pub render_height: RenderHeight,
    pub present_mode: PresentMode,
    pub refresh_hz: Option<f32>,
    pub frame_latency: Option<u32>,
    /// `[video] fps_limit` and `refresh_pacing` (refresh_pace.rs).
    pub fps_limit: Limit,
    pub refresh_pacing: Mode,
    /// `[video] heat_protection`, phones only.
    pub heat: bool,
    /// `[video] anti_aliasing`, None follows the GPU at race startup.
    pub anti_aliasing: Option<u8>,
    /// `[video] upscaler`, for phones, and `metalfx`, for Macs.
    pub upscaler: PhoneUpscaler,
    pub metalfx: Option<MetalFx>,
    /// `[video] window` and `resolution` (row 399); `None` is the default.
    pub window: Option<crate::settings::WindowMode>,
    pub window_size: Option<(u32, u32)>,
    /// `[camera]` FOV offsets (owner deviation, row 103).
    pub fov: crate::camera::Fov,
    /// `[graphics]` preset and advanced options (row 92).
    pub graphics: crate::graphics_options::Choice,
    /// `[video] shadows`, which wins over `[graphics]` and only the settings
    /// file can set; a step of the Shadows or Detail row takes its place.
    pub shadows: Option<crate::shadow_layout::Quality>,
    /// The Picture screen's `[video]` keys (rows 400-402).
    pub picture: crate::picture::Picture,
}

impl Video {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            fps: s.osd_fps.unwrap_or(cfg!(target_os = "android")),
            dynamic: s.video_render_height() == RenderHeight::Auto,
            render_height: s.video_fixed_height(),
            present_mode: s.present_mode.unwrap_or_default(),
            refresh_hz: s.video_refresh_hz(),
            frame_latency: s.frame_latency.map(|n| n.get()),
            fps_limit: s.video_fps_limit(),
            refresh_pacing: s.video_refresh_pacing(),
            heat: s.heat_protection.unwrap_or(false),
            anti_aliasing: s.anti_aliasing,
            upscaler: s.upscaler,
            metalfx: s.metalfx,
            // An explicit `windowed` is the default.
            window: s.window.filter(|mode| *mode == crate::settings::WindowMode::Fullscreen),
            window_size: s.window_resolution,
            fov: s.fov(),
            graphics: s.graphics_options,
            shadows: s.shadows,
            picture: crate::picture::Picture::from_settings(s),
        }
    }

    /// The height the two resolution lines ask for.
    pub fn height(&self) -> RenderHeight {
        if self.dynamic { RenderHeight::Auto } else { self.render_height }
    }

    /// `[camera]` keys for the settings file.
    pub fn camera_keys(&self) -> Vec<(&'static str, Option<String>)> {
        use crate::camera::Fov;
        vec![
            ("cockpit_fov", Some(Fov::text(self.fov.cockpit))),
            ("bonnet_fov", Some(Fov::text(self.fov.bonnet))),
            ("chase_fov", Some(Fov::text(self.fov.chase))),
        ]
    }

    /// `[video]` keys for the settings file; default latency removes the key.
    pub fn keys(&self) -> Vec<(&'static str, Option<String>)> {
        let mut keys = vec![
            // Absent at the default, so that a saved page does not pin it.
            (
                "render_height",
                (self.height() != RenderHeight::platform_default()).then(|| self.height().key()),
            ),
            (
                "render_height_fixed",
                (self.dynamic && self.render_height != RenderHeight::platform_fixed()).then(|| self.render_height.key()),
            ),
            ("present_mode", Some(present_name(self.present_mode).into())),
            (
                "refresh_hz",
                Some(
                    self.refresh_hz
                        .map_or("system".into(), |hz| format!("{hz}")),
                ),
            ),
            ("frame_latency", self.frame_latency.map(|n| n.to_string())),
            ("fps_limit", (self.fps_limit != Limit::Off).then(|| self.fps_limit.key())),
            (
                "refresh_pacing",
                (self.refresh_pacing != Mode::Auto).then(|| self.refresh_pacing.key().into()),
            ),
            ("heat_protection", self.heat.then(|| "on".into())),
            (
                "anti_aliasing",
                self.anti_aliasing.map(|code| crate::graphics::aa_name(code).into()),
            ),
            ("upscaler", (self.upscaler == PhoneUpscaler::Gsr2).then(|| "gsr2".into())),
            (
                "metalfx",
                self.metalfx.map(|metalfx| match metalfx {
                    MetalFx::Temporal => "temporal".into(),
                    MetalFx::Spatial => "spatial".into(),
                    MetalFx::Off => "off".into(),
                }),
            ),
            (
                "window",
                self.window.map(|mode| match mode {
                    crate::settings::WindowMode::Windowed => "windowed".into(),
                    crate::settings::WindowMode::Fullscreen => "fullscreen".into(),
                }),
            ),
            ("resolution", self.window_size.map(|(w, h)| format!("{w}x{h}"))),
            (
                "render_height_version",
                Some(crate::settings::RENDER_HEIGHT_VERSION.to_string()),
            ),
            (
                "refresh_hz_version",
                Some(crate::settings::REFRESH_HZ_VERSION.to_string()),
            ),
        ];
        keys.push(("shadows", self.shadows.map(|q| q.name().into())));
        keys.extend(self.picture.keys());
        keys
    }

    /// Takes `row`'s value from `from` (Undo and reset to default).
    pub(crate) fn copy(&mut self, row: VideoRow, from: &Video) {
        match row {
            VideoRow::Fps => self.fps = from.fps,
            VideoRow::DisplayMode => self.window = from.window,
            VideoRow::WindowSize => self.window_size = from.window_size,
            VideoRow::Dynamic => self.dynamic = from.dynamic,
            VideoRow::RenderHeight => self.render_height = from.render_height,
            VideoRow::PresentMode => self.present_mode = from.present_mode,
            VideoRow::Refresh => self.refresh_hz = from.refresh_hz,
            VideoRow::Latency => self.frame_latency = from.frame_latency,
            VideoRow::FpsLimit => self.fps_limit = from.fps_limit,
            VideoRow::Pacing => self.refresh_pacing = from.refresh_pacing,
            VideoRow::Heat => self.heat = from.heat,
            VideoRow::AntiAliasing => self.anti_aliasing = from.anti_aliasing,
            VideoRow::Upscaler => (self.upscaler, self.metalfx) = (from.upscaler, from.metalfx),
            VideoRow::CockpitFov => self.fov.cockpit = from.fov.cockpit,
            VideoRow::BonnetFov => self.fov.bonnet = from.fov.bonnet,
            VideoRow::ChaseFov => self.fov.chase = from.fov.chase,
            // The preset sets every option below it.
            VideoRow::Detail => (self.graphics, self.shadows) = (from.graphics, from.shadows),
        }
    }

    fn fov_mut(&mut self, row: VideoRow) -> Option<&mut i32> {
        match row {
            VideoRow::CockpitFov => Some(&mut self.fov.cockpit),
            VideoRow::BonnetFov => Some(&mut self.fov.bonnet),
            VideoRow::ChaseFov => Some(&mut self.fov.chase),
            _ => None,
        }
    }

    /// The row's place on its slider, 0..1 (the FOV rows and the render
    /// resolution).
    pub(crate) fn slider(&self, row: VideoRow) -> Option<f32> {
        if row == VideoRow::RenderHeight {
            let percent = self.render_height.percent(window_rows());
            return Some((percent - LEAST_SHARE) as f32 / (100 - LEAST_SHARE) as f32);
        }
        let mut video = *self;
        let offset = *video.fov_mut(row)?;
        let [lo, hi] = [FOV_STEPS[0], FOV_STEPS[FOV_STEPS.len() - 1]];
        Some((offset - lo) as f32 / (hi - lo) as f32).map(|at| at.clamp(0., 1.))
    }

    pub(crate) fn slide(&mut self, row: VideoRow, at: f32) {
        if row == VideoRow::RenderHeight {
            let steps = (at.clamp(0., 1.) * ((100 - LEAST_SHARE) / SHARE_STEP) as f32).round() as u32;
            self.render_height = RenderHeight::share(LEAST_SHARE + steps * SHARE_STEP);
        }
        if let Some(offset) = self.fov_mut(row) {
            *offset = FOV_STEPS[(at.clamp(0., 1.) * (FOV_STEPS.len() - 1) as f32).round() as usize];
        }
    }

    pub(crate) fn change(&mut self, row: VideoRow, up: bool) {
        match row {
            VideoRow::Fps => self.fps = !self.fps,
            VideoRow::Dynamic => self.dynamic = !self.dynamic,
            VideoRow::RenderHeight => self.render_height = self.render_height.step(window_rows(), up),
            VideoRow::PresentMode => {
                self.present_mode = cycle(&PRESENT_MODES, self.present_mode, up)
            }
            VideoRow::Refresh => self.refresh_hz = cycle(&REFRESH, self.refresh_hz, up),
            VideoRow::Latency => self.frame_latency = cycle(&LATENCY, self.frame_latency, up),
            VideoRow::FpsLimit => {
                let modes = crate::mobile::enabled().then(crate::refresh_pace::phone_modes);
                self.fps_limit = cycle(&fps_limits(modes), self.fps_limit, up);
            }
            VideoRow::Heat => self.heat = !self.heat,
            VideoRow::DisplayMode | VideoRow::WindowSize if cfg!(target_os = "android") => {}
            VideoRow::DisplayMode => self.window = cycle(&DISPLAY_MODES, self.window, up),
            VideoRow::WindowSize => self.window_size = cycle(&WINDOW_SIZES, self.window_size, up),
            VideoRow::Pacing => self.refresh_pacing = cycle(&PACING, self.refresh_pacing, up),
            VideoRow::AntiAliasing => {
                self.anti_aliasing = cycle(&aa_choices(), self.anti_aliasing, up)
            }
            VideoRow::Upscaler if cfg!(target_os = "macos") => self.metalfx = cycle(&METALFX, self.metalfx, up),
            VideoRow::Upscaler => {
                self.upscaler = cycle(&[PhoneUpscaler::Bilinear, PhoneUpscaler::Gsr2], self.upscaler, up)
            }
            // A slider stops at its ends; a value from the file between two
            // steps goes to the next one.
            VideoRow::CockpitFov | VideoRow::BonnetFov | VideoRow::ChaseFov => {
                if let Some(offset) = self.fov_mut(row) {
                    let next = if up {
                        FOV_STEPS.iter().find(|s| **s > *offset)
                    } else {
                        FOV_STEPS.iter().rev().find(|s| **s < *offset)
                    };
                    *offset = next.copied().unwrap_or(*offset);
                }
            }
            VideoRow::Detail => {
                self.graphics.step_detail(up);
                self.shadows = None;
            }
        }
    }

    /// Steps an option below the Detail row.
    pub(crate) fn step_option(&mut self, opt: crate::graphics_options::Opt, up: bool) {
        if opt == crate::graphics_options::Opt::Shadows
            && let Some(quality) = self.shadows.take()
        {
            self.graphics.follow_file_shadows(quality, up);
        }
        self.graphics.step(opt, up);
    }

    /// The name of what an option below the Detail row draws.
    pub(crate) fn option_label(&self, opt: crate::graphics_options::Opt) -> &'static str {
        use crate::shadow_layout::Quality;
        match self.shadows.filter(|_| opt == crate::graphics_options::Opt::Shadows) {
            None => self.graphics.label(opt),
            Some(Quality::Off) => "on_off_off",
            Some(Quality::Low) => "setting_quantifier_low",
            Some(Quality::Medium) => "setting_quantifier_medium",
            Some(Quality::High) => "setting_quantifier_high",
            Some(Quality::Ultra) => "setting_quantifier_ultra",
        }
    }

    /// `rows`: the window's and the dynamic height's, shown beside the two
    /// resolution lines.
    pub(crate) fn value(&self, row: VideoRow, rows: Rows) -> String {
        match row {
            VideoRow::Fps => if self.fps { "On" } else { "Off" }.into(),
            VideoRow::Heat => if self.heat { "On" } else { "Off" }.into(),
            VideoRow::Dynamic => match (self.dynamic, rows.dynamic) {
                (true, Some(r)) => format!("On ({r} rows)"),
                (true, None) => "On".into(),
                (false, _) => "Off".into(),
            },
            VideoRow::RenderHeight => match (self.render_height, rows.window) {
                (RenderHeight::Rows(r), _) => format!("{r} rows"),
                (height, Some(window)) => {
                    format!("{}% ({} rows)", height.percent(window), height.rows(window).unwrap_or(window))
                }
                (height, None) => format!("{}%", height.percent(0)),
            },
            VideoRow::PresentMode => match self.present_mode {
                PresentMode::Fifo => "Fifo (vsync)".into(),
                PresentMode::AutoVsync => "Auto vsync".into(),
                PresentMode::AutoNoVsync => "Auto no vsync".into(),
                other => format!("{other:?}"),
            },
            VideoRow::Refresh => self
                .refresh_hz
                .map_or("System".into(), |hz| format!("{hz} Hz")),
            VideoRow::Latency => self
                .frame_latency
                .map_or("Default (2)".into(), |n| n.to_string()),
            VideoRow::Upscaler if cfg!(target_os = "macos") => match self.metalfx {
                None => "Auto".into(),
                Some(MetalFx::Temporal) => "MetalFX Temporal".into(),
                Some(MetalFx::Spatial) => "MetalFX Spatial".into(),
                Some(MetalFx::Off) => "Standard".into(),
            },
            VideoRow::Upscaler => match self.upscaler {
                PhoneUpscaler::Bilinear => "Standard".into(),
                PhoneUpscaler::Gsr2 => "GSR 2".into(),
            },
            VideoRow::DisplayMode | VideoRow::WindowSize if cfg!(target_os = "android") => "Phone screen".into(),
            VideoRow::DisplayMode => match self.window {
                None | Some(crate::settings::WindowMode::Windowed) => "Windowed".into(),
                Some(crate::settings::WindowMode::Fullscreen) => "Full screen".into(),
            },
            VideoRow::WindowSize => {
                let (w, h) = self.window_size.unwrap_or(crate::settings::WINDOW_SIZE);
                let size = format!("{w}x{h}");
                match (self.window, self.window_size) {
                    (Some(crate::settings::WindowMode::Fullscreen), _) => "The display's".into(),
                    (_, None) => format!("Default ({size})"),
                    _ => size,
                }
            }
            VideoRow::FpsLimit => match self.fps_limit {
                Limit::Off => "Off".into(),
                Limit::BelowRefresh => "Below refresh".into(),
                Limit::Hz(n) => format!("{n} FPS"),
            },
            VideoRow::Pacing => match self.refresh_pacing {
                Mode::Auto if Mode::Auto.enabled() => "Auto (on)".into(),
                Mode::Auto => "Auto (off)".into(),
                Mode::On => "On".into(),
                Mode::Off => "Off".into(),
            },
            VideoRow::AntiAliasing if self.graphics.knobs().anti_aliasing_off => {
                "Off (Multisampling)".into()
            }
            VideoRow::AntiAliasing => self.anti_aliasing.map_or("Auto", aa_label).into(),
            VideoRow::CockpitFov => fov_value(self.fov.cockpit),
            VideoRow::BonnetFov => fov_value(self.fov.bonnet),
            VideoRow::ChaseFov => fov_value(self.fov.chase),
            // Language ids, looked up by the view.
            VideoRow::Detail => self
                .graphics
                .shown_detail()
                .filter(|_| self.shadows.is_none() || self.shadows == self.graphics.knobs().shadows)
                .map_or(crate::graphics_options::CUSTOM_LABEL, |d| crate::graphics_options::DETAILS[d].1)
                .into(),
        }
    }
}

/// Keep Auto distinct from an explicit SMAA selection across machines.
fn aa_choices() -> Vec<Option<u8>> {
    let mut list = vec![None, Some(1)];
    if crate::graphics::native_aa_available() {
        list.extend(crate::graphics::NativeAaMode::ALL.map(|mode| Some(mode as u8)));
    }
    list
}

fn aa_label(code: u8) -> &'static str {
    match code {
        0 => "TAA",
        2 => "Off",
        3 => "DLAA",
        4 => "DLSS Quality",
        5 => "DLSS Balanced",
        6 => "DLSS Performance",
        7 => "DLSS Ultra performance",
        _ => "SMAA",
    }
}

fn fov_value(offset: i32) -> String {
    if offset == 0 { "Original".into() } else { format!("{offset:+}°") }
}

fn present_name(mode: PresentMode) -> &'static str {
    match mode {
        PresentMode::AutoVsync => "auto_vsync",
        PresentMode::AutoNoVsync => "auto_no_vsync",
        _ => "fifo",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Go To Race with these aids.
    Race(Assists),
    /// Return to Race Day before the race starts.
    BackToRaceDay,
    /// The Driver Aids screen was left with a changed choice.
    Save(Assists),
    /// PC Settings was left with changed values.
    SaveSettings(Box<Changes>),
}

/// The parts of PC Settings to save; each has its own keys of the settings
/// file.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    pub video: Option<Video>,
    pub options: Option<Options>,
    pub aids: Option<Assists>,
    pub input: Option<crate::input::Settings>,
}

#[derive(Resource)]
pub struct FrontEnd {
    pub open: bool,
    pub screen: Screen,
    return_to_race_day: bool,
    /// PC Settings alone, over the main menu (`options_menu`, row 411) or the
    /// pause menu: Back closes it instead of going to Race Options.
    standalone: bool,
    /// The main menu's Options list is asked for or up (row 411).
    pub(crate) options_list: bool,
    /// Which screen of it alone ([`FrontEnd::ask_setup`]).
    pub(crate) setup: Option<crate::pause_menu::Setup>,
    /// One settings page alone ([`FrontEnd::open_page`]): Back closes it
    /// instead of going to the hub.
    page_alone: bool,
    item: usize,
    row: usize,
    aids: DriverAids,
    /// The last saved (or loaded) choice.
    saved: Assists,
    repeat: Repeat,
    /// Video values (applied live by `apply_video`) and the last saved.
    pub video: Video,
    video_saved: Video,
    /// The pause menu's options ([`mirror_options`]) and the last saved.
    pub options: Options,
    options_saved: Options,
    /// `[input]` (input_options.rs).
    pub input: crate::input::Settings,
    input_saved: crate::input::Settings,
    /// `options.tunes` are the dead zones in use ([`FrontEnd::show_tunes`]).
    tunes_known: bool,
    /// The running race has force feedback (ffb.rs).
    pub feedback_live: bool,
    /// The bindings in use, as Buttons and keys shows them (input_options.rs).
    pub bound: crate::bindings::Shown,
    /// Whose symbols the pad has (button_art.rs).
    pub family: crate::button_art::Family,
    /// The question for a new key is up (bindings.rs); the menu waits.
    capture: Option<crate::bindings::Capture>,
    /// The touch layout's editor is open (touch_editor.rs); the menu waits.
    pub(crate) layout_editor: Option<crate::touch_editor::Screen>,
    /// The values when the settings page was opened (Undo).
    undo: Values,
    /// The reset question's answer: 1 is Yes.
    answer: usize,
    /// The values when PC Settings was opened.
    opened: Values,
    /// The values the race runs with; `None` before PC Settings is opened,
    /// and in the main menu, which has no race.
    running: Option<Values>,
    /// A race is loaded.
    in_race: bool,
    /// The rows [`Screen::Told`] names.
    told: Vec<Setting>,
    /// Performance test switches (live, never saved).
    pub perf: crate::perf_test::Switches,
    /// Rows the `Auto` render height renders now (`apply_video`).
    pub rows: Rows,
    /// What the running race draws, for the picture rows that apply live.
    pub picture_running: crate::picture::Running,
    /// Where the choice is saved (`<data dir>/settings.ini`).
    pub settings: std::path::PathBuf,
    /// Menu widget sounds of the last steps (hud_sound::menu_cue).
    pub(crate) sounds: Vec<grid_tools::hud_audio::Cue>,
}

impl FrontEnd {
    pub fn new(values: Assists, video: Video) -> Self {
        Self {
            open: true,
            screen: Screen::RaceOptions,
            return_to_race_day: false,
            standalone: false,
            options_list: false,
            setup: None,
            page_alone: false,
            // `active_default="race"`.
            item: ITEMS.len() - 1,
            video,
            video_saved: video,
            options: Options::default(),
            options_saved: Options::default(),
            input: Default::default(),
            input_saved: Default::default(),
            tunes_known: false,
            feedback_live: false,
            bound: Default::default(),
            family: Default::default(),
            capture: None,
            layout_editor: None,
            undo: Values { video, options: Options::default(), aids: values, input: Default::default() },
            answer: 0,
            opened: Values { video, options: Options::default(), aids: values, input: Default::default() },
            running: None,
            in_race: true,
            told: Vec::new(),
            perf: Default::default(),
            rows: Rows::default(),
            picture_running: Default::default(),
            row: 0,
            aids: DriverAids::new(values),
            saved: values,
            repeat: Repeat::default(),
            settings: crate::settings::data_dir().join("settings.ini"),
            sounds: Vec::new(),
        }
    }

    /// The main menu's Options (row 411): PC Settings alone, closed until
    /// [`FrontEnd::open_settings`]; Back saves a change and closes it.
    pub fn options_menu(video: Video, aids: Assists) -> Self {
        let mut front = Self::new(aids, video);
        front.open = false;
        front.standalone = true;
        front.in_race = false;
        front.screen = Screen::PcSettings;
        front
    }

    /// Opens the PC Settings hub (row 423) alone at its first category; Back
    /// saves a change and closes it. The race front end is not reopened
    /// after the start, so it stays standalone for the rest of the race.
    pub fn open_settings(&mut self) {
        self.open = true;
        self.standalone = true;
        self.enter_settings();
        self.sounds.push(grid_tools::hud_audio::Cue::ScreenWhooshIn);
    }

    /// Opens one page alone, as the garage's Options link to it (row 33 of
    /// the comparison of 26 December 2026): Back saves a change and closes it.
    pub(crate) fn open_page(&mut self, category: Category, at: Option<Setting>) {
        self.open_settings();
        self.page_alone = true;
        self.screen = Screen::Settings(category);
        let page = pc_settings::entries(category);
        self.row = at.and_then(|at| page.iter().position(|e| *e == Entry::Row(at)))
            .unwrap_or_else(|| pc_settings::first_row(&page));
        self.undo = self.values();
    }

    /// Opens the original's Driver Assists alone.
    pub(crate) fn open_aids(&mut self) {
        self.open_settings();
        self.page_alone = true;
        self.screen = Screen::DriverAids;
        self.aids = DriverAids::new(self.aids.values);
    }

    fn enter_settings(&mut self) {
        self.page_alone = false;
        self.screen = Screen::PcSettings;
        self.row = 0;
        self.options_saved = self.options;
        self.opened = self.values();
        // The pause menu's Sound Setup may have changed the output before.
        let mut running = self.opened;
        running.options.speakers = crate::voice_out::Speakers::applied();
        running.options.hrtf = crate::voice_out::headphones();
        self.running.get_or_insert(running);
    }

    /// PC Settings is up: its options are the player's latest.
    fn in_settings(&self) -> bool {
        self.open && matches!(self.screen, Screen::PcSettings | Screen::Settings(_) | Screen::Reset(_))
    }

    /// The cursor stands on one of the HUD's own rows (its size, margins and aids)
    /// in PC Settings: the race shows its HUD beside the page, so that the
    /// player sees what the row does.
    pub(crate) fn previews_hud(&self) -> bool {
        use crate::pause_menu::{Field, HUD};
        let Screen::Settings(category) = self.screen else {
            return false;
        };
        self.open
            && matches!(pc_settings::entries(category).get(self.row),
                Some(Entry::Row(Setting::Option(field))) if HUD.iter().any(|row| row.1 == *field) || matches!(field, Field::CornerLight | Field::RivalArrows))
    }

    fn values(&self) -> Values {
        Values { video: self.video, options: self.options, aids: self.aids.values, input: self.input }
    }

    fn set(&mut self, values: Values) {
        self.video = values.video;
        self.options = values.options;
        self.aids.values = values.aids;
        self.input = values.input;
    }

    pub fn set_input(&mut self, input: crate::input::Settings) {
        self.input = input;
        self.input_saved = input;
    }

    /// The dead zones and saturations in use, which a device preset without
    /// a value in `[input]` gives; showing them is no change to save.
    pub fn show_tunes(&mut self, tunes: [[u8; 2]; 3]) {
        self.tunes_known = true;
        if self.options.tunes != tunes {
            self.options.tunes = tunes;
        }
        self.options_saved.tunes = tunes;
    }

    fn context(&self) -> Context {
        Context {
            before_race: !self.standalone,
            rows: self.rows,
            picture: self.picture_running,
            feedback: self.feedback_live,
        }
    }

    /// The main menu's Options: asks for the Options list
    /// ([`crate::pause_menu::install_menu_options`]); the menu takes no
    /// input until it closes ([`FrontEnd::busy`]).
    pub fn ask_options_list(&mut self) {
        self.options_list = true;
    }

    /// As [`FrontEnd::ask_options_list`], for one screen of the list alone.
    pub(crate) fn ask_setup(&mut self, setup: crate::pause_menu::Setup) {
        self.setup = Some(setup);
        self.options_list = true;
    }

    /// PC Settings or the main menu's Options list is up.
    pub fn busy(&self) -> bool {
        self.open || self.options_list
    }

    fn close_settings(&mut self) {
        if self.standalone {
            self.open = false;
        } else {
            self.screen = Screen::RaceOptions;
        }
    }

    /// Back on the PC Settings hub: closes it when it stands alone, else
    /// returns to Race Options; saves the changes. In a race it first says
    /// which of them wait.
    fn leave_settings(&mut self) -> Option<Command> {
        let running = self.running.filter(|_| self.in_race);
        self.told = running.map_or(Vec::new(), |running| {
            pc_settings::waiting(&self.opened, &running, &self.values(), self.context())
        });
        if self.told.is_empty() {
            self.close_settings();
        } else {
            self.screen = Screen::Told;
        }
        let changes = Changes {
            video: (self.video != self.video_saved).then_some(self.video),
            options: (self.options != self.options_saved).then_some(self.options),
            aids: (self.aids.values != self.saved).then_some(self.aids.values),
            input: (self.input != self.input_saved).then_some(self.input),
        };
        self.video_saved = self.video;
        self.options_saved = self.options;
        self.input_saved = self.input;
        self.saved = self.aids.values;
        (changes != Changes::default()).then(|| Command::SaveSettings(Box::new(changes)))
    }

    /// The pointer chose a line (row 425).
    pub fn point(&mut self, line: usize) {
        let row = match self.screen {
            Screen::RaceOptions => &mut self.item,
            Screen::DriverAids => &mut self.aids.row,
            Screen::Reset(_) => &mut self.answer,
            Screen::Told => return,
            Screen::PerfTest | Screen::PcSettings | Screen::Settings(_) => &mut self.row,
        };
        if std::mem::replace(row, line) != line {
            self.sounds.push(grid_tools::hud_audio::Cue::UdlrMove);
        }
    }

    /// The pointer holds the chosen line's slider at `at`, 0..1.
    pub fn slide(&mut self, at: f32) {
        if let Screen::Settings(category) = self.screen
            && let Some(Entry::Row(setting)) = pc_settings::entries(category).get(self.row)
        {
            let mut values = self.values();
            setting.slide(&mut values, at);
            if values != self.values() {
                self.set(values);
                self.sounds.push(grid_tools::hud_audio::Cue::ItemDiscrete);
            }
        }
    }

    /// One frame of the pointer, then of the keys and pad with its clicks.
    fn take(&mut self, pointed: &crate::menu_panel::Pointed, nav: Nav, actions: &mut Actions) -> Option<Command> {
        if let Some(line) = pointed.line {
            self.point(line);
        }
        if let Some(at) = pointed.fraction {
            self.slide(at);
        }
        self.step(pointed.merge(nav, actions))
    }

    /// One frame of menu input; queues its widget sounds in `sounds`.
    pub fn step(&mut self, nav: Nav) -> Option<Command> {
        let before = (self.open, self.screen);
        let cursor_before = (self.item, self.row, self.aids.row, self.answer);
        let values = (self.values(), self.perf);
        let command = self.navigate(nav);
        if before.0 {
            let left = before.1 != self.screen
                || !self.open
                || matches!(&command, Some(Command::BackToRaceDay));
            let cursor = cursor_before != (self.item, self.row, self.aids.row, self.answer);
            let value = values != (self.values(), self.perf);
            let side = self.screen != Screen::RaceOptions;
            self.sounds.extend(crate::hud_sound::menu_cue(&nav, left, cursor, value, side));
            // The reset question is a popup over its page.
            let popup = |screen| matches!(screen, Screen::Reset(_) | Screen::Told);
            self.sounds.extend(crate::hud_sound::overlay_cue(popup(before.1), popup(self.screen)));
            if !self.open {
                self.sounds.push(grid_tools::hud_audio::Cue::ScreenWhooshOut);
            }
        }
        command
    }

    fn navigate(&mut self, nav: Nav) -> Option<Command> {
        if !self.open {
            return None;
        }
        match self.screen {
            Screen::RaceOptions => {
                if nav.back && self.return_to_race_day {
                    return Some(Command::BackToRaceDay);
                }
                let n = ITEMS.len();
                if nav.up {
                    self.item = (self.item + n - 1) % n;
                }
                if nav.down {
                    self.item = (self.item + 1) % n;
                }
                if nav.select {
                    match ITEMS[self.item].0 {
                        Item::DriverAids => {
                            self.screen = Screen::DriverAids;
                            self.aids = DriverAids::new(self.aids.values);
                        }
                        Item::Settings => self.enter_settings(),
                        Item::PerfTest => {
                            self.screen = Screen::PerfTest;
                            self.row = 0;
                        }
                        Item::Race => {
                            self.open = false;
                            if let Some(running) = &mut self.running {
                                running.aids = self.aids.values;
                            }
                            return Some(Command::Race(self.aids.values));
                        }
                    }
                }
                None
            }
            Screen::DriverAids => {
                if self.aids.step(nav) {
                    if self.page_alone {
                        return self.leave_settings();
                    }
                    self.screen = Screen::RaceOptions;
                    if self.aids.values != self.saved {
                        self.saved = self.aids.values;
                        return Some(Command::Save(self.aids.values));
                    }
                }
                None
            }
            Screen::PerfTest => {
                let n = PERF_ROWS.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                if nav.left || nav.right || nav.select {
                    let p = &mut self.perf;
                    match PERF_ROWS[self.row].0 {
                        PerfRow::Shadows => p.shadows = !p.shadows,
                        PerfRow::Foliage => p.foliage = !p.foliage,
                        PerfRow::Ground => p.ground = !p.ground,
                        PerfRow::Effects => p.effects = !p.effects,
                        PerfRow::Hud => p.hud = !p.hud,
                        PerfRow::Samples => p.samples = !p.samples,
                        PerfRow::Msaa2 => p.msaa2 = !p.msaa2,
                        PerfRow::MsaaOff => p.msaa_off = !p.msaa_off,
                        PerfRow::Indirect => p.no_indirect = !p.no_indirect,
                        PerfRow::Reflections => p.reflections = !p.reflections,
                        PerfRow::Lighting => p.lighting = !p.lighting,
                        PerfRow::MainThreads => p.main_single = !p.main_single,
                        PerfRow::RenderThreads => p.render_single = !p.render_single,
                        PerfRow::Empty => p.empty = !p.empty,
                    }
                }
                if nav.button3 {
                    self.perf = Default::default();
                }
                if nav.back {
                    self.screen = Screen::RaceOptions;
                }
                None
            }
            Screen::PcSettings => {
                use crate::pc_settings::CATEGORIES;
                let n = CATEGORIES.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                let category = CATEGORIES[self.row].0;
                if nav.select {
                    self.screen = Screen::Settings(category);
                    self.row = pc_settings::first_row(&pc_settings::entries(category));
                    self.undo = self.values();
                    return None;
                }
                if nav.back {
                    return self.leave_settings();
                }
                None
            }
            Screen::Settings(category) => {
                let page = pc_settings::entries(category);
                if nav.up || nav.down {
                    self.row = pc_settings::step_row(&page, self.row, nav.up);
                }
                let mut values = self.values();
                if let Some(Entry::Row(setting)) = page.get(self.row).copied() {
                    let reset = match setting {
                        Setting::ResetPage => Some(Some(category)),
                        Setting::ResetAll => Some(None),
                        _ => None,
                    };
                    if setting == Setting::PacksFolder {
                        if nav.select && let Some(dir) = crate::settings::mods_dir() {
                            crate::update::open_folder(&dir);
                            return None;
                        }
                    } else if let Setting::Bind(class, action) = setting {
                        if nav.select {
                            self.capture = Some(crate::bindings::Capture::new(class, action));
                            return None;
                        }
                    } else if setting == Setting::Input(crate::input_options::Row::Layout) {
                        if nav.select && setting.off(&values).is_none() {
                            let input = &self.input;
                            self.layout_editor = Some(crate::touch_editor::Screen::new(
                                input.steering_by_touch(),
                                input.touch_layout,
                                input.touch_mirrored,
                            ));
                            return None;
                        }
                    } else if let Some(what) = reset {
                        if nav.select {
                            self.ask_reset(what);
                            return None;
                        }
                    } else if (nav.left || nav.right || nav.select && setting.slider(&values).is_none())
                        && setting.off(&values).is_none()
                    {
                        // Select steps a choice forward, as a click does.
                        setting.step(&mut values, !nav.left);
                    }
                }
                if nav.button3 {
                    pc_settings::copy(&page, &self.undo, &mut values);
                }
                self.set(values);
                if nav.button4 {
                    self.ask_reset(Some(category));
                } else if nav.back && self.page_alone {
                    return self.leave_settings();
                } else if nav.back {
                    // Saved when the hub is left.
                    self.screen = Screen::PcSettings;
                    self.row = pc_settings::index(category);
                }
                None
            }
            Screen::Told => {
                if nav.select || nav.back {
                    self.close_settings();
                }
                None
            }
            Screen::Reset(what) => {
                if nav.left || nav.right || nav.up || nav.down {
                    self.answer = 1 - self.answer;
                }
                if nav.select && self.answer == 1 {
                    let mut values = self.values();
                    match what {
                        Some(category) => {
                            pc_settings::copy(&pc_settings::entries(category), &Values::defaults(), &mut values)
                        }
                        None => pc_settings::reset_all(&mut values),
                    }
                    self.set(values);
                    log_line!("drive_front_end version=1 event=reset page={what:?}");
                }
                if nav.select || nav.back {
                    self.screen = Screen::Settings(what.unwrap_or(Category::System));
                }
                None
            }
        }
    }

    /// Asks before a reset; the cursor starts on No.
    fn ask_reset(&mut self, what: Option<Category>) {
        self.screen = Screen::Reset(what);
        self.answer = 0;
    }

    /// The player's choice of button pictures.
    pub fn pictures(&self) -> Option<crate::button_art::Family> {
        self.input.pictures
    }

    /// The question for a new key or button.
    fn question(&self, capture: &crate::bindings::Capture) -> Page {
        let (name, at) = crate::bindings::label(capture.action);
        let now = crate::button_art::all_words(&self.bound[capture.class as usize][at], self.family);
        let state = if capture.refused {
            "This key cannot be used: DRIG needs it itself.".into()
        } else {
            format!("Waiting {:.0} s", capture.left.max(0.).ceil())
        };
        Page {
            title: name.into(),
            question: format!("{}. Esc: keep {now}. {state}", capture.class.names().1),
            popup: true,
            ..Page::default()
        }
    }

    /// One frame of the question; true while it is up, and the menu then
    /// takes no input (owner condition of row 406).
    fn listen(&mut self, raw: impl FnOnce() -> crate::bindings::Raw, dt: f32) -> bool {
        use crate::bindings::Heard;
        let Some(mut capture) = self.capture else {
            return false;
        };
        let heard = capture.step(&raw(), dt);
        self.capture = (heard != Heard::Done).then_some(capture);
        if let Heard::Bound(bound) = heard {
            self.input.bindings.set(capture.class, capture.action, Some(bound));
            self.sounds.push(grid_tools::hud_audio::Cue::Select);
        }
        true
    }

    /// What the panel shows.
    pub fn page(&self, labels: &Labels) -> Page {
        match self.screen {
            Screen::PcSettings => pc_settings::hub(self.row, labels),
            Screen::Settings(category) => {
                let mut page = pc_settings::page(category, self.row, &self.values(), self.context(), labels);
                page.beside = self.previews_hud();
                if let Some(capture) = &self.capture {
                    return self.question(capture);
                }
                for (line, entry) in page.lines.iter_mut().zip(pc_settings::entries(category)) {
                    if let Entry::Row(Setting::Bind(class, action)) = entry {
                        let bound = &self.bound[class as usize][crate::bindings::label(action).1];
                        line.value = crate::button_art::all_words(bound, self.family);
                        line.marks.clone_from(bound);
                        if line.selected && !bound.is_empty() {
                            // The pictures in words.
                            page.help = format!("Now: {}. {}", line.value, page.help);
                        }
                    }
                }
                page
            }
            Screen::Reset(what) => pc_settings::reset_question(what, self.answer, labels),
            Screen::Told => pc_settings::told(&self.told, self.context(), labels),
            _ => {
                let view = self.view(labels);
                Page {
                    title: view.title,
                    help: view.subtitle,
                    lines: view
                        .rows
                        .into_iter()
                        .map(|(label, value, enabled, selected)| Line {
                            kind: if value.is_empty() { Kind::Button } else { Kind::Choice },
                            label,
                            value,
                            marks: Vec::new(),
                            applies: Applies::Now,
                            enabled,
                            selected,
                            selectable: true,
                        })
                        .collect(),
                    prompts: view.prompts,
                    wide: self.screen != Screen::RaceOptions,
                    ..default()
                }
            }
        }
    }

    /// Race Options, Driver Assists and the Performance test.
    pub fn view(&self, labels: &Labels) -> View {
        let l = |id: &str| labels.get(id).to_owned();
        match self.screen {
            Screen::RaceOptions => View {
                title: l("event_options_screen_title"),
                subtitle: l(ITEMS[self.item].2),
                rows: ITEMS
                    .iter()
                    .enumerate()
                    .map(|(i, (_, id, _))| (l(id), String::new(), true, i == self.item))
                    .collect(),
                prompts: {
                    let mut prompts = vec![Prompt::new(Key::Select, l("default_buttontext_select"))];
                    if self.return_to_race_day {
                        prompts.push(Prompt::new(Key::Back, l("default_buttontext_back")));
                    }
                    prompts
                },
                ..View::default()
            },
            Screen::DriverAids => self.aids.view(labels),
            Screen::PerfTest => View {
                title: "Performance test".into(),
                subtitle: PERF_ROWS[self.row].2.into(),
                rows: PERF_ROWS
                    .iter()
                    .enumerate()
                    .map(|(i, (row, name, _))| {
                        let p = &self.perf;
                        let off = match row {
                            PerfRow::Shadows => p.shadows,
                            PerfRow::Foliage => p.foliage,
                            PerfRow::Ground => p.ground,
                            PerfRow::Effects => p.effects,
                            PerfRow::Hud => p.hud,
                            PerfRow::Samples => p.samples,
                            PerfRow::Msaa2 => p.msaa2,
                            PerfRow::MsaaOff => p.msaa_off,
                            PerfRow::Indirect => p.no_indirect,
                            PerfRow::Reflections => p.reflections,
                            PerfRow::Lighting => p.lighting,
                            PerfRow::MainThreads => p.main_single,
                            PerfRow::RenderThreads => p.render_single,
                            PerfRow::Empty => p.empty,
                        };
                        let value = if off { "Off" } else { "On" };
                        ((*name).into(), value.into(), true, i == self.row)
                    })
                    .collect(),
                prompts: change_prompts(labels, "Reset".into()),
                ..View::default()
            },
            // Built by pc_settings.rs ([`FrontEnd::page`]).
            Screen::PcSettings | Screen::Settings(_) | Screen::Reset(_) | Screen::Told => View::default(),
        }
    }
}

/// Opens the front end; the caller holds the race from the first frame (the
/// aids apply before the first tick).
pub fn install(app: &mut App, values: Assists, video: Video, return_to_race_day: bool) {
    let mut front = FrontEnd::new(values, video);
    front.return_to_race_day = return_to_race_day;
    app.insert_resource(front)
        .add_systems(
            Update,
            update
                .after(crate::replay::control)
                .before(crate::pause_menu::update)
                .before(crate::drive_actions),
        )
        .add_systems(Update, (mirror_options, present, (apply_video, shape_window).chain()).after(update))
        .add_systems(Update, (apply_perf, crate::picture::apply).after(update));
    crate::menu_panel::install(app, Owner::Front);
    log_line!("drive_front_end version=1 event=open assists={values}");
}

pub fn update(
    mut front: ResMut<FrontEnd>,
    mut driving: ResMut<crate::Driving>,
    mut actions: ResMut<Actions>,
    mut shifts: ResMut<crate::input::ShiftQueue>,
    (time, sink): (Option<Res<Time<Real>>>, Option<Res<crate::hud_sound::HudSink>>),
    mut leave: crate::transition::Leave,
    (mut pointer, devices): (Pointer, crate::bindings::Devices),
) {
    let pointed = pointer.read(Owner::Front);
    if !front.open || leave.overlay().is_some_and(|fade| fade.leaving()) {
        return;
    }
    driving.paused = true;
    *shifts = Default::default();
    let dt = time.map_or(0., |t| t.delta_secs());
    // The layout editor reads the input itself (touch_editor::run).
    if front.layout_editor.is_some() {
        return;
    }
    if front.listen(|| devices.read(), dt) {
        crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
        return;
    }
    let mut repeat = front.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, dt);
    front.repeat = repeat;
    // Escape is both Pause and Menu Back.
    nav.pause = false;
    let command = front.take(&pointed, nav, &mut actions);
    crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
    match command {
        Some(Command::Save(aids)) => save_aids(&front.settings, &aids),
        Some(Command::SaveSettings(changes)) => save_changes(&front.settings, &changes),
        Some(Command::Race(aids)) => {
            match driving.runtime.set_assists(aids) {
                Ok(()) => log_line!("drive_assists {aids}"),
                Err(error) => warn!("driver aids not applied: {error:?}"),
            }
            driving.paused = false;
            log_line!(
                "drive_front_end version=1 event=race tick={} assists={}",
                driving.runtime.ticks,
                driving.runtime.assists
            );
        }
        Some(Command::BackToRaceDay) => {
            log_line!("drive_front_end version=1 event=back_to_race_day");
            leave.event();
        }
        None => {}
    }
}

fn save_aids(path: &std::path::Path, aids: &Assists) {
    match crate::settings::save_driver_aids(path, aids) {
        Ok(()) => log_line!("drive_front_end version=1 event=save assists={aids} path={}", path.display()),
        Err(error) => {
            warn!("driver aids not saved: {error}");
            log_line!("drive_front_end version=1 event=save_failed error={error:?}");
        }
    }
}

fn save_changes(path: &std::path::Path, changes: &Changes) {
    if let Some(video) = &changes.video {
        save_video(path, video);
    }
    if let Some(options) = &changes.options {
        match crate::settings::save_options(path, options, false) {
            Ok(()) => log_line!("drive_front_end version=1 event=save_options path={}", path.display()),
            Err(error) => {
                warn!("options not saved: {error}");
                log_line!("drive_front_end version=1 event=save_options_failed error={error:?}");
            }
        }
    }
    if let Some(aids) = &changes.aids {
        save_aids(path, aids);
    }
    if let Some(input) = &changes.input {
        match crate::settings::save_input(path, input) {
            Ok(()) => log_line!("drive_front_end version=1 event=save_input {input} path={}", path.display()),
            Err(error) => {
                warn!("input settings not saved: {error}");
                log_line!("drive_front_end version=1 event=save_input_failed error={error:?}");
            }
        }
    }
}

/// PC Settings and the pause menu set the same options: while PC Settings is
/// up its values go to the pause menu, whose readers (sound, HUD) apply them
/// at once; otherwise PC Settings takes the pause menu's.
fn mirror_options(mut front: ResMut<FrontEnd>, menu: Option<ResMut<crate::pause_menu::PauseMenu>>) {
    let Some(mut menu) = menu else {
        return;
    };
    if menu.values == front.options {
        return;
    }
    if front.in_settings() {
        menu.values = front.options;
        log_line!("drive_front_end version=1 event=options options={:?}", front.options);
    } else {
        // The Advanced screen set and saved a dead zone.
        let before = front.options.tunes;
        if front.tunes_known && menu.values.tunes != before {
            let mut input = front.input;
            for (tune, (now, old)) in [&mut input.steering, &mut input.accelerate, &mut input.brake]
                .into_iter()
                .zip(menu.values.tunes.into_iter().zip(before))
            {
                if now != old {
                    tune.dead_zone = Some(f32::from(now[0]) / 100.);
                    tune.saturation = Some(f32::from(now[1]) / 100.);
                }
            }
            front.set_input(input);
        }
        front.options = menu.values;
    }
}

fn save_video(path: &std::path::Path, video: &Video) {
    match crate::settings::save_video(path, video) {
        Ok(()) => log_line!(
            "drive_front_end version=1 event=save_video video={video:?} path={}",
            path.display()
        ),
        Err(error) => {
            warn!("video settings not saved: {error}");
            log_line!("drive_front_end version=1 event=save_video_failed error={error:?}");
        }
    }
}

/// The systems of the main menu's Options overlay ([`install_options`]);
/// the menu app orders them after its own input.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct OptionsMenu;

/// The main menu's Options (row 411): the race front end's PC Settings over
/// the desktop main menu, closed until the menu calls
/// [`FrontEnd::open_settings`]. Its values apply live where the menu has the
/// part (frame rate limit, refresh pacing, present mode) and are saved with
/// the other `[video]` keys, so the next race starts with them.
pub fn install_options(app: &mut App, video: Video, aids: Assists) {
    app.insert_resource(FrontEnd::options_menu(video, aids))
        .add_systems(Update, (options_update, mirror_options, present).chain().in_set(OptionsMenu))
        .add_systems(Update, (apply_video, shape_window).chain().after(options_update).in_set(OptionsMenu));
    crate::menu_panel::install(app, Owner::Front);
    log_line!("drive_front_end version=1 event=options_menu");
}

/// Input of the main menu's Options overlay: as [`update`], with no race to
/// hold. The frame the menu opens it is skipped (its Select opened it).
pub(crate) fn options_update(
    mut front: ResMut<FrontEnd>,
    mut actions: ResMut<Actions>,
    time: Option<Res<Time<Real>>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut shown: Local<bool>,
    (mut pointer, devices): (Pointer, crate::bindings::Devices),
) {
    let pointed = pointer.read(Owner::Front);
    if !front.open {
        *shown = false;
        crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
        return;
    }
    if !std::mem::replace(&mut *shown, true) {
        crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
        return;
    }
    let dt = time.map_or(0., |t| t.delta_secs());
    // The layout editor reads the input itself (touch_editor::run).
    if front.layout_editor.is_some() {
        return;
    }
    if front.listen(|| devices.read(), dt) {
        crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
        return;
    }
    let mut repeat = front.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, dt);
    front.repeat = repeat;
    // Escape is both Pause and Menu Back.
    nav.pause = false;
    let command = front.take(&pointed, nav, &mut actions);
    crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
    if let Some(Command::SaveSettings(changes)) = command {
        save_changes(&front.settings, &changes);
    }
}

/// What `apply_perf` has seen of the Performance test screen.
#[derive(Default)]
struct PerfSync {
    /// The screen's switches last seen (all On at the start).
    seen: crate::perf_test::Switches,
    /// A change not yet given to `PerfTest`.
    pending: bool,
}

/// The Performance test screen's switches reach `perf_test` (live; never
/// saved). A change waits until `PerfTest` exists, in whatever order the two
/// appear; a screen left untouched keeps the `GRID_PERF_TEST` switches.
fn apply_perf(
    front: Res<FrontEnd>,
    mut sync: Local<PerfSync>,
    test: Option<ResMut<crate::perf_test::PerfTest>>,
) {
    let now = front.perf;
    if sync.seen != now {
        sync.seen = now;
        sync.pending = true;
        log_line!("drive_front_end version=1 event=perf switches={}", now.label());
    }
    if !sync.pending {
        return;
    }
    if let Some(mut test) = test {
        // A switch ends a `GRID_PERF_TEST=auto` cycle.
        test.auto = false;
        test.switches = now;
        sync.pending = false;
    }
}

/// What [`apply_video`] changes live; any part may be absent (a front end
/// without a race, a phone without a display mode).
#[derive(bevy::ecs::system::SystemParam)]
struct VideoTargets<'w, 's> {
    commands: Commands<'w, 's>,
    fps: Option<ResMut<'w, crate::fps_counter::FpsCounter>>,
    scale: Option<ResMut<'w, crate::render_scale::RenderScale>>,
    windows: Query<'w, 's, &'static mut Window, With<bevy::window::PrimaryWindow>>,
    cameras: Option<ResMut<'w, crate::camera::Cameras>>,
    pace: Option<ResMut<'w, crate::refresh_pace::RefreshPace>>,
    heat: Option<ResMut<'w, crate::thermal::Protection>>,
    #[cfg(target_os = "android")]
    display: Option<ResMut<'w, crate::android_display::Display>>,
}

/// A window mode and size the player chose (row 430). The one-window host
/// takes it at the end of the same frame, for the window is its own
/// (front_end_host.rs); one still here in the next frame belongs to a
/// standalone window, and [`shape_window`] applies it.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WindowWish {
    pub window: (bevy::window::WindowMode, (u32, u32)),
    seen: bool,
}

impl WindowWish {
    pub fn apply(&self, window: &mut Window) {
        let (mode, (width, height)) = self.window;
        window.mode = mode;
        if mode == bevy::window::WindowMode::Windowed {
            window.resolution.set(width as f32, height as f32);
        }
        log_line!("drive_video version=1 event=window mode={mode:?} size={width}x{height}");
    }
}

fn shape_window(
    mut commands: Commands,
    wish: Option<ResMut<WindowWish>>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    let Some(mut wish) = wish else {
        return;
    };
    if !std::mem::replace(&mut wish.seen, true) {
        return;
    }
    for mut window in &mut windows {
        wish.apply(&mut window);
    }
    commands.remove_resource::<WindowWish>();
}

/// Applies the video values that can change live: the FPS counter, the render
/// cap, the window's mode and size, the present mode, the field of view, the frame rate limit and pacing,
/// and (Android) the refresh-rate hint. Frame latency waits for the next
/// start (wgpu reads it only when the swapchain is created).
fn apply_video(mut front: ResMut<FrontEnd>, mut applied: Local<Option<Video>>, targets: VideoTargets) {
    let VideoTargets {
        mut commands,
        fps,
        scale,
        mut windows,
        cameras,
        pace,
        heat,
        #[cfg(target_os = "android")]
        display,
    } = targets;
    if let Some(scale) = &scale {
        let rows = scale.rows();
        if front.rows != rows {
            front.rows = rows;
        }
    }
    let video = front.video;
    let Some(before) = applied.replace(video) else {
        return;
    };
    if before == video {
        return;
    }
    if let Some(mut fps) = fps {
        fps.shown = video.fps;
    }
    if let Some(mut scale) = scale {
        scale.set_height(video.height());
        scale.set_upscaler(video.upscaler);
        #[cfg(target_os = "macos")]
        if before.metalfx != video.metalfx {
            // Not otherwise: a Mac without Temporal has gone over to Spatial.
            scale.set_metalfx(video.metalfx);
        }
    }
    if let Some(mut cameras) = cameras
        && cameras.fov != video.fov
    {
        cameras.fov = video.fov;
    }
    if let Some(mut pace) = pace {
        pace.set_limit(video.fps_limit);
        pace.set_mode(video.refresh_pacing);
    }
    if let Some(mut heat) = heat {
        heat.switch(video.heat);
    }
    for mut window in &mut windows {
        if window.present_mode != video.present_mode {
            window.present_mode = video.present_mode;
        }
    }
    if (before.window, before.window_size) != (video.window, video.window_size)
        && cfg!(not(target_os = "android"))
    {
        commands.insert_resource(WindowWish {
            window: crate::settings::window_shape(
                video.window,
                video.window_size,
                crate::settings::WINDOW_SIZE,
            ),
            seen: false,
        });
    }
    #[cfg(target_os = "android")]
    if let Some(mut display) = display {
        display.set_refresh(video.refresh_hz);
    }
    log_line!("drive_video version=1 event=apply video={video:?}");
}

fn present(
    front: Res<FrontEnd>,
    labels: Option<Res<Labels>>,
    actions: Option<Res<Actions>>,
    mut painter: Painter,
) {
    let fallback = Labels::default();
    let page = front.open.then(|| front.page(labels.as_deref().unwrap_or(&fallback)));
    painter.show(Owner::Front, page, actions.map(|a| a.menu_device()).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> Video {
        Video::from_settings(&crate::settings::Settings::default())
    }

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    #[test]
    fn race_day_options_back_leaves_the_unstarted_race() {
        let mut front = FrontEnd::new(Assists::default(), video());
        let back = press(|n| n.back = true);
        assert_eq!(front.step(back), None);
        let back_shown = |front: &FrontEnd| front.page(&Labels::default()).prompts.iter().any(|p| p.key == Key::Back);
        assert!(!back_shown(&front));

        front.return_to_race_day = true;
        assert!(back_shown(&front));
        assert_eq!(front.step(back), Some(Command::BackToRaceDay));
        assert!(front.open, "driving stays paused during the leave transition");
    }

    /// The widget sounds (AUDIO_RESEARCH.md "Menu sounds"): moves, activate,
    /// a toggle, back, and Go to race with the whoosh out.
    #[test]
    fn steps_queue_the_menu_widget_sounds() {
        use grid_tools::hud_audio::Cue;
        let mut front = FrontEnd::new(Assists::default(), video());
        front.step(Nav::default());
        // Back does nothing on Race options and plays nothing.
        front.step(press(|n| n.back = true));
        assert!(front.sounds.is_empty());
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::DriverAids);
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.back = true));
        assert_eq!(front.screen, Screen::RaceOptions);
        let go = ITEMS.iter().position(|i| matches!(i.0, Item::Race)).unwrap();
        while front.item != go {
            front.step(press(|n| n.down = true));
        }
        front.sounds.clear();
        assert!(matches!(front.step(press(|n| n.select = true)), Some(Command::Race(_))));
        assert_eq!(front.sounds, [Cue::Select, Cue::ScreenWhooshOut]);
    }

    #[test]
    fn race_options_open_on_go_to_race_and_lead_to_driver_aids() {
        let mut front = FrontEnd::new(Assists::default(), video());
        let labels = Labels::default();
        let view = front.view(&labels);
        assert_eq!(view.title, "event_options_screen_title");
        assert_eq!(
            view.rows
                .iter()
                .map(|r| (r.0.as_str(), r.3))
                .collect::<Vec<_>>(),
            [
                ("Performance test", false),
                ("event_options_driver_aids_button_title", false),
                (pc_settings::TITLE, false),
                ("event_options_exit_to_race_button_title", true)
            ]
        );
        // Back does nothing here; Down wraps to Performance test, then Driver Assists.
        assert_eq!(front.step(press(|n| n.back = true)), None);
        assert!(front.open);
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        assert_eq!(front.step(press(|n| n.select = true)), None);
        assert_eq!(front.screen, Screen::DriverAids);
        let view = front.view(&labels);
        assert_eq!(view.title, "driver_aids_screen_title");
        assert_eq!(view.subtitle, "help_info_driver_aids_traction_toggle");
        assert_eq!(
            view.rows
                .iter()
                .map(|r| (r.0.as_str(), r.1.as_str()))
                .collect::<Vec<_>>(),
            [
                ("driver_aids_traction_control_toggle_title", "on_off_on"),
                (
                    "driver_aids_transmission_control_toggle_title",
                    "transmission_automatic"
                ),
                ("driver_aids_braking_assist_toggle_title", "on_off_on"),
                ("driver_aids_steering_assist_toggle_title", "on_off_on"),
            ]
        );
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
    fn the_front_end_holds_the_race_saves_and_applies_the_aids() {
        use crate::pause_menu::race_tests::{
            big_stack, digest, drive_to, keys, race_app_with, tap, ticks,
        };
        use grid_tools::route::DONINGTON;
        big_stack(|| {
            let chosen = Assists {
                traction_control: Level::new(25).unwrap(),
                braking_assist: Level::new(50).unwrap(),
                transmission: Transmission::Manual,
                ..Assists::default()
            };
            // Reference: the same aids set before the first tick.
            let mut reference = race_app_with(DONINGTON, &["lac"], 2, false);
            reference
                .world_mut()
                .resource_mut::<crate::Driving>()
                .runtime
                .set_assists(chosen)
                .unwrap();
            drive_to(&mut reference, 500);
            let expected = digest(&reference);

            let dir = std::env::temp_dir().join(format!("grid-front-end-{}", std::process::id()));
            let file = dir.join("settings.ini");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&file, "[osd]\nminimap = off\n").unwrap();
            let mut app = race_app_with(DONINGTON, &["lac"], 2, false);
            app.world_mut().resource_mut::<crate::Driving>().paused = true;
            let mut front = FrontEnd::new(Assists::default(), video());
            front.settings = file.clone();
            app.insert_resource(front).add_systems(
                Update,
                update
                    .after(crate::input::sample)
                    .before(crate::pause_menu::update)
                    .before(crate::drive_actions),
            );
            let open = |app: &App| app.world().resource::<FrontEnd>().open;
            // Held: no tick; Pause (Escape) does nothing. (R is not tapped:
            // the harness has no input plugin to clear `just_pressed`.)
            for key in [KeyCode::KeyW, KeyCode::Escape] {
                tap(&mut app, key);
            }
            assert_eq!(ticks(&app), 0);
            assert!(open(&app));
            assert!(!app.world().resource::<crate::pause_menu::PauseMenu>().open);
            // Driver Assists (two up, past PC Settings); Traction 25 %, Gearbox
            // Manual, Braking 50 %.
            tap(&mut app, KeyCode::ArrowUp);
            tap(&mut app, KeyCode::ArrowUp);
            tap(&mut app, KeyCode::Enter);
            for key in [
                KeyCode::ArrowRight,
                KeyCode::ArrowRight,
                KeyCode::ArrowDown,
                KeyCode::ArrowRight,
                KeyCode::ArrowDown,
                KeyCode::ArrowLeft,
            ] {
                tap(&mut app, key);
            }
            assert_eq!(app.world().resource::<FrontEnd>().aids.values, chosen);
            // Back saves to the settings file, keeping its other sections.
            tap(&mut app, KeyCode::Escape);
            let saved = grid_formats::game_fs::read_to_string(&file).unwrap();
            assert_eq!(
                saved,
                "[osd]\nminimap = off\n[assists]\ntcs=25% stability=on braking=50% gearbox=manual\n"
            );
            assert_eq!(ticks(&app), 0);
            // Go To Race (two down, past PC Settings): the aids are on the car
            // before the first tick.
            tap(&mut app, KeyCode::ArrowDown);
            tap(&mut app, KeyCode::ArrowDown);
            // The race frame ticks too: with drive_to's keys held.
            keys(&mut app).press(KeyCode::KeyW);
            keys(&mut app).press(KeyCode::KeyD);
            keys(&mut app).press(KeyCode::Enter);
            app.update();
            keys(&mut app).release(KeyCode::Enter);
            assert!(!open(&app));
            assert_eq!(
                app.world().resource::<crate::Driving>().runtime.assists,
                chosen
            );
            drive_to(&mut app, 500);
            assert_eq!(digest(&app), expected);
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn performance_test_screen_toggles_live_and_resets() {
        let mut front = FrontEnd::new(Assists::default(), video());
        // Race -> Down wraps to Performance test.
        front.step(press(|n| n.down = true));
        assert_eq!(front.step(press(|n| n.select = true)), None);
        assert_eq!(front.screen, Screen::PerfTest);
        let view = front.view(&Labels::default());
        assert_eq!(view.title, "Performance test");
        assert_eq!(view.rows.len(), 14);
        // No Auto cycle row (F559): every switch is On.
        assert_eq!(view.rows[0].0, "Shadows");
        assert!(view.rows.iter().all(|r| r.1 == "On"));
        // Shadows (row 0) off, then HUD (row 4) off; nothing is saved.
        front.step(press(|n| n.right = true));
        for _ in 0..4 {
            front.step(press(|n| n.down = true));
        }
        front.step(press(|n| n.left = true));
        assert_eq!(front.perf.label(), "off:shadows+hud");
        // Up wraps from the first row to Whole scene.
        for _ in 0..4 {
            front.step(press(|n| n.up = true));
        }
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.right = true));
        assert!(front.perf.empty);
        // Above it, the two executor rows (F915).
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.left = true));
        assert!(front.perf.main_single && front.perf.render_single);
        assert_eq!(
            front.perf.label(),
            "off:shadows+hud+empty_scene,mobile:main_single+render_single"
        );
        // Above them, the GPU rows: Lighting, Car reflections, GPU-built
        // draws, Anti-aliasing, Anti-aliasing 4x.
        let mut gpu = Vec::new();
        for _ in 0..5 {
            front.step(press(|n| n.up = true));
            front.step(press(|n| n.right = true));
            gpu.push(front.perf);
        }
        assert!(gpu[0].lighting && gpu[1].reflections && gpu[2].no_indirect);
        assert!(gpu[3].msaa_off && gpu[4].msaa2);
        assert_eq!(
            front.perf.label(),
            "off:shadows+hud+empty_scene+reflections+lighting,mobile:msaa_off+msaa2+no_indirect+main_single+render_single"
        );
        // Ctrl/X resets everything; Back returns without a command.
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.perf, crate::perf_test::Switches::default());
        assert_eq!(front.step(press(|n| n.back = true)), None);
        assert_eq!(front.screen, Screen::RaceOptions);
    }

    /// Switches set before `PerfTest` exists apply once it does; later ones
    /// apply at once; an untouched screen keeps the `GRID_PERF_TEST` state.
    #[test]
    fn performance_switches_reach_perf_test_in_any_order() {
        use crate::perf_test::PerfTest;
        let mut app = App::new();
        app.insert_resource(FrontEnd::new(Assists::default(), video()))
            .add_systems(Update, apply_perf);
        app.update();
        app.world_mut().resource_mut::<FrontEnd>().perf.main_single = true;
        app.update();
        app.world_mut().resource_mut::<FrontEnd>().perf.render_single = true;
        app.update();
        let mut env = PerfTest::default();
        env.auto = true;
        app.insert_resource(env);
        app.update();
        let test = app.world().resource::<PerfTest>();
        assert!(test.switches.main_single && test.switches.render_single);
        assert!(!test.auto);
        // Live change while it exists.
        app.world_mut().resource_mut::<FrontEnd>().perf.render_single = false;
        app.update();
        let test = app.world().resource::<PerfTest>();
        assert!(test.switches.main_single && !test.switches.render_single);

        // Untouched screen: the `GRID_PERF_TEST` switches stay.
        let mut app = App::new();
        let mut env = PerfTest::default();
        env.switches.shadows = true;
        app.insert_resource(env)
            .insert_resource(FrontEnd::new(Assists::default(), video()))
            .add_systems(Update, apply_perf);
        app.update();
        app.update();
        assert!(app.world().resource::<PerfTest>().switches.shadows);
    }

    #[test]
    fn video_rows_step_their_values() {
        let mut v = video();
        let text = |v: &Video, row| v.value(row, Rows::default());
        let fps = v.fps;
        v.change(VideoRow::Fps, true);
        assert_eq!(v.fps, !fps);
        // Dynamic resolution shows the rows drawn now.
        let rows = |dynamic| Rows { window: Some(1080), dynamic };
        v.dynamic = false;
        v.change(VideoRow::Dynamic, true);
        assert_eq!((v.dynamic, text(&v, VideoRow::Dynamic).as_str()), (true, "On"));
        assert_eq!(v.value(VideoRow::Dynamic, rows(Some(624))), "On (624 rows)");
        v.change(VideoRow::Dynamic, true);
        assert_eq!((v.dynamic, v.value(VideoRow::Dynamic, rows(None)).as_str()), (false, "Off"));
        // Render resolution is a slider of shares from 50 % to every row.
        v.render_height = RenderHeight::Native;
        v.change(VideoRow::RenderHeight, true);
        assert_eq!((v.render_height, v.slider(VideoRow::RenderHeight)), (RenderHeight::Native, Some(1.)));
        v.change(VideoRow::RenderHeight, false);
        assert_eq!((v.render_height, text(&v, VideoRow::RenderHeight).as_str()), (RenderHeight::Share(95), "95%"));
        assert_eq!(v.value(VideoRow::RenderHeight, rows(None)), "95% (1026 rows)");
        v.slide(VideoRow::RenderHeight, 0.);
        v.change(VideoRow::RenderHeight, false);
        assert_eq!(v.value(VideoRow::RenderHeight, rows(None)), "50% (540 rows)");
        // A row count from the file stays until the line is changed.
        v.render_height = RenderHeight::Rows(900);
        assert_eq!(v.value(VideoRow::RenderHeight, rows(None)), "900 rows");
        v.change(VideoRow::RenderHeight, false);
        assert!(matches!(v.render_height, RenderHeight::Share(_)));
        if cfg!(target_os = "macos") {
            let key = |v: &Video| v.keys().into_iter().find(|k| k.0 == "metalfx").unwrap().1;
            assert_eq!((text(&v, VideoRow::Upscaler).as_str(), key(&v)), ("Auto", None));
            for (shown, saved) in [("MetalFX Temporal", "temporal"), ("MetalFX Spatial", "spatial"), ("Standard", "off")] {
                v.change(VideoRow::Upscaler, true);
                assert_eq!((text(&v, VideoRow::Upscaler).as_str(), key(&v).as_deref()), (shown, Some(saved)));
            }
            v.change(VideoRow::Upscaler, true);
            assert_eq!(v.metalfx, None);
        } else {
            // GSR 2 is off until chosen, and the file holds it only then (Q67).
            let key = |v: &Video| v.keys().into_iter().find(|k| k.0 == "upscaler").unwrap().1;
            assert_eq!((text(&v, VideoRow::Upscaler).as_str(), key(&v)), ("Standard", None));
            v.change(VideoRow::Upscaler, true);
            assert_eq!((text(&v, VideoRow::Upscaler).as_str(), key(&v).as_deref()), ("GSR 2", Some("gsr2")));
            v.change(VideoRow::Upscaler, true);
            assert_eq!(v.upscaler, PhoneUpscaler::Bilinear);
        }
        // Present mode, refresh rate (left wraps to 120), latency.
        v.change(VideoRow::PresentMode, true);
        assert_eq!(v.present_mode, PresentMode::AutoVsync);
        v.refresh_hz = None;
        v.change(VideoRow::Refresh, false);
        assert_eq!((v.refresh_hz, text(&v, VideoRow::Refresh).as_str()), (Some(120.), "120 Hz"));
        v.change(VideoRow::Latency, true);
        assert_eq!(v.frame_latency, Some(1));
        // Frame rate limit (docs/VRR.md): Off -> Below refresh -> 30 FPS;
        // left from Off wraps to 240.
        assert_eq!(v.fps_limit, Limit::Off);
        v.change(VideoRow::FpsLimit, true);
        assert_eq!((v.fps_limit, text(&v, VideoRow::FpsLimit).as_str()), (Limit::BelowRefresh, "Below refresh"));
        v.change(VideoRow::FpsLimit, true);
        assert_eq!(text(&v, VideoRow::FpsLimit), "30 FPS");
        for _ in 0..3 {
            v.change(VideoRow::FpsLimit, false);
        }
        assert_eq!(v.fps_limit, Limit::Hz(240));
        // Refresh pacing: Auto -> On -> Off.
        v.change(VideoRow::Pacing, true);
        assert_eq!(v.refresh_pacing, Mode::On);
        v.change(VideoRow::Pacing, true);
        assert_eq!(text(&v, VideoRow::Pacing), "Off");
        // The FOV rows (row 103): cockpit +10 -> +15, bonnet Original -> -5,
        // chase from the file's +7 to the step above and below.
        assert_eq!(text(&v, VideoRow::CockpitFov), "+10°");
        v.change(VideoRow::CockpitFov, true);
        v.change(VideoRow::BonnetFov, false);
        v.fov.chase = 7;
        v.change(VideoRow::ChaseFov, true);
        assert_eq!(v.fov, crate::camera::Fov { cockpit: 15, bonnet: -5, chase: 10 });
        assert_eq!(text(&v, VideoRow::BonnetFov), "-5°");
        v.fov.chase = 7;
        v.change(VideoRow::ChaseFov, false);
        assert_eq!(v.fov.chase, 5);
        // The file may go past the slider: it stays until it is stepped back.
        v.fov.chase = 38;
        v.change(VideoRow::ChaseFov, true);
        assert_eq!((v.fov.chase, v.slider(VideoRow::ChaseFov)), (38, Some(1.)));
        v.change(VideoRow::ChaseFov, false);
        assert_eq!(v.fov.chase, 30);
    }

    /// The frame rate limit and refresh pacing save, read back and reach the
    /// pacer live (docs/VRR.md).
    /// 40 FPS only where a phone's screen shows it evenly, else 45 or nothing.
    #[test]
    fn a_phone_offers_only_even_limits_below_60() {
        let low = |modes: Option<&[f32]>| {
            let low = |limit: &Limit| matches!(limit, Limit::Hz(n) if *n < 60);
            fps_limits(modes).into_iter().filter(low).map(|limit| limit.key()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(low(None), "30 40");
        assert_eq!(low(Some(&[])), "30 40");
        assert_eq!(low(Some(&[60., 120.])), "30 40");
        assert_eq!(low(Some(&[60., 90.])), "30 45");
        assert_eq!(low(Some(&[60.])), "30");
    }

    #[test]
    fn heat_protection_is_saved_only_when_on() {
        let mut v = video();
        let key = |v: &Video| v.keys().into_iter().find(|(key, _)| *key == "heat_protection").unwrap().1;
        assert!(!v.heat && key(&v).is_none());
        v.change(VideoRow::Heat, true);
        assert_eq!((v.value(VideoRow::Heat, Rows::default()).as_str(), key(&v).as_deref()), ("On", Some("on")));
        let mut s = crate::settings::Settings::new();
        s.apply("[video]\nheat_protection = on\n", std::path::Path::new(".")).unwrap();
        assert!(Video::from_settings(&s).heat);
    }

    #[test]
    fn fps_limit_and_pacing_save_and_apply() {
        let dir = std::env::temp_dir().join(format!("drig-fps-limit-{}", std::process::id()));
        let path = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        for (limit, pacing) in [
            (Limit::BelowRefresh, Mode::Off),
            (Limit::Hz(97), Mode::On),
            (Limit::Off, Mode::Auto),
        ] {
            let video = Video { fps_limit: limit, refresh_pacing: pacing, ..video() };
            crate::settings::save_video(&path, &video).unwrap();
            let mut s = crate::settings::Settings::new();
            s.apply(&std::fs::read_to_string(&path).unwrap(), &dir).unwrap();
            assert_eq!((s.video_fps_limit(), s.video_refresh_pacing()), (limit, pacing));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("fps_limit") && !text.contains("refresh_pacing"), "defaults leave no key: {text}");
        let _ = std::fs::remove_dir_all(&dir);

        let mut app = App::new();
        app.insert_resource(FrontEnd::new(Assists::default(), video()))
            .insert_resource(crate::refresh_pace::RefreshPace::new(Mode::Off, None, Limit::Off))
            .add_systems(Update, apply_video);
        app.update();
        app.world_mut().resource_mut::<FrontEnd>().video.fps_limit = Limit::Hz(97);
        app.world_mut().resource_mut::<FrontEnd>().video.refresh_pacing = Mode::On;
        app.update();
        let pace = app.world().resource::<crate::refresh_pace::RefreshPace>();
        assert_eq!(pace.target_hz(), Some(97.));
        assert!(pace.enabled());
    }

    /// Row 396: the Anti-aliasing row offers DLAA and DLSS only where the
    /// build and runtime have them, and saves `[video] anti_aliasing`.
    #[test]
    fn anti_aliasing_row_offers_native_modes_only_when_available_and_saves() {
        let mut v = video();
        assert_eq!(v.anti_aliasing, None);
        assert_eq!(v.value(VideoRow::AntiAliasing, Rows::default()), "Auto");
        v.change(VideoRow::AntiAliasing, true);
        assert_eq!(v.anti_aliasing, Some(1));
        assert_eq!(v.value(VideoRow::AntiAliasing, Rows::default()), "SMAA");
        if crate::graphics::native_aa_available() {
            for code in 3..=7 {
                v.change(VideoRow::AntiAliasing, true);
                assert_eq!(v.anti_aliasing, Some(code));
            }
        }
        v.change(VideoRow::AntiAliasing, true);
        assert_eq!(v.anti_aliasing, None);

        let dir = std::env::temp_dir().join(format!("drig-aa-{}", std::process::id()));
        let path = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        for code in [4, 3, 1] {
            let chosen = Video { anti_aliasing: Some(code), ..video() };
            crate::settings::save_video(&path, &chosen).unwrap();
            let mut s = crate::settings::Settings::new();
            s.apply(&std::fs::read_to_string(&path).unwrap(), &dir).unwrap();
            assert_eq!(Video::from_settings(&s), chosen);
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("anti_aliasing") && text.contains("smaa"), "{text}");
        crate::settings::save_video(&path, &video()).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("anti_aliasing"));
        let _ = std::fs::remove_dir_all(&dir);

        let mut dlss = Video { anti_aliasing: Some(4), ..video() };
        assert_eq!(dlss.value(VideoRow::AntiAliasing, Rows::default()), "DLSS Quality");
        dlss.graphics.set("multisampling", "off").unwrap();
        assert_eq!(dlss.value(VideoRow::AntiAliasing, Rows::default()), "Off (Multisampling)");
    }

    /// Row 399: Display mode and Window size step, save the `[video]`
    /// `window` and `resolution` keys that the next start and race read
    /// (settings.rs `window_shape`), and a default leaves no key.
    #[test]
    fn display_mode_and_window_size_rows_save_and_shape_the_window() {
        use crate::settings::WindowMode;
        let mut v = video();
        if cfg!(target_os = "android") {
            v.change(VideoRow::DisplayMode, true);
            assert_eq!((v.window, v.value(VideoRow::DisplayMode, Rows::default()).as_str()), (None, "Phone screen"));
            return;
        }
        assert_eq!(v.value(VideoRow::DisplayMode, Rows::default()), "Windowed");
        assert_eq!(v.value(VideoRow::WindowSize, Rows::default()), "Default (1280x800)");
        v.change(VideoRow::DisplayMode, true);
        assert_eq!(v.window, Some(WindowMode::Fullscreen));
        assert_eq!(v.value(VideoRow::DisplayMode, Rows::default()), "Full screen");
        v.change(VideoRow::WindowSize, false);
        assert_eq!(v.window_size, Some((3840, 2160)), "down wraps to the largest");
        v.change(VideoRow::WindowSize, true);
        v.change(VideoRow::WindowSize, true);
        assert_eq!(v.window_size, Some((1280, 720)));

        let dir = std::env::temp_dir().join(format!("drig-window-{}", std::process::id()));
        let path = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        crate::settings::save_video(&path, &v).unwrap();
        let mut s = crate::settings::Settings::new();
        s.apply(&std::fs::read_to_string(&path).unwrap(), &dir).unwrap();
        assert_eq!(Video::from_settings(&s), v);
        let (mode, size) = s.window_shape(crate::settings::WINDOW_SIZE);
        assert!(matches!(mode, bevy::window::WindowMode::BorderlessFullscreen(_)));
        assert_eq!(size, (1280, 720));
        crate::settings::save_video(&path, &video()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("window =") || l.starts_with("resolution =")), "defaults leave no key: {text}");
        let _ = std::fs::remove_dir_all(&dir);
        // An explicit `windowed` reads as the default.
        let mut s = crate::settings::Settings::new();
        s.apply("[video]\nwindow = windowed\n", std::path::Path::new(".")).unwrap();
        assert_eq!(Video::from_settings(&s).window, None);
    }

    /// Moves the cursor of a settings page to `setting`.
    fn go(front: &mut FrontEnd, setting: Setting) {
        let Screen::Settings(category) = front.screen else {
            panic!("no page: {:?}", front.screen)
        };
        let at = pc_settings::entries(category).iter().position(|e| *e == Entry::Row(setting)).unwrap();
        for _ in 0..60 {
            if front.row == at {
                return;
            }
            front.step(press(|n| n.down = true));
        }
        panic!("{setting:?} not reached");
    }

    /// Only on the HUD's own rows does the race show its HUD beside the page.
    #[test]
    fn the_hud_shows_beside_its_own_rows_only() {
        use crate::pause_menu::{Field, HUD};
        let mut front = FrontEnd::new(Assists::default(), Video::from_settings(&crate::settings::Settings::default()));
        front.open_settings();
        assert!(!front.previews_hud());
        open(&mut front, Category::System);
        for (_, field) in HUD {
            go(&mut front, Setting::Option(field));
            assert!(front.previews_hud());
            assert!(!crate::race_hud::osd_hidden(None, None, None, None, Some(&front)));
        }
        go(&mut front, Setting::Option(Field::Dials));
        assert!(!front.previews_hud());
        assert!(crate::race_hud::osd_hidden(None, None, None, None, Some(&front)));
        go(&mut front, Setting::Option(Field::HudScale));
        front.open = false;
        assert!(!front.previews_hud());
    }

    fn open(front: &mut FrontEnd, category: Category) {
        assert_eq!(front.screen, Screen::PcSettings);
        while front.row != pc_settings::index(category) {
            front.step(press(|n| n.down = true));
        }
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::Settings(category));
    }

    /// The rows Light shafts and Mist reach a running race of the Enhanced
    /// look at once, and nothing in the Base look.
    #[test]
    fn light_shafts_change_in_the_running_race() {
        use crate::{graphics::Preset, light_shafts::Rays, picture::{Live, Row, Shafts}};
        let before = Rays { rays: Shafts::Quarter, mist: Shafts::Original };
        let after = Rays { rays: Shafts::Half, mist: Shafts::Quarter };
        for (preset, expected) in [(Preset::Enhanced, after), (Preset::Baseline, before)] {
            let mut app = App::new();
            app.insert_resource(FrontEnd::options_menu(video(), Assists::default()))
                .insert_resource(Live { flags: Default::default(), tone_flag: false, saturation_flag: false })
                .insert_resource(crate::graphics::Settings { preset, ..Default::default() })
                .insert_resource(before)
                .add_systems(Update, crate::picture::apply);
            app.update();
            for row in [Row::LightShafts, Row::Mist] {
                app.world_mut().resource_mut::<FrontEnd>().video.picture.change(row, true);
            }
            app.update();
            assert_eq!(app.world().resource::<Rays>(), &expected, "{preset:?}");
            let front = app.world().resource::<FrontEnd>();
            assert_eq!(front.picture_running.live(Row::LightShafts), preset == Preset::Enhanced);
        }
    }

    /// Rows 400-402: a change of the picture on the Graphics page, Undo, and
    /// saving with keys that read back.
    #[test]
    fn picture_rows_change_undo_and_save() {
        use crate::picture::Row as P;
        let mut front = FrontEnd::options_menu(video(), Assists::default());
        front.open_settings();
        open(&mut front, Category::Graphics);
        go(&mut front, Setting::Picture(P::Bloom));
        front.step(press(|n| n.right = true));
        assert!(!front.video.picture.bloom);
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.video.picture, crate::picture::Picture::default(), "Undo");
        // A greyed row does not change; the grade off frees it.
        go(&mut front, Setting::Picture(P::Saturation));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.picture.saturation, None);
        go(&mut front, Setting::Picture(P::TrackGrade));
        front.step(press(|n| n.left = true));
        assert_eq!(front.video.picture.track_grade, Some(false));
        go(&mut front, Setting::Picture(P::Saturation));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.picture.saturation, Some(0.6));
        front.step(press(|n| n.back = true));
        assert_eq!((front.screen, front.row), (Screen::PcSettings, 1));
        let changed = front.video;
        assert_eq!(front.step(press(|n| n.back = true)), saved(Changes { video: Some(changed), ..default() }));

        let dir = std::env::temp_dir().join(format!("drig-picture-{}", std::process::id()));
        let path = dir.join("settings.ini");
        let _ = std::fs::remove_dir_all(&dir);
        crate::settings::save_video(&path, &changed).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.lines().any(|l| l == "track_grade = off"), "{text}");
        let mut s = crate::settings::Settings::new();
        s.apply(&text, &dir).unwrap();
        assert_eq!(Video::from_settings(&s), changed);
        crate::settings::save_video(&path, &video()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("track_grade =") || l.starts_with("look =")), "defaults leave no key: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn saved(changes: Changes) -> Option<Command> {
        Some(Command::SaveSettings(Box::new(changes)))
    }

    /// Row 423: from the main menu and over the pause menu, every built
    /// category opens, moves over its rows and goes back to its hub row; the
    /// hub's Back saves only what changed, and closes.
    #[test]
    fn pc_settings_opens_every_page_and_saves_what_changed() {
        use crate::pc_settings::CATEGORIES;
        let labels = Labels::default();
        for over_pause in [false, true] {
            let mut front = if over_pause {
                let mut front = FrontEnd::new(Assists::default(), video());
                front.open = false;
                front
            } else {
                FrontEnd::options_menu(video(), Assists::default())
            };
            assert!(!front.open);
            front.open_settings();
            assert_eq!((front.open, front.screen, front.row), (true, Screen::PcSettings, 0));
            assert_eq!(front.page(&labels).title, pc_settings::TITLE);
            for (i, (category, name, _)) in CATEGORIES.into_iter().enumerate() {
                front.row = i;
                front.step(press(|n| n.select = true));
                assert_eq!(front.page(&labels).title, name);
                let page = pc_settings::entries(category);
                let start = front.row;
                for _ in 0..page.len() {
                    let shown = front.page(&labels);
                    assert!(shown.lines[front.row].selected && shown.lines[front.row].selectable);
                    assert!(!shown.lines[front.row].label.is_empty());
                    front.step(press(|n| n.down = true));
                    if front.row == start {
                        break;
                    }
                }
                assert_eq!(front.row, start, "{category:?} wraps");
                front.step(press(|n| n.back = true));
                assert_eq!((front.screen, front.row), (Screen::PcSettings, i));
            }
            assert_eq!(front.step(press(|n| n.back = true)), None, "nothing changed");
            assert!(!front.open, "the hub's Back closes it");

            front.open_settings();
            open(&mut front, Category::Audio);
            front.step(press(|n| n.left = true));
            assert_eq!(front.options.effects, 90);
            front.step(press(|n| n.back = true));
            open(&mut front, Category::Controls);
            go(&mut front, Setting::Aid(Aid::Gearbox));
            front.step(press(|n| n.select = true));
            front.step(press(|n| n.back = true));
            let expected = Changes {
                options: Some(Options { effects: 90, ..default() }),
                aids: Some(Assists { transmission: Transmission::Manual, ..default() }),
                ..default()
            };
            assert_eq!(front.step(press(|n| n.back = true)), saved(expected));
            // The race keeps its gearbox; the main menu has no race.
            assert_eq!((front.open, front.screen == Screen::Told), (over_pause, over_pause));
            if over_pause {
                front.step(press(|n| n.back = true));
                assert!(!front.open);
            }
            assert!(front.sounds.contains(&grid_tools::hud_audio::Cue::ScreenWhooshOut));
        }
    }

    /// Leaving PC Settings in a race names the changed rows that wait, once;
    /// a row put back to what the race runs with, and one that applies at
    /// once, are not named.
    #[test]
    fn leaving_the_settings_in_a_race_says_what_waits() {
        use crate::pause_menu::Field;
        let labels = Labels::default();
        let mut front = FrontEnd::new(Assists::default(), video());
        front.open_settings();
        let mut visit = |category: Category, rows: &[(Setting, bool)]| {
            if !front.open {
                front.open_settings();
            }
            open(&mut front, category);
            for (row, up) in rows {
                go(&mut front, *row);
                front.step(press(|n| (n.right, n.left) = (*up, !*up)));
            }
            front.step(press(|n| n.back = true));
            front.step(press(|n| n.back = true));
            let text = (front.screen == Screen::Told).then(|| front.page(&labels).question);
            if text.is_some() {
                front.step(press(|n| n.select = true));
            }
            assert!(!front.open, "one answer closes it");
            text.unwrap_or_default()
        };
        let speakers = Setting::Option(Field::Speakers);
        let volume = Setting::Option(Field::Music);
        assert_eq!(visit(Category::Audio, &[(volume, false)]), "", "at once");
        let text = visit(Category::Audio, &[(speakers, true)]);
        assert!(text.starts_with("Applies from the next race: ") && text.ends_with('.') && !text.contains(','), "{text}");
        assert_eq!(visit(Category::Audio, &[(volume, false)]), "", "said once");
        assert_eq!(visit(Category::Audio, &[(speakers, false)]), "", "as the race plays");
        let text = visit(Category::Display, &[(Setting::Video(VideoRow::Latency), true)]);
        assert!(text.starts_with("Applies when the game is started again: "), "{text}");
        // Before the race, over Race Options, the race is loaded already.
        let mut front = FrontEnd::new(Assists::default(), video());
        front.enter_settings();
        open(&mut front, Category::Graphics);
        go(&mut front, Setting::Picture(crate::picture::Row::TrackGrade));
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.back = true));
        assert!(front.step(press(|n| n.back = true)).is_some());
        assert_eq!(front.screen, Screen::Told);
        front.step(press(|n| n.select = true));
        assert_eq!((front.open, front.screen), (true, Screen::RaceOptions));
    }

    /// Row 430: the window's mode and size change at once: in a standalone
    /// window by the front end, in the host's window by the host.
    #[test]
    fn the_window_rows_change_the_window() {
        use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
        let mut app = App::new();
        app.insert_resource(Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off));
        install_options(&mut app, video(), Assists::default());
        let window = app.world_mut().spawn((Window::default(), PrimaryWindow)).id();
        let shape = |app: &App| {
            let w = app.world().get::<Window>(window).unwrap();
            (w.mode, w.resolution.size())
        };
        app.update();
        let start = shape(&app);
        app.update();
        assert_eq!(shape(&app), start, "nothing chosen, nothing changed");
        app.world_mut().resource_mut::<FrontEnd>().video.window_size = Some((1600, 900));
        app.update();
        assert!(app.world().contains_resource::<WindowWish>(), "offered to a host first");
        app.update();
        assert_eq!(shape(&app), (WindowMode::Windowed, Vec2::new(1600., 900.)));
        assert!(!app.world().contains_resource::<WindowWish>());
        app.world_mut().resource_mut::<FrontEnd>().video.window = Some(crate::settings::WindowMode::Fullscreen);
        app.update();
        app.update();
        assert_eq!(shape(&app).0, WindowMode::BorderlessFullscreen(MonitorSelection::Current));
    }

    /// Row 406: choosing an action asks for a key; the key goes to the
    /// action and nowhere else, reset gives the old ones back.
    #[test]
    fn a_new_key_is_bound_without_moving_the_menu() {
        use crate::bindings::Class;
        let mut app = App::new();
        app.insert_resource(Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::input::ShiftQueue>()
            .add_systems(PreUpdate, crate::input::sample);
        install_options(&mut app, video(), Assists::default());
        let keyboard = crate::input::Settings { device: crate::input::Device::Keyboard, ..default() };
        crate::input_options::install(&mut app, std::path::Path::new("missing"), &keyboard, false);
        app.world_mut().resource_mut::<FrontEnd>().open_settings();
        let hold = |app: &mut App, key: KeyCode, down: bool| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            if down { keys.press(key) } else { keys.release(key) }
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
            app.update();
        };
        app.update();
        let mut front = app.world_mut().resource_mut::<FrontEnd>();
        open(&mut front, Category::Keys);
        go(&mut front, Setting::Bind(Class::Key, crate::input::Action::Handbrake));
        let row = front.row;
        let value = |app: &App| {
            let front = app.world().resource::<FrontEnd>();
            (front.row, front.page(&Labels::default()).lines[front.row.min(front.page(&Labels::default()).lines.len().max(1) - 1)].value.clone())
        };
        assert_eq!(value(&app), (row, "Space".into()));
        hold(&mut app, KeyCode::Enter, true);
        assert!(app.world().resource::<FrontEnd>().page(&Labels::default()).lines.is_empty(), "the question");
        hold(&mut app, KeyCode::Enter, false);
        // Down is also the menu's Down.
        hold(&mut app, KeyCode::ArrowDown, true);
        hold(&mut app, KeyCode::ArrowDown, false);
        app.update();
        assert_eq!(value(&app), (row, "Down".into()));
        assert!(app.world().resource::<FrontEnd>().open);
        let actions = app.world().resource::<Actions>();
        let brake = crate::bindings::shown(actions.map(), Class::Key, crate::input::Action::Brake);
        assert_eq!(crate::button_art::all_words(&brake, Default::default()), "S");
        // Back for the menu cancels the question only.
        hold(&mut app, KeyCode::Enter, true);
        hold(&mut app, KeyCode::Enter, false);
        hold(&mut app, KeyCode::Escape, true);
        hold(&mut app, KeyCode::Escape, false);
        app.update();
        assert_eq!(app.world().resource::<FrontEnd>().screen, Screen::Settings(Category::Keys));
        assert_eq!(value(&app), (row, "Down".into()));
        let mut front = app.world_mut().resource_mut::<FrontEnd>();
        front.step(press(|n| n.button4 = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.select = true));
        front.row = row;
        app.update();
        app.update();
        assert_eq!(value(&app), (row, "Space".into()));
    }

    /// Undo takes back its own page only, to what it was when it opened.
    #[test]
    fn undo_takes_back_the_open_page_only() {
        let mut front = FrontEnd::options_menu(video(), Assists::default());
        front.open_settings();
        open(&mut front, Category::Performance);
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.back = true));
        let fps = front.video.fps;
        assert_ne!(fps, video().fps);
        open(&mut front, Category::Display);
        go(&mut front, Setting::Video(VideoRow::Dynamic));
        front.step(press(|n| n.right = true));
        assert_ne!(front.video.dynamic, video().dynamic);
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.video, Video { fps, ..video() });
    }

    /// Row 429: the page's reset and the reset of everything ask first, No
    /// and Back change nothing, Yes sets the defaults, and both are saved.
    #[test]
    fn reset_to_default_asks_first() {
        use grid_tools::hud_audio::Cue;
        let labels = Labels::default();
        let changed = Video { fps: !video().fps, frame_latency: Some(3), ..video() };
        let mut front = FrontEnd::options_menu(changed, Assists::default());
        front.options.mph = true;
        front.open_settings();
        open(&mut front, Category::Display);
        for leave in [press(|n| n.back = true), press(|n| n.select = true)] {
            front.step(press(|n| n.button4 = true));
            assert_eq!(front.screen, Screen::Reset(Some(Category::Display)));
            assert!(front.page(&labels).lines[0].selected, "No is the first answer");
            front.step(leave);
            assert_eq!((front.screen, front.video), (Screen::Settings(Category::Display), changed));
        }
        go(&mut front, Setting::ResetPage);
        front.step(press(|n| n.select = true));
        front.step(press(|n| n.down = true));
        front.sounds.clear();
        front.step(press(|n| n.select = true));
        assert_eq!(front.sounds, [Cue::Select, Cue::OverlayOff]);
        assert_eq!(front.screen, Screen::Settings(Category::Display));
        assert_eq!(front.video, Video { fps: changed.fps, ..video() }, "only this page");
        front.step(press(|n| n.back = true));
        open(&mut front, Category::System);
        go(&mut front, Setting::ResetAll);
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::Reset(None));
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.select = true));
        assert_eq!(front.values(), Values::defaults());
        front.step(press(|n| n.back = true));
        let expected = Changes { video: Some(video()), options: Some(default()), ..default() };
        assert_eq!(front.step(press(|n| n.back = true)), saved(expected));
    }

    /// Rows 425 and 427: the pointer chooses rows and answers, and a held
    /// slider moves the value on its steps.
    #[test]
    fn the_pointer_chooses_rows_and_moves_sliders() {
        let mut front = FrontEnd::options_menu(video(), Assists::default());
        front.open_settings();
        front.point(3);
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::Settings(Category::Audio));
        front.point(2);
        front.slide(0.42);
        assert_eq!(front.options.speech, 40);
        front.sounds.clear();
        front.slide(0.41);
        front.point(2);
        assert!(front.sounds.is_empty(), "the same step and row again");
        front.step(press(|n| n.button4 = true));
        front.point(1);
        front.step(press(|n| n.select = true));
        assert_eq!(front.options, Options::default());
    }

    /// Over the main menu and in a race, the settings pages and the pause
    /// menu share one set of options, and the video values apply live.
    #[test]
    fn settings_reach_the_pause_menu_and_apply_live() {
        use crate::pause_menu::{PauseMenu, Variant};
        let mut app = App::new();
        app.insert_resource(Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off))
            .insert_resource(crate::refresh_pace::RefreshPace::new(Mode::Off, None, Limit::Off))
            .insert_resource(PauseMenu::new(
                Variant::FreeRace,
                false,
                true,
                Options { music: 30, ..default() },
            ));
        install_options(&mut app, video(), Assists::default());
        app.update();
        assert!(!app.world().resource::<FrontEnd>().open);
        assert_eq!(app.world().resource::<FrontEnd>().options.music, 30, "taken from the pause menu");
        app.world_mut().resource_mut::<FrontEnd>().open_settings();
        app.update();
        app.update();
        assert!(app.world().resource::<FrontEnd>().open, "no input keeps it open");
        let mut front = app.world_mut().resource_mut::<FrontEnd>();
        front.video.fps_limit = Limit::Hz(97);
        front.options.music = 50;
        app.update();
        assert_eq!(app.world().resource::<crate::refresh_pace::RefreshPace>().target_hz(), Some(97.));
        assert_eq!(app.world().resource::<PauseMenu>().values.music, 50);
    }

    /// The main menu, its Options list and PC Settings over that: only the
    /// upper one's text is drawn, in the frame it opens as in all others, and
    /// Back brings the lower one.
    #[test]
    fn only_the_upper_menu_draws_text() {
        use crate::pause_menu::PauseMenu;
        use crate::text_layers::{TextLayer, tests::one_text_layer};
        let mut app = App::new();
        app.insert_resource(Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off))
            .insert_resource(Labels::default());
        install_options(&mut app, video(), Assists::default());
        crate::pause_menu::install_menu_options(&mut app, PauseMenu::menu_options(false, Options::default()));
        app.world_mut().spawn(crate::ViewerCamera);
        app.world_mut().spawn((Node::default(), TextLayer::Menu, Text::new("GRID WORLD")));
        app.update();
        app.update();
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Menu));
        app.world_mut().resource_mut::<FrontEnd>().ask_options_list();
        app.update();
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Pause));
        app.world_mut().resource_mut::<FrontEnd>().open_settings();
        app.update();
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Settings));
        app.world_mut().resource_mut::<FrontEnd>().open = false;
        app.update();
        app.update();
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Pause));
        app.world_mut().resource_mut::<PauseMenu>().open = false;
        app.update();
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Menu));
    }

    /// The garage's Options open a page without the hub: Back saves its
    /// change and closes it, and the hub is the hub again afterwards.
    #[test]
    fn a_page_alone_closes_with_its_change_saved() {
        let mut front = FrontEnd::options_menu(video(), Assists::default());
        let at = Setting::Input(crate::input_options::Row::Feedback);
        front.open_page(Category::Controls, Some(at));
        assert_eq!(pc_settings::entries(Category::Controls)[front.row], Entry::Row(at));
        // Its reset question comes back to the page.
        front.step(press(|n| n.button4 = true));
        front.step(press(|n| n.back = true));
        assert_eq!((front.open, front.screen), (true, Screen::Settings(Category::Controls)));
        assert_eq!(front.step(press(|n| n.back = true)), None, "nothing changed");
        assert!(!front.open);
        front.open_aids();
        assert_eq!((front.open, front.screen), (true, Screen::DriverAids));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        let manual = Assists { transmission: Transmission::Manual, ..Assists::default() };
        assert_eq!(front.step(press(|n| n.back = true)), saved(Changes { aids: Some(manual), ..default() }));
        assert!(!front.open);
        front.open_settings();
        open(&mut front, Category::Audio);
        front.step(press(|n| n.back = true));
        assert_eq!((front.open, front.screen), (true, Screen::PcSettings));
    }

    /// Row 92: Overall Detail steps the presets, and one option below it
    /// makes the choice Custom.
    #[test]
    fn graphics_detail_and_advanced_settings() {
        use crate::graphics_options::{Choice, Opt};
        let mut front = FrontEnd::options_menu(video(), Assists::default());
        let start = front.video;
        front.open_settings();
        open(&mut front, Category::Graphics);
        go(&mut front, Setting::Video(VideoRow::Detail));
        let row = |front: &FrontEnd| {
            let line = front.page(&Labels::default()).lines[front.row].clone();
            (line.label, line.value)
        };
        // The port's default matches no preset: Custom.
        assert_eq!(row(&front), ("pc_gfx_title_overall".into(), "graphics_option_custom".into()));
        // From Custom the first step picks the shipped default, medium.
        front.step(press(|n| n.right = true));
        assert_eq!(row(&front).1, "setting_quantifier_medium");
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.graphics.shown_detail(), Some(3));
        go(&mut front, Setting::Detail(Opt::Crowd));
        front.step(press(|n| n.left = true));
        assert_eq!(row(&front).1, "on_off_off");
        assert_eq!(front.video.graphics.shown_detail(), None);
        front.step(press(|n| n.back = true));
        let mut chosen = Choice::default();
        chosen.pick_detail(3);
        chosen.step(Opt::Crowd, false);
        let changed = Changes { video: Some(Video { graphics: chosen, ..start }), ..default() };
        assert_eq!(front.step(press(|n| n.back = true)), saved(changed));
    }

    #[test]
    fn driver_aids_cycle_undo_save_and_race() {
        let mut front = FrontEnd::new(Assists::default(), video());
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.select = true));
        // Traction: Right wraps from On to Off, then 25 %.
        front.step(press(|n| n.right = true));
        assert_eq!(front.aids.values.traction_control, Level::OFF);
        front.step(press(|n| n.right = true));
        assert_eq!(front.aids.values.traction_control.percent(), 25);
        assert_eq!(front.view(&Labels::default()).rows[0].1, "25%");
        // Gearbox, Braking (Left: On -> 50 %), Stability.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        let chosen = Assists {
            traction_control: Level::new(25).unwrap(),
            transmission: Transmission::Manual,
            braking_assist: Level::new(50).unwrap(),
            stability_control: false,
            ..Assists::default()
        };
        assert_eq!(front.aids.values, chosen);
        // Undo restores the values on entry; change again and leave: saved.
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.aids.values, Assists::default());
        assert_eq!(
            front.step(press(|n| n.back = true)),
            None,
            "nothing changed"
        );
        front.step(press(|n| n.select = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        let manual = Assists {
            transmission: Transmission::Manual,
            ..Assists::default()
        };
        assert_eq!(
            front.step(press(|n| n.back = true)),
            Some(Command::Save(manual))
        );
        assert_eq!(front.screen, Screen::RaceOptions);
        // Down past PC Settings to Go To Race.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        assert_eq!(
            front.step(press(|n| n.select = true)),
            Some(Command::Race(manual))
        );
        assert!(!front.open);
        assert_eq!(front.step(press(|n| n.select = true)), None);
    }
}
