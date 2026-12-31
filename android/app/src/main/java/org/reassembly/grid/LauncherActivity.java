package org.reassembly.grid;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.os.Bundle;
import android.os.Process;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.Reader;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;

/**
 * Start screen (docs/ANDROID.md). A private APK built with
 * {@code tools/build_android.ps1 -BundleData} carries the owner's game data as
 * assets; this activity copies it to the data folder on the first start (and
 * after the bundled data changes), with a progress bar, before the game
 * (MainActivity) loads the native library. With an up-to-date copy it starts
 * the game at once. Without bundled data (the code-only APK) it hands over to
 * {@link ImportFlow}, which imports the user's own GRID files (P10).
 */
public class LauncherActivity extends Activity {
    private static final String TAG = "grid";
    static final String EXTRA_RECOMP_SESSION = "RL_SESSION";
    /** Opens the choice of tracks and events (Race Day's "More Tracks"). */
    static final String EXTRA_CONTENT = "content";
    /** One copy per process, even if the activity is recreated meanwhile. */
    private static Thread worker;
    private static LauncherActivity shown;

    private ProgressBar bar;
    private TextView status;
    private boolean gameStarted;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        File dataDir = getExternalFilesDir(null);
        BundleExtractor.Manifest manifest;
        try {
            manifest = readManifest();
        } catch (Exception e) {
            fail("Cannot read the bundled game data list", e);
            return;
        }
        if (manifest == null) {
            // The code-only APK: import the user's own files (P10).
            ImportFlow.start(this, dataDir);
            return;
        }
        if (worker == null && dataDir != null && BundleExtractor.upToDate(dataDir, manifest)) {
            startGame();
            return;
        }
        if (dataDir == null) {
            fail("The app's storage folder is not available (shared storage not mounted?)", null);
            return;
        }
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        buildProgressView();
        synchronized (LauncherActivity.class) {
            shown = this;
            if (worker == null) {
                worker = new Thread(() -> copy(manifest, dataDir), "grid-extract");
                worker.start();
            }
        }
    }

    @Override
    protected void onDestroy() {
        synchronized (LauncherActivity.class) {
            if (shown == this) {
                shown = null;
            }
        }
        ImportFlow.detach(this);
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        // An import that finished while the app was in the background could
        // not start the game then (background activity starts are blocked).
        ImportFlow.resumed(this);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        ImportFlow.picked(this, requestCode, resultCode, data);
    }

    /** Pads on the import screens: A presses the focused button, B is Back. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (ImportFlow.key(this, event)) {
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    @Override
    public void onBackPressed() {
        if (!ImportFlow.back(this)) {
            super.onBackPressed();
        }
    }

    /** null when the APK has no bundled data (the default build). */
    private BundleExtractor.Manifest readManifest() throws Exception {
        return BundleExtractor.bundled(this);
    }

    private void copy(BundleExtractor.Manifest manifest, File dataDir) {
        long started = System.nanoTime();
        long[] lastShown = {0};
        try {
            Log.i(TAG, "extract: " + manifest.entries.size() + " files, " + manifest.totalBytes()
                    + " bytes, version " + manifest.version + " -> " + dataDir);
            BundleExtractor.extract(
                    path -> getAssets().open(BundleExtractor.ASSET_ROOT + "/" + path),
                    manifest, dataDir, (done, total) -> {
                        long now = System.nanoTime();
                        if (done == total || now - lastShown[0] > 100_000_000L) {
                            lastShown[0] = now;
                            post(activity -> activity.showProgress(done, total));
                        }
                    });
            Log.i(TAG, "extract: done in " + (System.nanoTime() - started) / 1_000_000 + " ms");
            post(LauncherActivity::startGame);
        } catch (Exception e) {
            Log.e(TAG, "extract failed", e);
            post(activity -> activity.fail("Copying the bundled game data failed", e));
        } finally {
            synchronized (LauncherActivity.class) {
                worker = null;
            }
        }
    }

    private interface Step {
        void run(LauncherActivity activity);
    }

    /** Runs on the UI thread of the activity currently shown, if any. */
    private static void post(Step step) {
        LauncherActivity activity;
        synchronized (LauncherActivity.class) {
            activity = shown;
        }
        if (activity != null) {
            activity.runOnUiThread(() -> {
                if (!activity.isFinishing()) {
                    step.run(activity);
                }
            });
        }
    }

    private void buildProgressView() {
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER);
        column.setBackgroundColor(Color.BLACK);
        int pad = (int) (32 * getResources().getDisplayMetrics().density);
        column.setPadding(pad, pad, pad, pad);
        TextView title = new TextView(this);
        title.setText("DRIG\nFirst start: copying the game data");
        title.setTextColor(Color.WHITE);
        title.setTextSize(20);
        title.setGravity(Gravity.CENTER);
        column.addView(title);
        bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        bar.setMax(1000);
        column.addView(bar, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        status = new TextView(this);
        status.setTextColor(Color.LTGRAY);
        status.setGravity(Gravity.CENTER);
        column.addView(status);
        setContentView(column);
    }

    private void showProgress(long done, long total) {
        if (bar == null) {
            return;
        }
        bar.setProgress(total == 0 ? 1000 : (int) (done * 1000 / total));
        status.setText(String.format(java.util.Locale.ROOT, "%d of %d MB",
                done >> 20, total >> 20));
    }

    void startGame() {
        // Once: the import's worker and onResume may both get here.
        if (gameStarted) {
            return;
        }
        gameStarted = true;
        String recompSession = getIntent().getStringExtra(EXTRA_RECOMP_SESSION);
        if (MainActivity.alive) {
            // The game runs in this process (a second launcher intent, e.g.
            // from a shortcut): MainActivity is singleTask, so this start
            // brings it to the front with its menu or race as it was.
            Log.i(TAG, "startGame: the game is running; bringing it to the front");
        } else if (RelaunchActivity.gameStartedInThisProcess) {
            // This process ran the game and its activity is gone (Android
            // kept the process and routed this start here, F1019): the native
            // library cannot start twice in one process, so RelaunchActivity
            // ends it and starts again in a new one.
            if (!getIntent().getBooleanExtra(RelaunchActivity.EXTRA_RELAUNCHED, false)) {
                Log.w(TAG, "startGame: this process already ran the game; restarting it");
                startActivity(new Intent(this, RelaunchActivity.class)
                        .putExtra(RelaunchActivity.EXTRA_PID, Process.myPid())
                        .putExtra(EXTRA_RECOMP_SESSION, recompSession)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                finish();
                return;
            }
            Log.e(TAG, "startGame: the relaunched start is still in the old game process");
        }
        startActivity(new Intent(this, MainActivity.class)
                .putExtra(EXTRA_RECOMP_SESSION, recompSession));
        finish();
    }

    /** Shows the error on screen and writes it to Download/GRID-Reassembly. */
    private void fail(String what, Throwable error) {
        StringWriter text = new StringWriter();
        text.append(what).append('\n');
        if (error != null) {
            error.printStackTrace(new PrintWriter(text));
        }
        Log.e(TAG, text.toString());
        String logPath = CrashLog.write(this, "extract", text.toString());
        TextView view = new TextView(this);
        view.setTextColor(Color.WHITE);
        view.setBackgroundColor(Color.BLACK);
        view.setTextIsSelectable(true);
        int pad = (int) (24 * getResources().getDisplayMetrics().density);
        view.setPadding(pad, pad, pad, pad);
        view.setText(what + "\n\n" + (error == null ? "" : error + "\n\n")
                + (logPath == null ? "No log file could be written."
                        : "Log file: " + logPath)
                + "\n\nFree some storage and start the app again; the copy restarts.");
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Color.BLACK);
        scroll.addView(view);
        setContentView(scroll);
    }
}
