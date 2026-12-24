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
    /// Lap counter, times, drift points and the message box under them.
    Lap,
    /// Position and names.
    Position,
    Minimap,
    Dial,
    /// Drift combo, penalties, wrong way, hints.
    Top,
    /// Drift angle.
    Bottom,
}

pub const GROUPS: usize = 7;

impl Group {
    /// The group a scene node starts (its subtree belongs to it).
    pub fn of(node: &str) -> Option<Self> {
        Some(match node {
            "object/lap_time=lap_time" | "object/points_main=points" | "object/messagebox=counter" => Self::Lap,
            "object/position_main=position" => Self::Position,
            "object/minimap_main=minimap" => Self::Minimap,
            "object/dial_main=dial" => Self::Dial,
            "anim_top" | "object/drift_message=drift_message" => Self::Top,
            "anim_bottom" => Self::Bottom,
            _ => return None,
        })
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

/// Sets [`Places`] for the options, the window and the touch buttons.
pub fn arrange(
    view: Res<crate::race_hud::HudView>,
    osd: Option<Res<crate::osd_scene::Osd>>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    mut now: ResMut<Places>,
) {
    let Some(aspect) = osd.and_then(|osd| osd.aspect()) else {
        return;
    };
    let buttons = mobile.filter(|m| !m.pad).map(|_| BUTTONS);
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
    let next = Places(places(view.layout, shown, aspect, side_shift(aspect), buttons.as_ref().map(|b| &b[..])));
    if now.set_if_neq(next) {
        println!("osd_layout {:?} aspect={aspect:.3} dial={:?}", view.layout, next.0[Group::Dial as usize]);
    }
}

/// The pedals of the standard phone layouts.
const BUTTONS: [Button; 2] = [[0., 0.54, 0.2, 1.], [0.8, 0.54, 1., 1.]];

/// A button on the screen: left, top, right, bottom as fractions of the
/// window, downwards.
pub type Button = [f32; 4];

/// The places of all groups (indexed by `Group as usize`) for a screen of
/// `aspect`; `side` is its [`side_shift`]. `buttons` are the touch controls,
/// `None` without them.
pub fn places(layout: HudLayout, shown: Shown, aspect: f32, side: f32, buttons: Option<&[Button]>) -> [Place; GROUPS] {
    let mut out = [Place::default(); GROUPS];
    let (mut scale, margin) = fit(layout, shown, aspect, side);
    // The lower corners belong to the player's thumbs: the minimap stands
    // under the lap times, the dial under the names, both above the buttons
    // and no larger than that leaves room for.
    let above = |scale: f32, buttons: &[Button]| {
        [(MINIMAP, LAP[1], -1.), (DIAL, POSITION[1], 1.)].map(|(own, above, x)| {
            let top = below(above, scale, margin.y) - GAP / 2.;
            over_buttons(own, x, top, scale, margin, aspect, side, buttons)
        })
    };
    if let Some(buttons) = buttons {
        // The upper groups grow only as long as the lower ones keep the size
        // they have at 100 %.
        let own = above(scale.min(1.), buttons);
        while scale > 1. && above(scale, buttons).iter().zip(&own).any(|(p, own)| p.scale < own.scale) {
            scale = (scale - 0.01).max(1.);
        }
    }
    if scale != 1. || margin != Vec2::ZERO {
        let corner = |x: f32, y: f32| Place {
            scale,
            shift: Vec2::new(x, y) * (1. - scale) - Vec2::new(x, y) * margin / Vec2::new(aspect, 1.),
        };
        out[Group::Lap as usize] = corner(-1., 1.);
        out[Group::Position as usize] = corner(1., 1.);
        out[Group::Minimap as usize] = corner(-1., -1.);
        out[Group::Dial as usize] = corner(1., -1.);
        out[Group::Top as usize] = corner(0., 1.);
        out[Group::Bottom as usize] = corner(0., -1.);
    }
    if let Some(buttons) = buttons {
        let [map, dial] = above(scale, buttons);
        out[Group::Minimap as usize] = map;
        out[Group::Dial as usize] = dial;
    }
    out
}

/// The largest place, up to `scale`, of a side group (`x`: -1 left, 1 right)
/// between `top` and the highest button under it. Buttons beside the group
/// do not count.
#[allow(clippy::too_many_arguments)]
fn over_buttons(own: Box4, x: f32, top: f32, scale: f32, margin: Vec2, aspect: f32, side: f32, buttons: &[Button]) -> Place {
    const LEAST: f32 = 0.3;
    let mut s = scale;
    loop {
        // Grown from its own corner sideways, as without buttons.
        let across = |v: f32| x * aspect + (v + x * side - x * aspect) * s - x * margin.x;
        let (left, right) = (across(own[0]), across(own[2]));
        let corner = -1. + (own[1] + 1.) * s + margin.y;
        let bottom = buttons
            .iter()
            .filter(|b| (b[0] * 2. - 1.) * aspect < right && (b[2] * 2. - 1.) * aspect > left)
            .map(|b| 1. - 2. * b[1] + GAP / 2.)
            // A button above the group's place is not under it.
            .filter(|&y| y < top)
            .fold(corner, f32::max);
        if bottom + (own[3] - own[1]) * s <= top || s <= LEAST {
            return Place { scale: s, shift: Vec2::new(x * (1. - s) - x * margin.x / aspect, bottom - own[1] * s) };
        }
        s = (s - 0.01).max(LEAST);
    }
}

/// Where the point `y` of a top group stands after scale and margin.
fn below(y: f32, scale: f32, margin: f32) -> f32 {
    1. - (1. - y) * scale - margin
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

    /// Where a group's box stands on the screen, half screen heights.
    fn on_screen(places: &[Place; GROUPS], group: Group, b: Box4, aspect: f32) -> Box4 {
        let p = places[group as usize];
        let side = side_shift(aspect)
            * match group {
                Group::Lap | Group::Minimap => -1.,
                Group::Position | Group::Dial => 1.,
                _ => 0.,
            };
        let x = |v: f32| (v + side) * p.scale + p.shift.x * aspect;
        let y = |v: f32| v * p.scale + p.shift.y;
        [x(b[0]), y(b[1]), x(b[2]), y(b[3])]
    }

    const EVENTS: [Middle; 4] = [Middle::Race, Middle::TimeTrial, Middle::Touge, Middle::Drift];

    /// The boxes of what an event can show at once.
    fn boxes(shown: Shown) -> Vec<(Group, Box4)> {
        let lap = if shown.long_laps { LONG_LAP } else { LAP[2] };
        let mut all = vec![
            (Group::Lap, [LAP[0], 0.710, lap, LAP[3]]),
            (Group::Lap, [LAP[0], LAP[1], LAP_TIMES, 0.710]),
            (Group::Position, [PLACE, 0.690, POSITION[2], POSITION[3]]),
            (Group::Position, [POSITION[0], POSITION[1], POSITION[2], 0.690]),
            (Group::Minimap, MINIMAP),
            (Group::Dial, DIAL),
        ];
        let half = shown.middle.half();
        match shown.middle {
            Middle::Race => all.push((Group::Top, [-half, 0.696, half, 0.735])),
            Middle::TimeTrial => all.extend([
                (Group::Top, [-half, 0.696, half, 0.735]),
                (Group::Lap, [LAP[0], COUNTDOWN, LAP[2], 0.497]),
            ]),
            Middle::Touge => all.push((Group::Top, [-half, 0.350, half, 1.])),
            Middle::Drift => all.extend([
                (Group::Top, [-half, 0.350, half, 1.]),
                (Group::Top, [-0.6, HINT, 0.6, 0.322]),
                (Group::Bottom, BOTTOM),
            ]),
        }
        all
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
            let original: Vec<_> = boxes.iter().map(|&(g, b)| on_screen(&still, g, b, aspect)).collect();
            let apart = |b: &Box4, c: &Box4| b[2] < c[0] || c[2] < b[0] || b[3] < c[1] || c[3] < b[1];
            for layout in all() {
                let p = places(layout, shown, aspect, side_shift(aspect), None);
                let now: Vec<_> = boxes.iter().map(|&(g, b)| (g, on_screen(&p, g, b, aspect))).collect();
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

    /// The pedals of a phone layout, the gear button beside the dial and the
    /// strip at the top middle.
    const PHONE: [Button; 5] = [
        [0.02, 0.56, 0.20, 0.95],
        [0.80, 0.54, 0.98, 0.95],
        [0.71, 0.28, 0.79, 0.46],
        [0.21, 0.28, 0.29, 0.46],
        [0.42, 0.02, 0.58, 0.10],
    ];

    #[test]
    fn the_phone_keeps_map_and_dial_between_the_upper_groups_and_the_buttons() {
        for aspect in [16. / 9., 2., 20. / 9., 21. / 9.] {
            for layout in all().filter(|l| l.margin_x <= 3 && l.margin_y <= 5) {
                let p = places(layout, Shown::default(), aspect, side_shift(aspect), Some(&PHONE));
                let map = on_screen(&p, Group::Minimap, MINIMAP, aspect);
                let dial = on_screen(&p, Group::Dial, DIAL, aspect);
                let lap = on_screen(&p, Group::Lap, LAP, aspect);
                let names = on_screen(&p, Group::Position, POSITION, aspect);
                assert!(map[3] < lap[1] && dial[3] < names[1], "{layout:?}");
                assert!(map[1] > 1. - 2. * 0.56 && dial[1] > 1. - 2. * 0.54, "{layout:?} {map:?} {dial:?}");
                if layout.scale >= 100 && (layout.margin_x, layout.margin_y) == (0, 0) {
                    assert!(p[Group::Minimap as usize].scale > 0.9 && p[Group::Dial as usize].scale > 0.7, "{layout:?} {p:?}");
                }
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
