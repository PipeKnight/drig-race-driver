//! Unjittered coverage view with the main camera's physical viewport and optics.
use bevy::{
    camera::{
        CameraUpdateSystems, Exposure, Hdr, RenderTarget,
        primitives::{Aabb, Frustum},
        visibility::{RenderLayers, VisibilitySystems},
    },
    math::primitives::{HalfSpace, ViewFrustum},
    ecs::schedule::ScheduleLabel,
    light::EnvironmentMapLight,
    pbr::DistanceFog,
    prelude::*,
    render::{
        camera::{CameraRenderGraph, MipBias},
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{TextureFormat, TextureUsages},
        view::{ColorGrading, NoIndirectDrawing},
    },
};

use bevy::anti_alias::dlss::Dlss;
use crate::ViewerCamera;

#[derive(Clone, Copy, Component, ExtractComponent)]
pub(super) struct Enrollment {
    pub(super) owner: Entity,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, ScheduleLabel)]
pub(super) struct OpaqueCompanionGraph;

#[derive(Resource, Default)]
struct CompanionCamera(Option<(Entity, UVec2, Entity)>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<CompanionCamera>()
        .add_plugins(ExtractComponentPlugin::<Enrollment>::default())
        .add_systems(PostUpdate, sync_projection.before(CameraUpdateSystems))
        .add_systems(
            PostUpdate,
            (maintain_camera, sync_optics)
                .chain()
                .after(CameraUpdateSystems),
        )
        .add_systems(
            PostUpdate,
            narrow_companion_frustum
                .after(VisibilitySystems::UpdateFrusta)
                .after(VisibilitySystems::CalculateBounds)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_systems(
            PostUpdate,
            no_companion_shadows
                .after(bevy::light::SimulationLightSystems::UpdateLightFrusta)
                .before(bevy::light::SimulationLightSystems::CheckLightVisibility),
        );
}

/// The companion reads back only its 4x depth; its shaded colour is never
/// composed. Sun cascades would only repeat the owner's three maps (same
/// transform and projection) with their own caster lists and draws, so the
/// view leaves directional shadow frusta out, as the macOS mirror does, and
/// patched prepare_lights then creates no shadow views for it (row 485).
fn no_companion_shadows(
    current: Res<CompanionCamera>,
    mut lights: Query<&mut bevy::camera::primitives::CascadesFrusta>,
) {
    let Some((_, _, view)) = current.0 else {
        return;
    };
    for mut frusta in &mut lights {
        frusta.frusta.remove(&view);
    }
}

/// Screen margin around the thin parts' rectangle, in output pixels. It
/// covers MSAA sample offsets and the bilinear footprint of reduced smoke.
const CULL_MARGIN_PX: f32 = 8.0;

fn thin_cull() -> bool {
    static CULL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CULL.get_or_init(|| {
        let cull = crate::dev::var("GRID_NATIVE_THIN_CULL").as_deref() != Ok("0");
        println!("native_thin_cull enabled={cull}");
        cull
    })
}

type CompanionView<'w, 's> = Query<
    'w,
    's,
    (
        &'static Camera,
        &'static GlobalTransform,
        &'static Projection,
        &'static mut Frustum,
        Option<&'static RenderLayers>,
    ),
    With<Enrollment>,
>;

type ThinParts<'w, 's> = Query<
    'w,
    's,
    (
        &'static GlobalTransform,
        &'static Aabb,
        &'static InheritedVisibility,
        Option<&'static RenderLayers>,
    ),
    With<super::Candidate>,
>;

/// The companion's 4x depth and transparent replay are read only on the
/// thin parts' own samples (the coverage mask). Cull the companion to the
/// screen rectangle of the thin parts it can see, so its occluder draws,
/// queue and sort cover only what can hide them (row 550). With no thin
/// part on screen it culls everything; the native draw then stays off, as
/// it already does when no part is selected. `GRID_NATIVE_THIN_CULL=0`
/// keeps the full frustum for A/B timing.
fn narrow_companion_frustum(
    current: Res<CompanionCamera>,
    mut views: CompanionView,
    parts: ThinParts,
) {
    let Some((_, _, view)) = current.0 else {
        return;
    };
    if !thin_cull() {
        return;
    }
    let Ok((camera, transform, projection, mut frustum, layers)) = views.get_mut(view) else {
        return;
    };
    let full = projection.compute_frustum(transform);
    let narrowed = camera.physical_viewport_size().and_then(|size| {
        let clip_from_world = camera.clip_from_view() * transform.to_matrix().inverse();
        let all = RenderLayers::default();
        thin_rect(&full, &clip_from_world, layers.unwrap_or(&all), &parts).map(|rect| {
            rect.map(|(lo, hi)| {
                let margin = Vec2::splat(2.0 * CULL_MARGIN_PX) / size.as_vec2();
                narrow(
                    &full,
                    &clip_from_world,
                    (lo - margin).max(Vec2::NEG_ONE),
                    (hi + margin).min(Vec2::ONE),
                )
            })
        })
    });
    *frustum = match narrowed {
        // A part crosses the near plane, or the camera has no size yet.
        None => full,
        Some(Some(rect)) => rect,
        Some(None) => empty(transform),
    };
}

/// The NDC rectangle of every visible thin part. `None` means the full view
/// is needed; `Some(None)` that no thin part is on screen.
fn thin_rect(
    full: &Frustum,
    clip_from_world: &Mat4,
    layers: &RenderLayers,
    parts: &ThinParts,
) -> Option<Option<(Vec2, Vec2)>> {
    let mut rect: Option<(Vec2, Vec2)> = None;
    for (part, aabb, visible, part_layers) in parts {
        let affine = part.affine();
        if !visible.get()
            || !layers.intersects(part_layers.unwrap_or(&RenderLayers::default()))
            || !full.intersects_obb(aabb, &affine, true, false)
        {
            continue;
        }
        for i in 0..8 {
            let sign = Vec3A::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            );
            let world = affine.transform_point3a(aabb.center + sign * aabb.half_extents);
            let clip = *clip_from_world * Vec3::from(world).extend(1.0);
            if clip.w <= 1.0e-3 {
                return None;
            }
            let ndc = clip.truncate().truncate() / clip.w;
            rect = Some(rect.map_or((ndc, ndc), |(lo, hi)| (lo.min(ndc), hi.max(ndc))));
        }
    }
    Some(rect)
}

