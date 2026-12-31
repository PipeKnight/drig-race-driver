//! Purchased ordered circuit gates for the independent practice-lap policy.
use crate::route::Route;
use grid_formats::{binxml, progress};
pub use grid_world::lap_timing::Event;
use grid_world::lap_timing::{Course, Policy};
use std::{io::Read, path::Path};
pub struct Prepared {
    pub course: Course,
    pub progress: progress::Progress,
}
/// The default (Donington) route's gates.
pub fn load(root: &Path) -> Result<Prepared, Box<dyn std::error::Error>> {
    load_route(root, &Route::default())
}
pub fn load_route(root: &Path, route: &Route) -> Result<Prepared, Box<dyn std::error::Error>> {
    let mut progress = read_route(root, route)?;
    if progress.kind == progress::TrackKind::PointToPoint {
        return run(progress, route.subroute());
    }
    let finish: Vec<_> = progress
        .routes
        .first()
        .map(|r| {
            r.splits
                .iter()
                .filter(|s| s.kind == progress::SplitKind::Finish)
                .map(|s| s.gate)
                .collect()
        })
        .unwrap_or_default();
    if progress.routes.len() != 1 || finish.len() != 1 {
        return Err("prototype lap timing requires one forward route with one finish gate".into());
    }
    start_at_finish(&mut progress, finish[0]);
    let endpoints: Vec<_> = progress.gates.iter().map(|g| [g.left, g.right]).collect();
    let sectors: Vec<_> = progress.routes[0]
        .splits
        .iter()
        .filter_map(|s| (s.kind == progress::SplitKind::Time).then_some(s.gate))
        .collect();
    let required: Vec<_> = std::iter::once(0).chain(sectors.iter().copied()).collect();
    let course = Course::new(&endpoints, &sectors, Policy::default())?.with_required(&required)?;
    Ok(Prepared { course, progress })
}

/// The route's `progress_track.xml` as the file holds it, without the lap
/// preparation of [`load_route`].
pub fn read_route(
    root: &Path,
    route: &Route,
) -> Result<progress::Progress, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    grid_formats::game_fs::open(root.join(route.file("progress_track.xml")))?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("source lap progress exceeds bound".into());
    }
    let document = binxml::read(&bytes)?;
    Ok(progress::read(&document)?)
}

/// A point-to-point route as one run: the subroute's start gate becomes gate
/// 0 and the first finish gate in its direction the last gate; gates and
/// points are re-ordered in travel order and measured from the start, and
/// the time splits between them are the sectors.
///
/// [V] Haruna ships per folder a `forwards` route (start, two time splits,
/// one or two finishes) and a `reverse` route with start and finish
/// swapped; the Yokohama arenas one route with a start and a finish.
fn run(
    mut progress: progress::Progress,
    subroute: u8,
) -> Result<Prepared, Box<dyn std::error::Error>> {
    use progress::SplitKind::{Finish, Start, Time};
    let route = progress
        .routes
        .get(subroute as usize)
        .ok_or("point-to-point subroute absent")?;
    let gates_of = |kind| -> Vec<usize> {
        route
            .splits
            .iter()
            .filter(|s| s.kind == kind)
            .map(|s| s.gate)
            .collect()
    };
    let reverse = route.reverse;
    let (start, finish) = run_ends(&gates_of(Start), &gates_of(Finish), reverse)?;
    let order: Vec<usize> = if reverse {
        (finish..=start).rev().collect()
    } else {
        (start..=finish).collect()
    };
    let origin = progress.gates[start].distance;
    let end = progress.gates[finish].distance;
    let measure = |d: f32| if reverse { origin - d } else { d - origin };
    let sectors: Vec<usize> = gates_of(Time)
        .into_iter()
        .filter_map(|g| order.iter().position(|&o| o == g))
        .filter(|&i| i > 0 && i + 1 < order.len())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut gates: Vec<_> = std::mem::take(&mut progress.gates)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| order.contains(i))
        .map(|(_, g)| g)
        .collect();
    if reverse {
        gates.reverse();
    }
    for g in &mut gates {
        g.distance = measure(g.distance);
    }
    let (lo, hi) = (origin.min(end), origin.max(end));
    let mut points: Vec<_> = std::mem::take(&mut progress.points)
        .into_iter()
        .filter(|p| (lo..=hi).contains(&p.distance))
        .collect();
    if reverse {
        points.reverse();
    }
    for p in &mut points {
        p.distance = measure(p.distance);
    }
    let last = gates.len() - 1;
    progress.gates = gates;
    progress.points = points;
    progress.total_distance = (end - origin).abs();
    progress.routes = vec![progress::Route {
        splits: std::iter::once(progress::Split {
            kind: Start,
            gate: 0,
        })
        .chain(sectors.iter().map(|&gate| progress::Split { kind: Time, gate }))
        .chain(std::iter::once(progress::Split {
            kind: Finish,
            gate: last,
        }))
        .collect(),
        // Gates and points are already in travel order; the flag still says
        // the run goes against the file's order (the reset line's directions,
        // source_vehicle::player_reset::ResetLine).
        reverse,
    }];
    let endpoints: Vec<_> = progress.gates.iter().map(|g| [g.left, g.right]).collect();
    let required: Vec<_> = std::iter::once(0)
        .chain(sectors.iter().copied())
        .chain(std::iter::once(last))
        .collect();
    let course = Course::open(&endpoints, &sectors, Policy::default())?.with_required(&required)?;
    Ok(Prepared { course, progress })
}

