//! The player's race HUD size and margins (`[osd] hud_scale`, `hud_margin_x`,
//! `hud_margin_y`), and the phone's arrangement around the touch buttons
//! (docs/RACE_HUD.md section 6.9). AUTHORED: the original has neither.
//!
//! Every group of the OSD scene is scaled and moved on the screen, after the
//! projection (`osd.wgsl`), so its text stays as sharp as at 100 %. A corner
//! group keeps its visible corner, the middle groups the middle of their
//! edge. At 100 % and the original's margins every [`Place`] is the identity.
//!
//! Lengths here are half screen heights: the screen runs from -1 to 1 upwards
//! and from -aspect to aspect to the right.

use crate::touch_grid::{self, Stand};
use bevy::prelude::*;

/// A part of the HUD that moves as one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Group {
    /// Not part of the layout: name tags over cars, other scenes.
    #[default]
    Free,
    /// Lap counter, times and drift points.
    Lap,
    /// Position and names.
    Position,
    Minimap,
    Dial,
    /// Drift combo, penalties, wrong way, hints.
    Top,
    /// Drift angle.
    Bottom,
    /// The countdown's box under the lap group.
    Countdown,
    /// The list of damaged parts, which is not part of the scene.
    Damage,
}

pub const GROUPS: usize = 9;

impl Group {
    /// The group a scene node starts (its subtree belongs to it).
    pub fn of(node: &str) -> Option<Self> {
        Some(match node {
            "object/lap_time=lap_time" | "object/points_main=points" => Self::Lap,
            "object/messagebox=counter" => Self::Countdown,
            "object/position_main=position" => Self::Position,
            "object/minimap_main=minimap" => Self::Minimap,
            "object/dial_main=dial" => Self::Dial,
            "anim_top" | "object/drift_message=drift_message" => Self::Top,
            "anim_bottom" => Self::Bottom,
            _ => return None,
        })
    }

    /// Which way the group moves with [`side_shift`].
    fn side(self) -> f32 {
        match self {
            Self::Lap | Self::Minimap | Self::Countdown => -1.,
            Self::Position | Self::Dial => 1.,
            _ => 0.,
        }
    }

    /// Its edge of the screen: 1 at the top, -1 at the bottom.
    fn end(self) -> f32 {
        match self {
            Self::Lap | Self::Position | Self::Countdown | Self::Top => 1.,
            Self::Minimap | Self::Dial | Self::Damage | Self::Bottom => -1.,
            Self::Free => 0.,
        }
    }
}

/// Scale about the middle of the screen, then a shift, in clip space units
/// (-1 to 1 on both axes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub scale: f32,
    pub shift: Vec2,
}

impl Default for Place {
    fn default() -> Self {
        Self { scale: 1., shift: Vec2::ZERO }
    }
}

pub const SCALE: std::ops::RangeInclusive<u8> = 50..=150;
pub const SCALE_STEP: u8 = 5;
pub const MARGIN: std::ops::RangeInclusive<u8> = 0..=20;

/// The distance of the HUD's visible edges from the edges of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Margin {
    /// Every group where the original's layout data puts it.
    #[default]
    Original,
    /// All groups at one edge this many percent of the screen from it.
    Percent(u8),
}

impl Margin {
    /// The original's distances in percent at the sides and at the top and
    /// bottom, rounded up from the 7.7 and 8.0 to 9.2 measured at 16:9.
    /// `Original` stands before this number in the row of choices.
    pub const SIDE: u8 = 8;
    pub const END: u8 = 9;
    /// The number of the last step.
    pub const LAST: u8 = 21;

    /// The step in the row of choices, 0 to [`Self::LAST`].
    pub fn step(self, original: u8) -> u8 {
        match self {
            Self::Original => original,
            Self::Percent(p) => p + u8::from(p >= original),
        }
    }

    pub fn at_step(step: u8, original: u8) -> Self {
        match step.min(Self::LAST) {
            s if s == original => Self::Original,
            s => Self::Percent(s - u8::from(s > original)),
        }
    }

    pub fn label(self, original: u8) -> String {
        match self {
            Self::Original => format!("Original ({original}%)"),
            Self::Percent(p) => format!("{p}%"),
        }
    }

    /// The value in settings.ini.
    pub fn text(self) -> String {
        match self {
            Self::Original => "original".into(),
            Self::Percent(p) => p.to_string(),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("original") {
            return Some(Self::Original);
        }
        let p = text.trim_end_matches('%').trim().parse().ok()?;
        MARGIN.contains(&p).then_some(Self::Percent(p))
    }
}

/// What the player chose.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudLayout {
    /// Percent of the original size.
    pub scale: u8,
    /// Distance from the sides, percent of the screen width.
    pub margin_x: Margin,
    /// Distance from the top and bottom, percent of the height.
    pub margin_y: Margin,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self { scale: 100, margin_x: Margin::Original, margin_y: Margin::Original }
    }
}

/// The distances the groups are given, half screen heights; `None` leaves
/// every group its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Edges {
    x: Option<f32>,
    y: Option<f32>,
    /// What a cutout or a rounded corner takes: never less than this.
    keep: Vec2,
}

impl Edges {
    fn of(layout: HudLayout, aspect: f32, side: f32, keep: Vec2) -> Self {
        let share = |m: Margin, size: f32, own: f32, keep: f32| match m {
            Margin::Original => (keep > own).then_some(keep),
            Margin::Percent(p) => Some((f32::from(p) / 100. * size).max(keep)),
        };
        let (side, end) = (aspect - POSITION[2] - side, 1. - POSITION[3]);
        Self { x: share(layout.margin_x, 2. * aspect, side, keep.x), y: share(layout.margin_y, 2., end, keep.y), keep }
    }

    fn times(self, x: f32, y: f32) -> Self {
        let less = |v: Option<f32>, keep: f32, by: f32| v.map(|v| keep + (v - keep) * by);
        Self { x: less(self.x, self.keep.x, x), y: less(self.y, self.keep.y, y), keep: self.keep }
    }

    fn less(self) -> Self {
        let share = if self.largest() < 0.02 { 0. } else { 0.7 };
        self.times(share, share)
    }

    /// The most that can give way; nothing can at 0.
    fn largest(self) -> f32 {
        self.x.map_or(0., |x| x - self.keep.x).max(self.y.map_or(0., |y| y - self.keep.y))
    }
}

/// A box: left, bottom, right, top.
pub(crate) type Box4 = [f32; 4];

// The groups' widest extent at 16:9, from the scene's saved boxes and the end
// of their slide-in [D bounds]; `the_scene_fits_the_boxes` reads them again.
// The saved texts are long placeholders, so the inner edges of the lap and
// the position group are those of the widest real texts. The edges towards the
// screen's edge are the visible ones, measured in a 1920x1080 picture: the
// letters, the dial with the gear number and the rev lights, the map's frame (its flag stands
// 5 pixels further out). The meshes reach up to 0.06 further, transparent.
const LAP: Box4 = [-1.506, 0.501, -0.700, 0.819];
const POSITION: Box4 = [0.605, 0.457, 1.506, 0.819];
const MINIMAP: Box4 = [-1.500, -0.841, -1.125, -0.354];
const DIAL: Box4 = [0.874, -0.837, 1.506, -0.234];
const BOTTOM: Box4 = [-0.185, -0.823, 0.185, -0.479];
/// "LAP 10/12", wider than [`LAP`].
const LONG_LAP: f32 = -0.520;
/// The times under the lap, and the place over the names.
const LAP_TIMES: f32 = -0.730;
const PLACE: f32 = 0.870;
/// The lower edge of the countdown's box under the lap group.
const COUNTDOWN: f32 = 0.211;
/// The lower edge of the hint in a drift event.
const HINT: f32 = 0.243;
/// Free space kept between two groups.
const GAP: f32 = 0.02;

/// What stands between the corner groups in this event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Middle {
    /// The wrong-way pill, no lower than the place and the lap counter.
    #[default]
    Race,
    /// The same, and the countdown's box under the lap group.
    TimeTrial,
    /// The penalties.
    Touge,
    /// The combo, the hint and the drift angle.
    Drift,
}

impl Middle {
    /// Half its width.
    fn half(self) -> f32 {
        match self {
            Self::Race | Self::TimeTrial => 0.073,
            Self::Touge => 0.123,
            Self::Drift => 0.2,
        }
    }

    /// Its upper edge.
    fn top(self) -> f32 {
        match self {
            // The wrong-way pill; the penalties stand under its place.
            Self::Race | Self::TimeTrial | Self::Touge => 0.735,
            // The combo's title, at the edge of the screen.
            Self::Drift => 1.,
        }
    }
}

/// What the running event shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub middle: Middle,
    /// Ten laps or more.
    pub long_laps: bool,
}

/// Half the height of the scene at the depth of the HUD, in layout units.
const HALF_HEIGHT: f32 = 357.9;

/// How far the side groups stand further out than at 16:9: the original's
/// ranges of `osd_layout` [D] for narrower screens, and their slope for wider
/// ones (race_osd.rs).
pub fn side_shift(aspect: f32) -> f32 {
    let units = match crate::race_osd::aspect_range(aspect).as_str() {
        "1.2" => -160.,
        "1.3" => -135.,
        "1.6" => -53.,
        _ => (aspect - 16. / 9.).max(0.) * crate::race_osd::LAYOUT_SLOPE,
    };
    units / HALF_HEIGHT
}

/// The places of this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Places(pub [Place; GROUPS]);

impl Places {
    /// Where a point stands on a screen of `size`, given by its distances
    /// from the right and the bottom edge at 100 %: the same two distances.
    pub fn corner_distances(&self, group: Group, right: f32, bottom: f32, size: Vec2) -> Vec2 {
        let p = self.0[group as usize];
        Vec2::new(
            (1. - (1. - 2. * right / size.x) * p.scale - p.shift.x) * size.x / 2.,
            (1. + (2. * bottom / size.y - 1.) * p.scale + p.shift.y) * size.y / 2.,
        )
    }

    /// The same two distances for a panel `width` wide that stands between
    /// the dial and the right edge of the screen, or left of the dial where
    /// that strip is too narrow for it. In logical pixels.
    pub fn beside_dial(&self, right: f32, bottom: f32, width: f32, size: Vec2) -> Vec2 {
        let p = self.0[Group::Dial as usize];
        if p == Place::default() {
            return Vec2::new(right, bottom);
        }
        let aspect = size.x / size.y;
        let dial = on_screen(p, Group::Dial, DIAL, aspect, side_shift(aspect));
        let strip = (aspect - dial[2]) * size.y / 2.;
        let x = if right + width * p.scale <= strip { right } else { (aspect - dial[0] + GAP) * size.y / 2. };
        Vec2::new(x, self.corner_distances(Group::Dial, right, bottom, size).y)
    }

    /// Where the point `at` of `group` (half screen heights at 100 % and
    /// 16:9) stands on a screen of `aspect`, and the group's scale.
    pub fn point(&self, group: Group, at: [f32; 2], aspect: f32) -> (Vec2, f32) {
        let place = self.0[group as usize];
        let b = on_screen(place, group, [at[0], at[1], at[0], at[1]], aspect, side_shift(aspect));
        (Vec2::new(b[0], b[1]), place.scale)
    }
}

