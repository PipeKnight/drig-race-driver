//! AUTHORED: the hand on View Car's free look (garage_look.rs). A mouse drag,
//! one finger, the right stick, the arrow keys or the D-pad turn and tilt; the
//! wheel, two fingers, the triggers or Page Up and Page Down zoom. A short
//! click or tap ends the view, as Back and Select do.
use super::*;
use crate::garage_look::Steer;
use crate::garage_world::GarageCamera;
use crate::input::{Action as Held, Actions, MenuDevice, PlayerPad};
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::window::{CursorMoved, PrimaryWindow};

/// Radians for a drag over the window's height.
const DRAG: f32 = 3.6;
/// Radians a second at full stick: turn and tilt.
const STICK: [f32; 2] = [1.7, 1.1];
/// Of the distance a second at a full trigger, and at one notch of the wheel.
const TRIGGER: f32 = 1.4;
const NOTCH: f32 = 0.18;
const DEAD_ZONE: f32 = 0.15;
/// A click or tap goes no further, in shares of the window's height, and is no
/// longer, in seconds.
const SLOP: f32 = 0.015;
const SHORT: f32 = 0.5;

/// A pressed button or finger, in heights of the window.
#[derive(Clone, Copy, Debug)]
struct Touching {
    id: u64,
    from: Vec2,
    at: Vec2,
    held: f32,
    drags: bool,
}

/// The mouse among the fingers.
const MOUSE: u64 = u64::MAX;

/// What is down in a frame: who, where, and whether it has just come.
type Down = (u64, Vec2, bool);

/// The mouse button and the fingers that came down on the view.
#[derive(Default)]
pub(super) struct Hand {
    down: Vec<Touching>,
    /// More than one finger took part: lifting them is no tap.
    several: bool,
}

impl Hand {
    /// One frame's drag and pinch, and whether a short press has ended.
    fn step(&mut self, now: &[Down], dt: f32) -> (Steer, bool) {
        let mut tapped = false;
        self.down.retain(|t| {
            let stays = now.iter().any(|(id, ..)| *id == t.id);
            tapped |= !stays && !t.drags && t.held < SHORT;
            stays
        });
        tapped &= !self.several && self.down.is_empty();
        let spread = |down: &[Touching]| down.first().zip(down.get(1)).map(|(a, b)| a.at.distance(b.at).max(0.02));
        let (before, was) = (spread(&self.down), self.down.first().map(|t| (t.id, t.at)));
        for &(id, at, fresh) in now {
            if let Some(t) = self.down.iter_mut().find(|t| t.id == id) {
                t.at = at;
                t.held += dt;
                t.drags |= t.from.distance(at) > SLOP;
            } else if fresh {
                self.down.push(Touching { id, from: at, at, held: 0., drags: false });
                self.several |= self.down.len() > 1;
            }
        }
        let mut steer = Steer::default();
        match (before, spread(&self.down)) {
            (Some(before), Some(now)) => steer.zoom = (now / before).ln(),
            // The picture follows the hand: the camera goes the other way.
            (None, None) => {
                if let (Some((id, was)), Some(t)) = (was, self.down.first())
                    && t.id == id
                    && t.drags
                {
                    let by = (t.at - was) * DRAG;
                    (steer.turn, steer.tilt) = (-by.x, by.y);
                }
            }
            _ => {}
        }
        if self.down.is_empty() {
            self.several = false;
        }
        (steer, tapped)
    }
}

/// A stick beyond its dead zone.
fn stick(way: Vec2) -> Vec2 {
    let far = way.length();
    if far <= DEAD_ZONE { Vec2::ZERO } else { way / far * ((far - DEAD_ZONE) / (1. - DEAD_ZONE)).min(1.) }
}

