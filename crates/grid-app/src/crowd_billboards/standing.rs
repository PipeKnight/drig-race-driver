//! Select regular meshes and their independent cards from the same camera.

use super::{NearModels, Prepared, Projection, Row, Transform, Vec3, standing_lod};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The regular rows of one cell (a run of `Prepared::regular_rows`, which is
/// sorted by cell) and the box of their positions.
pub(super) struct Run {
    start: usize,
    end: usize,
    cell: u32,
    min: Vec3,
    max: Vec3,
}

/// What the walk needs of one regular row, in the order of
/// `Prepared::regular_rows` (row 541).
pub(super) struct Seat {
    position: Vec3,
    /// `Profile::offset` of the row.
    offset: f32,
    actor: u32,
    material: u32,
}

pub(super) fn seats<'a>(
    rows: &[Row],
    regular: &[usize],
    profile: impl Fn(usize) -> Option<&'a standing_lod::Profile>,
) -> Vec<Seat> {
    let seat = |&actor: &usize| {
        let row = &rows[actor];
        Seat {
            position: row.position,
            offset: profile(row.material).expect("regular row has authored profile").offset(row.opaque),
            actor: actor as u32,
            material: row.material as u32,
        }
    };
    regular.iter().map(seat).collect()
}

/// Splits the regular rows into their cells' runs and returns them with the
/// cards of a frame in which every run is out of range: `Some(0)` for a
/// regular row, `None` for any other row.
pub(super) fn runs(rows: &[Row], regular: &[usize]) -> (Vec<Run>, Vec<Option<u8>>) {
    let mut runs: Vec<Run> = Vec::new();
    let mut far = vec![None; rows.len()];
    for (at, &actor) in regular.iter().enumerate() {
        let row = &rows[actor];
        far[actor] = Some(0);
        let open = runs.last().is_some_and(|run| rows[regular[run.start]].cell == row.cell);
        if !open {
            runs.push(Run { start: at, end: at, cell: row.cell, min: Vec3::INFINITY, max: Vec3::NEG_INFINITY });
        }
        let run = runs.last_mut().expect("run pushed");
        run.end = at + 1;
        if row.position.is_finite() {
            run.min = run.min.min(row.position);
            run.max = run.max.max(row.position);
        } else {
            // A run with a position that is not finite is never skipped.
            run.min = Vec3::NEG_INFINITY;
            run.max = Vec3::INFINITY;
        }
    }
    (runs, far)
}

/// `GRID_CROWD_SKIP_FAR`: `0` walks every regular row as before
/// (F1586); `rows` skips the runs out of range but reads the full rows
/// (before row 541); `check` also walks every row and counts frames whose
/// results differ.
#[derive(Clone, Copy, PartialEq)]
enum SkipFar {
    Off,
    Rows,
    On,
    Check,
}

fn skip_far() -> SkipFar {
    static MODE: OnceLock<SkipFar> = OnceLock::new();
    *MODE.get_or_init(|| match crate::dev::var("GRID_CROWD_SKIP_FAR").as_deref() {
        Ok("0") => SkipFar::Off,
        Ok("rows") => SkipFar::Rows,
        Ok("check") => SkipFar::Check,
        _ => SkipFar::On,
    })
}

/// Whether no position in the box `[min, max]` is nearer to `eye` than
/// `standing_lod::RANGE`. Each rounded step of `standing_lod::distance` is
/// monotonic, so a row inside the box is at least as far as the box's
/// nearest point: it is no mesh candidate and its card is `Some(0)` either
/// way (`far_fade` is 0, and so is `Coverage::card_alone`).
fn out_of_range(eye: Vec3, min: Vec3, max: Vec3, scale: f32) -> bool {
    let nearest = eye.clamp(min, max);
    let distance = standing_lod::distance((eye - nearest).to_array(), scale);
    distance.is_nan() || distance >= standing_lod::RANGE
}

#[derive(Default)]
pub(super) struct Visibility {
    pub(super) meshes: BTreeMap<usize, (usize, u8)>,
    pub(super) cards: Vec<Option<u8>>,
}

