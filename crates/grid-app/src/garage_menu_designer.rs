//! The two designers in the garage, Sponsors (`ScreenSponsorDesignerRoot`,
//! glyph `sponsor_select`) and Team Branding (`ScreenLiveryDesignerRoot`,
//! glyph `livery_editor`) [D `system/states.bin`]: titles, a box or a small
//! menu, and a ring of pills around the parked car (docs/LIVERY_CAROUSEL.md).
//!
//! Every part of a glyph plays its own animations by the events' names, and
//! the career's screen says which parts are in and what they show. The pages
//! hang before the camera of the garage's zone 22 as the glyph's own camera
//! `carousel_cam_1` sees them, so the ring's middle is the car's place.

use bevy::prelude::*;
use grid_formats::{osd, osd_glyph, pssg};
use std::{collections::HashMap, path::Path};

use super::{Menu, MenuResult, pages, rankings};
use crate::{fe3d::{self, Fe3dMaterial}, osd_scene, results_art};

pub(crate) const SPONSORS: &str = "sponsor_select";
pub(crate) const BRANDING: &str = "livery_editor";
const ALL: [&str; 2] = [SPONSORS, BRANDING];
/// `g_zone_liveries`.
pub(crate) const ZONE: u8 = 22;
/// `seperation_angle` of the two root screens [D].
pub(crate) const SPONSOR_SEPARATION: f32 = 0.03;
pub(crate) const LIVERY_SEPARATION: f32 = crate::livery_carousel::SEPARATION;
/// The pictures a pill shows, in the garage's bundle [D].
pub(crate) const LOGO: &str = "sponsor_logo_";
pub(crate) const PATTERN: &str = "liv_pattern_";
pub(crate) const NEW: &str = "sponsor_new_sponsor_new";
/// The rings' items, cloned for every pill (0x50D080) [D].
const TEMPLATES: [&str; 2] = ["gadget/liv_pill_items=", "gadget/sponsor_pill="];
/// Pills drawn on each side of the front one.
const REACH: i32 = 12;
/// The front pill and its border stand before the others.
pub(super) const IN_FRONT: f32 = 4.;
/// What the screens never show: the arrows of the border (`glyph_arrows`,
/// `visible=false` [D]), and the list's stretching frame, which lies on the
/// fixed one while the list has its four rows.
const UNUSED: [&str; 7] = [
    "component/tab_arrow=arrow_left",
    "component/tab_arrow=arrow_right",
    "null=top_group",
    "null=bot_group",
    "scalee=middle",
    "null=scrollbar",
    "gadget/liv_button=5",
];
/// The stretching frame's own face: only it is not drawn, the list lies in it.
const LIST_FACE: &str = "scroller_v_manual=centre_face";
/// The part with the camera, the titles and the border: `carousel_in` puts it
/// on the ring's level, and there it stays.
const MAIN: &str = "main";
const LEVEL: &str = "carousel_in";
/// The parts that come and go, with the events that bring them [D]. What is
/// out is not drawn: the original's black bars lie over it.
const WAYS: [(&str, &str); 14] = [
    ("main/menu", "top_in"),
    ("main/menu", "title_in"),
    ("main/menu", "bottom_in"),
    ("main/boarder", "in"),
    ("pills", LEVEL),
    ("main/liv_titles", "header_in"),
    ("main/liv_titles", "sub_header_in"),
    ("main/liv_titles", "sub_header_2_in"),
    ("main/liv_titles/4_button", "menu_in"),
    ("main/liv_titles/4_c_button", "menu_in"),
    ("main/pill_b", "in"),
    ("colour_pills", LEVEL),
    ("pattern_pills", LEVEL),
    ("number_pills", LEVEL),
];

/// What a pill or a preview shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Content {
    Colour([u8; 3]),
    /// A texture of the garage's bundle.
    Picture(String),
    Number(String),
}

/// The ring of pills and the one in front.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ring {
    /// Its part of the glyph (`pattern_pills`).
    pub pills: &'static str,
    pub separation: f32,
    pub items: Vec<Content>,
    pub index: usize,
    /// The pill that is to be swapped.
    pub marked: Option<usize>,
}

/// What a designer shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub glyph: &'static str,
    /// Texts by the path of their part (`main/menu/current/cursor/bonus_title`).
    pub texts: HashMap<String, String>,
    pub hidden: Vec<String>,
    /// The parts that are in, by the event that brings them.
    pub shown: Vec<(&'static str, &'static str)>,
    pub chosen: Vec<String>,
    /// What a mouse or a finger may choose.
    pub choices: Vec<String>,
    pub contents: HashMap<String, Content>,
    pub ring: Option<Ring>,
    /// How often [`FLIPPED`] has turned over; its texts change behind it.
    pub flips: u32,
    /// The free view's turn about the car and its pitch.
    pub turn: [f32; 2],
}

/// The box of the slot's sponsor and its event (0x509550) [D].
const FLIPPED: &str = "main/menu/current/cursor";
const FLIP: &str = "replace_sponsor";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// One of [`View::choices`].
    Choice(usize),
    Pill(usize),
}

