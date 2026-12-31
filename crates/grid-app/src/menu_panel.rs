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
use crate::metal_letters::{Cast, Ground, Letters, Style};
use crate::pause_menu::{Labels, Nav};
use crate::text_layers::TextLayer;
use crate::transition::{BarFit, bar_fit};
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::ui::{FocusPolicy, RelativeCursorPosition};
use bevy::window::PrimaryWindow;

/// The original's menu of metal letters in 1/720 of the window's height,
/// from its nodes under `pause_root`'s camera [D]: em, widest word, room for
/// the heading; the step from one entry to the next is 3 units at scale 4.
/// [M] The letters' sizes are 0.4 to 0.6 % below what the camera gives
/// (102.5 and 55.3), as the ends of the words in the original's picture say.
const HEADING_EM: f32 = 101.9;
const HEADING_ROOM: f32 = 816.;
const HEADING_BOX: f32 = 66.;
const ENTRY_EM: f32 = 55.1;
const ENTRY_ROOM: f32 = 725.;
const ENTRY_PITCH: f32 = 43.7;
/// Twice the way from the window's centre to the words' left end, the gap
/// under the heading and the room under the menu. [M] The places of six rows
/// in the original's pause menu at 2560x1440, matched by their outlines.
const FRAME_METAL: f32 = 772.;
const GAP_METAL: f32 = 8.4;
const UNDER_METAL: f32 = 17.;
/// How much smaller the whole menu is on a window narrower than 14:9: there
/// the original plays the clip `chase_close_back_43`, which puts the menu
/// 69.66 instead of 52.596 units away (0x597430) [D]. The letters' faces are
/// 1.89 before that.
const NARROW_METAL: f32 = (52.596 - 1.89) / (69.66 - 1.89);
/// The original's pages with values, in 1/720 of the window's height [M:
/// Screen Setup, Advanced and Force Feedback at 2560x1440]: a row is four
/// plates (name, arrow, value, arrow), 41 from the next.
const PLATES: f32 = 681.;
const PLATE_ROOM: f32 = 762.;
/// The room of the page at the top of the screen.
const TOP_ROOM: f32 = 516.;
const PLATE_VALUE: f32 = 256.;
/// The chosen row is so much longer at either end.
const PLATE_OUT: f32 = 6.;
/// The least width of the button that carries a slider's value.
const SLIDER_BUTTON: f32 = 57.;
const PLATE_ARROW: f32 = 20.;
const PLATE_GAP: f32 = 4.;
const PLATE_PITCH: f32 = 41.;
/// Where the last row ends on a page of up to four, five, six and seven rows:
/// Force Feedback, Screen Setup, between them, Advanced.
const PLATES_END: [f32; 4] = [419., 475., 481., 487.];
/// The letters on a plate; larger under a finger.
const PLATE_TEXT: f32 = 20.;
const PLATE_TEXT_TOUCH: f32 = 23.;
/// The room for the rows of a long page.
const ROWS_ROOM: f32 = 438.;
/// The room for the help text on a page that has it under its rows.
const HELP_ROOM: f32 = 80.;
/// From the foot of a title's letters to what comes first under it, on every
/// page: a heading, a row or a text. [M] The original's Race Day: 26 pixels at
/// 1080 lines. The letters' sides hang 6 below their foot.
const UNDER_TITLE: f32 = 17.;
/// How far the box of a flat title, for lack of the solid letters, reaches
/// below their foot, in heights of the text.
const TITLE_HANG: f32 = 0.24;
/// Answers of a question beside each other.
const ANSWERS: usize = 4;
/// The way from the window's centre to the button hints in heights of the
/// overlay's whole view; 11.6 % from the left edge at 16:9.
const HINTS_LEFT: f32 = 0.5974;

/// The footnote that says what the marks after the names mean, and its place
/// with the gap over it.
const NOTE_TEXT: f32 = 16.;
const NOTE_ROOM: f32 = 27.;

/// Lines a page shows at once.
pub const VISIBLE: usize = 12;
/// Prompts a page can have.
const PROMPTS: usize = 5;
/// Pictures a line and a prompt can have.
const LINE_PICS: usize = 6;
const PROMPT_PICS: usize = 4;

/// Whose panel: in a race all three exist, one over the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// PC Settings, Race Options, Driver Assists.
    Front,
    Pause,
    /// The career's text pages, Race Day's questions, the wreck page and the
    /// questions after a race.
    Page,
    /// A question of one of the others, in the strip over the button hints;
    /// [`Painter::show`] puts it there.
    Popup,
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

/// When a change of a line's value takes effect (owner, 26 December 2026: a
/// mark after the name and one footnote, not a note on every line).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Applies {
    #[default]
    Now,
    NextRace,
    Restart,
}

impl Applies {
    /// Those with a mark, in the footnote's order.
    pub const LATER: [Applies; 2] = [Applies::NextRace, Applies::Restart];

    /// What stands right after the line's name.
    pub fn mark(self) -> &'static str {
        match self {
            Applies::Now => "",
            Applies::NextRace => "*",
            Applies::Restart => "**",
        }
    }

    /// What the mark means; the message on leaving the settings says the same.
    pub fn sentence(self) -> &'static str {
        match self {
            Applies::Now => "",
            Applies::NextRace => "Applies from the next race",
            Applies::Restart => "Applies when the game is started again",
        }
    }

    /// The message about the changed rows `names`; none without one.
    pub fn told(self, names: &[String]) -> Option<String> {
        const MOST: usize = 4;
        let more = names.len().saturating_sub(MOST);
        let listed = names[..names.len() - more].join(", ");
        let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
        (!names.is_empty()).then(|| format!("{}: {listed}{rest}.", self.sentence()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    /// Buttons and keys to show in place of `value`, which names them.
    pub marks: Vec<Bound>,
    /// When a change takes effect; if not at once, a mark after the name.
    pub applies: Applies,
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
            applies: Applies::Now,
            kind: Kind::Header,
            enabled: true,
            selected: false,
            selectable: false,
        }
    }

    pub fn button(label: impl Into<String>, selected: bool) -> Self {
        Self { label: label.into(), kind: Kind::Button, selected, selectable: true, ..Self::header("") }
    }

    /// The name as it is shown, with its mark.
    fn name(&self) -> String {
        format!("{}{}", self.label, self.applies.mark())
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
    Button6,
    /// Not buttons but gestures: the free look of View Car (AUTHORED).
    Turn,
    Zoom,
}

impl Key {
    /// A gesture's hint is not for pressing.
    fn gesture(self) -> bool {
        matches!(self, Key::Turn | Key::Zoom)
    }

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
            (Key::Button6, Keyboard) => "F1",
            (Key::Button6, Gamepad) => "LB",
            (Key::Turn, Keyboard) => "Arrows",
            (Key::Turn, Gamepad) => "Right stick",
            (Key::Turn, Mouse | Touch) => "Drag",
            (Key::Zoom, Keyboard) => "Page Up/Down",
            (Key::Zoom, Gamepad) => "LT/RT",
            (Key::Zoom, Mouse) => "Wheel",
            (Key::Zoom, Touch) => "Two fingers",
            // The prompt itself is the button.
            (Key::Button3 | Key::Button4 | Key::Button6, Mouse | Touch) => "",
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
            Key::Button6 => &[K::F1],
            Key::Turn => &[K::ArrowLeft, K::ArrowRight, K::ArrowUp, K::ArrowDown],
            Key::Zoom => &[K::PageUp, K::PageDown],
        };
        let buttons: &[B] = match self {
            Key::Change => &[B::DPadLeft, B::DPadRight],
            Key::Select => &[B::South],
            Key::Back => &[B::East],
            Key::Button3 => &[B::West],
            Key::Button4 => &[B::North],
            Key::Button6 => &[B::LeftTrigger],
            Key::Turn => &[],
            Key::Zoom => &[B::LeftTrigger2, B::RightTrigger2],
        };
        match device {
            MenuDevice::Gamepad if self == Key::Turn => vec![Bound {
                source: Source::PadAxis(GamepadAxis::RightStickX),
                kind: grid_formats::action_map::CalibrationType::UniPositive,
            }],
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
    /// A menu whose entries are in metal letters too, without bars behind them
    /// and without the veil: the pause menu, its lists, and every other page
    /// that only offers a choice. Pages with values have the original's bars
    /// (Sound Setup), and so has Race Options.
    pub metal: bool,
    /// A question as the original asks it [M `overlay_popup`]: small, in the
    /// strip over the button hints, its answers beside each other. The page it
    /// came from stays, without a chosen entry.
    pub popup: bool,
    /// The layer whose own art stays under the question (the results).
    pub over: Option<TextLayer>,
    /// Where the page's own buttons end, as a share of the window's height: the
    /// touch prompts, taller than the strip, stay under it.
    pub under: Option<f32>,
}

impl Page {
    /// Only button hints, without a text or a row.
    fn bare(&self) -> bool {
        self.lines.is_empty() && [&self.title, &self.body, &self.help, &self.question].iter().all(|t| t.is_empty())
    }

    /// What the marks of the page's lines mean, in one row; empty without one.
    pub fn footnote(&self) -> String {
        let used = Applies::LATER.into_iter().filter(|a| self.lines.iter().any(|l| l.applies == *a));
        used.map(|a| format!("{} {}", a.mark(), a.sentence())).collect::<Vec<_>>().join("     ")
    }

    /// The room of the footnote with the gap over it.
    fn note_room(&self) -> f32 {
        if self.lines.iter().any(|l| l.applies != Applies::Now) { NOTE_ROOM } else { 0. }
    }

    /// Something to read in the strip of a question, with Continue as its
    /// only answer.
    pub fn message(title: String, text: String, labels: &Labels) -> Self {
        let go = || labels.get("default_buttontext_continue").to_owned();
        Self { prompts: vec![Prompt::new(Key::Select, go())], ..Self::question(title, text, [go()], 0, labels) }
    }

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
            popup: true,
            ..Self::default()
        }
    }

    /// As it stands under a question; a long page would reach into it.
    fn asleep(mut self) -> Option<Self> {
        self.lines.iter_mut().for_each(|line| line.selected = false);
        self.prompts.clear();
        self.help.clear();
        if self.foot {
            // Its rows stand where the question goes.
            self.lines.clear();
            self.title.clear();
        }
        (self.lines.len() <= 6 && self.body.is_empty()).then_some(self)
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
    /// The metal letters were ready.
    metal: bool,
    /// The bars for the window's shape.
    bars: Option<(BarFit, f32)>,
    /// Wheel travel below one line.
    wheel: f32,
}

