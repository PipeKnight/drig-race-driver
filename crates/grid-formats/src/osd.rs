//! The original's OSD scene (`Osd/dial2.pssg`) and its glyph fonts
//! (`frontend/fonts/*_osd*.pssg`, `micro_lap`, `swiss_time`, `micro_drift`):
//! nodes with their stored transforms, render quads with their shader
//! instances, the camera, and the animations with their named time ranges
//! (docs/RACE_HUD.md "Original look"). Values are read as saved; what each
//! shader does with its parameters is not stored here.
use crate::{Result, fail, mesh::half_to_f32, pssg::Tree, texture};
use std::collections::BTreeMap;

/// One shader-instance parameter: constant floats or a texture id.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Floats(Vec<f32>),
    Texture(String),
}

/// A `SHADERINSTANCE`: its shader group (effect file) and saved parameters.
#[derive(Clone, Debug)]
pub struct Material {
    pub id: String,
    pub effect: String,
    pub params: Vec<(String, Param)>,
}

impl Material {
    pub fn floats(&self, name: &str) -> Option<&[f32]> {
        self.params.iter().find_map(|(n, p)| match p {
            Param::Floats(v) if n == name => Some(v.as_slice()),
            _ => None,
        })
    }
    pub fn texture(&self, name: &str) -> Option<&str> {
        self.params.iter().find_map(|(n, p)| match p {
            Param::Texture(t) if n == name => Some(t.as_str()),
            _ => None,
        })
    }
}

/// Triangles of one render node in its local space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Vertex colours of a `Color` stream stored as `uint_color_argb` (front-end scenes), the four
    /// bytes in file order, as `mesh::Mesh::colors_argb`; empty without one.
    pub colors_argb: Vec<[u8; 4]>,
    /// A three-component `ST` stream (`float3`), which `fe3d_genericGMPD` binds as `TEXCOORD1`: the
    /// per-vertex glow falloff vector (docs/RACE_HUD.md §6.7); empty without one.
    pub texcoord1: Vec<[f32; 3]>,
    pub indices: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct Render {
    pub mesh: Mesh,
    /// Index into [`Scene::materials`].
    pub material: usize,
}

/// A scene node; `local` is the saved row-vector matrix (translation in
/// elements 12..15).
#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub parent: Option<usize>,
    pub local: [f32; 16],
    /// Local bounds (min xyz, max xyz).
    pub bounds: [f32; 6],
    pub render: Option<Render>,
    /// The text layout of a front-end `text=` node (its `USERDATA` object).
    pub text: Option<TextLayout>,
}

/// A front-end text node's layout (`FETEXTLAYOUT`, docs/RACE_HUD.md §6.7). The
/// enums as the original's style parsers number them [D 0x47A4F0, 0x47A5B0,
/// 0x47A660, 0x47A800].
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    /// A font of `frontend/fonts/font_list.xml`.
    pub font: String,
    pub height: f32,
    pub depth: f32,
    /// 0 left, 1 right, 2 centre.
    pub h_align: u32,
    /// 0 top, 1 bottom, 2 centre.
    pub v_align: u32,
    /// 0 none, 1 wordwrap, 2 clampwidth, 3 clampuniform, 4 wordwrapup.
    pub wrapping: u32,
    pub line_spacing: f32,
    pub tracking: f32,
    /// 0 as written, 1 lower, 2 upper.
    pub case: u32,
}

impl Node {
    /// The id without the `!n` suffix the exporter adds to repeated names.
    pub fn name(&self) -> &str {
        self.id.split('!').next().unwrap_or(&self.id)
    }
}

/// A Bezier key: value and the in/out control points (value, time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub time: f32,
    pub value: f32,
    pub in_value: f32,
    pub in_time: f32,
    pub out_value: f32,
    pub out_time: f32,
}

/// One animated component.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve(pub Vec<Key>);

