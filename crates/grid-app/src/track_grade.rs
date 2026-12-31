//! Source Type2 bloom, luminance adaptation and final merge for the race view.
#[path = "track_grade/depth_blur.rs"]
pub(crate) mod depth_blur;
#[path = "track_grade/history.rs"]
pub(crate) mod history;
#[path = "track_grade/overlay.rs"]
pub(crate) mod overlay;
#[cfg(target_os = "macos")]
pub(crate) mod thin;

use std::{io, path::Path};

use bevy::{
    asset::uuid_handle,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        Core3dSystems, FullscreenShader,
        prepass::{PreviousViewData, ViewPrepassTextures},
        schedule::Core3d,
        tonemapping::tonemapping,
    },
    diagnostic::FrameCount,
    pbr::{MainPassZeroAlphaMaterial, MeshPipelineKey},
    post_process::motion_blur::motion_blur,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_2d_multisampled, texture_depth_2d, uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ExtractedView, ViewDepthTexture, ViewTarget},
    },
};
use grid_formats::race_postprocess::{self, RaceEffect, RaceEffects};
use grid_tools::{route::Route, time_of_day::Timeline};

const SHADER: Handle<Shader> = uuid_handle!("7869d3a3-9cc4-40e0-938b-5f80a0886655");
const COLOUR_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const LUMINANCE_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const SCENE_CODE_FORMAT: TextureFormat = TextureFormat::Rgb10a2Unorm;
const HARDWARE_SETTINGS: &str = "system/hardware_settings_config.xml";

/// Apply the authored separate alpha equation without changing RGB blending or
/// the fragment alpha used by discard, opacity and multisample coverage.
pub(crate) fn clear_main_colour_alpha(key: MeshPipelineKey, fragment: &mut FragmentState) {
    if key.contains(MeshPipelineKey::MAIN_PASS_ZERO_ALPHA)
        && !key.intersects(
            MeshPipelineKey::DEFERRED_PREPASS
                | MeshPipelineKey::TEMPORAL_JITTER
                | MeshPipelineKey::OIT_ENABLED,
        )
        && !fragment
            .shader_defs
            .iter()
            .any(|def| crate::foundation_backing::def_name(def) == "PREPASS_PIPELINE")
        && let [Some(target)] = fragment.targets.as_mut_slice()
        && target.format == TextureFormat::Rgba16Float
        && target.write_mask.contains(ColorWrites::ALPHA)
    {
        let mut blend = target.blend.unwrap_or(BlendState::REPLACE);
        blend.alpha = BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        };
        target.blend = Some(blend);
    }
}

/// Type2 motion blur without a motion-vector prepass (F1661, row 495). The
/// prepass draws the whole scene a second time, which the phone cannot pay.
/// Swig then takes the motion of the static world from the main pass's depth
/// and the camera's previous view. Whatever is not in the world partition of
/// the scene alpha (cars, glass, smoke) gets no blur: exact for the player's
/// car, which moves with the camera, and an approximation for opponents.
/// The mobile preset's default; `GRID_MOTION_DEPTH=1|0` overrides it.
pub(crate) fn depth_motion() -> bool {
    static DEPTH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEPTH.get_or_init(|| match crate::dev::var("GRID_MOTION_DEPTH").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => crate::mobile::enabled(),
    })
}

/// Whether a stock material belongs to placed scenery drawn as a cutout
/// (leaves, trunks, fences), which stands still. Car materials carry a
/// `carN/` prefix.
pub(crate) fn scenery_cutout(name: &str) -> bool {
    name.starts_with("trees/") || name.starts_with("objects/")
}

/// Previous clip position of a static point from its current one. The two
/// world transforms cancel, so the product is taken in f64.
fn previous_from_current_clip(clip_from_view: Mat4, world_from_view: Mat4, previous: Mat4) -> Mat4 {
    (previous.as_dmat4() * world_from_view.as_dmat4() * clip_from_view.as_dmat4().inverse()).as_mat4()
}

/// Lets Swig read the main depth of the views that take their motion from it.
fn sampleable_depth(mut cameras: Query<&mut Camera3d, With<TrackGrade>>) {
    for mut camera in &mut cameras {
        let usage = TextureUsages::from(camera.depth_texture_usages);
        if !usage.contains(TextureUsages::TEXTURE_BINDING) {
            camera.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
        }
    }
}

