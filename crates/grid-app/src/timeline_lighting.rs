//! Time-of-day routes (Le Mans' daynight.xml): the sun, baseline back light,
//! ambient and road specular follow the timeline's `backlight_*` colours and
//! scales at the event's clock, or at `sky::static_start` in a static scene,
//! instead of keeping the static lighting.xml's day values. The light unit
//! stays the scene's (the static preset's [`graphics::sun_reference`]), so
//! the emissive and night-light units, set once at startup, stay valid and
//! the night keeps its authored level (docs/TRACK_ENVIRONMENT.md "Night
//! level"). Colours resolve through the source packing
//! (`effective_lighting::PackedLighting`). Both profiles follow the authored
//! sun direction. Enhanced scenes also use the sampled sun hue.
use crate::{
    effective_lighting::{EffectiveLighting, PackedLighting, SpecularColour},
    graphics, source_light_trial, track_surface,
};
use bevy::prelude::*;
use grid_formats::track_lighting::Sun;

pub(crate) mod shared_uniform;
use grid_tools::time_of_day::{Mode, Timeline};

#[derive(Resource)]
pub(crate) struct TimelineLighting {
    packed: PackedLighting,
    specular: SpecularColour,
    timeline: Timeline,
    /// Lux per original light unit: the baseline sun's lux over the static
    /// preset's sun reference.
    unit: f32,
    last: Option<Lights>,
    enhanced: bool,
    source_direction: bool,
    static_sun: [Option<f32>; 2],
    static_fog: Option<grid_formats::track_lighting::Fog>,
    static_specular_sun: [Option<f32>; 2],
}

/// The Bevy lights for one resolved sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lights {
    pub sun_lux: f32,
    pub sun_direction: Option<Sun>,
    pub phong_direction: Option<Sun>,
    pub sun_colour: [f32; 3],
    pub fill: graphics::Fill,
    pub phong_colour: [f32; 3],
    pub(crate) material_specular_colour: [f32; 3],
}

