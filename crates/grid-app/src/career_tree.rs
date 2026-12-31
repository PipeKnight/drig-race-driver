//! The tree page of a career knockout, which stands before the race's picture
//! once a match is over (`ScreenKnockOutTree`, glyph `comp_tree`;
//! docs/CAREER_RESEARCH.md section 17). What it shows and when is
//! `grid_tools::career::knockout::page`; this is its glyph, camera and sound.
use std::{collections::HashMap, ops::Range, path::{Path, PathBuf}};

use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat},
};
use grid_formats::{game_fs, osd, pssg};
use grid_tools::career::knockout::{Knockout, page::{self, Act, Bar, Place, Tour}};

use crate::{
    fe_graft::{self, Art, Fill, Fonts, Joint, Library, Loaded, Paint, Rig},
    fe_world::WorldAssets,
    fe3d,
    garage_world::{Shake, Vibration, vibrations},
    hud_sound::Message,
    osd_scene::{self, OsdDisplay},
    input::Actions,
    menu_panel::{Key, Owner, Pointer, Prompt},
    pause_menu::{Labels, Repeat, nav},
    post_race::{PostRace, ResultsCamera, Stage},
    race_start::drift_stage,
    track_grade::overlay::Overlay,
    transition::{BORDER_SECONDS, Borders, Fade, Next, Speed},
};

const NODE: &str = "screen/comp_tree=comp_tree";
const PICTURES: [&str; 2] = ["frontend/b_garage.pssg", "frontend/b_persistent.pssg"];
/// The page's lights: a zone of the race's group [D fe_paramcontrol.xml].
const LIGHTS: (&str, &str) = ("ingame", "comp_tree");
/// The original's bars and titles look brushed: the pattern map's first line of
/// texels runs along them and does not change across, 7.56 texels to a unit
/// where `PatternScale` 80 says 3.2 [M, 0.95 correlation on four bars of two
/// columns]. The cause is not known; every other page shows the map as it is.
const BRUSHED: f32 = 7.56 / (256. / 80.);
/// The camera style `comp_tree_scroll`: 0.4 s, easing out [D].
const TRAVEL: f32 = 0.4;
/// The half of the tree that only 16 drivers fill.
const LOWER: &str = "comp_visibility_set0";
/// See `career_podium`.
const SORT: f32 = 1000.;
const LAYER: usize = 49;

/// The words on the page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Content {
    pub(crate) tree: Knockout,
    /// Name and team of every driver of the tree, in its order.
    pub(crate) drivers: Vec<(String, String)>,
}

/// A result under a name: points, a time, or that there is none (0x547460) [D].
fn result(labels: &Labels, time: bool, value: Option<f64>) -> String {
    match value {
        None => labels.get("net_lobby_status_dnf").to_owned(),
        Some(seconds) if time => crate::race_hud::osd_clock(seconds),
        Some(points) if points as i64 == 1 => labels.get("post_race_stats_drift_score_single").to_owned(),
        Some(points) => labels.get("post_race_stats_drift_score_multiple").replace("[SCORE]", &crate::drift_event::grouped(points as i64)),
    }
}

/// The titles of the rounds, from the first column on. A tree of 8 has no
/// quarterfinal (`knockout_tree_small`, `knockout_tree_full`) [D].
fn titles(rounds: usize) -> Vec<&'static str> {
    let mut titles = vec!["comp_tree_firstround_title", "comp_tree_quarterfinal_title", "comp_tree_semifinal_title", "comp_tree_final_title"];
    if rounds < 4 {
        titles.remove(1);
    }
    titles
}

/// `1_0` as round and match.
fn place(name: &str) -> Option<Place> {
    let (round, at) = name.split_once('_')?;
    Some((round.parse().ok()?, at.parse().ok()?))
}

fn plain(joint: &Joint) -> &str {
    joint.name.split('!').next().unwrap_or_default()
}

/// The match and side of the bar the node `at` belongs to, and the bar's node.
fn bar_of(joints: &[Joint], at: usize) -> Option<(Place, usize, usize)> {
    let around = std::iter::successors(Some(at), |&i| (i > 0).then(|| joints[i].owner));
    let bar = around.into_iter().find(|&i| joints[i].glyph == "comp_tree_name")?;
    Some((place(plain(&joints[joints[bar].owner]))?, plain(&joints[bar]).parse().ok()?, bar))
}

