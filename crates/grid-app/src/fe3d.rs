//! The original's front-end 3D materials `fe3d_generic`, `fe3d_genericGD`,
//! `fe3d_genericGPD`, `fe3d_genericGMPD`, `fe3d_genericI` and `fe3d_genericIGMD`
//! (docs/RACE_HUD.md §6.7), shared by every screen
//! that draws front-end package nodes: the post-race and pause screens, the
//! loading world.
//!
//! [D] Lighting parameters: `frontend/fe_paramcontrol.xml` groups and zones,
//! read as `FE::MaterialLibrary` does (0x4D04B0 zones, 0x4D6EE0 values,
//! defaults of 0x4CFA70) and turned into the shader's global constants as
//! 0x4DFC00 does (light directions 0x4CFE40, the glow pulse). Shader
//! arithmetic: the `feig3d_*` (in-game) programs of `shaderpack.pssg`, with
//! the spotlight of `feir3d_*` where a world has one ([`Spot`]), the
//! instance streams of `frontend/fe_shadersetup.xml` (`DiffuseColour` and
//! `Alpha`, `GlowAmount`).
//! Textures hold raw (gamma-space) values (`Rgba8Unorm`): the original's
//! arithmetic runs on them and only the result is converted for the target.
//! [I] A zero-extent bounds axis adds nothing to the glow falloff (the
//! original divides by zero there); no screen-space shadow mask (the
//! zones the port draws have a black third light).
use bevy::{
    asset::uuid_handle,
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, CompareFunction,
            Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, VertexFormat,
        },
        renderer::RenderDevice,
        settings::WgpuFeatures,
    },
    shader::ShaderRef,
};
use grid_formats::osd;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const SHADER: Handle<Shader> = uuid_handle!("3f1c9a7e-52b4-4d0e-9a61-8e2f4b7c1d95");
/// The same program for a device that blends each colour by itself. Its
/// `enable` line is an error on other devices, so they never see it.
const PER_COLOUR: Handle<Shader> = uuid_handle!("5faa127e-18cc-496e-b5d3-e95ee8da56da");

/// Per vertex: the position relative to its node's saved bounds,
/// `2 (p − min) / (max − min) − 1` (0 on an axis without extent), for the
/// GD/GPD glow falloff; for GMPD the mesh's `TEXCOORD1` vector instead.
pub const ATTRIBUTE_BOUNDS: MeshVertexAttribute =
    MeshVertexAttribute::new("Fe3dBounds", 0x6fe3_d001, VertexFormat::Float32x3);

// ---------------------------------------------------------------- parameters

/// One parameter group (optionally one of its zones) of
/// `fe_paramcontrol.xml`: each `Param` as its floats (`value`, or
/// `valueR/G/B`, or `valueX/Y/Z`; `true`/`false` as 1/0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParamSet(pub HashMap<String, Vec<f32>>);

fn attr<'a>(element: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!(" {key}=\"");
    let at = element.find(&pat)? + pat.len();
    let rest = &element[at..];
    Some(&rest[..rest.find('"')?])
}

fn number(v: &str) -> Option<f32> {
    match v.trim() {
        "true" => Some(1.),
        "false" => Some(0.),
        v => v.parse().ok(),
    }
}

fn strip_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        rest = rest[at..].find("-->").map_or("", |e| &rest[at + e + 3..]);
    }
    out.push_str(rest);
    out
}

fn read_params(body: &str, into: &mut ParamSet) {
    let mut rest = body;
    while let Some(at) = rest.find("<Param ") {
        let end = rest[at..].find("/>").map_or(rest.len(), |e| at + e);
        let element = &rest[at..end];
        rest = &rest[end..];
        let Some(name) = attr(element, "name") else { continue };
        let values: Option<Vec<f32>> = match attr(element, "value") {
            Some(v) => number(v).map(|v| vec![v]),
            None => ["R", "G", "B"]
                .iter()
                .map(|c| attr(element, &format!("value{c}")).and_then(number))
                .collect::<Option<Vec<f32>>>()
                .or_else(|| {
                    ["X", "Y", "Z"].iter().map(|c| attr(element, &format!("value{c}")).and_then(number)).collect()
                }),
        };
        if let Some(v) = values {
            into.0.insert(name.to_owned(), v);
        }
    }
}

impl ParamSet {
    /// A group's own values, then the zone's over them (0x4D04B0 reads the
    /// group's values into each zone before the zone's own).
    pub fn read(xml: &str, group: &str, zone: Option<&str>) -> Option<ParamSet> {
        let xml = strip_comments(xml);
        let start = xml.find(&format!("<ParameterGroup name=\"{group}\""))?;
        let body = &xml[start..];
        let body = &body[..body.find("</ParameterGroup>")?];
        let mut set = ParamSet::default();
        read_params(&body[..body.find("<Zone").unwrap_or(body.len())], &mut set);
        if let Some(zone) = zone {
            let at = body.find(&format!("<Zone id=\"{zone}\""))?;
            let z = &body[at..];
            read_params(&z[..z.find("</Zone>")?], &mut set);
        }
        Some(set)
    }
    fn get(&self, name: &str) -> Option<&[f32]> {
        self.0.get(name).map(Vec::as_slice)
    }
    fn scalar(&self, name: &str, default: f32) -> f32 {
        self.get(name).and_then(|v| v.first().copied()).unwrap_or(default)
    }
    fn vec3(&self, name: &str) -> Vec3 {
        self.get(name).filter(|v| v.len() == 3).map_or(Vec3::ZERO, |v| Vec3::new(v[0], v[1], v[2]))
    }
}

/// One directional light of a zone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Directional {
    /// 0–255 per channel.
    pub colour: Vec3,
    pub elevation: f32,
    pub bearing: f32,
    pub diff_scale: f32,
    pub spec_scale: f32,
    /// Whether the direction turns with the linked node ([`Lights::constants`]).
    pub locked: bool,
}

/// The spotlight (`s1_*`) of the worlds drawn with the `feir3d_*` programs:
/// it stands at `camera=lightsource` and points at `target=lightsource`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// 0–255 per channel.
    pub colour: Vec3,
    /// The full cone in degrees.
    pub falloff: f32,
    pub intensity: f32,
    /// Its reach.
    pub size: f32,
    /// Where it stands and what it points at. Without a place there is no
    /// spot: the in-game and garage programs have none.
    pub place: Option<[Vec3; 2]>,
}

