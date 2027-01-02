//! Each reflecting car part samples the environment cube ([`Environment`]:
//! the dynamic cube or the track's static map, [`crate::car_reflections`]) with its material's own saved controls
//! (docs/CAR_REFLECTIONS.md): `EnvironmentColour` and `FresnelMin/Max/Power`
//! of its shader instance, as every car's `*_highLOD.pssg` saves them or the
//! original's material tuning overrides them
//! (paint, rims and metal of `carpaint_metallic`, glass of `carglass`, lamp
//! glass and pods, grills; matt parts and tyres save 0 and do not reflect).
//!
//! The original program mixes the lit colour toward the environment colour
//! by the Fresnel weight. The port draws that mix as a child of the part: the
//! same mesh again, in the transparent phase, with depth equal to the part's
//! and blend colour = env, alpha = weight. The part's own material and the
//! systems that swap it (batching, damage, lamps) are untouched; the overlay
//! follows the part's mesh (dents bend its normals), material (a cracked
//! pane), layers and visibility (a smashed pane is hidden).
//!
//! Parts of the paint program (`carpaint_metallic`) also take its gates: the
//! car's packed `main_m1` map's alpha gates the weight, its green occludes
//! the environment by `OcclusionMapScale`, and the sun's shadow darkens it.
//!
//! The original overrides the saved Fresnel and occlusion controls of every
//! material whose name starts with one of 35 names ([`Tuning`],
//! `raceload.jpk#materials.xml`, read by 0x99C300 and submitted by 0x9E7360
//! as `SpecularValues`, `MetallicSpecularValues` and `FresnelValues`). The
//! same submission sets the `SpecularValues` z and w floors that the paint
//! program adds to the occlusion and the shadow ([`FLOORS`]).
//!
//! A cracked pane reflects like an intact one through its crack-map colour
//! and alpha: the original's glass program (`car_basic` `fp_glass_windows`)
//! keeps the interpolated normal and the Fresnel weight.
//!
//! The same overlay draws the tuned sun terms of the paint and window glass
//! programs ([`Lighting`], docs/CAR_REFLECTIONS.md 1.7): the highlight
//! `SpecularValues.y · pow(sat(sun · r), SpecularValues.x)` and, on paint,
//! the metallic tint and darkening of `MetallicSpecularValues`. They replace
//! the part's own specular, which is turned off when its overlay is made.
//!
//! The paint program's gates (docs/CAR_REFLECTIONS.md 4.2): dust from the
//! packed map's red times the per-car dirt level, the scratch and damage gates from
//! the saved vertex colour (`car_materials::shader_controls`, carried as the
//! mesh's second UV set), and [`GHOST`]. The window glass program raises the
//! pane's alpha by its reflection and highlight. Lamp glass and untuned glass
//! weigh their reflection by the pane's alpha (AUTHORED).
use bevy::{
    asset::uuid_handle,
    camera::visibility::RenderLayers,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, CompareFunction,
        RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::{ShaderDefVal, ShaderRef},
};

#[path = "car_reflection_overlay/lamp_linear_trial.rs"]
pub(crate) mod lamp_linear_trial;
#[path = "car_reflection_overlay/paint_normal.rs"]
pub(crate) mod paint_normal;

const SHADER: Handle<Shader> = uuid_handle!("6f1c2d8a-41b7-4f0e-9a53-2c7e1b9d4a60");
const CUBE_TRANSFER: Handle<Shader> = uuid_handle!("3457ba41-6002-4661-922c-fcf691de2828");
/// The live timeline finish light, shared by every overlay ([`finish_light_image`]).
const FINISH_LIGHT: Handle<Image> = uuid_handle!("b6e1f0a4-7c2d-4e59-8a13-5d9c0f2e7b48");
pub(crate) const VEHICLE_DISPLAY: Handle<Image> = uuid_handle!("b8790e83-e19f-49ff-83f0-36df026d286e");
const DISPLAY_ROW_WORDS: usize = 5;
const DISPLAY_ROW_BYTES: usize = DISPLAY_ROW_WORDS * size_of::<f32>();
const DISPLAY_ROWS: usize = 256; // The replay format supports at most 255 cars.

