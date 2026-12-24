//! Reuse the filtered daylight probe between small observer movements.
//! The atmosphere and raw sky cube still render every frame. This affects
//! only the ambient diffuse and specular maps, never the car reflection cube.
use bevy::{
    light::atmosphere::ScatteringMedium,
    pbr::{
        AtmosphereProbeBindGroups, ExtractedAtmosphere, ExtractedDirectionalLight,
        generate::{
            GeneratorBindGroups, GeneratorPipelines, ProbeStep, RenderEnvironmentMap,
            downsampling_system,
        },
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_resource::{BindGroupId, PipelineCache, TextureId},
        renderer::RenderAdapterInfo,
        view::ExtractedView,
    },
};

pub(super) fn install(app: &mut App) {
    let enabled = crate::dev::var("GRID_SKY_CACHE");
    #[cfg(target_os = "macos")]
    let enabled = enabled.or_else(|_| crate::dev::var("GRID_METAL_SKY_CACHE"));
    if enabled.as_deref() != Ok("0")
        && let Some(render) = app.get_sub_app_mut(RenderApp)
    {
        #[cfg(target_os = "macos")]
        if crate::dev::var("GRID_METAL_STAGE_SKY").as_deref() != Ok("0") {
            render.insert_resource(bevy::pbr::generate::StageSky);
        }
        render
            .init_resource::<Race>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                reuse
                    .after(RenderSystems::PrepareBindGroups)
                    .before(downsampling_system),
            );
    }
}

#[derive(Resource, Default)]
struct Race(Option<Entity>);

fn eligible(backend: wgpu::Backend, mac: bool, driving: bool) -> bool {
    driving
        && if mac {
            backend == wgpu::Backend::Metal
        } else {
            matches!(backend, wgpu::Backend::Dx12 | wgpu::Backend::Vulkan)
        }
}

fn extract(
    driving: Extract<Option<Res<crate::Driving>>>,
    viewer: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    adapter: Res<RenderAdapterInfo>,
    mut race: ResMut<Race>,
) {
    race.0 = viewer.single().ok().filter(|_| {
        eligible(
            adapter.backend,
            cfg!(target_os = "macos"),
            driving.is_some(),
        )
    });
}

/// What a kept sky must share with the scene exactly.
#[derive(PartialEq)]
struct Key {
    entity: Entity,
    textures: [TextureId; 3],
    medium: AssetId<ScatteringMedium>,
    atmosphere: (Mat4, Vec3, f32, f32),
}

/// What a raw sky was drawn from. It may drift a little before the sky is
/// filtered again ([`Source::near`]).
#[derive(Clone, Debug, PartialEq)]
struct Source {
    eye: Vec3,
    /// Direction and light (colour times illuminance) of every directional
    /// light; a night track has two.
    suns: Vec<(Vec3, Vec3)>,
}

impl Source {
    /// The bounds in which one filtered sky serves. The light bounds matter
    /// while a day and night clock runs: in the 12 minute Le Mans race they
    /// give about two refreshes a second by day, almost none at night and one
    /// every few frames at dusk and dawn. Each step stays at about 1 % of the
    /// ambient light, below one display level at mid grey.
    fn near(&self, other: &Self) -> bool {
        const TURN: f32 = 0.25 * std::f32::consts::PI / 180.;
        const LIGHT: f32 = 0.01;
        near(self.eye, other.eye)
            && self.suns.len() == other.suns.len()
            && self.suns.iter().zip(&other.suns).all(|(a, b)| {
                a.0.distance_squared(b.0) <= TURN * TURN
                    && (a.1 - b.1).abs().max_element() <= LIGHT * a.1.max(b.1).max_element()
            })
    }
}

// Bevy filters before Core3d writes this frame's raw sky. The first
// convolution after a change still reads the previous sky. Require a second
// pass before reuse, and measure travel from the actual source position.
struct History<K, I = BindGroupId> {
    key: K,
    previous: Source,
    filtered: Option<Source>,
    skipped: u32,
    staged: Option<(I, Source)>,
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a.y - b.y).abs() <= 4.0 && a.distance_squared(b) <= 128.0 * 128.0
}

