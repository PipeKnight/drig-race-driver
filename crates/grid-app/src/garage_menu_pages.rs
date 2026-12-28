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
/// The sign beside the points of reputation, a glyph of its own.
const REPUTATION_SIGN: &str = "rep_icon_root";
/// Its boards.
pub(crate) const BOARDS: [&str; 3] = ["offer_1", "offer_2", "offer_3"];
/// The offered cars' pictures, named by livery (`..._350_00`), and their file [D].
pub(crate) const OFFER_CARS: &str = "driver_offers_pill_";
pub(super) const PICTURES: &str = "frontend/b_garage.pssg";
/// Team Mate.
pub(crate) const TEAM_MATES: &str = "team_management";
const ALL: [&str; 3] = [SEASON, OFFERS, TEAM_MATES];
/// The panes of one offer (Event and Car), a tab below each, and the gap
/// between the tabs (`tab_control` with `tab_spacing` [D `system/states.bin`]).
const PANES: [&str; 2] = ["pane_0", "pane_1"];
const TAB_SPACING: f32 = 0.2;
/// The makers' logos and the grid behind a track's outline, in the same file.
const LOGOS: &str = "manufacturer_images_";
pub(crate) const ROUTE_GRID: &str = super::preview::ROUTE_GRID;
/// What brings a pane before the other: more than its own layers.
const IN_FRONT: f32 = 9.;
/// GRID World's zone.
const ZONE: u8 = 2;
/// How a page leaves: Team Mate has two ways of its own (0x509FE0) [D].
const EXITS: [&str; 2] = ["exit", "exit_standard"];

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
    /// The texture an item's picture shows.
    pub pictures: HashMap<String, String>,
    /// The choice whose panes are open, and the pane in front.
    pub open: Option<usize>,
    pub tab: usize,
    /// How many of its ten dots a rated item shows.
    pub dots: HashMap<String, i32>,
    /// The track whose outline is drawn.
    pub route: Option<String>,
    /// The glyph's event that leads to this view, where the page has steps of
    /// its own.
    pub event: Option<String>,
    /// How far each slice of a chart reaches, 0 to 1.
    pub slices: HashMap<String, f32>,
}

/// What a press met: a choice, or the tab of an open one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    Choice(usize),
    Tab(usize),
    /// The arrow beside a choice; whether it is the left one.
    Arrow(usize, bool),
}

/// Whether a piece belongs to `item`, or for `item/part` to that part of it.
fn belongs(items: &[String], item: &str) -> bool {
    item.split('/').all(|part| items.iter().any(|own| own == part))
}

/// The slices of a chart (`tm_pie_segment`): the outer part of a slice, past
/// `threshold` from its tip, is `scale` times as far out, and it brightens
/// with its value [D `fe3d_colour_scale`, event `pie_size`].
#[derive(Clone)]
struct Slice {
    name: String,
    threshold: f32,
    event: osd::Event,
    channels: Vec<osd::Channel>,
    mesh: osd::Mesh,
    /// How its size goes on from one value to the next; not drawn yet at
    /// the time infinity.
    from: f32,
    to: f32,
    since: f32,
}

/// The last frame of `pie_size`, for 100, and its time: a value goes to that
/// share of the frames (`FEEVENTPLAYTOFRAC`, `max`) [D].
const SLICE_FRAMES: f32 = 10. / 3.;
const SLICE_SECONDS: f32 = 0.7;

impl Slice {
    fn value(&self, now: f32) -> f32 {
        let share = ((now - self.since) / SLICE_SECONDS).clamp(0., 1.);
        self.from + (self.to - self.from) * self.event.ease(share)
    }

    fn sample(&self, name: &str, value: f32) -> Vec<f32> {
        let frame = SLICE_FRAMES * value;
        let channel = self.channels.iter().find(|c| c.target.ends_with(name));
        channel.map_or_else(Vec::new, |c| c.components.iter().map(|k| k.sample(frame)).collect())
    }

    /// The slice's mesh at `value`.
    fn shaped(&self, value: f32) -> osd::Mesh {
        let scale = self.sample("#Scale", value).first().copied().unwrap_or(1.);
        let mut mesh = self.mesh.clone();
        for p in &mut mesh.positions {
            if Vec3::from(*p).length() > self.threshold {
                p[0] *= scale;
                p[1] *= scale;
            }
        }
        mesh
    }
}

/// The part of a chart's label a piece is; the label stands with its middle
/// on its magnet and is as wide as its text [M].
#[derive(Clone, Debug)]
struct Label {
    /// The label's own text, for its width, and where its middle goes.
    key: String,
    middle: Vec3,
    part: TabPart,
}

/// A node's item: what follows the `=` of its name.
pub(super) fn item(name: &str) -> &str {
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
        false if names.iter().any(|n| n.starts_with("component/tm_pie_label=")) => 2.7,
        false if names.iter().any(|n| n.starts_with("component/tm_pie_segment=")) => 1.5,
        false if front > 0.05 => 2.5,
        false if names.iter().any(|n| n.starts_with('{')) => 2.,
        false => 1.,
    }
}

