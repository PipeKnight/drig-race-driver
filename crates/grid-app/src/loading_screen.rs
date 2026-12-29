//! The loading screen between the menu and the race, both ways
//! (docs/FRONT_END_FLOW.md): shown by the one-window front end
//! (front_end_host.rs) while the next screen is built.
//!
//! - The original's loading screen is a small 3D world (`loading_root` of
//!   fePersistentDatabase.pssg, seen from `load_cam` as it drifts) with a
//!   stat panel of the player's profile facts (`fact_*`), a load circle and
//!   fades [D, FRONT_END_FLOW.md section 2]. The world is drawn by
//!   [`crate::fe_world`], the stat panel by [`crate::loading_stats`] (F821).
//! - Fades up from black over 0.5 s (`load_world_fade_up`) [D]; the load
//!   circle and the `loading` text are the transition overlay's
//!   (transition.rs, F779), in the same place, so a hand-off from the
//!   overlay's "Loading" does not move it.
//! - The world is seen through the front end's lens ([`narrow`]) and the
//!   picture effect `fe_loading_world` (warm, darker at its edges, with a
//!   glow, and what lies behind the barrier out of focus; `track_grade`), behind the front end's black bars, which stay on
//!   for the whole load [M].
//! - Without the install's world (a read error, or `GRID_LOADING_WORLD=off`
//!   for A/B shots) it falls back to a plain dark screen.
//! - Its own small app: no audio, no gamepad, no size request.

use crate::pause_menu::Labels;
use crate::transition::{RingImage, draw_rings, fit_loading, fit_strips, loading_row, ring_image};
use crate::track_grade::depth_blur::DepthBlur;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use std::path::Path;
use crate::career_screen::LoadingStandings;

/// `load_world_fade_up` [D persistentdatacommon.xml].
const FADE_UP: f32 = 0.5;

#[derive(Component)]
struct Fade;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ProgressUpdate;

/// `None` at the host is ordinary Race Day/cold-start loading.
pub(crate) struct CareerLoad {
    pub(crate) exit: bool,
    pub(crate) standings: Option<LoadingStandings>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct BoardTiming {
    pub(crate) enter: f32,
    pub(crate) exit: f32,
    pub(crate) max_scroll: usize,
    /// The page itself says when Select leaves it ([`Progress::block`]).
    pub(crate) blocked: bool,
}

#[derive(Resource)]
pub(crate) struct Progress {
    exit: bool,
    /// The career pages, by name ([`crate::results_art::LoadingBoard::name`]);
    /// empty without standings.
    boards: NamedBoards,
    index: usize,
    elapsed: f32,
    leaving: bool,
    scroll: usize,
    /// Select does nothing on this page now, and does not leave it.
    blocked: bool,
    held: bool,
    /// Select was pressed in this frame.
    selected: bool,
}

impl Progress {
    pub(crate) fn new(exit: bool, boards: Vec<(&'static str, BoardTiming)>) -> Self {
        let mut new = Self { exit, boards, index: 0, elapsed: 0., leaving: false, scroll: 0, blocked: false, held: false, selected: false };
        new.open();
        new
    }

    pub(crate) fn board(&self) -> Option<usize> {
        (self.index < self.boards.len()).then_some(self.index)
    }

    /// The page at `index` starts.
    fn open(&mut self) {
        let own = self.boards.get(self.index).is_some_and(|(_, timing)| timing.blocked);
        (self.elapsed, self.leaving, self.scroll, self.blocked, self.held) = (0., false, 0, own, own);
    }

    /// Whether the page `board` was shown and left.
    pub(crate) fn passed(&self, board: usize) -> bool {
        self.index > board
    }

    pub(crate) fn selected(&self) -> bool { self.selected }

    /// Whether Select does nothing on the page now, or does not leave it.
    pub(crate) fn block(&mut self, blocked: bool, held: bool) {
        (self.blocked, self.held) = (blocked, held);
    }

    pub(crate) fn elapsed(&self) -> f32 { self.elapsed }
    pub(crate) fn scroll(&self) -> usize { self.scroll }
    pub(crate) fn leaving(&self) -> bool { self.leaving }

    fn page(&self) -> &'static str {
        match self.boards.get(self.index) {
            Some((name, _)) => name,
            None if self.exit => "rewards",
            None => "facts",
        }
    }