/// What stands on the race screen now, groups and touch buttons, and the
/// screen's aspect: for things that look for a free place ([`Taken::free`]).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Taken {
    boxes: Vec<Box4>,
    /// The same without the minimap's group, where the corner light stands.
    others: Vec<Box4>,
    aspect: f32,
    keep: Vec2,
    dial: Box4,
    /// The dial's scale.
    scale: f32,
    /// Where the thumbs rest on a phone.
    thumbs: Vec<Box4>,
}

impl Taken {
    fn new(places: &[Place; GROUPS], shown: Shown, aspect: f32, side: f32, buttons: Option<&[Button]>, keep: Vec2) -> Self {
        let dial = on_screen(places[Group::Dial as usize], Group::Dial, DIAL, aspect, side);
        let scale = places[Group::Dial as usize].scale;
        let thumbs = if buttons.is_some() { THUMBS.iter().map(|b| on_layout(b, aspect)).collect() } else { Vec::new() };
        let mut all = boxes(shown);
        // Without touch buttons the damage list stands beside the dial.
        if buttons.is_some() {
            all.push((Group::Damage, damage(aspect)));
        }
        let groups = all.into_iter().map(|(g, b)| (g != Group::Minimap, on_screen(places[g as usize], g, b, aspect, side)));
        let buttons = buttons.unwrap_or_default().iter().map(|b| (true, on_layout(b, aspect)));
        let all: Vec<(bool, Box4)> = groups.chain(buttons).collect();
        let others = all.iter().filter(|b| b.0).map(|b| b.1).collect();
        Self { boxes: all.into_iter().map(|b| b.1).collect(), others, aspect, keep, dial, scale, thumbs }
    }

    /// The free place nearest to the dial's lower left corner for a box of
    /// `size` (half screen heights at 100 %), beside the middle of the screen:
    /// its scale, the dial's or the largest that fits, and its distances from
    /// the right and the lower edge in shares of the screen.
    pub fn near_dial(&self, size: Vec2) -> Option<(f32, Vec2)> {
        if self.boxes.is_empty() {
            return None;
        }
        let taken = || self.boxes.iter().chain(&self.thumbs);
        let edge = Vec2::new(self.aspect - self.keep.x.max(GAP), 1. - self.keep.y.max(GAP));
        let (right, low) = (self.dial[0] - GAP, self.dial[1]);
        let rights: Vec<f32> = taken().map(|b| b[0] - GAP).chain([edge.x, -CENTRE]).collect();
        let lows: Vec<f32> = taken().map(|b| b[3] + GAP).chain([low, -edge.y]).collect();
        let mut scale = self.scale;
        loop {
            let size = size * scale;
            let fits = |b: &Box4| {
                let beside = b[0] >= CENTRE || b[2] <= -CENTRE;
                let inside = b[0] >= -edge.x && b[1] >= -edge.y && b[2] <= edge.x && b[3] <= edge.y;
                beside && inside && !taken().any(|c| meet(b, c))
            };
            let far = |b: &Box4| (b[2] - right).abs() + (b[1] - low).abs();
            let found = (rights.iter())
                .flat_map(|&x| lows.iter().map(move |&y| [x - size.x, y, x, y + size.y]))
                .filter(fits)
                .min_by(|b, c| far(b).total_cmp(&far(c)));
            if let Some(b) = found {
                return Some((scale, Vec2::new((1. - b[2] / self.aspect) / 2., (1. + b[1]) / 2.)));
            }
            if scale <= LEAST {
                return None;
            }
            scale = (scale - 0.01).max(LEAST);
        }
    }

    /// The free place for a box of `size` (half screen heights) that is
    /// nearest to the upper right corner, height counting more than width:
    /// its distances from the right and the upper edge in shares of the
    /// screen. `None` where it fits nowhere in the upper half.
    pub fn free(&self, size: Vec2) -> Option<Vec2> {
        if self.boxes.is_empty() {
            return None;
        }
        let (right, top) = (self.aspect - self.keep.x.max(GAP), 1. - self.keep.y.max(GAP));
        // A free box can always slide right or up until it touches something.
        let rights = self.boxes.iter().map(|b| b[0] - GAP).chain([right]);
        let tops: Vec<f32> = self.boxes.iter().map(|b| b[1] - GAP).chain([top]).collect();
        let spot = |(right, top): (f32, f32)| [right - size.x, top - size.y, right, top];
        let fits = |b: &Box4| {
            b[0] >= -self.aspect && b[1] >= 0. && b[2] <= right && b[3] <= top && !self.boxes.iter().any(|c| meet(b, c))
        };
        let far = |b: &Box4| (self.aspect - b[2]) + 3. * (1. - b[3]);
        rights
            .flat_map(|r| tops.iter().map(move |t| (r, *t)))
            .map(spot)
            .filter(fits)
            .min_by(|b, c| far(b).total_cmp(&far(c)))
            .map(|b| Vec2::new((1. - b[2] / self.aspect) / 2., (1. - b[3]) / 2.))
    }

    /// Everything that stands on the race screen.
    pub(crate) fn boxes(&self) -> &[Box4] {
        &self.boxes
    }

    /// The box of [`Self::near_dial`] on the screen.
    pub(crate) fn near_dial_box(&self, size: Vec2) -> Option<Box4> {
        let (scale, at) = self.near_dial(size)?;
        let (right, low, size) = (self.aspect * (1. - 2. * at.x), 2. * at.y - 1., size * scale);
        Some([right - size.x, low, right, low + size.y])
    }

    /// What a camera hole or a rounded corner takes from the edges.
    pub fn keep(&self) -> Vec2 {
        self.keep
    }

    /// The middle nearest to `at` for a box of `size` that stands on nothing
    /// but the minimap's group; `at` itself where there is none.
    pub fn beside(&self, at: Vec2, size: Vec2) -> Vec2 {
        let half = size / 2.;
        let edge = Vec2::new(self.aspect, 1.) - self.keep - half + 1e-4;
        let fits = |p: &Vec2| {
            let b = [p.x - half.x, p.y - half.y, p.x + half.x, p.y + half.y];
            p.x.abs() <= edge.x && p.y.abs() <= edge.y && !self.others.iter().any(|c| meet(&b, c))
        };
        if fits(&at) {
            return at;
        }
        let xs = self.others.iter().flat_map(|b| [b[0] - GAP - half.x, b[2] + GAP + half.x]).chain([at.x]);
        let ys: Vec<f32> =
            self.others.iter().flat_map(|b| [b[1] - GAP - half.y, b[3] + GAP + half.y]).chain([at.y]).collect();
        xs.flat_map(|x| ys.iter().map(move |y| Vec2::new(x, *y)))
            .filter(fits)
            .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)))
            .unwrap_or(at)
    }
}

/// What the last places are for; the `f32` is the screen's aspect.
type Arranged = (HudLayout, Shown, f32, Option<Vec<Button>>, Vec2, bool, Option<Stand>);

/// Sets [`Places`] for the options, the window and the touch buttons.
#[allow(clippy::too_many_arguments)]
pub fn arrange(
    view: Res<crate::race_hud::HudView>,
    osd: Option<Res<crate::osd_scene::Osd>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    safe: Option<Res<crate::safe_area::SafeArea>>,
    cameras: Option<Res<crate::camera::Cameras>>,
    mut now: ResMut<Places>,
    mut taken: ResMut<Taken>,
    mut last: Local<Option<Arranged>>,
) {
    let Some(aspect) = osd.and_then(|osd| osd.aspect()) else {
        return;
    };
    let mobile = mobile.filter(|m| !m.pad);
    let buttons = mobile.as_ref().map(|m| m.buttons(aspect));
    // The gear buttons count also while they are away, so that nothing moves
    // with the gearbox.
    let stand = mobile.as_ref().and_then(|m| m.stand());
    let every = mobile.as_ref().filter(|_| stand.is_some()).map(|m| m.pictures(aspect, true));
    use crate::race_osd::LapFormat;
    let shown = Shown {
        middle: match view.stack.format {
            LapFormat::Drift | LapFormat::DriftFreestyle => Middle::Drift,
            LapFormat::Touge | LapFormat::Midnight => Middle::Touge,
            LapFormat::Race if view.position.is_none() => Middle::TimeTrial,
            LapFormat::Race => Middle::Race,
        },
        long_laps: view.lap.total.is_some_and(|n| n >= 10),
    };
    let keep = safe.map_or(Vec2::ZERO, |safe| safe.keep(aspect));
    // The middle of the lower edge is free from the bumper and the bonnet only.
    // With touch buttons the meter has its place between two of them.
    let aside = mobile.is_none() && view.drift_meter_all && shown.middle == Middle::Drift && !cameras.is_some_and(|c| c.mounted());
    let wanted = Some((view.layout, shown, aspect, buttons, keep, aside, stand));
    if *last == wanted {
        return;
    }
    *last = wanted;
    let buttons = last.as_ref().and_then(|l| l.3.as_deref());
    let side = side_shift(aspect);
    // Buttons that the player moved may stand where the grid has the HUD.
    let screen = Screen { shown, aspect, side, keep };
    let grid = stand.zip(every).and_then(|(stand, every)| screen.on_grid(view.layout, &stand, &every));
    now.0 = grid.unwrap_or_else(|| places_within(view.layout, shown, aspect, side, buttons, keep));
    let place = if aside { meter_aside(&now.0, shown, aspect, side, keep) } else { None };
    if let Some(place) = place {
        now.0[Group::Bottom as usize] = place;
    }
    *taken = Taken::new(&now.0, shown, aspect, side_shift(aspect), buttons, keep);
    println!("osd_layout {:?} aspect={aspect:.3} dial={:?}", view.layout, now.0[Group::Dial as usize]);
}

/// Half the width of the middle of the screen that the drift meter leaves
/// free: the steering wheel in the cockpit, the car in the chase views.
const CENTRE: f32 = 0.36;

/// AUTHORED: where the drift meter stands in the views in which the original
/// has none (`[osd] drift_meter = all`): right of the minimap, or as near to
/// it as there is room, at the map's scale or the largest that fits. The other
/// groups keep `places`, so that a change of view moves nothing else.
fn meter_aside(places: &[Place; GROUPS], shown: Shown, aspect: f32, side: f32, keep: Vec2) -> Option<Place> {
    let at = |group: Group, b: Box4| on_screen(places[group as usize], group, b, aspect, side);
    let taken: Vec<Box4> = boxes(shown).into_iter().filter(|b| b.0 != Group::Bottom).map(|(g, b)| at(g, b)).collect();
    let map = at(Group::Minimap, MINIMAP);
    let (left, low) = (map[2] + 2. * GAP, map[1]);
    let lefts: Vec<f32> = taken.iter().map(|b| b[2] + 2. * GAP).chain([map[0]]).collect();
    let lows: Vec<f32> = taken.iter().map(|b| b[3] + GAP).chain([low]).collect();
    let mut scale = places[Group::Minimap as usize].scale;
    loop {
        let size = Vec2::new(BOTTOM[2] - BOTTOM[0], BOTTOM[3] - BOTTOM[1]) * scale;
        let free = |b: &Box4| {
            b[0] >= keep.x - aspect && b[1] >= keep.y - 1. && b[2] <= -CENTRE && b[3] <= 1. - keep.y && !taken.iter().any(|c| meet(b, c))
        };
        let far = |b: &Box4| (b[0] - left).abs() + (b[1] - low).abs();
        let found = lefts
            .iter()
            .flat_map(|&x| lows.iter().map(move |&y| [x, y, x + size.x, y + size.y]))
            .filter(free)
            .min_by(|b, c| far(b).total_cmp(&far(c)));
        if let Some(b) = found {
            return Some(Place { scale, shift: Vec2::new((b[0] - BOTTOM[0] * scale) / aspect, b[1] - BOTTOM[1] * scale) });
        }
        if scale <= LEAST {
            return None;
        }
        scale = (scale - 0.01).max(LEAST);
    }
}

