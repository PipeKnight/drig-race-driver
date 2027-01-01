//! Source population from each route, batched by occupied cell and billboard material.
#[path = "crowd_near.rs"]
mod near;
#[path = "crowd_near/flag_render.rs"]
mod flag_render;
use near::{NEAR_FRAME_VERTEX_LIMIT, REGULAR_FRAME_VERTEX_LIMIT};
use super::{
    crowd_population as population,
    crowd_preview::{
        self, Batch, BillboardLight, CARD_LIGHT, CrowdMaterial, DEFAULT_LIGHT, STANDING_LIGHT,
        Tint,
    },
    effective_lighting::{EffectiveLighting, PackedLighting},
    le_mans_event::LeMansEvent,
    timeline_lighting::{
        TimelineLighting,
        shared_uniform::{self, Shared},
    },
};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialPlugin},
    prelude::*,
    render::storage::ShaderBuffer,
};
use grid_formats::{
    binxml,
    crowd_placements::{self, MovingActor, Placements, Standing},
    material, pssg, texture,
};
use grid_formats::track_lighting::Sun;
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};
use population::standing_lod;
#[path = "crowd_billboards/appearance.rs"]
mod appearance;
#[path = "crowd_billboards/standing.rs"]
mod standing;
#[path = "crowd_billboards/head_look.rs"]
mod head_look;
#[path = "crowd_billboards/whole_body.rs"]
mod whole_body;
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    path::Path,
};
type AnyResult<T> = Result<T, Box<dyn Error>>;

pub(crate) fn owner_witness() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match crate::dev::var("GRID_DEBUG_CROWD_OWNER").as_deref() {
        Ok("control") => 1,
        Ok("cards") => 2,
        _ => 0,
    })
}
#[derive(Clone, Debug)]
struct Row {
    position: Vec3,
    orientation: [f32; 2],
    opaque: f32,
    cell: u32,
    source: [usize; 2],
    material: usize,
    has_camera: bool,
    sun_visibility: f32,
    standing_appearance: u32,
    standing_scale: Option<[f32; 2]>,
}
#[derive(Debug)]
struct Omitted {
    group: Vec<u8>,
    records: u32,
    moving: bool,
    reason: String,
}
struct ActorModel {
    body: near::Baked,
    other_lods: Vec<near::Baked>,
    standing: Option<standing_lod::Profile>,
    colours: [Vec4; 3],
}

impl ActorModel {
    fn single(body: near::Baked, colours: [Vec4; 3]) -> Self {
        Self { body, other_lods: Vec::new(), standing: None, colours }
    }

    fn frame_vertices(&self) -> usize {
        self.body.frame_vertices() + self.other_lods.iter().map(near::Baked::frame_vertices).sum::<usize>()
    }
}

#[derive(Resource)]
pub(crate) struct Prepared {
    rows: Vec<Row>,
    specs: Vec<Spec>,
    diffuse: Vec<u8>,
    tint: Vec<u8>,
    region: String,
    atlas: String,
    total: u32,
    omitted: Vec<Omitted>,
    flash_dds: Option<Vec<u8>>,
    flash_cells: Vec<FlashCell>,
    regular_cells: Vec<[f32; 6]>,
    regular_rows: Vec<usize>,
    regular_runs: Vec<standing::Run>,
    regular_seats: Vec<standing::Seat>,
    far_cards: Vec<Option<u8>>,
    standing_palettes: Vec<[u8; 4]>,
    appearance_cards: Vec<Option<Spec>>,
    actors: Vec<Option<ActorModel>>,
    walkers: Vec<Walker>,
    skin_only: Vec<Row>,
    /// Side of the route of every row, then of every `skin_only` row.
    sides: Vec<bool>,
    flags: Option<flag_render::Prepared>,
    cast: whole_body::Cast,
}
impl Prepared {
    /// The baked poses of a model's detail level.
    fn level(&self, group: usize, slot: usize) -> Option<&near::Baked> {
        let actor = self.actors[group].as_ref()?;
        std::iter::once(&actor.body).chain(&actor.other_lods).nth(slot)
    }
}
fn field<'a>(fields: &'a population::Fields, name: &str) -> AnyResult<&'a str> {
    let mut found = fields.iter().filter(|(k, _)| k == name);
    let value = found
        .next()
        .ok_or_else(|| format!("billboard missing {name}"))?;
    if found.next().is_some() {
        return Err(format!("duplicate billboard {name}").into());
    }
    Ok(&value.1)
}
fn number(fields: &population::Fields, name: &str) -> AnyResult<f32> {
    let x: f32 = field(fields, name)?.parse()?;
    if !x.is_finite() {
        return Err("nonfinite billboard field".into());
    }
    Ok(x)
}
// Matches the initialized source userdata producer44 on this explicitly admitted ASCII domain.
fn context(entries: &[population::DatasetPssg<'_>]) -> AnyResult<(String, String)> {
    let found: Vec<_> = entries
        .iter()
        .filter_map(|e| e.userdata.find("billboard").map(|at| (e, at)))
        .collect();
    let [(entry, at)] = found.as_slice() else {
        return Err("static billboard consumer needs one unambiguous billboard userdata".into());
    };
    if !entry.userdata.is_ascii() {
        return Err("non-ASCII billboard context unsupported".into());
    }
    let suffix = entry.userdata[*at + "billboard".len()..]
        .split_ascii_whitespace()
        .next()
        .unwrap_or("undefined");
    let region = if suffix.is_empty() || suffix.eq_ignore_ascii_case("undefined") {
        "europe"
    } else {
        suffix
    };
    Ok((entry.userdata.into(), region.into()))
}
fn shared_resource(
    shared: &grid_tools::tyre_smoke::Node,
    kind: &str,
    alias: &str,
) -> AnyResult<String> {
    if shared.name != "dataset" {
        return Err("shared organism dataset root differs".into());
    }
    let mut selected = None;
    for entry in shared.children.iter().filter(|e| e.name == kind) {
        let processor = field(&entry.attributes, "processor")?;
        if processor != "OrganismPlugin" {
            continue;
        }
        let user = field(&entry.attributes, "userdata")?;
        if user.eq_ignore_ascii_case(alias) && selected.replace(entry).is_some() {
            return Err("ambiguous shared crowd resource".into());
        }
    }
    let source = selected.ok_or("shared crowd resource absent")?;
    let filename = field(&source.attributes, "filename")?;
    if filename.contains('&') {
        return Err("XML entity in shared crowd filename unsupported".into());
    }
    Ok(population::resource_path(filename)?)
}
#[derive(Clone)]
struct Spec {
    card: crowd_preview::Spec,
    phase_degrees: f64,
    speed_degrees: f64,
    max_radians: f32,
}

impl Spec {
    fn rotation(&self, seconds: f64) -> Vec2 {
        let phase = (self.phase_degrees + self.speed_degrees * seconds).rem_euclid(360.);
        Vec2::from_angle(self.max_radians * (phase as f32).to_radians().sin())
    }
}

fn source_spec(template: &population::Template) -> AnyResult<Option<Spec>> {
    let variant = template.variants.first().ok_or("source variants absent")?;
    if variant.billboard_stance.is_none() {
        return Ok(None);
    }
    variant_spec(variant, stance_scale_ranges(template)?)
}

fn variant_spec(
    variant: &population::Variant,
    [height_range, width_range]: [f32; 2],
) -> AnyResult<Option<Spec>> {
    let Some(entry) = &variant.billboard_stance else {
        return Ok(None);
    };
    let stance = &entry.fields;
    let uv = [
        number(stance, "u0")?,
        number(stance, "v0")?,
        number(stance, "u1")?,
        number(stance, "v1")?,
    ];
    let dimensions = [number(stance, "width")?, number(stance, "height")?];
    if !uv.iter().all(|x| (0. ..=1.).contains(x))
        || uv[0] >= uv[2]
        || uv[1] >= uv[3]
        || !dimensions.iter().all(|x| *x > 0. && *x < 5.)
    {
        return Err("unsupported billboard rectangle/dimensions".into());
    }
    // One CRT draw per definition/variant/stance (0x761EC0), not per
    // placement or palette. Start a repeatable scene-local stream: earlier
    // screens' consumption of the original process stream is unknown.
    let mut stream = 1;
    for _ in 0..entry.ordinal {
        appearance::draw(&mut stream, 1);
    }
    Ok(Some(Spec {
        card: crowd_preview::Spec {
            uv,
            dimensions,
            colours: source_colours(variant)?,
            instance_scale: crowd_preview::source_scale_fixture(height_range, width_range),
        },
        phase_degrees: appearance::draw(&mut stream, 1000) as f64 * 0.36,
        speed_degrees: f64::from(number(stance, "swaySpeed")?),
        max_radians: number(stance, "swayMax")?.to_radians(),
    }))
}

fn stance_scale_ranges(template: &population::Template) -> AnyResult<[f32; 2]> {
    let height = number(&template.stance_fields, "randomHeightScale")?;
    let width = number(&template.stance_fields, "randomWidthScale")?;
    if !(0. ..0.25).contains(&height) || !(0. ..0.25).contains(&width) {
        return Err("spectator stance scale range outside supported domain".into());
    }
    Ok([height, width])
}

/// A person's own size (0x986990): the height falls short of the model's by
/// up to twice `spread[0]`, the width differs from it by up to `spread[1]`
/// either way. The original draws from the process's one stream.
fn size(spread: [f32; 2], seed: u32) -> Vec3 {
    let mut stream = !seed;
    let height = appearance::draw(&mut stream, 10_000) as u16;
    let width = appearance::draw(&mut stream, 10_000) as u16;
    let [width, height] = crowd_preview::source_instance_scale(spread[0], spread[1], height, width);
    Vec3::new(width, height, width)
}

/// The seed of the `index`-th person of a list that has no source seed.
fn person_seed(index: usize) -> u32 {
    (index as u32 + 1).wrapping_mul(0x9e37_79b9)
}

fn source_colours(variant: &population::Variant) -> AnyResult<[Vec4; 3]> {
    let set = variant
        .colour_sets
        .first()
        .ok_or("source colour sets absent")?;
    palette_colours(set)
}

fn palette_colours(set: &population::ColourSet) -> AnyResult<[Vec4; 3]> {
    let colours = &set.colours;
    if colours.len() != 3 {
        return Err("crowd material needs three saved tint colours".into());
    }
    let mut rgb = [Vec4::ZERO; 3];
    for (dst, c) in rgb.iter_mut().zip(colours) {
        *dst = Vec4::new(
            number(c, "red")?,
            number(c, "green")?,
            number(c, "blue")?,
            1.,
        );
    }
    Ok(rgb)
}
fn append_group(
    points: &[Standing],
    alternatives: &[population::Template],
    group: usize,
    rows: &mut Vec<Row>,
    specs: &mut Vec<Spec>,
) -> AnyResult<bool> {
    let template = alternatives
        .first()
        .ok_or("static map alternatives absent")?;
    let Some(spec) = source_spec(template)? else {
        return Ok(false);
    };
    if rows
        .len()
        .checked_add(points.len())
        .is_none_or(|n| n > 100_000)
    {
        return Err("static billboard row cap exceeded".into());
    }
    if points
        .iter()
        .any(|point| !point.position.iter().all(|v| v.is_finite()))
    {
        return Err("nonfinite source billboard position".into());
    }
    let material = specs.len();
    specs.push(spec);
    for (ordinal, p) in points.iter().enumerate() {
        rows.push(Row {
            position: Vec3::from_array(p.position),
            orientation: p.orientation_pair,
            opaque: p.opaque_scalar,
            cell: p.cell,
            source: [group, ordinal],
            material,
            has_camera: template
                .definition_fields
                .iter()
                .any(|(key, value)| key == "hasCamera" && value == "1"),
            sun_visibility: 1.,
            standing_appearance: 0,
            standing_scale: None,
        });
    }
    Ok(true)
}
fn atlas(root: &Path, relative: &str) -> AnyResult<(Vec<u8>, Vec<u8>)> {
    let bytes = grid_formats::game_fs::read(grid_tools::install::resolve_case(root, relative))?;
    let tree = pssg::read_tree(&bytes)?;
    atlas_from_tree(&tree)
}
fn atlas_from_tree(tree: &pssg::Tree<'_>) -> AnyResult<(Vec<u8>, Vec<u8>)> {
    let bindings = material::read_texture_bindings(tree)?;
    let ds: Vec<_> = bindings
        .iter()
        .filter(|b| b.sampler == b"TDiffuseAlphaMap")
        .collect();
    let ms: Vec<_> = bindings
        .iter()
        .filter(|b| b.sampler == b"TTintMap")
        .collect();
    let ([d], [m]) = (ds.as_slice(), ms.as_slice()) else {
        return Err("billboard atlas texture-role binding absent/ambiguous".into());
    };
    if d.shader != m.shader || d.container.is_some() || m.container.is_some() {
        return Err("billboard roles need one local shader/texture container".into());
    }
    let shaders: Vec<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"SHADERINSTANCE" && tree.string(i, b"id").ok() == Some(d.shader)
        })
        .collect();
    let [shader] = shaders.as_slice() else {
        return Err("billboard shader instance ambiguous".into());
    };
    if tree.string(*shader, b"shaderGroup")? != b"#crowd_billboard.fx" {
        return Err("unsupported billboard material contract".into());
    }
    for selected in [d.texture, m.texture] {
        let count = (0..tree.nodes.len())
            .filter(|&i| tree.name(i) == b"TEXTURE" && tree.string(i, b"id").ok() == Some(selected))
            .count();
        if count != 1 {
            return Err("selected billboard texture ID absent/ambiguous".into());
        }
    }
    let textures = texture::read_named(tree, &[d.texture, m.texture])?;
    let diffuse = textures
        .iter()
        .find(|t| t.id == d.texture)
        .ok_or("bound diffuse texture absent")?;
    let tint = textures
        .iter()
        .find(|t| t.id == m.texture)
        .ok_or("bound tint texture absent")?;
    if diffuse.format != texture::Format::Bc3
        || tint.format != texture::Format::Bc1
        || diffuse.width != tint.width
        || diffuse.height != tint.height
    {
        return Err("unsupported/mismatched billboard atlas formats".into());
    }
    Ok((
        super::texture_upload::crowd_billboard_dds(diffuse),
        super::texture_upload::crowd_billboard_dds(tint),
    ))
}
#[cfg(test)]
fn prepare(root: &Path, route: &Route) -> AnyResult<Prepared> {
    prepare_scene(root, route, false)
}

