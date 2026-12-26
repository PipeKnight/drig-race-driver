//! The effects of a contact of a car or of a part it drags: the scrape that
//! follows it while it slides, and the single effects of both materials by the
//! strength of the contact (0x65CA30, 0x65CDE0 → 0x65BA10, 0x636730, 0x635C20;
//! docs/GROUND_EFFECTS_RESEARCH.md). The names come from
//! `effects/particleMaterials.xml` of the purchased installation. This module
//! decides; `grid-app::contact_sparks` draws.
use crate::tyre_smoke::{Node, read_xml};
use std::{collections::HashMap, path::Path};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// 0x67C9B0: the sliding speeds (m/s) at which a scrape starts and is full.
pub const SCRAPE_SPEED: [f32; 2] = [5., 15.];
/// 0x65BA10: a scrape needs |cos| of the velocity to the normal below this.
const SCRAPE_COSINE: f32 = 0.3;
/// 0x636730: the seconds a scrape outlives its last contact; the shorter one
/// for a start at up to 2 m/s.
const HOLD: f32 = 0.3;
const SLOW_HOLD: f32 = 0.2;
const SLOW: f32 = 2.;
/// 0x636730: how far (m) the next contact may be from a scrape just started
/// and from one already moved.
const FIRST_REACH: f32 = 100.;
const REACH: f32 = 50.;
/// `effects/vehiclepfxconfig.xml` `<collisions>`: the least speeds of the
/// low, medium and high effects (0x67C620).
const IMPACT_SPEEDS: [f32; 3] = [0.2, 4., 10.];

/// One `PARTICLE` of `particleMaterials.xml` (0x5BBDC0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    /// Low, medium and high effect; `effectName` where there is no `effects`.
    pub impacts: [Option<String>; 3],
    pub scrape: Option<String>,
    pub priority: i32,
    /// `sparks hardness`: above 0 a flat wheel's rim sparks on it (0x6574F0).
    pub hardness: f32,
}

/// The materials by name and the material name of each surface code.
#[derive(Clone, Debug, Default)]
pub struct Materials {
    named: HashMap<String, Material>,
    surfaces: HashMap<[u8; 4], String>,
    /// The names in order, for [`Materials::index`].
    names: Vec<String>,
}

/// What a contact met: a physical material's code or a particle material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Code([u8; 4]),
    Named(&'static str),
}

fn effect(name: Option<&str>) -> Option<String> {
    name.filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("none"))
        .map(str::to_owned)
}

impl Materials {
    pub fn load(root: &Path) -> Result<Self, Error> {
        let materials = read_xml(&root.join("effects/particleMaterials.xml")).map_err(|e| e.to_string())?;
        let surfaces = read_xml(&root.join("surface_materials.xml")).map_err(|e| e.to_string())?;
        Ok(Self::of(&materials, &surfaces))
    }

    fn of(materials: &Node, surfaces: &Node) -> Self {
        let named: HashMap<_, _> = materials
            .all("PARTICLE")
            .filter_map(|p| {
                let common = effect(p.attr("effectName"));
                let impacts = match p.child("effects") {
                    Some(e) => ["low", "medium", "high"].map(|k| effect(e.attr(k))),
                    None => std::array::from_fn(|_| common.clone()),
                };
                let priority = p.attr("priority").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                let scrape = effect(p.attr("scrapeEffect"));
                let hardness = p.child("sparks").and_then(|s| s.attr("hardness")?.trim().parse().ok()).unwrap_or(0.);
                Some((p.attr("name")?.to_owned(), Material { impacts, scrape, priority, hardness }))
            })
            .collect();
        let surfaces = surfaces
            .all("MATERIAL")
            .filter_map(|m| {
                let code = m.attr("name")?.as_bytes().try_into().ok()?;
                Some((code, m.child("PARTICLE")?.attr("name")?.to_owned()))
            })
            .collect();
        let mut names: Vec<String> = named.keys().cloned().collect();
        names.sort_unstable();
        Self { named, surfaces, names }
    }

