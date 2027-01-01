//! In-place vertex updates for meshes whose size stays fixed (P12, F392,
//! docs/PERFORMANCE.md). Replacing a `Mesh` asset makes Bevy clone it into
//! the render world, free and reallocate its slab space and repack it on the
//! render thread. Systems here instead pack the new vertex bytes in the main
//! world exactly as `Mesh::write_packed_vertex_buffer_data` would, and the
//! render world writes them over the mesh's existing allocation. The asset
//! itself is left unchanged, so it must already have the final vertex count,
//! attribute set and indices. Presentation only.
//!
//! Bevy sorts alpha-blended meshes by the centre of the mesh asset's bounding
//! box (`RenderMesh::aabb_center`), taken when the asset is prepared and
//! copied into the retained `Transparent3d` item when the entity is queued.
//! A streamed asset is neither, so its padding and its old vertices would set
//! the order. [`MeshStream::sort_centre`] gives the centre a replaced asset
//! would have had (F398).
//!
//! Bevy 0.19.1 also keeps the queued item's WORLD centre: it is computed from
//! the entity's transform when the entity is queued and is not updated when
//! the entity moves without being re-queued. A moving car's glass and lamps
//! then sorted by where they were queued, hundreds of metres back, so the
//! order of a car's own panes depended on the camera's direction to that old
//! point (the windscreen drawn over the rear window, F698). `resort` therefore
//! writes every item's centre each frame from the entity's current transform
//! and the asset's (or the streamed) local centre, as the original sorts its
//! instances each frame.
//!
//! What lies on the opaque ground is drawn before every other blended thing
//! ([`GroundLayer`]): one centre stands for a long decal, and where that was
//! nearer than a light shaft's, the decal covered the haze in front of it.
use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d},
    mesh::{Indices, MeshVertexAttribute, MeshVertexAttributeId, PrimitiveTopology},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        mesh::{
            RenderMesh,
            allocator::{MeshAllocator, allocate_and_free_meshes},
        },
        render_asset::RenderAssets,
        render_phase::{ViewSortedRenderPhases, sort_phase_system},
        render_resource::{Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor},
        renderer::{PendingCommandBuffers, RenderDevice, RenderQueue},
    },
};
use bevy::{
    pbr::{MeshInputUniform, MeshUniform, RenderMeshInstances, get_mesh_instance_world_from_local},
    render::batching::gpu_preprocessing::BatchedInstanceBuffers,
};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex},
};

/// Vertex bytes written this frame, handed from the main world to the render
/// world at extraction. Both sides keep their buffers, so after the first
/// frames nothing is allocated.
/// One write: the mesh, its bytes, and for a part of the buffer its first
/// vertex and stride.
type Write = (AssetId<Mesh>, Range<usize>, Option<(u32, usize)>);

#[derive(Default)]
struct Writes {
    bytes: Vec<u8>,
    meshes: Vec<Write>,
    /// Local-space transparent sort centres by main-world entity.
    centres: Vec<(Entity, Vec3)>,
    /// Local-space transparent sort centres by mesh asset, for every entity
    /// that draws it without its own entry.
    mesh_centres: Vec<(AssetId<Mesh>, Vec3)>,
    /// Entities that lie on the ground.
    ground: Vec<(Entity, GroundLayer)>,
}

/// A blended layer that lies on the opaque ground, in the order they lie on
/// each other. Whatever passes the depth test over it is in front of it, so
/// these can come before all other blended draws; they keep their order by
/// distance among themselves. Grass stands up from the ground, and only its
/// lowest layer is exact.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroundLayer {
    /// The track's painted lines, arrows and old tyre marks.
    Decal,
    /// The tyre marks of this race.
    Mark,
    Water,
    /// Blended ground cover.
    Grass,
}

impl GroundLayer {
    /// Metres added to the view depth it is sorted by (the farthest is the
    /// most negative): more than any scene is deep.
    fn bias(self) -> f32 {
        const STEP: f32 = 1e4;
        STEP * match self {
            Self::Decal => -4.,
            Self::Mark => -3.,
            Self::Water => -2.,
            Self::Grass => -1.,
        }
    }
}

/// `GRID_GROUND_FIRST=0` sorts the ground's layers by distance alone, `road`
/// only the grass, for review.
fn send_ground(stream: Res<MeshStream>, layers: Query<(Entity, &GroundLayer), Added<GroundLayer>>) {
    if layers.is_empty() {
        return;
    }
    let switch = crate::dev::var("GRID_GROUND_FIRST").ok();
    if switch.as_deref() == Some("0") {
        return;
    }
    let grass = switch.as_deref() != Some("road");
    let mut writes = stream.0.lock().unwrap_or_else(|e| e.into_inner());
    writes.ground.extend(layers.iter().filter(|(_, l)| grass || **l != GroundLayer::Grass).map(|(entity, layer)| (entity, *layer)));
}

impl Writes {
    fn clear(&mut self) {
        self.bytes.clear();
        self.meshes.clear();
        self.centres.clear();
        self.mesh_centres.clear();
        self.ground.clear();
    }
}

#[derive(Resource, Clone, Default)]
pub(crate) struct MeshStream(Arc<Mutex<Writes>>);

/// Vertex bytes queued since start (frame_split's `mesh_stream_kb_s`).
static QUEUED_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Vertex bytes queued for in-place writes since the app started.
pub(crate) fn queued_bytes() -> u64 {
    QUEUED_BYTES.load(std::sync::atomic::Ordering::Relaxed)
}

/// `queue.write_buffer` calls made by [`upload`] since start (frame_split's
/// `mesh_stream_writes`: each call stages its own copy in wgpu).
static UPLOAD_WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Buffer writes made by the render-side upload since the app started.
pub(crate) fn upload_writes() -> u64 {
    UPLOAD_WRITES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Per-mesh byte tally for the upload probe (`GRID_MESH_UPLOADS=1`); `None` while off.
static PER_MESH: Mutex<Option<HashMap<AssetId<Mesh>, u64>>> = Mutex::new(None);

/// Starts the per-mesh tally (mesh_upload_probe).
pub(crate) fn tally_per_mesh() {
    *PER_MESH.lock().unwrap_or_else(|e| e.into_inner()) = Some(Default::default());
}

/// Bytes queued per mesh since the last call (empty while the tally is off).
pub(crate) fn take_per_mesh() -> HashMap<AssetId<Mesh>, u64> {
    PER_MESH
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .map(std::mem::take)
        .unwrap_or_default()
}

fn count(mesh: AssetId<Mesh>, bytes: usize) {
    QUEUED_BYTES.fetch_add(bytes as u64, std::sync::atomic::Ordering::Relaxed);
    if let Some(tally) = PER_MESH.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        *tally.entry(mesh).or_default() += bytes as u64;
    }
}

#[derive(Resource, Default)]
struct RenderWrites(Writes);

/// The latest sort centre sent for each entity and mesh asset ([`resort`]).
/// Row 462: Bevy's fast hashers; both maps are read once per transparent item
/// of every view, every frame (std SipHash cost more than the move).
#[derive(Resource, Default)]
struct Centres {
    entities: bevy::ecs::entity::EntityHashMap<Vec3>,
    meshes: bevy::platform::collections::HashMap<AssetId<Mesh>, Vec3>,
    ground: bevy::ecs::entity::EntityHashMap<GroundLayer>,
    frames: u32,
    dropped: usize,
}

/// Frames between two searches for centres of things that are gone (row 609).
const PRUNE_FRAMES: u32 = 1800;

/// Drops the centres of despawned entities and unloaded meshes.
fn prune(
    mut centres: ResMut<Centres>,
    entities: Extract<&bevy::ecs::entity::Entities>,
    assets: Extract<Option<Res<Assets<Mesh>>>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
) {
    centres.frames += 1;
    if !centres.frames.is_multiple_of(PRUNE_FRAMES) {
        return;
    }
    let all = centres.entities.len() + centres.meshes.len();
    centres.entities.retain(|&entity, _| entities.contains_spawned(entity));
    centres.ground.retain(|&entity, _| entities.contains_spawned(entity));
    centres.meshes.retain(|&mesh, _| {
        assets.as_ref().is_none_or(|a| a.contains(mesh)) || meshes.as_ref().is_some_and(|m| m.get(mesh).is_some())
    });
    centres.dropped += all - centres.entities.len() - centres.meshes.len();
}

