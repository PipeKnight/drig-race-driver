//! "Extra damage sounds" (`[sound] extra_damage`, docs/AUDIO_RESEARCH.md §60): sounds the original
//! does not play, from samples its files hold unused. Off, nothing here sounds.
//! - A hanging part that slides on the road scrapes: one loop per car and [`Material`].
//! - A tyre bursts with `dam_tyreblow`; the original plays the lost wheel's `dam_wheelsep`.
//! - A flat tyre thumps once a turn (0x448BC0, which nothing in the original calls), its rim rolls
//!   and, while the wheel slides, scrapes (0x4541E0 and 0x453F90, no caller; -48 dB in the data). With
//!   the distance and the load the rubber wears through: it flaps harder, then the rim grinds.
//!
//! The project's own recordings ([`OWN`]) replace a sample when the bank has them ([`add_own`]).
//! Presentation only. Live cars and replays share [`Extra::frame`].
use crate::{
    collision_audio::{AI, Bank, PANEL_COLL, Variety},
    damage_audio::{Frame, Loop, Place, STEAM_SLOT, Shot, WHEELS},
    hud_audio::Sound,
};
use grid_formats::pssg;
use std::path::Path;

/// The unused burst sample, a variety of its own: the shipped `TyreBlow` names the flap sample.
pub const BURST: &str = "dam_tyreblow";
/// Its level [AUTHORED, §60]: at 0 dB the engine hides its attack at 1 to 3 kHz.
const BURST_DB: f32 = 6.;
const FLAP: &str = "FlappingWheels";
const RIM_ROLL: &str = "RimRolling";
const RIM_SCRAPE: &str = "RimScraping";
const ROAD: &str = "CarScrapeSideRoad";
/// The road material whose scrape info is another one than [`ROAD`]: grass.
const SOFT: &str = "CarScrapeSideOther";
const STEEL: &str = "CarScrapeSideMetal";

/// What a dragged part is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Painted plastic, fibreglass or sheet: the original's own scrape of a car's side on the road.
    Body,
    /// A chrome bumper ([`steel_bumpers`]).
    Steel,
    /// An exhaust.
    Pipe,
}
const MATERIALS: [Material; 3] = [Material::Body, Material::Steel, Material::Pipe];

/// The share of a bumper's triangles in "Shiny Metal" from which it is steel. In the shipped cars
/// the chrome bumpers have 0.40 (Challenger) to 1, all others about 0.12 at most.
const CHROME: f32 = 0.25;

/// Whether the front and the rear bumper of a car are chrome steel, by the materials of its model
/// (`_highLOD.pssg`).
pub fn steel_bumpers(bytes: &[u8]) -> Result<[bool; 2], grid_formats::Error> {
    let tree = pssg::read_tree(bytes)?;
    let mut triangles = [[0u32; 2]; 2];
    for (i, node) in tree.nodes.iter().enumerate() {
        if tree.name(i) != b"MATRIXPALETTERENDERINSTANCE" {
            continue;
        }
        let Some(joint) = node.parent.and_then(|p| tree.string(p, b"id").ok()) else { continue };
        // `x0_bumper_fm`: the prefix is the state and level of detail.
        let Some(at) = joint.windows(8).position(|w| w == b"bumper_f" || w == b"bumper_b") else { continue };
        let end = usize::from(joint[at + 7] == b'b');
        let count = tree.integer(i, b"indicesCountFromOffset")?;
        triangles[end][0] += count;
        if tree.string(i, b"shader")?.ends_with(b"Shiny Metal") {
            triangles[end][1] += count;
        }
    }
    Ok(triangles.map(|[all, chrome]| all > 0 && chrome as f32 >= CHROME * all as f32))
}

/// [`steel_bumpers`] of `model`; a model that cannot be read has plastic ones.
pub fn steel_of(root: &Path, model: &crate::car::Car) -> [bool; 2] {
    grid_formats::game_fs::read(root.join(model.file("_highLOD.pssg")))
        .ok()
        .and_then(|bytes| steel_bumpers(&bytes).ok())
        .unwrap_or_default()
}

