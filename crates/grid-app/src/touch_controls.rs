//! Phone controls (P11, docs/ANDROID.md "Controls"): on-screen touch zones
//! and steering by tilt, drag, buttons or a virtual stick feed the original
//! action layer like keyboard keys and a pad's stick and triggers (docs/PLATFORMS_AND_INPUT_RESEARCH.md 6.2). Touch and tilt are
//! not original GRID inputs; the layout, sizes and defaults are AUTHORED.
//!
//! The zone layout is pure and platform independent, and so are the rules for
//! the fingers on it (`touch_fingers.rs`). The Bevy glue reads `Touches`, so
//! the HUD also runs on a desktop with `[input] touch = on`, where the left
//! mouse button is a finger too; only the tilt sensor is Android-only
//! (`android_sensor.rs`).
use crate::tilt::{self, Tilt};
use crate::touch_fingers::{Feel, Fingers, Held, STICK_REACH, Touch};
use crate::touch_layout::{Changes, Placed, placed};
use bevy::input::{InputSystems, touch::Touches};
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowFocused};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Throttle,
    Brake,
    Handbrake,
    GearUp,
    GearDown,
    Pause,
    LookBack,
    ChangeView,
    Recentre,
    SteerLeft,
    SteerRight,
    /// Dragging sideways from the first contact steers.
    DragArea,
    /// The virtual stick.
    Stick,
    MenuUp,
    MenuDown,
    MenuLeft,
    MenuRight,
    MenuSelect,
    MenuBack,
}

pub const BUTTONS: usize = 19;

impl Button {
    /// An area whose finger steers by its place instead of pressing a button.
    pub fn steers(self) -> bool {
        matches!(self, Self::DragArea | Self::Stick)
    }
}

/// How the player steers (`[input] touch_steering`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steering {
    Tilt(tilt::Settings),
    Drag,
    Buttons,
    Stick,
}

/// What the player chose for the touch controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub steering: Steering,
    pub feel: Feel,
    pub changes: Changes,
    /// Left-handed: gas and brake on the left.
    pub mirrored: bool,
}

impl From<Steering> for Setup {
    fn from(steering: Steering) -> Self {
        Self { steering, feel: Feel::default(), changes: Changes::default(), mirrored: false }
    }
}

/// Driving zones while the car is driven; menu zones while the pause menu,
/// the post-race screens or a replay own the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Drive,
    Menu,
}

/// A screen rectangle in fractions of the window (x right, y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub button: Button,
    pub layer: Layer,
    pub rect: Rect,
    pub label: &'static str,
}

