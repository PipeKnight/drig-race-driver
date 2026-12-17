//! Optional DLAA and DLSS Super Resolution through Bevy's pinned DLSS integration.
//! Main camera only. Unsupported Vulkan devices/SDKs retain SMAA Ultra.
use bevy::{
    anti_alias::{
        AntiAliasPlugin,
        contrast_adaptive_sharpening::CasPlugin,
        dlss::{
            Dlss, DlssInitPlugin, DlssPerfQualityMode, DlssProjectId, DlssSuperResolutionSupported,
        },
        fxaa::FxaaPlugin,
        smaa::SmaaPlugin,
        taa::TemporalAntiAliasPlugin,
    },
    app::PluginGroupBuilder,
    asset::uuid::Uuid,
    camera::MainPassResolutionOverride,
    core_pipeline::prepass::ViewPrepassTextures,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        view::{ExtractedView, ViewTarget},
    },
};
use super::graphics::NativeAaMode;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[path = "native_background.rs"]
mod background;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BackgroundComposed;

// Stable authored project UUID for NGX's custom-engine API; not a registered
// NVIDIA numeric application ID. No account credential or SDK asset is embedded.
const PROJECT_ID: u128 = 0x759b77c4_fa84_41d7_912d_542fe95449cf;
struct ProjectIdentity;
impl Plugin for ProjectIdentity {
    fn build(&self, app: &mut App) {
        app.insert_resource(DlssProjectId(Uuid::from_u128(PROJECT_ID)));
    }
}
struct StandardAntiAlias;

impl Plugin for StandardAntiAlias {
    fn build(&self, app: &mut App) {
        app.add_plugins((FxaaPlugin, SmaaPlugin, TemporalAntiAliasPlugin, CasPlugin));
    }
}

/// Configure the shared renderer for menus and races before it initializes.
pub fn plugins(plugins: PluginGroupBuilder, scene: bool) -> PluginGroupBuilder {
    if !scene || !runtime_available() {
        // Bevy's AntiAliasPlugin itself adds the DLSS render plugin. Replace
        // the parent while keeping the four standard techniques in place.
        return plugins
            .disable::<DlssInitPlugin>()
            .disable::<AntiAliasPlugin>()
            .add_before::<AntiAliasPlugin>(StandardAntiAlias);
    }
    plugins.add_before::<DlssInitPlugin>(ProjectIdentity)
}

#[test]
fn interface_plugin_group_keeps_standard_aa_without_dlss() {
    use bevy::app::PluginGroup;

    let group = plugins(DefaultPlugins.build(), false);
    assert!(!group.enabled::<DlssInitPlugin>());
    assert!(!group.enabled::<AntiAliasPlugin>());
    assert!(group.enabled::<StandardAntiAlias>());
}

#[cfg(target_os = "windows")]
pub(crate) fn runtime_available() -> bool {
    const DLL: &str = "nvngx_dlss.dll";
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name(DLL).is_file())
        || std::env::var_os("DLSS_SDK").is_some_and(|sdk| {
            std::path::PathBuf::from(sdk)
                .join("lib/Windows_x86_64/rel")
                .join(DLL)
                .is_file()
        })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn runtime_available() -> bool {
    true
}

#[derive(Component, Clone, ExtractComponent)]
pub(super) struct DlaaView;
#[derive(Resource, Clone, ExtractResource)]
pub struct State {
    ready: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    forced_history_reset: Arc<AtomicBool>,
}
impl State {
    pub fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}
pub fn install(app: &mut App, rendered: bool, requested: Option<NativeAaMode>) {
    if rendered {
        app.add_systems(PreStartup, resolve_aa);
    }
    if rendered && requested == Some(NativeAaMode::Dlaa) && background_enabled() {
        background::install(app);
    }
    if rendered
        && requested.is_some()
        && runtime_available()
        && crate::dev::var("GRID_NATIVE_THIN_COMPANIONS").as_deref() != Ok("0")
    {
        crate::native_thin_geometry::install(app);
    }
    app.insert_resource(State {
        ready: Arc::new(AtomicBool::new(true)),
        failed: Arc::default(),
        forced_history_reset: Arc::default(),
    })
    .add_plugins((
        ExtractComponentPlugin::<DlaaView>::default(),
        ExtractResourcePlugin::<State>::default(),
    ))
    .add_systems(PostStartup, activate)
    .add_systems(
        PostUpdate,
        reset_on_cut.after(bevy::transform::TransformSystems::Propagate),
    );
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, report_prepared.in_set(RenderSystems::Cleanup));
    }
}
fn background_enabled() -> bool {
    crate::dev::var("GRID_NATIVE_BACKGROUND_RECOVERY").as_deref() != Ok("off")
}

