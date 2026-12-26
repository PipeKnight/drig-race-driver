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
//! - Without the install's world (a read error, or `GRID_LOADING_WORLD=off`
//!   for A/B shots) it falls back to a plain dark screen.
//! - Its own small app: no audio, no gamepad, no size request.

use crate::pause_menu::Labels;
use crate::transition::{RingImage, draw_rings, loading_row, ring_image};
use bevy::prelude::*;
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
}

impl Progress {
    fn new(exit: bool, boards: NamedBoards) -> Self {
        Self { exit, boards, index: 0, elapsed: 0., leaving: false, scroll: 0 }
    }

    pub(crate) fn board(&self) -> Option<usize> {
        (self.index < self.boards.len()).then_some(self.index)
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
        let Some(&(_, timing)) = self.boards.get(self.index) else { return };
        if self.leaving {
            if self.elapsed >= timing.exit {
                self.index += 1;
                self.elapsed = 0.;
                self.leaving = false;
                self.scroll = 0;
                log_line!("career_loading page={}", self.page());
            }
        } else if self.elapsed >= timing.enter.max(FADE_UP) {
            if up {
                self.scroll = self.scroll.saturating_sub(1);
            }
            if down {
                self.scroll = (self.scroll + 1).min(timing.max_scroll);
            }
            if select {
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

#[cfg(not(target_os = "android"))]
pub(crate) fn showed_exit_standings(app: &App) -> bool {
    app.world().get_resource::<Progress>().is_some_and(|p| p.exit && !p.boards.is_empty() && p.board().is_none())
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn career_loading_waits_for_every_page_then_uses_its_direction() {
        let timing = BoardTiming { enter: 0.4, exit: 0.4, max_scroll: 2 };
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
            assert_eq!(showed_exit_standings(&app), exit);
            app.world_mut().resource_mut::<Progress>().step(0.8, false, false, false);
            assert!(ready(&app, 0.8));

            app.insert_resource(Progress::new(exit, Vec::new()));
            assert_eq!(app.world().resource::<Progress>().page(), if exit { "rewards" } else { "facts" });
            assert!(ready(&app, 0.8));
            assert!(!showed_exit_standings(&app));
        }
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
    let boards = career.as_ref().and_then(|c| c.standings.as_ref())
        .map_or_else(Vec::new, |snapshot| match crate::career_screen::catalogue(&root, &labels) {
            Ok(catalogue) => snapshot.pages(&catalogue, &labels, profile.player_label(), &crate::career_screen::car_names(&root, &labels)),
            Err(error) => {
                eprintln!("loading screen: cannot read career standings ({error})");
                Vec::new()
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
    app.insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.095)))
        .insert_resource(Text2Show(text))
        .add_systems(Startup, spawn)
        .add_systems(Update, (advance.in_set(ProgressUpdate), animate).chain());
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
        install_world(&mut app, &root, &labels, exit, &boards, imperial)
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
    if camera.is_some() {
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

/// The pages of a loading screen: name and timing.
type NamedBoards = Vec<(&'static str, BoardTiming)>;

fn install_world(
    app: &mut App,
    root: &Path,
    labels: &Labels,
    exit: bool,
    boards: &[crate::results_art::LoadingBoard],
    imperial: bool,
) -> Result<(Entity, NamedBoards), String> {
    use crate::fe_world::{self, WorldAssets};
    use grid_formats::{osd, pssg};

    let spec = &fe_world::LOADING;
    let read = |path: &str| grid_formats::game_fs::read(root.join(path)).map_err(|e| format!("{path}: {e}"));
    let database_bytes = read(spec.package)?;
    let tree = pssg::read_tree(&database_bytes).map_err(|e| format!("{}: {e}", spec.package))?;
    let scene = osd::read_scene(&tree).map_err(|e| format!("{}: {e}", spec.package))?;
    let bundle_bytes = read(spec.bundle)?;
    let bundle = pssg::read_tree(&bundle_bytes).map_err(|e| format!("{}: {e}", spec.bundle))?;
    let params_bytes = read("frontend/fe_paramcontrol.xml")?;
    let params = String::from_utf8_lossy(&params_bytes);
    let assets = WorldAssets { scene, bundle, params: &params };
    let camera = fe_world::install(app, root, spec, &assets, &tree)?;
    let timings = if boards.is_empty() {
        Vec::new()
    } else {
        match crate::results_art::install_loading_boards(app, root, camera, &assets, boards) {
            Ok(timings) => boards.iter().map(crate::results_art::LoadingBoard::name).zip(timings).collect(),
            Err(error) => {
                eprintln!("loading screen: no standings artwork ({error})");
                Vec::new()
            }
        }
    };
    if !exit && !crate::dev::var_os("GRID_LOADING_STATS").is_some_and(|v| v == "off")
        && let Err(e) = crate::loading_stats::install(app, root, camera, &assets, labels, imperial)
    {
        eprintln!("loading screen: no stat panel ({e})");
    }
    Ok((camera, timings))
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
        Node { position_type: PositionType::Absolute, right: px(32.), bottom: px(88.), ..default() },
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
        visibility.set_if_neq(if progress.board().is_some() && !progress.leaving {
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
