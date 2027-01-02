//! Scene loading moved out of main.rs (FIDELITY_BACKLOG row 143): the `Car` scene container, the track package, land, route splits, objects, entities and the collision view.

use super::*;

#[derive(Default, Resource)]
pub(crate) struct Car {
    pub(crate) parts: Vec<Part>,
    pub(crate) textures: BTreeMap<String, Vec<u8>>,
    pub(crate) bindings: BTreeMap<String, String>,
    pub(crate) decal_materials: std::collections::BTreeSet<String>,
    pub(crate) object_glass_materials: std::collections::BTreeSet<String>,
    pub(crate) object_two_sided_materials: std::collections::BTreeSet<String>,
    pub(crate) object_reversed_csm_materials: std::collections::BTreeSet<String>,
    pub(crate) object_opaque_csm_materials: std::collections::BTreeSet<String>,
    /// Materials without a pass for the environment maps ([`object_materials::no_env_pass_materials`]).
    pub(crate) no_env_pass_materials: std::collections::BTreeSet<String>,
    pub(crate) mapped_ornaments: BTreeMap<String, mapped_ornament::Maps>,
    /// The front end's garages only (mapped_ornament/garage.rs).
    pub(crate) garage_surfaces: BTreeMap<String, mapped_ornament::garage::Source>,
    /// Object materials whose original adds an emissive map (object_materials::emissive_materials).
    pub(crate) object_emissive_materials: BTreeMap<String, object_materials::Emissive>,
    pub(crate) object_laser_materials: BTreeMap<String, object_materials::laser::Controls>,
    /// `EmissiveTime` when the route loads (object_materials::emissive_time).
    pub(crate) emissive_time: f32,
    pub(crate) center: Vec3,
    pub(crate) radius: f32,
    pub(crate) track: bool,
    /// Opponent livery textures (car k uses entry k-1), keyed like `textures`.
    pub(crate) liveries: Vec<BTreeMap<String, Vec<u8>>>,
    /// Per field model: the opponents' low-detail levels (docs/CAR_LOD.md).
    pub(crate) low_lods: Vec<LowLod>,
    /// Track ornaments' levels of detail (docs/TRACK_LOD.md).
    pub(crate) ornament_lods: ornament_lod::Levels,
    /// Reflecting materials' saved controls, keyed like the parts' materials
    /// (docs/CAR_REFLECTIONS.md).
    pub(crate) reflections: BTreeMap<String, car_reflection_overlay::Controls>,
    /// Source-table general-bank associations; no live lamp-state policy.
    pub(crate) lamp_associations: Vec<lamp_association::Package>,
    /// Skinned breakable pieces' joints, by part name (`dynamic_props::attach_skin`).
    pub(crate) piece_skins: BTreeMap<String, dynamic_props::PieceSkin>,
}

