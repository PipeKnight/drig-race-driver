//! Phone thermal headroom and an optional thermal governor (F935,
//! docs/ANDROID_CPU.md section 4).
//!
//! A 15-minute phone soak (lean, 60 cap) throttles after about two minutes:
//! FPS falls from 32 to about 25 and stays there. The sustained budget is the
//! hot phone, so work per second matters as much as the frame time.
//!
//! Always on under Android: a `grid-thermal` thread acquires the NDK
//! `AThermalManager` (API 30, looked up with `dlsym`, so older systems only
//! log the miss), registers a thermal status listener, and once a second
//! reads `AThermal_getThermalHeadroom` with a [`FORECAST_S`] forecast (API
//! 31; more than one call per second is not allowed). 1.0 is the headroom at
//! which the system reaches the SEVERE status. Where the system has them (API
//! 35), the start log lists the headroom thresholds of each status. Every
//! frame_stats line gains `thermal_h` (the last forecast headroom),
//! `thermal_status` and `thermal_level`.
//!
//! Heat protection is the governor behind `[video] heat_protection` (a row of
//! the Performance page on phones, off by default; owner, 2027-01-01). Its
//! level goes up and down one step at a time, and each level adds a step:
//!
//! - `scale`: the 3D view gets [`SCALE_SHARE`] of the rows it has now, down to
//!   the dynamic height's floor, and no more until it is lifted. Dynamic and
//!   fixed heights alike (`RenderScale::set_heat`; GPU work per frame);
//! - `cap40`, `cap`: the frame cap drops to 40 and to 30 (`android_display`;
//!   all work per second, CPU and GPU). 40 is 45 or left out where the display
//!   cannot show it evenly (`refresh_pace::between`).
//!
//! A step that would change nothing now (rows at the floor, a lower limit of
//! the player's) takes no time: the next one is taken with it.
//!
//! `GRID_THERMAL_GOV` lists the steps in order for tests (comma separated) and
//! turns the governor on by itself. A sample is hot when the headroom reaches
//! `GRID_THERMAL_HOT` (default [`HOT`]) or the status reaches MODERATE; it is
//! cool when the headroom is at most `GRID_THERMAL_COOL` (default [`COOL`]) and
//! the status is below MODERATE. Hysteresis: a hot sample raises the level at
//! most once per [`UP_DWELL_S`], about as long as the phone takes to answer;
//! the level falls one step after [`COOL_HOLD_S`] of uninterrupted cool
//! samples. Nothing here depends on a track, a car or a phone model. Other
//! systems compile the platform part to a rehearsal (`GRID_THERMAL_CURVE`); the
//! governor logic is plain and tested everywhere.
use bevy::prelude::*;

/// The forecast `AThermal_getThermalHeadroom` is asked for, in seconds.
pub const FORECAST_S: i32 = 10;
/// Default hot headroom (`GRID_THERMAL_HOT`). AUTHORED from two phones in
/// races of five to nine minutes, all at status 0: 0.67 to 0.75 with few rows,
/// 0.81 with every row of a 1200-row screen.
pub const HOT: f32 = 0.75;
/// Default cool headroom (`GRID_THERMAL_COOL`).
pub const COOL: f32 = 0.6;
/// `ATHERMAL_STATUS_MODERATE`: a status at least this high is hot.
pub const HOT_STATUS: i32 = 2;
/// Shortest time between two raises of the level, and before the first one.
pub const UP_DWELL_S: f32 = 30.;
pub const FIRST_DWELL_S: f32 = 5.;
/// Cool time before the level falls one step (and the shortest time between
/// any change and a fall).
pub const COOL_HOLD_S: f32 = 30.;
/// The rows after the `scale` step, as a share of those before.
pub const SCALE_SHARE: f32 = 0.8;
/// The `cap` step's frame cap.
pub const CAP_HZ: u32 = 30;
/// Samples without a headroom after which the phone counts as giving none.
const SILENT_SAMPLES: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Scale,
    /// Frames a second.
    Cap(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub steps: Vec<Step>,
    pub hot: f32,
    pub cool: f32,
}

