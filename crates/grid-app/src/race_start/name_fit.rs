//! AUTHORED (owner, 29 December 2026): the names beside the cars of a race
//! intro and of the staged results are always whole in the picture. The original
//! lets its camera's sway and its own framing cut them at the top bar or at a side.
//!
//! The camera's way is known before it starts ([`super::reveal::Reveal::reading`]).
//! So one place is found for a driver's lines for the whole intro, and nothing
//! moves while they are read: they go down and sideways by the least that
//! keeps them in every view, and shrink only if no place is large enough. The
//! big grid number stands on the ground, so it shrinks where they need its room.
//! Moved lines are drawn in front of the car beside them. The camera and lines
//! that already fit stay as they are.

use crate::{camera::Shot, scene_letters::{Letters, Names}, transition};
use bevy::prelude::*;

/// The room left at the edges once lines have to move, as a share of the
/// picture's height.
const MARGIN: f32 = 0.012;
/// Neither lines nor the grid number get smaller than this.
const SMALLEST: f32 = 0.4;

/// One view and the part of it between the bars, as shares of its height and
/// width from the centre (1: the edge).
struct Frame {
    eye: Vec3,
    /// To the right, up and backwards.
    axes: [Vec3; 3],
    /// Half the view's height and width at one metre.
    half: Vec2,
    top: f32,
    bottom: f32,
}

fn frames(views: &[Shot], aspect: f32) -> Vec<Frame> {
    let bars = transition::scene_bars(aspect);
    views.iter().map(|view| {
        let up = (view.fov / 2.).tan();
        Frame {
            eye: view.eye,
            axes: [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| view.rotation * axis),
            half: Vec2::new(up * aspect, up),
            top: 1. - 2. * bars.top,
            bottom: 1. - 2. * bars.bottom,
        }
    }).collect()
}

/// `normal · point + offset` is at most zero inside the picture.
#[derive(Clone, Copy)]
struct Edge {
    normal: Vec3,
    offset: f32,
}

impl Frame {
    fn edge(&self, normal: Vec3) -> Edge {
        Edge { normal, offset: -normal.dot(self.eye) }
    }

    fn top_and_bottom(&self, margin: f32) -> [Edge; 2] {
        let [_, up, back] = self.axes;
        let reach = |share: f32| back * self.half.y * (share - 2. * margin);
        [self.edge(up + reach(self.top)), self.edge(reach(self.bottom) - up)]
    }

    /// The sides `left` and `right`, from -1 to 1 across the picture.
    fn sides(&self, [left, right]: [f32; 2], margin: f32) -> [Edge; 2] {
        let [across, _, back] = self.axes;
        let margin = 2. * margin * self.half.y;
        [
            self.edge(back * (-left * self.half.x - margin) - across),
            self.edge(across + back * (right * self.half.x - margin)),
        ]
    }

    /// Where the points stand across the picture; none behind the camera.
    fn across(&self, points: &[Vec3]) -> Option<[f32; 2]> {
        points.iter().try_fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], &point| {
            let away = point - self.eye;
            let depth = -away.dot(self.axes[2]);
            let x = away.dot(self.axes[0]) / (depth * self.half.x);
            (depth > 0.05).then(|| [low.min(x), high.max(x)])
        })
    }
}

/// The edges a pair of names, or one alone, must stay within.
struct Edges {
    level: Vec<Edge>,
    sides: Vec<Edge>,
}

fn edges(blocks: &[Names], frames: &[Frame], margin: f32) -> Vec<Edges> {
    blocks.iter().enumerate().map(|(side, block)| {
        let mut edges = Edges { level: Vec::new(), sides: Vec::new() };
        for frame in frames {
            let mut span = [-1., 1.];
            // A pair shares the picture: neither name crosses the middle
            // between the two places the original gives them.
            if let Some(other) = blocks.get(1 - side.min(1)).filter(|_| blocks.len() == 2)
                && let (Some([low, high]), Some([from, to])) = (frame.across(&block.corners), frame.across(&other.corners))
            {
                if high + low < from + to { span[1] = high.midpoint(from) } else { span[0] = to.midpoint(low) }
            }
            edges.level.extend(frame.top_and_bottom(margin));
            edges.sides.extend(frame.sides(span, margin));
        }
        edges
    }).collect()
}