/// A model's `_lowLOD.pssg` for its opponents.
#[derive(Default)]
pub(crate) struct LowLod {
    /// Bounds of the first loaded render bundle in each geometry bank.
    pub(crate) high_ao_bounds: Option<scene::AuthoredBounds>,
    pub(crate) low_ao_bounds: Option<scene::AuthoredBounds>,
    /// Bounds of every authored node in this package, in model coordinates.
    pub(crate) shadow_bounds: Option<scene::AuthoredBounds>,
    /// Material IDs are local to the model *and* geometry bank.
    pub(crate) high_frames: planar_frames::Candidates,
    pub(crate) low_frames: planar_frames::Candidates,
    /// Own low geometry/general-bank provenance; never substituted from high.
    pub(crate) lamp_association: Option<lamp_association::Package>,
    /// The shadow mesh: the coarsest level merged in the parts' rest frame
    /// ("Shadows").
    pub(crate) shadow: Option<Mesh>,
    /// The coarsest level with parts of its own, merged the same way, and
    /// each part's joint with its indices (night_shadows.rs).
    pub(crate) shadow_parts: Option<(Mesh, crate::night_shadows::Joints)>,
    /// Levels 2..5 with their parts, materials prefixed and matrices placed
    /// like the model's LOD0 parts ("Selection").
    pub(crate) parts: Vec<(u8, Part)>,
    /// The high package's exhaust emitter nodes, placed like the LOD0 parts:
    /// index into `loose_parts::EXHAUSTS` and matrix (exhaust_flame.rs).
    pub(crate) exhausts: Vec<(usize, Mat4)>,
    /// The high package's nodes a damaged part smokes from, by name, placed
    /// the same way (damage_smoke.rs).
    pub(crate) smoke_nodes: Vec<(&'static str, Mat4)>,
}

/// The joint of every draw from a track's ground packages (`tracksplit`,
/// `routesplit`, `land`).
pub(crate) const GROUND: &str = "ground";

pub(crate) struct Part {
    pub(crate) name: String,
    /// Source joint, e.g. `x0_bonnet`, on car draws; [`GROUND`] on the ground's.
    pub(crate) joint: String,
    pub(crate) material: String,
    pub(crate) mesh: Mesh,
    pub(crate) matrices: Vec<Mat4>,
    pub(crate) wheel: Option<usize>,
}

/// The field's distinct car models (0 = the player's) and each car's model
/// index (car 0 is the player, car k opponent k).
#[derive(Resource)]
pub(crate) struct Field {
    pub(crate) models: Vec<CarModel>,
    pub(crate) car_model: Vec<usize>,
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    read_limit(path, 256 * 1024 * 1024)
}

pub(crate) fn read_limit(path: &Path, limit: u64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    use std::io::Read;
    // The path in the error: on a phone a missing pushed file must be named.
    let file = grid_formats::game_fs::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.metadata()?.len() > limit {
        return Err("resource exceeds viewer limit".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("resource grew beyond viewer limit".into());
    }
    Ok(bytes)
}

/// HUD name of a route's track folder, e.g. `istanbul_park` -> `Istanbul Park`.
pub(crate) fn track_label(route: &Route) -> String {
    route
        .track_name()
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| {
                f.to_ascii_uppercase().to_string() + c.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
pub(crate) fn load(
    root: &Path,
    route: &Route,
    (model, livery): (&CarModel, usize),
    lod: &str,
    track: bool,
    include_batches: bool,
) -> Result<(Car, route_cloth_cache::Loaded), Box<dyn std::error::Error>> {
    load_with_livery(root, route, (model, &model.livery(livery)), lod, track, include_batches)
}

pub(crate) fn load_with_livery(
    root: &Path,
    route: &Route,
    (model, livery): (&CarModel, &str),
    lod: &str,
    track: bool,
    include_batches: bool,
) -> Result<(Car, route_cloth_cache::Loaded), Box<dyn std::error::Error>> {
    let mesh_path = if track {
        route.track_file("tracksplit.pssg")
    } else {
        model.file("_highLOD.pssg")
    };
    let mut car = read_package(root, (model, livery), lod, track, include_batches, &mesh_path, None)?;
    let cloth = if track {
        match append_objects(root, route, &mut car) {
            Ok(cloth) => cloth,
            Err(error) => {
                // Later EGO mod placements may use unsupported layouts. The
                // optional layer can be skipped for mods; installed files stay strict.
                if !mod_supplied(root, &[route.file("ornaments.bin"), route.file("objects.ens")]) {
                    return Err(error);
                }
                println!("route_objects skipped=mod_placements error={error}");
                route_cloth_cache::Loaded::default()
            }
        }
    } else {
        route_cloth_cache::Loaded::default()
    };
    Ok((car, cloth))
}

pub(crate) fn load_package(
    root: &Path,
    (model, livery): (&CarModel, usize),
    lod: &str,
    track: bool,
    include_batches: bool,
    mesh_path: &str,
) -> Result<Car, Box<dyn std::error::Error>> {
    read_package(root, (model, &model.livery(livery)), lod, track, include_batches, mesh_path, None)
}

#[derive(Default)]
pub(crate) struct FieldMetadata {
    pub(crate) bounds: shadow_layout::ExteriorBounds,
    pub(crate) frames: planar_frames::Candidates,
    pub(crate) exhausts: Vec<(usize, Mat4)>,
    pub(crate) smoke_nodes: Vec<(&'static str, Mat4)>,
}

/// A model joining the reference field retains its high-package metadata
/// from the same parsed tree as the render geometry.
pub(crate) fn load_field_car(
    root: &Path,
    model: &CarModel,
    lod: &str,
    livery: Option<&str>,
    player: bool,
) -> Result<(Car, FieldMetadata), Box<dyn std::error::Error>> {
    let mut metadata = FieldMetadata::default();
    let normal = model.livery(0);
    let car = read_package(
        root, (model, livery.unwrap_or(&normal)), lod, false, false, &model.file("_highLOD.pssg"), Some((&mut metadata, player)),
    )?;
    Ok((car, metadata))
}

fn read_package(
    root: &Path,
    (model, livery): (&CarModel, &str),
    lod: &str,
    track: bool,
    include_batches: bool,
    mesh_path: &str,
    field: Option<(&mut FieldMetadata, bool)>,
) -> Result<Car, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(mesh_path))?;
    let tree = pssg::read_tree(&bytes)?;
    let sources = mesh::read_meshes(&tree)?;
    let draws = if track {
        scene::read_static_draws(&tree, &sources)?
    } else {
        scene::read_draws(&tree, &sources, lod.as_bytes())?
    };
    let no_frames = planar_frames::Candidates::default();
    let frames = if let Some((field, player)) = field {
        field.frames = planar_frames::Candidates::read(&tree);
        field.exhausts = crate::exhaust_flame::nodes(&tree);
        field.smoke_nodes = crate::damage_smoke::nodes(&tree);
        field.bounds = shadow_layout::ExteriorBounds::read(&tree, mesh_path);
        field.bounds.ao = ground_ao::fade::render_bounds(&tree, lod.as_bytes());
        if player && shadow_layout::enabled() {
            field.bounds.shadow_sections = cockpit::focus_lod::Prepared::read(&tree, &sources, lod.as_bytes(), &draws)
                .unwrap_or_else(|error| {
                    eprintln!("cockpit shadow sections unavailable package={mesh_path}: {error}");
                    Default::default()
                });
        }
        &field.frames
    } else {
        &no_frames
    };
    let lamp_sections = if track { Ok(Vec::new()) } else {
        lamp_sections::read(&tree, &sources, &draws, lod.as_bytes())
    };
    let mut bindings = BTreeMap::new();
    // A route's routesplit.pssg names the track's textures
    // (`tracksplit.pssg#...`); append_route_split resolves them.
    let mut shared = std::collections::BTreeSet::new();
    if track {
        let mut layered = Vec::new();
        for binding in material::read_texture_bindings(&tree)? {
            if binding.sampler == b"TDiffuseAlphaMap"
                && binding.container == Some(b"tracksplit.pssg".as_slice())
            {
                shared.insert(String::from_utf8(binding.texture.to_vec())?);
            }
            if binding.sampler == b"TDiffuseAlphaMap"
                && bindings
                    .insert(
                        String::from_utf8(binding.shader.to_vec())?,
                        String::from_utf8(binding.texture.to_vec())?,
                    )
                    .is_some()
            {
                return Err("duplicate diffuse binding".into());
            }
            // Layered road shaders of later EGO tracks (a Dirt 3 track
            // through the mods overlay) have no TDiffuseAlphaMap; their
            // lowest saved layer stands in (an instance may leave layer 1
            // unsaved) [I: a plain stand-in for the blend].
            if binding.sampler.starts_with(b"TDiffuseSpecMap") {
                layered.push(binding);
            }
        }
        layered.sort_by_key(|binding| binding.sampler);
        for binding in layered {
            let shader = String::from_utf8(binding.shader.to_vec())?;
            if let std::collections::btree_map::Entry::Vacant(slot) = bindings.entry(shader) {
                let texture = String::from_utf8(binding.texture.to_vec())?;
                if binding.container == Some(b"tracksplit.pssg".as_slice()) {
                    shared.insert(texture.clone());
                }
                slot.insert(texture);
            }
        }
    }
    let decal_materials = if track { track_decals::materials(&tree)? } else { Default::default() };
    let paint_normal_materials = if !track && mesh_path == model.file("_highLOD.pssg") {
        car_reflection_overlay::paint_normal::materials(&tree)
    } else {
        Default::default()
    };
    let mut parts = Vec::new();
    let mut bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut triangle_count = 0;
    let mut fallback_count = 0;
    let mut omitted_draws = 0;
    // `water.fx` (land.pssg sea and lakes: a normal map and constants, no
    // diffuse) is drawn by water.rs; its draws are counted here.
    // `batched_track.fx` draws (`batchmaterial`; later EGO tracks number it,
    // `batchmaterial!0`) repeat ordinary geometry and stay omitted
    // (docs/DONINGTON_SCENE.md) unless `--include-batches`.
    let (water, batch): (std::collections::BTreeSet<&[u8]>, std::collections::BTreeSet<&[u8]>) = if track {
        let constants = material::read_constants(&tree)?;
        let of = |group: &[u8]| constants.iter().filter(|s| s.group == group).map(|s| s.shader).collect();
        (of(b"water.fx"), of(b"batched_track.fx"))
    } else {
        Default::default()
    };
    let mut omitted_water = 0;
    let mut water_bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for draw in draws {
        if track && !include_batches && batch.contains(draw.material) {
            omitted_draws += 1;
            continue;
        }
        if water.contains(draw.material) {
            omitted_water += 1;
            for p in &sources[draw.source].positions[draw.vertices.clone()] {
                water_bounds.0 = water_bounds.0.min(Vec3::from_array(*p));
                water_bounds.1 = water_bounds.1.max(Vec3::from_array(*p));
            }
            continue;
        }
        let source = &sources[draw.source];
        let positions = source.positions[draw.vertices.clone()].to_vec();
        let normals = source.normals.get(draw.vertices.clone()).unwrap_or_default();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        for p in &positions {
            let p = Vec3::from_array(scene::transform_point(&draw.transform, *p));
            bounds.0 = bounds.0.min(p);
            bounds.1 = bounds.1.max(p);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        if !source.texcoords.is_empty() {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_UV_0,
                source.texcoords[draw.vertices.clone()].to_vec(),
            );
        }
        if track
            && decal_materials.contains(std::str::from_utf8(draw.material)?)
            && !source.colors_argb.is_empty()
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR,
                track_decals::colours(&source.colors_argb[draw.vertices.clone()]));
            track_decals::source_light::add_basis(
                &mut mesh, source, draw.vertices.clone(), &draw.transform,
            );
        }
        triangle_count += draw.indices.len() / 3;
        mesh.insert_indices(Indices::U16(draw.indices));
        fallback_count += usize::from(normals.is_empty());
        crate::vertex_basis::insert_normals(&mut mesh, normals);
        if !track
            && let Some(controls) = car_materials::shader_controls(source, draw.vertices.clone())
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, controls);
        }
        if !track {
            crate::car_reflection_overlay::lamp_linear_trial::retain_lamp_basis(
                &mut mesh, source, draw.vertices.clone(), draw.material, frames.stage(draw.material),
            );
        }
        if paint_normal_materials.contains(draw.material) {
            car_reflection_overlay::paint_normal::retain(
                &mut mesh, source, draw.vertices.clone(), car_reflection_overlay::paint_normal::HIGH_AXIS,
            );
        }
        if !track
            && lod == "LOD0_"
            && matches!(draw.material, b"Tyre Tread" | b"Head Lights Pod" | b"Rear Lights Pod" | b"Head Lights Glass" | b"Rear Lights Glass")
            && let Some(tangents) = car_materials::tread_tangents(source, draw.vertices.clone())
        {
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
        }
        parts.push(Part {
            name: String::from_utf8(draw.id.to_vec())?,
            joint: if track { GROUND.into() } else { String::from_utf8(draw.joint.to_vec())? },
            material: String::from_utf8(draw.material.to_vec())?,
            mesh,
            matrices: vec![Mat4::from_cols_array(&draw.transform)],
            wheel: if track { None } else { wheel_joint(draw.joint) },
        });
    }
    let mut textures = BTreeMap::new();
    let mut lamp_general = None;
    let texture_paths = if track {
        vec![mesh_path.to_owned()]
    } else {
        vec![livery.to_owned(), model.file("_gen_high.pssg")]
    };
    for path in texture_paths {
        let bytes = read(&root.join(&path))?;
        let tree = pssg::read_tree(&bytes)?;
        let is_general = !track && path == model.file("_gen_high.pssg");
        let glass_dust = is_general.then(|| model.texture("glass_m1"));
        let mut general_ids = Vec::new();
        for texture in texture::read_textures(&tree)? {
            let id = String::from_utf8(texture.id.to_vec())?;
            if is_general { general_ids.push(id.clone()); }
            let (dds, levels) = if glass_dust.as_ref() == Some(&id) {
                let dds = crate::texture_upload::packed_lamp_dds(&texture);
                let levels = u32::from_le_bytes(dds[28..32].try_into()?).max(1);
                (dds, levels)
            } else {
                texture.validated_dds()
            };
            println!(
                "texture {:?} validated_mip_levels={levels}",
                String::from_utf8_lossy(texture.id)
            );
            if textures
                .insert(id, dds)
                .is_some()
            {
                return Err("duplicate texture ID".into());
            }
        }
        if is_general {
            lamp_general = Some(lamp_association::Bank::from_ids(&path, general_ids));
        }
    }
    for part in &parts {
        if !track {
            let name = diffuse(&part.material, model)
                .ok_or_else(|| format!("unknown car material {:?}", part.material))?;
            bindings.insert(part.material.clone(), name);
        }
        let Some(name) = bindings.get(&part.material) else {
            if track && batch.contains(part.material.as_bytes()) {
                continue;
            }
            return Err(format!("unresolved diffuse material {:?}", part.material).into());
        };
        if !textures.contains_key(name) && !shared.contains(name) {
            return Err(format!("missing diffuse texture: {name}").into());
        }
    }
    println!(
        "scene track={track} LOD={lod} draws={} omitted_unresolved_batch_draws={omitted_draws} omitted_water_draws={omitted_water} water_bounds={water_bounds:?} triangles={triangle_count} normal_fallback_draws={fallback_count} bounds={:?}..{:?} textures={}",
        parts.len(),
        bounds.0,
        bounds.1,
        textures.len()
    );
    let mut car = Car {
        parts,
        textures,
        bindings,
        decal_materials,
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
        center: (bounds.0 + bounds.1) * 0.5,
        radius: (bounds.1 - bounds.0).length() * 0.5,
        track,
        liveries: Vec::new(),
        low_lods: Vec::new(),
        ornament_lods: Default::default(),
        reflections: Default::default(),
        piece_skins: Default::default(),
        lamp_associations: Vec::new(),
    };
    if !track {
        let bank = lamp_general.ok_or("actual general-bank metadata absent")?;
        let association = lamp_association::Package::read(&tree, mesh_path, bank)
            .with_sections(lamp_sections);
        association.report();
        car.lamp_associations.push(association);
        // The original's material tuning, read once (car_reflection_overlay::Tuning).
        static TUNING: std::sync::OnceLock<Option<car_reflection_overlay::Tuning>> =
            std::sync::OnceLock::new();
        let tuning = TUNING.get_or_init(|| match car_reflection_overlay::Tuning::read(root) {
            Ok(tuning) => {
                println!("car_reflections tuning=raceload.jpk#materials.xml");
                Some(tuning)
            }
            Err(error) => {
                eprintln!("car_reflections tuning unavailable: {error}");
                None
            }
        });
        for shader in material::read_constants(&tree)? {
            let name = String::from_utf8_lossy(shader.shader);
            let tuned = tuning.as_ref().and_then(|t| t.record(&name));
            if let Some(controls) =
                car_reflection_overlay::Controls::for_material(&name, shader.group, &shader.values, tuned)
            {
                car.reflections
                    .insert(String::from_utf8(shader.shader.to_vec())?, controls);
            }
        }
    }
    Ok(car)
}

