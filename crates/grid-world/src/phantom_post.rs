//! The close-drift flag's phantom post (docs/JOINTS_RESEARCH.md, "Close-drift
//! flags: the phantom post"): a pole segment the cars' boxes push aside.
//!
//! Ported from the original's post geometry in SSE lane order: the
//! segment-against-box separating-axis test 0x7BBB70, the closest points of
//! a segment and a box 0x7BC370, the post push 0x7BCDA0 and the pole's turn
//! (the CRT acos 0xBF4067 and the axis-angle matrix 0x772670). Verified
//! against the original in-process (tools/validate_phantom_post.py, FPP1).
use grid_math::SimMath;
use crate::{
    Error, contact_groups,
    sse_approx::{rcp, rsqrt},
};

pub type V4 = [f32; 4];

/// The post record's geometry (0x7BB910 writes it from the joint's pivot and
/// the pole body's centre).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Post {
    /// +0x10 / +0x20: AABB of the pivot and the tip.
    pub low: V4,
    pub high: V4,
    /// +0x30: the joint's world point.
    pub pivot: V4,
    /// +0x40: pivot + 2 x (centre - pivot).
    pub tip: V4,
    /// +0x50: the pole body's centre.
    pub centre: V4,
    /// +0x60: unit pivot-to-centre direction.
    pub direction: V4,
    /// +0x70: |centre - pivot|, the segment's half length.
    pub length: f32,
    /// +0x74: set when a push moved the post.
    pub hit: bool,
}

/// An oriented box: three axis rows and the centre row (a row-vector
/// matrix), and its half extents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Box {
    pub axes: [V4; 3],
    pub centre: V4,
    pub half: V4,
}

/// Horizontal sum of the lane products in the SSE order (p3 + p2) + (p1 + p0).
fn dot(a: V4, b: V4) -> f32 {
    (a[3] * b[3] + a[2] * b[2]) + (a[1] * b[1] + a[0] * b[0])
}

fn sub(a: V4, b: V4) -> V4 {
    std::array::from_fn(|k| a[k] - b[k])
}

/// 0x67C200: the cross product, lane 3 zero.
fn cross(a: V4, b: V4) -> V4 {
    [
        a[1] * b[2] - a[2] * b[1],
        b[0] * a[2] - b[2] * a[0],
        b[1] * a[0] - a[1] * b[0],
        0.,
    ]
}

/// RSQRTPS with one Newton step towards the square root; zero stays zero.
fn root(n: f32) -> f32 {
    if n == 0. {
        return 0.;
    }
    let r = rsqrt(n);
    let s = r * n;
    (1. - s * r) * s * 0.5 + s
}

/// RCPPS with one Newton step, applied to `v / d`.
fn divide(v: V4, d: f32) -> V4 {
    let q = rcp(d);
    std::array::from_fn(|k| {
        let x = q * v[k];
        (1. - q * d) * x + x
    })
}

/// 0x7D8690: separation of [lo, hi] and [-r, r]; the smaller push out when
/// they overlap.
fn interval(lo: f32, hi: f32, low: f32, high: f32) -> Option<f32> {
    if lo <= high && low <= hi {
        Some(if (lo - high).abs() < (hi - low).abs() {
            lo - high
        } else {
            hi - low
        })
    } else {
        None
    }
}

