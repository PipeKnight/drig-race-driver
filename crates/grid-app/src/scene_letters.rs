//! The front end's 3D lettering placed in the race scene: the title of a race
//! intro, the panel beside the introduced car, and the paired panels of the
//! staged intros and results. Fonts, materials and glyph nodes are the
//! package's own (`fePersistentDatabase.pssg`); a user supplies the texts and
//! where each panel stands.

use crate::{fe3d, osd_scene, results_art};
use bevy::{asset::RenderAssetUsages, ecs::system::SystemParam, mesh::MeshTag, prelude::*};
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};
use std::{collections::{HashMap, HashSet}, error::Error, path::Path};

/// The text nodes of the panels, by their authored names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Name,
    Car,
    Team,
    Grid,
    Winner,
    Loser,
    Round,
    TrackName,
    TrackType,
}

impl Field {
    fn from_node(name: &str) -> Option<Self> {
        Some(match name {
            "text=name" => Self::Name,
            "text=car" => Self::Car,
            "text=team" => Self::Team,
            "text=grid" => Self::Grid,
            "text=win_lose" => Self::Winner,
            "text=win_lose_1" => Self::Loser,
            "text=round" => Self::Round,
            "text=track_name" => Self::TrackName,
            "text=track_type" => Self::TrackType,
            _ => return None,
        })
    }

    /// The lines beside a car but for the big grid number.
    fn of_a_driver(self) -> bool {
        matches!(self, Self::Name | Self::Car | Self::Team)
    }
}

struct Glyph {
    field: Field,
    layout: osd::TextLayout,
    bounds: [f32; 6],
    material: usize,
    local: [f32; 16],
    parent: Mat4,
    channels: Vec<osd::Channel>,
}

impl Glyph {
    /// `anchor` uses world metres; the panel hierarchy and text mesh are in
    /// the FE's centimetres.
    fn transform(&self, anchor: Mat4, frame: f32) -> Mat4 {
        let local = if self.channels.is_empty() {
            self.local
        } else {
            let channels: Vec<_> = self.channels.iter().collect();
            results_art::animated(&self.local, &channels, frame)
        };
        anchor * Mat4::from_scale(Vec3::splat(0.01)) * self.parent * Mat4::from_cols_array(&local)
    }

    /// The corners of the box round the letters of `text`, in the world.
    fn corners(&self, font: &osd_scene::Font, text: &str, anchor: Mat4, frame: f32) -> [Vec3; 8] {
        let mesh = osd_scene::text_mesh_by_letter(font, text, &self.layout, &self.bounds);
        let all = || mesh.positions.iter().map(|&p| Vec3::from(p));
        let (low, high) = (all().fold(Vec3::INFINITY, Vec3::min), all().fold(Vec3::NEG_INFINITY, Vec3::max));
        let place = self.transform(anchor, frame);
        std::array::from_fn(|n| {
            let pick = |bit: usize, axis: usize| if n >> bit & 1 == 0 { low[axis] } else { high[axis] };
            place.transform_point3(Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2)))
        })
    }
}

fn read_font(root: &Path, name: &str) -> Result<osd_scene::Font, Box<dyn Error>> {
    let file = ["PSSG", "pssg"].into_iter().map(|ext| format!("frontend/fonts/{name}.{ext}"))
        .find(|file| game_fs::is_file(root.join(file))).ok_or("scene lettering font missing")?;
    let bytes = game_fs::read(root.join(&file)).map_err(|error| format!("{file}: {error}"))?;
    Ok(osd_scene::font(osd::read_font(&pssg::read_tree(&bytes)?)?))
}

/// The text glyphs of one authored panel instance.
pub(crate) struct Panel {
    glyphs: Vec<Glyph>,
}

