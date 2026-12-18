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
use crate::pause_menu::{Labels, Nav, Repeat, View};
use crate::refresh_pace::{Limit, Mode};
use crate::render_scale::RenderHeight;
use bevy::prelude::*;
use bevy::window::PresentMode;
use grid_tools::source_vehicle::assists::{Assists, Level, Transmission};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    RaceOptions,
    DriverAids,
    Video,
    PerfTest,
    /// The original's PC "Advanced Settings" graphics screen (row 92).
    AdvancedGraphics,
    /// The look, colour grade and post-process options (picture.rs, rows
    /// 400-402).
    Picture,
    /// The PC Settings hub (pc_settings.rs, row 423).
    PcSettings,
    /// PC Settings > Display.
    Display,
}

/// Race Options items [D `event_options` itemflow, the ported subset].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    PerfTest,
    DriverAids,
    Video,
    Race,
}
/// Video is AUTHORED (F390); its strings are not in the game's language file,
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
        Item::Video,
        "Video",
        "Frame-rate counter, render resolution, vsync and refresh rate (this port's options).",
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
const AIDS: [(Aid, &str, &str); 4] = [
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
            let v = &mut self.values;
            match AIDS[self.row].0 {
                Aid::Traction => v.traction_control = v.traction_control.step(nav.right),
                Aid::Brake => v.braking_assist = v.braking_assist.step(nav.right),
                Aid::Steering => v.stability_control = !v.stability_control,
                Aid::Gearbox => {
                    v.transmission = match v.transmission {
                        Transmission::Automatic => Transmission::Manual,
                        Transmission::Manual => Transmission::Automatic,
                    };
                }
            }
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

    pub(crate) fn focused(&self) -> usize {
        self.row
    }

    pub(crate) fn changed(&self) -> bool {
        self.values != self.undo
    }

    pub(crate) fn view(&self, labels: &Labels) -> View {
        let l = |id: &str| labels.get(id).to_owned();
        let level = |v: Level| match v.percent() {
            100 => l("on_off_on"),
            0 => l("on_off_off"),
            p => format!("{p}%"),
        };
        let v = &self.values;
        View {
            title: l("driver_aids_screen_title"),
            subtitle: match AIDS[self.row].2 {
                "" => String::new(),
                id => l(id),
            },
            rows: AIDS
                .iter()
                .enumerate()
                .map(|(i, (aid, id, _))| {
                    let value = match aid {
                        Aid::Traction => level(v.traction_control),
                        Aid::Brake => level(v.braking_assist),
                        Aid::Steering => l(if v.stability_control { "on_off_on" } else { "on_off_off" }),
                        Aid::Gearbox => l(match v.transmission {
                            Transmission::Automatic => "transmission_automatic",
                            Transmission::Manual => "transmission_manual",
                        }),
                    };
                    (l(id), value, true, i == self.row)
                })
                .collect(),
            help: format!(
                "Left/Right: change    Esc/B: {}    Ctrl/X: {}",
                l("default_buttontext_back"),
                l("default_buttontext_undo")
            ),
        }
    }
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

/// Video screen (AUTHORED, F390: GRID's PC version has its own graphics
/// options, not ported; this screen sets the port's `[osd] fps` and `[video]`
/// keys so they can be changed on a phone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoRow {
    Fps,
    /// `[video] window` and `resolution`: the desktop window (row 399).
    DisplayMode,
    WindowSize,
    RenderHeight,
    PresentMode,
    Refresh,
    Latency,
    /// `[video] fps_limit` (docs/VRR.md).
    FpsLimit,
    /// `[video] refresh_pacing`.
    Pacing,
    /// `[video] anti_aliasing`: SMAA, DLAA and DLSS (row 396).
    AntiAliasing,
    /// Opens the Picture screen (picture.rs).
    Picture,
    CockpitFov,
    BonnetFov,
    ChaseFov,
    /// The original's `graphicsDetail` preset (row 92).
    Detail,
    /// Opens the Advanced Settings screen (row 92).
    Advanced,
}
const VIDEO_ROWS: [(VideoRow, &str, &str); 16] = [
    (
        VideoRow::Fps,
        "FPS counter",
        "Shows frames per second, the average and the slowest frame of the last second at the top of the screen, and writes them to the log once a second.",
    ),
    (
        VideoRow::DisplayMode,
        "Display mode",
        "Windowed, or Full screen: borderless over the whole display the game starts on. No effect on phones. Applies at the next race and the next start.",
    ),
    (
        VideoRow::WindowSize,
        "Window size",
        "The window's size when windowed (full screen always takes the display's). Default: 1280x800. No effect on phones. Applies at the next race and the next start.",
    ),
    (
        VideoRow::RenderHeight,
        "Render height",
        "How many pixel rows the 3D picture is drawn with before it is stretched to the screen. Fewer rows: faster, softer. Native: the full screen. Auto: fewer rows only while frames run late (phone 480-720, desktop down to half the screen). Applies at once.",
    ),
    (
        VideoRow::PresentMode,
        "Present mode",
        "Fifo: classic vsync, no tearing; a late frame waits for the next refresh (60 can drop to 30). Auto vsync: a late frame is shown at once, with possible tearing. Auto no vsync: no waiting at all. Applies at once.",
    ),
    (
        VideoRow::Refresh,
        "Refresh rate",
        "Asks Android for this screen refresh rate (a hint the phone may ignore). System: let the phone decide. No effect on the desktop. Applies at once.",
    ),
    (
        VideoRow::Latency,
        "Frame latency",
        "Frames prepared ahead of the screen. 1: less input lag; 3: smoother when frames are uneven. Default is 2. Applies at the next start.",
    ),
    (
        VideoRow::FpsLimit,
        "Frame rate limit",
        "Holds the frame rate at or below this number. Below refresh: a few frames under the screen's rate, for G-Sync and FreeSync screens, so frames never wait for vsync. Off: no limit. Applies at once.",
    ),
    (
        VideoRow::Pacing,
        "Refresh pacing",
        "On: when frames cannot keep up with the screen, holds them to an even share of its rate (165 Hz: 82.5, 55) instead of an uneven mix. Off: frames are shown as they come, best with G-Sync or FreeSync. Auto: on for phones and Macs, off on Windows and Linux. Applies at once.",
    ),
    (
        VideoRow::AntiAliasing,
        "Anti-aliasing",
        "How edges are smoothed. Auto uses DLAA on supported RTX cards and SMAA otherwise. Choose SMAA to keep it on any GPU. DLSS renders fewer pixels and rebuilds the full picture. Multisampling must be enabled in Advanced Settings. Applies at the next race.",
    ),
    (
        VideoRow::Picture,
        "Picture",
        "The graphics look (Enhanced or Base), the track colour grade, its tint, bloom and vignette, tone mapping and saturation. Applies at the next race.",
    ),
    (
        VideoRow::CockpitFov,
        "Cockpit view FOV",
        "Degrees added to the car's original field of view in the cockpit view and its look-back (up and down; the sides follow the screen shape). Default +10: wider than the original. Applies at once.",
    ),
    (
        VideoRow::BonnetFov,
        "Bonnet and bumper FOV",
        "Degrees added to the car's original field of view in the bonnet and bumper views. Default: Original. Applies at once.",
    ),
    (
        VideoRow::ChaseFov,
        "Chase view FOV",
        "Degrees added to the car's original field of view in the chase views. Default: Original. Applies at once.",
    ),
    (
        VideoRow::Detail,
        "pc_gfx_title_overall",
        "The original's graphics detail preset: it sets every Advanced Settings option. Custom: the options match no preset (this port's default). Applies at the next race.",
    ),
    (
        VideoRow::Advanced,
        "pc_gfx_goto_adv_screen",
        "The original's advanced graphics options, each set on its own. Applies at the next race.",
    ),
];

