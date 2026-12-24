//! The panel of every menu page that is not drawn by the original's own
//! artwork: PC Settings, Race Options and Driver Assists, the pause menu, the
//! career's text pages, the wreck page and the questions. One widget for all,
//! so scrolling, section headers, sliders, the mouse and the button prompts
//! work the same everywhere (rows 425-428; [settings](../../../docs/SETTINGS.md)).
//!
//! The item types are the original's (docs/OPTIONS_MENUS.md section 2):
//! button, choice, stepped slider, header, greyed item, help line under the
//! list, sliding list.
//!
//! The look (row 424, owner decisions of 23 December 2026: the settings pages
//! and the pause and Options lists, all in one style) follows the original's
//! Race Options screen: its fonts (front_font.rs), capitals, a row of dark
//! bars with the value on the right between two triangles, the chosen row a
//! yellow bar with dark text. The colours are medians of a capture of that
//! screen [M]; the dirt texture on its bars is left out. Prompts and bindings
//! show button pictures (button_art.rs).
//!
//! - Sizes are in 1/720 of the window's height, so a page fits any window
//!   and any display scale.
//! - A list shows [`VISIBLE`] lines and slides to keep the chosen line in
//!   view; the mouse wheel slides it too.
//! - Mouse and touch: pointing chooses a line, a left click (a tap) uses it,
//!   the arrows step a value, a slider follows the pointer, a click on a
//!   prompt presses its button, and a right click goes back.
use crate::bindings::Bound;
use crate::button_art::{self, ButtonArt, Family, Pic};
use crate::input::{Actions, MenuDevice, Source};
use crate::pause_menu::{Labels, Nav};
use crate::text_layers::TextLayer;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::ui::{FocusPolicy, RelativeCursorPosition};
use bevy::window::PrimaryWindow;

/// Lines a page shows at once.
pub const VISIBLE: usize = 12;
/// Prompts a page can have.
const PROMPTS: usize = 5;
/// Pictures a line and a prompt can have.
const LINE_PICS: usize = 6;
const PROMPT_PICS: usize = 2;

/// Whose panel: in a race all three exist, one over the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// PC Settings, Race Options, Driver Assists.
    Front,
    Pause,
    /// The career's text pages, Race Day's questions, the wreck page and the
    /// questions after a race.
    Page,
}

/// What a line is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A section header; the cursor skips it.
    Header,
    Button,
    /// Left and right step the value.
    Choice,
    /// A choice on a range, 0..1 of the track.
    Slider(f32),
    /// Text only.
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    /// Buttons and keys to show in place of `value`, which names them.
    pub marks: Vec<Bound>,
    /// When a change takes effect, if not at once ("next race").
    pub note: &'static str,
    pub kind: Kind,
    pub enabled: bool,
    pub selected: bool,
    /// The cursor can stand here.
    pub selectable: bool,
}

impl Line {
    pub fn header(label: &str) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            marks: Vec::new(),
            note: "",
            kind: Kind::Header,
            enabled: true,
            selected: false,
            selectable: false,
        }
    }

    pub fn button(label: impl Into<String>, selected: bool) -> Self {
        Self { label: label.into(), kind: Kind::Button, selected, selectable: true, ..Self::header("") }
    }
}

/// A button of the prompt bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Change,
    Select,
    Back,
    Button3,
    Button4,
}

impl Key {
    /// The button's name on the device used last (row 426).
    pub fn name(self, device: MenuDevice) -> &'static str {
        use MenuDevice::*;
        match (self, device) {
            (Key::Change, Keyboard) => "Left/Right",
            (Key::Change, Gamepad) => "D-pad",
            (Key::Change, Mouse) => "Click",
            (Key::Change, Touch) => "< >",
            (Key::Select, Keyboard) => "Enter",
            (Key::Select, Gamepad) => "A",
            (Key::Select, Mouse) => "Click",
            (Key::Select, Touch) => "OK",
            (Key::Back, Keyboard) => "Esc",
            (Key::Back, Gamepad) => "B",
            (Key::Back, Mouse) => "Right click",
            (Key::Back, Touch) => "BACK",
            (Key::Button3, Keyboard) => "Ctrl",
            (Key::Button3, Gamepad) => "X",
            (Key::Button4, Keyboard) => "Shift",
            (Key::Button4, Gamepad) => "Y",
            // The prompt itself is the button.
            (Key::Button3 | Key::Button4, Mouse | Touch) => "",
        }
    }
}

impl Key {
    /// What the prompt shows a picture of; nothing for the mouse and touch.
    fn marks(self, device: MenuDevice) -> Vec<Bound> {
        use GamepadButton as B;
        use KeyCode as K;
        let keys: &[K] = match self {
            Key::Change => &[K::ArrowLeft, K::ArrowRight],
            Key::Select => &[K::Enter],
            Key::Back => &[K::Escape],
            Key::Button3 => &[K::ControlLeft],
            Key::Button4 => &[K::ShiftLeft],
        };
        let buttons: &[B] = match self {
            Key::Change => &[B::DPadLeft, B::DPadRight],
            Key::Select => &[B::South],
            Key::Back => &[B::East],
            Key::Button3 => &[B::West],
            Key::Button4 => &[B::North],
        };
        match device {
            MenuDevice::Keyboard => keys.iter().map(|k| Bound::button(Source::Key(*k))).collect(),
            MenuDevice::Gamepad => buttons.iter().map(|b| Bound::button(Source::PadButton(*b))).collect(),
            MenuDevice::Mouse | MenuDevice::Touch => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub key: Key,
    pub text: String,
}

impl Prompt {
    pub fn new(key: Key, text: impl Into<String>) -> Self {
        Self { key, text: text.into() }
    }

    pub fn shown(&self, device: MenuDevice) -> String {
        match self.key.name(device) {
            "" => format!("[{}]", self.text),
            name => format!("{name}: {}", self.text),
        }
    }
}

/// Everything a panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: String,
    /// A popup's question, under the title.
    pub question: String,
    /// What a page tells, above its list.
    pub body: String,
    /// The chosen line's help, under the list.
    pub help: String,
    pub lines: Vec<Line>,
    pub prompts: Vec<Prompt>,
    /// A settings page: the wide panel with room kept for the help text.
    pub wide: bool,
    /// Keeps no room for a help text the chosen line does not have.
    pub snug: bool,
    /// At the top of the screen and compact, without the veil over the rest:
    /// the page's pictures stand below it.
    pub top: bool,
    /// The strip under the garage's 3D menu: at the bottom of the screen,
    /// without the veil, one text with those words.
    pub foot: bool,
    /// Without the veil and on its own dark ground: the race HUD shows beside
    /// it while its size and margins are set.
    pub beside: bool,
}

impl Page {
    /// A question with its answers as buttons, `chosen` lit.
    pub fn question(
        title: String,
        question: String,
        answers: impl IntoIterator<Item = String>,
        chosen: usize,
        labels: &Labels,
    ) -> Self {
        Self {
            title,
            question,
            lines: answers.into_iter().enumerate().map(|(i, a)| Line::button(a, i == chosen)).collect(),
            prompts: vec![
                Prompt::new(Key::Select, labels.get("default_buttontext_select")),
                Prompt::new(Key::Back, labels.get("default_buttontext_back")),
            ],
            ..Self::default()
        }
    }

