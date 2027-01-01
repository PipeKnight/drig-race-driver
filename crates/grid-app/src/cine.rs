//! Diagnostic cinematic capture (row 117 demo, F736). `GRID_CINE=SCRIPT` with
//! `--drive --drive-ticks N --render OUT.png --render-fps FPS` replays a
//! playtest log's player inputs tick by tick (the simulation is deterministic,
//! as Flashback relies on), draws the cars between ticks, and saves every
//! frame of a window with a keyframed camera and a speed ramp. Off unless the
//! variable is set; never part of play. Use the same script with
//! `--headless --drive --drive-ticks N` to check the simulation without
//! creating a frame directory or applying the camera and speed ramp.
//!
//! Script lines (`#` comments):
//! - `inputs PATH [SEGMENT]`: a grid-app log; its `drive_input` records of
//!   SEGMENT (default 0). A later segment (after R) starts from the same
//!   state as a fresh start, so its race replays from the start too.
//! - `start CAR POSE16 LINEAR4 ANGULAR4`: optional moving starts for a
//!   multi-car shot, in grid-opponent-race state injection order. Staged
//!   opponents coast. With no inputs the player coasts as well.
//! - `path CAR FILE`: puts the car on a recorded drive, for pictures from the same
//!   places as a recording. Each line of FILE is `TICK POSE16 LINEAR4 ANGULAR4`,
//!   in ascending ticks; the car takes that state before the tick and drives
//!   freely on ticks without a line. Needs a race with opponents, like `start`.
//! - `hud`: the race display stays in the pictures. With `GRID_AUTOPILOT=1` a
//!   script needs no inputs, starts or paths.
//! - `back FROM TO`: for these ticks the game's own view looks back.
//! - `frames DIR`: new directory for `00000.png`...
//! - `window FROM TO`: the ticks whose frames are saved.
//! - `key TICK MODE X Y Z LX LY LZ SPEED`: camera keyframe. MODE `abs` puts
//!   the eye at world X Y Z, `rel` at the player car's position plus X Y Z
//!   (world axes); the camera looks at the car plus LX LY LZ. `game` leaves
//!   the game's own view (the saved camera, such as head-cam) until the next
//!   key, which then cuts in; its X..LZ are ignored. SPEED is simulation time
//!   per output time (0.25 = quarter speed). Between keys the eye, look offset
//!   and speed blend with a smoothstep.
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use grid_tools::source_vehicle::Controls;
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy)]
struct Key {
    tick: f32,
    relative: bool,
    /// The game's own camera stays (`game` mode).
    game: bool,
    eye: Vec3,
    look: Vec3,
    speed: f32,
}

struct Start {
    car: usize,
    pose: [f32; 16],
    linear: [f32; 4],
    angular: [f32; 4],
}

fn parse_start(fields: &[&str]) -> Result<Start, Box<dyn std::error::Error>> {
    if fields.len() != 25 {
        return Err("GRID_CINE: a state needs CAR or TICK, POSE16 LINEAR4 ANGULAR4".into());
    }
    let data: Vec<f32> = fields[1..].iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
    if data.iter().any(|v| !v.is_finite()) {
        return Err("GRID_CINE: non-finite state".into());
    }
    Ok(Start {
        car: fields[0].parse()?,
        pose: data[..16].try_into()?,
        linear: data[16..20].try_into()?,
        angular: data[20..].try_into()?,
    })
}

/// One car's recorded drive: its state before each listed tick.
struct Path {
    car: usize,
    /// (tick, state); the state's own `car` field repeats `car`.
    rows: Vec<(u64, Start)>,
}

fn parse_path(car: usize, text: &str) -> Result<Path, Box<dyn std::error::Error>> {
    let mut rows = Vec::<(u64, Start)>::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let state = parse_start(&line.split_whitespace().collect::<Vec<_>>())?;
        let tick = state.car as u64;
        if rows.last().is_some_and(|(last, _)| *last >= tick) {
            return Err("GRID_CINE: path ticks must ascend".into());
        }
        rows.push((tick, Start { car, ..state }));
    }
    Ok(Path { car, rows })
}

#[derive(Resource)]
pub struct Cine {
    /// Player controls per tick, index 0 = tick 1.
    controls: Vec<Controls>,
    starts: Vec<Start>,
    paths: Vec<Path>,
    keys: Vec<Key>,
    /// The race display stays (`hud`).
    hud: bool,
    /// The ticks that look back (`back`).
    back: Option<(u64, u64)>,
    window: (u64, u64),
    directory: PathBuf,
    fps: f32,
    saved: u32,
    requested: u32,
    reported: bool,
}

