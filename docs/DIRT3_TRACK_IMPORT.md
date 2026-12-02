# Dirt 3 track import probe: Shibuya, view only

Backlog row 163, owner queue Q18 (owner request 2026-12-01, F1049). A view-only probe: can DRIG draw a Dirt 3 track from the owner's own install next to GRID's? Shibuya is the first case, because GRID's `tracks/japan/shibuya` gives a reference for the same place. The study of formats, halos and glints is in [DIRT3_STUDY.md](DIRT3_STUDY.md).

The rules are those of the study (owner 2026-11-24 and 2026-11-27):
- Dirt 3 files are read from the owner's install. They are never shipped, never copied into the repository or a release, and its executables are never run.
- Captures and links stay under ignored `local/dirt3/`.
- Everything here is non-original and opt-in. Whether a drivable import follows is the owner's decision.

Markers: **[O]** is an observation from the files or a run. **[I]** is an interpretation that they do not prove.

## 1. How the probe opens a Dirt 3 track

No Dirt 3 switch was added. The probe uses the general mods overlay ([MODS.md](MODS.md)): a `--settings` ini with `[game] mods = <folder>` puts that folder in front of the install.

- **The mount.** The Dirt 3 route files go into a mod folder under GRID's own path `tracks/japan/shibuya/`, so they replace GRID's Shibuya.
  - They are hard links to the install's files on the same drive, under `local/dirt3/mods-replace/`. That costs no copy. Hard links are needed because the overlay walk does not follow junctions.
  - Files that GRID has and Dirt 3 lacks still come from GRID's install, so GRID's lighting, sky, effects and crowd stand in [I]. Among them are `lighting.xml`, `sky.pssg`, `effects.xml`, `start_lights.xml`, `grass.grs`, `ground_cover.*`, `route.clm` and `crowd_standing.bin`.
- **Why not an added region.** A new folder such as `tracks/d3_japan/shibuya` fails: [O] "no track model for ROUTE".
  - The database `track_model` row lookup runs in three places: grid-tools `environment.rs::flags`, `time_of_day.rs::Mode::for_route` and `ambience_audio.rs`.
  - A general fix is one shared lookup that falls back to default flags when a route has no row. It is part of the import work in §4, not of this probe.

## 2. What opens as is

### 2.1 Folder comparison [O]

GRID `tracks/japan/shibuya` against Dirt 3 `tracks/locations/japan/shibuya`, by file name (case ignored).

- **Routes.** GRID has route_0 to route_7. Dirt 3 has route_0, route_1, route_6 and route_7.
- **Track folder.** GRID has 31 entries and Dirt 3 has 33. Both have `tracksplit.pssg`, `land.pssg`, `objects.pssg`, `objecttypes.pssg`, `objectstextures.pssg`, `trees.pssg`, `treestextures.pssg`, `patchup_ot.pssg` and the cloth, wind, mud and LOD XMLs.
  - Only GRID: `lighting.xml`, `sky.pssg`, `effects.xml`, `start_lights.xml`, `grass.grs`, `ground_cover.pssg/.xml`, `organism_track_dataset.xml` and a track-level `track.jpk`.
  - Only Dirt 3: `lighting_day.xml`, the baked `ambientmaps_day.pssg`, `trackao_day.pssg`, `skymap_day.clm` and `bouncemap_day.clm`, `objects_snow.pssg`, `objects_wet.pssg`, `reflections.xml`, `waterdefs_day.xml`, `ground_cover_palette_day.xml`, `physics_surfaces.txt`, `basewind2.xml`, `cloth2.xml` and the organism/pfx datasets.
