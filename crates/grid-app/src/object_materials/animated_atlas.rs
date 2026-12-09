//! Vertex-stage UV1 animation for the source object_animated_emissive family.
use bevy::{
    asset::uuid_handle,
    mesh::UvChannel,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::BTreeMap;

const VERTEX: Handle<Shader> = uuid_handle!("cd9bcb7b-5496-4b79-9d95-44e1ae858c91");
const DEFERRED: Handle<Shader> = uuid_handle!("43729ae9-506b-42ca-8bda-7910a66f29eb");
const FORWARD_SOURCE: &str = include_str!("../../../../third_party/bevy_pbr/src/render/mesh.wgsl");
const DEFERRED_SOURCE: &str = include_str!("../../../../third_party/bevy_pbr/src/prepass/prepass.wgsl");
const FORWARD_CLOCK: &str = r"
#import bevy_pbr::mesh_view_bindings::globals
";
// Bevy's prepass layout binds the same GlobalsBuffer at slot 1, not slot 11.
const DEFERRED_CLOCK: &str = r"
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> globals: Globals;
";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Atlas(Vec4);

impl Atlas {
    pub(super) fn read(values: &BTreeMap<&[u8], Vec<f32>>) -> Option<Self> {
        let value = |name: &[u8], default: f32| match values.get(name).map(Vec::as_slice) {
            Some([value]) if value.is_finite() => Some(*value),
            None => Some(default),
            _ => None,
        };
        let frames = value(b"numberOfFrames", 1.)?;
        let rate = value(b"frameRate", 0.)?;
        let pause = value(b"pauseBetweenFrames", 0.)?;
        let synchronise = value(b"synchronise", 0.)?;
        if frames < 1. || frames.fract() != 0. || rate < 0. || pause < 0.
            || (frames > 1. && (rate == 0. || !(frames / rate + pause).is_finite()))
        {
            return None;
        }
        Some(Self(Vec4::new(frames, rate, pause, synchronise)))
    }

    pub(crate) fn material(self, mut base: StandardMaterial) -> AnimatedMaterial {
        base.emissive_channel = UvChannel::Uv1;
        ExtendedMaterial { base, extension: Animation { controls: self.0 } }
    }
}

pub(crate) type AnimatedMaterial = ExtendedMaterial<StandardMaterial, Animation>;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(crate) struct Animation {
    #[uniform(100)]
    controls: Vec4,
}

impl MaterialExtension for Animation {
    fn vertex_shader() -> ShaderRef {
        VERTEX.into()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        DEFERRED.into()
    }
}

fn with_atlas_uv(source: &str, clock: &str) -> String {
    const STOCK: &str = "    out.uv_b = vertex.uv_b;";
    assert_eq!(source.matches(STOCK).count(), 1, "Bevy UV1 vertex output changed");
    const ANIMATED: &str = r"
    var sign_phase = 0.0;
#ifdef VERTEX_NORMALS
    sign_phase = vertex.normal.x;
#endif
    out.uv_b = animated_atlas_uv(vertex.uv_b, sign_phase, globals.time, atlas_controls);";
    let vertex = source.replacen(STOCK, ANIMATED, 1);
    let animation = include_str!("animated_atlas.wgsl");
    format!(
        "{clock}\n\
         @group(#{{MATERIAL_BIND_GROUP}}) @binding(100) var<uniform> atlas_controls: vec4<f32>;\n\
         {animation}\n{vertex}"
    )
}

pub(crate) fn install(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (handle, name, source, clock) in [
        (VERTEX, "grid_emissive_atlas_forward.wgsl", FORWARD_SOURCE, FORWARD_CLOCK),
        (DEFERRED, "grid_emissive_atlas_deferred.wgsl", DEFERRED_SOURCE, DEFERRED_CLOCK),
    ] {
        shaders.insert(handle.id(), Shader::from_wgsl(with_atlas_uv(source, clock), name))?;
    }
    app.add_plugins(MaterialPlugin::<AnimatedMaterial>::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_keeps_stock_base_uv_and_animates_only_the_colour_passes() {
        let atlas = Atlas::read(&BTreeMap::from([
            (b"numberOfFrames".as_slice(), vec![4.]),
            (b"frameRate".as_slice(), vec![1.]),
            (b"pauseBetweenFrames".as_slice(), vec![1.]),
        ])).unwrap();
        assert_eq!(atlas.0, Vec4::new(4., 1., 1., 0.));
        assert_eq!(Atlas::read(&BTreeMap::new()).unwrap().0, Vec4::X);
        assert!(Atlas::read(&BTreeMap::from([(b"numberOfFrames".as_slice(), vec![4.])])).is_none());
        let material = atlas.material(StandardMaterial::default());
        assert_eq!(material.base.base_color_channel, UvChannel::Uv0);
        assert_eq!(material.base.emissive_channel, UvChannel::Uv1);
        for (source, clock) in [(FORWARD_SOURCE, FORWARD_CLOCK), (DEFERRED_SOURCE, DEFERRED_CLOCK)] {
            let patched = with_atlas_uv(source, clock);
            assert!(patched.contains("out.uv = vertex.uv;"));
            assert!(patched.contains("out.uv_b = animated_atlas_uv(vertex.uv_b, sign_phase, globals.time, atlas_controls);"));
        }
        assert!(matches!(Animation::prepass_vertex_shader(), ShaderRef::Default));
    }
}