/// A car material's saved reflection controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub colour: Vec3,
    pub power: f32,
    pub min: f32,
    pub max: f32,
    /// `OcclusionMapScale` of a paint-program part, `None` for other programs.
    pub paint: Option<f32>,
    /// The paint program's `SpecularValues` z (occlusion) and w (shadow)
    /// floors: [`FLOORS`] for a tuned material, 0 otherwise.
    pub floors: Vec2,
    /// The tuned sun terms of a paint or window glass program part.
    pub lighting: Option<Lighting>,
    source_surface: Option<SourceSurface>,
    glass_dust: bool,
    diffuse_sampler: DiffuseSampler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum DiffuseSampler {
    Paint,
    RepeatTrilinear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceSurface {
    Sidewall,
    Tread,
    Disc,
    Matte,
    /// Bright parts without the paint program: the chrome bumpers of the old
    /// Mustang, some grilles and mirrors.
    Metal,
}

/// The materials of lamp housings. Side lamps, badges and letters on the body
/// wear them too, and the low models use another of the three than the high.
pub(crate) fn lamp_pod(name: &str) -> bool {
    matches!(name.trim(), "Head Lights Pod" | "Rear Lights Pod" | "Lights Pod Matt")
}

impl SourceSurface {
    fn for_material(name: &str, group: &[u8]) -> Option<Self> {
        match (name.trim(), group) {
            ("Tyre Wall", b"car.fx") => Some(Self::Sidewall),
            ("Tyre Tread", b"car.fx") => Some(Self::Tread),
            // The lamp program with the lamp maps. `lamp_linear_trial` draws the
            // lamps themselves; this is for the parts on the body: side lamps,
            // badges, letters, fuel caps, and the wire of grilles.
            (name, b"car_light_pod.fx") if matches!(name, "Discs" | "Grills") || lamp_pod(name) => Some(Self::Disc),
            ("Matt", b"car.fx") => Some(Self::Matte),
            ("Shiny Metal" | "Bare Metal" | "Chrome", b"car.fx") => Some(Self::Metal),
            _ => None,
        }
    }

    fn program(self) -> f32 {
        match self {
            Self::Sidewall => 3.,
            Self::Tread => 4.,
            Self::Disc => 5.,
            Self::Matte => 6.,
            Self::Metal => 7.,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum GeneralMap {
    WheelPacked,
    TreadPacked,
    TreadNormal,
    DiscPacked,
    DiscNormal,
    Scratch,
    DiscEmissive,
    GlassDust,
    LowTreadDiffuse,
    LowDiscDiffuse,
    LowSuspensionDiffuse,
}

const GENERAL_MAPS: [&str; 11] = [
    "wheel_tm_m1", "tread_tm_m1", "tread_tm_nm", "lights_m1", "lights_nm", "main_sc",
    "lights_on", "glass_m1", "tread_tm", "lights", "susp",
];

impl GeneralMap {
    /// The map's name after the car's.
    pub(crate) fn suffix(self) -> &'static str {
        GENERAL_MAPS[self as usize]
    }
}

pub(crate) type GeneralBanks<T> = Vec<[[Option<T>; 2]; GENERAL_MAPS.len()]>;

/// A tuned material's sun terms (0x9E7360 submits them from its record):
/// the paint program (`carpaint_metallic`) and the window glass program
/// (`carglass`) light with them; docs/CAR_REFLECTIONS.md 1.7.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    /// `SpecularValues` x and y: the highlight's power and strength.
    pub specular: Vec2,
    /// `MetallicSpecularValues` x, y and z: the metallic tint's power, its
    /// scale of the diffuse colour and the falloff of the metallic darkening.
    pub metallic: Vec3,
}

/// The `SpecularValues` z and w that 0x9E7360 submits with a tuned
/// material: the vehicle manager's +4 and +0, which its constructor 0xA135C0
/// sets to 0.25 and 0.5 (only the debug material editor changes them).
pub const FLOORS: Vec2 = Vec2::new(0.25, 0.5);

/// The 35 material names the original tunes (the table at 0xE4FD58), in its
/// order.
const TUNED: [&str; 35] = [
    "Car Body Paint",
    "Matt",
    "Head Lights Pod",
    "Rear Lights Pod",
    "Lights Pod Matt",
    "Head Lights Glass",
    "Rear Lights Glass",
    "Shiny Metal",
    "Bare Metal",
    "Car Body Carbon Fibre",
    "Discs",
    "Car Body Plastic",
    "Suspension",
    "Aerials",
    "Window Glass",
    "Cabin",
    "Grills",
    "Grills Glass",
    "Wheel",
    "Tyre Wall",
    "Tyre Tread",
    "Chrome",
    "carbon fibre",
    "Leather",
    "dials",
    "Shiny Painted Metal",
    "shiny plastic",
    "dials dials dials dials dials matt",
    "dials shny dials shiny",
    "dials shny dials shiny low spec",
    "interior glass windows",
    "mirror",
    "bare metal bare",
    "matt clipping shader",
    "shiny clipping shader",
];

/// A tuning record's fields, as 0x99C300 reads them from each `param`.
const FIELDS: [&str; 9] = [
    "specularHighlightPower",
    "specularHighlightStrength",
    "metallicSpecularPower",
    "metallicSpecularScale",
    "metallicFalloff",
    "occlusionMapScale",
    "fresnelPower",
    "fresnelMin",
    "fresnelMax",
];

/// 0x99C300's record before it reads a name's element.
const FALLBACK: [f32; 9] = [300., 64., 10., 4., 0.2, 1., 2., 0.1, 0.9];

/// The original's car material tuning, `raceload.jpk#materials.xml`.
///
/// 0x99C300 reads one nine-field record per name of [`TUNED`] from the root
/// `materials` element's children of that name (spaces as underscores) and
/// sets the vehicle manager's reload flag (+0x558, also set by its
/// constructor). 0x9E7360, called every frame by the vehicle manager's update
/// (0xA10310), sees the flag and, for every material of the 20 cars whose
/// name starts with a tuned name (case-insensitive, the first in table
/// order), submits `SpecularValues` (highlight power and strength,
/// [`FLOORS`]), `MetallicSpecularValues` and `FresnelValues` (power, min,
/// max) to it, then clears the flag.
///
/// [I] The cars are loaded when the flag is consumed: the update does not
/// tick during the race load.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning(pub [[f32; 9]; 35]);

impl Tuning {
    /// From the installation's `raceload.jpk`.
    pub fn read(root: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        use grid_formats::{binxml, jpk};
        let bytes = grid_formats::game_fs::read(root.join("raceload.jpk"))?;
        let archive = jpk::inspect(&bytes)?;
        let entry = (archive.entries.iter())
            .find(|e| e.name == b"materials.xml")
            .ok_or("raceload.jpk lacks materials.xml")?;
        if entry.uncompressed_size as usize != entry.stored_data.len() {
            return Err("compressed materials.xml unsupported".into());
        }
        Self::parse(&binxml::read(&bytes[entry.stored_data.clone()])?)
    }

    /// From the decoded document, as 0x99C300 reads it: later elements and
    /// params override earlier ones.
    pub fn parse(
        document: &grid_formats::binxml::Document,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let elements = &document.elements;
        let root = (elements.iter())
            .find(|e| e.parent.is_none())
            .filter(|e| e.name == "materials")
            .ok_or("materials.xml's root is not `materials`")?;
        let named = |range: std::ops::Range<usize>, name: String| {
            range.filter(move |&i| elements[i].name == name)
        };
        let mut records = [FALLBACK; 35];
        for (record, name) in records.iter_mut().zip(TUNED) {
            for material in named(root.children.clone(), name.replace(' ', "_")) {
                for param in named(elements[material].children.clone(), "param".into()) {
                    for &(key, value) in &elements[param].attributes {
                        if let Some(k) = FIELDS.iter().position(|f| *f == key) {
                            record[k] = value.trim().parse()?;
                        }
                    }
                }
            }
        }
        Ok(Self(records))
    }

    /// The record 0x9E7360 submits to a material of this name, if any.
    pub fn record(&self, material: &str) -> Option<[f32; 9]> {
        let bytes = material.as_bytes();
        let i = TUNED.iter().position(|t| {
            bytes.len() >= t.len() && bytes[..t.len()].eq_ignore_ascii_case(t.as_bytes())
        })?;
        Some(self.0[i])
    }
}

/// Where an overlay sorts among the transparent draws (Bevy sorts by the
/// mesh's bounds centre plus the material's bias). The original reflects in
/// each part's own program, so an opaque part's reflection is in place before
/// any glass is blended over it: its overlay goes before every transparent
/// draw. Sorted by bounds centres instead, a pane in front and the cabin,
/// cage or lamp reflector behind it swapped order with small camera moves,
/// and the reflection was laid over the glass. A blended pane's overlay comes
/// just after the pane.
fn sort_bias(alpha: Option<AlphaMode>) -> f32 {
    match alpha {
        Some(AlphaMode::Opaque | AlphaMode::Mask(_)) | None => -1.0e6,
        Some(_) => 0.01,
    }
}

/// Diagnostic `GRID_CAR_REFLECTIONS_PAINT=x,y,z,w`: the paint gates' share
/// of the alpha gate, occlusion scale and the two floors, for comparisons
/// with original frames (docs/CAR_REFLECTIONS.md 4.2).
fn paint_override() -> Option<Vec4> {
    let text = crate::dev::var("GRID_CAR_REFLECTIONS_PAINT").ok()?;
    let v: Vec<f32> = text.split(',').filter_map(|t| t.trim().parse().ok()).collect();
    (v.len() == 4).then(|| Vec4::new(v[0].max(1e-3), v[1], v[2], v[3]))
}

impl Controls {
    /// Whether the part is a grille of the lamp program: its alpha test leaves
    /// only the wire. One car's grilles have the body's program and stay solid.
    pub(crate) fn cut_out_grille(&self, name: &str) -> bool {
        name.trim() == "Grills" && self.source_surface == Some(SourceSurface::Disc)
    }

    /// Whether the source finish may cover a part of this alpha mode: solid
    /// ones, and the lamp program's cut-out plates.
    fn covers(&self, alpha: AlphaMode) -> bool {
        alpha == AlphaMode::Opaque
            || matches!(alpha, AlphaMode::Mask(_)) && self.source_surface == Some(SourceSurface::Disc)
    }

    pub(crate) fn disc_emissive_map(&self) -> Option<GeneralMap> {
        (self.source_surface == Some(SourceSurface::Disc)).then_some(GeneralMap::DiscEmissive)
    }

    pub(crate) fn for_material(
        name: &str,
        group: &[u8],
        values: &std::collections::BTreeMap<&[u8], Vec<f32>>,
        tuning: Option<[f32; 9]>,
    ) -> Option<Self> {
        let Some(surface) = SourceSurface::for_material(name, group) else {
            let mut controls = Self::from_constants(group, values, tuning)?;
            if group == b"carpaint_metallic.fx" && name.trim() == "Wheel" {
                controls.diffuse_sampler = DiffuseSampler::RepeatTrilinear;
            }
            return Some(controls);
        };
        let record = tuning?;
        let colour = match values.get(b"EnvironmentColour".as_slice()).map(Vec::as_slice) {
            Some([r, g, b, ..]) => Vec3::new(*r, *g, *b),
            _ => Vec3::ZERO,
        };
        Some(Self {
            colour,
            power: record[6],
            min: record[7],
            max: record[8],
            paint: Some(record[5]),
            floors: FLOORS,
            lighting: Some(Lighting {
                specular: Vec2::new(record[0], record[1]),
                metallic: Vec3::ZERO,
            }),
            source_surface: Some(surface),
            glass_dust: false,
            diffuse_sampler: match surface {
                SourceSurface::Sidewall | SourceSurface::Tread | SourceSurface::Disc =>
                    DiffuseSampler::RepeatTrilinear,
                SourceSurface::Matte | SourceSurface::Metal => DiffuseSampler::Paint,
            },
        })
    }

    pub(crate) fn general_packed_map(self, name: &str) -> Option<GeneralMap> {
        match self.source_surface {
            Some(SourceSurface::Sidewall) => Some(GeneralMap::WheelPacked),
            Some(SourceSurface::Tread) => Some(GeneralMap::TreadPacked),
            Some(SourceSurface::Disc) => Some(GeneralMap::DiscPacked),
            None if self.paint.is_some() && name.trim() == "Wheel" => Some(GeneralMap::WheelPacked),
            None if self.glass_dust && matches!(name.trim(), "Window Glass" | "Grills Glass") => {
                Some(GeneralMap::GlassDust)
            }
            _ => None,
        }
    }

    pub(crate) fn general_normal_map(self, tread_normals: bool) -> Option<GeneralMap> {
        match self.source_surface {
            Some(SourceSurface::Tread) if tread_normals => Some(GeneralMap::TreadNormal),
            Some(SourceSurface::Disc) => Some(GeneralMap::DiscNormal),
            _ => None,
        }
    }

    pub(crate) fn ordinary_source_finish(self, role: &str) -> bool {
        self.source_surface.is_some()
            || (self.paint.is_some() && matches!(role.trim(), "Wheel" | "Bare Metal" | "Shiny Metal"))
    }

    pub(crate) fn low_general_diffuse(self) -> Option<GeneralMap> {
        match self.source_surface {
            Some(SourceSurface::Tread) => Some(GeneralMap::LowTreadDiffuse),
            Some(SourceSurface::Disc) => Some(GeneralMap::LowDiscDiffuse),
            _ => None,
        }
    }

    /// What the program does to the colour map at every angle and in every
    /// light, for `car_baked_shading`; `None` without a packed map.
    pub(crate) fn baked(self, role: &str) -> Option<crate::car_baked_shading::Shade> {
        let occlusion = self.paint?;
        // Tyres, discs and the matte underbody have no metal term. Body paint
        // mostly mirrors the sky, which gives back what the terms take away.
        let metal = self.source_surface.is_none() && self.ordinary_source_finish(role);
        let paint = self.lighting.filter(|_| metal);
        Some(crate::car_baked_shading::Shade::new(
            occlusion,
            self.floors.x,
            paint.map(|l| (l.metallic.z, self.min, self.max, self.colour.max_element())),
        ))
    }

    /// From a shader instance's constants and, for a tuned material, its
    /// [`Tuning`] record. Glass can still respond to dirt and light without
    /// a cube reflection.
    pub fn from_constants(
        group: &[u8],
        values: &std::collections::BTreeMap<&[u8], Vec<f32>>,
        tuned: Option<[f32; 9]>,
    ) -> Option<Self> {
        let scalar = |name: &[u8]| match values.get(name).map(Vec::as_slice) {
            Some([v]) => Some(*v),
            _ => None,
        };
        let colour = match values.get(b"EnvironmentColour".as_slice()).map(Vec::as_slice) {
            Some([r, g, b, ..]) => Vec3::new(*r, *g, *b),
            _ => return None,
        };
        let paint = group == b"carpaint_metallic.fx";
        let lit = paint || group == b"carglass.fx";
        let controls = match tuned {
            Some(r) => Self {
                colour,
                power: r[6],
                min: r[7],
                max: r[8],
                paint: paint.then_some(r[5]),
                floors: FLOORS,
                lighting: lit.then(|| Lighting {
                    specular: Vec2::new(r[0], r[1]),
                    metallic: Vec3::new(r[2], r[3], r[4]),
                }),
                source_surface: None,
                glass_dust: group == b"carglass.fx",
                diffuse_sampler: DiffuseSampler::Paint,
            },
            None => Self {
                colour,
                power: scalar(b"FresnelPower")?,
                min: scalar(b"FresnelMin")?,
                max: scalar(b"FresnelMax")?,
                // The loader's fallback scale is 1 (0x99C300).
                paint: paint.then(|| scalar(b"OcclusionMapScale").unwrap_or(1.)),
                floors: Vec2::ZERO,
                lighting: None,
                source_surface: None,
                glass_dust: group == b"carglass.fx",
                diffuse_sampler: DiffuseSampler::Paint,
            },
        };
        // A zero environment contribution only disables the cube term.
        // Carglass still applies its own diffuse, dust and sun response.
        (controls.glass_dust || controls.has_cube_reflection()).then_some(controls)
    }

    fn has_cube_reflection(self) -> bool {
        self.colour.max_element() > 0. && self.min.max(self.max) > 0.
    }
}

/// `GhostCarValues` (x output alpha, z glass alpha raise, w shadow floor):
/// 0xA14540 sets (1, 1, 1, 0) and the per-vehicle loop 0xA18460 rewrites it
/// only while the car's render record fades it out (x = 1 - fade, w = 1 while
/// x < 1). The port has no faded car (its reset ghost is collision-only), so
/// every car draws with the initial value.
pub const GHOST: Vec4 = Vec4::new(1., 1., 1., 0.);

/// How a reflecting car material responds.
#[derive(Clone, Debug)]
pub struct Response {
    pub controls: Controls,
    /// The part's alpha weighs its reflection (glass).
    pub glass: bool,
    /// Validated source programs that also run without the full track grade.
    pub(crate) ordinary_source: bool,
    /// Its car's packed body paint map, linear.
    pub mask: Option<Handle<Image>>,
    /// Wheel, light or glass packed maps from the model's high and low general banks.
    pub(crate) general_masks: Option<[Option<Handle<Image>>; 2]>,
    /// Body scratch or disc emission atlas (mutually exclusive), high then low.
    pub(crate) detail_maps: [Option<Handle<Image>>; 2],
    /// General-bank S1 atlases of this material's model, high then low.
    pub(crate) paint_normals: [Option<Handle<Image>>; 2],
    /// Encoded S0 atlas from the low model or this opponent's own low livery.
    pub(crate) low_diffuse: Option<Handle<Image>>,
}

impl Response {
    /// The response of a lamp that has its own signal: only the reflection
    /// over its material. The lamp program here has no emission of its own and
    /// would hide the light where `lamp_linear_trial` does not draw the lamp.
    pub(crate) fn on_a_lamp(self) -> Option<Self> {
        if self.controls.source_surface != Some(SourceSurface::Disc) {
            return Some(self);
        }
        let controls = Controls {
            paint: None,
            lighting: None,
            source_surface: None,
            diffuse_sampler: DiffuseSampler::Paint,
            ..self.controls
        };
        controls.has_cube_reflection().then_some(Self {
            controls,
            glass: self.glass,
            ordinary_source: false,
            mask: None,
            general_masks: None,
            detail_maps: [None, None],
            paint_normals: [None, None],
            low_diffuse: None,
        })
    }

    fn packed_map(&self, low: bool) -> Option<Handle<Image>> {
        match &self.general_masks {
            Some(banks) => banks[usize::from(low)].clone(),
            None => self.mask.clone(),
        }
    }

    fn glass_dust(&self, low: bool) -> Option<&Handle<Image>> {
        (self.glass && self.controls.glass_dust).then_some(())?;
        self.general_masks.as_ref()?[usize::from(low)].as_ref()
    }
}

#[cfg(test)]
#[test]
fn wheel_programs_route_their_own_packed_maps() {
    let values = std::collections::BTreeMap::new();
    let mut tuning = FALLBACK;
    tuning[5] = 0.49;
    let tread = Controls::for_material("Tyre Tread", b"car.fx", &values, Some(tuning)).unwrap();
    let wall = Controls::for_material("Tyre Wall", b"car.fx", &values, Some(tuning)).unwrap();
    assert_eq!(tread.paint, Some(0.49));
    let disc = Controls::for_material("Discs", b"car_light_pod.fx", &values, Some(tuning)).unwrap();
    let matte = Controls::for_material("Matt", b"car.fx", &values, Some(tuning)).unwrap();
    let name = |map: Option<GeneralMap>| map.map(|slot| GENERAL_MAPS[slot as usize]);
    assert_eq!(name(tread.general_packed_map("Tyre Tread")), Some("tread_tm_m1"));
    assert_eq!(name(wall.general_packed_map("Tyre Wall")), Some("wheel_tm_m1"));
    assert_eq!(name(disc.general_packed_map("Discs")), Some("lights_m1"));
    assert_eq!(name(disc.general_normal_map(false)), Some("lights_nm"));
    assert_eq!(name(disc.disc_emissive_map()), Some("lights_on"));
    assert_eq!(name(tread.disc_emissive_map()), None);
    // A side lamp or a badge on the body has the discs' program and maps.
    let lamp = Controls::for_material("Lights Pod Matt", b"car_light_pod.fx", &values, Some(tuning)).unwrap();
    assert_eq!((lamp.source_surface, lamp.paint), (Some(SourceSurface::Disc), Some(0.49)));
    assert_eq!(name(lamp.general_packed_map("Lights Pod Matt")), Some("lights_m1"));
    assert!(lamp.ordinary_source_finish("Lights Pod Matt"));
    // Its letters and badges are cut out; nothing else masked is covered.
    assert!(lamp.covers(AlphaMode::Opaque) && lamp.covers(AlphaMode::Mask(0.5)) && !lamp.covers(AlphaMode::Blend));
    assert!(wall.covers(AlphaMode::Opaque) && !wall.covers(AlphaMode::Mask(0.5)));
    assert!(!paint_normal::body_atlas_role(b"Lights Pod Matt"));
    // The low models put the same letters into the lamps' own materials.
    for pod in ["Head Lights Pod", "Rear Lights Pod"] {
        assert_eq!(SourceSurface::for_material(pod, b"car_light_pod.fx"), Some(SourceSurface::Disc));
        assert_eq!(SourceSurface::for_material(pod, b"car.fx"), None);
        assert!(lamp_pod(pod));
    }
    assert!(!lamp_pod("Discs") && !lamp_pod("Rear Lights Glass"));
    // A grille's wire has the same program and is cut out, without a
    // reflection of its own; one with the body's program stays solid.
    let mut dull = tuning;
    dull[7..=8].fill(0.);
    let grille = Controls::for_material("Grills", b"car_light_pod.fx", &values, Some(dull)).unwrap();
    assert!(grille.cut_out_grille("Grills") && !grille.cut_out_grille("Discs"));
    assert!(grille.covers(AlphaMode::Mask(0.5)) && !grille.has_cube_reflection());
    assert_eq!(name(grille.general_packed_map("Grills")), Some("lights_m1"));
    assert_eq!(SourceSurface::for_material("Grills", b"car.fx"), None);
    assert!(!disc.cut_out_grille("Discs"));
    assert_eq!(name(tread.low_general_diffuse()), Some("tread_tm"));
    assert_eq!(name(disc.low_general_diffuse()), Some("lights"));
    assert_eq!(name(wall.low_general_diffuse()), None);
    assert_eq!(name(matte.general_packed_map("Matt")), None);
    assert_eq!(name(wall.general_normal_map(true)), None);
    // A chrome bumper takes the body's own maps and the reflecting program.
    let metal = Controls::for_material("Shiny Metal", b"car.fx", &values, Some(tuning)).unwrap();
    assert_eq!((metal.source_surface, metal.paint), (Some(SourceSurface::Metal), Some(0.49)));
    assert_eq!(name(metal.general_packed_map("Shiny Metal")), None);
    assert!(paint_normal::body_atlas_role(b"Shiny Metal"));
    assert!(include_str!("car_reflection_overlay.wgsl").contains("program == 5.0 || program == 7.0"));
    assert!(Controls::for_material("Tyre Tread", b"custom.fx", &values, Some(tuning)).is_none());
    assert!(tread.ordinary_source_finish("Tyre Tread"));
    assert!(matte.ordinary_source_finish("Matt"));
    let paint_values = std::collections::BTreeMap::from([(b"EnvironmentColour".as_slice(), vec![1.; 3])]);
    tuning[8] = 0.1;
    let metallic = Controls::for_material("Wheel", b"carpaint_metallic.fx", &paint_values, Some(tuning)).unwrap();
    assert!(metallic.ordinary_source_finish("Wheel"));
    assert!(metallic.ordinary_source_finish("Bare Metal"));
    assert!(!metallic.ordinary_source_finish("Car Body Paint"));
    for role in ["Window Glass", "Grills Glass"] {
        let glass = Controls::for_material(role, b"carglass.fx", &paint_values, Some(tuning)).unwrap();
        assert_eq!(name(glass.general_packed_map(role)), Some("glass_m1"));
        let other = Controls::for_material(role, b"car.fx", &paint_values, Some(tuning)).unwrap();
        assert!(other.general_packed_map(role).is_none());
    }
    let mut unreflective = tuning;
    unreflective[7..=8].fill(0.);
    for role in ["Window Glass", "Grills Glass"] {
        let glass = Controls::for_material(role, b"carglass.fx", &paint_values, Some(unreflective)).unwrap();
        assert!(!glass.has_cube_reflection());
        assert_eq!(name(glass.general_packed_map(role)), Some("glass_m1"));
    }
    assert!(Controls::for_material("Grills", b"car.fx", &paint_values, Some(unreflective)).is_none());

    let mut images = Assets::<Image>::default();
    let body = images.add(Image::default());
    let high = images.add(Image::default());
    let low = images.add(Image::default());
    let mut response = Response {
        controls: wall,
        glass: false,
        ordinary_source: true,
        mask: Some(body),
        general_masks: Some([Some(high.clone()), Some(low.clone())]),
        detail_maps: [None, None],
        paint_normals: [None, None],
        low_diffuse: None,
    };
    assert_eq!(response.packed_map(false), Some(high));
    assert_eq!(response.packed_map(true), Some(low));
    response.general_masks.as_mut().unwrap()[1] = None;
    assert_eq!(response.packed_map(true), None);

    // A lamp with a signal keeps the plain reflection over its glowing material.
    let coloured = std::collections::BTreeMap::from([(b"EnvironmentColour".as_slice(), vec![0.5; 3])]);
    let pod = |values| Controls::for_material("Rear Lights Pod", b"car_light_pod.fx", values, Some(tuning)).unwrap();
    let plain = Controls::from_constants(b"car_light_pod.fx", &coloured, Some(tuning)).unwrap();
    response.controls = pod(&coloured);
    let lamp = response.clone().on_a_lamp().unwrap();
    assert_eq!(lamp.controls, plain);
    assert!(!lamp.ordinary_source && lamp.packed_map(false).is_none() && lamp.low_diffuse.is_none());
    response.controls = pod(&values);
    assert!(response.clone().on_a_lamp().is_none(), "no reflection, no overlay");
    response.controls = wall;
    assert!(response.on_a_lamp().unwrap().ordinary_source, "other parts stay as they are");
}

#[cfg(test)]
#[test]
fn shared_diffuse_image_keeps_the_materials_sampler() {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::TextureFormat;

    let values = std::collections::BTreeMap::from([(
        b"EnvironmentColour".as_slice(),
        vec![0.5; 3],
    )]);
    for (name, group) in [
        ("Wheel", b"carpaint_metallic.fx".as_slice()),
        ("Tyre Wall", b"car.fx".as_slice()),
        ("Tyre Tread", b"car.fx".as_slice()),
        ("Discs", b"car_light_pod.fx".as_slice()),
    ] {
        let controls = Controls::for_material(name, group, &values, Some(FALLBACK)).unwrap();
        assert_eq!(controls.diffuse_sampler, DiffuseSampler::RepeatTrilinear);
    }

    let mut textures = Assets::<Image>::default();
    let mut source = Image {
        data: Some(vec![127; 4]),
        sampler: ImageSampler::Descriptor(ImageSamplerDescriptor {
            anisotropy_clamp: 16,
            ..ImageSamplerDescriptor::linear()
        }),
        ..Default::default()
    };
    source.texture_descriptor.format = TextureFormat::Rgba8UnormSrgb;
    let original = textures.add(source);
    let mut cache = OverlayCache::default();
    let mut encoded = |sampling| encoded_diffuse(&mut cache.encoded, &mut textures, &original, sampling).unwrap();
    let paint = encoded(DiffuseSampler::Paint);
    let wheel = encoded(DiffuseSampler::RepeatTrilinear);
    assert_eq!(wheel, encoded(DiffuseSampler::RepeatTrilinear));
    assert_ne!(paint, wheel);
    assert_eq!(textures.get(&original).unwrap().texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
    for (handle, address, anisotropy) in [
        (paint, ImageAddressMode::ClampToEdge, 4),
        (wheel, ImageAddressMode::Repeat, 1),
    ] {
        let image = textures.get(&handle).unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(image.data.as_deref(), Some([127; 4].as_slice()));
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            panic!("native diffuse sampling was not assigned");
        };
        assert_eq!(sampler.address_mode_u, address);
        assert_eq!(sampler.address_mode_v, address);
        assert_eq!(sampler.anisotropy_clamp, anisotropy);
        assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
        assert_eq!(sampler.mag_filter, ImageFilterMode::Linear);
        assert_eq!(sampler.mipmap_filter, ImageFilterMode::Linear);
    }
}

/// Exterior cabin glass uses the window program also used by the native DLAA filter.
pub(crate) fn is_exterior_window(label: &str) -> bool {
    crate::part_model(label).is_some()
        && label
            .split_once('/')
            .is_some_and(|(_, material)| material == "Window Glass")
}

#[derive(Component)]
pub(crate) struct ExteriorWindow;

/// `Grills Glass` uses carglass optics without joining the window-only temporal pass.
#[derive(Component)]
pub(crate) struct ExteriorGrill;

impl ExteriorGrill {
    pub(crate) fn attach(entity: &mut EntityCommands<'_>, material: &str) {
        if crate::part_model(material).is_some()
            && material.split_once('/').is_some_and(|(_, role)| role == "Grills Glass")
        {
            entity.insert(Self);
        }
    }
}

/// The base level's mean alpha (the reflection gate) and green (occlusion),
/// and the share of texels whose alpha opens the gate fully (≥ 0.5).
fn log_mask(car: usize, dds: &[u8]) {
    let word = |i: usize| u32::from_le_bytes(dds[i..i + 4].try_into().unwrap()) as usize;
    let texels = word(12) * word(16);
    let Some(base) = dds.get(128..128 + texels * 4) else {
        return;
    };
    let (mut a, mut g, mut open) = (0u64, 0u64, 0usize);
    for p in base.as_chunks::<4>().0 {
        g += u64::from(p[1]);
        a += u64::from(p[3]);
        open += usize::from(p[3] >= 128);
    }
    let n = texels.max(1) as f64;
    println!(
        "car_reflections paint_mask car={car} mean_alpha={:.3} mean_green={:.3} alpha_open={:.3}",
        a as f64 / n / 255.,
        g as f64 / n / 255.,
        open as f64 / n
    );
}

/// Reflecting car materials by their Bevy material.
#[derive(Resource, Default)]
pub struct Reflective(pub HashMap<AssetId<StandardMaterial>, Response>);

/// Each car's packed paint map (`main_m1`) staged at load by car index. Green
/// and alpha keep their place; the shared re-encoding swaps red and blue.
#[derive(Resource, Default)]
pub struct Masks {
    body: crate::body_occlusion::Prepared,
    normals: paint_normal::Banks,
    general: GeneralBanks<Vec<u8>>,
    low_liveries: Vec<std::collections::BTreeMap<String, Vec<u8>>>,
}

fn limit_body_diffuse_sampler(sampler: &mut bevy::image::ImageSampler) {
    if let bevy::image::ImageSampler::Descriptor(descriptor) = sampler {
        descriptor.address_mode_u = bevy::image::ImageAddressMode::ClampToEdge;
        descriptor.address_mode_v = bevy::image::ImageAddressMode::ClampToEdge;
        descriptor.anisotropy_clamp = descriptor.anisotropy_clamp.min(4);
    }
}

fn repeat_trilinear_sampler() -> bevy::image::ImageSampler {
    use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};

    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.set_address_mode(ImageAddressMode::Repeat);
    ImageSampler::Descriptor(sampler)
}

impl Masks {
    /// Every car's own map; none (the paint gates open) when one is missing.
    pub fn prepare(
        root: &std::path::Path,
        car: &crate::Car,
        field: &crate::Field,
        livery_origins: &[Option<crate::car_load::LiveryOrigin>],
        planar: bool,
    ) -> Self {
        let raw = |dds: &[u8]| crate::body_occlusion::derive_with(dds, |p| p);
        let packed = match crate::body_occlusion::prepare_with(car, field, raw) {
            Ok(prepared) => prepared,
            Err(error) => {
                println!("car_reflections paint_masks=none reason={error}");
                Default::default()
            }
        };
        Self {
            body: packed,
            normals: paint_normal::Banks::prepare(root, field),
            general: Self::prepare_general(root, car, field, planar),
            low_liveries: crate::car_load::low_livery_banks(root, car, field, livery_origins, planar),
        }
    }

    /// A model's body normal map from its high bank, before the upload.
    pub(crate) fn normal(&self, model: usize) -> Option<Vec<u8>> {
        self.normals.high(model).map(<[u8]>::to_vec)
    }

    pub(crate) fn upload_normals(&mut self, images: &mut Assets<Image>) -> Vec<[Option<Handle<Image>>; 2]> {
        self.normals.upload(images)
    }

    fn prepare_general(
        root: &std::path::Path,
        car: &crate::Car,
        field: &crate::Field,
        planar: bool,
    ) -> GeneralBanks<Vec<u8>> {
        use grid_formats::{pssg, texture};

        field.models.iter().enumerate().map(|(index, model)| {
            let ids = GENERAL_MAPS.map(|suffix| model.texture(suffix));
            let low = car.low_lods.get(index).filter(|lod| !lod.parts.is_empty()).and_then(|_| {
                crate::read(&root.join(model.file("_gen_low.pssg"))).ok()
            });
            let low = low.as_deref().and_then(|bytes| pssg::read_tree(bytes).ok())
                .and_then(|tree| {
                    let names = ids.each_ref().map(|id| id.as_bytes());
                    let requested = if planar { &names[..] } else { &names[..GeneralMap::LowSuspensionDiffuse as usize] };
                    let textures = texture::read_named(&tree, requested).ok()?;
                    Some(ids.each_ref().map(|id| {
                        let mut matches = textures.iter().filter(|texture| texture.id == id.as_bytes());
                        let map = matches.next()?;
                        matches.next().is_none().then(|| {
                            if id == &ids[GeneralMap::GlassDust as usize] {
                                crate::texture_upload::packed_lamp_dds(map)
                            } else {
                                map.validated_dds().0
                            }
                        })
                    }))
                }).unwrap_or_default();
            let mut low = low.into_iter();
            std::array::from_fn(|slot| {
                let id = &ids[slot];
                let key = if car.track {
                    format!("{}{id}", crate::car_load::model_prefix(index))
                } else {
                    id.clone()
                };
                let high = if slot < GeneralMap::LowTreadDiffuse as usize {
                    car.textures.get(&key).cloned()
                } else {
                    None
                };
                [high, low.next().flatten()]
            })
        }).collect()
    }

    pub(crate) fn upload_general(&mut self, images: &mut Assets<Image>) -> GeneralBanks<Handle<Image>> {
        let sampler = repeat_trilinear_sampler();
        std::mem::take(&mut self.general).into_iter().map(|maps| {
            maps.map(|tiers| tiers.map(|dds| {
                let image = crate::texture_upload::image_linear(
                    &dds?, sampler.clone(), bevy::asset::RenderAssetUsages::RENDER_WORLD,
                ).ok()?;
                Some(images.add(image))
            }))
        }).collect()
    }

    pub(crate) fn low_liveries_mut(&mut self) -> &mut [std::collections::BTreeMap<String, Vec<u8>>] {
        &mut self.low_liveries
    }

    pub(crate) fn upload_low_liveries(
        &mut self,
        images: &mut Assets<Image>,
        mut body_sampler: bevy::image::ImageSampler,
    ) -> Vec<std::collections::BTreeMap<String, Handle<Image>>> {
        limit_body_diffuse_sampler(&mut body_sampler);
        let repeat = repeat_trilinear_sampler();
        std::mem::take(&mut self.low_liveries).into_iter().enumerate().map(|(i, bank)| {
            bank.into_iter().filter_map(|(key, dds)| {
                let sampler = if key.ends_with("_main.tga") { &body_sampler } else { &repeat };
                let image = crate::texture_upload::image_linear(
                    &dds, sampler.clone(), bevy::asset::RenderAssetUsages::RENDER_WORLD,
                ).ok()?;
                let info = &image.texture_descriptor;
                println!(
                    "source_vehicle_diffuse low_livery car={i} key={key} format={:?} mips={} extent={:?}",
                    info.format, info.mip_level_count, info.size
                );
                Some((key, images.add(image)))
            }).collect()
        }).collect()
    }

    /// Upload the per-car body packed map with the same linear-data sampler as
    /// the general maps. Its D3D9 sampler is independent of the livery diffuse.
    pub fn upload(
        &mut self,
        images: &mut Assets<Image>,
    ) -> std::collections::BTreeMap<usize, Handle<Image>> {
        let sampler = repeat_trilinear_sampler();
        self.body
            .drain()
            .into_iter()
            .filter_map(|(car, dds)| {
                log_mask(car, &dds);
                let image = crate::texture_upload::image_linear(
                    &dds,
                    sampler.clone(),
                    bevy::asset::RenderAssetUsages::RENDER_WORLD,
                )
                .ok()?;
                println!(
                    "car_reflections authored_packed car={car} format={:?} mips={} sampler={:?}",
                    image.texture_descriptor.format,
                    image.texture_descriptor.mip_level_count,
                    image.sampler
                );
                Some((car, images.add(image)))
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Resource, ShaderType)]
pub(crate) struct SourceFinishLight {
    sun: Vec4,
    back: Vec4,
    ambient: Vec4,
    direction: Vec4,
}

#[derive(Resource)]
struct FullSourceFinish;

impl SourceFinishLight {
    /// The sun's, the back light's and the ambient colour and the sine of the
    /// sun's height, for `car_baked_shading`.
    pub(crate) fn terms(&self) -> ([Vec3; 3], f32) {
        ([self.sun, self.back, self.ambient].map(Vec4::truncate), self.direction.y)
    }

    fn new(rgb: crate::effective_lighting::EffectiveLighting, direction: [f32; 3],
           shadow: f32, timeline: bool) -> Self {
        Self {
            sun: Vec3::from_array(rgb.sun).extend(shadow),
            back: Vec3::from_array(rgb.back).extend(if timeline { 1. } else { 0. }),
            ambient: Vec3::from_array(rgb.ambient).extend(0.),
            direction: Vec3::from_array(direction).extend(1.),
        }
    }

    pub(crate) fn from_static(
        raw: &grid_formats::track_environment::Lighting,
        mode: grid_tools::time_of_day::Mode,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (_, rgb) = crate::effective_lighting::PackedLighting::from_static(raw)?
            .resolve(mode, None, 0.)?;
        let [height_degrees, rotation_degrees] = raw.sun().ok_or("source vehicle light missing sun")?;
        let sun = grid_formats::track_lighting::Sun { height_degrees, rotation_degrees };
        let shadow = raw.scalar("shadow_strength").unwrap_or(1.).clamp(0., 1.);
        Ok(Self::new(rgb, sun.direction_to_light(), shadow, false))
    }
}

/// Bindless (shared material bind group): consecutive overlay draws of
/// different parts merge into one multi-draw when their mesh slabs match, so
/// the transparent phase keeps its order and the encoder records far fewer
/// draws (docs/PERFORMANCE.md, F865). The constants are `data`, one storage
/// array as the shader declares it; bindless `uniform` would bind an array of
/// buffers instead. Without bindless support the same fields bind as one
/// uniform and separate texture/sampler bindings.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[data(0, OverlayUniform, binding_array(16))]
#[bindless]
#[bind_group_data(u8)]
pub struct Overlay {
    environment: Vec4,
    fresnel: Vec4,
    #[texture(1, dimension = "cube")]
    #[sampler(2)]
    cube: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    base: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    mask: Option<Handle<Image>>,
    #[texture(7, dimension = "cube")]
    #[sampler(8)]
    packed_cube: Option<Handle<Image>>,
    #[texture(9)]
    packed_validity: Option<Handle<Image>>,
    #[texture(10)]
    #[sampler(11)]
    paint_normal_high: Option<Handle<Image>>,
    #[texture(12)]
    #[sampler(13)]
    paint_normal_low: Option<Handle<Image>>,
    #[texture(14)]
    #[sampler(15)]
    detail_map: Option<Handle<Image>>,
    /// [`FINISH_LIGHT`]: the shader reads its light here instead of
    /// `source_light` when `source_light.back.w` marks it timeline-driven.
    #[texture(17)]
    finish_light: Handle<Image>,
    #[texture(18)]
    vehicle_display: Handle<Image>,
    paint: Vec4,
    /// `SpecularValues` x, y and `MetallicSpecularValues` x, y.
    sun_terms: Vec4,
    /// The metallic falloff, program (0 none, 1 paint, 2 glass), reserved
    /// lane and cube mode.
    sun_program: Vec4,
    /// `GhostCarValues`.
    ghost: Vec4,
    source_light: SourceFinishLight,
    has_scratch: f32,
    has_disc_emissive: f32,
    night_receiver: bool,
    /// The transparent phase's sort bias (`Material::depth_bias`).
    bias: f32,
}

/// [`Overlay`]'s constants as the shader reads them.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct OverlayUniform {
    environment: Vec4,
    fresnel: Vec4,
    paint: Vec4,
    sun_terms: Vec4,
    sun_program: Vec4,
    ghost: Vec4,
    source_light: SourceFinishLight,
    has_scratch: f32,
    has_disc_emissive: f32,
}

impl From<&Overlay> for OverlayUniform {
    fn from(o: &Overlay) -> Self {
        Self {
            environment: o.environment,
            fresnel: o.fresnel,
            paint: o.paint,
            sun_terms: o.sun_terms,
            sun_program: o.sun_program,
            ghost: o.ghost,
            source_light: o.source_light,
            has_scratch: o.has_scratch,
            has_disc_emissive: o.has_disc_emissive,
        }
    }
}

impl From<&Overlay> for u8 {
    fn from(material: &Overlay) -> Self {
        u8::from(material.paint_normal_high.is_some())
            | (u8::from(material.paint_normal_low.is_some()) << 1)
            | (u8::from(material.night_receiver) << 2)
    }
}

/// The paint overlay's D3D9 integer-centre attribute shift (single-sample
/// targets only) and its gate (row 451). Diagnostics:
/// `GRID_PAINT_INTEGER_PHASE=0|uv|basis` (off, or shift only one group);
/// `GRID_PAINT_PHASE_GATE=off` or `NORMAL_MILLI,TEXEL_DECI` thresholds.
fn integer_phase_defs(defs: &mut Vec<ShaderDefVal>) {
    let mode = crate::dev::var("GRID_PAINT_INTEGER_PHASE").unwrap_or_default();
    if mode == "0" {
        return;
    }
    defs.push("GRID_PAINT_INTEGER_PHASE".into());
    match mode.as_str() {
        "uv" => defs.push("GRID_PAINT_PHASE_UV_ONLY".into()),
        "basis" => defs.push("GRID_PAINT_PHASE_BASIS_ONLY".into()),
        _ => {}
    }
    let gate = crate::dev::var("GRID_PAINT_PHASE_GATE").unwrap_or_default();
    if gate == "off" {
        return;
    }
    let mut limits = gate.split(',').map(|v| v.trim().parse::<u32>().ok());
    let normal_milli = limits.next().flatten().unwrap_or(PHASE_NORMAL_MILLI);
    let texel_deci = limits.next().flatten().unwrap_or(PHASE_TEXEL_DECI);
    defs.push("GRID_PAINT_PHASE_GATE".into());
    defs.push(ShaderDefVal::UInt("GRID_PAINT_PHASE_NORMAL_MILLI".into(), normal_milli));
    defs.push(ShaderDefVal::UInt("GRID_PAINT_PHASE_TEXEL_DECI".into(), texel_deci));
}

/// Saved-normal change per pixel above which the shift starts to fade out.
const PHASE_NORMAL_MILLI: u32 = 100;
/// Livery texels per pixel above which the shift starts to fade out.
const PHASE_TEXEL_DECI: u32 = 40;

impl Material for Overlay {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn depth_bias(&self) -> f32 {
        self.bias
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        d: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = d.fragment.as_mut() {
            if let Some(low) = paint_normal::specialize_basis(&mut d.vertex, layout, key.bind_group_data & 3)? {
                fragment.shader_defs.push(paint_normal::BASIS_DEF.into());
                if d.multisample.count == 1 {
                    integer_phase_defs(&mut fragment.shader_defs);
                }
                if low {
                    fragment.shader_defs.push(paint_normal::LOW_DEF.into());
                }
            }
            if key.bind_group_data & 4 != 0 {
                fragment.shader_defs.push("GRID_NIGHT_VEHICLE_RECEIVER".into());
            }
        }
        if let Some(target) = d
            .fragment
            .as_mut()
            .and_then(|f| f.targets.first_mut())
            .and_then(Option::as_mut)
        {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    // Premultiplied: the shader returns the weighted
                    // environment, the metallic tint and the highlight, and
                    // the share of the part that stays in alpha.
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            });
        }
        if let Some(depth) = d.depth_stencil.as_mut() {
            // The part's own depth (reverse Z): the same vertices, the same
            // transform.
            depth.depth_write_enabled = Some(false);
            depth.depth_compare = Some(CompareFunction::GreaterEqual);
        }
        Ok(())
    }
}