impl Curve {
    /// The value at `t`: held before the first and after the last key, a
    /// cubic Bezier through the control points in between (`interpMode` 3).
    pub fn sample(&self, t: f32) -> f32 {
        let keys = &self.0;
        let Some(first) = keys.first() else {
            return 0.;
        };
        if t <= first.time {
            return first.value;
        }
        let last = keys.last().unwrap();
        if t >= last.time {
            return last.value;
        }
        let i = keys.partition_point(|k| k.time <= t) - 1;
        let (a, b) = (keys[i], keys[i + 1]);
        let x = [a.time, a.out_time, b.in_time, b.time];
        let y = [a.value, a.out_value, b.in_value, b.value];
        let bez = |p: [f32; 4], u: f32| {
            let v = 1. - u;
            v * v * v * p[0] + 3. * v * v * u * p[1] + 3. * v * u * u * p[2] + u * u * u * p[3]
        };
        // x(u) rises monotonically for the exporter's control times; bisect.
        let (mut lo, mut hi) = (0f32, 1f32);
        for _ in 0..32 {
            let mid = (lo + hi) / 2.;
            if bez(x, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bez(y, (lo + hi) / 2.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Semantic {
    Translation,
    Rotation,
    Scale,
    Parameter,
    /// A camera's field of view (front-end cameras).
    Fov,
    /// A camera's look-at target position (front-end cameras; the channel's
    /// target names the camera and its `#target=` node).
    LookAt,
}

/// A channel: its target (node id, or `material#parameter`) and components
/// (1, 3 for XYZ groups, 4 for colours).
#[derive(Clone, Debug)]
pub struct Channel {
    pub target: String,
    pub semantic: Semantic,
    pub components: Vec<Curve>,
}

/// A named time range of an animation (`NETIMERANGE`); `end` 0 means the
/// range runs to the end of the animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub name: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug)]
pub struct Animation {
    pub id: String,
    pub ranges: Vec<Range>,
    pub channels: Vec<Channel>,
    /// Channels whose curves live in another package (`file.pssg#id`): every
    /// cross-file reference of the front-end packages is a material channel of
    /// feNonPersistentDatabase that points into fePersistentDatabase [V].
    pub external: Vec<ExternalChannel>,
    /// The front-end events of its `FEANIMDATA` (`USERDATA` object), in
    /// chain order: its own first, then the shared tail many animations end
    /// in; [`Animation::event`] takes the first of a name, as the original's
    /// lookup by nickname (0x478990) [D]. Empty for other animations.
    pub events: Vec<Event>,
    /// The `FEANIMDATA` `defaultFrame` (0 when absent).
    pub default_frame: f32,
}

/// One step of a front-end event (FEEVENTGOTO 0x4BA0E0, FEEVENTPLAYTO
/// 0x4BA150, FEEVENTTRIGGER 0x4BA070) [D].
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Jump to the frame.
    Goto(f32),
    /// Play to the frame.
    PlayTo(f32),
    /// Fire the named trigger (`complete`, `parameters` …).
    Trigger(String),
}

/// A named front-end event (`FEEVENT`, reader 0x4B4FE0): its steps run in
/// sequence over `duration` seconds, eased by the Hermite curve of its
/// tangents (docs/RACE_HUD.md section 6.7) [D]. Absent attributes read 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    /// `durationOverride`: above 0 the event's real length; 0 instant; below
    /// 0 the natural length (one frame unit per second) [I].
    pub duration: f32,
    /// `durationIntan`, `durationOuttan`.
    pub tangents: [f32; 2],
    pub steps: Vec<Step>,
}

impl Event {
    /// The frames its PLAYTO steps cover from `from` (0x4855F0) [D].
    pub fn length(&self, from: f32) -> f32 {
        let mut at = from;
        let mut length = 0.;
        for step in &self.steps {
            match *step {
                Step::Goto(f) => at = f,
                Step::PlayTo(f) => {
                    length += (f - at).abs();
                    at = f;
                }
                Step::Trigger(_) => {}
            }
        }
        length
    }

    /// The real length in seconds of the event started at frame `from`.
    pub fn seconds(&self, from: f32) -> f32 {
        if self.duration > 0. {
            self.duration
        } else if self.duration < 0. {
            self.length(from)
        } else {
            0.
        }
    }

    /// The eased share of the event's frames played after the share `u` of
    /// its time: h(u) = (a+b-2)u^3 + (3-2a-b)u^2 + a u, a and b its in and
    /// out tangents [I: formula; tangents D].
    pub fn ease(&self, u: f32) -> f32 {
        let u = u.clamp(0., 1.);
        let [a, b] = self.tangents;
        ((a + b - 2.) * u + (3. - 2. * a - b)) * u * u + a * u
    }

    /// Where the event started at frame `from` stands `t` seconds in: the
    /// animation frame, the triggers reached so far, and whether it ended
    /// (advance 0x485790: the eased budget runs the steps in order) [D/I].
    pub fn at(&self, from: f32, t: f32) -> (f32, Vec<&str>, bool) {
        let seconds = self.seconds(from);
        let u = if seconds > 0. { t / seconds } else { 1. };
        let mut budget = self.length(from) * self.ease(u);
        let mut at = from;
        let mut fired = Vec::new();
        for step in &self.steps {
            match step {
                Step::Goto(f) => at = *f,
                Step::PlayTo(f) => {
                    let span = (f - at).abs();
                    if budget < span && u < 1. {
                        return (at + budget * (f - at).signum(), fired, false);
                    }
                    budget -= span;
                    at = *f;
                }
                Step::Trigger(name) => fired.push(name.as_str()),
            }
        }
        (at, fired, u >= 1.)
    }
}

/// A channel reference into another package, kept unresolved.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalChannel {
    pub target: String,
    pub semantic: Semantic,
    /// The package file name, e.g. `fePersistentDatabase.pssg`.
    pub package: String,
    /// The channel id inside that package.
    pub channel: String,
}

impl Animation {
    /// The node or object the animation belongs to (`Anim_<name>`).
    pub fn owner(&self) -> &str {
        self.id.strip_prefix("Anim_").unwrap_or(&self.id)
    }
    pub fn range(&self, name: &str) -> Option<&Range> {
        self.ranges.iter().find(|r| r.name == name)
    }
    /// The first front-end event of this name.
    pub fn event(&self, name: &str) -> Option<&Event> {
        self.events.iter().find(|e| e.name == name)
    }
    /// The last key time of any channel.
    pub fn duration(&self) -> f32 {
        self.channels
            .iter()
            .flat_map(|c| &c.components)
            .filter_map(|c| c.0.last().map(|k| k.time))
            .fold(0., f32::max)
    }
}

/// `CAMERANODE` values.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// Its node in [`Scene::nodes`].
    pub node: usize,
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
    /// World matrix (row-vector convention).
    pub world: [f32; 16],
}

/// A `CUBEMAPTEXTURE` (DXT1 faces, no mips) in the order +X, -X, +Y, -Y,
/// +Z, -Z (`Raw` is the +X face).
pub struct Cubemap<'a> {
    pub id: String,
    pub size: u32,
    pub faces: [&'a [u8]; 6],
}

pub struct Scene<'a> {
    pub textures: Vec<texture::Texture<'a>>,
    /// Each texture's (`wrapS`, `wrapT`) addressing, in `textures` order.
    pub wraps: Vec<[texture::Wrap; 2]>,
    pub cubemaps: Vec<Cubemap<'a>>,
    pub materials: Vec<Material>,
    pub nodes: Vec<Node>,
    /// The last perspective camera (the OSD scene has one).
    pub camera: Option<Camera>,
    /// Every perspective camera, in file order (a front-end package has
    /// many: `camera=load_cam`, `camera=zone_03` …).
    pub cameras: Vec<Camera>,
    pub animations: Vec<Animation>,
}

impl Scene<'_> {
    pub fn node(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
    pub fn material(&self, id: &str) -> Option<usize> {
        self.materials.iter().position(|m| m.id == id)
    }
    /// The world matrix of a node from the saved transforms.
    pub fn world(&self, node: usize) -> [f32; 16] {
        let n = &self.nodes[node];
        match n.parent {
            Some(p) => crate::scene::compose(&n.local, &self.world(p)),
            None => n.local,
        }
    }
}

fn text(tree: &Tree<'_>, node: usize, name: &[u8]) -> Result<String> {
    Ok(String::from_utf8_lossy(tree.string(node, name)?).into_owned())
}

fn reference(tree: &Tree<'_>, node: usize, name: &[u8]) -> Result<String> {
    let s = text(tree, node, name)?;
    match s.strip_prefix('#') {
        Some(r) => Ok(r.to_owned()),
        None => fail(tree.nodes[node].offset, "expected local reference"),
    }
}

fn float(tree: &Tree<'_>, node: usize, name: &[u8]) -> Result<f32> {
    Ok(f32::from_bits(tree.integer(node, name)?))
}

