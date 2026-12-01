//! Orbit viewer camera moved out of main.rs (FIDELITY_BACKLOG row 143).

use super::*;

#[derive(Resource, Clone)]
pub(crate) struct Orbit {
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) distance: f32,
    pub(crate) target: Vec3,
    pub(crate) scale: f32,
}

#[derive(Resource)]
pub(crate) struct InitialOrbit(pub(crate) Orbit);

pub(crate) fn camera_transform(orbit: &Orbit) -> Transform {
    let target = orbit.target;
    let offset = Vec3::new(
        orbit.yaw.sin() * orbit.pitch.cos(),
        orbit.pitch.sin(),
        orbit.yaw.cos() * orbit.pitch.cos(),
    ) * orbit.distance;
    Transform::from_translation(target + offset).looking_at(target, Vec3::Y)
}

pub(crate) fn update_orbit(
    input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut orbit: ResMut<Orbit>,
    mut camera: Single<&mut Transform, With<ViewerCamera>>,
    mut exit: MessageWriter<AppExit>,
    initial: Res<InitialOrbit>,
) {
    let dt = time.delta_secs().min(0.1);
    let speed = dt
        * orbit.scale.clamp(1.0, 80.0)
        * if input.pressed(KeyCode::ShiftLeft) || input.pressed(KeyCode::ShiftRight) {
            5.0
        } else {
            1.0
        };
    let forward = *camera.forward();
    let right = *camera.right();
    if input.pressed(KeyCode::KeyW) {
        orbit.target += forward * speed;
    }
    if input.pressed(KeyCode::KeyS) {
        orbit.target -= forward * speed;
    }
    if input.pressed(KeyCode::KeyD) {
        orbit.target += right * speed;
    }
    if input.pressed(KeyCode::KeyA) {
        orbit.target -= right * speed;
    }
    if input.pressed(KeyCode::KeyE) {
        orbit.target.y += speed;
    }
    if input.pressed(KeyCode::KeyQ) {
        orbit.target.y -= speed;
    }
    if input.pressed(KeyCode::ArrowLeft) {
        orbit.yaw -= dt;
    }
    if input.pressed(KeyCode::ArrowRight) {
        orbit.yaw += dt;
    }
    if input.pressed(KeyCode::ArrowUp) {
        orbit.pitch += dt;
    }
    if input.pressed(KeyCode::ArrowDown) {
        orbit.pitch -= dt;
    }
    if input.pressed(KeyCode::PageUp) {
        orbit.distance -= dt * orbit.scale;
    }
    if input.pressed(KeyCode::PageDown) {
        orbit.distance += dt * orbit.scale;
    }
    orbit.pitch = orbit.pitch.clamp(-0.1, 1.4);
    orbit.distance = orbit.distance.clamp(orbit.scale * 0.5, orbit.scale * 8.0);
    if input.just_pressed(KeyCode::Home) {
        *orbit = initial.0.clone();
    }
    if input.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    **camera = camera_transform(&orbit);
}