pub fn load_motion_blur(root: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    match grid_formats::game_fs::read(root.join(HARDWARE_SETTINGS)) {
        Ok(bytes) => Ok(race_postprocess::read_motion_blur(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

pub fn load(root: &Path, route: &Route) -> Result<RaceEffects, Box<dyn std::error::Error>> {
    let global = grid_formats::game_fs::read(root.join("postprocess/effects.xml"))?;
    let mut selected = None;
    for path in [route.file("effects.xml"), route.track_file("effects.xml")] {
        match grid_formats::game_fs::read(root.join(&path)) {
            Ok(bytes) => {
                selected = Some((path, bytes));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let render = grid_formats::game_fs::read(root.join("frontend/persistentdatarender.xml"))?;
    let common = grid_formats::game_fs::read(root.join("frontend/persistentdatacommon.xml"))?;
    let effects = race_postprocess::read(
        &global,
        selected.as_ref().map(|(_, bytes)| bytes.as_slice()),
        Some(race_postprocess::FrontEndSources {
            common: &common,
            render: &render,
            track_name: route.track_name(),
            route_id: route.path().rsplit('/').next().unwrap_or_default(),
        }),
    )?;
    let source = selected
        .as_ref()
        .map_or("global", |(path, _)| path.as_str());
    println!(
        "graphics_grade chain=Type2 track={source} exterior={:?} interior={:?}",
        effects.exterior, effects.interior
    );
    Ok(effects)
}

/// The picture effects of a garage behind the menus.
pub fn load_menu(root: &Path) -> Result<RaceEffects, Box<dyn std::error::Error>> {
    let effects = race_postprocess::read_menu(&grid_formats::game_fs::read(root.join("postprocess/effects.xml"))?)?;
    println!("graphics_grade chain=Type2 menu={:?}", effects.exterior);
    Ok(effects)
}

/// The picture effect of the loading screen's world.
pub fn load_loading(root: &Path) -> Result<RaceEffects, Box<dyn std::error::Error>> {
    Ok(race_postprocess::read_loading(&grid_formats::game_fs::read(root.join("postprocess/effects.xml"))?)?)
}

#[derive(Component, Clone, Copy)]
pub struct TrackGrade {
    effects: RaceEffects,
    postprocess: crate::graphics::PostprocessOptions,
    /// None selects FinalMergeNoBlur. Some(0) is the zero-vector Swig diagnostic.
    swig_motion_scale: Option<f32>,
}

impl TrackGrade {
    pub fn new(
        effects: RaceEffects,
        swig_motion_scale: Option<f32>,
        postprocess: crate::graphics::PostprocessOptions,
    ) -> Self {
        Self {
            effects,
            swig_motion_scale,
            postprocess,
        }
    }

    /// The colour balance of the picture outside the car, for what is drawn
    /// over the finished picture: contrast, brightness, colour; and the tint.
    pub fn overlay_balance(&self) -> (Vec3, Vec3) {
        let b = self.effects.exterior.balance;
        let amount = if self.postprocess.no_tint { 0. } else { b.tint_amount };
        (Vec3::new(b.contrast, b.brightness, b.colour), Vec3::ONE.lerp(Vec3::from_array(b.tint_rgb), amount))
    }

    /// The player's tint, bloom and vignette switches (picture.rs).
    pub fn set_postprocess(&mut self, postprocess: crate::graphics::PostprocessOptions) {
        self.postprocess = postprocess;
    }
}

#[derive(Component, Clone, Copy, PartialEq, ExtractComponent, ShaderType)]
struct EffectUniform {
    thresholds: Vec4,
    mix_amounts: Vec4,
    exposure: Vec4,
    balance: Vec4,
    tint: Vec4,
    vignette: Vec4,
    frame: Vec4,
    rotation: Vec4,
    tone_threshold: Vec4,
    /// Alpha partition, blur length in pixels, shutter scale, 1 with depth motion.
    motion: Vec4,
    /// `previous_from_current_clip` with depth motion, otherwise the identity.
    clip_previous: Mat4,
    /// x: the adaptation steps of this frame ([`adaptation_steps`]).
    timing: Vec4,
}

impl EffectUniform {
    fn swig_accepts_live_vectors(&self, msaa: &Msaa) -> bool {
        self.motion.z > 0. && msaa.samples() == 1
    }
}

impl From<RaceEffect> for EffectUniform {
    fn from(effect: RaceEffect) -> Self {
        let balance = effect.balance;
        let tint = Vec3::ONE.lerp(Vec3::from_array(balance.tint_rgb), balance.tint_amount);
        let angle = balance.vignette_rotation.to_radians();
        Self {
            thresholds: Vec4::new(
                effect.bloom_lower,
                effect.bloom_upper,
                effect.bloom_gain,
                effect.bloom_history,
            ),
            mix_amounts: Vec4::new(
                effect.scene_amount,
                effect.bloom_amount,
                effect.softening_amount,
                effect.bloom_medium,
            ),
            exposure: Vec4::new(
                effect.luminance_min,
                effect.luminance_max,
                effect.adapt_max,
                effect.bloom_large,
            ),
            balance: Vec4::new(
                balance.contrast,
                balance.brightness,
                balance.maximum,
                balance.colour,
            ),
            tint: tint.extend(balance.vignette_amount),
            vignette: Vec3::from_array(balance.vignette_rgb).extend(balance.vignette_shape),
            frame: Vec4::new(
                balance.vignette_scale[0],
                balance.vignette_scale[1],
                balance.vignette_offset[0],
                balance.vignette_offset[1],
            ),
            rotation: Vec4::new(angle.cos(), angle.sin(), balance.vignette_transition, 1.),
            tone_threshold: Vec4::new(
                effect.luminance_threshold,
                threshold_scale(effect.luminance_threshold),
                f32::from(u8::from(effect.threshold_enabled)),
                0.,
            ),
            motion: Vec4::new(effect.motion_partition, effect.motion_blur_length, 0., 0.),
            clip_previous: Mat4::IDENTITY,
            timing: Vec4::X,
        }
    }
}

/// FastLumAdapt takes one step per drawn frame, so in the original the eye
/// follows the frame rate. The original's back buffers after a view change
/// fit 52 to 56 steps a second; the port takes 60 at every frame rate.
fn adaptation_steps(frame: f32) -> f32 {
    (frame * 60.).clamp(0., 6.)
}

// 7471C0 clamps the reciprocal calculation just below its singularity.
fn threshold_scale(threshold: f32) -> f32 {
    if threshold < 0.99 {
        1. / (1. - threshold)
    } else {
        100.0001
    }
}

/// Sample the native named destinations using the existing event clock.
fn timeline_effect(
    mut effect: RaceEffect,
    timeline: &grid_tools::time_of_day::Timeline,
    day_fraction: f64,
    head_camera: bool,
) -> (RaceEffect, f32) {
    let balance = &mut effect.balance;
    let sample = |name: &str| {
        timeline
            .curves
            .get(name)
            .filter(|curve| curve.has_keys())
            .map(|curve| curve.value(day_fraction))
            .filter(|value| value.is_finite())
    };
    // ToneMapFast slots: 744270. BloomFromDsX4 slots: 7447E0.
    let minimum = sample("lummin").unwrap_or(effect.luminance_min);
    let maximum = sample("lummax").unwrap_or(effect.luminance_max);
    if minimum >= 0. && maximum >= minimum {
        effect.luminance_min = minimum;
        effect.luminance_max = maximum;
    }
    for (field, destination) in [
        ("adaptmax", &mut effect.adapt_max),
        ("lumthreshold", &mut effect.luminance_threshold),
        ("intensity", &mut effect.bloom_gain),
        ("mixmedium", &mut effect.bloom_medium),
        ("mixlarge", &mut effect.bloom_large),
        ("contrast", &mut balance.contrast),
        ("colour", &mut balance.colour),
        ("tintamount", &mut balance.tint_amount),
        ("vignetteamount", &mut balance.vignette_amount),
    ] {
        if let Some(value) = sample(field) {
            *destination = value;
        }
    }
    if let Some(value) = sample("togglethreshold") {
        effect.threshold_enabled = value > grid_tools::time_of_day::THRESHOLD;
    }
    for (fields, colour) in [
        (
            ["tintcolour_r", "tintcolour_g", "tintcolour_b"],
            &mut balance.tint_rgb,
        ),
        (
            ["vignettecolour_r", "vignettecolour_g", "vignettecolour_b"],
            &mut balance.vignette_rgb,
        ),
    ] {
        for (name, channel) in fields.into_iter().zip(colour) {
            if let Some(value) = sample(name) {
                *channel = (value + 0.5).trunc().clamp(0., 255.) / 255.;
            }
        }
    }
    // The original reads this scalar from E5EBE8 in 618440; 9ACFB0
    // writes the current luminanceFactor or luminanceFactorHeadcam there.
    let scale = sample(if head_camera {
        "luminancefactorheadcam"
    } else {
        "luminancefactor"
    })
    .filter(|scale| *scale >= 0.)
    .unwrap_or(1.);
    (effect, scale)
}

/// The route clock used when a view has no live race event.
#[derive(Resource)]
pub(super) struct StaticTimeline {
    pub timeline: Timeline,
    pub day_fraction: f64,
}

type EffectView<'w> = (
    Entity,
    &'w TrackGrade,
    Option<&'w EffectUniform>,
    Option<(&'w Camera, &'w GlobalTransform, &'w PreviousViewData)>,
);

/// What else sets the picture effect: the pause menu, a Le Mans event, the
/// garage's camera, the boards after a race, the intro before it and the
/// staged results.
type MenuState<'w> = (
    Option<Res<'w, crate::pause_menu::PauseMenu>>,
    Option<Res<'w, crate::le_mans_event::LeMansEvent>>,
    Option<Res<'w, crate::garage_world::GarageCamera>>,
    Option<Res<'w, crate::post_race::PostRace>>,
    Option<Res<'w, crate::race_start::Presentation>>,
    Option<Res<'w, crate::post_race::drift_scene::DriftScene>>,
);

#[expect(clippy::too_many_arguments)] // Separate camera, adaptation and image resources.
fn set_effect(
    mut commands: Commands,
    views: Query<EffectView>,
    cameras: Option<Res<crate::camera::Cameras>>,
    replay: Option<Res<crate::replay::Replay>>,
    history: Option<Res<history::History>>,
    (menu, event, garage, post, start, results): MenuState,
    static_timeline: Option<Res<StaticTimeline>>,
    time: Res<Time<Real>>,
    mut share: Local<f32>,
) {
    let post = post.filter(|_| !replay.as_ref().is_some_and(|replay| replay.owns_input()));
    let board = post.as_ref().is_some_and(|post| post.board_effect());
    let open = menu.as_ref().is_some_and(|menu| menu.open) || post.as_ref().is_some_and(|post| post.wreck_effect());
    *share = crate::pause_menu::pause_share(*share, open, board, time.delta_secs());
    if let Some(garage) = &garage {
        *share = garage.travel_blur();
    }
    let inside = crate::camera::own_car(cameras.as_deref(), replay.as_deref(), true)
        == crate::camera::OwnCar::Interior;
    // The existing audio camera classification's Internal is exactly the
    // render view with Rig::Head. Replay detaches this view.
    let head_camera = !replay
        .as_ref()
        .is_some_and(|replay| replay.session.is_some())
        && cameras.as_ref().is_some_and(|cameras| {
            cameras.audio_camera() == grid_tools::audio_mix::Camera::Internal
        });
    let current_timeline = event
        .as_ref()
        .filter(|e| e.mode == grid_tools::time_of_day::Mode::Timeline)
        .and_then(|e| {
            e.timeline
                .as_ref()
                .map(|timeline| (timeline, e.time_of_day))
        })
        .or_else(|| {
            static_timeline
                .as_deref()
                .map(|sample| (&sample.timeline, sample.day_fraction))
        });
    let intro = start.filter(|_| !replay.as_ref().is_some_and(|replay| replay.owns_input()))
        .and_then(|start| start.intro_picture())
        .or_else(|| results.as_ref()?.picture(post.as_ref()?));
    for (view, effects, current, motion_view) in &views {
        if history.is_some() {
            commands.entity(view).insert(history::GradeRoute {
                inside,
                head_camera,
                pause_share: *share,
            });
        }
        let saved = if inside {
            effects.effects.interior
        } else {
            effects.effects.exterior
        };
        let (effect, scale) = current_timeline.map_or((saved, 1.), |(timeline, day_fraction)| {
            timeline_effect(saved, timeline, day_fraction, head_camera)
        });
        let effect = match (intro, effects.effects.intro) {
            (Some(crate::race_start::Picture::Grid), Some(intro)) => intro.grid,
            (Some(crate::race_start::Picture::Staged), Some(intro)) => intro.staged,
            _ => effect,
        };
        let mut effect = effects
            .effects
            .pause
            .map_or(effect, |pause| pause.blend(effect, *share));
        if let (Some(beam), Some(garage)) = (effects.effects.beam, &garage) {
            effect = race_postprocess::PauseEffect::Saved(beam).blend(effect, garage.beam());
        }
        effects.postprocess.filter_balance(&mut effect.balance);
        if effects.postprocess.no_bloom {
            effect.bloom_amount = 0.;
        }
        let mut value = EffectUniform::from(effect);
        value.rotation.w = scale;
        value.timing.x = adaptation_steps(time.delta_secs());
        value.tone_threshold.w = f32::from(effects.swig_motion_scale.is_none());
        value.motion.z = effects.swig_motion_scale.unwrap_or(0.);
        if value.motion.z > 0. && depth_motion() {
            value.motion.w = 1.;
            if let Some((camera, transform, previous)) = motion_view {
                value.clip_previous = previous_from_current_clip(
                    camera.clip_from_view(),
                    transform.to_matrix(),
                    previous.clip_from_world,
                );
            }
        }
        if current != Some(&value) {
            commands.entity(view).insert(value);
        }
    }
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct RaceMerge;

pub fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("track_grade.wgsl"), "grid_track_grade.wgsl"),
        )
        .expect("UUID shader asset");
    app.init_resource::<Covered>().add_systems(Last, (set_effect, cover)).add_plugins((
        ExtractResourcePlugin::<Covered>::default(),
        ExtractComponentPlugin::<EffectUniform>::default(),
        UniformComponentPlugin::<EffectUniform>::default(),
        ExtractComponentPlugin::<MainPassZeroAlphaMaterial>::default(),
        ExtractComponentPlugin::<Supersampled>::default(),
    ));
    if depth_motion() {
        app.add_systems(PostUpdate, sampleable_depth);
    }
    history::install(app);
    overlay::install(app);
    // Offscreen views install Type2 without the window scaler.
    #[cfg(target_os = "macos")]
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.init_resource::<crate::spatial::Early>();
    }
    #[cfg(target_os = "macos")]
    if crate::spatial::selective() {
        thin::install(app);
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Scratch>()
            .init_resource::<StageGroups>()
            .add_systems(RenderStartup, initialize)
            .add_systems(
                Core3d,
                prepare_scene
                    .in_set(Core3dSystems::PostProcess)
                    .before(motion_blur),
            );
        // Type2 and SMAA both swap the main view target. Their command
        // buffers must consume these textures in the same explicit order.
        render.add_systems(
            Core3d,
            draw.in_set(Core3dSystems::PostProcess)
                .in_set(RaceMerge)
                .after(tonemapping)
                .before(bevy::anti_alias::smaa::smaa),
        );
    }
}

/// The loading screen hides the race view. The scene behind it is still
/// black, and metering black drives the exposure so high that the first
/// seconds of the race are washed out. The original starts from its seed.
#[derive(Resource, Clone, Copy, Default, PartialEq, ExtractResource)]
struct Covered(bool);

fn cover(fade: Option<Res<crate::transition::Fade>>, mut covered: ResMut<Covered>) {
    covered.set_if_neq(Covered(fade.is_some_and(|fade| fade.loading)));
}

struct Stage {
    name: &'static str,
    format: TextureFormat,
}

const STAGES: [Stage; 17] = [
    Stage {
        name: "display_x4",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "down_x4",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "luminance",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "adapt",
        format: LUMINANCE_FORMAT,
    },
    Stage {
        name: "bloom_x2",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "gauss9_h",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "gauss9_v",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "bloom_large",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "bloom_merge",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "soften",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "final_merge",
        format: TextureFormat::Rgba16Float,
    },
    Stage {
        name: "encode_scene_rgb10",
        format: SCENE_CODE_FORMAT,
    },
    Stage {
        name: "main_ds",
        format: COLOUR_FORMAT,
    },
    Stage {
        name: "swig_live",
        format: SCENE_CODE_FORMAT,
    },
    Stage {
        name: "swig_still",
        format: SCENE_CODE_FORMAT,
    },
    Stage {
        name: "cheap_final_merge",
        format: TextureFormat::Rgba16Float,
    },
    Stage {
        name: "bound_main_colour",
        format: TextureFormat::Rgba16Float,
    },
];

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    ids: [CachedRenderPipelineId; STAGES.len()],
    motion_ms: Option<(BindGroupLayoutDescriptor, CachedRenderPipelineId)>,
    motion_depth: Option<(BindGroupLayoutDescriptor, CachedRenderPipelineId)>,
    #[cfg(target_os = "macos")]
    motion_thin: Option<CachedRenderPipelineId>,
    #[cfg(target_os = "macos")]
    packed: Option<CachedRenderPipelineId>,
}

fn initialize(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let image = || texture_2d(TextureSampleType::Float { filterable: true });
    let make_layout = |motion: BindGroupLayoutEntryBuilder| BindGroupLayoutDescriptor::new(
        "Type2 race postprocess",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                image(),
                motion,
                image(),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<EffectUniform>(true),
                image(),
                uniform_buffer::<UVec4>(false),
            ),
        ),
    );
    let queue = |stage: Stage, layout: &BindGroupLayoutDescriptor| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("Type2 {}", stage.name).into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(stage.name.into()),
                shader_defs: match (stage.name, stage.format) {
                    ("swig_ms", _) => vec!["SWIG_MS".into()],
                    ("swig_depth", _) => vec!["SWIG_DEPTH".into()],
                    ("cheap_final_merge", TextureFormat::Rgba8Unorm) => vec!["PACKED_GRADE".into()],
                    _ => vec![],
                },
                targets: vec![Some(ColorTargetState {
                    format: stage.format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        })
    };
    let layout = make_layout(image());
    let ids = STAGES.map(|stage| queue(stage, &layout));
    let motion_ms = cfg!(target_os = "macos").then(|| {
        let layout = make_layout(texture_2d_multisampled(TextureSampleType::Float { filterable: false }));
        let id = queue(Stage { name: "swig_ms", format: SCENE_CODE_FORMAT }, &layout);
        (layout, id)
    });
    let motion_depth = depth_motion().then(|| {
        let layout = make_layout(texture_depth_2d());
        let id = queue(Stage { name: "swig_depth", format: SCENE_CODE_FORMAT }, &layout);
        (layout, id)
    });
    commands.insert_resource(Pipeline {
        motion_ms,
        motion_depth,
        #[cfg(target_os = "macos")]
        packed: crate::spatial::packed_grade().then(|| {
            queue(Stage { name: "cheap_final_merge", format: TextureFormat::Rgba8Unorm }, &layout)
        }),
        #[cfg(target_os = "macos")]
        motion_thin: crate::spatial::selective().then(|| queue(Stage { name: "swig_thin", format: SCENE_CODE_FORMAT }, &layout)),
        layout,
        sampler: device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        ids,
    });
}