/// The overlay child of a part.
#[derive(Component)]
pub struct OverlayOf;

/// The part's overlay entity.
#[derive(Component)]
pub(crate) struct HasOverlay(pub(crate) Entity);

/// The overlay systems: later readers of [`HasOverlay`] run after them.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Systems;

/// A part whose overlay draws its program's sun terms keeps only its diffuse
/// lighting: no specular F0 (direct or environment) and no clear coat.
fn unlit_specular(part: &mut StandardMaterial) {
    part.reflectance = 0.;
    part.metallic = 0.;
    part.clearcoat = 0.;
    #[cfg(feature = "paint-specular")]
    {
        part.specular_texture = None;
    }
}

pub(crate) fn finish_light_at(timeline: &crate::timeline_lighting::TimelineLighting, time: f64)
    -> Option<SourceFinishLight> {
    let (rgb, sample) = timeline.sample(time).ok()?;
    let direction = sample.sun_direction?.direction_to_light();
    let shadow = timeline.decal_shadow_strength(time, 0.);
    Some(SourceFinishLight::new(rgb, direction, shadow, true))
}

fn update_finish_light(
    timeline: Res<crate::timeline_lighting::TimelineLighting>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut current: ResMut<SourceFinishLight>,
    mut images: ResMut<Assets<Image>>,
    mut clock: Local<Option<f64>>,
    mut driver: Option<ResMut<crate::exterior_driver::body::Scene>>,
    full: Option<Res<FullSourceFinish>>,
) {
    let time = event.as_ref().map_or_else(crate::sky::static_start, |event| event.time_of_day);
    if *clock == Some(time) { return }
    *clock = Some(time);
    let Some(light) = finish_light_at(&timeline, time) else { return };
    if full.is_some() && let Some(driver) = driver.as_mut() {
        driver.follow(light, &timeline, time);
    }
    if *current == light { return }
    *current = light;
    write_finish_light(&mut images, &light);
}