impl Default for Spot {
    /// The constructor's values (0x4CFA70).
    fn default() -> Self {
        Spot { colour: Vec3::new(60., 54., 46.), falloff: 120., intensity: 1.7, size: 1000., place: None }
    }
}

impl Spot {
    /// `_c1posfalloff`, `_c1dirsize` and `_c1colintesity` (0x4DFC00).
    pub(crate) fn constants(&self) -> [Vec4; 3] {
        self.place.map_or([Vec4::ZERO; 3], |[from, to]| [
            from.extend(self.falloff),
            (from - to).normalize_or_zero().extend(self.size),
            (self.colour / 255.).extend(self.intensity),
        ])
    }
}

/// The lighting of one zone (FE::MaterialLibrary parameter block, +0x154 …
/// +0x238).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lights {
    pub ambient: Vec3,
    pub d1: Directional,
    pub d2: Directional,
    pub d3_colour: Vec3,
    pub d3_locked: bool,
    pub spot: Spot,
    pub r_min: Vec3,
    pub r_max: Vec3,
    pub r_gamma: f32,
    pub r_scale: f32,
    pub dirt: f32,
    pub pattern: f32,
    pub g_swing: f32,
    pub g_rate: f32,
    pub g_level: f32,
    pub g_variance: f32,
}

impl Default for Lights {
    /// The constructor's values (0x4CFA70); colours and directions zero, the
    /// first two lights locked (+0x16C, +0x184).
    fn default() -> Self {
        let locked = Directional { locked: true, ..Directional::default() };
        Lights {
            ambient: Vec3::ZERO,
            d1: locked,
            d2: locked,
            d3_colour: Vec3::ZERO,
            d3_locked: false,
            spot: Spot::default(),
            r_min: Vec3::ZERO,
            r_max: Vec3::ZERO,
            r_gamma: 0.,
            r_scale: 0.,
            dirt: 1.,
            pattern: 1.,
            g_swing: 0.25,
            g_rate: 1.,
            g_level: 1.,
            g_variance: 0.,
        }
    }
}

impl Lights {
    pub fn from_params(p: &ParamSet) -> Lights {
        let d = Lights::default();
        let dir = |n: &str| Directional {
            colour: p.vec3(&format!("{n}_colour")),
            elevation: p.scalar(&format!("{n}_elevation"), 0.),
            bearing: p.scalar(&format!("{n}_bearing"), 0.),
            diff_scale: p.scalar(&format!("{n}_diff_scale"), 0.),
            spec_scale: p.scalar(&format!("{n}_spec_scale"), 0.),
            locked: p.scalar(&format!("{n}_locked"), 1.) != 0.,
        };
        Lights {
            ambient: p.vec3("ambient"),
            d1: dir("d1"),
            d2: dir("d2"),
            d3_colour: p.vec3("d3_colour"),
            d3_locked: p.scalar("d3_locked", 0.) != 0.,
            spot: Spot {
                colour: p.get("s1_colour").map_or(d.spot.colour, |_| p.vec3("s1_colour")),
                falloff: p.scalar("s1_falloff", d.spot.falloff),
                intensity: p.scalar("s1_intensity", d.spot.intensity),
                size: p.scalar("s1_size", d.spot.size),
                place: None,
            },
            r_min: p.vec3("r_min"),
            r_max: p.vec3("r_max"),
            r_gamma: p.scalar("r_gamma", d.r_gamma),
            r_scale: p.scalar("r_scale", d.r_scale),
            dirt: p.scalar("dirt_Level", d.dirt),
            pattern: p.scalar("pattern_Level", d.pattern),
            g_swing: p.scalar("g_swing", d.g_swing),
            g_rate: p.scalar("g_rate", d.g_rate),
            g_level: p.scalar("g_level", d.g_level),
            g_variance: p.scalar("g_variance", d.g_variance),
        }
    }

    /// Reads a group and zone of `fe_paramcontrol.xml`.
    pub fn read(xml: &str, group: &str, zone: Option<&str>) -> Option<Lights> {
        ParamSet::read(xml, group, zone).map(|p| Lights::from_params(&p))
    }

    /// The shader's global constants (0x4DFC00). `node` is the
    /// world matrix of the node that the locked lights turn with, `None` for
    /// one that is not turned: the glyph that the `material` cue names, else
    /// the glyph that plays the cue (0x4DCCE0 links it at +0x124) [D]. It is
    /// not the camera, unless that glyph hangs on it. `sun` the race's sun
    /// (bearing, elevation) in turns, for an unlocked third light, `pulse`
    /// the glow phase's triangle value ([`Pulse::value`]).
    pub fn constants(&self, node: Option<&Mat4>, sun: Option<[f32; 2]>, pulse: f32) -> Constants {
        let rgb = |c: Vec3| c / 255.;
        let light = |d: &Directional| {
            (
                direction(d.bearing, d.elevation, d.locked.then_some(node).flatten()).extend(d.diff_scale),
                rgb(d.colour).extend(d.spec_scale),
            )
        };
        let (d1dirds, d1colss) = light(&self.d1);
        let (d2dirds, d2colss) = light(&self.d2);
        let [spot_place, spot_toward, spot_light] = self.spot.constants();
        let d3dir = if self.d3_locked {
            direction(0.25, 0.422_222_23, None)
        } else {
            match sun {
                Some([bearing, elevation]) => direction(bearing, elevation, node),
                None => direction(0.25, 0.422_222_23, None),
            }
        };
        Constants {
            ref_min_gamma: self.r_min.extend(self.r_gamma),
            ref_max_scale: self.r_max.extend(self.r_scale),
            ambient: rgb(self.ambient).extend(0.),
            d1dirds,
            d1colss,
            d2dirds,
            d2colss,
            d3dir: d3dir.extend(0.),
            d3col: rgb(self.d3_colour).extend(0.),
            glowdirtpattern: Vec4::new(self.g_variance * pulse + self.g_level, self.dirt, self.pattern, 0.),
            grade: Vec4::ZERO,
            grade_tint: Vec4::ZERO,
            letters: 2. * Vec4::W,
            turn: Quat::IDENTITY.into(),
            spot_place,
            spot_toward,
            spot_light,
        }
    }
}

