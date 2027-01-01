//! The original's PC graphics options (FIDELITY_BACKLOG row 92,
//! docs/GRAPHICS_OPTIONS.md): the `graphicsDetail` presets of
//! `system/hardware_settings_options.xml` (ultralow..ultra) and the advanced
//! categories this port can honour.
//!
//! One shared path. The `[graphics]` settings keys hold a [`Choice`]: `detail`
//! picks a preset, which fills every option with the original's level, and a
//! per-option key overrides it. [`Choice::knobs`] turns the choice into the
//! port's switches. An option that neither a preset nor its own key sets keeps
//! the port's default, so a settings file without `[graphics]` changes nothing.
//!
//! Categories the port does not honour (mirrors, reflections, wind,
//! headlights, post, track_relections, physics, the preset's resolution and
//! gamma) are listed with their reasons in docs/GRAPHICS_OPTIONS.md.

/// The `graphicsDetail` options in the XML's order, and their labels
/// (`setting_quantifier_*`).
pub const DETAILS: [(&str, &str); 5] = [
    ("ultralow", "setting_quantifier_ultralow"),
    ("low", "setting_quantifier_low"),
    ("medium", "setting_quantifier_medium"),
    ("high", "setting_quantifier_high"),
    ("ultra", "setting_quantifier_ultra"),
];
/// The shipped default detail (`type="default"`): medium.
pub const DEFAULT_DETAIL: usize = 2;
/// Shown when the options match no preset (the original's label).
pub const CUSTOM_LABEL: &str = "graphics_option_custom";

/// An advanced option the port honours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    Multisampling,
    Shadows,
    Particles,
    Crowd,
    Cloth,
    GroundCover,
    MotionBlur,
    Skidmarks,
    VehicleDrivers,
    VehicleLod,
    Trees,
}

/// One option: its XML category, `[graphics]` key, title id, levels and the
/// level each preset gives it.
pub struct Spec {
    pub opt: Opt,
    /// The category name in hardware_settings_options.xml (read by the
    /// installed-file test).
    #[cfg_attr(not(test), allow(dead_code))]
    pub category: &'static str,
    /// The `[graphics]` settings key.
    pub key: &'static str,
    /// Language id of the Advanced Settings row title.
    pub title: &'static str,
    /// (XML option name, label id) per level, lowest first. A label that is
    /// not a language id is shown as written.
    pub levels: &'static [(&'static str, &'static str)],
    /// The level each `graphicsDetail` preset (ultralow..ultra) selects.
    pub presets: [u8; 5],
    /// The level that matches what the port does when nothing is set.
    pub port_default: u8,
}

const OFF_ON: &[(&str, &str)] = &[("off", "on_off_off"), ("on", "on_off_on")];

/// The phone's own shadows, which no level of the original names: a 256 map
/// within 25 m (`perf_test.rs`), drawn until the player chooses a level.
const NEAR_ONLY: &str = "Near only";

/// The levels the menu steps through: only those that draw something else.
/// The settings file takes every level of the original.
fn offered(opt: Opt, mobile: bool) -> &'static [u8] {
    const ALL: &[u8] = &[0, 1, 2, 3, 4];
    match opt {
        // Phones have neither multisampling nor the filter (graphics.rs).
        Opt::Multisampling if mobile => &[],
        Opt::Multisampling => &[0, 1],
        // The original's four levels differ in their particle maximum, which
        // only its debug text reads, and in collisions, which are always on
        // here (docs/GRAPHICS_OPTIONS.md).
        Opt::Particles => &[0, 3],
        // Low is ambient occlusion without a shadow map; phones draw neither.
        Opt::Shadows if mobile => &[0, 2, 3],
        _ => &ALL[..spec(opt).levels.len()],
    }
}

/// The offered level that draws the same as `level`.
fn drawn(opt: Opt, level: u8, mobile: bool) -> u8 {
    match opt {
        Opt::Multisampling if mobile => 0,
        Opt::Multisampling => level.min(1),
        Opt::Particles if level > 0 => 3,
        Opt::Shadows if mobile && level == 1 => 0,
        _ => level,
    }
}