/// What the page draws of the node `at`; `None` for a part out of sight.
fn fill(joints: &[Joint], at: usize, content: &Content, bars: &[Bar], labels: &Labels) -> Option<Fill> {
    let rounds = content.tree.length();
    let mut around = std::iter::successors(Some(at), |&i| joints[i].parent);
    if rounds < 4 && around.any(|i| plain(&joints[i]) == LOWER) {
        return None;
    }
    let (glyph, name) = (joints[joints[at].owner].glyph.as_str(), plain(&joints[at]));
    if glyph == "comp_tree" {
        let column = name.strip_prefix("title")?.parse::<usize>().ok()?;
        return titles(rounds).get(column.checked_sub(1)?).map(|key| Fill::Text(labels.get(key).to_owned()));
    }
    let Some((place, side, _)) = bar_of(joints, at) else {
        // The lines between the rounds.
        return Some(Fill::Mesh);
    };
    if glyph != "comp_tree_name" {
        return Some(Fill::Mesh);
    }
    let bar = bars.iter().find(|bar| (bar.place, bar.side) == (place, side))?;
    let (driver, team) = &content.drivers[bar.driver];
    match name {
        "header" => Some(Fill::Text(driver.clone())),
        "teamname" => Some(Fill::Text(team.clone())),
        "points" => bar.result.map(|value| Fill::Text(result(labels, content.tree.time(), value))),
        "back_slash" => bar.result.map(|_| Fill::Mesh),
        "arrow" => bar.arrow().then_some(Fill::Mesh),
        _ => None,
    }
}

/// The page under way, without what it draws.
struct Course {
    rig: Rig,
    tour: Tour,
    /// The nodes of the bars, by match and side.
    bars: HashMap<(Place, usize), usize>,
    own: Bar,
    /// The camera of each match and what it looks at.
    cameras: HashMap<Place, [usize; 2]>,
    /// Where the camera travels from and to, and since when.
    from: [Vec3; 2],
    to: Place,
    since: f32,
    vibrations: HashMap<String, Vibration>,
    shake: Option<Shake>,
}

impl Course {
    fn all(&self) -> Range<usize> {
        0..self.rig.joints.len()
    }

    /// The bars of a round, or of one of its matches.
    fn round(&self, round: usize, only: Option<usize>) -> Vec<usize> {
        let of = |((place, _), _): &(&(Place, usize), &usize)| place.0 == round && only.is_none_or(|at| place.1 == at);
        self.bars.iter().filter(of).map(|(_, &at)| at).collect()
    }

    fn stands(&self, place: Place) -> [Vec3; 2] {
        self.cameras[&place].map(|i| self.rig.worlds[i].w_axis.truncate())
    }

    /// The camera's place and target, without its trembling.
    fn view(&self) -> [Vec3; 2] {
        let t = ((self.rig.now - self.since) / TRAVEL).clamp(0., 1.);
        // `}`: it starts at speed and comes to rest.
        let share = 1. - (1. - t) * (1. - t);
        let ([from, from_target], [to, to_target]) = (self.from, self.stands(self.to));
        [from.lerp(to, share), from_target.lerp(to_target, share)]
    }

    fn travel(&mut self, to: Place) {
        (self.from, self.to, self.since) = (self.view(), to, self.rig.now);
    }

    /// The sounds of a round's laurels hang on the first bar (0x548A40) [D].
    fn sounds(&mut self, event: &str) {
        if let Some(&first) = self.bars.get(&((0, 0), 0)) {
            self.rig.wait(first, event);
        }
    }

    fn colour(&mut self, bar: usize, event: &str) {
        for i in self.all().filter(|&i| i == bar || self.rig.joints[i].owner == bar && !self.rig.joints[i].glyph.is_empty()).collect::<Vec<_>>() {
            self.rig.send(i, event);
        }
    }

    fn step(&mut self, delta: f32, sounds: &mut Vec<Message>) {
        self.rig.now += delta;
        for act in self.tour.step(delta) {
            match act {
                Act::Move(place) => self.travel(place),
                Act::Arrows(round, only) => {
                    for bar in self.round(round, only) {
                        self.rig.send(bar, "animate_on");
                    }
                    self.sounds("arrow_sfx");
                }
                Act::Flip(round) => {
                    for bar in self.round(round, None) {
                        self.rig.send(bar, "flip_on");
                        self.rig.send(bar, "delayed_animate_on");
                    }
                    self.sounds("delayed_arrow_sfx");
                }
                Act::Highlight => {
                    sounds.push(Message::Sample("new_personal_best".into()));
                    self.colour(self.bars[&(self.own.place, self.own.side)], self.own.look.event());
                }
                Act::Ready => {}
            }
        }
        self.rig.play(self.all());
        for (_, cue) in std::mem::take(&mut self.rig.cues) {
            match cue.name.as_str() {
                "sfx" => sounds.extend(cue.attribute("sample").map(|name| Message::Sample(name.to_owned()))),
                "camera_shake" => {
                    if let Some(&vibration) = cue.attribute("style").and_then(|style| self.vibrations.get(style)) {
                        self.shake = Some(Shake::new(vibration));
                    }
                }
                _ => {}
            }
        }
        self.rig.pose(self.all());
    }
}

