//! Current-view Day wedge and tent over the prepared shadow cascades.
use bevy::{
    asset::{InvalidGenerationError, uuid_handle},
    pbr::{
        ExtractedDirectionalLight, LightEntity, Shadow, ShadowView, ViewLightEntities,
        ViewShadowBindings,
    },
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_phase::ViewBinnedRenderPhases,
        render_resource::{
            binding_types::{texture_2d, texture_2d_array, uniform_buffer_sized},
            *,
        },
        renderer::{RenderContext, RenderDevice},
        sync_world::MainEntity,
        view::{ExtractedView, ViewShaderFlags},
    },
};
use crate::shadow_layout::{NEAR_WORLD_DISC_UV, NearWorldRaster, near_world_raster_phase};
use std::{num::NonZeroU64, sync::atomic::{AtomicBool, Ordering}};

const SHADER: Handle<Shader> = uuid_handle!("0e2e60e0-97ae-4065-85b9-66a3a22c2451");
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const PARAM_BYTES: usize = 368;
const MASK_USAGE: TextureUsages =
    TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);
static REPORTED_NEAR_WORLD: AtomicBool = AtomicBool::new(false);

struct Pass {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

#[derive(Resource)]
struct Pipelines {
    wedge: Pass,
    tent: Pass,
    no_signed_casters: TextureView,
    #[cfg(target_os = "macos")]
    tent_sampler: Sampler,
}

pub(super) fn install(app: &mut App) -> Result<(), InvalidGenerationError> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("wedge.wgsl"), "grid_day_shadow_mask.wgsl"),
    )?;
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, initialize);
    Ok(())
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>) {
    if !FORMAT
        .guaranteed_format_features(device.features())
        .allowed_usages
        .contains(MASK_USAGE)
    {
        return;
    }
    let pipeline = |label: &'static str, entry: &'static str, entries: &[BindGroupLayoutEntry]| {
        let layout = BindGroupLayoutDescriptor::new(label, entries);
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                entry_point: Some("fullscreen".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(entry.into()),
                shader_defs: if cfg!(target_os = "macos") {
                    vec!["GRID_DAY_METAL".into()]
                } else {
                    Vec::new()
                },
                targets: vec![Some(ColorTargetState {
                    format: FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        });
        Pass { layout, id }
    };
    let no_signed_casters = device.create_texture(&TextureDescriptor {
        label: Some("DAY empty signed caster depth"),
        size: Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }).create_view(&TextureViewDescriptor::default());
    commands.insert_resource(Pipelines {
        wedge: pipeline(
            "DAY shadow wedge",
            "wedge",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::FRAGMENT,
                (
                    (0, texture_2d(TextureSampleType::Depth)),
                    #[cfg(target_os = "macos")]
                    (6, texture_2d(TextureSampleType::Depth)),
                    (1, texture_2d_array(TextureSampleType::Depth)),
                    (2, uniform_buffer_sized(false, NonZeroU64::new(PARAM_BYTES as u64))),
                    (4, texture_2d(TextureSampleType::Float { filterable: false })),
                ),
            ),
        ),
        tent: pipeline(
            "DAY shadow tent",
            "smooth_mask",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::FRAGMENT,
                (
                    (3, texture_2d(TextureSampleType::Float { filterable: cfg!(target_os = "macos") })),
                    #[cfg(target_os = "macos")]
                    (5, binding_types::sampler(SamplerBindingType::Filtering)),
                ),
            ),
        ),
        no_signed_casters,
        #[cfg(target_os = "macos")]
        tent_sampler: device.create_sampler(&SamplerDescriptor {
            label: Some("DAY tent clamp"),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..default()
        }),
    });
}

#[derive(Component)]
pub(super) struct Targets {
    entity: Entity,
    extent: Extent3d,
    pub receiver: Texture,
    pub receiver_view: TextureView,
    wedge: TextureView,
    pub(super) tent: TextureView,
}

impl Targets {
    pub(super) fn new(device: &RenderDevice, entity: Entity, extent: Extent3d) -> Self {
        let make = |label, format, usage| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let receiver = make(
            "DAY shadow receiver",
            super::DEPTH,
            TextureUsages::COPY_DST | MASK_USAGE,
        );
        let receiver_view = receiver.create_view(&TextureViewDescriptor::default());
        let wedge = make("DAY shadow raw", FORMAT, MASK_USAGE)
            .create_view(&TextureViewDescriptor::default());
        let tent = make("DAY shadow mask RGBA8", FORMAT, MASK_USAGE)
            .create_view(&TextureViewDescriptor::default());
        Self {
            entity,
            extent,
            receiver,
            receiver_view,
            wedge,
            tent,
        }
    }