/// The same inside a pane, from its board to its texts.
fn pane_layer(names: &[&str], text: bool) -> f32 {
    let any = |part: &str| names.iter().any(|n| n.contains(part));
    match text {
        true => 8.,
        false if any("stats_dot=") => 7.,
        false if any("library/image_flag=") || any("library/manufacturer_images=") || any("stats_bg") => 6.,
        false if names.iter().any(|n| n.starts_with("tracks/")) => 5.,
        false if any("library/test_track_bg=") => 4.,
        false if names[0] == "null=centre_face" => 1.,
        false if names[0] == "null=frame" || any("component/v_tab=") => 2.,
        false => 3.,
    }
}

/// The part of a tab a piece is: the middle is as wide as the tab's text and
/// the right end follows it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TabPart {
    Fixed,
    Middle,
    End,
}

fn tab_part(names: &[&str]) -> Option<TabPart> {
    names.iter().any(|n| n.starts_with("component/v_tab=")).then(|| match names[0] {
        "scalee=center" => TabPart::Middle,
        "null=right_cap" => TabPart::End,
        _ => TabPart::Fixed,
    })
}

/// The rated item a dot belongs to and the dot's number, 0 for their ground.
fn dot(names: &[&str]) -> Option<(String, i32)> {
    let at = names.iter().position(|n| n.starts_with("component/car_stats="))?;
    let stat = names[at + 1..].iter().find(|n| osd_glyph::instance_glyph(n).is_some())?;
    let number = names[..at].iter().find_map(|n| n.split_once("component/stats_dot=")?.1.parse().ok());
    Some((item(stat).to_owned(), number.unwrap_or(0)))
}

/// The pictures of the pages in the bundle: cars, makers' logos, the grid.
pub(super) fn pictures<'a>(bundle: &'a pssg::Tree<'_>) -> Vec<&'a [u8]> {
    (0..bundle.nodes.len())
        .filter(|&i| bundle.name(i) == b"TEXTURE")
        .filter_map(|i| bundle.string(i, b"id").ok())
        .filter(|id| id.starts_with(OFFER_CARS.as_bytes()) || id.starts_with(LOGOS.as_bytes()) || *id == ROUTE_GRID.as_bytes())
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
    /// A closed body: its back would be drawn over its front.
    body: bool,
    pane: Option<PanePiece>,
    slice: Option<Slice>,
    label: Option<Label>,
}

/// Whether a mesh has a back as well as a front: some of its triangles face
/// against the others. A frame's back wall is larger than its rim.
pub(super) fn is_body(mesh: &osd::Mesh) -> bool {
    let areas: Vec<Vec3> = mesh.indices.as_chunks::<3>().0.iter()
        .map(|corners| {
            let [a, b, c] = corners.map(|i| Vec3::from(mesh.positions[i as usize]));
            (b - a).cross(c - a)
        })
        .collect();
    let directed: Vec3 = areas.iter().sum();
    let plain: f32 = areas.iter().map(|area| area.length()).sum();
    let front = directed.normalize_or_zero();
    let against: f32 = areas.iter().map(|area| (-area.dot(front)).max(0.)).sum();
    directed.length() < plain * 0.1 || against > plain * 0.01
}

/// What a piece is inside a pane.
#[derive(Clone, Debug)]
struct PanePiece {
    pane: usize,
    tab: Option<TabPart>,
    dot: Option<(String, i32)>,
    route: Option<String>,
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
    /// The place of the node above it.
    base: Mat4,
    /// A pane on its magnet: it follows the tabs' animation.
    pane: Option<usize>,
}

#[derive(Clone)]
struct Motion {
    glyph: &'static str,
    movers: Vec<Mover>,
    events: Vec<osd::Event>,
    default_frame: f32,
    /// The tabs' events and the frame that is theirs at rest.
    tabs: Option<(Vec<osd::Event>, f32)>,
    /// The camera of an open choice, in the garage.
    camera: Option<PageCamera>,
    mount: Mat4,
}

/// A page's own camera, with its places in the garage's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageCamera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_degrees: f32,
    pub seconds: f32,
}

/// An animation's event under way.
#[derive(Clone, Debug)]
pub(super) struct Play {
    event: osd::Event,
    from: f32,
    since: f32,
}

impl Play {
    pub(super) fn frame(&self, now: f32) -> f32 {
        self.event.at(self.from, now - self.since).0
    }

    pub(super) fn done(&self, now: f32) -> bool {
        now - self.since >= self.event.seconds(self.from)
    }
}

