//! Source forest, distance levels, near foliage wind and per-view expansion.
mod gpu_facing;
mod visibility_census;
pub(crate) mod wind;
use super::mesh_stream::{MeshStream, VertexLayout, put};
use super::{Car, Part, read};
use bevy::mesh::VertexAttributeValues;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use grid_formats::{material, mesh, pssg, scene, texture, tree_placements};
use grid_tools::route::Route;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::Path,
};

/// Level and its root: `_x0` is full geometry, `_x2` is the card.
fn level_of(tree: &pssg::Tree<'_>, node: usize) -> Option<(u8, usize)> {
    let mut parent = tree.nodes[node].parent;
    while let Some(i) = parent {
        // `_x0` is a NODE over the trunk and foliage nodes, `_x2` a RENDERNODE.
        if matches!(tree.name(i), b"NODE" | b"RENDERNODE")
            && let Ok(id) = tree.string(i, b"id")
        {
            if id.ends_with(b"_x0") {
                return Some((0, i));
            }
            if id.ends_with(b"_x2") {
                return Some((1, i));
            }
        }
        if tree.name(i) == b"ROOTNODE" {
            break;
        }
        parent = tree.nodes[i].parent;
    }
    None
}

/// 0x9541C0 resolves each node to prototype space before 0x97E0A0
/// accumulates those matrices again from `_x0` to the render node.
/// The ordinary static draw already includes the render node's rooted
/// matrix. Append the rooted parents, stopping at (and including) `_x0`.
fn full_tree_transform(
    tree: &pssg::Tree<'_>,
    stream: usize,
    root: usize,
    mut transform: [f32; 16],
) -> grid_formats::Result<[f32; 16]> {
    let parent = |i: usize| {
        tree.nodes[i].parent.ok_or(grid_formats::Error {
            offset: tree.nodes[i].offset,
            message: "tree draw outside level root",
        })
    };
    let mut node = parent(stream)?;
    while node != root {
        node = parent(node)?;
        transform = scene::compose(&transform, &scene::node_matrix(tree, node)?);
    }
    if transform.iter().any(|v| !v.is_finite()) {
        return Err(grid_formats::Error {
            offset: tree.nodes[stream].offset,
            message: "nonfinite tree draw transform",
        });
    }
    Ok(transform)
}

/// Tree records have different defaults from ordinary scenery (0x9637C0).
const TREE_DEFAULTS: [f32; 3] = [30., 100., 300.];

/// Apply quality before computing either the card crossover or the near
/// motion interval (0x981D40). Both shipped lower levels disable the latter.
fn quality_distances([d0, d1, far]: [f32; 3], lod_quality: u8) -> [f32; 3] {
    match lod_quality {
        0 => [0., 0., far],
        1 => [0., d1, far],
        _ => [d0, d1, far],
    }
}

/// `tree_attributes.xml` (0x9637C0): `lod_distance_00..02` by species name.
struct Attributes {
    distances: [f32; 3],
    fx: Option<u32>,
}

fn tree_attributes(root: &Path, route: &Route) -> Result<BTreeMap<String, Attributes>, Box<dyn Error>> {
    let path = root.join(route.file("tree_attributes.xml"));
    let mut distances = BTreeMap::new();
    if !grid_formats::game_fs::is_file(&path) {
        return Ok(distances);
    }
    let bytes = read(&path)?;
    let document = grid_formats::binxml::read(&bytes)?;
    for element in document.elements.iter().filter(|e| e.name == "tree_attributes") {
        let field = |key: &str| element.attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let Some(name) = field("name") else { continue };
        let mut d = TREE_DEFAULTS;
        for (i, value) in d.iter_mut().enumerate() {
            if let Some(v) = field(&format!("lod_distance_0{i}")).and_then(|v| v.trim().parse::<f32>().ok())
                && v.is_finite()
                && (v > 0. || (i < 2 && v == 0.))
            {
                *value = v;
            }
        }
        distances.insert(name.to_owned(), Attributes {
            distances: d,
            fx: field("fx_id").and_then(|v| v.trim().parse().ok()),
        });
    }
    Ok(distances)
}

/// `tree_foliage.cg.vp` ignores the saved normals of a crown's leaves: the
/// normal points from the trunk's axis outwards, raised above
/// `NormalShiftUpBase` by `NormalShiftUpFactor` (`shift`: factor, base). The
/// instance turns it, the draw's own matrix does not; the mesh carries both,
/// so that one is taken out here.
fn crown_normals(positions: &[[f32; 3]], shift: Vec2, own: Mat4) -> Vec<[f32; 3]> {
    let own = Mat3::from_mat4(own).transpose();
    positions
        .iter()
        .map(|&[x, y, z]| {
            let normal = Vec3::new(x, (y - shift.y) * shift.x, z).try_normalize().unwrap_or(Vec3::Y);
            (own * normal).try_normalize().unwrap_or(Vec3::Y).to_array()
        })
        .collect()
}

/// The alpha below which a full tree's texel is not drawn. The original draws
/// twice the alpha as coverage (`dp2add_sat oC0.w, r1.w, v2.y`), half of the
/// samples at 0.25. A phone keeps its cut of 0.5 where its trees carry the
/// engine's whole lighting: over the larger leaves that hung the Adreno 740 for
/// half a second at a time (row 903). `GRID_LEAF_CUT` sets it for review, in
/// hundredths.
pub(crate) fn leaf_cut(engine_light: bool) -> f32 {
    let usual = usual_leaf_cut(engine_light, crate::mobile::enabled());
    crate::dev::var("GRID_LEAF_CUT").ok().and_then(|v| v.parse::<u8>().ok()).map_or(usual, |cut| f32::from(cut) / 100.)
}

fn usual_leaf_cut(engine_light: bool, phone: bool) -> f32 {
    if engine_light && phone { 0.5 } else { 0.25 }
}