impl Cine {
    pub fn from_env(fps: Option<u32>, headless: bool) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let Some(script) = crate::dev::var_os("GRID_CINE") else {
            return Ok(None);
        };
        let fps = if headless { 0. } else { fps.ok_or("GRID_CINE needs --render-fps")? as f32 };
        let (mut controls, mut keys, mut window, mut directory) = (Vec::new(), Vec::new(), None, None);
        let (mut hud, mut back) = (false, None);
        let mut starts = Vec::<Start>::new();
        let mut paths = Vec::<Path>::new();
        for line in grid_formats::game_fs::read_to_string(&script)?.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            match w.first().copied() {
                Some("inputs") => {
                    let segment = w.get(2).map_or(Ok(0), |s| s.parse())?;
                    controls = read_inputs(w.get(1).ok_or("inputs PATH [SEGMENT]")?, segment)?;
                }
                Some("start") => {
                    let start = parse_start(&w[1..])?;
                    if starts.iter().any(|s| s.car == start.car) {
                        return Err("GRID_CINE: duplicate car start".into());
                    }
                    starts.push(start);
                }
                Some("path") if w.len() == 3 => {
                    paths.push(parse_path(w[1].parse()?, &grid_formats::game_fs::read_to_string(w[2])?)?);
                }
                Some("hud") => hud = true,
                Some("back") if w.len() == 3 => back = Some((w[1].parse()?, w[2].parse()?)),
                Some("frames") => directory = Some(PathBuf::from(w.get(1).ok_or("frames DIR")?)),
                Some("window") if w.len() == 3 => window = Some((w[1].parse()?, w[2].parse()?)),
                Some("key") if w.len() == 10 => {
                    let n: Vec<f32> = w[3..].iter().map(|v| v.parse()).collect::<Result<_, _>>()?;
                    if !matches!(w[2], "abs" | "rel" | "game") {
                        return Err(format!("GRID_CINE: key mode {:?} is not abs, rel or game", w[2]).into());
                    }
                    keys.push(Key {
                        tick: w[1].parse()?,
                        relative: w[2] == "rel",
                        game: w[2] == "game",
                        eye: Vec3::new(n[0], n[1], n[2]),
                        look: Vec3::new(n[3], n[4], n[5]),
                        speed: n[6],
                    });
                }
                None => {}
                Some(word) if word.starts_with('#') => {}
                _ => return Err(format!("GRID_CINE: bad line {line:?}").into()),
            }
        }
        let directory = directory.ok_or("GRID_CINE: no frames line")?;
        let driven = crate::settings::diagnostics().autopilot;
        if (!driven && controls.is_empty() && starts.is_empty() && paths.is_empty()) || keys.is_empty() {
            return Err("GRID_CINE: needs inputs, starts, paths or the autopilot and at least one key".into());
        }
        keys.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        let window = window.ok_or("GRID_CINE: no window line")?;
        if !headless {
            std::fs::create_dir(&directory)?; // Never overwrite a previous sequence.
        }
        println!(
            "cine enabled=true input_ticks={} keys={} directory={}",
            controls.len(),
            keys.len(),
            directory.display()
        );
        Ok(Some(Self {
            controls,
            starts,
            paths,
            keys,
            hud,
            back,
            window,
            directory,
            fps,
            saved: 0,
            requested: 0,
            reported: false,
        }))
    }

    /// The logged player controls of `tick` (the last record at or before it; past the
    /// last record the player still holds it, as in the race and in `grid-soak replay-log`).
    pub fn controls(&self, tick: u64) -> Option<Controls> {
        let index = usize::try_from(tick.checked_sub(1)?).ok()?;
        Some(self.controls.get(index).or(self.controls.last()).copied().unwrap_or_default())
    }

    pub fn looks_back(&self, tick: u64) -> bool {
        self.back.is_some_and(|(from, to)| (from..to).contains(&tick))
    }

    pub fn staged(&self) -> bool {
        !self.starts.is_empty() || !self.paths.is_empty()
    }

    /// Starts stage the initial state only, paths every listed tick. Contacts and damage use the normal solver.
    pub fn stage(
        &self,
        multi: &mut grid_tools::source_vehicle::multi::MultiRuntime,
        controls: &mut [Controls],
    ) -> Result<(), grid_world::Error> {
        if multi.ticks == 0 {
            for s in &self.starts {
                multi.set_moving_state(s.car, s.pose, s.linear, s.angular)?;
            }
        }
        for path in &self.paths {
            if let Ok(i) = path.rows.binary_search_by_key(&multi.ticks, |(tick, _)| *tick) {
                let s = &path.rows[i].1;
                multi.set_moving_state(s.car, s.pose, s.linear, s.angular)?;
            }
        }
        for car in self.starts.iter().map(|s| s.car).chain(self.paths.iter().map(|p| p.car)) {
            if car != 0 {
                controls[car] = Controls::default();
            }
        }
        Ok(())
    }

    /// Use the same interpolated tick as the visible car, one tick behind physics.
    pub fn shot(&self, tick: u64, alpha: f32, car: Vec3, base: crate::camera::Shot) -> Option<crate::camera::Shot> {
        let t = tick as f32 - 1. + alpha;
        if self.game_view(t) {
            return None;
        }
        let (eye, look, _) = self.at(t, car);
        let rotation = Transform::from_translation(eye).looking_at(look, Vec3::Y).rotation;
        Some(crate::camera::Shot { eye, rotation, ..base })
    }

    /// Whether the key in force at fractional tick `t` keeps the game's view.
    fn game_view(&self, t: f32) -> bool {
        self.keys.iter().rev().find(|k| k.tick <= t).unwrap_or(&self.keys[0]).game
    }

    /// Camera key blended at fractional tick `t`.
    fn at(&self, t: f32, car: Vec3) -> (Vec3, Vec3, f32) {
        let eye = |k: &Key| if k.relative { car + k.eye } else { k.eye };
        let first = &self.keys[0];
        let Some(i) = self.keys.iter().position(|k| k.tick > t) else {
            let k = self.keys.last().unwrap_or(first);
            return (eye(k), car + k.look, k.speed);
        };
        if i == 0 {
            return (eye(first), car + first.look, first.speed);
        }
        let (a, b) = (&self.keys[i - 1], &self.keys[i]);
        let x = ((t - a.tick) / (b.tick - a.tick)).clamp(0., 1.);
        let s = x * x * (3. - 2. * x);
        (eye(a).lerp(eye(b), s), car + a.look.lerp(b.look, s), a.speed + (b.speed - a.speed) * s)
    }
}