/// Every zone of a layout. AUTHORED for the thumbs on a landscape phone: gas in the
/// bottom right corner (a 6.7-inch phone makes it about 25 x 34 mm) with the
/// brake beside it, so that one thumb slides between them, and the gears above.
/// With tilt the left thumb has a second brake and the handbrake; otherwise it
/// steers, and the handbrake lies left of the brake. Small buttons (at least
/// about 15 x 9.5 mm) at the top centre (the driving status panel covers the
/// top left) and bottom centre. The race HUD (F353) draws on top of the zones.
/// Menu zones sit at the side edges, clear of the centred pause menu.
pub fn layout(steering: Steering) -> Vec<Zone> {
    use self::Button::*;
    let zone = |layer| {
        move |button, [x0, y0, x1, y1]: [f32; 4], label| Zone { button, layer, rect: Rect { x0, y0, x1, y1 }, label }
    };
    let (z, menu) = (zone(Layer::Drive), zone(Layer::Menu));
    let mut zones = vec![
        z(Throttle, [0.83, 0.50, 1.00, 1.00], "GAS"),
        z(Brake, [0.68, 0.50, 0.82, 1.00], "BRAKE"),
        z(GearUp, [0.83, 0.26, 1.00, 0.48], "GEAR +"),
        z(GearDown, [0.68, 0.26, 0.82, 0.48], "GEAR -"),
        z(Pause, [0.45, 0.00, 0.55, 0.14], "II"),
        menu(Pause, [0.45, 0.00, 0.55, 0.14], "II"),
        menu(MenuUp, [0.00, 0.28, 0.12, 0.50], "UP"),
        menu(MenuDown, [0.00, 0.52, 0.12, 0.74], "DOWN"),
        menu(MenuLeft, [0.00, 0.78, 0.12, 1.00], "<"),
        menu(MenuRight, [0.13, 0.78, 0.25, 1.00], ">"),
        menu(MenuSelect, [0.88, 0.52, 1.00, 0.74], "OK"),
        menu(MenuBack, [0.88, 0.78, 1.00, 1.00], "BACK"),
    ];
    if let Steering::Tilt(_) = steering {
        zones.extend([
            z(Brake, [0.00, 0.50, 0.17, 1.00], "BRAKE"),
            z(Handbrake, [0.18, 0.74, 0.30, 1.00], "HAND"),
            z(Recentre, [0.33, 0.00, 0.43, 0.14], "CENTRE"),
            z(ChangeView, [0.39, 0.86, 0.49, 1.00], "VIEW"),
            z(LookBack, [0.51, 0.86, 0.61, 1.00], "LOOK"),
        ]);
    } else {
        zones.extend([
            z(Handbrake, [0.55, 0.74, 0.67, 1.00], "HAND"),
            z(ChangeView, [0.33, 0.00, 0.43, 0.14], "VIEW"),
            z(LookBack, [0.44, 0.86, 0.54, 1.00], "LOOK"),
        ]);
    }
    match steering {
        Steering::Tilt(_) => {}
        Steering::Drag => zones.push(z(DragArea, [0.00, 0.20, 0.42, 1.00], "DRAG TO STEER")),
        Steering::Buttons => zones.extend([
            z(SteerLeft, [0.00, 0.50, 0.135, 1.00], "<"),
            z(SteerRight, [0.145, 0.50, 0.28, 1.00], ">"),
        ]),
        Steering::Stick => zones.push(z(Stick, [0.02, 0.46, 0.26, 0.99], "")),
    }
    zones
}

/// The live zones of a layer: gear buttons only with the manual gearbox.
pub fn live(zones: &[Zone], layer: Layer, manual: bool) -> Vec<Zone> {
    zones.iter().filter(|z| shown(z, layer, manual)).copied().collect()
}

fn shown(zone: &Zone, layer: Layer, manual: bool) -> bool {
    zone.layer == layer && (manual || !matches!(zone.button, Button::GearUp | Button::GearDown))
}

/// Bevy issue #16798: more than 8 touches can crash, so later touches are
/// ignored. AUTHORED bound.
pub const MAX_TOUCHES: usize = 8;

/// A finger that is down when the layer changes (OK resumes the race, II
/// pauses it) is ignored until it lifts, so it does not press the zone of the
/// other layer under it (OK and BACK lie over GAS). AUTHORED.
pub fn carry_block(blocked: &[u64], active: &[u64], layer_changed: bool) -> Vec<u64> {
    if layer_changed {
        active.to_vec()
    } else {
        blocked
            .iter()
            .copied()
            .filter(|id| active.contains(id))
            .collect()
    }
}

/// Latest sensor up vector, written by the Android sensor thread.
#[derive(Resource, Clone, Default)]
pub struct TiltReading(pub Arc<Mutex<Option<[f32; 3]>>>);

/// The phone controls' state of this frame, read by `input::sample`.
#[derive(Resource, Debug)]
pub struct Mobile {
    /// Every zone of the player's layout, live or not.
    placed: Vec<Placed>,
    setup: Setup,
    /// The zones on the screen are those of `placed`.
    drawn: bool,
    /// The layout editor is open: no zone is shown or takes a finger.
    pub editing: bool,
    /// Hidden, for the editor or a gamepad.
    off: bool,
    pub layer: Layer,
    pub manual: bool,
    pub held: Held,
    previous: Held,
    fingers: Fingers,
    /// Touches that were down when the layer last changed; ignored until lifted.
    blocked: Vec<u64>,
    pub tilt: Option<Tilt>,
    /// `device=auto`: a connected gamepad takes over (P11b).
    pub pad_takeover: bool,
    /// A gamepad has taken over: zones hidden, touches and tilt ignored.
    pub pad: bool,
}