/// The sizes of everything here that lives longer than a frame, for
/// `GRID_ASSET_COUNTS`: sort centres and the bytes the render side's staging
/// buffer has room for (the main side's changes places with it every frame).
pub(crate) fn table_report(world: &World) -> Option<String> {
    let (centres, writes) = (world.get_resource::<Centres>()?, world.get_resource::<RenderWrites>()?);
    Some(format!(
        "entity_centres={} mesh_centres={} dropped={} bytes={} bytes_capacity={}",
        centres.entities.len(),
        centres.meshes.len(),
        centres.dropped,
        writes.0.bytes.len(),
        writes.0.bytes.capacity(),
    ))
}

impl MeshStream {
    /// Queue `mesh`'s whole vertex buffer: `fill` appends exactly the packed
    /// bytes (vertex count × [`VertexLayout::stride`]).
    pub(crate) fn write(&self, mesh: AssetId<Mesh>, fill: impl FnOnce(&mut Vec<u8>)) {
        let mut writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let start = writes.bytes.len();
        fill(&mut writes.bytes);
        let end = writes.bytes.len();
        count(mesh, end - start);
        writes.meshes.push((mesh, start..end, None));
    }

    /// Queue part of `mesh`'s vertex buffer from vertex `first`: `fill`
    /// appends whole packed vertices of `stride` bytes. The rest of the
    /// buffer keeps what was written before (Bevy's slab allocator copies a
    /// slab's contents when it grows it) (F592).
    pub(crate) fn write_at(
        &self,
        mesh: AssetId<Mesh>,
        first: u32,
        stride: usize,
        fill: impl FnOnce(&mut Vec<u8>),
    ) {
        let mut writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let start = writes.bytes.len();
        fill(&mut writes.bytes);
        let end = writes.bytes.len();
        count(mesh, end - start);
        writes.meshes.push((mesh, start..end, Some((first, stride))));
    }

    /// Sort the alpha-blended `entity` as if its mesh asset had just been
    /// replaced: `centre` is the local-space centre of the bounding box of
    /// the drawn vertices (`Aabb::enclosing`, without the padding), as
    /// `RenderMesh::aabb_center`. It stays in force until the next call.
    pub(crate) fn sort_centre(&self, entity: Entity, centre: Vec3) {
        let mut writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        writes.centres.push((entity, centre));
    }

    /// Sort every entity that draws `mesh` (and has no [`Self::sort_centre`]
    /// of its own) as if the asset had just been replaced: a part and the
    /// reflection overlay drawing the same mesh (car_reflection_overlay)
    /// keep one centre. Every later write of the asset must send it again.
    pub(crate) fn mesh_sort_centre(&self, mesh: AssetId<Mesh>, centre: Vec3) {
        let mut writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        writes.mesh_centres.push((mesh, centre));
    }

    /// Sort centre queued for `entity` since the last extraction (tests).
    #[cfg(test)]
    pub(crate) fn queued_centre(&self, entity: Entity) -> Option<Vec3> {
        let writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (_, centre) = writes.centres.iter().rev().find(|(e, _)| *e == entity)?;
        Some(*centre)
    }

    /// Sort centre queued for every entity drawing `mesh` since the last
    /// extraction (tests).
    #[cfg(test)]
    pub(crate) fn queued_mesh_centre(&self, mesh: AssetId<Mesh>) -> Option<Vec3> {
        let writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (_, centre) = writes.mesh_centres.iter().rev().find(|(m, _)| *m == mesh)?;
        Some(*centre)
    }

    /// Bytes queued for `mesh` since the last extraction (tests).
    #[cfg(test)]
    pub(crate) fn queued(&self, mesh: AssetId<Mesh>) -> Option<Vec<u8>> {
        let writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (_, range, _) = writes.meshes.iter().rev().find(|(id, ..)| *id == mesh)?;
        Some(writes.bytes[range.clone()].to_vec())
    }

    /// Everything queued since the last extraction, without the mesh ids
    /// (tests): bytes, ranges with their places, sort centres.
    #[cfg(test)]
    #[expect(clippy::type_complexity)]
    pub(crate) fn written(&self) -> (Vec<u8>, Vec<(Range<usize>, Option<(u32, usize)>)>, Vec<Vec3>) {
        let writes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let places = writes.meshes.iter().map(|(_, range, at)| (range.clone(), *at)).collect();
        (writes.bytes.clone(), places, writes.mesh_centres.iter().map(|&(_, c)| c).collect())
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<MeshStream>().add_systems(PostUpdate, send_ground);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        // G503. Upload needs the allocated slabs but not the instance
        // lists. Let both jobs run together, keeping the copies ahead of
        // all view commands and the writes after slab (re)allocation.
        let overlap = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && coalesce()
            && crate::dev::var("GRID_MESH_UPLOAD_OVERLAP").as_deref() != Ok("0");
        let upload = upload.after(allocate_and_free_meshes);
        let upload = if overlap {
            upload.before(RenderSystems::CreateViews)
        } else {
            upload.in_set(RenderSystems::PrepareAssets)
        };
        render
            .init_resource::<RenderWrites>()
            .init_resource::<Scratch>()
            .init_resource::<Centres>()
            .add_systems(ExtractSchedule, (extract, prune))
            .add_systems(
                Render,
                (
                    upload,
                    resort
                        .in_set(RenderSystems::PhaseSort)
                        .before(sort_phase_system::<Transparent3d>),
                ),
            );
    } else {
        // Nothing extracts without a render world: drop each frame's bytes.
        app.add_systems(First, |stream: Res<MeshStream>| {
            stream.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
        });
    }
}

fn extract(main: Extract<Option<Res<MeshStream>>>, mut render: ResMut<RenderWrites>) {
    let Some(main) = main.as_ref() else { return };
    let mut writes = main.0.lock().unwrap_or_else(|e| e.into_inner());
    // The render side consumed its buffers last frame; swap them back empty.
    render.0.clear();
    std::mem::swap(&mut *writes, &mut render.0);
}

/// F943. Batch the many small mesh writes on macOS and under the mobile preset
/// (F1661: 1.9 ms of frame time on the
/// phone in three pairs). The per-mesh path stays as a developer control and
/// on other platforms.
fn batch_uploads(default: bool, setting: Option<&str>) -> bool {
    match setting {
        Some("0") => false,
        Some("1") => true,
        _ => default,
    }
}

fn coalesce() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        batch_uploads(
            cfg!(target_os = "macos") || crate::mobile::enabled(),
            crate::dev::var("GRID_MESH_STREAM_COPY").ok().as_deref(),
        )
    })
}

/// The render-side staging buffer of the coalesced upload; it only grows.
#[derive(Resource, Default)]
struct Scratch(Option<Buffer>);