fn prepare_scene(root: &Path, route: &Route, flags_enabled: bool) -> AnyResult<Prepared> {
    let graph = grid_tools::tyre_smoke::read_xml(
        &root.join(route.track_file("organism_track_dataset.xml")),
    )?;
    let dataset = population::dataset(&graph)?;
    let (user, region) = context(&dataset.pssg)?;
    let shared = grid_tools::tyre_smoke::read_xml(&root.join("anims/organism_static_dataset.xml"))?;
    let raw = grid_formats::game_fs::read(grid_tools::install::resolve_case(root, &shared_resource(&shared, "xml", "typeDefs")?))?;
    let defs = binxml::read(&raw)?;
    let bytes = grid_formats::game_fs::read(root.join(route.file("crowd_standing.bin")))?;
    let (source, moving) = match crowd_placements::read_with_paths(&bytes) {
        Ok(source) => (source.crowd, source.moving),
        Err(error) => {
            let standing = crowd_placements::read(&bytes)?;
            eprintln!("crowd moving paths ignored on {}: {error}", route.path());
            (standing, Vec::new())
        }
    };
    let metadata = population::prepare(
        &source,
        &defs,
        &dataset.pssg,
        population::DefinitionSelection::Exact {
            primary_definition_set: Some(&region),
            fallback_definition_set: Some("generic"),
            map_group: "generic",
            billboard_userdata: &user,
        },
    )?;
    let resource = metadata
        .dataset_resources
        .get(&user)
        .ok_or("selected billboard resource absent")?;
    let mut rows = Vec::new();
    let mut specs = Vec::new();
    let mut actors = Vec::new();
    let mut near_vertex_count = 0usize;
    let animation_bank_bytes = metadata
        .dataset_resources
        .get("hla")
        .and_then(|resource| grid_formats::game_fs::read(grid_tools::install::resolve_case(root, &resource.relative_path)).ok());
    let animation_bank = animation_bank_bytes
        .as_deref()
        .and_then(|bytes| pssg::read_tree(bytes).ok());
    let selector_bytes = shared_resource(&shared, "binary", "hla")
        .ok()
        .and_then(|path| grid_formats::game_fs::read(grid_tools::install::resolve_case(root, &path)).ok());
    let selector = selector_bytes
        .as_deref()
        .and_then(|bytes| binxml::read(bytes).ok());
    let library = selector
        .as_ref()
        .and_then(|doc| grid_tools::crowd_selection::Library::parse(doc).ok());
    let mut omitted = Vec::new();
    // Reserve the shared sample budget for paths first. Stationary actors can
    // fall back to a billboard where a walker has no authored impostor.
    let moving_groups = moving.len();
    let mut uncarded_models = Vec::new();
    let mut walkers = Vec::new();
    // Bodies drawn whole, with every mesh of their model (the garages' staff).
    let mut cast = whole_body::Cast::default();
    let mut left_out = 0u64;
    let whole = whole_body::Source {
        root,
        metadata: &metadata,
        library: library.as_ref(),
        bank: animation_bank.as_ref(),
    };
    for (group, path_group) in metadata.groups.iter().zip(moving) {
        let group = group.source;
        if let Ok(templates) = metadata.moving_templates(group)
            && templates.first().is_some_and(|template| metadata.whole_body(template))
        {
            if !whole_body::enabled() {
                left_out += u64::from(group.count);
            } else if let Err(error) = cast.walk(&whole, &templates, path_group.actors) {
                omitted.push(Omitted {
                    group: path_group.instance_set.to_vec(),
                    records: group.count,
                    moving: true,
                    reason: error.to_string(),
                });
            }
            continue;
        }
        let model = (|| -> AnyResult<_> {
            let (library, bank) = library
                .as_ref()
                .zip(animation_bank.as_ref())
                .ok_or("missing walker animation library")?;
            let templates = metadata.moving_templates(group)?;
            let template = templates.first().ok_or("missing moving actor map")?;
            let rate = metadata.moving_time_scale(template)?;
            let colours = source_colours(
                template
                    .variants
                    .first()
                    .ok_or("missing walking skin palette")?,
            )?;
            let body = near::bake(
                root,
                template,
                &metadata,
                library,
                bank,
                near::Motion::Walking,
            )?
            .ok_or("missing animated walking skin")?;
            if near_vertex_count + body.frame_vertices() > NEAR_FRAME_VERTEX_LIMIT {
                return Err("walking skin exceeds shared sample-vertex budget".into());
            }
            Ok((ActorModel::single(body, colours), rate, stance_scale_ranges(template)?))
        })();
        match model {
            Ok((model, rate, spread)) => {
                near_vertex_count += model.body.frame_vertices();
                let index = uncarded_models.len();
                uncarded_models.push(model);
                for path in path_group.actors {
                    let size = size(spread, person_seed(walkers.len()));
                    walkers.push(Walker { size, ..Walker::new(path, index, rate) });
                }
            }
            Err(error) => omitted.push(Omitted {
                group: path_group.instance_set.to_vec(),
                records: group.count,
                moving: true,
                reason: error.to_string(),
            }),
        }
    }
    // Keep room for authored skins without a fallback atlas entry and
    // reserve the independent spectator bank for the regular crowd.
    let mut skin_only = Vec::new();
    let mut prepared_skin_groups = std::collections::BTreeSet::new();
    for (index, g) in metadata.groups.iter().enumerate() {
        let (Placements::Standing(points), population::Resolution::StaticTemplates(templates)) =
            (&g.source.placements, &g.resolution)
        else {
            continue;
        };
        let [template, ..] = templates.as_slice() else {
            continue;
        };
        if metadata.whole_body(template) {
            prepared_skin_groups.insert(index);
            if !whole_body::enabled() {
                left_out += u64::from(g.source.count);
            } else if let Err(error) = cast.stand(&whole, templates, points) {
                omitted.push(Omitted {
                    group: g.source.instance_set.to_vec(),
                    records: g.source.count,
                    moving: false,
                    reason: error.to_string(),
                });
            }
            continue;
        }
        let Some(variant) = template.variants.first() else {
            continue;
        };
        if variant.billboard_stance.is_some() {
            continue;
        }
        let model = (|| -> AnyResult<Option<(ActorModel, [f32; 2])>> {
            if !metadata.unpropped_standing_skin(template)? {
                return Ok(None);
            }
            let (library, bank) = library
                .as_ref()
                .zip(animation_bank.as_ref())
                .ok_or("missing standing skin animation library")?;
            let colours = source_colours(variant)?;
            let body = near::bake(
                root,
                template,
                &metadata,
                library,
                bank,
                near::Motion::StandingIdle,
            )?
            .ok_or("missing authored standing skin pose")?;
            if near_vertex_count + body.frame_vertices() > NEAR_FRAME_VERTEX_LIMIT {
                return Err("standing skin exceeds shared sample-vertex budget".into());
            }
            Ok(Some((ActorModel::single(body, colours), stance_scale_ranges(template)?)))
        })();
        match model {
            Ok(Some((model, spread))) => {
                let first = skin_only.len();
                let material = uncarded_models.len();
                near_vertex_count += model.body.frame_vertices();
                uncarded_models.push(model);
                skin_only.extend(points.iter().enumerate().map(|(ordinal, point)| Row {
                    position: Vec3::from_array(point.position),
                    orientation: point.orientation_pair,
                    opaque: point.opaque_scalar,
                    cell: point.cell,
                    source: [index, ordinal],
                    material,
                    has_camera: false,
                    sun_visibility: 1.,
                    standing_appearance: 0,
                    standing_scale: Some({
                        // Seeds apart from the walkers'.
                        let size = size(spread, !person_seed(first + ordinal));
                        [size.x, size.y]
                    }),
                }));
                prepared_skin_groups.insert(index);
            }
            Ok(None) => {}
            Err(error) => eprintln!("crowd skin for {}: {error}", template.map_name),
        }
    }
    let flags = if flags_enabled {
        let candidate = (|| -> AnyResult<Option<flag_render::Prepared>> {
            let (Some(library), Some(animation_bank)) = (&library, &animation_bank) else {
                return Ok(None);
            };
            let Some(bank) = near::flag_bank::prepare(
                root, &metadata, library, animation_bank, near_vertex_count,
            )? else {
                return Ok(None);
            };
            let props = grid_tools::install::resolve_case(root, &shared_resource(&shared, "pssg", "props")?);
            let definitions = grid_tools::install::resolve_case(root, &shared_resource(&shared, "binary", "props")?);
            let template = shared_resource(&shared, "binary", "cloth_prop_lg")
                .and_then(|name| Ok(grid_formats::game_fs::read(grid_tools::install::resolve_case(root, &name))?))
                .inspect_err(|error| eprintln!("crowd hand flag template: {error}"))
                .ok();
            let rods = near::flag_rod::Rods::read(
                &grid_formats::game_fs::read(props)?, &grid_formats::game_fs::read(definitions)?,
                template.as_deref(),
            )?;
            Ok(Some(flag_render::Prepared::new(bank, rods)?))
        })();
        match candidate {
            Ok(Some(flags)) => {
                near_vertex_count = flags.total_vertices();
                prepared_skin_groups.extend(flags.source_groups());
                Some(flags)
            }
            Ok(None) => None,
            Err(error) => {
                eprintln!("crowd flag officials unavailable on {}: {error}", route.path());
                None
            }
        }
    } else {
        None
    };
    let mut regular_vertex_count = 0usize;
    let mut appearance = appearance::Bank::new();
    for (index, g) in metadata.groups.iter().enumerate() {
        if prepared_skin_groups.contains(&index) {
            continue;
        }
        let (moving, reason) = match (&g.source.placements, &g.resolution) {
            (
                Placements::Standing(points),
                population::Resolution::StaticTemplates(alternatives),
            ) => {
                if alternatives.iter().any(|t| t.billboard != *resource) {
                    return Err("map alternative atlas differs from selected context".into());
                }
                if append_group(points, alternatives, index, &mut rows, &mut specs)? {
                    let actor = if let (Some(library), Some(bank), [template, ..]) = (
                        library.as_ref(),
                        animation_bank.as_ref(),
                        alternatives.as_slice(),
                    ) {
                        let colours = specs.last().expect("prepared card spec").card.colours;
                        match standing_actor(root, template, &metadata, library, bank, colours,
                                             REGULAR_FRAME_VERTEX_LIMIT - regular_vertex_count) {
                            Ok(actor) => actor,
                            Err(error) => {
                                eprintln!("crowd source clip for {}: {error}", template.map_name);
                                None
                            }
                        }
                    } else {
                        None
                    };
                    let actor = actor.filter(|model| {
                        let wanted = regular_vertex_count + model.frame_vertices();
                        if wanted > REGULAR_FRAME_VERTEX_LIMIT {
                            eprintln!("crowd regular skin exceeds sample-vertex budget for group {index}");
                            return false;
                        }
                        regular_vertex_count = wanted;
                        true
                    });
                    if actor.as_ref().is_some_and(|model| model.standing.is_some()) {
                        let first = rows.len() - points.len();
                        let template = &alternatives[0];
                        if let Err(error) = appearance.assign(template, &mut rows[first..]) {
                            eprintln!("crowd standing appearance for {}: {error}", template.map_name);
                        }
                    }
                    actors.push(actor);
                    continue;
                }
                (false,"selected source variant has no declared billboard stance; skinned/other role remains undrawn".to_owned())
            }
            (Placements::Moving(_), population::Resolution::UnsupportedMoving { .. }) => {
                if index < moving_groups {
                    continue;
                }
                (
                    true,
                    "moving path decoder did not admit route payload".into(),
                )
            }
            (Placements::Standing(_), population::Resolution::Unresolved(error)) => {
                (false, format!("unresolved source metadata: {error}"))
            }
            _ => return Err("population resolution/placement classification differs".into()),
        };
        omitted.push(Omitted {
            group: g.source.instance_set.to_vec(),
            records: g.source.count,
            moving,
            reason,
        });
    }
    for walker in &mut walkers {
        walker.model += actors.len();
    }
    for row in &mut skin_only {
        row.material += actors.len();
    }
    let regular_recoil = near::recoil::reserve(
        actors.iter_mut().flatten(), REGULAR_FRAME_VERTEX_LIMIT - regular_vertex_count,
    );
    let role_recoil = near::recoil::reserve(
        uncarded_models.iter_mut(), NEAR_FRAME_VERTEX_LIMIT - near_vertex_count,
    );
    println!(
        "crowd_pose_banks role_vertices={near_vertex_count} regular_vertices={regular_vertex_count} role_recoil={role_recoil} regular_recoil={regular_recoil}"
    );
    actors.extend(uncarded_models.into_iter().map(Some));
    if rows.len() as u64
        + walkers.len() as u64
        + skin_only.len() as u64
        + cast.len() as u64
        + left_out
        + flags.as_ref().map_or(0, |flags| flags.rows.len() as u64)
        + omitted.iter().map(|o| u64::from(o.records)).sum::<u64>()
        != u64::from(source.total_instances)
    {
        return Err("billboard source accounting differs".into());
    }
    let cells: Vec<_> = source.cells.iter().map(|cell| cell.bounds).collect();
    let sides = head_look::sides(root, route, &cells, rows.iter().chain(&skin_only));
    let (diffuse, tint) = atlas(root, &resource.relative_path)?;
    let flash_dds = if let Some(resource) = metadata.dataset_resources.get("camFlash")
        && rows.iter().any(|row| row.has_camera)
    {
        match super::flash_preview::source_dds(&grid_tools::install::resolve_case(root, &resource.relative_path)) {
            Ok(dds) => Some(dds),
            Err(error) => {
                eprintln!("crowd camera flash disabled on {}: {error}", route.path());
                None
            }
        }
    } else {
        None
    };
    let mut cameras = BTreeMap::<u32, Vec<usize>>::new();
    for (index, row) in rows.iter().enumerate().filter(|(_, row)| row.has_camera) {
        let eligible = cameras.entry(row.cell).or_default();
        if eligible.len() < 300 {
            eligible.push(index);
        }
    }
    let flash_cells = source
        .cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let [x0, y0, z0, x1, y1, z1] = cell.bounds;
            FlashCell {
                center: Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5),
                instances: cell.instances,
                eligible: cameras.remove(&(index as u32)).unwrap_or_default(),
            }
        })
        .collect();
    let mut regular_rows: Vec<_> = (0..rows.len()).filter(|&i| {
        actors[rows[i].material].as_ref().is_some_and(|model| model.standing.is_some())
    }).collect();
    regular_rows.sort_by_key(|&i| rows[i].cell);
    let (regular_runs, far_cards) = standing::runs(&rows, &regular_rows);
    let regular_seats = standing::seats(&rows, &regular_rows, |material| {
        actors[material].as_ref().and_then(|model| model.standing.as_ref())
    });
    Ok(Prepared {
        rows,
        specs,
        diffuse,
        tint,
        region,
        atlas: resource.relative_path.clone(),
        total: source.total_instances,
        omitted,
        flash_dds,
        flash_cells,
        regular_cells: cells,
        regular_rows,
        regular_runs,
        regular_seats,
        far_cards,
        standing_palettes: appearance.texels,
        appearance_cards: appearance.cards,
        actors,
        walkers,
        skin_only,
        sides,
        flags,
        cast,
    })
}

fn standing_actor(
    root: &Path,
    template: &population::Template,
    metadata: &population::Prepared<'_, '_, '_, '_>,
    library: &grid_tools::crowd_selection::Library<'_>,
    bank: &pssg::Tree<'_>,
    colours: [Vec4; 3],
    budget: usize,
) -> AnyResult<Option<ActorModel>> {
    if let Some(profile) = metadata.standing_lod(template)? {
        let bakes = near::bake_standing(root, template, metadata, library, bank, profile.slots)?;
        let cost: usize = bakes.iter().map(near::Baked::frame_vertices).sum();
        if bakes.len() == profile.slots && cost <= budget {
            let mut bakes = bakes.into_iter();
            return Ok(bakes.next().map(|body| ActorModel {
                body, other_lods: bakes.collect(), standing: Some(profile), colours,
            }));
        }
    }
    Ok(near::bake(root, template, metadata, library, bank, near::Motion::Standing)?
        .map(|body| ActorModel::single(body, colours)))
}
fn install(app: &mut App, mut prepared: Prepared) -> AnyResult<()> {
    println!(
        "crowd_population_static region={} atlas={} source={} billboards={} unsupported_static={} unsupported_moving={} choice=shared-standing-appearance orientation=camera-facing animation=upper-edge-sway native_rng=false native_lod=false",
        prepared.region,
        prepared.atlas,
        prepared.total,
        prepared.rows.len(),
        prepared
            .omitted
            .iter()
            .filter(|o| !o.moving)
            .map(|o| o.records)
            .sum::<u32>(),
        prepared
            .omitted
            .iter()
            .filter(|o| o.moving)
            .map(|o| o.records)
            .sum::<u32>()
    );
    println!(
        "crowd_population_moving walkers={} clock=race-or-replay",
        prepared.walkers.len()
    );
    println!(
        "crowd_population_standing_skins={}",
        prepared.skin_only.len()
    );
    for o in &prepared.omitted {
        println!(
            "crowd_population_unsupported group={:?} records={} moving={} reason={}",
            String::from_utf8_lossy(&o.group),
            o.records,
            o.moving,
            o.reason
        );
    }
    let cast = std::mem::take(&mut prepared.cast);
    if !cast.is_empty() {
        whole_body::install(app, cast)?;
    }
    if prepared.rows.is_empty() && prepared.walkers.is_empty()
        && prepared.skin_only.is_empty() && prepared.flags.is_none()
    {
        return Ok(());
    }
    crowd_preview::install_shader(app)?;
    if prepared.flash_dds.is_some() {
        super::flash_preview::register_material(app)?;
        app.add_systems(PostStartup, install_flash).add_systems(
            PostUpdate,
            update_flash.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
    }
    crate::crowd_recoil::install(app);
    app.init_resource::<near::recoil::History>()
        .add_systems(
            FixedUpdate,
            near::recoil::record.after(crate::crowd_recoil::record)
                .run_if(bevy::ecs::schedule::common_conditions::resource_exists::<super::Driving>),
        )
        .init_resource::<CrowdClock>()
        .init_resource::<NearRuntime>()
        .add_systems(
            Update,
            (
                advance_clock.run_if(bevy::ecs::schedule::common_conditions::resource_exists::<super::Driving>),
                update_actors,
                near::flag_rod::cloth::animate.after(crate::route_cloth_live::update_wakes),
            )
                .chain()
                .after(crate::drive_present)
                .after(crate::replay::control)
                .after(crate::replay::frame_camera)
                .after(crate::ground_effect_assets::validation_camera),
        )
        .add_systems(
            PostUpdate,
            (
                update_cards.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
                draw_cards
                    .after(update_cards)
                    .after(bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
            ),
        );
    app.insert_resource(prepared)
        .add_plugins(MaterialPlugin::<CrowdMaterial>::default())
        .add_systems(PostStartup, spawn);
    Ok(())
}
fn spawn(
    mut commands: Commands,
    prepared: Res<Prepared>,
    view: Query<(&Transform, &Projection, &Msaa, Has<crate::render_scale::SpatialCoverage>), With<super::ViewerCamera>>,
    (mut meshes, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>),
    mut materials: ResMut<Assets<CrowdMaterial>>,
    (settings, source_light, adapter): (
        Res<super::graphics::Settings>,
        Option<Res<CardLighting>>,
        Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    ),
    (mut replay, mut rod_materials): (
        Option<ResMut<super::replay::Replay>>,
        Option<ResMut<Assets<StandardMaterial>>>,
    ),
) {
    let Ok((camera, projection, msaa, coverage)) = view.single() else {
        return;
    };
    let source_sample_coverage = source_light.is_some()
        && adapter.is_some_and(|info| info.backend == wgpu::Backend::Vulkan);
    if source_sample_coverage && matches!(msaa, Msaa::Sample2 | Msaa::Sample4) {
        println!("crowd_source_coverage samples={}", msaa.samples());
    }

    let diffuse_upload = if source_light.is_some() {
        super::texture_upload::image_linear
    } else {
        super::texture_upload::image
    };
    let authored_atlas = source_light.is_some();
    let legacy_sampler = crate::dev::var("GRID_ORDINARY_CROWD_ATLAS_FILTER")
        .as_deref() == Ok("legacy");
    let sampler = if authored_atlas && !legacy_sampler {
        bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor::linear())
    } else {
        settings.sampler(false)
    };
    let diffuse = diffuse_upload(
        &prepared.diffuse, sampler.clone(), RenderAssetUsages::default(),
    ).expect("validated billboard diffuse");
    let tint = super::texture_upload::image_linear(
        &prepared.tint, sampler, RenderAssetUsages::default(),
    ).expect("validated billboard tint");
    for (role, atlas) in [("diffuse", &diffuse), ("tint", &tint)] {
        let desc = &atlas.texture_descriptor;
        if let bevy::image::ImageSampler::Descriptor(sampler) = &atlas.sampler {
            println!(
                "crowd_card_atlas role={role} size={}x{} mip_levels={} format={:?} anisotropy={} filter={:?}/{:?}/{:?} lod={}..{} authored={authored_atlas}",
                desc.size.width, desc.size.height, desc.mip_level_count, desc.format,
                sampler.anisotropy_clamp, sampler.min_filter, sampler.mag_filter,
                sampler.mipmap_filter, sampler.lod_min_clamp, sampler.lod_max_clamp,
            );
        }
    }
    let d = images.add(diffuse);
    let m = images.add(tint);
    let palettes = (!prepared.standing_palettes.is_empty()).then(|| {
        images.add(appearance::image(&prepared.standing_palettes))
    });
    let handles: Vec<_> = prepared
        .specs
        .iter()
        .map(|s| {
            materials.add(ExtendedMaterial {
                base: StandardMaterial {
                    base_color_texture: Some(d.clone()),
                    alpha_mode: if *msaa == Msaa::Off || coverage {
                        AlphaMode::Mask(0.45)
                    } else {
                        AlphaMode::AlphaToCoverage
                    },
                    perceptual_roughness: 1.,
                    reflectance: 0.,
                    cull_mode: None,
                    double_sided: true,
                    ..default()
                },
                extension: Shared::new(
                    Tint {
                        map: m.clone(),
                        colour0: s.card.colours[0],
                        colour1: s.card.colours[1],
                        colour2: s.card.colours[2],
                        billboard_light: source_light.as_deref()
                            .map_or(BillboardLight::default(), |light| light.initial),
                        source_sample_coverage,
                        distance_fade: true,
                        standing_coverage: false,
                        standing_palettes: palettes.clone(),
                    },
                    if source_light.is_some() { CARD_LIGHT } else { DEFAULT_LIGHT },
                ),
            })
        })
        .collect();
    let mut batches: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, row) in prepared.rows.iter().enumerate() {
        batches
            .entry((row.material, row.cell))
            .or_default()
            .push(index);
    }
    let distance_scale = card_distance_scale(projection);
    let mut raw = 0u64;
    for row in &prepared.rows {
        raw ^= row.orientation[0].to_bits() as u64
            ^ row.orientation[1].to_bits() as u64
            ^ row.opaque.to_bits() as u64
            ^ ((row.source[0] as u64) << 32)
            ^ row.source[1] as u64;
    }
    for ((material, cell), rows) in batches {
        let spec = &prepared.specs[material];
        let Ok(mut batch) = make_batch(&prepared, &rows, spec, camera.translation, 0.0, distance_scale, &[]) else {
            eprintln!("crowd billboard geometry rejected for cell {cell}");
            continue;
        };
        let visibility = if batch.p.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
        pad_cards(&mut batch, rows.len());
        batch.indices = cell_indices(batch.p.len());
        // Bounds account for every possible camera-facing width and sway.
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &index in &rows {
            let row = &prepared.rows[index];
            let (spec, _) = card_appearance(&prepared, row, spec);
            let scale = row.standing_scale.unwrap_or(spec.card.instance_scale);
            let [width, height] = spec.card.dimensions;
            let reach = spec.max_radians.abs().min(1.);
            let radius = (width * 0.5 + height * reach) * scale[0];
            let xz_radius = Vec3::new(radius, 0., radius);
            let height = Vec3::Y * (height + width * 0.5 * reach) * scale[1];
            let p = row.position;
            let below = if spec.max_radians.abs() >= std::f32::consts::FRAC_PI_2 {
                height
            } else {
                Vec3::Y * width * 0.5 * reach * scale[1]
            };
            min = min.min(p - xz_radius - below);
            max = max.max(p + xz_radius + height);
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, batch.p);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, batch.n);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, batch.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, batch.light_uv);
        mesh.insert_indices(Indices::U32(batch.indices));
        commands.spawn((
            Name::new(format!("crowd/material{material}/cell{cell}")),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(handles[material].clone()),
            Transform::IDENTITY,
            Aabb::from_min_max(min, max),
            // These bounds hold for every card direction; the streamed
            // vertices never update the asset's own (F854).
            bevy::camera::visibility::NoAutoAabb,
            NotShadowCaster,
            visibility,
            CardCell {
                material,
                rows,
                min,
                max,
                last_frame: u64::MAX,
                last_eye: camera.translation,
                last_scale: distance_scale,
                omitted: Vec::new(),
                standing_coverage: Vec::new(),
                stale: false,
                bytes: Vec::new(),
                pending: false,
            },
        ));
    }
    let models = prepared
        .actors
        .iter()
        .map(|actor| {
            let actor = actor.as_ref()?;
            let mut uploads = Vec::new();
            let mut shared_materials = Vec::<(&[u8], &[u8], Handle<CrowdMaterial>)>::new();
            for body in std::iter::once(&actor.body).chain(&actor.other_lods) {
                let material = match shared_materials.iter().find(|(diffuse, tint, _)| {
                    *diffuse == body.diffuse.as_slice() && *tint == body.tint.as_slice()
                }) {
                    Some((_, _, handle)) => handle.clone(),
                    None => {
                        let standing = actor.standing.is_some();
                        let palettes = actor.standing.is_some().then(|| palettes.clone()).flatten();
                        let light = source_light.as_deref().filter(|_| standing)
                            .map(|source| source.standing);
                        let handle = upload_near_material(
                            body, actor.colours, standing, palettes, light, &settings,
                            &mut images, &mut materials,
                        )?;
                        shared_materials.push((&body.diffuse, &body.tint, handle.clone()));
                        handle
                    }
                };
                uploads.push(NearLevel {
                    frames: body.meshes(&mut meshes),
                    foot_offset: body.foot_offset,
                    material,
                });
            }
            Some(uploads)
        })
        .collect::<Vec<_>>();
    if source_light.as_ref().is_some_and(|light| light.timeline) {
        commands.insert_resource(TimelineCards);
    }
    println!(
        "crowd_animated_templates={}",
        models.iter().flatten().count()
    );
    commands.insert_resource(NearModels(models));
    if let (Some(flags), Some(replay), Some(rod_materials)) = (
        &prepared.flags, replay.as_deref_mut(), rod_materials.as_deref_mut(),
    ) {
        match flags.install(
            replay, &settings, &mut meshes, &mut images, &mut materials, rod_materials,
        ) {
            Ok(installed) => {
                commands.insert_resource(installed);
            }
            Err(error) => eprintln!("crowd flag asset installation failed: {error}"),
        }
    }
    if owner_witness() != 0 {
        let directory = crate::settings::data_dir().join("graphics");
        let result = std::fs::create_dir_all(&directory)
            .and_then(|_| write_owner_roster(&prepared, &directory.join("crowd-owner-roster.tsv")));
        match result {
            Ok(()) => println!("crowd_owner_witness mode={} roster_rows={}", owner_witness(), prepared.rows.len()),
            Err(error) => eprintln!("crowd_owner_witness export failed: {error}"),
        }
    }
    println!(
        "crowd_population_spawn rows={} source_metadata_checksum={raw}",
        prepared.rows.len()
    );
}

