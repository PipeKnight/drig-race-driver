# GRID Autosport tracks as added tracks

Recorded 31 December 2026. `tools/import_autosport_track.py` turns a track of the owner's own GRID Autosport into a DRIG mod with a track of its own. It replaces nothing. Both installations are only read, and the result stays under ignored `local/`: it holds the games' files and is never shared.

Markers: **[O]** observed in files or a run. **[I]** an interpretation that they do not prove.

## 1. Use

```powershell
$as = "D:\SteamLibrary\steamapps\common\GRID Autosport"; $grid = "D:\SteamLibrary\steamapps\common\Grid"
cargo build --release -p grid-probes --bin grid-track-mesh --bin grid-track-pack   # once
python -I tools\import_autosport_track.py $as $grid                                 # list the tracks
python -I tools\import_autosport_track.py $as $grid brands_hatch                    # all layouts, reversed ones too
python -I tools\import_autosport_track.py $as $grid sepang/0,1 --title "Sepang" --pack 5  # two layouts
```

- The mod appears as `local/mods/<track>`. Copy that folder into `DRIG-data/mods`. It needs DRIG v0.1.5 or later.
- **`--pack`** (4 to 9) must differ between installed tracks, so at most six added tracks fit at once. By default the script takes the first number that no mod in `local/mods` has.
- **Layouts.** One mod holds all chosen layouts of a track, under Autosport's own names. Each keeps a track folder of its own (`sepang`, `sepang_1`, about 125 MB each); one `track` row makes them one location in the menus.
- **Drift circuits.** They are offered for Drift Battle and Drift GP instead of races (`grid-track-pack --drift STEM` copies the two Race Day rows GRID uses for eight cars). Autosport starts two cars there, so `drift_slots()` adds six slots behind them, in rows of two 8 m apart along the course. DRIG v0.1.5 has no base results for added routes, so by its code the virtual rivals of Drift GP score 0; the seven cars of Drift Battle are real opponents. Autosport's drift zones are not carried over, because GRID scores the whole lap. `--drift 0,2` ("+ drift" in the app) offers the same two events on race layouts, besides their races.
- **`--out`** writes the mod to another folder under `local/`, and `--json` lists the tracks for other programs.
- **`--view`** (default 3) multiplies the distance at which objects vanish.
- **Career.** `--career europe|usa|japan` (only in the script; the app makes events of your own instead, see below) puts the track into the career events of that region and the global ones; without it the track is in Race Day only. `grid-track-pack --career N` adds one `event_track_pool` row per event, which DRIG merges from packs. The row copies the event's own middle race and keeps its distance in laps. Its `order_index` is -1, so an event's first run takes one race on each added track. Later runs take the layouts driven least. Left out are head-to-heads, Le Mans, Drift GP and other events of one race, and fields larger than the start grid (16 slots in the cities).
- **`--filler`** names the GRID route that gives the sky, lighting, effects and Race Day rows (default Donington route_0).
- An existing mod folder is not overwritten.

### Track Converter, a window for the script

`tools/track-converter` (egui, a workspace of its own) picks tracks and layouts, converts a list of them and installs them in the DRIG folder. It finds free pack numbers, refuses while DRIG runs, starts DRIG on a layout, and removes tracks. The version that an install displaces goes to `local/track-converter/previous`, where Undo finds it. The program must stay inside the repository, because it runs the script.

The track list is split into tracks that GRID lacks and tracks it has too. The installed tracks form a tree: each opens to its layouts, with start buttons per layout (Race, and Battle and GP where drift events are offered) and the map and length of the one pointed at. The drift buttons set `type` and `route` under `[event]` in DRIG's `settings.ini`, as the menu does, and start DRIG with `--race`; `--track` would start a race where a layout has both. Remove deletes a track with its earlier version after a second click; Undo brings back the version that the last install replaced.

**Events.** The Events tab makes career events of the player's own, on added tracks and GRID's own circuits, without converting anything again. An event has a name, up to five races with their laps, a prize, and an event of GRID whose cars, opponents and rules it takes (races or Drift Battle). All of them form one mod, `my-events`, with one database pack: one `tier` and per event the rows of `event`, `event_driver` (12 at most), `event_vehicle` and `event_track_pool`. DRIG v0.1.5 lists them as **MY EVENTS** under GRID World > Race Events and treats them like the original packs' events ([DLC_PACKS.md](DLC_PACKS.md) section 4.2): a team is needed, they pay money and no reputation, and the opponents have the rank Rookie.