/// The start and finish gate of a run whose route names several of either
/// (Haruna route 0 finishes at gates 90 and 238; its `reverse` starts there).
/// [D] The original raises one event per crossed split (0x9148F0), not per
/// route end: the first start crossed runs the timer and later ones change
/// nothing (0x913BE0 type 0, 0x90D6A0), and any finish crossed after that
/// completes the lap (type 1, 0x912170). So the first finish beyond the start
/// ends the run. AUTHORED: of several starts the last one before that finish
/// begins it, so route 0 is the same road both ways; the original has no grid
/// for that direction, and `start_grid` builds one before this gate.
pub(crate) fn run_ends(
    starts: &[usize],
    finishes: &[usize],
    reverse: bool,
) -> Result<(usize, usize), &'static str> {
    let first = |gates: &mut dyn Iterator<Item = usize>| {
        if reverse { gates.max() } else { gates.min() }
    };
    let beyond = |g: usize, from: usize| if reverse { g < from } else { g > from };
    let start = first(&mut starts.iter().copied()).ok_or("point-to-point run has no start gate")?;
    let finish = first(&mut finishes.iter().copied().filter(|&g| beyond(g, start)))
        .ok_or("point-to-point run has no finish ahead of its start")?;
    let last = starts.iter().copied().filter(|&g| beyond(finish, g));
    let start = if reverse { last.min() } else { last.max() }.unwrap_or(start);
    Ok((start, finish))
}

/// Re-index a circuit so its finish gate is gate 0: gates, points and their
/// distances are rotated and measured from the finish, and the splits follow.
/// Routes whose finish is already gate 0 (Donington, Nürburgring, Istanbul
/// Park, Long Beach route 0) are unchanged; Donington routes 1-3, Nürburgring
/// route 3, Jarama route 1 and Le Mans finish at a later gate
/// (docs/LONG_BEACH.md "Finish gates").
fn start_at_finish(progress: &mut progress::Progress, finish: usize) {
    if finish == 0 {
        return;
    }
    let n = progress.gates.len();
    let total = progress.total_distance;
    let origin = progress.gates[finish].distance;
    let shift = |d: f32| {
        let d = d - origin;
        if d < 0. { d + total } else { d }
    };
    progress.gates.rotate_left(finish);
    for g in &mut progress.gates {
        g.distance = shift(g.distance);
    }
    let first = progress
        .points
        .iter()
        .position(|p| p.distance >= origin)
        .unwrap_or(0);
    progress.points.rotate_left(first);
    for p in &mut progress.points {
        p.distance = shift(p.distance);
    }
    for split in &mut progress.routes[0].splits {
        split.gate = (split.gate + n - finish) % n;
    }
    progress.routes[0].splits.sort_by_key(|s| s.gate);
}

