//! Rasterize selected silhouettes into a transient 4x coverage target.
//! Scene colour, depth, normals, motion, and the optical passes stay 1x.
use super::*;
use bevy::{camera::primitives::Aabb, mesh::VertexAttributeValues};
use std::sync::Arc;

const MASK: Handle<Shader> = uuid_handle!("d85eec2e-f1c3-418e-9404-52b555884ae5");

#[derive(Component)]
pub(crate) enum Part {
    Wing,
    Wire,
    Posts(Vec<[u32; 3]>),
}

fn positions(mesh: &Mesh) -> Option<&[[f32; 3]]> {
    match mesh.attribute(Mesh::ATTRIBUTE_POSITION)? {
        VertexAttributeValues::Float32x3(p) => Some(p),
        _ => None,
    }
}

fn indices(mesh: &Mesh, len: usize, mut visit: impl FnMut([u32; 3])) {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    if let Some(ix) = mesh.indices() {
        let mut it = ix.iter();
        while let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) {
            visit([a as u32, b as u32, c as u32]);
        }
    } else {
        for i in (0..len.saturating_sub(2) as u32).step_by(3) {
            visit([i, i + 1, i + 2]);
        }
    }
}

fn triangle(p: &[[f32; 3]], [a, b, c]: [u32; 3]) -> Option<[Vec3; 3]> {
    Some(
        [
            *p.get(a as usize)?,
            *p.get(b as usize)?,
            *p.get(c as usize)?,
        ]
        .map(Vec3::from_array),
    )
}

// Test individual faces, since a single scenery draw may include many posts.
fn upright([a, b, c]: [Vec3; 3]) -> bool {
    let span = a.max(b).max(c) - a.min(b).min(c);
    let width = span.xz().length();
    span.y >= 2. && width <= 0.20 && span.y >= width * 12.
}

pub(crate) fn posts(mesh: &Mesh, placement: Mat4, bounds: &Aabb) -> Option<Part> {
    if placement
        .row(1)
        .truncate()
        .abs()
        .dot(bounds.half_extents.into())
        < 1.0
    {
        return None;
    }
    let p = positions(mesh)?;
    let mut list = Vec::new();
    indices(mesh, p.len(), |ix| {
        if let Some(t) = triangle(p, ix)
            && upright(t.map(|v| placement.transform_point3(v)))
        {
            list.push(ix);
        }
    });
    (!list.is_empty()).then_some(Part::Posts(list))
}

#[derive(Default, Component, ExtractComponent, Clone)]
pub(crate) struct Frame(Arc<Vec<u8>>);

fn outside(p: [Vec4; 3]) -> bool {
    p.iter().any(|v| !v.is_finite())
        || p.iter().all(|v| v.x < -v.w)
        || p.iter().all(|v| v.x > v.w)
        || p.iter().all(|v| v.y < -v.w)
        || p.iter().all(|v| v.y > v.w)
        || p.iter().all(|v| v.z < 0.)
        || p.iter().all(|v| v.z > v.w)
}

fn project(
    mut views: Query<(&Camera, &GlobalTransform, &mut Frame)>,
    parts: Query<(
        &Part,
        &Mesh3d,
        &GlobalTransform,
        &InheritedVisibility,
        &Aabb,
    )>,
    meshes: Res<Assets<Mesh>>,
    mut reported: Local<[bool; 3]>,
) {
    for (camera, pose, mut frame) in &mut views {
        let clip = camera.clip_from_view() * pose.to_matrix().inverse();
        // Do not clone the previous upload if extraction still owns it.
        if Arc::get_mut(&mut frame.0).is_none() {
            frame.0 = Arc::new(Vec::with_capacity(frame.0.len()));
        }
        let data = Arc::make_mut(&mut frame.0);
        data.clear();
        let mut counts = [0usize; 3];
        for (part, mesh, transform, visible, bounds) in &parts {
            if !visible.get() {
                continue;
            }
            let model = transform.to_matrix();
            let m = clip * model;
            let centre = m * Vec3::from(bounds.center).extend(1.);
            let extent = Vec3::from(bounds.half_extents);
            // Limit the experiment to nearby posts. The usual distant LOD
            // may no longer correspond to the same triangles.
            if matches!(part, Part::Posts(_))
                && centre.w - m.row(3).truncate().abs().dot(extent) > 180.
            {
                continue;
            }
            // Reject off-camera batches before touching their vertex data.
            if [
                m.row(3) + m.row(0),
                m.row(3) - m.row(0),
                m.row(3) + m.row(1),
                m.row(3) - m.row(1),
            ]
            .iter()
            .zip([
                centre.w + centre.x,
                centre.w - centre.x,
                centre.w + centre.y,
                centre.w - centre.y,
            ])
            .any(|(plane, d)| d < -plane.truncate().abs().dot(extent))
            {
                continue;
            }
            let Some(mesh) = meshes.get(mesh) else {
                continue;
            };
            let Some(p) = positions(mesh) else {
                continue;
            };
            let kind = match part {
                Part::Wing => 0,
                Part::Wire => 1,
                Part::Posts(_) => 2,
            };
            let mut append = |ix| {
                let Some(t) = triangle(p, ix) else {
                    return;
                };
                let q = t.map(|v| m * v.extend(1.));
                if outside(q) || (kind == 2 && q.iter().all(|v| v.w > 180.)) {
                    return;
                }
                counts[kind] += 1;
                for v in q {
                    for x in v.to_array() {
                        data.extend_from_slice(&x.to_ne_bytes());
                    }
                    data.extend_from_slice(&(kind as u32).to_ne_bytes());
                }
            };
            if let Part::Posts(ix) = part {
                for &face in ix {
                    append(face);
                }
            } else {
                indices(mesh, p.len(), append);
            }
        }
        for (i, n) in counts.into_iter().enumerate() {
            if n > 0 && !reported[i] {
                reported[i] = true;
                println!(
                    "spatial_selective part={} visible_triangles={n}",
                    ["wing", "aerial", "posts"][i]
                );
            }
        }
    }
}

