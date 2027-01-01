//! The original's in-race pause menu ([research](../../../docs/PAUSE_MENU.md)).
//!
//! Structure [D]: `system/states.bin` screens `pause_mainmenu_free_race` and
//! `pause_mainmenu_test_drive` (`ScreenPauseMainMenu`), the options screens
//! `pause_settings_standard` / `pause_settings_wheel_no_ffb`, the sound, screen
//! and advanced-controls screens, and the `ScreenYesNo` confirmations; flow
//! `system/flow.bin` branch `f_pause` (Race Day free race) for where each link
//! goes. Labels are read at run time from the user's `language_eng.lng`.
//!
//! The menu is a pure state machine ([`PauseMenu::step`]) driven by the input
//! layer's menu actions; [`update`] applies its commands to the race. While it
//! is open `Driving::paused` holds every fixed tick, so the simulation is
//! frozen bit for bit and resumes exactly where it stopped.
//!
//! AUTHORED presentation: a plain panel instead of the original's animated
//! `in_game_N_button` glyphs, post-process blur and paused-world camera.
use grid_tools::extra_content::Content;
use crate::menu_panel::{Applies, Key, Kind, Line, Owner, Page, Painter, Pointed, Pointer, Prompt};
use crate::input::{Action, Actions, ShiftQueue};
use crate::hud_layout::{HudLayout, Margin};
use bevy::prelude::*;
use grid_formats::language::Language;

/// Original menu screen for the app's event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// Race Day races (flow `f_`), timed events with or without opponents.
    FreeRace,
    /// Free practice: the nearest original event is a test drive.
    TestDrive,
}

/// `IBSelectableSimple link` of a main-menu button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// `BACK`: back to the race.
    Back,
    InstantReplay,
    Restart,
    Settings,
    RetireRace,
    QuitToGarage,
    /// `sponsor_objectives`: the career race's sponsor page.
    SponsorObjectives,
    /// `exit`: finish the test drive.
    Exit,
    GhostCar,
}

/// One main-menu button: its link and language string id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub link: Link,
    pub string: &'static str,
}

const fn button(link: Link, string: &'static str) -> Button {
    Button { link, string }
}

/// `pause_mainmenu_free_race`, itemflow order [D].
pub const FREE_RACE: [Button; 5] = [
    button(Link::Back, "pause_mainmenu_button_continue"),
    button(Link::InstantReplay, "pause_mainmenu_button_instant_replay"),
    button(Link::Restart, "pause_mainmenu_button_restart"),
    button(Link::Settings, "pause_mainmenu_button_options"),
    button(Link::RetireRace, "pause_mainmenu_button_retire_race"),
];

/// `pause_mainmenu_career_race`, itemflow order [D]. The driver offers' and
/// the intro race's menus are the same without the last button.
const CAREER_RACE: [Button; 7] = [
    FREE_RACE[0],
    FREE_RACE[1],
    FREE_RACE[2],
    FREE_RACE[3],
    button(Link::RetireRace, "pause_mainmenu_button_retire"),
    button(Link::QuitToGarage, "pause_mainmenu_button_quit"),
    button(Link::SponsorObjectives, "pause_mainmenu_button_sponsor_objectives"),
];

/// The career race's menu in Pro Mode: 0x54C870 hides `restart` and
/// `exit_confirm` (Quit to Garage) [D].
const CAREER_RACE_PRO: [Button; 5] = [CAREER_RACE[0], CAREER_RACE[1], CAREER_RACE[3], CAREER_RACE[4], CAREER_RACE[6]];

/// `pause_mainmenu_test_drive`, itemflow order [D].
pub const TEST_DRIVE: [Button; 6] = [
    button(Link::Back, "pause_mainmenu_button_continue"),
    button(Link::InstantReplay, "pause_mainmenu_button_instant_replay"),
    button(Link::Restart, "pause_mainmenu_button_restart_test_drive"),
    button(Link::Settings, "pause_mainmenu_button_options"),
    button(Link::Exit, "pause_mainmenu_button_finish_test_drive"),
    button(Link::GhostCar, "test_track_select_ghost_car_title"),
];

/// Not in the prototype yet: shown, not selectable.
fn available(link: Link) -> bool {
    !matches!(link, Link::GhostCar)
}

/// Options screen links (`pause_settings_standard`, `_wheel_no_ffb`) [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Sound,
    Screen,
    /// Wheels only.
    Advanced,
}

/// `ScreenYesNo` confirmations [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    Restart,
    RetireRace,
    RetireEvent,
    FinishTestDrive,
    ResetCar,
    /// Results screen Exit (`exit_race_confirm`).
    Exit,
}

impl Confirm {
    /// (title, subtitle) string ids.
    pub fn strings(self, variant: Variant) -> (&'static str, &'static str) {
        match (self, variant) {
            (Self::Restart, Variant::TestDrive) => (
                "restart_test_drive_confirm_title",
                "restart_test_drive_confirm_subtitle",
            ),
            (Self::Restart, _) => (
                "restart_race_confirm_title",
                "restart_race_confirm_subtitle",
            ),
            (Self::RetireRace, _) => ("retire_race_confirm_title", "retire_race_confirm_subtitle"),
            (Self::RetireEvent, _) => ("retire_event_confirm_title", "retire_event_confirm_subtitle"),
            (Self::FinishTestDrive, _) => (
                "end_test_drive_confirm_title",
                "end_test_drive_confirm_subtitle",
            ),
            (Self::ResetCar, _) => (
                "reset_vehicle_confirm_title",
                "reset_vehicle_confirm_subtitle",
            ),
            (Self::Exit, _) => ("quit_race_confirm_title", "quit_race_confirm_subtitle"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    RetireChoice,
    Confirm(Confirm),
    Options,
    Setup(Setup),
    /// `pause_sponsor_objectives` (`ScreenPauseSponsorObjectives`).
    Sponsors,
    /// Which rows of the Sound Setup wait for the next race
    /// ([`PauseMenu::waiting`]); any answer goes on to Options.
    Told,
}

/// One sponsor on the car, a row of the Sponsor Objectives page (fill
/// 0x54CFA0: `header`, `subheader`, `discipline`) [D].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SponsorRow {
    pub name: String,
    pub major: bool,
    /// The objective and its money, `"%s: %s"`.
    pub objective: String,
}

/// The values the pause options change. The 900 degree mode has no
/// counterpart in the prototype.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// `volume_soundfx`, percent: engine and tyre sound.
    pub effects: u8,
    /// Speech and Music Volume, percent (trims of the speech and music
    /// groups, 4124A0/411DE0 [O]).
    pub speech: u8,
    pub music: u8,
    /// `wheelLinearity`, percent of the option's range: the wheel response
    /// `(L - 0.5) * 2` of the 828670 command shaping [D]; 70 = 14/20, the
    /// original's default.
    pub linearity: u8,
    /// `osd_laptimer`: lap and times block of the HUD.
    pub lap_timer: bool,
    /// `osd_position`: race position block of the HUD.
    pub position: bool,
    /// `imperialunits`: mph instead of km/h.
    pub mph: bool,
    /// `[game] nationality` (nationality.rs), in PC Settings only.
    pub nationality: Option<&'static str>,
    /// `osd_minimap`: the HUD's minimap.
    pub minimap: bool,
    /// `osd_dials`: the HUD's dial (speed, gear, revs).
    pub dials: bool,
    /// `[osd] hud_scale`, `hud_margin_x`, `hud_margin_y`: the port's own HUD
    /// size and margins (hud_layout.rs), in PC Settings only.
    pub hud: HudLayout,
    /// `[osd] drift_meter = all`: the drift meter in every view, in PC Settings only. Off, the
    /// original's rule: only from the bumper and the bonnet.
    pub drift_meter_all: bool,
    /// `[osd] heat_display`: the tyres' and brakes' temperatures, only with one
    /// of the heat extras on (heat_hud.rs), in PC Settings only.
    pub heat_display: bool,
    /// `[drive] realistic_tyres`, `realistic_brakes` (docs/HEAT_MODEL.md), off by
    /// default, in PC Settings only.
    pub heat: grid_tools::heat::Options,
    /// `[osd] corner_light`: the light beside the minimap, the original's by default.
    pub corner_light: crate::corner_light::CornerLight,
    /// `[osd] rival_arrows`: the port's arrows for close rivals, off by default (rival_arrows.rs).
    pub rival_arrows: bool,
    /// Advanced controls, percent: steering, accelerate and brake dead zone
    /// and saturation.
    pub tunes: [[u8; 2]; 3],
    /// `[sound] hrtf`: the port's optional binaural headphone mode (no counterpart in
    /// the original; off by default). It takes effect at the next race start.
    pub hrtf: bool,
    /// `[sound] speakers`: the port's Speakers row (Auto, Mono, Stereo, Quad, 5.1, 7.1;
    /// voice_out.rs). It takes effect at the next race start.
    pub speakers: crate::voice_out::Speakers,
    /// `[sound] extra_damage`: the port's own damage sounds (`grid_tools::extra_damage_audio`),
    /// on by default. Off, the race sounds as the original. It takes effect at once.
    pub extra_damage: bool,
    /// `[sound] race_music`: the original's switch, which its Sound Setup hides
    /// (`grid_tools::music::Mode`).
    pub race_music: grid_tools::music::Mode,
    /// `[game] extra_content`: the player's packs, and what the original holds without
    /// offering it (`grid_tools::extra_content`). One value for a whole run.
    pub extra_content: Content,
    /// `[game] speech_language`; `None` is the installed game's own.
    pub voices: Option<grid_tools::voices::Voices>,
    /// `[game] audio_name`.
    pub audio_name: crate::voice_choice::AudioName,
}

impl Default for Options {
    /// The prototype's values before this menu existed [I for the original's
    /// profile defaults, which were not traced].
    fn default() -> Self {
        Self {
            effects: 100,
            speech: 100,
            music: 100,
            linearity: 70,
            lap_timer: true,
            position: true,
            mph: false,
            nationality: None,
            minimap: true,
            dials: true,
            hud: HudLayout::default(),
            drift_meter_all: false,
            heat_display: false,
            heat: grid_tools::heat::Options::default(),
            corner_light: crate::corner_light::CornerLight::Original,
            rival_arrows: false,
            tunes: [[20, 100], [0, 100], [0, 100]],
            hrtf: false,
            speakers: crate::voice_out::Speakers::Auto,
            extra_damage: true,
            race_music: grid_tools::music::Mode::default(),
            extra_content: Content::default(),
            voices: None,
            audio_name: None,
        }
    }
}

impl Options {
    /// Effects volume as a linear gain.
    pub fn gain(&self) -> f32 {
        f32::from(self.effects) / 100.
    }

    /// The wheel response record +14 for the linearity option.
    pub fn wheel_response(&self) -> f32 {
        (f32::from(self.linearity) / 100. - 0.5) * 2.
    }
}

/// One frame's menu input: pressed edges, directions with the original's
/// repeat (`ActionMap/repeatSettings.xml`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    pub pause: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub select: bool,
    pub back: bool,
    pub button3: bool,
    pub button4: bool,
    /// The original has no fifth in its menus.
    pub button6: bool,
}

/// What the race has to do after a menu step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Open,
    Resume,
    Restart,
    RetireRace,
    RetireEvent,
    QuitToGarage,
    Exit,
    ResetCar,
    /// `instant_replay`: the last 10 s (docs/REPLAY.md); the menu stays
    /// open underneath and shows again after Replay Exit.
    InstantReplay,
    /// Options > PC Settings (rows 411, 423): open the race front end's PC
    /// Settings over the menu; its Back returns here and saves a change.
    PcSettings,
    /// Options changed (applied at once).
    Apply(Options),
    /// A settings screen was left: the original autosaves the profile
    /// (`*_st_*_autosave` [D]); `true` when the Advanced screen's input
    /// tunes are part of it.
    Save(Options, bool),
    /// A button whose feature is not in the prototype.
    Unavailable(&'static str),
}

/// Sub-screen rows: (language id, what the row edits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Effects,
    Speech,
    Music,
    LapTimer,
    Position,
    MiniMap,
    Dials,
    SpeedUnit,
    HudScale,
    HudMarginX,
    HudMarginY,
    DriftMeter,
    HeatDisplay,
    RealisticTyres,
    RealisticBrakes,
    CornerLight,
    RivalArrows,
    Tune(usize, usize),
    Linearity,
    MultiTurn,
    Speakers,
    Hrtf,
    ExtraDamage,
    RaceMusic,
    ExtraContent,
    Voices,
    AudioName,
    Nationality,
}

pub(crate) const SOUND: [(&str, Field); 3] = [
    ("sound_setup_effects_volume_slider_title", Field::Effects),
    ("sound_setup_speech_volume_slider_title", Field::Speech),
    ("sound_setup_music_volume_slider_title", Field::Music),
];
pub(crate) const SCREEN: [(&str, Field); 7] = [
    ("osd_options_lap_timer_toggle_title", Field::LapTimer),
    ("osd_options_position_toggle_title", Field::Position),
    ("osd_options_mini_map_toggle_title", Field::MiniMap),
    ("osd_options_dials_toggle_title", Field::Dials),
    ("osd_options_speed_unit_select_item_title", Field::SpeedUnit),
    // The original names these two switches and never shows them.
    ("osd_options_corner_light_toggle_title", Field::CornerLight),
    ("osd_options_rival_arrow_toggle_title", Field::RivalArrows),
];
/// The port's own rows of PC Settings > System; not in the original's Screen
/// Setup.
pub(crate) const HUD: [(&str, Field); 5] = [
    ("HUD size", Field::HudScale),
    ("HUD side margin", Field::HudMarginX),
    ("HUD top and bottom margin", Field::HudMarginY),
    ("Drift meter", Field::DriftMeter),
    ("Tyre and brake temperature", Field::HeatDisplay),
];
/// The port's own driving extras in PC Settings > Controls (docs/HEAT_MODEL.md).
pub(crate) const REALISM: [(&str, Field); 2] =
    [("Realistic tyre temperature", Field::RealisticTyres), ("Realistic brake fade", Field::RealisticBrakes)];
