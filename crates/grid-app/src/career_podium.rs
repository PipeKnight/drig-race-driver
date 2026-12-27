//! The career podium (`screen/career_podium` of the garage packages): a glass
//! case a licence with the events in it, and the scenes that open one
//! (docs/GARAGE_WORLD.md "The podium").
//!
//! The glyphs are grafted together as on every front-end screen; every glyph
//! instance has its own clocks, one an animation of its bank. What the boxes
//! hold comes from `grid_tools::career::podium`. The garage's camera plays the
//! box's own event ([`GarageCamera::present_box`]); here the box follows it.
use std::{
    collections::{BTreeSet, HashMap, hash_map::Entry},
    error::Error,
    ops::Range,
    path::Path,
};

use bevy::{asset::RenderAssetUsages, prelude::*};
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};
use grid_tools::career::podium::{Label, PodiumBox, Slate};
use grid_tools::career::{Career, Catalogue, Region};

use crate::{
    fe_world, fe3d,
    garage_world::{DATABASE, GarageCamera, GarageCameraUpdate, Pan, TRACK_SCALE},
    osd_scene,
    pause_menu::Labels,
    results_art,
};

const PERSISTENT: &str = "frontend/fePersistentDatabase.pssg";
const PICTURES: [&str; 2] = ["frontend/b_garage.pssg", "frontend/b_persistent.pssg"];
const ROOT: &str = "screen/career_podium=career_podium";
/// The zone the podium stands in; its lights.
const ZONE: &str = "zone_21";
/// How far apart two of the front end's draw layers (`{16}…`) are sorted: more
/// than any two pieces of the garage stand apart.
const LAYER: f32 = 1000.;

type Loaded<T> = Result<T, Box<dyn Error>>;

/// One playing animation of a glyph instance.
struct Track {
    clip: usize,
    frame: f32,
    play: Option<(osd::Event, f32, f32)>,
}

/// A node of the grafted podium.
struct Joint {
    /// The name behind the `=`.
    name: String,
    /// The glyph the node instances, if it does.
    glyph: String,
    local: [f32; 16],
    parent: Option<usize>,
    /// The glyph instance the node belongs to.
    owner: usize,
    /// Its transform channels: the owner's track and the channel.
    moves: Vec<(usize, usize)>,
    /// The tracks of the glyph it instances.
    tracks: Range<usize>,
    layer: i32,
}

/// A fade of a glyph instance (`parameters` with a style of `W0`).
#[derive(Clone, Copy)]
struct Fade {
    from: f32,
    to: f32,
    seconds: f32,
}

struct Case {
    name: String,
    joints: Range<usize>,
    locked: bool,
}

/// Where a material's values come from: the saved ones and its channels.
#[derive(Clone)]
struct Paint {
    values: fe3d::Values,
    channels: Vec<(usize, usize)>,
}

/// The podium as built, without the drawn pieces.
#[derive(Resource)]
pub(crate) struct Podium {
    clips: Vec<osd::Animation>,
    tracks: Vec<Track>,
    joints: Vec<Joint>,
    worlds: Vec<Mat4>,
    cases: Vec<Case>,
    fades: HashMap<String, Fade>,
    /// The fades that run, by glyph instance, and when they started.
    fading: HashMap<usize, (Fade, f32)>,
    /// The box of every scene that is still to come: until then it has its lid.
    waiting: Vec<String>,
    /// The box on show, and for how long.
    shown: Option<(usize, f32)>,
    lights: fe3d::Lights,
    pulse: fe3d::Pulse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Plain,
    Lid,
    Beam,
}

struct Piece {
    joint: usize,
    mesh: (usize, usize),
    text: Option<Mesh>,
    material: (usize, usize),
    picture: Option<String>,
    paint: Paint,
    part: Part,
}

struct Prepared {
    podium: Podium,
    pieces: Vec<Piece>,
    meshes: HashMap<(usize, usize), Mesh>,
    materials: HashMap<(usize, usize), osd::Material>,
    images: HashMap<String, Image>,
    cubes: [Image; 2],
    constants: fe3d::Constants,
    pans: HashMap<(String, &'static str), Pan>,
}

/// What a page needs to know to fill the podium.
pub(crate) struct Content<'a> {
    pub(crate) boxes: Vec<PodiumBox>,
    pub(crate) labels: &'a Labels,
    pub(crate) catalogue: &'a Catalogue,
    pub(crate) team: String,
}

impl<'a> Content<'a> {
    pub(crate) fn new(career: &Career, catalogue: &'a Catalogue, labels: &'a Labels, team: String) -> Self {
        Self { boxes: career.podium(catalogue), labels, catalogue, team }
    }

    /// A name of the database: the language has it under `db_…`.
    fn name(&self, key: &str) -> String {
        let full = format!("db_{key}");
        let text = self.labels.get(&full);
        if text == full { key.to_owned() } else { text.to_owned() }
    }

    fn label(&self, key: &'static str) -> String {
        self.labels.get(key).to_owned()
    }
}

/// What a drawn node shows.
enum Fill {
    Mesh,
    Text(String),
    Picture(String),
}

impl Joint {
    fn is(&self, glyph: &str) -> bool {
        self.glyph.starts_with(glyph)
    }
}