pub(crate) fn append_land(
    root: &Path,
    route: &Route,
    model: &CarModel,
    car: &mut Car,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = route.track_file("land.pssg");
    let bytes = read(&root.join(&file))?;
    let tree = pssg::read_tree(&bytes)?;
    if scene::is_empty_optional_static_package(&tree)? {
        println!("source_land appended=false draws=0 source={file} reason=valid-empty-optional-package physics=unchanged");
        return Ok(());
    }
    let land = load_package(root, (model, 0), "LOD0_", true, false, &file)?;
    let draws = land.parts.len();
    for mut part in land.parts {
        part.name = format!("land/{}", part.name);
        part.material = format!("land/{}", part.material);
        car.parts.push(part);
    }
    for name in land.decal_materials {
        car.decal_materials.insert(format!("land/{name}"));
    }
    for (name, texture) in land.bindings {
        car.bindings
            .insert(format!("land/{name}"), format!("land/{texture}"));
    }
    for (name, texture) in land.textures {
        car.textures.insert(format!("land/{name}"), texture);
    }
    println!(
        "source_land appended=true draws={draws} source=land.pssg namespace=land physics=unchanged"
    );
    Ok(())
}

/// The route's own pieces (`route_N/routesplit.pssg`, docs/SKY.md section 8):
/// on the street tracks the layout's road and kerbs (Washington route 0:
/// 214 draws), on the circuits shadow proxies and a decal. Its diffuse maps
/// are the track's (`tracksplit.pssg#...`), already in `car`.
pub(crate) fn append_route_split(
    root: &Path,
    route: &Route,
    model: &CarModel,
    car: &mut Car,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = route.file("routesplit.pssg");
    if !grid_formats::game_fs::is_file(root.join(&file)) {
        return Ok(());
    }
    let split = load_package(root, (model, 0), "LOD0_", true, false, &file)?;
    let draws = split.parts.len();
    for mut part in split.parts {
        part.name = format!("route/{}", part.name);
        part.material = format!("route/{}", part.material);
        car.parts.push(part);
    }
    car.decal_materials.extend(
        split.decal_materials.into_iter().map(|name| format!("route/{name}")),
    );
    for (name, texture) in split.bindings {
        let texture = if split.textures.contains_key(&texture) {
            format!("route/{texture}")
        } else if car.textures.contains_key(&texture) {
            texture
        } else {
            return Err(format!("{file}: missing shared diffuse texture {texture}").into());
        };
        car.bindings.insert(format!("route/{name}"), texture);
    }
    for (name, texture) in split.textures {
        car.textures.insert(format!("route/{name}"), texture);
    }
    println!(
        "source_route_split appended=true draws={draws} source={file} namespace=route physics=unchanged"
    );
    Ok(())
}

