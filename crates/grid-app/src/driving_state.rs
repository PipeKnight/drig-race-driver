//! Driving state moved out of main.rs (FIDELITY_BACKLOG row 143): shown poses and tick interpolation, the `Driving` and opponent resources, moving and deforming parts, dent projection and wheel joints.

use super::*;

/// What the cars are drawn at between two fixed ticks (row 116, F729). The
/// simulation steps in fixed 16 ms ticks (62.5 Hz, F544); a frame drew the
/// last tick's pose as it was, so at 80-100 FPS the cars and the camera moved
/// one tick on some frames and none on others (the original steps its world
/// once per rendered frame by the frame time, docs/FRAME_STEPPING.md). A frame
/// now draws each car between its pose before the latest tick and its pose
/// after it, by the fixed clock's overstep (`alpha`), one tick behind the
/// simulation. `[diagnostics] tick_interpolation = off` (`GRID_TICK_INTERPOLATION=0`)
/// draws the last tick, for comparisons.
pub(crate) struct ShownPoses {
    /// Race coordinate paired with `previous`, including steps which held time.
    pub(crate) previous_tick: Option<(u64, u64)>,
    /// Per car (0 the player), the pose before its latest tick.
    pub(crate) previous: Vec<[f32; 16]>,
    /// Stepwise contact state held over the same interval as `previous`.
    pub(crate) previous_wheel_fade: Vec<u32>,
    /// The frame's position between the last two ticks, 0..=1.
    pub(crate) alpha: f32,
    /// Fixed steps run, a tick or not (a step that does not advance stops the
    /// drawn motion: pause, a stopped simulation).
    pub(crate) steps: u64,
    /// Drop body and wheel overrides together on leaving a staged scene.
    pub(crate) stage: Option<race_start::drift_stage::Poses>,
    /// Per car, the drawn offset that smooths a tick's position-only
    /// correction ([`Correction`]).
    pub(crate) corrections: Vec<Correction>,
    /// `steps` when the latest tick's corrections were taken in.
    pub(crate) settled: u64,
    /// Smooth corrections: window runs with tick interpolation (set by
    /// [`shown_alpha`]); `GRID_CORRECTION_SMOOTHING=0` turns it off.
    pub(crate) smooth: bool,
    /// Corrections smoothed and the largest (m), for the exit log.
    pub(crate) smoothed: u64,
    pub(crate) largest: f32,
}

/// A tick moves a car by its velocity after the tick times the step to
/// within 0.6 mm (p99, Le Mans 24, row 290). The rest is a position-only
/// correction: the continuous collision against the road and props
/// (`grid_world::continuous`, B3A700/B14550) moves a fast body back to its
/// time of impact without touching its velocity, up to about a metre at
/// racing speed. Drawn as it is, the car jumps by it in one frame, which the
/// owner saw as near opponents twitching half a metre (row 290). The drawn
/// pose takes the correction back as an offset that a critically damped
/// spring returns to zero over a few tenths of a second, so the car slides
/// onto its simulated path instead. The simulation is unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Correction {
    /// Offset at the tick before the latest one and after it.
    pub(crate) previous: Vec3,
    pub(crate) now: Vec3,
    /// d(offset)/dt after the latest tick.
    pub(crate) rate: Vec3,
}

impl Correction {
    /// Spring rate, 1/s: a 1.16 m correction moves the drawn car at most
    /// 5.3 m/s against its path and is under 5% after 0.4 s.
    pub(crate) const OMEGA: f32 = 12.;
    /// Residuals under this are the integrator's own (p999 is 0.08 m with
    /// wall contacts; p99 0.6 mm) and drawn as they are.
    pub(crate) const DEADBAND: f32 = 0.01;
    /// A larger move is a reset or a placement: drawn at once.
    pub(crate) const LIMIT: f32 = 3.;
    /// The same for another player's car: its copy is put at its place when it
    /// is more than 3.5 m away (`grid_tools::remote_car`), after a hit during a
    /// gap in the line, and that is no reset. AUTHORED.
    pub(crate) const REMOTE_LIMIT: f32 = 8.;

    /// Take in one tick: `moved` the car's translation over the tick,
    /// `expected` its velocity after the tick times the step, `limit` the
    /// largest correction to smooth (0: none). Returns the smoothed
    /// correction's length, if any.
    pub(crate) fn tick(&mut self, moved: Vec3, expected: Vec3, limit: f32) -> Option<f32> {
        self.previous = self.now;
        if moved == Vec3::ZERO {
            // The tick did not run (pause, hold, a retired car): hold still.
            return None;
        }
        let dt = grid_tools::source_vehicle::DELTA;
        let w = Self::OMEGA;
        let decay = (-w * dt).exp();
        let lead = self.rate + w * self.now;
        self.now = (self.now + lead * dt) * decay;
        self.rate = (self.rate - w * lead * dt) * decay;
        let residual = moved - expected;
        let length = residual.length();
        if !length.is_finite() || length > limit || !self.now.is_finite() {
            *self = Self::default();
            return None;
        }
        if length < Self::DEADBAND {
            return None;
        }
        self.now -= residual;
        Some(length)
    }
}

