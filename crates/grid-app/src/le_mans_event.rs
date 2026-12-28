//! Le Mans 24 Hours on Circuit de la Sarthe (docs/LE_MANS.md): the
//! time-limited race (race type 3, `grid_tools::race::Standings::with_time_limit`),
//! the class results and the time of day (`grid_tools::time_of_day`).
//!
//! - The race clock runs 24 h of day in the real time limit from 15:00 [V];
//!   on the Le Mans route outside a time-limited race it stays at 15:00.
//! - Headlights follow `enableHeadlights` with the original's fade and
//!   per-car delays [V]; shared vehicle_lights owns the fade; this module logs it and
//!   shows it on its HUD line. Drawing the lights, sky, sun and fog is the
//!   graphics side (docs/LE_MANS.md §3.5 lists the hand-off).
//! - Results [V 0x4EC820]: every car by progress (estimated cars times their
//!   class's `lemans_progress_adjustment`), the time on the race clock (24 h
//!   at the end; the original prints `1440:00.00`, the shared results table
//!   `1440:00.000`). The Class column comes from the series event
//!   (`post_race::CarClasses`, F413).
use bevy::prelude::*;
use grid_tools::time_of_day::{self, Headlights, Mode, Timeline};

/// How long the race HUD keeps one reading of a clock that runs faster than
/// the race: ten readings a second (AUTHORED).
const CLOCK_SHOWN_SECONDS: f64 = 0.1;

#[derive(Resource)]
pub(crate) struct LeMansEvent {
    /// Real time limit (s) of the time-limited race; `None` on the Le Mans
    /// route in another race (the clock stays at 15:00).
    pub limit: Option<f64>,
    /// Clock multiplier, 86400 / limit.
    pub scale: Option<f64>,
    pub mode: Mode,
    /// Per car (0 = player): `vehicle_class` file string, sort order and
    /// progress adjustment.
    pub classes: Vec<grid_tools::series::LeMansClass>,
    pub timeline: Option<Timeline>,
    /// Current time of day (day fraction), in a replay that of the shown
    /// moment ([`show`]).
    pub time_of_day: f64,
    /// The race's own time of day and headlights while a replay shows others.
    held: Option<(f64, Headlights)>,
    /// When the headlights were switched in this race.
    switches: Vec<Switch>,
    /// The highest tick `switches` covers. The clock depends on the tick
    /// alone, so they stay right when a Flashback runs ticks again.
    known: u64,
    lights_on: Option<bool>,
    last_hour: Option<u32>,
    last_tick: u64,
    reported: bool,
}

/// The headlights at the tick that switched them on or off.
#[derive(Clone)]
struct Switch {
    tick: u64,
    wanted: bool,
    headlights: Headlights,
}

impl LeMansEvent {
    /// The time of day at `race_time` (s from GO, `None` before it).
    pub(crate) fn day_at(&self, race_time: Option<f64>) -> f64 {
        let clock = self.limit.and_then(|limit| race_time.map(|t| t.min(limit)));
        time_of_day::day_fraction(clock.unwrap_or(0.) + clock_ahead(), self.scale.filter(|_| clock.is_some()))
    }

    /// The headlights at a tick of this race.
    pub(crate) fn headlights_at(&self, tick: u64, race_time: Option<f64>) -> Option<Headlights> {
        let switch = self.switches.iter().rev().find(|s| s.tick <= tick).or(self.switches.first())?;
        let mut headlights = switch.headlights.clone();
        let since = tick.saturating_sub(switch.tick) as f64 * f64::from(grid_tools::source_vehicle::DELTA);
        if since > 0. {
            headlights.step(switch.wanted, race_time.unwrap_or(0.), since);
        }
        Some(headlights)
    }

    /// Whether the headlights are on at a time of day.
    fn wanted(&self, day: f64) -> bool {
        match self.mode {
            Mode::Timeline => self.timeline.as_ref().and_then(|tl| tl.flag("enableHeadlights", day)).unwrap_or(false),
            Mode::ForcedNight => true,
            Mode::None => false,
        }
    }