/// How many times as large as the output this view is drawn, per axis
/// (`render_scale`: the garages at 1080p and below). The glow, the light
/// meter and the length of the motion blur are in pixels of the output.
#[derive(Clone, Component, Copy, Debug, ExtractComponent, PartialEq, Eq)]
pub(crate) struct Supersampled(pub u32);

impl Supersampled {
    fn times(this: Option<&Self>) -> u32 {
        this.map_or(1, |s| s.0.max(1))
    }
}

#[derive(Default, Resource)]
struct Scratch(Option<Images>);

impl Scratch {
    fn images(
        &mut self,
        device: &RenderDevice,
        view: Entity,
        target: &ViewTarget,
        resolution: Option<&MainPassResolutionOverride>,
        times: u32,
    ) -> &mut Images {
        let texture = target.main_texture();
        let size = UVec2::new(texture.width(), texture.height());
        let motion_extent = resolution.map_or(size, |input| input.0.clamp(UVec2::ONE, size));
        if self
            .0
            .as_ref()
            .is_none_or(|old| {
                old.view != view || old.size != size || old.motion_extent != motion_extent || old.times != times
            })
        {
            let old = self.0.take();
            self.0 = Some(Images::replacing(old, device, view, size, motion_extent, times));
        }
        self.0.as_mut().expect("Type2 scratch allocated")
    }
}

struct Images {
    view: Entity,
    size: UVec2,
    /// [`Supersampled`].
    times: u32,
    initialized: bool,
    prepared_frame: Option<u32>,
    motion_extent: UVec2,
    motion_viewport: Buffer,
    current: usize,
    scene: TextureView,
    meter_ds: TextureView,
    meter_32: TextureView,
    meter_8: TextureView,
    meter_1: HistoryTexture,
    luminance: [HistoryTexture; 2],
    bright: TextureView,
    medium_h: TextureView,
    medium: TextureView,
    large: TextureView,
    bloom: [TextureView; 2],
    /// The previous frame's bloom in another size, for the first frame after a resize.
    resized_bloom: Option<TextureView>,
    softened: TextureView,
    soft_h: TextureView,
    soft: TextureView,
    swig: Option<SwigImages>,
}