/// The material of body part `part` (`loose_parts::PARTS`).
pub fn material(part: &str, steel: [bool; 2]) -> Material {
    if part.starts_with("exhaust") {
        Material::Pipe
    } else if part.starts_with("bumper_f") && steel[0] || part.starts_with("bumper_b") && steel[1] {
        Material::Steel
    } else {
        Material::Body
    }
}

/// Parts of the AudioMaterial names of loose ground (GRAVELTRAP, LIGHTDRYGRAV, HEAVDRYPEAG, ...).
const LOOSE: [&str; 5] = ["GRAV", "SAND", "DIRT", "PEAG", "LEAF"];

/// Whether the road material `name` (an AudioMaterial) is soft under a part: the shipped data say
/// so of grass only, and `metal` does not ring on loose ground either.
pub fn soft(bank: &Bank, name: Option<&str>, metal: bool) -> bool {
    let Some(name) = name else { return false };
    bank.car_scrape.get(name).is_some_and(|info| info == SOFT) || metal && LOOSE.iter().any(|l| name.contains(l))
}

/// What touches the road under one car, in the two words a replay keeps. The first: per [`Material`]
/// the sliding speed (6 bits of [`SPEED_STEP`], 0 = no contact) and, in bit 7, soft ground; from bit
/// 24, per wheel, soft ground under it. The second: per material where it touches, 5 bits each of
/// [`PLACE_STEP`] to the car's left and ahead of its origin, 16 = 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touching(pub [u32; 2]);
const SPEED_STEP: f32 = 0.8;
const PLACE_STEP: [f32; 2] = [0.1, 0.2];
impl Touching {
    /// Part of `material` slides at `speed` m/s at `place` (m to the car's left and ahead); the
    /// fastest part of a material counts.
    pub fn slide(&mut self, material: Material, speed: f32, place: [f32; 2], soft: bool) {
        let at = 8 * material as u32;
        let speed = ((speed / SPEED_STEP).round() as u32).min(63);
        let [state, places] = &mut self.0;
        if speed > *state >> at & 63 {
            *state = *state & !(255 << at) | (speed | u32::from(soft) << 7) << at;
            let step = |k: usize| ((place[k] / PLACE_STEP[k]).round() + 16.).clamp(0., 31.) as u32;
            let at = 10 * material as u32;
            *places = *places & !(1023 << at) | (step(0) | step(1) << 5) << at;
        }
    }
    pub fn soft_wheel(&mut self, wheel: usize) {
        self.0[0] |= 1 << (24 + wheel);
    }
    /// The sliding speed of `material`, where it touches the road and whether on soft ground.
    fn sliding(self, material: Material) -> Option<(f32, Place, bool)> {
        let bits = self.0[0] >> (8 * material as u32);
        let place = self.0[1] >> (10 * material as u32);
        let metres = |k: usize| ((place >> (5 * k) & 31) as f32 - 16.) * PLACE_STEP[k];
        let place = Place::At([metres(0), 0.2, metres(1)]);
        (bits & 63 != 0).then_some(((bits & 63) as f32 * SPEED_STEP, place, bits & 128 != 0))
    }
}

/// One wheel: whether its tyre is flat, whether it touches the ground, its angular speed (rad/s), its
/// radius and its load (N).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    pub flat: bool,
    pub grounded: bool,
    pub spin: f32,
    pub radius: f32,
    pub load: f32,
}

/// What the sounds read of a car, one vehicle tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub touching: Touching,
    pub wheels: [Wheel; 4],
    /// |velocity| of the car.
    pub speed: f32,
    /// [`Extra::worn`] as a replay recorded it; `None`: the wheels wear their tyres.
    pub worn: Option<[u8; 4]>,
}
impl Input {
    pub fn vehicle(words: &[u32], velocity: [f32; 4], touching: Touching) -> Self {
        let word = |o: usize| words.get(o / 4).copied().unwrap_or(0);
        let condition = crate::damage_audio::Condition::vehicle(words);
        Self {
            touching,
            wheels: std::array::from_fn(|i| {
                let o = 0x1990 + 0x150 * i;
                Wheel {
                    flat: condition.flat[i] && !condition.off[i],
                    grounded: word(o + 0xc0) != 0,
                    spin: f32::from_bits(word(o + 0x104)),
                    radius: f32::from_bits(word(o + 0xe0)),
                    load: f32::from_bits(word(o + 0x138)),
                }
            }),
            speed: velocity[..3].iter().map(|v| v * v).sum::<f32>().sqrt(),
            worn: None,
        }
    }
}

