//! Light clustering only when there is something to cluster
//! (docs/PERFORMANCE.md "Light clustering and the OSD view (F661)").
//!
//! Bevy clusters point and spot lights, light probes and clustered decals per
//! 3D camera, every frame. grid-app has none of them unless the light-probe
//! reflections are on (`--reflections probe`, `scene_probe`); the sun is not
//! clustered. On the desktop Bevy clusters on the GPU, and that path rebuilds
//! its buffers and runs its passes for every camera even with nothing to
//! cluster (about 1 ms of the render thread for the main and the OSD camera).
//! So without probes the app clusters on the CPU, as Android always does, and
//! while nothing clusterable exists every camera's `ClusterConfig` is `None`,
//! which skips the CPU assignment and uploads an empty cluster grid. A light,
//! probe or decal appearing restores Bevy's default config the same frame.
//! The picture is unchanged: an empty cluster contributes nothing to shading.
//!
//! `GRID_LIGHT_CLUSTERS=bevy` keeps Bevy's clustering (comparisons).
use bevy::light::cluster::{ClusterConfig, GlobalClusterSettings};
use bevy::light::{ClusteredDecal, LightProbe, SimulationLightSystems};
use bevy::prelude::*;

pub fn install(app: &mut App, light_probes: bool) {
    if crate::dev::var("GRID_LIGHT_CLUSTERS").is_ok_and(|v| v == "bevy") {
        return;
    }
    if !light_probes {
        app.add_systems(Startup, |mut settings: ResMut<GlobalClusterSettings>| {
            settings.gpu_clustering = None;
        });
    }
    app.add_systems(
        PostUpdate,
        configure.before(SimulationLightSystems::AssignLightsToClusters),
    );
    install_unused(app);
}

/// Issue 102: whether this scene can show a point or spot light at all. While
/// it cannot, Bevy compiles the clustered light loops out of every lit shader
/// (`bevy::pbr::ClusteredLightsUnused`, fewer registers on Mali). The answer
/// is taken behind the loading cover and the pipeline warm-up, so its
/// pipelines compile there, and holds until the next cover: a light that
/// appears later never makes pipelines in the middle of a race (Bevy logs
/// `clustered_lights event=missed` instead). Lights count whether visible or
/// not: night lights wait for their hour, and they set their own visibility
/// every frame, so even the phone profile's `local_lights` switch does not
/// hide them (the issue 102 night check found them drawn on the phone).
/// `GRID_CLUSTERED_LIGHTS=keep` keeps the loops (reference).
///
/// Every point or spot light of the app is spawned while the app is built,
/// before its first frame, so the first decision sees it ([`PRODUCERS`]):
/// night lights (street lights and headlight beams of a night route), the
/// developer headlight pilot and the source projector. Each race is a new app
/// (a new process, or a new inner app of the one-window host), and restart,
/// flashback, replay, the pause menu and the cameras keep the race's entities
/// and only change visibility or intensity, which the decision ignores. A
/// light added later is reported as `clustered_lights event=late_light`, and
/// the test `every_light_producer_runs_before_the_first_frame` fails for a new
/// producer until it is listed here with its reason.
#[derive(Resource, Default)]
struct Unused {
    value: bool,
    decided: bool,
    late: bool,
}

/// The modules that create point or spot lights, all while the app is built.
#[cfg_attr(not(test), allow(dead_code))]
const PRODUCERS: [&str; 3] = ["night_lights.rs", "headlight_pilot.rs", "source_projector_present.rs"];

fn install_unused(app: &mut App) {
    if crate::dev::var("GRID_CLUSTERED_LIGHTS").is_ok_and(|v| v == "keep") {
        return;
    }
    app.init_resource::<Unused>().add_systems(PostUpdate, decide_unused);
    if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render
            .init_resource::<bevy::pbr::ClusteredLightsUnused>()
            .add_systems(bevy::render::ExtractSchedule, extract_unused);
    }
}

