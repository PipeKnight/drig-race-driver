# Track scenery LOD and culling

How the original picks the level of detail of track scenery (placed ornaments, Washington's buildings, world geometry) and which distances cull it, and what the port does (`crates/grid-app/src/ornament_lod.rs`). Static analysis of the unpacked executable (`grid_re.py lookup|xrefs|dis|decompile`, master Ghidra project read-only) plus the shipped data, 27 October 2026. No runtime trace of the original was taken. Labels: [O] observed in the original (data or code), [I] inferred, [?] open. Game-derived tables stay in private `local/track-lod/`.

## 0. Short answer

- **Track surface (`tracksplit.pssg`), land, route pieces:** no geometric LOD [O]. Each 2D cell
  `ROOT_x_y` holds `NONLOD_x_y` (per-material draws) and `NONLODBATCH_x_y` (the same triangles
  merged into one `batchmaterial` draw), plus `DECAL`/`DECALBATCH`. Washington: 68 cells, NONLOD
  523 draws / 104,976 tris, NONLODBATCH 68 draws / 104,969 tris, decals 79 draws / 18,626 tris.
- **Ornaments (all placed objects, including every Washington building):** up to 3 levels per
  prototype in `objects.pssg` (`LODVISIBLERENDERNODE` direct instances = level 0, then
  `LODRENDERINSTANCES` with 1–2 `LODRENDERINSTANCELIST`s = levels 1, 2) [O]. The runtime picks the
  level from the route's `ornament_attributes.xml` distances (`lod_distance_00/01/02`), not from
  the PSSG `lod` values [O].
- **Selection rule** (0x96FBC0 -> 0x965790 -> 0x96EC80, ranges from 0x95D2A0) [O]:
  `d` = distance from the camera to the instance's AABB measured along the camera-to-centre
  direction to the nearest box corner; `k = tan(27.5 deg) / tan(fov/2)`;
  `d' = d / ((1 - d/D)(k - 1) + 1)`; `v = 1 - d'/D` (D = `lod_distance_02`), times a global scale
  (default 1.0). `v <= 0` -> culled. Level i draws while `r0_i < v <= r1_i`, i.e. level 0 for
  `d' in [0, d0)`, level 1 for `[d0, d1)`, level 2 for `[d1, D)` (with 3 levels; 2 levels: `[0,d0)`,
  `[d0,D)`). "scenery" prototypes extend each non-last level by 20 m and cross-fade
  (`xFadeWeight`) in that overlap. No hysteresis [O: nothing from the last frame is read].
- **lod_overrides.xml / route_overrides.xml** do not pick ornament levels. They set per-pass
  distances: `world_cull_dist` / `world_clip_dist` go to the main scene render task (+0x48 cull
  far, +0x44 projection far); `track_cull_dist` goes to the ornament/track system (+0x3EF0) where
  the `SURFACELOD` blend function uses it as an outer cut-off; `refmap_dist` is the reflection
  pass cull far; `*_obj_size` are minimum-size thresholds handed to each pass's visibility query.
  Route values override the track file per **route block** (start/end in metres along the route),
  blended over `fade` metres at block edges [O, 0x62EBF0].
- **Shadows:** ornament shadow casters use **level 1** (the middle level) in both CSM cascades
  (0x96EC80 pass 0x401) [O]. The XML `shadow_dist` is parsed but the per-frame updater ignores it
  and always outputs 225 m (constant 0xDB4C88) [O]; `shadow_obj_size` is applied [O]. Where the
  225 m output is consumed is not traced [?]: its only reader is the getter 0x6E2760 (slot 0x120
  of vtable 0xCF089C, [I] the object 0x5FAD10 writes), and a linear sweep finds no direct
  `call [reg + 0x120]`, so it is called through a loaded pointer [I]. The per-instance shadow
  test is the colour pass's: 0x96FBC0 passes the instance when `v > 0` (inside D), so an
  ornament's shadow appears and leaves with it at D, within one frame, as its colour does [O].
- **Washington route 0, ornament totals** (3,449 instances of 214 prototypes; every instance at
  the given level): L0 4,443 draws / 1,346,625 tris; L1 4,349 / 734,229; L2 3,850 / 365,297.
  The 157 building ("scenery") instances: L0 637 / 285,656; L1 621 / 147,588; L2 175 / 18,152.
  Before the port (F633) grid-app drew L0 for all of them at every distance.

## 1. Levels present in the files

### 1.1 Track surface and land [O]

`tracksplit.pssg` (Washington, 29 MB): `Scene Root > surface > ROOT_x_y` (68 cells), each with
RENDERNODEs `NONLOD_x_y`, `NONLODBATCH_x_y` and on 30 cells `DECAL_x_y`, `DECALBATCH_x_y`. The
batch nodes carry the same triangles as their non-batch twins in one draw (difference 7 tris over
the track). The names say "no LOD". `route_0/routesplit.pssg`: 24 cells, NONLOD 180 draws /
33,847 tris (+ batch twin), decals 5 / 416. `land.pssg`: `landscape` 4 draws / 2,694 tris,
`nonlod_distant_wall` 172 tris, `sea_mesh` 229 tris. No `LOD%d_` groups in any of these. (The
`LOD%d_` string 0xD0DE88 belongs to the car loaders 0x8FF0A0/0x900560, docs/CAR_LOD.md.)

`grid-app` loads the non-batch draws by default (`--include-batches` adds them).
Across 98 installed track, route and land packages, an oriented multiset
comparison used the exact world-space float bits and allowed cyclic rotation
of each triangle. It matched 1,520,497 track and 1,280,335 route triangles
in the **same** order, with zero reverse matches. The 1,120 and 508
unmatched surface counts equal the repeated-vertex counts in each split
set. `NONLODBATCH` contains 2,800,832 triangles and `DECALBATCH` a separate
307,128. None of the 16 non-empty land packages has a batch twin. See
`local/lighting-integration03/road-caster01/{verification.json,draws.tsv}`.

The shader pack offers mask 4 on `batched_track` (opaque depth, CCW cull),
but only masks 1 and 16 on the surface colour groups. Availability is not
submission. In the retained Le Mans frame, all 87 track batches have a
12-byte position stream and unique vertex/triangle count pairs. Three
early draws match by stride and counts (50476872/879/886); none of the
85 far and 77 near world shadow draws has either that stride or matching
counts. Both ledgers agree on all 547 indexed draw IDs. This is a
single-frame negative control, not a byte join or a rule for every track.
See `local/lighting-integration03/road-passes01/verification.json` and the
[depth comparison](ROAD_MATERIAL_RESPONSE.md#sunlit-asphalt-and-the-near-shadow-map).

The longer check used 24 consecutive Le Mans frames (including the one
above) and two Jarama cockpit frames. The 12-byte stream test covered all
18 installed track splits. Across the two Jarama frames, 10 and 13 distinct
draw shapes matched Jarama cells; the next best track matched one each.
Both frames include `NONLODBATCH_6_4` before the world shadow passes.

| Frames | Early batch matches | Colour ground matches (unique shape) | Far / near world draws |
|---|---:|---:|---:|
| Le Mans, 24 | 91 | 1,188 (1,074) | 2,213 / 1,885 |
| Jarama, Present 47273402 | 10 | 126 (121) | 153 / 115 |
| Jarama, Present 58501878 | 13 | 141 (136) | 151 / 103 |

None of the 4,620 indexed world draws used stride 12, matched a batch
count pair, matched a ground colour draw's position stride and counts, or
reused its matched colour VB or IB in that frame. The two Jarama colour
passes include the shape of `!aK` at 47268509 and 58497336. The separate
vehicle target has eight coincident batch count pairs per Jarama frame
but no matching stride. Counts alone would give a false positive there.
These are submission checks, not byte joins. The moving ledger has only
indexed draws; the cockpit frames are different cameras from the port
depth witness. See `local/lighting-integration03/road-history01/`
(`verification.json`, `colour.json`).

### 1.2 Ornament prototypes (`objects.pssg`) [O]

Each placed prototype is a `ROOTNODE "<name> Root"` with:
- `LODVISIBLERENDERNODE "lod!N"`: its direct `RENDERSTREAMINSTANCE` children are level 0;
- a child `LODRENDERINSTANCES` (`lodCount` = 1 or 2) with `LODRENDERINSTANCELIST`s, attribute
  `lod` = 0.6667 and 0.3333 (3 levels) or 0.5 (2 levels): levels 1 and 2;
- `NODE "default!N" > NODE "rigidbody!N" > RENDERNODE "<name>_physics"`: a copy of level 0
  (collision/physics representation; `grid-app` already skips it).

Washington `objects.pssg`: 229 prototypes; 154 with 3 levels (`lod` 0.6667/0.3333), 20 with 2
levels (0.5: e.g. `building_distant_a..c`), 55 with 1 level (all `horizon_*`, all
`overhead_object_*`, some barriers). Donington: 120 / 6 / 7. The runtime limit is 3 levels
("Too many LODs found", 0x97CE80) and level count = `lodCount + 1` [O].

[I] The PSSG `lod` values match the runtime's normalised space `v = 1 - d/D` (0.667 = one third of
D), i.e. they are authoring defaults; GRID replaces them with the attribute distances
(0x95D2A0 never reads them) [O for "never reads them" within the traced path].

Washington big buildings (draws, tris per level L0 / L1 / L2; `ornament_attributes` distances
d0/d1/D; instances in route 0):

| Prototype | L0 | L1 | L2 | d0 / d1 / D (m) | Inst. |
|---|---|---|---|---|---|
| building_department_a_vara | 5 / 4,256 | 5 / 2,278 | 4 / 862 | 100 / 200 / 700 | 1 |
| building_features_05_a_vara | 4 / 6,652 | 4 / 2,473 | 1 / 120 | 100 / 310 / 700 | 2 |
| building_features_05_a_varb | 3 / 3,407 | 3 / 1,095 | 1 / 42 | 150 / 300 / 750 | 5 |
| building_02_01_b | 5 / 2,515 | 5 / 1,480 | 1 / 138 | 100 / 315 / 900 | 7 |
| building_05_01_c | 3 / 1,826 | 3 / 890 | 1 / 106 | 100 / 320 / 400 | 9 |
| building_01_02_c | 2 / 2,820 | 2 / 1,386 | 1 / 94 | 100 / 300 / 750 | 5 |
| building_03_01_a | 7 / 1,610 | 7 / 939 | 1 / 72 | 100 / 300 / 780 | 8 |
| building_church_a | 5 / 2,532 | 5 / 1,263 | 2 / 150 | (see attributes) | |
| building_art_a | 2 / 3,030 | 2 / 1,583 | 1 / 149 | | |
| gg_building_grandstand_01_j | 4 / 2,352 | 4 / 1,828 | 4 / 1,465 | (non-scenery) | 17 |
| horizon_06_a | 1 / 35 | – | – | 3000 / 3000 / 5000 | 15 |

Full per-prototype list: `local/track-lod/wash-objects-all.txt` (all), `wash-objects-levels.txt`
(buildings/horizon/overhead). Typical Washington building: L1 ~ half of L0, L2 ~ 5 % of L0 and a
single draw.

Whole route 0 (instances from `route_0/ornaments.bin` prototype record +28, prototype levels from
`objects.pssg`; a prototype with fewer levels counts its coarsest for the missing ones):

| | draws | triangles |
|---|---|---|
| all 3,449 ornament instances at L0 | 4,443 | 1,346,625 |
| all at L1 | 4,349 | 734,229 |
| all at L2 | 3,850 | 365,297 |
| 157 building ("scenery") instances at L0 / L1 / L2 | 637 / 621 / 175 | 285,656 / 147,588 / 18,152 |
| track surface (NONLOD) + decals + routesplit | 523 + 79 + 185 | 104,976 + 18,626 + 34,263 |

Biggest L0 contributors are not buildings: `tyrestack_white_double` (67 x 1,598), `armco_main_section`
(959 x 104), `tyrestack_white` (118 x 744), `concrete_block_set_a` (139 x 418), `street_lamp_b`.
`chnfen_e_group2` is one 19,988-tri L0 (L1 3,846, L2 152).

### 1.3 Ornament categories in `ornaments.bin` [O]

The prototype record words at +44/+48 (docs/ORNAMENT_PLACEMENTS.md calls them opaque) are: +44 an
offset to a category string or 0xFFFFFFFF; +48 a 0/1 flag. The only category string is `scenery`.
Washington route 0: 58 scenery prototypes (all `building_*`, 157 instances), 156 without;
Donington 7 / 124. 0x980830 compares the string with `scenery` (0xA66720) and passes the result
to the type builder 0x97D9D0 -> 0x97CE80 (`+0x15C = 1` for scenery). The +48 flag is passed as the
type builder's last argument and links the type into the **distant list** at OrnamentSystem +0x2C
(entry +0x44 = next). Every pass draws the types in that list from all their instances, outside the
visibility lists and out to the type's own D, ignoring the camera far plane (section 3.5). Survey of all 97 `ornaments.bin` [O]: 17,666 prototypes, 1,856 flagged (the word is always
0 or 1), 8,315 flagged instances. Flagged names are distant set dressing: `horizon_*`,
`distant_mountains`, `building_distant_*`, `building_fake_city`, `landmark_monument_a`,
transmitters, cranes, silos, refineries, `tunnel_natural_shadow_*`, `godfog_03`, grandstands.
Flagged types per route: Yokohama about 65, Detroit about 38, Jarama 31, Long Beach 26, Washington
20-28, Haruna 9-19, Istanbul 16, Le Mans 10/20, Shibuya 9, San Francisco 8-10, Okutama 4, Milan,
Nürburgring and Spa 2, garages 0-1. Washington route 0: 26 flagged types; its horizon pieces stand
0.6-1.8 km from the track, 50-225 m across, D 3000/3000/5000 m (`horizon_06_a`), while the track's
`world_clip_dist` is 1800 m.

