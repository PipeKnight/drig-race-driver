//! A paused race, the garage and the menus run at a lower frame rate on phones
//! while nobody touches them (docs/ANDROID_CPU.md section 4).
//!
//! A pause menu over the race draws the whole scene, so a phone stays as busy
//! and gets as hot as while driving: 2.4 of 2.5 busy cores in a player's log.
//! Little moves there: flags, water and animated signs; in the garage the
//! camera sways (owner, 1 January 2027: 30 frames a second cannot be seen
//! there on a small screen). After [`QUIET_S`] without any input, frames come
//! at [`REST_HZ`], unless a camera move, a fade or the shader warm-up runs.
//! The first touch, key, mouse or gamepad movement ends it in the frame that
//! reads it, at most one resting frame after it happened.
//!
//! Only the sleep at the end of the frame changes (refresh_pace.rs); nothing
//! is left out of a frame. `GRID_REST_HZ=0` turns it off, another value sets
//! the rate, also on systems that do not rest by default.
use crate::refresh_pace::RefreshPace;
use bevy::input::gamepad::GamepadEvent;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
use bevy::input::touch::{TouchInput, Touches};
use bevy::prelude::*;

/// Frames a second at rest.
pub(crate) const REST_HZ: f32 = 30.;
/// Seconds without input before the rate drops: menu movements have ended.
const QUIET_S: f32 = 2.;

#[derive(Resource)]
struct Rest {
    hz: f32,
    quiet: f32,
    camera: GlobalTransform,
    /// Seconds a scene that could rest has not, for the log.
    waited: f32,
    /// The frame times since the player came back, for the log.
    woken: Option<Vec<f32>>,
}

/// After this long without a rest the log says what prevents it.
const WAITED_S: f32 = 5.;
/// Frames in the log line after a rest.
const WOKEN: usize = 30;

/// A menu without the garage behind it: nothing moves by itself.
#[derive(Resource)]
struct FlatMenu;

/// [`Scene::busy`] while a race runs: no scene that could rest.
const RACE: &str = "race";

/// The same view but for rounding. A paused race still blends the camera
/// between two equal places by the fixed clock's fraction
/// (`drive_present::ShownShots`), and each fraction rounds differently: up to
/// 0.5 mm some kilometres from the origin.
fn still(a: &GlobalTransform, b: &GlobalTransform) -> bool {
    let (a, b) = (a.affine(), b.affine());
    a.translation.abs_diff_eq(b.translation, 2e-3) && a.matrix3.abs_diff_eq(b.matrix3, 1e-5)
}

/// What is on the screen.
#[derive(bevy::ecs::system::SystemParam)]
struct Scene<'w, 's> {
    pause: Option<Res<'w, crate::pause_menu::PauseMenu>>,
    garage: Option<Res<'w, crate::garage_world::GarageCamera>>,
    flat: Option<Res<'w, FlatMenu>>,
    fade: Option<Res<'w, crate::transition::Fade>>,
    warmup: Option<Res<'w, crate::pipeline_warmup::Warmup>>,
    camera: Query<'w, 's, &'static GlobalTransform, With<crate::ViewerCamera>>,
}

impl Scene<'_, '_> {
    /// What moves and needs the full rate, `None` when nothing does. `place`
    /// is the camera's place in the frame before.
    fn busy(&self, place: &mut GlobalTransform) -> Option<&'static str> {
        let before = std::mem::replace(place, self.camera.iter().next().copied().unwrap_or_default());
        match &self.garage {
            Some(garage) if garage.settled() => {}
            Some(_) => return Some("garage"),
            None if self.flat.is_some() => {}
            None if self.pause.as_ref().is_none_or(|menu| !menu.open) => return Some(RACE),
            None if still(place, &before) => {}
            None => return Some("camera"),
        }
        if self.fade.as_ref().is_some_and(|fade| !fade.done() || fade.loading) {
            return Some("fade");
        }
        self.warmup.as_ref().is_some_and(|warmup| !warmup.ready()).then_some("warmup")
    }
}

/// Everything a player can touch.
#[derive(bevy::ecs::system::SystemParam)]
struct Inputs<'w, 's> {
    touches: Option<Res<'w, Touches>>,
    touch: MessageReader<'w, 's, TouchInput>,
    keys: MessageReader<'w, 's, KeyboardInput>,
    buttons: MessageReader<'w, 's, MouseButtonInput>,
    motion: MessageReader<'w, 's, MouseMotion>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    pads: MessageReader<'w, 's, GamepadEvent>,
    held_keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    held_buttons: Option<Res<'w, ButtonInput<MouseButton>>>,
    gamepads: Query<'w, 's, &'static Gamepad>,
}

