//! Car models of the field moved out of main.rs (FIDELITY_BACKLOG row 143): model parts, tyre treads, diffuse bindings, grid slots, low LODs, liveries, series seed and speech identities.

use super::*;

/// Material/texture key prefix of the field's car model `m` (0 = the
/// player's model; `Field::models` order).
pub(crate) fn model_prefix(m: usize) -> String {
    format!("car{m}/")
}

/// The model index of a prefixed car material, e.g. `car1/Wheel` -> 1.
pub(crate) fn part_model(material: &str) -> Option<usize> {
    let rest = material.strip_prefix("car")?;
    let (index, _) = rest.split_once('/')?;
    index.parse().ok()
}

/// Prepared from the already loaded per-model car namespaces. No asset fallback.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TreadSource {
    pub(crate) key: String,
    pub(crate) parts: usize,
    pub(crate) missing_tangents: usize,
    pub(crate) texture_present: bool,
}

impl TreadSource {
    pub(crate) fn ready(&self) -> bool {
        self.parts > 0 && self.missing_tangents == 0 && self.texture_present
    }
}

/// Aggregate car identity comes only from append_car's carN namespace.
/// A standalone car scene has one explicitly unnamespaced player model0.
pub(crate) fn tread_part_model(track: bool, material: &str) -> Option<usize> {
    if material.rsplit('/').next()?.trim() != "Tyre Tread" {
        return None;
    }
    if track {
        part_model(material)
    } else {
        (material.trim() == "Tyre Tread").then_some(0)
    }
}

pub(crate) fn tread_sources(car: &Car, field: &Field) -> Result<Vec<TreadSource>, String> {
    let mut sources: Vec<_> = field
        .models
        .iter()
        .enumerate()
        .map(|(m, model)| {
            let texture = model.texture("tread_tm_nm");
            let key = if car.track || m != 0 {
                format!("{}{texture}", model_prefix(m))
            } else {
                texture
            };
            let texture_present = car.textures.contains_key(&key);
            TreadSource {
                key,
                parts: 0,
                missing_tangents: 0,
                texture_present,
            }
        })
        .collect();
    for part in &car.parts {
        let Some(m) = tread_part_model(car.track, &part.material) else {
            continue;
        };
        let source = sources.get_mut(m).ok_or_else(|| {
            format!(
                "Tyre Tread model index {m} absent from Field: {:?}",
                part.material
            )
        })?;
        source.parts += 1;
        source.missing_tangents +=
            usize::from(part.mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());
    }
    Ok(sources)
}

/// Prepare the same per-model linear images used by the material consumer.
pub(crate) fn upload_tread_normals(
    car: &Car,
    field: &Field,
    graphics: &graphics::Settings,
    images: &mut Assets<Image>,
) -> Vec<Option<Handle<Image>>> {
    let tread_sources =
        tread_sources(car, field).expect("loaded tread namespaces must reference Field models");
    tread_sources.iter().enumerate().map(|(model, source)| {
        if !graphics.enhanced() || !graphics.tread_normals { return None; }
        if !source.ready() {
            println!("tread_normal active=false model={model} key={:?} parts={} missing_tangents={} texture_present={} reason=source-not-ready",source.key,source.parts,source.missing_tangents,source.texture_present);
            return None;
        }
        let dds = car.textures.get(&source.key).expect("prepared tread texture remains present");
        let image=texture_upload::image_linear(dds,graphics.sampler(false),RenderAssetUsages::default()).expect("validated linear tread normal DDS");
        println!("tread_normal active=true srgb=false format={:?} frame=orthonormalized-source approximate=true model={model} key={:?}",image.texture_descriptor.format,source.key);
        Some(images.add(image))
    }).collect()
}

pub(crate) fn bind_tread_normal(
    track: bool,
    material_name: &str,
    normals: &[Option<Handle<Image>>],
    material: &mut StandardMaterial,
) {
    if let Some(model) = tread_part_model(track, material_name) {
        material.normal_map_texture = normals.get(model).cloned().flatten();
    }
}