/// What the node `at` shows; `None` for a part that is out of sight.
fn fill(joints: &[Joint], at: usize, content: &Content<'_>) -> Option<Fill> {
    let node = &joints[at];
    let mut owners = std::iter::successors(Some(node.owner), |&i| (i > 0).then(|| joints[i].owner)).map(|i| &joints[i]);
    let owner = owners.next()?;
    let text = |t: String| Some(Fill::Text(t));
    if owner.is("career_podium") {
        // The regions in the order of their boxes.
        let key = match node.name.as_str() {
            "region_header_1" => "cpodium_region_header_us",
            "region_header_2" => "cpodium_region_header_eu",
            "region_header_3" => "cpodium_region_header_jp",
            _ => return None,
        };
        return text(content.label(key));
    }
    let above: Vec<&Joint> = std::iter::once(owner).chain(owners).collect();
    let place = above.iter().find(|j| j.is("c_event_slate_") && !j.is("c_event_slate_beam"))?;
    let case = content.boxes.iter().find(|b| b.name() == place.name)?;
    let slate = || -> Option<&Slate> {
        let slot = above.iter().find(|j| j.is("c_event_case"))?;
        case.slates.iter().find(|s| s.slot == slot.name)
    };
    let rival = case.rival.as_ref();
    let picture = |name: String| Some(Fill::Picture(name.to_lowercase()));
    let name = node.name.as_str();
    match owner.glyph.as_str() {
        "c_tier_base" | "c_tier_base_02" | "c_tier_base_03" => match name {
            "tierheader" if case.region == Region::International => text(content.label("global_tray_facia")),
            "tierheader" => text(content.name(&case.tier)),
            _ => Some(Fill::Mesh),
        },
        "c_tier_base_rep_point_text" => {
            let amount = crate::drift_event::grouped(case.required?);
            match name {
                "tiersub" => text(content.labels.get("required_to_unlock_text").replace("[AMOUNT]", &amount)),
                _ => Some(Fill::Mesh),
            }
        }
        "head_2_head_logo" => {
            let rival = rival.filter(|r| r.open || r.won)?;
            picture(format!("head_2_head_logo_{}", if rival.won { "head2head_won" } else { "head2head" }))
        }
        "licence_icons" => picture(format!("licence_icons_{}", match case.region {
            Region::UnitedStates => "usa",
            Region::Europe => "euro",
            Region::Japan => "j_speed",
            _ => "global",
        })),
        "c_event_base" | "c_event_face" => slate().map(|_| Fill::Mesh),
        "c_event_face_whole" => match name {
            "header" => text(content.name(&slate()?.discipline)),
            "subheader" => text(content.name(&slate()?.name)),
            _ => None,
        },
        "c_event_images" => picture(format!("c_event_images_{}", slate()?.picture)),
        "event_logo" => picture(format!("event_logo_{}_podium", slate()?.sponsor.as_ref()?)),
        "c_event_new_event" if slate()?.label == Label::New => match name {
            "new" => text(content.label("cpodium_event_sticker_new")),
            _ => Some(Fill::Mesh),
        },
        "c_event_no_car" | "no_car_icon" => {
            let Label::From(price) = slate()?.label else { return None };
            match (owner.glyph.as_str(), name) {
                ("no_car_icon", _) => picture("no_car_icon_no_car_icon".into()),
                (_, "from") => text(content.label("cpodium_event_sticker_from")),
                (_, "price") => text(content.catalogue.money(price)),
                _ => Some(Fill::Mesh),
            }
        }
        // The cup is the region's, its metal the best place's.
        "c_event_trophy_0" | "c_event_trophy_1" | "c_event_trophy_2" | "c_event_trophy_3" => {
            slate()?.best.filter(|&place| place < 3)?;
            let cup = match case.region {
                Region::Europe => "trophy_1",
                Region::UnitedStates => "trophy_2",
                Region::Japan => "trophy_3",
                _ => "trophy_0",
            };
            (owner.name == cup).then_some(Fill::Mesh)
        }
        // `main_title` comes with the board's own view (`h2h_title_on`), and
        // the International box shows no `region_header_4` [O].
        glyph if glyph.starts_with("c_head_2_head") && name != "main_title" => rival.map(|_| Fill::Mesh),
        "h2h_text_top" => text(content.name(&rival?.discipline)),
        "h2h_text_middle" => text(match name {
            "team1" => content.name(&rival?.team),
            "versus" => content.label("cpodium_h2h_versus"),
            _ => content.team.clone(),
        }),
        "h2h_text_bottom" => match name {
            "prize_title" => text(content.label("cpodium_h2h_prize")),
            "car_manu" => text(content.catalogue.money(rival?.prize)),
            _ => None,
        },
        // The picture is of the car there is one of; see `pictures`.
        "h2h_ropro" | "h2h_expert" | "h2h_global" => {
            rival?;
            picture(format!("{}_{}", owner.glyph, rival?.cars.join("|")))
        }
        glyph if ["c_tier_lid", "c_tier_top", "c_event_slate_beam"].iter().any(|g| glyph.starts_with(g)) => Some(Fill::Mesh),
        _ => None,
    }
}

/// The names a [`Fill::Picture`] may have in the packages.
fn pictures(name: &str) -> Vec<String> {
    match name.rsplit_once('_').filter(|_| name.starts_with("h2h_")) {
        Some((glyph, cars)) => cars.split('|').map(|car| format!("{glyph}_{car}")).collect(),
        None => vec![name.to_owned()],
    }
}

/// The draw layer of a node name, `{16}` or `{+1}` over its parent's.
fn layer(name: &str, parent: i32) -> i32 {
    let Some((number, _)) = name.strip_prefix('{').and_then(|rest| rest.split_once('}')) else { return parent };
    match number.strip_prefix('+') {
        Some(more) => parent + more.parse::<i32>().unwrap_or(0),
        None => number.parse().unwrap_or(parent),
    }
}

