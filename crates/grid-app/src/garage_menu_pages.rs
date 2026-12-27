//! Career pages drawn with the original's own glyphs in the garage: a page is
//! some sliding nodes with texts and pictures, and the career's screen says
//! what each named item shows (`ScreenSeasonInfo` with the glyph
//! `end_of_season`, `ScreenDriverOffersMain` with `driver_offers` [D
//! `system/states.bin`]).

use bevy::prelude::*;
use grid_formats::{osd, osd_glyph, pssg};
use std::{collections::HashMap, path::Path};

use super::{Menu, MenuResult};
use crate::{fe3d::{self, Fe3dMaterial}, osd_scene, results_art};

/// End Of Season and Start Of Season.
pub(crate) const SEASON: &str = "end_of_season";
/// Driver Offers.
pub(crate) const OFFERS: &str = "driver_offers";
/// Its boards.
pub(crate) const BOARDS: [&str; 3] = ["offer_1", "offer_2", "offer_3"];
/// The offered cars' pictures, named by livery (`..._350_00`), and their file [D].
pub(super) const OFFER_CARS: &str = "driver_offers_pill_";
pub(super) const PICTURES: &str = "frontend/b_garage.pssg";
const ALL: [&str; 2] = [SEASON, OFFERS];
/// GRID World's zone.
const ZONE: u8 = 2;

/// An open page: its glyph and the text of each item (`stat_1/header`). A
/// text without an entry is not drawn, nor is anything of a hidden item.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub glyph: &'static str,
    /// Tells two pages with one glyph apart: a change slides out and in.
    pub page: u8,
    pub texts: HashMap<String, String>,
    pub hidden: Vec<String>,
    /// The items to choose from, and the chosen one.
    pub choices: Option<(&'static [&'static str], usize)>,
    /// The livery an item's car picture shows.
    pub cars: HashMap<String, String>,
}

/// A node's item: what follows the `=` of its name.
fn item(name: &str) -> &str {
    name.rsplit_once('=').map_or(name, |(_, item)| item)
}

/// The key of a text: the items of the parts it belongs to, from the outside
/// in, and its own (`names` runs from the node up to the root).
fn key(names: &[&str]) -> String {
    let mut key = String::new();
    for part in names[1..].iter().rev().filter(|n| osd_glyph::instance_glyph(n).is_some()) {
        key += item(part);
        key.push('/');
    }
    key + item(names[0])
}

/// What lies over what: the parts lie closer together than the garage's
/// transparent things are sorted. `{5}` before a name raises a part [D].
/// So does what stands in front of the page's plane, as an icon.
fn layer(names: &[&str], text: bool, front: f32) -> f32 {
    match text {
        true => 3.,
        false if front > 0.05 => 2.5,
        false if names.iter().any(|n| n.starts_with('{')) => 2.,
        false => 1.,
    }
}

/// The car pictures in the bundle.
pub(super) fn pictures<'a>(bundle: &'a pssg::Tree<'_>) -> Vec<&'a [u8]> {
    (0..bundle.nodes.len())
        .filter(|&i| bundle.name(i) == b"TEXTURE")
        .filter_map(|i| bundle.string(i, b"id").ok())
        .filter(|id| id.starts_with(OFFER_CARS.as_bytes()))
        .collect()
}

struct Piece {
    page: usize,
    /// The sliding node it hangs below.
    mover: Option<usize>,
    layer: f32,
    /// The items this piece belongs to, from the inside out.
    items: Vec<String>,
    key: String,
    shape: Mat4,
    /// The row of texts it stands in.
    line: Option<usize>,
    mesh: osd::Mesh,
    text: Option<osd::TextLayout>,
    bounds: [f32; 6],
    material: usize,
}

/// Texts in a `stacker_left`: each keeps its gap to the end of the one before
/// it, and under an `anchor_x` the whole line keeps its middle.
#[derive(Clone, Debug, Default)]
struct TextLine {
    page: usize,
    centred: bool,
    /// The texts' keys, places, fonts and boxes, from the left.
    parts: Vec<LinePart>,
}

#[derive(Clone, Debug)]
struct LinePart {
    key: String,
    x: f32,
    layout: osd::TextLayout,
    bounds: [f32; 6],
}

