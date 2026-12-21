//! Wide head-cam overlap: rasterize the visible opaque interior's coverage
//! using the same mesh data, current transforms and jittered viewer projection.
use bevy::{
    asset::{AssetId, RenderAssetUsages, uuid_handle},
    camera::{CameraUpdateSystems, MainPassResolutionOverride, primitives::Aabb, visibility::VisibleEntities},
    core_pipeline::{FullscreenShader, schedule::{Core3d, Core3dSystems}},
    light::DirectionalLightShadowMap,
    mesh::{MeshVertexBufferLayoutRef, VertexBufferLayout, skinning::SkinnedMesh},
    pbr::{
        LightEntity, ViewLightEntities, ViewShadowBindings,
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin, MeshPipelineKey, SkinUniforms, MAX_JOINTS, skins_use_uniform_buffers,
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::{MeshAllocator, MeshBufferSlice}},
        render_asset::RenderAssets,
        render_phase::TrackedRenderPass,
        render_resource::*,
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        sync_world::MainEntity,
        texture::GpuImage,
        view::{
            ExtractedView, RetainedViewEntity, ViewDepthTexture, ViewLocalProjection, ViewShaderFlags, ViewUniform,
            ViewUniformOffset, ViewUniforms, prepare_view_uniforms,
        },
    },
};
use std::any::TypeId;

pub(crate) const MASK: Handle<Image> = uuid_handle!("f67c29cc-3ad0-442b-8d90-424ee5ba61a5");
const SHADER: Handle<Shader> = uuid_handle!("a11d6f27-2b9d-4c64-b739-6ed39d70e76c");
const PACK: Handle<Shader> = uuid_handle!("a1249338-8326-4bfc-b797-090a89047597");
pub(crate) const DEPTH: Handle<Shader> = uuid_handle!("14993df9-887c-4c75-99a3-791f8840c3b0");
const FORMAT: TextureFormat = TextureFormat::R16Float;
const MSAA_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const COCKPIT_OWNERSHIP: u32 = 1;
pub(crate) const FOCUSED_SHADOW: u32 = 2;

#[derive(Component)]
pub(crate) struct OpaqueOwner(pub Option<Face>);

#[derive(Component)]
pub(crate) struct FocusCaster;

#[derive(Component)]
pub(crate) struct ExteriorCaster;

pub(crate) const SHELL_DEPTH: Handle<Image> = uuid_handle!("1abd91ce-517e-434d-8290-416cd3e13fff");
// The bindless optics slab accepts float images, not depth views. The
// colour output of the full-body pass keeps the winning D32 bits.
pub(crate) const CABIN_DEPTH: Handle<Image> = uuid_handle!("2eec4f34-0577-4547-bd27-5b58a85f7659");
const SHELL: Handle<Shader> = uuid_handle!("b873ab21-fbf1-4c80-9895-54dfad0bc7f7");

fn shell_target(width: u32) -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width, height: width, depth_or_array_layers: 1 },
        TextureDimension::D2, TextureFormat::Depth32Float,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
    image
}

// Both passes clear their output before drawing, including the fallback
// clears. Like the shell depth attachment, these targets have no source
// pixels. Resizing must not copy the previous view into the new target.
fn colour_target(width: u32, height: u32, format: TextureFormat) -> Image {
    let mut image = Image::new_uninit(
        Extent3d { width, height, depth_or_array_layers: 1 },
        TextureDimension::D2, format, RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image
}

#[derive(Asset, AsBindGroup, Clone, TypePath)]
#[bind_group_data(StockCabinKey)]
pub(crate) struct StockCabin {
    #[texture(62, visibility(fragment))]
    ownership: Handle<Image>,
    sample_shading: bool,
}

pub(crate) type StockMaterial = ExtendedMaterial<StandardMaterial, StockCabin>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StockCabinKey(bool);

impl From<&StockCabin> for StockCabinKey {
    fn from(material: &StockCabin) -> Self {
        Self(material.sample_shading)
    }
}

impl StockCabin {
    pub(crate) fn material(base: StandardMaterial, sample_shading: bool) -> StockMaterial {
        StockMaterial { base, extension: Self { ownership: MASK, sample_shading } }
    }

    pub(crate) fn matches(role: &str) -> bool {
        role.strip_prefix("car0/") == Some("Cabin")
    }
}

impl MaterialExtension for StockCabin {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if (descriptor.multisample.count > 1 && !key.bind_group_data.0)
            || key.mesh_key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO)
        {
            return Ok(());
        }
        specialize_coverage(descriptor, key.mesh_key, key.bind_group_data.0);
        Ok(())
    }
}

