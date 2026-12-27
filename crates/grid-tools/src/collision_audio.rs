//! Car collision sounds (docs/AUDIO_RESEARCH.md §7.3 and §9): the original's
//! per-contact listener 0x4563F0 turns each solved car contact into an
//! intensity `x = 10·impact/mass` and 0x4559C0 picks a primary impact
//! (front/back, side, roof; nothing for the floor) whose ImpactVariety curve
//! (soft/med/hard CollisionInfos) gives one one-shot from `car_collisions`
//! (0x4535A0), plus the low/high sweeteners of hard hits. Presentation only.
use crate::{
    body_impacts::Impact,
    hud_audio::{Sound, wip_sound},
    speaker_pan::{Gains, MAX_CHANNELS},
    source_vehicle::multi::Contacted,
};
use grid_formats::{audio_dictionary, binxml};
use std::{collections::HashMap, path::Path, sync::Arc};

/// Mix groups (41F570): the player's collisions on Panel Coll, AI cars on AI.
pub const PANEL_COLL: usize = 4;
pub const AI: usize = 17;
/// World Coll: the track props (`prop_audio`), heard from the camera.
pub const WORLD_COLL: usize = 5;
/// The player's yaw/pitch displacement one-shots (43B1F0).
pub const DISPLACEMENT: usize = 8;
/// 435B20 skips a one-shot quieter than this.
pub const QUIETEST: f32 = -42.;

/// A CollisionInfo: its variety and the 435EA0 curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub variety: String,
    pub min_vel: f32,
    pub max_vel: f32,
    pub min_vol: f32,
    pub max_vol: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
}

impl Curve {
    /// 435EA0: t = clamp((x − lo)/(hi − lo)) with lo, hi the smaller and
    /// larger of minVel and maxVel; volume and pitch lerped from the min to
    /// the max values, then clamped by the voice setters (42C100, 42C150).
    /// With maxVel ≤ minVel (435EEF) t is 0 up to maxVel and 1 from minVel
    /// on, so past the minVel gate an inverted info (the `prop` uproots and
    /// DirtScrub, AUDIO_RESEARCH §53.7) plays at its max values, and
    /// minVel = maxVel gives 0 up to it and 1 above (cracksmash at x = 1.0).
    pub fn at(&self, x: f32) -> (f32, f32) {
        let (lo, hi) = if self.min_vel < self.max_vel {
            (self.min_vel, self.max_vel)
        } else {
            (self.max_vel, self.min_vel)
        };
        let t = if x <= lo {
            0.
        } else if x >= hi {
            1.
        } else {
            (x - lo) / (hi - lo)
        };
        let volume = self.min_vol + (self.max_vol - self.min_vol) * t;
        let pitch = self.min_pitch + (self.max_pitch - self.min_pitch) * t;
        (volume.clamp(-48., 0.), pitch.clamp(0.5, 2.))
    }
    pub fn contains(&self, x: f32) -> bool {
        self.min_vel <= x && x <= self.max_vel
    }
}

/// An AudioVariety of `car_collisions` or `car_genmec`: samples and preset
/// distances.
#[derive(Clone, Debug, PartialEq)]
pub struct Variety {
    pub samples: Vec<usize>,
    pub min_distance: f32,
    pub max_distance: f32,
}

#[derive(Default)]
pub struct Bank {
    pub sounds: Vec<Sound>,
    pub varieties: HashMap<String, Variety>,
    pub infos: HashMap<String, Curve>,
    /// ImpactVariety name → soft, med, hard CollisionInfo (child order, 45B040).
    pub impacts: HashMap<String, [String; 3]>,
    /// AudioMaterial name → its preset's `carscrapeColInfo` (45BC00; the
    /// AudioMaterial loop reads only `preset`, TYRE_AUDIO_RESEARCH §1).
    pub car_scrape: HashMap<String, String>,
}

pub(crate) fn attr<'a>(e: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
    e.attributes.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}
fn number(e: &binxml::Element, name: &str) -> Option<f32> {
    attr(e, name).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite())
}
pub(crate) fn read(path: &Path) -> Result<Vec<u8>, String> {
    grid_formats::game_fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}
fn children<'d, 'a>(doc: &'d binxml::Document<'a>, i: usize) -> impl Iterator<Item = &'d binxml::Element<'a>> {
    doc.elements[doc.elements[i].children.clone()].iter()
}

/// CollisionInfos.bin: each CollisionInfo's variety and curve; a preset gives
/// the defaults, the CollisionInfo's own attributes override them.
pub fn read_infos(bytes: &[u8]) -> Result<HashMap<String, Curve>, String> {
    let doc = binxml::read(bytes).map_err(|e| format!("CollisionInfos: {e:?}"))?;
    const FIELDS: [&str; 6] = ["minVel", "maxVel", "minVol", "maxVol", "minPitch", "maxPitch"];
    let mut curves: HashMap<&str, [Option<f32>; 6]> = HashMap::new();
    for e in doc.elements.iter().filter(|e| e.name == "Preset") {
        if let Some(n) = attr(e, "name") {
            curves.insert(n, FIELDS.map(|f| number(e, f)));
        }
    }
    let mut out_infos = HashMap::new();
    for e in doc.elements.iter().filter(|e| e.name == "CollisionInfo") {
        let Some(name) = attr(e, "name") else { continue };
        let preset = attr(e, "preset").and_then(|p| curves.get(p)).copied().unwrap_or([None; 6]);
        let v: [f32; 6] = std::array::from_fn(|k| number(e, FIELDS[k]).or(preset[k]).unwrap_or(0.));
        out_infos.insert(
            name.to_owned(),
            Curve {
                variety: attr(e, "variety").unwrap_or_default().to_owned(),
                min_vel: v[0],
                max_vel: v[1],
                min_vol: v[2],
                max_vol: v[3],
                min_pitch: v[4],
                max_pitch: v[5],
            },
        );
    }
    Ok(out_infos)
}

/// Resolves a bank and sample name to a decoded sound index, or `None` when it is absent or
/// undecodable.
pub type SampleLookup<'a> = dyn FnMut(&str, &str) -> Result<Option<usize>, String> + 'a;

/// audioVarieties.bin: the varieties of `banks` with their samples and preset distances
/// (min/max distance, 1 and 2 without a preset). `sample` resolves each sample.
pub fn read_varieties(
    bytes: &[u8],
    banks: &[&str],
    sample: &mut SampleLookup<'_>,
) -> Result<HashMap<String, Variety>, String> {
    let doc = binxml::read(bytes).map_err(|e| format!("audioVarieties: {e:?}"))?;
    let mut presets: HashMap<&str, (f32, f32)> = HashMap::new();
    for e in doc.elements.iter().filter(|e| e.name == "Preset") {
        if let (Some(n), Some(a), Some(b)) = (attr(e, "name"), number(e, "minDist"), number(e, "maxDist")) {
            presets.insert(n, (a, b));
        }
    }
    let mut out = HashMap::new();
    for (i, v) in doc.elements.iter().enumerate() {
        let Some(bank) = attr(v, "bank").filter(|b| banks.contains(b)) else {
            continue;
        };
        let mut samples = Vec::new();
        for s in doc.elements.iter().filter(|s| s.name == "Sample" && s.parent.is_some_and(|p| doc.elements[p].parent == Some(i))) {
            if let Some(n) = attr(s, "index")
                && let Some(k) = sample(bank, n)?
            {
                samples.push(k);
            }
        }
        let (min_distance, max_distance) = attr(v, "preset").and_then(|p| presets.get(p).copied()).unwrap_or((1., 2.));
        if let Some(name) = attr(v, "name") {
            out.insert(name.to_owned(), Variety { samples, min_distance, max_distance });
        }
    }
    Ok(out)
}

impl Bank {
    pub fn load(root: &Path) -> Result<Arc<Self>, String> {
        let audio = root.join("audio");
        let collisions = read(&audio.join("car_collisions.WIP"))?;
        let mut others = Vec::new();
        // The player's damage sounds (`damage_audio`) and the track props
        // (`prop_audio`). A phone's older import may lack one of these banks:
        // then only its own sounds are missing.
        for name in ["car_genmec", "env_trackprops"] {
            match read(&audio.join(name).with_extension("WIP")) {
                Ok(data) => others.push((name, data)),
                Err(error) => eprintln!("collision_audio bank={name} missing, its sounds stay silent: {error}"),
            }
        }
        let banks: Vec<(&str, &[u8])> =
            std::iter::once(("car_collisions", &collisions[..])).chain(others.iter().map(|(name, data)| (*name, &data[..]))).collect();
        Ok(Arc::new(Self::parse(
            &read(&audio.join("CMSamples.dic"))?,
            &banks,
            &read(&audio.join("audioVarieties.bin"))?,
            &read(&audio.join("CollisionInfos.bin"))?,
            &read(&audio.join("ImpactVarieties.bin"))?,
            &read(&audio.join("audioMaterials.bin"))?,
        )?))
    }

