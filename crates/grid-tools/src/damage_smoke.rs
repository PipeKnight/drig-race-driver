//! When a car's damaged engine, radiator or turbo smokes: the `<damage>` part
//! of `effects/vehiclepfxconfig.xml` and the original's per-frame rules for it
//! (docs/DAMAGE_SMOKE.md). Every car nearer than the effect distance runs them
//! (0x63F080); they only read the damage levels (0x99A4D0).
use crate::tyre_smoke::{Node, read_xml};
use std::path::Path;

type Error = Box<dyn std::error::Error>;

/// One damaged part's effect, between two damage levels.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The car's node it comes from. A car without the node shows none.
    pub node: String,
    /// The particle system.
    pub effect: String,
    /// `min` and `max` damageAmount: nothing up to the first; the rate runs
    /// from one to the other and holds outside them.
    pub levels: [f32; 2],
    /// Particles per second at the two levels: ten times effectMultiplier
    /// (0xCAFA58).
    pub rates: [f32; 2],
}

/// The parts in the original's update order.
pub const PARTS: [&str; 3] = ["engine", "turbo", "radiator"];
pub const ENGINE: usize = 0;
pub const TURBO: usize = 1;
pub const RADIATOR: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// By [`PARTS`]; the engine's with the bonnet on.
    pub sources: [Source; 3],
    /// The engine's node and system once the bonnet is off.
    pub bonnet_off: Source,
    /// Speed at which every part's smoke has thinned out to nothing: the
    /// engine's `smokeSpeedMax` (+C40). The radiator's own is never read.
    pub speed_max: f32,
}

/// What the smoke reads of a car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levels {
    /// Engine temperature (vehicle +CDFC), radiator (+CDF8) and turbo (+CDF4).
    pub engine: f32,
    pub radiator: f32,
    pub turbo: f32,
    /// Vehicle +1648 (0x98DCC0).
    pub speed: f32,
}

impl Levels {
    /// From a car's vehicle words. A wreck raises the turbo's level only on
    /// a car with a turbo (+104D at 0xA032E3); the port's model raises it on
    /// every car, so the others read 0 here.
    pub fn vehicle(words: &[u32]) -> Self {
        let f = |o: usize| words.get(o / 4).copied().map_or(0., f32::from_bits);
        Self {
            engine: f(0xcdfc),
            radiator: f(0xcdf8),
            turbo: if has_turbo(words) { f(0xcdf4) } else { 0. },
            speed: f(0x1648),
        }
    }
    fn of(&self, part: usize) -> f32 {
        [self.engine, self.turbo, self.radiator][part]
    }
}

/// Vehicle +104D: the car has a turbo.
pub fn has_turbo(words: &[u32]) -> bool {
    words.get(0x104c / 4).is_some_and(|w| w >> 8 & 255 != 0)
}

impl Source {
    /// Particles per second at a level and speed; None while the part gives
    /// off nothing (0x634DA0, 0x6355B0, 0x635280).
    pub fn rate(&self, level: f32, speed: f32, speed_max: f32) -> Option<f32> {
        let [from, to] = self.levels;
        if level.is_nan() || level <= from {
            return None;
        }
        let t = ((level - from) / (to - from)).clamp(0., 1.);
        let rate = self.rates[0] + t * (self.rates[1] - self.rates[0]);
        Some(rate * (1. - (speed.abs() / speed_max).clamp(0., 1.)))
    }
}

impl Config {
    pub fn load(root: &Path) -> Result<Self, Error> {
        Self::read(&read_xml(&root.join("effects/vehiclepfxconfig.xml"))?)
    }

    fn read(root: &Node) -> Result<Self, Error> {
        let damage = root.child("damage").ok_or("vehicle pfx without damage")?;
        let part = |name: &str| damage.child(name).ok_or_else(|| format!("damage without {name}"));
        let number = |n: &Node, key: &str| -> Result<f32, Error> {
            let text = n.attr(key).ok_or_else(|| format!("{key} absent"))?;
            let value: f32 = text.trim().parse()?;
            if value.is_finite() { Ok(value) } else { Err(format!("{key} is not finite").into()) }
        };
        let source = |place: &Node, part: &Node| -> Result<Source, Error> {
            let ends = ["min", "max"].map(|k| part.child(k));
            let [Some(min), Some(max)] = ends else {
                return Err("damage effect without its two levels".into());
            };
            let text = |key: &str| place.attr(key).map(str::to_owned).ok_or_else(|| format!("{key} absent"));
            Ok(Source {
                node: text("nodename")?,
                effect: text("effectname")?,
                levels: [number(min, "damageAmount")?, number(max, "damageAmount")?],
                rates: [10. * number(min, "effectMultiplier")?, 10. * number(max, "effectMultiplier")?],
            })
        };
        let engine = part("engine")?;
        let bonnet = |name: &str| engine.child(name).ok_or_else(|| format!("engine without {name}"));
        let speed_max = number(engine.child("transitions").ok_or("engine without transitions")?, "smokeSpeedMax")?;
        if speed_max <= 0. {
            return Err("smokeSpeedMax is not positive".into());
        }
        Ok(Self {
            sources: [
                source(bonnet("bonnet_attached")?, engine)?,
                source(part("turbo")?, part("turbo")?)?,
                source(part("radiator")?, part("radiator")?)?,
            ],
            bonnet_off: source(bonnet("bonnet_detached")?, engine)?,
            speed_max,
        })
    }

