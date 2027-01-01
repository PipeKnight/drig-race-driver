//! Limit the two per-sample backing copies to the visible scenery glass.
//! glass_simple.fx reads exactly its own pixel (textureLoad in mapped_ornament.wgsl).
//! Do not extend this to refractive or displaced materials.
use super::*;
use bevy::{
    camera::{primitives::Aabb, visibility::NoFrustumCulling},
    render::{Extract, ExtractSchedule, sync_world::MainEntity, view::ExtractedView},
};

#[derive(Component)]
pub(crate) struct Pane;

pub(crate) fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && *ENABLED.get_or_init(|| crate::dev::var("GRID_METAL_PANE_SCISSOR").as_deref() != Ok("0"))
}

#[derive(Resource, Default)]
struct PaneBoxes(HashMap<MainEntity, Mat4>);

pub(super) fn install(render: &mut SubApp) {
    if enabled() {
        render
            .init_resource::<PaneBoxes>()
            .add_systems(ExtractSchedule, extract);
    }
}

type PaneQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static GlobalTransform, &'static Aabb),
    (With<Pane>, Without<NoFrustumCulling>),
>;

// Rebuild from the current transforms, including moved and removed objects.
fn extract(mut dest: ResMut<PaneBoxes>, q: Extract<PaneQuery<'_, '_>>) {
    dest.0.clear();
    for (entity, t, aabb) in &q {
        let local = Mat4::from_scale_rotation_translation(
            Vec3::from(aabb.half_extents) * 1.02 + Vec3::splat(0.02),
            Quat::IDENTITY,
            Vec3::from(aabb.center),
        );
        dest.0.insert(entity.into(), t.to_matrix() * local);
    }
}

// With positive w throughout the box, extrema of x/w and y/w are at corners.
// Fall back to the full pass for eye-plane intersections and unknown bounds.
fn project(m: Mat4, size: Vec2) -> Option<IRect> {
    let c = m.w_axis;
    let r = m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs();
    if !r.is_finite() || !c.is_finite() || c.w - r.w <= 0.001 {
        return None;
    }
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    for x in [c - m.x_axis, c + m.x_axis] {
        for y in [x - m.y_axis, x + m.y_axis] {
            for p in [y - m.z_axis, y + m.z_axis] {
                let ndc = p.truncate().truncate() / p.w;
                if !ndc.is_finite() {
                    return None;
                }
                let uv = ndc * Vec2::new(0.5, -0.5) + Vec2::splat(0.5);
                lo = lo.min(uv);
                hi = hi.max(uv);
            }
        }
    }
    // Leave room for subpixel projection jitter, lane offsets and rounding.
    let a = (lo * size - 8.0).floor().max(Vec2::ZERO);
    let b = (hi * size + 8.0).ceil().min(size);
    if b.cmple(a).any() {
        return Some(IRect::EMPTY);
    }
    Some(IRect::from_corners(a.as_ivec2(), b.as_ivec2()))
}

// fill() adds precisely the same items to both lanes. Transmissive3d disables
// automatic batching, so each phase item identifies one mesh.
pub(super) fn region(
    input: &MainTransmissivePassInput,
    phase: &SortedRenderPhase<Transmissive3d>,
    extent: Extent3d,
) -> Option<IRect> {
    if input.camera.viewport.is_some() || phase.items.is_empty() {
        return None;
    }
    let boxes = input.world.get_resource::<PaneBoxes>()?;
    let v = input.world.get::<ExtractedView>(input.view_entity)?;
    let projection = v
        .clip_from_world
        .unwrap_or_else(|| v.clip_from_view * v.world_from_view.to_matrix().inverse());
    let size = Vec2::new(extent.width as f32, extent.height as f32);
    let mut all = IRect::EMPTY;
    for item in phase.items.values() {
        let model = boxes.0.get(&item.entity.1)?;
        let rect = project(projection * *model, size)?;
        if !rect.is_empty() {
            all = all.union(rect);
        }
    }
    (!all.is_empty()).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_pads_inverts_y_and_clamps_to_the_target() {
        let size = Vec2::new(400., 200.);
        let m = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.25),
            Quat::IDENTITY,
            Vec3::new(1., 0.5, 0.),
        );
        assert_eq!(project(m, size), Some(IRect::new(342, 17, 400, 83)));
        assert_eq!(
            project(Mat4::IDENTITY, size),
            Some(IRect::new(0, 0, 400, 200))
        );
        for axis in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y] {
            assert_eq!(
                project(Mat4::from_translation(axis * 3.), size),
                Some(IRect::EMPTY)
            );
        }
        // Keep the jitter margin for a box just outside the image.
        assert_eq!(
            project(Mat4::from_translation(Vec3::X * 2.015625), size),
            Some(IRect::new(395, 0, 400, 200))
        );
    }
    #[test]
    fn perspective_includes_near_corners_and_rejects_unsafe_boxes() {
        let size = Vec2::splat(400.);
        let mut m = Mat4::IDENTITY;
        m.w_axis.w = 3.;
        m.z_axis.w = 1.;
        assert_eq!(project(m, size), Some(IRect::new(92, 92, 308, 308)));
        m.w_axis.w = 1.;
        assert_eq!(project(m, size), None);
        assert_eq!(project(Mat4::NAN, size), None);
    }
}
