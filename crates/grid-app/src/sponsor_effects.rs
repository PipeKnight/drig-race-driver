//! What a sponsor's verdict sets off on the sponsor pages of the career's
//! loading screen (`ScreenSponsorObjectivesUpdate`, 0x53EB80 and 0x53EE30)
//! [D]. The event `show_reward_passed` or `_failed` of a gadget brings the
//! gadget in (`results_art`), and its cues shake the camera, play the blow
//! and end with `spin_complete_passed` or `_failed`. That one bursts green
//! or red dust over the gadget and sends the money of an objective that was
//! met on its way into the total.
use std::{collections::HashMap, path::Path};

use bevy::prelude::*;
use grid_formats::{game_fs, osd, pssg};
use grid_tools::career::currency::Currency;

use crate::{
    fe_graft::{self, Art, Fill, Fonts, Library, Loaded, Paint, Rig},
    fe_world::{WorldAssets, WorldCamera},
    fe3d,
    garage_world::{Shake, Vibration, vibrations},
    hud_sound::{HudSink, Message},
    loading_screen::{Progress, ProgressUpdate},
    results_art::{LoadingBoard, SponsorUpdate, reveal, sponsor_screen},
};

/// The rate of `sponsor_offer_update` (0x48CF30): money a second [D].
const RATE: f64 = 50_000.;
/// The counter's sounds (0x49E2F0, 0x49E510) [D].
const TICKS: &str = "postrace_driveroffer_ticks";
const FINISH: &str = "postrace_driveroffer_finish";
/// See `career_podium`.
const LAYER: f32 = 1000.;

/// The total on its way: what came in, by the page's seconds.
#[derive(Clone, Debug, Default)]
struct Money {
    came: Vec<(f32, i64)>,
    /// Select brought it to its end.
    skipped: bool,
}

impl Money {
    fn target(&self) -> i64 {
        self.came.iter().map(|(_, amount)| amount).sum()
    }

    /// The sum on show at `t`: it runs at one rate to whatever has come in.
    fn shown(&self, t: f32) -> i64 {
        if self.skipped {
            return self.target();
        }
        let (mut shown, mut target) = (0f64, 0i64);
        for (i, &(at, amount)) in self.came.iter().enumerate() {
            target += amount;
            let until = self.came.get(i + 1).map_or(t, |next| next.0.min(t));
            shown = (shown + f64::from((until - at).max(0.)) * RATE).min(target as f64);
        }
        shown as i64
    }

    fn runs(&self, t: f32) -> bool {
        self.shown(t) < self.target()
    }
}

/// A gadget's turn.
struct Turn {
    at: f32,
    gadget: usize,
    dust: usize,
    met: bool,
    money: i64,
}

struct Page {
    board: usize,
    currency: Currency,
    rig: Rig,
    /// In the order the gadgets turn up.
    turns: Vec<Turn>,
    next: usize,
    /// The dust that burst, by its glyph instance.
    burst: Vec<usize>,
    money: Money,
    ticking: bool,
    vibrations: HashMap<String, Vibration>,
    shake: Option<Shake>,
}

impl Page {
    /// Runs the page on by `delta` seconds.
    fn step(&mut self, delta: f32, sounds: &mut Vec<Message>) {
        let sample = |name: &str| Message::Sample(name.to_owned());
        self.rig.now += delta;
        while let Some(turn) = self.turns.get(self.next).filter(|turn| turn.at <= self.rig.now) {
            self.rig.send(turn.gadget, if turn.met { "show_reward_passed" } else { "show_reward_failed" });
            self.next += 1;
        }
        let all = 0..self.rig.joints.len();
        self.rig.play(all.clone());
        for (joint, cue) in std::mem::take(&mut self.rig.cues) {
            match cue.name.as_str() {
                "sfx" => sounds.extend(cue.attribute("sample").map(sample)),
                "camera_shake" => {
                    let style = cue.attribute("style").and_then(|style| self.vibrations.get(style));
                    self.shake = style.map(|&v| Shake::new(v)).or(self.shake.take());
                }
                "spin_complete_passed" | "spin_complete_failed" => {
                    let Some(turn) = self.turns.iter().find(|turn| turn.gadget == joint) else { continue };
                    self.rig.send(turn.dust, if turn.met { "explode_green" } else { "explode_red" });
                    self.burst.push(turn.dust);
                    if turn.met && turn.money > 0 {
                        self.money.came.push((self.rig.now, turn.money));
                    }
                }
                _ => {}
            }
        }
        self.rig.pose(all);
        self.tick(sounds);
    }