/// A Video screen row's (row, label, help line).
fn video_row(row: VideoRow) -> &'static (VideoRow, &'static str, &'static str) {
    VIDEO_ROWS.iter().find(|r| r.0 == row).expect("every Video row is listed")
}

/// The Advanced Settings screen's help line (AUTHORED: the port's own).
const ADVANCED_HELP: &str = "Applies at the next race. Options the original has but this port does not draw differently yet are not listed (docs/GRAPHICS_OPTIONS.md).";

/// The FOV offsets the Video screen steps through (the settings file takes
/// any whole degree in `camera::Fov::RANGE`).
const FOV_STEPS: [i32; 9] = [-10, -5, 0, 5, 10, 15, 20, 25, 30];

const RENDER_HEIGHTS: [RenderHeight; 5] = [
    RenderHeight::Auto,
    RenderHeight::Rows(720),
    RenderHeight::Rows(900),
    RenderHeight::Rows(1080),
    RenderHeight::Native,
];
const PRESENT_MODES: [PresentMode; 3] = [
    PresentMode::Fifo,
    PresentMode::AutoVsync,
    PresentMode::AutoNoVsync,
];
const REFRESH: [Option<f32>; 4] = [None, Some(60.), Some(90.), Some(120.)];
const LATENCY: [Option<u32>; 4] = [None, Some(1), Some(2), Some(3)];
const FPS_LIMITS: [Limit; 12] = [
    Limit::Off,
    Limit::BelowRefresh,
    Limit::Hz(30),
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
    pub render_height: RenderHeight,
    pub present_mode: PresentMode,
    pub refresh_hz: Option<f32>,
    pub frame_latency: Option<u32>,
    /// `[video] fps_limit` and `refresh_pacing` (refresh_pace.rs).
    pub fps_limit: Limit,
    pub refresh_pacing: Mode,
    /// `[video] anti_aliasing`, None follows the GPU at race startup.
    pub anti_aliasing: Option<u8>,
    /// `[video] window` and `resolution` (row 399); `None` is the default.
    pub window: Option<crate::settings::WindowMode>,
    pub window_size: Option<(u32, u32)>,
    /// `[camera]` FOV offsets (owner deviation, row 103).
    pub fov: crate::camera::Fov,
    /// `[graphics]` preset and advanced options (row 92).
    pub graphics: crate::graphics_options::Choice,
    /// The Picture screen's `[video]` keys (rows 400-402).
    pub picture: crate::picture::Picture,
}

