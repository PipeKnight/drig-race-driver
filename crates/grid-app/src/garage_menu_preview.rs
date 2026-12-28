//! Identification of the preview branches in the authored Race Day page.

use bevy::{asset::RenderAssetUsages, prelude::*};
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use super::{Label, Menu, RaceDayPreview};
use crate::fe3d::Fe3dMaterial;

const BUNDLE: &str = "frontend/b_garage.pssg";
pub(super) const ROUTE_GRID: &str = "test_track_bg_test_track_bg";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PreviewPiece<'a> {
    CarFrame,
    CarImage,
    RouteFrame,
    RouteGrid,
    PersonalBest,
    WorldRecord,
    Route(&'a str),
}

/// The glyph that holds the maps of all layouts, one instance `tracks/KEY=KEY` each.
const MAPS: &str = "track_library";

fn map_key(name: &str) -> Option<&str> {
    name.strip_prefix("tracks/")?.split_once('=').map(|(_, key)| key)
}

/// Hangs the maps that only a pack's menu file has (the scenes from `packs` on)
/// beside the game's own, where the page places its map library.
pub(super) fn add_maps(scenes: &[&osd::Scene<'_>], packs: usize, placed: &mut Vec<osd_glyph::Placed>) {
    let name = |p: &osd_glyph::Placed| scenes[p.scene].nodes[p.node].name();
    let Some(library) = placed
        .iter()
        .position(|p| osd_glyph::instance_glyph(name(p)) == Some(MAPS))
    else {
        return;
    };
    let mut known: HashSet<String> =
        placed.iter().filter_map(|p| map_key(name(p))).map(str::to_ascii_lowercase).collect();
    let world = placed[library].world;
    for scene in packs..scenes.len() {
        let Some(root) = scenes[scene].node(&format!("{MAPS}_root")) else { continue };
        let maps = osd_glyph::expand_with(scenes, scene, root, &world, &|s, i| {
            // The root of a glyph does not move it, as in the game's own ones.
            if (s, i) == (scene, root) { Mat4::IDENTITY.to_cols_array() } else { scenes[s].nodes[i].local }
        });
        // Where each kept node went; a parent stands before its children.
        let mut place: Vec<Option<usize>> = Vec::with_capacity(maps.len());
        let mut new = Vec::new();
        for mut piece in maps {
            let parent = match piece.parent {
                None => Some(library),
                Some(parent) => place[parent],
            };
            let key = map_key(name(&piece));
            let Some(parent) = parent.filter(|_| key.is_none_or(|key| !known.contains(&key.to_ascii_lowercase()))) else {
                place.push(None);
                continue;
            };
            new.extend(key.map(str::to_ascii_lowercase));
            piece.parent = Some(parent);
            place.push(Some(placed.len()));
            placed.push(piece);
        }
        known.extend(new);
    }
}

pub(super) fn preview_piece<'a>(
    scenes: &'a [&osd::Scene<'_>],
    placed: &[osd_glyph::Placed],
    index: usize,
) -> Option<PreviewPiece<'a>> {
    let node = |i: usize| &scenes[placed[i].scene].nodes[placed[i].node];
    let piece = node(index);
    piece.render.as_ref()?;
    let ancestors = std::iter::successors(placed[index].parent, |&i| placed[i].parent);
    let mut route = None;
    let mut image = None;
    for name in ancestors.map(|i| node(i).name()) {
        if let Some((_, key)) = name
            .strip_prefix("tracks/")
            .and_then(|name| name.split_once('='))
        {
            route = Some(key);
        }
        match name {
            "library/car_free_race=car" if piece.name() == "unique=default" => {
                image = Some(PreviewPiece::CarImage);
            }
            "library/test_track_bg=grid" if piece.name() == "unique=default" => {
                image = Some(PreviewPiece::RouteGrid);
            }
            "object/free_race_car=car_pill" => return image.or(Some(PreviewPiece::CarFrame)),
            "object/free_race_track_face_whole=track" => {
                return Some(match piece.name() {
                    "text=pb" => PreviewPiece::PersonalBest,
                    "text=wr" => PreviewPiece::WorldRecord,
                    _ => route
                        .map(PreviewPiece::Route)
                        .or(image)
                        .unwrap_or(PreviewPiece::RouteFrame),
                });
            }
            _ => {}
        }
    }
    None
}

