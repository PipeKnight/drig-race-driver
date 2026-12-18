//! A hand prop has an external row/column pin description instead of named
//! stationary links. Decode the same signed edges, solver and UV data.
use super::{Result, read_shape, truncate_authored_uv};
use crate::route_cloth_motion::Shape;
use bevy::prelude::*;
use grid_formats::binxml;

pub(crate) struct Panel {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) first: usize,
    pub(crate) span: f32,
    /// X is distance away from the pole, Y is distance along it.
    pub(crate) rest: Vec<Vec3>,
    pub(crate) shape: Shape,
    pub(crate) uv: Vec<[f32; 2]>,
}

pub(crate) fn panel(bytes: &[u8], [width, height, first, last]: [usize; 4]) -> Result<Panel> {
    let doc = binxml::read(bytes)?;
    let root = doc
        .elements
        .first()
        .filter(|r| r.name == "CLOTHTEMPLATE")
        .ok_or("missing hand flag template")?;
    let data = read_shape(&doc.elements, root)?;
    let rest = data.rest?;
    let n = rest.points.len();
    if width < 2
        || height < 2
        || width.checked_mul(height) != Some(n)
        || first != width - 1
        || last != n - 1
        || !rest.pins.is_empty()
        || data.quads.len() != (width - 1) * (height - 1)
        || data.uv.iter().flatten().flatten().any(|v| !v.is_finite())
    {
        return Err("unsupported hand flag grid".into());
    }
    let origin = rest.points[first];
    let span = origin.distance(rest.points[last]);
    let along = (rest.points[last] - origin)
        .try_normalize()
        .ok_or("degenerate hand flag edge")?;
    let across = (rest.points[0] - origin)
        .reject_from_normalized(along)
        .try_normalize()
        .ok_or("degenerate hand flag width")?;
    let mut points = Vec::with_capacity(n);
    for (i, p) in rest.points.iter().enumerate() {
        let delta = *p - origin;
        let local = Vec3::new(delta.dot(across), delta.dot(along), 0.);
        if (delta - across * local.x - along * local.y).length() > 1e-4
            || (i % width == first
                && (delta - along * (span * (i / width) as f32 / (height - 1) as f32)).length()
                    > 1e-4)
        {
            return Err("hand flag is not a flat panel with a straight attachment".into());
        }
        points.push(local);
    }
    let shape = rest.placed_shape(
        &data.links,
        &data.quads,
        vec![None; n],
        &Mat4::IDENTITY.to_cols_array(),
    )?;
    let mut uv = Vec::with_capacity(2 * n);
    for face in [1, 0] {
        for pair in &data.uv {
            let [u, v] = pair[face];
            uv.push([truncate_authored_uv(-u), truncate_authored_uv(1. - v)]);
        }
    }
    Ok(Panel {
        width,
        height,
        first,
        span,
        rest: points,
        shape,
        uv,
    })
}
