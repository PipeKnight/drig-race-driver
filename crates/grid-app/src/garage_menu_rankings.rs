//! Team Rankings and Driver Rankings: the original's table (glyph
//! `leaderboards`) in the garage, twelve entries at a time with the chosen
//! one on the gold pill (states.xml `driver_leaderboard`, `team_leaderboard`
//! and their `eos_` twins after a season [D]).

use bevy::{input::mouse::{AccumulatedMouseScroll, MouseScrollUnit}, prelude::*, window::PrimaryWindow};
use grid_formats::{osd, osd_glyph, pssg};
use std::{collections::HashMap, path::Path};

use super::{Menu, MenuResult};
use crate::{fe3d::{self, Fe3dMaterial}, osd_scene, results_art};

const GLYPH: &str = "leaderboards";
/// GRID World's zone, where My Team stands too.
const ZONE: u8 = 2;
/// `visible_items=12` [D].
pub(crate) const ROWS: usize = 12;
const FIRST: &str = "gadget/list_items=0";
const SECOND: &str = "gadget/list_items=1";
const FLAG: &str = "library/image_flag=flag";
const ARROW: &str = "{30}component/leaderboard_arrow=arrow";
const CURSOR: &str = "component/leaderboards_cursor_alt=cursor";
/// How far the pile stands from the file's place: the anchor keeps its
/// middle, and both the upper title and the buttons under the table are
/// hidden (results_art.rs `pile_lift`) [M: 1920x1080, both tables].
const LIFT: f32 = -0.25;
const FLAGS: &str = "image_flag_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Drivers,
    Teams,
}

/// One entry, or the headings of the columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    pub position: String,
    /// The driver, or the team on the teams' table.
    pub name: String,
    pub team: String,
    pub value: String,
    /// The nationality's `file_string`.
    pub flag: Option<String>,
    /// Places lost since the last update (negative: won); `None` has no mark.
    pub change: Option<i16>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Table {
    pub kind: Kind,
    pub title: String,
    pub caption: String,
    pub headings: Row,
    /// The entries on show, the first of them being number `top` of `total`.
    pub rows: Vec<Row>,
    pub top: usize,
    pub total: usize,
    /// The chosen one among `rows`.
    pub chosen: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Position,
    Name,
    Team,
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The frame, the plates and the scroll bar's groove.
    Fixed,
    /// The scroll bar's handle.
    Handle,
    Title,
    Caption,
    Heading(Cell),
    Cell(Cell),
    /// The plate under a row: dark, and gold under the chosen one.
    Pill,
    Flag,
    /// The mark of the last change: down (1), none (0) or up (-1).
    Arrow(i16),
}

impl Part {
    /// What lies over what. The pieces lie closer together than the garage's
    /// transparent things are sorted.
    fn layer(self, name: &str) -> f32 {
        match self {
            Part::Fixed if name == "null=centre_face" => 1.,
            Part::Fixed => 1.2,
            Part::Handle => 1.4,
            Part::Pill => 2.,
            Part::Flag | Part::Arrow(_) => 3.,
            _ => 4.,
        }
    }
}

/// What the node with this name and these ancestors shows, and on which table
/// (`None`: on both).
fn part(names: &[&str]) -> Option<(Part, Option<Kind>)> {
    let any = |n: &str| names.contains(&n);
    if names.iter().any(|n| {
        matches!(*n, "text=timer" | "text=title_0" | SECOND | "component/leaderboard_noscroll=noscroll" | "null=pill_helper")
    }) {
        return None;
    }
    // Of the lists' contents the one with the table's name [D].
    let kind = match names.windows(2).find(|w| w[1].ends_with("library_simple=content")).map(|w| w[0]) {
        Some("null=driver_leaderboard") => Some(Kind::Drivers),
        Some("null=team_leaderboard") => Some(Kind::Teams),
        Some(_) => return None,
        None => None,
    };
    let text = names[0].strip_prefix("text=");
    let cell = || {
        Some(match (text?, kind?) {
            ("position", _) => Cell::Position,
            ("driver", _) | ("team", Kind::Teams) => Cell::Name,
            ("team", _) => Cell::Team,
            ("earnings", _) => Cell::Value,
            _ => return None,
        })
    };
    let part = if any(FIRST) {
        if any(CURSOR) {
            Part::Pill
        } else if any(FLAG) {
            Part::Flag
        } else if any(ARROW) {
            Part::Arrow(match names[0] {
                "null=arrow_down" => 1,
                "null=arrow_up" => -1,
                _ => 0,
            })
        } else {
            Part::Cell(cell()?)
        }
    } else if any("gadget/list_titles=titles") {
        Part::Heading(cell()?)
    } else {
        match names[0] {
            "text=title_1" => Part::Title,
            "text=table_title" => Part::Caption,
            "null=scrollbar" => Part::Handle,
            // The list's own window, which only cuts the rows off.
            "scroller_v_manual=centre_face" => return None,
            _ if text.is_some() => return None,
            _ => Part::Fixed,
        }
    };
    Some((part, kind))
}

