//! Authored world-space glyph and occupied-slot placement inputs for the
//! paired race intro and results scenes.

use super::{Beat, DriftScene};
use crate::{fe3d, osd_scene, pause_menu::Labels, results_art};
use bevy::{asset::RenderAssetUsages, prelude::*};
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};
use grid_tools::track::Track;
use std::{collections::{HashMap, HashSet}, error::Error, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Car,
    Team,
    Grid,
    Winner,
    Loser,
}

impl Field {
    fn from_node(name: &str) -> Option<Self> {
        match name {
            "text=name" => Some(Self::Name),
            "text=car" => Some(Self::Car),
            "text=team" => Some(Self::Team),
            "text=grid" => Some(Self::Grid),
            "text=win_lose" => Some(Self::Winner),
            "text=win_lose_1" => Some(Self::Loser),
            _ => None,
        }
    }
}

struct Glyph {
    field: Field,
    layout: osd::TextLayout,
    bounds: [f32; 6],
    material: usize,
    local: [f32; 16],
    parent: Mat4,
    reveal: Vec<osd::Channel>,
}

impl Glyph {
    /// `anchor` uses world metres; the panel hierarchy and text mesh are in
    /// the FE's centimetres.
    fn transform(&self, anchor: Mat4, reveal_frame: f32) -> Mat4 {
        let local = if self.reveal.is_empty() {
            self.local
        } else {
            let channels: Vec<_> = self.reveal.iter().collect();
            results_art::animated(&self.local, &channels, reveal_frame)
        };
        anchor * Mat4::from_scale(Vec3::splat(0.01)) * self.parent * Mat4::from_cols_array(&local)
    }
}

struct Panel {
    glyphs: Vec<Glyph>,
    winner_reveal: osd::Event,
    default_frame: f32,
}

/// In the paired shot the player uses the left variant of magnet 1, the
/// rival the right variant of magnet 2. Resolve those instances through the
/// shared glyph expander so the owner's template transform is included.
fn load(
    tree: &pssg::Tree<'_>,
    scene: &osd::Scene<'_>,
) -> Result<[Panel; 2], Box<dyn std::error::Error>> {
    let panel = |magnet, instance, template| -> Result<_, Box<dyn std::error::Error>> {
        let magnet_index = scene.node(magnet).ok_or("drift panel magnet missing")?;
        let root = scene.node_in(magnet_index, instance).ok_or("drift panel instance missing")?;
        let template_index = scene.node(template).ok_or("drift panel template missing")?;
        let animations = scene.root_animations(tree, template_index)?;
        let (animation, event) = animations.iter().find_map(|animation| {
            animation.event("show_winner_loser").map(|event| (animation, event))
        }).ok_or("drift panel winner animation missing")?;
        let glyphs: Vec<_> = osd_glyph::expand_with(
            &[scene], 0, root, &crate::results_art::IDENTITY, &|_, node| scene.nodes[node].local,
        ).into_iter().filter_map(|placed| {
            let node = &scene.nodes[placed.node];
            let field = Field::from_node(node.name())?;
            Some(Glyph {
                field,
                layout: node.text.clone()?,
                bounds: node.bounds,
                material: node.render.as_ref()?.material,
                local: node.local,
                parent: Mat4::from_cols_array(&placed.world) * Mat4::from_cols_array(&node.local).inverse(),
                reveal: animation.channels.iter().filter(|channel| {
                    crate::results_art::targets(channel, node)
                }).cloned().collect(),
            })
        }).collect();
        if glyphs.len() != 6 {
            return Err("drift panel needs six authored text glyphs".into());
        }
        Ok(Panel {
            glyphs,
            winner_reveal: event.clone(),
            default_frame: animation.default_frame,
        })
    };
    Ok([
        panel("magnet=pre_race_info_1", "object/prerace_info_left=left", "prerace_info_left_root")?,
        panel("magnet=pre_race_info_2", "object/prerace_info_right=right", "prerace_info_right_root")?,
    ])
}