/// A four-byte metric saved either as a signed integer or as a float: small
/// integers are read as integers, anything else as a float bit pattern.
fn number(tree: &Tree<'_>, node: usize, name: &[u8]) -> Result<f32> {
    let bits = tree.integer(node, name)?;
    let int = bits as i32;
    Ok(if (-1_000_000..1_000_000).contains(&int) { int as f32 } else { f32::from_bits(bits) })
}

fn children<'t>(tree: &'t Tree<'_>, node: usize, name: &'t [u8]) -> impl Iterator<Item = usize> + 't {
    tree.nodes[node]
        .children
        .iter()
        .copied()
        .filter(move |&c| tree.name(c) == name)
}

fn floats_be(data: &[u8]) -> Vec<f32> {
    data.as_chunks::<4>().0.iter().map(|c| f32::from_be_bytes(*c)).collect()
}

/// Shader instances with their parameters named from the shader group.
fn materials(tree: &Tree<'_>) -> Result<Vec<Material>> {
    let mut groups = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) == b"SHADERGROUP" {
            let names = children(tree, i, b"SHADERINPUTDEFINITION")
                .map(|d| text(tree, d, b"name"))
                .collect::<Result<Vec<_>>>()?;
            groups.insert(text(tree, i, b"id")?, names);
        }
    }
    let mut out = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"SHADERINSTANCE" {
            continue;
        }
        let effect = reference(tree, i, b"shaderGroup")?;
        let names = groups.get(&effect);
        let mut params = Vec::new();
        for input in children(tree, i, b"SHADERINPUT") {
            let id = tree.integer(input, b"parameterID")? as usize;
            let name = names
                .and_then(|n| n.get(id))
                .cloned()
                .unwrap_or_else(|| format!("#{id}"));
            let param = match tree.string(input, b"type")? {
                b"texture" => Param::Texture(reference(tree, input, b"texture")?),
                _ => Param::Floats(floats_be(tree.nodes[input].data.unwrap_or_default())),
            };
            params.push((name, param));
        }
        out.push(Material {
            id: text(tree, i, b"id")?,
            effect,
            params,
        });
    }
    Ok(out)
}

/// Vertex, normal and ST streams of every `RENDERDATASOURCE`, by id.
fn sources(tree: &Tree<'_>) -> Result<BTreeMap<String, Mesh>> {
    let mut blocks = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) == b"DATABLOCK" {
            blocks.insert(text(tree, i, b"id")?, i);
        }
    }
    let mut out = BTreeMap::new();
    for source in 0..tree.nodes.len() {
        if tree.name(source) != b"RENDERDATASOURCE" {
            continue;
        }
        let mut mesh = Mesh::default();
        for stream in children(tree, source, b"RENDERSTREAM") {
            let Some(&block) = blocks.get(&reference(tree, stream, b"dataBlock")?) else {
                return fail(tree.nodes[stream].offset, "unresolved data block");
            };
            let sub = tree.integer(stream, b"subStream")? as usize;
            let Some(desc) = children(tree, block, b"DATABLOCKSTREAM").nth(sub) else {
                return fail(tree.nodes[stream].offset, "substream out of range");
            };
            let Some(data) = children(tree, block, b"DATABLOCKDATA")
                .next()
                .and_then(|d| tree.nodes[d].data)
            else {
                return fail(tree.nodes[block].offset, "data block without data");
            };
            let count = tree.integer(block, b"elementCount")? as usize;
            let offset = tree.integer(desc, b"offset")? as usize;
            let stride = tree.integer(desc, b"stride")? as usize;
            let format = tree.string(desc, b"dataType")?;
            let width = match format {
                b"float2" => 8,
                b"float3" => 12,
                b"float4" => 16,
                b"half2" => 4,
                b"half4" => 8,
                // Vertex colours (front-end scenes).
                b"uint_color_argb" => 4,
                _ => return fail(tree.nodes[desc].offset, "unsupported OSD stream format"),
            };
            if count == 0 || stride < offset + width || (count - 1) * stride + offset + width > data.len() {
                return fail(tree.nodes[desc].offset, "OSD stream exceeds its data block");
            }
            let element = |i: usize| -> Vec<f32> {
                let at = i * stride + offset;
                let raw = &data[at..at + width];
                match format {
                    b"half2" | b"half4" => raw
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| half_to_f32(u16::from_be_bytes(*c)))
                        .collect(),
                    _ => floats_be(raw),
                }
            };
            match tree.string(desc, b"renderType")? {
                b"Vertex" => mesh.positions = (0..count).map(|i| { let v = element(i); [v[0], v[1], v[2]] }).collect(),
                b"Normal" => mesh.normals = (0..count).map(|i| { let v = element(i); [v[0], v[1], v[2]] }).collect(),
                b"ST" if format == b"float3" && mesh.texcoord1.is_empty() => {
                    mesh.texcoord1 = (0..count).map(|i| { let v = element(i); [v[0], v[1], v[2]] }).collect();
                    // The first ST stream still fills `uvs`, as before.
                    if mesh.uvs.is_empty() {
                        mesh.uvs = mesh.texcoord1.iter().map(|v| [v[0], v[1]]).collect();
                    }
                }
                b"ST" if mesh.uvs.is_empty() => mesh.uvs = (0..count).map(|i| { let v = element(i); [v[0], v[1]] }).collect(),
                b"Color" if format == b"uint_color_argb" => {
                    if !mesh.colors_argb.is_empty() {
                        return fail(tree.nodes[stream].offset, "duplicate OSD colour stream");
                    }
                    mesh.colors_argb = crate::mesh::color_words(data, count, offset, stride)?;
                }
                _ => {}
            }
        }
        let Some(index) = children(tree, source, b"RENDERINDEXSOURCE").next() else {
            return fail(tree.nodes[source].offset, "render source without indices");
        };
        let wide = match tree.string(index, b"format")? {
            b"ushort" => false,
            // One front-end mesh stores 32-bit indices.
            b"uint" => true,
            _ => return fail(tree.nodes[index].offset, "unsupported OSD index source"),
        };
        if tree.string(index, b"primitive")? != b"triangles" {
            return fail(tree.nodes[index].offset, "unsupported OSD index source");
        }
        let data = children(tree, index, b"INDEXSOURCEDATA")
            .next()
            .and_then(|d| tree.nodes[d].data)
            .unwrap_or_default();
        mesh.indices = if wide {
            let wide: Vec<u32> = data.as_chunks::<4>().0.iter().map(|c| u32::from_be_bytes(*c)).collect();
            match wide.iter().map(|&i| u16::try_from(i)).collect::<std::result::Result<Vec<u16>, _>>() {
                Ok(indices) => indices,
                Err(_) => return fail(tree.nodes[index].offset, "OSD index beyond 16 bits"),
            }
        } else {
            data.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect()
        };
        let n = mesh.positions.len();
        if mesh.indices.iter().any(|&i| usize::from(i) >= n)
            || (!mesh.uvs.is_empty() && mesh.uvs.len() != n)
            || (!mesh.normals.is_empty() && mesh.normals.len() != n)
            || (!mesh.colors_argb.is_empty() && mesh.colors_argb.len() != n)
        {
            return fail(tree.nodes[source].offset, "OSD mesh streams disagree");
        }
        out.insert(text(tree, source, b"id")?, mesh);
    }
    Ok(out)
}