fn resolve_aa(
    mut settings: ResMut<super::graphics::Settings>,
    supported: Option<Res<DlssSuperResolutionSupported>>,
) {
    if let Some(mode) = settings.native_aa_mode()
        && supported.is_none()
    {
        // Resolve support before Startup derives camera attachments and materials.
        settings.anti_aliasing = 1;
        println!(
            "{} requested=true supported=false effective=smaa reason=runtime-sdk-or-device-unavailable",
            mode.log_label()
        );
    }
}

#[test]
fn effective_aa_is_resolved_before_scene_setup() {
    let native_cases = NativeAaMode::ALL.into_iter().flat_map(|mode| {
        let id = mode as u8;
        [(id, false, 1), (id, true, id)]
    });
    let cases = native_cases.chain([(0, false, 0), (1, false, 1), (2, false, 2)]);
    for (requested, supported, expected) in cases {
        let mut app = App::new();
        app.insert_resource(super::graphics::Settings {
            anti_aliasing: requested,
            ..default()
        });
        if supported {
            app.insert_resource(DlssSuperResolutionSupported);
        }
        app.add_systems(PreStartup, resolve_aa);
        app.world_mut().run_schedule(PreStartup);
        assert_eq!(
            app.world().resource::<super::graphics::Settings>().anti_aliasing,
            expected
        );
    }
}

fn activate(
    mut commands: Commands,
    settings: Res<super::graphics::Settings>,
    supported: Option<Res<DlssSuperResolutionSupported>>,
    state: Res<State>,
    views: Query<Entity, With<super::ViewerCamera>>,
) {
    let Some(mode) = settings.native_aa_mode().filter(|_| supported.is_some()) else {
        return;
    };
    state.forced_history_reset.store(settings.dlaa_reset_every_frame, Ordering::Release);
    for entity in &views {
        state.ready.store(false, Ordering::Release);
        let mut view = commands.entity(entity);
        view.insert(Dlss {
            perf_quality_mode: mode.ngx_mode(),
            reset: true,
            ..default()
        });
        if mode == NativeAaMode::Dlaa {
            // Only the background correction still requires 1:1 coverage.
            view.insert(DlaaView);
            if background_enabled() {
                view.insert(bevy::core_pipeline::prepass::DepthPrepassDoubleBuffer);
            }
            println!("graphics_dlaa requested=true supported=true effective=dlaa native_resolution=true sharpening=false dispatch_verified=false");
        } else {
            println!(
                "{} requested=true supported=true effective={} dispatch_verified=false",
                mode.log_label(),
                mode.argument()
            );
        }
    }
}
fn report_prepared(
    state: Res<State>,
    views: Query<
        (
            &ExtractedView,
            &MainPassResolutionOverride,
            &ViewPrepassTextures,
            &Dlss,
            &bevy::render::camera::MipBias,
            &ViewTarget,
        ),
    >,
    mut previous: Local<Option<(NativeAaMode, UVec2, UVec2)>>,
) {
    for (view, resolution, prepass, dlss, mip_bias, target) in &views {
        let output = UVec2::new(view.viewport.z, view.viewport.w);
        let input = resolution.0;
        let Some(mode) = from_ngx(dlss.perf_quality_mode) else {
            continue;
        };
        let label = mode.log_label();
        let forced_history_reset = state.forced_history_reset.load(Ordering::Acquire);
        let depth = prepass.depth.as_ref().map(|value| value.texture.texture.size());
        let motion = prepass.motion_vectors.as_ref().map(|value| value.texture.texture.size());
        if (forced_history_reset && !dlss.reset)
            || !valid_extents(mode, input, output)
            || !depth.is_some_and(|extent| extent.width >= input.x && extent.height >= input.y)
            || !motion.is_some_and(|extent| extent.width >= input.x && extent.height >= input.y)
        {
            if !state.failed.swap(true, Ordering::AcqRel) {
                eprintln!("{label} prepared=false input={input:?} output={output:?} reason=invalid-resolution-or-prepass");
            }
            return;
        }
        if *previous != Some((mode, input, output)) {
            println!(
                "{label} prepared=true input={}x{} output={}x{} depth=true motion=true mip_bias={} history_reset={} forced_history_reset={} scope=context-and-completed-render-schedule-not-gpu-readback",
                input.x, input.y, output.x, output.y, mip_bias.0, dlss.reset, forced_history_reset
            );
            if mode != NativeAaMode::Dlaa {
                println!("{label} attachments colour={:?} depth={depth:?} motion={motion:?} viewport={:?}", target.main_texture().size(), view.viewport);
            }
            *previous = Some((mode, input, output));
        }
        state.ready.store(true, Ordering::Release);
    }
}

