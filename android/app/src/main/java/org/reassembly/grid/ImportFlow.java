package org.reassembly.grid;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.UriPermission;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.Reader;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

/**
 * The code-only APK's import screens (P10, docs/ANDROID.md "Importing the
 * game data"): explains what is needed, opens the system folder picker
 * (ACTION_OPEN_DOCUMENT_TREE), checks and copies the files with
 * {@link GridImporter}, runs {@link NativeCheck}, then starts the game.
 * Plain Android views: touch works, and a pad moves the focus with the
 * D-pad or stick, A presses the focused button and B goes back.
 */
final class ImportFlow {
    private static final String TAG = "grid";
    private static final int PICK = 41;
    private static final String PREFS = "import";
    private static final String TREE = "tree";
    /** Free space kept beyond the files themselves. */
    private static final long SPARE_BYTES = 64L << 20;

    /** One import per process, even if the activity is recreated meanwhile. */
    private static Thread worker;
    private static LauncherActivity shown;
    private static GridImporter.Manifest manifest;
    private static File dataDir;
    /** Tracks and events beyond the base list; null when the APK has none. */
    private static ContentList content;
    /** The tracks and events chosen on {@link #chooser}. */
    private static final Set<String> chosen = new TreeSet<>();

    /** An import ended while this process ran; its activity may start the game. */
    private static boolean finished;

    private static ProgressBar bar;
    private static TextView status;

    private ImportFlow() {}

    static void start(LauncherActivity activity, File folder) {
        dataDir = folder;
        try {
            manifest = readManifest(activity);
            content = readContent(activity);
        } catch (Exception e) {
            problem(activity, "Cannot read the import file list of this APK.", e, false);
            return;
        }
        if (dataDir == null) {
            problem(activity, "The app's storage folder is not available (shared storage not mounted?).",
                    null, false);
            return;
        }
        if (worker == null && content != null && !ContentList.unfinished(dataDir).isEmpty()) {
            show(activity);
            unfinishedScreen(activity);
            return;
        }
        if (worker == null && content != null && basePresent()
                && activity.getIntent().getBooleanExtra(LauncherActivity.EXTRA_CONTENT, false)) {
            show(activity);
            chooser(activity);
            return;
        }
        if (worker == null && GridImporter.upToDate(dataDir, manifest)) {
            activity.startGame();
            return;
        }
        if (worker == null && GridImporter.covered(dataDir, manifest)) {
            Log.i(TAG, "import: the older import holds every file of this version, starting");
            try {
                GridImporter.mark(dataDir, manifest);
            } catch (IOException e) {
                Log.w(TAG, "import: the marker was not written; the next start checks again", e);
            }
            activity.startGame();
            return;
        }
        // Data placed by adb (tools/push_android_data.ps1) or left by an
        // earlier bundled APK: the development path, unchanged.
        if (worker == null && !GridImporter.interrupted(dataDir, manifest)
                && new File(dataDir, GridImporter.GRID + "/" + GridImporter.EXE).isFile()) {
            Log.i(TAG, "import: game data already present (adb or bundled), starting");
            activity.startGame();
            return;
        }
        show(activity);
        if (worker != null) {
            progressScreen(activity, "Copying the game data");
        } else if (GridImporter.olderComplete(dataDir, manifest)) {
            updateScreen(activity);
        } else if (GridImporter.interrupted(dataDir, manifest) && savedTree(activity) != null) {
            resumeScreen(activity);
        } else {
            welcome(activity);
        }
    }

    private static void show(LauncherActivity activity) {
        synchronized (ImportFlow.class) {
            shown = activity;
        }
    }

    /** The base list's files are there: imported, or put there by adb or an older bundled APK. */
    private static boolean basePresent() {
        return !GridImporter.interrupted(dataDir, manifest)
                && new File(dataDir, GridImporter.GRID + "/" + GridImporter.EXE).isFile()
                || GridImporter.installedVersion(dataDir) != null;
    }