impl Mobile {
    pub fn new(setup: Setup) -> Self {
        let tilt = if let Steering::Tilt(settings) = setup.steering { Some(Tilt::new(settings)) } else { None };
        Self {
            placed: placed(setup.steering, &setup.changes, setup.mirrored),
            setup,
            drawn: false,
            editing: false,
            off: false,
            layer: Layer::Drive,
            manual: false,
            held: Held::default(),
            previous: Held::default(),
            fingers: Fingers::new(setup.feel),
            blocked: Vec::new(),
            tilt,
            pad_takeover: false,
            pad: false,
        }
    }

    /// Takes a new arrangement and feel at once; the way to steer stays until
    /// the next race, which also starts the tilt sensor if it needs it.
    pub fn arrange(&mut self, new: Setup) {
        let new = Setup { steering: self.setup.steering, ..new };
        if new != self.setup {
            self.setup = new;
            self.placed = placed(new.steering, &new.changes, new.mirrored);
            self.drawn = false;
            self.fingers.feel = new.feel;
            self.fingers.clear();
        }
    }

    /// Bi-axis raw steering (tilt, drag or stick) for the action layer; `None`
    /// before the first tilt reading and while a gamepad has taken over.
    pub fn steer_raw(&self) -> Option<f32> {
        if self.pad {
            return None;
        }
        match (&self.tilt, self.setup.steering) {
            (Some(tilt), _) => tilt.neutral().map(|_| tilt.raw()),
            (None, Steering::Buttons) => None,
            (None, _) => Some(0.5 + 0.5 * self.fingers.steer()),
        }
    }

    /// The same as -1 (left) to 1 (right), for the marker on the screen.
    fn steer_shown(&self) -> f32 {
        self.tilt.as_ref().map_or(self.fingers.steer(), Tilt::value)
    }
}

