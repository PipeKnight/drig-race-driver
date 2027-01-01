//! The route's fog on trees. Every tree program the original draws in colour
//! (`tree_foliage_x1`, `tree_facing_x1`, `tree_trunk_x1`, `tree_sheet`,
//! `tree_lowlod`) ends in the fog of the other surfaces: from 30 m on, over
//! `fogDistance`, up to `fogDensityCap`. The forms without `_x1` have none,
//! but `tree_shader_select` (0x970C40) never picks them. The impostor cards
//! blend it in `tree_cards.wgsl`; full trees and forest sheets take
//! [`TreeMaterial`] here.
//!
//! By day both take the light of those programs too ([`Light`]), on display
//! values, instead of the engine's. At night `night_lights.wgsl` does the
//! same with the lamps.
use bevy::{
    asset::uuid_handle,
    ecs::system::SystemParam,
    pbr::{ExtendedMaterial, MaterialExtension},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use grid_formats::{track_environment::Lighting, track_lighting::Fog};
use grid_tools::time_of_day::Mode;
use std::collections::{BTreeMap, HashMap};

use crate::track_surface::InfieldLight;

const FUNCTIONS: Handle<Shader> = uuid_handle!("2b8e6f04-91c7-4d3a-8f52-c60d7a1e93b5");
const SHADER: Handle<Shader> = uuid_handle!("e47a05d9-3c1b-4682-b7fe-084d95c2a61f");

/// `fogColour` times its brightness (a display value) with the cap, and one
/// over the distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Terms {
    pub fog: Vec4,
    pub range: Vec4,
}

impl From<Option<Fog>> for Terms {
    fn from(fog: Option<Fog>) -> Self {
        fog.map_or_else(Self::default, |f| Self {
            fog: (Vec3::from_array(f.colour) * f.brightness).extend(f.density_cap),
            range: Vec4::splat(f.distance.recip()),
        })
    }
}

impl Terms {
    /// Whether a material with these terms has to follow `now`. One without
    /// fog stays without, and a step no display value shows is not worth it.
    pub(crate) fn stale(self, now: Self) -> bool {
        self.range != Vec4::ZERO
            && (!self.fog.abs_diff_eq(now.fog, 1. / 512.)
                || (self.range.x - now.range.x).abs() > 1e-2 * now.range.x)
    }
}

/// `backlightSunColour` with the shadow's strength, `sunDirection` with this
/// light's share of the picture, `backlightAmbientColour`, `backlightColour`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Light {
    sun: Vec4,
    direction: Vec4,
    ambient: Vec4,
    back: Vec4,
}

impl Light {
    pub(crate) fn from_lighting(lighting: &Lighting) -> Option<Self> {
        let (_, rgb) = crate::effective_lighting::PackedLighting::from_static(lighting).ok()?.resolve(Mode::None, None, 0.).ok()?;
        let [height_degrees, rotation_degrees] = lighting.sun()?;
        let sun = grid_formats::track_lighting::Sun { height_degrees, rotation_degrees };
        Some(Self::new(rgb, sun.direction_to_light(), lighting.scalar("shadow_strength").unwrap_or(1.), 1.))
    }

    fn new(rgb: crate::effective_lighting::EffectiveLighting, direction: [f32; 3], shadow: f32, share: f32) -> Self {
        Self {
            sun: Vec3::from(rgb.sun).extend(shadow),
            direction: Vec3::from(direction).normalize_or(Vec3::Y).extend(share),
            ambient: Vec3::from(rgb.ambient).extend(0.),
            back: Vec3::from(rgb.back).extend(0.),
        }
    }

    /// Whether the clock has moved the light by a visible step.
    pub(crate) fn stale(self, now: Self) -> bool {
        const STEP: f32 = 1. / 512.;
        !(self.sun.abs_diff_eq(now.sun, STEP)
            && self.direction.abs_diff_eq(now.direction, STEP)
            && self.ambient.abs_diff_eq(now.ambient, STEP)
            && self.back.abs_diff_eq(now.back, STEP))
    }
}