struct Picture {
    dds: Vec<u8>,
    wrap: [texture::Wrap; 2],
}

/// Compact CPU-side copies of the original picture payloads. No PSSG is
/// reparsed on navigation and only the displayed images reach the renderer.
#[derive(Default)]
pub(super) struct Pictures(HashMap<String, Picture>);

impl Pictures {
    /// The game's pictures, with those of the player's packs (extra content).
    pub(super) fn load(root: &Path) -> super::MenuResult<Self> {
        let mut out = Self::read(root, BUNDLE)?;
        for file in grid_tools::extra_content::picture_files() {
            match Self::read(root, &file) {
                Ok(more) => more.0.into_iter().for_each(|(id, picture)| {
                    out.0.entry(id).or_insert(picture);
                }),
                Err(error) => warn!("Race Day pictures of {file} unavailable: {error}"),
            }
        }
        Ok(out)
    }

    fn read(root: &Path, file: &str) -> super::MenuResult<Self> {
        let bytes = game_fs::read(root.join(file))?;
        let tree = pssg::read_tree(&bytes)?;
        let mut wraps = HashMap::new();
        for node in (0..tree.nodes.len()).filter(|&i| tree.name(i) == b"TEXTURE") {
            let id = tree.string(node, b"id")?;
            if id.starts_with(b"car_free_race_") || id == ROUTE_GRID.as_bytes() {
                wraps
                    .entry(id)
                    .or_insert_with(|| texture::wrap_at(&tree, node));
            }
        }
        let names: Vec<_> = wraps.keys().copied().collect();
        let mut pictures = HashMap::with_capacity(names.len());
        for source in texture::read_named(&tree, &names)? {
            let (dds, _) = source.validated_dds();
            let wrap = wraps[source.id];
            pictures
                .entry(String::from_utf8_lossy(source.id).into_owned())
                .or_insert(Picture { dds, wrap });
        }
        Ok(Self(pictures))
    }

    pub(super) fn image(&self, name: &str) -> Option<Image> {
        let Picture { dds, wrap } = self.0.get(name)?;
        crate::texture_upload::image_linear_ui(
            dds,
            crate::osd_scene::sampler(*wrap),
            RenderAssetUsages::RENDER_WORLD,
        )
        .map_err(|error| warn!("Race Day preview {name} unavailable: {error}"))
        .ok()
    }
}

struct Geometry {
    label: Label,
    mesh: Mesh,
    material: Fe3dMaterial,
}

/// Holds the authored layout library on the CPU. Only the chosen layout
/// contributes entities and GPU meshes.
#[derive(Resource)]
pub(super) struct Bank {
    pictures: Pictures,
    routes: HashMap<String, Vec<Geometry>>,
    pub(super) car_material: Option<Handle<Fe3dMaterial>>,
    shown: Option<RaceDayPreview>,
    spawned: Vec<Entity>,
}

impl Bank {
    pub(super) fn new(pictures: Pictures) -> Self {
        Self {
            pictures,
            routes: HashMap::new(),
            car_material: None,
            shown: None,
            spawned: Vec::new(),
        }
    }

    pub(super) fn add_route(
        &mut self,
        key: String,
        label: Label,
        mesh: Mesh,
        material: Fe3dMaterial,
    ) {
        self.routes.entry(key).or_default().push(Geometry {
            label,
            mesh,
            material,
        });
    }
}