- **route_0.** Both have `routesplit.pssg`, `track.jpk`, `grids.pssg`, `objects.ens`, `ornaments.bin`, `trees.bin`, `progress_track.xml`, `ai_track.xml`, `boundarylines.cqtc`, `reducedmechanics.jpk` and `track.vis`.
  - Only GRID: `route.clm` and `crowd_standing.bin`.
  - Only Dirt 3 (48 files in all): `sky_day.pssg`, `shadow_map_day.clm`, `route_trackao_day.pssg`, `light_placement.xml`, `barrierlines/cameralines/resetlines.cqtc`, `crowd_standing.cns` and `crowd_standing2.bin`, `ornaments.xml`, `ornament_path_anims.pssg`, `trees.xml`, the water files (`iwater.*`, `niwater.*`), the cutscene, trigger and pfx XMLs, `steerassistdata.xml`, `vehicle_track_progress_data.xml` and a `game_modes` folder.
- [I] The pattern is a newer exporter of the same engine: the core track files keep their names, and lighting moved from one tuned file to baked per-condition maps (`*_day`).

### 2.2 Our readers on Dirt 3 files [O]

`grid-route-readers stages` (crates/grid-probes) runs the readers the app uses on one route. Dirt 3 was read through a junction that puts its Shibuya under GRID's path. Columns: GRID route_0, Dirt 3 route_0.

| Stage | GRID | Dirt 3 |
|---|---|---|
| `tracksplit.pssg` meshes | 379/379 | 291/291 after the `ST:half4` arm (§2.3); before it, an unsupported vertex stream |
| `objects.pssg` static meshes | 825 sources, 319 draws | 945 sources, 348 draws |
| `trees.pssg` | 8 | 5 |
| `grids.pssg` | ok | ok |
| `boundarylines.cqtc` | ok | ok |
| `track.jpk` collision (VCQTC) | ok | error: positive material count; triangles carry two flag bits (§5) |
| `progress_track.xml` | ok | error: exporter version 3.0.0 (GRID 2.0.0); the text layout is otherwise the same |
| `ai_track.xml` | ok | error at 0xa0: "only optimal AI racing lines supported" |
| `objects.ens` | ok | error: plain-text XML (`<PSSGFILE version="0.4.0.0beta">`, creator `CSSGXml`) instead of binary PSSG |
| `ornaments.bin` | ok | error: a different header (new chunked layout) |
| `start_lights.xml`, `sky.pssg` | present | missing (Dirt 3 has `sky_day.pssg`) |
| `land.pssg` (stage reader) | no supported static draws | the same: a limit of the stage reader, not of the file |

- **`objects.ens`** holds the same entity kinds as GRID's binary file, written as XML: 550 `TEMPLATEBASICENTITYINSTANCE`, 122 `TEMPLATEENTITYINSTANCE`, 32 `TEMPLATEENTITYREFERENCE` (uri `objecttypes.pssg#….max`) and `TEMPLATETRANSFORM` as 16 floats. [I] An XML front end to the existing PSSG tree would read it.
- **`ornaments.bin`** starts `0, 0x1c, 1, 0x50, 1, 0x68, 1, …`. [I] It reads as a table of (count, offset) chunks before the bounds, where GRID starts with the bounds at once.

### 2.3 Changes made for viewing

All of them are general: they act on any track, car or mod with the same data, and none names Shibuya or Dirt 3.

