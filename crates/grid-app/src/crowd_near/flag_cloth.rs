//! Hand-held cloth lives with the selected official. Simulate in the stationary
//! body frame (metres, Y up). Align the draw to the new hand pose separately.
use super::{AnyResult, Attachment, affine, attr, exact_node, prop_name};
use crate::crowd_billboards::CrowdClock as Clock;
use crate::{
    crowd_preview::unique_texture,
    graphics, mesh_stream, route_cloth_cache,
    route_cloth_live::ActiveWind,
    route_cloth_motion::{Particles, Scratch, Shape},
    texture_upload,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use grid_formats::{binxml, pssg, scene, texture};
use grid_tools::crowd_flags::Role;

struct Binding {
    edge: [Vec3; 2],
    across: Vec3,
    diffuse: Vec<u8>,
}

pub(in crate::crowd_billboards) struct Panels {
    template: route_cloth_cache::Panel,
    bindings: Vec<Binding>,
}

pub(in crate::crowd_billboards) struct Materials(Vec<Handle<StandardMaterial>>);

impl Panels {
    pub(super) fn read(
        tree: &pssg::Tree<'_>,
        metadata: &binxml::Document<'_>,
        records: &[binxml::Element<'_>],
        attachments: &[Attachment],
        bytes: &[u8],
    ) -> AnyResult<Self> {
        let mut layout = None;
        let mut bindings = Vec::new();
        for role in [Role::Start, Role::Danger, Role::Finish] {
            let name = prop_name(role);
            let record = records
                .iter()
                .find(|r| r.name == "prop" && attr(r, "nodename").ok() == Some(name))
                .ok_or("missing cloth prop")?;
            let child = |tag| -> AnyResult<_> {
                let mut rows = metadata.elements[record.children.clone()]
                    .iter()
                    .filter(|r| r.name == tag);
                let row = rows.next().ok_or("missing cloth prop child")?;
                if rows.next().is_some() {
                    return Err("duplicate cloth prop child".into());
                }
                Ok(row)
            };
            let grid = child("cloth")?;
            let dimensions = [
                attr(grid, "widthVertices")?.parse::<usize>()?,
                attr(grid, "heightVertices")?.parse()?,
                attr(child("attachpoint1")?, "vertex")?.parse()?,
                attr(child("attachpoint2")?, "vertex")?.parse()?,
            ];
            if attr(record, "largeCloth")? != "true"
                || layout
                    .replace(dimensions)
                    .is_some_and(|prior| prior != dimensions)
            {
                return Err("incompatible hand flag templates".into());
            }
            let tex = attr(record, "texture")?.as_bytes();
            let sources = texture::read_named(tree, &[tex])?;
            let diffuse = unique_texture(&sources, tex)?.validated_dds().0;
            let sim = exact_node(tree, b"RENDERNODE", format!("{name}_sim").as_bytes())?;
            let pivot = exact_node(tree, b"NODE", attr(record, "pivotnode")?.as_bytes())?;
            let a = &attachments[role as usize - 1];
            let inverse = a.rod_to_pivot.inverse();
            let edge = a.pin_to_pivot.map(|p| inverse.transform_point3(p));
            let sim_to_rod = inverse
                * affine(scene::node_matrix(tree, pivot)?)?.inverse()
                * affine(scene::node_matrix(tree, sim)?)?;
            // The saved sim node gives the side of the rod on which the panel
            // starts. Its compressed mesh and dummy spacing are not rest lengths.
            let axis = (edge[1] - edge[0])
                .try_normalize()
                .ok_or("degenerate flag edge")?;
            let centre = sim_to_rod.w_axis.truncate() - edge[0];
            let across = (centre - centre.dot(axis) * axis)
                .try_normalize()
                .ok_or("ambiguous flag side")?;
            bindings.push(Binding {
                edge,
                across,
                diffuse,
            });
        }
        Ok(Self {
            template: route_cloth_cache::panel(bytes, layout.ok_or("no flag layout")?)?,
            bindings,
        })
    }

    pub(super) fn install(
        &self,
        settings: &graphics::Settings,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> AnyResult<Materials> {
        let mut draws = Vec::new();
        for binding in &self.bindings {
            let image = texture_upload::image(
                &binding.diffuse,
                settings.sampler(false),
                RenderAssetUsages::default(),
            )?;
            draws.push(materials.add(StandardMaterial {
                base_color_texture: Some(images.add(image)),
                perceptual_roughness: 1.,
                reflectance: 0.,
                alpha_mode: AlphaMode::Mask((25.0_f32 / 255.0).next_up()),
                ..default()
            }));
        }
        println!(
            "crowd_flag_cloth roles={} particles={} pins={}",
            draws.len(),
            self.template.rest.len(),
            self.template.height
        );
        Ok(Materials(draws))
    }

    pub(in crate::crowd_billboards) fn attach(
        &self,
        materials: &Materials,
        role: Role,
        body: Transform,
        rod: &mut EntityCommands<'_>,
    ) {
        let index = role as usize - 1;
        let binding = &self.bindings[index];
        rod.insert(Panel {
            body,
            edge: binding.edge,
            across: binding.across,
            material: materials.0[index].clone(),
            mesh: None,
            simulation: Simulation::new(&self.template),
        });
    }
}

struct Simulation {
    shape: Shape,
    particles: Particles,
    scratch: Scratch,
    displayed: Vec<Vec3>,
    normals: Vec<Vec3>,
    last: Option<(u64, bool, f64, [Vec3; 2])>,
}

impl Simulation {
    fn new(template: &route_cloth_cache::Panel) -> Self {
        let n = template.rest.len();
        Self {
            shape: template.shape.clone(),
            particles: Particles::from_cache(template.rest.clone()),
            scratch: Scratch::new(n, template.shape.links.len()),
            displayed: vec![Vec3::ZERO; n],
            normals: vec![Vec3::ZERO; n],
            last: None,
        }
    }

    fn advance(
        &mut self,
        template: &route_cloth_cache::Panel,
        clock: &Clock,
        edge: [Vec3; 2],
        across: Vec3,
        airflow: impl FnOnce(Vec3, f64) -> Vec3,
    ) -> bool {
        let now = clock.seconds;
        let [a, b] = edge;
        let Some(axis) = (b - a).try_normalize() else {
            return false;
        };
        let edge = [a, a + axis * template.span];
        let previous = self.last.filter(|(segment, replaying, t, _)| {
            *segment == clock.segment
                && *replaying == clock.replaying
                && (0.0..=0.1).contains(&(now - t))
        });
        if previous.is_some_and(|(_, _, t, points)| now == t && edge == points) {
            return false;
        }
        let (start, from) =
            if let Some((_, _, t, points)) = previous.filter(|(_, _, t, _)| *t < now) {
                (t, points)
            } else {
                // First admission, restart or discontinuous seek. A displayed pose
                // cannot inherit post-seek momentum from a different instant.
                for (p, local) in self.particles.position.iter_mut().zip(&template.rest) {
                    *p = a + local.x * across + local.y * axis;
                }
                self.particles.velocity.fill(Vec3::ZERO);
                (now, edge)
            };
        // The cloth job sees the preceding pose. Like route cloth it integrates
        // once per advancing display, even if several vehicle ticks elapsed.
        let dt = ((now - start) as f32).min(0.05);
        for row in 0..template.height {
            let i = template.first + row * template.width;
            let pin = from[0].lerp(from[1], row as f32 / (template.height - 1) as f32);
            self.shape.pins[i] = Some(pin);
            if dt == 0. {
                self.particles.position[i] = pin;
            }
        }
        if dt == 0. {
            self.normals.fill(across.cross(axis));
        } else {
            // Particle zero is the free corner opposite the first pin.
            let wind = airflow(self.particles.position[0], start);
            if !self
                .scratch
                .advance(&self.shape, &mut self.particles, dt, wind)
            {
                self.last = None;
                return false;
            }
            self.scratch.copy_pre_step_normals(&mut self.normals);
        }

        // 0x765630: only the uploaded positions follow the current hand.
        // Never rotate the pre-step normals or feed this adjustment into velocity.
        let prior_axis = (from[1] - from[0]).normalize();
        let turn = if prior_axis.dot(axis) >= 0.99999 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_arc(prior_axis, axis)
        };
        for (i, dst) in self.displayed.iter_mut().enumerate() {
            let point = self.particles.position[i];
            let aligned = a + turn * (point - from[0]);
            let weight = (i % template.width) as f32 / (template.width - 1) as f32;
            *dst = point.lerp(aligned, weight);
        }
        self.last = Some((clock.segment, clock.replaying, now, edge));
        true
    }

    fn write(&self, mesh: &mut Mesh) {
        let n = self.normals.len();
        for (attr, src, opposite) in [
            (Mesh::ATTRIBUTE_POSITION, &self.displayed, 1.),
            (Mesh::ATTRIBUTE_NORMAL, &self.normals, -1.),
        ] {
            let Some(VertexAttributeValues::Float32x3(dst)) = mesh.attribute_mut(attr) else {
                unreachable!()
            };
            for (i, p) in src.iter().enumerate() {
                dst[i] = p.to_array();
                dst[i + n] = (*p * opposite).to_array();
            }
        }
    }

    fn mesh(&self, template: &route_cloth_cache::Panel) -> Mesh {
        let n = template.rest.len();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0_f32; 3]; 2 * n]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0_f32; 3]; 2 * n]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, template.uv.clone());
        let mut indices = Vec::with_capacity(self.shape.triangles.len() * 6);
        for &[a, b, c] in &self.shape.triangles {
            indices.extend([a, b, c, c + n, b + n, a + n].map(|i| i as u16));
        }
        mesh.insert_indices(Indices::U16(indices));
        self.write(&mut mesh);
        mesh
    }
}