/// Bevy culls with the left, right, bottom, top and near planes only, so
/// the rectangle's sub-frustum keeps the camera's near plane and origin.
fn narrow(full: &Frustum, clip_from_world: &Mat4, lo: Vec2, hi: Vec2) -> Frustum {
    if lo.x >= hi.x || lo.y >= hi.y {
        return *full;
    }
    let center = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let rows = clip_from_world.transpose();
    // ndc' = (ndc - center) / half, written on the clip-space rows.
    let x = (rows.x_axis - center.x * rows.w_axis) / half.x;
    let y = (rows.y_axis - center.y * rows.w_axis) / half.y;
    let narrowed = Mat4::from_cols(x, y, rows.z_axis, rows.w_axis).transpose();
    let mut frustum = Frustum(ViewFrustum::from_clip_from_world(&narrowed));
    frustum.half_spaces[ViewFrustum::FAR_PLANE_IDX] =
        full.half_spaces[ViewFrustum::FAR_PLANE_IDX];
    frustum
}

/// A frustum that holds nothing: its left plane keeps only points 1e8 m
/// behind the camera, which the near plane rejects.
fn empty(transform: &GlobalTransform) -> Frustum {
    let back = transform.back().as_vec3();
    let mut half_spaces =
        [HalfSpace::new(back.extend(-back.dot(transform.translation()) - 1.0e8)); 6];
    let forward = -back;
    half_spaces[ViewFrustum::NEAR_PLANE_IDX] =
        HalfSpace::new(forward.extend(-forward.dot(transform.translation())));
    Frustum(ViewFrustum { half_spaces })
}