/// Most people drawn only for the shadow they throw into the view.
const SHADOW_LIMIT: usize = 400;

/// People out of view whose shadow falls into it, nearest first, with their
/// coarsest detail. Their cards give way to the body as for anyone else, so a
/// mirror does not show both.
fn add_shadow_only(
    mut found: Vec<(f32, usize, usize, standing_lod::Coverage)>,
    cards: &mut [Option<u8>],
    mut submit: impl FnMut(usize, (usize, u8)),
) {
    found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, actor, slot, coverage) in found.into_iter().take(SHADOW_LIMIT) {
        submit(actor, (slot, coverage.mesh));
        cards[actor] = Some(coverage.card_beside_mesh());
    }
}

/// `sweep` is how far the sun moves the shadow of a person's top along the
/// ground, zero without people's shadows.
pub(super) fn select(
    source: &Prepared,
    models: &NearModels,
    view: &Transform,
    projection: &Projection,
    speed: f32,
    sweep: Vec3,
) -> Visibility {
    match skip_far() {
        SkipFar::Off => walk(source, models, view, projection, speed, sweep, false),
        SkipFar::Rows => walk(source, models, view, projection, speed, sweep, true),
        SkipFar::On => walk_seats(source, models, view, projection, speed, sweep),
        SkipFar::Check => {
            let every = walk(source, models, view, projection, speed, sweep, false);
            let skipped = walk_seats(source, models, view, projection, speed, sweep);
            check(every.meshes == skipped.meshes && every.cards == skipped.cards);
            skipped
        }
    }
}

fn check(same: bool) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    static DIFFERENT: AtomicU64 = AtomicU64::new(0);
    if !same {
        DIFFERENT.fetch_add(1, Ordering::Relaxed);
    }
    let frames = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    if frames.is_multiple_of(300) {
        println!(
            "crowd_skip_far_check frames={frames} different={}",
            DIFFERENT.load(Ordering::Relaxed)
        );
    }
}

fn walk(
    source: &Prepared,
    models: &NearModels,
    view: &Transform,
    projection: &Projection,
    speed: f32,
    sweep: Vec3,
    skip: bool,
) -> Visibility {
    let Projection::Perspective(lens) = projection else { return Visibility::default() };
    let Some(scale) = standing_lod::distance_scale(lens.fov) else { return Visibility::default() };
    let policy = standing_lod::Policy::current();
    let eye = view.translation;
    let forward = *view.forward();
    let right = *view.right();
    let up = *view.up();
    let half_height = (lens.fov * 0.5).tan();
    let half_width = half_height * lens.aspect_ratio;
    let planes = [forward, forward * half_width + right, forward * half_width - right,
                  forward * half_height + up, forward * half_height - up];
    let cards = if skip { source.far_cards.clone() } else { vec![None; source.rows.len()] };
    let mut result = Visibility { meshes: BTreeMap::new(), cards };
    let mut candidates = Vec::new();
    let mut coverages = Vec::new();
    let mut shadows = Vec::new();
    let mut cell = None;
    let mut cell_in_range = false;
    let near_runs = source.regular_runs.iter()
        .filter(|run| !(skip && out_of_range(eye, run.min, run.max, scale)));
    for &actor in near_runs.flat_map(|run| &source.regular_rows[run.start..run.end]) {
        let row = &source.rows[actor];
        let profile = source.actors[row.material].as_ref().and_then(|model| model.standing.as_ref())
            .expect("regular row has authored profile");
        let mesh_ready = models.0[row.material].as_ref().is_some_and(|levels| levels.len() == profile.slots);
        if cell != Some(row.cell) {
            cell = Some(row.cell);
            let [x0, y0, z0, x1, y1, z1] = source.regular_cells[row.cell as usize];
            let nearest = eye.clamp(Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1));
            cell_in_range = standing_lod::distance((eye - nearest).to_array(), scale) < standing_lod::RANGE;
        }
        let delta = row.position - eye;
        let distance = standing_lod::distance(delta.to_array(), scale);
        if !mesh_ready || !cell_in_range {
            result.cards[actor] = Some((standing_lod::far_fade(distance) * 255.) as u8);
            continue;
        }
        let coverage = profile.coverage(distance, row.opaque, policy.reach);
        let centre = delta + Vec3::Y;
        let within = |sweep: Vec3| planes.iter().all(|&plane| {
            plane.dot(centre) + plane.abs().dot(Vec3::new(0.5, 1., 0.5)) + plane.dot(sweep).max(0.) >= 0.
        });
        let inside = within(Vec3::ZERO);
        if coverage.mesh > 0 && !inside && sweep != Vec3::ZERO && within(sweep) {
            shadows.push((distance, actor, profile.slots - 1, coverage));
        }
        if distance < standing_lod::RANGE && coverage.mesh > 0 && inside
            && candidates.len() < standing_lod::TRAVERSAL_LIMIT
        {
            candidates.push(standing_lod::Candidate {
                actor: coverages.len(), distance, profile,
            });
            coverages.push((actor, coverage));
        }
        // A person whose body wins no place, or is out of view, is a whole card.
        result.cards[actor] = Some(coverage.card_alone());
    }
    standing_lod::select(&mut candidates, speed, policy, |index, slot| {
        let (actor, coverage) = coverages[index];
        result.meshes.insert(actor, (slot, coverage.mesh));
        result.cards[actor] = Some(coverage.card_beside_mesh());
    });
    let Visibility { meshes, cards } = &mut result;
    add_shadow_only(shadows, cards, |actor, body| {
        meshes.insert(actor, body);
    });
    result
}