/// Loop slots of a car: a scrape per material, each wheel's rim rolling, scraping and grinding.
pub const SLOTS: usize = 15;
const ROLL_SLOT: usize = 3;
const SCRAPE_SLOT: usize = 7;
const GRIND_SLOT: usize = 11;
/// The metres under [`NOMINAL`] load (N) after which a flat tyre has worn to the rim [AUTHORED, §60.4].
const WORN: f32 = 200.;
const NOMINAL: f32 = 3000.;

/// A level in dB and a pitch over a range of speeds in m/s [AUTHORED, §60: set by the measured level
/// against the engine; the shipped infos are inaudible or, for the scrape, have no speed].
#[derive(Clone, Copy)]
struct Range {
    speed: [f32; 2],
    db: [f32; 2],
    pitch: [f32; 2],
}
impl Range {
    fn louder(self, db: f32) -> Self {
        Self { db: self.db.map(|v| v + db), ..self }
    }
    fn at(&self, speed: f32) -> (f32, f32) {
        let t = ((speed - self.speed[0]) / (self.speed[1] - self.speed[0])).clamp(0., 1.);
        let mix = |v: [f32; 2]| v[0] + (v[1] - v[0]) * t;
        (mix(self.db), mix(self.pitch))
    }
}
const DRAG: Range = Range { speed: [1., 25.], db: [-16., 0.], pitch: [0.85, 1.2] };
const ROLL: Range = Range { speed: [2., 40.], db: [-22., -8.], pitch: [0.8, 1.25] };
const SLIDE: Range = Range { speed: [2., 20.], db: [-16., -2.], pitch: [0.9, 1.1] };
/// The rim of a worn tyre on the road.
const GRIND: Range = Range { speed: [2., 30.], db: [-12., 2.], pitch: [0.85, 1.1] };
const THUMP: Range = Range { speed: [0.5, 15.], db: [-18., -4.], pitch: [0.9, 1.1] };
/// A loop's gain rises in about this time after its contact starts and falls in the second one after
/// it ends: a bouncing part chatters, it does not click.
const RISE: f32 = 0.03;
const FALL: f32 = 0.12;
/// 448BC0 has 6.28.
const TURN: f32 = std::f32::consts::TAU;
/// The shortest time between two thumps of a wheel: above 110 km/h they would be a hum.
const THUMP_GAP: f32 = 0.06;

/// The speed at which the own flat tyre loop plays at its own pitch.
const OWN_FLAT_SPEED: f32 = 60. / 3.6;

/// The project's own sounds by file name, each with the shipped variety whose distances it takes.
/// `docs/AUDIO_RESEARCH.md` §60 and `crates/grid-app/assets/sounds/README.md` say what each replaces.
pub const OWN: [(&str, &str); 6] = [
    ("drag_plastic_loop", "ScrapeSideRoad"),
    ("drag_metal_loop", "ScrapeSideMetal"),
    ("tyre_burst", BURST),
    ("tyre_flat_loop", FLAP),
    ("rim_scrape_loop", RIM_SCRAPE),
    ("steam_loop", "EscapeSteam"),
];

/// The [`OWN`] name of a file: `tyre_burst_2.wav` and `drag_metal_loop_b.wav` are further takes of
/// `tyre_burst` and `drag_metal_loop`.
pub fn own_name(file: &str) -> Option<&'static str> {
    let stem = file.strip_suffix(".wav")?;
    OWN.iter().map(|o| o.0).find(|name| {
        stem.strip_prefix(name).is_some_and(|rest| {
            rest.is_empty() || rest.strip_prefix('_').is_some_and(|r| r.len() == 1 && r.as_bytes()[0].is_ascii_alphanumeric())
        })
    })
}

