//! The car cards of the career in the garage: the glyph `car_select`, a fan
//! of cards with the front one open, its maker and model on a plate, arrows
//! beside it and buttons below (docs/CAREER_SCREEN.md "The car cards' fan").
//! Select Car shows it (`ScreenVehicleSelectEventMode`); View Cars and the
//! Le Mans entry have the same card [D `system/states.bin`].
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    path::Path,
};

use bevy::prelude::*;
use grid_formats::{game_fs, osd, pssg};

use crate::{
    fe_graft::{self, Fill, Fonts, Grafts, Joint, Library, Loaded, Paint, Piece, Rig},
    fe3d::{self, Fe3dMaterial},
    garage_menu::{
        self,
        fan::{CARDS, Fan, Move},
        pages::PageCamera,
        rankings::{self, Viewer},
    },
    osd_scene, results_art,
};

/// Select Car's zone of the garage, and View Cars': there the same glyph
/// stands in the region page's (`car_region_sel.carselect`) [D].
pub(crate) const ZONE: u8 = 6;
pub(crate) const VIEW_ZONE: u8 = 23;
const VIEW: &str = "screen/car_region_select=car_region_sel";
/// The region page is three cases of cars. An opened one shows the cards at
/// its `magnet=carselect` to its own `camera=car_region` [D]. The port does
/// not ask for the region yet, and opens the first (AUTHORED, row 952).
const CASE: &str = "gadget/car_sel_case=3";
/// `select_car_region` (`persistentdatarender.xml`) [D].
const CASE_SECONDS: f32 = 0.7;
const DATABASE: &str = "frontend/feNonPersistentDatabase.pssg";
const PERSISTENT: &str = "frontend/fePersistentDatabase.pssg";
const PICTURES: &str = "frontend/b_garage.pssg";
/// Holds the maps of dirt and pattern. The databases have 4 by 4 stand-ins
/// of the same names [O].
const BUNDLE: &str = "frontend/b_persistent.pssg";
const SCREEN: &str = "screen/car_select=car_select";
/// `num_buttons` of the original goes up to four, and a mod livery adds one;
/// the file holds two.
const PILLS: usize = 5;
/// Between two layers of the glyphs.
const LAYER: f32 = 0.05;
/// The frames of a button that is chosen and of one that is not (`activate`,
/// `deactivate`) [D].
const CHOSEN: f32 = 1.;
/// The same of a car's picture: `not_owned`, `owned` [D].
const OWNED: [f32; 2] = [0., 0.6667];
const OTHER: f32 = 2. / 3.;

/// What a row of a card says: words, or one to ten half dots.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stat {
    Words(String),
    Dots(i32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Card {
    pub maker: String,
    pub model: String,
    /// Up to six rows, each with its heading.
    pub stats: Vec<(String, Stat)>,
    /// The car's file stem and the maker's logo.
    pub car: String,
    pub logo: String,
    /// `A` to `E`.
    pub grade: String,
    /// It is on sale on eBay.
    pub listed: bool,
    /// The team has it; another car's picture is dark (`owned`, `not_owned`).
    pub owned: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub title: String,
    /// It stands in [`VIEW_ZONE`], not in [`ZONE`].
    pub garage: bool,
    pub cards: Vec<Card>,
    pub front: usize,
    /// The buttons below the front card, and the chosen one; without them the
    /// card itself is chosen.
    pub pills: Vec<String>,
    pub pill: usize,
}

/// What was pressed with the mouse or a finger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    Card,
    /// An arrow: to the next card, or back.
    Turn(bool),
    Pill(usize),
}