/// The scene's answer: no point or spot light entity at all.
fn unused(lights: usize) -> bool {
    lights == 0
}

/// Any point or spot light.
type LocalLight = Or<(With<PointLight>, With<SpotLight>)>;

fn decide_unused(
    lights: Query<(), LocalLight>,
    fade: Option<Res<crate::transition::Fade>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    mut state: ResMut<Unused>,
) {
    let covered = fade.is_some_and(|f| f.loading) || warmup.is_some_and(|w| !w.ready());
    if state.decided && !covered {
        if state.value && !state.late && !lights.is_empty() {
            // Not lit until the next cover; switching here would compile
            // pipelines in the middle of a race.
            error!("clustered_lights version=1 event=late_light lights={}", lights.iter().count());
            state.late = true;
        }
        return;
    }
    let value = unused(lights.iter().count());
    if value != state.value || !state.decided {
        println!("clustered_lights version=1 event=decided unused={value} covered={covered}");
    }
    state.value = value;
    state.decided = true;
}

fn extract_unused(
    state: bevy::render::Extract<Option<Res<Unused>>>,
    mut unused: ResMut<bevy::pbr::ClusteredLightsUnused>,
) {
    let value = bevy::pbr::ClusteredLightsUnused(state.as_ref().is_some_and(|s| s.value));
    if *unused != value {
        *unused = value;
    }
}

/// `None` for every 3D camera while the CPU clusters and nothing clusterable
/// exists, Bevy's default otherwise.
#[allow(clippy::type_complexity)]
fn configure(
    mut commands: Commands,
    settings: Option<Res<GlobalClusterSettings>>,
    clusterable: Query<
        (),
        Or<(
            With<PointLight>,
            With<SpotLight>,
            With<LightProbe>,
            With<ClusteredDecal>,
        )>,
    >,
    cameras: Query<(Entity, Option<&ClusterConfig>), With<Camera3d>>,
) {
    let cpu = settings.is_some_and(|s| s.gpu_clustering.is_none());
    let off = cpu && clusterable.is_empty();
    for (camera, config) in &cameras {
        let is_off = matches!(config, Some(ClusterConfig::None));
        if off != is_off {
            commands.entity(camera).insert(if off {
                ClusterConfig::None
            } else {
                ClusterConfig::default()
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clustered_loops_stay_with_any_light() {
        assert!(super::unused(0));
        assert!(!super::unused(1));
    }

    /// A light that appears after the cover never changes the answer, so it
    /// never makes pipelines in the middle of a race; the next cover takes it.
    #[test]
    fn clustered_light_answer_changes_only_under_a_cover() {
        use bevy::prelude::*;
        let mut app = App::new();
        app.init_resource::<super::Unused>().add_systems(Update, super::decide_unused);
        app.update();
        assert!(app.world().resource::<super::Unused>().value);
        app.world_mut().spawn(SpotLight::default());
        app.update();
        assert!(app.world().resource::<super::Unused>().value, "changed after the start");
        app.insert_resource(crate::transition::Fade::black(Some(crate::transition::Start::Race)));
        app.update();
        assert!(!app.world().resource::<super::Unused>().value, "the cover takes the light");
    }

    /// Only the listed modules create point or spot lights (outside tests), so
    /// a new producer has to state how its light reaches the decision.
    #[test]
    fn every_light_producer_runs_before_the_first_frame() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("light_clusters.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.split("#[cfg(test)]").next().unwrap();
                if ["PointLight {", "SpotLight {", "PointLight::default()", "SpotLight::default()"]
                    .iter()
                    .any(|p| code.contains(p))
                {
                    found.push(path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        found.sort();
        let mut listed = super::PRODUCERS.map(String::from).to_vec();
        listed.sort();
        assert_eq!(found, listed, "a new light producer: check that it runs before the first frame and list it");
    }
}
