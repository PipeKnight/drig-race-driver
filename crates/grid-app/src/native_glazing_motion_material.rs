//! Register authored window geometry for the private native motion pass.
#[path = "native_glazing_motion.rs"]
mod replay;

use super::Pane;
use bevy::{
    anti_alias::dlss::DlssSuperResolutionSupported,
    asset::{AssetEventSystems, AssetId, uuid_handle},
    camera::{
        primitives::Aabb,
        visibility::{RenderLayers, VisibilitySystems},
    },
    light::NotShadowCaster,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::HashMap;

const DEPTH_SHADER: Handle<Shader> = uuid_handle!("be1ff3c9-91fd-4a2d-b987-f4bf6c4efd02");
const MAIN_SHADER: Handle<Shader> = uuid_handle!("4cdf43ad-bf8e-4d58-a555-756455c55640");
type ProbeMaterial = ExtendedMaterial<StandardMaterial, GlassDepthLayer>;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct GlassDepthLayer {
    #[uniform(100)]
    flags: u32,
}

impl MaterialExtension for GlassDepthLayer {
    fn fragment_shader() -> ShaderRef {
        MAIN_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        DEPTH_SHADER.into()
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
struct DepthProbe(Entity);

#[derive(Component)]
struct ProbeChild(Entity);

#[derive(Resource)]
struct State {
    flags: u32,
    variants: HashMap<AssetId<StandardMaterial>, Handle<ProbeMaterial>>,
}

pub(super) fn install(
    app: &mut App,
    zero_bias: bool,
) -> Result<(), bevy::asset::InvalidGenerationError> {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    shaders.insert(
        DEPTH_SHADER.id(),
        Shader::from_wgsl(
            include_str!("native_glazing_motion_prepass.wgsl"),
            "grid_native_glazing_opaque_probe.wgsl",
        ),
    )?;
    shaders.insert(MAIN_SHADER.id(), Shader::from_wgsl(
        "@fragment fn fragment() -> @location(0) vec4<f32> { if true { discard; } return vec4<f32>(0.0); }",
        "grid_native_glazing_opaque_probe_discard.wgsl",
    ))?;
    app.add_plugins(MaterialPlugin::<ProbeMaterial>::default())
        .insert_resource(State {
            flags: u32::from(zero_bias),
            variants: HashMap::new(),
        })
        .add_systems(
            PostUpdate,
            sync.after(AssetEventSystems)
                .before(VisibilitySystems::CheckVisibility),
        );
    replay::install(app)?;
    Ok(())
}

type SourceInputs = (
    Entity,
    &'static Mesh3d,
    &'static MeshMaterial3d<StandardMaterial>,
    &'static Aabb,
    Option<&'static RenderLayers>,
    Option<&'static DepthProbe>,
);

type ProbeInputs = (
    Entity,
    &'static ProbeChild,
    &'static Mesh3d,
    &'static MeshMaterial3d<ProbeMaterial>,
    &'static Aabb,
    &'static RenderLayers,
);

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    supported: Option<Res<DlssSuperResolutionSupported>>,
    sources: Query<SourceInputs, (With<Pane>, Without<MeshMaterial3d<ProbeMaterial>>)>,
    probes: Query<ProbeInputs>,
    stock: Res<Assets<StandardMaterial>>,
    mut changes: MessageReader<AssetEvent<StandardMaterial>>,
    mut variants: ResMut<Assets<ProbeMaterial>>,
    mut state: ResMut<State>,
) {
    if supported.is_none() {
        return;
    }
    for (entity, probe, ..) in &probes {
        if !sources.contains(probe.0) {
            commands.entity(entity).try_despawn();
        }
    }
    for event in changes.read() {
        if let AssetEvent::Modified { id }
        | AssetEvent::Removed { id }
        | AssetEvent::Unused { id } = event
        {
            state.variants.remove(id);
        }
    }
    let flags = state.flags;
    for (entity, mesh, material, bounds, layers, probe) in &sources {
        let id = material.id();
        let eligible = stock.get(id).filter(|base| {
            base.alpha_mode == AlphaMode::Blend
                && base.base_color_texture.is_some()
                && base.base_color.alpha() == 1.0
                && base.specular_transmission == 0.0
        });
        let Some(base) = eligible else {
            if let Some(probe) = probe {
                commands.entity(probe.0).try_despawn();
                commands.entity(entity).remove::<DepthProbe>();
            }
            continue;
        };
        let handle = state.variants.entry(id).or_insert_with(|| {
            let mut base = base.clone();
            base.alpha_mode = AlphaMode::Mask(1.0);
            base.opaque_render_method = OpaqueRendererMethod::Forward;
            variants.add(ProbeMaterial {
                base,
                extension: GlassDepthLayer { flags },
            })
        });
        let layers = layers.cloned().unwrap_or_default();
        let draw = (
            mesh.clone(),
            MeshMaterial3d(handle.clone()),
            *bounds,
            layers.clone(),
        );
        if let Some((child, _, current_mesh, current_material, current_bounds, current_layers)) =
            probe.and_then(|probe| probes.get(probe.0).ok())
        {
            if current_mesh.id() != mesh.id()
                || current_material.id() != handle.id()
                || current_bounds.center != bounds.center
                || current_bounds.half_extents != bounds.half_extents
                || *current_layers != layers
            {
                commands.entity(child).try_insert(draw);
            }
        } else {
            let child = commands
                .spawn((
                    Name::new("native glazing motion mesh"),
                    ProbeChild(entity),
                    ChildOf(entity),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    NotShadowCaster,
                    draw,
                ))
                .id();
            commands.entity(entity).insert(DepthProbe(child));
        }
    }
}