impl Video {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            fps: s.osd_fps.unwrap_or(cfg!(target_os = "android")),
            render_height: s.video_render_height(),
            present_mode: s.present_mode.unwrap_or_default(),
            refresh_hz: s.video_refresh_hz(),
            frame_latency: s.frame_latency.map(|n| n.get()),
            fps_limit: s.video_fps_limit(),
            refresh_pacing: s.video_refresh_pacing(),
            anti_aliasing: s.anti_aliasing,
            // An explicit `windowed` is the default.
            window: s.window.filter(|mode| *mode == crate::settings::WindowMode::Fullscreen),
            window_size: s.window_resolution,
            fov: s.fov(),
            graphics: s.graphics_options,
            picture: crate::picture::Picture::from_settings(s),
        }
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
            (
                "render_height",
                Some(match self.render_height {
                    RenderHeight::Native => "native".into(),
                    RenderHeight::Rows(r) => r.to_string(),
                    RenderHeight::Auto => "auto".into(),
                }),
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
            (
                "anti_aliasing",
                self.anti_aliasing.map(|code| crate::graphics::aa_name(code).into()),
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
        keys.extend(self.picture.keys());
        keys
    }

    /// PC Settings > Display's Undo: its rows only, back to `from`.
    fn undo_display(&mut self, from: &Video) {
        self.window = from.window;
        self.window_size = from.window_size;
        self.render_height = from.render_height;
        self.present_mode = from.present_mode;
        self.refresh_hz = from.refresh_hz;
        self.frame_latency = from.frame_latency;
    }

    fn change(&mut self, row: VideoRow, up: bool) {
        match row {
            VideoRow::Fps => self.fps = !self.fps,
            VideoRow::RenderHeight => {
                self.render_height = cycle(&RENDER_HEIGHTS, self.render_height, up)
            }
            VideoRow::PresentMode => {
                self.present_mode = cycle(&PRESENT_MODES, self.present_mode, up)
            }
            VideoRow::Refresh => self.refresh_hz = cycle(&REFRESH, self.refresh_hz, up),
            VideoRow::Latency => self.frame_latency = cycle(&LATENCY, self.frame_latency, up),
            VideoRow::FpsLimit => self.fps_limit = cycle(&FPS_LIMITS, self.fps_limit, up),
            VideoRow::DisplayMode | VideoRow::WindowSize if cfg!(target_os = "android") => {}
            VideoRow::DisplayMode => self.window = cycle(&DISPLAY_MODES, self.window, up),
            VideoRow::WindowSize => self.window_size = cycle(&WINDOW_SIZES, self.window_size, up),
            VideoRow::Pacing => self.refresh_pacing = cycle(&PACING, self.refresh_pacing, up),
            VideoRow::AntiAliasing => {
                self.anti_aliasing = cycle(&aa_choices(), self.anti_aliasing, up)
            }
            VideoRow::CockpitFov => self.fov.cockpit = cycle(&FOV_STEPS, self.fov.cockpit, up),
            VideoRow::BonnetFov => self.fov.bonnet = cycle(&FOV_STEPS, self.fov.bonnet, up),
            VideoRow::ChaseFov => self.fov.chase = cycle(&FOV_STEPS, self.fov.chase, up),
            VideoRow::Detail => self.graphics.step_detail(up),
            VideoRow::Advanced | VideoRow::Picture => {}
        }
    }

    /// `auto_rows`: the dynamic height rendered now, shown beside Auto.
    fn value(&self, row: VideoRow, auto_rows: Option<u32>) -> String {
        match row {
            VideoRow::Fps => if self.fps { "On" } else { "Off" }.into(),
            VideoRow::RenderHeight => match (self.render_height, auto_rows) {
                (RenderHeight::Native, _) => "Native".into(),
                (RenderHeight::Rows(r), _) => r.to_string(),
                (RenderHeight::Auto, Some(r)) => format!("Auto ({r})"),
                (RenderHeight::Auto, None) => "Auto".into(),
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
            VideoRow::DisplayMode | VideoRow::WindowSize if cfg!(target_os = "android") => "Phone screen".into(),
            VideoRow::DisplayMode => match self.window {
                None | Some(crate::settings::WindowMode::Windowed) => "Windowed".into(),
                Some(crate::settings::WindowMode::Fullscreen) => "Full screen".into(),
            },
            VideoRow::WindowSize => {
                let (w, h) = self.window_size.unwrap_or(crate::settings::WINDOW_SIZE);
                let size = format!("{w}x{h}");
                match (self.window, self.window_size) {
                    (Some(crate::settings::WindowMode::Fullscreen), _) => format!("{size} (full screen: the display's)"),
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
                .map_or(crate::graphics_options::CUSTOM_LABEL, |d| crate::graphics_options::DETAILS[d].1)
                .into(),
            VideoRow::Advanced | VideoRow::Picture => String::new(),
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
    /// The Video screen was left with a changed choice.
    SaveVideo(Video),
}

#[derive(Resource)]
pub struct FrontEnd {
    pub open: bool,
    pub screen: Screen,
    return_to_race_day: bool,
    /// The Video screen alone over the desktop main menu (`options_menu`,
    /// row 411): Back closes it instead of going to Race Options.
    standalone: bool,
    /// The main menu's Options list is asked for or up (row 411).
    pub(crate) options_list: bool,
    item: usize,
    row: usize,
    aids: DriverAids,
    /// The last saved (or loaded) choice.
    saved: Assists,
    repeat: Repeat,
    /// Video screen values (applied live by `apply_video`), on entry, saved.
    pub video: Video,
    video_undo: Video,
    video_saved: Video,
    /// Performance test switches (live, never saved).
    pub perf: crate::perf_test::Switches,
    /// Rows the `Auto` render height renders now (`apply_video`).
    pub auto_rows: Option<u32>,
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
            // `active_default="race"`.
            item: ITEMS.len() - 1,
            video,
            video_undo: video,
            video_saved: video,
            perf: Default::default(),
            auto_rows: None,
            row: 0,
            aids: DriverAids::new(values),
            saved: values,
            repeat: Repeat::default(),
            settings: crate::settings::data_dir().join("settings.ini"),
            sounds: Vec::new(),
        }
    }

    /// The main menu's Options (row 411): the Video screen alone, closed
    /// until [`FrontEnd::open_video`]; Back saves a change and closes it.
    pub fn options_menu(video: Video) -> Self {
        let mut front = Self::new(Assists::default(), video);
        front.open = false;
        front.standalone = true;
        front.screen = Screen::Video;
        front
    }

    /// Opens the Video screen of an [`FrontEnd::options_menu`] at its first row.
    pub fn open_video(&mut self) {
        self.open = true;
        self.screen = Screen::Video;
        self.row = 0;
        self.video_undo = self.video;
        self.sounds.push(grid_tools::hud_audio::Cue::ScreenWhooshIn);
    }

    /// The main menu's Options: asks for the Options list
    /// ([`crate::pause_menu::install_menu_options`]); the menu takes no
    /// input until it closes ([`FrontEnd::busy`]).
    pub fn ask_options_list(&mut self) {
        self.options_list = true;
    }

    /// The Video screen or the main menu's Options list is up.
    pub fn busy(&self) -> bool {
        self.open || self.options_list
    }

    /// The pause menu's Options > Video (row 411): the Video screen alone
    /// over the paused race; Back saves a change and closes it, and the
    /// pause menu shows again. The race front end is not reopened after the
    /// start, so it stays standalone for the rest of the race.
    pub fn open_video_over_pause(&mut self) {
        self.standalone = true;
        self.open_video();
    }

    /// Opens the PC Settings hub (row 423) of an [`FrontEnd::options_menu`]
    /// at its first category; Back saves a change and closes it.
    pub fn open_pc_settings(&mut self) {
        self.open_video();
        self.screen = Screen::PcSettings;
    }

    /// The pause menu's Options > PC Settings, as
    /// [`FrontEnd::open_video_over_pause`].
    pub fn open_pc_settings_over_pause(&mut self) {
        self.standalone = true;
        self.open_pc_settings();
    }

    /// Back on the Video screen or the PC Settings hub: closes it when it
    /// stands alone, else returns to Race Options; saves a change.
    fn leave_video(&mut self) -> Option<Command> {
        if self.standalone {
            self.open = false;
        } else {
            self.screen = Screen::RaceOptions;
        }
        if self.video != self.video_saved {
            self.video_saved = self.video;
            return Some(Command::SaveVideo(self.video));
        }
        None
    }

    /// One frame of menu input; queues its widget sounds in `sounds`.
    pub fn step(&mut self, nav: Nav) -> Option<Command> {
        let before = (self.open, self.screen);
        let cursor_before = (self.item, self.row, self.aids.row);
        let values = (self.aids.values, self.video, self.perf);
        let command = self.navigate(nav);
        if before.0 {
            let left = before.1 != self.screen
                || !self.open
                || matches!(&command, Some(Command::BackToRaceDay));
            let cursor = cursor_before != (self.item, self.row, self.aids.row);
            let value = values != (self.aids.values, self.video, self.perf);
            let side = self.screen != Screen::RaceOptions;
            self.sounds.extend(crate::hud_sound::menu_cue(&nav, left, cursor, value, side));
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
                        Item::Video => {
                            self.screen = Screen::Video;
                            self.row = 0;
                            self.video_undo = self.video;
                        }
                        Item::PerfTest => {
                            self.screen = Screen::PerfTest;
                            self.row = 0;
                        }
                        Item::Race => {
                            self.open = false;
                            return Some(Command::Race(self.aids.values));
                        }
                    }
                }
                None
            }
            Screen::DriverAids => {
                if self.aids.step(nav) {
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
            Screen::AdvancedGraphics => {
                use crate::graphics_options::SPECS;
                let n = SPECS.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                if nav.left || nav.right {
                    self.video.graphics.step(SPECS[self.row].opt, nav.right);
                }
                if nav.button3 {
                    self.video.graphics = self.video_undo.graphics;
                }
                if nav.back {
                    // Back to the Video screen's Advanced Settings row; the
                    // choice is saved when the Video screen is left.
                    self.screen = Screen::Video;
                    self.row = VIDEO_ROWS.iter().position(|r| r.0 == VideoRow::Advanced).unwrap_or(0);
                }
                None
            }
            Screen::Picture => {
                use crate::picture::ROWS;
                let n = ROWS.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                if nav.left || nav.right {
                    self.video.picture.change(ROWS[self.row].0, nav.right);
                }
                if nav.button3 {
                    self.video.picture = self.video_undo.picture;
                }
                if nav.back {
                    // Saved with the Video screen, as Advanced Settings.
                    self.screen = Screen::Video;
                    self.row = VIDEO_ROWS.iter().position(|r| r.0 == VideoRow::Picture).unwrap_or(0);
                }
                None
            }
            Screen::Video => {
                let n = VIDEO_ROWS.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                if nav.left || nav.right {
                    self.video.change(VIDEO_ROWS[self.row].0, nav.right);
                }
                if nav.select && VIDEO_ROWS[self.row].0 == VideoRow::Advanced {
                    self.screen = Screen::AdvancedGraphics;
                    self.row = 0;
                    return None;
                }
                if nav.select && VIDEO_ROWS[self.row].0 == VideoRow::Picture {
                    self.screen = Screen::Picture;
                    self.row = 0;
                    return None;
                }
                if nav.button3 {
                    self.video = self.video_undo;
                }
                if nav.back {
                    return self.leave_video();
                }
                None
            }
            Screen::PcSettings => {
                use crate::pc_settings::{CATEGORIES, built};
                let n = CATEGORIES.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                // A greyed category takes no Select.
                if nav.select && built(CATEGORIES[self.row].0) {
                    self.screen = Screen::Display;
                    self.row = 0;
                    return None;
                }
                if nav.back {
                    return self.leave_video();
                }
                None
            }
            Screen::Display => {
                use crate::pc_settings::{Category, DISPLAY_ROWS, applies, index};
                let n = DISPLAY_ROWS.len();
                if nav.up {
                    self.row = (self.row + n - 1) % n;
                }
                if nav.down {
                    self.row = (self.row + 1) % n;
                }
                let row = DISPLAY_ROWS[self.row];
                if (nav.left || nav.right) && applies(row) {
                    self.video.change(row, nav.right);
                }
                if nav.button3 {
                    let undo = self.video_undo;
                    self.video.undo_display(&undo);
                }
                if nav.back {
                    // Saved when the hub is left, as Advanced Settings.
                    self.screen = Screen::PcSettings;
                    self.row = index(Category::Display);
                }
                None
            }
        }
    }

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
                help: if self.return_to_race_day {
                    format!(
                        "Enter/A: {}    Esc/B: {}",
                        l("default_buttontext_select"),
                        l("default_buttontext_back")
                    )
                } else {
                    format!("Enter/A: {}", l("default_buttontext_select"))
                },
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
                help: format!(
                    "Left/Right: change    Esc/B: {}    Ctrl/X: reset",
                    l("default_buttontext_back")
                ),
            },
            Screen::AdvancedGraphics => {
                use crate::graphics_options::SPECS;
                View {
                    title: l("pc_gfx_screen_adv_title"),
                    subtitle: ADVANCED_HELP.into(),
                    rows: SPECS
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let level = self.video.graphics.level(s.opt) as usize;
                            (l(s.title), l(s.levels[level].1), true, i == self.row)
                        })
                        .collect(),
                    help: format!(
                        "Left/Right: change    Esc/B: {}    Ctrl/X: {}",
                        l("default_buttontext_back"),
                        l("default_buttontext_undo")
                    ),
                }
            }
            Screen::Picture => {
                use crate::picture::ROWS;
                View {
                    title: "Picture".into(),
                    subtitle: ROWS[self.row].2.into(),
                    rows: ROWS
                        .iter()
                        .enumerate()
                        .map(|(i, (row, name, _))| {
                            ((*name).into(), self.video.picture.value(*row), true, i == self.row)
                        })
                        .collect(),
                    help: format!(
                        "Left/Right: change    Esc/B: {}    Ctrl/X: {}",
                        l("default_buttontext_back"),
                        l("default_buttontext_undo")
                    ),
                }
            }
            Screen::Video => View {
                title: "Video".into(),
                subtitle: VIDEO_ROWS[self.row].2.into(),
                rows: VIDEO_ROWS
                    .iter()
                    .enumerate()
                    .map(|(i, (row, name, _))| {
                        let value = self.video.value(*row, self.auto_rows);
                        let value = if *row == VideoRow::Detail { l(&value) } else { value };
                        (l(name), value, true, i == self.row)
                    })
                    .collect(),
                help: format!(
                    "Left/Right: change    Esc/B: {} (saves)    Ctrl/X: {}",
                    l("default_buttontext_back"),
                    l("default_buttontext_undo")
                ),
            },
            Screen::PcSettings => {
                use crate::pc_settings::{CATEGORIES, built};
                View {
                    title: "PC Settings".into(),
                    subtitle: CATEGORIES[self.row].2.into(),
                    rows: CATEGORIES
                        .iter()
                        .enumerate()
                        .map(|(i, (category, name, _))| {
                            ((*name).into(), String::new(), built(*category), i == self.row)
                        })
                        .collect(),
                    help: format!(
                        "Enter/A: {}    Esc/B: {} (saves)",
                        l("default_buttontext_select"),
                        l("default_buttontext_back")
                    ),
                }
            }
            Screen::Display => {
                use crate::pc_settings::{DISPLAY_ROWS, applies};
                let row = DISPLAY_ROWS[self.row];
                let help = video_row(row).2;
                View {
                    title: "Display".into(),
                    subtitle: if applies(row) {
                        help.into()
                    } else {
                        format!("Not used on this device. {help}")
                    },
                    rows: DISPLAY_ROWS
                        .iter()
                        .enumerate()
                        .map(|(i, row)| {
                            let value = self.video.value(*row, self.auto_rows);
                            (l(video_row(*row).1), value, applies(*row), i == self.row)
                        })
                        .collect(),
                    help: format!(
                        "Left/Right: change    Esc/B: {}    Ctrl/X: {}",
                        l("default_buttontext_back"),
                        l("default_buttontext_undo")
                    ),
                }
            }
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
        .add_systems(Update, (spawn, present).chain().after(update))
        .add_systems(Update, apply_video.after(update))
        .add_systems(Update, apply_perf.after(update));
    log_line!("drive_front_end version=1 event=open assists={values}");
}