/// The pictures of the designers in the garage's bundle.
pub(super) fn pictures<'a>(bundle: &'a pssg::Tree<'_>) -> Vec<&'a [u8]> {
    (0..bundle.nodes.len())
        .filter(|&i| bundle.name(i) == b"TEXTURE")
        .filter_map(|i| bundle.string(i, b"id").ok())
        .filter(|id| [LOGO, PATTERN, NEW].iter().any(|name| id.starts_with(name.as_bytes())))
        .collect()
}

/// A placed node: where it hangs, and the animations that move it.
struct Node {
    parent: Option<usize>,
    saved: [f32; 16],
    movers: Vec<(usize, Vec<osd::Channel>)>,
}

/// An animation of one part.
struct Actor {
    glyph: usize,
    /// The part's items from the outside in, `main/menu/current`.
    path: String,
    animation: osd::Animation,
    play: Option<pages::Play>,
    /// The event it was last sent.
    sent: Option<String>,
}

impl Actor {
    fn frame(&self, now: f32) -> f32 {
        self.play.as_ref().map_or(self.animation.default_frame, |play| play.frame(now))
    }

    fn send(&mut self, event: &str, now: f32) {
        pages::follow(&mut self.play, &self.animation.events, event, self.animation.default_frame, now);
        self.sent = Some(event.to_owned());
    }

    fn busy(&self, now: f32) -> bool {
        self.play.as_ref().is_some_and(|play| !play.done(now))
    }

    /// The event of [`WAYS`] that brings its part, if it is such a one.
    fn way(&self) -> Option<&'static str> {
        WAYS.iter().find(|(part, event)| self.path == *part && self.animation.event(event).is_some()).map(|way| way.1)
    }

    /// Whether its part has not come yet or has left.
    fn gone(&self, now: f32) -> bool {
        let came = self.sent.as_deref().is_some_and(|sent| WAYS.iter().any(|way| way.1 == sent));
        self.way().is_some() && !came && !self.busy(now)
    }

    /// Whether it rests on `deactivate`: an animation of a choice.
    fn chooses(&self) -> bool {
        self.animation.event("deactivate")
            .is_some_and(|event| (event.at(0., f32::MAX).0 - self.animation.default_frame).abs() < 0.01)
    }
}

/// The event that takes a part out again.
fn way_out(event: &str) -> Option<String> {
    match event {
        "activate" => Some("deactivate".to_owned()),
        _ => Some(format!("{}out", event.strip_suffix("in")?)),
    }
}

/// Whether `path` is `part` or lies in it.
fn within(path: &str, part: &str) -> bool {
    path.strip_prefix(part).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A ring: its middle, the item that is cloned, and that item's animation.
struct Carousel {
    glyph: usize,
    pills: String,
    pivot: usize,
    actor: Option<usize>,
}

struct Piece {
    glyph: usize,
    node: usize,
    /// The part it belongs to, and itself in it.
    path: String,
    name: String,
    layer: f32,
    mesh: osd::Mesh,
    text: Option<osd::TextLayout>,
    bounds: [f32; 6],
    source: osd::Material,
    values: fe3d::Values,
    /// The animation that changes its material.
    actor: Option<usize>,
    ring: Option<usize>,
    body: bool,
    /// It has a picture of its own to show.
    picture: bool,
    double: Option<Double>,
    /// The animations that bring it and take it out.
    ways: Vec<usize>,
}

impl Piece {
    /// The front pill's border and the text on it stand before the pills.
    fn sort_bias(&self) -> f32 {
        self.layer + if self.path.ends_with("boarder") { IN_FRONT } else { 0. }
    }
}

/// The parts of the plate "pays double": the middle is as wide as its text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Double {
    Middle,
    End,
}

/// Things in a `stacker_left`: a text ends where its letters end, and what
/// comes after it closes up.
struct Line {
    parts: Vec<LinePart>,
}

struct LinePart {
    node: usize,
    x: f32,
    text: Option<(String, osd::TextLayout, [f32; 6])>,
}

pub(super) struct Art {
    nodes: Vec<Node>,
    actors: Vec<Actor>,
    carousels: Vec<Carousel>,
    pieces: Vec<Piece>,
    lines: Vec<Line>,
    /// Of each glyph.
    mounts: Vec<Mat4>,
    lights: fe3d::Lights,
}

impl Art {
    pub(super) fn materials(&self) -> impl Iterator<Item = &osd::Material> {
        self.pieces.iter().map(|piece| &piece.source)
    }
}

/// What lies over what.
fn layer(names: &[&str], text: bool, picture: bool) -> f32 {
    let any = |part: &str| names.iter().any(|name| name.starts_with(part));
    match names[0] {
        _ if text => 3.,
        _ if picture => 2.5,
        _ if any("component/pays_double=") => 2.2,
        _ if any("component/sponsor_arrow=") => 2.2,
        "{-1}null=swap_highlight" => 0.7,
        "null=boarder" => 1.5,
        "null=centre_face" | "null=centre_face_1" => 0.5,
        "null=frame" | "null=frame_1" => 0.8,
        _ => 1.,
    }
}