pub fn append(
    root: &Path,
    route: &Route,
    car: &mut Car,
    graphics: &super::graphics::Settings,
) -> Result<super::tree_cards::Cards, Box<dyn Error>> {
    let coverage = graphics.foliage_coverage;
    let sheet_colours = graphics.tree_sheet_colours;
    let lod_quality = graphics.options.tree_lod_quality;
    let bytes = read(&root.join(route.track_file("trees.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let sources = mesh::read_static_meshes(&tree)?;
    let draws = scene::read_static_draws(&tree, &sources)?;
    let library_draws = draws.len();
    // Both levels with the original's distance switch (ornament_lod), else
    // the closest level everywhere (GRID_ORNAMENT_LOD=0).
    let lod = super::ornament_lod::enabled();
    let selected: BTreeMap<_, _> = (0..tree.nodes.len())
        .filter(|&i| tree.name(i) == b"RENDERSTREAMINSTANCE")
        .filter_map(|i| level_of(&tree, i).map(|(level, root)| (level, root, i)))
        .filter(|&(level, ..)| level == 0 || lod)
        .map(|(level, root, i)| Ok((tree.string(i, b"id")?, (level, root, i))))
        .collect::<grid_formats::Result<_>>()?;
    let bytes = read(&root.join(route.file("trees.bin")))?;
    let placements = tree_placements::read(&bytes)?;
    let by_name: BTreeMap<_, _> = placements
        .prototypes
        .iter()
        .map(|p| Ok((format!("{} Root", std::str::from_utf8(p.name)?), p)))
        .collect::<Result<_, std::str::Utf8Error>>()?;
    let facing: BTreeSet<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"SHADERINSTANCE"
                && tree
                    .string(i, b"shaderGroup")
                    .is_ok_and(|s| s == b"#facing_foliage.fx")
        })
        .map(|i| tree.string(i, b"id"))
        .collect::<grid_formats::Result<_>>()?;
    let sheets: BTreeSet<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"SHADERINSTANCE"
                && tree
                    .string(i, b"shaderGroup")
                    .is_ok_and(|v| v == b"#treesheet_foliage.fx")
        })
        .map(|i| tree.string(i, b"id"))
        .collect::<grid_formats::Result<_>>()?;
    let leaves: BTreeSet<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"SHADERINSTANCE"
                && tree.string(i, b"shaderGroup").is_ok_and(|s| {
                    matches!(
                        s,
                        b"#facing_foliage.fx"
                            | b"#foliage.fx"
                            | b"#treesheet_foliage.fx"
                            | b"#foliage_billboard.fx"
                    )
                })
        })
        .map(|i| tree.string(i, b"id"))
        .collect::<grid_formats::Result<_>>()?;
    // The `_x2` impostor cards (`tree_lowlod` VS): one quad turned to the eye
    // about the tree's up axis, showing one of eight views of an atlas.
    let cards: BTreeSet<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"SHADERINSTANCE"
                && tree
                    .string(i, b"shaderGroup")
                    .is_ok_and(|v| v == b"#foliage_billboard.fx")
        })
        .map(|i| tree.string(i, b"id"))
        .collect::<grid_formats::Result<_>>()?;
    let foliage: BTreeSet<_> = (0..tree.nodes.len())
        .filter(|&i| tree.name(i) == b"SHADERINSTANCE" && tree.string(i, b"shaderGroup").is_ok_and(|v| v == b"#foliage.fx"))
        .map(|i| tree.string(i, b"id"))
        .collect::<grid_formats::Result<_>>()?;
    let mut diffuse = BTreeMap::new();
    // The cards' normal atlases and lighting constants (tree_cards.rs).
    let mut card_normals = BTreeMap::new();
    // The same map on trunks, twigs and leaves (tree_fog.rs).
    let mut bump = BTreeMap::new();
    for b in material::read_texture_bindings(&tree)? {
        if b.sampler == b"TNormalMap" && cards.contains(b.shader) {
            if b.container != Some(b"treestextures.pssg".as_slice()) || card_normals.insert(b.shader, b.texture).is_some() {
                return Err("unsupported or duplicate card normal binding".into());
            }
            continue;
        }
        if b.sampler == b"TNormalMap" && b.container == Some(b"treestextures.pssg".as_slice()) {
            bump.insert(b.shader, b.texture);
            continue;
        }
        if b.sampler != b"TDiffuseAlphaMap" {
            continue;
        }
        if b.container != Some(b"treestextures.pssg".as_slice())
            || diffuse.insert(b.shader, b.texture).is_some()
        {
            return Err("unsupported or duplicate tree diffuse binding".into());
        }
    }
    // Unsaved constants read as 0 (Washington's `LOD!0`) [AUTHORED].
    let constants: BTreeMap<_, _> = material::read_constants(&tree)?
        .into_iter()
        .map(|c| {
            let scalar = |name: &[u8]| c.values.get(name).and_then(|v| v.first().copied()).unwrap_or(0.);
            let shift = Vec2::new(scalar(b"NormalShiftUpFactor"), scalar(b"NormalShiftUpBase"));
            (c.shader, (scalar(b"LightWrap"), scalar(b"InvFoliageDensity"), shift))
        })
        .collect();
    let mut tree_cards = super::tree_cards::Cards::default();
    let mut needed_normals = BTreeSet::new();
    let (mut count, mut triangles, mut closest_draws) = (0usize, 0usize, 0usize);
    let mut matched = BTreeSet::new();
    let mut needed = BTreeSet::new();
    let mut leaf_textures = BTreeSet::new();
    // Stage CPU objects before appending: no partial forest if a source is invalid.
    let mut parts = Vec::new();
    let mut bindings = BTreeMap::new();
    let mut world_min = Vec3::splat(f32::INFINITY);
    let mut world_max = Vec3::splat(f32::NEG_INFINITY);
    // Level types and instances, appended after the ornaments' (one type per
    // placed species; an instance's box is the species bounds placed).
    let attributes = tree_attributes(root, route)?;
    tree_cards.fog = grid_tools::environment::Environment::for_route(root, route)
        .ok()
        .and_then(|environment| {
            tree_cards.light = super::tree_fog::Light::from_lighting(&environment.lighting);
            grid_formats::track_lighting::Fog::from_lighting(&environment.lighting).ok()
        });
    tree_cards.wind = wind::Forest::prepare(root, &placements, &attributes, lod_quality);
    let (kind_base, instance_base) = (car.ornament_lods.types.len() as u32, car.ornament_lods.instances.len() as u32);
    tree_cards.shade.first = instance_base;
    let stored = read(&grid_tools::install::resolve_case(root, &route.file("route.clm")));
    let shadow = stored.as_deref().ok().and_then(|bytes| {
        grid_formats::shadow_grid::read(bytes).inspect_err(|e| eprintln!("route.clm skipped for trees: {e}")).ok()
    });
    let mut levels = super::ornament_lod::Levels::default();
    let mut first_instance = BTreeMap::new();
    let mut missing = 0;
    if lod {
        let mut next = instance_base;
        for (k, p) in placements.prototypes.iter().enumerate() {
            let name = std::str::from_utf8(p.name)?;
            let has_card = draws.iter().any(|d| {
                d.prototype == Some(format!("{name} Root").as_bytes())
                    && matches!(selected.get(d.id), Some((1, ..)))
            });
            let authored = attributes.get(name).map(|a| a.distances).unwrap_or_else(|| {
                missing += 1;
                TREE_DEFAULTS
            });
            levels.types.push(super::ornament_lod::Type {
                distances: quality_distances(authored, lod_quality),
                levels: 1 + u8::from(has_card),
                scenery: false,
                impostor: has_card,
                route_probe_key: None,
                reflection_group: false,
            });
            for instance in &p.instances {
                let m = Mat4::from_cols_array(&instance.transform);
                let (min, max) = super::ornament_lod::placed_bounds(p.bounds, m);
                let centre = m.w_axis.truncate();
                tree_cards.shade.shaded.push(shadow.as_ref().map_or(0, |grid| {
                    super::tree_fog::shaded_points(min, max, centre, |x, z| f32::from(grid.height(x, z)))
                }));
                levels.instances.push(super::ornament_lod::Instance {
                    kind: kind_base + k as u32,
                    min,
                    max,
                    authored_id: None,
                });
            }
            first_instance.insert(format!("{name} Root"), next);
            next += p.instances.len() as u32;
        }
    }
    let mut level_parts = Vec::new();
    for d in draws {
        let Some(&(level, level_root, stream)) = selected.get(d.id) else {
            continue;
        };
        closest_draws += usize::from(level == 0);
        let prototype = std::str::from_utf8(d.prototype.ok_or("tree draw prototype absent")?)?;
        let Some(p) = by_name.get(prototype) else {
            continue;
        };
        let transform = if level == 0 {
            full_tree_transform(&tree, stream, level_root, d.transform)?
        } else {
            d.transform
        };
        matched.insert(prototype.to_string());
        let tex = *diffuse
            .get(d.material)
            .ok_or("tree draw lacks diffuse map")?;
        if leaves.contains(d.material) {
            leaf_textures.insert(tex);
        }
        let name = format!(
            "trees/{}{id}",
            if leaves.contains(d.material) {
                "leaf/"
            } else {
                "bark/"
            },
            id = std::str::from_utf8(d.material)?
        );
        let key = format!("trees/{}", std::str::from_utf8(tex)?);
        bindings.insert(name.clone(), key);
        needed.insert(tex);
        // The distant sheets have no lamp mask (tree_sheet_shadowed.cg.fp),
        // and the trunks' program has no InvFoliageDensity.
        let leaf = leaves.contains(d.material);
        let (wrap, density, shift) = constants.get(d.material).copied().unwrap_or_default();
        let density = if leaf { density } else { 0. };
        tree_cards.night.insert(name.clone(), (if sheets.contains(d.material) { 0. } else { 1. }, density));
        let source = &sources[d.source];
        let mut geometry = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        geometry.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
        geometry.insert_indices(Indices::U16(d.indices));
        // treesheet VS forwards saved v3.rgb; its PS multiplies the lit diffuse
        // by that RGB. Preserve raw UNORM values (no speculative sRGB transform).
        // Saved alpha is not the PS alpha source: instance v7.w is, so keep 1.
        // Full trees carry their baked shade there (about 0.45 on trunks, 0.5
        // to 1 in crowns), which every program multiplies in the same way.
        let own_colours = if sheets.contains(d.material) { sheet_colours } else { !cards.contains(d.material) };
        if own_colours && source.colors_argb.len() != source.positions.len() {
            return Err("tree RGB count differs from vertices".into());
        }
        if own_colours {
            let colours: Vec<[f32; 4]> = source.colors_argb.iter()
                .map(|[_, r, g, b]| [*r as f32 / 255., *g as f32 / 255., *b as f32 / 255., 1.])
                .collect();
            geometry.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
        }
        if source.texcoords.is_empty() {
            return Err("tree geometry has no diffuse UV".into());
        }
        geometry.insert_attribute(Mesh::ATTRIBUTE_UV_0, source.texcoords.clone());
        if let Some(uv) = source.additional_texcoords.first() {
            geometry.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv.clone());
        }
        crate::vertex_basis::insert_normals(&mut geometry, &source.normals);
        if foliage.contains(d.material) {
            geometry.insert_attribute(Mesh::ATTRIBUTE_NORMAL, crown_normals(&source.positions, shift, Mat4::from_cols_array(&transform)));
        }
        let matrices: Vec<_> = p
            .instances
            .iter()
            .map(|instance| {
                Mat4::from_cols_array(&scene::compose(&transform, &instance.transform))
            })
            .collect();
        let lo = source
            .positions
            .iter()
            .fold(Vec3::splat(f32::INFINITY), |v, p| {
                v.min(Vec3::from_array(*p))
            });
        let hi = source
            .positions
            .iter()
            .fold(Vec3::splat(f32::NEG_INFINITY), |v, p| {
                v.max(Vec3::from_array(*p))
            });
        for matrix in &matrices {
            for i in 0..8 {
                let p = matrix.transform_point3(Vec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                ));
                world_min = world_min.min(p);
                world_max = world_max.max(p);
            }
        }
        count += matrices.len();
        triangles += geometry.indices().unwrap().len() / 3 * matrices.len();
        let part_name = format!(
                "trees/{}{id}",
                if facing.contains(d.material) {
                    "facing/"
                } else if cards.contains(d.material) {
                    "card/"
                } else if sheets.contains(d.material) {
                    "sheet/"
                } else {
                    ""
                },
                id = std::str::from_utf8(d.id)?
            );
        if !cards.contains(d.material) {
            let normal = bump.get(d.material).filter(|_| !sheets.contains(d.material) && !crate::mobile::enabled());
            needed_normals.extend(normal);
            tree_cards.trees.insert(part_name.clone(), super::tree_fog::Tree {
                kind: if sheets.contains(d.material) {
                    super::tree_fog::Kind::Sheet
                } else if facing.contains(d.material) {
                    super::tree_fog::Kind::Facing
                } else if leaf {
                    super::tree_fog::Kind::Foliage
                } else {
                    super::tree_fog::Kind::Trunk
                },
                wrap,
                density,
                normal: normal.map(|n| Ok::<_, std::str::Utf8Error>(format!("trees/{}", std::str::from_utf8(n)?))).transpose()?,
            });
        }
        if let Some(&normal) = card_normals.get(d.material) {
            tree_cards.parts.insert(part_name.clone(), (format!("trees/{}", std::str::from_utf8(normal)?), wrap, density));
            needed_normals.insert(normal);
        }
        if level == 0 && leaves.contains(d.material) && !sheets.contains(d.material) && !cards.contains(d.material) {
            tree_cards.wind.bind(&part_name, p, Mat4::from_cols_array(&transform), facing.contains(d.material));
        }
        if lod {
            let first = first_instance[prototype];
            level_parts.push((part_name.clone(), (level, (first..first + matrices.len() as u32).collect())));
        }
        parts.push(Part {
            name: part_name,
            joint: String::new(),
            material: name,
            mesh: geometry,
            matrices,
            wheel: None,
        });
    }
    for (name, entry) in level_parts {
        if car.ornament_lods.parts.contains_key(&name) || levels.parts.insert(name.clone(), entry).is_some() {
            return Err(format!("duplicate tree level draw {name}").into());
        }
    }
    if matched.len() != placements.prototypes.len() || parts.is_empty() {
        return Err("tree placement prototype lacks closest source geometry".into());
    }
    let bytes = read(&root.join(route.track_file("treestextures.pssg")))?;
    let textures = pssg::read_tree(&bytes)?;
    let names: Vec<_> = needed.into_iter().collect();
    let mut images = BTreeMap::new();
    for t in texture::read_named(&textures, &names)? {
        let key = format!("trees/{}", std::str::from_utf8(t.id)?);
        let (dds, adjusted) = if coverage && leaf_textures.contains(t.id) {
            crate::foliage_mips::prepare(&t)?
        } else {
            (t.validated_dds().0, 0)
        };
        if adjusted > 0 {
            println!(
                "foliage_mip_coverage texture={key} adjusted_levels={adjusted} base=unchanged rgb=unchanged scale_max=2"
            );
        }
        images.insert(key, dds);
    }
    let normal_names: Vec<_> = needed_normals.into_iter().collect();
    for t in texture::read_named(&textures, &normal_names)? {
        tree_cards.normals.insert(format!("trees/{}", std::str::from_utf8(t.id)?), t.validated_dds().0);
    }
    if tree_cards.parts.values().any(|(key, ..)| !tree_cards.normals.contains_key(key))
        || tree_cards.trees.values().filter_map(|t| t.normal.as_ref()).any(|key| !tree_cards.normals.contains_key(key))
    {
        return Err("tree normal map unresolved".into());
    }
    if bindings.values().any(|key| !images.contains_key(key)) {
        return Err("tree diffuse texture unresolved".into());
    }
    if bindings.keys().any(|key| car.bindings.contains_key(key))
        || images.keys().any(|key| car.textures.contains_key(key))
    {
        return Err("tree namespace already exists".into());
    }
    let sheet_draws = parts
        .iter()
        .filter(|p| p.name.starts_with("trees/sheet/"))
        .count();
    let sheet_triangles: usize = parts
        .iter()
        .filter(|p| p.name.starts_with("trees/sheet/"))
        .map(|p| p.mesh.indices().unwrap().len() / 3)
        .sum();
    println!(
        "source_tree_sheets draws={sheet_draws} triangles={sheet_triangles} expansion=cylindrical-world-up orientation=main-camera saved_rgb={sheet_colours} physics=unchanged"
    );
    println!(
        "source_trees enabled=true prototypes={} instances={} library_draws={library_draws} closest_draws={closest_draws} placed_draws={count} triangles={triangles} textures={} bounds={world_min:?}..{world_max:?} lod={} tree_attributes_missing={missing} card_parts={} card_parts_with_normal_atlas={} wind={} physics=unchanged alpha=authored-mask05 sampler=existing-repeat tree_lod_quality={lod_quality}",
        matched.len(),
        placements.total_instances,
        images.len(),
        if lod { "source-x0-x2-distance" } else { "source-x0" },
        parts.iter().filter(|p| p.name.starts_with("trees/card/")).count(),
        tree_cards.parts.len(),
        !tree_cards.wind.parts.is_empty()
    );
    car.parts.extend(parts);
    car.ornament_lods.types.extend(levels.types);
    car.ornament_lods.instances.extend(levels.instances);
    car.ornament_lods.parts.extend(levels.parts);
    car.bindings.extend(bindings);
    car.textures.extend(images);
    Ok(tree_cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 903: the engine's lighting and the larger leaves never meet on a phone.
    #[test]
    fn only_a_phone_with_the_engines_light_keeps_the_smaller_leaves() {
        assert_eq!(usual_leaf_cut(true, true), 0.5);
        assert!([(true, false), (false, true), (false, false)].iter().all(|&(engine, phone)| usual_leaf_cut(engine, phone) == 0.25));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_tree_draws_match_nested_and_unrotated_vertex_constants() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        // Main-view c36..39. The garage parent translates as well as turning,
        // so applying just its rotation a second time cannot pass this test.
        for (venue, joint, xz, translation) in [
            ("frontend/garage_01", "birch_tl02_fo", -0.1666069, [-0.7161262, 1.262177, 0.2556924]),
            ("europe/milan", "birch_tl02_fo", -0.1666069, [0., 3.979657, 0.]),
            ("usa/san_fran", "birch_sil_01_fo", 0., [0., 6.059385, -0.009335518]),
            ("usa/san_fran", "palm_tall_01_fo", 0., [-0.09516525, 8.977944, 0.1077769]),
        ] {
            let bytes = read(&Path::new(&root).join("tracks").join(venue).join("trees.pssg")).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let meshes = mesh::read_static_meshes(&tree).unwrap();
            let draws = scene::read_static_draws(&tree, &meshes).unwrap();
            let draw = draws.iter().find(|d| d.joint == joint.as_bytes()).unwrap();
            let stream = (0..tree.nodes.len())
                .find(|&i| tree.name(i) == b"RENDERSTREAMINSTANCE" && tree.string(i, b"id") == Ok(draw.id))
                .unwrap();
            let (level, root) = level_of(&tree, stream).unwrap();
            assert_eq!(level, 0);
            let m = full_tree_transform(&tree, stream, root, draw.transform).unwrap();
            assert!((m[2] - xz).abs() < 0.000002, "{venue} {joint}");
            assert!(Vec3::from_slice(&m[12..]).distance(Vec3::from_array(translation)) < 0.000002, "{venue} {joint}");
        }
    }

    #[test]
    fn tree_detail_changes_the_crossover_without_losing_close_or_distant_trees() {
        use crate::ornament_lod::{Type, level, metric};
        let at = |setting, distance: f32| {
            let mut choice = crate::graphics_options::Choice::default();
            choice.set("trees", setting).unwrap();
            let kind = Type {
                distances: quality_distances([30., 150., 940.], choice.knobs().tree_lod_quality),
                levels: 2,
                scenery: false,
                impostor: true,
                route_probe_key: None,
                reflection_group: false,
            };
            let eye = Vec3::new(-distance, 0.5, 0.5);
            level(&kind, metric(Vec3::ZERO, Vec3::ONE, eye, 1., kind.distances[2]))
        };
        // Full geometry on all settings up close. The crossover is at
        // 125 m on low/medium, 130 m on high. Far cards survive both.
        for setting in ["low", "medium", "high"] {
            assert_eq!(at(setting, 10.), 0);
            assert_eq!(at(setting, 127.), u8::from(setting != "high"));
            assert_eq!(at(setting, 200.), 1);
        }
    }

    #[test]
    fn facing_offsets_expand_in_camera_plane_after_scaled_rotated_placement() {
        let matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(1.7),
            Quat::from_rotation_y(1.2),
            Vec3::new(10., -3., 20.),
        );
        let center = Vec3::new(0.5, 4., -0.7);
        let camera = Quat::from_euler(EulerRot::YXZ, -0.8, 0.3, 0.1);
        let right = camera * Vec3::X;
        let up = camera * Vec3::Y;
        let offset = Vec2::new(-1.3, 0.8);
        let actual =
            matrix.transform_point3(expanded(center, offset, right, up, matrix.inverse(), 1.7));
        let expected = matrix.transform_point3(center) + (right * offset.x + up * offset.y) * 1.7;
        assert!(actual.distance(expected) < 0.00001);
        assert!(
            (actual - matrix.transform_point3(center))
                .dot(camera * Vec3::Z)
                .abs()
                < 0.00001
        );
    }
    #[test]
    fn atlas_view_follows_the_eye_around_the_tree_in_eighths() {
        let world = Mat4::from_translation(Vec3::new(5., 0., -3.));
        let at = |angle: f32| {
            let eye = Vec3::new(5., 2., -3.) + Vec3::new(angle.cos(), 0., angle.sin()) * 40.;
            atlas_view(world, eye)
        };
        // a = atan2(d.z, d.x): x = -4a/pi, view floor(x + 2) (mod 8) blended
        // into the next by frac(x).
        let near = |(view, weight): (u32, f32), expected: u32, w: f32| view == expected && (weight - w).abs() < 1e-3;
        assert!(near(at(0.), 2, 0.));
        assert!(near(at(std::f32::consts::FRAC_PI_8), 1, 0.5));
        assert!(near(at(-std::f32::consts::FRAC_PI_2), 4, 0.));
        assert!(near(at(std::f32::consts::PI - 0.01), 6, 0.0127));
        let views: BTreeSet<_> = (0..64).map(|i| at(i as f32 / 64. * std::f32::consts::TAU).0).collect();
        assert_eq!(views.len(), 8);
        // Continuous: the shown mixture moves less than one view between
        // neighbouring angles, also across a view boundary.
        for i in 0..512 {
            let mix = |(view, weight): (u32, f32)| view as f32 + weight;
            let (a, b) = (mix(at(i as f32 / 512. * std::f32::consts::TAU)), mix(at((i + 1) as f32 / 512. * std::f32::consts::TAU)));
            let step = (b - a).rem_euclid(8.);
            assert!(step.min(8. - step) < 0.1, "{i}: {a} -> {b}");
        }
    }
    #[test]
    fn sheet_offsets_face_each_centre_without_camera_pitch_or_roll() {
        let matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(1.7),
            Quat::from_rotation_y(1.2),
            Vec3::new(10., -3., 20.),
        );
        let center = Vec3::new(0.5, 4., -0.7);
        let world_center = matrix.transform_point3(center);
        let offset = Vec2::new(-1.3, 0.8);
        for delta in [Vec3::new(0., 10., 30.), Vec3::new(30., -5., 0.)] {
            let eye = world_center + delta;
            let actual = matrix.transform_point3(sheet_expanded(
                center,
                offset,
                eye,
                matrix,
                matrix.inverse(),
                1.7,
            ));
            let right = Vec3::Y.cross(Vec3::new(delta.x, 0., delta.z)).normalize();
            let expected = world_center + (right * offset.x + Vec3::Y * offset.y) * 1.7;
            assert!(actual.distance(expected) < 0.00001);
        }
        assert!(
            sheet_expanded(
                center,
                offset,
                world_center + Vec3::Y,
                matrix,
                matrix.inverse(),
                1.7
            )
            .is_finite()
        );
    }
    #[test]
    fn sheet_presentation_uses_the_final_replay_camera_in_the_same_frame() {
        use crate::replay::{self, frame, stream};
        let mut snapshot = frame::Snapshot {
            tick: 0,
            cars: vec![frame::Car {
                pose: frame::Pose::from_mat4(Mat4::from_translation(Vec3::new(20., 0., 30.))),
                sway: [0., 1., 0., 0.],
                velocity: Vec3::X * 10.,
                wheels: [frame::Wheel::default(); 4],
                geometry: [frame::WheelGeometry {
                    anchor: [0.; 3],
                    axis: [0., 1., 0.],
                    deformation_translation: [0.; 3],
                    deformation_orientation: Mat4::IDENTITY.to_cols_array_2d(),
                    look: Default::default(),
                }; 4],
                deformation: None,
                lost: [None; 4],
                parts: Vec::new(),
                effects: Default::default(),
                dirt: 0.,
            }],
            props: None,
            touches: Vec::new(), shots: Vec::new(),
        };
        let mut encoder = frame::Encoder::default();
        let mut stream = stream::Stream::new(stream::Limits::default(), None);
        for (number, tick) in [0, 2].into_iter().enumerate() {
            snapshot.tick = tick;
            stream.push(tick, &encoder.encode(&snapshot, number as u32));
        }
        let views = crate::camera::Views::fallback();
        let mut replay = replay::Replay::new(stream, None);
        assert!(replay.start(replay::Kind::Full, replay::Origin::PauseMenu, false, &views));
        replay.session.as_mut().unwrap().shown = Some(snapshot);
        let center = Vec3::new(0., 4., 0.);
        let offset = Vec2::new(2., 3.);
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![center.to_array()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![offset.to_array()]);
        let facing = FacingSource::from_mesh("trees/sheet/test", &mesh)
            .unwrap()
            .placed(Mat4::IDENTITY);
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default())
            .insert_resource(replay)
            .insert_resource(crate::camera::Cameras::new(views, "chase_close", None));
        let initial = Transform::from_xyz(-60., 10., -50.);
        let camera = app.world_mut().spawn((crate::ViewerCamera, initial)).id();
        let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        app.world_mut().spawn((facing, Mesh3d(handle.clone())));
        // Register the foliage first, as in production. Its explicit dependency
        // must still make it observe the replay's later camera writer.
        install(&mut app);
        app.add_systems(Update, replay::frame_camera);
        app.update();
        let camera = app.world().get::<Transform>(camera).unwrap();
        assert!(camera.translation.distance(initial.translation) > 1.);
        // POSITION, then UV_1: the first 12 bytes are the faced point.
        let bytes = app.world().resource::<MeshStream>().queued(handle.id()).unwrap();
        assert_eq!(bytes.len(), 12 + 8);
        let point: Vec<f32> = bytes[..12]
            .chunks(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let delta = Vec3::from_slice(&point) - center;
        let toward = (camera.translation - center).with_y(0.).normalize();
        assert!(delta.with_y(0.).dot(toward).abs() < 0.00001);
        assert!((delta.y - offset.y).abs() < 0.00001);
        assert!((delta.with_y(0.).length() - offset.x).abs() < 0.00001);
    }
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_donington_closest_forest_is_bound_without_billboard_duplicates() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let mut car = Car {
            parts: Vec::new(),
            textures: BTreeMap::new(),
            bindings: BTreeMap::new(),
            decal_materials: Default::default(),
            object_glass_materials: Default::default(),
            object_two_sided_materials: Default::default(),
            object_reversed_csm_materials: Default::default(),
            object_opaque_csm_materials: Default::default(),
            no_env_pass_materials: Default::default(),
            mapped_ornaments: Default::default(),
            garage_surfaces: Default::default(),
            object_emissive_materials: Default::default(),
            object_laser_materials: Default::default(),
            emissive_time: 0.,
            center: Vec3::ZERO,
            radius: 1.,
            track: true,
            liveries: Vec::new(),
            low_lods: Vec::new(),
            ornament_lods: Default::default(),
            reflections: Default::default(),
            piece_skins: Default::default(),
            lamp_associations: Default::default(),
        };
        let graphics = crate::graphics::Settings {
            foliage_coverage: false,
            tree_sheet_colours: true,
            ..Default::default()
        };
        let tree_cards = append(Path::new(&root), &Route::default(), &mut car, &graphics).unwrap();
        // Full trees keep their baked shade and know their program (tree_fog.rs).
        for part in car.parts.iter().filter(|p| !p.name.starts_with("trees/card/")) {
            let tree = &tree_cards.trees[&part.name];
            assert!(part.mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some(), "{} lost its shade", part.name);
            assert_eq!(tree.kind == crate::tree_fog::Kind::Sheet, tree.normal.is_none(), "{}", part.name);
        }
        assert!(tree_cards.light.is_some());
        // Cards with a normal atlas get the original's card lighting (tree_cards.rs).
        assert!(tree_cards.parts.keys().all(|name| name.starts_with("trees/card/")));
        assert!(tree_cards.parts.values().all(|(key, ..)| tree_cards.normals.contains_key(key)));
        println!("donington card parts with normal atlas: {}", tree_cards.parts.len());
        // 21 closest (`_x0`) draws and the six species' `_x2` impostor cards.
        assert_eq!(car.parts.len(), 27);
        let cards = car.parts.iter().filter(|p| p.name.starts_with("trees/card/")).count();
        assert_eq!(cards, 6);
        let facing: Vec<_> = car
            .parts
            .iter()
            .filter_map(|p| FacingSource::from_mesh(&p.name, &p.mesh))
            .collect();
        assert_eq!(facing.len(), 7 + cards);
        assert_eq!(facing.iter().filter(|f| f.cylindrical).count(), 3 + cards);
        assert_eq!(facing.iter().filter(|f| f.atlas.is_some()).count(), cards);
        // Every part is a level of one species' instances (ornament_lod).
        let levels = &car.ornament_lods;
        assert_eq!(levels.types.len(), 9);
        assert_eq!(levels.types.iter().filter(|t| t.levels == 2).count(), 6);
        assert_eq!(levels.instances.len(), 646);
        assert!(car.parts.iter().all(|p| levels.parts.get(&p.name).is_some_and(|(level, instances)| {
            *level == u8::from(p.name.starts_with("trees/card/")) && instances.len() == p.matrices.len()
        })));
        for part in car
            .parts
            .iter()
            .filter(|p| p.name.starts_with("trees/sheet/"))
        {
            let source = FacingSource::from_mesh(&part.name, &part.mesh).unwrap();
            assert!(source.cylindrical);
            let Some(VertexAttributeValues::Float32x4(colours)) = part.mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
                panic!("saved treesheet gradient absent")
            };
            assert_eq!(colours.len(), source.centers.len());
            assert!(colours.iter().all(|c| c[3] == 1. && c[0] == c[1] && c[1] == c[2]));
            let levels: BTreeSet<_> = colours.iter().map(|c| (c[0] * 255.).round() as u8).collect();
            assert_eq!(levels, BTreeSet::from([139, 201]));
            let points: Vec<_> = source
                .centers
                .iter()
                .zip(&source.offsets)
                .map(|(p, uv)| {
                    sheet_expanded(
                        Vec3::from_array(*p),
                        Vec2::from_array(*uv),
                        Vec3::new(-429., -12., -262.),
                        Mat4::IDENTITY,
                        Mat4::IDENTITY,
                        1.,
                    )
                })
                .collect();
            let Indices::U16(indices) = part.mesh.indices().unwrap() else {
                panic!("expected source indices")
            };
            let mut expanded_triangles = 0;
            for triangle in indices.as_chunks::<3>().0 {
                let raw = triangle.map(|i| Vec3::from_array(source.centers[i as usize]));
                assert!((raw[1] - raw[0]).cross(raw[2] - raw[0]).length_squared() < 1e-10);
                let p = triangle.map(|i| points[i as usize]);
                expanded_triangles +=
                    usize::from((p[1] - p[0]).cross(p[2] - p[0]).length_squared() > 1e-6);
            }
            assert_eq!(expanded_triangles, indices.len() / 3);
            assert!(source.radius() > 1.);
        }
        for part in car
            .parts
            .iter()
            .filter(|p| p.name.starts_with("trees/facing/"))
        {
            for matrix in &part.matrices {
                let axes = [
                    matrix.x_axis.truncate(),
                    matrix.y_axis.truncate(),
                    matrix.z_axis.truncate(),
                ];
                let scales = axes.map(|a| a.length());
                assert!(
                    scales[0] > 0.
                        && (scales[0] - scales[1]).abs() < 0.001
                        && (scales[0] - scales[2]).abs() < 0.001
                );
                assert!(axes[0].dot(axes[1]).abs() < 0.001 && axes[0].dot(axes[2]).abs() < 0.001);
            }
        }
        assert!(
            facing
                .iter()
                .all(|f| f.radius() > 0.1 && f.centers.len() == f.offsets.len())
        );
        assert!(
            car.parts
                .iter()
                .all(|p| !p.matrices.is_empty() && p.wheel.is_none())
        );
        assert!(
            car.parts
                .iter()
                .all(|p| p.matrices.iter().all(|m| m.is_finite()))
        );
        assert!(
            car.bindings
                .values()
                .all(|key| car.textures.contains_key(key))
        );
        let types = car.ornament_lods.types.len();
        assert!(append(Path::new(&root), &Route::default(), &mut car, &graphics).is_err());
        assert_eq!(car.parts.len(), 27);
        assert_eq!(car.ornament_lods.types.len(), types);
    }
}