/// A button on the screen in fractions of the window, y downwards.
pub type Button = crate::touch_controls::Rect;

/// The lower corners belong to the player's thumbs, with or without a button.
const THUMBS: [Button; 2] =
    [Button { x0: 0., y0: 0.54, x1: 0.2, y1: 1. }, Button { x0: 0.8, y0: 0.54, x1: 1., y1: 1. }];

/// The smallest scale of a group between touch buttons.
const LEAST: f32 = 0.3;
/// The share of the others' size that the lower ones keep beside a margin.
const SMALL: f32 = 0.6;

/// The places of all groups (indexed by `Group as usize`) for a screen of
/// `aspect`; `side` is its [`side_shift`]. `buttons` are the touch controls,
/// `None` without them. `keep` is the least distance from the sides and from
/// the top and bottom ([`crate::safe_area::SafeArea::keep`]).
pub fn places_within(layout: HudLayout, shown: Shown, aspect: f32, side: f32, buttons: Option<&[Button]>, keep: Vec2) -> [Place; GROUPS] {
    let screen = Screen { shown, aspect, side, keep };
    let (mut scale, mut margin) = screen.fit(layout);
    let Some(buttons) = buttons else {
        return screen.corners(scale, margin);
    };
    let phone = Phone { screen, buttons: buttons.iter().map(|b| on_layout(b, aspect)).collect() };
    // First the margins give way, then the size, here and below.
    while scale > LEAST && !phone.upper_clear(scale, margin) {
        if margin.largest() > 0. {
            margin = margin.less();
        } else {
            scale -= 0.01;
        }
    }
    let sizes = |places: &[Place; GROUPS]| [Group::Minimap, Group::Dial].map(|g| places[g as usize].scale);
    // The upper groups grow only as long as the lower ones keep the size they
    // have at 100 %.
    let own = sizes(&phone.arrange(scale.min(1.), margin).0);
    while scale > 1. && sizes(&phone.arrange(scale, margin).0).iter().zip(own).any(|(s, own)| *s < own) {
        scale = (scale - 0.01).max(1.);
    }
    loop {
        let (places, clear) = phone.arrange(scale, margin);
        // A margin may not make the map and the dial much smaller.
        let small = margin.largest() > 0. && sizes(&places).iter().any(|s| *s < SMALL * scale.min(1.));
        if (clear && !small) || (margin.largest() == 0. && scale <= LEAST) {
            return places;
        }
        if margin.largest() == 0. {
            scale -= 0.02;
        } else {
            margin = margin.less();
        }
    }
}

/// Where a group's box stands on the screen, half screen heights.
fn on_screen(place: Place, group: Group, b: Box4, aspect: f32, side: f32) -> Box4 {
    let x = |v: f32| (v + side * group.side()) * place.scale + place.shift.x * aspect;
    let y = |v: f32| v * place.scale + place.shift.y;
    [x(b[0]), y(b[1]), x(b[2]), y(b[3])]
}

fn on_layout(b: &Button, aspect: f32) -> Box4 {
    [(b.x0 * 2. - 1.) * aspect, 1. - b.y1 * 2., (b.x1 * 2. - 1.) * aspect, 1. - b.y0 * 2.]
}

/// Two boxes less than half a [`GAP`] apart.
fn meet(b: &Box4, c: &Box4) -> bool {
    closer(b, c, GAP / 2. - 1e-4)
}

/// Two boxes less than `g` apart.
pub(crate) fn closer(b: &Box4, c: &Box4, g: f32) -> bool {
    b[0] < c[2] + g && c[0] < b[2] + g && b[1] < c[3] + g && c[1] < b[3] + g
}

/// The boxes of the groups at the top.
fn upper(shown: Shown) -> Vec<(Group, Box4)> {
    let lap = if shown.long_laps { LONG_LAP } else { LAP[2] };
    let (half, top) = (shown.middle.half(), shown.middle.top());
    let mut all = vec![
        (Group::Lap, [LAP[0], 0.710, lap, LAP[3]]),
        (Group::Lap, [LAP[0], LAP[1], LAP_TIMES, 0.710]),
        (Group::Position, [PLACE, 0.690, POSITION[2], POSITION[3]]),
        (Group::Position, [POSITION[0], POSITION[1], POSITION[2], 0.690]),
    ];
    match shown.middle {
        Middle::Race | Middle::TimeTrial => all.push((Group::Top, [-half, 0.696, half, top])),
        Middle::Touge => all.push((Group::Top, [-half, 0.350, half, top])),
        Middle::Drift => all.extend([(Group::Top, [-half, 0.350, half, top]), (Group::Top, [-0.6, HINT, 0.6, 0.322])]),
    }
    all
}

/// The boxes of what an event can show at once.
fn boxes(shown: Shown) -> Vec<(Group, Box4)> {
    let mut all = upper(shown);
    all.extend([(Group::Minimap, MINIMAP), (Group::Dial, DIAL)]);
    match shown.middle {
        Middle::Race | Middle::Touge => {}
        Middle::TimeTrial => all.push((Group::Countdown, [LAP[0], COUNTDOWN, LAP[2], 0.497])),
        Middle::Drift => all.push((Group::Bottom, BOTTOM)),
    }
    all
}

/// The free space between two boxes; negative where they overlap.
fn between(b: &Box4, c: &Box4) -> f32 {
    (c[0] - b[2]).max(b[0] - c[2]).max(c[1] - b[3]).max(b[1] - c[3])
}

/// The largest value from `low`, which holds, to `high` that `holds`.
fn largest(low: f32, high: f32, holds: impl Fn(f32) -> bool) -> f32 {
    if low >= high || holds(high) {
        return high;
    }
    let (mut low, mut over) = (low, high);
    for _ in 0..12 {
        let middle = (low + over) / 2.;
        if holds(middle) {
            low = middle;
        } else {
            over = middle;
        }
    }
    low
}

/// What is shown on which screen.
#[derive(Clone, Copy)]
struct Screen {
    shown: Shown,
    aspect: f32,
    side: f32,
    keep: Vec2,
}

impl Screen {
    /// `group` at `scale` with its visible edges at `margin`.
    fn place(&self, group: Group, scale: f32, margin: Edges) -> Place {
        let own = match group {
            Group::Lap | Group::Countdown => LAP,
            Group::Position => POSITION,
            Group::Minimap => MINIMAP,
            Group::Dial | Group::Damage => DIAL,
            Group::Top => [0., 0., 0., self.shown.middle.top()],
            Group::Bottom => BOTTOM,
            Group::Free => return Place::default(),
        };
        let (side, end) = (group.side(), group.end());
        // From the middle of the screen to the visible edges.
        let x = if side < 0. { -own[0] } else { own[2] } + self.side;
        let y = if end < 0. { -own[1] } else { own[3] };
        let out = |reach: f32, size: f32, margin: Option<f32>| (1. - scale) * reach + margin.map_or(0., |m| size - reach - m);
        Place { scale, shift: Vec2::new(side * out(x, self.aspect, margin.x) / self.aspect, end * out(y, 1., margin.y)) }
    }

    /// Every group in its corner, or in the middle of its edge.
    fn corners(&self, scale: f32, margin: Edges) -> [Place; GROUPS] {
        let mut out = [Place::default(); GROUPS];
        for group in [
            Group::Lap,
            Group::Countdown,
            Group::Position,
            Group::Minimap,
            Group::Dial,
            Group::Damage,
            Group::Top,
            Group::Bottom,
        ] {
            out[group as usize] = self.place(group, scale, margin);
        }
        out
    }

    /// The scale and the margins that leave [`GAP`] between the groups, or
    /// what the original leaves where that is less. The margins hold as far as
    /// the size up to 100 % fits, and the HUD grows over 100 % as far as there
    /// is room between them.
    fn fit(&self, layout: HudLayout) -> (f32, Edges) {
        let boxes = boxes(self.shown);
        let at = |places: &[Place; GROUPS]| -> Vec<Box4> {
            boxes.iter().map(|&(g, b)| on_screen(places[g as usize], g, b, self.aspect, self.side)).collect()
        };
        let original = at(&[Place::default(); GROUPS]);
        // The countdown's box hangs under the lap group and moves with it.
        let body = |i: usize| if boxes[i].0 == Group::Countdown { Group::Lap } else { boxes[i].0 };
        let clear = |scale: f32, margin: Edges| {
            let now = at(&self.corners(scale, margin));
            now.iter().enumerate().all(|(i, b)| {
                (i + 1..now.len()).filter(|&k| body(k) != body(i)).all(|k| {
                    between(b, &now[k]) > between(&original[i], &original[k]).min(GAP) - 1e-4
                })
            })
        };
        let (wanted, chosen) = (f32::from(layout.scale) / 100., Edges::of(layout, self.aspect, self.side, self.keep));
        let least = wanted.min(1.);
        let mut margin = chosen;
        if !clear(least, chosen) {
            // The one that is in the way gives way, or both.
            let ways = [|t| (1., t), |t| (t, 1.), |t| (t, t)] as [fn(f32) -> (f32, f32); 3];
            let less = |way: fn(f32) -> (f32, f32), t: f32| {
                let (x, y) = way(t);
                chosen.times(x, y)
            };
            let way = ways.into_iter().find(|w| clear(least, less(*w, 0.))).unwrap_or(ways[2]);
            margin = less(way, largest(0., 1., |t| clear(least, less(way, t))));
        }
        (largest(least, wanted, |scale| clear(scale, margin)), margin)
    }
}

/// The visible ring of the dial and of the minimap: its middle and its radius.
/// Measured in a 1280x720 picture.
const DIAL_RING: ([f32; 2], f32) = ([1.263, -0.596], 0.245);
const MAP_RING: ([f32; 2], f32) = ([-1.319, -0.672], 0.187);
/// The left end of the damage lights beside the dial's ring, in its radii.
const LIGHTS: f32 = 1.59;
/// Between two things that stand on the grid.
const APART: f32 = 0.06;

/// What is seen of the groups on the grid: the boxes of the dial and the
/// minimap reach further up, transparent.
fn seen(shown: Shown) -> Vec<(Group, Box4)> {
    let mut all = boxes(shown);
    for (group, b) in &mut all {
        match group {
            Group::Dial => b[3] = DIAL_RING.0[1] + DIAL_RING.1,
            Group::Minimap => b[3] = MAP_RING.0[1] + MAP_RING.1,
            _ => {}
        }
    }
    all
}

