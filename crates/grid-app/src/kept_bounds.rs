//! What the visibility tests of the cameras and the sun's cascades need of
//! each object, kept from frame to frame and tested eight objects at a time
//! (docs/PERFORMANCE.md "Camera lists in one pass").
//!
//! Most objects of a track never move. Their world-space centre, radius,
//! drawing range and layers are kept beside the change ticks of the
//! components they came from; a row of a table is worked out again only when
//! its entity or one of the ticks differs. The kept values decide an object
//! only when the answer is clear by a margin far above any rounding. The
//! others ([`Verdict::ask`]) take the exact test, so the lists stay the same.
use bevy::camera::primitives::{Aabb, Sphere};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers, VisibilityClass, VisibilityRange};
use bevy::ecs::change_detection::{ContiguousRef, Tick};
use bevy::math::{Mat3A, Vec3A, Vec4};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::any::TypeId;
use std::ops::Range;
use std::sync::{Mutex, PoisonError};

use crate::columns::BLOCK;

/// Rows of one [`Eight`].
pub(crate) const ROWS: usize = 8;
/// A test within this distance (metres) of its limit is left to the exact one.
const MARGIN: f32 = 0.05;
/// Beyond this, rounding could come near [`MARGIN`]: always the exact test.
const FAR_AWAY: f32 = 10_000.;
/// The largest radius for which an angle error of [`SQUARE`] stays far below
/// [`MARGIN`].
const LARGE: f32 = 1_000.;
/// The largest cosine between two axes of an object that is not sheared. For
/// right-angled axes no box reaches further in any direction than its radius.
const SQUARE: f32 = 1e-5;
/// Components whose change ticks are kept.
const TICKS: usize = 5;

/// The columns of one table.
pub(crate) type Columns<'w> = (
    &'w [Entity],
    &'w [InheritedVisibility],
    Option<ContiguousRef<'w, VisibilityClass>>,
    Option<ContiguousRef<'w, RenderLayers>>,
    (Option<ContiguousRef<'w, Aabb>>, Option<ContiguousRef<'w, Sphere>>, ContiguousRef<'w, GlobalTransform>),
    bool,
    Option<ContiguousRef<'w, VisibilityRange>>,
);