pub(super) fn update(
    menu: Res<Menu>,
    mut bank: ResMut<Bank>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
) {
    let Some(selected) = menu.preview.as_ref() else {
        return;
    };
    let previous = bank.shown.as_ref();
    let picture_changed = previous.is_none_or(|previous| previous.picture != selected.picture);
    let layout_changed = previous.is_none_or(|previous| previous.route != selected.route);
    if picture_changed
        && let Some(handle) = &bank.car_material
        && let Some(mut material) = materials.get_mut(handle)
    {
        material.diffuse = bank
            .pictures
            .image(&selected.picture)
            .map_or_else(Handle::default, |image| images.add(image));
    }
    if layout_changed {
        for entity in bank.spawned.drain(..) {
            commands.entity(entity).despawn();
        }
        if let Some(geometry) = selected.route.as_ref().and_then(|key| bank.routes.get(key)) {
            bank.spawned = geometry
                .iter()
                .map(|piece| {
                    commands
                        .spawn((
                            piece.label.clone(),
                            Mesh3d(meshes.add(piece.mesh.clone())),
                            MeshMaterial3d(materials.add(piece.material.clone())),
                            Transform::default(),
                            Visibility::Hidden,
                        ))
                        .id()
                })
                .collect();
        }
    }
    if picture_changed || layout_changed {
        let picture_loaded = bank
            .car_material
            .as_ref()
            .and_then(|handle| materials.get(handle))
            .is_some_and(|material| material.diffuse != Handle::default());
        log_line!(
            "raceday_preview route={} meshes={} picture={} loaded={picture_loaded}",
            selected.route.as_deref().unwrap_or("-"),
            bank.spawned.len(),
            selected.picture,
        );
        bank.shown = Some(selected.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(nodes: &[(&str, Option<usize>, f32)]) -> osd::Scene<'static> {
        let node = |&(id, parent, x): &(&str, Option<usize>, f32)| osd::Node {
            id: id.into(),
            parent,
            local: Mat4::from_translation(Vec3::X * x).to_cols_array(),
            bounds: [0.; 6],
            render: None,
            text: None,
        };
        osd::Scene {
            textures: vec![],
            wraps: vec![],
            cubemaps: vec![],
            materials: vec![],
            nodes: nodes.iter().map(node).collect(),
            camera: None,
            cameras: vec![],
            animations: vec![],
        }
    }

    #[test]
    fn a_pack_adds_only_the_maps_that_the_game_lacks() {
        let game = scene(&[
            ("page_root", None, 0.),
            ("component/track_library=track", Some(0), 10.),
            ("track_library_root", None, 500.),
            ("tracks/old=old", Some(2), 0.),
            ("old_root", None, 0.),
            ("null=track", Some(4), 1.),
        ]);
        let pack = scene(&[
            ("track_library_root", None, 700.),
            ("library_simple=track", Some(0), 0.),
            ("tracks/OLD=OLD", Some(1), 0.),
            ("tracks/new=new", Some(1), 0.),
            ("old_root", None, 0.),
            ("null=track", Some(4), 2.),
            ("new_root", None, 0.),
            ("null=track", Some(6), 3.),
        ]);
        let scenes = [&game, &pack, &pack];
        let mut placed = osd_glyph::expand(&scenes[..1], 0, 0);
        let before = placed.clone();
        add_maps(&scenes, 1, &mut placed);
        assert_eq!(placed[..before.len()], before[..]);
        let shapes = |key: &str| -> Vec<f32> {
            let under = |i: usize| {
                std::iter::successors(Some(i), |&i| placed[i].parent)
                    .any(|i| map_key(scenes[placed[i].scene].nodes[placed[i].node].name()) == Some(key))
            };
            (0..placed.len())
                .filter(|&i| scenes[placed[i].scene].nodes[placed[i].node].name() == "null=track" && under(i))
                .map(|i| placed[i].world[12])
                .collect()
        };
        // One copy each, the new one where the page places the library.
        assert_eq!((shapes("old"), shapes("OLD"), shapes("new")), (vec![11.], vec![], vec![13.]));
        // Without a pack nothing changes.
        let mut same = before.clone();
        add_maps(&scenes[..1], 1, &mut same);
        assert_eq!(same, before);
    }
}
