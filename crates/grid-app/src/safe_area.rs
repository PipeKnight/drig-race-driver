//! The parts of the screen that a phone does not show: the camera cutout and
//! the rounded corners (row 647, docs/ANDROID.md "Controls"). From Android 15
//! on the window lies under them. `MainActivity` sends their places whenever
//! they change; the race HUD (hud_layout.rs) and the touch buttons
//! (touch_controls.rs) both keep clear of them. Pure logic besides [`install`].
use crate::touch_controls::Rect;
use bevy::prelude::*;

/// Free space between a cutout and a button, a share of the height.
const GAP: f32 = 0.01;
/// How far the buttons may move in from one side, a share of the width.
const MOST: f32 = 0.12;
const STEP: f32 = 0.0025;
/// What a rounded corner takes from a square one, by its radius: 1 - 1/sqrt 2.
const CORNER: f32 = 1. - std::f32::consts::FRAC_1_SQRT_2;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct SafeArea {
    /// Cutouts in shares of the window, y down.
    holes: Vec<Rect>,
    /// The corners' radii in shares of the window's height: top left, top
    /// right, bottom right, bottom left.
    corners: [f32; 4],
}

impl SafeArea {
    /// `x0,y0,x1,y1;...|r,r,r,r`: any number of cutouts, then the corners.
    pub fn parse(text: &str) -> Option<Self> {
        let (holes, corners) = text.split_once('|')?;
        let numbers = |list: &str| {
            let all: Option<Vec<f32>> = list.split(',').map(|n| n.trim().parse().ok().filter(|v| (0. ..=1.).contains(v))).collect();
            <[f32; 4]>::try_from(all?).ok()
        };
        let holes = holes.split(';').filter(|h| !h.is_empty()).map(|h| numbers(h).map(|[x0, y0, x1, y1]| Rect { x0, y0, x1, y1 }));
        Some(Self { holes: holes.collect::<Option<_>>()?, corners: numbers(corners)? })
    }

    /// How far the race HUD stays from the sides and from the top and bottom
    /// at least, in half screen heights. The HUD's margins are the same on
    /// both sides, so the larger one counts.
    pub fn keep(&self, aspect: f32) -> Vec2 {
        let corner = self.corners.into_iter().fold(0., f32::max) * CORNER * 2.;
        self.holes.iter().fold(Vec2::splat(corner), |keep, h| {
            // The edge it is at: the one it reaches the least far from.
            let side = h.x1.min(1. - h.x0) * 2. * aspect;
            let end = h.y1.min(1. - h.y0) * 2.;
            if side <= end { keep.max(Vec2::new(side, 0.)) } else { keep.max(Vec2::new(0., end)) }
        })
    }

    /// Nothing of the picture is under a cutout or outside a rounded corner.
    pub(crate) fn shows(&self, r: &Rect, aspect: f32) -> bool {
        let (gx, gy) = (GAP / aspect, GAP);
        let under = |h: &Rect| r.x0 < h.x1 + gx && h.x0 < r.x1 + gx && r.y0 < h.y1 + gy && h.y0 < r.y1 + gy;
        let ends = [(r.x0, r.y0), (1. - r.x1, r.y0), (1. - r.x1, 1. - r.y1), (r.x0, 1. - r.y1)];
        let cut = |((x, y), radius): (&(f32, f32), &f32)| {
            let (dx, dy) = (radius - x * aspect, radius - y);
            dx > 0. && dy > 0. && dx.hypot(dy) > *radius
        };
        !self.holes.iter().any(under) && !ends.iter().zip(&self.corners).any(cut)
    }