/// A light direction from its bearing and elevation in turns (0x4CFE40):
/// `(sin 2πa cos πb, sin πb, cos 2πa cos πb)`, through the linked
/// node's world matrix when the light is locked.
pub fn direction(bearing: f32, elevation: f32, node: Option<&Mat4>) -> Vec3 {
    let (a, b) = (std::f32::consts::TAU * bearing, std::f32::consts::PI * elevation);
    let d = Vec3::new(a.sin() * b.cos(), b.sin(), a.cos() * b.cos());
    match node {
        Some(m) => m.transform_vector3(d).normalize_or_zero(),
        None => d,
    }
}

/// The glow pulse of 0x4DFC00: a phase advancing at `g_rate` per second,
/// wrapping past 1, read as a triangle rising until `g_swing`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pulse {
    pub phase: f32,
}

impl Pulse {
    pub fn advance(&mut self, dt: f32, rate: f32) {
        self.phase += rate * dt;
        if self.phase > 1. {
            self.phase -= self.phase.floor();
        }
    }
    pub fn value(&self, swing: f32) -> f32 {
        if self.phase < swing {
            self.phase / swing
        } else {
            1. - (self.phase - swing) / (1. - swing)
        }
    }
}

/// A zone change's blend weight at `t` (0–1 of its duration), as 0x4DFC00
/// eases it before 0x4D0100 blends the two zones: `2t² − t³`.
pub fn zone_weight(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    (2. * t * t - t * t * t).clamp(0., 1.)
}

impl Lights {
    /// The zone blend of 0x4D0100 at weight `w`: numbers and colours run
    /// linearly from `self` to `to`, the `locked` flags switch at 0.5 [D].
    /// [I] The original blends the lights, reflection gamma and scale and the
    /// glow block and leaves the rest (the ambient colour among them) at the
    /// library's value; the port blends every value, which is the same for
    /// zones that leave those to their group (every `ingame` zone).
    pub fn lerp(&self, to: &Lights, w: f32) -> Lights {
        let f = |a: f32, b: f32| a + (b - a) * w;
        let v = |a: Vec3, b: Vec3| a.lerp(b, w);
        let flag = |a: bool, b: bool| if w < 0.5 { a } else { b };
        let dir = |a: &Directional, b: &Directional| Directional {
            colour: v(a.colour, b.colour),
            elevation: f(a.elevation, b.elevation),
            bearing: f(a.bearing, b.bearing),
            diff_scale: f(a.diff_scale, b.diff_scale),
            spec_scale: f(a.spec_scale, b.spec_scale),
            locked: flag(a.locked, b.locked),
        };
        Lights {
            ambient: v(self.ambient, to.ambient),
            d1: dir(&self.d1, &to.d1),
            d2: dir(&self.d2, &to.d2),
            d3_colour: v(self.d3_colour, to.d3_colour),
            d3_locked: flag(self.d3_locked, to.d3_locked),
            spot: Spot {
                colour: v(self.spot.colour, to.spot.colour),
                falloff: f(self.spot.falloff, to.spot.falloff),
                intensity: f(self.spot.intensity, to.spot.intensity),
                size: f(self.spot.size, to.spot.size),
                place: self.spot.place.or(to.spot.place),
            },
            r_min: v(self.r_min, to.r_min),
            r_max: v(self.r_max, to.r_max),
            r_gamma: f(self.r_gamma, to.r_gamma),
            r_scale: f(self.r_scale, to.r_scale),
            dirt: f(self.dirt, to.dirt),
            pattern: f(self.pattern, to.pattern),
            g_swing: f(self.g_swing, to.g_swing),
            g_rate: f(self.g_rate, to.g_rate),
            g_level: f(self.g_level, to.g_level),
            g_variance: f(self.g_variance, to.g_variance),
        }
    }
}

/// A front-end `material` trigger (`FEEVENTTRIGGER nickname="material"`),
/// as its handler 0x4DCCE0 reads it (registered by the front-end render
/// setup 0x4E2750 next to `cameraspring`, `noisedampen` and `camera_shake`)
/// [D]: `zone` switches the glyph's material library to that lighting zone
/// (0x4D0930 finds it, 0x4D73B0 starts the change) over `lerpdelay` then
/// `lerpduration` seconds (0.25 and 0.5 when absent); `glyph` puts the
/// glyph under that library (0x480800 finds it, 0x480BD0 links it).
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneCue {
    pub zone: String,
    pub glyph: Option<String>,
    pub delay: f32,
    pub duration: f32,
}

impl ZoneCue {
    /// The zone change of a `material` cue; `None` for other cues and for a
    /// `material` cue without a zone (which only links its glyph).
    pub fn read(cue: &osd::Cue) -> Option<ZoneCue> {
        if cue.name != "material" {
            return None;
        }
        let number = |name: &str, default: f32| cue.attribute(name).and_then(|v| v.trim().parse().ok()).unwrap_or(default);
        Some(ZoneCue {
            zone: cue.attribute("zone")?.to_string(),
            glyph: cue.attribute("glyph").filter(|g| !g.is_empty()).map(str::to_string),
            delay: number("lerpdelay", 0.25),
            duration: number("lerpduration", 0.5),
        })
    }

    /// The zone changes of every `material` cue an event sends, in order.
    pub fn of_event(event: &osd::Event) -> Vec<ZoneCue> {
        let (_, cues, _) = event.sample(0., f32::INFINITY);
        cues.into_iter().filter_map(ZoneCue::read).collect()
    }
}

/// The lighting zone of one front-end material library and its change in
/// progress: [`ZoneBlend::start`] is 0x4D73B0, [`ZoneBlend::advance`] the
/// timer of 0x4DFC00 [D].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneBlend {
    /// The zone being left (library +0x140); `None` once the change is done.
    from: Option<Lights>,
    /// The zone being entered (+0x144) and its name.
    to: Option<(String, Lights)>,
    /// Seconds since the change started (+0x148).
    elapsed: f32,
    /// `lerpdelay` (+0x14C) and `lerpduration` (+0x150).
    delay: f32,
    duration: f32,
}

