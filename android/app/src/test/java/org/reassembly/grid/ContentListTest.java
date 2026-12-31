package org.reassembly.grid;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

/** Desktop tests of the choice of tracks and events (docs/ANDROID_TRACKS.md). */
public class ContentListTest {
    @Rule public TemporaryFolder temp = new TemporaryFolder();

    private static final String TOURING = "event:touring";
    private static final String DERBY = "event:derby";
    private final Map<String, String> owners = new TreeMap<>();
    private File game;
    private File data;
    private GridImporter.Manifest base;
    private ContentList list;

    @Before
    public void files() throws Exception {
        game = temp.newFolder("game");
        data = temp.newFolder("data");
        owners.put("cars/lac/lac.ned", "car:lac");
        owners.put("cars/bmw/bmw.ned", "car:bmw");
        owners.put("cars/stk/stk.ned", "car:stk");
        owners.put("audio/loc_usa.WIP", "track:usa/detroit,track:usa/washington");
        owners.put("tracks/europe/milan/route_0/track.jpk", "track:europe/milan");
        owners.put("tracks/usa/detroit/route_0/track.jpk", "track:usa/detroit");
        owners.put("tracks/usa/washington/route_0/track.jpk", "track:usa/washington");
        owners.put("tracks/usa/washington/route_1/track.jpk", "track:usa/washington");
        StringBuilder text = new StringBuilder("grid-content 1\nversion v1\n"
                + "track\teurope/milan\tMilan\ntrack\tusa/detroit\tDetroit\ntrack\tusa/washington\tWashington\n"
                + "car\tbmw\tBMW\ncar\tlac\tLacetti\ncar\tstk\tStock Car\n"
                + "event\trace\tRace\tany\tlac,bmw\teurope/milan\n"
                + "event\ttouring\tTouring Cars\tall\tlac,bmw\teurope/milan,usa/detroit\n"
                + "event\tderby\tDemolition Derby\tall\tstk\tusa/detroit\n");
        StringBuilder first = new StringBuilder("grid-import 1\nversion b1\n");
        for (Map.Entry<String, String> file : owners.entrySet()) {
            byte[] bytes = file.getKey().getBytes(StandardCharsets.UTF_8);
            File target = new File(game, file.getKey());
            target.getParentFile().mkdirs();
            Files.write(target.toPath(), bytes);
            String row = bytes.length + "\t"
                    + GridImporter.hex(MessageDigest.getInstance("SHA-256").digest(bytes)) + "\t" + file.getKey();
            text.append(row).append('\t').append(file.getValue()).append('\n');
            if (file.getKey().startsWith("cars/lac/") || file.getKey().contains("washington/route_0")) {
                first.append(row).append('\n');
            }
        }
        list = ContentList.parse(new StringReader(text.toString()));
        base = GridImporter.parse(new StringReader(first.toString()));
    }

    private static Set<String> set(String... items) {
        return new TreeSet<>(Arrays.asList(items));
    }

    private static List<String> paths(GridImporter.Manifest manifest) {
        List<String> paths = new ArrayList<>();
        for (GridImporter.Entry entry : manifest.entries) {
            paths.add(entry.path);
        }
        return paths;
    }

    private void copy(GridImporter.Manifest files) throws IOException {
        GridImporter.Tree tree = new GridImporter.Tree() {
            @Override
            public GridImporter.Node root() {
                return node(game);
            }

            private GridImporter.Node node(File file) {
                return new GridImporter.Node(file.getPath(), file.getName(), file.isDirectory(), file.length());
            }

            @Override
            public List<GridImporter.Node> children(GridImporter.Node directory) {
                List<GridImporter.Node> nodes = new ArrayList<>();
                for (File file : new File(directory.id).listFiles()) {
                    nodes.add(node(file));
                }
                return nodes;
            }

            @Override
            public InputStream open(GridImporter.Node file) throws IOException {
                return new FileInputStream(file.id);
            }
        };
        GridImporter.Resolver resolver = new GridImporter.Resolver(tree, tree.root());
        assertTrue(GridImporter.check(resolver, files).ok());
        assertTrue(GridImporter.copy(resolver, files, data, false, (done, total, path) -> {}).isEmpty());
    }

    private boolean onPhone(String path) {
        return new File(new File(data, "Grid"), path).isFile();
    }

    @Test
    public void anEventBringsItsCarsAndATrackItsSharedFiles() {
        assertEquals(Arrays.asList("cars/bmw/bmw.ned", "cars/lac/lac.ned"), paths(list.manifest(set(TOURING))));
        assertEquals(Arrays.asList("audio/loc_usa.WIP", "tracks/usa/detroit/route_0/track.jpk"),
                paths(list.manifest(set("track:usa/detroit"))));
    }