    pub(super) fn matches(&self, entity: Entity, extent: Extent3d) -> bool {
        self.entity == entity && self.extent == extent
    }
}

struct Sun<'a> {
    atlas: &'a TextureView,
    signed_casters: Option<&'a TextureView>,
    light: &'a ExtractedDirectionalLight,
    admission_from_world: [Mat4; 3],
    car_raster_z: Vec2,
    world_map_width: [f32; 2],
    authored_near: Option<NearWorldRaster>,
}

fn sun<'a>(
    world: &'a World,
    camera: Entity,
    view: &ExtractedView,
    expected_sun: MainEntity,
) -> Result<Sun<'a>, &'static str> {
    let bindings = world
        .get::<ViewShadowBindings>(camera)
        .ok_or("no directional atlas")?;
    let views = world
        .get::<ViewLightEntities>(camera)
        .ok_or("no view light entities")?;
    let phases = world.resource::<ViewBinnedRenderPhases<Shadow>>();
    let atlas = &bindings.directional_light_depth_texture;
    let size = atlas.size();
    if atlas.dimension() != TextureDimension::D2
        || atlas.sample_count() != 1
        || atlas.format() != TextureFormat::Depth32Float
        || !atlas.usage().contains(TextureUsages::TEXTURE_BINDING)
        || size.width != size.height
        || size.depth_or_array_layers < 3
    {
        return Err("unsupported directional atlas");
    }

    // prepare_lights adds the directional subviews in atlas-layer order,
    // starting at zero; any spot views are appended afterwards.
    let mut owner = None;
    let mut signed_casters = None;
    let mut authored_near = None;
    let mut matrices = [Mat4::ZERO; 3];
    let mut layer = 0;
    for &entity in &views.lights {
        let kind = world
            .get::<LightEntity>(entity)
            .ok_or("untyped shadow view")?;
        let LightEntity::Directional {
            light_entity,
            cascade_index,
        } = *kind
        else {
            continue;
        };
        if layer == matrices.len()
            || cascade_index != layer
            || *owner.get_or_insert(light_entity) != light_entity
            || world.get::<MainEntity>(light_entity) != Some(&expected_sun)
        {
            return Err("expected one authored sun with ordered cascades 0,1,2");
        }
        let light_view = world
            .get::<ExtractedView>(entity)
            .ok_or("missing cascade view")?;
        let retained = light_view.retained_view_entity;
        let shadow_view = world.get::<ShadowView>(entity).ok_or("missing cascade attachment")?;
        if retained.main_entity != expected_sun
            || retained.auxiliary_entity != view.retained_view_entity.main_entity
            || retained.subview_index != layer as u32
            || light_view.viewport != UVec4::new(0, 0, size.width, size.height)
            || phases.get(&retained).is_none()
        {
            return Err("cascade owner, extent or phase mismatch");
        }
        matrices[layer] = light_view
            .clip_from_world
            .ok_or("missing cascade projection")?;
        if layer == 0 {
            signed_casters = shadow_view.signed_caster_depth();
        } else if layer == 1 {
            authored_near = world.get::<NearWorldRaster>(entity).copied();
        }
        layer += 1;
    }
    let light = owner
        .and_then(|entity| world.get::<ExtractedDirectionalLight>(entity))
        .ok_or("missing extracted sun")?;
    let cascades = light
        .cascades
        .get(&camera)
        .ok_or("missing sun cascades for viewer")?;
    let remap = light.first_cascade_raster_depth();
    let car_raster_z = remap.coefficients();
    if !car_raster_z.is_finite() || car_raster_z.x <= 0. {
        return Err("invalid authored car depth remap");
    }
    let config = &light.cascade_shadow_config;
    let expected = crate::shadow_layout::config(config.bounds.last().copied().unwrap_or_default());
    if layer != matrices.len()
        || !light.shadow_maps_enabled
        || config.bounds != expected.bounds
        || config.minimum_distance != expected.minimum_distance
        || config.overlap_proportion != expected.overlap_proportion
        || cascades.len() != matrices.len()
        || cascades
            .iter()
            .zip(matrices)
            .enumerate()
            .any(|(i, (cascade, matrix))| {
                let admission = cascade.clip_from_world;
                let expected_raster = match i {
                    0 => remap.project(admission),
                    1 if authored_near.is_some() => near_world_raster_phase(UVec2::new(size.width, size.height)) * admission,
                    _ => admission,
                };
                let disabled_car = i == 0 && admission == Mat4::ZERO;
                !matrix.is_finite()
                    || !admission.is_finite()
                    || matrix != expected_raster
                    || (disabled_car && car_raster_z != Vec2::X)
                    || (!disabled_car && admission.row(3) != Vec4::W)
            })
    {
        return Err("missing or incompatible GRID sun layout");
    }
    let world_map_width = [1, 2].map(|i| cascades[i].texel_size * size.width as f32);
    if world_map_width
        .iter()
        .any(|width| !width.is_finite() || *width <= 0.0)
    {
        return Err("invalid world map width");
    }
    Ok(Sun {
        atlas: &bindings.directional_light_depth_texture_view,
        signed_casters,
        light,
        admission_from_world: std::array::from_fn(|i| cascades[i].clip_from_world),
        car_raster_z,
        world_map_width,
        authored_near,
    })
}