// Provisional diffuse bindings recovered from executable static tuples. The
// texture names are per model (`lac_main.tga`, `bmw_main.tga`, ...).
pub(crate) fn diffuse(material: &str, model: &CarModel) -> Option<String> {
    let name = match material.trim() {
        "Car Body Paint" | "Matt" | "Shiny Metal" | "Bare Metal" | "Aerials" => "main",
        "Window Glass" | "Grills Glass" => "glass",
        "Cabin" => "cabin",
        "Wheel" | "Tyre Wall" => "wheel_tm",
        "Tyre Tread" => "tread_tm",
        "Suspension" => "susp",
        "Head Lights Pod" | "Rear Lights Pod" | "Lights Pod Matt" | "Head Lights Glass"
        | "Rear Lights Glass" | "Discs" | "Grills" => "lights",
        _ => return None,
    };
    Some(model.texture(name))
}

pub(crate) fn grid_slot(root: &Path, route: &Route, name: &str) -> Result<Mat4, Box<dyn std::error::Error>> {
    let marker = grid_tools::start_grid::StartGrid::read(root, route)?.slot(name)?;
    let transform = marker.horizontal_preview()?;
    println!(
        "grid marker {name} raw_matrix={:?} corners={:?} forward={:?}; horizontal preview only, final contact height/offset pending",
        marker.raw_transform, marker.corners, marker.forward
    );
    Ok(Mat4::from_cols_array(&transform))
}

/// Append field model `m`'s parts, materials and textures under
/// [`model_prefix`]; `anchor` places that model's NED coordinates.
pub(crate) fn append_car(
    root: &Path,
    lod: &str,
    car: &mut Car,
    anchor: Mat4,
    model: &CarModel,
    m: usize,
    livery: Option<&str>,
) -> Result<shadow_layout::ExteriorBounds, Box<dyn std::error::Error>> {
    let prefix = model_prefix(m);
    let (mut source, metadata) = scene_load::load_field_car(root, model, lod, livery, m == 0)?;
    for part in &mut source.parts {
        part.material = format!("{prefix}{}", part.material);
        for matrix in &mut part.matrices {
            *matrix = anchor * *matrix;
        }
    }
    for (name, data) in source.textures {
        car.textures.insert(format!("{prefix}{name}"), data);
    }
    for (name, texture) in source.bindings {
        car.bindings
            .insert(format!("{prefix}{name}"), format!("{prefix}{texture}"));
    }
    for association in source.lamp_associations {
        let association = association.in_namespace(&prefix);
        association.report();
        car.lamp_associations.push(association);
    }
    for (name, controls) in source.reflections {
        car.reflections.insert(format!("{prefix}{name}"), controls);
    }
    car.parts.extend(source.parts);
    while car.low_lods.len() <= m {
        car.low_lods.push(LowLod::default());
    }
    let mut low = low_lod(root, model, anchor, &prefix, &car.bindings);
    low.high_frames = metadata.frames;
    low.exhausts = metadata.exhausts.into_iter().map(|(part, matrix)| (part, anchor * matrix)).collect();
    low.smoke_nodes = metadata.smoke_nodes.into_iter().map(|(name, matrix)| (name, anchor * matrix)).collect();
    let mut authored = metadata.bounds;
    low.high_ao_bounds = authored.ao;
    if let Some(association) = &low.lamp_association { association.report(); }
    println!(
        "car_lod model={m} low_file={} shadow_triangles={} parts={}",
        model.file("_lowLOD.pssg"),
        low.shadow
            .as_ref()
            .and_then(|m| m.indices())
            .map_or(0, |i| i.len() / 3),
        low.parts.len()
    );
    authored.union = match (authored.union, low.shadow_bounds) {
        (Some(high), Some(low)) => Some(high.union(low)),
        (Some(high), None)
            if !grid_formats::game_fs::is_file(root.join(model.file("_lowLOD.pssg"))) =>
        {
            Some(high)
        }
        _ => None,
    };
    car.low_lods[m] = low;
    Ok(authored)
}

