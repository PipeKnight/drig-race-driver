//! The player's race HUD size and margins (`[osd] hud_scale`, `hud_margin_x`,
//! `hud_margin_y`), and the phone's arrangement around the touch buttons
//! (docs/RACE_HUD.md section 6.9). AUTHORED: the original has neither.
//!
//! Every group of the OSD scene is scaled and moved on the screen, after the
//! projection (`osd.wgsl`), so its text stays as sharp as at 100 %. A corner
//! group keeps its corner, the middle groups the middle of their edge. At
//! 100 % and no margin every [`Place`] is the identity.
//!
//! Lengths here are half screen heights: the screen runs from -1 to 1 upwards
//! and from -aspect to aspect to the right.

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
pub const MARGIN: std::ops::RangeInclusive<u8> = 0..=15;

/// What the player chose.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudLayout {
    /// Percent of the original size.
    pub scale: u8,
    /// Extra distance from the sides, percent of the screen width.
    pub margin_x: u8,
    /// Extra distance from the top and bottom, percent of the height.
    pub margin_y: u8,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self { scale: 100, margin_x: 0, margin_y: 0 }
    }
}

/// A box: left, bottom, right, top.
type Box4 = [f32; 4];

// The groups' widest extent at 16:9, from the scene's saved boxes and the end
// of their slide-in [D bounds]; `the_scene_fits_the_boxes` reads them again.
// The saved texts are long placeholders, so the inner edges of the lap and
// the position group are those of the widest real texts.
const LAP: Box4 = [-1.519, 0.501, -0.700, 0.843];
const POSITION: Box4 = [0.605, 0.457, 1.513, 0.843];
const MINIMAP: Box4 = [-1.504, -0.858, -1.125, -0.354];
const DIAL: Box4 = [0.874, -0.880, 1.523, -0.234];
const BOTTOM: Box4 = [-0.185, -0.849, 0.185, -0.479];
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
}

/// What the last places are for; the `f32` is the screen's aspect.
type Arranged = (HudLayout, Shown, f32, Option<Vec<Button>>);

