//! Arrows for dangerously close rivals that the camera does not show: a switch
//! that the original names and never shows (row 843, docs/RACE_HUD.md section
//! 6.12). Off by default; this module then draws nothing.
//!
//! AUTHORED: every such rival, the three nearest at most, has one arrow. It
//! stands at the edge of the screen in the rival's true direction, points at
//! it and moves with it along one unbroken [`Path`], which leads round
//! everything else on the race screen. Faint, small and yellow at the limit,
//! full and red just before a touch.

use crate::corner_light::{RED, YELLOW, linear, square};
use crate::hud_layout::{Box4, HudLayout, Margin, Taken, closer};
use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendState, RenderPipelineDescriptor};
use bevy::shader::{Shader, ShaderRef};
use bevy::ui::UiGlobalTransform;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialKey, UiMaterialPlugin};
use grid_tools::ai_driver::Extents;

const SHADER: Handle<Shader> = uuid_handle!("8b0b2f0e-6d0f-4d0c-9d51-843000000002");

/// The fields' order is that of `Arrow` in the shader.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, PartialEq)]
pub struct ArrowArt {
    #[uniform(0)]
    a: Vec4,
    #[uniform(0)]
    colour: Vec4,
}

impl ArrowArt {
    fn new(toward: Vec2, opacity: f32, colour: Vec3) -> Self {
        Self { a: Vec4::new(toward.x, toward.y, opacity, REACH), colour: colour.extend(1.) }
    }
}

impl UiMaterial for ArrowArt {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _: UiMaterialKey<Self>) {
        let target = descriptor.fragment.as_mut().and_then(|f| f.targets.first_mut()).and_then(Option::as_mut);
        if let Some(target) = target {
            target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        }
    }
}

/// Registers the picture once; an app without assets (a test) has none.
pub(crate) fn install(app: &mut App) {
    if app.is_plugin_added::<UiMaterialPlugin<ArrowArt>>() || !app.world().contains_resource::<AssetServer>() {
        return;
    }
    app.add_plugins(UiMaterialPlugin::<ArrowArt>::default());
    let shader = Shader::from_wgsl(include_str!("rival_arrows.wgsl"), "rival_arrows.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader);
    let after = show.after(crate::race_osd::drive).after(crate::hud_layout::arrange).after(crate::drive_present);
    app.add_systems(Update, after.run_if(needed));
}

/// The arrows are switched on, or were and have to go.
fn needed(view: Res<crate::race_hud::HudView>, slots: Query<(), With<Slot>>) -> bool {
    view.rival_arrows || !slots.is_empty()
}

// The path. Lengths are half screen heights, as in hud_layout.rs; a bearing is
// in degrees clockwise from straight ahead of the camera: 90 right, 180 behind.

/// One unit of the drawn head at a HUD size of 100 %.
const UNIT: f32 = 0.0045;
/// The corners of the head that points along +x, in units, and its outline.
const HEAD: [Vec2; 3] = [Vec2::new(-9., -15.), Vec2::new(11., 0.), Vec2::new(-9., 15.)];
const OUTLINE: f32 = 2.;
/// Half the side of the node, which holds the head in every direction.
const REACH: f32 = 20.;
/// The first and the last bearing of the path; a rival further ahead has no
/// arrow.
const FIRST: f32 = 24.;
const LAST: f32 = 360. - FIRST;
/// Points of the path for a degree: with one the line between two points cuts
/// the corners of what it leads round.
const FINE: usize = 2;
const POINTS: usize = (LAST - FIRST) as usize * FINE + 1;
/// It comes in from the edge in steps of this share of the way to the middle.
const LEVEL: f32 = 0.01;
const LEVELS: usize = 76;
/// The most steps from one point to the next; more only where nothing else
/// leads round.
const BENDS: [usize; 3] = [1, 2, 4];
/// What a point on something costs, in steps, where no line is clear.
const ON: f32 = 60.;
/// From the sides and from the top and bottom without a margin of the player's.
const EDGE: Vec2 = Vec2::new(0.02, 0.01);
/// Free space kept beside everything else.
const APART: f32 = 0.016;
/// How much lower a rival ahead stands than its bearing says: on the side, not
/// at the upper edge.
const AHEAD: f32 = 0.25;

/// The unit vector of a bearing on the screen (right, up).
fn toward(bearing: f32) -> Vec2 {
    let (sin, cos) = bearing.to_radians().sin_cos();
    Vec2::new(sin, cos)
}

/// The box of the head with its outline about the arrow's place.
fn head(bearing: f32, unit: f32) -> Box4 {
    let d = toward(bearing);
    let at = HEAD.map(|p| d * p.x + d.perp() * p.y);
    let (low, high) = (at[0].min(at[1]).min(at[2]) - OUTLINE, at[0].max(at[1]).max(at[2]) + OUTLINE);
    [low.x * unit, low.y * unit, high.x * unit, high.y * unit]
}

/// Where the arrows may stand: a line along the edge of the screen from half
/// ahead on the right over the bottom to half ahead on the left.
#[derive(Clone, Debug)]
pub(crate) struct Path {
    at: Vec<Vec2>,
    /// The way along the line to each point.
    along: Vec<f32>,
    pub(crate) unit: f32,
    /// It leads round everything.
    pub(crate) clear: bool,
}

impl Path {
    pub(crate) fn new(layout: HudLayout, taken: &[Box4], aspect: f32, keep: Vec2) -> Self {
        let edge = |x: Margin, y: Margin| {
            let of = |m: Margin, size: f32, own: f32| match m {
                Margin::Original => own,
                Margin::Percent(p) => (f32::from(p) / 100. * size).max(own),
            };
            Vec2::new(of(x, 2. * aspect, EDGE.x), of(y, 2., EDGE.y)).max(keep)
        };
        let wanted = UNIT * f32::from(layout.scale) / 100.;
        // Where nothing leads round between the player's margins, the line
        // runs outside them, where no group is.
        for margins in [(layout.margin_x, layout.margin_y), (Margin::Original, Margin::Original)] {
            let edge = edge(margins.0, margins.1);
            let mut best: Option<(f32, Self)> = None;
            for share in [1., 0.8, 0.6, 0.45] {
                // A smaller arrow is worth it only where it stays further out.
                let small = 0.5 * (1. - share);
                if best.as_ref().is_some_and(|b| b.0 <= small) {
                    break;
                }
                let way = Way::new(wanted * share, aspect, edge, taken);
                if let Some((bend, out)) = BENDS.iter().enumerate().find_map(|(k, b)| Some((k as f32, way.round(*b, None)?))) {
                    let least = out.iter().copied().fold(1., f32::min);
                    let far = out.iter().map(|s| 1. - s).sum::<f32>() / out.len() as f32;
                    let cost = small + far + (0.5 - least).max(0.) + 0.05 * bend;
                    if best.as_ref().is_none_or(|b| cost < b.0) {
                        best = Some((cost, way.path(&out, true)));
                    }
                }
            }
            if let Some((_, path)) = best {
                return path;
            }
        }
        // A HUD of 125 or 150 % can close every way on a narrow screen: then
        // the line lies on something for as short a stretch as it can.
        let way = Way::new(wanted * 0.45, aspect, edge(Margin::Original, Margin::Original), taken);
        let out = way.round(BENDS[1], Some(ON)).unwrap_or_else(|| vec![1.; POINTS]);
        way.path(&out, false)
    }

    fn length(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.)
    }

    /// The way along the line to a bearing.
    pub(crate) fn along(&self, bearing: f32) -> f32 {
        let i = (bearing.clamp(FIRST, LAST) - FIRST) * FINE as f32;
        let k = (i as usize).min(POINTS - 2);
        self.along[k] + (self.along[k + 1] - self.along[k]) * (i - k as f32)
    }

    /// The place there and the bearing it stands for.
    pub(crate) fn at(&self, along: f32) -> (Vec2, f32) {
        let k = self.along.partition_point(|&a| a <= along).clamp(1, POINTS - 1) - 1;
        let step = self.along[k + 1] - self.along[k];
        let part = if step > 0. { ((along - self.along[k]) / step).clamp(0., 1.) } else { 0. };
        (self.at[k].lerp(self.at[k + 1], part), FIRST + (k as f32 + part) / FINE as f32)
    }

    /// The box of an arrow there, of `size` (1 at its largest).
    #[cfg(test)]
    pub(crate) fn box_at(&self, along: f32, size: f32) -> Box4 {
        let (at, bearing) = self.at(along);
        let b = head(bearing, self.unit * size);
        [at.x + b[0], at.y + b[1], at.x + b[2], at.y + b[3]]
    }
}