/// Which lighting a route's trees need in their shader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum SourceLight {
    /// The engine's; `night_lights.wgsl` replaces it on a night route.
    #[default]
    Engine,
    /// The original's by day. The engine's lighting is not compiled in.
    Day,
    /// Both: a route that turns from day to night.
    DayAndNight,
}

impl SourceLight {
    /// `GRID_TREE_LIGHT=engine` keeps the engine's lighting, for review.
    /// A phone takes the original's by day in its plain look too: the engine's
    /// lighting over all those leaves hung the Adreno 740 for half a second at a
    /// time (row 903). It keeps the engine's where day turns to night: that
    /// shader holds both kinds of light and has not run on one.
    /// `GRID_TREE_LIGHT=source` tries it.
    fn choose(light: Option<Light>, enhanced: bool, night: Mode, phone: bool, switch: Option<&str>) -> Self {
        if light.is_none() || !(enhanced || phone) || switch == Some("engine") {
            return Self::Engine;
        }
        match night {
            Mode::None => Self::Day,
            Mode::Timeline if phone && switch != Some("source") => Self::Engine,
            Mode::Timeline => Self::DayAndNight,
            Mode::ForcedNight => Self::Engine,
        }
    }

    pub(crate) fn defs(self) -> &'static [&'static str] {
        match self {
            Self::Engine => &[],
            Self::Day => &["GRID_TREE_DAY", "GRID_TREE_DAY_ONLY"],
            Self::DayAndNight => &["GRID_TREE_DAY", "GRID_TREE_NIGHT"],
        }
    }
}

/// The program that draws a full tree's part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `tree_foliage_x1`: the normal map lies about the vertex normal.
    #[default]
    Foliage,
    /// `tree_facing_x1`: about the direction to the eye.
    Facing,
    /// `tree_sheet`: no normal map and no shadow.
    Sheet,
    /// `tree_trunk_x1_shadowed`: as foliage, but the only one that reads the
    /// sun's shadow by day.
    Trunk,
}

/// How much of each tree stands in the route's static shadow. By day the
/// original draws crowns and cards with the programs that take this one value
/// per tree and no shadow map (0x953BC0 binds the other set only once the
/// lamps come on), so a crown never darkens under its neighbours or itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shade {
    /// The ornament instance of the first tree.
    pub first: u32,
    /// Shaded points of five, by tree.
    pub shaded: Vec<u8>,
}

impl Shade {
    /// The tag the shaders read as `tree_shade`; a tree without one is lit.
    pub(crate) fn tag(&self, level: Option<&crate::ornament_lod::OrnamentLevel>) -> Option<bevy::mesh::MeshTag> {
        let tree = level?.instance.checked_sub(self.first)?;
        let &shaded = self.shaded.get(tree as usize)?;
        (shaded > 0).then_some(bevy::mesh::MeshTag(shaded.into()))
    }
}

/// 0x971A20: of the four corners of the tree's box and its foot, those where
/// the static shadow reaches the tree's height or more.
pub(crate) fn shaded_points(min: Vec3, max: Vec3, foot: Vec3, shadow: impl Fn(f32, f32) -> f32) -> u8 {
    let height = max.y - min.y;
    [(min.x, min.z), (max.x, min.z), (min.x, max.z), (max.x, max.z), (foot.x, foot.z)]
        .into_iter()
        .map(|(x, z)| u8::from(height <= shadow(x, z)))
        .sum()
}

/// What the loader found for one part of a full tree or a sheet.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    pub kind: Kind,
    /// `LightWrap` and `InvFoliageDensity`.
    pub wrap: f32,
    pub density: f32,
    /// Key of its normal map in [`crate::tree_cards::Cards::normals`].
    pub normal: Option<String>,
}

/// The route's saved light and fog; `GRID_TREE_FOG=0` leaves the fog out, for
/// review.
#[derive(Resource, Clone, Copy, Default)]
pub(crate) struct TreeFog {
    pub fog: Option<Fog>,
    pub light: Light,
    pub source: SourceLight,
}