struct SwigImages {
    unexposed: TextureView,
    exposed: TextureView,
}

struct HistoryTexture {
    texture: Texture,
    view: TextureView,
}

impl HistoryTexture {
    fn new(device: &RenderDevice, label: &str, format: TextureFormat, record: bool) -> Self {
        let mut usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        if record {
            usage |= TextureUsages::COPY_SRC;
        }
        let texture = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        Self { view: texture.create_view(&TextureViewDescriptor::default()), texture }
    }
}

impl std::ops::Deref for HistoryTexture {
    type Target = TextureView;

    fn deref(&self) -> &TextureView {
        &self.view
    }
}

fn stage_texture(
    device: &RenderDevice,
    label: &str,
    size: UVec2,
    format: TextureFormat,
) -> TextureView {
    let size = size.max(UVec2::ONE);
    device
        .create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}

impl Images {
    fn new(device: &RenderDevice, view: Entity, size: UVec2, motion_extent: UVec2, times: u32) -> Self {
        let motion_viewport = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Type2 motion viewport"),
            contents: &[
                motion_extent.x.to_le_bytes(), motion_extent.y.to_le_bytes(),
                times.to_le_bytes(), 0u32.to_le_bytes(),
            ].concat(),
            usage: BufferUsages::UNIFORM,
        });
        let colour = |name, size| stage_texture(device, name, size, COLOUR_FORMAT);
        let record = history::requested();
        let quarter = size / times / 4;
        let eighth = size / times / 8;
        Self {
            view,
            size,
            times,
            initialized: false,
            prepared_frame: None,
            motion_extent,
            motion_viewport,
            current: 0,
            scene: colour("Type2 scene x4", quarter),
            meter_ds: colour("Type2 reduced luminance source", quarter / 4),
            meter_32: colour("Type2 meter 32x32", UVec2::splat(32)),
            meter_8: colour("Type2 meter 8x8", UVec2::splat(8)),
            meter_1: HistoryTexture::new(device, "Type2 meter 1x1", COLOUR_FORMAT, record),
            luminance: std::array::from_fn(|_| {
                HistoryTexture::new(device, "Type2 adapted luminance", LUMINANCE_FORMAT, record)
            }),
            bright: colour("Type2 bright x8", eighth),
            medium_h: colour("Type2 horizontal medium bloom", eighth),
            medium: colour("Type2 medium bloom", eighth),
            large: colour("Type2 large bloom", eighth),
            bloom: std::array::from_fn(|_| colour("Type2 bloom history", eighth)),
            resized_bloom: None,
            softened: colour("Type2 exposed softening", quarter),
            soft_h: colour("Type2 horizontal softening", quarter),
            soft: colour("Type2 softening", quarter),
            swig: None,
        }
    }

    /// New images in place of `old`. Another render size of the same view keeps
    /// the eye's adaptation and the bloom history. Seeded again, the picture
    /// darkened for a moment at every step of the dynamic resolution (Android,
    /// owner report 2026-12-24).
    fn replacing(
        old: Option<Images>,
        device: &RenderDevice,
        view: Entity,
        size: UVec2,
        motion_extent: UVec2,
        times: u32,
    ) -> Self {
        let mut images = Self::new(device, view, size, motion_extent, times);
        if let Some(old) = old.filter(|old| old.view == view && old.initialized) {
            images.adapt_from(old);
        }
        images
    }

    fn adapt_from(&mut self, old: Images) {
        let [a, b] = old.bloom;
        // Resized again before a frame was drawn: the images of the size between
        // are still empty, the history is the one they were given.
        self.resized_bloom = old.resized_bloom.or(Some(if old.current == 0 { b } else { a }));
        self.luminance = old.luminance;
        self.current = old.current;
        self.initialized = true;
    }
}

type RenderView<'w> = (
    Entity,
    &'w ViewTarget,
    &'w EffectUniform,
    &'w DynamicUniformIndex<EffectUniform>,
);

#[derive(Clone)]
struct StageBindings<'a> {
    layout: BindGroupLayout,
    sampler: &'a Sampler,
    uniform: BindingResource<'a>,
    /// The uniform buffer behind `uniform`; it is reallocated when it grows.
    uniform_buffer: Option<BufferId>,
    motion_viewport: &'a Buffer,
    index: u32,
    groups: &'a StageGroups,
    frame: u32,
}

/// Issue 102 / render thread: the Type2 stages' bind groups, kept between
/// frames instead of created for every stage every frame (Milan 1080p: about
/// a third of the render thread's `create_bind_group`). The key holds the IDs
/// of everything bound; Bevy never reuses those IDs, so a texture or buffer
/// recreated by a resize, a render scale, a preset change or a new race gets a
/// new key and can never meet an old group. Groups unused for
/// [`STAGE_GROUP_FRAMES`] frames are dropped, which also releases the old
/// textures (a few frames late; ping-pong inputs alternate every frame).
/// `GRID_TYPE2_GROUP_CACHE=0` creates them every time again (reference).
#[derive(Resource, Default)]
struct StageGroups(std::sync::Mutex<StageGroupCache>);

/// How many frames a bind group stays cached without being used.
const STAGE_GROUP_FRAMES: u32 = 3;

struct StageGroupCache<G = BindGroup> {
    groups: bevy::platform::collections::HashMap<StageGroupKey, (G, u32)>,
    frame: u32,
    created: u64,
    hits: u64,
}

impl<G> Default for StageGroupCache<G> {
    fn default() -> Self {
        Self { groups: default(), frame: 0, created: 0, hits: 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StageGroupKey {
    layout: BindGroupLayoutId,
    sampler: SamplerId,
    views: [TextureViewId; 4],
    uniform: Option<BufferId>,
    motion_viewport: BufferId,
}

fn stage_group_cache() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::dev::var("GRID_TYPE2_GROUP_CACHE").as_deref() != Ok("0");
        println!("type2_group_cache version=1 enabled={on}");
        on
    })
}

impl<G: Clone> StageGroupCache<G> {
    /// Drop the groups unused for [`STAGE_GROUP_FRAMES`] frames, once per frame.
    fn start_frame(&mut self, frame: u32) {
        if self.frame != frame {
            self.frame = frame;
            self.groups.retain(|_, (_, used)| frame.wrapping_sub(*used) <= STAGE_GROUP_FRAMES);
            if frame.is_multiple_of(600) {
                println!(
                    "type2_group_cache version=2 frame={frame} created={} hits={} live={}",
                    self.created,
                    self.hits,
                    self.groups.len()
                );
            }
        }
    }

    /// The cached group for `key`, or a new one from `create`.
    fn get(&mut self, key: StageGroupKey, frame: u32, create: impl FnOnce() -> G) -> G {
        self.start_frame(frame);
        if let Some((group, used)) = self.groups.get_mut(&key) {
            *used = frame;
            self.hits += 1;
            return group.clone();
        }
        let group = create();
        self.created += 1;
        self.groups.insert(key, (group.clone(), frame));
        group
    }
}

impl StageBindings<'_> {
    fn group(&self, ctx: &mut RenderContext, views: [&TextureView; 4]) -> BindGroup {
        let create = |ctx: &mut RenderContext| {
            ctx.render_device().create_bind_group(
                "Type2 stage",
                &self.layout,
                &BindGroupEntries::sequential((
                    views[0],
                    views[1],
                    views[2],
                    self.sampler,
                    self.uniform.clone(),
                    views[3],
                    self.motion_viewport.as_entire_buffer_binding(),
                )),
            )
        };
        if !stage_group_cache() {
            return create(ctx);
        }
        let key = StageGroupKey {
            layout: self.layout.id(),
            sampler: self.sampler.id(),
            views: views.map(|view| view.id()),
            uniform: self.uniform_buffer,
            motion_viewport: self.motion_viewport.id(),
        };
        let mut cache = self.groups.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.get(key, self.frame, || create(ctx))
    }

    fn draw(
        &self,
        ctx: &mut RenderContext,
        stage: &RenderPipeline,
        [source, other, previous, adapted]: [&TextureView; 4],
        output: &TextureView,
    ) {
        let group = self.group(ctx, [source, other, previous, adapted]);
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("Type2 stage"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(stage);
        pass.set_bind_group(0, &group, &[self.index]);
        pass.draw(0..3, 0..1);
    }
}