fn read_inputs(path: &str, segment: u32) -> Result<Vec<Controls>, Box<dyn std::error::Error>> {
    let prefix = format!("drive_input version=1 segment={segment} ");
    let mut records: Vec<(u64, Controls)> = Vec::new();
    for line in grid_formats::game_fs::read_to_string(path)?.lines() {
        let Some(rest) = line.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let field = |name: &str| {
            rest.split_whitespace()
                .find_map(|w| w.strip_prefix(name)?.strip_prefix('='))
                .ok_or(format!("drive_input without {name}"))
        };
        records.push((
            field("tick")?.parse()?,
            Controls {
                throttle: field("throttle")?.parse()?,
                brake: field("brake")?.parse()?,
                steering: field("steering")?.parse()?,
                handbrake: field("handbrake")?.parse()?,
            },
        ));
    }
    let last = records.last().map_or(0, |r| r.0);
    let mut out = Vec::new();
    let mut current = Controls::default();
    let mut next = records.iter().peekable();
    for tick in 1..=last {
        while let Some(&&(t, c)) = next.peek() {
            if t > tick {
                break;
            }
            current = c;
            next.next();
        }
        out.push(current);
    }
    Ok(out)
}

/// Decide in First, before time advances. Restore can finish later in this
/// same frame; neither the script nor the screenshot should run on that frame.
pub fn pace(
    cine: Res<Cine>,
    driving: Res<crate::Driving>,
    mut strategy: ResMut<TimeUpdateStrategy>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    probes: Option<Res<crate::water_probe::Capture>>,
    cube: Option<Res<crate::scene_probe::Cube>>,
) {
    // The static probes also run (with the sun's shadows off) when the
    // pipeline warm-up is explicitly disabled. Keep rendering to finish them.
    if warmup.is_some_and(|w| !w.ready())
        || probes.is_some_and(|p| !p.done())
        || cube.is_some_and(|c| !c.ready())
    {
        *strategy = TimeUpdateStrategy::ManualDuration(Duration::ZERO);
        return;
    }
    let t = driving.runtime.ticks as f32;
    let car = driving.shown_pose(0).map_or(Vec3::ZERO, |m| m.w_axis.truncate());
    let (_, _, speed) = cine.at(t, car);
    *strategy = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(speed.max(0.01) / cine.fps));
}