fn matrix_and_bounds(tree: &Tree<'_>, node: usize) -> ([f32; 16], [f32; 6]) {
    let mut local = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let mut bounds = [0.; 6];
    if let Some(d) = children(tree, node, b"TRANSFORM").next().and_then(|t| tree.nodes[t].data)
        && d.len() >= 64
    {
        local.copy_from_slice(&floats_be(&d[..64]));
    }
    if let Some(d) = children(tree, node, b"BOUNDINGBOX").next().and_then(|t| tree.nodes[t].data)
        && d.len() >= 24
    {
        bounds.copy_from_slice(&floats_be(&d[..24]));
    }
    (local, bounds)
}

fn keys(tree: &Tree<'_>, blocks: &BTreeMap<String, usize>, times: &str, values: &str, width: usize) -> Result<Vec<Curve>> {
    let data = |id: &str| -> Result<(Vec<f32>, usize)> {
        let Some(&b) = blocks.get(id) else {
            return fail(0, "unresolved animation key block");
        };
        let count = tree.integer(b, b"keyCount")? as usize;
        let d = children(tree, b, b"NEANIMKEYS")
            .next()
            .and_then(|k| tree.nodes[k].data)
            .unwrap_or_default();
        Ok((floats_be(d), count))
    };
    let (t, n) = data(times)?;
    let (v, m) = data(values)?;
    if t.len() != n || m != n || v.len() != n * 5 * width {
        return fail(0, "animation key block sizes disagree");
    }
    Ok((0..width)
        .map(|c| {
            Curve(
                (0..n)
                    .map(|k| {
                        let e = &v[(k * width + c) * 5..][..5];
                        Key {
                            time: t[k],
                            value: e[0],
                            in_value: e[1],
                            in_time: e[2],
                            out_value: e[3],
                            out_time: e[4],
                        }
                    })
                    .collect(),
            )
        })
        .collect())
}