/// Seen from `eye` to `target`.
fn look(eye: Vec3, target: Vec3) -> Mat4 {
    Transform::from_translation(eye).looking_at(target, Vec3::Y).to_matrix()
}

/// Where a glyph hangs so that its camera is the garage's in zone 22: the
/// garage's list of screens has no magnet for that zone [D], and both cameras
/// are as far from what they look at.
fn mount(eye: Mat4, glyph: [Vec3; 2]) -> Mat4 {
    Mat4::from_scale(Vec3::splat(crate::garage_world::TRACK_SCALE)) * eye * look(glyph[0], glyph[1]).inverse()
}

/// The camera of the zone in the garage's file.
fn zone_camera(garage: &osd::Scene<'_>, room: usize) -> MenuResult<Mat4> {
    let place = |name: &str| {
        let id = format!("{name}=zone_{ZONE:02}");
        let node = garage.node_in(room, &id).ok_or_else(|| format!("no {id} in the garage"))?;
        Ok::<_, String>(Mat4::from_cols_array(&garage.world(node)).w_axis.truncate())
    };
    Ok(look(place("camera")?, place("target")?))
}

pub(super) fn read(
    path: &Path,
    scenes: [(&osd::Scene<'_>, &pssg::Tree<'_>); 2],
    room: (usize, &str),
    params: &str,
    fonts: &mut HashMap<String, osd_scene::Font>,
) -> MenuResult<Art> {
    let both = scenes.map(|s| s.0);
    let mut art = Art {
        nodes: Vec::new(),
        actors: Vec::new(),
        carousels: Vec::new(),
        pieces: Vec::new(),
        lines: Vec::new(),
        mounts: Vec::new(),
        lights: fe3d::Lights::read(params, room.1, Some(&format!("zone_{ZONE:02}"))).ok_or("no designer lighting group")?,
    };
    let eye = zone_camera(both[0], room.0)?;
    for (glyph, id) in ALL.iter().enumerate() {
        let (home, root) = both.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&format!("{id}_root"))?)))
            .ok_or_else(|| format!("no {id} glyph"))?;
        let placed = osd_glyph::expand(&both, home, root);
        let first = art.nodes.len();
        let node = |i: usize| &both[placed[i].scene].nodes[placed[i].node];
        let up = |i: usize| std::iter::successors(Some(i), |&i| placed[i].parent);
        let part = |i: usize| i == 0 || osd_glyph::instance_glyph(node(i).name()).is_some();
        // The part a node lies in, and the way to a part.
        let owner = |i: usize| up(i).skip(1).find(|&i| part(i)).unwrap_or(0);
        let way = |i: usize| {
            let mut items: Vec<_> = up(i).filter(|&i| i != 0 && part(i)).map(|i| pages::item(node(i).name())).collect();
            items.reverse();
            items.join("/")
        };
        let top = |i: usize| {
            let (scene, mut top) = (placed[i].scene, placed[i].node);
            while let Some(parent) = both[scene].nodes[top].parent {
                top = parent;
            }
            (scene, top)
        };
        art.nodes.extend((0..placed.len()).map(|i| Node {
            parent: placed[i].parent.map(|parent| first + parent),
            saved: node(i).local,
            movers: Vec::new(),
        }));
        // The parts' animations: of its nodes, and of the materials below it.
        let mut own: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in (0..placed.len()).filter(|&i| part(i)) {
            let inside = (0..placed.len()).filter(|&n| n != i && owner(n) == i && (i == 0 || top(n) != top(i)));
            let inside: Vec<usize> = inside.collect();
            let Some(&any) = inside.first() else { continue };
            let (scene, definition) = top(any);
            let mut animations: Vec<_> = both[scene].root_animations(scenes[scene].1, definition)?.into_iter().cloned().collect();
            super::join_links(&mut animations, scenes[1].1)?;
            for animation in animations {
                let at = art.actors.len();
                for &n in &inside {
                    let channels: Vec<_> = animation.channels.iter()
                        .filter(|c| results_art::targets(c, node(n)) && c.semantic != osd::Semantic::Parameter)
                        .cloned().collect();
                    if !channels.is_empty() {
                        art.nodes[first + n].movers.push((at, channels));
                    }
                }
                own.entry(i).or_default().push(at);
                art.actors.push(Actor { glyph, path: way(i), animation, play: None, sent: None });
            }
        }
        for i in (0..placed.len()).filter(|&i| TEMPLATES.iter().any(|name| node(i).name().starts_with(name))) {
            let pills = way(i);
            art.carousels.push(Carousel {
                glyph,
                pivot: first + placed[i].parent.ok_or("a pill without a ring")?,
                actor: own.get(&i).and_then(|own| own.iter().copied().find(|&a| art.actors[a].animation.event("lock_in").is_some())),
                pills: pills.rsplit_once('/').map_or(pills.clone(), |(ring, _)| ring.to_owned()),
            });
        }
        for i in 0..placed.len() {
            if node(i).name().starts_with("stacker_left=") && node(i).name() != "stacker_left=pill_build" {
                let mut parts = Vec::new();
                for n in (0..placed.len()).filter(|&n| placed[n].parent == Some(i)) {
                    if let Some(layout) = &node(n).text {
                        super::load_font(path, fonts, &layout.font)?;
                    }
                    parts.push(LinePart {
                        node: first + n,
                        x: node(n).local[12],
                        text: node(n).text.clone().map(|layout| (join(&way(n), pages::item(node(n).name())), layout, node(n).bounds)),
                    });
                }
                parts.sort_by(|a, b| a.x.total_cmp(&b.x));
                art.lines.push(Line { parts });
            }
            let Some(render) = &node(i).render else { continue };
            let names: Vec<&str> = up(i).map(|i| node(i).name()).collect();
            if names[0] == LIST_FACE || names.iter().any(|name| UNUSED.contains(name)) {
                continue;
            }
            let source = &both[placed[i].scene].materials[render.material];
            if fe3d::any_family(&source.effect).is_none() {
                return Err(format!("unknown {id} material {}", source.effect).into());
            }
            if let Some(layout) = &node(i).text {
                super::load_font(path, fonts, &layout.font)?;
            }
            let own_way = way(i);
            let paints = |a: usize| art.actors[a].animation.channels.iter()
                .any(|c| c.target.split_once('#').is_some_and(|(material, _)| material == source.id));
            let actor = up(i).filter_map(|i| own.get(&i)).flatten().copied().find(|&a| paints(a));
            let picture = source.texture("TDiffuseMap") == Some("basic_image.tga");
            art.pieces.push(Piece {
                glyph,
                node: first + i,
                name: pages::item(node(i).name()).to_owned(),
                layer: layer(&names, node(i).text.is_some(), picture),
                mesh: render.mesh.clone(),
                text: node(i).text.clone(),
                bounds: node(i).bounds,
                values: fe3d::values(source).unwrap_or_default(),
                source: source.clone(),
                actor,
                ring: art.carousels.iter().position(|c| c.glyph == glyph && within(&own_way, &c.pills)),
                body: node(i).text.is_none() && pages::is_body(&render.mesh),
                picture,
                double: match names[0] {
                    "scalee=center" => Some(Double::Middle),
                    "null=right_cap" => Some(Double::End),
                    _ => None,
                },
                ways: up(i).flat_map(|n| art.nodes[first + n].movers.iter().map(|mover| mover.0))
                    .filter(|&a| art.actors[a].way().is_some())
                    .collect(),
                path: own_way,
            });
        }
        // Its camera stands where `carousel_in` leaves it, on the ring's level.
        let level = |name: &str| -> MenuResult<Vec3> {
            let at = (0..placed.len()).find(|&i| node(i).name() == name).ok_or_else(|| format!("no {name} in {id}"))?;
            Ok(art.world(first + at, &|a| match art.actors[a].animation.event("carousel_in") {
                Some(event) => event.at(0., f32::MAX).0,
                None => art.actors[a].animation.default_frame,
            }).w_axis.truncate())
        };
        let camera = [level("camera=carousel_cam_1")?, level("target=carousel_cam_1")?];
        art.mounts.push(mount(eye, camera));
    }
    Ok(art)
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}/{name}") }
}

