//! Reuse the filtered daylight probe between small observer movements.
//! The atmosphere and raw sky cube still render every frame. This affects
//! only the ambient diffuse and specular maps, never the car reflection cube.
use bevy::{
    light::atmosphere::ScatteringMedium,
    pbr::{
        AtmosphereProbeBindGroups, ExtractedAtmosphere, ExtractedDirectionalLight,
        generate::{
            GeneratorBindGroups, GeneratorPipelines, RenderEnvironmentMap, downsampling_system,
        },
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_resource::{PipelineCache, TextureId},
        renderer::RenderAdapterInfo,
        view::ExtractedView,
    },
};

pub(super) fn install(app: &mut App) {
    if crate::dev::var("GRID_METAL_SKY_CACHE").as_deref() != Ok("0")
        && let Some(render) = app.get_sub_app_mut(RenderApp)
    {
        render
            .init_resource::<StaticRace>()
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
struct StaticRace(bool);

fn extract(
    driving: Extract<Option<Res<crate::Driving>>>,
    timeline: Extract<Option<Res<crate::timeline_lighting::TimelineLighting>>>,
    adapter: Res<RenderAdapterInfo>,
    mut race: ResMut<StaticRace>,
) {
    race.0 = driving.is_some() && timeline.is_none() && adapter.backend == wgpu::Backend::Metal;
}

#[derive(PartialEq)]
struct Key {
    entity: Entity,
    textures: [TextureId; 3],
    sun: (Vec3, LinearRgba, f32),
    medium: AssetId<ScatteringMedium>,
    atmosphere: (Mat4, Vec3, f32, f32),
}

// Bevy filters before Core3d writes this frame's raw sky. The first
// convolution after a change still reads the previous sky. Require a second
// pass before reuse, and measure travel from the actual source position.
struct History<K> {
    key: K,
    previous: Vec3,
    filtered: Option<Vec3>,
    skipped: u32,
}

impl<K: PartialEq> History<K> {
    fn can_reuse(slot: &mut Option<Self>, key: K, eye: Vec3) -> bool {
        let Some(h) = slot.as_mut().filter(|h| h.key == key) else {
            *slot = Some(Self {
                key,
                previous: eye,
                filtered: None,
                skipped: 0,
            });
            return false;
        };
        let source = std::mem::replace(&mut h.previous, eye);
        // Keep the entire reference kernel and map resolution. Bound the
        // source displacement even at a cut. The atmospheric basis uses
        // position and a world axis, never camera orientation. Temporal
        // still rejects its own image history independently at a cut.
        // Refresh after at most 2 s at 60 FPS even at rest.
        if h.skipped < 119
            && h.filtered.is_some_and(|origin| {
                (origin.y - source.y).abs() <= 4.0
                    && origin.distance_squared(source) <= 128.0 * 128.0
            })
        {
            h.skipped += 1;
            return true;
        }
        h.filtered = Some(source);
        h.skipped = 0;
        false
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn reuse(
    mut commands: Commands,
    race: Res<StaticRace>,
    probes: Query<
        (
            Entity,
            &RenderEnvironmentMap,
            &ExtractedView,
            &ExtractedAtmosphere,
        ),
        (
            With<super::Spatial>,
            With<AtmosphereProbeBindGroups>,
            With<GeneratorBindGroups>,
        ),
    >,
    suns: Query<&ExtractedDirectionalLight>,
    pipelines: Option<Res<GeneratorPipelines>>,
    cache: Res<PipelineCache>,
    mut history: Local<Option<History<Key>>>,
    mut reported: Local<bool>,
) {
    let (Ok((entity, map, view, sky)), Ok(sun), Some(p)) =
        (probes.single(), suns.single(), pipelines)
    else {
        *history = None;
        return;
    };
    if !race.0
        || cache.waiting_pipelines().next().is_some()
        || [
            p.downsample_first,
            p.downsample_second,
            p.copy,
            p.radiance,
            p.irradiance,
        ]
        .into_iter()
        .any(|id| cache.get_compute_pipeline(id).is_none())
    {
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
        sun: (sun.transform.back().as_vec3(), sun.color, sun.illuminance),
        medium: sky.medium,
        atmosphere: (
            sky.world_to_atmosphere,
            sky.ground_albedo,
            sky.inner_radius,
            sky.outer_radius,
        ),
    };
    if History::can_reuse(&mut history, key, view.world_from_view.translation()) {
        // Bevy 0.19 re-inserts these groups in PrepareBindGroups every frame,
        // even on a cache hit. Both convolution systems query them afterwards.
        // Leave the source, diffuse and specular textures bound to the view.
        commands.entity(entity).remove::<GeneratorBindGroups>();
        if !*reported {
            println!("metal_sky_cache active=true");
            *reported = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_sky_requires_two_passes_and_expires_even_at_rest() {
        let mut history = None;
        for key in [1, 2] {
            for frame in 0..122 {
                let skip = History::can_reuse(&mut history, key, Vec3::ZERO);
                assert_eq!(skip, (2..121).contains(&frame), "frame {frame}");
            }
        }
    }

    #[test]
    fn height_is_relative_to_the_filtered_cube_even_on_a_gradual_climb() {
        let mut history = None;
        for height in 0..=7 {
            let eye = Vec3::Y * height as f32;
            assert_eq!(
                History::can_reuse(&mut history, (), eye),
                matches!(height, 2..=5 | 7)
            );
        }
    }

    #[test]
    fn tracks_the_previous_raw_source_relative_to_the_last_filter() {
        let mut history = None;
        let mut skip = |eye| History::can_reuse(&mut history, (), eye);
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
