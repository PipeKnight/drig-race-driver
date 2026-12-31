//! The PC Main and GRID World glyphs, mounted in the authored garage.

use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::TextureFormat};
use grid_formats::{binxml, game_fs, osd, osd_glyph, pssg, texture};
use std::{collections::{HashMap, HashSet}, error::Error, path::Path};

use crate::{
    fe3d,
    garage_world::{GarageCamera, GarageCameraUpdate},
    osd_scene,
    pause_menu::Labels,
};

#[path = "garage_menu_preview.rs"]
mod preview;
use preview::PreviewPiece;
#[path = "garage_menu_fan.rs"]
pub(crate) mod fan;
#[path = "garage_menu_rankings.rs"]
pub(crate) mod rankings;
#[path = "garage_menu_pages.rs"]
pub(crate) mod pages;
#[path = "garage_menu_designer.rs"]
pub(crate) mod designer;

/// The first screen of a zone is the one its camera shows unless a page is
/// asked for ([`Menu::open`]): the main menu's Options and its Driving page,
/// with and without a force feedback device, stand in `g_zone_options` [D].
const MENUS: [(u8, &str); 6] =
    [(1, "g_main"), (2, CAREER), (2, TEAM), (OPTIONS_ZONE, OPTIONS), (OPTIONS_ZONE, DRIVING), (OPTIONS_ZONE, DRIVING_FEEDBACK)];
pub(crate) const OPTIONS_ZONE: u8 = 4;
const CAREER: &str = "career_menu";
/// My Team, the second screen of GRID World's zone.
pub(crate) const TEAM: &str = "team_management";
const OPTIONS: &str = "optionsmain";
pub(crate) const DRIVING: &str = "optionsdriving_standard";
pub(crate) const DRIVING_FEEDBACK: &str = "optionsdriving_ffb";
/// `optionsmain`'s last button is the bonus codes, which DRIG does not have:
/// AUTHORED, it leads to the port's own settings.
const BONUS: &str = "bonus";
pub(crate) const PC_SETTINGS: &str = "pc_settings";
pub(crate) const RACE_DAY_SELECT: &str = "f_m_selectrace";
pub(crate) const RACE_DAY_OPTIONS: &str = "f_m_event_options";
pub(crate) const RACE_DAY_AIDS: &str = "f_m_da_optionsscreen";
const RACE_DAY_MENUS: [(u8, &str); 3] = [
    (1, RACE_DAY_SELECT), (1, RACE_DAY_OPTIONS), (1, RACE_DAY_AIDS),
];
const PERSISTENT: &str = "frontend/fePersistentDatabase.pssg";
const BUNDLE: &str = "frontend/b_persistent.pssg";
const ROW_GLYPHS: [&str; 3] = ["free_race_toggle", "option_toggle", "option_button"];
const ROW_PARTS: [&str; 8] = [
    "pill_free_race_half", "pill_free_race_toggle", "pill_option_arrow",
    "pill_option_half", "pill_option_toggle", "pill_option_full", "options_arrow",
    // The stock selection's value owns its own tint and opacity tracks.
    "free_race_contetnt",
];

type MenuResult<T> = Result<T, Box<dyn Error>>;

struct Button {
    item: String,
    link: String,
}

struct Definition {
    glyph: String,
    buttons: Vec<Button>,
    labels: HashMap<(String, String), String>,
}