impl ZoneBlend {
    /// Starts a change to `lights` (zone `zone`). It blends from the zone
    /// the library was entering, unless the duration is 0 or it had none
    /// [D: 0x4D73B0 takes the previous target, not the blended values, and a
    /// zero duration cuts]. [I] The original also cuts while two renderer
    /// flags (+0x6E, +0x70 of the handler's object) are set; not traced.
    pub fn start(&mut self, zone: &str, lights: Lights, delay: f32, duration: f32) {
        self.from = if duration == 0. { None } else { self.to.take().map(|(_, l)| l) };
        self.to = Some((zone.to_string(), lights));
        self.elapsed = 0.;
        self.delay = delay;
        self.duration = duration;
    }

    /// The zone being entered.
    pub fn zone(&self) -> Option<&str> {
        self.to.as_ref().map(|(z, _)| z.as_str())
    }

    /// Advances the change by `dt` seconds and returns the lighting now:
    /// the old zone until the delay has passed, then eased by
    /// [`zone_weight`] over the duration, then the new zone [D].
    pub fn advance(&mut self, dt: f32) -> Option<Lights> {
        let (_, to) = self.to.as_ref()?;
        let Some(from) = &self.from else { return Some(*to) };
        self.elapsed += dt;
        let mut w = 0.;
        if self.elapsed > self.delay {
            let u = (self.elapsed - self.delay) / self.duration;
            if u > 1. {
                let to = *to;
                self.from = None;
                return Some(to);
            }
            w = zone_weight(u);
        }
        Some(from.lerp(to, w))
    }
}

/// The global float4 constants the front-end shaders read (registered by
/// FE::MaterialLibrary, 0x4D0960).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct Constants {
    pub ref_min_gamma: Vec4,
    pub ref_max_scale: Vec4,
    pub ambient: Vec4,
    pub d1dirds: Vec4,
    pub d1colss: Vec4,
    pub d2dirds: Vec4,
    pub d2colss: Vec4,
    pub d3dir: Vec4,
    pub d3col: Vec4,
    pub glowdirtpattern: Vec4,
    /// The race's colour balance (`fe3d.wgsl` `graded`): contrast,
    /// brightness, colour, exposure (0: none).
    pub grade: Vec4,
    /// Its tint.
    pub grade_tint: Vec4,
    /// x: 1 for a reflection cube with linear light (the race's own,
    /// `car_reflections::SceneryEnvironment`), 0 for the raw texels of a file.
    /// y: 1 for letters, which see only the corner of the dirt map, -1 for
    /// letters in the race's scene ([`Constants::on_letters_in_the_race`]).
    /// z: how many of the game's units one unit of the drawn world is: the
    /// scales of dirt and pattern are in the game's (0: one). Negative for
    /// brushed metal: only the place along a piece counts, times that much.
    /// w: 2 to blend on display values, as the original does, which never
    /// encodes on write; 1 to do so with one share for all colours
    /// ([`Constants::on_a_clear_picture`]).
    pub letters: Vec4,
    /// How the race camera is turned (a quaternion): the pause menu stands in
    /// the race's world before it and mirrors what is there.
    pub turn: Vec4,
    /// The spotlight ([`Spot::constants`], fe_spot.wgsl); zero: none.
    pub spot_place: Vec4,
    pub spot_toward: Vec4,
    pub spot_light: Vec4,
}

// ------------------------------------------------------------------ material

/// Family numbers of [`family`].
pub const GENERIC: u32 = 0;
pub const GD: u32 = 1;
pub const GPD: u32 = 2;
pub const I: u32 = 3;
pub const GMPD: u32 = 4;
pub const RAMP: u32 = 5;
pub const IGMD: u32 = 6;
/// A picture that glows by its own brightness; `M` as in [`GMPD`].
pub const IGM: u32 = 7;
pub const IGD: u32 = 8;
/// [`I`] whose light is added to the picture.
pub const PARTICLE: u32 = 9;

/// The shader family of a front-end effect, `None` for effects this module
/// does not draw.
pub fn family(effect: &str) -> Option<u32> {
    match effect.trim_end_matches(".fx") {
        "fe3d_generic" => Some(GENERIC),
        "fe3d_genericGD" => Some(GD),
        "fe3d_genericGPD" => Some(GPD),
        "fe3d_genericI" => Some(I),
        "fe3d_genericGMPD" => Some(GMPD),
        "fe3d_ramp" => Some(RAMP),
        "fe3d_genericIGMD" => Some(IGMD),
        // The slices of a chart: the owner scales the mesh [D].
        "fe3d_colour_scale" => Some(GENERIC),
        _ => None,
    }
}

/// [`family`] with the effects only the career podium and the sponsor designer
/// have: the other screens leave their pieces of these out.
pub fn any_family(effect: &str) -> Option<u32> {
    match effect.trim_end_matches(".fx") {
        // Without a dirt map, which is then blended with nothing.
        "fe3d_genericG" => Some(GD),
        "fe3d_genericGP" => Some(GPD),
        "fe3d_genericIGM" => Some(IGM),
        "fe3d_genericIGD" => Some(IGD),
        // The dust of the reputation page's burst [D: `fp_reflection` shades
        // as `fe3d_genericI`; its passes blend `SRC_ALPHA`, `ONE`].
        "fe3d_particle" => Some(PARTICLE),
        _ => family(effect),
    }
}

/// A material's own values (`fe3d.wgsl` `Material`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct Values {
    /// DiffuseColour, Alpha (the instance colour stream).
    pub colour: Vec4,
    /// GlowAmount, family, Emmisive, SpecularLevel.
    pub a: Vec4,
    /// FresnelMin, FresnelMax, FresnelPower, SpecularPow.
    pub b: Vec4,
    /// DirtScale, DirtBlend, DirtGlowBlend, PatternScale.
    pub c: Vec4,
    /// PatternBlend.
    pub d: Vec4,
    /// RampColour and RampAlpha.
    pub ramp_colour_alpha: Vec4,
    /// RampMin, RampMax, and RampSoftness.
    pub ramp_limits: Vec4,
}

/// Whether the front end draws only the front faces of a material: its files
/// say `TwoSided` per material [D].
pub(crate) fn one_sided(m: &osd::Material) -> bool {
    m.floats("TwoSided").and_then(|v| v.first()).is_some_and(|v| *v == 0.)
}