fn world(nodes: &[Node], node: usize, frame: &dyn Fn(usize) -> f32, shift: &dyn Fn(usize) -> f32) -> Mat4 {
    let mut world = Mat4::IDENTITY;
    let mut at = Some(node);
    while let Some(i) = at {
        let node = &nodes[i];
        let mut local = node.saved;
        for (actor, channels) in &node.movers {
            local = results_art::animated(&local, &channels.iter().collect::<Vec<_>>(), frame(*actor));
        }
        local[12] += shift(i);
        world = Mat4::from_cols_array(&local) * world;
        at = node.parent;
    }
    world
}

impl Art {
    fn world(&self, node: usize, frame: &dyn Fn(usize) -> f32) -> Mat4 {
        world(&self.nodes, node, frame, &|_| 0.)
    }
}

#[cfg(test)]
impl Art {
    /// How many pieces a ring's pill has, and the front pill's and the
    /// border's distance from the ring's middle.
    pub(super) fn rings(&self) -> Vec<(String, usize, f32)> {
        self.carousels.iter().enumerate()
            .map(|(ring, carousel)| {
                let mine: Vec<_> = self.pieces.iter().filter(|p| p.ring == Some(ring)).collect();
                let front = |a: usize| if Some(a) == carousel.actor { 1. } else { self.actors[a].animation.default_frame };
                let body = mine.iter().find(|p| p.text.is_none() && !p.picture && p.layer == 1.).expect("a pill has a body");
                (carousel.pills.clone(), mine.len(), self.world(body.node, &front).w_axis.x)
            })
            .collect()
    }

    /// Where the garage has the ring's middle, in its own units.
    pub(super) fn middles(&self) -> Vec<Vec3> {
        self.mounts.iter().map(|mount| mount.w_axis.truncate() / crate::garage_world::TRACK_SCALE).collect()
    }