    /// The original's `ScreenYesNo`: No above Yes.
    pub fn yes_no(title: String, question: String, chosen: usize, labels: &Labels) -> Self {
        let answers = ["overlay_popup_generic_decline", "overlay_popup_generic_accept"];
        Self::question(title, question, answers.map(|id| labels.get(id).to_owned()), chosen, labels)
    }
}

/// The first line to show so that the chosen one is in view, with its
/// section header when that is the line above.
fn slide(first: usize, lines: &[Line]) -> usize {
    let mut first = first;
    if let Some(at) = lines.iter().position(|l| l.selected) {
        let top = if at > 0 && lines[at - 1].kind == Kind::Header { at - 1 } else { at };
        first = first.min(top);
        if at >= first + VISIBLE {
            first = at + 1 - VISIBLE;
        }
    }
    first.min(lines.len().saturating_sub(VISIBLE))
}

#[derive(Default)]
struct Slot {
    page: Option<Page>,
    device: MenuDevice,
    first: usize,
    /// None: drawn without pictures.
    family: Option<Family>,
    /// `first` the nodes show.
    drawn: Option<usize>,
    /// Wheel travel below one line.
    wheel: f32,
}

/// What each owner's panel shows now.
#[derive(Resource, Default)]
pub struct Panels([Slot; 3]);

#[cfg(test)]
impl Panels {
    pub(crate) fn page(&self, owner: Owner) -> Option<&Page> {
        self.0[owner as usize].page.as_ref()
    }
}

/// What the pointer did to a panel in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointed {
    /// The line pointed at, when the pointer moved or pressed.
    pub line: Option<usize>,
    /// A held slider's place, 0..1.
    pub fraction: Option<f32>,
    pub nav: Nav,
    pub device: Option<MenuDevice>,
}

impl Pointed {
    /// The keys' and pad's `nav` with the pointer's on top; also tells
    /// `actions` which device the player uses.
    pub fn merge(&self, nav: Nav, actions: &mut Actions) -> Nav {
        if let Some(device) = self.device
            && actions.menu_device() != device
        {
            actions.point_menu(device);
        }
        let p = self.nav;
        Nav {
            pause: nav.pause,
            up: nav.up,
            down: nav.down,
            left: nav.left || p.left,
            right: nav.right || p.right,
            select: nav.select || p.select,
            back: nav.back || p.back,
            button3: nav.button3 || p.button3,
            button4: nav.button4 || p.button4,
        }
    }
}

/// A node of a panel; `line` counts from the first visible one.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Piece {
    owner: Owner,
    what: What,
}

/// A row of pictures: of a visible line, or of a prompt.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Line(usize),
    Prompt(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Frame,
    Title,
    Question,
    Body,
    Help,
    Line(usize),
    Label(usize),
    Note(usize),
    Less(usize),
    More(usize),
    Track(usize),
    Rail(usize),
    Fill(usize),
    Triangle(usize),
    /// The room of a line's value; it grows with the value.
    Cell(usize),
    Value(usize),
    Bar,
    Thumb,
    /// Behind the prompts.
    Strip,
    /// A prompt's pictures and its text.
    Prompt(usize),
    PromptText(usize),
    /// A line's pictures.
    Marks(usize),
    Pic(Place, usize),
    /// The letters on a picture.
    Letters(Place, usize),
}

#[derive(Component)]
struct Root(Owner);

/// Reads the mouse or touch over a panel.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Pointer<'w, 's> {
    pieces: Query<'w, 's, (&'static Piece, Ref<'static, Interaction>, Option<&'static RelativeCursorPosition>)>,
    panels: Option<ResMut<'w, Panels>>,
    buttons: Option<Res<'w, ButtonInput<MouseButton>>>,
    wheel: Option<Res<'w, AccumulatedMouseScroll>>,
    touches: Option<Res<'w, Touches>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    last: Local<'s, Option<Vec2>>,
}

impl Pointer<'_, '_> {
    pub fn read(&mut self, owner: Owner) -> Pointed {
        let mut out = Pointed::default();
        let cursor = self.windows.iter().next().and_then(Window::cursor_position);
        // The first position seen is not a movement: a resting mouse must
        // not take the cursor from the keys when a panel opens.
        let moved = cursor.is_some() && self.last.is_some_and(|last| Some(last) != cursor);
        if cursor.is_some() {
            *self.last = cursor;
        }
        let Some(panels) = &mut self.panels else {
            return out;
        };
        let slot = &panels.0[owner as usize];
        let Some(page) = &slot.page else {
            return out;
        };
        let mut used = moved;
        let choose = |line: usize| page.lines.get(line).filter(|l| l.selectable).map(|_| line);
        for (piece, interaction, place) in &self.pieces {
            if piece.owner != owner || *interaction == Interaction::None {
                continue;
            }
            let held = *interaction == Interaction::Pressed;
            let pressed = held && interaction.is_changed();
            used |= pressed;
            let (What::Line(i) | What::Less(i) | What::More(i) | What::Track(i)) = piece.what else {
                if let What::Prompt(i) = piece.what
                    && pressed
                    && let Some(prompt) = page.prompts.get(i)
                {
                    match prompt.key {
                        Key::Change => {}
                        Key::Select => out.nav.select = true,
                        Key::Back => out.nav.back = true,
                        Key::Button3 => out.nav.button3 = true,
                        Key::Button4 => out.nav.button4 = true,
                    }
                }
                continue;
            };
            let i = i + slot.first;
            let Some(line) = page.lines.get(i) else {
                continue;
            };
            if (moved || pressed) && out.fraction.is_none() {
                out.line = choose(i).or(out.line);
            }
            if piece.what == What::Track(i - slot.first) && held && line.enabled {
                if let Some(at) = place.and_then(|p| p.normalized) {
                    out.fraction = Some((at.x + 0.5).clamp(0., 1.));
                    // A drag stays on its line, wherever the pointer goes.
                    out.line = choose(i);
                }
            } else if pressed {
                match piece.what {
                    What::Less(_) => out.nav.left = true,
                    What::More(_) => out.nav.right = true,
                    What::Line(_) if line.kind == Kind::Button => out.nav.select = true,
                    What::Line(_) if line.kind == Kind::Choice => out.nav.right = true,
                    _ => {}
                }
            }
        }
        if self.buttons.as_ref().is_some_and(|b| b.just_pressed(MouseButton::Right)) {
            out.nav.back = true;
            used = true;
        }
        let travel = self.wheel.as_ref().map_or(0., |w| match w.unit {
            MouseScrollUnit::Line => w.delta.y,
            MouseScrollUnit::Pixel => w.delta.y / 30.,
        });
        if travel != 0. {
            used = true;
            let last = page.lines.len().saturating_sub(VISIBLE);
            let slot = &mut panels.0[owner as usize];
            slot.wheel += travel;
            let whole = slot.wheel.trunc();
            slot.wheel -= whole;
            slot.first = (slot.first as f32 - whole).clamp(0., last as f32) as usize;
        }
        if used {
            let touch = self.touches.as_ref().is_some_and(|t| t.iter().next().is_some());
            out.device = Some(if touch { MenuDevice::Touch } else { MenuDevice::Mouse });
        }
        out
    }
}

