//! Project the moving player's thin parts into the race colour pass. Batched
//! parts retain their original transforms and bounds on the hidden layer.
use bevy::{
    anti_alias::smaa::Smaa, camera::primitives::Aabb, ecs::system::SystemParam, prelude::*,
};

pub(super) const EMPTY: [Vec4; 3] = [Vec4::new(1., 1., 0., 0.); 3];

#[derive(SystemParam)]
pub(super) struct PlayerParts<'w, 's> {
    views: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Smaa>>,
    parts: Query<
        'w,
        's,
        (
            &'static crate::damage_parts::Joint,
            &'static GlobalTransform,
            &'static Aabb,
            &'static InheritedVisibility,
        ),
        With<crate::MovingPart>,
    >,
}

impl PlayerParts<'_, '_> {
    pub(super) fn bounds(&self, view: Entity) -> [Vec4; 3] {
        let Ok((camera, pose)) = self.views.get(view) else {
            return EMPTY;
        };
        let clip = camera.clip_from_view() * pose.to_matrix().inverse();
        let mut boxes = EMPTY;
        for (joint, transform, aabb, visible) in &self.parts {
            let index = match joint.name() {
                "spoiler_b" => 0,
                "wing_mirror_l" => 1,
                "wing_mirror_r" => 2,
                _ => continue,
            };
            if visible.get() {
                extend(&mut boxes[index], clip * transform.to_matrix(), aabb);
            }
        }
        boxes
    }
}

// Skip parts intersecting the near plane rather than expanding a projection
// past the viewer. Keep disjoint mirrors separate from the rear wing.
fn extend(bounds: &mut Vec4, clip: Mat4, aabb: &Aabb) {
    let mut lo = bounds.xy();
    let mut hi = bounds.zw();
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            for z in [-1., 1.] {
                let corner =
                    Vec3::from(aabb.center) + Vec3::from(aabb.half_extents) * Vec3::new(x, y, z);
                let p = clip * corner.extend(1.);
                if !p.is_finite() || p.w <= 0. || p.z > p.w || p.z < 0. {
                    return;
                }
                let uv = p.xy() / p.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5);
                lo = lo.min(uv);
                hi = hi.max(uv);
            }
        }
    }
    *bounds = Vec4::new(lo.x, lo.y, hi.x, hi.y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_box_flips_y_unions_submeshes_and_rejects_near_plane_crossings() {
        let aabb = Aabb::from_min_max(Vec3::new(-0.5, 0., 0.25), Vec3::new(0., 0.5, 0.75));
        let mut rect = EMPTY[0];
        extend(&mut rect, Mat4::IDENTITY, &aabb);
        assert_eq!(rect, Vec4::new(0.25, 0.25, 0.5, 0.5));
        extend(&mut rect, Mat4::from_translation(Vec3::X), &aabb);
        assert_eq!(rect, Vec4::new(0.25, 0.25, 1., 0.5));
        let before = rect;
        extend(
            &mut rect,
            Mat4::from_translation(Vec3::new(0., -1., 0.5)),
            &aabb,
        );
        assert_eq!(rect, before);
    }
}