/// The rows of the Graphics page on this device.
pub fn rows(mobile: bool) -> impl Iterator<Item = Opt> {
    SPECS.iter().map(|s| s.opt).filter(move |&opt| !offered(opt, mobile).is_empty())
}

/// What a level means where the name does not say it.
pub fn help(opt: Opt, mobile: bool) -> &'static str {
    match opt {
        Opt::Shadows if mobile => {
            "Near only: shadows within 25 metres of the camera, the least work for the phone. Medium and high reach farther and are sharper."
        }
        Opt::GroundCover => "Grass beside the track. Near the car, low draws a quarter of it and medium half.",
        _ => crate::front_end::ADVANCED_HELP,
    }
}

/// The options in the Advanced Settings screen's order [I: the original's
/// order is its menu's; this one follows the XML].
pub const SPECS: [Spec; 11] = [
    Spec {
        opt: Opt::Multisampling,
        category: "multisampling",
        key: "multisampling",
        title: "pc_gfx_title_adv_multisample",
        levels: &[
            ("off", "on_off_off"),
            ("2xmsaa", "2x MSAA"),
            ("4xmsaa", "4x MSAA"),
            ("8xmsaa", "8x MSAA"),
        ],
        presets: [1, 1, 1, 2, 2],
        port_default: 1,
    },
    Spec {
        opt: Opt::Shadows,
        category: "shadows",
        key: "shadows",
        title: "pc_gfx_title_adv_shadows",
        levels: &[
            ("off", "on_off_off"),
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
        ],
        presets: [1, 1, 2, 3, 3],
        port_default: 3,
    },
    Spec {
        opt: Opt::Particles,
        category: "particles",
        key: "particles",
        title: "pc_gfx_title_adv_particles",
        levels: &[
            ("off", "on_off_off"),
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
            ("ultra", "setting_quantifier_ultra"),
        ],
        presets: [0, 1, 2, 3, 4],
        port_default: 3,
    },
    Spec {
        opt: Opt::Crowd,
        category: "crowd",
        key: "crowd",
        title: "pc_gfx_title_adv_crowd",
        levels: OFF_ON,
        presets: [0, 0, 1, 1, 1],
        port_default: 1,
    },
    Spec {
        opt: Opt::Cloth,
        category: "cloth",
        key: "cloth",
        title: "pc_gfx_title_adv_cloth",
        levels: OFF_ON,
        presets: [0, 0, 1, 1, 1],
        port_default: 1,
    },
    Spec {
        opt: Opt::GroundCover,
        category: "groundCover",
        key: "ground_cover",
        title: "pc_gfx_title_adv_ground_cover",
        levels: &[
            ("off", "on_off_off"),
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
        ],
        presets: [1, 1, 2, 3, 3],
        port_default: 3,
    },
    Spec {
        opt: Opt::MotionBlur,
        category: "motionBlur",
        key: "motion_blur",
        title: "pc_gfx_title_adv_motion_blur",
        levels: OFF_ON,
        presets: [0, 0, 1, 1, 1],
        port_default: 1,
    },
    Spec {
        opt: Opt::Skidmarks,
        category: "skidmarks",
        key: "skidmarks",
        title: "pc_gfx_title_adv_skidmarks",
        levels: OFF_ON,
        presets: [0, 0, 1, 1, 1],
        port_default: 1,
    },
    Spec {
        opt: Opt::VehicleDrivers,
        category: "vehicleDrivers",
        key: "vehicle_drivers",
        title: "pc_gfx_title_adv_vehicle_drivers",
        levels: &[
            ("off", "on_off_off"),
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
            ("ultra", "setting_quantifier_ultra"),
        ],
        presets: [0, 1, 2, 3, 4],
        port_default: 2,
    },
    Spec {
        opt: Opt::VehicleLod,
        category: "vehicleLOD",
        key: "vehicle_lod",
        title: "pc_gfx_title_adv_vehicle_lod",
        levels: &[
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
            ("ultra", "setting_quantifier_ultra"),
        ],
        presets: [0, 0, 1, 2, 3],
        port_default: 2,
    },
    Spec {
        opt: Opt::Trees,
        category: "trees",
        key: "trees",
        title: "pc_gfx_title_adv_trees",
        levels: &[
            ("low", "setting_quantifier_low"),
            ("medium", "setting_quantifier_medium"),
            ("high", "setting_quantifier_high"),
        ],
        presets: [0, 0, 1, 2, 2],
        port_default: 2,
    },
];