/// Plays `name` from the frame `play` has reached.
pub(super) fn follow(play: &mut Option<Play>, events: &[osd::Event], name: &str, rest: f32, now: f32) {
    let from = play.as_ref().map_or(rest, |p| p.frame(now));
    *play = events.iter().find(|e| e.name == name).map(|event| Play { event: event.clone(), from, since: now });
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
    let mut own_animations: HashMap<(usize, usize), Vec<osd::Animation>> = HashMap::new();
    for glyph in ALL {
        let (home, root) = both.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&format!("{glyph}_root"))?)))
            .ok_or_else(|| format!("no {glyph} glyph"))?;
        let scene = both[home];
        let (animation, mut moving) = scene.root_animations(scenes[home].1, root)?.into_iter()
            .filter(|a| a.event("enter").is_some() && EXITS.iter().any(|name| a.event(name).is_some()))
            .find_map(|a| {
                let moving: Vec<(usize, Mover)> = (0..scene.nodes.len())
                    .filter(|&i| scene.nodes[i].parent == Some(root))
                    .map(|i| (i, Mover {
                        saved: scene.nodes[i].local,
                        channels: a.channels.iter().filter(|c| results_art::targets(c, &scene.nodes[i])).cloned().collect(),
                        base: Mat4::IDENTITY,
                        pane: None,
                    }))
                    .filter(|(_, mover)| !mover.channels.is_empty())
                    .collect();
                (!moving.is_empty()).then_some((a, moving))
            })
            .ok_or_else(|| format!("{glyph} does not slide in"))?;
        let page = art.motions.len();
        let mount = super::mount(both[0], room.0, ZONE, glyph, common)?;
        let tabs = scene.root_animations(scenes[home].1, root)?.into_iter().find(|a| a.event("next").is_some() && a.event("open").is_some());
        let mut camera = None;
        if let Some(tabs) = &tabs {
            // A pane stands on its magnet, not on the place saved in its node [D].
            for (pane, name) in PANES.iter().enumerate() {
                let under = |i: &usize| scene.nodes[*i].parent == Some(root) && item(scene.nodes[*i].name()) == *name;
                let magnet = format!("magnet=magnet_{pane}");
                let (Some(node), Some(magnet)) = ((0..scene.nodes.len()).find(under), scene.node_in(root, &magnet)) else {
                    return Err(format!("{glyph} has no {name} with a magnet").into());
                };
                moving.push((node, Mover {
                    saved: scene.nodes[magnet].local,
                    channels: tabs.channels.iter().filter(|c| results_art::targets(c, &scene.nodes[magnet])).cloned().collect(),
                    base: scene.nodes[magnet].parent.map_or(Mat4::IDENTITY, |i| Mat4::from_cols_array(&scene.nodes[i].local)),
                    pane: Some(pane),
                }));
            }
            camera = page_camera(scene, root, &mount, tabs.event("moveto_tabcam"));
        }
        art.motions.push(Motion {
            glyph,
            movers: moving.iter().map(|m| m.1.clone()).collect(),
            events: animation.events.clone(),
            default_frame: animation.default_frame,
            tabs: tabs.map(|a| (a.events.clone(), a.event("open").map_or(a.default_frame, |open| open.at(a.default_frame, 0.).0))),
            camera,
            mount,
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
            // A choice changes a material only through the animation of a glyph
            // the piece belongs to, the nearest first: a pane's frame and tab
            // have one, its board and its texts do not [D].
            let base = fe3d::values(source).unwrap_or_default();
            let mut states = None;
            for i in up(index) {
                let (scene, mut top) = (placed[i].scene, placed[i].node);
                while let Some(parent) = both[scene].nodes[top].parent {
                    top = parent;
                }
                let animations = match own_animations.entry((scene, top)) {
                    std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
                    std::collections::hash_map::Entry::Vacant(free) => {
                        let mut own: Vec<_> = both[scene].root_animations(scenes[scene].1, top)?.into_iter().cloned().collect();
                        super::join_links(&mut own, scenes[1].1)?;
                        free.insert(own)
                    }
                };
                states = animations.iter().find_map(|a| results_art::animation_values(a, &source.id, base));
                if states.is_some() {
                    // The sign of the reputation keeps its light ring on the
                    // chosen board; only the points beside it turn dark [M].
                    if both[scene].nodes[top].name() == REPUTATION_SIGN {
                        states = states.map(|[_, other]| [other; 2]);
                    }
                    break;
                }
            }
            let [chosen, other] = states.unwrap_or([base; 2]);
            let changes = states.map(|states| states.map(|v| [v.colour, v.a].map(|v| v.to_array().map(f32::to_bits))));
            let material = *known.entry((p.scene, render.material, changes)).or_insert_with(|| {
                art.materials.push(source.clone());
                art.values.push([base, chosen, other]);
                art.materials.len() - 1
            });
            let slice = names.iter().find_map(|n| n.strip_prefix("component/tm_pie_segment="));
            let slice = match slice {
                Some(name) => {
                    let mut root = (p.scene, p.node);
                    while let Some(parent) = both[root.0].nodes[root.1].parent {
                        root.1 = parent;
                    }
                    let grows = own_animations.get(&root).into_iter().flatten().find(|a| a.event("pie_size").is_some());
                    let Some(grows) = grows else { return Err("a slice that does not grow".into()) };
                    Some(Slice {
                        name: name.to_owned(),
                        threshold: source.floats("ScaleThreshold").and_then(|v| v.first()).copied().unwrap_or(0.),
                        event: grows.event("pie_size").expect("found by it").clone(),
                        channels: grows.channels.clone(),
                        mesh: render.mesh.clone(),
                        from: 0.,
                        to: 0.,
                        since: f32::INFINITY,
                    })
                }
                None => None,
            };
            let label = up(index).find_map(|i| {
                let name = node(i).name().strip_prefix("component/tm_pie_label=")?;
                let magnet = format!("magnet={}_magnet", name.strip_suffix("_label")?);
                let magnet = placed.iter().find(|p| both[p.scene].nodes[p.node].name() == magnet)?;
                Some(Label {
                    key: format!("pie/{name}/header"),
                    middle: Vec3::new(magnet.world[12], magnet.world[13], magnet.world[14]),
                    part: match names[0] {
                        "scalee=middle" => TabPart::Middle,
                        "null=label_right" => TabPart::End,
                        _ => TabPart::Fixed,
                    },
                })
            });
            let pane = up(index).find_map(|i| {
                let at = moving.iter().find(|m| (home, m.0) == (placed[i].scene, placed[i].node))?;
                at.1.pane
            });
            art.pieces.push(Piece {
                page,
                mover: up(index).find_map(|i| {
                    moving.iter().position(|m| (home, m.0) == (placed[i].scene, placed[i].node))
                }),
                layer: match pane {
                    Some(_) => pane_layer(&names, node_here.text.is_some()),
                    None => layer(&names, node_here.text.is_some(), p.world[14] + node_here.bounds[5]),
                },
                pane: pane.map(|pane| PanePiece {
                    pane,
                    tab: tab_part(&names),
                    dot: dot(&names),
                    route: names.iter().find_map(|n| Some(n.strip_prefix("tracks/")?.split_once('=')?.1.to_owned())),
                }),
                items: names.iter().map(|n| item(n).to_owned()).collect(),
                key,
                shape: Mat4::from_cols_array(&p.world),
                line,
                mesh: render.mesh.clone(),
                text: node_here.text.clone(),
                bounds: node_here.bounds,
                material,
                body: node_here.text.is_none() && is_body(&render.mesh),
                slice,
                label,
            });
        }
    }
    for line in &mut art.lines {
        line.parts.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    Ok(art)
}