/// The port's own row of PC Settings > System for what the game offers.
pub(crate) const CONTENT: [(&str, Field); 1] = [("Extra content", Field::ExtraContent)];
/// The port's own rows of PC Settings > Audio for who speaks. The original has no choice of
/// voices and asks for the audio name on its profile page.
pub(crate) const VOICES: [(&str, Field); 2] =
    [("Voices", Field::Voices), ("edit_profile_commentary_button_title", Field::AudioName)];
/// PC Settings > System: the original asks for it with the profile.
pub(crate) const PLAYER: [(&str, Field); 1] = [("Nationality", Field::Nationality)];
const ADVANCED: [(&str, Field); 8] = [
    ("controllerSetup_steerDeadzone", Field::Tune(0, 0)),
    ("controllerSetup_steerSaturation", Field::Tune(0, 1)),
    ("controllerSetup_wheelLinearity", Field::Linearity),
    ("controllerSetup_accDeadzone", Field::Tune(1, 0)),
    ("controllerSetup_accSaturation", Field::Tune(1, 1)),
    ("controllerSetup_brkDeadzone", Field::Tune(2, 0)),
    ("controllerSetup_brkSaturation", Field::Tune(2, 1)),
    ("900_degree_mode_toggle_header", Field::MultiTurn),
];

/// The port's own Sound Setup rows after the original three: the speaker layout
/// (`[sound] speakers`, with the mono output), the optional binaural headphone mode
/// (`[sound] hrtf`) and the extra damage sounds (`[sound] extra_damage`).
/// Their labels are not in the language table.
const SPEAKERS_LABEL: &str = "Speakers";
const HRTF_LABEL: &str = "3D headphones (HRTF)";
const EXTRA_DAMAGE_LABEL: &str = "Extra damage sounds";
/// The original's own switch: its Sound Setup has the item `music_toggle` and the texts, and
/// hides it (docs/MUSIC_RESEARCH.md §4).
pub(crate) const RACE_MUSIC: (&str, Field) = ("sound_setup_race_music_toggle_title", Field::RaceMusic);
const SOUND_ROWS: [(&str, Field); 7] = [
    SOUND[0],
    SOUND[1],
    SOUND[2],
    RACE_MUSIC,
    (SPEAKERS_LABEL, Field::Speakers),
    (HRTF_LABEL, Field::Hrtf),
    (EXTRA_DAMAGE_LABEL, Field::ExtraDamage),
];

fn fields(setup: Setup) -> &'static [(&'static str, Field)] {
    fields_with(setup, crate::music_sound::installed().race)
}

/// An installation without the race's music has no Race Music row.
fn fields_with(setup: Setup, race_music: bool) -> &'static [(&'static str, Field)] {
    const SILENT_ROWS: [(&str, Field); 6] =
        [SOUND_ROWS[0], SOUND_ROWS[1], SOUND_ROWS[2], SOUND_ROWS[4], SOUND_ROWS[5], SOUND_ROWS[6]];
    match setup {
        Setup::Sound if !race_music => &SILENT_ROWS,
        Setup::Sound => &SOUND_ROWS,
        Setup::Screen => &SCREEN,
        Setup::Advanced => &ADVANCED,
    }
}

/// Slider steps, percent (AUTHORED: the original's discrete slider step
/// counts were not traced).
const VOLUME_STEP: u8 = 10;
const TUNE_STEP: u8 = 5;

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct PauseMenu {
    pub variant: Variant,
    /// Wheel: the options screen has Advanced (`pause_settings_wheel_no_ffb`).
    pub wheel: bool,
    /// The race has a reset line (Button3 = Reset Vehicle).
    pub can_reset: bool,
    pub open: bool,
    pub screen: Screen,
    main: usize,
    options: usize,
    row: usize,
    /// 0 = No, 1 = Yes; `active_default="0.library.button_1"` [D].
    answer: usize,
    pub values: Options,
    /// Values on entering a setup screen (Button3 = Undo).
    undo: Options,
    repeat: Repeat,
    /// Where leaving a settings screen saves the options (the app's
    /// `<data dir>/settings.ini`); `None` keeps them for the session (tests).
    pub save_to: Option<std::path::PathBuf>,
    /// Career owns the event and can keep it open when leaving this race.
    pub(crate) career: bool,
    /// The career race is in Pro Mode.
    pub(crate) pro_mode: bool,
    /// The placed sponsors in slot order (major, then minor), for a career
    /// race of the player's own team; `None` has no Sponsor Objectives
    /// button (driver offers, the intro race).
    pub(crate) sponsors: Option<Vec<SponsorRow>>,
    /// Menu widget sounds of the last steps (hud_sound::menu_cue).
    pub(crate) sounds: Vec<grid_tools::hud_audio::Cue>,
    /// Seconds into `restart_darken` after Restart's Yes: the menu stays
    /// open, and the race restarts when the darkening ends
    /// ([`PauseMenu::darken_step`]).
    darken: Option<f32>,
    /// Retire Race was confirmed; keep the race paused until the overlay is black.
    pub(crate) retiring: bool,
    can_retire_event: bool,
    /// The Options screen ends with PC Settings (rows 411, 423): the race
    /// front end's screens over the pause menu; set while that front end
    /// exists.
    pub(crate) settings_item: bool,
    /// PC Settings is up over the menu; the menu waits until it closes.
    pub(crate) settings_open: bool,
    /// What [`Screen::Told`] names.
    told: Vec<Field>,
    /// The main menu's Options list ([`install_menu_options`]): opened at
    /// Options, whose Back closes it.
    standalone: bool,
    /// One screen of the list alone, opened from the garage's Options
    /// ([`PauseMenu::open_setup`]): its Back closes the menu.
    alone: bool,
}

impl PauseMenu {
    pub fn new(variant: Variant, wheel: bool, can_reset: bool, values: Options) -> Self {
        Self {
            variant,
            wheel,
            can_reset,
            open: false,
            screen: Screen::Main,
            main: 0,
            options: 0,
            row: 0,
            answer: 1,
            values,
            undo: values,
            repeat: Repeat::default(),
            save_to: None,
            career: false,
            pro_mode: false,
            sponsors: None,
            sounds: Vec::new(),
            darken: None,
            retiring: false,
            can_retire_event: false,
            settings_item: false,
            settings_open: false,
            told: Vec::new(),
            standalone: false,
            alone: false,
        }
    }

    pub fn buttons(&self) -> &'static [Button] {
        match self.variant {
            Variant::FreeRace if self.career && self.pro_mode => {
                &CAREER_RACE_PRO[..CAREER_RACE_PRO.len() - usize::from(self.sponsors.is_none())]
            }
            Variant::FreeRace if self.career && self.sponsors.is_some() => &CAREER_RACE,
            Variant::FreeRace if self.career => &CAREER_RACE[..CAREER_RACE.len() - 1],
            Variant::FreeRace => &FREE_RACE,
            Variant::TestDrive => &TEST_DRIVE,
        }
    }

    pub fn setups(&self) -> &'static [Setup] {
        if self.wheel {
            &[Setup::Sound, Setup::Screen, Setup::Advanced]
        } else {
            &[Setup::Sound, Setup::Screen]
        }
    }

    /// While PC Settings is up the menu takes no input; nor on the frame
    /// its Back closed it (the same press would also leave Options).
    pub(crate) fn settings_waits(&mut self, front_open: bool) -> bool {
        if !self.settings_open {
            return false;
        }
        if !front_open {
            self.settings_open = false;
        }
        true
    }

    /// The main menu's Options list: Sound, Screen (and Advanced on a
    /// wheel) as in the pause menu, then PC Settings; Back closes it.
    pub fn menu_options(wheel: bool, values: Options) -> Self {
        let mut menu = Self::new(Variant::FreeRace, wheel, false, values);
        menu.standalone = true;
        menu.settings_item = true;
        menu
    }

    /// Opens a [`PauseMenu::menu_options`] list at its first row.
    pub fn open_options(&mut self) {
        self.open = true;
        self.screen = Screen::Options;
        self.options = 0;
        self.sounds.push(grid_tools::hud_audio::Cue::ScreenWhooshIn);
    }

    /// Opens one screen of the list without the list, as the original's
    /// `optionsmain` links to it [D].
    pub(crate) fn open_setup(&mut self, setup: Setup) {
        self.open_options();
        self.alone = true;
        self.screen = Screen::Setup(setup);
        self.row = 0;
        self.undo = self.values;
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.alone = false;
        self.screen = Screen::Main;
        self.darken = None;
        self.retiring = false;
    }

    /// Advances `restart_darken` by `dt` seconds: `None` when Restart is not
    /// darkening, `Some(true)` once it ends (the menu closes and the race
    /// restarts, `restart_overlay_hide` then `closed_shutters_restart`).
    pub fn darken_step(&mut self, dt: f32) -> Option<bool> {
        let t = self.darken? + dt;
        if t < RESTART_DARKEN {
            self.darken = Some(t);
            return Some(false);
        }
        self.close();
        Some(true)
    }

    /// The black veil's alpha over the world during `restart_darken`
    /// ([`restart_veil`]); 0 otherwise.
    pub fn veil(&self) -> f32 {
        self.darken.map_or(0., |t| restart_veil(t / RESTART_DARKEN))
    }

    /// One frame of menu input. Closed, only Pause does anything (it opens on
    /// Continue, `c_pause_initial_decision_maker` -> main menu).
    /// One frame of input; queues its widget sounds in `sounds`: the
    /// screen whoosh on opening and closing [I: the pause screen's base
    /// enter/leave], a list move, a value step, activate or back, and the
    /// popup sound when a confirmation opens or closes.
    pub fn step(&mut self, nav: Nav) -> Option<Command> {
        use grid_tools::hud_audio::Cue;
        let (open, screen, values) = (self.open, self.screen, self.values);
        let place = (self.main, self.options, self.row, self.answer);
        let darkening = self.darken.is_some();
        let command = self.navigate(nav);
        // Restart's Yes keeps the menu on screen while it darkens; it
        // sounds as the close it starts.
        let shut = !self.open || (!darkening && self.darken.is_some());
        if !open && self.open {
            self.sounds.push(Cue::ScreenWhooshIn);
        } else if open {
            let side = matches!(self.screen, Screen::Setup(_));
            let cursor = place != (self.main, self.options, self.row, self.answer);
            let left = screen != self.screen || shut;
            let cue = crate::hud_sound::menu_cue(&nav, left, cursor, values != self.values, side);
            self.sounds.extend(cue);
            // A confirmation is a `ScreenYesNo` popup over the menu.
            let popup = |open: bool, screen: Screen| {
                open && matches!(screen, Screen::Confirm(_) | Screen::RetireChoice | Screen::Told)
            };
            self.sounds.extend(crate::hud_sound::overlay_cue(popup(open, screen), popup(self.open && !shut, self.screen)));
            if shut {
                self.sounds.push(Cue::ScreenWhooshOut);
            }
        }
        command
    }

    fn navigate(&mut self, nav: Nav) -> Option<Command> {
        if self.darken.is_some() {
            return None;
        }
        if !self.open {
            if nav.pause {
                self.open = true;
                self.screen = Screen::Main;
                self.main = 0;
                return Some(Command::Open);
            }
            return None;
        }
        // Keyboard Escape is both Pause and Menu Back: one step back.
        let back = nav.back || nav.pause;
        let wrap = |i: usize, n: usize, up: bool| if up { (i + n - 1) % n } else { (i + 1) % n };
        match self.screen {
            Screen::Main => {
                let buttons = self.buttons();
                if back {
                    self.close();
                    return Some(Command::Resume);
                }
                if nav.up || nav.down {
                    self.main = wrap(self.main, buttons.len(), nav.up);
                }
                if nav.button3 && self.can_reset {
                    self.confirm(Confirm::ResetCar);
                    return None;
                }
                if !nav.select {
                    return None;
                }
                let b = buttons[self.main];
                if !available(b.link) {
                    return Some(Command::Unavailable(b.string));
                }
                match b.link {
                    Link::Back => {
                        self.close();
                        return Some(Command::Resume);
                    }
                    Link::Restart => self.confirm(Confirm::Restart),
                    Link::Settings => {
                        self.screen = Screen::Options;
                        self.options = 0;
                    }
                    Link::RetireRace if self.can_retire_event => {
                        self.screen = Screen::RetireChoice;
                        self.answer = 0;
                    }
                    Link::RetireRace => self.confirm(Confirm::RetireRace),
                    Link::QuitToGarage => self.confirm(Confirm::Exit),
                    Link::SponsorObjectives => self.screen = Screen::Sponsors,
                    Link::Exit => self.confirm(Confirm::FinishTestDrive),
                    Link::InstantReplay => return Some(Command::InstantReplay),
                    Link::GhostCar => {}
                }
                None
            }
            Screen::Sponsors => {
                if back {
                    self.screen = Screen::Main;
                }
                None
            }
            Screen::RetireChoice => {
                if back {
                    self.screen = Screen::Main;
                } else {
                    if nav.left || nav.right || nav.up || nav.down {
                        self.answer = 1 - self.answer;
                    }
                    if nav.select {
                        let confirm = if self.answer == 0 { Confirm::RetireRace } else { Confirm::RetireEvent };
                        self.confirm(confirm);
                    }
                }
                None
            }
            Screen::Confirm(confirm) => {
                if nav.left || nav.right || nav.up || nav.down {
                    self.answer = 1 - self.answer;
                }
                if back || (nav.select && self.answer == 0) {
                    self.screen = Screen::Main;
                    return None;
                }
                if !nav.select {
                    return None;
                }
                if confirm == Confirm::Restart {
                    self.darken = Some(0.);
                    return Some(Command::Restart);
                }
                self.close();
                Some(match confirm {
                    Confirm::Restart => Command::Restart,
                    Confirm::RetireRace => Command::RetireRace,
                    Confirm::RetireEvent => Command::RetireEvent,
                    Confirm::FinishTestDrive => Command::Exit,
                    Confirm::Exit => Command::QuitToGarage,
                    Confirm::ResetCar => Command::ResetCar,
                })
            }
            Screen::Options => {
                let setups = self.setups();
                if back && self.standalone {
                    self.close();
                    return None;
                }
                if back {
                    self.screen = Screen::Main;
                    return None;
                }
                if nav.up || nav.down {
                    self.options = wrap(self.options, setups.len() + usize::from(self.settings_item), nav.up);
                }
                if nav.select && self.options == setups.len() {
                    return Some(Command::PcSettings);
                }
                if nav.select {
                    self.screen = Screen::Setup(setups[self.options]);
                    self.row = 0;
                    self.undo = self.values;
                }
                None
            }
            Screen::Told => {
                if back || nav.select {
                    self.screen = Screen::Options;
                }
                None
            }
            Screen::Setup(setup) => {
                let rows = fields(setup);
                if back {
                    self.told = self.waiting(setup);
                    self.screen = if self.told.is_empty() { Screen::Options } else { Screen::Told };
                    if self.alone {
                        self.close();
                    }
                    return Some(Command::Save(self.values, setup == Setup::Advanced));
                }
                if nav.button3 && self.values != self.undo {
                    self.values = self.undo;
                    return Some(Command::Apply(self.values));
                }
                if nav.up || nav.down {
                    self.row = wrap(self.row, rows.len(), nav.up);
                }
                if !(nav.left || nav.right) {
                    return None;
                }
                let before = self.values;
                change(&mut self.values, rows[self.row].1, nav.right);
                (self.values != before).then_some(Command::Apply(self.values))
            }
        }
    }

    /// The rows of `setup` changed since it was opened that the running race
    /// does not follow; none in the main menu, whose next race has them.
    fn waiting(&self, setup: Setup) -> Vec<Field> {
        use crate::voice_out;
        let (now, before) = (&self.values, &self.undo);
        let headphones = now.speakers != voice_out::Speakers::Mono
            && voice_out::output_layout() == grid_tools::speaker_pan::Layout::Stereo;
        fields(setup)
            .iter()
            .map(|row| row.1)
            .filter(|field| {
                !self.standalone
                    && match field {
                        Field::Speakers => now.speakers != before.speakers && now.speakers != voice_out::Speakers::applied(),
                        Field::Hrtf => now.hrtf != before.hrtf && now.hrtf != voice_out::headphones() && headphones,
                        _ => false,
                    }
            })
            .collect()
    }

    fn confirm(&mut self, confirm: Confirm) {
        self.screen = Screen::Confirm(confirm);
        self.answer = 1;
    }
}