/// Whether a tree's sun shadow comes from its impostor card alone. The
/// original does so: with the world cascades' code 0x401 the level selector
/// (0x972500) picks the card at any distance, and the full tree is submitted
/// for code 0x400 only (0x970BE0). Here the whole tree casts, on purpose: the
/// owner finds that shadow more realistic (row 252). `GRID_TREE_SHADOWS=card`
/// shows the original's for review.
pub(crate) fn card_shadows() -> bool {
    static CARDS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CARDS.get_or_init(|| {
        super::ornament_lod::enabled() && crate::dev::var("GRID_TREE_SHADOWS").as_deref() == Ok("card")
    })
}

/// Whether a tree part casts a sun shadow: with [`card_shadows`] the cards,
/// otherwise every part but the sheets. The tree setup 0x970C40 binds
/// `treesheet_foliage(.fx)` and `treesheet_trunk(.fx)` to the shaderpack's
/// `tree_sheet(_shadowed)`, whose only passes are the colour pass (mask 1)
/// and velocity/depth (mask 2); every other tree group (`tree_foliage`,
/// `tree_facing`, `tree_trunk`, their `_x1` forms, `tree_lowlod`) has the
/// `vpShadow` / `csm_depth_opaque` pass (mask 4). So the distant tree sheets
/// cast nothing in the original. Cast from here, their tall camera-facing
/// strips threw hard vertical bands over the canopies in front of them
/// (Le Mans, Spa; docs/SOURCE_VEGETATION.md "Sheets cast no shadow").
pub fn casts_sun_shadow(part_name: &str) -> bool {
    casts(part_name, card_shadows())
}

