//! The command line of a race or viewer scene over its settings file, moved out of `scene_app`
//! in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The scene options after the settings file and the command line;
/// `scene_app` takes them apart into the locals its body uses.
pub(crate) struct SceneArgs {
    pub(crate) root: Option<PathBuf>,
    pub(crate) route: Route,
    pub(crate) player_car: CarModel,
    pub(crate) opponent_cars: Option<Vec<CarModel>>,
    pub(crate) series: Option<String>,
    pub(crate) car_chosen: bool,
    pub(crate) wanted_livery: usize,
    pub(crate) wanted_hero_livery: bool,
    pub(crate) series_liveries: Vec<Option<usize>>,
    pub(crate) opponent_names: Option<Vec<String>>,
    pub(crate) opponent_drivers: Vec<Option<i32>>,
    pub(crate) race_points: Option<Vec<i32>>,
    pub(crate) car_classes: Vec<String>,
    pub(crate) driver_aids: grid_tools::source_vehicle::assists::Assists,
    pub(crate) input_settings: input::Settings,
    pub(crate) ai_settings: grid_tools::ai_pacing::Settings,
    pub(crate) output: Option<PathBuf>,
    pub(crate) garage_phase: Option<i32>,
    pub(crate) lod: String,
    pub(crate) track: bool,
    pub(crate) include_batches: bool,
    pub(crate) from_menu: bool,
    pub(crate) career_result: Option<PathBuf>,
    pub(crate) reference: bool,
    pub(crate) collision: bool,
    pub(crate) start_view: bool,
    pub(crate) eye: Option<Vec3>,
    pub(crate) target: Option<Vec3>,
    pub(crate) drive: bool,
    pub(crate) audio_check: bool,
    pub(crate) graphics: graphics::Settings,
    pub(crate) automatic_aa: bool,
    pub(crate) graphics_choice: Option<graphics::Preset>,
    pub(crate) grade_choice: Option<bool>,
    pub(crate) source_haze: bool,
    pub(crate) sun_authored: bool,
    pub(crate) reflection_calibration: bool,
    pub(crate) geometry_pixel: Option<Vec2>,
    pub(crate) render_fixed_step: bool,
    pub(crate) headless: bool,
    pub(crate) render_fps: Option<u32>,
    pub(crate) capture_orbit_rate: Option<f32>,
    pub(crate) window_phase_target: Option<window_phase_audit::Target>,
    pub(crate) window_sort_current: bool,
    pub(crate) window_sort_explicit: bool,
    pub(crate) car_transparent_sort: bool,
    pub(crate) smoke_order: tyre_smoke::SmokeOrder,
    pub(crate) skid_order: skid_marks::OrderMode,
    pub(crate) ground_skid_pass: ground_skid_pass::Mode,
    pub(crate) skid_reflectance: Option<f32>,
    pub(crate) motion_phase_map: bool,
    pub(crate) motion_phase_profile: Option<smoke_pilot::Profile>,
    pub(crate) smoke_ct: smoke_ct_neutral::Mode,
    pub(crate) smoke_boundary: smoke_boundary::Mode,
    pub(crate) smoke_policy_explicit: bool,
    pub(crate) native_smoke_arm: Option<native_smoke::Arm>,
    pub(crate) native_smoke_data_dir_explicit: bool,
    pub(crate) lamp_signals_explicit: bool,
    pub(crate) native_smoke_capture_profile: Option<native_smoke::CaptureProfile>,
    pub(crate) native_smoke_script_flags: native_smoke::ScriptFlags,
    pub(crate) crowd_preview: crowd_preview::Mode,
    pub(crate) crowd_actor_context: Option<String>,
    pub(crate) crowd_actor_target: Option<String>,
    pub(crate) crowd_bank_coordinate: Option<String>,
    pub(crate) crowd_actor_performance: Option<String>,
    pub(crate) crowd_actor_draw: Option<String>,
    pub(crate) crowd_flash_preview: flash_preview::Mode,
    pub(crate) foundation_front: foundation_front::Mode,
    pub(crate) foundation_backing: foundation_backing::Mode,
    pub(crate) smoke_compositor: smoke_compositor::Mode,
    pub(crate) oit_capacity_target: Option<window_phase_audit::Target>,
    pub(crate) window_transition_script: Option<window_transitions::Script>,
    pub(crate) motion_sequence: Option<motion_capture::Config>,
    pub(crate) temporal_audit_tick: Option<u64>,
    pub(crate) temporal_colour_tick: Option<u64>,
    pub(crate) temporal_centre: Option<Vec2>,
    pub(crate) texture_override_path: Option<PathBuf>,
    pub(crate) surface_rgb_override: Option<PathBuf>,
    pub(crate) surface_specular_explicit: bool,
    pub(crate) paint_response_explicit: bool,
    pub(crate) trial_laps: Option<u32>,
    pub(crate) drive_ticks: Option<u64>,
    pub(crate) float_audit_out: Option<PathBuf>,
    pub(crate) graphics_audit_cfg: Option<graphics_audit::Config>,
    pub(crate) graphics_audit_points: usize,
    pub(crate) body_contacts: Option<settings::Private>,
    pub(crate) body_events: Option<settings::Private>,
    pub(crate) deformation: Option<settings::Private>,
    pub(crate) discipline: Option<String>,
    pub(crate) opponents: Option<usize>,
    pub(crate) grid_position: Option<usize>,
    pub(crate) ai_characteristics: Option<PathBuf>,
    pub(crate) scripted: grid_tools::source_vehicle::Controls,
    pub(crate) handbrake_from: Option<u64>,
    /// A race with another program (`crate::online`).
    pub(crate) online: Option<grid_tools::net_session::Side>,
}