/// Preserve the NoBlur input range and the pre-Type2 scene witness.
/// Swig bounds the composed scene in its shared RGB10 store instead.
#[expect(clippy::too_many_arguments)] // Keep the pipeline and render-target borrows separate.
fn prepare_scene(
    view: ViewQuery<(RenderView, &ExtractedView, Option<&MainPassResolutionOverride>, Option<&Supersampled>)>,
    stage_a: crate::ornament_phase_witness::StageA,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<EffectUniform>>,
    frame: Res<FrameCount>,
    groups: Res<StageGroups>,
    mut ctx: RenderContext,
    mut scratch: ResMut<Scratch>,
) {
    let entity = view.entity();
    let ((view, target, effect, index), extracted, resolution, times) = view.into_inner();
    if target.main_texture_format() != TextureFormat::Rgba16Float {
        return;
    }
    let Some(bound) = cache.get_render_pipeline(pipeline.ids[STAGES.len() - 1]) else {
        return;
    };
    let Some(binding) = uniforms.uniforms().binding() else {
        return;
    };
    let images = scratch.images(ctx.render_device(), view, target, resolution, Supersampled::times(times));
    let bindings = StageBindings {
        layout: cache.get_bind_group_layout(&pipeline.layout),
        sampler: &pipeline.sampler,
        uniform: binding,
        uniform_buffer: uniforms.uniforms().buffer().map(|buffer| buffer.id()),
        motion_viewport: &images.motion_viewport,
        index: index.index(),
        groups: &groups,
        frame: frame.0,
    };
    stage_a.copy::<2>(entity, extracted, target, &mut ctx);
    if effect.tone_threshold.w > 0. {
        let write = target.post_process_write();
        bindings.draw(&mut ctx, bound, [write.source; 4], write.destination);
    }
    images.prepared_frame = Some(frame.0);
}

type DrawView<'w> = (
    RenderView<'w>,
    Option<&'w ViewPrepassTextures>,
    &'w Msaa,
    Option<&'w MainPassResolutionOverride>,
    Option<&'w ViewDepthTexture>,
    Option<&'w Supersampled>,
);

#[expect(clippy::too_many_arguments)] // Keep the pipeline and render-target borrows separate.
fn draw(
    view: ViewQuery<DrawView>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<EffectUniform>>,
    frame: Res<FrameCount>,
    history: history::Record,
    covered: Res<Covered>,
    #[cfg(target_os = "macos")] mut reconstruct: crate::spatial::Reconstruct,
    #[cfg(target_os = "macos")] mut high: Local<Option<Images>>,
    #[cfg(target_os = "macos")] thin_frames: Query<&thin::Frame>,
    #[cfg(target_os = "macos")] mut thin_pass: Option<ResMut<thin::Pass>>,
    groups: Res<StageGroups>,
    mut ctx: RenderContext,
    mut scratch: ResMut<Scratch>,
) {
    let ((view, target, effect, index), prepass, msaa, resolution, depth, times) = view.into_inner();
    if target.main_texture_format() != TextureFormat::Rgba16Float {
        return;
    }
    let Some(binding) = uniforms.uniforms().binding() else {
        return;
    };
    let ids = pipeline.ids.map(|id| cache.get_render_pipeline(id));
    let [
        Some(display_x4),
        Some(down_x4),
        Some(luminance),
        Some(adapt),
        Some(bloom_x2),
        Some(gauss_h),
        Some(gauss_v),
        Some(bloom_large),
        Some(bloom_merge),
        Some(soften),
        final_merge,
        encode,
        main_ds,
        swig_live,
        swig_still,
        cheap_final_merge,
        _,
    ] = ids
    else {
        return;
    };
    let no_blur = effect.tone_threshold.w > 0.;
    let multisampled = *msaa == Msaa::Sample4 && pipeline.motion_ms.is_some() && effect.motion.z > 0.;
    let motion = prepass
        .filter(|_| multisampled || effect.swig_accepts_live_vectors(msaa))
        .and_then(ViewPrepassTextures::motion_vectors_view);
    // Without a prepass, the main depth gives the motion of the static world.
    let depth_motion = pipeline.motion_depth.as_ref().zip(depth).filter(|(_, depth)| {
        motion.is_none()
            && effect.motion.w > 0.
            && effect.swig_accepts_live_vectors(msaa)
            && depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING)
    });
    let swig = if no_blur {
        None
    } else {
        let shader = if let Some(((_, id), _)) = depth_motion {
            cache.get_render_pipeline(*id)
        } else if motion.is_none() {
            swig_still
        } else if multisampled {
            pipeline.motion_ms.as_ref().and_then(|(_, id)| cache.get_render_pipeline(*id))
        } else {
            swig_live
        };
        let (Some(encode), Some(main_ds), Some(shader)) = (encode, main_ds, shader) else {
            return;
        };
        Some((encode, main_ds, shader))
    };
    let Some(merge) = (if no_blur { final_merge } else { cheap_final_merge }) else {
        return;
    };
    let images = scratch.images(ctx.render_device(), view, target, resolution, Supersampled::times(times));
    if images.prepared_frame != Some(frame.0) {
        return;
    }
    #[cfg(target_os = "macos")]
    let packed = pipeline.packed.and_then(|id| cache.get_render_pipeline(id));
    #[cfg(target_os = "macos")]
    let early = if swig.is_some() && *msaa == Msaa::Off {
        reconstruct.before_grade(
            &mut ctx, view, frame.0, target.main_texture(), prepass, packed.is_some(),
        )
    } else {
        None
    };
    // A reconstructed scene has display dimensions. The motion prepass still
    // uses the original viewport. Keep the two adaptation histories separate.
    #[cfg(target_os = "macos")]
    let images = if let Some((_, _, size)) = &early {
        if high.as_ref().is_none_or(|h| {
            h.view != view || h.size != *size || h.motion_extent != images.motion_extent
        }) {
            let old = high.take();
            *high = Some(Images::replacing(old, ctx.render_device(), view, *size, images.motion_extent, 1));
        }
        high.as_mut().expect("reconstructed Type2 images allocated")
    } else {
        *high=None;
        images
    };
    let cur = images.current;
    let prev = 1 - cur;
    let swig = if let Some((encode, main_ds, shader)) = swig {
        let device = ctx.render_device();
        let size = images.size;
        let codes = images.swig.get_or_insert_with(|| SwigImages {
            unexposed: stage_texture(device, "Type2 unexposed scene RGB10", size, SCENE_CODE_FORMAT),
            exposed: stage_texture(device, "Type2 exposed Swig RGB10", size, SCENE_CODE_FORMAT),
        });
        Some((encode, main_ds, shader, &*codes))
    } else {
        None
    };
    if !images.initialized {
        let (merge, downsample) = if no_blur {
            ("FinalMergeNoBlur", "main")
        } else {
            ("CheapFinalMerge", "pre-motion")
        };
        println!(
            "graphics_source_postprocess active=Type2 size={}x{} domain=display merge={merge} downsample={downsample} main_colour_range=unorm",
            images.size.x, images.size.y
        );
        if swig.is_some() {
            let vectors = if motion.is_some() {
                "live"
            } else if depth_motion.is_some() {
                "depth"
            } else if effect.motion.z == 0. {
                "zero"
            } else {
                "unavailable"
            };
            println!(
                "graphics_source_postprocess shared_input=display-rgb10 consumers=MainDS,Swig swig_vectors={vectors} swig_store=rgb10-before-final"
            );
        }
    }
    if !images.initialized || covered.0 {
        // 605CB0 seeds the source luminance history with 0.5 in the
        // RGB lanes. FastLumAdapt reads rate in R and exposure in G.
        ctx.command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("initialize Type2 luminance history"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &images.luminance[prev],
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(LinearRgba::new(0.5, 0.5, 0.5, 1.).into()),
                        store: StoreOp::Store,
                    },
                })],
                ..default()
            });
    }
    let bindings = StageBindings {
        layout: cache.get_bind_group_layout(&pipeline.layout),
        sampler: &pipeline.sampler,
        uniform: binding,
        uniform_buffer: uniforms.uniforms().buffer().map(|buffer| buffer.id()),
        motion_viewport: &images.motion_viewport,
        index: index.index(),
        groups: &groups,
        frame: frame.0,
    };
    #[cfg(not(target_os = "macos"))]
    let early: Option<(TextureView, TextureView, UVec2)> = None;
    #[cfg(target_os = "macos")]
    let merge = match (&early, packed) {
        (Some((_, dst, _)), Some(shader))
            if dst.texture().format() == TextureFormat::Rgba8UnormSrgb => shader,
        _ => merge,
    };
    let (source, destination) = if let Some((src, dst, _)) = &early {
        (src, dst)
    } else {
        let write = target.post_process_write();
        (write.source, write.destination)
    };
    let mut pass = |stage: &RenderPipeline,
                    source: &TextureView,
                    other: &TextureView,
                    previous: &TextureView,
                    adapted: &TextureView,
                    output: &TextureView| {
        bindings.draw(&mut ctx, stage, [source, other, previous, adapted], output);
    };

    if let Some((encode, _, _, codes)) = &swig {
        let alpha = if early.is_some() { target.main_texture_view() } else { source };
        pass(encode, source, alpha, source, source, &codes.unexposed);
    }
    let mut from = |stage: &RenderPipeline, source: &TextureView, output: &TextureView| {
        pass(stage, source, source, source, source, output);
    };
    if let Some((_, main_ds, _, codes)) = &swig {
        from(main_ds, &codes.unexposed, &images.scene);
    } else {
        from(display_x4, source, &images.scene);
    }
    from(down_x4, &images.scene, &images.meter_ds);
    from(down_x4, &images.meter_ds, &images.meter_32);
    from(down_x4, &images.meter_32, &images.meter_8);
    from(luminance, &images.meter_8, &images.meter_1);
    from(bloom_x2, &images.scene, &images.bright);
    from(gauss_h, &images.bright, &images.medium_h);
    from(gauss_v, &images.medium_h, &images.medium);
    from(bloom_large, &images.bright, &images.large);
    pass(
        adapt,
        &images.meter_1,
        &images.meter_1,
        &images.luminance[prev],
        &images.meter_1,
        &images.luminance[cur],
    );
    pass(
        bloom_merge,
        &images.medium,
        &images.large,
        images.resized_bloom.as_ref().unwrap_or(&images.bloom[prev]),
        &images.luminance[cur],
        &images.bloom[cur],
    );
    if effect.mix_amounts.z > 0. {
        pass(
            soften,
            &images.scene,
            &images.luminance[cur],
            &images.luminance[cur],
            &images.luminance[cur],
            &images.softened,
        );
        pass(
            gauss_h,
            &images.softened,
            &images.softened,
            &images.softened,
            &images.softened,
            &images.soft_h,
        );
        pass(
            gauss_v,
            &images.soft_h,
            &images.soft_h,
            &images.soft_h,
            &images.soft_h,
            &images.soft,
        );
    }
    let final_scene = if let Some((_, _, shader, codes)) = swig {
        // Fall back to the normal motion shader when a mask cannot be drawn.
        #[cfg(target_os = "macos")]
        let selective = if *msaa == Msaa::Off && motion.is_some()
            && let Some(pass) = thin_pass.as_deref_mut()
            && let Ok(parts) = thin_frames.get(view)
            && let Some(thin_shader) = pipeline.motion_thin.and_then(|id| cache.get_render_pipeline(id))
            && let Some(depth) = prepass.and_then(ViewPrepassTextures::depth_view)
            && let Some(mask) = pass.mask(parts, images.size, depth, &cache, &mut ctx)
        {
            Some((thin_shader, mask))
        } else { None };
        #[cfg(target_os = "macos")]
        let (shader, coverage) = selective.as_ref().map_or((shader, &codes.unexposed), |(s,m)| (*s, m));
        #[cfg(not(target_os = "macos"))]
        let coverage = &codes.unexposed;
        let mut swig_bindings = bindings.clone();
        if multisampled && motion.is_some() && let Some((layout, _)) = &pipeline.motion_ms {
            swig_bindings.layout = cache.get_bind_group_layout(layout);
        }
        let vectors = if let Some(((layout, _), depth)) = depth_motion {
            swig_bindings.layout = cache.get_bind_group_layout(layout);
            depth.view()
        } else {
            motion.unwrap_or(&codes.unexposed)
        };
        swig_bindings.draw(
            &mut ctx,
            shader,
            [&codes.unexposed, vectors, coverage, &images.luminance[cur]],
            &codes.exposed,
        );
        &codes.exposed
    } else {
        source
    };
    bindings.draw(
        &mut ctx,
        merge,
        [final_scene, &images.soft, &images.bloom[cur], &images.luminance[cur]],
        destination,
    );
    history.record(view, frame.0, images, effect, motion.is_some(), &mut ctx);
    images.current = prev;
    images.resized_bloom = None;
    images.initialized = true;
}