- **`ST:half4` vertex stream** (grid-formats `mesh.rs`). [O] Dirt 3 packs two UV sets into one half-float `ST` stream of four components. The reader now takes it as two UV pairs, the same way it already takes `ST:float4`. GRID files never use it, so GRID output is unchanged.
- **Layered terrain fallback** (grid-app `scene_load.rs`). [O] Dirt 3 terrain uses layered shaders whose diffuse comes from several blend layers; the material resolver found no single diffuse and left `Material #335!3` unresolved. The resolver now falls back to the lowest saved `TDiffuseSpecMap` layer. [I] That is the base layer; the blend weights are not applied, so blended verges look like their base surface.
- **Batch set from the shader group** (`scene_load.rs`). [O] Batched draws repeat ordinary geometry and stay omitted ([DONINGTON_SCENE.md](DONINGTON_SCENE.md)). GRID names their material `batchmaterial`; Dirt 3 numbers it (`batchmaterial!0`). The omitted set is now every material whose shader group is `batched_track.fx` (from `read_constants`), not one literal name, so both match.
- **Optional mod placement layers** (`scene_load::mod_supplied`, grid-app `main.rs`). [O] Dirt 3's `ornaments.bin`/`objects.ens` and its route `trees.bin` fail in our readers (§2.2; `trees.bin` with "inverted tree bounds"). When the mods overlay supplies such a file and it fails to parse, the layer is skipped with one log line (`route_objects skipped=mod_placements`, `source_trees skipped=mod_placements`). The install's own files stay strict: a GRID file that fails still stops the load, so the identity checks keep their meaning.
- **Probe tool** (grid-probes `grid-route-readers survey DIR`). It runs every reader we have on every file in a folder (two levels), by extension, and prints per-stage ok/error counts with texel formats and vertex streams. It serves this probe and the DiRT 1 study ([DIRT1_STUDY.md](DIRT1_STUDY.md)).

## 3. Matched views

Both columns are taken with the same DRIG build, the same `--scene donington` lighting and the same camera. The only difference is the `[game] mods` overlay: `local/dirt3/view/grid.ini` has no mods, and `replace.ini` mounts the Dirt 3 folder over GRID's `tracks/japan/shibuya`. The script is `local/dirt3/view/matched.sh`, and the 2x2 sheet is `local/dirt3/view/matched-sheet.png` (400x250 per cell, kept local because it shows game assets).

| View | GRID Shibuya | Dirt 3 Shibuya through the overlay |
|---|---|---|
| Route start slot (`--view start`) | Start lights, kerbs and road markings, shaded road | Road and ground patches only. The road is unshaded (`track_surface` 0 draws) and there are no lights or markings. |
| Fixed overview (`--camera -220,150,-260 --look-at 0,32,0`) | Full block of buildings and signs | Flat ground and road layout in the same world position, with no buildings or props |

**[O]** The Dirt 3 geometry lands in the same world coordinates as GRID's, and the road outline is recognisably the same street grid. What draws is the ground and road layer (`tracksplit`/`routesplit`). The building and prop layers do not draw: placement is in XML `.ens`, the ornament and tree layers are skipped, and ground cover is unavailable. This matches the render log in §2.2: 253 draws against GRID's 344.

**[I]** So the view probe proves that the container, the coordinates and the overlay path work. It does not show the look of the Dirt 3 track: that needs the medium items of §4 (road shading and placement layers) before a fair visual comparison is possible.

## 4. What a drivable import would still need

The view works with GRID's own sky, lighting and effects standing in (§1). Everything below is missing for driving. Each item is a general change for any Dirt 3 track, not a Shibuya one. The sizes are rough guesses **[I]**: *small* is a shared adapter of about a day's session, *medium* is a new reader or a reverse-engineered layout over a few sessions, and *large* is new behaviour.