    /// A part's source and its rate now; None while it gives off nothing.
    pub fn smoking(&self, part: usize, levels: &Levels, bonnet_off: bool) -> Option<(&Source, f32)> {
        let source = if part == ENGINE && bonnet_off { &self.bonnet_off } else { &self.sources[part] };
        Some((source, source.rate(levels.of(part), levels.speed, self.speed_max)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        // The layout of the shipped file with numbers of our own.
        let text = r#"<neracing_effects><damage>
            <engine>
              <bonnet_attached nodename="a" emission="node" effectname="A" />
              <bonnet_detached nodename="b" emission="node" effectname="B" />
              <min damageAmount="0.9" effectMultiplier="1.0" />
              <max damageAmount="0.1" effectMultiplier="1.0" />
              <transitions smokeSpeedMax="8.0" />
            </engine>
            <radiator nodename="a" emission="node" effectname="R">
              <min damageAmount="0.25" effectMultiplier="8.0" />
              <max damageAmount="0.75" effectMultiplier="0.0" />
              <transitions smokeSpeedMax="99.0" />
            </radiator>
            <turbo nodename="t" emission="node" effectname="T">
              <min damageAmount="0.25" effectMultiplier="2.0" />
              <max damageAmount="0.75" effectMultiplier="3.0" />
            </turbo>
          </damage></neracing_effects>"#;
        Config::read(&crate::tyre_smoke::parse_plain(text).unwrap()).unwrap()
    }

    #[test]
    fn each_part_smokes_above_its_first_level_and_thins_out_with_speed() {
        let c = config();
        let rate = |part, levels: Levels| c.smoking(part, &levels, false).map(|(_, r)| r);
        let radiator = |radiator, speed| rate(RADIATOR, Levels { radiator, speed, ..default() });
        assert_eq!(radiator(0.25, 0.), None);
        assert_eq!(radiator(0.5, 0.), Some(40.));
        // A lost radiator has no water left.
        assert_eq!(radiator(1., 0.), Some(0.));
        // The engine's speed limit holds for every part, backwards too.
        assert_eq!(radiator(0.5, -4.), Some(20.));
        assert_eq!(radiator(0.5, 30.), Some(0.));
        let turbo = |turbo| rate(TURBO, Levels { turbo, ..default() });
        assert_eq!((turbo(0.25), turbo(0.5), turbo(1.)), (None, Some(25.), Some(30.)));
        // The engine's levels run the other way: all of it above the first.
        let engine = |engine| rate(ENGINE, Levels { engine, ..default() });
        assert_eq!((engine(0.9), engine(0.91), engine(1.)), (None, Some(10.), Some(10.)));
        assert_eq!(rate(ENGINE, Levels { engine: f32::NAN, ..default() }), None);
    }

    fn default() -> Levels {
        Levels::default()
    }

    #[test]
    fn an_engine_without_its_bonnet_uses_the_other_place() {
        let c = config();
        let hot = Levels { engine: 1., ..default() };
        assert_eq!(c.smoking(ENGINE, &hot, false).unwrap().0.effect, "A");
        let off = c.smoking(ENGINE, &hot, true).unwrap();
        assert_eq!((off.0.node.as_str(), off.0.effect.as_str(), off.1), ("b", "B", 10.));
        let steam = Levels { radiator: 0.5, ..default() };
        assert_eq!(c.smoking(RADIATOR, &steam, true).unwrap().0.effect, "R");
    }

    #[test]
    fn a_car_without_a_turbo_has_no_turbo_level() {
        let mut words = vec![0u32; 0xce00 / 4];
        for (at, v) in [(0xcdf4, 1f32), (0xcdf8, 0.5), (0xcdfc, 0.75), (0x1648, 3.)] {
            words[at / 4] = v.to_bits();
        }
        let mut expected = Levels { engine: 0.75, radiator: 0.5, turbo: 0., speed: 3. };
        assert_eq!(Levels::vehicle(&words), expected);
        words[0x104c / 4] = 0x100;
        expected.turbo = 1.;
        assert_eq!(Levels::vehicle(&words), expected);
        assert_eq!(Levels::vehicle(&[]), default());
    }

    #[test]
    #[ignore = "needs the local GRID installation"]
    fn the_shipped_levels_load() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let c = Config::load(&root).unwrap();
        assert_eq!(c.speed_max, 7.);
        assert_eq!(c.sources[ENGINE].levels, [0.99, 0.1]);
        assert_eq!(c.sources[ENGINE].rates, [10., 10.]);
        assert_eq!((c.sources[RADIATOR].levels, c.sources[RADIATOR].rates), ([0.2, 0.8], [80., 0.]));
        assert_eq!((c.sources[TURBO].levels, c.sources[TURBO].rates), ([0.2, 0.6], [20., 30.]));
    }
}
