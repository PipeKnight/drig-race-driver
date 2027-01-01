//! The shadows of the loading world (docs/FRONT_END_FLOW.md §2, "How the
//! original fills the mask here"). The world's spotlight, taken as a parallel
//! light along its axis, draws every surface, letter and board of the world
//! once more, as plain depth, into one picture: the near map in its left half,
//! the far map in its right one. `fe_spot.wgsl` holds both sides, the drawing
//! and the reading.
//!
//! The spotlight does not move, so the maps stay where they are and the
//! materials need nothing but the picture ([`Fe3dMaterial::shadow`],
//! `fe_world::Surface`). Without it they take the stand-in by distance: on the
//! phone, and with the player's shadows off.
//!
//! Every piece gets a twin for each map: a child with its mesh, on a layer
//! that only the light's camera sees. So it moves, hides and goes with its
//! piece.

use bevy::camera::{RenderTarget, visibility::{NoFrustumCulling, RenderLayers}};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureFormat};
use bevy::shader::ShaderRef;

use crate::fe_world::Surface;
use crate::fe3d::{Constants, Fe3dMaterial, PARTICLE};

/// The side of one map in texels: the original's at medium quality [D].
const SIDE: u32 = 1024;
/// The layer of the twins.
const LAYER: usize = 49;
const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("8f0a6c52-3f0e-4a7b-9d55-0c1f6c6f2a91");

/// Whether the loading world draws its shadows, by the player's setting.
/// `GRID_LOADING_SHADOWS=on|off` decides for comparisons.
pub(crate) fn wanted(shadows: bool) -> bool {
    match crate::dev::var("GRID_LOADING_SHADOWS").as_deref() {
        Ok("off") => false,
        Ok("on") => true,
        _ => shadows && !crate::mobile::enabled(),
    }
}

/// A piece seen from the light, in one of the two maps.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Caster {
    #[uniform(0)]
    light: CasterLight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
struct CasterLight {
    /// Where the spotlight stands, and the map: 0 near, 1 far.
    place: Vec4,
    /// The way back to it, a unit vector.
    toward: Vec4,
}

impl Material for Caster {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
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
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers =
            vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1)])?];
        // [O] The original's pass draws both sides.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The picture with both maps, and what draws into them.
#[derive(Resource)]
struct Maps {
    picture: Handle<Image>,
    casters: [Handle<Caster>; 2],
}

/// A piece's double in one map.
#[derive(Component)]
struct Twin;

/// Draws the shadows of the world whose lights are `light`.
pub(crate) fn install(app: &mut App, light: &Constants) -> Result<(), String> {
    if light.spot_light.w <= 0. {
        return Ok(());
    }
    app.add_plugins(MaterialPlugin::<Caster>::default());
    let world = app.world_mut();
    world
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(concat!(include_str!("fe_shadow.wgsl"), include_str!("fe_spot.wgsl")), "grid_fe_shadow.wgsl"))
        .map_err(|e| e.to_string())?;
    let picture = world.resource_mut::<Assets<Image>>().add(Image::new_target_texture(2 * SIDE, SIDE, TextureFormat::Rgba16Float, None));
    let casters = [0., 1.].map(|map| {
        let light = CasterLight { place: light.spot_place.truncate().extend(map), toward: light.spot_toward };
        world.resource_mut::<Assets<Caster>>().add(Caster { light })
    });
    world.spawn((
        Camera3d::default(),
        // Before the world's camera; an empty place is as far as can be.
        Camera { order: -20, clear_color: ClearColorConfig::Custom(Color::linear_rgba(1., 1., 0., 1.)), ..default() },
        RenderTarget::Image(picture.clone().into()),
        // The vertex program projects by itself.
        Projection::Orthographic(OrthographicProjection::default_3d()),
        bevy::camera::Hdr,
        Tonemapping::None,
        Msaa::Off,
        RenderLayers::layer(LAYER),
    ));
    app.insert_resource(Maps { picture, casters });
    app.add_systems(PostUpdate, (double, follow_meshes, hand_out).before(bevy::transform::TransformSystems::Propagate));
    Ok(())
}

type NewPiece = (With<Mesh3d>, Without<Twin>, Or<(Added<MeshMaterial3d<Fe3dMaterial>>, Added<MeshMaterial3d<Surface>>)>);

