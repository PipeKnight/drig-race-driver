//! Authored normal banks and saved tangent frames for opaque metallic finishes.
use crate::track_surface::{NormalBasis, SOURCE_BINORMAL, SOURCE_TANGENT};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexAttributeValues},
    prelude::*,
    render::render_resource::{SpecializedMeshPipelineError, VertexFormat, VertexState},
    shader::ShaderDefVal,
};
use grid_formats::{material, pssg, texture};
use std::{collections::BTreeSet, ops::Range, path::Path};

pub(super) const BASIS_DEF: &str = "GRID_PAINT_SAVED_BASIS";
pub(super) const LOW_DEF: &str = "GRID_PAINT_LOW_BANK";
pub(crate) const HIGH_AXIS: MeshVertexAttribute =
    MeshVertexAttribute::new("PaintHighNormal", 0x504e_4849, VertexFormat::Float32x4);
pub(crate) const LOW_AXIS: MeshVertexAttribute =
    MeshVertexAttribute::new("PaintLowNormal", 0x504e_4c4f, VertexFormat::Float32x4);
pub(crate) const AXES: [MeshVertexAttribute; 2] = [HIGH_AXIS, LOW_AXIS];

pub(crate) fn body_atlas_role(name: &[u8]) -> bool {
    // General-bank _main_nm. -> TNormalMap rows at 0xd14c28.
    [
        b"Car Body Paint".as_slice(),
        b"Body paint",
        b"Matt",
        b"Shiny Metal",
        b"Bare Metal",
        b"Aerials",
    ].into_iter().any(|row| name.get(..row.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(row)))
}

pub(crate) fn materials<'a>(tree: &pssg::Tree<'a>) -> BTreeSet<&'a [u8]> {
    // A group match alone doesn't assign this atlas to Wheel.
    material::read_constants(tree)
        .unwrap_or_default()
        .into_iter()
        .filter(|shader| match (shader.group, shader.shader) {
            (b"car.fx", b"Matt" | b"Tyre Tread" | b"Shiny Metal" | b"Bare Metal" | b"Chrome") | (b"car_light_pod.fx", b"Discs" | b"Grills" | b"Lights Pod Matt" | b"Head Lights Pod" | b"Rear Lights Pod") => true,
            (b"carpaint_metallic.fx", name) => body_atlas_role(name),
            _ => false,
        })
        .map(|shader| shader.shader)
        .collect()
}

pub(crate) fn retain(
    mesh: &mut Mesh,
    source: &grid_formats::mesh::Mesh<'_>,
    vertices: Range<usize>,
    axis: MeshVertexAttribute,
) {
    if mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none() {
        return;
    }
    let (Some(uv), Some(normal)) = (
        source.texcoords.get(vertices.clone()),
        source.normals.get(vertices.clone()),
    ) else {
        return;
    };
    if uv.iter().flatten().any(|v| !v.is_finite()) {
        return;
    }
    if let Some(basis) = NormalBasis::from_draw(source, vertices, &Mat4::IDENTITY.to_cols_array()) {
        basis.insert(mesh);
        // w is validity, not a component of the original normal. The dent
        // projector clears it without changing the streamed mesh layout.
        mesh.insert_attribute(axis, crate::vertex_basis::directions(normal).iter().map(|&[x, y, z]| [x, y, z, 1.]).collect::<Vec<_>>());
    }
}

pub(crate) fn clear_dented_basis(mesh: &mut Mesh) {
    // The optics shader falls back to the current geometric normal only
    // when the entire mapped vector vanishes. Clearing the saved normal
    // alone leaves both tangent contributions on the undeformed surface.
    // Keep the attributes in place so streaming and reset use one layout.
    let saved = super::lamp_linear_trial::SAVED_NORMAL;
    if mesh.contains_attribute(saved) {
        for axis in [saved, SOURCE_TANGENT, SOURCE_BINORMAL] {
            if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(axis) {
                v.fill([0.; 3]);
            }
        }
    }
    for axis in AXES {
        if let Some(VertexAttributeValues::Float32x4(normals)) = mesh.attribute_mut(axis) {
            normals.fill([0.; 4]);
        }
    }
}

