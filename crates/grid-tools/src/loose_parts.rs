//! Loose-part impact zones and the wheel detachment rule of the original
//! parts object (docs/MECHANICAL_DAMAGE.md section 5, VISUAL_DAMAGE_PARTS_RESEARCH.md).
//!
//! - 98B430 (the loose-part user 9A7670 of every solved body contact): adds a
//!   notification's impact to the zone accumulators +7F0..+830 by car-local cell;
//! - 9EC9B0 (once per tick): compares the tick's zones with the NED PARTS
//!   levels. Its wheel rule sets car bytes +22E4..+22E7 when a wheel zone
//!   (+824..+830, wheel records RL, RR, FL, FR) exceeds
//!   `m_wheel_detach_level` × mass × `m_overall_speed_required_scalar`.
//!
//! The wheel flags change driving and are simulation state. The body-part
//! rules (`decide`, `Parts`) are simulation state too since F565: a detached
//! part becomes a body of the world (`loose_panel`); grid-app `damage_parts`
//! draws the states. A loose part is a body on a joint (`loose_hinge`).
use grid_math::SimMath;
use crate::car::Car;
use grid_formats::{binxml, car_collision};
use std::path::Path;

/// Zone accumulators of the original parts object (+7F0..+830).
pub const LEFT_SIDE: usize = 0; // +7F0
pub const RIGHT_SIDE: usize = 1; // +7F4
pub const BONNET: usize = 2; // +7F8
pub const FRONT_RIGHT: usize = 3; // +7FC
pub const FRONT_LEFT: usize = 4; // +800
pub const REAR_LEFT_WING: usize = 5; // +804
pub const REAR_RIGHT_WING: usize = 6; // +808
pub const ROOF: usize = 7; // +80C
pub const REAR: usize = 8; // +810
pub const BOOT: usize = 9; // +814
pub const EXHAUST: usize = 10; // +818
pub const REAR_RIGHT: usize = 11; // +81C
pub const REAR_LEFT: usize = 12; // +820
/// Wheel zones +824..+830 in wheel record order (RL, RR, FL, FR).
pub const WHEELS: usize = 13;
pub const ZONES: usize = 17;
/// Window ids 0x4E..0x53 in the original order, with their NED crack-only flag.
pub const WINDOWS: [(&str, &str); 6] = [
    ("window_b", "rearWindow"),
    ("window_bl", "rearLeftWindow"),
    ("window_br", "rearRightWindow"),
    ("window_f", "frontWindow"),
    ("window_fl", "frontLeftWindow"),
    ("window_fr", "frontRightWindow"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub enum Glass {
    #[default]
    Intact,
    Cracked,
    Smashed,
}

/// Window anchors [I]: four corners of the glass box across its long
/// horizontal axis, plus the centre (the original builds six anchors from the
/// window node's bounds in 9A4A20).
pub fn glass_anchors(min: [f32; 3], max: [f32; 3]) -> [[f32; 3]; 5] {
    let long_x = (max[0] - min[0]).abs() >= (max[2] - min[2]).abs();
    let swap = |a: [f32; 3], b: [f32; 3]| if long_x { [b[0], a[1], a[2]] } else { [a[0], a[1], b[2]] };
    [min, swap(min, max), max, swap(max, min), std::array::from_fn(|k| (min[k] + max[k]) * 0.5)]
}

/// Original 9D12B0 per-triangle rule: compare each triangle's rest normal
/// with its deformed normal; anchors are four corners and a centre.
pub fn glass_state(rest: &[[f32; 3]; 5], moved: &[[f32; 3]; 5], c: &Config, crack_only: bool) -> Glass {
    let normal = |p: &[[f32; 3]; 5], [a, b, k]: [usize; 3]| -> Option<[f32; 3]> {
        let [u, v]: [[f32; 3]; 2] = [b, k].map(|q| std::array::from_fn(|i| p[q][i] - p[a][i]));
        let n = [u[1] * v[2] - v[1] * u[2], u[2] * v[0] - v[2] * u[0], u[0] * v[1] - v[0] * u[1]];
        let square = n.iter().map(|x| x * x).sum::<f32>();
        (square >= 1e-12).then(|| n.map(|x| x / square.sqrt()))
    };
    let mut worst = Glass::Intact;
    for t in [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]] {
        let (Some(a), Some(b)) = (normal(rest, t), normal(moved, t)) else { continue };
        let cos = (0..3).map(|i| a[i] * b[i]).sum::<f32>().abs();
        let state = if c.crack_cos <= cos {
            Glass::Intact
        } else if c.smash_cos <= cos || crack_only {
            Glass::Cracked
        } else {
            Glass::Smashed
        };
        if state > worst {
            worst = state;
        }
    }
    worst
}

/// Swing (loose) and detach rule of one part group; `None` when its NED flag
/// is off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rule {
    pub swing: Option<f32>,
    pub detach: Option<f32>,
}

/// A car model's NED `PARTS`, `WINDOW` and `SIDE` values plus collision
/// extents, as stored by the original description loader 9EFB30.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub disabled: bool,
    pub scalar: f32,
    pub bonnet: Option<f32>,
    pub boot: Option<f32>,
    /// `m_canopy_front_swing_level` and `m_canopy_rear_swing_level` (+1CC0,
    /// +1CC4); no flag gates the canopies.
    pub canopy_swing: [f32; 2],
    /// `m_canopy_fl`, `_fr`, `_bl`, `_br`, `_b` (+1CC8..+1CD8): detach levels.
    pub canopies: [f32; 5],
    /// Boot hinge limit in degrees after the loader's clamp to 5.
    pub boot_max_angle: f32,
    /// `m_boot_is_counterweighted` (+1C31), set for every car of the game.
    pub boot_counterweighted: bool,
    pub exhaust: Rule,
    pub exhaust_swing_multiple: f32,
    pub front_doors: Option<f32>,
    pub rear_doors: Option<f32>,
    pub front_wings: Rule,
    pub rear_wings: Rule,
    pub mirrors_detach: Option<f32>,
    pub front_bumper_detach: Option<f32>,
    pub rear_bumper_detach: Option<f32>,
    pub front_bumper_side: Rule,
    pub rear_bumper_side: Rule,
    /// `m_wheel_detach_level` (+1C3C); no flag gates the wheel rule.
    pub wheel_detach: f32,
    /// `m_calipers_come_off_with_wheels` (car +EDEB): a lost wheel's brake
    /// caliper becomes debris too (9FA6E0, loose_wheel::spawn_caliper).
    pub calipers_with_wheels: bool,
    pub crack_cos: f32,
    pub smash_cos: f32,
    pub smash_light: f32,
    pub crack_only: [bool; 6],
    /// SIDE strong points: zone front/rear limits (car +EE2C/+EE30).
    pub front: f32,
    pub rear: f32,
    /// Collision max X and max Y (description m_cs_left_x / m_cs_roof_y).
    pub half_width: f32,
    pub roof: f32,
    /// (child, parent) nodes: a child has its parent's pose, swing and loss
    /// (9D6340 hangs its scene node under the parent's, 9A4470).
    pub parents: Vec<(&'static str, &'static str)>,
    /// The parts whose loss takes the left and right mirror off
    /// (`m_attach_wing_mirror_l`/`_r`, +1BDC/+1BE0, 9DC270).
    pub mirror_holders: [Option<&'static str>; 2],
}

