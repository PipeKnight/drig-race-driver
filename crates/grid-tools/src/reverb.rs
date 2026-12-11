//! Track reverb zones and the software reverb (FIDELITY_BACKLOG row 142 item 1,
//! docs/AUDIO_RESEARCH.md §39).
//!
//! The original [O static, §39]:
//! - every box in a track's `ambience_triggers.xml` is an AMBIENCE_REVERB trigger whose
//!   REVERB_SETTING names a preset of `audio/effects.bin` (PC block);
//! - the boxes are tested against a 2 m sphere on the player's car (0x90B2D0, 0x9139C0); a box
//!   fires once when the car enters it (0x908A20) and its preset replaces the reverb at once
//!   (0x43E460); leaving changes nothing, so the last box entered stays in effect;
//! - DefaultReverb is set at level load; the Internal (cockpit) audio camera forces InCar and
//!   leaving it puts the zone's preset back (0x43E200, 0x433900);
//! - the preset is sent as an EFX EAX reverb (0xA306D0 → 0xA269B0): GAINHF ← Treble, GAINLF ←
//!   Bass, REFLECTIONS_DELAY ← PreDelay, REFLECTIONS_GAIN ← Reflections, LATE_REVERB_GAIN ←
//!   Reverb, DECAY_TIME ← Decay, DECAY_HFRATIO ← Damping (dB as 10^(dB/20)); the other
//!   properties keep the OpenAL defaults;
//! - the shipped Generic Software device has one reverb slot, and the 3D groups send to it at
//!   their own gain and distance (0x4283C0); speech, HUD and music stay dry.
//!
//! The port mixes the sends of every voice into one mono bus (`audio_bus::Bus`) and renders it here.
//! [I] Creative's software reverb itself is not in the game; this is an EAX-style reverb with
//! the same parameters: early reflections at the pre-delay, a four-line feedback delay network
//! with the decay time at mid frequencies and decay × HF ratio at the 5 kHz HF reference, and
//! the input shelved by GAINHF/GAINLF.
use crate::audio_mix::flush;
use grid_formats::binxml;
use std::{collections::HashMap, path::Path};

/// One effects.bin preset (its PC block).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    /// Seconds before the reflections.
    pub pre_delay: f32,
    pub reflections_db: f32,
    pub reverb_db: f32,
    /// Mid-frequency decay time in seconds.
    pub decay: f32,
    /// Decay HF ratio.
    pub damping: f32,
    pub bass_db: f32,
    /// Not sent by 0xA306D0 [O]; kept for the record.
    pub frequency: f32,
    pub treble_db: f32,
}

/// The preset the original starts every race with.
pub const DEFAULT: &str = "DefaultReverb";
/// The preset the Internal audio camera forces.
pub const IN_CAR: &str = "InCar";
/// Radius of the query sphere on the player's car (0x90B2D0, 0xCB8DA4).
pub const CAR_SPHERE: f32 = 2.;

/// EFX defaults the game does not set (OpenAL EFX EAX reverb).
const EFX_GAIN: f32 = 0.32;
const EFX_LATE_DELAY: f32 = 0.011;
const EFX_HF_REFERENCE: f32 = 5000.;
const EFX_LF_REFERENCE: f32 = 250.;

fn db(value: f32) -> f32 {
    10f32.powf(value * 0.05)
}

/// effects.bin's presets by lower-case name (the trigger names are not always CamelCase).
#[derive(Clone, Debug, Default)]
pub struct Presets(pub HashMap<String, Preset>);
impl Presets {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("audio/effects.bin");
        let bytes = grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let doc = binxml::read(bytes).map_err(|e| format!("effects.bin: {e:?}"))?;
        let mut out = HashMap::new();
        for effect in doc.elements.iter().filter(|e| e.name == "Effect") {
            let Some(name) = attr(effect, "name") else { continue };
            let Some(pc) = doc.elements[effect.children.clone()].iter().find(|e| e.name == "PC") else {
                continue;
            };
            let value = |key: &str| {
                doc.elements[pc.children.clone()]
                    .iter()
                    .find(|e| e.name == key)
                    .and_then(|e| attr(e, "value"))
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .filter(|v| v.is_finite())
            };
            let (Some(pre_delay), Some(reflections_db), Some(reverb_db), Some(decay), Some(damping)) =
                (value("PreDelay"), value("Reflections"), value("Reverb"), value("Decay"), value("Damping"))
            else {
                continue;
            };
            out.insert(
                name.to_ascii_lowercase(),
                Preset {
                    pre_delay,
                    reflections_db,
                    reverb_db,
                    decay,
                    damping,
                    bass_db: value("Bass").unwrap_or(0.),
                    frequency: value("Frequency").unwrap_or(EFX_HF_REFERENCE),
                    treble_db: value("Treble").unwrap_or(0.),
                },
            );
        }
        Ok(Self(out))
    }
    pub fn get(&self, name: &str) -> Option<&Preset> {
        self.0.get(&name.to_ascii_lowercase())
    }
}