    /// The headlight switches up to tick `last` of a race that does not run
    /// here (a saved replay), counted as [`tick`] does. `headlights` are those
    /// of the start.
    fn recount(&mut self, last: u64, mut headlights: Headlights, race_time: impl Fn(u64) -> Option<f64>) {
        if last <= self.known {
            return;
        }
        self.switches.clear();
        for tick in 0..=last {
            let time = race_time(tick);
            let wanted = self.wanted(self.day_at(time));
            let dt = if tick == 0 { 0. } else { f64::from(grid_tools::source_vehicle::DELTA) };
            headlights.step(wanted, time.unwrap_or(0.), dt);
            if self.switches.last().is_none_or(|s| s.wanted != wanted) {
                self.switches.push(Switch { tick, wanted, headlights: headlights.clone() });
            }
        }
        self.known = last;
    }

    pub fn new(
        limit: Option<f64>,
        mode: Mode,
        classes: Vec<grid_tools::series::LeMansClass>,
        timeline: Option<Timeline>,
    ) -> Self {
        Self {
            limit,
            scale: limit.map(time_of_day::clock_scale),
            mode,
            classes,
            timeline,
            time_of_day: time_of_day::day_fraction(0., None),
            held: None,
            switches: Vec::new(),
            known: 0,
            lights_on: None,
            last_hour: None,
            last_tick: 0,
            reported: false,
        }
    }

    /// The class results of a time-limited race; other races keep `rows`.
    pub fn results(
        &self,
        standings: Option<&grid_tools::race::Standings>,
        rows: Vec<crate::post_race::Row>,
    ) -> Vec<crate::post_race::Row> {
        let (Some(standings), Some(scale)) = (standings, self.scale) else {
            return rows;
        };
        let adjustment: Vec<f64> = self.classes.iter().map(|c| c.progress_adjustment).collect();
        standings
            .lemans_results_order(&adjustment)
            .iter()
            .enumerate()
            .filter_map(|(place, &car)| {
                let mut row = rows.iter().find(|r| r.car == car)?.clone();
                row.position = place + 1;
                use grid_tools::race::Status;
                row.time = match (standings.status(car), standings.finished(car)) {
                    (Status::Finished | Status::Estimated, Some(t)) => {
                        crate::post_race::Cell::Total(t * scale)
                    }
                    (Status::Out(why), _) => crate::post_race::Cell::Out(why, 0),
                    _ => crate::post_race::Cell::Running,
                };
                Some(row)
            })
            .collect()
    }

    /// HUD line: clock, time remaining, headlights. A day that runs faster
    /// than the race is shown in steps of [`CLOCK_SHOWN_SECONDS`] of the race:
    /// its seconds are too fast to read, and each new text lays out the whole
    /// interface again (row 627).
    pub fn hud(&self, race_time: Option<f64>, headlight_intensity: f64) -> String {
        // Whole seconds of the day; 1e-6 covers the rounding of the fractions.
        let step = self.scale.map_or(1., |scale| (scale * CLOCK_SHOWN_SECONDS).floor().max(1.));
        let seconds = self.time_of_day * time_of_day::DAY_SECONDS;
        let shown = if step > 1. { (seconds / step + 1e-6).floor() * step } else { seconds };
        let clock = time_of_day::clock_text(shown / time_of_day::DAY_SECONDS);
        let lights = if headlight_intensity > 0. { "  lights on" } else { "" };
        match (self.limit, self.scale) {
            (Some(limit), Some(scale)) => {
                let left = (limit - race_time.unwrap_or(0.)).max(0.) * scale;
                // Rounded up: it reaches zero at the end, not before.
                let left = if step > 1. { (left / step - 1e-6).ceil() * step } else { left };
                format!(
                    "Le Mans {clock}  remaining {}{lights}",
                    time_of_day::clock_text(left / time_of_day::DAY_SECONDS)
                        .replacen("00:00:00", "24:00:00", usize::from(left >= time_of_day::DAY_SECONDS))
                )
            }
            _ => format!("Le Mans {clock}{lights}"),
        }
    }
}

#[derive(Component)]
pub(crate) struct LeMansHud;