    /// `banks`: each WIP bank's name and data.
    pub fn parse(
        dictionary: &[u8],
        banks: &[(&str, &[u8])],
        varieties: &[u8],
        infos: &[u8],
        impacts: &[u8],
        materials: &[u8],
    ) -> Result<Self, String> {
        let dictionary = audio_dictionary::read(dictionary).map_err(|e| format!("{e:?}"))?;
        let mut sounds = Vec::new();
        let mut index = HashMap::new();
        // The first bank's samples all load; the others' only when a variety
        // names them.
        let mut found = Vec::new();
        for (k, &(name, data)) in banks.iter().enumerate() {
            let bank = dictionary.banks.iter().find(|b| b.name == name).ok_or(format!("{name} bank absent"))?;
            if k == 0 {
                for (i, s) in bank.samples.iter().enumerate() {
                    index.insert((name, s.name), sounds.len());
                    sounds.push(wip_sound(bank, i, data)?);
                }
            }
            found.push((bank, data));
        }
        let mut sample = |bank: &str, name: &str| -> Result<Option<usize>, String> {
            if let Some(&i) = index.get(&(bank, name)) {
                return Ok(Some(i));
            }
            let Some(k) = banks.iter().position(|(b, _)| *b == bank) else { return Ok(None) };
            let (b, data) = found[k];
            let Some(i) = b.samples.iter().position(|s| s.name == name) else { return Ok(None) };
            // A sample the HUD decoder does not take stays out; its variety
            // is then silent, the collisions unaffected.
            let Ok(sound) = wip_sound(b, i, data) else { return Ok(None) };
            index.insert((banks[k].0, b.samples[i].name), sounds.len());
            sounds.push(sound);
            Ok(Some(sounds.len() - 1))
        };
        let names: Vec<&str> = banks.iter().map(|(name, _)| *name).collect();
        let mut out_varieties = read_varieties(varieties, &names, &mut sample)?;
        // 426410 plays this sample by its name; no variety holds it. Its
        // distances are the engine failure's (`EngineBlow`, 1_100) [I].
        // The unused burst sample takes the same (`extra_damage_audio`).
        for name in [WHEEL_OFF, crate::extra_damage_audio::BURST] {
            if let Some(sound) = sample("car_genmec", name)? {
                let (min_distance, max_distance) =
                    out_varieties.get(crate::damage_audio::ENGINE_BLOW).map_or((5., 100.), |v| (v.min_distance, v.max_distance));
                out_varieties.insert(name.to_owned(), Variety { samples: vec![sound], min_distance, max_distance });
            }
        }
        let out_infos = read_infos(infos)?;
        // ImpactVarieties: the first three children in file order (45B040).
        let doc = binxml::read(impacts).map_err(|e| format!("ImpactVarieties: {e:?}"))?;
        let mut out_impacts = HashMap::new();
        for (i, e) in doc.elements.iter().enumerate() {
            if e.name != "ImpactVariety" {
                continue;
            }
            let infos: Vec<String> = children(&doc, i)
                .filter_map(|c| attr(c, "collisionInfo").map(str::to_owned))
                .take(3)
                .collect();
            if let (Some(name), Ok(three)) = (attr(e, "name"), <[String; 3]>::try_from(infos)) {
                out_impacts.insert(name.to_owned(), three);
            }
        }
        // audioMaterials: presets name the carscrape info, materials a preset;
        // the first material of a name wins (4361C0).
        let doc = binxml::read(materials).map_err(|e| format!("audioMaterials: {e:?}"))?;
        let presets: HashMap<&str, &str> = doc
            .elements
            .iter()
            .filter(|e| e.name == "Preset")
            .filter_map(|e| Some((attr(e, "name")?, attr(e, "carscrapeColInfo")?)))
            .collect();
        let mut car_scrape = HashMap::new();
        for e in doc.elements.iter().filter(|e| e.name == "AudioMaterial") {
            if let (Some(name), Some(info)) = (attr(e, "name"), attr(e, "preset").and_then(|p| presets.get(p))) {
                car_scrape.entry(name.to_owned()).or_insert_with(|| (*info).to_owned());
            }
        }
        Ok(Self { sounds, varieties: out_varieties, infos: out_infos, impacts: out_impacts, car_scrape })
    }
}

/// A tyre that bursts and a wheel that comes off (426410).
pub const WHEEL_OFF: &str = "dam_wheelsep";

/// One contact of a car this tick.
#[derive(Clone, Debug)]
pub struct Contact {
    pub point: [f32; 3],
    /// Solved contact +0x3C.
    pub impact: f32,
    /// AudioMaterial name of the other side (436170 on the contact's other
    /// material word); `None` when no AudioMaterial matches.
    pub surface: Option<String>,
}

/// What the listener needs of the car.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    /// Physical pose, columns: x, y, z axes and position (`Runtime::pose`).
    pub pose: [f32; 16],
    pub mass: f32,
    /// Lowest and highest `collision_main` y (description +0x1B28/+0x1B54,
    /// body +0xED68/+0xED94).
    pub bottom: f32,
    pub roof: f32,
    pub player: bool,
    /// Linear velocity of the physical body (audio car +0xA480).
    pub velocity: [f32; 3],
    /// A69930: the body's impulse accumulator (+0x240) when its contact
    /// flag (+0x40C) is set this step, else `None`.
    pub impulse: Option<[f32; 3]>,
}

/// A car model's description heights: the lowest and highest
/// `collision_main` y (the values 0x9E2030 stores at description
/// +0x1B28/+0x1B54).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heights {
    pub bottom: f32,
    pub roof: f32,
}

impl Heights {
    pub fn of(root: &Path, model: &crate::car::Car) -> Result<Self, Box<dyn std::error::Error>> {
        let bytes = grid_formats::game_fs::read(root.join(model.file(".ned")))?;
        let doc = binxml::read(&bytes)?;
        let mesh = grid_formats::car_collision::read(&doc)?;
        Ok(Self { bottom: mesh.bounds.min[1], roof: mesh.bounds.max[1] })
    }
}

impl Car {
    /// What the listener needs of `runtime`'s car this tick, with its solved
    /// contact records `impacts`.
    pub fn of(runtime: &crate::source_vehicle::Runtime, heights: Heights, player: bool, impacts: &[Impact]) -> Self {
        let velocity = runtime.velocity();
        // A69930: the body's impulse accumulator (+0x240, B0FC00 adds each
        // solved contact's +3C times its normal) when a contact flagged it
        // (+0x40C) [I: summed here from the solved records of the car].
        let impulse = (!impacts.is_empty())
            .then(|| impacts.iter().fold([0.; 3], |a, x| std::array::from_fn(|j| a[j] + x.impact * x.normal[j])));
        Self {
            pose: runtime.pose(),
            mass: f32::from_bits(runtime.state.car.owner.physical[0x3f0 / 4]),
            bottom: heights.bottom,
            roof: heights.roof,
            player,
            velocity: [velocity[0], velocity[1], velocity[2]],
            impulse,
        }
    }
}

/// A69820: the physical body's world angular velocity (+0x210).
pub fn angular_velocity(runtime: &crate::source_vehicle::Runtime) -> [f32; 3] {
    let p = &runtime.state.car.owner.physical;
    std::array::from_fn(|i| p.get(0x210 / 4 + i).map_or(0., |&w| f32::from_bits(w)))
}

/// 410850: the car is airborne when none of its wheel records has a contact
/// (wheel +C0 == 0 for every wheel, body +1990 + i·150).
pub fn airborne(runtime: &crate::source_vehicle::Runtime) -> bool {
    let vehicle = &runtime.state.car.owner.vehicle;
    (0..4).all(|i| vehicle.get((0x1990 + i * 0x150 + 0xc0) / 4).is_none_or(|&w| w == 0))
}

/// The listener's contacts of one car: the AudioMaterial name of what each
/// touched is looked up only for contacts that can sound (not the floor):
/// the packed track triangle under it, CAR_ for another car; the boundary
/// sheet and route props are taken as WALL [I: their per-triangle/template
/// materials are not in the contact; every such AudioMaterial gives
/// CarScrapeSideRoad].
pub fn contacts_of(runtime: &crate::source_vehicle::Runtime, car: &Car, impacts: &[(Impact, Contacted)]) -> Vec<Contact> {
    impacts
        .iter()
        .map(|(x, contacted)| Contact {
            point: x.point,
            impact: x.impact,
            surface: classify(car, x.point).and_then(|_| match contacted {
                Contacted::Track => runtime.track_surface_at(x.point, x.normal).map(str::to_owned),
                Contacted::Car(_) => Some("CAR_".into()),
                Contacted::Prop(_) | Contacted::Static => Some("WALL".into()),
            }),
        })
        .collect()
}

/// A one-shot to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub variety: String,
    pub volume_db: f32,
    pub pitch: f32,
    /// World position of the emitter.
    pub position: [f32; 3],
    pub group: usize,
}

/// The primary impact 4559C0 selects for a contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    FrontBack,
    Sides,
    Roof,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalize(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 0. { a.map(|x| x / l) } else { a }
}

/// 4559C0: roof when the car-frame height is above roof − 0.7 (0xCB0834),
/// nothing for a contact below −bottom; otherwise, more than 0.5 m from the
/// car's origin, front/back when the direction is within 0.8 of the car's
/// longitudinal axis (0xCB0F24, 0xCB51B4), else the sides.
pub fn classify(car: &Car, point: [f32; 3]) -> Option<Side> {
    classify_mode(car, point).map(|(side, _)| side)
}

/// [`classify`] with the scrape mode 4559C0 passes to 453710: sides 0 when
/// the contact is in the front half (longitudinal cosine > 0), else 1; roof
/// 2; front 3; back 4.
pub fn classify_mode(car: &Car, point: [f32; 3]) -> Option<(Side, u8)> {
    let p = car.pose;
    let axis = |k: usize| [p[4 * k], p[4 * k + 1], p[4 * k + 2]];
    let d = [point[0] - p[12], point[1] - p[13], point[2] - p[14]];
    // Car frame (422200) of the audio pose, compared as it is with the
    // description heights: 4559C0 converts nothing (F490; F479 subtracted
    // the body offset, which put door-height car contacts on the roof).
    let local_y = dot(d, axis(1));
    if local_y > car.roof - 0.7 {
        return Some((Side::Roof, 2));
    }
    if -car.bottom > local_y {
        return None;
    }
    if dot(d, d).sqrt() <= 0.5 {
        return None;
    }
    let along = dot(normalize(axis(2)), normalize(d));
    Some(if along > 0.8 {
        (Side::FrontBack, 3)
    } else if along < -0.8 {
        (Side::FrontBack, 4)
    } else {
        (Side::Sides, if along > 0. { 0 } else { 1 })
    })
}

/// The collision listener's state: the per-variety cooldowns of 435B20
/// (manager +0x50 + idx·0x28, shared by every car).
pub struct Listener {
    bank: Arc<Bank>,
    cooldown: HashMap<String, (f32, f32)>,
    random: u32,
    /// The scrape loop of each car (audio car +0xA300..+0xA334).
    scrapes: Vec<Scrape>,
    /// Each car's airtime (+0xA4B0) and its timer (+0xA4B8).
    air: Vec<(f32, f32)>,
    /// The player's angular velocity of the previous tick (+0xA2E0).
    spin: Option<[f32; 3]>,
    /// Each car's world angular velocity at the previous tick (+A2E0), for the
    /// rattle of its loose parts.
    shaken: Vec<Option<[f32; 3]>>,
    /// Each car's tumble loop level (+0xA5E4); `None` until its loop
    /// starts (+0xA3B4).
    tumble: Vec<Option<f32>>,
}