/// The `W0` fades of `persistentdatarender.xml`, by style.
fn fades(xml: &str) -> HashMap<String, Fade> {
    let attribute = |tag: &str, name: &str| -> Option<String> {
        let (_, tail) = tag.split_once(&format!(" {name}=\""))?;
        Some(tail.split_once('"')?.0.trim_matches(['{', '}']).to_owned())
    };
    let times: HashMap<&str, f32> = HashMap::from([("enterpodium", 1.), ("exitpodium", 1.)]);
    xml.split("<style")
        .filter_map(|tag| {
            let tag = tag.split_once("/>")?.0;
            let period = attribute(tag, "timeperiod")?;
            let to = attribute(tag, "finalW0")?.parse().ok()?;
            Some((attribute(tag, "name")?, Fade {
                from: attribute(tag, "initialW0").and_then(|v| v.parse().ok()).unwrap_or(to),
                to,
                seconds: period.parse().ok().or_else(|| times.get(period.as_str()).copied())?,
            }))
        })
        .collect()
}

/// The packages of the podium and the clips of their glyphs.
struct Library<'a, 'b> {
    scenes: [&'a osd::Scene<'b>; 2],
    trees: [&'a pssg::Tree<'b>; 2],
    clips: Vec<osd::Animation>,
    of: HashMap<(usize, usize), Range<usize>>,
}

impl Library<'_, '_> {
    /// The clips of the glyph defined below `root`.
    fn clips(&mut self, scene: usize, root: usize) -> Loaded<Range<usize>> {
        if let Some(range) = self.of.get(&(scene, root)) {
            return Ok(range.clone());
        }
        let first = self.clips.len();
        for animation in self.scenes[scene].root_animations(self.trees[scene], root)? {
            self.clips.push(animation.clone());
        }
        let range = first..self.clips.len();
        self.of.insert((scene, root), range.clone());
        Ok(range)
    }

    /// Fetches the material channels that are kept in the other package. A
    /// glyph's own channel of the same name goes over them.
    fn link(&mut self) -> Loaded<()> {
        let ids: BTreeSet<String> = self.clips.iter().flat_map(|c| &c.external).map(|link| link.channel.clone()).collect();
        let curves = osd::read_channel_curves(self.trees[1], ids.iter().map(String::as_str))?;
        for clip in &mut self.clips {
            let linked = clip.external.drain(..).map(|link| osd::Channel {
                components: curves[link.channel.as_str()].clone(),
                target: link.target,
                semantic: link.semantic,
            });
            let own = std::mem::take(&mut clip.channels);
            clip.channels = linked.chain(own).collect();
        }
        Ok(())
    }
}

/// The podium's grafted nodes.
struct Grafts {
    joints: Vec<Joint>,
    tracks: Vec<Track>,
    /// The scene and node of each joint.
    nodes: Vec<(usize, usize)>,
    /// What the podium hangs below.
    base: Mat4,
}

/// Grafts the podium of `room` together.
fn build(library: &mut Library<'_, '_>, room: &str) -> Loaded<Grafts> {
    let scenes = library.scenes;
    let root = scenes[0].node(&format!("{room}_root")).ok_or("no garage root")?;
    let node = scenes[0].node_in(root, ROOT).ok_or("no podium in the garage")?;
    let base = scenes[0].nodes[node].parent.map_or(Mat4::IDENTITY, |p| Mat4::from_cols_array(&scenes[0].world(p)));
    let placed = osd_glyph::expand_with(&scenes, 0, node, &Mat4::IDENTITY.to_cols_array(), &|s, n| scenes[s].nodes[n].local);
    let mut joints: Vec<Joint> = Vec::with_capacity(placed.len());
    let mut tracks = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        let n = &scenes[p.scene].nodes[p.node];
        // A grafted node hangs below its definition's root in the file.
        let grafted = p.parent.filter(|&q| placed[q].scene != p.scene || n.parent != Some(placed[q].node));
        let owner = match (grafted, p.parent) {
            (Some(q), _) => q,
            (None, Some(q)) => joints[q].owner,
            (None, None) => 0,
        };
        // The first of them brings the glyph's clocks.
        if let Some(q) = grafted.filter(|&q| joints[q].tracks.is_empty()) {
            let clips = library.clips(p.scene, n.parent.ok_or("a glyph without a root")?)?;
            let first = tracks.len();
            tracks.extend(clips.map(|clip| Track { clip, frame: library.clips[clip].default_frame, play: None }));
            joints[q].tracks = first..tracks.len();
        }
        let moves = if i == 0 { Vec::new() } else {
            let moving = |s| matches!(s, osd::Semantic::Translation | osd::Semantic::Rotation | osd::Semantic::Scale);
            let of = |t: usize| {
                let channels = &library.clips[tracks[t].clip].channels;
                channels.iter().enumerate().filter(|(_, c)| moving(c.semantic) && results_art::targets(c, n)).map(move |(k, _)| (t, k)).collect::<Vec<_>>()
            };
            joints[owner].tracks.clone().flat_map(of).collect()
        };
        joints.push(Joint {
            name: n.name().rsplit('=').next().unwrap_or_default().to_owned(),
            glyph: osd_glyph::instance_glyph(&n.id).unwrap_or_default().to_owned(),
            local: n.local,
            parent: p.parent,
            owner,
            moves,
            tracks: 0..0,
            layer: layer(&n.id, p.parent.map_or(0, |q| joints[q].layer)),
        });
    }
    Ok(Grafts { joints, tracks, nodes: placed.iter().map(|p| (p.scene, p.node)).collect(), base })
}