/// The search for a line for arrows of one size.
struct Way<'a> {
    unit: f32,
    /// The furthest places, at the edge, and the heads' boxes there.
    edge: Vec<(Vec2, Box4)>,
    taken: &'a [Box4],
}

impl<'a> Way<'a> {
    fn new(unit: f32, aspect: f32, edge: Vec2, taken: &'a [Box4]) -> Self {
        let (right, top) = (aspect - edge.x, 1. - edge.y);
        let edge = (0..POINTS)
            .map(|i| {
                let bearing = FIRST + i as f32 / FINE as f32;
                let (d, b) = (toward(bearing), head(bearing, unit));
                // Wider than high, so that "behind and to the side" stands
                // well before the corner on every screen.
                let d = Vec2::new(d.x * aspect.sqrt(), if d.y > 0. { d.y * AHEAD } else { d.y });
                let x = if d.x > 0. { (right - b[2]) / d.x } else { (right + b[0]) / -d.x };
                let y = if d.y > 0. { (top - b[3]) / d.y } else { (top + b[1]) / -d.y };
                // Straight behind `x`, and straight beside `y`, is endless.
                (d * x.min(y), b)
            })
            .collect();
        Self { unit, edge, taken }
    }

    /// Whether an arrow is clear of everything at a share of the way out.
    fn free(&self, i: usize, out: f32) -> bool {
        let (edge, b) = &self.edge[i];
        let at = *edge * out;
        let own = [at.x + b[0], at.y + b[1], at.x + b[2], at.y + b[3]];
        !self.taken.iter().any(|c| closer(&own, c, APART))
    }

