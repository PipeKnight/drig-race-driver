//! Shadow-only draws for the authored exterior components in the cockpit view.
//! Visibility and pose come from the corresponding colour joint. A material
//! may be added or removed between levels; do not pair by material or by draw.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use grid_formats::{material, mesh, pssg, scene};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const COMPONENTS: [&str; 6] = [
    "door_fl",
    "door_fr",
    "door_fl_fixed",
    "door_fr_fixed",
    "door_sill_fl",
    "door_sill_fr",
];

/// Separate from the normal interior colour draws: external cameras must
/// never see these proxies, even when sharing the same directional light.
#[derive(Component)]
pub(crate) struct ComponentCaster;

#[derive(Debug, Clone, Default)]
pub(crate) struct Prepared(BTreeMap<String, Vec<Section>>);

#[derive(Debug, Clone)]
struct Section {
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    indices: Vec<u16>,
    bind: Mat4,
}

fn eligible(group: &[u8]) -> bool {
    // Both families keep their opaque, two-sided mask-4 pass in every
    // resolved variant. The lamp pod is opaque in colour but has no such pass.
    matches!(group, b"car.fx" | b"carpaint_metallic.fx")
}

/// A fixed component may only have geometry in the other colour level.
/// The body supplies its rigid motion there. Never substitute it for
/// a hinged or detachable joint, or revive a component absent from XML.
fn parent<'a, T>(
    joint: &str,
    active: &BTreeSet<String>,
    parents: &'a BTreeMap<String, T>,
) -> Option<&'a T> {
    if !active.contains(joint) {
        return None;
    }
    parents.get(joint).or_else(|| {
        if joint.ends_with("_fixed") && !grid_tools::loose_parts::PARTS.contains(&joint) {
            parents.get("main_body")
        } else {
            None
        }
    })
}