pub(super) fn specialize_coverage(
    descriptor: &mut RenderPipelineDescriptor,
    key: MeshPipelineKey,
    sample_shading: bool,
) {
    let camera_prepass = key.intersects(MeshPipelineKey::DEPTH_PREPASS
        | MeshPipelineKey::NORMAL_PREPASS | MeshPipelineKey::MOTION_VECTOR_PREPASS
        | MeshPipelineKey::DEFERRED_PREPASS);
    if camera_prepass && descriptor.fragment.is_none() {
        descriptor.fragment = Some(FragmentState {
            shader: DEPTH,
            shader_defs: descriptor.vertex.shader_defs.clone(),
            ..default()
        });
    }
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.shader_defs.push("GRID_COCKPIT_PRIORITY".into());
        if descriptor.multisample.count > 1 && sample_shading {
            fragment.shader_defs.push("GRID_COCKPIT_MSAA".into());
        }
    }
}

pub(crate) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (id, source, name) in [
        (SHELL, include_str!("shell.wgsl"), "grid_cockpit_shell.wgsl"),
        (SHADER, include_str!("ownership.wgsl"), "grid_cockpit_ownership.wgsl"),
        (PACK, include_str!("ownership_pack.wgsl"), "grid_cockpit_ownership_pack.wgsl"),
        (DEPTH, include_str!("ownership_depth.wgsl"), "grid_cockpit_ownership_depth.wgsl"),
    ] {
        shaders.insert(id.id(), Shader::from_wgsl(source, name))?;
    }
    app.world_mut().resource_mut::<Assets<Image>>().insert(
        MASK.id(), colour_target(1, 1, FORMAT),
    )?;
    app.world_mut().resource_mut::<Assets<Image>>().insert(SHELL_DEPTH.id(), shell_target(1))?;
    app.world_mut().resource_mut::<Assets<Image>>().insert(
        CABIN_DEPTH.id(), colour_target(1, 1, TextureFormat::Rgba8Unorm),
    )?;
    app.add_plugins(MaterialPlugin::<StockMaterial>::default())
        .add_systems(PostUpdate, resize_mask.after(CameraUpdateSystems));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.init_resource::<Coverage>()
            .init_resource::<SpecializedMeshPipelines<Pipeline>>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(RenderStartup, init)
            .add_systems(
                Render,
                publish_view_flag
                    .in_set(RenderSystems::PrepareResources)
                    .before(prepare_view_uniforms),
            )
            .add_systems(Core3d, (rasterize, rasterize_shell).before(Core3dSystems::Prepass));
    }
    Ok(())
}

fn resize_mask(
    cameras: Option<Res<crate::camera::Cameras>>,
    replay: Option<Res<crate::replay::Replay>>,
    viewer: Query<(&Camera, Option<&MainPassResolutionOverride>), With<crate::ViewerCamera>>,
    atlas: Option<Res<DirectionalLightShadowMap>>,
    mut images: ResMut<Assets<Image>>,
) {
    let size = (|| {
        if crate::camera::own_car(cameras.as_deref(), replay.as_deref(), true) != crate::camera::OwnCar::Interior {
            return None;
        }
        let (camera, resolution) = viewer.single().ok()?;
        if !camera.is_active || camera.viewport.is_some() {
            return None;
        }
        let size = resolution.map(|r| r.0).or_else(|| camera.physical_viewport_size())?;
        (size.min_element() > 0).then_some(size)
    })().unwrap_or(UVec2::ONE);
    let width = if size == UVec2::ONE { 1 } else { atlas.map_or(1, |a| a.size.max(1) as u32) };
    if images.get(&SHELL_DEPTH).is_some_and(|image| image.width() != width)
        && let Some(mut image) = images.get_mut(&SHELL_DEPTH)
    {
        *image = shell_target(width);
    }
    if images.get(&CABIN_DEPTH).is_some_and(|image| image.width() != width)
        && let Some(mut image) = images.get_mut(&CABIN_DEPTH)
    {
        *image = colour_target(width, width, TextureFormat::Rgba8Unorm);
    }
    if images.get(&MASK).is_some_and(|mask| mask.size() != size)
        && let Some(mut mask) = images.get_mut(&MASK)
    {
        *mask = colour_target(size.x, size.y, FORMAT);
    }
}