/// `x` in 1/720 of the window's height.
pub(crate) fn u(x: f32) -> Val {
    Val::Vh(x / 7.2)
}

fn font(size: f32) -> TextFont {
    TextFont { font_size: FontSize::Vh(size / 7.2), ..default() }
}

/// Colours of the original's Race Options screen, medians of a 1280x1024
/// capture [M]: the text, a bar (75th percentile, the dirt is darker), the
/// chosen bar and its text.
pub(crate) mod colour {
    use bevy::prelude::Color;
    pub const TEXT: Color = Color::srgb(0.67, 0.6, 0.47);
    pub const TITLE: Color = Color::srgb(0.7, 0.62, 0.49);
    pub const BAR: Color = Color::srgba(0.16, 0.137, 0.1, 0.94);
    pub const CHOSEN: Color = Color::srgb(0.97, 0.725, 0.11);
    pub const CHOSEN_TEXT: Color = Color::srgb(0.27, 0.2, 0.035);
    pub const HELP: Color = Color::srgb(1., 0.93, 0.78);
    pub const VEIL: Color = Color::srgba(0., 0., 0., 0.75);
    /// Behind a page beside the race HUD: no HUD text shines through.
    pub const GROUND: Color = Color::srgb(0.03, 0.028, 0.022);
    /// A drawn key cap, near the original's key pictures.
    pub const CAP: Color = Color::srgb(0.25, 0.25, 0.24);
    pub const CAP_EDGE: Color = Color::srgb(0.05, 0.05, 0.05);
    pub const LETTERS: Color = Color::srgb(0.93, 0.93, 0.92);
    /// Letters on a light button.
    pub const DARK_LETTERS: Color = Color::srgb(0.16, 0.16, 0.16);
    pub const PROMPT: Color = Color::srgb(0.6, 0.6, 0.595);
    /// The strip under the picture that holds the prompts.
    pub const STRIP: Color = Color::srgba(0.02, 0.02, 0.012, 0.85);
}

/// A white triangle pointing right, smooth at its edges; the arrows beside a
/// value.
fn triangle() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const N: u32 = 32;
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (x, y) = (x as f32 + 0.5, (y as f32 + 0.5 - N as f32 / 2.).abs());
            // The slanted edges meet at the right side's middle.
            let inside = (N as f32 - x - 2. * y) / 5f32.sqrt() + 0.5;
            data.extend([255, 255, 255, (inside.clamp(0., 1.) * 255.) as u8]);
        }
    }
    Image::new(
        Extent3d { width: N, height: N, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// Spawns `owner`'s panel, hidden, on `camera`.
pub fn spawn(commands: &mut Commands, camera: Entity, owner: Owner, z: i32, arrow: Handle<Image>) {
    let piece = |what| Piece { owner, what };
    let text = |what, size, colour| (piece(what), Text::new(""), font(size), TextColor(colour));
    commands
        .spawn((
            Root(owner),
            match owner {
                Owner::Pause => TextLayer::Pause,
                Owner::Front => TextLayer::Settings,
                Owner::Page => TextLayer::Pages,
            },
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(colour::VEIL),
            Visibility::Hidden,
            GlobalZIndex(z),
            UiTargetCamera(camera),
        ))
        .with_children(|root| {
            root.spawn((
                piece(What::Frame),
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(u(22.)),
                    row_gap: u(5.),
                    width: u(560.),
                    ..default()
                },
            ))
            .with_children(|frame| {
                frame.spawn(text(What::Title, 50., colour::TITLE));
                frame.spawn((text(What::Question, 20., colour::HELP), Node::default()));
                frame.spawn((text(What::Body, 18., colour::HELP), Node::default()));
                frame
                    .spawn(Node { flex_direction: FlexDirection::Row, column_gap: u(6.), ..default() })
                    .with_children(|body| {
                        body.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.,
                            flex_basis: px(0.),
                            ..default()
                        })
                        .with_children(|list| {
                            for i in 0..VISIBLE {
                                spawn_line(list, owner, i, &arrow);
                            }
                        });
                        body.spawn((
                            piece(What::Bar),
                            Node { width: u(5.), height: percent(100.), ..default() },
                            BackgroundColor(Color::srgba(1., 1., 1., 0.08)),
                        ))
                        .with_child((
                            piece(What::Thumb),
                            Node { position_type: PositionType::Absolute, width: percent(100.), ..default() },
                            BackgroundColor(Color::srgba(1., 1., 1., 0.45)),
                        ));
                    });
                frame.spawn((text(What::Help, 18., colour::HELP), Node::default()));
                frame
                    .spawn((
                        piece(What::Strip),
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: u(24.),
                            min_height: u(33.),
                            padding: UiRect::axes(u(10.), u(3.)),
                            ..default()
                        },
                        BackgroundColor(colour::STRIP),
                    ))
                    .with_children(|bar| {
                        for i in 0..PROMPTS {
                            bar.spawn((
                                piece(What::Prompt(i)),
                                Interaction::default(),
                                Node { align_items: AlignItems::Center, ..default() },
                            ))
                            .with_children(|prompt| {
                                spawn_pics(prompt, owner, Place::Prompt(i), PROMPT_PICS);
                                prompt.spawn((text(What::PromptText(i), 19., colour::PROMPT), Node::default()));
                            });
                        }
                    });
            });
        });
}