/// The values of a scene material of a known family.
pub fn values(m: &osd::Material) -> Option<Values> {
    let family = any_family(&m.effect)? as f32;
    let f = |n: &str, d: f32| m.floats(n).and_then(|v| v.first().copied()).unwrap_or(d);
    let colour = m.floats("DiffuseColour").filter(|v| v.len() >= 3).map_or(Vec3::ONE, |v| Vec3::new(v[0], v[1], v[2]));
    let ramp_colour = m.floats("RampColour").filter(|v| v.len() >= 3).map_or(colour, |v| Vec3::new(v[0], v[1], v[2]));
    Some(Values {
        colour: colour.extend(f("Alpha", 1.)),
        a: Vec4::new(f("GlowAmount", 0.), family, f("Emmisive", 0.), f("SpecularLevel", 0.)),
        b: Vec4::new(f("FresnelMin", 0.), f("FresnelMax", 0.), f("FresnelPower", 1.), f("SpecularPow", 1.)),
        c: Vec4::new(f("DirtScale", 1.), f("DirtBlend", 0.), f("DirtGlowBlend", 0.), f("PatternScale", 1.)),
        d: Vec4::new(f("PatternBlend", 0.), 0., 0., 0.),
        ramp_colour_alpha: ramp_colour.extend(f("RampAlpha", 1.)),
        ramp_limits: Vec4::new(f("RampMin", 0.), f("RampMax", 1.), f("RampSoftness", 1.).max(1e-6), 0.),
    })
}

/// One front-end material instance.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(Sides)]
pub struct Fe3dMaterial {
    /// Closed panels can draw their underside over the face in this
    /// depth-independent pass. Flat glyphs may be mirrored and stay two-sided.
    pub(crate) cull_back_faces: bool,
    /// Tests and writes depth and culls the back faces, as every in-game
    /// `feig3d_*` pass of `shaderpack.pssg` does [D: `depthTestEnable`,
    /// `LEQUAL`, `depthMaskEnable`, `cullFaceType CW`]. A solid letter needs
    /// it: its walls follow its front in the file. The flat screens still
    /// use layers instead (FIDELITY_BACKLOG).
    pub(crate) solid: bool,
    /// Whether a solid piece has both sides (`TwoSided`).
    pub(crate) two_sided: bool,
    /// The front end blends without depth testing. Keep geometry sorting
    /// except for explicit background and foreground layers of a panel.
    pub(crate) sort_bias: f32,
    /// TR1, the reflection cube.
    #[texture(0, dimension = "cube")]
    #[sampler(1)]
    pub reflection: Handle<Image>,
    /// TDirt1.
    #[texture(2)]
    #[sampler(3)]
    pub dirt: Handle<Image>,
    /// TPattern.
    #[texture(4)]
    #[sampler(5)]
    pub pattern: Handle<Image>,
    #[uniform(6)]
    pub values: Values,
    #[uniform(7)]
    pub constants: Constants,
    /// TDiffuseMap (family I), sampled at the mesh's first ST stream.
    #[texture(8)]
    #[sampler(9)]
    pub diffuse: Handle<Image>,
}

/// What of [`Fe3dMaterial`] chooses its pipeline.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sides {
    cull: bool,
    solid: bool,
    per_colour: bool,
    adds: bool,
}

impl Sides {
    /// Whether depth is written, and its test. Bevy's depth is reversed:
    /// nearer is greater.
    fn depth(self) -> (bool, CompareFunction) {
        (self.solid && !self.adds, if self.solid { CompareFunction::GreaterEqual } else { CompareFunction::Always })
    }
}

impl From<&Fe3dMaterial> for Sides {
    fn from(material: &Fe3dMaterial) -> Self {
        let adds = material.values.a.y == PARTICLE as f32;
        Self {
            cull: (material.cull_back_faces || material.solid) && !material.two_sided,
            solid: material.solid,
            per_colour: material.constants.letters.w > 1. && EACH_COLOUR.load(Relaxed) && !adds,
            adds,
        }
    }
}

impl Material for Fe3dMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn depth_bias(&self) -> f32 {
        self.sort_bias
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            ATTRIBUTE_BOUNDS.at_shader_location(2),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(3),
        ])?;
        descriptor.vertex.buffers = vec![vertex];
        descriptor.primitive.cull_mode = key.bind_group_data.cull.then_some(Face::Back);
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            let (write, compare) = key.bind_group_data.depth();
            depth.depth_write_enabled = Some(write);
            depth.depth_compare = Some(compare);
        }
        if let Some(target) = descriptor.fragment.as_mut().and_then(|f| f.targets.first_mut()).and_then(|t| t.as_mut()) {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                },
            });
        }
        if key.bind_group_data.adds
            && let Some(target) = descriptor.fragment.as_mut().and_then(|f| f.targets.first_mut()).and_then(|t| t.as_mut())
        {
            let add = |src_factor| BlendComponent { src_factor, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
            target.blend = Some(BlendState { color: add(BlendFactor::One), alpha: add(BlendFactor::Zero) });
        }
        if key.bind_group_data.per_colour
            && let Some(fragment) = descriptor.fragment.as_mut()
        {
            fragment.shader = PER_COLOUR;
            fragment.shader_defs.push("PER_COLOUR".into());
            if let Some(target) = fragment.targets.first_mut().and_then(|t| t.as_mut()) {
                let add = |dst_factor| BlendComponent { src_factor: BlendFactor::One, dst_factor, operation: BlendOperation::Add };
                target.blend = Some(BlendState { color: add(BlendFactor::Src1), alpha: add(BlendFactor::Src1Alpha) });
            }
        }
        Ok(())
    }
}

/// The mesh of a front-end node of `family` for [`Fe3dMaterial`]:
/// positions, normals, UVs and the [`ATTRIBUTE_BOUNDS`] effect inputs.
pub fn mesh(m: &osd::Mesh, bounds: &[f32; 6], family: u32) -> Mesh {
    // The bounds vector matches the degenerate triangle of an empty mesh.
    let m = &*crate::osd_scene::drawable(m);
    let mut mesh = crate::osd_scene::mesh(m);
    let q: Vec<[f32; 3]> = if family == RAMP {
        // fe3d_ramp passes COLOR.r as the ramp coordinate.
        m.positions.iter().enumerate().map(|(i, _)| {
            [m.colors_argb.get(i).map_or(0., |argb| f32::from(argb[1]) / 255.), 0., 0.]
        }).collect()
    } else if family == GMPD || family == IGMD || family == IGM {
        // [D] o8 = TEXCOORD1.xyz (GMPD; [I] IGMD, by its name's M); [I] zero
        // without the stream.
        if m.texcoord1.len() == m.positions.len() { m.texcoord1.clone() } else { vec![[0.; 3]; m.positions.len()] }
    } else {
        glow_vector(m, bounds)
    };
    mesh.insert_attribute(ATTRIBUTE_BOUNDS, q);
    mesh
}