#[expect(clippy::too_many_arguments)] // The upload uses separate image and material stores.
fn upload_near_material(
    body: &near::Baked,
    colours: [Vec4; 3],
    standing_coverage: bool,
    standing_palettes: Option<Handle<Image>>,
    standing_light: Option<BillboardLight>,
    settings: &super::graphics::Settings,
    images: &mut Assets<Image>,
    materials: &mut Assets<CrowdMaterial>,
) -> Option<Handle<CrowdMaterial>> {
    let sampler = if standing_palettes.is_some() || standing_light.is_some() {
        let mut sampler = bevy::image::ImageSamplerDescriptor::linear();
        sampler.set_address_mode(bevy::image::ImageAddressMode::Repeat);
        bevy::image::ImageSampler::Descriptor(sampler)
    } else {
        settings.sampler(false)
    };
    let diffuse = if standing_light.is_some() {
        super::texture_upload::image_linear(
            &body.diffuse, sampler.clone(), RenderAssetUsages::default(),
        )
    } else {
        super::texture_upload::image(
            &body.diffuse, sampler.clone(), RenderAssetUsages::default(),
        )
    }.ok()?;
    let tint = super::texture_upload::image_linear(
        &body.tint, sampler, RenderAssetUsages::default(),
    ).ok()?;
    Some(materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color_texture: Some(images.add(diffuse)),
            alpha_mode: if standing_coverage { AlphaMode::Mask(128. / 255.) } else { AlphaMode::Opaque },
            perceptual_roughness: 1.,
            reflectance: 0.,
            cull_mode: None,
            double_sided: true,
            ..default()
        },
        extension: Shared::new(
            Tint {
                map: images.add(tint),
                colour0: colours[0],
                colour1: colours[1],
                colour2: colours[2],
                billboard_light: standing_light.unwrap_or_default(),
                source_sample_coverage: false,
                distance_fade: false,
                standing_coverage,
                standing_palettes,
            },
            if standing_light.is_some() { STANDING_LIGHT } else { DEFAULT_LIGHT },
        ),
    }))
}

fn write_owner_roster(source: &Prepared, path: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(out, "id\tgroup\tordinal\tcell\tspec\tx_bits\ty_bits\tz_bits\tuv_bits\tdimensions_bits\tscale_bits\ttint_bits")?;
    for (index, row) in source.rows.iter().enumerate() {
        let spec = &source.specs[row.material].card;
        let [x, y, z] = row.position.to_array().map(f32::to_bits);
        writeln!(out, "{}\t{}\t{}\t{}\t{}\t{x:08x}\t{y:08x}\t{z:08x}\t{:?}\t{:?}\t{:?}\t{:?}",
            index + 1, row.source[0], row.source[1], row.cell, row.material,
            spec.uv.map(f32::to_bits), spec.dimensions.map(f32::to_bits),
            spec.instance_scale.map(f32::to_bits), spec.colours.map(|rgba| rgba.to_array().map(f32::to_bits)))?;
    }
    out.flush()
}

#[derive(Component)]
struct CardCell {
    material: usize,
    rows: Vec<usize>,
    min: Vec3,
    max: Vec3,
    last_frame: u64,
    last_eye: Vec3,
    last_scale: Option<f32>,
    omitted: Vec<usize>,
    standing_coverage: Vec<Option<u8>>,
    /// The mesh does not hold the cards `update_cards` last chose; the cell
    /// gets them in the frame a view draws it.
    stale: bool,
    /// The cards packed on the compute pool this frame, which `draw_cards`
    /// streams after (row 483).
    bytes: Vec<u8>,
    pending: bool,
}

#[derive(Default, Resource)]
struct CrowdClock {
    tick: u64,
    seconds: f64,
    segment: u64,
    replaying: bool,
}

fn advance_clock(
    mut clock: ResMut<CrowdClock>,
    drive: Res<super::Driving>,
    replay: Option<Res<super::replay::Replay>>,
) {
    let shown = replay.as_deref().and_then(|replay| replay.session.as_ref());
    clock.tick = drive.runtime.ticks;
    clock.segment = drive.segment;
    clock.replaying = shown.is_some();
    clock.seconds = shown.map_or_else(
        || {
            drive.shown.scene_tick(drive.segment, drive.runtime.ticks)
                * f64::from(grid_tools::source_vehicle::DELTA)
        },
        |session| session.player.time,
    );
}

const ACTIVE_RANGE: f32 = 160.;
const CARD_FADE_START: f32 = 210.;
const CARD_FADE_END: f32 = 250.;

fn card_distance_scale(projection: &Projection) -> Option<f32> {
    let Projection::Perspective(perspective) = projection else { return None; };
    let scale = perspective.fov.to_degrees() / 55.;
    (scale.is_finite() && scale > 0.).then_some(scale)
}

/// Native card coverage uses the actor position and truncates to an alpha byte
/// before the texture test (G462, G479).
fn far_card_coverage(scaled_distance: f32) -> f32 {
    let fraction = (CARD_FADE_END - scaled_distance) / (CARD_FADE_END - CARD_FADE_START);
    (fraction.clamp(0., 1.) * 255.).floor() / 255.
}

fn phase(index: usize) -> f32 {
    (index as u32).wrapping_mul(2_654_435_761) as f32 * (std::f32::consts::TAU / 4_294_967_296.)
}

fn card_appearance<'a>(source: &'a Prepared, row: &Row, fallback: &'a Spec) -> (&'a Spec, u32) {
    let palette = row.standing_appearance >> 10;
    source.appearance_cards.get(palette as usize).and_then(Option::as_ref)
        .map_or((fallback, 0), |card| (card, palette))
}

fn make_batch(
    source: &Prepared,
    rows: &[usize],
    spec: &Spec,
    eye: Vec3,
    seconds: f64,
    distance_scale: Option<f32>,
    authored_coverage: &[Option<u8>],
) -> Result<Batch, &'static str> {
    let mut batch = Batch::default();
    let turns = Turns::new();
    let frame = CardFrame { source, eye, seconds, distance_scale, authored_coverage, turns: &turns };
    fill_cards(&mut batch, rows.iter().copied(), spec, &frame)?;
    Ok(batch)
}

fn cell_indices(vertices: usize) -> Vec<u32> {
    (0..vertices).step_by(4).flat_map(|i| crowd_preview::card_indices(i as u32)).collect()
}

/// The sway of every card of `Prepared::appearance_cards` at one time.
type Turns = std::sync::OnceLock<Vec<Vec2>>;

struct CardFrame<'a> {
    source: &'a Prepared,
    eye: Vec3,
    seconds: f64,
    distance_scale: Option<f32>,
    authored_coverage: &'a [Option<u8>],
    turns: &'a Turns,
}

fn card_coverage(frame: &CardFrame, row: usize) -> f32 {
    frame.authored_coverage.get(row).copied().flatten().map_or_else(
        || {
            let delta = frame.eye - frame.source.rows[row].position;
            frame.distance_scale.map_or(1., |scale| far_card_coverage(delta.length() * scale))
        },
        |alpha| f32::from(alpha) / 255.,
    )
}

/// Gives `out` the corners and the light value of every card of `rows` that
/// is not faded out.
fn each_card(
    rows: impl Iterator<Item = usize>,
    fallback: &Spec,
    frame: &CardFrame,
    mut out: impl FnMut(crowd_preview::Corners, [f32; 2]),
) -> Result<(), &'static str> {
    let CardFrame { source, eye, seconds, turns, .. } = *frame;
    let turns = turns.get_or_init(|| {
        source.appearance_cards.iter().map(|card| card.as_ref().map_or(Vec2::X, |c| c.rotation(seconds))).collect()
    });
    let own = fallback.rotation(seconds);
    let witness = owner_witness() != 0;
    for index in rows {
        let row = &source.rows[index];
        let position = row.position;
        let delta = eye - position;
        let coverage = card_coverage(frame, index);
        if coverage == 0. {
            continue;
        }
        let (spec, palette) = card_appearance(source, row, fallback);
        let turn = if std::ptr::eq(spec, fallback) { own } else { turns[palette as usize] };
        // Straight above a person the card faces along Z.
        let camera_point = if Vec3::new(delta.x, 0., delta.z).length_squared() < 1e-8 {
            position + Vec3::new(delta.x, 0., delta.z).try_normalize().unwrap_or(Vec3::Z)
        } else {
            eye
        };
        let scale = row.standing_scale.unwrap_or(spec.card.instance_scale);
        let corners = crowd_preview::card_corners(position, &spec.card, camera_point, scale, turn)?;
        let shade = if witness {
            if index >= 100_000 || !matches!(row.sun_visibility, 0. | 1.) {
                return Err("unsupported crowd owner marker input");
            }
            (2 * (index + 1)) as f32 + row.sun_visibility
        } else {
            row.sun_visibility
        };
        let coverage_byte = (coverage * 255.).round() as u32;
        // The entire integer is exact in f32 and identical on all four
        // vertices, so coverage and palette survive interpolation separately.
        out(corners, [shade, ((palette << 8) | coverage_byte) as f32]);
    }
    Ok(())
}

// Reuse attribute storage across cells once the largest cell fits.
// No stream lock is held during geometry generation or validation.
fn fill_cards(
    batch: &mut Batch,
    rows: impl Iterator<Item = usize>,
    spec: &Spec,
    frame: &CardFrame,
) -> Result<(), &'static str> {
    batch.p.clear();
    batch.n.clear();
    batch.uv.clear();
    batch.light_uv.clear();
    each_card(rows, spec, frame, |card, light| {
        batch.p.extend(card.p);
        batch.n.extend(card.n);
        batch.uv.extend(card.uv);
        batch.light_uv.extend([light; 4]);
    })
}

/// The bytes `fill_cards`, `pad_cards` to `cards` and `pack_cards` give, written
/// at once into `bytes`. After an error they hold no usable cards.
fn write_cards(
    bytes: &mut Vec<u8>,
    rows: impl Iterator<Item = usize>,
    spec: &Spec,
    frame: &CardFrame,
    layout: &super::mesh_stream::VertexLayout,
    cards: usize,
) -> Result<(), &'static str> {
    let offsets = card_offsets(layout);
    // Every byte is written below: a buffer of the right size needs no clearing.
    let size = cards * 4 * layout.stride;
    if bytes.len() != size {
        bytes.clear();
        bytes.resize(size, 0);
    }
    let mut free = bytes.chunks_exact_mut(4 * layout.stride);
    each_card(rows, spec, frame, |card, light| {
        if let Some(to) = free.next() {
            put_card(to, layout.stride, offsets, &card, light);
        }
    })?;
    for to in free {
        put_card(to, layout.stride, offsets, &NO_CARD, [0.; 2]);
    }
    Ok(())
}

/// A zero-area card at the origin.
const NO_CARD: crowd_preview::Corners =
    crowd_preview::Corners { p: [[0.; 3]; 4], n: [[0., 1., 0.]; 4], uv: [[0.; 2]; 4] };

fn put_card(
    to: &mut [u8],
    stride: usize,
    [p, n, uv, light_uv]: [usize; 4],
    card: &crowd_preview::Corners,
    light: [f32; 2],
) {
    use super::mesh_stream::put;
    for (i, to) in to.chunks_exact_mut(stride).enumerate() {
        put(to, p, card.p[i]);
        put(to, n, card.n[i]);
        put(to, uv, card.uv[i]);
        put(to, light_uv, light);
    }
}

/// Where a card vertex has its position, normal, UV and light value.
fn card_offsets(layout: &super::mesh_stream::VertexLayout) -> [usize; 4] {
    [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_UV_1]
        .map(|attribute| layout.offset(attribute).expect("card attribute"))
}

const NEAR_DISTANCE: f32 = 20.;
const NEAR_LIMIT: usize = 64;
const NATIVE_PATH_KEYS: usize = 100;

struct Walker {
    path: MovingActor,
    model: usize,
    rate: f32,
    period: f64,
    size: Vec3,
}

impl Walker {
    fn new(mut path: MovingActor, model: usize, rate: f32) -> Self {
        // 0x769D50 copies up to 100 keys on each channel before 0x986960 sorts them.
        path.positions.truncate(NATIVE_PATH_KEYS);
        path.yaws.truncate(NATIVE_PATH_KEYS);
        path.positions
            .sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
        path.yaws.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
        let period = f64::from(
            path.positions
                .last()
                .unwrap()
                .seconds
                .max(path.yaws.last().unwrap().seconds),
        );
        Self {
            path,
            model,
            rate,
            period,
            size: Vec3::ONE,
        }
    }

    /// Place and rotation of the body. 0x750D90 stores the path's yaw as the
    /// pair `(-cos, sin)`: at yaw 0 a walker faces -Z, half a turn from a
    /// plain rotation by the yaw.
    fn place(&self, seconds: f64) -> (Vec3, Quat) {
        let (position, degrees) = self.pose(seconds);
        let (sin, cos) = degrees.to_radians().sin_cos();
        (position, facing([-cos, sin]))
    }

    /// The path's own position and yaw in degrees.
    fn pose(&self, seconds: f64) -> (Vec3, f32) {
        // A global race/replay clock keeps the port deterministic after seeking.
        // Original paths integrate the deltas of their admitted culling updates.
        let time = seconds * f64::from(self.rate);
        let wrapped = if self.period <= 0. {
            0.
        } else if (0. ..=self.period).contains(&time) {
            time
        } else {
            let wrapped = time.rem_euclid(self.period);
            if wrapped == 0. && time > 0. {
                self.period
            } else {
                wrapped
            }
        } as f32;
        let (a, b, t) = path_span(&self.path.positions, wrapped, |key| key.seconds);
        let position = Vec3::from_array(a.position).lerp(Vec3::from_array(b.position), t);
        let (a, b, t) = path_span(&self.path.yaws, wrapped, |key| key.seconds);
        let mut turn = b.degrees - a.degrees;
        if turn > 180. {
            turn -= 360.;
        } else if turn < -180. {
            turn += 360.;
        }
        (position, a.degrees + turn * t)
    }
}

/// How a body stands for the pair a placement keeps: its X axis in world XZ.
/// 0x75DF70 completes the matrix with the Z axis, the way it faces, `(-z, x)`.
fn facing([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-z).atan2(x))
}

fn path_span<T>(keys: &[T], seconds: f32, time: impl Fn(&T) -> f32) -> (&T, &T, f32) {
    let after = keys.partition_point(|key| time(key) <= seconds);
    let left = &keys[after.saturating_sub(1)];
    let right = keys.get(after).unwrap_or(left);
    let interval = time(right) - time(left);
    let progress = if interval >= 1e-5 {
        (seconds - time(left)) / interval
    } else {
        0.
    };
    (left, right, progress)
}

#[derive(Resource)]
struct NearModels(Vec<Option<Vec<NearLevel>>>);

struct NearLevel {
    frames: near::PoseMeshes,
    foot_offset: Vec3,
    material: Handle<CrowdMaterial>,
}

/// The phase and the look a flag official's mesh shows.
type FlagShown = (crate::replay::flag_phase::Pose, Option<crate::crowd_pose::Look>);

#[derive(Resource, Default)]
struct NearRuntime {
    bodies: BTreeMap<usize, Entity>,
    actions: near::actions::Schedule,
    flags: BTreeMap<usize, flag_render::Live>,
    flag_samples: BTreeMap<usize, (FlagShown, flag_render::Sample)>,
    standing: standing::Visibility,
    heads: head_look::Follow,
    previous_eye: Option<(Vec3, u64, bool)>,
}

/// `GRID_CROWD_SECTIONS=1`: where `update_actors` spends its time (row 541).
fn actor_sections_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_CROWD_SECTIONS").is_ok_and(|v| v == "1"))
}