fn write_finish_light(images: &mut Assets<Image>, light: &SourceFinishLight) {
    // One small texture for every timeline overlay: writing each material
    // would re-extract and re-specialise every overlaid part each frame while
    // the clock runs (backlog row 173). Its texture is updated in place.
    if let Some(mut image) = images.get_mut(&FINISH_LIGHT) {
        image.data = Some(finish_light_bytes(light));
    }
}

/// The light's sixteen floats, one per RGBA8 texel in little-endian byte
/// order; the shader rebuilds them exactly with `pack4x8unorm` and `bitcast`.
pub(crate) fn finish_light_bytes(light: &SourceFinishLight) -> Vec<u8> {
    [light.sun, light.back, light.ambient, light.direction]
        .iter()
        .flat_map(|row| row.to_array())
        .flat_map(f32::to_le_bytes)
        .collect()
}

/// A 16 x 1 `Rgba8Unorm` texture: filterable, so it binds in Bevy's bindless
/// texture array on every device, and read only with `textureLoad`.
fn finish_light_image(light: &SourceFinishLight) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d { width: 16, height: 1, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        finish_light_bytes(light),
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::default(),
    )
}

/// The track's light on the cars when the race starts, for `car_baked_shading`;
/// `None` without a readable one.
pub(crate) fn start_light(world: &World, root: &std::path::Path, route: &grid_tools::route::Route)
    -> Option<SourceFinishLight> {
    let environment = grid_tools::environment::Environment::for_route(root, route).ok()?;
    let mode = environment.mode();
    if mode == grid_tools::time_of_day::Mode::Timeline {
        return finish_light_at(world.get_resource()?, crate::sky::static_start());
    }
    SourceFinishLight::from_static(&environment.lighting, mode).ok()
}