impl NativeAaMode {
    fn ngx_mode(self) -> DlssPerfQualityMode {
        match self {
            Self::Dlaa => DlssPerfQualityMode::Dlaa,
            Self::Quality => DlssPerfQualityMode::Quality,
            Self::Balanced => DlssPerfQualityMode::Balanced,
            Self::Performance => DlssPerfQualityMode::Performance,
            Self::UltraPerformance => DlssPerfQualityMode::UltraPerformance,
        }
    }
}

pub(super) fn from_ngx(quality: DlssPerfQualityMode) -> Option<NativeAaMode> {
    NativeAaMode::ALL.into_iter().find(|mode| mode.ngx_mode() == quality)
}

pub(super) fn valid_extents(mode: NativeAaMode, input: UVec2, output: UVec2) -> bool {
    input.min_element() > 0
        && if mode == NativeAaMode::Dlaa {
            input == output
        } else {
            input.x < output.x && input.y < output.y
        }
}

#[test]
fn super_resolution_modes_use_reduced_extents_and_dlaa_keeps_native_size() {
    let output = UVec2::new(1921, 1081);
    let input = UVec2::new(1281, 721);
    let modes = [
        (NativeAaMode::Quality, DlssPerfQualityMode::Quality),
        (NativeAaMode::Balanced, DlssPerfQualityMode::Balanced),
        (NativeAaMode::Performance, DlssPerfQualityMode::Performance),
        (
            NativeAaMode::UltraPerformance,
            DlssPerfQualityMode::UltraPerformance,
        ),
    ];
    for (mode, sdk_mode) in modes {
        assert_eq!(mode.ngx_mode(), sdk_mode);
        assert_eq!(from_ngx(sdk_mode), Some(mode));
        assert!(valid_extents(mode, input, output));
        assert!(!valid_extents(mode, output, output));
        assert!(!valid_extents(mode, UVec2::new(input.x, output.y), output));
        assert!(!valid_extents(mode, output, input));
        assert!(!valid_extents(mode, UVec2::ZERO, output));
    }
    assert!(valid_extents(NativeAaMode::Dlaa, output, output));
    assert!(!valid_extents(NativeAaMode::Dlaa, input, output));
}

#[derive(Default)]
struct History {
    tick: u64,
    view: String,
    translation: Vec3,
    rotation: Quat,
    output_size: Option<UVec2>,
}
fn reset_on_cut(
    settings: Res<super::graphics::Settings>,
    driving: Option<Res<super::Driving>>,
    cameras: Option<Res<super::camera::Cameras>>,
    mut views: Query<(&Camera, &GlobalTransform, &mut Dlss), With<super::ViewerCamera>>,
    mut previous: Local<Option<History>>,
) {
    let Ok((camera, transform, mut dlss)) = views.single_mut() else {
        return;
    };
    if settings.dlaa_reset_every_frame {
        if previous.is_none() {
            println!("graphics_dlaa diagnostic_history_reset_every_frame=true scope=bounded-scripted-capture-not-playable-fix");
        }
        dlss.reset = true;
    }
    let tick = driving.map_or(0, |d| d.runtime.ticks);
    let view = cameras.map_or_else(String::new, |c| c.ident().to_owned());
    let output_size = camera.physical_viewport_size();
    let camera = transform.compute_transform();
    if let Some(old) = previous.as_ref() {
        let cut = tick < old.tick
            || view != old.view
            || output_size != old.output_size
            || camera.translation.distance(old.translation) > 25.
            || camera.rotation.angle_between(old.rotation).abs() > 1.2;
        if cut {
            dlss.reset = true;
            let label = settings
                .native_aa_mode()
                .map_or("graphics_dlaa", NativeAaMode::log_label);
            println!("{label} history_reset=true tick={tick} view={view}");
        }
    }
    *previous = Some(History {
        tick,
        view,
        translation: camera.translation,
        rotation: camera.rotation,
        output_size,
    });
}
