//! Vertex-stage UV1 animation for the source object_animated_emissive family.
use bevy::{
    asset::uuid_handle,
    mesh::{MeshVertexBufferLayoutRef, UvChannel},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use std::collections::BTreeMap;
use crate::{mapped_ornament, track_surface::TrackFilter};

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
pub(crate) struct Atlas(Vec4, [Option<TrackFilter>; 3]);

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
        Some(Self(Vec4::new(frames, rate, pause, synchronise), [None; 3]))
    }

    /// One package at a time; a similarly named map in a different
    /// object or sponsor bank cannot change an already resolved sampler.
    pub(crate) fn resolve(&mut self, package: &str, keys: [Option<&str>; 3],
                          filters: &BTreeMap<&[u8], TrackFilter>) {
        for (slot, key) in self.1.iter_mut().zip(keys) {
            if let Some((owner, id)) = key.and_then(|k| k.split_once('#'))
                && owner == package
            {
                *slot = filters.get(id.as_bytes()).copied();
            }
        }
    }

    pub(crate) fn apply_filters(
        self, base: &mut StandardMaterial, images: &mut Assets<Image>,
    ) {
        let slots = [&mut base.base_color_texture, &mut base.emissive_texture];
        for (slot, filter) in slots.into_iter().zip(self.1) {
            let (Some(handle), Some(filter)) = (slot, filter) else { continue };
            if let Some(mut image) = images.get(handle.id()).cloned() {
                image.sampler = filter.sampler();
                *handle = images.add(image);
            }
        }
    }

    pub(crate) fn material(self, mut base: StandardMaterial) -> AnimatedMaterial {
        base.emissive_channel = UvChannel::Uv1;
        ExtendedMaterial { base, extension: Animation { controls: self.0 } }
    }

    /// Resolve all three views before publishing any handle. Missing or
    /// incompatible inputs keep the ordinary animated material intact.
    #[expect(clippy::too_many_arguments)] // The view cache and source handles live only during setup.
    pub(crate) fn lit(
        self, base: &StandardMaterial, images: &mut Assets<Image>, views: &mut mapped_ornament::Views,
        specular: &Handle<Image>,
        emitter: &super::Emissive, prefix: Option<&std::sync::Arc<[u8]>>, light: &mapped_ornament::Terms,
    ) -> Option<LitMaterial> {
        let [Some(d), Some(e), Some(s)] = self.1 else { return None };
        let [diffuse, emission, mask] = views.bind(images, [
            (base.base_color_texture.as_ref()?, d, None),
            (base.emissive_texture.as_ref()?, e, prefix),
            (specular, s, None),
        ])?;
        let mut base = base.clone();
        base.base_color_texture = Some(diffuse);
        base.emissive_texture = Some(emission);
        base.emissive_channel = UvChannel::Uv1;
        // This fragment adds emission in the same units as direct and
        // ambient light. Only the PBR fallback needs a radiance conversion.
        base.emissive = super::emissive_colour(emitter, 1., 1.);
        Some(ExtendedMaterial {
            base,
            extension: FixedLight {
                controls: self.0,
                light: light.clone(),
                specular: mask,
            },
        })
    }
}

pub(crate) type AnimatedMaterial = ExtendedMaterial<StandardMaterial, Animation>;
pub(crate) type LitMaterial = ExtendedMaterial<StandardMaterial, FixedLight>;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(crate) struct FixedLight {
    #[uniform(100, visibility(vertex))]
    controls: Vec4,
    #[uniform(101, visibility(fragment))]
    light: mapped_ornament::Terms,
    #[texture(105, visibility(fragment))]
    #[sampler(106, visibility(fragment))]
    specular: Handle<Image>,
}

impl MaterialExtension for FixedLight {
    fn vertex_shader() -> ShaderRef { VERTEX.into() }
    fn fragment_shader() -> ShaderRef { mapped_ornament::SHADER.into() }

    fn specialize(
        _: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = descriptor.fragment.as_mut()
            && fragment.shader == mapped_ornament::SHADER
        {
            crate::track_grade::clear_main_colour_alpha(key.mesh_key, fragment);
            fragment.shader_defs.push("GRID_ANIMATED_ATLAS".into());
            fragment.shader_defs.push("GRID_SOURCE_ORNAMENT_LIGHT".into());
        }
        Ok(())
    }
}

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

fn capture_time(value: &str) -> Result<f32, &'static str> {
    value.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.)
        .ok_or("GRID_REFERENCE_ATLAS_SECONDS requires nonnegative finite seconds")
}

fn vertex_source(source: &str, clock: &str, seconds: Option<f32>) -> String {
    let shader = with_atlas_uv(source, clock);
    // Only substitute the UV timer. Simulation and exposure history keep advancing.
    if let Some(t) = seconds {
        shader.replacen("sign_phase, globals.time,", &format!("sign_phase, {t:?},"), 1)
    } else {
        shader
    }
}

/// The same matched frame drives the UV1 atlas and the scrolling UV0 cards.
pub(crate) fn reference_seconds(matched_reference: bool) -> Result<Option<f32>, &'static str> {
    if !matched_reference {
        return Ok(None);
    }
    crate::dev::var("GRID_REFERENCE_ATLAS_SECONDS").ok()
        .map(|s| capture_time(&s)).transpose()
}