fn install_finish_light(app: &mut App, root: &std::path::Path, route: &grid_tools::route::Route, full: bool)
    -> Result<Option<grid_formats::track_lighting::Fog>, Box<dyn std::error::Error>> {
    use grid_tools::{environment::Environment, time_of_day::Mode};
    let environment = Environment::for_route(root, route)?;
    let raw = &environment.lighting;
    let mode = environment.mode();
    let light = if mode == Mode::Timeline {
        let timeline = app.world().get_resource::<crate::timeline_lighting::TimelineLighting>()
            .ok_or("source vehicle light missing timeline")?;
        let light = finish_light_at(timeline, crate::sky::static_start())
            .ok_or("source vehicle light could not sample timeline")?;
        app.add_systems(Update, update_finish_light.after(crate::le_mans_event::tick));
        light
    } else {
        SourceFinishLight::from_static(raw, mode)?
    };
    println!("source_vehicle_light mode=authored scope=opaque-finish live={light:?}");
    app.insert_resource(light);
    let fog = grid_formats::track_lighting::Fog::from_lighting(raw).ok();
    if full && let Some(mut driver) = crate::exterior_driver::body::Scene::new(raw, light, fog, true) {
        if let Some(timeline) = app.world().get_resource::<crate::timeline_lighting::TimelineLighting>() {
            driver.follow(light, timeline, crate::sky::static_start());
        }
        app.insert_resource(driver);
    }
    Ok(fog)
}