/// The settings file's scene options with the command line `args` over them;
/// `None` after `--help`.
pub(crate) fn parse(
    args: Vec<String>,
    profile: &settings::Settings,
) -> Result<Option<SceneArgs>, Box<dyn std::error::Error>> {
    let mut root = profile.root.clone();
    let mut route = match &profile.route {
        Some(path) => Route::new(path)?,
        None => Route::default(),
    }
    .with_subroute(profile.subroute.unwrap_or(0))?;
    let mut player_car = match &profile.car {
        Some(stem) => CarModel::new(stem)?,
        None => CarModel::default(),
    };
    let mut opponent_cars = profile
        .opponent_cars
        .as_deref()
        .map(CarModel::list)
        .transpose()?;
    let mut series = profile.series.clone();
    let mut car_chosen = profile.car.is_some();
    let mut wanted_livery = profile.livery.unwrap_or(0);
    let mut wanted_hero_livery = profile.livery_hero;
    // Opponent k's livery package in a series event (docs/SERIES.md).
    let series_liveries: Vec<Option<usize>> = profile
        .opponent_liveries
        .as_ref()
        .map(|v| v.iter().map(|&i| Some(i)).collect())
        .unwrap_or_default();
    let opponent_names = profile.opponent_names.clone();
    // Opponent k's `driver.id` (0 none) for the race engineer: the career field's, or a series
    // event's (docs/SPEECH_AUDIO_RESEARCH.md §15). Other races have no drivers.
    let opponent_drivers: Vec<Option<i32>> = profile
        .opponent_drivers
        .as_ref()
        .map(|v| v.iter().map(|&d| (d > 0).then_some(d)).collect())
        .unwrap_or_default();
    let race_points = profile.points.clone();
    // A Le Mans Series race's class name keys by car (results Class column).
    let car_classes: Vec<String> = Vec::new();
    let mut driver_aids = profile.assists()?;
    let mut input_settings = profile.input()?;
    let mut ai_settings = profile.ai()?;
    let mut output = None;
    let mut garage_phase = None;
    let mut lod = String::from("LOD0_");
    let mut track = false;
    let mut include_batches = false;
    let mut from_menu = false;
    let mut career_result: Option<PathBuf> = None;
    let mut reference = false;
    let mut collision = false;
    let mut start_view = false;
    let mut eye = None;
    let mut target = None;
    let mut drive = profile.drive;
    let mut audio_check = false;
    // The `[graphics]` options (row 92) set the defaults; `[video] shadows`
    // and the command-line flags below win.
    let options = profile.graphics_options.knobs();
    let shadows = profile.shadows.or(options.shadows);
    let mut graphics = graphics::Settings {
        shadow_quality: shadows
            .unwrap_or_else(|| shadow_layout::Quality::default_for(mobile::enabled())),
        shadow_chosen: shadows.is_some(),
        ..default()
    };
    options.apply(&mut graphics);
    let mut automatic_aa = profile.anti_aliasing.is_none() && !options.anti_aliasing_off;
    if let Some(code) = profile_anti_aliasing(profile.anti_aliasing, &options) {
        graphics.anti_aliasing = code;
    }
    if profile.graphics_options != crate::graphics_options::Choice::default() {
        println!("{}", options.log_line(&profile.graphics_options));
    }
    let mut graphics_choice = None;
    let mut grade_choice = None;
    let mut source_haze = false;
    let mut sun_authored = false;
    let mut reflection_calibration = false;
    let mut geometry_pixel = None;
    let mut render_fixed_step = false;
    let mut headless = false;
    let mut render_fps = None;
    let mut capture_orbit_rate = None;
    let mut window_phase_target = None;
    let mut window_sort_current = false;
    let mut window_sort_explicit = false;
    let mut car_transparent_sort = false;
    let mut smoke_order = tyre_smoke::SmokeOrder::Groups;
    let mut skid_order = skid_marks::OrderMode::Off;
    let mut ground_skid_pass = ground_skid_pass::Mode::Off;
    let mut skid_reflectance = None;
    let mut motion_phase_map = false;
    let mut motion_phase_profile = None;
    let mut smoke_ct = smoke_ct_neutral::Mode::Off;
    let mut smoke_boundary = smoke_boundary::Mode::Off;
    let mut smoke_policy_explicit=false;
    let mut native_smoke_arm: Option<native_smoke::Arm> = None;
    let mut native_smoke_data_dir_explicit = false;
    let mut lamp_signals_explicit = false;
    let mut native_smoke_capture_profile = None;
    let mut native_smoke_script_flags = native_smoke::ScriptFlags::default();
    let mut crowd_preview = crowd_preview::Mode::Off;
    let mut crowd_actor_context:Option<String>=None;
    let mut crowd_actor_target:Option<String>=None;
    let mut crowd_bank_coordinate:Option<String>=None;
    let mut crowd_actor_performance:Option<String>=None;
    let mut crowd_actor_draw:Option<String>=None;
    let mut crowd_flash_preview = flash_preview::Mode::Off;
    let mut foundation_front = foundation_front::Mode::Off;
    let mut foundation_backing = foundation_backing::Mode::Off;
    let mut smoke_compositor = smoke_compositor::Mode::Off;
    let mut oit_capacity_target = None;
    let mut window_transition_script = None;
    let mut motion_sequence = None;
    let mut temporal_audit_tick = None;
    let mut temporal_colour_tick = None;
    let mut temporal_centre = None;
    let mut texture_override_path = None;
    let mut surface_rgb_override = None;
    let mut surface_specular_explicit = false;
    let mut paint_response_explicit = false;
    let mut trial_laps = profile.laps;
    let mut drive_ticks = None;
    let mut float_audit_out: Option<PathBuf> = None;
    let mut graphics_audit_cfg: Option<graphics_audit::Config> = None;
    let mut graphics_audit_points = 24usize;
    let mut body_contacts = profile.body_contacts.clone();
    let mut body_events = profile.body_events.clone();
    let mut deformation = profile.deformation.clone();
    let mut discipline = profile.discipline.clone();
    let mut opponents = profile.opponents;
    let mut grid_position = profile.grid_position;
    // A settings-file table is optional: used when the private file exists.
    let mut ai_characteristics = profile.ai_characteristics.clone().filter(|p| p.is_file());
    let mut scripted = grid_tools::source_vehicle::Controls::default();
    let mut handbrake_from = None;
    let mut online = match &profile.online {
        Some((host, address)) => Some(grid_tools::net_session::Side::parse(*host, address)?),
        None => None,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        native_smoke_script_flags.note_arg(&arg);
        smoke_policy_explicit |= smoke_boundary::explicit_policy_arg(&arg);
        match arg.as_str() {
            // Already read by settings::load.
            // Already read by settings::load (player.rs overrides).
            // The settings have both too; a capture reads only these.
            "--light-shafts" => {
                graphics.light_shafts = args.next().as_deref().and_then(picture::Shafts::parse)
                    .ok_or("--light-shafts needs original, 0.25, 0.5 or 1")?;
            }
            "--mist" => {
                graphics.mist = args.next().as_deref().and_then(picture::Shafts::parse)
                    .ok_or("--mist needs original, 0.25, 0.5 or 1")?;
            }
            "--render-height" | "--quality" => {
                args.next();
            }
            // The window mode (a supervised front end's race, row 147).
            "--fullscreen" | "--windowed" => {}
            // Read before the scene (settings::load_race).
            replay::file::FLAG => {
                args.next().ok_or("--saved-replay needs a file")?;
            }
            "--settings" | "--data-dir" => {
                if arg == "--data-dir" { native_smoke_data_dir_explicit = true; }
                args.next();
            }
            "--drive" => drive = true,
            // Started by the event menu: leaving the event goes back to it.
            "--from-menu" => from_menu = true,
            // A career race: its result goes to this file (career_screen.rs).
            "--career-result" => {
                career_result = Some(PathBuf::from(args.next().ok_or("missing career result path")?));
            }
            "--audio-check" => audio_check = true,
            "--graphics" => {
                graphics_choice = Some(graphics::Preset::parse(
                    &args.next().ok_or("missing graphics preset")?,
                )?);
            }
            "--resolution" => graphics.resolution(&args.next().ok_or("missing resolution")?)?,
            "--clearcoat-prepass" => {
                graphics.clearcoat_prepass_fix = match args.next().as_deref() {
                    Some("fixed") => true,
                    Some("stock") => false,
                    _ => return Err("--clearcoat-prepass needs fixed or stock".into()),
                }
            }
            "--normal-detail" => {
                graphics.tread_normals = match args.next().as_deref() {
                    Some("off") => false,
                    Some("tread") => true,
                    _ => return Err("--normal-detail needs off or tread".into()),
                }
            }
            "--car-materials" => {
                graphics.layered_car = match args.next().as_deref() {
                    Some("legacy") => false,
                    Some("layered") => true,
                    _ => return Err("--car-materials needs legacy or layered".into()),
                }
            }
            "--ibl" => {
                graphics.source_ibl = match args.next().as_deref() {
                    Some("source") => true,
                    Some("procedural") => false,
                    _ => return Err("--ibl needs source or procedural".into()),
                }
            }
            "--tyre-detail" => {
                graphics.smooth_tyres = match args.next().as_deref() {
                    Some("source") => false,
                    Some("smooth") => true,
                    _ => return Err("--tyre-detail needs source or smooth".into()),
                }
            }
            "--grade" => {
                grade_choice = Some(match args.next().as_deref() {
                    Some("authored") => false,
                    Some("track") => true,
                    _ => return Err("--grade needs authored or track".into()),
                });
            }
            "--no-type2" => grade_choice = Some(false),
            "--no-tint" => graphics.postprocess.no_tint = true,
            "--no-bloom" => graphics.postprocess.no_bloom = true,
            "--no-vignette" => graphics.postprocess.no_vignette = true,
            "--benchmark-frames" => {
                let count = args
                    .next()
                    .ok_or("missing benchmark frame count")?
                    .parse::<u32>()?;
                if !(1..=3600).contains(&count) {
                    return Err("benchmark frame count must be 1..3600".into());
                }
                graphics.benchmark_frames = Some(count);
            }
            "--sun" => {
                let (direction, colour) = match args.next().as_deref() {
                    Some("authored") => (false, false),
                    Some("source") => (true, false),
                    Some("source-colour") => (true, true),
                    _ => return Err("--sun needs authored, source or source-colour".into()),
                };
                graphics.source_sun = direction;
                graphics.source_sun_colour = colour;
                sun_authored = !direction;
            }
            "--sky-tone" => {
                graphics.source_sky_tone = match args.next().as_deref() {
                    Some("raw") => false,
                    Some("source") => true,
                    _ => return Err("--sky-tone needs raw or source".into()),
                };
            }
            "--sky" => {
                graphics.source_sky = match args.next().as_deref() {
                    Some("source") => true,
                    Some("procedural") => false,
                    _ => return Err("--sky needs source or procedural".into()),
                }
            }
            "--time-trial-laps" => {
                trial_laps = Some(
                    args.next()
                        .ok_or("--time-trial-laps needs 1..99")?
                        .parse::<u32>()?,
                )
            }
            "--deformation" => {
                deformation = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--deformation needs a private DF01 path or derive")?,
                ))
            }
            "--discipline" => discipline = Some(args.next().ok_or("--discipline needs race, drift_battle or drift_grand_prix")?),
            "--opponents" => {
                opponents = Some(
                    args.next()
                        .ok_or("--opponents needs 1..19")?
                        .parse::<usize>()?,
                )
            }
            "--ai-characteristics" => {
                ai_characteristics = Some(PathBuf::from(
                    args.next()
                        .ok_or("--ai-characteristics needs a private TSV path")?,
                ))
            }
            "--online-host" | "--online-join" => {
                let address = args.next().ok_or("--online-host and --online-join need ADDRESS:PORT")?;
                online = Some(grid_tools::net_session::Side::parse(arg == "--online-host", &address)?);
            }
            "--grid-position" => {
                grid_position = Some(
                    args.next()
                        .ok_or("--grid-position needs 1..opponents+1")?
                        .parse::<usize>()?,
                )
            }
            "--body-events" => {
                body_events = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--body-events needs a private BP01 path or derive")?,
                ));
            }
            "--body-contacts" => {
                body_contacts = Some(settings::Private::from_cli(
                    args.next()
                        .ok_or("--body-contacts needs a private CD01 path or derive")?,
                ));
            }
            "--float-audit" => {
                float_audit_out = Some(args.next().ok_or("--float-audit needs local/OUT.tsv")?.into())
            }
            // docs/GRAPHICS_AUDIT.md: materials report plus a camera sweep along the route.
            "--graphics-audit" => {
                graphics_audit_cfg = Some(graphics_audit::Config {
                    directory: args.next().ok_or("--graphics-audit needs local/DIR")?.into(),
                    points: 0,
                })
            }
            "--graphics-audit-points" => {
                graphics_audit_points = args.next().ok_or("--graphics-audit-points needs N")?.parse()?;
                if graphics_audit_points > 200 {
                    return Err("--graphics-audit-points must be 0..200 (0: materials only)".into());
                }
            }
            "--drive-ticks" => {
                drive_ticks = Some(args.next().ok_or("missing tick count")?.parse::<u64>()?)
            }
            "--throttle" => scripted.throttle = args.next().ok_or("missing throttle")?.parse()?,
            "--steering" => scripted.steering = args.next().ok_or("missing steering")?.parse()?,
            "--handbrake" => {
                handbrake_from = Some(args.next().ok_or("--handbrake needs a tick")?.parse()?)
            }
            "--game-root" => root = Some(args.next().ok_or("--game-root needs a path")?.into()),
            "--assists" => {
                driver_aids = grid_tools::source_vehicle::assists::Assists::parse(
                    &args.next().ok_or("--assists needs key=value items")?,
                )?
            }
            "--assists-file" => {
                (driver_aids, input_settings) =
                    assists::read_file(&args.next().ok_or("--assists-file needs a path")?)?
            }
            "--input" => {
                input_settings =
                    input::Settings::parse(&args.next().ok_or("--input needs key=value items")?)?
            }
            "--ai" => {
                ai_settings = grid_tools::ai_pacing::Settings::parse(
                    &args.next().ok_or("--ai needs key=value items")?,
                )?
            }
            "--car" => {
                player_car = CarModel::new(&args.next().ok_or("--car needs a cars/<stem> name")?)?;
                car_chosen = true;
            }
            "--livery" => {
                wanted_hero_livery = false;
                wanted_livery = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--livery needs a livery number")?
            }
            "--series" => {
                series = Some(args.next().ok_or("--series needs a series name")?.to_ascii_lowercase());
            }
            "--opponent-cars" => {
                opponent_cars = Some(CarModel::list(
                    &args.next().ok_or("--opponent-cars needs STEM[,STEM...]")?,
                )?)
            }
            "--route" => {
                let subroute = route.subroute();
                route = Route::new(
                    &args
                        .next()
                        .ok_or("--route needs tracks/<region>/<track>/<route>")?,
                )?
                .with_subroute(subroute)?
            }
            "--garage-preview" => {
                garage_phase = Some(args.next().ok_or("--garage-preview needs a garage phase")?.parse()?);
            }
            "--subroute" => {
                let subroute = args.next().ok_or("--subroute needs 0 or 1")?.parse()?;
                route = route.with_subroute(subroute)?
            }
            "--render" => {
                output = Some(PathBuf::from(
                    args.next().ok_or("--render needs a PNG path")?,
                ))
            }
            "--texture-overrides" => {
                texture_override_path = Some(PathBuf::from(
                    args.next().ok_or("missing private texture manifest")?,
                ))
            }
            "--temporal-colour-audit" => {
                let tick: u64 = args.next().ok_or("--temporal-colour-audit needs a positive tick")?.parse()?;
                if !(1..=1_000_000).contains(&tick) { return Err("temporal colour tick must be 1..1000000".into()); }
                temporal_colour_tick = Some(tick);
            }
            "--temporal-centre" => {
                let value = args.next().ok_or("--temporal-centre needs X,Y")?;
                let (x, y) = value.split_once(',').ok_or("--temporal-centre needs X,Y")?;
                let pixel = Vec2::new(x.parse()?, y.parse()?);
                if !pixel.is_finite() || pixel.min_element() < 0. {
                    return Err("invalid temporal centre".into());
                }
                temporal_centre = Some(pixel);
            }
            "--temporal-audit" => {
                let tick: u64 = args.next().ok_or("--temporal-audit needs a positive tick")?.parse()?;
                if !(1..=1_000_000).contains(&tick) {
                    return Err("temporal audit tick must be 1..1000000".into());
                }
                temporal_audit_tick = Some(tick);
            }
            "--motion-capture" => {
                motion_sequence = Some(motion_capture::Config::parse(
                    &args.next().ok_or("missing motion capture window")?,
                )?)
            }
            "--reflection-calibration" => reflection_calibration = true,
            "--render-fixed-step" => render_fixed_step = true,
            "--headless" => headless = true,
            "--render-fps" => {
                let fps: u32 = args.next().ok_or("missing render FPS")?.parse()?;
                if !(30..=300).contains(&fps) {
                    return Err("diagnostic render FPS must be 30..300".into());
                }
                render_fps = Some(fps);
            }
            "--motion-orbit-rate" => {
                let rate: f32 = args.next().ok_or("missing motion orbit rate")?.parse()?;
                if !rate.is_finite() || rate.abs() > 3. {
                    return Err("motion orbit rate must be finite, -3..3 rad/s".into());
                }
                capture_orbit_rate = Some(rate);
            }
            "--haze" => {
                source_haze = match args.next().as_deref() {
                    Some("source") => true,
                    Some("off") => false,
                    _ => return Err("--haze needs source or off".into()),
                };
            }
            "--shadow-distance" => {
                graphics.shadow_distance(&args.next().ok_or("--shadow-distance needs metres")?)?;
            }
            "--capture-timeout" => {
                graphics.capture_timeout(&args.next().ok_or("--capture-timeout needs seconds")?)?;
            }
            "--grass-alpha" => {
                graphics.grass_soft_alpha = match args.next().as_deref() {
                    Some("mask") => false,
                    Some("blend") => true,
                    _ => return Err("--grass-alpha needs mask or blend".into()),
                };
            }
            "--ao" | "--grass-shadows" => {
                let enabled = match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--ao/--grass-shadows needs on or off".into()),
                };
                if arg == "--ao" {
                    graphics.ambient_occlusion = enabled;
                } else {
                    graphics.grass_receive_shadows = enabled;
                }
            }
            "--aa" => {
                graphics.anti_aliasing = parse_anti_aliasing(args.next().as_deref())?;
                automatic_aa = false;
            }
            "--wheel-motion" => {
                graphics.smooth_wheel_motion = match args.next().as_deref() {
                    Some("smooth") => true,
                    Some("source") => false,
                    _ => return Err("--wheel-motion needs smooth or source".into()),
                };
            }
            "--wheel-shutter" => {
                let ms: f32 = args
                    .next()
                    .ok_or("missing wheel shutter milliseconds")?
                    .parse()?;
                if !ms.is_finite() || !(0.0..=33.333).contains(&ms) {
                    return Err("wheel shutter must be finite, 0..33.333 milliseconds".into());
                }
                graphics.wheel_shutter_seconds = ms * 0.001;
            }
            "--wheel-geometry-shutter" => {
                let ms: f32 = args
                    .next()
                    .ok_or("missing geometry shutter milliseconds")?
                    .parse()?;
                if !ms.is_finite() || !(0.0..=33.333).contains(&ms) {
                    return Err("geometry shutter must be finite, 0..33.333 milliseconds".into());
                }
                graphics.wheel_geometry_shutter_seconds = ms * 0.001;
            }
            "--wheel-max-arc" => {
                let degrees: f32 = args.next().ok_or("missing wheel maximum arc degrees")?.parse()?;
                if !degrees.is_finite() || !(0.0..=90.0).contains(&degrees) {
                    return Err("wheel maximum arc must be finite,0..90 degrees".into());
                }
                graphics.wheel_max_arc = Some(degrees.to_radians());
                println!("wheel_max_arc degrees={degrees} scope=sidewall-and-player-hull authored=true tradeoff=detail-over-alias-suppression");
            }
            "--wheel-filter-floor" => {
                let floor: f32 = args.next().ok_or("missing wheel filter floor")?.parse()?;
                if !floor.is_finite() || !(0.0..=0.5).contains(&floor) { return Err("wheel filter floor must be0..0.5 of frame seconds".into()); }
                graphics.wheel_filter_floor = floor;
                println!("wheel_filter_floor sigma_frame_fraction={floor} scope=adaptive-only authored=true");
            }
            "--wheel-exposure" => {
                graphics.adaptive_wheel_exposure = match args.next().as_deref() {
                    Some("fixed") => false,
                    Some("adaptive") => true,
                    _ => return Err("--wheel-exposure needs fixed or adaptive".into()),
                };
            }
            "--body-specular" => {
                let value = args.next().ok_or("--body-specular needs off, source-base or white-control")?;
                graphics.source_body_specular = match value.as_str() {
                    "off" => false,
                    "source-base" | "white-control" if cfg!(feature = "paint-specular") => true,
                    "source-base" | "white-control" => return Err("body specular masks need a build with --features paint-specular".into()),
                    _ => return Err("--body-specular needs off, source-base or white-control".into()),
                };
                graphics.white_body_specular = value == "white-control";
            }
            "--body-occlusion" => {
                graphics.source_body_occlusion = match args.next().as_deref() {
                    Some("source-ambient") => true,
                    Some("off") => false,
                    _ => return Err("--body-occlusion needs source-ambient or off".into()),
                };
            }
            "--numbers" => {
                graphics.source_race_numbers = match args.next().as_deref() {
                    Some("source") => true, Some("off") => false,
                    _ => return Err("--numbers needs source or off".into()),
                };
            }
            "--race-number" => {
                graphics.race_number(&args.next().ok_or("--race-number needs 0..999")?)?;
            }
            "--lamp-signals" => {
                graphics.lamp_signals = lamp_signals::Mode::parse(&args.next().ok_or("--lamp-signals needs a mode")?)?;
                lamp_signals_explicit = true;
            }
            "--lamp-lenses" => {
                graphics.lamp_lenses = lamp_materials::Mode::parse(&args.next().ok_or("--lamp-lenses needs off, pbr, normals or combined")?)
                    .map_err(|_| "--lamp-lenses needs off, pbr, normals or combined")?;
            }
            "--lamp-reflectors" => {
                graphics.lamp_reflectors = lamp_materials::Mode::parse(&args.next().ok_or("--lamp-reflectors needs off, pbr, normals or combined")?)?;
            }
            "--paint-environment" => {
                let value: f32 = args.next().ok_or("--paint-environment needs 0..1")?.parse()?;
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("--paint-environment needs finite 0..1".into());
                }
                graphics.paint_environment = value;
            }
            "--paint-clearcoat" => {
                graphics.paint_clearcoat(&args.next().ok_or("--paint-clearcoat needs 0..1")?)?;
                paint_response_explicit = true;
            }
            "--paint-coat-roughness" => {
                graphics.paint_coat_roughness(&args.next().ok_or("--paint-coat-roughness needs 0.04..1")?)?;
                paint_response_explicit = true;
            }
            "--window-transitions" => {
                window_transition_script = Some(window_transitions::Script::parse(
                    &args.next().ok_or("--window-transitions needs FRAME:C,FRAME:R,...")?,
                )?);
            }
            "--crowd-actor-context" => {
                if crowd_actor_context.is_some(){return Err("duplicate --crowd-actor-context".into());}
                crowd_actor_context=Some(args.next().ok_or("--crowd-actor-context needs an explicit value")?);
            }
            "--crowd-actor-target" => {
                if crowd_actor_target.is_some(){return Err("duplicate --crowd-actor-target".into());}
                crowd_actor_target=Some(args.next().ok_or("--crowd-actor-target needs an explicit value")?);
            }
            "--crowd-bank-coordinate" => {
                if crowd_bank_coordinate.is_some(){return Err("duplicate --crowd-bank-coordinate".into());}
                crowd_bank_coordinate=Some(args.next().ok_or("--crowd-bank-coordinate needs an explicit value")?);
            }
            "--crowd-actor-performance" => {
                if crowd_actor_performance.is_some(){return Err("duplicate --crowd-actor-performance".into());}
                crowd_actor_performance=Some(args.next().ok_or("--crowd-actor-performance needs an explicit value")?);
            }
            "--crowd-actor-draw" => {
                if crowd_actor_draw.is_some(){return Err("duplicate --crowd-actor-draw".into());}
                crowd_actor_draw=Some(args.next().ok_or("--crowd-actor-draw needs an explicit value")?);
            }
            "--crowd-preview" => {
                crowd_preview = crowd_preview::Mode::parse(&args.next().ok_or("--crowd-preview needs a mode")?)?;
            }
            "--crowd-flash-preview" => {
                crowd_flash_preview = flash_preview::Mode::parse(&args.next().ok_or("--crowd-flash-preview needs off, control or frozen-pulse")?)?;
            }
            "--foundation-backing" => {
                foundation_backing=foundation_backing::Mode::parse(&args.next().ok_or("--foundation-backing needs off, control or raw-a2c")?)?;
            }
            "--foundation-front" => {
                foundation_front = foundation_front::Mode::parse(&args.next().ok_or("--foundation-front needs off, control or source-front")?)?;
            }
            "--fence-wire-scale" => {
                graphics.double_fence_wire = match args.next().as_deref() {
                    Some("1") => false, Some("2") => true,
                    _ => return Err("--fence-wire-scale needs 1 or 2".into()),
                };
            }
            "--object-coverage" => {
                graphics.object_coverage = object_materials::CoverageMode::parse(
                    &args.next().ok_or("--object-coverage needs off, control, a2c or mask35")?,
                )?;
            }
            "--window-sort" => {
                window_sort_explicit = true;
                window_sort_current = match args.next().as_deref() {
                    Some("off") => false,
                    Some("current") => true,
                    _ => return Err("--window-sort needs off or current".into()),
                };
            }
            "--oit-capacity-audit" => {
                oit_capacity_target = Some(window_phase_audit::Target::parse(
                    &args.next().ok_or("--oit-capacity-audit needs tick:N or frame:N")?
                ).map_err(|e| e.replace("--window-phase-audit", "--oit-capacity-audit"))?);
            }
            "--smoke-compositor" => {
                smoke_compositor = smoke_compositor::Mode::parse(&args.next().ok_or("--smoke-compositor needs a mode")?)?;
            }
            "--skid-reflectance" => {
                skid_reflectance = Some(skid_marks::parse_reflectance(
                    &args.next().ok_or("--skid-reflectance needs 0.5 or 0")?)?);
            }
            "--ground-skid-pass" => {
                ground_skid_pass = ground_skid_pass::Mode::parse(&args.next().ok_or("--ground-skid-pass needs off, control or before-transparent")?)?;
            }
            "--skid-order" => {
                skid_order = skid_marks::OrderMode::parse(
                    &args.next().ok_or("--skid-order needs off, control, isolated or ground-first")?,
                )?;
            }
            "--smoke-order" => {
                smoke_order = match args.next().as_deref() {
                    Some("groups") => tyre_smoke::SmokeOrder::Groups,
                    Some("sprites") => tyre_smoke::SmokeOrder::Sprites,
                    _ => return Err("--smoke-order needs groups or sprites".into()),
                };
            }
            "--car-transparent-sort" => {
                car_transparent_sort = match args.next().as_deref() {
                    Some("off") => false,
                    Some("current") => true,
                    _ => return Err("--car-transparent-sort needs off or current".into()),
                };
            }
            "--motion-phase-map" => motion_phase_map = true,
            "--motion-phase-profile" => {
                motion_phase_profile = Some(smoke_pilot::Profile::parse(&args.next().ok_or("--motion-phase-profile needs an exact profile")?)?);
            }
            "--native-smoke-profile" => {
                let selected=native_smoke::CaptureProfile::parse(&args.next().ok_or("--native-smoke-profile needs image450 or manual")?)?;
                if native_smoke_capture_profile.replace(selected).is_some(){return Err("--native-smoke-profile must occur once".into());}
            }
            "--native-smoke-boundary" => {
                let selected = native_smoke::Arm::parse(&args.next().ok_or("--native-smoke-boundary needs off, control or late")?)?;
                if native_smoke_arm.replace(selected).is_some() { return Err("--native-smoke-boundary must occur once".into()); }
            }
            "--smoke-boundary" => {
                smoke_boundary = smoke_boundary::Mode::parse(&args.next().ok_or("--smoke-boundary needs off, grouped-direct, grouped-live or grouped-live-derby")?)?;
            }
            "--smoke-ct" => {
                smoke_ct = smoke_ct_neutral::Mode::parse(&args.next().ok_or("--smoke-ct needs off or neutral")?)?;
            }
            "--window-phase-audit" => {
                window_phase_target = Some(window_phase_audit::Target::parse(
                    &args.next().ok_or("--window-phase-audit needs tick:N or frame:N")?,
                )?);
            }
            "--glass-pilot" => {
                graphics.window_pilot = window_response::Mode::parse(&args.next().ok_or("--glass-pilot needs off, control, environment, depth, combined, fresnel, base-mip-control or base-mip-zero")?)?;
            }
            "--glass-reflectance" => {
                graphics.glass_reflectance(&args.next().ok_or("--glass-reflectance needs 0..1")?)?;
            }
            "--glass-roughness" => {
                graphics.glass_roughness(&args.next().ok_or("--glass-roughness needs 0.04..1")?)?;
            }
            "--tone-map" => {
                graphics.tone_map(&args.next().ok_or("--tone-map needs agx or reinhard")?)?;
            }
            "--post-saturation" => {
                graphics.post_saturation(&args.next().ok_or("--post-saturation needs 0..2")?)?;
            }
            "--exposure" => {
                graphics.exposure(&args.next().ok_or("--exposure needs EV100")?)?;
            }
            "--trees" => {
                let mode = args.next().ok_or("--trees needs source, coverage, coverage-shaded or off")?;
                graphics.source_trees = match mode.as_str() {
                    "source" | "coverage" | "coverage-shaded" => true,
                    "off" => false,
                    _ => return Err("--trees needs source, coverage, coverage-shaded or off".into()),
                };
                graphics.foliage_coverage = matches!(mode.as_str(), "coverage" | "coverage-shaded");
                graphics.tree_sheet_colours = mode == "coverage-shaded";
            }
            "--land" => {
                graphics.source_land = match args.next().as_deref() {
                    Some("source") => true,
                    Some("off") => false,
                    _ => return Err("--land needs source or off".into()),
                };
            }
            "--geometry-ray" => {
                let value = args.next().ok_or("--geometry-ray needs X,Y")?;
                let (x, y) = value.split_once(',').ok_or("--geometry-ray needs X,Y")?;
                let pixel = Vec2::new(x.parse()?, y.parse()?);
                if !pixel.is_finite() || pixel.min_element() < 0. {
                    return Err("invalid geometry pixel".into());
                }
                geometry_pixel = Some(pixel);
            }
            "--car-reflections" => {
                graphics.car_reflections = Some(car_reflections::Level::parse(&args.next().unwrap_or_default())
                    .ok_or("--car-reflections needs off, static, original, high or ultra")?);
            }
            "--probe-update" => {
                graphics.moving_probe = match args.next().as_deref() {
                    Some("static") => false,
                    Some("moving") => true,
                    _ => return Err("--probe-update needs static or moving".into()),
                };
            }
            "--probe-size" => {
                let size = args
                    .next()
                    .ok_or("--probe-size needs 256, 512 or 1024")?
                    .parse()?;
                if !matches!(size, 256 | 512 | 1024) {
                    return Err("--probe-size needs 256, 512 or 1024".into());
                }
                graphics.probe_size = size;
            }
            "--ssr-thickness" => {
                let value: f32 = args
                    .next()
                    .ok_or("--ssr-thickness needs 0.005..1")?
                    .parse()?;
                if !value.is_finite() || !(0.005..=1.).contains(&value) {
                    return Err("--ssr-thickness needs a finite value in 0.005..1".into());
                }
                graphics.ssr_thickness = value;
            }
            "--reflections" => {
                graphics.reflection_mode = match args.next().as_deref() {
                    Some("sky") => 0,
                    Some("deferred") => 1,
                    Some("ssr") => 2,
                    Some("probe") => 3,
                    _ => return Err("--reflections needs sky, deferred, ssr or probe".into()),
                };
            }
            "--surface-rgb-overrides" => {
                surface_rgb_override = Some(PathBuf::from(args.next().ok_or("--surface-rgb-overrides needs a private manifest")?));
            }
            "--thin-motion" => {
                graphics.thin_motion_antenna = match args.next().as_deref() {
                    Some("off") => false,
                    Some("antenna") => true,
                    _ => return Err("--thin-motion needs off or antenna".into()),
                };
            }
            "--ground-edges" => {
                graphics.ground_edge_pilot = match args.next().as_deref() {
                    Some("off") => false,
                    Some("atlas-pilot") => true,
                    _ => return Err("--ground-edges needs off or atlas-pilot".into()),
                };
            }
            "--dlaa-history" => {
                graphics.dlaa_reset_every_frame = match args.next().as_deref() {
                    Some("normal") => false,
                    Some("reset-every-frame") => true,
                    _ => return Err("--dlaa-history needs normal or reset-every-frame".into()),
                };
            }
            "--asphalt-soften" => {
                let value: f32 = args.next().ok_or("--asphalt-soften needs 0..4")?.parse()?;
                if !value.is_finite() || !(0.0..=4.0).contains(&value) {
                    return Err("asphalt softness must be finite 0..4".into());
                }
                graphics.asphalt_soften = value;
            }
            "--motion-shutter" => {
                let value: f32 = args.next().ok_or("--motion-shutter needs 0..0.5")?.parse()?;
                if !value.is_finite() || !(0.0..=0.5).contains(&value) {
                    return Err("motion shutter must be finite 0..0.5".into());
                }
                graphics.motion_shutter = Some(value);
            }
            "--asphalt-grazing" => {
                graphics.asphalt_grazing_gain = match args.next().as_deref() {
                    Some("off") => None,
                    Some("gain2") => Some(2.),
                    _ => return Err("--asphalt-grazing needs off or gain2".into()),
                };
            }
            "--asphalt-roughness" => {
                graphics.asphalt_roughness = match args.next().as_deref() {
                    Some("off") => None,
                    Some("0.70") => Some(0.70),
                    Some("0.65") => Some(0.65),
                    _ => return Err("--asphalt-roughness needs off, 0.70 or 0.65".into()),
                };
            }
            "--asphalt-filter-strength" => {
                let value: f32 = args.next().ok_or("--asphalt-filter-strength needs 0..1")?.parse()?;
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("asphalt filter strength must be finite 0..1".into());
                }
                graphics.asphalt_filter_strength = value;
            }
            "--surface-mip-bias" => {
                graphics.surface_view_mip_bias = match args.next().as_deref() {
                    Some("off") => false,
                    Some("view") => true,
                    _ => return Err("--surface-mip-bias needs off or view".into()),
                };
            }
            "--surface-specular" => {
                graphics.surface_specular = track_surface::Specular::parse(
                    &args.next().ok_or("--surface-specular needs off, source-base or white-control")?,
                )?;
                surface_specular_explicit = true;
            }
            "--track-materials" => {
                graphics.layered_track = match args.next().as_deref() {
                    Some("source") => true,
                    Some("single") => false,
                    _ => return Err("--track-materials needs source or single".into()),
                };
            }
            "--lod" => lod = args.next().ok_or("--lod needs LOD0_ or LOD1_")?,
            "--include-batches" => include_batches = true,
            "--camera" => eye = Some(vector(&args.next().ok_or("--camera needs X,Y,Z")?)?),
            "--look-at" => target = Some(vector(&args.next().ok_or("--look-at needs X,Y,Z")?)?),
            "--view" => {
                start_view = match args
                    .next()
                    .ok_or("--view needs overview or start")?
                    .as_str()
                {
                    "overview" => false,
                    "start" => true,
                    _ => return Err("unknown view".into()),
                };
            }
            "--scene" => {
                let scene = args.next().ok_or("--scene needs car or donington")?;
                track = match scene.as_str() {
                    "car" | "lacetti" => {
                        collision = false;
                        reference = false;
                        false
                    }
                    "donington" => {
                        collision = false;
                        reference = false;
                        true
                    }
                    "reference" => {
                        collision = false;
                        reference = true;
                        true
                    }
                    "collision" => {
                        collision = true;
                        reference = false;
                        true
                    }
                    _ => return Err("unknown scene".into()),
                };
            }
            "--help" | "--help-dev" if dev::ENABLED => {
                println!("--lamp-signals off|live|brake|reverse|headlights: live is the default of a race: main, brake and reversing lamps follow the car. off disables exterior lamp emission. Other modes are enhanced layered test controls.");
                println!("--lamp-lenses off|pbr|normals|combined: independent default-off authored Lacetti cover pilot; source alpha/emission unchanged.");
                println!("--lamp-reflectors off|pbr|normals|combined: default-off authored Lacetti inner-reflector pilot; covers/matt unchanged.");
                #[cfg(feature = "paint-specular")]
                println!("--paint-environment 0..1: default-off authored environment-only player-paint layer, requires enhanced forward/source IBL/source body mask; not original shader parity.");
                println!("--body-specular off|source-base|white-control: authored source-alpha base dielectric F0 mask; coat unchanged, off default, not original shader parity.");
                println!("--paint-clearcoat 0..1 --paint-coat-roughness 0.04..1: authored player-paint lacquer controls; defaults 0.35/0.18, enhanced layered materials only.");
                println!("--surface-rgb-overrides PRIVATE_MANIFEST: experimental 2x/4x surface RGB derivatives; purchased alpha restored, off by default.");
                println!("--ground-edges off|atlas-pilot: optional authored dry ground band in four audited edge atlases.\n--surface-specular off|source-base|white-control: optional source blended-alpha surface base-F0 adaptation; source-base defaults on enhanced source-layer track scenes; explicit off disables; not original Phong parity.");
                println!("--post-saturation 0..2: optional main-view display preference; baseline opts into HDR, exposure/temperature/tint unchanged; no track grade.");
                println!("--tone-map agx|reinhard: main-view display preference; absent preserves preset, explicit baseline opts into HDR; rendered reference/bounded driving or ordinary interactive driving. Not original GRID grading.");
                println!("--temporal-centre X,Y: bounded diagnostic ROI centre; default tracks the car, requires a temporal audit.");
                println!("--temporal-colour-audit TICK: bounded paired main-view HDR evidence before/after early postprocessing; native DLAA capture only.");
                println!("--dlaa-history normal|reset-every-frame: diagnostic history control; reset requires bounded enhanced DLAA driving/render, normal default.");
                println!("--asphalt-soften 0..4: default-off Donington asphalt RGB low-pass at speed; preserves masks, markings, kerbs and macro/skid layers.");
                println!("--asphalt-grazing off|gain2: default-off authored view-dependent F0 gain on standalone Donington SourceBase road only; NdotV0.10..0.35, inherited roughness, no independent physical F90 or original parity.");
                println!("--asphalt-roughness off|0.70|0.65: authored standalone Donington road-lobe comparison; enhanced source layers/source-base mask, no RGB-filter pilot; default off.");
                println!("--asphalt-filter-strength 0..1: mix original/filtered asphalt RGB; default1 retains the mip pilot,0 disables RGB filtering.");
                println!("--window-transitions FRAME:C,FRAME:R,...: default-off bounded offscreen raw keyboard pulses; expected Extract frame clock; at most8events and one R; explicit --input device=keyboard/--render-fps required.");
                println!("--window-sort off|current: automatic current centres for ordinary enhanced forward Donington Lacetti LOD0 driving; explicit off preserves stale-centre control. Bounded rendered diagnostics remain defaultoff; source textures/PBR/alpha/depth unchanged.");
                println!("--native-smoke-boundary off|control|late: explicit BMW Don0/Istanbul0 HDR1 scope; all arms share native DLAA/probe3/clean-data/legacy-source-stock guards. Control registers no boundary. --native-smoke-profile image450|manual (default image450); manual uses direct --drive Race Options/Go To Race in the same process and forbids ALL explicit script/capture/clock flags, even neutral values.");
                println!("--oit-capacity-audit tick:N|frame:N: one pre-resolve GPU attempted-fragment/capacity snapshot for bounded OIT modes only; final capture waits for verified readback.");
                println!("--smoke-compositor off|control|oit16|oit32|oit32-pruned: default-off bounded baseline640x360 fragment transparency diagnostic; all trials MSAAoff, finite capacity not validated for production.");
                println!("--crowd-preview off|control|static-billboards|one-neutral-actor|one-arm-pose|one-key-hypothesis|one-key-left|one-key-mid|one-key-right|one-key-sweep: default-off bounded static Detroit route_8 USA grandstand preview, baseline MSAA4/LOD0/reference/render/benchmark1..600 only; fixed source scale/palette fixture; one-neutral-actor selects USA female!C row4275 saved bind pose with authored yaw/foot alignment and near PBR material; one-arm-pose adds fixed authored20deg localZ left forearm using neutral placement, one-key-hypothesis replaces only forearm3x3 from packet235 firststoredS4 key as absolute-local HYPOTHESIS (cacheDeltaYes/reference unresolved), root/translation/neutralfoot retained (whole bank read; root L4 values not decoded/applied); one-key-left/mid/right select only stored forearm keys1/2 raw spherical diagnostic with same unresolved receiver, one-key-sweep runs exactly31 authored Extract-frame steps through the same interval then holdsRight, captures0/15/30 only; no seconds/native timer/animation/flash or source parity.");
                println!("--motion-phase-map: default absent; exact baseline Derby Isolated|GroundFirst350,120/fps30/900ticks screenshot-to-phase ledger; no sorting changes.");
                println!("--skid-reflectance 0.5|0: default absent; bounded baseline skid-orderIsolated only, compositorOff/noPERF; one litPBR scalar diagnostic, not source parity");
                println!("--foundation-front off|control|source-front: defaultoff exact Detroit front grandstand sheet only, static route8/sub0 LOD0 reference baseline/native1080/configAA0/actualMSAA4/source sky+track, clean settings, benchmark1..600/no other pilots. SourceFront uses inherited PBR with saved colour/separate-alpha/depth states; existing cull retained, no original shadow/auxiliary/source shader parity. BackingOpaque/fence unchanged.");
                println!("--foundation-backing off|control|raw-a2c: defaultOff exact Detroit backing sheet; static baseline MSAA4, requires same SourceFront composite; matched NoAuto/NoShadow Control, raw GT0 hardwareA2C. Not source level2/shadow/cull parity.");
                println!("--fence-wire-scale 1|2: default1; approximately double the exact Detroit wire alpha, static baseline trial only. Atlas RGB, rails and concrete preserved.");
                println!("--object-coverage off|control|a2c|mask35: defaultoff exact Detroit concrete_fence_white_end_01 only; static LOD0 rendered reference, benchmark1..600, baseline MSAA4; Control/Mask35 also enhanced native DLAA/MSAAoff. Moving Control/Mask35 requires isolated solo Lacetti Detroit route_8, land off/native1080, clean settings, drive1..600ticks and30..60frame bounded capture; no interactive admission or GRID_PERF_TEST. A2C is Bevy .5/fwidth remap; mask35 modestly thickens edges at cutoff .35. NOT source parity.");
                println!("--ground-skid-pass off|control|before-transparent: default-off experimental skid-only pass before ALL transparency. Profiles: ordinary baseline AA0/sky/MSAA4, or enhanced native --aa dlaa --reflections probe with HDR/sample1 and equal native resolution. Groups/ground and other phase policies off; current typed main-view readiness required, unsupported views use ordinary fallback. Off installs nothing; Control isolates owned-skid NoAutomaticBatching. Not source compositor parity.");
                println!("--skid-order off|control|isolated|ground-first: isolated sort0; ground-first sort-1024 requires exact --motion-phase-map pilot and per-PNG priority proof; raster50, physics/emission/atlas unchanged.");
                println!("--smoke-ct off|neutral: default off; exact mapped GroundFirst pilot only; neutral fullres C/T plus GPU blend-contract probe, smoke draws unchanged; no source parity");
                println!("--smoke-boundary grouped-live: opt-in solo baseline AA0/sky BMW Istanbul route_0 keyboard fix using existing five smoke groups after transparency; interactive Window or bounded --render, no screenshot ledger/native DLAA/general-car admission. Cold/empty/unsupported frames retain ordinary draws; unexpected post-mask skip is a reported failure.");
                println!("--smoke-boundary grouped-live-derby: explicit baseline AA1/MSAA4 STK Detroit route_8/sub0 11AI/six laps/back-grid/damage only; ordinary Window or exact900/30/350x120 image fixture, SkidOff, other pilots off; no default promotion/native-AA/menu admission.");
                println!("--smoke-order groups|sprites: default groups; bounded baseline per-sprite sorting diagnostic without material or simulation changes.");
                println!("--crowd-preview selected-source-control|selected-source-pose: general explicit-source actor diagnostic through existing renderer, bounded baseline/reference/LOD0/MSAA4. Requires ALL: --crowd-actor-context PRIMARY,FALLBACK,MAPGROUP,BILLBOARD_USERDATA (- explicitly absent set); --crowd-actor-target GROUP,MAP,PLACEMENT,SKIN,MODIFIER,VARIANT,COLOURSET; --crowd-bank-coordinate FLOAT; --crowd-actor-performance default|0..15; --crowd-actor-draw U32. No source clock, Delta/mirror or orientation parity. Quote comma values containing spaces.");
                println!("--crowd-flash-preview off|control|frozen-pulse: default-off authored three-anchor static Detroit crowd flash diagnostic; requires --crowd-preview static-billboards, baseline MSAA4, --reflections sky and bounded rendered reference. No source clock or scene lights.");
                println!("--car-transparent-sort off|current: default-off bounded rendered drive diagnostic for current car0 StandardMaterial blend sort centres; glass-pilot must be off.");
                println!("--window-phase-audit tick:N|frame:N: default-off one-main-view transparent-order log before batching; rendered LOD0 reference or bounded drive on supported cars/routes; writes CAPTURE-window-phase.txt under ignored local/.");
                println!("--motion-shutter 0..0.5: 0 disables directional blur and selects NoBlur for Type2. Positive override requires non-collision driving with Type2 or enhanced graphics. Type2 otherwise follows the installed blur setting (default on).");
                println!("--surface-mip-bias off|view: default-off diagnostic; source surface samples follow the camera mip bias.");
                println!("--body-occlusion off|source-ambient: optional source green paint mask adapted to PBR ambient occlusion; off default, not the original full lighting model.");
                println!(
                    "--numbers source|off: the race numbers of the liveries and the team on the cars; source default.\n--race-number DIGITS: override the player's number with 1..3 decimal digits; leading zeroes are preserved."
                );
                println!(
                    "--no-type2: disable source race postprocessing (the default in a playable race). --no-tint, --no-bloom, --no-vignette: disable individual effects. --grade authored|track: explicitly select the display path for diagnostic captures."
                );
                println!(
                    "--benchmark-frames 1..3600: main-schedule wall intervals after 240 warmup frames; requires --render; stops scripted driving early at benchmark completion. Not GPU/presentation FPS."
                );
                println!(
                    "--sky source|procedural: the route's own sky dome on every track and preset (source is default; sky IBL remains procedural).\n--sky-tone raw|source: the route's saved sky scale/exponent (Le Mans: its daynight curves) for the sky and source IBL; source default.\n--sun authored|source|source-colour: authored direction, route direction, or route direction with saved colour ratios. Enhanced track scenes use the route direction by default."
                );
                println!(
                    "--graphics baseline|enhanced: explicit rendering preset for comparisons. Desktop races default to Enhanced; mobile and capture defaults are separate.\n--resolution WIDTHxHEIGHT: window or offscreen size, e.g. 3840x2160.\n--glass-pilot off|control|environment|depth|combined|fresnel: static reference or bounded rendered driving experiment. base-mip-control|base-mip-zero: bounded native1920-DLAA Don0 Lacetti with current window sorting; explicit base-mip-zero also admits ordinary Window driving in that same context. Changes base RGBA filtering, including filtered border/crack alpha; default off, no automatic bias change."
                );
                println!(
                    "--reflections sky|deferred|ssr|probe: experimental reflections; sky is default.\n--probe-size 256|512|1024: HDR capture/specular face size (1024 default for probe).\n--probe-update static|moving: freeze near start or follow the player; static default.\n--reflection-calibration: diagnostic mirror sphere, excluded from probe and physics."
                );
                println!(
                    "grid-app [--game-root PATH] [--route tracks/REGION/TRACK/ROUTE] [--car STEM] [--scene car|donington|reference|collision] [--lod LOD0_|LOD1_] [--view overview|start] [--camera X,Y,Z --look-at X,Y,Z] [--include-batches] [--render local/PATH.png]\n--drive: source driving prototype of the selected car and route. Arrows/WASD drive; Space handbrake; Escape/P (pad Start) pause menu: Continue, Restart, Options, Retire from Race (races) or Finish Test Drive (practice); R restarts. Free practice is the default.\n--time-trial-laps 1..99: independent finite event, 3-second countdown, results and private personal bests.\n--body-contacts PRIVATE_CD01|derive: experimental Donington packed-track and CQTC boundary contacts with selected collision damage; shared material and boundary-first order. Terminal wheel damage disables driving; R resets.\n--drive-ticks N --throttle 0..1 --steering -1..1 [--handbrake FROM_TICK]: bounded scripted render validation.\n--headless (with --drive-ticks): no window, GPU or audio; one fixed tick per frame as fast as the CPU allows; exits when the race is over, at a driving pause or at the tick limit (docs/SOAK_TESTING.md).\nStatic viewer: arrows orbit; WASD pan; Q/E vertical; Shift faster; PageUp/PageDown zoom; Home reset."
                );
                println!(
                    "--route: purchased circuit route folder (default tracks/europe/donington/route_0); the donington/reference/collision scenes and driving use it. Time-trial bests are kept for the default route and car only."
                );
                println!("--garage-preview PHASE: diagnostic static scene and authored garage camera (1/2/3/6/P switch zones; Tab tests the Career sub-camera).");
                println!(
                    "--car STEM: purchased car folder cars/STEM for the player and the car scene (default lac; bmw is the other Touring_cars model). --opponent-cars STEM[,STEM...]: opponent models, cycled over the field (default: the player's car; bmw,lac alternates as in the euro_touring 6+6 roster)."
                );
                println!("--thin-motion off|antenna: optional conservative antenna motion pass; native DLAA driving only.\n--aa taa|smaa|dlaa|dlss-quality|dlss-balanced|dlss-performance|dlss-ultra-performance|off: Desktop races default to DLAA when supported and SMAA otherwise. Controlled captures keep their SMAA default. DLAA and DLSS require the dlaa build and a compatible runtime and adapter.");
                println!("--temporal-audit TICK: bounded raw main-view motion/depth plus frozen matrices; live enhanced offscreen --drive/--render-fps only; evidence under ignored local/.");
                println!("{}", settings::HELP);
                println!("{}", assists::HELP);
                println!("{}", input::HELP);
                println!("{}", grid_tools::ai_pacing::Settings::HELP);
                println!(
                    "--opponents 1..19: AI cars in the shared world (needs --body-contacts); --grid-position N: player grid slot (1 = pole)."
                );
                println!(
                    "--body-events PRIVATE_BP01: experimental registered impacts after solving, including wheel contacts. Single car/static peers and empty notifications; EVENTS appears in the title."
                );
                println!(
                    "--deformation PRIVATE_DF01: experimental source grid, wheel/shape rebuilding, physical callbacks and independently mapped body dents. Requires --drive and --body-contacts."
                );
                return Ok(None);
            }
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    Ok(Some(SceneArgs {
        root,
        route,
        player_car,
        opponent_cars,
        series,
        car_chosen,
        wanted_livery,
        wanted_hero_livery,
        series_liveries,
        opponent_names,
        opponent_drivers,
        race_points,
        car_classes,
        driver_aids,
        input_settings,
        ai_settings,
        output,
        garage_phase,
        lod,
        track,
        include_batches,
        from_menu,
        career_result,
        reference,
        collision,
        start_view,
        eye,
        target,
        drive,
        audio_check,
        graphics,
        automatic_aa,
        graphics_choice,
        grade_choice,
        source_haze,
        sun_authored,
        reflection_calibration,
        geometry_pixel,
        render_fixed_step,
        headless,
        render_fps,
        capture_orbit_rate,
        window_phase_target,
        window_sort_current,
        window_sort_explicit,
        car_transparent_sort,
        smoke_order,
        skid_order,
        ground_skid_pass,
        skid_reflectance,
        motion_phase_map,
        motion_phase_profile,
        smoke_ct,
        smoke_boundary,
        smoke_policy_explicit,
        native_smoke_arm,
        native_smoke_data_dir_explicit,
        lamp_signals_explicit,
        native_smoke_capture_profile,
        native_smoke_script_flags,
        crowd_preview,
        crowd_actor_context,
        crowd_actor_target,
        crowd_bank_coordinate,
        crowd_actor_performance,
        crowd_actor_draw,
        crowd_flash_preview,
        foundation_front,
        foundation_backing,
        smoke_compositor,
        oit_capacity_target,
        window_transition_script,
        motion_sequence,
        temporal_audit_tick,
        temporal_colour_tick,
        temporal_centre,
        texture_override_path,
        surface_rgb_override,
        surface_specular_explicit,
        paint_response_explicit,
        trial_laps,
        drive_ticks,
        float_audit_out,
        graphics_audit_cfg,
        graphics_audit_points,
        body_contacts,
        body_events,
        deformation,
        discipline,
        opponents,
        grid_position,
        ai_characteristics,
        scripted,
        handbrake_from,
        online,
    }))
}