/// Every `NEANIMATION` of a package with its channels and named ranges (also
/// the front-end scenes, docs/SCREEN_FLOW.md).
pub fn animations(tree: &Tree<'_>) -> Result<Vec<Animation>> {
    let mut blocks = BTreeMap::new();
    let mut channels = BTreeMap::new();
    let mut vcrs = BTreeMap::new();
    let mut fe = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        match tree.name(i) {
            b"NEANIMKEYDATABLOCK" => {
                blocks.insert(text(tree, i, b"id")?, i);
            }
            b"NEANIMCHANNEL_BEZIERFLOAT" | b"NEANIMCHANNEL_BEZIERFLOAT4" | b"NEANIMCHANNEL_GROUPXYZ" => {
                channels.insert(text(tree, i, b"id")?, i);
            }
            b"FEANIMDATA" | b"FEEVENT" | b"FEEVENTGOTO" | b"FEEVENTPLAYTO" | b"FEPLAYTOTRIGGERS" | b"FEEVENTTRIGGER" => {
                if let Some(id) = optional_text(tree, i, b"id") {
                    fe.insert(id, i);
                }
            }
            b"NETIMERANGELIST" => {
                let ranges = children(tree, i, b"NETIMERANGE")
                    .map(|r| {
                        Ok(Range {
                            name: text(tree, r, b"name")?,
                            start: float(tree, r, b"start")?,
                            end: float(tree, r, b"end")?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                vcrs.insert(text(tree, i, b"id")?, ranges);
            }
            _ => {}
        }
    }
    let curves = |id: &str| -> Result<Vec<Curve>> {
        let Some(&c) = channels.get(id) else {
            return fail(0, "unresolved animation channel");
        };
        match tree.name(c) {
            b"NEANIMCHANNEL_GROUPXYZ" => {
                let mut out = Vec::new();
                for child in children(tree, c, b"NEANIMCHILDCHANNELREF") {
                    let sub = reference(tree, child, b"channel")?;
                    let Some(&s) = channels.get(&sub) else {
                        return fail(tree.nodes[child].offset, "unresolved child channel");
                    };
                    out.extend(keys(tree, &blocks, &reference(tree, s, b"timeBlock")?, &reference(tree, s, b"valueBlock")?, 1)?);
                }
                Ok(out)
            }
            name => {
                let width = if name == b"NEANIMCHANNEL_BEZIERFLOAT4" { 4 } else { 1 };
                keys(tree, &blocks, &reference(tree, c, b"timeBlock")?, &reference(tree, c, b"valueBlock")?, width)
            }
        }
    };
    let mut out = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"NEANIMATION" {
            continue;
        }
        let object = match children(tree, i, b"USERDATA").next() {
            Some(u) => Some(reference(tree, u, b"object")?),
            None => None,
        };
        let ranges = object.as_ref().and_then(|o| vcrs.get(o)).cloned().unwrap_or_default();
        let data = object.as_ref().and_then(|o| fe.get(o)).copied().filter(|&d| tree.name(d) == b"FEANIMDATA");
        let events = match data {
            Some(d) => fe_events(tree, &fe, d),
            None => Vec::new(),
        };
        let default_frame = data.map_or(0., |d| optional_float(tree, d, b"defaultFrame"));
        let mut list = Vec::new();
        let mut external = Vec::new();
        for r in children(tree, i, b"NECHANNELREF") {
            let semantic = match tree.string(r, b"semantic")? {
                b"translation" => Semantic::Translation,
                b"rotation_euler" => Semantic::Rotation,
                b"scale" => Semantic::Scale,
                b"parameter" => Semantic::Parameter,
                b"fov" => Semantic::Fov,
                b"lookAt" => Semantic::LookAt,
                _ => return fail(tree.nodes[r].offset, "unknown animation semantic"),
            };
            let target = text(tree, r, b"targetName")?;
            let channel = text(tree, r, b"channel")?;
            match channel.split_once('#') {
                Some((package, id)) if !package.is_empty() => external.push(ExternalChannel {
                    target,
                    semantic,
                    package: package.to_owned(),
                    channel: id.to_owned(),
                }),
                _ => list.push(Channel { target, semantic, components: curves(&reference(tree, r, b"channel")?)? }),
            }
        }
        out.push(Animation {
            id: text(tree, i, b"id")?,
            ranges,
            channels: list,
            external,
            events,
            default_frame,
        });
    }
    Ok(out)
}

/// A string attribute, `None` when absent or empty.
fn optional_text(tree: &Tree<'_>, node: usize, name: &[u8]) -> Option<String> {
    tree.string(node, name).ok().filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned())
}

/// A float attribute; 0 when absent or empty, as the original's event
/// readers leave it [D].
fn optional_float(tree: &Tree<'_>, node: usize, name: &[u8]) -> f32 {
    tree.integer(node, name).map_or(0., f32::from_bits)
}

/// The nodes of a `firstchild` / `nextevent` chain, each once.
fn fe_chain(tree: &Tree<'_>, fe: &BTreeMap<String, usize>, first: Option<String>) -> Vec<usize> {
    let mut out = Vec::new();
    let mut next = first;
    while let Some(id) = next {
        let Some(&n) = fe.get(id.strip_prefix('#').unwrap_or(&id)) else {
            break;
        };
        if out.contains(&n) {
            break;
        }
        out.push(n);
        next = optional_text(tree, n, b"nextevent");
    }
    out
}

/// The `FEEVENT`s of a `FEANIMDATA` with their steps.
fn fe_events(tree: &Tree<'_>, fe: &BTreeMap<String, usize>, data: usize) -> Vec<Event> {
    fe_chain(tree, fe, optional_text(tree, data, b"firstchild"))
        .into_iter()
        .filter(|&e| tree.name(e) == b"FEEVENT")
        .map(|e| {
            let children = fe_chain(tree, fe, optional_text(tree, e, b"firstchild"));
            // An instant wrapper with a single timed play step and otherwise
            // instantaneous commands can use the child's clock for the whole
            // event. Composed timelines need a separate clock per step.
            let timed = single_timed_play(tree, e, &children);
            let clock = timed.unwrap_or(e);
            let steps = children
                .into_iter()
                .filter_map(|c| {
                    let frame = optional_float(tree, c, b"frame");
                    match tree.name(c) {
                        b"FEEVENTGOTO" => Some(Step::Goto(frame)),
                        b"FEEVENTPLAYTO" => Some(Step::PlayTo(frame)),
                        b"FEPLAYTOTRIGGERS" if timed == Some(c) => Some(Step::PlayTo(frame)),
                        b"FEEVENTTRIGGER" => Some(Step::Trigger(optional_text(tree, c, b"nickname").unwrap_or_default())),
                        _ => None,
                    }
                })
                .collect();
            Event {
                name: optional_text(tree, e, b"nickname").unwrap_or_default(),
                duration: optional_float(tree, clock, b"durationOverride"),
                tangents: [optional_float(tree, clock, b"durationIntan"), optional_float(tree, clock, b"durationOuttan")],
                steps,
            }
        })
        .collect()
}

fn single_timed_play(tree: &Tree<'_>, event: usize, children: &[usize]) -> Option<usize> {
    if optional_float(tree, event, b"durationOverride") != 0. {
        return None;
    }
    let mut timed = None;
    for &child in children {
        match tree.name(child) {
            b"FEEVENTGOTO" | b"FEEVENTTRIGGER" if optional_float(tree, child, b"durationOverride") == 0. => {}
            b"FEPLAYTOTRIGGERS" if timed.is_none() && optional_float(tree, child, b"durationOverride") > 0. => {
                timed = Some(child);
            }
            _ => return None,
        }
    }
    timed
}

/// Every `CUBEMAPTEXTURE` of a package, in file order (an OSD scene's
/// environment pair, or a front-end bundle's `reflection_load.dds`).
pub fn read_cubemaps<'a>(tree: &Tree<'a>) -> Result<Vec<Cubemap<'a>>> {
    let mut cubemaps = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"CUBEMAPTEXTURE" {
            continue;
        }
        let size = tree.integer(i, b"width")?;
        if tree.string(i, b"texelFormat")? != b"dxt1" || tree.integer(i, b"height")? != size || size % 4 != 0 {
            return fail(tree.nodes[i].offset, "unsupported OSD cubemap");
        }
        let mut faces: [&[u8]; 6] = [&[]; 6];
        for block in children(tree, i, b"TEXTUREIMAGEBLOCK") {
            let face = match tree.string(block, b"typename")? {
                b"Raw" => 0,
                b"RawNegativeX" => 1,
                b"RawPositiveY" => 2,
                b"RawNegativeY" => 3,
                b"RawPositiveZ" => 4,
                b"RawNegativeZ" => 5,
                _ => return fail(tree.nodes[block].offset, "unknown cubemap face"),
            };
            let data = children(tree, block, b"TEXTUREIMAGEBLOCKDATA")
                .next()
                .and_then(|d| tree.nodes[d].data)
                .unwrap_or_default();
            if data.len() != (size as usize / 4).pow(2) * 8 {
                return fail(tree.nodes[block].offset, "cubemap face size mismatch");
            }
            faces[face] = data;
        }
        if faces.iter().any(|f| f.is_empty()) {
            return fail(tree.nodes[i].offset, "cubemap face missing");
        }
        cubemaps.push(Cubemap {
            id: text(tree, i, b"id")?,
            size,
            faces,
        });
    }
    Ok(cubemaps)
}

