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

const MENUS: [(u8, &str); 2] = [(1, "g_main"), (2, "career_menu")];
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
                                name.to_owned(),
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
                item: item.to_owned(),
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
fn mount(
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
    shape: Mat4,
    material: usize,
    button: Option<usize>,
    focus_parent: Option<Mat4>,
    translations: Vec<(usize, Mat4)>,
    race_row: Option<RowPiece>,
    card: Option<CardPiece>,
    #[cfg(test)]
    title: bool,
}

enum CardPiece {
    PersonalBest(osd::TextLayout, [f32; 6]),
    WorldRecord,
    CarImage,
    RouteGrid,
    Route(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RaceDayPreview {
    pub(crate) picture: String,
    pub(crate) personal_best: String,
    pub(crate) route: Option<String>,
}

/// A Race Day value mapped to a named gadget in the shipped page.
pub(crate) struct RaceDayRow {
    pub(crate) item: &'static str,
    pub(crate) header: String,
    pub(crate) value: String,
    pub(crate) selected: bool,
    pub(crate) index: usize,
}

#[derive(Clone)]
struct RowPiece {
    item: String,
    backplate: bool,
    motion: usize,
    translation: usize,
    parent: Mat4,
    material: Option<RowMaterial>,
    bounds: [f32; 6],
    text: Option<(osd::TextLayout, bool)>,
}

#[derive(Clone)]
struct RowMaterial {
    motion: usize,
    colour: Option<usize>,
    alpha: Option<usize>,
    glow: Option<usize>,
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
        (colour.is_some() || alpha.is_some() || glow.is_some()).then_some(RowMaterial {
            motion, colour, alpha, glow,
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
    let external = animations.iter().flat_map(|animation| &animation.external)
        .map(|channel| channel.channel.clone()).collect::<HashSet<_>>();
    let curves = osd::read_channel_curves(trees[1], external.iter().map(String::as_str))?;
    for animation in &mut animations {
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
    animations.into_iter().map(GlyphFocus::new).collect()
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
        motion,
        translation,
        parent,
        material,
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
    race_rows: Vec<RaceDayRow>,
}

struct Prepared {
    screens: Vec<Screen>,
    materials: Vec<osd::Material>,
    images: HashMap<String, Image>,
    reflection: Image,
    focus: FocusArt,
    motions: Vec<GlyphFocus>,
    fonts: HashMap<String, osd_scene::Font>,
    pictures: preview::Pictures,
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
    let scenes = [&source, &persistent];
    let motions = if race_day {
        row_animations(&scenes, &[&source_tree, &persistent_tree])?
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
        let definition = definition(&states, id)?;
        if !race_day && definition.buttons.is_empty() {
            return Err(format!("garage menu {id} has no selectable items").into());
        }
        let glyph_root = source
            .node(&format!("{}_root", definition.glyph))
            .ok_or_else(|| format!("no {} root", definition.glyph))?;
        let world_mount = mount(&source, room, zone, &definition.glyph, &common)?;
        let animations = source.root_animations(&source_tree, glyph_root)?;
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
        let placed = osd_glyph::expand_with(
            &scenes,
            0,
            glyph_root,
            &Mat4::IDENTITY.to_cols_array(),
            &|s, i| {
                let n = &scenes[s].nodes[i];
                let mut local = n.local;
                if s == 0 && slides.iter().any(|slide| crate::results_art::targets(slide, n)) {
                    // The GPU receives the animation separately from the other local axes.
                    local[12..15].fill(0.);
                }
                local
            },
        );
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
            if race_day && race_row.is_none() && preview.is_none() && name != Some("title") {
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
            if race_row.is_none() && label.is_none() && preview.is_none() {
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
                if !fonts.contains_key(&layout.font) {
                    let font_path = ["PSSG", "pssg"]
                        .iter()
                        .map(|ext| path.join(format!("frontend/fonts/{}.{ext}", layout.font)))
                        .find(|p| game_fs::is_file(p))
                        .ok_or_else(|| format!("missing font {}", layout.font))?;
                    let bytes = game_fs::read(font_path)?;
                    let tree = pssg::read_tree(&bytes)?;
                    fonts.insert(layout.font.clone(), osd_scene::font(osd::read_font(&tree)?));
                }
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
                shape: Mat4::from_cols_array(&p.world),
                material: material_index,
                button,
                focus_parent: p.parent.filter(|_| button.is_some() && name == Some("header"))
                    .map(|parent| Mat4::from_cols_array(&placed[parent].world)),
                translations,
                race_row,
                card: match preview {
                    Some(PreviewPiece::PersonalBest) => node.text.clone()
                        .map(|layout| CardPiece::PersonalBest(layout, node.bounds)),
                    Some(PreviewPiece::CarImage) => Some(CardPiece::CarImage),
                    Some(PreviewPiece::WorldRecord) => Some(CardPiece::WorldRecord),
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
            race_rows: Vec::new(),
        });
    }
    let bundle_bytes = read(BUNDLE)?;
    let bundle = pssg::read_tree(&bundle_bytes)?;
    let texture_names: Vec<_> = materials
        .iter()
        .flat_map(|m| ["TDirt1", "TPattern", "TDiffuseMap"].map(|slot| m.texture(slot)))
        .flatten()
        .map(str::as_bytes)
        .collect();
    let mut images = HashMap::new();
    for tex in texture::read_named(&bundle, &texture_names)? {
        let (dds, _) = tex.validated_dds();
        let sampler = osd_scene::sampler(texture::wrap(&bundle, tex.id)?);
        let image =
            crate::texture_upload::image_linear_ui(&dds, sampler, RenderAssetUsages::RENDER_WORLD)?;
        images.insert(String::from_utf8_lossy(tex.id).into_owned(), image);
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
    Ok(Prepared {
        screens,
        materials,
        images,
        reflection,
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
    best_layout: Option<(osd::TextLayout, [f32; 6])>,
    last_text: String,
    car_picture: bool,
    main_hit: Option<(usize, [f32; 6])>,
}

/// Invisible Bevy UI button placed over the animated garage row.
#[derive(Component)]
pub(crate) struct GarageHit(pub(crate) usize);

#[derive(Resource)]
pub(crate) struct Menu {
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

    pub(crate) fn has_race_day_row(&self, page: &str, item: &str) -> bool {
        self.screens.iter().find(|screen| screen.id == page)
            .is_some_and(|screen| screen.race_items.iter().any(|candidate| candidate == item))
    }

    pub(crate) fn bind_preview(&mut self, preview: RaceDayPreview) {
        self.preview = Some(preview);
    }

    pub(crate) fn main_button_count(&self) -> usize {
        self.screens.iter().find(|s| s.id == "g_main").map_or(0, |s| s.buttons.len())
    }

    /// Like the Race Day rows: focus on the first press, activate on a
    /// press on the focused row. Ignore stale presses from another page.
    pub(crate) fn press_main(&mut self, index: usize) -> Option<bool> {
        if self.active != Some("g_main") || !self.visible {
            return None;
        }
        let screen = self.screens.iter_mut().find(|s| s.id == "g_main")?;
        screen.buttons.get(index)?;
        let activate = screen.selection == index;
        screen.selection = index;
        trace!("Garage press screen=g_main row={index} activate={activate}");
        Some(activate)
    }

    pub(crate) fn selected_link(&self, zone: u8) -> Option<&str> {
        let screen = self.screens.iter().find(|screen| screen.zone == zone)?;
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
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.zone == zone) else { return false };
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
        focus,
        motions,
        fonts,
        pictures,
    } = prepare(root, room, &Labels::load(root), race_day)?;
    fe3d::plugin(app);
    let world = app.world_mut();
    let reflection = world.resource_mut::<Assets<Image>>().add(reflection);
    let textures: HashMap<_, _> = images
        .into_iter()
        .map(|(name, image)| (name, world.resource_mut::<Assets<Image>>().add(image)))
        .collect();
    let route_grid = pictures.image(preview::ROUTE_GRID)
        .map(|image| world.resource_mut::<Assets<Image>>().add(image));
    let mut preview_bank = preview::Bank::new(pictures);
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
                cull_back_faces: text.race_row.as_ref().is_some_and(|piece| piece.backplate),
                solid: false,
                // The card's text is a foreground layer. Centre depth varies
                // with the camera angle and can put the opaque map over it.
                sort_bias: match &text.card {
                    Some(CardPiece::PersonalBest(..) | CardPiece::WorldRecord) => f32::INFINITY,
                    _ => 0.,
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
                main_hit: text.button.filter(|_| screen.id == "g_main").and_then(|index| {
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
                last_text: String::new(),
                car_picture: matches!(text.card, Some(CardPiece::CarImage)),
            };
            match text.card {
                Some(CardPiece::PersonalBest(layout, bounds)) => {
                    label.best_layout = Some((layout, bounds));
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
        if label.race_row.is_some() && row.is_none() {
            *shown = Visibility::Hidden;
            label.focus = None;
            label.material_focus = None;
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
        let selected_page = active_screen == Some(label.screen);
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
            .map(|((layout, bounds), preview)| (layout, &preview.personal_best, bounds));
        if let Some((piece, row)) = row {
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
                        material.values.colour.w = channels[channel].components[0].sample(frame);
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
                log_line!("raceday_personal_best text={text:?}");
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
            material.constants = screen.lights.constants(None, None, 0.);
        }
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
                    RACE_DAY_SELECT => &["discipline", "car", "track_select", "track_type", "laps", "team"],
                    RACE_DAY_OPTIONS => &["difficulty", "gridpos", "driveraids", "race"],
                    _ => &["traction", "gearbox", "brake", "steering"],
                };
                for item in items {
                    assert!(screen.race_items.iter().any(|name| name == item), "{id}: {item}");
                    assert!(screen.texts.iter().any(|text| text.race_row.as_ref()
                        .is_some_and(|piece| piece.item == *item && piece.backplate)), "{id}: {item}");
                }
                if id == RACE_DAY_SELECT {
                    for personal in [true, false] {
                        let record = screen.texts.iter().filter(|piece| match &piece.card {
                            Some(CardPiece::PersonalBest(..)) => personal,
                            Some(CardPiece::WorldRecord) => !personal,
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
                material_focus: None, translations: Vec::new(), race_row: None, best_layout: None,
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
            let [main, career] = prepared.screens.as_slice() else {
                panic!("two screens")
            };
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
            for screen in [main, career] {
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
                screens: prepared.screens, focus: prepared.focus,
                motions: prepared.motions, fonts: prepared.fonts,
                preview: None,
                active: None, entered: 0., outgoing: None, visible: true,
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
            menu.active = None;
            words_leave_and_return(&install, &format!("garage_{room:02}"), menu);
        }
    }
}
