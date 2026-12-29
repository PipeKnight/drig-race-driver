//! The editor for the touch layout (row 587, docs/ANDROID.md "Controls"): the
//! driving buttons as in a race, moved with a finger, and a panel with size,
//! opacity, Reset, Cancel and Done. The arrangement itself is in
//! `touch_layout.rs`. `Screen` is pure; the systems below read the fingers,
//! the mouse and the menu's keys for it and draw it. AUTHORED: the original
//! has no touch controls.
use crate::front_end::FrontEnd;
use crate::front_font::FrontFonts;
use crate::input::Actions;
use crate::menu_panel::{colour, u};
use crate::pause_menu::{Nav, Repeat, nav};
use crate::text_layers::TextLayer;
use crate::touch_art::{self, ButtonArt};
use crate::touch_controls::{Mobile, Rect, Steering};
use crate::touch_layout::{Changes, Editor, OPACITY, Placed, SIZE};
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::ui_render::prelude::MaterialNode;
use bevy::window::{PrimaryWindow, WindowFocused};
use std::ops::RangeInclusive;

/// The panel in 1/720 of the window's height. A row for a finger is at least
/// 6 mm high on a phone with a 68 mm high screen.
const PANEL: Vec2 = Vec2::new(560., 296.);
const ROW: f32 = 64.;
const HEAD: [f32; 4] = [0., 0., 560., ROW];
const HINT: [f32; 4] = [16., 64., 544., 92.];
const ARROW: f32 = 80.;
const SLIDERS: [f32; 2] = [94., 158.];
/// The slider's track; its row takes a finger a little beyond both ends.
const TRACK: [f32; 2] = [150., 460.];
const ACTIONS: [f32; 4] = [0., 228., 560., 292.];

/// One step of a slider in percent, and of a button moved by keys in
/// thousandths of the window.
const STEP: u8 = 5;
const NUDGE: i16 = 10;

/// What a finger or the cursor is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Less,
    More,
    Size,
    Opacity,
    Reset,
    Cancel,
    Done,
    /// The rest of the panel: a finger moves the panel out of the way.
    Body,
}

/// The rows of the panel for keys and a pad.
const ROWS: [Part; 6] = [Part::Body, Part::Size, Part::Opacity, Part::Reset, Part::Cancel, Part::Done];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: u64,
    /// In fractions of the window.
    pub at: (f32, f32),
    pub new: bool,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    id: u64,
    at: (f32, f32),
    part: Option<Part>,
}

/// How the player left the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The layout in `Screen::editor` is the new one.
    Done,
    Cancelled,
}

#[derive(Debug)]
pub struct Screen {
    pub editor: Editor,
    /// The panel's upper left corner in fractions of the window.
    panel: (f32, f32),
    placed: bool,
    row: usize,
    /// Keys move the chosen button instead of the cursor.
    moving: bool,
    holds: Vec<Hold>,
    /// Fingers that were down when the editor opened: they do nothing here.
    blocked: Vec<u64>,
    fresh: bool,
}

fn percent_at(range: &RangeInclusive<u8>, share: f32) -> u8 {
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    let step = f32::from(STEP);
    (((low + share.clamp(0., 1.) * (high - low)) / step).round() * step) as u8
}

fn share_of(range: &RangeInclusive<u8>, percent: u8) -> f32 {
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    ((f32::from(percent) - low) / (high - low)).clamp(0., 1.)
}

impl Screen {
    pub fn new(steering: Steering, changes: Changes, mirrored: bool) -> Self {
        Self {
            editor: Editor::new(steering, changes, mirrored),
            panel: (0., 0.),
            placed: false,
            row: 0,
            moving: false,
            holds: Vec::new(),
            blocked: Vec::new(),
            fresh: true,
        }
    }

    /// The panel's size in fractions of a window `aspect` times as wide as high.
    fn size(aspect: f32) -> (f32, f32) {
        (PANEL.x / 720. / aspect, PANEL.y / 720.)
    }

    fn keep_panel_on_screen(&mut self, aspect: f32) {
        let (w, h) = Self::size(aspect);
        if !self.placed {
            self.placed = true;
            self.panel = ((1. - w) / 2., 0.3);
        }
        self.panel.0 = self.panel.0.clamp(0., (1. - w).max(0.));
        self.panel.1 = self.panel.1.clamp(0., (1. - h).max(0.));
    }