impl Podium {
    /// The world matrix of a joint, whose parent's is current.
    fn place(&self, i: usize) -> Mat4 {
        let joint = &self.joints[i];
        let parent = joint.parent.map_or(self.worlds[0], |p| self.worlds[p]);
        if joint.moves.is_empty() {
            return parent * Mat4::from_cols_array(&joint.local);
        }
        let mut local = joint.local;
        // A clip's channels at once: a beam is saved flat, and a flat matrix
        // has no rotation to keep.
        for moves in joint.moves.chunk_by(|a, b| a.0 == b.0) {
            let track = &self.tracks[moves[0].0];
            let channels: Vec<_> = moves.iter().map(|&(_, channel)| &self.clips[track.clip].channels[channel]).collect();
            local = results_art::animated(&local, &channels, track.frame);
        }
        parent * Mat4::from_cols_array(&local)
    }

    fn pose(&mut self, joints: Range<usize>) {
        for i in joints {
            if i > 0 {
                self.worlds[i] = self.place(i);
            }
        }
    }

    /// The values of a material now, with the fades of the glyphs around it.
    fn paint(&self, paint: &Paint, joint: usize) -> fe3d::Values {
        let mut values = paint.values;
        for &(track, channel) in &paint.channels {
            let track = &self.tracks[track];
            let channel = &self.clips[track.clip].channels[channel];
            let at = |k: usize| channel.components.get(k).map(|curve| curve.sample(track.frame));
            let Some(first) = at(0) else { continue };
            match channel.target.split_once('#').map(|(_, parameter)| parameter) {
                Some("DiffuseColour") => {
                    if let (Some(y), Some(z)) = (at(1), at(2)) {
                        values.colour = Vec3::new(first, y, z).extend(values.colour.w);
                    }
                }
                Some("Alpha") => values.colour.w = first,
                Some("GlowAmount") => values.a.x = first,
                Some("SpecularLevel") => values.a.w = first,
                _ => {}
            }
        }
        let now = self.shown.map_or(0., |(_, now)| now);
        let mut around = Some(self.joints[joint].owner);
        while let Some(i) = around {
            if let Some((fade, started)) = self.fading.get(&i) {
                let t = if fade.seconds > 0. { ((now - started) / fade.seconds).clamp(0., 1.) } else { 1. };
                values.colour.w *= fade.from + (fade.to - fade.from) * t;
            }
            around = (i > 0).then(|| self.joints[i].owner);
        }
        values
    }

    /// Sends the event `name` to the glyph `path` of the box on show.
    fn send(&mut self, case: usize, path: &str, name: &str) {
        let mut at = self.cases[case].joints.start;
        for step in path.split('.') {
            let mut below = self.cases[case].joints.clone();
            let Some(next) = below.find(|&i| self.joints[i].owner == at && i != at && self.joints[i].name == step && !self.joints[i].glyph.is_empty())
            else {
                return;
            };
            at = next;
        }
        let now = self.shown.map_or(0., |(_, now)| now);
        for t in self.joints[at].tracks.clone() {
            let Some(event) = self.clips[self.tracks[t].clip].event(name).cloned() else { continue };
            for cue in event.sample(self.tracks[t].frame, f32::INFINITY).1 {
                let style = cue.attribute("style").filter(|_| cue.name == "parameters");
                if let Some(&fade) = style.and_then(|style| self.fades.get(style)) {
                    self.fading.insert(at, (fade, now));
                }
            }
            if event.steps.iter().any(osd::Step::changes_frame) {
                self.tracks[t].play = Some((event, self.tracks[t].frame, now));
            }
        }
    }

    fn cue(&mut self, case: usize, cue: &osd::Cue) {
        match cue.name.as_str() {
            // `StateNewPodiumLevelPresentation`'s own triggers (0x581010).
            "colour_change" => {
                if let (Some(target), Some(colour)) = (cue.attribute("target"), cue.attribute("colour")) {
                    self.send(case, target, colour);
                }
            }
            "fade_text" => self.send(case, "base.rep_points", "fade_out"),
            // The beam's `fade` is this style alone; its glyph has no clock.
            "fade_beam" => {
                let beam = self.cases[case].joints.clone().find(|&i| self.joints[i].is("c_event_slate_beam"));
                if let (Some(beam), Some(&fade)) = (beam, self.fades.get("podium_beam_fade_out")) {
                    let now = self.shown.map_or(0., |(_, now)| now);
                    self.fading.insert(beam, (fade, now));
                }
            }
            _ => {}
        }
    }

    /// Every glyph of the box back to its rest.
    fn rest(&mut self, case: usize) {
        for i in self.cases[case].joints.clone() {
            for t in self.joints[i].tracks.clone() {
                self.tracks[t].frame = self.clips[self.tracks[t].clip].default_frame;
                self.tracks[t].play = None;
            }
        }
        self.fading.clear();
        self.pose(self.cases[case].joints.clone());
    }

