//! Refresh-divisor frame pacing (F958 trace, docs/PERFORMANCE.md "Refresh
//! pacing").
//!
//! Under vsync (Fifo) a frame longer than one refresh period waits for the
//! next one, so on a fast display (a 120 Hz ProMotion panel, 144/165 Hz
//! monitors) 10-15 ms frames land on 8.3, 16.7 and 25 ms intervals: a
//! steady 60 looks smoother than an uneven 70-90 (F958, the owner's
//! MacBook). This module reads the display's refresh rate at run time
//! (winit's current monitor, read again each second, so a window moved to
//! another screen is followed; the Display on Android) and paces frames to
//! the highest rate R/n that divides the refresh evenly, is at least
//! [`MIN_HZ`] and that the measured frame time sustains with a margin:
//! 120 -> 60, 144 -> 72, 240 -> 120/80/60. Where none fits (a 60, 75 or
//! 100 Hz display, a frame too slow for R/2), frames run at plain vsync as
//! before; no rate below about 60 FPS is chosen for evenness. Moves are
//! held for seconds with separate margins up and down ([`Pacer`]), and a
//! rate that did not hold (plain vsync too) waits longer each time before
//! it is tried again.
//!
//! A fixed cap (Android `[video] refresh_hz`, the thermal governor; F378,
//! F935) still applies; the lower rate wins. wgpu gives no control of the
//! present time or a preferred frame rate (Metal's
//! `presentAfterMinimumDuration`, CADisplayLink's preferred frame rate
//! range), so the pace is a sleep at the end of the main schedule, the
//! mechanism the Android cap has used since F378; a ProMotion panel
//! follows the steady cadence.
//!
//! `[video] refresh_pacing = auto | on | off`: `auto` paces on macOS, iOS
//! and Android and leaves Windows and Linux at plain vsync (variable-refresh
//! monitors; the owner's 165 Hz PC runs 100+ FPS uncapped). Pacing applies
//! only to the vsync present modes (`fifo`, `auto_vsync`).
use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use std::time::{Duration, Instant};

/// The lowest paced rate: never below about 60 FPS for evenness (59.94 Hz
/// displays and their halves of 119.88 count as 60).
pub const MIN_HZ: f32 = 59.5;
/// From plain vsync: the mean frame interval times this fits the paced
/// period. Vsync rounds every frame up to whole refresh periods (and the
/// owner's Mac waits for drawables beyond its own work, Metal traces of 2026-11-26), so the mean
/// already overstates the frame and needs no further margin.
pub const ENGAGE: f32 = 1.0;
/// From plain vsync, also: a mean within this share of the paced period
/// whose frame work (90th percentile, without the drawable wait) times
/// [`SLOWER`] fits it. Such frames wait for the drawable queue, not their
/// own work, and pace better than vsync delivers them: owner Mac traces
/// of v0.1.1 (F1111), Istanbul at 120 Hz, the countdown and first race
/// seconds at vsync with an 18.6-19.5 ms mean, 6-7 ms of work and a 14 ms
/// drawable wait; the same rows paced at 60 delivered a 16.3 ms mean.
/// GPU-bound frames past it (25 ms at 120 Hz) stay at vsync.
pub const PRESENT_NEAR: f32 = 1.25;
/// Plain vsync keeps up while the mean frame is within this share of the
/// refresh period.
pub const KEEPS_UP: f32 = 1.1;
/// A pace is late when the 90th percentile frame time without the pacing
/// sleep exceeds its period by this share (about dynres's 18 ms at 60).
pub const OVERRUN: f32 = 1.1;
/// A slower pace is chosen when the 90th percentile times this fits it.
pub const SLOWER: f32 = 1.1;
/// A faster pace (or plain vsync) when the 90th percentile times this fits.
pub const FASTER: f32 = 1.25;
/// Seconds a move to a slower pace waits, and a move to a faster one.
pub const DOWN_SECONDS: u32 = 2;
pub const UP_SECONDS: u32 = 5;
/// Seconds before a rate (plain vsync included) that did not hold is tried
/// again; doubles for that rate each time up to [`MAX_BACKOFF_SECONDS`].
pub const BACKOFF_SECONDS: u32 = 20;
pub const MAX_BACKOFF_SECONDS: u32 = 160;
/// Measurement tolerance of a period comparison, ms.
const EPS_MS: f32 = 0.05;
/// Frames longer than this (loading, a pause) are left out.
const HITCH_MS: f32 = 250.;
/// An interval this long, ms, is a hitch: three periods at 60 FPS, more than
/// one missed refresh. Owner Mac traces of v0.1.1 (F1111): single frames of
/// 84-250 ms raised a second's mean past [`KEEPS_UP`] and, beside a second
/// a little over, sent 60 Hz pacing to plain vsync for 20-80 s.
pub const OUTLIER_MS: f32 = 50.;
/// At most this many hitches per second are left out of the mean, so a
/// steady slow frame (every frame long) still counts in full.
pub const OUTLIERS: usize = 2;
/// A paced frame whose swap-chain acquire waited longer than this, ms, got
/// ahead of the display: its queue of drawables was full.
pub const ANCHOR_MS: f32 = 1.0;
/// Frames after a re-anchor before the next one: the acquire read then
/// still belongs to frames queued before it (the render world runs a frame
/// behind the main one).
const ANCHOR_HOLD_FRAMES: u8 = 2;

/// The frame's own time, ms: the interval without the pacing sleep and
/// without the wait for a drawable, which is presentation, not work. Owner
/// Mac traces of 2026-11-27: that wait came back at 2-11 ms per frame while
/// main, render CPU and GPU were unchanged, and counted as work it dropped
/// 60 Hz pacing to plain vsync.
pub fn frame_work(interval_ms: f32, slept_ms: f32, acquire_ms: f32) -> f32 {
    (interval_ms - slept_ms - acquire_ms).max(0.)
}

/// Locks the pace deadline to the display. The pace is a timer of its own;
/// when its frames get ahead of the display (a catch-up after a late frame,
/// clock drift), the drawable queue fills and stays full, and every frame
/// then waits in acquire for most of a period. Moving the deadline later by
/// that wait drains the queue, so the paced frames land before the next
/// refresh again.
#[derive(Default)]
struct Anchor {
    hold: u8,
    /// Successive drawable waits beyond the queue noise floor.
    waits: u8,
    /// Re-anchors since the last report.
    count: u32,
}