impl Default for ShownPoses {
    /// Without `shown_alpha` (captures, headless runs, tests) the last tick
    /// is drawn.
    fn default() -> Self {
        Self {
            previous_tick: None,
            previous: Vec::new(),
            previous_wheel_fade: Vec::new(),
            alpha: 1.,
            steps: 0,
            stage: None,
            corrections: Vec::new(),
            settled: 0,
            smooth: false,
            smoothed: 0,
            largest: 0.,
        }
    }
}

/// Translation lerped, rotation slerped; a move of more than
/// `ornament_lod::CUT_METRES` (a reset, a teleport) is drawn at once.
pub(crate) fn between_poses(previous: Mat4, now: Mat4, alpha: f32) -> Mat4 {
    interpolated_pose(previous, now, alpha).unwrap_or(now)
}

/// The tyre and rim vertices are in car space. Interpolating that frame's
/// origin makes the hub orbit it between ticks, especially at high spin.
/// Move the origin to the axle centre for the blend, then undo the offset.
pub(crate) fn between_wheel_poses(previous: Mat4, now: Mat4, anchor: Vec3, alpha: f32) -> Mat4 {
    if alpha <= 0. {
        return previous;
    }
    if alpha >= 1. {
        return now;
    }
    let shift = Mat4::from_translation(anchor);
    between_poses(previous * shift, now * shift, alpha) * Mat4::from_translation(-anchor)
}

/// `None` selects the latest tick for both the pose and its stepwise inputs.
fn interpolated_pose(previous: Mat4, now: Mat4, alpha: f32) -> Option<Mat4> {
    let (scale, r0, t0) = previous.to_scale_rotation_translation();
    let (_, r1, t1) = now.to_scale_rotation_translation();
    if alpha >= 1. || t0.distance(t1) > ornament_lod::CUT_METRES || !t0.is_finite() || !r0.is_finite() {
        return None;
    }
    Some(Mat4::from_scale_rotation_translation(scale, r0.slerp(r1, alpha), t0.lerp(t1, alpha)))
}

impl ShownPoses {
    /// Continuous scene motion follows the interval used by the cars. A
    /// pause, restart or jump cannot interpolate with an unrelated tick.
    pub(crate) fn scene_tick(&self, segment: u64, tick: u64) -> f64 {
        if let Some((s, before)) = self.previous_tick
            && s == segment
            && tick.checked_sub(before) == Some(1)
        {
            return before as f64 + f64::from(self.alpha);
        }
        tick as f64
    }

    /// The part of the latest tick a frame shows: [`Self::alpha`], or all of it
    /// while the race stands still.
    pub(crate) fn part(&self, segment: u64, tick: u64) -> f32 {
        if self.held(segment, tick) { 1. } else { self.alpha }
    }

    /// Whether the latest fixed step did not advance the race.
    pub(crate) fn held(&self, segment: u64, tick: u64) -> bool {
        self.previous_tick.is_some_and(|(s, before)| s != segment || tick.checked_sub(before) != Some(1))
    }

    /// Apply presentation offsets before deciding whether a cut skips the
    /// previous pose. Continuous and stepwise state must use the same interval.
    pub(crate) fn sample(&self, slot: usize, current: Mat4, rows: u32) -> (Mat4, u32) {
        let correction = self.corrections.get(slot).copied().unwrap_or_default();
        let moved = |mut pose: Mat4, by: Vec3| {
            pose.w_axis += by.extend(0.);
            pose
        };
        let now = moved(current, correction.now);
        let Some(previous) = self.previous.get(slot) else { return (now, rows) };
        let previous = moved(Mat4::from_cols_array(previous), correction.previous);
        match interpolated_pose(previous, now, self.alpha) {
            Some(pose) => (pose, self.previous_wheel_fade.get(slot).copied().unwrap_or(rows)),
            None => (now, rows),
        }
    }
}

/// `GRID_CORRECTION_SMOOTHING=0` draws position-only corrections as they are
/// (A/B of [`Correction`]).
pub(crate) fn correction_smoothing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var_os("GRID_CORRECTION_SMOOTHING").is_none_or(|v| v != "0"))
}

