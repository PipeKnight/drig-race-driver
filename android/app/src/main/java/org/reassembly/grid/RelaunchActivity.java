package org.reassembly.grid;

import android.app.Activity;
import android.app.ActivityManager;
import android.content.Intent;
import android.graphics.Color;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;
import android.view.View;

import java.io.File;
import java.util.List;

/**
 * Starts the game again after its process ended (event menu Continue and
 * Back to menu, docs/EVENT_MENU.md). Runs in its own process (":relaunch"),
 * waits until the game's process is gone (MainActivity.onDestroy ends it),
 * ends it if it is still there, then opens LauncherActivity, which starts a
 * fresh game process.
 *
 * The wait asks the activity manager, not /proc (F1019): Android mounts /proc
 * with hidepid=invisible and a release APK's processes are not dumpable, so
 * this process cannot see the game's /proc/PID and took it for gone at once.
 * The activity manager then routed LauncherActivity and a second MainActivity
 * into the old process, whose native library cannot start twice: the new
 * GameActivity blocked the main thread, so the finishing old MainActivity
 * never reached onDestroy and the screen stayed black.
 */
public class RelaunchActivity extends Activity {
    static final String EXTRA_PID = "pid";
    /** The caller's process cannot run the game again: end it without waiting. */
    static final String EXTRA_STALE = "stale";
    /** Set on the LauncherActivity this activity opens (no second bounce). */
    static final String EXTRA_RELAUNCHED = "relaunched";
    /**
     * Longest wait for the old process; MainActivity.onDestroy normally ends
     * it within a second.
     */
    private static final long WAIT_MS = 5000;
    /** Longest wait for the activity manager to drop a process we ended. */
    private static final long KILL_WAIT_MS = 3000;

    /**
     * True once MainActivity was created in this process: the native library
     * (winit, Bevy) cannot start twice in one process, so LauncherActivity
     * must not open the game here again.
     */
    static volatile boolean gameStartedInThisProcess;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        View black = new View(this);
        black.setBackgroundColor(Color.BLACK);
        setContentView(black);
        int pid = getIntent().getIntExtra(EXTRA_PID, 0);
        boolean stale = getIntent().getBooleanExtra(EXTRA_STALE, false);
        new Thread(() -> {
            waitForGameProcess(pid, stale);
            runOnUiThread(() -> {
                startActivity(new Intent(this, LauncherActivity.class)
                        .putExtra(EXTRA_RELAUNCHED, true)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
                // This small process stays cached until Android reclaims it.
                finish();
                overridePendingTransition(0, 0);
            });
        }, "grid-relaunch").start();
    }

    /**
     * Returns once the activity manager no longer lists the game's process
     * (this app's main process): first waiting for it to end itself, then
     * ending it. A new activity would otherwise start in that process.
     */
    private void waitForGameProcess(int pid, boolean stale) {
        long start = SystemClock.uptimeMillis();
        int game = gameProcess();
        // /proc visibility only for the log: false on a release APK (see above).
        boolean procVisible = pid > 0 && new File("/proc/" + pid).exists();
        Log.i("grid", "relaunch: game process " + game + " (caller " + pid + ", stale=" + stale
                + ", /proc visible=" + procVisible + ")");
        long until = start + (stale ? 0 : WAIT_MS);
        while (game != 0 && SystemClock.uptimeMillis() < until) {
            SystemClock.sleep(50);
            game = gameProcess();
        }
        if (game == 0) {
            Log.i("grid", "relaunch: game process ended after "
                    + (SystemClock.uptimeMillis() - start) + " ms");
            return;
        }
        Log.w("grid", "relaunch: old process " + game + " still running after "
                + (SystemClock.uptimeMillis() - start) + " ms; ending it");
        Process.killProcess(game);
        long killed = SystemClock.uptimeMillis();
        while (game != 0 && SystemClock.uptimeMillis() < killed + KILL_WAIT_MS) {
            SystemClock.sleep(50);
            game = gameProcess();
        }
        if (game == 0) {
            Log.i("grid", "relaunch: old process gone " + (SystemClock.uptimeMillis() - killed)
                    + " ms after ending it");
        } else {
            Log.e("grid", "relaunch: process " + game + " is still listed "
                    + KILL_WAIT_MS + " ms after ending it; starting anyway");
        }
    }

    /** PID of this app's main process as the activity manager lists it, or 0. */
    private int gameProcess() {
        ActivityManager manager = getSystemService(ActivityManager.class);
        List<ActivityManager.RunningAppProcessInfo> processes =
                manager != null ? manager.getRunningAppProcesses() : null;
        if (processes == null) {
            return 0;
        }
        String name = getApplicationInfo().processName;
        for (ActivityManager.RunningAppProcessInfo process : processes) {
            if (process.pid != Process.myPid() && name.equals(process.processName)) {
                return process.pid;
            }
        }
        return 0;
    }
}