#[derive(Default, Debug)]
pub(super) struct Banks(Vec<[Option<Vec<u8>>; 2]>);

impl Banks {
    pub(super) fn prepare(root: &Path, field: &crate::Field) -> Self {
        Self(field.models.iter().map(|model| {
            ["_gen_high.pssg", "_gen_low.pssg"].map(|tier| {
                let path = model.file(tier);
                let resource = model.texture("main_nm");
                let read = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
                    let bytes = crate::read(&root.join(&path))?;
                    let tree = pssg::read_tree(&bytes)?;
                    let textures = texture::read_textures(&tree)?;
                    let mut matches = textures.iter().filter(|texture| {
                        texture.id.windows(b"_main_nm.".len()).any(|name| name == b"_main_nm.")
                    });
                    let normal = matches.next().ok_or("no _main_nm bank resource")?;
                    if matches.next().is_some() || normal.id != resource.as_bytes() {
                        return Err("unproved _main_nm bank identity".into());
                    }
                    Ok(normal.validated_dds().0)
                };
                read().map_err(|error| {
                    eprintln!("paint_normal fallback bank={path:?} resource={resource:?}: {error}");
                }).ok()
            })
        }).collect())
    }

    pub(super) fn high(&self, model: usize) -> Option<&[u8]> {
        self.0.get(model)?[0].as_deref()
    }

    pub(super) fn upload(&mut self, images: &mut Assets<Image>) -> Vec<[Option<Handle<Image>>; 2]> {
        let sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            address_mode_w: ImageAddressMode::Repeat,
            anisotropy_clamp: 1,
            // Le Mans draw 182456737 uses linear min, mag, and mip filters.
            ..ImageSamplerDescriptor::linear()
        });
        std::mem::take(&mut self.0).into_iter().map(|tiers| {
            tiers.map(|dds| {
                let image = crate::texture_upload::image_linear(
                    &dds?, sampler.clone(), RenderAssetUsages::RENDER_WORLD,
                ).ok()?;
                Some(images.add(image))
            })
        }).collect()
    }
}

pub(super) fn specialize_basis(
    vertex: &mut VertexState,
    layout: &MeshVertexBufferLayoutRef,
    banks: u8,
) -> Result<Option<bool>, SpecializedMeshPipelineError> {
    let has = |name| vertex.shader_defs.iter().any(
        |def| matches!(def, ShaderDefVal::Bool(key, true) if key == name),
    );
    if banks == 0
        || ["SKINNED", "MORPH_TARGETS", "PREPASS_PIPELINE", "MESHLET_MESH_MATERIAL_PASS"]
            .into_iter().any(has)
        || !["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS_A", "VERTEX_UVS_B"]
            .into_iter().all(has)
        || ![SOURCE_TANGENT, SOURCE_BINORMAL].into_iter().all(|axis| layout.0.contains(axis.id))
    {
        return Ok(None);
    }
    let high = layout.0.contains(HIGH_AXIS.id);
    let low = layout.0.contains(LOW_AXIS.id);
    let axis = match (high, low) {
        (true, false) if banks & 1 != 0 => HIGH_AXIS,
        (false, true) if banks & 2 != 0 => LOW_AXIS,
        _ => return Ok(None),
    };
    let extra = layout.0.get_layout(&[
        SOURCE_TANGENT.at_shader_location(8),
        SOURCE_BINORMAL.at_shader_location(9),
        axis.at_shader_location(10),
    ])?;
    let Some(buffer) = vertex.buffers.first_mut() else {
        return Ok(None);
    };
    if buffer.array_stride != extra.array_stride
        || buffer.attributes.iter().any(|attribute| attribute.shader_location >= 8)
    {
        return Ok(None);
    }
    buffer.attributes.extend(extra.attributes);
    vertex.shader = super::SHADER;
    vertex.entry_point = Some("paint_vertex".into());
    vertex.shader_defs.push(BASIS_DEF.into());
    Ok(Some(low))
}
