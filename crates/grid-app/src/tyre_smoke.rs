//! Tyre smoke presentation (TYRE_SMOKE_RESEARCH.md): the source-data particle
//! simulation in `grid_tools::tyre_smoke` advances once per successful physics
//! tick for the player and every opponent; this module draws its sprites as
//! camera-facing (or plane-aligned) quads, one alpha-blended mesh per shipped
//! texture, sorted back to front, lit once per particle as the original's
//! particle shaders do (`tyre_smoke.wgsl`). Presentation only, never feeds
//! physics.
use super::mesh_stream::{MeshStream, Quad, QuadMesh};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    camera::{
        primitives::Aabb,
        visibility::{NoFrustumCulling, VisibilitySystems},
    },
    image::ImageSampler,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use grid_formats::track_lighting::ParticleLight;
use grid_tools::tyre_smoke::{self as smoke, Library, SMOKE_TEXTURES, Smoke, Sprite};
use std::sync::Arc;

#[cfg(feature = "dlaa")]
#[path = "native_thin_reduced_assets.rs"]
mod native_thin_reduced_assets;
#[cfg(feature = "dlaa")]
pub(crate) use native_thin_reduced_assets::ThinSmokeMaterials;

const SHADER: Handle<Shader> = uuid_handle!("6d1f3b52-0c47-4a8e-9b1e-5f2a7c9d4e31");

/// Textures only other effects smoke with (`effect_systems`): the radiator's
/// steam is the one `smokeHalf` texture the tyres do not use. One frame each.
const GUEST_TEXTURES: [&str; 1] = ["Smoke08.tga"];

/// The smoke's textures, the layers of its one image.
pub(crate) const SHEETS: usize = SMOKE_TEXTURES.len() + GUEST_TEXTURES.len();

/// The smoke meshes: what the boundary replays into the reduced buffer. One, so
/// that the order of the sprites is that of its indices (`Slots`).
pub(crate) const GROUPS: usize = 1;

/// The texture of each layer: the tyre smoke's, then the guests'.
pub(crate) fn textures(library: &Library) -> Vec<&str> {
    library.texture_names().into_iter().chain(GUEST_TEXTURES).collect()
}

/// The burnout rings' texture, the one without the sun's light.
const RING: &str = "Wheel_spin.tga";

/// An unlit material whose fragment applies the original particle light.
pub(crate) type SmokeMaterial = ExtendedMaterial<StandardMaterial, SmokeLight>;

/// The particle light colours (track lighting.xml), see `tyre_smoke.wgsl`.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub(crate) struct SmokeLight {
    /// `pfxSunColour`; w = 1 for the lit smoke stream, 0 for the fakelight
    /// burnout rings.
    #[uniform(100)]
    sun: Vec4,
    /// `pfxPreMultipliedAmbientColour`; w = 1 with `sheets`.
    #[uniform(101)]
    ambient: Vec4,
    /// `pfxUnlitAmbientColour`; w = the layer of `sheets` with the fakelight.
    #[uniform(102)]
    unlit: Vec4,
    /// The reduced scene depth the reduced smoke pass fades against (F645,
    /// smoke_reduced.rs); unused by the full-size draw.
    #[texture(103, sample_type = "depth")]
    depth: Handle<Image>,
    /// All smoke textures, one per layer; the vertices' u says which
    /// (`on_sheet`). None: the material's own base colour texture.
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    sheets: Option<Handle<Image>>,
}

impl MaterialExtension for SmokeLight {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

impl SmokeLight {
    /// Burnout_circles (the only Wheel_spin emitter) is `basicDepthAlphaBlendHalf`,
    /// shader `pfx_unlit_half_depth` (fakelight); every other smoke emitter is
    /// `smokeHalf`, `pfx_half_smoke` with the lit stream (effects/config.xml).
    fn new(light: &ParticleLight, texture: &str, depth: Handle<Image>) -> Self {
        Self::of(light, texture != RING, depth)
    }

    /// New colours for the same stream.
    fn set(&mut self, light: &ParticleLight) {
        let sheets = self.sheets.clone();
        *self = Self::of(light, self.sun.w > 0.5, self.depth.clone()).with(sheets);
    }

    /// The lit stream of `effects/config.xml`, or the fakelight of its
    /// standard stream.
    fn of(light: &ParticleLight, lit: bool, depth: Handle<Image>) -> Self {
        Self {
            sun: Vec3::from_array(light.sun).extend(if lit { 1. } else { 0. }),
            ambient: Vec3::from_array(light.ambient).extend(0.),
            unlit: Vec3::from_array(light.unlit_ambient).extend(0.),
            depth,
            sheets: None,
        }
    }

    fn with(mut self, sheets: Option<Handle<Image>>) -> Self {
        self.ambient.w = sheets.is_some() as u8 as f32;
        self.unlit.w = SMOKE_TEXTURES.iter().position(|t| *t == RING).unwrap_or(SHEETS) as f32;
        self.sheets = sheets;
        self
    }
}

/// The reduced smoke buffer's scene depth (F645): an image so that the smoke
/// material can sample it; smoke_reduced.rs sizes it to the view.
#[derive(Resource, Clone, bevy::render::extract_resource::ExtractResource)]
pub(crate) struct SmokeDepth(pub Handle<Image>);

impl SmokeDepth {
    /// A depth image of `size` that is drawn into and sampled.
    pub(crate) fn image(size: UVec2) -> Image {
        let mut image = Image::new_uninit(
            bevy::render::render_resource::Extent3d {
                width: size.x.max(1),
                height: size.y.max(1),
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            bevy::render::render_resource::TextureFormat::Depth32Float,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::RENDER_ATTACHMENT;
        image
    }
}

/// Default keeps the original five texture groups and draw system unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SmokeOrder {
    #[default]
    Groups,
    Sprites,
}

#[derive(Resource)]
pub(crate) struct TyreSmoke {
    smoke: Smoke,
    pool: Option<SpritePool>,
    last: Option<(u64, u64)>,
    meshes: Vec<Handle<Mesh>>,
    /// The group entities (identity transform), for their sort centre.
    entities: Vec<Entity>,
    /// Each group's capacity: the sprites are streamed into it (F394).
    quads: Vec<QuadMesh>,
    /// Groups whose mesh already draws nothing: an empty group leaves it
    /// untouched instead of rewriting it every frame (F392).
    hidden: Vec<bool>,
    /// Whether the groups' entities are visible, all or none (`groups_shown`).
    shown: bool,
    /// Camera position of the last drawn frame (distance level of detail).
    eye: [f32; 3],
    /// The draw order of the emitters.
    slots: Slots,
    /// Sprites drawn in the last frame.
    drawn: usize,
    light: ParticleLight,
    /// Frame counter for the periodic log line.
    frames: u64,
    /// This frame's `smokeHalf` sprites of other effects (contact_sparks.rs):
    /// drawn with the smoke, whose light, order and soft edge they share.
    guests: Vec<Sprite>,
}

/// What the smoke reads of a replayed car, as [`smoke::CarInput::read`]
/// reads a live one (crate::replay_effects).
pub(crate) fn replayed_input(car: &crate::replay::frame::Car, ai: bool) -> smoke::CarInput {
    let e = &car.effects;
    smoke::CarInput {
        pose: car.pose.to_mat4().to_cols_array(),
        velocity: car.velocity.to_array(),
        speed: e.speed,
        mass: e.mass,
        handbrake: e.handbrake,
        rear_coefficient: e.rear_coefficient,
        open_wheel: e.open_wheel,
        ai,
        staged: e.staged_smoke,
        wheels: std::array::from_fn(|i| {
            let g = &car.geometry[i];
            let w = &e.wheels[i];
            let mut contact: [f32; 3] = std::array::from_fn(|a| {
                g.anchor[a] + g.deformation_translation[a] + g.axis[a] * car.wheels[i].displacement
            });
            contact[1] -= w.radius;
            smoke::WheelInput {
                token: w.token,
                rim: e.wheel_exclusions >> i & 1 != 0,
                contact,
                spin: w.omega,
                load: w.load,
                excess: w.excess,
                handbraked: w.handbraked,
                rear_term: w.rear_term,
                steer: w.steer,
                front: g.anchor[2] > 0.,
                left: g.anchor[0] < 0.,
            }
        }),
    }
}

/// The smoke's simulation state: a replay checkpoint (crate::replay_effects).
#[derive(Clone)]
pub(crate) struct Saved {
    smoke: Smoke,
    last: Option<(u64, u64)>,
}

impl Saved {
    pub(crate) fn bytes(&self) -> usize {
        self.smoke.particle_count() * 96
    }
}

impl TyreSmoke {
    pub(crate) fn save(&self) -> Saved {
        Saved {
            smoke: self.smoke.clone(),
            last: self.last,
        }
    }