/// Doubles every new piece of the world. Dust casts nothing: it is light.
fn double(
    mut commands: Commands,
    maps: Res<Maps>,
    materials: Res<Assets<Fe3dMaterial>>,
    pieces: Query<(Entity, &Mesh3d, Option<&MeshMaterial3d<Fe3dMaterial>>), NewPiece>,
) {
    for (piece, mesh, material) in &pieces {
        if material.and_then(|m| materials.get(&m.0)).is_some_and(|m| m.values.a.y == PARTICLE as f32) {
            continue;
        }
        commands.entity(piece).with_children(|twins| {
            for caster in &maps.casters {
                twins.spawn((Twin, mesh.clone(), MeshMaterial3d(caster.clone()), RenderLayers::layer(LAYER), NoFrustumCulling));
            }
        });
    }
}

type Reshaped = (Changed<Mesh3d>, Without<Twin>);

/// A piece that changes its mesh (a number that counts) changes its twins'.
fn follow_meshes(pieces: Query<(&Mesh3d, &Children), Reshaped>, mut twins: Query<&mut Mesh3d, With<Twin>>) {
    for (mesh, children) in &pieces {
        for child in children.iter() {
            if let Ok(mut twin) = twins.get_mut(child) {
                twin.set_if_neq(mesh.clone());
            }
        }
    }
}