/// Adds the own sound of file `file` to the bank.
pub fn add_own(bank: &mut Bank, file: &str, wav: &[u8]) -> Result<(), String> {
    let name = own_name(file).ok_or_else(|| format!("{file}: not a name of an own sound"))?;
    let sound = read_wav(wav).map_err(|e| format!("{file}: {e}"))?;
    let like = OWN.iter().find(|o| o.0 == name).map_or("", |o| o.1);
    let (min_distance, max_distance) = bank.varieties.get(like).map_or((5., 50.), |v| (v.min_distance, v.max_distance));
    bank.sounds.push(sound);
    let variety = bank.varieties.entry(name.to_owned()).or_insert(Variety { samples: Vec::new(), min_distance, max_distance });
    variety.samples.push(bank.sounds.len() - 1);
    Ok(())
}

/// A mono PCM WAV of 16 or 24 bits.
fn read_wav(bytes: &[u8]) -> Result<Sound, String> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("no WAV".into());
    }
    let (mut at, mut format) = (12, None);
    while let (Some(id), Some(size)) = (bytes.get(at..at + 4), word(at + 4)) {
        let data = bytes.get(at + 8..(at + 8).saturating_add(size as usize)).ok_or("a chunk is cut")?;
        if id == b"fmt " && data.len() >= 16 {
            let half = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
            // 0xFFFE: the extensible header, whose sub-format starts with the tag.
            let tag = if half(0) == 0xfffe && data.len() >= 26 { half(24) } else { half(0) };
            format = Some((tag, half(2), u32::from_le_bytes([data[4], data[5], data[6], data[7]]), half(14)));
        } else if id == b"data" {
            let pcm: Vec<f32> = match format {
                Some((1, 1, rate, 16)) if rate > 0 => data.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.).collect(),
                Some((1, 1, rate, 24)) if rate > 0 => {
                    data.as_chunks::<3>().0.iter().map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.).collect()
                }
                other => return Err(format!("needs mono PCM of 16 or 24 bits, has (tag, channels, rate, bits) {other:?}")),
            };
            if pcm.len() < 2 {
                return Err("empty".into());
            }
            return Ok(Sound { pcm: pcm.into(), channels: 1, rate: format.map_or(48_000, |f| f.2), looped: false });
        }
        at += 8 + size as usize + (size as usize & 1);
    }
    Err("no data".into())
}

/// The variety that plays: the own one if the bank has it, else the shipped one.
fn own_or<'a>(bank: &Bank, own: &'a str, shipped: &'a str) -> &'a str {
    if bank.varieties.contains_key(own) { own } else { shipped }
}

/// The variety and the level of a tyre that bursts; a bank without the sample (an older import on a
/// phone) keeps the original's.
pub fn burst(bank: &Bank) -> (&'static str, f32) {
    let name = own_or(bank, "tyre_burst", BURST);
    if bank.varieties.contains_key(name) { (name, BURST_DB) } else { crate::damage_audio::BURST }
}

/// The own steam in place of the shipped one.
pub fn steam(bank: &Bank, loops: &mut [Loop]) {
    for l in loops.iter_mut().filter(|l| l.slot == STEAM_SLOT) {
        l.variety = own_or(bank, "steam_loop", &l.variety).to_owned();
    }
}