/// The part of a parent code (table 0xE4FCF4); 0 is no parent.
fn holder(code: Option<f32>) -> Option<&'static str> {
    const PARTS: [&str; 21] = [
        "boot", "bumper_fm", "bumper_bm", "bonnet", "spoiler_b", "canopy_bl", "canopy_br", "canopy_fl",
        "canopy_fr", "canopy_b", "wing_fl", "wing_fr", "wing_bl", "wing_br", "bumper_fl", "bumper_fr",
        "bumper_bl", "bumper_br", "engine", "door_fl", "door_fr",
    ];
    PARTS.get((code? as usize).checked_sub(1)?).copied()
}

/// 9D6340's (child, parent) list for the car's PARTS values.
fn parents(value: &dyn Fn(&str) -> Option<f32>) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![("window_fl", "door_fl"), ("window_fr", "door_fr")];
    if value("m_wing_mirror_move_with_door").unwrap_or(1.) > 0.5 {
        out.extend([("wing_mirror_l", "door_fl"), ("wing_mirror_r", "door_fr")]);
    }
    // The older flags name the boot and win over the codes.
    let with_boot = |flag: &str, code: &str| match value(flag) {
        Some(on) if on > 0.5 => Some("boot"),
        _ => holder(value(code)),
    };
    let one: [(&[&'static str], Option<&'static str>); 12] = [
        (&["spoiler_b"], with_boot("m_spoiler_moves_with_boot", "m_heirarchy_spoiler")),
        (&["spoiler_b_2"], with_boot("m_spoiler_2_moves_with_boot", "m_heirarchy_spoiler2")),
        (&["window_b"], with_boot("m_rear_window_moves_with_boot", "m_heirarchy_rear_window")),
        (&["exhaust"], holder(value("m_heirarchy_exhaust"))),
        (&["exhaust_b"], holder(value("m_heirarchy_exhaust_b"))),
        (&["exhaust_bl"], holder(value("m_heirarchy_exhaust_bl"))),
        (&["exhaust_br"], holder(value("m_heirarchy_exhaust_br"))),
        (&["bumper_fl", "bumper_fm", "bumper_fr"], holder(value("m_heirarchy_bumper_fm"))),
        (&["mud_flap_fl"], holder(value("m_front_mudflap_parent"))),
        (&["mud_flap_bl"], holder(value("m_rear_mudflap_parent"))),
        (&["mud_flap_fr"], holder(value("m_front_right_mudflap_parent"))),
        (&["mud_flap_br"], holder(value("m_rear_right_mudflap_parent"))),
    ];
    for (children, parent) in one {
        out.extend(parent.into_iter().flat_map(|p| children.iter().map(move |c| (*c, p))));
    }
    // The light clusters: front ones a pod and its glass (0x6B..0x76), rear
    // ones the plain, brake, reverse and combined pairs (0x77..0x9E).
    macro_rules! front {
        ($at:literal) => {[
            ("", &[concat!("light_pod_", $at), concat!("light_glass_", $at)][..]),
            ("_2", &[concat!("light_2_pod_", $at), concat!("light_2_glass_", $at)][..]),
            ("_3", &[concat!("light_3_pod_", $at), concat!("light_3_glass_", $at)][..]),
        ]};
    }
    macro_rules! rear {
        ($set:literal, $at:literal) => {&[
            concat!($set, "pod_", $at), concat!($set, "glass_", $at),
            concat!($set, "brake_pod_", $at), concat!($set, "brake_glass_", $at),
            concat!($set, "rev_pod_", $at), concat!($set, "rev_glass_", $at),
            concat!($set, "combi_pod_", $at), concat!($set, "combi_glass_", $at),
        ][..]};
    }
    let clusters = [
        ("fl", front!("fl")),
        ("fr", front!("fr")),
        ("bl", [("", rear!("light_", "bl")), ("_2", rear!("light_2_", "bl")), ("_3", rear!("light_3_", "bl"))]),
        ("br", [("", rear!("light_", "br")), ("_2", rear!("light_2_", "br")), ("_3", rear!("light_3_", "br"))]),
    ];
    for (at, sets) in clusters {
        for (set, children) in sets {
            let parent = holder(value(&format!("m_attach_light_pod_{at}{set}")));
            out.extend(parent.into_iter().flat_map(|p| children.iter().map(move |c| (*c, p))));
        }
    }
    out
}

impl Config {
    pub fn read(root: &Path, model: &Car) -> Result<Self, String> {
        let bytes = grid_formats::game_fs::read(root.join(model.file(".ned"))).map_err(|e| e.to_string())?;
        let doc = binxml::read(&bytes).map_err(|e| format!("{e:?}"))?;
        Self::from_ned(&doc)
    }