/// The standard arrangement of a phone's race HUD, on the grid of the touch
/// buttons (`touch_grid.rs`, docs/RACE_HUD.md section 6.10). The rings of map
/// and dial are as wide as a pedal and stand on the axes of its columns. No
/// place depends on the view, the gearbox or the kind of event.
impl Screen {
    /// `group` at `scale` with the point `own` of it at `at`.
    fn pin(&self, group: Group, scale: f32, own: [f32; 2], at: [f32; 2]) -> Place {
        let x = at[0] - (own[0] + self.side * group.side()) * scale;
        Place { scale, shift: Vec2::new(x / self.aspect, at[1] - own[1] * scale) }
    }

    fn at(&self, place: Place, group: Group, b: Box4) -> Box4 {
        on_screen(place, group, b, self.aspect, self.side)
    }

    /// `None` if something of it would stand on one of `buttons` or on another
    /// part, which the standard places of the buttons never cause.
    fn on_grid(&self, layout: HudLayout, stand: &Stand, buttons: &[Button]) -> Option<[Place; GROUPS]> {
        let buttons: Vec<Box4> = buttons.iter().map(|b| on_layout(b, self.aspect)).collect();
        let first = |share: f32| self.grid_at(layout, stand, &buttons, share);
        // Margins that would make the map, the dial or the texts much smaller,
        // or leave no room for something, give way.
        let plain = HudLayout { scale: layout.scale, ..Default::default() };
        let usual = self.grid_at(plain, stand, &buttons, 1.);
        let sizes = |p: &[Place; GROUPS]| [p[Group::Dial as usize].scale, p[Group::Lap as usize].scale];
        let large = |p: &[Place; GROUPS]| sizes(p).iter().zip(sizes(&usual)).all(|(s, usual)| *s >= 0.8 * usual);
        let places = [1., 0.75, 0.5, 0.25].into_iter().map(first).find(|p| large(p) && self.clear(p, &buttons)).unwrap_or_else(|| first(0.));
        self.clear(&places, &buttons).then_some(places)
    }

    fn clear(&self, places: &[Place; GROUPS], buttons: &[Box4]) -> bool {
        let mut all = seen(self.shown);
        all.push((Group::Damage, damage(self.aspect)));
        let all: Vec<_> = all.into_iter().map(|(g, b)| (g, self.at(places[g as usize], g, b))).collect();
        all.iter().enumerate().all(|(i, (g, b))| {
            // No part is damaged yet while the countdown runs.
            let both = |h: &Group| g != h && !matches!((g, h), (Group::Countdown, Group::Damage));
            !buttons.iter().any(|c| meet(b, c)) && !all[i + 1..].iter().any(|(h, c)| both(h) && between(b, c) < 0.)
        })
    }

    /// All places with `share` of what the player's margins ask for over the
    /// least that the screen needs.
    fn grid_at(&self, layout: HudLayout, stand: &Stand, buttons: &[Box4], share: f32) -> [Place; GROUPS] {
        let (aspect, keep) = (self.aspect, self.keep);
        let margin = |m: Margin, width: f32, keep: f32| match m {
            Margin::Original => touch_grid::MARGIN.max(keep),
            Margin::Percent(p) => keep + (f32::from(p) / 100. * width - keep).max(0.) * share,
        };
        let edge = Vec2::new(margin(layout.margin_x, 2. * aspect, keep.x), margin(layout.margin_y, 2., keep.y));
        // A ring's axis by its radius, from its side of the screen.
        let axis = |right: bool, radius: f32| {
            let pedal = if right { aspect - stand.right } else { aspect + stand.left };
            match layout.margin_x {
                Margin::Percent(_) => edge.x + radius,
                _ => pedal.max(keep.x + radius).max(GAP + radius),
            }
        };
        let radius = |size: f32| stand.width / 2. * size;
        // The texts have the room from the ring, or from the damage lights
        // beside it, to the small buttons.
        let room = aspect - touch_grid::MIDDLE - APART / 2.;
        let lap = |size: f32| axis(false, radius(size)) + radius(size) + APART;
        let names = |size: f32| axis(true, radius(size)) + LIGHTS * radius(size) + APART / 2.;
        let (wide, broad) = (LONG_LAP - LAP[0], POSITION[2] - POSITION[0]);
        let text = |size: f32| size.min((room - lap(size)) / wide).min((room - names(size)) / broad).max(LEAST);
        // The rings hang on the upper margin and stay clear of the pedals.
        let high = (1. - edge.y - stand.top - APART) / 2.;
        let wanted = f32::from(layout.scale) / 100.;
        let size = if wanted > 1. { largest(1., wanted, |s| text(s) >= s && high >= radius(s)) } else { wanted };
        let (text, ring) = (text(size), radius(size).min(high));
        let line = 1. - edge.y - ring;
        let (left, right) = (axis(false, ring), axis(true, ring));

        let mut out = [Place::default(); GROUPS];
        let mut put = |group: Group, scale: f32, own: [f32; 2], at: [f32; 2]| out[group as usize] = self.pin(group, scale, own, at);
        put(Group::Minimap, ring / MAP_RING.1, MAP_RING.0, [left - aspect, line]);
        put(Group::Dial, ring / DIAL_RING.1, DIAL_RING.0, [aspect - right, line]);
        let top = 1. - edge.y;
        put(Group::Lap, text, [LAP[0], LAP[3]], [lap(size) - aspect, top]);
        put(Group::Position, text, [POSITION[2], POSITION[3]], [aspect - names(size), top]);
        // In the middle of the lower row, but never on the bar under it.
        let meter = wanted.min((touch_grid::BETWEEN - GAP) / BOTTOM[2]);
        let half = (BOTTOM[3] - BOTTOM[1]) / 2. * meter;
        put(Group::Bottom, meter, [0., (BOTTOM[1] + BOTTOM[3]) / 2.], [0., stand.row.max(touch_grid::GROUND + half)]);
        let mut taken: Vec<Box4> = buttons.to_vec();
        for (g, b) in seen(self.shown).into_iter().filter(|(g, _)| matches!(g, Group::Lap | Group::Position | Group::Minimap | Group::Dial)) {
            taken.push(self.at(out[g as usize], g, b));
        }
        // The combo keeps its edge of the screen; it shrinks beside a button.
        let mut s = wanted;
        let combo = |s: f32| self.place(Group::Top, s, Edges { y: (keep.y > 0.).then_some(keep.y), ..Default::default() });
        let own: Vec<Box4> = seen(self.shown).into_iter().filter(|b| b.0 == Group::Top).map(|b| b.1).collect();
        while s > LEAST && own.iter().any(|b| taken.iter().any(|c| meet(&self.at(combo(s), Group::Top, *b), c))) {
            s -= 0.01;
        }
        out[Group::Top as usize] = combo(s);
        taken.extend(own.iter().map(|b| self.at(out[Group::Top as usize], Group::Top, *b)));
        taken.push(self.at(out[Group::Bottom as usize], Group::Bottom, BOTTOM));
        // The countdown under the lap, and the damage list under the dial on
        // its right edge. They give way to everything else.
        let fit = |group: Group, b: Box4, size: f32, own: [f32; 2], at: [f32; 2]| {
            let mut s = size;
            while s > LEAST && taken.iter().any(|c| meet(&self.at(self.pin(group, s, own, at), group, b), c)) {
                s -= 0.01;
            }
            self.pin(group, s, own, at)
        };
        let count = [LAP[0], COUNTDOWN, LAP[2], 0.497];
        let at = [lap(size) - aspect, top - (LAP[3] - count[3]) * text];
        out[Group::Countdown as usize] = fit(Group::Countdown, count, text, [count[0], count[3]], at);
        let list = damage(aspect);
        let at = [aspect - right + ring, line - ring - APART];
        out[Group::Damage as usize] = fit(Group::Damage, list, wanted, [list[2], list[3]], at);
        out
    }
}

/// The box of the damage list at 100 %.
fn damage(aspect: f32) -> Box4 {
    use crate::damage_hud::{BOTTOM, HEIGHT, RIGHT, WIDTH, WINDOW};
    let [right, bottom, width, height] = [RIGHT, BOTTOM, WIDTH, HEIGHT].map(|v| v * 2. / WINDOW);
    [aspect - right - width, bottom - 1., aspect - right, bottom - 1. + height]
}

/// The arrangement between touch buttons: the upper groups in their corners,
/// the minimap under the lap times and the dial under the names, both above
/// the buttons, the drift angle above the ones in the middle, the countdown
/// and the damage list beside the minimap.
struct Phone {
    screen: Screen,
    buttons: Vec<Box4>,
}

impl Phone {
    fn upper(&self, scale: f32, margin: Edges) -> Vec<Box4> {
        let at = self.screen.corners(scale, margin);
        upper(self.screen.shown).into_iter().map(|(g, b)| on_screen(at[g as usize], g, b, self.screen.aspect, self.screen.side)).collect()
    }