#[cfg(test)]
mod stage_group_tests {
    use super::*;

    fn key(views: [TextureViewId; 4]) -> StageGroupKey {
        StageGroupKey {
            layout: BindGroupLayoutId::new(),
            sampler: SamplerId::new(),
            views,
            uniform: Some(BufferId::new()),
            motion_viewport: BufferId::new(),
        }
    }

    /// A recreated input (resize, render scale, preset, new race) has a new ID,
    /// so it never gets the old group; unused groups leave after a few frames,
    /// ping-pong inputs keep theirs.
    #[test]
    fn stage_groups_follow_their_inputs() {
        let mut cache = StageGroupCache::<u32>::default();
        let views = || [(); 4].map(|_| TextureViewId::new());
        let (a, b) = (key(views()), key(views()));
        let mut next = 0;
        let mut make = || {
            next += 1;
            next
        };
        // Frames 1..=10 alternate a and b like a history ping-pong.
        let first = [cache.get(a, 1, &mut make), cache.get(b, 2, &mut make)];
        for frame in 3..=10 {
            let k = if frame % 2 == 1 { a } else { b };
            assert_eq!(cache.get(k, frame, &mut make), first[(frame as usize + 1) % 2]);
        }
        assert_eq!((cache.created, cache.hits), (2, 8));
        // The same inputs with one view recreated: a new group.
        let mut recreated = a;
        recreated.views[2] = TextureViewId::new();
        assert_eq!(cache.get(recreated, 11, &mut make), 3);
        // Nobody asks for a or b again: both leave the cache.
        for frame in 12..=11 + STAGE_GROUP_FRAMES {
            cache.get(recreated, frame, &mut make);
        }
        cache.start_frame(12 + STAGE_GROUP_FRAMES);
        assert!(!cache.groups.contains_key(&a) && !cache.groups.contains_key(&b));
        assert!(cache.groups.contains_key(&recreated));
    }
}

#[cfg(test)]
mod motion_mode_tests {
    use super::*;

    /// The adapt program of track_grade.wgsl, for the same jump at several
    /// frame rates.
    #[test]
    fn the_eye_adapts_in_the_same_time_at_every_frame_rate() {
        let left = |rate: f32| {
            let steps = adaptation_steps(1. / rate);
            let (cap, mut speed, mut share) = (0.1_f32, 0_f32, 1_f32);
            for _ in 0..(0.3 * rate).round() as usize {
                speed = cap.min(speed + cap * cap * steps);
                share *= (1. - speed).powf(steps);
            }
            share
        };
        assert_eq!(adaptation_steps(1. / 60.), 1.);
        for rate in [30., 40., 120., 165.] {
            assert!((left(rate) - left(60.)).abs() < 0.05, "{rate}: {} {}", left(rate), left(60.));
        }
        assert_eq!(adaptation_steps(5.), 6., "a hitch does not jump");
    }
    use crate::graphics::{self, Preset, Settings};

    fn race_effects() -> RaceEffects {
        let exterior = RaceEffect {
            balance: grid_formats::graphics_grade::Balance::NEUTRAL,
            bloom_lower: 0.1,
            bloom_upper: 0.9,
            bloom_gain: 1.,
            bloom_medium: 0.4,
            bloom_large: 0.6,
            bloom_history: 0.5,
            scene_amount: 1.,
            bloom_amount: 1.,
            softening_amount: 0.,
            luminance_min: 0.2,
            luminance_max: 0.8,
            adapt_max: 0.05,
            luminance_threshold: 0.25,
            threshold_enabled: false,
            motion_partition: 0.75,
            motion_blur_length: 13.,
        };
        RaceEffects {
            exterior,
            interior: exterior,
            pause: None,
            beam: None,
            intro: None,
        }
    }

    fn configure_and_prepare_uniform(settings: Settings, app: &mut App) -> Entity {
        let world = app.world_mut();
        let camera = world.spawn(Camera3d::default()).id();
        let mut media = Assets::default();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        graphics::configure(
            &mut Commands::new(&mut queue, world),
            camera,
            &settings,
            &mut media,
        );
        queue.apply(world);
        app.insert_resource(Time::<Real>::default())
            .add_systems(Last, set_effect);
        app.update();
        camera
    }

    #[test]
    fn the_exposure_stays_at_its_seed_only_behind_the_loading_screen() {
        use crate::transition::{Fade, Speed, Start};
        let mut app = App::new();
        app.init_resource::<Covered>().add_systems(Update, cover);
        app.update();
        assert!(!app.world().resource::<Covered>().0, "a view without a fade adapts");
        app.insert_resource(Fade::black(Some(Start::Race)));
        app.update();
        assert!(app.world().resource::<Covered>().0);
        app.world_mut().resource_mut::<Fade>().fade_to_clear(Speed::Quick, "test");
        app.update();
        assert!(!app.world().resource::<Covered>().0, "the visible race adapts");
    }

