//! Drives the original OSD scene (`osd_scene`) from the HUD values
//! (`race_hud::HudView`): texts of the text nodes and the times of the
//! scene's animations (docs/RACE_HUD.md "Original look").
//!
//! [D] node and range names: `big_lap_number`, `pos_total`, `gear` ranges
//! `R N 0..9`, `light_revs` `on/off`, `mph_kmh` `mph/kmh`, `outer_face`
//! `8/10/12`, the position pills `normal/player/first`, the groups' `on`
//! slide-in, the layout's aspect ranges (`%1.2f` cut to three characters,
//! grid.exe 0x8D5CB0; no range for other aspects keeps the default layout).
//! [I] value to time: speed and odometer digits at digit/6 s (the atlas
//! steps of `speedo_N` and `odo_NN`), pedals and damage over `start` 0..1,
//! the needle over its 3.333 s sweep, the red zone over `redzone` `start`.
use crate::corner_light::CornerLight;
use crate::osd_scene::Osd;
use crate::race_hud::HudView;
use bevy::prelude::*;

const LAYOUT: &str = "implementation_osd/osd_layout=layout";
const GROUPS: [&str; 4] = [
    "implementation_osd/osd_left=left",
    "implementation_osd/osd_right=right",
    "implementation_osd/osd_top=top",
    "implementation_osd/osd_bottom=bottom",
];

/// Layout units per aspect unit: `anim_right` X is 0 at the 16:9 range and
/// -52.82 at the 16:10 range [D], 52.82 / (16/9 - 16/10).
pub const LAYOUT_SLOPE: f32 = 52.82 / (16. / 9. - 1.6);

/// The layout range the original plays for a screen aspect (`%1.2f`, first
/// three characters): 1.78 -> "1.7".
pub fn aspect_range(aspect: f32) -> String {
    format!("{aspect:1.2}").chars().take(3).collect()
}

/// The speedometer's digits, with leading zeros: the original shows "000" at
/// rest and "062" at 62 mph [O].
pub fn digits(value: u32) -> [u32; 3] {
    let v = value.min(999);
    [v / 100, v / 10 % 10, v % 10]
}

/// Needle blur (0x69CFC0 [D]): a smoothed needle value follows the needle
/// by 0.4 of the difference each update; the up blur is 30 times the needle's
/// lead over it, the down blur 30 times its lag, each 0 below 0.01 and 1
/// above 0.99. The original updates once a frame; the port applies the 0.4
/// per 1/30 s (AUTHORED rate), so the blur does not depend on the frame rate.
/// Returns the (up, down) blur fractions.
pub fn needle_blur(smoothed: &mut f32, needle: f32, dt: f32) -> (f32, f32) {
    let follow = 1. - 0.6_f32.powf(dt.max(0.) * 30.);
    *smoothed += follow * (needle - *smoothed);
    let lead = 30. * (needle - *smoothed);
    let clamp = |v: f32| if v < 0.01 { 0. } else if v > 0.99 { 1. } else { v };
    (clamp(lead), clamp(-lead))
}

/// Fraction of the `redzone` animation for a red zone from `red` rpm on a
/// dial up to `scale` (0x8EFEF0 [D]): 2 (1 - red / scale) + 0.1. The mask's
/// green rises over 135 degrees from 12 o'clock, and the end shows first, so
/// this puts the edge at `red` on the 240 degree sweep to a few degrees.
pub fn red_zone_time(red: f32, scale: f32) -> f32 {
    ((1. - red / scale) * 2. + 0.1).clamp(0., 1.)
}

#[derive(Default)]
pub struct Driver {
    aspect: Option<String>,
    faces: Option<f32>,
    lights: [Option<bool>; 2],
    mph: Option<bool>,
    countdown: Option<String>,
    wrong_way: bool,
    /// The split pills last reported (`osd_splits`).
    splits: String,
    /// The needle blur's smoothed needle (`needle_blur`).
    blur: f32,
    /// Split pills flipped in (`playerN`), kept up while they flip out.
    pills: [bool; 4],
    /// The split pills beside them on show.
    tags: [bool; 4],
    /// The penalty pill last shown (`PenaltyPill::serial`).
    penalty: Option<u32>,
    /// The drift start hint.
    hint: DriftHint,
    /// The brake light's flash timer (s).
    brake_flash: f32,
    /// The brake light is flashing (severity above `startflashSeverity`).
    brake_flashing: bool,
    /// The lap-time stacker's children and their saved y (`STACKER`).
    stack_rest: Option<Vec<(String, f32)>>,
    /// The layout last applied, for the `osd_stack` report.
    stack: Vec<&'static str>,
}

pub fn drive(
    view: Res<HudView>,
    osd: Option<ResMut<Osd>>,
    advice: Option<Res<crate::speed_advice::SpeedAdvice>>,
    fade: Option<Res<crate::transition::Fade>>,
    mut driver: Local<Driver>,
) {
    let Some(mut osd) = osd else {
        return;
    };
    // The aspect ratio layout (held at the range start, as the original).
    if let Some(aspect) = osd.aspect() {
        let range = aspect_range(aspect);
        if driver.aspect.as_ref() != Some(&range) {
            if osd.has_range(LAYOUT, &range) {
                osd.hold(LAYOUT, &range);
            } else {
                osd.seek(LAYOUT, 0.);
            }
            driver.aspect = Some(range);
        }
    }
    // Wider than 16:9 (a 20:9 phone): the original has no range and keeps
    // the 16:9 layout; the port continues the layout's own slope so the
    // groups stay near the edges (AUTHORED).
    let wide = osd.aspect().map_or(0., |a| (a - 16. / 9.).max(0.)) * LAYOUT_SLOPE;
    osd.offset("anim_left", Vec3::new(-wide, 0., 0.));
    osd.offset("anim_right", Vec3::new(wide, 0., 0.));
    osd.show(LAYOUT, !view.hidden);
    let Some(dt) = view.clock.delta else {
        return;
    };
    for g in GROUPS {
        osd.play_once(g, "on");
    }
    osd.show("object/lap_time=lap_time", view.show_lap);
    osd.show("object/position_main=position", view.show_position);
    osd.show("object/dial_main=dial", view.show_dials);
    osd.show("object/minimap_main=minimap", view.show_minimap);
    // Unported groups stay off.
    for node in [
        "object/pc_chat_whole=pc_chat",
        "offers_group",
        "object/boost=boost",
    ] {
        osd.show(node, false);
    }
    for i in 1..=7 {
        for kind in ["driver_id", "driver_id_team", "driver_id_wrongway"] {
            osd.show(&format!("object/{kind}=driver_id_{i:02}"), false);
        }
    }
    lap_group(&view, &mut osd, &mut driver);
    penalty_pill(&view, &mut osd, &mut driver);
    // The loading screen covers the HUD's first frames.
    let shown = !view.hidden && !fade.is_some_and(|f| f.loading);
    drift_message(&view, &mut osd, &mut driver.hint, shown, dt);
    position_group(&view, &mut osd, &mut driver);
    dial(&view, &mut osd, &mut driver, dt);
    let (severity, known) = advice.map_or((0., false), |a| (a.severity, a.known()));
    brake_light(severity, view.corner_light, known, &mut osd, &mut driver, dt);
    // Central message box: the countdown number, then GO.
    if driver.countdown != view.countdown {
        if view.countdown.is_some() {
            osd.play("messagebox_anim", "expand");
        }
        driver.countdown = view.countdown.clone();
    }
    osd.show("object/messagebox=counter", view.countdown.is_some());
    osd.set_text("number_text", view.countdown.as_deref().unwrap_or(""));
    osd.set_text("message_text", "");
    // Wrong way: the pill's helper slides in and out.
    if driver.wrong_way != view.wrong_way {
        osd.play("anim_helper", if view.wrong_way { "in" } else { "out" });
        driver.wrong_way = view.wrong_way;
    }
    osd.show("object/wrong_way_pill=wrong_way", view.wrong_way);
    // The minimap flag: in while the player is inside an active yellow
    // flag's zone, out otherwise (0x6BA460; green and chequered have none).
    osd.play_once("object/flag=flag", if view.yellow_flag { "in" } else { "out" });
}

const BRAKE_LIGHT: &str = "brake_light";

/// The minimap's excessive-speed brake light (0x6BA460, `speed_advice`):
/// the severity seeks its animation, and the light flashes above
/// `startflashSeverity`.
fn brake_light(severity: f32, light: CornerLight, known: bool, osd: &mut Osd, driver: &mut Driver, dt: f32) {
    let duration = osd.duration(BRAKE_LIGHT);
    osd.seek(BRAKE_LIGHT, severity * duration);
    let on = brake_light_on(severity, light, known, &mut driver.brake_flash, dt);
    osd.show(BRAKE_LIGHT, on);
    let flashing = severity > crate::speed_advice::START_FLASH_SEVERITY;
    if flashing && !driver.brake_flashing {
        println!("osd_brake flashing=true severity={severity:.2}");
    }
    driver.brake_flashing = flashing;
}

/// The original's rule, unless the switch has another light or none.
pub(crate) fn brake_light_on(severity: f32, light: CornerLight, known: bool, timer: &mut f32, dt: f32) -> bool {
    crate::speed_advice::flash(severity, timer, dt) && light.keeps_original(known)
}

const DRIFT_MESSAGE: &str = "object/drift_message=drift_message";

/// The drift start hint's clock.
#[derive(Default)]
struct DriftHint {
    /// The attempt whose start was handled (`HudClock::segment`).
    segment: Option<u64>,
    /// Seconds since the hint appeared, while it is up.
    age: Option<f32>,
}