/// What a drawn node is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Title,
    Maker,
    Model,
    /// The plate behind maker and model.
    Plate,
    /// Shown only while there is another card.
    Arrow { next: bool },
    Pill(PillPart),
    Card(CardPart),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PillPart {
    Left,
    Middle,
    Right,
    Words,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardPart {
    Body,
    Heading(usize),
    Words(usize),
    /// The dark track behind a row's dots.
    Track(usize),
    Dot(usize, i32),
    Car,
    Logo,
    Grade,
    Tag,
}

/// The number at the end of `stats_3` or `content_3`, from 0.
fn number(name: &str, prefix: &str) -> Option<usize> {
    name.strip_prefix(prefix)?.parse::<usize>().ok()?.checked_sub(1)
}

/// What the node `at` is for, from the glyphs it lies in.
fn role(joints: &[Joint], at: usize) -> Option<Role> {
    let node = &joints[at];
    let owners: Vec<&Joint> = std::iter::successors(Some(node.owner), |&i| (i > 0).then(|| joints[i].owner)).map(|i| &joints[i]).collect();
    let owner = *owners.first()?;
    let name = node.name.split('!').next().unwrap_or_default();
    if owners.iter().any(|o| o.is("car_select_fob")) {
        let stat = owners.iter().find_map(|o| number(&o.name, "stats_"));
        let part = match owner.glyph.as_str() {
            "stats_dot" => CardPart::Dot(stat?, owner.name.parse().ok()?),
            "car_stats" => CardPart::Track(stat?),
            "grade_icon" => CardPart::Grade,
            "manufacturer_images" => CardPart::Logo,
            "car_renders" => CardPart::Car,
            "ebay_tag" => CardPart::Tag,
            "car_select_fob" => match (number(name, "header_"), number(name, "content_")) {
                (Some(row), _) => CardPart::Heading(row),
                (_, Some(row)) => CardPart::Words(row),
                _ => CardPart::Body,
            },
            _ if owners.iter().any(|o| o.is("ebay_tag")) => CardPart::Tag,
            _ => CardPart::Body,
        };
        return Some(Role::Card(part));
    }
    if owners.iter().any(|o| o.is("car_select_button")) {
        return Some(match name {
            "header" => Role::Maker,
            "subheader" => Role::Model,
            _ => Role::Plate,
        });
    }
    if let Some(arrow) = owners.iter().find(|o| o.is("tab_arrow")) {
        return Some(Role::Arrow { next: arrow.name == "right" });
    }
    if let Some(pill) = owners.iter().find(|o| o.is("h_pill") && !o.is("h_pill_group")) {
        // The others are copies of the first.
        return (pill.name == "0").then_some(Role::Pill(match name {
            "left_cap" => PillPart::Left,
            "right_cap" => PillPart::Right,
            "center" => PillPart::Middle,
            "pill_header" => PillPart::Words,
            _ => return None,
        }));
    }
    (owner.is("car_select") && name == "title").then_some(Role::Title)
}

/// The texture of a card's picture.
fn picture(part: CardPart, card: &Card) -> Option<String> {
    let name = match part {
        CardPart::Car => format!("car_renders_{}", card.car),
        CardPart::Logo => format!("manufacturer_images_{}", card.logo),
        CardPart::Grade => format!("grade_icon_grade_{}", card.grade),
        _ => return None,
    };
    Some(name.to_lowercase())
}

/// The words of a card's row; `None` for a part without words.
fn words(role: Role, view: &View, card: Option<&Card>) -> Option<String> {
    let front = view.cards.get(view.front)?;
    match role {
        Role::Title => Some(view.title.clone()),
        Role::Maker => Some(front.maker.clone()),
        Role::Model => Some(front.model.clone()),
        Role::Card(CardPart::Heading(row)) => Some(card?.stats.get(row)?.0.clone()),
        Role::Card(CardPart::Words(row)) => match &card?.stats.get(row)?.1 {
            Stat::Words(words) => Some(words.clone()),
            Stat::Dots(_) => None,
        },
        _ => None,
    }
}

/// Whether a part of a card has something to show.
fn shown(part: CardPart, card: &Card) -> bool {
    let dots = |row: usize| match card.stats.get(row) {
        Some((_, Stat::Dots(dots))) => Some(*dots),
        _ => None,
    };
    match part {
        CardPart::Track(row) => dots(row).is_some(),
        CardPart::Dot(row, dot) => dots(row).is_some_and(|dots| dot <= dots),
        CardPart::Tag => card.listed,
        _ => true,
    }
}

/// A text's box, to set other words into it.
struct Slot {
    layout: osd::TextLayout,
    bounds: [f32; 6],
    family: u32,
}

/// A drawn node as it is copied into the garage.
struct Template {
    joint: usize,
    role: Role,
    mesh: Option<Handle<Mesh>>,
    text: Option<Slot>,
    bounds: [f32; 6],
    material: Fe3dMaterial,
    paint: Paint,
}

/// The nodes of one card.
struct Fob {
    at: usize,
    nodes: Range<usize>,
    magnet: usize,
}

/// The screen's own place, and where its parts are in the rig.
struct Stage {
    rig: Rig,
    panes: usize,
    fobs: Vec<Fob>,
    /// Where it stands in Select Car's zone and in View Cars'.
    bases: [Mat4; 2],
}

impl Stage {
    /// Hangs every card on the magnet of its place and moves all with their
    /// clocks.
    fn pose(&mut self, fan: &Fan) {
        let all = 0..self.rig.joints.len();
        self.rig.play(all.clone());
        self.rig.pose(all);
        for card in 0..fan.count() {
            let at = self.fobs[card].at;
            self.rig.worlds[at] = self.rig.worlds[self.fobs[fan.magnet(card)].magnet];
            self.rig.pose(at + 1..self.fobs[card].nodes.end);
        }
    }

    fn turn(&mut self, moves: &[Move]) {
        for (fob, card) in self.fobs.iter().zip(moves) {
            self.rig.send_share(fob.at, card.event, card.share);
        }
    }

    /// The fan opens as Select Car's does (`pane_control`): the front card is
    /// open already (0x497230) [D], the others fold as after a turn [I].
    fn open(&mut self, fan: &Fan, garage: bool, buttons: bool) {
        self.rig.worlds[0] = self.bases[usize::from(garage)];
        for card in (0..fan.count()).filter(|card| *card != fan.front()) {
            self.rig.send_share(self.fobs[card].at, "open_career", fan.share(card));
        }
        self.rig.send(self.panes, "open_career");
        self.rig.send(0, "career_enter");
        self.rig.send(0, if buttons { "buttons_in" } else { "arrows_in" });
    }

    /// The buttons come and the arrows go, or the other way round.
    fn buttons(&mut self, out: bool) {
        for event in if out { ["buttons_in", "arrows_out"] } else { ["buttons_out", "arrows_in"] } {
            self.rig.send(0, event);
        }
    }

    /// The front card is up (`next_activated`, `prev_activated`).
    fn opened(&mut self, fan: &mut Fan) {
        let front = self.fobs[fan.front()].at;
        let up = |(at, cue): &(usize, osd::Cue)| *at == front && matches!(cue.name.as_str(), "next_activated" | "prev_activated");
        if self.rig.cues.iter().any(up) {
            fan.opened();
        }
        self.rig.cues.clear();
    }

    fn moving(&self) -> bool {
        self.rig.tracks.iter().any(|track| track.play.is_some())
    }
}

/// View Cars' place for the cards and its camera, both with the case open.
fn opened_case(scene: &osd::Scene<'_>, tree: &pssg::Tree<'_>, room: usize) -> Loaded<(Mat4, PageCamera)> {
    // A glyph's node as the events of the glyph leave it, one after the other.
    let after = |glyph: &str, name: &str, events: &[&str]| -> Loaded<(usize, Mat4)> {
        let root = scene.node(&format!("{glyph}_root")).ok_or("no region page")?;
        let node = scene.node_in(root, name).ok_or_else(|| format!("no {name}"))?;
        let clips = scene.root_animations(tree, root)?;
        let mut to = Mat4::IDENTITY;
        for at in std::iter::successors(Some(node), |&at| scene.nodes[at].parent.filter(|&up| up != root)) {
            let mut local = scene.nodes[at].local;
            for clip in &clips {
                let channels: Vec<_> = clip.channels.iter().filter(|c| results_art::targets(c, &scene.nodes[at])).collect();
                if !channels.is_empty() {
                    let frame = events.iter().filter_map(|event| clip.event(event))
                        .fold(clip.default_frame, |frame, event| event.sample(frame, f32::INFINITY).0);
                    local = results_art::animated(&local, &channels, frame);
                }
            }
            to = Mat4::from_cols_array(&local) * to;
        }
        Ok((node, to))
    };
    let page = Mat4::from_cols_array(&scene.world(scene.node_in(room, VIEW).ok_or("no View Cars in the garage")?));
    let case = page * after("car_region_select", CASE, &["enter"])?.1;
    // Choosing a case opens it and brings it forward (0x50C020) [D].
    let part = |name: &str| after("car_sel_case", name, &["show_screen", "case_forward"]).map(|(node, at)| (node, case * at));
    let (camera, eye) = part("camera=car_region")?;
    let lens = scene.cameras.iter().find(|c| c.node == camera).ok_or("View Cars' camera has no lens")?;
    let camera = PageCamera {
        eye: eye.w_axis.truncate(),
        target: part("target=car_region")?.1.w_axis.truncate(),
        up: eye.y_axis.truncate().normalize(),
        fov_degrees: lens.fov_degrees,
        seconds: CASE_SECONDS,
    };
    Ok((Mat4::from_scale(Vec3::splat(crate::garage_world::TRACK_SCALE)) * part("magnet=carselect")?.1, camera))
}

/// What the lights of a zone give the shader; the glow swells with `pulse`.
fn constants(lights: &fe3d::Lights, pulse: f32) -> fe3d::Constants {
    let mut constants = lights.constants(None, None, pulse);
    constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
    constants
}

struct Prepared {
    stage: Stage,
    camera: PageCamera,
    pieces: Vec<(Piece, Role)>,
    meshes: HashMap<(usize, usize), Mesh>,
    texts: HashMap<usize, Slot>,
    bounds: HashMap<usize, [f32; 6]>,
    materials: HashMap<(usize, usize), osd::Material>,
    images: HashMap<String, Image>,
    cube: Image,
    lights: [fe3d::Lights; 2],
    fonts: Fonts,
}

fn prepare(path: &Path, room: &str) -> Loaded<Prepared> {
    let read = |file: &str| game_fs::read(path.join(file));
    let bytes = [read(DATABASE)?, read(PERSISTENT)?];
    let trees = [pssg::read_tree(&bytes[0])?, pssg::read_tree(&bytes[1])?];
    let packages = [osd::read_scene(&trees[0])?, osd::read_scene(&trees[1])?];
    let mut library = Library { scenes: [&packages[0], &packages[1]], trees: [&trees[0], &trees[1]], clips: Vec::new(), of: HashMap::new() };
    let root = packages[0].node(&format!("{room}_root")).ok_or("no garage root")?;
    let node = packages[0].node_in(root, SCREEN).ok_or("no car cards in the garage")?;
    let Grafts { joints, tracks, nodes, .. } = fe_graft::build(&mut library, node)?;
    library.link()?;
    let common = game_fs::read_to_string(path.join("frontend/persistentdatacommon.xml"))?;
    let base = garage_menu::mount(&packages[0], root, ZONE, "car_select", &common)?;
    let (view, camera) = opened_case(&packages[0], &trees[0], root)?;
    let render = game_fs::read_to_string(path.join("frontend/persistentdatarender.xml"))?;

    let panes = (0..joints.len()).find(|&i| joints[i].is("car_sel_panes")).ok_or("no fan of cards")?;
    let end = |start: usize| {
        let inside = |i: usize| std::iter::successors(Some(i), |&i| joints[i].parent).any(|i| i == start);
        (start..joints.len()).take_while(|&i| inside(i)).last().map_or(start, |i| i + 1)
    };
    let fobs = (0..CARDS)
        .map(|card| {
            let find = |glyph: bool, name: &str| (0..joints.len()).find(|&i| {
                joints[i].owner == panes && i != panes && joints[i].is("car_select_fob") == glyph && joints[i].name.split('!').next() == Some(name)
            });
            let at = find(true, &card.to_string())?;
            Some(Fob { at, nodes: at..end(at), magnet: find(false, &format!("m{card}"))? })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("a card without a place")?;
    let params = game_fs::read_to_string(path.join("frontend/fe_paramcontrol.xml"))?;
    let light = |zone: u8| fe3d::Lights::read(&params, room, Some(&format!("zone_{zone:02}"))).ok_or("no lights for the car cards");
    let lights = [light(ZONE)?, light(VIEW_ZONE)?];
    let mut stage = Stage { rig: Rig::new(library, joints, tracks, base, &render), panes, fobs, bases: [base, view] };
    stage.rig.pose(0..stage.rig.joints.len());

    // One card stands for all: they differ only in what they show.
    let first = stage.fobs[0].nodes.clone();
    let roles: HashMap<usize, Role> = (0..stage.rig.joints.len())
        .filter_map(|i| Some((i, role(&stage.rig.joints, i)?)))
        .filter(|(i, role)| !matches!(role, Role::Card(_)) || first.contains(i))
        .collect();
    let mut fonts = Fonts::new(path);
    let art = fe_graft::art(&packages, &nodes, &stage.rig, &mut fonts, |i| {
        roles.get(&i).map(|_| if packages[nodes[i].0].nodes[nodes[i].1].text.is_some() { Fill::Text(" ".into()) } else { Fill::Mesh })
    })?;
    let mut texts = HashMap::new();
    let mut bounds = HashMap::new();
    for piece in &art.pieces {
        let node = &packages[nodes[piece.joint].0].nodes[nodes[piece.joint].1];
        bounds.insert(piece.joint, node.bounds);
        if let Some(layout) = &node.text {
            let family = fe3d::any_family(&art.materials[&piece.material].effect).ok_or("an unknown material")?;
            fonts.get(&layout.font)?;
            texts.insert(piece.joint, Slot { layout: layout.clone(), bounds: node.bounds, family });
        }
    }
    let garage = read(PICTURES)?;
    let garage = pssg::read_tree(&garage)?;
    let mut wanted: BTreeSet<String> = (0..garage.nodes.len())
        .filter(|&i| garage.name(i) == b"TEXTURE")
        .filter_map(|i| Some(String::from_utf8_lossy(garage.string(i, b"id").ok()?).into_owned()))
        .filter(|id| ["car_renders_", "manufacturer_images_", "grade_icon_"].iter().any(|kind| id.starts_with(kind)))
        .collect();
    wanted.extend(fe_graft::textures(art.materials.values()));
    let images = fe_graft::images(path, &[PICTURES, BUNDLE], &wanted)?;
    let cubes = read(&format!("frontend/b_{room}.pssg"))?;
    let cube = osd::read_cubemaps(&pssg::read_tree(&cubes)?)?;
    let cube = cube.iter().find(|cube| cube.id == "ref_garage_soft.dds").or(cube.first()).ok_or("no garage reflection cube")?;
    let mut cube = osd_scene::cube(cube);
    cube.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
    Ok(Prepared {
        pieces: art.pieces.into_iter().map(|piece| { let role = roles[&piece.joint]; (piece, role) }).collect(),
        stage,
        camera,
        meshes: art.meshes,
        texts,
        bounds,
        materials: art.materials,
        images,
        cube,
        lights,
        fonts,
    })
}

/// A piece in the garage: its template, and the card or button it is of.
#[derive(Component)]
struct Drawn {
    template: usize,
    of: usize,
    /// The words it is set with.
    words: String,
}

/// The car cards of the career's garage.
#[derive(Resource)]
pub(crate) struct Cards {
    /// View Cars' own, for when the garage has arrived in its zone.
    pub(crate) camera: PageCamera,
    stage: Stage,
    templates: Vec<Template>,
    fonts: Fonts,
    pictures: HashMap<String, Handle<Image>>,
    fan: Fan,
    lights: [fe3d::Lights; 2],
    pulse: fe3d::Pulse,
    /// The buttons that were out last: they still slide away.
    buttons: Vec<String>,
    wanted: Option<View>,
    drawn: Option<View>,
    /// The pieces are to be made for another number of cards.
    fresh: bool,
    leaving: bool,
    areas: Vec<(Pressed, Rect)>,
    pressed: Option<Pressed>,
}

impl Cards {
    pub(crate) fn show(&mut self, view: Option<View>) {
        let view = view.filter(|view| !view.cards.is_empty());
        if self.wanted != view {
            self.wanted = view;
        }
    }

    /// What was pressed since the last call.
    pub(crate) fn pointed(&mut self) -> Option<Pressed> {
        self.pressed.take()
    }

    /// Follows the wanted page: opens, turns to its card, and leaves.
    fn advance(&mut self, delta: f32, covers: bool) {
        self.stage.rig.now += delta;
        if covers {
            (self.drawn, self.leaving) = (None, false);
        }
        let same = |a: &View, b: &View| a.title == b.title && a.garage == b.garage && a.cards.len() == b.cards.len();
        match (&self.drawn, &self.wanted) {
            (Some(drawn), wanted) if !self.leaving && !wanted.as_ref().is_some_and(|w| same(w, drawn)) => {
                self.stage.rig.send(0, "career_exit");
                self.stage.rig.send(self.stage.panes, "close");
                if !drawn.pills.is_empty() {
                    self.stage.rig.send(0, "buttons_out");
                }
                self.leaving = true;
            }
            (Some(drawn), Some(wanted)) if !self.leaving && drawn != wanted => {
                let (front, n) = (wanted.front.min(self.fan.count() - 1), self.fan.count());
                // The way round that is the shorter.
                let ahead = (front + n - self.fan.front()) % n;
                let forward = ahead <= n - ahead;
                while self.fan.front() != front {
                    let moves = self.fan.turn(forward);
                    self.stage.turn(&moves);
                    self.stage.rig.send(0, if forward { "next_pane" } else { "prev_pane" });
                }
                if drawn.pills.is_empty() != wanted.pills.is_empty() {
                    self.stage.buttons(drawn.pills.is_empty());
                }
                self.drawn = Some(wanted.clone());
            }
            _ => {}
        }
        if self.leaving && !self.stage.moving() {
            (self.drawn, self.leaving) = (None, false);
        }
        if let (None, Some(wanted), false) = (&self.drawn, &self.wanted, covers) {
            self.fan = Fan::new(wanted.cards.len(), wanted.front);
            self.stage.rig.rest(0..self.stage.rig.joints.len());
            self.stage.open(&self.fan, wanted.garage, !wanted.pills.is_empty());
            self.buttons.clear();
            self.drawn = Some(wanted.clone());
            self.fresh = true;
        }
        if let Some(drawn) = &self.drawn {
            if !drawn.pills.is_empty() {
                self.buttons.clone_from(&drawn.pills);
            }
            self.stage.pose(&self.fan);
            self.stage.opened(&mut self.fan);
        }
    }
}

/// Puts the cards into the garage of `app`, out of sight.
pub(crate) fn install(app: &mut App, path: &Path, room: &str) -> Loaded<()> {
    let prepared = prepare(path, room)?;
    fe3d::plugin(app);
    let world = app.world_mut();
    let pictures: HashMap<_, _> = prepared.images.into_iter().map(|(id, image)| (id, world.resource_mut::<Assets<Image>>().add(image))).collect();
    let cube = world.resource_mut::<Assets<Image>>().add(prepared.cube);
    let meshes: HashMap<_, _> = prepared.meshes.into_iter().map(|(id, mesh)| (id, world.resource_mut::<Assets<Mesh>>().add(mesh))).collect();
    let mut texts = prepared.texts;
    let templates: Vec<_> = prepared.pieces.into_iter()
        .map(|(piece, role)| {
            let source = &prepared.materials[&piece.material];
            let slot = |param: &str| source.texture(param).and_then(|id| pictures.get(id)).cloned().unwrap_or_default();
            let text = texts.remove(&piece.joint);
            Template {
                joint: piece.joint,
                role,
                mesh: meshes.get(&piece.mesh).filter(|_| text.is_none()).cloned(),
                bounds: prepared.bounds[&piece.joint],
                material: Fe3dMaterial {
                    shadow: Handle::default(),
                    cull_back_faces: false,
                    solid: true,
                    two_sided: !fe3d::one_sided(source),
                    sort_bias: prepared.stage.rig.joints[piece.joint].layer as f32 * LAYER,
                    reflection: cube.clone(),
                    dirt: slot("TDirt1"),
                    pattern: slot("TPattern"),
                    diffuse: slot("TDiffuseMap"),
                    values: piece.paint.values,
                    constants: constants(&prepared.lights[0], 0.),
                },
                text,
                paint: piece.paint,
            }
        })
        .collect();
    log_line!("career_cards version=1 event=ready pieces={} pictures={}", templates.len(), pictures.len());
    app.insert_resource(Cards {
        camera: prepared.camera,
        stage: prepared.stage,
        templates,
        fonts: prepared.fonts,
        pictures,
        fan: Fan::new(1, 0),
        lights: prepared.lights,
        pulse: fe3d::Pulse::default(),
        buttons: Vec::new(),
        wanted: None,
        drawn: None,
        fresh: false,
        leaving: false,
        areas: Vec::new(),
        pressed: None,
    })
    .add_systems(PreUpdate, point.after(bevy::input::InputSystems))
    .add_systems(
        PostUpdate,
        (make, draw)
            .chain()
            .after(crate::text_layers::TextLayers)
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems),
    );
    Ok(())
}

/// Makes the pieces for as many cards as the page has, and takes those of the
/// page before away.
fn make(
    time: Res<Time>,
    covered: Res<crate::text_layers::Covered>,
    mut cards: ResMut<Cards>,
    mut commands: Commands,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
    old: Query<Entity, With<Drawn>>,
) {
    let cards = &mut *cards;
    cards.advance(time.delta_secs(), covered.hides(crate::text_layers::TextLayer::Menu));
    if cards.fresh || cards.drawn.is_none() {
        old.iter().for_each(|entity| commands.entity(entity).despawn());
    }
    if !std::mem::take(&mut cards.fresh) {
        return;
    }
    let Some(view) = &cards.drawn else { return };
    let constants = constants(&cards.lights[usize::from(view.garage)], 0.);
    for (at, template) in cards.templates.iter().enumerate() {
        let copies = match template.role {
            Role::Card(_) => cards.fan.count(),
            Role::Pill(_) => PILLS,
            _ => 1,
        };
        for of in 0..copies {
            let mut material = Fe3dMaterial { constants, ..template.material.clone() };
            if let Role::Card(part) = template.role
                && let Some(name) = picture(part, &view.cards[of])
            {
                let Some(picture) = cards.pictures.get(&name) else { continue };
                material.diffuse = picture.clone();
            }
            commands.spawn((
                Drawn { template: at, of, words: String::new() },
                crate::text_layers::TextLayer::Menu,
                Mesh3d(template.mesh.clone().unwrap_or_default()),
                MeshMaterial3d(materials.add(material)),
                Transform::default(),
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
            ));
        }
    }
}

/// Where the parts of the button `of` go: each is as wide as its words, and
/// stands after the one before with the file's gap.
fn pill_shift(part: PillPart, of: usize, widths: &[f32], middle: f32, step: f32) -> (f32, f32) {
    let before: f32 = widths[..of].iter().map(|width| step + width - middle).sum();
    let width = widths.get(of).copied().unwrap_or(middle);
    match part {
        PillPart::Right => (before + width - middle, 1.),
        PillPart::Middle => (before, width / middle),
        _ => (before, 1.),
    }
}

#[allow(clippy::type_complexity)]
fn draw(
    time: Res<Time>,
    mut cards: ResMut<Cards>,
    viewer: Option<Viewer<'_, '_>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Fe3dMaterial>>),
    mut pieces: Query<(&mut Drawn, &mut Transform, &mut Visibility, &mut Mesh3d, &MeshMaterial3d<Fe3dMaterial>)>,
) {
    let c = &mut *cards;
    c.areas.clear();
    let Some(view) = c.drawn.clone() else { return };
    // The buttons' widths, from their words, and the file's middle and step.
    let part = |part: PillPart| c.templates.iter().find(|t| t.role == Role::Pill(part));
    let words = part(PillPart::Words).and_then(|t| t.text.as_ref());
    let widths: Vec<f32> = c.buttons.iter()
        .map(|pill| {
            let Some(slot) = words else { return 0. };
            let Ok(font) = c.fonts.get(&slot.layout.font) else { return 0. };
            let [from, to] = osd_scene::text_span(font, pill, &slot.layout, &slot.bounds);
            to - from
        })
        .collect();
    let (middle, step) = c.pill_size();
    let base = c.stage.fobs[0].at;
    let lights = c.lights[usize::from(view.garage)];
    c.pulse.advance(time.delta_secs(), lights.g_rate);
    let glow = constants(&lights, c.pulse.value(lights.g_swing)).glowdirtpattern;
    for (mut drawn, mut transform, mut visibility, mut mesh, material) in &mut pieces {
        let template = &c.templates[drawn.template];
        let card = view.cards.get(drawn.of);
        let text = match template.role {
            Role::Pill(PillPart::Words) => c.buttons.get(drawn.of).cloned(),
            role => words_of(role, &view, card),
        };
        let seen = match template.role {
            Role::Card(part) => card.is_some_and(|card| shown(part, card)),
            Role::Pill(_) => drawn.of < c.buttons.len(),
            Role::Arrow { .. } => c.fan.count() > 1 && !c.leaving,
            _ => true,
        } && (template.text.is_none() || text.as_ref().is_some_and(|t| !t.is_empty()));
        visibility.set_if_neq(if seen { Visibility::Visible } else { Visibility::Hidden });
        if !seen {
            continue;
        }
        if let (Some(text), Some(slot)) = (text, &template.text)
            && drawn.words != text
            && let Ok(letters) = c.fonts.mesh(&text, &slot.layout, &slot.bounds, slot.family)
        {
            mesh.0 = meshes.add(letters);
            drawn.words = text;
        }
        let world = match template.role {
            // The first card's nodes lie in every card alike.
            Role::Card(_) => {
                let fob = c.stage.fobs[drawn.of].at;
                c.stage.rig.worlds[fob + (template.joint - base)]
            }
            Role::Pill(part) => {
                let (shift, scale) = pill_shift(part, drawn.of, &widths, middle, step);
                let world = c.stage.rig.worlds[template.joint];
                let group = c.stage.rig.worlds[c.stage.rig.joints[template.joint].owner];
                let across = group.transform_vector3(Vec3::X * shift);
                Mat4::from_translation(across) * world * Mat4::from_scale(Vec3::new(scale, 1., 1.))
            }
            _ => c.stage.rig.worlds[template.joint],
        };
        transform.set_if_neq(Transform::from_matrix(world));
        // The plate of the front card is chosen until its buttons come.
        let frame = |on: bool, frames: [f32; 2]| Some(frames[usize::from(on)]);
        let frame = match template.role {
            Role::Maker | Role::Model | Role::Plate => frame(view.pills.is_empty(), [OTHER, CHOSEN]),
            Role::Pill(_) => frame(drawn.of == view.pill, [OTHER, CHOSEN]),
            Role::Card(CardPart::Car) => frame(card.is_some_and(|card| card.owned), OWNED),
            _ => None,
        };
        let values = c.stage.rig.paint_at(&template.paint, template.joint, frame);
        // Only what glows takes part in the pulse.
        if materials.get(&material.0).is_some_and(|m| m.values != values || values.a.x > 0. && m.constants.glowdirtpattern != glow)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.values = values;
            material.constants.glowdirtpattern = glow;
        }
        let pressed = match template.role {
            Role::Arrow { next } if view.pills.is_empty() => Some(Pressed::Turn(next)),
            Role::Pill(PillPart::Middle) if !view.pills.is_empty() => Some(Pressed::Pill(drawn.of)),
            Role::Plate if view.pills.is_empty() => Some(Pressed::Card),
            Role::Card(CardPart::Body) if view.pills.is_empty() && drawn.of == c.fan.front() => Some(Pressed::Card),
            _ => None,
        };
        if let (Some(pressed), Some(viewer), false) = (pressed, &viewer, c.leaving)
            && let Some(area) = rankings::area(&template.bounds, world, viewer)
        {
            c.areas.push((pressed, area));
        }
    }
    // An arrow lies over the card.
    c.areas.sort_by_key(|(pressed, _)| *pressed == Pressed::Card);
}