fn parse_anti_aliasing(value: Option<&str>) -> Result<u8, &'static str> {
    let code = value
        .and_then(graphics::aa_code)
        .ok_or("--aa needs taa, smaa, dlaa, dlss-quality, dlss-balanced, dlss-performance, dlss-ultra-performance or off")?;
    native_or_smaa(code)
}

/// `[video] anti_aliasing` (the Video screen, row 396): kept off by
/// Multisampling off; `--aa` later wins. DLAA and DLSS fall back to SMAA in
/// a build without the native SDK.
fn profile_anti_aliasing(
    code: Option<u8>,
    options: &crate::graphics_options::Knobs,
) -> Option<u8> {
    let code = code.filter(|_| !options.anti_aliasing_off)?;
    Some(native_or_smaa(code).unwrap_or_else(|reason| {
        println!(
            "graphics_aa source=settings requested={} effective=smaa reason={reason}",
            graphics::aa_name(code)
        );
        1
    }))
}

#[test]
fn automatic_aa_respects_saved_choices_cli_and_multisampling() {
    let mut profile = settings::Settings::default();
    let scene = |s: &settings::Settings, args| parse(args, s).unwrap().unwrap();
    assert!(scene(&profile, vec![]).automatic_aa);
    for code in [1, 2, 3, 4] {
        profile.anti_aliasing = Some(code);
        assert!(!scene(&profile, vec![]).automatic_aa);
    }
    profile.anti_aliasing = None;
    let cli = scene(&profile, vec!["--aa".into(), "smaa".into()]);
    assert!(!cli.automatic_aa);
    assert_eq!(cli.graphics.anti_aliasing, 1);
    profile.graphics_options.set("multisampling", "off").unwrap();
    let off = scene(&profile, vec![]);
    assert!(!off.automatic_aa);
    assert_eq!(off.graphics.anti_aliasing, 2);
}