    pub fn named(&self, name: &str) -> Option<&Material> {
        self.named.get(name)
    }

    /// The particle material of a surface; 0x65CA30 leaves out `PAFX`.
    pub fn surface(&self, surface: Surface) -> Option<&Material> {
        self.named(self.name(&surface)?)
    }

    fn name<'a>(&'a self, surface: &'a Surface) -> Option<&'a str> {
        const SILENT: [u8; 4] = *b"PAFX";
        match surface {
            Surface::Code(SILENT) => None,
            Surface::Code(code) => self.surfaces.get(code).map(String::as_str),
            Surface::Named(name) => Some(name),
        }
    }

    /// The number of a surface's material, the same in a race and its replay.
    pub fn index(&self, surface: Surface) -> Option<u16> {
        let name = self.name(&surface)?;
        self.names.binary_search_by(|n| n.as_str().cmp(name)).ok()?.try_into().ok()
    }

    /// The material with the number of [`Materials::index`].
    pub fn at(&self, index: u16) -> Option<&Material> {
        self.named(self.names.get(usize::from(index))?)
    }

    /// Whether a flat wheel's rim sparks on this surface.
    pub fn sparks(&self, code: [u8; 4]) -> bool {
        self.surface(Surface::Code(code)).is_some_and(|m| m.hardness > 0.)
    }

    /// Every effect a part of a car on any surface may ask for, sorted.
    pub fn effects(&self) -> Vec<&str> {
        let mut names: Vec<&str> = (self.surfaces.values())
            .filter_map(|name| self.named.get(name))
            .chain(self.named.iter().filter(|(n, _)| n.starts_with("CAR_")).map(|(_, m)| m))
            .flat_map(|m| m.impacts.iter().chain([&m.scrape]).flatten())
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }
}

/// A contact between a car or its part (first) and something else (second).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    /// Towards the first.
    pub normal: [f32; 3],
    /// Each side's velocity at the point.
    pub velocities: [[f32; 3]; 2],
    /// Each side's impulse over its mass (m/s).
    pub strengths: [f32; 2],
}

impl Meeting {
    /// The velocity of the first over the second, across the normal.
    pub fn slide(&self) -> [f32; 3] {
        let [own, other] = self.velocities;
        let relative: [f32; 3] = std::array::from_fn(|k| own[k] - other[k]);
        let along = dot(relative, self.normal);
        std::array::from_fn(|k| relative[k] - along * self.normal[k])
    }

    /// Whether any material could start an effect here.
    pub fn matters(&self) -> bool {
        self.strengths.iter().any(|&s| s >= IMPACT_SPEEDS[0]) || length(self.slide()) > SCRAPE_SPEED[0]
    }
}

/// What one contact starts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decision<'a> {
    pub scrape: Option<&'a str>,
    /// The first's effect and, without a scrape, the second's.
    pub impacts: [Option<&'a str>; 2],
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

/// 0x65BA10 for a contact of the materials `own` and `other`.
pub fn decide<'a>(own: &'a Material, other: &'a Material, meeting: &Meeting) -> Decision<'a> {
    let velocity = meeting.velocities[0];
    let slides = length(meeting.slide()) > SCRAPE_SPEED[0]
        && dot(velocity, meeting.normal).abs() < SCRAPE_COSINE * length(velocity);
    let scrape = other.scrape.as_deref().filter(|_| slides).and_then(|floor| {
        if own.priority > other.priority { own.scrape.as_deref() } else { Some(floor) }
    });
    let impact = |m: &'a Material, strength: f32| {
        let level = IMPACT_SPEEDS.iter().rposition(|&least| strength >= least)?;
        m.impacts[level].as_deref()
    };
    let [first, second] = meeting.strengths;
    Decision { scrape, impacts: [impact(own, first), impact(other, second).filter(|_| scrape.is_none())] }
}