pub(crate) fn tick_interpolation() -> bool {
    settings::diagnostics().tick_interpolation
}

/// The frame's position between the last two fixed ticks (after the fixed loop).
pub(crate) fn shown_alpha(driving: Option<ResMut<Driving>>, fixed: Option<Res<Time<Fixed>>>) {
    if let (Some(mut driving), Some(fixed)) = (driving, fixed) {
        let interpolate = tick_interpolation();
        driving.shown.alpha = if interpolate { fixed.overstep_fraction().clamp(0., 1.) } else { 1. };
        driving.shown.smooth = interpolate && correction_smoothing();
        driving.settle_corrections();
    }
}

#[derive(Resource)]
pub(crate) struct Driving {
    pub(crate) shown: ShownPoses,
    pub(crate) runtime: grid_tools::source_vehicle::Runtime,
    pub(crate) geometry: Option<grid_tools::body_geometry::BodyGeometry>,
    pub(crate) paused: bool,
    pub(crate) failure: Option<String>,
    /// Cars retired after their own tick stage failed (HUD; cleared by R).
    pub(crate) notices: Vec<String>,
    pub(crate) scripted_ticks: Option<u64>,
    pub(crate) scripted: grid_tools::source_vehicle::Controls,
    /// Scripted handbrake from this tick on (validation renders).
    pub(crate) handbrake_from: Option<u64>,
    pub(crate) last_controls: Option<grid_tools::source_vehicle::Controls>,
    pub(crate) segment: u64,
    pub(crate) started: Instant,
    pub(crate) opponents: Option<Opponents>,
    /// The player's reset job (ResetLinesManager): the auto trigger and the
    /// pause menu's Reset Vehicle, the fade, the placement and the collision
    /// ghost (docs/RESET_AND_RESPAWN_RESEARCH.md 6).
    pub(crate) auto_reset: grid_tools::source_vehicle::player_reset::PlayerReset,
    /// The route's AI racing line (minimap, OSD, off-track speech, drift
    /// scoring); None in unit tests.
    pub(crate) reset_line: Option<grid_tools::ai_driver::Line>,
    /// The track tracker's line the reset job places the car on (the
    /// route's progress line); None disables resets (unit tests).
    pub(crate) reset_tracker: Option<grid_tools::source_vehicle::player_reset::ResetLine>,
}

/// Shared-world opponents. Car 0 of `multi` is a placeholder that is swapped
/// with the player runtime for each common tick.
pub(crate) struct Opponents {
    pub(crate) multi: grid_tools::source_vehicle::multi::MultiRuntime,
    pub(crate) drivers: Vec<grid_tools::ai_driver::AiDriver>,
    /// The base of `drivers`' seeds, redrawn at Restart Race when it is a
    /// race base (crate::ai_seed).
    pub(crate) ai_seed: crate::ai_seed::RaceSeed,
    pub(crate) ai: grid_tools::ai_driver::AiData,
    /// Race positions during a timed event (authored classification).
    pub(crate) standings: grid_tools::race::Standings,
    pub(crate) names: Vec<String>,
    /// Each car's race time at the split points it passed (the split pills).
    pub(crate) split_times: race_hud::SplitTimes,
    /// Scripted validation only (diagnostics autopilot with --drive-ticks): the
    /// ported AI drives the player's car.
    pub(crate) autopilot: Option<grid_tools::ai_driver::AiDriver>,
    /// Drives the player's car after the finish while the opponents race on
    /// (the original enables AI control of the finished car [I]).
    pub(crate) after_finish: Option<grid_tools::ai_driver::AiDriver>,
    /// Last throttle of each opponent (car k at k-1), for engine sound.
    pub(crate) throttles: Vec<f32>,
    /// Original race manager: catch-up and choreographer (`--ai`).
    pub(crate) pacing: grid_tools::ai_pacing::Field,
    /// The choreographer's messages of the last ticks with their segment and tick, for the
    /// race engineer (speech_sound), which runs once per frame.
    pub(crate) ai_messages: Vec<(u64, u64, grid_tools::ai_pacing::Message)>,
    /// Each opponent's AI data with its own car's statistics (car k at k-1).
    pub(crate) car_ai: Vec<grid_tools::ai_driver::AiData>,
    /// Marshal flags of a lap race (rules.xml; docs/RACE_RULES_RESEARCH.md
    /// section 3).
    pub(crate) flags: Option<grid_tools::race_flags::RaceFlags>,
    /// The player is inside an active yellow flag's zone (the HUD minimap
    /// flag, 0x6BA460).
    pub(crate) yellow_flag: bool,
    /// The civilian cars of a Midnight Touge: the last cars of `multi`,
    /// behind the race cars ([`Self::race_cars`]).
    pub(crate) traffic: Option<grid_tools::touge_traffic::Fleet>,
    /// Car 1 is another player's (`crate::online`).
    pub(crate) online: Option<Box<online::Online>>,
}