/// The parts [`attach`] lights, with their normal maps (DDS).
#[derive(Resource, Default)]
struct Trees {
    shade: Shade,
    parts: BTreeMap<String, Tree>,
    normals: BTreeMap<String, Vec<u8>>,
}

/// The alpha below which a leaf lets the sun through in the shadow pass. The
/// eye sees leaves cut at [`crate::source_trees::leaf_cut`]; their shadow keeps
/// the gaps it had before, which the owner finds realistic (row 252).
const CASTER_CUT: f32 = 0.5;

/// AUTHORED: the share of the sun a trunk keeps in the shadow map's shade. The
/// original's trunks are bright, because only flat cards cast there; here the
/// whole crown casts, and a crown is not solid. A trunk behind a house or a hill
/// stays dark by its tree's stored shade. `GRID_TRUNK_SUN` (hundredths) for
/// review.
fn trunk_sun() -> f32 {
    crate::dev::var("GRID_TRUNK_SUN").ok().and_then(|v| v.parse::<u8>().ok()).map_or(0.5, |v| f32::from(v.min(100)) / 100.)
}

/// `base` as the shadow twins and the fade proxies cast it.
fn caster(base: &StandardMaterial) -> StandardMaterial {
    let mut plain = base.clone();
    if let AlphaMode::Mask(_) = plain.alpha_mode {
        plain.alpha_mode = AlphaMode::Mask(CASTER_CUT);
    }
    plain
}

pub(crate) type TreeMaterial = ExtendedMaterial<StandardMaterial, Fogged>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
#[bind_group_data(SourceLight)]
pub(crate) struct Fogged {
    #[uniform(100)]
    light: Light,
    #[uniform(100)]
    fog: Vec4,
    #[uniform(100)]
    range: Vec4,
    // LightWrap, InvFoliageDensity, the kind, 1 with a normal map.
    #[uniform(100)]
    surface: Vec4,
    // CASTER_CUT and the share of the sun a trunk keeps under leaves.
    #[uniform(100)]
    shadow: Vec4,
    #[texture(101)]
    #[sampler(102)]
    normals: Option<Handle<Image>>,
    source: SourceLight,
}

impl From<&Fogged> for SourceLight {
    fn from(tree: &Fogged) -> Self {
        tree.source
    }
}

impl MaterialExtension for Fogged {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // The depth and motion passes test the alpha of the same mip.
    fn prepass_fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment && fragment.shader == SHADER {
            fragment.shader_defs.extend(key.bind_group_data.defs().iter().map(|&def| def.into()));
        }
        Ok(())
    }
}

/// Registers the shared functions, the route's light and fog and the trees'
/// material.
pub(crate) fn install(app: &mut App, cards: &mut crate::tree_cards::Cards, enhanced: bool, night: Mode) {
    let source = SourceLight::choose(
        cards.light,
        enhanced,
        night,
        crate::mobile::enabled(),
        crate::dev::var("GRID_TREE_LIGHT").ok().as_deref(),
    );
    if source != SourceLight::Day {
        // A race whose sun moves counts every tree as lit (registry +0x8D58).
        cards.shade = Shade::default();
    }
    let trees = Trees {
        shade: cards.shade.clone(),
        normals: cards
            .trees
            .values()
            .filter_map(|tree| tree.normal.clone())
            .filter_map(|key| Some((key.clone(), cards.normals.get(&key)?.clone())))
            .collect(),
        parts: std::mem::take(&mut cards.trees),
    };
    let atlases: std::collections::BTreeSet<_> = cards.parts.values().map(|(key, ..)| key.clone()).collect();
    cards.normals.retain(|key, _| atlases.contains(key));
    let fog = cards.fog.filter(|_| crate::dev::var("GRID_TREE_FOG").as_deref() != Ok("0"));
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (handle, source, name) in [
        (FUNCTIONS, include_str!("tree_fog.wgsl"), "grid_tree_fog.wgsl"),
        (SHADER, include_str!("tree_fogged.wgsl"), "grid_tree_fogged.wgsl"),
    ] {
        shaders.insert(handle.id(), Shader::from_wgsl(source, name)).expect("tree fog shader");
    }
    app.insert_resource(TreeFog { fog, light: cards.light.unwrap_or_default(), source })
        .insert_resource(trees)
        .add_plugins(MaterialPlugin::<TreeMaterial>::default())
        .add_systems(PostStartup, attach);
}