    /// How far each of the two lights shines on a plate's front.
    pub(super) fn lit(&self) -> Vec<[f32; 2]> {
        self.mounts.iter()
            .map(|mount| {
                let front = mount.transform_vector3(Vec3::X).normalize();
                let k = self.lights.constants(Some(mount), None, 0.);
                [k.d1dirds, k.d2dirds].map(|light| light.truncate().dot(front))
            })
            .collect()
    }

    /// The drawing order of the sponsors' border and of the text on it.
    pub(super) fn border(&self) -> [f32; 2] {
        ["boarder", "sponsor"].map(|name| {
            self.pieces.iter().find(|p| p.path == "main/boarder/boarder" && p.name == name).expect("a border with a text").sort_bias()
        })
    }

    pub(super) fn answers(&self, path: &str, event: &str) -> bool {
        self.actors.iter().any(|a| a.path == path && a.animation.event(event).is_some())
    }

    pub(super) fn text(&self, key: &str) -> bool {
        self.pieces.iter().any(|p| p.text.is_some() && join(&p.path, &p.name) == key)
    }
}

/// The ring's position in pills: a turn to the next takes the event's time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turn {
    from: f32,
    to: f32,
    since: f32,
}

impl Turn {
    /// `durationOverride` 0.2, `durationIntan` 1 of `carousel_rotate` [D].
    fn at(&self, now: f32) -> f32 {
        let u = ((now - self.since) / crate::livery_carousel::TURN).clamp(0., 1.);
        self.from + (self.to - self.from) * (u + u * u - u * u * u)
    }

    fn turn(&mut self, index: usize, now: f32) {
        if index as f32 != self.to {
            *self = Turn { from: self.at(now), to: index as f32, since: now };
        }
    }
}

/// How far the pill `away` from the front is out of the ring: `lock_in`
/// brings the front one forward, `lock_out` takes it back [D].
fn raised(away: f32) -> f32 {
    (1. - away.abs() * 2.).max(0.)
}

#[derive(Component)]
struct Drawn {
    piece: usize,
    /// The pill of a ring, counted from the front one.
    slot: Option<i32>,
    last: String,
}

/// The designers in the garage.
#[derive(Resource)]
pub(crate) struct Designer {
    wanted: Option<View>,
    drawn: Option<View>,
    leaving: bool,
    nodes: Vec<Node>,
    actors: Vec<Actor>,
    carousels: Vec<Carousel>,
    pieces: Vec<Piece>,
    lines: Vec<Line>,
    mounts: Vec<Mat4>,
    shifts: HashMap<usize, f32>,
    /// The width the plate "pays double" gains.
    double: f32,
    /// The rings as they were last shown, while they go.
    rings: Vec<Option<(Ring, Turn)>>,
    /// The box before it turned over, and until when it shows.
    before: Option<(View, f32)>,
    pictures: HashMap<String, Handle<Image>>,
    templates: Vec<Fe3dMaterial>,
    /// The pills' materials by piece, content and whether it is in front.
    made: HashMap<(usize, Option<Content>, bool), Handle<Fe3dMaterial>>,
    letters: HashMap<(usize, String), Handle<Mesh>>,
    areas: Vec<(Pressed, Rect)>,
    pressed: Option<Pressed>,
}

impl Designer {
    pub(crate) fn show(&mut self, view: Option<View>) {
        if self.wanted != view {
            self.wanted = view;
        }
    }

    /// What was pressed since the last call.
    pub(crate) fn pointed(&mut self) -> Option<Pressed> {
        self.pressed.take()
    }

    /// The free view's motion of everything about the car, the garage's
    /// camera with it.
    pub(crate) fn turned(&self, glyph: &str, [turn, pitch]: [f32; 2]) -> Option<Mat4> {
        if turn == 0. && pitch == 0. {
            return None;
        }
        let mount = self.mounts[ALL.iter().position(|id| *id == glyph)?];
        Some(mount * Mat4::from_rotation_y(turn) * Mat4::from_rotation_z(pitch) * mount.inverse())
    }

    /// Sends the parts what the view wants of them.
    fn send(&mut self, now: f32) {
        let Some(view) = &self.drawn else { return };
        for actor in self.actors.iter_mut().filter(|a| ALL[a.glyph] == view.glyph) {
            let has = |event: &str| actor.animation.event(event).is_some();
            if actor.path == MAIN {
                if has(LEVEL) && actor.sent.is_none() {
                    actor.send(LEVEL, now);
                }
                continue;
            }
            let wanted = if self.leaving {
                None
            } else if actor.chooses() {
                view.chosen.iter().any(|part| within(&actor.path, part)).then(|| "activate".to_owned())
            } else {
                view.shown.iter().find(|(part, event)| actor.path == *part && has(event)).map(|s| s.1.to_owned())
            };
            let event = wanted.or_else(|| actor.sent.as_deref().and_then(way_out).filter(|event| has(event)));
            if let Some(event) = event.filter(|event| actor.sent.as_ref() != Some(event)) {
                actor.send(&event, now);
            }
        }
    }

    fn reset(&mut self) {
        self.drawn = None;
        self.leaving = false;
        self.before = None;
        self.rings.iter_mut().for_each(|ring| *ring = None);
        for actor in &mut self.actors {
            (actor.play, actor.sent) = (None, None);
        }
    }