fn attr<'a>(e: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
    e.attributes.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// One AMBIENCE_REVERB box.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// Column-major world transform (TRANSFORM COL0..COL3, game frame).
    pub transform: [f32; 16],
    /// SIZE [I: full extents about the transform's origin; 0x917CB0 stores it as the
    /// trigger's shape scale +0x48..+0x50].
    pub size: [f32; 3],
    pub preset: String,
}
impl Zone {
    /// Whether a sphere of `radius` at `point` touches the box.
    pub fn touches(&self, point: [f32; 3], radius: f32) -> bool {
        let m = &self.transform;
        let d = [point[0] - m[12], point[1] - m[13], point[2] - m[14]];
        let mut outside = 0f32;
        for axis in 0..3 {
            let column = [m[axis * 4], m[axis * 4 + 1], m[axis * 4 + 2]];
            let length = (column[0] * column[0] + column[1] * column[1] + column[2] * column[2]).sqrt().max(1e-6);
            let local = (d[0] * column[0] + d[1] * column[1] + d[2] * column[2]) / length;
            let excess = (local.abs() - self.size[axis] * 0.5).max(0.);
            outside += excess * excess;
        }
        outside <= radius * radius
    }
}

/// A track's reverb boxes: `tracks/<region>/<track>/ambience_triggers.xml`. A track without
/// the file has none.
pub fn zones(root: &Path, track_folder: &str) -> Result<Vec<Zone>, String> {
    let path = root.join(track_folder).join("ambience_triggers.xml");
    if !grid_formats::game_fs::exists(&path) {
        return Ok(Vec::new());
    }
    let bytes = grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_zones(&bytes)
}

pub fn parse_zones(bytes: &[u8]) -> Result<Vec<Zone>, String> {
    let doc = binxml::read(bytes).map_err(|e| format!("ambience_triggers: {e:?}"))?;
    let child = |e: &binxml::Element, name: &str| doc.elements[e.children.clone()].iter().find(|c| c.name == name);
    let number = |e: &binxml::Element, key: &str| attr(e, key).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.);
    let mut out = Vec::new();
    for instance in doc.elements.iter().filter(|e| e.name == "TRIGGERINSTANCE") {
        let kind = child(instance, "TYPE").and_then(|t| attr(t, "type")).unwrap_or("");
        if !kind.eq_ignore_ascii_case("AMBIENCE_REVERB") {
            continue;
        }
        let (Some(transform), Some(size), Some(preset)) =
            (child(instance, "TRANSFORM"), child(instance, "SIZE"), child(instance, "REVERB_SETTING"))
        else {
            continue;
        };
        let mut m = [0f32; 16];
        for (column, name) in ["COL0", "COL1", "COL2", "COL3"].into_iter().enumerate() {
            let Some(c) = child(transform, name) else { continue };
            for (row, key) in ["x", "y", "z", "W"].into_iter().enumerate() {
                m[column * 4 + row] = number(c, key);
            }
        }
        out.push(Zone {
            transform: m,
            size: [number(size, "x"), number(size, "y"), number(size, "z")],
            preset: attr(preset, "value").unwrap_or(DEFAULT).to_owned(),
        });
    }
    Ok(out)
}

/// Which preset is in effect: the last box the player's car entered, InCar while the audio
/// camera is Internal (0x43E200).
#[derive(Clone, Debug)]
pub struct Tracker {
    inside: Vec<bool>,
    zone: Option<usize>,
}
impl Tracker {
    pub fn new(zones: &[Zone]) -> Self {
        Self { inside: vec![false; zones.len()], zone: None }
    }
    /// One frame: `car` is the player car's position. Returns the zone preset's name.
    pub fn update<'a>(&mut self, zones: &'a [Zone], car: [f32; 3]) -> &'a str {
        for (k, zone) in zones.iter().enumerate() {
            let now = zone.touches(car, CAR_SPHERE);
            if now && !self.inside[k] {
                self.zone = Some(k);
            }
            self.inside[k] = now;
        }
        self.zone.map_or(DEFAULT, |k| zones[k].preset.as_str())
    }
    /// A restart (the original reloads the level and its triggers).
    pub fn reset(&mut self) {
        self.inside.iter_mut().for_each(|i| *i = false);
        self.zone = None;
    }
}