fn step_percent(v: u8, step: u8, up: bool, lo: u8, hi: u8) -> u8 {
    if up {
        v.saturating_add(step).min(hi)
    } else {
        v.saturating_sub(step).max(lo)
    }
}

/// Takes `field`'s value from `from` (PC Settings' Undo and reset to
/// default).
pub(crate) fn copy(to: &mut Options, field: Field, from: &Options) {
    match field {
        Field::Effects => to.effects = from.effects,
        Field::Speech => to.speech = from.speech,
        Field::Music => to.music = from.music,
        Field::LapTimer => to.lap_timer = from.lap_timer,
        Field::Position => to.position = from.position,
        Field::MiniMap => to.minimap = from.minimap,
        Field::Dials => to.dials = from.dials,
        Field::SpeedUnit => to.mph = from.mph,
        Field::HudScale => to.hud.scale = from.hud.scale,
        Field::HudMarginX => to.hud.margin_x = from.hud.margin_x,
        Field::HudMarginY => to.hud.margin_y = from.hud.margin_y,
        Field::DriftMeter => to.drift_meter_all = from.drift_meter_all,
        Field::HeatDisplay => to.heat_display = from.heat_display,
        Field::RealisticTyres => to.heat.tyres = from.heat.tyres,
        Field::RealisticBrakes => to.heat.brakes = from.heat.brakes,
        Field::CornerLight => to.corner_light = from.corner_light,
        Field::RivalArrows => to.rival_arrows = from.rival_arrows,
        Field::Tune(group, which) => to.tunes[group][which] = from.tunes[group][which],
        Field::Linearity => to.linearity = from.linearity,
        Field::Speakers => to.speakers = from.speakers,
        Field::Hrtf => to.hrtf = from.hrtf,
        Field::ExtraDamage => to.extra_damage = from.extra_damage,
        Field::RaceMusic => to.race_music = from.race_music,
        Field::ExtraContent => to.extra_content = from.extra_content,
        Field::Voices => to.voices = from.voices,
        Field::AudioName => to.audio_name = from.audio_name,
        Field::Nationality => to.nationality = from.nationality,
        Field::MultiTurn => {}
    }
}

/// `field`'s language id, or the port's own label.
pub(crate) fn label(field: Field) -> &'static str {
    let rows = SOUND_ROWS.iter().chain(&SCREEN).chain(&HUD).chain(&REALISM).chain(&CONTENT).chain(&VOICES).chain(&PLAYER).chain(&ADVANCED);
    rows.into_iter().find(|r| r.1 == field).map_or("", |r| r.0)
}

/// `field`'s help line in PC Settings (AUTHORED).
/// When a change of the option takes effect (voice_out.rs sets the output up
/// once, before a race's first voice).
pub(crate) fn applies(field: Field) -> Applies {
    match field {
        Field::Speakers | Field::Hrtf | Field::Voices | Field::AudioName => Applies::NextRace,
        Field::RealisticTyres | Field::RealisticBrakes => Applies::NextRace,
        Field::ExtraContent => Applies::Restart,
        _ => Applies::Now,
    }
}

pub(crate) fn help(field: Field) -> &'static str {
    match field {
        Field::Effects => "Engines, tyres, collisions and menu sounds.",
        Field::Speech => "Race engineer, team mate and announcer.",
        Field::Music => "Music in the menus, races and replays.",
        Field::RaceMusic => "Which races have music. Key events: the career's head-to-heads and the races that can earn a licence or your own team.",
        Field::Speakers => "The speaker layout the race is mixed for. Auto: what the system reports.",
        Field::Hrtf => "Places sounds around you on headphones. Needs a stereo output.",
        Field::ExtraDamage => "Scraping parts, flat tyres and a duller tyre burst. Off: as in the original.",
        Field::ExtraContent => {
            "What DRIG offers beyond the original game."
        }
        Field::Voices => "The language of the race engineer, the announcer and the career's guide. Auto: the language of your game.",
        Field::AudioName => "What the engineer and the guide call you. Auto: your own name if they can say it, else Jack in English.",
        Field::Nationality => {
            "Your flag, and the career's money in pounds, dollars or euros. A new choice also sets the speed unit."
        }
        Field::LapTimer => "The lap and its times.",
        Field::Position => "Your place in the race.",
        Field::MiniMap => "The small map of the track.",
        Field::Dials => "Speed, gear and revs.",
        Field::SpeedUnit => "Miles or kilometres per hour.",
        Field::HudScale => "How large the race display is; 100% is the original. It grows as far as there is room.",
        Field::HudMarginX => "The race display's distance from the left and right edges of the screen: at 0% it touches them.",
        Field::HudMarginY => "The race display's distance from the top and bottom edges of the screen: at 0% it touches them.",
        Field::HeatDisplay => "Tyres and brakes by colour: blue is cold, light is right, yellow and red are too hot.",
        Field::RealisticTyres => "Cold and overheated tyres grip less, for you and your rivals. In a race for two the host chooses. Off: as in the original.",
        Field::RealisticBrakes => "Brakes weaken when they overheat, for you and your rivals. In a race for two the host chooses. Off: as in the original.",
        Field::DriftMeter => "Your drift angle in drift events. Original views: only from the bumper and the bonnet.",
        Field::CornerLight => "The lamp beside the map. Original: red when you are too fast for the corner. Three colours: also green and yellow.",
        Field::RivalArrows => "Arrows at the edge of the screen that point at very close rivals you cannot see. Red: about to touch.",
        Field::Tune(..) | Field::Linearity | Field::MultiTurn => "",
    }
}

/// `field`'s value as text.
pub(crate) fn value(values: &Options, field: Field, labels: &Labels) -> String {
    let on = |b: bool| labels.get(if b { "on_off_on" } else { "on_off_off" }).to_owned();
    match field {
        Field::Effects => format!("{}%", values.effects),
        Field::Speech => format!("{}%", values.speech),
        Field::Music => format!("{}%", values.music),
        Field::Linearity => format!("{}%", values.linearity),
        Field::Tune(group, which) => format!("{}%", values.tunes[group][which]),
        Field::LapTimer => on(values.lap_timer),
        Field::Position => on(values.position),
        Field::MiniMap => on(values.minimap),
        Field::Dials => on(values.dials),
        Field::SpeedUnit => labels.get(if values.mph { "mph" } else { "kph" }).to_owned(),
        Field::HudScale => format!("{}%", values.hud.scale),
        Field::HudMarginX => values.hud.margin_x.label(Margin::SIDE),
        Field::HudMarginY => values.hud.margin_y.label(Margin::END),
        Field::HeatDisplay => on(values.heat_display),
        Field::RealisticTyres => on(values.heat.tyres),
        Field::RealisticBrakes => on(values.heat.brakes),
        Field::DriftMeter => if values.drift_meter_all { "All views" } else { "Original views" }.into(),
        Field::CornerLight => match values.corner_light {
            crate::corner_light::CornerLight::Original => "Original".into(),
            crate::corner_light::CornerLight::Colours => "Three colours".into(),
            crate::corner_light::CornerLight::Off => on(false),
        },
        Field::RivalArrows => on(values.rival_arrows),
        Field::Speakers => values.speakers.label().into(),
        Field::Hrtf => on(values.hrtf),
        Field::ExtraDamage => on(values.extra_damage),
        Field::RaceMusic => {
            use grid_tools::music::Mode;
            let id = match values.race_music {
                Mode::Off => "soundsetup_race_music_off",
                Mode::KeyEvents => "soundsetup_race_music_key_races",
                Mode::On => "soundsetup_race_music_on",
            };
            labels.get(id).to_owned()
        }
        Field::ExtraContent => match values.extra_content {
            Content::Off => "Original game".into(),
            Content::Packs => "Packs only".into(),
            Content::All => "Packs and cut content".into(),
        },
        Field::Voices => crate::voice_choice::voices_label(values.voices),
        Field::AudioName => crate::voice_choice::name_label(values.voices, values.audio_name, labels.get("on_off_off")),
        Field::Nationality => values.nationality.map_or_else(
            || "Not chosen".into(),
            |name| {
                let key = format!("db_{name}");
                let text = labels.get(&key);
                if text == key { name.to_owned() } else { text.trim().to_owned() }
            },
        ),
        Field::MultiTurn => "--".into(),
    }
}

/// `field`'s place on its slider, 0..1; `None` for a row without one.
pub(crate) fn slider(values: &Options, field: Field) -> Option<f32> {
    let percent = match field {
        Field::Effects => values.effects,
        Field::Speech => values.speech,
        Field::Music => values.music,
        Field::Linearity => values.linearity,
        Field::Tune(group, which) => values.tunes[group][which],
        Field::HudScale | Field::HudMarginX | Field::HudMarginY => {
            // "Original (8%)" needs the slider's room.
            if on_original(&values.hud, field) {
                return None;
            }
            let (value, range, _) = hud_value(&values.hud, field)?;
            return Some(f32::from(value - range.start()) / f32::from(range.end() - range.start()));
        }
        _ => return None,
    };
    Some(f32::from(percent) / 100.)
}

/// A HUD row's value, its range and its step; a margin's value is its place
/// in the row of choices.
fn hud_value(hud: &HudLayout, field: Field) -> Option<(u8, std::ops::RangeInclusive<u8>, u8)> {
    use crate::hud_layout::{SCALE, SCALE_STEP};
    match field {
        Field::HudScale => Some((hud.scale, SCALE, SCALE_STEP)),
        Field::HudMarginX => Some((hud.margin_x.step(Margin::SIDE), 0..=Margin::LAST, 1)),
        Field::HudMarginY => Some((hud.margin_y.step(Margin::END), 0..=Margin::LAST, 1)),
        _ => None,
    }
}

fn set_hud(hud: &mut HudLayout, field: Field, value: u8) {
    match field {
        Field::HudScale => hud.scale = value,
        Field::HudMarginX => hud.margin_x = Margin::at_step(value, Margin::SIDE),
        Field::HudMarginY => hud.margin_y = Margin::at_step(value, Margin::END),
        _ => {}
    }
}

/// The row is a margin at the original's distances.
fn on_original(hud: &HudLayout, field: Field) -> bool {
    match field {
        Field::HudMarginX => hud.margin_x == Margin::Original,
        Field::HudMarginY => hud.margin_y == Margin::Original,
        _ => false,
    }
}

