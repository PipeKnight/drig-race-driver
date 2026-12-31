//! Tyre and brake heat, two DRIG extras that are off by default
//! (docs/HEAT_MODEL.md). AUTHORED: the original has no such effect on the
//! handling. A car without [`Heat`] never reaches this module.
//!
//! Each tyre has two temperatures, the tread's surface and the bulk below it.
//! Sliding heats the surface, rolling and cornering bend the bulk warm; road
//! and air cool the surface. Each brake disc is one lump that takes the brake
//! power and gives it to the air and by radiation. The results are two factors
//! per wheel: on the tyre's grip and on the brake's torque.

/// Air, and what everything cools towards (°C); the original's cold disc has
/// the same 293.15 K.
pub const AIR: f32 = 20.;
const ROAD: f32 = 30.;

/// What a car's tyres and pads are made for. From the race series that the
/// game's own database puts the car in ([`Class::of_series`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Road,
    Sport,
    Race,
    /// Drift cars.
    Drift,
}

/// Grip against temperature (°C): full once the whole tyre has `best[0]` and
/// while its surface stays below `best[1]`.
#[derive(Clone, Copy, Debug)]
struct Compound {
    /// Grip at 20 °C.
    cold: f32,
    best: [f32; 2],
}

/// Pad friction against the disc's temperature (°C).
#[derive(Clone, Copy, Debug)]
struct Pad {
    /// Friction at 20 °C and the temperature from which it is full.
    cold: f32,
    warm: f32,
    /// Fade starts here; a third is lost at the second temperature.
    fade: [f32; 2],
    /// Heat given to the air, W/(m² K): at rest and per m/s.
    air: [f32; 2],
}

impl Class {
    /// `names`: the free-race series that offer the car (`series::CIRCUIT_SERIES`,
    /// `DRIFT_SERIES`). A drift series decides first, then a racing series.
    pub fn of_series<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut class = None;
        for name in names {
            let next = match name.to_ascii_lowercase().as_str() {
                "touring" | "gt1" | "gt2" | "le_mans_series" | "le_mans" | "prototype" | "open_wheel" => Class::Race,
                "drift_battle" => Class::Drift,
                "pro_tuned" | "gt_club" | "prestige" => Class::Sport,
                _ => Class::Road,
            };
            if class.is_none_or(|c| next as u8 > c as u8) {
                class = Some(next);
            }
        }
        class.unwrap_or(Class::Sport)
    }

    /// The class of `car` by the series of the game's database.
    pub fn of_car(root: &std::path::Path, car: &crate::car::Car) -> Result<Self, Box<dyn std::error::Error>> {
        let db = crate::read_database(root)?;
        let mut names = Vec::new();
        for name in crate::series::CIRCUIT_SERIES.into_iter().chain(crate::series::DRIFT_SERIES) {
            if crate::series::Series::from_database(&db, name)?.cars.contains(car) {
                names.push(name);
            }
        }
        Ok(Self::of_series(names))
    }

    fn compound(self) -> Compound {
        // Working ranges: Toyo R888R 71-104 °C, Hoosier R7 82-93 °C and RCES
        // 71-116 °C (makers' pages). Cold road tyres: 10 % (Singh 2023) to 33 %
        // (Alcázar Vargas 2022) below their best. AUTHORED within that.
        match self {
            Class::Road => Compound { cold: 0.85, best: [45., 80.] },
            Class::Sport => Compound { cold: 0.8, best: [60., 80.] },
            Class::Race => Compound { cold: 0.72, best: [70., 95.] },
            // The car's own grip is already that of a warm, sliding tyre.
            Class::Drift => Compound { cold: 0.9, best: [40., 130.] },
        }
    }

    fn pad(self) -> Pad {
        // Road: best near 400 °C, a third lost on a long descent (Neys 2012).
        // Race: Hawk DTC-60, best 371-593 °C, fading near 927 °C.
        match self {
            Class::Road => Pad { cold: 0.95, warm: 100., fade: [450., 700.], air: [15., 2.] },
            Class::Sport | Class::Drift => Pad { cold: 0.9, warm: 150., fade: [550., 800.], air: [20., 3.] },
            Class::Race => Pad { cold: 0.85, warm: 250., fade: [700., 950.], air: [25., 4.] },
        }
    }
}

/// Which of the two extras are on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub tyres: bool,
    pub brakes: bool,
}

impl Options {
    pub fn any(self) -> bool {
        self.tyres || self.brakes
    }