impl Prepared {
    pub(crate) fn read<'a>(
        tree: &pssg::Tree<'a>,
        sources: &[mesh::Mesh<'a>],
        colour_lod: &[u8],
        colour: &[scene::Draw<'a>],
    ) -> grid_formats::Result<Self> {
        let mut prepared = Self::default();
        let materials: BTreeSet<_> = material::read_constants(tree)?
            .into_iter()
            .filter(|m| eligible(m.group))
            .map(|m| m.shader)
            .collect();
        // The observed cockpit pass uses the lower of the two high-bank
        // levels. A component absent from it can still exist in LOD0.
        for (bundle, prefix) in [(b"LOD1_", "x1_"), (b"LOD0_", "x0_")] {
            let extra;
            let draws = if colour_lod == bundle {
                colour
            } else if (0..tree.nodes.len()).any(|i| {
                tree.name(i) == b"MATRIXPALETTEBUNDLENODE"
                    && tree.string(i, b"id").is_ok_and(|id| id == bundle)
            }) {
                extra = scene::read_draws(tree, sources, bundle)?;
                &extra
            } else {
                continue;
            };
            let mut level = BTreeMap::<String, Vec<Section>>::new();
            for draw in draws {
                let Some(joint) = std::str::from_utf8(draw.joint)
                    .ok()
                    .and_then(|id| id.strip_prefix(prefix))
                else {
                    continue;
                };
                if !COMPONENTS.contains(&joint) || prepared.0.contains_key(joint) {
                    continue;
                }
                // Select the whole joint before filtering passes. Even an
                // empty caster list at this level owns the joint.
                let sections = level.entry(joint.to_owned()).or_default();
                if materials.contains(draw.material) {
                    let source = &sources[draw.source];
                    let normals = source
                        .normals
                        .get(draw.vertices.clone())
                        .filter(|values| values.iter().flatten().all(|v| v.is_finite()));
                    sections.push(Section {
                        positions: source.positions[draw.vertices.clone()].to_vec(),
                        normals: normals.map(<[_]>::to_vec),
                        indices: draw.indices.clone(),
                        bind: Mat4::from_cols_array(&draw.transform),
                    });
                }
            }
            prepared.0.extend(level);
        }
        Ok(prepared)
    }

    pub(crate) fn spawn(
        &self,
        active: &BTreeSet<String>,
        parents: &BTreeMap<String, (Entity, Mat4, bool)>,
        anchor: Mat4,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> bool {
        let mut material = None;
        for (joint, sections) in &self.0 {
            let Some(&(parent, bind, deforms)) = parent(joint, active, parents) else {
                continue;
            };
            for section in sections {
                let caster_bind = anchor * section.bind;
                let local = if bind == caster_bind {
                    Transform::IDENTITY
                } else {
                    let relative = bind.inverse() * caster_bind;
                    if !relative.is_finite() {
                        continue;
                    }
                    Transform::from_matrix(relative)
                };
                let mut mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::default(),
                );
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, section.positions.clone());
                mesh.insert_indices(Indices::U16(section.indices.clone()));
                // The signed comparison uses the caster normal even though
                // this mesh never contributes to a colour pass.
                if let Some(normals) = &section.normals {
                    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals.clone());
                } else {
                    mesh.compute_smooth_normals();
                }
                let Some(bounds) = bevy::camera::primitives::MeshAabb::compute_aabb(&mesh) else {
                    continue;
                };
                let handle = material.get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        cull_mode: None,
                        ..default()
                    })
                });
                let deformation = deforms.then(|| crate::DeformingPart {
                    source: mesh.clone(),
                    raw_bind: section.bind,
                    dents: default(),
                });
                let mut entity = commands.spawn((
                    Name::new(format!("cockpit shadow {joint}")),
                    ChildOf(parent),
                    local,
                    bounds,
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(handle.clone()),
                    crate::car_batch::shadow_layer(),
                    ComponentCaster,
                ));
                if let Some(part) = deformation {
                    entity.insert(part);
                }
            }
        }
        material.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_fixed_components_can_borrow_body_motion() {
        let fixed = "door_fl_fixed";
        let active = BTreeSet::from([fixed.to_owned(), "door_fr".to_owned()]);
        let mut parents = BTreeMap::new();
        assert_eq!(parent(fixed, &active, &parents), None);
        parents.insert("main_body".to_owned(), 1);
        assert_eq!(parent(fixed, &active, &parents), Some(&1));
        assert_eq!(parent("door_fr_fixed", &active, &parents), None);
        assert_eq!(parent("door_fr", &active, &parents), None);
        parents.insert(fixed.to_owned(), 2);
        assert_eq!(parent(fixed, &active, &parents), Some(&2));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn fixed_components_keep_their_only_topology_at_both_colour_levels() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = grid_formats::game_fs::read(root.join("cars/fmj/fmj_highLOD.pssg")).unwrap();
        let tree = pssg::read_tree(&bytes).unwrap();
        let sources = mesh::read_meshes(&tree).unwrap();
        let active = BTreeSet::from(["door_fl_fixed".to_owned(), "door_fr_fixed".to_owned()]);
        for lod in [b"LOD0_", b"LOD1_"] {
            let draws = scene::read_draws(&tree, &sources, lod).unwrap();
            let prepared = Prepared::read(&tree, &sources, lod, &draws).unwrap();
            let mut parents = BTreeMap::new();
            for draw in &draws {
                let id = std::str::from_utf8(draw.joint).unwrap();
                if let Some((_, name)) = id.split_once('_') {
                    parents.insert(name.to_owned(), Mat4::from_cols_array(&draw.transform));
                }
            }
            for name in &active {
                assert_eq!(parents.contains_key(name), lod == b"LOD0_");
                let sections = &prepared.0[name];
                assert_eq!(sections.len(), 1);
                assert_eq!(sections[0].indices.len(), 360 * 3);
                assert_eq!(parent(name, &active, &parents), Some(&sections[0].bind));
                assert!(sections[0].normals.is_some());
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn cockpit_door_topology_is_independent_of_colour_level() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        // The two native Supra frames establish the six ranges. Other
        // fixtures cover a different section count and LOD1-only materials.
        for (stem, left, right) in [
            ("sup", &[14, 256, 281][..], &[14, 250, 287][..]),
            ("lac", &[137, 245], &[141, 245]),
            ("bos", &[101, 104, 131], &[101, 104, 135]),
        ] {
            let path = root.join(format!("cars/{stem}/{stem}_highLOD.pssg"));
            let bytes = grid_formats::game_fs::read(path).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let sources = mesh::read_meshes(&tree).unwrap();
            for lod in [b"LOD0_", b"LOD1_"] {
                let draws = scene::read_draws(&tree, &sources, lod).unwrap();
                let prepared = Prepared::read(&tree, &sources, lod, &draws).unwrap();
                for (joint, expected) in [("door_fl", left), ("door_fr", right)] {
                    let mut counts: Vec<_> = prepared.0[joint]
                        .iter()
                        .map(|s| s.indices.len() / 3)
                        .collect();
                    counts.sort_unstable();
                    assert_eq!(counts, expected, "{stem} {joint} {lod:?}");
                }
            }
        }
    }
}