/// 0x7BBB70: the segment (centre, direction, half length) against the box
/// over the box's three axes and their cross products with the segment;
/// on overlap the push of least magnitude along its axis.
pub fn penetration(post: &Post, b: &Box) -> Option<V4> {
    let d = sub(post.centre, b.centre);
    let mut depth = [0f32; 6];
    for (k, &axis) in b.axes.iter().enumerate() {
        let distance = dot(axis, d);
        let reach = dot(axis, post.direction).abs() * post.length;
        let (lo, hi) = (distance - reach, distance + reach);
        let (h, low) = (b.half[k], -b.half[k]);
        if h < lo || hi < low {
            return None;
        }
        let (a, c) = (hi - low, lo - h);
        depth[k] = if a.abs() <= c.abs() { a } else { c };
    }
    let mut axes = [[0f32; 4]; 3];
    for k in 0..3 {
        let c = cross(b.axes[k], post.direction);
        axes[k] = c;
        let n = (c[3] * c[3] + c[2] * c[2]) + (c[1] * c[1] + c[0] * c[0]);
        let length = root(n);
        if length <= f32::from_bits(0x3727_c5ac) {
            depth[3 + k] = depth[k] * 2.;
            continue;
        }
        let axis = divide(c, length);
        axes[k] = axis;
        let distance = dot(axis, d);
        let reach = dot(axis, post.direction).abs() * post.length;
        let e = [
            dot(axis, b.axes[0]),
            dot(axis, b.axes[1]),
            dot(axis, b.axes[2]),
        ];
        let radius = e[2].abs() * b.half[2] + b.half[0] * e[0].abs() + b.half[1] * e[1].abs();
        depth[3 + k] = interval(distance - reach, distance + reach, -radius, radius)?;
    }
    let mut best = depth[0];
    let mut index = usize::from(depth[1].abs() < depth[0].abs());
    if depth[1].abs() < depth[0].abs() {
        best = depth[1];
    }
    for (k, value) in depth.iter().enumerate().take(5).skip(2) {
        if value.abs() < best.abs() {
            index = k;
            best = *value;
        }
    }
    if best.abs() <= depth[5].abs() {
        depth[5] = best;
        if index < 3 {
            let s = -best;
            return Some(b.axes[index].map(|x| s * x));
        }
    } else {
        index = 5;
    }
    let s = -depth[5];
    Some(axes[index - 3].map(|x| s * x))
}

/// 0x7BC370: the closest points of the segment `a`..`b` and the box (on the
/// segment, on the box). In the box frame each axis is reflected so the
/// segment runs non-negative along it and classified against the faces;
/// the distance is a piecewise quadratic in the segment parameter, walked
/// from 0 through the face crossings until its slope turns non-negative.
pub fn closest(a: V4, b: V4, shape: &Box) -> (V4, V4) {
    let to_box = |v: V4| {
        [
            dot(v, shape.axes[0]),
            dot(v, shape.axes[1]),
            dot(v, shape.axes[2]),
        ]
    };
    let offset = sub(a, shape.centre);
    let segment = sub(b, a);
    let mut p = to_box(offset);
    let mut d = to_box(segment);
    let square = d.map(|x| x * x);
    let mut sign = [1f32; 3];
    // Face class per axis: -1 below the low face, 0 inside, 1 above the
    // high face; `t` the parameter of the next face crossing.
    let mut class = [0i8; 3];
    let mut t = [0f32; 3];
    let half = shape.half;
    for i in 0..3 {
        if d[i] < 0. {
            p[i] = -p[i];
            d[i] = -d[i];
            sign[i] = -1.;
        }
        t[i] = if d[i] <= 0. {
            class[i] = 0;
            2.
        } else if -half[i] <= p[i] {
            class[i] = if p[i] <= half[i] { 0 } else { 1 };
            (half[i] - p[i]) / d[i]
        } else {
            class[i] = -1;
            (-half[i] - p[i]) / d[i]
        };
    }
    let weight = |class: &[i8; 3]| -> [f32; 3] {
        std::array::from_fn(|i| if class[i] == 0 { 0. } else { square[i] })
    };
    let c = weight(&class);
    let mut slope = ((-0. - c[0] * t[0]) - c[1] * t[1]) - c[2] * t[2];
    let mut s = 0f32;
    if slope < 0. {
        let mut found = false;
        loop {
            let mut next = 1f32;
            if s < t[0] && t[0] < 1. {
                next = t[0];
            }
            if s < t[1] && t[1] < 1. && t[1] < next {
                next = t[1];
            }
            if s < t[2] && t[2] < 1. && t[2] < next {
                next = t[2];
            }
            let c = weight(&class);
            let at = (next - t[2]) * c[2] + ((next - t[1]) * c[1] + (next - t[0]) * c[0]);
            if at < 0. {
                for j in 0..3 {
                    if t[j] == next {
                        class[j] += 1;
                        t[j] = (half[j] - p[j]) / d[j];
                    }
                }
                s = next;
                slope = at;
            } else {
                s -= slope / ((at - slope) / (next - s));
                found = true;
            }
            if 1. <= s {
                if !found {
                    s = 1.;
                }
                break;
            }
            if found {
                break;
            }
        }
    }
    let on_segment = std::array::from_fn(|k| s * segment[k] + a[k]);
    let mut q = [0f32; 4];
    q[3] = 1.;
    for i in 0..3 {
        let x = (d[i] * s + p[i]) * sign[i];
        q[i] = if -half[i] <= x {
            if half[i] < x { half[i] } else { x }
        } else {
            -half[i]
        };
    }
    let [r0, r1, r2] = shape.axes;
    let r3 = shape.centre;
    let on_box =
        std::array::from_fn(|k| (q[2] * r2[k] + q[0] * r0[k]) + (q[1] * r1[k] + q[3] * r3[k]));
    (on_segment, on_box)
}