fn words_of(role: Role, view: &View, card: Option<&Card>) -> Option<String> {
    words(role, view, card)
}

impl Cards {
    /// The width of a button's middle in the file, and from one button to the
    /// next.
    fn pill_size(&self) -> (f32, f32) {
        let middle = self.templates.iter().find(|t| t.role == Role::Pill(PillPart::Middle)).map_or(1., |t| t.bounds[3] - t.bounds[0]);
        let joints = &self.stage.rig.joints;
        let place = |name: &str| joints.iter().find(|j| j.is("h_pill") && !j.is("h_pill_group") && j.name == name).map(|j| j.local[12]);
        (middle.max(0.01), place("1").unwrap_or(2.) - place("0").unwrap_or(0.))
    }
}

/// A click or a finger on a button, an arrow or the card.
fn point(
    mut cards: ResMut<Cards>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touches: Option<Res<Touches>>,
) {
    if cards.areas.is_empty() {
        cards.pressed = None;
        return;
    }
    let Some(window) = windows.iter().next() else { return };
    let finger = touches.and_then(|t| t.iter_just_pressed().next().map(|t| t.position()));
    let click = buttons.filter(|b| b.just_pressed(MouseButton::Left)).and_then(|_| window.cursor_position());
    if let Some(at) = finger.or(click).map(|p| p / window.size())
        && let Some((pressed, _)) = cards.areas.iter().find(|(_, area)| area.contains(at))
    {
        cards.pressed = Some(*pressed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(car: &str) -> Card {
        let row = |name: &str, stat| (name.to_owned(), stat);
        Card {
            maker: "PANOZ".into(),
            model: "ESPERANTE".into(),
            stats: vec![row("Sale Value", Stat::Words("$330,000".into())), row("Top Speed", Stat::Dots(5))],
            car: car.into(),
            logo: "l_panoz".into(),
            grade: "C".into(),
            listed: false,
            owned: true,
        }
    }

    #[test]
    fn a_card_shows_the_rows_it_has() {
        let own = card("esp");
        assert!(!shown(CardPart::Track(0), &own) && shown(CardPart::Track(1), &own) && !shown(CardPart::Track(2), &own));
        assert!(shown(CardPart::Dot(1, 5), &own) && !shown(CardPart::Dot(1, 6), &own) && !shown(CardPart::Tag, &own));
        assert_eq!(picture(CardPart::Grade, &own).as_deref(), Some("grade_icon_grade_c"));
        let view = View { title: "SELECT CAR".into(), cards: vec![own.clone()], ..View::default() };
        assert_eq!(words(Role::Card(CardPart::Words(0)), &view, Some(&own)).as_deref(), Some("$330,000"));
        assert_eq!(words(Role::Card(CardPart::Words(1)), &view, Some(&own)), None);
    }

    #[test]
    fn a_button_follows_the_one_before_by_its_words() {
        let widths = [3., 5.];
        assert_eq!(pill_shift(PillPart::Left, 0, &widths, 1., 2.), (0., 1.));
        assert_eq!(pill_shift(PillPart::Middle, 0, &widths, 1., 2.), (0., 3.));
        assert_eq!(pill_shift(PillPart::Right, 0, &widths, 1., 2.), (2., 1.));
        assert_eq!(pill_shift(PillPart::Left, 1, &widths, 1., 2.), (4., 1.));
    }

    /// The shipped glyph in every garage: all its parts are known, and the fan
    /// opens, turns and keeps the front card flat before the others.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_shipped_cards_open_and_turn() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for room in ["garage_01", "garage_02", "garage_03"] {
            let Prepared { mut stage, camera, pieces, images, materials, .. } = prepare(&root, room).unwrap();
            let count = |wanted: &dyn Fn(Role) -> bool| pieces.iter().filter(|(_, role)| wanted(*role)).count();
            for role in [Role::Title, Role::Maker, Role::Model, Role::Arrow { next: true }, Role::Arrow { next: false }] {
                assert!(count(&|r| r == role) > 0, "{role:?}");
            }
            for part in [PillPart::Left, PillPart::Middle, PillPart::Right, PillPart::Words] {
                assert_eq!(count(&|r| r == Role::Pill(part)), 1, "{part:?}");
            }
            for part in [CardPart::Car, CardPart::Logo, CardPart::Grade] {
                assert_eq!(count(&|r| r == Role::Card(part)), 1, "{part:?}");
            }
            assert_eq!(count(&|r| matches!(r, Role::Card(CardPart::Dot(..)))), 60);
            assert_eq!(count(&|r| matches!(r, Role::Card(CardPart::Heading(_) | CardPart::Words(_)))), 12);
            assert!(images.keys().filter(|name| name.starts_with("car_renders_")).count() > 40);
            // Without its map a material is dirty all over, and its glow dark.
            for map in materials.values().flat_map(|m| ["TDirt1", "TPattern"].map(|slot| m.texture(slot))).flatten() {
                assert!(images.get(map).is_some_and(|image| image.width() > 4), "{map} is not loaded");
            }
            // View Cars' camera sees the front card, 2.4 to 57.8 along the file's
            // axis, from 0.17 to 0.83 of the width as in the recording [O].
            let scale = crate::garage_world::TRACK_SCALE;
            let seen = Mat4::perspective_rh(crate::camera::front_end_fov(camera.fov_degrees.to_radians(), 16. / 9.), 16. / 9., 0.1, 100.)
                * Mat4::look_at_rh(camera.eye * scale, camera.target * scale, camera.up)
                * stage.bases[1];
            let across = [2.4, 57.8].map(|x| (seen.project_point3(Vec3::new(x, -2., 0.)).x + 1.) / 2.);
            println!("{room} View Cars {across:?} {camera:?}");
            assert!((across[0] - 0.17).abs() < 0.03 && (across[1] - 0.83).abs() < 0.03, "{across:?}");
            let nodes = stage.fobs[0].nodes.len();
            assert!(stage.fobs.iter().all(|fob| fob.nodes.len() == nodes));
            for name in ["career_enter", "career_exit", "buttons_in", "buttons_out", "arrows_in", "arrows_out", "next_pane", "prev_pane"] {
                assert!(stage.rig.joints[0].tracks.clone().any(|t| stage.rig.clips[stage.rig.tracks[t].clip].event(name).is_some()), "{name}");
            }

            let mut fan = Fan::new(5, 0);
            stage.open(&fan, false, false);
            let wait = |stage: &mut Stage, fan: &mut Fan| {
                for _ in 0..64 {
                    stage.rig.now += 1. / 32.;
                    stage.pose(fan);
                    stage.opened(fan);
                }
                assert!(!stage.moving());
            };
            wait(&mut stage, &mut fan);
            // The turn of each card against the front one, in degrees.
            let turned = |stage: &Stage, fan: &Fan| -> Vec<f32> {
                let across = |card: usize| {
                    let fob = &stage.fobs[card];
                    let hinge = fob.nodes.clone().find(|&i| stage.rig.joints[i].name.starts_with("animhelper")).unwrap();
                    stage.rig.worlds[hinge].x_axis.truncate().normalize()
                };
                (0..fan.count()).map(|card| across(card).angle_between(across(fan.front())).to_degrees()).collect()
            };
            // The model's name stands below the maker's, the arrows beside the
            // card, and the buttons in the arrows' stead.
            let across = |stage: &Stage, wanted: Role| {
                let at = pieces.iter().find(|(_, role)| *role == wanted).unwrap().0.joint;
                (stage.rig.worlds[0].inverse() * stage.rig.worlds[at]).w_axis.truncate()
            };
            let (maker, model) = (across(&stage, Role::Maker), across(&stage, Role::Model));
            assert!((maker.y - model.y - 1.45).abs() < 0.1, "{maker} {model}");
            let beside = |stage: &Stage| [false, true].map(|next| across(stage, Role::Arrow { next }).x);
            println!("{room} arrows {:?} buttons {}", beside(&stage), across(&stage, Role::Pill(PillPart::Words)));
            assert!(beside(&stage)[0].abs() < 5. && (beside(&stage)[1] - 60.).abs() < 5.);
            assert!(across(&stage, Role::Pill(PillPart::Words)).x > 100.);
            stage.buttons(true);
            wait(&mut stage, &mut fan);
            assert!(beside(&stage)[0] < -50. && beside(&stage)[1] > 100. && across(&stage, Role::Pill(PillPart::Words)).x < 20.);
            stage.buttons(false);
            wait(&mut stage, &mut fan);
            let open = turned(&stage, &fan);
            println!("{room} open {open:?}");
            assert!(open[1..].iter().all(|a| *a > 5.), "{open:?}");
            for step in 1..=6 {
                let moves = fan.turn(true);
                stage.turn(&moves);
                wait(&mut stage, &mut fan);
                let now = turned(&stage, &fan);
                println!("{room} step {step} front {} {now:?}", fan.front());
                for (card, angle) in now.iter().enumerate() {
                    assert_eq!(*angle < 0.1, card == fan.front(), "{room} {step} {now:?}");
                }
            }
            let moves = fan.turn(false);
            stage.turn(&moves);
            wait(&mut stage, &mut fan);
            let now = turned(&stage, &fan);
            println!("{room} back front {} {now:?}", fan.front());
            assert!(now.iter().enumerate().all(|(card, angle)| (*angle < 0.1) == (card == fan.front())), "{now:?}");
        }
    }
}