/// A model's low-detail file for its opponents (docs/CAR_LOD.md): levels 2..5
/// as parts placed like the LOD0 parts (`anchor` times the draw matrix,
/// materials under `prefix`, only materials the LOD0 parts have), and the
/// shadow caster as in the original (0x9CB5B0 pass 0x401), the coarsest level
/// (LOD5 `main_body`) merged into one position mesh. Empty without a low file;
/// that model keeps LOD0 and its parts' own shadows.
pub(crate) fn low_lod(
    root: &Path,
    model: &CarModel,
    anchor: Mat4,
    prefix: &str,
    bindings: &BTreeMap<String, String>,
) -> LowLod {
    let mut low = LowLod::default();
    let path = model.file("_lowLOD.pssg");
    let Ok(bytes) = read(&root.join(&path)) else {
        return low;
    };
    let Ok(tree) = pssg::read_tree(&bytes) else {
        return low;
    };
    low.low_frames = planar_frames::Candidates::read(&tree);
    low.shadow_bounds = shadow_layout::read_bounds(&tree, &path);
    low.lamp_association = Some(
        lamp_association::Package::read(
            &tree, &model.file("_lowLOD.pssg"),
            lamp_association::Bank::load(root, &model.file("_gen_low.pssg")),
        ).in_namespace(prefix),
    );
    let sources = match mesh::read_meshes(&tree) {
        Ok(sources) => sources,
        Err(error) => {
            low.lamp_association = low.lamp_association.take().map(|package|
                package.with_sections(Err(format!("low mesh reader unavailable: {error}"))));
            return low;
        }
    };
    let mut section_metadata = Vec::new();
    let mut section_errors = Vec::new();
    let paint_normal_materials = car_reflection_overlay::paint_normal::materials(&tree);
    for level in 2..=5u8 {
        let bundle = format!("LOD{level}_");
        let draws = match scene::read_draws(&tree, &sources, bundle.as_bytes()) {
            Ok(draws) => draws,
            Err(error) => {
                if (0..tree.nodes.len()).any(|i| tree.name(i) == b"MATRIXPALETTEBUNDLENODE"
                    && tree.string(i, b"id").is_ok_and(|id| id == bundle.as_bytes())) {
                    section_errors.push(format!("{bundle}: present bundle reader unavailable: {error}"));
                }
                continue;
            }
        };
        match lamp_sections::read(&tree, &sources, &draws, format!("LOD{level}_").as_bytes()) {
            Ok(mut sections) => section_metadata.append(&mut sections),
            Err(error) => section_errors.push(format!("LOD{level}_: {error}")),
        }
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut joints: Vec<(String, std::ops::Range<u32>)> = Vec::new();
        for draw in &draws {
            let source = &sources[draw.source];
            let matrix = anchor * Mat4::from_cols_array(&draw.transform);
            let base = positions.len() as u32;
            positions.extend(
                source.positions[draw.vertices.clone()]
                    .iter()
                    .map(|p| matrix.transform_point3(Vec3::from_array(*p)).to_array()),
            );
            let first = indices.len() as u32;
            indices.extend(draw.indices.iter().map(|&i| base + u32::from(i)));
            joints.push((String::from_utf8_lossy(draw.joint).into_owned(), first..indices.len() as u32));
            let Ok(name) = std::str::from_utf8(draw.material) else {
                continue;
            };
            let material = format!("{prefix}{name}");
            if !bindings.contains_key(&material) {
                continue;
            }
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                source.positions[draw.vertices.clone()].to_vec(),
            );
            if !source.texcoords.is_empty() {
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_UV_0,
                    source.texcoords[draw.vertices.clone()].to_vec(),
                );
            }
            mesh.insert_indices(Indices::U16(draw.indices.clone()));
            let normals = source.normals.get(draw.vertices.clone()).unwrap_or_default();
            crate::vertex_basis::insert_normals(&mut mesh, normals);
            if let Some(controls) = car_materials::shader_controls(source, draw.vertices.clone()) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, controls);
            }
            crate::car_reflection_overlay::lamp_linear_trial::retain_lamp_basis(
                &mut mesh, source, draw.vertices.clone(), draw.material, low.low_frames.stage(draw.material),
            );
            if paint_normal_materials.contains(draw.material) {
                car_reflection_overlay::paint_normal::retain(
                    &mut mesh, source, draw.vertices.clone(), car_reflection_overlay::paint_normal::LOW_AXIS,
                );
            }
            if name == "Tyre Tread"
                && let Some(tangents) = car_materials::tread_tangents(source, draw.vertices.clone())
            {
                mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
            }
            low.parts.push((
                level,
                Part {
                    name: String::from_utf8_lossy(draw.id).into_owned(),
                    joint: String::from_utf8_lossy(draw.joint).into_owned(),
                    material,
                    mesh,
                    matrices: vec![matrix],
                    wheel: wheel_joint(draw.joint),
                },
            ));
        }
        // The coarsest level present casts the shadow.
        if !indices.is_empty() {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_indices(Indices::U32(indices));
            if night_shadows::lamps() > 0 && night_shadows::separate(&joints) {
                low.shadow_parts = Some((mesh.clone(), joints));
            }
            mesh.compute_smooth_normals();
            low.shadow = Some(mesh);
        }
    }
    if let Some((level, _)) = low.parts.first() {
        low.low_ao_bounds = ground_ao::fade::render_bounds(&tree, format!("LOD{level}_").as_bytes());
    }
    if let Some(package) = low.lamp_association.take() {
        let sections = if section_errors.is_empty() { Ok(section_metadata) } else { Err(section_errors.join("; ")) };
        let package = package.with_sections(sections);
        package.report();
        low.lamp_association = Some(package);
    }
    low
}