    #[test]
    fn type2_loads_the_installed_blur_setting_with_missing_default_on() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "grid-type2-hardware-{}-{unique}",
            std::process::id()
        ));
        let path = root.join(HARDWARE_SETTINGS);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let missing_file = load_motion_blur(&root);
        let cases = [
            ("", true),
            (r#"<postprocess enabled="true"/>"#, true),
            (r#"<postprocess enabled="false" blur="TrUe"/>"#, true),
            (r#"<postprocess enabled="true" blur="false"/>"#, false),
            (r#"<other blur="false"/>"#, true),
        ];
        let observed = cases.map(|(entry, _)| {
            std::fs::write(
                &path,
                format!("<hardware_settings_config>{entry}</hardware_settings_config>"),
            )
            .unwrap();
            load_motion_blur(&root)
        });
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root.join("system")).unwrap();
        std::fs::remove_dir(root).unwrap();
        assert!(missing_file.unwrap());
        for ((entry, expected), observed) in cases.into_iter().zip(observed) {
            assert_eq!(observed.unwrap(), expected, "{entry}");
        }
    }

    #[test]
    fn type2_camera_publishes_the_same_default_for_fixed_and_driving_modes() {
        let cases = [
            // Installed default, hardware off, CLI off, and developer zero.
            (true, None, false, Some(0.05)),
            (false, None, false, None),
            (true, Some(0.), false, None),
            (true, None, true, Some(0.)),
            // A positive CLI value still overrides the installed setting.
            (false, Some(0.25), false, Some(0.25)),
        ];
        for drive in [false, true] {
            for (installed, shutter, diagnostic_zero, scale) in cases {
                if drive && diagnostic_zero {
                    continue; // This diagnostic is admitted only by the fixed capture CLI guard.
                }
                let settings = Settings {
                    preset: Preset::Enhanced,
                    track_grade: true,
                    saved_grade: Some(race_effects()),
                    type2_motion_blur: installed,
                    type2_zero_motion: diagnostic_zero,
                    motion_shutter: shutter,
                    ..default()
                };
                let admitted = settings.validate_motion_shutter(drive, false);
                if !drive && shutter == Some(0.25) {
                    assert!(admitted.is_err());
                    continue;
                }
                admitted.unwrap();

                let mut app = App::new();
                let camera = configure_and_prepare_uniform(settings, &mut app);
                let view = app.world().entity(camera);
                let uniform = view.get::<EffectUniform>().unwrap();
                assert_eq!(uniform.tone_threshold.w, f32::from(scale.is_none()));
                assert_eq!(
                    uniform.motion,
                    Vec4::new(0.75, 13., scale.unwrap_or(0.), 0.),
                );
                assert_eq!(
                    uniform.swig_accepts_live_vectors(&Msaa::Off),
                    scale.is_some_and(|value| value > 0.),
                );
                assert!(!uniform.swig_accepts_live_vectors(&Msaa::Sample4));
                assert_eq!(*view.get::<Msaa>().unwrap(), Msaa::Off);
                assert!(!view.contains::<bevy::post_process::motion_blur::MotionBlur>());
            }
        }
    }

    #[test]
    fn type2_default_and_individual_effects_reach_the_baseline_camera() {
        use crate::graphics::PostprocessOptions;
        use bevy::{
            camera::Hdr,
            core_pipeline::{prepass::MotionVectorPrepass, tonemapping::Tonemapping},
            post_process::bloom::Bloom,
        };

        let mut data = race_effects();
        data.exterior.balance.tint_rgb = [1., 0.9, 0.7];
        data.exterior.balance.tint_amount = 0.5;
        data.exterior.balance.vignette_amount = 0.4;
        let cases = [
            PostprocessOptions::default(),
            PostprocessOptions { no_tint: true, ..default() },
            PostprocessOptions { no_bloom: true, ..default() },
            PostprocessOptions { no_vignette: true, ..default() },
        ];
        for postprocess in cases {
            let mut settings = Settings { postprocess, ..default() };
            settings.select_grade(None, true);
            assert!(settings.track_grade);
            settings.saved_grade = Some(data);
            let mut app = App::new();
            let camera = configure_and_prepare_uniform(settings, &mut app);
            let view = app.world().entity(camera);
            assert!(view.contains::<Hdr>());
            assert!(!view.contains::<Bloom>());
            assert_eq!(view.get::<Tonemapping>(), Some(&Tonemapping::None));
            assert_eq!(view.get::<Msaa>(), Some(&Msaa::Off));
            assert!(view.contains::<MotionVectorPrepass>());
            let fx = view.get::<EffectUniform>().unwrap();
            let rgb = if postprocess.no_tint { Vec3::ONE } else { Vec3::new(1., 0.95, 0.85) };
            assert!((fx.tint.truncate() - rgb).abs().max_element() < 1e-6);
            assert_eq!(fx.tint.w, if postprocess.no_vignette { 0. } else { 0.4 });
            assert_eq!(fx.mix_amounts.y, if postprocess.no_bloom { 0. } else { 1. });
            assert_eq!(fx.motion.z, 0.05);
        }

        let mut settings = Settings::default();
        settings.select_grade(Some(false), true);
        let mut app = App::new();
        let camera = configure_and_prepare_uniform(settings, &mut app);
        assert!(!app.world().entity(camera).contains::<TrackGrade>());
        settings.select_grade(None, false);
        assert!(!settings.track_grade);
        settings.tone_map("agx").unwrap();
        settings.select_grade(None, true);
        assert!(!settings.track_grade);
        settings.select_grade(Some(true), true);
        assert!(settings.track_grade);
    }

    #[test]
    fn only_placed_scenery_counts_as_still_cutouts() {
        assert!(scenery_cutout("trees/leaf/maple"));
        assert!(scenery_cutout("objects/fence_01!0"));
        for name in ["car0/Window Glass", "car3/Car Body Paint", "Wheel", "interior/alpha/belt", "collision/GRAS"] {
            assert!(!scenery_cutout(name), "{name}");
        }
    }

    /// The matrix `swig_depth` applies gives the same signed UV motion as the
    /// prepass (`calculate_motion_vector`), also far from the world origin.
    #[test]
    fn depth_motion_matches_the_projected_motion_of_a_static_point() {
        let clip = Mat4::perspective_infinite_reverse_rh(1.0, 1067. / 480., 0.1);
        let eye = Vec3::new(3120., 41., -2875.);
        let view = |eye: Vec3, yaw: f32| {
            Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), eye)
        };
        let (now, before) = (view(eye, 0.31), view(eye - Vec3::new(0.4, 0.02, 1.6), 0.29));
        let to_previous = previous_from_current_clip(clip, now, clip * before.inverse());
        let uv = |c: Vec4| c.truncate().truncate() / c.w * Vec2::new(0.5, -0.5) + 0.5;
        for local in [Vec3::new(1.5, -1., -6.), Vec3::new(-20., 4., -90.), Vec3::new(300., 30., -900.)] {
            // The reference works relative to the eye, without large f32 terms.
            let current = clip * local.extend(1.);
            let relative = Mat4::from_translation(-eye) * now;
            let world = relative.transform_point3(local) + Vec3::new(0.4, 0.02, 1.6);
            let expected = clip * Quat::from_rotation_y(-0.29).mul_vec3(world).extend(1.);
            let ndc = current / current.w;
            let got = to_previous * ndc;
            let error = (uv(got) - uv(expected)).abs().max_element();
            assert!(error < 2e-5, "{local} error {error}");
            assert!((uv(current) - uv(got)).length() > 1e-4);
        }
        // The sky: depth zero is a point at infinity, moved by the rotation only.
        let turned = previous_from_current_clip(clip, now, clip * view(eye, 0.29).inverse());
        let far = to_previous * Vec4::new(0.2, 0.3, 0., 1.);
        assert!((uv(far) - uv(turned * Vec4::new(0.2, 0.3, 0., 1.))).length() < 1e-5);
    }

    #[test]
    fn authored_camera_still_uses_only_the_explicit_bevy_motion_shutter() {
        use bevy::post_process::motion_blur::MotionBlur;
        for shutter in [None, Some(0.), Some(0.25)] {
            let settings = Settings {
                preset: Preset::Enhanced,
                motion_shutter: shutter,
                ..default()
            };
            let mut app = App::new();
            let camera = configure_and_prepare_uniform(settings, &mut app);
            let view = app.world().entity(camera);
            assert!(!view.contains::<TrackGrade>());
            let motion = view
                .get::<MotionBlur>()
                .map(|blur| (blur.shutter_angle, blur.samples));
            assert_eq!(
                motion,
                shutter.filter(|value| *value > 0.).map(|value| (value, 8)),
            );
        }
    }
}