/// The pictures of `place`, each with room for letters on it.
fn spawn_pics(parent: &mut ChildSpawnerCommands, owner: Owner, place: Place, count: usize) {
    for i in 0..count {
        parent
            .spawn((
                Piece { owner, what: What::Pic(place, i) },
                ImageNode::default(),
                Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
                BackgroundColor(Color::NONE),
                BorderColor::all(colour::CAP_EDGE),
            ))
            .with_child((
                Piece { owner, what: What::Letters(place, i) },
                Text::new(""),
                font(16.),
                TextColor(colour::LETTERS),
                Node::default(),
            ));
    }
}

fn spawn_line(list: &mut ChildSpawnerCommands, owner: Owner, i: usize, image: &Handle<Image>) {
    let piece = |what| Piece { owner, what };
    let text = |what, size, colour| (piece(what), Text::new(""), font(size), TextColor(colour));
    // A press on an arrow or a track is not also one on its line.
    let button = |what| (piece(what), Interaction::default(), FocusPolicy::Block);
    let arrow = || Node {
        width: u(26.),
        height: percent(100.),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let arrows = |button: &mut ChildSpawnerCommands, left: bool| {
        button.spawn((
            piece(What::Triangle(i)),
            ImageNode { image: image.clone(), flip_x: left, ..default() },
            Node { width: u(10.), height: u(17.), ..default() },
        ));
    };
    list.spawn((
        button(What::Line(i)),
        Node {
            height: u(33.),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(u(10.)),
            column_gap: u(4.),
            ..default()
        },
        BackgroundColor(Color::NONE),
    ))
    .with_children(|line| {
        line.spawn((
            text(What::Label(i), 23., colour::TEXT),
            TextLayout { linebreak: LineBreak::NoWrap, ..default() },
            Node { flex_grow: 1., ..default() },
        ));
        line.spawn((
            text(What::Note(i), 16., colour::TEXT),
            TextLayout { linebreak: LineBreak::NoWrap, ..default() },
        ));
        line.spawn((button(What::Less(i)), arrow())).with_children(|b| arrows(b, true));
        line.spawn((
            button(What::Track(i)),
            RelativeCursorPosition::default(),
            Node { width: u(130.), height: u(22.), align_items: AlignItems::Center, ..default() },
        ))
        .with_children(|track| {
            track
                .spawn((
                    piece(What::Rail(i)),
                    Node { width: percent(100.), height: u(6.), ..default() },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.16)),
                ))
                .with_child((
                    piece(What::Fill(i)),
                    Node { height: percent(100.), ..default() },
                    BackgroundColor(colour::TEXT),
                ));
        });
        // The least width is the cell's: Bevy takes a text's own as its width,
        // and a longer value would go on in a second row.
        line.spawn((
            piece(What::Cell(i)),
            Node { justify_content: JustifyContent::Center, flex_shrink: 0., ..default() },
        ))
        .with_child((
            text(What::Value(i), 23., colour::TEXT),
            TextLayout { linebreak: LineBreak::NoWrap, ..default() },
            Node::default(),
        ));
        line.spawn((piece(What::Marks(i)), Node { align_items: AlignItems::Center, ..default() }))
            .with_children(|marks| spawn_pics(marks, owner, Place::Line(i), LINE_PICS));
        line.spawn((button(What::More(i)), arrow())).with_children(|b| arrows(b, false));
    });
}

type Texts<'w, 's> =
    Query<'w, 's, (&'static Piece, &'static mut Text, &'static mut TextColor, &'static mut TextFont)>;
type Nodes<'w, 's> =
    Query<
        'w,
        's,
        (
            &'static Piece,
            &'static mut Node,
            Option<&'static mut BackgroundColor>,
            Option<&'static mut ImageNode>,
        ),
        Without<Root>,
    >;

/// The nodes [`Painter::show`] writes.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Painter<'w, 's> {
    panels: ResMut<'w, Panels>,
    roots: Query<'w, 's, (&'static Root, &'static mut Visibility, &'static mut BackgroundColor, &'static mut TextLayer)>,
    texts: Texts<'w, 's>,
    nodes: Nodes<'w, 's>,
    fonts: Option<Res<'w, crate::front_font::FrontFonts>>,
    art: Option<Res<'w, ButtonArt>>,
    touch: Option<Res<'w, crate::touch_controls::Mobile>>,
}