impl Opponents {
    /// The cars that race, the player's included: `multi`'s first ones.
    /// Civilian traffic has no standing, lap or place on the map.
    pub(crate) fn race_cars(&self) -> usize {
        self.standings.len()
    }

    /// Positions of every race car; car 0 is the player runtime held outside `multi`.
    pub(crate) fn positions(&self, player: &grid_tools::source_vehicle::Runtime) -> Vec<[f32; 3]> {
        std::iter::once(player)
            .chain(self.multi.cars.iter().skip(1))
            .take(self.race_cars())
            .map(|c| {
                let p = c.pose();
                [p[12], p[13], p[14]]
            })
            .collect()
    }
    /// Speed (m/s) of every race car; car 0 is the player runtime.
    pub(crate) fn speeds(&self, player: &grid_tools::source_vehicle::Runtime) -> Vec<f64> {
        std::iter::once(player)
            .chain(self.multi.cars.iter().skip(1))
            .take(self.race_cars())
            .map(|c| {
                let v = c.velocity();
                f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            })
            .collect()
    }
}

#[derive(Component)]
pub(crate) struct OpponentPart {
    pub(crate) car: usize,
    pub(crate) rest: Mat4,
    pub(crate) wheel: Option<usize>,
    /// Wheel rim or tyre: drawn in flight once the wheel is lost.
    pub(crate) lost_with_wheel: bool,
}

impl Driving {
    /// The pose of car `car` (0 the player) now.
    pub(crate) fn pose_of(&self, car: usize) -> Option<[f32; 16]> {
        match car {
            0 => Some(self.runtime.pose()),
            k => self.opponents.as_ref().and_then(|o| o.multi.cars.get(k)).map(|c| c.pose()),
        }
    }

    /// The pose car `car` (0 the player) is drawn at this frame ([`ShownPoses`]).
    /// Drawn on the car's model frame ([`camera::drawn_frame`]): the physics
    /// pose turned by the chassis matrix of the latest tick.
    pub(crate) fn shown_pose(&self, car: usize) -> Option<Mat4> {
        self.shown_sample(car, u32::MAX).map(|(pose, _)| pose)
    }

    pub(crate) fn shown_sample(&self, car: usize, rows: u32) -> Option<(Mat4, u32)> {
        if let Some(stage) = self.shown.stage.as_ref().and_then(|s| s.pose(car)) {
            return Some((stage, rows));
        }
        let (pose, rows) = self.shown.sample(car, Mat4::from_cols_array(&self.pose_of(car)?), rows);
        let runtime = match car {
            0 => Some(&self.runtime),
            k => self.opponents.as_ref().and_then(|o| o.multi.cars.get(k)),
        };
        Some((runtime.map_or(pose, |r| camera::drawn_frame(pose, camera::chassis(r))), rows))
    }

    /// The drawn offset of car `car` at the latest tick ([`Correction`]);
    /// the camera adds it to its shot before blending between ticks.
    pub(crate) fn correction_now(&self, car: usize) -> Vec3 {
        self.shown.corrections.get(car).map_or(Vec3::ZERO, |c| c.now)
    }

    /// Every car's pose before the tick about to run (or not run: then the
    /// drawn pose stays still).
    pub(crate) fn keep_previous_poses(&mut self) {
        self.settle_corrections();
        self.shown.previous_tick = Some((self.segment, self.runtime.ticks));
        let cars = self.opponents.as_ref().map_or(1, |o| o.multi.cars.len().max(1));
        self.shown.previous = (0..cars).filter_map(|car| self.pose_of(car)).collect();
        self.shown.previous_wheel_fade.clear();
        self.shown.previous_wheel_fade.extend(
            std::iter::once(&self.runtime)
                .chain(self.opponents.iter().flat_map(|o| o.multi.cars.iter().skip(1)))
                .map(ground_ao::wheel_fade),
        );
        self.shown.steps += 1;
    }