pub(crate) fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        LeMansHud,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(18.),
            ..default()
        },
        TextColor(Color::srgb(1., 0.9, 0.6)),
        BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.78)),
        UiTransform::from_xy(percent(-50.), px(0.)),
        Node {
            position_type: PositionType::Absolute,
            top: px(8.),
            left: percent(50.),
            padding: UiRect::axes(px(10.), px(3.)),
            ..default()
        },
    ));
}

pub(crate) fn show_hud(event: Res<LeMansEvent>, lights: Res<crate::vehicle_lights::State>, trial: Option<Res<crate::time_trial::Trial>>, driving: Res<crate::Driving>, mut text: Query<&mut Text, With<LeMansHud>>) {
    let race_time = trial.as_ref().and_then(|t| t.race_time(driving.runtime.ticks));
    let line = event.hud(race_time, lights.headlights.intensity());
    for mut t in &mut text {
        if t.0 != line {
            t.0 = line.clone();
        }
    }
}

/// `GRID_RACE_CLOCK_AHEAD=SECONDS`, for tests: the day of a time-limited race
/// runs this much race time ahead (190 = just before dusk in Le Mans 24, 386
/// = just before dawn). The race itself does not change.
fn clock_ahead() -> f64 {
    static AHEAD: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *AHEAD.get_or_init(|| {
        let set = crate::dev::var("GRID_RACE_CLOCK_AHEAD");
        set.ok().and_then(|v| v.parse().ok()).filter(|s: &f64| s.is_finite()).unwrap_or(0.)
    })
}

impl LeMansEvent {
    /// Gives the race its own light back.
    fn release(&mut self, lights: &mut crate::vehicle_lights::State) {
        if let Some((time_of_day, headlights)) = self.held.take() {
            self.time_of_day = time_of_day;
            lights.headlights = headlights;
        }
    }
}

/// A replay shows the light of its own moment: the original's time of day
/// takes the replay's clock [V 0x90D5A0]. Everything that follows the day
/// reads it from here, after `replay::control` and before `Update`. The
/// headlights are those the race had; the original's fade runs on with the
/// shown frames instead, so after a jump it needs up to 9 s.
pub(crate) fn show(
    replay: Option<Res<crate::replay::Replay>>,
    trial: Option<Res<crate::time_trial::Trial>>,
    mut event: ResMut<LeMansEvent>,
    mut lights: ResMut<crate::vehicle_lights::State>,
) {
    let session = replay.as_ref().and_then(|r| r.session.as_ref());
    // On its first frame a session still shows the race.
    let Some(session) = session.filter(|s| s.shown.is_some()) else {
        if event.held.is_some() {
            event.release(&mut lights);
            log_line!(
                "drive_time_of_day version=1 event=replay_end clock={} intensity={:.3}",
                time_of_day::clock_text(event.time_of_day),
                lights.headlights.intensity()
            );
        }
        return;
    };
    if event.held.is_none() && replay.as_ref().is_some_and(|r| r.is_saved()) {
        let last = crate::replay::tick_at(session.player.end) + 1;
        event.recount(last, lights.headlights.clone(), |tick| trial.as_ref().and_then(|t| t.race_time(tick)));
    }
    let tick = crate::replay::tick_at(session.player.time);
    let race_time = trial.as_ref().and_then(|t| t.race_time(tick));
    let day = event.day_at(race_time);
    let headlights = event.headlights_at(tick, race_time).unwrap_or_else(|| lights.headlights.clone());
    let entered = event.held.is_none();
    if entered {
        event.held = Some((event.time_of_day, lights.headlights.clone()));
    }
    event.time_of_day = day;
    lights.headlights = headlights;
    if entered {
        log_line!(
            "drive_time_of_day version=1 event=replay tick={tick} clock={} intensity={:.3}",
            time_of_day::clock_text(day),
            lights.headlights.intensity()
        );
    }
}