impl Painter<'_, '_> {
    /// Shows `page` on `owner`'s panel, or hides the panel.
    pub fn show(&mut self, owner: Owner, mut page: Option<Page>, device: MenuDevice) {
        // The touch buttons at the screen's edges show their own signs; what
        // is left has no other button than the prompt itself.
        if device == MenuDevice::Touch
            && self.touch.is_some()
            && let Some(page) = &mut page
        {
            page.prompts.retain(|p| matches!(p.key, Key::Button3 | Key::Button4));
        }
        let want = if page.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        let mut spawned = false;
        let foot = page.as_ref().is_some_and(|p| p.foot);
        let veil = if foot || page.as_ref().is_some_and(|p| p.top || p.beside) { Color::NONE } else { colour::VEIL };
        for (root, mut visibility, mut background, mut layer) in &mut self.roots {
            if root.0 == owner {
                spawned = true;
                visibility.set_if_neq(want);
                background.set_if_neq(BackgroundColor(veil));
                if owner == Owner::Page {
                    layer.set_if_neq(if foot { TextLayer::Menu } else { TextLayer::Pages });
                }
            }
        }
        // A page kept now would count as drawn once the nodes exist.
        if !spawned {
            return;
        }
        let slot = &mut self.panels.0[owner as usize];
        let Some(page) = page else {
            if slot.page.is_some() {
                *slot = Slot::default();
            }
            return;
        };
        let same = slot.page.as_ref() == Some(&page);
        let family = self.art.as_ref().map(|a| a.family);
        if same && slot.device == device && slot.family == family && slot.drawn == Some(slot.first) {
            return;
        }
        let chosen = |p: &Page| p.lines.iter().position(|l| l.selected);
        match &slot.page {
            Some(old) if old.title == page.title => {
                // The wheel may have slid the chosen line out of view.
                if chosen(old) != chosen(&page) {
                    slot.first = slide(slot.first, &page.lines);
                }
            }
            _ => slot.first = slide(0, &page.lines),
        }
        slot.first = slot.first.min(page.lines.len().saturating_sub(VISIBLE));
        slot.drawn = Some(slot.first);
        slot.device = device;
        slot.family = family;
        let first = slot.first;
        slot.page = Some(page);
        let page = slot.page.as_ref().unwrap();
        let line = |i: usize| page.lines.get(first + i);
        let fonts = self.fonts.as_deref();
        let art = self.art.as_deref();
        // Each place's pictures, and whether one starts another binding.
        let row = |marks: &[Bound], most: usize| -> Vec<(Pic, bool)> {
            let mut row = Vec::new();
            let Some(family) = family else {
                return row;
            };
            // One D-pad for left and right.
            if marks == Key::Change.marks(MenuDevice::Gamepad) {
                return vec![(Pic::Art("dpad_sides", ""), true)];
            }
            for mark in marks {
                let pics = button_art::pictures(mark, family);
                if row.len() + pics.len() > most {
                    break;
                }
                row.extend(pics.into_iter().enumerate().map(|(i, pic)| (pic, i == 0)));
            }
            row
        };
        let lines: Vec<_> = (0..VISIBLE).map(|i| line(i).map_or(Vec::new(), |l| row(&l.marks, LINE_PICS))).collect();
        let prompts: Vec<_> =
            (0..PROMPTS).map(|i| page.prompts.get(i).map_or(Vec::new(), |p| row(&p.key.marks(device), PROMPT_PICS))).collect();
        let pic = |place: Place, i: usize| match place {
            Place::Line(at) => lines[at].get(i),
            Place::Prompt(at) => prompts[at].get(i),
        };
        for (piece, mut text, mut colour, mut font) in &mut self.texts {
            if piece.owner != owner {
                continue;
            }
            let (new, tint, size) = match piece.what {
                What::Title => (page.title.clone(), colour::TITLE, 50.),
                What::Question => (page.question.clone(), colour::HELP, 20.),
                What::Body => (page.body.clone(), colour::HELP, 18.),
                What::Help => (page.help.clone(), colour::HELP, 18.),
                What::PromptText(i) => {
                    let shown = page.prompts.get(i).map(|p| if prompts[i].is_empty() { p.shown(device) } else { p.text.clone() });
                    (shown.unwrap_or_default(), colour::PROMPT, 19.)
                }
                What::Label(i) => {
                    let Some(l) = line(i) else { continue };
                    (l.label.clone(), tint_of(l), if l.kind == Kind::Header { 17. } else { fit(l, page.wide) })
                }
                What::Value(i) => {
                    let Some(l) = line(i) else { continue };
                    (l.value.clone(), tint_of(l), fit(l, page.wide))
                }
                What::Note(i) => {
                    let Some(l) = line(i) else { continue };
                    (l.note.to_owned(), tint_of(l).with_alpha(0.75), 16.)
                }
                What::Letters(place, i) => match pic(place, i) {
                    Some((Pic::Art(name, letters), _)) => {
                        let written = art.and_then(|a| a.get(name)).is_some_and(|(_, letters)| letters);
                        let light = ["lb", "rb", "lt", "rt", "ps_plate", "ps_trigger"].contains(name);
                        let tint = if light { colour::DARK_LETTERS } else { colour::LETTERS };
                        let size = if letters.len() == 1 { 17. } else { 14. };
                        (if written { (*letters).to_owned() } else { String::new() }, tint, size)
                    }
                    Some((Pic::Cap(name), _)) => (name.clone(), colour::LETTERS, 17.),
                    Some((Pic::Word(word), _)) => {
                        let tint = match place {
                            Place::Line(at) => line(at).map_or(colour::TEXT, tint_of),
                            Place::Prompt(_) => colour::PROMPT,
                        };
                        ((*word).to_owned(), tint, 17.)
                    }
                    None => continue,
                },
                _ => continue,
            };
            // Titles and headers in the wide face, the rest in the condensed
            // one. Capitals, as the original sets them, but for sentences.
            let sentence = matches!(piece.what, What::Help | What::Question);
            let new = if fonts.is_some() && !sentence { new.to_uppercase() } else { new };
            let wide = match piece.what {
                What::Title => true,
                What::Label(i) => line(i).is_some_and(|l| l.kind == Kind::Header),
                _ => false,
            };
            let face = fonts.map(|f| if wide { &f.title } else { &f.text }).filter(|f| f.covers(&new));
            let source = face.map_or_else(FontSource::default, |f| FontSource::Handle(f.font.clone()));
            let size = FontSize::Vh(size / 7.2);
            if text.0 != new {
                text.0 = new;
            }
            colour.set_if_neq(TextColor(tint));
            if font.font != source || font.font_size != size {
                font.font = source;
                font.font_size = size;
            }
        }
        let total = page.lines.len();
        for (piece, mut node, background, image) in &mut self.nodes {
            if piece.owner != owner {
                continue;
            }
            let mut next = node.clone();
            let chosen_line = |i: usize| line(i).is_some_and(|l| l.selected);
            let tint = match piece.what {
                What::Line(i) => Some(match line(i) {
                    Some(l) if l.selected => colour::CHOSEN.with_alpha(if l.enabled { 1. } else { 0.55 }),
                    Some(l) if l.kind == Kind::Header => Color::NONE,
                    _ => colour::BAR,
                }),
                What::Frame => Some(if page.beside {
                    colour::GROUND
                } else if page.top || page.foot {
                    colour::VEIL
                } else {
                    Color::NONE
                }),
                What::Fill(i) => Some(if chosen_line(i) { colour::CHOSEN_TEXT } else { colour::TEXT }),
                What::Rail(i) if chosen_line(i) => Some(colour::CHOSEN_TEXT.with_alpha(0.3)),
                What::Rail(_) => Some(Color::srgba(1., 1., 1., 0.16)),
                What::Pic(place, i) => Some(match pic(place, i) {
                    Some((Pic::Cap(_), _)) => colour::CAP,
                    _ => Color::NONE,
                }),
                _ => None,
            };
            if let (Some(mut background), Some(tint)) = (background, tint) {
                background.set_if_neq(BackgroundColor(tint));
            }
            let drawn = match piece.what {
                What::Triangle(i) => Some((None, line(i).map_or(colour::TEXT, tint_of))),
                What::Pic(place, i) => Some(match pic(place, i) {
                    Some((Pic::Art(name, _), _)) => (art.and_then(|a| a.get(name)).map(|(image, _)| image), Color::WHITE),
                    _ => (None, Color::NONE),
                }),
                _ => None,
            };
            if let (Some(mut image), Some((handle, colour))) = (image, drawn) {
                if image.color != colour {
                    image.color = colour;
                }
                if let Some(handle) = handle
                    && image.image != handle
                {
                    image.image = handle;
                }
            }
            let shown = match piece.what {
                What::Frame => {
                    next.width = u(if page.wide { 800. } else { 560. });
                    // Below the letterbox bar.
                    let bar = Val::Vh(100. * crate::transition::bar_shares(0.).0);
                    next.align_self = match (page.top, page.foot) {
                        (true, _) => AlignSelf::FlexStart,
                        (_, true) => AlignSelf::FlexEnd,
                        _ => AlignSelf::Auto,
                    };
                    next.margin.top = if page.top { bar } else { px(0.) };
                    let compact = page.top || page.foot;
                    next.padding = UiRect::axes(u(22.), u(if compact { 6. } else { 22. }));
                    next.row_gap = u(if compact { 2. } else { 5. });
                    true
                }
                What::Strip => !page.prompts.is_empty(),
                What::Rail(_) | What::Triangle(_) => true,
                What::Question => !page.question.is_empty(),
                What::Body => !page.body.is_empty(),
                What::Help => {
                    let room = page.wide && !page.snug;
                    // Not 0, which Bevy takes as the text's height.
                    next.min_height = if room { u(80.) } else { Val::Auto };
                    room || !page.help.is_empty()
                }
                What::Prompt(i) => i < page.prompts.len(),
                What::PromptText(i) => {
                    next.margin.left = u(if prompts[i].is_empty() { 0. } else { 6. });
                    true
                }
                What::Marks(i) => !lines[i].is_empty(),
                What::Pic(place, i) => match pic(place, i) {
                    Some((pic, first)) => {
                        let side = u(27.);
                        let cap = matches!(pic, Pic::Cap(_));
                        next.height = side;
                        next.width = if matches!(pic, Pic::Art(..)) { side } else { Val::Auto };
                        next.min_width = if cap { side } else { Val::Auto };
                        next.padding = UiRect::horizontal(u(if cap { 6. } else { 0. }));
                        next.border = UiRect::all(u(if cap { 1.5 } else { 0. }));
                        next.border_radius = BorderRadius::all(u(if cap { 5. } else { 0. }));
                        let apart = if matches!(place, Place::Line(_)) { 12. } else { 2. };
                        next.margin.left = u(if i == 0 { 0. } else if *first { apart } else { 3. });
                        true
                    }
                    None => false,
                },
                What::Letters(place, i) => match pic(place, i) {
                    Some((Pic::Art(name, letters), _)) => {
                        !letters.is_empty() && art.and_then(|a| a.get(name)).is_some_and(|(_, letters)| letters)
                    }
                    found => found.is_some(),
                },
                What::Line(i) => {
                    // The bars stand apart; the chosen one is a little wider.
                    let out = if chosen_line(i) { -5. } else { 0. };
                    next.height = u(31.);
                    next.margin = UiRect { left: u(out), right: u(out), bottom: u(2.), top: px(0.) };
                    next.padding = UiRect::horizontal(u(10. - out));
                    line(i).is_some()
                }
                What::Note(i) => line(i).is_some_and(|l| !l.note.is_empty()),
                What::Less(i) | What::More(i) => {
                    line(i).is_some_and(|l| l.enabled && matches!(l.kind, Kind::Choice | Kind::Slider(_)))
                }
                What::Track(i) => line(i).is_some_and(|l| matches!(l.kind, Kind::Slider(_))),
                What::Fill(i) => match line(i).map(|l| l.kind) {
                    Some(Kind::Slider(at)) => {
                        next.width = percent(at.clamp(0., 1.) * 100.);
                        true
                    }
                    _ => false,
                },
                What::Cell(i) => {
                    next.min_width = line(i).map_or(Val::Auto, |l| u(cell(l.kind)));
                    line(i).is_some_and(|l| !l.value.is_empty()) && lines[i].is_empty()
                }
                What::Value(_) => true,
                What::Bar => total > VISIBLE,
                What::Thumb => {
                    let part = |n: usize| n as f32 * 100. / total.max(1) as f32;
                    next.top = percent(part(first));
                    next.height = percent(part(VISIBLE.min(total)));
                    true
                }
                What::Title => !page.title.is_empty(),
                What::Label(_) => true,
            };
            next.display = if shown { Display::Flex } else { Display::None };
            node.set_if_neq(next);
        }
    }
}