/// `GRID_CROWD_POSES=inline` makes every near pose in the actor loop, as
/// before row 541; the default makes them ahead on the compute pool.
fn poses_ahead() -> bool {
    static AHEAD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AHEAD.get_or_init(|| crate::dev::var("GRID_CROWD_POSES").as_deref() != Ok("inline"))
}

/// One near actor's place, model and pose in this frame.
struct NearActor {
    walker: Option<usize>,
    group: usize,
    slot: usize,
    alpha: u8,
    position: Vec3,
    yaw: Quat,
    posing: near::Posing,
}

/// Makes the poses of `jobs` on the compute pool and hands them to their
/// models, whose actor loop publishes them in its own order.
fn make_poses(models: &mut NearModels, jobs: Vec<(usize, usize, near::PoseJob)>, meshes: &Assets<Mesh>) {
    let made = match bevy::tasks::ComputeTaskPool::try_get() {
        Some(pool) if jobs.len() > 1 => pool.scope(|scope| {
            for (group, slot, job) in &jobs {
                scope.spawn(async move { (*group, *slot, job.run(meshes)) });
            }
        }),
        _ => jobs.iter().map(|(group, slot, job)| (*group, *slot, job.run(meshes))).collect(),
    };
    for (group, slot, pose) in made {
        if let Some(level) = models.0[group].as_mut().and_then(|levels| levels.get_mut(slot)) {
            level.frames.supply(pose);
        }
    }
}

#[expect(clippy::too_many_arguments, clippy::type_complexity)] // Disjoint scene inputs and actor components.
fn update_actors(
    mut commands: Commands,
    (prepared, clock, driving): (Res<Prepared>, Res<CrowdClock>, Option<Res<super::Driving>>),
    models: Option<ResMut<NearModels>>,
    specimens: Option<ResMut<crate::pipeline_warmup::WarmSpecimens>>,
    (reactions, mut meshes, stream): (
        Res<near::recoil::History>, ResMut<Assets<Mesh>>, Option<Res<crate::mesh_stream::MeshStream>>,
    ),
    (flag_models, mut replay): (
        Option<Res<flag_render::Installed>>,
        Option<ResMut<super::replay::Replay>>,
    ),
    mut live: ResMut<NearRuntime>,
    (view, cells, suns, graphics): (
        Single<(&Transform, &Projection), With<super::ViewerCamera>>,
        Query<&CardCell>,
        Query<(&GlobalTransform, &DirectionalLight), With<super::source_light_trial::SourceSun>>,
        Res<super::graphics::Settings>,
    ),
    mut actors: Query<
        (
            &mut Mesh3d, &mut Transform, Option<&mut MeshMaterial3d<CrowdMaterial>>,
            Option<&mut bevy::mesh::MeshTag>,
        ),
        Without<super::ViewerCamera>,
    >,
    time: Res<Time>,
    (mut reported_standing, mut sections): (Local<bool>, Local<crate::section_timing::Sections<6>>),
) {
    let Some(mut models) = models else { return };
    sections.start(actor_sections_enabled());
    let (camera, projection) = *view;
    let eye = camera.translation;
    let dt = time.delta_secs();
    let speed = live.previous_eye.filter(|&(_, segment, replaying)| {
        segment == clock.segment && replaying == clock.replaying && dt > 0.
    }).map_or(0., |(previous, _, _)| eye.distance(previous) / dt);
    live.previous_eye = Some((eye, clock.segment, clock.replaying));
    let cast = people_cast(graphics.shadow_quality);
    let sweep = suns.iter().find(|(_, light)| cast && light.shadow_maps_enabled)
        .map_or(Vec3::ZERO, |(sun, _)| shadow_sweep(sun.forward().as_vec3()));
    live.standing = standing::select(&prepared, &models, camera, projection, speed, sweep);
    sections.mark(0);
    if !*reported_standing && !live.standing.meshes.is_empty() {
        let overlap = live.standing.meshes.keys()
            .filter(|&&id| live.standing.cards[id].is_some_and(|alpha| alpha > 0))
            .count();
        println!("crowd_standing published={} overlap={overlap} profiles={} shadows={cast}", live.standing.meshes.len(),
            prepared.actors.iter().flatten().filter(|model| model.standing.is_some()).count());
        let mut pages = [0; 4];
        let mut fallback = 0;
        for &index in live.standing.meshes.keys() {
            let appearance = prepared.rows[index].standing_appearance;
            if appearance == 0 {
                fallback += 1;
            } else {
                pages[((appearance >> 8) & 3) as usize] += 1;
            }
        }
        println!("crowd_standing_appearance pages={pages:?} fallback={fallback} choice=placement");
        *reported_standing = true;
    }
    let range = NEAR_DISTANCE * NEAR_DISTANCE;
    let mut candidates = Vec::new();
    for cell in &cells {
        if models
            .0
            .get(cell.material)
            .and_then(Option::as_ref)
            .is_none()
            || eye.distance_squared(eye.clamp(cell.min, cell.max)) > range
        {
            continue;
        }
        candidates.extend(cell.rows.iter().filter_map(|&row| {
            let position = &prepared.rows[row];
            if live.standing.cards.get(row).is_some_and(Option::is_some) {
                return None;
            }
            let d = eye.distance_squared(position.position);
            (d <= range).then_some((d, row))
        }));
    }
    let first_walker = prepared.rows.len();
    let walker_poses: Vec<_> = prepared
        .walkers
        .iter()
        .map(|walker| walker.place(clock.seconds))
        .collect();
    for (index, (walker, &(position, _))) in prepared.walkers.iter().zip(&walker_poses).enumerate()
    {
        let distance = eye.distance_squared(position);
        if distance <= ACTIVE_RANGE * ACTIVE_RANGE && models.0[walker.model].is_some() {
            candidates.push((distance, first_walker + index));
        }
    }
    let first_skin = first_walker + prepared.walkers.len();
    for (index, row) in prepared.skin_only.iter().enumerate() {
        let distance = eye.distance_squared(row.position);
        if distance <= ACTIVE_RANGE * ACTIVE_RANGE && models.0[row.material].is_some() {
            candidates.push((distance, first_skin + index));
        }
    }
    let first_flag = first_skin + prepared.skin_only.len();
    let flag_scene = prepared.flags.as_ref().zip(flag_models.as_deref());
    if let Some((flags, _)) = flag_scene
        && replay.is_some()
    {
        for (row, flag) in flags.rows.iter().enumerate() {
            let distance = eye.distance_squared(flag.position);
            if distance <= ACTIVE_RANGE * ACTIVE_RANGE {
                candidates.push((distance, first_flag + row));
            }
        }
    }
    sections.mark(1);
    candidates.sort_unstable_by(|(a, i), (b, j)| a.total_cmp(b).then(i.cmp(j)));
    candidates.truncate(NEAR_LIMIT);
    candidates.extend(live.standing.meshes.keys().map(|&actor| (0., actor)));
    let selected = candidates
        .iter()
        .map(|(_, row)| *row)
        .collect::<std::collections::BTreeSet<_>>();
    live.bodies.retain(|row, entity| {
        if selected.contains(row) {
            true
        } else {
            commands.entity(*entity).despawn();
            false
        }
    });
    live.flags.retain(|row, pair| {
        if selected.contains(row) {
            true
        } else {
            commands.entity(pair.body).despawn();
            false
        }
    });
    if let (Some((flags, _)), Some(replay)) = (flag_scene, replay.as_deref_mut()) {
        flags.publish(
            replay, clock.segment, clock.tick,
            selected.iter().filter_map(|index| index.checked_sub(first_flag)),
        );
    }
    let mut flag_choices = BTreeMap::new();
    sections.mark(2);
    // First every actor's pose is chosen, then the poses their meshes do not
    // show yet are made together, and the loop below publishes them.
    let ahead = poses_ahead() && stream.is_some();
    for level in models.0.iter_mut().flatten().flatten() {
        level.frames.begin();
    }
    let near_people = candidates.iter().filter_map(|&(_, index)| {
        let seat = if index < first_walker { index } else { first_walker + index.checked_sub(first_skin)? };
        (index < first_flag).then_some(seat)
    });
    let car = driving.as_deref().and_then(|driving| super::replay::drawn_pose(replay.as_deref(), driving, 0));
    let look = live.heads.update(
        head_look::voters(&prepared, near_people),
        (camera, if let Projection::Perspective(lens) = projection { lens.fov } else { 0. }),
        car.map(|pose| pose.w_axis.truncate()),
        (clock.segment, clock.seconds, dt),
    );
    let mut jobs = Vec::new();
    let near_actors: Vec<_> = candidates.iter().map(|&(_, index)| {
        if index >= first_flag {
            return None;
        }
        let walker = (first_walker..first_skin).contains(&index).then(|| index - first_walker);
        let (group, position, yaw) = if let Some(walker) = walker {
            let (position, yaw) = walker_poses[walker];
            (prepared.walkers[walker].model, position, yaw)
        } else {
            let row = index.checked_sub(first_skin)
                .map_or_else(|| &prepared.rows[index], |skin| &prepared.skin_only[skin]);
            (row.material, row.position, facing(row.orientation))
        };
        let (slot, alpha) = live.standing.meshes.get(&index).copied().unwrap_or((0, 255));
        let model = models.0[group].as_mut().and_then(|levels| levels.get_mut(slot))?;
        let level = prepared.level(group, slot)?;
        let (choice, age) = live.actions.current(level, group, index, position, &clock, &reactions);
        let posing = near::Posing {
            choice,
            age,
            // A walker's rate is the path's alone: 0x0076D420 advances every
            // clip by the same time, so the steps fit the way walked.
            seconds: clock.seconds,
            alternate: walker.is_some() && phase(index) >= std::f32::consts::PI,
            look,
        };
        if ahead && let Some(job) = model.frames.plan(level, posing, index) {
            jobs.push((group, slot, job));
        }
        Some(NearActor { walker, group, slot, alpha, position, yaw, posing })
    }).collect();
    make_poses(&mut models, jobs, &meshes);
    sections.mark(4);
    for ((_, index), near_actor) in candidates.into_iter().zip(near_actors) {
        if let Some(row) = index.checked_sub(first_flag) {
            let (Some((flags, installed)), Some(replay)) = (flag_scene, replay.as_deref()) else {
                continue;
            };
            let group = flags.group(row);
            let choice = flag_choices.entry(group).or_insert_with(|| {
                let pose = (replay.crowd_flag_pose(flags.role(row), clock.seconds)?, look);
                if let Some(&(last, sample)) = live.flag_samples.get(&group)
                    && pose == last
                {
                    return Some(sample);
                }
                let sample = flags.sample(installed, group, pose, &mut meshes, stream.as_deref())?;
                live.flag_samples.insert(group, (pose, sample));
                Some(sample)
            });
            let Some(pose) = (*choice).and_then(|choice| flags.pose(installed, row, choice)) else {
                continue;
            };
            if let Some(pair) = live.flags.get_mut(&index) {
                pair.set_duty(&mut commands, &pose);
                if let Ok([(mut body, _, _, _), (_, mut rod, _, _)]) = actors.get_many_mut([pair.body, pair.rod]) {
                    if body.id() != pose.mesh.id() {
                        body.0 = pose.mesh.clone();
                    }
                    if *rod != pose.hand {
                        *rod = pose.hand;
                    }
                }
            } else {
                let pair = flags.spawn(installed, &mut commands, &pose, clock.tick, cast);
                live.flags.insert(index, pair);
            }
            sections.mark(3);
            continue;
        }
        let Some(NearActor { walker, group, slot, alpha, position, yaw, posing }) = near_actor else { continue };
        let skin = index >= first_skin;
        let appearance = prepared.rows.get(index).map_or(0, |row| row.standing_appearance);
        // Keep visibility above the coverage byte, page and 12-bit palette.
        let sun_visible = prepared.rows.get(index).is_none_or(|row| row.sun_visibility > 0.);
        let mesh_tag = u32::from(alpha) | appearance | (u32::from(sun_visible) << 22);
        let Some(model) = models.0[group].as_mut().and_then(|levels| levels.get_mut(slot)) else {
            continue;
        };
        let Some(level) = prepared.level(group, slot) else { continue };
        let handle = &model.frames.pose(level, posing, index, &mut meshes, stream.as_deref());
        sections.mark(4);
        let scale = if let Some(walker) = walker {
            prepared.walkers[walker].size
        } else {
            index.checked_sub(first_skin)
                .map_or_else(|| &prepared.rows[index], |skin| &prepared.skin_only[skin])
                .standing_scale
                .map_or(Vec3::ONE, |[span, height]| Vec3::new(span, height, span))
        };
        // The offset puts the feet on the ground, so it shrinks with the body.
        let transform = Transform::from_translation(position + yaw * (scale * model.foot_offset))
            .with_rotation(yaw)
            .with_scale(scale);
        if let Some(&entity) = live.bodies.get(&index) {
            if let Ok((mut mesh, mut current, material, tag)) = actors.get_mut(entity) {
                if mesh.id() != handle.id() {
                    mesh.0 = handle.clone();
                }
                if walker.is_some() && *current != transform {
                    *current = transform;
                }
                if let Some(mut material) = material && material.id() != model.material.id() {
                    material.0 = model.material.clone();
                }
                if let Some(mut tag) = tag && tag.0 != mesh_tag {
                    tag.0 = mesh_tag;
                }
            }
        } else {
            if let Some(walker) = walker {
                println!(
                    "crowd_walker_visible index={walker} source_cell={} seconds={:.3} position={position:?} yaw={:.3}",
                    prepared.walkers[walker].path.cell, clock.seconds, prepared.walkers[walker].pose(clock.seconds).1
                );
            }
            let entity = commands
                .spawn((
                    Name::new(if walker.is_some() {
                        "crowd/source-walk"
                    } else if skin {
                        "crowd/source-standing-skin"
                    } else {
                        "crowd/source-animation"
                    }),
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(model.material.clone()),
                    bevy::mesh::MeshTag(mesh_tag),
                    transform,
                    // Holds every pose, so a new pose never changes it.
                    Aabb::from_min_max(PERSON_MIN - model.foot_offset, PERSON_MAX - model.foot_offset),
                    bevy::camera::visibility::NoAutoAabb,
                ))
                .id();
            if !cast {
                commands.entity(entity).insert(NotShadowCaster);
            }
            live.bodies.insert(index, entity);
        }
        sections.mark(5);
    }
    // Near people (walkers, standing figures, skins) can first come into view
    // well after the grid, so their main and prepass pipelines would compile
    // mid-race (row 785: Shibuya, Donington on the phone). One idle mesh of
    // each model material covers the main view, prepass and cockpit mirror;
    // standing materials carry the coverage discard, walkers do not.
    if models.is_added()
        && let Some(mut specimens) = specimens.filter(|s| s.open())
    {
        let mut seen = std::collections::HashSet::new();
        for model in models.0.iter().flatten().flatten() {
            let Some(mesh) = model.frames.warm_mesh() else { continue };
            if !seen.insert(model.material.id()) {
                continue;
            }
            specimens.add_bundle((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(model.material.clone()),
                bevy::mesh::MeshTag(255 | (1 << 22)),
                NotShadowCaster,
                // The phone preset gives walkers a size range (row 785).
                crate::pipeline_warmup::Fades,
            ));
        }
    }
    sections.finish("crowd_actor_sections", ["standing", "gather", "select", "flags", "poses", "write"]);
}

/// Space around a person's feet that no gesture leaves, metres.
const PERSON_MIN: Vec3 = Vec3::new(-1.2, -0.3, -1.2);
const PERSON_MAX: Vec3 = Vec3::new(1.2, 2.7, 1.2);

/// Whether near people throw sun shadows. The original has the casters and
/// their detail setting (`crowd_max_shadow`) but submits them only in the
/// garage's shadow mode (0x5CD2F8), so in its races people throw none; the
/// owner asked for them with high and ultra shadows on a computer (row 491).
/// It follows the run's resolved shadow quality. `GRID_CROWD_SHADOWS=0|1`
/// overrides for tests.
fn people_cast(quality: super::shadow_layout::Quality) -> bool {
    static FORCED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let forced = *FORCED.get_or_init(|| match crate::dev::var("GRID_CROWD_SHADOWS").as_deref() {
        Ok("0") => Some(false),
        Ok("1") => Some(true),
        _ => None,
    });
    let phone = cfg!(target_os = "android") || crate::mobile::enabled();
    forced.unwrap_or_else(|| quality.people_cast(phone))
}

/// How far light travelling along `down` carries the shadow of a person's
/// top along level ground, at most 12 m; zero for a sun at or below the horizon.
fn shadow_sweep(down: Vec3) -> Vec3 {
    if down.y > -0.02 {
        return Vec3::ZERO;
    }
    (Vec3::new(down.x, 0., down.z) * (PERSON_MAX.y / -down.y)).clamp_length_max(12.)
}

/// `GRID_CROWD_CARD_WRITE`: `batch` refreshes the moving cells one by one
/// on the main thread; `parallel` packs the streamed cells on the compute
/// pool and streams them after; `check` also packs every such cell from a
/// fresh batch and counts cells whose bytes differ (row 483). The default
/// packs in parallel only the cells some view draws in this frame.
#[derive(Clone, Copy, PartialEq, Debug)]
enum CardWrite {
    Batch,
    Parallel,
    Seen,
    Check,
}

fn card_write() -> CardWrite {
    static MODE: std::sync::OnceLock<CardWrite> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = match crate::dev::var("GRID_CROWD_CARD_WRITE").as_deref() {
            Ok("batch") => CardWrite::Batch,
            Ok("check") => CardWrite::Check,
            Ok("parallel") => CardWrite::Parallel,
            _ => CardWrite::Seen,
        };
        if mode != CardWrite::Seen {
            println!("crowd_card_write mode={mode:?}");
        }
        mode
    })
}

/// Chooses the cards of every moving cell. A cell whose asset holds one card
/// per row is left to [`draw_cards`]; the others are written here.
#[expect(clippy::too_many_arguments)] // Disjoint scene inputs and the stream.
fn update_cards(
    prepared: Res<Prepared>,
    clock: Res<CrowdClock>,
    live: Res<NearRuntime>,
    view: Single<(&Transform, &Projection), With<super::ViewerCamera>>,
    mut scratch: Local<Batch>,
    mut deferred: Local<bevy::utils::Parallel<Vec<Entity>>>,
    mut cells: Query<(Entity, &Mesh3d, &mut CardCell, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Option<Res<super::mesh_stream::MeshStream>>,
) {
    let turns = Turns::new();
    let f = CellFrame::new(&prepared, &clock, &live, *view, &turns);
    let stream = stream.as_deref();
    if let (true, Some(stream)) = (card_write() != CardWrite::Batch, stream) {
        let shared = &*meshes;
        cells.par_iter_mut().for_each(|(entity, mesh, mut cell, mut visibility)| {
            if !refresh_cell(&f, mesh, &mut cell, &mut visibility, CardOut::Plan(shared)) {
                deferred.scope(|list| list.push(entity));
            }
        });
        let mut late: Vec<Entity> = deferred.drain().collect();
        late.sort_unstable();
        for entity in late {
            if let Ok((_, mesh, mut cell, mut visibility)) = cells.get_mut(entity) {
                let out = CardOut::Write { meshes: &mut meshes, stream: Some(stream), batch: &mut scratch };
                refresh_cell(&f, mesh, &mut cell, &mut visibility, out);
            }
        }
        return;
    }
    for (_, mesh, mut cell, mut visibility) in &mut cells {
        let out = CardOut::Write { meshes: &mut meshes, stream, batch: &mut scratch };
        refresh_cell(&f, mesh, &mut cell, &mut visibility, out);
    }
}

/// Packs the cards [`update_cards`] chose on the compute pool and streams
/// them, once the views have marked what they draw. A cell nobody draws can
/// wait: its bounds hold for every card direction, and it gets the cards of
/// the frame it is first drawn in, also while paused.
fn draw_cards(
    prepared: Res<Prepared>,
    clock: Res<CrowdClock>,
    live: Res<NearRuntime>,
    view: Single<(&Transform, &Projection), With<super::ViewerCamera>>,
    mut cells: Query<(&Mesh3d, &mut CardCell, &ViewVisibility)>,
    meshes: Res<Assets<Mesh>>,
    stream: Option<Res<super::mesh_stream::MeshStream>>,
) {
    let (mode, Some(stream)) = (card_write(), stream) else { return };
    let turns = Turns::new();
    let f = CellFrame::new(&prepared, &clock, &live, *view, &turns);
    let check = mode == CardWrite::Check;
    cells.par_iter_mut().for_each(|(mesh, mut cell, seen)| {
        if cell.stale && (mode != CardWrite::Seen || seen.get()) {
            pack_cell(&f, &meshes, mesh, &mut cell, check);
        }
    });
    for (mesh, mut cell, _) in &mut cells {
        if cell.pending {
            stream.write(mesh.0.id(), |bytes| bytes.extend_from_slice(&cell.bytes));
            cell.pending = false;
        }
    }
}

/// What every cell of one frame shares.
struct CellFrame<'a> {
    cards: CardFrame<'a>,
    live: &'a NearRuntime,
    fade_end: Option<f32>,
    frame: u64,
}

