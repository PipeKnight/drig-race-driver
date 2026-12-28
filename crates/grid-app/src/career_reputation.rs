//! The reputation page of the career's loading screen (`screen/race_licence`
//! of the front end's own package, docs/FRONT_END_FLOW.md "The reputation
//! page"): the points an event brought run from the big number into the
//! region's bar and the total, slower and slower towards a licence, whose
//! bar then bursts. The course is the original's `ScreenReputationReward`
//! (0x537740) [D]; the numbers are `grid_tools::career::reputation`.
use std::{collections::HashMap, ops::Range, path::Path};

use bevy::prelude::*;
use grid_formats::{game_fs, osd, pssg};
use grid_tools::career::Region;
use grid_tools::career::reputation::{BURST_SPEED, Count, Gain, INITIAL_PAUSE, Licence, has_licences};

use crate::{
    fe_graft::{self, Art, Fill, Fonts, Joint, Library, Loaded, Paint, Rig},
    fe_world::{WorldAssets, WorldCamera},
    fe3d,
    garage_world::{Shake, vibrations},
    hud_sound::{HudSink, Message},
    loading_screen::{BoardTiming, Progress, ProgressUpdate},
    osd_scene,
    pause_menu::Labels,
};

const NODE: &str = "screen/race_licence=race_licence";
const PICTURES: [&str; 2] = ["frontend/b_garage.pssg", "frontend/b_persistent.pssg"];
/// `l_zone_rewards` of flow.xml: the rewards after the statistics [D].
const ZONE: &str = "zone_03";
/// See `career_podium`.
const LAYER: f32 = 1000.;
/// The bars, in the order of their nodes `region_0` to `region_2` [D 0x53E1B0].
const BARS: [Region; 3] = [Region::UnitedStates, Region::Europe, Region::Japan];
/// The glyphs a bar's body is made of.
const BODIES: [&str; 4] = ["rl_region_top", "rl_region_center", "rl_global_top", "rl_global_center"];
/// `N_digit_lines`: the lines from the orb to the bar grow.
const LINES: f32 = 0.6;
/// `explode_timer`.
const EXPLODE: f32 = 0.66;
/// `empty_anim_uber_fast`: the orb once the player did not wait.
const HURRY: f32 = 0.2;
/// The frame at which the orb is empty.
const ORB_EMPTY: f32 = 10. / 3.;
/// The frames of a bar's tremble: at the limit, and where it starts (`min`
/// and `max` of the event `jitter`) [D].
const TREMBLE: [f32; 2] = [20. / 3., 10. / 3.];
/// `slow_mo_sfx_start_time` and `new_licence_whoosh_time` (states.bin) [D].
const BURST_SAMPLES: [(f32, &str); 2] = [(0.2, "postrace_slowmo_bullet"), (0.25, "postrace_sponsor_offer_whoosh")];
/// How long the camera takes from the standings to the page [V: between the
/// first two pictures of the recording, half a second apart].
const GLIDE: f32 = 0.5;
const TICKS: &str = "postrace_rep_ticker_ticks";
const SLOW_TICKS: &str = "postrace_slowmo_tick";
const FINISH: &str = "postrace_rep_ticker_finish";

/// The words the front end uses for a region: in its events, the lines from
/// the orb, the orb's parts and the bars' logos.
struct Words {
    event: &'static str,
    line: char,
    orb: [&'static str; 2],
    logo: &'static str,
}

fn words(region: Region) -> Words {
    match region {
        Region::Europe => Words { event: "eur", line: 'a', orb: ["eur", "europe"], logo: "euro" },
        Region::UnitedStates => Words { event: "usa", line: 'e', orb: ["usa", "usa"], logo: "usa" },
        Region::Japan => Words { event: "jpn", line: 'j', orb: ["japan", "japan"], logo: "j_speed" },
        _ => Words { event: "itl", line: 'g', orb: ["global", "global"], logo: "global" },
    }
}

/// The text of a licence won (0x537740) [D].
fn licence_key(licence: Licence) -> &'static str {
    match (licence.rank, licence.region) {
        (1, Region::Europe) => "license_pro_europe",
        (1, Region::UnitedStates) => "license_pro_united_states",
        (1, _) => "license_pro_japan",
        (2, Region::Europe) => "license_expert_europe",
        (2, Region::UnitedStates) => "license_expert_united_states",
        (2, _) => "license_expert_japan",
        _ => "license_international",
    }
}