    /// Follows the wanted view.
    fn advance(&mut self, now: f32, covers: bool) {
        if covers {
            self.reset();
            return;
        }
        let same = |a: &Option<View>, b: &Option<View>| a.as_ref().map(|v| v.glyph) == b.as_ref().map(|v| v.glyph);
        if self.drawn.is_some() && !same(&self.drawn, &self.wanted) && !self.leaving {
            self.leaving = true;
            self.send(now);
        }
        if self.leaving && !self.actors.iter().any(|a| a.busy(now)) {
            self.reset();
        }
        if self.leaving || self.drawn == self.wanted {
            return;
        }
        let before = std::mem::replace(&mut self.drawn, self.wanted.clone());
        let Some(view) = &self.drawn else { return };
        if let Some(before) = before.filter(|before| before.flips != view.flips)
            && let Some(actor) = self.actors.iter_mut()
                .find(|a| ALL[a.glyph] == view.glyph && a.path == FLIPPED && a.animation.event(FLIP).is_some())
        {
            actor.send(FLIP, now);
            let half = actor.animation.event(FLIP).map_or(0., |event| event.seconds(0.) / 2.);
            self.before = Some((before, now + half));
        }
        if let Some(ring) = &view.ring
            && let Some(at) = self.carousels.iter().position(|c| ALL[c.glyph] == view.glyph && c.pills == ring.pills)
        {
            let index = ring.index as f32;
            let turn = match &self.rings[at] {
                // A ring whose pills are others opens on its choice.
                Some((old, turn)) if old.items.len() == ring.items.len() => {
                    let mut turn = *turn;
                    turn.turn(ring.index, now);
                    turn
                }
                _ => Turn { from: index, to: index, since: now },
            };
            self.rings[at] = Some((ring.clone(), turn));
        }
        self.send(now);
    }

    /// The parts close up to the texts' real widths.
    fn set_lines(&mut self, fonts: &HashMap<String, osd_scene::Font>, texts: &HashMap<String, String>) {
        self.shifts.clear();
        for line in &self.lines {
            // How much shorter than its box the text before is.
            let mut closed = 0.;
            for part in &line.parts {
                if closed != 0. {
                    self.shifts.insert(part.node, -closed);
                }
                let Some((key, layout, bounds)) = &part.text else { continue };
                if let Some(text) = texts.get(key).filter(|text| !text.is_empty()) {
                    let [_, to] = osd_scene::text_span(&fonts[&layout.font], text, layout, bounds);
                    closed += bounds[3] - to;
                }
            }
        }
        self.double = self.pieces.iter()
            .find(|p| p.text.is_some() && p.name == "pays_double")
            .and_then(|p| Some((p, texts.get(&join(&p.path, &p.name))?)))
            .map_or(0., |(piece, text)| {
                let layout = piece.text.as_ref().expect("a text");
                let [from, to] = osd_scene::text_span(&fonts[&layout.font], text, layout, &piece.bounds);
                to - from - (piece.bounds[3] - piece.bounds[0])
            });
    }
}