    /// Take the latest tick's position-only corrections into the drawn
    /// offsets ([`Correction`]), once per fixed step: before the next step
    /// keeps its previous poses and after the fixed loop, so a frame that ran
    /// several ticks still takes each one in.
    pub(crate) fn settle_corrections(&mut self) {
        if self.shown.settled == self.shown.steps {
            return;
        }
        self.shown.settled = self.shown.steps;
        let cars = self.shown.previous.len();
        self.shown.corrections.resize(cars, Correction::default());
        for car in 0..cars {
            let velocity = match car {
                0 => Some(self.runtime.velocity()),
                k => self.opponents.as_ref().and_then(|o| o.multi.cars.get(k)).map(|c| c.velocity()),
            };
            let (Some(now), Some(velocity)) = (self.pose_of(car), velocity) else {
                self.shown.corrections[car] = Correction::default();
                continue;
            };
            let previous = self.shown.previous[car];
            let moved = Vec3::new(now[12] - previous[12], now[13] - previous[13], now[14] - previous[14]);
            let expected = Vec3::new(velocity[0], velocity[1], velocity[2]) * grid_tools::source_vehicle::DELTA;
            let remote = car == 1 && self.opponents.as_ref().is_some_and(|o| o.online.is_some());
            let limit = match (self.shown.smooth, remote) {
                (false, _) => 0.,
                (true, false) => Correction::LIMIT,
                (true, true) => Correction::REMOTE_LIMIT,
            };
            if let Some(length) = self.shown.corrections[car].tick(moved, expected, limit) {
                self.shown.smoothed += 1;
                self.shown.largest = self.shown.largest.max(length);
                if length > 0.25 {
                    log_line!(
                        "shown_correction car={} tick={} m={:.3} smoothed={}",
                        car,
                        self.runtime.ticks,
                        length,
                        self.shown.smoothed
                    );
                }
            }
        }
    }