pub(crate) fn install(app: &mut App, seconds: Option<f32>) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(t) = seconds {
        println!("reference_atlas seconds={t} scope=matched-offscreen");
    }
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (handle, name, source, clock) in [
        (VERTEX, "grid_emissive_atlas_forward.wgsl", FORWARD_SOURCE, FORWARD_CLOCK),
        (DEFERRED, "grid_emissive_atlas_deferred.wgsl", DEFERRED_SOURCE, DEFERRED_CLOCK),
    ] {
        shaders.insert(handle.id(), Shader::from_wgsl(vertex_source(source, clock, seconds), name))?;
    }
    app.add_plugins(MaterialPlugin::<AnimatedMaterial>::default());
    if app.world().get_resource::<mapped_ornament::Bindings>().is_some_and(|b| b.fixed_atlas.is_some()) {
        app.add_plugins(MaterialPlugin::<LitMaterial>::default());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_sign_clock_changes_only_the_atlas_time_argument() {
        for invalid in ["NaN", "inf", "-1", ""] {
            assert!(capture_time(invalid).is_err());
        }
        for (src, clock) in [(FORWARD_SOURCE, FORWARD_CLOCK), (DEFERRED_SOURCE, DEFERRED_CLOCK)] {
            let ordinary = vertex_source(src, clock, None);
            for value in ["0", "7.125"] {
                let t = capture_time(value).unwrap();
                let fixed = vertex_source(src, clock, Some(t));
                assert_ne!(ordinary, fixed);
                assert_eq!(fixed.replace(&format!("sign_phase, {t:?},"), "sign_phase, globals.time,"), ordinary);
            }
        }
    }

    #[test]
    fn atlas_filtering_is_scoped_to_its_owner_and_colour_material() {
        use bevy::image::{ImageAddressMode, ImageSampler};
        use grid_formats::texture::Wrap;
        let mut atlas = Atlas::read(&BTreeMap::new()).unwrap();
        let keys = [Some("a#map"), Some("b#map"), None];
        let policy = |anisotropy| BTreeMap::from([(b"map".as_slice(),
            TrackFilter { anisotropy, wrap: [Wrap::Clamp, Wrap::Repeat] })]);
        atlas.resolve("b", keys, &policy(2));
        atlas.resolve("a", keys, &policy(4));
        atlas.resolve("other", keys, &policy(16));
        let mut images = Assets::<Image>::default();
        let original = images.add(Image::default());
        let mut base = StandardMaterial {
            base_color_texture: Some(original.clone()),
            emissive_texture: Some(original.clone()),
            ..default()
        };
        atlas.apply_filters(&mut base, &mut images);
        for (handle, expected) in [(base.base_color_texture, 4), (base.emissive_texture, 2)] {
            let image = images.get(handle.unwrap().id()).unwrap();
            let source = images.get(original.id()).unwrap();
            assert_eq!(source.texture_descriptor.format, image.texture_descriptor.format);
            assert!(matches!(source.sampler, ImageSampler::Default));
            let ImageSampler::Descriptor(s) = &image.sampler else { panic!("missing sampler") };
            assert_eq!(s.anisotropy_clamp, expected);
            assert_eq!(s.address_mode_u, ImageAddressMode::ClampToEdge);
            assert_eq!(s.address_mode_v, ImageAddressMode::Repeat);
        }
    }

    #[test]
    fn fixed_atlas_uses_encoded_views_and_falls_back_atomically() {
        use bevy::render::render_resource::TextureFormat;
        use grid_formats::texture::Wrap;
        let policy = TrackFilter { anisotropy: 2, wrap: [Wrap::Repeat; 2] };
        let mut atlas = Atlas(Vec4::X, [Some(policy); 3]);
        let emitter = super::super::Emissive {
            texture: "a#e".into(), colour: [0.5, 0.125, 1.], atlas: Some(atlas), atlas_dds: None,
            atlas_specular: Some("a#s".into()), night: false,
        };
        let mut images = Assets::<Image>::default();
        let mut original = Image::default();
        original.texture_descriptor.format = TextureFormat::Rgba8UnormSrgb;
        original.data = Some(vec![64, 128, 192, 255]);
        let shared = images.add(original);
        let base = StandardMaterial {
            base_color_texture: Some(shared.clone()),
            emissive_texture: Some(shared.clone()),
            emissive: LinearRgba::rgb(400., 100., 800.),
            ..default()
        };
        let light = mapped_ornament::Terms::default();
        let mut views = mapped_ornament::Views::default();
        let missing = Handle::default();
        assert!(atlas.lit(&base, &mut images, &mut views, &missing, &emitter, None, &light).is_none());
        assert_eq!(images.len(), 1);
        let lit = atlas.lit(&base, &mut images, &mut views, &shared, &emitter, None, &light).unwrap();
        assert_eq!(lit.base.emissive, LinearRgba::rgb(0.5, 0.125, 1.));
        assert_eq!(lit.base.emissive_channel, UvChannel::Uv1);
        for handle in [lit.base.base_color_texture.unwrap(), lit.base.emissive_texture.unwrap(), lit.extension.specular] {
            let image = images.get(handle.id()).unwrap();
            assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
            assert_eq!(image.data, images.get(shared.id()).unwrap().data);
        }
        assert_eq!(images.get(shared.id()).unwrap().texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
        atlas.1[2] = None;
        assert!(atlas.lit(&base, &mut images, &mut views, &shared, &emitter, None, &light).is_none());
        assert_eq!(images.len(), 2);
    }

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