impl<'a> CellFrame<'a> {
    fn new(
        source: &'a Prepared,
        clock: &CrowdClock,
        live: &'a NearRuntime,
        (camera, projection): (&Transform, &Projection),
        turns: &'a Turns,
    ) -> Self {
        let distance_scale = card_distance_scale(projection);
        Self {
            cards: CardFrame {
                source,
                eye: camera.translation,
                // Key by displayed time so a seek needs no incremental phase history.
                seconds: clock.seconds,
                distance_scale,
                authored_coverage: &live.standing.cards,
                turns,
            },
            live,
            fade_end: distance_scale.map(|scale| CARD_FADE_END / scale),
            frame: clock.seconds.to_bits(),
        }
    }

    /// Whether the row still has a card, not only a live body.
    fn keeps(&self, row: usize) -> bool {
        self.cards.authored_coverage.get(row).copied().flatten().is_some()
            || !self.live.bodies.contains_key(&row)
    }
}

/// Packs a planned cell's cards into its own bytes; `check` also packs them
/// from a fresh batch and compares.
fn pack_cell(f: &CellFrame, meshes: &Assets<Mesh>, mesh: &Mesh3d, cell: &mut CardCell, check: bool) {
    cell.stale = false;
    let cards = cell.rows.len() * 4;
    let Some(asset) = meshes.get(&mesh.0).filter(|m| m.count_vertices() == cards) else { return };
    let spec = &f.cards.source.specs[cell.material];
    let layout = super::mesh_stream::VertexLayout::of(asset);
    let kept = cell.rows.iter().copied().filter(|&row| f.keeps(row));
    if write_cards(&mut cell.bytes, kept, spec, &f.cards, &layout, cell.rows.len()).is_err() {
        return;
    }
    cell.pending = true;
    if check {
        let rows: Vec<_> = cell.rows.iter().copied().filter(|&row| f.keeps(row)).collect();
        let c = &f.cards;
        let same = make_batch(c.source, &rows, spec, c.eye, c.seconds, c.distance_scale, c.authored_coverage)
            .is_ok_and(|mut fresh| {
                pad_cards(&mut fresh, cell.rows.len());
                let mut bytes = Vec::new();
                pack_cards(&fresh, &layout, &mut bytes);
                bytes == cell.bytes
            });
        count_card_check(same);
    }
}

/// Where a moving cell's new cards go.
enum CardOut<'a> {
    /// Left to [`draw_cards`]; a cell whose asset does not hold one card per
    /// row is not changed.
    Plan(&'a Assets<Mesh>),
    /// Streamed over the asset's vertices, or put into the asset.
    Write {
        meshes: &'a mut Assets<Mesh>,
        stream: Option<&'a super::mesh_stream::MeshStream>,
        batch: &'a mut Batch,
    },
}

/// Refreshes one cell's cards; false when `CardOut::Plan` left it to the
/// main thread.
fn refresh_cell(
    f: &CellFrame,
    mesh: &Mesh3d,
    cell: &mut CardCell,
    visibility: &mut Visibility,
    out: CardOut,
) -> bool {
    let (eye, distance_scale, frame) = (f.cards.eye, f.cards.distance_scale, f.frame);
    let distance = eye.distance_squared(eye.clamp(cell.min, cell.max));
    if f.fade_end.is_some_and(|end| distance >= end * end) {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
            cell.last_frame = u64::MAX;
        }
        return true;
    }
    if f.fade_end.is_none()
        && cell.last_scale == distance_scale
        && cell.last_frame != u64::MAX
        && distance > ACTIVE_RANGE * ACTIVE_RANGE
        && cell.omitted.is_empty()
    {
        return true;
    }
    let live = f.live;
    let coverage = |row: usize| live.standing.cards.get(row).copied().flatten();
    let authored = cell.rows.iter().map(|&row| coverage(row));
    let coverage_changed = authored.clone().ne(cell.standing_coverage.iter().copied());
    let omitted: Vec<_> =
        if distance <= NEAR_DISTANCE * NEAR_DISTANCE || !cell.omitted.is_empty() {
            cell.rows
                .iter()
                .copied()
                .filter(|&row| coverage(row).is_none() && live.bodies.contains_key(&row))
                .collect()
        } else {
            Vec::new()
        };
    let topology_changed = omitted != cell.omitted;
    if !topology_changed && !coverage_changed
        && cell.last_scale == distance_scale
        && cell.last_frame == frame
        && eye.distance_squared(cell.last_eye) < 0.25
    {
        return true;
    }
    let mut visible = cell.rows.iter().copied().filter(|&row| f.keeps(row)).peekable();
    let spec = &f.cards.source.specs[cell.material];
    if visible.peek().is_none() {
        *visibility = Visibility::Hidden;
    } else {
        match out {
            CardOut::Plan(meshes) => {
                if meshes.get(&mesh.0).is_none_or(|m| m.count_vertices() != cell.rows.len() * 4) {
                    return false;
                }
                let drawn = visible.any(|row| card_coverage(&f.cards, row) != 0.);
                *visibility = if drawn { Visibility::Inherited } else { Visibility::Hidden };
                cell.stale = true;
            }
            CardOut::Write { meshes, stream, batch } => {
                if fill_cards(batch, visible, spec, &f.cards).is_err() {
                    return true;
                }
                // Cards a live body replaces become zero-area padding, so the
                // asset keeps one card per row and its vertices are streamed:
                // a replaced or modified asset makes Bevy revisit every mesh
                // entity that frame (F854).
                *visibility = if batch.p.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
                pad_cards(batch, cell.rows.len());
                // The cards face the camera, so their corners change with every
                // move of the eye. Same cards: their bytes go over the mesh's GPU
                // allocation (mesh_stream), as replacing the asset would upload
                // and repack the whole mesh every frame.
                let same = meshes
                    .get(&mesh.0)
                    .is_some_and(|m| m.count_vertices() == batch.p.len());
                match (same, stream) {
                    (true, Some(stream)) => {
                        let layout = meshes.get(&mesh.0).map(super::mesh_stream::VertexLayout::of);
                        if let Some(layout) = layout {
                            stream.write(mesh.0.id(), |bytes| pack_cards(batch, &layout, bytes));
                        }
                    }
                    _ => {
                        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
                            let batch = std::mem::take(batch);
                            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, batch.p);
                            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, batch.n);
                            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, batch.uv);
                            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, batch.light_uv);
                            if !same {
                                mesh.insert_indices(Indices::U32(cell_indices(cell.rows.len() * 4)));
                            }
                        }
                    }
                }
            }
        }
    }
    cell.omitted = omitted;
    if coverage_changed {
        cell.standing_coverage = cell.rows.iter().map(|&row| coverage(row)).collect();
    }
    cell.last_frame = frame;
    cell.last_eye = eye;
    cell.last_scale = distance_scale;
    true
}

/// Counts the cells whose packed bytes differ from a fresh batch's and
/// prints the tally every 3000 cells (`GRID_CROWD_CARD_WRITE=check`).
fn count_card_check(same: bool) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CELLS: AtomicU64 = AtomicU64::new(0);
    static DIFFERENT: AtomicU64 = AtomicU64::new(0);
    if !same {
        DIFFERENT.fetch_add(1, Ordering::Relaxed);
    }
    let cells = CELLS.fetch_add(1, Ordering::Relaxed) + 1;
    if cells.is_multiple_of(3000) {
        println!("crowd_card_write_check cells={cells} different={}", DIFFERENT.load(Ordering::Relaxed));
    }
}

/// Pads `batch` to `cards` cards with zero-area cards at the origin, which
/// draw nothing. The index buffer always covers the entire cell.
fn pad_cards(batch: &mut Batch, cards: usize) {
    while batch.p.len() < cards * 4 {
        batch.p.extend([[0.; 3]; 4]);
        batch.n.extend([[0., 1., 0.]; 4]);
        batch.uv.extend([[0.; 2]; 4]);
        batch.light_uv.extend([[0.; 2]; 4]);
    }
}

/// A card batch packed as `Mesh::write_packed_vertex_buffer_data` packs the
/// cell's asset (POSITION, NORMAL, UV_0, UV_1 in `layout`'s order).
fn pack_cards(batch: &Batch, layout: &super::mesh_stream::VertexLayout, bytes: &mut Vec<u8>) {
    use super::mesh_stream::put;
    let [p, n, uv, light] = card_offsets(layout);
    let start = bytes.len();
    bytes.resize(start + batch.p.len() * layout.stride, 0);
    for (k, vertex) in (start..bytes.len()).step_by(layout.stride).enumerate() {
        put(bytes, vertex + p, batch.p[k]);
        put(bytes, vertex + n, batch.n[k]);
        put(bytes, vertex + uv, batch.uv[k]);
        put(bytes, vertex + light, batch.light_uv[k]);
    }
}

struct FlashCell {
    center: Vec3,
    instances: u32,
    eligible: Vec<usize>,
}

#[derive(Clone, Copy)]
struct FlashEvent {
    anchor: super::flash_fixture::Anchor,
    born: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct FlashCadence {
    pending: f32,
}

impl FlashCadence {
    fn advance(&mut self, elapsed: f32, population: Option<u32>) -> usize {
        // Each update retains the time left after emitting attempted flashes.
        self.pending += elapsed;
        let Some(population) = population else {
            return 0;
        };
        let interval = match population {
            0..=50 => 0.5,
            1000.. => 0.1,
            _ => (0.1_f32 - 0.5) * ((population - 50) as f32 / 950.) + 0.5,
        };
        let mut attempts = 0;
        while interval < self.pending {
            self.pending -= interval;
            attempts += 1;
        }
        attempts
    }
}

#[derive(Clone, Copy)]
struct FlashCheckpoint {
    seconds: f64,
    cadence: FlashCadence,
    random: u32,
}

const FLASH_INITIAL_RANDOM: u32 = 1;
const FLASH_HISTORY_LIMIT: usize = 65_536;

#[derive(Resource)]
struct Flashes {
    segment: u64,
    cadence: FlashCadence,
    last_live_time: f64,
    random: u32,
    history: VecDeque<FlashEvent>,
    schedule: VecDeque<FlashCheckpoint>,
}

/// A flash card's slot and its streamed quad, which changes every frame it
/// shows (F854).
#[derive(Component)]
struct FlashCard(usize, super::mesh_stream::SoupMesh);

impl Flashes {
    fn visible_at(&self, seconds: f64) -> std::ops::Range<usize> {
        let first = self
            .history
            .partition_point(|event| event.born + FLASH_LIFETIME <= seconds);
        let last = self.history.partition_point(|event| event.born <= seconds);
        first..last
    }

    fn remember_schedule(&mut self, seconds: f64) {
        if self.schedule.len() == FLASH_HISTORY_LIMIT {
            self.schedule.pop_front();
        }
        self.schedule.push_back(FlashCheckpoint {
            seconds,
            cadence: self.cadence,
            random: self.random,
        });
    }

