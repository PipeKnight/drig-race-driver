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
 * Starts the game in a fresh process when a start reached a process whose
 * native game already ran and whose MainActivity is gone
 * (LauncherActivity.startGame): the native library (winit, Bevy) cannot
 * start twice in one process. Runs in its own process (":relaunch"), ends
 * the old one, waits until the activity manager no longer lists it, then
 * opens LauncherActivity. The menu and its races no longer come here: they
 * share one activity (front_end_host.rs, docs/EVENT_MENU.md).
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
    /** Set on the LauncherActivity this activity opens (no second bounce). */
    static final String EXTRA_RELAUNCHED = "relaunched";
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
        String recompSession = getIntent().getStringExtra(LauncherActivity.EXTRA_RECOMP_SESSION);
        boolean content = getIntent().getBooleanExtra(LauncherActivity.EXTRA_CONTENT, false);
        new Thread(() -> {
            endGameProcess(pid);
            runOnUiThread(() -> {
                startActivity(new Intent(this, LauncherActivity.class)
                        .putExtra(EXTRA_RELAUNCHED, true)
                        .putExtra(LauncherActivity.EXTRA_RECOMP_SESSION, recompSession)
                        .putExtra(LauncherActivity.EXTRA_CONTENT, content)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
                // This small process stays cached until Android reclaims it.
                finish();
                overridePendingTransition(0, 0);
            });
        }, "grid-relaunch").start();
    }

    /**
     * Ends the game's process (this app's main process) and returns once the
     * activity manager no longer lists it: a new activity would otherwise
     * start in that process.
     */
    private void endGameProcess(int pid) {
        int game = gameProcess();
        // /proc visibility only for the log: false on a release APK (see above).
        boolean procVisible = pid > 0 && new File("/proc/" + pid).exists();
        Log.i("grid", "relaunch: game process " + game + " (caller " + pid
                + ", /proc visible=" + procVisible + ")");
        if (game == 0) {
            return;
        }
        Log.w("grid", "relaunch: ending old process " + game);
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