/// 0x7BB910: the post from the joint's world point (0xA7E2F0) and the pole
/// body's centre (0xA69880): tip, half length, direction and the AABB of
/// pivot and tip ([D]; its inputs come from the world, so it is not in the
/// in-process probe).
pub fn refresh(post: &mut Post, pivot: V4, centre: V4) {
    post.centre = centre;
    post.pivot = pivot;
    let d = sub(centre, pivot);
    post.tip = std::array::from_fn(|k| 2. * d[k] + pivot[k]);
    post.length = root(dot(d, d));
    post.direction = divide(d, post.length);
    // MINPS/MAXPS keep the second operand unless the first is strictly
    // smaller/larger.
    post.low = std::array::from_fn(|k| {
        if pivot[k] < post.tip[k] {
            pivot[k]
        } else {
            post.tip[k]
        }
    });
    post.high = std::array::from_fn(|k| {
        if pivot[k] > post.tip[k] {
            pivot[k]
        } else {
            post.tip[k]
        }
    });
}

/// What a car's sweep did to a post (0x7BD240 returns 1 when the post was
/// touched; the caller then sends the car its 1e-6 contact).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// The unit rotation axis (old direction x new direction) and the cosine
    /// of the turn, when the post turned by more than acos(0.99999). The
    /// caller turns the pole body about the pivot with [`turn_body`] and
    /// zeroes its velocities.
    pub turn: Option<(V4, f32)>,
}

/// 0x7BD240 without the body rotation [D, not probed]: the car box from
/// `start` (its centre a tick ago) to `shape.centre`, one push per 0.3 m of
/// motion and the end position, after the AABB test 0x7D8700 of the post
/// against the car's swept bounds `bounds` (low, high).
// The negated comparisons keep the original's unordered (NaN) outcome.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn sweep(post: &mut Post, shape: &Box, start: V4, bounds: [V4; 2]) -> Option<Touch> {
    let overlap = (0..3).all(|k| !(post.high[k] < bounds[0][k]) && !(bounds[1][k] < post.low[k]));
    if !overlap {
        return None;
    }
    let old = post.direction;
    post.hit = false;
    let d = sub(shape.centre, start);
    // x87 FISTP of |d| x -10/3 (round to nearest even), negated: the steps.
    let steps = -((root(dot(d, d)) * f32::from_bits(0xc055_5555)).round_ties_even() as i64);
    let mut step = *shape;
    for i in 0..=steps.max(0) {
        step.centre = if i == steps {
            shape.centre
        } else {
            let f = i as f32 / steps as f32;
            std::array::from_fn(|k| f * d[k] + start[k])
        };
        push(post, &step);
    }
    if !post.hit {
        return None;
    }
    post.hit = false;
    let new = post.direction;
    let cosine = dot(old, new);
    let turn = (cosine < f32::from_bits(0x3f7f_ff58)).then(|| {
        let axis = cross(old, new);
        let n = dot(axis, axis);
        let r = rsqrt(n);
        let scale = (1. - r * n * r) * r * 0.5 + r;
        (axis.map(|x| scale * x), cosine)
    });
    Some(Touch { turn })
}

/// 0xBF4067 as 0x7BD240 calls it: the CRT acos of the cosine widened to a
/// double (CVTSS2SD), narrowed back (CVTSD2SS).
pub fn angle(cosine: f32) -> f32 {
    (f64::from(cosine)).sim_acos() as f32
}