pub(crate) use grid_formats::scan_f32;

/// The ornament types and instances of a route (docs/TRACK_LOD.md): level
/// counts from the library, distances from `ornament_attributes.xml`, the
/// `scenery` category from `ornaments.bin` and each instance's world box.
pub(crate) fn ornament_types(
    root: &Path,
    route: &Route,
    placement_bytes: &[u8],
    placements: &ornaments::Ornaments,
    draws: &[(u8, scene::Draw)],
) -> Result<ornament_lod::Levels, Box<dyn std::error::Error>> {
    let mut attributes = BTreeMap::<String, ([f32; 3], bool)>::new();
    let path = root.join(route.file("ornament_attributes.xml"));
    if grid_formats::game_fs::is_file(&path) {
        let bytes = read(&path)?;
        let document = binxml::read(&bytes)?;
        for element in document.elements.iter().filter(|e| e.name == "ornament_attributes") {
            let field = |key: &str| element.attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
            let Some(name) = field("name") else { continue };
            let mut d = ornament_lod::DEFAULT_DISTANCES;
            for (i, value) in d.iter_mut().enumerate() {
                if let Some(v) = field(&format!("lod_distance_0{i}")).and_then(scan_f32) {
                    *value = v;
                }
            }
            let keyed = field("key_feature").is_some_and(|text| {
                let value = text.trim_start();
                let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
                digits.bytes().take_while(u8::is_ascii_digit).any(|byte| byte != b'0')
            });
            attributes.insert(name.to_owned(), (d, keyed));
        }
    }
    let mut levels: BTreeMap<&[u8], u8> = BTreeMap::new();
    for (level, draw) in draws {
        if let Some(p) = draw.prototype {
            let n = levels.entry(p).or_default();
            *n = (*n).max(level + 1);
        }
    }
    let mut result = ornament_lod::Levels {
        authored_count: placements.total_instances,
        ..Default::default()
    };
    let mut missing = 0;
    for p in &placements.prototypes {
        let root_name = [p.name, b" Root".as_slice()].concat();
        // +44: offset of the category string, 0xFFFFFFFF for none (0x980830).
        let category = placement_bytes
            .get(p.opaque_words[0] as usize..)
            .and_then(|b| b.split(|&c| c == 0).next());
        let name = String::from_utf8_lossy(p.name);
        let (d, keyed) = attributes.get(name.as_ref()).copied().unwrap_or_else(|| {
            missing += 1;
            (ornament_lod::DEFAULT_DISTANCES, false)
        });
        let kind = result.types.len() as u32;
        result.types.push(ornament_lod::Type {
            distances: d,
            levels: levels.get(root_name.as_slice()).copied().unwrap_or(1),
            scenery: category == Some(b"scenery".as_slice()),
            impostor: false,
            route_probe_key: Some(keyed),
            reflection_group: p.opaque_words[1] != 0,
        });
        for (ordinal, placement) in p.transforms.iter().enumerate() {
            let (min, max) = ornament_lod::placed_bounds(p.bounds, Mat4::from_cols_array(placement));
            result.instances.push(ornament_lod::Instance {
                kind,
                min,
                max,
                authored_id: Some(p.first_instance + ordinal as u32),
            });
        }
    }
    println!(
        "ornament_types types={} instances={} scenery={} without_attributes={missing}",
        result.types.len(),
        result.instances.len(),
        result.types.iter().filter(|t| t.scenery).count()
    );
    Ok(result)
}

