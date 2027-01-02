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
use crate::touch_art::{self, ButtonArt, Icon};
use crate::touch_fingers::{Feel, Fingers, Held, Touch};
use crate::touch_grid::{Frame, Stand};
use crate::touch_layout::{Changes, Placed, placed};
use bevy::input::{InputSystems, touch::Touches};
use bevy::prelude::*;
use bevy::ui_render::prelude::MaterialNode;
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
    ReplayRewind,
    ReplayForward,
    ReplayLapBack,
    ReplayLapNext,
    ReplayView,
    ReplayPause,
    ReplaySlow,
    ReplayBack,
    /// Takes the wheel at the shown moment.
    ReplayFlashback,
    ReplayClipStart,
    ReplayClipEnd,
    ReplaySave,
}

pub const BUTTONS: usize = 31;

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

/// Driving zones while the car is driven; menu zones while the pause menu or
/// the post-race screens own the input, a replay's while one does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Drive,
    Menu,
    Replay,
}

/// What the replay on the screen has buttons for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReplayButtons {
    /// The buttons and the panel are on the screen. A few seconds without a
    /// touch they leave the picture free; the next touch brings them back and
    /// presses nothing.
    pub awake: bool,
    /// A whole race, which has laps to go to.
    pub laps: bool,
    pub flashback: bool,
    /// A part of it can be marked, and what is marked.
    pub marks: Option<(bool, bool)>,
    pub save: bool,
    pub paused: bool,
    pub slow: bool,
}

impl ReplayButtons {
    fn shows(&self, button: Button) -> bool {
        self.awake
            && match button {
                Button::ReplayLapBack | Button::ReplayLapNext => self.laps,
                Button::ReplayFlashback => self.flashback,
                Button::ReplayClipStart | Button::ReplayClipEnd => self.marks.is_some(),
                Button::ReplaySave => self.save,
                _ => true,
            }
    }

    /// Lit without a finger on it.
    fn lit(&self, button: Button) -> bool {
        match button {
            Button::ReplaySlow => self.slow,
            Button::ReplayClipStart => self.marks.is_some_and(|m| m.0),
            Button::ReplayClipEnd => self.marks.is_some_and(|m| m.1),
            _ => false,
        }
    }