/// The components a query needs for [`Columns`].
pub(crate) type Components = (
    Entity,
    &'static InheritedVisibility,
    Option<Ref<'static, VisibilityClass>>,
    Option<Ref<'static, RenderLayers>>,
    (Option<Ref<'static, Aabb>>, Option<Ref<'static, Sphere>>, Ref<'static, GlobalTransform>),
    Has<NoFrustumCulling>,
    Option<Ref<'static, VisibilityRange>>,
);

/// Eight rows of a table; each `[Vec4; 2]` holds one value for each.
#[derive(Clone)]
pub(crate) struct Eight {
    entities: [Entity; ROWS],
    ticks: [[Tick; ROWS]; TICKS],
    centre: [[Vec4; 2]; 3],
    radius: [Vec4; 2],
    /// Squared distances: surely in range from `[0]` to `[1]`, surely out of
    /// it below `[2]` or above `[3]`.
    range: [[Vec4; 2]; 4],
    layers: [u64; ROWS],
    /// Rows with a plain 3D mesh as their only class.
    solid: u8,
    /// Rows the kept values cannot decide.
    exact: u8,
    ranged: u8,
}

impl Default for Eight {
    fn default() -> Self {
        Self {
            entities: [Entity::PLACEHOLDER; ROWS],
            ticks: [[Tick::new(0); ROWS]; TICKS],
            centre: default(),
            radius: default(),
            range: default(),
            layers: [0; ROWS],
            solid: 0,
            exact: 0,
            ranged: 0,
        }
    }
}

/// A view in the form the eight rows are tested in.
pub(crate) struct Lens {
    planes: [[Vec4; 4]; 5],
    position: [Vec4; 3],
    layers: u64,
    culls: bool,
    flat: bool,
    /// Every row takes the exact test.
    exact: bool,
}

impl Lens {
    /// `flat`: draws no plain 3D mesh.
    pub(crate) fn new(planes: &[Vec4; 5], position: Vec3A, layers: &RenderLayers, culls: bool, flat: bool) -> Self {
        let near = |p: &Vec4| p.is_finite() && p.w.abs() < 2. * FAR_AWAY && p.truncate().length() < 1.01;
        Self {
            planes: planes.map(|p| [p.x, p.y, p.z, p.w].map(Vec4::splat)),
            position: position.to_array().map(Vec4::splat),
            layers: layers.bits().first().copied().unwrap_or(0),
            culls,
            flat,
            exact: layers.bits().len() > 1 || !planes.iter().all(near) || !position.is_finite() || position.length() > FAR_AWAY,
        }
    }
}

/// One bit for each of eight rows.
#[derive(Clone, Copy, Default)]
pub(crate) struct Verdict {
    /// Seen for certain.
    pub sure: u8,
    /// To be decided by the exact test.
    pub ask: u8,
}

fn right_angled(m: &Mat3A) -> bool {
    let (x, y, z) = (m.x_axis.length(), m.y_axis.length(), m.z_axis.length());
    m.x_axis.dot(m.y_axis).abs() <= SQUARE * x * y
        && m.y_axis.dot(m.z_axis).abs() <= SQUARE * y * z
        && m.z_axis.dot(m.x_axis).abs() <= SQUARE * z * x
}

fn bits(test: impl Fn(usize) -> u32) -> u8 {
    (test(0) | test(1) << 4) as u8
}

impl Eight {
    /// Works out the rows of `wanted` whose entity or ticks differ.
    fn refresh(&mut self, table: &Columns, first: usize, wanted: u8) {
        let (entities, _, classes, layers, (aabbs, spheres, places), _, ranges) = table;
        let columns: [Option<&[Tick]>; TICKS] = [
            Some(places.changed_ticks_slice()),
            aabbs.as_ref().map(|c| c.changed_ticks_slice()),
            layers.as_ref().map(|c| c.changed_ticks_slice()),
            ranges.as_ref().map(|c| c.changed_ticks_slice()),
            classes.as_ref().map(|c| c.changed_ticks_slice()),
        ];
        // Whole columns first: usually nothing differs.
        if let Some(now) = entities[first..].first_chunk::<ROWS>() {
            let mut same = now.iter().zip(&self.entities).fold(true, |same, (a, b)| same & (a == b));
            for (now, kept) in columns.iter().zip(&self.ticks) {
                if let Some(now) = now.and_then(|c| c[first..].first_chunk::<ROWS>()) {
                    same &= now.iter().zip(kept).fold(true, |same, (a, b)| same & (a == b));
                }
            }
            if same {
                return;
            }
        }
        for i in (0..ROWS).filter(|i| wanted >> i & 1 != 0) {
            let row = first + i;
            let kept = self.entities[i] == entities[row]
                && columns.iter().zip(&self.ticks).all(|(now, kept)| now.is_none_or(|now| now[row] == kept[i]));
            if kept {
                continue;
            }
            self.entities[i] = entities[row];
            for (now, kept) in columns.iter().zip(&mut self.ticks) {
                kept[i] = now.map_or(Tick::new(0), |now| now[row]);
            }
            let (place, aabb) = (&places[row], aabbs.as_ref().map(|c| &c[row]));
            let affine = place.affine();
            let (centre, radius) = match aabb {
                Some(aabb) => (affine.transform_point3a(aabb.center), (affine.matrix3 * aabb.half_extents).length()),
                None => (place.translation_vec3a(), 0.),
            };
            let range = ranges.as_ref().map(|c| &c[row]);
            let own = layers.as_ref().map(|c| c[row].bits());
            let clear = centre.is_finite()
                && centre.length() < FAR_AWAY
                && radius < LARGE
                && (aabb.is_none() || right_angled(&affine.matrix3))
                && own.is_none_or(|l| l.len() <= 1)
                && (aabb.is_some() || spheres.is_none());
            let bit = 1 << i;
            let set = |mask: &mut u8, on: bool| *mask = if on { *mask | bit } else { *mask & !bit };
            set(&mut self.exact, !clear);
            set(&mut self.ranged, range.is_some());
            set(&mut self.solid, classes.as_ref().is_some_and(|c| c[row].as_slice() == [TypeId::of::<Mesh3d>()]));
            let (half, lane) = (i / 4, i % 4);
            for (kept, value) in self.centre.iter_mut().zip(centre.to_array()) {
                kept[half][lane] = value;
            }
            self.radius[half][lane] = radius;
            // The exact test asks the layers of an unclear row itself.
            self.layers[i] = if clear { own.map_or(1, |l| l.first().copied().unwrap_or(0)) } else { u64::MAX };
            let limits = range.map_or([-1., f32::INFINITY, -1., f32::INFINITY], |range| {
                let (from, to) = (range.start_margin.start, range.end_margin.end);
                // It may measure to the origin instead of the box's centre.
                let slack = MARGIN + if range.use_aabb { 0. } else { (centre - place.translation_vec3a()).length() * 1.001 };
                let square = |d: f32| if d > 0. { d * d } else { -1. };
                [square(from + slack), square(to - slack), square(from - slack), (to + slack).max(0.).powi(2)]
            });
            for (kept, value) in self.range.iter_mut().zip(limits) {
                kept[half][lane] = value;
            }
        }
    }

    /// Which of the rows `shown` the view sees. `boundless`: never culled by
    /// the frustum.
    fn seen_by(&self, view: &Lens, shown: u8, boundless: bool) -> Verdict {
        let mut open = if view.flat { shown & !self.solid } else { shown };
        if self.layers.iter().fold(false, |other, l| other | (*l != self.layers[0])) {
            for (i, layers) in self.layers.iter().enumerate() {
                open &= !(u8::from(layers & view.layers == 0) << i);
            }
        } else if self.layers[0] & view.layers == 0 {
            open = 0;
        }
        if open == 0 {
            return default();
        }
        if view.exact {
            return Verdict { sure: 0, ask: open };
        }
        let (mut sure, mut out) = (!self.exact, 0);
        if self.ranged & open != 0 {
            let square: [Vec4; 2] = std::array::from_fn(|k| {
                let [x, y, z] = std::array::from_fn(|axis| self.centre[axis][k] - view.position[axis]);
                x * x + y * y + z * z
            });
            sure &= bits(|k| (square[k].cmpge(self.range[0][k]) & square[k].cmplt(self.range[1][k])).bitmask());
            out |= bits(|k| (square[k].cmplt(self.range[2][k]) | square[k].cmpgt(self.range[3][k])).bitmask());
        }
        if view.culls && !boundless {
            let lowest: [Vec4; 2] = std::array::from_fn(|k| {
                let [x, y, z] = std::array::from_fn(|axis| self.centre[axis][k]);
                view.planes.iter().fold(Vec4::INFINITY, |low, [a, b, c, d]| low.min(*a * x + *b * y + *c * z + *d))
            });
            sure &= bits(|k| lowest[k].cmpgt(Vec4::splat(MARGIN)).bitmask());
            out |= bits(|k| (lowest[k] + self.radius[k]).cmplt(Vec4::splat(-MARGIN)).bitmask());
        }
        let sure = sure & open;
        Verdict { sure, ask: open & !sure & (!out | self.exact) }
    }
}

/// The kept rows of every table; the cameras and the sun share them.
#[derive(Resource, Default)]
pub(crate) struct Kept {
    /// By the address of the table's entities. A table that grows gets a new
    /// one and is worked out again; what lies under an address that was used
    /// before is told apart by entities and ticks.
    tables: HashMap<usize, (u8, Vec<Eight>)>,
}

impl Kept {
    /// Drops the rows of tables that are not among `tables`: they grew or are
    /// empty now.
    pub(crate) fn retain(&mut self, tables: &[Columns]) {
        let mut now: Vec<_> = tables.iter().map(|table| table.0.as_ptr() as usize).collect();
        now.sort_unstable();
        self.tables.retain(|at, _| now.binary_search(at).is_ok());
    }

    /// Takes the rows of `tables` out, one list for each, long enough for it.
    pub(crate) fn take(&mut self, tables: &[Columns]) -> Vec<Vec<Eight>> {
        let kept = tables.iter().map(|table| {
            // Which optional components it has: absent ones have no ticks.
            let kind = [table.2.is_some(), table.3.is_some(), table.4 .0.is_some(), table.4 .1.is_some(), table.6.is_some()];
            let kind = kind.iter().fold(0, |all, has| all << 1 | u8::from(*has));
            let mut rows = match self.tables.remove(&(table.0.as_ptr() as usize)) {
                Some((before, rows)) if before == kind => rows,
                _ => Vec::new(),
            };
            rows.resize_with(table.0.len().div_ceil(ROWS), default);
            (kind, rows)
        });
        let (kinds, rows): (Vec<u8>, Vec<_>) = kept.unzip();
        for (table, kind) in tables.iter().zip(kinds) {
            self.tables.insert(table.0.as_ptr() as usize, (kind, Vec::new()));
        }
        rows
    }

    /// Puts back what `take` gave out for the same tables.
    pub(crate) fn put(&mut self, tables: &[Columns], rows: Vec<Vec<Eight>>) {
        for (table, rows) in tables.iter().zip(rows) {
            if let Some(slot) = self.tables.get_mut(&(table.0.as_ptr() as usize)) {
                slot.1 = rows;
            }
        }
    }
}

/// The rows [`Kept::take`] gave out, cut like `columns::blocks`, so that each
/// thread can write to the blocks it works on.
pub(crate) struct Parts<'a> {
    firsts: Vec<usize>,
    parts: Vec<Mutex<&'a mut [Eight]>>,
}

