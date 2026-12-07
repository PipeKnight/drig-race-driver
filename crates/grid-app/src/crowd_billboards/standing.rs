//! Select regular meshes and their independent cards from the same camera.

use super::{NearModels, Prepared, Projection, Transform, Vec3, standing_lod};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Visibility {
    pub(super) meshes: BTreeMap<usize, (usize, u8)>,
    pub(super) cards: Vec<Option<u8>>,
}

pub(super) fn select(
    source: &Prepared,
    models: &NearModels,
    view: &Transform,
    projection: &Projection,
    speed: f32,
) -> Visibility {
    let Projection::Perspective(lens) = projection else { return Visibility::default() };
    let Some(scale) = standing_lod::distance_scale(lens.fov) else { return Visibility::default() };
    let eye = view.translation;
    let forward = *view.forward();
    let right = *view.right();
    let up = *view.up();
    let half_height = (lens.fov * 0.5).tan();
    let half_width = half_height * lens.aspect_ratio;
    let planes = [forward, forward * half_width + right, forward * half_width - right,
                  forward * half_height + up, forward * half_height - up];
    let mut result = Visibility { meshes: BTreeMap::new(), cards: vec![None; source.rows.len()] };
    let mut candidates = Vec::new();
    let mut coverages = Vec::new();
    let mut cell = None;
    let mut cell_in_range = false;
    for &actor in &source.regular_rows {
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
        let coverage = profile.coverage(distance, row.opaque);
        let centre = delta + Vec3::Y;
        let inside = planes.iter().all(|&plane| {
            plane.dot(centre) + plane.abs().dot(Vec3::new(0.5, 1., 0.5)) >= 0.
        });
        if distance < standing_lod::RANGE && coverage.mesh > 0. && inside {
            // Until it wins a mesh slot, treat this card as a mesh fallback.
            if candidates.len() < standing_lod::TRAVERSAL_LIMIT {
                candidates.push(standing_lod::Candidate {
                    actor: coverages.len(), distance, profile,
                });
                coverages.push((actor, coverage));
            }
            result.cards[actor] = Some(coverage.card(true));
        } else {
            result.cards[actor] = Some(coverage.card(false));
        }
    }
    standing_lod::select(&mut candidates, speed, |index, slot| {
        let (actor, coverage) = coverages[index];
        result.meshes.insert(actor, (slot, (coverage.mesh * 255.) as u8));
        result.cards[actor] = Some(coverage.card(false));
    });
    result
}