pub fn update(
    mut front: ResMut<FrontEnd>,
    mut driving: ResMut<crate::Driving>,
    actions: Res<Actions>,
    mut shifts: ResMut<crate::input::ShiftQueue>,
    time: Option<Res<Time<Real>>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut leave: crate::transition::Leave,
) {
    if !front.open || leave.overlay().is_some_and(|fade| fade.leaving()) {
        return;
    }
    driving.paused = true;
    *shifts = Default::default();
    let dt = time.map_or(0., |t| t.delta_secs());
    let mut repeat = front.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, dt);
    front.repeat = repeat;
    // Escape is both Pause and Menu Back.
    nav.pause = false;
    let command = front.step(nav);
    crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
    match command {
        Some(Command::Save(aids)) => {
            match crate::settings::save_driver_aids(&front.settings, &aids) {
                Ok(()) => log_line!(
                    "drive_front_end version=1 event=save assists={aids} path={}",
                    front.settings.display()
                ),
                Err(error) => {
                    warn!("driver aids not saved: {error}");
                    log_line!("drive_front_end version=1 event=save_failed error={error:?}");
                }
            }
        }
        Some(Command::SaveVideo(video)) => save_video(&front.settings, &video),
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

/// The main menu's Options (row 411): the race front end's Video screen over
/// the desktop main menu, closed until the menu calls
/// [`FrontEnd::open_video`]. Its values apply live where the menu has the
/// part (frame rate limit, refresh pacing, present mode) and are saved with
/// the other `[video]` keys, so the next race starts with them.
pub fn install_options(app: &mut App, video: Video) {
    app.insert_resource(FrontEnd::options_menu(video))
        .add_systems(Update, (options_update, spawn, present).chain().in_set(OptionsMenu))
        .add_systems(Update, apply_video.after(options_update).in_set(OptionsMenu));
    log_line!("drive_front_end version=1 event=options_menu");
}

/// Input of the main menu's Options overlay: as [`update`], with no race to
/// hold. The frame the menu opens it is skipped (its Select opened it).
pub(crate) fn options_update(
    mut front: ResMut<FrontEnd>,
    actions: Res<Actions>,
    time: Option<Res<Time<Real>>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut shown: Local<bool>,
) {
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
    let mut repeat = front.repeat;
    let mut nav = crate::pause_menu::nav(&actions, &mut repeat, dt);
    front.repeat = repeat;
    // Escape is both Pause and Menu Back.
    nav.pause = false;
    let command = front.step(nav);
    crate::hud_sound::drain(&mut front.sounds, sink.as_deref());
    if let Some(Command::SaveVideo(video)) = command {
        save_video(&front.settings, &video);
    }
}

/// Applies the Video screen's values that can change live: the FPS counter,
/// the render cap, the present mode and (Android) the refresh-rate hint.
/// Frame latency waits for the next start (wgpu reads it only when the
/// swapchain is created).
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
    fps: Option<ResMut<'w, crate::fps_counter::FpsCounter>>,
    scale: Option<ResMut<'w, crate::render_scale::RenderScale>>,
    windows: Query<'w, 's, &'static mut Window, With<bevy::window::PrimaryWindow>>,
    cameras: Option<ResMut<'w, crate::camera::Cameras>>,
    pace: Option<ResMut<'w, crate::refresh_pace::RefreshPace>>,
    #[cfg(target_os = "android")]
    display: Option<ResMut<'w, crate::android_display::Display>>,
}