impl Panel {
    /// Resolves the instance `root` through the shared glyph expander, so the
    /// owner's template transform is included. `channels` animate the texts.
    pub(crate) fn read(
        scene: &osd::Scene<'_>, root: usize, channels: &[osd::Channel], fields: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let glyphs: Vec<_> = osd_glyph::expand_with(
            &[scene], 0, root, &results_art::IDENTITY, &|_, node| scene.nodes[node].local,
        ).into_iter().filter_map(|placed| {
            let node = &scene.nodes[placed.node];
            Some(Glyph {
                field: Field::from_node(node.name())?,
                layout: node.text.clone()?,
                bounds: node.bounds,
                material: node.render.as_ref()?.material,
                local: node.local,
                parent: Mat4::from_cols_array(&placed.world) * Mat4::from_cols_array(&node.local).inverse(),
                channels: channels.iter().filter(|channel| results_art::targets(channel, node)).cloned().collect(),
            })
        }).collect();
        if glyphs.len() != fields {
            return Err(format!("{} has {} text glyphs, not {fields}", scene.nodes[root].name(), glyphs.len()).into());
        }
        Ok(Self { glyphs })
    }

    /// The driver's lines on the panel at `anchor`.
    #[cfg(test)]
    pub(crate) fn names<'a>(
        &self, root: &Path, anchor: Mat4, frame: f32, text_for: impl Fn(Field) -> &'a str,
    ) -> Option<Names> {
        let fonts: HashMap<_, _> = self.glyphs.iter()
            .map(|glyph| (glyph.layout.font.clone(), read_font(root, &glyph.layout.font).unwrap())).collect();
        Names::read(self.glyphs.iter(), |font| &fonts[font], anchor, frame, text_for)
    }

    #[cfg(test)]
    pub(crate) fn layouts(&self) -> impl Iterator<Item = (Field, &osd::TextLayout, [f32; 6])> {
        self.glyphs.iter().map(|glyph| (glyph.field, &glyph.layout, glyph.bounds))
    }

    /// Where the panel puts the middle of a text's box, with the panel at `anchor`.
    #[cfg(test)]
    pub(crate) fn middle(&self, anchor: Mat4, field: Field) -> Vec3 {
        let glyph = self.glyphs.iter().find(|glyph| glyph.field == field).unwrap();
        let [x0, y0, z0, x1, y1, z1] = glyph.bounds;
        glyph.transform(anchor, 0.).transform_point3(Vec3::new(x0 + x1, y0 + y1, z0 + z1) / 2.)
    }
}

struct PanelMaterial {
    values: fe3d::Values,
    dirt: Option<String>,
    pattern: Option<String>,
}

/// Panels and their materials as the package defines them.
pub(crate) struct Design {
    panels: Vec<Panel>,
    materials: HashMap<usize, PanelMaterial>,
}

impl Design {
    pub(crate) fn read(scene: &osd::Scene<'_>, panels: Vec<Panel>) -> Result<Self, Box<dyn Error>> {
        let mut design = Self { panels: Vec::new(), materials: HashMap::new() };
        for panel in panels {
            design.add(scene, panel)?;
        }
        Ok(design)
    }