    pub(crate) fn report(&self, event: &str, controls: grid_tools::source_vehicle::Controls) {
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
pub(crate) struct MovingPart {
    pub(crate) rest: Mat4,
    pub(crate) wheel: Option<usize>,
    /// Wheel rim or tyre: drawn in flight once the wheel is lost.
    pub(crate) lost_with_wheel: bool,
}

#[derive(Component)]
pub(crate) struct DeformingPart {
    pub(crate) source: Mesh,
    pub(crate) raw_bind: Mat4,
    /// The fixed data of its projections (F864).
    pub(crate) dents: body_damage::Dents,
}

/// Shadow-only children follow an existing moving joint, but their own
/// topology needs the same player dent field in live driving and replays.
pub(crate) type PlayerDentMeshes<'w, 's> = Query<'w, 's, (
    &'static DeformingPart, &'static Mesh3d, &'static mut Aabb, Entity,
    Option<&'static bevy::camera::visibility::RenderLayers>,
), Without<OpponentPart>>;

/// The deformation keys drive_present last projected: the player's, then
/// each opponent's (cleared when a replay hands the meshes back).
#[derive(Resource, Default)]
pub(crate) struct DeformationPresentation(pub(crate) Option<Vec<u32>>, pub(crate) Vec<Option<Vec<u32>>>);

/// Opponent dents leave the frames that run a physics tick (F887): such a
/// frame already carries the tick, so a changed opponent field is projected
/// in the next frame, which usually runs none. Never more than one frame
/// late: a frame after a deferring one projects whether it ticked or not.
/// Only the drawn meshes of the opponents wait; the simulation's damage and
/// the player's dents are as before. `GRID_DENT_SPREAD=0` projects at once.
#[derive(Default)]
pub(crate) struct DentSpread {
    pub(crate) enabled: Option<bool>,
    pub(crate) ticks: u64,
    /// The last frame left a changed field for this one.
    pub(crate) deferred: bool,
}

impl DentSpread {
    /// Whether this frame defers opponent dents; `ticks` is the run's fixed
    /// tick count, so a change since the last frame means a tick ran.
    pub(crate) fn defer(&mut self, ticks: u64) -> bool {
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

/// Body dents of one opponent part, projected from that car's own field.
#[derive(Component)]
pub(crate) struct OpponentDeforming(pub(crate) DeformingPart);

/// `project` over `inputs` on the compute pool, one task per input (better
/// balanced than one chunk per thread: part sizes differ widely); the results
/// keep the input order. Body dents of the player's car and of the opponents.
pub(crate) fn on_compute_pool<T: Sync, R: Send + 'static>(inputs: &[T], project: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let project = &project;
    bevy::tasks::ComputeTaskPool::get().scope(|scope| {
        for input in inputs {
            scope.spawn(async move { project(input) });
        }
    })
}

/// Writes a dented part's projection, for the player's car and the
/// opponents alike. A batched part (`hidden`) is drawn by its batch: its own
/// buffer on the GPU keeps the old vertices until it leaves
/// (car_batch::Demoted), and the write, recorded there without a change
/// event, makes the batch stream the moved vertices (`GRID_DENT_QUIET=0`: with the event, as before backlog row
/// 458). The caller keeps the part's `Aabb` current. Any other part
/// streams its moved vertices over its own GPU buffer (mesh_stream::replace)
/// instead of being prepared and uploaded whole. `fast` false (comparisons)
/// replaces every mesh as before.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_dent(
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
        if !keep_render_copies() {
            mesh.asset_usage = RenderAssetUsages::MAIN_WORLD;
        }
        demoted.0.insert(entity, handle.id());
        if quiet_dents() {
            // Nothing draws this mesh now: the event's only
            // reader would be the batch, which reads Demoted instead.
            demoted.1.insert(handle.id());
            if let Some(stream) = stream {
                stream.mesh_sort_centre(handle.id(), bounds.center.into());
            }
            if let Some(target) = meshes.get_mut_untracked(handle) {
                *target = mesh;
            }
            return;
        }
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

/// [`write_dent`] of a projection that changes only the positions and
/// normals of the drawn mesh (`body_damage::Change::Vertices`), in the fast
/// path: the two attributes are swapped in place when the drawn mesh already
/// has the usage the whole mesh would get, so the rest of it is neither
/// copied, compared nor dropped on this thread; otherwise the whole mesh is
/// built from `source` and written. Either way the asset, its change event
/// and the GPU writes are those of [`write_dent`] with the whole mesh
/// (F1581).
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_dent_vertices(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    (positions, normals): (Vec<[f32; 3]>, Vec<[f32; 3]>),
    (source, moved): (&Mesh, bool),
    entity: Entity,
    hidden: bool,
    demoted: Option<&mut car_batch::Demoted>,
    stream: Option<&mesh_stream::MeshStream>,
    bounds: Aabb,
) {
    let demote = hidden && demoted.is_some() && !keep_render_copies();
    let usage = if demote { RenderAssetUsages::MAIN_WORLD } else { source.asset_usage };
    if !meshes.get(handle).is_some_and(|drawn| drawn.asset_usage == usage) {
        let mesh = body_damage::Change::Vertices(positions, normals).into_mesh(source, moved);
        write_dent(meshes, handle, mesh, entity, hidden, demoted, stream, bounds, true);
        return;
    }
    let Some(demoted) = demoted.filter(|_| hidden) else {
        mesh_stream::replace_vertices(meshes, handle, positions, normals, stream, bounds.center.into());
        return;
    };
    let edit = |mesh: &mut Mesh| {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    };
    demoted.0.insert(entity, handle.id());
    if let Some(stream) = stream {
        stream.mesh_sort_centre(handle.id(), bounds.center.into());
    }
    if quiet_dents() {
        demoted.1.insert(handle.id());
        if let Some(target) = meshes.get_mut_untracked(handle) {
            edit(target);
        }
    } else if let Some(mut target) = meshes.get_mut(handle) {
        edit(&mut target);
    }
}

/// Whether a batched part's mesh keeps its render copy while its dents reach
/// only the batch: when the part leaves, its vertices are streamed over that
/// copy. `GRID_DENT_KEEP=0` drops the copy at the first dent, and the part
/// that leaves is prepared and uploaded whole (rows 605 and 611).
pub(crate) fn keep_render_copies() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| quiet_dents() && crate::dev::var("GRID_DENT_KEEP").map_or(true, |v| v != "0"))
}

/// Whether a batched part's dent is written without its change event
/// (`GRID_DENT_QUIET=0` sends it, for timing comparisons).
fn quiet_dents() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_DENT_QUIET").map_or(true, |v| v != "0"))
}

/// One opponent part's dents: its mesh and bounds, none when the field is
/// refused (the part keeps its mesh).
pub(crate) fn project_dent(
    &(entity, source, field): &(Entity, &DeformingPart, &grid_tools::body_deformation::Field),
) -> (Entity, Option<(Mesh, Aabb)>) {
    let projected = body_damage::project(&source.source, source.raw_bind, field)
        .ok()
        .and_then(|mesh| mesh.compute_aabb().map(|bounds| (mesh, bounds)));
    (entity, projected)
}

/// Wheel rim and tyre joints leave with a detached wheel (9FA6E0 detaches the
/// wheel part; 9D9F80 sizes its body by the tyre); discs stay on the hub.
pub(crate) fn lost_with_wheel(joint: &str) -> bool {
    joint
        .split_once('_')
        .is_some_and(|(_, name)| name.starts_with("wheel_") || name.starts_with("tyre_"))
}

/// The brake caliper of a wheel record (`<lod>_hub_caliper_<side>`): on a
/// car that sets `m_calipers_come_off_with_wheels` it leaves with the lost
/// wheel as debris of its own (grid_tools::loose_wheel::spawn_caliper).
#[derive(Component, Clone, Copy)]
pub(crate) struct Caliper(pub(crate) usize);