pub fn install(
    app: &mut App,
    source_route: Option<(&std::path::Path, &grid_tools::route::Route)>,
    full_source: bool,
    source_windows: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        CUBE_TRANSFER.id(),
        Shader::from_wgsl(
            include_str!("car_reflection_overlay/cube_transfer.wgsl"),
            "grid_vehicle_cube_transfer.wgsl",
        ),
    )?;
    if let Some((root, route)) = source_route {
        match install_finish_light(app, root, route, full_source) {
            Ok(fog) if full_source => {
                app.insert_resource(FullSourceFinish);
                lamp_linear_trial::install(app, root, source_windows, fog)?;
            }
            Ok(_) => {}
            Err(error) => eprintln!("source vehicle finish unavailable: {error}"),
        }
    }
    let light = app.world().get_resource::<SourceFinishLight>().copied().unwrap_or_default();
    app.world_mut().resource_mut::<Assets<Image>>().insert(FINISH_LIGHT.id(), finish_light_image(&light))?;
    // Bevy resolves every import before applying variant shader definitions.
    // Even the daylight overlay needs this module registered.
    crate::night_lights::install_vehicle_receiver(app)?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(
            include_str!("car_reflection_overlay.wgsl"),
            "grid_car_reflection_overlay.wgsl",
        ),
    )?;
    app.add_plugins(MaterialPlugin::<Overlay>::default())
        .init_resource::<Reflective>()
        .init_resource::<OverlayCache>()
        .add_systems(
            PostUpdate,
            (
                follow,
                follow_bounds.after(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
                .in_set(Systems)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
    Ok(())
}

/// Display state is shared by the exterior finish and the cockpit panes,
/// including views with exterior reflections disabled.
pub(crate) fn install_vehicle_display(
    app: &mut App,
    source_route: Option<(&std::path::Path, &grid_tools::route::Route)>,
) -> Result<(), bevy::asset::InvalidGenerationError> {
    let dust = source_route.and_then(|(root, route)| {
        dust_colour(root, route)
            .inspect_err(|error| eprintln!("vehicle_display dirt tint unavailable: {error}"))
            .ok()
    });
    app.world_mut().resource_mut::<Assets<Image>>().insert(VEHICLE_DISPLAY.id(), vehicle_display_image(dust))?;
    app.add_systems(PostUpdate, publish_vehicle_display.in_set(Systems)
        .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    Ok(())
}

#[derive(Component, Clone, Copy)]
pub(crate) struct DiscWheel {
    car: usize,
    wheel: usize,
}

impl DiscWheel {
    pub(crate) fn from_joint(car: usize, joint: &str) -> Option<Self> {
        let (_, part) = joint.split_once('_')?;
        // Some wheel and lamp joints also use the `Discs` material.
        // The native temperature writer only addresses the disc joints.
        part.strip_prefix("disc_")?;
        Some(Self { car, wheel: crate::driving_state::wheel_joint(joint.as_bytes())? })
    }

    pub(crate) fn attach(entity: &mut bevy::ecs::system::EntityCommands<'_>, car: usize, joint: &str) {
        if let Some(disc) = Self::from_joint(car, joint) {
            entity.insert(disc);
        }
    }
}

/// Owner-selected display weight; the original caps this ramp at 0.30.
const DISC_EMISSION_MAX: f32 = 0.50;

fn disc_emission(kelvin: f32) -> f32 {
    // Keep the temperature ramp and rounding from 0x009024C0 and 0x009975D0.
    let celsius = f64::from(kelvin) - f64::from(273.15_f32);
    let raw = (celsius - 200.) * f64::from(0.0033333334_f32) * f64::from(DISC_EMISSION_MAX);
    if raw > 0. {
        (raw as f32).min(DISC_EMISSION_MAX)
    } else {
        0.
    }
}

fn dust_colour(root: &std::path::Path, route: &grid_tools::route::Route) -> Result<Srgba, Box<dyn std::error::Error>> {
    let bytes = grid_formats::game_fs::read(root.join(route.track_file("mud.xml")))?;
    let mud = grid_formats::binxml::read(&bytes)?;
    let encoded = mud.elements.iter()
        .find(|row| row.name == "MUD")
        .and_then(|row| row.attributes.iter().find(|(key, _)| *key == "dirtcolour"))
        .map(|&(_, value)| value)
        .ok_or("track's MUD dirtcolour is absent")?;
    Ok(Srgba::hex(encoded)?)
}

fn display_words(bytes: &mut [u8], words: [f32; DISPLAY_ROW_WORDS]) {
    for (out, word) in bytes.as_chunks_mut::<{ size_of::<f32>() }>().0.iter_mut().zip(words) {
        *out = word.to_le_bytes();
    }
}

fn vehicle_display_image(dust: Option<Srgba>) -> Image {
    let mut bytes = vec![0; DISPLAY_ROWS * DISPLAY_ROW_BYTES];
    if let Some(dust) = dust {
        display_words(&mut bytes[..DISPLAY_ROW_BYTES], [dust.red, dust.green, dust.blue, 1., 0.]);
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: DISPLAY_ROW_WORDS as u32, height: DISPLAY_ROWS as u32, depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        bytes,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::default(),
    )
}

fn publish_vehicle_display(
    driving: Option<Res<crate::Driving>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut images: ResMut<Assets<Image>>,
    mut data: Local<Vec<u8>>,
) {
    let shown = replay.as_deref().and_then(|r| r.session.as_ref()?.shown.as_ref());
    data.resize((DISPLAY_ROWS - 1) * DISPLAY_ROW_BYTES, 0);
    for (car, bytes) in data.as_chunks_mut::<DISPLAY_ROW_BYTES>().0.iter_mut().enumerate() {
        let runtime = driving.as_deref().and_then(|d| match car {
            0 => Some(&d.runtime),
            k => d.opponents.as_ref()?.multi.cars.get(k),
        });
        let dirt = shown.map_or_else(
            || runtime.map_or(0., |r| r.dirt()),
            |snapshot| snapshot.cars.get(car).map_or(0., |r| r.dirt),
        );
        let [a, b, c, d] = runtime.map_or([0.; 4], |r| r.brake_temperatures().map(disc_emission));
        display_words(bytes, [dirt, a, b, c, d]);
    }
    if images.get(&VEHICLE_DISPLAY).and_then(|image| image.data.as_ref())
        .is_some_and(|bytes| bytes[DISPLAY_ROW_BYTES..] != data[..])
        && let Some(mut image) = images.get_mut(&VEHICLE_DISPLAY)
        && let Some(bytes) = image.data.as_mut()
    {
        bytes[DISPLAY_ROW_BYTES..].copy_from_slice(&data);
    }
}

/// The overlay draws its part's mesh in the part's frame, so it takes the
/// part's bounds: a dented part's vertices stream without a change event
/// (mesh_stream::replace), which would leave Bevy's bounds of the overlay at
/// the undented mesh. The overlay carries `NoAutoAabb`: Bevy would otherwise
/// walk every vertex of the part's mesh again each time the overlay's
/// material changes, which the timeline light does every frame while the
/// clock runs (backlog row 173). A new overlay, or one given the part's new
/// mesh, takes the bounds here too.
#[allow(clippy::type_complexity)]
fn follow_bounds(
    mut commands: Commands,
    parts: Query<
        (&bevy::camera::primitives::Aabb, &HasOverlay),
        (Or<(Changed<bevy::camera::primitives::Aabb>, Changed<HasOverlay>, Changed<Mesh3d>)>, Without<OverlayOf>),
    >,
    mut overlays: Query<Option<&mut bevy::camera::primitives::Aabb>, With<OverlayOf>>,
) {
    for (bounds, has) in &parts {
        match overlays.get_mut(has.0) {
            Ok(Some(mut overlay)) => {
                overlay.set_if_neq(*bounds);
            }
            Ok(None) => {
                commands.entity(has.0).insert(*bounds);
            }
            Err(_) => {}
        }
    }
}

/// The cube the overlays sample: the dynamic cube of a probe level or the
/// track's static map ([`crate::car_reflections::Level`]).
#[derive(Resource, Clone)]
pub struct Environment {
    pub(crate) image: Handle<Image>,
    pub(crate) packed: bool,
    pub(crate) current_packed: Option<CurrentPacked>,
}

#[derive(Clone, Debug)]
pub(crate) struct CurrentPacked {
    pub(crate) cube: Handle<Image>,
    pub(crate) validity: Handle<Image>,
}

impl Environment {
    pub(crate) fn working(image: Handle<Image>) -> Self {
        Self { image, packed: false, current_packed: None }
    }

    /// Shader modes: working HDR, legacy packed primary, or GPU-selected.
    fn cube_mode(&self) -> u32 {
        if self.current_packed.is_some() { 2 } else { u32::from(self.packed) }
    }
}

#[derive(Default, Resource)]
pub(crate) struct OverlayCache {
    materials: HashMap<(AssetId<StandardMaterial>, bool), Handle<Overlay>>,
    encoded: HashMap<(AssetId<Image>, DiffuseSampler), Option<Handle<Image>>>,
}

/// Lets go of what belongs to materials that no part wears any more.
pub(crate) fn forget(world: &mut World, used: &std::collections::HashSet<AssetId<StandardMaterial>>) {
    let pictures: std::collections::HashSet<_> = world.get_resource::<Assets<StandardMaterial>>().into_iter()
        .flat_map(|all| used.iter().filter_map(move |&id| all.get(id)?.base_color_texture.as_ref().map(Handle::id)))
        .collect();
    let mut low = std::collections::HashSet::new();
    if let Some(mut reflective) = world.get_resource_mut::<Reflective>() {
        reflective.0.retain(|id, _| used.contains(id));
        low.extend(reflective.0.values().filter_map(|response| response.low_diffuse.as_ref().map(Handle::id)));
    }
    if let Some(mut cache) = world.get_resource_mut::<OverlayCache>() {
        cache.materials.retain(|(id, _), _| used.contains(id));
        cache.encoded.retain(|(id, _), _| pictures.contains(id) || low.contains(id));
    }
}

impl OverlayCache {
    /// The copies of a picture whose texels are read encoded.
    pub(crate) fn of(&self, image: AssetId<Image>) -> impl Iterator<Item = AssetId<Image>> + '_ {
        self.encoded.iter().filter(move |((of, _), _)| *of == image).filter_map(|(_, copy)| Some(copy.as_ref()?.id()))
    }
}

fn encoded_diffuse(
    cache: &mut HashMap<(AssetId<Image>, DiffuseSampler), Option<Handle<Image>>>,
    images: &mut Assets<Image>,
    base: &Handle<Image>,
    sampling: DiffuseSampler,
) -> Option<Handle<Image>> {
    images.get(base)?;
    cache.entry((base.id(), sampling)).or_insert_with(|| {
        let stock = images.get(base)?;
        let Some(mut encoded) = crate::texture_upload::encoded_colour_copy(stock) else {
            eprintln!("source_vehicle_diffuse encoded_unavailable image={:?} format={:?}",
                      base.id(), stock.texture_descriptor.format);
            return None;
        };
        match sampling {
            // Wheel, Tyre Wall, Tyre Tread and Discs use filtered encoded
            // texels with repeat addressing and no anisotropy on S0.
            DiffuseSampler::RepeatTrilinear => encoded.sampler = repeat_trilinear_sampler(),
            DiffuseSampler::Paint => limit_body_diffuse_sampler(&mut encoded.sampler),
        }
        let source_format = stock.texture_descriptor.format;
        let target = &encoded.texture_descriptor;
        println!("source_vehicle_diffuse encoded image={:?} stock={source_format:?} format={:?} mips={} extent={:?} sampler={:?}",
                 base.id(), target.format, target.mip_level_count, target.size, encoded.sampler);
        Some(images.add(encoded))
    }).clone()
}

type PartTicks<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, MeshMaterial3d<StandardMaterial>>,
        Ref<'static, Mesh3d>,
        Option<Ref<'static, RenderLayers>>,
    ),
    Without<OverlayOf>,
>;

/// The parts whose material, mesh or layers changed. Nearly every part is
/// quiet, so the change ticks are compared a table column at a time.
fn changed_parts(parts: &PartTicks) -> Vec<Entity> {
    use crate::columns::{any_changed, mark_changed};
    let mut out = Vec::new();
    let Ok(tables) = parts.contiguous_iter() else {
        let changed = parts.iter().filter(|(_, material, mesh, layers)| {
            material.is_changed() || mesh.is_changed() || layers.as_ref().is_some_and(|l| l.is_changed())
        });
        out.extend(changed.map(|p| p.0));
        return out;
    };
    let mut changed = Vec::new();
    for (entities, material, mesh, layers) in tables {
        if !(any_changed(&material) || any_changed(&mesh) || layers.as_ref().is_some_and(any_changed)) {
            continue;
        }
        changed.clear();
        changed.resize(entities.len(), false);
        mark_changed(&mut changed, &material);
        mark_changed(&mut changed, &mesh);
        if let Some(layers) = &layers {
            mark_changed(&mut changed, layers);
        }
        out.extend(entities.iter().zip(&changed).filter_map(|(&entity, &changed)| changed.then_some(entity)));
    }
    out
}

/// Create, update or remove each part's overlay when its material, mesh or
/// layers change.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    reflective: Res<Reflective>,
    cube: Option<Res<Environment>>,
    source_light: Option<Res<SourceFinishLight>>,
    full_source: Option<Res<FullSourceFinish>>,
    night: Option<Res<crate::night_lights::Admission>>,
    ticks: PartTicks,
    mut unlayered: RemovedComponents<RenderLayers>,
    parts: Query<
        (
            Entity,
            &MeshMaterial3d<StandardMaterial>,
            &Mesh3d,
            Option<&RenderLayers>,
            Option<&HasOverlay>,
            Option<&crate::damage_parts::Original>,
            Has<crate::car_batch::LodPart>,
            Option<&crate::car_batch::Batch>,
            Option<&DiscWheel>,
            Has<crate::MovingPart>,
            Option<&crate::OpponentPart>,
        ),
        // A warm-up specimen draws its material as given (pipeline_warmup).
        (Without<OverlayOf>, Without<crate::pipeline_warmup::WarmSpecimen>),
    >,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut overlays: ResMut<Assets<Overlay>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<OverlayCache>,
) {
    // A part whose layers were removed (car_batch drawing it on its own
    // again) is back on the default layer: a removal is not a change, and
    // the overlay would stay on the hidden layer until the part's mesh or
    // material next changed.
    let mut todo = changed_parts(&ticks);
    todo.extend(unlayered.read());
    let Some(cube) = cube else {
        return;
    };
    if cube.is_changed() {
        cache.materials.clear();
        todo.extend(parts.iter().filter_map(|(entity, _, _, _, overlay, ..)| overlay.map(|_| entity)));
    }
    todo.sort_unstable();
    todo.dedup();
    for (entity, material, mesh, layers, existing, original, loose_low, batch, disc_wheel, moving, opponent)
        in parts.iter_many(&todo)
    {
        // A cracked pane's material is a copy of its intact one with the
        // crack map (damage_parts).
        let source = original.map_or(material.id(), |o| o.0.id());
        let Some(response) = reflective.0.get(&source)
            .filter(|response| !response.controls.glass_dust || response.controls.has_cube_reflection())
        else {
            if let Some(HasOverlay(child)) = existing {
                commands.entity(*child).despawn();
                commands.entity(entity).remove::<HasOverlay>();
            }
            continue;
        };
        let (controls, glass) = (response.controls, response.glass);
        let cracked = original.is_some();
        let low_bank = (loose_low || batch.is_some_and(|batch| batch.level > 0))
            && (response.low_diffuse.is_some() || response.general_masks.is_some()
                 || response.detail_maps.iter().any(Option::is_some));
        let packed_map = response.packed_map(low_bank);
        let stock = standard.get(material.id());
        if controls.source_surface.is_some()
            && (packed_map.is_none() || source_light.is_none()
                || !stock.is_some_and(|part| controls.covers(part.alpha_mode)))
        {
            if let Some(HasOverlay(child)) = existing {
                commands.entity(*child).despawn();
                commands.entity(entity).remove::<HasOverlay>();
            }
            continue;
        }
        let OverlayCache { materials, encoded } = &mut *cache;
        let handle = materials
            .entry((material.id(), low_bank))
            .or_insert_with(|| {
                if controls.lighting.is_some()
                    && let Some(mut part) = standard.get_mut(material.id())
                {
                    unlit_specular(&mut part);
                }
                let part = standard.get(material.id());
                let source_enabled = full_source.is_some() || (response.ordinary_source && packed_map.is_some());
                let finish = if source_enabled && !glass && controls.paint.is_some()
                    && part.is_some_and(|p| controls.covers(p.alpha_mode)) {
                    source_light.as_deref().copied().unwrap_or_default()
                } else { SourceFinishLight::default() };
                let mut base = part.and_then(|m| m.base_color_texture.clone());
                let mut encoded_sample = false;
                let mut detail_map = None;
                if finish.direction.w > 0. {
                    detail_map = response.detail_maps[usize::from(low_bank)].clone();
                    let low_diffuse = response.low_diffuse.as_ref().filter(|_| low_bank).cloned();
                    println!(
                        "source_vehicle_finish material_bound=true full_source={} surface={:?} low_bank={low_bank} low_diffuse={}",
                        full_source.is_some(), controls.source_surface, low_diffuse.is_some()
                    );
                    let image = low_diffuse.or_else(|| {
                        encoded_diffuse(encoded, &mut images, base.as_ref()?, controls.diffuse_sampler)
                    });
                    if let Some(image) = image {
                        base = Some(image);
                        encoded_sample = true;
                    }
                }
                overlays.add(Overlay {
                    environment: controls.colour.extend(controls.power),
                    fresnel: Vec4::new(
                        controls.min,
                        controls.max,
                        if glass || cracked { 1. } else { 0. },
                        if encoded_sample { 1. } else { 0. },
                    ),
                    cube: cube.image.clone(),
                    base,
                    mask: packed_map,
                    packed_cube: cube.current_packed.as_ref().map(|packed| packed.cube.clone()),
                    packed_validity: cube.current_packed.as_ref().map(|packed| packed.validity.clone()),
                    paint_normal_high: response.paint_normals[0].clone().filter(|_| finish.direction.w > 0.),
                    paint_normal_low: response.paint_normals[1].clone().filter(|_| finish.direction.w > 0.),
                    has_scratch: f32::from(u8::from(
                        detail_map.is_some() && controls.source_surface != Some(SourceSurface::Disc),
                    )),
                    has_disc_emissive: f32::from(u8::from(
                        detail_map.is_some() && controls.source_surface == Some(SourceSurface::Disc),
                    )),
                    detail_map,
                    night_receiver: night.is_some() && finish.direction.w > 0.,
                    finish_light: FINISH_LIGHT,
                    vehicle_display: VEHICLE_DISPLAY,
                    // Glass takes only the floors (its occlusion term has no
                    // map, so only the shadow floor acts).
                    paint: controls.paint.map_or(
                        Vec4::new(0., 0., controls.floors.x, controls.floors.y),
                        |scale| {
                            paint_override()
                                .unwrap_or(Vec4::new(1., scale, controls.floors.x, controls.floors.y))
                        },
                    ),
                    sun_terms: controls.lighting.map_or(Vec4::ZERO, |l| {
                        l.specular.extend(l.metallic.x).extend(l.metallic.y)
                    }),
                    sun_program: Vec4::new(
                        controls.lighting.map_or(0., |l| l.metallic.z),
                        controls.source_surface.map_or_else(|| match (controls.lighting, controls.paint) {
                            (None, _) => 0.,
                            (Some(_), Some(_)) => 1.,
                            (Some(_), None) => 2.,
                        }, SourceSurface::program),
                        match part.map(|p| p.alpha_mode) {
                            Some(AlphaMode::Mask(cutoff)) if controls.source_surface == Some(SourceSurface::Disc) => cutoff,
                            _ => f32::from(u8::from(response.glass_dust(low_bank).is_some())),
                        },
                        cube.cube_mode() as f32,
                    ),
                    ghost: GHOST,
                    source_light: finish,
                    bias: sort_bias(part.map(|m| m.alpha_mode)),
                })
            })
            .clone();
        // Drawn wherever the part is, except by the reflection cameras.
        let layers = layers
            .cloned()
            .unwrap_or_default()
            .without(crate::car_reflections::LAYER);
        let disc = overlays.get(&handle).is_some_and(|overlay| overlay.has_disc_emissive > 0.);
        let components = (
            Mesh3d(mesh.0.clone()),
            MeshMaterial3d(handle),
            layers,
        );
        let child = match existing {
            Some(HasOverlay(child)) => {
                commands.entity(*child).insert(components);
                *child
            }
            None => {
                let child = commands
                    .spawn((
                        OverlayOf,
                        components,
                        bevy::camera::visibility::NoAutoAabb,
                        Transform::default(),
                        Visibility::Inherited,
                        NotShadowCaster,
                        NotShadowReceiver,
                        ChildOf(entity),
                    ))
                    .id();
                commands.entity(entity).insert(HasOverlay(child));
                child
            }
        };
        // The material can be shared across cars. The instance selects its
        // display row regardless of its LOD, livery, or body batching.
        let car = batch.map(|part| part.car).or_else(|| opponent.map(|part| part.car))
            .or_else(|| moving.then_some(0));
        let wheel = disc_wheel.filter(|_| disc);
        let tag = car.filter(|&car| car < DISPLAY_ROWS - 1).map_or(0, |car| {
            ((car as u32 + 1) << 3) | wheel.filter(|wheel| wheel.car == car)
                .map_or(0, |wheel| wheel.wheel as u32 + 1)
        });
        commands.entity(child).insert(bevy::mesh::MeshTag(tag));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disc_emission_keeps_native_temperature_thresholds_with_the_chosen_weight() {
        assert_eq!(disc_emission(293.15), 0.);
        assert_eq!(disc_emission(473.15), 0.);
        assert!((disc_emission(623.15) - 0.25).abs() < 1e-7);
        assert_eq!(disc_emission(773.15), 0.50);
        assert_eq!(disc_emission(923.15), 0.50);
        // Native draw 235692504; temperatures inverted from its positive weights.
        for (celsius, native_weight) in [(300.8979, 0.1008979), (305.5508, 0.1055508), (320.5348, 0.1205348)] {
            let expected = native_weight * (0.50 / 0.30);
            assert!((disc_emission(celsius + 273.15) - expected).abs() < 4e-7);
        }
    }

    /// Random changes of 150 parts, some with layers, some of them overlays:
    /// the search by columns finds what Bevy's change filters find.
    #[test]
    #[allow(clippy::type_complexity)]
    fn the_changed_parts_are_those_the_change_filters_find() {
        type Filter = (
            Without<OverlayOf>,
            Or<(Changed<MeshMaterial3d<StandardMaterial>>, Changed<Mesh3d>, Changed<RenderLayers>)>,
        );
        #[derive(Resource, Default)]
        struct Found(Vec<Entity>, Vec<Entity>);
        let mut app = App::new();
        app.init_resource::<Found>().add_systems(
            Update,
            |ticks: PartTicks, filter: Query<Entity, (Filter, With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>)>, mut found: ResMut<Found>| {
                *found = Found(changed_parts(&ticks), filter.iter().collect());
            },
        );
        let mut state = 3u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % n
        };
        let world = app.world_mut();
        let parts: Vec<Entity> = (0..150)
            .map(|i| {
                let mut part = world.spawn((Mesh3d::default(), MeshMaterial3d::<StandardMaterial>::default()));
                if i % 3 == 0 {
                    part.insert(RenderLayers::layer(i % 5));
                }
                part.id()
            })
            .collect();
        for i in (0..150).step_by(10) {
            world.entity_mut(parts[i]).insert(OverlayOf);
        }
        let (mut found, mut quiet) = (0, 0);
        for frame in 0..200 {
            for _ in 0..random(4) {
                let mut part = app.world_mut().entity_mut(parts[random(150)]);
                match random(4) {
                    0 => part.get_mut::<Mesh3d>().unwrap().set_changed(),
                    1 => part.get_mut::<MeshMaterial3d<StandardMaterial>>().unwrap().set_changed(),
                    2 => _ = part.insert(RenderLayers::layer(frame % 7)),
                    _ => _ = part.remove::<RenderLayers>(),
                }
            }
            app.update();
            let mut lists = app.world_mut().resource_mut::<Found>();
            let Found(a, b) = &mut *lists;
            a.sort();
            b.sort();
            assert_eq!(a, b, "{frame}");
            found += a.len();
            quiet += usize::from(a.is_empty());
        }
        assert!(found > 200 && quiet > 20, "{found} {quiet}");
    }

    #[test]
    fn disc_temperature_only_attaches_to_disc_joints() {
        for (corner, wheel) in [("bl", 0), ("br", 1), ("fl", 2), ("fr", 3)] {
            let disc = DiscWheel::from_joint(7, &format!("x2_disc_{corner}")).unwrap();
            assert_eq!((disc.car, disc.wheel), (7, wheel));
        }
        for joint in ["x2_wheel_fr", "x1_light_brake_glass_bl", "x2_main_body", "x2_disc_unknown"] {
            assert!(DiscWheel::from_joint(7, joint).is_none());
        }
    }

    #[test]
    fn an_opaque_part_reflects_before_the_glass_over_it() {
        let (opaque, masked, pane) = (
            sort_bias(Some(AlphaMode::Opaque)),
            sort_bias(Some(AlphaMode::Mask(0.5))),
            sort_bias(Some(AlphaMode::Blend)),
        );
        // A cage whose bounds centre is 1 m nearer than the pane's still
        // sorts before it (Bevy draws ascending view-space z + bias).
        assert!(opaque + 1.0 < pane && masked + 1.0 < pane);
        assert!(pane > 0.);
    }

    #[test]
    fn an_overlay_leaves_the_hidden_layer_with_its_part() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<Overlay>>()
            .init_resource::<Reflective>()
            .init_resource::<OverlayCache>()
            .add_systems(Update, follow);
        let cube = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        app.insert_resource(Environment::working(cube));
        let material = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let controls = Controls {
            colour: Vec3::splat(0.5),
            power: 2.,
            min: 0.2,
            max: 0.8,
            paint: Some(1.),
            floors: Vec2::ZERO,
            lighting: None,
            source_surface: None,
            glass_dust: false,
            diffuse_sampler: DiffuseSampler::Paint,
        };
        let response = Response {
            controls, glass: false, ordinary_source: false, mask: None, general_masks: None, low_diffuse: None,
            detail_maps: [None, None], paint_normals: [None, None],
        };
        app.world_mut().resource_mut::<Reflective>().0.insert(material.id(), response);
        let hidden = crate::car_batch::hidden_layer();
        let part = app
            .world_mut()
            .spawn((Mesh3d(Handle::default()), MeshMaterial3d(material), hidden.clone()))
            .id();
        app.update();
        let child = app.world().get::<HasOverlay>(part).unwrap().0;
        assert_eq!(app.world().get::<RenderLayers>(child), Some(&hidden));
        // car_batch draws the part on its own again (a piece knocked off).
        app.world_mut().entity_mut(part).remove::<RenderLayers>();
        app.update();
        assert_eq!(app.world().get::<RenderLayers>(child), Some(&RenderLayers::default()));
    }

    #[test]
    fn an_overlay_takes_its_dented_parts_bounds() {
        use bevy::camera::primitives::Aabb;
        let mut app = App::new();
        app.add_systems(Update, follow_bounds);
        let child = app.world_mut().spawn((OverlayOf, Aabb::from_min_max(Vec3::ZERO, Vec3::ONE))).id();
        let part = app
            .world_mut()
            .spawn((HasOverlay(child), Aabb::from_min_max(Vec3::ZERO, Vec3::ONE)))
            .id();
        app.update();
        // A streamed dent changes only the part's bounds (mesh_stream::replace).
        let dented = Aabb::from_min_max(Vec3::new(0., -0.25, 0.), Vec3::ONE);
        *app.world_mut().get_mut::<Aabb>(part).unwrap() = dented;
        app.update();
        assert_eq!(app.world().get::<Aabb>(child), Some(&dented));
    }

    #[test]
    fn the_shared_finish_light_keeps_every_float_exactly() {
        let light = SourceFinishLight {
            sun: Vec4::new(1.25, 0.7, 1e-7, 0.5),
            back: Vec4::new(0.031_25, -0.0, 3.4e38, 1.),
            ambient: Vec4::new(0.1, 0.2, 0.3, 0.),
            direction: Vec4::new(-0.6, 0.48, 0.64, 1.),
        };
        let image = finish_light_image(&light);
        let bytes = image.data.as_deref().unwrap();
        assert_eq!(bytes.len(), 64);
        // Each texel's unorm channels round back to the same bytes (the
        // shader's pack4x8unorm), so the words keep their exact bits.
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|texel| {
                let unorm = texel.iter().map(|&b| f32::from(b) / 255.);
                unorm.enumerate().fold(0, |word, (i, c)| word | (((c * 255. + 0.5).floor() as u32) << (8 * i)))
            })
            .collect();
        let rows = [light.sun, light.back, light.ambient, light.direction];
        let expected: Vec<u32> = rows.iter().flat_map(|r| r.to_array()).map(f32::to_bits).collect();
        assert_eq!(words, expected);
    }

    #[test]
    fn a_new_overlay_without_bounds_takes_its_parts() {
        // Overlays carry NoAutoAabb, so Bevy never computes their bounds.
        use bevy::camera::primitives::Aabb;
        let mut app = App::new();
        app.add_systems(Update, follow_bounds);
        let child = app.world_mut().spawn(OverlayOf).id();
        let bounds = Aabb::from_min_max(Vec3::new(-1., 0., -2.), Vec3::new(1., 1.5, 2.));
        app.world_mut().spawn((HasOverlay(child), bounds));
        app.update();
        assert_eq!(app.world().get::<Aabb>(child), Some(&bounds));
    }

    #[test]
    fn cube_reflection_needs_colour_and_weight_but_glass_keeps_its_controls() {
        let mut values = std::collections::BTreeMap::new();
        values.insert(b"EnvironmentColour".as_slice(), vec![0.537, 0.537, 0.537]);
        values.insert(b"FresnelPower".as_slice(), vec![1.]);
        values.insert(b"FresnelMin".as_slice(), vec![0.3]);
        values.insert(b"FresnelMax".as_slice(), vec![0.6]);
        let paint = Controls::from_constants(b"carpaint_metallic.fx", &values, None).unwrap();
        assert_eq!((paint.min, paint.max, paint.power), (0.3, 0.6, 1.));
        assert_eq!((paint.paint, paint.floors), (Some(1.), Vec2::ZERO));
        let glass = Controls::from_constants(b"carglass.fx", &values, None).unwrap();
        assert_eq!(glass.paint, None);
        // A tuned material takes its record's Fresnel, occlusion and floors.
        let record = [35.65, 1.16, 14.16, 1.2, 0.25, 1.05, 2.13, 0.27, 0.86];
        let tuned = Controls::from_constants(b"carpaint_metallic.fx", &values, Some(record));
        let tuned = tuned.unwrap();
        assert_eq!((tuned.power, tuned.min, tuned.max), (2.13, 0.27, 0.86));
        assert_eq!((tuned.paint, tuned.floors), (Some(1.05), FLOORS));
        // Its sun terms: SpecularValues x, y and MetallicSpecularValues x, y, z.
        let lighting = Lighting {
            specular: Vec2::new(35.65, 1.16),
            metallic: Vec3::new(14.16, 1.2, 0.25),
        };
        assert_eq!(tuned.lighting, Some(lighting));
        let glass = Controls::from_constants(b"carglass.fx", &values, Some(record)).unwrap();
        assert_eq!((glass.paint, glass.lighting), (None, Some(lighting)));
        // Untuned materials and other programs keep their own lighting.
        assert_eq!(paint.lighting, None);
        let lamp = Controls::from_constants(b"car_light_glass.fx", &values, Some(record));
        assert_eq!(lamp.unwrap().lighting, None);
        // Zero weight turns off the cube reflection, but leaves glass optics.
        let off = [1., 0., 1., 0., 0.19, 1.04, 3.95, 0., 0.];
        let glass = Controls::from_constants(b"carglass.fx", &values, Some(off)).unwrap();
        assert!(!glass.has_cube_reflection());
        assert!(glass.glass_dust);
        assert_eq!(glass.lighting.unwrap().specular, Vec2::new(1., 0.));
        assert_eq!(Controls::from_constants(b"carpaint_metallic.fx", &values, Some(off)), None);
        values.insert(b"EnvironmentColour".as_slice(), vec![0., 0., 0.]);
        let dark = Controls::from_constants(b"carpaint_metallic.fx", &values, Some(record));
        assert_eq!(dark, None);
    }

    #[test]
    fn a_material_takes_the_first_tuned_name_it_starts_with() {
        let mut records = [FALLBACK; 35];
        for (i, r) in records.iter_mut().enumerate() {
            r[0] = i as f32;
        }
        let tuning = Tuning(records);
        let index = |name: &str| tuning.record(name).map(|r| r[0] as usize);
        assert_eq!(index("Car Body Paint"), Some(0));
        assert_eq!(index("car body paint_livery"), Some(0));
        assert_eq!(index("Window Glass"), Some(14));
        // "dials" comes before the longer dials names in the table.
        assert_eq!(index("dials shny dials shiny"), Some(24));
        assert_eq!(index("Body"), None);
    }

    /// The installed `raceload.jpk#materials.xml`, and every reflecting
    /// material of every car's high LOD: how many are tuned.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn the_installed_tuning_covers_the_cars_reflecting_materials() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let tuning = Tuning::read(&root).unwrap();
        let paint = tuning.record("Car Body Paint").unwrap();
        assert_eq!(paint[5..], [1.05, 2.13, 0.27, 0.86]);
        // "Grills" comes first and is a prefix of "Grills Glass" (and "Matt"
        // of "matt clipping shader"): their own records are never used.
        assert_eq!(tuning.record("Grills Glass"), tuning.record("Grills"));
        assert_eq!(tuning.record("shiny clipping shader"), Some(FALLBACK));
        let (mut tuned, mut paints, mut off) = (0, 0, 0);
        let mut untuned = Vec::new();
        let mut cars: Vec<_> = std::fs::read_dir(root.join("cars")).unwrap().flatten().collect();
        cars.sort_by_key(|e| e.file_name());
        for car in cars {
            let id = car.file_name().to_string_lossy().into_owned();
            let Ok(bytes) = grid_formats::game_fs::read(car.path().join(format!("{id}_highLOD.pssg"))) else {
                continue;
            };
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            for shader in grid_formats::material::read_constants(&tree).unwrap() {
                let name = String::from_utf8_lossy(shader.shader).into_owned();
                if Controls::from_constants(shader.group, &shader.values, None).is_none() {
                    continue;
                }
                match tuning.record(&name) {
                    Some(r) => {
                        tuned += 1;
                        paints += usize::from(shader.group == b"carpaint_metallic.fx");
                        let now = Controls::from_constants(shader.group, &shader.values, Some(r));
                        off += usize::from(now.is_none());
                    }
                    None => untuned.push(format!("{id}:{name}")),
                }
            }
        }
        println!(
            "tuning reflecting_tuned={tuned} paint_program={paints} tuned_off={off} untuned={} {:?}",
            untuned.len(),
            &untuned[..untuned.len().min(40)]
        );
        assert!(tuned > 0 && paints > 0);
    }
    #[test]
    fn a_lit_overlay_takes_the_parts_specular() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Overlay>>()
            .init_resource::<Reflective>()
            .init_resource::<OverlayCache>()
            .add_systems(Update, follow);
        let cube = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.insert_resource(Environment::working(cube));
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1., 1., 1.)));
        let lighting = Lighting {
            specular: Vec2::new(35.65, 1.16),
            metallic: Vec3::new(14.16, 1.2, 0.25),
        };
        // Paint, window glass, and an untuned part.
        let cases = [
            (Some(1.05), Some(lighting)),
            (None, Some(lighting)),
            (Some(1.), None),
        ];
        let parts: Vec<_> = cases
            .iter()
            .map(|&(paint, lighting)| {
                let material = app
                    .world_mut()
                    .resource_mut::<Assets<StandardMaterial>>()
                    .add(StandardMaterial {
                        reflectance: 0.5,
                        metallic: 0.4,
                        clearcoat: 1.,
                        ..Default::default()
                    });
                let controls = Controls {
                    colour: Vec3::splat(0.5),
                    power: 2.13,
                    min: 0.27,
                    max: 0.86,
                    paint,
                    floors: if lighting.is_some() { FLOORS } else { Vec2::ZERO },
                    lighting,
                    source_surface: None,
                    glass_dust: false,
                    diffuse_sampler: DiffuseSampler::Paint,
                };
                let response = Response {
                    controls,
                    glass: paint.is_none(),
                    ordinary_source: false,
                    low_diffuse: None,
                    mask: None,
                    general_masks: None,
                    detail_maps: [None, None],
                    paint_normals: [None, None],
                };
                app.world_mut()
                    .resource_mut::<Reflective>()
                    .0
                    .insert(material.id(), response);
                let entity = app
                    .world_mut()
                    .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())))
                    .id();
                (entity, material)
            })
            .collect();
        app.update();
        let overlay = |entity| {
            let child = app.world().get::<HasOverlay>(entity).unwrap().0;
            let handle = &app.world().get::<MeshMaterial3d<Overlay>>(child).unwrap().0;
            app.world().resource::<Assets<Overlay>>().get(handle).unwrap().clone()
        };
        let base = |material: &Handle<StandardMaterial>| {
            let m = app.world().resource::<Assets<StandardMaterial>>().get(material).unwrap();
            (m.reflectance, m.metallic, m.clearcoat)
        };
        let paint = overlay(parts[0].0);
        assert_eq!(paint.sun_terms, Vec4::new(35.65, 1.16, 14.16, 1.2));
        assert_eq!(paint.sun_program, Vec4::new(0.25, 1., 0., 0.));
        assert_eq!(paint.ghost, GHOST);
        assert_eq!(base(&parts[0].1), (0., 0., 0.));
        // Glass: program 2 and only the floors in the paint vector.
        let glass = overlay(parts[1].0);
        assert_eq!(glass.sun_program.y, 2.);
        assert_eq!(glass.paint, Vec4::new(0., 0., FLOORS.x, FLOORS.y));
        assert_eq!(base(&parts[1].1), (0., 0., 0.));
        // Untuned: no sun terms, the part keeps its own specular.
        let untuned = overlay(parts[2].0);
        assert_eq!((untuned.sun_terms, untuned.sun_program), (Vec4::ZERO, Vec4::ZERO));
        assert_eq!(base(&parts[2].1), (0.5, 0.4, 1.));
    }

    #[test]
    fn actual_follow_retains_lamp_owned_optics_across_damage_and_bank_readiness() {
        use crate::lamp_association::{BankKey, Receipt};
        use crate::lamp_signals::{Atlas, Mode, runtime};
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Overlay>>()
            .init_resource::<Reflective>()
            .init_resource::<runtime::State>()
            .init_resource::<runtime::Owners>();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let crack_image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let mask = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.insert_resource(Environment::working(image.clone()));
        let high = BankKey {
            source: "fixture_high".into(),
            resource: "same_lights_on.tga".into(),
        };
        let low = BankKey {
            source: "fixture_low".into(),
            resource: "same_lights_on.tga".into(),
        };
        app.insert_resource(Atlas([(high.clone(), image.clone())].into_iter().collect()));
        app.world_mut()
            .resource_mut::<runtime::State>()
            .constant(Mode::Brake, 1);
        let source = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(image.clone()),
                perceptual_roughness: 0.37,
                ..Default::default()
            });
        let response = Response {
            controls: Controls {
                colour: Vec3::new(0.2, 0.3, 0.4),
                power: 0.7,
                min: 0.02,
                max: 0.9,
                paint: None,
                floors: Vec2::ZERO,
                lighting: None,
                source_surface: None,
                glass_dust: false,
                diffuse_sampler: DiffuseSampler::Paint,
            },
            glass: true,
            ordinary_source: false,
            low_diffuse: None,
            mask: Some(mask),
            general_masks: None,
            detail_maps: [None, None],
            paint_normals: [None, None],
        };
        app.world_mut()
            .resource_mut::<Reflective>()
            .0
            .insert(source.id(), response.clone());
        let section = crate::lamp_sections::Section {
            semantic: 121,
            palette: 9,
            signal: crate::lamp_sections::Signal::Own(crate::lamp_sections::Role::Brake),
            cluster: 6,
            lod: 0,
            node: 3,
            bundle: "LOD0_".into(),
            draw: "fixture_draw".into(),
            material: "Rear Lights Pod".into(),
            joint: "x0_light_brake_pod_bl".into(),
        };
        let receipt = Receipt {
            bank: high.clone(),
            section,
            geometry_source: "fixture_geometry".into(),
            namespaced_texture: "fixture_namespace/same_lights_on.tga".into(),
        };
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1., 1., 1.)));
        let entity = app
            .world_mut()
            .spawn((
                runtime::Receiver::from_receipt(0, &receipt).unwrap(),
                Mesh3d(mesh),
                MeshMaterial3d(source.clone()),
                crate::track_surface::SourcePart("car0/Rear Lights Pod".into()),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        // Exercise the actual first optical clone too, rather than fabricate its alias.
        let settings = crate::graphics::Settings {
            lamp_reflectors: crate::lamp_materials::Mode::Pbr,
            ..Default::default()
        };
        app.insert_resource(settings)
            .insert_resource(crate::lamp_materials::Prepared(None));
        app.add_systems(PostStartup, crate::lamp_materials::attach)
            .add_systems(Update, runtime::project)
            .init_resource::<OverlayCache>()
            .add_systems(PostUpdate, follow);
        app.update();
        let current = |app: &App| {
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(entity)
                .unwrap()
                .0
                .clone()
        };
        let check = |app: &App, expected: &Response, base: &Handle<Image>| {
            let child = app
                .world()
                .get::<HasOverlay>(entity)
                .expect("actual follow must create/retain a real child")
                .0;
            assert!(app.world().get::<OverlayOf>(child).is_some());
            let material = &app.world().get::<MeshMaterial3d<Overlay>>(child).unwrap().0;
            let overlay = app
                .world()
                .resource::<Assets<Overlay>>()
                .get(material)
                .unwrap();
            assert_eq!(
                overlay.environment,
                expected.controls.colour.extend(expected.controls.power)
            );
            assert_eq!(
                overlay.fresnel,
                Vec4::new(expected.controls.min, expected.controls.max, 1., 0.)
            );
            assert_eq!(overlay.mask, expected.mask);
            assert_eq!(overlay.base.as_ref(), Some(base));
            child
        };
        let intact = current(&app);
        assert_ne!(intact, source);
        let child = check(&app, &response, &image);
        let original_source = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&source)
            .unwrap();
        assert_eq!(original_source.perceptual_roughness, 0.37);
        assert_eq!(original_source.emissive, LinearRgba::BLACK);
        // Raw damage clone has NO response row. Original supplies actual intact identity.
        let mut damaged = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&intact)
            .unwrap()
            .clone();
        damaged.base_color_texture = Some(crack_image.clone());
        let damaged = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(damaged);
        assert!(
            !app.world()
                .resource::<Reflective>()
                .0
                .contains_key(&damaged.id())
        );
        app.world_mut().entity_mut(entity).insert((
            MeshMaterial3d(damaged.clone()),
            crate::damage_parts::Original(intact.clone()),
        ));
        app.world_mut().resource_mut::<Atlas>().0.clear();
        app.world_mut()
            .resource_mut::<runtime::State>()
            .constant(Mode::Off, 0);
        app.update();
        let cracked_owned = current(&app);
        assert_ne!(cracked_owned, damaged);
        assert_eq!(check(&app, &response, &crack_image), child);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&cracked_owned)
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        assert_eq!(
            app.world()
                .get::<crate::damage_parts::Original>(entity)
                .unwrap()
                .0,
            intact
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&intact)
                .unwrap()
                .emissive,
            LinearRgba::rgb(0.7, 0.7, 0.7)
        );
        // Lose only our cached alias rows; canonical optical-source controls remain.
        // Actual follow must retain its child, so BOTH cracked and Original-owned
        // rows need refreshing even while state and image are unavailable.
        app.world_mut()
            .resource_mut::<Reflective>()
            .0
            .remove(&intact.id());
        app.world_mut()
            .resource_mut::<Reflective>()
            .0
            .remove(&cracked_owned.id());
        app.update();
        assert_eq!(current(&app), cracked_owned);
        assert_eq!(check(&app, &response, &crack_image), child);
        assert_eq!(
            app.world()
                .resource::<Reflective>()
                .0
                .get(&intact.id())
                .unwrap()
                .controls,
            response.controls
        );
        // Restore actual Original contract, then switch to a distinct pending LOW bank.
        app.world_mut()
            .entity_mut(entity)
            .remove::<crate::damage_parts::Original>()
            .insert(MeshMaterial3d(intact.clone()));
        app.world_mut()
            .resource_mut::<runtime::State>()
            .constant(Mode::Brake, 1);
        app.world_mut()
            .resource_mut::<Atlas>()
            .0
            .insert(high, image.clone());
        app.update();
        assert_eq!(current(&app), intact);
        assert_eq!(check(&app, &response, &image), child);
        let mut low_receipt = receipt.clone();
        low_receipt.bank = low.clone();
        low_receipt.section.lod = 2;
        low_receipt.section.bundle = "LOD2_".into();
        low_receipt.section.joint = "x2_light_brake_pod_bl".into();
        app.world_mut()
            .entity_mut(entity)
            .insert(runtime::Receiver::from_receipt(0, &low_receipt).unwrap());
        app.update();
        let low_owned = current(&app);
        assert_ne!(low_owned, intact);
        assert_eq!(check(&app, &response, &image), child);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&low_owned)
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        app.world_mut()
            .resource_mut::<Atlas>()
            .0
            .insert(low, image.clone());
        app.update();
        assert_eq!(current(&app), low_owned);
        assert_eq!(check(&app, &response, &image), child);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&low_owned)
                .unwrap()
                .emissive,
            LinearRgba::rgb(0.7, 0.7, 0.7)
        );
    }

}
