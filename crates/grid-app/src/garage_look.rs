//! AUTHORED: the free look of View Car (owner's wish, 31 December 2026; the
//! original has only the flight, docs/GARAGE_WORLD.md "The free look"). The
//! player turns round the car, tilts and zooms.
//!
//! The eye rides on a rounded box that holds the whole car. Far away it looks
//! at the middle of the car; the nearer it is, the more it looks straight at
//! the panel in front of it, so that every part can be seen close up. How far
//! it may go back in each direction follows from the garage's own geometry.
use bevy::{mesh::VertexAttributeValues, prelude::*};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::garage_world::Pose;
use crate::scene_load::Car;

/// Nearest and farthest from the rounded box, in metres.
const NEAR: f32 = 0.3;
const FAR: f32 = 4.;
/// Nearer only where a thing of the garage stands closer than that.
const LEAST: f32 = 0.08;
/// Between these distances the view turns from the car's middle to the panel.
const TURNS: [f32; 2] = [0.4, 2.4];
/// The field of view close up and far away, in degrees.
const FOV: [f32; 2] = [28., 40.];
/// The widest lens, where the garage holds the eye nearer than the player
/// wants it.
const WIDE: f32 = 62.;
/// The eye's least height over the floor.
const FLOOR: f32 = 0.25;
/// What is lower counts as floor.
const FLAT: f32 = 0.12;
/// Of the angle upwards from the car's middle.
const PITCH: [f32; 2] = [-0.35, 1.25];
/// The room's cells, how far round the car they reach and how high.
const CELL: f32 = 0.08;
const REACH: f32 = 7.;
const HEIGHT: f32 = 5.;
/// Cells the eye keeps away from everything, 0.24 to 0.32 m; between two
/// measured directions it may come one nearer.
const MARGIN: usize = 3;
/// Directions the way back is measured in.
const YAWS: usize = 144;
const PITCHES: usize = 40;
/// How fast the way back may shrink from one direction to the next, in metres
/// a radian: past a column the eye draws in gently.
const SLOPE: f32 = 5.;
/// How fast the view follows the hand, a second.
const FOLLOW: f32 = 12.;
/// Seconds from the flight's view to the player's own, and the most metres a
/// second for a far way.
const SETTLE: f32 = 0.9;
const PACE: f32 = 3.5;

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// What stands round the first slot: cells the eye may not enter.
pub(crate) struct Room {
    corner: Vec3,
    size: [usize; 3],
    /// 0 free, 1 within the margin, 2 nearer.
    solid: Vec<u8>,
}

/// The triangles of the parts `keep` wants, in the world.
fn triangles(car: &Car, keep: impl Fn(&str) -> bool, mut each: impl FnMut([Vec3; 3])) {
    for part in car.parts.iter().filter(|part| keep(&part.material)) {
        let Some(VertexAttributeValues::Float32x3(points)) = part.mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
        let Some(indices) = part.mesh.indices() else { continue };
        for matrix in &part.matrices {
            let points: Vec<Vec3> = points.iter().map(|p| matrix.transform_point3(Vec3::from_array(*p))).collect();
            let mut ends = indices.iter().filter_map(|i| points.get(i).copied());
            while let (Some(a), Some(b), Some(c)) = (ends.next(), ends.next(), ends.next()) {
                each([a, b, c]);
            }
        }
    }
}

/// The car on the first slot; everything else is the room.
fn shown(material: &str) -> bool {
    crate::car_load::part_model(material) == Some(0)
}

impl Room {
    fn across() -> usize {
        (2. * REACH / CELL) as usize
    }

    /// The lowest and the highest corner of the room round `at`.
    fn ends(at: Vec3) -> [Vec3; 2] {
        let corner = at - Vec3::new(REACH, 0., REACH);
        let across = Self::across() as f32;
        [corner, corner + Vec3::new(across, (HEIGHT / CELL).floor(), across) * CELL]
    }

    /// The garage's triangles round the car that stands at `place`.
    fn near(scene: &Car, place: Mat4) -> Vec<[Vec3; 3]> {
        let at = place.w_axis.truncate();
        let [corner, far] = Self::ends(at);
        let mut near = Vec::new();
        triangles(scene, |material| !shown(material), |triangle| {
            let [a, b, c] = triangle;
            let (low, high) = (a.min(b).min(c), a.max(b).max(c));
            if high.y >= at.y + FLAT && low.cmple(far).all() && high.cmpge(corner).all() {
                near.push(triangle);
            }
        });
        near
    }

