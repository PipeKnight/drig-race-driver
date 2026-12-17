# Car LOD selection and car shadow casters

How the original picks a level of detail for each car and which cars draw into the shadow maps. The selection analysis uses the unpacked executable (`grid_re.py dis|xrefs|decompile`, master Ghidra project read-only) plus the shipped data. The motion-palette check below uses retained draw records. [O] means observed, [I] means interpreted.

## Data

- [O] `system/render_persistent_data.xml` line 38 hands `/data/cars/carlodsettings.xml` to `VehicleManagerPlugin` with `userdata="lod settings"`. The exe has no `carlodsettings` string; the name lives only in that manifest.
- [O] `carlodsettings.xml` has 9 `lod_setting` blocks: `low medium high ultra replay_low replay_medium replay_high replay_ultra FE`. The parser reads `lod_cap_0..7` and `lod_distance_0..7` for each. The file gives caps 0..5, distances 0..6 for the race sets and 0..5 for the replay and FE sets.
- [O] Constructor defaults (0xA13994): every cap 0 [I: register holds 0], `distance[i] = (i + 1) * 5.0` (5, 10 ... 40 m). Entries missing from the file keep these values. So `lod_distance_7` is 40 for every set, and `lod_distance_6` is 35 for the replay and FE sets.
- [O] The graphics option `vehicles lodQuality` (0..3, `hardware_settings_config.xml` line 38, menu category `vehicleLOD`) picks the set: race set = quality, replay set = quality + 4, default 2/6 (0x5F48B0).

| set | caps 0..5 | distances 0..6 (m) |
|---|---|---|
| low | 1 1 1 1 6 99 | -10 20 30 50 70 150 5000 |
| medium | 1 1 2 2 7 99 | -10 20 30 50 70 150 5000 |
| high | 1 1 3 3 8 99 | -10 20 30 50 70 150 5000 |
| ultra | 1 1 4 4 8 99 | -10 10 40 60 80 150 5000 |
| replay_high | 1 1 3 3 10 99 | 5000 5001 30 50 200 5000 (35) |

## LOD meshes in the car files

[O] The loaders 0x8FF0A0 and 0x900560 put scene nodes named `xN_*` (or `*_xN`) under a group `LOD%d_` at model slot `+0xF0[N]` (16 slots). `+0x130` = coarsest slot present, `+0x134` = finest present (0x9006F3). Lacetti, from `grid-tools pssg-mesh` and node names:

| level | file | lac triangles | content |
|---|---|---|---|
| 0 | `_highLOD.pssg` | 22,688 | full car, with suspension and wishbones |
| 1 | `_highLOD.pssg` | 16,115 | without suspension and wishbones |
| 2 | `_lowLOD.pssg` | 7,613 | full outside, no interior |
| 3 | `_lowLOD.pssg` | 4,105 | no exhaust or brake pods |
| 4 | `_lowLOD.pssg` | 1,558 | body panels, glass, wheels |
| 5 | `_lowLOD.pssg` | 495 | `main_body` only (3 meshes) |

BMW and 911 low files have the same level 2..5 layout (level 5 is `main_body` only). `x1_exhaust_*_emmitter` dummies also sit in the low file. No level 6 or 7 meshes and no impostor exist. A request beyond the coarsest level hides the car (below).

[O] In the observed warm race load (docs/REFERENCE_DEPENDENCIES.md) the player car (lac) read `_highLOD`, `_lowLOD`, `_gen_high`, `_gen_low` and the high livery. The opponent BMW read only `_lowLOD`, `_gen_low` and low liveries. [I] Opponents normally own only levels 2..5, so their finest level is 2. The capture came from a warm process, so this is not proven for every mode (replays, FE).

### Checking wheel motion across levels

[O] A census of the 44 high and 44 low banks found 264 matrix palettes.
Count named `wheel`, `tyre` and `disc` joints by corner, independently of
the shader names. All 44 cars have 12 such joints at each of LOD0–2.
At LOD3 five still have 12 and 39 have eight (no separate tyre). At
LOD4 all 44 have four (wheel only); at LOD5 all have zero. The counts
describe the banks; they do not prove which level a camera selected.

