//! The race results screens in the original's front-end art (docs/RACE_HUD.md
//! §6.7, docs/FIDELITY_BACKLOG.md row 69): a screen glyph of
//! fePersistentDatabase ([`Screen`]: `screen/pause_leaderboards`,
//! `screen/drift_scoreboard`) with its glyphs grafted in
//! (`grid_formats::osd_glyph`), seen through the `pause_root` camera
//! `camera1`, drawn with the shared front-end materials (`fe3d`) into an image
//! shown over the race, and filled from the post-race results view
//! (`post_race::View`). Each screen is a [`Def`] of names; the layout, pose,
//! row filler and text binding are shared.
//!
//! [D] The tree, materials and text layouts; the camera, its target and the
//! animation that moves both with the screen (`Anim!96` of the package); the
//! row filler 0x54D270 instancing one row glyph per entry (`list.%d`, with a
//! `player` / `friends` / `deactivate` state); the lighting zone
//! `leaderboards` of `fe_paramcontrol.xml`.
//! [I] The pose: the first key time of that animation at which the screen
//! lies at the target's distance along the view; the other animations' middle key as
//! the on-screen pose of the node they move; twelve visible rows with the
//! window around the player; which results column fills which text node; the
//! player's row marked by the row cursor pill.
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    light::{Cascades, SimulationLightSystems},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    transform::TransformSystems,
    ui_render::prelude::MaterialNode,
};
use crate::fe3d::{self, Fe3dMaterial};
use crate::osd_scene::{self, OsdDisplay};
use grid_formats::{osd, osd_glyph, pssg, texture};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The render layer of the results art (free of the OSD's 23).
pub const LAYER: usize = 24;
pub(crate) const PACKAGES: [&str; 3] = [
    "frontend/fePersistentDatabase.pssg",
    "frontend/feNonPersistentDatabase.pssg",
    "frontend/fe_DLC_0.pssg",
];
/// The front end's texture bundle (the packages hold only the names).
pub(crate) const BUNDLE: &str = "frontend/b_persistent.pssg";
pub(crate) const PARAMS: &str = "frontend/fe_paramcontrol.xml";
/// The reflection cubes: `TR1` names `reflection_soft.dds` /
/// `reflection_sharp.dds`, which the race OSD package holds as `env_soft.dds`
/// / `env_sharp.dds` [I: the same images under the OSD's names].
pub(crate) const CUBES: &str = "Osd/dial2.pssg";
const CAMERA: &str = "camera=camera1";
const TARGET: &str = "target=camera1";

/// A results screen the art draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// `screen/pause_leaderboards`: the race and drift results.
    #[default]
    Results,
    /// `screen/drift_scoreboard`: the drift statistics and the drift types
    /// (states.xml `post_race_drift_scoreboard`, glyph `drift_scoreboard`).
    DriftScoreboard,
    /// `screen/post_race_stats`: the statistics after the finish, one page
    /// at a time (`ScreenPostRaceStats`, docs/RACE_HUD.md "Stats screen").
    Stats,
    /// `screen/terminal_damage`: the wrecked car's page (`ScreenTerminalDamage`,
    /// docs/RACE_HUD.md "Wreck screen").
    Wreck,
}

/// Every screen, in the order of [`DEFS`].
const SCREENS: [Screen; 4] = [Screen::Results, Screen::DriftScoreboard, Screen::Stats, Screen::Wreck];

impl Screen {
    fn def(self) -> &'static Def {
        &DEFS[self as usize]
    }
}

/// The names the art reads of one screen glyph.
#[derive(Debug)]
struct Def {
    /// The screen node.
    screen: &'static str,
    /// The event of the pose animation that sets the screen's camera: the
    /// pose is the frame it leaves the animation at; empty for a screen that
    /// the caller places.
    camera_event: &'static str,
    /// The row glyphs' name up to the row number (`{rows}0` is the first);
    /// empty for a screen without rows.
    rows: &'static str,
    /// The column titles' glyph.
    header: &'static str,
    /// Rows drawn at once.
    visible: usize,
    /// The `library_simple=content` children drawn, with the event kind; any
    /// other child is never drawn.
    content: &'static [(&'static str, Variant)],
    /// Text nodes showing the view's title and body.
    title: &'static [&'static str],
    body: &'static [&'static str],
    /// Subtrees never drawn.
    hidden: &'static [&'static str],
    /// What sets the lighting zone when the screen enters.
    lighting: Lighting,
    /// The events of the screen's own enter and exit.
    play: [&'static str; 2],
    /// Further events whose end pose the nodes they move are laid out in.
    settled: &'static [&'static str],
}

/// The enter and exit events of most screens.
const SCREEN_PLAY: [&str; 2] = ["enter", "exit"];

/// The front-end `material` cue that sets a screen's lighting zone
/// ([`fe3d::ZoneCue`], handler 0x4DCCE0).
#[derive(Clone, Copy, Debug)]
enum Lighting {
    /// The cues of the event the screen's enter function sends by name: the
    /// stats screen's 0x542560 sends `update_stats_lighting` (glyph
    /// `post_race_stats`, zone `default`) [D].
    Event(&'static str),
    /// The cue of an `enter` event that names this glyph of the screen: the
    /// results list's `titles` and the drift title `title_01` go to zone
    /// `leaderboards` [D cues; I that the screens' enter plays them].
    Enter(&'static str),
}

/// Where `Anim!96` stands on the results and the drift scoreboard: at the end
/// of the clip that the camera state after a race plays (0x537170 [D]), in
/// every window shape. [M] At 1280x1024 and 2560x1440 both boards' size and
/// place follow from this key (6.333 s) and the race's lens, to half a
/// percent; no other key gives the results' step to the left at 16:9 (x -30
/// instead of -29.48). `results_cam` itself moves no key [D].
const AFTER_RACE_CAMERA: &str = "chase_close_back_43";

/// Rows of a full results table: 0x54E010 sizes the list to twelve [D].
const FULL_TABLE: usize = 12;

const DEFS: [Def; 4] = [
    Def {
        screen: "screen/pause_leaderboards=leaderboards",
        camera_event: AFTER_RACE_CAMERA,
        rows: "gadget/list_items=",
        header: "gadget/list_titles=titles",
        visible: FULL_TABLE,
        content: &[
            ("null=race_results", Variant::Race),
            ("null=drift_results", Variant::Drift),
            ("null=le_mans_leaderboard", Variant::LeMans),
        ],
        // The shared Results states bind title_1 and table_title.
        title: &["title_1"],
        body: &["table_title"],
        // The race timer and the row arrows.
        hidden: &[
            "text=timer",
            ROW_ARROW,
        ],
        lighting: Lighting::Enter("titles"),
        play: SCREEN_PLAY,
        settled: &[],
    },
    Def {
        screen: "screen/drift_scoreboard=drift_scoreboard",
        camera_event: AFTER_RACE_CAMERA,
        rows: "gadget/drift_list_items=",
        header: "gadget/drift_list_titles=drift_titles",
        // [I] Row 7 would cover the total (rows 8 apart from y 36, the
        // total at -20).
        visible: 7,
        // states.xml binds both lists' content to these objects [D].
        content: &[("null=online_leaderboard", Variant::Any), ("null=event_standings", Variant::Any)],
        // The fixed title is from states.bin; 0x52E160 binds the other two.
        title: &["title_01"],
        body: &[],
        hidden: &[],
        lighting: Lighting::Enter("title_01"),
        play: SCREEN_PLAY,
        settled: &[],
    },
    Def {
        screen: "screen/post_race_stats=post_race_stats",
        // `Anim!96`'s event `post_race_stats_cam` [setcamera, Goto 1.333,
        // complete] places camera1 and the screen [D]. [M] With the race's
        // lens this is the original's size at 1920x1080.
        camera_event: "post_race_stats_cam",
        rows: "",
        header: "",
        visible: 0,
        content: &[],
        title: &[],
        body: &[],
        // The enter function 0x542560 hides the three statistic glyphs and
        // the presenter 0x53D460 writes only `chunky` and `norm_01` [D].
        hidden: &[STATS_SPARE],
        lighting: Lighting::Event("update_stats_lighting"),
        play: SCREEN_PLAY,
        settled: &[],
    },
    Def {
        screen: "screen/terminal_damage=terminal_damage",
        // The enter function 0x532080 sends no camera event [D]. [M] The board
        // stands 4 x 52.276 away at 2560x1440: key 0, and 1.333 as well.
        camera_event: "pausereset",
        rows: "",
        header: "",
        visible: 0,
        content: &[],
        title: &["title"],
        body: &[],
        hidden: &[],
        // 0x532080 [D].
        lighting: Lighting::Event("update_lighting_pause"),
        play: SCREEN_PLAY,
        settled: &[],
    },
];

/// The rows of the wreck page: 0x524270, 0x524330 and 0x5243D0 fill
/// `row_1`, `row_2` and `row_3` [D].
const WRECK_ROW: &str = "component/terminal_damage_row=row_";

/// A page of the career loading screen, in the original's order
/// (docs/FRONT_END_FLOW.md "Loading standings extras").
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LoadingBoard {
    Drivers(crate::post_race::View),
    Teams(crate::post_race::View),
    HallOfFame(crate::post_race::View),
    Sponsors(SponsorUpdate),
}

/// The sponsors' verdict on the last race: `player_sponsor_update`, or
/// `teammate_sponsor_update` for the team mate's (fill 0x54E580) [D].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SponsorUpdate {
    pub(crate) currency: grid_tools::career::currency::Currency,
    pub(crate) team_mate: bool,
    pub(crate) title: String,
    /// The driver judged.
    pub(crate) name: String,
    /// `sponsor_objective_update_total_header`.
    pub(crate) total: String,
    pub(crate) lines: Vec<SponsorLine>,
}

/// One placed sponsor, in slot order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SponsorLine {
    /// The sponsor's logo texture, whatever its case.
    pub(crate) logo: String,
    /// The major sponsor's label; empty for a minor one.
    pub(crate) major: String,
    pub(crate) met: bool,
    /// What the sponsor paid, 0 when the objective was missed.
    pub(crate) money: i64,
    /// The money as text, or `sponsor_objective_failed_report`.
    pub(crate) reward: String,
}

impl LoadingBoard {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Drivers(_) => "drivers",
            Self::Teams(_) => "teams",
            Self::HallOfFame(_) => "hall_of_fame",
            Self::Sponsors(s) if s.team_mate => "teammate_sponsors",
            Self::Sponsors(_) => "sponsors",
        }
    }

    /// The lighting zone the page's state sits in: `l_zone_straight_view` 4,
    /// `l_zone_screen` 2 [D flow.bin, states.bin].
    pub(crate) fn zone(&self) -> u8 {
        match self {
            Self::Drivers(_) | Self::Teams(_) | Self::HallOfFame(_) => 4,
            Self::Sponsors(_) => 2,
        }
    }

    fn def(&self) -> Def {
        match self {
            Self::Drivers(_) => loading_def("screen/leaderboards=driver_standings", &[("null=event_standings", Variant::Any)]),
            Self::Teams(_) => loading_def("screen/leaderboards=team_standings", &[("null=team_event", Variant::Any)]),
            Self::HallOfFame(_) => loading_def("screen/leaderboards=hall_of_fame", &[("null=hall_of_fame", Variant::Any)]),
            Self::Sponsors(s) => sponsors_def(s),
        }
    }

    /// The rows the board fills.
    fn rows(&self) -> usize {
        match self {
            Self::Drivers(v) | Self::Teams(v) | Self::HallOfFame(v) => v.table.len().saturating_sub(1),
            Self::Sponsors(s) => s.lines.len(),
        }
    }

    fn player_row(&self) -> Option<usize> {
        match self {
            Self::Drivers(v) | Self::Teams(v) | Self::HallOfFame(v) => v.player_row,
            Self::Sponsors(_) => None,
        }
    }

    /// The texture of the flag beside the driver of `row`.
    fn flag(&self, row: usize) -> Option<&str> {
        match self {
            Self::Drivers(v) | Self::Teams(v) | Self::HallOfFame(v) => v.identities.get(row)?.flag.as_deref(),
            Self::Sponsors(_) => None,
        }
    }

    /// The text `field` shows in `row` (the running total is the caller's).
    fn text(&self, field: Field, row: usize) -> String {
        let v = match self {
            Self::Sponsors(s) => {
                let line = s.lines.get(row);
                return match field {
                    Field::Title => s.title.clone(),
                    Field::Body => s.name.clone(),
                    Field::Sponsor(SponsorText::Total) => s.total.clone(),
                    Field::Sponsor(SponsorText::Major) => line.map_or_else(String::new, |l| l.major.clone()),
                    // The major sponsor's reward stands lower, under its label.
                    Field::Sponsor(SponsorText::Reward { major }) => line
                        .filter(|l| l.major.is_empty() != major)
                        .map_or_else(String::new, |l| l.reward.clone()),
                    _ => String::new(),
                };
            }
            Self::Drivers(v) | Self::Teams(v) | Self::HallOfFame(v) => v,
        };
        let cell = |i: usize, column| {
            let j = match column {
                Column::Position => 0,
                Column::Driver => 1,
                Column::Team => 2,
                Column::Car => 3,
                Column::Points => 4,
                _ => 5,
            };
            v.table[i][j].clone()
        };
        match field {
            Field::Title => v.title.clone(),
            Field::Body => v.body.clone(),
            Field::Header(column) => cell(0, column),
            Field::Cell(column) => cell(row + 1, column),
            _ => String::new(),
        }
    }
}

/// `sponsors_objective_root`: eight sponsor gadgets in two columns. Its enter
/// and exit events, and with them the heights of the title and the total,
/// are chosen by the number of lines: the sponsors rounded up to pairs
/// (0x523080, `enter_%d_line`) [D].
fn sponsors_def(s: &SponsorUpdate) -> Def {
    const PLAY: [[&str; 2]; 4] = [
        ["enter_1_line", "exit_1_line"],
        ["enter_2_line", "exit_2_line"],
        ["enter_3_line", "exit_3_line"],
        ["enter_4_line", "exit_4_line"],
    ];
    Def {
        screen: if s.team_mate { "screen/sponsors_objective=teammate_sponsors" } else { "screen/sponsors_objective=sponsors_objective" },
        camera_event: "",
        rows: SPONSOR_ROWS,
        header: "",
        visible: grid_tools::career::state::SPONSOR_SLOTS,
        content: &[],
        title: &["title"],
        body: &["team"],
        hidden: &["component/sponsor_objective_dust=explosion"],
        lighting: Lighting::Enter("titles"),
        play: PLAY[s.lines.len().div_ceil(2).clamp(1, PLAY.len()) - 1],
        settled: &["show_reward_passed"],
    }
}

/// The node of the sponsor page and its enter event.
pub(crate) fn sponsor_screen(s: &SponsorUpdate) -> (&'static str, &'static str) {
    let def = sponsors_def(s);
    (def.screen, def.play[0])
}

const SPONSOR_ROWS: &str = "gadget/sponsor_objective=";
/// The order the gadgets turn up in: the left column, then the right one
/// (table 0xCC3CF4) [D].
const REVEAL_ORDER: [usize; grid_tools::career::state::SPONSOR_SLOTS] = [0, 2, 4, 6, 1, 3, 5, 7];
/// `spin_pause_time` of the sponsor pages (states.xml) [D]: the pause before
/// each gadget's `show_reward_*`.
const REVEAL_PAUSE: f32 = 0.4;

/// When gadget `row` of `rows` starts to turn up and its place in the
/// order; `event` is its event's length. Every pause starts when the gadget
/// before it is done (0x53EB80) [D].
pub(crate) fn reveal(row: usize, rows: usize, event: f32) -> (f32, usize) {
    let turn = REVEAL_ORDER.iter().filter(|&&r| r < rows).position(|&r| r == row).unwrap_or(0);
    (REVEAL_PAUSE + turn as f32 * (REVEAL_PAUSE + event), turn)
}

/// A row's change of place, which these boards never show (0x54E010,
/// 0x5136F0) [D].
const ROW_ARROW: &str = "{30}component/leaderboard_arrow=arrow";

/// How far behind its place a loading table's part is blended: depth hides what
/// lies behind, but the pieces are drawn by their centres, and the far side of
/// the tilted panel sorts behind the panel's centre. First the panel's face, then its frame, then
/// the rows' bars and the scroll bar, then the flags, then text.
fn table_layer(item: &Item, backdrop: bool) -> f32 {
    match (&item.shape, item.gate) {
        (Shape::Text { .. }, _) => 0.,
        (_, Gate { badge: true, .. }) => -5e3,
        (_, Gate { row: true, .. } | Gate { scrollbar: true, .. }) => -1e4,
        (_, Gate { track: true, .. }) => -1.5e4,
        _ if backdrop => -3e4,
        _ => -2e4,
    }
}

/// The scroll bar of a table that shows `visible` of `rows`: its place at the
/// top, shortened to that share of its track, and how far one row moves it.
fn thumb(world: Mat4, bounds: &[f32; 6], visible: usize, rows: usize) -> (Mat4, Vec3) {
    let (low, high) = (bounds[1], bounds[4]);
    let share = visible as f32 / rows as f32;
    let top = Vec3::Y * high;
    let place = world * Mat4::from_translation(top) * Mat4::from_scale(Vec3::new(1., share, 1.)) * Mat4::from_translation(-top);
    (place, world.transform_vector3(Vec3::Y * (low - high)) / rows as f32)
}

const fn loading_def(screen: &'static str, content: &'static [(&'static str, Variant)]) -> Def {
    // The title and list objects are selected by ScreenLimboBase in states.bin.
    Def {
        screen,
        camera_event: "",
        rows: "gadget/list_items=",
        header: "gadget/list_titles=titles",
        visible: 12,
        content,
        title: &["title_1"],
        body: &["table_title"],
        hidden: &["text=timer", "text=title_0", ROW_ARROW],
        lighting: Lighting::Enter("titles"),
        play: SCREEN_PLAY,
        settled: &[],
    }
}

/// The statistic glyphs of the stats screen: the big first page and the
/// normal one (`post_race_stats_root`) [D].
const STATS_CHUNKY: &str = "component/post_race_stats_chunky=chunky";
const STATS_NORMAL: &str = "component/post_race_stats_normal=norm_01";
const STATS_SPARE: &str = "component/post_race_stats_normal=norm_02";

// ------------------------------------------------------------------ the board

/// What the fourth results column holds (post_race `view_with`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fourth {
    #[default]
    Team,
    Class,
    Points,
    Round,
    TougeLeg,
}

/// The results the art shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub view: crate::post_race::View,
    pub drift: bool,
    pub fourth: Fourth,
    pub screen: Screen,
}

/// Written by the post-race screen: the results to draw, `None` to hide.
#[derive(Resource, Default)]
pub struct Shown {
    pub board: Option<Board>,
}

/// The pill under the mouse or a finger, and whether it was pressed now; and
/// where the pills end, as a share of the window's height.
#[derive(Resource, Default)]
pub struct PointedPill(pub crate::menu_panel::Pointed, pub Option<f32>);

/// Where the drawn pills lie in the window's shares (left, top, right,
/// bottom).
fn pill_areas(live: &Live, camera: &Transform, projection: &Projection) -> Vec<[f32; 4]> {
    let Some(board) = &live.board else {
        return Vec::new();
    };
    let to_clip = projection.get_clip_from_view() * camera.to_matrix().inverse();
    let screen = &live.screens[board.screen as usize];
    let rows = board.view.table.len().saturating_sub(1);
    let place = live.place;
    (0..board.view.buttons.len())
        .map(|k| {
            let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
            for item in screen.items.iter().filter(|i| i.strip.is_some()) {
                let Some(world) = screen.rest(item, Some(k), rows) else {
                    continue;
                };
                for corner in corners(&item.bounds) {
                    let at = to_clip * world * corner.extend(1.);
                    if at.w > 0. {
                        let at = Vec2::new(0.5 + 0.5 * at.x / at.w, 0.5 - 0.5 * at.y / at.w);
                        lo = lo.min(at);
                        hi = hi.max(at);
                    }
                }
            }
            [place[0] + lo.x * place[2], place[1] + lo.y * place[3], place[0] + hi.x * place[2], place[1] + hi.y * place[3]]
        })
        .collect()
}

fn corners(b: &[f32; 6]) -> impl Iterator<Item = Vec3> + '_ {
    (0..8).map(|k| Vec3::new(b[if k & 1 == 0 { 0 } else { 3 }], b[if k & 2 == 0 { 1 } else { 4 }], b[if k & 4 == 0 { 2 } else { 5 }]))
}

/// The pill of `areas` at `point`.
fn pill_at(areas: &[[f32; 4]], point: Vec2) -> Option<usize> {
    areas.iter().position(|a| point.x >= a[0] && point.x <= a[2] && point.y >= a[1] && point.y <= a[3])
}

/// The mouse and touch on the drawn pills. AUTHORED: the original's menus
/// have no pointer.
fn point_pills(
    live: Option<Res<Live>>,
    replay: Option<Res<crate::replay::Replay>>,
    cameras: Query<(&Transform, &Projection), With<ResultsCamera>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    (buttons, touches): (Option<Res<ButtonInput<MouseButton>>>, Option<Res<Touches>>),
    mut last: Local<Option<Vec2>>,
    mut out: ResMut<PointedPill>,
) {
    use crate::input::MenuDevice;
    *out = Default::default();
    let Some(window) = windows.iter().next() else {
        return;
    };
    let live = live.filter(|live| live.board.is_some());
    let areas = live.as_ref().and_then(|live| cameras.get(live.camera).ok().map(|(camera, projection)| pill_areas(live, camera, projection)));
    // In steps, so that the page is not laid out anew for less.
    let foot = areas.iter().flatten().map(|area| area[3]).filter(|y| y.is_finite()).reduce(f32::max);
    out.1 = foot.map(|y| (y * 200.).ceil() / 200.);
    let cursor = window.cursor_position();
    // The first place seen is not a movement (menu_panel.rs `Pointer`).
    let moved = cursor.is_some() && last.is_some_and(|last| Some(last) != cursor);
    if cursor.is_some() {
        *last = cursor;
    }
    let clicked = buttons.is_some_and(|b| b.just_pressed(MouseButton::Left));
    let finger = touches.and_then(|t| t.iter_just_pressed().next().map(|t| t.position()));
    let point = match (finger, cursor) {
        (Some(finger), _) => (finger, true, MenuDevice::Touch),
        (None, Some(cursor)) if moved || clicked => (cursor, clicked, MenuDevice::Mouse),
        _ => return,
    };
    if replay.is_some_and(|replay| replay.owns_input()) {
        return;
    }
    let (at, pressed, device) = point;
    if let Some(k) = pill_at(&areas.unwrap_or_default(), at / window.size()) {
        out.0.line = Some(k);
        out.0.nav.select = pressed;
        out.0.device = Some(device);
    }
}

/// True once the art is loaded and spawned: the post-race panel then leaves
/// the results to it.
#[derive(Resource, Default)]
pub struct Ready(pub bool);

// ------------------------------------------------------------------ gates

/// Which content variant (`library_simple=content` child) a node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Any,
    Race,
    Drift,
    LeMans,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gate {
    hidden: bool,
    variant: Variant,
    row: bool,
    header: bool,
    bar: bool,
    scrollbar: bool,
    /// What the scroll bar runs in.
    track: bool,
    badge: bool,
    /// Which background component the row count selects (true = scroll).
    chrome_scroll: Option<bool>,
    /// A stats page glyph: drawn only on its page (`true`: the big one).
    page: Option<bool>,
}