    pub(crate) fn restore(&mut self, saved: &Saved) {
        self.smoke.clone_from(&saved.smoke);
        self.last = saved.last;
    }

    /// No smoke (a segment start).
    pub(crate) fn reset(&mut self) {
        self.smoke.clear();
    }

    /// One tick of every car (`tick`, and the replay's re-run).
    pub(crate) fn step(&mut self, cars: &[smoke::CarInput]) {
        let eye = self.eye;
        self.smoke.tick(cars, eye, grid_tools::source_vehicle::DELTA);
    }

    /// The race goes on from `(segment, tick)` with this state (a jump-in).
    pub(crate) fn continue_from(&mut self, key: (u64, u64)) {
        self.last = Some(key);
    }

    pub(crate) fn particles(&self) -> usize {
        self.smoke.particle_count()
    }

    pub(crate) fn guests(&mut self) -> &mut Vec<Sprite> {
        &mut self.guests
    }

    /// The smoke's index of a particle texture.
    pub(crate) fn texture(&self, name: &str) -> Option<usize> {
        textures(self.smoke.library()).iter().position(|t| *t == name)
    }

    /// The smoke group meshes (Performance test, `perf_test`).
    pub(crate) fn mesh_handles(&self) -> &[Handle<Mesh>] {
        self.pool.as_ref().map_or(&self.meshes, |pool| &pool.meshes)
    }

    /// The material of particles with a texture the tyre smoke does not have:
    /// the same light and soft edge, `lit` or as the standard stream.
    pub(crate) fn material(&self, image: Handle<Image>, lit: bool, depth: &SmokeDepth) -> SmokeMaterial {
        smoke_material(image, SmokeLight::of(&self.light, lit, depth.0.clone()))
    }
    /// Sprites drawn in the last frame (the reduced smoke buffer runs only
    /// when there are any, F645).
    pub(crate) fn drawn(&self) -> usize {
        self.drawn
    }
}

pub(crate) fn install(
    app: &mut App,
    root: &std::path::Path,
    mode: SmokeOrder,
    light: ParticleLight,
) {
    let loaded = Library::load(root).and_then(|library| {
        let textures = smoke::load_textures(root, &textures(&library))?;
        Ok((Arc::new(library), textures))
    });
    match loaded {
        Ok((library, textures)) => {
            println!(
                "tyre_smoke version=1 event=loaded systems={} textures={} particle_limit={} fidelity=experimental light=per-particle pfx_sun={:?} pfx_ambient={:?} pfx_unlit={:?}",
                library.system_count(),
                textures.len(),
                library.particle_limit(),
                light.sun,
                light.ambient,
                light.unlit_ambient
            );
            crate::display_blend::install(app).expect("display blend shader handle");
            app.world_mut()
                .resource_mut::<Assets<Shader>>()
                .insert(
                    SHADER.id(),
                    Shader::from_wgsl(include_str!("tyre_smoke.wgsl"), "grid_tyre_smoke.wgsl"),
                )
                .expect("tyre smoke shader handle");
            app.add_plugins(MaterialPlugin::<SmokeMaterial>::default());
            #[cfg(feature = "dlaa")]
            if app.world().contains_resource::<crate::native_thin_geometry::Enabled>() {
                native_thin_reduced_assets::install(app);
            }
            let depth = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(SmokeDepth::image(UVec2::ONE));
            app.insert_resource(SmokeDepth(depth));
            app.insert_resource(TyreSmoke {
                smoke: Smoke::new(library.clone()),
                pool: (mode == SmokeOrder::Sprites).then(SpritePool::default),
                last: None,
                meshes: Vec::new(),
                entities: Vec::new(),
                quads: Vec::new(),
                hidden: Vec::new(),
                shown: true,
                eye: [0.; 3],
                slots: Slots::default(),
                drawn: 0,
                light,
                frames: 0,
                guests: Vec::new(),
            })
            .insert_resource(Pending(Some((library, textures, light))))
            .add_systems(Startup, setup)
            .add_systems(Update, follow_light
                .after(crate::le_mans_event::tick)
                .run_if(resource_exists::<crate::timeline_lighting::TimelineLighting>))
            .add_systems(FixedUpdate, tick.after(super::drive_tick));
            match mode {
                SmokeOrder::Groups => {
                    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                        app.init_resource::<Coverage>()
                            .add_plugins(bevy::render::extract_resource::ExtractResourcePlugin::<Coverage>::default());
                    }
                    app.add_systems(
                        PostUpdate,
                        draw.after(TransformSystems::Propagate)
                            .before(VisibilitySystems::VisibilityPropagate),
                    );
                }
                SmokeOrder::Sprites => {
                    app.add_systems(
                        PostUpdate,
                        draw_sprites
                            .after(TransformSystems::Propagate)
                            .before(VisibilitySystems::VisibilityPropagate),
                    );
                }
            }
        }
        Err(error) => warn!("Tyre smoke unavailable; driving continues: {error}"),
    }
}

type Loaded = (
    Arc<Library>,
    std::collections::HashMap<String, (Vec<u8>, u32)>,
    ParticleLight,
);
#[derive(Resource)]
struct Pending(Option<Loaded>);

fn setup(
    mut commands: Commands,
    mut pending: ResMut<Pending>,
    mut state: ResMut<TyreSmoke>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SmokeMaterial>>,
    depth: Res<SmokeDepth>,
) {
    let Some((library, textures, light)) = pending.0.take() else {
        return;
    };
    if let Some(pool) = &mut state.pool {
        for name in self::textures(&library) {
            let image = match super::texture_upload::image(
                &textures[name].0,
                ImageSampler::linear(),
                RenderAssetUsages::RENDER_WORLD,
            ) {
                Ok(image) => images.add(image),
                Err(error) => {
                    warn!("tyre smoke texture {name}: {error}");
                    Handle::default()
                }
            };
            pool.materials.push(materials.add(smoke_material(image, SmokeLight::new(&light, name, depth.0.clone()))));
        }
    } else {
        let layers: Vec<&[u8]> = self::textures(&library).into_iter().map(|name| &textures[name].0[..]).collect();
        let image = match sheets(&layers) {
            Ok(image) => images.add(image),
            Err(error) => {
                warn!("tyre smoke textures: {error}");
                return;
            }
        };
        let light = SmokeLight::of(&light, true, depth.0.clone()).with(Some(image));
        let material = materials.add(SmokeMaterial { base: unlit_base(None), extension: light });
        let mesh = meshes.add(empty_mesh());
        let entity = commands.spawn((
            Name::new("Tyre smoke"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
        ));
        state.entities.push(entity.id());
        state.quads.push(QuadMesh::default());
        state.meshes.push(mesh);
        state.hidden.push(true);
    }
}

/// Le Mans: the smoke's light follows the race's clock.
fn follow_light(
    timeline: Res<crate::timeline_lighting::TimelineLighting>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut state: ResMut<TyreSmoke>,
    mut materials: ResMut<Assets<SmokeMaterial>>,
    mut static_light: Local<Option<ParticleLight>>,
) {
    let base = *static_light.get_or_insert(state.light);
    let light = timeline.particle_light(base, event.map_or_else(crate::sky::static_start, |e| e.time_of_day));
    let all = |l: &ParticleLight| [l.sun, l.ambient, l.unlit_ambient].concat();
    // The original keeps 8 bits a channel.
    if all(&light).iter().zip(all(&state.light)).all(|(a, b)| (a - b).abs() < 1. / 255.) {
        return;
    }
    state.light = light;
    for (_, material) in materials.iter_mut() {
        material.extension.set(&light);
    }
}

fn smoke_material(image: Handle<Image>, extension: SmokeLight) -> SmokeMaterial {
    SmokeMaterial { base: unlit_base(Some(image)), extension }
}

fn unlit_base(image: Option<Handle<Image>>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: image,
        // Lit in the extension's fragment, once per particle.
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    }
}

/// The DDS files of the smoke as the layers of one image. They come in two
/// formats, so they are unpacked to RGBA8. A smaller file (Smoke08) keeps its
/// own levels as the lower ones of its layer; those above are enlarged from it
/// as the sampler would.
fn sheets(files: &[&[u8]]) -> Result<Image, String> {
    use bevy::render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    };
    use grid_formats::texture::Format;
    let number = |f: &[u8], at: usize| f.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let shape = |f: &[u8]| [number(f, 16), number(f, 12), number(f, 28).max(1)];
    let largest = files.iter().map(|f| shape(f)).max().ok_or("none")?;
    let [width, height, levels] = largest;
    let mut data = Vec::new();
    for file in files {
        let [w, h, l] = shape(file);
        let above = levels.saturating_sub(l);
        if above > 8 || [w << above, h << above, l + above] != largest || file.len() < 128 {
            return Err(format!("{:?} beside {largest:?}", [w, h, l]));
        }
        let format = match &file[84..88] {
            b"DXT1" => Format::Bc1,
            b"DXT3" => Format::Bc2,
            b"DXT5" => Format::Bc3,
            _ => Format::Bgra8,
        };
        let own = super::texture_upload::decode_format_levels(&file[128..], w, h, l, format)
            .ok_or("a texture is cut short")?;
        let mut upper = Vec::new();
        for k in 0..above {
            let below = upper.last().map_or(&own[..(w * h * 4) as usize], |v: &Vec<u8>| &v[..]);
            upper.push(doubled(below, (w << k) as usize, (h << k) as usize));
        }
        data.extend(upper.into_iter().rev().flatten());
        data.extend(own);
    }
    let mut image = Image::new_uninit(
        Extent3d { width, height, depth_or_array_layers: files.len() as u32 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    image.sampler = ImageSampler::linear();
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    Ok(image)
}

/// An sRGB RGBA8 level at twice its size, filtered in linear light.
fn doubled(level: &[u8], width: usize, height: usize) -> Vec<u8> {
    let texel = |x: usize, y: usize| -> LinearRgba {
        let at = (y.min(height - 1) * width + x.min(width - 1)) * 4;
        Srgba::from_u8_array([level[at], level[at + 1], level[at + 2], level[at + 3]]).into()
    };
    // Texel n of the large level lies at n / 2 - 1/4 of the small one.
    let near = |n: usize| if n % 2 == 1 { (n / 2, n / 2 + 1) } else { (n / 2, (n / 2).saturating_sub(1)) };
    let mut out = Vec::with_capacity(level.len() * 4);
    for y in 0..height * 2 {
        for x in 0..width * 2 {
            let ((x0, x1), (y0, y1)) = (near(x), near(y));
            let sum: LinearRgba = texel(x0, y0) * 0.5625 + texel(x1, y0) * 0.1875 + texel(x0, y1) * 0.1875 + texel(x1, y1) * 0.0625;
            out.extend(Srgba::from(sum).to_u8_array());
        }
    }
    out
}

/// The quad with its texture's layer in u: 2 x layer + u (`tyre_smoke.wgsl`).
fn on_sheet(mut quad: Quad, layer: usize) -> Quad {
    for uv in &mut quad.uvs {
        uv[0] += 2. * layer as f32;
    }
    quad
}

/// The original's 160 emitter slots (`0x882940`, `0x886900`, `0x886AB0`): it
/// draws slot after slot. An emitter takes the slot that was freed last, at
/// first the lowest, and keeps it while it has particles, so nothing that is
/// seen changes its place in the order.
#[derive(Default)]
struct Slots {
    used: std::collections::BTreeMap<u64, (u32, bool)>,
    free: Vec<u32>,
    made: u32,
}

impl Slots {
    /// The slot of every sprite's emitter; the slots of the others fall free.
    fn of(&mut self, sprites: &[Sprite]) -> Vec<u32> {
        let mut last = None;
        let slots = sprites
            .iter()
            .map(|s| match last {
                Some((source, slot)) if source == s.source => slot,
                _ => {
                    let (free, made) = (&mut self.free, &mut self.made);
                    let used = self.used.entry(s.source).or_insert_with(|| {
                        let next = *made;
                        (free.pop().unwrap_or_else(|| { *made += 1; next }), true)
                    });
                    used.1 = true;
                    last = Some((s.source, used.0));
                    used.0
                }
            })
            .collect();
        let free = &mut self.free;
        self.used.retain(|_, (slot, seen)| {
            if !*seen {
                free.push(*slot);
            }
            std::mem::take(seen)
        });
        slots
    }
}

/// The original's order: by slot, in a slot the newest particle first
/// (`0x898650` puts it before the others). `sprites` come in order of birth.
fn in_order(slots: &mut Slots, sprites: Vec<Sprite>) -> Vec<Sprite> {
    let slot = slots.of(&sprites);
    let mut order: Vec<usize> = (0..sprites.len()).collect();
    order.sort_unstable_by_key(|&i| (slot[i], std::cmp::Reverse(i)));
    order.into_iter().map(|i| sprites[i]).collect()
}

fn empty_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0f32; 3]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 1., 0.]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0f32; 4]; 4]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}