impl Anchor {
    /// An isolated Metal stall (for example refreshing the sky probe)
    /// is not evidence that the drawable queue remains full. Require a
    /// wait on three successive frames before delaying the 60 Hz timer.
    fn sustained(&mut self, acquire: f32) -> f32 {
        if acquire > ANCHOR_MS {
            self.waits = self.waits.saturating_add(1);
        } else {
            self.waits = 0;
        }
        if self.waits >= 3 { acquire } else { 0. }
    }

    /// The deadline after `next` once the last frame waited `acquire_ms`.
    fn next(&mut self, next: Instant, acquire_ms: f32, period: Duration) -> Instant {
        if self.hold > 0 {
            self.hold -= 1;
            return next;
        }
        if acquire_ms <= ANCHOR_MS {
            return next;
        }
        self.hold = ANCHOR_HOLD_FRAMES;
        self.count += 1;
        next + Duration::from_secs_f32(acquire_ms / 1000.).min(period)
    }
}

/// `[video] refresh_pacing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// On for macOS, iOS and Android; off on Windows and Linux.
    #[default]
    Auto,
    On,
    Off,
}

impl Mode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "auto" => Ok(Self::Auto),
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            _ => Err("`refresh_pacing` is auto, on or off".into()),
        }
    }

    /// The settings-file value [`Mode::parse`] reads back.
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn enabled(self) -> bool {
        match self {
            Self::Auto => cfg!(any(target_os = "macos", target_os = "ios", target_os = "android")),
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// `[video] fps_limit`: the player's frame-rate cap (AUTHORED, owner
/// 2026-12-14: variable refresh, G-Sync and FreeSync, needs frames held a few
/// below the display's rate so they never wait for vsync). Off by default:
/// the frame rate is set by the present mode alone as before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Limit {
    #[default]
    Off,
    /// [`below_refresh`] of the display the window is on.
    BelowRefresh,
    /// A fixed number of frames per second.
    Hz(u32),
}

/// The fixed caps a player may set (the settings file takes any `LIMIT_HZ`).
pub const LIMIT_HZ: std::ops::RangeInclusive<u32> = 20..=1000;

impl Limit {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "off" => Ok(Self::Off),
            "below_refresh" => Ok(Self::BelowRefresh),
            n => n
                .parse::<u32>()
                .ok()
                .filter(|n| LIMIT_HZ.contains(n))
                .map(Self::Hz)
                .ok_or_else(|| "`fps_limit` is off, below_refresh or 20..1000".into()),
        }
    }

    /// The settings-file value [`Limit::parse`] reads back.
    pub fn key(self) -> String {
        match self {
            Self::Off => "off".into(),
            Self::BelowRefresh => "below_refresh".into(),
            Self::Hz(n) => n.to_string(),
        }
    }

    /// The cap for a display of `refresh_hz` (`None`: no cap, or the display
    /// rate is not known yet).
    pub fn hz(self, refresh_hz: Option<f32>) -> Option<f32> {
        match self {
            Self::Off => None,
            Self::BelowRefresh => refresh_hz.map(below_refresh),
            Self::Hz(n) => Some(n as f32),
        }
    }
}

/// What a phone's 60 Hz default gives way to for a rate `held` below 60: the
/// slowest display mode, from 60 Hz up, that shows every frame equally long (40
/// FPS: 80 or 120 Hz). `chosen` is `[video] refresh_hz`; 90 or 120 Hz and
/// System are the player's own and stay, as does 60 where no mode fits.
#[cfg_attr(not(target_os = "android"), allow(dead_code, reason = "Android's display only"))]
pub fn hint_hz(chosen: Option<f32>, held: Option<f32>, modes: &[f32]) -> Option<f32> {
    match (chosen, held) {
        (Some(default), Some(held)) if default == crate::settings::MOBILE_REFRESH_HZ && held < MIN_HZ => {
            let fitting = modes.iter().copied().filter(|m| *m >= MIN_HZ && divides(*m, held));
            fitting.reduce(f32::min).or(chosen)
        }
        _ => chosen,
    }
}

/// A display of `refresh_hz` shows frames at `hz` for equally many refreshes.
fn divides(refresh_hz: f32, hz: f32) -> bool {
    let n = refresh_hz / hz;
    n > 0.99 && (n - n.round()).abs() < 0.02
}

/// The rate below 60 that a phone holds for a limit of `hz`: the nearest one
/// whose frames are all equally long on its display. 40 on 90 Hz would be a mix
/// of two and three refreshes, so it becomes 45, and 30 on 60 Hz.
fn even_hz(hz: f32, refresh_hz: Option<f32>) -> f32 {
    match refresh_hz {
        Some(refresh) if hz < MIN_HZ => refresh / (refresh / hz).round().max(1.),
        _ => hz,
    }
}

/// The rates of the phone's display modes, empty where they are not known.
/// `GRID_DISPLAY_MODES=60,90` gives them for tests on a desktop.
pub fn phone_modes() -> &'static [f32] {
    static MODES: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    MODES.get_or_init(|| {
        #[cfg(target_os = "android")]
        let modes = crate::android::display_modes_hz();
        #[cfg(not(target_os = "android"))]
        let modes = crate::dev::var("GRID_DISPLAY_MODES")
            .ok()
            .map(|list| list.split(',').filter_map(|hz| hz.trim().parse().ok()).collect());
        modes.unwrap_or_default()
    })
}

/// The step between 30 and 60 FPS on a phone with these display modes: 40, or
/// 45 where only 90 Hz divides evenly, or none on a 60 Hz display.
pub fn between(modes: &[f32]) -> Option<u32> {
    if modes.is_empty() {
        return Some(40);
    }
    [40, 45].into_iter().find(|hz| modes.iter().any(|m| *m >= MIN_HZ && divides(*m, *hz as f32)))
}

/// A cap just below a variable-refresh display's rate: `hz - hz²/3600`
/// (60 -> 59, 144 -> 138, 165 -> 157.4, 240 -> 224). The margin grows with
/// the rate because the sleep's error is a larger share of a shorter period.
/// The formula is the one NVIDIA Reflex is reported to use for its
/// automatic cap (an interpretation, docs/VRR.md); at least 1 below.
pub fn below_refresh(hz: f32) -> f32 {
    (hz - (hz * hz / 3600.).max(1.)).max(1.)
}

/// The divisors `n` a display of `refresh_hz` offers, fastest first: 1
/// (plain vsync) and every `n` with `refresh_hz / n` at least [`MIN_HZ`].
pub fn divisors(refresh_hz: f32) -> impl Iterator<Item = u32> {
    (1..=8u32).filter(move |&n| n == 1 || refresh_hz / n as f32 >= MIN_HZ)
}