[O] The joint IDs in the [motion pass](TREAD_NORMAL_DETAIL.md#le-mans-daylight-at-260957-kmh)
and the palette length together give one candidate each for the retained
Lacetti LOD1 and Supra LOD0, 1 and 2 groups. They give **two** candidates
for the 32-entry group in Shibuya: NSX and Supra LOD4 both use wheel
IDs 18, 19, 22 and 23. The eight other slots carry ID 1000 and zero weight.
Across the two adjacent frames ending at Present 93826116:

- In model coordinates, 27/32 joint origins are within 1 mm of the NSX
  bind positions on all four uploads, versus 0/32 for the Supra. The
  five exceptions are the four wheels and the right front bumper.
- The draws have 106 and 248 triangles. NSX LOD4 has both counts
  (headlight pod and tyre wall); Supra LOD4 has neither.
- Palette entry zero is about 25 mm from the model origin. Inverting
  the model inverse uploaded at c0 instead recovers the next c226
  translation within 0.035 mm. The independent 58-entry Supra LOD1
  group agrees within 0.037 mm.

[I] The 32-entry group fits the NSX. The agreement identifies the more
likely bank, not the player or the geometry of every fragment. A test
that assumes joint zero is always the body origin, or picks the first
bank with the right number of joints, can misidentify both pose and car.

## Selection, per frame (0x9F42A0)

The real work happens in the call 0x608940 -> 0x5FD310 -> 0xA04660 -> 0x9F42A0. 0x5FD310 passes the active CameraPlugin camera (FOV in radians at `+0x50`, converted to degrees) and the viewport aspect, then sets `+0x19D8 = 1.0`. [O] The other two callers (0xA04630, 0xA07FC0) pass an empty list, so they compute nothing. 0xA07FC0 instead applies the levels stored by the last selection pass (`+0x1A2C`, flag `+0x1A7C`).

```text
set  = active lod_setting (manager +0x1CC4)
for each car i:
    if box fully outside frustum plane 0, 2 or 3 (table 0xE500DC):
        m = max(far, 10000)                    # culled: sorts last, coarsest band
    else:
        d = |car_pos - camera_pos|             # 3D, metres; camera_pos at +0x19C0
        m = d * tan(fov/2) / tan(0.47996554)   # FOV scaling, reference FOV 55 deg
    band[i] = first k in 0..7 with m < distance[set][k], else 7     # 0xA14FD0
    sortkey[i] = m
    if offscreen_weight (+0x1CC8):              # 1 in race, set from camera in replay
        n = max corners outside plane 2 or 3
        sortkey[i] *= 2.5 if n >= 6 else 1.5 if n >= 4 else 1
order = cars sorted by sortkey ascending        # nearest first
cap = copy of caps[set][0..7]
for i in order:
    lo = model.finest (+0x134); hi = model.coarsest (+0x130)
    lod = hi if band[i] > hi else max(band[i], lo)
    if model.interior (+0x21F0) and (incar_cam (+0x1E7D) or interior.+0x42 or +0x1E7E):
        lod = lo                                # car with the cockpit forced to finest
    while cap[lod] <= 0 and lod < hi:           # cap full: push one level coarser
        lod += 1                                # (lod > 7 -> 0, unreachable with hi <= 5)
    if forced (+0x1A80 >= 0): lod = forced      # default -1, debug override [I]
    cap[lod] -= 1                               # the coarsest level consumes too (can go negative)
    level[i] = min(lod, hi)
apply (0x9CB0B0): focus car and not draw_player (+0x1CD4 == 0) -> hi + 1 (hidden)
model.set_lod (0x8F7480): empty slot -> next coarser present; none up to hi -> next finer;
                          lod > hi is stored as is and draws nothing [I]
if +0x19D8 == 0: every car gets hi + 1 (hidden)
```

Notes:

- [O] `lod_distance_N` is the upper bound of band N in FOV-scaled metres from the camera. With `lod_distance_0 = -10` the race sets never pick band 0 by distance. Band 1 covers 0..20 m (0..10 m on ultra). [I] In a race, chase-camera views draw the player at LOD1 unless the cockpit rule forces LOD0. The replay and FE sets (`distance_0 = 5000`) start everyone in band 0, and the caps give LOD0 to the single nearest car that owns it, then LOD1 to the next.
- [O] `lod_cap_N` is how many cars may use level N this frame. Cars are served nearest first (the sort key includes the off-screen penalty). A car whose level is full goes to the next coarser level. The clamp to the model's finest level comes before the cap check, so opponents that start at level 2 do not use up the LOD0 or LOD1 slots.
- [O] No fade either: `set_lod` (0x8F7480) stores the new slot at `+0x138` and `update_model_lod_nodes` (0x8F4F30) at once enables that slot's scene node and disables every other (`+0x40` flag per node, 0xBA0B80). A level change shows within one frame.
- [O] No hysteresis: nothing from the previous frame is read. [O] The player gets no cap exemption apart from the cockpit rule and the hide rule.
- [O] Set choice (0x607BC0): FE set 8 when `ctx+0x21C4 != 0` and 0x4CE080() (front end [I]). The replay set is used when `ctx+0x2254 -> +0x42` is set (replay playing [I]). Otherwise the race set is used. `+0x1CD4` (draw the focus car) is cleared for the `bumper`/`bumper_reverse` cameras (0x99C2F0 call in 0x607BC0). `+0x1E7D` = camera is `bonnet`/`dashboard`/`head-cam` and not 0x5ECC80.

## Shadows (0x9CB5B0, pass 0x401)

0x9CB5B0 submits the vehicles for every pass. Its last argument is the pass code: 0x400 colour pass at the current level, 0x401 shadow, 0x403 rear-view mirror (coarsest within 200 m of the mirror camera), 0x404 road reflection.

- [O] The CSM plugin (`CMR6PluginCSMShadows`, init 0x5CC6D0) creates "Shadow Cascade" passes 1 and 2. Their callback 0x5C02D0 (`cascade > 0`, and skipped when `+0xDD8 == 3`) submits that cascade's caster list from the VehicleManager with code 0x401 and only the non-focus targets. 0x5CCDC0 (`car_layer1`, `car_layer2`) submits two lists with code 0x401 and only the focus-car targets.
- [O] In the exterior branch of pass 0x401, the car must have a visible LOD (`current <= coarsest`), its `+0x3A34` must be zero (ghost or fade [I]), and it must not be in the manager's three-slot exclusion table. Shadow mesh = the model's coarsest level (`+0x130`, LOD5 `main_body`, 495 tris on lac). The focus car (`+0x1EA8`) uses its current level instead when its coarsest level is above 2. An active cockpit (`interior.+0x42`) selects a separate branch.
- [D] The cockpit branch requests the logical slot `max_lod + 1` for the
  exterior, submits the separate interior root, and visits saved component
  IDs with `max_lod` for pass `0x401`. The LOD resource getter `0x008F5C80`
  refuses slots outside the real min/max range before reading the resource
  table at model `+0x3918`. A separate scene-node table at model `+0xF0`
  can be checked for a populated entry even when that getter refuses it.
  Lacetti, Supra and Charger ship exterior `LOD0_`–`LOD5_` across their
  high and low banks; none ships `LOD6_` under that label. This does not
  settle the runtime scene-node slot. Both retained native Jarama cockpit
  frames write the Supra's authored active front doors from **LOD1**, not
  the model's globally coarsest installed bank. The saved component IDs
  come from the [cockpit XML partition](SUN_SHADOWS.md#focus-car-lists-for-cascade-0).
- [O] Of 77 configured exterior components across 43 interiors, 74 have
  eligible sections in the high bank. All 74 have a direct LOD0 parent;
  72 have a direct LOD1 parent. Both missing LOD1 parents are fixed doors.
  Their LOD0 matrices and their LOD1 main-body matrix are identity, and
  neither door belongs to the movable-part list. Three other entries have
  no geometry in either level.
- [I] A rigid body parent would preserve motion for an active fixed
  component missing from the colour level. An absent hinged door cannot
  borrow that motion. This is a port fallback proposal, not an observed
  native submission.
- [I] So every visible opponent in a cascade's caster list casts a shadow with its coarsest body. The player car casts at its drawn level into its own car layers. The engine has no separate count cap and no blob shadow. Not traced: how each cascade's caster list is culled (cascade ranges `shadowRange0..2`, 0x5C04C0). The track `shadow_dist`/`shadow_obj_size` values (0x62E680, `route_overrides.xml`, e.g. Donington 150 m) belong to track-object culling and have no link to cars.
- [O] The option `shadows enabled` (off on low presets) toggles the whole system (`+0x18B`, 0x5CC6D0).

## Vehicle levels in wet-road reflections

The road collector `0x005EC880` passes the reflected query's own list
and count (result +0xD4/+0xD0) to `0x009CB5B0`. The 200 m test in the
**rear-view mirror** branch is not the road's vehicle selector.

For an exterior model in pass 0x404, a current level beyond the last
slot hides the car. Otherwise take the coarsest slot, **except** for the
focus car when the last slot is greater than two: then use the current
slot. The selected slot still has to exist within the loaded range.
This is the same level choice as the shadow branch, without its two
0x401-only rejection tests. With the interior active the function takes
a separate path (slot after the last exterior slot and the interior
node); the exterior rule alone cannot qualify cockpit reflections.

The retained G428 frame tests the distinction. Compare the road draws
to the main colour target resolved at 93824232. Match the root rotation
and location, then intersect the possible levels **independently** for
each set of draws using the installed vertex count, stride and triangle
count. The last column also requires the same three stream bindings,
index buffer and draw geometry; the full c12 palettes match on the same
17 pairs.

| Model, reflected X (m) | Main level / draws / matrices | Road level / draws / matrices | Same buffers |
|---|---:|---:|---:|
| Supra 152.2903 | 1 / 16 / 58 | 1 / 13 / 58 | 13/13 |
| NSX 126.8172 | 4 / 8 / 32 | 5 / 2 / 1 | 0/2 |
| NSX 107.4487 | 5 / 3 / 1 | 5 / 2 / 1 | 2/2 |
| Skyline 23.08689 | 5 / 3 / 1 | 5 / 2 / 1 | 2/2 |

For the nearer NSX, even the first matrix differs: main minus road
translation in the reflected model frame is approximately
**(+0.021, −25.041, +0.010) mm**. The identical rotation and close
translation support the pairing; they do not justify a constant offset.
An inactive low-detail mesh may have a stale transform in the port.
Use its own bind transform and the displayed car pose rather than the
active main-view mesh or a previous pose. See
`local/lighting-integration03/vehicle-planar01/levels.json` and the
[material evidence](ROAD_MATERIAL_RESPONSE.md#vehicle-inputs-to-the-planar-pass).

The independent section collector read 264 levels from 88 geometry
packages and 176 general/livery packages across 44 models. For all 19
reflected draws the selected material, finish, alpha-test flag and
summed vertex and triangle counts agree. For example, the Supra wheel
draw has four parts (4,008 vertices / 2,664 triangles); the nearer
NSX wheel draw has one (120 / 64). This checks 83 sections in the
fixture, not a runtime render.

At native integer pixel centres, projecting the 83 sections with only
the reflected body and each section's bind transform changes 150
draw IDs relative to the measured palettes. Using the main body root
instead changes 157. Using the reflected body and just the four hub
motions reduces 150 to 20; adding spin alone gives 143. Applying one
measured spinning wheel transform per corner to the rim, tyre and
disc, with separate non-spinning calipers, leaves 11 differences
(reverse spin: 26). Giving each wheel-related joint its own measured
transform leaves seven. The original palette covers 9,795 pixels.
This CPU projection omits alpha testing and scenery occlusion. It
supports using the presented suspension and wheel pose rather than
reconstructing wheels from vehicle speed. It does not recover the
running car's pose from the saved body matrix alone.

Evidence: `local/lighting-integration03/vehicle-planar-sections01/verification.json`
and `local/lighting-integration03/vehicle-planar-fit02/verification.json`.

The remaining 11 draw-ID differences with shared per-wheel motion
are sensitive to **translation**. Replacing the bases alone with the
recorded ones changed no draw ID. Substituting individual translations
fixed four samples on the rear-left tyre, five on the rear-left exhaust,
one on the front-left bumper and one on the front-centre bumper. The
four changes together reproduced every draw ID. The 14.503 mm rear-left
bumper displacement, the largest rigid displacement, changed none.
This is a CPU projection without alpha testing or scenery occlusion;
the substitutions are measurements, not offsets for the renderer.
Preserve the individual posed joints when available. See
`local/lighting-integration03/vehicle-planar-joints01/verification.json`.

### Textures in the reflected vehicle draws

The G428 frame's 19 reflected car draws refer to 26 non-null managed
textures apart from the cube and Day. Matching the destination address,
byte count and per-level lock interval identifies 235 copies, of which
205 supply the last level sets. Several levels can be locked at once,
and the focused body was written four times. For 22 textures all 168
last levels match the installed data. The focused wheel diffuse and
packed map match the high bank, both NSX wheel colours and the Skyline
sidewall match low. Opponent scratch maps on body draws match low.
Identical high and low packed body maps cannot distinguish the tier.
The detailed lamp and disc draws all read the same four high-bank inputs:
lights, normal, packed response and lights-on. Do not assign scratch
ownership from slot presence alone: two NSX wheel draws still have the
Supra scratch texture bound.

In the intact installed data the green byte is 255 throughout the
13 associated packed/metallic source blocks (16,024 input vertices).
The port's `1 - green` control therefore gives zero scratch weight,
including on the 4,008 Supra and 2 × 120 NSX wheel inputs. The same
holds across 1,361 non-empty stream instances for seven material roles
in both banks of 44 models (2,103,686 input vertices, counting repeated
blocks). This does not measure live damage, interpolated shader values
or the original vertex shader output. Evidence:
`local/lighting-integration03/planar-scratch01/verification.json`.

The **live** G428 inputs differ. Declaration 10912976 reads `D3DCOLOR`
from stream 0 at offset 12 of 16 bytes. All 13 associated vertex paths
export `1 - green` and pixel programs 366 and 790 multiply that component
by the S1 alpha before mixing. The last stream-0 uploads contain 347
zero-green vertices: 5 and 5 on the two NSX wheels, 95 and 158 on their
bodies, 79 on the Skyline body and 5 on its wall. The seven focused
draws still have zero scratch weight. With the installed index lists,
all 347 vertices participate. Using the uploaded positions and recorded
joint matrices in the isolated car projection changes one winning pixel.
It predicts 13 nonzero weights on the first NSX body and one on its
wheel at (138, 111). This projection ignores scenery and texture alpha.
The 13 live indexed streams match the installed triangle order and
primary UVs (11 distinct index buffers and 11 UV buffers). All 347
weighted vertices are referenced, on **292** triangles: 5, 7, 79, 128,
66 and 7 respectively. The six draws change RGB at 4, 2, 25, 0, 8 and
2 pixels. Only 2 and 25 on the first NSX still have the same RGB at
the end of the raw pass. These include all 14 predicted pixels. This
does not exclude a later write of the same colour.

Visible geometry alone does not establish a scratch contribution. At
the wheel pixel, the projected weight is 0.28165 but both levels around
the estimated LOD of 4.62 have zero sampled alpha. The estimated RGB
rounds to the observed (22,19,14). On the 13 body pixels, the CPU
estimate of weight times trilinear alpha spans 0.25–85.85 in byte units.
The wheel and body sample different atlases. Do not infer the binding
policy from the intact bank or equate the CPU estimates with GPU deltas.
See `planar-colour01`, `planar-colour-geometry01`, `planar-index01`,
`planar-opponent01` and `planar-footprint01` in `local/lighting-integration03/`.

#### Texture ownership and mapped joints in the road reflection

The cabin follows the **individual livery**, even though its basic
reflection program does not sample a packed map. The original Supra
draw at 93810202 reads `sup_cabin.tga` at `0x54475100`. Its contents
match three of the inspected high liveries; this cannot identify a
unique livery. Suspension at 93810159 instead reads `sup_susp.tga`
at `0x544746a0` from the high general package.

Across 44 installed models, the following package membership holds
independently for 316 high and 316 low liveries, including hero and
user packages. This is a test of the physical packages, before mods,
number composition or substitutions.

| Diffuse suffix | Owner | Reflected input |
|---|---|---|
| `main`, `wheel_tm`, `cabin` | Selected car and livery | Selected tier, subject to edited high art |
| `lights`, `tread_tm`, `susp` | Model | That model's selected general tier |

The first experimental resolver incorrectly requested the cabin from
the general bank. The earlier low livery list contained body and wheel
only, and its body clamp sampler was wrong for the cabin. The general
low diffuse list also lacked suspension. A reflected reader must use the
car's own cabin with repeat addressing and 1× filtering. Keep model
indices separate from car indices when two opponents share a model.

The initial geometry inventory included 33 aerial streams. The shader
pack gives `aerial` only masks 1 and 2. Removing those streams and
excluding the two blended glass programs matches the independent
opaque mask-32 inventory on all 264 levels: 2,481 streams, 2,573,633
vertices and 2,190,553 triangles.

The 725 `car_light_pod` streams use the mapped reflection program.
Split them by the actual vertex and index ranges of the palette joints:

| Role | Joint draws | Finite saved basis |
|---|---:|---:|
| Head lights pod | 492 | 483 |
| Rear lights pod | 646 | 642 |
| Lights pod matt | 742 | 741 |
| Discs | 724 | 724 |
| Grills | 170 | 170 |

The optics name filter alone misses 894 eligible draws. Conversely,
18 other `Grills` draws use the ordinary `car` group. Decide from the
selected pass, not the role name. Preserve the axes for a second
reader even when the main optics do not use them. A zero tangent or
binormal is a finite authored value. The 41 nonfinite normals are in
10 streams and touch 43 triangles. Falling back per joint rather than
per stream limits the affected scope to 14 draws (811 vertices).
The inventory establishes input availability, not pipeline execution.

Evidence: `local/lighting-integration03/planar-inventory02/{inventory,verified}.json`
and `planar-joint-basis01/verified.json`. The latter checks that each
joint's indices stay in its vertex range and that the mapped ranges
cover their index streams exactly.

For a deformed joint, keep the same vertex layout but clear the
saved normal **and both shared axes**. A nonzero tangent alone can
still perturb the lighting after the normal has been cleared. When
discarding unused optical data, remove the shared axes only if no
paint normal uses them. The `saved_frames_follow_dents_and_reset_in_the_same_vertex_layout`
test compares full and cached projection and checks packed rest bytes
after reset. This addresses deformation of existing streams; admitting
the additional reflected readers is a separate step.

The combined Bevy host in `local/lighting-integration03/planar-joined02`
now resolves Cabin from each livery, low suspension from the general
bank and low diffuse slots by car index including player zero. The
four-car fixture binds 51 texture slots across 19 draws and 12 materials
both at full size and with `mipskip2_1024+1`. The all-tier stock-00
check materializes 14,606 of 14,606 selected joint sections (2,160
plain, 3,971 packed, 5,701 metallic and 2,774 mapped), including 833
Cabin sections. It rejects 32,600 missing-input controls. The 19
recorded draws also match the texture names, bank tiers, colour sampler
states, alpha thresholds and 168 checked constant components. See
`verification.json`. This checks the resolver with real Bevy assets;
scene ownership, GPU submission, damage and custom art remain separate.

#### Exterior geometry and main-view ownership

The high-detail display bindings do not enumerate all low-detail sections.
`local/planar_exterior_coverage.py` checked the rigid joint draws of 44 models
at six exterior levels (`local/lighting-integration03/planar-exterior-coverage01/verification.json`).
The level counts were 4,499 / 4,144 / 3,728 / 2,885 / 1,668 / 124. Within
each model and level there were no duplicate draw IDs or joint/role pairs.
Of 8,405 low draws, the LOD0 material filter loses eight (six light pods,
two glass); the LOD1 filter loses 32 (five light pods, two glass and 25 tyre
walls). One of those walls belongs to the coarsest level's main body joint.
These counts precede pass selection; they are not counts of visible omissions.

The reflected pass needs the low tier's original draw order and its own material
selection even when the main view has no binding. For a shared mesh, batch
invalidation and GPU residency are separate requirements. `car_batch::refresh`
reads `AssetEvent::Modified`; a layout-compatible `mesh_stream::replace` can
write through `get_mut_untracked` without this event. Simply treating a hidden
member as directly visible can therefore leave a stale batch after damage.
Check both consumers on repeated dents, reset and removal of the last reader.

#### Numbers in the reflected body textures

The four remaining BC1 body inputs differ only on blocks intersecting
the number placements from each car's `decals.xml` (3,269 of 611,668
blocks over 37 levels). Compare equal dimensions, including the first
reduced mip of every high package for the opponents:

| Geometry | Closest body | Changed base blocks | Best high at same size |
|---|---|---:|---:|
| Supra LOD1 | high 00 | 1,653 | 1,653 |
| NSX LOD5 | low 03 | 231 | 25,051 |
| NSX LOD5 | low 01 | 231 | 24,902 |
| Skyline LOD5 | low 01 | 190 | 24,246 |

Using unflipped V misses every changed base block. Separately, comparing
each digit position with all ten installed glyphs at equal width selects
**24, 23, 16, 05**, respectively, on both sides of each car. All 16
choices agree with the corresponding database text. The smallest margin
over the next digit is 8.56 RGB8 MAE. In particular, two opponents with
the same model need distinct numbers and `05` needs its leading zero.

Glyph identity does not establish the exact compositor. On these eight
unrotated panels, interpolating straight encoded glyph channels between
authored mip levels using the larger texel footprint reduces mean error
from 25.26 to 19.05 on the first sides and 25.54 to 19.60 on the other
sides. This CPU comparison uses decoded base images without recompression;
it does not test rotated slots, more digit counts or the whole mip chain.
See `local/lighting-integration03/vehicle-planar-numbers01/{scores.json,numbers-ru.png}`
and `vehicle-number-filter01/scores.json` alongside it.

For a known source number use the same car's chosen low
package and reapply the number there. A generated team design or changed
atlas cannot safely be replaced with stock art. See the [number
compositor](CAR_LIVERY_DECALS.md) and private evidence under
`local/lighting-integration03/vehicle-planar-uploads01/{joined,blocks01}.json`.

The shared bank candidate retains a slot per car including the player.
Only a live road producer requests the player's low tier, cabin and low
suspension. The database key comes from the chosen installed design,
not the car's position in the field. A manual number can still be applied
to custom high art. A low body gets a fresh number composition only when
both the original high body and the resulting numbered bytes have known
provenance. Overridden maps and later edits fall back independently.
These are inputs for a reflected draw; loading them does not establish
that a vehicle was submitted to the road map.

## Port

Before F600: `crates/grid-app/src/main.rs` `load` always read `_highLOD.pssg`, and `--lod` accepts only `LOD0_`/`LOD1_` (default `LOD0_`). `append_car` loads the player and each opponent model with the same `lod`. Everyone drew LOD0 (22.7k tris on lac), `_lowLOD.pssg` was never read, and every car part cast shadows unless marked `NotShadowCaster` (car_batch.rs).

F600 (shadows): `append_car` also reads the model's `_lowLOD.pssg` and merges its coarsest level (the highest of `LOD5_`..`LOD2_` present) into one position mesh in the parts' rest frame (`shadow_body`). Each opponent gets a `car_batch::ShadowBody` with that mesh on render layer 29; the sun's layers become 0 and 29, so the body casts while no camera draws it. car_batch poses the body with the car (the pose its batches use) and hides it when none of the car's parts is in place. That car's parts and batches get `NotShadowCaster`, also a part that leaves its batch (a loose panel casts no shadow of its own). The player keeps its parts' shadows. A model without a low file keeps its parts' shadows. With `GRID_CAR_BATCH=0` nothing changes (no bodies).

F609 (levels): `low_lod` (main.rs, the same read as the shadow body) also keeps levels 2..5 as parts: placed like the LOD0 parts, materials under the model's prefix, only materials the LOD0 parts have (all of them on the BMW and the Lacetti). Each opponent gets those parts as `car_batch::LodPart { level }` opponent parts, spawned on the hidden layer without shadows and wearing the materials of its LOD0 parts of the same name (its livery, body occlusion). Wheels, tyres and discs follow the wheel motion like LOD0 wheels. Body parts own a mesh per car and deform with the car's field like the LOD0 parts (`OpponentDeforming`). car_batch merges each level per car and material as it does LOD0 and keeps the parts it cannot merge (wheels, glass) as extras.

Each frame `car_batch::select_levels` applies 0x9F42A0 with `car_lod::select` and the race set of quality 2 ("high", read from `cars/carlodsettings.xml`, `car_lod::load`):
- distance from the camera to the car's pose, scaled by `tan(fov/2)/tan(27.5 deg)` with Bevy's vertical FOV [I: the original's FOV axis is unverified];
- sort key times 1.5 or 2.5 when 4 or 6 of the corners of a 2 x 1.5 x 4.6 m box around the car are beside the view (AUTHORED box), and `10000` m for a car wholly outside the view;
- caps per level, nearest first, a full level pushes the car coarser, no hysteresis.
The batches and extras of the chosen level go to the default layer, the others to the hidden layer. Cars that show LOD0: the player, a model without a low file, and an opponent with a LOD0 part off its batch (a loose or detached panel, AUTHORED: the original moves its low panels too, not traced). `GRID_CAR_LOD=0` keeps every car at LOD0 (comparisons).

Cascades (F616): 0x5C02D0 returns at once for cascade 0 (`0 < param_1`) and otherwise submits every caster list it has for that cascade with code 0x401: the list at `+0x38+4n` through 0x95FE90, the vehicles (0x9CB5B0), and the lists through 0x85CC80, 0x979430/0x979590 and 0x97A160/0x97A250 (characters, trees, ornaments [I]) [O]. The world's shadow uses cascades 1 and 2, and opponents cast in both like the rest of the scene. The separate [focus-car list construction](SUN_SHADOWS.md#focus-car-lists-for-cascade-0) feeds cascade 0.

Fades (F708, owner 2026-11-02/03: nothing should appear in view) [deviation]: a car's level change, by distance or to LOD0 for a loose panel, fades over 0.4 s with the ornaments' Bevy dither (TRACK_LOD 5). The old level's batches and loose parts stay drawn and follow the car until the fade ends; a camera move over 20 m in one frame switches at once; `GRID_ORNAMENT_FADE=0` keeps the hard switch. `GRID_ORNAMENT_LOD_TRACE=1` prints a `car_level_change` line per change (distance, NDC). Washington race start, ticks 600–839: 9 changes inside the view at 50–75 m, among them four to LOD0 after first-corner contacts.

AUTHORED / not ported: the original's focus-car `car_layer` maps, the cockpit rule (opponents have no cockpit here), the replay and FE sets and the `vehicles lodQuality` option are not modelled.

`grid-car-lod-draws PATH.pssg` (grid-probes) lists a package's draws per `LODn_` bundle: BMW high 107 draws / 23,105 triangles (LOD0), 100 / 16,195 (LOD1); low 94 / 7,548, 70 / 4,018, 46 / 1,546, 3 / 494 (LOD2..5). The low file uses the same 16 material names as the high file.

## Unknown

- Whether the replay and FE modes load `_highLOD` for opponents too.
- The exact meaning of `ctx+0x2254 +0x42`, `+0x1E7E`, the `+0x3180` table and `+0x3A34`.
- Whether 0xBF7112 is `tan` (it is the CRT math helper also used for `tan(pi/2 - fov/2)` in 0xA04660), and whether the FOV is vertical.
- Frustum planes 0/2/3 are probably near/left/right, not checked.
- How often 0x5FD310 runs per frame (one camera or several).

## Addresses

| address | role |
|---|---|
| 0x9CA3A0 | VehicleManager xml dispatch (`materials`, `damage spec`, `lod settings`) |
| 0x99C130 | `carlodsettings.xml` parser, 9 sets x 8 caps (`+0x1A84`) and distances (`+0x1BA4`), stride 0x20 |
| 0xA135C0 | VehicleManager constructor: default distances (i+1)*5, `+0x1CC4 = 2`, `+0x1A80 = -1`, `+0x19D8 = 1` |
| 0x5F48B0 | `vehicles lodQuality` -> race set, replay set |
| 0x607BC0 | per-frame set choice, `+0x1CC8`, `+0x1CD4`, `+0x1E7D`, `+0x1E7E` |
| 0x5FD310 -> 0xA04660 | camera FOV, aspect and projection -> selection |
| 0x9F42A0 | LOD selection: FOV-scaled distance, sort, caps |
| 0xA14FD0 | distance -> band |
| 0x9CB0B0 | apply levels; hide the focus car when `+0x1CD4 == 0` |
| 0x8F7480 | model set_lod with fallback over empty slots |
| 0x8FF0A0, 0x900560 | `xN_` / `_xN` node grouping into `LOD%d_` slots; `+0x130`/`+0x134` |
| 0xA07FC0 | applies the stored levels (`+0x1A2C`) |
| 0x9F4D30 | writes the `+0x1A80` override [I debug] |
| 0x9CB5B0 | vehicle pass submission; 0x401 = shadow at the coarsest level |
| 0x5C02D0 | CSM cascade 1/2 caster callback (vehicles, characters, trees, ornaments) |
| 0x5CCDC0 | focus-car shadow layers `car_layer1/2` |
| 0x5CC6D0 | CSM plugin init, `shadows enabled` |
| 0x848E50 | a different `lod settings` parser (6 caps, `default/low/.../replay/FE`), reached via 0x8F2A60 with `characterQuality` (driver characters [I]) |
