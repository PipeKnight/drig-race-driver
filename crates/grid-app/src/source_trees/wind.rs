//! Near foliage (docs/SOURCE_VEGETATION.md). One spring per placement, shared
//! across its draws. Only the colour pass receives the resulting vertex offsets.
use super::{Attributes, quality_distances};
use crate::{
    Driving, ViewerCamera, ornament_lod, replay::Replay, route_cloth_live::ActiveWind,
    wind_history::{self, Motion as Course},
};
use bevy::prelude::*;
use grid_formats::tree_placements::{Prototype, Trees};
use grid_tools::tyre_smoke::{Node, read_xml};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy, Default)]
struct Style {
    rustle: f32,
    resistance: f32,
    mass: f32,
    spring: f32,
    damping: f32,
}

fn number(node: &Node, key: &str) -> Option<f32> {
    node.attr(key)?
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.)
}

impl Style {
    fn read(node: &Node) -> Option<(u32, Self)> {
        let style = Self {
            rustle: number(node, "rustle_scale")?,
            resistance: number(node, "air_resistance")?,
            mass: number(node, "displacement_mass")?,
            spring: number(node, "displacement_spring_constant")?,
            damping: number(node, "displacement_damping_constant")?,
        };
        (style.damping <= 1. && (style.rustle > 0. || style.resistance > 0.))
            .then_some((node.attr("id")?.parse().ok()?, style))
    }
}

#[derive(Default)]
struct Spring {
    displacement: Vec2,
    velocity: Vec2,
}

impl Spring {
    fn advance(&mut self, style: Style, air: Vec3, speed_max: f32, dt: f32, attenuation: f32) {
        let drag = air * air.abs();
        let limit = speed_max * speed_max;
        let force = if drag.length() <= 0.001 * limit {
            Vec2::ZERO
        } else {
            drag.clamp_length_max(limit).xz() * style.resistance
        };
        let mut h = dt * 0.9;
        let mut steps = 1;
        while h > 0.032 {
            h *= 0.5;
            steps *= 2;
        }
        for _ in 0..steps {
            let a = (force - self.displacement * style.spring) / style.mass;
            self.displacement += self.velocity * h + a * (0.5 * h * h);
            self.velocity = (self.velocity + a * h) * (1. - style.damping);
        }
        self.displacement *= attenuation;
        self.velocity *= attenuation;
    }
}

struct Plant {
    min: Vec3,
    max: Vec3,
    q: Vec3,
    scale: f32,
    height: f32,
    radius: f32,
    near: f32,
    far: f32,
    style: Style,
    spring: Spring,
}

impl Plant {
    fn attenuation(&self, eye: Vec3) -> f32 {
        let corner = Vec3::select(self.q.cmpgt(eye), self.min, self.max);
        (4. - eye.distance(corner) * 0.1).clamp(0., 1.)
    }