#[derive(Component)]
pub(in crate::crowd_billboards) struct Panel {
    body: Transform,
    edge: [Vec3; 2],
    across: Vec3,
    material: Handle<StandardMaterial>,
    mesh: Option<(Entity, Handle<Mesh>)>,
    simulation: Simulation,
}

pub(in crate::crowd_billboards) fn animate(
    mut commands: Commands,
    prepared: Res<crate::crowd_billboards::Prepared>,
    clock: Res<Clock>,
    breeze: Option<Res<ActiveWind>>,
    mut panels: Query<(&Transform, &ChildOf, &Visibility, &mut Panel)>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Option<Res<mesh_stream::MeshStream>>,
) {
    let Some(bank) = prepared.flags.as_ref().and_then(|f| f.rods.panels.as_ref()) else {
        return;
    };
    let template = &bank.template;
    for (rod, parent, visibility, mut panel) in &mut panels {
        if *visibility == Visibility::Hidden {
            if let Some((entity, _)) = panel.mesh.take() {
                commands.entity(entity).despawn();
            }
            panel.simulation.last = None;
            continue;
        }
        let body = panel.body;
        let edge = panel.edge.map(|p| rod.transform_point(p));
        let across = rod.rotation * panel.across;
        if !panel
            .simulation
            .advance(template, &clock, edge, across, |head, t| {
                breeze.as_ref().map_or(Vec3::ZERO, |field| {
                    body.rotation.inverse() * field.cloth(body.transform_point(head), t)
                })
            })
        {
            continue;
        }
        if let Some((_, handle)) = &panel.mesh {
            mesh_stream::edit_span(
                &mut meshes,
                handle,
                0..template.uv.len(),
                stream.as_deref(),
                body.transform_point(edge[0]),
                |mesh| panel.simulation.write(mesh),
            );
        } else {
            let handle = meshes.add(panel.simulation.mesh(template));
            let entity = commands
                .spawn((
                    Name::new("crowd/source-flag-cloth"),
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(panel.material.clone()),
                    Transform::IDENTITY,
                    ChildOf(parent.parent()),
                    NoFrustumCulling,
                    NotShadowCaster,
                ))
                .id();
            panel.mesh = Some((entity, handle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crowd_billboards::shared_resource;

    #[test]
    #[ignore = "requires purchased GRID_GAME_ROOT, CPU only"]
    fn purchased_panel_follows_six_moving_pins_but_retains_free_motion() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let shared =
            grid_tools::tyre_smoke::read_xml(&root.join("anims/organism_static_dataset.xml"))
                .unwrap();
        let path = shared_resource(&shared, "binary", "cloth_prop_lg").unwrap();
        let bytes = grid_formats::game_fs::read(root.join(path)).unwrap();
        let panel = route_cloth_cache::panel(&bytes, [8, 6, 7, 47]).unwrap();
        assert!(route_cloth_cache::panel(&bytes, [8, 6, 7, 46]).is_err());
        assert!((panel.span - 0.500296).abs() < 1e-6);
        assert_eq!(
            (
                panel.shape.links.len(),
                panel.shape.triangles.len(),
                panel.shape.extension_iterations
            ),
            (117, 70, 10)
        );
        let mut sim = Simulation::new(&panel);
        let mut clock = Clock::default();
        let edge = [Vec3::Y, Vec3::Y * 0.65];
        let wind = |_: Vec3, _: f64| Vec3::Z * 5.;
        assert!(sim.advance(&panel, &clock, edge, Vec3::X, wind));
        let first = sim.particles.position.clone();
        let mut mesh = sim.mesh(&panel);
        assert_eq!(
            (mesh.count_vertices(), mesh.indices().unwrap().len()),
            (96, 420)
        );
        let shift = Vec3::Z * 0.06;
        let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let moved = edge.map(|p| edge[0] + shift + turn * (p - edge[0]));
        clock.seconds = crate::replay::seconds(2);
        let mut sample = None;
        assert!(sim.advance(&panel, &clock, moved, Vec3::X, |head, t| {
            sample = Some((head, t));
            wind(head, t)
        }));
        assert_eq!(sample, Some((first[0], 0.)));
        let mut held = Simulation::new(&panel);
        assert!(held.advance(&panel, &Clock::default(), edge, Vec3::X, wind));
        assert!(held.advance(&panel, &clock, edge, Vec3::X, wind));
        assert_eq!(sim.particles.position, held.particles.position);
        assert_eq!(sim.particles.velocity, held.particles.velocity);
        assert_eq!(sim.normals, held.normals);
        sim.write(&mut mesh);
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        assert_eq!(p[..48], p[48..]);
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!()
        };
        for i in 0..48 {
            let normal = Vec3::from_array(normals[i]);
            assert!(normal.is_normalized());
            assert_eq!(normal, -Vec3::from_array(normals[i + 48]));
        }
        for i in [7, 15, 23, 31, 39, 47] {
            let target = moved[0] + turn * (first[i] - edge[0]);
            assert!(Vec3::from_array(p[i]).distance(target) < 1e-6);
        }
        assert_eq!(Vec3::from_array(p[0]), held.particles.position[0]);
        assert!(Vec3::from_array(p[0]).distance(first[0]) > 1e-3);
        let mid = held.particles.position[3];
        let aligned = moved[0] + turn * (mid - edge[0]);
        assert!(Vec3::from_array(p[3]).distance(mid.lerp(aligned, 3. / 7.)) < 1e-6);
        assert!(!sim.advance(&panel, &clock, moved, Vec3::X, wind));
        clock.seconds = crate::replay::seconds(3);
        assert!(sim.advance(&panel, &clock, moved, Vec3::X, wind));
        assert_eq!(sim.particles.position[7], moved[0]);
        assert!(sim.particles.position[47].distance(moved[0] + Vec3::X * panel.span) < 1e-6);
        // A slow display consumes the full clock interval but caps the solve.
        let mut capped = Simulation::new(&panel);
        assert!(capped.advance(&panel, &Clock::default(), edge, Vec3::X, wind));
        let mut slow = Simulation::new(&panel);
        assert!(slow.advance(&panel, &Clock::default(), edge, Vec3::X, wind));
        clock.seconds = 0.05;
        assert!(capped.advance(&panel, &clock, edge, Vec3::X, wind));
        clock.seconds = 0.08;
        assert!(slow.advance(&panel, &clock, edge, Vec3::X, wind));
        assert_eq!(slow.particles.position, capped.particles.position);
        assert!(!slow.advance(&panel, &clock, edge, Vec3::X, wind));
        clock.seconds = 0.;
        assert!(sim.advance(&panel, &clock, edge, Vec3::X, wind));
        assert_eq!(sim.particles.position, first);
        assert!(sim.particles.velocity.iter().all(|v| *v == Vec3::ZERO));
        clock.seconds = crate::replay::seconds(1);
        assert!(sim.advance(&panel, &clock, moved, Vec3::X, wind));
        clock.segment += 1;
        assert!(sim.advance(&panel, &clock, edge, Vec3::X, wind));
        assert_eq!(sim.particles.position, first);
        for tick in 2..=181 {
            clock.seconds = crate::replay::seconds(tick);
            assert!(sim.advance(&panel, &clock, edge, Vec3::X, wind));
        }
        assert!(sim.particles.position[0].y < first[0].y);
        assert!(sim.particles.position[0].z > first[0].z);
        clock.replaying = true;
        assert!(sim.advance(&panel, &clock, edge, Vec3::X, wind));
        assert_eq!(sim.particles.position, first);
    }
}