    static void resumed(LauncherActivity activity) {
        if (shown == activity && worker == null && finished) {
            activity.startGame();
        }
    }

    static void detach(LauncherActivity activity) {
        synchronized (ImportFlow.class) {
            if (shown == activity) {
                shown = null;
            }
        }
    }

    private static GridImporter.Manifest readManifest(Activity activity) throws Exception {
        try (Reader reader = new InputStreamReader(activity.getAssets().open(
                GridImporter.ASSET_ROOT + "/" + GridImporter.MANIFEST), StandardCharsets.UTF_8)) {
            return GridImporter.parse(reader);
        }
    }

    private static ContentList readContent(Activity activity) throws Exception {
        String path = GridImporter.ASSET_ROOT + "/" + ContentList.ASSET;
        String[] assets = activity.getAssets().list(GridImporter.ASSET_ROOT);
        if (assets == null || !java.util.Arrays.asList(assets).contains(ContentList.ASSET)) {
            return null;
        }
        try (Reader reader = new InputStreamReader(activity.getAssets().open(path),
                StandardCharsets.UTF_8)) {
            return ContentList.parse(reader);
        }
    }

    // ---- Screens --------------------------------------------------------

    private static int dp(Activity activity, int value) {
        return (int) (value * activity.getResources().getDisplayMetrics().density);
    }