/// The one scrape of the race (the manager's +0x170 block).
#[derive(Clone, Debug, PartialEq)]
pub struct Scrape {
    pub effect: String,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    /// The slide when it started: the axes and the particles' inheritance.
    pub velocity: [f32; 3],
    /// Counts the starts, so a drawer can tell a new scrape from a moved one.
    pub serial: u64,
    left: f32,
    reach: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Scraper {
    pub running: Option<Scrape>,
    started: u64,
}

impl Scraper {
    /// 0x636730: moves the running scrape of the same effect to the contact,
    /// or stops it and starts another. One too far away is left alone.
    pub fn touch(&mut self, effect: &str, point: [f32; 3], normal: [f32; 3], velocity: [f32; 3]) {
        if let Some(s) = self.running.as_mut().filter(|s| s.effect == effect) {
            if length(std::array::from_fn(|k| point[k] - s.point[k])) < s.reach {
                (s.point, s.left, s.reach) = (point, HOLD, REACH);
            }
            return;
        }
        self.started += 1;
        self.running = Some(Scrape {
            effect: effect.to_owned(),
            point,
            normal,
            velocity,
            serial: self.started,
            left: if length(velocity) <= SLOW { SLOW_HOLD } else { HOLD },
            reach: FIRST_REACH,
        });
    }