impl Caliper {
    pub(crate) fn of(joint: &str) -> Option<Self> {
        let (_, name) = joint.split_once('_')?;
        let side = name.strip_prefix("hub_caliper_")?;
        ["bl", "br", "fl", "fr"].iter().position(|s| *s == side).map(Self)
    }
}

pub(crate) fn wheel_joint(joint: &[u8]) -> Option<usize> {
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
pub(crate) fn wheel_motion(wheel: grid_tools::source_vehicle::WheelPose) -> Mat4 {
    hub_motion(&wheel)
        * Mat4::from_rotation_x(wheel.phase)
        * Mat4::from_translation(-Vec3::from_array(wheel.anchor))
}

/// The hub's place and rotation: everything of a wheel but its spin.
fn hub_motion(wheel: &grid_tools::source_vehicle::WheelPose) -> Mat4 {
    let anchor = Vec3::from_array(wheel.anchor);
    let center = anchor
        + Vec3::from_array(wheel.deformation_translation)
        + Vec3::from_array(wheel.axis) * wheel.displacement
        + Vec3::X * wheel.shift;
    Mat4::from_translation(center) * Mat4::from_cols_array_2d(&wheel.hub())
}

/// The brake caliper's motion on its car: the wheel's steering yaw, lean,
/// wobble and suspension travel without the spin. 9FA6E0's attached branch turns the
/// caliper node (0x33 + i) by atan(+19BC / +19B8) and moves it with the wheel
/// centre, on every car (row 184, docs/WHEEL_DETACHMENT.md section 5).
pub(crate) fn caliper_motion(wheel: grid_tools::source_vehicle::WheelPose) -> Mat4 {
    hub_motion(&wheel) * Mat4::from_translation(-Vec3::from_array(wheel.anchor))
}

/// A car part's motion on its car from the wheel and caliper motions of the
/// frame: a wheel part spins with its wheel, a caliper follows it without
/// the spin, and every other part keeps its bind pose.
pub(crate) fn part_motion(
    wheel: Option<usize>,
    caliper: Option<&Caliper>,
    wheels: &[Mat4; 4],
    calipers: &[Mat4; 4],
) -> Mat4 {
    match (wheel, caliper) {
        (Some(i), _) => wheels[i],
        (None, Some(&Caliper(i))) => calipers[i],
        (None, None) => Mat4::IDENTITY,
    }
}

/// [`part_motion`] from the wheel poses, for a single part.
pub(crate) fn pose_part_motion(
    wheel: Option<usize>,
    caliper: Option<&Caliper>,
    poses: [grid_tools::source_vehicle::WheelPose; 4],
) -> Mat4 {
    match (wheel, caliper) {
        (Some(i), _) => wheel_motion(poses[i]),
        (None, Some(&Caliper(i))) => caliper_motion(poses[i]),
        (None, None) => Mat4::IDENTITY,
    }
}

#[cfg(test)]
mod correction_tests {
    use super::Correction;
    use bevy::math::Vec3;

    const DT: f32 = grid_tools::source_vehicle::DELTA;

    #[test]
    fn crowd_and_scenery_follow_the_drawn_interval_but_never_blend_across_a_cut() {
        let mut shown = super::ShownPoses::default();
        assert_eq!(shown.scene_tick(3, 0), 0.);
        shown.previous_tick = Some((3, 99));
        assert_eq!(shown.scene_tick(3, 100), 100.);
        for alpha in [0., 0.25, 0.5, 0.75] {
            shown.alpha = alpha;
            assert_eq!(shown.scene_tick(3, 100), 99. + f64::from(alpha));
            assert_eq!(shown.scene_tick(3, 99), 99.);
            // Held at the tick before, the latest tick is shown whole.
            assert_eq!([100, 99].map(|tick| shown.part(3, tick)), [alpha, 1.]);
            assert_eq!(shown.scene_tick(3, 72), 72.);
            assert_eq!(shown.scene_tick(3, 200), 200.);
            assert_eq!(shown.scene_tick(4, 100), 100.);
        }
    }

    /// The row 290 tick (Le Mans 24, tick 4242): 1.16 m back and aside at
    /// 93 m/s. The drawn path stays within a few centimetres of a straight
    /// line per tick and the offset is gone within half a second.
    #[test]
    fn a_position_only_correction_is_drawn_smoothly() {
        let velocity = Vec3::new(26.7, 0.13, 88.8);
        let residual = Vec3::new(-0.42, -0.01, 0.63) - velocity * DT;
        let residual = residual.normalize() * 1.159;
        let mut c = Correction::default();
        let mut sim = Vec3::ZERO;
        let mut drawn = vec![Vec3::ZERO];
        for tick in 1..=40 {
            let jump = if tick == 3 { residual } else { Vec3::ZERO };
            let moved = velocity * DT + jump;
            sim += moved;
            let smoothed = c.tick(moved, velocity * DT, Correction::LIMIT);
            assert_eq!(smoothed.is_some(), tick == 3);
            drawn.push(sim + c.now);
        }
        // Second difference of the drawn path per tick (raw: 1.16 m).
        let worst = drawn.windows(3).map(|w| (w[2] - 2. * w[1] + w[0]).length()).fold(0., f32::max);
        assert!(worst < 0.05, "worst second difference {worst}");
        assert!(c.now.length() < 0.02 * 1.159, "left {}", c.now.length());
    }

    /// Another player's car put 6 m aside: drawn as a slide, over within a
    /// second. An opponent of one's own world is drawn there at once.
    #[test]
    fn another_players_car_slides_to_its_place() {
        let v = Vec3::new(0., 0., 50.) * DT;
        let mut c = Correction::default();
        assert_eq!(c.tick(v + Vec3::X * 6., v, Correction::LIMIT), None);
        assert_eq!(c.now, Vec3::ZERO);
        assert!(c.tick(v + Vec3::X * 6., v, Correction::REMOTE_LIMIT).is_some());
        assert!((c.now.x + 6.).abs() < 1e-3);
        let mut before = c.now.x;
        for _ in 0..62 {
            c.tick(v, v, Correction::REMOTE_LIMIT);
            assert!(c.now.x >= before && c.now.x <= 0. && c.now.x - before < 0.45, "{before} {}", c.now.x);
            before = c.now.x;
        }
        assert!(c.now.length() < 0.01, "left {}", c.now.length());
    }

    #[test]
    fn small_residuals_resets_and_stills_are_drawn_as_they_are() {
        let v = Vec3::new(0., 0., 50.) * DT;
        let mut c = Correction::default();
        assert_eq!(c.tick(v + Vec3::splat(0.003), v, Correction::LIMIT), None);
        assert_eq!(c, Correction::default());
        // A reset (larger than LIMIT) clears any offset at once.
        assert!(c.tick(v + Vec3::X, v, Correction::LIMIT).is_some());
        assert_eq!(c.tick(v + Vec3::X * 10., v, Correction::LIMIT), None);
        assert_eq!(c, Correction::default());
        // Smoothing off: nothing is kept.
        assert_eq!(c.tick(v + Vec3::X, v, 0.), None);
        assert_eq!(c.now, Vec3::ZERO);
        // A tick that did not run holds the offset still.
        c.tick(v + Vec3::X, v, Correction::LIMIT);
        let held = c.now;
        c.tick(Vec3::ZERO, v, Correction::LIMIT);
        assert_eq!((c.previous, c.now), (held, held));
    }
}

#[cfg(test)]
mod dent_tests {
    use super::*;
    use bevy::asset::AssetPlugin;
    use bevy::mesh::{Indices, PrimitiveTopology};

    fn part(lift: f32) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0f32, 0., 0.], [1., lift, 0.], [0., 1., 0.]])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 0., 1.]; 3])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
    }

    /// A batched part's dent reaches its batch through Demoted, without the
    /// change event that would make Bevy revisit every mesh entity (row 458).
    #[test]
    fn a_batched_parts_dent_is_recorded_without_a_change_event() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>();
        let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(part(0.));
        app.update();
        let entity = app.world_mut().spawn_empty().id();
        let mut demoted = car_batch::Demoted::default();
        let dented = part(0.5);
        let bounds = dented.compute_aabb().unwrap();
        let stream = mesh_stream::MeshStream::default();
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        write_dent(&mut meshes, &handle, dented, entity, true, Some(&mut demoted), Some(&stream), bounds, true);
        assert_eq!(demoted.0.get(&entity), Some(&handle.id()));
        assert!(demoted.1.contains(&handle.id()));
        let written = meshes.get(&handle).unwrap();
        assert_eq!(written.asset_usage, part(0.).asset_usage);
        assert_eq!(
            written.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().get_bytes(),
            part(0.5).attribute(Mesh::ATTRIBUTE_POSITION).unwrap().get_bytes()
        );
        assert_eq!(stream.queued_mesh_centre(handle.id()), Some(bounds.center.into()));
        app.update();
        let events = app.world().resource::<Messages<AssetEvent<Mesh>>>();
        assert!(!events.iter_current_update_messages().any(|e| matches!(e, AssetEvent::Modified { .. })));
    }
}