/// Shipped high-detail liveries `livery_00..` of a model (Lacetti 10, BMW 13).
/// The installation's own: liveries a mod adds are the player's choice only
/// (docs/MODS.md section 5), so the opponents' field stays the original's.
pub(crate) fn livery_count(root: &Path, model: &CarModel) -> usize {
    (0..100)
        .take_while(|&i| grid_tools::extra_content::ships_livery(model.stem(), &root.join(model.livery(i))))
        .count()
}

/// Opponent `k`'s livery index: the series entry's, else its own shipped
/// livery (01, 02, ...; the player keeps 00). An opponent in the player's
/// car whose own livery is the player's chosen one wears 00 instead.
pub(crate) fn opponent_livery(
    root: &Path,
    model: &CarModel,
    series_liveries: &[Option<usize>],
    k: usize,
    player: (&CarModel, usize),
) -> usize {
    let count = livery_count(root, model).max(1);
    series_liveries.get(k - 1).copied().flatten().filter(|&i| i < count).unwrap_or_else(|| {
        let own = k % count;
        if own != 0 && own == player.1 && model.stem() == player.0.stem() { 0 } else { own }
    })
}

/// The player's livery number: `wanted` when its high-detail package
/// exists (from the installation or a mod), else 00. Logs the choice when it
/// is not the default.
pub(crate) fn choose_player_livery(root: &Path, model: &CarModel, wanted: usize) -> usize {
    if wanted == 0 {
        return 0;
    }
    if !grid_formats::game_fs::is_file(root.join(model.livery(wanted))) {
        println!("player_livery wanted={wanted:02} car={} missing; using 00", model.stem());
        return 0;
    }
    let source = grid_tools::extra_content::mod_liveries(model.stem())
        .into_iter()
        .find(|(n, _)| *n == wanted)
        .map_or_else(|| "install".to_owned(), |(_, m)| format!("mod:{m}"));
    println!("player_livery index={wanted:02} car={} source={source}", model.stem());
    wanted
}