/// `PreUpdate`, before `input::sample`: the frame's layer, held zones,
/// re-centre edge and tilt value.
#[allow(clippy::too_many_arguments)]
fn update(
    mut mobile: ResMut<Mobile>,
    touches: Option<ResMut<Touches>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    mut focus: MessageReader<WindowFocused>,
    window: Query<&Window, With<PrimaryWindow>>,
    driving: Option<Res<crate::Driving>>,
    post: Option<Res<crate::post_race::PostRace>>,
    replay: Option<Res<crate::replay::Replay>>,
    reading: Option<Res<TiltReading>>,
    time: Res<Time<Real>>,
    pads: Query<(), (With<crate::input::PlayerPad>, With<Gamepad>)>,
    covered: Option<Res<crate::text_layers::Covered>>,
) {
    // Bevy keeps a touch that ends while another app is in front.
    let unfocused = focus.read().any(|event| !event.focused);
    let touches = touches.map(|mut touches| {
        if unfocused {
            touches.reset_all();
        }
        touches
    });
    let pad = mobile.pad_takeover && !pads.is_empty();
    if pad != mobile.pad {
        mobile.pad = pad;
        log_line!(
            "drive_input_pad takeover={}",
            if pad { "on" } else { "off" }
        );
    }
    let off = pad || mobile.editing;
    let off_changed = off != mobile.off;
    mobile.off = off;
    let menu = driving.as_ref().is_none_or(|d| d.paused)
        || post.as_ref().is_some_and(|p| p.active())
        || replay.as_ref().is_some_and(|r| r.owns_input());
    let layer = if menu { Layer::Menu } else { Layer::Drive };
    let window = window.iter().next();
    let size = window.map(|w| Vec2::new(w.width(), w.height())).filter(|s| s.min_element() > 0.);
    let (mut down, mut lifted) = (Vec::new(), Vec::new());
    if let (Some(touches), Some(size)) = (touches.as_ref(), size) {
        let touch = |t: &bevy::input::touch::Touch| {
            let at = t.position() / size;
            Touch { id: t.id(), at: (at.x, at.y), new: touches.just_pressed(t.id()) }
        };
        down.extend(touches.iter().map(touch));
        lifted.extend(touches.iter_just_released().map(touch));
    }
    // The menus take the mouse themselves.
    if cfg!(not(target_os = "android"))
        && !menu
        && let (Some(mouse), Some(size)) = (mouse, size)
        && let Some(at) = window.filter(|w| w.focused).and_then(Window::cursor_position).map(|at| at / size)
    {
        let finger = Touch { id: MOUSE, at: (at.x, at.y), new: mouse.just_pressed(MouseButton::Left) };
        if mouse.pressed(MouseButton::Left) {
            down.push(finger);
        } else if mouse.just_released(MouseButton::Left) {
            lifted.push(finger);
        }
    }
    let ids: Vec<u64> = down.iter().map(|t| t.id).collect();
    let changed = layer != mobile.layer || off_changed;
    lifted.retain(|t| !mobile.blocked.contains(&t.id));
    // Fingers down when a pad or the editor comes or goes wait until lifted, like a layer change.
    mobile.blocked = carry_block(&mobile.blocked, &ids, changed);
    if changed || unfocused || mobile.off {
        mobile.fingers.clear();
        lifted.clear();
    }
    down.retain(|t| !mobile.blocked.contains(&t.id) && !mobile.off);
    mobile.layer = layer;
    mobile.manual = driving.as_ref().is_some_and(|d| {
        d.runtime.assists.transmission == grid_tools::source_vehicle::assists::Transmission::Manual
    });
    mobile.previous = mobile.held;
    let dt = time.delta_secs();
    let zones: Vec<Zone> = mobile.placed.iter().map(|p| p.zone).collect();
    let mut zones = live(&zones, mobile.layer, mobile.manual);
    // What is not drawn over a page (the pause button) takes no touch there.
    if covered.is_some_and(|c| c.hides(crate::text_layers::TextLayer::Hud)) {
        zones.retain(|zone| text_layer(zone) != crate::text_layers::TextLayer::Hud);
    }
    mobile.held = mobile.fingers.step(&down, &lifted, &zones, dt);
    let recentre = mobile.held.down(Button::Recentre) && !mobile.previous.down(Button::Recentre);
    let up = reading.and_then(|r| r.0.lock().ok().and_then(|g| *g));
    if let Some(t) = mobile.tilt.as_mut() {
        t.update(up, dt);
        if recentre {
            t.recentre();
            log_line!("drive_tilt recentre neutral_deg={:?}", t.neutral());
        }
    }
}

/// The driving buttons go with the HUD. A menu's own buttons stay beside its
/// page, except the pause button: it is at the top centre, over the titles of
/// long pages, and a page has Back.
fn text_layer(zone: &Zone) -> crate::text_layers::TextLayer {
    match (zone.layer, zone.button) {
        (Layer::Menu, button) if button != Button::Pause => crate::text_layers::TextLayer::Over,
        _ => crate::text_layers::TextLayer::Hud,
    }
}

/// The left mouse button as a finger.
const MOUSE: u64 = u64::MAX;

/// A root of the zones on the screen; all go when the layout changes.
#[derive(Component)]
struct Drawn;

#[derive(Component)]
struct ZoneNode(usize);

/// The part of a pedal that shows its force, rising from the bottom.
#[derive(Component)]
struct ZoneFill(usize);

/// The mark that shows the steering, on the bar or as the stick's knob: its
/// place in percent of its parent with straight wheels, and its way to full lock.
#[derive(Component)]
struct SteerMark {
    rest: f32,
    way: f32,
}

#[derive(Component)]
struct SteerBar;

const IDLE: Color = Color::srgba(1., 1., 1., 0.10);
const HELD: Color = Color::srgba(1., 1., 1., 0.32);
/// A zone nobody touches; the drag area takes much of the road's place, so
/// only its edge shows.
fn rest(button: Button) -> Color {
    if button == Button::DragArea { Color::NONE } else { IDLE }
}