#[allow(clippy::too_many_arguments)] // a Bevy system
fn attach(
    mut commands: Commands,
    route: Res<TreeFog>,
    mut trees: ResMut<Trees>,
    settings: Option<Res<crate::graphics::Settings>>,
    cards: Option<Res<crate::tree_cards::Cards>>,
    mut images: ResMut<Assets<Image>>,
    parts: Query<(Entity, &Name, &MeshMaterial3d<StandardMaterial>, Option<&crate::ornament_lod::OrnamentLevel>)>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
) {
    if route.fog.is_none() && route.source == SourceLight::Engine {
        return;
    }
    let Trees { shade, parts: found, normals } = std::mem::take(&mut *trees);
    let normals: BTreeMap<_, _> = normals
        .into_iter()
        .filter(|_| route.source != SourceLight::Engine)
        .filter_map(|(key, dds)| {
            let sampler = settings.as_ref()?.sampler(true);
            let image = crate::texture_upload::image_linear(&dds, sampler, bevy::asset::RenderAssetUsages::RENDER_WORLD)
                .inspect_err(|error| eprintln!("tree normal map {key} skipped: {error}"))
                .ok()?;
            Some((key, images.add(image)))
        })
        .collect();
    let Terms { fog, range } = route.fog.into();
    let mut handles = HashMap::new();
    let mut attached = 0;
    for (entity, name, material, level) in &parts {
        if !name.starts_with("trees/") || cards.as_ref().is_some_and(|c| c.parts.contains_key(name.as_str())) {
            continue;
        }
        let (handle, casts) = handles.entry(material.0.id()).or_insert_with(|| {
            let mut base = standard.get(&material.0).expect("tree material ready").clone();
            let casts = standard.add(caster(&base));
            base.fog_enabled &= range == Vec4::ZERO;
            if let (true, AlphaMode::Mask(_)) = (route.source != SourceLight::Engine, base.alpha_mode) {
                base.alpha_mode = AlphaMode::Mask(crate::source_trees::leaf_cut(false));
            }
            let tree = found.get(name.as_str()).cloned().unwrap_or_default();
            let normals = tree.normal.and_then(|key| normals.get(&key).cloned());
            let surface = Vec4::new(tree.wrap, tree.density, f32::from(tree.kind as u8), f32::from(u8::from(normals.is_some())));
            let shadow = Vec4::new(CASTER_CUT, trunk_sun(), 0., 0.);
            let extension = Fogged { light: route.light, fog, range, surface, shadow, normals, source: route.source };
            (materials.add(ExtendedMaterial { base, extension }), casts)
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            // The shadow twins and the fade proxies cast with a plain material.
            .insert((MeshMaterial3d(handle.clone()), crate::mapped_ornament::ShadowBase(casts.clone())));
        if let Some(tag) = shade.tag(level) {
            commands.entity(entity).insert(tag);
        }
        attached += 1;
    }
    println!(
        "tree_fog attached={attached} materials={} fog={fog:?} inverse_distance={} light={:?} normal_maps={} trees={} shaded={}",
        handles.len(),
        range.x,
        route.source,
        normals.len(),
        shade.shaded.len(),
        shade.shaded.iter().filter(|&&points| points > 0).count()
    );
}

/// The materials of all trees and the ground cover, for a route whose light follows the time of
/// day (Le Mans).
#[derive(SystemParam)]
pub(crate) struct Foggy<'w> {
    cards: Option<ResMut<'w, Assets<crate::tree_cards::CardMaterial>>>,
    trees: Option<ResMut<'w, Assets<TreeMaterial>>>,
    cover: Option<ResMut<'w, Assets<crate::ground_detail::CoverMaterial>>>,
}

impl Foggy<'_> {
    pub(crate) fn follow(&mut self, now: InfieldLight) {
        let light = Light::new(now.rgb, now.sun.direction_to_light(), now.shadow_strength, now.weight);
        if let Some(cards) = self.cards.as_deref_mut() {
            crate::tree_cards::follow(cards, light, now.fog);
        }
        if let Some(trees) = self.trees.as_deref_mut() {
            follow(trees, light, now.fog);
        }
        if let Some(cover) = self.cover.as_deref_mut() {
            crate::ground_detail::follow(cover, light, now.fog.map(|fog| Terms::from(Some(fog))));
        }
    }
}