/// The roof scrape info (4559C0 passes the car's fixed roof entry instead of
/// the surface's; [I] taken by name, the only roof scrape CollisionInfo).
pub const ROOF_SCRAPE: &str = "CarScrapeRoof";

/// One car's scrape loop (453710, per frame 458780, levels 448810).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scrape {
    /// +0xA324: the CollisionInfo the voice started on; never changed later.
    pub info: Option<String>,
    /// +0xA328: envelope.
    pub envelope: f32,
    /// +0xA334: the last contact's mode (see [`classify_mode`]).
    pub mode: u8,
    /// +0xA31C: smoothed level (dB).
    pub level_db: f32,
    /// +0xA318: pitch before the setter's clamp.
    pub pitch: f32,
    /// +0xA300: emitter offset from the car (the contact for modes 3/4).
    pub offset: [f32; 3],
}

/// What the scrape voice of a car plays this tick.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrapeVoice {
    pub variety: String,
    /// Clamped by the setters: [-48, 0] dB, [0.5, 2].
    pub volume_db: f32,
    pub pitch: f32,
    pub offset: [f32; 3],
    pub group: usize,
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

impl Listener {
    pub fn new(bank: Arc<Bank>) -> Self {
        Self { bank, cooldown: HashMap::new(), random: 0x2545_f491, scrapes: Vec::new(), air: Vec::new(), spin: None, shaken: Vec::new(), tumble: Vec::new() }
    }

    pub fn scrape(&self, car: usize) -> Option<&Scrape> {
        self.scrapes.get(car)
    }

    fn scrape_mut(&mut self, car: usize) -> &mut Scrape {
        if self.scrapes.len() <= car {
            self.scrapes.resize(car + 1, Scrape::default());
        }
        &mut self.scrapes[car]
    }

    /// 453710 for one contact: the gates (a body contact this step, the
    /// horizontal speed of the mode, x > 1), then start the voice on `info`
    /// or refresh its envelope, position and levels.
    fn scrape_contact(&mut self, k: usize, car: &Car, info: &str, x: f32, offset: [f32; 3], mode: u8) {
        let threshold = match mode {
            0 | 1 => 0.3,
            2 => 1.,
            _ => 0.1,
        };
        let horizontal = car.velocity[0].hypot(car.velocity[2]);
        if car.impulse.is_none() || horizontal < threshold || x <= 1. || !self.bank.infos.contains_key(info) {
            return;
        }
        let scrape = self.scrape_mut(k);
        if scrape.info.is_none() {
            scrape.info = Some(info.to_owned());
            scrape.envelope = 0.;
            scrape.offset = offset;
            scrape.mode = mode;
            return;
        }
        if scrape.envelope < 1. {
            scrape.envelope = if horizontal > 15. { 1. } else { scrape.envelope + 0.1 };
        }
        scrape.offset = offset;
        scrape.mode = mode;
        Self::place(scrape, car);
        self.levels(k, car);
    }

    /// The mode's emitter: sides 1.5 m along the car's x axis (+ in the
    /// front half, - in the back half), the roof its y axis (unscaled),
    /// front/back the contact itself.
    fn place(scrape: &mut Scrape, car: &Car) {
        let p = car.pose;
        let axis = |c: usize, s: f32| [p[4 * c] * s, p[4 * c + 1] * s, p[4 * c + 2] * s];
        match scrape.mode {
            0 => scrape.offset = axis(0, 1.5),
            1 => scrape.offset = axis(0, -1.5),
            2 => scrape.offset = axis(1, 1.),
            _ => {}
        }
    }

    /// 448810 (the player's car [O]; AI cars here too [I: their level is
    /// not traced]): pitch from the speed, level lin2dB(|v|*0.04*t) with a
    /// 5 % -24 dB drop and -(rand % 9) dB jitter, smoothed by 1/3.
    fn levels(&mut self, k: usize, car: &Car) {
        let Some(info) = self.scrapes[k].info.as_ref().and_then(|n| self.bank.infos.get(n)) else { return };
        // t: the envelope's place between the info's minVol and maxVol (+5C,
        // +60), 1 above both; for the shipped `scraping` preset (-24..-18
        // dB) the envelope (0..1) always gives 1.
        let (lo, hi) = (info.min_vol, info.max_vol);
        let g = self.scrapes[k].envelope;
        let t = if hi <= lo {
            if hi < g {
                if g < lo { (g - hi) / (lo - hi) } else { 1. }
            } else {
                0.
            }
        } else if lo < g {
            if g < hi { (g - lo) / (hi - lo) } else { 1. }
        } else {
            0.
        };
        let speed = length(car.velocity);
        let s = speed / 45.;
        let pitch = if s > 0.8 {
            if s < 1.5 { (s - 0.8) / 0.7 } else { 1. }
        } else {
            0.
        };
        let mut target = crate::tyre_audio::lin2db(speed * 0.04 * t);
        if self.rand() % 100 < 5 {
            target -= 24.;
        }
        target -= (self.rand() % 9) as f32;
        let scrape = &mut self.scrapes[k];
        scrape.pitch = pitch;
        scrape.level_db += (target - scrape.level_db) / 3.;
    }

    /// 458780, once per vehicle tick after the contacts: at an envelope of
    /// 0.1 or less the voice is silent (-48 dB); otherwise the envelope
    /// halves while the car is slower than 0.5 m/s or its impulse
    /// accumulator is under 5, and the position and levels are refreshed.
    pub fn scrape_frame(&mut self, k: usize, car: &Car) -> Option<ScrapeVoice> {
        let info = self.scrapes.get(k)?.info.clone()?;
        let variety = self.bank.infos.get(&info)?.variety.clone();
        let group = if car.player { PANEL_COLL } else { AI };
        let scrape = &mut self.scrapes[k];
        if scrape.envelope <= 0.1 {
            return Some(ScrapeVoice {
                variety,
                volume_db: -48.,
                pitch: scrape.pitch.clamp(0.5, 2.),
                offset: scrape.offset,
                group,
            });
        }
        let impulse = car.impulse.map_or(0., length);
        if length(car.velocity) < 0.5 || impulse < 5. {
            scrape.envelope *= 0.5;
        }
        Self::place(scrape, car);
        self.levels(k, car);
        let scrape = &self.scrapes[k];
        Some(ScrapeVoice {
            variety,
            volume_db: scrape.level_db.clamp(-48., 0.),
            pitch: scrape.pitch.clamp(0.5, 2.),
            offset: scrape.offset,
            group,
        })
    }