struct Piece {
    part: Part,
    kind: Option<Kind>,
    shape: Mat4,
    mesh: osd::Mesh,
    text: Option<osd::TextLayout>,
    bounds: [f32; 6],
    material: usize,
    layer: f32,
}

/// The table as it is in the files.
pub(super) struct Art {
    pieces: Vec<Piece>,
    pub(super) materials: Vec<osd::Material>,
    /// The values in the chosen row and in the others.
    values: Vec<[fe3d::Values; 2]>,
    pitch: Vec3,
    slide: osd::Channel,
    enter: osd::Event,
    exit: osd::Event,
    default_frame: f32,
    mount: Mat4,
    lights: fe3d::Lights,
}

#[cfg(test)]
impl Art {
    /// How far a row's plate stands before the board.
    pub(super) fn plate_depth(&self) -> Option<f32> {
        self.pieces.iter().find(|p| p.part == Part::Pill).map(|p| p.shape.w_axis.z)
    }
}

pub(super) fn read(
    path: &Path,
    source: &osd::Scene<'_>,
    persistent: &osd::Scene<'_>,
    persistent_tree: &pssg::Tree<'_>,
    room: (usize, &str),
    (common, params): (&str, &str),
    fonts: &mut HashMap<String, osd_scene::Font>,
) -> MenuResult<Art> {
    let scenes = [source, persistent];
    let root = persistent.node(&format!("{GLYPH}_root")).ok_or("no leaderboards glyph")?;
    let moved = (0..persistent.nodes.len())
        .find(|&i| persistent.nodes[i].parent == Some(root) && persistent.nodes[i].name() == "helper=anim")
        .ok_or("the leaderboards glyph has no slide node")?;
    let (animation, slide) = persistent.root_animations(persistent_tree, root)?.into_iter()
        .find_map(|a| {
            let slide = a.channels.iter().find(|c| {
                c.semantic == osd::Semantic::Translation && c.components.len() == 3
                    && results_art::targets(c, &persistent.nodes[moved])
            })?;
            Some((a, slide.clone()))
        })
        .ok_or("the leaderboards glyph has no slide")?;
    // The parts rest on their animations' default frame, not on the saved
    // place: a row lies 0.94 units deeper than its node says [D].
    let mut rests = HashMap::new();
    for part in osd_glyph::expand(&scenes, 1, root).iter().filter(|p| p.scene == 1) {
        let mut top = part.node;
        while let Some(parent) = persistent.nodes[top].parent {
            top = parent;
        }
        if top != root && let std::collections::hash_map::Entry::Vacant(free) = rests.entry(top) {
            free.insert(persistent.root_animations(persistent_tree, top)?);
        }
    }
    let placed = osd_glyph::expand_with(&scenes, 1, root, &Mat4::IDENTITY.to_cols_array(), &|s, i| {
        let mut local = scenes[s].nodes[i].local;
        if s == 1 {
            let mut top = i;
            while let Some(parent) = persistent.nodes[top].parent {
                top = parent;
            }
            for animation in rests.get(&top).into_iter().flatten() {
                let channels: Vec<_> = animation.channels.iter()
                    .filter(|c| results_art::targets(c, &persistent.nodes[i])).collect();
                local = results_art::animated(&local, &channels, animation.default_frame);
            }
        }
        if (s, i) == (1, moved) {
            local[12..15].fill(0.);
        }
        local
    });
    let name = |i: usize| scenes[placed[i].scene].nodes[placed[i].node].name();
    let at = |wanted: &str| {
        (0..placed.len()).find(|&i| name(i) == wanted).map(|i| Mat4::from_cols_array(&placed[i].world).w_axis.truncate())
    };
    let pitch = at(FIRST).zip(at(SECOND)).map(|(a, b)| b - a).ok_or("the leaderboards glyph has no second row")?;
    let states = results_art::state_colours(persistent);
    let mut materials = Vec::new();
    let mut values = Vec::new();
    let mut known = HashMap::new();
    let mut pieces = Vec::new();
    for (index, p) in placed.iter().enumerate() {
        let node = &scenes[p.scene].nodes[p.node];
        let Some(render) = &node.render else { continue };
        let names: Vec<&str> = std::iter::successors(Some(index), |&i| placed[i].parent).map(name).collect();
        let Some((part, kind)) = part(&names) else { continue };
        let material = &scenes[p.scene].materials[render.material];
        let base = fe3d::values(material).ok_or_else(|| format!("unknown rankings material {}", material.effect))?;
        if let Some(layout) = &node.text {
            super::load_font(path, fonts, &layout.font)?;
        }
        let material = *known.entry((p.scene, render.material)).or_insert_with(|| {
            materials.push(material.clone());
            values.push(if part == Part::Pill {
                results_art::event_values(persistent, &material.id, base).map(|v| v.unwrap_or(base))
            } else {
                let colours = states.get(material.id.as_str()).copied().filter(|_| p.scene == 1).unwrap_or_default();
                colours.map(|colour| fe3d::Values {
                    colour: colour.map_or(base.colour, |c| c.extend(base.colour.w)),
                    ..base
                })
            });
            materials.len() - 1
        });
        pieces.push(Piece {
            part,
            kind,
            shape: Mat4::from_translation(Vec3::Y * LIFT) * Mat4::from_cols_array(&p.world),
            mesh: render.mesh.clone(),
            text: node.text.clone(),
            bounds: node.bounds,
            material,
            layer: part.layer(node.name()),
        });
    }
    Ok(Art {
        pieces,
        materials,
        values,
        pitch,
        slide,
        enter: animation.event("enter").ok_or("the rankings have no enter event")?.clone(),
        exit: animation.event("exit").ok_or("the rankings have no exit event")?.clone(),
        default_frame: animation.default_frame,
        mount: super::mount(source, room.0, ZONE, GLYPH, common)?,
        lights: fe3d::Lights::read(params, room.1, Some(&format!("zone_{ZONE:02}"))).ok_or("no garage lighting group")?,
    })
}