impl Config {
    /// The steps of `[video] heat_protection` on a phone with these modes.
    fn standard(modes: &[f32]) -> Self {
        let between = crate::refresh_pace::between(modes).map(Step::Cap);
        let steps = [Some(Step::Scale), between, Some(Step::Cap(CAP_HZ))];
        Self { steps: steps.into_iter().flatten().collect(), hot: HOT, cool: COOL }
    }

    /// `None` when the governor is off (empty or `0`).
    pub fn parse(gov: &str, hot: Option<&str>, cool: Option<&str>) -> Result<Option<Self>, String> {
        let gov = gov.trim();
        if gov.is_empty() || gov == "0" {
            return Ok(None);
        }
        let mut steps = Vec::new();
        for word in gov.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let step = match word {
                "scale" => Step::Scale,
                "cap40" => Step::Cap(40),
                "cap" => Step::Cap(CAP_HZ),
                _ => {
                    return Err(format!(
                        "GRID_THERMAL_GOV: unknown step `{word}` (scale, cap40, cap)"
                    ));
                }
            };
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
        Ok(Some(Self { steps, hot: HOT, cool: COOL }.with_limits(hot, cool)?))
    }

    fn with_limits(self, hot: Option<&str>, cool: Option<&str>) -> Result<Self, String> {
        let number = |value: Option<&str>, default: f32, name: &str| match value {
            None => Ok(default),
            Some(v) => v.trim().parse::<f32>().map_err(|_| format!("{name}: not a number: `{v}`")),
        };
        let hot = number(hot, self.hot, "GRID_THERMAL_HOT")?;
        let cool = number(cool, self.cool, "GRID_THERMAL_COOL")?;
        if !hot.is_finite() || !cool.is_finite() || cool >= hot {
            return Err(format!("GRID_THERMAL_COOL {cool} must be below GRID_THERMAL_HOT {hot}"));
        }
        Ok(Self { hot, cool, ..self })
    }

    /// The steps and whether `GRID_THERMAL_GOV` asks for them.
    fn from_env(modes: &[f32]) -> (Self, bool) {
        let var = |name| std::env::var(name).ok();
        let (hot, cool) = (var("GRID_THERMAL_HOT"), var("GRID_THERMAL_COOL"));
        let (hot, cool) = (hot.as_deref(), cool.as_deref());
        let forced = Self::parse(&var("GRID_THERMAL_GOV").unwrap_or_default(), hot, cool);
        let config = match forced {
            Ok(Some(config)) => return (config, true),
            Ok(None) => Self::standard(modes).with_limits(hot, cool),
            Err(e) => Err(e),
        };
        (
            config.unwrap_or_else(|e| {
                log_line!("thermal version=2 event=config_error error={e:?}");
                Self::standard(modes)
            }),
            false,
        )
    }
}

/// The governor's level with its hysteresis timers.
#[derive(Debug)]
pub struct Governor {
    pub level: usize,
    since_change: f32,
    cool_for: f32,
}

impl Default for Governor {
    fn default() -> Self {
        Self { level: 0, since_change: UP_DWELL_S - FIRST_DWELL_S, cool_for: 0. }
    }
}

impl Governor {
    /// One sample, `dt` seconds after the previous one. A NaN headroom (no
    /// reading yet) is neither hot nor cool by itself. `cuts`: whether a step
    /// would change anything now; one that would not is taken with the next.
    /// Returns the new level and the reason when the level changes.
    pub fn sample(
        &mut self,
        config: &Config,
        dt: f32,
        headroom: f32,
        status: i32,
        cuts: impl Fn(Step) -> bool,
    ) -> Option<(usize, &'static str)> {
        self.since_change += dt;
        let hot_headroom = headroom >= config.hot;
        let hot = hot_headroom || status >= HOT_STATUS;
        if headroom <= config.cool && status < HOT_STATUS {
            self.cool_for += dt;
        } else {
            self.cool_for = 0.;
        }
        if hot && self.level < config.steps.len() && self.since_change >= UP_DWELL_S {
            let more = config.steps[self.level..].iter().position(|step| cuts(*step));
            self.level = more.map_or(config.steps.len(), |i| self.level + i + 1);
            self.since_change = 0.;
            return Some((self.level, if hot_headroom { "headroom" } else { "status" }));
        }
        if self.level > 0 && self.cool_for >= COOL_HOLD_S && self.since_change >= COOL_HOLD_S {
            self.level -= 1;
            self.since_change = 0.;
            self.cool_for = 0.;
            return Some((self.level, "cool"));
        }
        None
    }