fn uniform(view: &ExtractedView, sun: &Sun, projection: Mat4, cockpit: bool) -> Result<[u8; PARAM_BYTES], &'static str> {
    let view_from_clip = projection.inverse();
    let world_from_view = view.world_from_view.to_matrix();
    let direction = *sun.light.transform.back();
    let config = &sun.light.cascade_shadow_config;
    let near_max = config.bounds[1];
    let far_max = config.bounds[2];
    let far_min = near_max * (1.0 - config.overlap_proportion);
    let far_fade_start = far_min + 0.3 * (far_max - far_min);
    if !view_from_clip.is_finite()
        || !world_from_view.is_finite()
        || !direction.is_finite()
        || !far_max.powi(2).is_finite()
        || !(0.0 < far_min && far_min < near_max && near_max < far_max)
    {
        return Err("invalid camera, sun direction or cascade split");
    }
    let uv_from_clip = Mat4::from_scale_rotation_translation(
        Vec3::new(0.5, -0.5, 1.0),
        Quat::IDENTITY,
        Vec3::new(0.5, 0.5, 0.0),
    );
    let car_bias = if cockpit { 0.05125 } else { 0.055 };
    let bias = [car_bias, 0.4, 0.9].map(|distance| Mat4::from_translation(direction * distance));
    let atlas_from_view = std::array::from_fn::<_, 3, _>(|i| {
        uv_from_clip * sun.admission_from_world[i] * bias[i] * world_from_view
    });
    if atlas_from_view.iter().any(|matrix| !matrix.is_finite()) {
        return Err("invalid biased view-to-atlas transform");
    }
    let fade = |start: f32, end: f32| {
        let start = start * start;
        let slope = (end * end - start).recip();
        [slope, -start * slope]
    };
    let [near_slope, near_offset] = fade(far_min, near_max);
    let [far_slope, far_offset] = fade(far_fade_start, far_max);
    let near_bias = if sun.authored_near.is_some() { 0.5 } else { 0. };
    let near_stride = sun.authored_near.map_or(1, |raster| raster.comparison_stride);
    let near_origin = sun.authored_near.map_or(UVec2::ZERO, |raster| raster.comparison_origin);
    let words = view_from_clip
        .to_cols_array()
        .into_iter()
        .chain(
            atlas_from_view
                .into_iter()
                .flat_map(|matrix| matrix.to_cols_array()),
        )
        // Same camera-origin radial and live box admission as G644.
        .chain([0.0; 4])
        .chain([
            0.0,
            far_max * far_max,
            near_max * near_max,
            far_min * far_min,
        ])
        .chain([near_slope, near_offset, far_slope, far_offset])
        .chain([
            if cockpit { 0.0016 } else { 0.0075 },
            if sun.authored_near.is_some() { NEAR_WORLD_DISC_UV } else { 0.5 / sun.world_map_width[0] },
            2.0 / sun.world_map_width[1],
            far_max * far_max,
        ])
        .chain([sun.car_raster_z.x, sun.car_raster_z.y, near_bias, near_stride as f32])
        .map(f32::to_le_bytes)
        .chain([
            0u32, 4, u32::from(sun.admission_from_world[0] != Mat4::ZERO),
            u32::from(sun.signed_casters.is_some()),
        ].map(u32::to_le_bytes))
        .chain([near_origin.x, near_origin.y, 0, 0].map(u32::to_le_bytes));
    let mut bytes = [0; PARAM_BYTES];
    for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *slot = word;
    }
    Ok(bytes)
}

