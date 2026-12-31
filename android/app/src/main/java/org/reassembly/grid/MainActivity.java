package org.reassembly.grid;

import android.app.GameManager;
import android.app.GameState;
import android.content.Intent;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.os.Process;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.RoundedCorner;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.window.OnBackInvokedDispatcher;

import com.google.androidgamesdk.GameActivity;

/** Starts the Rust prototype (libgrid_android.so, docs/ANDROID.md). */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("grid_android");
    }

    /**
     * True while a MainActivity of this process exists (onCreate to
     * onDestroy). It is singleTask, so a start while one exists brings it to
     * the front (LauncherActivity.startGame) instead of making a second one,
     * which would block in the native library (F1019).
     */
    static volatile boolean alive;

    private volatile String logPath;
    private final PadBridge pads = new PadBridge(this);
    private final Rumble rumble = new Rumble(this);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        RelaunchActivity.gameStartedInThisProcess = true;
        alive = true;
        super.onCreate(savedInstanceState);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            sendSafeArea(insets);
            return view.onApplyWindowInsets(insets);
        });
        // A lap has no touch input yet (P11); keep the screen on while driving.
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, pads::backInvoked);
        }
    }

    private static native void nativeSafeArea(String text);

    /**
     * Tells the game where the camera cutout and the rounded corners are
     * (safe_area.rs), at the start and whenever the phone is turned round:
     * cutouts as shares of the window, then the corners' radii as shares of
     * its height. A window that the system keeps beside the cutout has none.
     */
    private void sendSafeArea(WindowInsets insets) {
        Rect window = getWindowManager().getCurrentWindowMetrics().getBounds();
        float width = Math.max(1, window.width());
        float height = Math.max(1, window.height());
        StringBuilder text = new StringBuilder();
        DisplayCutout cutout = insets.getDisplayCutout();
        if (cutout != null) {
            for (Rect hole : cutout.getBoundingRects()) {
                text.append(share(hole.left, width)).append(',').append(share(hole.top, height)).append(',')
                        .append(share(hole.right, width)).append(',').append(share(hole.bottom, height)).append(';');
            }
        }
        int[] corners = {RoundedCorner.POSITION_TOP_LEFT, RoundedCorner.POSITION_TOP_RIGHT,
                RoundedCorner.POSITION_BOTTOM_RIGHT, RoundedCorner.POSITION_BOTTOM_LEFT};
        for (int i = 0; i < corners.length; i++) {
            RoundedCorner corner = insets.getRoundedCorner(corners[i]);
            text.append(i == 0 ? '|' : ',').append(share(corner != null ? corner.getRadius() : 0, height));
        }
        nativeSafeArea(text.toString());
    }

    private static float share(int pixels, float of) {
        return Math.max(0f, Math.min(1f, pixels / of));
    }

    @Override
    protected void onStart() {
        super.onStart();
        pads.start();
    }

    @Override
    protected void onStop() {
        pads.stop();
        super.onStop();
    }

    // System Back and a keyboard's Escape go to the game as keyboard keys
    // (PadBridge.systemKey, F1027); where predictive back delivers no key
    // event, the dispatcher's callback does the same (onCreate).
    // Gamepads (P11b): winit would turn stick motion into fake touches and
    // drop the other axes, so pad events go to android_pad.rs instead and
    // never reach GameActivity, winit or Android's DPAD/BACK fallbacks.
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        return pads.key(event) || pads.systemKey(event) || super.dispatchKeyEvent(event);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent event) {
        return pads.motion(event) || super.dispatchGenericMotionEvent(event);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        }
    }

    @Override
    protected void onDestroy() {
        alive = false;
        // The native library (winit, Bevy) cannot start twice in one process;
        // end the process so the next start is a fresh one. Before
        // super.onDestroy: GameActivity's native destroy waits for the game
        // thread to end, which the Bevy loop never does, so the main thread
        // blocked there and never got here (F1019, phone logcat).
        if (isFinishing()) {
            Log.i("grid", "MainActivity finishing: ending process " + Process.myPid());
            Process.killProcess(Process.myPid());
        }
        super.onDestroy();
    }

    /**
     * Called by android.rs first at start-up (F451). With bundled game data,
     * true only when its copy is complete (the version marker matches). Else
     * the copy screen (LauncherActivity) opens in place of this activity and
     * false is returned: Android can bring MainActivity back directly, from
     * Recents or the task after an update, without the copy screen, and the
     * owner's phone then ran menus and races on half-copied data (19.10).
     */
    public boolean dataReady() {
        try {
            BundleExtractor.Manifest manifest = BundleExtractor.bundled(this);
            java.io.File dataDir = getExternalFilesDir(null);
            boolean ready = manifest == null
                    // Tracks that are only half copied would be offered in the menu.
                    ? dataDir == null || ContentList.unfinished(dataDir).isEmpty()
                    : dataDir != null && BundleExtractor.upToDate(dataDir, manifest);
            if (ready) {
                return true;
            }
        } catch (Exception e) {
            Log.e("grid", "dataReady: cannot read the bundled data list", e);
            return true;
        }
        Log.w("grid", "dataReady: the game data is not (fully) copied; opening the copy screen");
        runOnUiThread(() -> {
            startActivity(new Intent(this, LauncherActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            finish();
        });
        return false;
    }

    /** Whether this APK can add tracks and events from the player's own files (code-only APK). */
    public boolean canAddContent() {
        try {
            String[] assets = getAssets().list(GridImporter.ASSET_ROOT);
            return assets != null && java.util.Arrays.asList(assets).contains(ContentList.ASSET);
        } catch (java.io.IOException e) {
            return false;
        }
    }

    /**
     * Race Day's "More Tracks": ends the game and opens the choice of tracks
     * and events. A new process then reads the files that were added.
     */
    public void addContent() {
        runOnUiThread(() -> {
            startActivity(new Intent(this, RelaunchActivity.class)
                    .putExtra(RelaunchActivity.EXTRA_PID, Process.myPid())
                    .putExtra(LauncherActivity.EXTRA_CONTENT, true)
                    .putExtra(LauncherActivity.EXTRA_RECOMP_SESSION,
                            getIntent().getStringExtra(LauncherActivity.EXTRA_RECOMP_SESSION))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            finish();
        });
    }

    /**
     * Called by android.rs at start-up: a new log file in
     * Download/GRID-Reassembly; returns its file descriptor (now owned by the
     * caller) or -1.
     */
    public int openLogFile() {
        CrashLog.LogFile file = CrashLog.create(this, "log");
        if (file == null) {
            return -1;
        }
        logPath = file.shownPath;
        return file.descriptor.detachFd();
    }

    /**
     * Called by the FFB thread (force_feedback/pad.rs): vibration levels 0..255 for a pad's
     * left and right motor, or the phone's vibrator when no pad is connected (Rumble.java).
     */
    public void rumble(int left, int right) {
        runOnUiThread(() -> rumble.set(left, right, pads.first()));
    }

    /**
     * Called by android.rs at start-up when `[diagnostics] sustained_performance = on`
     * (docs/ANDROID_GPU.md): asks for the sustained performance mode on our window and
     * tells the platform game service that gameplay runs (GameManager.setGameState, API 33).
     * Returns what the device reports, for the bench log: whether the sustained mode is
     * supported, and the game mode the user or the system chose for this app.
     */
    public String sustainedPerformance() {
        PowerManager power = getSystemService(PowerManager.class);
        boolean supported = power != null && power.isSustainedPerformanceModeSupported();
        GameManager games = getSystemService(GameManager.class);
        int mode = games != null ? games.getGameMode() : -1;
        runOnUiThread(() -> {
            getWindow().setSustainedPerformanceMode(true);
            if (games != null && Build.VERSION.SDK_INT >= 33) {
                games.setGameState(new GameState(false, GameState.MODE_GAMEPLAY_INTERRUPTIBLE));
            }
        });
        return "supported=" + supported + " game_mode=" + mode + " game_state="
                + (games != null && Build.VERSION.SDK_INT >= 33 ? "gameplay" : "none");
    }

    /**
     * Called by android.rs at start-up when GRID_DISPLAY_MODE_HZ is set (display-mode
     * A/B, docs/ANDROID_GPU.md): picks the supported mode with the current panel size
     * and the refresh rate closest to {@code hz}, and asks for it through our own
     * window's preferredDisplayModeId. Returns the choice and the supported rates.
     */
    public String preferDisplayMode(float hz) {
        android.view.Display display = getDisplay();
        if (display == null) {
            return "display=none";
        }
        android.view.Display.Mode current = display.getMode();
        android.view.Display.Mode best = null;
        StringBuilder rates = new StringBuilder();
        for (android.view.Display.Mode mode : display.getSupportedModes()) {
            if (rates.length() > 0) {
                rates.append(',');
            }
            rates.append(Math.round(mode.getRefreshRate()));
            if (mode.getPhysicalWidth() != current.getPhysicalWidth()
                    || mode.getPhysicalHeight() != current.getPhysicalHeight()) {
                continue;
            }
            if (best == null || Math.abs(mode.getRefreshRate() - hz)
                    < Math.abs(best.getRefreshRate() - hz)) {
                best = mode;
            }
        }
        if (best == null) {
            return "mode=none supported=" + rates;
        }
        final int id = best.getModeId();
        runOnUiThread(() -> {
            WindowManager.LayoutParams attributes = getWindow().getAttributes();
            attributes.preferredDisplayModeId = id;
            getWindow().setAttributes(attributes);
        });
        return "mode_id=" + id + " hz=" + best.getRefreshRate() + " size="
                + best.getPhysicalWidth() + "x" + best.getPhysicalHeight()
                + " current_id=" + current.getModeId() + " supported=" + rates;
    }

    /**
     * Called by android.rs, from any thread, when the game stops on a
     * start-up error or a panic: shows the message in ErrorActivity, which
     * runs in its own process and outlives this one.
     */
    public void showFatal(String message) {
        Log.e("grid", "fatal: " + message);
        Intent intent = new Intent(this, ErrorActivity.class)
                .putExtra(ErrorActivity.EXTRA_MESSAGE, message)
                .putExtra(ErrorActivity.EXTRA_LOG, logPath)
                .putExtra(ErrorActivity.EXTRA_PID, Process.myPid())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        startActivity(intent);
    }
}