impl DriftHint {
    /// The seconds it stays fully shown (0x6B6DA0's argument at 0x6BD480).
    const HOLD: f32 = 5.;

    /// One live frame. The hint starts with the first shown HUD frame of an
    /// attempt, if no drift has scored yet. Returns whether it starts now.
    fn advance(&mut self, segment: u64, shown: bool, undrifted: bool, dt: f32) -> bool {
        if shown && self.segment != Some(segment) {
            self.segment = Some(segment);
            self.age = undrifted.then_some(0.);
            return undrifted;
        }
        self.age = self.age.map(|age| age + dt).filter(|&age| age < Self::HOLD + 2.);
        false
    }

    /// One second in, the hold, one second out (0x6A8470, rate 1 per s).
    fn alpha(&self) -> f32 {
        self.age.map_or(0., |age| age.min(Self::HOLD + 2. - age).clamp(0., 1.))
    }
}

/// The handbrake hint at the start of a drift event (0x6BD480 posts it with
/// the HUD's start in the drift formats while the player has no drift [D]).
/// 0x6A87E0 sets the text, stretches the pill to it by seeking the
/// element's animation to the text's share of its box, and 0x6A8470 fades
/// the text and the three pill pieces [D].
fn drift_message(view: &HudView, osd: &mut Osd, hint: &mut DriftHint, shown: bool, dt: f32) {
    if hint.advance(view.clock.segment, shown, view.undrifted, dt)
        && let Some(id) = osd.find(DRIFT_MESSAGE, "message_text")
    {
        let text = view.label("osd_drift_handbrake");
        osd.set_text(&id, &text);
        let fill = osd.text_fill(&id).unwrap_or(1.);
        osd.seek(DRIFT_MESSAGE, fill * osd.duration(DRIFT_MESSAGE));
        // Reported for the interactive window check (hud_window_check.py).
        println!("osd_drift_hint segment={} fill={fill:.3} text={text}", view.clock.segment);
    }
    let alpha = hint.alpha();
    osd.show(DRIFT_MESSAGE, hint.age.is_some());
    for piece in ["message_text", "message_pill_middle", "message_pill_left", "message_pill_right"] {
        if hint.age.is_some()
            && let Some(id) = osd.find(DRIFT_MESSAGE, piece)
        {
            osd.fade(&id, alpha);
        }
    }
}

const PENALTY: &str = "object/penalty_pill=penalty";

/// The touge penalty pill (0x6B3380 binds it; 0x64E1E0 shows it for the
/// player when a penalty is counted [D]). 0x6B3500 / 0x6B3630 set the header
/// to `osd_minor` / `osd_major` and the text to "+%d" of the seconds, show
/// the pill and play the `small` / `big` range from its start; the range's
/// end hides it again (anim flags 3) [D].
fn penalty_pill(view: &HudView, osd: &mut Osd, driver: &mut Driver) {
    if let Some(p) = view.penalty
        && driver.penalty != Some(p.serial)
    {
        driver.penalty = Some(p.serial);
        if let Some(id) = osd.find(PENALTY, "header_text") {
            osd.set_text(&id, &view.label(if p.major { "osd_major" } else { "osd_minor" }));
        }
        if let Some(id) = osd.find(PENALTY, "penalty_text") {
            osd.set_text(&id, &penalty_text(p.seconds));
        }
        osd.play(PENALTY, if p.major { "big" } else { "small" });
        // Reported for the interactive window check (hud_window_check.py).
        println!("osd_penalty serial={} major={} text={}", p.serial, p.major, penalty_text(p.seconds));
    }
    if view.penalty.is_none() {
        driver.penalty = None;
    }
    let up = driver.penalty.is_some() && !osd.finished(PENALTY);
    osd.show(PENALTY, up);
}

/// The pill's text: "+%d" of the seconds, truncated (0x6B3500).
pub fn penalty_text(seconds: f32) -> String {
    format!("+{}", seconds as i32)
}

/// The lap-time stacker node (`lap_time_stacker.stacker`, 0xCED5A8) [D].
const STACKER: &str = "lap_time_stacker";

/// What a group of the lap-time stacker shows: the elements the layouts
/// bind to a slot's `*_group`, `*_title` and `*_time` nodes (0x6B3760) [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// The lap counter (`big_lap_*`, element +0x218).
    Laps,
    /// The race time, titled `osd_time` (element +0x2A0: activate 0x6B3840,
    /// update 0x6B38C0).
    RaceTime,
    /// The time-limited race's remaining time, titled `osd_time` (element
    /// +0x570: activate 0x6B40A0, update 0x6B4110), in hours:minutes
    /// rounded up (0x69DF40), or minutes:seconds with `minutes` (its mode
    /// +0x94 is 4, drift freestyle).
    Remaining { minutes: bool },
    /// The current lap time (element +0x340).
    LapTime,
    /// The best lap, titled `osd_best` (element +0x400: activate 0x6B3E80,
    /// update 0x6B89C0); with `popup` (its +0xA0 = 1) the row shows for
    /// [`BEST_POPUP`] s after each faster lap, else it stays up.
    Best { popup: bool },
}

/// The event's competition format as the lap-time layouts tell them apart
/// (F, `[+0x7C4]+0x5C`, docs/DISCIPLINES.md 1.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LapFormat {
    /// F 0 single race, F 1 demolition.
    #[default]
    Race,
    /// F 2 drift battle, F 3 drift grand prix.
    Drift,
    /// F 4 drift freestyle.
    DriftFreestyle,
    /// F 5 pro touge.
    Touge,
    /// F 6 midnight touge.
    Midnight,
}

/// The groups the lap-time stacker shows, top down, and their elements, for
/// an offline event (T 2, written by 0x611F30 through 0x582BF0 for every
/// offline race) [D]. The layout (0x6BC3E0 -> 0x6BB0C0, once) hides every
/// group (0x6B2D80) and appends these:
/// - F 0/1 (0x6B7D10): with a time limit (provider slot 9, 0x80E5E0: the
///   time-limited race type 3) the remaining time and the best lap in the
///   lap slot; else the lap counter, race time, lap time and best lap;
/// - F 2/3 (0x6B7BF0): the lap counter; F 4 the remaining time
///   (minutes:seconds) with a time limit, else nothing;
/// - F 5 (0x6B8400): the lap counter and race time; F 6 the race time
///   (the port runs midnight touge as a plain race, so it has no variant).
///
/// [I] the lap and best rows are dropped when byte `[+0x7C8]+0x655` is
/// set; its meaning was not traced and the port takes it as 0.
pub fn lap_layout(format: LapFormat, time_limited: bool) -> &'static [(&'static str, Element)] {
    use Element::*;
    match (format, time_limited) {
        (LapFormat::Race, true) => &[("race_group", Remaining { minutes: false }), ("lap_group", Best { popup: true })],
        (LapFormat::Race, false) => &[
            ("main_group", Laps),
            ("race_group", RaceTime),
            ("lap_group", LapTime),
            ("best_group", Best { popup: true }),
        ],
        (LapFormat::Drift, _) => &[("main_group", Laps)],
        (LapFormat::DriftFreestyle, true) => &[("race_group", Remaining { minutes: true })],
        (LapFormat::DriftFreestyle, false) => &[],
        (LapFormat::Touge, _) => &[("main_group", Laps), ("race_group", RaceTime)],
        (LapFormat::Midnight, _) => &[("race_group", RaceTime)],
    }
}

/// The stacker's re-flow (build 0x8D3730, reset 0x8D35D0, append 0x8D3670)
/// [D]: the children sorted by saved y, top first; each child's gap is the
/// distance to the next one below, and the last reuses the gap above it. The
/// cursor starts at the top child's y; each appended child moves to the
/// cursor, which drops by that child's gap. Only y moves; the others keep
/// their saved y. Returns the new y of each of `rest`.
pub fn reflow(rest: &[(String, f32)], appended: &[&str]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..rest.len()).collect();
    order.sort_by(|&a, &b| rest[b].1.total_cmp(&rest[a].1));
    let mut gap = vec![0.; rest.len()];
    for w in order.windows(2) {
        gap[w[0]] = rest[w[0]].1 - rest[w[1]].1;
    }
    if let [.., before, last] = order[..] {
        gap[last] = gap[before];
    }
    let mut y: Vec<f32> = rest.iter().map(|r| r.1).collect();
    let mut cursor = order.first().map_or(0., |&i| rest[i].1);
    for name in appended {
        if let Some(i) = rest.iter().position(|r| r.0 == *name) {
            y[i] = cursor;
            cursor -= gap[i];
        }
    }
    y
}

/// Whole hours and minutes of a time, minutes rounded up when seconds are
/// left (carrying into the hours), "%02u:%02u" (0x69DF40 with the getters
/// 0x9085C0, 0x9085F0, 0x908640) [D].
pub fn hours_minutes(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    let (mut h, mut m) = (s / 3600, s / 60 % 60);
    if !s.is_multiple_of(60) {
        m += 1;
        if m == 60 {
            m = 0;
            h += 1;
        }
    }
    format!("{h:02}:{m:02}")
}

/// Minutes and seconds of a time, "%02u:%02u" (0x69DF90) [D].
pub fn minutes_seconds(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    format!("{:02}:{:02}", s / 60 % 60, s % 60)
}

/// How long a popup best row stays up after a faster lap (0xCED5C8) [D].
pub const BEST_POPUP: f32 = 5.;