    /// The cells that hold a triangle, and those round them.
    fn new(near: &[[Vec3; 3]], place: Mat4) -> Self {
        let across = Self::across();
        let [corner, far] = Self::ends(place.w_axis.truncate());
        let mut room = Self { corner, size: [across, (HEIGHT / CELL) as usize, across], solid: Vec::new() };
        let mut marks = vec![false; room.size.iter().product()];
        let mut open = Vec::new();
        for triangle in near {
            open.push(*triangle);
            while let Some([a, b, c]) = open.pop() {
                let (low, high) = (a.min(b).min(c), a.max(b).max(c));
                if !(low.cmple(far).all() && high.cmpge(room.corner).all()) {
                    continue;
                }
                let edges = [a.distance(b), b.distance(c), c.distance(a)];
                let longest = edges[0].max(edges[1]).max(edges[2]);
                if longest <= CELL {
                    for p in [a, b, c, (a + b + c) / 3.] {
                        if let Some(i) = room.index(p) {
                            marks[i] = true;
                        }
                    }
                } else if longest == edges[0] {
                    let m = (a + b) / 2.;
                    open.extend([[a, m, c], [m, b, c]]);
                } else if longest == edges[1] {
                    let m = (b + c) / 2.;
                    open.extend([[a, b, m], [a, m, c]]);
                } else {
                    let m = (c + a) / 2.;
                    open.extend([[a, b, m], [m, b, c]]);
                }
            }
        }
        // Keep away from all of it.
        let near = room.wider(marks, MARGIN - 1);
        let around = room.wider(near.clone(), 1);
        room.solid = near.into_iter().zip(around).map(|(near, around)| u8::from(near) + u8::from(around)).collect();
        room
    }

    /// `marks` and the cells up to `by` away, one axis after the other.
    fn wider(&self, mut marks: Vec<bool>, by: usize) -> Vec<bool> {
        let step = [1, self.size[0], self.size[0] * self.size[1]];
        for (axis, step) in step.into_iter().enumerate() {
            let before = marks.clone();
            for (i, mark) in marks.iter_mut().enumerate() {
                let along = i / step % self.size[axis];
                *mark = (along.saturating_sub(by)..=(along + by).min(self.size[axis] - 1))
                    .any(|n| before[i - along * step + n * step]);
            }
        }
        marks
    }

    fn index(&self, p: Vec3) -> Option<usize> {
        let cell = (p - self.corner) / CELL;
        let inside = (0..3).all(|i| cell[i] >= 0. && (cell[i] as usize) < self.size[i]);
        inside.then(|| cell.x as usize + self.size[0] * (cell.y as usize + self.size[1] * cell.z as usize))
    }

    /// Whether the eye may not be at `p`.
    pub(crate) fn blocked(&self, p: Vec3) -> bool {
        self.index(p).is_none_or(|i| self.solid[i] > 0)
    }

    #[cfg(test)]
    fn touches(&self, p: Vec3) -> bool {
        self.index(p).is_none_or(|i| self.solid[i] > 1)
    }
}

/// The rounded box of the car, about its middle and along its axes.
#[derive(Clone, Copy)]
struct Shell {
    /// From the car's axes to the garage's.
    turn: Quat,
    middle: Vec3,
    half: Vec3,
    floor: f32,
}

/// Where the eye is, and what it looks along.
#[derive(Clone, Copy, Debug)]
struct Stand {
    eye: Vec3,
    /// The panel in front of it.
    panel: Vec3,
}

/// 1 close up, 0 far away.
fn close(away: f32) -> f32 {
    1. - smooth((away - TURNS[0]) / (TURNS[1] - TURNS[0]))
}

/// Turn and height round the car in radians, and the distance.
type Place = [f32; 3];

impl Shell {
    fn new(car: &Car, place: Mat4) -> Option<Self> {
        let (_, turn, at) = place.to_scale_rotation_translation();
        let back = turn.inverse();
        let mut points = Vec::new();
        triangles(car, shown, |triangle| points.extend(triangle.map(|p| back * (p - at))));
        let low = points.iter().copied().reduce(Vec3::min)?;
        let high = points.iter().copied().reduce(Vec3::max)?;
        let (middle, half) = ((low + high) / 2., ((high - low) / 2.).max(Vec3::splat(0.1)));
        // Wide enough for every corner of the car.
        let out = points.iter().map(|p| Self::level(half, *p - middle)).fold(1., f32::max);
        Some(Self { turn, middle: at + turn * middle, half: half * out, floor: at.y })
    }

    /// 1 on the rounded box, less inside.
    fn level(half: Vec3, p: Vec3) -> f32 {
        let q = (p / half).abs();
        (q.x.powi(4) + q.y.powi(4) + q.z.powi(4)).sqrt().sqrt()
    }