/// 0x772670: the rotation by `angle` about the unit `axis` as row-vector
/// matrix rows. Sine and cosine come from one quadrant reduction
/// (n = trunc(angle x 2/pi +- 0.5), two-part pi/2) and two polynomials; the
/// rows are (axis_i axis_j)(1 - cos) plus the cosine or the signed sine.
pub fn axis_angle(angle: f32, axis: V4) -> [V4; 4] {
    let q = angle * f32::from_bits(0x3f22_f983);
    // CVTTPS2DQ: out of range or NaN gives the integer indefinite.
    let rounded = q + 0.5f32.copysign(q);
    let n = if rounded.abs() < 2_147_483_648. {
        rounded as i32
    } else {
        i32::MIN
    };
    let nf = n as f32;
    let r = (angle - nf * f32::from_bits(0x3fc9_0fda)) - nf * f32::from_bits(0x33a2_2169);
    let r2 = r * r;
    let cos = ((f32::from_bits(0xbab2_4993) * r2 + f32::from_bits(0x3d2a_a036)) * r2
        + f32::from_bits(0xbeff_ffdf))
        * r2
        + 1.;
    let sin = ((f32::from_bits(0xb94c_8c6e) * r2 + f32::from_bits(0x3c08_8342)) * r2
        + f32::from_bits(0xbe2a_aaa1))
        * (r * r2)
        + r;
    let m = n & 3;
    let a = if m & 1 == 0 { sin } else { cos };
    let b = if (m + 1) & 1 == 0 { sin } else { cos };
    let c = if (m + 1) & 2 == 0 { b } else { -b };
    let s = if m & 2 == 0 { a } else { -a };
    let t = 1. - c;
    let [x, y, z, _] = axis;
    let v = [x, y, z, 0.];
    let (sx, sy, sz) = (s * x, s * y, s * z);
    let row = |w: f32, base: V4| -> V4 { std::array::from_fn(|k| base[k] + w * v[k] * t) };
    [
        row(x, [c, sz, -sy, 0.]),
        row(y, [-sz, c, sx, 0.]),
        row(z, [sy, -sx, c, 0.]),
        [0., 0., 0., 1.],
    ]
}

/// 0x7BD240's turn of the pole body (rows, translation last) about the
/// pivot: the matrix times the rotation by acos(`cosine`) about `axis`; the
/// translation turns about the pivot.
pub fn turn_body(matrix: [V4; 4], pivot: V4, axis: V4, cosine: f32) -> [V4; 4] {
    let r = axis_angle(angle(cosine), axis);
    let turn = |m: V4| -> V4 {
        std::array::from_fn(|k| {
            (m[3] * r[3][k] + m[1] * r[1][k]) + (m[2] * r[2][k] + m[0] * r[0][k])
        })
    };
    let moved = turn(sub(matrix[3], pivot));
    [
        turn(matrix[0]),
        turn(matrix[1]),
        turn(matrix[2]),
        std::array::from_fn(|k| pivot[k] + moved[k]),
    ]
}

/// 0xA7E2F0 -> 0xAEFE20 for a post joint without a B body: the joint's A
/// anchor (+0xA0) through A's centre matrix (+0x190), (w r3 + y r1) +
/// (z r2 + x r0). With a B body and joint byte +0xC set it would return the
/// B anchor (+0xF0) unchanged; the port's post joints hold the static base
/// as the world's fixed object [I].
pub fn pivot(anchor: V4, centre: [V4; 4]) -> V4 {
    let [x, y, z, w] = anchor;
    std::array::from_fn(|k| {
        (w * centre[3][k] + y * centre[1][k]) + (z * centre[2][k] + x * centre[0][k])
    })
}