#[cfg(test)]
mod timeline_tests {
    use super::*;
    use crate::le_mans_event::LeMansEvent;
    use grid_tools::time_of_day::{Mode, Timeline};

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and original postprocess data"]
    fn purchased_bloom_exponent_reaches_the_type2_uniform() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, exterior, interior) in [
            ("tracks/japan/shibuya/route_0", 1.0, 0.5874),
            ("tracks/japan/haruna/route_1", 0.6451, 0.6451),
            ("tracks/usa/detroit/route_0", 1.0478, 1.0478),
        ] {
            let effects = load(&root, &Route::new(path).unwrap()).unwrap();
            assert_eq!(EffectUniform::from(effects.exterior).thresholds.z, exterior, "{path}");
            assert_eq!(EffectUniform::from(effects.interior).thresholds.z, interior, "{path}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and original pause resources"]
    fn purchased_pause_fade_updates_the_actual_race_view_uniform() {
        use crate::pause_menu::{Command, Nav, Options, PauseMenu, Variant};
        use std::time::Duration;

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, target) in [
            ("tracks/europe/donington/route_0", Vec3::new(0.2, 0.6, 0.4)),
            ("tracks/japan/haruna/route_1", Vec3::new(0.3526, 1., 0.9364)),
            (
                "tracks/japan/shibuya/route_0",
                Vec3::new(0.2, 0.0983, 0.2659),
            ),
        ] {
            let route = Route::new(path).unwrap();
            let data = load(&root, &route).unwrap();
            let mut app = App::new();
            app.insert_resource(Time::<Real>::default())
                .insert_resource(PauseMenu::new(
                    Variant::TestDrive,
                    false,
                    false,
                    Options::default(),
                ))
                .add_systems(Last, set_effect);
            let camera = app.world_mut().spawn(TrackGrade::new(data, None, Default::default())).id();
            let sample = |app: &mut App, millis| {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_millis(millis));
                app.update();
                let values = app.world().get::<EffectUniform>(camera).unwrap();
                Vec3::new(values.exposure.x, values.exposure.y, values.mix_amounts.y)
            };
            let assert_sample = |actual: Vec3, expected: Vec3| {
                assert!(
                    actual.abs_diff_eq(expected, 1e-6),
                    "{path}: actual {actual:?}, expected {expected:?}"
                );
            };

            let initial = sample(&mut app, 0);
            assert_sample(
                initial,
                Vec3::new(
                    data.exterior.luminance_min,
                    data.exterior.luminance_max,
                    data.exterior.bloom_amount,
                ),
            );
            let menu_step =
                |app: &mut App, nav: Nav| app.world_mut().resource_mut::<PauseMenu>().step(nav);
            assert_eq!(
                menu_step(
                    &mut app,
                    Nav {
                        pause: true,
                        ..default()
                    }
                ),
                Some(Command::Open)
            );
            let midpoint = initial.lerp(target, 0.5);
            assert_sample(sample(&mut app, 150), midpoint);
            assert_sample(sample(&mut app, 150), target);
            assert_sample(sample(&mut app, 500), target);
            assert_eq!(
                menu_step(
                    &mut app,
                    Nav {
                        back: true,
                        ..default()
                    }
                ),
                Some(Command::Resume)
            );
            assert_sample(sample(&mut app, 145), midpoint);
            assert_sample(sample(&mut app, 145), initial);
            assert_eq!(
                menu_step(
                    &mut app,
                    Nav {
                        pause: true,
                        ..default()
                    }
                ),
                Some(Command::Open)
            );
            assert_sample(sample(&mut app, 150), midpoint);
        }
    }

    /// The staged results show the staged intros' effect, the replay after them the race's own.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and the original results scene"]
    fn purchased_drift_results_scene_shows_the_staged_picture() {
        use crate::pause_menu::Variant;
        use crate::post_race::{drift_scene::DriftScene, PostRace, Stage};
        use crate::race_start::{drift_results, Grid, Intro};
        use grid_formats::{game_fs, pssg};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for path in ["tracks/japan/okutama/route_2", "tracks/japan/haruna/route_0", "tracks/japan/haruna/route_6", "tracks/europe/donington/route_0"] {
            let route = Route::new(path).unwrap();
            let track = grid_tools::track::Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let grids = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let pair = grid_formats::grid::drift_intro_pair(&pssg::read_tree(&grids).unwrap(), [2.4, 6.]).unwrap();
            let grid = Grid { route: &route, track: &track, cars: 2, player_slot: 0, introduces: None, intro: Intro::DriftGp(&pair) };
            let scene = DriftScene::playing(drift_results(&root, grid, "drift_results_sequence").unwrap());

            let data = load(&root, &route).unwrap();
            let staged = data.intro.unwrap().staged;
            // Haruna by day has no effect of its own for the scene: the race's picture stays.
            if path != "tracks/japan/haruna/route_0" {
                assert_ne!(staged, data.exterior, "{path}");
            }
            let mut post = PostRace::new(Variant::FreeRace);
            post.stage = Stage::DriftScene;
            let mut app = App::new();
            app.insert_resource(Time::<Real>::default()).insert_resource(post).insert_resource(scene).add_systems(Last, set_effect);
            let camera = app.world_mut().spawn(TrackGrade::new(data, None, Default::default())).id();
            for (stage, effect) in [(Stage::DriftScene, staged), (Stage::Hidden, data.exterior), (Stage::DriftScene, staged)] {
                app.world_mut().resource_mut::<PostRace>().stage = stage;
                app.update();
                let (shown, wanted) = (app.world().get::<EffectUniform>(camera).unwrap(), EffectUniform::from(effect));
                assert_eq!((shown.exposure, shown.mix_amounts, shown.balance, shown.tint), (wanted.exposure, wanted.mix_amounts, wanted.balance, wanted.tint), "{path} {stage:?}");
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and original Le Mans resources"]
    fn purchased_timeline_updates_the_actual_race_view_uniform() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
        let data = load(&root, &route).unwrap();
        let timeline = Timeline::load(&root, &route).unwrap().unwrap();
        let mut app = App::new();
        app.insert_resource(Time::<Real>::default())
            .insert_resource(StaticTimeline {
                timeline: timeline.clone(),
                day_fraction: 15. / 24.,
            })
            .add_systems(Last, set_effect);
        let camera = app.world_mut().spawn(TrackGrade::new(data, Some(0.05), Default::default())).id();

        app.update();
        let standalone = app.world().get::<EffectUniform>(camera).unwrap();
        assert!((standalone.tone_threshold.x - 0.00798335).abs() < 1e-6);
        assert!(standalone.tone_threshold.z > 0.);
        app.insert_resource(LeMansEvent::new(
            None,
            Mode::Timeline,
            Vec::new(),
            Some(timeline),
        ));

        let evaluate = |app: &mut App, hour: u32, minute: u32| {
            app.world_mut().resource_mut::<LeMansEvent>().time_of_day =
                f64::from(60 * hour + minute) / 1440.;
            app.update();
            *app.world().get::<EffectUniform>(camera).unwrap()
        };

        // Exact original keyframes at 09:05 and 21:27. Fields with no
        // registered timeline write still come from the selected race slot.
        let day = evaluate(&mut app, 9, 5);
        let night = evaluate(&mut app, 21, 27);
        assert!((day.balance.x - 1.).abs() < 1e-6);
        assert!((day.balance.w - 0.8052).abs() < 1e-6);
        assert_eq!(day.tint.w, 0.);
        assert!((night.balance.x - 1.0909).abs() < 1e-6);
        assert!((night.balance.w - 0.6753).abs() < 1e-6);
        assert!((night.tint.w - 0.2338).abs() < 1e-6);
        assert_eq!(night.balance.y, data.exterior.balance.brightness);
        assert!((day.exposure.x - 0.499958).abs() < 1e-6);
        assert!((night.exposure.x - 0.2597).abs() < 1e-6);
        assert!((night.exposure.y - 0.8610903).abs() < 1e-6);
        assert!((night.exposure.z - 0.035714).abs() < 1e-6);
        assert!((day.thresholds.z - 1.4905977).abs() < 1e-6);
        assert!((night.exposure.w - 0.8958476).abs() < 1e-6);
        assert!((night.mix_amounts.w - 0.4131796).abs() < 1e-6);
        assert_eq!(night.thresholds.w, data.exterior.bloom_history);
        assert_eq!(night.mix_amounts.x, data.exterior.scene_amount);
        assert!((night.rotation.w - 0.9984019).abs() < 1e-6);
        let event = app.world().resource::<LeMansEvent>();
        let (_, head_scale) = timeline_effect(
            data.interior,
            event.timeline.as_ref().unwrap(),
            event.time_of_day,
            true,
        );
        assert!((head_scale - 0.706255).abs() < 1e-6);
    }
}