/// Hide the HUD and capture the view already published in drive_present.
pub fn shoot(
    mut commands: Commands,
    mut cine: ResMut<Cine>,
    driving: Res<crate::Driving>,
    capture: Res<crate::Capture>,
    time: Res<Time<Real>>,
    mut hud: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
) {
    if time.delta().is_zero() {
        return;
    }
    // A clean picture: the HUD's root nodes stay hidden.
    if !cine.hud {
        for mut visibility in &mut hud {
            *visibility = Visibility::Hidden;
        }
    }
    if driving.shown_pose(0).is_none() {
        return;
    }
    let (from, to) = cine.window;
    let tick = driving.runtime.ticks;
    let Some(target) = &capture.target else {
        return;
    };
    if tick > to && !cine.reported {
        cine.reported = true;
        println!("cine_summary requested={} saved_so_far={} directory={}", cine.requested, cine.saved, cine.directory.display());
    }
    if tick < from || tick > to {
        return;
    }
    let path = cine.directory.join(format!("{:05}.png", cine.requested));
    cine.requested += 1;
    commands
        .spawn(Screenshot::image(target.clone()))
        .observe(move |event: On<ScreenshotCaptured>, mut cine: ResMut<Cine>| {
            let saved = event
                .image
                .clone()
                .try_into_dynamic()
                .map_err(|e| format!("{e:?}"))
                .and_then(|image| image.to_rgb8().save(&path).map_err(|e| e.to_string()));
            match saved {
                Ok(()) => cine.saved += 1,
                Err(error) => error!("cine frame {}: {error}", path.display()),
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_start_is_a_complete_finite_pose_and_two_velocities() {
        let mut fields = ["0"; 25];
        fields[0] = "2";
        fields[13] = "42";
        fields[17] = "60";
        fields[22] = "-1";
        let s = parse_start(&fields).unwrap();
        assert_eq!((s.car, s.pose[12], s.linear[0], s.angular[1]), (2, 42., 60., -1.));
        assert!(parse_start(&fields[1..]).is_err());
        fields[22] = "NaN";
        assert!(parse_start(&fields).is_err());
    }

    #[test]
    fn a_path_keeps_its_ticks_and_car() {
        let line = |tick: u64, x: f32| format!("{tick} {}{x} 0 0 1 {}", "0 ".repeat(12), "0 ".repeat(8));
        let path = parse_path(1, &[line(3, 5.), line(4, 6.)].join("\n")).unwrap();
        assert_eq!((path.car, path.rows.len(), path.rows[1].0, path.rows[1].1.pose[12]), (1, 2, 4, 6.));
        assert!(path.rows.iter().all(|(_, s)| s.car == 1));
        assert!(parse_path(1, &[line(4, 5.), line(4, 6.)].join("\n")).is_err());
    }

    #[test]
    fn inputs_hold_the_last_record_and_keys_blend() {
        let dir = std::env::temp_dir().join(format!("cine-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("a.log");
        std::fs::write(
            &log,
            "drive_input version=1 segment=0 tick=1 throttle=0 brake=0 steering=0 handbrake=true shift=- hold=1\n\
             drive_input version=1 segment=0 tick=4 throttle=1 brake=0 steering=-1 handbrake=false shift=- hold=0\n\
             drive_input version=1 segment=1 tick=1 throttle=0 brake=1 steering=0 handbrake=false shift=- hold=0\n\
             drive_input version=1 segment=1 tick=2 throttle=0 brake=0 steering=1 handbrake=false shift=- hold=0\n",
        )
        .unwrap();
        let later = read_inputs(log.to_str().unwrap(), 1).unwrap();
        assert!(later.len() == 2 && later[0].brake == 1. && later[1].steering == 1.);
        let controls = read_inputs(log.to_str().unwrap(), 0).unwrap();
        assert_eq!(controls.len(), 4);
        assert!(controls[2].handbrake && controls[3].throttle == 1. && controls[3].steering == -1.);
        let key = |tick, speed| Key { tick, relative: true, game: false, eye: Vec3::X * tick, look: Vec3::ZERO, speed };
        let cine = Cine {
            controls,
            starts: Vec::new(),
            paths: Vec::new(),
            keys: vec![key(0., 1.), key(10., 0.25)],
            hud: false,
            back: None,
            window: (0, 1),
            directory: dir.clone(),
            fps: 30.,
            saved: 0,
            requested: 0,
            reported: false,
        };
        assert_eq!(cine.controls(5).unwrap().steering, -1.); // past the log: still held
        let (eye, _, speed) = cine.at(5., Vec3::Y);
        assert!((eye - Vec3::new(5., 1., 0.)).length() < 1e-5 && (speed - 0.625).abs() < 1e-6);
        let game = Cine { keys: vec![Key { game: true, ..key(0., 1.) }, key(10., 1.)], ..cine };
        assert!(game.game_view(-1.) && game.game_view(9.9) && !game.game_view(10.));
        let base = crate::camera::Shot { eye: Vec3::Y, rotation: Quat::IDENTITY, fov: 1., near: Some(0.1) };
        assert_eq!(game.shot(10, 0.9, Vec3::Y, base), None);
        let shot = game.shot(11, 0., Vec3::Y, base).unwrap();
        assert_eq!(shot.eye, Vec3::new(10., 1., 0.));
        assert!((shot.rotation * Vec3::NEG_Z + Vec3::X).length() < 1e-5);
        assert_eq!((shot.fov, shot.near), (base.fov, base.near));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