pub(crate) fn hero_livery(model: &CarModel) -> String {
    format!("cars/{0}/livery_hero/textures_high/{0}_tex_high_hero.pssg", model.stem())
}

/// Livery package `livery_NN` of field model `m`, keyed like its textures.
pub(crate) fn load_livery(
    root: &Path,
    model: &CarModel,
    m: usize,
    index: usize,
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
    load_livery_package(root, &model.livery(index), m)
}

/// The livery package at `path` of field model `m`.
pub(crate) fn load_livery_package(
    root: &Path,
    path: &str,
    m: usize,
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
    let bytes = read(&root.join(path))?;
    let tree = pssg::read_tree(&bytes)?;
    let mut out = BTreeMap::new();
    for texture in texture::read_textures(&tree)? {
        let (dds, _) = texture.validated_dds();
        out.insert(
            format!(
                "{}{}",
                model_prefix(m),
                String::from_utf8(texture.id.to_vec())?
            ),
            dds,
        );
    }
    Ok(out)
}

/// One car's installed design before team art, overrides or race numbers.
/// A custom package has no database identity, even in a numbered folder.
pub(crate) struct LiveryOrigin {
    index: usize,
    diffuse: BTreeMap<String, [u8; 32]>,
    numbered: Option<(grid_formats::car_decals::Number, [u8; 32])>,
}

impl LiveryOrigin {
    pub(crate) fn installed(
        root: &Path,
        model: &CarModel,
        namespace: Option<usize>,
        index: usize,
        high: &BTreeMap<String, Vec<u8>>,
    ) -> Option<Self> {
        let path = root.join(model.livery(index));
        let modded = grid_formats::game_fs::overlay().is_some_and(|mods| mods.lookup(&path).is_some());
        if !grid_tools::extra_content::ships_livery(model.stem(), &path)
            || modded && !grid_tools::extra_content::is_pack_car(model.stem())
        {
            return None;
        }
        let prefix = namespace.map(model_prefix).unwrap_or_default();
        Some(Self::capture(model, &prefix, index, high))
    }

    fn capture(model: &CarModel, prefix: &str, index: usize, high: &BTreeMap<String, Vec<u8>>) -> Self {
        let diffuse = ["main", "wheel_tm", "cabin"].into_iter().filter_map(|suffix| {
            let key = format!("{prefix}{}", model.texture(suffix));
            let dds = high.get(&key)?;
            Some((key, grid_tools::private_parameters::sha256(dds)))
        }).collect();
        Self { index, diffuse, numbered: None }
    }

    fn still_shipped(&self, key: &str, high: &BTreeMap<String, Vec<u8>>) -> bool {
        self.diffuse.get(key).zip(high.get(key)).is_some_and(|(digest, dds)| {
            *digest == grid_tools::private_parameters::sha256(dds)
        })
    }

    pub(crate) fn exclude_overrides(&mut self, keys: &std::collections::BTreeSet<String>) {
        self.diffuse.retain(|key, _| !keys.contains(key));
    }

    /// Remember a composite only if it was made from this exact shipped body.
    pub(crate) fn record_number(
        &mut self,
        key: &str,
        high: &BTreeMap<String, Vec<u8>>,
        number: grid_formats::car_decals::Number,
        composed: &[u8],
    ) {
        self.numbered = self.still_shipped(key, high)
            .then(|| (number, grid_tools::private_parameters::sha256(composed)));
    }