    fn step(&mut self, dt: f32, select: bool, up: bool, down: bool) {
        self.elapsed += dt;
        self.selected = select;
        let Some(&(_, timing)) = self.boards.get(self.index) else { return };
        if self.leaving {
            if self.elapsed >= timing.exit {
                self.index += 1;
                self.open();
                log_line!("career_loading page={}", self.page());
            }
        } else if self.elapsed >= timing.enter.max(FADE_UP) {
            if up {
                self.scroll = self.scroll.saturating_sub(1);
            }
            if down {
                self.scroll = (self.scroll + 1).min(timing.max_scroll);
            }
            if select && !self.held {
                self.leaving = true;
                self.elapsed = 0.;
            }
        }
    }
}

/// The host can build in parallel, but it may not skip a career page or
/// switch away immediately after entering the loading-facts state.
pub(crate) fn ready(app: &App, facts_min: f32) -> bool {
    app.world().get_resource::<Progress>().is_none_or(|p| {
        p.board().is_none() && (p.exit || p.boards.is_empty() || p.elapsed >= facts_min)
    })
}

/// What the loading screen after an event showed before the rewards.
#[cfg(not(target_os = "android"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub(crate) standings: bool,
    pub(crate) reputation: bool,
}

#[cfg(not(target_os = "android"))]
pub(crate) fn shown_after_event(app: &App) -> Shown {
    let Some(p) = app.world().get_resource::<Progress>().filter(|p| p.exit && p.board().is_none()) else { return Shown::default() };
    Shown { standings: p.boards.iter().any(|(name, _)| *name != REPUTATION), reputation: p.boards.iter().any(|(name, _)| *name == REPUTATION) }
}