    fn rand(&mut self) -> u32 {
        // [I] The game's rand(); an LCG here.
        self.random = self.random.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.random >> 16) & 0x7fff
    }

    /// Advance the cooldown clocks by one tick.
    pub fn tick(&mut self, dt: f32) {
        for (elapsed, _) in self.cooldown.values_mut() {
            *elapsed += dt;
        }
    }

    /// 435EA0 with its cooldown on: CollisionInfo `info` at `x`, unless too
    /// quiet or its variety is cooling down (no position).
    pub fn cooled(&mut self, info: &str, x: f32, group: usize) -> Option<Play> {
        let mut out = Vec::new();
        self.one_shot(info, x, [0.; 3], group, true, &mut out);
        out.pop()
    }

    /// A track prop's one-shot on World Coll (`prop_audio`).
    pub fn world(&mut self, info: &str, x: f32, position: [f32; 3], cooldown: bool, out: &mut Vec<Play>) {
        self.one_shot(info, x, position, WORLD_COLL, cooldown, out);
    }

    /// 0x4493A0: an ImpactVariety's info by range, on World Coll.
    pub fn world_impact(&mut self, variety: &str, x: f32, position: [f32; 3], out: &mut Vec<Play>) {
        self.impact(variety, x, position, WORLD_COLL, false, &mut || false, out);
    }

    /// 435EA0: nothing below the info's minVel (its first test returns
    /// before 435B20), else the curve's volume and pitch through 435B20.
    fn one_shot(&mut self, info: &str, x: f32, position: [f32; 3], group: usize, cooldown: bool, out: &mut Vec<Play>) {
        let Some(curve) = self.bank.infos.get(info).cloned() else { return };
        if x < curve.min_vel {
            return;
        }
        let (volume_db, pitch) = curve.at(x);
        if volume_db < QUIETEST {
            return;
        }
        if cooldown && self.cooling(&curve.variety) {
            return;
        }
        out.push(Play { variety: curve.variety, volume_db, pitch, position, group });
    }

    /// 4535A0: the ImpactVariety's soft, med or hard CollisionInfo by range;
    /// nothing below the soft range. A player hit above the hard info's
    /// minVel asks for the Crashed mix (`crash`, 411C10 for 0.2 s); when that
    /// is accepted the one-shot skips its cooldown (435B20's flag).
    #[allow(clippy::too_many_arguments)]
    fn impact(
        &mut self,
        variety: &str,
        x: f32,
        position: [f32; 3],
        group: usize,
        player: bool,
        crash: &mut dyn FnMut() -> bool,
        out: &mut Vec<Play>,
    ) {
        let Some(three) = self.bank.impacts.get(variety).cloned() else { return };
        let curves: Vec<Option<Curve>> = three.iter().map(|n| self.bank.infos.get(n).cloned()).collect();
        let Some(soft) = &curves[0] else { return };
        if x < soft.min_vel {
            return;
        }
        let crashed = player && curves[2].as_ref().is_some_and(|hard| x > hard.min_vel) && crash();
        let pick = if soft.contains(x) {
            0
        } else if curves[1].as_ref().is_some_and(|c| c.contains(x)) {
            1
        } else {
            2
        };
        self.one_shot(&three[pick], x, position, group, !crashed, out);
    }

    /// Car `k`'s contacts of this tick (4563F0 per contact), with no mix to
    /// switch to Crashed.
    pub fn contacts(&mut self, k: usize, car: &Car, contacts: &[Contact], out: &mut Vec<Play>) {
        self.contacts_crashing(k, car, contacts, &mut || false, out);
    }

    /// `contacts` with `crash` asking the mix for the Crashed mode
    /// (`audio_mix::ModeMix::set_for`); it returns whether the mode was set.
    pub fn contacts_crashing(
        &mut self,
        k: usize,
        car: &Car,
        contacts: &[Contact],
        crash: &mut dyn FnMut() -> bool,
        out: &mut Vec<Play>,
    ) {
        let group = if car.player { PANEL_COLL } else { AI };
        for c in contacts {
            if car.mass <= 0. {
                break;
            }
            let x = 10. * c.impact / car.mass;
            if x <= 0. || !x.is_finite() {
                continue;
            }
            let Some((side, mode)) = classify_mode(car, c.point) else { continue };
            // 4559C0: side and roof hits zero the airtime.
            if side != Side::FrontBack {
                self.air_mut(k).0 = 0.;
            }
            let variety = match side {
                Side::FrontBack => "PrimaryFrontBack",
                Side::Sides => "PrimarySides",
                Side::Roof => "PrimaryRoof",
            };
            // 453710 before the impact, only when the other side has an
            // AudioMaterial: its preset's carscrape info, the roof's own.
            if let Some(material) = &c.surface
                && let Some(info) = if side == Side::Roof {
                    Some(ROOF_SCRAPE.to_owned())
                } else {
                    self.bank.car_scrape.get(material).cloned()
                }
            {
                let p = car.pose;
                let offset = [c.point[0] - p[12], c.point[1] - p[13], c.point[2] - p[14]];
                self.scrape_contact(k, car, &info, x, offset, mode);
            }
            self.impact(variety, x, c.point, group, car.player, crash, out);
            // Sweeteners from the info's minVel (x >= 40 high, >= 15 low),
            // played through 44F010 -> 435940 with its cooldown flag set
            // (4535A0 passes 1): the same per-variety cooldown as impacts,
            // no -42 dB gate.
            if x >= 40. {
                self.sweetener("HighSweetenerInfo", x, c.point, group, out);
            }
            if x >= 15. {
                self.sweetener("LowSweetenerInfo", x, c.point, group, out);
            }
        }
    }

    fn air_mut(&mut self, k: usize) -> &mut (f32, f32) {
        if self.air.len() <= k {
            self.air.resize(k + 1, (0., 0.));
        }
        &mut self.air[k]
    }

    /// 43CE90 → 43C250 (cracked, message type 1) and 43C2B0 (smashed, type
    /// 2): a window of `WINDOWS` order (part ids 0x4E..0x53; 0x51, the front
    /// window, is the windscreen) plays WindScreen/Window Crack/Smash at
    /// x = 1.0 without cooldown, group slot +0, at the window's place of
    /// 41DC90: ±1 m along the car's z and x axes and 0.5 m up.
    pub fn glass(&mut self, car: &Car, window: usize, smashed: bool, out: &mut Vec<Play>) {
        // (z, x) signs of 41DC90 for ids 0x4E..0x53.
        const PLACES: [(f32, f32); 6] = [(-1., 0.), (-1., -1.), (-1., 1.), (1., 0.), (1., -1.), (1., 1.)];
        let Some(&(z, x)) = PLACES.get(window) else { return };
        let info = match (window == 3, smashed) {
            (true, false) => "WindScreenCrack",
            (true, true) => "WindScreenSmash",
            (false, false) => "WindowCrack",
            (false, true) => "WindowSmash",
        };
        let p = car.pose;
        let position = std::array::from_fn(|i| p[12 + i] + z * p[8 + i] + x * p[i] + 0.5 * p[4 + i]);
        let group = if car.player { PANEL_COLL } else { AI };
        self.one_shot(info, 1., position, group, false, out);
    }

    /// 9FF4F0 → 43D850 → 43BB10, when the damage code detaches part `id`
    /// (the original part id, `speech::part_id`): its separation
    /// CollisionInfo ([`separation_info`]) at x = 1.0 with the cooldown,
    /// group slot +0, at the part's place.
    pub fn separation(&mut self, car: &Car, id: u32, position: [f32; 3], out: &mut Vec<Play>) {
        let Some(info) = separation_info(id) else { return };
        let group = if car.player { PANEL_COLL } else { AI };
        self.one_shot(info, 1., position, group, true, out);
    }

    /// 4108B0, every car, once per tick: how hard car `k` was shaken,
    /// 10·(|Δω.z| + |Δω.x|) of its world angular velocity since the previous
    /// tick (+A60C, +A610); 0 on its first tick. Per frame in the original,
    /// per tick here [I].
    pub fn shaken(&mut self, k: usize, omega: [f32; 3]) -> f32 {
        if self.shaken.len() <= k {
            self.shaken.resize(k + 1, None);
        }
        let previous = self.shaken[k].replace(omega).unwrap_or(omega);
        let x = 10. * ((previous[2] - omega[2]).abs() + (previous[0] - omega[0]).abs());
        if x.is_finite() { x } else { 0. }
    }

    /// 9FF4F0 → 44D9D0, once per tick for every loose (hinged) part of the
    /// car: its dangling CollisionInfo ([`dangling_info`]) at the car's
    /// [`Listener::shaken`], with the cooldown, at the part's place.
    pub fn dangling(&mut self, car: &Car, id: u32, x: f32, position: [f32; 3], out: &mut Vec<Play>) {
        let Some(info) = dangling_info(id) else { return };
        let group = if car.player { PANEL_COLL } else { AI };
        self.one_shot(info, x, position, group, true, out);
    }

    /// The hinge callback 43D870 → 43C0C0: loose part `id` struck the stop of
    /// its hinge; `speed` is the joint impulse over the part's mass (m/s). Its
    /// slam CollisionInfo ([`slam_info`]) from the info's minVel on, with the
    /// cooldown, at the part's place.
    pub fn slam(&mut self, car: &Car, id: u32, speed: f32, position: [f32; 3], out: &mut Vec<Play>) {
        let Some(info) = slam_info(id) else { return };
        let group = if car.player { PANEL_COLL } else { AI };
        self.one_shot(info, speed.abs(), position, group, true, out);
    }

    /// 455FA0, once per tick after the step: while `airborne` the airtime
    /// grows (the first frame restarts the timer at 0.01 s, later frames
    /// read its elapsed time); on the first grounded tick a positive airtime
    /// is played as the PrimaryBot impact (carBot soft/med/hard 0.175–2 s,
    /// through 4535A0, so a long one asks the player's mix for Crashed) at
    /// the car's position, and cleared. Its 454560 call is
    /// [`Listener::tumble`].
    pub fn landing(
        &mut self,
        k: usize,
        car: &Car,
        airborne: bool,
        dt: f32,
        crash: &mut dyn FnMut() -> bool,
        out: &mut Vec<Play>,
    ) {
        let air = self.air_mut(k);
        if airborne {
            if air.0 == 0. {
                air.1 = 0.;
                air.0 = 0.01;
            } else {
                air.1 += dt;
                air.0 = air.1;
            }
            return;
        }
        let x = air.0;
        if x > 0. {
            air.0 = 0.;
            let group = if car.player { PANEL_COLL } else { AI };
            let position = [car.pose[12], car.pose[13], car.pose[14]];
            self.impact("PrimaryBot", x, position, group, car.player, crash, out);
        }
    }

    /// 4108B0 and 4486E0, the player only, once per tick: the change of the
    /// world angular velocity since the previous tick, |Δω.z| into
    /// YawImpact and |Δω.x| into PitchImpact (soft 0.25–0.6, med 0.6–1.5,
    /// hard 1.5–3 rad/s). Above the soft info's minVel, the info whose range
    /// holds it (else the hard one) plays with the cooldown on Displacement
    /// (group 8) at the car. Per frame in the original, per tick here [I].
    pub fn displacement(&mut self, car: &Car, omega: [f32; 3], out: &mut Vec<Play>) {
        let previous = self.spin.replace(omega).unwrap_or([0.; 3]);
        if !car.player {
            return;
        }
        let position = [car.pose[12], car.pose[13], car.pose[14]];
        for (variety, x) in [("YawImpact", (previous[2] - omega[2]).abs()), ("PitchImpact", (previous[0] - omega[0]).abs())] {
            let Some(three) = self.bank.impacts.get(variety).cloned() else { continue };
            let curves: Vec<Option<Curve>> = three.iter().map(|n| self.bank.infos.get(n).cloned()).collect();
            let Some(soft) = &curves[0] else { continue };
            if x <= soft.min_vel || !x.is_finite() {
                continue;
            }
            let pick = if soft.contains(x) {
                0
            } else if curves[1].as_ref().is_some_and(|c| c.contains(x)) {
                1
            } else {
                2
            };
            self.one_shot(&three[pick], x, position, DISPLACEMENT, true, out);
        }
    }

    /// 455FA0 → 454560 and 457BE0, every car, once per tick: the level of
    /// car `k`'s tumble loop ([`TUMBLE`] at the cockpit), `None` before its
    /// first tumble. Airborne with abs(ω.x) or abs(ω.z) above 0.5 (`omega`,
    /// the world angular velocity, +A614/+A618) the level steps toward
    /// min(0.2·(abs(ω.x) + abs(ω.z)), 1): +0.025 while below it, ×0.975
    /// otherwise; the first such tick starts the loop. On the ground a
    /// positive level falls by 0.05. Otherwise the loop keeps its level, and
    /// nothing stops it: at level 0 the curve gives −48 dB. Per frame in the
    /// original, per tick here [I].
    pub fn tumble(&mut self, k: usize, airborne: bool, omega: [f32; 3]) -> Option<f32> {
        if self.tumble.len() <= k {
            self.tumble.resize(k + 1, None);
        }
        let level = &mut self.tumble[k];
        let (x, z) = (omega[0].abs(), omega[2].abs());
        if airborne {
            if (x > 0.5 || z > 0.5) && (x + z).is_finite() {
                let target = (0.2 * (x + z)).min(1.);
                let l = level.get_or_insert(0.);
                *l = if target <= *l { *l * 0.975 } else { *l + 0.025 };
            }
        } else if let Some(l) = level.as_mut()
            && *l > 0.
        {
            *l -= 0.05;
        }
        *level
    }

    fn sweetener(&mut self, info: &str, x: f32, position: [f32; 3], group: usize, out: &mut Vec<Play>) {
        let Some(curve) = self.bank.infos.get(info).cloned() else { return };
        if self.cooling(&curve.variety) {
            return;
        }
        let (volume_db, pitch) = curve.at(x);
        out.push(Play { variety: curve.variety, volume_db, pitch, position, group });
    }

    /// 435940/435B20: a variety still inside its cooldown is skipped;
    /// otherwise its timer restarts with T = (rand % 3 + 1)·0.1 s.
    fn cooling(&mut self, variety: &str) -> bool {
        if self.cooldown.get(variety).is_some_and(|&(e, limit)| e <= limit) {
            return true;
        }
        let limit = (self.rand() % 3 + 1) as f32 * 0.1;
        self.cooldown.insert(variety.to_owned(), (0., limit));
        false
    }
}