const EDGE: Color = Color::srgba(1., 1., 1., 0.35);
const MARK: Color = Color::srgba(1., 0.85, 0.2, 0.9);

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut mobile: ResMut<Mobile>,
    drawn: Query<Entity, With<Drawn>>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !mobile.drawn) else {
        return;
    };
    mobile.drawn = true;
    for old in &drawn {
        commands.entity(old).despawn();
    }
    for (i, placed) in mobile.placed.iter().enumerate() {
        let zone = &placed.zone;
        let r = zone.rect;
        let round = zone.button == Button::Stick;
        commands
            .spawn((
                (Drawn, ZoneNode(i)),
                text_layer(zone),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(r.x0 * 100.),
                    top: percent(r.y0 * 100.),
                    width: percent((r.x1 - r.x0) * 100.),
                    height: percent((r.y1 - r.y0) * 100.),
                    border: UiRect::all(px(2.)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border_radius: if round { BorderRadius::MAX } else { BorderRadius::ZERO },
                    ..default()
                },
                BackgroundColor(placed.faded(rest(zone.button))),
                BorderColor::all(placed.faded(EDGE)),
                // Below the race HUD and the pause menu.
                GlobalZIndex(-1),
                Visibility::Hidden,
                UiTargetCamera(camera),
            ))
            .with_children(|p| {
                if matches!(zone.button, Button::Throttle | Button::Brake) {
                    p.spawn((
                        ZoneFill(i),
                        Node {
                            position_type: PositionType::Absolute,
                            bottom: px(0.),
                            width: percent(100.),
                            height: percent(0.),
                            ..default()
                        },
                        BackgroundColor(placed.faded(HELD)),
                    ));
                }
                if round {
                    let (size, way) = (24., 50. * STICK_REACH);
                    p.spawn((
                        SteerMark { rest: 50. - size / 2., way },
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(50. - size / 2.),
                            width: percent(size),
                            aspect_ratio: Some(1.),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(MARK),
                    ));
                }
                p.spawn((
                    Text::new(zone.label),
                    TextFont {
                        font_size: FontSize::Px(22.),
                        ..default()
                    },
                    TextColor(placed.faded(Color::srgba(1., 1., 1., 0.75))),
                ));
            });
    }
    if matches!(mobile.setup.steering, Steering::Tilt(_) | Steering::Drag) {
        // A thin bar above LOOK with a marker for the steering, clear of HAND.
        let (left, width) = if mobile.setup.steering == Steering::Drag { (43., 12.) } else { (39., 22.) };
        let left = if mobile.setup.mirrored { 100. - left - width } else { left };
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(left),
                    top: percent(82.),
                    width: percent(width),
                    height: percent(2.),
                    ..default()
                },
                (Drawn, SteerBar),
                crate::text_layers::TextLayer::Hud,
                BackgroundColor(IDLE),
                GlobalZIndex(-1),
                UiTargetCamera(camera),
            ))
            .with_children(|p| {
                p.spawn((
                    SteerMark { rest: 49., way: 49. },
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(49.),
                        width: percent(2.),
                        height: percent(100.),
                        ..default()
                    },
                    BackgroundColor(MARK),
                ));
            });
    }
}