/// The popup best-lap row (0x6B89C0) [D]: a best lap faster than the one
/// last shown (the first counts) shows the row for [`BEST_POPUP`] s; the
/// row is hidden before the first best lap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BestRow {
    shown: Option<f64>,
    timer: f32,
}

impl BestRow {
    /// Advances by `dt` and returns whether the row is up.
    pub fn update(&mut self, best: Option<f64>, dt: f32) -> bool {
        match (best, self.shown) {
            (None, _) => *self = Self::default(),
            (Some(b), Some(s)) if b >= s => {}
            (Some(b), _) => {
                self.shown = Some(b);
                self.timer = BEST_POPUP + dt;
            }
        }
        self.timer = (self.timer - dt).max(0.);
        self.timer > 0.
    }
}

fn lap_group(view: &HudView, osd: &mut Osd, driver: &mut Driver) {
    let up = |id: &'static str| view.label(id).to_uppercase();
    let info = &view.lap;
    // The original's OSD timers read mm:ss.hh (race_hud::osd_clock); the
    // empty placeholder is AUTHORED.
    let time = |t: Option<f64>| t.map_or_else(|| "--:--.--".into(), crate::race_hud::osd_clock);
    let layout = lap_layout(view.stack.format, view.stack.remaining.is_some());
    // Hide every group, then lay out the appended ones top down.
    if driver.stack_rest.as_ref().is_none_or(Vec::is_empty) {
        driver.stack_rest = Some(osd.children(STACKER).into_iter().filter_map(|c| osd.rest(&c).map(|r| (c, r.y))).collect());
    }
    let rest = driver.stack_rest.as_deref().unwrap_or_default();
    let names: Vec<&'static str> = layout.iter().map(|l| l.0).collect();
    for ((name, at), y) in rest.iter().zip(reflow(rest, &names)) {
        osd.offset(name, Vec3::new(0., y - at, 0.));
        osd.show(name, false);
    }
    if driver.stack != names {
        // Reported for the interactive window check (hud_window_check.py).
        println!("osd_stack groups={}", names.join(","));
        driver.stack = names;
    }
    let mut lap_pill = false;
    for &(group, element) in layout {
        let slot = group.trim_end_matches("_group");
        let (title, value) = (format!("{slot}_title"), format!("{slot}_time"));
        let on = match element {
            Element::Laps => {
                let (title, number, total) = main_counter(info, view.run);
                osd.set_text("big_lap_title", &up(title));
                osd.set_text("big_lap_number", &number.to_string());
                osd.set_text("big_lap_slash", if total.is_some() { "/" } else { "" });
                osd.set_text("big_lap_total", &total.map_or(String::new(), |t| t.to_string()));
                true
            }
            Element::RaceTime => {
                osd.set_text(&title, &up("osd_time"));
                osd.set_text(&value, &time(info.race));
                info.race.is_some()
            }
            Element::Remaining { minutes } => {
                let left = view.stack.remaining.unwrap_or(0.);
                osd.set_text(&title, &up("osd_time"));
                osd.set_text(&value, &if minutes { minutes_seconds(left) } else { hours_minutes(left) });
                true
            }
            Element::LapTime => {
                osd.set_text(&title, &up("osd_laptime"));
                osd.set_text(&value, &time(info.current));
                lap_pill = slot == "lap";
                true
            }
            Element::Best { popup } => {
                osd.set_text(&title, &up("osd_best"));
                osd.set_text(&value, &time(info.best));
                !popup || view.best_popup
            }
        };
        osd.show(group, on);
    }
    // Record pill: the lap time's pill (0x6B3AF0 binds `lap_record` and
    // `pb_wr_lap_text` for the lap time element; 0x6B7A90 writes `osd_wr` for
    // a world record, else `osd_pb`, and plays "on", 0x6B2D00 "off" [D]). The
    // other two record pills are not bound by the original's code. In
    // dial2.pssg the pill's text node is `multiplier_text!0`, found under the
    // pill.
    if let Some(id) = osd.find("object/pb_wr=lap_record", "multiplier_text") {
        osd.set_text(&id, &up(if view.world_record { "osd_wr" } else { "osd_pb" }));
    }
    osd.play_once("object/pb_wr=lap_record", if view.new_best && lap_pill { "on" } else { "off" });
    for record in ["object/pb_wr=best__record", "object/pb_wr=race_record"] {
        osd.play_once(record, "off");
    }
}

/// The main group's title, number and total: the lap, or a Pro Touge's run
/// (`osd_run`, "RUN 1/2" [O, the recorded Pro Touge of docs/TOUGE.md]).
pub(crate) fn main_counter(info: &crate::race_hud::LapInfo, run: Option<usize>) -> (&'static str, u32, Option<u32>) {
    match run {
        Some(run) => ("osd_run", run as u32 + 1, Some(2)),
        None => ("osd_lap", info.lap, info.total),
    }
}

fn position_group(view: &HudView, osd: &mut Osd, driver: &mut Driver) {
    let Some((pos, total, rows)) = &view.position else {
        return;
    };
    // `osd_splits` reports each change of the shown pills (the interactive
    // window check, tools/hud_window_check.py).
    let report = if rows.iter().any(|r| row_tag(view.splits, r)) {
        rows.iter().map(|r| format!("{}:{}", r.position, r.time)).collect::<Vec<_>>().join(",")
    } else {
        String::new()
    };
    if driver.splits != report {
        println!("osd_splits shown={} rows={report}", if report.is_empty() { 0 } else { rows.len() });
        driver.splits = report;
    }
    osd.set_text("pos_number", &pos.to_string());
    osd.set_text("pos_slash", "/");
    osd.set_text("pos_total", &total.to_string());
    // Name pills: player1 is the top pill (its node stands highest in dial2
    // [V]) and the rows fill them in place order (0x6A6970 [D]). They stay up
    // for the whole race [O, docs/RACE_HUD.md]; only the time beside them
    // comes and goes.
    for pill in 1..=4usize {
        let row = rows.get(pill - 1);
        let player = format!("player{pill}");
        // `playerN` `in` turns the pill from -90 to 0 to +90 degrees about X;
        // the original's rest pose is the range's middle (0x6A7180 selects
        // `in` and seeks to 0.5 [D]). The pill flips in over the first half
        // and out over the second [I].
        let Some(r) = row else {
            if driver.pills[pill - 1] {
                osd.play_part_once(&player, "in", 0.5, 1.);
                if osd.finished(&player) {
                    driver.pills[pill - 1] = false;
                }
            }
            osd.show(&player, driver.pills[pill - 1]);
            continue;
        };
        osd.show(&player, true);
        driver.pills[pill - 1] = true;
        osd.play_part_once(&player, "in", 0., 0.5);
        // Both pills colour themselves through their attach animation's ranges (0x69F4E0,
        // 0x69F560). The split pill's ranges fade its alpha in from 0 (0.55 normal, 0.9 player,
        // 0.8 leader), so it plays its range and rests at the end [I].
        let state = pill_state(r);
        osd.hold(&format!("object/position_pill={pill}"), state);
        let tag = format!("object/position_split={pill}");
        let timed = row_tag(view.splits, r);
        osd.show(&tag, timed);
        if timed && !driver.tags[pill - 1] {
            // Again from the ranges' starts: they are the fade in.
            osd.play(&format!("splittime{pill}"), "in");
            osd.play(&tag, state);
        } else if timed {
            osd.play_once(&tag, state);
        }
        driver.tags[pill - 1] = timed;
        let owner = format!("object/position_pill={pill}");
        if let Some(id) = osd.find(&owner, "name") {
            osd.set_text(&id, &r.name);
        }
        if let Some(id) = osd.find(&owner, "position") {
            osd.set_text(&id, &r.position.to_string());
        }
        if let Some(id) = osd.find(&tag, "split") {
            osd.set_text(&id, &r.time);
        }
    }
}

/// The colour range of a row's pills. The leader's colour wins for a leading
/// player [O].
fn pill_state(row: &crate::race_hud::Split) -> &'static str {
    match (row.position, row.player) {
        (1, _) => "first",
        (_, true) => "player",
        _ => "normal",
    }
}

/// Whether a row's split pill shows: during the split display, and beside a
/// touge car with a penalty.
fn row_tag(splits: bool, row: &crate::race_hud::Split) -> bool {
    splits || !row.time.is_empty()
}