/// The names of the flags in `bundle`.
pub(super) fn flags<'a>(bundle: &'a pssg::Tree<'_>) -> Vec<&'a [u8]> {
    (0..bundle.nodes.len())
        .filter(|&i| bundle.name(i) == b"TEXTURE")
        .filter_map(|i| bundle.string(i, b"id").ok())
        .filter(|id| id.starts_with(FLAGS.as_bytes()))
        .collect()
}

pub(crate) type Viewer<'w, 's> = Single<
    'w,
    's,
    (&'static Camera, &'static Transform),
    (With<crate::ViewerCamera>, Without<Mesh3d>),
>;

#[derive(Component)]
struct Drawn {
    part: Part,
    kind: Option<Kind>,
    row: Option<usize>,
    shape: Mat4,
    text: Option<osd::TextLayout>,
    last: String,
    bounds: [f32; 6],
    family: u32,
    /// In the chosen row and in the others.
    materials: [Handle<Fe3dMaterial>; 2],
}

/// The table in the garage: the career's screen says what it shows and reads
/// what the mouse or a finger did to it.
#[derive(Resource)]
pub(crate) struct Rankings {
    wanted: Option<Table>,
    drawn: Option<Table>,
    since: f32,
    leaving: bool,
    slide: osd::Channel,
    enter: osd::Event,
    exit: osd::Event,
    default_frame: f32,
    mount: Mat4,
    pitch: Vec3,
    flags: HashMap<String, Handle<Fe3dMaterial>>,
    /// Where the rows lie in the window's shares.
    areas: [Option<Rect>; ROWS],
    pressed: Option<usize>,
    travel: f32,
}