impl TimelineLighting {
    pub(crate) fn new(
        lighting: &grid_formats::track_environment::Lighting,
        timeline: Timeline,
        sun_lux: f32,
    ) -> Result<Self, &'static str> {
        let packed = PackedLighting::from_static(lighting)?;
        let specular = SpecularColour::from_static(lighting)?;
        let sun = lighting.rgb("backlight_suncolour").ok_or("source sun absent")?;
        let unit = sun_lux / graphics::sun_reference(sun, false);
        Ok(Self {
            packed, specular, timeline, unit, last: None, enhanced: false, source_direction: true,
            static_fog: grid_formats::track_lighting::Fog::from_lighting(lighting).ok(),
            static_sun: [lighting.scalar("heightangle"), lighting.scalar("rotationangle")],
            static_specular_sun: [lighting.scalar("spec_heightangle"), lighting.scalar("spec_rotationangle")],
        })
    }

    pub(crate) fn decal_shadow_strength(&self, time: f64, fallback: f32) -> f32 {
        self.timeline.value("shadow_strength", time)
            .filter(|value| value.is_finite())
            .unwrap_or(fallback)
            .clamp(0., 1.)
    }

    /// `ambientOcclusionScales.w` at `time`.
    pub(crate) fn fixed_ao(&self, time: f64, fallback: f32) -> f32 {
        self.timeline.value("fixedao_scale", time).filter(|value| value.is_finite()).unwrap_or(fallback)
    }

    /// Packed cheap geometry reads the authored AO controls and EmissiveTime,
    /// independently of the ordinary scene's shadow strength and day weight.
    pub(crate) fn packed_writer_controls(&self, t: f64, authored: [f32; 2]) -> Option<[f32; 3]> {
        let ao = self.timeline.value("objectao_scale", t).unwrap_or(authored[0]);
        let fixed_ao = self.timeline.value("fixedao_scale", t).unwrap_or(authored[1]);
        let emission = crate::object_materials::emissive_time(Mode::Timeline, Some(&self.timeline), t);
        let result = [ao, fixed_ao, emission];
        result.iter().all(|v| v.is_finite()).then_some(result)
    }

    pub(crate) fn fog(&self, t: f64) -> Option<grid_formats::track_lighting::Fog> {
        let mut fog = self.static_fog?;
        let param = |name, fallback| self.timeline.value(name, t)
            .filter(|value| value.is_finite()).unwrap_or(fallback);
        fog.distance = param("fogDistance", fog.distance);
        fog.density_cap = param("fogDensityCap", fog.density_cap).clamp(0., 1.);
        fog.brightness = param("fogColourBrightness", fog.brightness);
        for (channel, name) in fog.colour.iter_mut().zip(["fogColour_R", "fogColour_G", "fogColour_B"]) {
            *channel = param(name, *channel);
        }
        (fog.distance > 0. && fog.brightness >= 0.).then_some(fog)
    }

    /// The particle light at day fraction `t`; curves the file lacks keep `base`.
    pub(crate) fn particle_light(
        &self,
        base: grid_formats::track_lighting::ParticleLight,
        t: f64,
    ) -> grid_formats::track_lighting::ParticleLight {
        let colour = |name: &str, scale: Option<&str>, base: [f32; 3]| {
            let channel = |c| self.timeline.value(&format!("{name}_{c}"), t).filter(|v| v.is_finite());
            let (Some(r), Some(g), Some(b)) = (channel('R'), channel('G'), channel('B')) else { return base };
            let scale = scale.and_then(|s| self.timeline.value(s, t)).filter(|v| v.is_finite()).unwrap_or(1.);
            [r, g, b].map(|v| (v * scale).clamp(0., 32.))
        };
        grid_formats::track_lighting::ParticleLight {
            sun: colour("pfx_suncolour", Some("pfx_sunBrightness"), base.sun),
            ambient: colour("pfx_ambient", Some("pfx_ambient_brightness"), base.ambient),
            unlit_ambient: colour("pfx_unlitambient", None, base.unlit_ambient),
        }
    }

    /// The timeline's lighting at day fraction `t`, in the scene's unit
    /// (Fill's and Phong's linear arithmetic).
    pub(crate) fn sample(&self, t: f64) -> Result<(EffectiveLighting, Lights), &'static str> {
        let (packed, source) = self.packed.resolve(Mode::Timeline, Some(&self.timeline), t)?;
        let peak = |c: [f32; 3], floor: f32| c.into_iter().fold(floor, f32::max);
        let fill: [f32; 3] = std::array::from_fn(|i| source.ambient[i] + source.back[i] / 2.);
        let sun_peak = peak(source.sun, 0.);
        let sun_direction = self.source_direction
            .then(|| sample_angles(&self.timeline, t, ["heightangle", "rotationangle"], self.static_sun))
            .flatten();
        let phong_direction = if self.specular.linked() {
            sun_direction
        } else {
            sample_angles(
                &self.timeline, t, ["spec_heightangle", "spec_rotationangle"], self.static_specular_sun,
            )
        };
        let lights = Lights {
            sun_lux: sun_peak * self.unit,
            sun_direction,
            phong_direction,
            sun_colour: source.sun.map(|channel| channel / sun_peak.max(1e-6)),
            fill: graphics::Fill {
                ambient: fill.map(|c| c / peak(fill, 1e-6)),
                ambient_brightness: peak(fill, 1e-6) * self.unit
                    / std::f32::consts::PI
                    / graphics::BEVY_DIFFUSE_AMBIENT,
                back: source.back.map(|c| c / peak(source.back, 1e-6)),
                back_lux: peak(source.back, 1e-6) / 2. * self.unit,
            },
            phong_colour: self
                .specular
                .rgb(packed.families[0])
                .map(|c| c.max(0.) * self.unit / std::f32::consts::PI),
            material_specular_colour: self.specular.rgb(packed.families[0]),
        };
        Ok((source, lights))
    }
}

/// Timeline curves override individual initialized lighting.xml fields.
fn sample_angles(timeline: &Timeline, t: f64, keys: [&str; 2], fallback: [Option<f32>; 2]) -> Option<Sun> {
    let [height, rotation] = std::array::from_fn(|i| timeline.value(keys[i], t).or(fallback[i]));
    let (height_degrees, rotation_degrees) = (height?, rotation?);
    (height_degrees.is_finite() && rotation_degrees.is_finite())
        .then_some(Sun { height_degrees, rotation_degrees })
}