    /// The direction from the car's middle; 0 is its front.
    fn way(yaw: f32, pitch: f32) -> Vec3 {
        Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos())
    }

    /// The angle upwards at which the floor lets the eye be.
    fn lifted(&self, [yaw, pitch, away]: Place) -> f32 {
        let low = |pitch| self.free([yaw, pitch, away]).eye.y < self.floor + FLOOR;
        if pitch >= 0. || !low(pitch) {
            return pitch;
        }
        let (mut under, mut over) = (pitch, 0.);
        for _ in 0..10 {
            let middle = (under + over) / 2.;
            *if low(middle) { &mut under } else { &mut over } = middle;
        }
        over
    }

    /// The eye before the floor holds it.
    fn free(&self, [yaw, pitch, away]: Place) -> Stand {
        let way = Self::way(yaw, pitch);
        let on = way / Self::level(self.half, way);
        let square = self.half * self.half;
        let straight = (on * on * on / (square * square)).normalize_or(way);
        let out = way.lerp(straight, close(away)).normalize_or(way);
        let world = |p: Vec3| self.middle + self.turn * p;
        Stand { eye: world(on + out * away), panel: world(on - out * on.length()) }
    }

    fn stand(&self, place: Place) -> Stand {
        self.free([place[0], self.lifted(place), place[2]])
    }
}

/// The car on show and how far back the eye may go from it.
pub(crate) struct Around {
    shell: Shell,
    far: Vec<f32>,
}

impl Around {
    fn with(shell: Shell, room: &Room) -> Self {
        let mut way = vec![0f32; YAWS * PITCHES];
        for (i, way) in way.iter_mut().enumerate() {
            let [yaw, pitch] = Self::angles(i % YAWS, i / YAWS);
            let steps = ((FAR - LEAST) / (CELL / 2.)) as usize;
            let free = |n: &usize| !room.blocked(shell.stand([yaw, pitch, LEAST + *n as f32 * CELL / 2.]).eye);
            *way = LEAST + (0..=steps).take_while(free).last().unwrap_or(0) as f32 * CELL / 2.;
        }
        // The least of the directions round about, then their mean: it changes
        // gently and nowhere allows more than the garage does.
        let near = |i: usize, by: isize| {
            let (yaw, pitch) = ((i % YAWS) as isize, (i / YAWS) as isize);
            (-by..=by).flat_map(move |dp| (-by..=by).map(move |dy| {
                (pitch + dp).clamp(0, PITCHES as isize - 1) as usize * YAWS + (yaw + dy).rem_euclid(YAWS as isize) as usize
            }))
        };
        let mut least: Vec<f32> = (0..way.len()).map(|i| near(i, 2).map(|n| way[n]).fold(FAR, f32::min)).collect();
        let up = SLOPE * (PITCH[1] - PITCH[0]) / (PITCHES - 1) as f32;
        let mut again = true;
        while again {
            again = false;
            for turn in 0..2 {
                for i in 0..least.len() {
                    let i = if turn == 0 { i } else { least.len() - 1 - i };
                    let (yaw, row) = (i % YAWS, i / YAWS);
                    let side = SLOPE * std::f32::consts::TAU / YAWS as f32 * Self::angles(yaw, row)[1].cos();
                    let mut most = least[row * YAWS + (yaw + 1) % YAWS].min(least[row * YAWS + (yaw + YAWS - 1) % YAWS]) + side;
                    if row > 0 {
                        most = most.min(least[i - YAWS] + up);
                    }
                    if row + 1 < PITCHES {
                        most = most.min(least[i + YAWS] + up);
                    }
                    if most < least[i] - 1e-3 {
                        (least[i], again) = (most, true);
                    }
                }
            }
        }
        let far = (0..way.len()).map(|i| near(i, 1).map(|n| least[n]).sum::<f32>() / 9.).collect();
        Self { shell, far }
    }

    fn angles(yaw: usize, pitch: usize) -> [f32; 2] {
        let share = pitch as f32 / (PITCHES - 1) as f32;
        [yaw as f32 / YAWS as f32 * std::f32::consts::TAU, PITCH[0] + (PITCH[1] - PITCH[0]) * share]
    }

    /// The farthest the eye may be from the rounded box this way.
    fn far(&self, yaw: f32, pitch: f32) -> f32 {
        let y = (yaw / std::f32::consts::TAU).rem_euclid(1.) * YAWS as f32;
        let p = ((pitch - PITCH[0]) / (PITCH[1] - PITCH[0])).clamp(0., 1.) * (PITCHES - 1) as f32;
        let (y0, p0) = (y as usize % YAWS, (p as usize).min(PITCHES - 2));
        let (fy, fp) = (y.fract(), p - p0 as f32);
        let at = |dy: usize, dp: usize| self.far[(p0 + dp) * YAWS + (y0 + dy) % YAWS];
        let row = |dp| at(0, dp) + (at(1, dp) - at(0, dp)) * fy;
        row(0) + (row(1) - row(0)) * fp
    }

    /// Within the limits.
    fn held(&self, [yaw, pitch, away]: Place) -> Place {
        let pitch = pitch.clamp(PITCH[0], PITCH[1]);
        [yaw, pitch, away.max(NEAR).min(self.far(yaw, pitch))]
    }

