package org.reassembly.grid;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.FileInputStream;
import java.io.OutputStream;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

/**
 * The tracks and events a player can add to the base import, read from
 * {@code assets/grid-import/content.txt} (written by
 * {@code grid-app --phone-content} from the game's own data,
 * docs/ANDROID_TRACKS.md). The player chooses tracks and events; an event
 * brings its cars. Items are named {@code track:…}, {@code car:…} and
 * {@code event:…}.
 *
 * <p>Plain Java without Android classes, like {@link GridImporter}.
 */
final class ContentList {
    static final String ASSET = "content.txt";
    static final String HEADER = "grid-content 1";
    /** In the data folder while chosen items are copied: one item per line. */
    static final String ADDING = ".import-adding";

    static final class Event {
        final String key;
        final String name;
        /** Starts with any of its cars; the others need them all. */
        final boolean anyCar;
        final List<String> cars;
        final List<String> tracks;

        Event(String key, String name, boolean anyCar, List<String> cars, List<String> tracks) {
            this.key = key;
            this.name = name;
            this.anyCar = anyCar;
            this.cars = cars;
            this.tracks = tracks;
        }

        String item() {
            return "event:" + key;
        }
    }

    final String version;
    /** Track key to its name, in the list's order. */
    final Map<String, String> tracks = new LinkedHashMap<>();
    final Map<String, String> cars = new LinkedHashMap<>();
    final List<Event> events = new ArrayList<>();
    private final List<GridImporter.Entry> entries = new ArrayList<>();
    /** The items that need the entry of the same index. */
    private final List<List<String>> owners = new ArrayList<>();

    private ContentList(String version) {
        this.version = version;
    }

    static ContentList parse(Reader reader) throws IOException {
        BufferedReader lines = new BufferedReader(reader);
        if (!HEADER.equals(lines.readLine())) {
            throw new IOException(ASSET + ": unknown header");
        }
        String versionLine = lines.readLine();
        if (versionLine == null || !versionLine.startsWith("version ")) {
            throw new IOException(ASSET + ": missing version line");
        }
        ContentList list = new ContentList(versionLine.substring(8).trim());
        String line;
        int number = 2;
        while ((line = lines.readLine()) != null) {
            number++;
            if (line.isEmpty()) {
                continue;
            }
            String[] f = line.split("\t", -1);
            if (f.length == 3 && f[0].equals("track")) {
                list.tracks.put(f[1], f[2]);
            } else if (f.length == 3 && f[0].equals("car")) {
                list.cars.put(f[1], f[2]);
            } else if (f.length == 6 && f[0].equals("event")) {
                list.events.add(new Event(f[1], f[2], f[3].equals("any"),
                        Arrays.asList(f[4].split(",")), Arrays.asList(f[5].split(","))));
            } else if (f.length == 4) {
                list.entries.add(GridImporter.entry(f[0], f[1], f[2], ASSET + " line " + number));
                list.owners.add(Arrays.asList(f[3].split(",")));
            } else {
                throw new IOException(ASSET + " line " + number + ": not understood");
            }
        }
        return list;
    }

    private Event event(String item) {
        for (Event event : events) {
            if (event.item().equals(item)) {
                return event;
            }
        }
        return null;
    }

    /** The chosen tracks and events with the cars the events need. */
    Set<String> withCars(Collection<String> chosen) {
        Set<String> items = new TreeSet<>(chosen);
        for (String item : chosen) {
            Event event = event(item);
            if (event != null) {
                for (String car : event.cars) {
                    items.add("car:" + car);
                }
            }
        }
        return items;
    }

    /** Every file the items need, for {@link GridImporter#check} and {@link GridImporter#copy}. */
    GridImporter.Manifest manifest(Collection<String> chosen) {
        Set<String> items = withCars(chosen);
        List<GridImporter.Entry> files = new ArrayList<>();
        for (int i = 0; i < entries.size(); i++) {
            if (!Collections.disjoint(owners.get(i), items)) {
                files.add(entries.get(i));
            }
        }
        return new GridImporter.Manifest(version, files, Collections.emptyMap());
    }

    /**
     * Paths that are on the phone: the journal's, the base list's when its import comes first, and
     * files with the right size that came another way, such as over a cable.
     */
    Set<String> paths(File dataDir, GridImporter.Manifest base) {
        Set<String> paths = new HashSet<>(GridImporter.journal(dataDir).keySet());
        for (GridImporter.Entry entry : base.entries) {
            paths.add(entry.path);
        }
        File grid = new File(dataDir, GridImporter.GRID);
        for (GridImporter.Entry entry : entries) {
            // A size of 0 is also what a missing file reports.
            if (entry.size > 0 && !paths.contains(entry.path)
                    && new File(grid, entry.path).length() == entry.size) {
                paths.add(entry.path);
            }
        }
        return paths;
    }

    /** Bytes the chosen items add to the files that are there. */
    long bytes(Collection<String> chosen, Set<String> there) {
        long total = 0;
        for (GridImporter.Entry entry : manifest(chosen).entries) {
            if (!there.contains(entry.path)) {
                total += entry.size;
            }
        }
        return total;
    }