/// Whether the mods overlay supplies any of these game-relative files. A
/// mod's placement data may use a later EGO layout the readers do not take
/// (docs/DIRT3_TRACK_IMPORT.md); such an optional layer is skipped with a log
/// line, while the install's own files stay strict.
pub(crate) fn mod_supplied(root: &Path, files: &[impl AsRef<Path>]) -> bool {
    grid_formats::game_fs::overlay()
        .is_some_and(|o| files.iter().any(|file| o.lookup(&root.join(file)).is_some()))
}

pub(crate) fn object_packages(route: &Route) -> [(&'static str, String); 4] {
    [
        ("objectstextures.pssg", route.track_file("patchup_ot.pssg")),
        (
            "lemans_sponsors.pssg",
            route.track_file("lemans_sponsors.pssg"),
        ),
        (
            "sponsor_minor.pssg",
            "track_sponsors/tag_heuer/sponsor_minor.pssg".into(),
        ),
        (
            "sponsor_event.pssg",
            "track_sponsors/bridgestone/sponsor_event.pssg".into(),
        ),
    ]
}

pub(crate) fn append_objects(
    root: &Path,
    route: &Route,
    car: &mut Car,
) -> Result<route_cloth_cache::Loaded, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(route.track_file("objects.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    // Static meshes plus the skinned damage meshes broken pieces draw (F566).
    let sources = mesh::read_object_meshes(&tree)?;
    let lod = ornament_lod::enabled();
    let draws: Vec<(u8, scene::Draw)> = if lod {
        scene::read_object_level_draws(&tree, &sources)?
    } else {
        scene::read_object_draws(&tree, &sources)?
            .into_iter()
            .map(|d| (0, d))
            .collect()
    };
    car.object_glass_materials.extend(object_materials::glass_materials(&tree)?);
    car.object_two_sided_materials.extend(object_materials::two_sided_materials(&tree)?);
    let shaderpack = match crate::dev::var("GRID_DIAGNOSTIC_DIRECTIONAL_WINDING").as_deref() {
        Ok("known-families" | "legacy") => None,
        _ => match read(&root.join("shaderpack/shaderpack.pssg")) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                eprintln!("object_csm shaderpack fallback: {error}");
                None
            }
        },
    };
    car.object_reversed_csm_materials.extend(object_materials::reversed_csm_materials(
        &tree,
        shaderpack.as_deref(),
    )?);
    car.object_opaque_csm_materials.extend(object_materials::opaque_csm_materials(&tree)?);
    car.no_env_pass_materials.extend(object_materials::no_env_pass_materials(&tree, shaderpack.as_deref())?);
    match mapped_ornament::read_maps(&tree) {
        Ok(maps) => car.mapped_ornaments.extend(maps),
        Err(error) => eprintln!("mapped_ornament bindings error={error}"),
    }
    match mapped_ornament::garage::read(&tree) {
        Ok(surfaces) => car.garage_surfaces.extend(surfaces),
        Err(error) => eprintln!("garage_surface bindings error={error}"),
    }
    // A shader table the constants reader rejects keeps the objects drawn
    // without their maps, and says so.
    match object_materials::emissive_materials(&tree) {
        Ok(emissive) => car.object_emissive_materials.extend(emissive),
        Err(error) => println!("object_emissive error={error}"),
    }
    match object_materials::laser::read(&tree) {
        Ok(lasers) => car.object_laser_materials.extend(lasers),
        Err(error) => eprintln!("object_laser bindings error={error}"),
    }
    let mode = grid_tools::time_of_day::Mode::for_route(root, route).unwrap_or(grid_tools::time_of_day::Mode::None);
    let timeline = match mode {
        grid_tools::time_of_day::Mode::Timeline => grid_tools::time_of_day::Timeline::load(root, route).ok().flatten(),
        _ => None,
    };
    car.emissive_time =
        object_materials::emissive_time(mode, timeline.as_ref(), sky::static_start());
    let light_shafts = object_materials::light_shaft_materials(&tree)?;
    let ripple = scenery_ripple::materials(&tree)?;
    let mut light_shaft_draws = 0;
    let placement_bytes = read(&root.join(route.file("ornaments.bin")))?;
    let placements = ornaments::read(&placement_bytes)?;
    // First instance index of each prototype.
    let mut lod_first: BTreeMap<String, u32> = BTreeMap::new();
    if lod {
        car.ornament_lods = ornament_types(root, route, &placement_bytes, &placements, &draws)?;
        let mut first = 0u32;
        for p in &placements.prototypes {
            lod_first.insert(format!("{} Root", String::from_utf8_lossy(p.name)), first);
            first += p.transforms.len() as u32;
        }
    }
    let transforms: BTreeMap<_, _> = placements
        .prototypes
        .iter()
        .map(|p| {
            (
                format!("{} Root", String::from_utf8_lossy(p.name)),
                &p.transforms,
            )
        })
        .collect();
    let mut lamps = night_shadows::derives(root, route).then(night_shadows::places::Search::default);
    let mut selected = std::collections::BTreeSet::new();
    let mut unplaced = std::collections::BTreeSet::new();
    let mut draw_count = 0;
    let mut triangles = 0;
    for binding in material::read_texture_bindings(&tree)? {
        if binding.sampler == b"TDiffuseAlphaMap" {
            let name = format!("objects/{}", String::from_utf8(binding.shader.to_vec())?);
            let container = binding
                .container
                .ok_or("object diffuse binding needs a container")?;
            if ![
                b"objectstextures.pssg".as_slice(),
                b"lemans_sponsors.pssg",
                b"sponsor_minor.pssg",
                b"sponsor_event.pssg",
            ]
            .contains(&container)
            {
                return Err("unsupported object texture container".into());
            }
            if car
                .bindings
                .insert(
                    name,
                    format!(
                        "{}#{}",
                        String::from_utf8(container.to_vec())?,
                        String::from_utf8(binding.texture.to_vec())?
                    ),
                )
                .is_some()
            {
                return Err("duplicate object diffuse binding".into());
            }
        }
    }
    for (level, draw) in draws {
        let prototype =
            String::from_utf8(draw.prototype.ok_or("object prototype absent")?.to_vec())?;
        let Some(placements) = transforms.get(&prototype) else {
            unplaced.insert(prototype);
            continue;
        };
        selected.insert(prototype.clone());
        if placements.is_empty() {
            continue;
        }
        let source = &sources[draw.source];
        let name = format!("objects/{}", String::from_utf8(draw.material.to_vec())?);
        if !car.bindings.contains_key(&name) {
            return Err(format!("unresolved object diffuse binding {name}").into());
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
        if !source.texcoords.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, source.texcoords.clone());
        }
        if let Some(emissive) = car.object_emissive_materials.get(&name) {
            emissive.prepare_mesh(source, &mut mesh);
        }
        // light_shafts.rs scrolls dust on UV1 and fades by vertex alpha.
        if light_shafts.contains(&name) {
            light_shaft_draws += 1;
            let dust = source.additional_texcoords.first().cloned()
                .unwrap_or_else(|| source.texcoords.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, dust);
            let alpha: Vec<[f32; 4]> = if source.colors_argb.is_empty() {
                vec![[1.; 4]; source.positions.len()]
            } else {
                source.colors_argb.iter().map(|&[a, r, g, b]| [r, g, b, a].map(|c| f32::from(c) / 255.)).collect()
            };
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, alpha);
        }
        if let Some(maps) = car.mapped_ornaments.get(&name) {
            maps.prepare_mesh(source, &mut mesh);
        }
        if let Some(surface) = car.garage_surfaces.get(&name) {
            surface.prepare_mesh(source, &mut mesh);
        }
        if let Some(lamps) = &mut lamps {
            let map = car.object_emissive_materials.get(&name).filter(|e| e.atlas.is_none()).map(|e| e.texture.as_str());
            let places: Vec<_> = placements.iter().map(Mat4::from_cols_array).collect();
            lamps.draw(&prototype, &places, &source.positions, &source.texcoords, &draw.indices, map);
        }
        if ripple.contains(draw.material) {
            scenery_ripple::prepare(&mut mesh, &source.colors_argb, &draw.indices);
        }
        mesh.insert_indices(Indices::U16(draw.indices));
        crate::vertex_basis::insert_normals(&mut mesh, &source.normals);
        // The ornament batch submits prototype vertices in placement space.
        // Its instance basis is already supplied by ornaments.bin (F1164).
        let matrices = placements.iter().map(Mat4::from_cols_array).collect::<Vec<_>>();
        draw_count += matrices.len();
        triangles += mesh.count_vertices();
        let part_name = if lod {
            let name = format!("ornament/{level}/{}", String::from_utf8_lossy(draw.id));
            let first = lod_first[&prototype];
            let instances = (first..first + matrices.len() as u32).collect();
            if car.ornament_lods.parts.insert(name.clone(), (level, instances)).is_some() {
                return Err(format!("duplicate ornament level draw {name}").into());
            }
            name
        } else {
            String::from_utf8(draw.id.to_vec())?
        };
        car.parts.push(Part {
            name: part_name,
            joint: String::new(),
            material: name,
            mesh,
            matrices,
            wheel: None,
        });
    }
    for prototype in &placements.prototypes {
        let name = format!("{} Root", String::from_utf8_lossy(prototype.name));
        if !prototype.transforms.is_empty() && !selected.contains(&name) {
            return Err(format!("static prototype has no selected geometry {name}").into());
        }
    }
    for (container, path) in object_packages(route) {
        // Not every track ships the Le Mans sponsor package (Long Beach has
        // none); a binding that needs it still fails as unresolved below.
        if container == "lemans_sponsors.pssg" && !grid_formats::game_fs::is_file(root.join(&path)) {
            continue;
        }
        let bytes = read(&root.join(path))?;
        let tree = pssg::read_tree(&bytes)?;
        let pairs = car.mapped_ornaments.values().any(mapped_ornament::Maps::scene_pair);
        if pairs || car.object_emissive_materials.values().any(|e| e.atlas.is_some()) {
            let filters = crate::track_surface::TrackFilter::read(&tree)?;
            if pairs {
                for maps in car.mapped_ornaments.values_mut().filter(|m| m.scene_pair()) {
                    maps.resolve_bank(container, &filters);
                }
            }
            for (name, emissive) in &mut car.object_emissive_materials {
                if let Some(atlas) = &mut emissive.atlas {
                    let diffuse = car.bindings.get(name).map(String::as_str);
                    atlas.resolve(container, [diffuse, Some(&emissive.texture), emissive.atlas_specular.as_deref()], &filters);
                }
            }
        }
        for texture in texture::read_textures(&tree)? {
            let name = format!("{container}#{}", String::from_utf8(texture.id.to_vec())?);
            if let Some(lamps) = lamps.as_mut().filter(|l| l.wants(&name))
                && let Some(rgba) = crate::texture_upload::decode_format_levels(
                    texture.base_blocks, texture.width, texture.height, 1, texture.format,
                )
            {
                lamps.map(&name, (texture.width, texture.height), &rgba);
            }
            let (dds, levels) = texture.validated_dds();
            if levels == 1 {
                for emitter in car.object_emissive_materials.values_mut()
                    .filter(|e| e.atlas.is_some() && e.texture == name)
                {
                    emitter.atlas_dds = crate::texture_upload::animated_bc_prefix(&texture).map(Into::into);
                }
            }
            if let Some(existing) = car.textures.get(&name) {
                if existing != &dds {
                    return Err(format!("conflicting shared texture {name}").into());
                }
            } else {
                car.textures.insert(name, dds);
            }
        }
    }
    if let Some(lamps) = lamps {
        let (places, from) = lamps.lamps();
        println!("night_shadows derived_lamps={} from={from:?}", places.len());
        car.ornament_lods.lamps = places;
    }
    for (material, texture) in &car.bindings {
        if material.starts_with("objects/") && !car.textures.contains_key(texture) {
            return Err(format!("object texture unresolved {texture}").into());
        }
    }
    println!(
        "objects static_sources={} placed_draws={draw_count} light_shaft_draws={light_shaft_draws} unique_geometry_vertices={triangles} static_placements={} total_header_instances={} omitted_entity_instances={} textures={}",
        sources.len(),
        placements
            .prototypes
            .iter()
            .map(|p| p.transforms.len())
            .sum::<usize>(),
        placements.total_instances,
        placements.total_instances as usize
            - placements
                .prototypes
                .iter()
                .map(|p| p.transforms.len())
                .sum::<usize>(),
        car.textures.len()
    );
    println!("unplaced library prototypes={unplaced:?}");
    append_entities(root, route, car, &tree, &sources, &placements, &ripple)
}