#[derive(Resource, Default)]
struct Coverage {
    warming: bool,
    viewer: Option<MainEntity>,
    draws: Vec<Draw>,
    sun: Option<MainEntity>,
    shell: Vec<Draw>,
    exterior: Vec<Draw>,
    projection: Option<Mat4>,
}

impl Coverage {
    fn is_viewer(&self, retained: RetainedViewEntity) -> bool {
        self.viewer == Some(retained.main_entity)
            && retained.auxiliary_entity == Entity::PLACEHOLDER.into()
            && retained.subview_index == 0
    }
}

struct Draw {
    mesh: AssetId<Mesh>,
    model: [f32; 16],
    cull: Option<Face>,
    skin: Option<MainEntity>,
}

type ViewerQuery = Query<'static, 'static, (Entity, &'static GlobalTransform, &'static VisibleEntities), With<crate::ViewerCamera>>;
type OwnerQuery = Query<
    'static,
    'static,
    (Entity, &'static Mesh3d, &'static GlobalTransform, &'static OpaqueOwner, Has<SkinnedMesh>),
>;
type ExteriorQuery =
    Query<'static, 'static, (&'static Mesh3d, &'static GlobalTransform, Option<&'static Aabb>), With<ExteriorCaster>>;

#[expect(clippy::too_many_arguments)] // The fit uses the same live mesh transforms as the depth draws.
fn extract(
    warm: Extract<Option<Res<crate::pipeline_warmup::Warmup>>>,
    cameras: Extract<Option<Res<crate::camera::Cameras>>>,
    replay: Extract<Option<Res<crate::replay::Replay>>>,
    viewer: Extract<ViewerQuery>,
    owners: Extract<OwnerQuery>,
    casters: Extract<Option<Res<crate::shadow_layout::CarCasters>>>,
    exterior: Extract<ExteriorQuery>,
    suns: Extract<Query<&GlobalTransform, With<crate::source_light_trial::SourceSun>>>,
    mut coverage: ResMut<Coverage>,
) {
    coverage.warming = warm.as_ref().is_some_and(|w| w.cockpit());
    coverage.viewer = None;
    coverage.draws.clear();
    coverage.sun = None;
    coverage.shell.clear();
    coverage.exterior.clear();
    coverage.projection = None;
    if crate::camera::own_car(cameras.as_deref(), replay.as_deref(), true) != crate::camera::OwnCar::Interior {
        return;
    }
    let Ok((entity, eye, visible)) = viewer.single() else { return };
    coverage.viewer = Some(entity.into());
    if let Some(casters) = casters.as_ref() {
        coverage.shell.extend(exterior.iter_many(&casters.envelope).map(|(mesh, transform, _)| Draw {
            mesh: mesh.id(), model: transform.to_matrix().to_cols_array(), cull: None, skin: None,
        }));
        // iter_many skips missing meshes. A partial set must take the
        // same clear-only path as a missing GPU draw.
        if coverage.shell.len() == casters.envelope.len() {
            coverage.sun = casters.envelope_light.map(Into::into);
        }
        if let Some(sun) = casters.envelope_light.and_then(|e| suns.get(e).ok()) {
            let mut corners = Vec::with_capacity(casters.exterior.len() * 8);
            for (mesh, transform, bounds) in exterior.iter_many(&casters.exterior) {
                let Some(bounds) = bounds else { continue };
                corners.extend(crate::shadow_layout::box_corners(bounds, transform));
                coverage.exterior.push(Draw {
                    mesh: mesh.id(), model: transform.to_matrix().to_cols_array(), cull: None, skin: None,
                });
            }
            if coverage.exterior.len() == casters.exterior.len() {
                coverage.projection = crate::shadow_layout::exterior_projection(
                    &corners, sun.rotation(), eye.translation_vec3a(),
                );
            }
        }
    }
    for (entity, mesh, transform, owner, skinned) in owners.iter_many(visible.get(TypeId::of::<Mesh3d>())) {
        coverage.draws.push(Draw {
            mesh: mesh.id(), model: transform.to_matrix().to_cols_array(), cull: owner.0,
            skin: skinned.then_some(entity.into()),
        });
    }
}

fn publish_view_flag(
    mut commands: Commands,
    coverage: Res<Coverage>,
    views: Query<(Entity, &ExtractedView, Option<&ViewShaderFlags>, Option<&ViewLocalProjection>)>,
) {
    for (entity, view, flags, projection) in &views {
        let focused = coverage.is_viewer(view.retained_view_entity);
        let owns_coverage = focused && !coverage.draws.is_empty();
        let old = flags.map_or(0, |flags| flags.0);
        let new = (old & !(COCKPIT_OWNERSHIP | FOCUSED_SHADOW))
            | (u32::from(owns_coverage) * COCKPIT_OWNERSHIP)
            | (u32::from(focused) * FOCUSED_SHADOW);
        if new != old {
            commands.entity(entity).insert(ViewShaderFlags(new));
        }
        match coverage.projection.filter(|_| owns_coverage) {
            Some(matrix) if projection.is_none_or(|old| old.0 != matrix) => {
                commands.entity(entity).insert(ViewLocalProjection(matrix));
            }
            None if projection.is_some() => {
                commands.entity(entity).remove::<ViewLocalProjection>();
            }
            _ => {}
        }
    }
}

#[derive(Resource)]
struct Pipeline {
    view: BindGroupLayoutDescriptor,
    skin: BindGroupLayoutDescriptor,
    uniform_skin: bool,
    pack_layout: BindGroupLayoutDescriptor,
    pack_pipeline: CachedRenderPipelineId,
}

const SKIN_BYTES: u64 = (MAX_JOINTS * size_of::<Mat4>()) as u64;

fn init(mut commands: Commands, cache: Res<PipelineCache>, fullscreen: Res<FullscreenShader>, device: Res<RenderDevice>) {
    let uniform_skin = skins_use_uniform_buffers(&device.limits());
    let size = BufferSize::new(SKIN_BYTES);
    let joints = if uniform_skin {
        binding_types::uniform_buffer_sized(false, size)
    } else {
        binding_types::storage_buffer_read_only_sized(false, size)
    };
    let pack_layout = BindGroupLayoutDescriptor::new("cockpit ownership sample source", &[
        BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2,
                multisampled: true,
            },
            count: None,
        },
    ]);
    let pack_pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cockpit ownership pack samples".into()),
        layout: vec![pack_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: PACK,
            targets: vec![Some(ColorTargetState {
                format: FORMAT,
                blend: None,
                write_mask: ColorWrites::RED,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(Pipeline {
        uniform_skin,
        skin: BindGroupLayoutDescriptor::new("cockpit ownership skin", &BindGroupLayoutEntries::single(
            ShaderStages::VERTEX, joints,
        )),
        view: BindGroupLayoutDescriptor::new("cockpit ownership view", &BindGroupLayoutEntries::single(
            ShaderStages::VERTEX, binding_types::uniform_buffer::<ViewUniform>(true),
        )),
        pack_layout,
        pack_pipeline,
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pass {
    Ownership,
    Posed,
    Shell,
    Cabin,
}

impl SpecializedMeshPipeline for Pipeline {
    type Key = (Option<Face>, u32, Pass);

    fn specialize(
        &self, (cull_mode, samples, pass): Self::Key, layout: &MeshVertexBufferLayoutRef,
    ) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        let cabin = pass == Pass::Cabin;
        let posed = pass == Pass::Posed;
        let mut groups = vec![self.view.clone()];
        let mut attributes = vec![Mesh::ATTRIBUTE_POSITION.at_shader_location(0)];
        let mut shader_defs = Vec::new();
        if posed {
            groups.push(self.skin.clone());
            attributes.extend([
                Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(5),
                Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(6),
            ]);
            shader_defs.push("GRID_OWNERSHIP_SKIN".into());
            if self.uniform_skin {
                shader_defs.push("GRID_OWNERSHIP_UNIFORM".into());
            }
        }
        Ok(RenderPipelineDescriptor {
            label: Some(match pass {
                Pass::Ownership => "grid opaque interior ownership",
                Pass::Posed => "grid posed interior ownership",
                Pass::Shell => "cockpit exterior envelope",
                Pass::Cabin => "cockpit exterior receiver depth",
            }.into()),
            layout: groups,
            vertex: VertexState {
                shader: SHADER,
                shader_defs,
                entry_point: Some(match pass {
                    Pass::Posed => "posed_vertex",
                    Pass::Cabin => "cabin_vertex",
                    Pass::Ownership | Pass::Shell => "vertex",
                }.into()),
                buffers: vec![
                    layout.0.get_layout(&attributes)?,
                    VertexBufferLayout {
                        array_stride: size_of::<[f32; 16]>() as u64,
                        step_mode: VertexStepMode::Instance,
                        attributes: (0..4).map(|i| VertexAttribute {
                            format: VertexFormat::Float32x4, offset: 16 * u64::from(i), shader_location: 1 + i,
                        }).collect(),
                    },
                ],
            },
            depth_stencil: matches!(pass, Pass::Shell | Pass::Cabin).then_some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Greater),
                stencil: default(),
                bias: default(),
            }),
            fragment: (pass != Pass::Shell).then(|| FragmentState {
                shader: SHADER,
                entry_point: Some(if cabin { "cabin_depth" } else { "fragment" }.into()),
                targets: vec![Some(ColorTargetState {
                    format: if cabin || samples > 1 { MSAA_FORMAT } else { FORMAT },
                    blend: None,
                    write_mask: if cabin { ColorWrites::ALL } else { ColorWrites::RED },
                })],
                ..default()
            }),
            primitive: PrimitiveState { cull_mode, ..default() },
            multisample: MultisampleState { count: samples, ..default() },
            ..default()
        })
    }
}

#[derive(Default)]
struct Scratch {
    models: Option<RawBufferVec<[f32; 16]>>,
    samples: Option<(Texture, TextureView)>,
}

struct DrawBuffers<'a> {
    model: [f32; 16],
    skin: Option<&'a BindGroup>,
    pipeline: &'a RenderPipeline,
    vertices: MeshBufferSlice<'a>,
    vertex_count: u32,
    indices: Option<(MeshBufferSlice<'a>, u32, IndexFormat)>,
}

fn resolve_draw<'a>(
    draw: &Draw,
    meshes: &RenderAssets<RenderMesh>,
    allocator: &'a MeshAllocator,
    cache: &'a PipelineCache,
    id: CachedRenderPipelineId,
) -> Option<DrawBuffers<'a>> {
    let mesh = meshes.get(draw.mesh)?;
    let indices = match mesh.buffer_info {
        RenderMeshBufferInfo::NonIndexed => None,
        RenderMeshBufferInfo::Indexed { count, index_format } => {
            Some((allocator.mesh_index_slice(&draw.mesh)?, count, index_format))
        }
    };
    Some(DrawBuffers {
        skin: None,
        model: draw.model, pipeline: cache.get_render_pipeline(id)?,
        vertices: allocator.mesh_vertex_slice(&draw.mesh)?, vertex_count: mesh.vertex_count, indices,
    })
}

fn emit_meshes<'a>(pass: &mut TrackedRenderPass<'a>, draws: Vec<DrawBuffers<'a>>) {
    for (i, draw) in draws.into_iter().enumerate() {
        let instance = i as u32..i as u32 + 1;
        pass.set_render_pipeline(draw.pipeline);
        if let Some(skin) = draw.skin {
            pass.set_bind_group(1, skin, &[]);
        }
        pass.set_vertex_buffer(0, draw.vertices.buffer.slice(..));
        if let Some((indices, count, format)) = draw.indices {
            pass.set_index_buffer(indices.buffer.slice(..), format);
            pass.draw_indexed(indices.range.start..indices.range.start + count, draw.vertices.range.start as i32, instance);
        } else {
            pass.draw(draw.vertices.range.start..draw.vertices.range.start + draw.vertex_count, instance);
        }
    }
}