fn definition(states: &binxml::Document<'_>, id: &str) -> MenuResult<Definition> {
    fn attr<'a>(element: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
        element
            .attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }

    let (screen, element) = states
        .elements
        .iter()
        .enumerate()
        .find(|(_, e)| {
            attr(e, "id") == Some(id)
                && attr(e, "platform")
                    .is_none_or(|platforms| platforms.split(',').any(|p| p.trim() == "PC"))
        })
        .ok_or_else(|| format!("no PC screen {id}"))?;
    let glyph = attr(element, "glyph")
        .ok_or("garage screen without glyph")?
        .to_owned();
    let mut buttons = HashMap::new();
    let mut labels = HashMap::new();
    // An item stands on the part of the glyph with its name, or on the one it
    // names itself (`Item [id=teammate glyph=button_3]`).
    let mut parts = HashMap::new();
    let mut order = None;
    for (index, item) in states
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.parent == Some(screen))
    {
        if item.name == "itemflow" {
            order = item.value;
        }
        let Some(name) = attr(item, "id").filter(|_| item.name == "Item") else {
            continue;
        };
        let part = attr(item, "glyph").unwrap_or(name);
        parts.insert(name, part);
        for binding in states.elements.iter().filter(|e| e.parent == Some(index)) {
            match binding.name {
                "IBSelectableSimple" => {
                    if let Some(link) = attr(binding, "link") {
                        buttons.insert(name, link);
                    }
                }
                "IBTextStatic" => {
                    if let Some(label) = attr(binding, "string") {
                        labels.insert(
                            (
                                part.to_owned(),
                                attr(binding, "text_glyph").unwrap_or(name).to_owned(),
                            ),
                            label.to_owned(),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    let buttons: Vec<_> = order
        .ok_or("garage menu has no itemflow")?
        .split_whitespace()
        .filter_map(|item| {
            buttons.get(item).map(|&link| Button {
                item: parts[item].to_owned(),
                link: link.to_owned(),
            })
        })
        .collect();
    Ok(Definition {
        glyph,
        labels,
        buttons,
    })
}

/// `garage_fill_target_zones`: the authored name wins; a mapped magnet can
/// be cloned from zone 1 under the destination's own `magnets` transform.
pub(crate) fn mount(
    scene: &osd::Scene<'_>,
    room: usize,
    zone: u8,
    glyph: &str,
    common: &str,
) -> MenuResult<Mat4> {
    let group = common
        .split("<screen_placement ")
        .skip(1)
        .find_map(|block| {
            let (tag, body) = block.split_once('>')?;
            tag.contains("id=\"garage\"")
                .then_some(body.split_once("</screen_placement>")?.0)
        })
        .ok_or("no garage screen placement group")?;
    let needle = format!("name=\"{glyph}\"");
    let mapped = group
        .split("<screen ")
        .skip(1)
        .filter_map(|part| part.split_once("/>").map(|(tag, _)| tag))
        .find(|tag| tag.contains(&needle))
        .and_then(|tag| {
            tag.split_once("placement=\"")?
                .1
                .split_once('"')
                .map(|(value, _)| value)
        })
        .unwrap_or(glyph);
    let list = |zone| {
        let target = scene.node_in(room, &format!("target=zone_{zone:02}"))?;
        scene.node_in(target, "null=magnets")
    };
    let destination = list(zone).ok_or_else(|| format!("garage zone {zone} has no magnets"))?;
    let magnet = |group, name| scene.node_in(group, &format!("magnet={name}"));
    let template = magnet(destination, glyph)
        .or_else(|| magnet(destination, mapped))
        .or_else(|| list(1).and_then(|group| magnet(group, mapped)))
        .ok_or_else(|| format!("no magnet for {glyph} in garage zone {zone}"))?;
    Ok(
        Mat4::from_scale(Vec3::splat(crate::garage_world::TRACK_SCALE))
            * Mat4::from_cols_array(&scene.world(destination))
            * Mat4::from_cols_array(&scene.nodes[template].local),
    )
}

struct Text {
    mesh: Mesh,
    /// Solid letters, not a plate or a picture.
    solid: bool,
    shape: Mat4,
    material: usize,
    button: Option<usize>,
    focus_parent: Option<Mat4>,
    translations: Vec<(usize, Mat4)>,
    race_row: Option<RowPiece>,
    info: Option<InfoPiece>,
    card: Option<CardPiece>,
    #[cfg(test)]
    title: bool,
}

enum CardPiece {
    /// The player's best lap (false) or the world record (true).
    Record(osd::TextLayout, [f32; 6], bool),
    CarImage,
    RouteGrid,
    Route(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RaceDayPreview {
    pub(crate) picture: String,
    pub(crate) personal_best: String,
    pub(crate) world_record: String,
    pub(crate) route: Option<String>,
}

/// A Race Day value mapped to a named gadget in the shipped page.
pub(crate) struct RaceDayRow {
    pub(crate) item: &'static str,
    pub(crate) header: String,
    pub(crate) value: String,
    pub(crate) selected: bool,
    pub(crate) index: usize,
    /// Whether nothing is left on the left and on the right.
    pub(crate) ends: [bool; 2],
    /// Left and right do not change it: its arrows have no sign.
    pub(crate) fixed: bool,
}

#[derive(Clone)]
struct RowPiece {
    item: String,
    backplate: bool,
    /// The sign on an arrow, not the plate under it.
    arrow_sign: bool,
    motion: usize,
    translation: usize,
    parent: Mat4,
    material: Option<RowMaterial>,
    /// Of an arrow: whether it is the left one.
    arrow: Option<bool>,
    bounds: [f32; 6],
    text: Option<(osd::TextLayout, bool)>,
}

/// A piece of the line under Race Options (`race_options_info`, "Flashbacks
/// available: 4"): words and a number on a plate that is as wide as they are.
/// The line itself is in two stackers: `stacker_top=options` has it under the
/// last row the page shows, and in `stacker_right=info_stack` it takes the
/// place of the hidden "reputation" beside it.
#[derive(Clone)]
struct InfoPiece {
    part: PlatePart,
    text: Option<PlateText>,
    /// From the line's place in the file to the right end of its stacker.
    aside: f32,
}

/// What a piece of such a plate is: its text (from the right), the middle
/// with its width in the file, the left end, or the right one, which stays.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PlatePart {
    Text,
    Middle(f32),
    Left,
    Right,
}

impl PlatePart {
    /// By the name of its node, with the bounds of its mesh.
    fn of(name: &str, bounds: &[f32; 6]) -> Self {
        match name {
            "scalee=pill_middle" => Self::Middle(bounds[3] - bounds[0]),
            "null=pill_left" => Self::Left,
            "null=pill_right" => Self::Right,
            _ => Self::Text,
        }
    }

    /// How the piece changes in its own place when the texts are `width`
    /// wide, and not `file` as in the glyph (`scaler_x=middle`).
    fn fitted(self, width: f32, file: f32) -> Mat4 {
        match self {
            Self::Middle(own) => Mat4::from_scale(Vec3::new(width / own, 1., 1.)),
            Self::Left => Mat4::from_translation(Vec3::X * (file - width)),
            Self::Text | Self::Right => Mat4::IDENTITY,
        }
    }
}

/// A text on a plate, or a sign beside it, which has no layout.
#[derive(Clone, Debug)]
struct PlateText {
    key: String,
    /// Where its node stands on the plate.
    x: f32,
    layout: Option<osd::TextLayout>,
    bounds: [f32; 6],
}

/// Packs the texts of a plate from the right (`stacker_right=text`), each as
/// far before the next as their boxes stand apart: how far each one moves,
/// and how wide they are together. `texts` runs from the right, `span` gives
/// a text's own ends in its box; a sign fills its own.
fn pack_plate(texts: &[PlateText], span: impl Fn(&PlateText) -> Option<[f32; 2]>) -> (Vec<f32>, f32) {
    let (mut edge, mut boxed) = (0., 0.);
    let shifts = texts.iter().map(|text| {
        let [from, to] = span(text).unwrap_or([text.bounds[0], text.bounds[3]]);
        let end = edge - (boxed - (text.x + text.bounds[3])).max(0.);
        boxed = text.x + text.bounds[0];
        edge = end - (to - from);
        end - (text.x + to)
    }).collect();
    (shifts, -edge)
}

#[derive(Clone)]
struct RowMaterial {
    motion: usize,
    colour: Option<usize>,
    alpha: Option<usize>,
    glow: Option<usize>,
    /// An arrow's opacity with nothing behind it, on the chosen row and on
    /// another (`active_disable`, `disable`, 0x495900) [D].
    ends: Option<[f32; 2]>,
}

struct GlyphFocus {
    animation: osd::Animation,
    activate: osd::Event,
    deactivate: osd::Event,
}

impl GlyphFocus {
    fn new(animation: osd::Animation) -> MenuResult<Self> {
        Ok(Self {
            activate: animation.event("activate").ok_or("missing row activation")?.clone(),
            deactivate: animation.event("deactivate").ok_or("missing row deactivation")?.clone(),
            animation,
        })
    }

    fn frame(&self, cue: &mut Option<FocusCue>, selected: bool, now: f32) -> f32 {
        FocusCue::frame(cue, selected, now, self.animation.default_frame,
            &self.activate, &self.deactivate)
    }

    fn material(&self, motion: usize, id: &str) -> Option<RowMaterial> {
        let channel = |parameter| {
            self.animation.channels.iter().position(|channel| {
                channel.target.split_once('#') == Some((id, parameter))
            })
        };
        let colour = channel("DiffuseColour");
        let alpha = channel("Alpha");
        let glow = channel("GlowAmount");
        let after = |event| {
            crate::results_art::values_after(&self.animation, id, fe3d::Values::default(), event).map(|values| values.colour.w)
        };
        let ends = alpha.and_then(|_| Some([after("active_disable")?, after("disable")?]));
        (colour.is_some() || alpha.is_some() || glow.is_some()).then_some(RowMaterial {
            motion, colour, alpha, glow, ends,
        })
    }
}

fn row_animations(
    scenes: &[&osd::Scene<'_>; 2],
    trees: &[&pssg::Tree<'_>; 2],
) -> MenuResult<Vec<GlyphFocus>> {
    let mut animations = ROW_GLYPHS.into_iter().chain(ROW_PARTS).map(|glyph| {
        let name = format!("{glyph}_root");
        let (source, root) = scenes
            .iter()
            .enumerate()
            .find_map(|(i, scene)| Some((i, scene.node(&name)?)))
            .ok_or_else(|| format!("missing garage row glyph {glyph}"))?;
        Ok(scenes[source]
            .root_animations(trees[source], root)?
            .into_iter()
            .find(|animation| animation.event("activate").is_some())
            .cloned()
            .ok_or_else(|| format!("missing garage row activation {glyph}"))?)
    }).collect::<MenuResult<Vec<_>>>()?;
    join_links(&mut animations, trees[1])?;
    animations.into_iter().map(GlyphFocus::new).collect()
}

/// Adds the channels whose curves the animations keep in the persistent package.
fn join_links(animations: &mut [osd::Animation], persistent: &pssg::Tree<'_>) -> MenuResult<()> {
    let external = animations.iter().flat_map(|animation| &animation.external)
        .map(|channel| channel.channel.clone()).collect::<HashSet<_>>();
    if external.is_empty() {
        return Ok(());
    }
    let curves = osd::read_channel_curves(persistent, external.iter().map(String::as_str))?;
    for animation in animations {
        for link in animation.external.drain(..) {
            if link.package != "fePersistentDatabase.pssg" {
                return Err(format!("unloaded garage focus package {}", link.package).into());
            }
            animation.channels.push(osd::Channel {
                target: link.target,
                semantic: link.semantic,
                components: curves[link.channel.as_str()].clone(),
            });
        }
    }
    Ok(())
}

fn row_piece(
    scenes: &[&osd::Scene<'_>],
    placed: &[osd_glyph::Placed],
    index: usize,
    motions: &[GlyphFocus],
    material: &osd::Material,
) -> Option<RowPiece> {
    let node = |i: usize| &scenes[placed[i].scene].nodes[placed[i].node];
    let ancestors = || std::iter::successors(placed[index].parent, |&i| placed[i].parent);
    let (item, motion) = ancestors().find_map(|i| {
        let name = node(i).name();
        let (glyph, item) = name.strip_prefix("gadget/")?.split_once('=')?;
        let motion = ROW_GLYPHS.iter().position(|&candidate| candidate == glyph)?;
        Some((item, motion))
    })?;
    let animation = &motions[motion].animation;
    let translation = animation.channels.iter().position(|channel| {
        channel.semantic == osd::Semantic::Translation && channel.components.len() == 3
    })?;
    let animated = ancestors().find(|&i| crate::results_art::targets(&animation.channels[translation], node(i)))?;
    let parent = placed[animated]
        .parent
        .map_or(Mat4::IDENTITY, |i| Mat4::from_cols_array(&placed[i].world));
    let material = ancestors().find_map(|i| {
        let glyph = osd_glyph::instance_glyph(node(i).name())?;
        let part = ROW_PARTS.iter().position(|&candidate| candidate == glyph)? + ROW_GLYPHS.len();
        motions[part].material(part, &material.id)
    }).or_else(|| motions[motion].material(motion, &material.id));
    let arrow = ancestors().find_map(|i| node(i).name().strip_prefix("component/options_arrow=")).map(|side| side == "left");
    let node = node(index);
    let text = match node.name() {
        "text=header" => Some((node.text.clone()?, false)),
        "text=content" => Some((node.text.clone()?, true)),
        _ if node.text.is_none() => None,
        _ => return None,
    };
    Some(RowPiece {
        item: item.to_owned(),
        // The kit parts use a solid pill; the separate arrow and label
        // nodes are overlays, not part of its front/back shell.
        backplate: node.name() == "null=pill",
        arrow_sign: ancestors()
            .filter_map(|i| osd_glyph::instance_glyph(scenes[placed[i].scene].nodes[placed[i].node].name()))
            .find(|glyph| ["options_arrow", "pill_option_arrow"].iter().any(|own| glyph == own))
            == Some("options_arrow"),
        motion,
        translation,
        parent,
        material,
        arrow,
        bounds: node.bounds,
        text,
    })
}

/// Shared focus events of the authored `main_menu_button` gadget.
pub(crate) struct FocusArt {
    pub(crate) default: f32,
    pub(crate) activate: osd::Event,
    pub(crate) deactivate: osd::Event,
    pub(crate) header: [osd::Curve; 3],
    pub(crate) diffuse: [osd::Curve; 3],
    pub(crate) glow: osd::Curve,
}

impl FocusArt {
    pub(crate) fn read(animation: &osd::Animation) -> MenuResult<Self> {
        let channel = |name| animation.channels.iter().find(|channel| channel.target == name)
            .map(|channel| channel.components.as_slice())
            .ok_or_else(|| format!("no garage focus channel {name}"));
        let xyz = |name| {
            let [x, y, z, ..] = channel(name)? else { return Err(format!("invalid garage focus channel {name}")); };
            Ok([x.clone(), y.clone(), z.clone()])
        };
        Ok(Self {
            default: animation.default_frame,
            activate: animation.event("activate").ok_or("no garage activate event")?.clone(),
            deactivate: animation.event("deactivate").ok_or("no garage deactivate event")?.clone(),
            header: xyz("text=header")?,
            diffuse: xyz("matinst=main_menu_text#DiffuseColour")?,
            glow: channel("matinst=main_menu_text#GlowAmount")?.first()
                .ok_or("no garage focus glow curve")?.clone(),
        })
    }

    pub(crate) fn xyz(curves: &[osd::Curve; 3], frame: f32) -> Vec3 {
        Vec3::from_array(curves.each_ref().map(|curve| curve.sample(frame)))
    }

    pub(crate) fn frame(&self, cue: &mut Option<FocusCue>, selected: bool, now: f32) -> f32 {
        FocusCue::frame(cue, selected, now, self.default, &self.activate, &self.deactivate)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FocusCue {
    selected: bool,
    from: f32,
    started: f32,
}

impl FocusCue {
    fn frame(
        cue: &mut Option<Self>,
        selected: bool,
        now: f32,
        rest: f32,
        activate: &osd::Event,
        deactivate: &osd::Event,
    ) -> f32 {
        let frame = cue.map_or(rest, |cue| {
            let event = if cue.selected { activate } else { deactivate };
            event.at(cue.from, now - cue.started).0
        });
        if selected != cue.is_some_and(|cue| cue.selected) {
            *cue = Some(Self { selected, from: frame, started: now });
        }
        frame
    }
}

struct Screen {
    id: &'static str,
    zone: u8,
    mount: Mat4,
    slides: Vec<osd::Channel>,
    enter: osd::Event,
    exit: osd::Event,
    enter_back: osd::Event,
    exit_back: osd::Event,
    default_frame: f32,
    lights: fe3d::Lights,
    buttons: Vec<Button>,
    selection: usize,
    texts: Vec<Text>,
    race_items: Vec<String>,
    /// Where the page's data has each row, from the top.
    row_slots: Vec<(String, Vec3)>,
    race_rows: Vec<RaceDayRow>,
}

/// How far a row moves so that the rows a page shows stand without gaps: the
/// original's rows are in a stacker, which gives hidden ones no room.
fn closed_up(slots: &[(String, Vec3)], shown: &[&str], item: &str) -> Vec3 {
    let mut places: Vec<Vec3> = Vec::new();
    let mut taken: Vec<Vec3> = Vec::new();
    for (name, at) in slots {
        // Rows that stand in for one another have the same place.
        let new = |list: &[Vec3]| list.last().is_none_or(|last| (last.y - at.y).abs() > 0.1);
        if new(&places) {
            places.push(*at);
        }
        if shown.contains(&name.as_str()) && new(&taken) {
            taken.push(*at);
        }
        if name == item {
            return if taken.is_empty() { Vec3::ZERO } else { places[taken.len() - 1] - *at };
        }
    }
    Vec3::ZERO
}

struct Prepared {
    screens: Vec<Screen>,
    materials: Vec<osd::Material>,
    images: HashMap<String, Image>,
    reflection: Image,
    lights: HashMap<u8, fe3d::Lights>,
    focus: FocusArt,
    motions: Vec<GlyphFocus>,
    fonts: HashMap<String, osd_scene::Font>,
    pictures: preview::Pictures,
    rankings: Option<rankings::Art>,
    pages: Option<pages::Art>,
    designer: Option<designer::Art>,
}

/// Reads `font` of the front end into `fonts`, once.
fn load_font(path: &Path, fonts: &mut HashMap<String, osd_scene::Font>, font: &str) -> MenuResult<()> {
    if fonts.contains_key(font) {
        return Ok(());
    }
    let file = ["PSSG", "pssg"]
        .iter()
        .map(|ext| path.join(format!("frontend/fonts/{font}.{ext}")))
        .find(|p| game_fs::is_file(p))
        .ok_or_else(|| format!("missing font {font}"))?;
    let bytes = game_fs::read(file)?;
    fonts.insert(font.to_owned(), osd_scene::font(osd::read_font(&pssg::read_tree(&bytes)?)?));
    Ok(())
}

fn prepare(path: &Path, room_name: &str, labels: &Labels, race_day: bool) -> MenuResult<Prepared> {
    let read = |file: &str| game_fs::read(path.join(file));
    let source_bytes = read(crate::garage_world::DATABASE)?;
    let source_tree = pssg::read_tree(&source_bytes)?;
    let source = osd::read_scene(&source_tree)?;
    let persistent_bytes = read(PERSISTENT)?;
    let persistent_tree = pssg::read_tree(&persistent_bytes)?;
    let persistent = osd::read_scene(&persistent_tree)?;
    let button = persistent.node("main_menu_button_root").ok_or("no menu button gadget")?;
    let animations = persistent.root_animations(&persistent_tree, button)?;
    let focus = FocusArt::read(animations.into_iter().find(|animation| animation.event("activate").is_some())
        .ok_or("no garage button focus animation")?)?;
    // The player's packs (extra content) bring the maps of their tracks.
    let pack_bytes: Vec<_> = if race_day { grid_tools::extra_content::map_files() } else { Vec::new() }
        .iter()
        .filter_map(|file| read(file).ok())
        .collect();
    let pack_trees: Vec<_> = pack_bytes.iter().filter_map(|bytes| pssg::read_tree(bytes).ok()).collect();
    let packs: Vec<_> = pack_trees.iter().filter_map(|tree| osd::read_scene(tree).ok()).collect();
    let own = [&source, &persistent];
    let scenes: Vec<_> = own.into_iter().chain(&packs).collect();
    let motions = if race_day {
        row_animations(&own, &[&source_tree, &persistent_tree])?
    } else {
        Vec::new()
    };
    let room = source
        .node(&format!("{room_name}_root"))
        .ok_or("garage room root absent")?;
    let state_bytes = read("system/states.bin")?;
    let states = binxml::read(&state_bytes)?;
    let common = game_fs::read_to_string(path.join("frontend/persistentdatacommon.xml"))?;
    let params = game_fs::read_to_string(path.join("frontend/fe_paramcontrol.xml"))?;
    let no_record = labels.get("test_track_select_no_recorded_time");
    let personal_best = labels.get("free_race_text_pbest").replace("[PB]", no_record);
    let world_record = labels.get("free_race_text_wrecord").replace("[WR]", no_record);
    let mut fonts = HashMap::new();
    let mut screens = Vec::new();
    let mut materials = Vec::new();
    let mut material_indices = HashMap::new();
    let mut unsupported_preview_effects = HashSet::new();
    let menus: &[(u8, &'static str)] = if race_day { &RACE_DAY_MENUS } else { &MENUS };
    for &(zone, id) in menus {
        let mut definition = definition(&states, id)?;
        if id == OPTIONS && let Some(button) = definition.buttons.iter_mut().find(|b| b.link == BONUS) {
            button.link = PC_SETTINGS.into();
            definition.labels.remove(&(button.item.clone(), "subheader".into()));
            definition.labels.insert((button.item.clone(), "header".into()), crate::pc_settings::TITLE.into());
        }
        if !race_day && definition.buttons.is_empty() {
            return Err(format!("garage menu {id} has no selectable items").into());
        }
        // The two-button menu is in the persistent file, the others are not.
        let root_name = format!("{}_root", definition.glyph);
        let (home, glyph_root) = own.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&root_name)?)))
            .ok_or_else(|| format!("no {} root", definition.glyph))?;
        let home_tree = [&source_tree, &persistent_tree][home];
        let world_mount = mount(&source, room, zone, &definition.glyph, &common)?;
        let animations = scenes[home].root_animations(home_tree, glyph_root)?;
        let [animation] = animations.as_slice() else {
            return Err(format!("{id} expected one animation").into());
        };
        let mut slides: Vec<_> = animation
            .channels
            .iter()
            .filter(|c| c.semantic == osd::Semantic::Translation && c.components.len() == 3)
            .cloned()
            .collect();
        if slides.is_empty() {
            return Err(format!("{id} has no slide channel").into());
        }
        if !race_day {
            slides.truncate(1);
        }
        let enter = animation
            .event("enter")
            .ok_or_else(|| format!("{id} has no enter event"))?
            .clone();
        let exit = animation
            .event("exit")
            .ok_or_else(|| format!("{id} has no exit event"))?
            .clone();
        let mut placed = osd_glyph::expand_with(
            &own,
            home,
            glyph_root,
            &Mat4::IDENTITY.to_cols_array(),
            &|s, i| {
                let n = &scenes[s].nodes[i];
                let mut local = n.local;
                if s == home && slides.iter().any(|slide| crate::results_art::targets(slide, n)) {
                    // The GPU receives the animation separately from the other local axes.
                    local[12..15].fill(0.);
                }
                local
            },
        );
        if id == RACE_DAY_SELECT {
            preview::add_maps(&scenes, own.len(), &mut placed);
        }
        let mut texts = Vec::new();
        let mut title_bound = false;
        for (index, p) in placed.iter().enumerate() {
            let scene = scenes[p.scene];
            let node = &scene.nodes[p.node];
            let Some(render) = &node.render else {
                continue;
            };
            let name = node.name().strip_prefix("text=");
            let material = &scene.materials[render.material];
            let race_row = race_day.then(|| row_piece(&scenes, &placed, index, &motions, material)).flatten();
            let preview = (id == RACE_DAY_SELECT)
                .then(|| preview::preview_piece(&scenes, &placed, index)).flatten();
            let info = (id == RACE_DAY_OPTIONS).then(|| {
                let placed_at = |i: usize| &scenes[placed[i].scene].nodes[placed[i].node];
                let line = std::iter::successors(p.parent, |&i| placed[i].parent)
                    .find(|&i| placed_at(i).name() == "object/race_options_info=flashbacks")?;
                let end = (0..placed.len()).filter(|&i| placed[i].parent == placed[line].parent)
                    .map(|i| placed_at(i).local[12]).fold(f32::MIN, f32::max);
                let aside = end - placed_at(line).local[12];
                let text = name.map(|name| PlateText { key: name.into(), x: node.local[12], layout: node.text.clone(), bounds: node.bounds });
                Some(InfoPiece { part: PlatePart::of(node.name(), &node.bounds), text, aside })
            }).flatten();
            if race_day && race_row.is_none() && preview.is_none() && info.is_none() && name != Some("title") {
                continue;
            }
            let button = if race_day { None } else { p
                .parent
                .and_then(|parent| {
                    scenes[placed[parent].scene].nodes[placed[parent].node]
                        .name()
                        .rsplit_once('=')
                })
                .and_then(|(_, item)| {
                    definition
                        .buttons
                        .iter()
                        .position(|button| button.item == item)
                })
            };
            let label = name.and_then(|name| {
                let item = button.map_or(name, |index| &definition.buttons[index].item);
                definition.labels.get(&(item.to_owned(), name.to_owned()))
            });
            if race_row.is_none() && label.is_none() && preview.is_none() && info.is_none() {
                continue;
            }
            title_bound |= name == Some("title") && label.is_some();
            let Some(family) = fe3d::family(&material.effect) else {
                if preview.is_some() {
                    if unsupported_preview_effects.insert(material.effect.as_str()) {
                        warn!("Skipping Race Day preview pieces with unsupported material {}", material.effect);
                    }
                    continue;
                }
                return Err(format!("unknown garage material {}", material.effect).into());
            };
            let material_index = *material_indices
                .entry((p.scene, render.material))
                .or_insert_with(|| {
                    materials.push(material.clone());
                    materials.len() - 1
                });
            let mesh = if let Some(layout) = &node.text {
                load_font(path, &mut fonts, &layout.font)?;
                let text = osd_scene::text_mesh(
                    &fonts[&layout.font],
                    match preview {
                        Some(PreviewPiece::PersonalBest) => &personal_best,
                        Some(PreviewPiece::WorldRecord) => &world_record,
                        _ => label.map_or("", |label| labels.get(label)),
                    },
                    layout,
                    &node.bounds,
                );
                fe3d::mesh(&text, &node.bounds, family)
            } else {
                fe3d::mesh(&render.mesh, &node.bounds, family)
            };
            let translations = if race_day {
                let mut translations = Vec::new();
                let mut ancestor = Some(index);
                while let Some(index) = ancestor {
                    let target = &placed[index];
                    if target.scene == 0 {
                        let shape = target.parent.map_or(Mat4::IDENTITY, |i| Mat4::from_cols_array(&placed[i].world));
                        let node = &source.nodes[target.node];
                        for (i, _) in slides.iter().enumerate().filter(|(_, c)| crate::results_art::targets(c, node)) {
                            translations.push((i, shape));
                        }
                    }
                    ancestor = target.parent;
                }
                translations
            } else {
                // Main and GRID World use the existing whole-screen slide.
                vec![(0, Mat4::IDENTITY)]
            };
            texts.push(Text {
                mesh,
                solid: node.text.is_some(),
                shape: Mat4::from_cols_array(&p.world),
                material: material_index,
                button,
                focus_parent: p.parent.filter(|_| button.is_some() && name == Some("header"))
                    .map(|parent| Mat4::from_cols_array(&placed[parent].world)),
                translations,
                race_row,
                info,
                card: match preview {
                    Some(piece @ (PreviewPiece::PersonalBest | PreviewPiece::WorldRecord)) => node.text.clone()
                        .map(|layout| CardPiece::Record(layout, node.bounds, matches!(piece, PreviewPiece::WorldRecord))),
                    Some(PreviewPiece::CarImage) => Some(CardPiece::CarImage),
                    Some(PreviewPiece::RouteGrid) => Some(CardPiece::RouteGrid),
                    Some(PreviewPiece::Route(key)) => Some(CardPiece::Route(key.to_ascii_lowercase())),
                    _ => None,
                },
                #[cfg(test)]
                title: name == Some("title"),
            });
        }
        if !title_bound || (!race_day && texts.len() < definition.buttons.len() + 1) {
            return Err(format!("{id} did not bind each button and its title").into());
        }
        let lights = fe3d::Lights::read(&params, room_name, Some(&format!("zone_{zone:02}")))
            .ok_or("no garage lighting group")?;
        let race_items = texts.iter().filter_map(|text| {
            let piece = text.race_row.as_ref()?;
            let (_, value) = piece.text.as_ref()?;
            (!value).then(|| piece.item.clone())
        }).collect();
        let mut row_slots: Vec<(String, Vec3)> = texts.iter().filter_map(|text| {
            let piece = text.race_row.as_ref()?;
            piece.text.as_ref().is_some_and(|(_, value)| !value)
                .then(|| (piece.item.clone(), text.shape.w_axis.truncate()))
        }).collect();
        row_slots.sort_by(|a, b| b.1.y.total_cmp(&a.1.y));
        screens.push(Screen {
            id,
            zone,
            mount: world_mount,
            slides,
            enter_back: animation.event("enterback").cloned().unwrap_or_else(|| enter.clone()),
            exit_back: animation.event("exitback").cloned().unwrap_or_else(|| exit.clone()),
            enter,
            exit,
            default_frame: animation.default_frame,
            lights,
            buttons: definition.buttons,
            selection: 0,
            texts,
            race_items,
            row_slots,
            race_rows: Vec::new(),
        });
    }
    let bundle_bytes = read(BUNDLE)?;
    let bundle = pssg::read_tree(&bundle_bytes)?;
    // Without the table the text page stands for the rankings.
    let rankings = (!race_day)
        .then(|| rankings::read(path, &source, &persistent, &persistent_tree, (room, room_name), (common.as_str(), params.as_str()), &mut fonts))
        .and_then(|art| art.inspect_err(|error| warn!("No rankings table: {error}")).ok());
    let pages = (!race_day)
        .then(|| {
            let scenes = [(&source, &source_tree), (&persistent, &persistent_tree)];
            pages::read(path, scenes, (room, room_name), (common.as_str(), params.as_str()), &mut fonts)
        })
        .and_then(|art| art.inspect_err(|error| warn!("No glyph pages: {error}")).ok());
    let designer = (!race_day)
        .then(|| {
            let scenes = [(&source, &source_tree), (&persistent, &persistent_tree)];
            designer::read(path, scenes, (room, room_name), &params, &mut fonts)
        })
        .and_then(|art| art.inspect_err(|error| warn!("No designers: {error}")).ok());
    let texture_names: Vec<_> = materials
        .iter()
        .chain(rankings.iter().flat_map(|r| &r.materials))
        .chain(pages.iter().flat_map(|p| &p.materials))
        .chain(designer.iter().flat_map(designer::Art::materials))
        .flat_map(|m| ["TDirt1", "TPattern", "TDiffuseMap"].map(|slot| m.texture(slot)))
        .flatten()
        .map(str::as_bytes)
        .chain(rankings.iter().flat_map(|_| rankings::flags(&bundle)))
        .collect();
    let mut images = HashMap::new();
    let mut take = |bundle: &pssg::Tree<'_>, names: &[&[u8]]| -> MenuResult<()> {
        for tex in texture::read_named(bundle, names)? {
            let (dds, _) = tex.validated_dds();
            let sampler = osd_scene::sampler(texture::wrap(bundle, tex.id)?);
            let image =
                crate::texture_upload::image_linear_ui(&dds, sampler, RenderAssetUsages::RENDER_WORLD)?;
            images.insert(String::from_utf8_lossy(tex.id).into_owned(), image);
        }
        Ok(())
    };
    take(&bundle, &texture_names)?;
    if pages.is_some() || designer.is_some() {
        let bytes = read(pages::PICTURES)?;
        let tree = pssg::read_tree(&bytes)?;
        take(&tree, &pages::pictures(&tree))?;
        take(&tree, &designer::pictures(&tree))?;
    }
    let cube_bytes = read(&format!("frontend/b_{room_name}.pssg"))?;
    let cube_tree = pssg::read_tree(&cube_bytes)?;
    let cubes = osd::read_cubemaps(&cube_tree)?;
    let cube = cubes
        .iter()
        .find(|cube| cube.id == "ref_garage_soft.dds")
        .ok_or("no garage reflection cube")?;
    let mut reflection = osd_scene::cube(cube);
    reflection.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    let lights = (1..=23)
        .filter_map(|zone| Some((zone, fe3d::Lights::read(&params, room_name, Some(&format!("zone_{zone:02}")))?)))
        .collect();
    Ok(Prepared {
        screens,
        materials,
        images,
        reflection,
        lights,
        focus,
        motions,
        fonts,
        pictures: if race_day {
            preview::Pictures::load(path).unwrap_or_else(|error| {
                warn!("Race Day preview textures unavailable: {error}");
                preview::Pictures::default()
            })
        } else {
            preview::Pictures::default()
        },
        rankings,
        pages,
        designer,
    })
}

#[derive(Component, Clone)]
struct Label {
    screen: &'static str,
    shape: Mat4,
    button: Option<usize>,
    focus_parent: Option<Mat4>,
    focus: Option<FocusCue>,
    material_focus: Option<FocusCue>,
    translations: Vec<(usize, Mat4)>,
    race_row: Option<RowPiece>,
    info: Option<InfoPiece>,
    /// A lap record's line; true for the world record.
    best_layout: Option<(osd::TextLayout, [f32; 6], bool)>,
    last_text: String,
    car_picture: bool,
    main_hit: Option<(usize, [f32; 6])>,
}

/// Screens whose words take clicks.
fn pressable(id: &str) -> bool {
    matches!(id, "g_main" | CAREER | TEAM | OPTIONS | DRIVING | DRIVING_FEEDBACK)
}

/// The plates of Race Day's first page, from the top. They are one gadget in
/// six places, so any row can stand on any of them.
pub(crate) const RACE_DAY_PLATES: [&str; 6] = ["discipline", "car", "track_select", "track_type", "laps", "team"];

/// The mark that a page has more rows than plates, beside the first plate
/// (rows above) or the last one (true, rows below).
#[derive(Component)]
pub(crate) struct MoreRows(pub(crate) bool);

/// Invisible Bevy UI button placed over the animated garage row.
#[derive(Component)]
pub(crate) struct GarageHit(pub(crate) usize);

/// What shines on the letters of a garage: each zone's lights, and the room
/// the metal mirrors. For the pages that write their own headings
/// (metal_letters.rs).
#[derive(Resource)]
pub(crate) struct Air {
    pub(crate) lights: HashMap<u8, fe3d::Lights>,
    pub(crate) mirror: Handle<Image>,
}

#[derive(Resource)]
pub(crate) struct Menu {
    /// The number and the words of the line under Race Options, and their
    /// width in the file; the texts as they are now, words first.
    info_texts: Vec<PlateText>,
    info_width: f32,
    info_line: Option<[String; 2]>,
    /// The shown page has rows above and below its plates.
    more_rows: [bool; 2],
    screens: Vec<Screen>,
    active: Option<&'static str>,
    entered: f32,
    outgoing: Option<&'static str>,
    requested_page: Option<&'static str>,
    backwards: bool,
    focus: FocusArt,
    motions: Vec<GlyphFocus>,
    fonts: HashMap<String, osd_scene::Font>,
    preview: Option<RaceDayPreview>,
    pub(crate) visible: bool,
    /// Under a question: the words stay, and none is chosen [M].
    pub(crate) asleep: bool,
    /// Another screen covers the words (text_layers.rs); when it closes they
    /// come in as on the original's way back.
    returning: bool,
}

impl Menu {
    pub(crate) fn race_day_page(&mut self, page: &'static str, backwards: bool) {
        self.requested_page = Some(page);
        self.backwards = backwards;
    }

    pub(crate) fn bind_race_day_rows(&mut self, page: &str, rows: Vec<RaceDayRow>) {
        if let Some(screen) = self.screens.iter_mut().find(|screen| screen.id == page) {
            screen.race_rows = rows;
        }
    }

    pub(crate) fn bind_more_rows(&mut self, above: bool, below: bool) {
        self.more_rows = [above, below];
    }

    pub(crate) fn has_race_day_row(&self, page: &str, item: &str) -> bool {
        self.screens.iter().find(|screen| screen.id == page)
            .is_some_and(|screen| screen.race_items.iter().any(|candidate| candidate == item))
    }

    pub(crate) fn has_info_line(&self) -> bool {
        self.info_texts.len() == 2
    }

    pub(crate) fn bind_info_line(&mut self, line: Option<[String; 2]>) {
        self.info_line = line;
    }

    pub(crate) fn bind_preview(&mut self, preview: RaceDayPreview) {
        self.preview = Some(preview);
    }

    /// How many buttons the longest screen with clickable words has.
    pub(crate) fn main_button_count(&self) -> usize {
        self.screens.iter().filter(|s| pressable(s.id)).map(|s| s.buttons.len()).max().unwrap_or(0)
    }

    /// The page the words show where the camera stands: `None` for the first
    /// screen of its zone. A new page starts at its first button, one that
    /// `backwards` returns to at the button that was left.
    pub(crate) fn open(&mut self, page: Option<&'static str>, backwards: bool) {
        self.requested_page = page;
        self.backwards = backwards;
        if !backwards && let Some(screen) = self.screens.iter_mut().find(|s| s.id == page.unwrap_or(OPTIONS)) {
            screen.selection = 0;
        }
    }

    /// Shows `page` from now on; nothing changes when it is open already.
    pub(crate) fn show(&mut self, page: Option<&'static str>) {
        if self.requested_page != page {
            self.open(page, page.is_none());
        }
    }

    /// A page of its zone is open that is not the zone's first screen.
    pub(crate) fn deeper(&self) -> bool {
        self.requested_page.is_some()
    }

    fn on(&mut self, zone: u8) -> Option<&mut Screen> {
        let page = self.requested_page;
        self.screens.iter_mut().find(|s| s.zone == zone && page.is_none_or(|page| s.id == page))
    }

    /// Like the Race Day rows: focus on the first press, activate on a
    /// press on the focused row. Ignore stale presses from another page.
    pub(crate) fn press_main(&mut self, index: usize) -> Option<bool> {
        let active = self.active.filter(|id| self.visible && pressable(id))?;
        let screen = self.screens.iter_mut().find(|s| s.id == active)?;
        screen.buttons.get(index)?;
        let activate = screen.selection == index;
        screen.selection = index;
        trace!("Garage press screen={active} row={index} activate={activate}");
        Some(activate)
    }

    pub(crate) fn selected_link(&self, zone: u8) -> Option<&str> {
        let page = self.requested_page;
        let screen = self.screens.iter().find(|s| s.zone == zone && page.is_none_or(|page| s.id == page))?;
        screen.buttons.get(screen.selection).map(|button| button.link.as_str())
    }

    /// Selects the button of `zone` that links to `link`; false if none does.
    pub(crate) fn select_link(&mut self, zone: u8, link: &str) -> bool {
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.zone == zone) else { return false };
        let Some(at) = screen.buttons.iter().position(|button| button.link == link) else { return false };
        screen.selection = at;
        true
    }

    pub(crate) fn step(&mut self, zone: u8, up: bool, down: bool) -> bool {
        let Some(screen) = self.on(zone) else { return false };
        let previous = screen.selection;
        let count = screen.buttons.len();
        screen.selection = (previous + count + usize::from(down) - usize::from(up)) % count;
        screen.selection != previous
    }
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    room: &str,
    diagnostic: bool,
    race_day: bool,
) -> MenuResult<()> {
    let Prepared {
        mut screens,
        materials,
        images,
        reflection,
        lights,
        focus,
        motions,
        fonts,
        pictures,
        rankings,
        pages,
        designer,
    } = prepare(root, room, &Labels::load(root), race_day)?;
    fe3d::plugin(app);
    let world = app.world_mut();
    let reflection = world.resource_mut::<Assets<Image>>().add(reflection);
    world.insert_resource(Air { lights, mirror: reflection.clone() });
    let textures: HashMap<_, _> = images
        .into_iter()
        .map(|(name, image)| (name, world.resource_mut::<Assets<Image>>().add(image)))
        .collect();
    let route_grid = pictures.image(preview::ROUTE_GRID)
        .map(|image| world.resource_mut::<Assets<Image>>().add(image));
    let mut preview_bank = preview::Bank::new(pictures);
    let info = || screens.iter().flat_map(|s| &s.texts).filter_map(|t| t.info.as_ref());
    let mut info_texts: Vec<PlateText> = info().filter_map(|piece| piece.text.clone()).collect();
    info_texts.sort_by(|a, b| b.x.total_cmp(&a.x));
    let info_width = info().find_map(|piece| match piece.part { PlatePart::Middle(width) => Some(width), _ => None }).unwrap_or(0.);
    for screen in &mut screens {
        for text in screen.texts.drain(..) {
            let material = &materials[text.material];
            let texture = |param| {
                material
                    .texture(param)
                    .and_then(|id| textures.get(id))
                    .cloned()
                    .unwrap_or_default()
            };
            let mut render_material = fe3d::Fe3dMaterial {
                shadow: Handle::default(),
                two_sided: false,
                cull_back_faces: text.race_row.as_ref().is_some_and(|piece| piece.backplate)
                    || text.info.as_ref().is_some_and(|piece| piece.text.is_none()),
                solid: text.solid,
                // The card's text is a foreground layer. Centre depth varies
                // with the camera angle and can put the opaque map over it.
                sort_bias: match &text.card {
                    Some(CardPiece::Record(..)) => f32::INFINITY,
                    // The line's words lie on its plate.
                    _ => text.info.as_ref().map_or(0., |piece| if piece.text.is_some() { 3. } else { 1. }),
                },
                reflection: reflection.clone(),
                dirt: texture("TDirt1"),
                pattern: texture("TPattern"),
                diffuse: texture("TDiffuseMap"),
                values: fe3d::values(material).expect("known front-end family"),
                constants: screen.lights.constants(None, None, 0.),
            };
            let mut label = Label {
                // Use the localized mesh, not the template text box. The
                // latter extends well past the end of short labels.
                main_hit: text.button.filter(|_| pressable(screen.id)).and_then(|index| {
                    let aabb = bevy::camera::primitives::MeshAabb::compute_aabb(&text.mesh)?;
                    let lo = aabb.center - aabb.half_extents;
                    let hi = aabb.center + aabb.half_extents;
                    Some((index, [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]))
                }),
                best_layout: None,
                screen: screen.id,
                shape: text.shape,
                button: text.button,
                focus_parent: text.focus_parent,
                focus: None,
                material_focus: None,
                translations: text.translations,
                race_row: text.race_row,
                info: text.info,
                last_text: String::new(),
                car_picture: matches!(text.card, Some(CardPiece::CarImage)),
            };
            match text.card {
                Some(CardPiece::Record(layout, bounds, world)) => {
                    label.best_layout = Some((layout, bounds, world));
                }
                Some(CardPiece::Route(key)) => {
                    preview_bank.add_route(key, label, text.mesh, render_material);
                    continue;
                }
                Some(CardPiece::RouteGrid) => {
                    let Some(grid) = route_grid.as_ref() else { continue };
                    render_material.diffuse = grid.clone();
                }
                _ => {}
            }
            let mesh = world.resource_mut::<Assets<Mesh>>().add(text.mesh);
            let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(render_material);
            if label.car_picture {
                preview_bank.car_material = Some(handle.clone());
            }
            world.spawn((
                label,
                crate::text_layers::TextLayer::Menu,
                Mesh3d(mesh),
                MeshMaterial3d(handle),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
    app.insert_resource(Menu {
        info_texts,
        info_width,
        info_line: None,
        more_rows: [false; 2],
        screens,
        active: None,
        entered: 0.,
        outgoing: None,
        requested_page: race_day.then_some(RACE_DAY_SELECT),
        backwards: false,
        focus,
        motions,
        fonts,
        visible: true,
        asleep: false,
        preview: None,
        returning: false,
    })
    // After every screen has opened or closed, so no frame shows two.
    .add_systems(
        PostUpdate,
        draw.after(crate::text_layers::TextLayers)
            .before(bevy::ui::UiSystems::Prepare)
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems),
    );
    crate::text_layers::install(app);
    if let Some(art) = rankings {
        rankings::install(app, art, &textures, &reflection);
    }
    if let Some(art) = pages {
        pages::install(app, art, &textures, &reflection);
    }
    if let Some(art) = designer {
        designer::install(app, art, &textures, &reflection);
    }
    if race_day {
        app.insert_resource(preview_bank)
            .add_systems(Update, preview::update.after(GarageCameraUpdate));
    }
    if diagnostic {
        app.add_systems(Update, navigate.before(GarageCameraUpdate));
    }
    Ok(())
}

fn navigate(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<Menu>,
    mut camera: ResMut<GarageCamera>,
) {
    let zone = camera.zone();
    if keys.just_pressed(KeyCode::Enter) && menu.selected_link(zone) == Some("career")
    {
        camera.enter_zone(2, false);
    } else if keys.just_pressed(KeyCode::Escape) && zone == 2 {
        camera.enter_zone(1, false);
    } else {
        menu.step(zone, keys.just_pressed(KeyCode::ArrowUp), keys.just_pressed(KeyCode::ArrowDown));
    }
}

type SceneCamera<'w, 's> = Single<
    'w,
    's,
    (&'static Camera, &'static Transform),
    (With<crate::ViewerCamera>, Without<Label>),
>;

#[allow(clippy::too_many_arguments)]
fn draw(
    time: Res<Time>,
    camera: Res<GarageCamera>,
    mut menu: ResMut<Menu>,
    mut labels: Query<(
        &mut Label,
        &mut Transform,
        &mut Visibility,
        &mut Mesh3d,
        &MeshMaterial3d<fe3d::Fe3dMaterial>,
    )>,
    mut hits: Query<(&GarageHit, &mut Node)>,
    mut marks: Query<(&MoreRows, &mut Node), Without<GarageHit>>,
    viewer: Option<SceneCamera<'_, '_>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    covered: Res<crate::text_layers::Covered>,
) {
    let now = time.elapsed_secs();
    let zone = camera.zone();
    let covered = covered.hides(crate::text_layers::TextLayer::Menu);
    if covered {
        // Gone at once: words on their way out would show under the text.
        menu.active = None;
        menu.outgoing = None;
        menu.returning = true;
    }
    let active_screen = if covered || !menu.visible {
        None
    } else if let Some(page) = menu.requested_page {
        warmup.is_none_or(|warmup| warmup.ready()).then_some(page)
    } else {
        menu.screens.iter().find(|screen| screen.zone == zone).map(|screen| screen.id)
    };
    if active_screen != menu.active {
        // The first page after a cover comes back; later ones go forward.
        menu.returning &= menu.active.is_none();
        menu.outgoing = menu.active;
        menu.active = active_screen;
        menu.entered = now;
    }
    let elapsed = now - menu.entered;
    let active: Vec<_> = menu
        .screens
        .iter()
        .filter_map(|screen| {
            let enter = if menu.backwards || menu.returning { &screen.enter_back } else { &screen.enter };
            let exit = if menu.backwards { &screen.exit_back } else { &screen.exit };
            let frame = if Some(screen.id) == active_screen {
                enter.at(screen.default_frame, elapsed).0
            } else if menu.outgoing == Some(screen.id) {
                let held = screen
                    .enter
                    .at(
                        screen.default_frame,
                        screen.enter.seconds(screen.default_frame),
                    )
                    .0;
                if elapsed >= exit.seconds(held) {
                    return None;
                }
                exit.at(held, elapsed).0
            } else {
                return None;
            };
            Some((screen, frame))
        })
        .collect();
    let viewport = viewer.as_ref().and_then(|viewer| viewer.0.logical_viewport_rect());
    let mut hit_areas = HashMap::<usize, Rect>::new();
    for (mut label, mut transform, mut shown, mut mesh, material) in &mut labels {
        let label = &mut *label;
        let Some(&(screen, page_frame)) = active.iter().find(|(screen, _)| screen.id == label.screen)
        else {
            *shown = Visibility::Hidden;
            label.focus = None;
            label.material_focus = None;
            continue;
        };
        let row = label.race_row.as_ref().and_then(|piece| {
            Some((piece, screen.race_rows.iter().find(|row| row.item == piece.item)?))
        });
        if label.race_row.is_some() && row.is_none_or(|(piece, row)| piece.arrow_sign && row.fixed) {
            *shown = Visibility::Hidden;
            label.focus = None;
            label.material_focus = None;
            continue;
        }
        if label.info.is_some() && (menu.info_line.is_none() || !menu.has_info_line()) {
            *shown = Visibility::Hidden;
            continue;
        }
        if label.car_picture && materials.get(&material.0).is_none_or(|m| m.diffuse == Handle::default()) {
            *shown = Visibility::Hidden;
            continue;
        }
        *shown = Visibility::Visible;
        let mut shape = label.shape;
        let page_offset: Vec3 = label.translations.iter().map(|&(i, parent)| {
            let components = &screen.slides[i].components;
            parent.transform_vector3(Vec3::new(
                components[0].sample(page_frame),
                components[1].sample(page_frame),
                components[2].sample(page_frame),
            ))
        }).sum();
        let selected_page = active_screen == Some(label.screen) && !menu.asleep;
        let main_frame = label.focus_parent.map(|parent| {
            let selected = selected_page && label.button == Some(screen.selection);
            let frame = menu.focus.frame(&mut label.focus, selected, now);
            let offset = FocusArt::xyz(&menu.focus.header, frame)
                - FocusArt::xyz(&menu.focus.header, menu.focus.default);
            shape = Mat4::from_translation(parent.transform_vector3(offset)) * shape;
            frame
        });
        let mut material = materials.get_mut(&material.0);
        let mut dynamic_text = label.best_layout.as_ref().zip(menu.preview.as_ref())
            .map(|((layout, bounds, world), preview)| (layout, if *world { &preview.world_record } else { &preview.personal_best }, bounds));
        if let Some((piece, line)) = label.info.as_ref().zip(menu.info_line.as_ref()) {
            let text = |text: &PlateText| &line[usize::from(text.key == "info_content")];
            let (shifts, width) = pack_plate(&menu.info_texts, |own| {
                let layout = own.layout.as_ref()?;
                Some(osd_scene::text_span(&menu.fonts[&layout.font], text(own), layout, &own.bounds))
            });
            let own = piece.text.as_ref().and_then(|own| menu.info_texts.iter().position(|text| text.key == own.key));
            let shift = piece.aside + own.map_or(0., |at| shifts[at]);
            shape *= Mat4::from_translation(Vec3::X * shift) * piece.part.fitted(width, menu.info_width);
            let rows: Vec<&str> = screen.race_rows.iter().map(|row| row.item).collect();
            if let Some((last, _)) = screen.row_slots.last() {
                shape = Mat4::from_translation(closed_up(&screen.row_slots, &rows, last)) * shape;
            }
            if let Some(PlateText { layout: Some(layout), bounds, .. }) = &piece.text {
                let own = piece.text.as_ref().expect("matched above");
                dynamic_text = Some((layout, text(own), bounds));
            }
        }
        if let Some((piece, row)) = row {
            let shown_rows: Vec<&str> = screen.race_rows.iter().map(|row| row.item).collect();
            shape = Mat4::from_translation(closed_up(&screen.row_slots, &shown_rows, &piece.item)) * shape;
            let motion = &menu.motions[piece.motion];
            let default = motion.animation.default_frame;
            let selected = selected_page && row.selected;
            let frame = motion.frame(&mut label.focus, selected, now);
            let curves = &motion.animation.channels[piece.translation].components;
            let at = |key| Vec3::new(curves[0].sample(key), curves[1].sample(key), curves[2].sample(key));
            shape = Mat4::from_translation(piece.parent.transform_vector3(at(frame) - at(default))) * shape;
            if let Some(material) = material.as_deref_mut() {
                if let Some(binding) = &piece.material {
                    let motion = &menu.motions[binding.motion];
                    let frame = motion.frame(&mut label.material_focus, selected, now);
                    let channels = &motion.animation.channels;
                    if let Some(channel) = binding.colour {
                        for (i, curve) in channels[channel].components.iter().take(3).enumerate() {
                            material.values.colour[i] = curve.sample(frame);
                        }
                    }
                    if let Some(channel) = binding.alpha {
                        let ended = piece.arrow.is_some_and(|left| row.ends[usize::from(!left)]);
                        material.values.colour.w = match binding.ends.filter(|_| ended) {
                            Some([chosen, other]) => if selected { chosen } else { other },
                            None => channels[channel].components[0].sample(frame),
                        };
                    }
                    if let Some(channel) = binding.glow {
                        material.values.a.x = channels[channel].components[0].sample(frame);
                    }
                }
                if let Some((layout, value)) = &piece.text {
                    let text = if *value { &row.value } else { &row.header };
                    dynamic_text = Some((layout, text, &piece.bounds));
                }
            }
        }
        if let Some((layout, text, bounds)) = dynamic_text
            && label.last_text != *text
            && let Some(material) = material.as_deref()
        {
            let glyphs = osd_scene::text_mesh(&menu.fonts[&layout.font], text, layout, bounds);
            mesh.0 = meshes.add(fe3d::mesh(&glyphs, bounds, material.values.a.y as u32));
            label.last_text.clone_from(text);
            if label.best_layout.is_some() {
                log_line!("raceday_record text={text:?}");
            }
        }
        let world = screen.mount * Mat4::from_translation(page_offset) * shape;
        *transform = Transform::from_matrix(world);
        let hit = row.filter(|(piece, _)| piece.text.is_none())
            .map(|(piece, row)| (row.index, piece.bounds))
            .or(label.main_hit);
        if selected_page
            && let Some((index, local)) = hit
            && let Some(viewer) = viewer.as_ref()
            && let Some(bounds) = viewport
        {
            let view = GlobalTransform::from(*viewer.1);
            let [x0, y0, _, x1, y1, z] = local;
            for corner in [Vec3::new(x0, y0, z), Vec3::new(x0, y1, z),
                Vec3::new(x1, y0, z), Vec3::new(x1, y1, z)] {
                if let Ok(point) = viewer.0.world_to_viewport(&view, world.transform_point3(corner)) {
                    let point = (point - bounds.min) / bounds.size();
                    let rect = Rect::from_corners(point, point);
                    hit_areas.entry(index).and_modify(|area| *area = area.union(rect)).or_insert(rect);
                }
            }
        }
        if let Some(mut material) = material {
            if let Some(frame) = main_frame {
                material.values.colour = FocusArt::xyz(&menu.focus.diffuse, frame).extend(material.values.colour.w);
                material.values.a.x = menu.focus.glow.sample(frame);
            }
            // [M] Its lights stand in the room, although `d1_locked` is set:
            // turned with the camera, Driving Options is far too dark.
            material.constants = screen.lights.constants(None, None, 0.);
            // The garage stands here at a hundredth of its size.
            material.constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
        }
    }
    // In the free room left of the first and the last plate. Neither is the
    // chosen one, which stands out further, while there are rows beyond it.
    let by_height = |a: &&Rect, b: &&Rect| a.min.y.total_cmp(&b.min.y);
    for (&MoreRows(below), mut node) in &mut marks {
        let plate = if below { hit_areas.values().max_by(by_height) } else { hit_areas.values().min_by(by_height) };
        let Some(plate) = plate.filter(|_| menu.more_rows[usize::from(below)]) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        node.display = Display::Flex;
        node.left = percent(plate.min.x * 100.);
        node.top = percent(plate.center().y * 100.);
        node.height = percent(plate.height() * 40.);
    }
    for (hit, mut node) in &mut hits {
        let Some(area) = hit_areas.get(&hit.0) else {
            node.display = Display::None;
            continue;
        };
        let size = area.size() * 100.;
        let left = percent(area.min.x * 100.);
        let top = percent(area.min.y * 100.);
        if node.display == Display::None || node.left != left || node.top != top {
            trace!("Garage row {} hit rectangle {:?}", hit.0, area);
        }
        node.display = Display::Flex;
        node.left = left;
        node.top = top;
        node.width = percent(size.x);
        node.height = percent(size.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn race_day_binds_each_title_to_its_page_translation_and_mount() {
        let install = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&install);
        for room in 1..=3 {
            let prepared = prepare(&install, &format!("garage_{room:02}"), &labels, true).unwrap();
            assert_eq!(prepared.screens.len(), RACE_DAY_MENUS.len());
            for (screen, &(zone, id)) in prepared.screens.iter().zip(&RACE_DAY_MENUS) {
                assert_eq!((screen.zone, screen.id), (zone, id));
                let title = screen.texts.iter().find(|piece| piece.title).expect("page title");
                assert_eq!(title.translations.len(), 1, "{id}");
                let target = &screen.slides[title.translations[0].0].target;
                let expected = match id {
                    RACE_DAY_SELECT => "text=title",
                    RACE_DAY_OPTIONS => "stacker_top=options",
                    _ => "helper=anim",
                };
                assert_eq!(target, expected);
                assert_ne!(screen.exit.at(1., 0.5).0, screen.exit_back.at(1., 0.5).0);
                let items: &[&str] = match id {
                    RACE_DAY_SELECT => &RACE_DAY_PLATES,
                    RACE_DAY_OPTIONS => &["difficulty", "gridpos", "driveraids", "race"],
                    _ => &["traction", "gearbox", "brake", "steering"],
                };
                // The rows the page shows stand one pitch apart (Race Options
                // had a gap for the two rows it never has).
                let ys: Vec<f32> = items.iter().map(|item| {
                    let slot = screen.row_slots.iter().find(|(name, _)| name == item).unwrap().1;
                    (slot + closed_up(&screen.row_slots, items, item)).y
                }).collect();
                let steps: Vec<f32> = ys.windows(2).map(|y| y[0] - y[1]).collect();
                // Race Day's rows have mounts of their own: no slots, no gap.
                let mounted = screen.row_slots.iter().all(|(_, at)| at.y == screen.row_slots[0].1.y);
                assert_eq!(mounted, id == RACE_DAY_SELECT, "{id}: {:?}", screen.row_slots);
                assert!(steps.iter().all(|s| mounted && *s == 0. || *s > 0. && (s / steps[0] - 1.).abs() < 0.05), "{id}: {steps:?}");
                for item in items {
                    assert!(screen.race_items.iter().any(|name| name == item), "{id}: {item}");
                    assert!(screen.texts.iter().any(|text| text.race_row.as_ref()
                        .is_some_and(|piece| piece.item == *item && piece.backplate)), "{id}: {item}");
                    // Both signs of a row with a value, and never its plates or words.
                    let signs: Vec<_> = screen.texts.iter().filter_map(|text| text.race_row.as_ref())
                        .filter(|piece| piece.item == *item && piece.arrow_sign).collect();
                    let steps = !["driveraids", "race"].contains(item);
                    assert_eq!(signs.len() >= 2, steps, "{id}: {item} has {} arrow signs", signs.len());
                    assert!(signs.iter().all(|piece| !piece.backplate && piece.text.is_none()), "{id}: {item}");
                }
                let info = || screen.texts.iter().filter_map(|text| text.info.as_ref());
                let [words, plates] = [info().filter(|i| i.text.is_some()).count(), info().filter(|i| i.text.is_none()).count()];
                assert_eq!([words, plates], if id == RACE_DAY_OPTIONS { [2, 3] } else { [0, 0] }, "{id}: flashback line and its plate");
                if id == RACE_DAY_OPTIONS {
                    // [M] In the original's picture the number ends at the
                    // rows' right edge, a little over one row below the last.
                    let (at, number) = screen.texts.iter().find_map(|text| {
                        let info = text.info.as_ref()?;
                        Some((text.shape, info.text.as_ref().filter(|own| own.key == "info_content")?.bounds[3] + info.aside))
                    }).unwrap();
                    let end = at.transform_point3(Vec3::new(number, 0., 0.));
                    let plate = screen.texts.iter().filter_map(|text| Some((text.shape, text.race_row.as_ref().filter(|piece| piece.item == "race" && piece.backplate)?)))
                        .map(|(at, piece)| at.transform_point3(Vec3::new(piece.bounds[3], 0., 0.)).x).fold(f32::MIN, f32::max);
                    let last = screen.row_slots.last().unwrap();
                    assert_eq!(last.0, "race");
                    let below = (last.1.y - end.y) / steps[0];
                    assert!((end.x - plate).abs() < 1.5 && (0.8..1.6).contains(&below), "room {room}: ends at {} beside {plate}, {below} rows below", end.x);
                }
                if id == RACE_DAY_SELECT {
                    for personal in [true, false] {
                        let record = screen.texts.iter().filter(|piece| match &piece.card {
                            Some(CardPiece::Record(_, _, world)) => personal != *world,
                            _ => false,
                        }).collect::<Vec<_>>();
                        assert_eq!(record.len(), 1, "room {room}: personal={personal}");
                        // drawable() substitutes a three-vertex degenerate
                        // triangle for an empty glyph run.
                        assert!(record[0].mesh.count_vertices() > 3, "room {room}: empty record");
                    }
                    let ramp_routes: HashSet<_> = screen.texts.iter().filter_map(|piece| {
                        let Some(CardPiece::Route(route)) = &piece.card else { return None };
                        (fe3d::family(&prepared.materials[piece.material].effect) == Some(fe3d::RAMP))
                            .then_some(route.as_str())
                    }).collect();
                    assert!(ramp_routes.len() >= 92, "room {room}: only {} route ramps", ramp_routes.len());
                    assert!(["don_0", "nurburg_0", "le_mans_0"].iter().all(|route| ramp_routes.contains(route)));
                    for value in screen.texts.iter().filter_map(|text| text.race_row.as_ref())
                        .filter(|piece| piece.text.as_ref().is_some_and(|(_, value)| *value))
                    {
                        let material = value.material.as_ref().expect("authored value tint");
                        let focus = &prepared.motions[material.motion];
                        let colour = &focus.animation.channels[material.colour.unwrap()].components[0];
                        let settled = |event: &osd::Event| {
                            colour.sample(event.at(focus.animation.default_frame, 1.).0)
                        };
                        assert!((settled(&focus.activate) - 0.1).abs() < 1e-5);
                        assert!((settled(&focus.deactivate) - 0.82745105).abs() < 1e-5);
                    }
                }
            }
        }
    }

    #[test]
    fn the_flashback_words_end_right_before_the_number() {
        // A number of 1 in a box of 9, words of 18 in a box of 26, 0.5 apart.
        let text = |x: f32, wide: f32| PlateText { key: String::new(), x, layout: None, bounds: [0., 0., 0., wide, 1., 0.] };
        let mut texts = [text(-9., 9.), text(-35.5, 26.)];
        let span = |own: &PlateText| Some(if own.bounds[3] == 9. { [0., 1.] } else { [0., 18.] });
        let (shifts, width) = pack_plate(&texts, span);
        assert_eq!((shifts, width), (vec![8., 16.], 19.5));
        // The plate's middle and its left end follow.
        let middle = PlatePart::of("scalee=pill_middle", &[-35.5, 0., 0., 0., 2., 0.]);
        assert!((middle.fitted(width, 35.5).transform_point3(Vec3::X * -35.5).x + 19.5).abs() < 1e-4);
        assert_eq!(PlatePart::Left.fitted(width, 35.5).w_axis.x, 16.);
        texts[1].x = -34.;
        assert_eq!(pack_plate(&texts, span).1, 19., "boxes that overlap leave no room");
    }

    #[test]
    fn hidden_rows_leave_no_gap() {
        let slots: Vec<(String, Vec3)> = [("a", 9.), ("b", 6.), ("b2", 6.), ("c", 3.), ("d", 0.)]
            .map(|(name, y)| (name.to_owned(), Vec3::new(0., y, 0.))).into();
        let y = |shown: &[&str], item: &str| closed_up(&slots, shown, item).y;
        assert_eq!((y(&["a", "b", "c", "d"], "d"), y(&["a", "d"], "d"), y(&["a", "b2", "d"], "d")), (0., 6., 3.));
        assert_eq!((y(&["c", "d"], "c"), y(&["a", "b2", "d"], "b2")), (6., 0.));
    }

    /// The 3D words of the main menu are gone in the frame another screen
    /// opens over them, without their way out, and back when it closes.
    fn words_leave_and_return(install: &Path, room: &str, menu: Menu) {
        use crate::text_layers::{TextLayer, TextLayers, install as layers, tests::one_text_layer};
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<fe3d::Fe3dMaterial>>()
            .init_resource::<Time>()
            .insert_resource(GarageCamera::load(install, crate::garage_world::DATABASE, room, 1).unwrap())
            .insert_resource(menu)
            .add_systems(PostUpdate, draw.after(TextLayers));
        layers(&mut app);
        for screen in ["g_main", "career_menu"] {
            let label = Label {
                screen, shape: Mat4::IDENTITY, button: None, focus_parent: None, focus: None,
                material_focus: None, translations: Vec::new(), race_row: None, info: None, best_layout: None,
                last_text: String::new(), car_picture: false, main_hit: None,
            };
            app.world_mut().spawn((
                label, TextLayer::Menu, Transform::default(), Visibility::Hidden,
                Mesh3d(Handle::default()), MeshMaterial3d::<fe3d::Fe3dMaterial>(Handle::default()),
            ));
        }
        let words = |app: &mut App| {
            app.world_mut().query::<(&Label, &Visibility)>().iter(app.world())
                .filter(|(_, v)| **v != Visibility::Hidden).map(|(l, _)| l.screen).collect::<Vec<_>>()
        };
        app.update();
        assert_eq!(words(&mut app), ["g_main"]);
        let page = app.world_mut().spawn((Node::default(), TextLayer::Pause, bevy::prelude::Text::new("OPTIONS"))).id();
        app.update();
        assert!(words(&mut app).is_empty());
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Pause));
        app.world_mut().despawn(page);
        app.update();
        assert_eq!(words(&mut app), ["g_main"]);
        assert!(app.world().resource::<Menu>().returning, "the original's way back in");
        assert_eq!(one_text_layer(&mut app), Some(TextLayer::Menu));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_menus_bind_authored_slots_and_localized_button_glyphs() {
        let install = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&install);
        for room in 1..=3 {
            let prepared = prepare(&install, &format!("garage_{room:02}"), &labels, false).unwrap();
            let [main, career, team, options, driving, feedback] = prepared.screens.as_slice() else {
                panic!("six screens")
            };
            let links = |s: &Screen| s.buttons.iter().map(|b| b.link.clone()).collect::<Vec<_>>();
            assert!(prepared.rankings.is_some());
            let depth = prepared.rankings.as_ref().and_then(rankings::Art::plate_depth);
            assert!(depth.is_some_and(|z| z.abs() < 0.2), "the rows rest on their default frame: {depth:?}");
            let boards = prepared.pages.as_ref().map(pages::Art::boards);
            assert_eq!(boards, Some([(1, 1); 3]), "each offer has a plate and a car's picture");
            assert_eq!(prepared.pages.as_ref().map(pages::Art::signs), Some([9, 0]), "three boards' signs stay light");
            let (panes, camera) = prepared.pages.as_ref().map(pages::Art::panes).expect("pages");
            assert!(camera, "an open offer has its camera");
            assert_eq!([panes[0][0], panes[1][0]], [1, 1], "a tab each: {panes:?}");
            assert_eq!([panes[0][1], panes[1][1]], [0, 60], "ten dots for each of six rows: {panes:?}");
            assert!(panes[0][2] > 50 && panes[0][3] == 2 && panes[1][3] == 1, "outlines, flag and grid, logo: {panes:?}");
            let cars = prepared.images.keys().filter(|name| name.starts_with(pages::OFFER_CARS)).count();
            assert!(cars > 40, "{cars} pictures of offered cars");
            // Race Options and Driver Assists in both zones, with their plates.
            let mut row_pages = prepared.pages.as_ref().map(pages::Art::row_pages).expect("pages");
            for page in &mut row_pages {
                page.3.sort();
            }
            println!("{room}: {row_pages:?}");
            let plate = |item: &str| (item.to_owned(), 2, true);
            let race = vec![plate("flashbacks"), plate("prize_money"), plate("reputation")];
            for (glyph, rows, plates) in [(pages::OPTIONS, 7, race), (pages::AIDS, 4, vec![plate("icon_rp")])] {
                for glyph in glyph {
                    let page = row_pages.iter().find(|page| page.0 == glyph).expect("a page of rows");
                    assert_eq!((page.1, &page.3), (rows, &plates), "{glyph}");
                    assert!(page.2 >= 16, "{glyph}: {} arrows", page.2);
                }
            }
            // At the end of a range the arrow turns pale.
            let (arrows, light) = prepared.pages.as_ref().map(pages::Art::sale_arrows).expect("pages");
            println!("{room}: {arrows} sale arrows, {light:?}");
            assert!(arrows >= 6 && light.iter().all(|light| light[1..] == [0.75, 0.75, 0.35, 0.35]) && light.len() == 1);
            let [slices, labels_there, arrows] = prepared.pages.as_ref().map(pages::Art::team_mates).expect("pages");
            assert_eq!(slices, 5, "the team mate's chart");
            assert!(labels_there >= 5 * 4 && arrows >= 3 * 2, "its labels {labels_there}, the filters' arrows {arrows}");
            let designer = prepared.designer.as_ref().expect("the two designers");
            for (pills, pieces, front) in designer.rings() {
                assert!(pieces >= 2 && front > 0., "{pills}: {pieces} pieces, the front one at {front}");
            }
            assert_eq!(designer.rings().len(), 4, "sponsors, colours, patterns and numbers");
            // Both rings turn about the car's place.
            let route = (1..=8).filter_map(|phase| crate::garage_world::prepare_preview(&install, phase).ok())
                .map(|(route, _)| route)
                .find(|route| route.track_name() == format!("garage_{room:02}"))
                .expect("a garage's route");
            let car = crate::CarModel::new("bos").unwrap();
            let car = crate::garage_cars::parked(&install, &route, &car, "slot_00").unwrap().w_axis.truncate() / crate::garage_world::TRACK_SCALE;
            for middle in designer.middles() {
                let away = (middle - car).with_y(0.).length();
                assert!(away < 60., "room {room}: the ring's middle {middle}, the car {car}");
            }
            let [border, text] = designer.border();
            assert!(text > border && border > designer::IN_FRONT, "the text {text} on the border {border}");
            // The first light falls on the plates' front, the second does not.
            for lit in designer.lit() {
                assert!(lit[0] > 0.6 && lit[1] < 0., "room {room}: the lights on the plates {lit:?}");
            }
            assert!(designer.answers("main/boarder/boarder", "activate") && designer.answers("main/pill_b/pill_boarder", "activate"));
            for (part, event) in [
                ("main/menu", "top_in"), ("main/menu", "title_in"), ("main/menu", "bottom_in"), ("main/boarder", "in"),
                ("pills", "carousel_in"), ("main/menu/current/cursor", "replace_sponsor"), ("main/menu/available/3", "activate"),
                ("main/liv_titles", "header_in"), ("main/liv_titles", "sub_header_in"), ("main/liv_titles", "sub_header_2_in"),
                ("main/liv_titles/4_button", "menu_in"), ("main/liv_titles/4_c_button", "menu_in"), ("main/pill_b", "in"),
                ("colour_pills", "carousel_in"), ("pattern_pills", "carousel_in"), ("number_pills", "carousel_in"),
                ("main/liv_titles/4_button/3", "activate"),
            ] {
                assert!(designer.answers(part, event), "{part} has no {event}");
            }
            for text in ["main/menu/sponsors", "main/menu/current/sponsor_type", "main/menu/current/cursor/objective_value",
                "main/menu/available/3/sponsor", "main/liv_titles/title", "main/liv_titles/sub_header", "main/liv_titles/sub_header1",
                "main/liv_titles/4_button/1/header", "main/liv_titles/4_c_button/3/header"] {
                assert!(designer.text(text), "no text {text}");
            }
            for name in ["sponsor_logo_empty", designer::NEW] {
                assert!(prepared.images.contains_key(name), "no picture {name}");
            }
            assert_eq!(links(team), ["team_name", "team_branding", "team_mates", "sponsors", "tleaderboard", "dleaderboard"]);
            assert_eq!(links(options), ["manageprofile", "driving", "osd", "graphicspc", "sound", PC_SETTINGS]);
            assert_eq!(links(driving), ["driveraids", "controllersetup"]);
            assert_eq!(links(feedback), ["driveraids", "controllersetup", "ffb", "advsetup"]);
            assert_eq!(
                main.buttons
                    .iter()
                    .map(|b| b.link.as_str())
                    .collect::<Vec<_>>(),
                [
                    "career",
                    "free_race",
                    "network",
                    "options",
                    "extras",
                    "exit"
                ]
            );
            assert_eq!(
                career
                    .buttons
                    .iter()
                    .map(|b| b.link.as_str())
                    .collect::<Vec<_>>(),
                [
                    "event_mode",
                    "driver_offers",
                    "team_management",
                    "view_vehicles"
                ]
            );
            for screen in [main, career, team, options, driving, feedback] {
                assert!(screen.mount.is_finite());
                assert!((screen.mount.x_axis.length() - 0.03).abs() < 0.0001);
                assert!(screen.texts.iter().any(|text| text.button.is_none()));
                for button in 0..screen.buttons.len() {
                    assert!(
                        screen.texts.iter().any(|text| text.button == Some(button)),
                        "room {room}, zone {}, button {button}",
                        screen.zone
                    );
                }
                assert_eq!(screen.enter.seconds(screen.default_frame), 0.4);
                assert_eq!(screen.exit.seconds(1.), 0.4);
            }
            assert!(main.mount.w_axis.distance(career.mount.w_axis) > 0.5);
            let mut menu = Menu {
                info_texts: Vec::new(),
                info_width: 0.,
                info_line: None,
        more_rows: [false; 2],
                screens: prepared.screens, focus: prepared.focus,
                motions: prepared.motions, fonts: prepared.fonts,
                preview: None,
                active: None, entered: 0., outgoing: None, visible: true, asleep: false,
                requested_page: None, backwards: false, returning: false,
            };
            assert_eq!(menu.press_main(1), None);
            menu.active = Some("g_main");
            assert_eq!(menu.press_main(menu.main_button_count()), None);
            assert_eq!(menu.press_main(1), Some(false));
            assert_eq!(menu.selected_link(1), Some("free_race"));
            assert_eq!(menu.press_main(1), Some(true));
            assert_eq!(menu.press_main(0), Some(false));
            assert!(menu.step(1, true, false));
            assert_eq!(menu.selected_link(1), Some("exit"));
            assert!(menu.step(2, false, true));
            assert_eq!(menu.selected_link(2), Some("driver_offers"));
            let mut cue = None;
            assert!((menu.focus.frame(&mut cue, true, 0.) - 2. / 3.).abs() < 1e-5);
            let partial = menu.focus.frame(&mut cue, true, 0.1);
            assert!(partial > 2. / 3. && partial < 1.);
            assert_eq!(menu.focus.frame(&mut cue, false, 0.1), partial);
            assert!((menu.focus.frame(&mut cue, false, 0.32) - 2. / 3.).abs() < 1e-5);
            menu.focus.frame(&mut cue, true, 0.5);
            let active = menu.focus.frame(&mut cue, true, 0.72);
            assert!((active - 1.).abs() < 1e-5);
            assert!((FocusArt::xyz(&menu.focus.header, active).z - 1.3577555).abs() < 1e-5);
            assert!((menu.focus.glow.sample(active) - 0.05).abs() < 1e-5);
            assert!(menu.step(1, false, true));
            assert_eq!(menu.selected_link(1), Some("career"));
            assert_eq!(menu.selected_link(2), Some("driver_offers"));
            // Options: a new page starts at its first button, the page Back
            // returns to keeps its own.
            menu.open(None, false);
            assert!(menu.step(OPTIONS_ZONE, false, true));
            assert_eq!(menu.selected_link(OPTIONS_ZONE), Some("driving"));
            menu.open(Some(DRIVING_FEEDBACK), false);
            assert_eq!(menu.selected_link(OPTIONS_ZONE), Some("driveraids"));
            assert!(menu.step(OPTIONS_ZONE, true, false));
            assert_eq!(menu.selected_link(OPTIONS_ZONE), Some("advsetup"));
            menu.active = Some(DRIVING_FEEDBACK);
            assert_eq!((menu.press_main(4), menu.press_main(1), menu.press_main(1)), (None, Some(false), Some(true)));
            assert!(menu.deeper());
            menu.open(None, true);
            assert_eq!(menu.selected_link(OPTIONS_ZONE), Some("driving"));
            menu.open(None, false);
            assert_eq!(menu.selected_link(OPTIONS_ZONE), Some("manageprofile"));
            menu.active = None;
            words_leave_and_return(&install, &format!("garage_{room:02}"), menu);
        }
    }
}