/// Advance once per successful player tick (opponents tick in the same
/// FixedUpdate step); reset on a new driving segment.
pub(crate) fn tick(
    mut state: ResMut<TyreSmoke>,
    driving: Res<super::Driving>,
    replay: Option<Res<crate::replay::Replay>>,
) {
    // A replay (and a jump-in's re-run) steps the smoke itself
    // (crate::replay_effects).
    if replay.is_some_and(|r| r.session.is_some()) {
        return;
    }
    let now = (driving.segment, driving.runtime.ticks);
    match state.last {
        Some(last) if last == now => return,
        Some((segment, ticks)) if segment == now.0 && ticks + 1 == now.1 => {}
        _ => state.smoke.clear(),
    }
    state.last = Some(now);
    if now.1 == 0 || driving.paused || driving.failure.is_some() {
        return;
    }
    let mut cars = vec![smoke::CarInput::read(&driving.runtime, false)];
    if let Some(opponents) = &driving.opponents {
        cars.extend(
            opponents
                .multi
                .cars
                .iter()
                .skip(1)
                .map(|car| smoke::CarInput::read(car, true)),
        );
        if let Some(car) = opponents.pacing.smoking.and_then(|i| cars.get_mut(i)) {
            car.staged = true;
        }
    }
    state.step(&cars);
    if now.1.is_multiple_of(25) {
        let player = state
            .smoke
            .wheel_report()
            .first()
            .copied()
            .unwrap_or_default();
        println!(
            "tyre_smoke event=tick tick={} particles={} emitting_wheels={} player_slip_rate={:?}",
            now.1,
            state.smoke.particle_count(),
            state.smoke.emitting_wheels(),
            player.map(|(s, r)| [(s * 100.).round() / 100., (r * 100.).round() / 100.])
        );
    }
}

/// Drawn frames for which the groups stay visible without a sprite, so that
/// their pipelines build behind the loading cover (smoke_reduced::queue).
const WARM_FRAMES: u64 = 600;

/// The groups are drawn all or none: the ordered pass (smoke_boundary/live.rs)
/// takes them together. While nobody smokes they cost the render world a
/// marked, reduced and composed pass of nothing.
fn groups_shown(sprites: usize, frames: u64) -> bool {
    sprites > 0 || frames < WARM_FRAMES
}