/// The gate of a node of screen `def` from its name and its ancestors'
/// (`names[0]` the node, then up to the screen).
fn gate(names: &[&str], def: &Def) -> Gate {
    let any = |n: &str| names.contains(&n);
    fn rows<'a>(n: &'a str, def: &Def) -> Option<&'a str> {
        if def.rows.is_empty() { None } else { n.strip_prefix(def.rows) }
    }
    let row = names.iter().any(|n| rows(n, def) == Some("0"));
    let image_flag = any("library/image_flag=flag");
    let hidden = names.iter().any(|n| def.hidden.contains(n) || rows(n, def).is_some_and(|k| k != "0"))
        || (image_flag && !row)
        || names.first() == Some(&"scroller_v_manual=centre_face");
    let variant = names
        .windows(2)
        .find(|w| w[1].ends_with("library_simple=content"))
        .map_or(Variant::Any, |w| def.content.iter().find(|c| c.0 == w[0]).map_or(Variant::Never, |c| c.1));
    Gate {
        hidden,
        variant,
        row,
        header: !def.header.is_empty() && any(def.header),
        // The bar under a row, the light one of the cursor under the player's;
        // the drift statistics' are always lit.
        bar: row && any("null=track_info_pill"),
        scrollbar: any("null=scrollbar"),
        track: any("{+1}null=scrollbar_bg"),
        badge: def.rows == DEFS[0].rows && row && (image_flag || any("library/le_mans_class=class")),
        chrome_scroll: if def.rows == DEFS[0].rows {
            if any(CHROME_SCROLL) {
                Some(true)
            } else if any(CHROME_FIXED) {
                Some(false)
            } else {
                None
            }
        } else {
            None
        },
        page: if any(STATS_CHUNKY) {
            Some(true)
        } else if any(STATS_NORMAL) {
            Some(false)
        } else {
            None
        },
    }
}

/// A results column as the text nodes name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Position,
    Driver,
    Time,
    Car,
    Team,
    Points,
    Class,
    Difference,
    /// The drift scoreboard's drift type and count.
    DriftType,
    Amount,
}

fn column(text: &str) -> Option<Column> {
    Some(match text {
        "position" => Column::Position,
        "driver" => Column::Driver,
        "time" | "score" => Column::Time,
        "car" => Column::Car,
        "team" => Column::Team,
        "points" => Column::Points,
        "class" => Column::Class,
        "difference" => Column::Difference,
        "drift_type" => Column::DriftType,
        "amount" | "drift_amount" => Column::Amount,
        _ => return None,
    })
}

/// The `View` table column a text node shows [I].
fn view_column(c: Column, fourth: Fourth) -> Option<usize> {
    match c {
        Column::Position => Some(0),
        Column::Driver => Some(1),
        Column::Time => Some(2),
        Column::Car => Some(3),
        Column::Team => (!matches!(fourth, Fourth::Points | Fourth::Class)).then_some(4),
        Column::Points => match fourth {
            Fourth::Points => Some(4),
            Fourth::TougeLeg => Some(5),
            _ => None,
        },
        Column::Class => (fourth == Fourth::Class).then_some(4),
        Column::Difference => (fourth == Fourth::Round).then_some(5),
        Column::DriftType => Some(0),
        Column::Amount => Some(1),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Title,
    Body,
    Header(Column),
    Cell(Column),
    /// A drift statistic (`View::stats` index): its label, or its value.
    Stat(usize, bool),
    ScoreboardPlayer,
    ScoreboardEvent,
    /// The label of a pill of the strip ([`Strip`]).
    Pill,
    /// A line of the stats page (`View::stat`): 0 the title, 1 the value,
    /// 2 the detail.
    Line(usize),
    /// A text of the wreck page (`View::wreck` index).
    Wreck(usize),
    /// A text of the sponsor pages.
    Sponsor(SponsorText),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SponsorText {
    Major,
    /// `major_reward` or `minor_reward`.
    Reward { major: bool },
    Total,
    Value,
}

/// What a node of a sponsor gadget shows by the sponsor's verdict (0x54E580
/// and the reveal 0x53EB80) [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SponsorPart {
    /// `tick_cross`: the tick or the cross.
    Mark,
    /// The sponsor's own logo.
    Logo,
    /// `pill` of a met objective (`true`), `pill01` of a missed one.
    Pill(bool),
}

fn sponsor_part(names: &[&str]) -> Option<SponsorPart> {
    names.iter().find_map(|n| match *n {
        "library/tick_cross=tick_cross" => Some(SponsorPart::Mark),
        "library/sponsor_logo=logo" => Some(SponsorPart::Logo),
        "object/pill_sponsor_objectives=pill" => Some(SponsorPart::Pill(true)),
        "object/pill_sponsor_objectives_2=pill01" => Some(SponsorPart::Pill(false)),
        _ => None,
    })
}

/// The stats page line a text node shows: the presenter 0x53D460 fills
/// `chunky.6.6`, `.5.5`, `.4.4` (title, value, detail) on the big page and
/// `norm_01.1.1`, `.2.2`, `.3.3` on the normal one [D].
fn line(text: &str, page: bool) -> Option<usize> {
    let text = text.split('!').next()?;
    let order: [&str; 3] = if page { ["6", "5", "4"] } else { ["1", "2", "3"] };
    order.iter().position(|t| *t == text)
}

/// The drift statistic a node belongs to: its `drift_cursor_half` or
/// `drift_cursor_total` glyph, by the states.xml item id [D].
fn stat(names: &[&str]) -> Option<usize> {
    names
        .iter()
        .find_map(|n| n.strip_prefix("component/drift_cursor_half=").or_else(|| n.strip_prefix("component/drift_cursor_total=")))
        .and_then(|k| crate::post_race::DRIFT_STATS.iter().position(|s| *s == k))
}

fn field(names: &[&str], g: &Gate, def: &Def) -> Option<Field> {
    let text = names.first()?.strip_prefix("text=")?;
    if def.screen == Screen::Wreck.def().screen {
        let row = names.iter().find_map(|n| n.strip_prefix(WRECK_ROW)).and_then(|k| k.parse::<usize>().ok());
        return match (row, text) {
            (None, "title") => Some(Field::Title),
            (None, "header") => Some(Field::Wreck(0)),
            (None, "subheader") => Some(Field::Wreck(1)),
            (Some(row @ 1..=3), "title") => Some(Field::Wreck(2 * row)),
            (Some(row @ 1..=3), "result") => Some(Field::Wreck(2 * row + 1)),
            _ => None,
        };
    }
    if def.title.contains(&text) {
        return Some(Field::Title);
    }
    if def.body.contains(&text) {
        return Some(Field::Body);
    }
    if def.rows == SPONSOR_ROWS {
        return Some(Field::Sponsor(match text {
            "major" => SponsorText::Major,
            "major_reward" => SponsorText::Reward { major: true },
            "minor_reward" => SponsorText::Reward { major: false },
            "total" => SponsorText::Total,
            "value" => SponsorText::Value,
            _ => return None,
        }));
    }
    if def.screen == Screen::DriftScoreboard.def().screen {
        match text {
            "title_00" => return Some(Field::ScoreboardPlayer),
            "table_title" => return Some(Field::ScoreboardEvent),
            _ => {}
        }
    }
    if let Some(page) = g.page {
        return line(text, page).map(Field::Line);
    }
    if let Some(i) = stat(names) {
        // states.xml binds `drift_type` (`total` in the total) to the label;
        // `score` shows the value [D].
        return match text {
            "drift_type" | "total" => Some(Field::Stat(i, false)),
            "score" => Some(Field::Stat(i, true)),
            _ => None,
        };
    }
    // The Le Mans time column uses different names at the same position
    // in the heading (difference) and the repeated row (points).
    let c = match (g.variant, g.header, column(text)?) {
        (Variant::LeMans, true, Column::Difference) | (Variant::LeMans, false, Column::Points) => Column::Time,
        (_, _, column) => column,
    };
    if g.row {
        Some(Field::Cell(c))
    } else if g.header {
        Some(Field::Header(c))
    } else {
        None
    }
}

/// The first data row drawn of `visible`: the player's row in the middle of
/// the window.
fn window(rows: usize, player: Option<usize>, visible: usize) -> usize {
    if rows <= visible {
        return 0;
    }
    player.unwrap_or(0).saturating_sub(visible / 2).min(rows - visible)
}

/// The string a text field shows for `board` (row `slot` of the window).
fn text_of(field: Field, slot: Option<usize>, board: &Board) -> String {
    let v = &board.view;
    let cell = |row: usize, c: Column| {
        view_column(c, board.fourth).and_then(|i| v.table.get(row).map(|r| r[i].clone())).unwrap_or_default()
    };
    match field {
        Field::Title => v.title.clone(),
        Field::Body => v.body.clone(),
        Field::Header(Column::Team) if matches!(board.fourth, Fourth::Points | Fourth::Class) => {
            v.team_header.clone()
        }
        Field::Header(c) => cell(0, c),
        Field::Cell(Column::Team)
            if board.fourth != Fourth::Round && !v.identities.is_empty() =>
        {
            row_identity(slot, board).and_then(|identity| identity.team.clone()).unwrap_or_default()
        }
        Field::Cell(c) => {
            let rows = v.table.len().saturating_sub(1);
            let start = window(rows, v.player_row.map(|p| p.saturating_sub(1)), board.screen.def().visible);
            let row = start + slot.unwrap_or(0);
            if c == Column::Difference && board.fourth == Fourth::TougeLeg {
                v.touge_gaps.get(row).cloned().unwrap_or_default()
            } else {
                cell(1 + row, c)
            }
        }
        Field::Stat(i, value) => v.stats.get(i).map(|s| s[usize::from(value)].clone()).unwrap_or_default(),
        Field::ScoreboardPlayer | Field::ScoreboardEvent => v.scoreboard_headings.as_ref()
            .map(|headings| headings[usize::from(field == Field::ScoreboardEvent)].clone()).unwrap_or_default(),
        Field::Pill => slot.and_then(|k| v.buttons.get(k)).cloned().unwrap_or_default(),
        Field::Wreck(k) => v.wreck.as_ref().map(|texts| texts[k].clone()).unwrap_or_default(),
        Field::Line(k) => v.stat.as_ref().map(|p| p.lines[k].clone()).unwrap_or_default(),
        // Only on the loading screen ([`LoadingBoard::text`]).
        Field::Sponsor(_) => String::new(),
    }
}

fn row_identity(slot: Option<usize>, board: &Board) -> Option<&crate::post_race::ResultIdentity> {
    let rows = board.view.table.len().saturating_sub(1);
    let player = board.view.player_row.map(|p| p.saturating_sub(1));
    let start = window(rows, player, board.screen.def().visible);
    board.view.identities.get(start + slot?)
}

/// Whether row `slot` of the window is the player's row.
fn on_player_row(slot: Option<usize>, board: &Board) -> bool {
    let rows = board.view.table.len().saturating_sub(1);
    let player = board.view.player_row.map(|p| p.saturating_sub(1));
    slot.is_some_and(|k| Some(window(rows, player, board.screen.def().visible) + k) == player)
}

/// Whether an item of `gate` in row `slot` is drawn for `board`.
fn visible(gate: &Gate, slot: Option<usize>, board: &Board) -> bool {
    let variant = match gate.variant {
        Variant::Any => true,
        Variant::Race => !board.drift && board.fourth != Fourth::Class,
        Variant::Drift => board.drift,
        Variant::LeMans => board.fourth == Fourth::Class,
        Variant::Never => false,
    };
    let rows = board.view.table.len().saturating_sub(1);
    let player = board.view.player_row.map(|p| p.saturating_sub(1));
    let shown = board.screen.def().visible;
    let start = window(rows, player, shown);
    let row = slot.map(|k| start + k);
    variant
        && !gate.hidden
        && row.is_none_or(|r| r < rows)
        && (!(gate.scrollbar || gate.track) || rows > shown)
        && gate.chrome_scroll.is_none_or(|scroll| scroll == (rows > shown))
        && gate.page.is_none_or(|big| board.view.stat.as_ref().is_some_and(|p| p.big == big))
}

// ------------------------------------------------------------------ pose

pub(crate) const IDENTITY: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

/// `saved` with the translation, rotation and scale the channels give at `t`.
pub(crate) fn animated(saved: &[f32; 16], channels: &[&osd::Channel], t: f32) -> [f32; 16] {
    let (mut s, mut r, mut p) = Mat4::from_cols_array(saved).to_scale_rotation_translation();
    for c in channels {
        if c.components.len() != 3 {
            continue;
        }
        let v = Vec3::new(c.components[0].sample(t), c.components[1].sample(t), c.components[2].sample(t));
        match c.semantic {
            osd::Semantic::Translation => p = v,
            osd::Semantic::Scale => s = v,
            osd::Semantic::Rotation => r = Quat::from_euler(EulerRot::ZYX, v.z, v.y, v.x),
            _ => {}
        }
    }
    Mat4::from_scale_rotation_translation(s, r, p).to_cols_array()
}

pub(crate) fn targets(c: &osd::Channel, n: &osd::Node) -> bool {
    c.target == n.id || c.target == n.name()
}

/// The camera pose of the results screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    time: f32,
    eye: Vec3,
    target: Vec3,
    fov_degrees: f32,
}

/// The camera pose at time `time` of `anim`.
fn pose_at(s: &osd::Scene, anim: &osd::Animation, camera: usize, target: usize, time: f32) -> Pose {
    let world = |node: usize, t: f32| world_at(s, anim, node, t);
    let fov_degrees = anim
        .channels
        .iter()
        .find(|c| c.semantic == osd::Semantic::Fov && targets(c, &s.nodes[camera]))
        .and_then(|c| c.components.first())
        .map(|k| k.sample(time))
        .or_else(|| s.cameras.iter().find(|c| c.node == camera).map(|c| c.fov_degrees))
        .unwrap_or(45.);
    Pose { time, eye: world(camera, time), target: world(target, time), fov_degrees }
}

/// A node's world position at time `t` of `anim`.
fn world_at(s: &osd::Scene, anim: &osd::Animation, node: usize, t: f32) -> Vec3 {
    let mut chain = vec![node];
    while let Some(p) = s.nodes[*chain.last().unwrap()].parent {
        chain.push(p);
    }
    let mut w = IDENTITY;
    for &n in chain.iter().rev() {
        let channels: Vec<&osd::Channel> = anim.channels.iter().filter(|c| targets(c, &s.nodes[n])).collect();
        w = grid_formats::scene::compose(&animated(&s.nodes[n].local, &channels, t), &w);
    }
    Vec3::new(w[12], w[13], w[14])
}

/// The on-screen translation an animation of three-key slides gives a node:
/// its middle key, when the first key is the saved translation [I].
fn slide(channel: &osd::Channel, saved: Vec3) -> Option<Vec3> {
    if channel.semantic != osd::Semantic::Translation
        || channel.components.len() != 3
        || channel.components.iter().any(|c| c.0.len() != 3)
    {
        return None;
    }
    let at = |i: usize| Vec3::new(channel.components[0].0[i].value, channel.components[1].0[i].value, channel.components[2].0[i].value);
    let start = Vec3::new(
        channel.components[0].sample(0.),
        channel.components[1].sample(0.),
        channel.components[2].sample(0.),
    );
    ((start - saved).abs().max_element() < 0.01).then(|| at(1))
}

// ------------------------------------------------------------------ layout

#[derive(Clone, Debug)]
enum Shape {
    Static(osd::Mesh),
    Text { layout: osd::TextLayout, field: Field },
}

#[derive(Clone, Debug)]
struct Item {
    world: Mat4,
    /// Board background transforms after the numbered native row-count events.
    chrome_world: Vec<Mat4>,
    material: usize,
    family: u32,
    bounds: [f32; 6],
    shape: Shape,
    gate: Gate,
    /// The [`Layout::motions`] entries of the node and its ancestors.
    motion: Vec<usize>,
    /// In the pill strip: its [`Strip::nodes`] entry and the pill template
    /// (the root's child) it belongs to.
    strip: Option<(usize, usize)>,
    sponsor: Option<SponsorPart>,
}

/// Which event of a screen's own animations plays: the flow 0x4A6670 sends
/// the leaving screen `exit` and waits for it before the next screen's
/// `enter` [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Play {
    Enter,
    Exit,
}

/// A node of the screen that its own animation slides on `enter` and `exit`
/// (`helper=anim` of `leaderboards_root`: X -180 at frame 0, 0 at 1, 150 at
/// 2, each event 0.4 s) [D].
#[derive(Clone, Debug)]
struct Motion {
    channel: osd::Channel,
    /// The world matrix of the node's parent.
    parent: Mat4,
    /// The translation the layout placed it at.
    rest: Vec3,
    enter: Option<osd::Event>,
    exit: Option<osd::Event>,
    /// The frame `enter` ends at (where `exit` starts).
    held: f32,
    /// A row's own [`Def::settled`] event instead of the screen's.
    row: bool,
}

impl Motion {
    fn event(&self, play: Play) -> Option<&osd::Event> {
        match play {
            Play::Enter => self.enter.as_ref(),
            Play::Exit => self.exit.as_ref(),
        }
    }

    /// The animation frame `t` seconds into `play`.
    fn frame(&self, play: Play, t: f32) -> f32 {
        self.event(play).map_or(self.held, |e| e.at(self.held, t).0)
    }

    /// The channel's translation at `frame`.
    fn at(&self, frame: f32) -> Vec3 {
        let c = &self.channel.components;
        Vec3::new(
            c.first().map_or(self.rest.x, |k| k.sample(frame)),
            c.get(1).map_or(self.rest.y, |k| k.sample(frame)),
            c.get(2).map_or(self.rest.z, |k| k.sample(frame)),
        )
    }

    /// The world offset of the node at `frame` from where the layout put it,
    /// which is where `enter` leaves it: the authored move from the held
    /// frame. Some nodes rest a little away from their channel's held key
    /// (the results title: x 0.76 against 0.6), so the delta, not the
    /// absolute key, is applied [I].
    fn offset(&self, frame: f32) -> Vec3 {
        self.parent.transform_vector3(self.at(frame) - self.at(self.held))
    }
}

/// How long `play` runs on a screen: its longest event.
fn play_seconds(motions: &[Motion], play: Play) -> f32 {
    motions.iter().filter(|m| !m.row).filter_map(|m| m.event(play).map(|e| e.seconds(m.held))).fold(0., f32::max)
}

#[derive(Clone, Debug)]
struct MaterialDef {
    backdrop: bool,
    /// Its back faces are not drawn.
    one_sided: bool,
    values: fe3d::Values,
    /// 1 for the sharp reflection cube, 0 for the soft one.
    sharp: bool,
    dirt: Option<String>,
    pattern: Option<String>,
    diffuse: Option<String>,
    /// The DiffuseColour of the row states `player` and `deactivate` when the
    /// packages animate it ([`state_colours`]).
    states: [Option<Vec3>; 2],
    /// The values after the events `activate` and `deactivate` (the pills,
    /// [`event_values`]).
    events: [Option<fe3d::Values>; 2],
}

#[derive(Debug)]
struct Layout {
    pose: Pose,
    near: f32,
    far: f32,
    items: Vec<Item>,
    materials: Vec<MaterialDef>,
    /// World offset from one row to the next.
    pitch: Vec3,
    /// World offset of each authored row from the first.
    slots: Vec<Vec3>,
    /// The nodes the screen's `enter` and `exit` slide.
    motions: Vec<Motion>,
    /// The pill strip.
    strip: Option<Strip>,
    /// How far the hidden top line lifts the centred pile ([`pile_lift`]).
    lift: Option<Vec3>,
    /// What was left out, for the log.
    skipped: HashMap<&'static str, usize>,
}

/// The end times of the held windows of `a`: the key intervals over which a
/// DiffuseColour component that changes somewhere keeps its value, merged
/// where they touch.
///
/// Every animation of the row text colours (`text_pill_*#DiffuseColour` in
/// all three packages, without time ranges) has two: the row text holds 0.83
/// from 0.33 to 0.67 s and 0.10 from 1.00 to 1.33 s, while the cursor pill
/// (`pill_glow_txtrd_3`, same 1.67 s animations) is 0.10 at 0.67 s and eases
/// from orange at 1.00 s to 0.60 at 1.33 s. 0x54D270 sends each row
/// (`list.%d`, `list.%d.cursor`) the state `player`, `friends` or
/// `deactivate`. [I] The first window ends in `deactivate` (light text on the
/// grey panel) and the second in `player` (dark text on the lit pill); which
/// key range each state plays was not traced.
fn hold_ends(a: &osd::Animation) -> Vec<f32> {
    let mut spans: Vec<(f32, f32)> = a
        .channels
        .iter()
        .filter(|c| c.semantic == osd::Semantic::Parameter && c.target.ends_with("#DiffuseColour"))
        .flat_map(|c| &c.components)
        .filter(|curve| curve.0.iter().any(|k| (k.value - curve.0[0].value).abs() > 1e-4))
        .flat_map(|curve| {
            curve.0.windows(2).filter(|w| w[1].time > w[0].time && (w[1].value - w[0].value).abs() < 1e-4).map(|w| (w[0].time, w[1].time))
        })
        .collect();
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (start, end) in spans {
        match out.last_mut() {
            Some(last) if start <= last.1 + 1e-3 => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out.into_iter().map(|w| w.1).collect()
}

/// The DiffuseColour of each material `a` colours at the end of its second
/// and first held window ([`hold_ends`]): the `player` and `deactivate` row
/// states, by material id.
fn animation_states(a: &osd::Animation) -> Vec<(&str, [Option<Vec3>; 2])> {
    let ends = hold_ends(a);
    if ends.is_empty() {
        return Vec::new();
    }
    let at = |c: &osd::Channel, t: Option<&f32>| t.map(|&t| Vec3::new(c.components[0].sample(t), c.components[1].sample(t), c.components[2].sample(t)));
    a.channels
        .iter()
        .filter(|c| c.semantic == osd::Semantic::Parameter && c.components.len() >= 3)
        .filter_map(|c| c.target.split_once('#').filter(|(_, p)| *p == "DiffuseColour").map(|(id, _)| (id, c)))
        .map(|(id, c)| (id, [at(c, ends.get(1)), at(c, ends.first())]))
        .collect()
}

/// [`animation_states`] of `s` by material: from the shortest animation that
/// gives both states, else the shortest that gives one. [I] The 8.63 s
/// animation of fePersistentDatabase keys dozens of components together, and
/// their merged windows end at other times (the cursor pill would read 0.2 in
/// both states); the 1.67 s state animations of each component do not.
pub(crate) fn state_colours<'s>(s: &'s osd::Scene) -> HashMap<&'s str, [Option<Vec3>; 2]> {
    type Ranked = ((bool, f32), [Option<Vec3>; 2]);
    let mut best: HashMap<&str, Ranked> = HashMap::new();
    for a in &s.animations {
        let length = a.duration();
        for (id, states) in animation_states(a) {
            let rank = (states[0].is_none(), length);
            let e = best.entry(id).or_insert((rank, states));
            if rank < e.0 {
                *e = (rank, states);
            }
        }
    }
    best.into_iter().map(|(id, (_, states))| (id, states)).collect()
}

fn layout(scenes: &[&osd::Scene], def: &Def) -> Result<Layout, String> {
    let s0 = scenes[0];
    let find = |name: &str| s0.nodes.iter().position(|n| n.name() == name).ok_or(format!("no {name}"));
    let (screen, camera, target) = (find(def.screen)?, find(CAMERA)?, find(TARGET)?);
    let anim = s0
        .animations
        .iter()
        .position(|a| {
            a.channels.iter().any(|c| targets(c, &s0.nodes[camera])) && a.channels.iter().any(|c| targets(c, &s0.nodes[screen]))
        })
        .ok_or("no animation moves the camera with the screen")?;
    let a = &s0.animations[anim];
    let pose = match a.event(def.camera_event) {
        Some(e) => pose_at(s0, a, camera, target, e.at(0., f32::MAX).0),
        None => return Err(format!("no event {}", def.camera_event)),
    };
    let cam = s0.cameras.iter().find(|c| c.node == camera);
    layout_items(scenes, def, screen, Some(anim), pose, cam)
}