## 2. XML files and fields

### 2.1 `tracks/<region>/<track>/lod_overrides.xml` (binary XML) [O]

Root `xml`, one element `LOD`. Parsed by 0x64C310 (data package `overrides`, dispatcher 0x64C560)
into the route-track plugin object (`this`, vtable 0xCE8D40):

| Attribute | Field | Washington | Donington | Default (0x64C070) |
|---|---|---|---|---|
| crowd_max_distance | +0x59C | 110 | 110 | 165 |
| crowd_max_shadow | +0x5A0 | 2 | 2 | 2 |
| track_cull_dist | +0x5D0 | 460 | 1500 | 400 |
| world_cull_dist | +0x5C8 | 900 | 1500 | 800 |
| world_clip_dist | +0x5CC | 1800 | 1800 | 10000 |
| shadow_dist | +0x5D4 | – | – | 225 |
| refmap_dist | +0x5D8 | – | – | 2500 |
| main_obj_size | +0x5DC | – | – | 0.004 |
| shadow_obj_size | +0x5E0 | – | – | 0.02 |
| refmap_obj_size | +0x5E4 | – | – | 0.2 |

A child `Systems` element may hold `shadows` / `reflections` booleans (+0x5A8 default 1, +0x5A9
default 0), forwarded to the OrnamentsPlugin (0x9521E0: system +0xD0/+0xD1) and to the main scene
task. Neither Washington nor Donington has it. The crowd values go to the
OrganismPlugin (0x64C7E0). This function also writes the shadows byte to
`ShadowMapPlugin +0x89` when that plugin is present. `0x64C310` iterates
`Systems` children; the boolean accessor `0x00A67B90` leaves the output
alone on missing or unrecognised values. Shibuya explicitly switches
shadows off and reflections on. See the [clear-only G428 lighting
mask](SUN_SHADOWS.md#track-switch-and-clear-only-visibility). A missing
file, a `LOD` child alone and `crowd_max_shadow` are not sun-shadow vetoes.
`crowd_max_shadow` limits the crowd details of a shadow pass, but a race never
submits the crowd to one ([people in race shadow
passes](SUN_SHADOWS.md#people-in-race-shadow-passes)).

### 2.2 `route_N/route_overrides.xml` (binary XML) [O]

Root `route`; parsed by 0x62E680 (data package `route_override`). Elements:
- `default`: track_cull_dist, world_cull_dist, shadow_dist, refmap_dist, fade (+0x610, default
  25), main/shadow/refmap_obj_size -> +0x5AC..+0x5C4 (0 = not set).
- `block0` .. `block31` (stops at the first missing index): `start`, `end` (swapped if reversed),
  `fade` (default = the route default fade), the same seven values. Stored as 10 floats (stride
  0x28) at +0x7C, count at +0x57C. A block whose start is < 1 m gets `start -= fade` (no fade-in at
  the route origin). Clamps: track/world cull <= 3000, refmap <= 500, shadow <= 250.
- `replay`: the same seven values for replays (+0x5E8.., flag +0x604); without it the replay set
  copies the default.
- Running maxima of track/world/shadow/refmap over all sources at +0x580..+0x58C [I: used to size
  something; consumer not traced].

Washington route 0: default track 180, world 600, shadow 180, fade 20; 12 blocks covering
0–5265.5 m with track_cull 170–500 and world_cull 345–850 (e.g. block6 1890–1965 m: track 320,
world 345; block11 4495–5265.5 m: track 500, world 850). Donington route 0: default track 2000,
world 2000, shadow 150, fade 30, refmap_obj_size 0.5, plus crowd values (not read by 0x62E680)
and no blocks. Decoded tables: `local/track-lod/washington-route0.tsv`, `donington-route0.tsv`
(hex), readable via `py -I <scratch>/dec.py`.

### 2.3 `route_N/ornament_attributes.xml` (binary XML) [O]

`ornament_attribute_list > ornament_attributes*`, parsed by 0x9522F0 into 0x40-byte records
(name, `instance_buffer_max_00..02` at +0x24.. (default 100), `lod_distance_00..02` at +0x30..
(default 30/60/100), `key_feature` at +0x3D). 0x97D9D0 copies the record into the type entry
(stride 0xC0, record at +4, so d0/d1/D at +0x34/+0x38/+0x3C, key_feature +0x41) and clamps each
buffer max to the prototype's instance count. Washington: 262 records, 110 key features. Buildings
use d0 80–380, d1 200–490, D 400–1500 m (`building_03_02_b` 380/490/900); horizons 3000/3000/5000
(single level, so only D matters). Full table: `local/track-lod/wash-orn.txt`.
A debug writer exists (`ornament_attributes_%d_out.xml`, 0x95CD90).

### 2.4 `tracks/tracklodsettings.xml` (text) [O]

`<SURFACELOD loddistance="30" blend="10" />`, read by 0x952B30 (via the dispatcher's default
branch) into OrnamentSystem +0x3EE8 / +0x3EEC (defaults 30 / 0). See 3.4.

### 2.5 `tracks/ornament_mip_streaming.xml` [O]

Texture mip streaming spheres around the camera (far r=30 m at +20 m ahead, near r=5.5 m...).
Texture streaming only; not geometry LOD.

## 3. Runtime

### 3.1 Ornament level selection (the part that matters for buildings)

Call chain per pass: pass callback (main scene 0x5B6E00, CSM cascades 0x5C02D0, reflection and
other passes 0x5BCEA0, 0x5EA6A0, 0x5EC880) -> 0x979430 (static instances) / 0x979590 (distant
types and the per-pass flush, section 3.5) -> 0x96FBC0 per instance -> 0x965790 (metric) -> 0x96EC80 (level dispatch) ->
0x95D880 (append to the level's instance buffer).

0x979430 [O]: `k = (1/tan(fov/2)) / (1/tan(0.47996554))`, fov = camera +0xF4 in degrees
(0.47996554 rad = 27.5 deg, the same reference as cars; same caveat that 0xBF7112 is taken to be
`tan`). Iterates all instances (`+0x288[0..+0x290]`) when the pass has no visibility list,
otherwise the pass's visible-instance list (u16 indices, stride 8) [O]; the list comes from the
pass's visibility result (`+0x340` lists at +0x1C/+0x20 and +0xC4/+0xC8 in 0x5B6E00) [I: built by
the vis query with the pass's cull far and min size, 3.3].

0x96FBC0 [O], per instance (type = instance +0xA0):
- pass 0x401 (shadow): skip if instance +0xC4 set, or cascade 2 and instance +0xC5 set;
- pass 0x402: only key features; pass 0x404: non-key features use D = 70 m instead of their own;
- `v = metric(instance AABB at +0x20, camera position, D = type lod_distance_02, k) * system +0x84`
  (+0x84 = 1.0 from the constructor 0x97D400; no other writer found [I: constant]);
- `v > 0` -> 0x96EC80 and 0x9529A0.

0x965790, the metric [O]:
- `dir = normalise(centre - camera)`; `d = dot(nearest_corner - camera, dir)` where
  `nearest_corner` takes, per axis, the box min if `dir` is positive on that axis, else the max.
  So d is the distance to the near side of the box along the line to its centre, not the centre
  distance; it is <= 0 when the camera is inside the box.
- `d <= 0` -> 1.0; `d >= D` -> 0.0; else `1 - (d / ((1 - d/D)(k - 1) + 1)) / D`.
- With k = 1 (55 deg FOV) this is `1 - d/D`. A narrower FOV (k > 1) shrinks the effective
  distance near the camera but leaves the cut-off at D unchanged.

0x95D2A0, per-level ranges in `v` space (type +0x154, stride 0x180) [O]. With n levels,
`ext = 20` for scenery types (else 0):
- level i < n-1: `r0 = clamp01(1 - (d_i + ext)/D)`, `r1 = clamp01(1 - d_{i-1}/D)` (1.0 for i = 0),
  `r2 = clamp01((1 - d_i/D) - r0)` (= ext/D, the cross-fade width);
- last level: `r0 = 0`, `r1 = clamp01(1 - d_{n-2}/D)`, `r2 = 0`;
- one level: `(0, 1, 0)`.
In distance terms (k = 1): L0 [0, d0 + ext), L1 [d0, d1 + ext), L2 [d1, D). With 2 levels
`lod_distance_01` is unused.

0x96EC80, dispatch by pass code [O]:
- 0x400 (colour): every level with `r0 < v <= r1` gets the instance (two levels inside a
  scenery overlap);
- 0x401 (shadow, cascades 1 and 2 only): level 1 if the type has >= 2 levels, else level 0;
- 0x402 / 0x403 / 0x404: the coarsest level.

0x95D880, append [O]:
- falls back to the next finer level when the type has no buffer for that (pass, level)
  (table below);
- per (level, pass) instance counter vs a limit derived from `instance_buffer_max_NN`: when full,
  the instance is not added at that level [O: the add is skipped]. [I] Order is the list order,
  not distance, so which instance is dropped is arbitrary. 0x97CE80 splits each buffer max into
  two numbers (>= 3: instanced buffer of that size; < 3: that many individual slots) [I: meaning
  of the two numbers];
- scenery types in pass 0x400 inside the overlap: shader parameter `xFadeWeight = clamp01((v -
  r0)/r2)` on the fade variant [O]; the counters reset each frame (0x95D200, 0x951C40) [O].

Per-pass level table at 0xE4F91C (11 passes x {level0, level1, level2 flags, float}); built per
type by 0x951E40, which drops passes 1/2 when shadows are off, pass 10 when reflections are off,
and passes 3..8 unless the type is a key feature [O]:

| Pass | Levels | Float | Gate |
|---|---|---|---|
| 0 | 0, 1, 2 | 1.0 | – (main colour) |
| 1 | 1 | 1.0 | shadows |
| 2 | 1 | 0.2 | shadows |
| 3, 4, 6, 7 | 2 | 0.2 | key feature |
| 5 | 2 | 1.0 | key feature |
| 8 | 2 | 0.6 | key feature |
| 9 | 1, 2 | 0.6 | – |
| 10 | 2 | 1.0 | reflections |

[I] Passes 3..8 are six faces of a dynamic cube map (only key features reflect, coarsest level);
pass 10 the track reflection; pass 9 a mirror. The float's use is not traced.

### 3.2 Route-block distance updater 0x62EBF0 (route-track plugin vtable slot) [O]

Per frame, if the system flag 0xDB0201 is set:
1. Start from the `lod_overrides` values (+0x5C8.. ). Overlay route `default` values that are
   set (cull/refmap distances > 1.0, sizes > 0). Shadow distance is not part of this set.
2. If +0x60C <= 0 (route position not valid [I]): use the `replay` set instead when +0x604 is
   set, then output.
3. Else, if the external override struct (+0x78, byte 0 set) is active, copy its values into both
   the lod_overrides and the route default fields and output those.
4. Else find the block with `start <= pos < end`, pos = +0x608 (metres along the route [I]).
   Fade width `w = min((end - start)/2, fade)`.
   - In the first `w` metres: `t = (pos - start)/w`; base = average of the previous and this block
     (per field, when both are set) if the previous block ends exactly at this start **and the
     block index is >= 2** (`cmp idx,1; jle`, so block 1 never blends with block 0 [O, likely an
     original slip]); otherwise base = the defaults from step 1.
   - In the last `w` metres: `t = (end - pos)/w`, base = average with the next block if it starts
     exactly at this end (and this is not the last block).
   - Otherwise t = 1. Each set field = `base + (block - base) * t`.
   No block contains pos -> step 1 values.
5. Output to +0x620.. : track cull, world cull, world clip, refmap dist, **shadow dist = 225
   constant (0xDB4C88)**, main/shadow/refmap obj size (refmap size clamped to <= 0.1 when +0x615).
6. Push: main scene task interface (+0x5A4, slot 1 = 0x5B71A0) gets (world cull, world clip);
   OrnamentSystem (+0x590) +0x3EF0 gets track cull.

0x64C7E0 does the same push once after loading (with the lod_overrides values) plus crowd values
and the shadows/reflections switches.

### 3.3 Where the values go [O unless marked]

- **world_cull_dist / world_clip_dist** -> main scene render task ("vis:main scene", 0x5C8080,
  vtable 0xCE088C) +0x48 / +0x44. The base render task (0x64BCD0) keeps near +0x40, far clip +0x44,
  cull far +0x48, min object size +0x4C; the generic setter 0x5B51A0 writes (+0x40, +0x44, +0x48).
  The main scene camera setup 0x5C7F90 passes +0x44 to the camera matrix builder 0x63A370 as the
  projection far plane. In the cube-face pass 0x5BCC40 the visibility frustum uses +0x48 (x1.5 on
  some faces) and the render projection +0x44. [I] So world_cull_dist is the far plane of the
  visibility/cull frustum and world_clip_dist the depth far plane; an object (ornament, track cell)
  beyond world_cull is not in the visible list at all. Not traced: the vis query's use of +0x48.
- **Main-pass vis query (row 111 trace)**: 0x5E08C0, called from 0x5FBC10 at 0x5FBF96, is the
  main-scene counterpart of 0x5BCC40. The vis job is at S+0x1D0 (ctor 0x87AEF0, vtable 0xD05AD4)
  and its parameter block P at S+0x200.
  - [O] It rebuilds the camera through 0x63A370 with far = S+0x48 (world_cull). 0xAA4EA0 turns
    the 8 NDC corners into the frustum and 0x5E3FD0 copies it to P+0x00, so the vis frustum ends
    at world_cull [I: planes].
  - [O] A sphere at the camera with radius S+0x48 goes to P+0xE0 only when byte S+0x1CA is set;
    the main scene ctor clears it [I: off for the main scene].
  - [O] P+0x120 = S+0x4C (main_obj_size). 0x86D650 sets P+0x124 = tan(P+0x100 / 2) * P+0x120 * 3
    [I: a projected-size threshold, size/distance against 3 * min_size * tan(fov/2)]. 0x86D6F0
    runs scene vtable[+0x48](P, list) and fills the list that 0x979430 iterates.
  - Not traced: the scene function behind vtable +0x48, so whether the far plane and the size test
    apply per instance or per spatial node/cell. Ornament `D` values far beyond world_cull
    (Washington horizons 5000-7000 m against 900 m) suggest they do not cut every instance there.
- **track_cull_dist** -> OrnamentSystem +0x3EF0, used by 0x952CB0 (3.4). [?] Whether it also
  culls track-surface cells directly.
- **refmap_dist** -> reflection pass cull far (0x5FAD10: setter with near 0.1, far 1000, cull =
  refmap_dist).
- **main_obj_size** -> main scene +0x4C; another pass gets 15 x main_obj_size;
  **refmap_obj_size** -> reflection passes +0x4C; **shadow_obj_size** -> game render +0xF04;
  **shadow_dist (225)** -> game render +0xCC8 (0x5FAD10). +0x4C is copied into the vis query input
  next to the frustum (0x5BCC40 -> +0x150) [I: minimum projected size, fraction of the screen].

### 3.4 SURFACELOD weights 0x952CB0 (OrnamentSystem vtable 0xD13C64 slot 1) [O]

`x = a / 0.959931 * b` (0.959931 rad = 55 deg: distance scaled by FOV / 55 deg, linear in the
angle). With L = loddistance (30), B = blend (10), C = track cull:
`x < L - B` -> (near 1, far 0); `x > C` -> (0, 0); `x > L + B` -> (0, 1);
`L - B <= x < L` -> (1, (x - L + B)/B); `L <= x <= L + B` -> (1 - (x - L)/B, 1).
[I] Two cross-faded weights for near/far detail of the track surface (e.g. detail map vs
plain), beyond track_cull nothing. Caller and the meaning of the two weights not traced.

### 3.5 Distant types and the per-pass flush 0x979590 [D]

Every pass collector calls 0x979430 and then 0x979590 with the same pass code: main scene 0x5B6E00
(call at 0x5B7017), 0x5BCEA0 (0x5BCFF3), the shadow cascades 0x5C02D0 (0x5C0422), the mirror
0x5EA6A0 (0x5EA81E) and the reflections 0x5EC880 (0x5EC987). 0x979590(camera/view, pass, sub):

1. `slot = 0x986320(pass, sub)`; -1 returns. Map: 0x400 -> 0; 0x401 sub 1, 2 -> 1, 2 (the two
   shadow cascades); 0x402 sub 0..5 -> 3..8 (cube-map faces, key features only); 0x403 -> 9;
   0x404 -> 10. The slot indexes the pass table 0xE4F91C (section 3.1).
2. **Distant types.** For each type entry in the list at OrnamentSystem +0x2C (the `ornaments.bin`
   +48 flag, section 1.3):
   - far' = max(view +0xFC far, type D = entry +0x3C, `lod_distance_02`). Only when far' differs
     from the last value does it rebuild the GL-style perspective from view +0xF4 (fov, degrees),
     +0xF8 (near) and +0x100 (aspect), multiply by the view matrix (+0x160), extract the six planes
     with 0xAA4EA0 and load them with 0x5E3FD0.
   - Each instance of the type (OrnamentSystem +0x288, ordinals entry +0xB0 .. +0xB0 + entry
     +0xB4), not the pass's visibility list: frustum test of its box (instance +0x20) with
     0xABD040, then the normal per-instance evaluation 0x96FBC0 (metric, level, append).
   So flagged types skip the vis/PVS lists, world_cull and the camera far plane and are drawn up to
   their own D in every pass, both shadow cascades included (their level-1 shadow then reaches as
   far as the cascade's own range lets it).
3. **Streamer.** If OrnamentSystem +0x280 is set and the pass is 0x400, 0x94BEB0(camera): it copies
   camera +0x50..+0x8C into object +0x160 and calls two virtual slots. +0x280 is made by 0x95E910
   from route config +0x284 (0x94D890, 0x1D0 bytes, error text "Error processing streamer
   serialiser"), cleared by the OrnamentSystem init 0x97D400 and freed by 0x96EE20. [I] A resource
   streamer fed with the main camera each frame; not traced further.
4. **Flush.** 0x96FBC0 queues each type with something to draw once per slot (0x9529A0(slot,
   entry), called at 0x96FCD3; queued flag entry +0x74 + slot, next pointer entry +0x48 + slot*4,
   head/tail OrnamentSystem +0x29C / +0x2C8 + slot*4). 0x979590 walks that queue: a type with a
   render object (entry +0x80) is submitted with 0x96EBF0 unless the pass is 0x402 and the type is
   not a key feature (+0x41). The queue is then emptied.
5. **0x96EBF0** (render object +0x42 must be set): for each level whose per-slot count (level
   +0x3C + slot*4) is above zero, if the count exceeds level +0xC it submits the level's instanced
   buffers (level +0x17C; sets buffer +0x80 = count; 0x951B50), otherwise each instance's own draw
   from the level's slot array (+0x98; class check against 0xF5F3C8; 0x95D760). Both paths go
   through 0x5E1570 and skip objects whose material (+0x3C -> +0x3C) byte +0x4C is set unless the
   second argument is non-zero (0 from 0x979590). [I] Level +0xC is the threshold from
   `instance_buffer_max` (section 3.1, "two numbers"): fewer instances than that are drawn one by
   one, more as one instanced draw.

So the old "second list for cascade 1 only" reading of 0x979590 (SUN_SHADOWS.md) was wrong: it is
the distant-type pass plus the queue flush, and it runs for every pass and both cascades.

## 4. Shadows

- Ornament casters: level 1 in cascades 1 and 2 [O, 0x96EC80/0x96FBC0]; instance flags +0xC4
  (never casts) and +0xC5 (not in cascade 2). With shadows off (`Systems shadows`, or the option)
  passes 1/2 have no buffers [O].
- Cars cast their coarsest level (docs/CAR_LOD.md); scenery casts its middle level. So shadows of
  buildings use a coarser mesh than the colour pass only inside d0.
- `shadow_dist` from both XMLs is parsed and clamped (<= 250) but not used by the updater; the
  output is always 225 m [O]. `shadow_obj_size` (Washington: not set -> 0.02) is applied [O].
  What the game render object does with +0xCC8/+0xF04 (caster range / min caster size per cascade)
  is not traced [?]; 0x5C04C0 (cascade setup) was checked and does not read these. +0xCC8 is read
  only by the getter 0x6E2760 (vtable 0xCF089C slot 0x120), called indirectly [I]. An ornament
  casts while `v > 0` (inside D), so its shadow appears and leaves with its colour at D [O].

## 5. Port (F633)

`crates/grid-app/src/ornament_lod.rs`, common build; `GRID_ORNAMENT_LOD=0` keeps the old picture (every ornament at level 0, merged by `static_batch`).

- Loading: `scene::read_object_level_draws` returns every level with its number (level 0 = direct children of `LODVISIBLERENDERNODE`, then each `LODRENDERINSTANCELIST` in file order). `main.rs::ornament_types` reads `ornament_attributes.xml` (missing record: 30/60/100 m), the `scenery` category from `ornaments.bin` +44, and each placement's world box from the prototype bounds (+4..+28) through the placement matrix. Washington route 0: 214 types, 1,970 instances with a stored transform in `ornaments.bin` (the other 1,479 of the 3,449 counted have none; [I] they are entity placements such as breakable props, which keep their own path and stay at level 0), 58 scenery types, 4 types without a record.
- Each placed level draw is one entity with `OrnamentLevel`. Every frame `select` computes `v` per instance (0x965790, the camera's vertical FOV, global scale 1.0) and shows the level whose 0x95D2A0 range holds it; nothing beyond D. No hysteresis, as in the original.
- Scenery overlap: the original draws both levels for 20 m and cross-fades with `xFadeWeight`; the port switches at the middle of the overlap (fade weight 0.5) and then fades over time (below) [difference].
- Shadows: the type's level 1 (level 0 for single-level types) casts at every distance inside D (0x96EC80 pass 0x401). While it is not the colour level it sits on `car_batch::shadow_layer()`, which only the sun takes. The other levels are `NotShadowCaster`.
- Level entities are not merged by `static_batch` (a merged mesh would be rebuilt whenever one of its instances changes level, a full re-upload).
- Fades (F703, owner 2026-11-02: "ideally nothing should appear right in front of you") [deviation]: the original switches levels and culls at D within one frame. On Washington route 0 that is visible: a trace (`GRID_ORNAMENT_LOD_TRACE=1`, one `ornament_change` line per change with distance, D, levels, scenery flag, screen size and NDC) of a Washington autopilot drive counted 2,452 changes in 6,000 frames, 1,126 of them appearances at D (1,087 with the box centre on screen), scenery buildings among them that appear at 750–1050 m as boxes 100–330 px across. The port now fades every level change and every crossing of D over 0.4 s (`FADE_SECONDS`): the old and the new level are drawn with Bevy's complementary 4×4 dither (`VisibilityRange` with ramps 10^6 m wide, so the dither step does not depend on the distance and only 33 ranges exist; Bevy never reuses a range's GPU slot). A return to the level that is fading out reverses the fade, and a camera move over 20 m in one frame (a cut, a restart) switches at once. An entity carries the range only while it fades: Bevy checks every ranged entity each frame, re-extracts all of them when any range changes, and the dither variant discards (no early depth test), so a range on every ornament made Washington frames about 40 % slower (F703). Bevy 0.19 re-specializes a mesh's pipeline only when `Mesh3d` or the material changes (`check_entities_needing_specialization`), not when a range is added or removed; a dither variant left without a range reads no range and discards the whole mesh, so every insert and removal marks `Mesh3d` changed (`respecialize_ranged`). F708: that marking must run before `bevy::mesh::mark_3d_meshes_as_changed_if_their_assets_changed`, after which Bevy picks the meshes to re-specialize; F703's marking inside `select` was unordered against it, and a frame where it ran late drew the mesh with no fragments (the POLICE billboard missing for one frame in an F703 capture). The shadow level fades with the instance's presence in colour. Bevy 0.19's shadow pass takes no dither (`specialize_shadows` never sets `VISIBILITY_RANGE_DITHER`), so until F713 a shadow appeared or left whole at the start or end of a D fade; the original's shadow does the same at D, in one frame (section 4). F713 [deviation]: while an instance crosses D, its shadow-level part is `NotShadowCaster` and a proxy (same mesh and transform, `car_batch::shadow_layer()`, so only the sun draws it) casts instead: `ornament_shadow_fade.wgsl`, the prepass fragment of an `ExtendedMaterial<StandardMaterial, _>` copy of the part's material, applies Bevy's 4×4 dither pattern with the fade step read from the proxy's `MeshTag` (bits 0–4 step, bit 5 appearing), and the shadow filter softens it. The copy is a mask material so that the shadow pass runs a fragment (opaque at cutoff 0, alpha-to-coverage at 0.5); a blended part keeps the hard switch. Proxies exist only during a fade, one material copy per source material. Only types whose D lies inside the shadow range (about 252 m, the port's last cascade fading from about 118 m) are affected; level changes keep the shadow level. F743 (row 115): a level change keeps the shadow level, but while the shadow level fades in or out as a colour level its part carries the fade's `VisibilityRange`, and Bevy's light visibility check (`check_dir_light_mesh_visibility`) applies ranges: at the fade-out's last step (16 of 16) the range excludes every distance, so the part left every cascade until the fade ended and its range was removed. Each building or tree whose shadow level faded out as the car approached lost its shadow for about one frame (Washington, 2560 × 1369 window run: 1209 one-frame caster dropouts in 30 s; `GRID_SHADOW_TRACE=1`, `shadow_cull.rs`). F743 cast it through a tag-0 (full) proxy during such a colour fade, which missed parts without a proxy material (blended or not a `StandardMaterial`). F745 instead stops a shadow-level part's fade-out one step short (15 of 16): its range never excludes every distance, the part casts itself through the whole fade for every material, and the camera sees 1/16 of the old level for the fade's last frame. Every proxy (D crossings) spawns with the part's `GlobalTransform` and `Aabb`, so its first frame does not cast from the origin (F743). After F745 the remaining one-frame dropouts on the same run are only `port_cull` (shadow_cull's slice test, which by construction drops only casters whose shadow cannot come within 10 texels of the slice) and `frustum` (outside the cascade's light volume, so they cannot write the map); none meets a detector event (`tools/shadow_dropouts.py`). Car and driver level changes fade the same way (F708, CAR_LOD "Fades"). The A2C coverage shaders (`foundation_backing.wgsl`, `object_coverage_aux.wgsl`) apply the same dither. `GRID_ORNAMENT_FADE=0` keeps the hard switch. Without temporal AA (the Baseline MSAA default) the dither is a visible screen-door pattern for those 0.4 s in zoomed crops.
- View far distance (row 111 check, rejected): the original's main scene projection far is the
  track's `world_clip_dist` (section 2.1: Washington and Donington 1800 m, the default 10000 m
  for tracks that save none or save 10000); the port's viewer camera keeps Bevy's default 1000 m.
  That value culls nothing in the port. Bevy 0.19.1 culls the main view without the far plane:
  `check_visibility` calls `intersects_sphere(.., false)` and `intersects_obb(.., true, false)`
  (`intersect_far` false), and the GPU preprocess cull (`mesh_preprocess.wgsl`
  `view_frustum_intersects_obb`) loops over 5 planes. The projection is infinite reverse-Z and
  light clusters take their far from the light range, so nothing in the renderer reads the far.
  Every object is therefore drawn at any distance, which goes past the original wherever
  `world_clip_dist` is under the object's own `D`; it is not a source of pops. Measured with a
  viewer camera set to `world_clip_dist` (`local/rejected/view_far.rs`, not merged): start and
  overview views of Yokohama, San Francisco, Le Mans, Detroit, Milan, Istanbul and Jarama change
  0-0.09% of pixels (run-to-run noise), and frame_stats draw and item counts are equal.
- Not ported: per-route-block `world_cull_dist` / `world_clip_dist` (whether world_cull culls per object is inferred, and the camera far plane belongs to camera.rs), `track_cull_dist` and the SURFACELOD weights, the instance caps (`instance_buffer_max`, overflow rule uncertain), the key-feature passes (cube map, mirror), the ornament streamer (section 3.5 step 3).
- Distant types (section 3.5): the port does not read the `ornaments.bin` +48 flag. It needs none
  today, because `select` draws every instance up to its D with no vis list and Bevy ignores the
  far plane, which is what the original does for flagged types. Once world_cull or a vis list is
  ported, flagged types must stay exempt from it (FIDELITY_BACKLOG row 360).

## 6. Open

- The scene function behind the vis job's vtable +0x48 (section 3.3, 0x5E08C0): whether
  world_cull and the size threshold P+0x124 cull per instance or per node/cell; whether track cells are culled by track_cull_dist.
- 0x979590 is decoded (section 3.5) except the streamer object +0x280 (0x95E910, 0x94BEB0) and the
  material +0x4C skip flag of 0x96EBF0 (which materials set it).
- The per-pass float in 0xE4F91C and the two numbers from `instance_buffer_max`.
- What +0x608 (route position) and +0x60C (gate) are exactly; who writes them.
- Callers of the shadow_dist getter 0x6E2760 (output +0xCC8) and consumers of shadow_obj_size (+0xF04); the running maxima
  +0x580..+0x58C.
- The caller of 0x952CB0 and what the SURFACELOD weights blend.
- Whether the NONLODBATCH twins are used for a pass (shadow/reflection) or distance.
- `+0x84` scale: only the constructor value 1.0 seen.
- Runtime verification against the original (e.g. a capture at a Washington position counting
  drawn ornament levels) has not been done; everything above is static.

## 7. Addresses (for docs/re/symbols.tsv)

| Address | Role |
|---|---|
| 0x0062E680 | route_overrides.xml parser (default, block%d, replay) |
| 0x0062EBF0 | route-track per-frame distance updater (block blend, outputs +0x620..) |
| 0x0063B2A0 | route-track plugin constructor (vtable 0xCE8D40) |
| 0x0064C070 | route-track distance defaults/reset (0xDB4C7C..0xDB4C9C) |
| 0x0064C310 | lod_overrides.xml parser (`LOD`, `Systems`) |
| 0x0064C560 | route-track data-package dispatcher (`overrides`, `route_override`, else SURFACELOD) |
| 0x0064C7E0 | route-track post-load push (crowd, shadows/reflections, cull distances) |
| 0x00652750 | route-track init (creates OrnamentSystem +0x590 via 0x985050) |
| 0x005B51A0 | render task setter (near +0x40, clip +0x44, cull +0x48) |
| 0x005B71A0 | main scene interface slot 1: world cull -> +0x48, world clip -> +0x44 |
| 0x005C8080 | main scene render task constructor ("vis:main scene"; defaults cull 1000, clip 10000) |
| 0x005C7F90 | main scene camera setup (far = +0x44 into 0x63A370) |
| 0x005FAD10 | per-frame pass setup from route-track outputs (refmap, obj sizes, shadow 225) |
| 0x0064BCD0 | base render task constructor (+0x40 1, +0x44 100, +0x48 100) |
| 0x009522F0 | ornament_attributes.xml parser (0x40-byte records) |
| 0x00952B30 | tracklodsettings SURFACELOD parser |
| 0x00952CB0 | SURFACELOD near/far weights with track cull cut-off |
| 0x00951E40 | per-type pass/level buffer table from 0xE4F91C |
| 0x0095D2A0 | per-level v ranges from lod_distance_00..02 (+20 m for scenery) |
| 0x0095D880 | append instance to (level, pass) buffer; cap; xFadeWeight |
| 0x00965790 | ornament distance metric (near-corner distance, FOV-warped, normalised by D) |
| 0x0096EC80 | level dispatch by pass code (0x400 range test, 0x401 level 1, 0x402-0x404 coarsest) |
| 0x0096FBC0 | per-instance LOD evaluation (shadow flags, key-feature gates) |
| 0x00979430 | static ornament pass submit (k = tan 27.5 / tan(fov/2)) |
| 0x00979590 | distant-type pass (own far plane, all instances) + streamer update + per-slot queue flush |
| 0x00986320 | pass code + sub-pass -> slot 0..10 (-1 = none) |
| 0x009529A0 | queue a type for a slot (called from 0x96FBC0 at 0x96FCD3) |
| 0x0096EBF0 | submit a type's levels for a slot (instanced if count > level +0xC, else one by one) |
| 0x00951B50 | submit a level's instanced buffers |
| 0x0095D760 | submit a level's instances one by one |
| 0x00ABD040 | box-frustum test used by the distant pass |
| 0x0094BEB0 | ornament streamer camera update (copies camera +0x50..+0x8C) |
| 0x0095E910 | ornament streamer creation (route config +0x284, "streamer serialiser") |
| 0x0097D400 | OrnamentSystem init (clears +0x280) |
| 0x0097F7C0 | second ornaments.bin loader path that passes the +48 flag (call at 0x98027E) |
| 0x0097CE80 | ornament type render setup (levels = lodCount + 1, <= 3) |
| 0x0097D9D0 | ornament type creation (attributes copied, buffer max clamped) |
| 0x00980830 | ornaments.bin instance list loader (scenery category) |
| 0x00985050 | OrnamentSystem constructor (0x3F30 bytes, vtable 0xD13C64) |
| 0x006E2760 | getter of the 225 m shadow_dist output (+0xCC8), vtable 0xCF089C slot 0x120 |
| 0x00CF089C | vtable whose slot 0x120 reads +0xCC8 (constructors 0x6FC700, 0x6FC7D0, 0x7068F0); [I] the object 0x5FAD10 writes |
| 0x00DB4C88 | constant 225.0: shadow_dist default and fixed output |
| 0x00E4F91C | ornament pass table (11 x {3 level flags, float}) |

## 8. Evidence and reproduction (research)

- Tools used (all existing): `C:\Dev\Reassembly\target\release\grid-binxml.exe` (binary XML ->
  hex TSV), `tools/survey_pssg_payloads.py` (PSSG node survey), `tools/re/grid_re.py`
  (lookup/xrefs/dis/decompile, master project read-only). Scratch scripts (not committed) in the
  session scratchpad: `count.py` (draws/tris per LOD per prototype), `orninst.py` (instance
  weighting), `scan.py`/`fscan.py`/`bytes.py` (displacement searches).
- Private outputs: `local/track-lod/` in this worktree (`*-lod.tsv`, `*-route0.tsv`,
  `wash-orn.txt`, `wash-objects-all.txt`, `wash-objects-levels.txt`, `wash-scenery.txt`).
- New decompiles cached in `C:\Dev\Reassembly\local\re-cache\` this session: 0064C070, 009522F0,
  0095CD90, 00961640, 009637C0, 00952B30, 009521E0, 0064ADB0, 0064B100, 0064C7E0, 00898EB0,
  0062F420, 00952C10, 00985050, 00966B40, 00966080, 00982830, 00980830, 0097D9D0, 0097CE80,
  00619AD0, 00951E40, 0095D2A0, 00951C40, 0095D880, 0095D5D0, 0095D200, 00951CB0, 009514F0,
  00951740, 00951940, 0096EC80, 0096FBC0, 00965790, 00979430, 00979590, 005C8080, 005C88D0,
  005C85D0, 005C8570, 005C8A10, 005C8370, 005BCC40, 0064BCD0, 00643BC0, 005B6E00, 005C04C0.
  0x62EBF0 is not a function in the master analysis (decompile miss); read from disassembly.

## Static reference visibility lifecycle (G333)

Static track references create hidden ornament levels and their Lods resource just as driving does. The selector must therefore install in shared application setup, not only when Driving exists. Registration now occurs once for all scenes; the existing resource guard safely skips scenes without Lods. Level distances, shadow levels and selection math are unchanged. An ECS lifecycle regression covers absent resources and real near/far camera changes. Initial548tests and post-main551tests, combined-feature Clippy/release and both pre/post-main three-run windowless GPU controls pass. Opposite-face static references now show the fence/stands with default LOD; an ordinary twelve-car600tick control retains all ordered player/input/handling/deformation records and the exact final PNG from G331. G331's earlier LOD0-isolated fence proof remains a separate experiment. Private evidence: local/graphics/fence-sidedness01/gpu05-default-lod01/. All-track/device/performance parity remains unverified.
