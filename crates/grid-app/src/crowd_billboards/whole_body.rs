//! People whose definition says `renderInstancesAreLODs="0"`: every mesh of
//! the model is a part of one body (coat, head, glasses), not a detail level.
//! They are the mechanics, drivers and the secretary of the garages
//! (docs/GARAGE_WORLD.md "People"). Placement, walking paths, colours and the
//! clip selector are the crowd's own; the parts use the racing driver's
//! character material, as the original does (`character_instanced.cg`), and
//! are skinned on the GPU: a body has about 13 000 indices.
//!
//! Clips follow 0x76CB90: when one ends the selector draws the next, which
//! starts at once without a blend. The draw is a function of the clock, so a
//! capture repeats. `GRID_WHOLE_BODY_PEOPLE=0` leaves them out (comparisons).

use super::{
    AnyResult, CrowdClock, Walker, facing, people_cast, person_seed, population, source_colours,
    size, stance_scale_ranges,
};
use crate::{
    crowd_selected_clip::{BoundClip, ExplicitClipBinding, select_template},
    exterior_driver::body,
    track_surface::{SOURCE_BINORMAL, SOURCE_TANGENT},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    light::NotShadowCaster,
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use grid_formats::{
    anim_packet::{Key4, Kind},
    crowd_placements::{MovingActor, Standing},
    material, mesh, pssg, scene, texture,
};
use grid_tools::crowd_selection::Library;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// The bank's clips are declared for this performance; a selector without it
/// falls to its own default ("Normal Idle").
const PERFORMANCE: u32 = 2;
/// Draws tried to recover a selector's list of children, in file order.
const DRAWS: u32 = 128;
/// Keys are a thirtieth of a second apart; no clip is shorter.
const SHORTEST: f64 = 1. / 30.;
/// How far skin, clothes and helmets stand out from the joints, metres.
const FLESH: Vec3 = Vec3::splat(0.35);

pub(super) fn enabled() -> bool {
    crate::dev::var("GRID_WHOLE_BODY_PEOPLE").as_deref() != Ok("0")
}

struct Joint {
    name: String,
    parent: Option<usize>,
    rotation: Quat,
    translation: Vec3,
}

/// The meshes of one shader, merged.
struct Part {
    mesh: Mesh,
    /// Diffuse, normal, gloss and tint mask.
    maps: [String; 4],
    /// Glasses and visors carry no tint and are blended.
    glass: bool,
    /// The head program's edge colours and falloff map.
    head: Option<([Vec4; 2], Option<String>)>,
}

struct Model {
    joints: Vec<Joint>,
    skin: Vec<usize>,
    inverse_bind: Vec<Mat4>,
    parts: Vec<Part>,
    textures: BTreeMap<String, Vec<u8>>,
    /// Single-channel maps the texture reader does not know: size and texels.
    falloffs: BTreeMap<String, (u32, Vec<u8>)>,
}

struct Track {
    joint: usize,
    rotation: bool,
    keys: Vec<Key4>,
}

struct Clip {
    name: String,
    tracks: Vec<Track>,
    start: f32,
    seconds: f64,
    /// Where its joints reach in the body's frame; a clip may walk away and back.
    reach: (Vec3, Vec3),
}

#[derive(Clone)]
enum Place {
    Standing(Vec3, Quat),
    Walking(usize),
}

struct Person {
    model: usize,
    colours: [Vec4; 3],
    /// The selector's children in file order: a clip named twice is twice as likely.
    clips: Vec<usize>,
    place: Place,
    seed: u32,
    /// Width, height and width again, as the vertex program scales a body.
    size: Vec3,
}

/// What a group's template gives each of its people.
struct Body {
    model: usize,
    colours: [Vec4; 3],
    clips: Vec<usize>,
    /// `randomHeightScale` and `randomWidthScale` of its stance.
    spread: [f32; 2],
}

#[derive(Default, Resource)]
pub(super) struct Cast {
    models: Vec<Model>,
    clips: Vec<Clip>,
    walkers: Vec<Walker>,
    people: Vec<Person>,
    known_models: BTreeMap<String, usize>,
    known_clips: BTreeMap<(usize, String), usize>,
}

/// What [`Cast::add`] reads clips with.
pub(super) struct Source<'r, 'm, 'p, 'layout, 'd, 'def, 'lib, 'tree> {
    pub root: &'r Path,
    pub metadata: &'m population::Prepared<'p, 'layout, 'd, 'def>,
    pub library: Option<&'r Library<'lib>>,
    pub bank: Option<&'r pssg::Tree<'tree>>,
}

impl Cast {
    pub(super) fn is_empty(&self) -> bool {
        self.people.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.people.len()
    }

    /// The box the person is culled by, whatever clip plays.
    fn bounds(&self, person: &Person) -> (Vec3, Vec3) {
        let (low, high) = person.clips.iter().map(|&clip| self.clips[clip].reach)
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        (low - FLESH, high + FLESH)
    }

    pub(super) fn stand(
        &mut self,
        source: &Source<'_, '_, '_, '_, '_, '_, '_, '_>,
        templates: &[population::Template],
        points: &[Standing],
    ) -> AnyResult<()> {
        let bodies = self.bodies(source, templates)?;
        for (point, body) in points.iter().zip(bodies.iter().cycle()) {
            let place = Place::Standing(Vec3::from_array(point.position), facing(point.orientation_pair));
            self.push(body, place);
        }
        Ok(())
    }

    pub(super) fn walk(
        &mut self,
        source: &Source<'_, '_, '_, '_, '_, '_, '_, '_>,
        templates: &[population::Template],
        paths: Vec<MovingActor>,
    ) -> AnyResult<()> {
        let bodies = self.bodies(source, templates)?;
        // 0x759B10: a selector without a `timeScale` walks its path at 1.
        let rate = source.metadata.moving_time_scale(&templates[0]).unwrap_or(1.);
        for (path, body) in paths.into_iter().zip(bodies.iter().cycle()) {
            let place = Place::Walking(self.walkers.len());
            self.walkers.push(Walker::new(path, body.model, rate));
            self.push(body, place);
        }
        Ok(())
    }

    fn push(&mut self, body: &Body, place: Place) {
        let seed = person_seed(self.people.len());
        let Body { model, colours, ref clips, spread } = *body;
        self.people.push(Person { model, colours, clips: clips.clone(), place, seed, size: size(spread, seed) });
    }

    /// One body per template.
    fn bodies(
        &mut self,
        source: &Source<'_, '_, '_, '_, '_, '_, '_, '_>,
        templates: &[population::Template],
    ) -> AnyResult<Vec<Body>> {
        if templates.is_empty() {
            return Err("no person in the group".into());
        }
        templates.iter().map(|template| {
            let colours = source_colours(template.variants.first().ok_or("person without colours")?)?;
            let model = self.model(source.root, template)?;
            let spread = stance_scale_ranges(template)?;
            Ok(Body { model, colours, clips: self.selected(source, template, model)?, spread })
        }).collect()
    }

    fn model(&mut self, root: &Path, template: &population::Template) -> AnyResult<usize> {
        let path = &template.mesh.as_ref().ok_or("person without a model")?.relative_path;
        if let Some(&known) = self.known_models.get(path) {
            return Ok(known);
        }
        let bytes = grid_formats::game_fs::read(grid_tools::install::resolve_case(root, path))?;
        self.models.push(read_model(&pssg::read_tree(&bytes)?)?);
        self.known_models.insert(path.clone(), self.models.len() - 1);
        Ok(self.models.len() - 1)
    }

    /// The clips the template's selector can draw.
    fn selected(
        &mut self,
        source: &Source<'_, '_, '_, '_, '_, '_, '_, '_>,
        template: &population::Template,
        model: usize,
    ) -> AnyResult<Vec<usize>> {
        let (library, bank) = source.library.zip(source.bank).ok_or("missing animation library")?;
        let mut drawn = Vec::new();
        for draw in 0..DRAWS {
            let Some(selected) = select_template(source.metadata, template, library, Some(PERFORMANCE), &mut || draw)? else {
                return Err("selector draws no clip".into());
            };
            let name = selected.candidate.raw_name;
            let key = (model, name.to_owned());
            if let Some(&known) = self.known_clips.get(&key) {
                drawn.push(known);
                continue;
            }
            let binding = ExplicitClipBinding { raw_ordinal: selected.raw_ordinal, clip_id: name.as_bytes() };
            let bound = BoundClip::read_skeleton(&selected, binding, bank, true)?;
            let (start, end) = bound.key_range()?;
            let joints = &self.models[model].joints;
            let tracks: Vec<_> = (bound.into_tracks().into_iter())
                .filter_map(|(target, kind, keys)| {
                    let joint = joints.iter().position(|j| j.name == target)?;
                    Some(Track { joint, rotation: kind == Kind::S4, keys })
                })
                .collect();
            if tracks.is_empty() {
                return Err(format!("clip {name} moves no joint of the model").into());
            }
            drawn.push(self.clips.len());
            self.known_clips.insert(key, self.clips.len());
            let mut clip = Clip {
                name: name.to_owned(), tracks, start,
                seconds: f64::from(end - start).max(SHORTEST),
                reach: (Vec3::INFINITY, Vec3::NEG_INFINITY),
            };
            clip.reach = self.models[model].reach(&clip);
            self.clips.push(clip);
        }
        drawn.truncate(cycle_length(&drawn));
        Ok(drawn)
    }
}

/// The length of the list a sequence of consecutive draws goes round.
fn cycle_length(drawn: &[usize]) -> usize {
    (1..drawn.len())
        .find(|&n| drawn.iter().zip(&drawn[n..]).all(|(a, b)| a == b))
        .unwrap_or(drawn.len())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read_model(tree: &pssg::Tree<'_>) -> AnyResult<Model> {
    let mut joints: Vec<Joint> = Vec::new();
    let mut index = BTreeMap::new();
    for i in (0..tree.nodes.len()).filter(|&i| matches!(tree.name(i), b"ROOTNODE" | b"NODE" | b"JOINTNODE")) {
        let parent = tree.nodes[i].parent.and_then(|p| index.get(&p).copied());
        let (_, rotation, translation) = Mat4::from_cols_array(&scene::matrix(tree, i)?).to_scale_rotation_translation();
        index.insert(i, joints.len());
        joints.push(Joint { name: text(tree.string(i, b"id")?), parent, rotation, translation });
    }
    let nodes: Vec<_> = (0..tree.nodes.len()).filter(|&i| tree.name(i) == b"SKINNODE").collect();
    let &[skin] = nodes.as_slice() else {
        return Err("expected one skin in a person".into());
    };
    let meshes = mesh::read_object_meshes(tree)?;
    let skin = scene::read_skin(tree, &meshes, tree.string(skin, b"id")?)?;
    let constants = material::read_constants(tree)?;
    let bindings = material::read_texture_bindings(tree)?;
    let map = |shader: &[u8], sampler: &[u8]| {
        (bindings.iter()).find(|b| b.shader == shader && b.sampler == sampler && b.container.is_none()).map(|b| b.texture)
    };
    let mut by_shader: BTreeMap<&[u8], Vec<usize>> = BTreeMap::new();
    for &(_, shader, source) in &skin.instances {
        by_shader.entry(shader).or_default().push(source);
    }
    let mut parts = Vec::new();
    let mut needed = BTreeSet::new();
    let mut falloffs = BTreeMap::new();
    for (shader, sources) in by_shader {
        let constants = constants.iter().find(|c| c.shader == shader).ok_or("person's shader without constants")?;
        let (head, glass) = match constants.group {
            b"character_body_rd4.fx" => (None, false),
            b"character_head_rd4.fx" => {
                let falloff = map(shader, b"TSubSurfaceFallofMap");
                // An unbound map reads black: no scattering.
                let colour = |name: &[u8]| match (falloff, constants.values.get(name).map(Vec::as_slice)) {
                    (Some(_), Some(&[r, g, b, ..])) => Vec4::new(r, g, b, 0.),
                    _ => Vec4::ZERO,
                };
                if let Some(id) = falloff {
                    falloffs.insert(text(id), read_single_channel(tree, id)?);
                }
                (Some(([colour(b"EdgePaleColour"), colour(b"EdgeDarkColour")], falloff.map(text))), false)
            }
            // Drawn as a crowd, its group (`character_visor_rd4_instanced`)
            // takes the head's program, with neither tints nor scattering.
            b"character_visor_rd4.fx" => (Some(([Vec4::ZERO; 2], None)), true),
            other => return Err(format!("unknown person shader {}", text(other)).into()),
        };
        let diffuse = map(shader, b"TDiffuseAlphaMap").ok_or("person without a diffuse map")?;
        let maps = [
            diffuse,
            map(shader, b"TNormalMap").ok_or("person without a normal map")?,
            map(shader, b"TSpecularMap").ok_or("person without a gloss map")?,
            map(shader, b"TTintColourMask").unwrap_or(diffuse),
        ];
        needed.extend(maps);
        let sources: Vec<_> = sources.into_iter().map(|i| &meshes[i]).collect();
        parts.push(Part { mesh: merged(&sources)?, maps: maps.map(text), glass, head });
    }
    let needed: Vec<_> = needed.into_iter().collect();
    let textures = (texture::read_named(tree, &needed)?.into_iter())
        .map(|t| (text(t.id), t.validated_dds().0))
        .collect();
    Ok(Model {
        skin: skin.joints.iter().map(|j| index.get(j).copied().ok_or("skin joint outside the skeleton")).collect::<Result<_, _>>()?,
        inverse_bind: skin.inverse_bind.iter().map(Mat4::from_cols_array).collect(),
        joints,
        parts,
        textures,
        falloffs,
    })
}

/// The first level of an uncompressed one-byte texture (`u8`).
fn read_single_channel(tree: &pssg::Tree<'_>, id: &[u8]) -> AnyResult<(u32, Vec<u8>)> {
    let node = (0..tree.nodes.len())
        .find(|&i| tree.name(i) == b"TEXTURE" && tree.string(i, b"id").ok() == Some(id))
        .ok_or("falloff map absent")?;
    if tree.string(node, b"texelFormat")? != b"u8" {
        return Err("falloff map is not one byte a texel".into());
    }
    let (width, height) = (tree.integer(node, b"width")?, tree.integer(node, b"height")?);
    if width != height || !(1..=1024).contains(&width) {
        return Err("falloff map size".into());
    }
    let mut stack = tree.nodes[node].children.clone();
    while let Some(i) = stack.pop() {
        if tree.name(i) == b"TEXTUREIMAGEBLOCKDATA" {
            let texels = tree.nodes[i].data.and_then(|d| d.get(..(width * height) as usize)).ok_or("falloff map is short")?;
            return Ok((width, texels.to_vec()));
        }
        stack.extend(&tree.nodes[i].children);
    }
    Err("falloff map without texels".into())
}

fn merged(sources: &[&mesh::Mesh<'_>]) -> AnyResult<Mesh> {
    let finite = |v: &[f32; 3]| if v.iter().all(|x| x.is_finite()) { *v } else { [0.; 3] };
    let (mut p, mut n, mut t, mut b, mut uv) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut joints, mut weights, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for source in sources {
        let count = source.positions.len();
        let (bound, weight) = source.skin_weights.as_ref().ok_or("person's mesh without joints")?;
        if [source.normals.len(), source.tangents.len(), source.binormals.len(), source.texcoords.len(), bound.len(), weight.len()]
            .iter().any(|&len| len != count)
        {
            return Err("person's mesh streams differ in length".into());
        }
        let first = p.len() as u32;
        p.extend_from_slice(&source.positions);
        n.extend(source.normals.iter().map(finite));
        t.extend(source.tangents.iter().map(finite));
        b.extend(source.binormals.iter().map(finite));
        uv.extend_from_slice(&source.texcoords);
        joints.extend(bound.iter().map(|j| j.map(u16::from)));
        weights.extend_from_slice(weight);
        indices.extend(source.indices.iter().map(|&i| first + u32::from(i)));
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(joints));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    mesh.insert_attribute(SOURCE_TANGENT, t);
    mesh.insert_attribute(SOURCE_BINORMAL, b);
    mesh.insert_indices(Indices::U32(indices));
    Ok(mesh)
}

impl Track {
    fn sample(&self, at: f32) -> Vec4 {
        let after = self.keys.partition_point(|key| key.time <= at);
        let value = |i: usize| Vec4::from_array(self.keys[i].value);
        if after == 0 {
            return value(0);
        }
        if after == self.keys.len() {
            return value(after - 1);
        }
        let (a, b) = (self.keys[after - 1], self.keys[after]);
        let step = (at - a.time) / (b.time - a.time);
        // Keys are a thirtieth apart: a straight line stands for the arc.
        let to = if self.rotation && value(after - 1).dot(value(after)) < 0. { -value(after) } else { value(after) };
        value(after - 1).lerp(to, step)
    }
}

impl Model {
    /// The box round the skin's joints over the whole clip, ten poses a second.
    fn reach(&self, clip: &Clip) -> (Vec3, Vec3) {
        let steps = (clip.seconds * 10.).ceil().max(1.) as u32;
        (0..=steps).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |bounds, step| {
            let pose = self.pose(clip, clip.seconds * f64::from(step) / f64::from(steps));
            self.skin.iter().fold(bounds, |(low, high), &joint| {
                let at = pose[joint].w_axis.truncate();
                (low.min(at), high.max(at))
            })
        })
    }

    /// Each skeleton node in the body's frame, `seconds` into the clip.
    fn pose(&self, clip: &Clip, seconds: f64) -> Vec<Mat4> {
        self.placed(self.local(clip, seconds))
    }

    /// `pose` just after a seam: the last pose of the clip before turns into
    /// this one's movement within `BLEND`, slowly at both ends.
    fn pose_after(&self, before: &Clip, clip: &Clip, seconds: f64) -> Vec<Mat4> {
        let part = (seconds / BLEND).clamp(0., 1.) as f32;
        let part = part * part * (3. - 2. * part);
        let mut local = self.local(before, before.seconds);
        for (from, to) in local.iter_mut().zip(self.local(clip, seconds)) {
            *from = (from.0.slerp(to.0, part), from.1.lerp(to.1, part));
        }
        self.placed(local)
    }

    /// The farthest a joint of the skin jumps where `clip` follows `before`.
    fn gap(&self, before: &Clip, clip: &Clip) -> f32 {
        let (from, to) = (self.pose(before, before.seconds), self.pose(clip, 0.));
        self.skin.iter().map(|&j| from[j].w_axis.distance(to[j].w_axis)).fold(0., f32::max)
    }

    /// Each skeleton node against its parent.
    fn local(&self, clip: &Clip, seconds: f64) -> Vec<(Quat, Vec3)> {
        let mut local: Vec<_> = self.joints.iter().map(|j| (j.rotation, j.translation)).collect();
        let at = clip.start + seconds as f32;
        for track in &clip.tracks {
            let value = track.sample(at);
            if track.rotation {
                local[track.joint].0 = Quat::from_vec4(value).normalize();
            } else {
                local[track.joint].1 = value.truncate();
            }
        }
        local
    }

    fn placed(&self, local: Vec<(Quat, Vec3)>) -> Vec<Mat4> {
        let mut world: Vec<Mat4> = Vec::with_capacity(local.len());
        for (joint, (rotation, translation)) in self.joints.iter().zip(local) {
            let own = Mat4::from_rotation_translation(rotation, translation);
            world.push(joint.parent.map_or(own, |p| world[p] * own));
        }
        world
    }
}

/// Seconds in which one clip's last pose turns into the next clip.
/// [authored] The original jumps; the owner asked for this (27 December 2026).
const BLEND: f64 = 0.3;

/// Poses closer than this meet: every joint within so many metres.
const MEETS: f32 = 0.015;

/// Which clip a person plays, since when, and which one ended there.
#[derive(Clone, Copy)]
struct Playing {
    random: u32,
    choice: usize,
    before: Option<usize>,
    since: f64,
}

impl Playing {
    fn new(seed: u32, choices: usize) -> Self {
        let mut playing = Self { random: seed, choice: 0, before: None, since: 0. };
        playing.draw(choices);
        playing
    }

    fn draw(&mut self, choices: usize) {
        self.random = self.random.wrapping_mul(214_013).wrapping_add(2_531_011);
        self.choice = ((self.random >> 16) & 0x7fff) as usize % choices;
    }

    /// Moves on to `now`; the same `now` always gives the same clip.
    fn follow(&mut self, seed: u32, now: f64, lengths: &[f64]) {
        if now < self.since {
            *self = Self::new(seed, lengths.len());
        }
        while now >= self.since + lengths[self.choice] {
            self.since += lengths[self.choice];
            self.before = Some(self.choice);
            self.draw(lengths.len());
        }
    }
}

impl Cast {
    /// Which of a person's clips do not meet: `[before][next]`.
    fn seams(&self, person: &Person) -> Vec<Vec<bool>> {
        let model = &self.models[person.model];
        let clips = || person.clips.iter().map(|&clip| &self.clips[clip]);
        clips().map(|before| clips().map(|next| model.gap(before, next) > MEETS).collect()).collect()
    }

    /// The person's joints at `now`, which `playing` has followed.
    fn posed(&self, person: &Person, seams: &[Vec<bool>], playing: &Playing, now: f64) -> Vec<Mat4> {
        let model = &self.models[person.model];
        let clip = |choice: usize| &self.clips[person.clips[choice]];
        let seconds = now - playing.since;
        match playing.before {
            Some(before) if seconds < BLEND && seams[before][playing.choice] => {
                model.pose_after(clip(before), clip(playing.choice), seconds)
            }
            _ => model.pose(clip(playing.choice), seconds),
        }
    }
}

/// A model's meshes, one a part, and its bind pose.
type Uploaded = (Vec<Handle<Mesh>>, Handle<SkinnedMeshInverseBindposes>);

struct Figure {
    root: Entity,
    parts: Vec<Entity>,
    joints: Vec<Entity>,
    playing: Playing,
    lengths: Vec<f64>,
    seams: Vec<Vec<bool>>,
}

#[derive(Resource)]
struct Figures(Vec<Figure>);

pub(super) fn install(app: &mut App, cast: Cast) -> AnyResult<()> {
    body::install(app)?;
    println!(
        "crowd_whole_body people={} walking={} models={} clips={} parts={}",
        cast.people.len(), cast.walkers.len(), cast.models.len(), cast.clips.len(),
        cast.people.iter().map(|p| cast.models[p.model].parts.len()).sum::<usize>(),
    );
    for clip in &cast.clips {
        println!("crowd_whole_body clip={} tracks={} seconds={:.2}", clip.name, clip.tracks.len(), clip.seconds);
    }
    app.insert_resource(cast)
        .add_systems(PostStartup, spawn)
        .add_systems(Update, animate.run_if(bevy::ecs::schedule::common_conditions::resource_exists::<Figures>));
    Ok(())
}

/// Whether they throw sun shadows. The original submits its people to the
/// shadow maps in the garage's shadow mode (0x5CD2F8) and nowhere else;
/// elsewhere they follow the spectators' rule.
fn cast_shadows(settings: &crate::graphics::Settings) -> bool {
    let phone = cfg!(target_os = "android") || crate::mobile::enabled();
    people_cast(settings.shadow_quality)
        || settings.garage && !phone && crate::dev::var("GRID_CROWD_SHADOWS").as_deref() != Ok("0")
}

#[allow(clippy::too_many_arguments)] // Explicit Bevy resource ownership.
fn spawn(
    mut commands: Commands,
    cast: Res<Cast>,
    settings: Res<crate::graphics::Settings>,
    light: Option<Res<body::Scene>>,
    scenery: Option<Res<crate::car_reflections::SceneryEnvironment>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<body::Material>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
) {
    // Without the scene's light the character material would draw them black.
    if light.is_none() {
        warn!("whole-body people skipped: no character light in this scene");
        return;
    }
    let shadows = cast_shadows(&settings);
    let mut shared: Vec<Option<Uploaded>> = Vec::new();
    shared.resize_with(cast.models.len(), || None);
    let mut bound_images: Vec<BTreeMap<String, Handle<Image>>> = vec![BTreeMap::new(); cast.models.len()];
    let mut figures = Vec::new();
    for (number, person) in cast.people.iter().enumerate() {
        let model = &cast.models[person.model];
        let (parts, inverse) = shared[person.model].get_or_insert_with(|| (
            model.parts.iter().map(|part| meshes.add(part.mesh.clone())).collect(),
            bindposes.add(SkinnedMeshInverseBindposes::from(model.inverse_bind.clone())),
        ));
        let textures = &mut bound_images[person.model];
        let root = commands.spawn((Name::new(format!("person/{number}")), Transform::default(), Visibility::default())).id();
        let joints: Vec<_> = model.skin.iter()
            .map(|_| commands.spawn((Transform::default(), ChildOf(root))).id())
            .collect();
        let bounds = cast.bounds(person);
        let bounds = Aabb::from_min_max(bounds.0, bounds.1);
        let mut entities = Vec::new();
        for (part, mesh) in model.parts.iter().zip(parts.iter()) {
            let head = part.head.as_ref().map(|(edges, falloff)| body::Head {
                edges: *edges,
                cube: scenery.as_ref().map(|map| map.0.clone()),
                glass: part.glass,
                falloff: falloff.as_ref().map_or_else(Handle::default, |id| {
                    textures.entry(id.clone()).or_insert_with(|| {
                        let (size, texels) = &model.falloffs[id];
                        images.add(Image::new(
                            Extent3d { width: *size, height: *size, depth_or_array_layers: 1 },
                            TextureDimension::D2, texels.clone(), TextureFormat::R8Unorm,
                            RenderAssetUsages::RENDER_WORLD,
                        ))
                    }).clone()
                }),
            });
            let tints = if part.glass { [Vec4::ONE; 3] } else { person.colours };
            let Some(material) = body::prepare_character(
                &model.textures, &part.maps, tints, head, &mut images, textures, &mut materials,
            ) else {
                warn!("person/{number}: a texture did not decode");
                continue;
            };
            let mut entity = commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                SkinnedMesh { inverse_bindposes: inverse.clone(), joints: joints.clone() },
                // The bind pose's bounds do not follow the clip.
                bounds,
                Transform::default(),
                Visibility::Inherited,
                ChildOf(root),
                crate::source_trees::NoEnvPass,
            ));
            if !shadows {
                entity.insert(NotShadowCaster);
            }
            entities.push(entity.id());
        }
        let lengths: Vec<_> = person.clips.iter().map(|&clip| cast.clips[clip].seconds).collect();
        figures.push(Figure { root, parts: entities, joints, playing: Playing::new(person.seed, lengths.len()), lengths, seams: cast.seams(person) });
    }
    println!("crowd_whole_body event=spawn people={} shadows={shadows}", figures.len());
    commands.insert_resource(Figures(figures));
}

