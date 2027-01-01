//! The Bevy plugins of each kind of run (`--headless`, an offscreen `--render` capture, a window), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// Bevy's plugins and the run loop for the app's kind of run: `--headless`
/// without a renderer, an offscreen capture to `output`, or a window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_run_plugins(
    app: &mut App,
    headless: bool,
    output: Option<PathBuf>,
    drive: bool,
    render_fps: Option<u32>,
    root: &Path,
    route: &Route,
    graphics_audit_cfg: &mut Option<graphics_audit::Config>,
    motion_sequence: Option<motion_capture::Config>,
    graphics: &graphics::Settings,
    drive_ticks: Option<u64>,
    render_fixed_step: bool,
    from_menu: bool,
    hosted: bool,
    profile: &settings::Settings,
    garage_menu: Option<garage_world::HostedMenu>,
    in_hosted_garage: bool,
    career_result: &Option<PathBuf>,
    garage_camera: &Option<garage_world::GarageCamera>,
) -> Result<(), Box<dyn std::error::Error>> {
    if headless {
        if drive && let Some(cine) = cine::Cine::from_env(None, true)? {
            app.insert_resource(cine);
        }
        // The app's own simulation without a window, GPU or audio: the
        // renderer is never created (no wgpu backend) and every frame
        // advances exactly one fixed tick, as fast as the CPU allows.
        app.add_plugins(with_profile(without_device(), false))
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)),
        ))
        .add_systems(FixedLast, headless_exit)
        // Presentation systems that need the renderer's resources are
        // skipped (each distinct error is logged once); the simulation
        // systems need none.
        .set_error_handler(headless_error);
        println!("drive_headless version=1 dt={}", grid_tools::source_vehicle::DELTA);
    } else if let Some(path) = output {
        crate::shader_errors::capture_run();
        if drive && let Some(cine) = cine::Cine::from_env(render_fps, false)? {
            app.insert_resource(cine)
                .add_systems(First, cine::pace.before(bevy::time::TimeSystems))
                .add_systems(PostUpdate, cine::shoot.before(bevy::transform::TransformSystems::Propagate))
                .add_systems(RunFixedMainLoop, shown_alpha.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
        }
        if drive && let Some(audit) = route_audit::Audit::from_env(
            grid_tools::lap_progress::load_route(root, route).ok().map(|p| p.progress.total_distance),
        )? {
            app.insert_resource(audit)
                .add_systems(PostUpdate, route_audit::shoot.before(bevy::transform::TransformSystems::Propagate));
        }
        if let Some(config) = graphics_audit_cfg.take().filter(|c| c.points > 0) {
            graphics_audit::install(app, root, route, config)?;
        }
        if let Some(config) = motion_sequence {
            motion_capture::install(
                app,
                config,
                &path,
                render_fps,
                drive_ticks,
                (graphics.width, graphics.height),
            )?;
        }
        let synchronous = !pipeline_warmup::capture_async();
        println!("capture_pipeline_compilation synchronous={synchronous} scope=offscreen-only");
        app.add_plugins(start_watch::around(with_profile(
            DefaultPlugins
                // A capture's frame counter must not outrun background shader
                // compilation. Interactive windows keep Bevy's async default.
                .set(bevy::render::RenderPlugin {
                    render_creation: texture_upload::render_creation(),
                    synchronous_pipeline_compilation: synchronous,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
            true,
        )))
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(Capture {
            path,
            target: None,
            frames: 0,
            requested: false,
            started: Instant::now(),
        })
        .add_systems(Update, capture);
        if render_fixed_step {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)),
            ));
            println!(
                "capture_fixed_step=true dt={} scope=offscreen-only",
                grid_tools::source_vehicle::DELTA
            );
        }
        if let Some(fps) = render_fps {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(1. / f64::from(fps)),
            ));
            println!("capture_render_clock virtual_fps={fps} measured_display_fps=false");
            // A film above 60 frames a second shows the places between the ticks,
            // as the window does.
            if drive && dev::var_os("GRID_CAPTURE_BETWEEN").is_some_and(|v| v == "1") {
                app.add_systems(RunFixedMainLoop, shown_alpha.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
            }
        }
    } else {
        // A race the front end's supervisor started opens the way the
        // player's window preferences say (row 147); others as before.
        let (window_mode, window_size) = if from_menu && !hosted {
            profile.window_shape((graphics.width, graphics.height))
        } else {
            (bevy::window::WindowMode::Windowed, (graphics.width, graphics.height))
        };
        let plugins = with_profile(
            DefaultPlugins
                .set(bevy::render::RenderPlugin {
                    render_creation: texture_upload::render_creation(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(transition::window(app, Window {
                         title: if garage_menu == Some(garage_world::HostedMenu::MainAndCareer) {
                             "DRIG - Career"
                         } else if in_hosted_garage {
                             "DRIG"
                        } else if drive {
                            "GRID independent driving prototype"
                        } else {
                            "GRID independent static resource viewer"
                        }
                        .into(),
                        resolution: window_size.into(),
                        mode: window_mode,
                        // [video] present_mode / frame_latency (default Bevy's Fifo, wgpu's 2).
                        present_mode: profile.present_mode.unwrap_or_default(),
                        desired_maximum_frame_latency: profile.frame_latency,
                        ..default()
                    })),
                    // Hosted: the front end's window stays when a race ends.
                    exit_condition: if hosted {
                        ExitCondition::DontExit
                    } else {
                        ExitCondition::OnAllClosed
                    },
                    ..default()
                }),
             !in_hosted_garage,
        );
        let plugins = start_watch::around(plugins);
        let plugins = if hosted {
            let gpu = if in_hosted_garage { front_end_host::Gpu::Ui } else { front_end_host::Gpu::Race };
            front_end_host::hosted(plugins, gpu)
        } else { plugins };
        #[cfg(target_os = "macos")]
        let plugins = if hosted { plugins } else { plugins.disable::<bevy::gilrs::GilrsPlugin>() };
        // Diagnostics GRID_MENU_LOOPS (front_end_host.rs): the scripted race
        // ends at its tick limit and goes back to the menu, as headless.
        if hosted && drive && career_result.is_none() && crate::dev::var_os("GRID_MENU_LOOPS").is_some() {
            app.add_systems(FixedLast, headless_exit);
        }
        // GRID_AUDIO=off: silent research runs (frame_pacing.rs).
        app.add_plugins(if frame_pacing::audio_off() {
            plugins.disable::<bevy::audio::AudioPlugin>()
        } else {
            plugins
        });
        #[cfg(target_os = "macos")]
        if !hosted {
            macos_pad::install(app);
        }
        if !drive && garage_camera.is_none() {
            app.add_systems(Update, update_orbit);
        }
        // [video] render_height: the 3D view renders at most that many rows
        // and is stretched over the window; Android default auto (480-720
        // rows by the frame time).
        render_scale::install(app, profile);
        // GRID_WINDOW_TICKS_PER_FRAME (frame_pacing.rs): a fixed clock.
        if let Some(ticks) = crate::dev::var("GRID_WINDOW_TICKS_PER_FRAME").ok().and_then(|v| v.parse::<u32>().ok()) {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA)) * ticks,
            ));
        }
        // GRID_AA_PROBE: the main view's SMAA Ultra swapped for another
        // technique, to time each one on one executable (rows 420 and 466).
        aa_probe::install(app);
        material_census::install(app);
        // [video] refresh_pacing: frames paced to an even share of the
        // display's refresh, under Android's fixed cap (refresh_pace.rs).
        refresh_pace::install(app, profile.video_refresh_pacing(), android_cap(profile), profile.video_fps_limit());
        rest_pace::install(app);
        // Window size from the native surface, optional refresh-rate hint.
        #[cfg(target_os = "android")]
        android_display::install(app, profile.video_refresh_hz());
    }
    Ok(())
}