/// The original's near fade of every particle (`0x887507..0x88758B`): the alpha
/// goes from nothing 0.55 m before the camera (`0xCB0DC0`) to all of it at 1.7 m
/// (`0xCC16A4`). Without it a sprite the camera flies through covers the picture
/// and is gone in the next frame.
fn near_fade(depth: f32) -> f32 {
    ((depth - 0.55) / (1.7 - 0.55)).clamp(0., 1.)
}

/// `name=0` turns a part of the drawing off, for comparisons.
fn part(name: &'static str, on: &std::sync::OnceLock<bool>) -> bool {
    *on.get_or_init(|| crate::dev::var_os(name).is_none_or(|v| v != "0"))
}

/// The part of the latest tick that the frame shows; None without a race.
#[derive(bevy::ecs::system::SystemParam)]
struct Shown<'w> {
    driving: Option<Res<'w, super::Driving>>,
    replay: Option<Res<'w, crate::replay::Replay>>,
}

impl Shown<'_> {
    fn part(&self) -> Option<f32> {
        let session = self.replay.as_ref().and_then(|r| r.session.as_ref());
        self.driving.as_ref().map(|driving| crate::replay::drawn_part(session, driving))
    }
}

/// The sprites as the camera sees them: between the last two ticks like the cars,
/// faded near the camera, in the order they are drawn.
fn seen(state: &mut TyreSmoke, camera: &GlobalTransform, part_of_tick: Option<f32>) -> Vec<Sprite> {
    static BETWEEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static NEAR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if let Some(shown) = part_of_tick && part("GRID_SMOKE_BETWEEN", &BETWEEN) {
        state.smoke.show(shown);
    }
    let (eye, forward, near) = (camera.translation(), *camera.forward(), part("GRID_SMOKE_NEAR", &NEAR));
    let sprites = state.smoke.sprites().iter().chain(&state.guests).copied();
    let sprites = in_order(&mut state.slots, sprites.filter(|s| s.texture < SHEETS).collect());
    if !near {
        return sprites;
    }
    sprites
        .into_iter()
        .filter_map(|mut s| {
            s.colour[3] *= near_fade((Vec3::from_array(s.position) - eye).dot(forward));
            (s.colour[3] >= 0.001).then_some(s)
        })
        .collect()
}

#[derive(Resource, Clone, Default, bevy::render::extract_resource::ExtractResource)]
pub(crate) struct Coverage(Arc<[[[f32; 3]; 4]]>);

impl Coverage {
    pub(crate) fn rect(world: &World, view: Entity, size: UVec2) -> Option<URect> {
        let quads = &world.get_resource::<Self>()?.0;
        let view = world.get::<bevy::render::view::ExtractedView>(view)?;
        let clip = view.clip_from_world.unwrap_or_else(|| {
            view.clip_from_view * view.world_from_view.to_matrix().inverse()
        });
        Self::project(quads, clip, size)
    }