/// The name of the reputation page (`career_reputation`).
const REPUTATION: &str = "reputation";

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_world_wears_the_loading_effect_of_the_menus() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let [loading, menu] = [crate::track_grade::load_loading(&root).unwrap(), crate::track_grade::load_menu(&root).unwrap()];
        assert!(loading.pause.is_none());
        let [a, b] = [loading.exterior.balance, menu.exterior.balance];
        assert_eq!((a.contrast, a.tint_rgb, a.tint_amount), (b.contrast, b.tint_rgb, b.tint_amount));
        assert!((a.contrast - 1.4026).abs() < 1e-4 && a.vignette_amount > 0.8);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_picture_goes_onto_a_camera_that_is_already_there() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut app = App::new();
        app.init_resource::<Assets<bevy::shader::Shader>>();
        app.insert_sub_app(bevy::render::RenderApp, bevy::app::SubApp::new());
        let camera = app.world_mut().spawn((Camera3d::default(), Projection::Perspective(PerspectiveProjection::default()))).id();
        install_picture(&mut app, &root, camera, crate::graphics::PostprocessOptions::default());
        let camera = app.world().entity(camera);
        assert!(camera.contains::<crate::track_grade::TrackGrade>() && camera.contains::<SavedLens>());
        assert_eq!(camera.contains::<DepthBlur>(), !crate::mobile::enabled());
    }

    #[test]
    fn career_loading_waits_for_every_page_then_uses_its_direction() {
        let timing = BoardTiming { enter: 0.4, exit: 0.4, max_scroll: 2, blocked: false };
        for exit in [false, true] {
            let mut app = App::new();
            let pages = ["drivers", "teams", "sponsors"];
            let mut p = Progress::new(exit, pages.map(|name| (name, timing)).to_vec());
            for page in pages {
                assert_eq!(p.page(), page);
                app.insert_resource(p);
                assert!(!ready(&app, 0.8));
                p = app.world_mut().remove_resource::<Progress>().unwrap();
                p.step(0.1, true, false, false);
                assert!(!p.leaving());
                p.step(0.5, false, false, true);
                assert_eq!(p.scroll(), 1);
                p.step(0.1, true, false, true);
                assert_eq!(p.scroll(), 2);
                p.step(0.2, false, false, false);
                assert_eq!(p.page(), page);
                p.step(0.2, false, false, false);
                assert_eq!(p.scroll(), 0);
            }
            assert_eq!(p.page(), if exit { "rewards" } else { "facts" });
            app.insert_resource(p);
            assert_eq!(ready(&app, 0.8), exit);
            assert_eq!(shown_after_event(&app), Shown { standings: exit, reputation: false });
            app.world_mut().resource_mut::<Progress>().step(0.8, false, false, false);
            assert!(ready(&app, 0.8));

            app.insert_resource(Progress::new(exit, Vec::new()));
            assert_eq!(app.world().resource::<Progress>().page(), if exit { "rewards" } else { "facts" });
            assert!(ready(&app, 0.8));
            assert_eq!(shown_after_event(&app), Shown::default());
        }
    }

    /// The reputation page keeps Select until it has counted.
    #[test]
    fn a_page_can_hold_select() {
        let plain = BoardTiming { enter: 0.4, exit: 0.4, ..Default::default() };
        let own = BoardTiming { blocked: true, ..plain };
        let mut app = App::new();
        let mut p = Progress::new(true, vec![("drivers", plain), (REPUTATION, own)]);
        p.step(0.6, true, false, false);
        p.step(0.5, false, false, false);
        assert_eq!((p.page(), p.selected()), (REPUTATION, false));
        for _ in 0..10 {
            p.step(1., true, false, false);
            assert!(p.selected() && !p.leaving());
        }
        p.block(false, false);
        p.step(0.1, true, false, false);
        assert!(p.leaving() && !p.passed(1));
        p.step(0.5, false, false, false);
        assert!(p.passed(1) && p.page() == "rewards");
        app.insert_resource(p);
        assert_eq!(shown_after_event(&app), Shown { standings: true, reputation: true });
    }
}

pub(crate) fn showing_facts(progress: Option<Res<Progress>>) -> bool {
    progress.is_none_or(|p| !p.exit && p.board().is_none())
}