/// The page ready to be drawn.
struct Prepared {
    course: Course,
    art: Art,
    images: HashMap<String, Image>,
    cube: Image,
    lights: fe3d::Lights,
    fov: f32,
}

/// Reads the page for `content`. None when there is no page after this match.
fn prepare(root: &Path, labels: &Labels, content: &Content) -> Loaded<Option<Prepared>> {
    let Some(tour) = Tour::new(&content.tree) else { return Ok(None) };
    let spec = &crate::fe_world::LOADING;
    let (database, bundle) = (game_fs::read(root.join(spec.package))?, game_fs::read(root.join(spec.bundle))?);
    let (tree, bundle) = (pssg::read_tree(&database)?, pssg::read_tree(&bundle)?);
    let params = game_fs::read_to_string(root.join("frontend/fe_paramcontrol.xml"))?;
    let assets = WorldAssets { scene: osd::read_scene(&tree)?, bundle, params: &params };
    let scene = &assets.scene;
    let mut library = Library { scenes: [scene, scene], trees: [&tree, &tree], clips: Vec::new(), of: HashMap::new() };
    let world = scene.node(spec.root).ok_or("no loading world")?;
    let node = scene.node_in(world, NODE).ok_or("no tree page")?;
    let fe_graft::Grafts { joints, tracks, nodes, base } = fe_graft::build(&mut library, node)?;
    library.link()?;
    let render = game_fs::read_to_string(root.join("frontend/persistentdatarender.xml"))?;
    let rig = Rig::new(library, joints, tracks, base, &render);
    let all = 0..rig.joints.len();
    let bars: HashMap<_, _> =
        all.clone().filter_map(|i| bar_of(&rig.joints, i).filter(|b| b.2 == i)).map(|(place, side, i)| ((place, side), i)).collect();
    let shown = page::bars(&content.tree);
    let own = *shown.iter().rfind(|bar| bar.driver == 0).ok_or("no bar of the player")?;
    let camera = |i: usize, kind: &str| scene.nodes[nodes[i].1].name() == format!("{kind}=set_cam");
    let mut cameras = HashMap::new();
    for eye in all.clone().filter(|&i| camera(i, "camera")) {
        let set = rig.joints[eye].owner;
        let target = all.clone().find(|&i| rig.joints[i].owner == set && camera(i, "target")).ok_or("a match without a target")?;
        cameras.insert(place(plain(&rig.joints[set])).ok_or("a match without a name")?, [eye, target]);
    }
    let eye = cameras.get(&tour.opening()).ok_or("no camera for the match")?[0];
    let fov = scene.cameras.iter().find(|c| c.node == nodes[eye].1).ok_or("no lens on the tree page")?.fov_degrees.to_radians();

    let mut course = Course {
        from: [Vec3::ZERO; 2],
        to: tour.opening(),
        since: -TRAVEL,
        tour,
        bars,
        own,
        cameras,
        vibrations: vibrations(&render),
        shake: None,
        rig,
    };
    // The page as it opens (0x547460): the colours, the player's way, the
    // rounds still to come face down and the laurels that are yet to fall.
    for bar in &shown {
        let Some(&at) = course.bars.get(&(bar.place, bar.side)) else { return Err(format!("no bar {bar:?}").into()) };
        // The player's next bar takes its colour later.
        let look = if course.tour.goes_on() && *bar == own { page::Look::Known } else { bar.look };
        for i in all.clone().filter(|&i| i == at || course.rig.joints[i].owner == at && !course.rig.joints[i].glyph.is_empty()).collect::<Vec<_>>() {
            course.rig.set(i, look.event(), 1.);
        }
    }
    for ((round, at), top) in page::way(&content.tree) {
        let name = format!("l{round}_{at}");
        let Some(line) = all.clone().find(|&i| course.rig.joints[i].name == name) else { continue };
        course.rig.set(line, "ko_tree_winner", 1.);
        if let Some(half) = course.rig.find(all.clone(), line, if top { "line_top" } else { "line_bottom" }) {
            course.rig.set(half, "ko_tree_winner", 1.);
        }
    }
    for round in course.tour.hidden() {
        for bar in course.round(round, None) {
            course.rig.set(bar, "flip_off", 1.);
            course.rig.set(bar, "animate_off", 1.);
        }
    }
    let (round, only) = course.tour.away();
    for bar in course.round(round, only) {
        course.rig.set(bar, "animate_off", 1.);
    }

    let mut fonts = Fonts::new(root);
    close_up(scene, &nodes, &mut course.rig, &mut fonts, content, &shown)?;
    course.rig.pose(all);
    course.from = course.stands(course.to);
    // Both halves of the library are this one package.
    let nodes: Vec<_> = nodes.into_iter().map(|(_, n)| (0, n)).collect();
    let art = fe_graft::art(std::slice::from_ref(scene), &nodes, &course.rig, &mut fonts, |i| {
        fill(&course.rig.joints, i, content, &shown, labels)
    })?;
    let images = fe_graft::images(root, &PICTURES, &fe_graft::textures(art.materials.values()))?;
    let lights = fe3d::Lights::read(assets.params, LIGHTS.0, Some(LIGHTS.1)).ok_or("no lights for the tree page")?;
    let cubes = osd::read_cubemaps(&assets.bundle)?;
    let mut cube = osd_scene::cube(cubes.iter().find(|c| c.id == spec.reflection).ok_or("loading reflection missing")?);
    cube.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    Ok(Some(Prepared { course, art, images, cube, lights, fov }))
}