pub(crate) fn append_entities(
    root: &Path,
    route: &Route,
    car: &mut Car,
    objects: &pssg::Tree<'_>,
    sources: &[mesh::Mesh<'_>],
    library: &ornaments::Ornaments<'_>,
    ripple: &std::collections::BTreeSet<&[u8]>,
) -> Result<route_cloth_cache::Loaded, Box<dyn std::error::Error>> {
    let placement_bytes = read(&root.join(route.file("objects.ens")))?;
    let placement_tree = pssg::read_tree(&placement_bytes)?;
    // The schema alone lists these types even on layouts without instances.
    // Do not open the template bank if this placement set never uses it;
    // some shipped static scenes pair it with an empty XML exported bank.
    if !(0..placement_tree.nodes.len()).any(|i| placement_tree.name(i) == b"TEMPLATEENTITYINSTANCE") {
        return Ok(route_cloth_cache::Loaded::default());
    }
    let type_bytes = read(&root.join(route.track_file("objecttypes.pssg")))?;
    let type_tree = pssg::read_tree(&type_bytes)?;
    let entities = entities::read(&placement_tree, &type_tree)?;
    let mut route_cloth = route_cloth_cache::append(root, route, car, &type_tree, objects, &entities)
        .inspect_err(|error| eprintln!("route cloth unavailable: {error}"))
        .unwrap_or_default();
    // Breakable entities draw their intact state as their own parts.
    let catalog = dynamic_props::catalog(root, route);
    let breakables = catalog
        .as_ref()
        .map(dynamic_props::by_entity)
        .unwrap_or_default();
    let mut placements: BTreeMap<&[u8], Vec<dynamic_props::Placement>> = BTreeMap::new();
    let mut cloth = 0;
    let mut boxes = 0;
    let mut cylinders = 0;
    let mut spheres = 0;
    let mut links = 0;
    for (index, entity) in entities.iter().enumerate() {
        cloth += entity.cloth.len();
        links += entity.links;
        let mut placed = std::collections::BTreeSet::new();
        for renderable in &entity.renderables {
            if renderable.container != b"objects.pssg" {
                return Err("unsupported entity renderable container".into());
            }
            // A component names a body inside a renderable. The intact draw
            // below already visits the whole subtree, even when several
            // bodies on this entity share it. Each still owns its shapes.
            if placed.insert(renderable.node) {
                placements
                    .entry(renderable.node)
                    .or_default()
                    .push(dynamic_props::Placement {
                        entity: index,
                        matrix: entity.transform,
                        breakable: breakables.get(&index).copied(),
                    });
            }
            for shape in &renderable.shapes {
                match shape.primitive {
                    entities::Primitive::Box { .. } => boxes += 1,
                    entities::Primitive::Cylinder { .. } => cylinders += 1,
                    entities::Primitive::Sphere { .. } => spheres += 1,
                }
            }
        }
    }
    route_cloth.tethers = tethered::prepare(root, objects, sources, &entities, &placements)
        .inspect_err(|error| eprintln!("tethered props unavailable: {error}"))
        .unwrap_or_default();
    let mut draw_count = 0;
    let mut triangles = 0;
    let closest_lod = scene::read_object_draws(objects, sources)?;
    let mut provisional_lod_instances = 0;
    let mut omitted_empty = 0;
    let mut omitted_unbound = 0;
    for (node, placements) in &placements {
        let mut draws = scene::read_renderable_draws(objects, sources, node)?;
        if draws.is_empty() {
            // A startup renderable holding anchors but no mesh (armco, tyre
            // stacks, cushions): draw its object's intact closest LOD, the
            // enclosing ROOTNODE's (F702). Until F702 the root was guessed
            // from a `<stem>_default_NN` name, which missed every armco
            // section and end (`armco_main_section_default`) and the
            // cushions: invisible barriers, on Washington 1,042 of 1,479
            // entities. Runtime substitution itself remains untraced [I].
            let Some(prototype) = scene::enclosing_root(objects, node) else {
                if route.is_default() {
                    return Err(format!(
                        "empty entity renderable {}",
                        String::from_utf8_lossy(node)
                    )
                    .into());
                }
                omitted_empty += placements.len();
                continue;
            };
            draws = closest_lod
                .iter()
                .filter(|d| d.prototype == Some(prototype))
                .cloned()
                .collect();
            if draws.is_empty() && !route.is_default() {
                omitted_empty += placements.len();
                continue;
            }
            if draws.is_empty() {
                return Err("provisional intact LOD unavailable".into());
            }
            provisional_lod_instances += placements.len();
            println!(
                "provisional entity intact LOD {:?} instances={}",
                String::from_utf8_lossy(prototype),
                placements.len()
            );
        }
        for draw in draws {
            let source = &sources[draw.source];
            let material = format!("objects/{}", String::from_utf8(draw.material.to_vec())?);
            if !car.bindings.contains_key(&material) {
                // Haruna's flag_a_01 has no diffuse binding; other routes omit
                // the draw (counted), the default route stays strict.
                if route.is_default() {
                    return Err(format!("unresolved entity material {material}").into());
                }
                omitted_unbound += 1;
                continue;
            }
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
            if !source.texcoords.is_empty() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, source.texcoords.clone());
            }
            if ripple.contains(draw.material) {
                scenery_ripple::prepare(&mut mesh, &source.colors_argb, &draw.indices);
            }
            triangles += draw.indices.len() / 3;
            mesh.insert_indices(Indices::U16(draw.indices));
            crate::vertex_basis::insert_normals(&mut mesh, &source.normals);
            dynamic_props::prepare_mesh(car, &material, source, &mut mesh);
            for placement in placements {
                if let Some(b) = placement.breakable {
                    draw_count += 1;
                    car.parts.push(Part {
                        name: dynamic_props::intact_name(b, node, draw.id),
                        material: material.clone(),
                        mesh: mesh.clone(),
                        matrices: vec![Mat4::from_cols_array(&scene::compose(
                            &draw.transform,
                            &placement.matrix,
                        ))],
                        wheel: None,
                        joint: String::new(),
                    });
                }
            }
            let matrices = placements
                .iter()
                .filter(|p| p.breakable.is_none())
                .map(|placement| {
                    Mat4::from_cols_array(&scene::compose(&draw.transform, &placement.matrix))
                })
                .collect::<Vec<_>>();
            if matrices.is_empty() {
                continue;
            }
            draw_count += matrices.len();
            car.parts.push(Part {
                name: entity_part(node, draw.id),
                joint: String::new(),
                material,
                mesh,
                matrices,
                wheel: None,
            });
        }
    }
    println!(
        "entities placements={} initial_renderables={} unique_renderables={} placed_draws={draw_count} unique_geometry_triangles={triangles} collision_boxes={boxes} collision_cylinders={cylinders} omitted_cloth_components={cloth} unimplemented_entity_links={links} provisional_lod_instances={provisional_lod_instances}",
        entities.len(),
        placements.values().map(Vec::len).sum::<usize>(),
        placements.len()
    );
    if omitted_unbound > 0 {
        println!("entities omitted_unbound_material_draws={omitted_unbound}");
    }
    if spheres > 0 {
        // Shape count, including contact-disabled bodies.
        println!("entities collision_spheres={spheres}");
    }
    if omitted_empty > 0 {
        println!("entities omitted_empty_renderable_instances={omitted_empty}");
    }
    if let Some(catalog) = &catalog {
        dynamic_props::append_pieces(car, catalog, objects, sources)?;
    }
    car.ornament_lods.collect_external(objects, &entities, &breakables, library);
    Ok(route_cloth)
}