    /** The tracks and events that lack no file. */
    Set<String> complete(Set<String> there) {
        Set<String> lacking = new HashSet<>();
        for (int i = 0; i < entries.size(); i++) {
            if (!there.contains(entries.get(i).path)) {
                lacking.addAll(owners.get(i));
            }
        }
        Set<String> complete = new TreeSet<>();
        for (String track : tracks.keySet()) {
            complete.add("track:" + track);
        }
        for (Event event : events) {
            if (Collections.disjoint(withCars(Collections.singleton(event.item())), lacking)) {
                complete.add(event.item());
            }
        }
        complete.removeAll(lacking);
        return complete;
    }

    /** Whether the event runs with these items: its cars are there. */
    private boolean runs(Event event, Set<String> items, Set<String> there) {
        if (items.contains(event.item())) {
            return true;
        }
        if (!event.anyCar) {
            return complete(there).contains(event.item());
        }
        Set<String> all = withCars(items);
        for (String car : event.cars) {
            if (all.contains("car:" + car)
                    || bytes(Collections.singleton("car:" + car), there) == 0) {
                return true;
            }
        }
        return false;
    }

    /**
     * What a choice still lacks, in words: a track where nothing could be
     * raced, or an event without a place.
     */
    List<String> hints(Set<String> chosen, Set<String> there) {
        Set<String> items = new TreeSet<>(chosen);
        items.addAll(complete(there));
        List<String> hints = new ArrayList<>();
        List<Event> running = new ArrayList<>();
        for (Event event : events) {
            if (runs(event, items, there)) {
                running.add(event);
            }
        }
        for (Map.Entry<String, String> track : tracks.entrySet()) {
            if (!chosen.contains("track:" + track.getKey())) {
                continue;
            }
            boolean used = false;
            for (Event event : running) {
                used |= event.tracks.contains(track.getKey());
            }
            if (!used) {
                hints.add(track.getValue() + " needs one of its events: " + eventsAt(track.getKey()));
            }
        }
        for (String item : chosen) {
            Event event = event(item);
            if (event == null) {
                continue;
            }
            boolean placed = false;
            for (String track : event.tracks) {
                placed |= items.contains("track:" + track);
            }
            if (!placed) {
                hints.add(event.name + " needs one of its tracks: " + names(event.tracks));
            }
        }
        return hints;
    }

    private String eventsAt(String track) {
        List<String> names = new ArrayList<>();
        for (Event event : events) {
            if (event.tracks.contains(track)) {
                names.add(event.name);
            }
        }
        return String.join(", ", names);
    }

    /** The names of an event's tracks. */
    String names(List<String> keys) {
        List<String> names = new ArrayList<>();
        for (String key : keys) {
            names.add(tracks.getOrDefault(key, key));
        }
        return String.join(", ", names);
    }

    // ---- A copy that is under way ----------------------------------------

    /** Notes the chosen items before their first file is copied. */
    static void begin(File dataDir, Collection<String> chosen) throws IOException {
        try (OutputStream out = new FileOutputStream(new File(dataDir, ADDING))) {
            out.write((String.join("\n", chosen) + "\n").getBytes(StandardCharsets.UTF_8));
        }
    }

    /** The items of a copy that did not finish; empty when there is none. */
    static Set<String> unfinished(File dataDir) {
        Set<String> items = new TreeSet<>();
        File file = new File(dataDir, ADDING);
        if (file.isFile()) {
            try (BufferedReader in = new BufferedReader(new InputStreamReader(
                    new FileInputStream(file), StandardCharsets.UTF_8))) {
                String line;
                while ((line = in.readLine()) != null) {
                    if (!line.isEmpty()) {
                        items.add(line);
                    }
                }
            } catch (IOException e) {
                return items;
            }
        }
        return items;
    }

    static void finish(File dataDir) throws IOException {
        File file = new File(dataDir, ADDING);
        if (file.exists() && !file.delete()) {
            throw new IOException("cannot delete " + file);
        }
    }

    /**
     * Gives up an unfinished copy: the menu offers a track or car as soon as
     * its folder is there, so files of an item that is not complete go,
     * unless the base list or a complete item needs them too.
     */
    void drop(File dataDir, GridImporter.Manifest base) throws IOException {
        Set<String> unfinished = unfinished(dataDir);
        Map<String, String> done = GridImporter.journal(dataDir);
        Set<String> kept = new HashSet<>();
        for (GridImporter.Entry entry : base.entries) {
            kept.add(entry.path);
        }
        for (GridImporter.Entry entry : manifest(complete(paths(dataDir, base))).entries) {
            kept.add(entry.path);
        }
        File grid = new File(dataDir, GridImporter.GRID);
        for (GridImporter.Entry entry : manifest(unfinished).entries) {
            if (kept.contains(entry.path)) {
                continue;
            }
            File file = new File(grid, entry.path);
            new File(file.getPath() + ".part").delete();
            // Only what this import copied, never files put there another way.
            if (done.remove(entry.path) != null && file.exists() && !file.delete()) {
                throw new IOException("cannot delete " + file);
            }
            // Empty folders would still look like a track or a car.
            for (File folder = file.getParentFile(); folder != null && !folder.equals(grid)
                    && folder.delete(); folder = folder.getParentFile()) {
                continue;
            }
        }
        GridImporter.rewriteJournal(dataDir, done);
        finish(dataDir);
    }
}
