//! Career pages drawn with the original's own glyphs in the garage: a page is
//! one sliding node with texts and pictures, and the career's screen says
//! what each named item shows (`ScreenSeasonInfo` with the glyph
//! `end_of_season` [D `system/states.bin`]).

use bevy::prelude::*;
use grid_formats::{osd, osd_glyph, pssg};
use std::{collections::HashMap, path::Path};

use super::{Menu, MenuResult};
use crate::{fe3d::{self, Fe3dMaterial}, osd_scene, results_art};

/// End Of Season and Start Of Season.
pub(crate) const SEASON: &str = "end_of_season";
const ALL: [&str; 1] = [SEASON];
/// GRID World's zone.
const ZONE: u8 = 2;

/// An open page: its glyph and the text of each item (`stat_1/header`). A
/// text without an entry is not drawn, nor is anything of a hidden item.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct View {
    pub glyph: &'static str,
    /// Tells two pages with one glyph apart: a change slides out and in.
    pub page: u8,
    pub texts: HashMap<String, String>,
    pub hidden: Vec<String>,
}

/// A node's item: what follows the `=` of its name.
fn item(name: &str) -> &str {
    name.rsplit_once('=').map_or(name, |(_, item)| item)
}

/// The key of a text: its own item and that of the part it belongs to
/// (`names` runs from the node up to the root).
fn key(names: &[&str]) -> String {
    let part = names[1..].iter().find(|n| osd_glyph::instance_glyph(n).is_some());
    match part {
        Some(part) => format!("{}/{}", item(part), item(names[0])),
        None => item(names[0]).to_owned(),
    }
}

struct Piece {
    page: usize,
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

#[derive(Clone)]
struct Motion {
    glyph: &'static str,
    slide: osd::Channel,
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
        lights: fe3d::Lights::read(params, room.1, Some(&format!("zone_{ZONE:02}"))).ok_or("no garage lighting group")?,
    };
    let mut known = HashMap::new();
    for glyph in ALL {
        let (home, root) = both.iter().enumerate()
            .find_map(|(home, scene)| Some((home, scene.node(&format!("{glyph}_root"))?)))
            .ok_or_else(|| format!("no {glyph} glyph"))?;
        let scene = both[home];
        let (animation, slide, moved) = scene.root_animations(scenes[home].1, root)?.into_iter()
            .filter(|a| a.event("enter").is_some() && a.event("exit").is_some())
            .find_map(|a| {
                a.channels.iter()
                    .filter(|c| c.semantic == osd::Semantic::Translation && c.components.len() == 3)
                    .find_map(|c| {
                        let node = (0..scene.nodes.len())
                            .find(|&i| scene.nodes[i].parent == Some(root) && results_art::targets(c, &scene.nodes[i]))?;
                        Some((a, c.clone(), node))
                    })
            })
            .ok_or_else(|| format!("{glyph} does not slide in"))?;
        let page = art.motions.len();
        art.motions.push(Motion {
            glyph,
            slide,
            enter: animation.event("enter").expect("filtered").clone(),
            exit: animation.event("exit").expect("filtered").clone(),
            default_frame: animation.default_frame,
            mount: super::mount(both[0], room.0, ZONE, glyph, common)?,
        });
        let placed = osd_glyph::expand_with(&both, home, root, &Mat4::IDENTITY.to_cols_array(), &|s, i| {
            let mut local = both[s].nodes[i].local;
            if (s, i) == (home, moved) {
                local[12..15].fill(0.);
            }
            local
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
                art.materials.len() - 1
            });
            art.pieces.push(Piece {
                page,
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
    items: Vec<String>,
    key: String,
    shape: Mat4,
    line: Option<usize>,
    text: Option<osd::TextLayout>,
    last: String,
    bounds: [f32; 6],
    family: u32,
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
}

impl Pages {
    pub(crate) fn show(&mut self, view: Option<View>) {
        if self.wanted != view {
            self.wanted = view;
        }
    }
}

pub(super) fn install(app: &mut App, art: Art, textures: &HashMap<String, Handle<Image>>, reflection: &Handle<Image>) {
    let world = app.world_mut();
    let mut constants = art.lights.constants(None, None, 0.);
    constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
    let mut known: HashMap<(usize, bool), Handle<Fe3dMaterial>> = HashMap::new();
    for piece in art.pieces {
        let source = &art.materials[piece.material];
        let texture = |slot| source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let solid = piece.text.is_some();
        let family = fe3d::family(&source.effect).expect("known front-end family");
        let material = known.entry((piece.material, solid)).or_insert_with(|| {
            world.resource_mut::<Assets<Fe3dMaterial>>().add(Fe3dMaterial {
                cull_back_faces: fe3d::one_sided(source),
                solid,
                sort_bias: 0.,
                reflection: reflection.clone(),
                dirt: texture("TDirt1"),
                pattern: texture("TPattern"),
                diffuse: texture("TDiffuseMap"),
                values: fe3d::values(source).expect("known front-end family"),
                constants,
            })
        }).clone();
        let mesh = world.resource_mut::<Assets<Mesh>>().add(fe3d::mesh(&piece.mesh, &piece.bounds, family));
        world.spawn((
            Drawn {
                page: piece.page,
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
            MeshMaterial3d(material),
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
    })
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
    mut meshes: ResMut<Assets<Mesh>>,
    mut pieces: Query<(&mut Drawn, &mut Transform, &mut Visibility, &mut Mesh3d)>,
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
    let Some((view, page, frame)) = shown else {
        for (_, _, mut shown, _) in &mut pieces {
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
    let slide = Vec3::from_array(std::array::from_fn(|k| motion.slide.components[k].sample(frame)));
    let place = motion.mount * Mat4::from_translation(slide);
    for (mut piece, mut transform, mut visibility, mut mesh) in &mut pieces {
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
        transform.set_if_neq(Transform::from_matrix(place * shape));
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