- The mod takes one of the six pack numbers, so five tracks fit beside it.
- `events.json` in the mod is the list, with the tracks named by folder. After every install, removal or Undo of a track the app builds the pack anew from it. A race whose track is missing is left out until the track is back.
- Row ids start at 20,000. An event keeps its number, by which a saved career knows it.
- On an event's first run DRIG drives the races in their order, but a second layout of the same place comes after the others. Later runs start with the layouts driven least.

```powershell
cargo build --release --manifest-path tools/track-converter/Cargo.toml
```

With the `windows-gnu` toolchain and no MinGW, cargo stops at `dlltool ... CreateProcess`, because Rust's bundled dlltool needs an assembler. LLVM's works without one: `rustup component add llvm-tools`, copy its `llvm-ar.exe` to `llvm-dlltool.exe`, and set `RUSTFLAGS="-Cdlltool=PATH\llvm-dlltool.exe -Clinker=rust-lld.exe -Clink-self-contained=yes"`. With the GNU linker and these libraries the program builds but crashes at its start.

## 2. What is converted [O]

| Autosport | GRID form |
|---|---|
| `*.pssg` | Unpacked from gzip; the content is ordinary PSSG |
| `track.jpk` | Bounds per chunk; triangle `v0 = a<<2 \| b>>6`, `v0+c`, `v0+d`, material `b&7`. Decoded to a mesh and rebuilt by `grid-track-mesh` |
| Surface codes | GRID keys by the `MECHANICS` names of both `surface_materials.xml`; an unknown code becomes `DEFA` and is reported |
| `progress_track.xml` 3.0.0 | 2.0.0; each gate's crossing becomes a course point |
| `ai_track.xml`, `ai_vehicle_track.xml` | Optimal line only, brake lines renumbered. A GRID class without data of its own takes the touring data. Seven drift circuits have no class file or an empty one; there every class takes the racing line's own braking data |
| `grids.pssg` | `slot_010`, or `slot_010_r02` in the cities, renamed to `slot_10` |
| `ornaments.bin`, `trees.bin` | One list per object kind; night-only instances left out |
| `objects.ens`, `route_objecttypes.pssg` (text) | Binary PSSG with GRID's schema. Two physics names that GRID lacks take the nearest one |
| `crowd_standing2.bin` | `crowd_standing.bin`: 28 of the 36 bytes per person. Autosport's kinds join GRID's men, women and grandstand crowd; people on the road and on a cell border are dropped. A stand entry `gr_fin_N` is one picture of N seats of 0.735 m, centred on its position and running along its direction; it becomes N people. Above 30,000 people (GRID's largest crowd has 29,945) random seats stay empty. `--crowd 0.5` keeps half |
| `cloth.xml` | Binary XML. `clothFile.bin` is generated: each flag's model turned and moved onto the named points of its pole. `cloth.xml` numbers the flags of the shared library for the first layout; the others take that layout's shapes |
| (none) | `frontend/fe_DLC_N.pssg`, the outline on the Race Day page, drawn from the lap of `ai_track.xml` in the style of GRID's own (seen from the south, height times 0.6), under the layout's `minimap_file_string` |
| `ornament_attributes.xml`, `tree_attributes.xml` | Binary XML |
| `tracksplit.pssg` | §3 |
| Sponsor packs | Five sponsor files copied into the track's texture bank |

The layouts of the placement files come from the templates `ornaments.bt`, `trees.bt` and `vcqtc.bt` of [Ego-Engine-Modding](https://github.com/EgoEngineModding/Ego-Engine-Modding).

Neutral files of other GRID tracks stand in for terrain, grass and visibility, and for the crowd of a track without one (`NEUTRAL` in the script), because Donington's belong to places on Donington.

## 3. Ground materials

DRIG's plain fallback for later EGO tracks stretched one picture over a whole track section, and drew the near and far copies of a section together. The importer translates the materials instead:

- The far copies (`LOW_*` nodes) are removed.
- Autosport's `terrain_*` materials become `track_surface_simple.fx`, copied from the filler track. It blends two pictures on one coordinate set, so the tiling is written into the vertices: infield pictures by world position (`MapNUVScaleAndOffset` in metres) [I], road pictures by the first coordinate set.
- The second picture is weighted by vertex green (infield) or red (road, feathered infield) [I: from the vertex statistics and the result on screen, not from the shader code].
- The feathered infield is the only ground at its place (249,000 m² on Brands Hatch), so it is drawn solid.
- Markings become `decal.fx`.

Two rules hold for every track:

- The object library is `objects.pssg` and `route_objects.pssg` in one file. Names that both use get the suffix `~route` in the second.
- `ai_track.xml` keeps the closed lap only. Hockenheim and Barcelona also store side roads there, which DRIG refuses.

- `routesplit.pssg`, the road of the street circuits, gets the same ground conversion as `tracksplit.pssg`.
- Placed kinds that `ornament_attributes.xml` lacks (54 on Barcelona) take the track's median distances. DRIG's own default hides them at 100 m.
- The sun's height, direction and colour come from the track's `lighting_day.xml`. Both games measure the angles alike: Autosport's baked shadows of Chicago and Barcelona fall where GRID's reading says. The sun is weakened until level ground gets no more of its light than on the filler; a high sun at full strength turned the road white. Its colour is never yellower than Barcelona's. Donington's golden sun turned grey Autosport tarmac yellow.
- The highlight of road pictures is lowered to GRID's level, because Autosport stores two to four times more in the alpha channel.

- Object materials get GRID's `object_simple.fx`. DRIG does not know Autosport's shader names and lit those objects with a much brighter general material. Only Autosport's `Ref` shaders keep a sky reflection, lowered to the level of GRID's cities.
- Sun rays, fog cards and lamp glows are left out: DRIG drew them as solid dark shapes.
- The baked light of the ground (`terrain_lm_day.pssg`, one file per layout) becomes the alpha of GRID's `TMacroColour`, which darkens the road under bridges. Its own alpha, the shadow of Autosport's sun, is not used. The matching maps of buildings (`buildings_lm_day.pssg`) and the colour map of the ground are not carried over.
- Trees keep their full model three times farther than in Autosport (`--view`, as for the distance where objects vanish). Brands Hatch's trees turned into flat pictures at 85 m, where the change showed; now at 235 m. GRID's own tracks do so at up to about 170 m. At the densest point of the lap that is 364,000 tree triangles instead of 94,000.
- The static shade (`route.clm`), which DRIG reads for trees and spectators, comes from the layout's `shadow_map_day.clm`: a version word, then GRID's header and tree with 8 x 8 nodes of 68 bytes instead of 10 x 10 of 104. Both hold metres above the ground that the shade reaches; the cells are carried over unchanged. On six tracks the shade lies behind objects within 10 degrees of the sun of `lighting_day.xml`, so it fits the converted sun.
- City tracks get 0.55 of the filler's exposure limit `lumMin`. This is chosen by eye, not from either game: DRIG otherwise brightens a shaded street until it looks sunlit.
- Vertex numbers that are NaN or infinite become 0. Chicago has some in its texture coordinates, and DRIG refuses the whole track for one.
- Collision more than 3 m above a start slot is left out there. DRIG sets the cars down from far above, so on Chicago's Underpass Ring they landed on the bridge over the grid ("steep placement frame is unsupported"). The bridge stays visible.

The script reads the finished track back and stops with an error when a drawn material has no picture, a far copy is still drawn, a placed kind has no view distance, or fewer than 12 start slots exist. It cannot judge colours.

## 4. Not converted

- Colour and shadow maps of the sections, blend masks, the third layer, and the soft edge between kerbs and grass.
- Grass, marshals and photographers, night lights and animated screens.
- The sky and the rest of the lighting are the filler's; DRIG turns that sky to the new sun, but the sun painted in it stays at its old height. Replay cameras are too, so replays look from Donington's camera places.
- Resets, cut detection and speed advice were not checked. No full lap was recorded.

## 5. Tracks tried

On 2026-12-31 every track was converted once with all its layouts except the drift circuits: 18 of 22 convert. Istanbul Park, Jarama, Spa and Detroit do not yet. The first three have the name of a GRID track, and Jarama and Spa also lack a picture or a value; Detroit has only the derby stadium. A conversion that succeeds is no proof that DRIG loads it: only the tracks below and Chicago were started.

Each was converted with one command and started in DRIG v0.1.5 on 2026-12-31 (route_0, Pro Tuned, 11 opponents). Every scenery layer loaded and the view from the grid looks right. No full lap was recorded on any of them.

| Track | Lap, m | Scenery kinds | Scenery pieces | Start slots |
|---|---:|---:|---:|---:|
| Brands Hatch | 3,955 | 121 | 5,908 | 30 |
| Sepang | 5,552 | 175 | 3,555 | 30 |
| Red Bull Ring | 4,320 | 139 | 4,019 | 50 |
| Hockenheim | 4,570 | 145 | 1,467 | 30 |
| Barcelona (street) | 5,134 | 252 | 6,377 | 16 |