    pub(crate) fn add(&mut self, scene: &osd::Scene<'_>, panel: Panel) -> Result<(), Box<dyn Error>> {
        for id in panel.glyphs.iter().map(|glyph| glyph.material) {
            let material = scene.materials.get(id).ok_or("scene lettering material missing")?;
            let values = fe3d::values(material).ok_or("unsupported scene lettering material")?;
            self.materials.insert(id, PanelMaterial {
                values,
                dirt: material.texture("TDirt1").map(str::to_owned),
                pattern: material.texture("TPattern").map(str::to_owned),
            });
        }
        self.panels.push(panel);
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn panel(&self, index: usize) -> &Panel {
        &self.panels[index]
    }

    /// Spawns the panels hidden, lit by `zone` from the node `lock`, each at
    /// its anchor and `frame`. The world has the material ([`fe3d::plugin`]).
    pub(crate) fn spawn(
        self, world: &mut World, root: &Path, zone: &str, lock: Mat4, anchors: &[(Mat4, f32)],
    ) -> Result<Letters, Box<dyn Error>> {
        if anchors.len() != self.panels.len() {
            return Err("scene lettering needs one place for each panel".into());
        }
        let params = game_fs::read(root.join(results_art::PARAMS))?;
        let lights = fe3d::Lights::read(std::str::from_utf8(&params)?, "ingame", Some(zone))
            .ok_or("scene lettering lights missing")?;
        let read = |file: &str| game_fs::read(root.join(file)).map_err(|error| format!("{file}: {error}"));
        let ([reflection], _) = osd_scene::cubes(&read, &[(results_art::CUBES, ["env_sharp.dds"])])?;
        let bundle = read(results_art::BUNDLE)?;
        let bundle = pssg::read_tree(&bundle)?;
        let wanted = self.materials.values().flat_map(|material| [&material.dirt, &material.pattern])
            .filter_map(|name| name.as_deref().map(str::as_bytes)).collect::<HashSet<_>>();
        let mut images = HashMap::new();
        for asset in texture::read_named(&bundle, &wanted.into_iter().collect::<Vec<_>>())? {
            let wrap = texture::wrap(&bundle, asset.id).unwrap_or([texture::Wrap::Repeat; 2]);
            let (dds, _) = asset.validated_dds();
            let image = crate::texture_upload::image_linear_ui(&dds, osd_scene::sampler(wrap), RenderAssetUsages::RENDER_WORLD)?;
            images.insert(std::str::from_utf8(asset.id)?.to_owned(), image);
        }
        let mut fonts = HashMap::new();
        for glyph in self.panels.iter().flat_map(|panel| &panel.glyphs) {
            let name = &glyph.layout.font;
            if fonts.contains_key(name) {
                continue;
            }
            fonts.insert(name.clone(), read_font(root, name)?);
        }
        let reflection = world.resource_mut::<Assets<Image>>().add(reflection);
        let images = images.into_iter().map(|(name, image)| (name, world.resource_mut::<Assets<Image>>().add(image)))
            .collect::<HashMap<_, _>>();
        let image = |name: Option<String>| name.and_then(|name| images.get(&name).cloned()).unwrap_or_default();
        let constants = lights.constants(None, None, 0.);
        let materials = self.materials.into_iter().map(|(id, PanelMaterial { values, dirt, pattern })| {
            let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(fe3d::Fe3dMaterial {
                shadow: Handle::default(),
                two_sided: false,
                cull_back_faces: false,
                solid: true,
                sort_bias: 0.,
                reflection: reflection.clone(),
                values,
                dirt: image(dirt),
                pattern: image(pattern),
                diffuse: Handle::default(),
                constants,
            });
            (id, (handle, values.a.y as u32))
        }).collect::<HashMap<_, _>>();
        let panels = self.panels.into_iter().zip(anchors).map(|(panel, &(anchor, frame))| {
            let glyphs = panel.glyphs.into_iter().map(|glyph| {
                let (material, family) = &materials[&glyph.material];
                let entity = world.spawn((
                    Transform::from_matrix(glyph.transform(anchor, frame)),
                    Visibility::Hidden,
                    Mesh3d::default(),
                    MeshMaterial3d(material.clone()),
                    MeshTag(0),
                    bevy::camera::visibility::NoFrustumCulling,
                )).id();
                DrawGlyph { glyph, entity, family: *family, text: String::new() }
            }).collect();
            LivePanel { glyphs, anchor, names: None }
        }).collect();
        Ok(Letters {
            panels, fonts, lights, lock, materials: materials.into_values().map(|(material, _)| material).collect(),
        })
    }
}

/// The front end counts centimetres; the race's world is in metres. The scale
/// of the letters' dirt and pattern is the front end's.
const CENTIMETRES: f32 = 100.;

/// What of the race lights the letters: the track's own surroundings, which
/// they mirror in a race (reflection mode 3 of 0x4DCFA0), and its sun, which
/// the third light follows in a zone that does not lock it (0x4DFC00).
#[derive(SystemParam)]
pub(crate) struct Surroundings<'w> {
    scenery: Option<Res<'w, crate::car_reflections::SceneryEnvironment>>,
    graphics: Option<Res<'w, crate::graphics::Settings>>,
}

impl Surroundings<'_> {
    /// Bearing and elevation as 0x4DFC00 hands them to 0x4CFE40, both as a
    /// share of 360 degrees. That function takes the elevation as a share of
    /// 180, so the light stands at half the sun's height [D].
    fn sun(&self) -> Option<[f32; 2]> {
        let sun = self.graphics.as_ref()?.saved_sun?;
        Some([sun.rotation_degrees / 360., sun.height_degrees / 360.])
    }
}

struct DrawGlyph {
    glyph: Glyph,
    entity: Entity,
    family: u32,
    text: String,
}

struct LivePanel {
    glyphs: Vec<DrawGlyph>,
    anchor: Mat4,
    /// What [`Letters::move_names`] does to a driver's lines.
    names: Option<[Mat4; 2]>,
}

/// A driver's lines as they stand on a panel.
#[derive(Clone, Debug)]
pub(crate) struct Names {
    /// The corners of the boxes round the letters.
    pub(crate) corners: Vec<Vec3>,
    /// The panel's sideways axis.
    pub(crate) across: Vec3,
    /// The corners of the big grid number's box below them, if there is one.
    pub(crate) number: Vec<Vec3>,
}

impl Names {
    /// The lines of `glyphs` with the texts of `text_for`; none if all are empty.
    fn read<'a, 'g>(
        glyphs: impl Iterator<Item = &'g Glyph> + Clone, font: impl Fn(&str) -> &'g osd_scene::Font,
        anchor: Mat4, frame: f32, text_for: impl Fn(Field) -> &'a str,
    ) -> Option<Self> {
        let boxes = |wanted: fn(Field) -> bool| {
            glyphs.clone().filter(move |glyph| wanted(glyph.field)).filter(|glyph| !text_for(glyph.field).is_empty())
                .flat_map(|glyph| glyph.corners(font(&glyph.layout.font), text_for(glyph.field), anchor, frame))
                .collect::<Vec<_>>()
        };
        let corners = boxes(Field::of_a_driver);
        (!corners.is_empty()).then(|| Self {
            corners,
            across: anchor.x_axis.truncate().normalize_or_zero(),
            number: boxes(|field| field == Field::Grid),
        })
    }
}

