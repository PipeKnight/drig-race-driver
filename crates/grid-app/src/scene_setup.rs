//! Scene setup moved out of main.rs (FIDELITY_BACKLOG row 143): the Startup system that spawns the loaded scene, its paint-mask resources and the texture-state report.

use super::*;
use std::collections::HashMap;

pub(crate) fn graphics_texture_state(images: Res<Assets<Image>>, mut emitted: Local<bool>) {
    if *emitted {
        return;
    }
    *emitted = true;
    let bc = images
        .iter()
        .filter(|(_, image)| {
            matches!(
                image.texture_descriptor.format,
                TextureFormat::Bc1RgbaUnorm
                    | TextureFormat::Bc1RgbaUnormSrgb
                    | TextureFormat::Bc3RgbaUnorm
                    | TextureFormat::Bc3RgbaUnormSrgb
            )
        })
        .count();
    println!(
        "graphics_texture_state poststartup=true bc1_bc3_assets={bc} {}",
        texture_upload::summary()
    );
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct PaintMaskResources<'w> {
    pub(crate) occlusion: ResMut<'w, body_occlusion::Prepared>,
    pub(crate) reflection: ResMut<'w, car_reflection_overlay::Masks>,
    /// The setup runs again for one car (garage_floor.rs).
    pub(crate) arriving: Option<Res<'w, garage_floor::Arriving>>,
    pub(crate) lamp_prepared: Option<Res<'w, lamp_signals::Prepared>>,
    pub(crate) lamp_optics: Option<Res<'w, car_reflection_overlay::lamp_linear_trial::Settings>>,
    pub(crate) foliage: Option<Res<'w, crate::night_lights::Foliage>>,
    pub(crate) scenery_environment: Option<Res<'w, car_reflections::SceneryEnvironment>>,
    pub(crate) water_cubes: Option<Res<'w, water_probe::WaterCubes>>,
    pub(crate) scenery_loading_light: Option<Res<'w, mapped_ornament::LoadingLight>>,
    #[cfg(feature = "paint-specular")]
    pub(crate) specular: ResMut<'w, body_specular::Prepared>,
    #[cfg(feature = "dlaa")]
    pub(crate) glazing: Option<Res<'w, native_glazing::Sampling>>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct RouteMeshes<'w> {
    forest: Option<Res<'w, source_trees::wind::Forest>>,
    planar: Option<ResMut<'w, track_surface::PlanarInputs>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    cloth: Option<ResMut<'w, route_cloth_cache::Prepared>>,
    tethers: Option<Res<'w, tethered::Scene>>,
    cloth_colour: Res<'w, route_cloth_cache::ColourMaterials>,
    cockpit: Option<Res<'w, cockpit::Cockpit>>,
    cockpit_light: Option<Res<'w, cockpit::surface::Scene>>,
    cockpit_surfaces: Option<ResMut<'w, Assets<cockpit::surface::Material>>>,
    linings: Option<ResMut<'w, Assets<cockpit::lining::Material>>>,
    windscreens: Option<ResMut<'w, Assets<cockpit::windscreen::Material>>>,
    stock_cabins: Option<ResMut<'w, Assets<cockpit::ownership::StockMaterial>>>,
    laser_materials: Option<ResMut<'w, Assets<object_materials::laser::LaserMaterial>>>,
    animated_atlases: Option<ResMut<'w, Assets<object_materials::animated_atlas::AnimatedMaterial>>>,
    lit_atlases: Option<ResMut<'w, Assets<object_materials::animated_atlas::LitMaterial>>>,
}

/// The rival on the intro's stage and those of a knockout's later matches.
type IntroStages<'w> = (Option<Res<'w, race_start::drift_stage::Stage>>, Option<Res<'w, race_start::drift_stage::Later>>);

// Bevy system parameters are separate ECS borrows, not a public call interface.
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup(
    mut commands: Commands,
    mut car: ResMut<Car>,
    geometry: RouteMeshes,
    material_assets: foundation_backing::SourceAssets,
    mut images: ResMut<Assets<Image>>,
    orbit: Res<Orbit>,
    capture: Option<ResMut<Capture>>,
    adapter: Res<bevy::render::renderer::RenderAdapterInfo>,
    device: Res<bevy::render::renderer::RenderDevice>,
    driving: Option<Res<Driving>>,
    (field, (intro_stage, later_stages), sun_tint): (Res<Field>, IntroStages, Option<Res<car_baked_shading::SunTint>>),
    lighting: (
        Res<graphics::Settings>,
        Option<Res<shadow_layout::TrackWorldFar>>,
        Res<bevy::render::renderer::RenderAdapter>,
    ),
    mut scattering_media: ResMut<Assets<bevy::light::atmosphere::ScatteringMedium>>,
    overrides: Option<Res<texture_overrides::Active>>,
    start: Option<Res<StartSequence>>,
    mut paint_masks: PaintMaskResources,
) {
    let _memory_tag = crate::mem_report::enter(crate::mem_report::Tag::Scene);
    let RouteMeshes {
        forest,
        planar,
        mut meshes,
        mut cloth,
        tethers,
        cloth_colour,
        cockpit,
        cockpit_light,
        cockpit_surfaces,
        linings,
        mut windscreens,
        mut stock_cabins,
        mut laser_materials,
        mut animated_atlases,
        mut lit_atlases,
    } = geometry;
    let arriving = paint_masks.arriving.is_some();
    let planar = planar.filter(|_| !arriving);
    let cockpit_slots = cockpit.as_ref().map(|c| c.slots.clone()).unwrap_or_default();
    let mut shadow_parents = BTreeMap::new();
    let has_cockpit = cockpit.is_some();
    let mut stock_cabin_handles = HashMap::new();
    let cockpit_surfaces = match (cockpit.as_deref(), cockpit_light.as_deref(), cockpit_surfaces) {
        (Some(cockpit), Some(light), Some(mut materials)) =>
            cockpit::surface::prepare(cockpit, light, &mut images, &mut materials),
        _ => BTreeMap::new(),
    };
    let (graphics, track_range, render_adapter) = lighting;
    let stages = intro_stage.iter().map(|stage| &**stage).chain(later_stages.iter().flat_map(|later| &later.0));
    let rivals: Vec<_> = stages.map(|stage| {
        let parent = commands.spawn((
            Name::new("Drift GP staged rival"),
            race_start::drift_stage::Rival(stage.rival_model),
            Transform::from_matrix(stage.rival_pose),
            Visibility::Hidden,
        )).id();
        (stage.rival_model, parent)
    }).collect();
    let sample_shading = render_adapter.get_downlevel_capabilities().flags
        .contains(wgpu::DownlevelFlags::MULTISAMPLED_SHADING);
    let ordered_samples = graphics.type2_motion_scale().is_some()
        && matches!(graphics.anti_aliasing, 1 | 2)
        && !matches!(graphics.reflection_mode, 1 | 2)
        && crate::object_samples::supported(&render_adapter, &device);
    if !arriving {
        println!(
            "renderer adapter={:?} backend={:?} driver={:?} driver_info={:?} features={:?}",
            adapter.name,
            adapter.backend,
            adapter.driver,
            adapter.driver_info,
            device.features()
        );
        println!("renderer limits={:?}", device.limits());
    }
    #[cfg(feature = "dlaa")]
    let native_glazing = paint_masks.glazing.is_some();
    // One grouped SystemParam preserves setup's existing argument count.
    let foundation_backing::SourceAssets { standard: mut materials, raw: mut source_materials, mut mesh_light, decals } = material_assets;
    let mut source_handles = std::collections::HashMap::new();
    let mut source_cutout_sampler = None;
    let mut source_coverage_parts = 0usize;
    let body_occlusion_handles = body_occlusion::upload(&mut paint_masks.occlusion, &mut images, graphics.sampler(false));
    let reflection_masks = paint_masks.reflection.upload(&mut images);
    let reflection_normals = paint_masks.reflection.upload_normals(&mut images);
    let reflection_general = paint_masks.reflection.upload_general(&mut images);
    let reflection_low_liveries = paint_masks.reflection.upload_low_liveries(&mut images, graphics.sampler(false));
    #[cfg(feature = "paint-specular")]
    let body_specular_handles = body_specular::upload(&mut paint_masks.specular, &mut images, graphics.sampler(false));
    let mut occluded_liveries = BTreeMap::new();
    let mut texture_handles = BTreeMap::new();
    for (name, dds) in &car.textures {
        let image = texture_upload::image_car(
            name,
            dds,
            graphics.car_sampler(name, car.track),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .expect("validated DDS image");
        if overrides.as_ref().is_some_and(|o| o.0.contains(name)) {
            println!("texture_override_image key={name:?} format={:?} size={:?} mip_levels={} scope=after-device-selection-shared-helper",image.texture_descriptor.format,image.texture_descriptor.size,image.texture_descriptor.mip_level_count);
        }
        texture_handles.insert(name.clone(), images.add(image));
    }
    // The garage paints its cars anew while a livery is designed.
    if car.track {
        let bodies: BTreeMap<_, _> = texture_handles.iter()
            .filter(|(key, _): &(&String, _)| key.ends_with("_main.tga"))
            .map(|(key, image): (&String, &Handle<Image>)| (key.clone(), image.clone())).collect();
        commands.queue(move |world: &mut World| {
            if let Some(mut repaint) = world.get_resource_mut::<garage_repaint::Repaint>() {
                repaint.bind(&bodies);
            }
        });
    }
    let mut encoded_views = mapped_ornament::Views::default();
    if let Some(bindings) = mesh_light.as_deref_mut()
        && graphics.enhanced() && graphics.track_grade
        && device.limits().max_bindings_per_bind_group > 112
        && track_surface::normal_layout_supported(&device)
        && track_surface::fragment_maps_supported(&device, 5, 5)
    {
        bindings.bind_banks(&car.mapped_ornaments, &texture_handles, &mut encoded_views, &mut images);
    }
    let mut material_handles = BTreeMap::new();
    let mut laser_handles = BTreeMap::new();
    let mut atlas_handles = BTreeMap::new();
    let mut lit_handles: BTreeMap<String, Handle<object_materials::animated_atlas::LitMaterial>> = BTreeMap::new();
    let fixed_atlas = mesh_light.as_deref().and_then(|b| b.fixed_atlas.as_ref())
        .filter(|_| graphics.enhanced() && graphics.track_grade
            && device.limits().max_bindings_per_bind_group > 106
            && track_surface::fragment_maps_supported(&device, 1, 1));
    let mut windscreen_handles = BTreeMap::new();
    let tread_normals = upload_tread_normals(&car, &field, &graphics, &mut images);
    let lamp_normal = lamp_materials::upload_normal(&car, graphics.lamp_reflectors, graphics.lamp_lenses, &mut images, graphics.sampler(false));
    commands.insert_resource(lamp_materials::Prepared(lamp_normal));
    if graphics.lamp_signals != lamp_signals::Mode::Off {
        commands.insert_resource(lamp_signals::upload(paint_masks.lamp_prepared.as_deref().expect("prepared actual lamp banks"), &mut images, graphics.sampler(false)));
    }
    let liveries = std::mem::take(&mut car.liveries);
    let mut livery_images: BTreeMap<(usize, String), Handle<Image>> = BTreeMap::new();
    let mut livery_materials: BTreeMap<(usize, String), Handle<StandardMaterial>> = BTreeMap::new();
    let bindings = car.bindings.clone();
    let lining = if has_cockpit
        && let (Some(light), Some(mut materials)) = (cockpit_light.as_deref(), linings)
        && let Some(cabin) = bindings.get("car0/Cabin").and_then(|key| texture_handles.get(key))
    {
        Some(cockpit::lining::Panels::new(&mut materials, light, cabin, sample_shading))
    } else {
        None
    };
    let track = car.track;
    let start = start.map(|s| s.clone()).unwrap_or_default();
    let start_light_images: Vec<Option<Handle<Image>>> = start
        .textures
        .iter()
        .map(|name| {
            texture_handles
                .get(&format!("objectstextures.pssg#{name}"))
                .cloned()
        })
        .collect();
    if graphics.object_coverage != object_materials::CoverageMode::Off && !arriving {
        assert!(car.parts.iter().any(|part| part.material == object_materials::COVERAGE_TARGET),
            "object coverage target absent: refusing misleading control/candidate");
    }
    let decal_materials = car.decal_materials.clone();
    let env_pass_rule = source_trees::env_pass_rule();
    let object_glass_materials = car.object_glass_materials.clone();
    let object_two_sided_materials = car.object_two_sided_materials.clone();
    let object_laser_materials = std::mem::take(&mut car.object_laser_materials);
    let source_csm_winding = crate::dev::var("GRID_DIAGNOSTIC_DIRECTIONAL_WINDING").as_deref() != Ok("legacy");
    let object_reversed_csm_materials = car.object_reversed_csm_materials.clone();
    let object_opaque_csm_materials = car.object_opaque_csm_materials.clone();
    let no_env_pass_materials = car.no_env_pass_materials.clone();
    // GRID_OBJECT_EMISSIVE=off leaves the maps out (matched before/after review).
    let object_emissive_materials = if crate::dev::var("GRID_OBJECT_EMISSIVE").as_deref() == Ok("off") {
        Default::default()
    } else {
        car.object_emissive_materials.clone()
    };
    let emissive_unit = graphics.emissive_unit.unwrap_or(graphics.sun_illuminance() / std::f32::consts::PI);
    let emissive_time = car.emissive_time;
    let mut emissive_drawn = 0;
    let mut emissive_missing = std::collections::BTreeSet::new();
    // Breakable-prop pieces of one library draw share a mesh asset.
    // Keyed by source mesh, draw and material, plus a hash of the indices;
    // each key keeps every distinct index list.
    let mut piece_meshes: std::collections::HashMap<(String, String, u64), Vec<Handle<Mesh>>> =
        std::collections::HashMap::new();
    let mut piece_parts = 0;
    let mut ornament_levels = std::mem::take(&mut car.ornament_lods);
    let derived_lamps = std::mem::take(&mut ornament_levels.lamps);
    let frames = if let Some(mut planar) = planar {
        planar.bind(&texture_handles, overrides.as_deref());
        planar.vehicle_frames.resolve(&mut car.low_lods)
    } else {
        Default::default()
    };
    let piece_skins = std::mem::take(&mut car.piece_skins);
    let ornament_shadows = !ornament_levels.parts.is_empty();
    // The static cubes (the scenery's and the water's) draw their own copies of the key features.
    let route_ornaments = (paint_masks.scenery_environment.is_some() || paint_masks.water_cubes.is_some())
        && water_probe::authored_scenery_ornaments();
    let mut route_probe_draws = 0usize;
    let mut lamp_optics_banks = car_reflection_overlay::lamp_linear_trial::Banks::default();
    let admitted_lamp_optics: Vec<_> = car.parts.iter().map(|part| {
        paint_masks.lamp_optics.as_ref().and_then(|settings| settings.resolve(
            &car.lamp_associations, part, &mut images, &mut lamp_optics_banks,
        ))
    }).collect();
    // Resolve against immutable source metadata before draining/moving mesh fields.
    let admitted_lamp_sections: Vec<_> = car.parts.iter().map(|part| {
        if graphics.lamp_signals == lamp_signals::Mode::Off { None }
        else { lamp_signals::receipt_for(&car, part).expect("preflight source lamp receipt") }
    }).collect();
    let cut_out_grilles: std::collections::HashSet<String> = car.reflections.iter()
        .filter(|(material, controls)| controls.cut_out_grille(material.rsplit('/').next().unwrap_or(material)))
        .map(|(material, _)| material.clone())
        .collect();
    for ((mut part, lamp_section), optics) in car.parts.drain(..)
        .zip(admitted_lamp_sections).zip(admitted_lamp_optics)
    {
        car_reflection_overlay::lamp_linear_trial::discard_unused_pod_basis(
            &mut part.mesh, optics.as_ref(), frames.high.contains(&part.material),
        );
        if graphics.enhanced()
            && graphics.smooth_tyres
            && part.wheel.is_some()
            && matches!(
                part.material
                    .strip_prefix("car0/")
                    .unwrap_or(&part.material)
                    .trim(),
                "Tyre Wall" | "Tyre Tread"
            )
        {
            match tyre_visual::refine(&mut part.mesh) {
                Ok((before, after)) => println!(
                    "tyre_visual part={:?} triangles={before}->{after} physics=unchanged",
                    part.name
                ),
                Err(error) => eprintln!("tyre_visual skipped part={:?}: {error}", part.name),
            }
        }
        let material = material_handles
            .entry(part.material.clone())
            .or_insert_with(|| {
                let name = match part_model(&part.material) {
                    Some(_) => part.material.split_once('/').unwrap().1,
                    None => &part.material,
                }
                .trim();
                let glass = matches!(
                    name,
                    "Window Glass" | "Grills Glass" | "Head Lights Glass" | "Rear Lights Glass"
                ) || name.starts_with("interior/glass/");
                let mut material = StandardMaterial {
                    base_color_texture: bindings
                        .get(&part.material)
                        .map(|texture| texture_handles[texture].clone()),
                    base_color: if name.starts_with("collision/") {
                        let rgb = match name.strip_prefix("collision/").unwrap() {
                            "STDR" => [0.23, 0.25, 0.28],
                            "GRAS" => [0.3, 0.47, 0.17],
                            "LGDR" => [0.63, 0.49, 0.32],
                            "MPDR" => [0.48, 0.51, 0.56],
                            "RMBL" => [0.82, 0.25, 0.23],
                            "ROCK" => [0.55, 0.47, 0.39],
                            "MUD" => [0.27, 0.18, 0.12],
                            "CONC" => [0.67, 0.68, 0.68],
                            _ => [1., 0., 1.],
                        };
                        Color::srgb(rgb[0], rgb[1], rgb[2])
                    } else if track && name == "batchmaterial" {
                        Color::srgb(0.28, 0.32, 0.38)
                    } else {
                        Color::WHITE
                    },
                    perceptual_roughness: if name == "Car Body Paint" { 0.32 } else { 0.7 },
                    metallic: if matches!(name, "Wheel" | "Bare Metal" | "Shiny Metal" | "Discs") {
                        0.6
                    } else {
                        0.0
                    },
                    alpha_mode: if name.starts_with("trees/") {
                        // `tree_fog` cuts trees with the original's light once more.
                        AlphaMode::Mask(source_trees::leaf_cut(true))
                    } else if name.starts_with("objects/")
                        || name.starts_with("interior/alpha/")
                    {
                        AlphaMode::Mask(0.5)
                    } else if name.strip_prefix("interior/").is_some_and(|role| role.starts_with(cockpit::NET)) {
                        AlphaMode::Mask(cockpit::NET_ALPHA)
                    } else if name.starts_with(route_cloth_cache::MATERIAL_PREFIX) {
                        // The source cloth draw passes alpha values greater than 25.
                        AlphaMode::Mask((25.0_f32 / 255.0).next_up())
                    } else if glass {
                        AlphaMode::Blend
                    } else if car_reflection_overlay::lamp_pod(name) && part_model(&part.material).is_some()
                        || cut_out_grilles.contains(&part.material)
                    {
                        // Badges, letters and the wire of grilles are cut out by their alpha.
                        AlphaMode::Mask(car_reflection_overlay::lamp_linear_trial::CUTOFF)
                    } else {
                        AlphaMode::Opaque
                    },
                    unlit: name.starts_with("collision/"),
                    double_sided: glass || name.starts_with("collision/") || name.starts_with("trees/"),
                    cull_mode: if glass || name.starts_with("collision/") || name.starts_with("trees/") {
                        None
                    } else {
                        Some(Face::Back)
                    },
                    ..default()
                };
                if name == "Car Body Paint" && (!track || part_model(&part.material) == Some(0)) {
                    material.occlusion_texture = body_occlusion_handles.get(&0).cloned();
                    #[cfg(feature = "paint-specular")]
                    body_specular::apply(&mut material, body_specular_handles.get(&0));
                }
                if decal_materials.contains(&part.material) {
                    track_decals::configure(&mut material);
                }
                if graphics.double_fence_wire && name == object_materials::COVERAGE_TARGET {
                    let original = material.base_color_texture.as_ref().expect("fence diffuse required");
                    let mut image = images.get(original).expect("loaded fence image").clone();
                    object_materials::double_wire(&mut image).expect("audited fence atlas");
                    material.base_color_texture = Some(images.add(image));
                }
                object_materials::configure(name, &object_glass_materials, &mut material);
                object_materials::configure_sidedness(name, &object_two_sided_materials, &mut material);
                object_materials::configure_coverage(graphics.object_coverage, name, &mut material);
                if let Some(emissive) = object_emissive_materials.get(name) {
                    match texture_handles.get(&emissive.texture) {
                        Some(texture) => {
                            object_materials::configure_emissive(emissive, texture.clone(), emissive_unit, emissive_time, &mut material);
                            emissive_drawn += 1;
                        }
                        None => {
                            emissive_missing.insert(emissive.texture.clone());
                        }
                    }
                }
                source_trees::configure_material(name, &mut material);
                if let Some(&(lamps, density)) = paint_masks.foliage.as_ref().and_then(|f| f.0.get(name)) {
                    night_lights::mark_foliage(&mut material, lamps, density);
                }
                if graphics.enhanced()
                    && graphics.layered_car
                    && (!track || part.material.starts_with("car0/"))
                {
                    car_materials::apply(name, &mut material);
                    if name == "Car Body Paint" {
                        material.clearcoat = graphics.paint_clearcoat;
                        material.clearcoat_perceptual_roughness = graphics.paint_coat_roughness;
                    }
                    if name == "Window Glass" {
                        material.perceptual_roughness = graphics.window_roughness;
                        material.reflectance = graphics.window_reflectance;
                    }
                }
                bind_tread_normal(track, &part.material, &tread_normals, &mut material);
                if let Some(tint) = &sun_tint {
                    tint.configure(&part.material, &mut material);
                }
                materials.add(material)
            })
            .clone();
        let laser = object_laser_materials.get(&part.material)
            .filter(|_| part.mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0))
            .zip(laser_materials.as_deref_mut())
            .and_then(|(controls, lasers)| {
                let texture = texture_handles.get(bindings.get(&part.material)?)?;
                Some(laser_handles.entry(part.material.clone()).or_insert_with(|| {
                    println!("object_laser material={:?} {controls:?}", part.material);
                    lasers.add(controls.material(texture.clone()))
                }).clone())
            });
        let animated = object_emissive_materials.get(&part.material)
            .filter(|e| e.atlas.is_some() && part.mesh.contains_attribute(Mesh::ATTRIBUTE_UV_1));
        let atlas_dds = animated.and_then(|e| e.atlas_dds.as_ref().filter(|_| {
            !overrides.as_ref().is_some_and(|o| o.0.contains(&e.texture))
        }));
        let lit_atlas = animated.zip(fixed_atlas).zip(lit_atlases.as_deref_mut())
            .filter(|_| part.mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0)
                && part.mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL))
            .and_then(|((emitter, light), atlases)| {
                if let Some(handle) = lit_handles.get(&part.material) {
                    return Some(handle.clone());
                }
                let base = materials.get(&material)?;
                base.emissive_texture.as_ref()?;
                let mask = texture_handles.get(emitter.atlas_specular.as_ref()?)?;
                let lit = emitter.atlas?.lit(base, &mut images, &mut encoded_views, mask, emitter, atlas_dds, light)?;
                println!("object_emissive_atlas material={:?} light=fixed", part.material);
                let handle = atlases.add(lit);
                lit_handles.insert(part.material.clone(), handle.clone());
                Some(handle)
            });
        // The separate route-probe copy keeps its ordinary animated material.
        let atlas_material = animated
            .and_then(|e| e.atlas)
            .filter(|_| lit_atlas.is_none() || route_ornaments)
            .zip(animated_atlases.as_deref_mut())
            .and_then(|(atlas, atlases)| {
                let base = materials.get(&material)?;
                base.emissive_texture.as_ref()?;
                Some(atlas_handles.entry(part.material.clone()).or_insert_with(|| {
                    println!("object_emissive_atlas material={:?} {atlas:?}", part.material);
                    let mut base = base.clone();
                    if lit_atlas.is_none() && graphics.enhanced() && graphics.track_grade {
                        // Additional levels regressed the ordinary sRGB branch.
                        atlas.apply_filters(&mut base, &mut images);
                    }
                    atlases.add(atlas.material(base))
                }).clone())
            });
        let source_material = if laser.is_none() && object_two_sided_materials.contains(&part.material) {
            assert!(decals.is_empty(), "source raw coverage has not admitted clustered decals");
            Some(source_handles.entry(material.id()).or_insert_with(|| {
                let base = materials.get(&material).expect("loaded source object base");
                let material = foundation_backing::source_material(base)
                    .unwrap_or_else(|error| panic!("source object material {:?}: {error}", part.material));
                let light = mesh_light.as_deref().and_then(|bindings| bindings.mesh_light(&part.material));
                let sampler = source_cutout_sampler
                    .get_or_insert_with(|| foundation_backing::mesh_cutout_sampler(&mut images));
                source_materials.add(foundation_backing::apply_rgb(
                     material, light, paint_masks.scenery_loading_light.as_deref(), sampler.clone(), ordered_samples,
                     crate::mapped_ornament::timeline_layout_supported(&device),
                  ))
            }).clone())
        } else { None };
        if source_material.is_some() { source_coverage_parts += 1; }
        let model = part_model(&part.material);
        let stage_parent = rivals.iter().find(|&&(index, _)| Some(index) == model).map(|&(_, parent)| parent);
        let interior = part.material.starts_with("car0/interior/");
        let stock_cabin = if has_cockpit && paint_masks.lamp_optics.is_none()
            && cockpit::ownership::StockCabin::matches(&part.material)
            && let Some(base) = materials.get(&material)
            && base.alpha_mode == AlphaMode::Opaque
            && let Some(cabins) = stock_cabins.as_mut()
        {
            Some(stock_cabin_handles.entry(material.id()).or_insert_with(|| {
                cabins.add(cockpit::ownership::StockCabin::material(base.clone(), sample_shading))
            }))
        } else {
            None
        };
        let cockpit_surface = cockpit_surfaces.get(&part.material)
            .filter(|s| !s.basis || part.mesh.contains_attribute(track_surface::SOURCE_BINORMAL))
            .map(|s| &s.material);
        let windscreen = if part.material.starts_with("car0/interior/glass/")
            && let Some(windscreens) = windscreens.as_mut()
        {
            Some(windscreen_handles.entry(material.id()).or_insert_with(|| {
                cockpit::windscreen::Variants::prepare(
                    cockpit.as_deref().filter(|_| cockpit_light.is_some()), &part.material,
                    materials.get(&material).expect("prepared windscreen material"),
                    &mut images, windscreens,
                )
            }))
        } else {
            None
        };
        // The side mirror glass dents with its housing (row 178).
        let follows_exterior =
            interior && damage_parts::takes_exterior_dents(damage_parts::Joint::new(&part.joint).name());
        // Deforming body parts own their mesh per car (any car of the model).
        let deformable = driving.as_ref().is_some_and(|d| {
            d.runtime.deformation_enabled
                || d.opponents
                    .as_ref()
                    .is_some_and(|o| o.multi.cars.iter().any(|c| c.deformation_enabled))
        }) && model.is_some() && stage_parent.is_none()
            && part.wheel.is_none()
            && part.material.split_once('/').map(|x| x.1) != Some("Aerials")
            && (!interior || follows_exterior);
        // The player's model is drawn on the player; other models only on
        // the opponents that drive them. In a scene where nobody drives,
        // every loaded car stands where it was placed (garage_cars.rs).
        let player_part = driving.is_none() || model.is_none_or(|m| m == 0);
        let ripple = scenery_ripple::Source::take(&mut part.mesh);
        let original = deformable.then(|| part.mesh.clone());
        let draw = forest.as_ref().and_then(|f| f.parts.get(&part.name)).copied();
        let facing = source_trees::FacingSource::from_draw(&part.name, &part.mesh, draw);
        let mut initial_bounds = part
            .mesh
            .compute_aabb()
            .expect("validated source mesh bounds");
        if let Some(source) = &facing {
            initial_bounds.half_extents += source.radius();
        }
        let shared = if deformable {
            None
        } else if let Some(key) = dynamic_props::piece_draw(&part.name) {
            piece_parts += 1;
            let indices = {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                if let Some(indices) = part.mesh.indices() {
                    indices.iter().for_each(|i| i.hash(&mut hasher));
                }
                hasher.finish()
            };
            let key = (key.to_owned(), part.material.clone(), indices);
            // The source fixes the vertices; shared only with equal indices.
            let same = |a: &Mesh| match (a.indices(), part.mesh.indices()) {
                (Some(x), Some(y)) => x.iter().eq(y.iter()),
                (x, y) => x.is_none() && y.is_none(),
            };
            let candidates = piece_meshes.entry(key).or_default();
            match candidates.iter().find(|h| meshes.get(*h).is_some_and(same)) {
                Some(handle) => Some(handle.clone()),
                None => {
                    let handle = meshes.add(part.mesh);
                    candidates.push(handle.clone());
                    Some(handle)
                }
            }
        } else {
            Some(meshes.add(part.mesh))
        };
        let ornament = ornament_levels.parts.get(&part.name);
        let tether_parts = tethers.as_ref().and_then(|scene| scene.parts.get(&part.name));
        for (index, matrix) in part.matrices.into_iter().enumerate() {
            let tether = tether_parts.and_then(|parts| parts.get(&index));
            let mesh = shared
                .clone()
                .unwrap_or_else(|| meshes.add(original.as_ref().unwrap().clone()));
            let probe_mesh = ripple.as_ref().map(|_| mesh.clone());
            let mesh = if facing.is_some() || ripple.is_some() {
                let own = meshes.get(&mesh).expect("source scenery mesh").clone();
                meshes.add(own)
            } else {
                mesh
            };
            // A shear a `Transform` cannot hold goes into the mesh. Trees and
            // what moves by itself keep their shared shape.
            let still = track && model.is_none() && stage_parent.is_none() && facing.is_none() && ripple.is_none()
                && tether.is_none() && !deformable && dynamic_props::piece_draw(&part.name).is_none()
                && !part.name.starts_with("trees/")
                && !part.material.starts_with(route_cloth_cache::MATERIAL_PREFIX);
            let sheared = if still { sheared_placement::split(matrix) } else { None };
            let (mesh, matrix, initial_bounds) = match sheared {
                Some((placed, shape)) => {
                    let shaped = sheared_placement::shaped(meshes.get(&mesh).expect("source scenery mesh"), shape);
                    let bounds = shaped.compute_aabb().expect("validated source mesh bounds");
                    (meshes.add(shaped), placed, bounds)
                }
                None => (mesh, matrix, initial_bounds),
            };
            let moving = driving.is_some() && model.is_some() && stage_parent.is_none();
            let transform = if moving {
                let runtime = &driving.as_ref().unwrap().runtime;
                let caliper = crate::Caliper::of(&part.joint);
                let motion = pose_part_motion(part.wheel, caliper.as_ref(), runtime.drawn_wheels());
                Mat4::from_cols_array(&runtime.pose()) * motion * matrix
            } else {
                matrix
            };
            let player_deforms = driving
                .as_ref()
                .is_some_and(|d| d.runtime.deformation_enabled);
            let mut entity = if player_part || stage_parent.is_some() {
                Some(commands.spawn((
                    Name::new(part.name.clone()),
                    Mesh3d(mesh.clone()),
                    Transform::from_matrix(transform),
                    initial_bounds,
                )))
            } else {
                None
            };
            #[cfg(target_os = "macos")]
            if moving && part.material == "car0/Aerials"
                && let Some(entity) = &mut entity
                && let Some(wire) = crate::spatial::AerialCoverage::new(&mesh, &mut meshes)
            {
                entity.insert(wire);
            }
            #[cfg(target_os = "macos")]
            if track && spatial::selective() && let Some(entity) = &mut entity {
                use track_grade::thin::{Part, posts};
                if moving {
                    if part.material == "car0/Aerials" {
                        entity.insert(Part::Wire);
                    } else if damage_parts::Joint::new(&part.joint).name() == "spoiler_b" {
                        entity.insert(Part::Wing);
                    }
                } else if model.is_none() && stage_parent.is_none() && facing.is_none()
                    && !decal_materials.contains(&part.material)
                    && !part.material.starts_with(route_cloth_cache::MATERIAL_PREFIX)
                    && let Some(source) = meshes.get(&mesh)
                    && let Some(posts) = posts(source, matrix, &initial_bounds)
                {
                    entity.insert(posts);
                }
            }
            if let Some(parent) = stage_parent && let Some(entity) = &mut entity {
                entity.insert(ChildOf(parent));
                if let Some(index) = part.wheel.or_else(|| Caliper::of(&part.joint).map(|c| c.0)) {
                    entity.insert(race_start::drift_stage::RivalWheel { index, rest: matrix });
                }
            }
            if let Some(source) = &ripple && let Some(entity) = &mut entity {
                source.attach(entity, matrix, initial_bounds);
            }
            if let Some(cloth) = &mut cloth
                && let Some(entity) = &mut entity
                && cloth.bind(&part.name, mesh.clone(), entity.id())
            {
                entity.insert(bevy::camera::visibility::NoAutoAabb);
            }
            if let Some(entity) = &mut entity
                && let Some(skin) = piece_skins.get(&part.name)
            {
                let id = entity.id();
                dynamic_props::attach_skin(&mut entity.commands(), id, skin);
            }
            if let Some(entity) = &mut entity {
                dynamic_props::tag(entity, &part.name, &Transform::from_matrix(transform));
                if let Some(tether) = tether {
                    entity.insert(*tether);
                }
            }
            if let Some(entity) = &mut entity {
                if let Some(pane) = &windscreen {
                    pane.attach(entity);
                } else if let Some(surface) = cockpit_surface {
                    entity.insert(MeshMaterial3d(surface.clone()));
                } else if let Some(cabin) = stock_cabin.as_deref() {
                    entity.insert(MeshMaterial3d(cabin.clone()));
                } else if let Some(source_material) = &source_material {
                    entity.insert(MeshMaterial3d(source_material.clone()));
                } else if let Some(laser) = &laser {
                    entity.insert(MeshMaterial3d(laser.clone()));
                } else if let Some(lit) = &lit_atlas {
                    entity.insert(MeshMaterial3d(lit.clone()));
                } else if let Some(atlas) = &atlas_material {
                    entity.insert(MeshMaterial3d(atlas.clone()));
                } else {
                    entity.insert(MeshMaterial3d(material.clone()));
                }
            }
            if let Some(source) = &facing
                && let Some(entity) = &mut entity
            {
                // The drawn quads reach `radius` past the collapsed centres in
                // the mesh asset; Bevy would recompute the bounds from those
                // centres on every `Mesh3d` change (spawn, ornament fades)
                // and cull a tree whose centre leaves the frustum.
                entity.insert((source.placed_at(matrix, index), bevy::camera::visibility::NoAutoAabb));
            }
            // Transparent laser cards and cached cloth draw outside the static caster list.
            if (laser.is_some() || part.material.starts_with(route_cloth_cache::MATERIAL_PREFIX)
                || decal_materials.contains(&part.material)
                || !source_trees::casts_sun_shadow(&part.name))
                && let Some(entity) = &mut entity
            {
                entity.insert(bevy::light::NotShadowCaster);
            } else if part.joint == scene_load::GROUND && !static_batch::ground_casts()
                && let Some(entity) = &mut entity
            {
                entity.insert((bevy::light::NotShadowCaster, static_batch::Ground));
            }
            let no_env_pass = env_pass_rule
                && (!source_trees::has_env_pass(&part.name)
                    || no_env_pass_materials.contains(&part.material)
                    || part.material.starts_with(route_cloth_cache::MATERIAL_PREFIX));
            if no_env_pass && let Some(entity) = &mut entity {
                entity.insert(source_trees::NoEnvPass);
            }
            if track && let Some(entity) = &mut entity {
                entity.insert(track_surface::SourcePart(part.material.clone()));
                if decal_materials.contains(&part.material) {
                    entity.insert((water_probe::RouteProbeDecal, mesh_stream::GroundLayer::Decal));
                }
                if source_csm_winding && object_reversed_csm_materials.contains(&part.material) {
                    entity.insert(bevy::pbr::ReverseDirectionalShadowCulling);
                }
                if object_opaque_csm_materials.contains(&part.material) {
                    entity.insert(bevy::mesh::MeshTag(object_materials::OPAQUE_CSM_TAG));
                }
            }
            if let Some(entity) = &mut entity {
                car_reflection_overlay::lamp_linear_trial::Cabin::attach(entity, &part.material);
                car_reflection_overlay::ExteriorGrill::attach(entity, &part.material);
            }
            if car_reflection_overlay::is_exterior_window(&part.material)
                && let Some(entity) = &mut entity
            {
                entity.insert(car_reflection_overlay::ExteriorWindow);
                #[cfg(feature = "dlaa")]
                if native_glazing {
                    entity.insert(native_glazing::Pane);
                }
            }
            if let (Some(entity), Some(optics)) = (&mut entity, &optics) {
                entity.insert(optics.clone());
            }
            if graphics.lamp_signals != lamp_signals::Mode::Off && stage_parent.is_none()
                && let Some(entity) = &mut entity
                && let Some(section) = lamp_section.clone()
            {
                entity.insert(lamp_signals::runtime::Receiver::from_receipt(0,&section).expect("preflight source lamp member"));
                lamp_signals::audit::spawned(entity,0,&section);
            }
            if let Some((level, instances)) = ornament
                && let Some(entity) = &mut entity
            {
                let instance = instances[index];
                if route_ornaments && !no_env_pass && ornament_levels.route_probe_level(instance) == Some(*level) {
                    let mut commands = entity.commands();
                    let mut probe = commands.spawn((
                        Name::new(format!("Route reflection {} #{instance}", part.name)),
                        water_probe::SceneryOrnament,
                        bevy::camera::visibility::RenderLayers::layer(water_probe::SCENERY_LAYER),
                        bevy::light::NotShadowCaster,
                        // The cheap probe does not run the main-view wind deformation.
                        Mesh3d(probe_mesh.unwrap_or_else(|| mesh.clone())),
                        Transform::from_matrix(transform),
                        Visibility::Visible,
                        initial_bounds,
                        track_surface::SourcePart(part.material.clone()),
                    ));
                    if let Some(source_material) = &source_material {
                        probe.insert(MeshMaterial3d(source_material.clone()));
                    } else if let Some(laser) = &laser {
                        probe.insert(MeshMaterial3d(laser.clone()));
                    } else if let Some(atlas) = &atlas_material {
                        probe.insert(MeshMaterial3d(atlas.clone()));
                    } else {
                        probe.insert(MeshMaterial3d(material.clone()));
                    }
                    if let Some(tether) = tether {
                        probe.insert(*tether);
                    }
                    route_probe_draws += 1;
                }
                // Level bounds are fixed at spawn (including the ripple envelope).
                // Every fade start and end marks `Mesh3d`
                // changed (`ornament_lod::respecialize_ranged`), and Bevy
                // would recompute the bounds over all its vertices each time
                // (row 173: about 600k vertices a frame on Le Mans).
                entity.insert((
                    ornament_lod::OrnamentLevel { instance, level: *level },
                    Visibility::Hidden,
                    bevy::camera::visibility::NoAutoAabb,
                ));
                if *level == ornament_levels.shadow_level(instance) {
                    entity.insert(bevy::camera::visibility::RenderLayers::layer(0));
                } else {
                    entity.insert(bevy::light::NotShadowCaster);
                }
            }
            if model == Some(0) && !moving && let Some(entity) = &mut entity {
                entity.insert(car_reflections::StationaryVehicle);
            }
            if moving && let Some(entity) = &mut entity {
                entity.insert((
                    MovingPart {
                        rest: matrix,
                        wheel: part.wheel,
                        lost_with_wheel: lost_with_wheel(&part.joint),
                    },
                    damage_parts::Joint::new(&part.joint),
                ));
                if let Some(caliper) = crate::Caliper::of(&part.joint) {
                    entity.insert(caliper);
                }
                car_reflection_overlay::DiscWheel::attach(entity, 0, &part.joint);
                if interior {
                    let glass = part.material.starts_with("car0/interior/glass/");
                    let mirror = part.material.starts_with("car0/interior/mirror/");
                    entity.insert((
                        cockpit::InteriorPart,
                        Visibility::Hidden,
                        bevy::camera::visibility::RenderLayers::layer(cockpit::LAYER),
                    ));
                    let role = part.material.strip_prefix("car0/interior/").expect("interior material key");
                    if glass || mirror {
                        // Neither casts in the source pass. The alternate
                        // cascade layout has no focus-list filter.
                        entity.insert(bevy::light::NotShadowCaster);
                    } else if !role.starts_with("lcd/") && !role.starts_with("motec/")
                    {
                        entity.insert(cockpit::ownership::FocusCaster);
                    }
                    if windscreen.is_none()
                        && !role.starts_with(cockpit::WORLD)
                        && !glass
                        && !mirror
                        && let Some(base) = materials.get(&material)
                        && base.alpha_mode == AlphaMode::Opaque
                    {
                        let cull = if cockpit_surface.is_some() {
                            StandardMaterial::default().cull_mode
                        } else {
                            base.cull_mode
                        };
                        entity.insert(cockpit::ownership::OpaqueOwner(cull));
                    }
                    if mirror {
                        entity.insert(cockpit::MirrorGlass);
                    }
                    if let Some(slots) = cockpit_slots.get(&part.joint) {
                        entity.insert(*slots);
                    }
                } else if let Some((_, joint)) = part.joint.split_once('_')
                    && cockpit.as_ref().is_some_and(|c| joint == "main_body" || c.shadow_components.contains(joint))
                {
                    shadow_parents.entry(joint.to_owned()).or_insert((entity.id(), matrix, player_deforms));
                }
                let dent_bind = original.as_ref().filter(|_| player_deforms)
                    .map(|_| model_offset(&driving.as_ref().unwrap().runtime).inverse() * matrix);
                if !interior && part.wheel.is_none()
                    && materials.get(&material).is_some_and(|base| matches!(base.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)))
                {
                    entity.insert(cockpit::ownership::ExteriorCaster);
                    if let Some(panels) = &lining {
                        panels.attach(entity, &mesh, &part.material, &mut meshes, dent_bind);
                    }
                }
                if part.material == "car0/Tyre Wall"
                    && let Some(wheel) = part.wheel
                {
                    entity.insert(sidewall_filter::Sidewall { car: 0, wheel });
                }
                if let (Some(source), Some(raw_bind)) = (&original, dent_bind) {
                    entity.insert(DeformingPart {
                        source: source.clone(),
                        raw_bind,
                        dents: Default::default(),
                    });
                }
            }
            if moving
                && !interior
                && let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref())
            {
                for car in 1..opponents.multi.cars.len() {
                    if model != Some(field.car_model[car]) {
                        continue;
                    }
                    let runtime = &opponents.multi.cars[car];
                    let caliper = crate::Caliper::of(&part.joint);
                    let motion = pose_part_motion(part.wheel, caliper.as_ref(), runtime.drawn_wheels());
                    // Deforming body parts own their mesh per car; others share it.
                    let own = original.as_ref().filter(|_| runtime.deformation_enabled);
                    let opponent_mesh = own.map_or_else(|| mesh.clone(), |m| meshes.add(m.clone()));
                    // Swap in this car's livery texture where the package has it.
                    let opponent_material = bindings
                        .get(&part.material)
                        .and_then(|texture| {
                            let dds = liveries.get(car - 1)?.get(texture)?;
                            Some((texture, dds))
                        })
                        .map_or_else(
                            || material.clone(),
                            |(texture, dds)| {
                                let image = livery_images
                                    .entry((car, texture.clone()))
                                    .or_insert_with(|| {
                                        images.add(
                                            texture_upload::image_car(
                                                texture,
                                                dds,
                                                graphics.car_sampler(texture, false),
                                                RenderAssetUsages::MAIN_WORLD
                                                    | RenderAssetUsages::RENDER_WORLD,
                                            )
                                            .expect("validated livery DDS image"),
                                        )
                                    })
                                    .clone();
                                livery_materials
                                    .entry((car, part.material.clone()))
                                    .or_insert_with(|| {
                                        let mut m = materials
                                            .get(&material)
                                            .expect("part material")
                                            .clone();
                                        m.base_color_texture = Some(image);
                                        materials.add(m)
                                    })
                                    .clone()
                            },
                        );
                    let opponent_material = if (graphics.source_body_occlusion || graphics.source_body_specular)
                        && part.material.rsplit('/').next() == Some("Car Body Paint")
                    {
                        occluded_liveries.entry((car, part.material.clone())).or_insert_with(|| {
                            let mut own = materials.get(&opponent_material).expect("opponent material").clone();
                            own.occlusion_texture = body_occlusion_handles.get(&car).cloned();
                            #[cfg(feature = "paint-specular")]
                            body_specular::apply(&mut own, body_specular_handles.get(&car));
                            materials.add(own)
                        }).clone()
                    } else { opponent_material };
                    let mut opponent = commands.spawn((
                        Name::new(format!("opponent{car} {}", part.name)),
                        Mesh3d(opponent_mesh),
                        MeshMaterial3d(opponent_material),
                        Transform::from_matrix(
                            Mat4::from_cols_array(&runtime.pose()) * motion * matrix,
                        ),
                        initial_bounds,
                        OpponentPart {
                            car,
                            rest: matrix,
                            wheel: part.wheel,
                            lost_with_wheel: lost_with_wheel(&part.joint),
                        },
                        damage_parts::Joint::new(&part.joint),
                    ));
                    if let Some(caliper) = crate::Caliper::of(&part.joint) {
                        opponent.insert(caliper);
                    }
                    car_reflection_overlay::DiscWheel::attach(&mut opponent, car, &part.joint);
                    car_reflection_overlay::lamp_linear_trial::Cabin::attach(&mut opponent, &part.material);
                    car_reflection_overlay::ExteriorGrill::attach(&mut opponent, &part.material);
                    if car_reflection_overlay::is_exterior_window(&part.material) {
                        opponent.insert(car_reflection_overlay::ExteriorWindow);
                        #[cfg(feature = "dlaa")]
                        if native_glazing {
                            opponent.insert(native_glazing::Pane);
                        }
                    }
                    if let Some(optics) = &optics {
                        opponent.insert(optics.clone());
                    }
                    if let Some(receipt)=lamp_section.as_ref() {
                        opponent.insert(lamp_signals::runtime::Receiver::from_receipt(car,receipt).expect("preflight source lamp member"));
                        lamp_signals::audit::spawned(&mut opponent,car,receipt);
                    }
                    if part.material == "car0/Tyre Wall"
                        && let Some(wheel) = part.wheel
                    {
                        opponent.insert(sidewall_filter::Sidewall { car, wheel });
                    }
                    if let Some(source) = own {
                        let model = model_offset(runtime);
                        opponent.insert(OpponentDeforming(DeformingPart {
                            source: source.clone(),
                            raw_bind: model.inverse() * matrix,
                            dents: Default::default(),
                        }));
                    }
                }
            }
        }
    }
    println!("source_object_coverage prepared_parts={source_coverage_parts} materials={} family=object_simple_mesh backend=actual_samples scope=prepared_materials_not_queued_draws", source_handles.len());
    if piece_parts > 0 {
        println!(
            "piece_meshes parts={piece_parts} draws={} meshes={}",
            piece_meshes.len(),
            piece_meshes.values().map(Vec::len).sum::<usize>()
        );
    }
    // Opponents cast their shadow with their model's coarsest level and draw
    // its low-detail levels as the original selects them; car_batch poses the
    // shadow body, merges the levels and shows one per car (docs/CAR_LOD.md).
    let low_lods = std::mem::take(&mut car.low_lods);
    if night_shadows::lamps() > 0 && driving.is_some() {
        commands.insert_resource(night_shadows::Casters::new(
            low_lods.iter().map(|low| (low.shadow.as_ref(), low.shadow_parts.as_ref())),
            &field.car_model,
        ));
        night_shadows::spawn_lamps(&mut commands, &derived_lamps);
    }
    let mut shadow_bodies_spawned = cockpit.as_ref().is_some_and(|c| {
        c.shadow_sections.spawn(&c.shadow_components, &shadow_parents, c.anchor, &mut commands, &mut meshes, &mut materials)
    });
    if car_batch::enabled()
        && let Some(opponents) = driving.as_ref().and_then(|d| d.opponents.as_ref())
    {
        let shadow_material = materials.add(StandardMaterial::default());
        for (m, low) in low_lods.into_iter().enumerate() {
            let cars: Vec<usize> = (1..opponents.multi.cars.len())
                .filter(|&k| field.car_model[k] == m)
                .collect();
            if let Some(shadow) = low.shadow.filter(|_| !cars.is_empty()) {
                let mesh = meshes.add(shadow);
                for &k in &cars {
                    commands.spawn((
                        Name::new(format!("opponent{k} shadow body")),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(shadow_material.clone()),
                        Transform::from_matrix(Mat4::from_cols_array(&opponents.multi.cars[k].pose())),
                        car_batch::shadow_layer(),
                        car_batch::ShadowBody { car: k },
                    ));
                    shadow_bodies_spawned = true;
                }
            }
            if car_lod::setting().is_none() || cars.is_empty() {
                continue;
            }
            for (level, mut part) in low.parts {
                let optics = paint_masks.lamp_optics.as_ref().and_then(|settings| settings.resolve(
                    low.lamp_association.as_ref(), &part, &mut images,
                    &mut lamp_optics_banks,
                ));
                car_reflection_overlay::lamp_linear_trial::discard_unused_pod_basis(
                    &mut part.mesh, optics.as_ref(), frames.low.contains(&part.material),
                );
                let lamp_receipt=if graphics.lamp_signals==lamp_signals::Mode::Off {None} else {lamp_signals::low_receipt(low.lamp_association.as_ref(),&part).expect("preflight low source lamp receipt")};
                let bounds = part.mesh.compute_aabb().unwrap_or_default();
                // Body parts deform with the car's field, as its LOD0 parts.
                let deformable = part.wheel.is_none()
                    && part.material.split_once('/').map(|x| x.1) != Some("Aerials");
                let shared = meshes.add(part.mesh.clone());
                let matrix = part.matrices[0];
                for &k in &cars {
                    let runtime = &opponents.multi.cars[k];
                    let caliper = crate::Caliper::of(&part.joint);
                    let motion = pose_part_motion(part.wheel, caliper.as_ref(), runtime.drawn_wheels());
                    // The material the car's LOD0 part of this name wears.
                    let key = (k, part.material.clone());
                    let Some(material) = occluded_liveries
                        .get(&key)
                        .or_else(|| livery_materials.get(&key))
                        .or_else(|| material_handles.get(&part.material))
                        .cloned()
                    else {
                        continue;
                    };
                    let own = deformable && runtime.deformation_enabled;
                    let mesh = if own { meshes.add(part.mesh.clone()) } else { shared.clone() };
                    let mut entity = commands.spawn((
                        Name::new(format!("opponent{k} LOD{level} {}", part.name)),
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        Transform::from_matrix(
                            Mat4::from_cols_array(&runtime.pose()) * motion * matrix,
                        ),
                        bounds,
                        OpponentPart {
                            car: k,
                            rest: matrix,
                            wheel: part.wheel,
                            lost_with_wheel: lost_with_wheel(&part.joint),
                        },
                        car_batch::LodPart { level },
                        car_batch::hidden_layer(),
                        bevy::light::NotShadowCaster,
                    ));
                    if let Some(caliper) = crate::Caliper::of(&part.joint) {
                        entity.insert(caliper);
                    }
                    car_reflection_overlay::DiscWheel::attach(&mut entity, k, &part.joint);
                    car_reflection_overlay::lamp_linear_trial::Cabin::attach(&mut entity, &part.material);
                    car_reflection_overlay::ExteriorGrill::attach(&mut entity, &part.material);
                    if car_reflection_overlay::is_exterior_window(&part.material) {
                        entity.insert(car_reflection_overlay::ExteriorWindow);
                        #[cfg(feature = "dlaa")]
                        if native_glazing {
                            entity.insert(native_glazing::Pane);
                        }
                    }
                    if let Some(optics) = &optics {
                        entity.insert(optics.clone());
                    }
                    if let Some(receipt)=lamp_receipt.as_ref() {
                        entity.insert(lamp_signals::runtime::Receiver::from_receipt(k,receipt).expect("preflight low source lamp member"));
                        lamp_signals::audit::spawned(&mut entity,k,receipt);
                    }
                    if own {
                        entity.insert(OpponentDeforming(DeformingPart {
                            source: part.mesh.clone(),
                            raw_bind: model_offset(runtime).inverse() * matrix,
                            dents: Default::default(),
                        }));
                    }
                }
            }
        }
    }
    // The reflecting car materials' saved controls (docs/CAR_REFLECTIONS.md).
    // Opponents' livery copies keep their part's controls and take their own
    // car's paint map; a shared material takes the first car of its model's.
    let first_of_model = |key: &str| {
        part_model(key)
            .and_then(|m| field.car_model.iter().position(|&c| c == m))
            .unwrap_or(0)
    };
    let reflective = material_handles
        .iter()
        .map(|(key, handle)| (first_of_model(key), key, handle))
        .chain(livery_materials.iter().map(|((k, key), handle)| (*k, key, handle)))
        .chain(occluded_liveries.iter().map(|((k, key), handle)| (*k, key, handle)))
        .filter_map(|(k, key, handle)| {
            let controls = *car.reflections.get(key)?;
            let glass = materials
                .get(handle)
                .is_some_and(|m| matches!(m.alpha_mode, AlphaMode::Blend));
            let role = key.rsplit('/').next().unwrap_or(key);
            let model = part_model(key).unwrap_or(0);
            let general = |map: car_reflection_overlay::GeneralMap| {
                reflection_general.get(model).map(|bank| bank[map as usize].clone()).unwrap_or_default()
            };
            let general_masks = controls.general_packed_map(role).map(general);
            let mask = controls.paint.filter(|_| general_masks.is_none())
                .and_then(|_| reflection_masks.get(&k).cloned());
            let body_surface = controls.paint.is_some() && !glass
                && car_reflection_overlay::paint_normal::body_atlas_role(role.as_bytes());
            let detail_maps = if let Some(map) = controls.disc_emissive_map() {
                general(map)
            } else if body_surface {
                general(car_reflection_overlay::GeneralMap::Scratch)
            } else {
                [None, None]
            };
            // S1 is model-and-tier-owned, including for the per-car diffuse
            // variants above. Mesh layout picks the bank, not the first draw
            // that populates the overlay cache for this material handle.
            let paint_normals = if let Some(map) = controls.general_normal_map(graphics.tread_normals) {
                general(map)
            } else if body_surface {
                reflection_normals.get(model).cloned().unwrap_or_default()
            } else {
                [None, None]
            };
            let texture = bindings.get(key);
            let explicit_override = texture.is_some_and(|name| overrides.as_ref().is_some_and(|o| o.0.contains(name)));
            let low_diffuse = if explicit_override {
                None
            } else if let Some(map) = controls.low_general_diffuse() {
                general(map)[1].clone()
            } else {
                reflection_low_liveries.get(k).and_then(|bank| bank.get(texture?)).cloned()
            };
            Some((handle.id(), car_reflection_overlay::Response {
                controls, glass, ordinary_source: controls.ordinary_source_finish(role),
                mask, general_masks, detail_maps, paint_normals, low_diffuse,
            }))
        })
        .collect::<bevy::platform::collections::HashMap<_, _>>();
    if arriving {
        // The rest of the scene stands already.
        commands.queue(move |world: &mut World| {
            world.get_resource_or_init::<car_reflection_overlay::Reflective>().0.extend(reflective);
        });
        return;
    }
    commands.insert_resource(car_reflection_overlay::Reflective(reflective));
    let night_emissive: Vec<_> = object_emissive_materials
        .iter()
        .filter(|(_, e)| e.night && !emissive_missing.contains(&e.texture))
        .filter_map(|(name, e)| Some((material_handles.get(name)?.clone(), e.clone())))
        .collect();
    println!(
        "object_emissive drawn={emissive_drawn} night={} emissive_time={emissive_time} unit={emissive_unit:.1} missing={emissive_missing:?}",
        night_emissive.len()
    );
    commands.insert_resource(object_materials::NightEmissive { materials: night_emissive, unit: emissive_unit, time: emissive_time });
    if let Some((name, material)) = material_handles.iter().find(|(name, _)| {
        car.object_emissive_materials.get(*name)
            .and_then(|binding| binding.texture.split_once('#'))
            .is_some_and(|(_, map)| map == start_lights::BOARD_MAP)
    })
        && start_light_images.iter().all(Option::is_some)
    {
        let textures: Vec<Handle<Image>> = start_light_images.into_iter().flatten().collect();
        let stage = crate::dev::var_os("GRID_ORDINARY_PARITY_POSE")
            .and_then(|_| crate::dev::var("GRID_PARITY_START_TEXTURE").ok())
            .map_or(0, |texture| {
                let stage = start.textures.iter().position(|name| name == &texture)
                    .expect("capture texture belongs to the authored start sequence");
                println!("ordinary_fixture start_texture={texture} stage={}", stage + 1);
                stage
            });
        if let Some(mut m) = materials.get_mut(material) {
            // The authored simple-emissive program adds the selected atlas at unit gain.
            m.emissive = LinearRgba::WHITE;
            m.emissive_exposure_weight = 0.;
            m.emissive_texture = Some(textures[stage].clone());
        }
        commands.insert_resource(StartLights {
            name: name.clone(),
            material: material.clone(),
            textures,
            stage,
        });
        println!(
            "start_lights enabled=true stages={} sequence_seconds={}",
            start.textures.len(),
            start.seconds
        );
    }
    if !track {
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.19, 0.23),
                perceptual_roughness: 0.9,
                ..default()
            })),
            Transform::from_xyz(0.0, -0.05, 0.0),
        ));
    }
    let authored_layout = shadow_layout::enabled();
    let shadow_size = graphics.shadow_quality.map_size();
    // The driving view has not been presented at Startup; PostUpdate follows it.
    let world_far = track_range.as_ref().map_or_else(
        || graphics.shadow_layout_far(),
        |range| range.for_view(camera::OwnCar::Whole),
    );
    let sun = commands
        .spawn((
            DirectionalLight {
                illuminance: graphics.sun_illuminance() * graphics.sun_level,
                color: graphics.sun_colour(),
                shadow_maps_enabled: shadow_size.is_some(),
                ..default()
            },
            graphics.sun_transform(),
            if authored_layout {
                shadow_layout::config(world_far)
            } else {
                graphics.cascades()
            },
        ))
        .id();
    commands.entity(sun).insert(source_light_trial::SourceSun);
    if ornament_shadows {
        if route_ornaments {
            println!("scenery_environment keyed_ornament_draws={route_probe_draws}");
        }
        commands.insert_resource(ornament_lod::Lods::new(ornament_levels));
    }
    // The sun also takes casters from the cockpit's layer and, with shadow
    // bodies or ornament shadow levels, theirs, which no camera draws.
    commands.entity(sun).insert(if shadow_bodies_spawned || ornament_shadows {
        car_batch::sun_layers().with(cockpit::LAYER)
    } else {
        bevy::camera::visibility::RenderLayers::from_layers(&[0, cockpit::LAYER])
    });
    if let Some(fill) = graphics.baseline_fill {
        commands.insert_resource(GlobalAmbientLight {
            color: Color::linear_rgb(fill.ambient[0], fill.ambient[1], fill.ambient[2]),
            brightness: fill.ambient_brightness,
            ..default()
        });
        // From opposite the sun, without shadows.
        let sun = graphics.sun_transform();
        commands.spawn((
            DirectionalLight {
                illuminance: fill.back_lux,
                color: Color::linear_rgb(fill.back[0], fill.back[1], fill.back[2]),
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_rotation(sun.rotation * Quat::from_rotation_x(std::f32::consts::PI)),
            source_light_trial::SourceBack,
        ));
    } else {
        commands.insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 450.0,
            ..default()
        });
    }
    let camera = commands
        .spawn((
            Camera3d::default(),
            camera_transform(&orbit),
            ViewerCamera,
            bevy::camera::visibility::RenderLayers::from_layers(&[0, cockpit::LAYER]),
        ))
        .id();
    graphics::configure(&mut commands, camera, &graphics, &mut scattering_media);
    if graphics.type2_motion_scale().is_some() {
        // Without the motion prepass only a cleared alpha marks a pixel as the
        // still world, so the stock cutouts of the scenery need it as well.
        let scenery = track_grade::depth_motion();
        let world_ids: Vec<_> = material_handles
            .iter()
            .filter(|(name, _)| cloth_colour.0.contains(*name) || (scenery && track_grade::scenery_cutout(name)))
            .map(|(_, handle)| handle.id())
            .collect();
        if !world_ids.is_empty() {
            println!("swig_world stock_materials={} scenery={scenery}", world_ids.len());
            commands.entity(camera).queue(move |mut view: EntityWorldMut| {
                if let Some(mut policy) = view.get_mut::<bevy::pbr::MainPassZeroAlphaMaterial>() {
                    policy.include_standard_materials(world_ids);
                }
            });
        }
    }
    if paint_masks.scenery_environment.is_some() && mapped_ornament::main_view_encoded_filter() {
        commands.entity(camera).insert(bevy::pbr::MainPassEncodedEnvironmentFilter::new::<
            crate::mapped_ornament::MappedMaterial,
        >());
        println!("scenery_environment main_view_filter=encoded");
    }
    if authored_layout {
        // After `configure`, which sets the enhanced profile's own size.
        commands.insert_resource(bevy::light::DirectionalLightShadowMap { size: shadow_size.unwrap_or(1024) });
        println!("shadow_layout quality={:?} map_size={} maps={} world_far={}", graphics.shadow_quality,
            shadow_size.unwrap_or(0), if shadow_size.is_some() { 3 } else { 0 }, world_far);
    }
    if driving.is_some() {
        commands.spawn((
            DrivingHud,
            crate::text_layers::TextLayer::Hud,
            Text::new(format!(
                "{} / {}\nPreparing practice timer",
                driving.as_ref().map_or("", |d| d.runtime.car().label()),
                driving
                    .as_ref()
                    .map_or_else(String::new, |d| track_label(d.runtime.route()))
            )),
            TextFont {
                font_size: FontSize::Px(22.),
                ..default()
            },
            TextColor(Color::srgb(0.93, 0.96, 1.)),
            BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.9)),
            Node {
                position_type: PositionType::Absolute,
                top: px(18.),
                left: px(18.),
                width: px(360.),
                padding: UiRect::all(px(14.)),
                ..default()
            },
            UiTargetCamera(camera),
        ));
    }
    if let Some(mut capture) = capture {
        let mut image = Image::new_target_texture(
            graphics.width,
            graphics.height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = images.add(image);
        commands
            .entity(camera)
            .insert(RenderTarget::Image(target.clone().into()));
        capture.target = Some(target);
    }
}
