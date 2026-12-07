//! A private depth image and matching source-material bindings for thin coverage.
use std::collections::{HashMap, HashSet};

use super::{SmokeDepth, SmokeMaterial};
use bevy::{
    camera::CameraUpdateSystems,
    prelude::*,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{TextureFormat, TextureUsages, TextureView},
        texture::GpuImage,
    },
};

#[derive(Clone, ExtractResource, Resource)]
pub(crate) struct ThinSmokeMaterials {
    ordinary_depth: Handle<Image>,
    depth: Handle<Image>,
    extent: UVec2,
    materials: HashMap<AssetId<SmokeMaterial>, Handle<SmokeMaterial>>,
}

impl ThinSmokeMaterials {
    pub(crate) fn material(
        &self,
        source: AssetId<SmokeMaterial>,
    ) -> Option<AssetId<SmokeMaterial>> {
        self.materials.get(&source).map(Handle::id)
    }

    pub(crate) fn depth(
        &self,
        images: &RenderAssets<GpuImage>,
        ordinary: &TextureView,
        extent: UVec2,
    ) -> Option<TextureView> {
        let live = images.get(&self.ordinary_depth)?;
        let edited = images.get(&self.depth)?;
        let texture = &edited.texture;
        let half = extent.map(|size| size.div_ceil(2));
        (self.extent == extent
            && live.texture_view.id() == ordinary.id()
            && texture.id() != live.texture.id()
            && texture.width() == half.x
            && texture.height() == half.y
            && texture.depth_or_array_layers() == 1
            && texture.sample_count() == 1
            && texture.format() == TextureFormat::Depth32Float
            && texture
                .usage()
                .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING))
        .then(|| edited.texture_view.clone())
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins(ExtractResourcePlugin::<ThinSmokeMaterials>::default())
        .add_systems(PostUpdate, maintain.after(CameraUpdateSystems));
}

#[allow(clippy::too_many_arguments)]
fn maintain(
    mut commands: Commands,
    camera: Single<
        &Camera,
        (
            With<crate::ViewerCamera>,
            With<crate::native_dlaa::DlaaView>,
        ),
    >,
    smoke: Query<&MeshMaterial3d<SmokeMaterial>>,
    ordinary: Option<Res<SmokeDepth>>,
    current: Option<Res<ThinSmokeMaterials>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SmokeMaterial>>,
    mut events: MessageReader<AssetEvent<SmokeMaterial>>,
) {
    let modified: HashSet<_> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    let Some(ordinary) = ordinary else {
        return;
    };
    let Some(extent) = camera
        .physical_viewport_size()
        .filter(|size| camera.is_active && size.min_element() != 0)
    else {
        return;
    };
    let owners: HashSet<_> = smoke.iter().map(|material| material.0.id()).collect();
    if owners.is_empty() {
        return;
    }
    let ready = current.as_ref().filter(|value| {
        value.extent == extent
            && value.ordinary_depth == ordinary.0
            && value.materials.len() == owners.len()
            && owners
                .iter()
                .all(|owner| value.materials.contains_key(owner))
    });
    if ready.is_some() && owners.is_disjoint(&modified) {
        return;
    }
    let Some(sources) = owners
        .iter()
        .map(|&id| {
            let original = materials.get(id)?;
            (original.extension.depth == ordinary.0).then(|| (id, original.clone()))
        })
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    if let Some(ready) = ready {
        for (id, mut source) in sources {
            if modified.contains(&id) {
                source.extension.depth = ready.depth.clone();
                if let Some(mut mirror) = materials.get_mut(&ready.materials[&id]) {
                    *mirror = source;
                }
            }
        }
        return;
    }
    let depth = images.add(SmokeDepth::image(extent.map(|size| size.div_ceil(2))));
    let mirrors = sources
        .into_iter()
        .map(|(id, mut source)| {
            source.extension.depth = depth.clone();
            (id, materials.add(source))
        })
        .collect();
    commands.insert_resource(ThinSmokeMaterials {
        ordinary_depth: ordinary.0.clone(),
        depth,
        extent,
        materials: mirrors,
    });
}