/// The right stick's turn and the triggers' zoom.
fn sticks(pad: &Gamepad) -> (Vec2, f32) {
    let trigger = |button| ((pad.get(button).unwrap_or(0.) - DEAD_ZONE) / (1. - DEAD_ZONE)).clamp(0., 1.);
    (stick(pad.right_stick()), trigger(GamepadButton::RightTrigger2) - trigger(GamepadButton::LeftTrigger2))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn look(
    screen: Res<Screen>,
    camera: Option<ResMut<GarageCamera>>,
    mut actions: ResMut<Actions>,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (mouse, scroll, mut moves): (Res<ButtonInput<MouseButton>>, Res<AccumulatedMouseScroll>, MessageReader<CursorMoved>),
    (touches, mobile): (Res<Touches>, Option<Res<crate::touch_controls::Mobile>>),
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad), With<PlayerPad>>,
    mut hand: Local<Hand>,
    mut pointer: Local<Option<Vec2>>,
) {
    let moved = moves.read().last().map(|m| m.position);
    let (Some(mut camera), Ok(window)) = (camera, windows.single()) else { return };
    // The place outlives the window's edge while a drag goes on.
    *pointer = moved.or(window.cursor_position()).or(*pointer);
    if !screen.showroom.viewing || !camera.presenting() {
        *hand = Hand::default();
        return;
    }
    let (dt, height) = (time.delta_secs().min(0.1), window.height().max(1.));
    let mut down: Vec<Down> = Vec::new();
    for touch in touches.iter() {
        let fresh = touches.just_pressed(touch.id());
        let share = touch.position() / window.size().max(Vec2::ONE);
        // A finger on a menu's touch button works that button.
        if !(fresh && mobile.as_ref().is_some_and(|m| m.on_menu_button(share))) {
            down.push((touch.id(), touch.position() / height, fresh));
        }
    }
    if mouse.pressed(MouseButton::Left) && let Some(at) = *pointer {
        down.push((MOUSE, at / height, mouse.just_pressed(MouseButton::Left)));
    }
    // Down and up again within one frame.
    let quick = mouse.just_pressed(MouseButton::Left) && !mouse.pressed(MouseButton::Left)
        || touches.iter_just_pressed().any(|touch| {
            touches.get_pressed(touch.id()).is_none()
                && !mobile.as_ref().is_some_and(|m| m.on_menu_button(touch.position() / window.size().max(Vec2::ONE)))
        });
    let (mut steer, tapped) = hand.step(&down, dt);
    if tapped || quick && down.is_empty() {
        camera.skip();
        return;
    }
    let mut device = touches.iter().next().map(|_| MenuDevice::Touch);
    if device.is_none() && !steer.still() {
        device = Some(MenuDevice::Mouse);
    }
    steer.zoom += NOTCH * match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 30.,
    };
    // The arrow keys, the D-pad, the left stick and the arrows on a phone.
    let on = |action| f32::from(u8::from(actions.down(action)));
    let mut way = Vec2::new(on(Held::MenuRight) - on(Held::MenuLeft), on(Held::MenuUp) - on(Held::MenuDown));
    if let Some((_, pad)) = pads.iter().min_by_key(|(entity, _)| *entity) {
        let (turned, zoom) = sticks(pad);
        if turned != Vec2::ZERO || zoom != 0. {
            device = Some(MenuDevice::Gamepad);
        }
        way += turned;
        steer.zoom += zoom * TRIGGER * dt;
    }
    let way = way.clamp(Vec2::NEG_ONE, Vec2::ONE);
    let pressed = |all: [KeyCode; 3]| f32::from(u8::from(keys.any_pressed(all)));
    let zoom = pressed([KeyCode::PageUp, KeyCode::Equal, KeyCode::NumpadAdd])
        - pressed([KeyCode::PageDown, KeyCode::Minus, KeyCode::NumpadSubtract]);
    if zoom != 0. {
        device = Some(MenuDevice::Keyboard);
    }
    steer.turn += way.x * STICK[0] * dt;
    steer.tilt += way.y * STICK[1] * dt;
    steer.zoom += zoom * TRIGGER * dt;
    if let Some(device) = device.filter(|device| *device != actions.menu_device()) {
        actions.point_menu(device);
    }
    camera.steer(steer, dt);
}

/// Hands for films (`GRID_LOOK_FINGERS`): each finger as
/// `ID:T,X,Y:T,X,Y...` with `T` seconds after View Car's picture is there and
/// `X`, `Y` in shares of the window, parted by `;`. 0 is the mouse with its
/// button down; `wheel:T,N,0:T,N,0` turns the wheel to `N` notches. They come
/// in as the system's own events do. `GRID_LOOK_FILM=FPS,DIR` saves every
/// picture from then on, each a step of 1/FPS seconds however long it takes.
pub(super) struct Rehearsal {
    hands: Vec<(Option<u64>, Vec<[f32; 3]>)>,
    film: Option<(f32, std::path::PathBuf)>,
}

impl Rehearsal {
    fn read(hands: &str, film: &str) -> Self {
        let place = |part: &str| part.split(',').filter_map(|n| n.trim().parse().ok()).collect::<Vec<f32>>().try_into().ok();
        let hand = |text: &str| -> Option<(Option<u64>, Vec<[f32; 3]>)> {
            let mut parts = text.split(':');
            let id = match parts.next()?.trim() {
                "wheel" => None,
                id => Some(id.parse().ok()?),
            };
            Some((id, parts.filter_map(place).collect()))
        };
        let film = film.split_once(',').and_then(|(fps, dir)| Some((fps.parse::<f32>().ok().filter(|f| *f > 0.)?, dir.into())));
        Self { hands: hands.split(';').filter_map(hand).collect(), film }
    }
}