    /// A place on the panel in the panel's own units.
    fn on_panel(&self, at: (f32, f32), aspect: f32) -> Vec2 {
        Vec2::new((at.0 - self.panel.0) * 720. * aspect, (at.1 - self.panel.1) * 720.)
    }

    fn part(&self, at: (f32, f32), aspect: f32) -> Option<Part> {
        let p = self.on_panel(at, aspect);
        let within = |low: f32, high: f32, x: f32| (low..high).contains(&x);
        if !within(0., PANEL.x, p.x) || !within(0., PANEL.y, p.y) {
            return None;
        }
        let slider = within(TRACK[0] - 20., TRACK[1] + 20., p.x);
        Some(if within(HEAD[1], HEAD[3], p.y) && p.x < ARROW {
            Part::Less
        } else if within(HEAD[1], HEAD[3], p.y) && p.x >= PANEL.x - ARROW {
            Part::More
        } else if slider && within(SLIDERS[0], SLIDERS[0] + ROW, p.y) {
            Part::Size
        } else if slider && within(SLIDERS[1], SLIDERS[1] + ROW, p.y) {
            Part::Opacity
        } else if within(ACTIONS[1], ACTIONS[3], p.y) {
            [Part::Reset, Part::Cancel, Part::Done][((p.x / PANEL.x * 3.) as usize).min(2)]
        } else {
            Part::Body
        })
    }

    fn slide(&mut self, part: Part, at: (f32, f32), aspect: f32) {
        let share = (self.on_panel(at, aspect).x - TRACK[0]) / (TRACK[1] - TRACK[0]);
        match part {
            Part::Size => self.editor.resize(percent_at(&SIZE, share)),
            Part::Opacity => self.editor.fade(percent_at(&OPACITY, share)),
            _ => {}
        }
    }

    fn press(&mut self, part: Part) -> Option<Outcome> {
        match part {
            Part::Less | Part::More => self.editor.next(part == Part::Less),
            Part::Reset => self.editor.reset(),
            Part::Cancel => return Some(Outcome::Cancelled),
            Part::Done => return Some(Outcome::Done),
            Part::Size | Part::Opacity | Part::Body => {}
        }
        None
    }

    /// Lets go of everything: another app came to the front.
    pub fn lose(&mut self) {
        for hold in std::mem::take(&mut self.holds) {
            self.editor.release(hold.id);
        }
    }

    /// One frame: the fingers that are down, those lifted since the last frame
    /// and the menu keys.
    pub fn step(&mut self, down: &[Finger], lifted: &[u64], nav: Nav, aspect: f32) -> Option<Outcome> {
        self.editor.frame.aspect = aspect;
        self.keep_panel_on_screen(aspect);
        if std::mem::take(&mut self.fresh) {
            self.blocked = down.iter().map(|f| f.id).collect();
            return None;
        }
        self.blocked.retain(|id| down.iter().any(|f| f.id == *id && !f.new));
        let mut outcome = None;
        for hold in std::mem::take(&mut self.holds) {
            if let Some(finger) = down.iter().find(|f| f.id == hold.id && !f.new) {
                self.holds.push(Hold { at: finger.at, ..hold });
                match hold.part {
                    None => self.editor.drag(hold.id, finger.at),
                    Some(Part::Body) => {
                        self.panel.0 += finger.at.0 - hold.at.0;
                        self.panel.1 += finger.at.1 - hold.at.1;
                        self.keep_panel_on_screen(aspect);
                    }
                    Some(part) => self.slide(part, finger.at, aspect),
                }
                continue;
            }
            self.editor.release(hold.id);
            // A button counts when the finger lifts while still on it.
            if let Some(part) = hold.part
                && lifted.contains(&hold.id)
                && self.part(hold.at, aspect) == Some(part)
            {
                outcome = outcome.or(self.press(part));
            }
        }
        for finger in down {
            if self.blocked.contains(&finger.id) || self.holds.iter().any(|h| h.id == finger.id) {
                continue;
            }
            self.moving = false;
            let part = self.part(finger.at, aspect);
            match part {
                None => self.editor.press(finger.id, finger.at),
                Some(part) => self.slide(part, finger.at, aspect),
            }
            self.holds.push(Hold { id: finger.id, at: finger.at, part });
        }
        outcome.or_else(|| self.keys(nav))
    }