#[derive(Resource)]
pub(super) struct Pass {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
    targets: Option<(UVec2, TextureView, TextureView)>,
}

pub(super) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            MASK.id(),
            Shader::from_wgsl(include_str!("thin.wgsl"), "thin.wgsl"),
        )
        .expect("unique coverage shader");
    app.add_plugins(ExtractComponentPlugin::<Frame>::default())
        .add_systems(Last, project);
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, prepare);
}

fn prepare(mut commands: Commands, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "thin scene depth",
        &BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, binding_types::texture_depth_2d()),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("Spatial selective 4x".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: MASK,
            entry_point: Some("projected".into()),
            buffers: vec![bevy::mesh::VertexBufferLayout::from_vertex_formats(
                VertexStepMode::Vertex,
                [VertexFormat::Float32x4, VertexFormat::Uint32],
            )],
            ..default()
        },
        fragment: Some(FragmentState {
            shader: MASK,
            entry_point: Some("coverage".into()),
            targets: vec![Some(ColorTargetState {
                format: COLOUR_FORMAT,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        multisample: MultisampleState {
            count: 4,
            ..default()
        },
        ..default()
    });
    commands.insert_resource(Pass {
        layout,
        pipeline,
        targets: None,
    });
}

impl Pass {
    pub(super) fn mask(
        &mut self,
        frame: &Frame,
        size: UVec2,
        depth: &TextureView,
        cache: &PipelineCache,
        ctx: &mut RenderContext,
    ) -> Option<TextureView> {
        if frame.0.is_empty()
            || size.x > depth.texture().width()
            || size.y > depth.texture().height()
        {
            return None;
        }
        let pipeline = cache.get_render_pipeline(self.pipeline)?;
        let device = ctx.render_device();
        if self.targets.as_ref().is_none_or(|t| t.0 != size) {
            let samples = device
                .create_texture(&TextureDescriptor {
                    label: Some("thin 4x transient"),
                    size: Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 4,
                    dimension: TextureDimension::D2,
                    format: COLOUR_FORMAT,
                    usage: TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&default());
            self.targets = Some((
                size,
                samples,
                stage_texture(device, "thin resolve", size, COLOUR_FORMAT),
            ));
        }
        let (_, samples, resolved) = self.targets.as_ref()?;
        let vertices = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("thin clip vertices"),
            contents: frame.0.as_slice(),
            usage: BufferUsages::VERTEX,
        });
        let group = device.create_bind_group(
            "thin scene depth",
            &cache.get_bind_group_layout(&self.layout),
            &BindGroupEntries::single(depth),
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("thin 4x coverage"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: samples,
                resolve_target: Some(resolved),
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(bevy::color::LinearRgba::NONE.into()),
                    store: StoreOp::Discard,
                },
            })],
            ..default()
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw(0..(frame.0.len() / 20) as u32, 0..1);
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            println!(
                "spatial_selective active=true geometry_samples=1 mask_samples=4 size={}x{}",
                size.x, size.y
            )
        });
        Some(resolved.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn posts_require_a_long_narrow_vertical_face() {
        assert!(upright([Vec3::ZERO, Vec3::Y * 3., Vec3::X * 0.06]));
        assert!(!upright([Vec3::ZERO, Vec3::Y, Vec3::X]));
        assert!(!upright([Vec3::ZERO, Vec3::Y * 0.1, Vec3::X * 0.01]));
    }
    #[test]
    fn merged_draw_keeps_only_post_indices() {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0f32, 0., 0.], [0.05, 0., 0.], [0., 3., 0.], [5., 0., 0.]],
        );
        mesh.insert_indices(bevy::mesh::Indices::U16(vec![0, 1, 2, 0, 2, 3]));
        let bounds = Aabb::from_min_max(Vec3::ZERO, Vec3::new(5., 3., 0.));
        let Some(Part::Posts(selected)) = posts(&mesh, Mat4::IDENTITY, &bounds) else {
            panic!("missing shaft")
        };
        assert_eq!(selected, vec![[0, 1, 2]]);
        assert!(
            posts(
                &mesh,
                Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
                &bounds
            )
            .is_none()
        );
    }
    #[test]
    fn crossing_faces_survive_clipping_and_invalid_indices_are_rejected() {
        let p = Vec4::new(0., 0., 0.5, 1.);
        assert!(!outside([p, p, p * 2. + Vec4::X * 5.]));
        assert!(outside([p + Vec4::X * 2.; 3]));
        assert!(triangle(&[[0.; 3]; 2], [0, 1, 2]).is_none());
    }
}