/// The preset name to apply for a zone preset and the audio camera.
pub fn effective(zone_preset: &str, camera: crate::audio_mix::Camera) -> &str {
    if camera == crate::audio_mix::Camera::Internal { IN_CAR } else { zone_preset }
}

/// A one-pole low-pass `y += a (x − y)` with a DC gain: the HF shelving and damping filters.
#[derive(Clone, Copy, Debug, Default)]
struct OnePole {
    a: f32,
    y: f32,
}
impl OnePole {
    fn process(&mut self, x: f32) -> f32 {
        self.y = flush(self.y + self.a * (x - self.y));
        self.y
    }
}
/// The one-pole coefficient whose gain at `frequency` is `gain` (≤ 1) relative to DC.
fn one_pole_for(gain: f32, frequency: f32, rate: f32) -> f32 {
    let gain = gain.clamp(1e-4, 1.);
    if gain >= 0.9999 {
        return 1.;
    }
    // |H(w)|² = a² / (1 − 2(1 − a)cos w + (1 − a)²) = g²; solve for b = 1 − a.
    let c = (std::f32::consts::TAU * frequency / rate).cos();
    let g2 = gain * gain;
    // g²(1 − 2bc + b²) = (1 − b)²  →  (g² − 1)b² + (2 − 2g²c)b + (g² − 1) = 0.
    let qa = g2 - 1.;
    let qb = 2. - 2. * g2 * c;
    let disc = (qb * qb - 4. * qa * qa).max(0.);
    let b = (-qb + disc.sqrt()) / (2. * qa);
    let b = if (0. ..1.).contains(&b) { b } else { (-qb - disc.sqrt()) / (2. * qa) };
    (1. - b.clamp(0., 0.9999)).clamp(1e-4, 1.)
}

const LINES: usize = 4;
/// FDN line lengths in seconds [I: mutually prime at 48 kHz, 30–45 ms].
const LINE_SECONDS: [f32; LINES] = [0.0297, 0.0371, 0.0411, 0.0437];
/// Early reflection taps after the pre-delay, seconds, and their signs [I].
const TAPS: [(f32, f32); 4] = [(0., 1.), (0.0035, -1.), (0.0073, 1.), (0.0112, -1.)];