    /// The counter's looped tick, and its last sound.
    fn tick(&mut self, sounds: &mut Vec<Message>) {
        let runs = self.money.runs(self.rig.now);
        if runs != self.ticking {
            if runs {
                sounds.push(Message::Sample(TICKS.into()));
            } else {
                sounds.extend([Message::StopSample(TICKS.into()), Message::Sample(FINISH.into())]);
            }
            self.ticking = runs;
        }
    }

    fn offset(&mut self, delta: f32) -> Vec3 {
        self.shake.as_mut().filter(|shake| shake.shaking()).map_or(Vec3::ZERO, |shake| shake.offset(delta))
    }
}

/// The page `board` of `update`, and its dust.
fn prepare(root: &Path, assets: &WorldAssets<'_>, database: &pssg::Tree<'_>, board: usize, update: &SponsorUpdate) -> Loaded<(Page, Art)> {
    let scene = &assets.scene;
    let mut library = Library { scenes: [scene, scene], trees: [database, database], clips: Vec::new(), of: HashMap::new() };
    let world = scene.node(crate::fe_world::LOADING.root).ok_or("no loading world")?;
    let (screen, enter) = sponsor_screen(update);
    let node = scene.node_in(world, screen).ok_or("no sponsor page")?;
    let fe_graft::Grafts { joints, tracks, nodes, base } = fe_graft::build(&mut library, node)?;
    library.link()?;
    let render = game_fs::read_to_string(root.join("frontend/persistentdatarender.xml"))?;
    let mut rig = Rig::new(library, joints, tracks, base, &render);
    let all = 0..rig.joints.len();
    rig.set(0, enter, 1.);
    let mut turns = Vec::new();
    for (row, line) in update.lines.iter().enumerate() {
        let find = |path: String| rig.find(all.clone(), 0, &path).ok_or_else(|| format!("no {path} on the sponsor page"));
        let (gadget, dust) = (find(row.to_string())?, find(format!("{row}.explosion"))?);
        let event = rig.joints[gadget].tracks.clone().find_map(|t| rig.clips[rig.tracks[t].clip].event("show_reward_passed"));
        let seconds = event.ok_or("a sponsor without its event")?.seconds(0.);
        turns.push(Turn { at: reveal(row, update.lines.len(), seconds).0, gadget, dust, met: line.met, money: line.money });
    }
    turns.sort_by(|a, b| a.at.total_cmp(&b.at));
    let nodes: Vec<_> = nodes.into_iter().map(|(_, n)| (0, n)).collect();
    let art = fe_graft::art(std::slice::from_ref(scene), &nodes, &rig, &mut Fonts::new(root), |i| {
        let owner = rig.joints[i].owner;
        turns.iter().any(|turn| turn.dust == owner).then_some(Fill::Mesh)
    })?;
    rig.pose(all);
    let page = Page {
        board,
        currency: update.currency.clone(),
        rig,
        turns,
        next: 0,
        burst: Vec::new(),
        money: Money::default(),
        ticking: false,
        vibrations: vibrations(&render),
        shake: None,
    };
    Ok((page, art))
}

/// The money beside the total of the page `board`.
#[derive(Component)]
pub(crate) struct Total {
    pub(crate) board: usize,
    pub(crate) layout: osd::TextLayout,
    pub(crate) bounds: [f32; 6],
    pub(crate) family: u32,
}

/// A piece of the dust of the page `board`.
#[derive(Component)]
struct Dust {
    board: usize,
    joint: usize,
    paint: Paint,
}

#[derive(Resource)]
struct Effects {
    pages: Vec<Page>,
    camera: Entity,
    fonts: Fonts,
    /// The page and the sum whose text was made last.
    written: Option<(usize, i64)>,
}