    private static LinearLayout column(Activity activity, String titleText) {
        LinearLayout column = new LinearLayout(activity);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER_HORIZONTAL);
        column.setBackgroundColor(Color.BLACK);
        int pad = dp(activity, 24);
        column.setPadding(pad, pad, pad, pad);
        TextView title = new TextView(activity);
        title.setText(titleText);
        title.setTextColor(Color.WHITE);
        title.setTextSize(22);
        title.setGravity(Gravity.CENTER);
        column.addView(title);
        return column;
    }

    private static TextView text(Activity activity, LinearLayout column, String body) {
        TextView view = new TextView(activity);
        view.setText(body);
        view.setTextColor(Color.LTGRAY);
        view.setTextSize(16);
        int pad = dp(activity, 12);
        view.setPadding(0, pad, 0, pad);
        column.addView(view);
        return view;
    }

    private static Button button(Activity activity, LinearLayout row, String label,
            View.OnClickListener click) {
        Button button = new Button(activity);
        button.setText(label);
        button.setAllCaps(false);
        button.setFocusable(true);
        button.setOnClickListener(click);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        params.setMargins(dp(activity, 8), dp(activity, 4), dp(activity, 8), dp(activity, 4));
        row.addView(button, params);
        return button;
    }

    private static LinearLayout row(Activity activity, LinearLayout column) {
        LinearLayout row = new LinearLayout(activity);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER);
        column.addView(row);
        return row;
    }

    /** Keeps a screen clear of the status and navigation bars and the camera hole, which newer Androids draw over it. */
    private static void clearOfBars(View screen) {
        screen.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return insets;
        });
    }

    private static void show(Activity activity, LinearLayout column, View focus) {
        bar = null;
        status = null;
        ScrollView scroll = new ScrollView(activity);
        scroll.setBackgroundColor(Color.BLACK);
        scroll.setFillViewport(true);
        scroll.addView(column);
        clearOfBars(scroll);
        activity.setContentView(scroll);
        if (focus != null) {
            focus.requestFocus();
        }
    }

    private static String megabytes(long bytes) {
        return String.format(Locale.ROOT, "%d MB", (bytes + (1 << 19)) >> 20);
    }

    private static void welcome(LauncherActivity activity) {
        LinearLayout column = column(activity, "DRIG: your game files are needed");
        text(activity, column, "This app is an independent engine for Race Driver: GRID (2008) and "
                + "carries no game data. It uses the files of your own copy of the game.\n\n"
                + "1. On your PC, copy your installed Steam or GOG GRID folder "
                + "to this phone, for example over USB into "
                + "Documents/GRID. The whole folder works; the app reads only what it needs.\n"
                + "2. Tap \"Choose GRID folder\" and pick that folder (the one with grid.exe, "
                + "or the folder above it).\n"
                + "3. The app checks " + manifest.entries.size() + " files ("
                + megabytes(manifest.totalBytes()) + ") and copies them into its own storage. "
                + "Afterwards the copy in Documents can be deleted; keep it if you want to add "
                + "more tracks later.\n\n"
                + "Free space needed: about " + megabytes(manifest.totalBytes() + SPARE_BYTES)
                + "; free now: " + megabytes(dataDir.getUsableSpace()) + "."
                + (chosen.isEmpty() ? "" : "\n\nAlso chosen: " + chosenNames() + " ("
                        + megabytes(content.bytes(chosen, content.paths(dataDir, manifest)))
                        + ")."));
        LinearLayout row = row(activity, column);
        Button choose = button(activity, row, "Choose GRID folder", v -> pick(activity));
        if (content != null) {
            button(activity, row, "Add tracks and events", v -> chooser(activity));
        }
        button(activity, row, "Close", v -> activity.finish());
        show(activity, column, choose);
    }

    /**
     * A new version of the app uses more files than the finished import has.
     * The game runs without them (each missing one costs its own sound or
     * detail), so playing on is always possible.
     */
    private static void updateScreen(LauncherActivity activity) {
        GridImporter.Manifest selected = GridImporter.resumeManifest(dataDir, manifest);
        LinearLayout column = column(activity, "This version uses a few more game files");
        text(activity, column, "About " + megabytes(GridImporter.remainingBytes(dataDir, selected))
                + " more from your GRID folder. Only the new files are copied. Without them some "
                + "sounds or details are missing; you can add them at a later start.");
        LinearLayout row = row(activity, column);
        Uri tree = savedTree(activity);
        Button add = tree != null
                ? button(activity, row, "Add them now", v -> run(activity, tree, false))
                : button(activity, row, "Choose GRID folder", v -> pick(activity));
        if (tree != null) {
            button(activity, row, "Choose another folder", v -> pick(activity));
        }
        button(activity, row, "Play without them", v -> activity.startGame());
        show(activity, column, add);
    }

    /** The names of the chosen tracks and events. */
    private static String chosenNames() {
        List<String> names = new ArrayList<>();
        for (Map.Entry<String, String> track : content.tracks.entrySet()) {
            if (chosen.contains("track:" + track.getKey())) {
                names.add(track.getValue());
            }
        }
        for (ContentList.Event event : content.events) {
            if (chosen.contains(event.item())) {
                names.add(event.name);
            }
        }
        return String.join(", ", names);
    }

    /**
     * Tracks and events to add, each with what it still has to copy. An event
     * brings its cars. Opened before the first import and from Race Day.
     */
    private static void chooser(LauncherActivity activity) {
        Set<String> there = content.paths(dataDir, manifest);
        Set<String> complete = content.complete(there);
        chosen.removeAll(complete);
        LinearLayout column = column(activity, "Tracks and events");
        text(activity, column, "Each track comes with all its routes. An event brings its cars and runs "
                + "on every track you have that belongs to it.");
        TextView sum = new TextView(activity);
        Map<CheckBox, String> boxes = new LinkedHashMap<>();
        Runnable update = () -> {
            StringBuilder line = new StringBuilder("To copy: " + megabytes(content.bytes(chosen, there))
                    + "   Free: " + megabytes(dataDir.getUsableSpace()));
            for (String hint : content.hints(chosen, there)) {
                line.append('\n').append(hint);
            }
            sum.setText(line);
        };
        text(activity, column, "Tracks").setTextColor(Color.WHITE);
        for (Map.Entry<String, String> track : content.tracks.entrySet()) {
            option(activity, column, boxes, "track:" + track.getKey(), track.getValue(), there, complete, update);
        }
        text(activity, column, "Events").setTextColor(Color.WHITE);
        for (ContentList.Event event : content.events) {
            if (!event.anyCar) {
                String name = event.tracks.size() > 2 ? event.name
                        : event.name + " (" + content.names(event.tracks) + ")";
                option(activity, column, boxes, event.item(), name, there, complete, update);
            }
        }
        // The sum and the buttons stay below the list while it scrolls.
        LinearLayout page = new LinearLayout(activity);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(Color.BLACK);
        ScrollView scroll = new ScrollView(activity);
        scroll.addView(column);
        page.addView(scroll, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        LinearLayout foot = new LinearLayout(activity);
        foot.setOrientation(LinearLayout.VERTICAL);
        foot.setPadding(dp(activity, 24), dp(activity, 8), dp(activity, 24), dp(activity, 8));
        sum.setTextColor(Color.WHITE);
        sum.setTextSize(16);
        sum.setMaxLines(4);
        foot.addView(sum);
        LinearLayout row = row(activity, foot);
        boolean base = basePresent();
        button(activity, row, base ? "Copy" : "Done", v -> {
            if (!base) {
                welcome(activity);
            } else if (chosen.isEmpty()) {
                activity.startGame();
            } else {
                run(activity, savedTree(activity), false);
            }
        });
        button(activity, row, "All", v -> tick(boxes, true));
        button(activity, row, "None", v -> tick(boxes, false));
        if (base) {
            button(activity, row, "Back to the game", v -> {
                chosen.clear();
                activity.startGame();
            });
        }
        page.addView(foot);
        update.run();
        bar = null;
        status = null;
        clearOfBars(page);
        activity.setContentView(page);
        if (!boxes.isEmpty()) {
            boxes.keySet().iterator().next().requestFocus();
        }
    }

    private static void tick(Map<CheckBox, String> boxes, boolean on) {
        for (CheckBox box : boxes.keySet()) {
            box.setChecked(on);
        }
    }

    private static void option(Activity activity, LinearLayout column, Map<CheckBox, String> boxes,
            String item, String name, Set<String> there, Set<String> complete, Runnable update) {
        CheckBox box = new CheckBox(activity);
        box.setTextSize(16);
        box.setTextColor(Color.LTGRAY);
        if (complete.contains(item)) {
            box.setText(name + (basePresent() ? "   on this phone" : "   included"));
            box.setChecked(true);
            box.setEnabled(false);
        } else {
            box.setText(name + "   " + megabytes(content.bytes(Collections.singleton(item), there)));
            box.setChecked(chosen.contains(item));
            box.setOnCheckedChangeListener((view, on) -> {
                if (on) {
                    chosen.add(item);
                } else {
                    chosen.remove(item);
                }
                update.run();
            });
            boxes.put(box, item);
        }
        column.addView(box, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
    }

    /** Chosen tracks and events were being copied when the app ended. */
    private static void unfinishedScreen(LauncherActivity activity) {
        chosen.clear();
        chosen.addAll(ContentList.unfinished(dataDir));
        LinearLayout column = column(activity, "Adding tracks did not finish");
        text(activity, column, "Still to copy: " + megabytes(content.bytes(chosen,
                GridImporter.journal(dataDir).keySet())) + " for " + chosenNames()
                + ". Without them the parts copied so far are removed.");
        LinearLayout row = row(activity, column);
        Button resume = button(activity, row, "Continue", v -> run(activity, savedTree(activity), false));
        button(activity, row, "Choose GRID folder", v -> pick(activity));
        button(activity, row, "Play without them", v -> {
            try {
                content.drop(dataDir, manifest);
            } catch (IOException e) {
                problem(activity, "The unfinished tracks could not be removed.", e, false);
                return;
            }
            chosen.clear();
            activity.startGame();
        });
        show(activity, column, resume);
    }

    private static void resumeScreen(LauncherActivity activity) {
        GridImporter.Manifest selected = GridImporter.resumeManifest(dataDir, manifest);
        long remaining = GridImporter.remainingBytes(dataDir, selected);
        long total = selected.totalBytes();
        LinearLayout column = column(activity, "The last import did not finish");
        text(activity, column, "Copied " + megabytes(total - remaining) + " of "
                + megabytes(total) + ". Continue from there with the same folder, or choose "
                + "another one.");
        LinearLayout row = row(activity, column);
        Button resume = button(activity, row, "Continue", v -> run(activity, savedTree(activity), false));
        button(activity, row, "Choose GRID folder", v -> pick(activity));
        show(activity, column, resume);
    }

    private static void progressScreen(LauncherActivity activity, String what) {
        LinearLayout column = column(activity, what);
        column.setGravity(Gravity.CENTER);
        ProgressBar progress = new ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal);
        progress.setMax(1000);
        column.addView(progress, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        TextView line = text(activity, column, "");
        line.setGravity(Gravity.CENTER);
        show(activity, column, null);
        bar = progress;
        status = line;
    }

    private static void problemList(LauncherActivity activity, String titleText, String body,
            List<String> items, boolean offerAnyway) {
        StringBuilder text = new StringBuilder(body);
        int count = Math.min(items.size(), 12);
        for (int i = 0; i < count; i++) {
            text.append("\n  ").append(items.get(i));
        }
        if (items.size() > count) {
            text.append("\n  … and ").append(items.size() - count).append(" more");
        }
        Log.w(TAG, "import: " + titleText + " " + items);
        LinearLayout column = column(activity, titleText);
        text(activity, column, text.toString());
        LinearLayout row = row(activity, column);
        Button choose = button(activity, row, "Choose another folder", v -> pick(activity));
        if (offerAnyway) {
            button(activity, row, "Use these files anyway",
                    v -> run(activity, savedTree(activity), true));
        }
        button(activity, row, "Close", v -> activity.finish());
        show(activity, column, choose);
    }

    /** An error: on screen and in Download/GRID-Reassembly/import-*.txt. */
    private static void problem(LauncherActivity activity, String what, Throwable error,
            boolean offerRetry) {
        StringWriter text = new StringWriter();
        text.append(what).append('\n');
        if (error != null) {
            error.printStackTrace(new PrintWriter(text));
        }
        Log.e(TAG, "import: " + text);
        String logPath = CrashLog.write(activity, "import", text.toString());
        LinearLayout column = column(activity, "The import stopped");
        text(activity, column, what + (error == null ? "" : "\n\n" + error)
                + (logPath == null ? "" : "\n\nLog file: " + logPath));
        LinearLayout row = row(activity, column);
        Button first = null;
        if (offerRetry && savedTree(activity) != null) {
            first = button(activity, row, "Try again", v -> run(activity, savedTree(activity), false));
        }
        Button choose = button(activity, row, "Choose GRID folder", v -> pick(activity));
        button(activity, row, "Close", v -> activity.finish());
        show(activity, column, first != null ? first : choose);
    }

    // ---- Picker ---------------------------------------------------------

    private static void pick(LauncherActivity activity) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        // Start in Documents, where the steps suggest copying the folder.
        intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri(
                "com.android.externalstorage.documents", "primary:Documents"));
        try {
            activity.startActivityForResult(intent, PICK);
        } catch (RuntimeException e) {
            problem(activity, "This phone has no folder picker (ACTION_OPEN_DOCUMENT_TREE).", e, false);
        }
    }

    static void picked(LauncherActivity activity, int requestCode, int resultCode, Intent data) {
        if (requestCode != PICK) {
            return;
        }
        Uri tree = data == null ? null : data.getData();
        if (resultCode != Activity.RESULT_OK || tree == null) {
            return; // cancelled: the screen stays
        }
        try {
            activity.getContentResolver().takePersistableUriPermission(
                    tree, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (SecurityException e) {
            Log.w(TAG, "import: no persistable permission for " + tree, e);
        }
        prefs(activity).edit().putString(TREE, tree.toString()).apply();
        Log.i(TAG, "import: picked " + tree);
        run(activity, tree, false);
    }

    private static SharedPreferences prefs(Activity activity) {
        return activity.getSharedPreferences(PREFS, Activity.MODE_PRIVATE);
    }

    /** The picked folder, while the app may still read it. */
    private static Uri savedTree(Activity activity) {
        String saved = prefs(activity).getString(TREE, null);
        if (saved == null) {
            return null;
        }
        Uri tree = Uri.parse(saved);
        for (UriPermission permission : activity.getContentResolver().getPersistedUriPermissions()) {
            if (permission.getUri().equals(tree) && permission.isReadPermission()) {
                return tree;
            }
        }
        return null;
    }

    // ---- Import ---------------------------------------------------------

    private static void run(LauncherActivity activity, Uri tree, boolean acceptMismatches) {
        if (tree == null) {
            pick(activity);
            return;
        }
        synchronized (ImportFlow.class) {
            if (worker != null) {
                return;
            }
            shown = activity;
            finished = false;
            activity.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            progressScreen(activity, "Checking the GRID folder");
            byte[] settings;
            try {
                settings = readAsset(activity, GridImporter.ASSET_ROOT + "/" + GridImporter.SETTINGS);
            } catch (Exception e) {
                problem(activity, "Cannot read the settings template of this APK.", e, false);
                return;
            }
            SafTree source = new SafTree(activity.getContentResolver(), tree);
            worker = new Thread(() -> work(source, settings, acceptMismatches), "grid-import");
            worker.start();
        }
    }

    private static byte[] readAsset(Activity activity, String path) throws Exception {
        try (InputStream in = activity.getAssets().open(path)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[4096];
            int read;
            while ((read = in.read(buffer)) > 0) {
                out.write(buffer, 0, read);
            }
            return out.toByteArray();
        }
    }

    private interface Step {
        void run(LauncherActivity activity);
    }

    /** Runs on the UI thread of the activity currently shown, if any. */
    private static void post(Step step) {
        LauncherActivity activity;
        synchronized (ImportFlow.class) {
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

    private static void work(SafTree source, byte[] settings, boolean acceptMismatches) {
        long started = System.nanoTime();
        try {
            GridImporter.Resolver resolver = GridImporter.locate(source);
            if (resolver == null) {
                post(a -> problemList(a, "No GRID folder there",
                        "The picked folder has no grid.exe, and neither has any folder directly "
                                + "inside it. Pick the GRID folder you copied from your installation "
                                + "(the one with grid.exe).", java.util.Collections.emptyList(), false));
                return;
            }
            // Chosen tracks and events come after the base list, whose files they build on.
            Set<String> added = new TreeSet<>(chosen);
            boolean withBase = added.isEmpty() || !basePresent();
            GridImporter.Manifest wanted = added.isEmpty() ? null : content.manifest(added);
            GridImporter.Check check = GridImporter.check(resolver, withBase ? manifest : wanted);
            GridImporter.Manifest base = withBase ? check.manifest : null;
            long remaining = GridImporter.remainingBytes(dataDir, check.manifest);
            if (withBase && wanted != null) {
                GridImporter.Check more = GridImporter.check(resolver, wanted);
                check.missing.addAll(more.missing);
                check.wrongSize.addAll(more.wrongSize);
                remaining += content.bytes(added, content.paths(dataDir, manifest));
            }
            if (!check.ok() && !(acceptMismatches && check.usable())) {
                java.util.List<String> items = new java.util.ArrayList<>();
                for (String path : check.missing) {
                    items.add("missing: " + path);
                }
                for (String path : check.wrongSize) {
                    items.add("different size: " + path);
                }
                if (check.usable()) {
                    post(a -> problemList(a, "Some game files are changed",
                            "These files have another size than in the supported installation. A mod or "
                                    + "a patch may have changed them; you can use them as they are. If you "
                                    + "changed nothing, the copy did not finish: copy the GRID folder again.",
                            items, true));
                    return;
                }
                post(a -> problemList(a, "Some game files are missing",
                        "The folder has grid.exe but lacks files the game needs, or has files of "
                                + "another size (another version, or a copy that did not finish). "
                                + "Copy the whole GRID folder again and pick it.", items, false));
                return;
            }
            long free = dataDir.getUsableSpace();
            if (free < remaining + SPARE_BYTES) {
                long needed = remaining + SPARE_BYTES;
                post(a -> problemList(a, "Not enough free space",
                        "The import needs about " + megabytes(needed)
                                + " more; " + megabytes(free) + " are free. Free some space and "
                                + "choose the folder again.", java.util.Collections.emptyList(), false));
                return;
            }
            if (base != null) {
                post(a -> progressScreen(a, "Copying the game data"));
                if (!copy(resolver, base, acceptMismatches)) {
                    return;
                }
                post(a -> progressScreen(a, "Checking grid.exe"));
                String error = NativeCheck.deriveTables(new File(dataDir, GridImporter.GRID).getPath());
                if (error != null) {
                    post(a -> problem(a, "The game's parameters could not be read from grid.exe: "
                            + error, null, false));
                    return;
                }
                GridImporter.finish(dataDir, base, settings);
            }
            if (wanted != null) {
                post(a -> progressScreen(a, "Copying the chosen tracks and events"));
                ContentList.begin(dataDir, added);
                if (!copy(resolver, wanted, acceptMismatches)) {
                    return;
                }
                ContentList.finish(dataDir);
                chosen.clear();
            }
            Log.i(TAG, "import: done in " + (System.nanoTime() - started) / 1_000_000 + " ms, added "
                    + added + (acceptMismatches ? " (files with other contents accepted)" : ""));
            finished = true;
            post(LauncherActivity::startGame);
        } catch (Throwable e) {
            post(a -> problem(a, "The import failed.", e, true));
        } finally {
            synchronized (ImportFlow.class) {
                worker = null;
            }
        }
    }

    /** Copies one list; false after showing the files whose contents differ. */
    private static boolean copy(GridImporter.Resolver resolver, GridImporter.Manifest files,
            boolean acceptMismatches) throws IOException {
        long[] lastShown = {0};
        List<String> mismatches = GridImporter.copy(resolver, files, dataDir, acceptMismatches,
                (done, total, path) -> {
                    long now = System.nanoTime();
                    if (done == total || now - lastShown[0] > 100_000_000L) {
                        lastShown[0] = now;
                        post(a -> showProgress(done, total, path));
                    }
                });
        if (!mismatches.isEmpty()) {
            post(a -> problemList(a, "Some files differ from the expected version",
                    "These files have the right size but differ from the supported installation. "
                            + "Copy them again from your installation, "
                            + "or use them anyway (the game may then fail to start):",
                    mismatches, true));
        }
        return mismatches.isEmpty();
    }

    private static void showProgress(long done, long total, String path) {
        if (bar == null) {
            return;
        }
        bar.setProgress(total == 0 ? 1000 : (int) (done * 1000 / total));
        status.setText(String.format(Locale.ROOT, "%d of %d MB\n%s", done >> 20, total >> 20, path));
    }

    // ---- Keys -----------------------------------------------------------

    /**
     * A pad's A presses the focused button (Android also maps it to
     * DPAD_CENTER, but not on every pad); B and Back go back. D-pad and stick
     * focus moves are Android's own.
     */
    static boolean key(LauncherActivity activity, KeyEvent event) {
        if (shown != activity) {
            return false;
        }
        int code = event.getKeyCode();
        if (code == KeyEvent.KEYCODE_BUTTON_A) {
            if (event.getAction() == KeyEvent.ACTION_UP) {
                View focus = activity.getCurrentFocus();
                if (focus != null && focus.isClickable()) {
                    focus.performClick();
                }
            }
            return true;
        }
        if (code == KeyEvent.KEYCODE_BUTTON_B) {
            if (event.getAction() == KeyEvent.ACTION_UP && !back(activity)) {
                activity.finish();
            }
            return true;
        }
        return false;
    }

    /** True when Back is handled here: ignored while the copy runs. */
    static boolean back(LauncherActivity activity) {
        return shown == activity && worker != null;
    }
}