    /// 0x635C20, once per frame.
    pub fn update(&mut self, dt: f32) {
        if let Some(s) = &mut self.running {
            s.left -= dt;
            if s.left < 0. {
                self.running = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tyre_smoke::parse_plain;

    fn materials() -> Materials {
        let particles = r#"<PARTICLEMATERIALS>
<PARTICLE name="CAR_BUMPER" effectName="none" scrapeEffect="Bumper" priority="1"><effects high="none" medium="none" low="none"/></PARTICLE>
<PARTICLE name="CAR_DOOR" effectName="Other" scrapeEffect="Floor"><effects high="H" medium="M" low="L"/></PARTICLE>
<PARTICLE name="TARMAC" effectName="None" scrapeEffect="Floor"/>
<PARTICLE name="GRAVEL" effectName="Stones" scrapeEffect="Stones" priority="1"/>
<PARTICLE name="MUD" effectName="Dirt"/>
</PARTICLEMATERIALS>"#;
        let surfaces = r#"<MATERIALS><MATERIAL name="TARM"><PARTICLE name="TARMAC"/></MATERIAL></MATERIALS>"#;
        Materials::of(&parse_plain(particles).unwrap(), &parse_plain(surfaces).unwrap())
    }

    const UP: [f32; 3] = [0., 1., 0.];

    /// A part that moves at `velocity` over the road.
    fn over(velocity: [f32; 3]) -> Meeting {
        Meeting { normal: UP, velocities: [velocity, [0.; 3]], strengths: [length(velocity); 2] }
    }

    #[test]
    fn the_higher_priority_names_the_scrape() {
        let m = materials();
        let [bumper, door, tarmac, gravel, mud] =
            ["CAR_BUMPER", "CAR_DOOR", "TARMAC", "GRAVEL", "MUD"].map(|n| m.named(n).unwrap());
        let fast = &over([20., 0., 0.]);
        assert_eq!(decide(bumper, tarmac, fast), Decision { scrape: Some("Bumper"), impacts: [None, None] });
        assert_eq!(decide(bumper, gravel, fast).scrape, Some("Stones"));
        assert_eq!(decide(door, tarmac, fast), Decision { scrape: Some("Floor"), impacts: [Some("H"), None] });
        // A road without a scrape effect has none, whatever the part's.
        assert_eq!(decide(bumper, mud, fast), Decision { scrape: None, impacts: [None, Some("Dirt")] });
    }

    #[test]
    fn slow_or_steep_contacts_only_hit() {
        let m = materials();
        let (door, tarmac) = (m.named("CAR_DOOR").unwrap(), m.surface(Surface::Code(*b"TARM")).unwrap());
        for (velocity, scrape, hit) in [
            ([5., 0., 0.], None, Some("M")),
            ([5.1, 0., 0.], Some("Floor"), Some("M")),
            ([3., 0., 0.], None, Some("L")),
            ([0.1, 0., 0.], None, None),
            ([10., -4., 0.], None, Some("H")),
        ] {
            let d = decide(door, tarmac, &over(velocity));
            assert_eq!((d.scrape, d.impacts[0]), (scrape, hit), "{velocity:?}");
        }
    }

    #[test]
    fn two_cars_scrape_by_their_difference_and_hit_by_their_own_impulse() {
        let m = materials();
        let door = m.named("CAR_DOOR").unwrap();
        let side = |other: f32, strengths| Meeting {
            normal: [0., 0., 1.],
            velocities: [[30., 0., 0.], [other, 0., 0.]],
            strengths,
        };
        // Side by side at the same speed nothing slides; both materials show.
        let d = decide(door, door, &side(28., [12., 0.3]));
        assert_eq!(d, Decision { scrape: None, impacts: [Some("H"), Some("L")] });
        let d = decide(door, door, &side(20., [0.1, 5.]));
        assert_eq!(d, Decision { scrape: Some("Floor"), impacts: [None, None] });
        assert!(side(20., [0.; 2]).matters() && !side(28., [0.1; 2]).matters());
        // A car that stands is scraped by nothing of its own (0 / 0).
        let parked = Meeting { velocities: [[0.; 3], [30., 0., 0.]], ..side(0., [0.; 2]) };
        assert_eq!(decide(door, door, &parked).scrape, None);
    }

    #[test]
    fn pafx_has_no_effects() {
        let m = materials();
        assert!(m.surface(Surface::Code(*b"PAFX")).is_none() && m.surface(Surface::Code(*b"NONE")).is_none());
        assert_eq!(m.surface(Surface::Named("MUD")), m.named("MUD"));
    }

    #[test]
    fn one_scrape_follows_the_part_and_ends_after_it() {
        let mut s = Scraper::default();
        s.touch("Floor", [0.; 3], UP, [10., 0., 0.]);
        for k in 1..=20 {
            s.update(0.1);
            s.touch("Floor", [k as f32, 0., 0.], UP, [10., 0., 0.]);
        }
        let running = s.running.clone().unwrap();
        assert_eq!((running.serial, running.point[0]), (1, 20.));
        // Another car's part far away does not take it over.
        s.touch("Floor", [200., 0., 0.], UP, [10., 0., 0.]);
        assert_eq!(s.running.as_ref().unwrap().point[0], 20.);
        s.touch("Bumper", [21., 0., 0.], UP, [10., 0., 0.]);
        assert_eq!(s.running.as_ref().unwrap().serial, 2);
        s.update(0.29);
        assert!(s.running.is_some());
        s.update(0.02);
        assert!(s.running.is_none());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_games_bumper_sparks_on_tarmac() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let m = Materials::load(Path::new(&root)).unwrap();
        let (bumper, tarmac) = (m.named("CAR_BUMPER").unwrap(), m.named("TARMAC").unwrap());
        assert_eq!(decide(bumper, tarmac, &over([30., 0., 0.])).scrape, Some("Bumper_Sparks"));
        assert!(m.surfaces.len() > 20 && m.effects().contains(&"C_Car_Floor"));
        assert!(m.sparks(*b"STDR") && m.sparks(*b"GRAS") && !m.sparks(*b"LGDR") && !m.sparks(*b"SAND"));
        for name in m.effects() {
            let file = Path::new(&root).join(format!("effects/particle_systems/{name}.xml"));
            // The game names two effects of potholes that it does not ship.
            assert_eq!(file.exists(), !name.starts_with("collision_water_"), "{name}");
        }
    }
}