/// Adds the effects to the sponsor pages among `boards`. Returns the
/// materials that follow the light of the page on show.
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    camera: Entity,
    assets: &WorldAssets<'_>,
    database: &pssg::Tree<'_>,
    boards: &[LoadingBoard],
) -> Loaded<Vec<Handle<fe3d::Fe3dMaterial>>> {
    let sponsors: Vec<_> = boards.iter().enumerate().filter_map(|(i, b)| if let LoadingBoard::Sponsors(s) = b { Some((i, s)) } else { None }).collect();
    if sponsors.is_empty() {
        return Ok(Vec::new());
    }
    let reflection = crate::fe_world::reflection(&assets.bundle)?;
    let reflection = app.world_mut().resource_mut::<Assets<Image>>().add(reflection);
    let mut pages = Vec::new();
    let mut handles = Vec::new();
    for (board, update) in sponsors {
        let (page, Art { pieces, meshes, materials }) = prepare(root, assets, database, board, update)?;
        let images = fe_graft::images(root, &["frontend/b_garage.pssg", "frontend/b_persistent.pssg"], &fe_graft::textures(materials.values()))?;
        let world = app.world_mut();
        let images: HashMap<_, _> = images.into_iter().map(|(id, image)| (id, world.resource_mut::<Assets<Image>>().add(image))).collect();
        let meshes: HashMap<_, _> = meshes.into_iter().map(|(id, mesh)| (id, world.resource_mut::<Assets<Mesh>>().add(mesh))).collect();
        for piece in pieces {
            let material = &materials[&piece.material];
            let slot = |param: &str| material.texture(param).and_then(|name| images.get(name)).cloned().unwrap_or_default();
            let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(fe3d::Fe3dMaterial {
                shadow: Handle::default(),
                cull_back_faces: false,
                solid: true,
                two_sided: !fe3d::one_sided(material),
                sort_bias: page.rig.joints[piece.joint].layer as f32 * LAYER,
                reflection: reflection.clone(),
                dirt: slot("TDirt1"),
                pattern: slot("TPattern"),
                diffuse: slot("TDiffuseMap"),
                values: page.rig.paint(&piece.paint, piece.joint),
                constants: fe3d::Constants::default(),
            });
            handles.push(handle.clone());
            world.spawn((
                Dust { board, joint: piece.joint, paint: piece.paint },
                Mesh3d(meshes[&piece.mesh].clone()),
                MeshMaterial3d(handle),
                Transform::from_matrix(page.rig.worlds[piece.joint]),
                Visibility::Hidden,
            ));
        }
        pages.push(page);
    }
    app.insert_resource(Effects { pages, camera, fonts: Fonts::new(root), written: None })
        .add_systems(Update, run.after(ProgressUpdate).before(crate::fe_world::follow));
    Ok(handles)
}