fn dial(view: &HudView, osd: &mut Osd, driver: &mut Driver, dt: f32) {
    let Some(g) = view.gauge else {
        return;
    };
    // Face for the display range, needle over the 240 degree sweep. The
    // original plays the face's range (0x8EFEF0): the dial has scrolled to
    // the face at the range's end, and still shows the larger one at its start.
    if driver.faces != Some(g.scale) {
        let face = format!("{}", (g.scale / 1000.).round() as u32);
        if let Some(end) = osd.range_end("outer_face", &face) {
            osd.seek("outer_face", end);
        }
        driver.faces = Some(g.scale);
    }
    let sweep = osd.duration("needle");
    let needle = (g.rpm / g.scale).clamp(0., 1.);
    osd.seek("needle", needle * sweep);
    let (up, down) = needle_blur(&mut driver.blur, needle, dt);
    for (anim, blur) in [("needle_blur_up", up), ("needle_blur_down", down)] {
        osd.seek(anim, blur * osd.duration(anim));
    }
    osd.seek("redzone", red_zone_time(g.red, g.scale) * osd.duration("redzone"));
    for (i, (anim, on)) in [("light_gear", g.gear_light), ("light_revs", g.rev_light)].into_iter().enumerate() {
        if driver.lights[i] != Some(on) {
            // A seek to the end or the start (0x8F06F5, 0x8F0745 [D]): the
            // `off` range played through would end at the lit key.
            osd.seek(anim, if on { osd.duration(anim) } else { 0. });
            driver.lights[i] = Some(on);
        }
    }
    // Gear digit, speed digits, unit and odometer.
    osd.hold("gear", if view.gear.len() == 1 { &view.gear } else { "9" });
    for (i, d) in digits(view.speed.round().max(0.) as u32).into_iter().enumerate() {
        osd.seek(&format!("speedo_{}", i + 1), d as f32 / 6.);
    }
    if driver.mph != Some(view.mph) {
        osd.hold("mph_kmh", if view.mph { "mph" } else { "kmh" });
        driver.mph = Some(view.mph);
    }
    let distance = if view.mph { view.odometer / 1609.344 } else { view.odometer / 1000. };
    // Seven odometer drums: six whole units and the red tenths [I].
    let tenths = (distance * 10.).floor().max(0.) as u64 % 10_000_000;
    for i in 0..7u32 {
        let digit = (tenths / 10u64.pow(6 - i)) % 10;
        osd.seek(&format!("odo_{:02}", i + 1), digit as f32 / 6.);
    }
    let start = |osd: &Osd, anim: &str| osd.range_start(anim, "start").zip(osd.range_end(anim, "start"));
    for (anim, value) in [("object/dial_pressure=accelerate", view.throttle), ("object/dial_pressure=brake", view.brake)] {
        if let Some((a, b)) = start(osd, anim) {
            osd.seek(anim, a + (b - a) * value.clamp(0., 1.));
        }
    }
    for (anim, stage) in DAMAGE.iter().zip(view.damage) {
        osd.seek(anim, stage);
    }
}

/// The animations of `object/dial_damage` in the order of the icon values
/// [D: the name table at 0xE4EDBC]: at time 0 the icon is clear, then it
/// turns from yellow to red at 1 s.
const DAMAGE: [&str; 8] = ["engine", "gears", "steering", "suspension", "wheel_3", "wheel_4", "wheel_1", "wheel_2"];

/// Per-track minimap camera values: database.bin `track` columns
/// `minimap_zoom`, `minimap_dist_behind` and `minimap_dist_above` [D], which
/// the HUD's 0x6BA460 reads and hands to the minimap (0x6C0F80 queues them,
/// 0x6A38E0 stores them on the minimap camera).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    /// Scales the ribbon width and the icon sizes; the camera ignores it.
    pub zoom: f32,
    /// Eye distance behind the car along its flat heading.
    pub behind: f32,
    /// Eye height above the map plane.
    pub above: f32,
}

impl Default for MapView {
    /// The minimap's built-in values (0x6C0680 [D]), for a route the
    /// database has no track row for.
    fn default() -> Self {
        Self { zoom: 500., behind: 116., above: 110. }
    }
}

/// Field of view in degrees (0x6C0680 field +0x24 = 60, set on the minimap
/// camera before 0x6B28A0 draws [D value]; [I] vertical, square target).
const MAP_FOV: f32 = 60.;
/// Height of the camera's target above the map plane (field +0x2c [D]).
const MAP_TARGET_HEIGHT: f32 = 10.;
/// Ribbon half-width per zoom unit (field +0x30 [D]): 0x6B1610 places each
/// route node's two vertices at node ± side · 0.03 · zoom, at height 0.
const MAP_TRACK_WIDTH: f32 = 0.03;
/// Near and far planes of `minimap_root` (0x6AB8D0 [D]).
const MAP_NEAR: f32 = 0.1;
const MAP_FAR: f32 = 10_000.;
/// Track ribbon colour 0xEFD2D2D2 (ARGB, field +0x34 [D]). The original
/// blends it by its alpha into a cleared target, colour and alpha alike, and
/// blends that target over the frame by its alpha: the colour arrives times
/// the alpha and the alpha squared.
const MAP_TRACK_RGB: f32 = 210. / 255. * MAP_TRACK_ALPHA;
const MAP_TRACK_ALPHA: f32 = 239. / 255.;
/// Colour of the start line, 0xFF212121 (field +0x40 [D]).
const MAP_MARK_RGB: f32 = 33. / 255.;
/// Half sizes per zoom unit of the start line across and along the track
/// (fields +0x54 and +0x58), of the player's marker (+0x44) and of the
/// opponents' (+0x48) [D]: each is a quad from -1 to 1 (0x6A4940, 0x6A40E0).
const MAP_MARK: Vec2 = Vec2::new(0.0742, 0.0099);
const MAP_PLAYER: f32 = 0.13;
const MAP_OPPONENT: f32 = 0.1513;
/// Sides of the polygon the ribbon is cut to, to draw no more than the mask
/// can show (AUTHORED).
const RING_SIDES: usize = 64;

/// The small map's line: the points of the route's `progress_track.xml`,
/// closed for a circuit (0x909EF0 builds the route object whose nodes the
/// ribbon 0x6B1610 walks [D]). The racing line the AI follows swings across
/// the road and is not it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MapLine {
    road: MapRoad,
    marks: Vec<MapMark>,
}

/// The line as the ribbon needs it in every frame: what depends on the route
/// alone.
#[derive(Clone, Debug, Default, PartialEq)]
struct MapRoad {
    /// Per point its place and the unit vector across the line, in world x
    /// and z: the route's flat normal between its neighbours.
    points: Vec<(Vec2, Vec2)>,
    open: bool,
    /// Per [`ROAD_STRETCH`] segments the circle around their points.
    stretches: Vec<(Vec2, f32)>,
}

/// Segments of the line that are ruled out together when the map does not
/// show them (AUTHORED).
const ROAD_STRETCH: usize = 16;

impl MapRoad {
    fn new(points: &[[f32; 3]], open: bool) -> Self {
        let n = points.len();
        let flat = |p: [f32; 3]| Vec2::new(p[0], p[2]);
        let points: Vec<_> = (0..n)
            .map(|i| {
                let prev = if i > 0 { i - 1 } else if open { 0 } else { n - 1 };
                let next = if i + 1 < n { i + 1 } else if open { n - 1 } else { 0 };
                let d = (flat(points[next]) - flat(points[prev])).normalize_or_zero();
                (flat(points[i]), Vec2::new(-d.y, d.x))
            })
            .collect();
        let mut road = Self { points, open, stretches: Vec::new() };
        road.stretches = (0..road.segments())
            .step_by(ROAD_STRETCH)
            .map(|first| {
                let at = |i: usize| road.points[i % n].0;
                let ends = first..=(first + ROAD_STRETCH).min(road.segments());
                let (lo, hi) = ends.clone().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), i| (lo.min(at(i)), hi.max(at(i))));
                let centre = (lo + hi) / 2.;
                (centre, ends.map(|i| at(i).distance(centre)).fold(0., f32::max))
            })
            .collect();
        road
    }

    fn segments(&self) -> usize {
        match self.points.len() {
            0 | 1 => 0,
            n => n - usize::from(self.open),
        }
    }

    /// The stretches of which the map camera may see something: not wholly
    /// behind it and not wholly beside its square picture. A metre and a
    /// thousandth on the safe side, so that no triangle [`map_quads`] would
    /// draw is missing.
    fn seen(&self, half_width: f32, cam: (Mat4, Mat4)) -> impl Iterator<Item = std::ops::Range<usize>> {
        let slope = cam.1.x_axis.x;
        let length = slope.hypot(1.);
        self.stretches.iter().enumerate().filter_map(move |(k, &(centre, radius))| {
            let v = cam.0.transform_point3(Vec3::new(centre.x, 0., centre.y));
            let reach = (radius + half_width.abs()) * 1.001 + 1.;
            let beside = (v.x.abs().max(v.y.abs()) * slope + v.z) / length;
            let first = k * ROAD_STRETCH;
            (v.z < reach && beside < reach).then(|| first..(first + ROAD_STRETCH).min(self.segments()))
        })
    }
}

/// A start or finish line on the map: its middle and the unit vector across
/// the track, in world x and z.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MapMark {
    at: Vec2,
    side: Vec2,
}

impl MapLine {
    /// The line and its marks (0x6A4D10 [D]): a circuit's start line, or the
    /// start and the finish of a run. Both directions of a run show the same.
    pub fn from_progress(progress: &grid_formats::progress::Progress) -> Self {
        use grid_formats::progress::{SplitKind, TrackKind};
        let points: Vec<_> = progress.points.iter().map(|p| p.position).collect();
        let open = progress.kind == TrackKind::PointToPoint;
        let gate = |kind| {
            let split = progress.routes.first()?.splits.iter().find(|s| s.kind == kind)?;
            let gate = progress.gates.get(split.gate)?;
            let flat = |p: [f32; 3]| Vec2::new(p[0], p[2]);
            Self::mark(&points, open, (flat(gate.left) + flat(gate.right)) / 2.)
        };
        let kinds: &[SplitKind] = if open { &[SplitKind::Start, SplitKind::Finish] } else { &[SplitKind::Finish] };
        let marks = kinds.iter().filter_map(|&k| gate(k)).collect();
        Self { road: MapRoad::new(&points, open), marks }
    }

    /// The mark where the line passes nearest to a gate's middle.
    fn mark(points: &[[f32; 3]], open: bool, gate: Vec2) -> Option<MapMark> {
        let n = points.len();
        let flat = |i: usize| Vec2::new(points[i % n][0], points[i % n][2]);
        (0..if open { n.saturating_sub(1) } else { n })
            .filter_map(|i| {
                let (a, d) = (flat(i), flat(i + 1) - flat(i));
                let along = d.try_normalize()?;
                let at = a + d * ((gate - a).dot(d) / d.length_squared()).clamp(0., 1.);
                Some(MapMark { at, side: Vec2::new(-along.y, along.x) })
            })
            .min_by(|a, b| a.at.distance_squared(gate).total_cmp(&b.at.distance_squared(gate)))
    }
}