pub(crate) struct Design {
    panels: [Panel; 2],
    materials: HashMap<usize, PanelMaterial>,
    pub(crate) height: f32,
    sideways: f32,
}

struct PanelMaterial {
    values: fe3d::Values,
    dirt: Option<String>,
    pattern: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Driver {
    pub(crate) name: String,
    pub(crate) team: String,
    pub(crate) vehicle: String,
}

type SlotCorners = [[[f32; 3]; 3]; 2];
type Placement<'a> = (&'a Track, SlotCorners, [Mat4; 2]);

impl Design {
    pub(super) fn winner_reveal_seconds(&self) -> f32 {
        self.panels.iter().map(|panel| panel.winner_reveal.seconds(panel.default_frame)).fold(0., f32::max)
    }

    pub(crate) fn load(
        tree: &pssg::Tree<'_>,
        scene: &osd::Scene<'_>,
        height: f32,
        sideways: f32,
    ) -> Result<Self, Box<dyn Error>> {
        let panels = load(tree, scene)?;
        let mut materials = HashMap::new();
        for id in panels.iter().flat_map(|panel| panel.glyphs.iter().map(|glyph| glyph.material)) {
            let material = scene.materials.get(id).ok_or("paired scene material missing")?;
            let values = fe3d::values(material).ok_or("unsupported paired scene material")?;
            materials.insert(id, PanelMaterial {
                values,
                dirt: material.texture("TDirt1").map(str::to_owned),
                pattern: material.texture("TPattern").map(str::to_owned),
            });
        }
        Ok(Self { panels, materials, height, sideways })
    }

    pub(super) fn install_results(
        self, app: &mut App, root: &Path, zone: &str, placement: Placement<'_>, drivers: [Driver; 2],
    ) -> Result<(), Box<dyn Error>> {
        let live = self.spawn(app, root, zone, placement, drivers)?;
        log_line!("paired_results_panels event=ready zone={zone} drivers={:?}",
            live.panels.each_ref().map(|panel| [&panel.driver.name, &panel.driver.team]));
        app.insert_resource(live).add_systems(Update, draw_results.after(super::advance));
        Ok(())
    }

    pub(crate) fn install_intro(
        self, app: &mut App, root: &Path, zone: &str, placement: Placement<'_>, drivers: [Driver; 2],
    ) -> Result<(), Box<dyn Error>> {
        let live = self.spawn(app, root, zone, placement, drivers)?;
        log_line!("paired_intro_panels event=ready zone={zone} drivers={:?}",
            live.panels.each_ref().map(|panel| &panel.driver));
        app.insert_resource(IntroLive(live)).add_systems(Update, draw_intro);
        Ok(())
    }