/// Follows the source timeline on scenes using the standard lighting path.
pub(crate) fn install(
    app: &mut App,
    lighting: &grid_formats::track_environment::Lighting,
    timeline: Option<Timeline>,
    settings: &graphics::Settings,
    source_direction: bool,
) {
    let linear = crate::dev::var("GRID_BASELINE_FILL").map_or(true, |m| m == "linear");
    let Some(timeline) = timeline else { return };
    if (!settings.enhanced() && (settings.baseline_fill.is_none() || !linear))
        || app.world().contains_resource::<source_light_trial::Trial>()
    {
        println!("timeline_lighting skipped enhanced={} fill={} linear={linear}", settings.enhanced(), settings.baseline_fill.is_some());
        return;
    }
    match TimelineLighting::new(lighting, timeline, settings.sun_illuminance()) {
        Ok(mut follower) => {
            follower.enhanced = settings.enhanced();
            follower.source_direction = source_direction;
            println!("timeline_lighting version=1 unit={:.1}", follower.unit);
            app.insert_resource(follower).add_systems(Update, follow.after(crate::le_mans_event::tick));
        }
        Err(error) => eprintln!("timeline_lighting skipped: {error}"),
    }
}

#[expect(clippy::too_many_arguments)] // Update the separate live material stores from the same clock.
fn follow(
    mut follower: ResMut<TimelineLighting>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut lights: Query<(
        &mut DirectionalLight, &mut Transform,
        Has<source_light_trial::SourceSun>, Has<source_light_trial::SourceBack>,
    )>,
    mut materials: ResMut<Assets<track_surface::SurfaceMaterial>>,
    mut ornaments: Option<ResMut<Assets<crate::mapped_ornament::MappedMaterial>>>,
    mut meshes: Option<ResMut<Assets<crate::foundation_backing::RawMaterial>>>,
    ambient_objects: Option<Res<Assets<crate::mapped_ornament::ambient_main::AmbientMaterial>>>,
    cloth: Option<Res<Assets<crate::route_cloth_cache::colour::Material>>>,
    mut trees: crate::tree_fog::Foggy,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
    mut shared: Option<ResMut<crate::mapped_ornament::SharedTimeline>>,
    (mut shared_infield, mut source_night): (
        Option<ResMut<track_surface::SharedInfield>>,
        Option<ResMut<crate::night_lights::SourceNight>>,
    ),
    mut previous_infield: Local<Option<track_surface::InfieldLight>>,
) {
    let t = event.as_ref().map_or_else(crate::sky::static_start, |e| e.time_of_day);
    let (rgb, sample) = match follower.sample(t) {
        Ok(sample) => sample,
        Err(error) => {
            eprintln!("timeline_lighting t={t}: {error}");
            return;
        }
    };
    if let Some(sun) = sample.sun_direction {
        let shadow = follower.timeline.value("shadow_strength", t)
            .filter(|value| value.is_finite()).unwrap_or(0.).clamp(0., 1.);
        // The original keeps one formula through the day and the night. Where
        // the materials cannot take the lamps, the engine's lighting takes over
        // as the sun's shadow fades.
        // Trees and ground cover still hand over that way, in both cases.
        let x = ((shadow - 0.1) / 0.5).clamp(0., 1.);
        let day = x * x * (3. - 2. * x);
        let light = track_surface::InfieldLight {
            rgb,
            sun,
            phong: sample.phong_direction.map(|direction| graphics::Phong {
                colour: sample.material_specular_colour,
                direction_to_light: direction.direction_to_light(),
            }),
            shadow_strength: shadow,
            fog: follower.fog(t),
            emissive_time: crate::object_materials::emissive_time(Mode::Timeline, Some(&follower.timeline), t),
            weight: if source_night.is_some() { 1. } else { day },
        };
        if *previous_infield != Some(light) {
            if let Some(night) = source_night.as_deref_mut() {
                night.light = Some((light, 1. - day));
            }
            if cloth.is_some() {
                crate::route_cloth_cache::colour::apply_timeline(&mut buffers, light);
            }
            if let (Some(_), Some(fog)) = (ambient_objects.as_deref(), light.fog) {
                crate::mapped_ornament::ambient_main::apply_fog(&mut buffers, fog);
            }
            if let Some(fog) = light.fog {
                trees.follow(fog);
            }
            track_surface::set_infield_light(&mut materials, &mut buffers, shared_infield.as_deref_mut(), light);
            if light.weight > 0. || previous_infield.is_some_and(|old| old.weight > 0.) {
                if let (Some(ornaments), Some(shared)) = (ornaments.as_deref_mut(), shared.as_deref_mut()) {
                    crate::mapped_ornament::apply_timeline(ornaments, &mut buffers, shared, light);
                }
                if let Some(meshes) = meshes.as_deref_mut() {
                    let shared = shared.as_deref().is_some_and(crate::mapped_ornament::SharedTimeline::supported);
                    crate::foundation_backing::apply_timeline(meshes, light, shared, source_night.is_some());
                }
            }
            *previous_infield = Some(light);
        }
    }
    let previous = follower.last;
    if previous == Some(sample) {
        return;
    }
    let sun_transform = if previous.is_none_or(|old| old.sun_direction != sample.sun_direction) {
        sample.sun_direction.map(graphics::source_sun_transform)
    } else {
        None
    };
    for (mut light, mut transform, sun, back) in &mut lights {
        if sun {
            if light.illuminance != sample.sun_lux {
                light.illuminance = sample.sun_lux;
            }
            if let Some(sun_transform) = sun_transform {
                transform.set_if_neq(sun_transform);
            }
            if follower.enhanced {
                let [r, g, b] = sample.sun_colour;
                let colour = Color::linear_rgb(r, g, b);
                if light.color != colour {
                    light.color = colour;
                }
            }
        } else if back && !follower.enhanced {
            let [r, g, b] = sample.fill.back;
            let colour = Color::linear_rgb(r, g, b);
            if light.color != colour {
                light.color = colour;
            }
            if light.illuminance != sample.fill.back_lux {
                light.illuminance = sample.fill.back_lux;
            }
            if let Some(sun_transform) = sun_transform {
                let rotation = sun_transform.rotation * Quat::from_rotation_x(std::f32::consts::PI);
                if transform.rotation != rotation {
                    transform.rotation = rotation;
                }
            }
        }
    }
    let phong = if follower.enhanced {
        // The enhanced renderer gets its fill from its environment.
        0
    } else {
        let [r, g, b] = sample.fill.ambient;
        let colour = Color::linear_rgb(r, g, b);
        if ambient.color != colour {
            ambient.color = colour;
        }
        if ambient.brightness != sample.fill.ambient_brightness {
            ambient.brightness = sample.fill.ambient_brightness;
        }
        if previous.is_none_or(|old| {
            old.phong_colour != sample.phong_colour || old.phong_direction != sample.phong_direction
        }) {
            track_surface::set_phong_lighting(
                &mut materials, shared_infield.as_deref_mut().map(|shared| (&mut *buffers, shared)),
                sample.phong_colour, sample.phong_direction.map(Sun::direction_to_light),
            ).0
        } else {
            0
        }
    };
    if follower.last.is_none() {
        println!(
            "timeline_lighting apply t={t:.4} sun_lux={:.0} ambient={:.1} back_lux={:.0} phong_materials={phong}",
            sample.sun_lux, sample.fill.ambient_brightness, sample.fill.back_lux
        );
    }
    follower.last = Some(sample);
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::time_of_day::Curve;

    fn lighting() -> grid_formats::track_environment::Lighting {
        let mut l = grid_formats::track_environment::Lighting::default();
        for (k, v) in [
            ("backlight_suncolour", "3 2 1"),
            ("backlight_backcolour", "0.2 0.2 0.2"),
            ("backlight_ambientcolour", "0.1 0.2 0.4"),
            ("heightangle", "45"),
            ("rotationangle", "0"),
        ] {
            l.params.insert(k.into(), v.into());
        }
        l
    }

    #[test]
    fn source_direction_uses_timeline_and_falls_back_per_angle() {
        let timeline = Timeline {
            curves: [(
                "heightangle".to_string(),
                Curve::new(&[(0, 93.5), (720, 139.)], None),
            )].into_iter().collect(),
        };
        let mut static_lighting = lighting();
        static_lighting.params.insert("rotationangle".into(), "62.5".into());
        let mut follower = TimelineLighting::new(&static_lighting, timeline, 18_000.).unwrap();
        let (_, night) = follower.sample(0.).unwrap();
        let (_, day) = follower.sample(0.5).unwrap();
        let sun = night.sun_direction.unwrap();
        assert_eq!(sun.height_degrees, 93.5);
        assert_eq!(sun.rotation_degrees, 62.5);
        assert_eq!(night.phong_direction, night.sun_direction);
        assert_ne!(day.sun_direction, night.sun_direction);
        // The original expects a source vector towards the light. Bevy's
        // directional light emits from its local -Z in the opposite direction.
        let toward = Vec3::from_array(sun.direction_to_light());
        assert!(toward.x > 0. && toward.y > 0.99 && toward.z < 0.);
        let emit = graphics::source_sun_transform(sun).forward().as_vec3();
        assert!(emit.distance(-toward) < 1e-6);

        follower.source_direction = false;
        assert_eq!(follower.sample(0.).unwrap().1.sun_direction, None);
    }

    #[test]
    fn unchanged_phong_uniforms_and_non_phong_assets_are_skipped() {
        let mut assets = Assets::default();
        let active = assets.add(track_surface::trial_fixture());
        let inactive = assets.add(track_surface::trial_fixture_with_strength(0.));
        let inactive_before = track_surface::trial_snapshot(assets.get(&inactive).unwrap());
        assert_eq!(track_surface::set_phong_lighting(&mut assets, None, [1., 2., 3.], Some([0., 1., 0.])), (1, 1));
        assert_eq!(track_surface::set_phong_lighting(&mut assets, None, [1., 2., 3.], Some([0., 1., 0.])), (1, 0));
        assert_eq!(track_surface::set_phong_lighting(&mut assets, None, [1., 2., 3.], Some([1., 0., 0.])), (1, 1));
        assert_eq!(track_surface::trial_snapshot(assets.get(&active).unwrap()).1, Vec4::X);
        assert_eq!(track_surface::trial_snapshot(assets.get(&inactive).unwrap()), inactive_before);
    }

    #[test]
    fn unlinked_phong_direction_retains_its_separate_static_angles() {
        let mut static_lighting = lighting();
        for (k, v) in [("spec_linked", "0"), ("spec_heightangle", "22"), ("spec_rotationangle", "70")] {
            static_lighting.params.insert(k.into(), v.into());
        }
        let timeline = Timeline { curves: Default::default() };
        let follower = TimelineLighting::new(&static_lighting, timeline, 18_000.).unwrap();
        let (_, sample) = follower.sample(0.).unwrap();
        assert_eq!(sample.sun_direction.unwrap().rotation_degrees, 0.);
        assert_eq!(sample.phong_direction, Some(Sun { height_degrees: 22., rotation_degrees: 70. }));
    }

    #[test]
    fn night_keyframe_keeps_the_scene_unit() {
        // Noon: the static colours; midnight: a dim blue sun.
        let timeline = Timeline {
            curves: [
                ("backlight_suncolour_r".to_string(), Curve::new(&[(0, 0.1), (720, 1.)], None)),
                ("backlight_suncolour_g".to_string(), Curve::new(&[(0, 0.1), (720, 1.)], None)),
                ("backlight_suncolour_b".to_string(), Curve::new(&[(0, 0.1), (720, 1.)], None)),
                ("backlight_sunscale".to_string(), Curve::new(&[(0, 1.), (720, 3.)], None)),
            ]
            .into_iter()
            .collect(),
        };
        let follower = TimelineLighting::new(&lighting(), timeline, 18_000.).unwrap();
        let (_, noon) = follower.sample(0.5).unwrap();
        let (_, night) = follower.sample(0.).unwrap();
        // The static preset's peak 3 is the reference: a full noon sun is 18,000 lux.
        assert!((noon.sun_lux - 18_000.).abs() < 1., "{}", noon.sun_lux);
        // Midnight's sun peak ~0.1 stays at ~0.1 / 3 of it; the fill does not change unit.
        assert!((night.sun_lux / 18_000. - 26. / 255. / 3.).abs() < 1e-3, "{}", night.sun_lux);
        assert_eq!(night.fill.ambient_brightness, noon.fill.ambient_brightness);
    }
}
