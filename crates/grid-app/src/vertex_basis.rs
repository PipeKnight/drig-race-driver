//! Authored normals, tangents and binormals with invalid entries.
//!
//! Some shipped meshes hold NaN in a few vertices, nearly always those of
//! triangles without area, where the exporter normalised a zero vector. The
//! original uploads the streams as they are, so only those triangles are
//! affected. Dropping the whole stream instead changed the part's shading: the
//! dash of the Boss 302 lost its cockpit program to 7 of 2479 tangents.
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

fn is_finite(v: &[f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}

/// `values` with each invalid vector replaced by zero, as the exporter wrote
/// it for the other vertices without a texture direction: the normal map then
/// tilts nothing there.
pub(crate) fn directions(values: &[[f32; 3]]) -> Vec<[f32; 3]> {
    values.iter().map(|v| if is_finite(v) { *v } else { [0.; 3] }).collect()
}

/// Gives `mesh`, which already has its positions and indices, its authored
/// normals. Only invalid ones are computed from the triangles around them; a
/// mesh saved without normals gets computed ones throughout.
pub(crate) fn insert_normals(mesh: &mut Mesh, normals: &[[f32; 3]]) {
    if !normals.is_empty() && normals.iter().all(is_finite) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals.to_vec());
        return;
    }
    mesh.compute_smooth_normals();
    if normals.is_empty() {
        return;
    }
    let Some(VertexAttributeValues::Float32x3(computed)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) else {
        return;
    };
    for (own, authored) in computed.iter_mut().zip(normals) {
        if is_finite(authored) {
            *own = *authored;
        } else if !is_finite(own) || *own == [0.; 3] {
            *own = [0., 1., 0.];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_invalid_direction_changes() {
        let nan = [f32::NAN, 0., 0.];
        assert_eq!(directions(&[[1., 0., 0.], nan, [0., 0., 1.]]), [[1., 0., 0.], [0.; 3], [0., 0., 1.]]);
    }

    #[test]
    fn a_mesh_keeps_its_authored_normals_beside_an_invalid_one() {
        let mesh = |normals: &[[f32; 3]]| {
            let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
            // A face looking up, and a triangle without area.
            let positions = vec![[0., 0., 0.], [0., 0., 1.], [1., 0., 0.], [2., 0., 0.]];
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_indices(bevy::mesh::Indices::U16(vec![0, 1, 2, 3, 3, 3]));
            insert_normals(&mut mesh, normals);
            match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
                Some(VertexAttributeValues::Float32x3(n)) => n.clone(),
                other => panic!("{other:?}"),
            }
        };
        let (tilted, nan) = ([0.6, 0.8, 0.], [f32::NAN; 3]);
        assert_eq!(mesh(&[tilted; 4]), [tilted; 4]);
        assert_eq!(mesh(&[tilted, nan, tilted, nan]), [tilted, [0., 1., 0.], tilted, [0., 1., 0.]]);
        assert_eq!(mesh(&[])[..3], [[0., 1., 0.]; 3]);
    }

    /// Reads the installation. Every part of every cockpit whose material
    /// has one of the original's programs has the vectors that program needs.
    #[test]
    #[ignore = "reads the installation"]
    fn no_shipped_cockpit_part_loses_its_program() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let (mut parts, mut repaired) = (0, 0);
        for dir in std::fs::read_dir(root.join("interiors")).unwrap().flatten() {
            let stem = dir.file_name().to_string_lossy().into_owned();
            let file = grid_tools::install::resolve_case(&root, &format!("interiors/{stem}/int_{stem}.pssg"));
            let Ok(bytes) = grid_formats::game_fs::read(&file) else { continue };
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            for source in grid_formats::mesh::read_static_meshes(&tree).unwrap() {
                let invalid = |v: &[[f32; 3]]| v.iter().filter(|v| !is_finite(v)).count();
                parts += 1;
                repaired += usize::from(invalid(&source.normals) + invalid(&source.tangents) + invalid(&source.binormals) > 0);
                for own in [directions(&source.tangents), directions(&source.binormals)] {
                    assert!(own.iter().all(is_finite), "{stem}");
                }
            }
        }
        println!("parts={parts} with_invalid_vectors={repaired}");
        assert!(repaired > 0 && repaired < parts / 4);
    }
}