/// Both places a player's shadow level can come from count as a choice.
#[test]
fn a_saved_shadow_level_is_the_players_choice() {
    let chosen = |profile: &settings::Settings| {
        let graphics = parse(vec![], profile).unwrap().unwrap().graphics;
        (graphics.shadow_chosen, graphics.shadow_quality)
    };
    let mut profile = settings::Settings::default();
    assert!(!chosen(&profile).0);
    profile.graphics_options.set("shadows", "medium").unwrap();
    assert_eq!(chosen(&profile), (true, shadow_layout::Quality::Medium));
    profile.shadows = Some(shadow_layout::Quality::Low);
    assert_eq!(chosen(&profile), (true, shadow_layout::Quality::Low));
}

#[test]
fn spectator_shadows_follow_the_shadow_quality_of_the_run() {
    let cast = |profile: &settings::Settings, phone| {
        parse(vec![], profile).unwrap().unwrap().graphics.shadow_quality.people_cast(phone)
    };
    for (level, computer) in
        [("off", false), ("low", false), ("medium", false), ("high", true), ("ultra", true)]
    {
        let profile = settings::Settings {
            shadows: Some(shadow_layout::Quality::parse(level).unwrap()),
            ..Default::default()
        };
        assert_eq!(cast(&profile, false), computer, "[video] shadows = {level}");
        assert!(!cast(&profile, true), "[video] shadows = {level} on the phone");
    }
    for (level, computer) in [("off", false), ("low", false), ("medium", false), ("high", true)] {
        let mut profile = settings::Settings::default();
        profile.graphics_options.set("shadows", level).unwrap();
        assert_eq!(cast(&profile, false), computer, "[graphics] shadows = {level}");
        // `[video] shadows` wins, also when safe settings turn it off.
        profile.shadows = Some(shadow_layout::Quality::Off);
        assert!(!cast(&profile, false));
    }
}