/// The results' title, table and pills are one pile, `stacker_top=button_stack`,
/// inside `anchor_y=anchor`. GlyphAnchorY (vtable 0xCBD148, factor (0, -0.5,
/// 0); update 0x480C00) keeps the pile's middle where the file has it, and the
/// stacker closes the place of a hidden child (0x498DF0) [D]. So a hidden top
/// line (`text=title_0`) lifts everything by half its place, and each row the
/// table lacks lowers the title and lifts the pills by half a row
/// ([`pile_shift`]). [M] 1.06 units for 12 rows, -2.74 for 8 in
/// the original at 2560x1440; 1.2 and -2.8 computed.
fn pile_lift(scenes: &[&osd::Scene], placed: &[osd_glyph::Placed], def: &Def) -> Option<Vec3> {
    let node = |i: usize| &scenes[placed[i].scene].nodes[placed[i].node];
    let pile = placed.iter().position(|p| {
        scenes[p.scene].nodes[p.node].name() == "stacker_top=button_stack" && p.parent.is_some_and(|q| node(q).name() == "anchor_y=anchor")
    })?;
    let top = |i: usize| node(i).local[13] + node(i).bounds[4];
    let lines = |shown: bool| {
        (0..placed.len())
            .filter(move |&i| placed[i].parent == Some(pile))
            .filter(move |&i| node(i).name().strip_prefix("text=").is_some_and(|name| def.title.contains(&name) == shown))
            .map(top)
            .reduce(f32::max)
    };
    let place = lines(false).zip(lines(true)).map_or(0., |(hidden, shown)| (hidden - shown).max(0.));
    Some(Mat4::from_cols_array(&placed[pile].world).transform_vector3(Vec3::Y * place * 0.5))
}

const CHROME_SCROLL: &str = "component/leaderboard_scroll=scroll";
const CHROME_FIXED: &str = "component/leaderboard_noscroll=noscroll";

/// Evaluate each authored row-count event on the background subtree. The
/// board slide, text, rows and camera keep their common layout transforms.
fn chrome_poses(
    scenes: &[&osd::Scene],
    placed: &[osd_glyph::Placed],
    item: usize,
    component: &str,
    capacity: usize,
    local: &dyn Fn(usize, usize) -> [f32; 16],
) -> Vec<Mat4> {
    type RowCountMotion<'a> = (&'a osd::Animation, Vec<&'a osd::Channel>);
    let mut path: Vec<([f32; 16], Option<RowCountMotion<'_>>)> = Vec::new();
    let mut at = Some(item);
    let max_rows = capacity.to_string();
    while let Some(i) = at {
        let p = &placed[i];
        let scene = scenes[p.scene];
        let node = &scene.nodes[p.node];
        if node.name() == component {
            if path.iter().all(|(_, binding)| binding.is_none()) {
                return Vec::new();
            }
            return (1..=capacity).map(|rows| {
                let event = rows.to_string();
                path.iter().rev().fold(p.world, |world, (rest, binding)| {
                    if let Some((animation, channels)) = binding
                        && let Some(step) = animation.event(&event)
                    {
                        let time = step.at(animation.default_frame, f32::MAX).0;
                        grid_formats::scene::compose(&animated(rest, channels, time), &world)
                    } else {
                        grid_formats::scene::compose(rest, &world)
                    }
                })
            }).map(|world| Mat4::from_cols_array(&world)).collect();
        }
        let binding = scene.animations.iter().find_map(|animation| {
            animation.event("1")?;
            animation.event(&max_rows)?;
            let channels: Vec<_> = animation.channels.iter().filter(|channel| {
                matches!(channel.semantic, osd::Semantic::Translation | osd::Semantic::Rotation | osd::Semantic::Scale)
                    && targets(channel, node)
            }).collect();
            (!channels.is_empty()).then_some((animation, channels))
        });
        path.push((local(p.scene, p.node), binding));
        at = p.parent;
    }
    Vec::new()
}

fn layout_items(
    scenes: &[&osd::Scene],
    def: &Def,
    screen: usize,
    pose_animation: Option<usize>,
    pose: Pose,
    cam: Option<&osd::Camera>,
) -> Result<Layout, String> {
    let s0 = scenes[0];
    // Scene-0 nodes the pose animation moves: the screen and its ancestors.
    let mut chain = HashSet::new();
    let mut i = Some(screen);
    while let Some(n) = i {
        chain.insert(n);
        i = s0.nodes[n].parent;
    }
    // Every translation channel of a node: the stats glyphs' slide
    // (`Anim!108`, `Anim!109`) comes after a two-key `explode` (`Anim!79`).
    let slides: Vec<HashMap<&str, Vec<&osd::Channel>>> = scenes
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let mut m = HashMap::new();
            for (ai, an) in s.animations.iter().enumerate() {
                if si == 0 && Some(ai) == pose_animation {
                    continue;
                }
                for c in an.channels.iter().filter(|c| c.semantic == osd::Semantic::Translation) {
                    m.entry(c.target.as_str()).or_insert_with(Vec::new).push(c);
                }
            }
            m
        })
        .collect();
    // Translation channels of animations with their own `enter` or `exit`.
    let moving: Vec<HashMap<&str, Vec<(&osd::Animation, &osd::Channel)>>> = scenes
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let mut m = HashMap::new();
            for (ai, an) in s.animations.iter().enumerate() {
                if (si == 0 && Some(ai) == pose_animation) || (an.event("enter").is_none() && an.event("exit").is_none()) {
                    continue;
                }
                for c in an.channels.iter().filter(|c| c.semantic == osd::Semantic::Translation) {
                    m.entry(c.target.as_str()).or_insert_with(Vec::new).push((an, c));
                }
            }
            m
        })
        .collect();
    // The animation that a named event of the screen (not the usual enter and
    // exit) moves a node with, and the event. Several glyphs use the same
    // node names, so the channel must start at the node's saved place.
    let settling = |si: usize, node: &osd::Node| -> Option<(&osd::Animation, Vec<&osd::Channel>, &osd::Event)> {
        let enter = (def.play != SCREEN_PLAY).then_some(def.play[0]);
        let saved = Vec3::new(node.local[12], node.local[13], node.local[14]);
        enter.iter().chain(def.settled).find_map(|name| {
            scenes[si].animations.iter().find_map(|a| {
                let event = a.event(name)?;
                let channels: Vec<_> = a.channels.iter().filter(|c| targets(c, node)).collect();
                let at = channels.iter().find(|c| c.semantic == osd::Semantic::Translation && c.components.len() == 3)?;
                let start = Vec3::from_array(std::array::from_fn(|k| at.components[k].sample(a.default_frame)));
                ((start - saved).abs().max_element() < 0.02).then_some((a, channels, event))
            })
        })
    };
    let local = |si: usize, n: usize| -> [f32; 16] {
        let node = &scenes[si].nodes[n];
        if let Some((a, channels, event)) = settling(si, node) {
            return animated(&node.local, &channels, event.at(a.default_frame, f32::MAX).0);
        }
        if si == 0 && chain.contains(&n) && let Some(animation) = pose_animation {
            let channels: Vec<&osd::Channel> = s0.animations[animation].channels.iter().filter(|c| targets(c, node)).collect();
            return animated(&node.local, &channels, pose.time);
        }
        let saved = Vec3::new(node.local[12], node.local[13], node.local[14]);
        let channels = slides[si].get(node.id.as_str()).or_else(|| slides[si].get(node.name()));
        match channels.and_then(|cs| cs.iter().find_map(|c| slide(c, saved))) {
            Some(p) => {
                let mut m = node.local;
                m[12..15].copy_from_slice(&p.to_array());
                m
            }
            None => node.local,
        }
    };
    let parent_world = {
        let mut w = IDENTITY;
        let mut up = Vec::new();
        let mut i = s0.nodes[screen].parent;
        while let Some(n) = i {
            up.push(n);
            i = s0.nodes[n].parent;
        }
        for &n in up.iter().rev() {
            w = grid_formats::scene::compose(&local(0, n), &w);
        }
        w
    };
    let placed = osd_glyph::expand_with(scenes, 0, screen, &parent_world, &local);
    let (strip, strip_index) = match Strip::find(scenes, &placed, &parent_world) {
        Some((s, index)) => (Some(s), index),
        None => (None, HashMap::new()),
    };
    let name = |p: &osd_glyph::Placed| scenes[p.scene].nodes[p.node].name();
    let at = |n: &str| placed.iter().find(|p| name(p) == n).map(|p| Vec3::new(p.world[12], p.world[13], p.world[14]));
    let pitch = match (at(&format!("{}0", def.rows)), at(&format!("{}1", def.rows))) {
        _ if def.rows.is_empty() => Vec3::ZERO,
        (Some(a), Some(b)) => b - a,
        _ => return Err(format!("{}: no row pitch", def.screen)),
    };
    let slots = (0..def.visible).map_while(|k| Some(at(&format!("{}{k}", def.rows))? - at(&format!("{}0", def.rows))?)).collect();
    let mut skipped: HashMap<&'static str, usize> = HashMap::new();
    let mut materials = Vec::new();
    let mut material_index = HashMap::new();
    let states: Vec<HashMap<&str, [Option<Vec3>; 2]>> = scenes.iter().map(|s| state_colours(s)).collect();
    let mut items = Vec::new();
    let mut motions = Vec::new();
    // Every animated ancestor moves the subtree; translations alone leave the
    // linear part of the world matrices as they are, so the moves add up.
    let mut motion_of: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut motion = |q: usize| -> Vec<usize> {
        let mut path = Vec::new();
        let mut at = Some(q);
        let mut known = Vec::new();
        while let Some(i) = at {
            if let Some(m) = motion_of.get(&i) {
                known = m.clone();
                break;
            }
            path.push(i);
            at = placed[i].parent;
        }
        for &i in path.iter().rev() {
            let pl = &placed[i];
            let node = &scenes[pl.scene].nodes[pl.node];
            let parent = pl.parent.map_or(Mat4::from_cols_array(&parent_world), |r| Mat4::from_cols_array(&placed[r].world));
            if let Some((an, channels, event)) = settling(pl.scene, node) {
                let held = event.at(an.default_frame, f32::MAX).0;
                let row = event.name != def.play[0];
                motions.extend(channels.iter().find(|c| c.semantic == osd::Semantic::Translation).map(|&c| Motion {
                    channel: c.clone(),
                    parent,
                    rest: Vec3::from_array(std::array::from_fn(|k| c.components[k].sample(held))),
                    enter: Some(event.clone()),
                    exit: an.event(def.play[1]).filter(|_| !row).cloned(),
                    held,
                    row,
                }));
                known.push(motions.len() - 1);
            } else if def.play != SCREEN_PLAY {
                // Only the screen's own events move it.
            } else if let Some(all) = moving[pl.scene].get(node.id.as_str()).or_else(|| moving[pl.scene].get(node.name())) {
                let saved = Vec3::new(node.local[12], node.local[13], node.local[14]);
                // Several glyphs use the same node names: the slide that
                // starts at the saved place, else the first.
                let &(an, c) = all.iter().find(|(_, c)| slide(c, saved).is_some()).unwrap_or(&all[0]);
                let enter = an.event("enter").cloned();
                // The frame the screen rests at: the slide key the layout put
                // the node at; else where an `enter` that sets the frame
                // leaves it; else the key nearest the saved pose (`text=team`
                // of Anim!59: an instant `enter`, then `exit` from frame 1) [I].
                let moves = |e: &osd::Event| e.steps.iter().any(osd::Step::changes_frame);
                let at = |t: f32| Vec3::from_array(std::array::from_fn(|k| c.components.get(k).map_or(saved[k], |k| k.sample(t))));
                let held = match (slide(c, saved), enter.as_ref().filter(|e| moves(e))) {
                    (Some(_), _) => c.components[0].0[1].time,
                    (None, Some(e)) => e.at(an.default_frame, f32::MAX).0,
                    (None, None) => c
                        .components
                        .first()
                        .and_then(|k| k.0.iter().map(|k| k.time).min_by(|a, b| at(*a).distance(saved).total_cmp(&at(*b).distance(saved))))
                        .unwrap_or(an.default_frame),
                };
                motions.push(Motion {
                    channel: c.clone(),
                    parent,
                    rest: slide(c, saved).unwrap_or(saved),
                    enter,
                    exit: an.event("exit").cloned(),
                    held,
                    row: false,
                });
                known.push(motions.len() - 1);
            }
            motion_of.insert(i, known.clone());
        }
        known
    };
    for (pi, p) in placed.iter().enumerate() {
        let node = &scenes[p.scene].nodes[p.node];
        let Some(render) = &node.render else {
            continue;
        };
        let mut names = vec![node.name()];
        let mut up = p.parent;
        while let Some(q) = up {
            names.push(name(&placed[q]));
            up = placed[q].parent;
        }
        let g = gate(&names, def);
        if g.hidden || g.variant == Variant::Never {
            *skipped.entry("gated").or_default() += 1;
            continue;
        }
        let m = &scenes[p.scene].materials[render.material];
        let (Some(family), Some(values)) = (fe3d::family(&m.effect), fe3d::values(m)) else {
            *skipped.entry("effect").or_default() += 1;
            continue;
        };
        let shape = match &node.text {
            Some(t) => match strip_index.contains_key(&pi).then_some(Field::Pill).or_else(|| field(&names, &g, def)) {
                Some(field) => Shape::Text { layout: t.clone(), field },
                None => {
                    *skipped.entry("text").or_default() += 1;
                    continue;
                }
            },
            None => Shape::Static(render.mesh.clone()),
        };
        // The centre faces are backdrops for the whole table. The transparent
        // sort uses mesh centres and can draw them over the authored headings.
        let backdrop = (g.chrome_scroll.is_some() && node.name() == "null=centre_face")
            || (def.screen == Screen::DriftScoreboard.def().screen
                && matches!(node.name(), "null=centre_face_0" | "null=centre_face_1"));
        let material = *material_index.entry((p.scene, render.material, backdrop, node.text.is_some())).or_insert_with(|| {
            let name = |n: &str| m.texture(n).map(str::to_owned);
            materials.push(MaterialDef {
                backdrop,
                one_sided: node.text.is_some() || fe3d::one_sided(m),
                values,
                sharp: m.texture("TR1").is_some_and(|t| t.contains("sharp")),
                dirt: name("TDirt1"),
                pattern: name("TPattern"),
                diffuse: name("TDiffuseMap"),
                states: states[p.scene].get(m.id.as_str()).copied().unwrap_or_default(),
                events: event_values(scenes[p.scene], m.id.as_str(), values),
            });
            materials.len() - 1
        });
        items.push(Item {
            world: Mat4::from_cols_array(&p.world),
            chrome_world: g.chrome_scroll.map_or_else(Vec::new, |scroll| {
                let branch = if scroll { CHROME_SCROLL } else { CHROME_FIXED };
                chrome_poses(scenes, &placed, pi, branch, def.visible, &local)
            }),
            material,
            family,
            bounds: node.bounds,
            shape,
            gate: g,
            motion: motion(pi),
            strip: strip_index.get(&pi).map(|&f| (f, strip.as_ref().and_then(|s| s.template(f)).unwrap_or(0))),
            sponsor: sponsor_part(&names),
        });
    }
    Ok(Layout {
        pose,
        near: cam.map_or(0.1, |c| c.near).max(0.1),
        far: cam.map_or(10000., |c| c.far),
        items,
        materials,
        pitch,
        slots,
        motions,
        strip,
        lift: pile_lift(scenes, &placed, def),
        skipped,
    })
}

/// The values `id`'s parameters take once the events `activate` and
/// `deactivate` of an animation of `s` have played: the pills' states
/// (`matinst=pill_glow_txtrd_2`: orange (1, 0.79, 0) with glow 0.2 after
/// `activate` PlayTo 1.0, 0.1 without glow after `deactivate` PlayTo 0.667;
/// the label `text_pill_optiontitles` 0.1 and 0.83) [D keys and events; I:
/// the strip's items take these states, the lit pill `activate`]. From the
/// shortest such animation (the first of equal ones); `None` where none
/// keys the material.
pub(crate) fn event_values(s: &osd::Scene, id: &str, base: fe3d::Values) -> [Option<fe3d::Values>; 2] {
    let mut best: Option<(f32, [Option<fe3d::Values>; 2])> = None;
    for a in &s.animations {
        let Some(values) = animation_values(a, id, base) else { continue };
        let length = a.duration();
        if best.as_ref().is_none_or(|b| length < b.0) {
            best = Some((length, values.map(Some)));
        }
    }
    best.map_or([None; 2], |b| b.1)
}

/// The same from one animation; `None` when it does not change the material.
pub(crate) fn animation_values(a: &osd::Animation, id: &str, base: fe3d::Values) -> Option<[fe3d::Values; 2]> {
    let at = |event| values_after(a, id, base, event);
    Some([at("activate")?, at("deactivate")?])
}

/// The material's values where an event of the animation leaves it.
pub(crate) fn values_after(a: &osd::Animation, id: &str, base: fe3d::Values, event: &str) -> Option<fe3d::Values> {
    values_at(a, id, base, a.event(event)?.at(a.default_frame, f32::MAX).0)
}

/// The material's values at `frame` of the animation; `None` when it does
/// not change the material.
pub(crate) fn values_at(a: &osd::Animation, id: &str, base: fe3d::Values, frame: f32) -> Option<fe3d::Values> {
    let mut values = None;
    for c in a.channels.iter().filter(|c| c.semantic == osd::Semantic::Parameter) {
        if let Some((_, parameter)) = c.target.split_once('#').filter(|(material, _)| *material == id) {
            let x: Vec<f32> = c.components.iter().map(|k| k.sample(frame)).collect();
            set_parameter(values.get_or_insert(base), parameter, &x);
        }
    }
    values
}

/// Sets the parameter `name` of `v` (the names [`fe3d::values`] reads).
fn set_parameter(v: &mut fe3d::Values, name: &str, x: &[f32]) {
    let Some(&first) = x.first() else {
        return;
    };
    match name {
        "DiffuseColour" if x.len() >= 3 => v.colour = Vec3::new(x[0], x[1], x[2]).extend(v.colour.w),
        "Alpha" => v.colour.w = first,
        "GlowAmount" => v.a.x = first,
        "Emmisive" => v.a.z = first,
        "SpecularLevel" => v.a.w = first,
        "FresnelMin" => v.b.x = first,
        "FresnelMax" => v.b.y = first,
        "FresnelPower" => v.b.z = first,
        "SpecularPow" => v.b.w = first,
        "DirtScale" => v.c.x = first,
        "DirtBlend" => v.c.y = first,
        "DirtGlowBlend" => v.c.z = first,
        "PatternScale" => v.c.w = first,
        "PatternBlend" => v.d.x = first,
        _ => {}
    }
}

// ------------------------------------------------------------------ pills

/// Pills a strip shows at most: states.xml's itemflow of the results
/// screens names `pills.0` to `pills.3` [D].
const MAX_PILLS: usize = 4;

/// How a node of the pill strip lays out its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Plain,
    /// `stacker_left` (GlyphStackerLeft, vtable 0xCBE810): the children
    /// along +x in the order of their load-time positions, each gap as at
    /// load (load 0x4AA580, re-flow 0x498DF0) [D].
    Stacker,
    /// `scaler_x` (GlyphScalerX, vtable 0xCBD2A0): stretches its `scalee`
    /// child along x over its other children (0x48C090) [D].
    Scaler,
    Scalee,
}

fn flow_kind(name: &str) -> Flow {
    if name.starts_with("stacker_left=") {
        Flow::Stacker
    } else if name.starts_with("scaler_x=") {
        Flow::Scaler
    } else if name.starts_with("scalee=") {
        Flow::Scalee
    } else {
        Flow::Plain
    }
}

#[derive(Clone, Debug)]
struct FlowNode {
    flow: Flow,
    parent: Option<usize>,
    /// By load-time position (a stacker's order).
    children: Vec<usize>,
    /// In the parent's frame.
    local: Mat4,
    /// The mesh's x span in the node's frame (render nodes only).
    own: Option<[f32; 2]>,
    /// A text node's layout and bounds: its label's span replaces `own`.
    text: Option<(osd::TextLayout, [f32; 6])>,
    /// A stacker's gap after each child (the last 0) and its start.
    gaps: Vec<f32>,
    start: f32,
}

/// A pill label's x span from its text layout, bounds and text.
type LabelSpan<'a> = dyn Fn(&osd::TextLayout, &[f32; 6], &str) -> Option<[f32; 2]> + 'a;

/// The pill strip of a screen: a `stacker_left` whose children are numbered
/// pill templates (`stacker_left=pill_stack` with `component/h_pill=0` and
/// `=1` on both results screens), with its subtree. The stacker message
/// SetSize (0x4AA940) shows the first `count` children and clones the last
/// (0x4AA7F0, every gap between pills then the template's) [D]; states.xml's
/// itemflow sizes it to the screen's pills [I: the post-race sender was not
/// found]. Each pill is `stacker_left=pill_build` of a left cap, a
/// `scaler_x` middle and a right cap; the middle's `scalee=center` stretches
/// over the label `text=pill_header`.
#[derive(Clone, Debug)]
struct Strip {
    /// The root stacker first, then its subtree in placed order.
    nodes: Vec<FlowNode>,
    /// The world matrix of the root's parent.
    base: Mat4,
}

/// Orders a stacker's children by their load-time positions and keeps the
/// gap after each and the first one's position (0x4AA580: pos = bound min,
/// size = max - min, gap = next pos - pos - size, the last 0) [D]. `spans`
/// are the children's x spans in the stacker's frame.
fn sort_stacker(n: &mut FlowNode, spans: &[Option<[f32; 2]>]) {
    let pos = |c: usize| spans[c].map_or(f32::MAX, |s| s[0]);
    n.children.sort_by(|&a, &b| pos(a).total_cmp(&pos(b)));
    let shown: Vec<[f32; 2]> = n.children.iter().filter_map(|&c| spans[c]).collect();
    n.start = shown.first().map_or(0., |s| s[0]);
    n.gaps = vec![0.; n.children.len()];
    let mut k = 0;
    for (i, &c) in n.children.iter().enumerate() {
        if spans[c].is_some() {
            n.gaps[i] = shown.get(k + 1).map_or(0., |next| next[0] - shown[k][1]);
            k += 1;
        }
    }
}

/// The x span `e` of a child in its parent's frame through `local`.
fn through(local: &Mat4, e: [f32; 2]) -> [f32; 2] {
    let (a, b) = (local.w_axis.x + local.x_axis.x * e[0], local.w_axis.x + local.x_axis.x * e[1]);
    [a.min(b), a.max(b)]
}

fn union(a: Option<[f32; 2]>, b: Option<[f32; 2]>) -> Option<[f32; 2]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].max(b[1])]),
        (a, b) => a.or(b),
    }
}

/// A pill template's number (`component/h_pill=1` is 1).
fn numbered(name: &str) -> Option<usize> {
    name.rsplit_once('=').and_then(|(_, k)| k.parse().ok())
}