/// The pace decision, one call per second of frames.
///
/// A rate holds while the mean frame interval stays within [`KEEPS_UP`] of
/// its period and, when paced, the 90th percentile frame time without the
/// pacing sleep within [`OVERRUN`]. A rate that does not hold for
/// [`DOWN_SECONDS`] is left for the fastest slower rate the frame fits
/// (plain vsync when none does) and blocked for [`BACKOFF_SECONDS`],
/// doubling each time. On the owner's Mac (Metal traces of 2026-11-26) the frame's own work fits
/// 120 Hz but vsync still delivers a 15 ms mean, so once paced at 60 the
/// work alone would try 120 again every few seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pacer {
    refresh_hz: f32,
    /// The divisor in use; 1 is plain vsync.
    pub n: u32,
    late: u32,
    early: u32,
    /// Seconds each divisor stays blocked (index: divisor).
    blocked: [u32; 9],
    /// The block each divisor gets the next time it does not hold.
    block_len: [u32; 9],
    /// Focused MetalFX Temporal window with paired presentation available.
    protect_pair: bool,
}

impl Pacer {
    fn period(&self, n: u32) -> f32 {
        1000. * n as f32 / self.refresh_hz
    }

    /// `ms` fits a pace of divisor `n`.
    fn fits(&self, n: u32, ms: f32) -> bool {
        ms <= self.period(n) + EPS_MS
    }

    fn block(&mut self, n: u32) {
        let n = n as usize;
        self.block_len[n] = (self.block_len[n] * 2).clamp(BACKOFF_SECONDS, MAX_BACKOFF_SECONDS);
        self.blocked[n] = self.block_len[n];
    }

    fn open(&self, n: u32) -> bool {
        self.blocked[n as usize] == 0
    }

    /// One second at `refresh_hz`: `mean_ms` is the mean frame interval,
    /// `work_ms` the 90th percentile of [`frame_work`].
    /// Returns the divisor to pace with (1: plain vsync).
    pub fn second(&mut self, refresh_hz: f32, mean_ms: f32, work_ms: f32) -> u32 {
        if (refresh_hz - self.refresh_hz).abs() > 0.5 || self.n == 0 {
            // A new display (or the first second): plain vsync, measured anew.
            *self = Self { refresh_hz, n: 1, ..Self::default() };
            return 1;
        }
        for b in &mut self.blocked {
            *b = b.saturating_sub(1);
        }
        let n = self.n;
        // Losing a half-refresh target also stops scheduling Metal
        // drawables for the entire backoff. Keep the existing clock
        // through a marginal GPU stretch when CPU work still fits.
        let keep_pair = self.protect_pair && refresh_hz == 120. && n == 2
            && mean_ms < 20. && work_ms < 15.;
        let holds = keep_pair || (self.fits(n, mean_ms / KEEPS_UP) && (n == 1 || self.fits(n, work_ms / OVERRUN)));
        if !holds {
            self.early = 0;
            // At vsync a frame measures whole periods, so the mean is the
            // measure (or, near the pace, the frame's work: [`PRESENT_NEAR`]);
            // paced, the frame's own time without the sleep.
            let fits_slower = |m: u32| {
                if n == 1 {
                    self.fits(m, mean_ms * ENGAGE)
                        || (self.fits(m, mean_ms / PRESENT_NEAR) && self.fits(m, work_ms * SLOWER))
                } else {
                    self.fits(m, work_ms * SLOWER)
                }
            };
            let slower = divisors(refresh_hz).find(|&m| m > n && self.open(m) && fits_slower(m));
            // Frames slower than every even pace fall back to plain vsync.
            match slower.or((n > 1).then_some(1)) {
                Some(m) => {
                    self.late += 1;
                    if self.late >= DOWN_SECONDS {
                        self.late = 0;
                        self.block(n);
                        self.n = m;
                    }
                }
                None => self.late = 0,
            }
            return self.n;
        }
        self.late = 0;
        match divisors(refresh_hz).find(|&m| m < n && self.open(m) && self.fits(m, work_ms * FASTER)) {
            Some(m) => {
                self.early += 1;
                if self.early >= UP_SECONDS {
                    self.n = m;
                    self.early = 0;
                }
            }
            None => self.early = 0,
        }
        self.n
    }
}

/// The pacing state of one app (the race, the menu).
#[derive(Resource)]
pub struct RefreshPace {
    enabled: bool,
    /// The fixed cap (Android `refresh_hz` with the thermal cap).
    cap_hz: Option<f32>,
    /// The player's cap (`[video] fps_limit`).
    limit: Limit,
    /// A phone: rates below 60 are made even ([`even_hz`]).
    even: bool,
    /// The rate while nobody touches a paused race (rest_pace.rs).
    rest_hz: Option<f32>,
    pacer: Pacer,
    refresh_hz: Option<f32>,
    due: Option<Instant>,
    last: Option<Instant>,
    slept: Duration,
    /// [`frame_work`] of the last frame, ms.
    own_ms: f32,
    second: Option<Instant>,
    intervals: Vec<f32>,
    work: Vec<f32>,
    anchor: Anchor,
    sustained_waits: bool,
}

impl RefreshPace {
    pub fn new(mode: Mode, cap_hz: Option<f32>, limit: Limit) -> Self {
        Self {
            enabled: mode.enabled(),
            cap_hz,
            limit,
            even: crate::mobile::enabled(),
            rest_hz: None,
            pacer: Pacer::default(),
            refresh_hz: None,
            due: None,
            last: None,
            slept: Duration::ZERO,
            own_ms: 0.,
            second: None,
            intervals: Vec::with_capacity(256),
            work: Vec::with_capacity(256),
            anchor: Anchor::default(),
            sustained_waits: cfg!(target_os = "macos")
                && crate::dev::var("GRID_METAL_PACE_WAITS").as_deref() != Ok("0"),
        }
    }

    /// A fixed cap (`None`: none); the lower of it and the pace applies.
    /// Called by the Android frame cap (android_display.rs), and by heat
    /// protection's rehearsal on a desktop.
    pub fn set_cap(&mut self, hz: Option<f32>) {
        self.cap_hz = hz;
    }

    /// The resting rate, `None` once the player is back (rest_pace.rs).
    pub(crate) fn set_rest(&mut self, hz: Option<f32>) {
        self.rest_hz = hz;
    }

    /// Frames come slower than they could, at the resting rate.
    pub(crate) fn resting(&self) -> bool {
        self.rest_hz.is_some()
    }