    pub fn from_ned(doc: &binxml::Document<'_>) -> Result<Self, String> {
        let bounds = car_collision::read(doc)
            .map_err(|e| format!("{e:?}"))?
            .bounds;
        let element = |name: &str| doc.elements.iter().find(|e| e.name == name);
        let value = |e: &str, key: &str| -> Option<f32> {
            element(e)?
                .attributes
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| v.trim().parse().ok())
        };
        // The loader zero-fills the description, then stores present values;
        // flags are values above 0.5.
        let parts = |key: &str| value("PARTS", key).unwrap_or(0.);
        let flag = |key: &str| parts(key) > 0.5;
        let level = |on: &str, key: &str| flag(on).then(|| parts(key));
        let rule = |swing: &str, swing_level: &str, detach: &str, detach_level: &str| Rule {
            swing: level(swing, swing_level),
            detach: level(detach, detach_level),
        };
        Ok(Self {
            disabled: parts("m_disableLooseParts") > 0.,
            scalar: value("PARTS", "m_overall_speed_required_scalar").unwrap_or(4.),
            bonnet: level("m_bonnet_swings", "m_bonnet_swing_level"),
            boot: level("m_boot_swings", "m_boot_swing_level"),
            canopy_swing: ["m_canopy_front_swing_level", "m_canopy_rear_swing_level"]
                .map(|key| value("PARTS", key).unwrap_or(9999.)),
            // The loader raises the front two to 3 at least.
            canopies: CANOPIES.map(|part| {
                let level = value("PARTS", &format!("m_{part}")).unwrap_or(36.);
                if part.starts_with("canopy_f") { level.max(3.) } else { level }
            }),
            boot_max_angle: parts("m_boot_max_angle").min(5.),
            boot_counterweighted: flag("m_boot_is_counterweighted"),
            exhaust: rule(
                "m_exhaust_swings",
                "m_exhaust_swing_level",
                "m_exhaust_detaches",
                "m_exhaust_detach_level",
            ),
            exhaust_swing_multiple: value("PARTS", "m_exhaust_swing_multiple").unwrap_or(1.),
            front_doors: level("m_front_doors_swing", "m_front_doors_swing_level"),
            rear_doors: level("m_rear_doors_swing", "m_rear_doors_swing_level"),
            front_wings: rule(
                "m_front_wings_swing",
                "m_front_wings_swing_level",
                "m_front_wings_detach",
                "m_front_wings_detach_level",
            ),
            rear_wings: rule(
                "m_rear_wings_swing",
                "m_rear_wings_swing_level",
                "m_rear_wings_detach",
                "m_rear_wings_detach_level",
            ),
            mirrors_detach: level("m_wing_mirrors_detach", "m_wing_mirrors_detach_level"),
            front_bumper_detach: level("m_front_bumper_detaches", "m_front_bumper_detach_level"),
            rear_bumper_detach: level("m_rear_bumper_detaches", "m_rear_bumper_detach_level"),
            front_bumper_side: rule(
                "m_front_bumper_side_swings",
                "m_front_bumper_side_swing_level",
                "m_front_bumper_side_detaches",
                "m_front_bumper_side_detach_level",
            ),
            rear_bumper_side: rule(
                "m_rear_bumper_side_swings",
                "m_rear_bumper_side_swing_level",
                "m_rear_bumper_side_detaches",
                "m_rear_bumper_side_detach_level",
            ),
            // The loader seeds +1C3C with 2 x the bonnet detach level, then
            // reads the attribute when present.
            wheel_detach: value("PARTS", "m_wheel_detach_level")
                .unwrap_or(2. * parts("m_bonnet_detach_level")),
            calipers_with_wheels: flag("m_calipers_come_off_with_wheels"),
            // Loader defaults cos(1 deg) / cos(2 deg) when WINDOW is absent.
            crack_cos: value("WINDOW", "crackCosTheta").unwrap_or(1f32.to_radians().sim_cos()),
            smash_cos: value("WINDOW", "smashCosTheta").unwrap_or(2f32.to_radians().sim_cos()),
            smash_light: value("PARTS", "m_smashLightCluster").unwrap_or(0.1),
            crack_only: WINDOWS.map(|(_, key)| value("WINDOW", key).unwrap_or(0.) != 0.),
            front: value("SIDE", "strong_point_front").unwrap_or(0.),
            rear: value("SIDE", "strong_point_rear").unwrap_or(0.),
            half_width: bounds.max[0],
            roof: bounds.max[1],
            parents: parents(&|key| value("PARTS", key)),
            mirror_holders: ["m_attach_wing_mirror_l", "m_attach_wing_mirror_r"]
                .map(|key| holder(value("PARTS", key))),
        })
    }

    /// The nearest of `part` and its parents that `changed` accepts.
    pub fn carrier<'a>(&self, part: &'a str, changed: impl Fn(&str) -> bool) -> Option<&'a str> {
        let mut at = part;
        for _ in 0..=self.parents.len() {
            if changed(at) {
                return Some(at);
            }
            at = self.parents.iter().find(|(child, _)| *child == at)?.1;
        }
        None
    }
}

/// Original 98B430: add one notification's impact `m` to the zone
/// accumulators. `p` and `n` are the contact point minus the car offset
/// (+1630) and the normal, both in the car frame; `inverted` is the car's up
/// axis pointing below the horizon (pose row 1 Y below zero).
pub fn classify(
    config: &Config,
    p: [f32; 3],
    n: [f32; 3],
    m: f32,
    inverted: bool,
    zones: &mut [f32; ZONES],
) {
    // Roof hits count only on an inverted car.
    if config.roof - 0.4 < p[1] && n[1] < -std::f32::consts::FRAC_1_SQRT_2 && inverted {
        zones[ROOF] += -n[1] * m;
    }
    let mut lateral = 1;
    if config.half_width * 0.5 < p[0] {
        lateral = 2; // left (+X)
    }
    if p[0] < config.half_width * -0.5 {
        lateral = 0; // right
    }
    let mut longitudinal = 1;
    if p[2] > config.front {
        longitudinal = 2;
    }
    if p[2] < config.rear {
        longitudinal = 0;
    }
    let [rl, rr, fl, fr] = [WHEELS, WHEELS + 1, WHEELS + 2, WHEELS + 3];
    match (longitudinal, lateral) {
        (0, _) => {
            for z in [REAR, BOOT, EXHAUST] {
                zones[z] += m;
            }
            match lateral {
                0 => {
                    zones[REAR_RIGHT] += m;
                    zones[REAR_RIGHT_WING] += m;
                    zones[rl] += m * 0.2;
                    zones[rr] += m;
                }
                1 => {
                    zones[rl] += m;
                    zones[rr] += m;
                }
                _ => {
                    zones[REAR_LEFT_WING] += m;
                    zones[REAR_LEFT] += m;
                    zones[rl] += m;
                    zones[rr] += m * 0.2;
                }
            }
        }
        (1, 0) => {
            if n[0] > 0. {
                zones[RIGHT_SIDE] += (n[0] * m).abs();
                zones[rr] += m * 0.5;
                zones[fr] += m * 0.5;
            }
        }
        (1, 2) => {
            if n[0] < 0. {
                zones[LEFT_SIDE] += (n[0] * m).abs();
            }
            zones[rl] += m * 0.5;
            zones[fl] += m * 0.5;
        }
        (1, _) => {}
        (_, 0) => {
            zones[FRONT_RIGHT] += m;
            zones[fl] += m * 0.2;
            zones[fr] += m;
            if n[2] < 0. {
                zones[BONNET] += -n[2] * m;
            }
        }
        (_, 1) => {
            if n[2] < 0. {
                zones[BONNET] += -n[2] * m;
            }
            zones[fl] += m;
            zones[fr] += m;
        }
        _ => {
            zones[FRONT_LEFT] += m;
            zones[fl] += m;
            zones[fr] += m * 0.2;
            if n[2] < 0. {
                zones[BONNET] += -n[2] * m;
            }
        }
    }
}

/// Car frame of one tick from the physical pose (rows 0..2 the basis, row 3
/// the position) and the car offset +1630.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub pose: [f32; 16],
    pub offset: [f32; 3],
}

impl Frame {
    fn local(&self, v: [f32; 3], point: bool) -> [f32; 3] {
        let t = if point {
            std::array::from_fn(|j| v[j] - self.pose[12 + j])
        } else {
            v
        };
        std::array::from_fn(|i| {
            let row = &self.pose[i * 4..i * 4 + 3];
            row[0] * t[0] + row[1] * t[1] + row[2] * t[2]
        })
    }
    /// 98B430 for one world-space notification.
    pub fn classify(
        &self,
        config: &Config,
        impact: &crate::body_impacts::Impact,
        zones: &mut [f32; ZONES],
    ) {
        let p = self.local(impact.point, true);
        let p = std::array::from_fn(|j| p[j] - self.offset[j]);
        let n = self.local(impact.normal, false);
        classify(config, p, n, impact.impact, self.pose[5] < 0., zones);
    }
}

/// The wheel rule of 9EC9B0 for one tick's zones: the wheels whose flag is
/// newly set. S = mass × scalar is stored as f32 before the comparison
/// `level × S < zone`. `m_disableLooseParts` skips every rule (9EC9B0 jumps
/// to the zone reset); parts +7BF1 is set only by game-mode code and stays 0.
pub fn wheels_to_detach(
    config: &Config,
    zones: &[f32; ZONES],
    mass: f32,
    detached: [bool; 4],
) -> [bool; 4] {
    if config.disabled {
        return [false; 4];
    }
    let s = mass * config.scalar;
    std::array::from_fn(|i| !detached[i] && config.wheel_detach * s < zones[WHEELS + i])
}