impl Strip {
    /// The strip among `placed` ([`Strip`]) with the [`Strip::nodes`] entry
    /// of each placed node in it.
    fn find(scenes: &[&osd::Scene], placed: &[osd_glyph::Placed], parent_world: &[f32; 16]) -> Option<(Strip, HashMap<usize, usize>)> {
        let node = |i: usize| &scenes[placed[i].scene].nodes[placed[i].node];
        let children = |i: usize| placed.iter().enumerate().filter(move |(_, q)| q.parent == Some(i)).map(|(c, _)| c);
        let root = (0..placed.len()).find(|&i| {
            flow_kind(node(i).name()) == Flow::Stacker
                && children(i).next().is_some()
                && children(i).all(|c| numbered(node(c).name()).is_some())
        })?;
        // `expand` places a node before its children.
        let mut index = HashMap::from([(root, 0)]);
        let mut order = vec![root];
        for (i, p) in placed.iter().enumerate().skip(root + 1) {
            if p.parent.is_some_and(|q| index.contains_key(&q)) {
                index.insert(i, order.len());
                order.push(i);
            }
        }
        let world = |i: usize| Mat4::from_cols_array(&placed[i].world);
        let base = placed[root].parent.map_or(Mat4::from_cols_array(parent_world), world);
        let mut nodes: Vec<FlowNode> = order
            .iter()
            .map(|&i| {
                let n = node(i);
                let up = if i == root { base } else { placed[i].parent.map_or(base, world) };
                FlowNode {
                    flow: flow_kind(n.name()),
                    parent: if i == root { None } else { placed[i].parent.and_then(|q| index.get(&q).copied()) },
                    children: Vec::new(),
                    local: up.inverse() * world(i),
                    own: n.render.is_some().then_some([n.bounds[0], n.bounds[3]]),
                    text: n.text.clone().map(|t| (t, n.bounds)),
                    gaps: Vec::new(),
                    start: 0.,
                }
            })
            .collect();
        for f in 1..nodes.len() {
            if let Some(p) = nodes[f].parent {
                nodes[p].children.push(f);
            }
        }
        // The load-time extents (children after parents), then each
        // stacker's order, gaps and start (0x4AA580; pos = bound min, size =
        // max - min, gap = next pos - pos - size).
        let mut extent: Vec<Option<[f32; 2]>> = vec![None; nodes.len()];
        for f in (0..nodes.len()).rev() {
            let e = nodes[f].children.iter().fold(nodes[f].own, |e, &c| union(e, extent[c].map(|x| through(&nodes[c].local, x))));
            extent[f] = e;
        }
        let spans: Vec<Option<[f32; 2]>> = (0..nodes.len()).map(|c| extent[c].map(|e| through(&nodes[c].local, e))).collect();
        for n in nodes.iter_mut().filter(|n| n.flow == Flow::Stacker) {
            sort_stacker(n, &spans);
        }
        let map = order.iter().enumerate().map(|(f, &i)| (i, f)).collect();
        Some((Strip { nodes, base }, map))
    }

    /// The pill template (the root's child, in clone order) node `f` is in.
    fn template(&self, mut f: usize) -> Option<usize> {
        while let Some(p) = self.nodes[f].parent {
            if p == 0 {
                return self.nodes[0].children.iter().position(|&c| c == f);
            }
            f = p;
        }
        None
    }

    /// Lays out the subtree of `f` for `label`: the new local of each node
    /// under it in `locals`, and its x span in its own frame. `span` gives a
    /// text node's span for the label.
    fn flow(&self, f: usize, label: &str, span: &LabelSpan, locals: &mut [Option<Mat4>]) -> Option<[f32; 2]> {
        let n = &self.nodes[f];
        let own = match &n.text {
            Some((t, b)) => span(t, b, label).or(n.own),
            None => n.own,
        };
        match n.flow {
            Flow::Stacker => {
                // Re-flow 0x498DF0: each shown child's position moves to the
                // cursor, which advances by its size and gap.
                let mut cursor = n.start;
                let mut extent = own;
                for (i, &c) in n.children.iter().enumerate() {
                    let mut l = self.nodes[c].local;
                    if let Some(e) = self.flow(c, label, span, locals) {
                        l.w_axis.x += cursor - through(&l, e)[0];
                        let s = through(&l, e);
                        cursor = s[1] + n.gaps[i];
                        extent = union(extent, Some(s));
                    }
                    locals[c] = Some(l);
                }
                extent
            }
            Flow::Scaler => {
                // 0x48C090: B, the other children's span; S, the scalee's own;
                // scale = |B| / |S|; the scalee's local = T(B.min - S.min *
                // scale, saved y, saved z) * diag(scale, 1, 1); no margins in
                // the packages [D].
                let scalee = n.children.iter().copied().find(|&c| self.nodes[c].flow == Flow::Scalee);
                let mut b = None;
                for &c in n.children.iter().filter(|&&c| Some(c) != scalee) {
                    let l = self.nodes[c].local;
                    b = union(b, self.flow(c, label, span, locals).map(|e| through(&l, e)));
                    locals[c] = Some(l);
                }
                let mut extent = union(own, b);
                if let Some(s) = scalee {
                    let saved = self.nodes[s].local;
                    let e = self.flow(s, label, span, locals);
                    locals[s] = Some(match (b, e) {
                        (Some(b), Some(e)) if e[1] - e[0] > 1e-6 => {
                            let scale = (b[1] - b[0]) / (e[1] - e[0]);
                            let t = saved.w_axis.truncate();
                            Mat4::from_translation(Vec3::new(b[0] - e[0] * scale, t.y, t.z)) * Mat4::from_scale(Vec3::new(scale, 1., 1.))
                        }
                        _ => {
                            extent = union(extent, e.map(|e| through(&saved, e)));
                            saved
                        }
                    });
                }
                extent
            }
            Flow::Plain | Flow::Scalee => {
                let mut extent = own;
                for &c in &n.children {
                    let l = self.nodes[c].local;
                    extent = union(extent, self.flow(c, label, span, locals).map(|e| through(&l, e)));
                    locals[c] = Some(l);
                }
                extent
            }
        }
    }

    /// The world matrix of each node of each pill for `labels` (at most
    /// [`MAX_PILLS`]; `None` outside the pill's template), pill `k` a copy of
    /// template `min(k, last)`; a pill without label is hidden.
    fn place(&self, labels: &[String], span: &LabelSpan) -> Vec<Vec<Option<Mat4>>> {
        let root = &self.nodes[0];
        let m = root.children.len();
        let root_world = self.base * root.local;
        let mut cursor = root.start;
        let mut out = Vec::new();
        for (k, label) in labels.iter().enumerate().take(MAX_PILLS) {
            let mut worlds = vec![None; self.nodes.len()];
            if m == 0 || label.trim().is_empty() {
                out.push(worlds);
                continue;
            }
            let t = root.children[k.min(m - 1)];
            let mut locals = vec![None; self.nodes.len()];
            let mut l = self.nodes[t].local;
            if let Some(e) = self.flow(t, label, span, &mut locals) {
                l.w_axis.x += cursor - through(&l, e)[0];
                // A clone's gap is the template's between its last two.
                cursor = through(&l, e)[1] + root.gaps.get(k.min(m.saturating_sub(2))).copied().unwrap_or(0.);
            }
            locals[t] = Some(l);
            for f in 1..self.nodes.len() {
                if let (Some(l), Some(p)) = (locals[f], self.nodes[f].parent) {
                    let up = if p == 0 { Some(root_world) } else { worlds[p] };
                    worlds[f] = up.map(|w| w * l);
                }
            }
            out.push(worlds);
        }
        out
    }
}

// ------------------------------------------------------------------ loading

struct Prepared {
    /// Per screen, in the order of [`SCREENS`].
    layouts: Vec<Layout>,
    /// Bundle textures by name.
    images: HashMap<String, Image>,
    cubes: [Image; 2],
    fonts: HashMap<String, osd_scene::Font>,
    /// Per screen, the Bevy mesh of each static item.
    meshes: Vec<Vec<Option<Mesh>>>,
    /// Per screen, the lighting zone its enter sets.
    zones: Vec<ScreenZone>,
}

/// A screen's lighting zone of group `ingame` and the change's timing.
#[derive(Clone, Debug, PartialEq)]
struct ScreenZone {
    zone: String,
    lights: fe3d::Lights,
    delay: f32,
    duration: f32,
}

/// The zone changes `lighting` sends, from the front-end packages' events.
fn zone_cues(scenes: &[osd::Scene], lighting: Lighting) -> Vec<fe3d::ZoneCue> {
    let events = || scenes.iter().flat_map(|s| &s.animations).flat_map(|a| &a.events);
    match lighting {
        Lighting::Event(name) => events()
            .filter(|e| e.name == name)
            .map(fe3d::ZoneCue::of_event)
            .find(|c| !c.is_empty())
            .unwrap_or_default(),
        Lighting::Enter(glyph) => events()
            .filter(|e| e.name == "enter")
            .flat_map(fe3d::ZoneCue::of_event)
            .filter(|c| c.glyph.as_deref() == Some(glyph))
            .take(1)
            .collect(),
    }
}

/// The zone a screen enters: its last cue's, or [I] `leaderboards` at once
/// when the data has none.
fn screen_zone(xml: &str, cues: &[fe3d::ZoneCue]) -> ScreenZone {
    let (zone, delay, duration) = cues.last().map_or(("leaderboards", 0., 0.), |c| (c.zone.as_str(), c.delay, c.duration));
    let lights = fe3d::Lights::read(xml, "ingame", Some(zone)).unwrap_or_default();
    ScreenZone { zone: zone.to_string(), lights, delay, duration }
}