/// A node that the page's animation moves.
#[derive(Clone)]
struct Mover {
    saved: [f32; 16],
    channels: Vec<osd::Channel>,
}

#[derive(Clone)]
struct Motion {
    glyph: &'static str,
    movers: Vec<Mover>,
    enter: osd::Event,
    exit: osd::Event,
    default_frame: f32,
    mount: Mat4,
}

impl Motion {
    /// The frame `t` seconds in; `None` once the page has left.
    fn frame(&self, leaving: bool, t: f32) -> Option<f32> {
        if !leaving {
            return Some(self.enter.at(self.default_frame, t).0);
        }
        let held = self.enter.at(self.default_frame, self.enter.seconds(self.default_frame)).0;
        (t < self.exit.seconds(held)).then(|| self.exit.at(held, t).0)
    }
}

/// The pages as they are in the files.
pub(super) struct Art {
    motions: Vec<Motion>,
    pieces: Vec<Piece>,
    lines: Vec<TextLine>,
    pub(super) materials: Vec<osd::Material>,
    /// The values at rest, of the chosen item and of the others.
    values: Vec<[fe3d::Values; 3]>,
    lights: fe3d::Lights,
}

pub(super) fn read(
    path: &Path,
    scenes: [(&osd::Scene<'_>, &pssg::Tree<'_>); 2],
    room: (usize, &str),
    (common, params): (&str, &str),
    fonts: &mut HashMap<String, osd_scene::Font>,
) -> MenuResult<Art> {
    let both = scenes.map(|s| s.0);
    let mut art = Art {
        motions: Vec::new(),
        pieces: Vec::new(),
        lines: Vec::new(),
        materials: Vec::new(),
        values: Vec::new(),
        lights: fe3d::Lights::read(params, room.1, Some(&format!("zone_{ZONE:02}"))).ok_or("no garage lighting group")?,
    };
    let mut known = HashMap::new();
    for glyph in ALL {
        let (home, root) = both.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&format!("{glyph}_root"))?)))
            .ok_or_else(|| format!("no {glyph} glyph"))?;
        let scene = both[home];
        let (animation, moving) = scene.root_animations(scenes[home].1, root)?.into_iter()
            .filter(|a| a.event("enter").is_some() && a.event("exit").is_some())
            .find_map(|a| {
                let moving: Vec<(usize, Mover)> = (0..scene.nodes.len())
                    .filter(|&i| scene.nodes[i].parent == Some(root))
                    .map(|i| (i, Mover {
                        saved: scene.nodes[i].local,
                        channels: a.channels.iter().filter(|c| results_art::targets(c, &scene.nodes[i])).cloned().collect(),
                    }))
                    .filter(|(_, mover)| !mover.channels.is_empty())
                    .collect();
                (!moving.is_empty()).then_some((a, moving))
            })
            .ok_or_else(|| format!("{glyph} does not slide in"))?;
        let page = art.motions.len();
        art.motions.push(Motion {
            glyph,
            movers: moving.iter().map(|m| m.1.clone()).collect(),
            enter: animation.event("enter").expect("filtered").clone(),
            exit: animation.event("exit").expect("filtered").clone(),
            default_frame: animation.default_frame,
            mount: super::mount(both[0], room.0, ZONE, glyph, common)?,
        });
        let rests = rests(scenes, home, root)?;
        let placed = osd_glyph::expand_with(&both, home, root, &Mat4::IDENTITY.to_cols_array(), &|s, i| {
            if s == home && moving.iter().any(|m| m.0 == i) {
                return Mat4::IDENTITY.to_cols_array();
            }
            rests.get(&(s, i)).copied().unwrap_or(both[s].nodes[i].local)
        });
        let node = |i: usize| &both[placed[i].scene].nodes[placed[i].node];
        let up = |i: usize| std::iter::successors(Some(i), |&i| placed[i].parent);
        let mut stacks: HashMap<usize, usize> = HashMap::new();
        for (index, p) in placed.iter().enumerate() {
            let node_here = node(index);
            let Some(render) = &node_here.render else { continue };
            let names: Vec<&str> = up(index).map(|i| node(i).name()).collect();
            let source = &both[p.scene].materials[render.material];
            if fe3d::family(&source.effect).is_none() {
                return Err(format!("unknown {glyph} material {}", source.effect).into());
            }
            let key = key(&names);
            let mut line = None;
            if let Some(layout) = &node_here.text {
                super::load_font(path, fonts, &layout.font)?;
                if let Some(stack) = p.parent.filter(|&i| node(i).name().starts_with("stacker_left=")) {
                    let at = *stacks.entry(stack).or_insert_with(|| {
                        let centred = placed[stack].parent.is_some_and(|i| node(i).name().starts_with("anchor_x="));
                        art.lines.push(TextLine { page, centred, parts: Vec::new() });
                        art.lines.len() - 1
                    });
                    art.lines[at].parts.push(LinePart {
                        key: key.clone(),
                        x: node_here.local[12],
                        layout: layout.clone(),
                        bounds: node_here.bounds,
                    });
                    line = Some(at);
                }
            }
            let material = *known.entry((p.scene, render.material)).or_insert_with(|| {
                art.materials.push(source.clone());
                let base = fe3d::values(source).unwrap_or_default();
                let [chosen, other] = results_art::event_values(both[p.scene], &source.id, base).map(|v| v.unwrap_or(base));
                art.values.push([base, chosen, other]);
                art.materials.len() - 1
            });
            art.pieces.push(Piece {
                page,
                mover: up(index).find_map(|i| {
                    moving.iter().position(|m| (home, m.0) == (placed[i].scene, placed[i].node))
                }),
                layer: layer(&names, node_here.text.is_some(), p.world[14] + node_here.bounds[5]),
                items: names.iter().map(|n| item(n).to_owned()).collect(),
                key,
                shape: Mat4::from_cols_array(&p.world),
                line,
                mesh: render.mesh.clone(),
                text: node_here.text.clone(),
                bounds: node_here.bounds,
                material,
            });
        }
    }
    for line in &mut art.lines {
        line.parts.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    Ok(art)
}