impl<'a> Parts<'a> {
    pub(crate) fn new(held: &'a mut [Vec<Eight>]) -> Self {
        let (mut firsts, mut parts) = (Vec::with_capacity(held.len()), Vec::new());
        for rows in held {
            firsts.push(parts.len());
            parts.extend(rows.chunks_mut(BLOCK / ROWS).map(Mutex::new));
        }
        Self { firsts, parts }
    }

    /// Goes through a block of a table: the kept rows and the first row of
    /// each eight.
    pub(crate) fn each(&self, table: usize, block: Range<usize>, mut visit: impl FnMut(&mut Eight, usize)) {
        // Only one thread has the block: the lock never waits.
        let part = &self.parts[self.firsts[table] + block.start / BLOCK];
        let mut part = part.lock().unwrap_or_else(PoisonError::into_inner);
        for (eight, first) in part.iter_mut().zip(block.step_by(ROWS)) {
            visit(eight, first);
        }
    }
}

/// Brings the eight rows from `first` on up to date and tells for each view
/// which of them it sees, with the rows that are plain 3D meshes.
pub(crate) fn test<'v>(
    eight: &mut Eight,
    table: &Columns,
    first: usize,
    views: impl Iterator<Item = &'v Lens>,
    mut found: impl FnMut(usize, Verdict, u8),
) {
    let rows = &table.1[first..(first + ROWS).min(table.1.len())];
    let shown = rows.iter().enumerate().fold(0, |all, (i, shown)| all | u8::from(shown.get()) << i);
    if shown == 0 {
        return;
    }
    eight.refresh(table, first, shown);
    let boundless = table.5 || table.4 .0.is_none() && table.4 .1.is_none();
    for (i, view) in views.enumerate() {
        let verdict = eight.seen_by(view, shown, boundless);
        if verdict.sure | verdict.ask != 0 {
            found(i, verdict, eight.solid);
        }
    }
}

/// The set bits of a mask of rows.
pub(crate) fn rows(mut mask: u8) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        (mask != 0).then(|| {
            let row = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            row
        })
    })
}