/// What each owner's panel shows now.
#[derive(Resource, Default)]
pub struct Panels {
    slots: [Slot; 4],
    /// Who asks the question that shows now.
    asks: Option<Owner>,
    /// The question's panel is in the app.
    popup: bool,
}

#[cfg(test)]
impl Panels {
    pub(crate) fn page(&self, owner: Owner) -> Option<&Page> {
        let owner = if self.asks == Some(owner) { Owner::Popup } else { owner };
        self.slots[owner as usize].page.as_ref()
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
            button6: nav.button6 || p.button6,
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
    /// What the marks after the names mean, under the rows.
    Footnote,
    /// The help text in the lower black bar.
    Tip,
    /// The strip of a question, its words, its answers and their row.
    Popup,
    Ask,
    Asked,
    Answer(usize),
    AnswerText(usize),
    Line(usize),
    Label(usize),
    Less(usize),
    More(usize),
    Track(usize),
    /// The free room before and after a slider's button.
    Before(usize),
    After(usize),
    /// The arrow in a cell; true for the left one.
    Triangle(usize, bool),
    /// The plates under a line's name and under its value.
    Name(usize),
    Room(usize),
    /// The room of a line's value; it grows with the value.
    Cell(usize),
    Value(usize),
    Bar,
    Thumb,
    /// The see-through strip at the bottom of the picture, behind the prompts.
    Strip,
    /// The original's black bars and the strip under the upper one.
    TopBar,
    TopStrip,
    BottomBar,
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
        let owner = if panels.asks == Some(owner) { Owner::Popup } else { owner };
        let slot = &panels.slots[owner as usize];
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
            let (What::Line(i) | What::Answer(i) | What::Less(i) | What::More(i) | What::Track(i)) = piece.what else {
                if let What::Prompt(i) = piece.what
                    && pressed
                    && let Some(prompt) = page.prompts.get(i)
                {
                    match prompt.key {
                        Key::Change | Key::Turn | Key::Zoom => {}
                        Key::Select => out.nav.select = true,
                        Key::Back => out.nav.back = true,
                        Key::Button3 => out.nav.button3 = true,
                        Key::Button4 => out.nav.button4 = true,
                        Key::Button6 => out.nav.button6 = true,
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
            if piece.what == What::Track(i - slot.first) && held && line.enabled && matches!(line.kind, Kind::Slider(_)) {
                if let Some(at) = place.and_then(|p| p.normalized) {
                    out.fraction = Some(slid(at.x + 0.5));
                    // A drag stays on its line, wherever the pointer goes.
                    out.line = choose(i);
                }
            } else if pressed {
                match piece.what {
                    What::Less(_) => out.nav.left = true,
                    What::More(_) => out.nav.right = true,
                    What::Line(_) | What::Track(_) | What::Answer(_) if line.kind == Kind::Button => out.nav.select = true,
                    What::Line(_) | What::Track(_) if line.kind == Kind::Choice => out.nav.right = true,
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
            let slot = &mut panels.slots[owner as usize];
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
    /// [M] the original's plates let next to nothing through.
    pub const BAR: Color = Color::srgba(0.11, 0.1, 0.085, 0.985);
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
    /// A question's title and an answer that is not chosen [M].
    pub const ASK: Color = Color::srgb(0.66, 0.655, 0.645);
    pub const ANSWER: Color = Color::srgb(0.25, 0.25, 0.25);
    /// The words of the button hints, of a question, of an answer that is not
    /// chosen, and the plate of the chosen one [M: the original's back buffer
    /// at 1920x1080, nine pages in the garage and in races].
    pub const HINT: Color = Color::srgb(0.44, 0.44, 0.43);
    pub const ASKED: Color = Color::srgb(0.48, 0.47, 0.45);
    pub const ANSWER_TEXT: Color = Color::srgb(0.655, 0.655, 0.65);
    pub const ANSWER_CHOSEN: Color = Color::srgb(0.855, 0.706, 0.14);
    /// The strip under the picture that holds the prompts.
    /// [M] what is behind it keeps 0.24 of its shown brightness.
    pub const STRIP: Color = Color::srgba(0., 0., 0., 0.955);
    /// Over a board with its own texts, which must not show through.
    pub const STRIP_OVER: Color = Color::srgba(0., 0., 0., 0.99);
}

/// A white triangle pointing right, smooth at its edges; the arrows beside a
/// value.
pub(crate) fn triangle() -> Image {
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
    // With a width of their own: a long text was measured once as one word per
    // line, and its page stood 300 units too high.
    let full = || Node { width: percent(100.), ..default() };
    let mut root = commands.spawn((
            Root(owner),
            match owner {
                Owner::Pause => TextLayer::Pause,
                Owner::Front => TextLayer::Settings,
                Owner::Page | Owner::Popup => TextLayer::Pages,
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
        ));
    // The metal letters' picture hangs on every ground; a question has none.
    if owner != Owner::Popup {
        root.insert(Ground);
    }
    root.with_children(|root| {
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
                frame.spawn((
                    text(What::Title, 50., colour::TITLE),
                    TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                    Cast::default(),
                    Node::default(),
                ));
                frame.spawn((text(What::Question, 20., colour::HELP), full()));
                frame.spawn((text(What::Body, 18., colour::HELP), full(), BackgroundColor(Color::NONE)));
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
                // On the race like the help text, so with a ground of its own.
                frame.spawn((
                    text(What::Footnote, NOTE_TEXT, colour::HELP),
                    TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                    full(),
                    BackgroundColor(colour::VEIL),
                ));
                frame.spawn((text(What::Help, 18., colour::HELP), full(), BackgroundColor(Color::NONE)));
            });
            for (what, top, bottom, tint) in [
                (What::TopBar, px(0.), Val::Auto, Color::BLACK),
                (What::TopStrip, Val::Auto, Val::Auto, colour::STRIP),
                (What::BottomBar, Val::Auto, px(0.), Color::BLACK),
            ] {
                root.spawn((
                    piece(what),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.),
                        right: px(0.),
                        top,
                        bottom,
                        ..default()
                    },
                    BackgroundColor(tint),
                ));
            }
            // The help text of a page, as the original has it.
            root.spawn((
                text(What::Tip, 20., colour::PROMPT),
                Node { position_type: PositionType::Absolute, right: percent(4.), ..default() },
            ));
            root.spawn((
                piece(What::Popup),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    right: px(0.),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                BackgroundColor(colour::STRIP),
            ))
            .with_children(|strip| {
                strip.spawn((
                    text(What::Ask, 28., colour::ASK),
                    TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                    Node::default(),
                ));
                strip.spawn((text(What::Asked, 20., colour::ASKED), full()));
                strip
                    .spawn(Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, ..default() })
                    .with_children(|row| {
                        for i in 0..ANSWERS {
                            row.spawn((
                                piece(What::Answer(i)),
                                Interaction::default(),
                                Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
                                BackgroundColor(Color::NONE),
                            ))
                            .with_child((
                                text(What::AnswerText(i), 20., colour::ANSWER_TEXT),
                                TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                                Node::default(),
                            ));
                        }
                    });
            });
            root.spawn((
                piece(What::Strip),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    right: px(0.),
                    align_items: AlignItems::Center,
                    // [M] The gaps and the size of the key pictures: 14, 7.5
                    // and 29 pixels at 1920x1080.
                    column_gap: u(9.3),
                    padding: UiRect::left(percent(11.6)),
                    ..default()
                },
                BackgroundColor(colour::STRIP),
            ))
            .with_children(|bar| {
                for i in 0..PROMPTS {
                    bar.spawn((
                        piece(What::Prompt(i)),
                        Interaction::default(),
                        Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
                        BackgroundColor(Color::NONE),
                    ))
                    .with_children(|prompt| {
                        spawn_pics(prompt, owner, Place::Prompt(i), PROMPT_PICS);
                        prompt.spawn((text(What::PromptText(i), 20., colour::HINT), Node::default()));
                    });
                }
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
    let plate = |what| (piece(what), Node { height: percent(100.), align_items: AlignItems::Center, ..default() }, BackgroundColor(Color::NONE));
    let arrow = || {
        let node = Node {
            height: percent(100.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        };
        (node, BackgroundColor(Color::NONE))
    };
    let arrows = |button: &mut ChildSpawnerCommands, left: bool| {
        button.spawn((piece(What::Triangle(i, left)), ImageNode { image: image.clone(), flip_x: left, ..default() }, Node::default()));
    };
    list.spawn((button(What::Line(i)), Node { align_items: AlignItems::Center, ..default() }, BackgroundColor(Color::NONE)))
        .with_children(|line| {
            line.spawn(plate(What::Name(i))).with_children(|name| {
                name.spawn((
                    text(What::Label(i), PLATE_TEXT, colour::TEXT),
                    Cast::default(),
                    TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                    Node { flex_grow: 1., ..default() },
                ));
            });
            line.spawn((button(What::Less(i)), arrow())).with_children(|b| arrows(b, true));
            line.spawn(plate(What::Room(i))).with_children(|room| {
                // A slider is a button with the value on it, which goes along
                // the whole plate between two spacers [M]; other values stand
                // at the plate's left.
                room.spawn((
                    button(What::Track(i)),
                    RelativeCursorPosition::default(),
                    Node { height: percent(100.), flex_grow: 1., align_items: AlignItems::Center, ..default() },
                ))
                .with_children(|track| {
                    track.spawn((piece(What::Before(i)), Node { flex_basis: px(0.), ..default() }));
                    // The least width is the cell's: Bevy takes a text's own as
                    // its width, and a longer value would go on in a second row.
                    track
                        .spawn((
                            piece(What::Cell(i)),
                            Node { flex_shrink: 0., align_items: AlignItems::Center, ..default() },
                            BackgroundColor(Color::NONE),
                            BorderColor::all(Color::BLACK.with_alpha(0.35)),
                        ))
                        .with_child((
                            text(What::Value(i), PLATE_TEXT, colour::TEXT),
                            TextLayout { linebreak: LineBreak::NoWrap, ..default() },
                            Node::default(),
                        ));
                    track.spawn((piece(What::After(i)), Node { flex_basis: px(0.), ..default() }));
                });
                room.spawn((piece(What::Marks(i)), Node { align_items: AlignItems::Center, ..default() }))
                    .with_children(|marks| spawn_pics(marks, owner, Place::Line(i), LINE_PICS));
            });
            line.spawn((button(What::More(i)), arrow())).with_children(|b| arrows(b, false));
        });
}

type Texts<'w, 's> =
    Query<'w, 's, (&'static Piece, &'static mut Text, &'static mut TextColor, &'static mut TextFont, Option<&'static mut Cast>)>;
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
    letters: Option<Res<'w, Letters>>,
    touch: Option<Res<'w, crate::touch_controls::Mobile>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

impl Painter<'_, '_> {
    /// Shows `page` on `owner`'s panel, or hides the panel.
    /// Shows `owner`'s page. A question goes into the strip over the button
    /// hints, and the page before it stays.
    pub fn show(&mut self, owner: Owner, page: Option<Page>, device: MenuDevice) {
        let Some(question) = page.as_ref().filter(|p| p.popup) else {
            if self.panels.asks == Some(owner) {
                self.panels.asks = None;
                self.draw(Owner::Popup, None, device);
            }
            self.draw(owner, page, device);
            return;
        };
        let question = question.clone();
        let under = self.panels.slots[owner as usize].page.clone().and_then(Page::asleep);
        self.panels.asks = Some(owner);
        self.draw(owner, under, device);
        // One text with the page or the art under it (text_layers.rs).
        let layer = question.over.or_else(|| self.roots.iter().find(|r| r.0.0 == owner).map(|r| *r.3));
        if let Some(mut own) = self.roots.iter_mut().find(|r| r.0.0 == Owner::Popup) {
            own.3.set_if_neq(layer.unwrap_or(TextLayer::Pages));
        }
        self.draw(Owner::Popup, Some(question), device);
    }

    fn draw(&mut self, owner: Owner, mut page: Option<Page>, device: MenuDevice) {
        // The touch buttons at the screen's edges show their own signs; what
        // is left has no other button than the prompt itself.
        let touch = device == MenuDevice::Touch && self.touch.is_some();
        if touch && let Some(page) = &mut page {
            page.prompts.retain(|p| p.key.gesture() || matches!(p.key, Key::Button3 | Key::Button4 | Key::Button6));
        }
        let want = if page.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        let mut spawned = false;
        let foot = page.as_ref().is_some_and(|p| p.foot);
        let over = page.as_ref().and_then(|p| p.over);
        // Only words without a plate under them need the veil; the original has
        // none over the race or the garage.
        let veil = if page.as_ref().is_some_and(|p| (!p.body.is_empty() || !p.question.is_empty() && !p.popup) && !foot && !p.top && !p.beside) { colour::VEIL } else { Color::NONE };
        for (root, mut visibility, mut background, mut layer) in &mut self.roots {
            if root.0 == owner {
                spawned = true;
                visibility.set_if_neq(want);
                background.set_if_neq(BackgroundColor(veil));
                if owner == Owner::Page {
                    layer.set_if_neq(over.unwrap_or(if foot { TextLayer::Menu } else { TextLayer::Pages }));
                }
            }
        }
        // A page kept now would count as drawn once the nodes exist.
        if !spawned {
            return;
        }
        // The question over this page brings the lower bar and strip.
        let asked = self.panels.asks == Some(owner);
        let asker_shows = self.panels.asks.is_some_and(|asks| self.panels.slots[asks as usize].page.is_some());
        let slot = &mut self.panels.slots[owner as usize];
        let Some(page) = page else {
            if slot.page.is_some() {
                *slot = Slot::default();
            }
            return;
        };
        let under = owner == Owner::Popup && asker_shows;
        let same = slot.page.as_ref() == Some(&page);
        let family = self.art.as_ref().map(|a| a.family);
        let ready = self.letters.is_some();
        let aspect = self.windows.iter().next().map_or(16. / 9., |w| w.width() / w.height().max(1.));
        let bars = bar_fit(aspect);
        let small = if page.top || page.foot || page.beside { 1. } else { metal_scale(aspect) };
        // The overlay's own scale: the hints, a question, the help text.
        let overlay = overlay_scale(aspect);
        let touch_text = if touch { PLATE_TEXT_TOUCH } else { PLATE_TEXT };
        let tip = !touch && !page.popup && !page.top && !page.foot && !page.beside && page.body.is_empty() && bars.bottom * 720. > 40.;
        // A page that stands in the middle keeps clear of the upper strip.
        let head = if tip || !page.body.is_empty() || page.popup || page.top || page.foot || page.beside || page.metal { 0. } else { bars.top + bars.strip };
        // With its help text on the page, the rows share what is left between
        // the upper strip and the prompts, which are tall under a finger.
        let note = page.note_room();
        let rows_room = if tip || !page.body.is_empty() {
            ROWS_ROOM - note
        } else {
            let below = bars.bottom + if touch { bars.strip.max(0.14) } else { bars.strip };
            // The footnote takes its room from the rows; under a finger, whose
            // rows have none to spare, from the help text.
            let help = match page.help.is_empty() && (!page.wide || page.snug) {
                true => note,
                false => HELP_ROOM + 5. + if touch { 0. } else { note },
            };
            // Air over a tall page's metal title, which would touch the strip.
            let air = if touch { 20. } else { 24. };
            (720. * (1. - head.max(bars.top) - below) / small - HEADING_BOX - UNDER_TITLE + 5. - air - help).min(ROWS_ROOM)
        };
        // The garage's notices, help texts and rows without a place there
        // stand in the lower black bar, as the original's help texts do.
        let height = page.lines.len() as f32 * PLATE_PITCH + [&page.body, &page.help].iter().filter(|t| !t.is_empty()).count() as f32 * 26.;
        let low = page.foot && !page.bare() && !touch && height * overlay <= bars.bottom * 720.;
        if same && slot.bars == Some((bars, aspect)) && slot.metal == ready && slot.device == device && slot.family == family && slot.drawn == Some(slot.first) {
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
        slot.metal = ready;
        slot.bars = Some((bars, aspect));
        slot.family = family;
        let first = slot.first;
        slot.page = Some(page);
        let page = slot.page.as_ref().unwrap();
        let line = |i: usize| page.lines.get(first + i);
        let letters = self.letters.as_deref();
        // Every page has the original's heading (owner, 25 December 2026).
        let heading = letters;
        let entries = page.metal && letters.is_some_and(|l| page.lines.iter().all(|line| l.cover(Style::Entry, &line.label)));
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
        let hints = if touch {
            1.
        } else {
            let long = page.prompts.iter().zip(&prompts).map(|(p, pics)| {
                let letters = if pics.is_empty() { p.shown(device) } else { p.text.clone() }.chars().count();
                // The widest letter of the faces in use, the engine's own among them.
                letters as f32 * 0.6 * 20. + pics.len() as f32 * 25. + 12.
            });
            hint_scale(long.sum(), aspect)
        };
        let pic = |place: Place, i: usize| match place {
            Place::Line(at) => lines[at].get(i),
            Place::Prompt(at) => prompts[at].get(i),
        };
        // Large enough for a finger, on a ground of its own.
        let button = |i: usize| touch && page.prompts.get(i).is_some_and(|p| !p.key.gesture());
        // The key pictures shrink with the hints they belong to.
        let at = |place: Place| if matches!(place, Place::Prompt(_)) { hints } else { 1. };
        for (piece, mut text, mut colour, mut font, cast) in &mut self.texts {
            if piece.owner != owner {
                continue;
            }
            let (new, tint, size) = match piece.what {
                What::Title => (page.title.clone(), colour::TITLE, title_size(&page.title) * small),
                What::Question => (page.question.clone(), colour::HELP, 20. * small),
                What::Body if low => (page.body.clone(), colour::PROMPT, 20. * overlay),
                What::Body => (page.body.clone(), colour::HELP, 18. * small),
                What::Tip => (page.help.clone(), colour::PROMPT, tip_size(&page.help, aspect) * overlay),
                What::Ask => (page.title.clone(), colour::ASK, 28. * overlay),
                What::Asked => (page.question.clone(), colour::ASKED, 20. * overlay),
                What::AnswerText(i) => {
                    let Some(l) = page.lines.get(i).filter(|_| page.popup) else { continue };
                    let tint = if l.selected { colour::CHOSEN_TEXT } else { colour::ANSWER_TEXT };
                    (l.label.clone(), tint, if touch { 26. } else { 20. * overlay })
                }
                What::Help if low => (page.help.clone(), colour::PROMPT, 20. * overlay),
                What::Help => (page.help.clone(), colour::HELP, 18. * small),
                What::Footnote => (page.footnote(), colour::HELP, NOTE_TEXT * small),
                What::PromptText(i) => {
                    let shown = page.prompts.get(i).map(|p| if prompts[i].is_empty() { p.shown(device) } else { p.text.clone() });
                    (shown.unwrap_or_default(), colour::HINT, 20. * hints)
                }
                What::Label(i) => {
                    let Some(l) = line(i) else { continue };
                    (l.name(), tint_of(l), small * if l.kind == Kind::Header { 17. } else { fit(l, touch_text) })
                }
                What::Value(i) => {
                    let Some(l) = line(i) else { continue };
                    (l.value.clone(), tint_of(l), small * fit(l, touch_text))
                }
                What::Letters(place, i) => match pic(place, i) {
                    Some((Pic::Art(name, letters), _)) => {
                        let written = art.and_then(|a| a.get(name)).is_some_and(|(_, letters)| letters);
                        let light = ["lb", "rb", "lt", "rt", "ps_plate", "ps_trigger"].contains(name);
                        let tint = if light { colour::DARK_LETTERS } else { colour::LETTERS };
                        let size = if letters.len() == 1 { 17. } else { 14. } * at(place);
                        (if written { (*letters).to_owned() } else { String::new() }, tint, size)
                    }
                    Some((Pic::Cap(name), _)) => (name.clone(), colour::LETTERS, 17. * at(place)),
                    Some((Pic::Word(word), _)) => {
                        let tint = match place {
                            Place::Line(at) => line(at).map_or(colour::TEXT, tint_of),
                            Place::Prompt(_) => colour::PROMPT,
                        };
                        ((*word).to_owned(), tint, 17. * at(place))
                    }
                    None => continue,
                },
                _ => continue,
            };
            // Titles and headers in the wide face, the rest in the condensed
            // one, all in capitals as the original sets them.
            // Whole sentences keep their small letters there.
            let sentence = matches!(piece.what, What::Question | What::Body | What::Help | What::Footnote | What::Tip | What::Asked);
            // A question's heading has room for capitals only.
            let new = if (fonts.is_some() || piece.what == What::Ask) && !sentence { new.to_uppercase() } else { new };
            let wide = match piece.what {
                What::Title | What::Ask => true,
                What::Label(i) => line(i).is_some_and(|l| l.kind == Kind::Header),
                _ => false,
            };
            let face = fonts.map(|f| if wide { &f.title } else { &f.text }).filter(|f| f.covers(&new));
            // The metal word stands on this text's box; the text itself keeps
            // the room and is not seen.
            let mut tint = tint;
            let mut size = size;
            if let Some(mut cast) = cast {
                let word = match piece.what {
                    What::Title if heading.is_some_and(|l| l.cover(Style::Heading, &new)) => {
                        let (em, room) = (HEADING_EM * small, small * if page.metal { HEADING_ROOM } else if page.top { TOP_ROOM } else { PLATE_ROOM });
                        Cast { text: new.clone(), style: Style::Heading, em, room, ..default() }
                    }
                    What::Label(i) if entries => {
                        let l = line(i);
                        Cast {
                            text: new.clone(),
                            style: Style::Entry,
                            em: ENTRY_EM * small,
                            room: ENTRY_ROOM * small,
                            chosen: l.is_some_and(|l| l.selected),
                            dim: l.is_some_and(|l| !l.enabled),
                        }
                    }
                    _ => Cast::default(),
                };
                if !word.text.is_empty() {
                    tint = Color::NONE;
                    size = if word.style == Style::Heading { word.em * 0.7 } else { 23. * small };
                }
                cast.set_if_neq(word);
            }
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
            let slider = |i: usize| match line(i).map(|l| l.kind) {
                Some(Kind::Slider(at)) => Some(at.clamp(0., 1.)),
                _ => None,
            };
            let tint = match piece.what {
                What::Line(_) => Some(Color::NONE),
                What::Name(_) | What::Less(_) | What::Room(_) | What::More(_) if entries => Some(Color::NONE),
                What::Name(i) | What::Less(i) | What::Room(i) | What::More(i) => Some(match line(i) {
                    Some(l) if l.selected => colour::CHOSEN.with_alpha(if l.enabled { 1. } else { 0.55 }),
                    // AUTHORED: the original's pages have no groups. A lighter plate, so
                    // that the words are readable over any scene.
                    Some(l) if l.kind == Kind::Header => colour::BAR.with_alpha(0.8),
                    _ => colour::BAR,
                }),
                What::Frame => Some(if page.beside {
                    colour::GROUND
                } else if page.foot && !page.bare() && !low {
                    colour::VEIL
                } else {
                    Color::NONE
                }),
                // The metal heading is behind the frame, which must stay clear.
                What::Body => Some(if page.top { colour::VEIL } else { Color::NONE }),
                // Below the rows it lies on the race; elsewhere on a black bar.
                What::Help => Some(if head > 0. && !page.help.is_empty() { colour::VEIL } else { Color::NONE }),
                What::Popup | What::Strip if page.popup && page.over.is_some() => Some(colour::STRIP_OVER),
                What::Popup | What::Strip => Some(colour::STRIP),
                What::Cell(i) => Some(if slider(i).is_some() { Color::BLACK.with_alpha(0.12) } else { Color::NONE }),
                What::Prompt(i) => Some(if button(i) { colour::STRIP } else { Color::NONE }),
                What::Answer(i) => Some(if page.lines.get(i).is_some_and(|l| l.selected) { colour::ANSWER_CHOSEN } else { colour::ANSWER }),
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
                What::Triangle(i, left) => Some((None, line(i).map_or(colour::TEXT, |l| {
                    // Dim where a slider goes no further.
                    let end = matches!(l.kind, Kind::Slider(at) if if left { at <= 0. } else { at >= 1. });
                    tint_of(l).with_alpha(if end { 0.35 } else { 1. })
                }))),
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
                    let compact = page.top || page.foot;
                    next.width = u(if page.metal { FRAME_METAL * small } else if compact { 560. } else { PLATES * small });
                    // Below the letterbox bar.
                    let bar = Val::Vh(100. * bars.top);
                    next.align_self = match (page.top, page.foot) {
                        (true, _) => AlignSelf::FlexStart,
                        (_, true) => AlignSelf::FlexEnd,
                        _ if tip && !page.metal && page.question.is_empty() => AlignSelf::FlexEnd,
                        _ => AlignSelf::Auto,
                    };
                    next.margin.top = match () {
                        _ if page.top => bar,
                        _ => Val::Vh(100. * head),
                    };
                    next.padding = match () {
                        _ if compact => UiRect::axes(u(22.), u(6.)),
                        _ if page.beside => UiRect::all(u(22.)),
                        _ => UiRect::ZERO,
                    };
                    if page.beside {
                        next.width = u(PLATES + 44.);
                    }
                    (next.position_type, next.left, next.top) = if low {
                        (PositionType::Absolute, percent(100. * hints_left(aspect)), Val::Vh(100. * (1. - bars.bottom) + 0.5))
                    } else {
                        (PositionType::Relative, Val::Auto, Val::Auto)
                    };
                    if low {
                        next.padding = UiRect::ZERO;
                        next.width = if page.lines.is_empty() { percent(84.) } else { u(560. * overlay) };
                    }
                    next.row_gap = u(row_gap(page, small));
                    next.margin.bottom = match () {
                        _ if low => px(0.),
                        _ if page.metal => u(UNDER_METAL * small),
                        _ if tip && page.question.is_empty() => u(720. - plates_end(page.lines.len(), note, small)),
                        // Above the touch prompts, which are taller than the strip.
                        _ if page.foot => {
                            let prompts = if touch && !page.prompts.is_empty() { 0.15 } else { 0. };
                            Val::Vh(100. * (bars.bottom + bars.strip.max(prompts)))
                        }
                        // A page stands in the middle of the room above its
                        // prompts, so that a long one does not reach them.
                        _ if !page.top && !page.prompts.is_empty() => {
                            Val::Vh(100. * (bars.bottom + if touch { bars.strip.max(0.14) } else { bars.strip }))
                        }
                        _ => px(0.),
                    };
                    !page.popup
                }
                What::TopBar | What::TopStrip | What::BottomBar | What::Strip => {
                    let (share, place) = match piece.what {
                        What::TopBar => (bars.top, None),
                        What::BottomBar => (bars.bottom, None),
                        What::TopStrip => (bars.strip, Some((&mut next.top, bars.top))),
                        _ => (bars.strip, Some((&mut next.bottom, bars.bottom))),
                    };
                    if let Some((side, at)) = place {
                        *side = Val::Vh(100. * at);
                    }
                    next.height = Val::Vh(100. * share);
                    if piece.what == What::Strip {
                        // Right of the touch buttons, and growing upwards.
                        next.padding.left = percent(if touch { 26. } else { 100. * hints_left(aspect) });
                        next.align_items = if touch { AlignItems::FlexEnd } else { AlignItems::Center };
                    }
                    match piece.what {
                        // Over a page or its art, which has them itself.
                        What::TopBar | What::TopStrip if page.popup => page.over.is_none() && !under,
                        What::BottomBar | What::Strip if asked => false,
                        // The letterbox's own bar is there; this one would lie
                        // over the texts in it.
                        What::BottomBar if low => false,
                        _ => page.popup || !page.beside && !page.top || piece.what == What::Strip && !page.prompts.is_empty(),
                    }
                }
                What::Question => {
                    !page.question.is_empty()
                }
                What::Tip => {
                    next.left = percent(100. * hints_left(aspect));
                    next.top = Val::Vh(100. * (1. - bars.bottom) + 0.5);
                    tip && !page.help.is_empty()
                }
                What::Popup => {
                    // Above the touch prompts, which are taller than the strip.
                    let prompts = if !touch { 0. } else if page.prompts.is_empty() { 0.02 } else { 0.15 };
                    next.bottom = Val::Vh(100. * (bars.bottom + bars.strip.max(prompts)));
                    next.padding = UiRect { left: percent(if touch { 26. } else { 100. * hints_left(aspect) }), right: percent(4.), top: px(0.), bottom: u(6.5 * overlay) };
                    page.popup
                }
                What::Ask => {
                    next.height = u(28. * overlay);
                    next.align_items = AlignItems::Center;
                    true
                }
                What::Asked => !page.question.is_empty(),
                What::Answer(i) => {
                    // As large as a finger under a touch.
                    next.height = u(if touch { 50. } else { 22. * overlay });
                    next.min_width = if touch { u(90.) } else { Val::Auto };
                    next.padding = UiRect::horizontal(u(5. * overlay));
                    next.margin = UiRect { right: u(if touch { 14. } else { 6. * overlay }), top: u(2.5 * overlay), ..default() };
                    next.border_radius = BorderRadius::all(u(3. * overlay));
                    page.popup && i < page.lines.len()
                }
                What::AnswerText(_) => true,
                What::Body => {
                    !page.body.is_empty()
                }
                What::Help => {
                    let room = page.wide && !page.snug && !tip && !low;
                    // Not 0, which Bevy takes as the text's height.
                    next.min_height = if room { u(HELP_ROOM - if touch { note } else { 0. }) } else { Val::Auto };
                    next.padding = if head > 0. { UiRect::axes(u(PLATE_PAD * small), u(4.)) } else { UiRect::ZERO };
                    !tip && (room || !page.help.is_empty())
                }
                What::Footnote => {
                    next.height = u((NOTE_ROOM - 5.) * small);
                    next.padding = UiRect::axes(u(PLATE_PAD * small), u(1.));
                    note > 0.
                }
                What::Prompt(i) => {
                    // As large as the small touch buttons (touch_controls.rs).
                    // One row of words, whose size follows from its length.
                    next.flex_shrink = if touch { 1. } else { 0. };
                    next.min_width = if button(i) { Val::Vw(10.) } else { Val::Auto };
                    let (height, bottom) = touch_prompt(page.under, bars.bottom);
                    next.min_height = if touch { Val::Vh(100. * height) } else { Val::Auto };
                    // The strip's items stand on its lower edge.
                    next.margin.bottom = Val::Vh(if touch { 100. * (bottom - bars.bottom) } else { 0. });
                    next.padding = UiRect::horizontal(u(if touch { 14. } else { 0. }));
                    next.border_radius = BorderRadius::all(u(if touch { 8. } else { 0. }));
                    i < page.prompts.len()
                }
                What::PromptText(i) => {
                    next.flex_shrink = if touch { 1. } else { 0. };
                    next.margin.left = u(if prompts[i].is_empty() { 0. } else { 3.7 });
                    true
                }
                What::Marks(i) => !lines[i].is_empty(),
                What::Pic(place, i) => match pic(place, i) {
                    Some((pic, first)) => {
                        let side = u(if matches!(place, Place::Prompt(_)) { 20.4 * hints } else { 27. });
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
                    // The chosen row comes a little forward.
                    let out = if chosen_line(i) && !entries { -PLATE_OUT * small } else { 0. };
                    let pitch = pitch(page.lines.len(), rows_room) * small;
                    next.height = u(if entries { ENTRY_PITCH * small } else { pitch - PLATE_GAP * small });
                    next.margin = UiRect { left: u(out), right: u(out), bottom: u(if entries { 0. } else { PLATE_GAP * small }), top: px(0.) };
                    next.column_gap = u(PLATE_GAP * small);
                    !page.popup && line(i).is_some()
                }
                What::Name(_) => {
                    next.flex_grow = 1.;
                    next.flex_basis = px(0.);
                    next.padding = UiRect::horizontal(u(if entries { 0. } else { PLATE_PAD * small }));
                    next.column_gap = u(4. * small);
                    next.border_radius = BorderRadius::all(u(3. * small));
                    true
                }
                What::Room(i) => {
                    let Some(l) = line(i) else { continue };
                    next.min_width = u(room_of(l.kind) * small);
                    next.flex_shrink = 0.;
                    next.padding = UiRect::horizontal(u(pad_of(l.kind) * small));
                    next.column_gap = u(4. * small);
                    next.border_radius = BorderRadius::all(u(3. * small));
                    has_room(l) || !lines[i].is_empty()
                }
                What::Less(i) | What::More(i) => {
                    next.width = u(PLATE_ARROW * small);
                    next.border_radius = BorderRadius::all(u(3. * small));
                    line(i).is_some_and(|l| matches!(l.kind, Kind::Choice | Kind::Slider(_)))
                }
                What::Triangle(i, _) => {
                    (next.width, next.height) = (u(10. * small), u(17. * small));
                    line(i).is_some_and(|l| l.enabled)
                }
                What::Track(i) => slider(i).is_some() || line(i).is_some_and(|l| !l.value.is_empty()) && lines[i].is_empty(),
                What::Before(i) => {
                    next.flex_grow = slider(i).unwrap_or(0.);
                    slider(i).is_some()
                }
                What::After(i) => {
                    next.flex_grow = 1. - slider(i).unwrap_or(0.);
                    slider(i).is_some()
                }
                What::Cell(i) => {
                    let button = slider(i).is_some();
                    next.min_width = if button { u(SLIDER_BUTTON * small) } else { Val::Auto };
                    next.height = if button { percent(86.) } else { Val::Auto };
                    next.padding = UiRect::horizontal(u(if button { 5. * small } else { 0. }));
                    next.border = UiRect::all(u(if button { small } else { 0. }));
                    next.border_radius = BorderRadius::all(u(2. * small));
                    next.justify_content = if button { JustifyContent::Center } else { JustifyContent::FlexStart };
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
                What::Title => {
                    next.height = if heading.is_some() { u(HEADING_BOX * small) } else { Val::Auto };
                    // The original's pause menu has its own places [M].
                    let hang = if heading.is_some() { 0. } else { title_hang(&page.title) };
                    next.margin.bottom = u(if page.metal { 0. } else { (UNDER_TITLE - hang) * small - row_gap(page, small) });
                    !page.title.is_empty()
                }
                What::Label(_) => true,
            };
            next.display = if shown { Display::Flex } else { Display::None };
            node.set_if_neq(next);
        }
    }
}

/// The room left and right of the letters on a plate.
const PLATE_PAD: f32 = 10.;

/// The room on the plate under a value; a slider's button goes to its ends.
fn pad_of(kind: Kind) -> f32 {
    if matches!(kind, Kind::Slider(_)) { 2. } else { PLATE_PAD }
}

/// The value of a slider whose button's middle is held `at` a share of its
/// plate.
fn slid(at: f32) -> f32 {
    let button = SLIDER_BUTTON / PLATE_VALUE;
    ((at - button / 2.) / (1. - button)).clamp(0., 1.)
}

/// The least width of the plate under a value; without arrows it takes their
/// room, so that all values begin at one place.
fn room_of(kind: Kind) -> f32 {
    match kind {
        Kind::Slider(_) | Kind::Choice => PLATE_VALUE,
        _ => PLATE_VALUE + PLATE_ARROW + PLATE_GAP,
    }
}

/// Whether a line has a plate for its value.
fn has_room(line: &Line) -> bool {
    line.kind != Kind::Header && !line.value.is_empty() || matches!(line.kind, Kind::Choice | Kind::Slider(_))
}

/// Between the blocks of a page, under each other.
fn row_gap(page: &Page, small: f32) -> f32 {
    match () {
        _ if page.metal => GAP_METAL * small,
        _ if page.top || page.foot => 2.,
        _ => 5. * small,
    }
}

/// What a flat title's box has below the letters' foot.
fn title_hang(title: &str) -> f32 {
    TITLE_HANG * title_size(title)
}

/// From one row to the next: a long page has lower plates, so that they fit
/// into `room`.
fn pitch(rows: usize, room: f32) -> f32 {
    (room / rows.clamp(1, VISIBLE) as f32).min(PLATE_PITCH)
}

/// The lower edge of a page of `rows`, `small` times its size around the
/// window's middle: the original's place, or for a long page the middle
/// between the strips. A footnote takes `note` more under the rows.
fn plates_end(rows: usize, note: f32, small: f32) -> f32 {
    let end = if rows <= 7 {
        PLATES_END[rows.saturating_sub(4)] + note
    } else {
        357. + (HEADING_BOX + UNDER_TITLE + rows.min(VISIBLE) as f32 * pitch(rows, ROWS_ROOM - note) + note) / 2.
    };
    360. + (end - 360.) * small
}

/// The room of a row.
pub(crate) fn bar() -> f32 {
    PLATES
}

/// The width that a line's plates need with the label and the value at
/// `size`; `text` measures a text at a size.
pub(crate) fn needs(line: &Line, size: f32, text: impl Fn(&str, f32) -> f32) -> f32 {
    let name = text(&line.name(), size) + 2. * PLATE_PAD;
    if !has_room(line) {
        return name;
    }
    // A slider's button has some way to go, whatever it carries.
    let more = if matches!(line.kind, Kind::Slider(_)) { 12. + SLIDER_BUTTON } else { 0. };
    let value = (more + text(&line.value, size) + 2. * pad_of(line.kind)).max(room_of(line.kind));
    let arrows = if matches!(line.kind, Kind::Choice | Kind::Slider(_)) { 2. * (PLATE_ARROW + PLATE_GAP) } else { 0. };
    name + PLATE_GAP + value + arrows
}

/// The size of a plain title: a long one gets smaller, as the metal headings
/// do, so that it stays within its page's frame.
fn title_size(title: &str) -> f32 {
    // The mean letter of the wide face.
    let long = title.chars().count() as f32 * 0.75;
    (PLATES / long.max(1.)).min(50.)
}

/// The size of the help text in the lower bar: one row, or two of smaller
/// letters.
fn tip_size(help: &str, aspect: f32) -> f32 {
    let room = 720. * aspect * (0.96 - hints_left(aspect)) / overlay_scale(aspect);
    if help.chars().count() as f32 * 0.53 * 20. <= room { 20. } else { 17. }
}

/// The size of the overlay's texts on a window of `aspect`, 1 at 16:9.
pub(crate) fn overlay_scale(aspect: f32) -> f32 {
    (bar_fit(aspect).strip / bar_fit(16. / 9.).strip).min(1.)
}

/// The size of a metal menu on a window of `aspect`.
fn metal_scale(aspect: f32) -> f32 {
    if aspect < 14. / 9. { NARROW_METAL } else { 1. }
}

/// Where the button hints begin, as a share of the window's width. They keep
/// their place in the overlay's view, so a narrow window has them nearer to
/// its edge. [M] 2.2 % at 5:4 in the original.
fn hints_left(aspect: f32) -> f32 {
    let height = 31. / bar_fit(aspect).strip / 951.7;
    0.5 - HINTS_LEFT / (height * aspect)
}

/// The size of the button hints on a window of `aspect`. They belong to the
/// overlay and get smaller with it ([`bar_fit`]); a row that is still too
/// long, `long` units at full size, is fitted to the window.
fn hint_scale(long: f32, aspect: f32) -> f32 {
    let overlay = overlay_scale(aspect);
    // Right of the strip's own margin, with a little room at the end.
    let room = 720. * aspect * (1. - hints_left(aspect) - 0.02);
    overlay.min(room / long.max(1.)).max(0.5)
}

/// The size of a line's texts: a long line is smaller, for its bar has room
/// for one row of letters.
pub(crate) fn fit(line: &Line, size: f32) -> f32 {
    // The mean letter of the condensed face.
    let text = |t: &str, size: f32| t.chars().count() as f32 * 0.53 * size;
    (0..20).map(|i| size - 0.5 * i as f32).find(|size| needs(line, *size, text) <= bar()).unwrap_or(size - 10.)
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

/// Height of a touch prompt and how far its lower edge is from the window's, in
/// shares of the height. It is as tall as the small touch buttons and stands on
/// the lower bar, unless buttons that end at `under` need that place: then it
/// goes down into the bar, and shrinks to what is left there.
fn touch_prompt(under: Option<f32>, bar: f32) -> (f32, f32) {
    const EDGE: f32 = 0.005;
    let room = 1. - under.unwrap_or(0.) - 0.01;
    let height = (room - EDGE).min(0.14);
    (height, (room - height).min(bar))
}

/// A screen that shows only a foot line of prompts: what [`Painter`] needs,
/// and [`spawn_foot`] with the screen's camera.
pub(crate) fn install_foot(app: &mut App) {
    crate::text_layers::install(app);
    app.init_resource::<Panels>();
}

pub(crate) fn spawn_foot(commands: &mut Commands, camera: Entity) {
    spawn(commands, camera, Owner::Page, crate::transition::BARS_Z + 1, Handle::default());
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
              mut panels: ResMut<Panels>,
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
                    Owner::Popup => 12,
                };
                spawn(&mut commands, camera, owner, z, arrow.clone());
                // One for all owners, over them and under the touch buttons.
                if !std::mem::replace(&mut panels.popup, true) {
                    let z = if borders.is_some() { crate::transition::BARS_Z + 1 } else { 12 };
                    spawn(&mut commands, camera, Owner::Popup, z, arrow);
                }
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
            applies: Applies::Now,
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
    fn hints_get_smaller_with_the_overlay_and_with_long_words() {
        assert_eq!(hint_scale(500., 16. / 9.), 1.);
        assert_eq!(hint_scale(500., 2400. / 1080.), 1.);
        assert!((hint_scale(500., 1.25) - 0.875).abs() < 0.001, "{}", hint_scale(500., 1.25));
        let long = 1300.;
        assert!(long * hint_scale(long, 1.25) <= 720. * 1.25 * 0.96);
    }

    /// [M] The original's pause menu at 1280x1024: the heading's words 543 of
    /// 800 pixels wide, rows 29 apart, the hints 18 from the edge.
    #[test]
    fn a_narrow_window_has_the_original_s_smaller_menu() {
        assert_eq!((metal_scale(16. / 9.), metal_scale(1.6), metal_scale(2400. / 1080.)), (1., 1., 1.));
        let page = 640. / 720. * metal_scale(1.25);
        assert!((HEADING_ROOM * page - 543.).abs() < 8., "{}", HEADING_ROOM * page);
        assert!((ENTRY_PITCH * page - 29.).abs() < 0.5, "{}", ENTRY_PITCH * page);
        assert!((hints_left(16. / 9.) - 0.116).abs() < 0.001, "{}", hints_left(16. / 9.));
        assert!((hints_left(1.25) * 800. - 18.).abs() < 2., "{}", hints_left(1.25) * 800.);
    }

    #[test]
    fn a_long_row_gets_smaller_letters() {
        let row = |label: &str, value: &str| Line { value: value.into(), ..Line::button(label, false) };
        assert_eq!(fit(&row("Select Car", ""), 20.), 20.);
        let long = row("Test for BMW Team Deutschland", "Euro Touring Car Series, a long name indeed");
        assert!((12.0..20.).contains(&fit(&long, 20.)), "{}", fit(&long, 20.));
        let choice = Line { kind: Kind::Choice, ..row("HUD top and bottom margin", "Original (9%)") };
        assert_eq!((fit(&choice, 20.), needs(&choice, 20., |_, _| 0.)), (20., 328.));
        let slider = Line { kind: Kind::Slider(0.5), ..choice };
        assert_eq!((fit(&slider, 20.), needs(&slider, 20., |_, _| 0.)), (20., 328.));
    }

    /// [M] Force Feedback (four rows), Screen Setup (five) and Advanced (seven)
    /// at 16:9, Screen Setup at 5:4; a page of twelve stays between the strips.
    #[test]
    fn pages_of_plates_stand_where_the_original_has_them() {
        for (rows, first, last) in [(4, 258., 419.5), (5, 273., 475.), (7, 203., 487.)] {
            let end = plates_end(rows, 0., 1.);
            assert!((end - last).abs() < 2. && (end - rows as f32 * PLATE_PITCH - first).abs() < 4., "{rows}: {end}");
        }
        let small = metal_scale(1.25);
        let end = plates_end(5, 0., small);
        assert!((end - 449.3).abs() < 4. && (end - 5. * PLATE_PITCH * small - 296.).abs() < 4., "{end}");
        let top = |rows: usize| plates_end(rows, 0., 1.) - rows as f32 * pitch(rows, ROWS_ROOM) - HEADING_BOX - UNDER_TITLE;
        let bars = bar_fit(16. / 9.);
        for (rows, note) in [(12, 0.), (12, NOTE_ROOM), (7, NOTE_ROOM)] {
            let end = plates_end(rows, note, 1.);
            assert!(end < 720. * (1. - bars.bottom - bars.strip) + 3., "{rows} {note}: {end}");
        }
        assert!(top(12) > 720. * (bars.top + bars.strip) - 3., "{}", top(12));
        // The value's plate begins 371 + 4 + 20 + 4 from the left.
        assert!((PLATES - PLATE_VALUE - 2. * (PLATE_ARROW + PLATE_GAP) - PLATE_GAP - 371.).abs() < 5.);
    }

    /// The original's question: the page stays without a chosen entry, the
    /// answers are clicked, and the page comes back.
    #[test]
    fn a_question_stands_in_the_strip_over_its_page() {
        #[derive(Resource)]
        struct Now(Page);
        let labels = Labels::default();
        let mut under = page(vec![line(Kind::Button), line(Kind::Button)]);
        under.lines[1].selected = true;
        let mut app = App::new();
        app.init_resource::<Panels>().init_resource::<Got>().insert_resource(Now(under.clone()))
            .add_systems(Update, |mut pointer: Pointer, mut got: ResMut<Got>| got.0 = pointer.read(Owner::Pause))
            .add_systems(PostUpdate, |mut painter: Painter, now: Res<Now>| painter.show(Owner::Pause, Some(now.0.clone()), MenuDevice::Keyboard));
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let camera = app.world_mut().spawn_empty().id();
        for (owner, z) in [(Owner::Pause, 1), (Owner::Popup, 2)] {
            spawn(&mut app.world_mut().commands(), camera, owner, z, Handle::default());
        }
        app.world_mut().flush();
        app.update();
        app.world_mut().resource_mut::<Now>().0 = Page::yes_no("Restart".into(), "Sure?".into(), 1, &labels);
        app.update();
        app.update();
        let panels = app.world().resource::<Panels>();
        assert_eq!(panels.page(Owner::Pause).unwrap().title, "Restart");
        let below = panels.slots[Owner::Pause as usize].page.as_ref().unwrap();
        assert!(below.title == "Title" && below.prompts.is_empty() && below.lines.iter().all(|l| !l.selected));
        let mut roots = app.world_mut().query::<(&Root, &Visibility, &TextLayer)>();
        assert!(roots.iter(app.world()).all(|(_, v, layer)| *v == Visibility::Inherited && *layer == TextLayer::Pause));
        let mut pieces = app.world_mut().query::<(Entity, &Piece)>();
        let no = pieces.iter(app.world()).find(|(_, p)| p.owner == Owner::Popup && p.what == What::Answer(0)).unwrap().0;
        *app.world_mut().get_mut::<Interaction>(no).unwrap() = Interaction::Pressed;
        app.update();
        let got = app.world().resource::<Got>().0;
        assert_eq!((got.line, got.nav), (Some(0), Nav { select: true, ..default() }));
        app.world_mut().resource_mut::<Now>().0 = under;
        app.update();
        assert_eq!(app.world().resource::<Panels>().page(Owner::Pause).unwrap().title, "Title");
        assert!(roots.iter(app.world()).all(|(root, v, _)| (*v == Visibility::Hidden) == (root.0 == Owner::Popup)));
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

    #[derive(Resource)]
    struct Shown(Page);

    /// The shapes a player's window has: two wide, 5:4, 4:3, 21:9, 32:9 and a phone's.
    const WINDOWS: [UVec2; 7] = [
        UVec2::new(1280, 720),
        UVec2::new(1920, 1080),
        UVec2::new(1280, 1024),
        UVec2::new(1024, 768),
        UVec2::new(3440, 1440),
        UVec2::new(3840, 1080),
        UVec2::new(2400, 1080),
    ];

    /// Every page of PC Settings with every row chosen, its question, and the
    /// pause menu's pages: no text lies over another or is cut off, in any
    /// shape of window.
    #[test]
    fn no_text_of_a_page_lies_over_another() {
        use crate::pc_settings;
        let labels = Labels::default();
        let values = pc_settings::Values::defaults();
        let mut pages = Vec::new();
        for row in 0..pc_settings::CATEGORIES.len() {
            pages.push(pc_settings::hub(row, &labels));
            let category = pc_settings::CATEGORIES[row].0;
            let count = pc_settings::page(category, 0, &values, default(), &labels).lines.len();
            pages.extend((0..count).map(|at| pc_settings::page(category, at, &values, default(), &labels)));
            pages.push(pc_settings::reset_question(Some(category), 1, &labels));
        }
        pages.extend(crate::pause_menu::tests::every_page(&labels));
        // Leaving the settings after a reset of everything.
        let all: Vec<_> = pc_settings::CATEGORIES.iter().flat_map(|c| pc_settings::entries(c.0)).collect();
        let changed: Vec<_> = all.into_iter().filter_map(|e| if let pc_settings::Entry::Row(s) = e { Some(s) } else { None }).collect();
        pages.push(pc_settings::told(&changed, default(), &labels));
        // The longest question (Quit to Garage after a race).
        let long = "Are you sure you want to return to the main menu? All current race progress will be lost. \
                    You can resume the event by returning to GRID World ";
        pages.push(Page::yes_no("Quit to Garage".into(), long.into(), 1, &labels));
        // The garage's notice under a page of its own art.
        pages.push(Page {
            title: String::new(),
            lines: Vec::new(),
            body: "Traction control reduces wheel-spin and improves cornering.".into(),
            prompts: vec![Prompt::new(Key::Back, "Back"), Prompt::new(Key::Button3, "Undo")],
            foot: true,
            ..page(Vec::new())
        });
        // The last window is a phone, where the prompts are touch buttons.
        let phone = (WINDOWS[WINDOWS.len() - 1], MenuDevice::Touch);
        let (mut all, mut noted, mut titled) = (Vec::<String>::new(), 0, 0);
        for (size, device) in WINDOWS.map(|size| (size, MenuDevice::Keyboard)).into_iter().chain([phone]) {
            let (mut app, camera) = crate::text_layers::tests::laid_out(size);
            if device == MenuDevice::Touch {
                app.insert_resource(crate::touch_controls::Mobile::new(crate::touch_controls::Steering::Drag.into()));
            }
            app.init_resource::<Panels>().insert_resource(Shown(pages[0].clone())).add_systems(
                PostUpdate,
                (move |mut painter: Painter, shown: Res<Shown>| {
                    painter.show(Owner::Front, Some(shown.0.clone()), device);
                })
                .before(bevy::ui::UiSystems::Prepare),
            );
            let mut window = Window::default();
            window.resolution.set_physical_resolution(size.x, size.y);
            app.world_mut().spawn((window, PrimaryWindow));
            spawn(&mut app.world_mut().commands(), camera, Owner::Front, 1, Handle::default());
            spawn(&mut app.world_mut().commands(), camera, Owner::Popup, 2, Handle::default());
            app.world_mut().flush();
            app.update();
            for page in &pages {
                app.world_mut().resource_mut::<Shown>().0 = page.clone();
                app.update();
                app.update();
                let (faults, blocks) = crate::text_layers::tests::text_faults(&mut app, size);
                assert!(blocks >= 2, "{}: only {blocks} blocks of text at {size}", page.title);
                all.extend(faults.iter().map(|f| format!("{} at {size}, {device:?}: {f}", page.title)));
                let mut prompts = app.world_mut().query::<(&Piece, &ComputedNode, &UiGlobalTransform)>();
                // A panel out of sight keeps its last layout.
                let mut roots = app.world_mut().query::<(&Root, &Visibility)>();
                let seen: Vec<Owner> = roots.iter(app.world()).filter(|(_, v)| **v != Visibility::Hidden).map(|(root, _)| root.0).collect();
                assert!(!seen.is_empty(), "{}", page.title);
                let rects = |world: &World, nodes: &mut QueryState<(&Piece, &ComputedNode, &UiGlobalTransform)>, wanted: fn(What) -> bool| {
                    nodes
                        .iter(world)
                        .filter(|(piece, node, _)| seen.contains(&piece.owner) && wanted(piece.what) && node.size().min_element() > 0.)
                        .map(|(_, node, at)| Rect::from_center_size(at.translation, node.size()))
                        .collect::<Vec<_>>()
                };
                // The bars are nodes over the page, so the window's edge is not
                // the page's: on a phone long pages had their heading under them.
                let bars = rects(app.world(), &mut prompts, |what| matches!(what, What::TopBar | What::TopStrip));
                let below = bars.iter().map(|bar| bar.max.y).fold(0., f32::max);
                for text in rects(app.world(), &mut prompts, |what| matches!(what, What::Title | What::Question | What::Body | What::Label(_))) {
                    if text.min.y < below - 3. {
                        all.push(format!("{} at {size}, {device:?}: under the upper bar {:.0}", page.title, text.min.y - below));
                    }
                }
                // The owner's rule: a title has the same air under it on every page.
                let title = rects(app.world(), &mut prompts, |what| what == What::Title);
                let below = rects(app.world(), &mut prompts, |what| matches!(what, What::Question | What::Body | What::Line(_)));
                // A question stands in the lower strip, with its title.
                if let ([title], false) = (title.as_slice(), page.metal || page.popup) {
                    let small = if page.top || page.foot || page.beside { 1. } else { metal_scale(size.x as f32 / size.y as f32) };
                    let first = below.iter().map(|r| r.min.y).fold(f32::MAX, f32::min);
                    let air = (first - title.max.y) * 720. / size.y as f32 / small + title_hang(&page.title);
                    assert!((air - UNDER_TITLE).abs() < 1.6, "{} at {size}, {device:?}: {air} under the title", page.title);
                    titled += 1;
                }
                // The footnote is there with a mark, under the rows and over
                // the hints' strip and the help text.
                let notes = rects(app.world(), &mut prompts, |what| what == What::Footnote);
                assert_eq!(notes.len(), usize::from(page.lines.iter().any(|l| l.applies != Applies::Now)), "{}", page.title);
                if let Some(note) = notes.first() {
                    let above = rects(app.world(), &mut prompts, |what| matches!(what, What::Line(_)));
                    let under = rects(app.world(), &mut prompts, |what| {
                        matches!(what, What::Strip | What::Help | What::Tip | What::Prompt(_) | What::BottomBar)
                    });
                    let clear = above.iter().all(|r| r.max.y <= note.min.y + 1.) && under.iter().all(|r| r.min.y >= note.max.y - 3.);
                    assert!(clear, "{} at {size}, {device:?}: {note:?} between {above:?} and {under:?}", page.title);
                    noted += 1;
                }
                if device != MenuDevice::Touch {
                    continue;
                }
                let texts = rects(app.world(), &mut prompts, |what| matches!(what, What::Body | What::Help | What::Tip | What::Asked | What::AnswerText(_)));
                for button in rects(app.world(), &mut prompts, |what| matches!(what, What::Prompt(_))) {
                    for text in &texts {
                        assert!(text.intersect(button).is_empty(), "{}: {text:?} under {button:?}", page.title);
                    }
                }
                for (piece, node, at) in prompts.iter(app.world()) {
                    if !seen.contains(&piece.owner) || !matches!(piece.what, What::Prompt(_)) || node.size().x == 0. {
                        continue;
                    }
                    let (window, half) = (size.as_vec2(), node.size() / 2.);
                    let (min, max) = ((at.translation - half) / window, (at.translation + half) / window);
                    assert!(max.x - min.x > 0.099 && max.y - min.y > 0.139, "{}: {min} {max}", page.title);
                    assert!(min.x > 0.25 && max.x < 0.88 && max.y <= 1., "{}: {min} {max}", page.title);
                }
            }
        }
        assert!(noted > 7 * 60, "{noted} pages with a footnote");
        assert!(titled > 7 * 60, "{titled} pages with a title over rows");
        // Each kind once, with one example's size and how often it occurs.
        let mut kinds: std::collections::BTreeMap<String, (usize, String)> = default();
        for fault in &all {
            let (kind, by) = fault.rsplit_once(' ').unwrap();
            kinds.entry(kind.into()).or_insert((0, by.into())).0 += 1;
        }
        assert!(kinds.is_empty(), "{} faults of {} kinds: {:#?}", all.len(), kinds.len(), kinds.iter().take(120).collect::<Vec<_>>());
    }

    /// SAVE REPLAY lay over the results' buttons on a phone, and a tap on it
    /// pressed CONTINUE.
    #[test]
    fn touch_prompts_stay_under_the_pages_own_buttons() {
        for size in WINDOWS {
            let (mut app, camera) = crate::text_layers::tests::laid_out(size);
            app.insert_resource(crate::touch_controls::Mobile::new(crate::touch_controls::Steering::Drag.into()));
            app.init_resource::<Panels>().add_systems(
                PostUpdate,
                (|mut painter: Painter| {
                    let prompts = vec![Prompt::new(Key::Select, "Continue"), Prompt::new(Key::Button3, "Save replay")];
                    painter.show(Owner::Front, Some(Page { prompts, foot: true, under: Some(0.89), ..Page::default() }), MenuDevice::Touch);
                })
                .before(bevy::ui::UiSystems::Prepare),
            );
            let mut window = Window::default();
            window.resolution.set_physical_resolution(size.x, size.y);
            app.world_mut().spawn((window, PrimaryWindow));
            spawn(&mut app.world_mut().commands(), camera, Owner::Front, 1, Handle::default());
            app.world_mut().flush();
            (0..3).for_each(|_| app.update());
            let prompt = piece(&mut app, What::Prompt(0));
            let (node, at) = (app.world().get::<ComputedNode>(prompt).unwrap(), app.world().get::<UiGlobalTransform>(prompt).unwrap());
            let (half, window) = (node.size() / 2., size.as_vec2());
            let (min, max) = ((at.translation - half) / window, (at.translation + half) / window);
            assert!(min.y > 0.889 && max.y < 1.001 && max.y - min.y > 0.09, "{size}: {min} {max}");
            assert!(min.x > 0.25 && max.x < 0.88, "{size}: {min} {max}");
        }
        // Without such buttons, or with room over the bar, it stands on the bar.
        assert_eq!(touch_prompt(None, 0.1), (0.14, 0.1));
        assert_eq!(touch_prompt(Some(0.7), 0.1), (0.14, 0.1));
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
            let shown = painter.panels.slots[0].page.clone();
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
        for (x, expected) in [(0., 0.5), (0.25, slid(0.75)), (-0.5, 0.), (0.9, 1.)] {
            app.world_mut().get_mut::<RelativeCursorPosition>(track).unwrap().normalized = Some(Vec2::new(x, 3.));
            app.update();
            let got = app.world().resource::<Got>().0;
            assert_eq!(got.line, Some(0));
            assert!((got.fraction.unwrap() - expected).abs() < 1e-5, "{got:?}");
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