    /// The shares of the way out of a line that stays as far out as it can and
    /// moves at most `bend` steps from point to point. A point on something
    /// costs `on`; without it there is none.
    fn round(&self, bend: usize, on: Option<f32>) -> Option<Vec<f32>> {
        let price = |i: usize, k: usize| {
            let more = if self.free(i, 1. - k as f32 * LEVEL) { Some(0.) } else { on };
            more.map(|more| k as f32 + more)
        };
        let mut cost: Vec<f32> = (0..LEVELS).map(|k| price(0, k).unwrap_or(f32::MAX)).collect();
        let mut from: Vec<[u8; LEVELS]> = Vec::with_capacity(POINTS - 1);
        for i in 1..POINTS {
            let (mut next, mut back) = (vec![f32::MAX; LEVELS], [0; LEVELS]);
            for (k, (next, back)) in next.iter_mut().zip(&mut back).enumerate() {
                let near = (k.saturating_sub(bend)..LEVELS.min(k + bend + 1)).filter(|&j| cost[j] < f32::MAX);
                let step = |j: usize| cost[j] + 2. * (j as f32 - k as f32).powi(2);
                let Some(j) = near.min_by(|a, b| step(*a).total_cmp(&step(*b))) else { continue };
                if let Some(price) = price(i, k) {
                    (*next, *back) = (step(j) + price, j as u8);
                }
            }
            cost = next;
            from.push(back);
        }
        let mut k = (0..LEVELS).filter(|&k| cost[k] < f32::MAX).min_by(|a, b| cost[*a].total_cmp(&cost[*b]))?;
        let mut out = vec![1. - k as f32 * LEVEL];
        for back in from.iter().rev() {
            k = usize::from(back[k]);
            out.push(1. - k as f32 * LEVEL);
        }
        out.reverse();
        // Round the bends off as far as there is room.
        for _ in 0..240 {
            for i in 1..POINTS - 1 {
                let middle = (out[i - 1] + out[i + 1]) / 2.;
                if self.free(i, middle) || on.is_some() && !self.free(i, out[i]) {
                    out[i] = middle;
                }
            }
        }
        Some(out)
    }

    fn path(&self, out: &[f32], clear: bool) -> Path {
        let at: Vec<Vec2> = self.edge.iter().zip(out).map(|(e, s)| e.0 * *s).collect();
        let mut along = vec![0.];
        for w in at.windows(2) {
            along.push(along[along.len() - 1] + w[0].distance(w[1]));
        }
        Path { at, along, unit: self.unit, clear }
    }
}

// What the arrows say.

/// Free metres between the two cars from which an arrow shows, and the ones at
/// which it goes again.
const NEAR: f32 = 6.;
const AWAY: f32 = 6.6;
/// Full and red.
const TOUCH: f32 = 1.5;
/// Seconds to a touch at the present speed: nothing more, and everything.
const SOON: f32 = 1.6;
const NOW: f32 = 0.6;
/// A car on a bridge or another level is no rival here (m).
const LEVEL_APART: f32 = 3.;
/// No two cars this far apart from middle to middle are near (m).
const FAR: f32 = 25.;
/// Arrows at once.
const MOST: usize = 3;
/// The size and the opacity at the limit.
const SMALL: f32 = 0.6;
const FAINT: f32 = 0.35;

/// The free metres between two cars on the ground, `other` in the axes of the
/// first (x to the left, z ahead).
fn free_metres(own: Extents, other: &Mat4, its: Extents) -> f32 {
    let corners = |e: Extents| {
        [(e.half_width, e.front), (-e.half_width, e.front), (-e.half_width, e.rear), (e.half_width, e.rear)]
            .map(|(x, z)| Vec3::new(x, 0., z))
    };
    let to = |p: Vec3, e: Extents| {
        let x = p.x.abs() - e.half_width;
        let z = (p.z - e.front).max(e.rear - p.z);
        Vec2::new(x, z).max(Vec2::ZERO).length()
    };
    let back = other.inverse();
    let theirs = corners(its).map(|p| to(other.transform_point3(p), own));
    let ours = corners(own).map(|p| to(back.transform_point3(p), its));
    theirs.into_iter().chain(ours).fold(f32::MAX, f32::min)
}

/// 0 at the limit, 1 just before a touch.
fn danger(gap: f32, closing: f32) -> f32 {
    let near = (NEAR - gap) / (NEAR - TOUCH);
    let soon = if closing > 0.5 { (SOON - gap / closing) / (SOON - NOW) } else { 0. };
    near.max(soon).clamp(0., 1.)
}

/// A rival of this frame.
#[derive(Clone, Copy, Debug)]
struct Rival {
    car: usize,
    /// The way to it over the ground (world x, z), unit length.
    way: Vec2,
    gap: f32,
    /// The camera shows it.
    seen: bool,
}

/// One arrow over time.
#[derive(Clone, Copy, Debug)]
struct Arrow {
    car: usize,
    way: Vec2,
    gap: f32,
    danger: f32,
    /// 0 to 1 as it comes and goes.
    shown: f32,
    held: f32,
    /// It changes places with another arrow: it goes and comes back there.
    leaves: bool,
    along: f32,
}

/// Seconds that an arrow stays when its rival is in the picture or away.
const HOLD: f32 = 0.15;
/// Seconds in which an arrow comes and goes.
const COMES: f32 = 0.12;
const GOES: f32 = 0.2;
/// Seconds over which directions, danger and speeds are smoothed.
const CALM_WAY: f32 = 0.06;
const CALM_DANGER: f32 = 0.12;
const CALM_SPEED: f32 = 0.15;
/// The room an arrow of full size takes along the line, in units: enough in
/// the corners of the screen too.
const ROOM: f32 = 48.;

impl Arrow {
    fn size(&self) -> f32 {
        SMALL + (1. - SMALL) * self.danger
    }

    fn opacity(&self, forward: Vec2) -> f32 {
        self.present(forward) * (FAINT + (1. - FAINT) * self.danger)
    }

    fn colour(&self) -> Vec3 {
        linear(YELLOW).lerp(linear(RED), ((self.danger - 0.4) / 0.6).clamp(0., 1.))
    }

    fn bearing(&self, forward: Vec2) -> f32 {
        let right = Vec2::new(-forward.y, forward.x);
        self.way.dot(right).atan2(self.way.dot(forward)).to_degrees().rem_euclid(360.)
    }