    @Test
    public void onlyWhatIsNotThereCounts() {
        Set<String> there = list.paths(data, base);
        assertEquals("cars/bmw/bmw.ned".length(), list.bytes(set(TOURING), there));
        // The base list has one of Washington's routes: the track is not complete yet.
        assertFalse(list.complete(there).contains("track:usa/washington"));
        assertEquals("audio/loc_usa.WIP".length() + "tracks/usa/washington/route_1/track.jpk".length(),
                list.bytes(set("track:usa/washington"), there));
        there.addAll(owners.keySet());
        assertEquals(set("track:europe/milan", "track:usa/detroit", "track:usa/washington",
                "event:race", TOURING, DERBY), list.complete(there));
    }

    @Test
    public void aTrackWithoutAnEventAndAnEventWithoutATrackAreNamed() {
        Set<String> there = list.paths(data, base);
        assertEquals(Collections.emptyList(), list.hints(set("track:europe/milan"), there));
        assertEquals(Arrays.asList("Detroit needs one of its events: Touring Cars, Demolition Derby"),
                list.hints(set("track:usa/detroit"), there));
        assertEquals(Arrays.asList("Demolition Derby needs one of its tracks: Detroit"),
                list.hints(set(DERBY), there));
        assertEquals(Collections.emptyList(), list.hints(set(DERBY, "track:usa/detroit"), there));
    }

    @Test
    public void anUnfinishedTrackIsDroppedAndTheRestStays() throws Exception {
        copy(base);
        copy(list.manifest(set("track:usa/detroit")));
        Set<String> adding = set("track:usa/washington", TOURING);
        ContentList.begin(data, adding);
        assertEquals(adding, ContentList.unfinished(data));
        // The app ended after one of the two files.
        copy(new GridImporter.Manifest("v1", list.manifest(set(TOURING)).entries, Collections.emptyMap()));
        File half = new File(data, "Grid/tracks/usa/washington/route_1/track.jpk.part");
        half.getParentFile().mkdirs();
        Files.write(half.toPath(), new byte[3]);

        list.drop(data, base);

        assertTrue(ContentList.unfinished(data).isEmpty());
        assertFalse("the menu would offer the route", half.getParentFile().exists());
        assertTrue(onPhone("tracks/usa/washington/route_0/track.jpk"));
        assertTrue("Detroit needs it", onPhone("audio/loc_usa.WIP"));
        assertTrue("complete", onPhone("cars/bmw/bmw.ned"));
        assertEquals(set("cars/bmw/bmw.ned", "cars/lac/lac.ned", "audio/loc_usa.WIP",
                "tracks/usa/detroit/route_0/track.jpk", "tracks/usa/washington/route_0/track.jpk"),
                new TreeSet<>(GridImporter.journal(data).keySet()));
    }

    @Test
    public void filesThatCameOverACableCountWhenTheirSizeIsRight() throws Exception {
        File file = new File(data, "Grid/tracks/europe/milan/route_0/track.jpk");
        file.getParentFile().mkdirs();
        Files.write(file.toPath(), new byte[3]);
        assertFalse(list.complete(list.paths(data, base)).contains("track:europe/milan"));
        Files.copy(new File(game, "tracks/europe/milan/route_0/track.jpk").toPath(), file.toPath(),
                java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        assertTrue(list.complete(list.paths(data, base)).contains("track:europe/milan"));
        // Giving up another copy leaves them alone.
        copy(base);
        ContentList.begin(data, set("track:europe/milan", "track:usa/detroit"));
        list.drop(data, base);
        assertTrue(onPhone("tracks/europe/milan/route_0/track.jpk"));
    }

    /** With the first import only: every track where its cars can race asks for nothing more. */
    @Test
    public void theFirstImportsCarsRunOnTheCommittedTracks() throws Exception {
        File folder = new File("src/main/assets/grid-import");
        try (java.io.Reader first = Files.newBufferedReader(new File(folder, "import.txt").toPath(), StandardCharsets.UTF_8);
                java.io.Reader more = Files.newBufferedReader(new File(folder, "content.txt").toPath(), StandardCharsets.UTF_8)) {
            GridImporter.Manifest imported = GridImporter.parse(first);
            ContentList committed = ContentList.parse(more);
            Set<String> there = committed.paths(data, imported);
            int free = 0;
            for (String track : committed.tracks.keySet()) {
                boolean raced = false;
                for (ContentList.Event event : committed.events) {
                    raced |= event.anyCar && event.tracks.contains(track);
                }
                assertEquals(track, raced, committed.hints(set("track:" + track), there).isEmpty());
                free += raced ? 1 : 0;
            }
            assertTrue(free > 10);
        }
    }

    @Test
    public void theCommittedListParses() throws Exception {
        File file = new File("src/main/assets/grid-import/content.txt");
        try (java.io.Reader reader = Files.newBufferedReader(file.toPath(), StandardCharsets.UTF_8)) {
            ContentList committed = ContentList.parse(reader);
            assertTrue(committed.tracks.size() > 10 && committed.events.size() > 10);
            for (ContentList.Event event : committed.events) {
                assertTrue(event.key, committed.cars.keySet().containsAll(event.cars)
                        && committed.tracks.keySet().containsAll(event.tracks));
            }
        }
    }
}
