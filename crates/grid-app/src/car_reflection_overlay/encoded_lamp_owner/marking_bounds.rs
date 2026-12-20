//! A long road marking can cross the camera plane with almost none of
//! its triangles on screen. Its world box then includes empty space on
//! both sides of the camera. Bound the transfers by the actual draw.
use super::{
    Bounds, HashMap, MainEntity, PhaseItem, RECT_MARGIN, Range, Span, join, slab_segment,
    transfer_rect,
};
use bevy::{mesh::PrimitiveTopology, prelude::*};

// Bound per-frame extraction and projection even for custom track meshes.
// A span with any missing range keeps its original conservative bounds.
const MAX_TRIANGLES: usize = 32_768;

#[derive(Default)]
pub(super) struct Markings {
    ranges: HashMap<MainEntity, Range<usize>>,
    triangles: Vec<[Vec3; 3]>,
}

impl Markings {
    pub(super) fn clear(&mut self) {
        self.ranges.clear();
        self.triangles.clear();
    }

    // The source-basis vertex shader applies just the mesh transform to
    // these positions. Use the current mesh and transform, never last
    // frame's projected bounds. Bound CPU work on large or modded tracks.
    pub(super) fn add(&mut self, entity: MainEntity, transform: &GlobalTransform, mesh: &Mesh) {
        let Ok(indices) = mesh.try_indices() else {
            return;
        };
        let start = self.triangles.len();
        let count = indices.len() / 3;
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList
            || count == 0
            || count + start > MAX_TRIANGLES
        {
            return;
        }
        let Ok(triangles) = mesh.triangles() else {
            return;
        };
        let world = transform.affine();
        self.triangles
            .extend(triangles.map(|t| t.vertices.map(|p| world.transform_point3(p))));
        if self.triangles.len() == start + count {
            self.ranges.insert(entity, start..start + count);
        }
    }

    // Only after sorting, merging, and selecting small covers. Changing
    // those decisions would also change blending and sample coverage.
    pub(super) fn tighten(&self, spans: &mut [Span], bounds: &Bounds) {
        if self.ranges.is_empty() {
            return;
        }
        for span in spans {
            let Span::Cover {
                decal: true,
                centre,
                rects,
                ..
            } = span
            else {
                continue;
            };
            let original = transfer_rect(rects, bounds.full).unwrap_or(bounds.full);
            let projected = centre
                .items
                .iter()
                .try_fold(IRect::EMPTY, |area, (_, item)| {
                    let range = self.ranges.get(&item.main_entity())?;
                    let mut area = area;
                    for vertices in &self.triangles[range.clone()] {
                        let clip = vertices.map(|v| bounds.clip_from_world * v.extend(1.));
                        area = join(area, triangle_rect(clip, bounds.size, bounds.full)?);
                    }
                    Some(area)
                });
            if let Some(area) = projected {
                let tight = area.intersect(original);
                if !tight.is_empty() && tight != original {
                    rects.clear();
                    rects.push(tight);
                    static FIRST: std::sync::Once = std::sync::Once::new();
                    FIRST.call_once(|| println!("lamp_marking_bounds active=true"));
                }
            }
        }
    }
}

// Perspective extrema over a triangle clipped to the depth slab are
// attained at the surviving vertices or edge intersections. Clip before
// dividing by w; include the translated two-sample viewport in the margin.
fn triangle_rect(clip: [Vec4; 3], size: Vec2, full: IRect) -> Option<IRect> {
    if clip.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    let mut include = |v: Vec4| {
        if v.w <= 1e-6 {
            return None;
        }
        let ndc = v.truncate().truncate() / v.w;
        let p = (ndc * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * size;
        if !p.is_finite() {
            return None;
        }
        lo = lo.min(p);
        hi = hi.max(p);
        Some(())
    };
    if clip.iter().all(|v| v.z >= 0. && v.z <= v.w) {
        for v in clip {
            include(v)?;
        }
    } else {
        for i in 0..3 {
            let (a, b) = (clip[i], clip[(i + 1) % 3]);
            if let Some((t0, t1)) = slab_segment(a, b) {
                include(a.lerp(b, t0))?;
                include(a.lerp(b, t1))?;
            }
        }
    }
    if !lo.is_finite() {
        return Some(IRect::EMPTY);
    }
    let pad = IVec2::splat(RECT_MARGIN);
    // Clamping first would pin an offscreen triangle to the screen edge,
    // growing the union of a long marking even when only its middle is
    // visible. Keep triangles within the translated viewport's margin.
    if hi.cmplt(-pad.as_vec2()).any() || lo.cmpgt(size + pad.as_vec2()).any() {
        return Some(IRect::EMPTY);
    }
    Some(
        IRect::from_corners(
            lo.clamp(Vec2::ZERO, size).floor().as_ivec2() - pad,
            hi.clamp(Vec2::ZERO, size).ceil().as_ivec2() + pad,
        )
        .intersect(full),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_triangles_do_not_extend_a_visible_marking_to_the_viewport_edges() {
        let full = IRect::new(0, 0, 1024, 512);
        let size = full.size().as_vec2();
        let projected = |x: f32, y: f32| {
            let tri = [(x, y), (x + 1., y), (x, y + 1.)]
                .map(|(x, y)| Vec4::new(x / 512. - 1., 1. - y / 256., 0.5, 1.));
            triangle_rect(tri, size, full).unwrap()
        };
        let visible = projected(512., 256.);
        assert!(visible.contains(IVec2::new(512, 256)));
        for (x, y) in [(-20., 200.), (1040., 200.), (500., -20.), (500., 540.)] {
            assert_eq!(join(visible, projected(x, y)), visible);
        }
        // A half-pixel translation can still bring the left edge into view.
        assert!(projected(-1.25, 200.).contains(IVec2::new(0, 200)));
        assert!(projected(500., -1.25).contains(IVec2::new(500, 0)));
    }

    #[test]
    fn near_clip_bounds_contain_visible_samples_with_viewport_offset() {
        let size = Vec2::new(1513., 945.);
        let full = IRect::new(0, 0, 1513, 945);
        for projection in [
            Mat4::perspective_infinite_reverse_rh(1., 1.6, 0.1),
            Mat4::perspective_rh(1., 1.6, 0.1, 100.),
        ] {
            let tri = [
                Vec3::new(0.2, -0.5, 1.),
                Vec3::new(0.3, -0.5, -8.),
                Vec3::new(1., -0.4, -6.),
            ];
            let clip = tri.map(|p| projection * p.extend(1.));
            let rect = triangle_rect(clip, size, full).unwrap();
            assert!(rect.min.x > 750 && rect.min.y > 470 && rect.max.y == full.max.y);
            for i in 0..=50 {
                for j in 0..=50 - i {
                    let p = clip[0]
                        + (clip[1] - clip[0]) * (i as f32 / 50.)
                        + (clip[2] - clip[0]) * (j as f32 / 50.);
                    if p.z >= 0. && p.z <= p.w {
                        let point = Vec2::new(1. + p.x / p.w, 1. - p.y / p.w) * size * 0.5;
                        let pixel = (point + Vec2::splat(0.5)).floor().as_ivec2();
                        assert!(!full.contains(pixel) || rect.contains(pixel));
                    }
                }
            }
        }
        assert_eq!(triangle_rect([Vec4::NAN; 3], size, full), None);
        assert_eq!(
            triangle_rect([Vec4::new(0., 0., 1., -1.); 3], size, full),
            Some(IRect::EMPTY)
        );
    }
}