/// The loading screen app, built but not run, for the front end host.
pub(crate) fn app(args: &[String], career: Option<CareerLoad>) -> Result<App, Box<dyn std::error::Error>> {
    let profile = crate::settings::load(args)?;
    let root = crate::game_root(profile.root.clone())?;
    let labels = Labels::load(&root);
    let text = labels.get("loading").to_owned();
    let exit = career.as_ref().is_some_and(|c| c.exit);
    let (boards, gain) = career.as_ref().and_then(|c| c.standings.as_ref())
        .map_or_else(Default::default, |snapshot| match crate::career_screen::catalogue(&root, &labels) {
            Ok(catalogue) => (
                snapshot.pages(&catalogue, &labels, profile.player_label(), &crate::career_screen::car_names(&root, &labels)),
                snapshot.reputation(&catalogue),
            ),
            Err(error) => {
                eprintln!("loading screen: cannot read career standings ({error})");
                Default::default()
            }
        });
    let mut app = App::new();
    let plugins = crate::with_profile(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "DRIG".into(),
            present_mode: profile.present_mode.unwrap_or_default(),
            ..default()
        }),
        exit_condition: bevy::window::ExitCondition::DontExit,
        ..default()
    }), false);
    // GRID_AUDIO=off: no audio device (silent research runs).
    let plugins = if crate::frame_pacing::audio_off() {
        plugins.disable::<bevy::audio::AudioPlugin>()
    } else {
        plugins
    };
    app.add_plugins(crate::front_end_host::hosted(
        crate::texture_upload::ui_device(plugins),
        crate::front_end_host::Gpu::Ui,
    ));
    crate::hud_sound::install_loading_screen(&mut app, &root, crate::pause_menu::initial_options(&profile, None).effects);
    crate::ui_font::install(&mut app);
    crate::front_font::install_plain(&mut app, &root);
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Text2Show(text))
        .add_systems(Startup, spawn)
        .add_systems(Update, (advance.in_set(ProgressUpdate), animate, fit_loading, fit_strips).chain());
    let shot_name = match career.as_ref() {
        Some(career) if career.exit => "loading-career-exit",
        Some(_) => "loading-career-entry",
        None => "loading",
    };
    crate::frame_pacing::install_window_shots_as(&mut app, shot_name);
    // `GRID_LOADING_WORLD=off`: the plain fallback, for A/B shots and its smoke.
    let world = if crate::dev::var_os("GRID_LOADING_WORLD").is_some_and(|v| v == "off") {
        Err("GRID_LOADING_WORLD=off".to_owned())
    } else {
        let imperial = crate::pause_menu::initial_options(&profile, None).mph;
        install_world(&mut app, &root, &labels, exit, &boards, gain, imperial)
    };
    let (camera, timings) = match world {
        Ok((camera, timings)) => (Some(camera), timings),
        Err(e) => {
            eprintln!("loading screen: no 3D world ({e})");
            (None, Vec::new())
        }
    };
    // The player's controls, as in the menus: the pad's right stick (Fe View
    // Tweak) turns the world's camera on its spring (camera_spring.rs).
    if let Some(camera) = camera {
        let mut postprocess = crate::graphics::PostprocessOptions::default();
        crate::picture::Picture::from_settings(&profile).apply_postprocess(true, &mut postprocess);
        install_picture(&mut app, &root, camera, postprocess);
        let input = profile.input()?;
        let (actions, pad) = crate::input::load(&root, &input, false)?;
        println!("loading_input {input} pad_preset={pad}");
        crate::input::install(&mut app, actions);
    }
    let progress = Progress::new(exit, timings);
    if career.is_some() {
        log_line!("career_loading direction={} page={}", if exit { "exit" } else { "entry" }, progress.page());
    }
    app.insert_resource(progress).insert_resource(WorldCamera(camera))
        .insert_resource(ContinueHint(labels.get("default_buttontext_continue").to_owned()));
    Ok(app)
}

/// The world camera's view angle as the scene saves it. A page with a lens of
/// its own writes it here; [`narrow`] alone writes the `Projection`.
#[derive(Component)]
pub(crate) struct SavedLens(pub(crate) f32);

/// The picture effect and the lens of the world's camera. Without the effect
/// file the world stays as it is drawn.
fn install_picture(app: &mut App, root: &Path, camera: Entity, postprocess: crate::graphics::PostprocessOptions) {
    let world = app.world_mut();
    if let Some(Projection::Perspective(lens)) = world.get::<Projection>(camera) {
        let saved = SavedLens(lens.fov);
        world.entity_mut(camera).insert(saved);
        app.add_systems(Update, narrow.after(crate::fe_world::follow));
    }
    match crate::track_grade::load_loading(root) {
        Ok(effects) => {
            let blur = !crate::mobile::enabled();
            // Before the camera carries the component: Bevy registers what it needs only then.
            crate::track_grade::install(app);
            if blur {
                crate::track_grade::depth_blur::install(app);
            }
            let world = app.world_mut();
            let near = world.get::<Projection>(camera).map_or(0.1, |projection| match projection {
                Projection::Perspective(lens) => lens.near,
                _ => 0.1,
            });
            world.entity_mut(camera).insert((
                bevy::camera::Hdr,
                crate::track_grade::TrackGrade::new(effects, None, postprocess),
            ));
            // The phone keeps its multisampling and goes without the blur.
            if blur {
                if let Some(mut camera) = world.get_mut::<Camera3d>(camera) {
                    let usage = TextureUsages::from(camera.depth_texture_usages) | TextureUsages::TEXTURE_BINDING;
                    camera.depth_texture_usages = usage.into();
                }
                world.entity_mut(camera).insert((
                    Msaa::Off,
                    bevy::anti_alias::smaa::Smaa { preset: bevy::anti_alias::smaa::SmaaPreset::Ultra },
                    DepthBlur { focus: 198.1, falloff: 1040., amount: 0.9, near },
                ));
            }
        }
        Err(error) => eprintln!("loading screen: no picture effect ({error})"),
    }
}