/// `stacker_left=pill_text`: the stroke and the result follow the end of the
/// team's name, as far behind it as they are saved behind its box.
fn close_up(scene: &osd::Scene<'_>, nodes: &[(usize, usize)], rig: &mut Rig, fonts: &mut Fonts, content: &Content, bars: &[Bar]) -> Loaded<()> {
    for (i, &(_, node)) in nodes.iter().enumerate() {
        if plain(&rig.joints[i]) != "teamname" {
            continue;
        }
        let Some((place, side, owner)) = bar_of(&rig.joints, i) else { continue };
        let Some(bar) = bars.iter().find(|bar| (bar.place, bar.side) == (place, side)) else { continue };
        let node = &scene.nodes[node];
        let layout = node.text.as_ref().ok_or("a team's name without a font")?;
        let [_, end] = osd_scene::text_span(fonts.get(&layout.font)?, &content.drivers[bar.driver].1, layout, &node.bounds);
        let shift = end - node.bounds[0].max(node.bounds[3]);
        for joint in rig.joints.iter_mut().filter(|j| j.owner == owner && matches!(plain(j), "back_slash" | "points")) {
            joint.local[12] += shift;
        }
    }
    Ok(())
}

#[derive(Component)]
struct Drawn {
    joint: usize,
    paint: Paint,
}

/// The page in the picture.
#[derive(Resource)]
pub(crate) struct TreePage {
    course: Course,
    lights: fe3d::Lights,
    pulse: fe3d::Pulse,
    image: Handle<Image>,
    display: Handle<OsdDisplay>,
    camera: Entity,
    /// The picture's own node over the race, for a race without a merge pass.
    node: Entity,
    entities: Vec<Entity>,
    /// Continue was chosen.
    left: bool,
    /// When the page was ready, on its clock: the bars grow with it.
    since: Option<f32>,
}

impl TreePage {
    /// Whether Continue shows; Select does nothing before.
    fn ready(&self) -> bool {
        self.course.tour.ready()
    }

    /// Whether Find My Team Mate shows, and then whether it reads Find Me.
    fn finder(&self) -> Option<bool> {
        self.course.tour.finder()
    }

    /// The buttons under the page [D: its `info_item`s], once the bars are as
    /// large as any page's; before, they are slim [V].
    pub(crate) fn prompts(&self, labels: &Labels) -> Option<Vec<Prompt>> {
        if self.since.is_none_or(|since| self.course.rig.now - since < BORDER_SECONDS) {
            return None;
        }
        let mut prompts = vec![Prompt::new(Key::Select, labels.get("default_buttontext_continue"))];
        if let Some(at_mate) = self.finder() {
            let id = if at_mate { "driver_leaderboard_goto_player" } else { "driver_leaderboard_goto_team_mate" };
            prompts.push(Prompt::new(Key::Button3, labels.get(id)));
        }
        Some(prompts)
    }

    fn find(&mut self) {
        if let Some(place) = self.course.tour.find() {
            self.course.travel(place);
        }
    }
}

/// What a race of a knockout needs to show the page on its way out.
#[derive(Resource)]
struct Host {
    root: PathBuf,
    /// The career's files.
    dir: PathBuf,
    player: String,
    nationality: Option<String>,
    shown: bool,
}

/// The race's picture behind the page.
#[derive(Resource)]
pub(crate) struct Backdrop(pub(crate) ResultsCamera);