/// The whole OSD scene package.
pub fn read_scene<'a>(tree: &Tree<'a>) -> Result<Scene<'a>> {
    let materials = materials(tree)?;
    let sources = sources(tree)?;
    let material_index: BTreeMap<&str, usize> = materials
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id.as_str(), i))
        .collect();
    let mut layouts = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) == b"FETEXTLAYOUT" {
            let int = |k: &[u8]| tree.integer(i, k);
            let layout = TextLayout {
                font: text(tree, i, b"fontName")?,
                height: float(tree, i, b"height")?,
                depth: float(tree, i, b"depth")?,
                h_align: int(b"hAlign")?,
                v_align: int(b"vAlign")?,
                wrapping: int(b"wrapping")?,
                line_spacing: float(tree, i, b"linespacing")?,
                tracking: float(tree, i, b"tracking")?,
                case: int(b"case")?,
            };
            layouts.insert(text(tree, i, b"id")?, layout);
        }
    }
    let mut nodes: Vec<Node> = Vec::new();
    let mut cameras = Vec::new();
    let mut index_of = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        let kind = tree.name(i);
        if !matches!(kind, b"ROOTNODE" | b"NODE" | b"VISIBLERENDERNODE" | b"RENDERNODE" | b"CAMERANODE") {
            continue;
        }
        let parent = tree.nodes[i].parent.and_then(|p| index_of.get(&p).copied());
        let (local, bounds) = matrix_and_bounds(tree, i);
        let mut render = None;
        if let Some(instance) = children(tree, i, b"RENDERSTREAMINSTANCE").next() {
            let source = reference(tree, instance, b"indices")?;
            let shader = reference(tree, instance, b"shader")?;
            if let (Some(mesh), Some(&material)) = (sources.get(&source), material_index.get(shader.as_str())) {
                render = Some(Render {
                    mesh: mesh.clone(),
                    material,
                });
            }
        }
        let text_layout = match children(tree, i, b"USERDATA").next() {
            Some(u) if tree.attribute(u, b"object").is_ok() => layouts.get(&reference(tree, u, b"object")?).cloned(),
            _ => None,
        };
        index_of.insert(i, nodes.len());
        nodes.push(Node {
            id: text(tree, i, b"id")?,
            parent,
            local,
            bounds,
            render,
            text: text_layout,
        });
        // Orthographic cameras (front-end overlays) have no FOV.
        if kind == b"CAMERANODE" && tree.attribute(i, b"FOV").is_ok() {
            cameras.push((
                nodes.len() - 1,
                float(tree, i, b"FOV")?,
                float(tree, i, b"nearPlane")?,
                float(tree, i, b"farPlane")?,
            ));
        }
    }
    let ids: Vec<&[u8]> = (0..tree.nodes.len())
        .filter(|&i| tree.name(i) == b"TEXTURE")
        .map(|i| tree.string(i, b"id"))
        .collect::<Result<_>>()?;
    let cubemaps = read_cubemaps(tree)?;
    let textures = texture::read_named(tree, &ids)?;
    let wraps = textures.iter().map(|t| texture::wrap(tree, t.id)).collect::<Result<_>>()?;
    let mut scene = Scene {
        textures,
        wraps,
        cubemaps,
        materials,
        nodes,
        camera: None,
        cameras: Vec::new(),
        animations: animations(tree)?,
    };
    scene.cameras = cameras
        .into_iter()
        .map(|(node, fov_degrees, near, far)| Camera {
            node,
            fov_degrees,
            near,
            far,
            world: scene.world(node),
        })
        .collect();
    scene.camera = scene.cameras.last().cloned();
    Ok(scene)
}

/// One glyph of an OSD font. The mesh's origin is the top-left corner of the
/// glyph's physical box (+y up); metrics are in em (`NEGLYPHMETRICS` divided
/// by the font's `scale`).
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub code: u32,
    pub mesh: Mesh,
    /// Local bounds (min xyz, max xyz).
    pub bounds: [f32; 6],
    pub advance: f32,
    /// Left edge of the physical box right of the pen.
    pub bearing_x: f32,
    /// Top of the physical box above the baseline.
    pub bearing_y: f32,
    /// Advance change before the listed following character.
    pub kerning: Vec<(u32, f32)>,
}

/// A `modelMetrics` font (`NEFONTMETRICS`, em units).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    pub ascender: f32,
    pub descender: f32,
    pub glyphs: Vec<Glyph>,
}

/// A font package: one render node per character code with its metrics.
pub fn read_font(tree: &Tree<'_>) -> Result<Font> {
    let sources = sources(tree)?;
    let mut metrics = BTreeMap::new();
    let mut kerning = BTreeMap::new();
    let mut font = Font::default();
    let mut scale = 1000f32;
    for i in 0..tree.nodes.len() {
        match tree.name(i) {
            b"NEFONTMETRICS" => {
                scale = number(tree, i, b"scale")?.max(1.);
                font.ascender = number(tree, i, b"ascender")?;
                font.descender = number(tree, i, b"descender")?;
            }
            b"NEGLYPHMETRICS" => {
                let code = number(tree, i, b"codePoint")? as u32;
                let kern = reference(tree, i, b"kerningData").ok();
                metrics.insert(
                    code,
                    (
                        number(tree, i, b"advanceWidth")?,
                        number(tree, i, b"horizontalBearing")?,
                        number(tree, i, b"verticalBearing")?,
                        kern,
                    ),
                );
            }
            b"NEGLYPHKERN" => {
                let pairs = children(tree, i, b"NEKERNINGOFFSET")
                    .map(|k| Ok((number(tree, k, b"codePoint")? as u32, number(tree, k, b"kerningOffset")?)))
                    .collect::<Result<Vec<_>>>()?;
                kerning.insert(text(tree, i, b"id")?, pairs);
            }
            _ => {}
        }
    }
    font.ascender /= scale;
    font.descender /= scale;
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"RENDERNODE" {
            continue;
        }
        let Ok(code) = text(tree, i, b"id")?.parse::<u32>() else {
            continue;
        };
        let (_, bounds) = matrix_and_bounds(tree, i);
        let Some(instance) = children(tree, i, b"RENDERSTREAMINSTANCE").next() else {
            continue;
        };
        let Some(mesh) = sources.get(&reference(tree, instance, b"indices")?) else {
            continue;
        };
        let (advance, bx, by, kern) = metrics.get(&code).cloned().unwrap_or((bounds[3] * scale, 0., 0., None));
        font.glyphs.push(Glyph {
            code,
            mesh: mesh.clone(),
            bounds,
            advance: advance / scale,
            bearing_x: bx / scale,
            bearing_y: by / scale,
            kerning: kern
                .and_then(|k| kerning.get(&k))
                .map(|p| p.iter().map(|&(c, o)| (c, o / scale)).collect())
                .unwrap_or_default(),
        });
    }
    Ok(font)
}