    /// Follows the garage's camera; whether the picture changed.
    fn follow(&mut self, flight: Option<(&str, f32, Vec<osd::Cue>)>, delta: f32) -> bool {
        let case = flight.as_ref().and_then(|(name, ..)| self.cases.iter().position(|c| c.name == *name));
        if let Some((old, _)) = self.shown.filter(|(old, _)| Some(*old) != case) {
            if let Some(done) = self.waiting.iter().position(|name| *name == self.cases[old].name) {
                self.waiting.remove(done);
            }
            self.rest(old);
            self.shown = None;
        }
        let (Some(case), Some((_, frame, cues))) = (case, flight) else { return false };
        let now = self.shown.map_or(0., |(_, now)| now + delta);
        self.shown = Some((case, now));
        for cue in &cues {
            self.cue(case, cue);
        }
        let joints = self.cases[case].joints.clone();
        for i in joints.clone() {
            for t in self.joints[i].tracks.clone() {
                if let Some((event, from, started)) = self.tracks[t].play.take() {
                    let (at, _, ended) = event.sample(from, now - started);
                    self.tracks[t].frame = at;
                    if !ended {
                        self.tracks[t].play = Some((event, from, started));
                    }
                }
            }
        }
        // The box's own bank is the one the camera plays.
        for t in self.joints[joints.start].tracks.clone() {
            self.tracks[t].frame = frame;
        }
        self.pose(joints);
        true
    }

    /// Whether a part of a box is in sight.
    fn sees(&self, part: Part, case: Option<usize>) -> bool {
        let Some(case) = case else { return self.shown.is_some() };
        let c = &self.cases[case];
        match part {
            Part::Plain => self.shown.is_some(),
            // An open box keeps its lid until its scene.
            Part::Lid => self.shown.is_some() && (c.locked || self.waiting.contains(&c.name)),
            Part::Beam => self.shown.is_some_and(|(shown, _)| shown == case),
        }
    }
}