// Body-part rules of 9EC9B0 (VISUAL_DAMAGE_PARTS_RESEARCH.md "Decisions"), moved
// from grid-app: a detached part becomes a body of the world (loose_panel).

/// Exhaust part ids 31, 34, 101, 102 of the original exhaust list.
pub const EXHAUSTS: [&str; 4] = ["exhaust", "exhaust_b", "exhaust_bl", "exhaust_br"];

/// Body parts the 9EC9B0 rules move (part names without the LOD prefix).
/// Replays store the place in this list: add new parts at the end.
pub const PARTS: [&str; 29] = [
    "bonnet",
    "boot",
    "bumper_bl",
    "bumper_br",
    "bumper_bm",
    "bumper_fl",
    "bumper_fr",
    "bumper_fm",
    "door_bl",
    "door_br",
    "door_fl",
    "door_fr",
    "exhaust",
    "exhaust_b",
    "exhaust_bl",
    "exhaust_br",
    "wing_bl",
    "wing_br",
    "wing_fl",
    "wing_fr",
    "wing_mirror_l",
    "wing_mirror_r",
    "wiper_fl",
    "wiper_fr",
    "canopy_fl",
    "canopy_fr",
    "canopy_bl",
    "canopy_br",
    "canopy_b",
];

/// Parts 0x60..0x64, in the order of [`Config::canopies`]: the front two
/// answer to the bonnet's zone, the others to the boot's.
pub const CANOPIES: [&str; 5] = ["canopy_fl", "canopy_fr", "canopy_bl", "canopy_br", "canopy_b"];

/// Parts 0x5C and 0x5F. A car's single `wiper_f` has no part id.
const WIPERS: [&str; 2] = ["wiper_fl", "wiper_fr"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Attached,
    Loose,
    Detached,
}

/// One requested state change with the zone value and threshold that caused it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub part: &'static str,
    pub state: State,
    pub zone: f32,
    pub threshold: f32,
}

/// Decisions of one tick so far, over the car's states before the tick.
struct Decisions<'a> {
    out: Vec<Change>,
    state: &'a dyn Fn(&str) -> Option<State>,
}
impl Decisions<'_> {
    fn current(&self, part: &str) -> Option<State> {
        self.out
            .iter()
            .rev()
            .find(|x| x.part == part)
            .map(|x| x.state)
            .or_else(|| (self.state)(part))
    }
    /// FUN_009a7cb0: absent parts read as state 0.
    fn attached(&self, part: &str) -> bool {
        self.current(part).is_none_or(|s| s == State::Attached)
    }
    fn not_detached(&self, part: &str) -> bool {
        self.current(part).is_some_and(|s| s != State::Detached)
    }
    fn push(&mut self, part: &'static str, state: State, zone: f32, threshold: f32) {
        if self
            .current(part)
            .is_some_and(|s| s != state && s != State::Detached)
        {
            self.out.push(Change {
                part,
                state,
                zone,
                threshold,
            });
        }
    }
    /// Wing-style rule: detach above level x S, else swing above level x mass.
    fn wing(&mut self, rule: Rule, s: f32, scalar: f32, mass: f32, part: &'static str, zone: f32) {
        if let Some(level) = rule.detach
            && level * s < zone
        {
            self.push(part, State::Detached, zone, level * s);
        } else if let Some(level) = rule.swing
            && level * s < scalar * zone
            && self.not_detached(part)
        {
            self.push(part, State::Loose, zone, level * mass);
        }
    }
    /// Bumper corner rule: as `wing`, without the detached-state guard.
    fn corner(
        &mut self,
        rule: Rule,
        s: f32,
        scalar: f32,
        mass: f32,
        part: &'static str,
        zone: f32,
    ) {
        if let Some(level) = rule.detach
            && level * s < zone
        {
            self.push(part, State::Detached, zone, level * s);
        } else if let Some(level) = rule.swing
            && level * s < scalar * zone
        {
            self.push(part, State::Loose, zone, level * mass);
        }
    }
}

/// Original 9EC9B0 decisions for one tick. `state` reports a part's current
/// state, or `None` when the car model has no such part.
pub fn decide(
    c: &Config,
    zones: &[f32; ZONES],
    totals: &[f32; ZONES],
    mass: f32,
    state: &dyn Fn(&str) -> Option<State>,
) -> Vec<Change> {
    let mut d = Decisions {
        out: Vec::new(),
        state,
    };
    let s = mass * c.scalar;
    let roof_doors = zones[ROOF] > 0. && s * 0.25 < zones[ROOF] && c.front_doors.is_some();
    if let Some(level) = c.bonnet
        && level * s < zones[BONNET]
        && d.not_detached("bonnet")
    {
        d.push("bonnet", State::Loose, zones[BONNET], level * s);
    }
    for (parts, levels, swing, zone) in [
        (&CANOPIES[..2], &c.canopies[..2], c.canopy_swing[0], BONNET),
        (&CANOPIES[2..], &c.canopies[2..], c.canopy_swing[1], BOOT),
    ] {
        for (part, level) in parts.iter().zip(levels) {
            if level * s < zones[zone] && level * s * 2.4 < totals[zone] {
                d.push(part, State::Detached, zones[zone], level * s);
            }
        }
        for part in parts {
            if swing * s < zones[zone] && d.not_detached(part) {
                d.push(part, State::Loose, zones[zone], swing * s);
            }
        }
    }
    if let Some(level) = c.boot
        && level * s < zones[BOOT]
        && level * s * 2.5 < totals[BOOT]
        && d.not_detached("boot")
    {
        d.push("boot", State::Loose, zones[BOOT], level * s);
    }
    for part in EXHAUSTS {
        let zone = zones[EXHAUST];
        if let Some(level) = c.exhaust.detach
            && level * s < zone
        {
            d.push(part, State::Detached, zone, level * s);
        } else if let Some(level) = c.exhaust.swing
            && level * s < zone
            && d.not_detached(part)
        {
            // The original also requires car +1554 to be zero [I].
            d.push(part, State::Loose, zone, level * s);
        }
    }
    if let Some(level) = c.front_doors {
        for (part, zone) in [("door_fr", RIGHT_SIDE), ("door_fl", LEFT_SIDE)] {
            if (level * s < c.scalar * zones[zone] || roof_doors) && d.not_detached(part) {
                d.push(part, State::Loose, zones[zone], level * mass);
            }
        }
    }
    d.wing(
        c.rear_wings,
        s,
        c.scalar,
        mass,
        "wing_br",
        zones[REAR_RIGHT_WING],
    );
    d.wing(
        c.rear_wings,
        s,
        c.scalar,
        mass,
        "wing_bl",
        zones[REAR_LEFT_WING],
    );
    d.wing(
        c.front_wings,
        s,
        c.scalar,
        mass,
        "wing_fr",
        zones[FRONT_RIGHT],
    );
    d.wing(
        c.front_wings,
        s,
        c.scalar,
        mass,
        "wing_fl",
        zones[FRONT_LEFT],
    );
    if let Some(level) = c.mirrors_detach {
        for (part, zone) in [
            ("wing_mirror_r", FRONT_RIGHT),
            ("wing_mirror_l", FRONT_LEFT),
        ] {
            if level * s < zones[zone] {
                d.push(part, State::Detached, zones[zone], level * s);
            }
        }
    }
    if let Some(level) = c.rear_doors {
        for (part, zone) in [("door_br", RIGHT_SIDE), ("door_bl", LEFT_SIDE)] {
            if level * s < zones[zone] && d.not_detached(part) {
                d.push(part, State::Loose, zones[zone], level * s);
            }
        }
    }
    let corners = zones[FRONT_LEFT] + zones[FRONT_RIGHT];
    if let Some(level) = c.front_bumper_detach
        && level * s < corners
        && state("bumper_fm").is_some()
    {
        for part in ["bumper_fl", "bumper_fr", "bumper_fm"] {
            d.push(part, State::Detached, corners, level * s);
        }
    }
    if d.attached("bumper_fm") {
        d.corner(
            c.front_bumper_side,
            s,
            c.scalar,
            mass,
            "bumper_fr",
            zones[FRONT_RIGHT],
        );
    }
    if d.attached("bumper_fm") {
        d.corner(
            c.front_bumper_side,
            s,
            c.scalar,
            mass,
            "bumper_fl",
            zones[FRONT_LEFT],
        );
    }
    if let Some(level) = c.rear_bumper_detach {
        let zone = zones[REAR];
        if level * s < zone {
            if d.current("bumper_bm") != Some(State::Detached) {
                for part in ["bumper_bl", "bumper_br", "bumper_bm"] {
                    d.push(part, State::Detached, zone, level * s);
                }
            }
        } else if level * s * 0.6 < zone
            && d.attached("bumper_bm")
            && (d.attached("bumper_bl") || d.attached("bumper_br"))
        {
            d.push("bumper_bm", State::Loose, zone, level * s * 0.6);
        }
    }
    if d.attached("bumper_bm") {
        d.corner(
            c.rear_bumper_side,
            s,
            c.scalar,
            mass,
            "bumper_br",
            zones[REAR_RIGHT],
        );
    }
    if d.attached("bumper_bm") {
        d.corner(
            c.rear_bumper_side,
            s,
            c.scalar,
            mass,
            "bumper_bl",
            zones[REAR_LEFT],
        );
    }
    d.out
}