/// Where a hand on `way` is at `clock`; none before and after it.
fn along(way: &[[f32; 3]], clock: f32) -> Option<Vec2> {
    let next = way.iter().position(|p| p[0] > clock).filter(|n| *n > 0)?;
    let ([t0, x0, y0], [t1, x1, y1]) = (way[next - 1], way[next]);
    Some(Vec2::new(x0, y0).lerp(Vec2::new(x1, y1), (clock - t0) / (t1 - t0).max(0.001)))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn rehearse(
    mut commands: Commands,
    camera: Option<Res<GarageCamera>>,
    time: Res<Time<Real>>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut touches: MessageWriter<bevy::input::touch::TouchInput>,
    (mut moves, mut buttons, mut wheel): (
        MessageWriter<CursorMoved>,
        MessageWriter<bevy::input::mouse::MouseButtonInput>,
        MessageWriter<bevy::input::mouse::MouseWheel>,
    ),
    mut clock: Local<Option<f32>>,
    mut taken: Local<usize>,
    mut last: Local<BTreeMap<usize, Vec2>>,
) {
    use bevy::input::{ButtonState, mouse, touch::{TouchInput, TouchPhase}};
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    static REHEARSAL: std::sync::OnceLock<Rehearsal> = std::sync::OnceLock::new();
    let rehearsal = REHEARSAL.get_or_init(|| {
        let text = |name| crate::dev::var(name).unwrap_or_default();
        Rehearsal::read(&text("GRID_LOOK_FINGERS"), &text("GRID_LOOK_FILM"))
    });
    let Ok((window, size)) = windows.single().map(|(entity, window)| (entity, window.size())) else { return };
    if clock.is_none() && !camera.is_some_and(|camera| camera.may_look()) {
        return;
    }
    let now = clock.map_or(0., |clock| clock + time.delta_secs());
    *clock = Some(now);
    if let Some((fps, dir)) = &rehearsal.film {
        if *taken == 0 {
            commands.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1. / fps)));
        }
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("{:05}.png", *taken))));
        *taken += 1;
    }
    for (hand, (id, way)) in rehearsal.hands.iter().enumerate() {
        let (was, at) = (last.get(&hand).copied(), along(way, now));
        let place = at.or(was).unwrap_or_default();
        match at {
            Some(at) => last.insert(hand, at),
            None => last.remove(&hand),
        };
        let (Some(id), position) = (*id, place * size) else {
            let y = place.x - was.unwrap_or_default().x;
            if at.is_some() && y != 0. {
                wheel.write(mouse::MouseWheel { unit: MouseScrollUnit::Line, x: 0., y, window, phase: TouchPhase::Moved });
            }
            continue;
        };
        let phase = match (was, at) {
            (None, Some(_)) => TouchPhase::Started,
            (Some(_), Some(_)) => TouchPhase::Moved,
            (Some(_), None) => TouchPhase::Ended,
            (None, None) => continue,
        };
        if id != 0 {
            touches.write(TouchInput { phase, position, window, force: None, id });
            continue;
        }
        moves.write(CursorMoved { window, position, delta: None });
        let state = match phase {
            TouchPhase::Started => ButtonState::Pressed,
            TouchPhase::Ended => ButtonState::Released,
            _ => continue,
        };
        buttons.write(mouse::MouseButtonInput { button: MouseButton::Left, state, window });
    }
}