impl Rankings {
    pub(crate) fn show(&mut self, table: Option<Table>) {
        if self.wanted != table {
            self.wanted = table;
        }
    }

    /// The row pressed since the last call, and how many rows the wheel or a
    /// finger moved the list on.
    pub(crate) fn pointed(&mut self) -> (Option<usize>, i32) {
        let whole = self.travel.trunc();
        self.travel -= whole;
        (self.pressed.take(), whole as i32)
    }

    /// The frame of the slide, `t` seconds in; `None` once it has left.
    fn frame(&self, t: f32) -> Option<f32> {
        if !self.leaving {
            return Some(self.enter.at(self.default_frame, t).0);
        }
        let held = self.enter.at(self.default_frame, self.enter.seconds(self.default_frame)).0;
        (t < self.exit.seconds(held)).then(|| self.exit.at(held, t).0)
    }
}

pub(super) fn install(app: &mut App, art: Art, textures: &HashMap<String, Handle<Image>>, reflection: &Handle<Image>) {
    let world = app.world_mut();
    let mut constants = art.lights.constants(None, None, 0.);
    constants.letters.z = 1. / crate::garage_world::TRACK_SCALE;
    let mut known: HashMap<(usize, u32, bool, bool), Handle<Fe3dMaterial>> = HashMap::new();
    let mut flags = HashMap::new();
    for piece in art.pieces {
        let source = &art.materials[piece.material];
        let texture = |slot| source.texture(slot).and_then(|id| textures.get(id)).cloned().unwrap_or_default();
        let family = fe3d::family(&source.effect).expect("known front-end family");
        let solid = piece.text.is_some();
        let make = |chosen: bool| {
            Fe3dMaterial {
                shadow: Handle::default(),
                cull_back_faces: fe3d::one_sided(source),
                two_sided: false,
                solid,
                sort_bias: piece.layer,
                reflection: reflection.clone(),
                dirt: texture("TDirt1"),
                pattern: texture("TPattern"),
                diffuse: texture("TDiffuseMap"),
                values: art.values[piece.material][usize::from(!chosen)],
                constants,
            }
        };
        if piece.part == Part::Flag && flags.is_empty() {
            let mut assets = world.resource_mut::<Assets<Fe3dMaterial>>();
            for (name, image) in textures {
                if let Some(flag) = name.strip_prefix(FLAGS) {
                    flags.insert(flag.to_owned(), assets.add(Fe3dMaterial { diffuse: image.clone(), ..make(false) }));
                }
            }
        }
        let materials = [true, false].map(|chosen| {
            known.entry((piece.material, piece.layer.to_bits(), solid, chosen))
                .or_insert_with(|| world.resource_mut::<Assets<Fe3dMaterial>>().add(make(chosen)))
                .clone()
        });
        let mesh = world.resource_mut::<Assets<Mesh>>().add(fe3d::mesh(&piece.mesh, &piece.bounds, family));
        let rows = matches!(piece.part, Part::Cell(_) | Part::Pill | Part::Flag | Part::Arrow(_)).then_some(0..ROWS);
        for row in rows.map_or_else(|| vec![None], |rows| rows.map(Some).collect()) {
            world.spawn((
                Drawn {
                    part: piece.part,
                    kind: piece.kind,
                    row,
                    shape: piece.shape,
                    text: piece.text.clone(),
                    last: String::new(),
                    bounds: piece.bounds,
                    family,
                    materials: materials.clone(),
                },
                crate::text_layers::TextLayer::Menu,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials[1].clone()),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
    app.insert_resource(Rankings {
        wanted: None,
        drawn: None,
        since: 0.,
        leaving: false,
        slide: art.slide,
        enter: art.enter,
        exit: art.exit,
        default_frame: art.default_frame,
        mount: art.mount,
        pitch: art.pitch,
        flags,
        areas: [None; ROWS],
        pressed: None,
        travel: 0.,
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

/// The handle's length and place in its groove: the share of the entries on
/// show, and what lies above them.
fn handle(table: &Table) -> Option<(f32, f32)> {
    (table.total > ROWS).then(|| {
        let length = (ROWS as f32 / table.total as f32).max(0.02);
        let way = table.top as f32 / (table.total - ROWS) as f32;
        (length, way * (1. - length))
    })
}

#[allow(clippy::type_complexity)]
/// Where the front of a box stands in the window (0 to 1).
pub(crate) fn area(bounds: &[f32; 6], world: Mat4, viewer: &Viewer<'_, '_>) -> Option<Rect> {
    let screen = viewer.0.logical_viewport_rect()?;
    let eye = GlobalTransform::from(*viewer.1);
    let [x0, y0, _, x1, y1, z] = *bounds;
    [Vec3::new(x0, y0, z), Vec3::new(x0, y1, z), Vec3::new(x1, y0, z), Vec3::new(x1, y1, z)]
        .into_iter()
        .filter_map(|corner| viewer.0.world_to_viewport(&eye, world.transform_point3(corner)).ok())
        .map(|p| (p - screen.min) / screen.size())
        .map(|p| Rect::from_corners(p, p))
        .reduce(|a, b| a.union(b))
}

fn draw(
    time: Res<Time>,
    covered: Res<crate::text_layers::Covered>,
    menu: Res<Menu>,
    mut rankings: ResMut<Rankings>,
    viewer: Option<Viewer<'_, '_>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pieces: Query<(&mut Drawn, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<Fe3dMaterial>)>,
) {
    let r = &mut *rankings;
    let now = time.elapsed_secs();
    let covers = covered.hides(crate::text_layers::TextLayer::Menu);
    if covers {
        r.drawn = None;
    } else if let Some(drawn) = &r.drawn {
        let stays = r.wanted.as_ref().is_some_and(|w| w.kind == drawn.kind);
        if !stays && !r.leaving {
            r.leaving = true;
            r.since = now;
        } else if stays && !r.leaving && r.wanted.as_ref() != Some(drawn) {
            r.drawn.clone_from(&r.wanted);
        }
    }
    if r.drawn.is_some() && r.frame(now - r.since).is_none() {
        r.drawn = None;
    }
    if r.drawn.is_none() {
        r.leaving = false;
        r.since = now;
        if !covers {
            r.drawn.clone_from(&r.wanted);
        }
    }
    r.areas = [None; ROWS];
    let Some((table, frame)) = r.drawn.as_ref().zip(r.frame(now - r.since)) else {
        for (_, _, mut shown, _, _) in &mut pieces {
            shown.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let slide = Vec3::from_array(std::array::from_fn(|k| r.slide.components[k].sample(frame)));
    let page = r.mount * Mat4::from_translation(slide);
    for (mut piece, mut transform, mut shown, mut mesh, mut material) in &mut pieces {
        let piece = &mut *piece;
        let entry = piece.row.map(|row| (row, table.rows.get(row)));
        let row = match entry {
            Some((_, None)) => None,
            Some((_, Some(row))) => Some(row),
            None => Some(&table.headings),
        };
        let chosen = piece.row == Some(table.chosen);
        let cell = |cell: Cell, row: &Row| match cell {
            Cell::Position => row.position.clone(),
            Cell::Name => row.name.clone(),
            Cell::Team => row.team.clone(),
            Cell::Value => row.value.clone(),
        };
        let mut shape = piece.shape;
        let mut wanted = piece.materials[usize::from(!chosen)].clone();
        let mut text = None;
        let mut visible = piece.kind.is_none_or(|kind| kind == table.kind);
        if let Some(row) = row {
            match piece.part {
                Part::Fixed => {}
                Part::Handle => match handle(table) {
                    Some((length, way)) => {
                        let height = piece.bounds[1] - piece.bounds[4];
                        shape *= Mat4::from_translation(Vec3::Y * height * way) * Mat4::from_scale(Vec3::new(1., length, 1.));
                    }
                    None => visible = false,
                },
                Part::Title => text = Some(table.title.clone()),
                Part::Caption => text = Some(table.caption.clone()),
                Part::Heading(c) | Part::Cell(c) => text = Some(cell(c, row)),
                Part::Pill => {}
                Part::Flag => match row.flag.as_ref().and_then(|flag| r.flags.get(flag)) {
                    Some(flag) => wanted = flag.clone(),
                    None => visible = false,
                },
                Part::Arrow(way) => visible &= row.change.is_some_and(|change| change.signum() == way),
            }
        } else {
            visible = false;
        }
        let place = Mat4::from_translation(r.pitch * piece.row.unwrap_or(0) as f32) * shape;
        let world = page * place;
        if piece.part == Part::Pill
            && visible
            && !r.leaving
            && let (Some(row), Some(viewer)) = (piece.row, &viewer)
        {
            r.areas[row] = area(&piece.bounds, world, viewer);
        }
        visible &= text.as_ref().is_none_or(|t| !t.is_empty());
        shown.set_if_neq(if visible { Visibility::Visible } else { Visibility::Hidden });
        if !visible {
            continue;
        }
        if let (Some(text), Some(layout)) = (text, &piece.text)
            && piece.last != text
        {
            let letters = osd_scene::text_mesh(&menu.fonts[&layout.font], &text, layout, &piece.bounds);
            mesh.0 = meshes.add(fe3d::mesh(&letters, &piece.bounds, piece.family));
            piece.last = text;
        }
        if material.0 != wanted {
            material.0 = wanted;
        }
        transform.set_if_neq(Transform::from_matrix(world));
    }
}

/// A press on a row, and the wheel or a finger that moves the list.
fn point(
    mut rankings: ResMut<Rankings>,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touches: Option<Res<Touches>>,
    wheel: Option<Res<AccumulatedMouseScroll>>,
) {
    if rankings.areas.iter().all(Option::is_none) {
        rankings.pressed = None;
        rankings.travel = 0.;
        return;
    }
    let Some(window) = windows.iter().next() else { return };
    let share = |p: Vec2| p / window.size();
    let finger = touches.as_ref().and_then(|t| t.iter_just_pressed().next().map(|t| t.position()));
    let click = buttons.filter(|b| b.just_pressed(MouseButton::Left)).and_then(|_| window.cursor_position());
    if let Some(at) = finger.or(click).map(share)
        && let Some(row) = rankings.areas.iter().position(|a| a.is_some_and(|a| a.contains(at)))
    {
        rankings.pressed = Some(row);
    }
    let mut travel = wheel.map_or(0., |w| match w.unit {
        MouseScrollUnit::Line => -w.delta.y,
        MouseScrollUnit::Pixel => -w.delta.y / 30.,
    });
    if let Some(touch) = touches.as_ref().and_then(|t| t.iter().next())
        && let Some(first) = rankings.areas[0]
        && first.height() > 0.
        && rankings.areas.iter().flatten().any(|a| a.contains(share(touch.start_position())))
    {
        travel -= share(touch.delta()).y / first.height();
    }
    if travel != 0. {
        rankings.travel += travel;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_table_has_its_own_columns() {
        let row = |text, kind| [text, kind, "library_simple=content", "null=anim", FIRST, "stacker_top=list"];
        let drivers = "null=driver_leaderboard";
        let teams = "null=team_leaderboard";
        assert_eq!(part(&row("text=driver", drivers)), Some((Part::Cell(Cell::Name), Some(Kind::Drivers))));
        assert_eq!(part(&row("text=team", drivers)), Some((Part::Cell(Cell::Team), Some(Kind::Drivers))));
        // The teams' rows call the team `driver`, their heading `team`.
        assert_eq!(part(&row("text=driver", teams)), Some((Part::Cell(Cell::Name), Some(Kind::Teams))));
        let heading = ["text=team", teams, "library_simple=content", "gadget/list_titles=titles"];
        assert_eq!(part(&heading), Some((Part::Heading(Cell::Name), Some(Kind::Teams))));
        assert_eq!(part(&row("text=driver", "null=race_results")), None);
        assert_eq!(part(&["text=title_0", "stacker_top=button_stack"]), None);
        assert_eq!(part(&["null=arrow_up", "library_simple=arrow", ARROW, "null=anim", FIRST]), Some((Part::Arrow(-1), None)));
    }

    #[test]
    fn the_handle_runs_from_end_to_end() {
        let table = |top, total| Table {
            kind: Kind::Teams, title: String::new(), caption: String::new(), headings: Row::default(),
            rows: Vec::new(), top, total, chosen: 0,
        };
        assert_eq!(handle(&table(0, 12)), None);
        assert_eq!(handle(&table(0, 48)), Some((0.25, 0.)));
        assert_eq!(handle(&table(36, 48)), Some((0.25, 0.75)));
    }
}