/// One car's extra sounds.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Each slot's envelope, 0..1; a slot above 0 plays.
    envelope: [f32; SLOTS],
    /// The speed, place and variety each slot had at its last contact.
    held: [Option<(f32, Place, String)>; SLOTS],
    /// Each wheel's turn since its last thump (rad) and the seconds since then.
    turned: [f32; 4],
    since: [f32; 4],
    /// How far each flat tyre has worn to the rim, 0..1.
    worn: [f32; 4],
}
impl Extra {
    /// The wear of the flat tyres in 255ths: what a replay records and [`Extra::frame`] hears.
    pub fn worn(&self) -> [u8; 4] {
        self.worn.map(|w| (w * 255.) as u8)
    }
    /// After a flashback: silent, with the tyres as worn (a whole tyre starts anew).
    pub fn resumed(&self) -> Self {
        Self { worn: self.worn, ..Self::default() }
    }
    pub fn frame(&mut self, bank: &Bank, input: &Input, player: bool, dt: f32) -> Frame {
        let mut out = Frame::default();
        let own_flat = bank.varieties.contains_key("tyre_flat_loop");
        let info = |name: &str| bank.infos.get(name).map(|c| c.variety.clone());
        for m in MATERIALS {
            let now = input.touching.sliding(m).and_then(|(speed, place, soft)| {
                let variety = match m {
                    // The original's own choice by road material: grass has another scrape.
                    _ if soft => info(SOFT)?,
                    Material::Body if bank.varieties.contains_key("drag_plastic_loop") => "drag_plastic_loop".into(),
                    Material::Body => info(ROAD)?,
                    _ if bank.varieties.contains_key("drag_metal_loop") => "drag_metal_loop".into(),
                    Material::Steel => info(STEEL)?,
                    Material::Pipe => info(RIM_SCRAPE)?,
                };
                Some((speed, place, variety))
            });
            self.hold(m as usize, now, &DRAG, if player { PANEL_COLL } else { AI }, dt, &mut out);
        }
        let group = if player { WHEELS } else { AI };
        for (i, wheel) in input.wheels.iter().enumerate() {
            let place = Place::Wheel(i);
            let hard = input.touching.0[0] >> (24 + i) & 1 == 0;
            let rolling = (wheel.spin * wheel.radius).abs();
            let flat = wheel.flat && wheel.grounded;
            if !wheel.flat {
                self.worn[i] = 0.;
            } else if let Some(recorded) = input.worn {
                self.worn[i] = f32::from(recorded[i]) / 255.;
            } else if flat {
                self.worn[i] = (self.worn[i] + rolling * dt * (wheel.load / NOMINAL).clamp(0., 3.) / WORN).min(1.);
            }
            let worn = f32::from(self.worn()[i]) / 255.;
            // The rubber flaps harder until it is gone; the metal comes through from half way on.
            let flap = 6. * (worn / 0.4).min(1.) * ((1. - worn) / 0.3).clamp(0., 1.);
            let metal = ((worn - 0.4) / 0.6).clamp(0., 1.);
            let roll = if own_flat { Some("tyre_flat_loop".into()) } else { info(RIM_ROLL).filter(|_| hard) };
            let now = roll.filter(|_| flat && rolling > 0.5).map(|v| (rolling, place, v));
            let range = Range { pitch: [0.7, 40. / OWN_FLAT_SPEED], ..ROLL };
            self.hold(ROLL_SLOT + i, now, &if own_flat { range } else { ROLL.louder(12. * metal) }, group, dt, &mut out);
            // A locked wheel, or one that goes sideways.
            let slip = input.speed - rolling;
            let scrape = info(RIM_SCRAPE).map(|v| own_or(bank, "rim_scrape_loop", &v).to_owned());
            let now = scrape.filter(|_| flat && hard && slip > SLIDE.speed[0]).map(|v| (slip, place, v));
            self.hold(SCRAPE_SLOT + i, now, &SLIDE, group, dt, &mut out);
            let now = info(RIM_SCRAPE).filter(|_| flat && metal > 0. && hard && rolling > 0.5).map(|v| (rolling, place, v));
            self.hold(GRIND_SLOT + i, now, &GRIND.louder(-24. * (1. - metal)), group, dt, &mut out);
            // 448BC0: a thump each time the wheel has turned by 6.28.
            self.since[i] += dt;
            if !flat || own_flat {
                self.turned[i] = 0.;
                continue;
            }
            self.turned[i] += wheel.spin.abs() * dt;
            if self.turned[i] >= TURN {
                self.turned[i] %= TURN;
                if self.since[i] >= THUMP_GAP
                    && let Some(variety) = info(FLAP)
                {
                    self.since[i] = 0.;
                    let (volume_db, pitch) = THUMP.louder(flap).at(rolling);
                    out.shots.push(Shot { variety, volume_db, pitch, place, group });
                }
            }
        }
        out
    }