/// [`walk`] with `skip`, over the compact seats: a run's cell and a
/// material's profile are looked up once, and the view is tested only for
/// a row whose mesh could be drawn.
fn walk_seats(
    source: &Prepared,
    models: &NearModels,
    view: &Transform,
    projection: &Projection,
    speed: f32,
    sweep: Vec3,
) -> Visibility {
    let Projection::Perspective(lens) = projection else { return Visibility::default() };
    let Some(scale) = standing_lod::distance_scale(lens.fov) else { return Visibility::default() };
    let policy = standing_lod::Policy::current();
    let eye = view.translation;
    let forward = *view.forward();
    let right = *view.right();
    let up = *view.up();
    let half_height = (lens.fov * 0.5).tan();
    let half_width = half_height * lens.aspect_ratio;
    let planes = [forward, forward * half_width + right, forward * half_width - right,
                  forward * half_height + up, forward * half_height - up]
        .map(|plane| (plane, plane.abs().dot(Vec3::new(0.5, 1., 0.5)), plane.dot(sweep).max(0.)));
    let profiles: Vec<_> = source.actors.iter().enumerate().map(|(material, model)| {
        let profile = model.as_ref()?.standing.as_ref()?;
        let ready = models.0[material].as_ref().is_some_and(|levels| levels.len() == profile.slots);
        Some((profile, ready))
    }).collect();
    let mut cards = source.far_cards.clone();
    let mut candidates = Vec::new();
    let mut coverages = Vec::new();
    let mut shadows = Vec::new();
    for run in &source.regular_runs {
        if out_of_range(eye, run.min, run.max, scale) {
            continue;
        }
        let [x0, y0, z0, x1, y1, z1] = source.regular_cells[run.cell as usize];
        let nearest = eye.clamp(Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1));
        let cell_in_range = standing_lod::distance((eye - nearest).to_array(), scale) < standing_lod::RANGE;
        for seat in &source.regular_seats[run.start..run.end] {
            let delta = seat.position - eye;
            let distance = standing_lod::distance(delta.to_array(), scale);
            if distance >= standing_lod::RANGE {
                // Its card is `Some(0)`, as in `far_cards`.
                continue;
            }
            let actor = seat.actor as usize;
            let (profile, ready) = profiles[seat.material as usize].expect("regular row has authored profile");
            if !ready || !cell_in_range {
                cards[actor] = Some((standing_lod::far_fade(distance) * 255.) as u8);
                continue;
            }
            // Most seats: too far for a body, whatever the view.
            if profile.whole_card(distance, seat.offset, policy.reach) {
                cards[actor] = Some(u8::MAX);
                continue;
            }
            let coverage = profile.coverage_with(distance, seat.offset, policy.reach);
            let centre = delta + Vec3::Y;
            let candidate = coverage.mesh > 0
                && planes.iter().all(|&(plane, reach, _)| plane.dot(centre) + reach >= 0.);
            if coverage.mesh > 0 && !candidate && sweep != Vec3::ZERO
                && planes.iter().all(|&(plane, reach, sweep)| plane.dot(centre) + reach + sweep >= 0.)
            {
                shadows.push((distance, actor, profile.slots - 1, coverage));
            }
            if candidate && candidates.len() < standing_lod::TRAVERSAL_LIMIT {
                candidates.push(standing_lod::Candidate { actor: coverages.len(), distance, profile });
                coverages.push((actor, coverage));
            }
            // A person whose body wins no place, or is out of view, is a whole card.
            cards[actor] = Some(coverage.card_alone());
        }
    }
    let mut meshes = Vec::new();
    standing_lod::select(&mut candidates, speed, policy, |index, slot| {
        let (actor, coverage) = coverages[index];
        meshes.push((actor, (slot, coverage.mesh)));
        cards[actor] = Some(coverage.card_beside_mesh());
    });
    add_shadow_only(shadows, &mut cards, |actor, body| meshes.push((actor, body)));
    Visibility { meshes: meshes.into_iter().collect(), cards }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(position: Vec3, cell: u32) -> Row {
        Row {
            position,
            orientation: [0.; 2],
            opaque: 0.,
            cell,
            source: [0; 2],
            material: 0,
            has_camera: false,
            sun_visibility: 1.,
            standing_appearance: 0,
            standing_scale: None,
        }
    }

    #[test]
    fn runs_split_at_cells_and_bound_their_rows() {
        let rows = vec![
            row(Vec3::new(1., 0., 0.), 0),
            row(Vec3::new(9., 9., 9.), 5),
            row(Vec3::new(-2., 3., 4.), 0),
            row(Vec3::new(f32::NAN, 0., 0.), 2),
            row(Vec3::new(5., 1., 1.), 2),
        ];
        let regular = [0, 2, 3, 4];
        let (runs, far) = runs(&rows, &regular);
        assert_eq!(far, vec![Some(0), None, Some(0), Some(0), Some(0)]);
        assert_eq!(runs.iter().map(|run| (run.start, run.end)).collect::<Vec<_>>(), [(0, 2), (2, 4)]);
        assert_eq!((runs[0].min, runs[0].max), (Vec3::new(-2., 0., 0.), Vec3::new(1., 3., 4.)));
        assert_eq!((runs[1].min, runs[1].max), (Vec3::NEG_INFINITY, Vec3::INFINITY));
    }

    #[test]
    fn a_skipped_box_holds_only_rows_out_of_range() {
        // Pseudo-random eyes and boxes around the range boundary: whenever
        // the box is out of range, so is every corner and inner point.
        let mut state = 0x9E37_79B9_u32;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32) * 600. - 300.
        };
        let scale = standing_lod::distance_scale(1.0).expect("scale");
        let mut skipped = 0;
        for _ in 0..20_000 {
            let eye = Vec3::new(next(), next() * 0.1, next());
            let a = Vec3::new(next(), next() * 0.1, next());
            let b = a + Vec3::new(next().abs() * 0.1, 3., next().abs() * 0.1);
            let points = [a, b, Vec3::new(a.x, b.y, a.z), Vec3::new(b.x, a.y, b.z), (a + b) * 0.5];
            if out_of_range(eye, a, b, scale) {
                skipped += 1;
                for point in points {
                    let distance = standing_lod::distance((point - eye).to_array(), scale);
                    assert!(distance.is_nan() || distance >= standing_lod::RANGE);
                    assert_eq!((standing_lod::far_fade(distance) * 255.) as u8, 0);
                }
            }
        }
        assert!(skipped > 1000);
    }
}