/// One car's parts object: zone totals (+7F0.. accumulated), the state of
/// each part the car model has (absent parts are not listed), the changes of
/// the last tick and the detached parts still waiting for their body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub totals: [f32; ZONES],
    pub states: std::collections::BTreeMap<&'static str, State>,
    pub changes: Vec<Change>,
    pub pending: Vec<&'static str>,
    /// Newly loose parts still waiting for their body and joint.
    pub pending_loose: Vec<&'static str>,
    /// The middle rear bumper hangs from its left end (parts +7BF0).
    pub bumper_left: bool,
    /// Doors that fell shut this tick, whose body and joint go away.
    pub pending_shut: Vec<&'static str>,
    /// Seconds each loose part has been held above its speed (record +0x254);
    /// for a door the seconds since it came loose (part record +0x5C).
    pub loose_time: std::collections::BTreeMap<&'static str, f32>,
}

/// 9FF4F0's timer: a loose middle rear bumper comes off after this long above
/// 32 m/s, a loose mirror above 5 m/s; no other part does.
pub const LOOSE_SECONDS: f32 = 5.;
fn loose_speed(part: &str, lid: bool) -> Option<f32> {
    match part {
        "bumper_bm" => Some(32.),
        // AUTHORED (owner's decision of 24 December 2026, row 656): a bonnet
        // the headwind lifts (`loose_hinge::faces_wind`) tears off as the
        // middle rear bumper does.
        "bonnet" if lid => Some(32.),
        "wing_mirror_l" | "wing_mirror_r" => Some(5.),
        _ => None,
    }
}

/// 9FF4F0: a door loose for at least this long latches once it is `shut`.
pub const LATCH_SECONDS: f32 = 3.;
/// Cosine of its x and z axes against the closed door's (2.5 degrees).
pub const SHUT: f32 = 0.999_048_23;

impl Parts {
    /// The parts of a car model, all attached.
    pub fn new(present: impl IntoIterator<Item = &'static str>) -> Self {
        Self {
            states: present.into_iter().map(|p| (p, State::Attached)).collect(),
            ..Default::default()
        }
    }

    /// The state of `part`, `None` when the model has no such part.
    pub fn state(&self, part: &str) -> Option<State> {
        self.states.get(part).copied()
    }

    /// Diagnostics: `part` changes to `to` as a hit would do it. False when
    /// the car has no such part or it is not in an earlier state.
    pub fn force(&mut self, part: &str, to: State) -> bool {
        let Some((&part, state)) = self.states.iter_mut().find(|(p, _)| **p == part) else {
            return false;
        };
        if *state == to || *state == State::Detached || to == State::Attached {
            return false;
        }
        *state = to;
        match to {
            State::Detached => self.pending.push(part),
            State::Loose => self.pending_loose.push(part),
            State::Attached => {}
        }
        self.changes.push(Change { part, state: to, zone: 0., threshold: 0. });
        true
    }

    /// The car leaves the road (9D7C70): every hanging part is attached again
    /// and its body and joint go. Parts that came off stay where they lie.
    pub fn attach_hanging(&mut self) {
        self.pending_loose.clear();
        self.changes.clear();
        for (&part, state) in self.states.iter_mut().filter(|(_, s)| **s == State::Loose) {
            *state = State::Attached;
            self.loose_time.remove(part);
            self.pending_shut.push(part);
        }
    }

    /// A hanging part is attached again and its body and joint go.
    pub(crate) fn close(&mut self, part: &'static str) -> bool {
        let Some(state) = self.states.get_mut(part).filter(|s| **s == State::Loose) else {
            return false;
        };
        *state = State::Attached;
        self.loose_time.remove(part);
        self.pending_loose.retain(|p| *p != part);
        self.pending_shut.push(part);
        self.changes.push(Change { part, state: State::Attached, zone: 0., threshold: 0. });
        true
    }

    /// 9EC9B0's body-part rules for one tick's zones: add them to the totals,
    /// decide, and apply the changes (a detached part never changes again).
    /// Newly detached parts are queued in `pending`.
    pub fn step(&mut self, config: &Config, zones: &[f32; ZONES], mass: f32) {
        self.changes.clear();
        for (total, zone) in self.totals.iter_mut().zip(zones) {
            *total += zone;
        }
        if config.disabled || !mass.is_finite() || mass <= 0. {
            return;
        }
        let states = &self.states;
        let changes = decide(config, zones, &self.totals, mass, &|p| {
            states.get(p).copied()
        });
        for change in changes {
            let Some(state) = self.states.get_mut(change.part) else {
                continue;
            };
            if *state == State::Detached || *state == change.state {
                continue;
            }
            *state = change.state;
            match change.state {
                State::Detached => self.pending.push(change.part),
                State::Loose => self.pending_loose.push(change.part),
                State::Attached => {}
            }
            let bumper = change.part == "bumper_bm" && change.state == State::Loose;
            self.changes.push(change);
            if bumper {
                self.hang_bumper(zones);
            }
            self.detach_mirrors(config);
        }
    }