    /// Slot `slot`'s loop: `now` its contact's speed, place and variety, or `None`.
    fn hold(&mut self, slot: usize, now: Option<(f32, Place, String)>, range: &Range, group: usize, dt: f32, out: &mut Frame) {
        let envelope = &mut self.envelope[slot];
        let touching = now.is_some();
        if let Some(now) = now {
            // Another sample (a part that slides from the road to the grass) starts anew.
            if self.held[slot].as_ref().is_some_and(|h| h.2 != now.2) {
                out.stops.push(slot);
            }
            self.held[slot] = Some(now);
        }
        let (target, time) = if touching { (1., RISE) } else { (0., FALL) };
        *envelope += (target - *envelope) * (dt / time).min(1.);
        let Some((speed, place, variety)) = &self.held[slot] else { return };
        if !touching && *envelope < 0.01 {
            *envelope = 0.;
            self.held[slot] = None;
            out.stops.push(slot);
            return;
        }
        let (volume_db, pitch) = range.at(*speed);
        out.loops.push(Loop {
            slot,
            variety: variety.clone(),
            volume_db: (volume_db + 20. * envelope.log10()).max(-48.),
            pitch,
            place: *place,
            group,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision_audio::Curve;

    fn bank() -> Bank {
        let mut bank = Bank::default();
        for (info, variety) in [
            (ROAD, "road"),
            (SOFT, "grass"),
            (STEEL, "metal"),
            (RIM_SCRAPE, "rim"),
            (RIM_ROLL, "roll"),
            (FLAP, "flap"),
        ] {
            let curve = Curve { variety: variety.into(), min_vel: 0., max_vel: 1., min_vol: -48., max_vol: -48., min_pitch: 1., max_pitch: 1. };
            bank.infos.insert(info.into(), curve);
        }
        bank
    }
    const DT: f32 = 0.016;

    #[test]
    fn a_dragged_part_scrapes_by_its_material_and_speed_and_falls_silent() {
        let bank = bank();
        let mut input = Input { speed: 20., ..Default::default() };
        input.touching.slide(material("bumper_fm", [false; 2]), 5., [0.72, 2.1], false);
        input.touching.slide(material("bumper_bm", [false, true]), 20., [-0.7, -2.2], false);
        input.touching.slide(material("exhaust_b", [false; 2]), 20., [9., -9.], false);
        let mut extra = Extra::default();
        let first = extra.frame(&bank, &input, true, DT);
        let settled = (0..30).map(|_| extra.frame(&bank, &input, true, DT)).last().unwrap();
        let names: Vec<_> = settled.loops.iter().map(|l| (l.slot, l.variety.as_str())).collect();
        assert_eq!(names, [(0, "road"), (1, "metal"), (2, "rim")]);
        // Each at its contact, within half a step of what a replay keeps; the last one is out of its range.
        for (l, want) in settled.loops.iter().zip([[0.72, 2.1], [-0.7, -2.2], [1.5, -3.2]]) {
            let Place::At([x, y, z]) = l.place else { panic!("{l:?}") };
            let near = |at: f32, k: usize| (at - want[k]).abs() < PLACE_STEP[k] / 2. + 1e-4;
            assert!(near(x, 0) && y == 0.2 && near(z, 1), "{:?} {want:?}", l.place);
        }
        // It swells within a few ticks, and a faster part is louder and higher.
        assert!(first.loops[0].volume_db < settled.loops[0].volume_db - 3.);
        assert!(settled.loops[1].volume_db > settled.loops[0].volume_db + 6. && settled.loops[1].pitch > settled.loops[0].pitch);
        assert!(settled.loops.iter().all(|l| l.group == PANEL_COLL));
        // Off the road: it fades, then every slot stops once.
        let after: Vec<_> = (0..60).map(|_| extra.frame(&bank, &Input::default(), true, DT)).collect();
        assert!(after[0].loops.len() == 3 && after[0].stops.is_empty());
        let mut stops: Vec<_> = after.iter().flat_map(|f| f.stops.clone()).collect();
        stops.sort_unstable();
        assert_eq!(stops, [0, 1, 2]);
        assert!(after.iter().all(|f| f.shots.is_empty()), "a dragged part never knocks");
    }

    #[test]
    fn grass_dulls_every_part() {
        let mut input = Input::default();
        input.touching.slide(Material::Pipe, 10., [0., -2.], true);
        let frame = Extra::default().frame(&bank(), &input, false, DT);
        assert_eq!((frame.loops[0].variety.as_str(), frame.loops[0].group), ("grass", AI));
    }

    #[test]
    fn a_flat_tyre_thumps_once_a_turn_and_its_rim_scrapes_when_the_wheel_locks() {
        let bank = bank();
        let mut input = Input { speed: 10., ..Default::default() };
        input.wheels[2] = Wheel { flat: true, grounded: true, spin: 10. / 0.3, radius: 0.3, load: 0. };
        let mut extra = Extra::default();
        let ran: Vec<_> = (0..625).map(|_| extra.frame(&bank, &input, true, DT)).collect();
        // 100 m on wheels of 1.885 m around.
        let thumps: Vec<_> = ran.iter().flat_map(|f| &f.shots).collect();
        assert!((52..=54).contains(&thumps.len()), "{}", thumps.len());
        assert!(thumps.iter().all(|s| s.variety == "flap" && s.place == Place::Wheel(2)));
        let slots = |f: &Frame| f.loops.iter().map(|l| l.slot).collect::<Vec<_>>();
        assert_eq!(slots(ran.last().unwrap()), [ROLL_SLOT + 2]);
        input.wheels[2].spin = 0.;
        let locked = (0..60).map(|_| extra.frame(&bank, &input, true, DT)).last().unwrap();
        assert_eq!(slots(&locked), [SCRAPE_SLOT + 2]);
        assert!(locked.shots.is_empty());
        // At full speed the thumps stay apart.
        input.wheels[2].spin = 60. / 0.3;
        let fast: usize = (0..625).map(|_| extra.frame(&bank, &input, true, DT).shots.len()).sum();
        assert!(fast as f32 <= 10. / THUMP_GAP, "{fast}");
    }

    /// The metal comes through after some 80 m under 3 kN and is full at 200 m, sooner under more load.
    #[test]
    fn a_flat_tyre_wears_to_its_rim() {
        let bank = bank();
        let run = |load: f32, metres: f32| {
            let mut input = Input { speed: 20., ..Default::default() };
            input.wheels[1] = Wheel { flat: true, grounded: true, spin: 20. / 0.3, radius: 0.3, load };
            let mut extra = Extra::default();
            let ticks = (metres / 20. / DT) as usize;
            let last = (0..ticks).map(|_| extra.frame(&bank, &input, true, DT)).last().unwrap();
            (extra, input, last)
        };
        let level = |f: &Frame, slot: usize| f.loops.iter().find(|l| l.slot == slot + 1).map(|l| l.volume_db);
        let (_, _, early) = run(3000., 60.);
        assert_eq!(level(&early, GRIND_SLOT), None);
        let (_, _, half) = run(3000., 140.);
        let (mut extra, mut input, full) = run(3000., 220.);
        assert!(level(&full, GRIND_SLOT) > level(&half, GRIND_SLOT).map(|db| db + 6.));
        assert!(level(&full, ROLL_SLOT) > level(&early, ROLL_SLOT).map(|db| db + 11.));
        assert_eq!((run(6000., 110.).0.worn()[1], extra.worn()), (255, [0, 255, 0, 0]));
        // A hop and a flashback keep the wear, a whole tyre starts anew.
        input.wheels[1].grounded = false;
        extra.frame(&bank, &input, true, DT);
        assert_eq!((extra.worn()[1], extra.resumed().worn()[1]), (255, 255));
        // A replay that starts here hears what the race did.
        input.wheels[1].grounded = true;
        let mut shown = Extra::default();
        let seen = Input { worn: Some(extra.worn()), ..input };
        let last = (0..40).map(|_| shown.frame(&bank, &seen, true, DT)).last().unwrap();
        assert_eq!(level(&last, GRIND_SLOT).map(f32::round), level(&full, GRIND_SLOT).map(f32::round));
        input.wheels[1].flat = false;
        extra.frame(&bank, &input, true, DT);
        assert_eq!(extra.worn(), [0; 4]);
    }

    #[test]
    fn own_files_replace_the_shipped_samples() {
        assert_eq!(own_name("tyre_burst_2.wav"), Some("tyre_burst"));
        assert_eq!(own_name("drag_metal_loop_b.wav"), Some("drag_metal_loop"));
        assert_eq!((own_name("drag_metal.wav"), own_name("tyre_burst_new.wav")), (None, None));
        let wav = |bits: u16, channels: u16, data: &[u8]| {
            let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
            w.extend(channels.to_le_bytes());
            w.extend(48_000u32.to_le_bytes());
            w.extend([0; 6]);
            w.extend(bits.to_le_bytes());
            w.extend(b"data");
            w.extend((data.len() as u32).to_le_bytes());
            w.extend(data);
            w
        };
        let mut bank = bank();
        add_own(&mut bank, "drag_plastic_loop.wav", &wav(24, 1, &[0, 0, 0x40, 0, 0, 0xc0])).unwrap();
        add_own(&mut bank, "tyre_burst_1.wav", &wav(16, 1, &[0, 0x40, 0, 0xc0])).unwrap();
        add_own(&mut bank, "tyre_burst_2.wav", &wav(16, 1, &[0, 0x40, 0, 0xc0])).unwrap();
        assert_eq!(&*bank.sounds[0].pcm, [0.5, -0.5]);
        assert_eq!(&*bank.sounds[1].pcm, [0.5, -0.5]);
        assert_eq!((burst(&bank), bank.varieties["tyre_burst"].samples.len()), (("tyre_burst", BURST_DB), 2));
        let mut input = Input::default();
        input.touching.slide(Material::Body, 10., [0., 2.], false);
        assert_eq!(Extra::default().frame(&bank, &input, true, DT).loops[0].variety, "drag_plastic_loop");
        assert!(add_own(&mut bank, "steam_loop.wav", &wav(16, 2, &[0; 8])).is_err());
        assert!(add_own(&mut bank, "other.wav", &wav(16, 1, &[0; 8])).is_err());
    }

    /// Every shipped car: chrome bumpers are the old American cars', and the unused samples load.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_shipped_cars_tell_steel_from_plastic() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let of = |stem: &str| steel_of(&root, &crate::car::Car::new(stem).unwrap());
        for (stem, steel) in [("bos", [true; 2]), ("ply", [true; 2]), ("stk", [true; 2]), ("cha", [true, false])] {
            assert_eq!(of(stem), steel, "{stem}");
        }
        for stem in ["lac", "bmw", "sky", "nsx", "cam", "r10", "vip"] {
            assert_eq!(of(stem), [false; 2], "{stem}");
        }
        let bank = Bank::load(&root).unwrap();
        assert_eq!(burst(&bank), (BURST, BURST_DB));
        // A bank without the sample bursts as the original does.
        assert_eq!(burst(&Bank::default()), crate::damage_audio::BURST);
        for info in [ROAD, SOFT, STEEL, RIM_SCRAPE, RIM_ROLL, FLAP] {
            assert_eq!(bank.varieties[&bank.infos[info].variety].samples.len(), 1, "{info}");
        }
        assert!(soft(&bank, Some("GRASS"), false) && !soft(&bank, Some("TARMAC"), true) && !soft(&bank, None, true));
        assert!(soft(&bank, Some("GRAVELTRAP"), true) && !soft(&bank, Some("GRAVELTRAP"), false));
    }
}