/// The places of the parts' nodes: a glyph used in a page rests on its
/// animations' default frame, not on the place saved in the node [D].
fn rests(
    scenes: [(&osd::Scene<'_>, &pssg::Tree<'_>); 2],
    home: usize,
    root: usize,
) -> MenuResult<HashMap<(usize, usize), [f32; 16]>> {
    let mut known = HashMap::new();
    let mut places = HashMap::new();
    for part in osd_glyph::expand(&scenes.map(|s| s.0), home, root) {
        let (scene, tree) = scenes[part.scene];
        let mut top = part.node;
        while let Some(parent) = scene.nodes[top].parent {
            top = parent;
        }
        if (part.scene, top) == (home, root) {
            continue;
        }
        let animations = match known.entry((part.scene, top)) {
            std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
            std::collections::hash_map::Entry::Vacant(free) => free.insert(scene.root_animations(tree, top)?),
        };
        let node = &scene.nodes[part.node];
        let mut local = node.local;
        for animation in &*animations {
            let channels: Vec<_> = animation.channels.iter().filter(|c| results_art::targets(c, node)).collect();
            if !channels.is_empty() {
                local = results_art::animated(&local, &channels, animation.default_frame);
            }
        }
        places.insert((part.scene, part.node), local);
    }
    Ok(places)
}

/// How far each text of a line moves, from the widths the texts really have
/// (`span`: from and to, in the text's own box).
fn line_shifts(line: &TextLine, span: impl Fn(&LinePart) -> Option<[f32; 2]>) -> Vec<f32> {
    let mut shifts = vec![0.; line.parts.len()];
    let mut end: Option<(f32, f32)> = None;
    let mut ends: Option<(f32, f32)> = None;
    for (i, part) in line.parts.iter().enumerate() {
        let Some([from, to]) = span(part) else { continue };
        // The box before it ended there in the file, its text ends here now.
        let start = match end {
            Some((drawn, boxed)) => drawn + (part.x + part.bounds[0] - boxed),
            None => part.x + part.bounds[0],
        };
        shifts[i] = start - (part.x + from);
        end = Some((start + to - from, part.x + part.bounds[3]));
        ends = Some((ends.map_or(start, |e| e.0), start + to - from));
    }
    if line.centred
        && let (Some((from, to)), Some(first), Some(last)) = (ends, line.parts.first(), line.parts.last())
    {
        let middle = (first.x + first.bounds[0] + last.x + last.bounds[3]) / 2.;
        for shift in &mut shifts {
            *shift += middle - (from + to) / 2.;
        }
    }
    shifts
}