/// The least width of a value's cell.
fn cell(kind: Kind) -> f32 {
    match kind {
        Kind::Slider(_) => 72.,
        Kind::Choice => 206.,
        _ => 0.,
    }
}

/// The room inside a bar, beside a scroll bar.
pub(crate) fn bar(wide: bool) -> f32 {
    if wide { 725. } else { 485. }
}

/// The width that a line's texts, arrows and slider need with the label and
/// the value at `size`; `text` measures a text at a size.
pub(crate) fn needs(line: &Line, size: f32, text: impl Fn(&str, f32) -> f32) -> f32 {
    // The arrows, the slider and the gaps.
    let fixed = match line.kind {
        Kind::Slider(_) => 2. * 26. + 130. + 4. * 4.,
        Kind::Choice => 2. * 26. + 3. * 4.,
        _ => 4.,
    };
    let note = if line.note.is_empty() { 0. } else { text(line.note, 16.) + 4. };
    text(&line.label, size) + text(&line.value, size).max(cell(line.kind)) + fixed + note
}

/// The size of a line's texts: a long line is smaller, for its bar has room
/// for one row of letters.
pub(crate) fn fit(line: &Line, wide: bool) -> f32 {
    // The mean letter of the condensed face.
    let text = |t: &str, size: f32| t.chars().count() as f32 * 0.53 * size;
    (0..18).map(|i| 23. - 0.5 * i as f32).find(|size| needs(line, *size, text) <= bar(wide)).unwrap_or(13.8)
}

/// The colour of a line's texts.
fn tint_of(line: &Line) -> Color {
    match (line.kind, line.enabled, line.selected) {
        (Kind::Header, ..) => colour::TITLE,
        (_, _, true) => colour::CHOSEN_TEXT,
        (_, false, false) => colour::TEXT.with_alpha(0.4),
        (_, true, false) => colour::TEXT,
    }
}