/// Prepares a career race for the page; only the matches of a knockout have
/// one.
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &grid_tools::route::Route,
    driving: &crate::Driving,
    profile: &crate::settings::Settings,
    result: &Path,
) {
    let path = crate::career_screen::ResultPath::new(result.to_owned(), None);
    let Some(dir) = path.knockout() else { return };
    let loaded;
    let world = app.world();
    let markers = if let Some(stage) = world.get_resource::<drift_stage::Stage>() {
        Some(&stage.markers)
    } else if let Some(pair) = world.get_resource::<drift_stage::LoadedPair>() {
        Some(&pair.markers)
    } else {
        loaded = drift_stage::LoadedPair::load(root, route, driving);
        loaded.as_ref().map(|pair| &pair.markers).ok()
    };
    let backdrop = markers.ok_or_else(|| "no staged pair".into()).and_then(|pair| ResultsCamera::behind_the_tree(root, route, driving.runtime.track(), pair));
    match backdrop {
        Ok(camera) => { app.insert_resource(Backdrop(camera)); }
        Err(error) => warn!("The camera behind the tree page is unavailable for {}: {error}", route.path()),
    }
    if let Some(career) = crate::career_screen::saved_career(dir) {
        let level = profile.sound_speech.unwrap_or(crate::pause_menu::Options::default().speech);
        crate::guide_voice::install(app, root, level, crate::speech_sound::Voice::of(profile, root), &career);
    }
    fe3d::plugin(app);
    osd_scene::display_plugin(app);
    app.insert_resource(Host {
        root: root.to_owned(),
        dir: dir.to_owned(),
        player: profile.player_label().to_owned(),
        nationality: profile.nationality.clone(),
        shown: false,
    })
    .add_systems(First, turn.before(crate::transition::finish))
    .add_systems(Update, (control.after(crate::post_race::update), draw).chain().run_if(resource_exists::<TreePage>));
    if crate::settings::diagnostics().results_shot.is_some() {
        app.add_systems(Update, shots.after(draw).run_if(resource_exists::<TreePage>));
    }
}

/// The page stands between the race's fade out and what follows: the race has
/// left, so its result is written and nothing else takes the player's input.
/// Black, the page opens; black again, the race goes where it was going.
fn turn(world: &mut World) {
    let Some(fade) = world.get_resource::<Fade>().filter(|fade| fade.is_black()) else { return };
    // Neither Save and Exit nor Retire Event lead here [V: giving up the
    // event goes straight to GRID World].
    let codes = [crate::event_menu::BACK_TO_MENU, crate::career_screen::CAREER_NEXT_ROUND].map(|code| Next::Code(code as u8));
    let due = fade.next().is_some_and(|next| codes.contains(&next));
    if let Some(goes_on) = world.get_resource::<TreePage>().filter(|page| page.left).map(|page| page.course.tour.goes_on()) {
        close(world);
        world.resource_mut::<PostRace>().stage = Stage::Hidden;
        #[cfg(not(target_os = "android"))]
        if goes_on && world.contains_resource::<crate::next_match::Kept>() {
            match crate::next_match::begin(world) {
                Ok(()) => {
                    world.resource_mut::<Host>().shown = false;
                    return;
                }
                Err(error) => warn!("The next match loads like any race: {error}"),
            }
        }
        #[cfg(target_os = "android")]
        let _ = goes_on;
    }
    let mut host = world.resource_mut::<Host>();
    if !due || std::mem::replace(&mut host.shown, true) {
        return;
    }
    let (root, dir, player, nationality) = (host.root.clone(), host.dir.clone(), host.player.clone(), host.nationality.clone());
    let Some(viewer) = world.query_filtered::<Entity, With<crate::ViewerCamera>>().iter(world).next() else { return };
    let began = std::time::Instant::now();
    let labels = world.resource::<Labels>();
    let page = crate::career_screen::catalogue(&root, labels, nationality.as_deref()).and_then(|cat| {
        let content = crate::career_screen::LoadingStandings::capture(&dir, true).and_then(|event| event.tree(&cat, labels, &player));
        let page = content.map_or(Ok(None), |content| prepare(&root, labels, &content))?;
        Ok(page.map(|page| (page, cat)))
    });
    match page {
        Ok(Some((page, cat))) => {
            let won = page.course.tour.goes_on();
            open(world, viewer, page);
            // What the guide says to it. How often it was heard stays out of
            // the career's save, which only the career's own screen writes.
            if let (Some(mut voice), Some(mut career)) =
                (world.get_resource_mut::<crate::guide_voice::GuideVoice>(), crate::career_screen::saved_career(&dir))
            {
                let moment = grid_tools::career::guide::Moment { bracket: Some(won), ..Default::default() };
                voice.open("speech_knockout_tree", &cat, &mut career, &moment);
            }
            world.resource_mut::<PostRace>().stage = Stage::Tree;
            if let Some(mut borders) = world.get_resource_mut::<Borders>() {
                *borders = Borders::over_scene();
            }
            world.resource_mut::<Fade>().fade_to_clear(Speed::Normal, "knockout_tree");
            log_line!("career_tree version=1 event=loaded ms={}", began.elapsed().as_millis());
        }
        Ok(None) => log_line!("career_tree version=1 event=none"),
        Err(error) => warn!("The tree page is unavailable: {error}"),
    }
}