fn casts(part_name: &str, cards: bool) -> bool {
    if cards {
        !part_name.starts_with("trees/") || part_name.starts_with("trees/card/")
    } else {
        !part_name.starts_with("trees/sheet/")
    }
}

/// Whether a tree part is drawn in the original's environment maps. Every
/// env-map pass is built by 0x5C1880 (`env_map_pass_ctor`: the cars' "env
/// map" and "far map", and the static and water probes of 0x5FBA30), which
/// draws the shader passes of mask 0x10 only. In shaderpack.pssg the tree
/// groups `tree_facing`, `tree_foliage`, `tree_trunk` (and their `_x1` and
/// `_shadowed` forms) have masks 1, 2 and 4, `tree_sheet` 1 and 2; only
/// `tree_lowlod` (the `_x2` impostor cards) has a mask-0x10 pass
/// (`tree_lowlod.cg.vp`, `tree_lowlod.cg.fp_envmap`). So a reflection holds
/// a tree's impostor card, faced to that pass's own eye, and no full tree,
/// facing quad or distant sheet [O pass table; that a group without the
/// mask draws nothing there is inferred, as for [`casts_sun_shadow`]]
/// (docs/SOURCE_VEGETATION.md "Trees in reflections").
pub fn has_env_pass(part_name: &str) -> bool {
    !part_name.starts_with("trees/") || part_name.starts_with("trees/card/")
}

/// A tree part with no env-map pass ([`has_env_pass`]): no reflection view
/// draws it.
#[derive(Component)]
pub struct NoEnvPass;

/// Whether reflections follow [`has_env_pass`]; `GRID_DIAGNOSTIC_ENV_TREES=legacy`
/// draws every tree part there, faced to the main camera (before L39).
pub fn env_pass_rule() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_ENV_TREES").as_deref() != Ok("legacy")
}

/// Source-facing foliage stores repeated centres and signed offsets in UV1.
/// The zero-wind original VS expands those offsets along inverse-view X/Y,
/// after applying the source instance scale, in every pass: in the sun's
/// shadow pass they face the sun, in an env-map pass a card faces the cube
/// centre. This CPU adaptation faces the drawn mesh to the main camera; each
/// placement's sun shadow comes from a twin faced to the sun ([`ShadowTwin`],
/// row 122), and the probes draw cards from twins faced to their centres
/// ([`eye_faced`]).
#[derive(Clone)]
pub struct FacingSource {
    wind: Option<wind::Draw>,
    cylindrical: bool,
    /// [`casts_sun_shadow`]: a sheet has no shadow twin.
    casts: bool,
    /// Impostor cards: each vertex's UV0 in the atlas's first view; the
    /// view shown is chosen per placement each frame.
    atlas: Option<Vec<[f32; 2]>>,
    centers: Vec<[f32; 3]>,
    offsets: Vec<[f32; 2]>,
    /// The mesh's packed vertex buffer; presentation rewrites only POSITION
    /// and NORMAL in it (mesh_stream, F392).
    packed: std::sync::Arc<Vec<u8>>,
    layout: VertexLayout,
}
impl FacingSource {
    #[cfg(test)]
    pub fn from_mesh(name: &str, mesh: &Mesh) -> Option<Self> {
        Self::from_draw(name, mesh, None)
    }