pub(crate) fn entity_part(node: &[u8], draw: &[u8]) -> String {
    format!(
        "entity/{}/{}",
        String::from_utf8_lossy(node),
        String::from_utf8_lossy(draw)
    )
}

pub(crate) fn load_collision(root: &Path, route: &Route) -> Result<Car, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(route.file("track.jpk")))?;
    let archive = jpk::inspect(&bytes)?;
    let mut parts = Vec::new();
    let mut bounds = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut vertices = 0;
    let mut triangles = 0;
    let mut materials = std::collections::BTreeSet::new();
    for entry in &archive.entries {
        if !entry.name.ends_with(b".vcqtc")
            || entry.uncompressed_size as usize != entry.stored_data.len()
        {
            return Err("unsupported track collision entry".into());
        }
        let chunk = collision::read_vcqtc(&bytes[entry.stored_data.clone()])?;
        vertices += chunk.positions.len();
        triangles += chunk.triangles.len();
        for &p in &chunk.positions {
            let p = Vec3::from_array(p);
            bounds.0 = bounds.0.min(p);
            bounds.1 = bounds.1.max(p);
        }
        for (i, material) in chunk.materials.iter().enumerate() {
            let indices: Vec<u16> = chunk
                .triangles
                .iter()
                .filter(|t| t.material as usize == i)
                .flat_map(|t| t.indices)
                .collect();
            if indices.is_empty() {
                continue;
            }
            let material = format!(
                "collision/{}",
                std::str::from_utf8(material)?.trim_end_matches('\0')
            );
            materials.insert(material.clone());
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, chunk.positions.clone());
            mesh.insert_indices(Indices::U16(indices));
            mesh.compute_smooth_normals();
            parts.push(Part {
                name: format!("collision/{}", String::from_utf8_lossy(entry.name)),
                joint: String::new(),
                material,
                mesh,
                matrices: vec![Mat4::IDENTITY],
                wheel: None,
            });
        }
    }
    println!(
        "collision chunks={} vertices={vertices} triangles={triangles} material_groups={} codes={materials:?} bounds={:?}..{:?}",
        archive.entries.len(),
        parts.len(),
        bounds.0,
        bounds.1
    );
    Ok(Car {
        parts,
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
        center: (bounds.0 + bounds.1) * 0.5,
        radius: (bounds.1 - bounds.0).length() * 0.5,
        track: true,
        liveries: Vec::new(),
        low_lods: Vec::new(),
        ornament_lods: Default::default(),
        reflections: Default::default(),
        piece_skins: Default::default(),
        lamp_associations: Vec::new(),
    })
}