    /// `tyres`, `brakes`, both with a comma, or `off`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut options = Self::default();
        for word in text.split(',').map(str::trim) {
            match word {
                "tyres" => options.tyres = true,
                "brakes" => options.brakes = true,
                "off" | "" => {}
                _ => return None,
            }
        }
        Some(options)
    }
}

/// A wheel as it is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub radius: f32,
    pub width: f32,
    /// The car's own grip and brake torque words (wheel +0xE4, +0x108).
    pub grip: f32,
    pub torque: f32,
}

/// What a wheel did in one step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// N, 0 in the air.
    pub load: f32,
    /// Tyre force across and along the wheel (N).
    pub force: [f32; 2],
    /// Sliding speed of the tread across and along the wheel (m/s).
    pub slip: [f32; 2],
    /// N m and rad/s.
    pub brake: f32,
    pub spin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub build: Build,
    /// °C.
    pub surface: f32,
    pub bulk: f32,
    pub disc: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heat {
    pub options: Options,
    pub class: Class,
    pub wheels: [Wheel; 4],
}

/// Grip lost per K of surface above the best range. A sliding drift tyre loses
/// 0.4 % per K (Kobayashi 2024); AUTHORED: half as much again, to be felt.
const OVERHEAT: f32 = 0.006;
/// What a smoking tyre keeps. AUTHORED, no measurement found: a car caught at
/// a wall must still be able to spin itself free.
const LEAST: f32 = 0.7;
/// How far tyres and discs are warmed at the start, from the air to `best[0]`
/// and `warm`.
const START: [f32; 2] = [0.3, 0.6];

/// Rubber: J/(m³ K).
const RUBBER: f32 = 1100. * 1900.;
/// Depth of the surface layer and of the bulk below it (m).
const LAYERS: [f32; 2] = [0.002, 0.010];
/// Between the two, W/(m² K).
const INNER: f32 = 200.;
/// Share of the sliding power that heats the tyre. Two bodies share it by how
/// well they conduct: rubber about 700, asphalt about 1500 W s^0.5/(m² K).
const SLIDING: f32 = 0.3;
/// Share of force times distance rolled that heats the bulk: load, tyre force.
const BENDING: [f32; 2] = [0.005, 0.002];
/// Contact patch: load over this pressure (Pa), W/(m² K) into the road.
const PRESSURE: f32 = 200_000.;
const TO_ROAD: f32 = 4000.;
/// Tread to air, W/(m² K): at rest and per m/s. The form of Harsh and
/// Shyrokau 2019, eq. 8, who have 2 per m/s.
const TO_AIR: [f32; 2] = [10., 3.];

/// Above this (°C) the outermost rubber leaves as smoke and takes its heat
/// along, W/(m² K) over the tread. Thermal cameras see 160 °C after five seconds
/// of wheelspin; the rest is AUTHORED, so that a burnout levels off near 200.
const SMOKE: [f32; 2] = [180., 2000.];

/// Disc: kg per N m of brake torque, the lightest one, J/(kg K), m² per kg.
const DISC: [f32; 4] = [0.0045, 3., 500., 0.042];
/// Share of the brake power that the disc takes (Neys 2012: 93 % and more).
const INTO_DISC: f32 = 0.95;
/// Radiation: emissivity times the Stefan-Boltzmann constant.
const RADIATION: f32 = 0.7 * 5.670_374e-8;

impl Heat {
    /// Discs as after a formation lap, tyres after a slow one. A drift car has
    /// both warm: its driver spins the tyres against the brakes before a run.
    pub fn new(options: Options, class: Class, builds: [Build; 4]) -> Self {
        let [tyres, discs] = if class == Class::Drift { [1.; 2] } else { START };
        let tyre = AIR + tyres * (class.compound().best[0] - AIR);
        let disc = AIR + discs * (class.pad().warm - AIR);
        Self { options, class, wheels: builds.map(|build| Wheel { build, surface: tyre, bulk: tyre, disc }) }
    }

    /// Every tyre and disc at a given temperature (°C), for tests and probes.
    pub fn set_temperatures(&mut self, tyre: f32, disc: f32) {
        for w in &mut self.wheels {
            (w.surface, w.bulk, w.disc) = (tyre, tyre, disc);
        }
    }