pub fn spec(opt: Opt) -> &'static Spec {
    SPECS
        .iter()
        .find(|s| s.opt == opt)
        .expect("every option has a spec")
}

fn index(opt: Opt) -> usize {
    SPECS
        .iter()
        .position(|s| s.opt == opt)
        .expect("every option has a spec")
}

/// The `[graphics]` choice: a preset and per-option overrides. `None` means
/// not set (the preset's level, or the port's default without a preset).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub detail: Option<u8>,
    pub levels: [Option<u8>; SPECS.len()],
}

impl Choice {
    /// Applies one `[graphics]` key.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim().to_ascii_lowercase();
        if key == "detail" {
            let names: Vec<_> = DETAILS.iter().map(|d| d.0).collect();
            let d = names
                .iter()
                .position(|n| *n == value)
                .ok_or_else(|| format!("`detail` needs {}", names.join(", ")))?;
            self.detail = Some(d as u8);
            return Ok(());
        }
        let i = SPECS
            .iter()
            .position(|s| s.key == key)
            .ok_or_else(|| format!("unknown setting `{key}` in [graphics]"))?;
        let names: Vec<_> = SPECS[i].levels.iter().map(|l| l.0).collect();
        let level = names
            .iter()
            .position(|n| *n == value)
            .ok_or_else(|| format!("`{key}` needs {}", names.join(", ")))?;
        self.levels[i] = Some(level as u8);
        Ok(())
    }

    /// Whether the option has a level from its key or the preset.
    pub fn chosen(&self, opt: Opt) -> bool {
        self.levels[index(opt)].is_some() || self.detail.is_some()
    }

    /// The level in effect: own key, else the preset's, else the port's.
    pub fn level(&self, opt: Opt) -> u8 {
        self.level_on(opt, crate::mobile::enabled())
    }

    fn level_on(&self, opt: Opt, mobile: bool) -> u8 {
        let s = spec(opt);
        self.levels[index(opt)]
            .or(self.detail.map(|d| s.presets[d as usize]))
            .unwrap_or(match opt {
                // Owner, 2026-12-22 (Q66, row 503): the phone draws no grass
                // sprites unless the player asks for them.
                Opt::GroundCover if mobile => 0,
                _ => s.port_default,
            })
    }

    /// The phone's own shadows: no level is chosen.
    fn near_only(&self, opt: Opt, mobile: bool) -> bool {
        opt == Opt::Shadows && mobile && !self.chosen(opt)
    }

    /// The preset that draws the same as every option's level, if any
    /// ("Custom" otherwise).
    pub fn shown_detail(&self) -> Option<usize> {
        self.shown_detail_on(crate::mobile::enabled())
    }

    fn shown_detail_on(&self, mobile: bool) -> Option<usize> {
        let alike = |s: &Spec, d: usize| {
            drawn(s.opt, self.level_on(s.opt, mobile), mobile) == drawn(s.opt, s.presets[d], mobile)
                && !self.near_only(s.opt, mobile)
        };
        (0..DETAILS.len()).find(|&d| SPECS.iter().all(|s| alike(s, d)))
    }

    /// The name of what an option draws: a language id, or text as written.
    pub fn label(&self, opt: Opt) -> &'static str {
        self.label_on(opt, crate::mobile::enabled())
    }

    fn label_on(&self, opt: Opt, mobile: bool) -> &'static str {
        if self.near_only(opt, mobile) {
            return NEAR_ONLY;
        }
        match drawn(opt, self.level_on(opt, mobile), mobile) {
            0 => spec(opt).levels[0].1,
            _ if matches!(opt, Opt::Multisampling | Opt::Particles) => "on_off_on",
            level => spec(opt).levels[level as usize].1,
        }
    }

    /// Selects a preset: every option takes its level, overrides are dropped.
    pub fn pick_detail(&mut self, detail: usize) {
        *self = Self {
            detail: Some(detail as u8),
            ..Self::default()
        };
    }

    /// Steps the Overall Detail row; from Custom it starts at the shipped
    /// default.
    pub fn step_detail(&mut self, up: bool) {
        let n = DETAILS.len();
        let next = match self.shown_detail() {
            Some(d) if up => (d + 1) % n,
            Some(d) => (d + n - 1) % n,
            None => DEFAULT_DETAIL,
        };
        self.pick_detail(next);
    }

    /// Steps one option to the next level that draws something else
    /// (wrapping); it becomes an override.
    pub fn step(&mut self, opt: Opt, up: bool) {
        self.step_on(opt, up, crate::mobile::enabled());
    }

    fn step_on(&mut self, opt: Opt, up: bool, mobile: bool) {
        let mut list: Vec<Option<u8>> = offered(opt, mobile).iter().copied().map(Some).collect();
        if list.is_empty() {
            return;
        }
        // Without a preset the phone's own shadows are a place in the row.
        if opt == Opt::Shadows && mobile && self.detail.is_none() {
            list.insert(0, None);
        }
        let now = (!self.near_only(opt, mobile)).then(|| drawn(opt, self.level_on(opt, mobile), mobile));
        self.levels[index(opt)] = crate::front_end::cycle(&list, now, up);
    }

    /// Takes the place of a `[video] shadows` level from the settings file,
    /// before a step `up` or down from it: 512 lies between no map and
    /// medium, 4096 above high.
    pub fn follow_file_shadows(&mut self, quality: crate::shadow_layout::Quality, up: bool) {
        use crate::shadow_layout::Quality;
        self.levels[index(Opt::Shadows)] = Some(match quality {
            Quality::Off => 0,
            Quality::Low => if up { 1 } else { 2 },
            Quality::Medium => 2,
            Quality::High => 3,
            Quality::Ultra => if up { 3 } else { 0 },
        });
    }

    /// `[graphics]` keys for the settings file; unset values remove the key.
    pub fn keys(&self) -> Vec<(&'static str, Option<String>)> {
        let mut keys = vec![(
            "detail",
            self.detail.map(|d| DETAILS[d as usize].0.to_owned()),
        )];
        for (s, level) in SPECS.iter().zip(self.levels) {
            keys.push((s.key, level.map(|l| s.levels[l as usize].0.to_owned())));
        }
        keys
    }

    /// The port's switches for this choice.
    pub fn knobs(&self) -> Knobs {
        use crate::shadow_layout::Quality;
        let on = |opt| self.level(opt) > 0;
        let shadows = self.level(Opt::Shadows);
        Knobs {
            // The original's low has no shadow map (enabled="false"), only AO.
            shadows: self.chosen(Opt::Shadows).then_some(match shadows {
                0 | 1 => Quality::Off,
                2 => Quality::Medium,
                _ => Quality::High,
            }),
            ambient_occlusion: self.chosen(Opt::Shadows).then_some(shadows > 0),
            anti_aliasing_off: self.level(Opt::Multisampling) == 0,
            particles: on(Opt::Particles),
            crowd: on(Opt::Crowd),
            cloth: on(Opt::Cloth),
            ground_layers: [0, 1, 2, 4][self.level(Opt::GroundCover) as usize],
            motion_blur: on(Opt::MotionBlur),
            skid_marks: on(Opt::Skidmarks),
            driver_quality: self.level(Opt::VehicleDrivers) as usize,
            car_lod_quality: self.level(Opt::VehicleLod) as usize,
            // Low and medium both specify lodQuality=1, not 0 and 1.
            tree_lod_quality: self.level(Opt::Trees).max(1),
        }
    }
}