| Need | What fails now [O] | Change | Size |
|---|---|---|---|
| Route without a database row | "no track model for ROUTE" for a new region (§1) | One shared `track_model` lookup with default flags, used by `environment.rs`, `time_of_day.rs` and `ambience_audio.rs` | small |
| Collision `track.jpk` | Positive material count; two flag bits per triangle (§5) | Accept both signs and mask the flag bits in `grid_formats::collision`, keeping GRID's files strict | small |
| Surfaces | Dirt 3 keys (`TSD*`, `COB+`, …) are unknown to GRID's tables (§5) | A mapping table by mechanics name, for example TSD → SMOOTHDRYTAR; a fallback for SNO, ROK, LEAF and MUD | small, larger if snow or mud should handle differently |
| `progress_track.xml` | Exporter version 3.0.0 is refused; the layout is otherwise GRID's | Accept the newer version after a field check | small |
| Start grid `grids.pssg` | Reads as is [O]; the start view uses it (§3) | none | — |
| `ai_track.xml` | "only optimal AI racing lines supported" | Read the other racing-line kinds, then decide what GRID's AI does with them | medium; AI tuning on a new layout is large |
| Road shading | `track_surface attached draws=0` (GRID: 303 of 303): the road draws through the generic material path without the wet, skid and macro layers | Map Dirt 3's road shader groups onto the track-surface path | medium |
| Placement layers | `objects.ens` is XML, `ornaments.bin` has a chunked header, the route `trees.bin` reports inverted bounds; all are skipped for a mod (§2.3) | An XML PSSG reader (same node kinds as GRID's binary `.ens`); the new ornament and tree-placement layouts | medium each |
| Lighting | Dirt 3 has `lighting_day.xml` and baked `ambientmaps_day`, `trackao_day`, `skymap_day.clm`; GRID's files stand in | Read the Dirt 3 lighting file and its baked maps, or tune a GRID-format `lighting.xml` per track | medium to large |
| Sky, start lights, effects, crowd, ground cover | Absent in Dirt 3 or in another form (`sky_day.pssg`, `crowd_standing.cns`, `waterdefs_day.xml`) | GRID stand-ins work for a view; own versions need the readers above | medium |
| Barrier, camera and reset lines | Dirt 3 ships `barrierlines/cameralines/resetlines.cqtc` beside `boundarylines.cqtc` | The format reads; using them is optional | small |
| Layout and handling | Dirt 3's Shibuya route_0 is a different, 42% dirt layout (§5) | A design question for the owner, not a format one | — |

- **Rough total [I].** A drivable time-trial on one Dirt 3 tarmac route (Monaco is the best candidate, §5) needs the five *small* rows plus road shading: about one to two weeks of sessions. Opponents need the AI row. A faithful look needs the lighting and placement rows: several more weeks.
- **What stays out of reach in any case.** Dirt 3 content is never shipped, so an import can only be a local, owner-side overlay, like this probe.

## 5. Surface types of the tarmac candidates

Data: each route_0 `track.jpk`. `grid-route-readers surfaces` sums the area of the collision triangles per material key. The track folder's `physics_surfaces.txt` only lists which keys occur.

- **Two collision differences [O].** These are the only ones met; the rest of the VCQTC layout matches GRID's.
  - The material count is stored positive (GRID: negative).
  - The top two bits of each triangle's first byte are set: 3 on most triangles, 0, 1 or 2 on the rest. With them masked, the index and material fields decode as in GRID. [I] They are per-triangle flags; their meaning was not traced.
  - The probe patches a private copy. `grid_formats::collision` stays strict.
  - One small `qt.info` chunk per file is not a collision chunk and is skipped.
- **Keys [O].** A Dirt 3 key is a three-letter code plus a fourth character:
  - `*` and `+` name the same surface; in the root `surface_materials.xml` they differ only by its `sheet` flag (`*` true, `+` false).
  - `LEAF`, `DEFA` and `RMBL` are full four-letter names.
  - The table there names the mechanics behind each code: TSD = `TARMAC_SMOOTHDRY`, TRD = `TARMAC_ROUGHDRY`, CON = `CONCRETE`, CNR = `CONCRETE_RIDGED`, COB = `COBBLES`, MET = `METAL`, DRT = `DIRT`, DBK = `DIRT_BANK`, GRS = `GRASS`, GLD = `GRAV_LIGHTDRY`, SNO = `SNOW`, SWS = `SNOW_SLUSHY`, GSL = `GRASS_LEAVES`, ROK = `ROCK`, WDB = `WOOD_BOARD`, MTS = `METAL_SLIDE`, RMBL = `RUMBLESTRIP`.
  - GRID's `surface_materials.xml` is the same BXML shape (`MATERIALS/MATERIAL/MECHANICS`) with other names, for example `SMOOTHDRYTAR` (STDR, SHTR), `COBBLESTONE` (COBL) and `CONCRETE`.

Area shares per route_0 (`*` and `+` added together; shares under 1% left out):

| Track | Area | Shares |
|---|---|---|
| GRID japan/shibuya, for reference | 138 493 m² | SHTR 56.1, COBL 38.6, SHTC 4.7, GRAS 0.5 |
| japan/shibuya | 61 904 m² | TSD 45.6, DRT 41.9, CON 7.0, MET 2.9, TRD 2.6 |
| monaco/monaco | 110 153 m² | TSD 91.6, CON 4.0, CNR 2.0, COB 1.5, DEFA 1.0 |
| uk/battersea | 551 839 m² | CON 41.4, TSD 26.7, GLD 14.4, DRT 7.7, WDB 7.0, MET 2.2 |
| usa/la_coliseum | 499 222 m² | CON 56.1, TSD 17.7, DRT 15.9, GRS 9.5 |
| france/monte_carlo_rally | 442 991 m² | SNO 36.3, ROK 21.6, TSD 18.5, LEAF 17.9, GSL 4.0, GLD 1.4 |

- **[I] Reading the shares.**
  - Monaco is a clean tarmac street circuit, the closest to GRID's own street tracks.
  - Battersea and LA Coliseum are mostly concrete and tarmac with dirt sections: mixed venues rather than circuits.
  - Dirt 3's Shibuya route_0 is under half the area of GRID's route_0 and about 42% dirt: another layout on the same streets, not GRID's circuit.
  - Monte Carlo is a snow and rock rally stage with tarmac in places: not a tarmac candidate for GRID's handling.
- **For a drivable import**, each Dirt 3 code needs a GRID surface: a small mapping table by mechanics name, for example TSD → SMOOTHDRYTAR and COB → COBBLESTONE. [I] SNO, SWS, ROK, LEAF and MUD have no GRID counterpart; they would need new surface tuning, or the route stays out.

## 6. Halos and glints on these routes [O unless marked]

Data: each route's `light_placement.xml`, with `hasVolume` and `hasInfluence` from `tracks/generic/light_definitions.xml`. The volume is the visible halo cone or sphere of DIRT3_STUDY.md §3; the influence is the light it casts on the scene.

| Track | Routes | Placed lights | With a halo volume | Light only, no halo | Lighting files |
|---|---|---|---|---|---|
| france/monte_carlo_rally | 8 | 186 | Monte_Tunnel 40, Monte_Tunnel_02 40, Monte_StreetLight 33 (spot, also lights the scene), core_event_mash_a 21, Monte_Snowmobile 14 | Core_Flood_1 38 | day, day_alt, night, snowing, wet |
| monaco/monaco | 10 | 192 | core_event_mash_a 25 | Monaco_Castle_Uplight 112, Core_Flood_1 55 | day, day_alt, night |
| usa/la_coliseum | 8 | 4 (routes 0 and 1) | Core_StreetLight_1 2, core_event_mash_a 2 | none | day, day_alt, night, wet; also `light_textures.pssg` |
| uk/battersea | 6 | 0 | none | none | day, day_alt, wet |
| japan/shibuya | 4 | 0 | none | none | day |

- Per route, Monte Carlo has 4 to 38 lights and Monaco 1 to 47.
- **[I]** Which route the game lights with `lighting_night.xml` is decided outside these files and was not traced.
- **Without a night variant, halos have nothing to show.**
  - Shibuya and Battersea place no lights at all.
  - LA Coliseum's four lights would barely show.
  - Halos and glints matter only on the night variants of Monte Carlo and, much less, Monaco. Monaco's 112 castle uplights are light-only spots, with no visible volume.
- **For Q17** (GRID's own night routes, through DRIG's own halo pass): the Dirt 3 import neither needs nor helps it. An imported night route would need the same halo pass, fed from `light_placement.xml` and `light_definitions.xml` instead of GRID's `street_lights.xml`.