/// The camera `tab_zoom` of a glyph, which the tabs' event calls for.
fn page_camera(scene: &osd::Scene<'_>, root: usize, mount: &Mat4, event: Option<&osd::Event>) -> Option<PageCamera> {
    let node = scene.node_in(root, "camera=tab_zoom")?;
    let camera = scene.cameras.iter().find(|c| c.node == node)?;
    let target = Mat4::from_cols_array(&scene.world(scene.node_in(root, "target=tab_zoom")?)).w_axis.truncate();
    let place = Mat4::from_cols_array(&camera.world);
    let scale = 1. / crate::garage_world::TRACK_SCALE;
    Some(PageCamera {
        eye: mount.transform_point3(place.w_axis.truncate()) * scale,
        target: mount.transform_point3(target) * scale,
        up: mount.transform_vector3(place.y_axis.truncate()).normalize(),
        fov_degrees: camera.fov_degrees,
        seconds: event.map_or(0.3, |e| e.seconds(0.)),
    })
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
    pane: Option<PanePiece>,
    slice: Option<Slice>,
    label: Option<Label>,
    text: Option<osd::TextLayout>,
    last: String,
    bounds: [f32; 6],
    family: u32,
}

#[cfg(test)]
impl Art {
    /// The Team Mate page's slices, the parts of its labels, and the plates
    /// and arrows of its seven items.
    pub(super) fn team_mates(&self) -> [usize; 3] {
        let count = |of: &dyn Fn(&Piece) -> bool| self.pieces.iter().filter(|p| of(p)).count();
        [
            count(&|p| p.slice.as_ref().is_some_and(|s| s.threshold > 0. && !s.sample("#Scale", 0.).is_empty())),
            count(&|p| p.label.is_some()),
            count(&|p| arrow_side(&p.items).is_some()),
        ]
    }

    /// How many plates and car pictures each board of Driver Offers has.
    /// Tabs, rating dots, track outlines and pictures of the two panes, and
    /// whether they have their camera.
    pub(super) fn panes(&self) -> ([[usize; 4]; 2], bool) {
        let count = |pane: usize, of: &dyn Fn(&Piece, &PanePiece) -> bool| {
            self.pieces.iter().filter(|p| p.pane.as_ref().is_some_and(|own| own.pane == pane && of(p, own))).count()
        };
        let picture = |p: &Piece| self.materials[p.material].texture("TDiffuseMap") == Some("basic_image.tga");
        let of = [0, 1].map(|pane| [
            count(pane, &|_, own| own.tab == Some(TabPart::Middle)),
            count(pane, &|_, own| own.dot.as_ref().is_some_and(|dot| dot.1 > 0)),
            count(pane, &|_, own| own.route.is_some()),
            count(pane, &|p, _| picture(p)),
        ]);
        (of, self.motions.iter().any(|m| m.camera.is_some()))
    }

    /// The pieces of the reputation's signs, and those a choice repaints.
    pub(super) fn signs(&self) -> [usize; 2] {
        let sign = |p: &&Piece| p.text.is_none() && p.items.iter().any(|item| item == "icon_rp");
        let repainted = |p: &&Piece| self.values[p.material][1] != self.values[p.material][2];
        [self.pieces.iter().filter(sign).count(), self.pieces.iter().filter(sign).filter(repainted).count()]
    }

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
    /// The same in the pane before the other.
    front: [Handle<Fe3dMaterial>; 3],
    /// It shows a picture of its item.
    picture: bool,
}