/// 0x7C4830: the AABB of a car's oriented box, |axes| x half extents about
/// its centre, grown along minus the car's motion this tick to cover the
/// box a tick ago [D; the growth's lane assembly is 0x4B1C40, read as a
/// per-axis union].
pub fn swept_bounds(shape: &Box, motion: V4) -> [V4; 2] {
    let [r0, r1, r2] = shape.axes;
    let h = shape.half;
    let e: V4 = std::array::from_fn(|k| {
        if k == 3 {
            0.
        } else {
            ((r0[k] * h[0]).abs() + (r1[k] * h[1]).abs()) + (r2[k] * h[2]).abs()
        }
    });
    let c = shape.centre;
    let mut low: V4 = std::array::from_fn(|k| c[k] - e[k]);
    let mut high: V4 = std::array::from_fn(|k| c[k] + e[k]);
    for k in 0..3 {
        let back = -motion[k];
        if back <= 0. {
            low[k] += back;
        } else {
            high[k] += back;
        }
    }
    [low, high]
}

/// 0xA69780 -> 0xB12910, then 0xA69840 / 0xA69860: set a body's centre
/// matrix (+0x190; rows' W cleared, position W one), republish it (+0x1D0
/// and the derived +0xD0/+0x110, as `continuous::apply`), and zero its linear
/// (+0x220) and angular (+0x210) velocity.
pub fn place(body: &mut contact_groups::Body, mut centre: [V4; 4]) -> Result<(), Error> {
    for row in &mut centre[..3] {
        row[3] = 0.;
    }
    centre[3][3] = 1.;
    let read = |body: &contact_groups::Body, o: usize| -> [V4; 4] {
        std::array::from_fn(|r| std::array::from_fn(|c| f32::from_bits(body[o / 4 + r * 4 + c])))
    };
    let offset = std::array::from_fn(|k| f32::from_bits(body[0x230 / 4 + k]));
    let out = crate::physical_pose::publish(centre, offset, [read(body, 0x90), read(body, 0x150)], &[])?;
    for (o, m) in [(0x190, out.corrected), (0x1d0, out.published), (0xd0, out.derived[0]), (0x110, out.derived[1])] {
        for (i, v) in m.iter().flatten().enumerate() {
            body[o / 4 + i] = v.to_bits();
        }
    }
    body[0x210 / 4..0x230 / 4].fill(0);
    Ok(())
}