#[expect(clippy::too_many_arguments)] // A Bevy system.
fn run(
    time: Res<Time<Real>>,
    mut progress: ResMut<Progress>,
    mut effects: ResMut<Effects>,
    sink: Option<Res<HudSink>>,
    mut cameras: Query<&mut WorldCamera>,
    mut dust: Query<(&Dust, &mut Transform, &mut Visibility, &MeshMaterial3d<fe3d::Fe3dMaterial>)>,
    mut totals: Query<(&Total, &mut Mesh3d)>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Effects { pages, camera, fonts, written } = &mut *effects;
    let current = progress.board();
    let mut sounds = Vec::new();
    // The page was left: its shake and its ticks end with it.
    for page in pages.iter_mut().filter(|page| Some(page.board) != current && progress.passed(page.board)) {
        if std::mem::take(&mut page.ticking) {
            sounds.push(Message::StopSample(TICKS.into()));
        }
    }
    let mut trembling = Vec3::ZERO;
    if let Some(page) = pages.iter_mut().find(|page| Some(page.board) == current) {
        let delta = time.delta_secs();
        page.step(delta, &mut sounds);
        trembling = page.offset(delta);
        // Select first ends the count (0x4A0F50) and leaves with the next
        // press [D].
        if progress.selected() && page.next == page.turns.len() && page.money.runs(page.rig.now) {
            page.money.skipped = true;
            page.tick(&mut sounds);
        }
        progress.block(false, page.money.runs(page.rig.now));
        let sum = page.money.shown(page.rig.now);
        if *written != Some((page.board, sum)) {
            *written = Some((page.board, sum));
            for (total, mut mesh) in totals.iter_mut().filter(|(total, _)| total.board == page.board) {
                match fonts.mesh(&page.currency.text(sum), &total.layout, &total.bounds, total.family) {
                    Ok(text) => mesh.0 = meshes.add(text),
                    Err(error) => warn!("sponsor page: {error}"),
                }
            }
        }
    }
    for (piece, mut transform, mut visibility, material) in &mut dust {
        let page = pages.iter().find(|page| page.board == piece.board && Some(page.board) == current);
        let Some(page) = page.filter(|page| page.burst.contains(&page.rig.joints[piece.joint].owner)) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Visible);
        transform.set_if_neq(Transform::from_matrix(page.rig.worlds[piece.joint]));
        let values = page.rig.paint(&piece.paint, piece.joint);
        if materials.get(&material.0).is_some_and(|m| m.values != values)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.values = values;
        }
    }
    if let Ok(mut camera) = cameras.get_mut(*camera)
        && camera.shake != trembling
    {
        camera.shake = trembling;
    }
    if let Some(sink) = &sink {
        for sound in sounds {
            sink.send(sound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results_art::SponsorLine;

    #[test]
    fn the_total_runs_at_one_rate_and_takes_in_what_comes_meanwhile() {
        let mut money = Money { came: vec![(1., 25_000), (1.25, 50_000)], skipped: false };
        let near = |money: &Money, t: f32, sum: i64| assert!((money.shown(t) - sum).abs() <= 1, "{} at {t}, not {sum}", money.shown(t));
        for (t, sum) in [(0.5, 0), (1., 0), (1.1, 5_000), (1.25, 12_500), (2.5, 75_000), (9., 75_000)] {
            near(&money, t, sum);
        }
        assert!(money.runs(1.1) && !money.runs(2.6));
        // A pause between two sums: the count stops and starts again.
        let paused = Money { came: vec![(1., 5_000), (2., 5_000)], skipped: false };
        for (t, sum) in [(1.05, 2_500), (1.5, 5_000), (2.05, 7_500), (2.2, 10_000)] {
            near(&paused, t, sum);
        }
        money.skipped = true;
        assert_eq!(money.shown(1.1), 75_000);
    }

    /// Three sponsors, the second one missed: every verdict shakes and
    /// sounds, bursts its own colour, and only met ones pay.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn each_verdict_bursts_and_only_met_ones_pay() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let spec = &crate::fe_world::LOADING;
        let read = |file: &str| game_fs::read(root.join(file)).unwrap();
        let (database, bundle) = (read(spec.package), read(spec.bundle));
        let (tree, bundle) = (pssg::read_tree(&database).unwrap(), pssg::read_tree(&bundle).unwrap());
        let assets = WorldAssets { scene: osd::read_scene(&tree).unwrap(), bundle, params: "" };
        let line = |met: bool| SponsorLine { met, money: if met { 10_000 } else { 0 }, ..default() };
        for team_mate in [false, true] {
            let update = SponsorUpdate { team_mate, lines: vec![line(true), line(false), line(true)], ..default() };
            // What the graphics card gets: a flat picture for the cube ends the game.
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>().init_asset::<Mesh>().init_asset::<fe3d::Fe3dMaterial>();
            let camera = app.world_mut().spawn_empty().id();
            let handles = install(&mut app, &root, camera, &assets, &tree, &[LoadingBoard::Sponsors(update.clone())]).unwrap();
            let (materials, images) = (app.world().resource::<Assets<fe3d::Fe3dMaterial>>(), app.world().resource::<Assets<Image>>());
            assert!(handles.len() >= 3 * 11);
            for handle in &handles {
                let cube = images.get(&materials.get(handle).unwrap().reflection).expect("a reflection");
                let view = cube.texture_view_descriptor.as_ref().and_then(|view| view.dimension);
                assert_eq!(view, Some(bevy::render::render_resource::TextureViewDimension::Cube));
            }
            let (mut page, art) = prepare(&root, &assets, &tree, 0, &update).unwrap();
            assert!(art.pieces.len() >= 3 * 11, "{} pieces of dust", art.pieces.len());
            assert_eq!(page.turns.iter().map(|turn| turn.met).collect::<Vec<_>>(), [true, true, false], "the left column first");
            let (mut sounds, mut shakes, mut bright) = (Vec::new(), 0, [0f32; 3]);
            let mut hues = [Vec3::ZERO; 3];
            for _ in 0..300 {
                let before = page.shake.is_some();
                page.step(1. / 60., &mut sounds);
                if page.offset(1. / 60.) != Vec3::ZERO {
                    shakes += 1;
                } else if before {
                    page.shake = None;
                }
                for piece in &art.pieces {
                    let owner = page.rig.joints[piece.joint].owner;
                    let turn = page.turns.iter().position(|turn| turn.dust == owner).unwrap();
                    let values = page.rig.paint(&piece.paint, piece.joint);
                    if page.burst.contains(&owner) && values.colour.w > bright[turn] {
                        (bright[turn], hues[turn]) = (values.colour.w, values.colour.truncate());
                    }
                }
            }
            println!("bright {bright:?} hues {hues:?} shaking frames {shakes} sounds {}", sounds.len());
            assert!(bright.iter().all(|&b| b > 0.05), "{bright:?}");
            assert!(hues[0].y > hues[0].x && hues[2].x > hues[2].y, "green for met, red for missed: {hues:?}");
            assert!((60..=80).contains(&shakes), "three times 0.4 s, not {shakes} frames");
            let count = |name: &str| sounds.iter().filter(|m| matches!(m, Message::Sample(s) if s == name)).count();
            assert_eq!([count("postrace_driveroffer_whack"), count("postrace_bank_whooshes"), count(TICKS), count(FINISH)], [3, 3, 2, 2]);
            assert_eq!(page.money.shown(page.rig.now), 20_000);
            let last = art.pieces.iter().map(|p| page.rig.paint(&p.paint, p.joint).colour.w).fold(0., f32::max);
            assert!(last < 0.02, "the dust is gone in the end: {last}");
        }
    }
}