/// Puts `field`'s slider at `at` (0..1), on its nearest step.
pub(crate) fn slide(values: &mut Options, field: Field, at: f32) {
    let on_step = |step: u8| (at.clamp(0., 1.) * 100. / f32::from(step)).round() as u8 * step;
    match field {
        Field::Effects => values.effects = on_step(VOLUME_STEP),
        Field::Speech => values.speech = on_step(VOLUME_STEP),
        Field::Music => values.music = on_step(VOLUME_STEP),
        Field::Linearity => values.linearity = on_step(TUNE_STEP),
        Field::Tune(group, which) => {
            let [dz, sat] = values.tunes[group];
            // As `change`: a dead zone stays below its saturation.
            values.tunes[group] = if which == 0 {
                [on_step(TUNE_STEP).min(sat.saturating_sub(TUNE_STEP)), sat]
            } else {
                [dz, on_step(TUNE_STEP).max((dz + TUNE_STEP).min(100))]
            };
        }
        Field::HudScale | Field::HudMarginX | Field::HudMarginY => {
            if let Some((_, range, step)) = hud_value(&values.hud, field) {
                let steps = (at.clamp(0., 1.) * f32::from(range.end() - range.start()) / f32::from(step)).round() as u8;
                let value = range.start() + steps * step;
                set_hud(&mut values.hud, field, value);
                // The slider would vanish under the pointer there.
                if on_original(&values.hud, field) {
                    set_hud(&mut values.hud, field, value + 1);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn change(values: &mut Options, field: Field, up: bool) {
    match field {
        Field::Effects => values.effects = step_percent(values.effects, VOLUME_STEP, up, 0, 100),
        // Combo boxes wrap (`wrap="true"`): left and right both toggle.
        Field::LapTimer => values.lap_timer = !values.lap_timer,
        Field::Position => values.position = !values.position,
        Field::MiniMap => values.minimap = !values.minimap,
        Field::Dials => values.dials = !values.dials,
        Field::SpeedUnit => values.mph = !values.mph,
        Field::DriftMeter => values.drift_meter_all = !values.drift_meter_all,
        Field::HeatDisplay => values.heat_display = !values.heat_display,
        Field::RealisticTyres => values.heat.tyres = !values.heat.tyres,
        Field::RealisticBrakes => values.heat.brakes = !values.heat.brakes,
        Field::CornerLight => values.corner_light = values.corner_light.next(up),
        Field::RivalArrows => values.rival_arrows = !values.rival_arrows,
        Field::HudScale | Field::HudMarginX | Field::HudMarginY => {
            if let Some((value, range, step)) = hud_value(&values.hud, field) {
                set_hud(&mut values.hud, field, step_percent(value, step, up, *range.start(), *range.end()));
            }
        }
        Field::Tune(group, which) => {
            let [dz, sat] = values.tunes[group];
            // A dead zone must stay below its saturation (Advanced Controls).
            values.tunes[group] = if which == 0 {
                [step_percent(dz, TUNE_STEP, up, 0, sat - TUNE_STEP), sat]
            } else {
                [dz, step_percent(sat, TUNE_STEP, up, dz + TUNE_STEP, 100)]
            };
        }
        Field::Speech => values.speech = step_percent(values.speech, VOLUME_STEP, up, 0, 100),
        Field::Music => values.music = step_percent(values.music, VOLUME_STEP, up, 0, 100),
        // 20 steps, as the option's integer slider (`wheelLinearity` /20) [D].
        Field::Linearity => values.linearity = step_percent(values.linearity, TUNE_STEP, up, 0, 100),
        Field::Hrtf => values.hrtf = !values.hrtf,
        Field::ExtraDamage => values.extra_damage = !values.extra_damage,
        Field::RaceMusic => {
            let modes = grid_tools::music::Mode::ALL;
            let at = modes.iter().position(|m| *m == values.race_music).unwrap_or(0);
            values.race_music = modes[(at + if up { 1 } else { modes.len() - 1 }) % modes.len()];
        }
        Field::ExtraContent => {
            let at = Content::ALL.iter().position(|c| *c == values.extra_content).unwrap_or(0);
            values.extra_content = Content::ALL[(at + if up { 1 } else { Content::ALL.len() - 1 }) % Content::ALL.len()];
        }
        Field::Voices => values.voices = crate::voice_choice::step_voices(values.voices, up),
        Field::AudioName => values.audio_name = crate::voice_choice::step_name(values.voices, values.audio_name, up),
        Field::Nationality => {
            let nation = crate::nationality::step(values.nationality, up);
            values.nationality = nation.map(|n| n.key.as_str());
            // As the original's setter (0x4C7C60) [D].
            if let Some(nation) = nation {
                values.mph = nation.imperial;
            }
        }
        Field::Speakers => values.speakers = values.speakers.step(up),
        Field::MultiTurn => {}
    }
}

/// Held direction repeat: first repeat after 0.35 s, then every 0.15 s
/// (`<RepeatRateSetting delay="0.35" rate="0.15">`) [D].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Repeat {
    held: Option<usize>,
    next: f32,
}

const REPEAT_DELAY: f32 = 0.35;
const REPEAT_RATE: f32 = 0.15;

impl Repeat {
    /// `down[i]` is whether direction i is held; returns the edges to act on.
    fn update(&mut self, down: [bool; 4], dt: f32) -> [bool; 4] {
        let mut out = [false; 4];
        let held = down.iter().position(|&d| d);
        if held != self.held {
            self.held = held;
            self.next = REPEAT_DELAY;
            if let Some(i) = held {
                out[i] = true;
            }
        } else if let Some(i) = held {
            // One long frame is no held key.
            self.next -= dt.min(0.1);
            if self.next <= 0. {
                self.next += REPEAT_RATE;
                out[i] = true;
            }
        }
        out
    }
}

/// Nav from the input layer's actions (keyboard and pad alike).
pub(crate) fn nav(actions: &Actions, repeat: &mut Repeat, dt: f32) -> Nav {
    use Action::*;
    let [up, down, left, right] = repeat.update(
        [MenuUp, MenuDown, MenuLeft, MenuRight].map(|a| actions.down(a)),
        dt,
    );
    Nav {
        pause: actions.pressed(Pause),
        up,
        down,
        left,
        right,
        select: actions.pressed(MenuSelect),
        back: actions.pressed(MenuBack),
        button3: actions.pressed(MenuButton3),
        button4: actions.pressed(MenuButton4),
        button6: actions.pressed(MenuButton6),
    }
}

/// UI text for the menu (the user's own language table; ids as fallback).
#[derive(Resource, Default)]
pub struct Labels(pub Option<Language>);

impl Labels {
    pub fn load(root: &std::path::Path) -> Self {
        crate::voice_choice::set_root(root);
        let path = root.join("language").join("language_eng.lng");
        match grid_formats::game_fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| grid_formats::language::read(&b).map_err(|e| e.to_string()))
        {
            Ok(mut language) => {
                grid_tools::extra_content::add_texts(root, "eng", &mut language);
                Self(Some(language))
            }
            Err(error) => {
                warn!("Menu labels unavailable, showing string ids: {error}");
                Self(None)
            }
        }
    }

    pub fn get<'a>(&'a self, id: &'a str) -> &'a str {
        self.0.as_ref().and_then(|l| l.get(id)).unwrap_or(id).trim()
    }
}

/// What the panel shows: title, subtitle, rows (text, value, enabled,
/// selected) and the buttons that work here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub subtitle: String,
    pub rows: Vec<(String, String, bool, bool)>,
    pub prompts: Vec<Prompt>,
    /// A help line of the screen's own (event_menu.rs).
    pub help: String,
}

impl PauseMenu {
    pub fn view(&self, labels: &Labels) -> View {
        let l = |id: &str| labels.get(id).to_owned();
        let mut view = View::default();
        // Overlay info items [D]: select, back = "Back", button3 = "Reset Vehicle".
        let prompts = |select: bool, back: &str, button3: Option<&str>| {
            let mut prompts = Vec::new();
            if select {
                prompts.push(Prompt::new(Key::Select, l("default_buttontext_select")));
            }
            prompts.push(Prompt::new(Key::Back, l(back)));
            prompts.extend(button3.map(|id| Prompt::new(Key::Button3, l(id))));
            prompts
        };
        match self.screen {
            Screen::Main => {
                view.title = l("pause_mainmenu_screen_title");
                view.rows = self
                    .buttons()
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        (
                            l(b.string),
                            String::new(),
                            available(b.link),
                            i == self.main,
                        )
                    })
                    .collect();
                view.prompts = prompts(
                    true,
                    "pause_return_to_race",
                    self.can_reset.then_some("pause_reset_to_track"),
                );
            }
            Screen::RetireChoice | Screen::Confirm(_) => {
                let (title, subtitle, choices) = match self.screen {
                    Screen::Confirm(confirm) => {
                        let (title, subtitle) = confirm.strings(self.variant);
                        (title, subtitle, ["overlay_popup_generic_decline", "overlay_popup_generic_accept"])
                    }
                    _ => ("select_retire_type_title", "select_retire_type_subtitle",
                        ["pause_mainmenu_button_retire_race", "pause_mainmenu_button_retire_event"]),
                };
                view.title = l(title);
                view.subtitle = l(subtitle);
                view.rows = choices.iter()
                .enumerate()
                .map(|(i, id)| (l(id), String::new(), true, i == self.answer))
                .collect();
                view.prompts = prompts(true, "default_buttontext_back", None);
            }
            Screen::Sponsors => {
                view.title = l("pause_sponsor_objectives_screen_title");
                // The original scrolls its list; the panel holds every slot.
                view.rows = self
                    .sponsors
                    .iter()
                    .flatten()
                    .map(|s| {
                        let kind = l(if s.major { "pause_sponsor_objectives_major" } else { "pause_sponsor_objectives_minor" });
                        (format!("{} ({kind})", s.name), s.objective.clone(), true, false)
                    })
                    .collect();
                view.prompts = prompts(false, "default_buttontext_back", None);
            }
            // [`PauseMenu::page`] makes it.
            Screen::Told => {}
            Screen::Options => {
                view.title = l("pause_options_screen_title");
                view.rows = self
                    .setups()
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let id = match s {
                            Setup::Sound => "pause_options_sound_button_title",
                            Setup::Screen => "pause_options_osd_button_title",
                            Setup::Advanced => "controllerSetup_advancedSetup",
                        };
                        (l(id), String::new(), true, i == self.options)
                    })
                    .collect();
                if self.settings_item {
                    let chosen = self.options == view.rows.len();
                    view.rows.push((crate::pc_settings::TITLE.into(), String::new(), true, chosen));
                }
                view.prompts = prompts(true, "default_buttontext_back", None);
            }
            Screen::Setup(setup) => {
                view.title = l(match setup {
                    Setup::Sound => "sound_setup_screen_title",
                    Setup::Screen => "osd_setup_screen_title",
                    Setup::Advanced => "controllerSetup_advancedSetup",
                });
                let v = &self.values;
                view.rows = fields(setup)
                    .iter()
                    .enumerate()
                    .map(|(i, (id, field))| {
                        let value = match field {
                            Field::Hrtf => hrtf_value(v.hrtf, v.speakers, value(v, Field::Hrtf, labels)),
                            field => value(v, *field, labels),
                        };
                        let enabled = *field != Field::MultiTurn;
                        (
                            l(id),
                            value,
                            enabled,
                            i == self.row,
                        )
                    })
                    .collect();
                view.prompts = vec![
                    Prompt::new(Key::Back, l("default_buttontext_back")),
                    Prompt::new(Key::Button3, l("default_buttontext_undo")),
                ];
            }
        }
        view
    }

    /// The view as the shared panel shows it.
    pub fn page(&self, labels: &Labels) -> Page {
        if self.screen == Screen::Told {
            let names: Vec<String> = self.told.iter().map(|f| labels.get(label(*f)).to_owned()).collect();
            let text = Applies::NextRace.told(&names).unwrap_or_default();
            return Page::message(labels.get("sound_setup_screen_title").to_owned(), text, labels);
        }
        let view = self.view(labels);
        let fields: &[(&str, Field)] = match self.screen {
            Screen::Setup(setup) => fields(setup),
            _ => &[],
        };
        let selectable = self.screen != Screen::Sponsors;
        Page {
            title: view.title,
            question: view.subtitle,
            lines: view
                .rows
                .into_iter()
                .enumerate()
                .map(|(i, (label, value, enabled, selected))| Line {
                    kind: match fields.get(i) {
                        Some((_, field)) => slider(&self.values, *field).map_or(Kind::Choice, Kind::Slider),
                        None if selectable => Kind::Button,
                        None => Kind::Info,
                    },
                    label,
                    value,
                    marks: Vec::new(),
                    applies: fields.get(i).map_or(Applies::Now, |(_, field)| applies(*field)),
                    enabled,
                    selected,
                    selectable,
                })
                .collect(),
            prompts: view.prompts,
            wide: !fields.is_empty() || !selectable,
            metal: fields.is_empty() && selectable && !matches!(self.screen, Screen::Confirm(_)),
            popup: matches!(self.screen, Screen::Confirm(_)),
            ..default()
        }
    }

    /// The pointer chose a line (row 425).
    fn point(&mut self, line: usize) {
        let row = match self.screen {
            Screen::Main => &mut self.main,
            Screen::Options => &mut self.options,
            Screen::Setup(_) => &mut self.row,
            Screen::RetireChoice | Screen::Confirm(_) => &mut self.answer,
            Screen::Sponsors | Screen::Told => return,
        };
        if std::mem::replace(row, line) != line {
            self.sounds.push(grid_tools::hud_audio::Cue::UdlrMove);
        }
    }

    /// One frame of the pointer, then of the keys and pad with its clicks.
    fn take(&mut self, pointed: &Pointed, nav: Nav, actions: &mut Actions) -> Option<Command> {
        let nav = pointed.merge(nav, actions);
        if !self.open || self.darken.is_some() {
            return self.step(nav);
        }
        if let Some(line) = pointed.line {
            self.point(line);
        }
        let before = self.values;
        if let (Some(at), Screen::Setup(setup)) = (pointed.fraction, self.screen) {
            slide(&mut self.values, fields(setup)[self.row].1, at);
        }
        let command = self.step(nav);
        if command.is_none() && self.values != before {
            self.sounds.push(grid_tools::hud_audio::Cue::ItemDiscrete);
            return Some(Command::Apply(self.values));
        }
        command
    }
}

/// The HRTF row's value: on/off, and why it cannot play (it needs a stereo output;
/// voice_out.rs).
fn hrtf_value(chosen: bool, speakers: crate::voice_out::Speakers, on: String) -> String {
    use grid_tools::speaker_pan::Layout;
    let note = if chosen && speakers == crate::voice_out::Speakers::Mono {
        " (not in mono)"
    } else if chosen && crate::voice_out::output_layout() != Layout::Stereo {
        " (stereo only)"
    } else {
        ""
    };
    format!("{on}{note}")
}