    /// 0 to 1: how much of it is there. It fades towards straight ahead, where
    /// the line has its two ends.
    fn present(&self, forward: Vec2) -> f32 {
        let b = self.bearing(forward);
        self.shown * ((b.min(360. - b) - FIRST) / 8.).clamp(0., 1.)
    }
}

/// The share of a change that `dt` seconds bring.
fn part(dt: f32, calm: f32) -> f32 {
    1. - (-dt / calm).exp()
}

/// The places nearest to `wanted`, in the same order, with `needs[i]` between
/// place i and the next, on a line of `length`. `pulls` is how much each one
/// counts: one that comes or goes does not push the others about.
fn spread(wanted: &[f32], pulls: &[f32], needs: &[f32], length: f32) -> Vec<f32> {
    let before: Vec<f32> = std::iter::once(0.).chain(needs.iter().scan(0f32, |sum, n| {
        *sum += n;
        Some(*sum)
    })).collect();
    // Without the needs the places only must not fall: groups that would take
    // their mean.
    let mut groups: Vec<(f32, f32, usize)> = Vec::new();
    for ((w, b), pull) in wanted.iter().zip(&before).zip(pulls) {
        let mut group = (w - b, pull.max(1e-3), 1);
        while let Some(last) = groups.last().filter(|g| g.0 > group.0) {
            let pull = last.1 + group.1;
            group = ((last.0 * last.1 + group.0 * group.1) / pull, pull, last.2 + group.2);
            groups.pop();
        }
        groups.push(group);
    }
    let most = (length - before.last().copied().unwrap_or(0.)).max(0.);
    let places = groups.into_iter().flat_map(|(at, _, n)| std::iter::repeat_n(at.clamp(0., most), n));
    places.zip(before).map(|(at, b)| at + b).collect()
}

/// The arrows in their order along the line.
#[derive(Default)]
struct Crowd {
    arrows: Vec<Arrow>,
    /// The last gap of each car and how fast it closes (m/s).
    gaps: Vec<Option<(f32, f32)>>,
    forward: Vec2,
}

impl Crowd {
    fn step(&mut self, rivals: &[Rival], forward: Vec2, path: &Path, dt: f32) {
        if let Some(cars) = rivals.iter().map(|r| r.car + 1).max().filter(|n| *n > self.gaps.len()) {
            self.gaps.resize(cars, None);
        }
        for (car, last) in self.gaps.iter_mut().enumerate() {
            *last = rivals.iter().find(|r| r.car == car).map(|r| {
                let (gap, closing) = last.unwrap_or((r.gap, 0.));
                let now = if dt > 0. { (gap - r.gap) / dt } else { closing };
                (r.gap, closing + (now - closing) * part(dt, CALM_SPEED))
            });
        }
        let has = |car: usize| self.arrows.iter().any(|a| a.car == car);
        let mut near: Vec<Rival> =
            rivals.iter().copied().filter(|r| !r.seen && r.gap < if has(r.car) { AWAY } else { NEAR }).collect();
        // One with an arrow keeps it against another just as near.
        let rank = |r: &Rival| r.gap - if has(r.car) { 0.7 } else { 0. };
        near.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        near.truncate(MOST);

        for arrow in &mut self.arrows {
            let now = near.iter().find(|r| r.car == arrow.car);
            if let Some(r) = now {
                let way = arrow.way.lerp(r.way, part(dt, CALM_WAY)).normalize_or(r.way);
                (arrow.way, arrow.gap, arrow.held) = (way, r.gap, HOLD);
                let closing = self.gaps[r.car].map_or(0., |g| g.1);
                arrow.danger += (danger(r.gap, closing) - arrow.danger) * part(dt, CALM_DANGER);
            } else {
                arrow.held -= dt;
            }
            let stays = arrow.held > 0. && !arrow.leaves;
            arrow.shown = (arrow.shown + if stays { dt / COMES } else { -dt / GOES }).clamp(0., 1.);
        }
        self.arrows.retain(|a| a.shown > 0. || (a.held > 0. && !a.leaves));
        let along = |a: &Arrow| path.along(a.bearing(forward));
        // Another camera: everything stands anew, nothing slides across.
        if self.forward.dot(forward) < 0.7 {
            self.arrows.sort_by(|a, b| along(a).total_cmp(&along(b)));
            self.arrows.iter_mut().for_each(|a| a.leaves = false);
        }
        self.forward = forward;
        for r in &near {
            if !self.arrows.iter().any(|a| a.car == r.car) {
                let danger = danger(r.gap, 0.);
                let new = Arrow { car: r.car, way: r.way, gap: r.gap, danger, shown: 0., held: HOLD, leaves: false, along: 0. };
                let i = self.arrows.iter().position(|a| along(a) > along(&new)).unwrap_or(self.arrows.len());
                self.arrows.insert(i, new);
            }
        }
        let wanted: Vec<f32> = self.arrows.iter().map(along).collect();
        let pulls: Vec<f32> = self.arrows.iter().map(|a| a.present(forward)).collect();
        let needs: Vec<f32> = self
            .arrows
            .windows(2)
            .map(|w| {
                let both = w[0].present(forward).min(w[1].present(forward));
                ROOM * path.unit * (w[0].size() + w[1].size()) / 2. * both
            })
            .collect();
        // Two rivals have changed places for good: the further one's arrow
        // goes and comes again on the other side.
        for i in 1..wanted.len() {
            let (a, b) = (self.arrows[i - 1], self.arrows[i]);
            let crossed = wanted[i - 1] - wanted[i] > 0.5 * ROOM * path.unit;
            if crossed && !a.leaves && !b.leaves {
                self.arrows[if a.gap > b.gap { i - 1 } else { i }].leaves = true;
            }
        }
        for (arrow, at) in self.arrows.iter_mut().zip(spread(&wanted, &pulls, &needs, path.length())) {
            arrow.along = at;
        }
    }
}