/// After Bevy (re)allocated this frame's extracted meshes, so a mesh that was
/// also re-extracted keeps the streamed bytes (queue writes apply in order).
///
/// Every `queue.write_buffer` makes wgpu create, map and free its own staging
/// buffer, about 90 per frame in a race (F943). With [`coalesce`] on, the
/// frame's bytes go to [`Scratch`] in one write, and one command buffer,
/// queued before the frame's render graph buffers in the same submit, copies
/// each mesh's part to its slab. The queue runs the pending writes (Bevy's
/// re-extracted meshes, the scratch write) before the submitted command
/// buffers, so the streamed bytes still win, and the draws that read them come
/// after.
fn upload(
    writes: Res<RenderWrites>,
    allocator: Res<MeshAllocator>,
    queue: Res<RenderQueue>,
    device: Res<RenderDevice>,
    mut scratch: ResMut<Scratch>,
    pending: Option<ResMut<PendingCommandBuffers>>,
) {
    let mut copies = Vec::new();
    for (mesh, range, at) in &writes.0.meshes {
        // Not allocated yet (first frame of a new asset): its own data is drawn.
        let Some(slice) = allocator.mesh_vertex_slice(mesh) else {
            continue;
        };
        let bytes = &writes.0.bytes[range.clone()];
        let vertices = slice.range.end - slice.range.start;
        let (first, stride) = match *at {
            Some((first, stride)) => {
                if stride == 0
                    || !bytes.len().is_multiple_of(stride)
                    || first as usize + bytes.len() / stride > vertices as usize
                {
                    continue;
                }
                (u64::from(first), stride as u64)
            }
            None => {
                if vertices == 0 || !bytes.len().is_multiple_of(vertices as usize) {
                    continue;
                }
                (0, (bytes.len() / vertices as usize) as u64)
            }
        };
        let offset = (u64::from(slice.range.start) + first) * stride;
        let align = wgpu::COPY_BUFFER_ALIGNMENT;
        if pending.is_some()
            && coalesce()
            && (range.start as u64).is_multiple_of(align)
            && (bytes.len() as u64).is_multiple_of(align)
            && offset.is_multiple_of(align)
        {
            copies.push((slice.buffer, offset, range.clone()));
            continue;
        }
        queue.write_buffer(slice.buffer, offset, bytes);
        UPLOAD_WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let (Some(mut pending), Some(end)) = (pending, copies.iter().map(|c| c.2.end).max()) else {
        return;
    };
    // The copies' sources sit at their offsets in the frame's byte vector, so
    // the scratch holds that vector up to the last copied byte.
    let size = end as u64;
    if scratch.0.as_ref().is_none_or(|b| b.size() < size) {
        scratch.0 = Some(device.create_buffer(&BufferDescriptor {
            label: Some("mesh stream scratch"),
            size: size.next_power_of_two().max(1 << 16),
            usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    let Some(src) = scratch.0.as_ref() else { return };
    queue.write_buffer(src, 0, &writes.0.bytes[..end]);
    UPLOAD_WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("mesh stream upload"),
    });
    for (dst, offset, range) in copies {
        encoder.copy_buffer_to_buffer(
            src,
            range.start as u64,
            dst,
            offset,
            (range.end - range.start) as u64,
        );
    }
    pending.push([encoder.finish()]);
}

/// After the queue systems and before the transparent sort, which recomputes
/// every item's distance from its stored centre: writes each mesh item's
/// world centre from the entity's current transform, as Bevy's queue does
/// (`queue_material_meshes`), with the latest streamed local centre where one
/// was sent ([`Centres`]) and the prepared asset's otherwise.
fn resort(
    writes: Res<RenderWrites>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    instances: Res<RenderMeshInstances>,
    meshes: Res<RenderAssets<RenderMesh>>,
    buffers: Option<Res<BatchedInstanceBuffers<MeshUniform, MeshInputUniform>>>,
    mut centres: ResMut<Centres>,
) {
    let Centres { entities: known, meshes: known_meshes, ground, .. } = &mut *centres;
    ground.extend(writes.0.ground.iter().copied());
    known.extend(writes.0.centres.iter().copied());
    known_meshes.extend(writes.0.mesh_centres.iter().copied());
    for phase in phases.values_mut() {
        for ((_, main), item) in phase.items.iter_mut() {
            let TransparentSortingInfo3d::Sorted { mesh_center, depth_bias } = &mut item.sorting_info else {
                continue;
            };
            if let Some(layer) = ground.get(&main.id()) {
                *depth_bias = layer.bias();
            }
            let Some(data) = instances.render_mesh_queue_data(*main) else {
                continue;
            };
            let asset = data.mesh_asset_id();
            let local = match known.get(&main.id()).or_else(|| known_meshes.get(&asset)) {
                Some(local) => *local,
                None => match meshes.get(asset) {
                    Some(mesh) => mesh.aabb_center,
                    None => continue,
                },
            };
            *mesh_center = get_mesh_instance_world_from_local(
                *main,
                data.current_uniform_index,
                &instances,
                buffers.as_deref(),
            )
            .transform_point3(local);
        }
    }
}

/// Byte layout of a mesh's packed vertex buffer: attributes interleaved per
/// vertex in attribute-id order, as `Mesh::write_packed_vertex_buffer_data`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VertexLayout {
    pub stride: usize,
    offsets: Vec<(MeshVertexAttributeId, usize)>,
}

impl VertexLayout {
    pub(crate) fn of(mesh: &Mesh) -> Self {
        let mut stride = 0;
        let mut offsets = Vec::new();
        for (attribute, _) in mesh.attributes() {
            offsets.push((attribute.id, stride));
            stride += attribute.format.size() as usize;
        }
        Self { stride, offsets }
    }

    pub(crate) fn offset(&self, attribute: MeshVertexAttribute) -> Option<usize> {
        self.offsets
            .iter()
            .find(|(id, _)| *id == attribute.id)
            .map(|(_, offset)| *offset)
    }
}

/// Appends vertices `range` of `mesh` packed as
/// `Mesh::write_packed_vertex_buffer_data` packs them (attributes interleaved
/// in attribute-id order).
pub(crate) fn pack_vertices(mesh: &Mesh, range: Range<usize>, bytes: &mut Vec<u8>) {
    let attributes: Vec<(&[u8], usize)> = mesh
        .attributes()
        .map(|(a, v)| (v.get_bytes(), a.format.size() as usize))
        .collect();
    pack_attributes(&attributes, range, bytes);
}

fn pack_attributes(attributes: &[(&[u8], usize)], range: Range<usize>, bytes: &mut Vec<u8>) {
    let stride: usize = attributes.iter().map(|(_, size)| size).sum();
    if range.is_empty() || stride == 0 {
        return;
    }
    let start = bytes.len();
    bytes.resize(start + range.len() * stride, 0);
    // One attribute at a time with a copy of fixed size, in blocks that stay
    // in the cache. A copy of variable size is a call per vertex and attribute.
    for (block, out) in bytes[start..].chunks_mut(BLOCK * stride).enumerate() {
        let first = range.start + block * BLOCK;
        let last = first + out.len() / stride;
        let mut at = 0;
        for (data, size) in attributes {
            let data = &data[first * size..last * size];
            match size {
                4 => put_column::<4>(out, stride, at, data),
                8 => put_column::<8>(out, stride, at, data),
                12 => put_column::<12>(out, stride, at, data),
                16 => put_column::<16>(out, stride, at, data),
                _ => {
                    for (vertex, value) in out.chunks_exact_mut(stride).zip(data.chunks_exact(*size)) {
                        vertex[at..at + size].copy_from_slice(value);
                    }
                }
            }
            at += size;
        }
    }
}

/// Vertices [`pack_attributes`] writes before it starts the next attribute.
const BLOCK: usize = 256;

/// Writes one attribute of `N` bytes at `at` of each vertex.
fn put_column<const N: usize>(out: &mut [u8], stride: usize, at: usize, data: &[u8]) {
    let (values, _) = data.as_chunks::<N>();
    for (vertex, value) in out.chunks_exact_mut(stride).zip(values) {
        vertex[at..at + N].copy_from_slice(value);
    }
}

/// Whether vertices `range` hold the same values in `a` and `b` (same
/// attributes assumed).
pub(crate) fn same_vertices(a: &Mesh, b: &Mesh, range: Range<usize>) -> bool {
    a.attributes().zip(b.attributes()).all(|((attribute, x), (_, y))| {
        let size = attribute.format.size() as usize;
        let span = range.start * size..range.end * size;
        x.get_bytes().get(span.clone()) == y.get_bytes().get(span)
    })
}

/// Streams the vertices of the parts (`parts`: vertex counts in order) that
/// differ between the drawn batch `old` and its rebuild `new`, when both have
/// the same structure (attributes, vertex count, indices) and are uploaded.
/// `None`: the structure changed, so the asset must be replaced.
pub(crate) fn stream_changed(
    old: &Mesh,
    new: &Mesh,
    parts: &[usize],
    id: AssetId<Mesh>,
    stream: &MeshStream,
) -> Option<usize> {
    let attributes = |m: &Mesh| m.attributes().map(|(a, _)| (a.id, a.format)).collect::<Vec<_>>();
    if !crate::frame_split::uploaded(old)
        || old.asset_usage != new.asset_usage
        || old.count_vertices() != new.count_vertices()
        || parts.iter().sum::<usize>() != new.count_vertices()
        || attributes(old) != attributes(new)
        || old.indices() != new.indices()
    {
        return None;
    }
    let stride = VertexLayout::of(new).stride;
    let mut written = 0;
    let mut first = 0;
    let mut run: Option<std::ops::Range<usize>> = None;
    let mut flush = |run: std::ops::Range<usize>| {
        written += run.len();
        stream.write_at(id, run.start as u32, stride, |bytes| {
            pack_vertices(new, run.clone(), bytes);
        });
    };
    for &count in parts {
        let range = first..first + count;
        first += count;
        if same_vertices(old, new, range.clone()) {
            if let Some(done) = run.take() {
                flush(done);
            }
        } else {
            run = Some(run.map_or(range.clone(), |r| r.start..range.end));
        }
    }
    if let Some(done) = run {
        flush(done);
    }
    Some(written)
}

/// Vertices compared and written together by [`replace`]: a dent moves a few
/// hundred of a part's thousands.
const RUN: usize = 64;

/// Makes `new` the mesh of `handle`, for a mesh whose vertices change but
/// whose structure seldom does (a dented body part). When `new` has the drawn
/// mesh's structure (usage, attributes, vertex count, indices) and that mesh
/// is uploaded, only the runs of [`RUN`] vertices that differ are written
/// over its GPU buffer, and the asset is updated without a change event: the
/// render world neither clones, reallocates nor repacks the whole mesh, and
/// Bevy does not revisit every mesh entity that frame (F854). Otherwise the
/// asset is replaced. Either way `centre` (the local centre of `new`'s
/// bounds) becomes the transparent sort centre of every entity drawing the
/// mesh, so a later stream never reuses an older one. Nothing that needs the
/// change event may draw the mesh (a batch built from it watches its events),
/// and the caller keeps the `Aabb` of every entity drawing it current (a
/// reflection overlay follows its part's). Returns whether it streamed.
pub(crate) fn replace(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    new: Mesh,
    stream: Option<&MeshStream>,
    centre: Vec3,
) -> bool {
    let runs = |n: usize| (0..n.div_ceil(RUN)).map(move |k| RUN.min(n - k * RUN));
    let streamed = stream.zip(meshes.get(handle)).is_some_and(|(stream, old)| {
        let parts: Vec<usize> = runs(new.count_vertices()).collect();
        stream_changed(old, &new, &parts, handle.id(), stream).is_some()
    });
    if let Some(stream) = stream {
        stream.mesh_sort_centre(handle.id(), centre);
    }
    if streamed {
        if let Some(target) = meshes.get_mut_untracked(handle) {
            *target = new;
        }
    } else if let Some(mut target) = meshes.get_mut(handle) {
        *target = new;
    }
    streamed
}

/// [`replace`] for a mesh whose new state differs from the drawn one only
/// in `positions` and `normals` (a dent projected onto a part whose mesh
/// already has the source's structure and dent state, body_damage
/// `Change::Vertices`). The caller guarantees that, and that the drawn
/// mesh's usage is the one the replacement would have. The two attributes are
/// swapped in place: neither the rest of the mesh is copied, compared nor
/// dropped, and the asset, its change event and the runs written over its
/// GPU buffer are those of [`replace`] with the whole mesh
/// (F1581). Returns whether it
/// streamed.
pub(crate) fn replace_vertices(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    stream: Option<&MeshStream>,
    centre: Vec3,
) -> bool {
    let streamed = stream.is_some() && meshes.get(handle).is_some_and(crate::frame_split::uploaded);
    let changed = streamed
        .then(|| meshes.get(handle).and_then(|old| changed_runs(old, &positions, &normals)))
        .flatten();
    if let Some(stream) = stream {
        stream.mesh_sort_centre(handle.id(), centre);
    }
    let edit = |mesh: &mut Mesh| {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    };
    match (stream, changed) {
        (Some(stream), Some(runs)) => {
            let Some(mesh) = meshes.get_mut_untracked(handle) else {
                return false;
            };
            edit(mesh);
            let stride = VertexLayout::of(mesh).stride;
            for run in runs {
                stream.write_at(handle.id(), run.start as u32, stride, |bytes| {
                    pack_vertices(mesh, run.clone(), bytes);
                });
            }
            true
        }
        _ => {
            if let Some(mut mesh) = meshes.get_mut(handle) {
                edit(&mut mesh);
            }
            false
        }
    }
}

/// New positions and normals of one mesh with everything [`replace_vertices`]
/// derives from them and the drawn mesh, so that part can run on a worker
/// thread; [`Swap::publish`] then does what `replace_vertices` does. The mesh
/// must not change in between (row 541).
pub(crate) struct Swap {
    positions: bevy::mesh::VertexAttributeValues,
    normals: bevy::mesh::VertexAttributeValues,
    centre: Vec3,
    stride: usize,
    /// First vertex and packed bytes of every changed run; `None` when the
    /// asset has to be replaced instead.
    runs: Option<Vec<(u32, Range<usize>)>>,
    bytes: Vec<u8>,
}

impl Swap {
    pub(crate) fn new(
        old: Option<&Mesh>,
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        centre: Vec3,
    ) -> Self {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        let old = old.filter(|mesh| crate::frame_split::uploaded(mesh));
        let changed = old.and_then(|old| Some((old, changed_runs(old, &positions, &normals)?)));
        let mut swap = Self {
            positions: Float32x3(positions),
            normals: Float32x3(normals),
            centre,
            stride: 0,
            runs: None,
            bytes: Vec::new(),
        };
        if let Some((old, changed)) = changed {
            let attributes: Vec<(&[u8], usize)> = old
                .attributes()
                .map(|(a, v)| {
                    let v = if a.id == Mesh::ATTRIBUTE_POSITION.id {
                        &swap.positions
                    } else if a.id == Mesh::ATTRIBUTE_NORMAL.id {
                        &swap.normals
                    } else {
                        v
                    };
                    (v.get_bytes(), a.format.size() as usize)
                })
                .collect();
            swap.stride = attributes.iter().map(|(_, size)| size).sum();
            let mut bytes = Vec::with_capacity(changed.iter().map(Range::len).sum::<usize>() * swap.stride);
            let runs = changed.into_iter().map(|run| {
                let (first, start) = (run.start as u32, bytes.len());
                pack_attributes(&attributes, run, &mut bytes);
                (first, start..bytes.len())
            });
            let runs = runs.collect();
            drop(attributes);
            swap.runs = Some(runs);
            swap.bytes = bytes;
        }
        swap
    }

    /// Returns whether it streamed, as [`replace_vertices`].
    pub(crate) fn publish(self, meshes: &mut Assets<Mesh>, handle: &Handle<Mesh>, stream: &MeshStream) -> bool {
        stream.mesh_sort_centre(handle.id(), self.centre);
        let (positions, normals) = (self.positions, self.normals);
        let edit = |mesh: &mut Mesh| {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        };
        if let Some(runs) = self.runs {
            let Some(mesh) = meshes.get_mut_untracked(handle) else {
                return false;
            };
            edit(mesh);
            for (first, range) in runs {
                stream.write_at(handle.id(), first, self.stride, |bytes| {
                    bytes.extend_from_slice(&self.bytes[range]);
                });
            }
            true
        } else {
            if let Some(mut mesh) = meshes.get_mut(handle) {
                edit(&mut mesh);
            }
            false
        }
    }
}

/// The runs [`stream_changed`] writes when only positions and normals
/// change: chunks of [`RUN`] vertices whose position or normal bytes differ,
/// neighbours merged. None when `old` lacks either attribute as `Float32x3` of
/// the same length.
fn changed_runs(old: &Mesh, positions: &[[f32; 3]], normals: &[[f32; 3]]) -> Option<Vec<Range<usize>>> {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let (Some(Float32x3(p)), Some(Float32x3(n))) =
        (old.attribute(Mesh::ATTRIBUTE_POSITION), old.attribute(Mesh::ATTRIBUTE_NORMAL))
    else {
        return None;
    };
    let count = positions.len();
    if p.len() != count || n.len() != count || normals.len() != count {
        return None;
    }
    // Bits, as stream_changed compares bytes (-0.0 and NaN included).
    let same = |a: &[[f32; 3]], b: &[[f32; 3]]| {
        a.iter().zip(b).all(|(x, y)| x.map(f32::to_bits) == y.map(f32::to_bits))
    };
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut extend = false;
    for start in (0..count).step_by(RUN) {
        let range = start..(start + RUN).min(count);
        if same(&p[range.clone()], &positions[range.clone()]) && same(&n[range.clone()], &normals[range.clone()]) {
            extend = false;
        } else {
            match runs.last_mut() {
                Some(last) if extend => last.end = range.end,
                _ => runs.push(range),
            }
            extend = true;
        }
    }
    Some(runs)
}

/// Edits vertices `range` of `handle`'s mesh in place with `edit`, which
/// must keep the mesh's structure (attributes, vertex count, indices) and
/// change no vertex outside `range`. When `stream` is given and the mesh is
/// uploaded, the asset is edited without a change event and only `range` is
/// written over its GPU buffer, as [`replace`] does for a dent: the render
/// world neither re-prepares nor re-uploads the whole mesh, and Bevy does not
/// revisit every mesh entity nor re-check every material's entities for
/// specialization that frame (main-thread budget, docs/PERFORMANCE.md "Main
/// thread per system"). Otherwise the asset is edited with its change event.
/// Either way `centre` (the local centre of the drawn vertices' bounds)
/// becomes the transparent sort centre of every entity drawing the mesh. The
/// same conditions as [`replace`] hold: nothing that needs the change event
/// may draw the mesh, and the caller keeps the drawing entities' `Aabb`
/// current. Returns whether it streamed.
pub(crate) fn edit_span(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    range: Range<usize>,
    stream: Option<&MeshStream>,
    centre: Vec3,
    edit: impl FnOnce(&mut Mesh),
) -> bool {
    let streamed = match stream {
        Some(stream) if meshes.get(handle).is_some_and(crate::frame_split::uploaded) => {
            let Some(mesh) = meshes.get_mut_untracked(handle) else {
                return false;
            };
            edit(mesh);
            let stride = VertexLayout::of(mesh).stride;
            stream.write_at(handle.id(), range.start as u32, stride, |bytes| {
                pack_vertices(mesh, range.clone(), bytes);
            });
            true
        }
        _ => {
            if let Some(mut mesh) = meshes.get_mut(handle) {
                edit(&mut mesh);
            }
            false
        }
    };
    if let Some(stream) = stream {
        stream.mesh_sort_centre(handle.id(), centre);
    }
    streamed
}

/// Little-endian f32 components at `at` (wgpu vertex data).
pub(crate) fn put<const N: usize>(bytes: &mut [u8], at: usize, value: [f32; N]) {
    for (k, v) in value.into_iter().enumerate() {
        bytes[at + 4 * k..at + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// One billboard: corners in draw order, a normal per corner and one colour.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Quad {
    pub positions: [[f32; 3]; 4],
    pub normals: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub colour: [f32; 4],
}

/// Unused capacity: zero-area quads, which draw nothing.
const PAD: Quad = Quad {
    positions: [[0.; 3]; 4],
    normals: [[0., 1., 0.]; 4],
    uvs: [[0.; 2]; 4],
    colour: [0.; 4],
};

/// A billboard mesh (POSITION, NORMAL, UV_0, COLOR, u32 indices) whose asset
/// holds `capacity` quads: the drawn ones first, then zero-area padding, so
/// the picture is that of the drawn quads alone. The asset is replaced only
/// when the quads outgrow it; otherwise their vertices are streamed.
#[derive(Default)]
pub(crate) struct QuadMesh {
    capacity: usize,
    layout: Option<VertexLayout>,
}

impl QuadMesh {
    /// `triangles`: the two triangles of quad corners 0..4.
    pub(crate) fn update(
        &mut self,
        quads: &[Quad],
        triangles: [u32; 6],
        mesh: &Handle<Mesh>,
        meshes: &mut Assets<Mesh>,
        stream: &MeshStream,
    ) {
        if quads.len() > self.capacity {
            // AUTHORED headroom, so the asset is rarely replaced again.
            self.capacity = quads.len() + quads.len() / 4;
            let asset = quad_mesh(quads, self.capacity, triangles);
            self.layout = Some(VertexLayout::of(&asset));
            if let Some(mut target) = meshes.get_mut(mesh) {
                *target = asset;
            }
        } else if let Some(layout) = &self.layout {
            stream.write(mesh.id(), |bytes| {
                pack_quads(quads, self.capacity, layout, bytes)
            });
        }
    }
}

fn padded(quads: &[Quad], capacity: usize) -> impl Iterator<Item = &Quad> {
    quads
        .iter()
        .chain(std::iter::repeat_n(&PAD, capacity.saturating_sub(quads.len())))
}

fn quad_mesh(quads: &[Quad], capacity: usize, triangles: [u32; 6]) -> Mesh {
    let mut positions = Vec::with_capacity(capacity * 4);
    let mut normals = Vec::with_capacity(capacity * 4);
    let mut uvs = Vec::with_capacity(capacity * 4);
    let mut colours = Vec::with_capacity(capacity * 4);
    let mut indices = Vec::with_capacity(capacity * 6);
    for q in padded(quads, capacity) {
        let base = positions.len() as u32;
        positions.extend(q.positions);
        normals.extend(q.normals);
        uvs.extend(q.uvs);
        colours.extend([q.colour; 4]);
        indices.extend(triangles.map(|k| base + k));
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// The packed vertex bytes of `quad_mesh(quads, capacity, _)`.
fn pack_quads(quads: &[Quad], capacity: usize, layout: &VertexLayout, bytes: &mut Vec<u8>) {
    let at = |attribute| layout.offset(attribute).expect("billboard attribute");
    let (p, n, uv, c) = (
        at(Mesh::ATTRIBUTE_POSITION),
        at(Mesh::ATTRIBUTE_NORMAL),
        at(Mesh::ATTRIBUTE_UV_0),
        at(Mesh::ATTRIBUTE_COLOR),
    );
    let start = bytes.len();
    bytes.resize(start + capacity * 4 * layout.stride, 0);
    let mut vertex = start;
    for q in padded(quads, capacity) {
        for k in 0..4 {
            put(bytes, vertex + p, q.positions[k]);
            put(bytes, vertex + n, q.normals[k]);
            put(bytes, vertex + uv, q.uvs[k]);
            put(bytes, vertex + c, q.colour);
            vertex += layout.stride;
        }
    }
}

/// A mesh rebuilt every frame with a varying number of triangles (the
/// minimap's route ribbon, a crowd camera flash). Replacing its asset each
/// frame sends an `AssetEvent::Modified`, and any such event makes Bevy's
/// `mark_3d_meshes_as_changed_if_their_assets_changed`, `calculate_bounds`
/// and every material's specialization check visit all mesh entities that
/// frame (F854). The asset instead holds the triangles unindexed, padded with
/// zero-area triangles to a capacity, and later frames stream their vertices
/// over it; it is replaced only when the triangles outgrow it or the
/// attribute set changes. The entity's own bounds are not kept up to date,
/// so it must not be frustum culled (`NoFrustumCulling`).
#[derive(Default)]
pub(crate) struct SoupMesh {
    /// Vertices the asset holds (a multiple of 3).
    capacity: usize,
    layout: Option<VertexLayout>,
    asset: Option<AssetId<Mesh>>,
}

impl SoupMesh {
    /// Shows the triangle list `mesh` through `handle` on `entity`, sorted
    /// as the plain asset would be. Returns a new handle when `handle` has no
    /// asset yet. Without a stream the padded asset is replaced every time.
    pub(crate) fn update(
        &mut self,
        mut mesh: Mesh,
        handle: &Handle<Mesh>,
        entity: Entity,
        meshes: &mut Assets<Mesh>,
        stream: Option<&MeshStream>,
    ) -> Option<Handle<Mesh>> {
        use bevy::camera::primitives::MeshAabb;
        let centre = mesh.compute_aabb().map_or(Vec3::ZERO, |aabb| aabb.center.into());
        // Same triangles in the same order, each with its own vertices.
        mesh.duplicate_vertices();
        let count = mesh.count_vertices();
        let layout = VertexLayout::of(&mesh);
        let fits = count <= self.capacity
            && self.layout.as_ref() == Some(&layout)
            && self.asset == Some(handle.id())
            && meshes.contains(handle);
        let added = match stream {
            Some(stream) if fits => {
                stream.write(handle.id(), |bytes| {
                    let start = bytes.len();
                    pack_vertices(&mesh, 0..count, bytes);
                    bytes.resize(start + self.capacity * layout.stride, 0);
                });
                None
            }
            _ => {
                if !fits {
                    // AUTHORED headroom, so the asset is rarely replaced again.
                    self.capacity = (count + count / 4).max(3).next_multiple_of(3);
                }
                if !pad_vertices(&mut mesh, self.capacity) {
                    // An attribute format padding does not cover: plain asset.
                    self.capacity = 0;
                }
                mesh.insert_indices(Indices::U32((0..mesh.count_vertices() as u32).collect()));
                self.layout = Some(layout);
                if meshes.contains(handle) {
                    if let Some(mut target) = meshes.get_mut(handle) {
                        *target = mesh;
                    }
                    self.asset = Some(handle.id());
                    None
                } else {
                    let added = meshes.add(mesh);
                    self.asset = Some(added.id());
                    Some(added)
                }
            }
        };
        if let Some(stream) = stream {
            stream.sort_centre(entity, centre);
        }
        added
    }
}

/// Extends every attribute of `mesh` with zero vertices up to `count`, as
/// zero bytes in the packed buffer. False for a format it does not cover.
fn pad_vertices(mesh: &mut Mesh, count: usize) -> bool {
    use bevy::mesh::VertexAttributeValues as V;
    mesh.attributes_mut().all(|(_, values)| {
        match values {
            V::Float32(v) => v.resize(count, 0.),
            V::Float32x2(v) => v.resize(count, [0.; 2]),
            V::Float32x3(v) => v.resize(count, [0.; 3]),
            V::Float32x4(v) => v.resize(count, [0.; 4]),
            V::Uint32(v) => v.resize(count, 0),
            V::Uint32x4(v) => v.resize(count, [0; 4]),
            V::Unorm8x4(v) => v.resize(count, [0; 4]),
            _ => return false,
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Centres of a despawned entity and of an unloaded mesh go; those of
    /// living, disabled and not yet prepared ones stay.
    #[test]
    fn centres_of_things_that_are_gone_are_dropped() {
        use bevy::{ecs::entity_disabling::Disabled, render::MainWorld};
        let mut main = MainWorld::default();
        let entities = [main.spawn_empty().id(), main.spawn(Disabled).id(), main.spawn_empty().id()];
        let mut assets = Assets::<Mesh>::default();
        let new = || Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let meshes = [assets.add(new()), assets.add(new())].map(|h| h.id());
        assets.remove(meshes[1]);
        main.insert_resource(assets);
        main.despawn(entities[2]);
        // The same place in the entity list, used again.
        let again = main.spawn_empty().id();
        let mut render = World::new();
        render.insert_resource(main);
        render.insert_resource(Centres {
            entities: entities.into_iter().map(|e| (e, Vec3::ONE)).collect(),
            meshes: meshes.into_iter().map(|m| (m, Vec3::ONE)).collect(),
            ..default()
        });
        let mut schedule = bevy::ecs::schedule::Schedule::default();
        schedule.add_systems(prune);
        for _ in 1..PRUNE_FRAMES {
            schedule.run(&mut render);
        }
        assert_eq!(render.resource::<Centres>().entities.len(), 3);
        schedule.run(&mut render);
        let centres = render.resource::<Centres>();
        let mut left: Vec<Entity> = centres.entities.keys().copied().collect();
        left.sort();
        let mut expected = entities[..2].to_vec();
        expected.sort();
        assert_eq!(left, expected);
        assert!(!left.contains(&again));
        assert_eq!(centres.meshes.keys().copied().collect::<Vec<_>>(), [meshes[0]]);
        assert_eq!(centres.dropped, 2);
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn gpu_extraction_retires_only_live_hidden_meshes_and_keeps_reappearances() {
        use bevy::{
            ecs::schedule::Schedule,
            pbr::{
                MeshesToReextractNextFrame, RenderMeshInstanceGpu, RenderMeshInstanceGpuQueue,
                RenderMeshInstanceGpuQueues, extract_meshes_for_gpu_building,
            },
            render::{MainWorld, sync_world::MainEntity, view::RenderVisibilityRanges},
        };
        bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        for gpu_culling in [false, true] {
            let mut main = MainWorld::default();
            if gpu_culling {
                main.spawn(Camera::default());
            }
            let hidden = main.spawn((Mesh3d::default(), ViewVisibility::HIDDEN)).id();
            let live = main.spawn((Mesh3d::default(), ViewVisibility::HIDDEN)).id();
            let mut instances = bevy::pbr::RenderMeshInstancesGpu::default();
            instances.insert(live.into(), RenderMeshInstanceGpu {
                shared: default(),
                gpu_specific: default(),
                render_layers: None,
            });
            let mut render = World::new();
            render.insert_resource(main);
            render.insert_resource(RenderMeshInstances::GpuBuilding(instances));
            render.init_resource::<RenderMeshInstanceGpuQueues>();
            render.init_resource::<RenderVisibilityRanges>();
            render.init_resource::<MeshesToReextractNextFrame>();
            let mut schedule = Schedule::default();
            schedule.add_systems(extract_meshes_for_gpu_building);
            let extract = |world: &mut World, schedule: &mut Schedule| {
                schedule.run(world);
                let mut removed = Vec::new();
                let mut changed = Vec::new();
                for queue in world.resource_mut::<RenderMeshInstanceGpuQueues>().iter_mut() {
                    match queue {
                        RenderMeshInstanceGpuQueue::None => {}
                        RenderMeshInstanceGpuQueue::CpuCulling { changed: items, removed: ids } => {
                            removed.extend_from_slice(ids);
                            changed.extend(items.iter().map(|item| item.0));
                        }
                        RenderMeshInstanceGpuQueue::GpuCulling {
                            changed_cpu_culling, changed_gpu_culling, removed: ids,
                        } => {
                            removed.extend_from_slice(ids);
                            changed.extend(changed_cpu_culling.iter().chain(changed_gpu_culling.iter()).map(|item| item.0));
                        }
                    }
                }
                (removed, changed)
            };
            assert_eq!(extract(&mut render, &mut schedule), (vec![MainEntity::from(live)], vec![]));
            render.resource_mut::<MainWorld>().entity_mut(hidden).insert(ViewVisibility::VISIBLE);
            assert_eq!(extract(&mut render, &mut schedule), (vec![], vec![MainEntity::from(hidden)]));
        }
    }

    #[test]
    fn upload_policy_keeps_both_controls() {
        for mac in [true, false] {
            assert_eq!(super::batch_uploads(mac, None), mac);
            assert!(super::batch_uploads(mac, Some("1")));
            assert!(!super::batch_uploads(mac, Some("0")));
        }
    }

    #[test]
    fn replace_streams_only_the_moved_runs_of_a_same_structure_mesh() {
        let n = 3 * RUN + 10;
        let mesh = |dent: f32, flip: bool| {
            let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
            let p: Vec<[f32; 3]> = (0..n)
                .map(|i| [i as f32, if (RUN + 5..RUN + 9).contains(&i) { dent } else { 0. }, 1.])
                .collect();
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
            m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; n]);
            let mut indices: Vec<u32> = (0..n as u32 - 1).collect();
            if flip {
                indices.swap(0, 1);
            }
            m.insert_indices(Indices::U32(indices));
            m
        };
        let mut meshes = Assets::<Mesh>::default();
        let handle = meshes.add(mesh(0., false));
        let stream = MeshStream::default();
        // One run of RUN vertices moved: only it is queued, at its place.
        let dented = mesh(-0.25, false);
        let packed = dented.create_packed_vertex_buffer_data();
        let stride = VertexLayout::of(&dented).stride;
        assert!(replace(&mut meshes, &handle, dented.clone(), Some(&stream), Vec3::ONE));
        assert_eq!(stream.queued(handle.id()).as_deref(), Some(&packed[RUN * stride..2 * RUN * stride]));
        // Every entity drawing the mesh (a part and its reflection overlay)
        // sorts by the new centre.
        assert_eq!(stream.queued_mesh_centre(handle.id()), Some(Vec3::ONE));
        let kept = meshes.get(&handle).expect("mesh");
        assert_eq!(kept.attribute(Mesh::ATTRIBUTE_POSITION), dented.attribute(Mesh::ATTRIBUTE_POSITION));
        // Another structure (or no stream): the asset is replaced.
        let quiet = MeshStream::default();
        assert!(!replace(&mut meshes, &handle, mesh(-0.5, true), Some(&quiet), Vec3::Y));
        assert_eq!(quiet.queued(handle.id()), None);
        // A replaced asset sets the centre too, so a later stream of it never
        // sorts by an older one.
        assert_eq!(quiet.queued_mesh_centre(handle.id()), Some(Vec3::Y));
        assert_eq!(meshes.get(&handle).expect("mesh").indices(), mesh(0., true).indices());
        assert!(!replace(&mut meshes, &handle, mesh(0., true), None, Vec3::ONE));
    }

    #[test]
    fn replace_vertices_writes_what_replace_of_the_whole_mesh_writes() {
        let n = 4 * RUN + 10;
        let mesh = |dent: f32, normal: f32| {
            let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
            let moved = |i: usize| (RUN + 5..RUN + 9).contains(&i) || i == 3 * RUN + 1;
            let p: Vec<[f32; 3]> = (0..n).map(|i| [i as f32, if moved(i) { dent } else { 0. }, 1.]).collect();
            let normals: Vec<[f32; 3]> = (0..n).map(|i| [0., 1., if i == 2 * RUN { normal } else { 0. }]).collect();
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
            m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            m.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.5f32, 0.25]; n]);
            m.insert_indices(Indices::U32((0..n as u32 - 1).collect()));
            m
        };
        let parts = |m: &Mesh| {
            use bevy::mesh::VertexAttributeValues::Float32x3;
            match (m.attribute(Mesh::ATTRIBUTE_POSITION), m.attribute(Mesh::ATTRIBUTE_NORMAL)) {
                (Some(Float32x3(p)), Some(Float32x3(n))) => (p.clone(), n.clone()),
                _ => unreachable!(),
            }
        };
        // Runs 1 and 3 moved, run 2 only in a normal's sign bit (-0.0): bytes
        // differ, so both ways stream runs 1..4 merged, as one write.
        for (stream_it, uploaded) in [(true, true), (true, false), (false, true)] {
            let usage = if uploaded { RenderAssetUsages::default() } else { RenderAssetUsages::MAIN_WORLD };
            let (mut whole, mut edited) = (Assets::<Mesh>::default(), Assets::<Mesh>::default());
            let mut start = mesh(0., 0.);
            start.asset_usage = usage;
            let (a, b) = (whole.add(start.clone()), edited.add(start));
            let mut next = mesh(-0.25, -0.);
            next.asset_usage = usage;
            let (sa, sb) = (MeshStream::default(), MeshStream::default());
            let (sa, sb) = if stream_it { (Some(&sa), Some(&sb)) } else { (None, None) };
            let (p, normals) = parts(&next);
            if stream_it {
                // A swap made ahead writes the same.
                let (mut ahead, stream) = (Assets::<Mesh>::default(), MeshStream::default());
                let c = ahead.add(edited.get(&b).unwrap().clone());
                let swap = Swap::new(ahead.get(&c), p.clone(), normals.clone(), Vec3::ONE);
                let mut again = Assets::<Mesh>::default();
                let d = again.add(ahead.get(&c).unwrap().clone());
                let direct = MeshStream::default();
                let streamed = replace_vertices(&mut again, &d, p.clone(), normals.clone(), Some(&direct), Vec3::ONE);
                assert_eq!(swap.publish(&mut ahead, &c, &stream), streamed);
                assert_eq!(stream.written(), direct.written());
                let (x, y) = (ahead.get(&c).unwrap(), again.get(&d).unwrap());
                assert_eq!(x.create_packed_vertex_buffer_data(), y.create_packed_vertex_buffer_data());
            }
            let streamed = replace(&mut whole, &a, next, sa, Vec3::ONE);
            assert_eq!(replace_vertices(&mut edited, &b, p, normals, sb, Vec3::ONE), streamed);
            assert_eq!(streamed, stream_it && uploaded);
            if let (Some(sa), Some(sb)) = (sa, sb) {
                assert_eq!(sb.queued(b.id()), sa.queued(a.id()));
                assert_eq!(sb.queued_mesh_centre(b.id()), Some(Vec3::ONE));
                let writes = |s: &MeshStream| s.0.lock().unwrap().meshes.iter().map(|(_, r, at)| (r.clone(), *at)).collect::<Vec<_>>();
                assert_eq!(writes(sb), writes(sa));
                if streamed {
                    let stride = VertexLayout::of(edited.get(&b).unwrap()).stride;
                    assert_eq!(writes(sb), vec![(0..3 * RUN * stride, Some((RUN as u32, stride)))]);
                }
            }
            let (x, y) = (whole.get(&a).unwrap(), edited.get(&b).unwrap());
            assert_eq!(x.create_packed_vertex_buffer_data(), y.create_packed_vertex_buffer_data());
            assert_eq!(x.asset_usage, y.asset_usage);
        }
    }

    #[test]
    fn edit_span_streams_the_span_without_a_change_event() {
        let n = 12;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0f32, 0., 0.]; n]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 1., 0.]; n]);
        mesh.insert_indices(Indices::U32((0..n as u32).collect()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>();
        let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        app.update();
        // Mesh events sent by the next update.
        let modified = |app: &mut App| {
            app.update();
            let events = app.world().resource::<Messages<AssetEvent<Mesh>>>();
            events.iter_current_update_messages().any(|e| matches!(e, AssetEvent::Modified { .. }))
        };
        assert!(!modified(&mut app));
        let span = 4..7;
        let lift = |mesh: &mut Mesh| {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            else {
                unreachable!()
            };
            for v in &mut p[4..7] {
                v[1] = 2.;
            }
        };
        let stream = MeshStream::default();
        let centre = Vec3::new(0., 1., 0.);
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        assert!(edit_span(&mut meshes, &handle, span.clone(), Some(&stream), centre, lift));
        let edited = meshes.get(&handle).unwrap();
        let packed = edited.create_packed_vertex_buffer_data();
        let stride = VertexLayout::of(edited).stride;
        // The span's packed bytes go to the GPU at their place ...
        assert_eq!(
            stream.queued(handle.id()).as_deref(),
            Some(&packed[span.start * stride..span.end * stride])
        );
        assert_eq!(stream.queued_mesh_centre(handle.id()), Some(centre));
        // ... and the asset changed without an event.
        assert!(!modified(&mut app), "a streamed edit sends no Modified");
        // Without a stream the asset is edited with its change event.
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        assert!(!edit_span(&mut meshes, &handle, span, None, centre, lift));
        assert!(modified(&mut app));
    }

    #[test]
    fn streamed_quads_equal_the_padded_asset() {
        let quads: Vec<_> = (0..3)
            .map(|i| Quad {
                positions: std::array::from_fn(|k| [i as f32, k as f32 * 0.5, -1.25]),
                normals: std::array::from_fn(|k| [0.1, 0.9 - k as f32 * 0.25, 0.2]),
                uvs: std::array::from_fn(|k| [k as f32 * 0.25, 1. - i as f32 * 0.125]),
                colour: [1., 0.5, 0.25, 0.75 - i as f32 * 0.25],
            })
            .collect();
        let mesh = quad_mesh(&quads, 5, [0, 1, 2, 2, 1, 3]);
        assert_eq!(mesh.count_vertices(), 20);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("u32 indices")
        };
        assert_eq!(indices[6..12], [4, 5, 6, 6, 5, 7]);
        let layout = VertexLayout::of(&mesh);
        let mut bytes = vec![7];
        pack_quads(&quads, 5, &layout, &mut bytes);
        assert_eq!(bytes[0], 7);
        assert_eq!(&bytes[1..], mesh.create_packed_vertex_buffer_data());
        // Fewer quads later: the rest of the capacity is zero-area padding.
        let mut fewer = Vec::new();
        pack_quads(&quads[..1], 5, &layout, &mut fewer);
        let padded = quad_mesh(&quads[..1], 5, [0, 1, 2, 2, 1, 3]);
        assert_eq!(fewer, padded.create_packed_vertex_buffer_data());
    }

    #[test]
    fn quad_mesh_grows_once_then_streams() {
        let mut meshes = Assets::<Mesh>::default();
        let handle = meshes.add(quad_mesh(&[], 0, [0, 1, 2, 0, 2, 3]));
        let stream = MeshStream::default();
        let mut quads = QuadMesh::default();
        let one = [PAD; 4].map(|q| Quad { colour: [1.; 4], ..q });
        quads.update(&one, [0, 1, 2, 0, 2, 3], &handle, &mut meshes, &stream);
        assert_eq!(meshes.get(&handle).unwrap().count_vertices(), 20);
        assert!(stream.queued(handle.id()).is_none());
        quads.update(&one[..2], [0, 1, 2, 0, 2, 3], &handle, &mut meshes, &stream);
        assert_eq!(meshes.get(&handle).unwrap().count_vertices(), 20);
        assert_eq!(stream.queued(handle.id()).unwrap().len(), 20 * (12 + 12 + 8 + 16));
    }

    #[test]
    fn padding_moves_the_sort_centre_so_it_is_queued_separately() {
        use bevy::camera::primitives::MeshAabb;
        let quad = Quad {
            positions: [[10., 2., -30.], [12., 2., -30.], [12., 4., -30.], [10., 4., -30.]],
            ..PAD
        };
        let centre = |mesh: Mesh| Vec3::from(mesh.compute_aabb().unwrap().center);
        let drawn = centre(quad_mesh(&[quad], 1, [0, 1, 2, 0, 2, 3]));
        assert_eq!(drawn, Vec3::new(11., 3., -30.));
        // Bevy sorts blended meshes by this centre: the padding at the origin
        // moves it, which reordered the smoke groups (F394).
        assert_ne!(centre(quad_mesh(&[quad], 4, [0, 1, 2, 0, 2, 3])), drawn);
        let stream = MeshStream::default();
        let entity = Entity::from_raw_u32(7).unwrap();
        stream.sort_centre(entity, drawn);
        assert_eq!(stream.queued_centre(entity), Some(drawn));
    }

    /// The ground's layers come before everything that stands on it, however
    /// near, in the order they lie on each other; the haze of a far light shaft
    /// then lies over a near painted line.
    #[test]
    fn what_lies_on_the_ground_is_sorted_first() {
        use GroundLayer::*;
        // View depths as Bevy sorts them: ahead is negative, drawn from the lowest up.
        let (near, far) = (-1., -3000.);
        let order = [Decal, Mark, Water, Grass].map(|layer| (far + layer.bias(), near + layer.bias()));
        assert!(order.windows(2).all(|w| w[0].1 < w[1].0), "{order:?}");
        assert!(order[3].1 < far, "a far shaft comes after the nearest grass");

        let mut app = App::new();
        app.init_resource::<MeshStream>().add_systems(PostUpdate, send_ground);
        let line = app.world_mut().spawn(Decal).id();
        app.world_mut().spawn(Name::new("shaft"));
        app.update();
        app.update();
        let stream = app.world().resource::<MeshStream>();
        assert_eq!(stream.0.lock().unwrap().ground, [(line, Decal)], "sent once");
    }

    /// Any span of a mesh packs to the bytes Bevy packs for the whole mesh,
    /// after what the buffer held before.
    #[test]
    fn packed_spans_match_bevy_packing() {
        let count = 2 * BLOCK + 7;
        let at = |i: usize, k: usize| (i * 31 + k * 7) as f32 * 0.37 - 5.;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, (0..count).map(|i| [at(i, 0), at(i, 1), at(i, 2)]).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, (0..count).map(|i| [at(i, 3), at(i, 4), at(i, 5)]).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, (0..count).map(|i| [at(i, 6), at(i, 7)]).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, (0..count).map(|i| [at(i, 8), at(i, 9), at(i, 10), 1.]).collect::<Vec<_>>());
        let small = |id, format| bevy::mesh::MeshVertexAttribute::new("Test", id, format);
        use bevy::render::render_resource::VertexFormat;
        mesh.insert_attribute(small(0x7000_0001, VertexFormat::Float32), (0..count).map(|i| at(i, 11)).collect::<Vec<_>>());
        mesh.insert_attribute(
            small(0x7000_0002, VertexFormat::Unorm8x2),
            bevy::mesh::VertexAttributeValues::Unorm8x2((0..count).map(|i| [i as u8, (i / 3) as u8]).collect()),
        );
        let stride = VertexLayout::of(&mesh).stride;
        assert_eq!(stride, 12 + 12 + 8 + 16 + 4 + 2);
        let whole = mesh.create_packed_vertex_buffer_data();
        for range in [0..count, 0..1, 3..BLOCK, 5..BLOCK + 5, 1..count, count - 1..count, 9..9, count..count] {
            let mut bytes = vec![0xA5; 3];
            pack_vertices(&mesh, range.clone(), &mut bytes);
            assert_eq!(bytes[..3], [0xA5; 3]);
            assert!(bytes[3..] == whole[range.start * stride..range.end * stride], "{range:?}");
        }
    }

    #[test]
    fn layout_and_put_match_bevy_packing() {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        // Inserted out of id order on purpose.
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.5f32, 0.25, 1., 0.75]; 3]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.1f32, 0.9]; 3]);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[1f32, 2., 3.], [4., 5., 6.], [-7., 8.5, 9.]],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 1., 0.]; 3]);
        mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        let layout = VertexLayout::of(&mesh);
        assert_eq!(layout.stride, 12 + 12 + 8 + 16);
        let mut bytes = vec![0; 3 * layout.stride];
        let positions = [[1f32, 2., 3.], [4., 5., 6.], [-7., 8.5, 9.]];
        for (i, p) in positions.into_iter().enumerate() {
            let at = i * layout.stride;
            put(&mut bytes, at + layout.offset(Mesh::ATTRIBUTE_POSITION).unwrap(), p);
            put(&mut bytes, at + layout.offset(Mesh::ATTRIBUTE_NORMAL).unwrap(), [0., 1., 0.]);
            put(&mut bytes, at + layout.offset(Mesh::ATTRIBUTE_UV_0).unwrap(), [0.1, 0.9]);
            put(
                &mut bytes,
                at + layout.offset(Mesh::ATTRIBUTE_COLOR).unwrap(),
                [0.5, 0.25, 1., 0.75],
            );
        }
        assert_eq!(bytes, mesh.create_packed_vertex_buffer_data());
        assert_eq!(layout.offset(Mesh::ATTRIBUTE_UV_1), None);
    }

    #[test]
    fn soup_mesh_streams_the_same_triangles_and_sort_centre() {
        use bevy::camera::primitives::MeshAabb;
        let fan = |n: usize, z: f32| {
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
            let positions: Vec<[f32; 3]> =
                (0..n).map(|k| [k as f32, (k * k) as f32 * 0.5, z]).collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 0., 1.]; n]);
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.25f32, 0.5]; n]);
            let indices = (1..n as u16 - 1).flat_map(|k| [0, k, k + 1]).collect();
            mesh.insert_indices(Indices::U16(indices));
            mesh
        };
        let mut meshes = Assets::<Mesh>::default();
        let stream = MeshStream::default();
        let entity = Entity::from_raw_u32(3).unwrap();
        let mut soup = SoupMesh::default();
        // No asset yet: one is added, padded to the capacity.
        let handle = soup
            .update(fan(6, -2.), &Handle::default(), entity, &mut meshes, Some(&stream))
            .expect("added");
        let asset = meshes.get(&handle).unwrap();
        // Four triangles, 12 vertices, 15 with the headroom.
        assert_eq!(asset.count_vertices(), 15);
        let mut plain = fan(6, -2.);
        let centre = Vec3::from(plain.compute_aabb().unwrap().center);
        assert_eq!(stream.queued_centre(entity), Some(centre));
        plain.duplicate_vertices();
        let bytes = plain.create_packed_vertex_buffer_data();
        assert_eq!(asset.create_packed_vertex_buffer_data()[..bytes.len()], bytes[..]);
        // Fewer triangles: streamed over the same asset, the rest zero.
        assert!(soup.update(fan(4, -3.), &handle, entity, &mut meshes, Some(&stream)).is_none());
        let mut fewer = fan(4, -3.);
        fewer.duplicate_vertices();
        let mut expected = fewer.create_packed_vertex_buffer_data();
        expected.resize(15 * VertexLayout::of(&fewer).stride, 0);
        assert_eq!(stream.queued(handle.id()), Some(expected));
        assert_eq!(meshes.get(&handle).unwrap().count_vertices(), 15);
        // More than the capacity: the asset is replaced.
        soup.update(fan(9, -1.), &handle, entity, &mut meshes, Some(&stream));
        assert_eq!(meshes.get(&handle).unwrap().count_vertices(), 27);
    }
}