    /// Advance by `delta` seconds at `speed` m/s.
    pub fn step(&mut self, work: &[Work; 4], speed: f32, delta: f32) {
        let air = self.class.pad().air;
        for (w, work) in self.wheels.iter_mut().zip(work) {
            let sane = |v: f32| if v.is_finite() { v.abs() } else { 0. };
            let speed = sane(speed);
            if self.options.tyres {
                let area = std::f32::consts::TAU * w.build.radius * w.build.width;
                let [across, along] = work.force.map(sane);
                let sliding = SLIDING * (across * sane(work.slip[0]) + along * sane(work.slip[1]));
                let bending = speed * (BENDING[0] * sane(work.load) + BENDING[1] * (across + along));
                let inner = INNER * area * (w.surface - w.bulk);
                let road = TO_ROAD * (sane(work.load) / PRESSURE).min(area * 0.1) * (w.surface - ROAD);
                let smoke = SMOKE[1] * area * (w.surface - SMOKE[0]).max(0.);
                let lost = road + smoke + (TO_AIR[0] + TO_AIR[1] * speed) * area * (w.surface - AIR);
                w.surface += (sliding - inner - lost) * delta / (RUBBER * LAYERS[0] * area);
                w.bulk += (bending + inner) * delta / (RUBBER * LAYERS[1] * area);
                (w.surface, w.bulk) = (w.surface.clamp(0., 400.), w.bulk.clamp(0., 400.));
            }
            if self.options.brakes {
                let mass = (DISC[0] * w.build.torque).max(DISC[1]);
                let area = DISC[3] * mass;
                let kelvin = |c: f32| (c + 273.15).powi(2).powi(2);
                let lost = area
                    * ((air[0] + air[1] * speed) * (w.disc - AIR) + RADIATION * (kelvin(w.disc) - kelvin(AIR)));
                let power = INTO_DISC * sane(work.brake) * sane(work.spin);
                w.disc = (w.disc + (power - lost) * delta / (DISC[2] * mass)).clamp(0., 1500.);
            }
        }
    }

    /// Factor on wheel `i`'s grip.
    pub fn grip(&self, i: usize) -> f32 {
        if !self.options.tyres {
            return 1.;
        }
        let Compound { cold, best } = self.class.compound();
        // A slide heats the surface in seconds, and it cools as fast; warming up
        // takes the whole tyre.
        let Wheel { surface, bulk, .. } = self.wheels[i];
        let x = ((best[0] - 0.5 * (surface + bulk)) / (best[0] - AIR)).clamp(0., 1.);
        let hot = (1. - OVERHEAT * (surface - best[1]).max(0.)).max(LEAST);
        (1. - (1. - cold) * x * x) * hot
    }

    /// Factor on wheel `i`'s brake torque.
    pub fn brake(&self, i: usize) -> f32 {
        if !self.options.brakes {
            return 1.;
        }
        let Pad { cold, warm, fade, .. } = self.class.pad();
        let t = self.wheels[i].disc;
        let warming = 1. - (1. - cold) * ((warm - t) / (warm - AIR)).max(0.);
        let fading = 1. - (t - fade[0]).max(0.) / (fade[1] - fade[0]) / 3.;
        warming.min(fading).max(0.4)
    }

    /// Tyre `i` for a display: 0 in its best range, down to -1 at 20 °C, up to
    /// 1 where overheating costs all the grip it can.
    pub fn tyre_level(&self, i: usize) -> f32 {
        let Compound { best, .. } = self.class.compound();
        let Wheel { surface, bulk, .. } = self.wheels[i];
        let cold = ((0.5 * (surface + bulk) - best[0]) / (best[0] - AIR)).min(0.);
        let hot = OVERHEAT * (surface - best[1]).max(0.) / (1. - LEAST);
        (if hot > 0. { hot } else { cold }).clamp(-1., 1.)
    }

    /// Brake `i` for a display: 0 while it bites fully, down to -1 at 20 °C, up
    /// to 1 where a third of the bite is lost.
    pub fn brake_level(&self, i: usize) -> f32 {
        let Pad { warm, fade, .. } = self.class.pad();
        let t = self.wheels[i].disc;
        (((t - warm) / (warm - AIR)).min(0.) + (t - fade[0]).max(0.) / (fade[1] - fade[0])).clamp(-1., 1.)
    }