/// Diagnostics `results_shot`: the page as it opens, with its laurels down
/// and as it waits for Continue, to `window-shot-tree-<round>-<n>.png`.
fn shots(page: Res<TreePage>, mut commands: Commands, mut taken: Local<usize>, mut ready: Local<f32>) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    if page.is_added() {
        (*taken, *ready) = (0, f32::INFINITY);
    }
    let now = page.course.rig.now;
    if page.ready() {
        *ready = ready.min(now);
    }
    if [0.8, page::MOVE - 0.1, *ready + 0.8].get(*taken).is_some_and(|&at| now >= at) {
        let name = format!("window-shot-tree-{}-{}.png", page.course.tour.opening().0, *taken);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(crate::settings::data_dir().join(name)));
        *taken += 1;
    }
}

/// Continue and Find My Team Mate.
#[allow(clippy::too_many_arguments)]
fn control(
    mut page: ResMut<TreePage>,
    mut actions: ResMut<Actions>,
    mut pointer: Pointer,
    mut fade: ResMut<Fade>,
    driving: Res<crate::Driving>,
    time: Res<Time<Real>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    (mut repeat, mut waited): (Local<Repeat>, Local<f32>),
) {
    let pointed = pointer.read(Owner::Page);
    let pressed = nav(&actions, &mut repeat, time.delta_secs());
    let pressed = pointed.merge(pressed, &mut actions);
    if page.is_added() {
        *waited = 0.;
    }
    if !page.ready() || page.left {
        return;
    }
    // An unattended run goes on by itself, as from the results.
    let unattended = crate::settings::diagnostics().results_continue.filter(|_| driving.scripted_ticks.is_some());
    *waited += time.delta_secs();
    let sample = if pressed.select || unattended.is_some_and(|after| f64::from(*waited) >= after) {
        page.left = true;
        fade.fade_to_black(Speed::Quick, "knockout_tree_left");
        "select"
    } else if pressed.button3 && page.finder().is_some() {
        page.find();
        "raceout_drift_udlr"
    } else {
        return;
    };
    if let Some(sink) = &sink {
        sink.send(Message::Sample(sample.into()));
    }
}