/// The digits the lines are made for.
fn digits(points: i64) -> usize {
    points.max(1).ilog10().clamp(2, 5) as usize + 1
}

/// A bar of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Bar {
    /// Its place in [`BARS`].
    Region(usize),
    Total,
}

/// The texts that change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Number {
    Points,
    Bar(Bar),
}

/// The bar the node `at` belongs to.
fn bar(joints: &[Joint], at: usize) -> Option<Bar> {
    let mut around = std::iter::successors(Some(at), |&i| (i > 0).then(|| joints[i].owner));
    around.find_map(|i| match joints[i].glyph.as_str() {
        "rl_region_box" => joints[i].name.strip_prefix("region_")?.parse().ok().map(Bar::Region),
        "rl_global_box" => Some(Bar::Total),
        _ => None,
    })
}

/// The bar that bursts for `licence`.
fn burst_bar(licence: Licence) -> Bar {
    match BARS.iter().position(|&r| r == licence.region) {
        Some(at) if licence.rank < 3 => Bar::Region(at),
        _ => Bar::Total,
    }
}

/// What the page says once.
struct Content {
    gain: Gain,
    /// The licence's name.
    licence: String,
}

impl Content {
    fn number(&self, number: Number, added: i64) -> String {
        match number {
            Number::Points => (self.gain.points - added).to_string(),
            Number::Bar(Bar::Total) => crate::drift_event::grouped(self.gain.total_before() + added),
            Number::Bar(Bar::Region(at)) => {
                let region = BARS[at];
                let added = if region == self.gain.region { added } else { 0 };
                crate::drift_event::grouped(self.gain.before[region as usize] + added)
            }
        }
    }

    /// The number the node `at` shows.
    fn counts(&self, joints: &[Joint], at: usize) -> Option<Number> {
        match (joints[joints[at].owner].glyph.as_str(), joints[at].name.as_str()) {
            ("rl_rep_points", "rep_points") => Some(Number::Points),
            ("rl_region_box_text" | "rl_global_box_text", "subheader") => bar(joints, at).map(Number::Bar),
            _ => None,
        }
    }