/// Sets [`Places`] for the options, the window and the touch buttons.
pub fn arrange(
    view: Res<crate::race_hud::HudView>,
    osd: Option<Res<crate::osd_scene::Osd>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    mut now: ResMut<Places>,
    mut last: Local<Option<Arranged>>,
) {
    let Some(aspect) = osd.and_then(|osd| osd.aspect()) else {
        return;
    };
    let buttons = mobile.filter(|m| !m.pad).map(|m| m.buttons(aspect));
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
    let wanted = Some((view.layout, shown, aspect, buttons));
    if *last == wanted {
        return;
    }
    *last = wanted;
    let buttons = last.as_ref().and_then(|l| l.3.as_deref());
    now.0 = places(view.layout, shown, aspect, side_shift(aspect), buttons);
    println!("osd_layout {:?} aspect={aspect:.3} dial={:?}", view.layout, now.0[Group::Dial as usize]);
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
/// `None` without them.
pub fn places(layout: HudLayout, shown: Shown, aspect: f32, side: f32, buttons: Option<&[Button]>) -> [Place; GROUPS] {
    let (mut scale, mut margin) = fit(layout, shown, aspect, side);
    let Some(buttons) = buttons else {
        return corners(scale, margin, aspect);
    };
    let phone = Phone { shown, aspect, side, buttons: buttons.iter().map(|b| on_layout(b, aspect)).collect() };
    while scale > LEAST && !phone.upper_clear(scale, margin) {
        scale -= 0.01;
    }
    let sizes = |places: &[Place; GROUPS]| [Group::Minimap, Group::Dial].map(|g| places[g as usize].scale);
    // The upper groups grow only as long as the lower ones keep the size they
    // have at 100 %.
    let own = sizes(&phone.arrange(scale.min(1.), margin).0);
    while scale > 1. && sizes(&phone.arrange(scale, margin).0).iter().zip(own).any(|(s, own)| *s < own) {
        scale = (scale - 0.01).max(1.);
    }
    // Without room for all, first the margins give way, then the size.
    loop {
        let (places, clear) = phone.arrange(scale, margin);
        // A margin may not make the map and the dial much smaller.
        let small = margin != Vec2::ZERO && sizes(&places).iter().any(|s| *s < SMALL * scale.min(1.));
        if (clear && !small) || (margin == Vec2::ZERO && scale <= LEAST) {
            return places;
        }
        if margin == Vec2::ZERO {
            scale -= 0.02;
        } else {
            margin = if margin.max_element() < 0.02 { Vec2::ZERO } else { margin * 0.7 };
        }
    }
}

/// Every group in its corner, or in the middle of its edge.
fn corners(scale: f32, margin: Vec2, aspect: f32) -> [Place; GROUPS] {
    let mut out = [Place::default(); GROUPS];
    if scale == 1. && margin == Vec2::ZERO {
        return out;
    }
    let corner = |x: f32, y: f32| Place {
        scale,
        shift: Vec2::new(x, y) * (1. - scale) - Vec2::new(x, y) * margin / Vec2::new(aspect, 1.),
    };
    for (group, x, y) in [
        (Group::Lap, -1., 1.),
        (Group::Countdown, -1., 1.),
        (Group::Position, 1., 1.),
        (Group::Minimap, -1., -1.),
        (Group::Dial, 1., -1.),
        (Group::Damage, 1., -1.),
        (Group::Top, 0., 1.),
        (Group::Bottom, 0., -1.),
    ] {
        out[group as usize] = corner(x, y);
    }
    out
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
    let g = GAP / 2. - 1e-4;
    b[0] < c[2] + g && c[0] < b[2] + g && b[1] < c[3] + g && c[1] < b[3] + g
}

/// The boxes of the groups at the top.
fn upper(shown: Shown) -> Vec<(Group, Box4)> {
    let lap = if shown.long_laps { LONG_LAP } else { LAP[2] };
    let half = shown.middle.half();
    let mut all = vec![
        (Group::Lap, [LAP[0], 0.710, lap, LAP[3]]),
        (Group::Lap, [LAP[0], LAP[1], LAP_TIMES, 0.710]),
        (Group::Position, [PLACE, 0.690, POSITION[2], POSITION[3]]),
        (Group::Position, [POSITION[0], POSITION[1], POSITION[2], 0.690]),
    ];
    match shown.middle {
        Middle::Race | Middle::TimeTrial => all.push((Group::Top, [-half, 0.696, half, 0.735])),
        Middle::Touge => all.push((Group::Top, [-half, 0.350, half, 1.])),
        Middle::Drift => all.extend([(Group::Top, [-half, 0.350, half, 1.]), (Group::Top, [-0.6, HINT, 0.6, 0.322])]),
    }
    all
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
    shown: Shown,
    aspect: f32,
    side: f32,
    buttons: Vec<Box4>,
}

impl Phone {
    fn upper(&self, scale: f32, margin: Vec2) -> Vec<Box4> {
        let at = corners(scale, margin, self.aspect);
        upper(self.shown).into_iter().map(|(g, b)| on_screen(at[g as usize], g, b, self.aspect, self.side)).collect()
    }

    /// No upper group on a button or on another one. (Long texts of the
    /// original meet on a narrow screen; a phone's HUD may be smaller.)
    fn upper_clear(&self, scale: f32, margin: Vec2) -> bool {
        let groups = upper(self.shown);
        let boxes = self.upper(scale, margin);
        boxes.iter().enumerate().all(|(i, b)| {
            let other = |&(k, c): &(usize, &Box4)| groups[k].0 != groups[i].0 && b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3];
            !self.buttons.iter().any(|c| meet(b, c)) && !boxes.iter().enumerate().any(|c| other(&c))
        })
    }

    /// All places, and whether every group found room.
    fn arrange(&self, scale: f32, margin: Vec2) -> ([Place; GROUPS], bool) {
        let mut out = corners(scale, margin, self.aspect);
        let upper = self.upper(scale, margin);
        let mut clear = self.upper_clear(scale, margin);
        let mut thumbs = self.buttons.clone();
        thumbs.extend(THUMBS.iter().map(|b| on_layout(b, self.aspect)));
        let mut taken: Vec<Box4> = self.buttons.iter().chain(&upper).copied().collect();
        let mut map = [0.; 4];
        for (group, own, buttons) in
            [(Group::Minimap, MINIMAP, &thumbs), (Group::Dial, DIAL, &thumbs), (Group::Bottom, BOTTOM, &self.buttons)]
        {
            let (place, found) = self.over_buttons(group, own, scale, margin, &upper, buttons);
            out[group as usize] = place;
            clear &= found || (group == Group::Bottom && self.shown.middle != Middle::Drift);
            let at = on_screen(place, group, own, self.aspect, self.side);
            if group == Group::Minimap {
                map = at;
            }
            if group != Group::Bottom || self.shown.middle == Middle::Drift {
                taken.push(at);
            }
        }
        // The damage list is empty while the countdown runs.
        let countdown = [LAP[0], COUNTDOWN, LAP[2], 0.497];
        for (group, own) in [(Group::Countdown, countdown), (Group::Damage, damage(self.aspect))] {
            let (place, found) = self.beside(group, own, scale, map[2] + GAP / 2., &upper, &taken);
            out[group as usize] = place;
            clear &= found || (group == Group::Countdown && self.shown.middle != Middle::TimeTrial);
        }
        (out, clear)
    }

    /// The largest place, up to `scale`, of a lower group between the upper
    /// groups and the highest button under it. Buttons beside it do not count.
    fn over_buttons(&self, group: Group, own: Box4, scale: f32, margin: Vec2, upper: &[Box4], buttons: &[Box4]) -> (Place, bool) {
        let x = group.side();
        let mut s = scale;
        loop {
            // Grown from its own corner sideways, as without buttons.
            let across = |v: f32| x * self.aspect + (v + x * self.side - x * self.aspect) * s - x * margin.x;
            let (left, right) = (across(own[0]) - GAP / 2., across(own[2]) + GAP / 2.);
            let beside = |b: &&Box4| b[0] < right && b[2] > left;
            let top = upper.iter().filter(beside).fold(1f32, |y, b| y.min(b[1])) - GAP / 2.;
            let corner = -1. + (own[1] + 1.) * s + margin.y;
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
                let shift = Vec2::new(x * (1. - s) - x * margin.x / self.aspect, bottom - own[1] * s);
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
            shift: Vec2::new((left - (own[0] + group.side() * self.side) * s) / self.aspect, top - own[3] * s),
        };
        let mut s = scale;
        loop {
            let tops = upper.iter().map(|b| b[1] - GAP / 2.);
            let free = |p: &Place| {
                let b = on_screen(*p, group, own, self.aspect, self.side);
                b[1] >= -1. && b[2] <= self.aspect && !taken.iter().any(|c| meet(&b, c))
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

/// The scale and the margins (half screen heights) that leave [`GAP`] between
/// the groups: a narrow screen has less room beside, a large HUD less room
/// between top and bottom. The scale has priority over the margins.
fn fit(layout: HudLayout, shown: Shown, aspect: f32, side: f32) -> (f32, Vec2) {
    if layout == HudLayout::default() {
        return (1., Vec2::ZERO);
    }
    let from_side = |x: f32| aspect - side - x;
    // Across, twice the half screen: what stands at the same height.
    let lap = from_side(-if shown.long_laps { LONG_LAP } else { LAP[2] });
    let (times, place, names) = (from_side(-LAP_TIMES), from_side(PLACE), from_side(POSITION[0]));
    let half = shown.middle.half();
    let beside = match shown.middle {
        Middle::Race | Middle::TimeTrial => lap.max(place),
        Middle::Touge | Middle::Drift => lap.max(names),
    };
    let dial = from_side(DIAL[0]);
    let mut across = (lap + place).max(times + names).max(2. * (beside + half)).max(dial + from_side(-MINIMAP[2]));
    // Along, the whole height: a corner over the other.
    let up = |upper: f32, lower: f32| 2. - upper + lower;
    let mut along = up(LAP[1], MINIMAP[3]).max(up(POSITION[1], DIAL[3]));
    match shown.middle {
        Middle::Race | Middle::Touge => {}
        Middle::TimeTrial => along = along.max(up(COUNTDOWN, MINIMAP[3])),
        Middle::Drift => {
            across = across.max(2. * (dial + BOTTOM[2]));
            along = along.max(up(HINT, DIAL[3]));
        }
    }
    let wanted = f32::from(layout.scale) / 100.;
    // Never below the original's own size for want of room.
    let most = ((2. * aspect - GAP) / across).min((2. - GAP) / along).max(1.);
    let scale = wanted.min(most);
    let margin = |percent: u8, size: f32, used: f32| {
        (f32::from(percent) / 100. * size).min(((size - GAP - used * scale) / 2.).max(0.))
    };
    (
        scale,
        Vec2::new(margin(layout.margin_x, 2. * aspect, across), margin(layout.margin_y, 2., along)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const ASPECTS: [f32; 6] = [5. / 4., 4. / 3., 16. / 10., 16. / 9., 20. / 9., 21. / 9.];

    fn all() -> impl Iterator<Item = HudLayout> {
        let scales = SCALE.step_by(usize::from(SCALE_STEP));
        scales.flat_map(|scale| {
            MARGIN.flat_map(move |margin_x| MARGIN.map(move |margin_y| HudLayout { scale, margin_x, margin_y }))
        })
    }

    const EVENTS: [Middle; 4] = [Middle::Race, Middle::TimeTrial, Middle::Touge, Middle::Drift];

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

    fn placed(places: &[Place; GROUPS], group: Group, b: Box4, aspect: f32) -> Box4 {
        on_screen(places[group as usize], group, b, aspect, side_shift(aspect))
    }

    #[test]
    fn the_default_moves_nothing() {
        for aspect in ASPECTS {
            assert_eq!(places(HudLayout::default(), Shown::default(), aspect, side_shift(aspect), None), [Place::default(); GROUPS]);
        }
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
                    let inside = b[0] >= -aspect && b[2] <= aspect && b[1] >= -1. && b[3] <= 1.;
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
            println!("150 % gives {wide:.3} at 16:9 and {narrow:.3} at 5:4 in {middle:?}");
            assert!((1.25..=1.5).contains(&wide) && (1.0..1.25).contains(&narrow));
        }
    }

    #[test]
    fn a_margin_moves_every_corner_inwards_by_its_share_of_the_screen() {
        let layout = HudLayout { scale: 80, margin_x: 5, margin_y: 4 };
        let aspect = 16. / 9.;
        let (with, without) = (
            places(layout, Shown::default(), aspect, 0., None),
            places(HudLayout { margin_x: 0, margin_y: 0, ..layout }, Shown::default(), aspect, 0., None),
        );
        for (group, by) in [
            (Group::Lap, Vec2::new(0.1, -0.08)),
            (Group::Position, Vec2::new(-0.1, -0.08)),
            (Group::Minimap, Vec2::new(0.1, 0.08)),
            (Group::Dial, Vec2::new(-0.1, 0.08)),
            (Group::Top, Vec2::new(0., -0.08)),
            (Group::Bottom, Vec2::new(0., 0.08)),
        ] {
            let moved = with[group as usize].shift - without[group as usize].shift;
            assert!((moved - by).abs().max_element() < 1e-5, "{group:?} {moved}");
        }
    }

    /// Owner, 24 December 2026: nothing may overlap on a phone. Every way to
    /// steer, both hands and gearboxes, all events, sizes and margins.
    #[test]
    fn no_touch_button_and_no_group_lies_on_another() {
        use crate::touch_controls::{Mobile, Setup, Steering};
        let tilt = crate::tilt::Settings { max_angle: 30., neutral: None, smoothing: 0.05 };
        let modes = [Steering::Tilt(tilt), Steering::Drag, Steering::Buttons, Steering::Stick];
        let hands = [(false, false), (false, true), (true, false), (true, true)];
        let sizes = || SCALE.step_by(10).flat_map(|scale| [(0, 0), (5, 5), (15, 0), (0, 15), (15, 15)].map(|m| (scale, m)));
        for (steering, (mirrored, manual)) in modes.into_iter().flat_map(|s| hands.map(|h| (s, h))) {
            let mut mobile = Mobile::new(Setup { mirrored, ..steering.into() });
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
                            assert!(b[0] >= -aspect && b[2] <= aspect && b[1] >= -1. && b[3] <= 1.001, "off the screen: {}", what());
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

    #[test]
    fn a_panel_beside_the_dial_keeps_its_place_and_moves_with_the_corner() {
        let size = Vec2::new(1920., 1080.);
        let at = |layout| Places(places(layout, Shown::default(), 16. / 9., 0., None)).corner_distances(Group::Dial, 18., 200., size);
        assert!((at(HudLayout::default()) - Vec2::new(18., 200.)).abs().max_element() < 1e-3);
        let moved = at(HudLayout { scale: 50, margin_x: 10, margin_y: 5 });
        assert!((moved - Vec2::new(9. + 192., 100. + 54.)).abs().max_element() < 1e-2, "{moved}");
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
        inside(id, seen(id), slide("right", id), DIAL, [true; 4]);
        // The saved texts beside the names, the lap title and the message
        // are long placeholders; the yellow flag flies in from the left.
        let id = "object/position_main=position";
        inside(id, seen(id), slide("right", id), POSITION, [false, true, true, true]);
        let id = "object/lap_time=lap_time";
        inside(id, seen("race_group"), slide("left", id), LAP, [true, true, false, true]);
        let id = "object/minimap_main=minimap";
        inside(id, seen(id), slide("left", id), MINIMAP, [false, true, true, true]);
    }
}