/// Puts the page before the picture of `viewer`.
fn open(world: &mut World, viewer: Entity, prepared: Prepared) {
    let Prepared { course, art: Art { pieces, meshes, materials }, images, cube, lights, fov } = prepared;
    let meshes: HashMap<_, _> = meshes.into_iter().map(|(id, mesh)| (id, world.resource_mut::<Assets<Mesh>>().add(mesh))).collect();
    let images: HashMap<_, _> = images.into_iter().map(|(id, image)| (id, world.resource_mut::<Assets<Image>>().add(image))).collect();
    let reflection = world.resource_mut::<Assets<Image>>().add(cube);
    let constants = lights.constants(None, None, 0.).on_a_clear_picture();
    let target = Image::new_target_texture(16, 16, TextureFormat::Rgba8UnormSrgb, None);
    let image = world.resource_mut::<Assets<Image>>().add(target);
    let display = world.resource_mut::<Assets<OsdDisplay>>().add(OsdDisplay::new(image.clone()));
    let camera = world
        .spawn((
            Camera3d::default(),
            Camera { order: -17, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
            RenderTarget::Image(image.clone().into()),
            Projection::Perspective(PerspectiveProjection { fov, aspect_ratio: 16. / 9., near: 1., far: 10_000., ..default() }),
            Transform::default(),
            Tonemapping::None,
            if cfg!(target_os = "android") { Msaa::Off } else { Msaa::Sample4 },
            RenderLayers::layer(LAYER),
        ))
        .id();
    let node = world
        .spawn((
            Node { position_type: PositionType::Absolute, width: percent(100.), height: percent(100.), ..default() },
            MaterialNode(display.clone()),
            // Under the bars and their buttons.
            GlobalZIndex(-1),
            Pickable::IGNORE,
            UiTargetCamera(viewer),
        ))
        .id();
    let mut entities = vec![camera, node];
    let count = pieces.len();
    for piece in pieces {
        let material = &materials[&piece.material];
        let slot = |param: &str| material.texture(param).and_then(|name| images.get(name)).cloned().unwrap_or_default();
        let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(fe3d::Fe3dMaterial {
            shadow: Handle::default(),
            cull_back_faces: false,
            solid: true,
            two_sided: !fe3d::one_sided(material),
            sort_bias: course.rig.joints[piece.joint].layer as f32 * SORT,
            reflection: reflection.clone(),
            dirt: slot("TDirt1"),
            pattern: slot("TPattern"),
            diffuse: slot("TDiffuseMap"),
            values: course.rig.paint(&piece.paint, piece.joint),
            constants,
        });
        let mesh = match piece.text {
            Some(text) => world.resource_mut::<Assets<Mesh>>().add(text),
            None => meshes[&piece.mesh].clone(),
        };
        let place = Transform::from_matrix(course.rig.worlds[piece.joint]);
        entities.push(
            world
                .spawn((Drawn { joint: piece.joint, paint: piece.paint }, Mesh3d(mesh), MeshMaterial3d(handle), place, RenderLayers::layer(LAYER)))
                .id(),
        );
    }
    log_line!("career_tree version=1 event=open pieces={count} match={:?} goes_on={}", course.tour.opening(), course.tour.goes_on());
    world.insert_resource(TreePage { course, lights, pulse: fe3d::Pulse::default(), image, display, camera, node, entities, left: false, since: None });
}

/// Takes the page away.
fn close(world: &mut World) {
    let Some(page) = world.remove_resource::<TreePage>() else { return };
    for entity in page.entities {
        world.despawn(entity);
    }
    if let Some(mut overlay) = world.get_resource_mut::<Overlay>() {
        overlay.page = None;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    time: Res<Time<Real>>,
    mut page: ResMut<TreePage>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut cameras: Query<(&Camera, &mut Transform, &mut Projection), Without<Drawn>>,
    viewer: Query<(Entity, &GlobalTransform, Option<&crate::track_grade::TrackGrade>), With<crate::ViewerCamera>>,
    (track, mut borders): (Option<Res<crate::car_reflections::SceneryEnvironment>>, Option<ResMut<Borders>>),
    mut pieces: Query<(&Drawn, &mut Transform, &MeshMaterial3d<fe3d::Fe3dMaterial>)>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
    (mut images, mut displays): (ResMut<Assets<Image>>, ResMut<Assets<OsdDisplay>>),
    (mut overlay, mut nodes): (Option<ResMut<Overlay>>, Query<&mut Visibility, With<MaterialNode<OsdDisplay>>>),
) {
    let page = &mut *page;
    // As the fade that shows the page: on a slow frame the clock must not run
    // ahead of it, or the opening passes behind black.
    let delta = time.delta_secs().min(crate::transition::MAX_STEP);
    let was_ready = page.ready();
    let mut sounds = Vec::new();
    page.course.step(delta, &mut sounds);
    if page.ready() && !was_ready {
        log_line!("career_tree version=1 event=ready team_mate={}", page.finder().is_some());
        page.since = Some(page.course.rig.now);
        if let Some(borders) = &mut borders {
            borders.slide_on();
        }
    }
    for sound in sounds {
        if let Some(sink) = &sink {
            sink.send(sound);
        }
    }
    // The picture is as large as the race's.
    let viewer = viewer.iter().next();
    let size = viewer.and_then(|viewer| cameras.get(viewer.0).ok()?.0.physical_target_size()).filter(|s| s.x > 0 && s.y > 0);
    if let Some(size) = size.filter(|size| images.get(&page.image).is_some_and(|image| image.size() != *size)) {
        if let Some(mut image) = images.get_mut(&page.image) {
            image.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
        }
        if let Some(mut display) = displays.get_mut(&page.display) {
            display.touch();
        }
    }
    let [eye, mut target] = page.course.view();
    if let Some(shake) = page.course.shake.as_mut().filter(|shake| shake.shaking()) {
        target += shake.offset(delta);
    }
    let Ok((_, mut transform, mut projection)) = cameras.get_mut(page.camera) else { return };
    *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    if let (Some(size), Projection::Perspective(lens)) = (size, &mut *projection) {
        lens.aspect_ratio = size.x as f32 / size.y as f32;
    }
    page.pulse.advance(delta, page.lights.g_rate);
    let mut constants = page.lights.constants(Some(&transform.to_matrix()), None, page.pulse.value(page.lights.g_swing)).on_a_clear_picture();
    constants.letters.z = -BRUSHED;
    // As the letters of the race's own pages (`metal_letters`): the metal
    // mirrors the track, turned with the race's camera, and stands in the
    // race's scene before its final merge, which gives it exposure, bloom and
    // colour balance. Without that pass it lies over the picture and takes
    // the balance here.
    let in_scene = overlay.is_some() && viewer.is_some_and(|viewer| viewer.2.is_some());
    if let Some(overlay) = &mut overlay {
        let picture = in_scene.then(|| page.image.clone());
        if overlay.page != picture {
            overlay.page = picture;
        }
    }
    if let Ok(mut node) = nodes.get_mut(page.node) {
        node.set_if_neq(if in_scene { Visibility::Hidden } else { Visibility::Inherited });
    }
    if let (Some(track), Some((_, view, _))) = (&track, viewer) {
        constants.letters.x = 1.;
        constants.turn = (view.rotation() * transform.rotation.inverse()).into();
        for (_, _, material) in &pieces {
            if materials.get(&material.0).is_some_and(|m| m.reflection != track.0)
                && let Some(mut material) = materials.get_mut(&material.0)
            {
                material.reflection = track.0.clone();
            }
        }
    }
    if let Some((balance, tint)) = viewer.and_then(|viewer| viewer.2).filter(|_| !in_scene).map(|grade| grade.overlay_balance()) {
        constants.grade = balance.extend(crate::metal_letters::EXPOSURE);
        constants.grade_tint = tint.extend(0.);
    }
    for (piece, mut transform, material) in &mut pieces {
        transform.set_if_neq(Transform::from_matrix(page.course.rig.worlds[piece.joint]));
        let values = page.course.rig.paint(&piece.paint, piece.joint);
        if materials.get(&material.0).is_some_and(|m| m.values != values || m.constants != constants)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            (material.values, material.constants) = (values, constants);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::career::rules::Entrant;

    fn content(n: i32, time: bool) -> Content {
        let who = |driver| if driver == 0 { Entrant::Player } else if driver == 5 { Entrant::TeamMate } else { Entrant::Ai { driver, team: driver } };
        let drawn = vec![(0..n).map(|d| 60. + f64::from(d)).collect(); n.ilog2() as usize];
        let tree = Knockout::new((0..n).map(who).collect(), time, drawn).unwrap();
        Content { tree, drivers: (0..n).map(|d| (format!("Driver {d}"), format!("Team {d}"))).collect() }
    }

    #[test]
    fn a_result_reads_as_in_the_original() {
        let labels = Labels(None);
        assert_eq!(result(&labels, true, Some(153.534)), "02:33.53");
        assert_eq!(result(&labels, true, None), "net_lobby_status_dnf");
        assert_eq!((titles(3).len(), titles(4).len(), titles(3)[1]), (3, 4, "comp_tree_semifinal_title"));
        assert_eq!((place("1_0"), place("set_cam")), (Some((1, 0)), None));
    }

    /// The bars that lie face down: `anim_helper` turns them.
    fn down(course: &Course) -> usize {
        let up = |i: usize| course.rig.worlds[i].transform_vector3(Vec3::Y).normalize();
        let turned = |&&bar: &&usize| {
            let helper = |&i: &usize| course.rig.joints[i].owner == bar && plain(&course.rig.joints[i]) == "anim_helper";
            up(course.all().find(helper).expect("a bar without its helper")).dot(up(bar)) < 0.9
        };
        course.bars.values().filter(turned).count()
    }

    /// Both trees after a win and after a defeat, from the opening to
    /// Continue: every bar has its node, the camera stands before the match
    /// in question, and what is face down turns over.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_page_plays_from_the_opening_to_continue() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&root);
        for (n, won) in [(8, true), (8, false), (16, true), (16, false)] {
            let mut content = content(n, n == 8);
            assert!(prepare(&root, &labels, &content).unwrap().is_none());
            content.tree.finish_round(won, [Some(61.), None]);
            let Prepared { mut course, art, images, fov, .. } = prepare(&root, &labels, &content).unwrap().unwrap();
            let named = |name: &str| art.pieces.iter().filter(|p| plain(&course.rig.joints[p.joint]) == name).count();
            let shown = page::bars(&content.tree);
            let over = shown.iter().filter(|bar| bar.result.is_some()).count();
            assert_eq!([named("header"), named("teamname"), named("points"), named("arrow")], [shown.len(), shown.len(), over, over / 2]);
            assert_eq!((1..=4).filter(|t| named(&format!("title0{t}")) == 1).count(), content.tree.length());
            let still_hidden = course.tour.hidden().map(|round| course.round(round, None).len()).sum::<usize>();
            assert_eq!((down(&course), still_hidden == 0), (still_hidden, won));
            let missing: Vec<_> = art.materials.values().filter_map(|m| m.texture("TDiffuseMap")).filter(|name| !images.contains_key(*name)).collect();
            let (mut heard, mut views, mut time) = (Vec::new(), vec![course.view()], 0.);
            println!("{n} won={won} pieces={} fov={:.1} opening {:?} missing {missing:?}", art.pieces.len(), fov.to_degrees(), views[0]);
            while !course.tour.ready() && time < 30. {
                time += 1. / 60.;
                course.step(1. / 60., &mut heard);
                assert!(course.rig.worlds.iter().all(Mat4::is_finite));
            }
            (0..60).for_each(|_| course.step(1. / 60., &mut heard));
            views.push(course.view());
            println!("ready after {time:.2}, camera {:?}, {} sounds", views[1], heard.len());
            assert!(!heard.is_empty() && views[0][0].distance(views[1][0]) > 1.);
            // At the end no bar lies face down.
            assert_eq!(down(&course), 0);
        }
    }
}
