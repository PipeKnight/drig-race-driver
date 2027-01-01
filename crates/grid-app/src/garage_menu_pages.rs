//! Career pages drawn with the original's own glyphs in the garage: a page is
//! some sliding nodes with texts and pictures, and the career's screen says
//! what each named item shows (`ScreenSeasonInfo` with the glyph
//! `end_of_season`, `ScreenDriverOffersMain` with `driver_offers` [D
//! `system/states.bin`]).

use bevy::prelude::*;
use grid_formats::{osd, osd_glyph, pssg};
use std::{collections::HashMap, path::Path};

use super::{Menu, MenuResult, PlatePart, PlateText, pack_plate};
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
/// The used cars of one model, and a car's own auction.
pub(crate) const EBAY_BUY: &str = "ebay_buy_car";
pub(crate) const EBAY_SELL: &str = "ebay_sell_car";
/// The cars and the settings to choose from there.
pub(crate) const EBAY_CARS: [&str; 3] = ["1", "2", "3"];
pub(crate) const EBAY_TERMS: [&str; 3] = ["duration", "start_price", "buy_now_price"];
/// Their pictures: the car in the team's paint (`..._350_user`), what is
/// behind it, and the two signs [D].
pub(crate) const EBAY_CAR: &str = "car_free_race_";
pub(crate) const EBAY_GROUND: &str = "car_ebay_bg_bg_0";
pub(crate) const EBAY_SIGNS: [&str; 2] = ["ebay_logo_ebay", "buy_it_now_logo"];
/// Race Options and Driver Assists, in GRID World's zone and, for an event of
/// one's own, where the cars are.
pub(crate) const OPTIONS: [&str; 2] = ["pre_event_options", "pre_event_options@cars"];
pub(crate) const AIDS: [&str; 2] = ["options_driver_aids", "options_driver_aids@cars"];
/// Their rows from the top; a page hides those it does not have.
pub(crate) const OPTION_ROWS: [&str; 7] = ["difficulty", "gridpos", "realisticdam", "promode", "headcam", "driveraids", "race"];
pub(crate) const AID_ROWS: [&str; 4] = ["traction", "gearbox", "brake", "steering"];
const ALL: [&str; 9] = [SEASON, OFFERS, TEAM_MATES, EBAY_BUY, EBAY_SELL, OPTIONS[0], OPTIONS[1], AIDS[0], AIDS[1]];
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

/// The zone a page stands in: the eBay pages where the cars are.
fn zone(glyph: &str) -> u8 {
    if matches!(glyph, EBAY_BUY | EBAY_SELL) || glyph.ends_with("@cars") { crate::career_cards::ZONE } else { ZONE }
}

/// The glyph a page is drawn with.
fn file(glyph: &str) -> &str {
    glyph.split_once('@').map_or(glyph, |(file, _)| file)
}