fn apply_video(mut front: ResMut<FrontEnd>, mut applied: Local<Option<Video>>, targets: VideoTargets) {
    let VideoTargets {
        fps,
        scale,
        mut windows,
        cameras,
        pace,
        #[cfg(target_os = "android")]
        display,
    } = targets;
    if let Some(scale) = &scale {
        let rows = scale.dynamic.as_ref().filter(|_| !scale.hold).map(|d| d.rows);
        if front.auto_rows != rows {
            front.auto_rows = rows;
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
        scale.set_height(video.render_height);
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
    for mut window in &mut windows {
        if window.present_mode != video.present_mode {
            window.present_mode = video.present_mode;
        }
    }
    #[cfg(target_os = "android")]
    if let Some(mut display) = display {
        display.set_refresh(video.refresh_hz);
    }
    log_line!("drive_video version=1 event=apply video={video:?}");
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct Title;
#[derive(Component)]
struct Subtitle;
#[derive(Component)]
struct Row(usize);

/// Row texts the panel holds: the longest screen's rows. The Performance test
/// screen's last three rows had no text before (only 5 were spawned).
const ROWS: usize = {
    let mut n = AIDS.len();
    if ITEMS.len() > n {
        n = ITEMS.len();
    }
    if VIDEO_ROWS.len() > n {
        n = VIDEO_ROWS.len();
    }
    if PERF_ROWS.len() > n {
        n = PERF_ROWS.len();
    }
    n
};
#[derive(Component)]
struct Help;

/// The pause menu's panel look (AUTHORED, docs/PAUSE_MENU.md).
fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0., 0., 0., 0.55)),
            GlobalZIndex(11),
            UiTargetCamera(camera),
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(px(24.)),
                        row_gap: px(8.),
                        min_width: px(460.),
                        max_width: px(720.),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.92)),
                ))
                .with_children(|panel| {
                    panel.spawn((Title, Text::new(""), font(30.), TextColor(Color::WHITE)));
                    panel.spawn((
                        Subtitle,
                        Text::new(""),
                        font(18.),
                        TextColor(Color::srgb(0.75, 0.8, 0.85)),
                    ));
                    for i in 0..ROWS {
                        panel.spawn((Row(i), Text::new(""), font(22.), TextColor(Color::WHITE)));
                    }
                    panel.spawn((
                        Help,
                        Text::new(""),
                        font(15.),
                        TextColor(Color::srgb(0.6, 0.65, 0.7)),
                    ));
                });
        });
}