fn glow_vector(m: &osd::Mesh, bounds: &[f32; 6]) -> Vec<[f32; 3]> {
    m
        .positions
        .iter()
        .map(|p| {
            std::array::from_fn(|k| {
                let extent = bounds[3 + k] - bounds[k];
                if extent.abs() > 1e-6 { 2. * (p[k] - bounds[k]) / extent - 1. } else { 0. }
            })
        })
        .collect()
}

/// Registers the material and its shader (once; every screen that draws
/// front-end nodes calls it).
pub fn plugin(app: &mut App) {
    if app.is_plugin_added::<MaterialPlugin<Fe3dMaterial>>() {
        return;
    }
    app.add_plugins(MaterialPlugin::<Fe3dMaterial>::default());
    crate::display_blend::install(app).expect("display blend shader handle");
    let source = concat!(include_str!("fe3d.wgsl"), include_str!("fe_spot.wgsl"));
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    let _ = shaders.insert(SHADER.id(), Shader::from_wgsl(source, "grid_fe3d.wgsl"));
    let per_colour = Shader::from_wgsl(format!("enable dual_source_blending;\n{source}"), "grid_fe3d_per_colour.wgsl");
    let _ = shaders.insert(PER_COLOUR.id(), per_colour);
    app.add_systems(Startup, blend_per_colour);
}

impl Constants {
    /// For a screen drawn into a clear picture of its own, which is laid over
    /// the frame afterwards: the picture's alpha has to carry the share of the
    /// background that is kept, and there is one for all colours.
    pub fn on_a_clear_picture(mut self) -> Self {
        self.letters.w = 1.;
        self
    }

    /// For a page that nothing stands before: at least `share` of the light
    /// that the shadow mask takes from, whatever its stand-in says
    /// (`front_end_mask`, which was measured before the barrier).
    pub fn in_the_open(mut self, share: f32) -> Self {
        self.d3dir.w = share;
        self
    }

    /// For the letters that stand in the race's scene: dirt counts from each
    /// letter's own corner (`osd_scene::text_mesh_by_letter`), and they blend
    /// with the scene's light, whose exposure and grade come after them.
    pub fn on_letters_in_the_race(mut self) -> Self {
        self.letters.y = -1.;
        self.letters.w = 0.;
        self
    }
}

/// Whether materials that blend on display values do so for each colour by
/// itself: where the device can.
static EACH_COLOUR: AtomicBool = AtomicBool::new(false);