/// After each fixed tick: the time of day and the headlights.
pub(crate) fn tick(
    driving: Res<crate::Driving>,
    trial: Option<Res<crate::time_trial::Trial>>,
    mut event: ResMut<LeMansEvent>,
    mut lights: ResMut<crate::vehicle_lights::State>,
) {
    let ticks = driving.runtime.ticks;
    let advanced = ticks.saturating_sub(event.last_tick);
    let new_segment = lights.segment_changed(driving.segment);
    let restarted = ticks < event.last_tick || new_segment;
    event.last_tick = ticks;
    if advanced == 0 && !restarted {
        return;
    }
    event.release(&mut lights);
    let race_time = trial.as_ref().and_then(|t| t.race_time(ticks));
    // The race clock stops when the race is over.
    let over = driving.opponents.as_ref().is_some_and(|o| o.standings.over());
    if !(over && event.reported) {
        event.time_of_day = event.day_at(race_time);
    }
    let t = event.time_of_day;
    let wanted = event.wanted(t);
    let since_start = race_time.unwrap_or(0.);
    lights.advance(driving.segment, ticks, wanted, since_start);
    if new_segment {
        event.switches.clear();
    } else if ticks <= event.known
        && let Some(headlights) = event.headlights_at(ticks, race_time)
    {
        lights.headlights = headlights;
    }
    if new_segment || ticks > event.known {
        event.known = ticks;
        if event.switches.last().is_none_or(|s| s.wanted != wanted) {
            let headlights = lights.headlights.clone();
            event.switches.push(Switch { tick: ticks, wanted, headlights });
        }
    }
    let on = lights.headlights.intensity() > 0.;
    let hour = (t * 24.) as u32;
    if event.lights_on != Some(on) || event.last_hour != Some(hour) {
        let lit = (0..lights.headlights.delays().len())
            .filter(|&i| lights.headlights.car(i).is_some())
            .count();
        log_line!(
            "drive_time_of_day version=1 segment={} tick={ticks} clock={} day={} headlights={} intensity={:.3} cars_lit={lit} sky={:?}",
            driving.segment,
            time_of_day::clock_text(t),
            time_of_day::is_day(t),
            if on { "on" } else { "off" },
            lights.headlights.intensity(),
            event
                .timeline
                .as_ref()
                .and_then(|tl| tl.value("skyTime", t))
                .map(time_of_day::sky_textures),
        );
        event.lights_on = Some(on);
        event.last_hour = Some(hour);
    }
    if over && !event.reported {
        event.reported = true;
        if let (Some(o), Some(scale)) = (&driving.opponents, event.scale) {
            let adjustment: Vec<f64> = event.classes.iter().map(|c| c.progress_adjustment).collect();
            let sort: Vec<i32> = event.classes.iter().map(|c| c.sort_order).collect();
            let class_positions = o.standings.class_positions(&sort);
            for (place, car) in o.standings.lemans_results_order(&adjustment).into_iter().enumerate() {
                let time = o
                    .standings
                    .finished(car)
                    .map_or_else(|| "DNF".into(), |s| grid_tools::race::format_lemans_time(s * scale));
                log_line!(
                    "drive_lemans_result version=1 place={} car={car} name={} class={} class_place={} progress={:.3} time={time} status={:?}",
                    place + 1,
                    o.names.get(car).map_or("?", String::as_str),
                    event.classes.get(car).map_or("", |c| c.name.as_str()),
                    class_positions[car] + 1,
                    o.standings.progress(car),
                    o.standings.status(car),
                );
            }
        }
    } else if restarted {
        event.reported = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::series::LeMansClass;

    fn class(name: &str, sort_order: i32, progress_adjustment: f64) -> LeMansClass {
        LeMansClass {
            name: name.into(),
            sort_order,
            progress_adjustment,
        }
    }

    #[test]
    fn the_hud_counts_down_the_day() {
        let event = LeMansEvent::new(
            Some(720.),
            Mode::Timeline,
            vec![class("gt1", 3, 0.92)],
            None,
        );
        assert_eq!(event.hud(Some(0.), 0.), "Le Mans 15:00:00  remaining 24:00:00");
        assert_eq!(event.hud(Some(360.), 0.), "Le Mans 15:00:00  remaining 12:00:00");
        let lap_race = LeMansEvent::new(None, Mode::Timeline, vec![], None);
        assert_eq!(lap_race.hud(Some(500.), 0.), "Le Mans 15:00:00");
    }

    /// A saved replay's race never runs: its clock and its lights, counted
    /// from the tick of GO, are those a race has tick by tick.
    #[test]
    fn a_saved_race_gets_its_day_and_lights_back() {
        use grid_tools::time_of_day::Curve;
        let dt = f64::from(grid_tools::source_vehicle::DELTA);
        let on = Curve::new(&[(0, 1.), (283, 1.), (340, 0.), (1213, 0.), (1214, 1.)], None);
        let timeline = Timeline { curves: [("enableheadlights".to_string(), on)].into() };
        let mut event = LeMansEvent::new(Some(72.), Mode::Timeline, vec![], Some(timeline));
        let (go, last) = (250, 250 + (72. / dt) as u64);
        let race_time = |tick: u64| Some(tick.saturating_sub(go) as f64 * dt);
        let start = Headlights::new(Mode::Timeline, 3, || 90);
        event.recount(last, start.clone(), race_time);
        let mut live = start;
        let mut changes = 0;
        for tick in 0..=last {
            let wanted = event.wanted(event.day_at(race_time(tick)));
            let before = live.intensity();
            live.step(wanted, race_time(tick).unwrap(), if tick == 0 { 0. } else { dt });
            changes += usize::from((before > 0.) != (live.intensity() > 0.));
            let shown = event.headlights_at(tick, race_time(tick)).unwrap();
            assert!((shown.intensity() - live.intensity()).abs() < 1e-6, "tick {tick}");
        }
        assert!(changes >= 2, "{changes}");
        // A second look costs nothing and changes nothing.
        let known = event.switches.len();
        event.recount(last, Headlights::new(Mode::Timeline, 3, || 0), race_time);
        assert_eq!(event.switches.len(), known);
    }

    /// The day runs 120 times as fast as the race: the line changes ten times
    /// a second, at once when the lights go on, and the countdown is at zero
    /// only when the race is over.
    #[test]
    fn a_fast_clock_changes_ten_times_a_second() {
        let mut event = LeMansEvent::new(Some(720.), Mode::Timeline, vec![], None);
        let mut lines = Vec::new();
        for tick in 0..=600 {
            let time = tick as f64 / 60.;
            event.time_of_day = time_of_day::day_fraction(time, event.scale);
            lines.push(event.hud(Some(time), 0.));
        }
        assert_eq!(lines[0], "Le Mans 15:00:00  remaining 24:00:00");
        assert_eq!(lines[600], "Le Mans 15:20:00  remaining 23:40:00");
        let changes = lines.windows(2).filter(|l| l[0] != l[1]).count();
        assert!((95..=205).contains(&changes), "{changes}");
        assert!(event.hud(Some(10.), 1.).ends_with("lights on"));
        assert!(event.hud(Some(719.99), 0.).ends_with("remaining 00:00:12"));
        assert!(event.hud(Some(720.), 0.).ends_with("remaining 00:00:00"));
    }

    #[test]
    fn results_rank_by_progress_with_the_class_and_race_clock() {
        use crate::post_race::{Cell, Row};
        use grid_tools::race::{Out, Standings};
        let mut s = Standings::on_loop(8, 1000., &[1500., 2500., 3200.]).with_time_limit(100.);
        s.retire(2, Out::Wrecked);
        s.step_arcs(&[600., 600., 200.], 100., &[]);
        let event = LeMansEvent::new(
            Some(100.),
            Mode::Timeline,
            vec![class("gt2", 4, 0.84), class("lmp1", 1, 1.08), class("gt1", 3, 0.92)],
            None,
        );
        let rows: Vec<Row> = (0..3)
            .map(|car| Row {
                position: car + 1,
                car,
                name: format!("car{car}"),
                time: Cell::Running,
                estimated: false,
                best: None,
                vehicle: String::new(),
                score: None,
                touge: None,
                class: None,
                points: None,
            })
            .collect();
        let out = event.results(Some(&s), rows);
        // The wrecked car has the most progress and ranks first [V].
        assert_eq!(out.iter().map(|r| r.car).collect::<Vec<_>>(), [2, 1, 0]);
        assert_eq!(out[0].time, Cell::Out(Out::Wrecked, 0));
        assert_eq!(out[1].time, Cell::Total(86_400.));
        assert_eq!(out[2].position, 3);
    }
}
