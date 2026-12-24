//! Animated, unlit transparent cards from the source object_laser families.
use bevy::{
    asset::uuid_handle,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, RenderPipelineDescriptor,
        SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use grid_formats::{material, pssg};
use std::collections::BTreeMap;

const VERTEX: Handle<Shader> = uuid_handle!("e38bfe84-d805-4a04-be57-c194a7193eec");
const FRAGMENT: Handle<Shader> = uuid_handle!("5b0c7a64-2f0e-4d53-9a57-0c1be2d8f3a1");
const STOCK_VERTEX: &str = include_str!("../../../../third_party/bevy_pbr/src/render/mesh.wgsl");
const UV0: &str = "    out.uv = vertex.uv;";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Controls {
    scroll: Vec4,
    synchronise: f32,
}

impl Controls {
    fn read(values: &BTreeMap<&[u8], Vec<f32>>) -> Option<Self> {
        let value = |name: &[u8], default: f32| match values.get(name).map(Vec::as_slice) {
            Some([v]) if v.is_finite() => Some(*v),
            None => Some(default),
            _ => None,
        };
        let frames = value(b"numberOfFrames", 1.)?;
        let pause = value(b"pauseBetweenFrames", 0.)?;
        let bounce = value(b"bounce_scroll", 0.)? > 0.5;
        if frames < 1. || frames.fract() != 0. || pause < 0. || !(frames * pause).is_finite() {
            return None;
        }
        Some(Self {
            scroll: Vec4::new(
                value(b"speedU", 0.)?,
                value(b"speedV", 0.)?,
                if bounce { -frames } else { frames },
                pause,
            ),
            synchronise: value(b"synchronise", 0.)?,
        })
    }

    pub(crate) fn material(self, texture: Handle<Image>) -> LaserMaterial {
        ExtendedMaterial {
            base: StandardMaterial {
                base_color_texture: Some(texture),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                fog_enabled: false,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: Laser {
                scroll: self.scroll,
                synchronise: self.synchronise,
            },
        }
    }
}

pub(crate) fn read(tree: &pssg::Tree<'_>) -> grid_formats::Result<BTreeMap<String, Controls>> {
    Ok(material::read_constants(tree)?
        .into_iter()
        .filter_map(|row| {
            if !matches!(
                row.group.strip_suffix(b".fx").unwrap_or(row.group),
                b"object_laser" | b"object_laser_instanced"
            ) {
                return None;
            }
            Some((
                format!("objects/{}", String::from_utf8_lossy(row.shader)),
                Controls::read(&row.values)?,
            ))
        })
        .collect())
}

pub(crate) type LaserMaterial = ExtendedMaterial<StandardMaterial, Laser>;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(crate) struct Laser {
    #[uniform(100)]
    scroll: Vec4,
    #[uniform(100)]
    synchronise: f32,
}

impl MaterialExtension for Laser {
    fn vertex_shader() -> ShaderRef {
        VERTEX.into()
    }

    fn fragment_shader() -> ShaderRef {
        FRAGMENT.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        pipeline: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The source uses ordinary source-alpha colour blending on display
        // values, which laser_blend.wgsl multiplies in, and sets both separate
        // alpha factors to zero.
        if let Some(fragment) = &mut pipeline.fragment {
            for blend in fragment
                .targets
                .iter_mut()
                .flatten()
                .filter_map(|target| target.blend.as_mut())
            {
                blend.color = BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                };
                blend.alpha = BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::Zero,
                    operation: BlendOperation::Add,
                };
            }
        }
        Ok(())
    }
}

fn vertex_source(seconds: Option<f32>) -> Result<String, &'static str> {
    if STOCK_VERTEX.matches(UV0).count() != 1 {
        return Err("scenery laser: Bevy forward UV0 interface changed");
    }
    let time = seconds.map_or_else(|| "laser_view::globals.time".to_owned(), |t| format!("{t:?}"));
    Ok(STOCK_VERTEX.replacen(
        UV0,
        &format!("    out.uv = vertex.uv + laser_uv_offset(mesh_world_from_local[3].xz, {time});"),
        1,
    ))
}

pub(crate) fn install(app: &mut App, seconds: Option<f32>) -> Result<(), Box<dyn std::error::Error>> {
    let vertex = vertex_source(seconds)?;
    let source = format!(
        "#import bevy_pbr::mesh_view_bindings as laser_view\n{}\n{vertex}",
        include_str!("laser.wgsl")
    );
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        VERTEX.id(),
        Shader::from_wgsl(source, "grid_scenery_laser_vertex.wgsl"),
    )?;
    crate::display_blend::install(app)?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        FRAGMENT.id(),
        Shader::from_wgsl(include_str!("laser_blend.wgsl"), "grid_scenery_laser_blend.wgsl"),
    )?;
    // Both source colour passes are transparent; there is no separate CSM
    // or depth/motion writer for this mesh.
    app.add_plugins(MaterialPlugin::<LaserMaterial>::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_card_keeps_the_placed_phase_and_live_clock_elsewhere() {
        let live = vertex_source(None).unwrap();
        let matched = vertex_source(Some(214.4888)).unwrap();
        let call = "laser_uv_offset(mesh_world_from_local[3].xz, 214.4888)";
        assert_eq!(matched.matches(call).count(), 1);
        assert_eq!(
            matched.replace(call, "laser_uv_offset(mesh_world_from_local[3].xz, laser_view::globals.time)"),
            live
        );
    }
}