/// A stick pushed this far is being used.
const STICK: f32 = 0.25;

impl Inputs<'_, '_> {
    /// A key, button or stick that is held says nothing new, yet it scrolls a
    /// list or turns the camera.
    fn held(&self) -> bool {
        self.touches.as_ref().is_some_and(|t| t.iter().next().is_some())
            || self.held_keys.as_ref().is_some_and(|k| k.get_pressed().next().is_some())
            || self.held_buttons.as_ref().is_some_and(|b| b.get_pressed().next().is_some())
            || self.gamepads.iter().any(|pad| {
                pad.get_pressed().next().is_some() || [pad.left_stick(), pad.right_stick()].iter().any(|s| s.length() > STICK)
            })
    }

    /// Input since the last call, or something that is still held.
    fn any(&mut self) -> bool {
        // Every reader has to be read, so no short circuit.
        let new = [
            self.touch.read().count(),
            self.keys.read().count(),
            self.buttons.read().count(),
            self.motion.read().count(),
            self.wheel.read().count(),
            self.pads.read().count(),
        ];
        new.iter().any(|&n| n > 0) || self.held()
    }
}

fn rest(
    mut rest: ResMut<Rest>,
    mut pace: ResMut<RefreshPace>,
    mut inputs: Inputs,
    time: Res<Time<Real>>,
    scene: Scene,
) {
    let touched = inputs.any();
    let busy = scene.busy(&mut rest.camera);
    rest.quiet = if touched || busy.is_some() { 0. } else { rest.quiet + time.delta_secs() };
    let on = rest.quiet >= QUIET_S;
    let before = rest.waited;
    rest.waited = if on || busy == Some(RACE) { 0. } else { before + time.delta_secs() };
    if before < WAITED_S && rest.waited >= WAITED_S {
        println!("rest_pace waits reason={} touched={touched}", busy.unwrap_or("none"));
    }
    if on != pace.resting() {
        pace.set_rest(on.then_some(rest.hz));
        println!("rest_pace on={on} hz={} touched={touched} frame_ms={:.1}", rest.hz, time.delta_secs() * 1000.);
        rest.woken = (!on).then(|| Vec::with_capacity(WOKEN));
        return;
    }
    if let Some(mut frames) = rest.woken.take() {
        frames.push(time.delta_secs() * 1000.);
        if frames.len() < WOKEN {
            rest.woken = Some(frames);
        } else {
            let frames = frames.iter().map(|ms| format!("{ms:.1}")).collect::<Vec<_>>().join("/");
            println!("rest_pace woken frames_ms={frames}");
        }
    }
}

/// The resting rate, if this system rests: phones by default.
fn rate(given: Option<&str>, phone: bool) -> Option<f32> {
    let hz = given.and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(if phone { REST_HZ } else { 0. });
    (hz >= 1.).then_some(hz)
}

/// After [`crate::refresh_pace::install`].
pub(crate) fn install(app: &mut App) {
    let phone = crate::mobile::enabled() || cfg!(target_os = "ios");
    if let Some(hz) = rate(crate::dev::var("GRID_REST_HZ").ok().as_deref(), phone) {
        app.insert_resource(Rest { hz, quiet: 0., camera: default(), waited: 0., woken: None })
            .add_systems(Last, rest.before(crate::refresh_pace::pace));
    }
}