/// The page shown in the garage.
#[derive(Resource)]
pub(crate) struct Pages {
    wanted: Option<View>,
    drawn: Option<View>,
    /// The boards' motion and the tabs', and the pane the tabs have in front.
    board: Option<Play>,
    tabs: Option<Play>,
    tab: usize,
    leaving: bool,
    /// Its texts are new: the lines are to be set again.
    changed: bool,
    motions: Vec<Motion>,
    lines: Vec<TextLine>,
    shifts: Vec<Vec<f32>>,
    looks: Vec<Look>,
    /// The pictures by name, and the materials made with them.
    pictures: HashMap<String, Handle<Image>>,
    made: HashMap<(usize, usize, String), Handle<Fe3dMaterial>>,
    /// Where the choices and tabs stand in the window (0 to 1), and the pressed one.
    areas: Vec<(Pressed, Rect)>,
    pressed: Option<Pressed>,
}

impl Pages {
    pub(crate) fn show(&mut self, view: Option<View>) {
        if self.wanted != view {
            self.wanted = view;
        }
    }

    /// What was pressed since the last call.
    pub(crate) fn pointed(&mut self) -> Option<Pressed> {
        self.pressed.take()
    }

    /// The camera of the open choice, while its panes are out.
    pub(crate) fn camera(&self) -> Option<PageCamera> {
        let view = self.drawn.as_ref().filter(|v| v.open.is_some() && !self.leaving && self.tabs.is_some())?;
        self.motions.iter().find(|m| m.glyph == view.glyph)?.camera
    }
}