type MainCamera<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Camera,
        &'static Camera3d,
        &'static Projection,
        &'static Exposure,
        Option<&'static RenderLayers>,
    ),
    (With<ViewerCamera>, With<Dlss>),
>;

fn maintain_camera(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut current: ResMut<CompanionCamera>,
    main: MainCamera,
    points: Query<&PointLight>,
    spots: Query<&SpotLight>,
) {
    let supported = main.single().ok().filter(|(_, camera, _, projection, ..)| {
        camera.is_active
            && camera.viewport.is_none()
            && camera.order > isize::MIN
            && projection.is_perspective()
            && !points.iter().any(|light| light.shadow_maps_enabled)
            && !spots.iter().any(|light| light.shadow_maps_enabled)
    });
    let ready = supported.and_then(|row| {
        let size = row.1.physical_viewport_size()?;
        (size.min_element() != 0).then_some((row, size))
    });
    if current.0.is_some_and(|(owner, old, _)| {
        ready
            .as_ref()
            .is_some_and(|(row, size)| row.0 == owner && *size == old)
    }) {
        return;
    }
    if let Some((_, _, view)) = current.0.take() {
        commands.entity(view).try_despawn();
    }
    let Some(((owner, camera, camera3d, projection, exposure, layers), size)) = ready else {
        return;
    };
    let target = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba16Float,
        None,
    ));
    let mut camera3d = camera3d.clone();
    let depth = TextureUsages::from(camera3d.depth_texture_usages);
    camera3d.depth_texture_usages = (depth | TextureUsages::TEXTURE_BINDING).into();
    let view = commands
        .spawn((
            camera3d,
            Camera {
                order: camera.order - 1,
                ..default()
            },
            RenderTarget::Image(target.into()),
            CameraRenderGraph::new(OpaqueCompanionGraph),
            ChildOf(owner),
            Transform::IDENTITY,
            projection.clone(),
            *exposure,
            layers.cloned().unwrap_or_default(),
            Hdr,
            Msaa::Sample4,
            MipBias(-1.0),
            NoIndirectDrawing,
            Enrollment { owner },
        ))
        .id();
    current.0 = Some((owner, size, view));
}

type OwnedProjection<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Projection,
        &'static mut Exposure,
        &'static mut RenderLayers,
    ),
    (With<Enrollment>, Without<ViewerCamera>),
>;

fn sync_projection(
    main: Query<(&Projection, &Exposure, Option<&RenderLayers>), With<ViewerCamera>>,
    mut owned: OwnedProjection,
) {
    let Ok((projection, exposure, layers)) = main.single() else {
        return;
    };
    for (mut scratch_projection, mut scratch_exposure, mut scratch_layers) in &mut owned {
        scratch_projection.clone_from(projection);
        *scratch_exposure = *exposure;
        *scratch_layers = layers.cloned().unwrap_or_default();
    }
}

type MainOptics<'w, 's> = Query<
    'w,
    's,
    (
        Option<Ref<'static, EnvironmentMapLight>>,
        Option<Ref<'static, ColorGrading>>,
        Option<Ref<'static, DistanceFog>>,
    ),
    (With<ViewerCamera>, With<Dlss>),
>;

type OwnedOptics<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Has<EnvironmentMapLight>,
        Has<ColorGrading>,
        Has<DistanceFog>,
    ),
    With<Enrollment>,
>;

fn sync_optics(mut commands: Commands, main: MainOptics, owned: OwnedOptics) {
    let Ok((environment, grade, fog)) = main.single() else {
        return;
    };
    // Opaque shading applies view fog before HDR composition. Sample from
    // the same camera state even when a retained scratch view is reused.
    for (entity, has_environment, has_grade, has_fog) in &owned {
        let mut entity = commands.entity(entity);
        sync_optional(&mut entity, environment.as_ref(), has_environment);
        sync_optional(&mut entity, grade.as_ref(), has_grade);
        sync_optional(&mut entity, fog.as_ref(), has_fog);
    }
}