/// 410350's separation table (car audio +97BC): the CollisionInfo 43BB10
/// plays when part `id` comes off. A part without an entry (the mirrors
/// 0x58/0x59, the exhaust 0x22) plays nothing; 43BB10 only logs "Cannot
/// find separeting mapping" (AUDIO_RESEARCH §17.3).
pub fn separation_info(id: u32) -> Option<&'static str> {
    Some(match id {
        0x0A | 0x60 | 0x61 => "BonnetSeparation",
        0x0B | 0x62..=0x64 => "BootSeparation",
        0x0C..=0x11 => "BumperSeparation",
        0x16..=0x19 => "DoorSeparation",
        0x1F | 0x65 | 0x66 => "ExSeparation",
        0x45 | 0x46 => "SpoilerSeparation",
        0x54..=0x57 => "WingSeparation",
        _ => return None,
    })
}

/// 410350's dangling table (car audio +9B64): the CollisionInfo 44D9D0 plays
/// while part `id` hangs loose. Wing 0x57 and the exhausts 0x1F and 0x22 have
/// no entry.
pub fn dangling_info(id: u32) -> Option<&'static str> {
    Some(match id {
        0x0C..=0x11 => "BumperDangling",
        0x45 | 0x46 => "SpoilerDangling",
        0x54..=0x56 => "WingDangling",
        0x65 | 0x66 => "ExDangling",
        _ => return None,
    })
}

/// 410350's slam table (car audio +9F0C): the CollisionInfo 43C0C0 plays when
/// loose part `id` strikes the stop of its hinge.
pub fn slam_info(id: u32) -> Option<&'static str> {
    Some(match id {
        0x0A => "BonnetSlam",
        0x0B => "BootSlam",
        0x16..=0x19 => "DoorSlam",
        _ => return None,
    })
}

/// A playing one-shot.
#[derive(Clone, Copy)]
struct Voice {
    sound: usize,
    position: f64,
    step: f64,
    /// Channel gains: level times the voice's pan, fixed at the start.
    gain: Gains,
    /// The level alone (the reverb send, 4283C0: pre-pan).
    level: f32,
}

/// Mixes collision one-shots at `rate`; gains include the voice level, its
/// group and its distance term, fixed when the voice starts.
pub struct Mixer {
    bank: Arc<Bank>,
    rate: u32,
    voices: Vec<Voice>,
    random: u32,
    last: HashMap<String, usize>,
    /// Looping voices by slot (each car's scrape at its index, see
    /// [`Mixer::looped`]), in the order of the slots; a sample is picked when
    /// the loop starts.
    loops: Vec<(usize, Loop)>,
    /// Output channels mixed (the speaker layout's, 2 by default).
    channels: usize,
}

/// A looping scrape voice: gain and pitch follow the per-tick targets.
#[derive(Clone, Copy)]
struct Loop {
    sound: usize,
    position: f64,
    step: f64,
    target_step: f64,
    gain: Gains,
    target: Gains,
    level: f32,
    target_level: f32,
}

/// Per-sample approach of a loop's gain and pitch to the tick's targets,
/// about 10 ms at 48 kHz [I: smoothing between ticks only].
const LOOP_GLIDE: f32 = 0.002;

/// Loop slots of the cars' scrapes; the player's damage loops follow.
pub const LOOP_SLOTS: usize = 64;

/// Loop slot of car k's tumble loop: `TUMBLE_SLOTS + k`.
pub const TUMBLE_SLOTS: usize = 2 * LOOP_SLOTS;

/// First loop slot of the extra damage sounds: car k's are the
/// `extra_damage_audio::SLOTS` from `EXTRA_SLOTS + k * SLOTS`.
pub const EXTRA_SLOTS: usize = 3 * LOOP_SLOTS;

/// The tumble loop's CollisionInfo (manager +0x100, car-audio base +0x90):
/// named for glass, read only by 454560 and 457BE0 (AUDIO_RESEARCH §17.3).
pub const TUMBLE: &str = "ParticulateGlass";

/// One-shots playing at once at most [I: no cap found in 435B20; bounded here].
pub const VOICES: usize = 32;

impl Mixer {
    pub fn new(bank: Arc<Bank>, rate: u32) -> Self {
        Self {
            bank,
            rate,
            voices: Vec::with_capacity(VOICES),
            random: 0x1357_9bdf,
            last: HashMap::new(),
            loops: Vec::new(),
            channels: 2,
        }
    }

    /// Mixes `channels` output channels (a speaker layout's, at most [`MAX_CHANNELS`]).
    pub fn set_channels(&mut self, channels: usize) {
        self.channels = channels.clamp(1, MAX_CHANNELS);
    }

    fn pick(&mut self, variety: &str) -> Option<usize> {
        let v = self.bank.varieties.get(variety)?;
        if v.samples.is_empty() {
            return None;
        }
        // 413B80: a uniform pick that avoids repeating the last sample [I: RNG].
        let previous = self.last.get(variety).copied();
        let choices: Vec<usize> = v.samples.iter().copied().filter(|s| Some(*s) != previous || v.samples.len() == 1).collect();
        self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let sound = choices[(self.random >> 8) as usize % choices.len()];
        self.last.insert(variety.to_owned(), sound);
        Some(sound)
    }

    /// Car `car`'s scrape loop this tick: started on its first call (one
    /// sample of `variety`, looped), then gain, pan and pitch follow.
    pub fn scrape(&mut self, car: usize, variety: &str, pitch: f32, gain: f32, pan: Gains) {
        self.looped(car, variety, pitch, gain, pan);
    }

    /// Loop `slot` this tick, as [`Mixer::scrape`]; slots below
    /// [`LOOP_SLOTS`] are the cars' scrapes.
    pub fn looped(&mut self, slot: usize, variety: &str, pitch: f32, gain: f32, pan: Gains) {
        let at = self.loops.partition_point(|(s, _)| *s < slot);
        if self.loops.get(at).is_none_or(|(s, _)| *s != slot) {
            let Some(sound) = self.pick(variety) else { return };
            let step = f64::from(pitch) * f64::from(self.bank.sounds[sound].rate) / f64::from(self.rate);
            self.loops.insert(at, (slot, Loop { sound, position: 0., step, target_step: step, gain: [0.; MAX_CHANNELS], target: [0.; MAX_CHANNELS], level: 0., target_level: 0. }));
        }
        if let Some((_, l)) = self.loops.get_mut(at) {
            l.target = pan.map(|p| gain.max(0.) * p);
            l.target_level = gain.max(0.);
            l.target_step = f64::from(pitch) * f64::from(self.bank.sounds[l.sound].rate) / f64::from(self.rate);
        }
    }

    /// Every loop glides to silence and keeps its place: the next
    /// [`Mixer::looped`] of a slot brings it back. The port's frozen race,
    /// pause and failure stop the per-tick level updates that would have
    /// faded the loops (docs/AUDIO_RESEARCH.md §29).
    pub fn hush(&mut self) {
        for (_, l) in &mut self.loops {
            l.target = [0.; MAX_CHANNELS];
            l.target_level = 0.;
        }
    }

    /// Ends loop `slot` at once (the voice's stop, A23350).
    pub fn stop(&mut self, slot: usize) {
        self.loops.retain(|(s, _)| *s != slot);
    }

    pub fn loops(&self) -> usize {
        self.loops.len()
    }

    /// Start `play` at `gain` (linear, group and distance included) with
    /// the channel gains `pan` (`speaker_pan::Layout::gains`).
    pub fn start(&mut self, variety: &str, pitch: f32, gain: f32, pan: Gains) -> bool {
        if gain <= 0. || self.voices.len() >= VOICES {
            return false;
        }
        let Some(sound) = self.pick(variety) else { return false };
        let s = &self.bank.sounds[sound];
        self.voices.push(Voice {
            sound,
            position: 0.,
            step: f64::from(pitch) * f64::from(s.rate) / f64::from(self.rate),
            gain: pan.map(|p| gain * p),
            level: gain,
        });
        true
    }

    pub fn active(&self) -> usize {
        self.voices.len()
    }

    /// One stereo frame (left, right).
    pub fn sample(&mut self) -> [f32; 2] {
        let (frame, _) = self.sample_frame();
        [frame[0], frame[1]]
    }