fn blend_per_colour(device: Option<Res<RenderDevice>>) {
    let can = device.is_some_and(|device| device.features().contains(WgpuFeatures::DUAL_SOURCE_BLENDING));
    EACH_COLOUR.store(can, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spotlight_shines_only_where_a_world_places_one() {
        let xml = r#"<ParameterGroup name="loading" >
            <Param name="d1_bearing" value="0.25" /> <Param name="s1_colour" valueR="74" valueG="68" valueB="60" />
            <Param name="s1_falloff" value="150.0" /> <Param name="s1_intensity" value="1.5" /> <Param name="s1_size" value="3000.0" />
            <Zone id="zone_09"><Param name="d2_locked" value="false" /></Zone>
            </ParameterGroup>"#;
        let mut lights = Lights::read(xml, "loading", Some("zone_09")).unwrap();
        // Locked unless the file says otherwise.
        assert!(lights.d1.locked && !lights.d2.locked && !lights.d3_locked);
        let none = lights.constants(None, None, 0.);
        assert_eq!([none.spot_place, none.spot_toward, none.spot_light], [Vec4::ZERO; 3]);
        lights.spot.place = Some([Vec3::new(0., 10., 0.), Vec3::ZERO]);
        let c = lights.lerp(&Lights { spot: Spot { place: None, ..lights.spot }, ..lights }, 1.).constants(None, None, 0.);
        assert_eq!(c.spot_place, Vec4::new(0., 10., 0., 150.));
        assert_eq!(c.spot_toward, Vec4::new(0., 1., 0., 3000.));
        assert!((c.spot_light - Vec4::new(74. / 255., 68. / 255., 60. / 255., 1.5)).length() < 1e-6);
    }

    /// The garages and the race name the lock of both lights in their group,
    /// so the constructor's default reaches the loading world alone.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn only_the_loading_world_leaves_its_lights_to_the_default_lock() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = grid_formats::game_fs::read(root.join("frontend/fe_paramcontrol.xml")).unwrap();
        let xml = String::from_utf8_lossy(&bytes);
        let names = |group: &str| {
            let p = ParamSet::read(&xml, group, None).unwrap();
            p.get("d1_locked").is_some() && p.get("d2_locked").is_some()
        };
        for group in ["garage_01", "garage_02", "garage_03", "ingame"] {
            assert!(names(group), "{group}");
        }
        assert!(!names("loading"));
    }

    /// A letter's walls follow its front in the font's files (I, O, U, S), so
    /// a solid material hides what lies behind and what faces away [D].
    #[test]
    fn a_solid_material_hides_its_far_sides() {
        let material = |cull_back_faces, solid| Fe3dMaterial { cull_back_faces, solid, ..blank() };
        let solid = Sides::from(&material(false, true));
        assert!(solid.cull && solid.depth() == (true, CompareFunction::GreaterEqual));
        let flat = Sides::from(&material(false, false));
        // A glowing particle hides nothing, but solid parts hide it.
        let mut glowing = material(false, true);
        (glowing.values.a.y, glowing.constants.letters.w) = (PARTICLE as f32, 2.);
        let glowing = Sides::from(&glowing);
        assert!(glowing.adds && !glowing.per_colour && glowing.depth() == (false, CompareFunction::GreaterEqual));
        assert!(!flat.cull && flat.depth() == (false, CompareFunction::Always));
        // Every screen of the front end blends on display values.
        let constants = Lights::default().constants(None, None, 0.);
        assert_eq!((constants.letters.w, constants.on_a_clear_picture().letters.w), (2., 1.));
        assert_eq!((constants.d3dir.w, constants.in_the_open(0.7).d3dir.w), (0., 0.7));
        // Only letters in the race bring their own places on the dirt map: any
        // other mesh would lose its dirt.
        assert_eq!(constants.letters.y, 0.);
        assert_eq!(constants.on_letters_in_the_race().letters, Vec4::NEG_Y);
        assert!(Sides::from(&material(true, false)).cull);
    }

    /// Each kind of page keeps its own way to the dirt map: runs the shader's
    /// `dirt_place` on the GPU with the marks each of them sets. Before F2027
    /// the pages in the garage lost their dirt to the letters of the race.
    #[test]
    fn every_kind_of_page_keeps_its_own_dirt() {
        crate::gpu_test_process::in_own_process(check_dirt_places);
    }

    fn check_dirt_places() {
        let page = Lights::default().constants(None, None, 0.);
        let scaled = |mut constants: Constants, z| {
            constants.letters.z = z;
            constants
        };
        let mut pause = page.on_a_clear_picture();
        pause.letters.y = 1.;
        // A vertex at (2, 3, 4) whose texture coordinates are (5, 6).
        let cases = [
            ("the results", page.on_a_clear_picture(), [2., 3., 4.]),
            ("the garage and the podium", scaled(page, 100.), [200., 300., 400.]),
            ("the tree of a knockout", scaled(page, -100.), [200., 0., 0.]),
            ("menu letters in the garage", scaled(page.on_a_clear_picture(), 2.), [4., 6., 8.]),
            ("menu letters in a race", pause, [0.; 3]),
            ("letters in the race's scene", scaled(page.on_letters_in_the_race(), 100.), [500., 600., 400.]),
        ];

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
            println!("no GPU adapter, skipped");
            return;
        };
        let (device, queue) = bevy::tasks::block_on(adapter.request_device(&default())).unwrap();
        let source = include_str!("fe3d.wgsl");
        let body = &source[source.find("fn dirt_place(").unwrap()..];
        let body = &body[..body.find("\n}").unwrap() + 2];
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!(
                "@group(0) @binding(0) var<storage, read_write> rows: array<vec4<f32>>;\n{body}\n\
                 @compute @workgroup_size(1) fn main(@builtin(global_invocation_id) i: vec3<u32>) {{\n\
                 rows[i.x] = vec4(dirt_place(rows[i.x], vec3(2.0, 3.0, 4.0), vec2(5.0, 6.0)), 0.0);\n}}"
            ).into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: default(),
            cache: None,
        });
        let bytes: Vec<u8> = cases.iter().flat_map(|(_, c, _)| c.letters.to_array()).flat_map(f32::to_ne_bytes).collect();
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.len() as u64,
            usage,
            mapped_at_creation: false,
        });
        let rows = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
        let result = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        queue.write_buffer(&rows, 0, &bytes);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: rows.as_entire_binding() }],
        });
        let mut encoder = device.create_command_encoder(&default());
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(cases.len() as u32, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&rows, 0, &result, 0, bytes.len() as u64);
        queue.submit([encoder.finish()]);
        let slice = result.slice(..);
        slice.map_async(wgpu::MapMode::Read, |status| status.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let read = slice.get_mapped_range();
        let read: Vec<f32> = read.as_chunks::<4>().0.iter().map(|&b| f32::from_ne_bytes(b)).collect();
        for ((name, _, expected), got) in cases.iter().zip(read.as_chunks::<4>().0) {
            assert_eq!(&got[..3], expected, "{name}");
        }
    }

    fn blank() -> Fe3dMaterial {
        let image = Handle::default;
        Fe3dMaterial {
            two_sided: false,
            cull_back_faces: false,
            solid: false,
            sort_bias: 0.,
            reflection: image(),
            dirt: image(),
            pattern: image(),
            values: Values::default(),
            constants: Constants::default(),
            diffuse: image(),
        }
    }

    const XML: &str = r#"<xml>
  <ParameterGroup name="ingame" >
    <Param name="ambient" valueR="10" valueG="10" valueB="10" />
    <Param name="d1_colour" valueR="212" valueG="225" valueB="225 " />
    <Param name="d1_locked" value="true" />
    <!-- <Param name="dirt_Level" value="9" /> -->
    <Param name="dirt_Level" value="0.7" />
    <Param name="r_min" valueX="-5.1" valueY="0.1" valueZ="-7.8" />
    <Zone id="default">
      <Param name="dirt_Level" value="0.2" />
    </Zone>
    <Zone id="leaderboards">
      <Param name="d1_colour" valueR="255" valueG="252" valueB="234" />
      <Param name="g_level" value="1.8" />
    </Zone>
  </ParameterGroup>
  <ParameterGroup name="osd" >
    <Param name="dirt_Level" value="0.1" />
  </ParameterGroup>