    /// The least the buttons have to move in from the left and from the right
    /// side, shares of the width, so that all their pictures show; `pictures`
    /// gives them for such a pair. As they are where nothing helps.
    pub fn sides(&self, aspect: f32, pictures: impl Fn((f32, f32)) -> Vec<Rect>) -> (f32, f32) {
        if self == &Self::default() {
            return (0., 0.);
        }
        let left = |r: &Rect| r.x0 + r.x1 < 1.;
        let clear = |sides, on_left| pictures(sides).iter().filter(|r| left(r) == on_left).all(|r| self.shows(r, aspect));
        let steps = || (0..=(MOST / STEP) as u16).map(|n| f32::from(n) * STEP);
        // One side moving in also draws the other side's pictures a little
        // back towards their edge, so both are looked for until neither moves.
        let (mut l, mut r) = (0., 0.);
        for _ in 0..4 {
            let old = (l, r);
            l = steps().find(|&n| n >= l && clear((n, r), true)).unwrap_or(0.);
            r = steps().find(|&n| n >= r && clear((l, n), false)).unwrap_or(0.);
            if (l, r) == old {
                break;
            }
        }
        (l, r)
    }
}

/// What `MainActivity` sent last, and whether it is new.
static SENT: std::sync::Mutex<(Option<SafeArea>, bool)> = std::sync::Mutex::new((None, false));

/// `MainActivity.nativeSafeArea` (UI thread).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_reassembly_grid_MainActivity_nativeSafeArea(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    text: jni::objects::JString,
) {
    let text: String = env.get_string(&text).map(Into::into).unwrap_or_default();
    let area = SafeArea::parse(&text);
    println!("safe_area {text} ok={}", area.is_some());
    if let (Some(area), Ok(mut sent)) = (area, SENT.lock()) {
        *sent = (Some(area), true);
    }
}

fn receive(mut area: ResMut<SafeArea>, mut started: Local<bool>) {
    let Ok(mut sent) = SENT.lock() else { return };
    // Every screen is an app of its own and takes the last one at its start.
    if (std::mem::take(&mut sent.1) || !*started)
        && let Some(new) = sent.0.clone()
    {
        area.set_if_neq(new);
    }
    *started = true;
}

/// Once per app, by whatever keeps clear of it. `GRID_SAFE_AREA` sets one for
/// pictures on a desktop.
pub fn install(app: &mut App) {
    if app.world().contains_resource::<SafeArea>() {
        return;
    }
    let area = crate::dev::var("GRID_SAFE_AREA").ok().and_then(|text| SafeArea::parse(&text));
    app.insert_resource(area.unwrap_or_default()).add_systems(First, receive);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hole at the left edge and corners as on a common 20:9 phone.
    const PHONE: &str = "0,0.45,0.045,0.55|0.09,0.09,0.09,0.09";

    #[test]
    fn the_activitys_text_is_read_or_refused() {
        let area = SafeArea::parse(PHONE).unwrap();
        assert_eq!((area.holes.len(), area.corners), (1, [0.09; 4]));
        assert_eq!(SafeArea::parse("|0,0,0,0"), Some(SafeArea::default()));
        for bad in ["", "0,0,0,0", "0,0,1|0,0,0,0", "a,0,0,0|0,0,0,0", "|0,0,0", "|0,0,0,NaN", "|0,0,0,-1"] {
            assert_eq!(SafeArea::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_hud_keeps_clear_of_the_edge_the_cutout_is_at() {
        let aspect = 20. / 9.;
        let keep = SafeArea::parse(PHONE).unwrap().keep(aspect);
        assert!((keep - Vec2::new(0.09 * aspect, 0.09 * CORNER * 2.)).abs().max_element() < 1e-5, "{keep}");
        let right = SafeArea::parse("0.955,0.45,1,0.55|0,0,0,0").unwrap().keep(aspect);
        assert!((right.x - 0.09 * aspect).abs() < 1e-5 && right.y == 0.);
        let top = SafeArea::parse("0.48,0,0.52,0.05|0,0,0,0").unwrap().keep(4. / 3.);
        assert!(top.x == 0. && (top.y - 0.1).abs() < 1e-5, "{top}");
        assert_eq!(SafeArea::default().keep(aspect), Vec2::ZERO);
    }

    #[test]
    fn a_picture_in_a_rounded_corner_is_cut() {
        let area = SafeArea::parse("|0.1,0.1,0.1,0.1").unwrap();
        let at = |x0: f32, y0: f32| area.shows(&Rect { x0, y0, x1: x0 + 0.1, y1: y0 + 0.1 }, 2.);
        assert!(!at(0., 0.) && !at(0.9, 0.9) && at(0., 0.5) && at(0.05, 0.) && at(0.02, 0.04));
    }
}