    pub(crate) fn from_draw(name: &str, mesh: &Mesh, wind: Option<wind::Draw>) -> Option<Self> {
        let card = name.starts_with("trees/card/");
        let cylindrical = card || name.starts_with("trees/sheet/");
        let ordinary = wind.is_some_and(|d| d.mesh);
        if !ordinary && !cylindrical && !name.starts_with("trees/facing/") {
            return None;
        }
        let atlas = if card {
            let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
                return None;
            };
            Some(uvs.clone())
        } else {
            None
        };
        let Some(VertexAttributeValues::Float32x3(centers)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return None;
        };
        let offsets = if ordinary {
            vec![[0.; 2]; centers.len()]
        } else if let Some(VertexAttributeValues::Float32x2(offsets)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) {
            offsets.clone()
        } else {
            return None;
        };
        assert_eq!(centers.len(), offsets.len(), "validated foliage streams");
        Some(Self {
            wind,
            cylindrical,
            casts: casts_sun_shadow(name),
            atlas,
            centers: centers.clone(),
            offsets,
            packed: std::sync::Arc::new(mesh.create_packed_vertex_buffer_data()),
            layout: VertexLayout::of(mesh),
        })
    }
    pub fn radius(&self) -> f32 {
        self.offsets
            .iter()
            .map(|v| Vec2::from_array(*v).length())
            .fold(0., f32::max)
    }
    #[cfg(test)]
    pub fn placed(&self, matrix: Mat4) -> Facing {
        self.placed_at(matrix, 0)
    }
    pub(crate) fn placed_at(&self, matrix: Mat4, index: usize) -> Facing {
        let inverse = matrix.inverse();
        // Original zero-wind facing VS uses a radial local normal, not the
        // intentionally nonfinite saved NORMAL stream of collapsed quads.
        // Neither normal depends on the camera, so it is written once here.
        let mut vertices = self.packed.to_vec();
        if !self.wind.is_some_and(|d| d.mesh) && let Some(at) = self.layout.offset(Mesh::ATTRIBUTE_NORMAL) {
            for (i, p) in self.centers.iter().enumerate() {
                let normal = (if self.cylindrical {
                    inverse.transform_vector3(Vec3::Y)
                } else {
                    Vec3::from_array(*p)
                })
                .try_normalize()
                .unwrap_or(Vec3::Y);
                put(&mut vertices, i * self.layout.stride + at, normal.to_array());
            }
        }
        Facing {
            plant: self.wind.map(|d| d.first + index),
            source: self.clone(),
            world: matrix,
            inverse,
            scale: matrix.x_axis.truncate().length(),
            vertices,
        }
    }
}
#[derive(Component)]
pub struct Facing {
    plant: Option<usize>,
    source: FacingSource,
    world: Mat4,
    inverse: Mat4,
    scale: f32,
    /// Packed vertex buffer with this placement's normals.
    vertices: Vec<u8>,
}
impl Facing {
    /// An impostor card (`tree_lowlod`), the only tree drawn in reflections.
    pub(crate) fn is_card(&self) -> bool {
        self.source.atlas.is_some()
    }
}
fn expanded(center: Vec3, offset: Vec2, right: Vec3, up: Vec3, inverse: Mat4, scale: f32) -> Vec3 {
    center + inverse.transform_vector3((right * offset.x + up * offset.y) * scale)
}
// Original treesheet VS faces each centre about world Y, unlike the
// spherical inverse-view X/Y offsets used by the nearer facing foliage.
fn sheet_expanded(
    center: Vec3,
    offset: Vec2,
    eye: Vec3,
    world: Mat4,
    inverse: Mat4,
    scale: f32,
) -> Vec3 {
    let world_center = world.transform_point3(center);
    let toward_eye = Vec3::new(eye.x - world_center.x, 0., eye.z - world_center.z);
    let right = Vec3::Y.cross(toward_eye).try_normalize().unwrap_or(Vec3::X);
    expanded(center, offset, right, Vec3::Y, inverse, scale)
}
/// The atlas views of an impostor card (`tree_lowlod` VS): with `d` towards
/// the eye, `a = atan2(d . v6, d . v4)` and `x = -4a/pi`, the original shows
/// view `ceil(x) + 1` (modulo 8, by the sampler's wrap) blended into the next
/// by `frac(x)`: here view `floor(x + 2)` and the weight of the next one.
/// `v4`/`v6` taken as the tree's X and Z axes [I].
fn atlas_view(world: Mat4, eye: Vec3) -> (u32, f32) {
    let d = (eye - world.w_axis.truncate()).normalize_or_zero();
    let (v4, v6) = (world.x_axis.truncate().normalize_or_zero(), world.z_axis.truncate().normalize_or_zero());
    let p = -4. * d.dot(v6).atan2(d.dot(v4)) / std::f32::consts::PI + 2.;
    ((p.floor() as i32).rem_euclid(8) as u32, p - p.floor())
}
fn blend_views() -> bool {
    static BLEND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BLEND.get_or_init(|| crate::dev::var("GRID_CARD_BLEND").map_or(true, |v| v != "0"))
}
/// The sun-facing shadow twin of a facing placement (row 122). The drawn mesh
/// turns to the main camera every frame; cast from that, a tree's shadow
/// turned with the camera and nearly vanished when the cards stood edge-on
/// to the sun. The original's facing shaders face each pass's own view, so
/// in the shadow pass the quads, sheets and impostor views face the sun. The
/// twin is that mesh: expanded along the sun's right/up (sheets and cards:
/// about world Y towards the sun; cards: the atlas view seen from the sun),
/// rewritten only when the sun turns. It is on `car_batch::shadow_layer()`,
/// which only the sun takes (Bevy's shadow queue also drops a mesh whose
/// layers the light does not see); [`swap_shadow_twins`] then makes each
/// cascade list hold the twin exactly where it holds the part, so the twin
/// casts when and where the part would (level, fade, cull).
#[derive(Component)]
pub(crate) struct ShadowTwin {
    pub entity: Entity,
    pub mesh: Handle<Mesh>,
}

#[derive(Component)]
pub(crate) struct TwinOf;

/// The sun's right, up and forward (the direction its light travels).
fn sun_basis(light: &GlobalTransform) -> (Vec3, Vec3, Vec3) {
    (light.right().as_vec3(), light.up().as_vec3(), light.forward().as_vec3())
}

/// `mesh` (the placement's source asset) with its quads faced to the sun.
pub(crate) fn sun_faced(facing: &Facing, mesh: &Mesh, right: Vec3, up: Vec3, forward: Vec3) -> Mesh {
    if facing.is_card() && card_shadows() {
        return shadow_card(facing, mesh, -forward);
    }
    // An eye far up the light: the view the shadow pass has of the tree.
    let eye = facing.world.w_axis.truncate() - forward * 1e4;
    faced(facing, mesh, eye, right, up)
}

/// The card as the original casts it (`tree_lowlod.cg.vpShadow`): across the
/// sun about the tree's up axis, its width the length of `up x toward`, so a
/// high sun draws it narrower, and always the atlas's first view.
/// AUTHORED: `toward`, the way to the sun, is the same for every tree; the
/// original takes it from the cascade camera's place.
fn shadow_card(facing: &Facing, mesh: &Mesh, toward: Vec3) -> Mesh {
    let source = &facing.source;
    let mut mesh = mesh.clone();
    let right = Vec3::Y.cross(toward.normalize_or_zero());
    let positions: Vec<[f32; 3]> = source
        .centers
        .iter()
        .zip(&source.offsets)
        .map(|(p, uv)| {
            expanded(Vec3::from_array(*p), Vec2::from_array(*uv), right, Vec3::Y, facing.inverse, facing.scale).to_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    if let Some(atlas) = &source.atlas {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, atlas.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.; 2]; atlas.len()]);
    }
    mesh
}

/// `mesh` (the placement's source asset) faced to a view at `eye` looking at
/// the placement: the view a probe face centred on `eye` has of it.
pub(crate) fn eye_faced(facing: &Facing, mesh: &Mesh, eye: Vec3) -> Mesh {
    let forward = (facing.world.w_axis.truncate() - eye).try_normalize().unwrap_or(Vec3::NEG_Z);
    let right = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    faced(facing, mesh, eye, right, right.cross(forward))
}

fn faced(facing: &Facing, mesh: &Mesh, eye: Vec3, right: Vec3, up: Vec3) -> Mesh {
    let source = &facing.source;
    let mut mesh = mesh.clone();
    let positions: Vec<[f32; 3]> = source
        .centers
        .iter()
        .zip(&source.offsets)
        .map(|(p, uv)| {
            let (p, uv) = (Vec3::from_array(*p), Vec2::from_array(*uv));
            if source.cylindrical {
                sheet_expanded(p, uv, eye, facing.world, facing.inverse, facing.scale)
            } else {
                expanded(p, uv, right, up, facing.inverse, facing.scale)
            }
            .to_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    if let Some(atlas) = &source.atlas {
        let (view, weight) = atlas_view(facing.world, eye);
        let shift = view as f32 / 8.;
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, atlas.iter().map(|uv| [uv[0] + shift, uv[1]]).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[weight, 0.]; atlas.len()]);
    }
    mesh
}

// The camera can reveal an old caster many frames after the sun turns.
// Keep it dirty until it enters a final cascade, even if the light stops.
#[derive(Resource, Default)]
struct PendingShadows {
    basis: (Vec3, Vec3, Vec3),
    parts: bevy::ecs::entity::EntityHashMap<Entity>,
}

pub(super) fn install_shadow_stream(app: &mut App) {
    app.init_resource::<PendingShadows>().add_systems(
        PostUpdate,
        stream_shadow_twins
            .after(bevy::light::SimulationLightSystems::CheckLightVisibility)
            .after(swap_shadow_twins)
            .after(super::shadow_cull::cull),
    );
}

fn stream_shadow_twins(
    mut pending: ResMut<PendingShadows>,
    lights: Query<&bevy::camera::visibility::CascadesVisibleEntities>,
    parts: Query<(&Facing, &Mesh3d, &ShadowTwin)>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Res<MeshStream>,
) {
    if pending.parts.is_empty() {
        return;
    }
    let (right, up, forward) = pending.basis;
    for entity in lights.iter()
        .flat_map(|light| light.entities.values())
        .flatten()
        .flat_map(|list| &list.entities)
    {
        let Some(&part) = pending.parts.get(entity) else { continue };
        let Ok((facing, source, twin)) = parts.get(part) else { continue };
        if twin.entity != *entity {
            continue;
        }
        let Some(source) = meshes.get(&source.0) else { continue };
        // Same immutable topology and layout as the initial sun_faced mesh.
        // Visibility is resolved after asset events. Stream this frame's bytes
        // directly, retaining the CPU copy for a later slab rebuild.
        let new = sun_faced(facing, source, right, up, forward);
        let Some(target) = meshes.get_mut_untracked(&twin.mesh) else { continue };
        stream.write(twin.mesh.id(), |bytes| {
            crate::mesh_stream::pack_vertices(&new, 0..new.count_vertices(), bytes);
        });
        *target = new;
        pending.parts.remove(entity);
    }
}

