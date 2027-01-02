# Tracks of GRID Autosport and GRID 2: what their files share with GRID's

Recorded 1 January 2027 from the owner's own installations: GRID Autosport (Steam app 255220, build 4011980) and GRID 2 (44350, build 386216). Both were only read and their programs never started. Nothing of them is in the repository or in a release. The converter for Autosport is the work of GitHub user yomisimie (PR 135); this page is about the files and about what DRIG lacks for added tracks.

Marks: **[O]** seen in the files. **[T]** taken from the templates of [Ego-Engine-Modding](https://github.com/EgoEngineModding/Ego-Engine-Modding) (MIT, commit f3fe9ee). **[I]** interpretation.

## 1. Which places

- [O] Autosport has 22 places with circuits, GRID 2 has 13 with 79 routes (the menu's garages not counted).
- [O] Nine of GRID 2's places are in Autosport too: Algarve, Brands Hatch, Indianapolis, Red Bull Ring, Yas Marina, Barcelona, Chicago, Dubai and Paris. **New are Miami and the four point-to-point places: California, Cote d'Azur, Hong Kong and Okutama's mountain road.**
- [O] Many files of a shared place differ between the games (Brands Hatch: 90 differ, 19 are the same), so neither stands in for the other blindly.
- [O] GRID 2's lighting goes further for the shared places: 53 routes have day, a second day and night.

## 2. File by file

All 79 GRID 2 routes were read with the readers that PR 135 has for Autosport.

| File | Autosport | GRID 2 | Same reader? |
|---|---|---|---|
| `track.jpk` | 8 materials, triangle `a<<2 \| b>>6`, `b&7` | the same; 79 of 79 read | yes |
| Surface codes | all known to the PR's table on the two tracks converted | `DEF` on 26 routes and `GLL` on 6 are not in the table | two entries |
| `progress_track.xml` | 3.0.0 | 74 of 79; the other five are the LiveRoutes, type `dynamic`, with several gate lists | yes |
| `ai_track.xml` | closed lap | 55 circuits read; 24 point-to-point routes have an open line, which GRID's own Haruna has too | open lines are new work |
| `ai_vehicle_track.xml` | 6 classes (touring, lightweight, hypercar, endurance, street_low, street_med) | 13 to 17 other classes, `touring_car` among them | another class table |
| `ornaments.bin` | 120 bytes per piece | 116: the last field is missing [T], confirmed on 76 routes [O] | one number |
| `trees.bin` | 80 bytes per tree, with a day or night mark | 76, without the mark [T], confirmed on 77 routes [O] | one number |
| `crowd_standing2.bin` | 36 bytes per person, cell at byte 24 | 48 bytes, cell at byte 36 [O] | two numbers |
| `objects.ens` | text | text | mostly; one entity kind without `uri` stops California |
| `cloth.xml` flags | fit their poles within 0.1 m | one kind at Brands Hatch is 0.64 m off | open |
| `grids.pssg` | 16 to 50 slots | 16 to 32; GRID's career fields have up to 12 cars, some events 16 or 20 | yes |
| `shadow_map_day.clm` | the tree of GRID's `route.clm` with 8x8 nodes of 68 bytes instead of 10x10 of 104, and a version word in front [O] | there on 56 routes, not tried | Autosport's is converted (`shadow_grid` in `tools/import_autosport_track.py`) |
| `replay_camera_config.xml` | GRID's `Camera`, `Path`, `Point` and `Parameter`; zones are `TriggerZone`, `ZoneEvent`, `CameraSwitch` instead of `ActivationZone`, `EventHandler`, `ActivateCamera` [O] | there, not compared | convertible [I] |
| `resetlines.cqtc`, `boundarylines.cqtc` | GRID's header [O] | there on every route | yes [I] |
| `track.vis`, `grass.grs` | version 4 (GRID 2) and version 7 | there; grass on 44 routes | new readers |
| `light_placement.xml` | there | there | night version |

With the two record lengths changed and the crowd left out, Miami went through every step of the converter; its last check named seven materials without a main picture.

## 3. LiveRoutes

[O] Barcelona, Chicago, Dubai, Miami and Paris have a `route_6` of type `dynamic`, length 0, with `triggers_dynamic_routes.xml` and a `boundarylines_set.cqtc`. The road ahead is put together while driving. DRIG's race rules need one fixed course, so these five stay out; the fixed layouts of the same streets are routes 0 to 5.

## 4. Point-to-point roads

[O] California, Cote d'Azur, Hong Kong and Okutama are 10 to 11 km long, with one direction per route folder. GRID's Haruna is 9 km and holds both directions in one file, with the lines `optimal`, `traffic` and `drift`; GRID 2 has `optimal` only. They would suit Pro Touge and point-to-point races. Some of their AI lines have two starts, so the branch that leads to the finish has to be chosen.

## 5. What DRIG lacks for added tracks

Each is a general matter of the engine or of every converter, with its own row in [FIDELITY_BACKLOG.md](FIDELITY_BACKLOG.md):

- row 1048: any number of packs
- row 1049: files a track does not have
- row 1050: trackside replay cameras
- row 1051: start grid under a bridge
- row 1052: materials and vertices of later EGO games
- row 1053: a check that drives added tracks
- row 1054: night races
- row 1055: speed advice and brake light
- row 1056: scores of the virtual drift rivals
- row 1057: grass