/// Spawned panels, drawn by [`Letters::draw`] and lit by [`Letters::light`].
pub(crate) struct Letters {
    panels: Vec<LivePanel>,
    fonts: HashMap<String, osd_scene::Font>,
    lights: fe3d::Lights,
    /// The node the scene's `material` cue names. Its axes turn every light,
    /// the race's sun too (0x4DCCE0, 0x4CFE40), wherever the camera looks.
    lock: Mat4,
    materials: Vec<Handle<fe3d::Fe3dMaterial>>,
}

/// Lines that were moved are drawn in front of the car beside them
/// (`vertex` of `fe3d.wgsl`).
const IN_FRONT: MeshTag = MeshTag(1);

pub(crate) type GlyphParts<'w, 's> = Query<'w, 's, (&'static mut Mesh3d, &'static mut MeshTag, &'static mut Visibility, &'static mut Transform)>;

impl Letters {
    pub(crate) fn despawn(self, world: &mut World) {
        for glyph in self.panels.into_iter().flat_map(|panel| panel.glyphs) {
            world.despawn(glyph.entity);
        }
    }

    pub(crate) fn light(
        &self, elapsed: f32, around: &Surroundings, materials: &mut Assets<fe3d::Fe3dMaterial>,
    ) {
        let mut pulse = fe3d::Pulse::default();
        pulse.advance(elapsed, self.lights.g_rate);
        let mut constants = self.lights.constants(Some(&self.lock), around.sun(), pulse.value(self.lights.g_swing))
            .on_letters_in_the_race();
        constants.letters.z = CENTIMETRES;
        let scenery = around.scenery.as_ref().map(|scenery| &scenery.0);
        constants.letters.x = f32::from(u8::from(scenery.is_some()));
        for handle in &self.materials {
            if let Some(mut material) = materials.get_mut(handle)
                && material.constants != constants
            {
                material.constants = constants;
                if let Some(scenery) = scenery {
                    material.reflection = scenery.clone();
                }
            }
        }
    }

    /// The driver's lines of `panel` with the texts of `text_for`, where the
    /// original puts them.
    pub(crate) fn names<'a>(&self, panel: usize, frame: f32, text_for: impl Fn(Field) -> &'a str) -> Option<Names> {
        let LivePanel { glyphs, anchor, .. } = &self.panels[panel];
        Names::read(glyphs.iter().map(|part| &part.glyph), |font| &self.fonts[font], *anchor, frame, text_for)
    }

    /// Moves the lines and the grid number of `panel`, or puts them back.
    pub(crate) fn move_names(&mut self, panel: usize, by: Option<[Mat4; 2]>) {
        self.panels[panel].names = by;
    }

    /// Shows `panel` at `frame` with the texts of `text_for`; an empty text
    /// hides its glyph.
    pub(crate) fn draw<'a>(
        &mut self,
        panel: usize,
        frame: f32,
        text_for: impl Fn(Field) -> &'a str,
        glyphs: &mut GlyphParts,
        meshes: &mut Assets<Mesh>,
    ) {
        let LivePanel { glyphs: parts, anchor, names } = &mut self.panels[panel];
        for part in parts {
            let Ok((mut mesh, mut tag, mut visibility, mut transform)) = glyphs.get_mut(part.entity) else {
                continue;
            };
            let text = text_for(part.glyph.field);
            visibility.set_if_neq(if text.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
            if text.is_empty() {
                continue;
            }
            if part.text != text {
                let glyph = &part.glyph;
                let text_mesh = osd_scene::text_mesh_by_letter(&self.fonts[&glyph.layout.font], text, &glyph.layout, &glyph.bounds);
                mesh.0 = meshes.add(fe3d::mesh(&text_mesh, &glyph.bounds, part.family));
                part.text.clear();
                part.text.push_str(text);
            }
            let mut place = part.glyph.transform(*anchor, frame);
            let mut depth = MeshTag(0);
            if let Some([lines, number]) = names {
                if part.glyph.field == Field::Grid {
                    place = *number * place;
                } else {
                    place = *lines * place;
                    depth = IN_FRONT;
                }
            }
            tag.set_if_neq(depth);
            transform.set_if_neq(Transform::from_matrix(place));
        }
    }
}