/// Initial option values from the settings and the input map.
pub fn initial_options(settings: &crate::settings::Settings, actions: Option<&Actions>) -> Options {
    let base = Options::default();
    let mut values = Options {
        effects: settings.sound_effects.unwrap_or(base.effects),
        speech: settings.sound_speech.unwrap_or(base.speech),
        music: settings.sound_music.unwrap_or(base.music),
        linearity: settings.assists().map_or(base.linearity, |a| {
            ((a.wheel_response / 2. + 0.5) * 100.).round().clamp(0., 100.) as u8
        }),
        lap_timer: settings.osd_lap_timer.unwrap_or(base.lap_timer),
        position: settings.osd_position.unwrap_or(base.position),
        mph: settings.osd_mph.unwrap_or(base.mph),
        minimap: settings.osd_minimap.unwrap_or(base.minimap),
        dials: settings.osd_dials.unwrap_or(base.dials),
        hud: HudLayout {
            scale: settings.osd_hud_scale.unwrap_or(base.hud.scale),
            margin_x: settings.osd_hud_margin_x.unwrap_or(base.hud.margin_x),
            margin_y: settings.osd_hud_margin_y.unwrap_or(base.hud.margin_y),
        },
        drift_meter_all: settings.osd_drift_meter_all.unwrap_or(base.drift_meter_all),
        heat_display: settings.osd_heat_display.unwrap_or(base.heat_display),
        heat: settings.heat,
        corner_light: settings.osd_corner_light.unwrap_or(base.corner_light),
        rival_arrows: settings.osd_rival_arrows.unwrap_or(base.rival_arrows),
        hrtf: settings.sound_hrtf.unwrap_or(base.hrtf),
        extra_damage: settings.sound_extra_damage.unwrap_or(base.extra_damage),
        race_music: settings.sound_race_music.unwrap_or(base.race_music),
        extra_content: settings.extra_content.unwrap_or(base.extra_content),
        voices: settings.speech_language,
        audio_name: settings.audio_name,
        nationality: settings.nationality.as_deref().map(crate::nationality::name),
        speakers: settings
            .sound_speakers
            .as_deref()
            .and_then(crate::voice_out::Speakers::parse)
            .unwrap_or(base.speakers),
        ..base
    };
    if let Some(actions) = actions {
        for (group, action) in [Action::SteerLeft, Action::Accelerate, Action::Brake]
            .into_iter()
            .enumerate()
        {
            if let Some(c) = actions.calibration(action) {
                let percent = |x: f32| (x * 100.).round().clamp(0., 100.) as u8;
                values.tunes[group] = [percent(c.dead_zone), percent(c.saturation)];
            }
        }
    }
    values
}

pub fn install(app: &mut App, menu: PauseMenu, labels: Labels) {
    app.insert_resource(menu)
        .insert_resource(labels)
        .add_systems(Update, update.before(crate::drive_actions))
        .add_systems(Update, (spawn_veil, present, veil).chain().after(update))
        .add_systems(Update, pause_bloom.after(update));
    crate::menu_panel::install(app, Owner::Pause);
}

/// The main menu's Options (row 411): the pause menu's Options list with
/// its Sound, Screen and Advanced screens and then PC Settings, the front
/// end's screens ([`crate::front_end::install_options`], which must be
/// installed first). The menu asks for it with
/// [`crate::front_end::FrontEnd::ask_options_list`]. The settings are saved
/// as in the pause menu and apply at the next race.
pub fn install_menu_options(app: &mut App, menu: PauseMenu) {
    let mut menu = menu;
    menu.save_to = Some(crate::settings::data_dir().join("settings.ini"));
    app.insert_resource(menu).add_systems(
        Update,
        (menu_options_update, present)
            .chain()
            .after(crate::front_end::options_update)
            .in_set(crate::front_end::OptionsMenu),
    );
    crate::menu_panel::install(app, Owner::Pause);
}

/// Input of the main menu's Options list. The frame the main menu asks
/// for it only opens it (its Select asked); while PC Settings is up, and on
/// the frame its Back closes it, the list takes no input.
fn menu_options_update(
    mut menu: ResMut<PauseMenu>,
    mut front: ResMut<crate::front_end::FrontEnd>,
    mut actions: ResMut<Actions>,
    time: Option<Res<Time<Real>>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    mut was_open: Local<bool>,
    mut pointer: Pointer,
) {
    let pointed = pointer.read(Owner::Pause);
    if !menu.open {
        // Closed (by its Back or from outside): the main menu has the input again.
        if std::mem::take(&mut *was_open) {
            front.options_list = false;
            return;
        }
        if front.options_list {
            *was_open = true;
            match front.setup.take() {
                Some(setup) => menu.open_setup(setup),
                None => menu.open_options(),
            }
            crate::hud_sound::drain(&mut menu.sounds, sink.as_deref());
            log_line!("drive_menu version=1 action=options_list");
        }
        return;
    }
    if menu.settings_waits(front.open) {
        return;
    }
    let dt = time.map_or(0., |t| t.delta_secs());
    let mut repeat = menu.repeat;
    let mut nav = nav(&actions, &mut repeat, dt);
    menu.repeat = repeat;
    nav.pause = false;
    let command = menu.take(&pointed, nav, &mut actions);
    crate::hud_sound::drain(&mut menu.sounds, sink.as_deref());
    match command {
        Some(Command::PcSettings) => {
            front.open_settings();
            menu.settings_open = true;
        }
        Some(Command::Apply(values)) => apply_tunes(&mut actions, &values),
        Some(Command::Save(values, tunes)) => {
            if let Some(path) = &menu.save_to {
                match crate::settings::save_options(path, &values, tunes) {
                    Ok(()) => log_line!("drive_menu version=1 action=save tunes={tunes} path={}", path.display()),
                    Err(error) => log_line!("drive_menu version=1 action=save_failed error={error:?}"),
                }
            }
        }
        _ => {}
    }
    front.options_list = menu.open;
    *was_open = menu.open;
}

/// The pause effect keeps the race's look and overrides `FinalMix`
/// `bloomAmount` to 0.4 [D frontend/persistentdatarender.xml
/// `pause_post_process`, over the race's 1.0 in postprocess/effects.xml
/// `Effect_0000`]; `pause_increase_blur` reaches it in 0.3 s and
/// `pause_decrease_blur` returns in 0.29 s [D flow.bin, states.bin]. Ported
/// as a factor on the camera's bloom, linear in time [I]. Its ToneMapFast
/// override needs the original tone map (backlog row 77).
const PAUSE_BLOOM: f32 = 0.4;
const PAUSE_IN: f32 = 0.3;
const PAUSE_OUT: f32 = 0.29;

/// Restart's Yes runs `restart_darken`: a waypoint to `fepause_restart` in
/// 0.1 s, then `restart_overlay_hide` and `closed_shutters_restart` [D
/// flow.bin, states.bin]. `restart_post_process` sets that effect's
/// ColourBalance `contrast` to 0.15 [D frontend/persistentdatarender.xml],
/// and the final merge multiplies its colour by `contrast` before
/// `brightness` (CheapFinalMerge `mad r0.xyz, r0, c6.x, c8.x`,
/// docs/ORIGINAL_POSTPROCESS.md) [D]. The race's own contrast is taken as 1
/// (DRIG's grade is AUTHORED, backlog row 77) and the waypoint as linear in
/// real time [I].
const RESTART_DARKEN: f32 = 0.1;
const RESTART_CONTRAST: f32 = 0.15;

/// Alpha of a black veil that scales the picture's displayed values by the
/// contrast `share` of the way from 1 to [`RESTART_CONTRAST`]. The UI blends
/// in linear light, so the displayed factor k needs alpha 1 − k^2.2 [I: the
/// original multiplies display values; 2.2 approximates sRGB].
fn restart_veil(share: f32) -> f32 {
    let k = 1. + (RESTART_CONTRAST - 1.) * share.clamp(0., 1.);
    1. - k.powf(2.2)
}

/// How far the pause effect is in (0 = race, 1 = paused) after `dt` seconds;
/// behind a post-race board it is there at once.
pub(crate) fn pause_share(share: f32, open: bool, board: bool, dt: f32) -> f32 {
    if board {
        1.
    } else if open {
        (share + dt / PAUSE_IN).min(1.)
    } else {
        (share - dt / PAUSE_OUT).max(0.)
    }
}

/// A camera's bloom intensity without the pause effect.
#[derive(Component)]
struct RaceBloom(f32);

fn pause_bloom(
    menu: Res<PauseMenu>,
    (post, replay): (Option<Res<crate::post_race::PostRace>>, Option<Res<crate::replay::Replay>>),
    time: Res<Time<Real>>,
    mut share: Local<f32>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut bevy::post_process::bloom::Bloom, Option<&RaceBloom>)>,
) {
    let post = post.filter(|_| !replay.is_some_and(|replay| replay.owns_input()));
    let board = post.as_ref().is_some_and(|post| post.board_effect());
    let open = menu.open || post.is_some_and(|post| post.wreck_effect());
    let next = pause_share(*share, open, board, time.delta_secs());
    if next == *share && next == 0. {
        return;
    }
    *share = next;
    let factor = 1. + (PAUSE_BLOOM - 1.) * next;
    for (entity, mut bloom, race) in &mut cameras {
        let base = match race {
            Some(race) => race.0,
            None => {
                commands.entity(entity).insert(RaceBloom(bloom.intensity));
                bloom.intensity
            }
        };
        bloom.intensity = base * factor;
    }
}