/// [`install`] for a menu app without the garage's 3D scene.
pub(crate) fn install_menu(app: &mut App) {
    app.insert_resource(FlatMenu);
    install(app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refresh_pace::{Limit, Mode};
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn race() -> App {
        let mut app = App::new();
        app.add_plugins((bevy::time::TimePlugin, bevy::input::InputPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .insert_resource(RefreshPace::new(Mode::Off, None, Limit::Off))
            .insert_resource(Rest { hz: REST_HZ, quiet: 0., camera: default(), waited: 0., woken: None })
            .add_systems(Last, rest);
        let mut menu = crate::pause_menu::PauseMenu::new(crate::pause_menu::Variant::FreeRace, false, false, default());
        menu.open = true;
        app.insert_resource(menu);
        app.world_mut().spawn((crate::ViewerCamera, GlobalTransform::default()));
        app
    }

    fn rests_after(app: &mut App, frames: usize) -> bool {
        (0..frames).for_each(|_| app.update());
        app.world().resource::<RefreshPace>().resting()
    }

    #[test]
    fn a_paused_race_rests_until_it_is_touched() {
        let mut app = race();
        assert!(!rests_after(&mut app, 15));
        assert!(rests_after(&mut app, 10));
        assert_eq!(app.world().resource::<RefreshPace>().target_hz(), Some(REST_HZ));
        app.world_mut().write_message(MouseMotion { delta: Vec2::X });
        assert!(!rests_after(&mut app, 1), "the first input ends it in its own frame");
        assert!(!rests_after(&mut app, 15));
        assert!(rests_after(&mut app, 10));
        app.world_mut().resource_mut::<crate::pause_menu::PauseMenu>().open = false;
        assert!(!rests_after(&mut app, 1), "the race goes on at its full rate");
        assert!(!rests_after(&mut app, 40));
    }

    #[test]
    fn a_moving_camera_does_not_rest() {
        let mut app = race();
        for i in 0..40 {
            let mut cameras = app.world_mut().query_filtered::<&mut GlobalTransform, With<crate::ViewerCamera>>();
            *cameras.single_mut(app.world_mut()).unwrap() = GlobalTransform::from_xyz(i as f32, 0., 0.);
            assert!(!rests_after(&mut app, 1));
        }
        assert!(rests_after(&mut app, 25));
    }

    /// The view of a paused race: the same shot, blended with itself by another
    /// fraction each frame.
    #[test]
    fn a_still_camera_that_is_blended_rests() {
        for eye in [Vec3::new(-89.41224, -9.436204, 29.583216), Vec3::new(3571.377, 41.13, -2893.71)] {
            let mut app = race();
            let shot = crate::camera::Shot {
                eye,
                rotation: Quat::from_euler(EulerRot::YXZ, 1.234, -0.21, 0.013),
                fov: 1.,
                near: None,
            };
            let mut shots = crate::drive_present::ShownShots::default();
            let (mut last, mut moved) = (GlobalTransform::default(), 0);
            for i in 0..60 {
                let shown = shots.show(shot, (0, 153, 200), false, (i as f32 * 0.377).fract());
                let place = GlobalTransform::from(Transform::from_translation(shown.eye).with_rotation(shown.rotation));
                moved += u32::from(place != last);
                last = place;
                let mut cameras = app.world_mut().query_filtered::<&mut GlobalTransform, With<crate::ViewerCamera>>();
                *cameras.single_mut(app.world_mut()).unwrap() = place;
                app.update();
            }
            assert!(moved > 10, "rounding moves it: {moved}");
            assert!(app.world().resource::<RefreshPace>().resting(), "{eye}");
        }
    }

    /// A slow camera move is still far above the rounding.
    #[test]
    fn a_slow_camera_is_not_still() {
        let at = |x: f32, turn: f32| GlobalTransform::from(Transform::from_xyz(x, 0., 0.).with_rotation(Quat::from_rotation_y(turn)));
        assert!(still(&at(1., 0.5), &at(1., 0.5)));
        assert!(!still(&at(1., 0.5), &at(1.004, 0.5)), "a quarter of a metre a second");
        assert!(!still(&at(1., 0.5), &at(1., 0.50003)), "a tenth of a degree a second");
    }

    /// A list scrolls on while its key is held, without any new input.
    #[test]
    fn a_held_key_keeps_the_full_rate() {
        let mut app = race();
        assert!(rests_after(&mut app, 25));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowDown);
        assert!(!rests_after(&mut app, 1));
        assert!(!rests_after(&mut app, 40));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ArrowDown);
        assert!(rests_after(&mut app, 25));
    }

    /// A menu needs no open pause menu; a fade keeps the full rate.
    #[test]
    fn a_menu_rests_but_not_under_a_fade() {
        let mut app = race();
        app.world_mut().resource_mut::<crate::pause_menu::PauseMenu>().open = false;
        assert!(!rests_after(&mut app, 40));
        app.insert_resource(FlatMenu);
        assert!(!rests_after(&mut app, 15));
        assert!(rests_after(&mut app, 10));
        app.insert_resource(crate::transition::Fade::black(Some(crate::transition::Start::Race)));
        assert!(!rests_after(&mut app, 40), "loading");
        app.insert_resource(crate::transition::Fade::clear());
        assert!(rests_after(&mut app, 25));
    }

    #[test]
    fn phones_rest_by_default() {
        assert_eq!((rate(None, true), rate(None, false)), (Some(REST_HZ), None));
        assert_eq!((rate(Some("0"), true), rate(Some("20"), false)), (None, Some(20.)));
    }
}