/// A page of rows with values.
fn has_rows(glyph: &str) -> bool {
    OPTIONS.contains(&glyph) || AIDS.contains(&glyph)
}
/// How a page leaves: Team Mate has two ways of its own (0x509FE0) [D].
/// The looks of a piece: at rest, of the chosen item, of the others, and an
/// arrow's at its end on either.
const STATES: usize = 5;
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
    /// An item that is always lit as the chosen one.
    pub lit: Option<&'static str>,
    /// The arrows with nothing behind them, by item and whether the left one:
    /// they are pale.
    pub ends: Vec<(&'static str, bool)>,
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
        // A car stands before its ground.
        false if names.iter().any(|n| n.starts_with("library/car_free_race=")) => 2.7,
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

/// The same on a page of rows: the arrows and the sign of the reputation lie
/// on the plates.
fn row_layer(names: &[&str], text: bool) -> f32 {
    let on_plate = |n: &&str| n.starts_with("component/options_arrow=") || n.starts_with("component/rep_icon=");
    match text {
        true => 3.,
        false if names.iter().any(on_plate) => 2.5,
        false => 1.,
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
        .filter(|id| {
            [OFFER_CARS, LOGOS, EBAY_GROUND].iter().any(|kind| id.starts_with(kind.as_bytes()))
                || id.starts_with(EBAY_CAR.as_bytes()) && !id.ends_with(b"_hero")
                || [ROUTE_GRID, EBAY_SIGNS[0], EBAY_SIGNS[1]].iter().any(|name| *id == name.as_bytes())
        })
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
    /// How far it moves when its item is chosen, and in what time.
    step: Option<(Vec3, f32)>,
    /// The row of texts it stands in.
    line: Option<usize>,
    plate: Option<PlatePiece>,
    /// The row it closes up with (`Motion::slots`).
    slot: Option<usize>,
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

/// A piece of a [`Plate`], with the key of its own text or sign there.
#[derive(Clone, Debug)]
struct PlatePiece {
    plate: usize,
    part: PlatePart,
    key: Option<String>,
}

/// A plate as wide as its texts under the rows (`race_options_info`,
/// `race_options_rep`): the Flashbacks, the reputation at stake, the prize.
#[derive(Clone, Debug)]
struct Plate {
    page: usize,
    item: String,
    /// The `stacker_right` it shares with others.
    stack: Option<usize>,
    /// From where to where it reaches on its page in the file.
    span: [f32; 2],
    /// Its texts from the right, and their width in the file.
    texts: Vec<PlateText>,
    width: f32,
}

/// How far the plates of one stack move, from the right: each has its place
/// in the file and how much narrower it is now, `None` when it is hidden.
/// The first one shown takes the right end, the next keep their gaps.
fn stack_plates(plates: &[([f32; 2], Option<f32>)]) -> Vec<f32> {
    let mut right = plates.first().map_or(0., |plate| plate.0[1]);
    plates.iter().enumerate().map(|(i, &(span, narrower))| {
        let Some(narrower) = narrower else { return 0. };
        let shift = right - span[1];
        let gap = plates.get(i + 1).map_or(0., |next| span[0] - next.0[1]);
        right = span[0] + shift + narrower - gap;
        shift
    }).collect()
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
    /// `None` for a sign after the texts: it is as wide as it is.
    layout: Option<osd::TextLayout>,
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
    /// The rows in a `stacker_top`, from the top, with their places.
    slots: Vec<(String, Vec3)>,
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
    plates: Vec<Plate>,
    pub(super) materials: Vec<osd::Material>,
    /// The values at rest, of the chosen item and of the others, then of an
    /// arrow at its end on the chosen item and on the others.
    values: Vec<[fe3d::Values; STATES]>,
    /// The light of [`ZONE`] and of the cars' zone.
    lights: [fe3d::Lights; 2],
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
        plates: Vec::new(),
        materials: Vec::new(),
        values: Vec::new(),
        lights: {
            let light = |zone: u8| fe3d::Lights::read(params, room.1, Some(&format!("zone_{zone:02}"))).ok_or("no garage lighting group");
            [light(ZONE)?, light(zone(EBAY_BUY))?]
        },
    };
    let mut known = HashMap::new();
    let mut own_animations: HashMap<(usize, usize), Vec<osd::Animation>> = HashMap::new();
    for glyph in ALL {
        let (home, root) = both.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&format!("{}_root", file(glyph)))?)))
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
        let mount = super::mount(both[0], room.0, zone(glyph), file(glyph), common)?;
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
            slots: Vec::new(),
        });
        let expand = |rests: &Rests| {
            osd_glyph::expand_with(&both, home, root, &Mat4::IDENTITY.to_cols_array(), &|s, i| {
                if s == home && moving.iter().any(|m| m.0 == i) {
                    return Mat4::IDENTITY.to_cols_array();
                }
                rests.get(&(s, i)).copied().unwrap_or(both[s].nodes[i].local)
            })
        };
        let placed = expand(&rests(scenes, home, root, None)?.0);
        // Where the same parts stand in a chosen item.
        let (chosen, seconds) = rests(scenes, home, root, Some("activate"))?;
        let chosen_placed = expand(&chosen);
        let node = |i: usize| &both[placed[i].scene].nodes[placed[i].node];
        let up = |i: usize| std::iter::successors(Some(i), |&i| placed[i].parent);
        let mut stacks: HashMap<usize, usize> = HashMap::new();
        let mut plates: HashMap<usize, usize> = HashMap::new();
        let mut slots: Vec<(String, Vec3)> = placed.iter().enumerate()
            .filter(|(i, p)| node(*i).name().starts_with("gadget/") && p.parent.is_some_and(|q| node(q).name().starts_with("stacker_top=")))
            .map(|(i, p)| (item(node(i).name()).to_owned(), Mat4::from_cols_array(&p.world).w_axis.truncate()))
            .collect();
        slots.sort_by(|a, b| b.1.y.total_cmp(&a.1.y));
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
                        layout: Some(layout.clone()),
                        bounds: node_here.bounds,
                    });
                    line = Some(at);
                }
            } else if glyph == EBAY_SELL
                && let Some((part, stack)) = up(index).find_map(|i| Some((i, placed[i].parent.filter(|&q| node(q).name().starts_with("stacker_left="))?)))
            {
                // The sign of Buy It Now follows the words before it.
                let at = *stacks.entry(stack).or_insert_with(|| {
                    art.lines.push(TextLine { page, centred: false, parts: Vec::new() });
                    art.lines.len() - 1
                });
                art.lines[at].parts.push(LinePart { key: key.clone(), x: node(part).local[12], layout: None, bounds: node_here.bounds });
                line = Some(at);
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
                states = animations.iter().find_map(|a| {
                    let [chosen, other] = results_art::animation_values(a, &source.id, base)?;
                    // The arrow's events at the end of a range (0x495900) [D].
                    let end = |event, state| results_art::values_after(a, &source.id, base, event).unwrap_or(state);
                    Some([chosen, other, end("active_disable", chosen), end("disable", other)])
                });
                if states.is_some() {
                    // The sign of the reputation keeps its light ring on the
                    // chosen board; only the points beside it turn dark [M].
                    if both[scene].nodes[top].name() == REPUTATION_SIGN {
                        states = states.map(|[_, other, ..]| [other; STATES - 1]);
                    }
                    break;
                }
            }
            let [chosen, other, chosen_end, other_end] = states.unwrap_or([base; STATES - 1]);
            let changes = states.map(|states| states.map(|v| [v.colour, v.a].map(|v| v.to_array().map(f32::to_bits))));
            let material = *known.entry((p.scene, render.material, changes)).or_insert_with(|| {
                art.materials.push(source.clone());
                art.values.push([base, chosen, other, chosen_end, other_end]);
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
            let plate = up(index)
                .find(|&i| ["object/race_options_info=", "object/race_options_rep="].iter().any(|kind| node(i).name().starts_with(kind)))
                .map(|at| {
                    let own = *plates.entry(at).or_insert_with(|| {
                        art.plates.push(Plate {
                            page,
                            item: item(node(at).name()).to_owned(),
                            stack: placed[at].parent.filter(|&q| node(q).name().starts_with("stacker_right=")),
                            span: [f32::MAX, f32::MIN],
                            texts: Vec::new(),
                            width: 0.,
                        });
                        art.plates.len() - 1
                    });
                    let plate = &mut art.plates[own];
                    let world = Mat4::from_cols_array(&p.world);
                    for x in [node_here.bounds[0], node_here.bounds[3]] {
                        let x = world.transform_point3(Vec3::X * x).x;
                        plate.span = [plate.span[0].min(x), plate.span[1].max(x)];
                    }
                    // The reputation's sign is in the row of texts as one.
                    let sign = up(index).find(|&i| node(i).name().starts_with("component/rep_icon="));
                    let text = match (&node_here.text, sign) {
                        (Some(layout), _) => Some(PlateText { key: key.clone(), x: node_here.local[12], layout: Some(layout.clone()), bounds: node_here.bounds }),
                        (None, Some(sign)) => Some(PlateText { key: "sign".into(), x: node(sign).local[12], layout: None, bounds: node_here.bounds }),
                        _ => None,
                    };
                    let part = if text.is_some() { PlatePart::Text } else { PlatePart::of(node_here.name(), &node_here.bounds) };
                    if let PlatePart::Middle(width) = part {
                        plate.width = width;
                    }
                    let own_key = text.as_ref().map(|text| text.key.clone());
                    if let Some(text) = text {
                        match plate.texts.iter_mut().find(|known| known.key == text.key) {
                            Some(known) => {
                                known.bounds[0] = known.bounds[0].min(text.bounds[0]);
                                known.bounds[3] = known.bounds[3].max(text.bounds[3]);
                            }
                            None => plate.texts.push(text),
                        }
                    }
                    PlatePiece { plate: own, part, key: own_key }
                });
            // What stands below the rows goes with the last of them.
            let slot = slots.iter().position(|(row, _)| names.iter().any(|n| n.starts_with("gadget/") && item(n) == row))
                .or_else(|| plate.as_ref().and_then(|_| slots.len().checked_sub(1)));
            art.pieces.push(Piece {
                page,
                plate,
                slot,
                mover: up(index).find_map(|i| {
                    moving.iter().position(|m| (home, m.0) == (placed[i].scene, placed[i].node))
                }),
                layer: match pane {
                    Some(_) => pane_layer(&names, node_here.text.is_some()),
                    None if has_rows(glyph) => row_layer(&names, node_here.text.is_some()),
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
                step: {
                    let [from, to] = [p, &chosen_placed[index]].map(|p| Mat4::from_cols_array(&p.world).w_axis.truncate());
                    // The panes turn as a whole.
                    (pane.is_none() && from.distance(to) > 1e-4).then_some((to - from, seconds))
                },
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
        art.motions[page].slots = slots;
    }
    for plate in &mut art.plates {
        plate.texts.sort_by(|a, b| b.x.total_cmp(&a.x));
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

/// The local place of a node, by its scene and its number there.
type Rests = HashMap<(usize, usize), [f32; 16]>;

/// The places of the parts' nodes: a glyph used in a page rests on its
/// animations' default frame, not on the place saved in the node [D]. After
/// `event` those that have it stand on its last frame; also its longest time.
fn rests(
    scenes: [(&osd::Scene<'_>, &pssg::Tree<'_>); 2],
    home: usize,
    root: usize,
    event: Option<&str>,
) -> MenuResult<(Rests, f32)> {
    let mut known = HashMap::new();
    let mut places = HashMap::new();
    let mut seconds = 0_f32;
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
                let rest = animation.default_frame;
                let event = event.and_then(|name| animation.event(name));
                seconds = event.map_or(seconds, |event| seconds.max(event.seconds(rest)));
                local = results_art::animated(&local, &channels, event.map_or(rest, |event| event.at(rest, f32::MAX).0));
            }
        }
        places.insert((part.scene, part.node), local);
    }
    Ok((places, seconds))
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
    step: Option<(Vec3, f32)>,
    /// How much of the step it stood in at a time, and whether it is chosen.
    stood: (f32, f32, bool),
    line: Option<usize>,
    plate: Option<PlatePiece>,
    slot: Option<usize>,
    pane: Option<PanePiece>,
    slice: Option<Slice>,
    label: Option<Label>,
    text: Option<osd::TextLayout>,
    last: String,
    bounds: [f32; 6],
    family: u32,
}

/// A page of rows as a test counts it: its glyph, rows and pieces of arrows,
/// and of each plate its item, its texts and whether it has its ends.
#[cfg(test)]
pub(super) type RowPage = (&'static str, usize, usize, Vec<(String, usize, bool)>);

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

    /// Per page of rows: its rows, arrows' pieces, plates and their texts.
    pub(super) fn row_pages(&self) -> Vec<RowPage> {
        self.motions.iter().enumerate().filter(|(_, m)| has_rows(m.glyph)).map(|(page, m)| {
            let rows = self.pieces.iter().filter(|p| p.page == page && p.key.ends_with("/header")).count();
            let arrows = self.pieces.iter().filter(|p| p.page == page && arrow_side(&p.items).is_some() && p.plate.is_none()).count();
            let plates = self.plates.iter().filter(|p| p.page == page)
                .map(|p| (p.item.clone(), p.texts.len(), p.width > 10. && p.span[0] < p.span[1] - p.width)).collect();
            (m.glyph, rows, arrows, plates)
        }).collect()
    }

    /// The arrows of eBay's three terms, and how light their signs are in
    /// each of the five looks.
    pub(super) fn sale_arrows(&self) -> (usize, Vec<[f32; STATES]>) {
        let arrow = |p: &&Piece| arrow_side(&p.items).is_some() && p.items.iter().any(|item| EBAY_TERMS.contains(&item.as_str()));
        let mut light: Vec<_> = self.pieces.iter().filter(arrow).map(|p| self.values[p.material].map(|v| v.colour.w))
            .filter(|light| light[1] != light[3]).collect();
        light.dedup();
        (self.pieces.iter().filter(arrow).count(), light)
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

    /// The pieces of the reputation's signs on the boards, and those a choice repaints.
    pub(super) fn signs(&self) -> [usize; 2] {
        let sign = |p: &&Piece| p.text.is_none() && p.plate.is_none() && p.items.iter().any(|item| item == "icon_rp");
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
    states: [Handle<Fe3dMaterial>; STATES],
    /// The same in the pane before the other.
    front: [Handle<Fe3dMaterial>; STATES],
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
    plates: Vec<Plate>,
    /// Where the texts of each plate stand, how wide it is and how far it
    /// moves in its stack.
    fits: Vec<(Vec<f32>, f32, f32)>,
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
    let constants = art.lights.map(|lights| {
        let mut constants = lights.constants(None, None, 0.);
        constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
        constants
    });
    let mut known: HashMap<(usize, bool, u32, bool, bool, usize), usize> = HashMap::new();
    let mut looks: Vec<Look> = Vec::new();
    for piece in art.pieces {
        let source = &art.materials[piece.material];
        let texture = |slot| source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let solid = piece.text.is_some();
        let family = fe3d::family(&source.effect).expect("known front-end family");
        let place = usize::from(zone(art.motions[piece.page].glyph) != ZONE);
        let look = *known.entry((piece.material, solid, piece.layer.to_bits(), piece.pane.is_some(), piece.body, place)).or_insert_with(|| {
            let mut assets = world.resource_mut::<Assets<Fe3dMaterial>>();
            // States that look the same share a material.
            let mut made = |bias: f32| {
                let mut known: Vec<(fe3d::Values, Handle<Fe3dMaterial>)> = Vec::new();
                art.values[piece.material].map(|values| {
                    if let Some((_, same)) = known.iter().find(|(own, _)| *own == values) {
                        return same.clone();
                    }
                    known.push((values, assets.add(Fe3dMaterial {
                        shadow: Handle::default(),
                    cull_back_faces: fe3d::one_sided(source) || piece.body,
                    two_sided: false,
                    solid,
                    sort_bias: piece.layer + bias,
                    reflection: reflection.clone(),
                    dirt: texture("TDirt1"),
                    pattern: texture("TPattern"),
                    diffuse: texture("TDiffuseMap"),
                    values,
                    constants: constants[place],
                    })));
                    known.last().expect("just made").1.clone()
                })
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
                step: piece.step,
                stood: (0., f32::NEG_INFINITY, false),
                line: piece.line,
                plate: piece.plate,
                slot: piece.slot,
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
        fits: vec![(Vec::new(), 0., 0.); art.plates.len()],
        plates: art.plates,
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
                let Some(layout) = &part.layout else { return Some([part.bounds[0], part.bounds[3]]) };
                let text = view.texts.get(&part.key).filter(|t| !t.is_empty())?;
                Some(osd_scene::text_span(&menu.fonts[&layout.font], text, layout, &part.bounds))
            });
        }
        for (plate, fit) in p.plates.iter().zip(&mut p.fits).filter(|(plate, _)| plate.page == page) {
            let (shifts, width) = pack_plate(&plate.texts, |part| {
                let layout = part.layout.as_ref()?;
                let text = view.texts.get(&part.key).map_or("", String::as_str);
                Some(osd_scene::text_span(&menu.fonts[&layout.font], text, layout, &part.bounds))
            });
            *fit = (shifts, width, 0.);
        }
        let mut stacks: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, plate) in p.plates.iter().enumerate().filter(|(_, plate)| plate.page == page) {
            if let Some(stack) = plate.stack {
                stacks.entry(stack).or_default().push(i);
            }
        }
        for mut stack in stacks.into_values() {
            stack.sort_by(|&a, &b| p.plates[b].span[1].total_cmp(&p.plates[a].span[1]));
            let places: Vec<_> = stack.iter().map(|&i| {
                let plate = &p.plates[i];
                (plate.span, (!view.hidden.contains(&plate.item)).then(|| plate.width - p.fits[i].1))
            }).collect();
            for (i, shift) in stack.into_iter().zip(stack_plates(&places)) {
                p.fits[i].2 = shift;
            }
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
    let rows: Vec<&str> = motion.slots.iter().map(|row| row.0.as_str()).filter(|row| !view.hidden.iter().any(|hidden| hidden == row)).collect();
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
        if let Some(PlatePiece { plate, part, key }) = &piece.plate {
            let (shifts, width, aside) = &p.fits[*plate];
            let plate = &p.plates[*plate];
            let own = key.as_ref().and_then(|key| plate.texts.iter().position(|text| text.key == *key));
            let shift = aside + own.and_then(|at| shifts.get(at)).unwrap_or(&0.);
            shape *= Mat4::from_translation(Vec3::X * shift) * part.fitted(*width, plate.width);
        }
        if let Some(slot) = piece.slot {
            shape = Mat4::from_translation(super::closed_up(&motion.slots, &rows, &motion.slots[slot].0)) * shape;
        }
        let choice = choices.iter().position(|choice| piece.items.iter().any(|item| item == choice));
        let state = match &piece.pane {
            Some(pane) => 1 + usize::from(pane.pane != view.tab),
            None if view.lit.is_some_and(|lit| piece.items.iter().any(|item| item == lit)) => 1,
            None => choice.map_or(0, |choice| 1 + usize::from(choice != chosen)),
        };
        let end = arrow_side(&piece.items).zip(choice).is_some_and(|(left, choice)| view.ends.contains(&(choices[choice], left)));
        let look_state = if end { state + 2 } else { state };
        if let Some((step, seconds)) = piece.step {
            let (from, since, was) = piece.stood;
            let share = stands(piece.stood, seconds, now);
            if was != (state == 1) {
                // A page that has just come opens with its choice made.
                let from = if since.is_infinite() { f32::from(state == 1) } else { share };
                piece.stood = (from, now, state == 1);
            } else if since.is_infinite() {
                piece.stood = (from, now, was);
            }
            // The step is in the glyph's own space, the shifts of a text in its box.
            shape = Mat4::from_translation(step * stands(piece.stood, seconds, now)) * shape;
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
        let ahead = piece.pane.as_ref().is_some_and(|pane| Some(pane.pane) == front);
        let plain = if ahead { &look.front[look_state] } else { &look.states[look_state] };
        let wanted = match picture {
            Some((name, picture)) => p.made.entry((piece.look, look_state + STATES * usize::from(ahead), name.clone())).or_insert_with(|| {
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
            (None, Some(choice)) if (matches!(view.glyph, TEAM_MATES | EBAY_SELL) || has_rows(view.glyph)) && arrow_side(&piece.items).is_some() => {
                arrow_side(&piece.items).map(|left| Pressed::Arrow(choice, left))
            }
            (None, Some(choice)) if piece.text.is_none() && ["pill", "pill_header", "pil_content", "pill_content"].iter().any(|own| belongs(&piece.items, own)) => {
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

/// How much of its step a piece stands in at `now`: from the share it had at
/// a time to the whole of a chosen item, or to none.
fn stands((from, since, chosen): (f32, f32, bool), seconds: f32, now: f32) -> f32 {
    let u = if seconds > 0. { ((now - since) / seconds).clamp(0., 1.) } else { 1. };
    from + (f32::from(chosen) - from) * u * u * (3. - 2. * u)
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
    fn a_plate_takes_the_place_of_a_hidden_one_beside_it() {
        // The reputation at the right end, the Flashbacks 0.4 before it.
        let [rep, flash] = [[-12.9, 0.], [-50., -13.3]];
        let near = |a: Vec<f32>, b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        assert!(near(stack_plates(&[(rep, Some(0.)), (flash, Some(0.))]), [0., 0.]));
        // Four units narrower: the next follows.
        assert!(near(stack_plates(&[(rep, Some(4.)), (flash, Some(10.))]), [0., 4.]));
        assert!(near(stack_plates(&[(rep, None), (flash, Some(10.))]), [0., 13.3]));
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
        let part = |key: &str, x, width| LinePart { key: key.into(), x, layout: Some(layout.clone()), bounds: [0., 0., 0., width, 1., 0.] };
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
