//! Close gaps between the authored cockpit and the outer panels at wide head angles.
//! Only the inward face of an opaque panel participates. The source remains
//! responsible for visibility, damage, deformation, LOD and shadow casting.
mod returns;

use super::{ownership, surface};
use crate::timeline_lighting::shared_uniform::{Shared, SharedSlot};
use bevy::{
    asset::uuid_handle,
    camera::visibility::{RenderLayers, VisibilitySystems},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

const SHADER: Handle<Shader> = uuid_handle!("a287a357-0690-4bd0-9059-f9a4611b10e8");

#[derive(Asset, AsBindGroup, TypePath, Clone)]
#[bind_group_data(Key)]
pub(crate) struct Lining {
    #[texture(62, visibility(fragment))]
    ownership: Handle<Image>,
    #[uniform(101)]
    light: surface::Light,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    cabin: Handle<Image>,
    key: Key,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    sample_shading: bool,
    cabin_uv: bool,
}

impl From<&Lining> for Key {
    fn from(material: &Lining) -> Self {
        material.key
    }
}

impl SharedSlot for Lining {
    const SLOT: u32 = 101;
}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Shared<Lining>>;

impl MaterialExtension for Lining {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        ownership::specialize_coverage(descriptor, key.mesh_key, key.bind_group_data.sample_shading);
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("GRID_COCKPIT_LINING".into());
            if fragment.shader == SHADER {
                descriptor.label = Some("grid inward body lining".into());
                if key.bind_group_data.cabin_uv && layout.0.contains(Mesh::ATTRIBUTE_UV_0) {
                    fragment.shader_defs.push("GRID_LINING_CABIN_UV".into());
                }
            }
        }
        Ok(())
    }
}

pub(crate) struct Panels {
    body: Handle<Material>,
    trim: Handle<Material>,
}

impl Panels {
    pub(crate) fn new(
        materials: &mut Assets<Material>,
        scene: &surface::Scene,
        cabin: &Handle<Image>,
        sample_shading: bool,
    ) -> Self {
        let mut add = |cabin_uv| materials.add(Material {
            base: StandardMaterial {
                cull_mode: Some(Face::Front),
                double_sided: true,
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                ..default()
            },
            extension: Shared::new(Lining {
                ownership: ownership::MASK,
                light: scene.current,
                cabin: cabin.clone(),
                key: Key { sample_shading, cabin_uv },
            }, surface::LIGHT),
        });
        Self { body: add(false), trim: add(true) }
    }

    // The main atlas covers both painted sheet metal and unpainted structure.
    // Only the Cabin sections have UVs into the actual trim atlas.
    fn backing(&self, material: &str) -> Option<&Handle<Material>> {
        match material.strip_prefix("car0/")?.trim() {
            "Car Body Paint" | "Matt" | "Bare Metal" | "Shiny Metal" => Some(&self.body),
            "Cabin" => Some(&self.trim),
            _ => None,
        }
    }

    pub(crate) fn attach(
        &self,
        parent: &mut EntityCommands<'_>,
        mesh: &Handle<Mesh>,
        role: &str,
        meshes: &mut Assets<Mesh>,
        dent_bind: Option<Mat4>,
    ) {
        let Some(material) = self.backing(role) else { return };
        parent.with_child(inward(mesh, material));
        if material != &self.body {
            return;
        }
        let Some(strip) = meshes.get(mesh).and_then(returns::build) else { return };
        let Some(bounds) = bevy::camera::primitives::MeshAabb::compute_aabb(&strip) else { return };
        let deformation = dent_bind.map(|raw_bind| crate::DeformingPart {
            source: strip.clone(),
            raw_bind,
            dents: default(),
        });
        let handle = meshes.add(strip);
        let id = parent.id();
        let mut commands = parent.commands();
        let mut child = commands.spawn((ChildOf(id), bounds, inward(&handle, material)));
        if let Some(part) = deformation {
            child.insert(part);
        }
    }
}

#[derive(Component)]
struct Inward;

fn inward(mesh: &Handle<Mesh>, material: &Handle<Material>) -> impl Bundle {
    (
        Inward,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Visibility::Hidden,
        RenderLayers::layer(super::LAYER),
        bevy::light::NotShadowCaster,
    )
}