fn sync_optional<T: Component + Clone>(
    target: &mut EntityCommands<'_>,
    source: Option<&Ref<T>>,
    present: bool,
) {
    match (source, present) {
        (Some(value), _) if !present || value.is_changed() => {
            target.insert((**value).clone());
        }
        (None, true) => {
            target.remove::<T>();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    fn camera() -> (GlobalTransform, Frustum, Mat4) {
        let transform = GlobalTransform::from(Transform::from_xyz(0.0, 1.0, 0.0));
        let projection = PerspectiveProjection {
            fov: 1.0,
            aspect_ratio: 16.0 / 9.0,
            near: 0.1,
            far: 2000.0,
            ..default()
        };
        let clip_from_world = projection.get_clip_from_view() * transform.to_matrix().inverse();
        let full = Frustum(ViewFrustum::from_clip_from_world_custom_far(
            &clip_from_world,
            &transform.translation(),
            &transform.back().as_vec3(),
            projection.far,
        ));
        (transform, full, clip_from_world)
    }

    fn sees(frustum: &Frustum, clip_from_world: &Mat4, ndc: Vec2, depth: f32) -> bool {
        // The world point at `ndc` on the plane `depth` metres in front.
        let world_from_clip = clip_from_world.inverse();
        let near = world_from_clip.project_point3(ndc.extend(1.0));
        let eye = Vec3::new(0.0, 1.0, 0.0);
        let point = eye + (near - eye).normalize() * depth;
        let sphere = bevy::camera::primitives::Sphere {
            center: point.into(),
            radius: 0.01,
        };
        frustum.intersects_sphere(&sphere, true)
    }

    #[test]
    fn narrowed_frustum_keeps_only_the_rectangle() {
        let (_, full, clip_from_world) = camera();
        let rect = narrow(&full, &clip_from_world, Vec2::new(0.2, -0.5), Vec2::new(0.6, 0.1));
        for depth in [1.0, 50.0, 1500.0] {
            assert!(sees(&rect, &clip_from_world, Vec2::new(0.4, -0.2), depth));
            assert!(!sees(&rect, &clip_from_world, Vec2::new(0.0, -0.2), depth));
            assert!(!sees(&rect, &clip_from_world, Vec2::new(0.8, -0.2), depth));
            assert!(!sees(&rect, &clip_from_world, Vec2::new(0.4, 0.3), depth));
            assert!(!sees(&rect, &clip_from_world, Vec2::new(0.4, -0.7), depth));
            assert!(sees(&full, &clip_from_world, Vec2::new(0.0, -0.2), depth));
        }
        // The far plane stays the camera's own.
        assert!(!sees(&rect, &clip_from_world, Vec2::new(0.4, -0.2), 2500.0));
    }

    #[test]
    fn empty_frustum_holds_nothing() {
        let (transform, _, clip_from_world) = camera();
        let none = empty(&transform);
        for depth in [0.5, 10.0, 1500.0] {
            assert!(!sees(&none, &clip_from_world, Vec2::ZERO, depth));
        }
        let big = bevy::camera::primitives::Sphere {
            center: Vec3A::new(0.0, 1.0, -100.0),
            radius: 400.0,
        };
        assert!(!none.intersects_sphere(&big, true));
    }

    #[test]
    fn companion_order_is_a_subsequence() {
        use super::super::in_order;
        assert!(in_order([2, 5], [1, 2, 3, 5]));
        assert!(in_order::<i32>([], [1, 2]));
        assert!(!in_order([5, 2], [1, 2, 3, 5]));
        assert!(!in_order([4], [1, 2, 3, 5]));
    }
}