#[derive(Component)]
struct Drawn {
    page: usize,
    mover: Option<usize>,
    look: usize,
    items: Vec<String>,
    key: String,
    shape: Mat4,
    line: Option<usize>,
    text: Option<osd::TextLayout>,
    last: String,
    bounds: [f32; 6],
    family: u32,
}

#[cfg(test)]
impl Art {
    /// How many plates and car pictures each board of Driver Offers has.
    pub(super) fn boards(&self) -> [(usize, usize); 3] {
        BOARDS.map(|board| {
            let mine = || self.pieces.iter().filter(move |p| p.items.iter().any(|item| item == board));
            let car = |p: &&Piece| self.materials[p.material].texture("TDiffuseMap") == Some("basic_image.tga");
            let class = |p: &&Piece| p.items.iter().any(|item| item == "class");
            (mine().filter(|p| p.items[0] == "pill").count(), mine().filter(car).filter(|p| !class(p)).count())
        })
    }
}

/// How a kind of piece is drawn: at rest, chosen and not chosen.
struct Look {
    states: [Handle<Fe3dMaterial>; 3],
    /// It shows a car's picture.
    car: bool,
}

/// The page shown in the garage.
#[derive(Resource)]
pub(crate) struct Pages {
    wanted: Option<View>,
    drawn: Option<View>,
    since: f32,
    leaving: bool,
    motions: Vec<Motion>,
    lines: Vec<TextLine>,
    shifts: Vec<Vec<f32>>,
    looks: Vec<Look>,
    /// The cars' pictures by livery, and the materials made with them.
    cars: HashMap<String, Handle<Image>>,
    made: HashMap<(usize, usize, String), Handle<Fe3dMaterial>>,
    /// Where the choices stand in the window (0 to 1), and the pressed one.
    areas: Vec<Option<Rect>>,
    pressed: Option<usize>,
}

impl Pages {
    pub(crate) fn show(&mut self, view: Option<View>) {
        if self.wanted != view {
            self.wanted = view;
        }
    }

    /// The choice pressed since the last call.
    pub(crate) fn pointed(&mut self) -> Option<usize> {
        self.pressed.take()
    }
}

