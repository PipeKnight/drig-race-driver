//! Unjittered coverage view with the main camera's physical viewport and optics.
use bevy::{
    camera::{CameraUpdateSystems, Exposure, Hdr, RenderTarget, visibility::RenderLayers},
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