</xml>"#;

    #[test]
    fn zone_over_group() {
        let l = Lights::read(XML, "ingame", Some("leaderboards")).unwrap();
        assert_eq!(l.ambient, Vec3::splat(10.));
        assert_eq!(l.d1.colour, Vec3::new(255., 252., 234.));
        assert!(l.d1.locked);
        assert_eq!(l.dirt, 0.7, "the zone keeps the group's value, the comment is ignored");
        assert_eq!(l.g_level, 1.8);
        assert_eq!(l.r_min, Vec3::new(-5.1, 0.1, -7.8));
        // Unset values keep the constructor's.
        assert_eq!((l.g_swing, l.pattern, l.r_gamma), (0.25, 1., 0.));
        let g = Lights::read(XML, "ingame", None).unwrap();
        assert_eq!(g.d1.colour, Vec3::new(212., 225., 225.), "a trailing space in a value parses");
        assert_eq!(Lights::read(XML, "ingame", Some("default")).unwrap().dirt, 0.2);
        assert_eq!(Lights::read(XML, "osd", None).unwrap().dirt, 0.1);
        assert!(Lights::read(XML, "ingame", Some("missing")).is_none());
    }

    #[test]
    fn direction_formula() {
        let d = direction(0., 0., None);
        assert!((d - Vec3::Z).length() < 1e-6);
        let d = direction(0.25, 0., None);
        assert!((d - Vec3::X).length() < 1e-6);
        let d = direction(0., 0.5, None);
        assert!((d - Vec3::Y).length() < 1e-6);
        // Locked: through the linked node's rotation.
        let node = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2) * Mat4::from_translation(Vec3::new(5., 0., 0.));
        let d = direction(0., 0., Some(&node));
        assert!((d - Vec3::X).length() < 1e-5, "{d}");
    }

    #[test]
    fn constants_and_pulse() {
        let l = Lights::read(XML, "ingame", Some("leaderboards")).unwrap();
        let c = l.constants(None, None, 0.5);
        assert!((c.d1colss.truncate() - Vec3::new(1., 252. / 255., 234. / 255.)).length() < 1e-6);
        assert_eq!(c.ambient.w, 0.);
        assert_eq!(c.glowdirtpattern, Vec4::new(1.8, 0.7, 1., 0.));
        let mut p = Pulse::default();
        p.advance(0.1, 1.);
        assert!((p.value(0.25) - 0.4).abs() < 1e-6);
        p.advance(0.4, 1.);
        assert!((p.value(0.25) - (1. - 0.25 / 0.75)).abs() < 1e-5);
        p.advance(0.6, 1.);
        assert!((p.phase - 0.1).abs() < 1e-5, "wraps past 1");
        assert_eq!(zone_weight(0.), 0.);
        assert_eq!(zone_weight(1.), 1.);
        assert_eq!(zone_weight(2.), 1.);
    }

    fn cue(name: &str, attributes: &[(&str, &str)]) -> osd::Cue {
        osd::Cue {
            name: name.into(),
            clock: osd::Clock::default(),
            attributes: attributes.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
        }
    }

    #[test]
    fn material_cue_reads_zone_and_timing() {
        // `update_stats_lighting` of fePersistentDatabase: no timing, so the
        // defaults of 0x4D73B0.
        let c = ZoneCue::read(&cue("material", &[("glyph", "post_race_stats"), ("zone", "default")])).unwrap();
        assert_eq!(c, ZoneCue { zone: "default".into(), glyph: Some("post_race_stats".into()), delay: 0.25, duration: 0.5 });
        let c = ZoneCue::read(&cue("material", &[("zone", "leaderboards"), ("lerpdelay", "0"), ("lerpduration", "1.5")])).unwrap();
        assert_eq!((c.glyph, c.delay, c.duration), (None, 0., 1.5));
        assert!(ZoneCue::read(&cue("material", &[("glyph", "titles")])).is_none(), "a glyph link alone changes no zone");
        assert!(ZoneCue::read(&cue("cameraspring", &[("zone", "default")])).is_none());
    }

    #[test]
    fn zone_blend_waits_eases_and_lands() {
        let a = Lights::read(XML, "ingame", Some("leaderboards")).unwrap();
        let b = Lights::read(XML, "ingame", Some("default")).unwrap();
        let mut z = ZoneBlend::default();
        assert_eq!(z.advance(0.1), None);
        // The first zone has nothing to blend from: it is there at once.
        z.start("leaderboards", a, 0.25, 0.5);
        assert_eq!(z.advance(0.1), Some(a));
        assert_eq!(z.zone(), Some("leaderboards"));
        z.start("default", b, 0.25, 0.5);
        assert_eq!(z.advance(0.2), Some(a), "the old zone until the delay");
        // 0.25 s into the 0.5 s ease: weight 2·0.5² − 0.5³ = 0.375.
        let mid = z.advance(0.3).unwrap();
        let w = zone_weight(0.5);
        assert!((w - 0.375).abs() < 1e-6);
        assert!((mid.dirt - (a.dirt + (b.dirt - a.dirt) * w)).abs() < 1e-5, "{}", mid.dirt);
        assert!((mid.g_level - (a.g_level + (b.g_level - a.g_level) * w)).abs() < 1e-5);
        assert!((mid.d1.colour - a.d1.colour.lerp(b.d1.colour, w)).length() < 1e-3);
        assert_eq!(z.advance(0.3), Some(b), "past the duration: the new zone");
        assert_eq!(z.advance(5.), Some(b));
        // Mid-change, a new zone starts from the zone being entered, not
        // from the blended values (0x4D73B0 takes +0x144).
        z.start("leaderboards", a, 0.25, 0.5);
        z.advance(0.5);
        z.start("default", b, 0.25, 0.5);
        assert_eq!(z.advance(0.), Some(a));
        // A zero duration cuts.
        z.start("leaderboards", a, 0.25, 0.);
        assert_eq!(z.advance(0.), Some(a));
    }

    #[test]
    fn bounds_attribute() {
        let m = osd::Mesh {
            positions: vec![[0., 0., 0.], [2., 4., 0.]],
            normals: vec![],
            uvs: vec![],
            colors_argb: vec![],
            texcoord1: vec![],
            indices: vec![0, 1, 0],
        };
        let glow = |m: &osd::Mesh, family| {
            let mesh = mesh(m, &[0., 0., 0., 2., 4., 0.], family);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(q)) = mesh.attribute(ATTRIBUTE_BOUNDS) else {
                panic!()
            };
            q.clone()
        };
        assert_eq!(glow(&m, GD), vec![[-1., -1., 0.], [1., 1., 0.]]);
        // GMPD reads its TEXCOORD1 vector, zero without one.
        assert_eq!(glow(&m, GMPD), vec![[0.; 3]; 2]);
        let m = osd::Mesh { texcoord1: vec![[0.5, 0., 0.], [0., -1., 2.]], ..m };
        assert_eq!(glow(&m, GMPD), vec![[0.5, 0., 0.], [0., -1., 2.]]);
    }

    #[test]
    fn families() {
        let names = ["fe3d_generic.fx", "fe3d_genericGD.fx", "fe3d_genericGPD.fx", "fe3d_genericI.fx", "fe3d_genericGMPD.fx", "fe3d_genericIGMD.fx"];
        let got: Vec<_> = names.iter().map(|n| family(n)).collect();
        assert_eq!(got, [Some(GENERIC), Some(GD), Some(GPD), Some(I), Some(GMPD), Some(IGMD)]);
        assert_eq!(family("feov_colour.fx"), None);
        assert_eq!([family("fe3d_genericG.fx"), any_family("fe3d_genericG.fx")], [None, Some(GD)]);
    }
}