impl<K: PartialEq, I: PartialEq> History<K, I> {
    // None skips the generator. Whole is also the safe fallback if the
    // lighting, texture pool or camera changes while a refresh is pending.
    fn plan(slot: &mut Option<Self>, key: K, now: Source, group: Option<I>) -> Option<ProbeStep> {
        let Some(h) = slot.as_mut().filter(|h| h.key == key) else {
            *slot = Some(Self {
                key,
                previous: now,
                filtered: None,
                skipped: 0,
                staged: None,
            });
            return Some(ProbeStep::Whole);
        };
        let source = std::mem::replace(&mut h.previous, now.clone());
        // Keep the entire reference kernel and map resolution. Bound the
        // source displacement even at a cut. The atmospheric basis uses
        // position and a world axis, never camera orientation. Temporal
        // still rejects its own image history independently at a cut.
        // Refresh after at most 2 s at 60 FPS even at rest.
        if let Some((id, staged)) = h.staged.take()
            && group.as_ref() == Some(&id)
            && staged.near(&source)
        {
            // The input is already one frame old. Count that frame toward expiry.
            h.filtered = Some(staged);
            h.skipped = 1;
            return Some(ProbeStep::Publish);
        }
        if h.skipped < 119
            && let Some(origin) = &h.filtered
            && origin.near(&source)
        {
            h.skipped += 1;
            // Core3d will write the cube for `now` later in this frame. If that
            // source would leave the reuse bounds on the next frame, start a
            // split refresh now. A jump beyond one full radius needs both
            // filters together, since the staged result could not be published.
            if let Some(id) = group
                && (h.skipped == 119 || (!origin.near(&now) && source.near(&now)))
            {
                h.staged = Some((id, source));
                return Some(ProbeStep::Stage);
            }
            return None;
        }
        h.filtered = Some(source);
        h.skipped = 0;
        Some(ProbeStep::Whole)
    }
}

// Keep the existing MetalFX requirement on macOS. On Windows and Linux the
// viewer can use native resolution or any upscaler, including DLSS.
#[cfg(target_os = "macos")]
type CameraFilter = With<crate::spatial::Spatial>;
#[cfg(not(target_os = "macos"))]
type CameraFilter = ();

/// `GRID_SKY_CACHE=trace` prints why the sky is filtered again each time the
/// reason changes.
#[derive(Default)]
struct Why(String);

