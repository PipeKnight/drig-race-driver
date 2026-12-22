//! Material batch census (row 469, diagnostic, `GRID_MATERIAL_CENSUS=1`).
//!
//! Each opaque multi-draw call covers one batch set, keyed by pipeline, material bind
//! group and mesh slabs. A material type that is not bindless gives every material
//! asset its own bind group, so its visible meshes split into one draw call per
//! material. Every `GRID_MATERIAL_CENSUS_FRAMES` frames (default 600), this prints one
//! `material_census` line per material type, busiest first:
//! - entities with the material, and the visible ones among them;
//! - distinct material assets;
//! - distinct bind groups (slabs);
//! - whether any slot is above 0, which means the type is bindless.
use std::collections::{HashMap, HashSet};

use bevy::{
    pbr::{PreparedMaterial, RenderMaterialInstances},
    prelude::*,
    render::{
        erased_render_asset::ErasedRenderAssets, ExtractSchedule,
        MainWorld, RenderApp,
    },
};

#[derive(Resource)]
struct Census {
    every: u32,
    frame: u32,
}

pub(crate) fn install(app: &mut App) {
    if crate::dev::var("GRID_MATERIAL_CENSUS").ok().as_deref() != Some("1") {
        return;
    }
    let every = crate::dev::var("GRID_MATERIAL_CENSUS_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n: &u32| n > 0)
        .unwrap_or(600);
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .insert_resource(Census { every, frame: 0 })
            .add_systems(ExtractSchedule, report);
    }
}

#[derive(Default)]
struct TypeCounts {
    total: u32,
    visible: u32,
    assets: HashSet<bevy::asset::UntypedAssetId>,
    groups: HashSet<u32>,
    bindless: bool,
}

fn report(
    mut census: ResMut<Census>,
    main_world: Res<MainWorld>,
    instances: Res<RenderMaterialInstances>,
    materials: Res<ErasedRenderAssets<PreparedMaterial>>,
) {
    census.frame += 1;
    if census.frame < census.every {
        return;
    }
    census.frame = 0;
    let world: &World = &main_world;
    let mut by_type: HashMap<String, TypeCounts> = HashMap::new();
    for (main_entity, instance) in &instances.instances {
        let entity = main_entity.id();
        // Component type names need Bevy's `debug` feature, so the material's bind group
        // layout label (the AsBindGroup struct name, the extension's for ExtendedMaterial)
        // names the type instead.
        let Some(prepared) = materials.get(instance.asset_id) else {
            continue;
        };
        let props = &prepared.properties;
        let name = format!(
            "{}{}",
            props.material_layout.as_ref().map_or("?", |l| &l.label),
            if props.bindless { " (bindless)" } else { "" }
        );
        let counts = by_type.entry(name).or_default();
        counts.total += 1;
        let visible = world
            .get_entity(entity)
            .ok()
            .and_then(|e| e.get::<ViewVisibility>().map(|v| v.get()))
            .unwrap_or(false);
        if !visible {
            continue;
        }
        counts.visible += 1;
        counts.assets.insert(instance.asset_id);
        counts.groups.insert(prepared.binding.group.0);
        counts.bindless |= prepared.binding.slot.0 > 0;
    }
    let mut rows: Vec<_> = by_type.into_iter().collect();
    rows.sort_by(|a, b| b.1.groups.len().cmp(&a.1.groups.len()).then(b.1.visible.cmp(&a.1.visible)));
    let visible: u32 = rows.iter().map(|r| r.1.visible).sum();
    let groups: usize = rows.iter().map(|r| r.1.groups.len()).sum();
    eprintln!("material_census_report types={} visible={visible} groups={groups}", rows.len());
    for (name, c) in rows.iter().take(30) {
        eprintln!(
            "material_census total={} visible={} assets={} groups={} bindless={} type={}",
            c.total,
            c.visible,
            c.assets.len(),
            c.groups.len(),
            c.bindless,
            name
        );
    }
}