fn follow(materials: &mut Assets<TreeMaterial>, light: Light, fog: Option<Fog>) {
    let now = fog.map(|fog| Terms::from(Some(fog)));
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, m)| {
            let own = &m.extension;
            (own.source != SourceLight::Engine && own.light.stale(light))
                || now.is_some_and(|now| Terms { fog: own.fog, range: own.range }.stale(now))
        })
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut material) = materials.get_mut(id) {
            material.extension.light = light;
            if let Some(now) = now && material.extension.range != Vec4::ZERO {
                material.extension.fog = now.fog;
                material.extension.range = now.range;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GARAGE: Fog = Fog { base_height: 0., top_height: 883., distance: 100., density_cap: 0.4, colour: [1.; 3], brightness: 2.6364 };

    #[test]
    fn the_routes_fog_becomes_the_programs_constants() {
        let terms = Terms::from(Some(GARAGE));
        assert!(terms.fog.abs_diff_eq(Vec4::new(2.6364, 2.6364, 2.6364, 0.4), 1e-6) && (terms.range.x - 0.01).abs() < 1e-9);
        assert_eq!(Terms::from(None), Terms::default());
        assert!(!terms.stale(terms) && !Terms::default().stale(terms), "switched off stays off");
        assert!(terms.stale(Terms::from(Some(Fog { density_cap: 0.2, ..GARAGE }))));
        assert!(include_str!("tree_fog.wgsl").contains("saturate((range - 30.0) * inverse) * fog.w"));
    }

    /// Only a day needs the original's light in the shader, only a night the
    /// engine's; a phone's forced night keeps its lamps.
    #[test]
    fn a_tree_is_lit_where_it_stands_taller_than_the_stored_shadow() {
        let (min, max, foot) = (Vec3::new(0., 10., 0.), Vec3::new(4., 18., 4.), Vec3::new(2., 10., 2.));
        assert_eq!(shaded_points(min, max, foot, |_, _| 0.), 0);
        assert_eq!(shaded_points(min, max, foot, |_, _| 7.), 0, "an 8 m tree tops a 7 m shadow");
        assert_eq!(shaded_points(min, max, foot, |_, _| 8.), 5);
        assert_eq!(shaded_points(min, max, foot, |x, _| if x < 3. { 9. } else { 0. }), 3);
        let shade = Shade { first: 10, shaded: vec![0, 3] };
        let level = |instance| crate::ornament_lod::OrnamentLevel { instance, level: 0 };
        assert_eq!(shade.tag(Some(&level(11))).map(|t| t.0), Some(3));
        assert!([9, 10, 12].into_iter().all(|i| shade.tag(Some(&level(i))).is_none()));
        assert!(shade.tag(None).is_none());
    }

    #[test]
    fn a_route_compiles_only_the_light_it_needs() {
        let light = Some(Light::default());
        let choose = |light, enhanced, night, switch| SourceLight::choose(light, enhanced, night, false, switch);
        let phone = |night, switch| SourceLight::choose(light, true, night, true, switch);
        assert_eq!(phone(Mode::None, None), SourceLight::Day);
        assert_eq!(SourceLight::choose(light, false, Mode::None, true, None), SourceLight::Day, "a phone's plain look");
        assert_eq!(SourceLight::choose(light, false, Mode::None, true, Some("engine")), SourceLight::Engine);
        assert_eq!(SourceLight::choose(light, false, Mode::Timeline, true, None), SourceLight::Engine);
        assert_eq!(phone(Mode::Timeline, None), SourceLight::Engine);
        assert_eq!(phone(Mode::Timeline, Some("source")), SourceLight::DayAndNight);
        assert_eq!(choose(light, true, Mode::None, None), SourceLight::Day);
        assert_eq!(choose(light, true, Mode::Timeline, None), SourceLight::DayAndNight);
        assert_eq!(choose(light, true, Mode::ForcedNight, None), SourceLight::Engine);
        assert_eq!(choose(light, true, Mode::None, Some("engine")), SourceLight::Engine);
        assert_eq!(choose(light, false, Mode::None, None), SourceLight::Engine);
        assert_eq!(choose(None, true, Mode::None, None), SourceLight::Engine);
    }

    /// The clock moves the light of trees that take it, and only that.
    #[test]
    fn the_light_follows_the_time_of_day() {
        let noon = Light { sun: Vec4::ONE, direction: Vec4::Y, ..default() };
        let evening = Light { sun: Vec4::new(0.5, 0.3, 0.2, 0.4), ..noon };
        assert!(noon.stale(evening) && !noon.stale(noon));
        let mut materials = Assets::<TreeMaterial>::default();
        let mut add = |source| materials.add(ExtendedMaterial { base: default(), extension: Fogged { light: noon, source, ..default() } });
        let (day, engine) = (add(SourceLight::DayAndNight), add(SourceLight::Engine));
        follow(&mut materials, evening, None);
        assert_eq!(materials.get(&day).unwrap().extension.light, evening);
        assert_eq!(materials.get(&engine).unwrap().extension.light, noon);
    }

    /// Trees and sheets change their material and keep the plain one for their
    /// shadows; a car keeps its material.
    #[test]
    fn every_tree_but_no_other_part_takes_the_fog() {
        let mut app = App::new();
        app.insert_resource(TreeFog { fog: Some(GARAGE), ..default() })
            .init_resource::<Trees>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<TreeMaterial>>()
            .add_systems(Update, attach);
        let plain = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            alpha_mode: AlphaMode::Mask(0.25),
            ..default()
        });
        let mut spawn = |name: &str| app.world_mut().spawn((Name::new(name.to_owned()), MeshMaterial3d(plain.clone()))).id();
        let (trees, car) = (["trees/leaf", "trees/sheet/a", "trees/facing/b"].map(&mut spawn), spawn("car0/Matt"));
        app.update();
        for tree in trees {
            let tree = app.world().entity(tree);
            assert!(tree.contains::<MeshMaterial3d<TreeMaterial>>() && !tree.contains::<MeshMaterial3d<StandardMaterial>>());
            let casts = &tree.get::<crate::mapped_ornament::ShadowBase>().unwrap().0;
            let standard = app.world().resource::<Assets<StandardMaterial>>();
            assert_eq!(standard.get(casts).unwrap().alpha_mode, AlphaMode::Mask(CASTER_CUT));
        }
        assert!(app.world().entity(car).contains::<MeshMaterial3d<StandardMaterial>>());
        let mut materials = app.world_mut().resource_mut::<Assets<TreeMaterial>>();
        assert_eq!(materials.len(), 1, "one material, one copy");
        assert_eq!(materials.iter().next().unwrap().1.base.alpha_mode, AlphaMode::Mask(0.25));
        follow(&mut materials, Light::default(), Some(Fog { distance: 50., ..GARAGE }));
        assert!((materials.iter().next().unwrap().1.extension.range.x - 0.02).abs() < 1e-9);
    }
}