/// Spawns each facing placement's [`ShadowTwin`] and re-faces every twin when
/// the sun turns.
#[allow(clippy::type_complexity)]
fn shadow_twins(
    mut commands: Commands,
    parts: Query<(
        Entity,
        &Facing,
        &Mesh3d,
        &Transform,
        Option<&bevy::camera::primitives::Aabb>,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<super::tree_cards::CardMaterial>>,
        Option<&crate::mapped_ornament::ShadowBase>,
        Option<&ShadowTwin>,
    )>,
    suns: Query<(&DirectionalLight, &GlobalTransform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut faced: Local<Option<Vec3>>,
    mut pending: Option<ResMut<PendingShadows>>,
    unpaired: Query<&Facing, (
        Without<ShadowTwin>,
        With<Mesh3d>,
        Or<(
            With<MeshMaterial3d<StandardMaterial>>,
            With<MeshMaterial3d<super::tree_cards::CardMaterial>>,
            With<crate::mapped_ornament::ShadowBase>,
        )>,
    )>,
) {
    let Some((_, sun)) = suns.iter().find(|(l, _)| l.shadow_maps_enabled) else {
        return;
    };
    let (right, up, forward) = sun_basis(sun);
    let turned = faced.is_none_or(|f| f.dot(forward) < 0.99999);
    *faced = Some(forward);
    // After initial placement the matching archetypes usually contain
    // only non-casting sheets. Keep retrying late meshes and materials.
    if !turned && !unpaired.iter().any(|f| f.source.casts) {
        return;
    }
    if turned && let Some(pending) = pending.as_deref_mut() {
        pending.parts.clear();
        pending.basis = (right, up, forward);
    }
    for (part, facing, mesh, transform, aabb, standard, card, plain, twin) in &parts {
        if !facing.source.casts {
            continue;
        }
        match twin {
            Some(twin) if turned => {
                if let Some(pending) = pending.as_deref_mut() {
                    pending.parts.insert(twin.entity, part);
                    continue;
                }
                if let Some(source) = meshes.get(&mesh.0) {
                    let faced = sun_faced(facing, source, right, up, forward);
                    let _ = meshes.insert(&twin.mesh, faced);
                }
            }
            Some(_) => {}
            None => {
                let plain = plain.map(|base| MeshMaterial3d(base.0.clone()));
                let standard = standard.or(plain.as_ref());
                if standard.is_none() && card.is_none() {
                    continue;
                }
                let Some(faced) = meshes.get(&mesh.0).map(|source| sun_faced(facing, source, right, up, forward)) else {
                    continue;
                };
                let handle = meshes.add(faced);
                let Some(id) = spawn_twin(
                    &mut commands,
                    ("shadow twin", super::car_batch::shadow_layer()),
                    handle.clone(),
                    (transform, aabb),
                    (standard, card),
                ) else {
                    continue;
                };
                commands.entity(part).insert(ShadowTwin { entity: id, mesh: handle });
            }
        }
    }
}

/// A twin of a facing part: `mesh` drawn with the part's transform, bounds
/// and material on `layers` (shadow twins, probe card twins). `None` when the
/// part has neither material.
pub(crate) fn spawn_twin(
    commands: &mut Commands,
    (name, layers): (&'static str, bevy::camera::visibility::RenderLayers),
    mesh: Handle<Mesh>,
    (transform, aabb): (&Transform, Option<&bevy::camera::primitives::Aabb>),
    (standard, card): (
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<super::tree_cards::CardMaterial>>,
    ),
) -> Option<Entity> {
    if standard.is_none() && card.is_none() {
        return None;
    }
    let mut entity = commands.spawn((
        Name::new(name),
        TwinOf,
        Mesh3d(mesh),
        *transform,
        GlobalTransform::from(*transform),
        bevy::camera::visibility::NoAutoAabb,
        layers,
    ));
    if let Some(aabb) = aabb {
        entity.insert(*aabb);
    }
    match (standard, card) {
        (Some(m), _) => entity.insert(m.clone()),
        (None, Some(m)) => entity.insert(m.clone()),
        _ => unreachable!(),
    };
    Some(entity.id())
}

/// In every sun cascade list a facing placement's twin casts in its place,
/// and only there: a part is replaced by its twin, and a twin Bevy's light
/// check took by itself is dropped (after that check, before the port's
/// cull). The twin is marked visible so the render world extracts it.
pub(crate) fn swap_shadow_twins(
    mut lights: Query<&mut bevy::camera::visibility::CascadesVisibleEntities>,
    twins: Query<&ShadowTwin>,
    mut seen: Query<&mut ViewVisibility, With<TwinOf>>,
) {
    for mut visible in &mut lights {
        for lists in visible.entities.values_mut() {
            for list in lists.iter_mut() {
                list.entities.retain_mut(|entity| {
                    if seen.contains(*entity) {
                        return false;
                    }
                    if let Ok(twin) = twins.get(*entity) {
                        *entity = twin.entity;
                        if let Ok(mut view) = seen.get_mut(twin.entity) {
                            bevy::camera::visibility::SetViewVisibility::set_visible(&mut view);
                        }
                    }
                    true
                });
            }
        }
    }
}

pub fn install(app: &mut App) {
    visibility_census::install(app);
    gpu_facing::install(app);
    app.add_systems(Update, wind::update
        .run_if(resource_exists::<wind::Forest>)
        .run_if(resource_exists::<crate::route_cloth_live::ActiveWind>)
        .after(crate::route_cloth_live::update_wakes)
        .after(super::drive_present)
        .after(super::replay::frame_camera)
        .before(present));
    app.add_systems(Update, shadow_twins).add_systems(
        PostUpdate,
        swap_shadow_twins
            .run_if(|| !super::sun_lists::enabled())
            .after(bevy::light::SimulationLightSystems::CheckLightVisibility)
            .before(super::shadow_cull::cull),
    );
    app.init_resource::<MeshStream>().add_systems(
        Update,
        present
            .after(super::drive_present)
            .after(super::replay::frame_camera),
    );
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FacingKey {
    Sphere([u32; 6]),
    Cylinder([u32; 2]),
}
fn facing_keys(right: Vec3, up: Vec3, eye: Vec3) -> [Option<FacingKey>; 2] {
    let sphere = [right.x, right.y, right.z, up.x, up.y, up.z];
    let cylinder = [eye.x, eye.z];
    [
        sphere.iter().all(|v| v.is_finite()).then(|| FacingKey::Sphere(sphere.map(f32::to_bits))),
        cylinder.iter().all(|v| v.is_finite()).then(|| FacingKey::Cylinder(cylinder.map(f32::to_bits))),
    ]
}
#[derive(Debug, PartialEq, Eq)]
enum FacingGate { Cold, ChangedComponent, ChangedMesh, ChangedKey, Equal, Nonfinite }
fn facing_gate(previous: Option<&FacingSeen>, frame: u32, component_changed: bool,
    mesh: bevy::asset::AssetId<Mesh>, key: Option<FacingKey>) -> FacingGate {
    let Some(key) = key else { return FacingGate::Nonfinite; };
    let Some(previous) = previous else { return FacingGate::Cold; };
    if previous.frame.checked_add(1) != Some(frame) { FacingGate::Cold }
    else if component_changed { FacingGate::ChangedComponent }
    else if previous.mesh != mesh { FacingGate::ChangedMesh }
    else if previous.key != key { FacingGate::ChangedKey }
    else { FacingGate::Equal }
}
fn facing_census_config(value: &str) -> Option<(bool, u32)> {
    let (mode, frames) = value.split_once(':')?;
    let keys = match mode { "timing" => false, "keys" => true, _ => return None };
    let budget: u32 = frames.parse().ok()?;
    (1..=3600).contains(&budget).then_some((keys, budget))
}
#[derive(Default, Debug)]
struct FacingCounts {
    instances: u64,
    vertices: u64,
    bytes: u64,
    equal_keys: u64,
    equal_vertices: u64,
    cold: u64,
    changed_component: u64,
    changed_mesh: u64,
    changed_key: u64,
    nonfinite: u64,
    untracked: u64,
}
struct FacingSeen {
    key: FacingKey,
    mesh: bevy::asset::AssetId<Mesh>,
    frame: u32,
}
struct FacingCensusRun {
    keys: bool,
    budget: u32,
    frames: u32,
    no_camera: u32,
    no_position: u64,
    ns: u128,
    max_ns: u128,
    counts: [FacingCounts; 2],
    seen: BTreeMap<Entity, FacingSeen>,
}
#[derive(Default)]
struct FacingCensus(Option<FacingCensusRun>);
impl FacingCensus {
    fn from_env() -> Self {
        let Ok(value) = crate::dev::var("GRID_FACING_CENSUS") else {
            return Self::default();
        };
        let Some((keys, budget)) = facing_census_config(&value) else {
            eprintln!("facing_census disabled=invalid_config expected=timing:N_or_keys:N budget=1..3600");
            return Self::default();
        };
        Self::configured(keys, budget)
    }
    fn configured(keys: bool, budget: u32) -> Self {
        println!("facing_census version=1 enabled=true keys={keys} budget={budget} cap=16384");
        Self(Some(FacingCensusRun {
            keys, budget, frames: 0, no_camera: 0, no_position: 0,
            ns: 0, max_ns: 0, counts: Default::default(), seen: BTreeMap::new(),
        }))
    }
    fn begin(&mut self) -> Option<std::time::Instant> {
        let run = self.0.as_mut()?;
        if run.frames == run.budget { return None; }
        run.frames += 1;
        Some(std::time::Instant::now())
    }
    fn keys_active(&self) -> bool {
        self.0.as_ref().is_some_and(|r| r.keys && r.frames <= r.budget && r.frames > 0)
    }
    fn observe(&mut self, entity: Entity, facing: &Ref<Facing>, mesh: bevy::asset::AssetId<Mesh>,
        keys: [Option<FacingKey>; 2]) {
        let Some(r) = self.0.as_mut() else { return; };
        let index = usize::from(facing.source.cylindrical);
        let c = &mut r.counts[index];
        c.instances += 1;
        let vertices = facing.source.centers.len().min(facing.source.offsets.len()) as u64;
        c.vertices += vertices;
        c.bytes += facing.vertices.len() as u64;
        let key = keys[index];
        match facing_gate(r.seen.get(&entity), r.frames, facing.is_changed(), mesh, key) {
            FacingGate::Cold => c.cold += 1,
            FacingGate::ChangedComponent => c.changed_component += 1,
            FacingGate::ChangedMesh => c.changed_mesh += 1,
            FacingGate::ChangedKey => c.changed_key += 1,
            FacingGate::Equal => { c.equal_keys += 1; c.equal_vertices += vertices; }
            FacingGate::Nonfinite => { c.nonfinite += 1; }
        }
        let Some(key) = key else { r.seen.remove(&entity); return; };
        if r.seen.len() < 16384 || r.seen.contains_key(&entity) {
            r.seen.insert(entity, FacingSeen { key, mesh, frame: r.frames });
        } else { c.untracked += 1; }
    }
    fn finish(&mut self, start: Option<std::time::Instant>, camera: bool) {
        let Some(start) = start else { return; };
        // Stop before reporting; this is the inclusive present CPU span, not GPU/FPS.
        let elapsed = start.elapsed().as_nanos();
        let r = self.0.as_mut().unwrap();
        r.ns += elapsed;
        r.max_ns = r.max_ns.max(elapsed);
        r.no_camera += u32::from(!camera);
        if r.frames == 240 || r.frames.is_multiple_of(600) || r.frames == r.budget {
            println!("facing_census version=1 frames={} budget_exhausted={} keys={} present_work_ns={} max_work_ns={} no_camera={} no_position={} tracked={} sphere={:?} cylinder={:?}",
                r.frames, r.frames == r.budget, r.keys, r.ns, r.max_ns,
                r.no_camera, r.no_position, r.seen.len(), r.counts[0], r.counts[1]);
        }
        if r.frames == r.budget { self.0 = None; }
    }
}

#[cfg(test)]
pub(crate) mod census_tests {
    use super::*;

    fn mesh() -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 1., 0.]]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[1., 2.]]);
        mesh
    }
    fn facing() -> Facing {
        FacingSource::from_mesh("trees/facing/census", &mesh()).unwrap().placed(Mat4::IDENTITY)
    }
    /// One facing quad around (0, 5, 0): four corners at that centre with
    /// signed unit offsets in UV1.
    fn quad() -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 5., 0.]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]);
        mesh
    }

    /// [`quad`] as an impostor card: UV0 in the atlas's first view.
    pub(crate) fn card_quad() -> Mesh {
        let mut mesh = quad();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 1.], [0.125, 1.], [0.125, 0.], [0., 0.]]);
        mesh
    }

    #[test]
    fn reflections_draw_only_the_impostor_cards() {
        // Only tree_lowlod has a mask-0x10 (env map) pass in the shaderpack.
        assert!(has_env_pass("trees/card/tree01_x2"));
        for name in ["trees/facing/tree01", "trees/sheet/distant_tree02", "trees/leaf/maple", "trees/bark/maple", "trees/trunk01"] {
            assert!(!has_env_pass(name), "{name}");
        }
        assert!(has_env_pass("track/wall01"));
    }

    #[test]
    fn eye_faced_cards_turn_to_the_probe_centre() {
        let source = card_quad();
        let world = Mat4::from_rotation_y(0.4);
        let facing = FacingSource::from_mesh("trees/card/twin", &source).unwrap().placed(world);
        for eye in [Vec3::new(300., 2., 0.), Vec3::new(-40., 30., 250.), Vec3::new(5., -1., -600.)] {
            let faced = eye_faced(&facing, &source, eye);
            let Some(VertexAttributeValues::Float32x3(corners)) = faced.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!("positions");
            };
            // About world Y towards the eye: every corner in the vertical
            // plane through the centre across the horizontal eye direction.
            let toward = Vec3::new(eye.x, 0., eye.z).normalize();
            for p in corners {
                let d = world.transform_point3(Vec3::from_array(*p)) - world.transform_point3(Vec3::new(0., 5., 0.));
                assert!(d.dot(toward).abs() < 1e-3, "corner {p:?} not across {eye}");
            }
            // The atlas view is the one seen from the eye.
            let (view, weight) = atlas_view(world, eye);
            let Some(VertexAttributeValues::Float32x2(uv)) = faced.attribute(Mesh::ATTRIBUTE_UV_0) else {
                panic!("uv0");
            };
            assert!((uv[0][0] - view as f32 / 8.).abs() < 1e-6, "{eye}");
            let Some(VertexAttributeValues::Float32x2(blend)) = faced.attribute(Mesh::ATTRIBUTE_UV_1) else {
                panic!("uv1");
            };
            assert_eq!(blend[0], [weight, 0.]);
        }
    }

    #[test]
    fn tree_sheets_cast_no_sun_shadow() {
        // tree_sheet(_shadowed) has no shadow pass in the shaderpack.
        for cards in [false, true] {
            assert!(!casts("trees/sheet/distant_tree02", cards));
            assert!(casts("trees/card/tree01_x2", cards));
            assert!(casts("ornaments/house", cards));
            // The full tree leaves the shadow to its card.
            assert_eq!(casts("trees/facing/tree01", cards), !cards);
            assert_eq!(casts("trees/trunk01", cards), !cards);
        }
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>().add_systems(Update, shadow_twins);
        app.world_mut().spawn((
            DirectionalLight { shadow_maps_enabled: true, ..default() },
            GlobalTransform::from(Transform::IDENTITY.looking_to(Vec3::new(0.3, -0.6, -0.74), Vec3::Y)),
        ));
        let source = quad();
        let facing = FacingSource::from_mesh("trees/sheet/twin", &source).unwrap().placed(Mat4::IDENTITY);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(source);
        let material = MeshMaterial3d::<StandardMaterial>(Handle::default());
        let part = app.world_mut().spawn((facing, Mesh3d(mesh), Transform::IDENTITY, material)).id();
        app.update();
        assert!(app.world().get::<ShadowTwin>(part).is_none());
    }

    #[test]
    fn the_shadow_card_stands_across_the_sun_in_the_atlass_first_view() {
        let source = card_quad();
        let facing = FacingSource::from_mesh("trees/card/tree01_x2", &source).unwrap()
            .placed(Mat4::from_rotation_y(0.7));
        let width = |elevation: f32| {
            let toward = Vec3::new(elevation.cos() * 0.6, elevation.sin(), elevation.cos() * 0.8);
            let mesh = shadow_card(&facing, &source, toward);
            let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
            let p: Vec<Vec3> = p.iter().map(|p| facing.world.transform_point3(Vec3::from_array(*p))).collect();
            let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!() };
            assert_eq!(Some(uv), facing.source.atlas.as_ref());
            let level = Vec3::new(toward.x, 0., toward.z);
            let spread = |axis: Vec3| {
                let d: Vec<f32> = p.iter().map(|p| p.dot(axis)).collect();
                d.iter().copied().fold(f32::MIN, f32::max) - d.iter().copied().fold(f32::MAX, f32::min)
            };
            assert!(spread(level) < 1e-4, "the card stands across the sun");
            assert!((spread(Vec3::Y) - 2.).abs() < 1e-4, "its height does not depend on the sun");
            spread(Vec3::Y.cross(level).normalize())
        };
        let low = width(0.);
        assert!((width(std::f32::consts::FRAC_PI_3) / low - 0.5).abs() < 1e-3);
    }

    /// A placement that casts, whatever [`card_shadows`] says of its name.
    fn casting(name: &str, mesh: &Mesh) -> FacingSource {
        FacingSource { casts: true, ..FacingSource::from_mesh(name, mesh).unwrap() }
    }

    #[test]
    fn a_late_material_can_create_a_twin_under_a_stationary_sun() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>().add_systems(Update, shadow_twins);
        app.world_mut().spawn((
            DirectionalLight { shadow_maps_enabled: true, ..default() },
            GlobalTransform::IDENTITY,
        ));
        let source = quad();
        let facing = casting("trees/facing/late", &source).placed(Mat4::IDENTITY);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(source);
        let part = app.world_mut().spawn((facing, Mesh3d(mesh), Transform::IDENTITY)).id();
        app.update();
        app.update();
        assert!(app.world().get::<ShadowTwin>(part).is_none());
        app.world_mut().entity_mut(part).insert(MeshMaterial3d::<StandardMaterial>(Handle::default()));
        app.update();
        let twin = app.world().get::<ShadowTwin>(part).unwrap().entity;
        app.update();
        assert_eq!(app.world().get::<ShadowTwin>(part).unwrap().entity, twin);
    }

    #[test]
    fn shadow_stream_refreshes_a_reappearing_caster_once_for_all_cascades() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<MeshStream>()
            .init_resource::<PendingShadows>()
            .add_systems(Update, shadow_twins)
            .add_systems(PostUpdate, (swap_shadow_twins, stream_shadow_twins).chain());
        let light = |dir| GlobalTransform::from(Transform::IDENTITY.looking_to(dir, Vec3::Y));
        let sun = app.world_mut().spawn((
            DirectionalLight { shadow_maps_enabled: true, ..default() },
            light(Vec3::NEG_Z),
        )).id();
        let source = quad();
        let facing = casting("trees/facing/test", &source).placed(Mat4::IDENTITY);
        let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(source.clone());
        let part = app.world_mut().spawn((
            facing, Mesh3d(handle), Transform::IDENTITY, MeshMaterial3d::<StandardMaterial>(Handle::default()),
        )).id();
        app.update();
        let mesh = app.world().get::<ShadowTwin>(part).unwrap().mesh.clone();
        let dir = light(Vec3::new(0.7, -0.5, 0.1));
        app.world_mut().entity_mut(sun).insert(dir);
        app.update();
        assert!(app.world().resource::<MeshStream>().queued(mesh.id()).is_none());
        let list = || {
            let mut list = bevy::camera::visibility::VisibleMeshEntities::default();
            list.entities.push(part);
            list
        };
        app.world_mut().get_mut::<bevy::camera::visibility::CascadesVisibleEntities>(sun)
            .unwrap().entities.insert(part, vec![list(), list()]);
        app.update();
        let (right, up, forward) = sun_basis(&dir);
        let expected = sun_faced(app.world().get::<Facing>(part).unwrap(), &source, right, up, forward)
            .create_packed_vertex_buffer_data();
        assert_eq!(app.world().resource::<MeshStream>().queued(mesh.id()).unwrap(), expected);
        assert_eq!(app.world().resource::<MeshStream>().written().1.len(), 1);
        let stored = app.world().resource::<Assets<Mesh>>().get(&mesh).unwrap();
        assert_eq!(stored.create_packed_vertex_buffer_data(), expected);
        assert!(app.world().resource::<PendingShadows>().parts.is_empty());
    }

    #[test]
    fn shadow_twins_face_the_sun_whatever_the_orbit_camera_does() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .add_systems(Update, shadow_twins)
            .add_systems(PostUpdate, swap_shadow_twins);
        let forward = Vec3::new(0.3, -0.6, -0.74).normalize();
        let sun = app.world_mut().spawn((
            DirectionalLight { shadow_maps_enabled: true, ..default() },
            GlobalTransform::from(Transform::IDENTITY.looking_to(forward, Vec3::Y)),
        )).id();
        let camera = app.world_mut().spawn((super::super::ViewerCamera, Transform::from_xyz(20., 3., 0.))).id();
        let source = quad();
        let facing = casting("trees/facing/twin", &source).placed(Mat4::IDENTITY);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(source);
        let material = MeshMaterial3d::<StandardMaterial>(Handle::default());
        let part = app.world_mut().spawn((facing, Mesh3d(mesh), Transform::IDENTITY, material)).id();
        let twin_positions = |app: &mut App| {
            let twin = app.world().get::<ShadowTwin>(part).expect("twin spawned").mesh.clone();
            match app.world().resource::<Assets<Mesh>>().get(&twin).unwrap().attribute(Mesh::ATTRIBUTE_POSITION) {
                Some(VertexAttributeValues::Float32x3(p)) => p.clone(),
                _ => panic!("positions"),
            }
        };
        app.update();
        let first = twin_positions(&mut app);
        // The quad spans the sun's right/up: every corner lies in the plane
        // through its centre across the light, at the offset's distance.
        for p in &first {
            let d = Vec3::from_array(*p) - Vec3::new(0., 5., 0.);
            assert!(d.dot(forward).abs() < 1e-4, "corner {p:?} off the sun's plane");
            assert!((d.length() - 2f32.sqrt()).abs() < 1e-4);
        }
        // An orbit or replay camera going round the tree changes nothing.
        for yaw in [0.5f32, 1.6, 3.1, 4.7] {
            *app.world_mut().get_mut::<Transform>(camera).unwrap() =
                Transform::from_xyz(20. * yaw.sin(), 3., 20. * yaw.cos()).looking_at(Vec3::new(0., 5., 0.), Vec3::Y);
            app.update();
            assert_eq!(twin_positions(&mut app), first, "yaw {yaw}");
        }
        // In a sun cascade list the twin casts in the part's place.
        let twin = app.world().get::<ShadowTwin>(part).unwrap().entity;
        let mut list = bevy::camera::visibility::VisibleMeshEntities::default();
        // The twin as Bevy's own check would add it (shadow layer), then the part.
        list.entities.push(twin);
        list.entities.push(part);
        app.world_mut().get_mut::<bevy::camera::visibility::CascadesVisibleEntities>(sun).unwrap().entities.insert(camera, vec![list]);
        app.world_mut().entity_mut(twin).insert(ViewVisibility::default());
        app.update();
        let lists = app.world().get::<bevy::camera::visibility::CascadesVisibleEntities>(sun).unwrap().entities[&camera][0].entities.clone();
        assert_eq!(lists, vec![twin]);
        assert!(app.world().get::<ViewVisibility>(twin).unwrap().get());
        assert_eq!(app.world().get::<bevy::camera::visibility::RenderLayers>(twin), Some(&super::super::car_batch::shadow_layer()));
        // Without its part in a list, the twin casts nothing there.
        let mut list = bevy::camera::visibility::VisibleMeshEntities::default();
        list.entities.push(twin);
        app.world_mut().get_mut::<bevy::camera::visibility::CascadesVisibleEntities>(sun).unwrap().entities.insert(camera, vec![list]);
        app.update();
        assert!(app.world().get::<bevy::camera::visibility::CascadesVisibleEntities>(sun).unwrap().entities[&camera][0].entities.is_empty());
    }

    fn mesh_ids() -> [bevy::asset::AssetId<Mesh>; 2] {
        let mut assets = Assets::<Mesh>::default();
        [assets.add(mesh()).id(), assets.add(mesh()).id()]
    }
    #[test]
    fn keys_follow_only_actual_expansion_dependencies() {
        let first = facing_keys(Vec3::X, Vec3::Y, Vec3::new(1., 2., 3.));
        let translated = facing_keys(Vec3::X, Vec3::Y, Vec3::new(4., 5., 6.));
        assert_eq!(first[0], translated[0]);
        assert_ne!(first[1], translated[1]);
        let orbit_and_height = facing_keys(Vec3::Z, Vec3::Y, Vec3::new(1., 99., 3.));
        assert_ne!(first[0], orbit_and_height[0]);
        assert_eq!(first[1], orbit_and_height[1]);
    }
    #[test]
    fn signed_zero_and_nonfinite_keys_are_not_hidden_by_float_equality() {
        let positive = facing_keys(Vec3::X, Vec3::Y, Vec3::ZERO);
        let negative = facing_keys(Vec3::new(1., -0., 0.), Vec3::Y, Vec3::new(-0., 0., 0.));
        assert_ne!(positive[0], negative[0]);
        assert_ne!(positive[1], negative[1]);
        let bad_sphere = facing_keys(Vec3::splat(f32::NAN), Vec3::Y, Vec3::ZERO);
        assert!(bad_sphere[0].is_none());
        assert!(bad_sphere[1].is_some());
        let bad_cylinder = facing_keys(Vec3::X, Vec3::Y, Vec3::new(f32::INFINITY, 0., 0.));
        assert!(bad_cylinder[0].is_some());
        assert!(bad_cylinder[1].is_none());
    }
    #[test]
    fn a_new_or_reentered_entity_is_cold_not_an_equal_key_sample() {
        let [mesh, _] = mesh_ids();
        let key = facing_keys(Vec3::X, Vec3::Y, Vec3::ZERO)[0].unwrap();
        let previous = FacingSeen { key, mesh, frame: 4 };
        assert_eq!(facing_gate(None, 5, false, mesh, Some(key)), FacingGate::Cold);
        assert_eq!(facing_gate(Some(&previous), 6, false, mesh, Some(key)), FacingGate::Cold);
        assert_eq!(facing_gate(Some(&previous), 5, false, mesh, Some(key)), FacingGate::Equal);
    }
    #[test]
    fn replacements_and_changed_dependencies_prevent_potential_hits() {
        let [mesh, replacement] = mesh_ids();
        assert_ne!(mesh, replacement);
        let key = facing_keys(Vec3::X, Vec3::Y, Vec3::ZERO)[0].unwrap();
        let previous = FacingSeen { key, mesh, frame: 4 };
        assert_eq!(facing_gate(Some(&previous), 5, true, mesh, Some(key)), FacingGate::ChangedComponent);
        assert_eq!(facing_gate(Some(&previous), 5, false, replacement, Some(key)), FacingGate::ChangedMesh);
        let other = facing_keys(Vec3::Z, Vec3::Y, Vec3::ZERO)[0];
        assert_eq!(facing_gate(Some(&previous), 5, false, mesh, other), FacingGate::ChangedKey);
        assert_eq!(facing_gate(Some(&previous), 5, false, mesh, None), FacingGate::Nonfinite);
    }
    #[test]
    fn bevy_ref_detects_insert_and_replacement_but_not_an_unchanged_component() {
        #[derive(Resource, Default)]
        struct Changes(Vec<bool>);
        fn record(query: Query<Ref<Facing>>, mut changes: ResMut<Changes>) {
            changes.0.push(query.single().unwrap().is_changed());
        }
        let mut app = App::new();
        app.init_resource::<Changes>().add_systems(Update, record);
        let entity = app.world_mut().spawn(facing()).id();
        app.update();
        app.update();
        app.world_mut().entity_mut(entity).insert(facing());
        app.update();
        assert_eq!(app.world().resource::<Changes>().0, [true, false, true]);
    }
    #[test]
    fn config_rejects_unbounded_or_ambiguous_requests() {
        for text in ["", "keys", "keys:0", "keys:3601", "keys:1:2", "other:30"] {
            assert!(facing_census_config(text).is_none(), "{text}");
        }
        assert_eq!(facing_census_config("timing:1"), Some((false, 1)));
        assert_eq!(facing_census_config("keys:3600"), Some((true, 3600)));
    }
    #[test]
    fn budget_stops_sampling_after_360_calls_without_assuming_usable_samples() {
        let mut census = FacingCensus::configured(true, 360);
        for frame in 1..=360 {
            let start = census.begin();
            assert!(start.is_some());
            assert_eq!(census.0.as_ref().unwrap().frames, frame);
            census.finish(start, true);
        }
        // Even zero observed instances can exhaust the budget: that is NOT usable evidence.
        assert!(census.0.is_none());
        assert!(census.begin().is_none());
        assert!(!census.keys_active());
        assert!(FacingCensus::default().begin().is_none());
    }
}