    /// The picture from `place`. Where the garage holds the eye nearer, the
    /// lens is wider and it looks where it would have from there.
    fn pose(&self, place: Place) -> Pose {
        let (held, middle) = (self.held(place), self.shell.middle);
        let stand = self.shell.stand(held);
        let wish = place[2].clamp(held[2].max(NEAR), FAR);
        let close = close(wish);
        let wanted = self.shell.stand([held[0], held[1], wish]).eye;
        let wider = (wanted.distance(middle) / stand.eye.distance(middle)).max(1.);
        let fov = (FOV[1] + (FOV[0] - FOV[1]) * close).to_radians();
        Pose {
            eye: stand.eye,
            target: middle.lerp(stand.panel, close),
            up: Vec3::Y,
            fov: (2. * ((fov / 2.).tan() * wider).atan()).min(WIDE.to_radians()),
        }
    }

    /// The farthest wish that still changes the picture from `held`.
    fn widest(&self, held: Place) -> f32 {
        let wider = (WIDE / 2.).to_radians().tan() / (FOV[1] / 2.).to_radians().tan();
        let from = self.shell.stand(held).eye.distance(self.shell.middle);
        (held[2] + from * (wider - 1.)).min(FAR)
    }
}

/// The garage round the first slot. Loading it only keeps its triangles; the
/// cells are made when View Car first needs them.
pub(crate) struct Ground {
    place: Mat4,
    near: Mutex<Vec<[Vec3; 3]>>,
    room: OnceLock<Room>,
}

impl Ground {
    /// `scene` is the garage; its first slot is at `place`.
    pub(crate) fn new(scene: &Car, place: Mat4) -> Arc<Self> {
        let start = std::time::Instant::now();
        let near = Room::near(scene, place);
        log_line!("garage_look event=ground triangles={} ms={:.1}", near.len(), start.elapsed().as_secs_f32() * 1000.);
        Arc::new(Self { place, near: Mutex::new(near), room: OnceLock::new() })
    }

    fn room(&self) -> &Room {
        self.room.get_or_init(|| {
            let near = self.near.lock().map(|mut near| std::mem::take(&mut *near)).unwrap_or_default();
            Room::new(&near, self.place)
        })
    }

    /// For the car of the first slot in `car`, which stands at `place`.
    pub(crate) fn limits(self: &Arc<Self>, car: &Car, place: Mat4) -> Option<Arc<Limits>> {
        let shell = Shell::new(car, place)?;
        Some(Arc::new(Limits { ground: self.clone(), shell, around: OnceLock::new(), asked: AtomicBool::new(false) }))
    }
}

/// The limits of one car in its garage, worked out beside the game once View
/// Car opens: most visits to a garage never need them.
pub(crate) struct Limits {
    ground: Arc<Ground>,
    shell: Shell,
    around: OnceLock<Arc<Around>>,
    asked: AtomicBool,
}

impl Limits {
    /// Starts the work, once.
    pub(crate) fn ask(self: &Arc<Self>) {
        if self.asked.swap(true, Ordering::Relaxed) {
            return;
        }
        let own = self.clone();
        let started = std::thread::Builder::new().name("garage-look".into()).spawn(move || {
            let start = std::time::Instant::now();
            let room = own.ground.room();
            let made = start.elapsed();
            own.around.get_or_init(|| Arc::new(Around::with(own.shell, room)));
            log_line!("garage_look event=limits room_ms={} ms={}", made.as_millis(), start.elapsed().as_millis());
        });
        if let Err(error) = started {
            warn!("View Car keeps its flight: {error}");
        }
    }

    /// `None` until the work is done: the flight goes on meanwhile.
    pub(crate) fn ready(&self) -> Option<Arc<Around>> {
        self.around.get().cloned()
    }

    #[cfg(test)]
    fn done(around: Arc<Around>) -> Arc<Self> {
        let ground = Ground { place: Mat4::IDENTITY, near: Mutex::default(), room: OnceLock::new() };
        Arc::new(Self { ground: Arc::new(ground), shell: around.shell, around: OnceLock::from(around), asked: AtomicBool::new(true) })
    }
}

/// What the player does in one frame. `turn` and `tilt` are the camera's way
/// to its right and up, in radians far from the car; `zoom` is the share the
/// distance shrinks by, as a logarithm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Steer {
    pub turn: f32,
    pub tilt: f32,
    pub zoom: f32,
}

impl Steer {
    pub(crate) fn still(self) -> bool {
        self == Self::default()
    }
}

/// The player's camera round the car.
pub(crate) struct Look {
    around: Arc<Around>,
    /// Where the hand wants it, and where it is.
    goal: Place,
    now: Place,
    /// The view it began with, over that of its place, and what is left of it.
    /// The view stays as it was until the player moves it.
    over: Pose,
    left: f32,
    settle: f32,
    moved: bool,
}