/// Applies the advanced controls to every steering, accelerate and brake binding.
fn apply_tunes(actions: &mut Actions, values: &Options) {
    for (group, list) in [
        &[Action::SteerLeft, Action::SteerRight][..],
        &[Action::Accelerate],
        &[Action::Brake],
    ]
    .into_iter()
    .enumerate()
    {
        let [dz, sat] = values.tunes[group].map(|p| f32::from(p) / 100.);
        for &action in list {
            if let Err(error) = actions.calibrate(
                action,
                crate::input::Tune {
                    dead_zone: Some(dz),
                    saturation: Some(sat),
                },
            ) {
                warn!("advanced controls not applied: {error}");
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut menu: ResMut<PauseMenu>,
    mut driving: ResMut<crate::Driving>,
    mut actions: ResMut<Actions>,
    mut shifts: ResMut<ShiftQueue>,
    mut trial: Option<ResMut<crate::time_trial::Trial>>,
    (time, mut post, mut front, mut leave): (
        Option<Res<Time<Real>>>,
        Option<ResMut<crate::post_race::PostRace>>,
        Option<ResMut<crate::front_end::FrontEnd>>,
        crate::transition::Leave,
    ),
    mut replay: Option<ResMut<crate::replay::Replay>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
    result_path: Option<Res<crate::career_screen::ResultPath>>,
    mut touge: Option<ResMut<crate::touge_event::TougeEvent>>,
    mut drift: Option<ResMut<crate::drift_event::DriftEvent>>,
    mut script: Local<RestartScript>,
    mut pointer: Pointer,
) {
    let pointed = pointer.read(Owner::Pause);
    // A replay owns the input; after it the menu shows again. The front end
    // owns it before the race. Nothing more after leaving (the fade runs).
    if menu.settings_waits(front.as_ref().is_some_and(|f| f.open)) {
        return;
    }
    if replay.as_ref().is_some_and(|r| r.owns_input())
        || front.as_ref().is_some_and(|f| f.open)
        || leave.leaving()
    {
        return;
    }
    if menu.retiring {
        *shifts = ShiftQueue::default();
        if leave.overlay().is_none_or(|fade| fade.is_black()) {
            menu.close();
            log_line!(
                "drive_menu version=1 segment={} tick={} action=retire-race screen={:?}",
                driving.segment, driving.runtime.ticks, menu.screen
            );
            retire_player(&mut driving, trial.as_deref_mut());
            driving.paused = false;
            if let Some(post) = post.as_mut() {
                post.on_race_retirement(&mut driving, touge.as_deref_mut(), drift.as_deref_mut());
            }
            // A Midnight Touge leaves the event from the black.
            if !post.as_ref().is_some_and(|post| post.drift_gp || post.midnight)
                && let Some(fade) = leave.overlay()
            {
                fade.fade_to_clear(crate::transition::Speed::Normal, "retire_race_results");
            }
        }
        return;
    }
    // A restart from elsewhere (R) closes the menu.
    if menu.open && !driving.paused {
        menu.close();
    }
    // The post-race screens own the input; no pause over them.
    if post.as_ref().is_some_and(|p| p.active()) {
        return;
    }
    let (dt, now) = time.map_or((0., 0.), |t| (t.delta_secs(), t.elapsed_secs()));
    if let Some(due) = menu.darken_step(dt) {
        if due {
            log_line!(
                "drive_menu version=1 segment={} tick={} action=restart",
                driving.segment,
                driving.runtime.ticks
            );
            crate::touge_event::restart_event(
                &mut driving, trial.as_deref_mut(), post.as_deref(), touge.as_deref_mut(),
            );
        }
        *shifts = ShiftQueue::default();
        return;
    }
    let mut repeat = menu.repeat;
    let mut nav = nav(&actions, &mut repeat, dt);
    menu.repeat = repeat;
    script.drive(&mut menu, &mut nav, now);
    menu.settings_item = front.is_some();
    menu.can_retire_event = post.as_ref().is_some_and(|post| post.has_next_career_race())
        && result_path.as_ref().is_some_and(|path| path.has_next_round());
    let command = menu.take(&pointed, nav, &mut actions);
    // The window checker needs to distinguish an accepted press from its
    // release: a confirmation can use the same key that opened the popup.
    if menu.open {
        trace!(
            "pause_input screen={:?} focus={:?} neutral={}",
            menu.screen,
            menu.buttons()[menu.main].link,
            menu.repeat.held.is_none() && !actions.down(Action::MenuSelect)
        );
    }
    crate::hud_sound::drain(&mut menu.sounds, sink.as_deref());
    let Some(command) = command else {
        return;
    };
    let log = |action: &str| {
        log_line!(
            "drive_menu version=1 segment={} tick={} action={action} screen={:?}",
            driving.segment,
            driving.runtime.ticks,
            menu.screen
        )
    };
    match command {
        Command::Open => {
            log("open");
            driving.paused = true;
            driving.report("pause", driving.last_controls.unwrap_or_default());
        }
        Command::Resume => {
            log("resume");
            driving.paused = false;
            driving.report("resume", driving.last_controls.unwrap_or_default());
        }
        // The race restarts when the darkening ends (top of this system).
        Command::Restart => log("restart_darken"),
        Command::PcSettings => {
            if let Some(front) = front.as_mut() {
                log("pc_settings");
                front.open_settings();
                menu.settings_open = true;
            }
        }
        Command::ResetCar => {
            log("reset-car");
            driving.paused = false;
            reset_car(&mut driving);
        }
        // A run without a limit has no other end: leaving it is its finish,
        // with the score and the results of a run whose time is up.
        Command::RetireRace if trial.as_deref_mut().is_some_and(|trial| trial.state.end_run()) => {
            log("end-run");
            driving.paused = false;
        }
        Command::RetireRace => {
            if post.as_ref().is_some_and(|post| post.uses_generic_offline_results() || post.drift_gp)
                && let Some(fade) = leave.overlay()
            {
                // Yes hides the question; keep the pause scene and race held under the darken.
                menu.open = true;
                menu.retiring = true;
                *shifts = ShiftQueue::default();
                fade.fade_to_black(crate::transition::Speed::Normal, "retire_race");
                return;
            }
            log("retire-race");
            retire_player(&mut driving, trial.as_deref_mut());
            driving.paused = false;
            match post.as_mut() {
                Some(post) => post.on_race_retirement(&mut driving, touge.as_deref_mut(), drift.as_deref_mut()),
                None => leave.event(),
            }
        }
        Command::RetireEvent => {
            log("retire-event");
            leave.career_retire_event();
        }
        Command::QuitToGarage => {
            log("quit-to-garage");
            leave.career_save_exit();
        }
        Command::Exit => {
            log("finish-test-drive");
            leave.event();
        }
        Command::InstantReplay => {
            log("instant-replay");
            if let Some(replay) = replay.as_mut() {
                replay.request(crate::replay::Kind::Instant, crate::replay::Origin::PauseMenu);
            }
        }
        Command::Apply(values) => {
            log_line!(
                "drive_menu version=1 action=apply effects={} speech={} music={} linearity={} lap_timer={} position={} mph={} minimap={} dials={} tunes={:?}",
                values.effects,
                values.speech,
                values.music,
                values.linearity,
                values.lap_timer,
                values.position,
                values.mph,
                values.minimap,
                values.dials,
                values.tunes
            );
            apply_tunes(&mut actions, &values);
            // Only a wheel's steering is shaped (828670); the record is read
            // every tick, and replays are snapshots (docs/REPLAY.md).
            driving.runtime.assists.wheel_response = values.wheel_response();
        }
        Command::Unavailable(id) => {
            log_line!("drive_menu version=1 action=unavailable button={id}");
        }
        Command::Save(values, tunes) => {
            if let Some(path) = &menu.save_to {
                match crate::settings::save_options(path, &values, tunes) {
                    Ok(()) => log_line!("drive_menu version=1 action=save tunes={tunes} path={}", path.display()),
                    Err(error) => log_line!("drive_menu version=1 action=save_failed error={error:?}"),
                }
            }
        }
    }
    // A press that opened, closed or acted in the menu never reaches the car
    // as a gear change (pad A is both Menu Select and Gear Up).
    *shifts = ShiftQueue::default();
}

/// `GRID_PAUSE_RESTART_AT=S` (research runs, PAUSE_MENU.md §3): at S
/// seconds of real time the menu opens, moves to Restart and opens its
/// confirmation; 0.5 s later it presses Yes. Pressed through
/// [`PauseMenu::step`], so it takes the player's path.
/// `GRID_PAUSE_RETIRE_AT=S` does the same with Retire from Race, and
/// `GRID_PAUSE_RESET_AT=S` opens the menu, presses Reset Vehicle and confirms; it can
/// be set together with one of the others. `GRID_PAUSE_AT=S` opens the menu
/// and leaves it open.
#[derive(Default)]
pub struct RestartScript {
    at: Option<Option<(f32, Link, Confirm)>>,
    stage: u8,
    reset: Option<Option<f32>>,
    open: Option<Option<f32>>,
}

impl RestartScript {
    fn drive(&mut self, menu: &mut PauseMenu, nav: &mut Nav, now: f32) {
        let open = self.open.get_or_insert_with(|| crate::dev::var("GRID_PAUSE_AT").ok()?.parse().ok());
        if open.is_some_and(|at| now >= at) {
            nav.pause |= !menu.open;
            *open = None;
        }
        let reset = self.reset.get_or_insert_with(|| {
            crate::dev::var("GRID_PAUSE_RESET_AT").ok()?.parse().ok()
        });
        if reset.is_some_and(|at| now >= at) {
            match menu.screen {
                _ if !menu.open => nav.pause = true,
                Screen::Main => nav.button3 = true,
                Screen::Confirm(Confirm::ResetCar) => {
                    nav.select = true;
                    *reset = None;
                }
                _ => {}
            }
            return;
        }
        let at = *self.at.get_or_insert_with(|| {
            [
                ("GRID_PAUSE_RESTART_AT", Link::Restart, Confirm::Restart),
                ("GRID_PAUSE_RETIRE_AT", Link::RetireRace, Confirm::RetireRace),
            ]
            .into_iter()
            .find_map(|(name, link, confirm)| {
                Some((crate::dev::var(name).ok()?.parse().ok()?, link, confirm))
            })
        });
        let Some((at, link, confirm)) = at.filter(|a| now >= a.0) else {
            return;
        };
        let button = menu.buttons().iter().position(|b| b.link == link);
        match (self.stage, button) {
            (0, _) if !menu.open => nav.pause = true,
            (0, Some(row)) if menu.screen == Screen::Main && menu.main != row => nav.down = true,
            (0, Some(_)) if menu.screen == Screen::Main => nav.select = true,
            (0, _) if menu.screen == Screen::Confirm(confirm) => {
                self.stage = 1;
                log_line!("drive_menu version=1 action=script_confirm t={now:.2}");
            }
            (1, _) if now >= at + 0.5 => {
                nav.select = true;
                self.stage = 2;
            }
            _ => {}
        }
    }
}

/// Reset Vehicle (pause menu Button3, `c_pause_reset_car`): a request to
/// the player's reset job, which fades, places the car on the track
/// tracker's line and keeps it out of car collisions for a while, as the
/// auto trigger does (docs/RESET_AND_RESPAWN_RESEARCH.md 6). The job starts
/// at the next tick (`drive_reset event=start trigger=menu`).
fn reset_car(driving: &mut crate::Driving) {
    let accepted = driving.reset_tracker.is_some() && driving.auto_reset.request();
    log_line!(
        "drive_menu_reset version=2 segment={} tick={} accepted={accepted}",
        driving.segment,
        driving.runtime.ticks
    );
}
/// Retire from Race: the player is out (`retire_race`), the race is
/// classified and logged; the results screen follows (post_race).
pub(crate) fn retire_player(driving: &mut crate::Driving, trial: Option<&mut crate::time_trial::Trial>) {
    driving.report("retire", driving.last_controls.unwrap_or_default());
    if driving.opponents.is_some() {
        crate::post_race::finalize_standings(driving, trial.as_deref(), Some(grid_tools::race::Out::Retired));
    } else if let Some(trial) = trial {
        trial.solo_retired = true;
    }
}
/// The black veil of `restart_darken` ([`PauseMenu::veil`]).
#[derive(Component)]
struct Veil;

fn veil(menu: Res<PauseMenu>, mut veils: Query<(&mut BackgroundColor, &mut Visibility), With<Veil>>) {
    let alpha = menu.veil();
    for (mut colour, mut visibility) in &mut veils {
        let want = if alpha > 0. { Visibility::Inherited } else { Visibility::Hidden };
        if *visibility != want {
            *visibility = want;
        }
        if colour.0.alpha() != alpha {
            colour.0 = Color::srgba(0., 0., 0., alpha);
        }
    }
}

fn spawn_veil(
    mut commands: Commands,
    camera: Query<Entity, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    let Some(camera) = camera.iter().next().filter(|_| !*done) else {
        return;
    };
    *done = true;
    // Under the panel: `restart_darken` darkens the world, not the menu [I].
    commands.spawn((
        Veil,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        BackgroundColor(Color::NONE),
        Visibility::Hidden,
        GlobalZIndex(9),
        UiTargetCamera(camera),
    ));
}

fn present(menu: Res<PauseMenu>, labels: Res<Labels>, actions: Option<Res<Actions>>, mut painter: Painter) {
    let page = (menu.open && !menu.settings_open).then(|| menu.page(&labels));
    painter.show(Owner::Pause, page, actions.map(|a| a.menu_device()).unwrap_or_default());
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every page of the pause menu, for the test of the panel's layout.
    pub(crate) fn every_page(labels: &Labels) -> Vec<Page> {
        let mut menu = PauseMenu::new(Variant::FreeRace, true, true, Options::default());
        menu.settings_item = true;
        menu.can_retire_event = true;
        let questions = [Confirm::Restart, Confirm::RetireRace, Confirm::RetireEvent, Confirm::FinishTestDrive, Confirm::ResetCar, Confirm::Exit];
        let setups = [Setup::Sound, Setup::Screen, Setup::Advanced];
        menu.told = vec![Field::Speakers, Field::Hrtf];
        [Screen::Main, Screen::Options, Screen::RetireChoice, Screen::Told]
            .into_iter()
            .chain(questions.map(Screen::Confirm))
            .chain(setups.map(Screen::Setup))
            .map(|screen| {
                menu.screen = screen;
                let mut page = menu.page(labels);
                if screen == Screen::Told {
                    // The id's underscores hang lower than any title's letters.
                    page.title = "Sound Setup".into();
                }
                page
            })
            .collect()
    }

    #[test]
    fn a_margin_has_a_slider_only_for_its_numbers() {
        for (field, original) in [(Field::HudMarginX, Margin::SIDE), (Field::HudMarginY, Margin::END)] {
            let mut o = Options::default();
            assert_eq!((slider(&o, field), hud_value(&o.hud, field).unwrap().0), (None, original));
            change(&mut o, field, true);
            assert_eq!(hud_value(&o.hud, field).unwrap().0, original + 1);
            for step in 0..=Margin::LAST {
                slide(&mut o, field, f32::from(step) / f32::from(Margin::LAST));
                let at = hud_value(&o.hud, field).unwrap().0;
                assert_eq!(at, if step == original { step + 1 } else { step });
                assert!(slider(&o, field).is_some());
            }
        }
    }

    #[test]
    fn the_pause_effect_fades_in_and_out() {
        let mut s = 0.;
        for _ in 0..3 {
            s = pause_share(s, true, false, 0.1);
        }
        assert!((s - 1.).abs() < 1e-5);
        assert!((pause_share(1., false, false, 0.145) - 0.5).abs() < 1e-5);
        assert_eq!(pause_share(0., false, true, 0.01), 1., "a post-race board has it at once");
        assert_eq!(pause_share(0.2, false, false, 1.), 0.);
    }

    /// The system on a race camera: the bloom drops to 0.4 of the race's
    /// while the menu is open and comes back after it closes.
    #[test]
    fn the_pause_menu_dims_the_bloom() {
        use bevy::post_process::bloom::Bloom;
        use bevy::time::TimeUpdateStrategy;
        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)))
            .insert_resource(PauseMenu::new(Variant::FreeRace, false, true, Options::default()))
            .add_systems(Update, pause_bloom);
        let camera = app.world_mut().spawn(Bloom { intensity: 0.04, ..Bloom::NATURAL }).id();
        let bloom = |app: &App| app.world().get::<Bloom>(camera).unwrap().intensity;
        app.update();
        assert_eq!(bloom(&app), 0.04);
        app.world_mut().resource_mut::<PauseMenu>().open = true;
        for _ in 0..6 {
            app.update();
        }
        assert!((bloom(&app) - 0.016).abs() < 1e-6, "{}", bloom(&app));
        app.world_mut().resource_mut::<PauseMenu>().open = false;
        for _ in 0..6 {
            app.update();
        }
        assert!((bloom(&app) - 0.04).abs() < 1e-6, "{}", bloom(&app));
    }

    /// Restart's Yes: the menu stays open (no input) for the 0.1 s
    /// `restart_darken`, with the sounds of the close it starts, and the
    /// restart comes when the darkening ends.
    #[test]
    fn restart_darkens_before_the_race_restarts() {
        use grid_tools::hud_audio::Cue;
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.step(press(|n| n.pause = true));
        for _ in 0..2 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::Restart));
        menu.sounds.clear();
        assert_eq!(menu.darken_step(0.05), None);
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::Restart));
        assert!(menu.open);
        assert_eq!(menu.sounds.last(), Some(&Cue::ScreenWhooshOut));
        assert_eq!(menu.veil(), 0.);
        menu.sounds.clear();
        assert_eq!(menu.step(press(|n| n.pause = true)), None);
        assert!(menu.sounds.is_empty());
        assert_eq!(menu.darken_step(0.05), Some(false));
        assert!((menu.veil() - restart_veil(0.5)).abs() < 1e-6);
        assert_eq!(menu.darken_step(0.06), Some(true));
        assert!(!menu.open);
        assert_eq!((menu.veil(), menu.darken_step(0.1)), (0., None));
    }

    /// The veil scales displayed values by the contrast: 1 → 0.15.
    #[test]
    fn the_restart_veil_reaches_the_restart_contrast() {
        assert_eq!(restart_veil(0.), 0.);
        assert!((1. - restart_veil(1.)).powf(1. / 2.2) - 0.15 < 1e-6);
        assert!(((1. - restart_veil(0.5)).powf(1. / 2.2) - 0.575).abs() < 1e-6);
    }

    /// The system on the veil node: shown with the menu's alpha while
    /// Restart darkens, hidden otherwise.
    #[test]
    fn the_veil_follows_the_darkening() {
        let mut app = App::new();
        let mut menu = PauseMenu::new(Variant::TestDrive, false, true, Options::default());
        menu.open = true;
        menu.screen = Screen::Confirm(Confirm::Restart);
        menu.step(press(|n| n.select = true));
        menu.darken_step(0.025);
        app.insert_resource(menu).add_systems(Update, veil);
        let node = app.world_mut().spawn((Veil, BackgroundColor(Color::NONE), Visibility::Hidden)).id();
        app.update();
        let shown = |app: &App| {
            let world = app.world();
            (*world.get::<Visibility>(node).unwrap(), world.get::<BackgroundColor>(node).unwrap().0.alpha())
        };
        let (visibility, alpha) = shown(&app);
        assert_eq!(visibility, Visibility::Inherited);
        assert!((alpha - restart_veil(0.25)).abs() < 1e-6, "{alpha}");
        app.world_mut().resource_mut::<PauseMenu>().darken_step(1.);
        app.update();
        assert_eq!(shown(&app), (Visibility::Hidden, 0.));
    }

    /// Rows 411, 423: in a race with the front end, Options ends with PC
    /// Settings; the menu waits while they are up and on the frame they
    /// close, then Options works again. Without the front end (scripted
    /// runs) there is no such row.
    #[test]
    fn options_open_pc_settings_mid_race() {
        let labels = Labels::default();
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.step(press(|n| n.pause = true));
        for _ in 0..3 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Options);
        assert_eq!(menu.view(&labels).rows.len(), 2);
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.options, 1, "two rows wrap without PC Settings");

        menu.settings_item = true;
        let rows = menu.view(&labels).rows;
        assert_eq!((rows.len(), rows[2].0.as_str()), (3, crate::pc_settings::TITLE));
        menu.step(press(|n| n.down = true));
        assert_eq!(menu.options, 2);
        assert!(menu.view(&labels).rows[2].3, "PC Settings is the chosen row");
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::PcSettings));
        assert_eq!(menu.screen, Screen::Options);
        menu.step(press(|n| n.down = true));
        assert_eq!(menu.options, 0, "PC Settings is the last row");

        menu.settings_open = true;
        assert!(menu.settings_waits(true));
        assert!(menu.settings_waits(false), "the closing frame is skipped");
        assert!(!menu.settings_waits(false));
        menu.step(press(|n| n.back = true));
        assert_eq!(menu.screen, Screen::Main);
    }

    /// Rows 425 and 427: the pointer moves the Sound Setup's sliders and
    /// applies them, and chooses a confirmation's answer.
    #[test]
    fn the_pointer_moves_sliders_and_answers() {
        let mut actions = Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off);
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.open = true;
        menu.screen = Screen::Setup(Setup::Sound);
        let page = menu.page(&Labels::default());
        assert_eq!((page.lines[0].kind, page.lines[3].kind), (Kind::Slider(1.), Kind::Choice));
        let drag = Pointed { line: Some(2), fraction: Some(0.26), ..default() };
        let command = menu.take(&drag, Nav::default(), &mut actions);
        assert!(matches!(command, Some(Command::Apply(v)) if v.music == 30));
        assert_eq!(menu.take(&drag, Nav::default(), &mut actions), None, "the same step again");
        menu.screen = Screen::Confirm(Confirm::Restart);
        let no = Pointed { line: Some(0), nav: press(|n| n.select = true), ..default() };
        assert_eq!(menu.take(&no, Nav::default(), &mut actions), None);
        assert_eq!((menu.open, menu.screen), (true, Screen::Main));
    }

    /// Row 411: the main menu's Options list opens at Options with Sound,
    /// Screen and PC Settings; Sound works as in the pause menu, PC Settings
    /// asks for its screens, and Back closes the list. In the menu app the
    /// main menu's request opens it, and the list closing releases the
    /// menu.
    #[test]
    fn main_menu_options_list_has_sound_screen_and_pc_settings() {
        let labels = Labels::default();
        let mut menu = PauseMenu::menu_options(false, Options::default());
        menu.open_options();
        assert_eq!((menu.open, menu.screen), (true, Screen::Options));
        let rows = menu.view(&labels).rows;
        assert_eq!((rows.len(), rows[2].0.as_str()), (3, crate::pc_settings::TITLE));
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Setup(Setup::Sound));
        menu.step(press(|n| n.left = true));
        assert_eq!(menu.values.effects, 90);
        let saved = menu.step(press(|n| n.back = true));
        assert_eq!(saved, Some(Command::Save(menu.values, false)));
        assert_eq!(menu.screen, Screen::Options);
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::PcSettings));
        menu.step(press(|n| n.back = true));
        assert!(!menu.open, "Back at Options closes the list");
        assert!(menu.sounds.contains(&grid_tools::hud_audio::Cue::ScreenWhooshOut));

        // The menu app: closed until asked; asked, it opens and holds the
        // main menu (busy); closed, it releases it.
        use crate::refresh_pace::{Limit, Mode};
        let mut app = App::new();
        app.insert_resource(Actions::new(crate::input::ActionMap::keyboard(), crate::input::Pads::Off))
            .insert_resource(crate::refresh_pace::RefreshPace::new(Mode::Off, None, Limit::Off))
            .insert_resource(labels);
        crate::front_end::install_options(
            &mut app,
            crate::front_end::Video::from_settings(&crate::settings::Settings::default()),
            Default::default(),
        );
        install_menu_options(&mut app, PauseMenu::menu_options(true, Options::default()));
        app.world_mut().resource_mut::<PauseMenu>().save_to = None;
        app.update();
        assert!(!app.world().resource::<PauseMenu>().open);
        app.world_mut().resource_mut::<crate::front_end::FrontEnd>().ask_options_list();
        app.update();
        let menu = app.world().resource::<PauseMenu>();
        assert_eq!((menu.open, menu.screen), (true, Screen::Options));
        assert_eq!(menu.view(&Labels::default()).rows.len(), 4, "a wheel adds Advanced");
        app.update();
        assert!(app.world().resource::<crate::front_end::FrontEnd>().busy());
        app.world_mut().resource_mut::<PauseMenu>().close();
        app.update();
        assert!(!app.world().resource::<crate::front_end::FrontEnd>().busy());

        // One screen alone, from the garage's Options: Back saves it and
        // closes the menu, without the list.
        app.world_mut().resource_mut::<crate::front_end::FrontEnd>().ask_setup(Setup::Screen);
        app.update();
        let mut menu = app.world_mut().resource_mut::<PauseMenu>();
        assert_eq!((menu.open, menu.screen), (true, Screen::Setup(Setup::Screen)));
        let saved = menu.step(press(|n| n.back = true));
        assert_eq!(saved, Some(Command::Save(menu.values, false)));
        assert!(!menu.open);
        app.update();
        assert!(!app.world().resource::<crate::front_end::FrontEnd>().busy());
        // The list afterwards is the list again.
        app.world_mut().resource_mut::<crate::front_end::FrontEnd>().ask_options_list();
        app.update();
        assert_eq!(app.world().resource::<PauseMenu>().screen, Screen::Options);
    }

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    /// The widget sounds (AUDIO_RESEARCH.md "Menu sounds"): whoosh in on
    /// opening, moves, activate, a slider step and its dead end at the top,
    /// back, and back plus whoosh out on closing.
    #[test]
    fn steps_queue_the_menu_widget_sounds() {
        use grid_tools::hud_audio::Cue;
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.step(Nav::default());
        assert!(menu.sounds.is_empty());
        menu.step(press(|n| n.pause = true));
        for _ in 0..3 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Options);
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Setup(Setup::Sound));
        assert_eq!(menu.values.effects, 100);
        menu.step(press(|n| n.right = true));
        menu.step(press(|n| n.left = true));
        assert_eq!(menu.values.effects, 90);
        menu.step(press(|n| n.back = true));
        menu.step(press(|n| n.back = true));
        assert_eq!(menu.screen, Screen::Main);
        menu.step(press(|n| n.pause = true));
        assert!(!menu.open);
        assert_eq!(
            menu.sounds,
            [
                Cue::ScreenWhooshIn,
                Cue::UdlrMove,
                Cue::UdlrMove,
                Cue::UdlrMove,
                Cue::Select,
                Cue::Select,
                Cue::DeadEnd,
                Cue::ItemDiscrete,
                Cue::Back,
                Cue::Back,
                Cue::Back,
                Cue::ScreenWhooshOut,
            ]
        );
    }

    /// A confirmation is a popup: `overlay_on` after the activate that
    /// opens it, `overlay_off` after the back or the answer that closes it,
    /// before the menu's whoosh out when Yes closes the menu.
    #[test]
    fn confirmations_queue_the_popup_sounds() {
        use grid_tools::hud_audio::Cue;
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.step(press(|n| n.pause = true));
        menu.step(press(|n| n.button3 = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::ResetCar));
        menu.step(press(|n| n.down = true));
        menu.step(press(|n| n.back = true));
        assert_eq!(menu.screen, Screen::Main);
        menu.step(press(|n| n.button3 = true));
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::ResetCar));
        assert!(!menu.open);
        assert_eq!(
            menu.sounds,
            [
                Cue::ScreenWhooshIn,
                Cue::Select,
                Cue::OverlayOn,
                Cue::UdlrMove,
                Cue::Back,
                Cue::OverlayOff,
                Cue::Select,
                Cue::OverlayOn,
                Cue::Select,
                Cue::OverlayOff,
                Cue::ScreenWhooshOut,
            ]
        );
    }

    #[test]
    fn career_quit_confirmation_cancels_or_leaves_the_race() {
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.career = true;
        menu.step(press(|n| n.pause = true));
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.buttons()[menu.main].link, Link::QuitToGarage);
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::Exit));
        menu.step(press(|n| n.left = true));
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!(menu.screen, Screen::Main);
        assert!(menu.open);
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::QuitToGarage));
        assert!(!menu.open);
    }

    #[test]
    fn sponsor_objectives_open_from_the_career_menu_only() {
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        let row = |name: &str, major| SponsorRow { name: name.into(), major, objective: "Finish the race: $3,000".into() };
        menu.sponsors = Some(vec![row("Lucas Oil", true), row("NOS", false)]);
        assert_eq!(menu.buttons().len(), FREE_RACE.len(), "Race Day has no sponsors");
        menu.career = true;
        menu.step(press(|n| n.pause = true));
        // The last button of the wrapping list.
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!(menu.screen, Screen::Sponsors);
        let view = menu.view(&Labels::default());
        assert_eq!(view.title, "pause_sponsor_objectives_screen_title");
        assert_eq!(
            view.rows,
            [
                ("Lucas Oil (pause_sponsor_objectives_major)".into(), "Finish the race: $3,000".into(), true, false),
                ("NOS (pause_sponsor_objectives_minor)".into(), "Finish the race: $3,000".into(), true, false),
            ]
        );
        // Back returns to the main menu, on the same button.
        assert_eq!(menu.step(press(|n| n.back = true)), None);
        assert!(menu.open);
        assert_eq!((menu.screen, menu.buttons()[menu.main].link), (Screen::Main, Link::SponsorObjectives));
        // A driver offer has no sponsors to show.
        menu.sponsors = None;
        assert_eq!(menu.buttons().last().unwrap().link, Link::QuitToGarage);
    }

    #[test]
    fn free_race_main_menu_order_and_links() {
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        assert_eq!(menu.step(Nav::default()), None);
        assert_eq!(menu.step(press(|n| n.pause = true)), Some(Command::Open));
        assert_eq!(
            menu.buttons().iter().map(|b| b.link).collect::<Vec<_>>(),
            [
                Link::Back,
                Link::InstantReplay,
                Link::Restart,
                Link::Settings,
                Link::RetireRace
            ]
        );
        // Up wraps (wrapV="true") to Retire from Race.
        menu.step(press(|n| n.up = true));
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!(menu.screen, Screen::Confirm(Confirm::RetireRace));
        // Yes is the default answer.
        assert_eq!(
            menu.step(press(|n| n.select = true)),
            Some(Command::RetireRace)
        );
        assert!(!menu.open);
    }

    #[test]
    fn back_resumes_and_no_returns_to_the_main_menu() {
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.step(press(|n| n.pause = true));
        for _ in 0..2 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::Restart));
        menu.step(press(|n| n.left = true));
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!(menu.screen, Screen::Main);
        // Escape is Pause and Menu Back at once: one step only.
        assert_eq!(
            menu.step(press(|n| {
                n.pause = true;
                n.back = true
            })),
            Some(Command::Resume)
        );
        assert!(!menu.open);
    }

    #[test]
    fn unavailable_buttons_and_reset_vehicle() {
        let mut menu = PauseMenu::new(Variant::TestDrive, false, true, Options::default());
        menu.step(press(|n| n.pause = true));
        menu.step(press(|n| n.down = true));
        // Instant Replay starts the replay; the menu stays open under it.
        assert_eq!(
            menu.step(press(|n| n.select = true)),
            Some(Command::InstantReplay)
        );
        assert!(menu.open);
        // Ghost Car is not in the prototype.
        for _ in 0..4 {
            menu.step(press(|n| n.down = true));
        }
        assert_eq!(
            menu.step(press(|n| n.select = true)),
            Some(Command::Unavailable("test_track_select_ghost_car_title"))
        );
        menu.step(press(|n| n.up = true));
        menu.step(press(|n| n.up = true));
        menu.step(press(|n| n.up = true));
        menu.step(press(|n| n.up = true));
        menu.step(press(|n| n.button3 = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::ResetCar));
        assert_eq!(
            menu.step(press(|n| n.select = true)),
            Some(Command::ResetCar)
        );
        // Without a reset line Button3 does nothing.
        let mut menu = PauseMenu::new(Variant::TestDrive, false, false, Options::default());
        menu.step(press(|n| n.pause = true));
        menu.step(press(|n| n.button3 = true));
        assert_eq!(menu.screen, Screen::Main);
        // Finish Test Drive exits after its confirmation.
        for _ in 0..4 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Confirm(Confirm::FinishTestDrive));
        assert_eq!(menu.step(press(|n| n.select = true)), Some(Command::Exit));
    }

    #[test]
    fn options_change_apply_undo_and_limits() {
        let mut menu = PauseMenu::new(Variant::FreeRace, true, true, Options::default());
        menu.step(press(|n| n.pause = true));
        for _ in 0..3 {
            menu.step(press(|n| n.down = true));
        }
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Options);
        assert_eq!(menu.setups().len(), 3);
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Setup(Setup::Sound));
        let Some(Command::Apply(v)) = menu.step(press(|n| n.left = true)) else {
            panic!()
        };
        assert_eq!(v.effects, 90);
        // At 100 % right changes nothing.
        assert!(matches!(
            menu.step(press(|n| n.right = true)),
            Some(Command::Apply(_))
        ));
        assert_eq!(menu.step(press(|n| n.right = true)), None);
        menu.step(press(|n| n.down = true));
        assert_eq!(menu.step(press(|n| n.right = true)), None);
        // Speech volume is a slider too (saved; the port plays no speech).
        assert!(matches!(menu.step(press(|n| n.left = true)), Some(Command::Apply(v)) if v.speech == 90));
        menu.step(press(|n| n.button3 = true));
        // Leaving a settings screen autosaves (`*_st_*_autosave` [D]).
        assert!(matches!(
            menu.step(press(|n| n.back = true)),
            Some(Command::Save(v, false)) if v.effects == 100
        ));
        assert_eq!(menu.screen, Screen::Options);
        menu.step(press(|n| n.down = true));
        menu.step(press(|n| n.select = true));
        // Speed unit, above the port's two rows, then undo.
        for _ in 0..3 {
            menu.step(press(|n| n.up = true));
        }
        assert!(matches!(menu.step(press(|n| n.left = true)), Some(Command::Apply(v)) if v.mph));
        assert!(
            matches!(menu.step(press(|n| n.button3 = true)), Some(Command::Apply(v)) if !v.mph)
        );
        assert!(matches!(menu.step(press(|n| n.back = true)), Some(Command::Save(_, false))));
        menu.step(press(|n| n.down = true));
        menu.step(press(|n| n.select = true));
        assert_eq!(menu.screen, Screen::Setup(Setup::Advanced));
        // Steering dead zone 20 % cannot pass the saturation.
        for _ in 0..30 {
            menu.step(press(|n| n.right = true));
        }
        assert_eq!(menu.values.tunes[0], [95, 100]);
        menu.step(press(|n| n.down = true));
        for _ in 0..30 {
            menu.step(press(|n| n.left = true));
        }
        assert_eq!(menu.values.tunes[0], [95, 100]);
        // Back twice returns to the main menu.
        menu.step(press(|n| n.back = true));
        menu.step(press(|n| n.back = true));
        assert_eq!(menu.screen, Screen::Main);
        assert!(menu.open);
    }

    #[test]
    fn sound_setup_cycles_the_speakers_and_saves_them() {
        use crate::voice_out::Speakers;
        let mut menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        menu.open = true;
        menu.screen = Screen::Setup(Setup::Sound);
        menu.row = fields(Setup::Sound).iter().position(|(_, f)| *f == Field::Speakers).unwrap();
        // Right: Auto -> Mono, applied at once to the values (played from the next race).
        assert!(matches!(menu.step(press(|n| n.right = true)), Some(Command::Apply(v)) if v.speakers == Speakers::Mono));
        let labels = Labels::default();
        let view = menu.view(&labels);
        let (label, value, enabled, active) = &view.rows[menu.row];
        assert_eq!((label.as_str(), *enabled, *active), (SPEAKERS_LABEL, true, true));
        assert_eq!(value, "Mono");
        let page = menu.page(&labels);
        assert_eq!(page.lines.iter().filter(|l| l.applies == Applies::NextRace).count(), 2);
        assert_eq!(page.footnote(), "* Applies from the next race");
        // The headphone mode says it does not play in mono.
        menu.values.hrtf = true;
        let view = menu.view(&labels);
        assert!(view.rows[menu.row + 1].1.ends_with("(not in mono)"), "{:?}", view.rows[menu.row + 1]);
        menu.values.hrtf = false;
        // Left twice wraps back past Auto to 7.1; leaving autosaves the choice.
        menu.step(press(|n| n.left = true));
        menu.step(press(|n| n.left = true));
        assert_eq!(menu.values.speakers, Speakers::Surround71);
        assert!(matches!(
            menu.step(press(|n| n.back = true)),
            Some(Command::Save(v, false)) if v.speakers == Speakers::Surround71
        ));
        // The race plays on as it is: said once, then Options.
        assert_eq!(menu.screen, Screen::Told);
        let page = menu.page(&labels);
        assert!(page.popup && page.question == format!("Applies from the next race: {SPEAKERS_LABEL}."), "{}", page.question);
        assert_eq!(menu.step(press(|n| n.select = true)), None);
        assert_eq!((menu.open, menu.screen), (true, Screen::Options));
        // Unchanged, or back to what plays: nothing to say.
        for steps in [0, 1] {
            menu.step(press(|n| n.select = true));
            menu.row = fields(Setup::Sound).iter().position(|(_, f)| *f == Field::Speakers).unwrap();
            for _ in 0..steps {
                menu.step(press(|n| n.right = true));
            }
            menu.step(press(|n| n.back = true));
            assert_eq!(menu.screen, Screen::Options, "{:?}", menu.values.speakers);
        }
        // The main menu's list says nothing: its next race starts with them.
        let mut list = PauseMenu::menu_options(false, Options::default());
        list.open_options();
        list.step(press(|n| n.select = true));
        list.row = menu.row;
        list.step(press(|n| n.right = true));
        list.step(press(|n| n.back = true));
        assert_eq!((list.values.speakers, list.screen), (Speakers::Mono, Screen::Options));
    }

    #[test]
    fn standard_options_have_no_advanced_screen() {
        let menu = PauseMenu::new(Variant::FreeRace, false, true, Options::default());
        assert_eq!(menu.setups(), [Setup::Sound, Setup::Screen]);
    }

    #[test]
    fn held_direction_repeats_after_the_original_delay() {
        let mut r = Repeat::default();
        let held = [true, false, false, false];
        assert_eq!(r.update(held, 0.), [true, false, false, false]);
        let mut fired = 0;
        for _ in 0..100 {
            fired += usize::from(r.update(held, 0.01)[0]);
        }
        // 1.0 s held: repeats at 0.35, 0.50, 0.65, 0.80, 0.95.
        assert_eq!(fired, 5);
        assert_eq!(r.update([false; 4], 0.01), [false; 4]);
        // A key down over one slow frame moves once.
        assert_eq!((r.update(held, 0.7)[0], r.update(held, 0.7)[0]), (true, false));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn menus_match_the_original_states_file() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = std::path::Path::new(&root);
        let bytes = grid_formats::game_fs::read(root.join("system/states.bin")).unwrap();
        let doc = grid_formats::binxml::read(&bytes).unwrap();
        let attr = |i: usize, key: &str| {
            doc.elements[i]
                .attributes
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
        };
        let child = |i: usize, name: &str| {
            doc.elements[i]
                .children
                .clone()
                .find(|&c| doc.elements[c].name == name)
        };
        // (screen id, [(IBSelectableSimple link, IBTextStatic string)] in itemflow order)
        let screen = |id: &str| -> Vec<(String, String)> {
            let s = (0..doc.elements.len())
                .find(|&i| attr(i, "id") == Some(id))
                .unwrap_or_else(|| panic!("{id}"));
            let flow = child(s, "itemflow").unwrap();
            doc.elements[flow]
                .value
                .unwrap()
                .split_whitespace()
                .map(|item| {
                    let e = doc.elements[s]
                        .children
                        .clone()
                        .find(|&c| attr(c, "id") == Some(item))
                        .unwrap();
                    let link = child(e, "IBSelectableSimple").and_then(|c| attr(c, "link"));
                    let string = child(e, "IBTextStatic").and_then(|c| attr(c, "string"));
                    (
                        link.unwrap_or("").to_owned(),
                        string.unwrap_or("").to_owned(),
                    )
                })
                .collect()
        };
        let link = |l: Link| match l {
            Link::Back => "BACK",
            Link::InstantReplay => "instant_replay",
            Link::Restart => "restart",
            Link::Settings => "settings",
            Link::RetireRace => "retire_race",
            Link::QuitToGarage => "exit_confirm",
            Link::SponsorObjectives => "sponsor_objectives",
            Link::Exit => "exit",
            Link::GhostCar => "ghost_car",
        };
        for (id, buttons) in [
            ("pause_mainmenu_free_race", &FREE_RACE[..]),
            ("pause_mainmenu_test_drive", &TEST_DRIVE[..]),
        ] {
            let ours: Vec<(String, String)> = buttons
                .iter()
                .map(|b| (link(b.link).to_owned(), b.string.to_owned()))
                .collect();
            assert_eq!(screen(id), ours, "{id}");
        }
        let career: Vec<_> = CAREER_RACE
            .iter()
            .map(|b| {
                let id = if b.link == Link::RetireRace { "retire_confirm" } else { link(b.link) };
                (id.to_owned(), b.string.to_owned())
            })
            .collect();
        assert_eq!(screen("pause_mainmenu_career_race"), career);
        assert_eq!(screen("pause_mainmenu_driver_offers"), career[..career.len() - 1]);
        assert_eq!(screen("pause_mainmenu_intro_race"), career[..career.len() - 1]);
        // Pro Mode: the same without restart and exit_confirm (0x54C870).
        let mut pro = PauseMenu::new(Variant::FreeRace, false, false, Options::default());
        (pro.career, pro.pro_mode, pro.sponsors) = (true, true, Some(Vec::new()));
        let hidden = |b: &&Button| !matches!(b.link, Link::Restart | Link::QuitToGarage);
        assert_eq!(pro.buttons(), CAREER_RACE.iter().filter(hidden).copied().collect::<Vec<_>>());
        pro.sponsors = None;
        assert_eq!(pro.buttons().len(), 4);
        let options = |id: &str| {
            screen(id)
                .into_iter()
                .map(|(link, _)| link)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            options("pause_settings_standard"),
            ["sound_setup", "osd_setup"]
        );
        assert_eq!(
            options("pause_settings_wheel_no_ffb"),
            ["sound_setup", "osd_setup", "advanced"]
        );
        // Sub-screen rows in itemflow order, by their header strings.
        let headers = |id: &str| -> Vec<String> {
            let s = (0..doc.elements.len())
                .find(|&i| attr(i, "id") == Some(id))
                .unwrap();
            let flow = child(s, "itemflow").unwrap();
            doc.elements[flow]
                .value
                .unwrap()
                .split_whitespace()
                .map(|item| {
                    let e = doc.elements[s]
                        .children
                        .clone()
                        .find(|&c| attr(c, "id") == Some(item))
                        .unwrap();
                    attr(child(e, "IBTextStatic").unwrap(), "string")
                        .unwrap()
                        .to_owned()
                })
                .collect()
        };
        for (id, setup) in [
            ("f_pause_st_sound_optionsscreen", Setup::Sound),
            ("f_pause_st_osd_optionsscreen", Setup::Screen),
            ("f_pause_st_adv_optionsscreen", Setup::Advanced),
            ("t_pause_st_sound_optionsscreen", Setup::Sound),
            ("t_pause_st_osd_optionsscreen", Setup::Screen),
            ("t_pause_st_adv_optionsscreen", Setup::Advanced),
        ] {
            // The port's own rows (Speakers, HRTF, Extra damage sounds) are not in the original
            // layout, nor are the two HUD switches that only its texts name; its Race
            // Music switch is hidden there.
            let ours: Vec<String> = fields(setup)
                .iter()
                .filter(|(s, _)| ![SPEAKERS_LABEL, HRTF_LABEL, EXTRA_DAMAGE_LABEL, RACE_MUSIC.0].contains(s))
                .filter(|(_, f)| ![Field::CornerLight, Field::RivalArrows].contains(f))
                .map(|(s, _)| (*s).to_owned())
                .collect();
            assert_eq!(headers(id), ours, "{id}");
        }
        // Without the music files the row is gone, the others stay in their order.
        let silent = fields_with(Setup::Sound, false).iter().map(|row| row.1);
        let rows = SOUND_ROWS.iter().map(|row| row.1).filter(|field| *field != Field::RaceMusic);
        assert!(silent.eq(rows));
        // Confirmations: No then Yes, Yes active by default.
        for confirm in [
            Confirm::Restart,
            Confirm::RetireRace,
            Confirm::FinishTestDrive,
            Confirm::ResetCar,
        ] {
            let (title, _) = confirm.strings(Variant::TestDrive);
            let id = title.trim_end_matches("_title");
            let id = match id {
                "end_test_drive_confirm" | "restart_test_drive_confirm" => id.to_owned(),
                "reset_vehicle_confirm" => "reset_car_confirm".to_owned(),
                other => other.to_owned(),
            };
            let s = (0..doc.elements.len())
                .find(|&i| attr(i, "id") == Some(id.as_str()))
                .unwrap_or_else(|| panic!("{id}"));
            let flow = child(s, "itemflow").unwrap();
            assert_eq!(attr(flow, "active_default"), Some("0.library.button_1"));
            assert_eq!(
                screen(&id),
                [
                    ("no".into(), "overlay_popup_generic_decline".into()),
                    ("yes".into(), "overlay_popup_generic_accept".into())
                ]
            );
        }
        // Every label exists in the English table.
        let labels = Labels::load(root);
        let language = labels.0.as_ref().unwrap();
        for id in FREE_RACE.iter().chain(&TEST_DRIVE).chain(&CAREER_RACE).map(|b| b.string).chain([
            "pause_sponsor_objectives_screen_title",
            "pause_sponsor_objectives_major",
            "pause_sponsor_objectives_minor",
        ]).chain(
            SOUND
                .iter()
                .chain(&SCREEN)
                .chain(&ADVANCED)
                .map(|(s, _)| *s),
        ) {
            assert!(language.get(id).is_some(), "{id}");
        }
    }
}

#[cfg(test)]
pub(crate) mod race_tests;