    /// How much of its usual braking the car still has, for a driver who plans
    /// his braking points: the tyres' mean grip, or what the brakes still
    /// give of `needed` (N), the force that locks all wheels.
    pub fn braking(&self, needed: f32) -> f32 {
        let force = |factor: &dyn Fn(usize) -> f32| -> f32 {
            (0..4).map(|i| factor(i) * self.wheels[i].build.torque / self.wheels[i].build.radius).sum()
        };
        let usual = force(&|_| 1.).min(needed);
        let brakes = if usual > 0. { force(&|i| self.brake(i)) / usual } else { 1. };
        let tyres = (0..4).map(|i| self.grip(i)).sum::<f32>() / 4.;
        tyres.min(brakes).min(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Options = Options { tyres: true, brakes: true };

    fn car(class: Class) -> Heat {
        Heat::new(BOTH, class, [Build { radius: 0.31, width: 0.25, grip: 1.9, torque: 1500. }; 4])
    }

    fn at(class: Class, tyre: f32, disc: f32) -> Heat {
        let mut heat = car(class);
        heat.set_temperatures(tyre, disc);
        heat
    }

    #[test]
    fn grip_is_best_in_the_working_range_and_never_above_the_cars_own() {
        for class in [Class::Road, Class::Sport, Class::Race, Class::Drift] {
            let Compound { cold, best } = class.compound();
            let grip = |t| at(class, t, 20.).grip(0);
            assert!((grip(20.) - cold).abs() < 1e-6);
            assert_eq!([grip(best[0]), grip(best[1])], [1.; 2]);
            assert!(grip(best[1] + 30.) < 0.95 && grip(400.) == LEAST);
            let all: Vec<f32> = (0..400).map(|t| grip(t as f32)).collect();
            assert!(all.iter().all(|&g| (cold.min(LEAST)..=1.).contains(&g)));
            assert!(all.windows(2).all(|p| (p[1] - p[0]).abs() < 0.02), "no step in the curve");
        }
    }

    #[test]
    fn pads_need_warmth_and_fade_when_too_hot() {
        for class in [Class::Road, Class::Sport, Class::Race, Class::Drift] {
            let Pad { cold, warm, fade, .. } = class.pad();
            let brake = |t| at(class, 80., t).brake(0);
            assert!((brake(20.) - cold).abs() < 1e-6);
            assert_eq!([brake(warm), brake(fade[0])], [1.; 2]);
            assert!((brake(fade[1]) - 2. / 3.).abs() < 1e-5);
            assert_eq!(brake(1500.), 0.4);
        }
    }

    #[test]
    fn one_hard_stop_heats_the_disc_by_the_energy_it_took() {
        // 1140 kg from 60 to 20 m/s in 4 s, a quarter of it at each wheel.
        let mut heat = at(Class::Race, 80., 300.);
        let (mut speed, delta) = (60f32, 0.016);
        while speed > 20. {
            let force = 1140. * 10. / 4.;
            let work = Work { load: 2800., brake: force * 0.31, spin: speed / 0.31, ..Default::default() };
            heat.step(&[work; 4], speed, delta);
            speed -= 10. * delta;
        }
        // 0.95 x 456 kJ into 6.75 kg: 128 K without any cooling.
        let rise = heat.wheels[0].disc - 300.;
        assert!((100. ..128.).contains(&rise), "{rise}");
        // It cools again on the straight, faster the faster the car goes.
        let cool = |speed: f32| {
            let mut heat = at(Class::Race, 80., 500.);
            (0..625).for_each(|_| heat.step(&[Work::default(); 4], speed, delta));
            500. - heat.wheels[0].disc
        };
        assert!(cool(60.) > cool(10.) && cool(10.) > 10., "{} {}", cool(60.), cool(10.));
    }

    #[test]
    fn a_sliding_tyre_overheats_on_its_surface_and_a_parked_one_cools() {
        let mut heat = at(Class::Road, 80., 20.);
        let slide = Work { load: 3500., force: [5000., 0.], slip: [12., 0.], ..Default::default() };
        (0..3750).for_each(|_| heat.step(&[slide; 4], 20., 0.016));
        let w = heat.wheels[0];
        assert!(w.surface > w.bulk + 20. && w.surface < 250., "{w:?}");
        assert!(heat.grip(0) < 0.9);
        // Rolling straight for 20 s brings most of the grip back.
        let roll = Work { load: 3500., ..Default::default() };
        (0..1250).for_each(|_| heat.step(&[roll; 4], 40., 0.016));
        assert!(heat.grip(0) > 0.95, "{:?}", heat.wheels[0]);
        let mut parked = at(Class::Road, 80., 20.);
        (0..60_000).for_each(|_| parked.step(&[Work { load: 3500., ..Default::default() }; 4], 0., 0.016));
        assert!(parked.wheels[0].bulk < 45. && parked.wheels[0].bulk > 20., "{:?}", parked.wheels[0]);
    }

    #[test]
    fn a_burnout_levels_off_in_its_own_smoke() {
        for class in [Class::Road, Class::Sport, Class::Race, Class::Drift] {
            let mut heat = car(class);
            let spin = |slip| Work { load: 3500., force: [0., 3000.], slip: [0., slip], ..Default::default() };
            let mut after = |slip| {
                (0..1875).for_each(|_| heat.step(&[spin(slip); 4], 0., 0.016));
                heat.wheels[0].surface
            };
            let [slow, fast] = [after(20.), after(50.)];
            assert!(slow > 100. && fast > slow && fast < 250., "{class:?} {slow} {fast}");
            assert_eq!(heat.grip(0), LEAST);
        }
    }

    #[test]
    fn what_is_off_stays_out_of_the_way() {
        let build = car(Class::Race).wheels[0].build;
        let work = Work { load: 3000., force: [4000.; 2], slip: [3.; 2], brake: 1500., spin: 150. };
        for (options, tyres, brakes) in [
            (Options { tyres: true, brakes: false }, true, false),
            (Options { tyres: false, brakes: true }, false, true),
        ] {
            let mut heat = Heat::new(options, Class::Race, [build; 4]);
            let before = heat.wheels[0];
            (0..100).for_each(|_| heat.step(&[work; 4], 50., 0.016));
            assert_eq!(heat.wheels[0].surface != before.surface, tyres);
            assert_eq!(heat.wheels[0].disc != before.disc, brakes);
            assert!(tyres || heat.grip(0) == 1.);
            assert!(brakes || heat.brake(0) == 1.);
        }
        assert_eq!(Options::parse("tyres, brakes"), Some(BOTH));
        assert_eq!(Options::parse("off"), Some(Options::default()));
        assert_eq!(Options::parse("engine"), None);
    }

    #[test]
    fn nonsense_input_never_leaves_the_range() {
        let mut heat = car(Class::Sport);
        let bad = Work { load: f32::NAN, force: [f32::INFINITY, -1e9], slip: [1e9, f32::NAN], brake: 1e12, spin: 1e6 };
        (0..50).for_each(|_| heat.step(&[bad; 4], f32::NAN, 0.016));
        for i in 0..4 {
            assert!((0.4..=1.).contains(&heat.grip(i)) && (0.4..=1.).contains(&heat.brake(i)));
        }
    }

    #[test]
    fn a_driver_brakes_earlier_with_faded_brakes_or_cold_tyres() {
        let needed = 20_000.;
        assert_eq!(at(Class::Race, 90., 400.).braking(needed), 1.);
        assert!(at(Class::Race, 90., 950.).braking(needed) < 0.7);
        assert!((at(Class::Race, 20., 400.).braking(needed) - 0.72).abs() < 1e-5);
        // Brakes far stronger than the tyres may fade a little unnoticed.
        assert_eq!(at(Class::Race, 90., 750.).braking(10_000.), 1.);
    }

    #[test]
    fn the_display_levels_follow_the_grip_and_the_bite() {
        for class in [Class::Road, Class::Sport, Class::Race, Class::Drift] {
            let (best, pad) = (class.compound().best, class.pad());
            let levels = |tyre, disc| (at(class, tyre, disc).tyre_level(0), at(class, tyre, disc).brake_level(0));
            assert_eq!(levels(20., 20.), (-1., -1.));
            assert_eq!(levels(best[0], pad.warm), (0., 0.));
            assert_eq!(levels(best[1], pad.fade[0]), (0., 0.));
            assert!((levels(best[1] + (1. - LEAST) / OVERHEAT, pad.fade[1]).0 - 1.).abs() < 1e-5);
            assert_eq!(levels(400., 1500.), (1., 1.));
        }
    }

    #[test]
    fn only_drift_cars_start_with_their_full_grip_and_bite() {
        for class in [Class::Road, Class::Sport, Class::Race, Class::Drift] {
            let (grip, brake) = (car(class).grip(0), car(class).brake(0));
            let full = class == Class::Drift;
            assert_eq!(brake == 1., full, "{class:?} {brake}");
            assert!(if full { grip == 1. } else { (0.8..0.95).contains(&grip) }, "{class:?} {grip}");
        }
    }

    #[test]
    fn a_racing_series_decides_the_class() {
        assert_eq!(Class::of_series(["pro_tuned", "gt2"]), Class::Race);
        assert_eq!(Class::of_series(["drift_battle", "pro_tuned"]), Class::Drift);
        assert_eq!(Class::of_series(["pro_muscle"]), Class::Road);
        assert_eq!(Class::of_series([]), Class::Sport);
    }
}