/// `rd4text` nodes of `Osd/sceneconfig.xml`: node name -> font `parameter`
/// (an index into `Osd/fontDescriptions.xml`). A name used twice keeps its
/// first parameter; the file never gives one name two fonts.
pub fn text_fonts(xml: &[u8]) -> Result<BTreeMap<String, u32>> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_reader(xml);
    let mut stack: Vec<String> = Vec::new();
    let mut out = BTreeMap::new();
    let bad = |reader: &Reader<&[u8]>| crate::Error {
        offset: reader.buffer_position() as usize,
        message: "invalid OSD scene configuration",
    };
    loop {
        let event = reader.read_event().map_err(|_| bad(&reader))?;
        let attrs = |e: &quick_xml::events::BytesStart<'_>| -> Vec<(Vec<u8>, String)> {
            e.attributes()
                .flatten()
                .map(|a| (a.key.as_ref().to_vec(), String::from_utf8_lossy(&a.value).into_owned()))
                .collect()
        };
        match event {
            Event::Start(e) if e.name().as_ref() == b"node" => {
                let name = attrs(&e).into_iter().find(|(k, _)| k == b"name").map(|(_, v)| v).unwrap_or_default();
                stack.push(name);
            }
            Event::End(e) if e.name().as_ref() == b"node" => {
                stack.pop();
            }
            Event::Empty(e) if e.name().as_ref() == b"attach" => {
                let a = attrs(&e);
                let get = |key: &[u8]| a.iter().find(|(k, _)| k == key).map(|(_, v)| v.trim().to_owned());
                if get(b"type").as_deref() == Some("rd4text")
                    && let (Some(node), Some(p)) = (stack.last(), get(b"parameter"))
                {
                    let p = p.parse().map_err(|_| bad(&reader))?;
                    out.entry(node.clone()).or_insert(p);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(time: f32, value: f32) -> Key {
        Key {
            time,
            value,
            in_value: value,
            in_time: time,
            out_value: value,
            out_time: time,
        }
    }

    #[test]
    fn curves_hold_outside_and_interpolate_inside() {
        // anim_right X of dial2: four keys of the aspect-ratio layout.
        let c = Curve(vec![
            Key { time: 0.6667, value: 0., in_value: 0., in_time: 0.6667, out_value: -17.61, out_time: 0.7778 },
            Key { time: 1., value: -52.82, in_value: -35.22, in_time: 0.8889, out_value: -80.09, out_time: 1.111 },
        ]);
        assert_eq!(c.sample(0.), 0.);
        assert_eq!(c.sample(2.), -52.82);
        let mid = c.sample(0.8333);
        assert!((mid - -26.4).abs() < 0.5, "{mid}");
        // Flat control points give a step held between keys.
        let s = Curve(vec![key(0., 0.), key(0.5, 0.), key(0.5001, 0.25), key(1., 0.25)]);
        assert_eq!(s.sample(0.25), 0.);
        assert!((s.sample(0.75) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn events_play_their_steps_eased() {
        // The leaderboard slide's `enter` (Anim!2 of fePersistentDatabase).
        let enter = Event {
            name: "enter".into(),
            duration: 0.4,
            tangents: [1., 0.],
            steps: vec![
                Step::Trigger("parameters".into()),
                Step::Goto(0.),
                Step::PlayTo(0.8333),
                Step::Trigger("complete".into()),
                Step::PlayTo(1.),
            ],
        };
        assert!((enter.length(2.) - 1.).abs() < 1e-6);
        let (frame, fired, ended) = enter.at(2., 0.);
        assert_eq!((frame, fired, ended), (0., vec!["parameters"], false));
        let (frame, fired, ended) = enter.at(2., 0.4);
        assert!((frame - 1.).abs() < 1e-6);
        assert_eq!((fired, ended), (vec!["parameters", "complete"], true));
        // In tangent 1, out 0: starts at full speed and eases out.
        let (half, _, _) = enter.at(2., 0.2);
        assert!((half - 0.625).abs() < 1e-6, "{half}");
        // Below 0 the event runs its natural length; 0 is instant.
        let natural = Event { duration: -1., ..enter.clone() };
        assert!((natural.seconds(0.) - 1.).abs() < 1e-6);
        let instant = Event { duration: 0., ..enter };
        assert_eq!(instant.at(0., 0.).0, 1.);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn dial2_scene_and_osd_fonts_read() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = crate::game_fs::read(root.join("Osd/dial2.pssg")).unwrap();
        let tree = crate::pssg::read_tree(&bytes).unwrap();
        let scene = read_scene(&tree).unwrap();
        assert_eq!(scene.textures.len(), 53);
        // Addressing: the sprites clamp, the scrolling odometer drum repeats.
        let wrap = |id: &str| scene.wraps[scene.textures.iter().position(|t| t.id == id.as_bytes()).unwrap()];
        assert_eq!(wrap("dial_needle_blur.tga"), [texture::Wrap::Clamp; 2]);
        assert_eq!(wrap("dial_needle.tga"), [texture::Wrap::Clamp; 2]);
        assert_eq!(wrap("dial_odo.tga"), [texture::Wrap::Repeat; 2]);
        assert_eq!(scene.wraps.iter().filter(|w| **w == [texture::Wrap::Repeat; 2]).count(), 5);
        assert_eq!(scene.cubemaps.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["env_soft.dds", "env_sharp.dds"]);
        assert_eq!(scene.materials.len(), 206);
        assert_eq!(scene.animations.len(), 101);
        let camera = scene.camera.as_ref().unwrap();
        assert!((camera.fov_degrees - 12.3068).abs() < 1e-3);
        assert!((camera.world[14] - 3320.).abs() < 1.);
        // The layout's aspect ranges move the right group in for narrower screens.
        let layout = scene.animations.iter().find(|a| a.owner() == "implementation_osd/osd_layout=layout").unwrap();
        let right = layout.channels.iter().find(|c| c.target == "anim_right").unwrap();
        let at = |name: &str| right.components[0].sample(layout.range(name).unwrap().start);
        assert_eq!(at("1.7"), 0.);
        assert!((at("1.3") - -134.6).abs() < 0.1);
        let rendered = scene.nodes.iter().filter(|n| n.render.is_some()).count();
        assert_eq!(rendered, 244);
        if std::env::var_os("GRID_OSD_DUMP").is_some() {
            for (i, n) in scene.nodes.iter().enumerate() {
                let w = scene.world(i);
                let r = n.render.as_ref().map(|r| {
                    let m = &scene.materials[r.material];
                    format!("{} v{} i{} uv{:?}", m.id, r.mesh.positions.len(), r.mesh.indices.len(), r.mesh.uvs.first())
                });
                println!("node {} p{:?} world({:.1},{:.1},{:.1}) b{:?} {:?}", n.id, n.parent, w[12], w[13], w[14], n.bounds, r);
            }
            for m in &scene.materials {
                println!("material {} {} {:?}", m.id, m.effect, m.params);
            }
            for a in &scene.animations {
                let ranges: Vec<String> = a.ranges.iter().map(|r| format!("{}:{:.3}-{:.3}", r.name, r.start, r.end)).collect();
                let channels: Vec<String> = a.channels.iter().map(|c| format!("{}[{:?}x{}]", c.target, c.semantic, c.components.len())).collect();
                println!("anim {} dur={:.3} ranges={:?} channels={:?}", a.owner(), a.duration(), ranges, channels);
            }
            for t in &scene.textures {
                println!("texture {} {}x{} {:?}", String::from_utf8_lossy(t.id), t.width, t.height, t.format);
            }
        }
        let fonts = text_fonts(&crate::game_fs::read(root.join("Osd/sceneconfig.xml")).unwrap()).unwrap();
        assert_eq!(fonts.get("big_lap_number"), Some(&3));
        assert_eq!(fonts.get("race_time"), Some(&4));
        assert_eq!(fonts.get("name"), Some(&1));
        assert_eq!(fonts.get("drift_text"), Some(&2));
        for font in ["microgramma_osd.PSSG", "swiss_bold_osd_2d.PSSG", "micro_drift.pssg", "micro_lap.pssg", "swiss_time.pssg"] {
            let bytes = crate::game_fs::read(root.join("frontend/fonts").join(font)).unwrap();
            let tree = crate::pssg::read_tree(&bytes).unwrap();
            let parsed = read_font(&tree).unwrap();
            let glyphs = &parsed.glyphs;
            assert!(glyphs.len() >= 30, "{font}");
            assert!(parsed.ascender > 0.9 && parsed.descender < -0.2, "{font}");
            if font == "swiss_time.pssg" {
                let dot = glyphs.iter().find(|g| g.code == u32::from('.')).unwrap();
                assert_eq!((dot.advance, dot.bearing_x, dot.bearing_y), (0.264, 0.047, 0.172));
                let p = glyphs.iter().find(|g| g.code == u32::from('P')).unwrap();
                assert!(p.kerning.contains(&(u32::from('.'), -0.184)));
            }
            if std::env::var_os("GRID_OSD_DUMP").is_some() {
                for g in glyphs {
                    println!("glyph {font} {} {:?} v{} {:?} {:?}", g.code, char::from_u32(g.code), g.mesh.positions.len(), g.bounds, g.mesh.positions.iter().zip(&g.mesh.uvs).collect::<Vec<_>>());
                }
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn front_end_scenes_read_their_vertex_colours() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for file in ["fePersistentDatabase.pssg", "feNonPersistentDatabase.pssg", "fe_DLC_0.pssg"] {
            let bytes = crate::game_fs::read(root.join("frontend").join(file)).unwrap();
            let tree = crate::pssg::read_tree(&bytes).unwrap();
            let scene = read_scene(&tree).unwrap_or_else(|e| panic!("{file}: {e}"));
            let meshes: Vec<&Mesh> = scene.nodes.iter().filter_map(|n| n.render.as_ref().map(|r| &r.mesh)).collect();
            let coloured: Vec<&&Mesh> = meshes.iter().filter(|m| !m.colors_argb.is_empty()).collect();
            println!("{file}: {} nodes, {} meshes, {} with vertex colours", scene.nodes.len(), meshes.len(), coloured.len());
            assert!(!coloured.is_empty(), "{file}");
            assert!(coloured.iter().all(|m| m.colors_argb.len() == m.positions.len()), "{file}");
            let external: Vec<&ExternalChannel> = scene.animations.iter().flat_map(|a| &a.external).collect();
            println!("{file}: {} channels in another package", external.len());
            if file == "fePersistentDatabase.pssg" {
                // The leaderboard slide: own enter and exit, then the shared tail.
                let slide = scene.animations.iter().find(|a| a.event("enter").is_some_and(|e| (e.duration - 0.4).abs() < 1e-6) && a.event("exit").is_some()).unwrap();
                let exit = slide.event("exit").unwrap();
                assert_eq!(exit.steps.last(), Some(&Step::PlayTo(2.)));
                assert!((slide.event("enter").unwrap().at(2., 0.4).0 - 1.).abs() < 1e-6);
                let events: usize = scene.animations.iter().map(|a| a.events.len()).sum();
                println!("{file}: {events} front-end events, slide {}", slide.owner());
            }
            assert!(external.iter().all(|e| e.package == "fePersistentDatabase.pssg"), "{file}");
            if std::env::var_os("GRID_OSD_DUMP").is_some() {
                // The post-race glyph trees (RACE_HUD §6.6): one line per node under a root.
                // A glyph is defined once under `<glyph>_root`; `kind/glyph=instance` nodes instance it.
                let roots = ["leaderboards_root", "post_race_stats_root", "drift_scoreboard_root"];
                for (i, n) in scene.nodes.iter().enumerate() {
                    let mut chain = vec![i];
                    while let Some(p) = scene.nodes[*chain.last().unwrap()].parent {
                        chain.push(p);
                    }
                    let Some(root) = chain.iter().rev().map(|&k| scene.nodes[k].name()).find(|name| roots.contains(name)) else {
                        continue;
                    };
                    let w = scene.world(i);
                    let r = n.render.as_ref().map(|r| {
                        let m = &scene.materials[r.material];
                        format!(" {} {} v{} c{}", m.id, m.effect, r.mesh.positions.len(), r.mesh.colors_argb.len())
                    });
                    let pad = " ".repeat(chain.len());
                    println!("tree {file} {root}{pad}{} ({:.1},{:.1},{:.1}){}", n.id, w[12], w[13], w[14], r.unwrap_or_default());
                }
            }
        }
    }
}
