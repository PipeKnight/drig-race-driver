//! Small CPU billboard particle store for ground effects. Each texture owns
//! one dynamic mesh rebuilt per frame with camera-facing quads. Independent
//! renderer; the emitter parameters come from the shipped particle systems.
use bevy::prelude::*;

/// Per-particle appearance and motion constants shared by one emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// Texture slot (one mesh per slot).
    pub slot: usize,
    /// Atlas frames laid out in a `columns` x `rows` grid; one picked per particle.
    pub frames: u32,
    pub columns: u32,
    pub rows: u32,
    /// `agescale` initial/final width, scale type code (0 = none) and
    /// `growthPercentage`, as the original particle update 8A9CC0 uses them.
    pub width: [f32; 2],
    pub scale_type: u8,
    pub growth: f32,
    /// Alpha at birth, middle and death; `in_time`/`out_time` are seconds.
    pub alpha: [f32; 3],
    pub in_time: f32,
    pub out_time: f32,
    /// Colour at birth and death.
    pub colour: [[f32; 3]; 2],
    /// Downward acceleration (m/s^2) and linear drag rate (1/s).
    pub gravity: f32,
    pub drag: f32,
    /// Fraction of vertical speed kept when hitting the ground (0 = no collision).
    pub bounce: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Particle {
    pub look: Look,
    pub position: Vec3,
    pub velocity: Vec3,
    pub ground: f32,
    pub age: f32,
    pub life: f32,
    /// Width factor 1 + v/100 from the scale variance (no scale type only).
    pub scale: f32,
    pub rotation: f32,
    pub spin: f32,
    pub frame: u32,
}

/// The race time between two frames, as the cars are drawn: the frame's own
/// time is not that of a picture between two ticks, and a particle that moves
/// by it trembles against its car.
#[derive(Default)]
pub(crate) struct ShownClock {
    last: Option<(u64, bool, f64)>,
}

impl ShownClock {
    /// Seconds since the last frame; `frame` is the frame's own time, for a
    /// scene in which the race stands still but is not paused.
    pub fn step(&mut self, replay: Option<&crate::replay::Session>, driving: &super::Driving, frame: f32) -> f32 {
        let replayed = replay.is_some();
        let moved = self.advance(driving.segment, replayed, crate::replay::drawn_tick(replay, driving));
        // A scripted drive that has ended holds its last tick for the capture.
        if !replayed && (driving.paused || driving.failure.is_some() || super::script_ended(driving)) {
            0.
        } else if !replayed && driving.shown.held(driving.segment, driving.runtime.ticks) {
            frame
        } else {
            moved
        }
    }

    /// A new race and a replay that opens, ends or steps back start anew.
    fn advance(&mut self, segment: u64, replayed: bool, tick: f64) -> f32 {
        match self.last.replace((segment, replayed, tick)) {
            Some((s, r, last)) if (s, r) == (segment, replayed) && tick > last => {
                (tick - last) as f32 * grid_tools::source_vehicle::DELTA
            }
            _ => 0.,
        }
    }
}

impl Particle {
    /// The particle `back` seconds before the last update, less than one update
    /// ago; None before its birth.
    fn earlier(&self, back: f32) -> Option<Particle> {
        if back <= 0. {
            return Some(*self);
        }
        // Rounding must not hide a particle of the update before.
        if self.age < back * 0.999 {
            return None;
        }
        let mut position = self.position - self.velocity * back;
        if self.look.bounce.is_some() {
            position.y = position.y.max(self.ground);
        }
        Some(Particle { position, age: (self.age - back).max(0.), rotation: self.rotation - self.spin * back, ..*self })
    }

