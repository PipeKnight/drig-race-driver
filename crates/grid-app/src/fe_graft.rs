//! A front-end screen grafted together from its glyphs, with the clocks of
//! every glyph instance: what the career podium (`career_podium`) and the
//! reputation page (`career_reputation`) are built on. A glyph instance has
//! one track an animation of its bank; events move the tracks, the tracks the
//! nodes' places and the materials' values.
use std::{
    collections::{BTreeSet, HashMap},
    error::Error,
    ops::Range,
    path::{Path, PathBuf},
};

use bevy::{asset::RenderAssetUsages, prelude::*};
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};

use crate::{fe3d, osd_scene, results_art};

pub(crate) type Loaded<T> = Result<T, Box<dyn Error>>;

/// One playing animation of a glyph instance.
pub(crate) struct Track {
    pub(crate) clip: usize,
    pub(crate) frame: f32,
    pub(crate) play: Option<Play>,
}

/// An event under way.
pub(crate) struct Play {
    event: osd::Event,
    /// The frame it began at, and when.
    from: f32,
    started: f32,
    /// How many of its cues were reached.
    fired: usize,
}

/// A node of a grafted screen.
pub(crate) struct Joint {
    /// The name behind the `=`.
    pub(crate) name: String,
    /// The glyph the node instances, if it does.
    pub(crate) glyph: String,
    pub(crate) local: [f32; 16],
    pub(crate) parent: Option<usize>,
    /// The glyph instance the node belongs to.
    pub(crate) owner: usize,
    /// Its transform channels: the owner's track and the channel.
    pub(crate) moves: Vec<(usize, usize)>,
    /// The tracks of the glyph it instances.
    pub(crate) tracks: Range<usize>,
    pub(crate) layer: i32,
}

/// A fade of a glyph instance (`parameters` with a style of `W0`).
#[derive(Clone, Copy)]
pub(crate) struct Fade {
    pub(crate) from: f32,
    pub(crate) to: f32,
    pub(crate) seconds: f32,
}

/// Where a material's values come from: the saved ones and its channels.
#[derive(Clone)]
pub(crate) struct Paint {
    pub(crate) values: fe3d::Values,
    pub(crate) channels: Vec<(usize, usize)>,
}

impl Joint {
    pub(crate) fn is(&self, glyph: &str) -> bool {
        self.glyph.starts_with(glyph)
    }
}

/// The draw layer of a node name, `{16}` or `{+1}` over its parent's.
pub(crate) fn layer(name: &str, parent: i32) -> i32 {
    let Some((number, _)) = name.strip_prefix('{').and_then(|rest| rest.split_once('}')) else { return parent };
    match number.strip_prefix('+') {
        Some(more) => parent + more.parse::<i32>().unwrap_or(0),
        None => number.parse().unwrap_or(parent),
    }
}