fn prepare(path: &Path, room: &str, content: &Content<'_>, scenes: &[(String, &'static str)]) -> Loaded<Prepared> {
    let read = |file: &str| game_fs::read(path.join(file));
    let bytes = [read(DATABASE)?, read(PERSISTENT)?];
    let trees = [pssg::read_tree(&bytes[0])?, pssg::read_tree(&bytes[1])?];
    let packages = [osd::read_scene(&trees[0])?, osd::read_scene(&trees[1])?];
    let mut library = Library { scenes: [&packages[0], &packages[1]], trees: [&trees[0], &trees[1]], clips: Vec::new(), of: HashMap::new() };
    let Grafts { joints, tracks, nodes, base } = build(&mut library, room)?;
    library.link()?;
    let render = game_fs::read_to_string(path.join("frontend/persistentdatarender.xml"))?;
    let cases: Vec<Case> = (0..joints.len())
        .filter(|&i| i > 0 && joints[i].owner == 0 && joints[i].is("c_event_slate_"))
        .map(|start| {
            let end = (start + 1..joints.len()).find(|&i| joints[i].owner == 0).unwrap_or(joints.len());
            let name = joints[start].name.clone();
            let locked = content.boxes.iter().find(|b| b.name() == name).is_none_or(|b| !b.open);
            Case { name, joints: start..end, locked }
        })
        .collect();
    let worlds = vec![base * Mat4::from_cols_array(&joints[0].local); joints.len()];
    let params = game_fs::read_to_string(path.join("frontend/fe_paramcontrol.xml"))?;
    let lights = fe3d::Lights::read(&params, room, Some(ZONE)).ok_or("no podium lights")?;
    let mut podium = Podium {
        lights,
        pulse: fe3d::Pulse::default(),
        clips: library.clips,
        tracks,
        joints,
        worlds,
        cases,
        fades: fades(&render),
        fading: HashMap::new(),
        waiting: scenes.iter().map(|(name, _)| name.clone()).collect(),
        shown: None,
    };
    // It has come down (`enter`).
    for t in podium.joints[0].tracks.clone() {
        if let Some(event) = podium.clips[podium.tracks[t].clip].event("enter") {
            podium.tracks[t].frame = event.sample(podium.tracks[t].frame, f32::INFINITY).0;
        }
    }
    let metal = |best: usize| ["gold", "silver", "bronze"][best];
    for i in 0..podium.joints.len() {
        if !podium.joints[i].is("c_event_trophies") {
            continue;
        }
        let slot = podium.joints[podium.joints[podium.joints[i].owner].owner].name.clone();
        let case = podium.cases.iter().find(|c| c.joints.contains(&i)).map(|c| c.name.clone());
        let slate = content.boxes.iter().find(|b| Some(b.name()) == case).and_then(|b| b.slates.iter().find(|s| s.slot == slot));
        if let Some(best) = slate.and_then(|s| s.best).filter(|&b| b < 3) {
            for j in i..podium.joints.len() {
                let mut around = std::iter::successors(Some(j), |&k| (k > 0).then(|| podium.joints[k].owner));
                if !around.any(|k| k == i) {
                    break;
                }
                for t in podium.joints[j].tracks.clone() {
                    if let Some(event) = podium.clips[podium.tracks[t].clip].event(metal(best)) {
                        podium.tracks[t].frame = event.sample(podium.tracks[t].frame, f32::INFINITY).0;
                    }
                }
            }
        }
    }
    podium.pose(0..podium.joints.len());

    let mut pans = HashMap::new();
    for (name, animation) in scenes {
        let case = podium.cases.iter().find(|c| c.name == *name).ok_or("no such box")?;
        let bank = podium.joints[case.joints.start].tracks.clone();
        let clip = bank.map(|t| &podium.clips[podium.tracks[t].clip]).find(|c| c.event(animation).is_some()).ok_or("no such pan")?;
        let find = |kind: &str| {
            let id = format!("{kind}={animation}");
            let (s, n) = case.joints.clone().find_map(|i| {
                let (s, n) = nodes[i];
                (podium.joints[i].owner == case.joints.start && packages[s].nodes[n].name() == id).then_some((s, (i, n)))
            })?;
            Some((s, n.0, n.1))
        };
        let (package, eye, camera) = find("camera").ok_or("no camera in the box")?;
        let (_, target, look) = find("target").ok_or("no target in the box")?;
        let above = |i: usize| podium.joints[i].parent.map_or(podium.worlds[0], |p| podium.worlds[p]);
        let lens = packages[package].cameras.iter().find(|c| c.node == camera).ok_or("no lens in the box")?;
        let path = |node: usize, i: usize| fe_world::path_below(&packages[package].nodes[node], &[clip], above(i));
        pans.insert((name.clone(), *animation), Pan {
            event: clip.event(animation).ok_or("no such pan")?.clone(),
            rest: clip.default_frame,
            eye: path(camera, eye),
            target: path(look, target),
            up: Vec3::Y,
            fov: lens.fov_degrees.to_radians(),
        });
    }

    let mut fonts: HashMap<String, osd_scene::Font> = HashMap::new();
    let mut pieces = Vec::new();
    let mut meshes = HashMap::new();
    let mut materials = HashMap::new();
    for (i, &(s, n)) in nodes.iter().enumerate() {
        let node = &packages[s].nodes[n];
        let Some(render) = &node.render else { continue };
        let case = podium.cases.iter().find(|c| c.joints.contains(&i));
        let glyph = &podium.joints[podium.joints[i].owner];
        let part = match () {
            () if glyph.is("c_tier_lid") || glyph.is("licence_icons") => Part::Lid,
            () if glyph.is("c_event_slate_beam") => Part::Beam,
            () => Part::Plain,
        };
        if case.is_some_and(|c| match part {
            Part::Lid => !c.locked && !podium.waiting.contains(&c.name),
            Part::Beam => !podium.waiting.contains(&c.name),
            Part::Plain => false,
        }) {
            continue;
        }
        let Some(fill) = fill(&podium.joints, i, content) else { continue };
        let material = &packages[s].materials[render.material];
        let Some(family) = fe3d::podium_family(&material.effect) else {
            warn!("career podium: no material {} for {}", material.effect, node.id);
            continue;
        };
        let text = match &fill {
            Fill::Text(words) => {
                let Some(layout) = &node.text else { continue };
                if let Entry::Vacant(empty) = fonts.entry(layout.font.clone()) {
                    let file = ["PSSG", "pssg"].iter().map(|ext| path.join(format!("frontend/fonts/{}.{ext}", layout.font)));
                    let file = file.into_iter().find(|p| game_fs::is_file(p)).ok_or_else(|| format!("missing font {}", layout.font))?;
                    let bytes = game_fs::read(file)?;
                    empty.insert(osd_scene::font(osd::read_font(&pssg::read_tree(&bytes)?)?));
                }
                Some(fe3d::mesh(&osd_scene::text_mesh(&fonts[&layout.font], words, layout, &node.bounds), &node.bounds, family))
            }
            _ if node.text.is_some() => continue,
            _ => {
                meshes.entry((s, n)).or_insert_with(|| fe3d::mesh(&render.mesh, &node.bounds, family));
                None
            }
        };
        materials.entry((s, render.material)).or_insert_with(|| material.clone());
        // The glyph's own channels for the material.
        let owner = &podium.joints[podium.joints[i].owner];
        let channels = owner.tracks.clone().flat_map(|t| {
            let channels = podium.clips[podium.tracks[t].clip].channels.iter().enumerate();
            let name = material.id.split('!').next().unwrap_or_default().to_owned();
            channels.filter(move |(_, c)| c.target.split_once('#').is_some_and(|(id, _)| id.split('!').next() == Some(name.as_str()))).map(move |(k, _)| (t, k)).collect::<Vec<_>>()
        });
        pieces.push(Piece {
            joint: i,
            mesh: (s, n),
            text,
            material: (s, render.material),
            picture: match fill {
                Fill::Picture(name) => Some(name),
                _ => None,
            },
            paint: Paint { values: fe3d::values(material).ok_or("no podium material")?, channels: channels.collect() },
            part,
        });
    }

    // The pictures of what is on show, and the materials' own.
    let mut wanted: BTreeSet<String> = pieces.iter().filter_map(|p| p.picture.as_deref()).flat_map(pictures).collect();
    for material in materials.values() {
        wanted.extend(["TDirt1", "TPattern", "TDiffuseMap"].iter().filter_map(|slot| material.texture(slot)).map(str::to_owned));
    }
    let ids: Vec<&[u8]> = wanted.iter().map(String::as_bytes).collect();
    let mut images = HashMap::new();
    for file in PICTURES {
        let bytes = read(file)?;
        let tree = pssg::read_tree(&bytes)?;
        for tex in texture::read_named(&tree, &ids)? {
            let sampler = osd_scene::sampler(texture::wrap(&tree, tex.id)?);
            let image = crate::texture_upload::image_linear_ui(&tex.validated_dds().0, sampler, RenderAssetUsages::RENDER_WORLD)?;
            images.insert(String::from_utf8_lossy(tex.id).into_owned(), image);
        }
    }
    // A piece without its picture is not drawn; a rival's car has any of its own.
    pieces.retain_mut(|piece| match &piece.picture {
        Some(name) => {
            let found = pictures(name).into_iter().find(|name| images.contains_key(name));
            if found.is_none() {
                debug!("career podium: no picture {name}");
            }
            piece.picture = found;
            piece.picture.is_some()
        }
        None => true,
    });

    let cube_bytes = read(&format!("frontend/b_{room}.pssg"))?;
    let all = osd::read_cubemaps(&pssg::read_tree(&cube_bytes)?).map(|all| {
        ["ref_garage_soft.dds", "ref_garage_sharp.dds"].map(|id| {
            let cube = all.iter().find(|cube| cube.id == id).or(all.first())?;
            let mut image = osd_scene::cube(cube);
            image.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
            Some(image)
        })
    })?;
    let [Some(soft), Some(sharp)] = all else { return Err("no garage reflection cube".into()) };
    let mut constants = podium.lights.constants(None, None, 0.);
    constants.letters.z = 1. / TRACK_SCALE;
    // The beam over the dark room (docs/GARAGE_WORLD.md "Light and lens").
    constants.letters.w = 1.;
    Ok(Prepared { podium, pieces, meshes, materials, images, cubes: [soft, sharp], constants, pans })
}