    fn cut(&mut self, seconds: f64) {
        let retained = self.history.partition_point(|event| event.born <= seconds);
        self.history.truncate(retained);
        let retained = self.schedule.partition_point(|step| step.seconds <= seconds);
        self.schedule.truncate(retained);
        if let Some(step) = self.schedule.back() {
            self.cadence = step.cadence;
            self.random = step.random;
            self.last_live_time = step.seconds;
        } else {
            self.cadence = FlashCadence::default();
            self.random = FLASH_INITIAL_RANDOM;
            self.last_live_time = 0.;
        }
    }
}

fn install_flash(
    mut commands: Commands,
    prepared: Res<Prepared>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<super::flash_preview::FlashMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    settings: Res<super::graphics::Settings>,
) {
    let Some(dds) = &prepared.flash_dds else {
        return;
    };
    let Ok(image) =
        super::texture_upload::image(dds, settings.sampler(false), RenderAssetUsages::default())
    else {
        eprintln!("crowd camera flash texture could not be decoded");
        return;
    };
    let handle = materials.add(super::flash_preview::FlashMaterial {
        map: images.add(image),
    });
    commands.insert_resource(Flashes {
        segment: 0,
        cadence: FlashCadence::default(),
        last_live_time: 0.,
        random: FLASH_INITIAL_RANDOM,
        history: VecDeque::new(),
        schedule: VecDeque::new(),
    });
    for index in 0..10 {
        commands.spawn((
            Name::new("crowd/source-camera-flash"),
            FlashCard(index, default()),
            // Its own asset (the pulse rewrites it in place) with the flash's
            // layout, so the warm-up builds the flash pipelines under the cover.
            Mesh3d(meshes.add(super::flash_preview::idle_mesh())),
            MeshMaterial3d(handle.clone()),
            // The pulse owns a tiny changing view-facing mesh.
            bevy::camera::visibility::NoFrustumCulling,
            Visibility::Hidden,
            Transform::IDENTITY,
            NotShadowCaster,
        ));
    }
}

fn flash_draw(state: &mut u32, count: usize) -> usize {
    *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    ((*state >> 16) & 0x7fff) as usize % count
}

// Source constructor: 40–100 m at the reference angle, 50–1000 actors,
// intervals .5–.1 and .15 lifetime. The flash job receives the full vertical
// field of view before scene projection halves it (0x0063A819–0x0063A84D).
const FLASH_LIFETIME: f64 = f32::from_bits(0x3e19_999a) as f64;
const FLASH_REFERENCE_ANGLE: f32 = f32::from_bits(0x3f75_be0b);

fn flash_origin(position: Vec3, [x, z]: [f32; 2], hands: near::Hands, random: &mut u32) -> Vec3 {
    // At emission, use the saved placement axes. The flash remains at
    // this world point even if the actor changes poses or detail.
    let local = match hands {
        [Some(left), Some(right)] => [left, right][flash_draw(random, 2)],
        [Some(one), None] | [None, Some(one)] => one,
        [None, None] => Vec3::Y * 1.7,
    };
    position
        + Vec3::new(
            x * local.x - z * local.z,
            local.y,
            z * local.x + x * local.z,
        )
}

fn update_flash(
    (prepared, clock, replay): (Res<Prepared>, Res<CrowdClock>, Option<Res<super::replay::Replay>>),
    (mut live, reactions): (ResMut<NearRuntime>, Res<near::recoil::History>),
    mut flashes: Option<ResMut<Flashes>>,
    mut cell_indices: Local<Vec<usize>>,
    view: Single<(&Transform, &Projection), With<super::ViewerCamera>>,
    mut cards: Query<
        (Entity, &mut FlashCard, &mut Transform, &mut Visibility, &mut Mesh3d),
        Without<super::ViewerCamera>,
    >,
    (mut meshes, stream): (ResMut<Assets<Mesh>>, Option<Res<super::mesh_stream::MeshStream>>),
) {
    let Some(flashes) = flashes.as_deref_mut() else {
        return;
    };
    let (camera, projection) = *view;
    let eye = camera.translation;
    let now = clock.seconds;
    if flashes.segment != clock.segment {
        flashes.segment = clock.segment;
        flashes.cadence = FlashCadence::default();
        flashes.last_live_time = 0.;
        flashes.random = FLASH_INITIAL_RANDOM;
        flashes.history.clear();
        flashes.schedule.clear();
    }
    if !clock.replaying && now < flashes.last_live_time {
        // A Flashback cut abandons future effects along with future car state.
        flashes.cut(now);
    }
    // A saved replay has no race behind it whose flashes it could show: the
    // stands flash as it plays, and again the same on a rewind.
    let saved = replay.is_some_and(|r| r.is_saved());
    if saved && now - flashes.last_live_time > 1. {
        flashes.last_live_time = now;
    }
    let elapsed = (now - flashes.last_live_time) as f32;
    if (saved || !clock.replaying) && elapsed > 0. {
        flashes.last_live_time = now;
        let angle = match projection {
            Projection::Perspective(perspective)
                if perspective.fov > 0. && perspective.fov < std::f32::consts::PI =>
            {
                perspective.fov
            }
            _ => FLASH_REFERENCE_ANGLE,
        };
        let scale = FLASH_REFERENCE_ANGLE / angle;
        let distance = (40. * scale)..=(100. * scale);
        let cone = angle.cos();
        let forward = camera.forward();
        cell_indices.clear();
        cell_indices.extend(
            prepared.flash_cells.iter().enumerate().filter_map(|(index, cell)| {
                let delta = cell.center - eye;
                let length = delta.length();
                (distance.contains(&length) && delta.dot(*forward) >= cone * length).then_some(index)
            }).take(1000),
        );
        let population = (!cell_indices.is_empty()).then(|| {
            cell_indices.iter().map(|&index| prepared.flash_cells[index].instances).sum()
        });
        for _ in 0..flashes.cadence.advance(elapsed, population) {
            let index = cell_indices[flash_draw(&mut flashes.random, cell_indices.len())];
            let cell = &prepared.flash_cells[index];
            if !cell.eligible.is_empty() && flashes.visible_at(now).len() < 10 {
                let index = cell.eligible[flash_draw(&mut flashes.random, cell.eligible.len())];
                let row = &prepared.rows[index];
                let hands = prepared.actors[row.material]
                    .as_ref()
                    .map_or([None; 2], |model| {
                        let (choice, age) = live.actions.current(
                            &model.body,
                            row.material,
                            index,
                            row.position,
                            &clock,
                            &reactions,
                        );
                        model.body.flash_hands(now, choice, age, index)
                    });
                let position =
                    flash_origin(row.position, row.orientation, hands, &mut flashes.random);
                if flashes.history.len() == FLASH_HISTORY_LIMIT {
                    flashes.history.pop_front();
                }
                flashes.history.push_back(FlashEvent {
                    anchor: super::flash_fixture::Anchor {
                        source_index: index as u32,
                        source_cell: row.cell,
                        position: position.to_array(),
                    },
                    born: now,
                });
            }
        }
        // Retain the elapsed remainder as well as random choices, including
        // updates that did not find an eligible flash.
        flashes.remember_schedule(now);
    }

    let active = flashes.visible_at(now);
    let up = (*camera.up()).to_array();
    for (entity, mut card, mut transform, mut visibility, mut handle) in &mut cards {
        *visibility = Visibility::Hidden;
        let index = active.start + card.0;
        if index >= active.end {
            continue;
        }
        let Some(event) = flashes.history.get(index) else {
            continue;
        };
        let phase = ((now - event.born) / FLASH_LIFETIME) as f32;
        if let Ok((mesh, center)) =
            super::flash_preview::event_mesh(event.anchor, eye.to_array(), up, phase)
        {
            if let Some(added) =
                card.1
                    .update(mesh, &handle.0, entity, &mut meshes, stream.as_deref())
            {
                handle.0 = added;
            }
            transform.translation = center;
            *visibility = Visibility::Visible;
        }
    }
}
/// Called by ordinary rendered driving. Routes with no standing population
/// need no crowd material registration or asset lookup.
#[derive(Resource)]
struct CardLighting {
    initial: BillboardLight,
    standing: BillboardLight,
    timeline: bool,
    /// The sun `route.clm` was made for.
    baked: Option<Vec3>,
}

/// Present when the card lights follow the race clock. The card and standing materials
/// bind [`CARD_LIGHT`] and [`STANDING_LIGHT`], so the clock writes those two buffers only.
#[derive(Resource)]
struct TimelineCards;

/// The sun direction the route's stored shade belongs to. The two files come
/// from the same layer: a mod that changes only the light keeps the shade the
/// installation made for its own sun, one that brings `route.clm` too made it
/// for the sun it ships.
fn baked_sun(root: &Path, route: &Route, used: &Environment) -> Option<Vec3> {
    use grid_formats::{game_fs, track_environment};
    use grid_tools::install::resolve_case;
    let shade = resolve_case(root, &route.file("route.clm"));
    let sun = if game_fs::resolve(&shade).as_ref() == shade.as_path() {
        [route.file("lighting.xml"), route.track_file("lighting.xml")]
            .iter()
            .find_map(|file| std::fs::read(resolve_case(root, file)).ok())
            .and_then(|bytes| track_environment::read_lighting(&bytes).ok())
            .and_then(|lighting| lighting.sun())
    } else {
        used.lighting.sun()
    };
    let [height_degrees, rotation_degrees] = sun?;
    Some(Vec3::from_array(Sun { height_degrees, rotation_degrees }.direction_to_light()))
}

/// Share of the live sun's shadow in a person's light, 0 to 1, by the angle
/// between the sun now and the one the stored shade was made for. It rises
/// from 2 to 8 degrees, so a clock that moves the sun changes nobody at once.
fn live_shade(baked: Option<Vec3>, now: Vec3) -> f32 {
    let Some(baked) = baked else { return 1. };
    let degrees = baked.angle_between(now).to_degrees();
    if degrees.is_finite() { smoothstep(2., 8., degrees) } else { 0. }
}

fn smoothstep(low: f32, high: f32, at: f32) -> f32 {
    let t = ((at - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn set_card_sun(
    mut light: BillboardLight,
    rgb: EffectiveLighting,
    angles: Sun,
) -> BillboardLight {
    light.sun = Vec3::from_array(rgb.sun).extend(light.sun.w);
    light.back = Vec3::from_array(rgb.back).extend(1.);
    light.ambient = Vec3::from_array(rgb.ambient).extend(light.ambient.w);
    light.direction = Vec3::from_array(angles.direction_to_light()).extend(light.direction.w);
    light
}

fn install_card_lighting(
    app: &mut App,
    root: &Path,
    route: &Route,
    prepared: &mut Prepared,
) -> AnyResult<()> {
    let environment = Environment::for_route(root, route)?;
    let raw = &environment.lighting;
    let [height_degrees, rotation_degrees] = raw.sun().ok_or("crowd lighting sun angles missing")?;
    let angles = Sun { height_degrees, rotation_degrees };
    let (_, rgb) = PackedLighting::from_static(raw)?.resolve(Mode::None, None, 0.)?;
    let fog = Vec3::from_array(raw.rgb("fogColour").unwrap_or([0.; 3]))
        * raw.scalar("fogColourBrightness").unwrap_or(1.);
    let defaults = BillboardLight {
        sun: Vec3::ZERO.extend(raw.scalar("shadow_strength").unwrap_or(1.)),
        ambient: Vec3::ZERO.extend(raw.scalar("fogDistance").unwrap_or(0.)),
        direction: Vec3::ZERO.extend(raw.scalar("fogDensityCap").unwrap_or(0.)),
        fog: fog.extend(0.),
        ..default()
    };
    let timeline = environment.mode() == Mode::Timeline;
    let mut initial = if timeline {
        let source = app.world().get_resource::<TimelineLighting>()
            .ok_or("crowd lighting timeline unavailable")?;
        let time = super::sky::static_start();
        let (rgb, lights) = source.sample(time)?;
        let light = set_card_sun(defaults, rgb, lights.sun_direction.unwrap_or(angles));
        set_card_fog(light, source.fog(time))
    } else {
        set_card_sun(defaults, rgb, angles)
    };
    if !initial.direction.is_finite() || !initial.fog.is_finite() {
        return Err("nonfinite crowd card lighting".into());
    }
    let path = grid_tools::install::resolve_case(root, &route.file("route.clm"));
    let bytes = super::read(&path)?;
    let grid = grid_formats::shadow_grid::read(&bytes)?;
    let mut shaded = 0;
    for row in &mut prepared.rows {
        if grid.shaded(row.position.x, row.position.z) {
            row.sun_visibility = 0.;
            shaded += 1;
        }
    }
    println!(
        "crowd_card_light source=route.clm shaded={shaded} cards={} timeline={timeline}",
        prepared.rows.len(),
    );
    let baked = baked_sun(root, route, &environment);
    initial.fog.w = live_shade(baked, initial.direction.truncate());
    println!("crowd_card_shade live={:.3} baked_sun={baked:?} sun={:?}", initial.fog.w, initial.direction.truncate());
    let mut standing = initial;
    if timeline {
        let source = app.world().resource::<TimelineLighting>();
        standing.sun.w = source.decal_shadow_strength(super::sky::static_start(), initial.sun.w);
    }
    let mut buffers = app.world_mut().resource_mut::<Assets<ShaderBuffer>>();
    buffers.insert(CARD_LIGHT.id(), shared_uniform::buffer(&initial))?;
    buffers.insert(STANDING_LIGHT.id(), shared_uniform::buffer(&standing))?;
    app.insert_resource(CardLighting { initial, standing, timeline, baked });
    if timeline {
        app.add_systems(PostUpdate, follow_card_lighting);
    }
    Ok(())
}

fn set_card_fog(
    mut light: BillboardLight,
    fog: Option<grid_formats::track_lighting::Fog>,
) -> BillboardLight {
    if let Some(fog) = fog {
        light.ambient.w = fog.distance;
        light.direction.w = fog.density_cap;
        light.fog = (Vec3::from_array(fog.colour) * fog.brightness).extend(light.fog.w);
    }
    light
}

fn follow_card_lighting(
    cards: Option<Res<TimelineCards>>,
    source: Res<TimelineLighting>,
    initial: Res<CardLighting>,
    event: Option<Res<LeMansEvent>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut last_time: Local<Option<f64>>,
) {
    if cards.is_none() {
        return;
    }
    let time = event.as_deref().map_or_else(super::sky::static_start, |event| event.time_of_day);
    if *last_time == Some(time) {
        return;
    }
    *last_time = Some(time);
    let Ok((rgb, lights)) = source.sample(time) else { return };
    let Some(angles) = lights.sun_direction else { return };
    let mut light = set_card_fog(set_card_sun(initial.initial, rgb, angles), source.fog(time));
    if let Some(timeline) = event.as_deref().and_then(|event| event.timeline.as_ref()) {
        light.sun.w = timeline.value("shadow_strength", time).unwrap_or(light.sun.w);
    }
    light.fog.w = live_shade(initial.baked, light.direction.truncate());
    let mut standing = light;
    standing.sun.w = source.decal_shadow_strength(time, initial.standing.sun.w);
    shared_uniform::set(&mut buffers, &CARD_LIGHT, &light);
    shared_uniform::set(&mut buffers, &STANDING_LIGHT, &standing);
}

pub(crate) fn install_route(app: &mut App, root: &Path, route: &Route) -> AnyResult<()> {
    match grid_formats::game_fs::metadata(root.join(route.file("crowd_standing.bin"))) {
        Ok(_) => {
            let flags = app.world().contains_resource::<super::replay::Replay>();
            let mut prepared = prepare_scene(root, route, flags)?;
            if !prepared.rows.is_empty()
                && let Err(error) = install_card_lighting(app, root, route, &mut prepared)
            {
                eprintln!("crowd card lighting falls back to scene lighting: {error}");
            }
            install(app, prepared)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_shade_gives_way_as_the_sun_leaves_its_place() {
        let at = |degrees: f32| Quat::from_rotation_x(degrees.to_radians()) * Vec3::Y;
        let live = |degrees| live_shade(Some(at(0.)), at(degrees));
        assert_eq!(live(0.), 0.);
        assert_eq!(live(1.9), 0.);
        assert!((live(5.) - 0.5).abs() < 0.01);
        assert_eq!(live(8.1), 1.);
        assert_eq!(live(170.), 1.);
        assert_eq!(live_shade(None, Vec3::Y), 1.);
    }

    #[test]
    fn a_low_sun_carries_a_shadow_further_up_to_a_limit() {
        assert_eq!(shadow_sweep(Vec3::NEG_Y), Vec3::ZERO);
        let half = shadow_sweep(Vec3::new(1., -1., 0.).normalize());
        assert!((half - Vec3::new(PERSON_MAX.y, 0., 0.)).length() < 1e-4);
        assert!((shadow_sweep(Vec3::new(1., -0.05, 0.).normalize()).length() - 12.).abs() < 1e-3);
        assert_eq!(shadow_sweep(Vec3::new(1., 0.1, 0.).normalize()), Vec3::ZERO);
    }

    fn billboard_fixture() -> (Prepared, Spec) {
        let spec = Spec {
            card: crowd_preview::Spec {
                uv: [0.5, 0.25, 0.75, 0.5],
                dimensions: [0.6, 1.4],
                colours: [Vec4::ONE; 3],
                instance_scale: [1., 1.],
            },
            phase_degrees: 0.,
            speed_degrees: 120.,
            max_radians: 1.375_f32.to_radians(),
        };
        let source = Prepared {
            rows: vec![Row {
                position: Vec3::new(3., 4., 5.),
                orientation: [0., 1.],
                opaque: 0.,
                cell: 0,
                source: [0, 0],
                material: 0,
                has_camera: false,
                sun_visibility: 0.,
                standing_appearance: (3 << 8) | (1 << 10),
                standing_scale: None,
            }],
            specs: vec![spec.clone()],
            diffuse: Vec::new(),
            tint: Vec::new(),
            region: "test".to_owned(),
            atlas: "test".to_owned(),
            total: 1,
            omitted: Vec::new(),
            flash_dds: None,
            flash_cells: Vec::new(),
            regular_cells: Vec::new(),
            regular_rows: Vec::new(),
            regular_runs: Vec::new(),
            regular_seats: Vec::new(),
            far_cards: vec![None; 1],
            standing_palettes: Vec::new(),
            appearance_cards: vec![None, Some(spec.clone())],
            actors: Vec::new(),
            walkers: Vec::new(),
            skin_only: Vec::new(),
            sides: vec![false],
            flags: None,
            cast: whole_body::Cast::default(),
        };
        let mut fallback = spec;
        fallback.card.uv = [0., 0., 1., 1.];
        (source, fallback)
    }

    #[test]
    fn live_billboard_deforms_only_the_top_and_keeps_its_saved_footing() {
        let (source, spec) = billboard_fixture();
        let eye = Vec3::new(3., 5., 10.);
        let a = make_batch(&source, &[0], &spec, eye, 0., Some(1.), &[]).unwrap();
        let b = make_batch(&source, &[0], &spec, eye, 0.5, Some(1.), &[]).unwrap();
        assert_eq!(a.uv, b.uv);
        assert_eq!(a.uv, [[0.75, 0.5], [0.75, 0.25], [0.5, 0.5], [0.5, 0.25]]);
        assert_eq!(a.light_uv, vec![[0., 511.]; 4]);
        let foot = source.rows[0].position;
        let middle = make_batch(&source, &[0], &spec, foot + Vec3::Z * 230., 0., Some(1.), &[]).unwrap();
        let outside = make_batch(&source, &[0], &spec, foot + Vec3::Y * 250., 0., Some(1.), &[]).unwrap();
        assert_eq!(middle.light_uv, vec![[0., 383.]; 4]);
        assert!(outside.p.is_empty());
        let narrow = make_batch(&source, &[0], &spec, foot + Vec3::Z * 250., 0., Some(0.5), &[]).unwrap();
        assert_eq!(narrow.light_uv, vec![[0., 511.]; 4]);
        assert_eq!(a.light_uv, b.light_uv);
        assert_eq!(cell_indices(a.p.len()), [0, 1, 2, 3, 2, 1]);
        assert_eq!(cell_indices(b.p.len()), cell_indices(a.p.len()));
        assert_eq!(a.p[0], b.p[0]);
        assert_eq!(a.p[2], b.p[2]);
        assert_ne!(a.p[1], b.p[1]);
        assert_ne!(a.p[3], b.p[3]);
        let footing = (Vec3::from_array(b.p[0]) + Vec3::from_array(b.p[2])) * 0.5;
        assert_eq!(footing, source.rows[0].position);
    }

    #[test]
    fn card_stance_rotates_before_scaling_and_repeats_across_placements_and_seeks() {
        let (mut source, fallback) = billboard_fixture();
        let mut second = source.rows[0].clone();
        second.position += Vec3::Z * 2.;
        second.standing_scale = Some([2., 0.5]);
        source.rows.push(second);
        let eye = Vec3::new(3., 5., 10.);
        let sample = |t| make_batch(&source, &[0, 1], &fallback, eye, t, Some(1.), &[]).unwrap();
        let peak = sample(0.75);
        let opposite = sample(2.25);
        assert_eq!(peak.p, sample(3.75).p);
        assert_eq!(peak.p, sample(0.75).p);
        for (i, [sx, sy]) in [[1., 1.], [2., 0.5]].into_iter().enumerate() {
            let local = |batch: &Batch, corner: usize| {
                let d = Vec3::from_array(batch.p[i * 4 + corner]) - source.rows[i].position;
                Vec2::new(-d.x / sx, d.y / sy)
            };
            let a = local(&peak, 1);
            let b = local(&peak, 3);
            assert!((a.distance(b) - 0.6).abs() < 1e-6);
            assert!(((b - a).to_angle().to_degrees() - 1.375).abs() < 0.0002);
            assert!((a.x + local(&opposite, 3).x).abs() < 1e-6);
            assert!((a.length_squared() - (1.4 * 1.4 + 0.3 * 0.3)).abs() < 3e-6);
        }
    }

    #[test]
    fn streamed_cell_reuses_vertices_without_carrying_over_previous_cards() {
        let (source, spec) = billboard_fixture();
        let eye = Vec3::new(3., 5., 10.);
        // Simulate a reused cell after a larger one, an invalid view, a live
        // replacement and a fully faded frame. No stale attributes may leak.
        let frame = CardFrame {
            source: &source,
            eye,
            seconds: 0.5,
            distance_scale: Some(1.),
            authored_coverage: &[Some(128)],
            turns: &Turns::new(),
        };
        let mut scratch = Batch::default();
        fill_cards(&mut scratch, [0, 0].into_iter(), &spec, &frame).unwrap();
        let storage = scratch.p.as_ptr();
        let invalid = CardFrame { eye: Vec3::NAN, ..frame };
        assert!(fill_cards(&mut scratch, [0].into_iter(), &spec, &invalid).is_err());
        let faded = CardFrame { authored_coverage: &[Some(0)], ..frame };
        fill_cards(&mut scratch, [0].into_iter(), &spec, &faded).unwrap();
        assert!(scratch.p.is_empty());
        pad_cards(&mut scratch, 2);
        fill_cards(&mut scratch, [0].into_iter(), &spec, &frame).unwrap();
        pad_cards(&mut scratch, 2);
        assert!(scratch.indices.is_empty());
        assert_eq!(scratch.p.as_ptr(), storage);
        assert_eq!(cell_indices(scratch.p.len()), [0, 1, 2, 3, 2, 1, 4, 5, 6, 7, 6, 5]);
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let mut expected = make_batch(&source, &[0], &spec, eye, 0.5, Some(1.), &[]).unwrap();
        expected.light_uv = vec![[0., 384.]; 4];
        pad_cards(&mut expected, 2);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, expected.p);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, expected.n);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, expected.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, expected.light_uv);
        let mut bytes = vec![];
        let layout = crate::mesh_stream::VertexLayout::of(&mesh);
        pack_cards(&scratch, &layout, &mut bytes);
        assert_eq!(bytes, mesh.create_packed_vertex_buffer_data());
        let mut written = vec![7; 3];
        for (stale, frame) in [(3, &frame), (8 * layout.stride, &frame)] {
            assert_eq!(written.len(), stale);
            write_cards(&mut written, [0].into_iter(), &spec, frame, &layout, 2).unwrap();
            assert_eq!(written, bytes);
        }
        assert!(write_cards(&mut written, [0].into_iter(), &spec, &invalid, &layout, 2).is_err());
    }

    /// The cards of 3,000 random people, written at once, have the bits the
    /// first version gave: a sway per person, four corners each on its own.
    #[test]
    fn written_cards_equal_the_first_version() {
        fn first_version(p: Vec3, s: &crowd_preview::Spec, eye: Vec3, scale: [f32; 2], turn: Vec2) -> Vec<f32> {
            let d = eye - p;
            let len = d.x.hypot(d.z);
            let right = Vec3::new(-d.z / len, 0., d.x / len);
            let forward = Vec3::new(d.x / len, 0., d.z / len);
            let half_width = s.dimensions[0] * 0.5;
            let mut out = Vec::new();
            for (x, y, u, v) in [
                (-half_width, 0., s.uv[2], s.uv[3]),
                (-half_width, s.dimensions[1], s.uv[2], s.uv[1]),
                (half_width, 0., s.uv[0], s.uv[3]),
                (half_width, s.dimensions[1], s.uv[0], s.uv[1]),
            ] {
                let corner = Vec2::new(x, y);
                let corner = if y == 0. { corner } else { turn.rotate(corner) };
                let at = p + right * corner.x * scale[0] + Vec3::Y * corner.y * scale[1];
                let normal = (forward + right * (4. * x.signum())).normalize();
                out.extend(at.to_array().into_iter().chain(normal.to_array()).chain([u, v]));
            }
            out
        }
        let mut state = 11u32;
        let mut random = |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        let (mut source, _) = billboard_fixture();
        let spec = |r: &mut dyn FnMut(u32) -> u32| Spec {
            card: crowd_preview::Spec {
                uv: std::array::from_fn(|_| r(1000) as f32 / 1000.),
                dimensions: [0.3 + r(100) as f32 / 100., 1. + r(100) as f32 / 100.],
                colours: [Vec4::ONE; 3],
                instance_scale: [0.8 + r(50) as f32 / 100., 0.8 + r(50) as f32 / 100.],
            },
            phase_degrees: f64::from(r(360)),
            speed_degrees: f64::from(r(300)),
            max_radians: r(300) as f32 / 1000.,
        };
        let fallback = spec(&mut random);
        source.appearance_cards = (0..40).map(|i| (i % 5 != 0).then(|| spec(&mut random))).collect();
        let row = source.rows[0].clone();
        source.rows = (0..3000)
            .map(|_| {
                let mut row = row.clone();
                row.position = Vec3::new(random(4000) as f32 / 10. - 200., random(100) as f32 / 10., random(4000) as f32 / 10. - 200.);
                row.standing_appearance = random(45) << 10;
                row.standing_scale = (random(2) == 0).then(|| [0.7 + random(60) as f32 / 100., 0.7 + random(60) as f32 / 100.]);
                row.sun_visibility = random(2) as f32;
                row
            })
            .collect();
        let authored: Vec<_> = (0..3000).map(|_| (random(3) == 0).then(|| random(256) as u8)).collect();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0f32; 3]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32; 3]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0f32; 2]; 4]);
        let layout = crate::mesh_stream::VertexLayout::of(&mesh);
        for (eye, seconds) in [(Vec3::new(3., 2., 1.), 0.), (Vec3::new(-80., 6., 40.), 12.37), (source.rows[5].position + Vec3::Y, 731.9)] {
            let frame = CardFrame {
                source: &source, eye, seconds, distance_scale: Some(1.), authored_coverage: &authored, turns: &Turns::new(),
            };
            let mut expected = Vec::new();
            for (i, row) in source.rows.iter().enumerate() {
                let coverage = card_coverage(&frame, i);
                if coverage == 0. {
                    continue;
                }
                let (spec, palette) = card_appearance(&source, row, &fallback);
                let d = eye - row.position;
                let flat = Vec3::new(d.x, 0., d.z);
                let at = if flat.length_squared() < 1e-8 { row.position + flat.try_normalize().unwrap_or(Vec3::Z) } else { eye };
                let scale = row.standing_scale.unwrap_or(spec.card.instance_scale);
                let light = [row.sun_visibility, ((palette << 8) | (coverage * 255.).round() as u32) as f32];
                for vertex in first_version(row.position, &spec.card, at, scale, spec.rotation(seconds)).chunks(8) {
                    expected.extend(vertex.iter().chain(&light).flat_map(|v| v.to_le_bytes()));
                }
            }
            assert!(expected.len() > 1000 * 160 && expected.len() < 3000 * 160);
            for _ in 0..3000 - expected.len() / 160 {
                for _ in 0..4 {
                    expected.extend([0f32, 0., 0., 0., 1., 0., 0., 0., 0., 0.].iter().flat_map(|v| v.to_le_bytes()));
                }
            }
            let mut written = Vec::new();
            write_cards(&mut written, 0..3000, &fallback, &frame, &layout, 3000).unwrap();
            assert!(written == expected, "eye {eye}");
        }
    }

    #[test]
    fn an_unseen_cell_gets_its_cards_when_it_is_drawn_again() {
        use crate::mesh_stream::{MeshStream, VertexLayout};
        use bevy::camera::visibility::SetViewVisibility;

        bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (source, spec) = billboard_fixture();
        let mut fresh = make_batch(&source, &[0], &spec, Vec3::new(9., 5., 5.), 0., None, &[]).unwrap();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, std::mem::take(&mut fresh.p));
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, std::mem::take(&mut fresh.n));
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, std::mem::take(&mut fresh.uv));
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, std::mem::take(&mut fresh.light_uv));
        let layout = VertexLayout::of(&mesh);
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<MeshStream>()
            .init_resource::<CrowdClock>()
            .init_resource::<NearRuntime>()
            .insert_resource(source)
            .add_systems(Update, (update_cards, draw_cards).chain());
        let camera = app
            .world_mut()
            .spawn((crate::ViewerCamera, Transform::from_xyz(3., 5., 10.), Projection::default()))
            .id();
        let mut spawn = |seen: ViewVisibility| {
            let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh.clone());
            let cell = CardCell {
                material: 0, rows: vec![0], min: Vec3::new(2., 4., 4.), max: Vec3::new(4., 6., 6.),
                last_frame: u64::MAX, last_eye: Vec3::ZERO, last_scale: None, omitted: Vec::new(),
                standing_coverage: Vec::new(), stale: false, bytes: Vec::new(), pending: false,
            };
            (app.world_mut().spawn((Mesh3d(mesh.clone()), cell, Visibility::Inherited, seen)).id(), mesh.id())
        };
        let (_, near) = spawn(ViewVisibility::VISIBLE);
        let (far_entity, far) = spawn(ViewVisibility::HIDDEN);
        let queued = |app: &App, mesh| app.world().resource::<MeshStream>().queued(mesh);
        app.update();
        let first = queued(&app, near).expect("the cell in view is written");
        assert!(queued(&app, far).is_none());
        app.world_mut().get_mut::<Transform>(camera).unwrap().translation = Vec3::new(9., 5., 5.);
        app.world_mut().get_mut::<ViewVisibility>(far_entity).unwrap().set_visible();
        app.update();
        let (now, late) = (queued(&app, near).unwrap(), queued(&app, far).unwrap());
        assert_eq!(now, late);
        assert_ne!(now, first);
        assert_eq!(now.len(), 4 * layout.stride);
    }

    #[test]
    fn streamed_cards_equal_the_packed_asset() {
        let batch = Batch {
            p: (0..8).map(|i| [i as f32, 0.5 * i as f32, -1.25]).collect(),
            n: (0..8).map(|i| [0., 1., i as f32 * 0.1]).collect(),
            uv: (0..8).map(|i| [i as f32 * 0.125, 1.]).collect(),
            light_uv: (0..8).map(|i| [f32::from(u8::from(i < 4)), 0.]).collect(),
            indices: vec![0, 1, 2, 3, 2, 1, 4, 5, 6, 7, 6, 5],
        };
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, batch.p.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, batch.n.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, batch.uv.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, batch.light_uv.clone());
        mesh.insert_indices(Indices::U32(batch.indices.clone()));
        let layout = crate::mesh_stream::VertexLayout::of(&mesh);
        let expected = mesh.create_packed_vertex_buffer_data();
        let mut streamed = vec![7];
        pack_cards(&batch, &layout, &mut streamed);
        assert_eq!(streamed[0], 7);
        assert_eq!(&streamed[1..], &expected[..]);
    }

    #[test]
    fn walking_pose_seeks_and_holds_the_native_loop_endpoint() {
        use crowd_placements::{PositionKey, YawKey};

        let actor = Walker::new(
            MovingActor {
                cell: 0,
                positions: (0..101)
                    .map(|i| PositionKey {
                        seconds: i as f32,
                        position: [i as f32, 0., 0.],
                    })
                    .collect(),
                yaws: vec![
                    YawKey {
                        seconds: 2.,
                        degrees: 10.,
                    },
                    YawKey {
                        seconds: 0.,
                        degrees: 350.,
                    },
                ],
            },
            0,
            0.5,
        );
        let at_start = actor.pose(0.);
        let at_turn = actor.pose(2.);
        assert_eq!(at_start, (Vec3::ZERO, 350.));
        assert_eq!(at_turn, (Vec3::X, 360.));
        assert_eq!(actor.pose(198.), (Vec3::X * 99., 10.));
        assert_eq!(actor.pose(396.), (Vec3::X * 99., 10.));
        assert_eq!(actor.pose(200.), at_turn);
        assert_eq!(actor.pose(-2.), (Vec3::X * 98., 10.));
        assert_eq!(actor.pose(0.), at_start);
    }

    #[test]
    fn a_walker_faces_along_its_path() {
        // A path whose yaw is 0 leads towards -Z in the original's data.
        let ahead = |degrees: f32| {
            let key = crowd_placements::YawKey { seconds: 0., degrees };
            let position = crowd_placements::PositionKey { seconds: 0., position: [0.; 3] };
            Walker::new(MovingActor { cell: 0, positions: vec![position], yaws: vec![key] }, 0, 1.).place(0.).1 * Vec3::Z
        };
        assert!(ahead(0.).abs_diff_eq(-Vec3::Z, 1e-6));
        assert!(ahead(90.).abs_diff_eq(-Vec3::X, 1e-6));
        // The same pair on a standing person gives the same way.
        assert!((facing([-1., 0.]) * Vec3::Z).abs_diff_eq(-Vec3::Z, 1e-6));
    }

    /// How much of the way walked the body faces along it: 1 is always
    /// ahead, -1 backwards. Also the way's length and the time of walking.
    pub(super) fn walked_ahead(walker: &Walker) -> (f32, f32, f32) {
        let (mut ahead, mut length, mut time) = (0., 0., 0.);
        let step = 0.1 / f64::from(walker.rate);
        for i in 0..(walker.period / 0.1) as u32 {
            let ((a, yaw), (b, _)) = (walker.place(f64::from(i) * step), walker.place(f64::from(i + 1) * step));
            let way = (b - a).with_y(0.);
            // Detroit's paths jump back 150 m to their start in 0.2 s.
            if (0.02..0.5).contains(&way.length()) {
                ahead += way.dot(yaw * Vec3::Z);
                length += way.length();
                time += 0.1;
            }
        }
        (ahead / length, length, time)
    }

    #[test]
    fn flash_uses_placement_axes_and_draws_only_for_two_available_hands() {
        let base = Vec3::new(1., 2., 3.);
        let mut state = 1;
        let mut emit = |hands| flash_origin(base, [0., 1.], hands, &mut state);
        assert_eq!(emit([None; 2]), base + Vec3::Y * 1.7);
        assert_eq!(emit([Some(Vec3::X), None]), base + Vec3::Z);
        assert_eq!(emit([None, Some(Vec3::Z)]), base - Vec3::X);
        assert_eq!(state, 1);
        let both = [Some(Vec3::X), Some(Vec3::Z)];
        assert_eq!(
            flash_origin(base, [0., 1.], both, &mut state),
            base - Vec3::X
        );
        assert_eq!(
            flash_origin(base, [0., 1.], both, &mut state),
            base - Vec3::X
        );
        assert_eq!(
            flash_origin(base, [0., 1.], both, &mut state),
            base + Vec3::Z
        );
    }

    #[test]
    fn replay_flashes_seek_both_directions_and_flashback_drops_the_future() {
        let event = |born| FlashEvent {
            born,
            anchor: super::super::flash_fixture::Anchor {
                source_index: 0,
                source_cell: 0,
                position: [0.; 3],
            },
        };
        let mut flashes = Flashes {
            segment: 0,
            cadence: FlashCadence::default(),
            last_live_time: 1.4,
            random: 1,
            history: [event(1.0), event(1.1), event(1.4)].into(),
            schedule: VecDeque::new(),
        };
        assert_eq!(flashes.visible_at(1.12), 0..2);
        assert_eq!(flashes.visible_at(1.41), 2..3);
        assert_eq!(flashes.visible_at(1.03), 0..1);
        assert_eq!(flashes.visible_at(1.25), 1..2);
        flashes.cut(1.12);
        assert_eq!(flashes.history.len(), 2);
        assert!(flashes.visible_at(1.41).is_empty());
        assert_eq!(flashes.visible_at(1.12), 0..2);
    }

    #[test]
    fn interval_boundary_is_strict_and_retains_the_remainder() {
        let mut cadence = FlashCadence::default();
        assert_eq!(cadence.advance(0.5, Some(50)), 0);
        assert_eq!(cadence.advance(0.125, Some(50)), 1);
        assert_eq!(cadence.pending, 0.125);
        assert_eq!(cadence.advance(0.375, Some(50)), 0);
        assert_eq!(cadence.advance(0.125, Some(50)), 1);
        assert_eq!(cadence.pending, 0.125);
    }

    #[test]
    fn a_new_view_uses_its_own_population_and_consumes_outstanding_attempts() {
        let mut cadence = FlashCadence::default();
        assert_eq!(cadence.advance(0.25, None), 0);
        assert_eq!(cadence.advance(0.125, Some(51)), 0);
        assert_eq!(cadence.advance(0.140625, Some(1000)), 5);
        assert!((cadence.pending - 0.015625).abs() < f32::EPSILON);
        assert_eq!(FlashCadence::default().advance(0.1, Some(1000)), 0);
    }

    #[test]
    fn restoring_a_checkpoint_preserves_time_between_attempts() {
        let mut cadence = FlashCadence::default();
        assert_eq!(cadence.advance(0.0625, Some(1000)), 0);
        let checkpoint = cadence;
        assert_eq!(cadence.advance(0.25, Some(1000)), 3);
        cadence = checkpoint;
        assert_eq!(cadence.advance(0.03125, Some(1000)), 0);
        assert_eq!(cadence.advance(0.03125, Some(1000)), 1);
    }

    #[test]
    fn flashback_resumes_the_last_retained_attempt_even_if_it_emitted_nothing() {
        let mut flashes = Flashes {
            segment: 0,
            cadence: FlashCadence::default(),
            last_live_time: 0.,
            random: FLASH_INITIAL_RANDOM,
            history: VecDeque::new(),
            schedule: VecDeque::new(),
        };
        let mut previous = 0.;
        for (now, population) in [(0.1, Some(1000)), (0.4, Some(50)), (0.9, Some(400))] {
            for _ in 0..flashes.cadence.advance((now - previous) as f32, population) {
                flash_draw(&mut flashes.random, 21);
            }
            flashes.remember_schedule(now);
            previous = now;
        }
        let retained = flashes.schedule[1];
        assert_eq!(retained.seconds, 0.4);
        let mut expected_random = retained.random;
        let future_choice = flash_draw(&mut expected_random, 21);
        flashes.cut(0.45);
        assert!(flashes.history.is_empty());
        assert_eq!(flashes.schedule.len(), 2);
        assert_eq!(flashes.cadence, retained.cadence);
        assert_eq!(flashes.last_live_time, retained.seconds);
        assert_eq!(flashes.random, retained.random);
        assert_eq!(flash_draw(&mut flashes.random, 21), future_choice);
        flashes.cut(0.05);
        assert!(flashes.schedule.is_empty());
        assert_eq!(flashes.cadence, FlashCadence::default());
        assert_eq!(flashes.random, FLASH_INITIAL_RANDOM);
        assert_eq!(flashes.last_live_time, 0.);
    }

    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_three_regions_prepare_standing_crowds_and_flash_sources() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        for (route, region, total, drawn) in [
            ("tracks/europe/donington/route_0", "europe", 16189, 16165),
            ("tracks/usa/detroit/route_8", "usa", 6854, 6849),
            ("tracks/japan/shibuya/route_0", "japan", 15422, 15421),
        ] {
            let route = Route::new(route).unwrap();
            let p = prepare(&root, &route).unwrap();
            assert_eq!(p.region, region);
            assert_eq!(p.total, total);
            assert_eq!(p.rows.len(), drawn);
            let cards = p.appearance_cards.iter().flatten().collect::<Vec<_>>();
            assert!(cards.len() >= 2 && cards.iter().all(|s| {
                s.speed_degrees == 120. && s.max_radians == 1.375_f32.to_radians()
            }));
            assert!(cards.iter().any(|s| s.phase_degrees != cards[0].phase_degrees));
            assert!(
                p.actors
                    .iter()
                    .flatten()
                    .any(|model| model.body.has_animated_action()),
                "{region}: no distinct source action reached the actor consumer"
            );
            let mut meshes = Assets::<Mesh>::default();
            let mut total = 0;
            let mut reacting = 0;
            let mut action_banks = std::collections::BTreeSet::new();
            let mut schedule = near::actions::Schedule::default();
            for (group, model) in p.actors[..p.specs.len()].iter().enumerate() {
                let Some(model) = model else { continue };
                let active = model.body.recoil_vertices() > 0;
                let shape = model.body.action_shape();
                if shape.0 > 0 {
                    action_banks.insert(shape);
                }
                for level in std::iter::once(&model.body).chain(&model.other_lods) {
                    total += level.frame_vertices() + level.recoil_vertices();
                    assert_eq!(level.recoil_vertices() > 0, active);
                    assert_eq!(level.action_shape(), shape);
                    let mut poses = level.meshes(&mut meshes);
                    let choices = [0., 1.].map(|t| schedule.choose(level, group, 0, t));
                    check_ahead(level, choices, active);
                    if shape.0 > 0 {
                        let at = |t, schedule: &mut near::actions::Schedule| {
                            let expected = schedule.choose(&model.body, group, 0, t).unwrap();
                            assert_eq!(schedule.choose(level, group, 0, t), Some(expected));
                            expected
                        };
                        let mut sample = |t| {
                            let choice = at(t, &mut schedule);
                            let handle =
                                poses.action_pose(level, (choice, None), &mut meshes, None).unwrap();
                            let pos = meshes
                                .get(&handle)
                                .unwrap()
                                .attribute(Mesh::ATTRIBUTE_POSITION)
                                .unwrap();
                            (handle, pos.as_float3().unwrap().to_vec())
                        };
                        let start = sample(0.);
                        let moving = sample(1.);
                        assert_eq!(start.0, moving.0);
                        assert_ne!(start.1, moving.1);
                        assert_eq!(sample(0.), start);
                        let idle = level.flash_hands(0., None, None, 0);
                        let choice = at(1., &mut schedule);
                        let posed = level.flash_hands(1., Some(choice), None, 0);
                        assert!(
                            idle.iter()
                                .chain(&posed)
                                .all(|p| p.is_some_and(|v| v.is_finite()))
                        );
                        assert_eq!(posed, model.body.flash_hands(1., Some(choice), None, 0));
                        if active {
                            assert_eq!(level.flash_hands(1., Some(choice), Some(0.), 0), posed);
                            let incoming = poses
                                .response(level, (0., Some(choice), None), 0, &mut meshes, None)
                                .unwrap();
                            let pos = meshes.get(&incoming).unwrap()
                                .attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
                            assert_eq!(pos, moving.1);
                            let mid = level.flash_hands(1.1, Some(choice), Some(0.1), 0);
                            assert!(mid.iter().all(|p| p.is_some_and(|v| v.is_finite())));
                        }
                    }
                    if !active { continue; }
                    let mut pose = |age| poses.response(level, (age, None, None), 0, &mut meshes, None);
                    let first = pose(0.).unwrap();
                    assert_eq!(pose(0.35), Some(first.clone()));
                    assert!(pose(61.).is_none());
                    let idle = poses.cycle(level, (0., None), false, &mut meshes, None).clone();
                    let pos = |handle: &Handle<Mesh>| {
                        meshes.get(handle).unwrap().attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap()
                    };
                    assert_ne!(pos(&first), pos(&idle));
                    reacting += 1;
                }
            }
            assert!(
                action_banks.contains(&(6, 13)) && action_banks.contains(&(3, 11)),
                "{region}: missing standing variants: {action_banks:?}"
            );
            assert!(
                total <= REGULAR_FRAME_VERTEX_LIMIT && reacting > 0,
                "{region}: {total}, {reacting}"
            );
            assert!(p.diffuse.starts_with(b"DDS "));
            assert!(p.tint.starts_with(b"DDS "));
            assert!(
                p.flash_dds
                    .as_deref()
                    .is_some_and(|d| d.starts_with(b"DDS "))
            );
            let eligible = p
                .flash_cells
                .iter()
                .map(|cell| cell.eligible.len())
                .sum::<usize>();
            assert!(eligible > 0 && eligible <= drawn);
            for (index, cell) in p.flash_cells.iter().enumerate() {
                assert!(cell.eligible.len() <= 300);
                for &row in &cell.eligible {
                    assert_eq!(p.rows[row].cell as usize, index);
                    assert!(p.rows[row].has_camera);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_standing_flag_banks_fit_with_existing_actor_reservations() {
        use crate::replay::{flag_demand::Demand, flag_phase::{Phase, State}};
        use grid_tools::crowd_flags::{Cue, Role};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let shared = grid_tools::tyre_smoke::read_xml(
            &root.join("anims/organism_static_dataset.xml"),
        ).unwrap();
        let props_path = shared_resource(&shared, "pssg", "props").unwrap();
        let definitions_path = shared_resource(&shared, "binary", "props").unwrap();
        let rods = near::flag_rod::Rods::read(
            &grid_formats::game_fs::read(root.join(props_path)).unwrap(),
            &grid_formats::game_fs::read(root.join(definitions_path)).unwrap(), None,
        ).unwrap();
        let mut meshes = Assets::<Mesh>::default();
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let rod_draws = rods.install(
            &crate::graphics::Settings::default(), &mut meshes, &mut images, &mut materials,
        ).unwrap();
        assert_eq!((meshes.len(), images.len(), materials.len()), (1, 1, 1));
        for (route, roles) in [
            ("tracks/europe/donington/route_0", 2),
            ("tracks/europe/jarama/route_0", 3),
            ("tracks/europe/milan/route_0", 2),
        ] {
            let route = Route::new(route).unwrap();
            let control = prepare(&root, &route).unwrap();
            let prepared = prepare_scene(&root, &route, true).unwrap();
            let flags = prepared.flags.as_ref().unwrap();
            assert!(flags.rods.panels.is_some());
            let bank = flags.bank();
            assert_eq!(control.rows.len(), prepared.rows.len());
            assert_eq!(control.walkers.len(), prepared.walkers.len());
            assert_eq!(control.skin_only.len(), prepared.skin_only.len());
            let (regular, role_models) = prepared.actors.split_at(prepared.specs.len());
            if route.path() == "tracks/europe/milan/route_0" {
                let banks = regular
                    .iter()
                    .flatten()
                    .map(|m| m.body.action_shape())
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(
                    banks,
                    [(6, 13), (3, 11), (4, 5), (2, 5), (4, 3), (2, 2)].into()
                );
            }
            let actor_reserve: usize = role_models.iter().flatten().map(ActorModel::frame_vertices).sum();
            let regular_reserve: usize = regular.iter().flatten().map(ActorModel::frame_vertices).sum();
            let used: usize = bank.clips.values()
                .map(|clip| clip.frames.len() * bank.uv.len()).sum();
            assert!(actor_reserve + used <= NEAR_FRAME_VERTEX_LIMIT);
            assert_eq!(bank.total_vertices, actor_reserve + used);
            let streams = |models: &[Option<ActorModel>]| models.iter().flatten()
                .flat_map(|m| std::iter::once(&m.body).chain(&m.other_lods))
                .map(near::Baked::recoil_vertices).sum::<usize>();
            assert!(actor_reserve + used + streams(role_models) <= NEAR_FRAME_VERTEX_LIMIT);
            assert!(regular_reserve + streams(regular) <= REGULAR_FRAME_VERTEX_LIMIT);
            assert!(streams(regular) > 0);
            assert_eq!(bank.groups.len(), roles);
            assert_eq!(bank.clips.len(), 1 + roles * 3);

            let mut replay = crate::replay::Replay::new(
                crate::replay::stream::Stream::new(Default::default(), None), None,
            );
            let mut body_materials = Assets::<CrowdMaterial>::default();
            let installed = flags.install(
                &mut replay, &crate::graphics::Settings::default(),
                &mut meshes, &mut images, &mut body_materials, &mut materials,
            ).unwrap();
            assert_eq!(body_materials.len(), roles);
            let group = flags.group(0);
            let idle = replay.crowd_flag_pose(flags.role(0), 0.).unwrap();
            assert_eq!((idle.phase, idle.fraction), (Phase::Idle, 0.));
            let idle_sample = flags.sample(&installed, group, (idle, None), &mut meshes, None).unwrap();
            let idle_pose = flags.pose(&installed, 0, idle_sample).unwrap();
            let mut world = World::new();
            let mut pair = flags.spawn(&installed, &mut world.commands(), &idle_pose, 0, false);
            world.flush();
            assert_eq!(world.get::<ChildOf>(pair.rod).unwrap().parent(), pair.body);
            assert!(world.get::<NotShadowCaster>(pair.body).is_some());
            let caster = flags.spawn(&installed, &mut world.commands(), &idle_pose, 0, true);
            world.flush();
            assert!(world.get::<NotShadowCaster>(caster.body).is_none());
            world.despawn(caster.body);
            assert!(world.get::<near::flag_rod::cloth::Panel>(pair.rod).is_some());
            assert_eq!(world.get::<Visibility>(pair.rod), Some(&Visibility::Hidden));
            assert_eq!(world.get::<Mesh3d>(pair.body).unwrap().id(), idle_pose.mesh.id());
            assert_eq!(*world.get::<Transform>(pair.rod).unwrap(), idle_pose.hand);
            let action = crate::replay::flag_phase::Pose { phase: Phase::Start, fraction: 0.5 };
            let next_sample = flags.sample(&installed, group, (action, None), &mut meshes, None).unwrap();
            let next = flags.pose(&installed, 0, next_sample).unwrap();
            assert_eq!(idle_pose.mesh.id(), next.mesh.id());
            assert_ne!(idle_pose.hand, next.hand);
            pair.set_duty(&mut world.commands(), &next);
            world.flush();
            assert_eq!(world.get::<Visibility>(pair.rod), Some(&Visibility::Inherited));
            pair.set_duty(&mut world.commands(), &idle_pose);
            world.flush();
            assert_eq!(world.get::<Visibility>(pair.rod), Some(&Visibility::Hidden));
            world.despawn(pair.body);
            assert!(world.get_entity(pair.rod).is_err());
            assert!(bank.modifier.windows(7).any(|w| w == b"mar_LOD"));
            assert!(!bank.diffuse.is_empty() && !bank.tint.is_empty());
            assert!(bank.foot_offset.is_finite());
            assert!(bank.indices.iter().all(|&i| usize::from(i) < bank.uv.len()));
            let mut source_groups = std::collections::BTreeSet::new();
            for (index, group) in bank.groups.iter().enumerate() {
                assert!(source_groups.insert(group.source_group));
                let clips = match group.role {
                    Role::Start => [183, 107, 70, 106],
                    Role::Finish => [183, 103, 71, 72],
                    Role::Danger => [183, 105, 108, 104],
                };
                assert_eq!(group.clips, clips);
                let phase_clips = bank.phase_clips(group).unwrap();
                let demand = Demand::observed(1 << (group.role as u8 - 1)).unwrap();
                let mut state = State::default();
                state.step(&phase_clips, group.role, demand, &[Cue::Begin(group.role)]);
                let choice = state.frame(&phase_clips);
                assert_eq!(choice.phase, Phase::Start);
                let selected = bank.chosen_frame(group, choice).unwrap();
                assert!(std::ptr::eq(selected, &bank.clips[&group.clips[1]].frames[0]));
                let row = (0..flags.rows.len()).find(|&r| flags.group(r) == index).unwrap();
                for (id, phase) in group.clips[1..].iter().zip([Phase::Start, Phase::Mid, Phase::End]) {
                    let frames = &bank.clips[id].frames;
                    let mut sample = |fraction| {
                        let shown = crate::replay::flag_phase::Pose { phase, fraction };
                        let frame = flags.sample(&installed, index, (shown, None), &mut meshes, None).unwrap();
                        let pose = flags.pose(&installed, row, frame).unwrap();
                        let vertices = meshes.get(pose.mesh).unwrap().attribute(Mesh::ATTRIBUTE_POSITION)
                            .unwrap().as_float3().unwrap().to_vec();
                        (pose.hand, vertices)
                    };
                    let first = sample(0.);
                    let half = sample(0.5 / (frames.len() - 1) as f64);
                    let last = sample(1.);
                    for (pose, expected) in [(first, &frames[0]), (last, frames.last().unwrap())] {
                        let hand = rods.pose(group.role, expected.hand).unwrap();
                        assert!(pose.0.to_matrix().abs_diff_eq(hand.to_matrix(), 1e-4));
                        for (v, p) in pose.1.iter().zip(&expected.body.positions) {
                            assert!(Vec3::from_array(*v).abs_diff_eq((*p).into(), 1e-5));
                        }
                    }
                    for ((a, b), v) in frames[0].body.positions.iter()
                        .zip(&frames[1].body.positions).zip(&half.1)
                    {
                        let mid = Vec3::from_array(*a).lerp((*b).into(), 0.5);
                        assert!(mid.abs_diff_eq((*v).into(), 1e-5));
                    }
                    assert_eq!(sample(0.5 / (frames.len() - 1) as f64), half);
                }
                let point = &group.placements[0];
                let yaw = facing(point.orientation_pair);
                let body = Transform::from_translation(
                    Vec3::from_array(point.position) + yaw * bank.foot_offset,
                ).with_rotation(yaw);
                let mut world = World::new();
                let actor = world.spawn(body).id();
                let child = world.spawn(rods.child(
                    &rod_draws, group.role, actor, rods.pose(group.role, selected.hand).unwrap(),
                )).id();
                assert_eq!(world.get::<ChildOf>(child).unwrap().parent(), actor);
                for id in group.clips {
                    for frame in &bank.clips[&id].frames {
                        rods.check_pose(group.role, frame.hand, body).unwrap();
                        *world.get_mut::<Transform>(child).unwrap() =
                            rods.pose(group.role, frame.hand).unwrap();
                    }
                }
                world.despawn(actor);
                assert!(world.get_entity(child).is_err());
                assert!(group.colours.iter().all(|colour| colour.is_finite()));
                let expected = if group.role == Role::Danger { 6 } else { 1 };
                assert_eq!(group.placements.len(), expected);
                let idle = &bank.clips[&group.clips[0]];
                assert_eq!(idle.id, "m_np_s1_id_01");
                assert_eq!(idle.frames.len(), 2);
                for ordinal in &group.clips[1..] {
                    let clip = &bank.clips[ordinal];
                    assert!(clip.first.is_finite() && clip.duration > 0.);
                    assert!(clip.frames.iter().all(|frame| {
                        frame.body.positions.len() == bank.uv.len()
                            && frame.hand.iter().all(|value| value.is_finite())
                    }));
                    assert!(clip.frames.windows(2).any(|f| f[0].hand != f[1].hand));
                }
            }
        }
    }

    /// Every installed person whose map has `hasHeadLook` has a head joint
    /// with the axes 0x752C60 assumes, and a full look puts it on the target.
    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_people_can_turn_their_heads() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for route in ["tracks/usa/detroit/route_8", "tracks/europe/milan/route_0", "tracks/japan/shibuya/route_0"] {
            let prepared = prepare(&root, &Route::new(route).unwrap()).unwrap();
            assert_eq!(prepared.sides.len(), prepared.rows.len() + prepared.skin_only.len());
            let right = prepared.sides.iter().filter(|&&right| right).count();
            println!("heads {route} people={} right={right}", prepared.sides.len());
            let mut turned = 0;
            for body in prepared.actors.iter().flatten().flat_map(|m| std::iter::once(&m.body).chain(&m.other_lods)) {
                turned += usize::from(body.check_head());
            }
            assert!(turned > 0, "{route}");
        }
    }

    /// Poses made ahead by [`make_poses`] leave the same handles, vertices
    /// and stream writes as poses made in the actor loop.
    fn check_ahead(body: &near::Baked, choices: [Option<near::actions::Choice>; 2], reacting: bool) {
        use crate::mesh_stream::MeshStream;
        let frame = |seconds: f64, choice, age| near::Posing { choice, age, seconds, alternate: false, look: None };
        let look = |x| Some(crate::crowd_pose::Look { towards: Vec3::new(x, 0., 1.), weight: 0.8 });
        let looking = |x, choice| near::Posing { look: look(x), ..frame(0.4, choice, None) };
        let mut frames = vec![
            // Two actors share one cycle; the third needs it at another time.
            vec![frame(0.3, None, None), frame(0.3, None, None), frame(0.7, None, None)],
            // Heads turn, turn further and turn back in one unchanged pose.
            vec![looking(0.5, choices[0]), looking(0.5, None)],
            vec![looking(1., choices[0]), looking(1., None)],
            vec![frame(0.4, choices[0], None), frame(0.4, choices[1], None), frame(0.4, None, None)],
            vec![frame(0.4, choices[0], None)],
        ];
        if reacting {
            // The last age is past the clip, which falls back to the cycle.
            frames.push(vec![
                frame(0.5, None, Some(0.35)),
                frame(0.5, None, Some(0.2)),
                frame(0.5, choices[1], Some(0.1)),
                frame(0.5, None, Some(61.)),
            ]);
        }
        let run = |ahead: bool| {
            let (mut meshes, stream) = (Assets::default(), MeshStream::default());
            let mut poses = body.meshes(&mut meshes);
            let (mut shown, mut planned) = (Vec::new(), 0);
            for actors in &frames {
                poses.begin();
                if ahead {
                    let jobs: Vec<_> = actors.iter().filter_map(|&posing| poses.plan(body, posing, 0)).collect();
                    planned += jobs.len();
                    let made: Vec<_> = jobs.iter().map(|job| job.run(&meshes)).collect();
                    made.into_iter().for_each(|pose| poses.supply(pose));
                }
                for &posing in actors {
                    let handle = poses.pose(body, posing, 0, &mut meshes, Some(&stream));
                    shown.push((handle.id(), meshes.get(&handle).unwrap().create_packed_vertex_buffer_data()));
                }
            }
            (shown, stream.written(), planned)
        };
        let (inline, ahead) = (run(false), run(true));
        assert!(inline.0 == ahead.0, "shown poses differ");
        assert!(inline.1 == ahead.1, "stream writes differ");
        assert!(!body.has_animated_idle() || ahead.2 > 0);
    }

    fn check_cycle(body: &near::Baked, alternate: bool) {
        check_ahead(body, [None; 2], false);
        let mut meshes = Assets::default();
        let mut poses = body.meshes(&mut meshes);
        let mut sample = |t| {
            let handle = poses.cycle(body, (t, None), alternate, &mut meshes, None);
            let pos = meshes
                .get(handle)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap();
            (handle.id(), pos.as_float3().unwrap().to_vec())
        };
        let at = 0.6;
        let before = sample(at);
        let between = sample(at + 1. / 60.);
        assert_eq!(before.0, between.0);
        assert_ne!(before.1, between.1);
        assert_eq!(sample(at + 1. / 60.), between);
        assert_eq!(sample(at), before);
    }

    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_routes_prepare_off_atlas_standing_officials() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (route, count, unresolved) in [
            ("tracks/europe/donington/route_0", 20, 0),
            ("tracks/europe/spa_francorchamps/route_0", 12, 10),
            ("tracks/usa/detroit/route_8", 3, 0),
        ] {
            let prepared = prepare(&root, &Route::new(route).unwrap()).unwrap();
            assert_eq!(
                prepared.skin_only.len(),
                count,
                "{route}: {:?}",
                prepared.omitted
            );
            for row in &prepared.skin_only {
                let body = &prepared.actors[row.material].as_ref().unwrap().body;
                check_cycle(body, false);
                assert!(
                    body.has_animated_idle(),
                    "{route}: missing authored marshal idle"
                );
                assert!(
                    !body.has_animated_action(),
                    "{route}: unexpected action fallback"
                );
            }
            assert!(!prepared.omitted.iter().any(|entry| entry.group == b"ma_np"));
            assert_eq!(
                prepared
                    .omitted
                    .iter()
                    .filter(|entry| !entry.moving)
                    .map(|entry| entry.records)
                    .sum::<u32>(),
                2 + unresolved
            );
        }
    }

    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_two_regions_prepare_walking_spectators_and_marshals() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (route, spectators, marshals) in [
            ("tracks/europe/milan/route_0", 3, 1),
            ("tracks/japan/yokohama_docks/route_5", 1, 0),
        ] {
            let prepared = prepare(&root, &Route::new(route).unwrap()).unwrap();
            // Everyone has a size of their own, inside the limits of 0x986990 for the
            // stances' 0.05 and 0.05; half precision (0x4B22D0) makes the shortest 0.8999.
            let limits = |draw| crowd_preview::source_instance_scale(0.05, 0.05, draw, draw);
            let ([narrow, high], [wide, low]) = (limits(0), limits(9_999));
            let sizes: Vec<_> = prepared.walkers.iter().map(|walker| walker.size)
                .chain(prepared.skin_only.iter().map(|row| {
                    let [width, height] = row.standing_scale.unwrap();
                    Vec3::new(width, height, width)
                }))
                .collect();
            let offsets: Vec<_> = prepared.actors.iter().flatten().map(|model| model.body.foot_offset.y).collect();
            println!("{route} walkers={} skins={} sizes={sizes:?} foot_offsets={offsets:?}", prepared.walkers.len(), prepared.skin_only.len());
            assert!(sizes.iter().all(|s| {
                (low..=high).contains(&s.y) && (narrow..=wide).contains(&s.x) && s.x == s.z
            }));
            assert!(sizes.len() < 2 || sizes.iter().any(|s| s.y != sizes[0].y));
            assert_eq!(
                prepared.walkers.len(),
                spectators + marshals,
                "{route}: {:?}",
                prepared.omitted
            );
            assert_eq!(
                prepared
                    .walkers
                    .iter()
                    .filter(|actor| actor.rate == 0.547)
                    .count(),
                spectators
            );
            assert_eq!(
                prepared
                    .walkers
                    .iter()
                    .filter(|actor| actor.rate == 0.33)
                    .count(),
                marshals
            );
            for actor in prepared.walkers {
                let model = prepared.actors[actor.model].as_ref().unwrap();
                let (ahead, length, time) = walked_ahead(&actor);
                for alternate in [false, true] {
                    check_cycle(&model.body, alternate);
                    // The body faces +Z and its planted feet go back under it.
                    let (front, planted) = model.body.gait(alternate).unwrap();
                    println!("walker {route} rate={} ahead={ahead:.2} length={length:.1} speed={:.2} front={front:.2} planted={planted:.2}", actor.rate, length / time);
                    assert!(front.z > 0.8, "{route}: the body does not face +Z: {front}");
                    assert!(planted < -0.3, "{route}: the planted feet go forward: {planted}");
                    // The marshals' own clips step faster than they get on.
                    let slide = -planted / (length / time * actor.rate);
                    let fits = if actor.rate == 0.547 { 0.75..1.1 } else { 0.75..1.6 };
                    assert!(fits.contains(&slide), "{route}: the feet slide: {slide}");
                }
                assert!(ahead > 0.8, "{route}: walks {ahead} ahead");
                assert!(
                    model.body.has_animated_action(),
                    "{route}: second walking clip missing"
                );
                assert_ne!(
                    actor.pose(0.),
                    actor.pose(1.),
                    "{route}: path stays at start"
                );
            }
        }
    }
}