fn select(
    cameras: Option<Res<crate::camera::Cameras>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut parts: Query<&mut Visibility, With<Inward>>,
) {
    let view = crate::camera::own_car(cameras.as_deref(), replay.as_deref(), true);
    let target = if view == crate::camera::OwnCar::Interior { Visibility::Inherited } else { Visibility::Hidden };
    for mut visibility in &mut parts {
        visibility.set_if_neq(target);
    }
}

pub(super) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("lining.wgsl"), "grid_body_lining.wgsl"),
    )?;
    app.add_plugins(MaterialPlugin::<Material>::default())
        .add_systems(PostUpdate, select.before(VisibilitySystems::VisibilityPropagate));
    Ok(())
}

#[cfg(test)]
fn test_panels() -> Panels {
    Panels {
        body: uuid_handle!("8dad1101-604d-4c7a-ad31-b2f19feebee6"),
        trim: uuid_handle!("170d797a-460f-4e49-8720-cbbfd17f6465"),
    }
}

#[cfg(test)]
#[test]
fn lining_follows_the_visible_panel_only_in_the_cockpit() {
    use crate::camera::{Cameras, Head, Look, Rig, Sample, Spring, Views};
    use bevy::{asset::AssetPlugin, camera::visibility::VisibilityPlugin, mesh::skinning::SkinnedMeshInverseBindposes};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, VisibilityPlugin))
        .init_asset::<Mesh>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .add_systems(PostUpdate, select.before(VisibilitySystems::VisibilityPropagate));
    let mut views = Views::fallback();
    let mut head = views.0[0].clone();
    let spring = Spring { scale: Vec2::ONE, damping: 1., inertia: 1., centering: 1., max_offset: 0.1 };
    head.ident = "head-cam".into();
    head.reverse = None;
    head.rig = Rig::Head(Head {
        fov: 48., near: 0.075, position: Vec3::ZERO, tilt: 0., body_length: 0.6,
        body: spring, head: spring, max_look: 40.,
    });
    views.0.push(head);
    let panel = app.world_mut().spawn((Visibility::Inherited, Transform::IDENTITY)).id();
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::default());
    let panels = test_panels();
    for role in ["car0/Bare Metal", "car0/Cabin", "car0/Window Glass", "car0/Wheel", "car1/Matt", "car0/interior/metal"] {
        app.world_mut().resource_scope(|world, mut assets: Mut<Assets<Mesh>>| {
            panels.attach(&mut world.commands().entity(panel), &mesh, role, &mut assets, None);
        });
    }
    app.world_mut().flush();
    let children = app.world().get::<Children>(panel).unwrap();
    assert_eq!(children.len(), 2);
    let children = [children[0], children[1]];
    for (name, hidden, expected) in [
        ("chase_close", false, false),
        ("head-cam", false, true),
        ("head-cam", true, false),
        ("head-cam", false, true),
        ("chase_close", false, false),
    ] {
        let mut camera = Cameras::new(views.clone(), name, None);
        camera.frame(&Sample::moving(Mat4::IDENTITY, Vec3::ZERO, 1, 0), false, Look::default(), |v| v);
        app.insert_resource(camera);
        let shift = if hidden { Vec3::X } else { Vec3::Y };
        app.world_mut().entity_mut(panel).insert((
            if hidden { Visibility::Hidden } else { Visibility::Inherited },
            Transform::from_translation(shift),
        ));
        app.update();
        for (child, material) in children.into_iter().zip([&panels.body, &panels.trim]) {
            let inner = app.world().entity(child);
            assert_eq!(inner.get::<InheritedVisibility>().unwrap().get(), expected);
            assert_eq!(inner.get::<GlobalTransform>().unwrap().translation(), shift);
            assert_eq!(inner.get::<Mesh3d>().unwrap().id(), mesh.id());
            assert_eq!(inner.get::<MeshMaterial3d<Material>>().unwrap().0.id(), material.id());
            assert_eq!(inner.get::<RenderLayers>(), Some(&RenderLayers::layer(super::LAYER)));
            assert!(inner.contains::<bevy::light::NotShadowCaster>());
            assert!(!inner.contains::<ownership::ExteriorCaster>());
        }
    }
}