#[expect(clippy::too_many_arguments)] // The pass shares Bevy's already prepared meshes and view uniform.
fn rasterize(
    view: ViewQuery<(&ExtractedView, &ViewDepthTexture, &ViewUniformOffset, Option<&MainPassResolutionOverride>)>,
    mut context: RenderContext,
    coverage: Res<Coverage>,
    images: Res<RenderAssets<GpuImage>>,
    meshes: Res<RenderAssets<RenderMesh>>,
    allocator: Res<MeshAllocator>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    pipeline: Res<Pipeline>,
    uniforms: Res<ViewUniforms>,
    mut variants: ResMut<SpecializedMeshPipelines<Pipeline>>,
    mut scratch: Local<Scratch>,
    skins: Res<SkinUniforms>,
) {
    let (view, depth, offset, resolution) = view.into_inner();
    if !coverage.is_viewer(view.retained_view_entity) {
        return;
    }
    let Some(mask) = images.get(MASK.id()) else { return };
    if mask.texture.size().width <= 1 {
        scratch.samples = None;
        return;
    }
    let count = coverage.draws.len();
    let extent = mask.texture.size();
    // DLSS sets its viewport after resize_mask. Coverage must rasterize at
    // the same pixel centres as the jittered prepass, even in a larger mask.
    let active = resolution.map_or(UVec2::new(view.viewport.z, view.viewport.w), |r| r.0);
    let allocation = UVec2::new(extent.width, extent.height);
    let samples = depth.texture.sample_count();
    let multisampled = samples > 1;
    let pack = if multisampled { cache.get_render_pipeline(pipeline.pack_pipeline) } else { None };
    let ready = count > 0
        && active.min_element() > 0
        && active.cmple(allocation).all()
        && active.cmple(UVec2::new(depth.texture.width(), depth.texture.height())).all()
        && (!multisampled || (samples <= 8 && pack.is_some()));
    // The rigid model describes a skinned part's bind pose, not its visible
    // silhouette. Use exactly the current palette prepared for the main pass.
    // A missing palette invalidates coverage just like a missing rigid draw.
    let palettes: Vec<_> = coverage.draws.iter().filter_map(|draw| draw.skin).map(|id| {
        let offset = u64::from(skins.skin_byte_offset(id)?.byte_offset);
        (offset + SKIN_BYTES <= skins.current_buffer.size()).then(|| {
            device.create_bind_group(
                "cockpit ownership current joints", &cache.get_bind_group_layout(&pipeline.skin),
                &BindGroupEntries::single(BindingResource::Buffer(BufferBinding {
                    buffer: &skins.current_buffer, offset, size: BufferSize::new(SKIN_BYTES),
                })),
            )
        })
    }).collect();
    let mut draws = Vec::with_capacity(count);
    if ready {
        let mut palette = palettes.iter();
        for draw in &coverage.draws {
            let (kind, skin) = if draw.skin.is_some() {
                let Some(Some(group)) = palette.next() else { break };
                (Pass::Posed, Some(group))
            } else {
                (Pass::Ownership, None)
            };
            let Some(mesh) = meshes.get(draw.mesh) else { continue };
            if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
                continue;
            }
            let Ok(id) = variants.specialize(&cache, &pipeline, (draw.cull, samples, kind), &mesh.layout) else { continue };
            if let Some(mut buffers) = resolve_draw(draw, &meshes, &allocator, &cache, id) {
                buffers.skin = skin;
                draws.push(buffers);
            }
        }
    }
    if multisampled && ready {
        if scratch.samples.as_ref().is_none_or(|(texture, _)| {
            texture.size() != extent || texture.sample_count() != samples
        }) {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("cockpit ownership multisampled"),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: TextureDimension::D2,
                format: MSAA_FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&TextureViewDescriptor::default());
            scratch.samples = Some((texture, view));
        }
    } else {
        scratch.samples = None;
    }
    let scratch = &mut *scratch;
    let models = scratch.models.get_or_insert_with(|| RawBufferVec::new(BufferUsages::VERTEX));
    models.clear();
    for draw in &draws {
        models.push(draw.model);
    }
    models.write_buffer(&device, &queue);
    let view_group = uniforms.uniforms.binding().map(|view_binding| {
        device.create_bind_group(
            "cockpit ownership view", &cache.get_bind_group_layout(&pipeline.view),
            &BindGroupEntries::single(view_binding),
        )
    });
    let buffers = models
        .buffer()
        .zip(view_group.as_ref())
        .filter(|_| ready && draws.len() == count);
    let sample_view = scratch.samples.as_ref().filter(|_| buffers.is_some()).map(|(_, view)| view);
    let mut pass = begin_mask_pass(&mut context, "wide head-cam opaque ownership",
        sample_view.unwrap_or(&mask.texture_view), buffers.is_some() && sample_view.is_none());
    let Some((model, view_group)) = buffers else { return };
    let size = active.as_vec2();
    pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
    pass.set_bind_group(0, view_group, &[offset.offset]);
    pass.set_vertex_buffer(1, model.slice(..));
    emit_meshes(&mut pass, draws);
    drop(pass);
    if let Some((samples, pack)) = sample_view.zip(pack) {
        let bind = device.create_bind_group(
            "cockpit ownership sample source", &cache.get_bind_group_layout(&pipeline.pack_layout),
            &BindGroupEntries::single(samples),
        );
        let mut pass = begin_mask_pass(&mut context, "pack wide head-cam sample occupancy", &mask.texture_view, false);
        pass.set_viewport(0., 0., size.x, size.y, 0., 1.);
        pass.set_render_pipeline(pack);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn begin_mask_pass<'a>(
    context: &'a mut RenderContext,
    label: &str,
    view: &TextureView,
    ready: bool,
) -> TrackedRenderPass<'a> {
    context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(wgpu::Color { r: f64::from(u8::from(ready)), ..wgpu::Color::TRANSPARENT }),
                store: StoreOp::Store,
            },
        })],
        ..default()
    })
}