    /// The player's cap; the Video screen changes it live (front_end.rs).
    pub fn set_limit(&mut self, limit: Limit) {
        if self.limit != limit {
            println!("refresh_pace limit={limit:?}");
            self.limit = limit;
        }
    }

    /// Pacing on or off (`[video] refresh_pacing`); the Video screen changes
    /// it live. Off drops a pace in force at once.
    pub fn set_mode(&mut self, mode: Mode) {
        let enabled = mode.enabled();
        if self.enabled != enabled {
            println!("refresh_pace mode={mode:?} enabled={enabled}");
            self.enabled = enabled;
            if !enabled {
                self.pacer = Pacer::default();
            }
        }
    }

    /// Pacing is on (`[video] refresh_pacing`, by platform for `auto`).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The rate frames are held to: the lowest of the cap, the player's
    /// limit, the resting rate and the pace, `None` at plain vsync.
    pub fn target_hz(&self) -> Option<f32> {
        let capped = [self.cap_hz, self.limit.hz(self.refresh_hz), self.rest_hz].into_iter().flatten().reduce(f32::min);
        let capped = capped.map(|hz| if self.even { even_hz(hz, self.refresh_hz) } else { hz });
        [capped, self.pace_hz()].into_iter().flatten().reduce(f32::min)
    }

    /// The fixed number of frames the player chose as the limit.
    pub fn chosen_hz(&self) -> Option<f32> {
        match self.limit {
            Limit::Hz(n) => Some(n as f32),
            _ => None,
        }
    }