fn narrow(mut cameras: Query<(&SavedLens, &mut Projection)>) {
    for (saved, mut projection) in &mut cameras {
        let Projection::Perspective(lens) = projection.bypass_change_detection() else { continue };
        let fov = crate::camera::front_end_fov(saved.0, lens.aspect_ratio);
        if lens.fov != fov {
            lens.fov = fov;
            projection.set_changed();
        }
    }
}

/// The pages of a loading screen: name and timing.
type NamedBoards = Vec<(&'static str, BoardTiming)>;

fn install_world(
    app: &mut App,
    root: &Path,
    labels: &Labels,
    exit: bool,
    boards: &[crate::results_art::LoadingBoard],
    gain: Option<grid_tools::career::reputation::Gain>,
    imperial: bool,
) -> Result<(Entity, NamedBoards), String> {
    use crate::fe_world::{self, WorldAssets};
    use grid_formats::{osd, pssg};

    let spec = fe_world::LOADING;
    let read = |path: &str| grid_formats::game_fs::read(root.join(path)).map_err(|e| format!("{path}: {e}"));
    let database_bytes = read(spec.package)?;
    let tree = pssg::read_tree(&database_bytes).map_err(|e| format!("{}: {e}", spec.package))?;
    let scene = osd::read_scene(&tree).map_err(|e| format!("{}: {e}", spec.package))?;
    let bundle_bytes = read(spec.bundle)?;
    let bundle = pssg::read_tree(&bundle_bytes).map_err(|e| format!("{}: {e}", spec.bundle))?;
    let params_bytes = read("frontend/fe_paramcontrol.xml")?;
    let params = String::from_utf8_lossy(&params_bytes);
    let assets = WorldAssets { scene, bundle, params: &params };
    // The pages' zones; the facts' own follows the boards on the way to a race.
    let mut zones: Vec<u8> = boards.iter().map(crate::results_art::LoadingBoard::zone).collect();
    if !exit && !boards.is_empty() {
        zones.push(9);
    }
    let mut views = fe_world::zone_views(root, &assets.scene, &tree, spec.root, &zones)?;
    let first = views.first_mut().and_then(Option::take);
    let spec = match &first {
        Some(view) => fe_world::Spec { camera: &view.camera, zone: Some(&view.light.zone), ..spec },
        None => spec,
    };
    let camera = fe_world::install(app, root, &spec, &assets, &tree)?;
    let mut timings: NamedBoards = if boards.is_empty() {
        Vec::new()
    } else {
        let light = |view: &Option<fe_world::ZoneView>| view.as_ref().map(|v| v.light.clone());
        let mut cues: Vec<_> = views.iter().take(boards.len()).map(light).collect();
        cues[0] = light(&first);
        let installed = match crate::results_art::install_loading_boards(app, root, &assets, boards, cues) {
            Ok(timings) => boards.iter().map(crate::results_art::LoadingBoard::name).zip(timings).collect(),
            Err(error) => {
                eprintln!("loading screen: no standings artwork ({error})");
                // Only the facts are left: their view comes first.
                views = views.pop().into_iter().collect();
                Vec::new()
            }
        };
        app.insert_resource(PageViews { views, at: usize::MAX }).add_systems(Update, change_view.after(ProgressUpdate));
        installed
    };
    // The last page before the rewards (flow.xml `c_exit_rep_reward`) [D].
    if let Some(gain) = gain {
        match crate::career_reputation::install(app, root, camera, &assets, &tree, labels, gain, timings.len()) {
            Ok(timing) => timings.push((REPUTATION, timing)),
            Err(error) => eprintln!("loading screen: no reputation page ({error})"),
        }
    }
    if !exit && !crate::dev::var_os("GRID_LOADING_STATS").is_some_and(|v| v == "off")
        && let Err(e) = crate::loading_stats::install(app, root, &assets, labels, imperial)
    {
        eprintln!("loading screen: no stat panel ({e})");
    }
    Ok((camera, timings))
}

/// The camera moves between the pages' zones, by page.
#[derive(Resource)]
struct PageViews {
    views: Vec<Option<crate::fe_world::ZoneView>>,
    at: usize,
}

/// Sends the world's camera to the zone of a new page. [I] The page comes in
/// while the camera moves; whether the original waits for it is not traced.
fn change_view(
    progress: Res<Progress>,
    time: Res<Time>,
    mut pages: ResMut<PageViews>,
    mut cameras: Query<&mut crate::fe_world::WorldCamera>,
) {
    if pages.at == progress.index {
        return;
    }
    pages.at = progress.index;
    let view = pages.views.get_mut(progress.index).and_then(Option::take);
    if let (Some(view), Ok(mut camera)) = (view, cameras.single_mut()) {
        camera.go(view, time.elapsed_secs());
    }
}

#[derive(Resource)]
struct Text2Show(String);

/// The 3D world's camera, which the UI draws over, if the world loaded.
#[derive(Resource)]
struct WorldCamera(Option<Entity>);

#[derive(Resource)]
struct ContinueHint(String);

#[derive(Component)]
struct StandingsHint;

fn spawn(mut commands: Commands, text: Res<Text2Show>, world: Res<WorldCamera>, hint: Res<ContinueHint>, mut images: ResMut<Assets<Image>>) {
    let camera = world.0.unwrap_or_else(|| commands.spawn(Camera2d).id());
    let ring = ring_image(&mut images);
    crate::transition::spawn_bars_with_strips(&mut commands, camera);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            crate::text_layers::TextLayer::Over,
            UiTargetCamera(camera),
        ))
        .with_children(|screen| loading_row(screen, text.0.clone(), Some(ring), ()));
    commands.spawn((
        StandingsHint, crate::text_layers::TextLayer::Over, Text::new(hint.0.clone()), TextColor(Color::WHITE),
        Node { position_type: PositionType::Absolute, right: percent(2.), bottom: percent(6.), ..default() },
        GlobalZIndex(crate::transition::BARS_Z + 1),
        UiTargetCamera(camera), Visibility::Hidden,
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(i32::MAX),
        UiTargetCamera(camera),
        Fade,
    ));
}

