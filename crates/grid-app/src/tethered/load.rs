//! Resolve indexed ends in the placement frame, separately from the draw root.
use super::{
    Binding, Scene,
    solver::{Body, End, Island, Link, Motion},
};
use bevy::prelude::*;
use grid_formats::{entities, mesh, physparams, pssg, scene};
use std::{collections::BTreeMap, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn has_end(part: &entities::Renderable<'_>) -> bool {
    !part.infinite_mass
        && part
            .link_points
            .iter()
            .any(|p| matches!(p.key(), Some((b"ropeend", _))))
}

fn body(
    part: &entities::Renderable<'_>,
    props: &physparams::Properties,
    rotation: Quat,
) -> Result<(Body, Vec3)> {
    let [shape] = &part.shapes[..] else {
        return Err("expected one tether shape".into());
    };
    let entities::Primitive::Sphere { radius } = shape.primitive else {
        return Err("unsupported tether shape".into());
    };
    let policy = props.shape_policy(shape.properties)?;
    let id = policy
        .body_override
        .or_else(|| physparams::reference(part.body_properties))
        .ok_or("missing tether body properties")?;
    let source = props.body(id)?;
    let config = &props.bodies[id];
    if policy.contacts || config.get("defaultAlwaysAllowed").is_none_or(|v| v != "1") {
        return Err("tether needs world interaction".into());
    }
    let resistance: f32 = config
        .get("windResistance")
        .map_or("0", String::as_str)
        .parse()?;
    let radius = radius + shape.shell;
    let key = physparams::reference(shape.properties).ok_or("missing tether shape properties")?;
    let mass = match props.shape(key)?.1 {
        physparams::MassSource::Mass(m) => m,
        physparams::MassSource::Density(d) => d * (4. / 3.) * std::f32::consts::PI * radius.powi(3),
    };
    let center = Vec3::from_slice(&shape.transform[12..15]);
    if !center.is_finite()
        || !(radius > 0. && radius.is_finite() && mass > 0. && mass.is_finite())
        || !source.gravity_scale.is_finite()
        || !resistance.is_finite()
        || resistance < 0.
    {
        return Err("invalid tether parameters".into());
    }
    Ok((
        Body {
            rest: Motion::rest(rotation * center, rotation),
            radius,
            mass,
            gravity: -9.81 * source.gravity_scale,
            resistance,
        },
        center,
    ))
}

fn assembly(
    parts: &[&entities::Renderable<'_>],
    props: &physparams::Properties,
    placement: Mat4,
) -> Result<Island> {
    let (scale, rotation, origin) = placement.to_scale_rotation_translation();
    if !scale.abs_diff_eq(Vec3::ONE, 1e-4) || !rotation.is_normalized() || !origin.is_finite() {
        return Err("unsupported non-rigid tether placement".into());
    }
    let mut bodies = Vec::new();
    let mut starts = BTreeMap::new();
    let mut ends = BTreeMap::new();
    for (index, part) in parts.iter().enumerate() {
        let (sphere, center) = body(part, props, rotation)?;
        bodies.push(sphere);
        for point in &part.link_points {
            let Some((kind, key)) = point.key() else {
                continue;
            };
            let points = match kind {
                b"ropestart" => &mut starts,
                b"ropeend" => &mut ends,
                _ => continue,
            };
            let offset = Vec3::from_array(point.position) - center;
            if points
                .insert(
                    key,
                    End {
                        body: index,
                        offset,
                    },
                )
                .is_some()
            {
                return Err("ambiguous tether point".into());
            }
        }
    }
    let endpoint = |end: End| {
        let pose = bodies[end.body].rest;
        pose.position + pose.orientation * end.offset
    };
    let mut links = Vec::new();
    for (key, end) in ends {
        let start = starts.get(&key).copied().filter(|s| s.body != end.body);
        let rest = endpoint(end).distance(start.map_or(Vec3::ZERO, endpoint));
        if !rest.is_finite() || rest <= 0. {
            return Err("invalid tether length".into());
        }
        links.push(Link { end, start, rest });
    }
    // The parking decision is shared only by a connected island. The
    // installed assemblies are single chains anchored to the placement.
    let mut anchored = vec![false; bodies.len()];
    for _ in 0..bodies.len() {
        for link in &links {
            if link.start.is_none_or(|p| anchored[p.body]) {
                anchored[link.end.body] = true;
            }
        }
    }
    if !anchored.iter().all(|&a| a) || links.iter().filter(|l| l.start.is_none()).count() != 1 {
        return Err("unsupported tether graph".into());
    }
    Ok(Island::new(origin, bodies, links))
}

pub(crate) fn prepare(
    root: &Path,
    objects: &pssg::Tree<'_>,
    sources: &[mesh::Mesh<'_>],
    entities: &[entities::Entity<'_>],
    placements: &BTreeMap<&[u8], Vec<crate::dynamic_props::Placement>>,
) -> Result<Option<Scene>> {
    if !entities.iter().any(|e| e.renderables.iter().any(has_end)) {
        return Ok(None);
    }
    let props = grid_tools::dynamic_props::race_properties(root)?;
    let catalog = scene::Renderables::new(objects, sources)?;
    let mut scene = Scene::default();
    for (index, e) in entities.iter().enumerate() {
        let parts: Vec<_> = e.renderables.iter().filter(|p| has_end(p)).collect();
        if parts.is_empty() {
            continue;
        }
        let island = assembly(&parts, &props, Mat4::from_cols_array(&e.transform))?;
        for (body, part) in parts.iter().enumerate() {
            // Same order as the compact intact matrix stream. A part's
            // placement index is not its entity index in objects.ens.
            let instance = placements
                .get(part.node)
                .ok_or("missing tether root")?
                .iter()
                .filter(|p| p.breakable.is_none())
                .position(|p| p.entity == index)
                .ok_or("missing intact tether placement")?;
            let pose = island.bodies[body].rest;
            let center = pose.orientation.inverse() * pose.position;
            let draws = catalog.draws_in(part.node, part.body_node)?;
            if draws.is_empty() {
                return Err("empty tether body".into());
            }
            for draw in draws {
                let name = crate::scene_load::entity_part(part.node, draw.id);
                let binding = Binding {
                    island: scene.islands.len(),
                    body,
                    local: Mat4::from_translation(-center) * Mat4::from_cols_array(&draw.transform),
                };
                if scene
                    .parts
                    .entry(name)
                    .or_default()
                    .insert(instance, binding)
                    .is_some()
                {
                    return Err("ambiguous tether draw".into());
                }
            }
        }
        scene.islands.push(island);
    }
    Ok(Some(scene))
}