impl Look {
    /// Takes over from `pose`.
    pub(crate) fn new(around: Arc<Around>, pose: Pose) -> Self {
        let shell = &around.shell;
        let from = shell.turn.inverse() * (pose.eye - shell.middle);
        let way = from.normalize_or(Vec3::Z);
        let away = from.length() - 1. / Shell::level(shell.half, way);
        let goal = [way.x.atan2(way.z), way.y.asin().clamp(PITCH[0], PITCH[1]), away.clamp(NEAR, FAR)];
        let own = around.pose(goal);
        // Both look at the same distance, so that the view turns evenly.
        let target = pose.eye + (pose.target - pose.eye).normalize_or(Vec3::Z) * own.eye.distance(own.target);
        let over = Pose { eye: pose.eye - own.eye, target: target - own.target, up: pose.up - own.up, fov: pose.fov - own.fov };
        let settle = SETTLE.max(over.eye.length() / PACE);
        Self { around, goal, now: goal, over, left: 1., settle, moved: false }
    }

    /// Whether it has come to rest where the player wants it.
    pub(crate) fn at_rest(&self) -> bool {
        const LEFT: f32 = 1e-3;
        let arrived = self.now.iter().zip(self.goal).all(|(now, goal)| (goal - now).abs() < LEFT);
        arrived && (!self.moved || self.left == 0.)
    }

    /// Follows the player for one frame.
    pub(crate) fn step(&mut self, steer: Steer, dt: f32) -> Pose {
        self.moved |= !steer.still();
        if self.moved {
            self.left = (self.left - dt / self.settle).max(0.);
        }
        if !steer.still() {
            self.steer(steer);
        }
        let share = 1. - (-FOLLOW * dt).exp();
        for (now, goal) in self.now.iter_mut().zip(self.goal) {
            *now += (goal - *now) * share;
        }
        let own = self.around.pose(self.now);
        let left = smooth(self.left);
        Pose {
            eye: own.eye + self.over.eye * left,
            target: own.target + self.over.target * left,
            up: (own.up + self.over.up * left).normalize_or(Vec3::Y),
            fov: own.fov + self.over.fov * left,
        }
    }