#[test]
fn night_car_shadows_follow_the_shadow_quality_of_the_run() {
    for (level, lamps) in [("off", 0), ("low", 0), ("medium", 0), ("high", 8), ("ultra", 16)] {
        let profile = settings::Settings {
            shadows: Some(shadow_layout::Quality::parse(level).unwrap()),
            ..Default::default()
        };
        let quality = parse(vec![], &profile).unwrap().unwrap().graphics.shadow_quality;
        assert_eq!(quality.night_lamps(false), lamps, "{level}");
        assert_eq!(quality.night_lamps(true), 0, "{level} on the phone");
    }
}

#[test]
fn settings_anti_aliasing_reaches_the_race_unless_multisampling_is_off() {
    use crate::graphics_options::{Choice, Knobs};
    let on = Knobs::default();
    let mut off_choice = Choice::default();
    off_choice.set("multisampling", "off").unwrap();
    let off = off_choice.knobs();
    assert!(off.anti_aliasing_off && !on.anti_aliasing_off);
    let native = if cfg!(feature = "dlaa") { 4 } else { 1 };
    assert_eq!(profile_anti_aliasing(None, &on), None);
    assert_eq!(profile_anti_aliasing(Some(1), &on), Some(1));
    assert_eq!(profile_anti_aliasing(Some(4), &on), Some(native));
    // DLAA without the SDK build is SMAA here, not the `--aa dlaa` error.
    assert_eq!(profile_anti_aliasing(Some(3), &on), Some(if cfg!(feature = "dlaa") { 3 } else { 1 }));
    assert_eq!(profile_anti_aliasing(Some(4), &off), None);
    for code in 0..8 {
        assert_eq!(graphics::aa_code(graphics::aa_name(code)), Some(code));
    }
}

/// `code`, or SMAA for a DLSS mode in a build without the native SDK; DLAA
/// there is an error.
fn native_or_smaa(code: u8) -> Result<u8, &'static str> {
    use graphics::NativeAaMode;

    let Some(mode) = NativeAaMode::ALL.into_iter().find(|mode| *mode as u8 == code) else {
        return Ok(code);
    };
    if cfg!(feature = "dlaa") {
        return Ok(mode as u8);
    }
    if mode == NativeAaMode::Dlaa {
        return Err("DLAA needs an optional --features dlaa native SDK build");
    }
    println!(
        "{} requested=true supported=false effective=smaa reason=native-sdk-not-built",
        mode.log_label()
    );
    Ok(1)
}

#[test]
fn dlss_cli_preserves_native_modes_or_falls_back_to_smaa() {
    for (argument, id) in [
        ("dlss-quality", 4),
        ("dlss-balanced", 5),
        ("dlss-performance", 6),
        ("dlss-ultra-performance", 7),
    ] {
        let expected = if cfg!(feature = "dlaa") { id } else { 1 };
        assert_eq!(parse_anti_aliasing(Some(argument)), Ok(expected));
    }
    assert!(parse_anti_aliasing(Some("dlss-unknown")).is_err());
}