    fn icon(&self, button: Button) -> Icon {
        if button == Button::ReplayPause && self.paused { Icon::Play } else { touch_art::icon(button) }
    }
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

/// The layout of before the grid (`touch_grid.rs`), which a player who moved
/// or resized a button keeps for that way to steer. AUTHORED for the thumbs on a landscape phone: gas in the
/// bottom right corner (a 6.7-inch phone makes it about 25 x 34 mm). With tilt
/// the left thumb brakes and pulls the handbrake, and the gears lie beside the
/// gas; otherwise the left thumb steers, the brake lies beside the gas, so that
/// one thumb slides between them, then the gears over the handbrake. Small
/// buttons (at least about 15 x 9.5 mm) at the bottom centre and at the top on
/// both sides of the middle, where the race HUD has its messages. No button
/// lies on the race HUD, whose lower corners move above them (hud_layout.rs).
/// Menu zones sit at the side edges, clear of the centred pause menu.
pub fn layout_before(steering: Steering) -> Vec<Zone> {
    use self::Button::*;
    let z = |button, [x0, y0, x1, y1]: [f32; 4], label| Zone { button, layer: Layer::Drive, rect: Rect { x0, y0, x1, y1 }, label };
    let mut zones = vec![
        z(Throttle, [0.83, 0.50, 1.00, 1.00], "GAS"),
        z(Pause, [0.57, 0.00, 0.67, 0.14], "II"),
    ];
    if let Steering::Tilt(_) = steering {
        zones.extend([
            z(Brake, [0.00, 0.50, 0.17, 1.00], "BRAKE"),
            z(Handbrake, [0.18, 0.74, 0.30, 1.00], "HAND"),
            z(GearUp, [0.68, 0.51, 0.82, 0.75], "GEAR +"),
            z(GearDown, [0.68, 0.76, 0.82, 1.00], "GEAR -"),
            z(Recentre, [0.33, 0.00, 0.43, 0.14], "CENTRE"),
            z(ChangeView, [0.39, 0.86, 0.49, 1.00], "VIEW"),
            z(LookBack, [0.51, 0.86, 0.61, 1.00], "LOOK"),
        ]);
    } else {
        zones.extend([
            z(Brake, [0.68, 0.50, 0.82, 1.00], "BRAKE"),
            z(GearUp, [0.55, 0.39, 0.67, 0.56], "GEAR +"),
            z(GearDown, [0.55, 0.565, 0.67, 0.735], "GEAR -"),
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
        Steering::Stick => zones.push(z(Stick, [0.02, 0.50, 0.26, 0.99], "")),
    }
    zones.extend(menu_zones(Frame::default(), zones.iter().find(|zone| zone.button == Pause).map(|zone| zone.rect)));
    zones
}

/// The zones of the menus: at the side edges, and the pause button, which
/// stays where it is while the car is driven.
pub fn menu_zones(frame: Frame, pause: Option<Rect>) -> Vec<Zone> {
    use self::Button::*;
    let menu = |button, [x0, y0, x1, y1]: [f32; 4], label| {
        let rect = crate::touch_layout::within(&Rect { x0, y0, x1, y1 }, frame.sides);
        Zone { button, layer: Layer::Menu, rect, label }
    };
    let mut zones = vec![
        menu(MenuUp, [0.00, 0.28, 0.12, 0.50], "UP"),
        menu(MenuDown, [0.00, 0.52, 0.12, 0.74], "DOWN"),
        menu(MenuLeft, [0.00, 0.78, 0.12, 1.00], "<"),
        menu(MenuRight, [0.13, 0.78, 0.25, 1.00], ">"),
        menu(MenuSelect, [0.88, 0.52, 1.00, 0.74], "OK"),
        menu(MenuBack, [0.88, 0.78, 1.00, 1.00], "BACK"),
    ];
    zones.extend(pause.map(|rect| Zone { button: Pause, layer: Layer::Menu, rect, label: "II" }));
    zones
}

/// Every zone of the standard layout on a screen of the usual width.
#[cfg(test)]
pub fn layout(steering: Steering) -> Vec<Zone> {
    let mut zones = Frame::default().layout(steering, false);
    let pause = zones.iter().find(|zone| zone.button == Button::Pause).map(|zone| zone.rect);
    zones.extend(menu_zones(Frame::default(), pause));
    zones
}

/// The live zones of a layer: gear buttons only with the manual gearbox.
#[cfg(test)]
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
    /// What the screen does not show, and its aspect.
    safe: (crate::safe_area::SafeArea, f32),
    /// How far `placed` stands in from the left and the right side.
    sides: (f32, f32),
    setup: Setup,
    /// The zones on the screen are those of `placed`.
    drawn: bool,
    /// The layout editor is open: no zone is shown or takes a finger.
    pub editing: bool,
    /// Hidden, for the editor or a gamepad.
    off: bool,
    replay: ReplayButtons,
    /// The race intro hides the race HUD, so no button is drawn. A finger
    /// that is already on the throttle counts from the green light on.
    intro: bool,
    pub layer: Layer,
    pub manual: bool,
    pub held: Held,
    previous: Held,
    fingers: Fingers,
    /// Touches that were down when the layer last changed; ignored until lifted.
    blocked: Vec<u64>,
    pub tilt: Option<Tilt>,
    /// Tilt was chosen on a page: how the phone is held when the race goes on
    /// is straight ahead, not how it was held over the page.
    settle: bool,
    /// `device=auto`: a connected gamepad takes over (P11b).
    pub pad_takeover: bool,
    /// A gamepad has taken over: zones hidden, touches and tilt ignored.
    pub pad: bool,
}

impl Mobile {
    pub fn new(setup: Setup) -> Self {
        let tilt = if let Steering::Tilt(settings) = setup.steering { Some(Tilt::new(settings)) } else { None };
        Self {
            placed: placed(setup.steering, &setup.changes, setup.mirrored, Frame::default()),
            safe: (Default::default(), Frame::default().aspect),
            sides: (0., 0.),
            setup,
            drawn: false,
            editing: false,
            off: false,
            replay: ReplayButtons::default(),
            intro: false,
            layer: Layer::Drive,
            manual: false,
            held: Held::default(),
            previous: Held::default(),
            fingers: Fingers::new(setup.feel),
            blocked: Vec::new(),
            tilt,
            settle: false,
            pad_takeover: false,
            pad: false,
        }
    }

    /// The buttons are on the screen, so the player has no use for key names.
    pub fn shows(&self) -> bool {
        !self.off
    }

    fn shown(&self, zone: &Zone) -> bool {
        !self.off
            && !self.intro
            && shown(zone, self.layer, self.manual)
            && (zone.layer != Layer::Replay || self.replay.shows(zone.button))
    }

    /// Takes what the player chose at once, also another way to steer. The
    /// bindings must be those of the same way ([`crate::input_options`]), and
    /// the phone's sensor follows [`Self::tilt`] (`android_sensor.rs`).
    pub fn arrange(&mut self, new: Setup) {
        if new == self.setup {
            return;
        }
        self.tilt = match (new.steering, self.tilt.take()) {
            (Steering::Tilt(settings), Some(mut tilt)) => {
                tilt.set(settings);
                Some(tilt)
            }
            (Steering::Tilt(settings), None) => Some(Tilt::new(settings)),
            _ => None,
        };
        self.settle = self.tilt.as_ref().is_some_and(|tilt| self.settle || tilt.neutral().is_none());
        self.setup = new;
        self.place();
        self.drawn = false;
        self.fingers.feel = new.feel;
        self.fingers.clear();
    }

    /// Moves the buttons in from the sides, as little as it takes for all
    /// pictures to clear the camera cutout and the rounded corners.
    pub fn keep_clear(&mut self, safe: &crate::safe_area::SafeArea, aspect: f32) {
        self.safe = (safe.clone(), aspect);
        self.place();
        self.drawn = false;
    }

    fn place(&mut self) {
        let new = &self.setup;
        let (safe, aspect) = &self.safe;
        let own = |sides| placed(new.steering, &new.changes, new.mirrored, Frame { aspect: *aspect, sides });
        self.sides = safe.sides(*aspect, |sides| {
            own(sides).iter().map(|p| touch_art::place(p.zone.button, &p.zone.rect, *aspect)).collect()
        });
        self.placed = own(self.sides);
    }

    /// The screen the buttons are placed on.
    pub fn frame(&self) -> Frame {
        Frame { aspect: self.safe.1, sides: self.sides }
    }

    /// Where the race HUD finds them; `None` with places of before the grid.
    pub fn stand(&self) -> Option<Stand> {
        let before = self.setup.changes.before(self.setup.steering);
        (!before && !self.pad).then(|| self.frame().stand())
    }

    /// A replay's text while the buttons are on the screen: its left and upper
    /// edge on the grid's margins, in percent; `None` while they are hidden.
    pub fn replay_text(&self) -> Option<(f32, f32)> {
        let margin = crate::touch_grid::MARGIN * 50.;
        self.replay.awake.then(|| (self.sides.0 * 100. + margin / self.safe.1, margin))
    }

    /// Taps for tests of a replay without a finger or a mouse, also in a
    /// `--render` run: `GRID_REPLAY_TAPS=T:LABEL:HOLD,...` holds the replay's
    /// button of that label from `T` seconds after its start for `HOLD`.
    fn rehearsed_taps(&self, since: f32, dt: f32) -> Vec<Touch> {
        static TAPS: std::sync::OnceLock<Vec<(f32, String, f32)>> = std::sync::OnceLock::new();
        let taps = TAPS.get_or_init(|| {
            let text = crate::dev::var("GRID_REPLAY_TAPS").unwrap_or_default();
            let tap = |tap: &str| {
                let mut parts = tap.split(':');
                Some((parts.next()?.parse().ok()?, parts.next()?.to_owned(), parts.next()?.parse().ok()?))
            };
            text.split(',').filter_map(tap).collect()
        });
        let down = |(tap, id): (&(f32, String, f32), u64)| {
            let (at, label, hold) = tap;
            let zone = &self.placed.iter().find(|p| p.zone.layer == Layer::Replay && p.zone.label == label)?.zone;
            let middle = ((zone.rect.x0 + zone.rect.x1) / 2., (zone.rect.y0 + zone.rect.y1) / 2.);
            // At least one frame, however long that is.
            let new = (since - dt..since).contains(at);
            (new || (*at..at + hold).contains(&since)).then_some(Touch { id, at: middle, new })
        };
        taps.iter().zip(2000..).filter_map(down).collect()
    }

    /// The tilt steering's bar.
    fn bar(&self) -> Rect {
        if self.stand().is_some() { self.frame().bar() } else { TILT_BAR }
    }

    /// The driving buttons as they are drawn, in fractions of a window of this
    /// width by height, y down, for the race HUD to keep clear of; none when
    /// a gamepad has taken over. The same while a menu is open, so that the
    /// HUD does not move then. The tilt steering's bar counts as one.
    pub fn buttons(&self, window: f32) -> Vec<Rect> {
        self.pictures(window, self.manual)
    }

    /// The same with the gear buttons, whether the gearbox has them or not.
    pub fn pictures(&self, window: f32, manual: bool) -> Vec<Rect> {
        if self.pad {
            return Vec::new();
        }
        let driving = |p: &&Placed| shown(&p.zone, Layer::Drive, manual);
        let drawn = |p: &Placed| touch_art::place(p.zone.button, &p.zone.rect, window);
        let bar = self.tilt.is_some().then(|| self.bar());
        self.placed.iter().filter(driving).map(drawn).chain(bar).collect()
    }

    /// The left and right end of the room between the menus' touch buttons, in
    /// shares of the window's width; `None` while none is on the screen.
    pub fn menu_room(&self) -> Option<(f32, f32)> {
        if self.off || self.pad {
            return None;
        }
        let menu = self.placed.iter().map(|p| &p.zone).filter(|z| z.layer == Layer::Menu && z.button != Button::Pause);
        Some(menu.fold((0., 1.), |(left, right): (f32, f32), zone| {
            if zone.rect.x0 + zone.rect.x1 < 1. { (left.max(zone.rect.x1), right) } else { (left, right.min(zone.rect.x0)) }
        }))
    }

    /// Whether a menu's touch button is at `at`, in shares of the window.
    pub fn on_menu_button(&self, at: Vec2) -> bool {
        !self.off && !self.pad && self.placed.iter().any(|p| p.zone.layer == Layer::Menu && p.zone.button != Button::Pause && p.zone.rect.contains(at.x, at.y))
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

    /// The sensor's reading of this frame, and CENTRE.
    fn tilt_by(&mut self, up: Option<[f32; 3]>, dt: f32, recentre: bool) {
        let Some(tilt) = self.tilt.as_mut() else { return };
        tilt.update(up, dt);
        let settled = self.settle && self.layer == Layer::Drive && tilt.neutral().is_some();
        if recentre || settled {
            tilt.recentre();
            self.settle = false;
            log_line!("drive_tilt recentre neutral_deg={:?}", tilt.neutral());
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
    mut replay: Option<ResMut<crate::replay::Replay>>,
    reading: Option<Res<TiltReading>>,
    time: Res<Time<Real>>,
    pads: Query<(), (With<crate::input::PlayerPad>, With<Gamepad>)>,
    covered: Option<Res<crate::text_layers::Covered>>,
    safe: Option<Res<crate::safe_area::SafeArea>>,
    viewer: Query<&Camera, With<crate::ViewerCamera>>,
    (saver, start): (Option<Res<crate::replay::save::Saver>>, Option<Res<crate::race_start::Presentation>>),
    mut driven: Local<f32>,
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
    mobile.replay = replay.as_ref().map(|r| r.touch_buttons(saver.is_some())).unwrap_or_default();
    let in_replay = replay.as_ref().is_some_and(|r| r.owns_input());
    let menu = driving.as_ref().is_none_or(|d| d.paused) || post.as_ref().is_some_and(|p| p.active());
    let layer = match (in_replay, menu) {
        (true, _) => Layer::Replay,
        (_, true) => Layer::Menu,
        _ => Layer::Drive,
    };
    mobile.intro = layer == Layer::Drive && start.is_some_and(|start| start.hud_hidden());
    let window = window.iter().next();
    let size = window.map(|w| Vec2::new(w.width(), w.height())).filter(|s| s.min_element() > 0.);
    // A --render capture has no window: there the picture's shape counts.
    let target = || viewer.iter().next().and_then(Camera::logical_target_size).filter(|s| s.min_element() > 0.);
    if let (Some(safe), Some(size)) = (safe, size.or_else(target))
        && mobile.safe != (safe.clone(), size.x / size.y)
    {
        mobile.keep_clear(&safe, size.x / size.y);
        log_line!("touch_layout sides={:?} aspect={:.3}", mobile.sides, size.x / size.y);
    }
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
        && layer != Layer::Menu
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
    let dt = time.delta_secs();
    *driven = if layer == Layer::Menu || layer != mobile.layer { 0. } else { *driven + dt };
    match layer {
        Layer::Drive => down.extend(rehearsed(*driven, dt)),
        Layer::Replay => down.extend(mobile.rehearsed_taps(*driven, dt)),
        Layer::Menu => {}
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
    // The strip at a side that the buttons keep clear of belongs to them.
    let (left, right) = mobile.sides;
    for touch in down.iter_mut().chain(&mut lifted) {
        touch.at.0 = touch.at.0.clamp(left, 1. - right);
    }
    // A touch keeps a replay's buttons on the screen. The one that brings them
    // back presses none of them.
    if layer == Layer::Replay && !mobile.off && !(down.is_empty() && lifted.is_empty()) {
        if !mobile.replay.awake {
            mobile.blocked.clone_from(&ids);
        }
        if let Some(replay) = replay.as_mut() {
            replay.touched();
        }
    }
    down.retain(|t| !mobile.blocked.contains(&t.id) && !mobile.off);
    mobile.layer = layer;
    mobile.manual = driving.as_ref().is_some_and(|d| {
        d.runtime.assists.transmission == grid_tools::source_vehicle::assists::Transmission::Manual
    });
    mobile.previous = mobile.held;
    let mut zones: Vec<Zone> = mobile.placed.iter().map(|p| p.zone).filter(|zone| mobile.shown(zone)).collect();
    // What is not drawn over a page (the pause button) takes no touch there.
    if covered.is_some_and(|c| c.hides(crate::text_layers::TextLayer::Hud)) {
        zones.retain(|zone| text_layer(zone) != crate::text_layers::TextLayer::Hud);
    }
    mobile.held = mobile.fingers.step(&down, &lifted, &zones, dt);
    let recentre = mobile.held.down(Button::Recentre) && !mobile.previous.down(Button::Recentre);
    let up = reading.and_then(|r| r.0.lock().ok().and_then(|g| *g));
    mobile.tilt_by(up, dt, recentre);
}

/// Fingers for pictures and tests on a desktop, which has one mouse:
/// `GRID_TOUCH_FINGERS=x:y:x2:y2,...` puts each finger down at `x:y` after
/// five seconds of driving and holds it at `x2:y2` from then on.
fn rehearsed(driven: f32, dt: f32) -> Vec<Touch> {
    static FINGERS: std::sync::OnceLock<Vec<[f32; 4]>> = std::sync::OnceLock::new();
    let fingers = FINGERS.get_or_init(|| {
        let text = crate::dev::var("GRID_TOUCH_FINGERS").unwrap_or_default();
        let numbers = |finger: &str| finger.split(':').filter_map(|n| n.parse().ok()).collect::<Vec<f32>>();
        text.split(',').filter_map(|finger| numbers(finger).try_into().ok()).collect()
    });
    let since = driven - 5.;
    if since < 0. {
        return Vec::new();
    }
    let new = since < dt;
    let place = |f: &[f32; 4]| if new { (f[0], f[1]) } else { (f[2], f[3]) };
    fingers.iter().zip(1000..).map(|(f, id)| Touch { id, at: place(f), new }).collect()
}

/// The driving buttons go with the HUD. A menu's own buttons stay beside its
/// page, except the pause button: it is at the top centre, over the titles of
/// long pages, and a page has Back.
fn text_layer(zone: &Zone) -> crate::text_layers::TextLayer {
    match (zone.layer, zone.button) {
        (Layer::Replay, _) => crate::text_layers::TextLayer::Over,
        (Layer::Menu, button) if button != Button::Pause => crate::text_layers::TextLayer::Over,
        _ => crate::text_layers::TextLayer::Hud,
    }
}

/// The race's buttons lie below the race HUD, the menus' and a replay's above
/// the pages and the black bars, which reach over the lowest ones on a phone.
fn height(zone: &Zone) -> i32 {
    match text_layer(zone) {
        crate::text_layers::TextLayer::Over => crate::transition::BARS_Z + 2,
        _ => -1,
    }
}

/// The left mouse button as a finger.
const MOUSE: u64 = u64::MAX;

/// A root of the zones on the screen; all go when the layout changes.
#[derive(Component)]
#[require(crate::replay::StaysInReplay)]
struct Drawn;

#[derive(Component)]
struct ZoneNode(usize);

/// The picture of a zone.
#[derive(Component)]
struct ZoneArt(usize);

/// The tilt steering's bar.
#[derive(Component)]
struct SteerBar;

/// Drag steering: shows the way to full lock under the thumb while it steers.
#[derive(Component)]
struct DragSlider;

/// The height of the slider, a share of the window's.
const SLIDER: f32 = 0.10;
/// The tilt steering's bar of before the grid: above VIEW and LOOK, clear of HAND.
const TILT_BAR: Rect = Rect { x0: 0.39, y0: 0.79, x1: 0.61, y1: 0.84 };

/// Below the race HUD and the pause menu; over the letterbox bars while a
/// screen shows them, like the menu's own rows.
fn button_z(bars: bool) -> i32 {
    if bars { crate::transition::BARS_Z + 1 } else { -1 }
}

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut mobile: ResMut<Mobile>,
    drawn: Query<Entity, With<Drawn>>,
    arts: Option<ResMut<Assets<ButtonArt>>>,
) {
    let Some(mut arts) = arts else { return };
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
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                GlobalZIndex(height(zone)),
                Visibility::Hidden,
                UiTargetCamera(camera),
            ))
            .with_child((
                ZoneArt(i),
                touch_art::fit(zone.button),
                MaterialNode(arts.add(ButtonArt::new(touch_art::icon(zone.button), 0., 0., placed.opacity))),
            ));
    }
    let mut steering = |icon, node: Node| {
        (
            (Drawn, crate::text_layers::TextLayer::Hud),
            Node { position_type: PositionType::Absolute, ..node },
            MaterialNode(arts.add(ButtonArt::new(icon, 0., 1., 1.))),
            GlobalZIndex(-1),
            Visibility::Hidden,
            UiTargetCamera(camera),
        )
    };
    match mobile.setup.steering {
        Steering::Tilt(_) => {
            let Rect { x0, y0, x1, y1 } = mobile.bar();
            let node = Node {
                left: percent(x0 * 100.),
                top: percent(y0 * 100.),
                width: percent((x1 - x0) * 100.),
                height: percent((y1 - y0) * 100.),
                ..default()
            };
            commands.spawn((SteerBar, steering(Icon::Tilt, node)));
        }
        Steering::Drag => {
            commands.spawn((DragSlider, steering(Icon::Slider, Node { height: percent(SLIDER * 100.), ..default() })));
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn present(
    mobile: Res<Mobile>,
    arts: Option<ResMut<Assets<ButtonArt>>>,
    time: Res<Time<Real>>,
    window: Query<&Window, With<PrimaryWindow>>,
    borders: Option<Res<crate::transition::Borders>>,
    mut zones: Query<(&ZoneNode, &mut Visibility, &mut GlobalZIndex)>,
    pictures: Query<(&ZoneArt, &MaterialNode<ButtonArt>)>,
    mut bar: Query<(&MaterialNode<ButtonArt>, &mut Visibility), (With<SteerBar>, Without<ZoneNode>)>,
    mut slider: Query<
        (&MaterialNode<ButtonArt>, &mut Visibility, &mut Node),
        (With<DragSlider>, Without<ZoneNode>, Without<SteerBar>),
    >,
) {
    let Some(mut arts) = arts else { return };
    let visible = |show: bool| if show { Visibility::Inherited } else { Visibility::Hidden };
    let off = mobile.off || mobile.intro;
    let drag = mobile.fingers.drag().filter(|_| !off);
    let bars = button_z(borders.is_some_and(|b| !b.off()));
    for (node, mut visibility, mut z) in &mut zones {
        // The old zones of this frame may outlast a shorter new layout.
        let Some(placed) = mobile.placed.get(node.0) else { continue };
        // The pause menu has black bars of its own, without `Borders`.
        z.set_if_neq(GlobalZIndex(height(&placed.zone).max(bars)));
        visibility.set_if_neq(visible(mobile.shown(&placed.zone)));
    }
    for (art, picture) in &pictures {
        let Some(placed) = mobile.placed.get(art.0) else { continue };
        let button = placed.zone.button;
        let value = match button {
            Button::Throttle | Button::Brake => mobile.held.value(button),
            Button::Stick => mobile.steer_shown(),
            _ => 0.,
        };
        // The slider under the thumb takes the double arrow's place.
        let opacity = if button == Button::DragArea && drag.is_some() { 0. } else { placed.opacity };
        let lit = mobile.held.down(button) || mobile.replay.lit(button);
        let glow = arts.get(&picture.0).map_or(0., |art| art.glow(lit, time.delta_secs()));
        touch_art::show(&mut arts, &picture.0, ButtonArt::new(mobile.replay.icon(button), value, glow, opacity));
    }
    for (picture, mut visibility) in &mut bar {
        visibility.set_if_neq(visible(!off && mobile.layer != Layer::Replay));
        touch_art::show(&mut arts, &picture.0, ButtonArt::new(Icon::Tilt, mobile.steer_shown(), 1., 1.));
    }
    for (picture, mut visibility, mut node) in &mut slider {
        visibility.set_if_neq(visible(drag.is_some()));
        let Some((middle, value, way)) = drag else { continue };
        let area = mobile.placed.iter().find(|p| p.zone.button == Button::DragArea);
        touch_art::show(&mut arts, &picture.0, ButtonArt::new(Icon::Slider, value, 1., area.map_or(1., |p| p.opacity)));
        // The knob's middle reaches full lock, so its radius comes on top.
        let aspect = window.iter().next().map_or(16. / 9., |w| w.width() / w.height().max(1.));
        let width = 2. * way + SLIDER / aspect;
        let mut new = node.clone();
        new.left = percent((middle.0 - width / 2.) * 100.);
        new.top = percent((middle.1 - SLIDER / 2.) * 100.);
        new.width = percent(width * 100.);
        node.set_if_neq(new);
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
    touch_art::install(app);
    crate::safe_area::install(app);
    app.insert_resource(mobile)
        .add_systems(
            PreUpdate,
            update.after(InputSystems).before(crate::input::sample),
        )
        .add_systems(Update, (ui_scale, spawn, present).chain())
        // Until a key or a pad's button is used the menus are a phone's.
        .add_systems(Startup, |actions: Option<ResMut<crate::input::Actions>>| {
            if let Some(mut actions) = actions {
                actions.point_menu(crate::input::MenuDevice::Touch);
            }
        });
    #[cfg(target_os = "android")]
    crate::android_sensor::install(app);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::Button;
    use super::*;

    const TILT: tilt::Settings = tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
    const ALL: [Steering; 4] = [Steering::Tilt(TILT), Steering::Drag, Steering::Buttons, Steering::Stick];

    /// The bars on the menu screens cover 15 % of the height at the bottom,
    /// where the lower buttons are.
    #[test]
    fn the_letterbox_bars_do_not_cover_the_menu_buttons() {
        let bar = 1. - crate::transition::bar_shares(0.).1;
        assert!(ALL.map(layout).iter().flatten().any(|z| z.layer == Layer::Menu && z.rect.y1 > bar));
        assert!(button_z(true) > crate::transition::BARS_Z && button_z(false) < 0);
    }

    #[test]
    fn a_menu_has_the_room_between_its_buttons() {
        for steering in ALL {
            let mut mobile = Mobile::new(steering.into());
            assert_eq!(mobile.menu_room(), Some((0.25, 0.88)));
            mobile.pad = true;
            assert_eq!(mobile.menu_room(), None);
        }
    }

    #[test]
    fn the_buttons_of_a_menu_lie_above_the_black_bars() {
        let mut menu = 0;
        for steering in ALL {
            for placed in &Mobile::new(steering.into()).placed {
                let zone = &placed.zone;
                let over = zone.layer == Layer::Replay || zone.layer == Layer::Menu && zone.button != Button::Pause;
                assert_eq!(height(zone) > crate::transition::BARS_Z, over, "{}", zone.label);
                menu += usize::from(over);
            }
        }
        assert!(menu >= 8, "{menu}");
    }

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

    /// Every replay has the same buttons in the same places; what only some
    /// of them can do comes on top. Nothing lies on anything else, on any
    /// screen, and BACK stands where the menus have it.
    #[test]
    fn a_replay_has_its_own_buttons_apart_from_each_other() {
        use super::Button::*;
        let common = [ReplayRewind, ReplayForward, ReplayView, ReplayPause, ReplaySlow, ReplayBack];
        let instant = ReplayButtons { awake: true, flashback: true, ..default() };
        let whole = ReplayButtons { awake: true, laps: true, marks: Some((true, false)), save: true, ..default() };
        for steering in ALL {
            for aspect in [4. / 3., 1.5, 16. / 10., 16. / 9., 2., 20. / 9., 21. / 9., 2.4] {
                let mut m = Mobile::new(steering.into());
                m.keep_clear(&Default::default(), aspect);
                m.layer = Layer::Replay;
                let seen = |m: &Mobile| -> Vec<Zone> { m.placed.iter().map(|p| p.zone).filter(|z| m.shown(z)).collect() };
                assert!(seen(&m).is_empty(), "asleep");
                let mut places = Vec::new();
                for (replay, more) in [(instant, 1), (whole, 5)] {
                    m.replay = replay;
                    let zones = seen(&m);
                    assert_eq!(zones.len(), common.len() + more);
                    assert!(zones.iter().all(|z| text_layer(z) == crate::text_layers::TextLayer::Over));
                    for (i, a) in zones.iter().enumerate() {
                        let r = a.rect;
                        assert!(0. <= r.x0 && r.x1 <= 1. && 0. <= r.y0 && r.y1 <= 1., "{a:?}");
                        for b in &zones[i + 1..] {
                            let s = b.rect;
                            let apart = r.x1 <= s.x0 + 1e-5 || s.x1 <= r.x0 + 1e-5 || r.y1 <= s.y0 + 1e-5 || s.y1 <= r.y0 + 1e-5;
                            assert!(apart, "{aspect}: {a:?} overlaps {b:?}");
                        }
                    }
                    places.push(common.map(|button| zones.iter().find(|z| z.button == button).unwrap().rect));
                }
                assert_eq!(places[0], places[1]);
            }
        }
        let zones = placed(ALL[0], &Changes::default(), false, Frame::default());
        let at = |button| {
            let r = zones.iter().find(|p| p.zone.button == button).unwrap().zone.rect;
            Vec2::new(r.x0 + r.x1, r.y0 + r.y1) / 2.
        };
        assert!(at(ReplayBack).distance(at(MenuBack)) < 0.06);
        // The camera button is the race's.
        assert!(at(ReplayView).distance(at(ChangeView)) < 1e-4);
    }

    /// The camera flight before a race start hides every button.
    #[test]
    fn a_race_intro_has_no_buttons() {
        let mut m = Mobile::new(ALL[0].into());
        m.layer = Layer::Drive;
        let seen = |m: &Mobile| m.placed.iter().filter(|p| m.shown(&p.zone)).count();
        assert!(seen(&m) > 1);
        m.intro = true;
        assert_eq!(seen(&m), 0);
    }

    #[test]
    fn a_replays_buttons_show_what_is_on() {
        let mut replay = ReplayButtons { awake: true, marks: Some((true, false)), ..default() };
        assert!(replay.lit(Button::ReplayClipStart) && !replay.lit(Button::ReplayClipEnd) && !replay.lit(Button::ReplaySlow));
        assert_eq!(replay.icon(Button::ReplayPause), Icon::Pause);
        (replay.paused, replay.slow) = (true, true);
        assert!(replay.lit(Button::ReplaySlow) && replay.icon(Button::ReplayPause) == Icon::Play);
    }

    /// The whole way of a finger, and of a desktop's mouse, to a replay's
    /// button. The touch that wakes the buttons presses none.
    #[test]
    fn a_finger_and_the_mouse_press_a_replays_button() {
        use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};
        use crate::replay::{Replay, race_tests::{fall_asleep, running_replay}};
        let mut app = App::new();
        app.add_message::<WindowFocused>()
            .add_message::<TouchInput>()
            .init_resource::<Touches>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Time<Real>>()
            .insert_resource(running_replay())
            .insert_resource(Mobile::new(ALL[0].into()))
            .add_systems(Update, (touch_screen_input_system, update).chain());
        let size = Vec2::new(1600., 720.);
        let window = app.world_mut().spawn((Window { resolution: (1600, 720).into(), ..default() }, PrimaryWindow)).id();
        let place = {
            let mobile = app.world().resource::<Mobile>();
            let rect = mobile.placed.iter().find(|p| p.zone.button == Button::ReplayPause).unwrap().zone.rect;
            Vec2::new(rect.x0 + rect.x1, rect.y0 + rect.y1) / 2. * size
        };
        let held = |app: &App| app.world().resource::<Mobile>().held.down(Button::ReplayPause);
        let finger = |app: &mut App, phase| {
            app.world_mut().write_message(TouchInput { phase, position: place, window, force: None, id: 5 });
            app.update();
        };
        let mouse = |app: &mut App, down: bool| {
            app.world_mut().get_mut::<Window>(window).unwrap().set_cursor_position(Some(place));
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            if down { mouse.press(MouseButton::Left) } else { mouse.release(MouseButton::Left) }
            app.update();
        };
        app.update();
        assert!(app.world().resource::<Mobile>().layer == Layer::Replay && !held(&app));
        finger(&mut app, TouchPhase::Started);
        assert!(held(&app));
        finger(&mut app, TouchPhase::Ended);
        app.update();
        assert!(!held(&app));

        fall_asleep(&mut app.world_mut().resource_mut::<Replay>());
        finger(&mut app, TouchPhase::Started);
        app.update();
        assert!(!held(&app) && app.world().resource::<Mobile>().replay.awake);
        finger(&mut app, TouchPhase::Ended);
        finger(&mut app, TouchPhase::Started);
        assert!(held(&app));
        finger(&mut app, TouchPhase::Ended);
        app.update();

        if cfg!(not(target_os = "android")) {
            mouse(&mut app, true);
            assert!(held(&app));
            // The second frame clears what the first has seen, as in the game.
            mouse(&mut app, false);
            mouse(&mut app, false);
            assert!(!held(&app));
        }
    }

    /// One brake: under the left thumb when that has nothing to steer, else
    /// beside the gas, so that one thumb slides between them.
    #[test]
    fn there_is_one_brake_level_with_the_gas() {
        for (steering, drive) in ALL.into_iter().zip(ALL.map(layout)) {
            let gas = drive.iter().find(|z| z.button == Button::Throttle).unwrap().rect;
            let brakes: Vec<_> = drive.iter().filter(|z| z.button == Button::Brake).map(|z| z.rect).collect();
            let [brake] = brakes[..] else { panic!("{steering:?} {brakes:?}") };
            assert!(brake.y0 == gas.y0 && brake.y1 == gas.y1);
            let beside = if matches!(steering, Steering::Tilt(_)) { brake.x0 } else { gas.x0 - brake.x1 };
            assert!((-1e-4..0.03).contains(&beside), "{steering:?} {brake:?}");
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
    fn a_new_arrangement_applies_at_once() {
        let mut m = Mobile::new(Steering::Drag.into());
        m.drawn = true;
        let setup = |steering, layout: &str| Setup { changes: Changes::parse(layout).unwrap(), ..Setup::from(steering) };
        let gas = |m: &Mobile| m.placed.iter().find(|p| p.zone.button == Button::Throttle).unwrap().zone.rect.x1;
        m.arrange(setup(Steering::Drag, "standard"));
        assert!(m.drawn);
        m.arrange(setup(Steering::Drag, "drag.gas:-100:0:100:100"));
        assert!(!m.drawn && (gas(&m) - 0.9).abs() < 1e-3);
        // Another way to steer has a layout of its own.
        m.arrange(setup(Steering::Stick, "drag.gas:-100:0:100:100"));
        assert!(gas(&m) > 0.95 && m.placed.iter().any(|p| p.zone.button == Button::Stick));
    }

    /// A phone held like a wheel, turned to the right by so many degrees.
    fn held(degrees: f32) -> Option<[f32; 3]> {
        let angle = (90. - degrees).to_radians();
        Some([angle.sin(), angle.cos(), 0.])
    }

    /// Steers with what the screen offers, as the race reads it: to the left
    /// (-1), not at all (0) or to the right (1).
    fn steer(app: &mut App, way: f32) -> f32 {
        let mut m = app.world_mut().resource_mut::<Mobile>();
        m.layer = Layer::Drive;
        let zones = live(&m.placed.iter().map(|p| p.zone).collect::<Vec<_>>(), Layer::Drive, false);
        let middle = |button| {
            let r = zones.iter().find(|z| z.button == button).unwrap_or_else(|| panic!("no {button:?}")).rect;
            ((r.x0 + r.x1) / 2., (r.y0 + r.y1) / 2.)
        };
        m.fingers.clear();
        let finger = match m.setup.steering {
            Steering::Tilt(_) => None,
            _ if way == 0. => None,
            Steering::Drag => Some((middle(Button::DragArea), 0.1)),
            Steering::Stick => Some((middle(Button::Stick), 0.1)),
            Steering::Buttons if way < 0. => Some((middle(Button::SteerLeft), 0.)),
            Steering::Buttons => Some((middle(Button::SteerRight), 0.)),
        };
        let down = |new, moved| finger.map(|((x, y), far)| Touch { id: 1, at: (x + way * far * moved, y), new });
        m.fingers.step(down(true, 0.).as_slice(), &[], &zones, 0.016);
        m.held = m.fingers.step(down(false, 1.).as_slice(), &[], &zones, 0.016);
        m.tilt_by(held(0.), 1., false);
        m.tilt_by(held(way * 30.), 1., false);
        app.update();
        // The race has the left side positive.
        -app.world().resource::<crate::input::Actions>().controls().steering
    }

    pub(crate) fn steers(app: &mut App, what: &str) {
        for way in [-1., 0., 1., 0.] {
            let got = steer(app, way);
            assert!(if way == 0. { got == 0. } else { got * way > 0.5 }, "{what}: {way} gives {got}");
        }
    }

    /// The pages of a race with the touch controls `settings` starts with.
    fn race_with_pages(settings: crate::input::Settings) -> App {
        let mut app = App::new();
        app.init_resource::<crate::input::ShiftQueue>().add_systems(PreUpdate, crate::input::sample);
        give_pages(&mut app, settings);
        app.update();
        app
    }

    /// Gives a race the touch controls and the pages.
    pub(crate) fn give_pages(app: &mut App, settings: crate::input::Settings) {
        let root = std::path::Path::new("missing");
        app.insert_resource(crate::input::load(root, &settings, true).unwrap().0)
            .insert_resource(Mobile::new(settings.touch_setup()))
            .insert_resource(crate::front_end::FrontEnd::options_menu(
                crate::front_end::Video::from_settings(&crate::settings::Settings::default()),
                default(),
            ));
        crate::input_options::install(app, root, &settings, true);
    }

    pub(crate) fn choose(app: &mut App, change: impl FnOnce(&mut crate::input::Settings)) {
        change(&mut app.world_mut().resource_mut::<crate::front_end::FrontEnd>().input);
        app.update();
    }

    /// A way to steer chosen in a race steers at once, from every way to every
    /// other. It took neither the old nor the new one until 1 January 2027.
    #[test]
    fn every_way_to_steer_works_as_soon_as_it_is_chosen() {
        use crate::input::{Settings, TouchSteering};
        for (from, was) in TouchSteering::ALL {
            for (to, is) in TouchSteering::ALL {
                let mut app = race_with_pages(Settings { touch_steering: Some(from), ..default() });
                steers(&mut app, &format!("{was} at the start"));
                choose(&mut app, |input| input.touch_steering = Some(to));
                steers(&mut app, &format!("{was} to {is}"));
                let m = app.world().resource::<Mobile>();
                assert_eq!(m.tilt.is_some(), to == TouchSteering::Tilt, "the sensor follows this");
                let pictured = |button| m.placed.iter().any(|p| p.zone.button == button);
                assert_eq!(pictured(Button::SteerLeft), to == TouchSteering::Buttons, "{is}");
                assert_eq!(pictured(Button::Stick), to == TouchSteering::Stick, "{is}");
                choose(&mut app, |input| input.touch_steering = Some(from));
                steers(&mut app, &format!("{was} to {is} and back"));
            }
        }
    }

    /// What waits for the next race leaves the running one as it was.
    #[test]
    fn a_row_that_waits_does_not_take_the_steering_away() {
        use crate::input::{Device, Settings, TouchSteering};
        for (way, name) in TouchSteering::ALL {
            let mut app = race_with_pages(Settings { touch_steering: Some(way), ..default() });
            choose(&mut app, |input| (input.touch, input.device) = (Some(false), Device::Keyboard));
            steers(&mut app, name);
            // And with a change that does not wait.
            choose(&mut app, |input| input.touch_steering = Some(TouchSteering::Buttons));
            steers(&mut app, name);
        }
    }

    #[test]
    fn the_settings_of_tilt_apply_while_it_steers() {
        let mut m = Mobile::new(ALL[0].into());
        m.layer = Layer::Menu;
        let tilt = |max_angle, neutral| Setup::from(Steering::Tilt(tilt::Settings { max_angle, neutral, smoothing: 0. }));
        m.arrange(tilt(30., None));
        m.tilt_by(held(10.), 1., false);
        m.tilt_by(held(25.), 1., false);
        assert!((m.steer_shown() - 0.5).abs() < 1e-3, "{}", m.steer_shown());
        // A shorter way to full lock: straight ahead stays where it was.
        m.arrange(tilt(15., None));
        m.tilt_by(held(25.), 1., false);
        assert!((m.steer_shown() - 1.).abs() < 1e-3);
        m.arrange(tilt(20., Some(5.)));
        m.tilt_by(held(15.), 1., false);
        assert!((m.steer_shown() - 0.5).abs() < 1e-3);
        // Auto again, chosen over a page with the phone held at 40 degrees:
        // straight ahead is how it is held when the race goes on.
        m.arrange(tilt(20., None));
        m.tilt_by(held(40.), 1., false);
        m.layer = Layer::Drive;
        m.tilt_by(held(8.), 1., false);
        assert!(m.steer_shown() == 0. && m.tilt.as_ref().unwrap().neutral().is_some_and(|n| (n - 8.).abs() < 1e-3));
        m.tilt_by(held(18.), 1., false);
        assert!((m.steer_shown() - 0.5).abs() < 1e-3, "once only");
    }

    /// What the race HUD keeps clear of (hud_layout.rs tests that it does).
    #[test]
    fn the_pictures_lie_in_their_zones_and_apart() {
        for (steering, mirrored) in ALL.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let mut m = Mobile::new(Setup { mirrored, ..steering.into() });
            m.manual = true;
            for window in [4. / 3., 16. / 9., 20. / 9.] {
                let buttons = m.buttons(window);
                assert!(buttons.len() >= 9, "{steering:?}");
                for (i, b) in buttons.iter().enumerate() {
                    let inside = |r: &Rect| r.x0 <= b.x0 + 1e-4 && b.x1 <= r.x1 + 1e-4 && r.y0 <= b.y0 && b.y1 <= r.y1;
                    assert!(*b == m.bar() || m.placed.iter().any(|p| inside(&p.zone.rect)), "{b:?}");
                    for c in &buttons[i + 1..] {
                        assert!(b.x1 <= c.x0 || c.x1 <= b.x0 || b.y1 <= c.y0 || c.y1 <= b.y0, "{steering:?} {b:?} {c:?}");
                    }
                }
            }
            m.pad = true;
            assert!(m.buttons(2.).is_empty());
        }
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