/// The software reverb: mono in, a decorrelated stereo pair out.
pub struct Reverb {
    rate: f32,
    preset: Option<Preset>,
    input: Vec<f32>,
    at: usize,
    lines: [Vec<f32>; LINES],
    line_at: [usize; LINES],
    damping: [OnePole; LINES],
    feedback: [f32; LINES],
    hf_shelf: OnePole,
    hf_gain: f32,
    lf_shelf: OnePole,
    lf_gain: f32,
    reflections: f32,
    late: f32,
    pre: usize,
    late_delay: usize,
    taps: [usize; 4],
}
impl Reverb {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        let longest = (0.4 * rate) as usize;
        Self {
            rate,
            preset: None,
            input: vec![0.; longest],
            at: 0,
            lines: LINE_SECONDS.map(|s| vec![0.; (s * rate) as usize]),
            line_at: [0; LINES],
            damping: [OnePole::default(); LINES],
            feedback: [0.; LINES],
            hf_shelf: OnePole { a: 1., y: 0. },
            hf_gain: 1.,
            lf_shelf: OnePole { a: 1., y: 0. },
            lf_gain: 1.,
            reflections: 0.,
            late: 0.,
            pre: 0,
            late_delay: 0,
            taps: [0; 4],
        }
    }
    pub fn preset(&self) -> Option<Preset> {
        self.preset
    }
    /// Applies `preset` at once (0x43E460 has no cross-fade); `None` silences the output.
    pub fn set(&mut self, preset: Option<Preset>) {
        if self.preset == preset {
            return;
        }
        self.preset = preset;
        let Some(p) = preset else {
            self.reflections = 0.;
            self.late = 0.;
            return;
        };
        let rate = self.rate;
        let max = self.input.len() - 1;
        self.pre = ((p.pre_delay.max(0.) * rate) as usize).min(max);
        self.late_delay = ((EFX_LATE_DELAY * rate) as usize).min(max - self.pre);
        self.taps = TAPS.map(|(s, _)| ((s * rate) as usize + self.pre).min(max));
        self.reflections = EFX_GAIN * db(p.reflections_db) * 0.5;
        let decay = p.decay.max(0.1);
        let hf_decay = (decay * p.damping.clamp(0.1, 2.)).min(decay);
        for (k, seconds) in LINE_SECONDS.into_iter().enumerate() {
            // T60: 60 dB down after `decay` seconds.
            let g = 10f32.powf(-3. * seconds / decay);
            let g_hf = 10f32.powf(-3. * seconds / hf_decay);
            self.feedback[k] = g;
            self.damping[k].a = one_pole_for(g_hf / g, EFX_HF_REFERENCE, rate);
        }
        // Late level: the network's steady energy per unit input is about 1 / (1 − g²);
        // scale so its start matches LATE_REVERB_GAIN [I].
        let g_mean = self.feedback.iter().sum::<f32>() / LINES as f32;
        self.late = EFX_GAIN * db(p.reverb_db) * (1. - g_mean * g_mean).sqrt();
        self.hf_gain = db(p.treble_db).min(1.);
        self.hf_shelf.a = one_pole_for(self.hf_gain.max(1e-3), EFX_HF_REFERENCE, rate);
        self.lf_gain = db(p.bass_db).min(1.);
        self.lf_shelf.a = 1. - (-std::f32::consts::TAU * EFX_LF_REFERENCE / rate).exp();
    }
    /// One frame: the summed send in, the reverb's left and right out.
    pub fn process(&mut self, x: f32) -> [f32; 2] {
        if self.preset.is_none() {
            return [0.; 2];
        }
        // GAINHF: a low-pass whose response at the HF reference is the gain; GAINLF: the part
        // below the LF reference scaled.
        let x = if self.hf_gain < 0.9999 { self.hf_shelf.process(x) } else { x };
        let low = self.lf_shelf.process(x);
        let x = x - low + low * self.lf_gain;
        let n = self.input.len();
        self.input[self.at] = flush(x);
        let back = |d: usize| self.input[(self.at + n - d) % n];
        let mut early = [0f32; 2];
        for (k, (&tap, &(_, sign))) in self.taps.iter().zip(&TAPS).enumerate() {
            early[k % 2] += back(tap) * sign;
        }
        let into_late = back(self.pre + self.late_delay);
        self.at = (self.at + 1) % n;
        // Four-line FDN with a Hadamard feedback matrix (energy preserving).
        let outs: [f32; LINES] = std::array::from_fn(|k| self.lines[k][self.line_at[k]]);
        let h = [
            outs[0] + outs[1] + outs[2] + outs[3],
            outs[0] - outs[1] + outs[2] - outs[3],
            outs[0] + outs[1] - outs[2] - outs[3],
            outs[0] - outs[1] - outs[2] + outs[3],
        ];
        for (k, &mix) in h.iter().enumerate() {
            let damped = self.damping[k].process(mix * 0.5 * self.feedback[k]);
            let len = self.lines[k].len();
            // The tail ends at exact 0 instead of circulating subnormals (row 177).
            self.lines[k][self.line_at[k]] = flush(into_late + damped);
            self.line_at[k] = (self.line_at[k] + 1) % len;
        }
        let late = [(outs[0] + outs[2]) * self.late, (outs[1] + outs[3]) * self.late];
        [early[0] * self.reflections + late[0], early[1] * self.reflections + late[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    fn preset(decay: f32, damping: f32) -> Preset {
        Preset { pre_delay: 0.0273, reflections_db: -12., reverb_db: -11., decay, damping, bass_db: 0., frequency: 4000., treble_db: 0. }
    }
    /// The energy envelope of the reverb's impulse response in 10 ms windows.
    fn envelope(reverb: &mut Reverb, seconds: f32, mut input: impl FnMut(usize) -> f32) -> Vec<f32> {
        let n = (seconds * RATE as f32) as usize;
        let w = RATE as usize / 100;
        let mut out = vec![0f32; n / w];
        for i in 0..n {
            let [l, r] = reverb.process(input(i));
            if i / w < out.len() {
                out[i / w] += l * l + r * r;
            }
        }
        out
    }

    #[test]
    fn the_tail_ends_at_exact_silence() {
        // Row 177: the tail ends at 0 instead of circulating subnormal floats.
        let mut r = Reverb::new(RATE);
        r.set(Some(preset(2.6, 1.)));
        r.process(1.);
        let mut last = [1f32; 2];
        for _ in 0..RATE * 20 {
            last = r.process(0.);
        }
        assert_eq!(last, [0.; 2]);
        assert!(r.lines.iter().flatten().chain(&r.input).all(|&v| v == 0.));
    }

    #[test]
    fn the_late_reverb_decays_by_60_db_in_the_decay_time() {
        for decay in [0.5, 1.16, 2.6] {
            let mut r = Reverb::new(RATE);
            r.set(Some(preset(decay, 1.)));
            // Noise burst, then measure the slope of the tail.
            let mut seed = 1u32;
            let e = envelope(&mut r, decay * 1.2 + 0.3, |i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i < 4800 { (seed >> 8) as f32 / (1 << 24) as f32 - 0.5 } else { 0. }
            });
            let at = |s: f32| 10. * e[(s * 100.) as usize].max(1e-30).log10();
            let (a, b) = (0.2, 0.2 + decay * 0.5);
            let slope = (at(b) - at(a)) / (b - a);
            let t60 = -60. / slope;
            assert!((t60 / decay - 1.).abs() < 0.2, "decay {decay}: measured {t60}");
        }
    }
    #[test]
    fn damping_shortens_the_treble_decay() {
        let a = one_pole_for(0.5, EFX_HF_REFERENCE, RATE as f32);
        // The filter's own response at the reference is the gain.
        let w = std::f32::consts::TAU * EFX_HF_REFERENCE / RATE as f32;
        let b = 1. - a;
        let response = a / (1. - 2. * b * w.cos() + b * b).sqrt();
        assert!((response - 0.5).abs() < 0.01, "{response}");
        assert_eq!(one_pole_for(1., EFX_HF_REFERENCE, RATE as f32), 1.);
    }
    #[test]
    fn in_car_and_silence() {
        let mut r = Reverb::new(RATE);
        assert_eq!(r.process(1.), [0.; 2]);
        // InCar: reflections only (reverb −95 dB) within 30 ms.
        let in_car = Preset { pre_delay: 0.006, reflections_db: -8.3, reverb_db: -95., decay: 1.5, damping: 0.73, bass_db: 0., frequency: 2700., treble_db: -13. };
        r.set(Some(in_car));
        let e = envelope(&mut r, 0.5, |i| if i == 0 { 1. } else { 0. });
        assert!(e[..3].iter().sum::<f32>() > 1e-4);
        assert!(e[10..].iter().all(|&v| v < 1e-12), "{:?}", &e[10..14]);
    }
    #[test]
    fn the_last_box_entered_wins_and_leaving_keeps_it() {
        let boxed = |x: f32, preset: &str| Zone {
            transform: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, 0., 0., 1.],
            size: [10., 10., 10.],
            preset: preset.into(),
        };
        let zones = [boxed(0., "Tunnel"), boxed(8., "Forest")];
        let mut t = Tracker::new(&zones);
        assert_eq!(t.update(&zones, [-50., 0., 0.]), DEFAULT);
        assert_eq!(t.update(&zones, [-6., 0., 0.]), "Tunnel"); // the sphere touches the edge
        assert_eq!(t.update(&zones, [4., 0., 0.]), "Forest"); // entered the second, still in the first
        assert_eq!(t.update(&zones, [0., 0., 0.]), "Forest"); // nothing new entered
        assert_eq!(t.update(&zones, [100., 0., 0.]), "Forest"); // left both
        assert_eq!(effective("Forest", crate::audio_mix::Camera::Internal), IN_CAR);
        assert_eq!(effective("Forest", crate::audio_mix::Camera::Chase), "Forest");
        t.reset();
        assert_eq!(t.update(&zones, [100., 0., 0.]), DEFAULT);
    }
    #[test]
    fn a_rotated_box() {
        // 90° about Y: the box's x extent lies along world z.
        let zone = Zone {
            transform: [0., 0., -1., 0., 0., 1., 0., 0., 1., 0., 0., 0., 0., 0., 0., 1.],
            size: [40., 4., 4.],
            preset: "Tunnel".into(),
        };
        assert!(zone.touches([0., 0., 19.], 0.1));
        assert!(!zone.touches([19., 0., 0.], 0.1));
    }
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn shipped_presets_and_zones() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let presets = Presets::load(&root).unwrap();
        for name in [DEFAULT, IN_CAR, "Tunnel", "VShapedValley", "Forest", "OpenPlane"] {
            assert!(presets.get(name).is_some(), "{name}");
        }
        assert_eq!(presets.get("tunnel").unwrap().decay, 2.6);
        let mut total = 0;
        for track in std::fs::read_dir(root.join("tracks")).unwrap().flatten() {
            for t in std::fs::read_dir(track.path()).into_iter().flatten().flatten() {
                let folder = t.path().strip_prefix(&root).unwrap().to_path_buf();
                let zones = zones(&root, folder.to_str().unwrap()).unwrap();
                for z in &zones {
                    assert!(presets.get(&z.preset).is_some(), "{} {}", folder.display(), z.preset);
                }
                println!("reverb_zones version=1 track={} zones={}", folder.display(), zones.len());
                total += zones.len();
            }
        }
        assert_eq!(total, 293);
    }
}