/// How far `points` may go along `way` without crossing an edge: the least
/// and the most. The least is above the most if there is no such place.
fn room(points: &[Vec3], way: Vec3, edges: &[Edge]) -> [f32; 2] {
    let mut room = [f32::NEG_INFINITY, f32::INFINITY];
    for edge in edges {
        let out = points.iter().map(|&point| edge.normal.dot(point) + edge.offset).fold(f32::NEG_INFINITY, f32::max);
        let slope = edge.normal.dot(way);
        if slope > 1e-4 {
            room[1] = room[1].min(-out / slope);
        } else if slope < -1e-4 {
            room[0] = room[0].max(-out / slope);
        }
    }
    room
}

/// The value nearest to zero in `low..=high`, the middle if that is empty.
fn nearest([low, high]: [f32; 2]) -> f32 {
    if low > high { low.midpoint(high) } else { 0f32.clamp(low, high) }
}

/// The place of all names of an intro: one size and one height for a pair.
#[derive(Clone, Debug, PartialEq)]
struct Fit {
    scale: f32,
    down: f32,
    across: Vec<f32>,
}

/// The point lines shrink to: the middle of their lower edge.
fn foot(corners: &[Vec3]) -> Vec3 {
    let lowest = corners.iter().fold(f32::INFINITY, |low, corner| low.min(corner.y));
    (corners.iter().sum::<Vec3>() / corners.len() as f32).with_y(lowest)
}

fn heights(corners: &[Vec3]) -> Option<[f32; 2]> {
    let heights = || corners.iter().map(|corner| corner.y);
    heights().reduce(f32::min).zip(heights().reduce(f32::max)).map(|(low, high)| [low, high])
}

/// The size of the grid number below lines that went `down`: it stands on the
/// ground and leaves them the room above it.
fn number(names: &Names, down: f32) -> f32 {
    let (Some([lines, _]), Some([low, high])) = (heights(&names.corners), heights(&names.number)) else { return 1. };
    1. - (high - (lines - down)).max(0.) / (high - low)
}

/// How far down the lines may go: the grid number has to stay readable.
fn reach(names: &Names) -> f32 {
    let (Some([lines, _]), Some([low, high])) = (heights(&names.corners), heights(&names.number)) else { return f32::INFINITY };
    (lines - high + (1. - SMALLEST) * (high - low)).max(0.)
}

/// Shrinks to `size` about the middle of the lower edge of `corners`, then moves by `by`.
fn moved(corners: &[Vec3], size: f32, by: Vec3) -> Mat4 {
    let foot = foot(corners);
    Mat4::from_translation(foot + by) * Mat4::from_scale(Vec3::splat(size)) * Mat4::from_translation(-foot)
}

impl Fit {
    /// What moves the lines, and what moves the grid number below them.
    fn matrices(&self, side: usize, names: &Names) -> [Mat4; 2] {
        let by = names.across * self.across[side] - Vec3::Y * self.down;
        let size = number(names, self.down);
        let number = if size < 1. { moved(&names.number, size, Vec3::ZERO) } else { Mat4::IDENTITY };
        [moved(&names.corners, self.scale, by), number]
    }

    fn placed(&self, side: usize, names: &Names) -> Vec<Vec3> {
        let [place, _] = self.matrices(side, names);
        names.corners.iter().map(|&corner| place.transform_point3(corner)).collect()
    }
}

/// The place for lines of `scale`, and whether all of them are whole there.
fn place(blocks: &[Names], edges: &[Edges], scale: f32) -> (Fit, bool) {
    let mut fit = Fit { scale, down: 0., across: vec![0.; blocks.len()] };
    let lowest = blocks.iter().map(reach).fold(f32::INFINITY, f32::min);
    let mut whole = false;
    // Down and sideways hardly depend on each other, so this settles quickly.
    for _ in 0..12 {
        let before = fit.clone();
        let level = |fit: &Fit| blocks.iter().zip(edges).enumerate()
            .map(|(side, (block, edges))| room(&fit.placed(side, block), Vec3::NEG_Y, &edges.level))
            .fold([f32::NEG_INFINITY, lowest], |[a, b], [low, high]| [a.max(low), b.min(high)]);
        // From the original's place, so that the lines go no further than needed.
        fit.down = 0.;
        let down = level(&fit);
        fit.down = nearest(down);
        whole = down[0] <= down[1];
        for (side, (block, edges)) in blocks.iter().zip(edges).enumerate() {
            fit.across[side] = 0.;
            let sideways = room(&fit.placed(side, block), block.across, &edges.sides);
            fit.across[side] = nearest(sideways);
            whole &= sideways[0] <= sideways[1];
        }
        if (before.down - fit.down).abs() < 1e-4
            && before.across.iter().zip(&fit.across).all(|(a, b)| (a - b).abs() < 1e-4)
        {
            break;
        }
    }
    (fit, whole)
}