fn prepare(root: &Path, badges: &[String]) -> Result<Prepared, String> {
    let read = |p: &str| grid_formats::game_fs::read(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let bytes: Vec<Vec<u8>> = PACKAGES.iter().map(|p| read(p)).collect::<Result<_, _>>()?;
    let trees: Vec<pssg::Tree> =
        bytes.iter().zip(PACKAGES).map(|(b, p)| pssg::read_tree(b).map_err(|e| format!("{p}: {e}"))).collect::<Result<_, _>>()?;
    let scenes: Vec<osd::Scene> =
        trees.iter().zip(PACKAGES).map(|(t, p)| osd::read_scene(t).map_err(|e| format!("{p}: {e}"))).collect::<Result<_, _>>()?;
    let refs: Vec<&osd::Scene> = scenes.iter().collect();
    let layouts: Vec<Layout> = SCREENS.iter().map(|s| layout(&refs, s.def())).collect::<Result<_, _>>()?;
    let bundle_bytes = read(BUNDLE)?;
    let bundle = pssg::read_tree(&bundle_bytes).map_err(|e| format!("{BUNDLE}: {e}"))?;
    let mut images = layout_textures(&layouts, &bundle)?;
    let ids = badges.iter().map(String::as_str)
        .map(str::as_bytes).collect::<Vec<_>>();
    if let Ok(textures) = texture::read_named(&bundle, &ids) {
        for texture in textures {
            if let Ok(image) = bundle_image(&bundle, &texture) {
                images.insert(String::from_utf8_lossy(texture.id).into_owned(), image);
            }
        }
    }
    let (cubes, _) = osd_scene::cubes(&read, &[(CUBES, ["env_soft.dds", "env_sharp.dds"])])?;
    let fonts = layout_fonts(root, &layouts)?;
    let meshes = layouts
        .iter()
        .map(|l| {
            l.items
                .iter()
                .map(|i| match &i.shape {
                    Shape::Static(m) => Some(fe3d::mesh(m, &i.bounds, i.family)),
                    Shape::Text { .. } => None,
                })
                .collect()
        })
        .collect();
    let xml = String::from_utf8_lossy(&read(PARAMS)?).into_owned();
    let zones = SCREENS.iter().map(|s| screen_zone(&xml, &zone_cues(&scenes, s.def().lighting))).collect();
    Ok(Prepared { layouts, images, cubes, fonts, meshes, zones })
}

fn layout_textures(layouts: &[Layout], bundle: &pssg::Tree<'_>) -> Result<HashMap<String, Image>, String> {
    let wanted: HashSet<&str> = layouts
        .iter()
        .flat_map(|l| &l.materials)
        .flat_map(|m| [&m.dirt, &m.pattern, &m.diffuse])
        .filter_map(|t| t.as_deref())
        .collect();
    let ids: Vec<&[u8]> = wanted.iter().map(|w| w.as_bytes()).collect();
    let mut images = HashMap::new();
    for t in texture::read_named(bundle, &ids).map_err(|e| format!("{BUNDLE}: {e}"))? {
        images.insert(String::from_utf8_lossy(t.id).into_owned(), bundle_image(bundle, &t)?);
    }
    Ok(images)
}

pub(crate) fn bundle_image(bundle: &pssg::Tree<'_>, texture: &texture::Texture<'_>) -> Result<Image, String> {
    let wrap = texture::wrap(bundle, texture.id).unwrap_or([texture::Wrap::Repeat; 2]);
    let (dds, _) = texture.validated_dds();
    crate::texture_upload::image_linear_ui(&dds, osd_scene::sampler(wrap), RenderAssetUsages::RENDER_WORLD)
        .map_err(|e| format!("{}: {e}", String::from_utf8_lossy(texture.id)))
}

fn layout_fonts(root: &Path, layouts: &[Layout]) -> Result<HashMap<String, osd_scene::Font>, String> {
    let mut fonts = HashMap::new();
    for item in layouts.iter().flat_map(|l| &l.items) {
        if let Shape::Text { layout: t, .. } = &item.shape
            && !fonts.contains_key(&t.font)
        {
            let path = ["PSSG", "pssg"]
                .iter()
                .map(|ext| PathBuf::from(format!("frontend/fonts/{}.{ext}", t.font)))
                .find(|p| grid_formats::game_fs::is_file(root.join(p)))
                .ok_or(format!("font {} missing", t.font))?;
            let bytes = grid_formats::game_fs::read(root.join(&path)).map_err(|e| format!("{}: {e}", path.display()))?;
            let tree = pssg::read_tree(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            fonts.insert(t.font.clone(), osd_scene::font(osd::read_font(&tree).map_err(|e| format!("{}: {e}", path.display()))?));
        }
    }
    Ok(fonts)
}

fn loading_layouts(scene: &osd::Scene<'_>, boards: &[LoadingBoard]) -> Result<Vec<Layout>, String> {
    let root = scene.node(crate::fe_world::LOADING.root).ok_or("loading world root missing")?;
    boards.iter().map(|board| {
        let def = board.def();
        let screen = scene.node_in(root, def.screen)
            .ok_or_else(|| format!("no {}", def.screen))?;
        layout_items(&[scene], &def, screen, None, Pose::default(), None)
    }).collect()
}

/// The tick and the cross of `library/tick_cross` (b_persistent.pssg) [D].
const MARKS: [&str; 2] = ["tick_cross_cross", "tick_cross_tick"];
/// The sponsors' logos.
const LOGOS: &str = "frontend/b_garage.pssg";

/// The textures `wanted` of a bundle by their lower-case names: the sponsor
/// table and the bundle spell some logos in different cases.
fn textures_any_case(bundle: &pssg::Tree<'_>, wanted: &[&str]) -> Result<HashMap<String, Image>, String> {
    let ids: Vec<&[u8]> = (0..bundle.nodes.len())
        .filter(|&i| bundle.name(i) == b"TEXTURE")
        .filter_map(|i| bundle.string(i, b"id").ok())
        .filter(|id| wanted.iter().any(|w| w.as_bytes().eq_ignore_ascii_case(id)))
        .collect();
    texture::read_named(bundle, &ids)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|t| Ok((String::from_utf8_lossy(t.id).to_lowercase(), bundle_image(bundle, t)?)))
        .collect()
}

/// The marks and logos the sponsor pages of `boards` show; none without such
/// a page. A logo that is missing leaves its plate blank.
fn sponsor_images(root: &Path, persistent: &pssg::Tree<'_>, boards: &[LoadingBoard]) -> Result<HashMap<String, Image>, String> {
    let logos: Vec<&str> = boards
        .iter()
        .filter_map(|b| if let LoadingBoard::Sponsors(s) = b { Some(&s.lines) } else { None })
        .flatten()
        .map(|l| l.logo.as_str())
        .collect();
    if logos.is_empty() {
        return Ok(HashMap::new());
    }
    let mut images = textures_any_case(persistent, &MARKS)?;
    let bytes = grid_formats::game_fs::read(root.join(LOGOS)).map_err(|e| format!("{LOGOS}: {e}"))?;
    let garage = pssg::read_tree(&bytes).map_err(|e| format!("{LOGOS}: {e}"))?;
    images.extend(textures_any_case(&garage, &logos)?);
    Ok(images)
}

/// The reputation page is a page of the loading screen too, but no table: it
/// has no zone here.
#[cfg(test)]
#[test]
fn a_page_after_the_tables_leaves_their_light_alone() {
    use bevy::ecs::system::RunSystemOnce;
    let timing = crate::loading_screen::BoardTiming::default();
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Assets<Fe3dMaterial>>()
        .insert_resource(crate::loading_screen::Progress::new(true, vec![("reputation", timing)]))
        .insert_resource(LoadingLayouts {
            layouts: Vec::new(),
            materials: Vec::new(),
            zones: Vec::new(),
            lit: None,
            blend: fe3d::ZoneBlend::default(),
            pulse: fe3d::Pulse::default(),
        });
    app.world_mut().run_system_once(update_loading_boards).unwrap();
    assert_eq!(app.world().resource::<LoadingLayouts>().blend, fe3d::ZoneBlend::default());
}

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn loading_tables_bind_shipped_columns_and_assets() {
    let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let bytes = grid_formats::game_fs::read(root.join(PACKAGES[0])).unwrap();
    let tree = pssg::read_tree(&bytes).unwrap();
    let scene = osd::read_scene(&tree).unwrap();
    let table = LoadingBoard::Drivers(Default::default());
    let line = |major: &str, met| SponsorLine {
        logo: "sponsor_logo_LUCAS_0".into(), major: major.into(), met, money: 100, reward: "r".into(),
    };
    let sponsors = |team_mate, n: usize| LoadingBoard::Sponsors(SponsorUpdate {
        team_mate, total: "Total: ".into(), lines: (0..n).map(|i| line(if i == 0 { "Major" } else { "" }, i % 2 == 0)).collect(), ..Default::default()
    });
    let boards = [
        table, LoadingBoard::Teams(Default::default()), LoadingBoard::HallOfFame(Default::default()),
        sponsors(false, 8), sponsors(true, 3),
    ];
    let layouts = loading_layouts(&scene, &boards).unwrap();
    let bytes = grid_formats::game_fs::read(root.join(BUNDLE)).unwrap();
    let bundle = pssg::read_tree(&bytes).unwrap();
    let _ = layout_textures(&layouts, &bundle).unwrap();
    let fonts = layout_fonts(&root, &layouts).unwrap();
    let images = sponsor_images(&root, &bundle, &boards).unwrap();
    for name in MARKS.into_iter().chain(["sponsor_logo_lucas_0"]) {
        assert!(images.contains_key(name), "{name}");
    }
    let loading_root = scene.node("loading_root").unwrap();
    let position = |name| {
        let world = scene.world(scene.node_in(loading_root, name).unwrap());
        Vec3::new(world[12], world[13], world[14])
    };
    let eye = position("camera=load_cam");
    let target = position("target=load_cam");
    let view = Mat4::look_at_rh(eye, target, Vec3::Y);
    let projection = Mat4::perspective_rh(55.4_f32.to_radians(), 16. / 9., 0.1, 10_000.);
    for (layout, required) in layouts.iter().zip([
        &[Column::Position, Column::Driver, Column::Team, Column::Car, Column::Points][..],
        &[Column::Position, Column::Team, Column::Points][..],
        &[Column::Position, Column::Driver, Column::Team, Column::Points][..],
    ]) {
        assert!(layout.lift.is_some());
        for field in [Field::Title, Field::Body].into_iter()
            .chain(required.iter().flat_map(|&column| [Field::Header(column), Field::Cell(column)]))
        {
            let item = layout.items.iter().find(|item| matches!(&item.shape, Shape::Text { field: f, .. } if *f == field));
            let item = item.unwrap_or_else(|| panic!("missing loading field {field:?}"));
            let clip = (projection * view).project_point3(item.world.w_axis.truncate());
            assert!(clip.x.abs() < 1. && clip.y.abs() < 1. && (0. ..=1.).contains(&clip.z),
                "{field:?} outside loading camera: {clip:?}");
        }
        assert!(layout.pitch.length() > 0.);
        // The panel's face and frame, the bars, the text, and the drivers'
        // flags; no arrow of a row's move.
        let mut layers: Vec<_> = layout.items.iter().map(|i| table_layer(i, layout.materials[i.material].backdrop)).collect();
        layers.sort_by(f32::total_cmp);
        layers.dedup();
        let flags = layout.items.iter().any(|i| i.gate.badge);
        assert_eq!(layers, if flags { vec![-3e4, -2e4, -1.5e4, -1e4, -5e3, 0.] } else { vec![-3e4, -2e4, -1.5e4, -1e4, 0.] });
        assert!(layout.items.iter().filter(|i| i.gate.row && matches!(i.shape, Shape::Static(_))).all(|i| i.gate.bar || i.gate.badge));
        // The bar of a row is dark, and the player's light.
        let bar = layout.items.iter().find(|i| i.gate.bar).unwrap();
        let [player, other] = layout.materials[bar.material].states.map(|state| state.unwrap());
        assert!(player.x > 0.5 && (other.x - 0.1).abs() < 0.01, "{player:?} {other:?}");
        // The panel follows the rows, with and without a scroll bar.
        for scroll in [false, true] {
            assert!(layout.items.iter().any(|i| i.gate.chrome_scroll == Some(scroll) && i.chrome_world.first() != i.chrome_world.last()));
        }
        let bar = layout.items.iter().find(|i| i.gate.scrollbar).unwrap();
        let (place, travel) = thumb(bar.world, &bar.bounds, 12, 20);
        let y = |world: Mat4, at: usize| world.transform_point3(Vec3::Y * bar.bounds[at]).y;
        assert!((y(place, 4) - y(bar.world, 4)).abs() < 1e-3);
        assert!((y(place, 1) + travel.y * 8. - y(bar.world, 1)).abs() < 1e-2, "the last row brings it to the track's end");
        let track = (y(bar.world, 4) - y(bar.world, 1)) / layout.pitch.length();
        assert!((10. ..13.).contains(&track), "a track of {track} rows");
        assert!(play_seconds(&layout.motions, Play::Enter) > 0.);
        assert!(play_seconds(&layout.motions, Play::Exit) > 0.);
    }
    for (layout, board) in layouts.iter().zip(&boards).skip(3) {
        assert_eq!(layout.slots.len(), 8);
        // Two columns: the second gadget stands beside the first, the third below.
        assert!(layout.slots[1].x > 0. && layout.slots[1].y.abs() < 0.1 && layout.slots[2].y < 0., "{:?}", layout.slots);
        assert!((play_seconds(&layout.motions, Play::Enter) - 0.4).abs() < 0.01 && play_seconds(&layout.motions, Play::Exit) > 0.);
        assert_eq!(layout.motions.iter().filter(|m| m.row).count(), 1);
        let on_screen = |world: Vec3| {
            let clip = (projection * view).project_point3(world);
            clip.x.abs() < 1. && clip.y.abs() < 1. && (0. ..=1.).contains(&clip.z)
        };
        for part in [SponsorPart::Mark, SponsorPart::Logo, SponsorPart::Pill(true), SponsorPart::Pill(false)] {
            let item = layout.items.iter().find(|item| item.sponsor == Some(part)).unwrap_or_else(|| panic!("no {part:?}"));
            for row in 0..board.rows() {
                assert!(on_screen(item.world.w_axis.truncate() + layout.slots[row]), "{part:?} of sponsor {row}");
            }
        }
        for text in [
            Field::Title, Field::Body, Field::Sponsor(SponsorText::Total), Field::Sponsor(SponsorText::Value),
            Field::Sponsor(SponsorText::Major), Field::Sponsor(SponsorText::Reward { major: true }), Field::Sponsor(SponsorText::Reward { major: false }),
        ] {
            let item = layout.items.iter().find(|item| matches!(&item.shape, Shape::Text { field, .. } if *field == text));
            assert!(on_screen(item.unwrap_or_else(|| panic!("no {text:?}")).world.w_axis.truncate()), "{text:?}");
        }
        assert!(total_shift(layout, board, &fonts).length() < 60.);
    }
    let kept = LoadingLayout {
        slots: layouts[3].slots.clone(), motions: layouts[3].motions.clone(),
        reveals: (0..3).map(|row| reveal(row, 3, 0.2)).collect(),
    };
    let own: Vec<_> = kept.motions.iter().enumerate().filter(|(_, m)| m.row).map(|(i, _)| i).collect();
    // Sponsors 0 and 2 stand in the left column and turn up before 1.
    assert_eq!(kept.reveals.iter().map(|r| r.1).collect::<Vec<_>>(), [0, 2, 1]);
    assert_eq!(kept.offset(&own, 0, Play::Enter, 0.3), None);
    assert!(kept.offset(&own, 0, Play::Enter, 0.45).unwrap().z > 1., "it flies in from the camera");
    assert!(kept.offset(&own, 0, Play::Enter, 0.7).unwrap().length() < 0.01);
    assert!(kept.offset(&own, 1, Play::Exit, 0.).unwrap().length() < 0.01);
}

/// Mount the career pages in the loading world, seen by its camera, with its
/// textures and reflection; `cues` are the light changes of their zones.
/// No separate post-race camera or render target.
pub(crate) fn install_loading_boards(
    app: &mut App,
    root: &Path,
    assets: &crate::fe_world::WorldAssets<'_>,
    boards: &[LoadingBoard],
    cues: Vec<Option<fe3d::ZoneCue>>,
) -> Result<Vec<crate::loading_screen::BoardTiming>, String> {
    let layouts = loading_layouts(&assets.scene, boards)?;
    let images = layout_textures(&layouts, &assets.bundle)?;
    let mut row_images = sponsor_images(root, &assets.bundle, boards)?;
    let mut flags: Vec<&str> = boards.iter().flat_map(|b| (0..b.rows()).filter_map(|row| b.flag(row))).collect();
    flags.sort_unstable();
    flags.dedup();
    row_images.extend(textures_any_case(&assets.bundle, &flags)?);
    let fonts = layout_fonts(root, &layouts)?;
    let cube = crate::fe_world::reflection(&assets.bundle)?;
    let zones: Vec<_> = cues
        .into_iter()
        .map(|cue| {
            let cue = cue?;
            let spec = crate::fe_world::Spec { zone: Some(&cue.zone), ..crate::fe_world::LOADING };
            let lights = crate::fe_world::lights(&assets.scene, assets.params, &spec)?;
            Some((cue, lights))
        })
        .collect();
    fe3d::plugin(app);
    let world = app.world_mut();
    let mut image_assets = world.resource_mut::<Assets<Image>>();
    let reflection = image_assets.add(cube);
    let white = image_assets.add(white());
    let named: HashMap<_, _> = images.into_iter().map(|(name, image)| (name, image_assets.add(image))).collect();
    let row_named: HashMap<_, _> = row_images.into_iter().map(|(name, image)| (name, image_assets.add(image))).collect();
    let texture = |name: &Option<String>| name.as_ref().and_then(|n| named.get(n)).cloned().unwrap_or_else(|| white.clone());
    let constants = zones.first().and_then(Option::as_ref).map_or_else(fe3d::Constants::default, |(_, l)| l.constants(None, None, 0.));
    let mut board_materials = Vec::new();
    let mut timings = Vec::new();
    let mut kept = Vec::new();
    for (index, (layout, board)) in layouts.into_iter().zip(boards).enumerate() {
        let visible = board.def().visible;
        let rows = board.rows();
        // The sponsor gadgets turn up one after another once the page is in.
        let event = layout.motions.iter().filter(|m| m.row).filter_map(|m| m.enter.as_ref().map(|e| e.seconds(0.))).fold(0., f32::max);
        let sponsors = matches!(board, LoadingBoard::Sponsors(_));
        let reveals: Vec<_> = (0..if sponsors { rows } else { 0 }).map(|row| reveal(row, rows, event)).collect();
        let last = reveals.iter().map(|r| r.0 + event).fold(0., f32::max);
        timings.push(crate::loading_screen::BoardTiming {
            enter: play_seconds(&layout.motions, Play::Enter).max(last),
            exit: play_seconds(&layout.motions, Play::Exit),
            max_scroll: rows.saturating_sub(visible),
            blocked: false,
        });
        let mut handles: HashMap<(usize, bool, u32), Handle<Fe3dMaterial>> = HashMap::new();
        // The pile of title and table keeps its middle, as on the results;
        // the hidden top line lifts nothing here [M].
        let pile = Mat4::from_translation(layout.lift.map_or(Vec3::ZERO, |_| pile_shift(Vec3::ZERO, layout.pitch, rows, false)));
        for item in &layout.items {
            if item.strip.is_some()
                || (item.gate.scrollbar || item.gate.track) && rows <= visible
                || item.gate.chrome_scroll.is_some_and(|scroll| scroll != (rows > visible))
            {
                continue;
            }
            for row in 0..if item.gate.row { rows } else { 1 } {
                let player = item.gate.row && Some(row + 1) == board.player_row();
                // The other rows of a table have the bar in its dark state [M].
                if sponsors && item.gate.bar && !player {
                    continue;
                }
                let layer = if sponsors { 0. } else { table_layer(item, layout.materials[item.material].backdrop) };
                let mut material = handles.entry((item.material, player, layer.to_bits())).or_insert_with(|| {
                    let m = &layout.materials[item.material];
                    let mut values = m.values;
                    if let Some(colour) = m.states[usize::from(!player)] {
                        values.colour = colour.extend(values.colour.w);
                    }
                    let handle = world.resource_mut::<Assets<Fe3dMaterial>>().add(Fe3dMaterial {
                        shadow: Handle::default(),
                        two_sided: false,
                        cull_back_faces: m.one_sided,
                        // The panel hides the inner sides of its frame by depth, as
                        // every in-game `feig3d_*` pass does [D].
                        solid: true,
                        sort_bias: layer,
                        reflection: reflection.clone(),
                        dirt: texture(&m.dirt),
                        pattern: texture(&m.pattern),
                        diffuse: texture(&m.diffuse),
                        values,
                        constants,
                    });
                    board_materials.push(handle.clone());
                    handle
                }).clone();
                let mut shown = None;
                if let LoadingBoard::Sponsors(s) = board && let Some(line) = s.lines.get(row) {
                    shown = match item.sponsor {
                        Some(SponsorPart::Pill(met)) if met != line.met => continue,
                        Some(SponsorPart::Mark) => Some(MARKS[usize::from(line.met)].to_owned()),
                        Some(SponsorPart::Logo) => Some(line.logo.to_lowercase()),
                        _ => None,
                    };
                }
                if item.gate.badge {
                    let Some(flag) = board.flag(row) else { continue };
                    shown = Some(flag.to_lowercase());
                }
                if let Some(name) = shown {
                    let Some(image) = row_named.get(&name) else {
                        warn!("Loading page {}: no texture {name}", board.name());
                        continue;
                    };
                    let mut materials = world.resource_mut::<Assets<Fe3dMaterial>>();
                    let Some(mut own) = materials.get(&material).cloned() else { continue };
                    own.diffuse = image.clone();
                    material = materials.add(own);
                    board_materials.push(material.clone());
                }
                let value = matches!(item.shape, Shape::Text { field: Field::Sponsor(SponsorText::Value), .. });
                let height = rows.saturating_sub(1).min(item.chrome_world.len().saturating_sub(1));
                let mut place = pile * item.chrome_world.get(height).copied().unwrap_or(item.world);
                let mut travel = Vec3::ZERO;
                if item.gate.scrollbar {
                    (place, travel) = thumb(place, &item.bounds, visible, rows);
                }
                let mesh = match &item.shape {
                    Shape::Static(mesh) => fe3d::mesh(mesh, &item.bounds, item.family),
                    Shape::Text { layout: text_layout, field } => {
                        // `sponsor_effects` lets the total run.
                        let text = match board {
                            LoadingBoard::Sponsors(s) if value => s.currency.text(s.lines.iter().map(|l| l.money).sum()),
                            _ => board.text(*field, row),
                        };
                        if text.is_empty() {
                            continue;
                        }
                        if value {
                            place = Mat4::from_translation(total_shift(&layout, board, &fonts)) * place;
                        }
                        let mesh = osd_scene::text_mesh(&fonts[&text_layout.font], &text, text_layout, &item.bounds);
                        fe3d::mesh(&mesh, &item.bounds, item.family)
                    }
                };
                let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
                let mut drawn = world.spawn((
                    LoadingItem {
                        board: index,
                        row: item.gate.row.then_some(row),
                        world: place,
                        motion: item.motion.clone(),
                        travel,
                    },
                    Mesh3d(mesh), MeshMaterial3d(material.clone()),
                    Transform::from_matrix(place), Visibility::Hidden,
                ));
                if let (true, Shape::Text { layout, .. }) = (value, &item.shape) {
                    let layout = layout.clone();
                    drawn.insert(crate::sponsor_effects::Total { board: index, layout, bounds: item.bounds, family: item.family });
                }
            }
        }
        kept.push(LoadingLayout {
            slots: if sponsors { layout.slots } else { (0..visible).map(|row| layout.pitch * row as f32).collect() },
            motions: layout.motions,
            reveals,
        });
    }
    app.insert_resource(LoadingLayouts {
        layouts: kept, materials: board_materials, zones, lit: None, blend: fe3d::ZoneBlend::default(), pulse: fe3d::Pulse::default(),
    }).add_systems(
        Update, update_loading_boards.after(crate::loading_screen::ProgressUpdate),
    );
    Ok(timings)
}

/// How far the total's money moves for the drawn label beside it:
/// `stacker_left=total_value` keeps the load-time gap after the label's own
/// width (0x4AA580, 0x498DF0) [D].
fn total_shift(layout: &Layout, board: &LoadingBoard, fonts: &HashMap<String, osd_scene::Font>) -> Vec3 {
    let total = Field::Sponsor(SponsorText::Total);
    layout
        .items
        .iter()
        .find_map(|item| match &item.shape {
            Shape::Text { layout: t, field } if *field == total => {
                let end = osd_scene::text_span(&fonts[&t.font], &board.text(total, 0), t, &item.bounds)[1];
                Some(item.world.transform_vector3(Vec3::X * (end - item.bounds[3])))
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[derive(Component)]
struct LoadingItem {
    board: usize,
    row: Option<usize>,
    world: Mat4,
    motion: Vec<usize>,
    /// How far each scrolled row moves it (the scroll bar).
    travel: Vec3,
}

#[derive(Resource)]
struct LoadingLayouts {
    layouts: Vec<LoadingLayout>,
    materials: Vec<Handle<Fe3dMaterial>>,
    /// The zone each board changes the light to, where it changes it.
    zones: Vec<Option<(fe3d::ZoneCue, fe3d::Lights)>>,
    /// The board whose zone was asked for last.
    lit: Option<usize>,
    blend: fe3d::ZoneBlend,
    pulse: fe3d::Pulse,
}

struct LoadingLayout {
    /// Each visible row's offset from the first.
    slots: Vec<Vec3>,
    motions: Vec<Motion>,
    /// Per sponsor, when it turns up and its turn ([`reveal`]).
    reveals: Vec<(f32, usize)>,
}

impl LoadingLayout {
    /// The offset of a row's item `t` seconds into `play`; `None` before a
    /// sponsor's gadget turns up.
    fn offset(&self, motion: &[usize], row: usize, play: Play, t: f32) -> Option<Vec3> {
        motion.iter().map(|&i| &self.motions[i]).try_fold(Vec3::ZERO, |sum, m| {
            let frame = match self.reveals.get(row).filter(|_| m.row) {
                Some(_) if play == Play::Exit => m.held,
                Some((start, _)) if t < *start => return None,
                Some((start, _)) => m.frame(Play::Enter, t - start),
                None => m.frame(play, t),
            };
            Some(sum + m.offset(frame))
        })
    }
}

/// Gives `handles` the light of the page on show, as the pages' own have it.
pub(crate) fn light_with_the_page(app: &mut App, handles: Vec<Handle<Fe3dMaterial>>) {
    app.world_mut().resource_mut::<LoadingLayouts>().materials.extend(handles);
}

fn update_loading_boards(
    progress: Res<crate::loading_screen::Progress>,
    time: Res<Time>,
    mut boards: ResMut<LoadingLayouts>,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
    mut items: Query<(&LoadingItem, &mut Visibility, &mut Transform)>,
) {
    let current = progress.board();
    if let Some(board) = current {
        let boards = &mut *boards;
        if boards.lit.replace(board) != Some(board)
            && let Some((cue, lights)) = boards.zones.get(board).and_then(Option::as_ref)
        {
            boards.blend.start(&cue.zone, *lights, cue.delay, cue.duration);
        }
        let lights = boards.blend.advance(time.delta_secs()).unwrap_or_default();
        boards.pulse.advance(time.delta_secs(), lights.g_rate);
        // The locked lights hang on `loading_root`, which is not turned.
        let constants = lights.constants(None, None, boards.pulse.value(lights.g_swing));
        for handle in &boards.materials {
            if let Some(mut material) = materials.get_mut(handle) && material.constants != constants {
                material.constants = constants;
            }
        }
    }
    let (play, t) = (if progress.leaving() { Play::Exit } else { Play::Enter }, progress.elapsed());
    for (item, mut visibility, mut transform) in &mut items {
        let layout = &boards.layouts[item.board];
        let shown = (Some(item.board) == current).then_some(()).and_then(|()| {
            let row = item.row.map_or(Some(0), |row| row.checked_sub(progress.scroll()))?;
            let slot = if item.row.is_some() { *layout.slots.get(row)? } else { Vec3::ZERO };
            Some(slot + item.travel * progress.scroll() as f32 + layout.offset(&item.motion, item.row.unwrap_or(0), play, t)?)
        });
        let Some(offset) = shown else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Visible);
        transform.set_if_neq(Transform::from_matrix(Mat4::from_translation(offset) * item.world));
    }
}

#[derive(Resource)]
struct Loading(Arc<Mutex<Option<Result<Prepared, String>>>>);

#[derive(Resource)]
struct ShotRequest {
    delay: f64,
    screen: Option<Screen>,
}

/// Starts loading the art in the background; the post-race panel draws the
/// results itself until (and unless) it is ready.
pub fn install(app: &mut App, root: &Path) {
    app.init_resource::<Shown>();
    if let Some(delay) = crate::settings::diagnostics().results_shot {
        let screen = match crate::dev::var("GRID_RESULTS_SHOT_SCREEN").as_deref() {
            Ok("results") => Some(Screen::Results),
            Ok("scoreboard") => Some(Screen::DriftScoreboard),
            Ok("stats") => Some(Screen::Stats),
            Ok("wreck") => Some(Screen::Wreck),
            Ok(value) => {
                warn!("Unrecognized GRID_RESULTS_SHOT_SCREEN={value}; capturing the first visible board");
                None
            }
            Err(_) => None,
        };
        app.insert_resource(ShotRequest { delay, screen }).add_systems(Last, shot);
    }
    if crate::settings::diagnostics().results_art_off {
        return;
    }
    let slot = Arc::new(Mutex::new(None));
    let fill = slot.clone();
    let root = root.to_path_buf();
    let badges = app.world().get_resource::<crate::post_race::DriverRoster>()
        .map_or_else(Vec::new, |roster| {
            let mut ids = roster.badge_textures().map(str::to_owned).collect::<Vec<_>>();
            ids.sort_unstable();
            ids.dedup();
            ids
        });
    std::thread::spawn(move || {
        let result = prepare(&root, &badges);
        if let Ok(mut s) = fill.lock() {
            *s = Some(result);
        }
    });
    fe3d::plugin(app);
    osd_scene::display_plugin(app);
    app.insert_resource(Loading(slot))
        .init_resource::<Ready>()
        .init_resource::<PointedPill>()
        .add_systems(Update, (spawn, point_pills.before(crate::post_race::update)))
        // The board remains loaded behind View Replay. Set its normal
        // visibility first so replay can hide the composite and restore
        // it on exit, before visibility propagates.
        .add_systems(
            PostUpdate,
            (update, resize)
                .chain()
                .before(crate::replay::present)
                .before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            drop_sun_cascades
                .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(SimulationLightSystems::UpdateLightFrusta),
        );
}

/// Diagnostics `results_shot`: one window shot of a visible results screen.
/// Wait out the overlay's stepped fade as well as the requested wall time.
fn shot(
    mut commands: Commands,
    shown: Res<Shown>,
    (live, ready): (Option<Res<Live>>, Option<Res<Ready>>),
    (replay, fade): (Option<Res<crate::replay::Replay>>, Option<Res<crate::transition::Fade>>),
    (request, time): (Res<ShotRequest>, Res<Time<Real>>),
    visibility: Query<&InheritedVisibility>,
    (mut since, mut done): (Local<Option<(Screen, f64)>>, Local<bool>),
) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    // Sample after visibility propagation. A replay can be running and
    // accepting camera controls even when the table still covers the car.
    if let Some(replay) = replay.as_deref()
        && (replay.session.is_some() || replay.exited)
        && let Some(live) = live.as_deref().filter(|l| l.board.is_some())
    {
        let board = visibility.get(live.node).is_ok_and(|v| v.get());
        trace!("results_replay active={} board={board}", replay.session.is_some());
        if replay.session.is_some() {
            *since = None;
            return;
        }
    }
    if *done {
        return;
    }
    // The requested board can change before the outgoing art finishes its
    // exit animation. Use the board actually drawn this frame when art is on.
    let art = ready.as_ref().map(|r| r.0);
    let drawn = match art {
        Some(true) => live.as_deref().and_then(|live| live.board.as_ref()),
        Some(false) => None,
        None => shown.board.as_ref(),
    };
    let Some(board) = drawn.filter(|board| request.screen.is_none_or(|screen| board.screen == screen))
    else {
        *since = None;
        return;
    };
    let now = time.elapsed_secs_f64();
    if since.is_none_or(|(screen, _)| screen != board.screen) {
        *since = Some((board.screen, now));
    }
    let visible = fade.as_ref().is_none_or(|fade| fade.done() && fade.alpha() <= 0. && !fade.leaving());
    if visible && since.is_some_and(|(_, start)| now - start >= request.delay) {
        *done = true;
        let path = crate::settings::data_dir().join("window-shot-results.png");
        println!(
            "results_shot path={} art={} rows={} screen={:?}",
            path.display(),
            if art == Some(true) { "on" } else { "off" },
            board.view.table.len().saturating_sub(1),
            board.screen
        );
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

// ------------------------------------------------------------------ live

#[derive(Component)]
struct ResultsCamera;

/// One drawn copy of a layout item of `screen` (`slot`: its row in the
/// window; `text`: what its mesh spells).
#[derive(Component)]
struct Art {
    screen: Screen,
    item: usize,
    slot: Option<usize>,
    text: Option<String>,
}

/// A screen's items, materials and camera.
struct LiveScreen {
    items: Vec<Item>,
    /// Per material: the row states `player` and `deactivate`, then the
    /// states after the events `activate` and `deactivate` (each the authored
    /// values when unanimated).
    materials: Vec<[Handle<Fe3dMaterial>; 4]>,
    camera: Transform,
    /// Its eye and the target the sway goes round.
    round: (Vec3, Vec3),
    near: f32,
    far: f32,
    motions: Vec<Motion>,
    pitch: Vec3,
    /// Of a screen whose title, table and pills are one centred pile.
    lift: Option<Vec3>,
    strip: Option<Strip>,
    /// The strip's node worlds per pill for the drawn board ([`Strip::place`]).
    pills: Vec<Vec<Option<Mat4>>>,
}

impl LiveScreen {
    /// Where the layout puts `item` in row (or pill) `slot`; `None` for a
    /// pill node the board's pills do not place.
    fn rest(&self, item: &Item, slot: Option<usize>, rows: usize) -> Option<Mat4> {
        let shift = Mat4::from_translation(self.lift.map_or(Vec3::ZERO, |lift| pile_shift(lift, self.pitch, rows, item.strip.is_some())));
        let world = match item.strip {
            Some((f, _)) => slot.and_then(|k| self.pills.get(k)).and_then(|p| p[f]),
            None => {
                let index = rows.saturating_sub(1).min(item.chrome_world.len().saturating_sub(1));
                let world = item.chrome_world.get(index).copied().unwrap_or(item.world);
                Some(Mat4::from_translation(self.pitch * slot.unwrap_or(0) as f32) * world)
            }
        };
        world.map(|world| shift * world)
    }
}

/// How far a table of `rows` moves the title and the table, or the `pills`
/// under them, from the authored places of a full one ([`pile_lift`]).
fn pile_shift(lift: Vec3, pitch: Vec3, rows: usize, pills: bool) -> Vec3 {
    let half = pitch * (FULL_TABLE.saturating_sub(rows) as f32 * 0.5);
    lift + if pills { -half } else { half }
}

#[derive(Resource)]
struct Live {
    badges: HashMap<String, Handle<Image>>,
    badge_materials: HashMap<(AssetId<Fe3dMaterial>, AssetId<Image>), Handle<Fe3dMaterial>>,
    /// Per screen, in the order of [`SCREENS`].
    screens: Vec<LiveScreen>,
    fonts: HashMap<String, osd_scene::Font>,
    /// The lighting now, eased between the screens' zones by `zone`.
    lights: fe3d::Lights,
    zone: fe3d::ZoneBlend,
    zones: Vec<ScreenZone>,
    pulse: fe3d::Pulse,
    camera_world: Mat4,
    camera: Entity,
    node: Entity,
    matte: [Entity; 4],
    image: Handle<Image>,
    display: Handle<OsdDisplay>,
    window_size: UVec2,
    size: UVec2,
    /// The picture's place in the window ([`picture_place`]).
    place: [f32; 4],
    overlay: FrameOverlay,
    /// The room between the touch buttons the board was fitted into.
    room: Option<(f32, f32)>,
    /// The board the entities were last set up for.
    board: Option<Board>,
    /// The event the drawn screen plays and how long it has run.
    play: Option<(Play, f32)>,
}

/// A white texel for a texture slot whose image the bundle lacks.
pub(crate) fn white() -> Image {
    Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![255; 4],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    loading: Option<Res<Loading>>,
    viewer: Query<Entity, With<crate::ViewerCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
    mut displays: ResMut<Assets<OsdDisplay>>,
    mut ready: ResMut<Ready>,
) {
    let (Some(loading), Some(viewer)) = (loading, viewer.iter().next()) else {
        return;
    };
    let Some(result) = loading.0.lock().ok().and_then(|mut s| s.take()) else {
        return;
    };
    commands.remove_resource::<Loading>();
    let p = match result {
        Ok(p) => p,
        Err(e) => {
            log_line!("results_art version=1 loaded=false error={e:?}");
            return;
        }
    };
    for (screen, l) in SCREENS.iter().zip(&p.layouts) {
        let mut skipped: Vec<String> = l.skipped.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        skipped.sort();
        log_line!(
            "results_art version=1 loaded=true items={} materials={} textures={} pose_time={:.3} eye={:.1},{:.1},{:.1} fov={:.2} skipped={} screen={screen:?}",
            l.items.len(),
            l.materials.len(),
            p.images.len(),
            l.pose.time,
            l.pose.eye.x,
            l.pose.eye.y,
            l.pose.eye.z,
            l.pose.fov_degrees,
            skipped.join(",")
        );
    }
    let white = images.add(white());
    let [soft, sharp] = p.cubes.map(|c| images.add(c));
    let named: HashMap<String, Handle<Image>> = p.images.into_iter().map(|(k, v)| (k, images.add(v))).collect();
    let texture = |n: &Option<String>| n.as_ref().and_then(|n| named.get(n)).cloned().unwrap_or_else(|| white.clone());
    let lights = p.zones.first().map(|z| z.lights).unwrap_or_default();
    let constants = lights.constants(None, None, 0.).on_a_clear_picture();
    // Per material: the authored colour (the player's row) and the
    // `deactivate` state colour (the other rows and the fixed items).
    let mut handles_of = |l: &Layout| -> Vec<[Handle<Fe3dMaterial>; 4]> {
        l.materials
        .iter()
        .map(|m| {
            let authored = Fe3dMaterial {
                shadow: Handle::default(),
                two_sided: !m.one_sided,
                cull_back_faces: m.one_sided,
                solid: true,
                sort_bias: if m.backdrop { f32::NEG_INFINITY } else { 0. },
                reflection: if m.sharp { sharp.clone() } else { soft.clone() },
                dirt: texture(&m.dirt),
                pattern: texture(&m.pattern),
                values: m.values,
                constants,
                diffuse: texture(&m.diffuse),
            };
            let [player, rest] = m.states.map(|state| {
                state.map(|c| {
                    let mut r = authored.clone();
                    r.values.colour = c.extend(m.values.colour.w);
                    materials.add(r)
                })
            });
            let [activate, deactivate] = m.events.map(|v| {
                v.map(|values| {
                    let mut r = authored.clone();
                    r.values = values;
                    materials.add(r)
                })
            });
            let authored = materials.add(authored);
            let or = |h: Option<Handle<Fe3dMaterial>>| h.unwrap_or_else(|| authored.clone());
            [or(player), or(rest), or(activate), or(deactivate)]
        })
        .collect()
    };
    let l = &p.layouts[0];
    let image = images.add(Image::new_target_texture(16, 16, TextureFormat::Rgba8UnormSrgb, None));
    let display = displays.add(OsdDisplay::new(image.clone()));
    let transform = Transform::from_translation(l.pose.eye).looking_at(l.pose.target, Vec3::Y);
    let camera = commands
        .spawn((
            ResultsCamera,
            Camera3d::default(),
            Camera {
                order: -19,
                is_active: false,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(image.clone().into()),
            Projection::Perspective(PerspectiveProjection {
                fov: l.pose.fov_degrees.to_radians(),
                near: l.near,
                far: l.far,
                aspect_ratio: 16. / 9.,
                ..default()
            }),
            transform,
            Tonemapping::None,
            if cfg!(target_os = "android") { Msaa::Off } else { Msaa::Sample4 },
            RenderLayers::layer(LAYER),
        ))
        .id();
    let full = Node {
        position_type: PositionType::Absolute,
        width: percent(100.),
        height: percent(100.),
        ..default()
    };
    let shown = commands
        .spawn((full, MaterialNode(display.clone()), GlobalZIndex(8), crate::text_layers::TextLayer::Results, crate::text_layers::TextPicture, Visibility::Hidden, Pickable::IGNORE, UiTargetCamera(viewer)))
        .id();
    let matte = std::array::from_fn(|_| commands.spawn((
        Node { position_type: PositionType::Absolute, ..default() },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(7),
        Visibility::Hidden,
        Pickable::IGNORE,
        UiTargetCamera(viewer),
    )).id());
    let mut screens = Vec::new();
    for ((&screen, l), mesh_of) in SCREENS.iter().zip(&p.layouts).zip(&p.meshes) {
        let handles = handles_of(l);
        for (i, item) in l.items.iter().enumerate() {
            let mesh = mesh_of[i].clone().map(|m| meshes.add(m)).unwrap_or_default();
            // A pill node: in its template's pill, the last template's also in
            // every clone after it (SetSize 0x4AA940) [D].
            let templates = l.strip.as_ref().map_or(0, |s| s.nodes[0].children.len());
            let slots: Vec<Option<usize>> = match item.strip {
                Some((_, j)) if j + 1 < templates => vec![Some(j)],
                Some((_, j)) => (j..MAX_PILLS).map(Some).collect(),
                None if item.gate.row => (0..screen.def().visible).map(Some).collect(),
                None => vec![None],
            };
            for slot in slots {
                let world = if item.strip.is_some() { item.world } else { Mat4::from_translation(l.pitch * slot.unwrap_or(0) as f32) * item.world };
                commands.spawn((
                    Art { screen, item: i, slot, text: None },
                    Transform::from_matrix(world),
                    Visibility::Hidden,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(handles[item.material][if item.strip.is_some() { 3 } else { 1 }].clone()),
                    RenderLayers::layer(LAYER),
                    bevy::camera::visibility::NoFrustumCulling,
                ));
            }
        }
        screens.push(LiveScreen {
            items: l.items.clone(),
            materials: handles,
            camera: Transform::from_translation(l.pose.eye).looking_at(l.pose.target, Vec3::Y),
            round: (l.pose.eye, l.pose.target),
            near: l.near,
            far: l.far,
            motions: l.motions.clone(),
            pitch: l.pitch,
            lift: l.lift,
            strip: l.strip.clone(),
            pills: Vec::new(),
        });
    }
    commands.insert_resource(Live {
        badges: named.into_iter().filter(|(name, _)| {
            name.starts_with("image_flag_") || name.starts_with("le_mans_class_le_mans_")
        }).collect(),
        badge_materials: HashMap::new(),
        screens,
        fonts: p.fonts,
        lights,
        zone: fe3d::ZoneBlend::default(),
        zones: p.zones,
        pulse: fe3d::Pulse::default(),
        camera_world: transform.to_matrix(),
        camera,
        node: shown,
        matte,
        image,
        display,
        window_size: UVec2::ZERO,
        size: UVec2::ZERO,
        place: [0., 0., 1., 1.],
        overlay: FrameOverlay::Fitted,
        room: None,
        board: None,
        play: None,
    });
    ready.0 = true;
}

/// The race around a board: its camera with the picture's effect, and the
/// track's own reflection map.
type Around<'w, 's> = (
    Query<'w, 's, (Option<&'static crate::track_grade::TrackGrade>, &'static GlobalTransform), With<crate::ViewerCamera>>,
    Option<Res<'w, crate::car_reflections::SceneryEnvironment>>,
);

/// The shader's constants of a board in the race: it mirrors the track around
/// the player's camera (reflection mode 3 of 0x4DCFA0, as in the pause menu)
/// [D], and the race's colour balance covers it [M]. Every piece sees one point
/// of the dirt and pattern maps, as the pause menu does [M]: no board of the
/// original has scratches in San Francisco, Washington's streets and Detroit.
/// Nurburgring, Milan and Washington's park have faint ones; what decides that
/// is open.
fn in_the_race(mut constants: fe3d::Constants, board: Quat, viewer: Quat, scenery: bool, balance: Option<(Vec3, Vec3)>) -> fe3d::Constants {
    constants.letters.y = 1.;
    if scenery {
        constants.letters.x = 1.;
        constants.turn = (viewer * board.inverse()).into();
    }
    if let Some((balance, tint)) = balance {
        constants.grade = balance.extend(1.);
        constants.grade_tint = tint.extend(0.);
    }
    constants
}

/// The art camera, apart from the art meshes.
type ArtCamera<'w, 's> =
    Query<'w, 's, (&'static mut Camera, &'static mut Transform, &'static mut Projection), (With<ResultsCamera>, Without<Art>)>;

#[allow(clippy::too_many_arguments)]
fn update(
    live: Option<ResMut<Live>>,
    shown: Res<Shown>,
    time: Option<Res<Time<Real>>>,
    mut cameras: ArtCamera,
    mut nodes: Query<&mut Visibility, Without<Art>>,
    mut art: Query<(&mut Art, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<Fe3dMaterial>, &mut Transform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
    (viewer, scenery): Around,
    mut sway: Option<ResMut<crate::post_race::ResultsCamera>>,
) {
    let Some(mut live) = live else {
        return;
    };
    let on = shown.board.is_some();
    if let Ok((mut camera, ..)) = cameras.get_mut(live.camera)
        && camera.is_active != on
    {
        camera.is_active = on;
    }
    if let Ok(mut v) = nodes.get_mut(live.node) {
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
    let Some(board) = &shown.board else {
        live.board = None;
        live.play = None;
        return;
    };
    let live = &mut *live;
    let dt = time.as_ref().map_or(0., |t| t.delta_secs());
    if let Some((_, t)) = &mut live.play {
        *t += dt;
    }
    // A new screen waits for the drawn one's `exit` (flow 0x4A6670) [D].
    let mut board = board;
    if let Some(drawn) = &live.board
        && drawn.screen != board.screen
    {
        let seconds = play_seconds(&live.screens[drawn.screen as usize].motions, Play::Exit);
        match live.play {
            Some((Play::Exit, t)) if t >= seconds => {
                println!("results_art exit screen={:?} seconds={seconds:.2} done", drawn.screen);
            }
            Some((Play::Exit, _)) => board = drawn,
            _ if seconds > 0. => {
                live.play = Some((Play::Exit, 0.));
                board = drawn;
            }
            _ => {}
        }
    }
    let board = &board.clone();
    let rows = board.view.table.len().saturating_sub(1);
    if live.board.as_ref() != Some(board) {
        if live.board.as_ref().is_none_or(|d| d.screen != board.screen) {
            live.play = Some((Play::Enter, 0.));
            // The screen's `material` cue switches the library's zone
            // (0x4DCCE0 → 0x4D73B0), blending from the zone it was entering
            // over its delay and duration; the first is set at once [D/I].
            if let Some(z) = live.zones.get(board.screen as usize)
                && live.zone.zone() != Some(z.zone.as_str())
            {
                live.zone.start(&z.zone, z.lights, z.delay, z.duration);
            }
        }
        // The pills for the board's labels, each label's span from its font.
        let fonts = &live.fonts;
        let screen = &mut live.screens[board.screen as usize];
        let span = |t: &osd::TextLayout, b: &[f32; 6], label: &str| fonts.get(&t.font).map(|f| osd_scene::text_span(f, label, t, b));
        screen.pills = screen.strip.as_ref().map(|s| s.place(&board.view.buttons, &span)).unwrap_or_default();
        let current = &live.screens[board.screen as usize];
        // The camera of the board's screen.
        if let Ok((_, mut transform, mut projection)) = cameras.get_mut(live.camera) {
            transform.set_if_neq(current.camera);
            if let Projection::Perspective(p) = projection.as_mut() {
                p.fov = board_fov(board.screen, p.aspect_ratio);
                p.near = current.near;
                p.far = current.far;
            }
        }
        live.camera_world = current.camera.to_matrix();
        let mut drawn = 0;
        let mut flags_drawn = 0;
        let mut classes_drawn = 0;
        let mut teams_drawn = 0;
        let mut points_drawn = 0;
        for (mut a, mut visibility, mut mesh, mut material, mut transform) in &mut art {
            if a.screen != board.screen {
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            }
            let item = &current.items[a.item];
            // The lit pill is the cursor's (`activate`), the others
            // `deactivate` [I: the strip's sender was not found].
            let state = match item.strip {
                Some(_) => 2 + usize::from(a.slot != Some(board.view.button)),
                None => usize::from(!on_player_row(a.slot, board)),
            };
            let state = &current.materials[item.material][state];
            let rest = current.rest(item, a.slot, rows);
            if let Some(world) = rest {
                transform.set_if_neq(Transform::from_matrix(world));
            }
            let mut on = rest.is_some() && visible(&item.gate, if item.strip.is_some() { None } else { a.slot }, board);
            let class = item.gate.variant == Variant::LeMans;
            let badge = (item.gate.badge && on).then(|| {
                let identity = row_identity(a.slot, board)?;
                let name = if class { identity.class.as_deref()? } else { identity.flag.as_deref()? };
                let image = live.badges.get(name)?;
                let key = (state.id(), image.id());
                if let Some(handle) = live.badge_materials.get(&key) {
                    return Some(handle.clone());
                }
                let mut m = materials.get(state)?.clone();
                m.diffuse = image.clone();
                let handle = materials.add(m);
                live.badge_materials.insert(key, handle.clone());
                Some(handle)
            }).flatten();
            on &= !item.gate.badge || badge.is_some();
            flags_drawn += usize::from(!class && badge.is_some());
            classes_drawn += usize::from(class && badge.is_some());
            let state = badge.as_ref().unwrap_or(state);
            if material.0 != *state {
                material.0 = state.clone();
            }
            if let Shape::Text { layout, field } = &item.shape {
                let text = text_of(*field, a.slot, board);
                on &= !text.trim().is_empty();
                teams_drawn += usize::from(on && *field == Field::Cell(Column::Team) && !board.view.identities.is_empty());
                points_drawn += usize::from(on && *field == Field::Cell(Column::Points));
                if on
                    && a.text.as_deref() != Some(text.as_str())
                    && let Some(font) = live.fonts.get(&layout.font)
                {
                    let m = osd_scene::text_mesh(font, &text, layout, &item.bounds);
                    mesh.0 = meshes.add(fe3d::mesh(&m, &item.bounds, item.family));
                    a.text = Some(text);
                }
            }
            visibility.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            drawn += usize::from(on);
        }
        println!(
            "results_art board rows={} drift={} drawn={drawn} screen={:?} motions={} flags={flags_drawn} teams={teams_drawn} points={points_drawn} classes={classes_drawn}",
            board.view.table.len().saturating_sub(1),
            board.drift,
            board.screen,
            current.motions.len()
        );
        live.board = Some(board.clone());
    }
    // The results' camera sways, and the scene behind them with it.
    if board.screen == Screen::Results
        && let Some(sway) = &mut sway
    {
        if sway.board.is_none() {
            let round = live.screens[board.screen as usize].round;
            log_line!("results_art sway eye={} target={}", round.0, round.1);
            sway.board = Some(round);
        }
        if let (Some(at), Ok((_, mut transform, _))) = (sway.board_camera(), cameras.get_mut(live.camera)) {
            transform.set_if_neq(at);
        }
    }
    // The screen's own slides.
    if let Some((play, t)) = live.play {
        let current = &live.screens[board.screen as usize];
        let seconds = play_seconds(&current.motions, play);
        let frames: Vec<Vec3> = current.motions.iter().map(|m| m.offset(m.frame(play, t))).collect();
        for (a, _, _, _, mut transform) in &mut art {
            if a.screen != board.screen {
                continue;
            }
            let item = &current.items[a.item];
            if !item.motion.is_empty()
                && let Some(rest) = current.rest(item, a.slot, rows)
            {
                let m: Vec3 = item.motion.iter().map(|&m| frames[m]).sum();
                transform.set_if_neq(Transform::from_matrix(Mat4::from_translation(m) * rest));
            }
        }
        if t >= seconds && play == Play::Enter {
            println!("results_art enter screen={:?} seconds={seconds:.2} done", board.screen);
            live.play = None;
        }
    }
    if let Some(lights) = live.zone.advance(dt) {
        live.lights = lights;
    }
    live.pulse.advance(dt, live.lights.g_rate);
    let constants = live.lights.constants(Some(&live.camera_world), None, live.pulse.value(live.lights.g_swing)).on_a_clear_picture();
    let (graded, turned) = viewer.iter().next().map_or((None, Quat::IDENTITY), |(grade, at)| (grade, at.rotation()));
    // Their light keeps to the resting view: a sway would change every material
    // in every frame, for nothing one could see.
    let turned = sway.filter(|_| board.screen == Screen::Results).map_or(turned, |sway| sway.rotation);
    let board = Quat::from_mat4(&live.camera_world);
    let constants = in_the_race(constants, board, turned, scenery.is_some(), graded.map(|grade| grade.overlay_balance()));
    let mirror = scenery.map(|scenery| scenery.0.clone());
    for h in live.screens.iter().flat_map(|s| &s.materials).flatten().chain(live.badge_materials.values()) {
        if let Some(mut m) = materials.get_mut(h)
            && (m.constants != constants || mirror.as_ref().is_some_and(|mirror| m.reflection != *mirror))
        {
            m.constants = constants;
            if let Some(mirror) = &mirror {
                m.reflection = mirror.clone();
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameOverlay {
    Fitted,
    /// The race results: their bars, strips and button hint are the shared
    /// panel's (post_race.rs `present_page`), like every other page's.
    Results,
    Replay,
}

/// The race's lens in heights of the window: 52 degrees, the chase view's.
/// 0x4EDA90 keeps the race camera's lens for the art [D]; the art's own 42.65
/// degrees do not count.
fn race_focal() -> f32 {
    0.5 / 26_f32.to_radians().tan()
}

/// The lens of the results and the drift scoreboard: the race's, and a window
/// wider than 14:9 cuts the picture's top and bottom like the overlay's
/// ([`crate::transition::bar_fit`]) [M: 1280x1024 and 2560x1440].
fn after_race_focal(aspect: f32) -> f32 {
    let strip = |aspect| crate::transition::bar_fit(aspect).strip;
    race_focal() * strip(aspect) / strip(1.25)
}

fn board_fov(screen: Screen, aspect: f32) -> f32 {
    let lens = |focal: f32| 2. * (0.5 / focal).atan();
    match screen {
        Screen::Results | Screen::DriftScoreboard | Screen::Stats => lens(after_race_focal(aspect)),
        // [M] Uncut at 2560x1440, like the race behind it and the pause menu.
        Screen::Wreck => lens(race_focal()),
    }
}

/// Half the width of a screen's board in heights of its picture, and its
/// centre in widths, both with a little room [M, the original at 2560x1440;
/// the statistics at 1920x1080].
fn board_half(screen: Screen, aspect: f32) -> (f32, f32) {
    match screen {
        Screen::Results => (0.505 * after_race_focal(aspect), 0.505),
        Screen::DriftScoreboard => (0.495 * after_race_focal(aspect), 0.505),
        Screen::Wreck => (0.475 * race_focal(), 0.53),
        Screen::Stats => (0.49 * after_race_focal(aspect), 0.51),
    }
}

/// Where a screen's picture stands, in shares of the window (left, top, width,
/// height): in the middle, or with its board between the touch buttons.
/// AUTHORED, the original has no touch buttons.
fn picture_place(screen: Screen, picture: UVec2, window: UVec2, room: Option<(f32, f32)>) -> [f32; 4] {
    let share = picture.as_vec2() / window.as_vec2();
    let middle = |s: Vec2| (Vec2::ONE - s) * 0.5;
    let Some((from, to)) = room else {
        let at = middle(share);
        return [at.x, at.y, share.x, share.y];
    };
    let aspect = picture.x as f32 / picture.y as f32;
    let (half, centre) = board_half(screen, aspect);
    let half = half / aspect;
    let share = share * ((to - from) / (2. * half * share.x)).min(1.);
    let at = middle(share);
    let left = at.x.min(to - (centre + half) * share.x).max(from - (centre - half) * share.x);
    [left, at.y, share.x, share.y]
}

/// Composite Results at its fitted size. Other post-race screens use their
/// existing full-window view.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn resize(
    live: Option<ResMut<Live>>,
    post: Res<crate::post_race::PostRace>,
    replay: Option<Res<crate::replay::Replay>>,
    touch: Option<Res<crate::touch_controls::Mobile>>,
    viewer: Query<&Camera, (With<crate::ViewerCamera>, Without<ResultsCamera>)>,
    ui: Query<&Camera, (With<IsDefaultUiCamera>, Without<ResultsCamera>)>,
    mut images: ResMut<Assets<Image>>,
    mut displays: ResMut<Assets<OsdDisplay>>,
    mut projection: Query<&mut Projection, With<ResultsCamera>>,
    mut nodes: Query<(&mut Node, &mut Visibility, Option<&mut BackgroundColor>)>,
) {
    let (Some(mut live), Some(camera)) = (live, ui.iter().next().or(viewer.iter().next())) else {
        return;
    };
    let Some(window_size) = camera.physical_target_size().filter(|s| s.x > 0 && s.y > 0) else {
        return;
    };
    let size = window_size;
    let overlay = if post.shows_results() {
        if replay.as_ref().is_some_and(|replay| replay.owns_input()) {
            FrameOverlay::Replay
        } else {
            FrameOverlay::Results
        }
    } else {
        FrameOverlay::Fitted
    };
    let screen = live.board.as_ref().map_or(Screen::Results, |board| board.screen);
    let room = touch.and_then(|touch| touch.menu_room());
    let shares = picture_place(screen, size, window_size, room);
    let place = shares.map(|share| percent(100. * share));
    let placed = nodes.get(live.node).is_ok_and(|(node, ..)| [node.left, node.top, node.width, node.height] == place);
    if window_size == live.window_size && size == live.size && overlay == live.overlay && room == live.room && placed {
        return;
    }
    live.window_size = window_size;
    live.place = shares;
    live.room = room;
    live.overlay = overlay;
    let scale = 100. * size.as_vec2() / window_size.as_vec2();
    let margin = (Vec2::splat(100.) - scale) * 0.5;
    if let Ok((mut node, ..)) = nodes.get_mut(live.node) {
        [node.left, node.top, node.width, node.height] = place;
    }
    let matte = match overlay {
        FrameOverlay::Fitted => [
            (0., 0., 100., margin.y, 1.),
            (0., 100. - margin.y, 100., margin.y, 1.),
            (0., margin.y, margin.x, scale.y, 1.),
            (100. - margin.x, margin.y, margin.x, scale.y, 1.),
        ],
        FrameOverlay::Results | FrameOverlay::Replay => [(0., 0., 0., 0., 0.); 4],
    };
    for (entity, (left, top, width, height, alpha)) in live.matte.into_iter().zip(matte) {
        if let Ok((mut node, mut visibility, colour)) = nodes.get_mut(entity) {
            if let Some(mut colour) = colour {
                colour.set_if_neq(BackgroundColor(Color::srgba(0., 0., 0., alpha)));
            }
            node.left = percent(left);
            node.top = percent(top);
            node.width = percent(width);
            node.height = percent(height);
            visibility.set_if_neq(if width > 0. && height > 0. { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
    if size != live.size {
        live.size = size;
        if let Some(mut image) = images.get_mut(&live.image) {
            image.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
        }
        // A UI material rebuilds its bind group only when it changes (F737).
        if let Some(mut display) = displays.get_mut(&live.display) {
            display.touch();
        }
    }
    if let Ok(mut p) = projection.get_mut(live.camera)
        && let Projection::Perspective(p) = p.as_mut()
    {
        p.aspect_ratio = size.x as f32 / size.y as f32;
        if let Some(board) = &live.board {
            p.fov = board_fov(board.screen, p.aspect_ratio);
        }
    }
}

/// No sun shadow cascades for the art camera (it draws unlit materials).
#[allow(clippy::type_complexity)]
fn drop_sun_cascades(
    art: Query<Entity, Or<(With<ResultsCamera>, With<crate::metal_letters::LettersCamera>)>>,
    mut lights: Query<&mut Cascades>,
) {
    for camera in &art {
        for mut cascades in &mut lights {
            if cascades.cascades.contains_key(&camera) {
                cascades.cascades.remove(&camera);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a phone the arrow button lay over CONTINUE and the last statistic.
    #[test]
    fn a_board_stands_between_the_touch_buttons() {
        let room = (0.25, 0.88);
        for window in [UVec2::new(2400, 1080), UVec2::new(1920, 1080), UVec2::new(1280, 800), UVec2::new(1024, 768)] {
            for screen in SCREENS {
                let picture = window;
                let [left, top, width, height] = picture_place(screen, picture, window, None);
                assert!((2. * left + width - 1.).abs() < 1e-5 && (2. * top + height - 1.).abs() < 1e-5);
                let [left, _, width, height] = picture_place(screen, picture, window, Some(room));
                let aspect = picture.x as f32 / picture.y as f32;
                let (half, centre) = board_half(screen, aspect);
                let half = half / aspect;
                let (from, to) = (left + (centre - half) * width, left + (centre + half) * width);
                assert!(from > room.0 - 1e-4 && to < room.1 + 1e-4, "{screen:?} {window}: {from} {to}");
                let shape = width / height * window.x as f32 / window.y as f32;
                assert!((shape - aspect).abs() < 1e-3, "{screen:?} {window}: stretched to {shape}");
            }
        }
    }

    #[test]
    fn ordinary_results_bands_match_the_reference_window() {
        let bars = crate::transition::bar_fit(1.25);
        let pixels = |share| share * 1024.;
        let edges = [bars.top, bars.top + bars.strip, 1. - bars.bottom - bars.strip, 1. - bars.bottom];
        for (share, expected) in edges.into_iter().zip([141.75, 174.92, 838.21, 871.30]) {
            assert!((pixels(share) - expected).abs() < 0.4);
        }
    }
    use crate::post_race::View;

    const ROW: &str = "gadget/list_items=0";
    const HEADER: &str = "gadget/list_titles=titles";
    const R: &Def = &DEFS[0];
    const D: &Def = &DEFS[1];

    fn board(rows: usize, player: usize, drift: bool) -> Board {
        let mut table = vec![std::array::from_fn(|i| format!("h{i}"))];
        for r in 0..rows {
            table.push(std::array::from_fn(|i| format!("r{r}c{i}")));
        }
        Board {
            view: View { title: "T".into(), body: "B".into(), table, player_row: Some(player + 1), ..View::default() },
            drift,
            fourth: Fourth::Team,
            screen: Screen::Results,
        }
    }

    #[test]
    fn window_centres_the_player() {
        assert_eq!(window(8, Some(7), 12), 0);
        assert_eq!(window(20, Some(0), 12), 0);
        assert_eq!(window(20, Some(10), 12), 4);
        assert_eq!(window(20, Some(19), 12), 8);
        assert_eq!(window(20, None, 12), 0);
        assert_eq!(window(10, None, 7), 0);
    }

    #[test]
    fn gates_follow_the_tree() {
        let g = gate(&["text=driver", "null=race_results", "library_simple=content", "null=anim", ROW, "stacker_top=list"], R);
        assert_eq!((g.variant, g.row, g.header, g.hidden), (Variant::Race, true, false, false));
        assert_eq!(gate(&["text=x", "null=online_leaderboard", "library_simple=content"], R).variant, Variant::Never);
        assert_eq!(gate(&["null=frame", "null=table"], R).variant, Variant::Any);
        assert!(gate(&["null=x", "gadget/list_items=1"], R).hidden);
        assert!(!gate(&["null=x", ROW], R).hidden);
        assert!(gate(&["unique=default", "library/image_flag=flag"], R).hidden);
        // The scroller face hides its own mesh only.
        assert!(gate(&["scroller_v_manual=centre_face"], R).hidden);
        assert!(!gate(&["null=scrollbar", "scroller_v_manual=centre_face"], R).hidden);
        let g = gate(&["null=track_info_pill", "component/leaderboards_cursor_alt=cursor", ROW], R);
        assert!(g.bar);
        // The drift scoreboard: its rows, content and always-lit statistic pills.
        let row = ["text=amount", "null=online_leaderboard", "library_simple=content", "gadget/drift_list_items=0", "stacker_top=list"];
        let g = gate(&row, D);
        assert_eq!((g.variant, g.row, g.hidden), (Variant::Any, true, false));
        assert_eq!(field(&row, &g, D), Some(Field::Cell(Column::Amount)));
        assert!(gate(&["null=x", "gadget/drift_list_items=3"], D).hidden);
        assert!(!gate(&["null=anim_dummy", "object/h_pill_group=undefined"], D).hidden);
        assert!(!gate(&["null=track_info_pill", "component/drift_cursor_half=avg_speed"], D).bar);
        let half = ["text=drift_type", "component/drift_cursor_half=avg_speed", "screen/drift_scoreboard=drift_scoreboard"];
        assert_eq!(field(&half, &gate(&half, D), D), Some(Field::Stat(3, false)));
        let total = ["text=score", "component/drift_cursor_total=total"];
        assert_eq!(field(&total, &gate(&total, D), D), Some(Field::Stat(6, true)));
        assert_eq!(field(&["text=title_01"], &gate(&["text=title_01"], D), D), Some(Field::Title));
        assert_eq!(field(&["text=title_00"], &gate(&["text=title_00"], D), D), Some(Field::ScoreboardPlayer));
        assert_eq!(field(&["text=table_title"], &gate(&["text=table_title"], D), D), Some(Field::ScoreboardEvent));
        let header = ["text=drift_amount", "null=event_standings", "library_simple=content", "gadget/drift_list_titles=drift_titles"];
        assert_eq!(field(&header, &gate(&header, D), D), Some(Field::Header(Column::Amount)));
    }

    #[test]
    fn fields_and_columns() {
        let row = gate(&["text=time", "null=race_results", "library_simple=content", ROW], R);
        assert_eq!(field(&["text=time"], &row, R), Some(Field::Cell(Column::Time)));
        let head = gate(&["text=points", "null=race_results", "library_simple=content", HEADER], R);
        assert_eq!(field(&["text=points"], &head, R), Some(Field::Header(Column::Points)));
        assert_eq!(field(&["text=title_1"], &gate(&["text=title_1"], R), R), Some(Field::Title));
        assert_eq!(field(&["text=title_0"], &gate(&["text=title_0"], R), R), None);
        assert_eq!(field(&["text=table_title"], &gate(&["text=table_title"], R), R), Some(Field::Body));
        assert_eq!(field(&["text=07"], &row, R), None);
        assert_eq!(view_column(Column::Team, Fourth::Team), Some(4));
        assert_eq!(view_column(Column::Team, Fourth::Points), None);
        assert_eq!(view_column(Column::Points, Fourth::Points), Some(4));
        assert_eq!(view_column(Column::Difference, Fourth::Team), None);
        assert_eq!(view_column(Column::Difference, Fourth::Round), Some(5));
        let b = board(20, 15, false);
        // Window starts at 8 (rows 8..20); slot 0 is data row 8.
        assert_eq!(text_of(Field::Cell(Column::Driver), Some(0), &b), "r8c1");
        assert_eq!(text_of(Field::Header(Column::Car), None, &b), "h3");
        assert_eq!(text_of(Field::Cell(Column::Points), Some(0), &b), "");
        assert_eq!(text_of(Field::Title, None, &b), "T");
    }

    #[test]
    fn touge_leg_has_separate_penalty_and_gap_glyphs() {
        let mut b = board(2, 0, false);
        b.view.table[0][5] = "Penalty".into();
        b.view.table[1][5] = "--:--:--".into();
        b.view.table[2][5] = "00:02.00".into();
        b.view.touge_gaps = vec![" ".into(), "+00.37".into()];
        assert_eq!(text_of(Field::Header(Column::Points), None, &b), "");
        b.fourth = Fourth::TougeLeg;
        assert_eq!(text_of(Field::Header(Column::Points), None, &b), "Penalty");
        assert_eq!(text_of(Field::Cell(Column::Points), Some(0), &b), "--:--:--");
        assert_eq!(text_of(Field::Cell(Column::Points), Some(1), &b), "00:02.00");
        assert_eq!(text_of(Field::Cell(Column::Difference), Some(0), &b), " ");
        assert_eq!(text_of(Field::Cell(Column::Difference), Some(1), &b), "+00.37");
    }

    #[test]
    fn team_and_flag_follow_the_same_scrolled_row_as_the_driver() {
        let mut b = board(20, 15, false);
        b.fourth = Fourth::Points;
        b.view.team_header = "TEAM".into();
        b.view.identities.resize_with(20, Default::default);
        b.view.identities[8] = crate::post_race::ResultIdentity {
            team: Some("Team 8".into()),
            flag: Some("image_flag_f_usa".into()),
            class: None,
        };
        assert_eq!(text_of(Field::Cell(Column::Driver), Some(0), &b), "r8c1");
        assert_eq!(text_of(Field::Cell(Column::Team), Some(0), &b), "Team 8");
        assert_eq!(text_of(Field::Header(Column::Team), None, &b), "TEAM");
        assert_eq!(text_of(Field::Cell(Column::Points), Some(0), &b), "r8c4");
        assert_eq!(row_identity(Some(0), &b).unwrap().flag.as_deref(), Some("image_flag_f_usa"));
        assert!(row_identity(Some(1), &b).unwrap().flag.is_none());
    }

    #[test]
    fn class_results_keep_team_and_time_aligned_with_the_scrolled_driver() {
        let mut b = board(16, 15, false);
        b.fourth = Fourth::Class;
        b.view.team_header = "Team".into();
        b.view.identities.resize_with(16, Default::default);
        b.view.identities[4].team = Some("Team 4".into());
        let row = gate(&["null=le_mans_leaderboard", "library_simple=content", ROW], R);
        let header = gate(&["null=le_mans_leaderboard", "library_simple=content", HEADER], R);
        assert!(visible(&row, Some(0), &b));
        assert!(!visible(&gate(&["null=race_results", "library_simple=content", ROW], R), Some(0), &b));
        assert_eq!(text_of(field(&["text=difference"], &header, R).unwrap(), None, &b), "h2");
        assert_eq!(text_of(field(&["text=points"], &row, R).unwrap(), Some(0), &b), "r4c2");
        assert_eq!(text_of(Field::Header(Column::Class), None, &b), "h4");
        assert_eq!(text_of(Field::Header(Column::Team), None, &b), "Team");
        assert_eq!(text_of(Field::Cell(Column::Team), Some(0), &b), "Team 4");
        assert_eq!(text_of(Field::Cell(Column::Driver), Some(0), &b), "r4c1");
    }

    #[test]
    fn visibility_by_variant_row_and_player() {
        let race = Gate { hidden: false, variant: Variant::Race, row: true, header: false, bar: false, scrollbar: false, track: false, badge: false, chrome_scroll: None, page: None };
        let b = board(5, 2, false);
        assert!(visible(&race, Some(4), &b));
        assert!(!visible(&race, Some(5), &b), "past the last car");
        assert!(!visible(&race, Some(0), &board(5, 2, true)), "race cells in a drift event");
        let pill = Gate { bar: true, variant: Variant::Any, ..race };
        assert!(visible(&pill, Some(2), &b));
        assert!(visible(&pill, Some(1), &b), "the dark bar of the other rows");
        assert!(!visible(&pill, Some(5), &b), "past the last car");
        let bar = Gate { scrollbar: true, row: false, variant: Variant::Any, ..race };
        assert!(!visible(&bar, None, &b));
        assert!(visible(&bar, None, &board(20, 2, false)));
    }

    fn key(time: f32, value: f32) -> osd::Key {
        osd::Key { time, value, in_value: value, in_time: time, out_value: value, out_time: time }
    }

    fn channel(target: &str, semantic: osd::Semantic, keys: [&[(f32, f32)]; 3]) -> osd::Channel {
        osd::Channel {
            target: target.into(),
            semantic,
            components: keys.iter().map(|k| osd::Curve(k.iter().map(|&(t, v)| key(t, v)).collect())).collect(),
        }
    }

    #[test]
    fn animated_and_slide() {
        let mut saved = IDENTITY;
        saved[0] = 2.;
        saved[5] = 2.;
        saved[10] = 2.;
        let c = channel("n", osd::Semantic::Translation, [&[(0., 1.), (1., 3.)], &[(0., 0.)], &[(0., 5.)]]);
        let m = animated(&saved, &[&c], 1.);
        assert_eq!((m[0], m[12], m[13], m[14]), (2., 3., 0., 5.), "the scale stays, the translation moves");
        let s = channel("n", osd::Semantic::Translation, [&[(0., 1.), (1., 9.), (2., 1.)], &[(0., 0.), (1., 2.), (2., 0.)], &[(0., 0.), (1., 0.), (2., 0.)]]);
        assert_eq!(slide(&s, Vec3::new(1., 0., 0.)), Some(Vec3::new(9., 2., 0.)));
        assert_eq!(slide(&s, Vec3::new(4., 0., 0.)), None, "not from the saved pose");
        assert_eq!(slide(&c, Vec3::new(1., 0., 5.)), None, "not three keys");
    }

    #[test]
    fn row_state_colour() {
        // The authored row text and cursor pill colour keys (all three packages).
        let k: &[(f32, f32)] = &[(0., 0.1), (0.333, 0.83), (0.667, 0.83), (1., 0.1), (1.333, 0.1), (1.667, 0.83)];
        let pill: &[(f32, f32)] = &[(0., 0.15), (0.333, 0.1), (0.667, 0.1), (1., 1.), (1.333, 0.6), (1.667, 0.2)];
        let still: &[(f32, f32)] = &[(0., 1.), (1.667, 1.)];
        let mut text = channel("text#DiffuseColour", osd::Semantic::Parameter, [k, k, k]);
        text.components.push(osd::Curve(still.iter().map(|&(t, v)| key(t, v)).collect()));
        let a = osd::Animation {
            id: "a".into(),
            ranges: Vec::new(),
            channels: vec![text, channel("pill#DiffuseColour", osd::Semantic::Parameter, [pill, pill, pill]), channel("pill#Alpha", osd::Semantic::Parameter, [k, k, k])],
            external: Vec::new(),
            events: Vec::new(),
            default_frame: 0.,
        };
        assert_eq!(hold_ends(&a), vec![0.667, 1.333], "the still alpha component and the Alpha channel add no window");
        let s = animation_states(&a);
        assert_eq!(s[0], ("text", [Some(Vec3::splat(0.1)), Some(Vec3::splat(0.83))]));
        assert_eq!(s[1], ("pill", [Some(Vec3::splat(0.6)), Some(Vec3::splat(0.1))]));
        assert_eq!(s.len(), 2);
        let b = board(20, 12, false);
        // The window starts at row 6, so the player's row is slot 6.
        assert!(on_player_row(Some(6), &b));
        assert!(!on_player_row(Some(5), &b));
        assert!(!on_player_row(None, &b), "fixed items keep the state colour");
    }

    #[test]
    fn drift_statistics_fill_their_glyphs() {
        let mut b = board(3, 0, true);
        b.screen = Screen::DriftScoreboard;
        b.view.player_row = None;
        b.view.scoreboard_headings = Some(["Driver".into(), "Race Day".into()]);
        assert_eq!(text_of(Field::ScoreboardPlayer, None, &b), "Driver");
        assert_eq!(text_of(Field::ScoreboardEvent, None, &b), "Race Day");
        b.view.stats = crate::post_race::DRIFT_STATS.iter().map(|k| [format!("{k} label"), format!("{k} value")]).collect();
        assert_eq!(text_of(Field::Stat(1, false), None, &b), "drift_time label");
        assert_eq!(text_of(Field::Stat(6, true), None, &b), "total value");
        assert_eq!(text_of(Field::Cell(Column::DriftType), Some(2), &b), "r2c0");
        let row = Gate { hidden: false, variant: Variant::Any, row: true, header: false, bar: false, scrollbar: false, track: false, badge: false, chrome_scroll: None, page: None };
        assert!(visible(&row, Some(2), &b) && !visible(&row, Some(3), &b));
        let cursor = Gate { bar: true, ..row };
        assert!(visible(&cursor, Some(0), &b) && !visible(&cursor, Some(3), &b), "a bar under every row there is");
    }

    /// What a board mirrors lies where the player's camera sees it: straight
    /// ahead of the board's own camera is straight ahead of the player's.
    #[test]
    fn a_board_mirrors_the_track_around_the_player() {
        let plain = fe3d::Lights::default().constants(None, None, 0.);
        let [board, viewer] = [Quat::from_rotation_y(0.4), Quat::from_rotation_y(-2.) * Quat::from_rotation_x(0.1)];
        let balance = (Vec3::new(1.2, 0.01, 0.7), Vec3::new(1., 0.9, 0.8));
        let c = in_the_race(plain, board, viewer, true, Some(balance));
        let turn = Quat::from_vec4(c.turn);
        assert!((turn * (board * Vec3::NEG_Z)).abs_diff_eq(viewer * Vec3::NEG_Z, 1e-5));
        assert_eq!((c.letters.x, c.letters.y, c.grade, c.grade_tint), (1., 1., Vec4::new(1.2, 0.01, 0.7, 1.), Vec4::new(1., 0.9, 0.8, 0.)));
        let none = in_the_race(plain, board, viewer, false, None);
        let mut clean = plain;
        clean.letters.y = 1.;
        assert!(none == clean, "without the track's map and effect a board only loses the scratches");
    }

    /// The stats page glyphs: `chunky` text 6/5/4 and `norm_01` text 1/2/3
    /// are the title, value and detail, drawn only on their page.
    #[test]
    fn stats_lines_fill_their_page() {
        const S: &Def = &DEFS[2];
        assert_eq!(line("6!0", true), Some(0));
        assert_eq!((line("5", true), line("4", true), line("1", true)), (Some(1), Some(2), None));
        assert_eq!((line("1", false), line("3", false), line("6", false)), (Some(0), Some(2), None));
        let big = gate(&["text=5", "null=5", STATS_CHUNKY, "null=anim"], S);
        assert_eq!((big.page, big.hidden, big.row, big.header), (Some(true), false, false, false));
        assert_eq!(gate(&["text=2", STATS_NORMAL], S).page, Some(false));
        assert!(gate(&["text=2", STATS_SPARE], S).hidden);
        assert_eq!(field(&["text=5", "null=5", STATS_CHUNKY], &big, S), Some(Field::Line(1)));
        let mut b = board(0, 0, false);
        b.screen = Screen::Stats;
        b.view.stat = Some(crate::post_race::StatPage { big: true, lines: ["t".into(), "v".into(), "d".into()] });
        assert_eq!(text_of(Field::Line(2), None, &b), "d");
        let normal = Gate { page: Some(false), ..big };
        assert!(visible(&big, None, &b) && !visible(&normal, None, &b));
        b.view.stat = None;
        assert!(!visible(&big, None, &b) && text_of(Field::Line(0), None, &b).is_empty());
    }

    /// Needs GRID_GAME_ROOT: each screen's `material` cue (0x4DCCE0) sets
    /// its lighting zone: the stats screen's `update_stats_lighting` goes to
    /// `default` with the default timing, the results and drift boards'
    /// `enter` cues to `leaderboards`.
    #[test]
    #[ignore]
    fn screens_enter_their_lighting_zones() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root, &[]).unwrap();
        for (s, z) in SCREENS.iter().zip(&p.zones) {
            println!("zone screen={s:?} zone={} delay={} duration={}", z.zone, z.delay, z.duration);
        }
        let zones: Vec<&str> = p.zones.iter().map(|z| z.zone.as_str()).collect();
        assert_eq!(zones, ["leaderboards", "leaderboards", "default", "default"]);
        let stats = &p.zones[Screen::Stats as usize];
        assert_eq!((stats.delay, stats.duration), (0.25, 0.5));
        assert_ne!(stats.lights, p.zones[0].lights);
    }

    #[test]
    fn wreck_texts_fill_their_rows() {
        const W: &Def = &DEFS[3];
        let none = gate(&["text=title"], W);
        let of = |names: &[&str]| field(names, &none, W);
        let row = |k: &str| format!("{WRECK_ROW}{k}");
        assert_eq!(of(&["text=title", "helper=anim"]), Some(Field::Title));
        assert_eq!(of(&["text=subheader", "helper=anim"]), Some(Field::Wreck(1)));
        assert_eq!(of(&["text=title", &row("1")]), Some(Field::Wreck(2)));
        assert_eq!(of(&["text=result", &row("3")]), Some(Field::Wreck(7)));
        assert_eq!(of(&["text=result", &row("4")]), None);
        assert!(!none.hidden);
    }

    #[test]
    fn a_pill_is_found_under_the_pointer() {
        let areas = [[0.1, 0.8, 0.3, 0.9], [0.4, 0.8, 0.6, 0.9]];
        assert_eq!(pill_at(&areas, Vec2::new(0.5, 0.85)), Some(1));
        assert_eq!(pill_at(&areas, Vec2::new(0.35, 0.85)), None);
        assert_eq!(pill_at(&areas, Vec2::new(0.2, 0.7)), None);
    }

    /// Needs GRID_GAME_ROOT: the wreck page's texts, rows and three pills
    /// stand in the view, the rows below each other.
    #[test]
    #[ignore]
    fn wreck_screen_lays_out() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root, &[]).unwrap();
        let l = &p.layouts[Screen::Wreck as usize];
        println!("pose {:?} items {} motions {} skipped {:?}", l.pose, l.items.len(), l.motions.len(), l.skipped);
        let aspect = 16. / 9.;
        let to_clip = Mat4::perspective_rh(board_fov(Screen::Wreck, aspect), aspect, l.near, l.far)
            * Mat4::look_at_rh(l.pose.eye, l.pose.target, Vec3::Y);
        let area = |world: Mat4, bounds: &[f32; 6]| {
            corners(bounds).fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[lo, hi], c| {
                let q = to_clip * world * c.extend(1.);
                assert!(q.w > 0., "art behind the camera");
                let n = Vec2::new(0.5 + 0.5 * q.x / q.w, 0.5 - 0.5 * q.y / q.w);
                [lo.min(n), hi.max(n)]
            })
        };
        let mut tops = [None; 8];
        for it in l.items.iter().filter(|i| i.strip.is_none()) {
            let [lo, hi] = area(it.world, &it.bounds);
            let what = match &it.shape {
                Shape::Text { field, .. } => format!("{field:?}"),
                Shape::Static(_) => format!("mesh {:?} {:?}", l.materials[it.material].pattern, l.materials[it.material].values.colour),
            };
            println!("item {what} {lo:.3} {hi:.3} motions {:?}", it.motion);
            assert!(lo.cmpge(Vec2::ZERO).all() && hi.cmple(Vec2::ONE).all(), "{what} inside the view");
            if let Shape::Text { field: Field::Wreck(k), .. } = it.shape {
                tops[k] = Some(lo.y);
            }
        }
        let tops = tops.map(|t| t.expect("every text has its place"));
        assert!(tops.windows(2).all(|w| w[1] > w[0] - 1e-3), "{tops:?}");
        let strip = l.strip.as_ref().expect("the pill strip");
        let labels = ["Restart Race", "Retire", "Instant Replay"].map(str::to_owned);
        let fonts = &p.fonts;
        let span = |t: &osd::TextLayout, b: &[f32; 6], label: &str| fonts.get(&t.font).map(|f| osd_scene::text_span(f, label, t, b));
        let pills = strip.place(&labels, &span);
        for (k, pill) in pills.iter().enumerate() {
            let area = l.items.iter().filter_map(|i| Some(area(pill[i.strip?.0]?, &i.bounds)));
            let [lo, hi] = area.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]).unwrap();
            println!("pill {k} {lo:.3} {hi:.3}");
            assert!(lo.cmpge(Vec2::ZERO).all() && hi.cmple(Vec2::ONE).all(), "pill {k} inside the view");
        }
    }

    /// Needs GRID_GAME_ROOT: the stats screen lays out with both pages'
    /// three lines inside the view of its camera.
    #[test]
    #[ignore]
    fn stats_screen_lays_out() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root, &[]).unwrap();
        let l = &p.layouts[Screen::Stats as usize];
        println!("pose {:?} items {} skipped {:?}", l.pose, l.items.len(), l.skipped);
        for k in 0..3 {
            for big in [true, false] {
                assert!(
                    l.items.iter().any(|i| i.gate.page == Some(big) && matches!(&i.shape, Shape::Text { field, .. } if *field == Field::Line(k))),
                    "line {k} big {big}"
                );
            }
        }
        let view = Mat4::look_at_rh(l.pose.eye, l.pose.target, Vec3::Y);
        let proj = Mat4::perspective_rh(l.pose.fov_degrees.to_radians(), 1.6, l.near, l.far);
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for it in l.items.iter().filter(|i| !i.gate.hidden) {
            let b = it.bounds;
            for k in 0..8 {
                let c = Vec3::new(b[if k & 1 == 0 { 0 } else { 3 }], b[if k & 2 == 0 { 1 } else { 4 }], b[if k & 4 == 0 { 2 } else { 5 }]);
                let q = proj * view * it.world.transform_point3(c).extend(1.);
                assert!(q.w > 0., "art behind the camera");
                let n = q.truncate().truncate() / q.w;
                lo = lo.min(n);
                hi = hi.max(n);
            }
        }
        println!("ndc lo {lo:.2} hi {hi:.2}");
        assert!((l.pose.time - 4. / 3.).abs() < 1e-3, "the event's frame");
        // [M] The original at 1920x1080: "01:27.86" from 0.185 to 0.81 of the
        // width, 0.43 to 0.56 of the height.
        let value = l.items.iter().find(|i| i.gate.page == Some(false) && matches!(&i.shape, Shape::Text { field: Field::Line(1), .. })).unwrap();
        let Shape::Text { layout, .. } = &value.shape else { unreachable!() };
        let letters = osd_scene::text_mesh(&p.fonts[&layout.font], "01:27.86", layout, &value.bounds);
        let proj = Mat4::perspective_rh(board_fov(Screen::Stats, 16. / 9.), 16. / 9., l.near, l.far);
        let (mut from, mut to) = (Vec2::MAX, Vec2::MIN);
        for q in &letters.positions {
            let q = proj * view * value.world.transform_point3(Vec3::from_array(*q)).extend(1.);
            let q = Vec2::new(0.5 + 0.5 * q.x / q.w, 0.5 - 0.5 * q.y / q.w);
            (from, to) = (from.min(q), to.max(q));
        }
        println!("value from {from:.3} to {to:.3}");
        assert!((to.x - from.x - 0.624).abs() < 0.02 && (0.5 * (to.x + from.x) - 0.498).abs() < 0.015, "{from} {to}");
        assert!(lo.cmpge(Vec2::splat(-1.)).all() && hi.cmple(Vec2::ONE).all(), "inside the view");
        assert!(hi.x - lo.x > 0.25 && hi.y - lo.y > 0.1, "drawn at a readable size");
    }

    /// Needs GRID_GAME_ROOT: the stat glyphs do not slide per page. Their
    /// slides (`Anim!109` chunky, `Anim!108` normal: parked 0, on 3, off 4)
    /// rest at the FEANIMDATA defaultFrame, which is the "on" key the layout
    /// places them at, and their event chain is only the shared generic tail:
    /// neither the screen's `enter`/`exit` nor the presenter's 2 s
    /// `per_set_pause` Play message (handler 0x5426F0) names an event of
    /// theirs, so nothing plays the 0 and 4 keys [D: data; I: Play message
    /// matched by event name as for every screen event].
    #[test]
    #[ignore]
    fn stats_glyphs_rest_on_their_default_frame() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = grid_formats::game_fs::read(root.join(PACKAGES[0])).unwrap();
        let tree = pssg::read_tree(&bytes).unwrap();
        let scene = osd::read_scene(&tree).unwrap();
        for id in ["Anim!109", "Anim!108"] {
            let an = scene.animations.iter().find(|a| a.id == id).unwrap_or_else(|| panic!("{id}"));
            let c = an.channels.iter().find(|c| slide(c, Vec3::new(c.components[0].sample(0.), c.components[1].sample(0.), c.components[2].sample(0.))).is_some());
            let c = c.unwrap_or_else(|| panic!("{id}: no three-key slide"));
            let keys: Vec<f32> = c.components[2].0.iter().map(|k| k.time).collect();
            println!("{id} default {} keys {keys:?} events {}", an.default_frame, an.events.len());
            assert_eq!(keys.len(), 3);
            assert!((an.default_frame - keys[1]).abs() < 1e-3, "{id}: rests on the middle key");
            for name in ["enter", "exit", "per_set_pause", "between_set_pause", "pausecomplete"] {
                assert!(an.event(name).is_none(), "{id}: {name}");
            }
        }
    }

    /// Needs GRID_GAME_ROOT: the drift scoreboard lays out with every
    /// statistic, the drift type columns and its title, inside the view.
    #[test]
    #[ignore]
    fn drift_scoreboard_lays_out() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root, &[]).unwrap();
        let l = &p.layouts[Screen::DriftScoreboard as usize];
        println!("pose {:?} pitch {} items {} skipped {:?}", l.pose, l.pitch, l.items.len(), l.skipped);
        assert!((l.pitch.y + 8.).abs() < 0.5, "{}", l.pitch);
        for i in 0..crate::post_race::DRIFT_STATS.len() {
            for value in [false, true] {
                let f = Field::Stat(i, value);
                assert!(l.items.iter().any(|it| matches!(&it.shape, Shape::Text { field, .. } if *field == f)), "{f:?}");
            }
        }
        for f in [Field::Title, Field::Header(Column::DriftType), Field::Header(Column::Amount), Field::Cell(Column::DriftType), Field::Cell(Column::Time)] {
            assert!(l.items.iter().any(|i| matches!(&i.shape, Shape::Text { field, .. } if *field == f)), "{f:?}");
        }
        for field in [Field::ScoreboardPlayer, Field::ScoreboardEvent] {
            assert!(l.items.iter().any(|item| matches!(&item.shape, Shape::Text { field: glyph, .. } if *glyph == field)), "{field:?}");
        }
        assert_eq!(
            l.items.iter().filter(|item| l.materials[item.material].backdrop).count(),
            2,
            "each personal scoreboard centre face is behind the headings and statistics",
        );
        let view = Mat4::look_at_rh(l.pose.eye, l.pose.target, Vec3::Y);
        for aspect in [1.25, 4. / 3., 1.6, 16. / 9., 21. / 9.] {
            let fov = board_fov(Screen::DriftScoreboard, aspect);
            let proj = Mat4::perspective_rh(fov, aspect, l.near, l.far);
            let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for it in &l.items {
                let [from, to] = corners(&it.bounds).fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[lo, hi], c| {
                    let q = proj * view * it.world * c.extend(1.);
                    assert!(q.w > 0., "art behind the camera");
                    let n = q.truncate().truncate() / q.w;
                    [lo.min(n), hi.max(n)]
                });
                let m = &l.materials[it.material];
                if from.cmplt(Vec2::splat(-1.)).any() || to.cmpgt(Vec2::ONE).any() {
                    println!("aspect {aspect}: outside {from:.3} {to:.3} text {} backdrop {} {:?} {:?} gate {:?}", matches!(it.shape, Shape::Text { .. }), m.backdrop, m.diffuse, m.pattern, it.gate);
                }
                lo = lo.min(from);
                hi = hi.max(to);
            }
            println!("aspect {aspect}: ndc lo {lo:.2} hi {hi:.2}");
            assert!(lo.cmpge(Vec2::splat(-1.)).all() && hi.cmple(Vec2::splat(1.)).all(), "art leaves the view at aspect {aspect}: {lo} {hi}");
        }
    }

    /// Needs GRID_GAME_ROOT: the results screen lays out and loads.
    #[test]
    #[ignore]
    fn results_screen_lays_out() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let flags = ["image_flag_f_usa".into(), "image_flag_f_southafrica".into()];
        let roster = crate::post_race::DriverRoster::load(
            &root, &crate::settings::Settings::new(), &crate::pause_menu::Labels::default(),
            crate::post_race::ResultEntrants { drivers: &[], liveries: &[], race_day_player_team: false },
        );
        let badges = flags.iter().cloned().chain(roster.badge_textures().map(str::to_owned)).collect::<Vec<_>>();
        let p = prepare(&root, &badges).unwrap();
        let l = &p.layouts[0];
        assert!(l.items.iter().any(|item| item.gate.badge && item.gate.variant == Variant::Race));
        assert!(l.items.iter().any(|item| item.gate.badge && item.gate.variant == Variant::LeMans));
        for class in ["lmp1", "lmp2", "gt1", "gt2"] {
            assert!(p.images.contains_key(&format!("le_mans_class_le_mans_{class}")));
        }
        assert!(flags.iter().all(|flag| p.images.get(flag).is_some_and(|image| {
            image.texture_descriptor.size.width == 64 && image.texture_descriptor.size.height == 32
        })));
        let texts = l.items.iter().filter(|i| matches!(i.shape, Shape::Text { .. })).count();
        let rows = l.items.iter().filter(|i| i.gate.row).count();
        println!(
            "pose {:?} near {} far {} pitch {} items {} texts {texts} row items {rows} materials {} images {} fonts {:?} skipped {:?}",
            l.pose,
            l.near,
            l.far,
            l.pitch,
            l.items.len(),
            l.materials.len(),
            p.images.len(),
            p.fonts.keys().collect::<Vec<_>>(),
            l.skipped
        );
        let states: Vec<_> = l.materials.iter().map(|m| m.states).filter(|s| s.iter().any(Option::is_some)).collect();
        println!("state colours [player, deactivate] {states:?}");
        let text = l
            .items
            .iter()
            .filter(|i| matches!(i.shape, Shape::Text { .. }) && i.gate.row)
            .map(|i| l.materials[i.material].states)
            .filter(|s| s[1].is_some())
            .collect::<Vec<_>>();
        let near = |c: Option<Vec3>, v: f32| c.is_some_and(|c| (c.x - v).abs() < 0.01);
        assert!(!text.is_empty() && text.iter().all(|s| near(s[0], 0.1) && near(s[1], 0.83)), "row text dark on the player's row, light elsewhere: {text:?}");
        assert!(states.iter().any(|s| near(s[0], 0.6) && near(s[1], 0.1)), "the cursor pill lights on the player's row");
        // Where the art lands on the Results frame, including a 5:4 window.
        let view = Mat4::look_at_rh(l.pose.eye, l.pose.target, Vec3::Y);
        let lens = |aspect: f32| Mat4::perspective_rh(board_fov(Screen::Results, aspect), aspect, l.near, l.far);
        // [M] The frame of the original's board is 0.645 of a 16:9 picture
        // wide and 1028 of 1280 pixels at 5:4.
        for (aspect, wide) in [(16. / 9., 0.645f32), (1.25, 1028. / 1280.)] {
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for it in l.items.iter().filter(|it| it.gate.chrome_scroll == Some(false)) {
                let (world, b) = (it.chrome_world.last().copied().unwrap_or(it.world), it.bounds);
                for x in [b[0], b[3]] {
                    let q = lens(aspect) * view * world.transform_point3(Vec3::new(x, b[1], b[5])).extend(1.);
                    (lo, hi) = (lo.min(q.x / q.w), hi.max(q.x / q.w));
                }
            }
            println!("board at {aspect:.2}: {:.3} wide, {wide:.3} in the original", (hi - lo) / 2.);
            assert!(((hi - lo) / 2. / wide - 1.).abs() < 0.02, "{lo} {hi} {wide}");
        }
        let proj = lens(1.25);
        let ndc = |w: Vec3| {
            let q = proj * view * w.extend(1.);
            assert!(q.w > 0., "art behind the camera");
            q.truncate().truncate() / q.w
        };
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for it in &l.items {
            let world = it.chrome_world.last().copied().unwrap_or(it.world);
            let b = it.bounds;
            for k in 0..8 {
                let c = Vec3::new(b[if k & 1 == 0 { 0 } else { 3 }], b[if k & 2 == 0 { 1 } else { 4 }], b[if k & 4 == 0 { 2 } else { 5 }]);
                let n = ndc(world.transform_point3(c));
                lo = lo.min(n);
                hi = hi.max(n);
            }
        }
        println!("ndc lo {lo:.2} hi {hi:.2}");
        assert!(lo.cmpge(Vec2::splat(-1.)).all() && hi.cmple(Vec2::splat(1.)).all(), "art leaves the view: {lo} {hi}");
        assert!((l.pose.time - 6.333).abs() < 0.01, "{:?}", l.pose);
        assert!((l.pitch.y + 8.).abs() < 0.5, "{}", l.pitch);
        // [M] In the original at 2560x1440 a table of 12 stands 1.06 (x 4)
        // higher than the file has it, one of 8 rows 2.74 lower, with pills
        // 4.2 higher than under a table of 12.
        let lift = l.lift.expect("the centred pile");
        let shift = |rows, pills| pile_shift(lift, l.pitch, rows, pills).y / 4.;
        println!("pile {:.2} {:.2} {:.2} {:.2}", shift(12, false), shift(8, false), shift(12, true), shift(8, true));
        assert!((shift(12, false) - 1.06).abs() < 0.25 && (shift(8, false) + 2.74).abs() < 0.25);
        assert!((shift(8, true) - shift(12, true) - 4.2).abs() < 0.4 && shift(20, true) == shift(12, true));
        for f in [Field::Title, Field::Body, Field::Header(Column::Driver), Field::Cell(Column::Driver), Field::Cell(Column::Time)] {
            assert!(l.items.iter().any(|i| matches!(&i.shape, Shape::Text { field, .. } if *field == f)), "{f:?}");
        }
        assert_eq!(l.items.iter().filter(|i| matches!(i.shape, Shape::Text { field: Field::Title, .. })).count(), 1);
        assert!(rows > 0 && texts > 0);
        for scroll in [false, true] {
            assert!(l.items.iter().any(|item| item.gate.chrome_scroll == Some(scroll)
                && item.chrome_world.len() == DEFS[0].visible
                && item.chrome_world.first() != item.chrome_world.last()));
            let backdrops = l.items.iter().filter(|item| item.gate.chrome_scroll == Some(scroll)
                && l.materials[item.material].backdrop).count();
            assert_eq!(backdrops, 1, "one centre face per frame branch");
        }
        assert!(l.items.iter().all(|item| !l.materials[item.material].backdrop
            || matches!(item.shape, Shape::Static(_))));
        // The slide in and out: off to the left at the start of `enter`,
        // at rest when it ends, off to the right at the end of `exit`.
        let moved = l.items.iter().filter(|i| !i.motion.is_empty()).count();
        println!("motions {} items moved {moved} enter {:.2}s exit {:.2}s", l.motions.len(), play_seconds(&l.motions, Play::Enter), play_seconds(&l.motions, Play::Exit));
        assert!(!l.motions.is_empty() && moved * 2 > l.items.len(), "{moved} of {}", l.items.len());
        assert!((play_seconds(&l.motions, Play::Enter) - 0.4).abs() < 1e-3);
        for m in &l.motions {
            println!(
                "motion {} held {} enter {:?} exit {:?}",
                m.channel.target,
                m.held,
                m.enter.as_ref().map(|e| (e.duration, &e.steps)),
                m.exit.as_ref().map(|e| (e.duration, &e.steps))
            );
            // At rest when `enter` ends and when `exit` starts.
            assert!(m.offset(m.frame(Play::Enter, 0.4)).length() < 1e-3);
            assert!(m.offset(m.frame(Play::Exit, 0.)).length() < 1e-3);
        }
        // Per drawn item, all its animated ancestors together.
        let (mut slides_in, mut slides_out, mut from_off) = (0, 0, 0);
        for i in l.items.iter().filter(|i| !i.motion.is_empty()) {
            let centre = i.world.transform_point3(Vec3::new((i.bounds[0] + i.bounds[3]) / 2., (i.bounds[1] + i.bounds[4]) / 2., (i.bounds[2] + i.bounds[5]) / 2.));
            let x = |play, t| ndc(centre + i.motion.iter().map(|&m| l.motions[m].offset(l.motions[m].frame(play, t))).sum::<Vec3>()).x;
            let rest = x(Play::Enter, 0.4);
            slides_in += usize::from(x(Play::Enter, 0.) < rest - 0.1);
            slides_out += usize::from(x(Play::Exit, 0.4) > rest + 0.1);
            from_off += usize::from(x(Play::Enter, 0.) < -1.);
        }
        println!("items slide in {slides_in} out {slides_out} from off screen {from_off} of {moved}");
        assert!(slides_out * 2 > moved && slides_in * 2 > moved && from_off > 0);
    }

    #[test]
    fn results_frame_switches_only_above_visible_capacity() {
        let mut board = Board {
            view: View::default(),
            drift: false,
            fourth: Fourth::Team,
            screen: Screen::Results,
        };
        let fixed = gate(&["null=frame_base", CHROME_FIXED], &DEFS[0]);
        let scroll = gate(&["null=frame", CHROME_SCROLL], &DEFS[0]);
        for count in [1, DEFS[0].visible, DEFS[0].visible + 1] {
            board.view.table.resize_with(count + 1, Default::default);
            assert_eq!(visible(&fixed, None, &board), count <= DEFS[0].visible);
            assert_eq!(visible(&scroll, None, &board), count > DEFS[0].visible);
        }
    }

    /// A strip like the results screens': two pill templates (x 0 and 2.0),
    /// each a stacker of a left cap, a scaler middle (scalee and label at
    /// -0.5) and a right cap at 1.08.
    fn synthetic_strip() -> Strip {
        let text = osd::TextLayout {
            font: "swiss_black0".into(),
            height: 0.5,
            depth: 0.,
            h_align: 0,
            v_align: 0,
            wrapping: 0,
            line_spacing: 1.,
            tracking: 0.,
            case: 0,
        };
        let node = |flow, parent, x: f32, own: Option<[f32; 2]>| FlowNode {
            flow,
            parent,
            children: Vec::new(),
            local: Mat4::from_translation(Vec3::new(x, 0.25, 1.)),
            own,
            text: None,
            gaps: Vec::new(),
            start: 0.,
        };
        let mut nodes = vec![node(Flow::Stacker, None, 0., None)];
        for x in [2.0, 0.] {
            let pill = nodes.len();
            nodes.push(node(Flow::Plain, Some(0), x, None));
            nodes.push(node(Flow::Stacker, Some(pill), 0., None));
            let build = pill + 1;
            nodes.push(node(Flow::Plain, Some(build), 1.08, Some([0., 0.5])));
            nodes.push(node(Flow::Plain, Some(build), 0., Some([0., 0.5])));
            nodes.push(node(Flow::Scaler, Some(build), 1.0, None));
            let middle = nodes.len() - 1;
            nodes.push(node(Flow::Scalee, Some(middle), -0.5, Some([0., 0.58])));
            let mut label = node(Flow::Plain, Some(middle), -0.5, Some([0., 0.6]));
            label.text = Some((text.clone(), [0., 0., 0., 0.6, 0.5, 0.]));
            nodes.push(label);
        }
        for f in 1..nodes.len() {
            let p = nodes[f].parent.unwrap();
            nodes[p].children.push(f);
        }
        // The load-time order, gaps and starts as `Strip::find` derives them.
        let mut extent: Vec<Option<[f32; 2]>> = vec![None; nodes.len()];
        for f in (0..nodes.len()).rev() {
            let e = nodes[f].children.iter().fold(nodes[f].own, |e, &c| union(e, extent[c].map(|x| through(&nodes[c].local, x))));
            extent[f] = e;
        }
        let spans: Vec<Option<[f32; 2]>> = (0..nodes.len()).map(|c| extent[c].map(|e| through(&nodes[c].local, e))).collect();
        for n in nodes.iter_mut().filter(|n| n.flow == Flow::Stacker) {
            sort_stacker(n, &spans);
        }
        Strip { nodes, base: Mat4::IDENTITY }
    }

    #[test]
    fn stackers_keep_their_load_gaps() {
        let s = synthetic_strip();
        let root = &s.nodes[0];
        // Template 0 is the one at x 0 (authored second).
        assert_eq!(root.children, [8, 1]);
        assert!((root.gaps[0] - 0.42).abs() < 1e-5 && root.gaps[1] == 0. && root.start == 0., "{:?} {}", root.gaps, root.start);
        let build = &s.nodes[9];
        assert_eq!(build.children, [11, 12, 10], "left cap, middle, right cap");
        let want = [0., -0.02, 0.];
        assert!(build.gaps.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-5), "{:?}", build.gaps);
        assert_eq!((s.template(14), s.template(7), s.template(0)), (Some(0), Some(1), None));
    }

    #[test]
    fn pills_reflow_around_their_labels() {
        let s = synthetic_strip();
        let labels: Vec<String> = ["AB", "ABCD", "X", ""].map(String::from).into();
        // A label 0.1 wide per character.
        let span = |_: &osd::TextLayout, _: &[f32; 6], l: &str| Some([0., 0.1 * l.len() as f32]);
        let pills = s.place(&labels, &span);
        assert_eq!(pills.len(), 4);
        let x = |k: usize, f: usize| pills[k][f].map(|w| w.w_axis.x);
        let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
        // Pill 0 (template 0): right cap after the 0.2 label, gap -0.02.
        assert!(near(x(0, 8), 0.) && near(x(0, 10), 0.68), "{:?} {:?}", x(0, 8), x(0, 10));
        // The scalee spans the label: scale 0.2 / 0.58 from x 0.5.
        let center = pills[0][13].unwrap();
        assert!((center.x_axis.x - 0.2 / 0.58).abs() < 1e-4 && near(Some(center.w_axis.x), 0.5) && near(Some(center.w_axis.y), 1.25));
        assert!(pills[0][1].is_none(), "template 1's nodes are not in pill 0");
        // Pill 1 (template 1) starts after pill 0 and the 0.42 gap; pill 2
        // clones it after the same gap.
        assert!(near(x(1, 1), 1.6) && near(x(1, 3), 1.6 + 0.88), "{:?} {:?}", x(1, 1), x(1, 3));
        assert!(near(x(2, 1), 3.4) && near(x(2, 3), 3.4 + 0.58), "{:?} {:?}", x(2, 1), x(2, 3));
        assert!(pills[2][8].is_none());
        // An empty label shows no pill.
        assert!(pills[3].iter().all(Option::is_none));
        // The stacker keeps y and z.
        assert!(near(pills[1][3].map(|w| w.w_axis.y), 1.) && near(pills[1][3].map(|w| w.w_axis.z), 4.));
    }

    #[test]
    fn post_race_pills_fit_the_strip() {
        use crate::post_race::{RESULTS_PILLS, TEST_DRIVE_WRECK_PILLS, WRECK_PILLS};
        assert!(RESULTS_PILLS.len() <= MAX_PILLS && WRECK_PILLS.len() <= MAX_PILLS && TEST_DRIVE_WRECK_PILLS.len() <= MAX_PILLS);
    }

    /// The pill strips of the packages (`GRID_GAME_ROOT`).
    #[test]
    #[ignore]
    fn pill_strips_lay_out() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root, &[]).unwrap();
        for (screen, l) in SCREENS.iter().zip(&p.layouts) {
            // The stats screen has no pills.
            if matches!(screen, Screen::Stats) {
                assert!(l.strip.is_none());
                continue;
            }
            let s = l.strip.as_ref().unwrap_or_else(|| panic!("{screen:?}: no strip"));
            let root = &s.nodes[0];
            println!("{screen:?} templates {} gaps {:?} start {}", root.children.len(), root.gaps, root.start);
            assert_eq!(root.children.len(), 2);
            assert!((root.gaps[0] - 0.42).abs() < 0.01);
            let builds: Vec<&FlowNode> = s.nodes.iter().skip(1).filter(|n| n.flow == Flow::Stacker).collect();
            assert_eq!(builds.len(), 2);
            for b in builds {
                assert!(b.gaps.len() == 3 && b.gaps[0].abs() < 0.01 && (b.gaps[1] + 0.02).abs() < 0.01, "{:?}", b.gaps);
            }
            let labels = l.items.iter().filter(|i| matches!(i.shape, Shape::Text { field: Field::Pill, .. })).count();
            assert_eq!(labels, 2, "{screen:?}: a label per template");
            // The labels' text boxes lie in their node's x-z plane
            // (`osd_scene::text_mesh` lays them out there).
            for i in l.items.iter().filter(|i| matches!(i.shape, Shape::Text { field: Field::Pill, .. })) {
                let b = i.bounds;
                assert!(b[4] - b[1] < 1e-4 && b[5] - b[2] > 1., "{b:?}");
            }
            // The pill (`pill_glow_txtrd_2`) lights orange with glow on
            // `activate` and goes dark on `deactivate`; its label
            // (`text_pill_optiontitles`) dark on the lit pill, light on the
            // others.
            let events: Vec<_> = l.items.iter().filter(|i| i.strip.is_some()).map(|i| l.materials[i.material].events).filter(|e| e[0].is_some()).collect();
            let near = |v: f32, w: f32| (v - w).abs() < 0.02;
            assert!(
                events.iter().any(|e| e[0].is_some_and(|v| near(v.colour.x, 1.) && near(v.colour.y, 0.79) && v.a.x > 0.1)
                    && e[1].is_some_and(|v| near(v.colour.x, 0.1) && v.a.x < 0.01)),
                "{events:?}"
            );
            assert!(events.iter().any(|e| e[0].is_some_and(|v| near(v.colour.x, 0.1)) && e[1].is_some_and(|v| near(v.colour.x, 0.83))), "{events:?}");
            let labels: Vec<String> = crate::post_race::RESULTS_PILLS.iter().map(|(_, id)| id.to_string()).collect();
            let fonts = &p.fonts;
            let span = |t: &osd::TextLayout, b: &[f32; 6], label: &str| fonts.get(&t.font).map(|f| osd_scene::text_span(f, label, t, b));
            let pills = s.place(&labels, &span);
            let xs: Vec<f32> = pills.iter().filter_map(|p| p.iter().flatten().next().map(|w| w.w_axis.x)).collect();
            println!("{screen:?} pill x {xs:?}");
            assert!(xs.len() == 4 && xs.windows(2).all(|w| w[1] > w[0]));
        }
    }
}
