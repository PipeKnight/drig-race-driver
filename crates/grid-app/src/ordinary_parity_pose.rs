//! Capture-only rigid vehicle transform and camera projection.
use bevy::prelude::*;
use std::{error::Error, path::Path};

pub(crate) struct Fixture {
    pub vehicle: Mat4,
    fov: f32,
    road_plane: Option<f32>,
}

#[derive(Resource)]
pub(crate) struct ReferencePlane(pub f32);

impl Fixture {
    pub(crate) fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let text = std::fs::read_to_string(path)?;
        // Vertical FOV in degrees, column-major rigid car pose, optional plane.
        let values = text
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<Vec<f32>, _>>()?;
        let [fov_degrees, matrix @ ..] = values.as_slice() else {
            return Err("reference fixture is empty".into());
        };
        let (transform, road_plane) = match matrix {
            [a @ .., plane] if a.len() == 16 => (a, Some(*plane)),
            a if a.len() == 16 => (a, None),
            _ => {
                return Err(
                    "reference fixture needs FOV, 16 matrix values and optional road plane".into(),
                );
            }
        };
        let vehicle = Mat4::from_cols_array(transform.try_into()?);
        let basis = Mat3::from_mat4(vehicle);
        let identity_error = basis.transpose() * basis - Mat3::IDENTITY;
        if !(20.0..=120.0).contains(fov_degrees)
            || !vehicle.is_finite()
            || vehicle.row(3) != Vec4::W
            || (basis.determinant() - 1.0).abs() > 1.0e-3
            || identity_error
                .to_cols_array()
                .iter()
                .any(|v| v.abs() > 1.0e-3)
            || road_plane.is_some_and(|p| !p.is_finite())
        {
            return Err("invalid rigid pose, projection or plane in reference fixture".into());
        }
        println!(
            "reference_pose fov_degrees={} translation={:?} road_plane={:?}",
            fov_degrees,
            vehicle.w_axis.truncate(),
            road_plane
        );
        Ok(Self {
            vehicle,
            fov: fov_degrees.to_radians(),
            road_plane,
        })
    }

    pub(crate) fn set_projection(&self, app: &mut App) {
        if let Some(height) = self.road_plane {
            app.insert_resource(ReferencePlane(height));
        }
        let fov = self.fov;
        app.add_systems(
            PostStartup,
            move |mut views: Query<&mut Projection, With<crate::ViewerCamera>>| {
                if let Ok(mut projection) = views.single_mut()
                    && let Projection::Perspective(perspective) = projection.as_mut()
                {
                    perspective.fov = fov;
                }
            },
        );
    }
}