    /// 9DB0E0 for a middle rear bumper coming loose: it hangs from one end
    /// and the corner at the other end comes off. The left end when a corner
    /// is no longer attached, else at random; the port takes the random bit
    /// from the tick's zones, so a replay repeats it.
    fn hang_bumper(&mut self, zones: &[f32; ZONES]) {
        let attached = |p: &str| self.state(p).is_none_or(|s| s == State::Attached);
        let random = zones.iter().fold(0u32, |h, z| h ^ z.to_bits()).count_ones() % 2 == 1;
        self.bumper_left = !attached("bumper_bl") || !attached("bumper_br") || random;
        let corner = if self.bumper_left { "bumper_br" } else { "bumper_bl" };
        self.detach(corner, 0., 0.);
    }

    /// 9DC270: a mirror comes off, as its own piece, with the part it is
    /// attached to.
    fn detach_mirrors(&mut self, config: &Config) {
        for (mirror, holder) in ["wing_mirror_l", "wing_mirror_r"].into_iter().zip(config.mirror_holders) {
            if holder.is_some_and(|h| self.state(h) == Some(State::Detached)) {
                self.detach(mirror, 0., 0.);
            }
        }
    }

    /// Whether the car still has a wiper on.
    pub fn has_wipers(&self) -> bool {
        WIPERS.iter().any(|w| self.state(w).is_some_and(|s| s != State::Detached))
    }

    /// 9FF4F0 with car +C8A0 set: a smashed windscreen takes the wipers off.
    pub fn detach_wipers(&mut self) {
        for wiper in WIPERS {
            self.detach(wiper, 0., 0.);
        }
    }

    /// Detach `part` now if the car has it and it is still on.
    fn detach(&mut self, part: &'static str, value: f32, threshold: f32) {
        let Some(state) = self.states.get_mut(part).filter(|s| **s != State::Detached) else {
            return;
        };
        *state = State::Detached;
        self.pending_loose.retain(|p| *p != part);
        self.pending.push(part);
        self.changes.push(Change { part, state: State::Detached, zone: value, threshold });
    }