/// The port's switches a [`Choice`] sets (docs/GRAPHICS_OPTIONS.md, mapping).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Knobs {
    /// Shadow map quality; `None` keeps the platform default
    /// (`shadow_layout::Quality::default_for`). `[video] shadows` wins.
    pub shadows: Option<crate::shadow_layout::Quality>,
    /// Screen-space AO (the original's `dynamic_ambient_occ`); `None` keeps
    /// the default.
    pub ambient_occlusion: Option<bool>,
    /// Multisampling off: no anti-aliasing filter (`--aa off`).
    pub anti_aliasing_off: bool,
    /// Tyre smoke and wheel debris.
    pub particles: bool,
    pub crowd: bool,
    /// Cloth simulation; off leaves the cloth in its rest pose.
    pub cloth: bool,
    /// Layers of ground cover, 0 to 4 (ground_detail.rs): each is a quarter of
    /// the scattered points.
    pub ground_layers: u8,
    /// The install's `postprocess blur` motion blur; off forces it off.
    pub motion_blur: bool,
    pub skid_marks: bool,
    /// characterQuality 0..4: 0 no exterior drivers, else the
    /// `lod_setting` set low..ultra.
    pub driver_quality: usize,
    /// vehicleLOD lodQuality 0..3: `cars/carlodsettings.xml` race set.
    pub car_lod_quality: usize,
    /// Full-tree distance policy, independent of the leaf texture filter.
    pub tree_lod_quality: u8,
}