/// The `W0` fades of `persistentdatarender.xml`, by style.
pub(crate) fn fades(xml: &str) -> HashMap<String, Fade> {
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

/// The packages of a screen and the clips of their glyphs.
pub(crate) struct Library<'a, 'b> {
    pub(crate) scenes: [&'a osd::Scene<'b>; 2],
    pub(crate) trees: [&'a pssg::Tree<'b>; 2],
    pub(crate) clips: Vec<osd::Animation>,
    pub(crate) of: HashMap<(usize, usize), Range<usize>>,
}

impl Library<'_, '_> {
    /// The clips of the glyph defined below `root`.
    pub(crate) fn clips(&mut self, scene: usize, root: usize) -> Loaded<Range<usize>> {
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
    /// glyph's own channel of the same name goes over them. The own ones keep
    /// their places: [`Joint::moves`] counts them.
    pub(crate) fn link(&mut self) -> Loaded<()> {
        let ids: BTreeSet<String> = self.clips.iter().flat_map(|c| &c.external).map(|link| link.channel.clone()).collect();
        let curves = osd::read_channel_curves(self.trees[1], ids.iter().map(String::as_str))?;
        for clip in &mut self.clips {
            let linked = clip.external.drain(..).map(|link| osd::Channel {
                components: curves[link.channel.as_str()].clone(),
                target: link.target,
                semantic: link.semantic,
            });
            let linked: Vec<_> = linked
                .filter(|link| !clip.channels.iter().any(|own| own.target == link.target && own.semantic == link.semantic))
                .collect();
            clip.channels.extend(linked);
        }
        Ok(())
    }
}

/// A screen's grafted nodes.
pub(crate) struct Grafts {
    pub(crate) joints: Vec<Joint>,
    pub(crate) tracks: Vec<Track>,
    /// The scene and node of each joint.
    pub(crate) nodes: Vec<(usize, usize)>,
    /// What the screen hangs below.
    pub(crate) base: Mat4,
}

/// Grafts the glyphs below the instance `node` of the library's first package
/// together. `build` leaves the channels unlinked: [`Library::link`] is next.
pub(crate) fn build(library: &mut Library<'_, '_>, node: usize) -> Loaded<Grafts> {
    let scenes = library.scenes;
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

/// What a drawn node shows.
pub(crate) enum Fill {
    Mesh,
    Text(String),
    Picture(String),
}

/// A drawn node.
pub(crate) struct Piece {
    pub(crate) joint: usize,
    pub(crate) mesh: (usize, usize),
    pub(crate) text: Option<Mesh>,
    pub(crate) material: (usize, usize),
    pub(crate) picture: Option<String>,
    pub(crate) paint: Paint,
}

/// What a screen draws, before it is in an app.
pub(crate) struct Art {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) meshes: HashMap<(usize, usize), Mesh>,
    pub(crate) materials: HashMap<(usize, usize), osd::Material>,
}

/// The front end's fonts, read when a text needs them.
pub(crate) struct Fonts {
    root: PathBuf,
    read: HashMap<String, osd_scene::Font>,
}

impl Fonts {
    pub(crate) fn new(root: &Path) -> Self {
        Self { root: root.to_owned(), read: HashMap::new() }
    }

    pub(crate) fn get(&mut self, name: &str) -> Loaded<&osd_scene::Font> {
        if !self.read.contains_key(name) {
            let file = ["PSSG", "pssg"].map(|ext| self.root.join(format!("frontend/fonts/{name}.{ext}")));
            let file = file.into_iter().find(|p| game_fs::is_file(p)).ok_or_else(|| format!("missing font {name}"))?;
            let bytes = game_fs::read(file)?;
            self.read.insert(name.to_owned(), osd_scene::font(osd::read_font(&pssg::read_tree(&bytes)?)?));
        }
        Ok(&self.read[name])
    }

    /// The mesh of `words` in the text box of `node`.
    pub(crate) fn mesh(&mut self, words: &str, layout: &osd::TextLayout, bounds: &[f32; 6], family: u32) -> Loaded<Mesh> {
        let text = osd_scene::text_mesh(self.get(&layout.font)?, words, layout, bounds);
        Ok(fe3d::mesh(&text, bounds, family))
    }
}

/// The drawn nodes of `rig` and what they need. `fill` says what the joint
/// shows; `None` for a part that is out of sight.
pub(crate) fn art(
    scenes: &[osd::Scene<'_>],
    nodes: &[(usize, usize)],
    rig: &Rig,
    fonts: &mut Fonts,
    fill: impl Fn(usize) -> Option<Fill>,
) -> Loaded<Art> {
    let mut pieces = Vec::new();
    let mut meshes = HashMap::new();
    let mut materials = HashMap::new();
    for (i, &(s, n)) in nodes.iter().enumerate() {
        let node = &scenes[s].nodes[n];
        let Some(render) = &node.render else { continue };
        let Some(fill) = fill(i) else { continue };
        let material = &scenes[s].materials[render.material];
        let Some(family) = fe3d::any_family(&material.effect) else {
            warn!("front-end screen: no material {} for {}", material.effect, node.id);
            continue;
        };
        let text = match &fill {
            Fill::Text(words) => {
                let Some(layout) = &node.text else { continue };
                Some(fonts.mesh(words, layout, &node.bounds, family)?)
            }
            _ if node.text.is_some() => continue,
            _ => {
                meshes.entry((s, n)).or_insert_with(|| fe3d::mesh(&render.mesh, &node.bounds, family));
                None
            }
        };
        materials.entry((s, render.material)).or_insert_with(|| material.clone());
        // The glyph's own channels for the material.
        let owner = &rig.joints[rig.joints[i].owner];
        let name = material.id.split('!').next().unwrap_or_default();
        let channels = owner.tracks.clone().flat_map(|t| {
            let channels = rig.clips[rig.tracks[t].clip].channels.iter().enumerate();
            channels
                .filter(|(_, c)| c.target.split_once('#').is_some_and(|(id, _)| id.split('!').next() == Some(name)))
                .map(move |(k, _)| (t, k))
                .collect::<Vec<_>>()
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
            paint: Paint { values: fe3d::values(material).ok_or("no front-end material")?, channels: channels.collect() },
        });
    }
    Ok(Art { pieces, meshes, materials })
}

/// The part of `mesh` whose height in `to`'s space (z, which counts down in
/// the front end's boxes) is `level` or lower down; `None` if nothing is left.
pub(crate) fn cut(mesh: &Mesh, to: Mat4, level: f32) -> Option<Mesh> {
    use bevy::mesh::VertexAttributeValues as Values;
    // Every attribute as rows of numbers, so that a cut edge blends them all.
    let mut columns = Vec::new();
    for (attribute, values) in mesh.attributes() {
        let rows: Vec<Vec<f32>> = match values {
            Values::Float32x2(v) => v.iter().map(|v| v.to_vec()).collect(),
            Values::Float32x3(v) => v.iter().map(|v| v.to_vec()).collect(),
            Values::Float32x4(v) => v.iter().map(|v| v.to_vec()).collect(),
            _ => return None,
        };
        columns.push((*attribute, rows));
    }
    let places = columns.iter().find(|(a, _)| a.id == Mesh::ATTRIBUTE_POSITION.id)?.1.clone();
    let over = |i: usize| to.transform_point3(Vec3::from_slice(&places[i])).z - level;
    let order: Vec<usize> = mesh.indices().map_or_else(|| (0..places.len()).collect(), |i| i.iter().collect());
    // The corners of what is left: between two vertices, at a share.
    let mut corners = Vec::new();
    for triangle in order.as_chunks::<3>().0 {
        let mut face = Vec::new();
        for k in 0..3 {
            let (a, b) = (triangle[k], triangle[(k + 1) % 3]);
            let (da, db) = (over(a), over(b));
            if da >= 0. {
                face.push((a, a, 0.));
            }
            if (da >= 0.) != (db >= 0.) {
                face.push((a, b, da / (da - db)));
            }
        }
        for k in 1..face.len().saturating_sub(1) {
            corners.extend([face[0], face[k], face[k + 1]]);
        }
    }
    if corners.is_empty() {
        return None;
    }
    let mut left = Mesh::new(mesh.primitive_topology(), mesh.asset_usage);
    for (attribute, rows) in columns {
        let row = |&(a, b, share): &(usize, usize, f32)| -> Vec<f32> { rows[a].iter().zip(&rows[b]).map(|(a, b)| a + (b - a) * share).collect() };
        let rows: Vec<Vec<f32>> = corners.iter().map(row).collect();
        let values = match rows[0].len() {
            2 => Values::Float32x2(rows.iter().map(|r| [r[0], r[1]]).collect()),
            3 => Values::Float32x3(rows.iter().map(|r| [r[0], r[1], r[2]]).collect()),
            _ => Values::Float32x4(rows.iter().map(|r| [r[0], r[1], r[2], r[3]]).collect()),
        };
        left.insert_attribute(attribute, values);
    }
    Some(left)
}

/// The textures the materials name.
pub(crate) fn textures<'a>(materials: impl Iterator<Item = &'a osd::Material>) -> BTreeSet<String> {
    materials
        .flat_map(|m| ["TDirt1", "TPattern", "TDiffuseMap"].iter().filter_map(|slot| m.texture(slot)).map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

/// The `wanted` textures of the packages `files`. Not from the two databases:
/// theirs are 4 by 4 stand-ins of the real ones in the `b_*.pssg` bundles [O].
pub(crate) fn images(root: &Path, files: &[&str], wanted: &BTreeSet<String>) -> Loaded<HashMap<String, Image>> {
    let ids: Vec<&[u8]> = wanted.iter().map(String::as_bytes).collect();
    let mut images = HashMap::new();
    for file in files {
        let bytes = game_fs::read(root.join(file))?;
        let tree = pssg::read_tree(&bytes)?;
        for tex in texture::read_named(&tree, &ids)? {
            let sampler = osd_scene::sampler(texture::wrap(&tree, tex.id)?);
            let image = crate::texture_upload::image_linear_ui(&tex.validated_dds().0, sampler, RenderAssetUsages::RENDER_WORLD)?;
            images.insert(String::from_utf8_lossy(tex.id).into_owned(), image);
        }
    }
    Ok(images)
}

/// The nodes and clocks of a grafted screen.
pub(crate) struct Rig {
    pub(crate) clips: Vec<osd::Animation>,
    pub(crate) tracks: Vec<Track>,
    pub(crate) joints: Vec<Joint>,
    pub(crate) worlds: Vec<Mat4>,
    pub(crate) fades: HashMap<String, Fade>,
    /// The fades that run, by glyph instance, and when they started.
    pub(crate) fading: HashMap<usize, (Fade, f32)>,
    /// The screen's clock.
    pub(crate) now: f32,
    /// The cues reached since they were last taken, by glyph instance.
    pub(crate) cues: Vec<(usize, osd::Cue)>,
}

impl Rig {
    /// Where the node `at` lies in the glyph instance it belongs to, at rest.
    pub(crate) fn within(&self, at: usize) -> Mat4 {
        let (owner, mut to, mut i) = (self.joints[at].owner, Mat4::IDENTITY, at);
        while i != owner {
            to = Mat4::from_cols_array(&self.joints[i].local) * to;
            let Some(parent) = self.joints[i].parent else { break };
            i = parent;
        }
        to
    }

    /// The rig of `grafts`, every node at rest, with the `W0` fades of
    /// `persistentdatarender.xml`.
    pub(crate) fn new(library: Library<'_, '_>, joints: Vec<Joint>, tracks: Vec<Track>, base: Mat4, render: &str) -> Self {
        let worlds = vec![base * Mat4::from_cols_array(&joints[0].local); joints.len()];
        Self { clips: library.clips, tracks, joints, worlds, fades: fades(render), fading: HashMap::new(), now: 0., cues: Vec::new() }
    }

    /// The glyph instance at `path` below `at` (`base.rep_points`), among
    /// the nodes `within`.
    pub(crate) fn find(&self, within: Range<usize>, mut at: usize, path: &str) -> Option<usize> {
        for step in path.split('.') {
            at = within.clone().find(|&i| {
                self.joints[i].owner == at && i != at && self.joints[i].name == step && !self.joints[i].glyph.is_empty()
            })?;
        }
        Some(at)
    }

    /// Sends the event `name` to the glyph instance `at`.
    pub(crate) fn send(&mut self, at: usize, name: &str) {
        self.start(at, name, None);
    }

    /// Sends an event that goes to a `share` of the way between two frames.
    pub(crate) fn send_share(&mut self, at: usize, name: &str, share: f32) {
        self.start(at, name, Some(share));
    }

    fn start(&mut self, at: usize, name: &str, share: Option<f32>) {
        for t in self.joints[at].tracks.clone() {
            let Some(event) = self.clips[self.tracks[t].clip].event(name) else { continue };
            let event = share.map_or_else(|| event.clone(), |share| event.with_share(share));
            for cue in event.sample(self.tracks[t].frame, f32::INFINITY).1 {
                let style = cue.attribute("style").filter(|_| cue.name == "parameters");
                if let Some(&fade) = style.and_then(|style| self.fades.get(style)) {
                    self.fading.insert(at, (fade, self.now));
                }
            }
            if event.steps.iter().any(osd::Step::changes_frame) {
                self.tracks[t].play = Some(Play { event, from: self.tracks[t].frame, started: self.now, fired: 0 });
            }
        }
    }

    /// Starts an event that moves nothing: it only waits and gives its cues.
    /// [`Self::send`] passes over those.
    pub(crate) fn wait(&mut self, at: usize, name: &str) {
        for t in self.joints[at].tracks.clone() {
            let Some(event) = self.clips[self.tracks[t].clip].event(name).cloned() else { continue };
            self.tracks[t].play = Some(Play { event, from: self.tracks[t].frame, started: self.now, fired: 0 });
        }
    }

    /// Sends the event and puts it at the share `u` of its way, for good.
    pub(crate) fn set(&mut self, at: usize, name: &str, u: f32) {
        for t in self.joints[at].tracks.clone() {
            let Some(event) = self.clips[self.tracks[t].clip].event(name) else { continue };
            if event.steps.iter().any(osd::Step::changes_frame) {
                let from = self.tracks[t].frame;
                let time = if u >= 1. { f32::INFINITY } else { event.seconds(from) * u };
                self.tracks[t].frame = event.sample(from, time).0;
                self.tracks[t].play = None;
            }
        }
    }

    /// Puts the clocks that know `event` at `frame`.
    pub(crate) fn put(&mut self, at: usize, event: &str, frame: f32) {
        for t in self.joints[at].tracks.clone() {
            if self.clips[self.tracks[t].clip].event(event).is_some() {
                self.tracks[t].frame = frame;
                self.tracks[t].play = None;
            }
        }
    }

    /// Puts the tracks of the nodes `joints` where their events are now.
    pub(crate) fn play(&mut self, joints: Range<usize>) {
        for i in joints {
            for t in self.joints[i].tracks.clone() {
                let Some(mut play) = self.tracks[t].play.take() else { continue };
                let (at, cues, ended) = play.event.sample(play.from, self.now - play.started);
                self.cues.extend(cues.iter().skip(play.fired).map(|&cue| (i, cue.clone())));
                self.tracks[t].frame = at;
                if !ended {
                    play.fired = play.fired.max(cues.len());
                    self.tracks[t].play = Some(play);
                }
            }
        }
    }

    /// Every glyph among `joints` back to its rest.
    pub(crate) fn rest(&mut self, joints: Range<usize>) {
        for i in joints.clone() {
            for t in self.joints[i].tracks.clone() {
                self.tracks[t].frame = self.clips[self.tracks[t].clip].default_frame;
                self.tracks[t].play = None;
            }
        }
        self.fading.clear();
        self.pose(joints);
    }

    /// The world matrix of a joint, whose parent's is current.
    pub(crate) fn place(&self, i: usize) -> Mat4 {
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

    pub(crate) fn pose(&mut self, joints: Range<usize>) {
        for i in joints {
            if i > 0 {
                self.worlds[i] = self.place(i);
            }
        }
    }

    /// The values of a material now, with the fades of the glyphs around it.
    pub(crate) fn paint(&self, paint: &Paint, joint: usize) -> fe3d::Values {
        self.paint_at(paint, joint, None)
    }

    /// The same with the clocks of its channels at `frame`: a glyph's copies
    /// share its tracks, but not each its state.
    pub(crate) fn paint_at(&self, paint: &Paint, joint: usize, frame: Option<f32>) -> fe3d::Values {
        let mut values = paint.values;
        for &(track, channel) in &paint.channels {
            let track = &self.tracks[track];
            let channel = &self.clips[track.clip].channels[channel];
            let at = |k: usize| channel.components.get(k).map(|curve| curve.sample(frame.unwrap_or(track.frame)));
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
                Some("RampMin") => values.ramp_limits.x = first,
                Some("RampMax") => values.ramp_limits.y = first,
                _ => {}
            }
        }
        let now = self.now;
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
}