    /// Original 8A9CC0: start -> middle over `in_time` seconds, middle held,
    /// middle -> end over the last `out_time` seconds of the varied life.
    pub(crate) fn alpha(&self) -> f32 {
        let [start, middle, end] = self.look.alpha;
        let (fade_in, fade_out) = (self.look.in_time, self.look.out_time);
        if self.age < fade_in {
            start + (middle - start) * self.age / fade_in
        } else if self.age <= self.life - fade_out {
            middle
        } else {
            middle + (end - middle) * ((self.age - (self.life - fade_out)) / fade_out).min(1.)
        }
    }
    /// Original 8A9CC0 (0x8AB3ED..0x8AB527). Without a scale type the width is
    /// initial x (1 + v/100) x growth^floor(25 age) and the final width is never
    /// read; with one it is lerp(initial, final, F(age/life)) without variance.
    pub(crate) fn width(&self) -> f32 {
        let [initial, last] = self.look.width;
        let t = (self.age / self.life).clamp(0., 1.);
        let f = match self.look.scale_type {
            0 => {
                let steps = (self.age * 25.).floor() as i32;
                return initial * self.scale * self.look.growth.powi(steps);
            }
            // The names are swapped against their exponents.
            2 => t * t,
            3 => 1. - (1. - t) * (1. - t),
            4 => t * t * t,
            5 => 1. - (1. - t).powi(3),
            _ => t,
        };
        initial + (last - initial) * f
    }
}

pub(crate) struct Store {
    pub particles: Vec<Particle>,
    pub limit: usize,
}

