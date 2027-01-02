//! Android tilt sensor (P11, docs/ANDROID.md "Controls").
//!
//! A thread with its own looper reads `TYPE_GAME_ROTATION_VECTOR` (gyroscope
//! and accelerometer, no magnetometer: Google's choice for games) at 100 Hz
//! through the NDK's ASensorManager, or the accelerometer when the phone has
//! no rotation vector. It stores the latest world-up vector for
//! `touch_controls`. The sensor runs while the player steers by tilt and the
//! app is in front; the thread starts when that is first so and ends with the
//! race.
use crate::tilt;
use crate::touch_controls::TiltReading;
use bevy::prelude::*;
use bevy::window::AppLifecycle;
use ndk_sys as ffi;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Resource)]
struct Sensor {
    /// The sensor should run. The thread ends once it alone holds this.
    wanted: Arc<AtomicBool>,
    started: bool,
    /// The app is in front.
    front: bool,
}

/// 100 Hz, within the 200 Hz allowed without the HIGH_SAMPLING_RATE_SENSORS
/// permission. AUTHORED.
const PERIOD_US: i32 = 10_000;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Rotation,
    Acceleration,
}

fn run(reading: TiltReading, wanted: Arc<AtomicBool>) -> Result<(), &'static str> {
    // SAFETY: plain NDK calls on this thread; every pointer is checked for
    // null before use, and the event buffer outlives each getEvents call.
    unsafe {
        let looper = ffi::ALooper_prepare(ffi::ALOOPER_PREPARE_ALLOW_NON_CALLBACKS as i32);
        if looper.is_null() {
            return Err("no looper");
        }
        let manager = ffi::ASensorManager_getInstanceForPackage(c"org.reassembly.grid".as_ptr());
        if manager.is_null() {
            return Err("no sensor manager");
        }
        let mut kind = Kind::Rotation;
        let mut sensor =
            ffi::ASensorManager_getDefaultSensor(manager, ffi::ASENSOR_TYPE_GAME_ROTATION_VECTOR);
        if sensor.is_null() {
            kind = Kind::Acceleration;
            sensor = ffi::ASensorManager_getDefaultSensor(manager, ffi::ASENSOR_TYPE_ACCELEROMETER);
        }
        if sensor.is_null() {
            return Err("no rotation vector or accelerometer");
        }
        let queue =
            ffi::ASensorManager_createEventQueue(manager, looper, 1, None, std::ptr::null_mut());
        if queue.is_null() {
            return Err("no event queue");
        }
        println!("drive_tilt sensor={kind:?} period_us={PERIOD_US}");
        let mut enabled = false;
        let mut events = [std::mem::zeroed::<ffi::ASensorEvent>(); 16];
        while Arc::strong_count(&wanted) > 1 {
            let want = wanted.load(Ordering::Relaxed);
            if want && !enabled {
                enabled = ffi::ASensorEventQueue_registerSensor(queue, sensor, PERIOD_US, 0) == 0;
            } else if !want && enabled {
                ffi::ASensorEventQueue_disableSensor(queue, sensor);
                enabled = false;
                if let Ok(mut latest) = reading.0.lock() {
                    *latest = None;
                }
            }
            ffi::ALooper_pollOnce(
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            let n = ffi::ASensorEventQueue_getEvents(queue, events.as_mut_ptr(), events.len());
            let Ok(n) = usize::try_from(n) else {
                continue;
            };
            let up = events[..n.min(events.len())].iter().rev().find_map(|e| {
                let d = e.__bindgen_anon_1.__bindgen_anon_1.data;
                match kind {
                    Kind::Rotation => {
                        // values[3] is cos(theta/2); derive it if missing.
                        let w = if d[3].is_finite() && d[3] != 0. {
                            d[3]
                        } else {
                            (1. - d[0] * d[0] - d[1] * d[1] - d[2] * d[2])
                                .max(0.)
                                .sqrt()
                        };
                        Some(tilt::up_from_rotation_vector(d[0], d[1], d[2], w))
                    }
                    Kind::Acceleration => tilt::up_from_acceleration([d[0], d[1], d[2]]),
                }
            });
            if let (Some(up), Ok(mut latest)) = (up, reading.0.lock()) {
                *latest = Some(up);
            }
        }
        if enabled {
            ffi::ASensorEventQueue_disableSensor(queue, sensor);
        }
        ffi::ASensorManager_destroyEventQueue(manager, queue);
    }
    Ok(())
}

/// Follows the way the player steers, which the pages change in a race.
fn follow(
    mut events: MessageReader<AppLifecycle>,
    mobile: Option<Res<crate::touch_controls::Mobile>>,
    reading: Res<TiltReading>,
    mut sensor: ResMut<Sensor>,
) {
    for event in events.read() {
        sensor.front = matches!(event, AppLifecycle::Running | AppLifecycle::WillResume);
    }
    let tilt = mobile.is_some_and(|m| m.tilt.is_some());
    let wanted = tilt && sensor.front;
    if sensor.wanted.swap(wanted, Ordering::Relaxed) != wanted
        && wanted
        && let Ok(mut latest) = reading.0.lock()
    {
        // How the phone was held when tilt steered last says nothing now.
        *latest = None;
    }
    if !wanted || sensor.started {
        return;
    }
    sensor.started = true;
    let (r, w) = (reading.clone(), sensor.wanted.clone());
    let spawned = std::thread::Builder::new().name("grid-tilt".into()).spawn(move || {
        if let Err(error) = run(r, w) {
            crate::android::log(true, &format!("drive_tilt unavailable: {error}"));
        }
    });
    if spawned.is_err() {
        crate::android::log(true, "drive_tilt unavailable: thread failed");
    }
}

pub fn install(app: &mut App) {
    app.init_resource::<TiltReading>()
        .insert_resource(Sensor { wanted: Arc::default(), started: false, front: true })
        .add_systems(PreUpdate, follow);
}