/// The `track_model` row of `route` (`tracks/<folder>/<file>/<route>`),
/// else the first row of its venue.
pub fn track_model<'a>(db: &'a grid_formats::database::Database, route: &str) -> Option<grid_formats::database::Row<'a>> {
    let models = db.table("track_model")?;
    let route = route.replace('\\', "/").to_ascii_lowercase();
    let venue = route.rsplit_once('/').map_or(route.as_str(), |(v, _)| v);
    let key = |m: &grid_formats::database::Row<'_>| -> Option<(String, String)> {
        let venue = format!("tracks/{}/{}", m.text("folder_string")?, m.text("file_string")?).to_ascii_lowercase();
        Some((format!("{venue}/{}", m.text("route_string")?.to_ascii_lowercase()), venue))
    };
    models
        .rows()
        .find(|m| key(m).is_some_and(|(r, _)| r == route))
        .or_else(|| models.rows().find(|m| key(m).is_some_and(|(_, v)| v == venue)))
}

impl MapView {
    /// The values of `route`'s track (`tracks/<folder>/<file>/<route>`):
    /// the `track_model` row of that route, else any row of its venue, then
    /// that row's `track`.
    pub fn from_database(db: &grid_formats::database::Database, route: &str) -> Option<Self> {
        let tracks = db.table("track")?;
        let model = track_model(db, route)?;
        let track = tracks.rows().find(|t| t.int("id") == model.int("track_id"))?;
        Some(Self {
            zoom: track.float("minimap_zoom")?,
            behind: track.float("minimap_dist_behind")?,
            above: track.float("minimap_dist_above")?,
        })
    }

    /// [`Self::from_database`] from the installation at `root`, else the
    /// built-in values.
    pub fn load(root: &std::path::Path, route: &str) -> Self {
        grid_tools::read_database(root).ok()
            .and_then(|db| Self::from_database(&db, route))
            .unwrap_or_default()
    }

    /// The minimap camera of a car at `pos` heading `forward` (0x6B28A0
    /// [D]): the eye `behind` back along the flat heading at height `above`,
    /// looking at the point `MAP_TARGET_HEIGHT` above the car, world up. The
    /// heights are absolute: the camera, like the ribbon, ignores the car's
    /// and the route's elevation. Returns (view, projection).
    pub fn camera(&self, pos: Vec3, forward: Vec3) -> Option<(Mat4, Mat4)> {
        let f = Vec3::new(forward.x, 0., forward.z).try_normalize()?;
        let ground = Vec3::new(pos.x, 0., pos.z);
        let eye = ground - f * self.behind + Vec3::Y * self.above;
        let view = Mat4::look_at_rh(eye, ground + Vec3::Y * MAP_TARGET_HEIGHT, Vec3::Y);
        Some((view, Mat4::perspective_rh(MAP_FOV.to_radians(), 1., MAP_NEAR, MAP_FAR)))
    }
}

/// A map-plane point (world x, z at height 0) seen by the minimap camera:
/// view-space position, or `None` before the near or behind the far plane (a
/// wreck taken off the track stands far away).
fn map_view_point(view: Mat4, p: [f32; 3]) -> Option<Vec3> {
    let v = view.transform_point3(Vec3::new(p[0], 0., p[2]));
    (-MAP_FAR..=-MAP_NEAR).contains(&v.z).then_some(v)
}

/// A view-space point on the minimap target, in the mask's local space: the
/// target's square spans the ring's square (NDC ±1 = ±radius).
fn map_target(projection: Mat4, v: Vec3, centre: Vec2, radius: f32) -> Vec2 {
    let clip = projection * v.extend(1.);
    centre + Vec2::new(clip.x, clip.y) / clip.w * radius
}

/// Sutherland-Hodgman: the part of `poly` on the side of `inside`, with
/// `cut` giving the crossing point of an edge. It replaces `out`, so that a
/// caller that clips thousands of triangles a frame keeps two buffers.
fn clip_polygon<T: Copy>(poly: &[T], out: &mut Vec<T>, inside: impl Fn(T) -> bool, cut: impl Fn(T, T) -> T) {
    out.clear();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        match (inside(a), inside(b)) {
            (true, true) => out.push(b),
            (true, false) => out.push(cut(a, b)),
            (false, true) => out.extend([cut(a, b), b]),
            (false, false) => {}
        }
    }
}

/// The track ribbon the minimap camera sees, in the mask's local space and
/// cut to the ring: the route at height 0, `half_width` either side of each
/// point (0x6B1610 [D]; the original's nodes carry their own side vectors,
/// here the route's flat normal), closed unless `open`.
fn map_ribbon(road: &MapRoad, half_width: f32, cam: (Mat4, Mat4), centre: Vec2, radius: f32) -> grid_formats::osd::Mesh {
    let sides = |i: usize| {
        let (p, across) = road.points[i % road.points.len()];
        let s = across * half_width;
        [p + s, p - s].map(|p| cam.0.transform_point3(Vec3::new(p.x, 0., p.y)))
    };
    let quads = road.seen(half_width, cam).flat_map(|stretch| {
        let mut last = sides(stretch.start);
        stretch.map(move |i| {
            let next = sides(i + 1);
            (std::mem::replace(&mut last, next), next)
        })
    });
    map_quads(quads, cam.1, centre, radius)
}

/// The start and finish lines of the map, as [`map_ribbon`].
fn map_marks(marks: &[MapMark], zoom: f32, cam: (Mat4, Mat4), centre: Vec2, radius: f32) -> grid_formats::osd::Mesh {
    let quads = marks.iter().map(|m| {
        let (across, along) = (m.side * MAP_MARK.x * zoom, m.side.perp() * MAP_MARK.y * zoom);
        let edge = |p: Vec2| [p + across, p - across].map(|p| cam.0.transform_point3(Vec3::new(p.x, 0., p.y)));
        (edge(m.at + along), edge(m.at - along))
    });
    map_quads(quads, cam.1, centre, radius)
}

/// Quads between two edges in the map camera's space, on the mask: cut to
/// the ring, with the mask texture's coordinates.
fn map_quads(quads: impl Iterator<Item = ([Vec3; 2], [Vec3; 2])>, projection: Mat4, centre: Vec2, radius: f32) -> grid_formats::osd::Mesh {
    let mut m = grid_formats::osd::Mesh::default();
    let ring: Vec<Vec2> = (0..RING_SIDES)
        .map(|k| centre + Vec2::from_angle(k as f32 * std::f32::consts::TAU / RING_SIDES as f32) * radius)
        .collect();
    // Inside every side of the ring polygon: no cut needed.
    let safe = radius * (std::f32::consts::PI / RING_SIDES as f32).cos();
    let mut near: Vec<Vec3> = Vec::with_capacity(8);
    let (mut poly, mut cut): (Vec<Vec2>, Vec<Vec2>) = (Vec::with_capacity(16), Vec::with_capacity(16));
    for ([l0, r0], [l1, r1]) in quads {
        for tri in [[l0, r0, r1], [l0, r1, l1]] {
            if tri.iter().all(|v| v.z > -MAP_NEAR) {
                continue;
            }
            clip_polygon(&tri, &mut near, |v| v.z <= -MAP_NEAR, |a, b| a.lerp(b, (-MAP_NEAR - a.z) / (b.z - a.z)));
            poly.clear();
            poly.extend(near.iter().map(|v| map_target(projection, *v, centre, radius)));
            let lo = poly.iter().fold(Vec2::INFINITY, |a, p| a.min(*p));
            let hi = poly.iter().fold(Vec2::NEG_INFINITY, |a, p| a.max(*p));
            if hi.x < centre.x - radius || lo.x > centre.x + radius || hi.y < centre.y - radius || lo.y > centre.y + radius {
                continue;
            }
            if poly.iter().any(|p| p.distance(centre) > safe) {
                for k in 0..RING_SIDES {
                    let (a, b) = (ring[k], ring[(k + 1) % RING_SIDES]);
                    let edge = b - a;
                    let side = |p: Vec2| edge.perp_dot(p - a);
                    clip_polygon(&poly, &mut cut, |p| side(p) >= 0., |p, q| p.lerp(q, side(p) / (side(p) - side(q))));
                    std::mem::swap(&mut poly, &mut cut);
                    if poly.len() < 3 {
                        break;
                    }
                }
            }
            // The u16 index range bounds one ribbon (AUTHORED guard).
            if poly.len() < 3 || m.positions.len() + poly.len() > u16::MAX as usize {
                continue;
            }
            let base = m.positions.len() as u16;
            for p in &poly {
                m.positions.push([p.x, p.y, 0.]);
                m.normals.push([0., 0., 1.]);
                let at = (*p - centre) / (2. * radius);
                m.uvs.push([0.5 + at.x, 0.5 - at.y]);
            }
            for k in 1..poly.len() as u16 - 1 {
                m.indices.extend([base, base + k, base + k + 1]);
            }
        }
    }
    m
}