impl Default for Knobs {
    fn default() -> Self {
        Choice::default().knobs()
    }
}

impl Knobs {
    /// Applies the render switches to the scene's graphics settings (before
    /// command-line flags, which win).
    pub fn apply(&self, graphics: &mut crate::graphics::Settings) {
        if let Some(ao) = self.ambient_occlusion {
            graphics.ambient_occlusion = ao;
        }
        if self.anti_aliasing_off {
            graphics.anti_aliasing = 2;
        }
        graphics.options = *self;
    }

    /// One log line with every switch.
    pub fn log_line(&self, choice: &Choice) -> String {
        format!(
            "graphics_options version=1 detail={} shadows={:?} ao={:?} aa_off={} particles={} crowd={} cloth={} ground_cover={} motion_blur={} skid_marks={} driver_quality={} car_lod_quality={} tree_lod_quality={}",
            choice.shown_detail().map_or("custom", |d| DETAILS[d].0),
            self.shadows,
            self.ambient_occlusion,
            self.anti_aliasing_off,
            self.particles,
            self.crowd,
            self.cloth,
            self.ground_layers,
            self.motion_blur,
            self.skid_marks,
            self.driver_quality,
            self.car_lod_quality,
            self.tree_lod_quality,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shadow_layout::Quality;

    #[test]
    fn no_choice_keeps_the_port_defaults() {
        let k = Choice::default().knobs();
        assert_eq!(k.shadows, None);
        assert_eq!(k.ambient_occlusion, None);
        assert!(!k.anti_aliasing_off);
        assert!(
            k.particles && k.crowd && k.cloth && k.motion_blur && k.skid_marks
        );
        assert_eq!(k.ground_layers, if crate::mobile::enabled() { 0 } else { 4 });
        // The constants these replaced (exterior_driver, car_lod).
        assert_eq!((k.driver_quality, k.car_lod_quality), (2, 2));
        assert_eq!(k.tree_lod_quality, 2);
        // The port's own mix matches no preset.
        assert_eq!(Choice::default().shown_detail(), None);
        let mut g = crate::graphics::Settings::default();
        let before = (g.ambient_occlusion, g.anti_aliasing);
        k.apply(&mut g);
        assert_eq!((g.ambient_occlusion, g.anti_aliasing), before);
    }

    #[test]
    fn the_phone_draws_no_ground_cover_unless_asked() {
        let mut c = Choice::default();
        for s in &SPECS {
            let phone = if s.opt == Opt::GroundCover { 0 } else { s.port_default };
            assert_eq!(c.level_on(s.opt, true), phone, "{}", s.key);
            assert_eq!(c.level_on(s.opt, false), s.port_default, "{}", s.key);
        }
        c.set("detail", "high").unwrap();
        assert_eq!(c.level_on(Opt::GroundCover, true), 3);
        c.set("ground_cover", "off").unwrap();
        assert_eq!(c.level_on(Opt::GroundCover, true), 0);
        c.set("ground_cover", "low").unwrap();
        assert_eq!(c.level_on(Opt::GroundCover, true), 1);
    }

    #[test]
    fn presets_set_every_knob() {
        let knobs = |d: &str| {
            let mut c = Choice::default();
            c.set("detail", d).unwrap();
            assert_eq!(c.shown_detail(), DETAILS.iter().position(|x| x.0 == d));
            c.knobs()
        };
        let ultralow = knobs("ultralow");
        assert_eq!(ultralow.shadows, Some(Quality::Off));
        assert_eq!(ultralow.ambient_occlusion, Some(true));
        assert!(!ultralow.anti_aliasing_off);
        assert!(
            !ultralow.particles
                && !ultralow.crowd
                && !ultralow.cloth
                && !ultralow.motion_blur
                && !ultralow.skid_marks
        );
        assert_eq!((ultralow.driver_quality, ultralow.car_lod_quality), (0, 0));
        let low = knobs("low");
        assert!(low.particles && !low.crowd);
        assert_eq!((low.driver_quality, low.car_lod_quality), (1, 0));
        let medium = knobs("medium");
        assert_eq!(medium.shadows, Some(Quality::Medium));
        assert!(medium.crowd && medium.cloth && medium.motion_blur && medium.skid_marks);
        assert_eq!((medium.driver_quality, medium.car_lod_quality), (2, 1));
        let high = knobs("high");
        assert_eq!(high.shadows, Some(Quality::High));
        assert_eq!((high.driver_quality, high.car_lod_quality), (3, 2));
        let ultra = knobs("ultra");
        assert_eq!(ultra.shadows, Some(Quality::High));
        assert_eq!((ultra.driver_quality, ultra.car_lod_quality), (4, 3));
        assert_eq!(
            [ultralow, low, medium, high, ultra].map(|k| k.tree_lod_quality),
            [1, 1, 1, 2, 2]
        );
        // The installed options file's `layers` per level.
        assert_eq!(
            [ultralow, low, medium, high, ultra].map(|k| k.ground_layers),
            [1, 1, 2, 4, 4]
        );
    }

    #[test]
    fn an_option_key_overrides_the_preset() {
        let mut c = Choice::default();
        c.set("detail", "ultra").unwrap();
        c.set("crowd", "off").unwrap();
        c.set("shadows", "off").unwrap();
        c.set("trees", "medium").unwrap();
        let k = c.knobs();
        assert_eq!(k.tree_lod_quality, 1);
        assert!(!k.crowd && k.cloth);
        assert_eq!(
            (k.shadows, k.ambient_occlusion),
            (Some(Quality::Off), Some(false))
        );
        assert_eq!(c.shown_detail(), None);
        // Without a preset an option key changes only that option.
        let mut c = Choice::default();
        c.set("multisampling", "off").unwrap();
        let k = c.knobs();
        assert!(k.anti_aliasing_off);
        assert_eq!((k.shadows, k.driver_quality), (None, 2));
        assert!(c.set("crowd", "maybe").is_err());
        assert!(c.set("mirrors", "on").is_err());
        assert!(c.set("detail", "extreme").is_err());
    }

    /// Every step of every row changes what is drawn, on a computer and on a
    /// phone, and each row comes back to where it began.
    #[test]
    fn every_step_of_a_row_draws_something_else() {
        for mobile in [false, true] {
            // What a phone does not draw is no difference there.
            let seen = |c: &Choice, opt: Opt| {
                let level = c.level_on(opt, mobile);
                match opt {
                    Opt::Shadows if mobile => (u8::from(!c.chosen(opt)), if level < 2 { 0 } else { level }),
                    Opt::Multisampling | Opt::Particles => (0, level.min(1)),
                    _ => (0, level),
                }
            };
            for opt in rows(mobile) {
                let mut c = Choice::default();
                let start = seen(&c, opt);
                let (mut views, mut labels) = (vec![start], vec![c.label_on(opt, mobile)]);
                loop {
                    let before = c;
                    c.step_on(opt, true, mobile);
                    let mut back = c;
                    back.step_on(opt, false, mobile);
                    assert_eq!(seen(&back, opt), seen(&before, opt), "{opt:?} {mobile}");
                    if seen(&c, opt) == start {
                        break;
                    }
                    assert!(!views.contains(&seen(&c, opt)), "{opt:?} {mobile} {c:?}");
                    assert!(!labels.contains(&c.label_on(opt, mobile)), "{opt:?} {mobile} {labels:?}");
                    views.push(seen(&c, opt));
                    labels.push(c.label_on(opt, mobile));
                }
                assert!(views.len() > 1, "{opt:?} {mobile}");
            }
        }
        assert!(!rows(true).any(|o| o == Opt::Multisampling));
        assert_eq!(rows(false).count(), SPECS.len());
    }

    /// Without a level the phone's shadow row names what it draws; the
    /// original's low is off there. A preset stays a preset.
    #[test]
    fn the_phones_shadow_row_names_what_is_drawn() {
        let mut c = Choice::default();
        assert_eq!((c.label_on(Opt::Shadows, true), c.label_on(Opt::Shadows, false)), ("Near only", "setting_quantifier_high"));
        c.set("shadows", "low").unwrap();
        assert_eq!((c.label_on(Opt::Shadows, true), c.label_on(Opt::Shadows, false)), ("on_off_off", "setting_quantifier_low"));
        for (d, (name, _)) in DETAILS.iter().enumerate() {
            for mobile in [false, true] {
                let mut c = Choice::default();
                assert_eq!(c.shown_detail_on(mobile), None);
                c.set("detail", name).unwrap();
                assert_eq!(c.shown_detail_on(mobile), Some(d), "{name} {mobile}");
                // Off and on again is the preset again.
                for _ in 0..2 {
                    c.step_on(Opt::Particles, true, mobile);
                }
                assert_eq!(c.shown_detail_on(mobile), Some(d), "{name} {mobile}");
                // With a preset the phone's own shadows are no place in the row.
                for _ in 0..4 {
                    c.step_on(Opt::Shadows, true, mobile);
                    assert_ne!(c.label_on(Opt::Shadows, mobile), NEAR_ONLY);
                }
            }
        }
    }

    #[test]
    fn menu_steps_and_keys_round_trip() {
        let mut c = Choice::default();
        c.step_detail(true);
        assert_eq!(c.shown_detail(), Some(DEFAULT_DETAIL));
        c.step_detail(false);
        assert_eq!(c.shown_detail(), Some(1));
        c.step(Opt::VehicleLod, true);
        assert_eq!(c.level(Opt::VehicleLod), 1);
        assert_eq!(c.shown_detail(), None);
        let mut back = Choice::default();
        for (key, value) in c.keys() {
            if let Some(v) = value {
                back.set(key, &v).unwrap();
            }
        }
        assert_eq!(back, c);
    }

    /// The built-in preset table against the installed
    /// `system/hardware_settings_options.xml` (GRID_GAME_ROOT).
    #[test]
    #[ignore = "needs the GRID install (GRID_GAME_ROOT)"]
    fn presets_match_the_installed_options_file() {
        let root =
            std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let text =
            std::fs::read_to_string(root.join("system/hardware_settings_options.xml")).unwrap();
        let section = |from: &str| -> String {
            let start = text.find(from).unwrap_or_else(|| panic!("{from}"));
            let end = text[start..].find("</category>").unwrap() + start;
            text[start..end].to_owned()
        };
        let detail = section("<category name=\"graphicsDetail\"");
        for (d, (name, _)) in DETAILS.iter().enumerate() {
            let start = detail.find(&format!("<option name=\"{name}\"")).unwrap();
            let end = detail[start..].find("</option>").unwrap() + start;
            let option = &detail[start..end];
            for s in &SPECS {
                let level = s.levels[s.presets[d] as usize].0;
                assert!(
                    option.contains(&format!("category=\"{}\" option=\"{level}\"", s.category))
                        || option
                            .contains(&format!("category=\"{}\"  option=\"{level}\"", s.category)),
                    "{name}: {} should be {level}",
                    s.category
                );
            }
        }
        for s in &SPECS {
            let category = section(&format!("<category name=\"{}\"", s.category));
            for (level, _) in s.levels {
                assert!(
                    category.contains(&format!("<option name=\"{level}\"")),
                    "{} lacks {level}",
                    s.category
                );
            }
        }
        let trees = section("<category name=\"trees\"");
        for &(level, _) in spec(Opt::Trees).levels {
            let mut choice = Choice::default();
            choice.set("trees", level).unwrap();
            let quality = choice.knobs().tree_lod_quality;
            let start = format!("<option name=\"{level}\"");
            let block = trees.split_once(&start).unwrap().1;
            let option = block.split_once("</option>").unwrap().0;
            assert!(option.contains(&format!("lodQuality=\"{quality}\"")));
        }
    }
}