/// The flights alone, for a camera without a drawn podium.
#[cfg(test)]
pub(crate) fn flights(path: &Path, room: &str, content: &Content<'_>, scenes: &[(String, &'static str)]) -> HashMap<(String, &'static str), Pan> {
    prepare(path, room, content, scenes).unwrap().pans
}

/// A drawn piece of the podium.
#[derive(Component)]
struct Drawn {
    joint: usize,
    case: Option<usize>,
    part: Part,
    /// Its own material's values; `None` where nothing changes them.
    paint: Option<Paint>,
}

/// Puts the podium into the garage of `app`, with the flights of `scenes` for
/// its camera: a box and one of its events each.
pub(crate) fn install(app: &mut App, path: &Path, room: &str, content: &Content<'_>, scenes: &[(String, &'static str)]) -> Loaded<()> {
    let Prepared { podium, pieces, meshes, materials, images, cubes, constants, pans } = prepare(path, room, content, scenes)?;
    fe3d::plugin(app);
    let world = app.world_mut();
    world.get_resource_mut::<GarageCamera>().ok_or("no garage camera")?.pans = pans;
    let meshes: HashMap<_, _> = meshes.into_iter().map(|(id, mesh)| (id, world.resource_mut::<Assets<Mesh>>().add(mesh))).collect();
    let images: HashMap<_, _> = images.into_iter().map(|(id, image)| (id, world.resource_mut::<Assets<Image>>().add(image))).collect();
    let cubes = cubes.map(|cube| world.resource_mut::<Assets<Image>>().add(cube));
    // What a material looks like, to share it between the boxes.
    type Look = ((usize, usize), Option<String>, i32, [u32; 28]);
    let mut shared: HashMap<Look, Handle<fe3d::Fe3dMaterial>> = HashMap::new();
    let count = pieces.len();
    for piece in pieces {
        let joint = &podium.joints[piece.joint];
        let material = &materials[&piece.material];
        let case = podium.cases.iter().position(|c| c.joints.contains(&piece.joint));
        let values = podium.paint(&piece.paint, piece.joint);
        let glyph = &podium.joints[joint.owner];
        let live = case.is_some_and(|c| podium.waiting.contains(&podium.cases[c].name))
            && (piece.part != Part::Plain || glyph.is("c_tier_top"));
        let texture = |name: &str| images.get(name).cloned().unwrap_or_default();
        let slot = |param: &str| material.texture(param).map_or_else(Handle::default, texture);
        let make = || fe3d::Fe3dMaterial {
            cull_back_faces: false,
            solid: true,
            two_sided: !fe3d::one_sided(material),
            sort_bias: joint.layer as f32 * LAYER,
            reflection: cubes[usize::from(material.texture("TR1").is_some_and(|name| name.contains("sharp")))].clone(),
            dirt: slot("TDirt1"),
            pattern: slot("TPattern"),
            diffuse: piece.picture.as_deref().map_or_else(|| slot("TDiffuseMap"), texture),
            values,
            constants,
        };
        let handle = if live {
            world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(make())
        } else {
            let all = [values.colour, values.a, values.b, values.c, values.d, values.ramp_colour_alpha, values.ramp_limits];
            let mut bits = [0; 28];
            for (bit, value) in bits.iter_mut().zip(all.iter().flat_map(|v| v.to_array())) {
                *bit = value.to_bits();
            }
            let look = (piece.material, piece.picture.clone(), joint.layer, bits);
            shared.entry(look).or_insert_with(|| world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(make())).clone()
        };
        let mesh = match piece.text {
            Some(text) => world.resource_mut::<Assets<Mesh>>().add(text),
            None => meshes[&piece.mesh].clone(),
        };
        world.spawn((
            Drawn { joint: piece.joint, case, part: piece.part, paint: live.then_some(piece.paint) },
            Mesh3d(mesh),
            MeshMaterial3d(handle),
            Transform::from_matrix(scaled(podium.worlds[piece.joint])),
            Visibility::Hidden,
        ));
    }
    log_line!("career_podium version=1 event=ready pieces={count} materials={} scenes={}", shared.len(), scenes.len());
    app.insert_resource(podium).add_systems(Update, draw.after(GarageCameraUpdate));
    Ok(())
}