fn present(
    mobile: Res<Mobile>,
    mut zones: Query<(&ZoneNode, &mut Visibility, &mut BackgroundColor)>,
    mut fills: Query<(&ZoneFill, &mut Node), Without<SteerMark>>,
    mut marks: Query<(&SteerMark, &mut Node)>,
    mut bar: Query<&mut Visibility, (With<SteerBar>, Without<ZoneNode>)>,
) {
    let hidden = |show: bool| {
        if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for mut visibility in &mut bar {
        visibility.set_if_neq(hidden(!mobile.off));
    }
    for (node, mut visibility, mut colour) in &mut zones {
        // The old zones of this frame may outlast a shorter new layout.
        let Some(placed) = mobile.placed.get(node.0) else { continue };
        let zone = &placed.zone;
        let show = !mobile.off && shown(zone, mobile.layer, mobile.manual);
        visibility.set_if_neq(hidden(show));
        // Pedals show their force and the steering areas their mark; lit up,
        // a steering area would hide the road.
        let own_mark = matches!(zone.button, Button::Throttle | Button::Brake) || zone.button.steers();
        let held = show && !own_mark && mobile.held.down(zone.button);
        colour.set_if_neq(BackgroundColor(placed.faded(if held { HELD } else { rest(zone.button) })));
    }
    for (fill, mut node) in &mut fills {
        let Some(placed) = mobile.placed.get(fill.0) else { continue };
        let height = percent(100. * mobile.held.value(placed.zone.button));
        if node.height != height {
            node.height = height;
        }
    }
    for (mark, mut node) in &mut marks {
        let left = percent(mark.rest + mark.way * mobile.steer_shown());
        if node.left != left {
            node.left = left;
        }
    }
}

/// AUTHORED: phones report small logical windows (about 914 x 411 on the
/// owner's phone at its default density, [I]), while the race HUD and the
/// pause menu are laid out in desktop pixels. In touch mode the UI is scaled
/// so the window is at least 720 UI pixels high.
fn ui_scale(
    viewer: Query<&Camera, With<crate::ViewerCamera>>,
    ui: Query<&Camera, With<IsDefaultUiCamera>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
) {
    // The HUD camera's target: the window (also when render_height shows a
    // scaled image: the UI is then on the window camera, F556), or the image
    // of a --render capture. The cap keeps the HUD at its window size.
    let camera = ui.iter().next().or(viewer.iter().next());
    let cap = |h: f32| {
        window
            .iter()
            .next()
            .filter(|w| w.height() > 0.)
            .map_or(1., |w| h / w.height())
    };
    let height = camera
        .and_then(Camera::logical_target_size)
        .map(|s| s.y);
    if let Some(h) = height.filter(|h| *h > 0.) {
        let s = (h / 720.).min(cap(h).max(1.));
        if (scale.0 - s).abs() > 1e-3 {
            scale.0 = s;
        }
    }
}

pub fn install(app: &mut App, setup: Setup, pad_takeover: bool) {
    let mut mobile = Mobile::new(setup);
    mobile.pad_takeover = pad_takeover;
    app.insert_resource(mobile)
        .add_systems(
            PreUpdate,
            update.after(InputSystems).before(crate::input::sample),
        )
        .add_systems(Update, (ui_scale, spawn, present).chain());
    #[cfg(target_os = "android")]
    if matches!(setup.steering, Steering::Tilt(_)) {
        crate::android_sensor::install(app);
    }
}

#[cfg(test)]
mod tests {
    use super::Button;
    use super::*;

    const TILT: tilt::Settings = tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
    const ALL: [Steering; 4] = [Steering::Tilt(TILT), Steering::Drag, Steering::Buttons, Steering::Stick];

    #[test]
    fn zones_lie_on_screen_and_do_not_overlap_within_a_layer() {
        for zones in ALL.map(layout) {
            for (i, a) in zones.iter().enumerate() {
                let r = a.rect;
                assert!(0. <= r.x0 && r.x0 < r.x1 && r.x1 <= 1., "{a:?}");
                assert!(0. <= r.y0 && r.y0 < r.y1 && r.y1 <= 1., "{a:?}");
                for b in zones[i + 1..].iter().filter(|b| a.layer == b.layer) {
                    let s = b.rect;
                    let apart = r.x1 <= s.x0 || s.x1 <= r.x0 || r.y1 <= s.y0 || s.y1 <= r.y0;
                    assert!(apart, "{a:?} overlaps {b:?}");
                }
            }
        }
    }

    /// Under an open page only the menu's own buttons beside it stay.
    #[test]
    fn a_page_hides_the_driving_buttons_and_keeps_its_own() {
        use crate::text_layers::TextLayer;
        for zones in ALL.map(layout) {
            let over: Vec<_> = zones.iter().filter(|z| text_layer(z) == TextLayer::Over).collect();
            assert_eq!(over.iter().map(|z| z.label).collect::<Vec<_>>(), ["UP", "DOWN", "<", ">", "OK", "BACK"]);
            assert!(over.iter().all(|z| z.layer == Layer::Menu && (z.rect.x1 <= 0.25 || z.rect.x0 >= 0.88)));
            assert!(zones.iter().filter(|z| z.layer == Layer::Drive).all(|z| text_layer(z) == TextLayer::Hud));
        }
    }

    #[test]
    fn zones_are_thumb_sized_on_a_landscape_phone() {
        // 6.73-inch 3200 x 1440 screen (Xiaomi 13 Ultra [S]): about 150 x 68 mm.
        let (w, h) = (150., 68.);
        for z in ALL.iter().flat_map(|steering| layout(*steering)) {
            let (zw, zh) = ((z.rect.x1 - z.rect.x0) * w, (z.rect.y1 - z.rect.y0) * h);
            assert!(zw >= 9. && zh >= 9., "{z:?}: {zw} x {zh} mm");
        }
    }

    #[test]
    fn the_live_zones_follow_layer_gearbox_and_steering() {
        use super::Button::*;
        let has = |zones: &[Zone], button| zones.iter().any(|z| z.button == button);
        let tilt = layout(ALL[0]);
        let drive = live(&tilt, Layer::Drive, false);
        assert!(has(&drive, Throttle) && has(&drive, Recentre) && !has(&drive, GearUp));
        let manual = live(&layout(Steering::Drag), Layer::Drive, true);
        assert!(has(&manual, GearUp) && has(&manual, GearDown) && !has(&manual, Recentre));
        let menu = live(&tilt, Layer::Menu, true);
        assert!(has(&menu, MenuBack) && has(&menu, Pause) && !has(&menu, Throttle));
    }

    #[test]
    fn a_brake_lies_beside_the_gas_for_one_thumb() {
        for drive in ALL.map(layout) {
            let gas = drive.iter().find(|z| z.button == Button::Throttle).unwrap().rect;
            assert!(drive.iter().any(|z| z.button == Button::Brake
                && (gas.x0 - z.rect.x1).abs() < 0.02 && z.rect.y0 == gas.y0 && z.rect.y1 == gas.y1));
            let has = |button| drive.iter().any(|z| z.button == button);
            assert!(has(Button::Handbrake) && has(Button::LookBack) && has(Button::ChangeView));
        }
    }

    #[test]
    fn fingers_down_at_a_layer_change_wait_until_lifted() {
        // OK held while the race resumes: blocked.
        assert_eq!(carry_block(&[], &[7, 9], true), vec![7, 9]);
        // Still down: stays blocked; lifted: released; new touches count.
        assert_eq!(carry_block(&[7, 9], &[7, 11], false), vec![7]);
        assert_eq!(carry_block(&[7], &[11], false), Vec::<u64>::new());
    }

    #[test]
    fn a_new_arrangement_applies_at_once_and_the_way_to_steer_later() {
        let mut m = Mobile::new(Steering::Drag.into());
        m.drawn = true;
        let setup = |steering, layout: &str| Setup { changes: Changes::parse(layout).unwrap(), ..Setup::from(steering) };
        // Changes of another way to steer move nothing here, but are kept.
        m.arrange(setup(Steering::Drag, "standard"));
        assert!(m.drawn);
        m.arrange(setup(Steering::Stick, "drag.gas:-100:0:100:100"));
        assert!(!m.drawn && m.setup.steering == Steering::Drag);
        let gas = m.placed.iter().find(|p| p.zone.button == Button::Throttle).unwrap();
        assert!((gas.zone.rect.x1 - 0.9).abs() < 1e-3, "{gas:?}");
    }

    #[test]
    fn steering_by_tilt_waits_for_the_first_reading() {
        let mut m = Mobile::new(ALL[0].into());
        assert_eq!(m.steer_raw(), None);
        m.tilt.as_mut().unwrap().update(Some([1., 0., 0.]), 0.016);
        assert_eq!(m.steer_raw(), Some(0.5));
        assert_eq!(Mobile::new(Steering::Buttons.into()).steer_raw(), None);
        assert_eq!(Mobile::new(Steering::Drag.into()).steer_raw(), Some(0.5));
        // A gamepad that took over silences tilt until it disconnects.
        m.pad = true;
        assert_eq!(m.steer_raw(), None);
        m.pad = false;
        assert_eq!(m.steer_raw(), Some(0.5));
    }
}