/// Every run of every shipped layout with a progress file (asset tests).
#[cfg(test)]
pub(crate) fn shipped_routes(root: &Path) -> Vec<Route> {
    let list = |dir: std::path::PathBuf| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.unwrap().file_name().into_string().ok())
            .collect();
        names.sort();
        names
    };
    let mut routes = Vec::new();
    for region in list(root.join("tracks")) {
        if !root.join("tracks").join(&region).is_dir() {
            continue;
        }
        for track in list(root.join("tracks").join(&region)) {
            let folder = root.join("tracks").join(&region).join(&track);
            if !folder.is_dir() {
                continue;
            }
            for name in list(folder).iter().filter(|n| n.starts_with("route_")) {
                let path = format!("tracks/{region}/{track}/{name}");
                let Ok(route) = Route::new(&path) else { continue };
                if !root.join(route.file("progress_track.xml")).is_file() {
                    continue;
                }
                let runs = read_route(root, &route).unwrap().routes.len() as u8;
                routes.extend((0..runs).map(|run| route.clone().with_subroute(run).unwrap()));
            }
        }
    }
    routes
}

#[cfg(test)]
mod tests {
    use super::*;
    use progress::{Gate, Point, Progress, Split, SplitKind};

    fn circuit(finish: usize) -> Progress {
        let gate = |d: f32| Gate {
            distance: d,
            left: [d, 0., -5.],
            right: [d, 0., 5.],
        };
        Progress {
            kind: progress::TrackKind::Circuit,
            total_distance: 100.,
            gates: [0., 20., 40., 60., 80.].map(gate).into(),
            points: [0., 10., 30., 50., 70., 90.]
                .map(|d| Point {
                    distance: d,
                    position: [d, 0., 0.],
                })
                .into(),
            routes: vec![progress::Route {
                splits: vec![
                    Split {
                        kind: SplitKind::Time,
                        gate: 1,
                    },
                    Split {
                        kind: SplitKind::Finish,
                        gate: finish,
                    },
                    Split {
                        kind: SplitKind::Time,
                        gate: 4,
                    },
                ],
                reverse: false,
            }],
        }
    }

    #[test]
    fn a_later_finish_gate_becomes_gate_zero() {
        let mut p = circuit(3);
        start_at_finish(&mut p, 3);
        assert_eq!(p.gates[0].left[0], 60.);
        assert_eq!(
            p.gates.iter().map(|g| g.distance).collect::<Vec<_>>(),
            [0., 20., 40., 60., 80.]
        );
        assert_eq!(
            p.gates.iter().map(|g| g.left[0]).collect::<Vec<_>>(),
            [60., 80., 0., 20., 40.]
        );
        assert_eq!(
            p.points
                .iter()
                .map(|q| (q.distance, q.position[0]))
                .collect::<Vec<_>>(),
            [
                (10., 70.),
                (30., 90.),
                (40., 0.),
                (50., 10.),
                (70., 30.),
                (90., 50.)
            ]
        );
        let splits: Vec<_> = p.routes[0]
            .splits
            .iter()
            .map(|s| (s.kind, s.gate))
            .collect();
        assert_eq!(
            splits,
            [
                (SplitKind::Finish, 0),
                (SplitKind::Time, 1),
                (SplitKind::Time, 3)
            ]
        );
        // A finish at gate 0 leaves everything as read.
        let mut q = circuit(0);
        start_at_finish(&mut q, 0);
        assert_eq!(q.gates[0].left[0], 0.);
        assert_eq!(q.routes[0].splits[0].gate, 1);
    }

    #[test]
    fn a_run_goes_from_its_first_start_to_the_first_finish_beyond_it() {
        // Haruna route 0, both ways.
        assert_eq!(run_ends(&[4], &[90, 238], false), Ok((4, 90)));
        assert_eq!(run_ends(&[90, 238], &[4], true), Ok((90, 4)));
        // A finish behind the start does not count.
        assert_eq!(run_ends(&[10], &[2, 40], false), Ok((10, 40)));
        assert!(run_ends(&[2], &[0], false).is_err());
        assert!(run_ends(&[], &[5], false).is_err());
    }