pub(super) fn install(app: &mut App, art: Art, textures: &HashMap<String, Handle<Image>>, reflection: &Handle<Image>) {
    let world = app.world_mut();
    let mut constants = art.lights.constants(None, None, 0.);
    constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
    let mut known: HashMap<(usize, bool, u32), usize> = HashMap::new();
    let mut looks: Vec<Look> = Vec::new();
    for piece in art.pieces {
        let source = &art.materials[piece.material];
        let texture = |slot| source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let solid = piece.text.is_some();
        let family = fe3d::family(&source.effect).expect("known front-end family");
        let look = *known.entry((piece.material, solid, piece.layer.to_bits())).or_insert_with(|| {
            let mut assets = world.resource_mut::<Assets<Fe3dMaterial>>();
            looks.push(Look {
                car: source.texture("TDiffuseMap") == Some("basic_image.tga"),
                states: art.values[piece.material].map(|values| assets.add(Fe3dMaterial {
                    cull_back_faces: fe3d::one_sided(source),
                    two_sided: false,
                    solid,
                    sort_bias: piece.layer,
                    reflection: reflection.clone(),
                    dirt: texture("TDirt1"),
                    pattern: texture("TPattern"),
                    diffuse: texture("TDiffuseMap"),
                    values,
                    constants,
                })),
            });
            looks.len() - 1
        });
        let mesh = world.resource_mut::<Assets<Mesh>>().add(fe3d::mesh(&piece.mesh, &piece.bounds, family));
        world.spawn((
            Drawn {
                page: piece.page,
                mover: piece.mover,
                look,
                items: piece.items,
                key: piece.key,
                shape: piece.shape,
                line: piece.line,
                text: piece.text,
                last: String::new(),
                bounds: piece.bounds,
                family,
            },
            crate::text_layers::TextLayer::Menu,
            Mesh3d(mesh),
            MeshMaterial3d(looks[look].states[0].clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    app.insert_resource(Pages {
        wanted: None,
        drawn: None,
        since: 0.,
        leaving: false,
        shifts: vec![Vec::new(); art.lines.len()],
        motions: art.motions,
        lines: art.lines,
        looks,
        cars: textures.iter()
            .filter_map(|(name, image)| Some((name.strip_prefix(OFFER_CARS)?.to_owned(), image.clone())))
            .collect(),
        made: HashMap::new(),
        areas: Vec::new(),
        pressed: None,
    })
    .add_systems(PreUpdate, point.after(bevy::input::InputSystems))
    .add_systems(
        PostUpdate,
        draw.after(crate::text_layers::TextLayers)
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems),
    );
}

fn draw(
    time: Res<Time>,
    covered: Res<crate::text_layers::Covered>,
    menu: Res<Menu>,
    mut pages: ResMut<Pages>,
    viewer: Option<super::rankings::Viewer<'_, '_>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Fe3dMaterial>>),
    mut pieces: Query<(&mut Drawn, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<Fe3dMaterial>)>,
) {
    let p = &mut *pages;
    let now = time.elapsed_secs();
    let covers = covered.hides(crate::text_layers::TextLayer::Menu);
    let motion = |motions: &[Motion], view: &View| motions.iter().position(|m| m.glyph == view.glyph);
    let mut changed = false;
    if covers {
        p.drawn = None;
    } else if let Some(drawn) = &p.drawn {
        let stays = p.wanted.as_ref().is_some_and(|w| (w.glyph, w.page) == (drawn.glyph, drawn.page));
        if !stays && !p.leaving {
            p.leaving = true;
            p.since = now;
        } else if stays && !p.leaving && p.wanted.as_ref() != Some(drawn) {
            p.drawn.clone_from(&p.wanted);
            changed = true;
        }
    }
    let gone = p.drawn.as_ref().and_then(|v| motion(&p.motions, v)).is_none_or(|m| p.motions[m].frame(p.leaving, now - p.since).is_none());
    if gone {
        p.leaving = false;
        p.since = now;
        p.drawn = if covers { None } else { p.wanted.clone() };
        changed = true;
    }
    let shown = p.drawn.as_ref().and_then(|view| {
        let at = motion(&p.motions, view)?;
        Some((view, at, p.motions[at].frame(p.leaving, now - p.since)?))
    });
    p.areas.clear();
    let Some((view, page, frame)) = shown else {
        for (_, _, mut shown, _, _) in &mut pieces {
            shown.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    if changed {
        for (line, shifts) in p.lines.iter().zip(&mut p.shifts).filter(|(line, _)| line.page == page) {
            *shifts = line_shifts(line, |part| {
                let text = view.texts.get(&part.key).filter(|t| !t.is_empty())?;
                Some(osd_scene::text_span(&menu.fonts[&part.layout.font], text, &part.layout, &part.bounds))
            });
        }
    }
    let motion = &p.motions[page];
    let places: Vec<Mat4> = motion.movers.iter()
        .map(|mover| {
            let channels: Vec<_> = mover.channels.iter().collect();
            motion.mount * Mat4::from_cols_array(&results_art::animated(&mover.saved, &channels, frame))
        })
        .collect();
    let (choices, chosen) = view.choices.unwrap_or_default();
    if !p.leaving {
        p.areas.resize(choices.len(), None);
    }
    for (mut piece, mut transform, mut visibility, mut mesh, mut material) in &mut pieces {
        let piece = &mut *piece;
        let text = view.texts.get(&piece.key).filter(|t| !t.is_empty());
        let visible = piece.page == page
            && !view.hidden.iter().any(|hidden| piece.items.contains(hidden))
            && (piece.text.is_none() || text.is_some());
        visibility.set_if_neq(if visible { Visibility::Visible } else { Visibility::Hidden });
        if !visible {
            continue;
        }
        if let (Some(text), Some(layout)) = (text, &piece.text)
            && piece.last != *text
        {
            let letters = osd_scene::text_mesh(&menu.fonts[&layout.font], text, layout, &piece.bounds);
            mesh.0 = meshes.add(fe3d::mesh(&letters, &piece.bounds, piece.family));
            piece.last.clone_from(text);
        }
        let shift = piece.line.and_then(|line| {
            let at = p.lines[line].parts.iter().position(|part| part.key == piece.key)?;
            p.shifts[line].get(at).copied()
        });
        let shape = piece.shape * Mat4::from_translation(Vec3::X * shift.unwrap_or(0.));
        let world = piece.mover.map_or(motion.mount, |m| places[m]) * shape;
        transform.set_if_neq(Transform::from_matrix(world));
        let choice = choices.iter().position(|choice| piece.items.iter().any(|item| item == choice));
        let state = choice.map_or(0, |choice| 1 + usize::from(choice != chosen));
        let look = &p.looks[piece.look];
        let livery = view.cars.iter().find(|(item, _)| look.car && piece.items.contains(item)).map(|(_, livery)| livery);
        let wanted = match livery.and_then(|livery| Some((livery, p.cars.get(livery)?))) {
            Some((livery, picture)) => p.made.entry((piece.look, state, livery.clone())).or_insert_with(|| {
                let plain = materials.get(&look.states[state]).expect("made with the page").clone();
                materials.add(Fe3dMaterial { diffuse: picture.clone(), ..plain })
            }).clone(),
            None => look.states[state].clone(),
        };
        if material.0 != wanted {
            material.0 = wanted;
        }
        if let (Some(area), Some(viewer), "pill") = (choice.and_then(|c| p.areas.get_mut(c)), &viewer, piece.items[0].as_str()) {
            *area = super::rankings::area(&piece.bounds, world, viewer);
        }
    }
}

/// A click or a finger on one of the choices.
fn point(
    mut pages: ResMut<Pages>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touches: Option<Res<Touches>>,
) {
    if pages.areas.is_empty() {
        pages.pressed = None;
        return;
    }
    let Some(window) = windows.iter().next() else { return };
    let finger = touches.and_then(|t| t.iter_just_pressed().next().map(|t| t.position()));
    let click = buttons.filter(|b| b.just_pressed(MouseButton::Left)).and_then(|_| window.cursor_position());
    if let Some(at) = finger.or(click).map(|p| p / window.size())
        && let Some(choice) = pages.areas.iter().position(|a| a.is_some_and(|a| a.contains(at)))
    {
        pages.pressed = Some(choice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_named_by_its_part_and_itself() {
        let names = ["text=header", "stacker_left=stats", "anchor_x=centering", "eos_pill", "component/eos_pill=stat_1", "null=anim", "end_of_season"];
        assert_eq!(key(&names), "stat_1/header");
        assert_eq!(key(&["text=title", "null=anim", "end_of_season"]), "title");
        let names = ["text=header", "component/pill_driver_offers=pill", "driver_offers_main", "object/driver_offers_main=offer_2", "driver_offers"];
        assert_eq!(key(&names), "offer_2/pill/header");
    }

    #[test]
    fn texts_lie_over_pictures_and_those_over_plates() {
        let plate = ["null=pill", "component/pill_driver_offers=pill"];
        let picture = ["unique=default", "{5}library/driver_offers_pill=image", "component/pill_driver_offers=pill"];
        assert!(layer(&plate, false, -0.7) < layer(&picture, false, 0.));
        assert!(layer(&picture, false, 0.) < layer(&["null=icon"], false, 0.15));
        assert!(layer(&["null=icon"], false, 0.15) < layer(&["text=header"], true, 0.));
    }

    #[test]
    fn a_line_closes_up_and_keeps_its_middle() {
        let layout = osd::TextLayout {
            font: String::new(), height: 1., depth: 0., h_align: 0, v_align: 0, wrapping: 0, line_spacing: 1., tracking: 0., case: 0,
        };
        let part = |key: &str, x, width| LinePart { key: key.into(), x, layout: layout.clone(), bounds: [0., 0., 0., width, 1., 0.] };
        let mut line = TextLine { page: 0, centred: false, parts: vec![part("a", 0., 40.), part("b", 42., 20.)] };
        // The first text is 10 wide, the second 6: a gap of 2 stays.
        let span = |p: &LinePart| Some([0., if p.key == "a" { 10. } else { 6. }]);
        assert_eq!(line_shifts(&line, span), [0., -30.]);
        line.centred = true;
        // 18 wide in all, around the boxes' middle at 31.
        assert_eq!(line_shifts(&line, span), [22., -8.]);
        // A text that is not there leaves no gap.
        assert_eq!(line_shifts(&line, |p| (p.key == "a").then_some([0., 10.])), [26., 26.]);
    }
}