pub(super) fn install(app: &mut App, art: Art, textures: &HashMap<String, Handle<Image>>, reflection: &Handle<Image>) {
    let world = app.world_mut();
    let mut templates = Vec::new();
    for (at, piece) in art.pieces.iter().enumerate() {
        // The locked first light turns with the page, the second stands in the
        // garage and falls on the plates from behind [M: the original's titles
        // have no highlight, the pills 0.74 of the light that both would give].
        let mut constants = art.lights.constants(Some(&art.mounts[piece.glyph]), None, 0.);
        constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
        let texture = |slot| piece.source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let template = Fe3dMaterial {
            shadow: Handle::default(),
            cull_back_faces: fe3d::one_sided(&piece.source) || piece.body,
            two_sided: false,
            solid: piece.text.is_some(),
            sort_bias: piece.sort_bias(),
            reflection: reflection.clone(),
            dirt: texture("TDirt1"),
            pattern: texture("TPattern"),
            diffuse: texture("TDiffuseMap"),
            values: piece.values,
            constants,
        };
        let family = fe3d::any_family(&piece.source.effect).expect("known front-end family");
        let mesh = world.resource_mut::<Assets<Mesh>>().add(fe3d::mesh(&piece.mesh, &piece.bounds, family));
        let slots = if piece.ring.is_some() { (-REACH..=REACH).map(Some).collect() } else { vec![None] };
        for slot in slots {
            let material = world.resource_mut::<Assets<Fe3dMaterial>>().add(template.clone());
            world.spawn((
                Drawn { piece: at, slot, last: String::new() },
                crate::text_layers::TextLayer::Menu,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
            ));
        }
        templates.push(template);
    }
    app.insert_resource(Designer {
        wanted: None,
        drawn: None,
        leaving: false,
        nodes: art.nodes,
        actors: art.actors,
        rings: art.carousels.iter().map(|_| None).collect(),
        carousels: art.carousels,
        pieces: art.pieces,
        lines: art.lines,
        mounts: art.mounts,
        shifts: HashMap::new(),
        double: 0.,
        before: None,
        pictures: textures.clone(),
        templates,
        made: HashMap::new(),
        letters: HashMap::new(),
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

/// What a piece shows of the content of its part: nothing, or how it is to
/// look. A pill's body stays when the pill has a picture or a number.
fn dressed(piece: &Piece, content: Option<&Content>) -> bool {
    match content {
        _ if piece.picture => matches!(content, Some(Content::Picture(_))),
        _ if piece.text.is_some() && piece.name == "numbers" => matches!(content, Some(Content::Number(_))),
        _ => true,
    }
}

fn dress(material: &mut Fe3dMaterial, piece: &Piece, content: Option<&Content>, pictures: &HashMap<String, Handle<Image>>) {
    match content {
        Some(Content::Colour(rgb)) if piece.text.is_none() => {
            let colour = Vec3::from_array(rgb.map(|v| f32::from(v) / 255.));
            material.values.colour = colour.extend(material.values.colour.w);
        }
        Some(Content::Picture(name)) if piece.picture => {
            if let Some(picture) = pictures.get(name) {
                material.diffuse = picture.clone();
            }
        }
        _ => {}
    }
}

#[allow(clippy::type_complexity)]
fn draw(
    time: Res<Time>,
    covered: Res<crate::text_layers::Covered>,
    menu: Res<Menu>,
    mut designer: ResMut<Designer>,
    viewer: Option<rankings::Viewer<'_, '_>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Fe3dMaterial>>),
    mut drawn: Query<(&mut Drawn, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<Fe3dMaterial>)>,
) {
    let d = &mut *designer;
    let now = time.elapsed_secs();
    d.advance(now, covered.hides(crate::text_layers::TextLayer::Menu));
    d.areas.clear();
    let Some(mut view) = d.drawn.clone() else {
        for (_, _, mut shown, _, _) in &mut drawn {
            shown.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    // The box turns over with its old texts to the front.
    match &d.before {
        Some((before, until)) if now < *until => {
            let old = |key: &String| key.starts_with(FLIPPED);
            view.texts.retain(|key, _| !old(key));
            view.contents.retain(|key, _| !old(key));
            view.texts.extend(before.texts.iter().filter(|(key, _)| old(key)).map(|(k, v)| (k.clone(), v.clone())));
            view.contents.extend(before.contents.iter().filter(|(key, _)| old(key)).map(|(k, v)| (k.clone(), v.clone())));
        }
        _ => d.before = None,
    }
    d.set_lines(&menu.fonts, &view.texts);
    let Some(glyph) = ALL.iter().position(|id| *id == view.glyph) else { return };
    let mount = d.turned(view.glyph, view.turn).unwrap_or(Mat4::IDENTITY) * d.mounts[glyph];
    let frames: Vec<f32> = d.actors.iter().map(|a| a.frame(now)).collect();
    let shift = |node: usize| d.shifts.get(&node).copied().unwrap_or(0.);
    let mut pressable = Vec::new();
    for (mut drawn, mut transform, mut visibility, mut mesh, mut material) in &mut drawn {
        let at = drawn.piece;
        let piece = &d.pieces[at];
        // The pill in this place of the ring, and how far it is out.
        let ring = piece.ring.and_then(|ring| Some((&d.carousels[ring], d.rings[ring].as_ref()?)));
        let pill = drawn.slot.and_then(|slot| {
            let (carousel, (ring, turn)) = ring?;
            let place = turn.at(now);
            let index = usize::try_from(place.round() as i32 + slot).ok().filter(|i| *i < ring.items.len())?;
            Some((carousel, ring, index, index as f32 - place))
        });
        let content = match &pill {
            Some((_, ring, index, _)) => ring.items.get(*index),
            None => view.contents.iter().find(|(part, _)| within(&piece.path, part)).map(|c| c.1),
        };
        let key = join(&piece.path, &piece.name);
        let text = match (&piece.text, content) {
            (None, _) => None,
            (Some(_), Some(Content::Number(number))) if piece.name == "numbers" => Some(number.as_str()),
            _ => view.texts.get(&key).map(String::as_str),
        }
        .filter(|text| !text.is_empty());
        let marked = piece.name != "swap_highlight"
            || pill.as_ref().is_some_and(|(_, ring, index, _)| ring.marked == Some(*index));
        let visible = piece.glyph == glyph
            && !piece.ways.iter().any(|&a| d.actors[a].gone(now))
            && (drawn.slot.is_none() || pill.is_some())
            && marked
            && dressed(piece, content)
            && (piece.text.is_none() || text.is_some())
            && !view.hidden.iter().any(|part| within(&key, part));
        visibility.set_if_neq(if visible { Visibility::Visible } else { Visibility::Hidden });
        if !visible {
            continue;
        }
        if let (Some(text), Some(layout)) = (text, &piece.text)
            && drawn.last != text
        {
            let family = fe3d::any_family(&piece.source.effect).expect("known front-end family");
            mesh.0 = d.letters.entry((at, text.to_owned())).or_insert_with(|| {
                let letters = osd_scene::text_mesh(&menu.fonts[&layout.font], text, layout, &piece.bounds);
                meshes.add(fe3d::mesh(&letters, &piece.bounds, family))
            }).clone();
            drawn.last = text.to_owned();
        }
        let out = pill.as_ref().map_or(0., |pill| raised(pill.3));
        let lock = pill.as_ref().and_then(|pill| pill.0.actor);
        let frame = |actor: usize| if Some(actor) == lock { out } else { frames[actor] };
        let mut place = world(&d.nodes, piece.node, &frame, &shift);
        match piece.double {
            Some(Double::Middle) => {
                let width = piece.bounds[3] - piece.bounds[0];
                place *= Mat4::from_scale(Vec3::new((width + d.double) / width, 1., 1.));
            }
            Some(Double::End) => place *= Mat4::from_translation(Vec3::X * d.double),
            None => {}
        }
        if let Some((carousel, ring, _, away)) = &pill {
            let pivot = world(&d.nodes, carousel.pivot, &frame, &shift);
            place = pivot * Mat4::from_rotation_y(away * ring.separation) * pivot.inverse() * place;
        }
        let place = mount * place;
        transform.set_if_neq(Transform::from_matrix(place));
        let values = |frame: f32| {
            piece.actor.and_then(|a| results_art::values_at(&d.actors[a].animation, &piece.source.id, piece.values, frame))
        };
        if let Some((_, _, index, _)) = pill {
            let front = out > 0.5;
            let wanted = d.made.entry((at, content.cloned(), front)).or_insert_with(|| {
                let mut own = d.templates[at].clone();
                own.sort_bias += if front { IN_FRONT } else { 0. };
                own.values = values(f32::from(u8::from(front))).unwrap_or(own.values);
                dress(&mut own, piece, content, &d.pictures);
                materials.add(own)
            });
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
            if piece.text.is_none() && !piece.picture {
                pressable.push((Pressed::Pill(index), piece.bounds, place));
            }
            continue;
        }
        let mut wanted = d.templates[at].values;
        if let Some(own) = piece.actor.and_then(|a| values(frames[a])) {
            wanted = own;
        }
        let mut own = Fe3dMaterial { values: wanted, ..d.templates[at].clone() };
        dress(&mut own, piece, content, &d.pictures);
        if materials.get(&material.0).is_some_and(|now| now.values != own.values || now.diffuse != own.diffuse)
            && let Some(mut now) = materials.get_mut(&material.0)
        {
            (now.values, now.diffuse) = (own.values, own.diffuse);
        }
        if piece.text.is_none()
            && !piece.picture
            && let Some(choice) = view.choices.iter().position(|choice| within(&piece.path, choice))
        {
            pressable.push((Pressed::Choice(choice), piece.bounds, place));
        }
    }
    if let (Some(viewer), false) = (&viewer, d.leaving) {
        d.areas = pressable.into_iter()
            .filter_map(|(pressed, bounds, place)| Some((pressed, rankings::area(&bounds, place, viewer)?)))
            .collect();
    }
}

/// A click or a finger on a choice or a pill.
fn point(
    mut designer: ResMut<Designer>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touches: Option<Res<Touches>>,
) {
    if designer.areas.is_empty() {
        designer.pressed = None;
        return;
    }
    let Some(window) = windows.iter().next() else { return };
    let finger = touches.and_then(|t| t.iter_just_pressed().next().map(|t| t.position()));
    let click = buttons.filter(|b| b.just_pressed(MouseButton::Left)).and_then(|_| window.cursor_position());
    if let Some(at) = finger.or(click).map(|p| p / window.size())
        && let Some((pressed, _)) = designer.areas.iter().find(|(_, area)| area.contains(at))
    {
        designer.pressed = Some(*pressed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_goes_out_the_way_it_came() {
        for (way_in, out) in [("top_in", "top_out"), ("in", "out"), ("sub_header_2_in", "sub_header_2_out"), ("activate", "deactivate")] {
            assert_eq!(way_out(way_in).as_deref(), Some(out));
        }
        // What is out, or turned over, has nowhere to go.
        assert_eq!(way_out("top_out"), None);
        assert_eq!(way_out(FLIP), None);
    }

    #[test]
    fn a_path_lies_in_its_part_and_not_in_a_longer_name() {
        assert!(within("main/menu/current", "main/menu") && within("main/menu", "main/menu"));
        assert!(!within("main/menu_2", "main/menu") && !within("main", "main/menu"));
        assert_eq!((join("", "title"), join("main", "title")), ("title".into(), "main/title".into()));
    }

    #[test]
    fn the_front_pill_is_out_and_goes_back_while_the_ring_turns() {
        assert_eq!([raised(0.), raised(0.25), raised(-0.5), raised(3.)], [1., 0.5, 0., 0.]);
        let mut turn = Turn::default();
        turn.turn(1, 10.);
        assert_eq!((turn.at(10.), turn.at(10. + crate::livery_carousel::TURN)), (0., 1.));
        // The next step starts where the ring is.
        let half = turn.at(10.1);
        turn.turn(2, 10.1);
        assert!((turn.at(10.1) - half).abs() < 1e-6 && half > 0.4);
    }
}