pub(super) struct Ready<'a> {
    pipelines: &'a Pipelines,
    cache: &'a PipelineCache,
    atlas: &'a TextureView,
    signed_casters: &'a TextureView,
    params: [u8; PARAM_BYTES],
    authored_near: Option<NearWorldRaster>,
}

pub(super) fn prepare<'a>(
    world: &'a World,
    camera: Entity,
    view: &ExtractedView,
    expected_sun: Option<MainEntity>,
) -> Result<Ready<'a>, &'static str> {
    let pipelines = world
        .get_resource::<Pipelines>()
        .ok_or("mask pipelines unavailable")?;
    let cache = world.resource::<PipelineCache>();
    for pass in [&pipelines.wedge, &pipelines.tent] {
        if cache.get_render_pipeline(pass.id).is_none() {
            return Err("mask pipelines pending or failed");
        }
    }
    let sun = sun(
        world,
        camera,
        view,
        expected_sun.ok_or("no unique authored sun")?,
    )?;
    let projection = view.clip_from_view;
    let projection = if let Some(jitter) = world.get::<bevy::render::camera::TemporalJitter>(camera) {
        // Match prepare_view_uniforms. This pass only admits full-viewport views.
        let mut jittered = projection;
        jitter.jitter_projection(&mut jittered, Vec2::new(view.viewport.z as f32, view.viewport.w as f32));
        jittered
    } else {
        projection
    };
    Ok(Ready {
        pipelines,
        cache,
        atlas: sun.atlas,
        signed_casters: sun.signed_casters.unwrap_or(&pipelines.no_signed_casters),
        params: uniform(view, &sun, projection, world.get::<ViewShaderFlags>(camera)
            .is_some_and(|flags| flags.0 & crate::cockpit::ownership::FOCUSED_SHADOW != 0))?,
        authored_near: sun.authored_near,
    })
}

impl Ready<'_> {
    pub(super) fn record(
        self,
        ctx: &mut RenderContext,
        targets: &Targets,
        #[cfg(target_os = "macos")] scene_depth: &TextureView,
    ) {
        let device = ctx.render_device();
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("DAY shadow parameters"),
            contents: &self.params,
            usage: BufferUsages::UNIFORM,
        });
        let wedge_group = device.create_bind_group(
            "DAY shadow wedge inputs",
            &self
                .cache
                .get_bind_group_layout(&self.pipelines.wedge.layout),
            &BindGroupEntries::with_indices((
                (0, &targets.receiver_view),
                #[cfg(target_os = "macos")]
                (6, scene_depth),
                (1, self.atlas),
                (2, params.as_entire_buffer_binding()),
                (4, self.signed_casters),
            )),
        );
        let tent_group = device.create_bind_group(
            "DAY shadow tent input",
            &self
                .cache
                .get_bind_group_layout(&self.pipelines.tent.layout),
            &BindGroupEntries::with_indices((
                (3, &targets.wedge),
                #[cfg(target_os = "macos")]
                (5, &self.pipelines.tent_sampler),
            )),
        );
        for (label, pass, target, group) in [
            ("DAY current wedge", &self.pipelines.wedge, &targets.wedge, &wedge_group),
            ("DAY current tent", &self.pipelines.tent, &targets.tent, &tent_group),
        ] {
            let mut render = ctx
                .command_encoder()
                .begin_render_pass(&RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        depth_slice: None,
                        ops: Operations::default(),
                    })],
                    ..default()
                });
            render.set_pipeline(
                self.cache
                    .get_render_pipeline(pass.id)
                    .expect("mask pipeline ready"),
            );
            render.set_bind_group(0, &**group, &[]);
            render.draw(0..3, 0..1);
        }
        if let Some(near) = self.authored_near
            && !REPORTED_NEAR_WORLD.swap(true, Ordering::Relaxed)
        {
            let lookup = if near.comparison_stride > 1 { "authored-lattice" } else { "integer" };
            println!("day_near_world raster=integer radius=authored lookup={lookup} stride={} origin={}",
                near.comparison_stride, near.comparison_origin);
        }
    }
}