    /// 9FF4F0's pass over the loose parts after the decisions: the speed timer
    /// (`speed` is car +0x1648), the parts whose joint `broken` names, and the
    /// doors that swung `shut`, which are attached again. `lid`: the headwind
    /// lifts the bonnet.
    #[allow(clippy::too_many_arguments)]
    pub fn step_loose(
        &mut self,
        config: &Config,
        dt: f32,
        speed: f32,
        lid: bool,
        broken: &[&'static str],
        shut: &[&'static str],
    ) {
        let loose: Vec<&'static str> =
            (self.states.iter()).filter(|(_, s)| **s == State::Loose).map(|(p, _)| *p).collect();
        for part in loose {
            let door = part.starts_with("door_");
            let time = match loose_speed(part, lid) {
                limit if door || limit.is_some_and(|limit| speed > limit) => {
                    let time = self.loose_time.entry(part).or_default();
                    *time += dt;
                    *time
                }
                _ => {
                    self.loose_time.remove(part);
                    0.
                }
            };
            if !door && LOOSE_SECONDS < time {
                self.loose_time.remove(part);
                self.detach(part, time, LOOSE_SECONDS);
            } else if broken.contains(&part) {
                self.loose_time.remove(part);
                self.detach(part, 0., 0.);
            } else if door && time >= LATCH_SECONDS && shut.contains(&part) {
                self.loose_time.remove(part);
                self.states.insert(part, State::Attached);
                self.pending_shut.push(part);
                self.changes.push(Change { part, state: State::Attached, zone: time, threshold: LATCH_SECONDS });
            }
        }
        self.detach_mirrors(config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn config() -> Config {
        Config {
            disabled: false,
            scalar: 4.,
            bonnet: Some(3.),
            boot: Some(2.5),
            canopy_swing: [9999.; 2],
            canopies: [36.; 5],
            boot_max_angle: 5.,
            boot_counterweighted: true,
            exhaust: Rule::default(),
            exhaust_swing_multiple: 1.,
            front_doors: Some(5.),
            rear_doors: None,
            front_wings: Rule::default(),
            rear_wings: Rule::default(),
            mirrors_detach: None,
            front_bumper_detach: None,
            rear_bumper_detach: None,
            front_bumper_side: Rule::default(),
            rear_bumper_side: Rule::default(),
            wheel_detach: 6.,
            calipers_with_wheels: false,
            crack_cos: 0.999903,
            smash_cos: 0.999391,
            smash_light: 0.1,
            crack_only: [false; 6],
            front: 0.38,
            rear: -1.2,
            half_width: 0.9,
            roof: 1.4,
            parents: Vec::new(),
            mirror_holders: [None; 2],
        }
    }

    #[test]
    fn a_part_has_the_nearest_changed_parent_and_a_lost_door_takes_its_mirror() {
        let values = [
            ("m_spoiler_moves_with_boot", 1.),
            ("m_heirarchy_rear_window", 1.),
            ("m_attach_light_pod_fl", 11.),
            ("m_attach_light_pod_br_2", 14.),
            ("m_attach_light_pod_fr", 99.),
        ];
        let c = Config {
            parents: parents(&|key| values.iter().find(|v| v.0 == key).map(|v| v.1)),
            mirror_holders: [holder(Some(20.)), None],
            ..config()
        };
        let carried = |part, changed: &str| c.carrier(part, |p| p == changed).is_some();
        assert!(carried("spoiler_b", "boot") && carried("window_b", "boot") && !carried("window_b", "bonnet"));
        assert!(carried("light_glass_fl", "wing_fl") && carried("light_2_combi_glass_br", "wing_br"));
        assert!(carried("wing_mirror_l", "door_fl") && !carried("light_pod_fr", "wing_fr"));
        assert_eq!(c.carrier("wing_mirror_l", |_| true), Some("wing_mirror_l"), "its own state first");
        let mut parts = Parts::new(["door_fl", "door_fr", "wing_mirror_l", "wing_mirror_r"]);
        for door in ["door_fl", "door_fr"] {
            assert!(parts.force(door, State::Detached));
        }
        parts.step_loose(&c, 0.01, 0., false, &[], &[]);
        assert_eq!(parts.pending, ["door_fl", "door_fr", "wing_mirror_l"]);
        // Exact cycles do not hang the search.
        let ring = Config { parents: vec![("boot", "bonnet"), ("bonnet", "boot")], ..config() };
        assert_eq!(ring.carrier("boot", |_| false), None);
    }

    #[test]
    fn a_smashed_windscreen_takes_the_wipers_off_once() {
        let c = Config { crack_cos: 1f32.to_radians().sim_cos(), smash_cos: 2f32.to_radians().sim_cos(), ..config() };
        let rest = glass_anchors([-0.6, 0.8, 0.4], [0.6, 1.2, 0.9]);
        let turned = |deg: f32| {
            let (s, k) = deg.to_radians().sim_sin_cos();
            rest.map(|p| [p[0] * k - p[1] * s, p[0] * s + p[1] * k, p[2]])
        };
        assert_eq!(glass_state(&rest, &rest, &c, false), Glass::Intact);
        assert_eq!(glass_state(&rest, &turned(8.), &c, false), Glass::Smashed);
        assert_eq!(glass_state(&rest, &turned(8.), &c, true), Glass::Cracked);
        let mut parts = Parts::new(["bonnet", "wiper_fl"]);
        assert!(parts.has_wipers());
        parts.detach_wipers();
        parts.detach_wipers();
        assert_eq!(parts.pending, ["wiper_fl"]);
        assert!(!parts.has_wipers() && !Parts::new(["bonnet"]).has_wipers());
    }

    #[test]
    fn only_a_shut_door_loose_for_three_seconds_latches() {
        let mut parts = Parts::new(["door_fl", "door_fr", "bonnet"]);
        parts.states.values_mut().for_each(|s| *s = State::Loose);
        let all = ["door_fl", "door_fr", "bonnet"];
        parts.step_loose(&config(), 2.99, 90., false, &[], &all);
        assert!(parts.changes.is_empty(), "too early");
        parts.step_loose(&config(), 0.02, 90., false, &[], &["door_fl", "bonnet"]);
        assert_eq!(parts.pending_shut, ["door_fl"]);
        let states = all.map(|p| parts.state(p).unwrap());
        assert_eq!(states, [State::Attached, State::Loose, State::Loose]);
        // Coming loose again starts a new timer; the other door latches as
        // soon as it is shut.
        parts.states.insert("door_fl", State::Loose);
        parts.step_loose(&config(), 1., 0., false, &[], &all);
        assert_eq!(parts.pending_shut, ["door_fl", "door_fr"]);
        assert_eq!(parts.state("door_fl"), Some(State::Loose));
    }

    /// A canopy comes loose above its swing level and off above its own level
    /// when the hits so far add up to 2.4 times that.
    #[test]
    fn canopies_come_loose_and_off() {
        let c = Config { canopy_swing: [2., 3.], canopies: [3., 3., 4., 4., 5.], ..config() };
        let mass = 1000.;
        let states = |zone: usize, level: f32, total: f32, now: State| {
            let (mut z, mut t) = ([0.; ZONES], [0.; ZONES]);
            z[zone] = level * mass * c.scalar;
            t[zone] = total * mass * c.scalar;
            let out = decide(&c, &z, &t, mass, &|p| CANOPIES.contains(&p).then_some(now));
            CANOPIES.map(|p| out.iter().rev().find(|x| x.part == p).map(|x| x.state))
        };
        use State::{Attached, Detached, Loose};
        let (on, off) = (Some(Loose), Some(Detached));
        assert_eq!(states(BONNET, 1.9, 99., Attached), [None; 5]);
        assert_eq!(states(BONNET, 2.1, 2.1, Attached), [on, on, None, None, None]);
        assert_eq!(states(BONNET, 3.1, 7.1, Attached), [on, on, None, None, None]);
        assert_eq!(states(BONNET, 3.1, 7.3, Loose), [off, off, None, None, None]);
        assert_eq!(states(BOOT, 4.1, 9.7, Attached), [None, None, off, off, on]);
        assert_eq!(states(BOOT, 9., 99., Detached), [None; 5], "a lost one stays lost");
    }

    /// Row 656: a bonnet the headwind lifts tears off after more than 5 s in
    /// a row above 32 m/s; one hinged at the front never does.
    #[test]
    fn a_lifted_bonnet_tears_off_at_speed() {
        for lid in [true, false] {
            let mut parts = Parts::new(["bonnet"]);
            parts.states.insert("bonnet", State::Loose);
            for speed in [33., 31.9, 33.] {
                parts.step_loose(&config(), 4., speed, lid, &[], &[]);
                assert_eq!(parts.states["bonnet"], State::Loose);
            }
            parts.step_loose(&config(), 1.1, 33., lid, &[], &[]);
            assert_eq!(parts.states["bonnet"], if lid { State::Detached } else { State::Loose });
        }
    }

    #[test]
    fn a_wheel_detaches_once_above_level_times_scalar_times_mass() {
        let c = config();
        let mass = 1140.;
        let threshold = 6. * (1140. * 4.);
        assert_eq!(threshold, 27360.);
        let mut z = [0.; ZONES];
        // Equal is not above.
        z[WHEELS + 2] = threshold;
        assert_eq!(wheels_to_detach(&c, &z, mass, [false; 4]), [false; 4]);
        z[WHEELS + 2] = threshold + 1.;
        z[WHEELS + 3] = threshold * 0.2;
        assert_eq!(
            wheels_to_detach(&c, &z, mass, [false; 4]),
            [false, false, true, false]
        );
        // An already detached wheel is not set again.
        assert_eq!(
            wheels_to_detach(&c, &z, mass, [false, false, true, false]),
            [false; 4]
        );
        // m_disableLooseParts stops every rule.
        let off = Config {
            disabled: true,
            ..c
        };
        assert_eq!(wheels_to_detach(&off, &z, mass, [false; 4]), [false; 4]);
    }

    #[test]
    fn a_front_left_corner_hit_loads_the_front_left_wheel_zone() {
        let c = config();
        // Car turned 90 degrees about Y and moved; offset +1630 subtracted.
        let pose = [
            0., 0., -1., 0., //
            0., 1., 0., 0., //
            1., 0., 0., 0., //
            10., 2., 5., 1.,
        ];
        let frame = Frame {
            pose,
            offset: [0., 0.1, 0.],
        };
        // World (12, 2.6, 4.2) is local (+0.8, 0.6, +2.0), minus the offset.
        let impact = crate::body_impacts::Impact {
            point: [12., 2.6, 4.2],
            normal: [-1., 0., 0.],
            impact: 30000.,
        };
        let mut z = [0.; ZONES];
        frame.classify(&c, &impact, &mut z);
        assert_eq!(z[FRONT_LEFT], 30000.);
        assert_eq!([z[WHEELS + 2], z[WHEELS + 3]], [30000., 6000.]);
        assert_eq!(z[BONNET], 30000.);
        assert_eq!(
            wheels_to_detach(&c, &z, 1140., [false; 4]),
            [false, false, true, false]
        );
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn lacetti_and_bmw_wheels_detach_at_level_six() {
        let root = std::env::var("GRID_GAME_ROOT").unwrap();
        for stem in ["lac", "bmw"] {
            let c = Config::read(Path::new(&root), &Car::new(stem).unwrap()).unwrap();
            assert!(!c.disabled, "{stem}");
            assert_eq!((c.wheel_detach, c.scalar), (6., 4.), "{stem}");
            assert!(!c.calipers_with_wheels, "{stem}");
        }
        // +EDEB: set on df3 and je4 only (absent on fmj).
        for (stem, set) in [("df3", true), ("je4", true), ("fmj", false), ("stk", false)] {
            let c = Config::read(Path::new(&root), &Car::new(stem).unwrap()).unwrap();
            assert_eq!(c.calipers_with_wheels, set, "{stem}");
        }
    }

    fn panel_config() -> Config {
        Config {
            disabled: false,
            scalar: 4.,
            bonnet: Some(3.),
            boot: Some(2.5),
            canopy_swing: [9999.; 2],
            canopies: [36.; 5],
            boot_max_angle: 5.,
            boot_counterweighted: true,
            exhaust: Rule {
                swing: Some(5.),
                detach: Some(6.),
            },
            exhaust_swing_multiple: 1.,
            front_doors: Some(5.),
            rear_doors: None,
            front_wings: Rule {
                swing: Some(4.),
                detach: Some(4.2),
            },
            rear_wings: Rule::default(),
            mirrors_detach: Some(5.),
            front_bumper_detach: Some(2.8),
            rear_bumper_detach: Some(2.5),
            front_bumper_side: Rule {
                swing: Some(2.),
                detach: Some(2.5),
            },
            rear_bumper_side: Rule {
                swing: Some(2.5),
                detach: Some(2.5),
            },
            crack_cos: 0.999903,
            smash_cos: 0.999391,
            smash_light: 0.1,
            crack_only: [false; 6],
            front: 0.38,
            rear: -1.2,
            half_width: 0.9,
            roof: 1.4,
            wheel_detach: 6.,
            calipers_with_wheels: false,
            parents: Vec::new(),
            mirror_holders: [None; 2],
        }
    }

    #[test]
    fn decisions_use_level_times_scalar_times_mass() {
        let c = panel_config();
        let all = |_: &str| Some(State::Attached);
        let mass = 1000.;
        let mut z = [0.; ZONES];
        z[BONNET] = 3. * 4. * mass; // equal is not above the threshold
        assert!(decide(&c, &z, &z, mass, &all).is_empty());
        z[BONNET] += 1.;
        let out = decide(&c, &z, &z, mass, &all);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].part, out[0].state), ("bonnet", State::Loose));
        // Doors: level x mass against the side zone (scalar cancels).
        let mut z = [0.; ZONES];
        z[LEFT_SIDE] = 5. * mass + 1.;
        let out = decide(&c, &z, &z, mass, &all);
        assert_eq!(out.iter().map(|x| x.part).collect::<Vec<_>>(), ["door_fl"]);
        // Front corners together detach the whole front bumper, which then
        // stops the side rules.
        let mut z = [0.; ZONES];
        z[FRONT_LEFT] = 2. * 4. * mass;
        z[FRONT_RIGHT] = 2. * 4. * mass;
        let out = decide(&c, &z, &z, mass, &all);
        let parts: Vec<_> = out.iter().map(|x| (x.part, x.state)).collect();
        assert!(parts.contains(&("bumper_fm", State::Detached)));
        assert!(parts.contains(&("bumper_fl", State::Detached)));
        assert!(!parts.contains(&("bumper_fl", State::Loose)));
        // Absent parts never change.
        let none = |_: &str| None;
        assert!(decide(&c, &z, &z, mass, &none).is_empty());
        // Detached parts never swing again.
        let detached = |_: &str| Some(State::Detached);
        assert!(decide(&c, &z, &z, mass, &detached).is_empty());
    }

    #[test]
    fn boot_needs_the_accumulated_total() {
        let c = panel_config();
        let all = |_: &str| Some(State::Attached);
        let mut z = [0.; ZONES];
        z[BOOT] = 2.5 * 4. * 1000. + 1.;
        let total = z;
        assert!(
            !decide(&c, &z, &total, 1000., &all)
                .iter()
                .any(|x| x.part == "boot")
        );
        let mut total = z;
        total[BOOT] *= 3.;
        assert!(
            decide(&c, &z, &total, 1000., &all)
                .iter()
                .any(|x| x.part == "boot")
        );
    }

    #[test]
    fn parts_apply_decisions_once_and_queue_detached_parts() {
        let c = panel_config();
        let mut parts = Parts::new(["bumper_fl", "bumper_fr", "bumper_fm", "bonnet"]);
        let mass = 1000.;
        let mut z = [0.; ZONES];
        z[FRONT_LEFT] = 2. * 4. * mass;
        z[FRONT_RIGHT] = 2. * 4. * mass;
        parts.step(&c, &z, mass);
        assert_eq!(parts.pending, ["bumper_fl", "bumper_fr", "bumper_fm"]);
        assert_eq!(parts.state("bumper_fm"), Some(State::Detached));
        assert_eq!(parts.totals[FRONT_LEFT], z[FRONT_LEFT]);
        assert_eq!(parts.state("door_fl"), None);
        // A detached part changes no more; the totals keep adding up.
        parts.pending.clear();
        parts.step(&c, &z, mass);
        assert!(parts.changes.is_empty() && parts.pending.is_empty());
        assert_eq!(parts.totals[FRONT_LEFT], 2. * z[FRONT_LEFT]);
    }

    fn frame() -> Frame {
        Frame {
            pose: [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ],
            offset: [0.; 3],
        }
    }
    fn hit(point: [f32; 3], normal: [f32; 3], impact: f32) -> crate::body_impacts::Impact {
        crate::body_impacts::Impact {
            point,
            normal,
            impact,
        }
    }

    #[test]
    fn zones_follow_the_original_cells() {
        let c = panel_config();
        let mut z = [0.; ZONES];
        // Front centre pushed back: bonnet gets -nz * m, both front wheels m.
        frame().classify(&c, &hit([0., 0.5, 2.], [0., 0., -0.5], 100.), &mut z);
        assert_eq!(z[BONNET], 50.);
        assert_eq!([z[WHEELS + 2], z[WHEELS + 3]], [100., 100.]);
        // Front left (+X) corner.
        let mut z = [0.; ZONES];
        frame().classify(&c, &hit([0.8, 0.5, 2.], [-1., 0., 0.], 10.), &mut z);
        assert_eq!(z[FRONT_LEFT], 10.);
        assert_eq!([z[WHEELS + 2], z[WHEELS + 3]], [10., 2.]);
        assert_eq!(z[BONNET], 0.);
        // Middle right side pushed toward +X.
        let mut z = [0.; ZONES];
        frame().classify(&c, &hit([-0.8, 0.5, 0.], [0.5, 0., 0.], 10.), &mut z);
        assert_eq!(z[RIGHT_SIDE], 5.);
        // Middle right pushed the wrong way adds nothing at all.
        let mut z = [0.; ZONES];
        frame().classify(&c, &hit([-0.8, 0.5, 0.], [-0.5, 0., 0.], 10.), &mut z);
        assert!(z.iter().all(|v| *v == 0.));
        // Rear left adds rear, boot, exhaust, rear-left wing and corner.
        let mut z = [0.; ZONES];
        frame().classify(&c, &hit([0.8, 0.5, -2.], [0., 0., 1.], 10.), &mut z);
        for k in [REAR, BOOT, EXHAUST, REAR_LEFT_WING, REAR_LEFT] {
            assert_eq!(z[k], 10.);
        }
        assert_eq!([z[WHEELS], z[WHEELS + 1]], [10., 2.]);
        // Roof only on an inverted car.
        let mut z = [0.; ZONES];
        frame().classify(&c, &hit([0., 1.3, 0.], [0., -1., 0.], 10.), &mut z);
        assert_eq!(z[ROOF], 0.);
        // Upside down: the pose's up row points down (the hit is turned too).
        let inverted = Frame {
            pose: [
                1., 0., 0., 0., 0., -1., 0., 0., 0., 0., -1., 0., 0., 0., 0., 1.,
            ],
            offset: [0.; 3],
        };
        inverted.classify(&c, &hit([0., -1.3, 0.], [0., 1., 0.], 10.), &mut z);
        assert_eq!(z[ROOF], 10.);
    }
}