/// How much of a marker the mask leaves at `distance` ring radii from its
/// centre: a smooth step through the values of `minimap_mask`'s alpha
/// (AUTHORED fit; the marker fades as a whole, by its middle).
fn mask_fade(distance: f32) -> f32 {
    let t = ((0.94 - distance) / 0.24).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A car's marker: its node, its own material (it fades by itself at the
/// rim) and that material's alpha as last set and as in the scene.
struct Marker {
    entity: Entity,
    material: Option<(Handle<crate::osd_scene::OsdMaterial>, f32, f32)>,
}

/// A part of the map that is built anew each frame, with its streamed asset
/// (F854).
struct MapPart {
    entity: Entity,
    mesh: Handle<Mesh>,
    soup: crate::mesh_stream::SoupMesh,
}

/// The minimap's parts: the ribbon, the start line and one marker per car.
#[derive(Default)]
pub struct Minimap {
    done: bool,
    markers: Vec<Marker>,
    /// The mask's centre and ring radius in its local space.
    ring: Option<(Vec2, f32)>,
    /// The ribbon and the start line on it.
    parts: Vec<MapPart>,
    /// The markers' saved depth in the mask's space.
    depth: f32,
}

/// Depth step between minimap markers, toward the OSD camera (AUTHORED, scene
/// units): a few float steps at the camera's distance of about 3,300 units,
/// and 12 cars span 0.024, a tenth of the route ribbon's 0.2 offset.
const MARKER_STEP: f32 = 0.002;
/// Depth of the ribbon behind the markers in the mask's space, and of the
/// start line before it (AUTHORED).
const RIBBON_DEPTH: f32 = 0.2;
const MARK_STEP: f32 = 0.05;

/// Where a part of the map standing at `t` in the mask's space is sorted, in
/// its own space: at the ring's centre by its own depth. The panel is tilted
/// against the camera, so a part sorted by its own middle came before or
/// behind another by where on the map it was, not by its depth: on some
/// bends the ribbon covered the player's arrow.
fn map_sort_centre(t: &Transform, ring: Vec2) -> Vec3 {
    t.compute_affine().inverse().transform_point3(ring.extend(t.translation.z))
}

/// Draws the original minimap (0x6B28A0 [D]): the route ribbon, the start
/// line (not in drift events) and the cars as the minimap camera sees them
/// from behind and above the player, heading up. The markers have a size in
/// the world and face the camera (0x6AB520, 0x6AB1A0). The original draws
/// all of it into a target and lays that over the frame through the mask's
/// texture and its `alphaScaler` (0x69DA30); here each part passes the mask
/// by itself.
#[allow(clippy::too_many_arguments)]
pub fn minimap(
    mut commands: Commands,
    driving: Res<crate::Driving>,
    osd: Option<Res<Osd>>,
    view: Option<Res<MapView>>,
    line: Option<Res<MapLine>>,
    drift: Option<Res<crate::drift_event::DriftEvent>>,
    mut state: Local<Minimap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::osd_scene::OsdMaterial>>,
    mut looks: Query<&mut crate::osd_scene::OsdDraw>,
    mut transforms: Query<&mut Transform>,
    globals: Query<&GlobalTransform>,
    stream: Option<Res<crate::mesh_stream::MeshStream>>,
) {
    // The arenas have no AI line and a placeholder for the route's points.
    let (Some(osd), Some(line), true) = (osd, line, driving.reset_line.is_some()) else {
        return;
    };
    let (Some(mask), Some(bounds)) = (osd.entity("track_mask"), osd.bounds("track_mask")) else {
        return;
    };
    let view = view.map(|v| *v).unwrap_or_default();
    let cars = driving.opponents.as_ref().map_or(1, |o| o.race_cars());
    if !state.done {
        state.done = true;
        let centre = Vec2::new(bounds[0] + bounds[3], bounds[1] + bounds[4]) / 2.;
        let radius = (bounds[3] - bounds[0]).min(bounds[4] - bounds[1]) / 2.;
        state.ring = Some((centre, radius));
        // The mask's own look: its texture hides the rim, its alpha scales all.
        let shown = looks.get(mask).ok().and_then(|look| materials.get(&look.material)).cloned();
        let strength = shown.as_ref().map_or(1., |m| m.alpha());
        commands.entity(mask).remove::<crate::osd_scene::OsdDraw>();
        for (rgb, alpha) in [(MAP_TRACK_RGB, MAP_TRACK_ALPHA * MAP_TRACK_ALPHA), (MAP_MARK_RGB, 1.)] {
            let mesh = meshes.add(crate::osd_scene::mesh(&grid_formats::osd::Mesh::default()));
            let material = match &shown {
                Some(m) => m.masked_colour(Vec3::splat(rgb), alpha),
                None => osd.colour_material(Vec3::splat(rgb), alpha),
            };
            let mut look = crate::osd_scene::OsdDraw::new(mesh.clone(), materials.add(material));
            look.group = crate::hud_layout::Group::Minimap;
            let entity = commands.spawn((look, Transform::from_xyz(0., 0., RIBBON_DEPTH), ChildOf(mask))).id();
            state.parts.push(MapPart { entity, mesh, soup: default() });
        }
        let player = osd.entity("player");
        let opponent = osd.entity("opponent");
        if let Some(Ok(t)) = opponent.or(player).map(|e| transforms.get(e)) {
            state.depth = t.translation.z;
        }
        let mut entities = vec![player.unwrap_or(Entity::PLACEHOLDER)];
        if let Some(o) = opponent {
            entities.push(o);
            if let (Ok(look), Ok(t)) = (looks.get(o), transforms.get(o)) {
                for _ in 2..cars {
                    entities.push(commands.spawn((look.clone(), *t, ChildOf(mask))).id());
                }
            }
        }
        for (car, entity) in entities.into_iter().enumerate() {
            let node = if car == 0 { player } else { opponent };
            let look = node.and_then(|e| looks.get(e).ok()).cloned();
            let own = look.and_then(|mut look| {
                let material = materials.get(&look.material)?.clone();
                let alpha = material.alpha() * strength;
                look.material = materials.add(material);
                let handle = look.material.clone();
                commands.entity(entity).insert(look);
                Some((handle, f32::NAN, alpha))
            });
            state.markers.push(Marker { entity, material: own });
        }
        return;
    }
    let (Some((centre, radius)), Some(player)) = (state.ring, crate::race_hud::car_pose(&driving, 0)) else {
        return;
    };
    let Some(cam) = view.camera(Vec3::new(player[12], player[13], player[14]), Vec3::new(player[8], 0., player[10])) else {
        return;
    };
    // The markers blend at one saved depth, so where they overlap their
    // order was a sort tie that unrelated changes flipped. Each car now has
    // its own depth: the player's arrow in front, then the opponents in car
    // order (AUTHORED order).
    let toward = match globals.get(mask) {
        Ok(mask) => {
            let local = mask.affine().inverse().transform_point3(osd.view().translation());
            if local.z >= state.depth { 1. } else { -1. }
        }
        _ => 1.,
    };
    let marks = if drift.is_some() { &[][..] } else { &line.marks[..] };
    let shapes = [
        map_ribbon(&line.road, MAP_TRACK_WIDTH * view.zoom, cam, centre, radius),
        map_marks(marks, view.zoom, cam, centre, radius),
    ];
    let depth = state.depth;
    for (k, (part, shape)) in state.parts.iter_mut().zip(shapes).enumerate() {
        // The part's asset is created at spawn, so no new handle comes back.
        let mesh = crate::osd_scene::mesh(&shape);
        if let Ok(mut t) = transforms.get_mut(part.entity) {
            t.translation.z = depth - toward * (RIBBON_DEPTH - MARK_STEP * k as f32);
            if let Ok(mut look) = looks.get_mut(part.entity) {
                look.set_centre(map_sort_centre(&t, centre));
            }
        }
        let _ = part.soup.update(mesh, &part.mesh, part.entity, &mut meshes, stream.as_deref());
    }
    let count = state.markers.len();
    for (car, marker) in state.markers.iter_mut().enumerate() {
        let Ok(mut t) = transforms.get_mut(marker.entity) else {
            continue;
        };
        t.translation.z = depth + toward * MARKER_STEP * (count - car) as f32;
        let seen = crate::race_hud::car_pose(&driving, car)
            .filter(|_| car < cars)
            .and_then(|p| map_view_point(cam.0, [p[12], 0., p[14]]))
            .map(|v| (map_target(cam.1, v, centre, radius), -v.z))
            .filter(|(at, _)| at.distance(centre) <= radius);
        let Some(((middle, away), b)) = seen.zip(osd.bounds(if car == 0 { "player" } else { "opponent" })) else {
            t.translation.x = 1.0e6;
            continue;
        };
        // A quad `half` either side at the car's distance, over the saved
        // quad's own half width. The original's quads mirror the texture.
        let half = view.zoom * if car == 0 { MAP_PLAYER } else { MAP_OPPONENT };
        let size = half / (away * (MAP_FOV.to_radians() / 2.).tan()) * radius * 2. / (b[3] - b[0]);
        t.scale = Vec3::new(-size, size, size);
        let origin = middle - Vec2::new(-(b[0] + b[3]), b[1] + b[4]) / 2. * size;
        t.translation.x = origin.x;
        t.translation.y = origin.y;
        if car == 0 {
            // The camera follows the heading: the arrow points up.
            t.rotation = Quat::IDENTITY;
        }
        if let Ok(mut look) = looks.get_mut(marker.entity) {
            look.set_centre(map_sort_centre(&t, centre));
        }
        if let Some((handle, set, alpha)) = &mut marker.material {
            // `set` starts as NaN, which is near nothing.
            let want = *alpha * mask_fade(middle.distance(centre) / radius);
            if (want - *set).abs() < 1. / 512. {
                continue;
            }
            if let Some(mut m) = materials.get_mut(&*handle) {
                m.set_alpha(want);
                *set = want;
            }
        }
    }
}

/// The app's own help and status text (AUTHORED, not in the original)
/// moves from the top-left corner, where the lap group is, to a small strip
/// at the bottom centre.
pub fn place_help(
    mut help: Query<(&mut Node, &mut TextFont, &mut BackgroundColor), Added<crate::DrivingHud>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
) {
    for (mut node, mut font, mut background) in &mut help {
        // With touch zones the strip goes under the top buttons instead.
        if mobile.is_some() {
            node.top = percent(15.);
            node.bottom = Val::Auto;
        } else {
            node.top = Val::Auto;
            node.bottom = px(8.);
        }
        node.left = percent(50.);
        node.width = px(560.);
        node.margin = UiRect::left(px(-280.));
        node.padding = UiRect::all(px(6.));
        font.font_size = FontSize::Px(13.);
        background.0 = Color::srgba(0.025, 0.04, 0.065, 0.55);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drift_hint_shows_once_per_attempt_before_the_first_drift() {
        let mut hint = DriftHint::default();
        // Hidden under the intro: nothing starts and no time runs.
        for _ in 0..100 {
            assert!(!hint.advance(0, false, true, 0.1));
        }
        assert!(hint.advance(0, true, true, 0.1) && hint.alpha() == 0.);
        let mut alphas = Vec::new();
        for _ in 0..14 {
            assert!(!hint.advance(0, true, true, 0.5));
            alphas.push(hint.alpha());
        }
        assert_eq!(alphas, [0.5, 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1., 0.5, 0.]);
        assert_eq!(hint.age, None);
        // Not again in the same attempt; a restart shows it again.
        assert!(!hint.advance(0, true, true, 0.5));
        assert!(hint.advance(1, true, true, 0.5));
        // A drift scored during the hint does not take it down, a restart
        // of any other event does.
        assert!(!hint.advance(1, true, false, 0.5) && hint.age.is_some());
        assert!(!hint.advance(2, true, false, 0.5) && hint.age.is_none());
    }

    #[test]
    fn penalty_text_truncates_the_seconds() {
        assert_eq!(penalty_text(2.), "+2");
        assert_eq!(penalty_text(10.9), "+10");
    }

    #[test]
    fn layout_range_is_the_cut_aspect_string() {
        assert_eq!(aspect_range(16. / 9.), "1.7");
        assert_eq!(aspect_range(16. / 10.), "1.6");
        assert_eq!(aspect_range(4. / 3.), "1.3");
        assert_eq!(aspect_range(5. / 4.), "1.2");
        // A 20:9 phone has no range: the default (16:9) layout stays.
        assert_eq!(aspect_range(20. / 9.), "2.2");
    }

    #[test]
    fn the_red_zone_starts_at_the_rev_limit() {
        for limit in [6000_f32, 7000., 8000., 10000.] {
            // Shown: green above 1 - Ramp, and Ramp is the fraction.
            let edge = 135. * (1. - red_zone_time(limit, 10000.));
            let at = 240. * limit / 10000. - 120.;
            assert!((edge - at).abs() < 16., "{limit}: {edge} {at}");
        }
        assert!((red_zone_time(8000., 10000.) - 0.5).abs() < 1e-6);
        // A limit above the largest scale leaves no red zone.
        assert_eq!(red_zone_time(13000., 12000.), 0.);
    }

    #[test]
    fn the_speed_has_three_digits() {
        assert_eq!(digits(0), [0, 0, 0]);
        assert_eq!(digits(62), [0, 6, 2]);
        assert_eq!(digits(145), [1, 4, 5]);
        assert_eq!(digits(1234), [9, 9, 9]);
    }

    #[test]
    fn needle_blur_follows_the_needle_speed() {
        let mut s = 0.;
        // A steady needle has no blur.
        for _ in 0..200 {
            needle_blur(&mut s, 0.5, 1. / 60.);
        }
        assert_eq!(needle_blur(&mut s, 0.5, 1. / 60.), (0., 0.));
        // One 1/30 s step up by 0.02: the smoothed value moves 0.4 of it,
        // the lead 0.012 blurs up 0.36.
        let (up, down) = needle_blur(&mut s, 0.52, 1. / 30.);
        assert!((up - 0.36).abs() < 1e-4 && down == 0., "{up} {down}");
        // A fast drop saturates the down blur.
        assert_eq!(needle_blur(&mut s, 0.3, 1. / 30.), (0., 1.));
    }

    /// The minimap camera of a car at the origin heading +Z with the
    /// Donington values, and its mapping onto a unit ring.
    fn donington_camera() -> (Mat4, Mat4) {
        MapView { zoom: 200., behind: 116., above: 110. }.camera(Vec3::ZERO, Vec3::Z).unwrap()
    }

    #[test]
    fn minimap_camera_shows_the_car_below_centre_heading_up() {
        let cam = donington_camera();
        let at = |p: [f32; 3]| map_view_point(cam.0, p).map(|v| map_target(cam.1, v, Vec2::ZERO, 1.));
        // The target is 10 above the car: the car sits 2.7 degrees below the
        // view's centre, -tan(2.73)/tan(30) of the half-height.
        let car = at([0., 0., 0.]).unwrap();
        assert!(car.x.abs() < 1e-5 && (car.y + 0.083).abs() < 0.005, "{car}");
        assert!(at([0., 0., 50_000.]).is_none(), "a wreck off the track is not on the map");
        // The route ahead goes up the map, the car's right (Bevy: -X for a
        // +Z heading) to the right; the eye's elevation is ignored.
        assert!(at([0., 0., 150.]).unwrap().y > 0.3);
        assert!(at([-20., 0., 0.]).unwrap().x > 0.1);
        assert_eq!(at([0., 35., 0.]), Some(car));
        // Far behind the eye is behind the near plane.
        assert!(at([0., 0., -400.]).is_none());
    }

    #[test]
    fn minimap_ribbon_stays_inside_the_ring() {
        // A straight route through the car, then a turn behind it.
        let points: Vec<[f32; 3]> = (-100..300).map(|i| [0., 0., i as f32 * 5.]).chain((0..200).map(|i| [i as f32 * 5., 0., -500.])).collect();
        let m = map_ribbon(&MapRoad::new(&points, false), MAP_TRACK_WIDTH * 200., donington_camera(), Vec2::new(3., 4.), 2.);
        assert!(!m.indices.is_empty() && m.indices.len().is_multiple_of(3));
        assert!(m.positions.iter().all(|p| Vec2::new(p[0], p[1]).distance(Vec2::new(3., 4.)) <= 2. + 1e-4));
        // The ribbon reaches the ring at the top (ahead) and the bottom.
        let ys = m.positions.iter().map(|p| p[1]);
        let (lo, hi) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
        assert!(lo < 4. - 1.9 && hi > 4. + 1.9, "{lo} {hi}");
        // At the car it is 12 m wide, 0.065 of the 184 m the view spans at the
        // car's depth: 0.13 of the NDC range.
        let near_car: Vec<f32> = m.positions.iter().filter(|p| (p[1] - (4. - 0.166)).abs() < 0.02).map(|p| p[0]).collect();
        let width = near_car.iter().cloned().fold(f32::MIN, f32::max) - near_car.iter().cloned().fold(f32::MAX, f32::min);
        assert!((width / 2. - 0.135).abs() < 0.02, "{width}");
    }

    /// Leaving out the stretches the map does not show leaves out no vertex:
    /// the mesh is the one of all segments, wherever the car is.
    #[test]
    fn unseen_stretches_of_the_road_draw_nothing() {
        let (centre, radius) = (Vec2::new(-310., 120.), 74.);
        let (mut skipped, mut drawn) = (0, 0);
        for open in [false, true] {
            // A winding circuit of about 5 km that crosses itself.
            let points: Vec<[f32; 3]> = (0..700)
                .map(|i| {
                    let t = i as f32 / 700. * std::f32::consts::TAU;
                    [700. * t.sin() + 60. * (9. * t).cos(), 12. * t.cos(), 500. * (2. * t).sin() + 45. * (13. * t).sin()]
                })
                .collect();
            let road = MapRoad::new(&points, open);
            for k in 0..400 {
                let at = points[k * 7 % 700];
                let aside = Vec3::new((k % 11) as f32 * 40. - 200., 0., (k % 5) as f32 * 30. - 60.);
                let heading = Vec2::from_angle(k as f32 * 0.7);
                let view = [MapView { zoom: 200., behind: 116., above: 110. }, MapView::default(), MapView { zoom: 900., behind: 300., above: 40. }][k % 3];
                let cam = view.camera(Vec3::from(at) + aside, Vec3::new(heading.x, 0., heading.y)).unwrap();
                let half_width = MAP_TRACK_WIDTH * view.zoom;
                let sides: Vec<[Vec3; 2]> = road
                    .points
                    .iter()
                    .map(|&(p, across)| [p + across * half_width, p - across * half_width].map(|p| cam.0.transform_point3(Vec3::new(p.x, 0., p.y))))
                    .collect();
                let all = map_quads((0..road.segments()).map(|i| (sides[i], sides[(i + 1) % 700])), cam.1, centre, radius);
                assert_eq!(map_ribbon(&road, half_width, cam, centre, radius), all, "open {open} place {k}");
                skipped += road.stretches.len() - road.seen(half_width, cam).count();
                drawn += all.positions.len();
            }
        }
        assert!(skipped > 400 * 2 * 11 && drawn > 10_000, "{skipped} of {} stretches skipped, {drawn}", 400 * 2 * 44);
        assert_eq!(map_ribbon(&MapRoad::default(), 6., donington_camera(), centre, radius), default());
        assert_eq!(map_ribbon(&MapRoad::new(&[[0.; 3]], false), 6., donington_camera(), centre, radius), default());
    }

    #[test]
    fn minimap_parts_carry_the_mask_s_texture_coordinates() {
        let points: Vec<[f32; 3]> = (-100..300).map(|i| [0., 0., i as f32 * 5.]).collect();
        let (centre, radius) = (Vec2::new(3., 4.), 2.);
        let marks = [MapMark { at: Vec2::new(0., 60.), side: Vec2::X }];
        let ribbon = map_ribbon(&MapRoad::new(&points, true), 6., donington_camera(), centre, radius);
        let line = map_marks(&marks, 200., donington_camera(), centre, radius);
        for m in [&ribbon, &line] {
            assert!(!m.positions.is_empty());
            for (p, uv) in m.positions.iter().zip(&m.uvs) {
                let at = centre + Vec2::new(uv[0] - 0.5, 0.5 - uv[1]) * 2. * radius;
                assert!(at.distance(Vec2::new(p[0], p[1])) < 1e-4, "{p:?} {uv:?}");
            }
        }
        // The start line is wider than the ribbon (14.8 m to 6 m a side) and thin.
        let span = |k: usize| line.positions.iter().map(|p| p[k]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (x, y) = (span(0), span(1));
        assert!(x.1 - x.0 > 5. * (y.1 - y.0) && y.0 > 4., "{x:?} {y:?}");
    }

    #[test]
    fn the_map_fades_as_its_mask() {
        // Alpha of `minimap_mask` along its middle row, by ring radii.
        for (at, alpha) in [(0., 255.), (0.67, 253.), (0.766, 231.), (0.8125, 151.), (0.86, 58.), (0.906, 14.), (1., 0.)] {
            assert!((mask_fade(at) - alpha / 255.).abs() < 0.1, "{at} {}", mask_fade(at));
        }
    }

    #[test]
    fn the_map_s_parts_sort_by_their_depth_alone() {
        let ring = Vec2::new(30., -12.);
        let ribbon = Transform::from_xyz(0., 0., RIBBON_DEPTH);
        for (x, y) in [(-40., 25.), (90., -60.)] {
            let marker = Transform::from_xyz(x, y, -MARKER_STEP).with_scale(Vec3::new(-1.7, 1.7, 1.7));
            // Both stand on the ring's axis, so any view sees them in the order of their depths.
            for t in [&ribbon, &marker] {
                let at = t.transform_point(map_sort_centre(t, ring));
                assert!(at.distance(ring.extend(t.translation.z)) < 1e-3, "{at}");
            }
        }
    }

    #[test]
    fn a_mark_stands_where_the_line_passes_its_gate() {
        let square = [[0., 0., 0.], [100., 5., 0.], [100., 5., 100.], [0., 0., 100.]];
        // On the side that closes the line; an open line has no such side.
        let m = MapLine::mark(&square, false, Vec2::new(-3., 40.)).unwrap();
        assert!(m.at.distance(Vec2::new(0., 40.)) < 1e-3 && m.side.abs() == Vec2::X, "{m:?}");
        let m = MapLine::mark(&square, true, Vec2::new(-3., 40.)).unwrap();
        assert_eq!((m.at, m.side.abs()), (Vec2::ZERO, Vec2::Y));
        assert_eq!(MapLine::mark(&[], true, Vec2::ZERO), None);
    }

    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn every_route_has_a_minimap_line_and_its_marks() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        for path in grid_tools::route::CIRCUITS {
            let route = grid_tools::route::Route::new(path).unwrap();
            let progress = grid_tools::lap_progress::read_route(&root, &route).unwrap();
            let line = MapLine::from_progress(&progress);
            assert!(!line.road.open && line.road.points.len() > 40 && line.marks.len() == 1, "{path} {:?}", line.marks);
        }
    }

    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn every_route_has_minimap_values() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let schema = grid_formats::game_fs::read(root.join("database/schema.bin")).unwrap();
        let data = grid_formats::game_fs::read(root.join("database/database.bin")).unwrap();
        let db = grid_formats::database::read(&schema, &data).unwrap();
        for route in grid_tools::route::CIRCUITS {
            let v = MapView::from_database(&db, route).unwrap_or_else(|| panic!("{route}"));
            println!("minimap route={route} {v:?}");
            assert!(v.zoom > 0. && v.behind > 0. && v.above > 0., "{route} {v:?}");
        }
        let d = MapView::from_database(&db, grid_tools::route::DONINGTON).unwrap();
        assert_eq!(d, MapView { zoom: 200., behind: 116., above: 110. });
    }

    fn stack_rest() -> Vec<(String, f32)> {
        [("main_group", 0.), ("race_group", -48.18), ("lap_group", -73.18), ("best_group", -98.18), ("offers_group", -129.054)]
            .iter()
            .map(|&(n, y)| (n.to_owned(), y))
            .collect()
    }

    #[test]
    fn lap_layouts_follow_the_format() {
        let names = |f, t| lap_layout(f, t).iter().map(|l| l.0).collect::<Vec<_>>();
        assert_eq!(names(LapFormat::Race, false), ["main_group", "race_group", "lap_group", "best_group"]);
        assert_eq!(names(LapFormat::Race, true), ["race_group", "lap_group"]);
        assert_eq!(lap_layout(LapFormat::Race, true)[1].1, Element::Best { popup: true });
        assert_eq!(names(LapFormat::Drift, false), ["main_group"]);
        assert!(names(LapFormat::DriftFreestyle, false).is_empty());
        assert_eq!(lap_layout(LapFormat::DriftFreestyle, true), [("race_group", Element::Remaining { minutes: true })]);
        assert_eq!(names(LapFormat::Touge, false), ["main_group", "race_group"]);
        assert_eq!(lap_layout(LapFormat::Midnight, false), [("race_group", Element::RaceTime)]);
    }

    #[test]
    fn a_pro_touge_counts_runs_instead_of_laps() {
        let info = crate::race_hud::LapInfo { lap: 1, total: Some(1), ..Default::default() };
        assert_eq!(main_counter(&info, None), ("osd_lap", 1, Some(1)));
        assert_eq!(main_counter(&info, Some(0)), ("osd_run", 1, Some(2)));
        assert_eq!(main_counter(&info, Some(1)), ("osd_run", 2, Some(2)));
    }

    #[test]
    fn the_tag_beside_a_name_needs_a_split_or_a_penalty() {
        let mut row = crate::race_hud::Split { position: 2, name: "Rival".into(), time: String::new(), player: false };
        assert!(!row_tag(false, &row) && row_tag(true, &row));
        assert_eq!(pill_state(&row), "normal");
        row.player = true;
        assert_eq!(pill_state(&row), "player");
        row.position = 1;
        assert_eq!(pill_state(&row), "first");
        row.time = crate::race_hud::penalty_tag(2.);
        assert_eq!(row.time, "+00:02");
        assert!(row_tag(false, &row));
        assert_eq!((crate::race_hud::penalty_tag(0.), crate::race_hud::penalty_tag(72.)), (String::new(), "+01:12".into()));
    }

    #[test]
    fn stacker_reflows_the_appended_groups_from_the_top() {
        let rest = stack_rest();
        let near = |a: &[f32], b: [f32; 5]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
        // Every group: the saved layout.
        let all = reflow(&rest, &["main_group", "race_group", "lap_group", "best_group", "offers_group"]);
        assert!(near(&all, [0., -48.18, -73.18, -98.18, -129.054]));
        // The time-limited race: race at the top, the lap slot one race gap below.
        let le_mans = reflow(&rest, &["race_group", "lap_group"]);
        assert!(near(&le_mans, [0., 0., -25., -98.18, -129.054]), "{le_mans:?}");
        // Touge: main, then race one main gap below.
        let touge = reflow(&rest, &["main_group", "race_group"]);
        assert!(near(&touge, [0., -48.18, -73.18, -98.18, -129.054]));
        // The last child reuses the gap above it.
        let last = reflow(&rest, &["offers_group", "main_group"]);
        assert!(near(&last, [-30.874, -48.18, -73.18, -98.18, 0.]), "{last:?}");
    }

    #[test]
    fn remaining_time_formats() {
        assert_eq!(hours_minutes(86400.), "24:00");
        assert_eq!(hours_minutes(86399.), "24:00");
        assert_eq!(hours_minutes(3599.), "01:00");
        assert_eq!(hours_minutes(3600.), "01:00");
        assert_eq!(hours_minutes(3660.), "01:01");
        assert_eq!(hours_minutes(3601.), "01:01");
        assert_eq!(hours_minutes(0.), "00:00");
        assert_eq!(minutes_seconds(125.), "02:05");
        assert_eq!(minutes_seconds(0.), "00:00");
    }

    #[test]
    fn best_row_pops_up_after_each_faster_lap() {
        let mut row = BestRow::default();
        assert!(!row.update(None, 0.1));
        assert!(row.update(Some(90.), 0.1));
        assert!(row.update(Some(90.), 4.8));
        assert!(!row.update(Some(90.), 0.2));
        // A slower best (a restart's reset aside) does not show it again.
        assert!(!row.update(Some(91.), 0.1));
        assert!(row.update(Some(89.), 0.1));
        assert!(!row.update(Some(89.), 5.));
        // No best (restart): hidden, and the next best shows again.
        assert!(!row.update(None, 0.1));
        assert!(row.update(Some(95.), 0.1));
    }
}