/// Every material of the world reads the maps; the pages need not know them.
fn hand_out(maps: Res<Maps>, mut letters: ResMut<Assets<Fe3dMaterial>>, mut surfaces: ResMut<Assets<Surface>>) {
    let without: Vec<_> = letters.iter().filter(|(_, m)| m.shadow != maps.picture).map(|(id, _)| id).collect();
    for id in without {
        if let Some(mut m) = letters.get_mut(id) {
            m.shadow = maps.picture.clone();
        }
    }
    let without: Vec<_> = surfaces.iter().filter(|(_, m)| m.shadow != maps.picture).map(|(id, _)| id).collect();
    for id in without {
        if let Some(mut m) = surfaces.get_mut(id) {
            m.shadow = maps.picture.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Vec3 = Vec3::new(-306.231, 201.382, 334.895);
    const TOWARD: Vec3 = Vec3::new(-0.498, 0.562, 0.661);

    /// Every piece casts through a twin in both maps, which goes where the
    /// piece goes, changes its mesh with it and leaves with it; dust casts
    /// nothing; and every material gets the picture.
    #[test]
    fn every_piece_but_dust_has_a_twin_in_both_maps() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default(), bevy::transform::TransformPlugin));
        app.init_asset::<Mesh>().init_asset::<Image>().init_asset::<Fe3dMaterial>().init_asset::<Surface>().init_asset::<Caster>();
        let picture = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        let casters = [0, 1].map(|_| app.world_mut().resource_mut::<Assets<Caster>>().add(Caster { light: CasterLight::default() }));
        app.insert_resource(Maps { picture: picture.clone(), casters });
        app.add_systems(PostUpdate, (double, follow_meshes, hand_out).before(bevy::transform::TransformSystems::Propagate));
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        let [first, second] = [Rectangle::new(1., 1.), Rectangle::new(2., 1.)].map(|shape| meshes.add(shape));
        let mut spawn = |family: u32| {
            let mut material = crate::fe3d::blank_material();
            material.values.a.y = family as f32;
            let material = app.world_mut().resource_mut::<Assets<Fe3dMaterial>>().add(material);
            app.world_mut().spawn((Mesh3d(first.clone()), MeshMaterial3d(material), Transform::from_xyz(3., 0., 0.))).id()
        };
        let [letter, dust] = [spawn(crate::fe3d::GD), spawn(PARTICLE)];
        app.update();
        app.update();
        let twins = |app: &App, piece: Entity| app.world().get::<Children>(piece).map(|c| c.iter().collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!((twins(&app, letter).len(), twins(&app, dust).len()), (2, 0));
        app.world_mut().get_mut::<Mesh3d>(letter).unwrap().0 = second.clone();
        app.world_mut().get_mut::<Transform>(letter).unwrap().translation.x = 7.;
        app.update();
        for twin in twins(&app, letter) {
            let twin = app.world().entity(twin);
            assert_eq!(twin.get::<Mesh3d>().unwrap().0, second);
            assert_eq!(twin.get::<GlobalTransform>().unwrap().translation().x, 7.);
            assert_eq!(twin.get::<RenderLayers>(), Some(&RenderLayers::layer(LAYER)));
        }
        assert!(app.world().resource::<Assets<Fe3dMaterial>>().iter().all(|(_, m)| m.shadow == picture));
        let gone = twins(&app, letter);
        app.world_mut().despawn(letter);
        assert!(gone.into_iter().all(|twin| app.world().get_entity(twin).is_err()));
    }

    /// The maps lie still, so they have to hold what the eyes of all pages
    /// can reach: 2.5 m around them in the near map, 18 m of their view in the
    /// far one.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_maps_hold_what_every_page_shows() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let spec = crate::fe_world::LOADING;
        let bytes = grid_formats::game_fs::read(root.join(spec.package)).unwrap();
        let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
        let scene = grid_formats::osd::read_scene(&tree).unwrap();
        let params = grid_formats::game_fs::read(root.join("frontend/fe_paramcontrol.xml")).unwrap();
        let light = crate::fe_world::lights(&scene, &String::from_utf8_lossy(&params), &spec).unwrap().constants(None, None, 0.);
        let (place, toward) = (light.spot_place.truncate(), light.spot_toward.truncate());
        assert!(place.distance(PLACE) < 0.1 && toward.distance(TOWARD) < 0.01, "{place} {toward}");
        let right = Vec3::Y.cross(toward).normalize();
        let up = toward.cross(right);
        let far_from_axis = |p: Vec3| (p - place).dot(right).abs().max((p - place).dot(up).abs());
        let views = crate::fe_world::zone_views(&root, &scene, &tree, spec.root, &[4, 2, 9]).unwrap();
        let mut eyes = 0;
        for view in views.into_iter().flatten() {
            for step in 0..40 {
                let [eye, target] = view.looks(step as f32);
                assert!(far_from_axis(eye) + 250. < 550., "zone {}: near map, {}", view.camera, far_from_axis(eye));
                let camera = Transform::from_translation(eye).looking_at(target, Vec3::Y);
                // 55 degrees over 16:9, down to where the shadows end.
                for [x, y] in [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.], [0., 0.]] {
                    let ray = camera.rotation * Vec3::new(x * 0.525 * 16. / 9., y * 0.525, -1.).normalize();
                    // What lies under the road is not seen.
                    let reach = if ray.y < 0. { ((eye.y + 126.) / -ray.y).min(1800.) } else { 1800. };
                    let at = eye + ray * reach;
                    // At its far end a shadow is all but gone.
                    assert!(far_from_axis(eye + (at - eye) * 0.9) < 2000., "zone {}: far map, {}", view.camera, far_from_axis(at));
                }
                eyes += 1;
            }
        }
        assert_eq!(eyes, 120);
    }

    /// The shader's own arithmetic: a place in front of everything is lit, one
    /// behind a board is dark near the eye, less so with the distance and not at
    /// all past 18 m; without the maps the stand-in answers. The lamp's own light is
    /// even over the scene. The ground, seen by itself in the maps, keeps the light
    /// that the original's recorded mask has: 0.81 near the eye, all of it past that.
    #[test]
    fn a_board_shades_what_lies_behind_it_and_less_so_far_away() {
        crate::gpu_test_process::in_own_process(check_shading);
    }

    fn check_shading() {
        use wgpu::util::DeviceExt;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
            println!("no GPU adapter, skipped");
            return;
        };
        let (device, queue) = bevy::tasks::block_on(adapter.request_device(&default())).unwrap();
        // The board lies across the whole map, 100 before the axis' crossing with the origin.
        let toward = TOWARD.normalize();
        let depth = |p: Vec3| (5000. - (p - PLACE).dot(toward)) / 8000.;
        let board = PLACE - toward * 445.;
        let split = |deep: f32| {
            let coarse = (deep * 1024.).floor() / 1024.;
            [coarse, (deep - coarse) * 1024., 0., 1.]
        };
        let texels = |side: u32, deep: f32| -> Vec<u8> { (0..2 * side * side).flat_map(|_| split(deep)).flat_map(f32::to_ne_bytes).collect() };
        // The ground 120 below the origin, set back as fe_shadow.wgsl does.
        let right = Vec3::Y.cross(toward).normalize();
        let up = toward.cross(right);
        let ground = |side: u32| -> Vec<u8> {
            let texel = |x: u32, y: u32| {
                let (half, slope) = if x < side { (550., 0.5) } else { (2000., 5.) };
                let across = |i: u32| (i as f32 + 0.5) / side as f32 * 2. - 1.;
                let ray = PLACE + right * across(x % side) * half - up * across(y) * half;
                let seen = ray - toward * ((ray.y + 120.) / toward.y);
                split(depth(seen) + (1. + slope * toward.y) / 8000.)
            };
            (0..side).flat_map(|y| (0..2 * side).map(move |x| (x, y))).flat_map(|(x, y)| texel(x, y)).flat_map(f32::to_ne_bytes).collect()
        };
        let map = |width: u32, side: u32, data: &[u8]| {
            let size = wgpu::Extent3d { width, height: side, depth_or_array_layers: 1 };
            let texture = device.create_texture_with_data(&queue, &wgpu::TextureDescriptor {
                label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
            }, wgpu::util::TextureDataOrder::LayerMajor, data);
            texture.create_view(&default())
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!(
                "@group(0) @binding(0) var<storage, read_write> rows: array<vec4<f32>>;\n\
                 @group(0) @binding(1) var maps: texture_2d<f32>;\n{}\n\
                 @compute @workgroup_size(1) fn main(@builtin(global_invocation_id) i: vec3<u32>) {{\n\
                 let place = vec4({}, {}, {}, 150.0);\nlet toward = vec4({}, {}, {}, 3000.0);\nlet light = vec4(1.0, 1.0, 1.0, 1.5);\n\
                 let world = rows[i.x].xyz;\n\
                 rows[i.x] = vec4(front_end_mask(maps, world, vec3(rows[i.x].w, 0.0, 0.0), place, toward, light), front_end_spot(world, toward.xyz, place, toward, light).x, 0.0, 0.0);\n}}",
                include_str!("fe_spot.wgsl"), PLACE.x, PLACE.y, PLACE.z, toward.x, toward.y, toward.z,
            ).into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None, layout: None, module: &shader, entry_point: Some("main"), compilation_options: default(), cache: None,
        });
        let run = |maps: &wgpu::TextureView, rows: &[Vec4]| -> Vec<[f32; 2]> {
            let bytes: Vec<u8> = rows.iter().flat_map(Vec4::to_array).flat_map(f32::to_ne_bytes).collect();
            let rows = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None, contents: &bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            });
            let result = device.create_buffer(&wgpu::BufferDescriptor {
                label: None, size: bytes.len() as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: rows.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(maps) },
                ],
            });
            let mut encoder = device.create_command_encoder(&default());
            {
                let mut pass = encoder.begin_compute_pass(&default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(rows.size() as u32 / 16, 1, 1);
            }
            encoder.copy_buffer_to_buffer(&rows, 0, &result, 0, bytes.len() as u64);
            queue.submit([encoder.finish()]);
            result.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let data = result.slice(..).get_mapped_range();
            data.as_chunks::<16>().0.iter().map(|row| [0, 4].map(|at| f32::from_ne_bytes(std::array::from_fn(|i| row[at + i])))).collect()
        };
        // Places behind the board and before it, the eye so many units to the side.
        let behind = |away: f32| Vec3::ZERO.extend(away);
        let before = |away: f32| { let p = board + toward * 50.; p.extend(p.x + away) };
        let maps = map(128, 64, &texels(64, depth(board)));
        let got = run(&maps, &[behind(150.), behind(240.), behind(700.), behind(1400.), behind(1900.), before(1.), before(800.)]);
        let fade = |metres: f32| metres * metres * 0.003139815 - 0.01730013;
        for ([got, _], want) in got.iter().zip([0., 0., fade(7.), fade(14.), 1., 1., 1.]) {
            assert!((got - want).abs() < 2e-3, "{got} instead of {want}");
        }
        let maps = map(2048, 1024, &ground(1024));
        let mean = |away: f32| {
            let spots: Vec<Vec4> = (0..200).map(|i| Vec3::new((i % 20) as f32 * 7.3 - 70., -120., (i / 20) as f32 * 7.3 - 35.)).map(|p| p.extend(p.x + away)).collect();
            // The eye stands `away` beside each place at the height of the origin.
            let got = run(&maps, &spots);
            got.iter().map(|[mask, _]| mask).sum::<f32>() / got.len() as f32
        };
        let (near, far) = (mean(180.), mean(300.));
        assert!((near - 0.815).abs() < 0.03 && far > 0.96, "near {near}, far {far}");
        let none = map(1, 1, &[1f32; 4].iter().flat_map(|v| v.to_ne_bytes()).collect::<Vec<_>>());
        let got = run(&none, &[behind(100.), behind(1500.), (Vec3::X * -1000.).extend(0.), (toward * -350_000.).extend(0.)]);
        assert!((got[0][0] - 0.82).abs() < 1e-3 && got[1][0] == 1., "{got:?}");
        // The lamp's light is even: ten metres on it is the same. The sky, past its reach, has none.
        assert!((got[0][1] - 1.49).abs() < 0.05 && (got[0][1] - got[2][1]).abs() < 0.03 && got[3][1] == 0., "{got:?}");
    }
}