    fn project(quads: &[[[f32; 3]; 4]], clip: Mat4, size: UVec2) -> Option<URect> {
        if quads.is_empty() {
            return None;
        }
        let mut lo = size.as_vec2();
        let mut hi = Vec2::ZERO;
        // Only the grouped path has a single identity transform. Project
        // actual quad corners, including the plane-aligned sprites.
        for &p in quads.iter().flatten() {
            let v = clip * Vec3::from_array(p).extend(1.);
            if !v.is_finite() || v.w < 0.1 {
                return None;
            }
            let ndc = Vec2::new(v.x, -v.y) / v.w;
            let xy = (ndc * 0.5 + 0.5) * size.as_vec2();
            lo = lo.min(xy);
            hi = hi.max(xy);
        }
        // Half-resolution rasterization, four-tap footprint, 3x3 depth
        // fallback and camera jitter, in full-resolution pixels.
        let min = (lo.floor() - 8.).as_uvec2().min(size);
        let max = (hi.ceil() + 8.).as_uvec2().min(size);
        (min.cmplt(max).all() && (min != UVec2::ZERO || max != size))
            .then_some(URect { min, max })
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;

    #[test]
    fn coverage_inverts_y_and_pads_the_half_resolution_filter() {
        let q = [[-0.5, 0.75, 0.5], [0.0, 0.75, 0.5], [0.0, 0.25, 0.5], [-0.5, 0.25, 0.5]];
        let size = UVec2::new(1024, 512);
        assert_eq!(Coverage::project(&[q], Mat4::IDENTITY, size), Some(URect::new(248, 56, 520, 200)));
        let edge = [[1.1, -0.5, 0.5]; 4];
        assert_eq!(Coverage::project(&[q, edge], Mat4::IDENTITY, size), Some(URect::new(248, 56, 1024, 392)));
    }

    #[test]
    fn coverage_falls_back_if_a_corner_is_unsafe_or_the_union_fills_the_view() {
        let size = UVec2::new(1512, 945);
        let mut quad = [[0., 0., -3.]; 4];
        assert_eq!(Coverage::project(&[], Mat4::IDENTITY, size), None);
        let lens = Mat4::perspective_infinite_reverse_rh(1.0, 1.6, 0.1);
        assert!(Coverage::project(&[quad], lens, size).is_some());
        for z in [0., 1., -0.01, f32::NAN] {
            quad[2][2] = z;
            assert_eq!(Coverage::project(&[quad], lens, size), None);
        }
        let across = [[-2., -2., 0.], [2., -2., 0.], [2., 2., 0.], [-2., 2., 0.]];
        assert_eq!(Coverage::project(&[across], Mat4::IDENTITY, size), None);
    }
}

fn draw(
    mut coverage: Option<ResMut<Coverage>>,
    mut state: ResMut<TyreSmoke>,
    shown: Shown,
    mut visibility: Query<&mut Visibility>,
    camera: Single<&GlobalTransform, With<crate::ViewerCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Res<MeshStream>,
) {
    let state = &mut *state;
    let eye = camera.translation();
    state.eye = eye.to_array();
    let right = camera.right().as_vec3();
    let up = camera.up().as_vec3();
    let library = state.smoke.library().clone();
    let sprites = seen(state, &camera, shown.part());
    if state.meshes.is_empty() {
        return;
    }
    let total = sprites.len();
    if total > 0 || !state.hidden[0] {
        state.hidden[0] = total == 0;
        let quads: Vec<Quad> = sprites
            .iter()
            .map(|s| on_sheet(sprite_quad(s, right, up, library.frame_uv(s.texture, s.frame)), s.texture))
            .collect();
        if let Some(coverage) = &mut coverage {
            coverage.0 = quads.iter().map(|q| q.positions).collect();
        }
        state.quads[0].update(&quads, [0, 1, 2, 0, 2, 3], &state.meshes[0], &mut meshes, &stream);
        // Among other blended meshes the smoke stands at the middle of its
        // sprites; in the reduced buffer it comes after all of them.
        let corners = quads.iter().flat_map(|q| q.positions.map(Vec3::from_array));
        let centre = Aabb::enclosing(corners).map_or(Vec3::ZERO, |aabb| aabb.center.into());
        stream.sort_centre(state.entities[0], centre);
    }
    let shown = groups_shown(total, state.frames);
    if shown != state.shown {
        state.shown = shown;
        for &entity in &state.entities {
            if let Ok(mut visibility) = visibility.get_mut(entity) {
                *visibility = if shown { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
    }
    state.drawn = total;
    state.frames += 1;
    if state.frames.is_multiple_of(600) {
        println!(
            "tyre_smoke event=sample frame={} sprites={total} particles={} emitting_wheels={} dropped={}",
            state.frames,
            state.smoke.particle_count(),
            state.smoke.emitting_wheels(),
            state.smoke.dropped()
        );
    }
}


/// A slot has a unique mesh and entity but uses one of the existing texture materials.
/// Slot identity follows array position, not particle identity: births/deaths can
/// shift slots, so material and all vertex attributes are refreshed on reuse.
struct SpriteSlot {
    entity: Entity,
    quad: QuadMesh,
    texture: usize,
    hidden: bool,
}

#[derive(Default, Resource)]
struct SpritePool {
    materials: Vec<Handle<SmokeMaterial>>,
    meshes: Vec<Handle<Mesh>>,
    slots: Vec<SpriteSlot>,
}

impl SpritePool {
    fn update(
        &mut self,
        sprites: &[(usize, Quad)],
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        stream: &MeshStream,
    ) {
        for (k, (texture, quad)) in sprites.iter().enumerate() {
            // The caller filters unknown texture indices exactly as Groups does.
            let material = &self.materials[*texture];
            if k == self.slots.len() {
                let mesh = meshes.add(empty_mesh());
                let entity = commands
                    .spawn((
                        Name::new(format!("Tyre smoke sprite {k}")),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::IDENTITY,
                        NoFrustumCulling,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ))
                    .id();
                self.meshes.push(mesh);
                self.slots.push(SpriteSlot {
                    entity,
                    quad: QuadMesh::default(),
                    texture: *texture,
                    hidden: false,
                });
            }
            let slot = &mut self.slots[k];
            if slot.texture != *texture {
                commands
                    .entity(slot.entity)
                    .insert(MeshMaterial3d(material.clone()));
                slot.texture = *texture;
            }
            if slot.hidden {
                commands.entity(slot.entity).insert(Visibility::Inherited);
                slot.hidden = false;
            }
            slot.quad.update(
                std::slice::from_ref(quad),
                [0, 1, 2, 0, 2, 3],
                &self.meshes[k],
                meshes,
                stream,
            );
            stream.sort_centre(slot.entity, quad_centre(quad));
        }
        for (k, slot) in self.slots.iter_mut().enumerate().skip(sprites.len()) {
            if !slot.hidden {
                // Also zero the geometry: no stale sprite even if a future schedule
                // edit were to delay visibility propagation. Never reallocates.
                slot.quad
                    .update(&[], [0, 1, 2, 0, 2, 3], &self.meshes[k], meshes, stream);
                commands.entity(slot.entity).insert(Visibility::Hidden);
                stream.sort_centre(slot.entity, Vec3::ZERO);
                slot.hidden = true;
            }
        }
    }
}

fn quad_centre(quad: &Quad) -> Vec3 {
    Aabb::enclosing(quad.positions.map(Vec3::from_array))
        .map_or(Vec3::ZERO, |aabb| aabb.center.into())
}

/// The original lit stream's corner normals (886BD0, normal stream branch
/// 0x88C221, constants 0x88C2AB..0x88C38C): (±1, ±1, 1)/√3 in the billboard
/// basis, the in-plane signs those of the corner and +Z towards the camera,
/// so the interpolated normal rounds the sprite like a ball.
pub(crate) fn ball_normals(axis_x: Vec3, axis_y: Vec3, back: Vec3) -> [[f32; 3]; 4] {
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
        .map(|(sx, sy)| ((axis_x * sx + axis_y * sy + back) / 3f32.sqrt()).to_array())
}

/// The first two rows of the original's look-at frame (`0x4695B0`): the axes of
/// a sprite in the plane with this normal.
fn plane_axes(normal: Vec3) -> (Vec3, Vec3) {
    let up = if normal.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y };
    let x = normal.cross(up).normalize_or(Vec3::X);
    (x, normal.cross(x).normalize_or(Vec3::Y))
}

fn sprite_quad(s: &Sprite, right: Vec3, up: Vec3, uv: [f32; 4]) -> Quad {
    let centre = Vec3::from_array(s.position);
    let (axis_x, axis_y) = s.plane.map_or((right, up), |normal| plane_axes(Vec3::from_array(normal)));
    // The original puts the corners at ±size (886BD0, 0x88B3DB): the
    // stored size is the half extent, so the drawn edge is 2 × size.
    let (sin, cos) = s.rotation.sin_cos();
    let (unit_x, unit_y) = (axis_x * cos + axis_y * sin, axis_y * cos - axis_x * sin);
    let (hx, hy) = (unit_x * s.size[0], unit_y * s.size[1]);
    let [u0, v0, u1, v1] = uv;
    // Data colours are display-referred; vertex colours are linear.
    let c = Color::srgba(s.colour[0], s.colour[1], s.colour[2], s.colour[3]).to_linear();
    Quad {
        positions: [-hx - hy, hx - hy, hx + hy, -hx + hy]
            .map(|corner| (centre + corner).to_array()),
        // The horizon-aligned rings use the unlit fakelight shader: no normal is read.
        normals: match s.plane {
            Some(normal) => [normal; 4],
            None => ball_normals(unit_x, unit_y, right.cross(up)),
        },
        uvs: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
        colour: [c.red, c.green, c.blue, c.alpha],
    }
}

fn draw_sprites(
    mut commands: Commands,
    mut state: ResMut<TyreSmoke>,
    shown: Shown,
    camera: Single<&GlobalTransform, With<crate::ViewerCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Res<MeshStream>,
) {
    let state = &mut *state;
    let eye = camera.translation();
    state.eye = eye.to_array();
    let right = camera.right().as_vec3();
    let up = camera.up().as_vec3();
    let sprites = seen(state, &camera, shown.part());
    let library = state.smoke.library();
    let Some(pool) = &mut state.pool else { return };
    let quads: Vec<_> = sprites
        .iter()
        .filter(|sprite| sprite.texture < pool.materials.len())
        .map(|s| {
            (
                s.texture,
                sprite_quad(s, right, up, library.frame_uv(s.texture, s.frame)),
            )
        })
        .collect();
    pool.update(&quads, &mut commands, &mut meshes, &stream);
    state.drawn = quads.len();
    state.frames += 1;
    if state.frames.is_multiple_of(600) {
        println!(
            "tyre_smoke event=sample frame={} sprites={} particles={} emitting_wheels={} dropped={}",
            state.frames,
            quads.len(),
            state.smoke.particle_count(),
            state.smoke.emitting_wheels(),
            state.smoke.dropped()
        );
    }
}

#[cfg(test)]
mod sprite_pool_tests {
    use super::*;

    fn puff(source: u64, z: f32) -> Sprite {
        Sprite {
            position: [0., 0., z], size: [1.; 2], rotation: 0., colour: [1.; 4],
            texture: 0, frame: 0, plane: None, source,
        }
    }

    /// What two pictures share stands in the same order in both, wherever the
    /// puffs move and whichever others come and go (row 968: a cloud of dark
    /// smoke jumped over white smoke when the layers changed places).
    #[test]
    fn no_puff_changes_its_place_in_the_order() {
        let mut slots = Slots::default();
        let mut living: Vec<(u32, u64)> = Vec::new();
        let mut before: Vec<f32> = Vec::new();
        let mut random = 7u32;
        let mut next = move |n: u32| { random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345); (random >> 16) % n };
        for born in 0..2000 {
            living.retain(|_| next(30) > 0);
            // Emitters start one after the other and smoke at the same time.
            living.push((born, u64::from(born / 40 + next(4))));
            // The number of a puff travels as its place.
            let drawn = in_order(&mut slots, living.iter().map(|&(n, source)| puff(source, n as f32)).collect());
            let now: Vec<f32> = drawn.iter().map(|s| s.position[2]).collect();
            let (a, b): (Vec<f32>, Vec<f32>) = (
                before.iter().copied().filter(|n| now.contains(n)).collect(),
                now.iter().copied().filter(|n| before.contains(n)).collect(),
            );
            assert_eq!(a, b, "after puff {born}");
            before = now;
        }
        assert!(slots.made < 12, "slots are used again: {}", slots.made);
    }

    /// Slot 0 first and the newest puff of a slot first; the slot that fell
    /// free last is the next one taken.
    #[test]
    fn the_order_is_that_of_the_original_slots() {
        let mut slots = Slots::default();
        let order = |slots: &mut Slots, s: &[(u64, f32)]| -> Vec<f32> {
            in_order(slots, s.iter().map(|&(source, z)| puff(source, z)).collect()).iter().map(|s| s.position[2]).collect()
        };
        assert_eq!(order(&mut slots, &[(5, 1.), (9, 2.), (5, 3.)]), [3., 1., 2.]);
        // 5 is gone; its slot 0 goes to 12, which is drawn before 9.
        assert_eq!(order(&mut slots, &[(9, 2.)]), [2.]);
        assert_eq!(order(&mut slots, &[(9, 2.), (12, 4.)]), [4., 2.]);
    }

    #[test]
    fn the_layer_travels_in_u() {
        let q = on_sheet(sprite_quad(&puff(0, 0.), Vec3::X, Vec3::Y, [0., 0., 1., 1.]), 4);
        for (uv, u) in q.uvs.iter().zip([0., 1., 1., 0.]) {
            let layer = (uv[0] * 0.5 + 0.25).floor();
            assert_eq!((layer, uv[0] - 2. * layer), (4., u));
        }
    }

    #[test]
    fn the_layers_of_the_image_are_unpacked_one_after_the_other() {
        let dds = |code: &[u8; 4], data: &[u8]| {
            let mut f = vec![0u8; 128];
            f[12] = 4; f[16] = 4; f[28] = 1;
            f[84..88].copy_from_slice(code);
            f.extend(data);
            f
        };
        let plain = dds(&[0; 4], &[1, 2, 3, 4].repeat(16));
        // BC3: alpha 200 everywhere, colour white.
        let packed = dds(b"DXT5", &[200, 200, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0]);
        let image = sheets(&[&plain, &packed]).unwrap();
        assert_eq!(image.texture_descriptor.size.depth_or_array_layers, 2);
        let data = image.data.unwrap();
        assert_eq!((data.len(), &data[..4], &data[64..68]), (128, &[3, 2, 1, 4][..], &[255, 255, 255, 200][..]));
        assert!(sheets(&[&plain[..140]]).is_err());
    }

    /// The game's own files fit together, or there is no smoke in any race.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_shipped_textures_make_one_image() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let library = Library::load(&root).unwrap();
        let names = textures(&library);
        let files = smoke::load_textures(&root, &names).unwrap();
        let image = sheets(&names.iter().map(|n| &files[*n].0[..]).collect::<Vec<_>>()).unwrap();
        assert_eq!(image.texture_descriptor.size.depth_or_array_layers as usize, SHEETS);
        let bytes: u32 = (0..image.texture_descriptor.mip_level_count).map(|l| {
            (image.texture_descriptor.size.width >> l).max(1) * (image.texture_descriptor.size.height >> l).max(1) * 4
        }).sum();
        assert_eq!(image.data.unwrap().len(), bytes as usize * SHEETS);
    }

    /// Smoke08 is half as large as the others: its own levels stay as they are,
    /// one level below. (Refused at first, and then nothing smoked at all.)
    #[test]
    fn a_smaller_texture_is_enlarged_to_its_layer() {
        let dds = |size: u8, levels: u8, data: &[u8]| {
            let mut f = vec![0u8; 128];
            f[12] = size; f[16] = size; f[28] = levels;
            f.extend(data);
            f
        };
        let large = dds(4, 3, &[9; (16 + 4 + 1) * 4]);
        let small = dds(2, 2, &[[50, 50, 50, 0], [50, 50, 50, 200], [50, 50, 50, 0], [50, 50, 50, 200], [7; 4]].concat());
        let data = sheets(&[&large, &small]).unwrap().data.unwrap();
        let layer = &data[data.len() / 2..];
        let alpha: Vec<u8> = layer[..16].iter().skip(3).step_by(4).copied().collect();
        assert_eq!(alpha, [0, 50, 150, 200]);
        assert!(layer[..64].chunks(4).all(|p| p[..3] == [50; 3]));
        assert_eq!(&layer[64..], &small[128..]);
        assert!(sheets(&[&large, &dds(3, 2, &[0; 80])]).is_err());
    }

    #[test]
    fn particles_fade_near_the_camera() {
        assert_eq!([-1., 0.55, 1.7, 30.].map(near_fade), [0., 0., 1., 1.]);
        assert!((near_fade(1.125) - 0.5).abs() < 1e-6);
    }

    #[derive(Resource, Default)]
    struct Frame(Vec<(usize, Quad)>);

    fn sync(
        mut pool: ResMut<SpritePool>,
        frame: Res<Frame>,
        mut commands: Commands,
        mut meshes: ResMut<Assets<Mesh>>,
        stream: Res<MeshStream>,
    ) {
        pool.update(&frame.0, &mut commands, &mut meshes, &stream);
    }

    fn quad(frame: u8, flat: bool) -> Quad {
        sprite_quad(
            &Sprite {
                position: [13., 2., -27.],
                size: [2., 0.75],
                rotation: 0.63,
                colour: [0.8, 0.24, 0.03, 0.37],
                texture: 0,
                frame,
                plane: flat.then_some([0., 1., 0.]),
                source: 0,
            },
            Vec3::X,
            Vec3::Y,
            [
                frame as f32 * 0.125,
                0.25,
                (frame as f32 + 1.) * 0.125,
                0.75,
            ],
        )
    }

    fn app() -> App {
        let mut app = App::new();
        let mut materials = Assets::<SmokeMaterial>::default();
        let handles = (0..5)
            .map(|_| materials.add(SmokeMaterial::default()))
            .collect();
        app.insert_resource(SpritePool {
            materials: handles,
            ..default()
        })
        .insert_resource(materials)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<MeshStream>()
        .init_resource::<Frame>()
        .add_systems(Update, sync);
        app
    }

    fn set(app: &mut App, values: Vec<(usize, Quad)>) {
        app.world_mut().resource_mut::<Frame>().0 = values;
        app.update();
    }

    #[test]
    fn groups_without_a_sprite_hide_only_after_the_warm_up() {
        assert!(groups_shown(0, 0) && groups_shown(0, WARM_FRAMES - 1));
        assert!(!groups_shown(0, WARM_FRAMES));
        assert!(groups_shown(1, 0) && groups_shown(1, WARM_FRAMES));
    }

    #[test]
    fn sprite_pool_reuses_slots_through_shrink_empty_reset_and_material_frame_swap() {
        let mut app = app();
        set(&mut app, vec![]);
        assert!(app.world().resource::<SpritePool>().meshes.is_empty());
        set(&mut app, vec![(0, quad(0, false)), (2, quad(1, true))]);
        let world = app.world();
        let pool = world.resource::<SpritePool>();
        let entities: Vec<_> = pool.slots.iter().map(|s| s.entity).collect();
        let handles = pool.meshes.clone();
        for (k, entity) in entities.iter().enumerate() {
            assert_eq!(
                *world.get::<Transform>(*entity).unwrap(),
                Transform::IDENTITY
            );
            assert!(world.get::<NoFrustumCulling>(*entity).is_some());
            assert!(world.get::<NotShadowCaster>(*entity).is_some());
            assert!(world.get::<NotShadowReceiver>(*entity).is_some());
            assert_eq!(
                world.resource::<MeshStream>().queued_centre(*entity),
                Some(quad_centre(&quad(k as u8, k == 1)))
            );
            assert_eq!(
                world
                    .resource::<Assets<Mesh>>()
                    .get(&handles[k])
                    .unwrap()
                    .count_vertices(),
                4
            );
        }
        set(&mut app, vec![(4, quad(3, false))]);
        let world = app.world();
        let pool = world.resource::<SpritePool>();
        assert_eq!(pool.meshes, handles);
        assert_eq!(
            world
                .get::<MeshMaterial3d<SmokeMaterial>>(entities[0])
                .unwrap()
                .0,
            pool.materials[4]
        );
        assert_eq!(
            *world.get::<Visibility>(entities[1]).unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            world.resource::<MeshStream>().queued_centre(entities[1]),
            Some(Vec3::ZERO)
        );
        // Tail is also transparent zero-area geometry, without asset replacement.
        let padded = world
            .resource::<MeshStream>()
            .queued(handles[1].id())
            .unwrap();
        let layout = super::super::mesh_stream::VertexLayout::of(
            world.resource::<Assets<Mesh>>().get(&handles[1]).unwrap(),
        );
        for vertex in padded.chunks_exact(layout.stride) {
            let pos = layout.offset(Mesh::ATTRIBUTE_POSITION).unwrap();
            let colour = layout.offset(Mesh::ATTRIBUTE_COLOR).unwrap();
            assert!(vertex[pos..pos + 12].iter().all(|b| *b == 0));
            assert!(vertex[colour..colour + 16].iter().all(|b| *b == 0));
        }
        set(&mut app, vec![]);
        assert!(
            app.world()
                .resource::<SpritePool>()
                .slots
                .iter()
                .all(|s| s.hidden)
        );
        set(
            &mut app,
            vec![(1, quad(4, true)), (3, quad(5, false)), (0, quad(6, true))],
        );
        let world = app.world();
        let pool = world.resource::<SpritePool>();
        assert_eq!(pool.slots.len(), 3);
        assert_eq!(&pool.meshes[..2], &handles);
        assert_eq!(pool.slots[0].entity, entities[0]);
        assert_eq!(pool.slots[1].entity, entities[1]);
        assert_eq!(
            *world.get::<Visibility>(entities[1]).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(world.resource::<Assets<Mesh>>().len(), 3);
        assert_eq!(world.resource::<Assets<SmokeMaterial>>().len(), 5);
        assert_eq!(
            world.resource::<MeshStream>().queued_centre(entities[1]),
            Some(quad_centre(&quad(5, false)))
        );
        // Updated frame/colour/normal/UV/position bytes equal a freshly constructed
        // single-quad asset; mesh IDs are unchanged after shrink and regrowth.
        let mut expected_meshes = Assets::<Mesh>::default();
        let h = expected_meshes.add(empty_mesh());
        QuadMesh::default().update(
            &[quad(5, false)],
            [0, 1, 2, 0, 2, 3],
            &h,
            &mut expected_meshes,
            &MeshStream::default(),
        );
        assert_eq!(
            world
                .resource::<MeshStream>()
                .queued(handles[1].id())
                .unwrap(),
            expected_meshes
                .get(&h)
                .unwrap()
                .create_packed_vertex_buffer_data()
        );
    }

    #[test]
    fn a_level_quad_has_literal_original_size_uv_colour_and_normal() {
        let q = sprite_quad(&Sprite {
            position: [3., 4., 5.], size: [2., 3.], rotation: 0.,
            colour: [1., 0., 1., 0.25], texture: 0, frame: 0, plane: Some([0., 1., 0.]), source: 0,
        }, Vec3::Z, Vec3::Y, [0.125, 0.25, 0.5, 0.75]);
        assert_eq!(q.positions, [[1., 4., 8.], [5., 4., 8.], [5., 4., 2.], [1., 4., 2.]]);
        assert_eq!(q.normals, [[0., 1., 0.]; 4]);
        assert_eq!(q.uvs, [[0.125, 0.75], [0.5, 0.75], [0.5, 0.25], [0.125, 0.25]]);
        assert_eq!(q.colour, [1., 0., 1., 0.25]);
    }

    /// Seen along the wheel's axis the ring is a full square, from behind the
    /// car it is a line.
    #[test]
    fn a_ring_stands_in_the_plane_of_its_wheel() {
        let q = sprite_quad(&Sprite {
            position: [0.; 3], size: [0.4, 0.4], rotation: 0.5,
            colour: [1.; 4], texture: 0, frame: 0, plane: Some([-1., 0., 0.]), source: 0,
        }, Vec3::X, Vec3::Y, [0., 0., 1., 1.]);
        for p in q.positions.map(Vec3::from_array) {
            assert!(p.x.abs() < 1e-6 && (p.length() - 0.4 * 2f32.sqrt()).abs() < 1e-5, "{p}");
        }
    }

    #[test]
    fn billboard_corner_normals_are_the_original_ball_normals() {
        // Camera right +X, up +Y, so the billboard faces +Z; no spin.
        let q = sprite_quad(&Sprite {
            position: [0., 1., -6.], size: [1., 2.], rotation: 0.,
            colour: [1.; 4], texture: 0, frame: 0, plane: None, source: 0,
        }, Vec3::X, Vec3::Y, [0., 0., 1., 1.]);
        let k = 1. / 3f32.sqrt();
        assert_eq!(
            q.normals,
            [[-k, -k, k], [k, -k, k], [k, k, k], [-k, k, k]]
        );
        for (p, n) in q.positions.iter().zip(q.normals) {
            // Each normal leans towards its own corner.
            assert!((p[0] * n[0]) > 0. && ((p[1] - 1.) * n[1]) > 0.);
        }
        // A spun sprite keeps unit normals leaning to the spun corners.
        let spun = sprite_quad(&Sprite { rotation: 0.7, ..Sprite {
            position: [0.; 3], size: [1., 1.], rotation: 0.,
            colour: [1.; 4], texture: 0, frame: 0, plane: None, source: 0,
        } }, Vec3::X, Vec3::Y, [0., 0., 1., 1.]);
        for (p, n) in spun.positions.iter().zip(spun.normals) {
            let (p, n) = (Vec3::from_array(*p), Vec3::from_array(n));
            assert!((n.length() - 1.).abs() < 1e-6);
            assert!((n.truncate() - p.truncate().normalize() * (2f32 / 3.).sqrt()).length() < 1e-5);
        }
    }

    #[test]
    fn wheel_spin_rings_use_the_fakelight_and_other_smoke_the_lit_stream() {
        let light = ParticleLight {
            sun: [0.75, 0.71, 0.66],
            ambient: [1.06, 1.08, 1.13],
            unlit_ambient: [1.; 3],
        };
        let lit = SmokeLight::new(&light, "SM33.tga", Handle::default());
        assert_eq!(lit.sun, Vec4::new(0.75, 0.71, 0.66, 1.));
        assert_eq!(lit.ambient, Vec4::new(1.06, 1.08, 1.13, 0.));
        assert_eq!(SmokeLight::new(&light, "Wheel_spin.tga", Handle::default()).sun.w, 0.);
    }

    #[test]
    fn sprite_meshes_have_the_same_packed_quad_bytes_and_winding_as_group_mesh() {
        let input = [quad(0, false), quad(1, true), quad(2, false)];
        let mut meshes = Assets::<Mesh>::default();
        let stream = MeshStream::default();
        let grouped = meshes.add(empty_mesh());
        QuadMesh::default().update(&input, [0, 1, 2, 0, 2, 3], &grouped, &mut meshes, &stream);
        let mut singles = Vec::new();
        for q in input {
            let h = meshes.add(empty_mesh());
            QuadMesh::default().update(&[q], [0, 1, 2, 0, 2, 3], &h, &mut meshes, &stream);
            let asset = meshes.get(&h).unwrap();
            singles.extend(asset.create_packed_vertex_buffer_data());
            let Some(Indices::U32(indices)) = asset.indices() else {
                panic!("indices")
            };
            assert_eq!(indices, &[0, 1, 2, 0, 2, 3]);
        }
        assert_eq!(
            singles,
            meshes
                .get(&grouped)
                .unwrap()
                .create_packed_vertex_buffer_data()
        );
    }
}

// Append inside tyre_smoke.rs after integration. Private proposal; NOT RUN.
#[cfg(test)]
mod sprite_visibility_reset_regression {
    use super::*;
    use bevy::{
        asset::AssetPlugin, camera::visibility::VisibilityPlugin,
        mesh::skinning::SkinnedMeshInverseBindposes,
    };

    #[derive(Resource, Default)]
    struct Input(Vec<(usize, Quad)>);

    fn sync(
        mut pool: ResMut<SpritePool>,
        input: Res<Input>,
        mut commands: Commands,
        mut meshes: ResMut<Assets<Mesh>>,
        stream: Res<MeshStream>,
    ) {
        pool.update(&input.0, &mut commands, &mut meshes, &stream);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            TransformPlugin,
            VisibilityPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<SmokeMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_resource::<MeshStream>()
        .init_resource::<Input>();
        let handles = (0..5)
            .map(|_| {
                app.world_mut()
                    .resource_mut::<Assets<SmokeMaterial>>()
                    .add(SmokeMaterial::default())
            })
            .collect();
        app.insert_resource(SpritePool {
            materials: handles,
            ..default()
        });
        app.world_mut().spawn((
            Camera3d::default(),
            Transform::IDENTITY,
            crate::ViewerCamera,
        ));
        app
    }

    fn quad() -> Quad {
        Quad {
            positions: [[0., 0., -5.], [1., 0., -5.], [1., 1., -5.], [0., 1., -5.]],
            normals: [[0., 0., 1.]; 4],
            uvs: [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            colour: [1.; 4],
        }
    }

    fn assert_visibility(app: &App, entity: Entity, visible: bool) {
        assert_eq!(
            app.world()
                .get::<InheritedVisibility>(entity)
                .unwrap()
                .get(),
            visible
        );
        assert_eq!(
            app.world().get::<ViewVisibility>(entity).unwrap().get(),
            visible
        );
        let camera = app.world().iter_entities().find(|e| e.contains::<crate::ViewerCamera>()).unwrap();
        let visible_entities = camera.get::<bevy::camera::visibility::VisibleEntities>().unwrap();
        assert_eq!(visible_entities.get(std::any::TypeId::of::<Mesh3d>()).contains(&entity), visible);
    }

    #[test]
    fn stock_visibility_schedule_observes_spawn_shrink_and_regrow_same_update() {
        let mut app = app();
        app.add_systems(
            PostUpdate,
            sync.after(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        );
        app.world_mut().resource_mut::<Input>().0 = vec![(0, quad()), (1, quad())];
        app.update();
        let ids: Vec<_> = app
            .world()
            .resource::<SpritePool>()
            .slots
            .iter()
            .map(|s| s.entity)
            .collect();
        let handles = app.world().resource::<SpritePool>().meshes.clone();
        assert_visibility(&app, ids[0], true);
        assert_visibility(&app, ids[1], true);
        app.world_mut().resource_mut::<Input>().0.truncate(1);
        app.update();
        assert_visibility(&app, ids[0], true);
        assert_visibility(&app, ids[1], false);
        app.world_mut().resource_mut::<Input>().0.clear();
        app.update();
        assert_visibility(&app, ids[0], false);
        assert_visibility(&app, ids[1], false);
        app.world_mut().resource_mut::<Input>().0 = vec![(4, quad()), (3, quad())];
        app.update();
        assert_visibility(&app, ids[0], true);
        assert_visibility(&app, ids[1], true);
        assert_eq!(app.world().resource::<SpritePool>().meshes, handles);
        assert_eq!(app.world().resource::<SpritePool>().slots[1].entity, ids[1]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources; real BMW runtime + keyboard R"]
    fn bmw_istanbul_real_keyboard_reset_clears_smoke_then_reuses_pool() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                use grid_tools::source_vehicle::{Controls, DELTA, Runtime};
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = std::path::Path::new(&root);
                let route =
                    grid_tools::route::Route::new("tracks/europe/istanbul_park/route_0").unwrap();
                let car = crate::CarModel::new(grid_tools::car::BMW).unwrap();
                let mut runtime = Runtime::load(root, &route, &car, "slot_00", 200679).unwrap();
                let mut smoke = Smoke::new(Arc::new(Library::load(root).unwrap()));
                for t in 0..302 {
                    runtime
                        .tick(Controls {
                            throttle: 1.,
                            steering: 1.,
                            handbrake: t >= 190,
                            ..default()
                        })
                        .unwrap();
                    let car = smoke::CarInput::read(&runtime, false);
                    let eye = car.pose[12..15].try_into().unwrap();
                    smoke.tick(&[car], eye, DELTA);
                }
                assert!(smoke.particle_count() > 0);
                assert!(
                    !smoke.sprites().is_empty(),
                    "fixture must exercise an active pool"
                );
                let mut app = app();
                // The camera looks down on the car: smoke behind or at it is not drawn.
                let car = Vec3::from_slice(&smoke::CarInput::read(&runtime, false).pose[12..15]);
                let camera = app.world_mut().query_filtered::<Entity, With<crate::ViewerCamera>>().single(app.world()).unwrap();
                let above = Transform::from_translation(car + Vec3::Y * 60.).looking_at(car, Vec3::Z);
                app.world_mut().entity_mut(camera).insert(above);
                // Use the actual presenter draw and tick, not Input/synthetic reset.
                let pool = app.world_mut().remove_resource::<SpritePool>().unwrap();
                app.insert_resource(TyreSmoke {
                    smoke,
                    pool: Some(pool),
                    last: Some((0, runtime.ticks)),
                    meshes: vec![],
                    entities: vec![],
                    quads: vec![],
                    hidden: vec![],
                    shown: true,
                    eye: [0.; 3],
                    slots: Slots::default(),
                    drawn: 0,
                    light: Default::default(),
                    frames: 0,
                    guests: vec![],
                });
                app.insert_resource(crate::Driving {
                    shown: Default::default(),
                    runtime,
                    geometry: None,
                    paused: false,
                    failure: None,
                    notices: vec![],
                    scripted_ticks: None,
                    scripted: default(),
                    handbrake_from: None,
                    last_controls: None,
                    segment: 0,
                    started: std::time::Instant::now(),
                    opponents: None,
                    auto_reset: default(),
                    reset_line: None,
                    reset_tracker: None,
                })
                .insert_resource(ButtonInput::<KeyCode>::default())
                .add_message::<AppExit>();
                app.add_systems(Update, (crate::drive_actions, tick).chain());
                app.add_systems(
                    PostUpdate,
                    draw_sprites
                        .after(TransformSystems::Propagate)
                        .before(VisibilitySystems::VisibilityPropagate),
                );
                app.update();
                let handles = app
                    .world()
                    .resource::<TyreSmoke>()
                    .pool
                    .as_ref()
                    .unwrap()
                    .meshes
                    .clone();
                let entities: Vec<_> = app
                    .world()
                    .resource::<TyreSmoke>()
                    .pool
                    .as_ref()
                    .unwrap()
                    .slots
                    .iter()
                    .map(|s| s.entity)
                    .collect();
                assert!(!handles.is_empty());
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::KeyR);
                app.update();
                assert_eq!(app.world().resource::<crate::Driving>().segment, 1);
                assert_eq!(app.world().resource::<crate::Driving>().runtime.ticks, 0);
                let state = app.world().resource::<TyreSmoke>();
                assert_eq!(state.last, Some((1, 0)));
                assert_eq!(state.smoke.particle_count(), 0);
                assert!(state.smoke.sprites().is_empty());
                assert!(state.pool.as_ref().unwrap().slots.iter().all(|s| s.hidden));
                for &entity in &entities {
                    assert_visibility(&app, entity, false);
                }
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .reset_all();
                // Actual runtime reset re-run generates smoke again; this fixture
                // intentionally bypasses drive_tick's contacts/countdown scheduling.
                app.world_mut()
                    .resource_scope(|world, mut state: Mut<TyreSmoke>| {
                        let mut driving = world.resource_mut::<crate::Driving>();
                        for t in 0..302 {
                            driving
                                .runtime
                                .tick(Controls {
                                    throttle: 1.,
                                    steering: 1.,
                                    handbrake: t >= 190,
                                    ..default()
                                })
                                .unwrap();
                            let car = smoke::CarInput::read(&driving.runtime, false);
                            let eye = car.pose[12..15].try_into().unwrap();
                            state.smoke.tick(&[car], eye, DELTA);
                        }
                        state.last = Some((1, driving.runtime.ticks));
                    });
                app.update();
                let pool = app.world().resource::<TyreSmoke>().pool.as_ref().unwrap();
                assert!(
                    !app.world()
                        .resource::<TyreSmoke>()
                        .smoke
                        .sprites()
                        .is_empty()
                );
                assert!(pool.meshes.len() >= handles.len());
                assert_eq!(&pool.meshes[..handles.len()], handles.as_slice());
                assert_eq!(&pool.slots[..entities.len()].iter().map(|s| s.entity).collect::<Vec<_>>(), &entities);
                assert_eq!(pool.slots[0].entity, entities[0]);
                assert_visibility(&app, entities[0], true);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