    /// Reapply a known number on this car's own low body. A later edit to
    /// any atlas invalidates substitution for just that atlas.
    pub(crate) fn low_diffuse(
        &self,
        root: &Path,
        model: &CarModel,
        namespace: usize,
        high: &BTreeMap<String, Vec<u8>>,
        include_cabin: bool,
    ) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
        let prefix = model_prefix(namespace);
        let body = format!("{prefix}{}", model.texture("main"));
        let cabin = format!("{prefix}{}", model.texture("cabin"));
        let number = self.numbered.and_then(|(number, expected)| {
            (grid_tools::private_parameters::sha256(high.get(&body)?) == expected).then_some(number)
        });
        let names: Vec<_> = self.diffuse.keys()
            .filter(|key| include_cabin || **key != cabin)
            .filter(|key| (number.is_some() && **key == body) || self.still_shipped(key, high))
            .filter_map(|key| key.strip_prefix(&prefix).map(str::as_bytes))
            .collect();
        let path = grid_formats::game_fs::lod_sibling(&model.livery(self.index))
            .ok_or("livery has no low package path")?;
        if names.is_empty() || !grid_formats::game_fs::is_file(root.join(&path)) {
            return Ok(BTreeMap::new());
        }
        let bytes = read(&root.join(path))?;
        let tree = pssg::read_tree(&bytes)?;
        let mut low = BTreeMap::new();
        for texture in texture::read_named(&tree, &names)? {
            let key = format!("{prefix}{}", std::str::from_utf8(texture.id)?);
            let mut dds = texture.validated_dds().0;
            if key == body && let Some(n) = number {
                match crate::car_numbers::prepared(root, model, &dds, n) {
                    Ok(stamped) => dds = stamped,
                    Err(error) => {
                        eprintln!("source_vehicle_diffuse low_number_unavailable key={key}: {error}");
                        continue;
                    }
                }
            }
            low.insert(key, dds);
        }
        Ok(low)
    }
}

/// Return one slot per driving car, even for custom liveries and missing
/// low tiers. The field can contain several designs of a single model.
pub(crate) fn low_livery_banks(
    root: &Path,
    car: &Car,
    field: &Field,
    origins: &[Option<LiveryOrigin>],
    planar: bool,
) -> Vec<BTreeMap<String, Vec<u8>>> {
    std::iter::once(&car.textures).chain(&car.liveries).enumerate().map(|(i, high)| {
        let Some(Some(origin)) = origins.get(i) else { return BTreeMap::new() };
        let Some(&m) = field.car_model.get(i) else { return BTreeMap::new() };
        if (i == 0 && !planar) || car.low_lods.get(m).is_none_or(|lod| lod.parts.is_empty()) {
            return BTreeMap::new();
        }
        origin.low_diffuse(root, &field.models[m], m, high, planar).unwrap_or_else(|error| {
            eprintln!("source_vehicle_diffuse low_livery_unavailable car={i}: {error}");
            BTreeMap::new()
        })
    }).collect()
}

#[cfg(test)]
#[test]
fn low_livery_does_not_replace_composited_high_art() {
    let model = CarModel::new("lac").unwrap();
    let body = format!("{}{}", model_prefix(1), model.texture("main"));
    let wheel = format!("{}{}", model_prefix(1), model.texture("wheel_tm"));
    let mut high = BTreeMap::from([(body.clone(), vec![1]), (wheel.clone(), vec![2])]);
    let origin = LiveryOrigin::capture(&model, &model_prefix(1), 0, &high);
    assert!(origin.still_shipped(&body, &high));
    high.insert(body.clone(), vec![3]);
    assert!(!origin.still_shipped(&body, &high));
    assert!(origin.still_shipped(&wheel, &high));
    assert!(!origin.still_shipped(&format!("car0/{}", model.texture("wheel_tm")), &high));
}