    fn keys(&mut self, nav: Nav) -> Option<Outcome> {
        if self.moving {
            let way = |less: bool, more: bool| NUDGE * (i16::from(more) - i16::from(less));
            if nav.left || nav.right || nav.up || nav.down {
                self.editor.nudge(way(nav.left, nav.right), way(nav.up, nav.down));
            }
            self.moving = !(nav.select || nav.back);
            return None;
        }
        if nav.back {
            return Some(Outcome::Cancelled);
        }
        if nav.up || nav.down {
            self.row = (self.row + if nav.up { ROWS.len() - 1 } else { 1 }) % ROWS.len();
        }
        let part = ROWS[self.row];
        if nav.left || nav.right {
            let step = |value: u8| if nav.right { value.saturating_add(STEP) } else { value.saturating_sub(STEP) };
            match (part, self.editor.values()) {
                (Part::Body, _) => self.editor.next(nav.left),
                (Part::Size, Some((size, _))) => self.editor.resize(step(size)),
                (Part::Opacity, Some((_, opacity))) => self.editor.fade(step(opacity)),
                _ => {}
            }
        }
        if nav.select {
            if part == Part::Body {
                if self.editor.values().is_none() {
                    self.editor.next(false);
                }
                self.moving = true;
            } else {
                return self.press(part);
            }
        }
        None
    }

    fn title(&self) -> String {
        let name = self.editor.shown().iter().find(|p| self.editor.is_chosen(p)).map(label);
        name.map_or("Choose a button".into(), |name| if self.moving { format!("Move {name}") } else { name.into() })
    }

    fn hint(&self) -> &'static str {
        if self.editor.shown().iter().any(|p| self.editor.overlaps(p)) {
            "Red buttons overlap; the smaller one wins."
        } else {
            "Drag a button, or this panel, to move it."
        }
    }
}

fn label(placed: &Placed) -> &'static str {
    if placed.zone.label.is_empty() { "STICK" } else { placed.zone.label }
}

/// The left mouse button as a finger.
const MOUSE: u64 = u64::MAX;

#[allow(clippy::too_many_arguments)]
fn run(
    mut front: ResMut<FrontEnd>,
    mobile: Option<ResMut<Mobile>>,
    touches: Option<Res<Touches>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    actions: Option<Res<Actions>>,
    mut repeat: Local<Repeat>,
    mut focus: MessageReader<WindowFocused>,
    window: Query<&Window, With<PrimaryWindow>>,
    time: Option<Res<Time<Real>>>,
) {
    let lost = focus.read().any(|event| !event.focused);
    let dt = time.map_or(0., |t| t.delta_secs());
    let nav = actions.map_or(Nav::default(), |actions| nav(&actions, &mut repeat, dt));
    let open = front.layout_editor.is_some();
    let sides = mobile.as_ref().map_or((0., 0.), |m| m.frame().sides);
    if let Some(mut mobile) = mobile.filter(|m| m.editing != open) {
        mobile.editing = open;
    }
    if !open {
        return;
    }
    let front = &mut *front;
    let Some(screen) = &mut front.layout_editor else { return };
    let Some(window) = window.iter().next().filter(|w| w.width() > 0. && w.height() > 0.) else { return };
    screen.editor.frame.sides = sides;
    if lost {
        screen.lose();
    }
    let size = Vec2::new(window.width(), window.height());
    let (mut down, mut lifted) = (Vec::new(), Vec::new());
    if let Some(touches) = touches {
        down.extend(touches.iter().map(|t| {
            let at = t.position() / size;
            Finger { id: t.id(), at: (at.x, at.y), new: touches.just_pressed(t.id()) }
        }));
        lifted.extend(touches.iter_just_released().map(|t| t.id()));
    }
    if let Some(mouse) = mouse {
        if mouse.pressed(MouseButton::Left)
            && let Some(at) = window.cursor_position().map(|at| at / size)
        {
            down.push(Finger { id: MOUSE, at: (at.x, at.y), new: mouse.just_pressed(MouseButton::Left) });
        } else if mouse.just_released(MouseButton::Left) {
            lifted.push(MOUSE);
        }
    }
    if let Some(outcome) = screen.step(&down, &lifted, nav, size.x / size.y) {
        if outcome == Outcome::Done {
            front.input.touch_layout = screen.editor.changes;
        }
        front.layout_editor = None;
        log_line!("drive_touch_layout version=1 event=closed layout={}", front.input.touch_layout);
    }
}