    /// The most frames a second this display and the player's limit allow,
    /// `None` while neither is known.
    pub fn most_hz(&self) -> Option<f32> {
        [self.refresh_hz, self.limit.hz(self.refresh_hz)].into_iter().flatten().reduce(f32::min)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn paired_clock(&self) -> bool {
        self.enabled && self.pacer.n == 2 && self.refresh_hz == Some(120.)
            && self.target_hz() == Some(60.)
    }

    /// The rate below 60 that a phone holds because the player chose such a
    /// limit, and the last frame's own time on the processor, ms. Heat
    /// protection's caps do not count.
    pub fn phone_limit(&self) -> Option<(f32, f32)> {
        let chosen = self.chosen_hz().filter(|hz| *hz < MIN_HZ)?;
        Some((even_hz(chosen, self.refresh_hz), self.own_ms))
    }

    /// The paced rate, `None` at plain vsync.
    pub fn pace_hz(&self) -> Option<f32> {
        let n = self.pacer.n;
        if n > 1 { self.refresh_hz.map(|r| r / n as f32) } else { None }
    }
}

/// The refresh rate of the screen the window is on, `None` if unknown.
fn refresh_hz() -> Option<f32> {
    #[cfg(target_os = "android")]
    if let Some(hz) = crate::android::display_refresh_hz() {
        return Some(hz);
    }
    bevy::winit::WINIT_WINDOWS
        .try_with(|w| {
            let w = w.try_borrow().ok()?;
            // macOS can report no current monitor at window creation
            // (`Can't select current monitor`, F958 traces): the primary one.
            let window = w.windows.values().next()?;
            let monitor = window.current_monitor().or_else(|| window.primary_monitor())?;
            monitor.refresh_rate_millihertz().map(|m| m as f32 / 1000.)
        })
        .ok()
        .flatten()
        .filter(|hz| (20. ..=1000.).contains(hz))
}

/// The mean frame interval of a second without its isolated hitches: the
/// longest [`OUTLIERS`] intervals of [`OUTLIER_MS`] or more are left out.
/// Missed refreshes (one or two extra periods) still count, so a load that
/// slips regularly still does not hold its pace.
pub fn robust_mean(intervals: &[f32]) -> f32 {
    let mut top = [0f32; OUTLIERS];
    for &v in intervals {
        if v >= OUTLIER_MS && v > top[OUTLIERS - 1] {
            top[OUTLIERS - 1] = v;
            top.sort_by(|a, b| b.total_cmp(a));
        }
    }
    let dropped = top.iter().filter(|&&v| v > 0.).count();
    let sum = intervals.iter().sum::<f32>();
    if dropped >= intervals.len() {
        return sum / intervals.len().max(1) as f32;
    }
    (sum - top.iter().sum::<f32>()) / (intervals.len() - dropped) as f32
}

fn percentile(values: &mut [f32], p: f32) -> f32 {
    values.sort_by(f32::total_cmp);
    values[((values.len() - 1) as f32 * p).round() as usize]
}

/// Measures the frame, decides once a second and sleeps to the pace (`Last`,
/// on the main thread for winit's monitor).
pub(crate) fn pace(
    mut state: ResMut<RefreshPace>,
    windows: Query<&Window, With<PrimaryWindow>>,
    #[cfg(target_os = "macos")] cameras: Query<&crate::spatial::Spatial>,
    _main: NonSendMarker,
) {
    #[cfg(target_os = "macos")]
    {
        static PROTECT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        state.pacer.protect_pair = state.cap_hz.is_none() && state.limit == Limit::Off
            && windows.single().is_ok_and(|w| w.focused && matches!(w.present_mode, PresentMode::Fifo | PresentMode::AutoVsync))
            && cameras.single().is_ok_and(crate::spatial::Spatial::temporal_ready)
            && *PROTECT.get_or_init(|| cfg!(target_arch = "aarch64")
                && crate::dev::var("GRID_METAL_PAIRED_PRESENT").as_deref() != Ok("0")
                && crate::dev::var("GRID_METAL_HOLD_PAIR").as_deref() != Ok("0"));
    }
    let vsync = || {
        windows.iter().next().is_none_or(|w| {
            matches!(w.present_mode, PresentMode::Fifo | PresentMode::FifoRelaxed | PresentMode::AutoVsync)
        })
    };
    let sleep = state.frame(Instant::now(), crate::frame_split::last_acquire_ms(), refresh_hz, vsync);
    if !sleep.is_zero() {
        std::thread::sleep(sleep);
    }
}

impl RefreshPace {
    /// One frame ending at `now` whose drawable wait was `acquire` ms:
    /// measures it, decides once a second (`refresh` reads the display
    /// rate, `vsync` whether the present mode waits for it) and returns the
    /// sleep to the pace.
    fn frame(
        &mut self,
        now: Instant,
        acquire: f32,
        refresh: impl FnOnce() -> Option<f32>,
        vsync: impl FnOnce() -> bool,
    ) -> Duration {
        let state = self;
        // Resting frames tell nothing about the rate the race can hold: the
        // pace stays as it was for the player's return.
        if let Some(last) = state.last
            && state.rest_hz.is_none()
        {
            let interval = (now - last).as_secs_f32() * 1000.;
            if interval < HITCH_MS {
                state.intervals.push(interval);
                state.own_ms = frame_work(interval, state.slept.as_secs_f32() * 1000., acquire);
                state.work.push(state.own_ms);
            }
        }
        state.last = Some(now);
        let start = *state.second.get_or_insert(now);
        if now - start >= Duration::from_secs(1) {
            state.second = Some(now);
            if state.anchor.count > 0 {
                println!("refresh_pace anchors={} acquire_ms={acquire:.2} pace_hz={:?}", state.anchor.count, state.pace_hz());
                state.anchor.count = 0;
            }
            let refresh = refresh();
            if state.refresh_hz.is_none() && refresh.is_some() && state.limit == Limit::BelowRefresh {
                println!("refresh_pace limit_hz={:?}", state.limit.hz(refresh));
            }
            if refresh.map(f32::round) != state.refresh_hz.map(f32::round) {
                println!("refresh_pace display_hz={refresh:?} was={:?} enabled={}", state.refresh_hz, state.enabled);
            }
            state.refresh_hz = refresh;
            let vsync = vsync();
            let before = state.pace_hz();
            match refresh {
                Some(hz) if state.enabled && vsync && !state.intervals.is_empty() => {
                    let mean = robust_mean(&state.intervals);
                    let work = percentile(&mut state.work, 0.9);
                    state.pacer.second(hz, mean, work);
                    let after = state.pace_hz();
                    if after != before {
                        println!(
                            "refresh_pace display_hz={hz:.2} pace_hz={} mean_ms={mean:.2} work_p90_ms={work:.2} cap_hz={:?}",
                            after.map_or("vsync".into(), |p| format!("{p:.2}")),
                            state.cap_hz
                        );
                    }
                }
                _ if state.rest_hz.is_some() => {}
                _ => state.pacer = Pacer::default(),
            }
            state.intervals.clear();
            state.work.clear();
        }
        let Some(hz) = state.target_hz() else {
            state.anchor.waits = 0;
            state.due = None;
            state.slept = Duration::ZERO;
            return Duration::ZERO;
        };
        let period = Duration::from_secs_f32(1. / hz);
        let (sleep, next) = crate::render_scale::pace(now, state.due, period);
        state.slept = sleep;
        let correction = if state.sustained_waits && state.pace_hz() == Some(hz) && (59. ..=61.).contains(&hz) {
            state.anchor.sustained(acquire)
        } else {
            state.anchor.waits = 0;
            acquire
        };
        state.due = Some(state.anchor.next(next, correction, period));
        sleep
    }
}

/// Paces this app's frames (`mode` from `[video] refresh_pacing`, `cap_hz`
/// the fixed cap: Android's `refresh_hz`, `limit` the player's
/// `[video] fps_limit`).
pub fn install(app: &mut App, mode: Mode, cap_hz: Option<f32>, limit: Limit) {
    println!("refresh_pace mode={mode:?} enabled={} cap_hz={cap_hz:?} limit={limit:?}", mode.enabled());
    app.insert_resource(RefreshPace::new(mode, cap_hz, limit)).add_systems(Last, pace);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `seconds` of identical seconds and returns the paced rates.
    fn run(p: &mut Pacer, refresh: f32, seconds: u32, mean: f32, work: f32) -> f32 {
        for _ in 0..seconds {
            p.second(refresh, mean, work);
        }
        refresh / p.n as f32
    }

    #[test]
    fn forty_frames_get_a_display_rate_that_divides_evenly() {
        let hint = |chosen, held| hint_hz(chosen, held, &[60., 90., 120., 60.]);
        assert_eq!(hint(Some(60.), Some(40.)), Some(120.));
        assert_eq!(hint(Some(60.), Some(30.)), Some(60.));
        assert_eq!(hint(Some(60.), Some(45.)), Some(90.));
        // Back with the limit; the player's own rate and System stay.
        assert_eq!(hint(Some(60.), None), Some(60.));
        assert_eq!(hint(Some(60.), Some(60.)), Some(60.));
        assert_eq!(hint(Some(90.), Some(40.)), Some(90.));
        assert_eq!(hint(None, Some(40.)), None);
        // 80 Hz does it with a cooler display; 59.94 and 119.88 count as well.
        assert_eq!(hint_hz(Some(60.), Some(40.), &[59.94, 80., 119.88]), Some(80.));
        assert_eq!(hint_hz(Some(60.), Some(40.), &[59.94, 119.88]), Some(119.88));
        assert_eq!(hint_hz(Some(60.), Some(40.), &[60.]), Some(60.));
        assert_eq!(hint_hz(Some(60.), Some(40.), &[]), Some(60.));
    }

    #[test]
    fn a_phone_offers_and_holds_only_even_rates_below_60() {
        assert_eq!([&[][..], &[60., 120.], &[60., 90.], &[60.]].map(between), [Some(40), Some(40), Some(45), None]);
        let pace = |refresh, cap, limit| {
            let mut pace = RefreshPace { even: true, ..RefreshPace::new(Mode::Auto, cap, limit) };
            pace.refresh_hz = refresh;
            pace.target_hz().unwrap().round()
        };
        let forty = Limit::Hz(40);
        assert_eq!(pace(Some(120.), Some(60.), forty), 40.);
        assert_eq!(pace(Some(80.), Some(60.), forty), 40.);
        assert_eq!(pace(Some(90.), Some(90.), forty), 45., "the player asked for 90 Hz");
        assert_eq!(pace(Some(60.), Some(60.), forty), 30., "the phone ignored the hint");
        assert_eq!(pace(None, Some(60.), forty), 40.);
        assert_eq!(pace(Some(90.), Some(60.), Limit::Off), 60., "as before");
        // Heat protection's cap, and the lower of it and the player's.
        assert_eq!(pace(Some(120.), Some(40.), Limit::Off), 40.);
        assert_eq!(pace(Some(120.), Some(30.), forty), 30.);
        // At rest (rest_pace.rs) 30 under a limit of 40, on the same display
        // mode, and 40 again; the dynamic height goes on working for 40.
        let mut resting = RefreshPace { even: true, ..RefreshPace::new(Mode::Auto, Some(60.), forty) };
        resting.refresh_hz = Some(120.);
        resting.set_rest(Some(30.));
        assert_eq!((resting.target_hz(), resting.chosen_hz()), (Some(30.), Some(40.)));
        assert_eq!(resting.phone_limit().map(|(hz, _)| hz), Some(40.));
        resting.set_rest(None);
        assert_eq!(resting.target_hz(), Some(40.));
        // The rate that the dynamic height works for: the player's limit only.
        let limit = |refresh, limit| {
            let mut pace = RefreshPace { even: true, ..RefreshPace::new(Mode::Auto, Some(30.), limit) };
            pace.refresh_hz = refresh;
            pace.phone_limit().map(|(hz, _)| hz)
        };
        assert_eq!([Some(120.), Some(90.)].map(|hz| limit(hz, forty)), [Some(40.), Some(45.)]);
        assert_eq!([Limit::Off, Limit::BelowRefresh, Limit::Hz(60)].map(|l| limit(Some(120.), l)), [None; 3]);
        // A PC's limit is what it says.
        let mut pc = RefreshPace { even: false, ..RefreshPace::new(Mode::Off, None, forty) };
        pc.refresh_hz = Some(60.);
        assert_eq!(pc.target_hz(), Some(40.));
    }

    #[test]
    fn divisors_stay_at_or_above_60() {
        let d = |hz: f32| divisors(hz).collect::<Vec<_>>();
        assert_eq!(d(60.), [1]);
        assert_eq!(d(59.94), [1]);
        assert_eq!(d(75.), [1]);
        assert_eq!(d(100.), [1]);
        assert_eq!(d(119.88), [1, 2]);
        assert_eq!(d(120.), [1, 2]);
        assert_eq!(d(144.), [1, 2]);
        assert_eq!(d(165.), [1, 2]);
        assert_eq!(d(240.), [1, 2, 3, 4]);
    }

    /// The pace each display settles at for a steady frame of `ms`,
    /// starting from plain vsync, which rounds the frame up to whole
    /// periods.
    fn settle(refresh: f32, ms: f32) -> f32 {
        let mut p = Pacer::default();
        let period = 1000. / refresh;
        let vsync = (ms / period).ceil() * period;
        run(&mut p, refresh, 10, vsync, vsync);
        // Paced: the frame time without the sleep is the frame's own.
        let mean = if p.n == 1 { vsync } else { vsync.max(p.period(p.n)) };
        run(&mut p, refresh, 10, mean, ms)
    }

    #[test]
    fn the_highest_even_rate_the_frame_sustains() {
        // 120 Hz ProMotion: 10-16 ms frames pace to 60; 7 ms keep 120.
        assert_eq!(settle(120., 7.), 120.);
        assert_eq!(settle(120., 11.), 60.);
        assert_eq!(settle(120., 13.5), 60.);
        assert_eq!(settle(120., 15.5), 60.);
        // 144 Hz: 9-13 ms frames pace to 72.
        assert_eq!(settle(144., 10.), 72.);
        assert_eq!(settle(144., 13.), 72.);
        assert_eq!(settle(144., 5.), 144.);
        // 165 Hz: 9 ms to 82.5; the owner's PC-class 6 ms stays at 165.
        assert_eq!(settle(165., 9.), 82.5);
        assert_eq!(settle(165., 5.5), 165.);
        // 240 Hz: the fastest even rate that fits.
        assert_eq!(settle(240., 6.), 120.);
        assert_eq!(settle(240., 10.), 80.);
        assert_eq!(settle(240., 13.), 60.);
        // 60, 75 and 100 Hz: plain vsync whatever the frame (no 30 FPS cap).
        for refresh in [60., 75., 100.] {
            for ms in [5., 12., 20., 30.] {
                assert_eq!(settle(refresh, ms), refresh, "{refresh} Hz, {ms} ms");
            }
        }
        // Too slow for any even rate at or above 60: plain vsync.
        assert_eq!(settle(120., 17.5), 120.);
        assert_eq!(settle(144., 15.), 144.);
    }

    /// The owner's Mac (Metal traces of 2026-11-26): the frame's work fits 120 Hz, but
    /// vsync delivers a 15 ms mean. Pacing at 60 holds; 120 is retried
    /// after 20 s, then 40 s, not every few seconds.
    #[test]
    fn presentation_limited_vsync_paces_and_retries_back_off() {
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 3, 15.3, 15.3), 60.);
        assert_eq!(run(&mut p, 120., 23, 16.7, 6.), 60.);
        assert_eq!(run(&mut p, 120., 1, 16.7, 6.), 120.);
        assert_eq!(run(&mut p, 120., 2, 15.3, 15.3), 60.);
        assert_eq!(run(&mut p, 120., 43, 16.7, 6.), 60.);
        assert_eq!(run(&mut p, 120., 1, 16.7, 6.), 120.);
    }

    #[test]
    fn robust_mean_leaves_out_isolated_hitches_only() {
        let mut v = vec![16.7f32; 58];
        v.push(150.);
        assert!((robust_mean(&v) - 16.7).abs() < 1e-3);
        // Two hitches go, a third stays.
        v.extend([120., 90.]);
        let three = robust_mean(&v);
        assert!((three - (16.7 * 58. + 90.) / 59.).abs() < 1e-3, "{three}");
        // Missed refreshes (33 ms) are not hitches.
        let slips = [16.7, 33.3, 16.7, 33.3];
        assert!((robust_mean(&slips) - 25.).abs() < 1e-3);
        // Every frame long: still counted.
        assert!((robust_mean(&[60.; 16]) - 60.).abs() < 1e-3);
        assert!((robust_mean(&[80., 80.]) - 80.).abs() < 1e-3);
    }

    /// Drives the interactive pacing path ([`RefreshPace::frame`], as the
    /// `pace` system does each frame) on a simulated 120 Hz vsync display:
    /// each frame works `work(window)` ms, sleeps what the pacer returns
    /// and ends on the next refresh. Returns the paced rate after each
    /// one-second window.
    fn simulate(windows: usize, work: impl Fn(usize, usize) -> f32) -> Vec<Option<f32>> {
        let period = 1000. / 120.;
        let start = Instant::now();
        let mut p = RefreshPace::new(Mode::On, None, Limit::Off);
        let (mut t, mut sleep, mut window, mut frame) = (0f32, 0f32, 0usize, 0usize);
        let mut paced = Vec::new();
        while window < windows {
            let w = work(window, frame);
            t = ((t + sleep + w) / period - 1e-3).ceil() * period;
            let second = p.second;
            let now = start + Duration::from_secs_f32(t / 1000.);
            sleep = p.frame(now, 0., || Some(120.), || true).as_secs_f32() * 1000.;
            frame += 1;
            if second.is_some() && p.second != second {
                paced.push(p.pace_hz());
                window += 1;
                frame = 0;
            }
        }
        paced
    }

    /// Owner Mac traces of v0.1.1 (F1111): paced at 60 on 120 Hz, a second
    /// a little over (mean 18-19 ms) beside a second with one 113-209 ms
    /// frame dropped pacing to vsync for 20-80 s. Without its hitch that
    /// second holds 60; two seconds over in a row still leave it.
    #[test]
    fn one_hitch_beside_a_marginal_second_keeps_60() {
        // 11 ms frames; every fourth frame of window 8 takes 20 ms.
        let marginal = |frame: usize| if frame % 4 == 3 { 20. } else { 11. };
        let paced = simulate(14, |window, frame| match window {
            8 => marginal(frame),
            9 if frame == 30 => 150.,
            _ => 11.,
        });
        assert_eq!(paced[7], Some(60.), "{paced:?}");
        assert!(paced[8..].iter().all(|&p| p == Some(60.)), "{paced:?}");
        // The control: two marginal seconds in a row do leave 60.
        let paced = simulate(12, |window, frame| match window {
            8 | 9 => marginal(frame),
            _ => 11.,
        });
        assert_eq!(paced[7], Some(60.), "{paced:?}");
        assert_eq!(paced[9], None, "{paced:?}");
    }

    /// Owner Mac traces of v0.1.1 (F1111), Istanbul at 120 Hz: the countdown
    /// at vsync, 18.6 ms mean with 6.4 ms of work (the rest a drawable
    /// wait), paces at 60, where the same frames delivered 16.3 ms. A
    /// GPU-bound 25 ms frame stays at vsync, and a pace that does not hold
    /// still backs off.
    #[test]
    fn a_drawable_queue_at_vsync_paces_at_60() {
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 2, 18.6, 6.4), 120.);
        assert_eq!(run(&mut p, 120., 1, 18.6, 6.4), 60.);
        assert_eq!(run(&mut p, 120., 19, 16.3, 6.7), 60.);
        // Past the near band: the mean decides, as before.
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 20, 25., 5.), 120.);
        // Work that does not fit 60 with room stays at vsync.
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 20, 18.6, 15.5), 120.);
        // Paced but not holding (the GPU was the wait): back to vsync, and
        // 60 is tried again only after the back-off.
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 3, 18.6, 6.4), 60.);
        assert_eq!(run(&mut p, 120., 2, 19.5, 6.4), 120.);
        assert_eq!(run(&mut p, 120., 19, 18.6, 6.4), 120.);
        assert_eq!(run(&mut p, 120., 3, 18.6, 6.4), 60.);
    }

    #[test]
    fn frame_work_leaves_out_sleep_and_drawable_wait() {
        assert_eq!(frame_work(16.5, 6.5, 0.), 10.);
        assert_eq!(frame_work(25., 1., 10.), 14.);
        assert_eq!(frame_work(16.7, 10., 9.), 0.);
    }

    /// Owner Mac traces of 2026-11-27: paced at 60, the drawable wait came
    /// back at about 10 ms per frame with main, render CPU and GPU
    /// unchanged. Counted as work (24 ms), it dropped pacing to vsync;
    /// without it (14 ms) 60 holds.
    #[test]
    fn a_drawable_wait_does_not_leave_60() {
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 3, 15.3, 15.3), 60.);
        assert_eq!(run(&mut p, 120., 120, 16.9, frame_work(25., 1., 10.)), 60.);
        assert_eq!(run(&mut p, 120., 2, 16.9, 25. - 1.), 120.);
    }

    #[test]
    fn transient_drawable_wait_does_not_move_the_clock() {
        let mut a = Anchor::default();
        for wait in [7., 8., 0.1, 4., 0., 2., 4.] {
            assert_eq!(a.sustained(wait), 0.);
        }
        assert_eq!(a.sustained(6.), 6.);
        assert_eq!(a.sustained(3.), 3.);
        assert_eq!(a.sustained(ANCHOR_MS), 0.);
        assert_eq!(a.sustained(5.), 0.);
    }

    #[test]
    fn anchor_moves_the_deadline_once_per_full_queue() {
        let mut a = Anchor::default();
        let t = Instant::now();
        let period = Duration::from_secs_f32(1. / 60.);
        let ms = |d: Instant| (d - t).as_secs_f32() * 1000.;
        // No wait (or within ANCHOR_MS): the timer's own deadline.
        assert_eq!(a.next(t, 0.05, period), t);
        assert_eq!(a.next(t, ANCHOR_MS, period), t);
        // A full queue: later by the wait, then held while the frames
        // queued before it still report theirs.
        assert!((ms(a.next(t, 9., period)) - 9.).abs() < 0.01);
        assert_eq!(a.next(t, 9., period), t);
        assert_eq!(a.next(t, 9., period), t);
        // At most one period.
        assert!((ms(a.next(t, 40., period)) - 16.667).abs() < 0.01);
    }

    #[test]
    fn moves_wait_and_do_not_flip() {
        let mut p = Pacer::default();
        // One slow second does not engage; two do.
        p.second(120., 8.4, 8.4);
        assert_eq!(p.second(120., 12., 12.), 1);
        assert_eq!(p.second(120., 8.4, 8.4), 1);
        assert_eq!(p.second(120., 12., 12.), 1);
        assert_eq!(p.second(120., 12., 12.), 2);
        // Paced at 60, a 7.5 ms frame stays (7.5 x 1.25 > 8.33)...
        assert_eq!(run(&mut p, 120., 30, 16.7, 7.5), 60.);
        // ... 6 ms returns to 120 after five seconds, not before.
        assert_eq!(run(&mut p, 120., 4, 16.7, 6.), 60.);
        assert_eq!(run(&mut p, 120., 1, 16.7, 6.), 120.);
        // At 120 the frame measures one period and keeps up: no flip back.
        assert_eq!(run(&mut p, 120., 60, 8.4, 8.4), 120.);
    }

    #[test]
    fn a_pace_that_does_not_hold_backs_off() {
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 3, 12., 12.), 60.);
        // Frames grow past 60 (18.3 ms): back to vsync after two seconds.
        assert_eq!(run(&mut p, 120., 1, 20., 19.), 60.);
        assert_eq!(run(&mut p, 120., 1, 20., 19.), 120.);
        // Light again, but the back-off holds plain vsync for 20 s...
        assert_eq!(run(&mut p, 120., 19, 12., 12.), 120.);
        assert_eq!(run(&mut p, 120., 3, 12., 12.), 60.);
        // ... and twice as long after the next failure.
        assert_eq!(run(&mut p, 120., 2, 20., 19.), 120.);
        assert_eq!(run(&mut p, 120., 39, 12., 12.), 120.);
        assert_eq!(run(&mut p, 120., 3, 12., 12.), 60.);
    }

    #[test]
    fn a_new_display_starts_at_vsync() {
        let mut p = Pacer::default();
        assert_eq!(run(&mut p, 120., 3, 12., 12.), 60.);
        // Moved to a 60 Hz screen: plain vsync, nothing slower.
        assert_eq!(run(&mut p, 60., 10, 16.7, 12.), 60.);
        assert_eq!(p.n, 1);
        // And to a 144 Hz one: measured anew, then 72.
        assert_eq!(run(&mut p, 144., 1, 12., 12.), 144.);
        assert_eq!(run(&mut p, 144., 2, 11., 11.), 72.);
    }

    #[test]
    fn limit_parse_key_and_rate() {
        for v in ["off", "below_refresh", "20", "157", "1000"] {
            assert_eq!(Limit::parse(v).unwrap().key(), v);
        }
        assert!(Limit::parse("19").is_err() && Limit::parse("1001").is_err() && Limit::parse("on").is_err());
        assert_eq!(Limit::Off.hz(Some(165.)), None);
        assert_eq!(Limit::BelowRefresh.hz(None), None);
        assert_eq!(Limit::Hz(97).hz(None), Some(97.));
        let r = |hz: f32| below_refresh(hz);
        assert_eq!(r(60.), 59.);
        assert!((r(144.) - 138.24).abs() < 0.01 && (r(165.) - 157.44).abs() < 0.01 && r(240.) == 224.);
    }

    #[test]
    fn only_a_running_temporal_pair_tolerates_marginal_gpu_overruns() {
        let mut p = Pacer { refresh_hz: 120., n: 2, protect_pair: true, ..default() };
        for _ in 0..10 {
            assert_eq!(p.second(120., 19.5, 10.), 2);
        }
        for (rate, mean, work, protect) in [
            (120., 20., 10., true),
            (120., 19.5, 15., true),
            (120., 19.5, 10., false),
            (144., 19.5, 10., true),
        ] {
            let mut other = Pacer { refresh_hz: rate, protect_pair: protect, ..p };
            assert_eq!(other.second(rate, mean, work), 2);
            assert_eq!(other.second(rate, mean, work), 1);
        }
        // Do not start pacing a slow unpaced scene.
        p.n = 1;
        for _ in 0..4 {
            assert_eq!(p.second(120., 22., 10.), 1);
        }
    }

    #[test]
    fn paired_clock_follows_the_existing_half_refresh_pace() {
        let mut p = RefreshPace { even: false, ..RefreshPace::new(Mode::On, None, Limit::Off) };
        assert!(!p.paired_clock());
        p.refresh_hz = Some(120.);
        p.pacer.n = 2;
        assert!(p.paired_clock());
        p.pacer.n = 1;
        assert!(!p.paired_clock());
        p.pacer.n = 2;
        p.refresh_hz = Some(144.);
        assert!(!p.paired_clock());
        p.refresh_hz = Some(120.);
        p.set_limit(Limit::Hz(50));
        assert!(!p.paired_clock());
        p.set_limit(Limit::Off);
        p.set_mode(Mode::Off);
        assert!(!p.paired_clock());
    }

    /// The limit holds frames on a display with no pacing (the desktop
    /// default): a frame of 1 ms work at 165 Hz sleeps to about 97 Hz, and
    /// `below_refresh` takes the rate once the display is known.
    #[test]
    fn limit_sleeps_to_the_cap() {
        let mut p = RefreshPace::new(Mode::Off, None, Limit::Hz(97));
        let t0 = Instant::now();
        let mut now = t0;
        let mut frames = 0;
        while now - t0 < Duration::from_secs(3) {
            let sleep = p.frame(now, 0., || Some(165.), || true);
            now += sleep + Duration::from_millis(1);
            frames += 1;
        }
        let rate = frames as f32 / (now - t0).as_secs_f32();
        assert!((rate - 97.).abs() < 1., "{rate}");
        assert_eq!(p.pace_hz(), None);

        let mut p = RefreshPace { even: false, ..RefreshPace::new(Mode::Off, None, Limit::BelowRefresh) };
        let mut now = Instant::now();
        assert_eq!(p.frame(now, 0., || Some(165.), || false), Duration::ZERO);
        now += Duration::from_millis(1001);
        p.frame(now, 0., || Some(165.), || false);
        assert!((p.target_hz().unwrap() - 157.44).abs() < 0.01);
        p.set_limit(Limit::Off);
        assert_eq!(p.target_hz(), None);
        p.set_limit(Limit::Hz(30));
        p.cap_hz = Some(60.);
        assert_eq!(p.target_hz(), Some(30.));
    }

    /// The resting rate holds while it is set and leaves the pace alone.
    #[test]
    fn rest_keeps_the_pace_for_the_return() {
        let mut p = RefreshPace::new(Mode::On, None, Limit::Off);
        let mut now = Instant::now();
        let mut run = |p: &mut RefreshPace, seconds: f32| {
            let (start, mut frames) = (now, 0);
            while (now - start).as_secs_f32() < seconds {
                // Too slow for 120 Hz, easily fast enough for 60.
                now += Duration::from_millis(11);
                now += p.frame(now, 0., || Some(120.), || true);
                frames += 1;
            }
            frames as f32 / (now - start).as_secs_f32()
        };
        run(&mut p, 6.);
        assert_eq!(p.pace_hz(), Some(60.));
        p.set_rest(Some(30.));
        assert!((run(&mut p, 5.) - 30.).abs() < 0.5);
        assert_eq!(p.pace_hz(), Some(60.));
        p.set_rest(None);
        assert!((run(&mut p, 4.) - 60.).abs() < 1.);
    }

    #[test]
    fn mode_parse_and_platform_default() {
        assert_eq!(Mode::parse("auto"), Ok(Mode::Auto));
        assert_eq!(Mode::parse("on"), Ok(Mode::On));
        assert_eq!(Mode::parse("off"), Ok(Mode::Off));
        assert!(Mode::parse("120").is_err());
        assert!(Mode::On.enabled() && !Mode::Off.enabled());
        assert_eq!(Mode::Auto.enabled(), cfg!(any(target_os = "macos", target_os = "ios", target_os = "android")));
    }
}