/// Places everyone and poses those a view draws.
#[allow(clippy::too_many_arguments)] // Explicit Bevy resource ownership.
fn animate(
    cast: Res<Cast>,
    clock: Option<Res<CrowdClock>>,
    driving: Option<Res<crate::Driving>>,
    time: Res<Time>,
    mut figures: ResMut<Figures>,
    seen: Query<&ViewVisibility>,
    mut transforms: Query<&mut Transform>,
    mut posed: Local<bool>,
) {
    // A race's people follow its clock (and its replays'); a garage has none.
    let now = (driving.and(clock)).map_or_else(|| time.elapsed_secs_f64(), |clock| clock.seconds);
    for (figure, person) in figures.0.iter_mut().zip(&cast.people) {
        let place = match person.place {
            Place::Standing(position, yaw) => Transform::from_translation(position).with_rotation(yaw),
            Place::Walking(walker) => {
                let (position, yaw) = cast.walkers[walker].place(now);
                Transform::from_translation(position).with_rotation(yaw)
            }
        };
        if let Ok(mut root) = transforms.get_mut(figure.root) {
            root.set_if_neq(place.with_scale(person.size));
        }
        if *posed && !figure.parts.iter().any(|&part| seen.get(part).is_ok_and(|v| v.get())) {
            continue;
        }
        figure.playing.follow(person.seed, now, &figure.lengths);
        let pose = cast.posed(person, &figure.seams, &figure.playing, now);
        for (&entity, &joint) in figure.joints.iter().zip(&cast.models[person.model].skin) {
            if let Ok(mut transform) = transforms.get_mut(entity) {
                *transform = Transform::from_matrix(pose[joint]);
            }
        }
    }
    *posed = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_persons_size_stays_inside_the_stances_spread() {
        assert_eq!(size([0.; 2], 7), Vec3::ONE);
        let sizes: Vec<_> = (1..400).map(|i: u32| size([0.05, 0.04], i.wrapping_mul(0x9e37_79b9))).collect();
        let of = |axis: fn(&Vec3) -> f32| {
            let all = sizes.iter().map(axis);
            (all.clone().fold(f32::INFINITY, f32::min), all.fold(f32::NEG_INFINITY, f32::max))
        };
        let ((low, high), (narrow, wide)) = (of(|s| s.y), of(|s| s.x));
        assert!((0.899..0.905).contains(&low) && (0.995..=1.).contains(&high), "{low} {high}");
        assert!((0.959..0.963).contains(&narrow) && (1.037..=1.04).contains(&wide), "{narrow} {wide}");
        assert!(sizes.iter().all(|s| s.x == s.z));
    }

    #[test]
    fn a_selectors_list_is_recovered_with_its_repeats() {
        let list = [4, 4, 5, 4, 4, 6, 4];
        let drawn: Vec<_> = (0..DRAWS as usize).map(|i| list[i % list.len()]).collect();
        assert_eq!(cycle_length(&drawn), list.len());
        assert_eq!(cycle_length(&[3; 128]), 1);
        assert_eq!(cycle_length(&[0, 1, 2]), 3);
    }

    /// A joint that turns by a right angle and moves by a metre from one clip
    /// to the next does so within `BLEND`, without a step at either end.
    #[test]
    fn clips_that_do_not_meet_blend() {
        let clip = |angle: f32, x: f32| {
            let key = |value: Vec4| vec![Key4 { time: 0., value: value.to_array() }];
            Clip {
                name: String::new(),
                tracks: vec![
                    Track { joint: 0, rotation: true, keys: key(Vec4::from(Quat::from_rotation_y(angle))) },
                    Track { joint: 0, rotation: false, keys: key(Vec4::new(x, 0., 0., 0.)) },
                ],
                start: 0.,
                seconds: 2.,
                reach: (Vec3::ZERO, Vec3::ZERO),
            }
        };
        let model = Model {
            joints: vec![Joint { name: "hips".into(), parent: None, rotation: Quat::IDENTITY, translation: Vec3::ZERO }],
            skin: vec![0],
            inverse_bind: Vec::new(),
            parts: Vec::new(),
            textures: BTreeMap::new(),
            falloffs: BTreeMap::new(),
        };
        let (a, b) = (clip(0., 0.), clip(std::f32::consts::FRAC_PI_2, 1.));
        assert_eq!((model.gap(&a, &a), model.gap(&a, &b)), (0., 1.));
        let at = |seconds| model.pose_after(&a, &b, seconds)[0];
        assert!(at(0.).abs_diff_eq(model.pose(&a, 2.)[0], 1e-5));
        assert!(at(BLEND).abs_diff_eq(model.pose(&b, BLEND)[0], 1e-5));
        assert!((at(BLEND / 2.).w_axis.x - 0.5).abs() < 1e-5);
        assert!(at(0.01).w_axis.x < 0.004 && at(BLEND - 0.01).w_axis.x > 0.996);
    }

    #[test]
    fn the_clock_alone_decides_the_clip() {
        let lengths = [3.6, 10., 2.];
        let seed = 77;
        let mut straight = Playing::new(seed, 3);
        straight.follow(seed, 500., &lengths);
        let mut stepped = Playing::new(seed, 3);
        for frame in 0..=5000 {
            stepped.follow(seed, f64::from(frame) / 10., &lengths);
            assert!((0. ..lengths[stepped.choice]).contains(&(f64::from(frame) / 10. - stepped.since)));
        }
        assert_eq!((straight.choice, straight.before, straight.since), (stepped.choice, stepped.before, stepped.since));
        straight.follow(seed, 0.5, &lengths);
        let first = Playing::new(seed, 3);
        assert_eq!((straight.choice, straight.since), (first.choice, first.since));
    }

    const STEP: f64 = 1. / 30.;

    /// Everyone who walks in a garage walks forwards: the hips face along the
    /// way, the foot in the air overtakes the planted one, and that one stays
    /// where it stands.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn installed_garage_walkers_walk_forwards() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let mut wrong = Vec::new();
        for (track, route) in [("garage_01", 0), ("garage_02", 0), ("garage_03", 0), ("garage_03", 1)] {
            let route = grid_tools::route::Route::new(&format!("tracks/frontend/{track}/route_{route}")).unwrap();
            let prepared = super::super::prepare(&root, &route).unwrap();
            let cast = &prepared.cast;
            for person in &cast.people {
                let Place::Walking(walker) = person.place else { continue };
                let walker = &cast.walkers[walker];
                let model = &cast.models[person.model];
                let joint = |name: &str| model.joints.iter().position(|j| j.name == name).unwrap_or_else(|| panic!("no {name}"));
                let [hips, feet] = ["Thigh", "Foot"].map(|part| ["L", "R"].map(|side| joint(&format!("Bip01 {side} {part}"))));
                let (ahead, length, time) = super::super::tests::walked_ahead(walker);
                for clip in std::collections::BTreeSet::from_iter(person.clips.iter().copied()) {
                    let clip = &cast.clips[clip];
                    let at = |t: f64| -> [Vec3; 4] {
                        let pose = model.pose(clip, t);
                        [hips[0], hips[1], feet[0], feet[1]].map(|j| pose[j].w_axis.truncate())
                    };
                    let (mut front, mut lifted, mut planted, mut steps) = (Vec3::ZERO, 0., 0., 0.);
                    for i in 0..(clip.seconds / STEP) as u32 {
                        let (a, b) = (at(f64::from(i) * STEP), at(f64::from(i + 1) * STEP));
                        front += Vec3::Y.cross(a[1] - a[0]);
                        let (down, up) = if a[2].y < a[3].y { (2, 3) } else { (3, 2) };
                        planted += (b[down].z - a[down].z) / STEP as f32;
                        lifted += (b[up].z - a[up].z) / STEP as f32;
                        steps += 1.;
                    }
                    let (front, lifted, planted) = (front.normalize(), lifted / steps, planted / steps);
                    let line = format!("{} {} ahead={ahead:.2} length={length:.1} speed={:.2} front={front:.2} lifted={lifted:.2} planted={planted:.2}",
                        route.path(), clip.name, length / time);
                    println!("walker {line}");
                    if !(ahead > 0.8 && front.z > 0.8 && lifted > 0.3 && planted < -0.3) {
                        wrong.push(line);
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Nobody jumps: the largest step of a joint within a thirtieth of a
    /// second, inside each clip, where one follows another and as played.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn installed_garage_clips_run_on_without_a_jump() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        for (track, route) in [("garage_01", 0), ("garage_01", 1), ("garage_02", 0), ("garage_03", 0), ("garage_03", 1)] {
            let route = grid_tools::route::Route::new(&format!("tracks/frontend/{track}/route_{route}")).unwrap();
            let prepared = super::super::prepare(&root, &route).unwrap();
            let cast = &prepared.cast;
            for person in &cast.people {
                let model = &cast.models[person.model];
                let places = |clip: usize, t: f64| -> Vec<Vec3> {
                    let pose = model.pose(&cast.clips[clip], t);
                    model.skin.iter().map(|&j| pose[j].w_axis.truncate()).collect()
                };
                let apart = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0., f32::max);
                let clips = std::collections::BTreeSet::from_iter(person.clips.iter().copied());
                for &clip in &clips {
                    let seconds = cast.clips[clip].seconds;
                    let poses: Vec<_> = (0..=(seconds / STEP).round() as u32).map(|i| places(clip, f64::from(i) * STEP)).collect();
                    let steps: Vec<_> = poses.windows(2).map(|p| apart(&p[0], &p[1])).collect();
                    let still = steps.split(|&s| s > 5e-4).map(<[f32]>::len).max().unwrap();
                    let next: Vec<_> = clips.iter()
                        .map(|&n| format!("{}:{:.3}", cast.clips[n].name, apart(&places(clip, seconds), &places(n, 0.))))
                        .collect();
                    println!("seam {} {} seconds={seconds:.2} largest={:.3} still_frames={still} next={}", route.path(),
                        cast.clips[clip].name, steps.iter().copied().fold(0., f32::max), next.join(" "));
                }
                // Ten minutes as `animate` plays them, at 60 frames a second.
                // Over a seam nobody moves faster than a hand does within a
                // clip, and feet that stand on both sides of it stay put.
                let lengths: Vec<_> = person.clips.iter().map(|&clip| cast.clips[clip].seconds).collect();
                let seams = cast.seams(person);
                let feet: Vec<_> = model.skin.iter().enumerate()
                    .filter(|(_, j)| model.joints[**j].name.ends_with(" Foot")).map(|(i, _)| i).collect();
                assert_eq!(feet.len(), 2);
                let mut playing = Playing::new(person.seed, lengths.len());
                let mut last: Option<Vec<Vec3>> = None;
                let (mut fastest, mut blended, mut slid) = (0f32, 0, 0f32);
                for frame in 0..36_000 {
                    let now = f64::from(frame) / 60.;
                    playing.follow(person.seed, now, &lengths);
                    let posed = cast.posed(person, &seams, &playing, now);
                    let pose: Vec<_> = model.skin.iter().map(|&j| posed[j].w_axis.truncate()).collect();
                    let in_blend = now - playing.since < BLEND && playing.before.is_some_and(|b| seams[b][playing.choice]);
                    if let Some(old) = last.replace(pose.clone()) {
                        let step = apart(&old, &pose);
                        fastest = fastest.max(step);
                        if in_blend {
                            blended += 1;
                            slid = feet.iter().map(|&f| old[f].distance(pose[f])).fold(slid, f32::max);
                        }
                        assert!(step < 0.09, "{}: {step} m at {now:.2} s", cast.clips[person.clips[playing.choice]].name);
                    }
                }
                println!("played {} {} fastest={fastest:.3} blended_frames={blended} feet_step={slid:.4} colours={:.2?}",
                    route.path(), cast.clips[person.clips[0]].name, person.colours);
                assert!(slid < 0.03, "{slid}");
            }
        }
    }

    /// Every installed garage's people: read, posed on the floor and within
    /// the bounds they are culled by.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn installed_garages_have_their_people() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let mut outside = Vec::new();
        // The limits of 0x986990 for the garages' stances (0.05 and 0.05 in crowdDefs.xml)
        // as stored: 0x4B22D0 cuts the low bits, so the shortest is 0.8999.
        let limits = |draw| crate::crowd_preview::source_instance_scale(0.05, 0.05, draw, draw);
        let ([narrow, high], [wide, low]) = (limits(0), limits(9_999));
        assert_eq!((low, high), (0.899_902_34, 1.));
        for (track, route, walking, standing) in [
            ("garage_01", 0, 1, 1), ("garage_01", 1, 1, 1), ("garage_02", 0, 2, 2),
            ("garage_03", 0, 8, 4), ("garage_03", 1, 8, 5),
        ] {
            let route = grid_tools::route::Route::new(&format!("tracks/frontend/{track}/route_{route}")).unwrap();
            let prepared = super::super::prepare(&root, &route).unwrap();
            let cast = &prepared.cast;
            for person in &cast.people {
                let [width, height] = [person.size.x, person.size.y];
                println!("{} size width={width:.3} height={height:.3}", route.path());
                assert!((narrow..=wide).contains(&width) && (low..=high).contains(&height) && person.size.z == width);
            }
            assert!(cast.people.iter().any(|a| cast.people.iter().any(|b| (a.size.y - b.size.y).abs() > 0.01)));
            assert_eq!((cast.walkers.len(), cast.people.len()), (walking, walking + standing), "{}", route.path());
            for person in &cast.people {
                let model = &cast.models[person.model];
                let bounds = cast.bounds(person);
                for clip in std::collections::BTreeSet::from_iter(person.clips.iter().copied()) {
                    let clip = &cast.clips[clip];
                    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                    for step in 0..4 {
                        let pose = model.pose(clip, clip.seconds * f64::from(step) / 4.);
                        let palette: Vec<_> = model.skin.iter().zip(&model.inverse_bind).map(|(&j, m)| pose[j] * *m).collect();
                        for part in &model.parts {
                            let at = |id| part.mesh.attribute(id).unwrap();
                            let (Some(p), VertexAttributeValues::Uint16x4(j), VertexAttributeValues::Float32x4(w)) = (
                                at(Mesh::ATTRIBUTE_POSITION).as_float3(), at(Mesh::ATTRIBUTE_JOINT_INDEX), at(Mesh::ATTRIBUTE_JOINT_WEIGHT),
                            ) else { panic!("streams") };
                            for ((p, j), w) in p.iter().zip(j).zip(w) {
                                let q: Vec3 = j.iter().zip(w).map(|(&j, &w)| w * palette[usize::from(j)].transform_point3(Vec3::from_array(*p))).sum();
                                (low, high) = (low.min(q), high.max(q));
                            }
                        }
                    }
                    println!("{} {} low={low:.2} high={high:.2}", route.path(), clip.name);
                    if !(low.cmpge(bounds.0).all() && high.cmple(bounds.1).all() && low.y > -0.1 && high.y < 2.1) {
                        outside.push(format!("{} low={low:.2} high={high:.2}", clip.name));
                    }
                }
            }
        }
        assert!(outside.is_empty(), "{outside:#?}");
    }
}