    fn steer(&mut self, steer: Steer) {
        let shell = &self.around.shell;
        let mut held = self.around.held(self.goal);
        held[1] = shell.lifted(held);
        let [yaw, pitch, away] = held;
        let stand = shell.free(held);
        // Close up the panel goes by about as fast as far away the whole car.
        let near = close(self.goal[2]);
        let pace = (away + 1.8 - 1.3 * near) * (1. - 0.55 * near);
        const STEP: f32 = 0.02;
        let speed = |by: Place| (shell.free(by).eye.distance(stand.eye) / STEP).max(pace / 1.4);
        self.goal[0] = yaw + steer.turn * pace / speed([yaw + STEP, pitch, away]);
        let to = (pitch + steer.tilt * pace / speed([yaw, pitch + STEP, away])).clamp(PITCH[0], PITCH[1]);
        // Not on downwards where the floor already holds the eye.
        self.goal[1] = shell.lifted([self.goal[0], to, away]);
        if steer.zoom != 0. {
            // A turn alone keeps the wish, and the eye goes back again where
            // there is room.
            let seen = if steer.zoom > 0. { self.around.widest(held) } else { FAR };
            let from = self.goal[2].min(seen);
            self.goal[2] = (from * (-steer.zoom).exp()).clamp(NEAR, FAR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::garage_world::GarageCamera;
    use crate::scene_load::Part;
    use std::path::{Path, PathBuf};

    const DT: f32 = 1. / 60.;

    fn block(material: &str, middle: Vec3, size: Vec3) -> Part {
        Part {
            name: String::new(),
            joint: String::new(),
            material: material.to_owned(),
            mesh: Cuboid::from_size(size).into(),
            matrices: vec![Mat4::from_translation(middle)],
            wheel: None,
        }
    }

    /// A car of 4.4 by 1.8 by 1.2 m on a floor, 1.6 m from a wall, with a
    /// column in front of it, turned as `place` says.
    fn small_room(place: Mat4) -> (Car, Room, Arc<Around>) {
        let mut car = Car::default();
        car.parts.push(block("car0/body", Vec3::new(0., 0.7, 0.), Vec3::new(1.8, 1.2, 4.4)));
        car.parts.push(block("floor", Vec3::ZERO, Vec3::new(30., 0.02, 30.)));
        car.parts.push(block("wall", Vec3::new(2.5, 1.5, 0.), Vec3::new(0.1, 3., 30.)));
        car.parts.push(block("column", Vec3::new(0., 1.5, 4.5), Vec3::new(0.4, 3., 0.4)));
        car.parts.iter_mut().for_each(|part| part.matrices[0] = place * part.matrices[0]);
        let room = Room::new(&Room::near(&car, place), place);
        let around = Arc::new(Around::with(Shell::new(&car, place).unwrap(), &room));
        (car, room, around)
    }

    fn start(around: &Around) -> Pose {
        around.pose([0.6, 0.3, 2.])
    }

    /// Whether the eye is outside the car and the floor; what is left to the
    /// room's cells is checked apart.
    fn outside(around: &Around, eye: Vec3) -> bool {
        let shell = &around.shell;
        let at = shell.turn.inverse() * (eye - shell.middle);
        Shell::level(shell.half, at) >= 1. && eye.y >= shell.floor + FLOOR - 1e-3
    }

    #[test]
    fn the_eye_stays_out_of_the_car_the_floor_and_the_walls() {
        let place = Mat4::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::new(3., 0.1, -2.));
        let (_, room, around) = small_room(place);
        for yaw in 0..360 {
            for pitch in -20..=72 {
                for away in [0., NEAR, 0.5, 1., 2., 9.] {
                    let pose = around.pose([(yaw as f32).to_radians(), (pitch as f32).to_radians(), away]);
                    assert!(outside(&around, pose.eye), "{yaw} {pitch} {away} {pose:?}");
                    assert!(!room.touches(pose.eye), "{yaw} {pitch} {away} {pose:?}");
                }
            }
        }
        // The wall holds the eye, the free side does not.
        let wall = around.far(std::f32::consts::FRAC_PI_2, 0.1);
        assert!((0.4..1.4).contains(&wall), "{wall}");
        assert!(around.far(-std::f32::consts::FRAC_PI_2, 0.1) > FAR - 0.1);
    }

    #[test]
    fn the_limits_are_worked_out_beside_the_game_when_they_are_asked_for() {
        let (car, _, around) = small_room(Mat4::IDENTITY);
        let ground = Ground::new(&car, Mat4::IDENTITY);
        let limits = ground.limits(&car, Mat4::IDENTITY).unwrap();
        assert!(limits.ready().is_none() && ground.room.get().is_none(), "loading the garage does not do it");
        limits.ask();
        limits.ask();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while limits.ready().is_none() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(limits.ready().unwrap().far, around.far);
        // Another car in the same garage needs no new cells.
        assert!(ground.near.lock().unwrap().is_empty() && ground.room.get().is_some());
        assert!(ground.limits(&car, Mat4::IDENTITY).unwrap().ready().is_none());
    }

    #[test]
    fn close_up_it_looks_straight_at_the_panel_and_far_away_at_the_car() {
        let (_, _, around) = small_room(Mat4::IDENTITY);
        let view = |away| {
            let pose = around.pose([-1.1, 0., away]);
            (pose.target - pose.eye).normalize()
        };
        assert!(view(NEAR).x > 0.99, "beside the front wheel, square to the door: {:?}", view(NEAR));
        let far = around.pose([-1.1, 0., 3.]);
        let middle = (around.shell.middle - far.eye).normalize();
        assert!(view(3.).dot(middle) > 0.9999, "{:?}", view(3.));
        assert!(around.pose([0., 0., NEAR]).fov < far.fov);
    }

    #[test]
    fn it_takes_over_without_a_jump_and_stays_where_it_is_left() {
        let (_, room, around) = small_room(Mat4::IDENTITY);
        let mut flight = start(&around);
        flight.eye += Vec3::new(0.2, 0.1, -0.1);
        flight.target += Vec3::new(0.5, -0.2, 0.9);
        flight.up = Vec3::new(0.05, 1., 0.).normalize();
        let mut look = Look::new(around.clone(), flight);
        // Nothing moves until the hand does.
        for _ in 0..120 {
            let pose = look.step(Steer::default(), DT);
            assert!(pose.eye.distance(flight.eye) < 1e-3 && pose.up.distance(flight.up) < 1e-3 && (pose.fov - flight.fov).abs() < 1e-4);
        }
        let mut last = flight;
        for _ in 0..240 {
            let pose = look.step(Steer { turn: 0.03, tilt: 0.004, zoom: 0. }, DT);
            let turned = (last.target - last.eye).angle_between(pose.target - pose.eye);
            assert!(pose.eye.distance(last.eye) < 0.15 && turned < 0.06, "{last:?} {pose:?}");
            assert!(outside(&around, pose.eye) && !room.touches(pose.eye), "{pose:?}");
            last = pose;
        }
        assert!(!look.at_rest());
        (0..60).for_each(|_| last = look.step(Steer::default(), DT));
        let rest = look.step(Steer::default(), 5.);
        assert!(look.at_rest());
        assert!(rest.eye.distance(last.eye) < 1e-3, "it stays");
        assert!(rest.up.distance(Vec3::Y) < 1e-3, "level");
    }

    #[test]
    fn turning_past_the_column_keeps_the_wish_and_zooming_starts_where_it_is_held() {
        let (_, _, around) = small_room(Mat4::IDENTITY);
        let mut look = Look::new(around.clone(), start(&around));
        let go = |look: &mut Look, steer: Steer, frames: usize| (0..frames).map(|_| look.step(steer, DT)).last().unwrap();
        go(&mut look, Steer { zoom: -0.1, ..default() }, 60);
        assert_eq!(look.goal[2], FAR);
        // To the column: nearer, but it has not forgotten.
        while look.goal[0] > 0.02 {
            go(&mut look, Steer { turn: -0.02, ..default() }, 1);
        }
        go(&mut look, Steer::default(), 60);
        let held = around.held(look.now)[2];
        assert!(held < 2.2 && look.goal[2] == FAR, "{held}");
        let before = go(&mut look, Steer::default(), 1);
        assert!(before.fov > FOV[1].to_radians() * 1.2, "the lens makes up for it");
        let after = go(&mut look, Steer { zoom: 0.1, ..default() }, 3);
        assert!(after.fov < before.fov - 0.01, "the first notch is seen at once: {before:?} {after:?}");
        // Down to the floor and at once up again.
        go(&mut look, Steer { tilt: -0.05, ..default() }, 120);
        let low = go(&mut look, Steer::default(), 60);
        let up = go(&mut look, Steer { tilt: 0.05, ..default() }, 20);
        assert!(low.eye.y < FLOOR + 0.15 && up.eye.y > low.eye.y + 0.1, "{low:?} {up:?}");
    }

    fn game() -> PathBuf {
        PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap())
    }

    /// The garage `phase` as the app loads it, with the team-mate's car.
    fn garage(root: &Path, phase: i32, mate: &crate::CarModel) -> (grid_tools::route::Route, Car) {
        let (route, _) = crate::garage_world::prepare_preview(root, phase).unwrap();
        let (mut car, _) = crate::scene_load::load(root, &route, (mate, 0), "LOD0_", true, false).unwrap();
        crate::scene_load::append_route_split(root, &route, mate, &mut car).unwrap();
        if let Ok(place) = crate::garage_cars::parked(root, &route, mate, "slot_01") {
            crate::car_load::append_car(root, "LOD0_", &mut car, place, mate, 1, None).unwrap();
        }
        (route, car)
    }

    /// Every car a player can own, in every garage, all round it and at every
    /// distance: never in the car, the floor, a wall or a thing of the room.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_car_in_every_garage_keeps_the_eye_free() {
        let root = game();
        let cat = grid_tools::career::data::Catalogue::load(&root).unwrap();
        let mut stems: Vec<String> = cat.vehicles.values().map(|v| v.stem.clone()).collect();
        stems.sort();
        stems.dedup();
        let mate = crate::CarModel::new("bos").unwrap();
        let garages: Vec<_> = (1..=5)
            .map(|phase| {
                let (route, scene) = garage(&root, phase, &mate);
                let place = crate::garage_cars::parked(&root, &route, &mate, "slot_00").unwrap();
                let start = std::time::Instant::now();
                let room = Room::new(&Room::near(&scene, place), place);
                println!("garage {phase}: room in {:?}, {} of {} cells", start.elapsed(), room.solid.iter().filter(|s| **s > 0).count(), room.solid.len());
                (route, room)
            })
            .collect();
        let faults = std::sync::atomic::AtomicUsize::new(0);
        let check = |stem: &String| {
            let Ok(model) = crate::CarModel::new(stem) else { return false };
            let mut car = Car { track: true, ..Car::default() };
            if crate::car_load::append_car(&root, "LOD0_", &mut car, Mat4::IDENTITY, &model, 0, None).is_err() {
                return false;
            }
            for (phase, (route, room)) in (1..).zip(&garages) {
                let place = crate::garage_cars::parked(&root, route, &model, "slot_00").unwrap();
                let mut shell = Shell::new(&car, Mat4::IDENTITY).unwrap();
                let (_, turn, at) = place.to_scale_rotation_translation();
                (shell.middle, shell.turn, shell.floor) = (at + turn * shell.middle, turn, at.y);
                let half = shell.half;
                let around = Around::with(shell, room);
                let (mut tight, mut inside) = (0, 0);
                for yaw in 0..180 {
                    for pitch in (-20..=72).step_by(4) {
                        for away in [NEAR, 0.45, 0.8, 1.6, 9.] {
                            let to = [(yaw as f32 * 2.).to_radians(), (pitch as f32).to_radians(), away];
                            let eye = around.pose(to).eye;
                            inside += usize::from(!outside(&around, eye));
                            tight += usize::from(room.touches(eye));
                        }
                    }
                }
                let limits = &around;
                let far = |pitch: f32| (0..36).map(move |i| limits.far(i as f32 * 10f32.to_radians(), pitch));
                let line = |pitch| {
                    let least = far(pitch).fold(FAR, f32::min);
                    format!("{least:.2}/{:.2}", far(pitch).sum::<f32>() / 36.)
                };
                println!("look {stem} garage {phase} half {half:.2} blocked {tight} inside {inside} far(least/mean) low {} level {} high {}", line(0.), line(0.25), line(0.8));
                if phase == 1 && stem == "bos" || tight > 0 {
                    println!("  {:?}", far(0.1).map(|f| (f * 10.).round() / 10.).collect::<Vec<_>>());
                }
                faults.fetch_add(tight + inside, std::sync::atomic::Ordering::Relaxed);
            }
            true
        };
        // The cars do not depend on each other.
        let seen: usize = std::thread::scope(|scope| {
            let parts: Vec<_> = stems
                .chunks(stems.len().div_ceil(6))
                .map(|part| scope.spawn(|| part.iter().filter(|stem| check(stem)).count()))
                .collect();
            parts.into_iter().map(|part| part.join().unwrap()).sum()
        });
        assert!(seen > 40, "{seen}");
        assert_eq!(faults.into_inner(), 0);
    }