fn advance(
    time: Res<Time<Real>>,
    actions: Option<Res<crate::input::Actions>>,
    mut progress: ResMut<Progress>,
    mut repeat: Local<crate::pause_menu::Repeat>,
    mut hint: Query<&mut Visibility, With<StandingsHint>>,
) {
    let dt = time.delta_secs();
    let nav = actions.as_ref().map(|actions| crate::pause_menu::nav(actions, &mut repeat, dt)).unwrap_or_default();
    let auto = progress.board().is_some() && progress.elapsed >= 3. && crate::career_screen::loading_auto();
    progress.step(dt, nav.select || auto, nav.up, nav.down);
    for mut visibility in &mut hint {
        visibility.set_if_neq(if progress.board().is_some() && !progress.leaving && !progress.blocked {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

/// The fade up and the circle, by the app's own clock (each loading screen
/// is a new app, so it starts at zero).
fn animate(
    time: Res<Time>,
    mut fade: Query<&mut BackgroundColor, With<Fade>>,
    rings: Query<&RingImage>,
    mut images: ResMut<Assets<Image>>,
) {
    let t = time.elapsed_secs();
    for mut colour in &mut fade {
        let alpha = (1. - t / FADE_UP).clamp(0., 1.);
        if colour.0.alpha() != alpha {
            colour.0.set_alpha(alpha);
        }
    }
    draw_rings(t, &rings, &mut images);
}
