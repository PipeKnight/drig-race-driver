//! The start grid of a route in one direction.
//!
//! The original's `grids.pssg` holds one standing-start group per progress
//! subroute (`grid_formats::grid::read_slot`). Haruna route 0 has both
//! directions in its AI lines and its progress file, but a group only for
//! the first one [D], so the original cannot start there the other way
//! round. AUTHORED for a direction without a group: the route's own group of
//! the other direction, laid out before this direction's start gate. Each
//! slot keeps its distance to the start gate, its share of the road's width
//! and its size, so the gaps are the game's own.
use crate::{ai_driver::Line, route::Route};
use grid_formats::{binxml, game_fs, grid, progress, pssg};
use std::path::Path;

/// A built slot stands at least this far before the start gate (m); the
/// original's own slots of route 0 stand 10 m and 24 m before theirs.
const BEFORE_GATE: f32 = 8.;
/// A built slot's centre stays this far inside the track limits (m).
const INSIDE_LIMITS: f32 = 1.5;

/// The grid file of one route folder with the slots built for `route`'s
/// direction, if the file has none for it.
pub struct StartGrid {
    bytes: Vec<u8>,
    subroute: u8,
    /// `slot_00`.. in number order.
    built: Vec<grid::Marker>,
}

impl StartGrid {
    pub fn read(root: &Path, route: &Route) -> Result<Self, Box<dyn std::error::Error>> {
        let bytes = game_fs::read(root.join(route.file("grids.pssg")))?;
        let subroute = route.subroute();
        let built = {
            let tree = pssg::read_tree(&bytes)?;
            let other = 1 - subroute.min(1);
            if grid::read_slot(&tree, b"slot_00", subroute).is_err()
                && grid::read_slot(&tree, b"slot_00", other).is_ok()
            {
                build(root, route, &contiguous(&tree, other))?
            } else {
                Vec::new()
            }
        };
        Ok(Self { bytes, subroute, built })
    }

    /// Whether the slots are built here rather than read from the file.
    pub fn is_built(&self) -> bool {
        !self.built.is_empty()
    }

    /// The slot `name` (`slot_00`..).
    pub fn slot(&self, name: &str) -> Result<grid::Marker, Box<dyn std::error::Error>> {
        if self.is_built() {
            return number(name)
                .and_then(|i| self.built.get(i))
                .copied()
                .ok_or_else(|| format!("the built start grid has no {name}").into());
        }
        Ok(grid::read_slot(&pssg::read_tree(&self.bytes)?, name.as_bytes(), self.subroute)?)
    }

