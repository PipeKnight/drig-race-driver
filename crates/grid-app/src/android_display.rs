//! Android window, display and frame cap (F378, docs/ANDROID.md "Frame rate").
//!
//! Bevy's `Window` starts with the requested 1280 x 800 and scale factor 1;
//! on Android winit ignores the request, and the first phone log
//! (`frame_setup physical=1280x800 scale=1`) showed the resolution can stay
//! there, so the camera aspect and the render cap would follow a size the
//! screen does not have. This system makes the window follow the native
//! surface (`ANativeWindow` width/height) and the display density, and can
//! send the `[video] refresh_hz` hint through `ANativeWindow_setFrameRate`.
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

#[link(name = "nativewindow")]
unsafe extern "C" {
    /// API 30 (`android/native_window.h`).
    fn ANativeWindow_setFrameRate(
        window: *mut std::ffi::c_void,
        frame_rate: f32,
        compatibility: i8,
    ) -> i32;
}

/// `ANATIVEWINDOW_FRAME_RATE_COMPATIBILITY_DEFAULT`.
const COMPATIBILITY_DEFAULT: i8 = 0;

#[derive(Resource)]
pub struct Display {
    /// `[video] refresh_hz`.
    refresh_hz: Option<f32>,
    /// What Android is asked for: another rate than `refresh_hz` while a lower
    /// frame rate needs one (`refresh_pace::hint_hz`).
    hint_hz: Option<f32>,
    /// Native window the hint was last sent to.
    hinted: Option<usize>,
    /// A hint was sent, so `None` must be sent as 0 (no preference).
    sent: bool,
    /// The thermal governor's lower cap (thermal.rs, F935); the setting and
    /// the display hint stay as they are.
    thermal_hz: Option<f32>,
}

impl Display {
    /// The thermal governor's cap, `None` to lift it.
    pub fn set_thermal_cap(&mut self, hz: Option<f32>) {
        self.thermal_hz = hz;
    }

    /// A new rate from the Video screen; [`cap`] makes the hint of it.
    pub fn set_refresh(&mut self, hz: Option<f32>) {
        self.refresh_hz = hz;
    }
}

/// The window to the native surface's size and the display density. It counts
/// as changed only if it did change: Bevy goes through every setting of a
/// changed window.
fn fit(window: &mut Mut<Window>, w: i32, h: i32, scale: f32) {
    if w > 0
        && h > 0
        && (window.physical_width() != w as u32
            || window.physical_height() != h as u32
            || (window.scale_factor() - scale).abs() > 1e-3)
    {
        println!(
            "android_surface native={w}x{h} density_scale={scale} window_before={}x{} scale_before={}",
            window.physical_width(),
            window.physical_height(),
            window.scale_factor()
        );
        window.resolution.set_scale_factor(scale);
        window
            .resolution
            .set_physical_resolution(w as u32, h as u32);
    }
}

fn density_scale() -> f32 {
    bevy::android::ANDROID_APP
        .get()
        .and_then(|app| app.config().density())
        .map_or(1., |dpi| dpi as f32 / 160.)
}

/// The one-window host's window follows the native surface
/// (front_end_host.rs), without the refresh hint and the cap, which the
/// race's own [`install`] keeps.
pub fn follow(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let Some(app) = bevy::android::ANDROID_APP.get() else {
        return;
    };
    let Some(native) = app.native_window() else {
        return;
    };
    if let Ok(mut window) = windows.single_mut() {
        fit(&mut window, native.width(), native.height(), density_scale());
    }
}

fn update(mut display: ResMut<Display>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let Some(app) = bevy::android::ANDROID_APP.get() else {
        return;
    };
    let Some(native) = app.native_window() else {
        return;
    };
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    fit(&mut window, native.width(), native.height(), density_scale());
    let ptr = native.ptr().as_ptr();
    if (display.hint_hz.is_some() || display.sent) && display.hinted != Some(ptr as usize) {
        // 0 Hz clears an earlier hint (no preference).
        let hz = display.hint_hz.unwrap_or(0.);
        display.hinted = Some(ptr as usize);
        display.sent = display.hint_hz.is_some();
        // SAFETY: `native` keeps a reference to the window for this call.
        let result = unsafe { ANativeWindow_setFrameRate(ptr.cast(), hz, COMPATIBILITY_DEFAULT) };
        println!(
            "android_frame_rate requested_hz={hz} result={result} display_hz={:?} modes_hz={:?}",
            crate::android::display_refresh_hz(),
            crate::android::display_modes_hz()
        );
    }
}

/// `android_display_hz`: the display's current rate, once a second, logged
/// when it changes. The rate after `setFrameRate` can switch later than the
/// `android_frame_rate` line, or not at all (F928 pacing A/B).
fn watch_rate(time: Res<Time<Real>>, mut next: Local<f32>, mut last: Local<Option<f32>>) {
    let now = time.elapsed_secs();
    if now < *next {
        return;
    }
    *next = now + 1.;
    let hz = crate::android::display_refresh_hz();
    if hz.map(f32::round) != last.map(f32::round) {
        println!("android_display_hz t={now:.1} hz={hz:?} was={:?}", *last);
        *last = hz;
    }
}

/// Frame cap at `refresh_hz` (60 Hz by default): the display may run faster
/// than the hint asks (a 120 Hz panel), and Fifo alone would then present at
/// the panel's rate. The shared pacer sleeps to it (refresh_pace.rs, with
/// the refresh-divisor pace for `system`); System has no fixed cap. A limit of
/// the player's or of heat protection below 60 also chooses the display's rate.
fn cap(mut display: ResMut<Display>, pace: Option<ResMut<crate::refresh_pace::RefreshPace>>) {
    let hz = match (display.refresh_hz, display.thermal_hz) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let chosen = pace.as_ref().and_then(|pace| pace.chosen_hz());
    if let Some(mut pace) = pace {
        pace.set_cap(hz);
    }
    let held = [chosen, display.thermal_hz].into_iter().flatten().reduce(f32::min);
    let hint = crate::refresh_pace::hint_hz(display.refresh_hz, held, crate::refresh_pace::phone_modes());
    if display.hint_hz != hint {
        println!(
            "android_rate_wish held_hz={held:?} refresh_hz={:?} hint_hz={hint:?} was={:?} display_hz={:?}",
            display.refresh_hz,
            display.hint_hz,
            crate::android::display_refresh_hz()
        );
        display.hint_hz = hint;
        display.hinted = None;
    }
}

pub fn install(app: &mut App, refresh_hz: Option<f32>) {
    println!("android_frame_cap hz={refresh_hz:?}");
    app.insert_resource(Display {
        refresh_hz,
        hint_hz: refresh_hz,
        hinted: None,
        sent: false,
        thermal_hz: None,
    })
    .add_systems(PreUpdate, (update, watch_rate, cap));
}