/// Bevy's plugins; with the `profile` feature its log plugin also carries the
/// per-system span profile (docs/PERFORMANCE.md "Phone bisection").
pub(crate) fn with_profile(
    plugins: bevy::app::PluginGroupBuilder,
    _temporal_scene: bool,
) -> bevy::app::PluginGroupBuilder {
    // Every app the game opens uploads its BC textures on the path its own
    // device takes (GitHub issue 102).
    let plugins = plugins.add(texture_upload::UploadPlugin);
    // A lost GPU device ends the game with one clear line and exit code 30
    // instead of a render-thread panic (backlog row 168).
    let plugins = plugins.add(crate::gpu_loss::GpuLossPlugin);
    let plugins = plugins.add(crate::shader_errors::ShaderErrorsPlugin);
    let plugins = crate::unused_plugins::without(plugins);
    #[cfg(feature = "dlaa")]
    let plugins = native_dlaa::plugins(plugins, _temporal_scene);
    #[cfg(feature = "profile")]
    let plugins = plugins.set(bevy::log::LogPlugin {
        custom_layer: |_| Some(Box::new(span_profile::SpanProfile)),
        ..default()
    });
    plugins
}

/// Bevy's plugins without a window, a graphics device (no wgpu backend, so the renderer is never
/// created) and sound: for the headless simulation and for the test that compiles the shaders.
pub(crate) fn without_device() -> bevy::app::PluginGroupBuilder {
    DefaultPlugins
        .set(bevy::render::RenderPlugin {
            render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(bevy::render::settings::WgpuSettings {
                backends: None,
                ..default()
            })),
            ..default()
        })
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .disable::<WinitPlugin>()
        .disable::<bevy::audio::AudioPlugin>()
}