    /// Contiguous slots from `slot_00`.
    pub fn len(&self) -> usize {
        if self.is_built() {
            return self.built.len();
        }
        pssg::read_tree(&self.bytes).map_or(0, |tree| contiguous(&tree, self.subroute).len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first two records of the grid group of `spawn`
    /// (`grid_formats::grid::start_records`). A built grid has them in slot
    /// order.
    pub fn records(&self, spawn: &str) -> Result<[grid::Marker; 2], Box<dyn std::error::Error>> {
        if let Some(first) = self.built.first() {
            return Ok([*first, *self.built.get(1).unwrap_or(first)]);
        }
        Ok(grid::start_records(&pssg::read_tree(&self.bytes)?, spawn.as_bytes(), self.subroute)?)
    }
}

fn number(name: &str) -> Option<usize> {
    name.strip_prefix("slot_")?.split('_').next()?.parse().ok()
}

fn contiguous(tree: &pssg::Tree<'_>, subroute: u8) -> Vec<grid::Marker> {
    (0..tree.nodes.len())
        .map_while(|i| grid::read_slot(tree, format!("slot_{i:02}").as_bytes(), subroute).ok())
        .collect()
}

/// The start gate's middle for `subroute`: where its run begins
/// (`lap_progress::run_ends`), or a circuit's finish line.
fn start_gate(progress: &progress::Progress, subroute: u8) -> Option<[f32; 3]> {
    let route = progress.routes.get(usize::from(subroute))?;
    let gates_of = |kind| -> Vec<usize> {
        route.splits.iter().filter(|s| s.kind == kind).map(|s| s.gate).collect()
    };
    let (starts, finishes) = (gates_of(progress::SplitKind::Start), gates_of(progress::SplitKind::Finish));
    let gate = match crate::lap_progress::run_ends(&starts, &finishes, route.reverse) {
        Ok((start, _)) => start,
        Err(_) => *finishes.first()?,
    };
    let gate = progress.gates.get(gate)?;
    Some(std::array::from_fn(|i| 0.5 * (gate.left[i] + gate.right[i])))
}

/// The slots `pattern` of the other direction, before `route`'s own start.
pub(crate) fn build(
    root: &Path,
    route: &Route,
    pattern: &[grid::Marker],
) -> Result<Vec<grid::Marker>, Box<dyn std::error::Error>> {
    let bytes = game_fs::read(root.join(route.file("progress_track.xml")))?;
    let progress = progress::read(&binxml::read(&bytes)?)?;
    let other = route.clone().with_subroute(1 - route.subroute())?;
    let gate = |route: &Route| {
        start_gate(&progress, route.subroute()).ok_or("the direction has no start gate")
    };
    let (from, to) = (Line::load_route(root, &other)?, Line::load_route(root, route)?);
    let (from_start, to_start) = (from.arc(gate(&other)?), to.arc(gate(route)?));
    // Distance before the start gate and share of the road's width.
    let mut places: Vec<(f32, f32)> = pattern
        .iter()
        .map(|slot| {
            let (arc, lateral, _, [left, right]) = from.limits_near(slot.center);
            let share = (lateral - left) / (right - left).max(1e-3);
            (from.distance_along(arc, from_start), share.clamp(0., 1.))
        })
        .collect();
    let nearest = places.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let shift = (BEFORE_GATE - nearest).max(0.);
    places.iter_mut().for_each(|p| p.0 += shift);
    places
        .iter()
        .zip(pattern)
        .map(|(&(before, share), slot)| {
            let (center, forward) = to
                .across(to_start - before, share, INSIDE_LIMITS)
                .ok_or("the road before the start gate is too short for a grid")?;
            let size = |a: usize, b: usize| {
                (0..3).map(|i| (slot.corners[a][i] - slot.corners[b][i]).powi(2)).sum::<f32>().sqrt()
            };
            let (half_width, half_length) = (size(1, 0) * 0.5, size(0, 2) * 0.5);
            // A marker faces along its local -Z; +X is the driver's right.
            let [x, _, z] = forward;
            let transform = [
                -z, 0., x, 0., 0., 1., 0., 0., -x, 0., -z, 0., center[0], center[1], center[2], 1.,
            ];
            Ok(grid::from_bounds(
                transform,
                [-half_width, 0., -half_length, half_width, 0., half_length],
            )?)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::{HARUNA, HARUNA_RACED};

    fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn game_root() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT").unwrap().into()
    }

    /// The rule gives the original's own second grids back: on every raced
    /// Haruna road, built from the other direction's group, both directions.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn built_grids_stand_where_the_originals_do() {
        let root = game_root();
        for path in HARUNA_RACED {
            for subroute in [0, 1] {
                let route = Route::new(path).unwrap().with_subroute(subroute).unwrap();
                let file = StartGrid::read(&root, &route).unwrap();
                assert!(!file.is_built(), "{path} {subroute}");
                let other = route.clone().with_subroute(1 - subroute).unwrap();
                let pattern = {
                    let tree_grid = StartGrid::read(&root, &other).unwrap();
                    [tree_grid.slot("slot_00").unwrap(), tree_grid.slot("slot_01").unwrap()]
                };
                let built = build(&root, &route, &pattern).unwrap();
                assert_eq!(built.len(), 2);
                for (i, slot) in built.iter().enumerate() {
                    let original = file.slot(&format!("slot_{i:02}")).unwrap();
                    let turn: f32 = (0..3).map(|k| slot.forward[k] * original.forward[k]).sum();
                    println!(
                        "{path} {subroute} slot {i}: {:.1} m from the original's, cos {turn:.3}",
                        flat(slot.center, original.center)
                    );
                    assert!(turn > 0.94, "{path} {subroute} slot {i} faces away: {turn}");
                    assert!(flat(slot.center, original.center) < 45., "{path} {subroute} slot {i}");
                }
                let gap = |s: &[grid::Marker]| flat(s[0].center, s[1].center);
                assert!((gap(&built) - gap(&pattern)).abs() < 3., "{path} {subroute}");
            }
        }
    }

    /// Haruna route 0 has no group for its second direction.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_direction_without_a_group_gets_a_grid() {
        let root = game_root();
        let route = Route::new("tracks/japan/haruna/route_0").unwrap();
        assert!(!StartGrid::read(&root, &route).unwrap().is_built());
        let route = route.with_subroute(1).unwrap();
        let grid = StartGrid::read(&root, &route).unwrap();
        assert!(grid.is_built());
        assert_eq!(grid.len(), 2);
        assert!(grid.slot("slot_02").is_err());
        let line = Line::load_route(&root, &route).unwrap();
        for name in ["slot_00", "slot_01"] {
            let slot = grid.slot(name).unwrap();
            let (arc, lateral, _, [left, right]) = line.limits_near(slot.center);
            println!("{name} {:?} arc {arc:.1} lateral {lateral:.2} in {left:.2}..{right:.2}", slot.center);
            assert!(left + 1. <= lateral && lateral <= right - 1.);
            let along = line.direction(arc);
            assert!(along[0] * slot.forward[0] + along[2] * slot.forward[2] > 0.94);
            // The wrong-way sign reads `line`; the reset's line runs that way too.
            let progress = crate::lap_progress::load_route(&root, &route).unwrap().progress;
            let resets = crate::source_vehicle::player_reset::ResetLine::from_progress(&progress).unwrap();
            let (at, way) = resets.line.point_at(0.);
            assert!(way[0] * slot.forward[0] + way[2] * slot.forward[2] > 0.9, "{way:?}");
            assert!((slot.center[1] - at[1]).abs() < 3. && flat(slot.center, at) < 40., "{at:?}");
        }
    }

    /// A route that has its grid is read as before, and a stem that is no
    /// slot is refused.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_shipped_grid_is_the_files_own() {
        let root = game_root();
        for (path, slots) in [(crate::route::DONINGTON, 20), (HARUNA, 2)] {
            let route = Route::new(path).unwrap();
            let grid = StartGrid::read(&root, &route).unwrap();
            assert!(grid.len() >= slots, "{path} {}", grid.len());
            let bytes = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let file = grid::read_slot(&tree, b"slot_01", 0).unwrap();
            assert_eq!(grid.slot("slot_01").unwrap().corners, file.corners);
            assert!(grid.slot("front").is_err());
        }
    }
}