/// The garage stands in DRIG's world at a hundredth of its size.
fn scaled(world: Mat4) -> Mat4 {
    Mat4::from_scale(Vec3::splat(TRACK_SCALE)) * world
}

fn draw(
    time: Res<Time>,
    mut camera: ResMut<GarageCamera>,
    mut podium: ResMut<Podium>,
    mut pieces: Query<(&Drawn, &mut Transform, &mut Visibility, &MeshMaterial3d<fe3d::Fe3dMaterial>)>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    if !camera.in_flight() && podium.shown.is_none() {
        return;
    }
    let moved = podium.follow(camera.flight(), time.delta_secs());
    let (rate, swing) = (podium.lights.g_rate, podium.lights.g_swing);
    podium.pulse.advance(time.delta_secs(), rate);
    let glow = podium.lights.constants(None, None, podium.pulse.value(swing)).glowdirtpattern;
    for (piece, mut transform, mut visibility, material) in &mut pieces {
        let sight = if podium.sees(piece.part, piece.case) { Visibility::Inherited } else { Visibility::Hidden };
        visibility.set_if_neq(sight);
        if !moved || podium.shown.map(|(case, _)| case) != piece.case {
            continue;
        }
        *transform = Transform::from_matrix(scaled(podium.worlds[piece.joint]));
        if let Some(paint) = &piece.paint
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.values = podium.paint(paint, piece.joint);
            material.constants.glowdirtpattern = glow;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::career::GarageScene;
    use grid_tools::career::podium::box_name;

    /// Every licence's scene in every garage: the camera's flight and the box
    /// under it, from the lid to the events, and then the page's view again.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_podium_opens_a_box_with_its_licence() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut catalogue = Catalogue::load(&root).unwrap();
        let labels = Labels::load(&root);
        catalogue.localize_names(|_| None);
        let mut career = Career::new();
        (career.team_founded, career.team_name) = (true, "Test".into());
        career.reputation = [97_500, 0, 0, 0, 0];
        career.cars.clear();
        let content = Content::new(&career, &catalogue, &labels, career.team_name.clone());
        let name = |scene: GarageScene| scene.licence().and_then(|(region, rank)| box_name(region, rank)).unwrap();
        let scenes: Vec<_> = GarageScene::ALL[5..].iter().map(|&s| (name(s), s.animation())).collect();
        for room in ["garage_01", "garage_02", "garage_03"] {
            let Prepared { mut podium, pieces, pans, .. } = prepare(&root, room, &content, &scenes).unwrap();
            let words = |b: &str| {
                let case = podium.cases.iter().find(|c| c.name == b).unwrap();
                let at = case.joints.clone().filter_map(|i| match fill(&podium.joints, i, &content)? {
                    Fill::Text(words) => Some(words),
                    _ => None,
                });
                at.collect::<Vec<_>>()
            };
            let (own, next) = (words("pro_2"), words("expert_2"));
            assert!(own.contains(&"Euro B Licence".into()) && !own.iter().any(|w| w.contains("equired")), "{own:?}");
            assert!(next.contains(&"152,500 required".into()), "{next:?}");
            assert!(pieces.len() > 300, "{}", pieces.len());

            let mut camera = GarageCamera::load(&root, DATABASE, room, 2).unwrap();
            camera.pans = pans;
            for (glyph, animation) in &scenes {
                assert!(camera.present_box(glyph, animation), "{glyph}");
                let case = podium.cases.iter().position(|c| c.name == *glyph).unwrap();
                let part = |glyph: &str| podium.cases[case].joints.clone().find(|&i| podium.joints[i].is(glyph)).unwrap();
                let (lid, base) = (part("c_tier_lid"), part("c_tier_base"));
                // The node of the rim has parts of its own beside its glyph.
                let top = part("c_tier_top");
                assert!(!podium.joints[top].tracks.is_empty() && pieces.iter().any(|p| podium.joints[p.joint].owner == top), "{glyph}");
                let beam = part("c_event_slate_beam");
                let (mut seconds, mut lids, mut beams) = (0f32, Vec::new(), Vec::new());
                while camera.presenting() {
                    camera.step(1. / 32.);
                    let flying = camera.in_flight();
                    assert_eq!(podium.follow(camera.flight(), 1. / 32.), flying);
                    if flying {
                        seconds += 1. / 32.;
                        assert!(podium.sees(Part::Lid, Some(case)) && podium.sees(Part::Beam, Some(case)));
                        let fade = podium.fading.contains_key(&beam);
                        beams.push((podium.worlds[beam].y_axis.length() / podium.worlds[base].y_axis.length(), fade));
                        // The International box rises itself, lid and all.
                        lids.push(podium.worlds[lid].w_axis.y - podium.worlds[base].w_axis.y);
                    }
                }
                assert_eq!(seconds.round(), if *animation == "pan_02" { 8. } else { 10. }, "{glyph}");
                let rise = lids.iter().fold(f32::MIN, |a, &b| a.max(b)) - lids[0];
                assert_eq!(rise > 1., *animation == "pan_01", "{glyph} {rise}");
                // The beam grows out of nothing, and fades.
                let tall = beams.iter().fold(0f32, |a, b| a.max(b.0));
                assert!(podium.worlds.iter().all(Mat4::is_finite), "{glyph}");
                assert!(beams[0].0 < 0.01 && (*animation == "pan_02" || (tall > 1. && beams.iter().any(|b| b.1))), "{glyph} {tall}");
                assert!(!podium.sees(Part::Plain, Some(case)));
            }
        }
    }
}