/// A facing draw, its mesh and whether the level switch hides it.
type FacingDraw<'a> = (Entity, Ref<'a, Facing>, Ref<'a, Mesh3d>, Option<&'a InheritedVisibility>);

/// Re-faces every billboard toward the camera each frame. The vertex bytes are
/// written over the mesh's GPU allocation (mesh_stream); the asset keeps its
/// source vertices, so Bevy does not reallocate and repack it every frame.
/// With the compute path running (gpu_facing), visible placements are only queued
/// here and faced on the GPU; the CPU path below remains the fallback.
#[allow(clippy::too_many_arguments)]
fn present(
    camera: Query<(&Transform, Option<&Projection>), With<super::ViewerCamera>>,
    forest: Option<Res<wind::Forest>>,
    foliage: Query<FacingDraw>,
    stream: Res<MeshStream>,
    gpu: Option<ResMut<gpu_facing::GpuFacing>>,
    mut census: Local<Option<FacingCensus>>,
    mut visibility: Option<ResMut<visibility_census::Census>>,
    frame: Option<Res<bevy::diagnostic::FrameCount>>,
    mesh_events: Option<Res<Messages<bevy::asset::AssetEvent<Mesh>>>>,
) {
    let census = census.get_or_insert_with(FacingCensus::from_env);
    let started = census.begin();
    if let Some(visibility) = visibility.as_deref_mut() {
        visibility.begin(frame.as_deref().map(|f| f.0), mesh_events.as_deref());
    }
    let Ok((camera, projection)) = camera.single() else {
        if let Some(visibility) = visibility.as_deref_mut() { visibility.finish(); }
        census.finish(started, false);
        return;
    };
    if let Some(visibility) = visibility.as_deref_mut() { visibility.camera(camera); }
    let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());
    let k = match projection {
        Some(Projection::Perspective(lens)) => super::ornament_lod::REFERENCE_HALF_FOV.tan() / (lens.fov * 0.5).tan(),
        _ => 1.,
    };
    let waves = forest.as_ref().map_or(&[0.; 16], |f| &f.waves);
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let trace = *TRACE.get_or_init(|| crate::dev::var("GRID_TREE_WIND").as_deref() == Ok("trace"));
    let mut moving = [0u32; 4];
    let keys = census.keys_active().then(|| facing_keys(right, up, camera.translation));
    let mut gpu = gpu.filter(|g| g.active());
    let cpu_meshes = gpu.as_deref_mut().map(|g| g.begin(right, up, camera.translation, waves)).unwrap_or_default();
    for (entity, facing, handle, inherited) in &foliage {
        // A hidden level (ornament_lod) keeps its last vertices; it is
        // rewritten on its first shown frame.
        if inherited.is_some_and(|v| !v.get()) {
            continue;
        }
        let source = &facing.source;
        let Some(at) = source.layout.offset(Mesh::ATTRIBUTE_POSITION) else {
            if keys.is_some() { census.0.as_mut().unwrap().no_position += 1; }
            if let Some(visibility) = visibility.as_deref_mut() { visibility.no_position(source.cylindrical); }
            continue;
        };
        if let Some(keys) = keys {
            census.observe(entity, &facing, handle.id(), keys);
        }
        let motion = match (&forest, facing.plant, source.wind) {
            (Some(f), Some(index), Some(draw)) => f.motion(index, camera.translation, k, draw.mesh),
            _ => wind::Motion::default(),
        };
        let on_gpu = gpu
            .as_deref_mut()
            .is_some_and(|g| !cpu_meshes.contains(&handle.id()) && g.push(entity, handle.id(), motion));
        if trace && (motion.rustle != 0. || motion.bend != Vec2::ZERO) {
            moving[usize::from(on_gpu) * 2 + usize::from(source.wind.is_some_and(|d| d.mesh))] += 1;
        }
        if !on_gpu { stream.write(handle.id(), |bytes| {
            let start = bytes.len();
            bytes.extend_from_slice(&facing.vertices);
            let vertices = &mut bytes[start..];
            for (i, (p, uv)) in source.centers.iter().zip(&source.offsets).enumerate() {
                let point = if source.cylindrical {
                    sheet_expanded(
                        Vec3::from_array(*p),
                        Vec2::from_array(*uv),
                        camera.translation,
                        facing.world,
                        facing.inverse,
                        facing.scale,
                    )
                } else if let Some(draw) = source.wind && (motion.rustle != 0. || motion.bend != Vec2::ZERO) {
                    let center = Vec3::from_array(*p);
                    let mut offset = Vec2::from_array(*uv);
                    let delta = motion.deform(draw.local.transform_point3(center), draw.mesh, &mut offset, waves);
                    expanded(center, offset, right, up, facing.inverse, facing.scale)
                        + facing.inverse.transform_vector3(delta)
                } else {
                    expanded(
                        Vec3::from_array(*p),
                        Vec2::from_array(*uv),
                        right,
                        up,
                        facing.inverse,
                        facing.scale,
                    )
                };
                put(vertices, i * source.layout.stride + at, point.to_array());
            }
            if let (Some(atlas), Some(uv_at)) = (&source.atlas, source.layout.offset(Mesh::ATTRIBUTE_UV_0)) {
                // View A in UV0; the weight of the next view in UV1.x
                // (tree_cards.wgsl blends them; UV1's offsets are only read
                // on the CPU).
                // GRID_CARD_BLEND=0: the nearest view alone (F721), for review.
                let (view, weight) = match atlas_view(facing.world, camera.translation) {
                    (view, weight) if !blend_views() => ((view + u32::from(weight >= 0.5)) % 8, 0.),
                    shown => shown,
                };
                let shift = view as f32 / 8.;
                let weight_at = source.layout.offset(Mesh::ATTRIBUTE_UV_1);
                // The original lights each view from its baked normal atlas.
                // AUTHORED: the port gives each corner the radial normal the
                // full tree's leaves use (from the crown's centre: towards the
                // eye, tilted out to its side and up or down), so a card the
                // sun lights from the side or behind keeps the tree's shading.
                let toward = camera.translation - facing.world.w_axis.truncate();
                let toward = Vec3::new(toward.x, 0., toward.z).try_normalize().unwrap_or(Vec3::Z);
                let right = Vec3::Y.cross(toward);
                let (low, high) = source.offsets.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), o| {
                    (lo.min(Vec2::from_array(*o)), hi.max(Vec2::from_array(*o)))
                });
                let (middle, half) = ((low + high) / 2., ((high - low) / 2.).max(Vec2::splat(1e-6)));
                let normal_at = source.layout.offset(Mesh::ATTRIBUTE_NORMAL);
                for (i, uv) in atlas.iter().enumerate() {
                    put(vertices, i * source.layout.stride + uv_at, [uv[0] + shift, uv[1]]);
                    if let Some(at) = weight_at {
                        put(vertices, i * source.layout.stride + at, [weight, 0.]);
                    }
                    if let Some(at) = normal_at {
                        let o = (Vec2::from_array(source.offsets[i]) - middle) / half;
                        let radial = toward + right * o.x + Vec3::Y * o.y;
                        let normal = facing.inverse.transform_vector3(radial).try_normalize().unwrap_or(Vec3::Z);
                        put(vertices, i * source.layout.stride + at, normal.to_array());
                    }
                }
            }
        }); }
        if let Some(visibility) = visibility.as_deref_mut() { visibility.produced(entity, &facing, &handle); }
    }
    if let Some(visibility) = visibility.as_deref_mut() { visibility.finish(); }
    if trace && let Some(forest) = forest {
        println!("tree_wind event=present frame={} segment={} elapsed={:.6} cpu_facing={} cpu_mesh={} gpu_facing={} gpu_mesh={} shown_elapsed={:.6}",
            frame.as_deref().map_or(0, |f| f.0), forest.segment, forest.elapsed,
            moving[0], moving[1], moving[2], moving[3], forest.shown.unwrap_or(forest.elapsed));
    }
    census.finish(started, true);
}

/// Authored PBR adaptation, not the original wrapped-normal/backlight shader.
pub fn configure_material(name: &str, material: &mut StandardMaterial) {
    if !name.starts_with("trees/") {
        return;
    }
    // Original foliage vertex lighting has no front-face normal inversion.
    // In Bevy, double_sided changes lighting, whereas cull_mode controls visibility.
    material.double_sided = false;
    material.perceptual_roughness = 1.;
    material.reflectance = 0.1;
    material.diffuse_transmission = if name.starts_with("trees/leaf/") {
        0.3
    } else {
        0.
    };
}