#[allow(clippy::type_complexity)]
fn present(
    front: Res<FrontEnd>,
    labels: Option<Res<Labels>>,
    mut panel: Query<&mut Visibility, With<Panel>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<Title>>,
        Query<&mut Text, With<Subtitle>>,
        Query<(&Row, &mut Text, &mut TextColor, &mut Node)>,
        Query<&mut Text, With<Help>>,
    )>,
    mut shown: Local<Option<View>>,
) {
    let want = if front.open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut panel {
        visibility.set_if_neq(want);
    }
    if !front.open {
        return;
    }
    let fallback = Labels::default();
    let view = front.view(labels.as_deref().unwrap_or(&fallback));
    if shown.as_ref() == Some(&view) {
        return;
    }
    for mut text in &mut texts.p0() {
        text.0.clone_from(&view.title);
    }
    for mut text in &mut texts.p1() {
        text.0.clone_from(&view.subtitle);
    }
    for (row, mut text, mut colour, mut node) in &mut texts.p2() {
        let Some((label, value, enabled, selected)) = view.rows.get(row.0) else {
            node.display = Display::None;
            continue;
        };
        node.display = Display::Flex;
        let marker = if *selected { "> " } else { "   " };
        text.0 = if value.is_empty() {
            format!("{marker}{label}")
        } else {
            format!("{marker}{label}:  < {value} >")
        };
        // Greyed rows as the pause menu's (PC Settings, row 423).
        colour.0 = match (enabled, selected) {
            (false, false) => Color::srgba(0.6, 0.65, 0.7, 0.45),
            (false, true) => Color::srgba(1., 0.78, 0.2, 0.5),
            (true, true) => Color::srgb(1., 0.78, 0.2),
            (true, false) => Color::WHITE,
        };
    }
    for mut text in &mut texts.p3() {
        text.0.clone_from(&view.help);
    }
    *shown = Some(view);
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
        assert!(!front.view(&Labels::default()).help.contains("Esc/B"));

        front.return_to_race_day = true;
        assert!(front.view(&Labels::default()).help.contains("Esc/B"));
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
                ("Video", false),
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
            // Driver Assists (two up, past Video); Traction 25 %, Gearbox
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
            // Go To Race (two down, past Video): the aids are on the car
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
    fn video_screen_cycles_undoes_and_saves() {
        let mut front = FrontEnd::new(Assists::default(), video());
        let start = front.video;
        // Race -> up -> Video.
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::Video);
        let view = front.view(&Labels::default());
        assert_eq!(view.title, "Video");
        assert_eq!(view.rows.len(), 16);
        assert!(view.subtitle.starts_with("Shows frames per second"));
        // FPS toggles; past Display mode and Window size, Render height
        // Auto -> 720 -> 900 -> 1080 -> Native wraps.
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.fps, !start.fps);
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        front.video.render_height = RenderHeight::Auto;
        for expected in [
            RenderHeight::Rows(720),
            RenderHeight::Rows(900),
            RenderHeight::Rows(1080),
            RenderHeight::Native,
            RenderHeight::Auto,
        ] {
            front.step(press(|n| n.right = true));
            assert_eq!(front.video.render_height, expected);
        }
        // Auto shows the dynamic rows rendered now.
        assert_eq!(front.view(&Labels::default()).rows[3].1, "Auto");
        front.auto_rows = Some(624);
        assert_eq!(front.view(&Labels::default()).rows[3].1, "Auto (624)");
        // An odd value from the file goes to the first entry.
        front.video.render_height = RenderHeight::Rows(600);
        front.step(press(|n| n.left = true));
        assert_eq!(front.video.render_height, RenderHeight::Auto);
        // Present mode, refresh rate (left wraps to 120), latency.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.present_mode, PresentMode::AutoVsync);
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.left = true));
        assert_eq!(front.video.refresh_hz, Some(120.));
        assert_eq!(front.view(&Labels::default()).rows[5].1, "120 Hz");
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.frame_latency, Some(1));
        // Frame rate limit (docs/VRR.md): Off -> Below refresh -> 30 FPS;
        // left from Off wraps to 240.
        assert_eq!(front.video.fps_limit, Limit::Off);
        front.step(press(|n| n.down = true));
        assert!(front.view(&Labels::default()).subtitle.starts_with("Holds the frame rate"));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.fps_limit, Limit::BelowRefresh);
        assert_eq!(front.view(&Labels::default()).rows[7].1, "Below refresh");
        front.step(press(|n| n.right = true));
        assert_eq!(front.view(&Labels::default()).rows[7].1, "30 FPS");
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.left = true));
        assert_eq!(front.video.fps_limit, Limit::Hz(240));
        // Refresh pacing: Auto -> On -> Off.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.refresh_pacing, Mode::On);
        front.step(press(|n| n.right = true));
        assert_eq!(front.view(&Labels::default()).rows[8].1, "Off");
        // The FOV rows (row 103): cockpit +10 -> +15, bonnet Original -> -5,
        // chase Original -> +5.
        // Past Anti-aliasing and Picture.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.down = true));
        assert_eq!(front.view(&Labels::default()).rows[11].1, "+10°");
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.left = true));
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.fov, crate::camera::Fov { cockpit: 15, bonnet: -5, chase: 5 });
        let rows = front.view(&Labels::default()).rows;
        assert_eq!((rows[11].1.as_str(), rows[12].1.as_str(), rows[13].1.as_str()), ("+15°", "-5°", "+5°"));
        assert!(front.view(&Labels::default()).subtitle.starts_with("Degrees added"));
        // Undo, then one change and Back: saved once.
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.video, start);
        assert_eq!(
            front.step(press(|n| n.back = true)),
            None,
            "nothing changed"
        );
        front.step(press(|n| n.select = true));
        front.step(press(|n| n.right = true));
        let chosen = Video {
            fps: !start.fps,
            ..start
        };
        assert_eq!(
            front.step(press(|n| n.back = true)),
            Some(Command::SaveVideo(chosen))
        );
        assert_eq!(front.screen, Screen::RaceOptions);
    }

    /// The frame rate limit and refresh pacing save, read back and reach the
    /// pacer live (docs/VRR.md).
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
        assert_eq!(v.value(VideoRow::AntiAliasing, None), "Auto");
        v.change(VideoRow::AntiAliasing, true);
        assert_eq!(v.anti_aliasing, Some(1));
        assert_eq!(v.value(VideoRow::AntiAliasing, None), "SMAA");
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
        assert_eq!(dlss.value(VideoRow::AntiAliasing, None), "DLSS Quality");
        dlss.graphics.set("multisampling", "off").unwrap();
        assert_eq!(dlss.value(VideoRow::AntiAliasing, None), "Off (Multisampling)");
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
            assert_eq!((v.window, v.value(VideoRow::DisplayMode, None).as_str()), (None, "Phone screen"));
            return;
        }
        assert_eq!(v.value(VideoRow::DisplayMode, None), "Windowed");
        assert_eq!(v.value(VideoRow::WindowSize, None), "Default (1280x800)");
        v.change(VideoRow::DisplayMode, true);
        assert_eq!(v.window, Some(WindowMode::Fullscreen));
        assert_eq!(v.value(VideoRow::DisplayMode, None), "Full screen");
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

    /// Rows 400-402: the Video screen's Picture row opens the Picture
    /// screen; a change there, Undo and Back work like Advanced Settings,
    /// and leaving the Video screen saves the keys, which read back.
    #[test]
    fn picture_screen_opens_from_video_changes_and_saves() {
        let mut front = FrontEnd::options_menu(video());
        front.open_video();
        let picture_row = VIDEO_ROWS.iter().position(|r| r.0 == VideoRow::Picture).unwrap();
        for _ in 0..picture_row {
            front.step(press(|n| n.down = true));
        }
        front.step(press(|n| n.select = true));
        assert_eq!((front.screen, front.row), (Screen::Picture, 0));
        assert_eq!(front.view(&Labels::default()).rows.len(), crate::picture::ROWS.len());
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.picture.look, Some(crate::graphics::Preset::Enhanced));
        front.step(press(|n| n.button3 = true));
        assert_eq!(front.video.picture, crate::picture::Picture::default(), "Undo");
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.right = true));
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.picture.track_grade, Some(false));
        front.step(press(|n| n.back = true));
        assert_eq!((front.screen, front.row), (Screen::Video, picture_row));
        let changed = front.video;
        assert_eq!(front.step(press(|n| n.back = true)), Some(Command::SaveVideo(changed)));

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

    /// Row 411: the main menu's Options open the Video screen alone; Back
    /// saves a change and closes it (no Race Options behind it).
    #[test]
    fn pause_menu_video_opens_over_the_race_and_back_closes_it() {
        let mut front = FrontEnd::new(Assists::default(), video());
        assert!(front.open, "the race front end starts open");
        front.open = false;
        front.open_video_over_pause();
        assert_eq!((front.open, front.screen, front.row), (true, Screen::Video, 0));
        front.step(press(|n| n.right = true));
        let changed = front.video;
        assert_eq!(front.step(press(|n| n.back = true)), Some(Command::SaveVideo(changed)));
        assert!(!front.open, "Back returns to the pause menu, not Race Options");
    }

    /// Row 423: the PC Settings hub lists the seven categories with only
    /// Display enabled; a greyed category takes no Select; Display changes
    /// the Video values, greys the rows this platform does not use, undoes
    /// its own rows, returns to its hub row, and the hub's Back saves and
    /// closes, from the main menu's Options and over the pause menu.
    #[test]
    fn pc_settings_hub_opens_display_changes_undoes_and_saves() {
        use crate::pc_settings::{CATEGORIES, DISPLAY_ROWS, applies};
        let labels = Labels::default();
        for over_pause in [false, true] {
            let mut front = if over_pause {
                let mut front = FrontEnd::new(Assists::default(), video());
                front.open = false;
                front.open_pc_settings_over_pause();
                front
            } else {
                let mut front = FrontEnd::options_menu(video());
                front.open_pc_settings();
                front
            };
            assert_eq!((front.open, front.screen, front.row), (true, Screen::PcSettings, 0));
            let view = front.view(&labels);
            assert_eq!(view.title, "PC Settings");
            assert_eq!(view.rows.len(), CATEGORIES.len());
            let enabled: Vec<bool> = view.rows.iter().map(|r| r.2).collect();
            assert_eq!(enabled, [true, false, false, false, false, false, false]);

            // A greyed category: the cursor moves, Select does nothing.
            front.step(press(|n| n.down = true));
            front.step(press(|n| n.select = true));
            assert_eq!((front.screen, front.row), (Screen::PcSettings, 1));
            assert!(front.view(&labels).subtitle.starts_with("Not here yet"));
            front.step(press(|n| n.up = true));
            front.step(press(|n| n.select = true));
            assert_eq!((front.screen, front.row), (Screen::Display, 0));
            let view = front.view(&labels);
            assert_eq!(view.title, "Display");
            assert_eq!(view.rows.len(), DISPLAY_ROWS.len());
            for (row, shown) in DISPLAY_ROWS.iter().zip(&view.rows) {
                assert_eq!(shown.2, applies(*row), "{row:?} greyed by platform");
            }

            // Render height (third row) changes the Video value.
            let start = front.video;
            front.step(press(|n| n.down = true));
            front.step(press(|n| n.down = true));
            front.step(press(|n| n.right = true));
            assert_ne!(front.video.render_height, start.render_height);
            // A greyed row does not change.
            let greyed = DISPLAY_ROWS.iter().position(|r| !applies(*r)).unwrap();
            front.row = greyed;
            let before = front.video;
            front.step(press(|n| n.right = true));
            assert_eq!(front.video, before, "greyed {:?}", DISPLAY_ROWS[greyed]);
            assert!(front.view(&labels).subtitle.starts_with("Not used on this device"));
            // Undo restores the Display rows only.
            front.video.fps = !front.video.fps;
            front.step(press(|n| n.button3 = true));
            assert_eq!(front.video.render_height, start.render_height);
            assert_eq!(front.video.fps, !start.fps, "Undo leaves other categories");
            front.video.fps = start.fps;
            front.row = 2;
            front.step(press(|n| n.right = true));
            let changed = front.video;
            assert_ne!(changed, start);

            front.step(press(|n| n.back = true));
            assert_eq!((front.open, front.screen, front.row), (true, Screen::PcSettings, 0));
            assert_eq!(front.step(press(|n| n.back = true)), Some(Command::SaveVideo(changed)));
            assert!(!front.open, "the hub's Back closes it");
            assert!(front.sounds.contains(&grid_tools::hud_audio::Cue::ScreenWhooshOut));
        }
    }

    #[test]
    fn main_menu_options_open_the_video_screen_and_back_closes_it() {
        let mut front = FrontEnd::options_menu(video());
        assert!(!front.open);
        front.open_video();
        assert_eq!((front.open, front.screen, front.row), (true, Screen::Video, 0));
        assert_eq!(front.view(&Labels::default()).title, "Video");
        let start = front.video;
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.fps, !start.fps);
        let changed = front.video;
        assert_eq!(front.step(press(|n| n.back = true)), Some(Command::SaveVideo(changed)));
        assert!(!front.open);
        assert!(front.sounds.contains(&grid_tools::hud_audio::Cue::ScreenWhooshOut));
        // Again from the first row; an unchanged Back saves nothing.
        front.open_video();
        front.step(press(|n| n.down = true));
        front.open_video();
        assert_eq!(front.row, 0);
        assert_eq!(front.step(press(|n| n.back = true)), None);
        assert!(!front.open);

        // The overlay's systems run in a menu app: no input keeps it open,
        // and its values apply live (the frame rate limit).
        let mut app = App::new();
        app.insert_resource(crate::input::Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off))
            .insert_resource(crate::refresh_pace::RefreshPace::new(Mode::Off, None, Limit::Off));
        install_options(&mut app, video());
        app.update();
        assert!(!app.world().resource::<FrontEnd>().open);
        app.world_mut().resource_mut::<FrontEnd>().open_video();
        app.update();
        app.update();
        assert!(app.world().resource::<FrontEnd>().open);
        app.world_mut().resource_mut::<FrontEnd>().video.fps_limit = Limit::Hz(97);
        app.update();
        assert_eq!(app.world().resource::<crate::refresh_pace::RefreshPace>().target_hz(), Some(97.));
    }

    /// Row 92: Overall Detail steps the presets, Advanced Settings sets one
    /// option (Custom), Back returns to its row, and leaving Video saves.
    #[test]
    fn graphics_detail_and_advanced_settings() {
        use crate::graphics_options::{Choice, Opt, SPECS};
        let mut front = FrontEnd::new(Assists::default(), video());
        let start = front.video;
        front.step(press(|n| n.up = true));
        front.step(press(|n| n.select = true));
        let detail = VIDEO_ROWS.iter().position(|r| r.0 == VideoRow::Detail).unwrap();
        for _ in 0..detail {
            front.step(press(|n| n.down = true));
        }
        // The port's default matches no preset: Custom.
        assert_eq!(front.view(&Labels::default()).rows[detail].1, "graphics_option_custom");
        assert_eq!(front.view(&Labels::default()).rows[detail].0, "pc_gfx_title_overall");
        // From Custom the first step picks the shipped default, medium.
        front.step(press(|n| n.right = true));
        assert_eq!(front.view(&Labels::default()).rows[detail].1, "setting_quantifier_medium");
        front.step(press(|n| n.right = true));
        assert_eq!(front.video.graphics.shown_detail(), Some(3));
        // Advanced Settings: crowd off makes the choice Custom.
        front.step(press(|n| n.down = true));
        front.step(press(|n| n.select = true));
        assert_eq!(front.screen, Screen::AdvancedGraphics);
        let view = front.view(&Labels::default());
        assert_eq!(view.title, "pc_gfx_screen_adv_title");
        assert_eq!(view.rows.len(), SPECS.len());
        assert_eq!(view.rows[0], ("pc_gfx_title_adv_multisample".into(), "4x MSAA".into(), true, true));
        let crowd = SPECS.iter().position(|s| s.opt == Opt::Crowd).unwrap();
        for _ in 0..crowd {
            front.step(press(|n| n.down = true));
        }
        front.step(press(|n| n.left = true));
        assert_eq!(front.view(&Labels::default()).rows[crowd].1, "on_off_off");
        assert_eq!(front.video.graphics.shown_detail(), None);
        front.step(press(|n| n.back = true));
        assert_eq!((front.screen, front.row), (Screen::Video, detail + 1));
        let mut chosen = Choice::default();
        chosen.pick_detail(3);
        chosen.step(Opt::Crowd, false);
        assert_eq!(
            front.step(press(|n| n.back = true)),
            Some(Command::SaveVideo(Video { graphics: chosen, ..start }))
        );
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
        // Down past Video to Go To Race.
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