    fn spawn(
        self, app: &mut App, root: &Path, zone: &str, placement: Placement<'_>, drivers: [Driver; 2],
    ) -> Result<Live, Box<dyn Error>> {
        let (track, corners, bodies) = placement;
        let anchors = place(track, corners, bodies, self.height, self.sideways)?;
        let params = game_fs::read(root.join(results_art::PARAMS))?;
        let lights = fe3d::Lights::read(std::str::from_utf8(&params)?, "ingame", Some(zone))
            .ok_or("paired scene lighting missing")?;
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
            let file = ["PSSG", "pssg"].into_iter().map(|ext| format!("frontend/fonts/{name}.{ext}"))
                .find(|file| game_fs::is_file(root.join(file))).ok_or("paired scene font missing")?;
            let bytes = read(&file)?;
            let font = osd_scene::font(osd::read_font(&pssg::read_tree(&bytes)?)?);
            fonts.insert(name.clone(), font);
        }
        fe3d::plugin(app);
        let world = app.world_mut();
        let reflection = world.resource_mut::<Assets<Image>>().add(reflection);
        let images = images.into_iter().map(|(name, image)| (name, world.resource_mut::<Assets<Image>>().add(image)))
            .collect::<HashMap<_, _>>();
        let image = |name: Option<String>| name.and_then(|name| images.get(&name).cloned()).unwrap_or_default();
        let constants = lights.constants(None, None, 0.);
        let materials = self.materials.into_iter().map(|(id, PanelMaterial { values, dirt, pattern })| {
            let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(fe3d::Fe3dMaterial {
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
        let mut anchors = anchors.into_iter();
        let mut drivers = drivers.into_iter();
        let panels = self.panels.map(|panel| {
            let anchor = anchors.next().unwrap();
            let driver = drivers.next().unwrap();
            let glyphs = panel.glyphs.into_iter().map(|glyph| {
                let (material, family) = &materials[&glyph.material];
                let entity = world.spawn((
                    Transform::from_matrix(glyph.transform(anchor, panel.default_frame)),
                    Visibility::Hidden,
                    Mesh3d::default(),
                    MeshMaterial3d(material.clone()),
                    bevy::camera::visibility::NoFrustumCulling,
                )).id();
                DrawGlyph { glyph, entity, family: *family, text: String::new() }
            }).collect();
            LivePanel { glyphs, anchor, driver, winner_reveal: panel.winner_reveal, default_frame: panel.default_frame }
        });
        Ok(Live {
            panels, fonts, lights, materials: materials.into_values().map(|(material, _)| material).collect(),
        })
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
    driver: Driver,
    winner_reveal: osd::Event,
    default_frame: f32,
}

#[derive(Resource)]
struct Live {
    panels: [LivePanel; 2],
    fonts: HashMap<String, osd_scene::Font>,
    lights: fe3d::Lights,
    materials: Vec<Handle<fe3d::Fe3dMaterial>>,
}

#[derive(Resource)]
struct IntroLive(Live);

type GlyphParts<'w, 's> = Query<'w, 's, (&'static mut Mesh3d, &'static mut Visibility, &'static mut Transform)>;

impl Live {
    fn light(&self, shot: crate::camera::Shot, elapsed: f32, materials: &mut Assets<fe3d::Fe3dMaterial>) {
        let camera = Mat4::from_rotation_translation(shot.rotation, shot.eye);
        let mut pulse = fe3d::Pulse::default();
        pulse.advance(elapsed, self.lights.g_rate);
        let constants = self.lights.constants(Some(&camera), None, pulse.value(self.lights.g_swing));
        for handle in &self.materials {
            if let Some(mut material) = materials.get_mut(handle)
                && material.constants != constants
            {
                material.constants = constants;
            }
        }
    }
}

fn draw_intro(
    mut live: ResMut<IntroLive>,
    presentation: Res<crate::race_start::Presentation>,
    mut was_visible: Local<bool>,
    mut glyphs: GlyphParts,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    let live = &mut live.0;
    let active = presentation.intro_panel_frame();
    let visible = active.is_some();
    if *was_visible != visible {
        log_line!("paired_intro_panels event={}", if visible { "visible" } else { "hidden" });
        *was_visible = visible;
    }
    if let Some((shot, elapsed)) = active {
        live.light(shot, elapsed, &mut materials);
    }
    for panel in &mut live.panels {
        let frame = panel.default_frame;
        panel.draw(frame, |driver, field| {
            if active.is_none() {
                return "";
            }
            // 0x58D440: the largest glyph is the driver in the intro.
            match field {
                Field::Name => driver.name.as_str(),
                Field::Car => driver.vehicle.as_str(),
                Field::Team => driver.team.as_str(),
                _ => "",
            }
        }, &mut glyphs, &mut meshes, &live.fonts);
    }
}

fn draw_results(
    mut live: ResMut<Live>,
    scene: Res<DriftScene>,
    post: Res<super::PostRace>,
    labels: Res<Labels>,
    mut glyphs: GlyphParts,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    let shot = scene.shot(&post);
    if let Some(shot) = shot {
        live.light(shot, scene.clock.elapsed, &mut materials);
    }
    let Live { panels, fonts, .. } = &mut *live;
    let score = scene.score.as_ref().filter(|_| shot.is_some());
    let beat = scene.clock.beat();
    for (side, panel) in panels.iter_mut().enumerate() {
        let (count, winner, result_at) = score.map_or((String::new(), false, None), |score| {
            let shown = score.counters[side].shown();
            let count = if let Some(standing) = &score.standing {
                match beat {
                    Beat::Opening => String::new(),
                    _ => standing[side].clone(),
                }
            } else if scene.kind == super::Kind::Touge {
                format!("{:02}:{:02}.{:02}", shown / 6000, shown / 100 % 60, shown % 100)
            } else if beat == Beat::Opening {
                String::new()
            } else {
                crate::drift_event::grouped(shown)
            };
            (count, score.player_wins == (side == 0), score.result_at)
        });
        let result_id = if winner { "drift_results_winner" }
            else if side == 0 && post.retired_from_race || score.is_some_and(|score| score.out[side]) { "net_lobby_status_retired" }
            else { "drift_results_loser" };
        let frame = result_at.map_or(panel.default_frame, |at| {
            panel.winner_reveal.at(panel.default_frame, scene.clock.elapsed - at).0
        });
        panel.draw(frame, |driver, field| {
            if score.is_none() {
                return "";
            }
            match field {
                Field::Team => driver.name.as_str(),
                Field::Car => driver.team.as_str(),
                Field::Name if result_at.is_none() => &count,
                Field::Winner | Field::Loser if result_at.is_some() && (field == Field::Winner) == winner => labels.get(result_id),
                _ => "",
            }
        }, &mut glyphs, &mut meshes, fonts);
    }
}

impl LivePanel {
    fn draw<'a>(
        &'a mut self,
        frame: f32,
        text_for: impl Fn(&'a Driver, Field) -> &'a str,
        glyphs: &mut GlyphParts,
        meshes: &mut Assets<Mesh>,
        fonts: &HashMap<String, osd_scene::Font>,
    ) {
        for part in &mut self.glyphs {
            let Ok((mut mesh, mut visibility, mut transform)) = glyphs.get_mut(part.entity) else {
                continue;
            };
            let text = text_for(&self.driver, part.glyph.field);
            visibility.set_if_neq(if text.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
            if text.is_empty() {
                continue;
            }
            if part.text != text {
                let glyph = &part.glyph;
                let text_mesh = osd_scene::text_mesh(&fonts[&glyph.layout.font], text, &glyph.layout, &glyph.bounds);
                mesh.0 = meshes.add(fe3d::mesh(&text_mesh, &glyph.bounds, part.family));
                part.text.clear();
                part.text.push_str(text);
            }
            transform.set_if_neq(Transform::from_matrix(part.glyph.transform(self.anchor, frame)));
        }
    }
}

/// `0x5991C0`: both glyphs share the first occupied slot's ray height.
/// The panel keeps its staged body's axes and replaces only translation.
fn place(
    track: &Track,
    corners: SlotCorners,
    bodies: [Mat4; 2],
    height: f32,
    sideways: f32,
) -> Result<[Mat4; 2], Box<dyn std::error::Error>> {
    let [_, b, c] = corners[0].map(Vec3::from_array);
    let midpoint = b.midpoint(c);
    let reach = grid_world::reset_lines::LIMIT_REACH;
    let hit = track.query(
        [midpoint.x, -reach, midpoint.z, 0.],
        [midpoint.x, reach, midpoint.z, 0.],
        &mut grid_world::rectangle_cull::Cache::default(),
    )?.hit.ok_or("drift panel grid has no ground hit")?;
    let level = hit.contact.fraction * (2. * reach) - reach + height;
    Ok(std::array::from_fn(|side| {
        let mut pose = bodies[side];
        let [a, b, _] = corners[side].map(Vec3::from_array);
        let offset = (a - b) / 8. - pose.x_axis.truncate() * sideways;
        let direction = [1., -1.][side];
        let mut position = pose.w_axis.truncate() + offset * direction;
        position.y = level;
        pose.w_axis = position.extend(1.);
        pose
    }))
}