/// 0x7BCDA0: push the post out of the box, at most three passes; each turns
/// the post about its pivot towards the box point nearest its pushed copy.
pub fn push(post: &mut Post, shape: &Box) {
    for _ in 0..3 {
        let Some(v) = penetration(post, shape) else {
            return;
        };
        let a = std::array::from_fn(|k| 2. * v[k] + post.pivot[k]);
        let b = std::array::from_fn(|k| 2. * v[k] + post.tip[k]);
        let (on_segment, on_box) = closest(a, b, shape);
        let moved = sub(a, on_segment);
        if root(dot(moved, moved)) < f32::from_bits(0x3dcc_cccd) {
            return;
        }
        let v = sub(on_box, post.pivot);
        let n = dot(v, v);
        if root(n) < f32::from_bits(0x3727_c5ac) {
            return;
        }
        let r = rsqrt(n);
        let scale = (1. - r * n * r) * r * 0.5 + r;
        post.direction = v.map(|x| scale * x);
        let length = post.length;
        post.centre = std::array::from_fn(|k| length * post.direction[k] + post.pivot[k]);
        post.tip = std::array::from_fn(|k| length * post.direction[k] * 2. + post.pivot[k]);
        post.hit = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upright() -> Post {
        // A flag pole: pivot on the ground, centre 1.465 m up.
        let length = 1.465;
        Post {
            low: [0., 0., 0., 0.],
            high: [0., 2. * length, 0., 0.],
            pivot: [0., 0., 0., 1.],
            tip: [0., 2. * length, 0., 1.],
            centre: [0., length, 0., 1.],
            direction: [0., 1., 0., 0.],
            length,
            hit: false,
        }
    }

    fn car(x: f32) -> Box {
        Box {
            axes: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
            centre: [x, 0.9, 0., 1.],
            half: [2.2, 0.6, 0.9, 0.],
        }
    }

    #[test]
    fn a_box_clear_of_the_pole_leaves_it() {
        let mut post = upright();
        assert!(penetration(&post, &car(3.)).is_none());
        push(&mut post, &car(3.));
        assert_eq!(post, upright());
    }

    #[test]
    fn a_box_over_the_pole_bends_it_away_about_the_pivot() {
        let mut post = upright();
        // The car's nose 0.4 m past the pole along +x, its floor 0.3 m up.
        let shape = car(-1.8);
        assert!(penetration(&post, &shape).is_some());
        push(&mut post, &shape);
        assert!(post.hit);
        assert_eq!(post.pivot, upright().pivot);
        // Still unit length and pointing up, now leaning along the push.
        let d = post.direction;
        assert!((d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - 1.).abs() < 1e-3);
        assert!(d[1] > 0. && d[0].abs() > 0.1, "{d:?}");
        for (c, x) in post.centre.iter().zip(d).take(3) {
            assert!((c - post.length * x).abs() < 1e-5);
        }
    }

    #[test]
    fn a_car_sweeping_through_the_pole_turns_it_about_the_vertical_plane() {
        let mut post = upright();
        let shape = car(-1.8);
        let start = [-3.3, 0.9, 0., 1.];
        let bounds = [[-5.5, 0.3, -0.9, 0.], [0.4, 1.5, 0.9, 0.]];
        let touch = sweep(&mut post, &shape, start, bounds).expect("touched");
        let (axis, cosine) = touch.turn.expect("turned");
        // Pushed along +x: the turn is about the z axis.
        assert!(
            axis[2].abs() > 0.99 && cosine < 0.99999,
            "{axis:?} {cosine}"
        );
        assert!(!post.hit);
        // A car well clear of the pole's bounds is not swept at all.
        let mut clear = upright();
        let far = [[10., 0.3, 10., 0.], [12., 1.5, 12., 0.]];
        assert!(sweep(&mut clear, &car(11.), [11., 0.9, 0., 1.], far).is_none());
        // The pole body turns about the pivot: its centre lands on the new
        // direction at the old distance.
        let body = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 1.5, 0., 1.],
        ];
        let turned = turn_body(body, [0., 0., 0., 1.], axis, cosine);
        for k in 0..3 {
            assert!(
                (turned[3][k] - 1.5 * post.direction[k]).abs() < 1e-4,
                "{turned:?} {post:?}"
            );
        }
        assert!((turned[1][0] - post.direction[0]).abs() < 1e-4 && turned[3][3] == 1.);
    }

    #[test]
    fn the_axis_angle_matrix_turns_rows_right_handed() {
        // +y about +z by a quarter turn goes to -x; the reduction keeps the
        // quadrants exact enough past 2 pi.
        for (angle, turns) in [
            (std::f32::consts::FRAC_PI_2, 0.),
            (0.3, 0.),
            (0.3 + std::f32::consts::TAU, 1.),
        ] {
            let r = axis_angle(angle, [0., 0., 1., 0.]);
            let a = angle - turns * std::f32::consts::TAU;
            assert!(
                (r[1][0] + a.sim_sin()).abs() < 1e-5 && (r[1][1] - a.sim_cos()).abs() < 1e-5,
                "{r:?}"
            );
            assert!(
                (r[0][1] - a.sim_sin()).abs() < 1e-5
                    && (r[2][2] - 1.).abs() < 1e-6
                    && r[3] == [0., 0., 0., 1.]
            );
        }
        assert_eq!(angle(1.), 0.);
    }

    #[test]
    fn the_refresh_rebuilds_the_post_from_pivot_and_centre() {
        let mut post = Post::default();
        let pivot = [1., 0.08, -2., 1.];
        refresh(&mut post, pivot, [1.5, 1.08, -2., 1.]);
        let expected = 1.25f32.sqrt();
        assert!((post.length - expected).abs() < 1e-6);
        assert!((post.direction[0] - 0.5 / expected).abs() < 1e-6);
        assert!((post.direction[1] - 1. / expected).abs() < 1e-6);
        assert_eq!(post.tip, [2., 2.08, -2., 1.]);
        assert_eq!(post.low, pivot);
        assert_eq!(post.high, post.tip);
    }

    #[test]
    fn the_closest_points_of_a_segment_through_a_box_meet() {
        let (on_segment, on_box) = closest([-5., 0.9, 0., 1.], [5., 0.9, 0., 1.], &car(0.));
        for k in 0..3 {
            assert!(
                (on_segment[k] - on_box[k]).abs() < 1e-5,
                "{on_segment:?} {on_box:?}"
            );
        }
    }
}