    /// Every shipped layout, each way it can run: a point carried through its
    /// gate midpoints completes a valid lap (circuits two) with every sector.
    /// Only the placeholder arenas (two or three gates, raced as Freestyle,
    /// which ignores progress) may refuse.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn every_shipped_layout_times_its_laps() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let (mut timed, mut refused) = (0, Vec::new());
        for route in shipped_routes(root) {
            let name = format!("{} subroute {}", route.path(), route.subroute());
            match load_route(root, &route) {
                Ok(prepared) => {
                    drive_gates(&prepared, &name);
                    timed += 1;
                }
                Err(e) => {
                    let gates = read_route(root, &route).unwrap().gates.len();
                    assert!(gates <= 3, "{name}: {e}");
                    refused.push(name);
                }
            }
        }
        println!("{timed} runs timed; placeholders refused: {refused:?}");
        assert!(timed >= 99, "{timed}");
    }

    fn drive_gates(prepared: &Prepared, what: &str) {
        let course = &prepared.course;
        let n = course.gate_count();
        // Each required gate is crossed along its own normal, 1 m either side;
        // between gates the point is carried in steps under the jump limit.
        let near = |g: usize, side: f64| -> [f64; 3] {
            let (c, normal) = course.gate_frame(g).unwrap();
            [c[0] + side * normal[0], c[1], c[2] + side * normal[1]]
        };
        let single = |p: [f64; 3]| p.map(|v| v as f32);
        let mut at = near(0, -1.);
        let mut state = grid_world::lap_timing::State::new(course, single(at)).unwrap();
        let mut tick = 0u32;
        let mut finished = Vec::new();
        let mut go = |to: [f64; 3]| {
            let length = (0..3).map(|i| (to[i] - at[i]).powi(2)).sum::<f64>().sqrt();
            let steps = (length / 20.).ceil().max(1.);
            let from = at;
            for k in 1..=steps as u32 {
                let t = f64::from(k) / steps;
                at = std::array::from_fn(|i| from[i] + t * (to[i] - from[i]));
                tick += 1;
                let out = state
                    .advance(course, single(at), f64::from(tick) * 0.016)
                    .unwrap();
                state = out.state;
                finished.extend(out.events.into_iter().filter_map(|e| match e {
                    Event::Finished(lap) => Some(lap),
                    _ => None,
                }));
            }
        };
        let laps = if course.is_open() { 1 } else { 2 };
        for _ in 0..laps {
            for gate in 0..n {
                go(near(gate, -1.));
                go(near(gate, 1.));
            }
        }
        if !course.is_open() {
            go(near(0, -1.));
            go(near(0, 1.));
        }
        let sectors = prepared.progress.routes[0]
            .splits
            .iter()
            .filter(|s| s.kind == SplitKind::Time)
            .count();
        assert_eq!(finished.len(), laps, "{what}: {finished:?}");
        for lap in &finished {
            assert!(lap.valid, "{what}: {lap:?}");
            assert_eq!(lap.sectors.len(), sectors + 1, "{what}");
            assert!(lap.sectors.iter().all(Option::is_some), "{what}: {lap:?}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn routes_finishing_at_a_later_gate_load() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        for (path, finish) in [
            ("tracks/europe/donington/route_1", 54),
            ("tracks/europe/nurburgring/route_3", 72),
            ("tracks/europe/jarama/route_1", 67),
            ("tracks/europe/le_mans/route_0", 157),
        ] {
            let route = Route::new(path).unwrap();
            let prepared = load_route(root, &route).unwrap();
            let raw = {
                let bytes = grid_formats::game_fs::read(root.join(route.file("progress_track.xml"))).unwrap();
                let doc = binxml::read(&bytes).unwrap();
                progress::read(&doc).unwrap()
            };
            assert_eq!(prepared.progress.gates.len(), raw.gates.len(), "{path}");
            assert_eq!(
                prepared.progress.gates[0].left, raw.gates[finish].left,
                "{path}"
            );
            assert_eq!(prepared.progress.gates[0].distance, 0., "{path}");
            assert_eq!(prepared.course.gate_count(), raw.gates.len(), "{path}");
            assert_eq!(prepared.course.required_gates().len(), 3, "{path}");
        }
    }
}
