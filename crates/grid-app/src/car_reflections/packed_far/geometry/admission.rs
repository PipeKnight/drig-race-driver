use bevy::math::Vec3;
use grid_formats::track_visibility::Bounds;

pub(super) const FACE_SLOTS: usize = 12;

pub(super) fn face_slot(near: bool, face: usize) -> usize {
    usize::from(near) * 6 + face
}

/// The cube's visibility frustum uses its own far bound and no raster
/// half-pixel translation. Depth is along the face axis, not radial.
#[derive(Clone, Copy)]
pub(super) struct FaceCull {
    pub(super) eye: Vec3,
    sides: [Vec3; 4],
    forward: Vec3,
    near: f32,
    far: f32,
}

impl FaceCull {
    pub(super) fn new(
        eye: Vec3,
        (right, up, forward): (Vec3, Vec3, Vec3),
        near: f32,
        far: f32,
    ) -> Self {
        Self {
            eye,
            sides: [forward + right, forward - right, forward + up, forward - up],
            forward,
            near,
            far,
        }
    }

    pub(super) fn intersects(self, min: Vec3, max: Vec3) -> bool {
        let min = min - self.eye;
        let max = max - self.eye;
        let support = |normal: Vec3| Vec3::select(normal.cmplt(Vec3::ZERO), min, max).dot(normal);
        self.sides.into_iter().all(|side| support(side) >= 0.)
            && support(self.forward) >= self.near
            && support(-self.forward) >= -self.far
    }

    pub(super) fn extended_to(self, range: f32) -> Self {
        Self {
            far: self.far.max(range),
            ..self
        }
    }

    pub(super) fn accepts(self, bounds: Bounds, min_size: f32) -> bool {
        let min = Vec3::from_array(bounds.min);
        let max = Vec3::from_array(bounds.max);
        self.intersects(min, max)
            && (min_size == 0.
                || (max - min).element_sum() > min_size * self.eye.distance((min + max) * 0.5))
    }
}