    /// The flight of View Car in each garage: at any moment the player's
    /// camera takes over where it is, and it stays open at the end.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_flight_hands_over_at_any_moment() {
        let root = game();
        let model = crate::CarModel::new("bos").unwrap();
        let faults = std::sync::atomic::AtomicUsize::new(0);
        let (root, model, faults) = (&root, &model, &faults);
        let check = |phase: i32| {
            let (route, mut scene) = garage(root, phase, model);
            let place = crate::garage_cars::parked(root, &route, model, "slot_00").unwrap();
            let room = Room::new(&Room::near(&scene, place), place);
            crate::car_load::append_car(root, "LOD0_", &mut scene, place, model, 0, None).unwrap();
            let around = Arc::new(Around::with(Shell::new(&scene, place).unwrap(), &room));
            let open = || {
                let mut camera = GarageCamera::load(root, crate::garage_world::DATABASE, route.track_name(), crate::career_cards::VIEW_ZONE).unwrap();
                camera.limits = Some(Limits::done(around.clone()));
                assert!(camera.present_held("car_unlock"));
                (0..60).for_each(|_| camera.step(DT));
                assert!(camera.dark() && !camera.may_look(), "it waits for the car");
                camera.steer(Steer { turn: 1., ..default() }, DT);
                camera.release();
                while !camera.may_look() {
                    camera.step(DT);
                }
                camera
            };
            // The limits are not there yet: the flight goes on, and the player
            // takes over as soon as they are.
            let mut camera = open();
            let waiting = Limits { around: OnceLock::new(), ..Arc::into_inner(Limits::done(around.clone())).unwrap() };
            camera.limits = Some(Arc::new(waiting));
            let from = camera.seen();
            (0..60).for_each(|_| {
                camera.steer(Steer { turn: 0.02, ..default() }, DT);
                camera.step(DT);
            });
            assert!(!camera.looks() && camera.may_look() && camera.seen().eye.distance(from.eye) > 0.01, "the flight goes on");
            assert!(camera.limits.as_ref().unwrap().around.set(around.clone()).is_ok());
            camera.steer(Steer { turn: 0.02, ..default() }, DT);
            assert!(camera.looks());
            // By itself: four cameras, then the last picture stays.
            let mut camera = open();
            let mut frames = 0;
            while !camera.looks() {
                camera.step(DT);
                frames += 1;
                assert!(frames < 60 * 40);
            }
            let last = camera.seen();
            println!("garage {phase}: the flight ends after {:.2} s at {last:?}", frames as f32 * DT);
            (0..600).for_each(|_| {
                camera.step(DT);
                camera.steer(Steer::default(), DT);
            });
            assert!(camera.presenting() && camera.settled() && camera.bright() && camera.seen().eye.distance(last.eye) < 1e-3);
            // At any moment on the way.
            for at in (0..frames).step_by(20) {
                let mut camera = open();
                (0..at).for_each(|_| camera.step(DT));
                let mut before = camera.seen();
                let level = |eye: Vec3| {
                    let shell = &around.shell;
                    Shell::level(shell.half, shell.turn.inverse() * (eye - shell.middle))
                };
                // The flight itself may be nearer to the car.
                let nearest = level(before.eye).min(1.) - 0.02;
                let (mut inside, mut tight, mut most) = (0, 0, [0f32; 2]);
                for frame in 0..150 {
                    camera.steer(Steer { turn: 0.02, tilt: -0.003, zoom: 0.004 }, DT);
                    camera.step(DT);
                    let now = camera.seen();
                    most[0] = most[0].max(now.eye.distance(before.eye));
                    most[1] = most[1].max((now.target - now.eye).angle_between(before.target - before.eye));
                    inside += usize::from(level(now.eye) < if frame > 110 { 1. } else { nearest });
                    tight += usize::from(frame > 110 && room.touches(now.eye));
                    before = now;
                }
                let good = inside + tight == 0 && most[0] < 0.25 && most[1] < 0.12;
                if !good {
                    println!("garage {phase} at {:.1} s: in the box {inside}, near things {tight}, most in a frame {most:.3?}", at as f32 * DT);
                    faults.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                assert!(camera.bright(), "garage {phase} at {at}");
                // Back: black, then the page's own view.
                camera.skip();
                (0..90).for_each(|_| camera.step(DT));
                assert!(!camera.presenting() && !camera.looks());
            }
        };
        std::thread::scope(|scope| (1..=5).for_each(|phase| drop(scope.spawn(move || check(phase)))));
        assert_eq!(faults.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}