impl Screen {
    /// The hints of View Car's picture.
    pub(super) fn look_sheet(&self) -> Sheet {
        let back = Prompt::new(Key::Back, self.text("default_buttontext_back", "Back"));
        let prompts = vec![back, Prompt::new(Key::Turn, "Turn"), Prompt::new(Key::Zoom, "Zoom")];
        Sheet { prompts, foot: true, ..Sheet::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;

    /// One finger or the mouse: where it is in each frame.
    fn play(hand: &mut Hand, id: u64, way: &[Vec2]) -> (Steer, bool) {
        let mut all = Steer::default();
        for (i, at) in way.iter().enumerate() {
            let (steer, tapped) = hand.step(&[(id, *at, i == 0)], DT);
            assert!(!tapped, "still down");
            all.turn += steer.turn;
            all.tilt += steer.tilt;
        }
        let (steer, tapped) = hand.step(&[], DT);
        assert!(steer.still());
        (all, tapped)
    }

    #[test]
    fn a_short_press_ends_the_view_and_a_drag_does_not() {
        for id in [MOUSE, 3] {
            let mut hand = Hand::default();
            let at = Vec2::new(0.8, 0.5);
            // A click, also one with an unsteady hand.
            assert_eq!(play(&mut hand, id, &[at; 6]), (Steer::default(), true));
            assert_eq!(play(&mut hand, id, &[at, at + 0.005, at - 0.004]), (Steer::default(), true));
            // Held without a move, it was no click.
            assert_eq!(play(&mut hand, id, &[at; 40]), (Steer::default(), false));
            // A drag to the right takes the camera to its left, one down raises it.
            let way: Vec<Vec2> = (0..8).map(|i| at + Vec2::new(0.02, 0.01) * i as f32).collect();
            let (steer, tapped) = play(&mut hand, id, &way);
            assert!(!tapped && steer.turn < -0.3 && steer.tilt > 0.1, "{steer:?}");
            // Nor is one that comes back to where it began.
            assert!(!play(&mut hand, id, &[at, at + 0.1, at]).1);
        }
        // The press that opened the view is no press on it.
        let mut hand = Hand::default();
        assert_eq!(hand.step(&[(MOUSE, Vec2::ONE, false)], DT), (Steer::default(), false));
        assert_eq!(hand.step(&[], DT), (Steer::default(), false));
    }

    #[test]
    fn two_fingers_zoom_and_are_no_tap() {
        let mut hand = Hand::default();
        let (a, b) = (Vec2::new(0.5, 0.5), Vec2::new(0.9, 0.5));
        hand.step(&[(1, a, true)], DT);
        assert!(hand.step(&[(1, a, false), (2, b, true)], DT).0.still());
        let (steer, _) = hand.step(&[(1, a - Vec2::X * 0.1, false), (2, b + Vec2::X * 0.1, false)], DT);
        assert!((steer.zoom - 1.5f32.ln()).abs() < 1e-4 && steer.turn == 0. && steer.tilt == 0., "{steer:?}");
        let (steer, _) = hand.step(&[(1, a, false), (2, b, false)], DT);
        assert!(steer.zoom < -0.4, "together: farther away");
        // One goes, then the other: neither a jump nor a tap.
        assert_eq!(hand.step(&[(2, b, false)], DT), (Steer::default(), false));
        assert_eq!(hand.step(&[], DT), (Steer::default(), false));
        assert_eq!(play(&mut hand, 4, &[a; 3]), (Steer::default(), true), "the next tap counts again");
    }

    #[test]
    fn a_resting_stick_does_nothing() {
        assert_eq!(stick(Vec2::new(0.1, -0.1)), Vec2::ZERO);
        assert!((stick(Vec2::new(0., -1.)) - Vec2::NEG_Y).length() < 1e-5);
        assert!(stick(Vec2::new(0.2, 0.)).x < 0.07, "it begins gently");
    }

    #[test]
    fn the_right_stick_turns_and_the_triggers_zoom() {
        let mut pad = Gamepad::default();
        assert_eq!(sticks(&pad), (Vec2::ZERO, 0.));
        pad.analog_mut().set(GamepadAxis::RightStickX, 1.);
        pad.analog_mut().set(GamepadButton::RightTrigger2, 1.);
        let (turned, zoom) = sticks(&pad);
        assert!((turned - Vec2::X).length() < 1e-5 && (zoom - 1.).abs() < 1e-5, "{turned} {zoom}");
        pad.analog_mut().set(GamepadButton::LeftTrigger2, 1.);
        assert_eq!(sticks(&pad).1, 0.);
    }

    #[test]
    fn a_rehearsed_hand_follows_its_way() {
        let rehearsal = Rehearsal::read("0:1,0.2,0.5:3,0.4,0.5;wheel:0,0,0:2,-8,0;x:1,2,3", "60,/tmp/film");
        assert_eq!(rehearsal.film, Some((60., "/tmp/film".into())));
        let ids: Vec<_> = rehearsal.hands.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [Some(0), None]);
        let way = &rehearsal.hands[0].1;
        assert_eq!((along(way, 0.5), along(way, 3.)), (None, None));
        assert!((along(way, 2.).unwrap() - Vec2::new(0.3, 0.5)).length() < 1e-5);
        assert_eq!(along(&rehearsal.hands[1].1, 1.), Some(Vec2::new(-4., 0.)));
    }
}