    /// One frame in the mixed channels and the summed reverb send.
    pub fn sample_frame(&mut self) -> (Gains, f32) {
        let mut out = [0.; MAX_CHANNELS];
        let mut wet = 0.;
        let channels = self.channels;
        let bank = &self.bank;
        self.voices.retain_mut(|v| {
            let s = &bank.sounds[v.sound];
            let frames = s.pcm.len() / s.channels;
            let i = v.position as usize;
            if i + 1 >= frames {
                return false;
            }
            let frac = (v.position - v.position.floor()) as f32;
            let a = s.pcm[i * s.channels];
            let b = s.pcm[(i + 1) * s.channels];
            let value = a + (b - a) * frac;
            for (o, g) in out[..channels].iter_mut().zip(&v.gain) {
                *o += value * g;
            }
            wet += value * v.level;
            v.position += v.step;
            true
        });
        for (_, l) in &mut self.loops {
            let s = &bank.sounds[l.sound];
            let frames = s.pcm.len() / s.channels;
            if frames < 2 {
                continue;
            }
            for (g, t) in l.gain[..channels].iter_mut().zip(l.target) {
                *g = crate::audio_mix::flush(*g + (t - *g) * LOOP_GLIDE);
            }
            l.level = crate::audio_mix::flush(l.level + (l.target_level - l.level) * LOOP_GLIDE);
            l.step += (l.target_step - l.step) * f64::from(LOOP_GLIDE);
            let i = l.position as usize % frames;
            let frac = (l.position - l.position.floor()) as f32;
            let a = s.pcm[i * s.channels];
            let b = s.pcm[(i + 1) % frames * s.channels];
            let value = a + (b - a) * frac;
            for (o, g) in out[..channels].iter_mut().zip(&l.gain) {
                *o += value * g;
            }
            wet += value * l.level;
            l.position = (l.position + l.step) % frames as f64;
        }
        (out, wet)
    }
}

#[cfg(test)]
mod tests {
    use crate::speaker_pan::front;
    use super::*;

    fn car() -> Car {
        let mut pose = [0.; 16];
        pose[0] = 1.;
        pose[5] = 1.;
        pose[10] = 1.;
        pose[15] = 1.;
        Car {
            pose,
            mass: 1200.,
            bottom: 0.1,
            roof: 1.4,
            player: true,
            velocity: [0., 0., 10.],
            impulse: Some([0., 0., 900.]),
        }
    }

    fn contact(point: [f32; 3], impact: f32, surface: Option<&str>) -> Contact {
        Contact { point, impact, surface: surface.map(str::to_owned) }
    }