pub(super) fn install(app: &mut App, art: Art, textures: &HashMap<String, Handle<Image>>, reflection: &Handle<Image>) {
    let world = app.world_mut();
    let mut constants = art.lights.constants(None, None, 0.);
    constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
    let mut known: HashMap<(usize, bool, u32, bool, bool), usize> = HashMap::new();
    let mut looks: Vec<Look> = Vec::new();
    for piece in art.pieces {
        let source = &art.materials[piece.material];
        let texture = |slot| source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let solid = piece.text.is_some();
        let family = fe3d::family(&source.effect).expect("known front-end family");
        let look = *known.entry((piece.material, solid, piece.layer.to_bits(), piece.pane.is_some(), piece.body)).or_insert_with(|| {
            let mut assets = world.resource_mut::<Assets<Fe3dMaterial>>();
            let mut made = |bias: f32| {
                art.values[piece.material].map(|values| assets.add(Fe3dMaterial {
                    cull_back_faces: fe3d::one_sided(source) || piece.body,
                    two_sided: false,
                    solid,
                    sort_bias: piece.layer + bias,
                    reflection: reflection.clone(),
                    dirt: texture("TDirt1"),
                    pattern: texture("TPattern"),
                    diffuse: texture("TDiffuseMap"),
                    values,
                    constants,
                }))
            };
            let states = made(0.);
            looks.push(Look {
                picture: source.texture("TDiffuseMap") == Some("basic_image.tga"),
                front: if piece.pane.is_some() { made(IN_FRONT) } else { states.clone() },
                states,
            });
            looks.len() - 1
        });
        let mesh = world.resource_mut::<Assets<Mesh>>().add(fe3d::mesh(&piece.mesh, &piece.bounds, family));
        let mut material = looks[look].states[0].clone();
        if piece.slice.is_some() {
            // A slice has a colour of its own, and its shader no third light [D].
            let mut assets = world.resource_mut::<Assets<Fe3dMaterial>>();
            let mut own = assets.get(&material).expect("made above").clone();
            own.constants.d3col = Vec4::ZERO;
            material = assets.add(own);
        }
        world.spawn((
            Drawn {
                page: piece.page,
                mover: piece.mover,
                look,
                items: piece.items,
                key: piece.key,
                shape: piece.shape,
                line: piece.line,
                pane: piece.pane,
                slice: piece.slice,
                label: piece.label,
                text: piece.text,
                last: String::new(),
                bounds: piece.bounds,
                family,
            },
            crate::text_layers::TextLayer::Menu,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    app.insert_resource(Pages {
        wanted: None,
        drawn: None,
        board: None,
        tabs: None,
        tab: 0,
        leaving: false,
        changed: true,
        shifts: vec![Vec::new(); art.lines.len()],
        motions: art.motions,
        lines: art.lines,
        looks,
        pictures: textures.clone(),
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
    p.advance(now, covered.hides(crate::text_layers::TextLayer::Menu));
    p.areas.clear();
    let page = p.drawn.as_ref().and_then(|view| p.motions.iter().position(|m| m.glyph == view.glyph));
    let (Some(view), Some(page)) = (&p.drawn, page) else {
        for (_, _, mut shown, _, _) in &mut pieces {
            shown.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    if p.changed {
        p.changed = false;
        for (line, shifts) in p.lines.iter().zip(&mut p.shifts).filter(|(line, _)| line.page == page) {
            *shifts = line_shifts(line, |part| {
                let text = view.texts.get(&part.key).filter(|t| !t.is_empty())?;
                Some(osd_scene::text_span(&menu.fonts[&part.layout.font], text, &part.layout, &part.bounds))
            });
        }
    }
    let motion = &p.motions[page];
    let frame = p.board.as_ref().map_or(motion.default_frame, |play| play.frame(now));
    let tabs = p.tabs.as_ref().map(|play| play.frame(now));
    // Where each mover is on its page, and the pane before the other.
    let places: Vec<Mat4> = motion.movers.iter()
        .map(|mover| {
            let channels: Vec<_> = mover.channels.iter().collect();
            let frame = if mover.pane.is_some() { tabs.unwrap_or(frame) } else { frame };
            mover.base * Mat4::from_cols_array(&results_art::animated(&mover.saved, &channels, frame))
        })
        .collect();
    let front = motion.movers.iter().zip(&places)
        .filter_map(|(mover, place)| Some((mover.pane?, place.w_axis.z)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|pane| pane.0);
    // The tabs stand in a row, each as wide as its text.
    let mut widths = [0.; PANES.len()];
    for (piece, ..) in &pieces {
        if let (Some(PanePiece { pane, tab: Some(_), .. }), Some(layout), true) = (&piece.pane, &piece.text, piece.page == page)
            && let Some(text) = view.texts.get(&piece.key)
        {
            let [from, to] = osd_scene::text_span(&menu.fonts[&layout.font], text, layout, &piece.bounds);
            widths[*pane] = to - from;
        }
    }
    let mut label_widths = HashMap::new();
    for (piece, ..) in &pieces {
        if let (Some(label), Some(layout), true) = (&piece.label, &piece.text, piece.page == page)
            && let Some(text) = view.texts.get(&label.key)
        {
            let [from, to] = osd_scene::text_span(&menu.fonts[&layout.font], text, layout, &piece.bounds);
            label_widths.insert(label.key.clone(), [from, to]);
        }
    }
    let (choices, chosen) = view.choices.unwrap_or_default();
    for (mut piece, mut transform, mut visibility, mut mesh, mut material) in &mut pieces {
        let piece = &mut *piece;
        let look = &p.looks[piece.look];
        let text = view.texts.get(&piece.key).filter(|t| !t.is_empty());
        let picture = view.pictures.iter()
            .find(|(item, _)| look.picture && belongs(&piece.items, item))
            .and_then(|(_, name)| Some((name, p.pictures.get(name)?)));
        let visible = piece.page == page
            && !view.hidden.iter().any(|hidden| piece.items.contains(hidden))
            && (piece.text.is_none() || text.is_some())
            && (!look.picture || picture.is_some())
            && piece.pane.as_ref().is_none_or(|pane| {
                tabs.is_some()
                    && pane.dot.as_ref().is_none_or(|(stat, dot)| view.dots.get(stat).is_some_and(|shown| dot <= shown))
                    && pane.route.as_ref().is_none_or(|route| view.route.as_ref() == Some(route))
            });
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
        let mut shape = piece.shape * Mat4::from_translation(Vec3::X * shift.unwrap_or(0.));
        if let Some(PanePiece { pane, tab: Some(part), .. }) = &piece.pane {
            shape = tab_place(*part, *pane, &widths, &shape);
        }
        if let Some(label) = &piece.label {
            shape = label_place(label, label_widths.get(&label.key).copied().unwrap_or_default(), &piece.bounds, &shape);
        }
        let world = motion.mount * piece.mover.map_or(Mat4::IDENTITY, |m| places[m]) * shape;
        transform.set_if_neq(Transform::from_matrix(world));
        if let Some(slice) = &mut piece.slice {
            let wanted = view.slices.get(&slice.name).copied().unwrap_or(0.);
            if slice.to != wanted || slice.since.is_infinite() {
                (slice.from, slice.to, slice.since) = (slice.value(now), wanted, now);
            }
            if now <= slice.since + SLICE_SECONDS + 0.1 {
                let value = slice.value(now);
                mesh.0 = meshes.add(fe3d::mesh(&slice.shaped(value), &piece.bounds, piece.family));
                let colour = slice.sample("#DiffuseColour", value);
                if let (&[r, g, b, ..], Some(mut own)) = (colour.as_slice(), materials.get_mut(&material.0)) {
                    own.values.colour = Vec3::new(r, g, b).extend(own.values.colour.w);
                }
            }
            continue;
        }
        let choice = choices.iter().position(|choice| piece.items.iter().any(|item| item == choice));
        let state = match &piece.pane {
            Some(pane) => 1 + usize::from(pane.pane != view.tab),
            None => choice.map_or(0, |choice| 1 + usize::from(choice != chosen)),
        };
        let ahead = piece.pane.as_ref().is_some_and(|pane| Some(pane.pane) == front);
        let plain = if ahead { &look.front[state] } else { &look.states[state] };
        let wanted = match picture {
            Some((name, picture)) => p.made.entry((piece.look, state + 3 * usize::from(ahead), name.clone())).or_insert_with(|| {
                let plain = materials.get(plain).expect("made with the page").clone();
                materials.add(Fe3dMaterial { diffuse: picture.clone(), ..plain })
            }).clone(),
            None => plain.clone(),
        };
        if material.0 != wanted {
            material.0 = wanted;
        }
        let pressed = match (&piece.pane, choice) {
            (Some(PanePiece { pane, tab: Some(TabPart::Middle), .. }), _) => Some(Pressed::Tab(*pane)),
            (None, Some(choice)) if view.glyph == TEAM_MATES && arrow_side(&piece.items).is_some() => {
                arrow_side(&piece.items).map(|left| Pressed::Arrow(choice, left))
            }
            (None, Some(choice)) if piece.text.is_none() && ["pill", "pill_header", "pil_content"].iter().any(|own| belongs(&piece.items, own)) => {
                Some(Pressed::Choice(choice))
            }
            _ => None,
        };
        if let (Some(pressed), Some(viewer), false) = (pressed, &viewer, p.leaving)
            && let Some(area) = super::rankings::area(&piece.bounds, world, viewer)
        {
            p.areas.push((pressed, area));
        }
    }
}

/// The side of an arrow (`component/options_arrow=left`) a piece belongs to.
fn arrow_side(items: &[String]) -> Option<bool> {
    let side = |name: &str| items.iter().any(|item| item == name);
    match (side("left") || side("pill_left"), side("right") || side("pill_right")) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

/// A part of a chart's label: the plate is as wide as the text, and its
/// middle stands on the magnet. `shape` is the part's place in the file.
fn label_place(label: &Label, [from, to]: [f32; 2], bounds: &[f32; 6], shape: &Mat4) -> Mat4 {
    /// The text box of the file, the plate's height and the text's line below its top.
    const TEXT: f32 = 2.8;
    const HEIGHT: f32 = 1.79;
    const LINE: f32 = 1.47;
    let placed = shape.w_axis.truncate();
    let width = to - from;
    let left = label.middle.x - width / 2.;
    let top = label.middle.y + HEIGHT / 2.;
    match label.part {
        TabPart::Middle => {
            Mat4::from_translation(Vec3::new(left, top, placed.z)) * Mat4::from_scale(Vec3::new(width / TEXT, 1., 1.))
        }
        TabPart::End => Mat4::from_translation(Vec3::new(left + width, top, placed.z)),
        // The left end, and the text, whose box stands on its line.
        TabPart::Fixed if bounds[0] < 0. => Mat4::from_translation(Vec3::new(left, top, placed.z)),
        TabPart::Fixed => Mat4::from_translation(Vec3::new(left - from, top - LINE, placed.z)),
    }
}

/// A tab's part in its pane: the ends of the row and the middle's width
/// follow the texts. The file's own text box is `TAB_TEXT` wide.
fn tab_place(part: TabPart, pane: usize, widths: &[f32], shape: &Mat4) -> Mat4 {
    const TAB_TEXT: f32 = 0.49;
    const TAB_ENDS: f32 = 0.78;
    let before: f32 = widths[..pane].iter().map(|width| width + TAB_ENDS + TAB_SPACING).sum();
    let wider = widths[pane] - TAB_TEXT;
    let at = before + if part == TabPart::End { wider } else { 0. };
    let placed = Mat4::from_translation(Vec3::X * at) * *shape;
    match part {
        TabPart::Middle => placed * Mat4::from_scale(Vec3::new(widths[pane] / TAB_TEXT, 1., 1.)),
        _ => placed,
    }
}

impl Pages {
    /// Follows the wanted page: slides in and out, opens a choice, turns its
    /// panes.
    fn advance(&mut self, now: f32, covers: bool) {
        let p = self;
        let motion = |motions: &[Motion], view: &View| motions.iter().position(|m| m.glyph == view.glyph);
        if covers {
            p.drawn = None;
        } else if let Some(drawn) = &p.drawn
            && let Some(motion) = motion(&p.motions, drawn).map(|m| &p.motions[m])
            && !p.leaving
        {
            let play = |play: &mut Option<Play>, name: &str| follow(play, &motion.events, name, motion.default_frame, now);
            let close = |tabs: &mut Option<Play>| if let (Some(_), Some((events, rest))) = (&tabs, &motion.tabs) {
                follow(tabs, events, "close", *rest, now);
            };
            match p.wanted.as_ref().filter(|w| (w.glyph, w.page) == (drawn.glyph, drawn.page)) {
                None => {
                    match drawn.open {
                        Some(open) => play(&mut p.board, &format!("pill_{}_out", open + 1)),
                        None => play(&mut p.board, match &drawn.event {
                            None => EXITS[0],
                            Some(event) if event.starts_with("first_enter") => "first_exit",
                            Some(_) => EXITS[1],
                        }),
                    }
                    close(&mut p.tabs);
                    p.leaving = true;
                }
                Some(wanted) if wanted != drawn => {
                    match (drawn.open, wanted.open) {
                        (None, Some(open)) => play(&mut p.board, &format!("pill_{}", open + 1)),
                        (Some(open), None) => {
                            play(&mut p.board, &format!("pill_{}_back", open + 1));
                            close(&mut p.tabs);
                        }
                        _ => {}
                    }
                    if let Some(event) = wanted.event.as_ref().filter(|event| drawn.event.as_ref() != Some(event)) {
                        play(&mut p.board, event);
                    }
                    p.drawn = Some(wanted.clone());
                    p.changed = true;
                }
                Some(_) => {}
            }
        }
        let still = |play: &Option<Play>| play.as_ref().is_some_and(|play| !play.done(now));
        if p.drawn.is_none() || p.leaving && !still(&p.board) {
            p.leaving = false;
            p.drawn = if covers { None } else { p.wanted.clone() };
            p.changed = true;
            (p.board, p.tabs, p.tab) = (None, None, 0);
            if let Some(view) = &p.drawn
                && let Some(m) = motion(&p.motions, view)
            {
                // A page with steps comes in on the step it is at.
                let step = view.event.as_ref().map(|event| match event.starts_with("first_enter") {
                    true => event.clone(),
                    false => "enter".to_owned(),
                });
                let name = view.open.map(|open| format!("pill_{}_in", open + 1)).or(step).unwrap_or("enter".to_owned());
                follow(&mut p.board, &p.motions[m].events, &name, p.motions[m].default_frame, now);
            }
        }
        // The panes come once the board is up, and turn one after another.
        if let Some(view) = &p.drawn
            && let Some((events, rest)) = motion(&p.motions, view).and_then(|m| p.motions[m].tabs.as_ref())
            && !p.leaving
            && !still(&p.board)
            && !still(&p.tabs)
        {
            match (view.open, &p.tabs) {
                (Some(_), None) => {
                    follow(&mut p.tabs, events, "open", *rest, now);
                    p.tab = 0;
                }
                (Some(_), Some(_)) if p.tab != view.tab => {
                    follow(&mut p.tabs, events, if view.tab > p.tab { "next" } else { "previous" }, *rest, now);
                    p.tab = view.tab;
                }
                (None, Some(_)) => p.tabs = None,
                _ => {}
            }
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
        && let Some((pressed, _)) = pages.areas.iter().find(|(_, area)| area.contains(at))
    {
        pages.pressed = Some(*pressed);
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
    fn a_tab_is_as_wide_as_its_text_and_stands_after_the_one_before() {
        let widths = [3., 2.];
        let at = |part, pane| tab_place(part, pane, &widths, &Mat4::from_translation(Vec3::new(0.39, 0., 0.)));
        // The middle, 0.49 wide in the file, spans the text.
        let middle = at(TabPart::Middle, 0);
        assert!((middle.transform_point3(Vec3::X * 0.49).x - 3.39).abs() < 1e-5);
        // The second starts a gap after the first one's end.
        assert!((at(TabPart::Fixed, 1).w_axis.x - (0.39 + 3. + 0.78 + 0.2)).abs() < 1e-5);
        assert!((at(TabPart::End, 1).w_axis.x - at(TabPart::Fixed, 1).w_axis.x - (2. - 0.49)).abs() < 1e-5);
    }

    #[test]
    fn an_item_is_found_by_its_path() {
        let items = ["flag", "pill_result_2"].map(str::to_owned);
        assert!(belongs(&items, "flag") && belongs(&items, "pill_result_2/flag"));
        assert!(!belongs(&items, "pill_result_1/flag"));
        assert_eq!(arrow_side(&["null".to_owned(), "pill_left".to_owned()]), Some(true));
        assert_eq!(arrow_side(&items), None);
    }

    /// The plate's middle stands on the magnet and is as wide as the text.
    #[test]
    fn a_label_stands_with_its_middle_on_its_magnet() {
        let label = |part| Label { key: String::new(), middle: Vec3::new(-6., 8., 1.), part };
        let place = |part, bounds: f32| {
            label_place(&label(part), [0., 5.6], &[bounds, 0., 0., 0., 0., 0.], &Mat4::from_translation(Vec3::Z))
        };
        let middle = place(TabPart::Middle, 0.);
        assert!(middle.transform_point3(Vec3::ZERO).abs_diff_eq(Vec3::new(-8.8, 8.895, 1.), 1e-4));
        assert!(middle.transform_point3(Vec3::X * 2.8).abs_diff_eq(Vec3::new(-3.2, 8.895, 1.), 1e-4));
        assert!((place(TabPart::End, 0.).w_axis.x + 3.2).abs() < 1e-4);
        assert!((place(TabPart::Fixed, -0.35).w_axis.x + 8.8).abs() < 1e-4);
    }

    #[test]
    fn a_dot_knows_its_number_and_its_item() {
        let dots = ["component/car_stats=rating", "driver_offers_car_info_pill", "object/driver_offers_car_info_pill=stat_4", "tabs/driver_offers_car_detail=pane_1"];
        let of = |name| dot(&[&["null=dot", name], &dots[..]].concat());
        assert_eq!(of("{+2}component/stats_dot=07"), Some(("stat_4".into(), 7)));
        assert_eq!(of("{+1}null=stats_bg"), Some(("stat_4".into(), 0)));
        assert_eq!(dot(&dots[1..]), None);
    }

    /// A slab has a back that would lie over its front; a sheet has none.
    #[test]
    fn a_slab_is_a_body_and_a_sheet_is_not() {
        let positions = [0., -1.].iter().flat_map(|&z| [[0., 0., z], [4., 0., z], [4., 2., z], [0., 2., z]]).collect();
        let mut mesh = osd::Mesh { positions, indices: vec![0, 1, 2, 0, 2, 3], ..Default::default() };
        assert!(!is_body(&mesh));
        mesh.indices.extend([4, 6, 5, 4, 7, 6]);
        assert!(is_body(&mesh));
        // A frame: its rim in front is a strip, its wall behind is whole.
        mesh.indices.drain(..6);
        mesh.positions.push([4., 0.2, 0.]);
        mesh.indices.extend([0, 1, 8]);
        assert!(is_body(&mesh));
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