    /// No upper group on a button or on another one. (Long texts of the
    /// original meet on a narrow screen; a phone's HUD may be smaller.)
    fn upper_clear(&self, scale: f32, margin: Edges) -> bool {
        let groups = upper(self.screen.shown);
        let boxes = self.upper(scale, margin);
        boxes.iter().enumerate().all(|(i, b)| {
            let other = |&(k, c): &(usize, &Box4)| groups[k].0 != groups[i].0 && b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3];
            !self.buttons.iter().any(|c| meet(b, c)) && !boxes.iter().enumerate().any(|c| other(&c))
        })
    }

    /// All places, and whether every group found room.
    fn arrange(&self, scale: f32, margin: Edges) -> ([Place; GROUPS], bool) {
        let mut out = self.screen.corners(scale, margin);
        let upper = self.upper(scale, margin);
        let mut clear = self.upper_clear(scale, margin);
        let mut thumbs = self.buttons.clone();
        thumbs.extend(THUMBS.iter().map(|b| on_layout(b, self.screen.aspect)));
        let mut taken: Vec<Box4> = self.buttons.iter().chain(&upper).copied().collect();
        let mut map = [0.; 4];
        for (group, own, buttons) in
            [(Group::Minimap, MINIMAP, &thumbs), (Group::Dial, DIAL, &thumbs), (Group::Bottom, BOTTOM, &self.buttons)]
        {
            let (place, found) = self.over_buttons(group, own, scale, margin, &upper, buttons);
            out[group as usize] = place;
            clear &= found || (group == Group::Bottom && self.screen.shown.middle != Middle::Drift);
            let at = on_screen(place, group, own, self.screen.aspect, self.screen.side);
            if group == Group::Minimap {
                map = at;
            }
            if group != Group::Bottom || self.screen.shown.middle == Middle::Drift {
                taken.push(at);
            }
        }
        // The damage list is empty while the countdown runs.
        let countdown = [LAP[0], COUNTDOWN, LAP[2], 0.497];
        for (group, own) in [(Group::Countdown, countdown), (Group::Damage, damage(self.screen.aspect))] {
            let (place, found) = self.beside(group, own, scale, map[2] + GAP / 2., &upper, &taken);
            out[group as usize] = place;
            clear &= found || (group == Group::Countdown && self.screen.shown.middle != Middle::TimeTrial);
        }
        (out, clear)
    }

    /// The largest place, up to `scale`, of a lower group between the upper
    /// groups and the highest button under it. Buttons beside it do not count.
    fn over_buttons(&self, group: Group, own: Box4, scale: f32, margin: Edges, upper: &[Box4], buttons: &[Box4]) -> (Place, bool) {
        let mut s = scale;
        loop {
            // Grown from its own corner sideways, as without buttons.
            let place = self.screen.place(group, s, margin);
            let [left, corner, right, _] = on_screen(place, group, own, self.screen.aspect, self.screen.side);
            let (left, right) = (left - GAP / 2., right + GAP / 2.);
            let beside = |b: &&Box4| b[0] < right && b[2] > left;
            let top = upper.iter().filter(beside).fold(1f32, |y, b| y.min(b[1])) - GAP / 2.;
            let bottom = buttons
                .iter()
                .filter(beside)
                .map(|b| b[3] + GAP / 2.)
                // A button above the group's place is not under it.
                .filter(|&y| y < top)
                .fold(corner, f32::max);
            // Nor may one that reaches higher stand in it.
            let own_top = bottom + (own[3] - own[1]) * s;
            let at = [left + GAP / 2., bottom, right - GAP / 2., own_top];
            let found = own_top <= top && !buttons.iter().any(|b| meet(&at, b));
            if found || s <= LEAST {
                let shift = Vec2::new(place.shift.x, bottom - own[1] * s);
                return (Place { scale: s, shift }, found);
            }
            s = (s - 0.01).max(LEAST);
        }
    }

    /// The largest place, up to `scale`, right of `left` and directly under
    /// one of the upper groups.
    fn beside(&self, group: Group, own: Box4, scale: f32, left: f32, upper: &[Box4], taken: &[Box4]) -> (Place, bool) {
        let place = |s: f32, top: f32| Place {
            scale: s,
            shift: Vec2::new((left - (own[0] + group.side() * self.screen.side) * s) / self.screen.aspect, top - own[3] * s),
        };
        let mut s = scale;
        loop {
            let tops = upper.iter().map(|b| b[1] - GAP / 2.);
            let free = |p: &Place| {
                let b = on_screen(*p, group, own, self.screen.aspect, self.screen.side);
                b[1] >= -1. && b[2] <= self.screen.aspect && !taken.iter().any(|c| meet(&b, c))
            };
            // The highest one that is free.
            let found = tops.map(|top| place(s, top)).filter(free).max_by(|p, q| p.shift.y.total_cmp(&q.shift.y));
            match found {
                Some(p) => return (p, true),
                None if s <= LEAST => return (place(s, 1. - (1. - LAP[1]) * scale), false),
                None => s = (s - 0.01).max(LEAST),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(layout: HudLayout, shown: Shown, aspect: f32, side: f32, buttons: Option<&[Button]>) -> [Place; GROUPS] {
        places_within(layout, shown, aspect, side, buttons, Vec2::ZERO)
    }

    /// Buttons that the player arranged before the grid, which the groups
    /// give way to: at the places of then, one of them a little fainter.
    fn before(steering: crate::touch_controls::Steering, mirrored: bool) -> crate::touch_controls::Setup {
        let faint = ["tilt", "drag", "buttons", "stick"].map(|mode| format!("{mode}.gas:0:0:100:99")).join("/");
        let changes = crate::touch_layout::Changes::parse(&faint).unwrap();
        crate::touch_controls::Setup { mirrored, changes, ..steering.into() }
    }

    const ASPECTS: [f32; 6] = [5. / 4., 4. / 3., 16. / 10., 16. / 9., 20. / 9., 21. / 9.];

    /// The steps of a margin's row, and one it is on with `Original`.
    fn margins() -> impl Iterator<Item = Margin> + Clone {
        [Margin::Original].into_iter().chain(MARGIN.map(Margin::Percent))
    }

    fn all() -> impl Iterator<Item = HudLayout> {
        let scales = SCALE.step_by(usize::from(SCALE_STEP));
        scales.flat_map(|scale| {
            margins().flat_map(move |margin_x| margins().map(move |margin_y| HudLayout { scale, margin_x, margin_y }))
        })
    }

    /// Row 843: the corner speed light stands on nothing and nowhere outside
    /// the screen, without and with touch buttons.
    #[test]
    fn the_corner_light_stands_on_nothing() {
        use crate::corner_light::{LAMP, lamp_box};
        use crate::touch_controls::{Mobile, Steering};
        let layouts = || {
            [50, 75, 100, 125, 150].into_iter().flat_map(|scale| {
                [Margin::Original, Margin::Percent(0), Margin::Percent(3), Margin::Percent(20)]
                    .map(|m| HudLayout { scale, margin_x: m, margin_y: m })
            })
        };
        // All faults together: one run of the test tells them.
        let faults = std::cell::RefCell::new(Vec::new());
        let sound = |ok: bool, fault: String| {
            if !ok {
                faults.borrow_mut().push(fault);
            }
        };
        let check = |p: &[Place; GROUPS], shown: Shown, aspect: f32, buttons: Option<&[Button]>, keep: Vec2, what: &str| {
            let side = side_shift(aspect);
            let taken = Taken::new(p, shown, aspect, side, buttons, keep);
            // With no margin a box ends exactly at the screen's edge.
            let inside = |b: &Box4| b[0] >= -aspect - 1e-4 && b[1] >= -1.0001 && b[2] <= aspect + 1e-4 && b[3] <= 1.0001;
            let lamp = lamp_box(&Places(*p), &taken, aspect);
            if let Some(heat) = taken.near_dial_box(crate::heat_hud::SIZE) {
                sound(!meet(&lamp, &heat), format!("lamp {lamp:.3?} on the heat display {what}"));
            }
            sound(inside(&lamp), format!("lamp {lamp:?} outside {what}"));
            for (group, b) in boxes(shown).into_iter().filter(|b| b.0 != Group::Minimap) {
                let on = on_screen(p[group as usize], group, b, aspect, side);
                sound(!meet(&lamp, &on), format!("lamp {lamp:.3?} on {group:?} {what}"));
            }
            for b in buttons.unwrap_or_default() {
                sound(!meet(&lamp, &on_layout(b, aspect)), format!("lamp {lamp:.3?} on a button {what}"));
            }
        };
        for (middle, aspect) in EVENTS.into_iter().flat_map(|m| ASPECTS.map(|a| (m, a))) {
            let shown = Shown { middle, long_laps: false };
            for layout in layouts() {
                let p = places(layout, shown, aspect, side_shift(aspect), None);
                check(&p, shown, aspect, None, Vec2::ZERO, &format!("{layout:?} {middle:?} {aspect}"));
            }
        }
        // As drawn for the owner at 16:9.
        let still = Places::default();
        assert_eq!(still.point(Group::Minimap, LAMP.0, 16. / 9.).0, Vec2::from(LAMP.0));
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        for steering in [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick] {
            for (mirrored, aspect) in [false, true].into_iter().flat_map(|m| ASPECTS.map(|a| (m, a))) {
                let mobile = Mobile::new(crate::touch_controls::Setup { mirrored, ..steering.into() });
                let buttons = mobile.buttons(aspect);
                for (middle, layout) in EVENTS.into_iter().flat_map(|m| layouts().map(move |l| (m, l))) {
                    let (shown, side) = (Shown { middle, long_laps: false }, side_shift(aspect));
                    let screen = Screen { shown, aspect, side, keep: Vec2::ZERO };
                    let stand = mobile.stand();
                    let grid = stand.and_then(|s| screen.on_grid(layout, &s, &mobile.pictures(aspect, true)));
                    let p = grid.unwrap_or_else(|| places_within(layout, shown, aspect, side, Some(&buttons), Vec2::ZERO));
                    let what = format!("{steering:?} mirrored={mirrored} {layout:?} {middle:?} {aspect}");
                    check(&p, shown, aspect, Some(&buttons), Vec2::ZERO, &what);
                }
            }
        }
        let faults = faults.into_inner();
        assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(40)].join("\n"));
    }

    /// Row 843: a car driven once round the player moves its arrow along one
    /// unbroken line, on nothing and never off the screen: every event, size,
    /// margin and screen, with the line of keys of a low and of a high window,
    /// with the heat display, without and with touch buttons.
    #[test]
    fn a_rival_arrow_goes_round_everything_without_a_jump() {
        use crate::{rival_arrows::Path, touch_controls::{Mobile, Steering}};
        let layouts = || {
            [50, 75, 100, 125, 150].into_iter().flat_map(|scale| {
                [Margin::Original, Margin::Percent(0), Margin::Percent(3), Margin::Percent(20)]
                    .map(|m| HudLayout { scale, margin_x: m, margin_y: m })
            })
        };
        let faults = std::sync::Mutex::new(Vec::new());
        let closed = std::sync::atomic::AtomicUsize::new(0);
        // The widest step for a degree, the least size, and where.
        let worst = std::sync::Mutex::new([(0f32, String::new()), (0f32, String::new())]);
        let check = |p: &[Place; GROUPS], shown: Shown, aspect: f32, layout: HudLayout, buttons: Option<&[Button]>, keep: Vec2, what: &str| {
            let taken = Taken::new(p, shown, aspect, side_shift(aspect), buttons, keep);
            let heat = taken.near_dial_box(crate::heat_hud::SIZE);
            // 560 pixels wide and two or three lines high, in windows 720 and
            // 1080 pixels high; under the upper edge with touch buttons.
            let strips = [[-0.78, -0.98, 0.78, -0.79], [-0.52, -0.99, 0.52, -0.87]];
            let strips = if buttons.is_some() { [[-0.78, 0.5, 0.78, 0.7]; 2] } else { strips };
            for (k, (strip, heat)) in [(strips[0], None), (strips[1], heat)].into_iter().enumerate() {
                let all: Vec<Box4> = taken.boxes.iter().copied().chain([strip]).chain(heat).collect();
                let path = Path::new(layout, &all, aspect, keep);
                let fault = |text: String| faults.lock().unwrap().push(format!("{text} {k} {what}"));
                // A HUD larger than the original's can close every way on a
                // narrow screen, and so can the widest margins at 4:3 with the
                // tall groups of a drift event; the line is unbroken there too.
                let squeezed = aspect < 1.5 && layout.margin_x == Margin::Percent(20) && shown.middle == Middle::Drift;
                let large = layout.scale > 100 || squeezed;
                // There a corner may brush a box between two points of the
                // line, by less than two pixels of a screen 1080 high.
                let brush = if squeezed { -0.003 } else { 0. };
                if !path.clear {
                    closed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if !large || buttons.is_some() && !squeezed {
                        fault("no line".into());
                    }
                }
                let places: Vec<f32> = (0..=1248).map(|i| path.along(24. + i as f32 / 4.)).collect();
                for (i, at) in places.iter().enumerate() {
                    let b = path.box_at(*at, 1.);
                    let inside = b[0] >= keep.x - aspect - 1e-3 && b[1] >= keep.y - 1.001 && b[2] <= aspect - keep.x + 1e-3 && b[3] <= 1.001 - keep.y;
                    if !inside {
                        fault(format!("{b:.3?} off the screen at {}", 24. + i as f32 / 4.));
                    }
                    let on = |c: &&Box4| if large { closer(&b, c, brush) } else { meet(&b, c) };
                    if let Some(c) = all.iter().filter(|_| path.clear).find(on) {
                        fault(format!("{b:.3?} on {c:.3?} at {}", 24. + i as f32 / 4.));
                    }
                }
                let step = places.windows(2).map(|w| path.at(w[0]).0.distance(path.at(w[1]).0) * 4.).fold(0., f32::max);
                let small = 1. - path.unit / (0.0045 * f32::from(layout.scale) / 100.);
                let mut worst = worst.lock().unwrap();
                for (now, worst) in [step, small].into_iter().zip(worst.iter_mut()) {
                    if now > worst.0 {
                        *worst = (now, format!("{k} {what}"));
                    }
                }
                if step > 0.16 {
                    fault(format!("{step:.3} a degree"));
                }
            }
        };
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let ways = [None, Some(Steering::Tilt(tilt)), Some(Steering::Drag), Some(Steering::Buttons), Some(Steering::Stick)];
        std::thread::scope(|scope| {
            for (way, aspect) in ways.into_iter().flat_map(|w| ASPECTS.map(|a| (w, a))) {
                let check = &check;
                scope.spawn(move || {
                    for mirrored in if way.is_some() { vec![false, true] } else { vec![false] } {
                        let mobile = way.map(|steering| Mobile::new(crate::touch_controls::Setup { mirrored, ..steering.into() }));
                        let buttons = mobile.as_ref().map(|m| m.buttons(aspect));
                        for (middle, layout) in EVENTS.into_iter().flat_map(|m| layouts().map(move |l| (m, l))) {
                            let (shown, side) = (Shown { middle, long_laps: false }, side_shift(aspect));
                            let screen = Screen { shown, aspect, side, keep: Vec2::ZERO };
                            let grid = mobile.as_ref().and_then(|m| screen.on_grid(layout, &m.stand()?, &m.pictures(aspect, true)));
                            let p = grid.unwrap_or_else(|| places(layout, shown, aspect, side, buttons.as_deref()));
                            let what = format!("{way:?} mirrored={mirrored} {layout:?} {middle:?} {aspect}");
                            check(&p, shown, aspect, layout, buttons.as_deref(), Vec2::ZERO, &what);
                        }
                    }
                });
            }
        });
        let faults = faults.into_inner().unwrap();
        println!("widest step and smallest size: {:?}; no clear line: {closed:?}", worst.into_inner().unwrap());
        assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(40)].join("\n"));
    }

    const EVENTS: [Middle; 4] = [Middle::Race, Middle::TimeTrial, Middle::Touge, Middle::Drift];

    fn placed(places: &[Place; GROUPS], group: Group, b: Box4, aspect: f32) -> Box4 {
        on_screen(places[group as usize], group, b, aspect, side_shift(aspect))
    }

    #[test]
    fn the_default_moves_nothing() {
        for (aspect, middle) in ASPECTS.into_iter().flat_map(|a| EVENTS.map(|m| (a, m))) {
            for long_laps in [false, true] {
                let shown = Shown { middle, long_laps };
                assert_eq!(places(HudLayout::default(), shown, aspect, side_shift(aspect), None), [Place::default(); GROUPS]);
            }
        }
    }

    /// The distance of each group's visible edges from its edges of the
    /// screen, across and along; `None` for a group in the middle.
    fn distances(layout: HudLayout, shown: Shown, aspect: f32) -> Vec<(Group, Option<f32>, f32)> {
        let p = places(layout, shown, aspect, side_shift(aspect), None);
        let mut out: Vec<(Group, Option<f32>, f32)> = Vec::new();
        for (g, b) in boxes(shown) {
            let b = placed(&p, g, b, aspect);
            let x = match g.side() {
                s if s < 0. => Some(b[0] + aspect),
                s if s > 0. => Some(aspect - b[2]),
                _ => None,
            };
            let y = if g.end() < 0. { b[1] + 1. } else { 1. - b[3] };
            match out.iter_mut().find(|o| o.0 == g) {
                Some(o) => (o.1, o.2) = (o.1.map(|v| v.min(x.unwrap())), o.2.min(y)),
                None => out.push((g, x, y)),
            }
        }
        // The countdown's box hangs under the lap group.
        out.retain(|o| o.0 != Group::Countdown);
        out
    }

    #[test]
    fn a_margin_is_the_distance_of_every_visible_edge() {
        let shapes = || ASPECTS.into_iter().flat_map(|a| EVENTS.map(|m| (a, Shown { middle: m, long_laps: false })));
        for (aspect, shown) in shapes() {
            for (scale, percent) in [50, 100, 150].into_iter().flat_map(|s| [(s, 0), (s, 3)]) {
                let margin = Margin::Percent(percent);
                let layout = HudLayout { scale, margin_x: margin, margin_y: margin };
                let part = f32::from(percent) / 100.;
                for (g, x, y) in distances(layout, shown, aspect) {
                    assert!(x.is_none_or(|x| (x - part * 2. * aspect).abs() < 1e-4), "{g:?} {x:?} {layout:?} {shown:?} {aspect}");
                    assert!((y - part * 2.).abs() < 1e-4, "{g:?} {y} {layout:?} {shown:?} {aspect}");
                }
            }
            // The original's distances hold at every size, on both axes alone.
            let own = distances(HudLayout::default(), shown, aspect);
            for scale in [50, 100, 150] {
                let sides = distances(HudLayout { scale, margin_y: Margin::Percent(0), ..Default::default() }, shown, aspect);
                let ends = distances(HudLayout { scale, margin_x: Margin::Percent(0), ..Default::default() }, shown, aspect);
                for ((own, a), b) in own.iter().zip(sides).zip(ends) {
                    assert!(own.1.is_none_or(|x| (x - a.1.unwrap()).abs() < 1e-4) && a.2.abs() < 1e-4, "{own:?} {a:?}");
                    assert!(b.1.is_none_or(|x| x.abs() < 1e-4) && (own.2 - b.2).abs() < 1e-4, "{own:?} {b:?}");
                }
            }
        }
        // The owner's example leaves the sides exactly where they are.
        let layout = HudLayout { margin_y: Margin::Percent(0), ..Default::default() };
        for p in places(layout, Shown::default(), 16. / 9., 0., None) {
            assert_eq!((p.scale, p.shift.x), (1., 0.));
        }
    }

    #[test]
    fn original_stands_between_the_numbers_around_it() {
        for (original, measured) in [(Margin::SIDE, 7.7), (Margin::END, 8.7)] {
            let row: Vec<Margin> = (0..=Margin::LAST).map(|s| Margin::at_step(s, original)).collect();
            for (step, margin) in row.iter().enumerate() {
                assert_eq!(usize::from(margin.step(original)), step);
                assert_eq!(Margin::parse(&margin.text()), Some(*margin));
            }
            let at = row.iter().position(|m| *m == Margin::Original).unwrap();
            let (Margin::Percent(before), Margin::Percent(after)) = (row[at - 1], row[at + 1]) else { panic!() };
            assert!(f32::from(before) < measured && measured < f32::from(after));
            assert_eq!((row[0], row[row.len() - 1]), (Margin::Percent(0), Margin::Percent(20)));
        }
        assert_eq!(Margin::Original.label(Margin::SIDE), "Original (8%)");
        // The label's numbers are those of the groups, on every screen.
        for aspect in ASPECTS {
            for (g, x, y) in distances(HudLayout::default(), Shown::default(), aspect).into_iter().filter(|o| o.1.is_some()) {
                let (x, y) = (x.unwrap() / (2. * aspect) * 100., y / 2. * 100.);
                println!("{aspect:.2} {g:?} {x:.1} % {y:.1} %");
                assert!((7.0..=8.5).contains(&x) && (7.9..=9.3).contains(&y), "{g:?} {x} {y} {aspect}");
            }
        }
        assert_eq!([Margin::parse("21"), Margin::parse("-1"), Margin::parse("near")], [None; 3]);
        assert_eq!(Margin::parse("4 %"), Some(Margin::Percent(4)));
    }

    #[test]
    fn no_value_leaves_the_screen_or_covers_another_group() {
        for (aspect, middle, long_laps) in
            ASPECTS.into_iter().flat_map(|a| EVENTS.into_iter().flat_map(move |m| [(a, m, false), (a, m, true)]))
        {
            let shown = Shown { middle, long_laps };
            let boxes = boxes(shown);
            // Two long texts may touch in the original too, at 5:4.
            let still = [Place::default(); GROUPS];
            let original: Vec<_> = boxes.iter().map(|&(g, b)| placed(&still, g, b, aspect)).collect();
            let apart = |b: &Box4, c: &Box4| b[2] < c[0] || c[2] < b[0] || b[3] < c[1] || c[3] < b[1];
            for layout in all() {
                let p = places(layout, shown, aspect, side_shift(aspect), None);
                let now: Vec<_> = boxes.iter().map(|&(g, b)| (g, placed(&p, g, b, aspect))).collect();
                for (i, (g, b)) in now.iter().enumerate() {
                    let inside = b[0] >= -aspect - 1e-4 && b[2] <= aspect + 1e-4 && b[1] >= -1.0001 && b[3] <= 1.0001;
                    let inside = inside || original[i].iter().zip(b).all(|(o, b)| (o - b).abs() < 1e-3);
                    assert!(inside, "{g:?} {b:?} {layout:?} {shown:?} {aspect}");
                    for (k, (h, c)) in now.iter().enumerate().skip(i + 1).filter(|(_, (h, _))| h != g) {
                        assert!(apart(b, c) || !apart(&original[i], &original[k]), "{g:?} {b:?} covers {h:?} {c:?} with {layout:?} {shown:?} at {aspect}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_wide_screen_gives_the_whole_scale_and_a_narrow_one_what_fits() {
        let scale = |scale, middle, aspect| {
            let layout = HudLayout { scale, ..HudLayout::default() };
            let shown = Shown { middle, long_laps: false };
            places(layout, shown, aspect, side_shift(aspect), None)[Group::Dial as usize].scale
        };
        for wanted in [50, 70, 85, 130, 150] {
            for aspect in [16. / 9., 20. / 9., 21. / 9.] {
                assert_eq!(scale(wanted, Middle::Race, aspect), f32::from(wanted) / 100.);
            }
        }
        for middle in EVENTS {
            assert_eq!(scale(50, middle, 1.25), 0.5);
            let (wide, narrow) = (scale(150, middle, 16. / 9.), scale(150, middle, 1.25));
            let edge = HudLayout { scale: 150, margin_x: Margin::Percent(0), margin_y: Margin::Percent(0) };
            let edge = |aspect| places(edge, Shown { middle, long_laps: false }, aspect, side_shift(aspect), None)[0].scale.max(
                places(edge, Shown { middle, long_laps: false }, aspect, side_shift(aspect), None)[Group::Dial as usize].scale);
            println!("at 0 %: {:.3} {:.3}", edge(16. / 9.), edge(1.25));
            println!("150 % gives {wide:.3} at 16:9 and {narrow:.3} at 5:4 in {middle:?}");
            assert!((1.25..=1.5).contains(&wide) && (1.0..1.25).contains(&narrow));
        }
    }

    /// Owner, 24 December 2026: nothing may overlap on a phone. Every way to
    /// steer, both hands and gearboxes, all events, sizes and margins.
    #[test]
    fn no_touch_button_and_no_group_lies_on_another() {
        use crate::touch_controls::{Mobile, Steering};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let modes = [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick];
        let hands = [(false, false), (false, true), (true, false), (true, true)];
        let own = Margin::Original;
        let [none, some, much, most] = [0, 5, 15, 20].map(Margin::Percent);
        let sizes = || {
            let margins = [(own, own), (none, none), (own, none), (none, own), (some, some), (most, own), (none, much), (most, most)];
            SCALE.step_by(10).flat_map(move |scale| margins.map(|m| (scale, m)))
        };
        for (steering, (mirrored, manual)) in modes.into_iter().flat_map(|s| hands.map(|h| (s, h))) {
            let mut mobile = Mobile::new(before(steering, mirrored));
            mobile.manual = manual;
            for aspect in [4. / 3., 16. / 9., 19.5 / 9., 20. / 9.] {
                let buttons = mobile.buttons(aspect);
                let pictures: Vec<_> = buttons.iter().map(|b| on_layout(b, aspect)).collect();
                let mut least = [f32::MAX; GROUPS];
                for (middle, long_laps) in EVENTS.into_iter().flat_map(|m| [(m, false), (m, true)]) {
                    let shown = Shown { middle, long_laps };
                    for (scale, (margin_x, margin_y)) in sizes() {
                        let layout = HudLayout { scale, margin_x, margin_y };
                        let p = places(layout, shown, aspect, side_shift(aspect), Some(&buttons));
                        let mut now: Vec<_> = boxes(shown).iter().map(|&(g, b)| (g, placed(&p, g, b, aspect))).collect();
                        // No part is damaged yet while the countdown runs.
                        let list = (Group::Damage, placed(&p, Group::Damage, damage(aspect), aspect));
                        for (i, (g, b)) in now.iter().chain([&list]).enumerate() {
                            let what = || format!("{g:?} {b:.3?} {layout:?} {shown:?} {steering:?} mirrored={mirrored} manual={manual} {aspect}");
                            assert!(b[0] >= -aspect - 1e-4 && b[2] <= aspect + 1e-4 && b[1] >= -1.0001 && b[3] <= 1.001, "off the screen: {}", what());
                            if let Some(c) = pictures.iter().find(|c| meet(b, c)) {
                                panic!("on the button {c:.3?}: {}", what());
                            }
                            for (h, c) in now.iter().skip(i + 1).filter(|(h, _)| h != g) {
                                let far = b[2] <= c[0] || c[2] <= b[0] || b[3] <= c[1] || c[3] <= b[1];
                                assert!(far, "on {h:?} {c:.3?}: {}", what());
                            }
                        }
                        now.retain(|(g, _)| *g != Group::Countdown);
                        for (h, c) in &now {
                            let b = list.1;
                            let far = b[2] <= c[0] || c[2] <= b[0] || b[3] <= c[1] || c[3] <= b[1];
                            assert!(far, "list {b:.3?} on {h:?} {c:.3?} {layout:?} {shown:?} {steering:?} {mirrored} {manual} {aspect}");
                        }
                        if scale == 100 {
                            for (g, least) in least.iter_mut().enumerate() {
                                *least = least.min(p[g].scale);
                            }
                        }
                    }
                }
                println!("{aspect:.2} mirrored={mirrored} manual={manual} least at 100 % {least:.2?} {steering:?}");
                assert!(least[Group::Dial as usize] >= 0.5 && least[Group::Minimap as usize] >= 0.55, "{least:?}");
            }
        }
    }

    /// The heat display (docs/HEAT_MODEL.md) finds room at every size and
    /// margin, on every screen, with and without touch buttons.
    #[test]
    fn the_heat_display_stands_on_nothing() {
        use crate::touch_controls::{Mobile, Setup, Steering};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let phones: Vec<Mobile> = [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick]
            .into_iter()
            .flat_map(|s| [(false, false), (false, true), (true, false), (true, true)].map(|h| (s, h)))
            .map(|(steering, (mirrored, manual))| {
                let mut mobile = Mobile::new(Setup { mirrored, ..steering.into() });
                mobile.manual = manual;
                mobile
            })
            .collect();
        let size = crate::heat_hud::SIZE;
        for middle in [Middle::Race, Middle::TimeTrial, Middle::Touge, Middle::Drift] {
            let shown = Shown { middle, long_laps: true };
            for aspect in ASPECTS {
                let side = side_shift(aspect);
                for (k, mobile) in [None].into_iter().chain(phones.iter().map(Some)).enumerate() {
                    if mobile.is_some() && aspect < 1.3 {
                        continue;
                    }
                    let buttons = mobile.map(|m| m.buttons(aspect));
                    let (mut least, mut at_100) = (f32::MAX, 0.);
                    let every = if k == 0 { 3 } else { 97 };
                    for layout in all().step_by(every).chain([HudLayout::default()]) {
                        let what = || format!("{middle:?} {layout:?} {aspect} phone {k}");
                        let p = places(layout, shown, aspect, side, buttons.as_deref());
                        let taken = Taken::new(&p, shown, aspect, side, buttons.as_deref(), Vec2::ZERO);
                        let (scale, at) = taken.near_dial(size).unwrap_or_else(|| panic!("no room: {}", what()));
                        let (right, low) = (aspect * (1. - 2. * at.x), 2. * at.y - 1.);
                        let b = [right - size.x * scale, low, right, low + size.y * scale];
                        assert!(b[0] >= -aspect && b[1] >= -1. && b[2] <= aspect && b[3] <= 1., "{b:?} {}", what());
                        for c in taken.boxes.iter().chain(&taken.thumbs) {
                            assert!(b[2] <= c[0] || c[2] <= b[0] || b[3] <= c[1] || c[3] <= b[1], "{b:?} on {c:?} {}", what());
                        }
                        (least, at_100) = (least.min(scale), scale);
                    }
                    if k < 2 {
                        println!("{middle:?} {aspect:.2} phone {k}: scale at least {least:.2}, by default {at_100:.2}");
                    }
                    assert!(k > 0 || at_100 == places(HudLayout::default(), shown, aspect, side, None)[Group::Dial as usize].scale);
                }
            }
        }
    }

    /// Owner, 28 December 2026: the drift meter in every view. In the chase and
    /// cockpit views it finds a place beside the middle of the screen, on no
    /// other group, at every size and margin. (With touch buttons it stands
    /// between two of them.)
    #[test]
    fn the_drift_meter_finds_room_beside_the_middle() {
        for (long_laps, aspect) in [false, true].into_iter().flat_map(|l| ASPECTS.map(|a| (l, a))) {
            let (shown, side) = (Shown { middle: Middle::Drift, long_laps }, side_shift(aspect));
            let mut least = f32::MAX;
            for layout in all().chain([HudLayout::default()]) {
                let what = || format!("{layout:?} {aspect} long {long_laps}");
                let p = places(layout, shown, aspect, side, None);
                let place = meter_aside(&p, shown, aspect, side, Vec2::ZERO).unwrap_or_else(|| panic!("no room: {}", what()));
                let b = on_screen(place, Group::Bottom, BOTTOM, aspect, side);
                assert!(b[0] >= -aspect - 1e-4 && b[1] >= -1.0001 && b[2] <= -CENTRE + 1e-4 && b[3] <= 1.0001, "{b:?} {}", what());
                for c in boxes(shown).into_iter().filter(|o| o.0 != Group::Bottom).map(|(g, o)| on_screen(p[g as usize], g, o, aspect, side)) {
                    assert!(b[2] <= c[0] || c[2] <= b[0] || b[3] <= c[1] || c[3] <= b[1], "{b:?} on {c:?} {}", what());
                }
                let share = place.scale / p[Group::Minimap as usize].scale;
                least = least.min(share);
                assert!(layout != HudLayout::default() || aspect < 1.7 || share == 1., "{share} {}", what());
            }
            println!("{aspect:.2}: least {least:.2} of the map's scale");
        }
        // At 16:9 it stands on the map's lower edge, right beside it.
        let still = [Place::default(); GROUPS];
        let shown = Shown { middle: Middle::Drift, long_laps: false };
        let b = on_screen(meter_aside(&still, shown, 16. / 9., 0., Vec2::ZERO).unwrap(), Group::Bottom, BOTTOM, 16. / 9., 0.);
        assert!((b[0] - MINIMAP[2] - 2. * GAP).abs() < 1e-4 && (b[1] - MINIMAP[1]).abs() < 1e-4, "{b:?}");
    }

    /// Row 647: neither the HUD nor a button lies under the camera or in a
    /// rounded corner, on either side, at every margin; nothing overlaps.
    #[test]
    fn nothing_lies_under_a_cutout_or_in_a_rounded_corner() {
        use crate::{safe_area::SafeArea, touch_controls::{Mobile, Steering}};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let modes = [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick];
        let holes = ["0,0.45,0.045,0.55", "0.955,0.45,1,0.55", "0,0.3,0.035,0.7", "0,0.02,0.05,0.14"];
        for (steering, hole) in modes.into_iter().flat_map(|s| holes.map(|h| (s, h))) {
            let safe = SafeArea::parse(&format!("{hole}|0.12,0.12,0.12,0.12")).unwrap();
            for (mirrored, aspect) in [false, true].into_iter().flat_map(|m| [19.5 / 9., 20. / 9.].map(|a| (m, a))) {
                let mut mobile = Mobile::new(before(steering, mirrored));
                mobile.manual = true;
                mobile.keep_clear(&safe, aspect);
                let buttons = mobile.buttons(aspect);
                let keep = safe.keep(aspect);
                let what = format!("{steering:?} {hole} mirrored={mirrored} {aspect}");
                assert!(buttons.iter().all(|b| safe.shows(b, aspect)), "{buttons:.3?} {what}");
                let pictures: Vec<_> = buttons.iter().map(|b| on_layout(b, aspect)).collect();
                for margin in [Margin::Original, Margin::Percent(0), Margin::Percent(2), Margin::Percent(20)] {
                    for (middle, scale) in EVENTS.into_iter().flat_map(|m| [50, 100, 150].map(|s| (m, s))) {
                        let shown = Shown { middle, long_laps: true };
                        let layout = HudLayout { scale, margin_x: margin, margin_y: margin };
                        let p = places_within(layout, shown, aspect, side_shift(aspect), Some(&buttons), keep);
                        for (g, b) in boxes(shown) {
                            // The combo's title stands at the edge, in the middle.
                            if g == Group::Top {
                                continue;
                            }
                            let b = placed(&p, g, b, aspect);
                            assert!(b[0] >= keep.x - aspect - 1e-4 && b[2] <= aspect - keep.x + 1e-4, "{g:?} {b:.3?} {margin:?} {scale} {what}");
                            assert!(b[1] >= keep.y - 1.0001 && b[3] <= 1.0001 - keep.y, "{g:?} {b:.3?} {margin:?} {scale} {what}");
                            assert!(!pictures.iter().any(|c| meet(&b, c)), "{g:?} on a button {margin:?} {scale} {what}");
                        }
                    }
                }
            }
        }
    }

    /// The FPS counter finds a free place in the upper half on every screen,
    /// with and without touch buttons (row "The FPS counter ...").
    #[test]
    fn the_fps_counter_stands_on_nothing() {
        use crate::touch_controls::{Mobile, Steering};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let modes = [Some(Steering::Tilt(tilt)), Some(Steering::Drag), Some(Steering::Buttons), Some(Steering::Stick), None];
        for (steering, mirrored, grid) in modes.into_iter().flat_map(|s| [(s, false, false), (s, true, false), (s, false, true), (s, true, true)]) {
            if grid && steering.is_none() {
                continue;
            }
            for aspect in [4. / 3., 16. / 9., 19.5 / 9., 20. / 9.] {
                let mobile = steering.map(|s| {
                    let mut mobile = Mobile::new(if grid { crate::touch_controls::Setup { mirrored, ..s.into() } } else { before(s, mirrored) });
                    mobile.keep_clear(&Default::default(), aspect);
                    mobile
                });
                let stand = mobile.as_ref().and_then(|m| m.stand());
                let every = mobile.as_ref().map(|m| m.pictures(aspect, true));
                let buttons = mobile.map(|m| m.buttons(aspect));
                for (middle, scale) in EVENTS.into_iter().flat_map(|m| [50, 100, 150].map(|s| (m, s))) {
                    let shown = Shown { middle, long_laps: true };
                    let layout = HudLayout { scale, ..Default::default() };
                    let side = side_shift(aspect);
                    let screen = Screen { shown, aspect, side, keep: Vec2::ZERO };
                    let on_grid = stand.zip(every.as_deref()).map(|(stand, every)| screen.on_grid(layout, &stand, every).unwrap_or_else(|| panic!("{steering:?} {mirrored} {aspect} {shown:?} {scale}")));
                    let p = on_grid.unwrap_or_else(|| places(layout, shown, aspect, side, buttons.as_deref()));
                    let taken = Taken::new(&p, shown, aspect, side, buttons.as_deref(), Vec2::ZERO);
                    let what = format!("{steering:?} mirrored={mirrored} grid={grid} {aspect} {shown:?} {scale}");
                    let (font, at) = crate::fps_counter::place(&taken, 720.).unwrap_or_else(|| panic!("no place: {what}"));
                    let size = crate::fps_counter::size(font, 720.);
                    let (right, top) = (aspect * (1. - 2. * at.x), 1. - 2. * at.y);
                    let own = [right - size.x, top - size.y, right, top];
                    assert!(own[0] >= -aspect && own[2] <= aspect && own[1] >= 0. && own[3] <= 1., "{own:?} {what}");
                    assert!(!taken.boxes.iter().any(|b| meet(&own, b)), "{own:?} {what}");
                    if scale == 100 && !mirrored {
                        println!("{aspect:.2} grid={grid} {middle:?} font={font} right={:.3} top={:.3} {steering:?}", at.x, at.y);
                    }
                }
            }
        }
    }

    #[test]
    fn the_damage_list_keeps_its_place_or_gives_way_to_the_dial() {
        let size = Vec2::new(1920., 1080.);
        let at = |layout| Places(places(layout, Shown::default(), 16. / 9., 0., None)).beside_dial(18., 200., crate::damage_hud::WIDTH, size);
        assert_eq!(at(HudLayout::default()), Vec2::new(18., 200.));
        let small = at(HudLayout { scale: 50, ..Default::default() });
        // The dial stands 88 pixels over the edge.
        assert!((small - Vec2::new(18., 88. + 56.)).abs().max_element() < 0.5, "{small}");
        let edge = at(HudLayout { margin_x: Margin::Percent(0), ..Default::default() });
        let dial = (DIAL[2] - DIAL[0]) * 540.;
        assert!((edge - Vec2::new(dial + GAP * 540., 200.)).abs().max_element() < 0.5, "{edge}");
    }

    /// The groups' nodes exist in the original scene, and its boxes, at the
    /// end of the slide-in, lie inside the ones the limits are made of.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_scene_fits_the_boxes() {
        use grid_formats::osd;
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = grid_formats::game_fs::read(root.join("Osd/dial2.pssg")).unwrap();
        let scene = osd::read_scene(&grid_formats::pssg::read_tree(&bytes).unwrap()).unwrap();
        let camera = scene.camera.as_ref().unwrap();
        let eye = Mat4::from_cols_array(&camera.world).inverse();
        let half = (camera.fov_degrees.to_radians() / 2.).tan();
        let world = |mut i: usize| {
            let mut m = Mat4::from_cols_array(&scene.nodes[i].local);
            while let Some(p) = scene.nodes[i].parent {
                m = Mat4::from_cols_array(&scene.nodes[p].local) * m;
                i = p;
            }
            m
        };
        let node = |id: &str| scene.nodes.iter().position(|n| n.id == id).unwrap_or_else(|| panic!("no {id}"));
        let under = |mut i: usize, root: usize| loop {
            if i == root {
                break true;
            }
            match scene.nodes[i].parent {
                Some(p) => i = p,
                None => break false,
            }
        };
        let seen = |id: &str| {
            let root = node(id);
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for (i, n) in scene.nodes.iter().enumerate() {
                let Some(r) = n.render.as_ref().filter(|_| under(i, root)) else {
                    continue;
                };
                let m = eye * world(i);
                for p in &r.mesh.positions {
                    let v = m.transform_point3((*p).into());
                    let (x, y) = (v.x / (-v.z * half), v.y / (-v.z * half));
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            }
            b
        };
        for id in [
            "object/lap_time=lap_time",
            "object/points_main=points",
            "object/messagebox=counter",
            "object/position_main=position",
            "object/minimap_main=minimap",
            "object/dial_main=dial",
            "anim_top",
            "object/drift_message=drift_message",
            "anim_bottom",
        ] {
            assert!(Group::of(id).is_some());
            node(id);
        }
        // The edges towards the screen's edge are not compared: the meshes
        // are larger there than what is seen of them.
        // How far a group slides in, layout units.
        let slide = |side: &str, target: &str| {
            let owner = format!("implementation_osd/osd_{side}={side}");
            let a = scene.animations.iter().find(|a| a.owner() == owner).unwrap();
            let on = a.ranges.iter().find(|r| r.name == "on").unwrap();
            let c = a.channels.iter().find(|c| c.target == target).unwrap();
            (c.components[0].sample(on.end) - c.components[0].sample(on.start)) / HALF_HEIGHT
        };
        let inside = |name: &str, seen: Box4, by: f32, own: Box4, edges: [bool; 4]| {
            let b = [seen[0] + by, seen[1], seen[2] + by, seen[3]];
            println!("{name} {b:.3?} in {own:?}");
            for k in 0..4 {
                let over = if k < 2 { own[k] - b[k] } else { b[k] - own[k] };
                assert!(!edges[k] || over < 0.005, "{name} edge {k}: {b:?} outside {own:?}");
            }
        };
        let id = "object/dial_main=dial";
        inside(id, seen(id), slide("right", id), DIAL, [true, false, false, true]);
        // The saved texts beside the names, the lap title and the message
        // are long placeholders; the yellow flag flies in from the left.
        let id = "object/position_main=position";
        inside(id, seen(id), slide("right", id), POSITION, [false, true, false, false]);
        let id = "object/lap_time=lap_time";
        inside(id, seen("race_group"), slide("left", id), LAP, [false, true, false, false]);
        let id = "object/minimap_main=minimap";
        inside(id, seen(id), slide("left", id), MINIMAP, [false, false, true, true]);
    }

    /// Every way to steer, both hands, every event, size, margin, screen and
    /// camera hole: the whole race screen stands on the grid, nothing on
    /// anything else, all on the screen and clear of the hole.
    #[test]
    fn everything_stands_on_the_grid_and_nothing_on_anything_else() {
        use crate::{safe_area::SafeArea, touch_controls::{Mobile, Setup, Steering}};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let modes = [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick];
        let holes = ["", "0,0.45,0.045,0.55", "0.955,0.45,1,0.55", "0,0.3,0.035,0.7", "0,0.02,0.05,0.14"];
        let own = Margin::Original;
        let [none, some, most] = [0, 5, 20].map(Margin::Percent);
        for aspect in [4. / 3., 16. / 10., 16. / 9., 2., 19.5 / 9., 20. / 9., 21. / 9.] {
            let mut least = [f32::MAX; GROUPS];
            for hole in holes {
                let safe = if hole.is_empty() { SafeArea::default() } else { SafeArea::parse(&format!("{hole}|0.12,0.12,0.12,0.12")).unwrap() };
                let keep = safe.keep(aspect);
                // The rings, the row and the small buttons of the first way to steer.
                let mut first = None;
                for (steering, mirrored) in modes.into_iter().flat_map(|s| [(s, false), (s, true)]) {
                    let mut mobile = Mobile::new(Setup { mirrored, ..steering.into() });
                    mobile.keep_clear(&safe, aspect);
                    let (stand, buttons) = (mobile.stand().unwrap(), mobile.pictures(aspect, true));
                    let what = format!("{steering:?} mirrored={mirrored} {aspect:.2} {hole}");
                    assert!(buttons.iter().all(|b| safe.shows(b, aspect)), "{buttons:.3?} {what}");
                    for middle in EVENTS {
                        for (scale, (margin_x, margin_y)) in [50, 100, 150]
                            .into_iter()
                            .flat_map(|s| [(own, own), (none, none), (some, some), (most, own), (own, most), (most, most)].map(|m| (s, m)))
                        {
                            let screen = Screen { shown: Shown { middle, long_laps: true }, aspect, side: side_shift(aspect), keep };
                            let layout = HudLayout { scale, margin_x, margin_y };
                            let what = format!("{layout:?} {middle:?} {what}");
                            let Some(p) = screen.on_grid(layout, &stand, &buttons) else {
                                let p = screen.grid_at(layout, &stand, &[], 0.);
                                let all: Vec<_> = seen(screen.shown).into_iter().map(|(g, b)| (g, screen.at(p[g as usize], g, b))).collect();
                                panic!("{what}: {all:.3?} {:.3?}", buttons.iter().map(|b| on_layout(b, aspect)).collect::<Vec<_>>());
                            };
                            for (g, b) in seen(screen.shown) {
                                let b = screen.at(p[g as usize], g, b);
                                let top = if g == Group::Top { 1. } else { 1. - keep.y };
                                assert!(b[0] >= keep.x - aspect - 1e-3 && b[2] <= aspect - keep.x + 1e-3, "{g:?} {b:.3?} {what}");
                                assert!(b[1] >= -1.0001 && b[3] <= top + 1e-3, "{g:?} {b:.3?} {what}");
                            }
                            if scale == 100 && hole.is_empty() && margin_x == own && margin_y == own {
                                least.iter_mut().zip(&p).for_each(|(least, p)| *least = least.min(p.scale));
                            }
                            // One place for every way to steer and both hands.
                            if scale == 100 && margin_x == own && margin_y == own && hole.is_empty() {
                                let rings = [Group::Minimap, Group::Dial, Group::Lap, Group::Position, Group::Bottom].map(|g| p[g as usize]);
                                let first = first.get_or_insert(rings);
                                for (a, b) in rings.iter().zip(first.iter()) {
                                    assert!((a.scale - b.scale).abs() < 1e-4 && a.shift.distance(b.shift) < 1e-4, "{a:?} {b:?} {what}");
                                }
                            }
                        }
                    }
                }
            }
            println!("grid {aspect:.2} at 100 %: {}", GROUPS_SEEN.map(|g| format!("{g:?} {:.2}", least[g as usize])).join(" "));
        }
    }

    const GROUPS_SEEN: [Group; 8] = [
        Group::Minimap,
        Group::Dial,
        Group::Lap,
        Group::Position,
        Group::Bottom,
        Group::Top,
        Group::Countdown,
        Group::Damage,
    ];
}