/// Spawns `owner`'s panel once the viewer camera exists.
pub fn install(app: &mut App, owner: Owner) {
    crate::text_layers::install(app);
    app.init_resource::<Panels>();
    app.add_systems(
        Update,
        move |mut commands: Commands,
              camera: Query<Entity, With<crate::ViewerCamera>>,
              borders: Option<Res<crate::transition::Borders>>,
              images: Option<ResMut<Assets<Image>>>,
              mut done: Local<bool>| {
            if !*done && let Some(camera) = camera.iter().next() {
                *done = true;
                let arrow = images.map(|mut images| images.add(triangle())).unwrap_or_default();
                let z = match owner {
                    // A long page needs the height of the letterbox bars too;
                    // the original's button help is on the bottom one.
                    Owner::Front | Owner::Page if borders.is_some() => crate::transition::BARS_Z + 1,
                    Owner::Front => 11,
                    Owner::Pause => 10,
                    Owner::Page => 9,
                };
                spawn(&mut commands, camera, owner, z, arrow);
            }
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    pub(crate) fn line(kind: Kind) -> Line {
        Line {
            label: "Row".into(),
            value: if kind == Kind::Button { String::new() } else { "1".into() },
            marks: Vec::new(),
            note: "",
            kind,
            enabled: true,
            selected: false,
            selectable: kind != Kind::Header,
        }
    }

    fn page(lines: Vec<Line>) -> Page {
        Page {
            title: "Title".into(),
            lines,
            prompts: vec![Prompt::new(Key::Back, "Back"), Prompt::new(Key::Button4, "Reset")],
            wide: true,
            ..default()
        }
    }

    /// The list keeps the chosen line, and its header, in view.
    #[test]
    fn the_list_slides_to_the_chosen_line() {
        let mut lines: Vec<Line> = (0..20).map(|_| line(Kind::Choice)).collect();
        lines[0] = Line::header("First");
        lines[15] = Line::header("Second");
        let mut at = |first: usize, chosen: usize| {
            for (i, l) in lines.iter_mut().enumerate() {
                l.selected = i == chosen;
            }
            slide(first, &lines)
        };
        assert_eq!(at(0, 1), 0);
        assert_eq!(at(0, 11), 0);
        assert_eq!(at(0, 12), 1);
        assert_eq!(at(0, 19), 8);
        assert_eq!(at(8, 9), 8);
        assert_eq!(at(8, 1), 0, "the first row brings its header back");
        assert_eq!(slide(5, &lines[..4]), 0, "a short page does not slide");
    }

    #[test]
    fn prompts_name_the_buttons_of_the_last_device() {
        let back = Prompt::new(Key::Back, "Back");
        assert_eq!(back.shown(MenuDevice::Keyboard), "Esc: Back");
        assert_eq!(back.shown(MenuDevice::Gamepad), "B: Back");
        assert_eq!(back.shown(MenuDevice::Mouse), "Right click: Back");
        assert_eq!(back.shown(MenuDevice::Touch), "BACK: Back");
        let reset = Prompt::new(Key::Button4, "Reset");
        assert_eq!(reset.shown(MenuDevice::Keyboard), "Shift: Reset");
        assert_eq!(reset.shown(MenuDevice::Mouse), "[Reset]");
    }

    #[test]
    fn a_long_row_gets_smaller_letters() {
        let row = |label: &str, value: &str| Line { value: value.into(), ..Line::button(label, false) };
        assert_eq!(fit(&row("Select Car", ""), true), 23.);
        let long = row("Test for BMW Team Deutschland", "Euro Touring Car Series, a long name indeed");
        assert!((13.8..23.).contains(&fit(&long, true)), "{}", fit(&long, true));
        assert!(fit(&long, false) < fit(&long, true));
        let choice = Line { kind: Kind::Choice, ..row("HUD top and bottom margin", "Original (9%)") };
        assert_eq!((fit(&choice, true), needs(&choice, 23., |_, _| 0.)), (23., 270.));
        let slider = Line { kind: Kind::Slider(0.5), ..choice };
        assert_eq!((fit(&slider, true), needs(&slider, 23., |_, _| 0.)), (23., 270.));
        assert!(fit(&slider, false) < 23.);
    }

    #[derive(Resource, Default)]
    struct Got(Pointed);

    fn app(shown: Page) -> App {
        let mut app = App::new();
        app.init_resource::<Panels>()
            .init_resource::<Got>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_systems(Update, |mut pointer: Pointer, mut got: ResMut<Got>| {
                got.0 = pointer.read(Owner::Front);
            })
            .add_systems(PostUpdate, move |mut painter: Painter| {
                painter.show(Owner::Front, Some(shown.clone()), MenuDevice::Keyboard);
            });
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let camera = app.world_mut().spawn_empty().id();
        spawn(&mut app.world_mut().commands(), camera, Owner::Front, 1, Handle::default());
        app.world_mut().flush();
        app.update();
        app
    }

    fn piece(app: &mut App, what: What) -> Entity {
        let mut pieces = app.world_mut().query::<(Entity, &Piece)>();
        pieces.iter(app.world()).find(|(_, p)| p.what == what).unwrap().0
    }

    /// The first page may come before the viewer camera and the panel; the
    /// panel then shows it whole. Values without arrows have their own width.
    #[test]
    fn a_page_from_before_the_panel_is_drawn_when_it_exists() {
        let mut app = App::new();
        app.init_resource::<Panels>().add_systems(Update, |mut painter: Painter| {
            painter.show(Owner::Front, Some(page(vec![line(Kind::Info)])), MenuDevice::Keyboard);
        });
        app.update();
        let camera = app.world_mut().spawn_empty().id();
        spawn(&mut app.world_mut().commands(), camera, Owner::Front, 1, Handle::default());
        app.world_mut().flush();
        app.update();
        let title = piece(&mut app, What::Title);
        assert_eq!(app.world().get::<Text>(title).unwrap().0, "Title");
        let second = piece(&mut app, What::Line(1));
        assert_eq!(app.world().get::<Node>(second).unwrap().display, Display::None);
        let value = piece(&mut app, What::Value(0));
        assert_eq!(app.world().get::<Node>(value).unwrap().min_width, Val::Auto);
        assert_eq!(app.world().get::<TextLayout>(value).unwrap().linebreak, LineBreak::NoWrap);
    }

    /// With pictures a binding and the prompts show them; the words stand in
    /// without, and for the mouse.
    #[test]
    fn pictures_take_the_place_of_words() {
        let mut bound = line(Kind::Button);
        bound.value = "Left Stick Left, D-Pad Left".into();
        bound.marks = vec![
            Bound {
                source: Source::PadAxis(GamepadAxis::LeftStickX),
                kind: grid_formats::action_map::CalibrationType::BiLower,
            },
            Bound::button(Source::PadButton(GamepadButton::DPadLeft)),
        ];
        let mut app = app(page(vec![bound]));
        let display = |app: &mut App, what| {
            let node = piece(app, what);
            app.world().get::<Node>(node).unwrap().display
        };
        let text = |app: &mut App, what| {
            let node = piece(app, what);
            app.world().get::<Text>(node).unwrap().0.clone()
        };
        assert_eq!(display(&mut app, What::Cell(0)), Display::Flex);
        assert_eq!(display(&mut app, What::Marks(0)), Display::None);
        assert_eq!(text(&mut app, What::PromptText(0)), "Esc: Back");
        app.init_resource::<Assets<Image>>();
        button_art::install(&mut app, std::path::Path::new("missing"));
        let again = |mut painter: Painter| {
            let shown = painter.panels.0[0].page.clone();
            painter.show(Owner::Front, shown, MenuDevice::Keyboard);
        };
        app.world_mut().run_system_once(again).unwrap();
        assert_eq!(display(&mut app, What::Cell(0)), Display::None);
        for (i, shown) in [true, true, true, false].into_iter().enumerate() {
            let expected = if shown { Display::Flex } else { Display::None };
            assert_eq!(display(&mut app, What::Pic(Place::Line(0), i)), expected, "{i}");
        }
        assert_eq!(text(&mut app, What::Letters(Place::Line(0), 0)), "LS", "drawn, so its letters are written");
        assert_eq!(text(&mut app, What::PromptText(0)), "Back");
        assert_eq!(text(&mut app, What::Letters(Place::Prompt(0), 0)), "Esc");
        // A PlayStation pad changes the symbols at once.
        app.world_mut().resource_mut::<ButtonArt>().family = Family::PlayStation;
        app.world_mut().run_system_once(again).unwrap();
        assert_eq!(text(&mut app, What::Letters(Place::Line(0), 0)), "L");
    }

    /// Presses a node as bevy's focus system does; what the panel's owner reads.
    fn press(app: &mut App, what: What) -> Pointed {
        let node = piece(app, what);
        *app.world_mut().get_mut::<Interaction>(node).unwrap() = Interaction::Pressed;
        app.update();
        let got = app.world().resource::<Got>().0;
        *app.world_mut().get_mut::<Interaction>(node).unwrap() = Interaction::None;
        app.update();
        got
    }

    /// Row 425: a click chooses and uses a line by its kind, the arrows step,
    /// prompts press their button, right click is Back, a header does nothing.
    #[test]
    fn clicks_choose_and_use_lines() {
        let mut app = app(page(vec![Line::header("H"), line(Kind::Button), line(Kind::Choice)]));
        let got = press(&mut app, What::Line(1));
        assert_eq!((got.line, got.nav), (Some(1), Nav { select: true, ..default() }));
        assert_eq!(got.device, Some(MenuDevice::Mouse));
        let got = press(&mut app, What::Line(2));
        assert_eq!((got.line, got.nav), (Some(2), Nav { right: true, ..default() }));
        let got = press(&mut app, What::Less(2));
        assert_eq!((got.line, got.nav), (Some(2), Nav { left: true, ..default() }));
        let got = press(&mut app, What::Line(0));
        assert_eq!((got.line, got.nav), (None, Nav::default()));
        assert_eq!(press(&mut app, What::Prompt(1)).nav, Nav { button4: true, ..default() });
        assert_eq!(app.world().resource::<Got>().0, Pointed::default(), "nothing without a pointer");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        app.update();
        assert_eq!(app.world().resource::<Got>().0.nav, Nav { back: true, ..default() });
    }

    /// Hovering chooses a line only while the mouse moves, so a resting
    /// mouse leaves the cursor to the keys.
    #[test]
    fn a_moving_mouse_chooses_and_a_resting_one_does_not() {
        let mut app = app(page(vec![line(Kind::Button), line(Kind::Button)]));
        let node = piece(&mut app, What::Line(1));
        *app.world_mut().get_mut::<Interaction>(node).unwrap() = Interaction::Hovered;
        let at = |app: &mut App, x: f64| {
            let mut windows = app.world_mut().query::<&mut Window>();
            let mut window = windows.single_mut(app.world_mut()).unwrap();
            window.set_physical_cursor_position(Some(bevy::math::DVec2::new(x, 50.)));
            app.update();
            app.world().resource::<Got>().0.line
        };
        assert_eq!(at(&mut app, 50.), None, "the first position is not a movement");
        assert_eq!(at(&mut app, 51.), Some(1));
        assert_eq!(at(&mut app, 51.), None);
    }

    /// Row 427: a held slider follows the pointer, also outside its track.
    #[test]
    fn a_held_slider_follows_the_pointer() {
        let mut app = app(page(vec![line(Kind::Slider(0.5)), line(Kind::Button)]));
        let track = piece(&mut app, What::Track(0));
        *app.world_mut().get_mut::<Interaction>(track).unwrap() = Interaction::Pressed;
        for (x, expected) in [(0.25, 0.75), (-0.5, 0.), (0.9, 1.)] {
            app.world_mut().get_mut::<RelativeCursorPosition>(track).unwrap().normalized = Some(Vec2::new(x, 3.));
            app.update();
            let got = app.world().resource::<Got>().0;
            assert_eq!((got.line, got.fraction), (Some(0), Some(expected)));
            assert_eq!(got.nav, Nav::default());
        }
    }

    /// Row 428: the wheel slides a long list; the nodes show the new lines.
    #[test]
    fn the_wheel_slides_a_long_list() {
        let mut lines: Vec<Line> = (0..20).map(|_| line(Kind::Button)).collect();
        for (i, l) in lines.iter_mut().enumerate() {
            l.label = format!("Row {i}");
        }
        let mut app = app(page(lines));
        let label = piece(&mut app, What::Label(0));
        let shown = |app: &App| app.world().get::<Text>(label).unwrap().0.clone();
        assert_eq!(shown(&app), "Row 0");
        for (travel, expected) in [(-1., "Row 1"), (-20., "Row 8"), (3., "Row 5"), (0.4, "Row 5"), (0.7, "Row 4")] {
            app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta.y = travel;
            app.update();
            assert_eq!(shown(&app), expected, "after {travel}");
        }
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta.y = 0.;
        // A click on the first visible line is one on line 4.
        assert_eq!(press(&mut app, What::Line(0)).line, Some(4));
    }
}