impl Why {
    fn say(&mut self, reason: impl FnOnce() -> String) {
        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *TRACE.get_or_init(|| crate::dev::var("GRID_SKY_CACHE").as_deref() == Ok("trace")) {
            let reason = reason();
            if reason != self.0 {
                println!("sky_cache_trace {reason}");
                self.0 = reason;
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn reuse(
    mut commands: Commands,
    race: Res<Race>,
    mut probes: Query<
        (
            Entity,
            &RenderEnvironmentMap,
            &ExtractedView,
            &ExtractedAtmosphere,
            &mut GeneratorBindGroups,
        ),
        (CameraFilter, With<AtmosphereProbeBindGroups>),
    >,
    suns: Query<&ExtractedDirectionalLight>,
    pipelines: Option<Res<GeneratorPipelines>>,
    cache: Res<PipelineCache>,
    mut history: Local<Option<History<Key>>>,
    mut reported: Local<bool>,
    mut published: Local<bool>,
    mut why: Local<Why>,
) {
    let (Ok((entity, map, view, sky, mut groups)), Some(p)) = (probes.single_mut(), pipelines) else {
        why.say(|| format!("probes={}", probes.iter().count()));
        *history = None;
        return;
    };
    let filters = [p.downsample_first, p.downsample_second, p.copy, p.radiance, p.irradiance];
    if race.0 != Some(view.retained_view_entity.main_entity.id())
        || view.retained_view_entity.subview_index != 0
        || cache.waiting_pipelines().next().is_some()
        || filters.into_iter().any(|id| cache.get_compute_pipeline(id).is_none())
    {
        why.say(|| {
            let waiting: Vec<_> = cache.waiting_pipelines().take(4).collect();
            format!("race={} pipelines_waiting={waiting:?}", race.0.is_some())
        });
        *history = None;
        return;
    }
    let key = Key {
        entity,
        textures: [
            map.environment_map.texture.id(),
            map.diffuse_map.texture.id(),
            map.specular_map.texture.id(),
        ],
        medium: sky.medium,
        atmosphere: (
            sky.world_to_atmosphere,
            sky.ground_albedo,
            sky.inner_radius,
            sky.outer_radius,
        ),
    };
    let now = Source {
        eye: view.world_from_view.translation(),
        suns: suns
            .iter()
            .map(|sun| (sun.transform.back().as_vec3(), sun.color.to_vec3() * sun.illuminance))
            .collect(),
    };
    why.say(|| format!("same_scene={}", history.as_ref().is_some_and(|h| h.key == key)));
    if let Some(step) = History::plan(&mut history, key, now, groups.staging_id()) {
        groups.step = step;
        if step == ProbeStep::Publish && !*published {
            println!("metal_sky_cache staged=true");
            *published = true;
        }
    } else {
        // Bevy 0.19 re-inserts these groups in PrepareBindGroups every frame,
        // even on a cache hit. Both convolution systems query them afterwards.
        // Leave the source, diffuse and specular textures bound to the view.
        commands.entity(entity).remove::<GeneratorBindGroups>();
        if !*reported {
            #[cfg(target_os = "macos")]
            println!("metal_sky_cache active=true");
            #[cfg(not(target_os = "macos"))]
            println!("sky_cache active=true");
            *reported = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl From<Vec3> for Source {
        fn from(eye: Vec3) -> Self {
            Self { eye, suns: Vec::new() }
        }
    }

    #[test]
    fn only_races_on_supported_backends() {
        use wgpu::Backend::{Dx12, Gl, Metal, Vulkan};
        for (mac, backend) in [(true, Metal), (false, Vulkan), (false, Dx12)] {
            assert!(eligible(backend, mac, true));
            assert!(!eligible(backend, mac, false));
            assert!(!eligible(backend, !mac, true));
        }
        assert!(!eligible(Gl, false, true));
    }

    fn can_reuse<K: PartialEq>(history: &mut Option<History<K>>, key: K, eye: Vec3) -> bool {
        History::plan(history, key, eye.into(), None).is_none()
    }

    #[test]
    fn a_staged_refresh_publishes_only_to_the_same_probe_within_bounds() {
        use ProbeStep::*;
        for (key, group, moved, publish) in [
            (0, Some(1), Vec3::Y * 4., true),
            (0, Some(2), Vec3::ZERO, false),
            (0, None, Vec3::ZERO, false),
            (1, Some(1), Vec3::ZERO, false),
            (0, Some(1), Vec3::Y * 4.01, false),
            (0, Some(1), Vec3::X * 129., false),
        ] {
            let mut slot = None;
            for frame in 0..120 {
                let step = History::plan(&mut slot, 0, Vec3::ZERO.into(), Some(1));
                assert!(if frame < 2 {
                    step == Some(Whole)
                } else {
                    step.is_none()
                });
            }
            assert!(History::plan(&mut slot, 0, moved.into(), Some(1)) == Some(Stage));
            let next = History::plan(&mut slot, key, moved.into(), group);
            assert!(next == Some(if publish { Publish } else { Whole }));
            assert!(slot.as_ref().unwrap().staged.is_none());
            if publish {
                assert_eq!(slot.as_ref().unwrap().filtered, Some(Source::from(Vec3::ZERO)));
                assert_eq!(slot.as_ref().unwrap().skipped, 1);
            }
        }
    }

    #[test]
    fn crossing_the_spatial_bound_splits_only_when_both_frames_are_safe() {
        use ProbeStep::*;
        for (axis, radius) in [(Vec3::Y, 4.), (-Vec3::Y, 4.), (Vec3::X, 128.)] {
            for group in [None, Some(1)] {
                let mut history = None;
                let mut step = |at: f32| History::plan(&mut history, (), (axis * at).into(), group);
                assert!(step(0.) == Some(Whole));
                assert!(step(0.) == Some(Whole));
                // The raw cube still belongs to the preceding position.
                assert!(step(radius).is_none());
                assert!(step(radius + 0.1) == group.map(|_| Stage));
                assert!(step(radius + 0.2) == Some(if group.is_some() { Publish } else { Whole }));
                let source = if group.is_some() {
                    radius
                } else {
                    radius + 0.1
                };
                assert_eq!(history.unwrap().filtered, Some(Source::from(axis * source)));
            }
        }
    }

    #[test]
    fn do_not_stage_an_unpublishable_jump() {
        use ProbeStep::*;
        let mut history = None;
        let mut step = |y: f32| History::plan(&mut history, (), (Vec3::Y * y).into(), Some(1));
        assert!(step(0.) == Some(Whole));
        assert!(step(0.) == Some(Whole));
        assert!(step(5.).is_none());
        assert!(step(5.) == Some(Whole));
        assert!(step(5.).is_none());
    }

    #[test]
    fn new_sky_requires_two_passes_and_expires_even_at_rest() {
        let mut history = None;
        for key in [1, 2] {
            for frame in 0..122 {
                let skip = can_reuse(&mut history, key, Vec3::ZERO);
                assert_eq!(skip, (2..121).contains(&frame), "frame {frame}");
            }
        }
    }

    /// Frames that filter in one second at 60 FPS, while a light turns and
    /// brightens at the given rates per second.
    fn refreshes(degrees: f32, growth: f32) -> usize {
        let mut history = None;
        let mut frame = |i: i32| {
            let s = i as f32 / 60.;
            let angle = 0.5 + (degrees * s).to_radians();
            let suns = vec![
                (Vec3::new(angle.cos(), angle.sin(), 0.), Vec3::new(3., 2., 1.) * growth.powf(s)),
                (Vec3::Y, Vec3::ONE),
            ];
            History::<(), u32>::plan(&mut history, (), Source { eye: Vec3::ZERO, suns }, None).is_some()
        };
        (0..60).for_each(|i| _ = frame(i));
        (60..120).filter(|&i| frame(i)).count()
    }

    #[test]
    fn a_running_clock_filters_as_often_as_its_light_changes() {
        assert_eq!(refreshes(0., 1.), 0);
        let (day, dusk) = (refreshes(0.44, 1.003), refreshes(3., 1.35));
        assert!((1..=3).contains(&day), "day {day}");
        assert!((12..=40).contains(&dusk), "dusk {dusk}");
        // A light that changes faster than the bounds filters every frame.
        assert_eq!(refreshes(30., 1.), 60);
    }

    #[test]
    fn a_jump_of_the_light_filters_until_the_new_sky_is_the_source() {
        let sky = |lux: f32| Source { eye: Vec3::ZERO, suns: vec![(Vec3::Y, Vec3::splat(lux))] };
        let mut history = None;
        let mut skip = |lux| History::<(), u32>::plan(&mut history, (), sky(lux), None).is_none();
        assert!(!skip(1.) && !skip(1.) && skip(1.));
        // The cube drawn with the new light is there one frame later.
        assert!(skip(9.));
        assert!(!skip(9.));
        assert!(skip(9.));
        let none = Source { eye: Vec3::ZERO, suns: Vec::new() };
        assert!(!sky(9.).near(&none));
    }

    #[test]
    fn height_is_relative_to_the_filtered_cube_even_on_a_gradual_climb() {
        let mut history = None;
        for height in 0..=7 {
            let eye = Vec3::Y * height as f32;
            assert_eq!(
                can_reuse(&mut history, (), eye),
                matches!(height, 2..=5 | 7)
            );
        }
    }

    #[test]
    fn tracks_the_previous_raw_source_relative_to_the_last_filter() {
        let mut history = None;
        let mut skip = |eye| can_reuse(&mut history, (), eye);
        assert!(!skip(Vec3::ZERO));
        assert!(!skip(Vec3::X * 100.));
        assert!(skip(Vec3::X * 135.));
        assert!(!skip(Vec3::X * 135. + Vec3::Y * 5.));
        assert!(!skip(Vec3::NAN));
        assert!(!skip(Vec3::ZERO));
        assert!(!skip(Vec3::ZERO));
        assert!(skip(Vec3::ZERO));
    }
}