    /// The steps in force at the current level.
    fn active<'a>(&self, config: &'a Config) -> &'a [Step] {
        &config.steps[..self.level.min(config.steps.len())]
    }

    /// The lowest frame cap in force.
    fn cap(&self, config: &Config) -> Option<u32> {
        let cap = |step: &Step| if let Step::Cap(hz) = step { Some(*hz) } else { None };
        self.active(config).iter().filter_map(cap).min()
    }
}

/// Heat protection in a race.
#[derive(Resource)]
pub struct Protection {
    on: bool,
    config: Config,
    governor: Governor,
    /// The rows are held down.
    scaled: bool,
    samples: u64,
    last: Option<std::time::Instant>,
}

impl Protection {
    fn new(on: bool, config: Config) -> Self {
        Self { on, config, governor: Governor::default(), scaled: false, samples: 0, last: None }
    }

    /// The row of the Performance page, live.
    pub fn switch(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            log_line!("thermal version=2 event=switch on={on} level={}", self.governor.level);
        }
    }
}

/// The phone gives no headroom, so the row says that it has no heat protection.
pub fn missing() -> bool {
    SILENT.load(std::sync::atomic::Ordering::Relaxed) >= SILENT_SAMPLES
}

/// Samples in a row without a headroom; [`SILENT_SAMPLES`] at once where the
/// system has no such call.
static SILENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn heard(headroom: f32) {
    use std::sync::atomic::Ordering::Relaxed;
    if headroom.is_finite() {
        SILENT.store(0, Relaxed);
    } else {
        SILENT.store(SILENT.load(Relaxed).saturating_add(1), Relaxed);
    }
}

/// Starts the headroom thread (Android) and, on a phone, heat protection
/// (`on`: `[video] heat_protection`).
pub fn install(app: &mut App, on: bool) {
    platform::start();
    if !crate::mobile::enabled() {
        return;
    }
    let (config, forced) = Config::from_env(crate::refresh_pace::phone_modes());
    log_line!(
        "thermal version=2 event=governor on={} steps={:?} hot={} cool={} first_dwell_s={FIRST_DWELL_S} up_dwell_s={UP_DWELL_S} cool_hold_s={COOL_HOLD_S} scale_share={SCALE_SHARE} forecast_s={FORECAST_S}",
        on || forced,
        config.steps,
        config.hot,
        config.cool
    );
    app.insert_resource(Protection::new(on || forced, config)).add_systems(PreUpdate, govern);
}