/// Whether the camera shows the point `p`; a car with an arrow must come a bit
/// further into the picture than one without.
fn on_screen(view: &Transform, clip_from_view: Mat4, p: Vec3, arrow: bool) -> bool {
    let edge = if arrow { 0.9 } else { 1. };
    crate::name_tag::ndc(view, clip_from_view, p).is_some_and(|at| at.x.abs() < edge && at.y.abs() < edge)
}

/// Whether the camera shows enough of a car to see it: its middle or a point
/// toward its nose or its tail.
fn in_view(view: &Transform, clip_from_view: Mat4, pose: &Mat4, car: Extents, arrow: bool) -> bool {
    [0., 0.6 * car.front, 0.6 * car.rear]
        .into_iter()
        .any(|z| on_screen(view, clip_from_view, pose.transform_point3(Vec3::new(0., 0.6, z)), arrow))
}

/// The picture of the n-th arrow.
#[derive(Component, Clone, Copy)]
struct Slot(usize);

/// One more for every arrow that goes while another comes.
const SLOTS: usize = 2 * MOST;

/// What the line was laid for: the HUD, the screen's aspect, the line of keys
/// and the heat display.
type Laid = (HudLayout, f32, Option<Box4>, Option<Box4>);

#[derive(Default)]
struct Arrows {
    path: Option<(Laid, Path)>,
    /// The window and the room that the line of keys has taken in it: it
    /// grows with its messages, and the arrows do not move back again.
    strip: (UVec2, Option<Box4>),
    crowd: Crowd,
    said: Vec<usize>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    mut commands: Commands,
    driving: Res<crate::Driving>,
    view: Res<crate::race_hud::HudView>,
    trial: Option<Res<crate::time_trial::Trial>>,
    front: Option<Res<crate::front_end::FrontEnd>>,
    fade: Option<Res<crate::transition::Fade>>,
    flashback: Option<Res<crate::flashback::Flashback>>,
    taken: Res<Taken>,
    viewer: Query<(Entity, &Transform, &Camera), With<crate::ViewerCamera>>,
    help: Query<(&ComputedNode, &UiGlobalTransform), (With<crate::DrivingHud>, Without<Slot>)>,
    mut arts: ResMut<Assets<ArrowArt>>,
    mut nodes: Query<(&Slot, &mut Node, &mut Visibility, &MaterialNode<ArrowArt>)>,
    mut state: Local<Arrows>,
) {
    let state = &mut *state;
    let Ok((entity, transform, camera)) = viewer.single() else { return };
    let Some(window) = camera.physical_viewport_size().filter(|s| s.y > 0) else { return };
    let aspect = window.x as f32 / window.y as f32;
    if nodes.is_empty() {
        for i in 0..SLOTS {
            commands.spawn((
                Slot(i),
                crate::text_layers::TextLayer::Hud,
                Node { position_type: PositionType::Absolute, ..default() },
                MaterialNode(arts.add(ArrowArt::new(Vec2::Y, 0., Vec3::ZERO))),
                GlobalZIndex(-1),
                Visibility::Hidden,
                UiTargetCamera(entity),
            ));
        }
        return;
    }
    if state.strip.0 != window {
        state.strip = (window, None);
    }
    for (node, at) in help.iter().filter(|(node, _)| node.size().min_element() > 0.) {
        let half = window.as_vec2() / 2.;
        let (low, high) = (at.translation - node.size() / 2. - half, at.translation + node.size() / 2. - half);
        let now = [low.x / half.y, -high.y / half.y, high.x / half.y, -low.y / half.y];
        state.strip.1 = Some(state.strip.1.map_or(now, |b| [b[0].min(now[0]), b[1].min(now[1]), b[2].max(now[2]), b[3].max(now[3])]));
    }
    let heat = if view.show_heat && driving.runtime.heat().is_some() { taken.near_dial_box(crate::heat_hud::SIZE) } else { None };
    let laid = (view.layout, aspect, state.strip.1, heat);
    if taken.is_changed() || state.path.as_ref().is_none_or(|p| p.0 != laid) {
        let all: Vec<Box4> = taken.boxes().iter().copied().chain(laid.2).chain(laid.3).collect();
        let path = Path::new(view.layout, &all, aspect, taken.keep());
        if !path.clear {
            log_line!("rival_arrows: no line leads round everything, the shortest stretch is on something, at {laid:?}");
        }
        state.path = Some((laid, path));
    }
    let Some((_, path)) = &state.path else { return };

    let rewinds = flashback.is_some_and(|f| !matches!(f.stage, crate::flashback::Stage::Idle));
    let up = view.rival_arrows && !view.hidden && !rewinds && !fade.is_some_and(|f| f.loading);
    // The HUD's own rows in PC Settings show it: then three arrows as a sample.
    let sample = up && front.is_some_and(|f| f.previews_hud());
    // A race that runs, not its grid nor what follows the finish.
    let waits = trial.is_some_and(|t| {
        t.finished() || matches!(t.state.phase(), grid_tools::time_trial::Phase::Countdown(_))
    });
    let race = driving.opponents.as_ref().filter(|_| up && !waits && !sample);
    let own = driving.shown_pose(0);
    let over_ground = |v: Vec3| Vec2::new(v.x, v.z);
    // A camera that looks straight down has no direction of its own.
    let ahead = over_ground(*transform.forward());
    let ahead = if ahead.length() > 0.2 { ahead } else { own.map_or(Vec2::Y, |own| over_ground(own.z_axis.truncate())) };
    let forward = ahead.normalize_or(Vec2::Y);
    if let (Some(race), Some(own), Some(dt)) = (race, own, view.clock.delta) {
        let (into, extents) = (own.inverse(), driving.runtime.ai_extents());
        let rivals: Vec<Rival> = (1..race.race_cars())
            .filter(|&car| !matches!(race.standings.status(car), grid_tools::race::Status::Out(_)))
            .filter_map(|car| {
                let pose = driving.shown_pose(car)?;
                let at = into * pose;
                let place = at.w_axis.truncate();
                if place.length() > FAR || place.y.abs() > LEVEL_APART {
                    return None;
                }
                let its = race.multi.cars.get(car)?.ai_extents();
                let gap = free_metres(extents, &at, its);
                let way = over_ground((pose.w_axis - own.w_axis).truncate()).normalize_or(-forward);
                let arrow = state.crowd.arrows.iter().any(|a| a.car == car);
                let seen = gap < AWAY && in_view(transform, camera.clip_from_view(), &pose, its, arrow);
                Some(Rival { car, way, gap, seen })
            })
            .collect();
        state.crowd.step(&rivals, forward, path, dt);
        let said: Vec<usize> = state.crowd.arrows.iter().filter(|a| a.held > 0.).map(|a| a.car).collect();
        if said != state.said {
            let what = |a: &Arrow| format!("{}:{:.0}deg:{:.1}m:{:.2}", a.car, a.bearing(forward), a.gap, a.danger);
            log_line!("rival_arrows {}", state.crowd.arrows.iter().map(what).collect::<Vec<_>>().join(" "));
            state.said = said;
        }
    } else if race.is_none() {
        // Gone at once with the HUD, never fading over a menu or a replay.
        state.crowd = Crowd::default();
    }
    if sample {
        state.crowd.arrows = samples(path, forward);
    }
    for (slot, mut node, mut visibility, art) in &mut nodes {
        let arrow = state.crowd.arrows.get(slot.0).map(|a| (a, a.opacity(forward))).filter(|a| a.1 > 0.);
        visibility.set_if_neq(if arrow.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some((arrow, opacity)) = arrow else { continue };
        let (at, bearing) = path.at(arrow.along);
        let wanted = square(&node, at, 2. * REACH * path.unit * arrow.size(), aspect);
        node.set_if_neq(wanted);
        let picture = ArrowArt::new(toward(bearing), opacity, arrow.colour());
        // A change uploads it again.
        if arts.get(&art.0) != Some(&picture) {
            let _ = arts.insert(art.0.id(), picture);
        }
    }
}

/// One arrow of each strength, for the page of the settings.
fn samples(path: &Path, forward: Vec2) -> Vec<Arrow> {
    let right = Vec2::new(-forward.y, forward.x);
    [(95., 0.), (180., 0.5), (235., 1.)]
        .into_iter()
        .enumerate()
        .map(|(car, (bearing, danger))| {
            let d = toward(bearing);
            let way = right * d.x + forward * d.y;
            Arrow { car, way, gap: 0., danger, shown: 1., held: 1., leaves: false, along: path.along(bearing) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: Extents = Extents { half_width: 0.9, front: 2.2, rear: -2.2 };
    const ASPECT: f32 = 16. / 9.;

    fn empty() -> Path {
        Path::new(HudLayout::default(), &[], ASPECT, Vec2::ZERO)
    }

    /// A rival at a bearing of a camera that looks along +z (world x, z).
    fn rival(car: usize, bearing: f32, gap: f32) -> Rival {
        let d = toward(bearing);
        Rival { car, way: Vec2::new(-d.x, d.y), gap, seen: false }
    }

    #[test]
    fn an_arrow_stands_where_the_rival_is() {
        let path = empty();
        let at = |b| path.at(path.along(b)).0;
        assert!(at(180.).x.abs() < 1e-3 && at(180.).y < -0.9, "behind: {}", at(180.));
        // Behind and to the left: between the bottom middle and the corner.
        let left = at(225.);
        assert!(left.y < -0.85 && (-1.4..-0.8).contains(&left.x), "{left}");
        assert!(at(270.).x < -1.6 && at(270.).y.abs() < 1e-3, "beside: {}", at(270.));
        let ahead = at(315.);
        assert!(ahead.x < -1.6 && (0.2..0.8).contains(&ahead.y), "half ahead: {ahead}");
        // The other side is its mirror.
        for b in [30., 60., 90., 120., 150.] {
            assert!((at(b) * Vec2::new(-1., 1.)).distance(at(360. - b)) < 0.01, "{b}");
        }
        // It points at the rival: the bearing of its place is the rival's.
        for b in [24., 90., 133.5, 180., 250.25, 336.] {
            assert!((path.at(path.along(b)).1 - b).abs() < 0.01, "{b}");
        }
        // A camera along +z has world -x on its right (Bevy: y up).
        let arrow = |b| {
            let r = rival(1, b, 2.);
            Arrow { car: 1, way: r.way, gap: 2., danger: 1., shown: 1., held: 1., leaves: false, along: 0. }.bearing(Vec2::Y)
        };
        assert!((arrow(90.) - 90.).abs() < 0.01 && (arrow(200.) - 200.).abs() < 0.01);
        let look = Transform::default().looking_to(Vec3::Z, Vec3::Y);
        assert!(look.right().x < -0.99);
    }

    #[test]
    fn the_free_metres_are_those_between_the_bodies() {
        let gap = |x, z, turn: f32| free_metres(CAR, &(Mat4::from_translation(Vec3::new(x, 0., z)) * Mat4::from_rotation_y(turn)), CAR);
        assert!((gap(0., -10.4, 0.) - 6.).abs() < 1e-4, "behind");
        assert!((gap(-3.3, 0.5, 0.) - 1.5).abs() < 1e-4, "beside");
        assert!((gap(4.8, -8.4, 0.) - 5.).abs() < 1e-4, "over the corner: 3 and 4 m");
        // Across behind: its side is nearer than its nose would be.
        assert!((gap(0., -6.1, std::f32::consts::FRAC_PI_2) - 3.).abs() < 1e-3);
        assert_eq!(gap(0.5, -1., 0.3), 0., "touching");
    }

    #[test]
    fn danger_grows_to_a_touch_and_with_the_closing_speed() {
        assert_eq!((danger(6., 0.), danger(1.5, 0.), danger(0., 0.)), (0., 1., 1.));
        assert!((danger(3.75, 0.) - 0.5).abs() < 1e-4);
        assert_eq!(danger(5., 2.), danger(5., 0.), "2.5 s away");
        assert_eq!(danger(5., 10.), 1., "half a second away");
        assert!(danger(5., -10.) == danger(5., 0.));
    }

    fn seconds(crowd: &mut Crowd, path: &Path, time: f32, dt: f32, at: impl Fn(f32) -> Vec<Rival>) -> Vec<Vec<Arrow>> {
        (0..(time / dt).round() as usize)
            .map(|i| {
                crowd.step(&at(i as f32 * dt), Vec2::Y, path, dt);
                crowd.arrows.clone()
            })
            .collect()
    }

    #[test]
    fn a_rival_that_drives_round_moves_one_arrow_without_a_jump() {
        let path = empty();
        let mut crowd = Crowd::default();
        // From half ahead on the right round the back to the left in 4 s.
        let run = seconds(&mut crowd, &path, 4., 1. / 60., |t| vec![rival(1, 40. + 70. * t, 3.)]);
        assert!(run.iter().all(|a| a.len() == 1 && a[0].car == 1));
        let places: Vec<Vec2> = run.iter().map(|a| path.at(a[0].along).0).collect();
        let most = places.windows(2).map(|w| w[0].distance(w[1])).fold(0., f32::max);
        assert!(most < 0.1, "{most}");
        assert!(run.iter().flatten().map(|a| a.along).is_sorted());
        assert!(run.last().unwrap()[0].shown == 1.);
        // The same at other frame rates.
        for fps in [30., 144.] {
            let other = seconds(&mut Crowd::default(), &path, 4., 1. / fps, |t| vec![rival(1, 40. + 70. * t, 3.)]);
            let (a, b) = (run.last().unwrap()[0], other.last().unwrap()[0]);
            assert!((a.along - b.along).abs() < 0.1 && (a.danger - b.danger).abs() < 0.02, "{fps}: {a:?} {b:?}");
        }
    }

    #[test]
    fn a_rival_at_the_limit_or_in_the_picture_does_not_flicker() {
        let path = empty();
        // 6 m, shaking by 20 cm.
        let run = seconds(&mut Crowd::default(), &path, 2., 1. / 60., |t| vec![rival(1, 180., 6. + 0.2 * (t * 40.).sin())]);
        let shown: Vec<f32> = run.iter().skip(20).map(|a| a.first().map_or(0., |a| a.opacity(Vec2::Y))).collect();
        assert!(shown.windows(2).all(|w| (w[0] - w[1]).abs() < 0.05) && shown.iter().all(|s| *s > 0.), "{shown:?}");
        // Faint and small there; full and red at 1.5 m.
        let last = *run.last().unwrap().first().unwrap();
        assert!(last.opacity(Vec2::Y) < 0.5 && last.size() < 0.7 && last.colour().distance(linear(YELLOW)) < 1e-3);
        let close = seconds(&mut Crowd::default(), &path, 1.5, 1. / 60., |_| vec![rival(1, 180., 1.4)]);
        let close = close.last().unwrap()[0];
        assert!(close.opacity(Vec2::Y) > 0.99 && close.size() > 0.99 && close.colour().distance(linear(RED)) < 0.01);
        // Out of the picture and in again: it fades within half a second.
        let mut crowd = Crowd::default();
        seconds(&mut crowd, &path, 1., 1. / 60., |_| vec![rival(1, 250., 3.)]);
        let goes = seconds(&mut crowd, &path, 0.5, 1. / 60., |_| vec![Rival { seen: true, ..rival(1, 250., 3.) }]);
        assert!(goes[2][0].shown == 1. && goes.last().unwrap().is_empty());
    }

    /// The arrows never lie on each other, never tremble, and never slide
    /// across each other when two rivals change places.
    #[test]
    fn two_rivals_keep_their_arrows_apart() {
        let path = empty();
        let meet = |a: &Arrow, b: &Arrow| closer(&path.box_at(a.along, a.size()), &path.box_at(b.along, b.size()), 0.);
        // Side by side behind, shaking; one overtakes the other round the
        // back; one passes the other on the side.
        type Way = (&'static str, fn(f32) -> f32);
        let ways: [Way; 3] = [
            ("behind", |t| 183. + 2. * (t * 9.).sin()),
            ("round", |t| 130. + 25. * t),
            ("on the side", |t| 290. - 20. * t),
        ];
        for (name, other) in ways {
            let first = if name == "on the side" { 250. } else { 180. };
            let run = seconds(&mut Crowd::default(), &path, 4., 1. / 60., |t| vec![rival(1, first, 2.), rival(2, other(t), 2.5)]);
            let mut before: Vec<Arrow> = Vec::new();
            for (i, now) in run.iter().enumerate() {
                for w in now.windows(2) {
                    let both = w[0].present(Vec2::Y).min(w[1].present(Vec2::Y));
                    assert!(both < 0.99 || !meet(&w[0], &w[1]), "{name} {i}: {w:?}");
                }
                for a in now {
                    if let Some(b) = before.iter().find(|b| b.car == a.car && b.shown > 0.05 && a.shown > 0.05) {
                        let way = path.at(a.along).0.distance(path.at(b.along).0);
                        assert!(way < 0.04, "{name} {i}: {way} {a:?}");
                    }
                }
                before = now.clone();
            }
            let order: Vec<usize> = run.last().unwrap().iter().map(|a| a.car).collect();
            let right = if name == "on the side" { [2, 1] } else { [1, 2] };
            assert_eq!(order, right, "{name}: they stand as the rivals do");
        }
    }

    #[test]
    fn at_most_three_arrows_for_the_nearest() {
        let path = empty();
        let run = seconds(&mut Crowd::default(), &path, 1., 1. / 60., |_| {
            [(1, 100., 5.), (2, 150., 2.), (3, 180., 3.), (4, 200., 1.), (5, 250., 4.)].map(|(c, b, g)| rival(c, b, g)).to_vec()
        });
        assert!(run.iter().all(|a| a.len() == 3));
        assert_eq!(run.last().unwrap().iter().map(|a| a.car).collect::<Vec<_>>(), [2, 3, 4]);
    }

    #[test]
    fn looking_back_turns_the_arrows_at_once() {
        let path = empty();
        let mut crowd = Crowd::default();
        let rivals = [rival(1, 150., 2.), rival(2, 220., 2.)];
        seconds(&mut crowd, &path, 1., 1. / 60., |_| rivals.to_vec());
        assert_eq!(crowd.arrows.iter().map(|a| a.car).collect::<Vec<_>>(), [1, 2]);
        crowd.step(&rivals, Vec2::NEG_Y, &path, 1. / 60.);
        // Half ahead on the other side of the screen now.
        let at: Vec<(usize, Vec2)> = crowd.arrows.iter().map(|a| (a.car, path.at(a.along).0)).collect();
        assert_eq!(at.iter().map(|a| a.0).collect::<Vec<_>>(), [2, 1]);
        assert!(at[0].1.x > 1.5 && at[0].1.y > 0. && at[1].1.x < -0.5 && at[1].1.y > 0., "{at:?}");
        assert!(crowd.arrows.iter().all(|a| a.shown == 1. && !a.leaves));
    }

    #[test]
    fn places_keep_their_order_and_their_room() {
        let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        let all = |wanted: &[f32], needs: &[f32]| spread(wanted, &vec![1.; wanted.len()], needs, 5.);
        assert!(same(&all(&[1., 3.], &[0.5]), &[1., 3.]));
        assert!(same(&all(&[1., 1.], &[0.5]), &[0.75, 1.25]));
        assert!(same(&all(&[2., 1., 1.5], &[1., 1.]), &[0.5, 1.5, 2.5]));
        assert!(same(&all(&[0., 0.], &[1.]), &[0., 1.]));
        assert!(same(&all(&[5., 5.], &[1.]), &[4., 5.]));
        assert!(all(&[], &[]).is_empty());
        // One that is all but gone leaves the other at its place.
        let one = spread(&[2., 1.], &[0., 1.], &[0.], 5.);
        assert!((one[1] - 1.).abs() < 0.002, "{one:?}");
    }

    #[test]
    fn a_car_on_the_screen_needs_no_arrow() {
        let view = Transform::from_xyz(0., 2., -5.).looking_to(Vec3::Z, Vec3::Y);
        let clip = Mat4::perspective_infinite_reverse_rh(1., ASPECT, 0.1);
        let shown = |p: Vec3, arrow| on_screen(&view, clip, p, arrow);
        assert!(shown(Vec3::new(2., 1., 3.), false) && shown(Vec3::new(2., 1., 3.), true));
        // Behind the camera, and far out to the side.
        assert!(!shown(Vec3::new(0., 1., -8.), false) && !shown(Vec3::new(12., 1., 0.), false));
        // At the edge both keep what they have.
        let edge = 5. * (0.5f32).tan() * ASPECT * 0.95;
        assert!(shown(Vec3::new(edge, 2., 0.), false) && !shown(Vec3::new(edge, 2., 0.), true));
        // A car whose nose comes into the picture is seen before its middle is.
        let car = |z, arrow| in_view(&view, clip, &Mat4::from_translation(Vec3::new(5., 0., z)), CAR, arrow);
        assert!(!shown(Vec3::new(5., 0.6, -0.5), false));
        assert!(car(-0.5, false) && car(-0.5, true) && !car(-6., false));
    }

    #[test]
    fn off_by_default_and_then_nothing_runs() {
        use crate::race_hud::HudView;
        use bevy::ecs::system::RunSystemOnce;
        assert!(!crate::pause_menu::Options::default().rival_arrows && !HudView::default().rival_arrows);
        let mut world = World::new();
        for on in [false, true] {
            let mut view = HudView::default();
            view.rival_arrows = on;
            world.insert_resource(view);
            assert_eq!(world.run_system_once(needed).unwrap(), on);
        }
    }
}