#[cfg(test)]
#[test]
#[ignore = "requires the installed GRID liveries"]
fn low_livery_selects_installed_model_and_livery() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
    let atlas = |bank: &BTreeMap<String, Vec<u8>>, key: &str| {
        u32::from_le_bytes(bank[key][16..20].try_into().unwrap())
    };
    for (stem, namespace, index) in [("lac", 0, 1), ("bmw", 1, 2)] {
        let model = CarModel::new(stem).unwrap();
        let mut high = load_livery(&root, &model, namespace, index).unwrap();
        let origin = LiveryOrigin::installed(&root, &model, Some(namespace), index, &high).unwrap();
        let body = format!("{}{}", model_prefix(namespace), model.texture("main"));
        let wheel = format!("{}{}", model_prefix(namespace), model.texture("wheel_tm"));
        let low = origin.low_diffuse(&root, &model, namespace, &high, false).unwrap();
        assert_eq!(low.len(), 2);
        assert!(atlas(&low, &body) < atlas(&high, &body));
        assert!(atlas(&low, &wheel) < atlas(&high, &wheel));
        let stock_body = high.get_mut(&body).unwrap();
        let last = stock_body.last_mut().unwrap();
        *last ^= 1;
        let composited = origin.low_diffuse(&root, &model, namespace, &high, false).unwrap();
        assert!(!composited.contains_key(&body));
        assert_eq!(composited[&wheel], low[&wheel]);
    }
}

/// NED-to-physical translation of a runtime's car model: model wheel
/// coordinates are NED coordinates and the constructor shifts them into its
/// local physical frame.
pub(crate) fn model_offset(runtime: &grid_tools::source_vehicle::Runtime) -> Mat4 {
    let owner = &runtime.state.car.owner.vehicle;
    Mat4::from_translation(Vec3::new(
        f32::from_bits(owner[0x1630 / 4]),
        f32::from_bits(owner[0x1634 / 4]) - f32::from_bits(owner[0x1564 / 4]),
        f32::from_bits(owner[0x1638 / 4]),
    ))
}

/// Grid-fill seed of a series event: GRID_SERIES_SEED, else `profile`
/// (`ai_seed::field` fills it in a run that must repeat), else the clock
/// (docs/SERIES.md "Grid fill").
pub(crate) fn series_seed(profile: Option<u32>) -> u32 {
    crate::dev::var("GRID_SERIES_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(profile)
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u32)
        })
}

/// The race engineer's drivers: entry 0 is the player, entry k opponent k. `teammate` is the
/// career profile's opponent number (0 none); a career race has it, others do not.
pub(crate) fn speech_identities(root: &Path, opponents: &[Option<i32>], teammate: Option<usize>) -> grid_tools::speech::Identities {
    if opponents.iter().all(Option::is_none) {
        return grid_tools::speech::Identities { teammate_number: if teammate.is_some() { 0 } else { -1 }, ..Default::default() };
    }
    let drivers: Vec<Option<i32>> = std::iter::once(None).chain(opponents.iter().copied()).collect();
    match grid_tools::read_database(root) {
        Ok(db) => grid_tools::speech::Identities::load(&db, &drivers, teammate.filter(|&t| t > 0), teammate.is_some()),
        Err(error) => {
            warn!("Speech drivers unavailable: {error}");
            grid_tools::speech::Identities { teammate_number: -1, ..Default::default() }
        }
    }
}

// Only the explicit zero-bias treatment gets a manual branch. The caller's
// manual_window_sort cohort already fixes Window/Lacetti/Don0/sub0/LOD0/forward.
pub(crate) fn manual_base_mip_zero_admitted(
    manual_window_sort: bool,
    current_sort: bool,
    native_dlaa_build: bool,
    graphics: &graphics::Settings,
) -> bool {
    manual_window_sort && current_sort && native_dlaa_build
        && graphics.window_pilot == window_response::Mode::BaseMipZero
        && graphics.source_ibl && graphics.anti_aliasing == 3
        && graphics.width == 1920 && graphics.height == 1080
        && !graphics.dlaa_reset_every_frame
}