fn govern(
    mut state: ResMut<Protection>,
    scale: Option<ResMut<crate::render_scale::RenderScale>>,
    #[cfg_attr(target_os = "android", allow(unused_mut, reason = "set there by android_display.rs"))]
    mut pace: Option<ResMut<crate::refresh_pace::RefreshPace>>,
    #[cfg(target_os = "android")] display: Option<ResMut<crate::android_display::Display>>,
) {
    let (headroom, status, samples) = platform::read();
    let state = &mut *state;
    let change = if !state.on || missing() {
        // Switched off while it acted, or the phone fell silent.
        let acted = std::mem::take(&mut state.governor).level > 0;
        state.last = None;
        acted.then_some((0, "off"))
    } else if samples == state.samples {
        None
    } else {
        state.samples = samples;
        let now = std::time::Instant::now();
        let dt = state.last.replace(now).map_or(1., |t| now.duration_since(t).as_secs_f32());
        let rows = scale.as_ref().and_then(|scale| scale.cooler_rows());
        let chosen = pace.as_ref().and_then(|pace| pace.chosen_hz());
        state.governor.sample(&state.config, dt, headroom, status, |step| match step {
            Step::Scale => rows.is_some_and(|(now, then)| then < now),
            Step::Cap(hz) => chosen.is_none_or(|chosen| chosen > hz as f32),
        })
    };
    let Some((level, reason)) = change else {
        return;
    };
    let cap = state.governor.cap(&state.config);
    let scaled = state.governor.active(&state.config).contains(&Step::Scale);
    let mut rows = None;
    if let Some(mut scale) = scale
        && scaled != state.scaled
    {
        rows = scale.cooler_rows();
        scale.set_heat(rows.filter(|_| scaled).map(|(_, then)| then));
        state.scaled = scaled;
    }
    log_line!(
        "thermal version=2 event=level level={level} reason={reason} headroom={headroom:.3} status={status} scale={scaled} rows={rows:?} cap={cap:?}"
    );
    LEVEL.store(level as u32, std::sync::atomic::Ordering::Relaxed);
    let cap = cap.map(|hz| hz as f32);
    #[cfg(target_os = "android")]
    if let Some(mut display) = display {
        display.set_thermal_cap(cap);
    }
    #[cfg(not(target_os = "android"))]
    if let Some(pace) = &mut pace {
        pace.set_cap(cap);
    }
}

static LEVEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// ` thermal_h=.. thermal_status=.. thermal_level=..` for frame_stats
/// (Android; empty elsewhere).
pub fn window_report() -> String {
    if !cfg!(target_os = "android") {
        return String::new();
    }
    let (headroom, status, _) = platform::read();
    format!(
        " thermal_h={headroom:.3} thermal_status={status} thermal_level={}",
        LEVEL.load(std::sync::atomic::Ordering::Relaxed)
    )
}