const EDGE: Color = Color::srgba(1., 1., 1., 0.16);
const OVERLAP: Color = Color::srgb(0.9, 0.25, 0.15);

/// The most driving buttons a layout has.
const ZONES: usize = 16;

#[derive(Component)]
struct Root;

#[derive(Component, Clone, Copy, PartialEq)]
enum Piece {
    /// The area that takes the finger; its picture is a `ZoneArt`.
    Zone(usize),
    Panel,
    Title,
    /// Beside the title: the button before and the next one.
    Arrow(usize),
    Hint,
    Fill(usize),
    Value(usize),
    /// A row or button of the panel, lit up under the keys' cursor.
    Row(usize),
    RowText(usize),
}

/// Spawns the editor hidden. Above the settings pages, below the loading picture.
/// The picture in the zone of this number.
#[derive(Component)]
struct ZoneArt(usize);

fn spawn(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut arts: Option<ResMut<Assets<ButtonArt>>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else { return };
    *done = true;
    let text = |piece, size: f32, tint| {
        (piece, Text::new(""), TextFont { font_size: FontSize::Vh(size / 7.2), ..default() }, TextColor(tint))
    };
    let area = |[x0, y0, x1, y1]: [f32; 4]| Node {
        position_type: PositionType::Absolute,
        left: u(x0),
        top: u(y0),
        width: u(x1 - x0),
        height: u(y1 - y0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let full = Node { position_type: PositionType::Absolute, width: percent(100.), height: percent(100.), ..default() };
    commands
        .spawn((Root, full, BackgroundColor(colour::VEIL), Visibility::Hidden, TextLayer::Editor, GlobalZIndex(crate::transition::BARS_Z + 2), UiTargetCamera(camera)))
        .with_children(|root| {
            for i in 0..ZONES {
                let mut zone = root.spawn((
                    Piece::Zone(i),
                    Node {
                        position_type: PositionType::Absolute,
                        border: UiRect::all(px(2.)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(EDGE),
                ));
                if let Some(arts) = &mut arts {
                    let art = ButtonArt::new(touch_art::Icon::Pause, 0., 0., 1.);
                    zone.with_child((ZoneArt(i), Node::default(), MaterialNode(arts.add(art))));
                }
            }
            root.spawn((
                Piece::Panel,
                Node { position_type: PositionType::Absolute, width: u(PANEL.x), height: u(PANEL.y), ..default() },
                BackgroundColor(Color::srgba(0.05, 0.045, 0.035, 0.97)),
            ))
            .with_children(|panel| {
                panel.spawn((Piece::Row(0), area(HEAD), BackgroundColor(colour::BAR))).with_child(text(Piece::Title, 28., colour::TEXT));
                for (i, x) in [0., PANEL.x - ARROW].into_iter().enumerate() {
                    panel.spawn(area([x, 0., x + ARROW, ROW])).with_child(text(Piece::Arrow(i), 30., colour::CHOSEN));
                }
                panel.spawn(area(HINT)).with_child(text(Piece::Hint, 18., colour::TEXT));
                for (i, top) in SLIDERS.into_iter().enumerate() {
                    panel
                        .spawn((Piece::Row(i + 1), area([0., top, PANEL.x, top + ROW - 4.]), BackgroundColor(colour::BAR)))
                        .with_children(|row| {
                            row.spawn(Node { justify_content: JustifyContent::Start, ..area([16., 0., TRACK[0], ROW - 4.]) })
                                .with_child(text(Piece::RowText(i + 1), 22., colour::TEXT));
                            row.spawn((area([TRACK[0], 25., TRACK[1], 35.]), BackgroundColor(Color::srgba(1., 1., 1., 0.12))))
                                .with_child((
                                    Piece::Fill(i),
                                    Node { position_type: PositionType::Absolute, left: px(0.), height: percent(100.), ..default() },
                                    BackgroundColor(colour::CHOSEN),
                                ));
                            row.spawn(area([TRACK[1] + 10., 0., PANEL.x, ROW - 4.])).with_child(text(Piece::Value(i), 22., colour::TEXT));
                        });
                }
                let third = PANEL.x / 3.;
                for i in 0..3 {
                    let x = third * i as f32;
                    let place = area([x + 2., ACTIONS[1], x + third - 2., ACTIONS[3]]);
                    panel.spawn((Piece::Row(i + 3), place, BackgroundColor(colour::BAR))).with_child(text(Piece::RowText(i + 3), 24., colour::TEXT));
                }
            });
        });
}

fn draw(
    front: Res<FrontEnd>,
    fonts: Option<Res<FrontFonts>>,
    mut root: Query<&mut Visibility, With<Root>>,
    mut nodes: Query<(&Piece, &mut Node, Option<&mut BackgroundColor>, Option<&mut BorderColor>)>,
    mut texts: Query<(&Piece, &mut Text, &mut TextFont, &mut TextColor)>,
) {
    for mut visibility in &mut root {
        visibility.set_if_neq(if front.layout_editor.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    }
    let Some(screen) = &front.layout_editor else { return };
    let shown = screen.editor.shown();
    let values = screen.editor.values();
    let shares = values.map(|(size, opacity)| [share_of(&SIZE, size), share_of(&OPACITY, opacity)]);
    for (piece, mut node, background, border) in &mut nodes {
        let mut tint = None;
        let mut new = (*node).clone();
        match *piece {
            Piece::Zone(i) => {
                let Some(p) = shown.get(i) else {
                    new.display = Display::None;
                    node.set_if_neq(new);
                    continue;
                };
                new.display = Display::Flex;
                let Rect { x0, y0, x1, y1 } = p.zone.rect;
                (new.left, new.top) = (percent(x0 * 100.), percent(y0 * 100.));
                (new.width, new.height) = (percent((x1 - x0) * 100.), percent((y1 - y0) * 100.));
                let edge = if screen.editor.is_chosen(p) {
                    colour::CHOSEN
                } else if screen.editor.overlaps(p) {
                    OVERLAP
                } else {
                    EDGE
                };
                if let Some(mut border) = border {
                    border.set_if_neq(BorderColor::all(edge));
                }
            }
            Piece::Panel => (new.left, new.top) = (percent(screen.panel.0 * 100.), percent(screen.panel.1 * 100.)),
            Piece::Fill(i) => new.width = percent(shares.map_or(0., |s| s[i] * 100.)),
            Piece::Row(i) => tint = Some(if i == screen.row { colour::CHOSEN } else { colour::BAR }),
            _ => {}
        }
        node.set_if_neq(new);
        if let (Some(tint), Some(mut background)) = (tint, background) {
            background.set_if_neq(BackgroundColor(tint));
        }
    }
    let on = |row: usize| if row == screen.row { colour::CHOSEN_TEXT } else { colour::TEXT };
    for (piece, mut text, mut font, mut tint) in &mut texts {
        let (words, shade) = match *piece {
            Piece::Title => (screen.title(), on(0)),
            Piece::Arrow(i) => (["<", ">"][i].into(), if screen.row == 0 { colour::CHOSEN_TEXT } else { colour::CHOSEN }),
            Piece::Hint => (screen.hint().to_string(), colour::TEXT),
            Piece::Value(i) => {
                (values.map_or("-".into(), |(size, opacity)| format!("{} %", [size, opacity][i])), on(i + 1))
            }
            Piece::RowText(i) => {
                let reset = if values.is_some() { "Reset button" } else { "Reset all" };
                (["", "Size", "Opacity", reset, "Cancel", "Done"][i].to_string(), on(i))
            }
            _ => continue,
        };
        // As on the settings pages: the original's faces in capitals, sentences as they are.
        let fonts = fonts.as_deref();
        let words = if fonts.is_some() && *piece != Piece::Hint { words.to_uppercase() } else { words };
        let face = fonts.map(|f| if *piece == Piece::Title { &f.title } else { &f.text }).filter(|f| f.covers(&words));
        let source = face.map_or_else(FontSource::default, |f| FontSource::Handle(f.font.clone()));
        if font.font != source {
            font.font = source;
        }
        if text.0 != words {
            text.0 = words;
        }
        tint.set_if_neq(TextColor(shade));
    }
}

/// The pictures of the buttons in the editor, none of them pressed.
fn draw_arts(
    front: Res<FrontEnd>,
    arts: Option<ResMut<Assets<ButtonArt>>>,
    mut pictures: Query<(&ZoneArt, &mut Node, &MaterialNode<ButtonArt>)>,
) {
    let (Some(screen), Some(mut arts)) = (&front.layout_editor, arts) else { return };
    let shown = screen.editor.shown();
    for (art, mut node, picture) in &mut pictures {
        let Some(p) = shown.get(art.0) else { continue };
        node.set_if_neq(touch_art::fit(p.zone.button));
        touch_art::show(&mut arts, &picture.0, ButtonArt::new(touch_art::icon(p.zone.button), 0., 0., p.opacity));
    }
}

/// Call once per app that has PC Settings.
pub fn install(app: &mut App) {
    touch_art::install(app);
    app.add_message::<WindowFocused>().add_systems(Update, (spawn, run.after(crate::front_end::update).after(crate::front_end::options_update), draw, draw_arts).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 20. / 9.;

    fn screen() -> Screen {
        let mut screen = Screen::new(Steering::Drag, Changes::default(), false);
        assert_eq!(screen.step(&[], &[], Nav::default(), WIDE), None);
        screen
    }

    fn finger(id: u64, at: (f32, f32)) -> Finger {
        Finger { id, at, new: false }
    }

    /// The window place of a point on the panel.
    fn on(screen: &Screen, x: f32, y: f32) -> (f32, f32) {
        (screen.panel.0 + x / 720. / WIDE, screen.panel.1 + y / 720.)
    }

    fn tap(screen: &mut Screen, at: (f32, f32)) -> Option<Outcome> {
        assert_eq!(screen.step(&[finger(9, at)], &[], Nav::default(), WIDE), None);
        screen.step(&[], &[9], Nav::default(), WIDE)
    }

    const GAS: (f32, f32) = (0.95, 0.75);

    #[test]
    fn a_finger_drags_a_button_and_done_hands_it_over() {
        let mut s = screen();
        s.step(&[finger(1, GAS)], &[], Nav::default(), WIDE);
        s.step(&[finger(1, (0.75, 0.65))], &[], Nav::default(), WIDE);
        s.step(&[], &[1], Nav::default(), WIDE);
        let at = on(&s, 500., 260.);
        assert_eq!(tap(&mut s, at), Some(Outcome::Done));
        assert_eq!(s.editor.changes.to_string(), "drag.grid/drag.gas:-200:-100:100:100");
    }

    #[test]
    fn the_sliders_change_the_chosen_button() {
        let mut s = screen();
        let end = on(&s, TRACK[1], SLIDERS[0] + 30.);
        tap(&mut s, end);
        assert_eq!(s.editor.changes, Changes::default(), "nothing is chosen");
        tap(&mut s, GAS);
        // Held sliders follow the finger anywhere.
        s.step(&[finger(1, end)], &[], Nav::default(), WIDE);
        assert_eq!(s.editor.values(), Some((160, 100)));
        s.step(&[finger(1, (0., 0.9))], &[], Nav::default(), WIDE);
        assert_eq!(s.editor.values(), Some((60, 100)));
        s.step(&[], &[1], Nav::default(), WIDE);
        let at = on(&s, TRACK[0], SLIDERS[1] + 30.);
        tap(&mut s, at);
        assert_eq!(s.editor.values(), Some((60, 20)));
        let reset = on(&s, 50., 260.);
        assert_eq!(tap(&mut s, reset), None);
        assert_eq!(s.editor.values(), Some((100, 100)));
    }

    #[test]
    fn the_panel_moves_out_of_the_way_and_stays_on_the_screen() {
        let mut s = screen();
        let grip = on(&s, 280., 30.);
        s.step(&[finger(1, grip)], &[], Nav::default(), WIDE);
        s.step(&[finger(1, (grip.0, 2.))], &[], Nav::default(), WIDE);
        assert!((s.panel.1 + PANEL.y / 720. - 1.).abs() < 1e-5, "{:?}", s.panel);
        assert_eq!(s.editor.changes, Changes::default());
    }

    #[test]
    fn a_button_counts_only_when_the_finger_lifts_on_it() {
        let mut s = screen();
        let done = on(&s, 500., 260.);
        s.step(&[finger(1, done)], &[], Nav::default(), WIDE);
        s.step(&[finger(1, (0.5, 0.05))], &[], Nav::default(), WIDE);
        assert_eq!(s.step(&[], &[1], Nav::default(), WIDE), None);
        // Lost to another app, not lifted.
        s.step(&[finger(1, done)], &[], Nav::default(), WIDE);
        s.lose();
        assert_eq!(s.step(&[], &[1], Nav::default(), WIDE), None);
        s.step(&[finger(1, done)], &[], Nav::default(), WIDE);
        assert_eq!(s.step(&[], &[], Nav::default(), WIDE), None);
        // The finger that opened the editor does nothing until it comes down again.
        let mut s = Screen::new(Steering::Drag, Changes::default(), false);
        assert_eq!(s.step(&[finger(1, done)], &[], Nav::default(), WIDE), None);
        s.step(&[finger(1, done)], &[], Nav::default(), WIDE);
        assert_eq!(s.step(&[], &[1], Nav::default(), WIDE), None);
        assert_eq!(tap(&mut s, done), Some(Outcome::Done));
    }

    #[test]
    fn keys_choose_move_and_leave() {
        let mut s = screen();
        let key = |s: &mut Screen, nav: Nav| s.step(&[], &[], nav, WIDE);
        let (select, back) = (Nav { select: true, ..default() }, Nav { back: true, ..default() });
        let (left, down) = (Nav { left: true, ..default() }, Nav { down: true, ..default() });
        key(&mut s, left);
        while s.title() != "GAS" {
            key(&mut s, left);
        }
        key(&mut s, select);
        assert_eq!(s.title(), "Move GAS");
        key(&mut s, left);
        key(&mut s, left);
        key(&mut s, back);
        assert_eq!(s.editor.changes.to_string(), "drag.grid/drag.gas:-20:0:100:100");
        key(&mut s, down);
        key(&mut s, left);
        assert_eq!(s.editor.values(), Some((95, 100)));
        assert_eq!(key(&mut s, back), Some(Outcome::Cancelled));
    }

    /// In the app, with the mouse: the settings get the new layout, and the
    /// buttons of the race are away while the editor is open.
    #[test]
    fn done_hands_the_layout_to_the_settings() {
        let video = crate::front_end::Video::from_settings(&crate::settings::Settings::default());
        let mut front = FrontEnd::options_menu(video, default());
        front.layout_editor = Some(Screen::new(Steering::Drag, Changes::default(), false));
        let mut app = App::new();
        app.add_message::<WindowFocused>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Time<Real>>()
            .insert_resource(front)
            .insert_resource(Mobile::new(Steering::Drag.into()))
            .add_systems(Update, run);
        let window = Window { resolution: (1600, 720).into(), ..default() };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let step = |app: &mut App, (x, y): (f32, f32), down: bool| {
            let at = Vec2::new(x * 1600., y * 720.);
            app.world_mut().get_mut::<Window>(window).unwrap().set_cursor_position(Some(at));
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            if down { mouse.press(MouseButton::Left) } else { mouse.release(MouseButton::Left) }
            app.update();
        };
        step(&mut app, GAS, false);
        assert!(app.world().resource::<Mobile>().editing);
        step(&mut app, GAS, true);
        step(&mut app, (0.85, 0.75), true);
        step(&mut app, (0.85, 0.75), false);
        let done = on(app.world().resource::<FrontEnd>().layout_editor.as_ref().unwrap(), 500., 260.);
        step(&mut app, done, true);
        step(&mut app, done, false);
        let front = app.world().resource::<FrontEnd>();
        assert!(front.layout_editor.is_none());
        assert_eq!(front.input.touch_layout.to_string(), "drag.grid/drag.gas:-100:0:100:100");
        step(&mut app, GAS, false);
        assert!(!app.world().resource::<Mobile>().editing);
    }

    #[test]
    fn every_layout_fits_the_drawn_buttons() {
        for steering in [Steering::Tilt(default()), Steering::Drag, Steering::Buttons, Steering::Stick] {
            assert!(Screen::new(steering, Changes::default(), false).editor.shown().len() <= ZONES);
        }
    }
}