    /// What the node `at` shows; `None` for a part that is out of sight.
    fn fill(&self, joints: &[Joint], at: usize) -> Option<Fill> {
        if let Some(number) = self.counts(joints, at) {
            return Some(Fill::Text(self.number(number, 0)));
        }
        let (glyph, name) = (joints[joints[at].owner].glyph.as_str(), joints[at].name.as_str());
        let own = words(self.gain.region);
        let mesh = |shown: bool| shown.then_some(Fill::Mesh);
        match glyph {
            "race_licence" => (name == "new_licence" && self.gain.won.is_some()).then(|| Fill::Text(self.licence.clone())),
            "rl_rep_points" => mesh(name.starts_with(&format!("{}d{}_", digits(self.gain.points), own.line))),
            "rl_rep_icon" => mesh(own.orb.contains(&name.split('_').next()?)),
            "rl_region_pill_explosion" | "rl_pill_explosion_dust" | "rl_global_pill_explosion" => {
                mesh(self.gain.won.is_some_and(|l| Some(burst_bar(l)) == bar(joints, at)))
            }
            "licence_icons_race_licence" => {
                let region = match bar(joints, at)? {
                    Bar::Region(at) => BARS[at],
                    Bar::Total => Region::International,
                };
                Some(Fill::Picture(format!("licence_icons_race_licence_{}_ov", words(region).logo)))
            }
            _ => mesh(BODIES.iter().any(|g| glyph.starts_with(g))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// `initial_pause`.
    Pause,
    Lines,
    Count,
    /// The licence's bar bursts, since the page's second.
    Burst(f32),
    /// All points are counted.
    Counted,
    Leaving,
}

/// The page under way, without what it draws.
struct Course {
    rig: Rig,
    content: Content,
    count: Count,
    stage: Stage,
    /// The page's own clock, slowed with it, and the player's since the burst.
    since: f32,
    burst: f32,
    /// The orb's emptying: its share when the player hurried it.
    hurried: Option<(f32, f32)>,
    points: usize,
    icon: usize,
    bars: Vec<(Bar, usize)>,
    explosion: Vec<usize>,
    eye: usize,
    target: usize,
    fov: f32,
    vibrations: HashMap<String, crate::garage_world::Vibration>,
    shake: Option<Shake>,
}

impl Course {
    fn all(&self) -> Range<usize> {
        0..self.rig.joints.len()
    }

    /// Whether Select does nothing now: only while a licence is counted.
    fn blocked(&self) -> bool {
        match self.stage {
            Stage::Counted | Stage::Leaving => false,
            Stage::Count => self.content.gain.won.is_some(),
            _ => true,
        }
    }

    fn speed(&self) -> f32 {
        if matches!(self.stage, Stage::Burst(_)) { BURST_SPEED } else { self.count.speed() }
    }

    fn sample(name: &str) -> Message {
        Message::Sample(name.to_owned())
    }

    /// Runs the page on by `delta` seconds of the player's time.
    fn step(&mut self, delta: f32, select: bool, leaving: bool, sounds: &mut Vec<Message>) {
        self.rig.now += delta * self.speed();
        if leaving && self.stage != Stage::Leaving {
            self.stage = Stage::Leaving;
            self.rig.send(0, "exit");
            self.rig.send(self.points, "fade_out");
        }
        let gain = self.content.gain.clone();
        match self.stage {
            Stage::Pause if self.rig.now >= INITIAL_PAUSE => {
                let all = if has_licences(gain.region) { "" } else { "_itl" };
                self.rig.send(self.points, &format!("{}_digit_lines{all}", digits(gain.points)));
                (self.stage, self.since) = (Stage::Lines, self.rig.now);
            }
            Stage::Lines if self.rig.now - self.since >= LINES => {
                (self.stage, self.since) = (Stage::Count, self.rig.now);
                sounds.push(Self::sample(TICKS));
            }
            Stage::Count => self.run(delta, select, sounds),
            Stage::Burst(began) => {
                let before = self.burst;
                self.burst += delta;
                sounds.extend(BURST_SAMPLES.iter().filter(|(at, _)| before < *at && *at <= self.burst).map(|(_, name)| Self::sample(name)));
                if self.rig.now - began >= EXPLODE {
                    self.count.resume();
                    self.stage = Stage::Count;
                    sounds.push(Self::sample(TICKS));
                }
            }
            _ => {}
        }
        self.orb(delta);
        self.rig.play(self.all());
        for (_, cue) in std::mem::take(&mut self.rig.cues) {
            match cue.name.as_str() {
                "sfx" => sounds.extend(cue.attribute("sample").map(Self::sample)),
                "camera_shake" => self.shake(cue.attribute("style").unwrap_or_default()),
                _ => {}
            }
        }
        self.rig.pose(self.all());
    }

    fn shake(&mut self, style: &str) {
        if let Some(&vibration) = self.vibrations.get(style) {
            self.shake = Some(Shake::new(vibration));
        }
    }

    fn run(&mut self, delta: f32, select: bool, sounds: &mut Vec<Message>) {
        let slow = self.count.slow();
        if select && self.content.gain.won.is_none() {
            self.hurried = Some((self.count.share(), 0.));
            self.count.skip();
        }
        self.count.step(delta);
        let ticks = if slow { SLOW_TICKS } else { TICKS };
        let stop = || Message::StopSample(ticks.to_owned());
        let gain = &self.content.gain;
        // The bar in question trembles until it is full.
        if let Some(licence) = gain.next {
            let (own, tremble) = (burst_bar(licence), gain.tremble(self.count.added()));
            if let Some(&(_, at)) = self.bars.iter().find(|(bar, _)| *bar == own) {
                self.rig.put(at, "jitter", tremble.map_or(0., |left| TREMBLE[0] + (TREMBLE[1] - TREMBLE[0]) * left));
            }
        }
        if self.count.at_licence() {
            sounds.push(stop());
            let licence = gain.won.expect("a licence to burst for");
            let event = format!("explode_{}", words(if licence.rank < 3 { licence.region } else { Region::International }).event);
            for at in self.explosion.clone() {
                self.rig.send(at, &event);
                // The total's fragments have one event.
                self.rig.send(at, "explode");
            }
            self.rig.send(0, "new_licence_text_on");
            self.shake("licence_box_explode");
            (self.stage, self.burst) = (Stage::Burst(self.rig.now), 0.);
        } else if self.count.done() {
            sounds.extend([stop(), Self::sample(FINISH)]);
            self.rig.send(self.points, &format!("{}_digit_lines_off", digits(gain.points)));
            self.stage = Stage::Counted;
        } else if self.count.slow() && !slow {
            sounds.extend([stop(), Self::sample(SLOW_TICKS)]);
        }
    }

    /// The orb empties with the count, in the curve of `empty_anim_*`.
    fn orb(&mut self, delta: f32) {
        if matches!(self.stage, Stage::Pause | Stage::Lines) {
            return;
        }
        let share = match &mut self.hurried {
            Some((from, time)) => {
                *time = (*time + delta / HURRY).min(1.);
                *from + (1. - *from) * *time
            }
            None => self.count.share(),
        };
        self.rig.put(self.icon, "empty_anim_slow", ORB_EMPTY * share * share * (3. - 2. * share));
    }

    /// Whether a piece of an explosion is in sight.
    fn bursts(&self) -> bool {
        self.content.gain.won.is_some() && matches!(self.stage, Stage::Burst(_))
    }

    /// The camera's place, and what it looks at.
    fn view(&mut self, delta: f32) -> [Vec3; 2] {
        let speed = self.speed();
        let place = |i: usize| self.rig.worlds[i].w_axis.truncate();
        let [eye, mut target] = [self.eye, self.target].map(place);
        if let Some(shake) = self.shake.as_mut().filter(|shake| shake.shaking()) {
            target += shake.offset(delta * speed);
        }
        [eye, target]
    }
}

/// The changing texts by their node: the number, box and material family.
type Numbers = HashMap<usize, (Number, osd::TextLayout, [f32; 6], u32)>;

struct Prepared {
    course: Course,
    art: Art,
    images: HashMap<String, Image>,
    fonts: Fonts,
    numbers: Numbers,
}

fn prepare(root: &Path, assets: &WorldAssets<'_>, database: &pssg::Tree<'_>, labels: &Labels, gain: Gain) -> Loaded<Prepared> {
    let scene = &assets.scene;
    let mut library = Library { scenes: [scene, scene], trees: [database, database], clips: Vec::new(), of: HashMap::new() };
    let world = scene.node(crate::fe_world::LOADING.root).ok_or("no loading world")?;
    let node = scene.node_in(world, NODE).ok_or("no reputation page")?;
    let fe_graft::Grafts { joints, tracks, nodes, base } = fe_graft::build(&mut library, node)?;
    library.link()?;
    let render = game_fs::read_to_string(root.join("frontend/persistentdatarender.xml"))?;
    let licence = gain.won.map_or_else(String::new, |l| labels.get(licence_key(l)).to_owned());
    let content = Content { gain, licence };
    let mut rig = Rig::new(library, joints, tracks, base, &render);
    let all = 0..rig.joints.len();
    // Every part of a bar in its colour (0x53E1B0, 0x4E3FE0) [D].
    for i in all.clone().skip(1) {
        let Some(bar) = bar(&rig.joints, i) else { continue };
        let region = match bar {
            Bar::Region(at) => BARS[at],
            Bar::Total => Region::International,
        };
        let event = words(region).event;
        // The body of a bar has no such event of its own. The part around it
        // has, with other frames than `region_*` of the body's glyph [D: the
        // event data of `rl_region_center_section` and `rl_region_top_section`].
        if BODIES.contains(&rig.joints[i].glyph.as_str()) {
            let frame = match region {
                Region::Europe => 0.,
                Region::UnitedStates => 1. / 3.,
                Region::Japan => 2. / 3.,
                _ => 1.,
            };
            rig.put(i, &format!("region_{event}"), frame);
            continue;
        }
        rig.set(i, &format!("region_{event}"), 1.);
        rig.set(i, event, 1.);
    }
    let find = |path: &str| rig.find(all.clone(), 0, path).ok_or_else(|| format!("no {path} on the reputation page"));
    let (points, icon) = (find("rep_points")?, find("rep_points.rep_icon")?);
    let mut bars = vec![(Bar::Total, find("global")?)];
    for at in 0..BARS.len() {
        bars.push((Bar::Region(at), find(&format!("region_{at}"))?));
    }
    let own = |i: usize| content.gain.won.is_some_and(|l| Some(burst_bar(l)) == bar(&rig.joints, i));
    let explosion = all.clone().filter(|&i| rig.joints[i].glyph.contains("pill_explosion") && own(i)).collect();
    let named = |kind: &str| {
        let id = format!("{kind}=race_licence");
        all.clone().find(|&i| rig.joints[i].owner == 0 && scene.nodes[nodes[i].1].name() == id).ok_or_else(|| format!("no {id}"))
    };
    let (eye, target) = (named("camera")?, named("target")?);
    let lens = scene.cameras.iter().find(|c| c.node == nodes[eye].1).ok_or("no lens on the reputation page")?;
    let fov = lens.fov_degrees.to_radians();
    rig.set(points, &format!("{}_digits", digits(content.gain.points)), 1.);
    rig.send(points, "fade_in");
    rig.send(0, "enter");
    rig.set(0, "initial_cam_position", 1.);
    rig.send(0, "initial_cam_pan");

    let mut fonts = Fonts::new(root);
    // Both halves of the library are this one package.
    let nodes: Vec<_> = nodes.into_iter().map(|(_, n)| (0, n)).collect();
    let art = fe_graft::art(std::slice::from_ref(scene), &nodes, &rig, &mut fonts, |i| content.fill(&rig.joints, i))?;
    let mut wanted = fe_graft::textures(art.materials.values());
    wanted.extend(art.pieces.iter().filter_map(|p| p.picture.clone()));
    let images = fe_graft::images(root, &PICTURES, &wanted)?;
    let numbers = art
        .pieces
        .iter()
        .filter_map(|p| {
            let node = &scene.nodes[p.mesh.1];
            let family = fe3d::podium_family(&art.materials[&p.material].effect)?;
            Some((p.joint, (content.counts(&rig.joints, p.joint)?, node.text.clone()?, node.bounds, family)))
        })
        .collect();
    let mut course = Course {
        count: Count::new(content.gain.clone()),
        content,
        stage: Stage::Pause,
        since: 0.,
        burst: 0.,
        hurried: None,
        points,
        icon,
        bars,
        explosion,
        eye,
        target,
        fov,
        vibrations: vibrations(&render),
        shake: None,
        rig,
    };
    course.rig.pose(all);
    Ok(Prepared { course, art, images, fonts, numbers })
}

/// A drawn piece of the page.
#[derive(Component)]
struct Drawn {
    joint: usize,
    paint: Paint,
    /// A fragment or the dust of the burst.
    burst: bool,
    number: Option<Number>,
}

#[derive(Resource)]
struct ReputationPage {
    course: Course,
    /// Its place among the loading screen's pages.
    board: usize,
    camera: Entity,
    lights: fe3d::Lights,
    pulse: fe3d::Pulse,
    fonts: Fonts,
    numbers: Numbers,
    /// The words on show.
    shown: HashMap<usize, String>,
    /// Where the camera came from: its place, target and lens.
    from: Option<([Vec3; 2], f32)>,
    glide: f32,
}

/// Puts the page into the loading screen as its page number `board`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    camera: Entity,
    assets: &WorldAssets<'_>,
    database: &pssg::Tree<'_>,
    labels: &Labels,
    gain: Gain,
    board: usize,
) -> Loaded<BoardTiming> {
    let Prepared { course, art, images, fonts, numbers } = prepare(root, assets, database, labels, gain)?;
    let spec = &crate::fe_world::LOADING;
    let cubes = osd::read_cubemaps(&assets.bundle)?;
    let mut cube = osd_scene::cube(cubes.iter().find(|c| c.id == spec.reflection).ok_or("loading reflection missing")?);
    cube.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
    let lights = fe3d::Lights::read(assets.params, spec.lights, Some(ZONE)).ok_or("no lights for the rewards")?;
    let constants = lights.constants(None, None, 0.);
    fe3d::plugin(app);
    let world = app.world_mut();
    let Art { pieces, meshes, materials } = art;
    let meshes: HashMap<_, _> = meshes.into_iter().map(|(id, mesh)| (id, world.resource_mut::<Assets<Mesh>>().add(mesh))).collect();
    let images: HashMap<_, _> = images.into_iter().map(|(id, image)| (id, world.resource_mut::<Assets<Image>>().add(image))).collect();
    let reflection = world.resource_mut::<Assets<Image>>().add(cube);
    let count = pieces.len();
    for piece in pieces {
        let joint = &course.rig.joints[piece.joint];
        let material = &materials[&piece.material];
        let slot = |param: &str| material.texture(param).and_then(|name| images.get(name)).cloned().unwrap_or_default();
        let diffuse = match &piece.picture {
            Some(name) => match images.get(name) {
                Some(image) => image.clone(),
                None => {
                    warn!("reputation page: no picture {name}");
                    continue;
                }
            },
            None => slot("TDiffuseMap"),
        };
        let handle = world.resource_mut::<Assets<fe3d::Fe3dMaterial>>().add(fe3d::Fe3dMaterial {
            cull_back_faces: false,
            solid: true,
            two_sided: !fe3d::one_sided(material),
            sort_bias: joint.layer as f32 * LAYER,
            reflection: reflection.clone(),
            dirt: slot("TDirt1"),
            pattern: slot("TPattern"),
            diffuse,
            values: course.rig.paint(&piece.paint, piece.joint),
            constants,
        });
        let glyph = &course.rig.joints[joint.owner].glyph;
        let mesh = match piece.text {
            Some(text) => world.resource_mut::<Assets<Mesh>>().add(text),
            None => meshes[&piece.mesh].clone(),
        };
        world.spawn((
            Drawn {
                joint: piece.joint,
                burst: glyph.contains("pill_explosion"),
                number: numbers.get(&piece.joint).map(|n| n.0),
                paint: piece.paint,
            },
            Mesh3d(mesh),
            MeshMaterial3d(handle),
            Transform::from_matrix(course.rig.worlds[piece.joint]),
            Visibility::Hidden,
        ));
    }
    let gain = &course.content.gain;
    log_line!("career_reputation version=1 event=ready pieces={count} points={} region={:?} licence={:?}", gain.points, gain.region, gain.won.map(|l| l.rank));
    let exit = event_seconds(&course.rig, "exit").ok_or("no exit on the reputation page")?;
    app.insert_resource(ReputationPage {
        course,
        board,
        camera,
        lights,
        pulse: fe3d::Pulse::default(),
        fonts,
        numbers,
        shown: HashMap::new(),
        from: None,
        glide: 0.,
    })
    .add_systems(Update, draw.after(ProgressUpdate).before(crate::fe_world::follow));
    Ok(BoardTiming { enter: INITIAL_PAUSE + LINES, exit, blocked: true, ..default() })
}

fn event_seconds(rig: &Rig, name: &str) -> Option<f32> {
    rig.joints[0].tracks.clone().find_map(|t| rig.clips[rig.tracks[t].clip].event(name).map(|e| e.seconds(0.)))
}

#[allow(clippy::too_many_arguments)]
fn draw(
    time: Res<Time<Real>>,
    clock: Res<Time>,
    mut progress: ResMut<Progress>,
    mut page: ResMut<ReputationPage>,
    sink: Option<Res<HudSink>>,
    mut cameras: Query<(&mut WorldCamera, &Transform, &mut Projection), Without<Drawn>>,
    mut pieces: Query<(&Drawn, &mut Transform, &mut Visibility, &mut Mesh3d, &MeshMaterial3d<fe3d::Fe3dMaterial>)>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let page = &mut *page;
    if progress.board() != Some(page.board) {
        // The page before the first and after the last one are not its own.
        if progress.passed(page.board) {
            for (_, _, mut visibility, ..) in &mut pieces {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
        return;
    }
    let delta = time.delta_secs();
    let mut sounds = Vec::new();
    page.course.step(delta, progress.selected(), progress.leaving(), &mut sounds);
    progress.block(page.course.blocked(), page.course.stage != Stage::Counted);
    if let Some(sink) = &sink {
        for sound in sounds {
            sink.send(sound);
        }
    }
    let [mut eye, mut target] = page.course.view(delta);
    let mut seen_from = None;
    if let Ok((mut camera, transform, mut projection)) = cameras.get_mut(page.camera) {
        if let Projection::Perspective(lens) = &mut *projection {
            let ([from_eye, from_target], from_fov) = *page.from.get_or_insert_with(|| (camera.looks(clock.elapsed_secs()), lens.fov));
            page.glide = (page.glide + delta / GLIDE).min(1.);
            let share = page.glide * page.glide * (3. - 2. * page.glide);
            (eye, target) = (from_eye.lerp(eye, share), from_target.lerp(target, share));
            let fov = from_fov + (page.course.fov - from_fov) * share;
            if lens.fov != fov {
                lens.fov = fov;
            }
        }
        camera.aim = Some([eye, target]);
        seen_from = Some(transform.to_matrix());
    }
    page.pulse.advance(delta, page.lights.g_rate);
    let constants = page.lights.constants(seen_from.as_ref(), None, page.pulse.value(page.lights.g_swing));
    let (added, bursts) = (page.course.count.added(), page.course.bursts());
    for (piece, mut transform, mut visibility, mut mesh, material) in &mut pieces {
        let sight = if !piece.burst || bursts { Visibility::Inherited } else { Visibility::Hidden };
        visibility.set_if_neq(sight);
        transform.set_if_neq(Transform::from_matrix(page.course.rig.worlds[piece.joint]));
        let values = page.course.rig.paint(&piece.paint, piece.joint);
        if materials.get(&material.0).is_some_and(|m| m.values != values || m.constants != constants)
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            (material.values, material.constants) = (values, constants);
        }
        let Some(number) = piece.number else { continue };
        let words = page.course.content.number(number, added);
        if page.shown.get(&piece.joint) == Some(&words) {
            continue;
        }
        let (_, layout, bounds, family) = &page.numbers[&piece.joint];
        match page.fonts.mesh(&words, layout, bounds, *family) {
            Ok(text) => mesh.0 = meshes.add(text),
            Err(error) => warn!("reputation page: {error}"),
        }
        page.shown.insert(piece.joint, words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(points: i64, europe: i64, won: bool) -> Gain {
        let mut before = [0; 5];
        before[Region::Europe as usize] = europe;
        let pro = Licence { region: Region::Europe, rank: 1, limit: 80_000 };
        Gain { points, region: Region::Europe, before, won: won.then_some(pro), next: Some(pro) }
    }

    fn page(gain: Gain) -> Prepared {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let spec = &crate::fe_world::LOADING;
        let read = |file: &str| game_fs::read(root.join(file)).unwrap();
        let (database, bundle) = (read(spec.package), read(spec.bundle));
        let (tree, bundle) = (pssg::read_tree(&database).unwrap(), pssg::read_tree(&bundle).unwrap());
        let assets = WorldAssets { scene: osd::read_scene(&tree).unwrap(), bundle, params: "" };
        prepare(&root, &assets, &tree, &Labels::load(&root), gain).unwrap()
    }

    #[test]
    fn the_lines_fit_the_number() {
        assert_eq!([225, 999, 1_000, 18_000, 99_999, 120_000, 2_000_000].map(digits), [3, 3, 4, 5, 5, 6, 6]);
    }

    /// The whole page of a Pro licence: the pause, the lines, the slow count,
    /// the burst with its sounds, the rest, and only then Select.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_licence_bursts_its_bar_and_the_rest_counts_on() {
        let Prepared { mut course, art, images, numbers, .. } = page(gain(18_000, 79_500, true));
        println!("licence text {:?}", course.content.licence);
        assert!(!course.content.licence.is_empty() && course.content.licence != "license_pro_europe");
        assert_eq!(numbers.len(), 5);
        let fragments = art.pieces.iter().filter(|p| course.explosion.contains(&course.rig.joints[p.joint].owner)).count();
        assert_eq!(fragments, 56 + 12);
        for piece in &art.pieces {
            assert!(piece.picture.as_ref().is_none_or(|name| images.contains_key(name)), "{:?}", piece.picture);
        }
        let mut heard = Vec::new();
        let (mut t, mut stages) = (0f32, vec![(0., Stage::Pause)]);
        let bar = course.bars[1 + BARS.iter().position(|&r| r == Region::Europe).unwrap()].1;
        let mut shifts = Vec::new();
        while course.stage != Stage::Counted && t < 60. {
            course.step(1. / 60., true, false, &mut heard);
            t += 1. / 60.;
            assert!(course.rig.worlds.iter().all(Mat4::is_finite));
            if stages.last().is_none_or(|s| std::mem::discriminant(&s.1) != std::mem::discriminant(&course.stage)) {
                stages.push((t, course.stage));
            }
            if course.stage == Stage::Count {
                let helper = course.all().find(|&i| course.rig.joints[i].owner == bar && course.rig.joints[i].name == "helper").unwrap();
                let turn = course.rig.worlds[bar].inverse() * course.rig.worlds[helper];
                let angle = turn.x_axis.y.atan2(turn.x_axis.x).to_degrees();
                shifts.push((course.count.added(), course.content.gain.tremble(course.count.added()), angle));
            }
            assert_eq!(course.blocked(), course.stage != Stage::Counted);
        }
        let times: Vec<_> = stages.iter().map(|s| (s.0 * 100.).round() / 100.).collect();
        println!("stages {times:?}");
        // The bar's number swings to both sides while it trembles, and rests
        // once the bar has burst: a little turned, at the curve's first key.
        let swing = |on: bool| {
            let angles = shifts.iter().filter(|s| s.1.is_some() == on).map(|s| s.2);
            angles.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), a| (low.min(a), high.max(a)))
        };
        println!("tremble {:?} rest {:?}", swing(true), swing(false));
        assert!(swing(true).0 < -0.1 && swing(true).1 > 0.1);
        assert!(swing(false).0 > -0.12 && swing(false).1 < 0. && swing(false).1 - swing(false).0 < 0.01);
        // Pause 0.5, lines 0.6, count to the limit, 6.6 s of burst, the rest.
        assert_eq!(stages.len(), 6, "{stages:?}");
        assert!((times[2] - 1.1).abs() < 0.06 && (times[4] - times[3] - 6.6).abs() < 0.1 && (times[5] - times[4] - 4.4).abs() < 0.1, "{times:?}");
        let name = |m: &Message| match m {
            Message::Sample(s) => s.clone(),
            Message::StopSample(s) => format!("-{s}"),
            _ => String::new(),
        };
        let heard: Vec<_> = heard.iter().map(name).collect();
        println!("{heard:?}");
        assert!(heard.contains(&"new_license_notification".into()) && heard.contains(&"postrace_bank_whooshes".into()));
        for (_, sample) in BURST_SAMPLES {
            assert_eq!(heard.iter().filter(|s| *s == sample).count(), 1);
        }
        assert_eq!(heard.last().map(String::as_str), Some(FINISH));
        assert_eq!(course.content.number(Number::Points, course.count.added()), "0");
        assert_eq!(course.content.number(Number::Bar(Bar::Region(1)), course.count.added()), "97,500");
        assert_eq!(course.content.number(Number::Bar(Bar::Region(0)), course.count.added()), "0");
        assert_eq!(course.content.number(Number::Bar(Bar::Total), course.count.added()), "97,500");
    }

    /// Without a licence Select ends the count at once, and leaves after it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn an_ordinary_count_can_be_hurried() {
        let Prepared { mut course, art, .. } = page(gain(5_000, 10_000, false));
        assert!(course.explosion.is_empty() && !art.pieces.iter().any(|p| course.rig.joints[course.rig.joints[p.joint].owner].glyph.contains("explosion")));
        let mut heard = Vec::new();
        for _ in 0..90 {
            course.step(1. / 60., false, false, &mut heard);
        }
        assert!(course.stage == Stage::Count && !course.blocked() && course.count.added() < 5_000);
        course.step(1. / 60., true, false, &mut heard);
        assert!(course.stage == Stage::Counted && course.count.added() == 5_000);
        let home = course.rig.worlds[course.points];
        for _ in 0..40 {
            course.step(1. / 60., false, true, &mut heard);
        }
        assert!(course.stage == Stage::Leaving && course.rig.worlds[course.points] != home);
    }
}