// The signed native caster bias prevents self-shadowing on the same
// surface. Here the receivers (cockpit and driver) and the occluding
// exterior are disjoint. Keep the hardware depth in a separate map.
#[expect(clippy::too_many_arguments)] // The pass uses the fitted light view and live mesh allocator.
fn rasterize_shell(
    view: ViewQuery<(&ExtractedView, &ViewUniformOffset, Option<&ViewLightEntities>, Option<&ViewShadowBindings>)>,
    mut context: RenderContext,
    coverage: Res<Coverage>,
    images: Res<RenderAssets<GpuImage>>,
    meshes: Res<RenderAssets<RenderMesh>>,
    allocator: Res<MeshAllocator>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    pipeline: Res<Pipeline>,
    uniforms: Res<ViewUniforms>,
    cascades: Query<(&LightEntity, &ExtractedView, &ViewUniformOffset)>,
    mut variants: ResMut<SpecializedMeshPipelines<Pipeline>>,
    mut models: Local<Option<RawBufferVec<[f32; 16]>>>,
) {
    let (view, viewer_offset, lights, shadow) = view.into_inner();
    if !coverage.is_viewer(view.retained_view_entity) {
        return;
    }
    let Some(target) = images.get(SHELL_DEPTH.id()) else { return };
    let extent = target.texture.size();
    if extent.width <= 1 {
        return;
    }
    // The fitted sun sees only a subset of the exterior at the grid.
    // A turn can bring a different vertex stride into the shell pass.
    // Queue every exterior layout behind the cover, without adding draws
    // or waiting for the first missing pipeline in resolve_draw.
    if coverage.warming {
        for draw in &coverage.exterior {
            if let Some(mesh) = meshes.get(draw.mesh)
                && mesh.primitive_topology() == PrimitiveTopology::TriangleList
            {
                for kind in [Pass::Shell, Pass::Cabin] {
                    let _ = variants.specialize(&cache, &pipeline, (None, 1, kind), &mesh.layout);
                }
            }
        }
    }
    let viewer = view.retained_view_entity.main_entity;
    let offset = lights.into_iter().flat_map(|lights| &lights.lights)
        .filter_map(|&light| cascades.get(light).ok()).find_map(|(light, view, offset)| {
        let LightEntity::Directional { cascade_index: 0, .. } = light else { return None };
        (coverage.sun == Some(view.retained_view_entity.main_entity)
            && view.retained_view_entity.auxiliary_entity == viewer
            && view.retained_view_entity.subview_index == 0
            && view.clip_from_world.is_some_and(|matrix| matrix.row(3) == Vec4::W)
            && view.viewport == UVec4::new(0, 0, extent.width, extent.height)).then_some(offset)
    });
    let ready = offset.filter(|_| shadow.is_some_and(|shadow| {
        let size = shadow.directional_light_depth_texture.size();
        (size.width, size.height) == (extent.width, extent.height)
    })).zip(uniforms.uniforms.binding());
    let group = ready.map(|(offset, binding)| {
        (offset.offset, device.create_bind_group(
            "cockpit shell fitted sun", &cache.get_bind_group_layout(&pipeline.view),
            &BindGroupEntries::single(binding),
        ))
    });
    let cabin = images.get(CABIN_DEPTH.id()).filter(|image| image.texture.size() == extent);
    let mut resolve = |list: &[Draw], kind| {
        group.as_ref()?;
        if list.is_empty() {
            return None;
        }
        list.iter().map(|draw| {
            let mesh = meshes.get(draw.mesh)?;
            if mesh.primitive_topology() != PrimitiveTopology::TriangleList { return None }
            let id = variants.specialize(&cache, &pipeline, (None, 1, kind), &mesh.layout).ok()?;
            resolve_draw(draw, &meshes, &allocator, &cache, id)
        }).collect::<Option<Vec<_>>>()
    };
    let shell = resolve(&coverage.shell, Pass::Shell);
    let exterior = coverage.projection.filter(|_| cabin.is_some() && !coverage.draws.is_empty())
        .and_then(|_| resolve(&coverage.exterior, Pass::Cabin));
    let models = models.get_or_insert_with(|| RawBufferVec::new(BufferUsages::VERTEX));
    models.clear();
    for draw in shell.iter().chain(&exterior).flatten() {
        models.push(draw.model);
    }
    models.write_buffer(&device, &queue);
    // The full exterior needs the depth attachment only during rasterization.
    // Clear and reuse it for the original cockpit/driver projection last.
    let start = shell.as_ref().map_or(0, Vec::len) * size_of::<[f32; 16]>();
    for (full_body, draws) in [(true, exterior), (false, shell)] {
        let mut colors = Vec::new();
        if full_body {
            let Some(image) = cabin else { continue };
            // White is an invalid float bit pattern, distinct from clear depth zero.
            let clear = if draws.is_some() { wgpu::Color::TRANSPARENT } else { wgpu::Color::WHITE };
            colors.push(Some(RenderPassColorAttachment {
                view: &image.texture_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(clear), store: StoreOp::Store },
            }));
        }
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(if full_body { "cockpit full exterior depth" } else { "cockpit geometric exterior shell depth" }),
            color_attachments: &colors,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &target.texture_view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.0),
                    store: if full_body { StoreOp::Discard } else { StoreOp::Store },
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        if let (Some(draws), Some((offset, bind)), Some(model)) = (draws, &group, models.buffer()) {
            pass.set_bind_group(0, bind, &[if full_body { viewer_offset.offset } else { *offset }]);
            let byte_offset = if full_body { start as u64 } else { 0 };
            pass.set_vertex_buffer(1, model.slice(byte_offset..));
            emit_meshes(&mut pass, draws);
        }
    }
}