impl Store {
    pub fn new(limit: usize) -> Self {
        Self {
            particles: Vec::with_capacity(limit),
            limit,
        }
    }
    pub fn push(&mut self, particle: Particle) -> bool {
        if self.particles.len() >= self.limit {
            return false;
        }
        self.particles.push(particle);
        true
    }
    pub fn step(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.age += dt;
            p.velocity.y -= p.look.gravity * dt;
            if p.velocity.length() > 0.01 {
                p.velocity -= p.velocity * (p.look.drag * dt).min(1.);
            }
            p.position += p.velocity * dt;
            p.rotation += p.spin * dt;
            if let Some(bounce) = p.look.bounce
                && p.position.y < p.ground
            {
                p.position.y = p.ground;
                p.velocity.y = -p.velocity.y * bounce;
                p.velocity.x *= 0.6;
                p.velocity.z *= 0.6;
            }
        }
        self.particles.retain(|p| p.age < p.life);
    }

    /// Camera-facing quads for one texture slot, as a mesh.
    pub fn build(&self, slot: usize, back: f32, right: Vec3, up: Vec3) -> Mesh {
        let quads = self.quads(slot, back, right, up);
        let mut positions = Vec::with_capacity(quads.len() * 4);
        let mut uvs = Vec::with_capacity(quads.len() * 4);
        let mut colors = Vec::with_capacity(quads.len() * 4);
        let mut indices = Vec::with_capacity(quads.len() * 6);
        for q in &quads {
            let base = positions.len() as u32;
            positions.extend(q.positions);
            uvs.extend(q.uvs);
            colors.extend([q.colour; 4]);
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let normals = vec![[0., 1., 0.]; positions.len()];
        super::ground_effect_assets::effect_mesh(positions, normals, uvs, colors, indices)
    }

    /// Camera-facing quads for one texture slot, in particle order
    /// (wheel_debris streams them with `mesh_stream::QuadMesh`), `back` seconds
    /// before the last update: 0, or less than one for a picture between ticks.
    pub fn quads(&self, slot: usize, back: f32, right: Vec3, up: Vec3) -> Vec<super::mesh_stream::Quad> {
        let mut quads = Vec::new();
        for p in self.particles.iter().filter(|p| p.look.slot == slot).filter_map(|p| p.earlier(back)) {
            // Corners at ±width, as in the original renderer (886BD0, 0x88B3DB):
            // the stored width is the half extent.
            let half = p.width();
            let (s, c) = p.rotation.sin_cos();
            let x = (right * c + up * s) * half;
            let y = (up * c - right * s) * half;
            let columns = p.look.columns.max(1);
            let rows = p.look.rows.max(1);
            let (u0, v0) = (
                (p.frame % columns) as f32 / columns as f32,
                (p.frame / columns % rows) as f32 / rows as f32,
            );
            let (du, dv) = (1. / columns as f32, 1. / rows as f32);
            let t = (p.age / p.life).clamp(0., 1.);
            let [a, b] = p.look.colour;
            let c: [f32; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            quads.push(super::mesh_stream::Quad {
                positions: [-x - y, x - y, x + y, -x + y].map(|corner| (p.position + corner).to_array()),
                normals: [[0., 1., 0.]; 4],
                uvs: [[u0, v0 + dv], [u0 + du, v0 + dv], [u0 + du, v0], [u0, v0]],
                colour: [c[0], c[1], c[2], p.alpha()],
            });
        }
        quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> Look {
        Look {
            slot: 0,
            frames: 4,
            columns: 2,
            rows: 2,
            width: [0.2, 0.4],
            scale_type: 1,
            growth: 1.,
            alpha: [0.0, 1.0, 0.0],
            in_time: 0.25,
            out_time: 0.25,
            colour: [[1.; 3]; 2],
            gravity: 9.81,
            drag: 0.,
            bounce: Some(0.5),
        }
    }

    #[test]
    fn particles_age_fall_bounce_and_expire() {
        let mut store = Store::new(2);
        let p = Particle {
            look: look(),
            position: Vec3::new(0., 0.5, 0.),
            velocity: Vec3::ZERO,
            ground: 0.,
            age: 0.,
            life: 1.,
            scale: 1.,
            rotation: 0.,
            spin: 0.,
            frame: 3,
        };
        assert!(store.push(p) && store.push(p) && !store.push(p));
        assert!((store.particles[0].alpha() - 0.).abs() < 1e-6);
        for _ in 0..50 {
            store.step(0.01);
        }
        let q = store.particles[0];
        assert!((q.alpha() - 1.).abs() < 1e-6);
        assert!(q.position.y >= 0. && q.position.y < 0.5);
        let mesh = store.build(0, 0., Vec3::X, Vec3::Y);
        assert_eq!(mesh.count_vertices(), 8);
        for _ in 0..60 {
            store.step(0.01);
        }
        assert!(store.particles.is_empty());
    }

    #[test]
    fn width_follows_the_original_scale_rules() {
        let mut p = Particle {
            look: Look {
                // K_Gravel Large_Stones: 0.015 -> 4.0 without a scale type.
                width: [0.015, 4.0],
                scale_type: 0,
                ..look()
            },
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            ground: 0.,
            age: 0.,
            life: 0.8,
            scale: 1.5,
            rotation: 0.,
            spin: 0.,
            frame: 0,
        };
        for age in [0., 0.4, 0.79] {
            p.age = age;
            assert!((p.width() - 0.0225).abs() < 1e-6);
        }
        // growthPercentage is a per-1/25 s factor.
        p.look.growth = 2.;
        p.age = 0.1;
        assert!((p.width() - 0.0225 * 4.).abs() < 1e-6);
        // A scale type lerps initial -> final and ignores the variance.
        p.look.scale_type = 3;
        p.look.width = [0.25, 0.05];
        p.age = 0.4;
        assert!((p.width() - (0.25 - 0.2 * 0.75)).abs() < 1e-6);
        // Alpha times are seconds: in 0.25 s, out over the last 0.25 s.
        p.look.alpha = [0., 1., 0.];
        p.age = 0.125;
        assert!((p.alpha() - 0.5).abs() < 1e-6);
        p.age = 0.675;
        assert!((p.alpha() - 0.5).abs() < 1e-6);
    }

    /// The streamed quads (wheel_debris, mesh_stream::QuadMesh) are the
    /// built mesh's vertices in its order, one slot at a time.
    #[test]
    fn quads_are_the_built_meshs_vertices() {
        let mut store = Store::new(4);
        for k in 0..3 {
            assert!(store.push(Particle {
                look: Look { slot: k % 2, ..look() },
                position: Vec3::new(k as f32, 0.5, -1.),
                velocity: Vec3::ZERO,
                ground: 0.,
                age: 0.1 * k as f32,
                life: 1.,
                scale: 1.,
                rotation: 0.4 * k as f32,
                spin: 0.,
                frame: k as u32,
            }));
        }
        let (right, up) = (Vec3::new(0.8, 0., 0.6), Vec3::Y);
        for slot in 0..2 {
            let quads = store.quads(slot, 0., right, up);
            let mesh = store.build(slot, 0., right, up);
            let positions: Vec<[f32; 3]> = quads.iter().flat_map(|q| q.positions).collect();
            let uvs: Vec<[f32; 2]> = quads.iter().flat_map(|q| q.uvs).collect();
            let colours: Vec<[f32; 4]> = quads.iter().flat_map(|q| [q.colour; 4]).collect();
            use bevy::mesh::VertexAttributeValues as V;
            let Some(V::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { unreachable!() };
            let Some(V::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { unreachable!() };
            let Some(V::Float32x4(c)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { unreachable!() };
            assert_eq!((p, uv, c), (&positions, &uvs, &colours));
            assert_eq!(quads.len(), if slot == 0 { 2 } else { 1 });
        }
    }

    /// Between two updates a particle moves evenly from its place at the first
    /// to its place at the second, and one that is not born yet is not drawn.
    #[test]
    fn particles_stand_between_two_updates() {
        const TICK: f32 = grid_tools::source_vehicle::DELTA;
        let particle = |y: f32, velocity| Particle {
            look: Look { gravity: 0., alpha: [1.; 3], ..look() },
            position: Vec3::new(0., y, 0.),
            velocity,
            ground: 0.,
            age: 0.,
            life: 9.,
            scale: 1.,
            rotation: 0.,
            spin: 2.,
            frame: 0,
        };
        let mut store = Store::new(3);
        store.push(particle(1., Vec3::X * 40.));
        store.push(particle(0.1, Vec3::NEG_Y * 40.));
        let centre = |store: &Store, k: usize, part: f32| {
            let quads = store.quads(0, (1. - part) * TICK, Vec3::X, Vec3::Y);
            quads.get(k).map(|q| q.positions.into_iter().map(Vec3::from_array).sum::<Vec3>() / 4.)
        };
        // Born with the latest update: there only in full.
        assert_eq!([0., 0.5, 1.].map(|part| centre(&store, 0, part).is_some()), [false, false, true]);
        store.step(TICK);
        store.push(particle(5., Vec3::ZERO));
        for part in [0., 0.25, 0.5, 1.] {
            let at = centre(&store, 0, part).unwrap();
            assert!(at.distance(Vec3::new(40. * TICK * part, 1., 0.)) < 1e-4, "{part} {at}");
            // One that has just hit the ground is not drawn below it.
            assert!(centre(&store, 1, part).unwrap().y >= -1e-5);
            assert_eq!(centre(&store, 2, part).is_some(), part == 1.);
        }
        assert_eq!(store.particles[0].earlier(0.).unwrap().position, store.particles[0].position);
    }

    /// The effects of a replay stand at the end of the tick it is in.
    #[test]
    fn a_replay_shows_the_part_of_its_tick() {
        let part = |tick: f64| crate::replay::part_of_tick(tick);
        assert_eq!([700.25, 700.75, 701.].map(part), [0.25, 0.75, 1.]);
    }

    #[test]
    fn the_shown_clock_counts_the_time_between_two_pictures() {
        let mut clock = ShownClock::default();
        let ms = |clock: &mut ShownClock, segment, replayed, tick| (clock.advance(segment, replayed, tick) * 1000.).round();
        for (segment, replayed, tick, expected) in [
            (1, false, 700.25, 0.),
            (1, false, 700.75, 8.),
            (1, false, 701.25, 8.),
            (1, false, 701.25, 0.),
            // A replay opens, plays, steps back, plays on and ends; a new race.
            (1, true, 300., 0.),
            (1, true, 300.5, 8.),
            (1, true, 299., 0.),
            (1, true, 300., 16.),
            (1, false, 702., 0.),
            (2, false, 703., 0.),
        ] {
            assert_eq!(ms(&mut clock, segment, replayed, tick), expected, "{segment} {replayed} {tick}");
        }
    }
}
