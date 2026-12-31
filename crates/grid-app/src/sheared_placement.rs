//! Placements whose axes are not at right angles.
//!
//! The original draws a placed object with its whole 3x4 matrix. A `Transform`
//! holds a position, a rotation and a scale only: a matrix with a shear comes
//! out of it as another rotation, and Detroit's 500 m building rows
//! (`horizon_04_b`) lay tilted over the far shore. The shear of such a
//! placement goes into a copy of its mesh instead. About 160 of the game's
//! 149,000 ornament placements need one.
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

/// The placement without its shear, and what to apply to the mesh first.
/// `None` when a `Transform` holds the whole matrix.
pub(crate) fn split(matrix: Mat4) -> Option<(Mat4, Mat3)> {
    let axes = Mat3::from_mat4(matrix);
    let size = axes.x_axis.length().max(axes.y_axis.length()).max(axes.z_axis.length());
    if !matrix.is_finite() || axes.determinant().abs() <= 1e-6 * size.powi(3) {
        return None;
    }
    let held = Mat3::from_mat4(Transform::from_matrix(matrix).to_matrix());
    if held.abs_diff_eq(axes, 1e-3 * size) {
        return None;
    }
    // Right-angled axes from the matrix's own; a mirrored one stays mirrored,
    // so the rest never turns a triangle over.
    let x = axes.x_axis.normalize();
    let y = axes.y_axis.reject_from_normalized(x).normalize();
    let z = axes.z_axis.reject_from_normalized(x).reject_from_normalized(y).normalize();
    let frame = Mat3::from_cols(x, y, z);
    let mut placed = Mat4::from_mat3(frame);
    placed.w_axis = matrix.w_axis;
    Some((placed, frame.transpose() * axes))
}

/// `mesh` with `shape` applied to its positions and directions.
pub(crate) fn shaped(mesh: &Mesh, shape: Mat3) -> Mesh {
    let mut mesh = mesh.clone();
    let normals = shape.inverse().transpose();
    let turn = |by: Mat3, v: &mut [f32; 3]| *v = (by * Vec3::from_array(*v)).normalize_or_zero().to_array();
    for (attribute, values) in mesh.attributes_mut() {
        match values {
            VertexAttributeValues::Float32x3(all) if attribute.id == Mesh::ATTRIBUTE_POSITION.id => {
                all.iter_mut().for_each(|p| *p = (shape * Vec3::from_array(*p)).to_array());
            }
            VertexAttributeValues::Float32x3(all) if attribute.id == Mesh::ATTRIBUTE_NORMAL.id => {
                all.iter_mut().for_each(|v| turn(normals, v));
            }
            VertexAttributeValues::Float32x3(all)
                if [crate::track_surface::SOURCE_TANGENT.id, crate::track_surface::SOURCE_BINORMAL.id].contains(&attribute.id) =>
            {
                all.iter_mut().for_each(|v| turn(shape, v));
            }
            VertexAttributeValues::Float32x4(all) if attribute.id == Mesh::ATTRIBUTE_TANGENT.id => {
                for v in all {
                    let mut direction = [v[0], v[1], v[2]];
                    turn(shape, &mut direction);
                    v[..3].copy_from_slice(&direction);
                }
            }
            _ => {}
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `horizon_04_b` at 4.6 km in Detroit's `ornaments.bin`.
    fn building_row() -> Mat4 {
        Mat4::from_cols_array(&[
            -1.4815, 0., 1.0989, 0., -0.0806, 0., -1.3496, 0., 0., -1.752, 0., 0., 3289.6, 311.6, 3249.3, 1.,
        ])
    }

    #[test]
    fn a_sheared_building_keeps_its_walls_upright() {
        let matrix = building_row();
        let wall = Vec3::NEG_Z;
        let lost = Transform::from_matrix(matrix).to_matrix().transform_vector3(wall).normalize();
        assert!(lost.y < 0.999, "a transform alone would do: {lost}");
        let (placed, shape) = split(matrix).unwrap();
        let held = Transform::from_matrix(placed).to_matrix();
        for corner in [Vec3::new(-355., -376., -65.), Vec3::new(149., 24., 65.), Vec3::new(149., -376., 65.)] {
            let at = held.transform_point3(shape * corner);
            assert!(at.distance(matrix.transform_point3(corner)) < 0.05, "{corner}");
        }
        assert!(shape.determinant() > 0.);
    }

    #[test]
    fn ordinary_placements_stay_as_they_are() {
        let turned = Mat4::from_scale_rotation_translation(Vec3::new(2., 0.5, 1.), Quat::from_rotation_y(0.7), Vec3::new(900., 3., -80.));
        assert!(split(turned).is_none());
        assert!(split(turned * Mat4::from_scale(Vec3::new(-1., 1., 1.))).is_none(), "mirrored");
        assert!(split(Mat4::from_scale(Vec3::new(1., 0., 1.))).is_none(), "flat");
    }

    #[test]
    fn the_shape_moves_corners_and_turns_normals() {
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 1., 0.]]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[1., 0., 0.]]);
        let mesh = shaped(&mesh, Mat3::from_cols(Vec3::X, Vec3::new(1., 1., 0.), Vec3::Z));
        let first = |attribute| match mesh.attribute(attribute) {
            Some(VertexAttributeValues::Float32x3(v)) => Vec3::from_array(v[0]),
            _ => panic!("missing"),
        };
        assert_eq!(first(Mesh::ATTRIBUTE_POSITION), Vec3::new(1., 1., 0.));
        // The wall leans with the shear, and its normal stays square to it.
        assert!(first(Mesh::ATTRIBUTE_NORMAL).dot(Vec3::new(1., 1., 0.)).abs() < 1e-6);
    }
}
