//! Reflection height selection from the source camera feeder.
//!
//! The caller supplies presentation-time wheel candidates and the camera's
//! runtime identity. A transient missing hit must not retry a stationary
//! camera every frame: the native feeder only probes on camera changes.

#[derive(Default)]
pub(super) struct Plane {
    camera: Option<u64>,
    cached: Option<f32>,
}

pub(super) struct WheelBottom {
    pub height: f32,
    pub has_contact: bool,
    pub deflated: bool,
    pub detached: bool,
}

/// Read the same contact filter and local wheel-bottom point used by
/// the source feeder. `pose` is the published column-major body pose.
pub(super) fn vehicle_wheels(words: &[u32], pose: &[f32; 16]) -> impl Iterator<Item = WheelBottom> {
    let wheel_count = words.get(0x1620 / 4).copied().unwrap_or(0).min(4);
    let float = |offset: usize| words.get(offset / 4).copied().map(f32::from_bits);
    let flag = |offset: usize| {
        words
            .get(offset / 4)
            .map(|word| word.to_le_bytes()[offset % 4] != 0)
    };
    (0..wheel_count as usize).filter_map(move |index| {
        let wheel = 0x1990 + index * 0x150;
        let x = float(wheel)?;
        let y = float(wheel + 4)? + float(wheel + 0x40)? - float(wheel + 0xe0)?;
        let z = float(wheel + 8)?;
        let w = float(wheel + 12)?;
        Some(WheelBottom {
            height: w * pose[13] + y * pose[5] + z * pose[9] + x * pose[1],
            has_contact: *words.get((wheel + 0xc0) / 4)? != 0,
            deflated: flag(0x22e0 + index)?,
            detached: flag(0x22e4 + index)?,
        })
    })
}

pub(super) fn live_height(
    wheels: impl IntoIterator<Item = WheelBottom>,
    terrain_height: impl FnOnce() -> Option<f32>,
) -> f32 {
    let mut total = 0.0;
    let mut count = 0;
    for wheel in wheels {
        if wheel.has_contact && !wheel.deflated && !wheel.detached && wheel.height.is_finite() {
            total += wheel.height;
            count += 1;
        }
    }
    if count > 0 {
        total / count as f32
    } else {
        terrain_height()
            .filter(|height| height.is_finite())
            .unwrap_or(0.0)
    }
}

/// When no contact wheel qualifies, the source tests a world-aligned segment
/// through the focus X/Z. Its endpoints are absolute heights.
pub(super) fn terrain_segment(focus: [f32; 3]) -> [[f32; 4]; 2] {
    let [x, _, z] = focus;
    [[x, 10_000.0, z, 1.0], [x, -10_000.0, z, 1.0]]
}

impl Plane {
    /// `static_trackside` denotes the eligible type-2 `Static` camera.
    /// Returned lanes are the selected height and live minus selected.
    pub(super) fn select(
        &mut self,
        camera: u64,
        static_trackside: bool,
        live: f32,
        hit_height: impl FnOnce() -> Option<f32>,
    ) -> [f32; 2] {
        if self.camera != Some(camera) {
            self.camera = Some(camera);
            self.cached = if static_trackside {
                hit_height()
                    .filter(|hit| hit.is_finite())
                    .map(|hit| live.min(hit))
            } else {
                None
            };
        }
        let selected = if static_trackside {
            self.cached.unwrap_or(live)
        } else {
            live
        };
        [selected, live - selected]
    }
}

/// Bottom-centre look ray of a camera with the source's orthonormal basis.
pub(super) fn sight_target(eye: [f32; 3], forward: [f32; 3], up: [f32; 3], fov: f32) -> [f32; 3] {
    let (sin, cos) = (0.5 * fov).sin_cos();
    std::array::from_fn(|axis| eye[axis] + 40.0 * (forward[axis] * cos - up[axis] * sin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_only_an_eligible_hit_from_a_new_camera() {
        let mut plane = Plane::default();
        let no_query = || panic!("the same camera must not start a new ray");
        assert_eq!(plane.select(10, false, 32.0, no_query), [32.0, 0.0]);
        assert_eq!(plane.select(11, true, 32.0, || Some(30.0)), [30.0, 2.0]);
        assert_eq!(plane.select(11, true, 31.0, no_query), [30.0, 1.0]);
        assert_eq!(plane.select(12, true, 32.0, || Some(34.0)), [32.0, 0.0]);
        assert_eq!(plane.select(13, true, 34.0, || None), [34.0, 0.0]);
        assert_eq!(plane.select(13, true, 35.0, no_query), [35.0, 0.0]);
        assert_eq!(plane.select(10, false, 28.0, no_query), [28.0, 0.0]);
        assert_eq!(plane.select(11, true, 33.0, || Some(31.0)), [31.0, 2.0]);
    }

    #[test]
    fn ignores_ineligible_wheels_and_only_queries_terrain_without_a_wheel() {
        let sample = |height, has_contact, deflated, detached| WheelBottom {
            height,
            has_contact,
            deflated,
            detached,
        };
        let wheels = [
            sample(30.0, true, false, false),
            sample(32.0, true, false, false),
            sample(20.0, true, true, false),
            sample(20.0, true, false, true),
        ];
        assert_eq!(live_height(wheels, || panic!("wheels were eligible")), 31.0);
        assert_eq!(
            live_height([sample(20.0, false, false, false)], || Some(19.0)),
            19.0
        );
        assert_eq!(live_height([], || None), 0.0);
    }

    #[test]
    fn sight_ray_uses_vertical_fov_and_camera_up() {
        let target = sight_target(
            [4.0, 32.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            std::f32::consts::FRAC_PI_3,
        );
        assert!((target[0] - 38.641_018).abs() < 0.00001);
        assert!((target[1] - 12.0).abs() < 0.00001);
        assert_eq!(target[2], 1.0);
    }

    #[test]
    fn terrain_segment_does_not_depend_on_the_focus_height() {
        let expected = [[3.5, 10_000.0, -22.0, 1.0], [3.5, -10_000.0, -22.0, 1.0]];
        assert_eq!(terrain_segment([3.5, 32.0, -22.0]), expected);
        assert_eq!(terrain_segment([3.5, -400.0, -22.0]), expected);
    }

    #[test]
    fn body_pose_applies_local_suspension_travel_before_the_radius() {
        let mut words = [0u32; 0x22e8 / 4];
        words[0x1620 / 4] = 4;
        words[0x22e0 / 4] = u32::from_le_bytes([0, 0, 1, 0]);
        words[0x22e4 / 4] = u32::from_le_bytes([0, 0, 0, 1]);
        for (index, x) in [2.0_f32, 4.0, 6.0, 8.0].into_iter().enumerate() {
            let wheel = 0x1990 + index * 0x150;
            for (offset, value) in [(0, x), (4, 1.0), (12, 1.0), (0x40, 0.125), (0xe0, 0.375)] {
                words[(wheel + offset) / 4] = value.to_bits();
            }
            words[(wheel + 0xc0) / 4] = 1;
        }
        let mut pose = [0.0; 16];
        pose[1] = 0.6;
        pose[5] = 0.8;
        pose[13] = 31.0;
        let live = live_height(vehicle_wheels(&words, &pose), || None);
        assert!((live - 33.4).abs() < 0.00001);
    }
}