/// Where the names have to stand to be whole in all `frames`; none if they
/// already are.
fn fit(blocks: &[Names], frames: &[Frame]) -> Option<Fit> {
    if blocks.is_empty() || frames.is_empty() {
        return None;
    }
    let inside = |edges: &Edges, points: &[Vec3]| edges.level.iter().chain(&edges.sides)
        .all(|edge| points.iter().all(|&point| edge.normal.dot(point) + edge.offset <= 0.));
    if edges(blocks, frames, 0.).iter().zip(blocks).all(|(edges, block)| inside(edges, &block.corners)) {
        return None;
    }
    let edges = edges(blocks, frames, MARGIN);
    let (fit, whole) = place(blocks, &edges, 1.);
    if whole {
        return Some(fit);
    }
    let (mut small, mut large) = (SMALLEST, 1.);
    for _ in 0..12 {
        let middle = f32::midpoint(small, large);
        if place(blocks, &edges, middle).1 { small = middle } else { large = middle }
    }
    Some(place(blocks, &edges, small).0)
}

/// Places the lines of these panels for `views` in a window of `aspect`. The
/// place holds while they are shown; only another window needs a new one.
pub(crate) fn keep_whole(letters: &mut Letters, panels: Vec<(usize, Names)>, views: &[Shot], aspect: f32) {
    let begun = std::time::Instant::now();
    let (panels, blocks): (Vec<_>, Vec<_>) = panels.into_iter().unzip();
    let fit = fit(&blocks, &frames(views, aspect));
    log_line!("scene_names event=placed aspect={aspect:.3} views={} ms={:.1} fit={fit:?}", views.len(), begun.elapsed().as_secs_f32() * 1000.);
    for (side, (&panel, names)) in panels.iter().zip(&blocks).enumerate() {
        letters.move_names(panel, fit.as_ref().map(|fit| fit.matrices(side, names)));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{reveal::{Grid, Intro}, Source}, *};
    use crate::{camera::front_end_scene, post_race::drift_scene::panels::Stand, scene_letters::Field};
    use grid_formats::{game_fs, grid, pssg};
    use grid_tools::{career::intro::Reason, route::Route, source_vehicle::{Formation, Runtime}, track::Track};

    /// The share of the picture's height by which `points` leave it.
    fn out(points: &[Vec3], frame: &Frame) -> f32 {
        points.iter().map(|&point| {
            let away = point - frame.eye;
            let depth = -away.dot(frame.axes[2]);
            if depth <= 0.05 {
                return f32::INFINITY;
            }
            let (x, y) = (away.dot(frame.axes[0]) / depth, away.dot(frame.axes[1]) / depth);
            let over = (y - frame.top * frame.half.y).max(-y - frame.bottom * frame.half.y).max(x.abs() - frame.half.x);
            over / (2. * frame.half.y)
        }).fold(f32::NEG_INFINITY, f32::max)
    }

    /// The shapes of real screens.
    const SHAPES: [f32; 5] = [4. / 3., 16. / 10., 16. / 9., 20. / 9., 21. / 9.];

    /// Short lines, or lines that fill their boxes: longer ones are squeezed.
    fn text(long: bool) -> impl Fn(Field) -> &'static str + Copy {
        move |field| match (field, long) {
            (Field::Team, true) => "WWWWWWWWWWWWWWWWWWWWWWWW",
            (Field::Name, true) => "WWWWWWWWWWWWWWWWWWWW",
            (Field::Car, true) => "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
            (Field::Team, false) => "Alex",
            (Field::Name, false) => "Price",
            (Field::Car, false) => "Fallenday Racing",
            (Field::Grid, _) => "12",
            _ => "",
        }
    }

    /// A car as the game loads it: its place on a slot depends on its size.
    fn load(root: &std::path::Path, route: &Route, stem: &str) -> Runtime {
        Runtime::load(root, route, &grid_tools::car::Car::new(stem).unwrap(), "slot_00", 200679).unwrap()
    }

    /// Where copies of `car` stand on `markers`.
    fn places_on<const N: usize>(car: &Runtime, markers: &[grid::Marker; N]) -> [Mat4; N] {
        let mut formation = Formation::default();
        markers.each_ref().map(|marker| Mat4::from_cols_array(&car.grid_pose(marker, &mut formation).unwrap()))
    }

    /// The staged pair's slots for two copies of `car` ([`LoadedPair`](super::super::drift_stage::LoadedPair)).
    fn pair_slots(tree: &pssg::Tree<'_>, car: &Runtime) -> [grid::Marker; 2] {
        let body = car.body_extents();
        grid::drift_intro_pair(tree, [2. * body.half_width.abs(), body.front.abs() + body.rear.abs()]).unwrap()
    }

    /// A touring car and a low, long prototype.
    const CARS: [&str; 2] = ["bmw", "787"];

    fn block(x: [f32; 2], y: [f32; 2]) -> Names {
        let corners = x.into_iter().flat_map(|x| y.map(|y| Vec3::new(x, y, -5.))).collect();
        Names { corners, across: Vec3::X, number: Vec::new() }
    }

    fn still(aspect: f32) -> Vec<Frame> {
        frames(&[Shot { eye: Vec3::ZERO, rotation: Quat::IDENTITY, fov: 0.8, near: None }], aspect)
    }

    #[test]
    fn lines_move_by_the_least_and_only_when_cut() {
        let frames = still(16. / 9.);
        let (high, wide) = (frames[0].top * frames[0].half.y * 5., frames[0].half.x * 5.);
        assert_eq!(fit(&[block([-1., 0.], [0., high])], &frames), None, "it just fits");
        // Over the top: down by the overlap and the margin, no more.
        let cut = fit(&[block([-1., 0.], [0., high + 0.1])], &frames).unwrap();
        let margin = 2. * MARGIN * frames[0].half.y * 5.;
        assert!((cut.down - 0.1 - margin).abs() < 1e-3 && cut.scale == 1. && cut.across == [0.], "{cut:?}");
        // Out at the left: to the right.
        let cut = fit(&[block([-wide - 0.2, -1.], [0., 0.5])], &frames).unwrap();
        assert!((cut.across[0] - 0.2 - margin).abs() < 1e-3 && cut.scale == 1. && cut.down == 0., "{cut:?}");
        // Wider than the picture: smaller.
        let cut = fit(&[block([-wide * 1.2, wide * 1.2], [0., 0.5])], &frames).unwrap();
        assert!((0.8..0.84).contains(&cut.scale), "{cut:?}");
        // Onto the grid number: it shrinks on its place by what is missing.
        let mut low = block([-1., 0.], [0., high + 0.1]);
        low.number = block([-1., 0.], [-0.5, -0.05]).corners;
        let cut = fit(std::slice::from_ref(&low), &frames).unwrap();
        assert!((cut.down - 0.1 - margin).abs() < 1e-3 && cut.scale == 1., "{cut:?}");
        let placed: Vec<_> = low.number.iter().map(|&corner| cut.matrices(0, &low)[1].transform_point3(corner)).collect();
        let [bottom, top] = heights(&placed).unwrap();
        assert!((top + cut.down).abs() < 1e-3 && (bottom + 0.5).abs() < 1e-3, "{bottom} {top} {cut:?}");
    }

    #[test]
    fn a_pair_keeps_one_size_one_height_and_its_order() {
        let frames = still(16. / 9.);
        let (high, wide) = (frames[0].top * frames[0].half.y * 5., frames[0].half.x * 5.);
        let pair = [block([-wide - 0.4, -0.1], [0., high + 0.2]), block([0.1, wide + 0.4], [0., high - 0.2])];
        let cut = fit(&pair, &frames).unwrap();
        let placed = [0, 1].map(|side| cut.placed(side, &pair[side]));
        assert!(cut.scale < 1. && placed.iter().all(|points| out(points, &frames[0]) < 0.), "{cut:?}");
        let edge = |points: &[Vec3], sign: f32| points.iter().map(|p| sign * p.x).fold(f32::NEG_INFINITY, f32::max) * sign;
        assert!(edge(&placed[0], 1.) < edge(&placed[1], -1.), "{cut:?}");
    }

    /// The staged results on every route with that scene.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_names_of_the_staged_results_are_always_whole() {
        let root = &std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let folders = |path: &std::path::Path| {
            let mut found: Vec<_> = std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect();
            found.sort();
            found
        };
        let routes: Vec<_> = folders(&root.join("tracks")).iter().flat_map(|region| folders(region)).flat_map(|place| folders(&place))
            .filter(|route| route.file_name().unwrap().to_string_lossy().starts_with("route_")).collect();
        let staged = std::sync::atomic::AtomicUsize::new(0);
        let count = &staged;
        std::thread::scope(|scope| for part in routes.chunks(routes.len().div_ceil(8)) { scope.spawn(move || for folder in part {
            let path = folder.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let route = Route::new(&path).unwrap();
            let Ok(bytes) = game_fs::read(root.join(route.file("grids.pssg"))) else { continue };
            if !bytes.windows(11).any(|name| name == b"drift_intro") {
                continue;
            }
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let car = load(root, &route, CARS[0]);
            let pair = pair_slots(&pssg::read_tree(&bytes).unwrap(), &car);
            let bodies = places_on(&car, &pair);
            let place = Grid { route: &route, track: &track, cars: 2, player_slot: 0, introduces: None, intro: Intro::DriftGp(&pair) };
            let mut source = super::super::drift_results(root, place, "drift_results_sequence").unwrap();
            let places = bodies.map(|body| body.w_axis.truncate());
            let aside = |reveal: &crate::race_start::Reveal| -> Vec<f32> {
                (0..10).map(|second| reveal.results_shot(second as f32)).map(|shot| {
                    (shot.rotation * Vec3::NEG_Z).angle_between(places[0].midpoint(places[1]) + Vec3::Y * 0.5 - shot.eye).to_degrees()
                }).collect()
            };
            let alone = aside(&source.reveal);
            source.reveal.look_at_pair(places);
            let turned = aside(&source.reveal);
            println!("LOOK {path}: degrees from the pair's middle, clips alone {alone:.1?}, with the look {turned:.1?}");
            assert!((turned[0] - alone[0]).abs() < 0.05, "{path}: the look begins at rest");
            assert!(turned.iter().sum::<f32>() < alone.iter().sum::<f32>(), "{path}: {alone:?} {turned:?}");
            let names = source.panels.unwrap().names(root, (&track, pair.each_ref().map(|marker| marker.corners), bodies),
                |field| if field == Field::Name { "1,234,567" } else { text(true)(field) });
            let (mut worst, mut moves, mut smallest) = (f32::NEG_INFINITY, 0, 1f32);
            for start in 0..8 {
                source.reveal.set_start(start * 2657);
                let views: Vec<_> = (0..600).map(|step| source.reveal.results_shot(step as f32 * 0.05)).collect();
                for aspect in SHAPES {
                    let views: Vec<_> = views.iter().map(|&view| front_end_scene(view, aspect)).collect();
                    let frames = frames(&views, aspect);
                    let furthest = |points: &[Vec<Vec3>]| points.iter().flat_map(|points| frames.iter().map(|frame| out(points, frame))).fold(f32::NEG_INFINITY, f32::max);
                    let before = furthest(&names.each_ref().map(|names| names.corners.clone()));
                    worst = worst.max(before);
                    if let Some(fit) = fit(&names, &frames) {
                        (moves, smallest) = (moves + 1, smallest.min(fit.scale));
                        let after = furthest(&[0, 1].map(|side| fit.placed(side, &names[side])));
                        assert!(before > -1e-4 && after < 0. && fit.scale > SMALLEST, "{path} start {start} aspect {aspect}: {before}, {after}, {fit:?}");
                    } else {
                        assert!(before <= 1e-4, "{path} start {start} aspect {aspect}: cut by {before} and left alone");
                    }
                }
            }
            println!("NF results {path}: {worst:.3}, {moves} moved, size {smallest:.2}");
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }); });
        assert!(staged.into_inner() > 0);
    }

    /// Every kind of intro with names, the shapes of real screens, many starts
    /// of the sway, and both short names and lines that fill their boxes.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_names_beside_the_cars_are_always_whole() {
        use crate::touge_event::Format;
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let root = &root;
        std::thread::scope(|scope| for (kind, path, slots) in [
            ("grid", "europe/milan/route_0", &[2, 3, 11][..]),
            ("grid", "usa/detroit/route_0", &[3, 4]),
            ("grid", "europe/spa_francorchamps/route_1", &[0, 7]),
            ("grid", "europe/spa_francorchamps/route_3", &[2, 5]),
            ("grid", "japan/shibuya/route_1", &[3, 4]),
            ("grid", "usa/san_fran/route_4", &[3, 4]),
            ("grid", "europe/donington/route_0", &[0, 1]),
            ("head to head", "usa/washington/route_0", &[0]),
            ("head to head", "europe/milan/route_0", &[0]),
            ("drift", "japan/shibuya/route_1", &[0]),
            ("pro touge", "japan/haruna/route_1", &[0]),
            ("midnight touge", "japan/haruna/route_1", &[0]),
            ("test offer", "europe/nurburgring/route_0", &[0]),
            ("test offer", "europe/donington/route_0", &[0]),
            ("test offer", "europe/le_mans/route_0", &[0]),
            ("test offer", "europe/spa_francorchamps/route_0", &[0]),
            ("test offer", "europe/jarama/route_0", &[0]),
            ("test offer", "europe/milan/route_0", &[0]),
            ("test offer", "japan/okutama/route_1", &[0]),
            ("test offer", "usa/san_fran/route_0", &[0]),
            ("test offer", "usa/washington/route_0", &[0]),
        ] { scope.spawn(move || {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let grids = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&grids).unwrap();
            let own_car;
            let stems = if kind == "test offer" {
                own_car = [match path {
                    "europe/nurburgring/route_0" => "bmw",
                    "europe/donington/route_0" => "lam",
                    "europe/le_mans/route_0" => "r10",
                    "europe/spa_francorchamps/route_0" => "787",
                    "europe/jarama/route_0" => "lac",
                    "europe/milan/route_0" => "dbr",
                    "japan/okutama/route_1" => "nsx",
                    "usa/san_fran/route_0" => "cha",
                    _ => "zon",
                }];
                &own_car[..]
            } else {
                &CARS[..]
            };
            for (&slot, stem) in slots.iter().flat_map(|slot| stems.iter().map(move |stem| (slot, *stem))) {
                let car = load(root, &route, stem);
                let own = grid::read_slot(&tree, format!("slot_{slot:02}").as_bytes(), route.subroute()).unwrap();
                let pair = (!matches!(kind, "grid" | "test offer")).then(|| pair_slots(&tree, &car));
                let (cars, player_slot, introduces, intro) = match kind {
                    "grid" => (12, 11, Some((if slot == 11 { 0 } else { slot + 1 }, Reason::EventLeader)), Intro::Grid),
                    "head to head" => (2, 0, None, Intro::HeadToHead(pair.as_ref())),
                    "drift" => (8, 0, None, Intro::DriftGp(pair.as_ref().unwrap())),
                    "test offer" => (1, 0, None, Intro::TestOffer(&own, crate::race_start::TestTarget::Lap(107.))),
                    "pro touge" => (2, 0, None, Intro::Touge(Format::Pro, pair.as_ref())),
                    _ => (2, 0, None, Intro::Touge(Format::Midnight, pair.as_ref())),
                };
                let mut source = Source::load(root, Some(Grid {
                    route: &route, track: &track, cars, player_slot, introduces, intro,
                })).unwrap();
                let design = source.letters.take().unwrap();
                let [body] = places_on(&car, std::array::from_ref(&own));
                let blocks = |long| -> (Vec<Names>, Option<Vec3>) {
                    if let Some((panel, shown)) = design.introduced() {
                        assert_eq!(shown.slot, slot);
                        let stand = Stand { height: shown.height, sideways: 0. };
                        let place = stand.beside(stand.level(&track, own.corners).unwrap(), own.corners, body, shown.right);
                        let names = panel.names(root, place, 0., text(long)).unwrap();
                        (vec![names], Some(body.w_axis.truncate()))
                    } else if let Some((panel, stand, frame)) = design.target_panel() {
                        let place = stand.beside(stand.level(&track, own.corners).unwrap(), own.corners, body, false);
                        let names = panel.names(root, place, frame, |field| match (field, long) {
                            (Field::Team, false) => "Target Lap Time",
                            (Field::Name, false) => "01:47.00",
                            (Field::Team, true) => "Target Speed",
                            (Field::Name, true) => "369 km/h",
                            _ => "",
                        }).unwrap();
                        (vec![names], None)
                    } else {
                        let (panels, stand, frames) = design.pair_panels().unwrap();
                        let markers = pair.as_ref().unwrap();
                        let places = stand.pair(&track, markers.each_ref().map(|marker| marker.corners), places_on(&car, markers)).unwrap();
                        let names = |side: usize| panels[side].names(root, places[side], frames[side],
                            |field| if field == Field::Grid { "" } else { text(long)(field) }).unwrap();
                        (vec![names(0), names(1)], None)
                    }
                };
                let sets = [false, true].map(blocks);
                let reveal = source.reveal.as_mut().unwrap();
                let (mut kept, mut moved, mut smallest, mut lowest, mut widest, mut shrunk) = (0, 0, 1f32, 0f32, 0f32, 1f32);
                let mut usual = (0f32, 1f32, 1f32);
                for start in 0..24u16 {
                    reveal.set_start(start.wrapping_mul(2657));
                    let views = reveal.reading(if start % 2 == 0 { 0. } else { 4. }, &track, sets[0].1, 1. / 30.);
                    assert!(views.len() > 60, "{kind} {path}: {} views", views.len());
                    for aspect in SHAPES {
                        let views: Vec<_> = views.iter().map(|&view| front_end_scene(view, aspect)).collect();
                        let frames = frames(&views, aspect);
                        for (long, (blocks, _)) in sets.iter().enumerate() {
                            let before = blocks.iter().flat_map(|block| frames.iter().map(|frame| out(&block.corners, frame)))
                                .fold(f32::NEG_INFINITY, f32::max);
                            let label = format!("{kind} {path} slot {slot} {stem} start {start} aspect {aspect:.2} long {long}");
                            let Some(fit) = fit(blocks, &frames) else {
                                assert!(before <= 1e-4, "{label}: cut by {before} and left alone");
                                kept += 1;
                                continue;
                            };
                            // [V] The recording of offer 16 shows the target whole in the original's place.
                            assert!(kind != "test offer", "{label}: {before}, {fit:?}");
                            moved += 1;
                            (smallest, lowest) = (smallest.min(fit.scale), lowest.max(fit.down));
                            widest = fit.across.iter().fold(widest, |most, by| most.max(by.abs()));
                            assert!(before > -1e-4, "{label}: {before} was whole, {fit:?}");
                            for (side, block) in blocks.iter().enumerate() {
                                let placed = fit.placed(side, block);
                                let after = frames.iter().map(|frame| out(&placed, frame)).fold(f32::NEG_INFINITY, f32::max);
                                assert!(after < 0., "{label}: still cut by {after}, {fit:?}");
                                let by = number(block, fit.down);
                                shrunk = shrunk.min(by);
                                assert!(by > SMALLEST - 1e-3, "{label}: number {by}, {fit:?}");
                                if long == 0 && (aspect - 16. / 9.).abs() < 0.01 && fit.down > usual.0 {
                                    usual = (fit.down, fit.scale, by);
                                }
                            }
                            assert!(fit.scale > SMALLEST, "{label}: {fit:?}");
                        }
                    }
                }
                println!("NF {kind} {path} slot {slot} {stem}: {kept} left alone, {moved} moved; down to {lowest:.2} m, the number to {shrunk:.2}, sideways {widest:.2} m, size {smallest:.2}; short lines in 16:9 {usual:.2?}");
            }
        }); });
    }
}