#[cfg(target_os = "android")]
mod platform {
    use std::ffi::{c_int, c_void};
    use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};

    static HEADROOM: AtomicU32 = AtomicU32::new(0x7fc0_0000); // NaN
    static STATUS: AtomicI32 = AtomicI32::new(-1);
    static SAMPLES: AtomicU64 = AtomicU64::new(0);

    type Acquire = unsafe extern "C" fn() -> *mut c_void;
    type CurrentStatus = unsafe extern "C" fn(*mut c_void) -> c_int;
    type Callback = unsafe extern "C" fn(*mut c_void, c_int);
    type Register = unsafe extern "C" fn(*mut c_void, Callback, *mut c_void) -> c_int;
    type Headroom = unsafe extern "C" fn(*mut c_void, c_int) -> f32;
    /// `AThermalHeadroomThreshold` (android/thermal.h, API 35).
    #[repr(C)]
    struct Threshold {
        headroom: f32,
        status: c_int,
    }
    type Thresholds = unsafe extern "C" fn(*mut c_void, *mut *const Threshold, *mut usize) -> c_int;

    unsafe extern "C" fn on_status(_: *mut c_void, status: c_int) {
        STATUS.store(status, Ordering::Relaxed);
    }

    pub fn read() -> (f32, i32, u64) {
        (
            f32::from_bits(HEADROOM.load(Ordering::Relaxed)),
            STATUS.load(Ordering::Relaxed),
            SAMPLES.load(Ordering::Relaxed),
        )
    }

    fn silent() {
        super::SILENT.store(super::SILENT_SAMPLES, Ordering::Relaxed);
    }

    pub fn start() {
        let spawned = std::thread::Builder::new()
            .name("grid-thermal".into())
            .spawn(run);
        if let Err(e) = spawned {
            log_line!("thermal version=1 event=start result=no_thread error={e:?}");
        }
    }

    fn run() {
        // SAFETY: dlopen/dlsym with valid C strings; each symbol is cast to
        // its NDK signature (android/thermal.h). The manager is acquired once
        // and never released (it lives as long as the process); every call on
        // it is made from this thread, and the callback only stores an atomic.
        unsafe {
            let lib = libc::dlopen(c"libandroid.so".as_ptr(), libc::RTLD_NOW);
            if lib.is_null() {
                silent();
                log_line!("thermal version=1 event=start result=no_libandroid");
                return;
            }
            let sym = |name: &std::ffi::CStr| libc::dlsym(lib, name.as_ptr());
            let acquire = sym(c"AThermal_acquireManager");
            let current = sym(c"AThermal_getCurrentThermalStatus");
            let register = sym(c"AThermal_registerThermalStatusListener");
            let headroom = sym(c"AThermal_getThermalHeadroom");
            let thresholds = sym(c"AThermal_getThermalHeadroomThresholds");
            if acquire.is_null() || current.is_null() {
                silent();
                log_line!("thermal version=1 event=start result=no_api");
                return;
            }
            let manager = std::mem::transmute::<*mut c_void, Acquire>(acquire)();
            if manager.is_null() {
                silent();
                log_line!("thermal version=1 event=start result=no_manager");
                return;
            }
            let status = std::mem::transmute::<*mut c_void, CurrentStatus>(current)(manager);
            STATUS.store(status, Ordering::Relaxed);
            let listener = if register.is_null() {
                -1
            } else {
                std::mem::transmute::<*mut c_void, Register>(register)(
                    manager,
                    on_status,
                    std::ptr::null_mut(),
                )
            };
            let mut levels = String::new();
            if !thresholds.is_null() {
                let mut list: *const Threshold = std::ptr::null();
                let mut len = 0usize;
                let r = std::mem::transmute::<*mut c_void, Thresholds>(thresholds)(
                    manager, &mut list, &mut len,
                );
                if r == 0 && !list.is_null() {
                    for t in std::slice::from_raw_parts(list, len) {
                        levels.push_str(&format!("{}:{:.3},", t.status, t.headroom));
                    }
                    libc::free(list as *mut c_void);
                } else {
                    levels = format!("error{r}");
                }
            }
            log_line!(
                "thermal version=1 event=start result=ok status={status} listener={listener} headroom_api={} thresholds=[{}] forecast_s={}",
                !headroom.is_null(),
                levels.trim_end_matches(','),
                super::FORECAST_S
            );
            if headroom.is_null() {
                silent();
                return;
            }
            let headroom = std::mem::transmute::<*mut c_void, Headroom>(headroom);
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let h = headroom(manager, super::FORECAST_S);
                super::heard(h);
                HEADROOM.store(h.to_bits(), Ordering::Relaxed);
                SAMPLES.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// `GRID_THERMAL_CURVE=0.4,0.8,nan`: a headroom for each second from the start
/// of the race, the last one from then on, for tests of the steps on a desktop.
#[cfg(not(target_os = "android"))]
mod platform {
    use std::sync::OnceLock;
    use std::time::Instant;

    static CURVE: OnceLock<(Instant, Vec<f32>)> = OnceLock::new();

    pub fn start() {
        if let Ok(list) = crate::dev::var("GRID_THERMAL_CURVE") {
            let curve = list.split(',').map(|h| h.trim().parse().unwrap_or(f32::NAN)).collect();
            CURVE.get_or_init(|| (Instant::now(), curve));
        }
    }

    pub fn read() -> (f32, i32, u64) {
        let Some((start, curve)) = CURVE.get() else { return (f32::NAN, -1, 0) };
        let second = start.elapsed().as_secs();
        let headroom = curve.get(second as usize).or(curve.last()).copied().unwrap_or(f32::NAN);
        super::heard(headroom);
        (headroom, 0, second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: fn(Step) -> bool = |_| true;

    fn config() -> Config {
        Config::standard(&[60., 120.])
    }

    /// The level changes of one sample a second: (second, level, reason).
    fn run(
        g: &mut Governor,
        c: &Config,
        curve: impl IntoIterator<Item = (f32, i32)>,
        cuts: fn(Step) -> bool,
    ) -> Vec<(usize, usize, &'static str)> {
        let mut changes = Vec::new();
        for (i, (headroom, status)) in curve.into_iter().enumerate() {
            if let Some((level, reason)) = g.sample(c, 1., headroom, status, cuts) {
                changes.push((i, level, reason));
            }
        }
        changes
    }

    #[test]
    fn config_parses_steps_and_thresholds() {
        assert_eq!(Config::parse("", None, None), Ok(None));
        assert_eq!(Config::parse("0", None, None), Ok(None));
        let c = Config::parse(" cap40 , scale,cap,cap40", Some("0.9"), Some("0.5")).unwrap().unwrap();
        assert_eq!(c.steps, vec![Step::Cap(40), Step::Scale, Step::Cap(30)]);
        assert_eq!((c.hot, c.cool), (0.9, 0.5));
        assert!(Config::parse("fast", None, None).is_err());
        assert!(Config::parse("cap", Some("0.5"), Some("0.6")).is_err());
        assert!(Config::parse("cap", Some("x"), None).is_err());
    }

    #[test]
    fn the_steps_are_the_resolution_then_40_then_30() {
        assert_eq!(config().steps, vec![Step::Scale, Step::Cap(40), Step::Cap(30)]);
        // Only rates that the phone's screen shows evenly.
        assert_eq!(Config::standard(&[60., 90.]).steps, vec![Step::Scale, Step::Cap(45), Step::Cap(30)]);
        assert_eq!(Config::standard(&[60.]).steps, vec![Step::Scale, Step::Cap(30)]);
    }

    #[test]
    fn governor_raises_with_dwell_and_falls_after_cool_hold() {
        let (c, mut g) = (config(), Governor::default());
        let hot = run(&mut g, &c, [(0.85, 0); 100], ALL);
        assert_eq!(hot, vec![(4, 1, "headroom"), (34, 2, "headroom"), (64, 3, "headroom")]);
        assert_eq!((g.active(&c).len(), g.cap(&c)), (3, Some(30)));
        // Between the thresholds: no change, and the cool timer does not run.
        assert_eq!(run(&mut g, &c, [(0.7, 1); 100], ALL), vec![]);
        // Cool, but a MODERATE status keeps it from counting.
        assert_eq!(run(&mut g, &c, [(0.3, 2); 40], ALL), vec![]);
        // Cool: one step down after COOL_HOLD_S, the next after another.
        let cool = run(&mut g, &c, [(0.3, 0); 100], ALL);
        assert_eq!(cool, vec![(29, 2, "cool"), (59, 1, "cool"), (89, 0, "cool")]);
        assert_eq!((g.active(&c).len(), g.cap(&c)), (0, None));
    }

    #[test]
    fn status_alone_is_hot_and_nan_headroom_is_neutral() {
        let (c, mut g) = (config(), Governor::default());
        assert_eq!(run(&mut g, &c, [(f32::NAN, 3); 6], ALL), vec![(4, 1, "status")]);
        assert_eq!(g.active(&c), [Step::Scale]);
        assert_eq!(run(&mut g, &c, [(f32::NAN, 0); 100], ALL), vec![]);
    }

    #[test]
    fn a_step_that_changes_nothing_takes_no_time() {
        // The rows are at their floor: 40 at once.
        let (c, mut g) = (config(), Governor::default());
        let changes = run(&mut g, &c, [(0.85, 0); 40], |step| step != Step::Scale);
        assert_eq!(changes, vec![(4, 2, "headroom"), (34, 3, "headroom")]);
        // The player's own limit is 30 and the rows are at the floor.
        let mut g = Governor::default();
        assert_eq!(run(&mut g, &c, [(0.85, 0); 100], |_| false), vec![(4, 3, "headroom")]);
    }

    /// The course of a player's race with every row of a 1200-row screen: 0.56
    /// at the start, 0.81 after five minutes, here with what a step takes off.
    #[test]
    fn a_warming_phone_settles_without_swinging() {
        let (c, mut g) = (config(), Governor::default());
        let (mut headroom, mut changes) = (0.56f32, Vec::new());
        for second in 0..1800 {
            let settles = [0.81, 0.72, 0.66, 0.6][g.level];
            headroom += (settles - headroom) / 100.;
            if let Some((level, _)) = g.sample(&c, 1., headroom, 0, ALL) {
                changes.push((second, level));
            }
        }
        assert_eq!(changes.iter().map(|c| c.1).collect::<Vec<_>>(), vec![1], "{changes:?} {headroom}");
    }
}