    fn scrape_bank() -> Arc<Bank> {
        let curve = |variety: &str, lo: f32, hi: f32| Curve {
            variety: variety.into(),
            min_vel: 0.,
            max_vel: 1.,
            min_vol: lo,
            max_vol: hi,
            min_pitch: 0.85,
            max_pitch: 1.2,
        };
        Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: HashMap::from([
                ("CarScrapeSideRoad".into(), curve("ScrapeSideRoad", -24., -18.)),
                ("CarScrapeRoof".into(), curve("ScrapeRoofRoad", -24., -18.)),
            ]),
            impacts: HashMap::new(),
            car_scrape: HashMap::from([("TARMAC".into(), "CarScrapeSideRoad".into())]),
        })
    }

    #[test]
    fn scrapes_follow_453710_and_458780() {
        let bank = scrape_bank();
        let mut listener = Listener::new(bank);
        let mut c = car();
        let mut out = Vec::new();
        // Side contact in the front half: mode 0. No AudioMaterial: no scrape.
        let side = [0.9, 0.4, 0.3];
        listener.contacts(0, &c, &[contact(side, 1200., None)], &mut out);
        assert!(listener.scrape(0).is_none_or(|s| s.info.is_none()));
        // x = 10 > 1 on TARMAC: the voice starts with a zero envelope.
        listener.contacts(0, &c, &[contact(side, 1200., Some("TARMAC"))], &mut out);
        let s = listener.scrape(0).unwrap();
        assert_eq!((s.info.as_deref(), s.envelope, s.mode), (Some("CarScrapeSideRoad"), 0., 0));
        let v = listener.scrape_frame(0, &c).unwrap();
        assert_eq!((v.variety.as_str(), v.volume_db, v.group), ("ScrapeSideRoad", -48., PANEL_COLL));
        // Under 15 m/s each contact adds 0.1; above it the envelope is 1.
        listener.contacts(0, &c, &[contact(side, 1200., Some("TARMAC"))], &mut out);
        assert!((listener.scrape(0).unwrap().envelope - 0.1).abs() < 1e-6);
        c.velocity = [0., 0., 30.];
        listener.contacts(0, &c, &[contact(side, 1200., Some("TARMAC"))], &mut out);
        assert_eq!(listener.scrape(0).unwrap().envelope, 1.);
        // Mode 0: the emitter sits 1.5 m along the car's x axis.
        assert_eq!(listener.scrape(0).unwrap().offset, [1.5, 0., 0.]);
        for _ in 0..40 {
            listener.scrape_frame(0, &c);
        }
        let v = listener.scrape_frame(0, &c).unwrap();
        // 30 m/s: target lin2dB(1.2) = 0 dB minus up to 8 dB of jitter
        // (and the rare -24 drop), pitch (30/45 - 0.8)/0.7 < 0 -> 0 -> 0.5.
        assert!(v.volume_db <= 0. && v.volume_db > -24., "{v:?}");
        assert_eq!(v.pitch, 0.5);
        // Back half: mode 1, -1.5 along x. The info never changes.
        listener.contacts(0, &c, &[contact([0.9, 0.4, -0.3], 1200., Some("TARMAC"))], &mut out);
        assert_eq!(listener.scrape(0).unwrap().offset, [-1.5, 0., 0.]);
        // Slow or without an impulse the envelope halves each tick.
        c.impulse = None;
        let before = listener.scrape(0).unwrap().envelope;
        listener.scrape_frame(0, &c);
        assert_eq!(listener.scrape(0).unwrap().envelope, before * 0.5);
        // Without a body contact flag 453710 does nothing.
        listener.contacts(0, &c, &[contact(side, 1200., Some("TARMAC"))], &mut out);
        assert_eq!(listener.scrape(0).unwrap().envelope, before * 0.5);
        // Too slow for the side gate (0.3 m/s horizontal): nothing.
        c.impulse = Some([0., 0., 900.]);
        c.velocity = [0.2, 3., 0.];
        listener.contacts(0, &c, &[contact(side, 1200., Some("TARMAC"))], &mut out);
        assert_eq!(listener.scrape(0).unwrap().envelope, before * 0.5);
        // An AI car has its own voice on the AI group.
        c.player = false;
        c.velocity = [0., 0., 20.];
        listener.contacts(3, &c, &[contact([0., 0.8, 0.], 1200., Some("TARMAC"))], &mut out);
        let s = listener.scrape(3).unwrap();
        assert_eq!((s.info.as_deref(), s.mode), (Some(ROOF_SCRAPE), 2));
        assert_eq!(listener.scrape_frame(3, &c).unwrap().group, AI);
    }

    #[test]
    fn contacts_are_classified_like_4559c0() {
        let c = car();
        assert_eq!(classify(&c, [0., 0.4, 2.]), Some(Side::FrontBack));
        assert_eq!(classify(&c, [0., 0.4, -2.]), Some(Side::FrontBack));
        assert_eq!(classify(&c, [0.9, 0.4, 0.3]), Some(Side::Sides));
        assert_eq!(classify(&c, [0., 0.8, 0.]), Some(Side::Roof));
        // Below −bottom: the floor makes no sound.
        assert_eq!(classify(&c, [0.5, -0.2, 1.]), None);
        // Within 0.5 m of the origin and not roof/floor: none.
        assert_eq!(classify(&c, [0.2, 0.3, 0.2]), None);
    }

    #[test]
    fn curves_interpolate_and_clamp() {
        let c = Curve {
            variety: "v".into(),
            min_vel: 3.,
            max_vel: 10.,
            min_vol: -3.,
            max_vol: 0.,
            min_pitch: 0.85,
            max_pitch: 1.1,
        };
        assert_eq!(c.at(3.), (-3., 0.85));
        assert_eq!(c.at(100.), (0., 1.1));
        let (v, p) = c.at(6.5);
        assert!((v + 1.5).abs() < 1e-6 && (p - 0.975).abs() < 1e-6);
        // minVel = maxVel (cracksmash): t = 0 up to it, 1 above.
        let flat = Curve { min_vel: 1., max_vel: 1., ..c.clone() };
        assert_eq!(flat.at(1.), (-3., 0.85));
        assert_eq!(flat.at(1.5), (0., 1.1));
        // maxVel below minVel (the temp preset's 3.0 and 1.0): from minVel on
        // t = 1, the max values; between the two the lerp runs from maxVel.
        let inverted = Curve { min_vel: 3., max_vel: 1., ..c };
        assert_eq!(inverted.at(3.), (0., 1.1));
        assert_eq!(inverted.at(7.), (0., 1.1));
        assert_eq!(inverted.at(1.), (-3., 0.85));
        let (v, p) = inverted.at(2.);
        assert!((v + 1.5).abs() < 1e-6 && (p - 0.975).abs() < 1e-6);
    }

    #[test]
    fn glass_follows_43c250_and_43c2b0() {
        let curve = |variety: &str| Curve {
            variety: variety.into(),
            min_vel: 1.,
            max_vel: 1.,
            min_vol: -7.,
            max_vol: -7.,
            min_pitch: 0.95,
            max_pitch: 1.1,
        };
        let names = ["WindScreenCrack", "WindScreenSmash", "WindowCrack", "WindowSmash"];
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: names.iter().map(|n| (n.to_string(), curve(n))).collect(),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        });
        let mut listener = Listener::new(bank);
        let mut c = car();
        c.pose[12..15].copy_from_slice(&[10., 0., 20.]);
        let mut out = Vec::new();
        // Window 3 (part 0x51, window_f) is the windscreen, 1 m ahead.
        listener.glass(&c, 3, false, &mut out);
        listener.glass(&c, 3, true, &mut out);
        // Window 1 (0x4F, window_bl): back and −x. No cooldown: twice.
        listener.glass(&c, 1, true, &mut out);
        listener.glass(&c, 1, true, &mut out);
        let got: Vec<_> = out.iter().map(|p| (p.variety.as_str(), p.position, p.group)).collect();
        assert_eq!(
            got,
            [
                ("WindScreenCrack", [10., 0.5, 21.], PANEL_COLL),
                ("WindScreenSmash", [10., 0.5, 21.], PANEL_COLL),
                ("WindowSmash", [9., 0.5, 19.], PANEL_COLL),
                ("WindowSmash", [9., 0.5, 19.], PANEL_COLL),
            ]
        );
        assert!(out.iter().all(|p| (p.volume_db, p.pitch) == (-7., 0.95)));
        c.player = false;
        out.clear();
        listener.glass(&c, 5, false, &mut out);
        assert_eq!((out[0].variety.as_str(), out[0].position, out[0].group), ("WindowCrack", [11., 0.5, 21.], AI));
    }

    #[test]
    fn a_tumbling_car_raises_its_loop_and_the_ground_lowers_it() {
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: HashMap::new(),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        });
        let mut l = Listener::new(bank);
        // No loop before the first tumble: on the ground, or a slow spin in the air.
        assert_eq!(l.tumble(1, false, [3., 0., 3.]), None);
        assert_eq!(l.tumble(1, true, [0.4, 9., -0.5]), None);
        assert_eq!(l.tumble(1, true, [f32::NAN, 0., 2.]), None);
        // ω.x = 1, ω.z = −1: the target is 0.4, reached by +0.025 steps.
        let levels: Vec<f32> = (0..30).map(|_| l.tumble(1, true, [1., 0., -1.]).unwrap()).collect();
        assert!((levels[0] - 0.025).abs() < 1e-6 && (levels[1] - 0.05).abs() < 1e-6);
        assert!(levels.iter().all(|&v| v <= 0.425 + 1e-5));
        // Past the target it falls by 2.5 %, then climbs again.
        let over = levels.iter().position(|&v| v > 0.4).unwrap();
        assert!((levels[over + 1] - levels[over] * 0.975).abs() < 1e-6);
        // A huge spin aims at 1.0 at most.
        let mut fast = Listener::new(l.bank.clone());
        let top = (0..60).map(|_| fast.tumble(0, true, [40., 0., 40.]).unwrap()).fold(0., f32::max);
        assert!((1. - 1e-5..=1.025 + 1e-5).contains(&top));
        // Airborne without a spin: the level holds.
        let held = *levels.last().unwrap();
        assert_eq!(l.tumble(1, true, [0.1, 0., 0.1]), Some(held));
        // On the ground: −0.05 a tick while positive, then it stays.
        let ground: Vec<f32> = (0..12).map(|_| l.tumble(1, false, [0.; 3]).unwrap()).collect();
        assert!((ground[0] - (held - 0.05)).abs() < 1e-6);
        let last = *ground.last().unwrap();
        assert!(last <= 0. && last > -0.05);
        assert_eq!(l.tumble(1, false, [0.; 3]), Some(last));
        // The other car never tumbled.
        assert_eq!(l.tumble(0, false, [0.; 3]), None);
    }

    #[test]
    fn loose_parts_rattle_when_the_car_is_shaken_and_slam_at_their_stop() {
        let curve = |variety: &str| Curve {
            variety: variety.into(),
            min_vel: 0.3,
            max_vel: 6.,
            min_vol: -6.,
            max_vol: 0.,
            min_pitch: 1.,
            max_pitch: 1.,
        };
        let names = ["BumperDangling", "WingDangling", "SpoilerDangling", "ExDangling", "BonnetSlam", "BootSlam", "DoorSlam"];
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: names.iter().map(|n| (n.to_string(), curve(n))).collect(),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        });
        // 410350's tables: no part has both sounds, and wing 0x57 has neither.
        assert!((0..0xEA).all(|id| dangling_info(id).is_none() || slam_info(id).is_none()));
        assert_eq!((dangling_info(0x57), slam_info(0x57)), (None, None));
        let mut listener = Listener::new(bank);
        let mut c = car();
        // The first tick has no change; then 10·(|Δω.z| + |Δω.x|), yaw left out.
        assert_eq!(listener.shaken(1, [5., 5., 5.]), 0.);
        assert!((listener.shaken(1, [5.1, 9., 4.8]) - 3.).abs() < 1e-4);
        assert_eq!(listener.shaken(1, [5.1, 9., 4.8]), 0.);
        assert_eq!(listener.shaken(0, [1., 1., 1.]), 0.);
        let mut out = Vec::new();
        // Steady: below the info's minVel. Shaken: once per cooldown.
        listener.dangling(&c, 15, 0.2, [1., 2., 3.], &mut out);
        assert!(out.is_empty());
        listener.dangling(&c, 15, 3., [1., 2., 3.], &mut out);
        listener.dangling(&c, 15, 3., [1., 2., 3.], &mut out);
        // A bonnet hangs without a dangling sound and a bumper has no slam.
        listener.dangling(&c, 10, 3., [0.; 3], &mut out);
        listener.slam(&c, 15, 3., [0.; 3], &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].variety.as_str(), out[0].group, out[0].position), ("BumperDangling", PANEL_COLL, [1., 2., 3.]));
        out.clear();
        c.player = false;
        listener.slam(&c, 10, 0.2, [0.; 3], &mut out);
        assert!(out.is_empty());
        listener.slam(&c, 10, 6., [0.; 3], &mut out);
        listener.slam(&c, 24, 0.3, [0.; 3], &mut out);
        let heard: Vec<_> = out.iter().map(|p| (p.variety.as_str(), p.volume_db, p.group)).collect();
        assert_eq!(heard, [("BonnetSlam", 0., AI), ("DoorSlam", -6., AI)]);
    }

    #[test]
    fn a_part_that_comes_off_plays_its_separation_info_once_per_cooldown() {
        let curve = |variety: &str| Curve {
            variety: variety.into(),
            min_vel: 0.,
            max_vel: 1.,
            min_vol: -12.,
            max_vol: -3.,
            min_pitch: 1.,
            max_pitch: 1.,
        };
        let names = ["BonnetSeparation", "BumperSeparation", "WingSeparation", "ExSeparation"];
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: names.iter().map(|n| (n.to_string(), curve(n))).collect(),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        });
        let mut listener = Listener::new(bank);
        let mut c = car();
        let mut out = Vec::new();
        // 410350's table, by the original part ids.
        let ids = [10, 15, 34, 84, 87, 88, 101];
        let infos: Vec<_> = ids.iter().map(|&id| separation_info(id)).collect();
        assert_eq!(
            infos,
            [
                Some("BonnetSeparation"),
                Some("BumperSeparation"),
                None,
                Some("WingSeparation"),
                Some("WingSeparation"),
                None,
                Some("ExSeparation")
            ]
        );
        // x = 1.0 is the curve's top; the player's go to Panel Coll.
        listener.separation(&c, 10, [1., 2., 3.], &mut out);
        // The cooldown holds a second bonnet; a mirror (0x58) has no entry.
        listener.separation(&c, 10, [1., 2., 3.], &mut out);
        listener.separation(&c, 0x58, [1., 2., 3.], &mut out);
        c.player = false;
        listener.separation(&c, 0x0C, [4., 5., 6.], &mut out);
        // An info whose minVel is above x = 1.0 is silent (435EA0's gate).
        let mut gated = Listener::new(Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: [("WingSeparation".to_string(), Curve { min_vel: 1.5, ..curve("WingSeparation") })].into(),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        }));
        let mut silent = Vec::new();
        gated.separation(&c, 84, [0.; 3], &mut silent);
        assert!(silent.is_empty());
        let got: Vec<_> = out.iter().map(|p| (p.variety.as_str(), p.volume_db, p.position, p.group)).collect();
        assert_eq!(
            got,
            [("BonnetSeparation", -3., [1., 2., 3.], PANEL_COLL), ("BumperSeparation", -3., [4., 5., 6.], AI)]
        );
    }

    /// A phone has only the files of the import list. v0.1.4 went out without
    /// env_trackprops.WIP on it and was silent in every collision.
    #[test]
    fn the_phones_import_list_has_the_collision_sounds() {
        let list = include_str!("../../../android/app/src/main/assets/grid-import/import.txt");
        for name in [
            "CMSamples.dic",
            "car_collisions.WIP",
            "car_genmec.WIP",
            "env_trackprops.WIP",
            "audioVarieties.bin",
            "CollisionInfos.bin",
            "ImpactVarieties.bin",
            "audioMaterials.bin",
            "audioProps.bin",
        ] {
            assert!(list.lines().any(|line| line.ends_with(&format!("\taudio/{name}"))), "{name} is not on the import list");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn shipped_collision_data_and_listener() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let bank = Bank::load(Path::new(&root)).unwrap();
        // 307 collision samples, the car_genmec (19) and env_trackprops
        // (241) samples the varieties name, dam_wheelsep and dam_tyreblow.
        eprintln!("{} samples, {:.1} MB decoded", bank.sounds.len(), bank.sounds.iter().map(|s| s.pcm.len() * 4).sum::<usize>() as f64 / 1e6);
        assert_eq!(bank.sounds.len(), 569);
        // The failing car's sounds (§59) with their samples.
        for (variety, samples) in [(WHEEL_OFF, 1), (crate::damage_audio::ENGINE_BLOW, 1), ("EscapeSteam", 1), ("GearDamage", 3)] {
            assert_eq!(bank.varieties[variety].samples.len(), samples, "{variety}");
        }
        assert_eq!((bank.infos[crate::damage_audio::STEAM].min_vel, bank.infos[crate::damage_audio::GEAR].min_vel), (0.2, 0.7));
        assert_eq!(
            bank.impacts["PrimaryFrontBack"],
            ["carFBSoft".to_string(), "carFBMed".into(), "carFBHard".into()]
        );
        let soft = &bank.infos["carFBSoft"];
        assert_eq!((soft.min_vel, soft.max_vel, soft.min_vol, soft.max_vol), (3., 10., -3., 0.));
        assert_eq!(bank.infos["carBotSoft"].variety, "carLandSoft");
        // An info with maxVel below minVel plays at its max values past the gate.
        let mut inverted: Vec<&str> = bank.infos.iter().filter(|(_, c)| c.max_vel < c.min_vel).map(|(n, _)| n.as_str()).collect();
        inverted.sort_unstable();
        eprintln!("{} CollisionInfos with maxVel < minVel: {inverted:?}", inverted.len());
        for name in &inverted {
            let c = &bank.infos[*name];
            assert_eq!(c.at(c.min_vel), (c.max_vol.clamp(-48., 0.), c.max_pitch.clamp(0.5, 2.)), "{name}");
        }
        // The temp preset is inverted (3.0 > 1.0), but its car users override
        // both speeds: carBotSoft rises from 0.175 to 0.37.
        assert_eq!((bank.infos["carBotSoft"].min_vel, bank.infos["carBotSoft"].max_vel), (0.175, 0.37));
        assert_eq!(inverted, ["DirtScrub", "FIXME", "uprootLarge", "uprootMed", "uprootSmall"]);
        // The glass infos use the cracksmash preset: −7 dB, pitch 0.95 at x = 1.
        for name in ["WindScreenCrack", "WindScreenSmash", "WindowCrack", "WindowSmash"] {
            assert_eq!(bank.infos[name].at(1.), (-7., 0.95), "{name}");
            assert!(bank.varieties.contains_key(&bank.infos[name].variety), "{name}");
        }
        // The tumble loop: −48 dB at level 0, −6 dB at 1, pitch 1.
        let tumble = &bank.infos[TUMBLE];
        assert_eq!((tumble.at(0.), tumble.at(1.)), ((-48., 1.), (-6., 1.)));
        assert!(bank.varieties.contains_key(&tumble.variety));
        // Every separation info of 410350's table exists and names a variety;
        // those with a minVel above x = 1.0 are silent in the original too.
        let mut gated_parts = Vec::new();
        for id in 0..0xEA {
            if let Some(name) = separation_info(id) {
                assert!(bank.varieties.contains_key(&bank.infos[name].variety), "{name}");
                if bank.infos[name].min_vel > 1. {
                    gated_parts.push(name);
                }
            }
        }
        for id in 0..0xEA {
            for name in [dangling_info(id), slam_info(id)].into_iter().flatten() {
                let info = &bank.infos[name];
                assert!(bank.varieties.contains_key(&info.variety), "{name}");
                assert!(info.min_vel > 0. && info.min_vel < info.max_vel, "{name}");
            }
        }
        gated_parts.sort_unstable();
        gated_parts.dedup();
        eprintln!("separation infos below their minVel at x = 1.0: {gated_parts:?}");
        let fb = &bank.varieties["carFBHard"];
        assert_eq!((fb.min_distance, fb.max_distance, fb.samples.len()), (4., 40., 9));
        let mut listener = Listener::new(bank.clone());
        let c = car();
        let mut out = Vec::new();
        // x = 10·impact/mass = 45: hard front hit and the sweeteners. Both
        // sweetener infos name the variety "dummy" (case-insensitively the
        // sample-less env_swooshzing Dummy), so they share one cooldown and
        // play nothing: car_collisions has no such variety (F490).
        listener.contacts(0, &c, &[contact([0., 0.4, 2.], 5400., None)], &mut out);
        let names: Vec<&str> = out.iter().map(|p| p.variety.as_str()).collect();
        assert_eq!(names, ["carFBHard", "dummy"]);
        assert_eq!(bank.infos["LowSweetenerInfo"].variety, "dummy");
        assert!(!bank.varieties.contains_key("dummy"));
        assert!(out.iter().all(|p| p.group == PANEL_COLL));
        // The same variety again within the cooldown is skipped.
        out.clear();
        listener.contacts(0, &c, &[contact([0., 0.4, 2.], 5400., None)], &mut out);
        assert_eq!(out.iter().filter(|p| p.variety == "carFBHard").count(), 0);
        for _ in 0..25 {
            listener.tick(0.016);
        }
        out.clear();
        listener.contacts(0, &c, &[contact([0., 0.4, 2.], 5400., None)], &mut out);
        assert_eq!(out[0].variety, "carFBHard");
        // Above the hard info's minVel (30) the player's hit asks for
        // Crashed; when the mix accepts, the one-shot skips its cooldown.
        let mut asked = 0;
        out.clear();
        listener.contacts_crashing(0, &c, &[contact([0., 0.4, 2.], 5400., None)], &mut || { asked += 1; true }, &mut out);
        assert_eq!((asked, out[0].variety.as_str()), (1, "carFBHard"));
        out.clear();
        listener.contacts_crashing(0, &c, &[contact([0., 0.4, 2.], 5400., None)], &mut || false, &mut out);
        assert_eq!(out.iter().filter(|p| p.variety == "carFBHard").count(), 0);
        // Medium hits and AI cars never ask.
        let mut ai = c;
        ai.player = false;
        listener.contacts_crashing(1, &ai, &[contact([0., 0.4, 2.], 5400., None)], &mut || { asked += 1; true }, &mut out);
        listener.contacts_crashing(0, &c, &[contact([0., 0.4, 2.], 2400., None)], &mut || { asked += 1; true }, &mut out);
        assert_eq!(asked, 1);
        // Landing (455FA0): 30 airborne ticks = 0.01 s, then 29·0.016 s,
        // carBotMed (0.37–0.57) on touchdown, at the car.
        out.clear();
        for _ in 0..30 {
            listener.landing(0, &c, true, 0.016, &mut || false, &mut out);
        }
        assert!(out.is_empty());
        listener.landing(0, &c, false, 0.016, &mut || false, &mut out);
        assert_eq!(out.iter().map(|p| p.variety.as_str()).collect::<Vec<_>>(), ["carLandMed"]);
        assert_eq!(out[0].position, [c.pose[12], c.pose[13], c.pose[14]]);
        // Once only, and a long flight (0.78 s, Hard) asks for Crashed.
        out.clear();
        listener.landing(0, &c, false, 0.016, &mut || false, &mut out);
        assert!(out.is_empty());
        for _ in 0..50 {
            listener.landing(0, &c, true, 0.016, &mut || false, &mut out);
        }
        listener.landing(0, &c, false, 0.016, &mut || { asked += 1; true }, &mut out);
        assert_eq!((asked, out[0].variety.as_str()), (2, "carLandHard"));
        // A side hit in the air restarts the airtime: a short hop is silent.
        out.clear();
        for _ in 0..30 {
            listener.landing(0, &c, true, 0.016, &mut || false, &mut out);
        }
        listener.contacts(0, &c, &[contact([0.9, 0.4, 0.3], 100., None)], &mut out);
        for _ in 0..5 {
            listener.landing(0, &c, true, 0.016, &mut || false, &mut out);
        }
        listener.landing(0, &c, false, 0.016, &mut || false, &mut out);
        assert!(out.is_empty(), "{:?}", out.iter().map(|p| &p.variety).collect::<Vec<_>>());
        // Displacement (4486E0): a 1 rad/s change of ω.z is a medium yaw
        // (0.6–1.5) and 2 rad/s of ω.x a hard pitch; no change, nothing.
        listener.displacement(&c, [0.; 3], &mut out);
        listener.displacement(&c, [2., 0., 1.], &mut out);
        let names: Vec<&str> = out.iter().map(|p| p.variety.as_str()).collect();
        assert_eq!(names, ["YawMed", "PitchHard"]);
        assert!(out.iter().all(|p| p.group == DISPLACEMENT) && bank.varieties.contains_key("YawMed"));
        out.clear();
        listener.displacement(&c, [2., 0., 1.], &mut out);
        assert!(out.is_empty());
        // Too soft: nothing.
        out.clear();
        listener.contacts(0, &c, &[contact([0.9, 0.4, 0.3], 100., None)], &mut out);
        assert!(out.is_empty());
        // Scrapes: every AudioMaterial preset names a carscrape info; only
        // the `grass` preset gives SideOther (per-material attributes, such
        // as WALL's, are not read).
        assert_eq!(bank.car_scrape["TARMAC"], "CarScrapeSideRoad");
        assert_eq!(bank.car_scrape["WALL"], "CarScrapeSideRoad");
        assert_eq!(bank.car_scrape["GRASS"], "CarScrapeSideOther");
        for info in ["CarScrapeSideRoad", "CarScrapeSideOther", ROOF_SCRAPE] {
            let curve = &bank.infos[info];
            assert_eq!((curve.min_vol, curve.max_vol), (-24., -18.), "{info}");
            assert!(!bank.varieties[&curve.variety].samples.is_empty(), "{info}");
        }
        let mut mixer = Mixer::new(bank, 48_000);
        // Hard right: everything in the right channel.
        assert!(mixer.start("carFBHard", 1., 0.5, front([0., 2f32.sqrt()])));
        assert!(!mixer.start("dummy", 1., 1., front([1., 1.])));
        let frames: Vec<[f32; 2]> = (0..48_000).map(|_| mixer.sample()).collect();
        let peak = |c: usize| frames.iter().map(|f| f[c].abs()).fold(0f32, f32::max);
        assert!(peak(1) > 0.01 && peak(1) < 1. && peak(0) == 0.);
        mixer.scrape(0, "ScrapeSideRoad", 0.5, 0.5, front([1., 1.]));
        assert_eq!(mixer.loops(), 1);
        // The loop keeps playing past its sample's end, centred.
        let late: Vec<[f32; 2]> = (0..96_000).map(|_| mixer.sample()).skip(72_000).collect();
        let late_peak = late.iter().map(|f| f[0].abs()).fold(0f32, f32::max);
        assert!(late_peak > 0.001 && late_peak < 1., "{late_peak}");
        assert!(late.iter().all(|f| (f[0] - f[1]).abs() < 1e-6));
        // Hushed (the ticks stopped): below -80 dB within 0.1 s (the 0.002 glide), the loop kept; the
        // next level brings it back.
        mixer.hush();
        let quiet: Vec<[f32; 2]> = (0..9_600).map(|_| mixer.sample()).skip(4_800).collect();
        assert!(quiet.iter().all(|f| f[0].abs() < 1e-4), "{:?}", quiet.iter().map(|f| f[0].abs()).fold(0f32, f32::max));
        assert_eq!(mixer.loops(), 1);
        mixer.scrape(0, "ScrapeSideRoad", 0.5, 0.5, front([1., 1.]));
        let back = (0..48_000).map(|_| mixer.sample()[0].abs()).fold(0f32, f32::max);
        assert!(back > 0.001, "{back}");
    }
}