    fn motion(&self, eye: Vec3, k: f32, mesh: bool, displacement: Vec2) -> Motion {
        let metric = ornament_lod::metric(self.min, self.max, eye, k, self.far);
        let weight = (4. * (1. - (1. - metric) * self.far / self.near)).clamp(0., 1.);
        // The vertex stream stores unscaled prototype coordinates. Fold the
        // per-instance multipliers into the job, not the shared source buffer.
        let bend = displacement * (self.scale * weight * (self.scale / self.height).powi(2));
        let mut rustle = weight * self.style.rustle;
        if mesh {
            rustle *= self.scale * self.scale / self.radius;
        }
        Motion {
            bend,
            rustle,
            scale: self.scale,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Draw {
    pub(super) first: usize,
    pub(super) local: Mat4,
    pub(super) mesh: bool,
}

struct Sample {
    elapsed: f64,
    bends: Box<[(usize, Vec2)]>,
}

#[derive(Resource, Default)]
pub(crate) struct Forest {
    pub(crate) parts: BTreeMap<String, Draw>,
    first: BTreeMap<u32, usize>,
    plants: Vec<Plant>,
    speed_max: f32,
    frequency: f32,
    fixed_delta: Option<f64>,
    pub(super) segment: u64,
    pub(super) elapsed: f64,
    eye: Option<Vec3>,
    pub(super) waves: [f32; 16],
    history: wind_history::History<Sample>,
    playback: Vec<Vec2>,
    pub(super) shown: Option<f64>,
}

impl Forest {
    pub(super) fn prepare(
        root: &Path,
        trees: &Trees<'_>,
        attributes: &BTreeMap<String, Attributes>,
        quality: u8,
    ) -> Self {
        if quality < 2 || crate::dev::var("GRID_TREE_WIND").as_deref() == Ok("0") {
            return Self::default();
        }
        let Ok(xml) = read_xml(&root.join("effects/tree_fx.xml")) else {
            return Self::default();
        };
        let styles: BTreeMap<_, _> = xml
            .children
            .iter()
            .filter(|n| n.name == "tree_fx")
            .filter_map(Style::read)
            .collect();
        let mut forest = Self {
            speed_max: number(&xml, "speed_max").unwrap_or_default(),
            frequency: number(&xml, "rustle_frequency").unwrap_or_default(),
            ..default()
        };
        for p in &trees.prototypes {
            let Some(attr) = std::str::from_utf8(p.name)
                .ok()
                .and_then(|name| attributes.get(name))
            else {
                continue;
            };
            let Some(&style) = attr.fx.and_then(|id| styles.get(&id)) else {
                continue;
            };
            let [near, _, far] = quality_distances(attr.distances, quality);
            let [x, y, z, u, v, w] = p.bounds;
            let extent = Vec3::new(u - x, v - y, w - z);
            let radius = 0.5 * extent.x.max(extent.z);
            if near <= 0. || extent.y <= 0. || radius <= 0. || p.instances.is_empty() {
                continue;
            }
            forest.first.insert(p.first_instance, forest.plants.len());
            for instance in &p.instances {
                let world = Mat4::from_cols_array(&instance.transform);
                let (min, max) = ornament_lod::placed_bounds(p.bounds, world);
                forest.plants.push(Plant {
                    min,
                    max,
                    q: world.w_axis.truncate() + extent,
                    scale: world.x_axis.truncate().length(),
                    height: extent.y,
                    radius,
                    near,
                    far,
                    style,
                    spring: Spring::default(),
                });
            }
        }
        forest
    }

    pub(super) fn bind(
        &mut self,
        name: &str,
        prototype: &Prototype<'_>,
        local: Mat4,
        facing: bool,
    ) {
        if let Some(&first) = self.first.get(&prototype.first_instance) {
            self.parts.insert(
                name.to_owned(),
                Draw {
                    first,
                    local,
                    mesh: !facing,
                },
            );
        }
    }

    pub(super) fn motion(&self, index: usize, eye: Vec3, k: f32, mesh: bool) -> Motion {
        let plant = &self.plants[index];
        let bend = self
            .playback
            .get(index)
            .copied()
            .unwrap_or(plant.spring.displacement);
        plant.motion(eye, k, mesh, bend)
    }

    fn record(&mut self, tick: f64) {
        self.history.record(tick, || {
            // Outside the spring radius the response is exactly zero.
            let bends: Box<[_]> = self
                .plants
                .iter()
                .enumerate()
                .filter_map(|(i, plant)| {
                    let d = plant.spring.displacement;
                    (d != Vec2::ZERO).then_some((i, d))
                })
                .collect();
            let bytes = size_of_val(&*bends);
            (
                Sample {
                    elapsed: self.elapsed,
                    bends,
                },
                bytes,
            )
        });
    }

    fn show(&mut self, tick: Option<f64>) {
        let Some(tick) = tick else {
            if self.shown.take().is_some() {
                self.playback.clear();
                self.set_waves(self.elapsed);
            }
            return;
        };
        self.playback.clear();
        self.playback.resize(self.plants.len(), Vec2::ZERO);
        let elapsed = if let Some((a, b, u)) = self.history.at(tick) {
            for &(i, bend) in &a.bends {
                self.playback[i] = bend * (1. - u);
            }
            for &(i, bend) in &b.bends {
                self.playback[i] += bend * u;
            }
            a.elapsed + (b.elapsed - a.elapsed) * f64::from(u)
        } else {
            0.
        };
        self.shown = Some(elapsed);
        self.set_waves(elapsed);
    }

    fn set_waves(&mut self, elapsed: f64) {
        if elapsed == 0. {
            self.waves = [0.; 16];
            return;
        }
        let turn = f64::from(std::f32::consts::TAU);
        let phase = (elapsed * f64::from(self.frequency)).rem_euclid(turn);
        // Four consecutive sine registers, read as the columns of a matrix.
        self.waves = std::array::from_fn(|i| {
            let lane = (i % 4) * 4 + i / 4;
            (phase + lane as f64 * turn / 15.).sin() as f32
        });
    }

    fn step(&mut self, segment: u64, eye: Vec3, dt: f64, sample: impl Fn(Vec3, f64) -> Vec3) {
        if segment != self.segment || self.eye.is_none() {
            self.segment = segment;
            self.elapsed = 0.;
            self.eye = Some(eye);
            self.history.clear();
            self.playback.clear();
            self.shown = None;
            self.waves = [0.; 16];
            for plant in &mut self.plants {
                plant.spring = Spring::default();
            }
            return;
        }
        if !dt.is_finite() || dt <= 0. || dt > 1. {
            return;
        }
        let previous = self.eye.replace(eye).unwrap();
        self.elapsed += dt;
        self.set_waves(self.elapsed);
        for plant in &mut self.plants {
            let style = plant.style;
            if style.resistance <= 0. || style.mass <= 0. || self.speed_max <= 0. {
                continue;
            }
            let attenuation = plant.attenuation(previous);
            if attenuation <= 0. {
                plant.spring = Spring::default();
                continue;
            }
            let air = sample(plant.q + Vec3::Y * 2., self.elapsed);
            plant
                .spring
                .advance(style, air, self.speed_max, dt as f32, attenuation);
        }
    }
}

pub(crate) fn activate(world: &mut World, fixed_delta: Option<f64>) {
    if let Some(mut forest) = world.get_resource_mut::<Forest>() {
        forest.fixed_delta = fixed_delta;
        println!(
            "tree_wind event=activate plants={} draws={} fixed_delta={fixed_delta:?}",
            forest.plants.len(),
            forest.parts.len()
        );
    }
}

pub(super) fn update(
    mut forest: ResMut<Forest>,
    field: Res<ActiveWind>,
    camera: Query<&Transform, With<ViewerCamera>>,
    time: Res<Time>,
    driving: Option<Res<Driving>>,
    replay: Option<Res<Replay>>,
) {
    let Ok(camera) = camera.single() else { return };
    let segment = driving.as_ref().map_or(0, |d| d.segment);
    if segment == forest.segment {
        let saved = replay.as_ref().is_some_and(|r| r.is_saved());
        let motion = forest.history.motion(wind_history::playing(replay.as_deref()), saved);
        forest.show(if let Some(Course::Show(tick)) = motion { Some(tick) } else { None });
        match motion {
            Some(Course::Step { tick, dt }) => {
                forest.step(segment, camera.translation, dt, |point, t| field.foliage(point, t));
                forest.record(tick);
                return;
            }
            Some(_) => return,
            None if driving.as_ref().is_some_and(|d| d.paused || d.failure.is_some()) => return,
            None => {}
        }
    }
    let dt = forest.fixed_delta.unwrap_or_else(|| time.delta_secs_f64());
    forest.step(segment, camera.translation, dt, |point, t| {
        field.foliage(point, t)
    });
    if let Some(d) = driving
        && replay.is_some()
    {
        forest.record(wind_history::live(&d));
    }
}

/// One colour draw's values, packed in the same order for the compute pass.
#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    pub bend: Vec2,
    pub rustle: f32,
    pub scale: f32,
}

impl Motion {
    pub fn deform(self, p: Vec3, mesh: bool, uv: &mut Vec2, waves: &[f32; 16]) -> Vec3 {
        let lookup = |x: f32| waves[((x - x.floor()) * 16.) as usize % 16];
        let mut delta = self.bend * (p.y * p.y);
        let scaled = p * self.scale;
        if mesh {
            let radial = p.x.abs().max(p.z.abs());
            delta += Vec2::new(lookup(scaled.x), lookup(scaled.z)) * (self.rustle * radial);
        } else {
            let angle = self.rustle * lookup(scaled.x) * (scaled.y - scaled.y.floor());
            let (sin, cos) = angle.sin_cos();
            // The second row consumes the already rotated X.
            let x = uv.x * cos - uv.y * sin;
            *uv = Vec2::new(x + angle, x * sin + uv.y * cos);
        }
        Vec3::new(delta.x, 0., delta.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forest() -> Forest {
        let plant = Plant {
            min: Vec3::ZERO,
            max: Vec3::new(4., 8., 4.),
            q: Vec3::new(4., 8., 4.),
            scale: 1.,
            height: 8.,
            radius: 2.,
            near: 30.,
            far: 300.,
            style: Style {
                rustle: 0.03,
                resistance: 0.8,
                mass: 100.,
                spring: 80.,
                damping: 0.001,
            },
            spring: Spring::default(),
        };
        Forest {
            plants: vec![plant],
            frequency: 3.,
            speed_max: 30.,
            ..default()
        }
    }

    #[test]
    fn spring_leads_draw_ramp_holds_and_restarts_at_rest() {
        let mut f = forest();
        let distant = -Vec3::Z * 35.;
        let near = -Vec3::Z * 10.;
        f.step(0, distant, 0.05, |_, _| unreachable!());
        f.step(0, near, 0.05, |point, t| {
            assert_eq!(point, Vec3::new(4., 10., 4.));
            assert_eq!(t, 0.05);
            Vec3::new(5., 0., -3.)
        });
        assert_eq!(f.motion(0, distant, 1., true).bend, Vec2::ZERO);
        let bend = f.motion(0, near, 1., true).bend;
        // Signed quadratic drag, two substeps, previous-eye attenuation 0.5.
        assert!((bend * 64.).distance(Vec2::new(0.00010121, -0.00003644)) < 1e-7);
        let held = f.waves;
        f.step(0, near, 0., |_, _| unreachable!());
        assert_eq!(f.waves, held);
        assert_eq!(f.motion(0, near, 1., true).bend, bend);
        f.step(0, near, 0.02, |_, _| Vec3::ZERO);
        assert!(f.motion(0, near, 1., true).bend.x > bend.x);
        f.step(1, near, 0.02, |_, _| unreachable!());
        assert_eq!(f.waves, [0.; 16]);
        assert_eq!(f.plants[0].spring.velocity, Vec2::ZERO);
        assert_eq!(f.motion(0, near, 1., false).bend, Vec2::ZERO);
    }

    #[test]
    fn reverse_and_exit_preserve_the_live_spring_and_recompute_leaf_phase() {
        let mut f = forest();
        let near = -Vec3::Z * 10.;
        let step = |f: &mut Forest| f.step(0, near, 0.05, |_, _| Vec3::X * 5.);
        step(&mut f);
        step(&mut f);
        f.record(3.);
        let start = (f.waves, f.motion(0, near, 1., true).bend);
        step(&mut f);
        f.record(6.);
        let end = (f.waves, f.motion(0, near, 1., true).bend);
        let velocity = f.plants[0].spring.velocity;
        f.show(Some(4.5));
        let halfway = f.motion(0, near, 1., true).bend;
        assert!(halfway.distance(start.1.lerp(end.1, 0.5)) < 1e-8);
        assert_ne!(f.waves, end.0);
        f.show(Some(3.));
        assert_eq!((f.waves, f.motion(0, near, 1., true).bend), start);
        f.show(None);
        assert_eq!((f.waves, f.motion(0, near, 1., true).bend), end);
        assert_eq!(f.plants[0].spring.velocity, velocity);
        f.step(1, near, 0.05, |_, _| unreachable!());
        f.show(Some(6.));
        assert_eq!(f.waves, [0.; 16]);
        assert_eq!(f.motion(0, near, 1., true).bend, Vec2::ZERO);
    }

    #[test]
    fn negative_coordinates_select_transposed_lanes_and_mesh_rustle_does_not_rotate_uvs() {
        let mut f = forest();
        f.step(0, Vec3::ZERO, 0.1, |_, _| unreachable!());
        f.step(0, Vec3::ZERO, 0.1, |_, _| Vec3::ZERO);
        let p = Vec3::new(-0.875, 4.5, 0.25);
        let mut uv = Vec2::X;
        let delta = f
            .motion(0, Vec3::ZERO, 1., true)
            .deform(p, true, &mut uv, &f.waves);
        let at = |i: f32| (0.3 + i * std::f32::consts::TAU / 15.).sin();
        assert!(delta.distance(Vec3::new(at(8.), 0., at(1.)) * (0.875 * 0.015)) < 1e-7);
        assert_eq!(uv, Vec2::X);
        let delta = f
            .motion(0, Vec3::ZERO, 1., false)
            .deform(p, false, &mut uv, &f.waves);
        assert_eq!(delta, Vec3::ZERO);
        let angle = at(8.) * 0.015;
        assert!(uv.distance(Vec2::new(angle.cos() + angle, angle.cos() * angle.sin())) < 1e-7);
    }
}
