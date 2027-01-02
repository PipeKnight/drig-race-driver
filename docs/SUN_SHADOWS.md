# Sun shadows: the original's cascades and the port's

How the original renders its sun shadows (cascade count, map size, caster selection) and how the port's Bevy cascades differ, 30 October 2026. Static analysis of the unpacked executable (`grid_re.py lookup|xrefs|dis|decompile`, master Ghidra project read-only) and the shipped `system/hardware_settings_*.xml`; no runtime trace of the original. Labels: [O] observed in the original (data or code), [I] inferred, [?] open. Costs and the port's caster culling: docs/PERFORMANCE.md "Sun shadow cost (F652)".

## 1. Short answer

- [O] The original's CSM plugin (`CMR6PluginCSMShadows`, init 0x5CC6D0) renders **three depth maps** (`depthMap0..2`, CSM +0x638/+0x63C/+0x640), all of one size, then a screen-space mask pass and a smoothing pass. The world (track ornaments, trees, characters, opponents) casts only into **cascade passes 1 and 2**; cascade 0 takes no world caster (docs/CAR_LOD.md "Cascades (F616)").
- [O] Map size: `<shadows size=...>` from the hardware settings, clamped to 128..8192, 1024 when the key is missing (0x601B30 -> 0x5B43E0). The shipped options: off and low `enabled="false"`; **medium 1024**, `maskQuality="1"`; **high 2048**, `maskQuality="2"`; the shipped `hardware_settings_config.xml` has 1024.
- [O] The ranges come from a per-view-mode table, not from XML (2.5). Outside views: cascade 1 from 0.4 to 76 m, cascade 2 from 59.9 to 252 m fading out from 117.5 m, cascade 0 around a point near the camera (the player car [I]) while the camera is within 50 m of it.
- The port draws **four world cascades** with Bevy's default bounds (10, 24.7, 61.2, 150 m) at 2048 (the enhanced desktop profile: first bound 18 m, 4096). Every cascade takes the world's casters.

## 2. Original

### Track switch and clear-only visibility

The map-size option and the track's permission to cast sun shadows are
separate inputs. The track manager reads `Systems shadows` from the
track-level [LOD overrides](TRACK_LOD.md#21-tracksregiontracklod_overridesxml-binary-xml-o)
and publishes the flag to `ShadowMapPlugin`. In the CSM path, the early
branch of `0x005CD5F0` clears the shared screen target to `(1,0,0,0)`
when either the hardware enable byte (`+0x62C`) or `enableShadowSystem`
(`+0xDE8`, registered by `0x005CC6D0`) is zero. `0x005E1890` sets the
four clear values, binds the target and runs the clear stage without a
geometry draw. The track write to `ShadowMapPlugin +0x89` has not been
traced through to those two CSM bytes. The earlier NightLights selection
in `0x0062E0F0` is independent.

**Observed on two consecutive frames, G428.** The installed track says
`shadows="false" reflections="true"`. Texture `0xfb71560`, level zero
`0x14275640` (1280×1024 A8R8G8B8), is cleared at calls **93796390** and
**93814544** to `0x00ff0000`. No draw writes that target before either
subsequent switch. Four detailed planar draws read the preceding clear.
The main car binds the second clear at S5 (`93815274`), including draws
`93815293/316/339`. Red is one, GBA zero: direct light is fully visible,
and no projected light is added. The separate vehicle contact mask has
four volume draws. An unshadowed sun must not erase that mask. See
`local/lighting-integration01/combined05/paint02/native-mask.json`
(`023e2741…`); this is a call ledger, not a readback of the entire mask.

**Port isolation.** The G428 diagnostic build ignored the track veto.
Four HDR pixel histories identify events 13251 and 13282. Constant
black/white controls isolate the pixels affected by that finish shader;
they do not label a material. With Day, geometry and the actual transfer
held fixed, RGB8 MAE before Type2 was:

| Finish support | Pixels | Untouched | Fully lit | Full shadow | Black reflection |
|---|---:|---:|---:|---:|---:|
| Whole program | 281,895 | 4.120 | 1.608 | 5.881 | 4.097 |
| Red band | 3,179 | 9.237 | 0.377 | 9.237 | 9.347 |
| Rear deck | 4,025 | 7.951 | 0.731 | 7.951 | 8.214 |

`paint02/{verification,scores}.json` (`cf4911c7…/61d659ee…`): original,
identity and restore agree exactly; alpha and the control facade are
unchanged. This explains the missing red diffuse light without altering
the finish equation, exposure, reflection strength or authored lamps.

The static user-setting control selects a **different compiled finish**.
At (640,781) the normal shader `e44fe307…` (draw 13251) reads a
1280×1024 Day image at Vulkan binding 21. Its light flags are 5, with
three cascades and 757 earlier depth-target draws. Both settings-off
captures (draws 10215 and 10205) have flags 4, zero cascades and zero
such draws. Neither program nor resource layout contains `day_shadow_mask`.
The 1024² depth resource still in the descriptor table is not a Day
mask. This differs from a projected night frame with a 1×1 fallback:
the projector unit here is zero throughout. These settings controls
do not test loading the track XML.

The later `loaded02` G428 run selected the track automatically. In
`registered/live/stdout.log`, `track_shadows source=lod_overrides.xml
enabled=false` precedes `shadow_layout quality=Off map_size=0 maps=0`.
The same view still attached 45 marking draws to both planar reflection
and contact AO. The AO image (`828f1407…`) matches the earlier shadowed
control byte for byte. The comparison uses a fixed camera and time;
the earlier settings test isolates the effect of shadows, whereas this
run also changes the scenery lighting.

`loaded02/shadow-controls01/verification.json` checked the track gate
against the player's `[video] shadows=off` and `GRID_SHADOW_LAYOUT=bevy`
in six additional renders. On the dry track, switching shadows off
changed 1,178,149 pixels with the authored layout and 1,205,009 with
Bevy's layout. Both Off images were identical. The dry scene retained
41 contact receivers with no planar camera. Under the wet track's veto,
the Bevy and user-Off controls retained all 45 marking receivers and
byte-identical raw, filtered and AO maps. All 4,756 / 4,910 final-image
differences were in the upper 100 rows, where this build's scrolling
card still used wall time. These are startup settings, not live changes.

### 2.1 Plugin init 0x5CC6D0 [O]

- Called once from `hardware_settings_read_graphics` (0x601B30). Sets the enable byte (plugin +0x62C) from `<shadows enabled>`; CSM +0x664/+0x668 (map width, height) = 0x400.
- Creates two render passes named "Shadow Cascade" with cascade numbers 1 and 2 (loop `local_24 = 1..2`), callback 0x5C02D0 per pass.
- Looks up the caster plugins: `OrnamentsPlugin`, `TreesPlugin`, `InCarCharactersPlugin`, `VehicleManagerPlugin`, `OrganismPlugin`, `FERenderPlugin`, `ParticleManagerPlugin`, `TrackManagerPlugin`.
- Three caster lists of 0x800 (2,048) entries each (plugin +0x554..+0x55C).

### 2.2 Map size 0x601B30 -> 0x5B43E0 [O]

`hardware_settings_read_graphics` reads `shadows size` into renderer +0xF48 and clamps it to 128..8192 (0x602137..0x602154); a missing key gives 0x400. (The next key, `reflections size` at +0xF3C, is clamped to 32..8192 with 256 as its default.) It then calls 0x5B43E0 on renderer +0xC0 (the CSM owner) with the size as width and height: `[ecx+0x664] = w; [ecx+0x668] = h`. 0x5BA1D0 (`csm_bind_depth_and_mask_resources`) creates the three depth maps from +0x664/+0x668 (0x5BA280..0x5BA322).

### 2.3 Cascade pass callback 0x5C02D0 [O]

For cascade `n > 0` with a pass object at CSM +0x38 + 4n, and unless CSM +0xDD8 == 3, it submits with pass code 0x401. It has no night test: on night routes the depth maps are still drawn, although the main view takes the NightLights mask instead of 0x5CD5F0 (docs/NIGHT_LIGHTS.md §3, F1440):
- the track surface through 0x95FE90, which draws nothing on any installed track ([below](#the-ground-casts-none));
- vehicles (0x9CB5B0): opponents with their coarsest level (docs/CAR_LOD.md "Shadows");
- characters (0x85CC80);
- ornaments (0x979430 for vis-list instances, then 0x979590 for the distant types and the per-slot flush, in both cascades 1 and 2; docs/TRACK_LOD.md section 3.5): level 1 (docs/TRACK_LOD.md section 4);
- trees (0x97A160, 0x97A250).

Each list comes from that cascade pass's own visibility result (pass +0x170), so the original culls casters per cascade by the pass's own view [I: the cull volume of the pass is not decoded].

### The ground casts none

Road and terrain never cast a sun shadow in the original [O]:

- 0x95FE90 walks the visible cells of the track surface and calls 0x8F7D10 for each.
  With the shadow pass code 0x401 that function submits one list only, cell +0x2C. The
  colour pass 0x400 submits seven (+0x10, +0x14, +0x18, +0x1C, +0x20, +0x28, +0x2C).
- The loader 0x95F840 (`createTrackSurfaceNew`) sorts a cell's nodes by name: `HIGH_`,
  `LOW_`, `NONLOD_`, `DECAL_`, `SHADOWCASTING_` and the `...BATCH_` twins. 0x8F7880 stores
  the `SHADOWCASTINGBATCH_` list at +0x2C.
- None of the 356 `.pssg` files under the installed `tracks/` contains the text
  `SHADOWCASTING`. The list is empty on every track.
- 0x95FE90 leaves out its owner's two further lists (+0x28, +0x2C: land and the like) when
  the pass code is 0x401.

Placed objects and trees do cast. Haruna is the only track with invisible casters made for
the purpose, `tunnel_natural_shadow_01` and `_02`, which shade its tunnels. Earlier evidence
agrees: 26 captured frames hold 4,620 shadow draws and none of them is ground
([TRACK_LOD.md](TRACK_LOD.md)), and leaving the ground out brought Jarama and Le Mans closer
to the original ([ROAD_MATERIAL_RESPONSE.md](ROAD_MATERIAL_RESPONSE.md)).

In the port every part of `tracksplit`, `routesplit` and `land` gets `NotShadowCaster` and
`static_batch::Ground`, so its merged batches cast none either. The ground still receives
shadows. `GRID_GROUND_SHADOWS=1` lets it cast again, for comparisons.

### People in race shadow passes

The crowd has everything a shadow caster needs, but the race never submits
it [D]. `crowd_max_shadow` (`lod_overrides.xml`, 2 by default) reaches the
crowd actor through `0x00689520`, and `0x00755390` limits the submitted
details by it for the pass codes 0x401, 0x402, 0x404 and 0x405. The only
crowd submit for the shadow cascades is the call at `0x005CD2F8` in
`0x005CCDC0`. It goes to `0x0076B810` for cascades 1 and 2 and requires CSM
`+0xDD8 == 2`. `garage_world_set_active` (`0x004CD100`, at `0x004CD17F`) is
the only writer of that value; a race uses 0 outside and 1 in the cockpit.
One whole captured frame each of Milan07 and SF08 agrees: no draw into a
shadow map uses a crowd vertex stream [O].

Sun shadows of people in the port's races are therefore an addition at the
owner's wish (row 491). The run's resolved shadow quality decides
(`Quality::people_cast`): high and ultra on a computer have them; off, low,
medium and every level on the phone have none, and then no person is
submitted to a shadow map (owner, 2026-12-25). The Mac follows the same rule;
its cost there is not measured.
They reach as far as the bodies: 30-40 m,
where the body and its shadow fade together. Cards cast none. A person in
view casts with the detail that is drawn. People out of view whose shadow
falls into it cast with their coarsest detail, 400 at most. The shadows cost
1.0 fps of 100 in Milan and 2.8 of 101 in San Francisco on the owner's PC at
1080p ([table](CROWD_ANIMATION_RESEARCH.md#how-the-original-changes-a-person-into-a-card)).

### Focus-car lists for cascade 0

The `0x005CCDC0` setup also visits the two visibility lists using
`0x009CB5B0` for vehicles and `0x0085CC80` for characters. It directs
focus and non-focus submissions to distinct list owners; the regular
cascade callbacks still skip cascade 0. In the `cascade == 0` branch,
`0x005CCDC0` partitions the collected draw entries by the `car_layer1`
and `car_layer2` filter masks, concatenates those partitions with the
remaining list for the pass, and submits the result to `0x005BA930`.
The helper `0x00B9C9A0` partitions by two required bit masks on the
entry descriptor (`+0x60` and `+0x64`).

Two retained native Jarama cockpit frames (Presents `47273402` and `58501878`)
establish a live roster for the Supra. The `csm_wedge_shadow_1` pixel program
reads `depthMap0` through S1. Texture `0x149721e0` is a 1024×1024 single-mip
R32F render target, with level-zero surface `0x0F7A6580`. Each frame writes
47 indexed casters to that surface: 40 join to opaque interior colour by the
position stream, index buffer and indexed arguments; one joins to the driver
body; six match the installed LOD1 front doors' indexed ranges (paint, matt
and Cabin on each side). None of the observed casters is an exterior roof.
State calls `47262471` / `58490237` select `D3DCULL_NONE` for the six
exterior draws, and `47262661` / `58490290` restore `D3DCULL_CCW` for
the other 41. All 94 draws have depth writes enabled, alpha test and
alpha blending disabled. The selected ranges do not establish the
initial `ZENABLE` value.
The same executing PS reads mode-1 `discScales` at c30:
`[0.0016, 0.003333333, 0.006, 0]`.

`interior_xml_parse` (`0x00A13AC0`) resolves the names under `active_nodes`
against slot-zero exterior nodes. It partitions out components from the
six-ID table `0x00D14E68`: front left/right doors, fixed front left/right
doors, and left/right front door sills. `0x008FDB50` copies the IDs into
vehicle `+0x39D8` and publishes their count at `+0x39F0`. A count greater
than six clears the list. `0x009CB5B0` resubmits those components alongside
the cockpit interior in pass `0x401`. The installed 43 XML configurations
contain two qualifying components in 38, one in one, and none in four.
The exact rendered roster is verified for both retained Supra frames.

The installed shader pack gives the ordinary `interior` family and its
packed opaque and alpha variants mask-4, depth-writing
`csm_depth_opaque.psh.main` passes. The explicit `interior_windscreen`
group has only its colour pass, `mirror` has colour, velocity depth and
interior prepass, and `interior_netting` has colour and velocity depth.
None of these three authored groups supplies a mask-4 shadow pass.
A normal velocity/prepass depth writer is therefore insufficient
evidence that a section casts in the native car cascade.

**Forward glass control (Lacetti, Donington).** In the retained 05
port frame the Day mask is fully shadowed at the median of each of
eight 7×7 patches. At their centres, depth histories identify four
winning triangles on `int_window_fl` (both gloves and the steering
wheel rim and hub) and four on `int_window_f` (dashboard). The glass
was acting as a solid blocker. The sun is 34.6° above the car plane
and 28.1° behind the left lateral axis. Despite the rearward sun
component, the inclined windscreen is on the path from the dashboard.
The 05 image is a negative control for lighting, not a forward
brightness target. An image difference here can be a correction.
Check the direct component through the panes separately from shadows
of opaque pillars, roof, frames and cabin parts. A brighter image does
not by itself verify glass transmission or material response.

The matched full-view control tests the installed LOD0 body, doors and
six panes against the unfiltered rays from the actual 05 receiver depth.
Of 32,177 pixels brighter by more than 8 Y′ in 08, 15,793 see the sun
through the left pane and 14,362 through the windscreen without an opaque
shell crossing. Conversely, 1,077 of the 1,107 pixels darkened by more
than 8 Y′ by the separate shell in 07 have an opaque crossing, 1,064 of
them more than 1 cm towards the sun. This supports checking a combination
of the two changes. It does not show that the full shell is the native
caster list or that the remaining differences are correct. Internal
blockers, kernel support and exposure must be checked separately.

For the glass-only test, the held 05 forward capture was replayed with
each of the three pane instances clipped in the shadow vertex program,
then all three, then the original program. The visible depth was bit
identical in all six runs. Restoring the program restored all seven
stores. Removing the left pane alone took median Day visibility from
zero to 1 on each glove and the wheel hub, and to 0.704 on the rim.
The windscreen alone took the four dash patches from zero to
0.914/1/1/1. Removing the right pane alone changed none of the seven
stores at this light angle. The all-pane run changed 53,607 unexposed
scene pixels and 71,366 final pixels; the Type2 meter changed from 42
to 47 and exposure from 1.990234375 to 1.9873046875. Use the actual
Day and pre-merge stores to identify local lighting changes. Even the
isolated test brightened 1,268 pixels with a shell crossing more than
1 cm away. It establishes which panes suppress sunlight, not the
correct glass transmission or complete body coverage.

**Two different left-side observations.** On the same held forward view,
three samples of the lower window sill resolve to primitive 3 of draw
7493. The indexed positions uniquely match `int_door_fl`, `#Shiny Painted
Metal`. The 739 bright sites in the measurement band all have an open
central ray through the side pane. Their median unexposed RGB10 is
724/648/523. With the panes still excluded from shadow casting, removing
the Phong term changes **0/739** sites. Removing the environment gives
719/640/515. Removing only the direct diffuse term changes **739/739**
sites and gives 119/128/176. Removing the normal map instead makes the
median *brighter* (819/728/575). The isolated pre-Type2 store was restored
byte for byte. This explains the highlight; it does not calibrate its
brightness. The separate 281-site wide-left measurement looks at
different parts of the same door and cannot inherit that conclusion.

For the same 739 sites, the glass-only replay also measured the inputs
to the diffuse term. All **44** levels of the four sampled BC1 maps
matched the authored bytes. The sampler wraps both axes with linear
minification, magnification and mip filtering, zero bias. All 12 material
floats matched the tuned values at float32 precision. The bound sun,
backlight, ambient and directions matched the packed Donington light.
Day visibility was one throughout the band, including after the four-tap
lookup. Median sampled diffuse RGB10 was 692/690/692, median occlusion
858/1023 and median clamped sun cosine 490/1023. Reconstructing direct
diffuse from those per-pixel inputs gives median 602.3/517.3/344.8 and
a worst-channel discrepancy of 2.07 RGB10 versus the GPU subtraction.
This accounts for the bright paint *before* tone mapping. It supplies
no measurement of physical transmission through an actual window.

The retained Supra frames identify both normal-mapped opaque pixel
programs in the installed shaderpack (creations 336 with an environment
map and 732 without). All 58 selected draws have `c17.x = 0`. Both
programs use the Day red channel to blend from `c17.x` to one for direct
sun and glint, not for backlight and ambient. The occlusion map's green
channel scales the diffuse sum. Neither program establishes an extra
fixed transmission factor for the glass. This is a shader comparison,
not a matched native Lacetti capture.

As a geometric control, two-sided rasterization of nine opaque sections
on the main body and both front doors reproduced 80 held shell depth
samples within 0.019 mm. Projecting that map onto the held receivers
at the focused radius predicts full eight-tap coverage for 1,033 of
the 1,268 brightened sites with >1 cm of opaque obstruction, and at
least one blocked tap for the rest. Both glove patches remain fully
open. This prediction uses the old receiver depth, not a new game frame.

The held 07 forward capture provides an independent test of that
prediction. Its receiver depth matches 05 byte for byte. The full
2048² R32 target has 26 two-sided opaque draws and 87 cockpit readers.
Reprojecting their indexed geometry from the installed mesh with the
bound transforms reproduces 1,738,554 of 1,738,584 covered texels
within 1 mm. All 40 previously measured forward tap addresses and
depths agree. With this target, 1,036 of the same 1,268 obstructed
sites have eight blocked taps and none are fully open. The glove,
wheel and dash patches keep the same open counts as the nine-section
prediction. The exposed sill has 455 fully open sites and none fully
blocked. These are geometric comparisons on common receiver positions:
07 still has the pane shadows and its driver does not read this map.

The 43 configurations select 387 high-bank exterior sections across the
two levels. The seven `car_di_*` and three metallic paint variants all
have a mask-4 opaque depth pass with culling disabled. They account for
190 LOD0 and 187 LOD1 sections. The six other LOD0 and four other LOD1
sections use `car_light_glass` or `car_light_pod`, neither of which has
that pass. Testing opacity alone would admit opaque lamp pods. These are
installed-material counts, not a live draw count across all cars.
In particular, matching doors by *material name* across levels would
drop sections added at the lower level; an authored component selects
the whole joint, subject to each section's pass eligibility.
All 72 qualifying LOD1 joints have an LOD0 counterpart with an identical
16-float bind transform. Two components have eligible sections only at
LOD0 and three have none in either high-bank level. The observations
support attaching a shadow-only level to the colour joint, but do not
establish a native missing-level fallback.

### Six matched views of build 10 (14 December)

The same six Donington views were checked at tick 150, 640×360,
Enhanced + Type2, in builds 05, 07, 08 and 10. The final images **do
not establish that both bright strips are gone**. The old masks and
the bright areas visible in the new pictures cover different pixels.

| Lacetti screen region | 05 | 08 | 10 |
|---|---:|---:|---:|
| Wide right, old upper strip (392 pixels): median Y′ | 22.28 | 34.14 | 16.00 |
| Wide right, adjacent lower band: pixels with Y′ ≥ 150 | 0/829 | 532/829 | 540/829 |
| Wide left, old opening: pixels with Y′ ≥ 150 | 163/281 | 171/281 | 0/281 |
| Wide left, lower edge beyond HUD: pixels with Y′ ≥ 150 | 0/864 | 864/864 | 864/864 |

These are final RGB8 measurements. The two additional areas were
selected after looking at the captures. They are diagnostic only. The
lower band follows the visible diagonal below the old right-side strip;
the left sample is the last 36 columns and last 24 rows. Neither
intersects its corresponding old mask. The images alone cannot tell
whether these surfaces are sunlit or incorrectly exposed. In particular,
the darkness of 05 is not an acceptance criterion: its panes block light.

Facing forward, both gloves, wheel rim and hub, and all four dashboard
samples have the same 7×7 median Y′ as 08. Against 05 with just the
pane shadows removed, the left glove measures 69.42 versus 72.55,
dashboard centre 37.70 versus 37.70, and wheel rim 143.50 versus
107.79. Of the 1,268 previously identified obstructed sites, 847 are
more than eight levels darker than the glass-only control. These are
matched screen coordinates, not a new depth or exposure measurement.

The Supra comparison improves from 9.005 to 0.002 RGB8 MAE against
the cabin-removal control. On the Charger, none of 10,251 potential
roof openings becomes bright, but the overlap error rises from 78.493
to 79.370. The increase comes from outside the opening mask. The
external camera matches 07 and 08 exactly. The zero-difference check
against 05 and the combined vehicle comparison both fail; build 10
is not visually qualified.

#### What the side highlights actually show

The matched GPU frames narrow the cause. The right diagonal is on the
roll cage, not the previously measured trim. All five sampled writers
resolve to `int_rollcage/#bare metal` (triangles 221–223). The lower
left edge resolves to `int_door_fl/#Shiny Painted Metal` (triangles
3–4), alongside the old opening witness on triangle 2. In each view the
five samples' fragment depths equal the corresponding Day depth.

| Region | Centre rays through glass only | Median RGB10 before Type2, 05 → 10 | Median final Y′, 05 → 10 |
|---|---:|---|---:|
| Right diagonal, bright subset | 540/540, windscreen | 67/73/100.5 → 604/533/390.5 | 25.11 → 246.49 |
| Left edge beyond HUD | 864/864, left front pane | 166/206/280 → 732/695/600 | 57.45 → 241.77 |

These are paired sites. The projected centre rays use the bound camera
and light matrices, the submitted opaque exterior, and the window
geometry in its intact bind pose. Neither region changes receiver depth
or opaque ownership. Median Day visibility goes from zero to one in
both. On the right all eight exterior depth samples are open at every
site. On the left 488 sites are fully open and 376 are partially shadowed;
none is fully blocked. No RGB10 channel hits its ceiling at any of the
1,404 sites. After postprocessing, 287 right sites reach 255 in at least
one channel; none reaches it in all three. No left site reaches 255.
The measurements support direct illumination through windows. A mask
that darkens the diagonal would confuse it with the original strip.
The amount of light and its transmission through the panes still need
an independent reference.

**Archived forward view.** The original Donington GP Lacetti cockpit
JPEG in `route-lighting-original04` shows a bright strip on top of
the left door. The accompanying 43 CM02 samples all record 48° for
the head camera. The two test runs log a +10° offset. Using the
1280 × 1024 client within the 1282 × 1056 JPEG, scale distances from
the image centre by `(360/1024) × tan(24°) / tan(29°) = 0.28238`
to compare with the 640 × 360 tests. No image or brightness fit.

Of the earlier 739 forward strip sites, 483 fall in that common
field. At Y′ ≥ 150, the archive has 482 bright sites, build 05 has
none and 10 has 436. Median Y′ is 251.77, 41.29 and 247.24 respectively.
Keeping the entire geometric strip without the earlier brightness
selection gives 486, 0 and 436 bright sites out of 526. For the 447
sites inside the archive at every integer offset within ±3 test
pixels on each axis, the archive count ranges from 281 to 447.

The original shows position 12/12, the test starts at grid slot 1,
and their recorded starting eyes are 88.33 m apart. The camera log
is not synchronized to the JPEG. This supports a bright forward sill
over the glass-shadowed alternative. It does not measure transmission,
establish a radiometric match or cover either turned-head view.

**Are the two new bright strips reachable at stock head angles?**
Yes. The side diagnostics use ±90° with a 58° vertical field, but
the strips are towards the forward edges of those frames. The
installed Lacetti head camera specifies ±40°, 48° vertical and
−7.3736° tilt. Transforming the two measured view matrices through
the common forward view recovers the 90° turns to within 0.00000038
per matrix component. At a fixed eye, all 864 left and 540 right
receiver centres project inside a 1280 × 1024 image at both 39° and
40° towards their side. None project inside the forward image.

At the archived grid start (11 opponents, position 12, tick 150),
the two builds have the same logged pose, mirror settings and
normal warmup phase boundaries for each turn. The following samples
use those predetermined rays, with no colour-based realignment.

| 40° view | Median Y′ 05 → 10 | Y′ ≥ 150 in 05 → 10 | Sites brighter by >8 at every tested offset, minimum count |
|---|---:|---:|---:|
| Left door top | 58.31 → 234.53 | 0 → 864 / 864 | 864 / 864 |
| Right windscreen pillar | 25.00 → 214.45 | 0 → 482 / 540 | 532 / 540 |

The last column is the minimum over 49 common integer shifts up
to ±3 pixels, not an intersection of site identities. The narrow
right strip is sensitive to wider shifts: at ±11 pixels its bright
count ranges from 5 to 522. These are port captures at the stock
angle, not native side images or an exact match of input smoothing.

**Forward control at grid position 12.** Both builds also ran at
1280 × 1024 with 11 opponents, the original 48° setting and no throttle
through tick 150. Their logged camera, pose and speed agree. The
starting eye is 5.73 mm from the archived head sample. At tick 150 the
car is 9.88 mm from the median recorded position, almost entirely in Y;
the largest basis component difference is 0.00166. The JPEG and camera
records are still unsynchronized. Opponents and HUD differ.

| Forward screen measurement | Archive | 05 | 10 |
|---|---:|---:|---:|
| Bright sill sites / 483 | 482 | 0 | 455 |
| Bright sites without prior brightness selection / 526 | 486 | 0 | 458 |
| Sill median Y′ | 251.77 | 40.22 | 246.47 |
| Left / right glove median Y′ | 109.60 / 88.00 | 24.58 / 21.72 | 75.68 / 53.22 |
| Rim / hub median Y′ | 180.54 / 66.91 | 21.21 / 12.14 | 150.04 / 35.49 |
| Left / centre dashboard median Y′ | 89.39 / 69.41 | 12.07 / 11.00 | 52.12 / 37.41 |

The hand, wheel and dashboard samples are the same 7 × 7 selections
projected to integer client coordinates. Two further dashboard patches
fall outside the common view. To test alignment sensitivity, shift
only the JPEG by every integer offset within ±3 client pixels on both
axes, keeping sites valid at every offset. Build 10 has lower mean
absolute Y′ error than 05 in all eight selections at all 49 offsets.
The 471 stable sill sites have 426–471 bright samples in the archive,
zero in 05 and 444 in 10. With a wider ±11 client pixel sweep the rim
improves at only 409 of 529 offsets. Both gloves, the hub and centre
dashboard stay darker than the archive at all 529. Neither sweep
estimates a camera offset or a correction to scene lighting.

The nominal JPEG-minus-10 median Y′ gaps are similar on the left
glove, right glove, hub and centre dashboard (33.9, 34.8, 31.4 and
32.0 codes). Their colours differ in another way. At the same sites
the median of **B minus G per pixel** on the two gloves is +12 and
+16 in 10, versus −9 to −2 and −9 to +1 across the 529 JPEG offsets.
Subtracting the hub's B−G at the same offset still leaves differences
of −18 to −11 and −22 to −12 (JPEG minus 10). A common additive RGB
offset in display codes cancels in this comparison. It cannot explain
the glove-to-hub contrast. This does not distinguish the original
materials, light, tone curve or JPEG processing.

The matching 10 render reproduces the grid-12 PNG exactly. At all 294
registered sites, the linear RGB stored immediately after the body
or cockpit draw still matches the input to Type2. The later sky event
in the six centre histories leaves the colour alone. The driver body
draw has 5,214 indices and uses suit colours (201,0,44), (0,0,0),
(0,0,0), the published `lac_00` [Nevada suit](COCKPIT.md#suit-tint).
These are port observations. The archived JPEG has no uniform capture.

Median B−G in equivalent 8-bit display units, converting the two FP16
buffers to sRGB before the subtraction:

| Selection | Scene | Encoded RGB10 | Swig | Merge | PNG |
|---|---:|---:|---:|---:|---:|
| Left glove | +13.96 | +13.96 | +19.69 | +12.00 | +12 |
| Right glove | +17.65 | +17.70 | +24.43 | +15.99 | +16 |
| Wheel hub | −5.78 | −5.73 | −5.73 | −5.00 | −5 |
| Centre dashboard | −9.23 | −9.22 | −9.22 | −7.00 | −7 |

Encoding the measured linear RGB reproduces **882/882** RGB10
channels. All 98 glove sites have B greater than G through all five
stages. Swig increases the contrast and the merge reduces it; the
sign is present before either stage. Subtracting separate channel
medians instead would give +13/+15.

The recorded body draw separates suit tint from shadowing. Returning
the world visibility, shell visibility and their minimum gives **1/1/1
at all 98 glove sites**. Fog is zero. Median red mask weights are
0.9683 and 0.9609. Substituting the untinted diffuse at the multiply
changes the sign of B−G at every site: −40.02 / −38.44 before Type2.
Omitting only direct diffuse gives +0.34 / +4.39; omitting only the
highlight gives +17.87 / +17.70. Recombining the measured FP16
operands recovers the clamped shader codes within 0.224 of one
8-bit unit. No driver intervention changes the linear stores at the
196 wheel and dashboard samples. The archived reference also names
Nevada Autosport, so the untinted body is only a diagnostic control.

The same replay also tests the final image. In each row the single
material is either left alone, given world visibility alone, forced
to visibility one or forced to visibility zero. The last case retains
the shader's ambient, backlight and residual shadow response.

| Selection, 49 sites each | Linear / final sites changed by removing shell | Δ median final Y′, no shell | Δ Y′, visibility one | Δ Y′, visibility zero |
|---|---:|---:|---:|---:|
| Left glove | 0 / 0 | 0 | 0 | −48.90 |
| Right glove | 0 / 0 | 0 | 0 | −31.07 |
| Wheel rim | 5 / 13 | +2.29 | +11.35 | −124.20 |
| Wheel hub | 0 / 0 | 0 | 0 | −23.34 |
| Left dashboard | 3 / 6 | 0 | +2.21 | −40.05 |
| Centre dashboard | 0 / 0 | 0 | 0 | −26.41 |

Both visibility inputs already equal one on **196/196** glove, hub
and centre dashboard sites. Forcing full visibility changes neither
linear nor final RGB there. Forcing shadow changes all 196. Hence
opening more of the shell cannot close the four measured brightness
gaps in this pose. Bypassing the suit tint raises median final Y′ by
174.28 and 172.47, far beyond the JPEG gaps, and reverses final B−G
to −43 and −44. These interventions use the saved frame's incoming
history, not a new adaptation run.

A separate compression control places the port's exact 1280 × 1024
client at (1,31) in a 1282 × 1056 canvas and reuses the archived
JPEG's quantization tables and 4:2:0 sampling. All selections are
more than 32 pixels inside the client. This round trip changes median
Y′ by +1.50, −0.41, +0.79 and +0.50 on the gloves, hub and centre
dashboard. Their nominal gaps remain 32.42, 35.19, 30.63 and 31.50
respectively, positive at all 529 offsets. The glove-minus-hub B−G
gaps remain −18 to −11 and −21 to −11. This tests one JPEG encode
of the port image, not the unknown uncompressed native frame.

**A control outside the cockpit materials.** The brightness difference
is also visible on the original game's stationary speed and gear
digits. Use the same 1280 × 1024 client coordinates in three
original BMW/Jarama window PNGs and a Supra/Jarama replay at Present
58501878. Within the `000` and `1` glyphs, retain pixels with every
channel in 190–196, channel spread at most three per image and
per-channel range at most four across the four PNGs. The archived
JPEGs play no part in selecting the 582 speed and 175 gear samples.

| Original game image | Median speed Y′ | Median gear Y′ |
|---|---:|---:|
| Three window PNGs and one replay PNG | 192–193 | 192 |
| Same four after JPEG round trip | 192–193.1 | 192 |
| Archive, BMW/Jarama start and settled | 207.9–209.1 | 207–207.9 |
| Archive, Lacetti/Donington, four exterior views | 215.1–221.6 | 217.1–220.1 |
| Archive, Lacetti/Donington, cockpit | 222 | 223 |

Every selected Donington pixel in every view exceeds the brightest
of the four re-encoded controls at that pixel by more than eight Y′
codes. In the archived forward image even the central road crop
([490,890) × [406,504)) has median Y′ 117.60 versus 86.18 in 10.
The images have different traffic, and the HUD can blend with its
background. These comparisons neither determine the capture transfer
nor justify subtracting a constant. They show why treating the whole
gap as missing light on the driver or dashboard is unsafe. The next
reference should record the original's client pixels losslessly along
with its stationary HUD and both held looks.

**What is under the digits?** The second Supra/Jarama replay has
159 RGB stores from the merge through Present, counting the depth
clear and the last read at presentation. The last RGB image agrees
with the earlier replay at every pixel. Draw 58500713 changes all
582 speed and 175 gear samples; 58501043 changes all speed samples
again. Median speed Y′ goes from 13.14 at merge to 7.21 and then
4.00. The gear background goes from 10.00 to 3.00. The last RGB
changes are in draws 58501100, 58501192 and 58501598 (208, 199 and
175 speed samples) and 58500972 (all 175 gear samples). Each sets
pixel constant 2.x to 0.75. RGB blend factors at 58499122–23 are
source alpha and one minus source alpha; 58500603 enables blending
after merge. The constant alone does not give the effective per-pixel
opacity: white at 0.75 over the measured backdrop predicts only
412/582 speed and 172/175 gear samples within one code in every
channel.

**Testing the background hypothesis.** In a second headless replay,
skip **only** the blend-enable call 58500603. The full merge hash
differs between replays. The pre-registered crop `[990,1190) ×
[760,965)` is byte-identical in RGB both at merge and after the
depth clear. Restrict the comparison to that crop. Calls 260, 265
and 58500545 identify a 1280 × 1024 A8R8G8B8 two-sample backbuffer.
An unblended resolved pixel need not be the source at both samples:
applying the same source-over calculation wherever **either**
replay changes misses 105 speed and eight gear updates by more
than two codes in the surrounding JPEG blocks. That model failed.

At the 582 + 175 fixed core sites, account for **every RGB change
of the blended replay**. The first draw puts black with alpha 110
on the speed sites and black with alpha 175 on the gear sites.
The speed sites receive one more black layer at alpha 115. The
final digit sources are white, alpha 188–191 for speed and
189–191 for gear. With these measured layers,
`(src × alpha + dst × (255 − alpha)) / 255` predicts all 2,096
RGB-changing updates within half a code per channel. Allowing any
RGB8 backdrop and two codes per layer gives an upper limit of 213
for either set **under that layer model**. All four PNGs fall
inside the predicted ranges. A draw with unchanged resolved RGB
is not proof of no write.

Compare to JPEG **luma** (0.299, 0.587, 0.114), distinct from the
Y′ tables above. Decode the stored quantized coefficients of all
51 speed and eight gear blocks, including the window border offset.
For a mask of weights summing to one, bound the error in its mean
by `sum(abs(DCT(mask)) × (Q/2 + 1)) + 2`, with the orthonormal DCT
applied per block, luminance quantization table Q and additional
rounding allowance. This assumes ordinary JPEG quantization and
unchanged HUD geometry, opacity and display path. It does not
reconstruct the missing raw frame.

For the archived cockpit, equal weights give mean luma 222.05 and
222.26. After the error allowance, gear still exceeds the model's
mean ceiling by 2.76 codes; speed does not. A sensitivity check
keeps every core site but gives more weight to sites surrounded by
other core sites (squared coverage of a separable `[1,2,1]` tent,
clamped within each block). Gear exceeds even 213 by 4.50. There
are 23 speed sites and zero gear sites where a change of unblended
RGBA without a corresponding RGB change would have missed the
normal store by more than two codes. Letting all 23 reach 255
raises the weighted speed ceiling to 214.49, above its JPEG lower
estimate of 213.47. The gear result survives; the speed result
does not. At every gear site the other three observed source
changes (58500926, 58500948 and 58500994) have alpha zero, with
no blended RGB change. Neither archived BMW image exceeds the
ceiling in this check. Different HUD or capture conditions remain
plausible; this is not an exposure
correction for a material.

**What a common display adjustment can explain.** Take the 13th,
25th and 37th sorted values out of the same 49 samples per channel
in each of the four patches above. A nondecreasing function maps
each sorted value to the corresponding sorted value, including ties.
If two ordered inputs would have to produce outputs in reverse order
with gap *g*, one of them must miss by at least *g*/2. For a common
additive offset the analogous bound is half the range of required
changes. This gives bounds without choosing a curve or a registration:

| Applied to the re-encoded port RGB8 | Nominal lower bound on worst error | Smallest bound over all 529 offsets |
|---|---:|---:|
| One monotone function shared by R, G and B | 9 | 6 |
| Three independent monotone functions | 4.5 | 2 |
| Three independent additive offsets | 18.5 | 12 |

Using **only medians** does not exclude three independent curves:
135 offsets have a zero bound. No single within-channel pair of the
quartiles is reversed at every offset. These are constraints on a
pointwise transform *after* encoding; they do not model a spatial
effect, a colour matrix, a different pose or an earlier exposure.

**Does changing only the Swig multiplier lift the dark patches?**
In the 1280×1024 grid-12 capture the multiplier is 1.9619140625.
The actual Swig uniform agrees with Donington's interior settings:
threshold 0.2312, scale 1.3007283, enabled. Above unity, the multiplier
acts only on colour above the threshold, measured by the brightest
channel of the filtered input. With unit gain the largest RGB10 codes
are 119–157 on the hub and 129–202 on the centre dash. Even allowing
one code of rounding, all 98 maxima are below the threshold.

| Median Y′ after the complete chain | Left glove | Right glove | Hub | Centre dash |
|---|---:|---:|---:|---:|
| Captured 10 | 75.68 | 53.22 | 35.49 | 37.41 |
| Unit gain | 55.25 | 41.20 | 35.49 | 37.41 |
| Gain 4 in the enabled ramp | 95.31 | 71.86 | 35.49 | 37.41 |
| Zero threshold, unit scale | 80.37 | 57.84 | 39.20 | 41.84 |
| Threshold disabled | 89.79 | 70.93 | 62.77 | 66.18 |

Both gain endpoints leave **every** hub and centre-dash sample
unchanged in Swig, merge and final. Disabling the threshold lifts
both, but the glove B−G medians increase from +12/+16 to +17/+21
and the rim becomes brighter than the JPEG at every tested offset.
These are diagnostic interventions with pre-Type2, meter, adaptation
and bloom held fixed. Neither endpoint identifies native settings.

In the two native Jarama cockpit frames, the bound Swig shader
matches the installed program. Its c5–c7 registers are (0,1,1):
an **enabled** ramp with zero threshold, as in Jarama's interior
effect. That is distinct from disabling the ramp. No corresponding
Donington register capture accompanies the JPEG.

**Independent material evidence.** The stored moving Lacetti trace
binds `character.cg.fp_new_body` at draws 50462443, 50471002 and
50479555 (722 vertices, 912 triangles). The shader bytes match the
installed program and the [Jarama head-cam reference](../log/F1182.md).
The creation number is **702** in this trace, not Jarama's 710.
The three fresh suit registers on each draw round to (201,0,44),
(0,0,0), (0,0,0), matching build 10's head-cam draw. The Jarama
draws instead give (237,28,36), (252,252,252), (10,10,10).
This establishes an original Lacetti use of the tint, not the LOD,
registers or lighting in the Donington JPEG.

The same three draws use the same four managed D3D9 textures. For
each level the trace records a full rectangular lock, a copy to that
exact pointer with the expected compressed pitch and size, and a
successful unlock. Each resource was created once and bound 4,129
times up to the retained Present. There is no intervening texture
update, second lock of a level or release in that call stream.

| Map | Original creation | Base | Identical levels at port draw 7136 |
|---|---:|---|---:|
| Diffuse | 2804 | 1024² BC1 | 9/9 |
| Normal | 2778 | 512² BC3 | 8/8 |
| Specular | 2755 | 256² BC1 | 7/7 |
| Tint mask | 2859 | 1024² BC1 | 9/9 |

This compares the compressed bytes read back from the port draw
against all 33 native uploads. The native chains end at 4². The
port also has 2² and 1². Replaying the same fragment shader with
`OpImageQueryLod` on the original sampled images and UVs gives
**level zero in all 392 queries** (two 49-site patches, four maps).
The largest unclamped result is −0.9141. Thus the extra levels are
irrelevant to these samples. U/V wrap, linear magnification,
minification and mip filtering, and zero bias agree with the
observed sampler writes before the three draws. The longer trace
from device creation through draw 50479555 confirms the twelve
sampler snapshots. On each of the four resources the only `SetLOD`
sets zero and returns zero. There is no `GetSurfaceLevel` on those
textures, no `Reset` or state block, and no `SRGBTEXTURE` setter
on the four samplers, leaving the D3D9 default disabled. Matching texture
bytes and filtering does not establish matching UVs, vertex poses
or interpolated normals between the two cameras.

For each native Jarama draw, reconstructing the packed sun, back,
ambient, linked specular, direction, shadow strength and fixed AO
from the track file reproduces all 17 relevant scalars within
0.00000034. For Donington the analogous comparison against the port's
actual input texture is within 0.00000019. This second check is
against the port, not a native Donington register dump.

The three direct and three fill components provide six intervals for
the same normal–sun dot product. Assuming nearest FP16 rounding
makes them inconsistent at 91/98 glove sites. With positive values
rounded down they intersect at all 98 sites (left 0.671–0.794,
right 0.691–0.875); the three glint components also admit one
highlight factor at every site. This is a consistency check on
these readbacks, not a general GPU rounding rule. Within those
intervals, replacing only the three packed light families with raw
XML colours, retaining the sampled tint, glint and visibility,
changes the computed pre-tone RGB by less than 0.34, 0.05 and
0.001 code respectively on a 0–255 scale.

The seventh named Donington/Lacetti image in the retained reference
inventory, `route-lighting-original01/donington-gp-lacetti-telemetry.jpg`,
shows the rear wing, boot and both rear lamps from the chase camera,
just like the catalogued `start` shot. Of the seven named images, only
the forward cockpit view shows the cabin from the driver's seat. Neither
turned-head test has a matching reference in this set.

A separate search of the retired graphics worktrees found 3,909 media
paths containing `donington`, `cockpit` or `lacetti`. The nearby capture
commands name `grid-app` for 3,720 and specify the port's render or
capture options for another 90. Of the 99 remaining files, the 47
Jarama images are a different scene. The other stills and the sampled
comparison clips did not establish a native Donington side view.
In particular, `donington-left` and `donington-right` occur in paired
rendering tests. These labels alone do not identify a driver's head
turn in the original game. This search does not cover unnamed material.

**Which term changes those pixels?** Removing only direct diffuse in
the captured build 10 shader changes all 1,404 RGB10 pixels. Removing
only the sun glint changes none. Removing the environment reflection
reduces the median per-pixel channels by 3/3/3 on the right and
50/83/109 on the left. It cannot explain the increase. Every intervention
restored the original pre-Type2 target byte for byte.

The five right witnesses describe the main part of the stripe, not
every pixel. A first reconstruction using one material per region and
depth-derived filter coordinates failed at **four** sites:

* At `(13,194)` and `(12,195)` the writer is `int_main`, painted
  triangle 691, rather than the roll cage. It uses occlusion scale
  1.0 instead of 0.76. The material lookup uses the first matching
  case-insensitive prefix: `Bare Metal` applies to `bare metal`.
* At `(630,336)` and `(637,340)` the writer is door triangle 4.
  Reprojecting Day depth places tap 6 just 0.0030 and 0.0048 texel
  above an integer in V. The fragment sampled the adjacent row
  (1258 and 1255), giving two blocked taps instead of three. The
  decoded fragment result is authoritative for colour. No change to
  the kernel or bias is justified by this reconstruction difference.

For all **11,232** taps, the recorded depth comparison agrees with the
stored exterior map at the recorded fragment address. Of 104 differences
between predicted and measured addresses, only those two change the
blocked count. The left histogram for 0–4 blocked taps is therefore
488/213/117/45/1. All right samples are open. At the sampled writers
the four maps (44 mip levels), sampler, 12 surface parameters and
lighting agree with the decoded inputs. Combining sampled diffuse,
sun cosine, occlusion and visibility predicts median direct RGB10
538.3/461.1/290.6 on the right and 572.1/493.2/327.6 on the left.
Worst channel error against GPU subtraction is 2.03 RGB10. Build
05 retains some filtered Day light at 5 right and 213 left sites;
including that light predicts the difference between 05 and the
no-direct replay within 1.01 RGB10. This accounts for both side views
without treating the dark glass-shadow control as a brightness target.

As an independent material check, each of the two native Supra frames
at Jarama has 29 normal-mapped cockpit draws. Their colour and scalar
constants, cube use and triangle counts match the authored multiset:
seven matt, six painted, five bare metal, four chrome, four shiny
plastic and three leather. This does not distinguish equal-count
sections within one material. In the Donington capture, all 21 visible
Supra submissions across three views match indexed source positions
and their 12 material floats. The Lacetti's two principal writers use
the same five tuned scalars as the corresponding native Supra materials,
but their environment colours differ. This checks material selection
across cars, not equal illumination across tracks.

#### Stationary Lacetti: original window and both side views

On 16 December, a new original-game run supplied the two held looks
missing from the archive. The reviewed menu showed Touring Cars,
Chevrolet Lacetti, Nevada Autosport, Donington Park Grand Prix and
**random** grid position. The race HUD showed 12/12, 000 mph and
first gear. No throttle was applied. PID 36480 supplied seven lossless
1280 × 1024 client captures: forward, two during the left hold, forward,
two during the right hold and forward again. Both keys were released.
All four side captures started 1.043–1.641 s after the start markers
and ended at least 264 ms before the release logs. Two independent
checks verified the session, capture hashes, order and restored profile.

The comparison uses the [existing grid-12 port captures](#what-the-side-highlights-actually-show),
including ±40° for the sides. The engine runs were separate. The native
camera transform and starting slot were not recorded numerically. The
opponents have moved in the original; HUD, mirrors and surroundings
differ. No JPEG, fitted exposure, selected offset or best frame was
used. Each row gives median Y′ at the previously registered pixels.

| Region | Samples per frame | Original window, in time order | 05 | 10 | Lower RGB error with 10, ±11 px |
|---|---:|---|---:|---:|---:|
| Left glove | 49 | 78.3 / 78.4 / 78.7 | 24.6 | 75.7 | 1,587/1,587 |
| Right glove | 49 | 50.8 / 50.8 / 51.0 | 21.7 | 53.2 | 1,529/1,587 |
| Wheel rim | 49 | 117.2 / 131.9 / 156.2 | 21.2 | 150.0 | 742/1,587 |
| Hub | 49 | 35.3 / 35.3 / 35.3 | 12.1 | 35.5 | 1,587/1,587 |
| Left dashboard | 49 | 53.0 / 53.3 / 53.0 | 12.1 | 52.1 | 1,543/1,587 |
| Centre dashboard | 49 | 37.4 / 37.4 / 37.4 | 11.0 | 37.4 | 1,587/1,587 |
| Left sill | 864 | 228.4 / 228.3 | 58.3 | 234.5 | 1,058/1,058 |
| Right pillar | 540 | 225.2 / 225.3 | 25.0 | 214.5 | 865/1,058 |

Across each original frame and every integer offset within ±3 px,
10 has lower mean absolute RGB error than 05 in **1,078/1,078**
region/frame/offset comparisons. At ±11 px this falls to **10,498/11,638**.
The rim is particularly sensitive to alignment. In both original side
pairs, **864/864** left and **498/540** right samples reach Y′ ≥ 150.
The corresponding counts in 10 are 864 and 482, in 05 both zero.
This supports the bright strips seen through the glazing. It does not
support treating the glass-shadowed frame as a lighting target.

The older JPEG's large positive glove, hub and dashboard offsets do
not reproduce in this original window. Nor does its glove colour
ordering: in the first forward PNG the median RGB is (198,44,56) and
(145,24,39), against (196,42,55) and (154,25,40) in 10. As a separate
control, for **each** of the seven native PNGs re-encoded with the
archived JPEG tables, the archived image is more than eight luma codes
brighter at all 582 speed and 175 gear core samples. The difference
between capture paths remains unexplained. No global gain or suit
correction follows from these images.

These are checks of eight regions, not a pass for all cockpit materials.
In particular the instrument face behind the steering wheel is a
separate receiver from the wheel and dashboard. The whole-frame
camera test and the strict variant test retain their original criteria.

**Instrument face.** Four 9 × 9 patches on the instrument panel
give the following medians. These are additional diagnostics; they
do not enter the eight-region score.

| Centre | Original, three forward views | 05 | 10 | 10 without the interior shell lookup |
|---|---|---:|---:|---:|
| (650,720) | 56.7 / 56.7 / 56.7 | 181.1 | 159.2 | 159.2 |
| (608,742) | 96.1 / 96.1 / 96.3 | 171.3 | 205.2 | 205.2 |
| (703,737) | 57.7 / 57.7 / 57.7 | 181.3 | 159.3 | 159.3 |
| (664,758) | 86.3 / 87.0 / 86.4 | 113.5 | 210.3 | 210.3 |

At all four centres, event 7125 in the 1280 × 1024 port capture
stores the final scene RGB. The later sky event 8157 leaves it
unchanged. All 31 indexed triangles in 7125 agree with the half4
`int_digi_tach` stream (primitives 11, 11, 5 and 1 at the four
centres). This is a standard opaque PBR draw. None of the four
patches changes when the interior surface program ignores the
shell. That intervention does not disable PBR shadows. The separate
LCD speed draw was not identified at any of the four centres.

Of 44 interior files, 23 have this display material: 19 tachometers
and four boost gauges. Each has two colour maps, two emissive maps,
a single-channel threshold mask and a specular map. Colour and mask
sizes agree; the tachometer emissive maps are half the width and
height. All 23 save zero emission scale; 22 list the shader in the
backlight group. Only the four boost gauges have nonzero environment
colour and maximum reflection strength. The Lacetti discrepancy
therefore calls for checking the light applied to the display itself,
not adjusting the exposure or the windshield.

The forward Supra LOD1 frame provides a second material check. The
same six indices and positions identify the boost display in the
coverage pass (3366) and a single scene-colour draw (7805). The
fragment program of 7805 matches Lacetti 7125 byte for byte in build
10. This confirms the shared PBR path, not an identical brightness
error: there is no corresponding original Supra luminance sample.

#### Display material and the direct-light discrepancy

The first combined test (batch04, F1491 base) used the interior
sun response on the instrument face. The stationary Donington
comparison used the same three native forward PNGs and two holds
on each side as above. No brightness adjustment or best-offset
selection was used.

| Region | Native median Y′ | 10 | Batch04 |
|---|---:|---:|---:|
| Left glove | 78.3–78.7 | 75.7 | 79.7 |
| Right glove | 50.8–51.0 | 53.2 | 55.8 |
| Steering hub | 35.3 | 35.5 | 35.5 |
| Dash centre | 37.4 | 37.4 | 37.0 |
| Left strip | 228.3–228.4 | 234.5 | 225.0 |
| Right strip | 225.2–225.3 | 214.5 | 229.9 |
| Display upper | 56.7 | 159.2 | 49.6 |
| Display lower | 96.1–96.3 | 205.2 | 251.8 |
| Display right | 57.7 | 159.3 | 50.4 |
| Display lettering | 86.3–87.0 | 210.3 | 193.5 |

Both strips moved closer in mean RGB error at zero offset. On
the right 500/540 samples were bright (native 498, build 10 482);
on the left all three had 864/864. Across the original eight
regions batch04 was closer than 05 in 1,078/1,078 comparisons at
±3 px and 10,462/11,638 at ±11 px. Against 10 at ±3 px it improved
439, tied 29 and worsened 610. The four display windows are
separate: 441/588 improved against 10 but all 147 lower-window
comparisons worsened.

The captured batch04 frame matched the live PNG exactly at transfer
12565. One indexed draw, 7531, used the display material on the
same 93 indices. It wrote all four centres, with the later sky
pass retaining the values. The mask was R8, 512 × 256, ten levels;
the emission maps were 256 × 128, nine levels. The threshold was
0.81530637, emission scale zero and environment colour zero.

The display's direct-light factor is
`0.3 × (1 + shadow_strength × (visibility − 1))`. The factor applies
to the sun alone, before adding backlight and ambient. The strength
comes from the [sun constant](SOURCE_SKY_LIGHTING.md), not from the
interior ambient floor. On Donington the saved strength is 0.775,
so the two endpoints are 0.0675 and 0.3. The first combined build
used 0 and 1. The correction carries static or timeline strength in
the unused W channel of the shared sun uniform.

On the same captured frame, replacing just the display sun factor
gave the following median Y′ values. Each replay returned to the
original linear scene and final transfer byte for byte before the
next test. The history entering this frame was held fixed.

| Window | Sun off | 0.3 × visibility | 0.3 with track contrast |
|---|---:|---:|---:|
| Upper | 49.6 | 49.6 | 57.6 |
| Lower | 55.7 | 100.9 | 100.9 |
| Right | 50.4 | 50.4 | 57.7 |
| Lettering | 52.7 | 91.5 | 92.3 |

Both Day and shell visibility were zero throughout the upper and
right windows. The lower window had full shell visibility and Day
visibility of at least 0.96875. This separates the overbright sun
term below from the missing shadow contrast above. Mean absolute
RGB8 error across the four windows and three native frames fell
from 60.005 to 3.078. The correction improved 588/588 comparisons
at ±3 px and 6,335/6,348 at ±11 px. The 13 worse comparisons were
all on the lettering.

Batch07 then rendered all three views again with normal warmup,
history and live inputs. The front render reached its four warmup
phases at frames 1/19/38/53, as in batch04. Against the three
native frames the four display regions improved in all 12
zero-offset comparisons. Mean RGB8 error fell from 60.005 to
1.682. Median Y′ was 57.425 upper, 96.264 lower, 57.710 right and
90.911 on the lettering. Again, 588/588 comparisons improved at
±3 px and 6,335/6,348 at ±11 px, with the 13 exceptions confined
to the lettering. Both side images and all eight other measured
regions match batch04 exactly. With the new folded edges, batch08
reproduced all three batch07 PNGs byte for byte, including the
forward view of the hands, wheel and dashboard. The start pose,
warmup phases and all 12 sets of measurements also match. These
are Lacetti controls; the Charger door needs its own depth check.
The live forward image differs from
the single-frame intervention at 6,482 pixels; the latter does not
reproduce the complete render.

**Separate speed digits.** The above samples do not test how dark
the three zeros are. In the fixed 51×19 window starting at (641,733)
the difference between median and fifth-percentile Y′ is 30.37–30.43
in the three client PNGs and 15.50 in batch07. The native difference
is larger in all 147 comparisons at ±3 px, both for the whole region
and for each 17-column third. This is a contrast measurement, not a
measurement of glyph alpha.

The matching 1280×1024 capture (screenshot transfer 12565) puts the
six-index speed mesh at event 12032, `pbr_alpha_blend_mesh_pipeline`,
over the bar display at 7531. The LCD changes 404 scene pixels in
the inclusive rectangle (643,732)–(687,752). No subsequent scene
draw changes those pixels before Type2 encoding. The 96×32 texture
has three identical glyphs, zero RGB throughout and alpha spanning
0–255. At (645,742), (662,742) and (679,742), fragment alpha is
0.045–0.061 and the source RGB is nonzero. Ordinary source-over
reconstructs those linear results within 0.000018 per channel.
These are faint samples, not the cores of the strokes.

For each 17-column third, take the largest darkening in the LCD draw
and the darkest pixel after it. In these six cores the source alpha
is 0.987–1.000, but the shader contributes 0.0056–0.0244 linear RGB
despite the black texture. The blend again matches the GPU within
0.000013 per channel. Low alpha alone cannot explain the light cores.
The source is the standard lit alpha-blend material; a controlled
comparison is needed before changing the LCD response.

Replacing just the final fragment RGB with zero while retaining its
alpha changes the same 404 scene samples and no others. At transfer,
546 pixels differ, 143 outside the draw's support. Restoring the
shader restores all four stores byte for byte. The original three
front frames have median minus fifth-percentile Y′ of 30.37–30.43,
the live candidate 15.50 and the black diagnostic 25.33. On the
fixed 51×19 crop its RGB8 MAE improves from 7.64 to 6.20. Across all
offsets the diagnostic improves only 30/147 comparisons at ±3 px
and 34/1,587 at ±11 px. These are different views of the same
observation: a darker stroke increases the penalty for displacement.
There is no basis here for globally suppressing reflections or
changing alpha.

The 35 interiors with this material have 65 LCD shader instances
serving 66 readouts. One instance serves two displays. Of 44 with
zero initial emission, 21 have switched backlighting. Of 21 with
initial emission 1, nine switch. Both specular textures occur (41
and 24 instances), as do three environment colour settings. The
presence of a bound map alone does not establish its contribution.

The static LCD fragment program has exactly two texture inputs:
specular and emission. Its highlight uses the reflected view ray,
the specular direction and colour, the saved Phong parameters and
the green specular channel scaled by the maximum Fresnel weight.
It returns the emission texture's alpha independently of the light.
The cube named by some materials is not sampled in this program.
One instance has zero exponent and zero reflection weight; avoid
evaluating a zero base to a zero power. The LCD material uses the
live glyph image in place of the file's placeholder, including
across backlight switches.

**Batch12, native-scale comparison.** At the same grid position,
the speed digits have contrast 25.33, between batch07's 15.50 and
the client's 30.37–30.43. Across the three registered native frames
the fixed-window RGB8 MAE falls from 7.64 to 6.24. All three digits
are individually closer in contrast. Contrast for the combined
region is also closer in all 147 and 1,587 offset comparisons.
The offset **pixel errors** give a different result: only 30/147
and 33/1,587 improve. These tests do not establish pixel alignment
or an exact match to the original. The live comparison also spans
an upstream lighting change; it is not a shader-only intervention.

The indexed speed draw in the new frame still covers 404 changed
linear pixels in (643,732)–(687,752). The 96×32 live glyph image
has the same contents as in batch07. All six stroke cores keep
exactly the same alpha (0.986755–1). Their fragment RGB now peaks
below 4×10⁻²⁶ with the daytime emission scale at zero. The same
three edges and six cores reproduce the blend to within 0.000035
linear, and no subsequent draw changes these pixels before Type2.
This tests lighting and coverage separately from digit placement.

The four face medians are 57.425, 97.051, 57.710 and 91.123. The
left and right gloves measure 80.03 and 56.49, the hub 35.49 and
the dashboard centre 36.98. The side controls retain 864/864 and
500/540 bright samples, compared to 864 and 498 in the client.

#### Native windscreen control and Day coordinates

The retained Jarama trace supplies a narrower brightness test. In both
frames the 497-triangle bare-metal draw (`47270412` / `58499408`) is
the Supra roll cage. The painted-metal surface still visible at the end
of these scenes is almost entirely the steering wheel, not the Lacetti
door trim. Use the colour target at the draw and at the end of the scene.
The first Present is black even though its scene is populated.

The mask consumer can be registered independently of the shadow caster
calculation. Native VS creation 335 copies the same clip position to
the rasterizer and TEXCOORD5. PS 336 divides XY by W, remaps by 0.5
and adds 0.4 and 0.5 reciprocal pixels. Both viewports start at zero,
1280×1024. The smooth pass writes surface `0x1402df40`, level zero of
`0xfa95200` (A8R8G8B8). The cage reads it on S5 with linear minification
and magnification, clamp in both axes and no mip filtering. For integer
D3D9 raster centres `(x,y)` the **native texture-index** coordinates,
after subtracting half a texel, are `(x + 0.4, H - y + 0.4)`. Relative
to the flipped row `H - 1 - y` that is **+1.4 in raw texture Y**. Simply
flipping a mask for a spatial comparison does not model this lookup.
The port has a separate, top-down mask producer; applying this offset
to it directly would assume the producers share the same registration.

Reprojection uses the saved model, model-to-clip, normal, tangent,
binormal and UV streams, the four BC1 maps and the uploaded light and
material constants. The samples are RGB8 snapshots. Bound the unknown
environment colour between black and white after applying its colour,
specular and Fresnel multipliers. Report distance outside this interval,
not absolute error against an assumed environment. The two projections
cover 50,290/50,357 and 50,388/50,451 colour changes retained to scene
end. On stable high-signal interiors where the point and linear Day
values differ by more than 0.05 (51 and 55 samples), the mean channel
distance drops from 1.966/1.906 to 0.038/0.058 RGB8 with the linear
lookup. Across the whole projected set, 335/348 sites still exceed
three levels in some channel. This is not exact software rasterization.

For the gain test require a same-triangle 3×3 neighbourhood, base mip,
predicted direct red ≥32 RGB8, glint <0.25, a white 3×3 Day patch and
an entirely white shifted footprint. Intersect the ray toward the sun
with the three interior window meshes using the submitted transforms.
**1,195 and 1,192** such rays cross the windscreen, 64–75 mm from
the cage. Unit direct gain puts every selected pixel within 0.47 RGB8
of the allowed interval in all channels. Multiplying direct diffuse
by 0.75 instead leaves every one more than three levels outside in at
least one channel. These are two nearby views of the same two triangles.
This argues against a global 25% reduction through glass. It is not a
measurement of physical glass transmission, a side-pane control or a
matched Lacetti brightness target.

#### Coverage and radiometry at the roll-cage edges

The colour target is not single-sampled. Creation 1562 specifies
`0xf907e60`, A2B10G10R10, **two samples**, quality zero. The last
colour cull states are CW at 47270041 and 58499126, after the CCW
shadow pass. Test coverage at opposite quarter-pixel offsets but
interpolate at the integer centre; the pixel shader inputs are not
declared centroid. The diagonal `(-¼,-¼),(+¼,+¼)` accounts for
**all 67 and 63** missing centres. The other diagonal misses 8 and 6.
This tests sample placement against the resolved colours, rather than
reading hardware sample locations.

| RGB8 distance over 3 in any channel | First | Second |
|---|---:|---:|
| Shifted linear Day, centre hits only | 335 / 50,290 | 348 / 50,388 |
| Two-sample resolve, same centre-hit sites | 85 / 50,290 | 90 / 50,388 |
| Two-sample resolve including previously missed sites | 86 / 50,357 | 92 / 50,451 |
| Also account for earlier depth writers | **10 / 50,357** | **8 / 50,451** |

After the depth-only clear, project the 19 unambiguous earlier draws
out of 21 using their uploaded clip matrices. Keep the original index
order: the canonical vertex sort for comparing geometry destroys winding.
Two four-triangle pedal draws are ambiguous and omitted. Where only one
sample changes, estimate the resolve by adding half of that sample's
colour change to the preceding resolved value. Approximate the replaced
sample with the snapshot after its writer or, when there is no intervening
writer, the scene before the interior. This accounts for 83 and 91
partially occluded sites (35 from the main interior in each, 48 and 56
from the steering wheel). None of these sites remains over three levels.
RGB8 snapshots cannot reconstruct exact per-sample RGB10 values.

All 18 residuals have full Day. Eleven include primitive 197, with
estimated fractional LOD near 0.38. Three change triangle ownership
within a 1/512 px perturbation. Using derivatives within a 2×2 pixel
quad reduces the first frame's `(907,514)` error from 6.86 to 0.43,
but does not explain the group around primitive 197. These checks do
not select a different filter per pixel or remove any sites.

For the same 100,808 sites, submit the UV quads to D3D9 HAL on the
RTX 4070, with four BC1 chains and a separate mip ramp. Keep one
sampling mode per run. These are distances to the permitted RGB8
interval, not exact per-sample readbacks:

| Sampling | Outside 3, frames 1 / 2 | Mean distance 1 / 2 | Outside 3 on triangle 197 |
|---|---:|---:|---:|
| CPU | 10 / 8 | 0.16055 / 0.16026 | 6 / 5 |
| HAL, explicit gradients | 12 / 11 | 0.20604 / 0.20564 | 7 / 5 |
| HAL, implicit gradients | 3 / 3 | 0.20373 / 0.20340 | 0 / 0 |

Implicit sampling moves the ramp median on triangle 197 to about
0.64 from 0.34 and removes its large residuals, but raises the mean
over the whole sample. The six remaining outliers are split evenly
between full and partial coverage. The worst, `(952,527)` in frame 1,
is still 15.81 levels outside. Neither mode is a general correction.

#### Screen depth to the raw shadow mask

The two Supra frames have 271 and 302 indexed submissions with the
1280 × 1024 FP16 screen-depth target bound. The recorded clear only
resets Z. Each of the 29 normal-mapped cockpit colour draws per frame
has one match by stream 0 buffer, offset, stride, index buffer and draw
arguments. All 696 printed X, Y and W components of the 58 pairs of
`c4..7` matrices agree. The translation Z components differ by
−0.050019 to −0.0499725 (depth minus colour). This is a clip-matrix
difference, not a distance in metres or evidence of which fragments won.

Wedge draws 47262944 and 58490573 use the same four fullscreen corners
and 1280 × 1024 viewport. With D3D9 integer raster centres, the
interpolated texture coordinates before the half-texel term are
`(x/1280, y/1024)`. The pixel pass adds half of `c21.xy` and uses
point filtering with clamp and no mipmaps. Evaluating the printed
constants in float32 gives offsets of 0.499969–0.500123 texel on X
and 0.4999999–0.5 on Y. Thus **2,621,440/2,621,440** derived addresses
are `(x,y)` including the borders. Either one-row alternative disagrees
on 1,023 of 1,024 rows; a vertical reversal disagrees on all rows.
This tests address selection, not the sampled depth values. The row
shift below enters after the wedge.

#### From the raw shadow mask to the cockpit lookup

Let `W` be the red channel of the captured wedge and `T` its
edge-clamped separable `[1,2,1]/4` filter on both axes. With integer
indices, `Day[x,H−1−y]` equals `T[x,y+1]` within half a code for
**all 2,621,440** native pixels, extending the wedge at the boundary
before filtering. Reversing rows alone misses by over one at
296,235 and 285,574 sites. Together with the measured S5 lookup
`(x+0.4,H−y+0.4)`, this gives `(x+0.4,y−0.4)` relative to `T` for
interior rows. On rows 0 and 1 both vertical taps use `T` row 1
because S5 clamps the stored coordinates first. This comparison starts
at the stored wedge, independently of the address calculation above.

The three retained port views instead use a top-down centred tent.
Changing only the sign of the cockpit lookup's vertical fraction in
GPU replay changes 2,195 / 310 / 220 RGB10 pixels before Type2 and
2,247 / 635 / 258 final pixels (Lacetti right, left, Charger). Day,
identity and restored outputs match their controls. Of the bright
sites, 36 right and zero left change at the final transfer; all 540
and 864 remain bright. Median luma stays 246.49 and 241.77. This
diagnostic does not explain the bands or qualify a change of default.

For comparison with the right-hand Lacetti highlight, separate the 538
bare-metal sites from the two painted sites. All shell taps are open,
but the filtered Day reduces visibility at 32 of the 538. Compare the
geometric means of the positive direct-red factors, so their product
is exactly the geometric mean of the estimated red contribution:

| Factor | Lacetti, Donington | Supra, Jarama, second scene |
|---|---:|---:|
| Red albedo | 0.7670 | 0.4693 |
| Positive normal–light cosine | 0.6467 | 0.3763 |
| Occlusion multiplier | 0.4934 | 0.4011 |
| Sun red | 2.1649 | 2.1818 |
| Visibility | 0.9986 | 1.0000 |
| Direct red, units of 255 | **134.90** | **39.41** |

The factor of 3.42 is predominantly from albedo, incidence and occlusion.
Both cohorts are selected: bright final pixels in one case, strong and
stable direct light in the other. The ratio is not a matched-view error
or an exposure correction. It does not answer the painted side-door
question.

The forward 640×360 RGBA8 mirror target is byte-identical across 05,
07 and 10; six reader bindings were verified on 10. The two gloves
each have 49/49 fully open exterior filter footprints. The rim has
46/49 and the hub 49/49. At the rear witness `(444,49)` all eight
samples are blocked. Of the 1,268 previously measured opaque crossings
more than 1 cm away, 1,036 are fully blocked and none is fully open.

#### What the forward equality test measures

The original procedural test compares **the entire 640×360 final
image** against 05. It requires zero changed pixels in both views.
The mirror texture itself is not the image it compares. The following
partition keeps the original scores and uses only the old 05 GPU
interventions to define the four regions. A response means that
removing the named pane from the shadow pass changed the unexposed
RGB10 word at that pixel. The far-side pane alone changed none.

| 05 response | Pixels | Final pixels changed in 10 vs 05 | Contribution to full-image RGB8 MAE |
|---|---:|---:|---:|
| Windscreen only | 21,120 | 18,091 | 1.51881 |
| Left only | 32,367 | 27,757 | 3.93811 |
| Both separately | 120 | 59 | 0.00462 |
| Neither | 176,793 | 72,690 | 1.87191 |
| Total | 230,400 | 118,597 | 7.33345 |

Restrict the single-pane regions to the corresponding geometric
window intersections, no opaque crossing beyond 1 cm, zero estimated
shell blockers and a Y′ gain above eight on opening the panes in 05.
All 14,025 front and 12,380 side sites also respond in the corresponding
Day red controls. Median Y′ gains over 05 for the opened control
versus 10 are +24.49 versus +24.56 at the front and +27.56 versus
+27.95 at the side. The two regions alone contribute 4.253 RGB8
MAE. This classification measures response to a controlled change in
05, not unique ownership of each final pixel in 10.

**Exposure intervention.** The 05 meter is 42, its adapted multiplier
1.990234375. Removing the glass shadows for one captured frame raises
the meter to 47 but leaves the multiplier at 1.9873046875. In 10 the
meter is also 47 and both previous and current multipliers are
1.7958984375. Replacing just the Y component of the current adaptation
output with 05's multiplier leaves the 10 pre-Type2, meter and bloom
stores byte-identical. An unmodified shader replay reproduced all
seven checked stores; removing each replacement restored the final
image exactly.

Of the original 118,597 differences, **61,011** return to the exact
05 RGB and **110** new differences appear, leaving **57,696**.
Of the 61,011 recoveries, 60,962 already had the same pre-Type2 RGB
as 05. In the pane-responsive regions only 28 recover and four new
differences appear. The multiplier accounts for much of the
surrounding scene change but does not restore the old cabin. This
is a single-frame causal control, not a change to the adaptation
history, an exposure recommendation or a passing camera test.

For the first 128 application frames the two builds start with the
same previous speed and multiplier (0.5, 0.5). The meters settle at
42 and 47 from frame 44. Applying the measured adaptation recurrence
with positive half-float stores rounded down reproduces all 512 speed
and multiplier components. Nearest rounding misses 40 and 28.
The speed becomes and remains zero on frames 74 and 54 respectively:
the targets are 1.999322 and 1.786743, less than 0.01 from the stored
values. Substituting only the other meter sequence from frame 44 in
the calculation gives 1.794921875 and 1.990234375. Thus the same
late meter can finish one half-float step away, depending on history.
Frame 128 precedes the screenshot and is not a colour reference for it.

**Crossing the two inputs at the actual screenshot (frame 180).**
Live readback matched the retained stores and the original PNGs.
Swapping both the exposed Swig texture and the current bloom in
either direction gives the donor PNG exactly. Exchanging only one
texture gives the same PNG as the complementary exchange in the
other direction. The two effects overlap, so their counts do not add.

| Inputs compared with 05 | Changed RGB pixels | Sum of absolute channel differences |
|---|---:|---:|
| 10 Swig and 10 bloom | 118,597 | 5,068,880 |
| 10 Swig and 05 bloom | 112,998 | 4,979,567 |
| 05 Swig and 10 bloom | 18,854 | 182,022 |
| 10 Swig at 05 exposure and 10 bloom | 57,696 | 4,059,826 |
| 10 Swig at 05 exposure and 05 bloom | 50,896 | 3,969,049 |

With the same exposure, restoring 05 bloom returns 6,810 pixels
to 05 and introduces 10 differences. Where pre-Type2 was unchanged
both by removing 05 glass and by switching to 10, 483 of the 1,549
differences above eight Y′ units return to exact 05 RGB. Of the
50,896 differences with 05 bloom, 13 lie outside the current and
next 2×2 Swig texels. With SMAA disabled, the same upstream stores
give 50,885 differences, none outside that footprint. This is a
filter control; normal captures retain SMAA.

At equal exposure the previously selected left and centre mirror
interiors match 05 exactly under **either** bloom history (509 and
1,755 differences at the original exposures). With 10 bloom, median
Y′ remains 73.40 and 57.42 on the gloves, 140.21 on the rim, 36.49
on the hub and 37.70 on the centre dash, versus 24.36, 22.57,
20.43, 12.07 and 11.00 in 05. These are 640×360 camera-control
regions, distinct from the 1280×1024 archive comparison.

Among the 176,793 pixels with no old pane response, 2,871 nevertheless
change pre-Type2 RGB in 10. Under the exposure intervention 509 of
these darken by more than eight Y′ units. All 509 have an opaque
crossing beyond 1 cm and eight reconstructed shell blockers. Day red
decreases at only 299 of them. Two sites brighten by more than eight
at (157,202) and (158,202); neither has that opaque crossing, and
Day red increases by 209 at both. These intersections and estimated
taps describe the rays; they are not per-fragment GPU ownership.

Black and white output controls identify **508 of 509** dark sites
as fully covered by the opaque cockpit program. At all 508 the
measured shell visibility is zero and the stored RGB10 matches the
dark endpoint. Removing the shell changes 456 and recovers the
original 05 word at 35. The other 52 already receive zero visibility
from the world. The remaining site at (343,240) and both bright
sites do not respond to either the opaque cockpit or the skinned
driver output control. At both bright sites the linear history
includes the exterior paint shader at draw 11060, followed by merge.

**Keep the depth map and the Day mask separate.** A reciprocal
exchange of the entire Day texture at its first read on frame 180
reproduces the donor's RGB10 word in both directions at 44,300 of
50,778 changed sites. This includes all 12 non-pane sites with a
pre-Type2 luma increase above 32 RGB10 units, including both bright
outliers. At (157,202) the Day red changes from 46 to 255 and the
RGB10 triplet switches between (160,161,164) and (221,222,226).
The same exchange returns **none** of the 509 dark outliers in 10
to 05. Swapping the mask alone is not equivalent to changing which
meshes cast: supplying 05 with its own all-panes-removed Day texture
matches that control's meter and adaptation but misses 718 pre-Type2
words. All 718 are outside the two tested shader responses. The
pane-response classifications above use the original caster removal.

**Conflict with the sealed camera reference.** There are 23,780
pixels brighter than 05 by more than eight luma codes in **all five**
of these comparisons: the independent 05 pane-caster removal, 10 as
captured, and 10 with 05 bloom, 05 exposure, or both. Each site has
the corresponding front or side window intersection, no opaque hit
over 1 cm, no reconstructed shell blocker, and an unambiguous black
and white shader response. Its RGB10 equals the forced full-light
endpoint and differs from the dark endpoint. Swapping Day reproduces
the other build in both directions and the 05 mask-only control agrees
with caster removal at those sites.

| Receiver and light path | Sites | Median Y′ lift, 05 removal | Median Y′ lift, 10 |
|---|---:|---:|---:|
| Cabin, windscreen | 13,244 | 24.70 | 24.77 |
| Cabin, side glass | 7,042 | 42.41 | 42.41 |
| Driver, side glass | 3,494 | 21.90 | 21.77 |

These sites alone account for 2,711,673 of the 5,068,880 absolute
RGB8 units. Retaining those measured light increases is incompatible
with zero changed pixels against 05. The intersection is a diagnostic
subset of the failed frame, not an exclusion mask or a revised test.

**The last dark site and the two bright sites.** At (343,240) the
last change to the stored linear RGB occurs at the digital tachometer
draw (7274, primitive 6). All 31 indexed triangles match the interior
`int_digi_tach` half4 stream, in order. This receiver uses the stock
PBR directional shadow, outside the two shell readers. Its actual
RGB10 (456,474,438) equals the forced dark endpoint; half and full
give (761,716,593) and (957,882,708). All 38 sites outside the two
readers which still differ from 05 after giving 10 the 05 mask have
the same writer and match its dark endpoint.

The blocker at (343,240) is the **opaque left front door**. The
fragment program reported car/world/minimum visibility 0/1/0.
The conservative rectangle around its 72 bilinear comparison
samples spans x=1005–1014 and y=1054–1063 on layer zero. Every
stored reverse depth exceeds the receiver's 0.98694950. Pixel
history and complete ordered geometry give 35 texels to `x1_door_fl`
Cabin (primitives 2 and 3), 64 to the same door's painted body
(primitive 238) and one corner to `int_main` (primitive 447).
These are coverage counts, not filter weights.

With the Day input held fixed, clearing only the 35 Cabin depths
in that rectangle yields (634,611,523); clearing only the 64 paint
depths yields (865,804,653). Clearing both gives the exact full-light
endpoint, as does clearing the entire rectangle. Clearing only the
corner leaves this pixel unchanged. This is a local causal probe;
neighbouring pixels can use that corner. No exceptions for these
coordinates or parts belong in the renderer.

The two positive outliers and the other ten strong pre-Type2
increases cross the painted **left mirror housing** before the
encoded merge. The four sampled triangles also occur in a combined
mesh. The full draw resolves that ambiguity: only `x0_wing_mirror_l`
matches all 396 triangles in order. Changing just the directional
shadow call in that paint shader has no effect at those 12 sites,
whereas the Day exchange switches all 12.

For the 718 mask-only versus pane-removal differences in 05, the
corresponding 10 colour transitions split into 650 tachometer, 14
indicator, 31 digital speedometer, 12 main dial, nine steering-wheel
dial and two windscreen sites. At 28 of the 31 speedometer sites the
underlying tachometer shader also affects the result. The recovered
05 capture now confirms this split on both sides of actual pane
removal. An indirect event
number alone is unreliable: event 7880 changed from 6 to 735 indices
between replays even with matching final linear and pre-Type2 hashes.
For the 21 dial sites the fragment probe reads `first_vertex_index`
from the mesh selected by the rasterized flat instance index. It
exports three ten-bit fields, exactly representable in FP16. Both
sets of 56 indirect commands agree after sorting. The two recovered
base vertices each select one command. All two and 18 triangles,
respectively, match one installed source section each. This also
distinguishes the wheel's dial material from the wheel rim.

On 05, the apparent transition for the 12 main dial sites moves
from event 7812 to 7835, even changing the reported program. Reading
the instance and base vertex separately in the fragment instead gives
1052 / 887689 at all 12 and 1141 / 1016413 at the nine wheel sites
in **both** arms. Each instance falls in exactly one of the 56 command
ranges, with the matching base and complete source geometry. Both
probes survive through the last linear store. The corresponding 05
glass draws before merge 11146 are 11130 and 11131; all 14 sites
match the same source sections as in 10, with 42 exact RGB10 channels
per arm.

At the 718 sites, changing only Day between the two 05 masks changes
zero RGB10 words in either build. Switching the corresponding depth
and Day together changes 718 in 05, but just 391 in 10: 342 tachometer,
24 speedometer, three indicator, 21 dial and one windscreen site.
Only one of the 718 sites reproduces both original colours in 10.
These comparisons hold the map inputs equal across builds; they
do not equate how the fragment programs sample them.

**Receiver cross-check on both maps.** In each of four captured 05
fragment programs, vary just the car entry in the depth offset array
and the initial filter radius. Leave the unrelated 0.055 used in
sRGB conversion alone. Compare the same 718 RGB10 words to live 10
with the matching 05 depth and Day inputs. Reassembling the original
programs changes neither full linear frame nor pre-Type2 store.

| 05 receiver parameters | Closed 05 map: different words | Open 05 map: different words |
|---|---:|---:|
| 55 mm, radius 0.0075 | 608 | 714 |
| 51.25 mm, radius 0.0075 | 608 | 714 |
| 55 mm, radius 0.0016 | 36 | 71 |
| 51.25 mm, radius 0.0016 | 0 | 0 |

On the closed map the 36 radius-only residuals are at most one
code. On the open map 68 of the 71 are tachometer sites, including
a 377-code channel error. The smaller radius explains most of the
count but does not make the offset redundant. These are controlled
comparisons on the two 05 maps, not a proposal to tune either value.

**Full forward reconstruction, before Type2.** On frame 180, give
05 the recorded 10 inputs and compare to 10 after each change. Match
the four original shader modules by their entire byte streams. A
control that reassembles them without changing the two constants
reproduces the unchanged pre-Type2 store and previous bloom exactly.

| Inputs applied cumulatively to 05 | RGB10A2 words still different from 10 |
|---|---:|
| None | 50,778 |
| 10 Day | 7,388 |
| Also 10 car D32 | 7,385 |
| Also the car depth offset and filter radius | 6,646 |
| Also select the lower visibility on the two shell readers | 0 |

These are residual counts, not the number each intervention changes.
For example, adding D32 changes 752 words and reduces the residual
count by three. After the receiver settings, all 6,646 differences
belong to opaque cockpit (6,488) or driver (158) samples. No mixed
or unassigned sample needs correction.

The last line is an offline prediction. Keep the 05 control word
unless the measured shell visibility is below the Day value. Then
use a separate GPU readback of that material shaded with **only**
the shell visibility. The cockpit samples Day at +0.4 texel on each
axis with clamping, the driver at the current pixel. Coverage comes
from the independent black and white probes. No target RGB is used
to choose a result. Choosing the smaller stored RGB instead of the
smaller visibility fails at six pixels here.

The same rule predicts the 10 readbacks with closed and open 05
map pairs as well: 230,400 of 230,400 packed words exact on **each**
of three inputs. This accounts for this pre-Type2 frame. The modified
programs ran throughout warmup and changed previous bloom; the test
does not reconstruct the output PNG or establish agreement with
native cockpit brightness.

The encoded pass between seed 11188 and merge 11236 has two draws.
The windscreen (`int_window_f`, 48 triangles) changes only the two
right-edge samples above the painted wing. The left front side window
(`int_window_fl`, 12 triangles) changes the other 12 samples above
the mirror housing. Both draws match the complete indexed positions
in the installed interior. At all 14 sites the last packed RGB10
survives the merge and linear-to-encoded conversion exactly. At
(630,191) and (631,191), 05 with its open Day mask retains the closed
05 colour, but actual caster removal gives the 10 colour. Giving 10
either 05 mask leaves that colour intact.

On the captured 10 map both panes report full visibility at all 14
sites. Changing the pane shader from forced darkness to full light
changes **only the two windscreen pixels in the entire packed target**
and the same two before Type2 (sum 30, maximum 8 RGB10 levels).
The 12 mirror samples already differ behind the side glass. Restoring
the previous sampling offset, width or both leaves the complete
packed, linear and pre-Type2 images unchanged on this map. This
contrasts with the Charger result: the same pane shader can respond
to the width on a different map.

**Two independent paths from the car depth pass.** On screenshot
frame 180 the second layer-zero read transition carries the primary
05 D32 hash. Replacing the first instead leaves the entire PNG
unchanged. For the primary transition, the following comparisons
use actual glass-caster removal in 05 as the target:

| Inputs taken from the caster-removal frame | Differing pre-Type2 pixels |
|---|---:|
| Day mask only | 718 |
| D32 only, Day recomputed | 9,728 |
| D32 and Day | 0 |

The first two residual sets are disjoint. With D32 alone, 18,945
Day red codes are lower than the target and none are higher. The
combined exchange also reproduces the meter, adaptation and every
final RGB8 channel. This establishes sufficiency for this frame.
It does not claim that D32 is the only input to Day: the wedge
also checks the paired signed caster value against the hardware
winner. On 10, switching both inputs between the closed and open
05 values leaves all 509 dark sites unchanged.

**Why replacing D32 alone fails.** The reproduced 05 frame has
the same PNG, but a different instance layout. Matching the complete
indexed panes and checking every car-pass instance range locates
them at 60–62 instead of 239–241. On this frame, removing the pane
shadow writes changes 195,818 D32 texels and 195,820 RG32F pairs.
The two extra pairs change signed depth at equal hardware depth.
For every changed D32 texel the paired hardware channel matches
in the two original combinations and fails to match in both crossed
combinations. A crossed input therefore selects the D32 fallback.

With the Day pass running normally, replacing both attachments
before the wedge reproduces **all** Day, pre-Type2 and final RGB
values from removing the pane shadow writes. Changing only D32
leaves 18,945 Day values too low and 6,905 final pixels different
from removal. Changing only RG32F raises 13,465 Day values relative
to the closed baseline, changes the meter and adaptation, and
changes 13,107 final pixels. This is a diagnostic of mismatched
inputs. The normal renderer must publish the two maps together.

#### Charger: distinguish image error from duplicate submissions

Compared with the historical base, the Charger error against the
Cabin-removal image increases by 0.8770 RGB8. Of that, 0.8635 comes
from 22,251 pixels **identical in 05 and 10** outside the opening.
Their median change relative to the historical base is +1 per channel.
Between 05 and 10, all 9,907 opening pixels in the overlap keep their
pre-Type2 RGB10 values. Only 87 of the other 22,431 change. The full
ownership mask and the adapted luminance are identical. The knockout
changes what is visible through the roof and does not provide a target
colour for every overlapping pixel. Preserve the failed comparison;
neither a new hole nor a universal brightness tolerance follows from it.

There is a quantitative limit to what the differences between 05
and 10 can explain. Sum absolute RGB8 errors against the same
Cabin-removal image over the same 97,014 channels: the historical
base scores 7,614,904, 05 scores 7,698,296 and 10 scores 7,699,987.
The original test requires a strict improvement over the base.
Even granting **zero error** at all 180 changed output pixels
would remove only 7,871 of the 85,083 excess codes. Extend that
set to the union of changes before Type2, at output and in both
switch tests below: 267 pixels, none in the opening. Even if all
267 matched perfectly, the remaining error would be 7,688,188
(MAE 79.2482), still 73,284 codes over the base. This bound holds
when the other output pixels stay fixed. A change to a shared
lighting or exposure input can affect a wider area. The calculation
neither edits an image nor changes the qualification mask.

The wider change is reproducible with the ownership input alone
in the frozen 05 build. The first four frames have 0, 0, 1 and 2
matching attachment transitions. From frame 5 to the screenshot
at 180 there is one per frame. The original mask at the screenshot
matches the recorded R16F texture in all four runs. The following
controls replace that texture **after** rasterization. They keep the
same pose, warmup and history updates.

| Mask read by 05 | Last meter | Adapted G | Pixels different from historical PNG | Overlap error above base (RGB8 sum) |
|---|---:|---:|---:|---:|
| Ordinary | 42 | 2.0078125 | 64,713 | 83,392 |
| Unavailable from frame 5 | 43 | 1.9619140625 | 2,851 | 1,766 |
| Fallback everywhere from frame 5 | 41 | 2.056640625 | 62,797 | 164,739 |
| Unavailable on frame 180 only | 43 | 2.005859375 | 33,412 | 78,768 |

Both unavailable controls give the **same complete pre-Type2
image**. Their final images still differ at 33,141 pixels, including
19,545 in the common 22,251. The earlier intervention removes
82,019 of the common 83,776 excess codes. All four keep zero bright
leaks in the 10,251-pixel opening. Even the closest control fails the
original strict improvement test. It is not a reconstruction of the
historical executable or a reason to remove cockpit priority.

On the last-frame-only arm, substitute the earlier arm's measured
exposure (G alone), the current bloom texture, or both, immediately
before their consumers on frame 180. The other three adaptation
channels and all prior frames retain the recipient's values:

| Input from the earlier arm | Changed Swig pixels | Changed bloom texels | Different output pixels | In the overlap |
|---|---:|---:|---:|---:|
| Neither | 27,320 | 39 | 33,141 | 19,743 |
| Exposure | 0 | 39 | 2,025 | 217 |
| Bloom | 27,320 | 0 | 31,441 | 19,740 |
| Both | 0 | 0 | 0 | 0 |

The last row reproduces the earlier arm's PNG byte for byte. The
counts overlap and must not be added. In the ordinary 05 image,
changing only G to the earlier arm's value leaves the raw pre-Type2
image and bloom intact and reduces the excess from 83,392 to 3,267.
The meter and subsequent adaptation therefore explain much of the
common increase in error. These are diagnostic substitutions, not
camera settings.

**Which ownership decision changes the meter?** Keep the first
179 frames untouched. On frame 180, copy the real R16F mask before
and after changing one or both codes. Code 2 gives the opaque cockpit
priority. Code 1 keeps the fallback shell's texture and fill while
suppressing exterior sun and glints. Code 0 requests neither action.
The controls use the whole existing coverage map. They apply no
coordinate or model-specific rule.

| Code at occupied / uncovered samples | Mean luma of the 8×8 meter input (RGB8 units) | Stored meter |
|---|---:|---:|
| 0 / 0 | 43.188589 | 43 |
| 2 / 0 | 43.551256 | 44 |
| 0 / 1 | 41.309269 | 41 |
| 2 / 1 (ordinary) | 41.669742 | 42 |
| 1 / 1 (fallback everywhere) | 41.283592 | 41 |

The priority decision moves the rounded result **up one** with or
without fallback shading. Fallback shading moves it **down two** with
or without priority. They are not independent per pixel: the joint
pre-Type2 change differs from the sum of the two separate changes at
71 pixels. In particular, changing only occupied samples affects 119
pre-Type2 pixels outside them when starting from both codes zero,
and 48 when starting from 0 / 1. Do not assign every downstream
difference to the fragment underneath it. All five runs captured
the 160×90, 40×22, 32×32 and 8×8 reductions. The two point-aligned
reductions reproduced exactly, as did rounding the final 8×8 means.

#### Uncovered door lighting and the limits of the cockpit fit

On the open-pane candidate, keep opaque ownership and enable ordinary
exterior lighting at **uncovered** samples for frame 180 only. With
the preceding 179 meter/adaptation rows and incoming bloom unchanged,
the Charger meter reads 44 (8×8 mean 44.044375). All 28,987 changed
pre-Type2 words brighten. None of those pixels changes pre-Type2 when
the two main-body `#Cabin` sections are removed instead. The omitted
sections do not include the rear door.

To identify the receivers, match the ordered positions of each draw
in the exterior depth pass to the installed mesh, use its recorded
model transform and intersect the camera ray with the `#Cabin`
triangles. For 28,977 responses the closest depth match belongs to
`x0_door_br`, with at most 0.012 mm discrepancy; ten lack a match
within 1 mm. From each matched point, test the ray towards the light
against all other triangles in the two-sided exterior pass, excluding
only the receiver triangle itself. This is a geometric test, not a
replay of hardware texel choice, the signed Day filter or the interior.

* 20,077 rays meet no closer exterior face. All face the sun and have
  full Day; **19,654** are outside the cockpit light projection.
* 8,885 meet a face more than 1 mm nearer the sun: 5,932 main-body
  paint and 2,953 rear-door `#Cabin`. The remaining 15 have positive
  separation up to 1 mm. The split at 1 mm reports uncertainty; it is
  not a shadow bias.
* Clamping the centre to the existing depth map puts a texel more
  than 1 mm ahead of 3,997 of the 20,077 open rays. A border texel
  cannot answer the visibility question outside the projection.

Independently of the colour response, repeat on **all** uncovered
pixels with valid depth. Restrict the lighting experiment to actual
receiver matches with no nearer exterior intersection, a sun-facing
visible triangle and positive interpolated saved normal dot sun.
Use the same criteria on each car. No reference error or image
threshold participates in the selection.

| Held view | Matched receivers | Open ray | Selected / outside fit | Changed pre-Type2 / inside historical overlap | 8×8 mean |
|---|---:|---:|---:|---:|---:|
| Charger right | 43,322 | 20,937 | 20,091 / 19,668 | 20,077 / 0 | 43.486741 |
| Supra right | 3,573 | 0 | 0 / 0 | 0 / 0 | 89.710814 |
| Lacetti left | 6,982 | 58 | 58 / 0 | 58 / 0 | 36.630884 |

These are static, last-frame diagnostic transfers. The Charger
pre-Type2 words match the corresponding ordinary and exterior-lit
GPU controls everywhere, including the 14 selected samples with no
RGB change. The Supra PNG remains byte-identical. All three openings
retain zero bright witnesses. The Charger still exceeds the original
overlap error by 81,852 codes; only the last adaptation step has seen
the new meter. A moving receiver needs its own current projection and
self-shadow handling. The offline selection is not a runtime mask.

**After adaptation.** Repeat the fixed-view diagnostic from frame 45
through 180, leaving the 44 covered frames intact. The Charger meter
stays at 43 and G settles to 1.9619140625. The final overlap error is
7,619,558 versus 7,614,904 required to tie (strict improvement is
required). Lacetti remains 2,207 codes better than its base when the
same transfer begins at 45, but its own `Done` is at 46: that control
overlaps the end of warmup. No new bright opening samples occur in
either view.

The following ordered comparison accounts for the Charger's remaining
**+4,654** codes. Each row starts from the preceding row. The three
intermediate images are diagnostic GPU transfers, not proposed settings.

| Starting at the historical base, change | Pre / Swig / final pixels changed inside the overlap | Error delta |
|---|---:|---:|
| Use 10 with historical G and bloom | 141 / 266 / 380 | +2,151 |
| Restore 10's bloom | 0 / 0 / 294 | +479 |
| Use the settled experiment's G instead of historical 1.9609375 | 0 / 7,294 / 1,785 | +1,793 |
| Light the geometrically selected samples with that same G and bloom | 0 / 0 / 21 | +231 |

The last row changes 20,077 pre-Type2 and 20,355 Swig words on the full
screen. The complete bright-to-bloom stores are identical to 10 on the
last frame. The 21 final differences in the overlap therefore appear
after Swig. The large improvement relative to unmodified 10 comes from
adaptation, not a local replacement of the 32,338 measured pixels.

**Receiver-plane experiment.** Changing only the projection still
leaves a problem: the door is both a receiver and a caster. Its depth
at a light-map texel centre can differ from its depth at the camera
sample by centimetres on a sloping face. Fit the light to the current
exterior bounds separately from the original cockpit and world maps.
Compare the stored depth with the receiver plane *at the texel centre*.
Use the geometric triangle orientation for the plane, the interpolated
normal for shading, and a floating-point position error bound projected
on the plane. No visibility decision uses a previous screen coordinate.

Offline, with the three captured rosters at 2048², the uncorrected
comparison misses 10,038 selected Charger points, including 9,745 where
the receiver triangle won the depth test. The plane comparison with
the position bound misses 157 and lights six other points, with zero
self-blocks. On Lacetti it misses 24 of 58, and on Supra it lights
none. At 1024² and 4096² the Charger misses 262 and 83, with 96 and
one extra respectively. These are geometry estimates. They do not
verify raster edge ownership, derivatives, deformed bounds or live
lighting in a moving view.

The original fitted GPU map gives an independent phase check. At
1,224 Lacetti, 14,181 Charger and 2,305 Supra distinct in-bounds
addresses the nearest intersection at the texel centre is within
0.1 mm of recorded D32 in every case. None of the four half-texel
offsets does as well. This checks the old projection only. At 2048²
on the independent fit all 24 Lacetti misses hit front door paint at
the centre. The 157 Charger misses hit another door triangle (147)
or main-body paint (10). The six extra samples have actual blockers
131–1,111 mm in front of the receiver along the original rays.

There is a second error when estimating a plane from differences of
rounded world positions. On Charger, restrict the comparison to
18,735 expected lit pixels with all four camera samples on the same
triangle. Keep the new light lookup fixed. With analytic normals 97
are missed, none on their own triangle. With world positions rounded
to f32, 272 are missed, 151 on their own triangle. The screen-space
depth gradient gives a clip plane `(-gx, -gy, 1, dot(g,xy)-z)`, where
`g` is the depth slope in NDC. Transform it by the transpose of the
camera clip matrix. With recorded camera D32 this gives 97 misses
and no self-blocks. No lit Lacetti or Supra point passed the complete
quad condition. The depth-gradient shader is a separate unbuilt draft;
helper lanes, MSAA and occlusion boundaries remain live checks.

#### Wide-view gaps: distinguish a missing face from an incorrect owner

The original no-Cabin comparison cannot see every hole. A missing
face can expose the same background in both images. To find these
cases, keep the original triangle winding and intersect camera-centre
rays with the submitted exterior geometry. Compare the nearest front
and reverse faces separately with the saved camera D32 and the
interior coverage texture. Coordinates below describe the measured
640×360 images; they are not renderer inputs.

* **Upper opening, Charger right.** All 4,283 distant samples in the
  upper band have an inward-facing paint triangle in front of them:
  2,986 on the body and 1,297 on the rear door. The paint is at
  1.000–1.086 m along the view axis. The finite background is at
  28.510–30.399 m. Across the image, 5,905 uncovered distant samples
  and 245 nearer ones have a reverse paint face. Of the 245, 215
  coincide with a forward paint face at the recorded depth. None of
  the 245 coincide with visible Cabin trim.
* **Smaller opening near the pillar.** At (395,143) the front of the
  actual door trim is at 1.135 m and the visible background is at
  22.890 m. Removing ownership changes pre-Type2 RGB10 from
  (1023,1023,994) to (34,32,33). All 159 samples in the wedge change.
  Rasterizing the driver in the unposed mesh reproduces 158 of them
  and 193 of all 194 hidden trim samples. This is separate from the
  absent reverse faces. The coverage pass needs the current joint
  palette and the same vertex calculation as the visible driver.
* **Other opaque draws.** The oriented check includes 34 Charger,
  36 Supra and 26 Lacetti exterior draws, including the Charger's lamp
  pod. None of the three views has a distant uncovered reverse metal
  or trim face without paint in front of the background. The Charger
  also has 280 near reverse bare-metal samples (261 underbody, 19
  main body), 98–162 mm nearer than the recorded surface. The Supra
  right view has no reverse paint winner. Lacetti left has one at
  (352,214), 0.315 m against 4.776 m. These are geometric candidates,
  not a reason to double-side every material.

The test implementation reuses the visible panel mesh and transform
for an inward face in the cockpit layer, without adding it to shadow
passes. Since the paint UVs address a livery, it samples the coarsest
Cabin mip for the backing colour. This is a fallback, not an observed
native material. All 44 high-detail packages have paint and Cabin on
both levels; all 316 high-detail texture sets contain the named Cabin
texture down to 1×1. Only 43 cars have their own interior. The
presence of these inputs does not establish visibility in every car.

**Choosing additional views.** A static 160×90 ray test used each
car's seat, body lift, pitch, near plane and vertical FOV. It tested
forward, both authored yaw limits and ±90° separately on both LODs.
Restrict exterior draws to the active and surround joints: including
inactive proxy interiors misclassifies 556 Charger right samples as
reverse Cabin at LOD0. Use the same `n12` interior fallback as the
loader for `tra`. Count a car once per column if any ray missed both
the opaque interior and the front exterior, crossed a reverse structural
or Cabin face and did not cross a reverse paint face.

| FOV and yaw | LOD0 cars / 44 | LOD1 cars / 44 |
|---|---:|---:|
| Authored, forward or either limit | 16 | 20 |
| Authored, ±90° | 13 | 16 |
| +10°, forward or either limit | 15 | 20 |
| +10°, ±90° | 17 | 18 |

This screens for material classes to inspect, not visible holes. It
omits the posed driver, glass, wheel motion and damage. At +10° the
largest LOD0 groups include forward `cha` main-body Matt and `soa`
side-view Bare Metal. On LOD1, `s15` also has underbody Matt and
`rx7` and `sup` have reverse Cabin candidates.

**What was visible through the gaps.** In the Charger right view,
the ten sampled points behind bare metal were all on the rear right
tyre. Reproducing both circular subdivisions in `tyre_visual::refine`
matched every indexed position of event 7483 (4,800 sidewall triangles,
nine points) and 7509 (3,840 tread triangles, one point). The five
nearby paint checks hit the front of the rear door or main-body paint.
The single Lacetti left sample instead matched the Donington track:
event 3863, `tracksplit.pssg`, `NONLOD_3_4`, primitive 523. These
assignments use the opaque hit at camera D32, not the colour of the pixel.

Nine additional build 10 frames retain the ownership, Day, pre-Type2,
merge, recursive bloom and final stores. Five also have independent
RenderDoc 1.47 captures. Each reproduced the final PNG exactly, and
the replay's Day, pre-Type2 and ownership bytes matched the live
stores. All 148 submitted shell draws matched their installed indexed
geometry at the requested LOD. At tick 150 and +10° FOV, intersecting
those triangles with the recorded view gives the following pixel
counts. Count only uncovered pixels nearer than camera D32, first
paint, then additional Matt or metal, then additional Cabin. These
are geometric predictions for a backing pass, **not** post-fix counts.

| View | Draws | Reverse paint | Additional structure | Additional Cabin |
|---|---:|---:|---:|---:|
| `s15` left, LOD0 | 34 | 26,772 | 24,666 | 1 |
| `soa` left, LOD0 | 28 | 20,045 | 21,293 | 1 |
| `cha` forward, LOD0 | 33 | 595 | 2,817 | 0 |
| `lac` right, LOD1 | 23 | 11,033 | 0 | 0 |
| `sup` forward, LOD1 | 30 | 0 | 3 | 193 |

The S15 has 23,670 additional underbody Bare Metal samples and 996
main-body Matt samples. The Soarer has 11,976 main-body and 9,317
underbody Bare Metal samples. Neither view has any distant sample
in these groups at D32 below 0.01: a distant-background test alone
would miss both. No projected reverse paint or structural winner in
the five views covered a visible front Cabin match (depth difference
below 0.000002). One Soarer reverse Cabin sample overlaps front
Cabin, with a separation below 1 cm. Check this seam on the GPU.

The next candidate keeps the opaque, non-wheel player panel's mesh,
transform and visibility. A back-facing Cabin section uses its own
UVs when present. Paint, Matt, Bare Metal and Shiny Metal use the
coarse Cabin colour instead of sampling trim with exterior atlas UVs.
The backing only draws at uncovered cockpit samples. The receiver
plane for authored Cabin now comes from derivatives of fragment depth
in NDC, transformed by the transpose of the world-to-clip matrix.
This avoids subtracting nearly equal rounded world positions.

**Batch07, same simulation tick versus same drawn pose.** The nine
new fixtures have the same starting camera and the same final
physics pose and velocity as build 10. The five captured views
have the same lens and the same 148 indexed shell draws. The old
comparison nevertheless stops on the S15 model matrices. The eye
also moves by 0.243–0.327 mm in the other four views. Do not compare
the old prediction with the new depth as if the poses were identical.

Using one unique draw per view as a rigid reference, 143 of 148
transforms agree to within 0.021 mm translation. Each remaining
draw is the rear-left caliper (`#Suspension`), 2.966–7.310 mm away
from the rigid prediction. Model-frame motion and independent
caliper travel changed between builds (F1376 and `d5ad399bc`).
The rigid comparison is diagnostic only; keep the individual
measured transforms for the depth check.

In the five new captures the posed driver and main colour draw
agree on all 26,070 indexed clip-space positions. The full body
projection fits the requested 90 mm margins within 0.008 mm.
Reprojecting the submitted geometry agrees with the GPU within
1 mm on 9,069,986 of 9,070,197 body samples (227 draws) and
9,197,158 of 9,197,358 shell samples (148 draws), using the union
of predicted and actual coverage. Both exceed 99.9% in each view.

At camera resolution, 184,422 unoccupied samples project onto a
reverse panel. Seven have camera depth more than 1 mm farther than
the nearest such triangle. Each is within 0.0025 pixel of a projected
edge: two S15, four `cha` and one Supra. These counts include
occluded panels. A nearer depth does not prove that the lining drew.

**Same-frame isolation.** Replay each of the five captures, changing
only the inward fragment programs to discard in depth and colour.
Match indexed positions in the prepass and separately in each
colour target, and require a byte-identical result after restoring
the programs. The full body contains all 88 submitted lining draws.
The reduced shadow shell omits one of them: Lacetti LOD1 rear bumper
paint. Reproject the *submitted* lining draws at the captured pose.

| View | Pixels where the lining wins depth | Within 1 mm of prediction |
|---|---:|---:|
| S15 LOD0 | 51,438 | 51,437 |
| Soarer LOD0 | 41,359 | 41,359 |
| `cha` LOD0 | 4,155 | 4,155 |
| Lacetti LOD1 | 11,029 | 11,029 |
| Supra LOD1 | 196 | 196 |

No depth change outside the prediction. Seven predicted changes did
not occur. At one S15 sample (191,279) the new depth is 1.234 m rather
than the predicted 1.191 m, versus 2.074 m without lining. This
sample lies 0.0024 px from the projected edge. Keep these differences
in the totals. None of the 681,121 occupied, 55,372 visible front
Cabin or 164,975 uncovered distant background samples without a
reverse hit changed depth. The Soarer front Cabin remained visible.
All 193 additional reverse Cabin samples in the Supra changed as
predicted. The replay holds incoming history fixed.

In the three separate side controls the lining changes 6,593 depths
on Charger and none on Lacetti or Supra. The latter two have
byte-identical Day, pre-Type2 and screenshot transfers with the
lining disabled in that frame. On Charger, all 4,283 upper-band
samples agree with the metal within 1 mm. The single remaining
bright sample (474,82), Y′ 150.41, is on metal 1.068354 m away;
adjacent background is about 29 m away. The nearest of the 70
separate fold gaps is over six pixels away.

The original side-view matrix comparison also stopped on changed
models. The three lenses and 96 shell mesh identities match, but only
the Charger retains the old eye. At the original 245 near-paint,
280 structural and 194 exposed-door addresses on Charger, including
the 159-site wedge, current-pose predictions match depth within 1 mm.
All 28,812 original background samples are still distant in batch07.
The single historical near-paint address on Lacetti matches a nearby
surface in the new pose, but removing the lining does not change it.
Do not count that address as a lining win.

**Window and motion checks (batch07).** Three fresh window runs
reached tick 300 with 17.823 m travel and three mirror surfaces each:
4,507 head-camera presents with enhanced SMAA, 4,446 with enhanced
DLAA and 6,580 with stock MSAA4. The separate tick-240 motion audit
failed its unchanged 0.5 px P99 limit (55,862 samples, 0.5106 px).
The metadata used physics poses, while the car parts use the drawn
model frame, including chassis motion and interpolation. The audit
and both HDR stages now take snapshots from `Driving::shown_pose(0)`.
The shared pair transaction rejects even a one-bit mismatch between
the three stamps. Both edits postdate the batch08 freeze.

On the unchanged 07 executable, frames 230 and 231 (ticks 239 and
240) each recorded 148 CPU mesh transforms, raw motion and both HDR
stages. Raw header word 3 denotes the frame slot (0, 1); the HDR
headers use that word for the processing stage (1, 2). The other
eleven words match within each frame. The old scorer incorrectly
required raw slot zero on both frames.

For each mesh with the same entity, geometry hash and draw identity
at both ticks, map four points on the current car back to the prior
frame. The largest group agreeing to within 0.1 mm contains 130 of
148 meshes. Select its representative from those transforms alone,
before inspecting the velocities. The physics-derived transform
differs by up to 1.376 mm at the same four points.

| Unchanged 07 sample mask | Samples | Physics P99 (px) | Mesh P99 (px) |
|---|---:|---:|---:|
| SMAA, original capture | 55,862 | 0.510602 | 0.031272 |
| DLAA, second frame | 56,037 | 0.516462 | 0.030203 |

This identifies a snapshot mismatch without fitting velocities or
removing any samples. The mesh calculation is independent evidence;
it does not pass the original motion gate on behalf of batch07.

**Drawn pose, batch12.** At tick 240 the unchanged SMAA check
passes (55,152 samples, P99 0.028120 px; limit 0.5 px). The second
DLAA frame passes on 55,311 samples at 0.028131 px. The raw SMAA
motion/depth capture and both DLAA motion/depth captures are each
byte-identical to their batch07 counterparts. Both unjittered
camera matrices and the inverse jittered camera matrix match in
each comparison. What changed is the body frame used to choose
points in the rigid volume and predict their motion.

All six raw/HDR headers agree with the two frame slots and stages.
The same 130 of 148 mesh transforms form the largest rigid group.
The independently measured transform differs from the new stamp
by at most 0.00780 mm at the four test points. Every point in
both original masks still has a valid projection.

Holding the batch07 coordinates fixed removes the effect of changing
membership in that volume. Depth is unchanged at all 55,862 SMAA and
56,037 DLAA coordinates. With the new body stamps the respective P99
residuals are 0.028086 and 0.028096 px. The independent mesh estimates
give 0.031272 and 0.030203 px. The smaller newly selected populations
therefore do not explain the passing result.

**Historical reproduction.** The preserved F1284 executable
(`7808585e…`) reproduces the historical Charger PNG (`21fb8204…`)
byte for byte with the original 44-frame covered warmup, tick 150,
640×360 view, SMAA and mirror. Its recorded frame 180 has meter 43
and G = 1.9609375. Both 05 and 10 end at 42 and 2.0078125. Against
the historical capture, the 05 control without ownership from
frame 5 matches **every byte of Day and pre-Type2**. Its meter
differs only at frames 3 and 4. The resulting final G is one FP16
step higher, 1.9619140625, and ten bloom texels differ.

Read all three earlier candidate attachment transitions. Frame 3
has 80,512 uncovered and 149,888 occupied pixels. The first
transition at frame 4 is completely zero, the second has 80,505
uncovered and 149,895 occupied. Starting with the frame-5 control,
clear only the first nonzero mask, only the second, or both. The
final differences from the historical PNG fall from 2,851 to 541,
369 and 58 respectively. With both, **all 180 meter and adaptation
rows**, Day, pre-Type2 and exposed Swig match. The remaining
incoming and current bloom difference is at (67,20): historical
red/green 24/22 versus 23/21. Merge changes at 55 pixels and the
final transfer at 58. This distinguishes a difference in the history
of a single texel from a difference in the current lighting.

**Replay with the historical inputs.** Using the real F1284 donor
rather than the earlier 05 control, the excess over the historical
overlap error is:

| Recipient | Own inputs | Historical G only | Historical bloom only | Both historical inputs |
|---|---:|---:|---:|---:|
| 05, unavailable from 5 | +1,766 | −11 | +1,768 | 0 |
| Ordinary 05 | +83,392 | +1,469 | +83,258 | +989 |
| Ordinary 10 | +85,083 | +2,630 | +84,949 | +2,151 |

Both historical inputs on the first row reproduce the exact F1284
PNG. The −11 is an especially useful counterexample: an artificial
combination with no priority and mismatched bloom scores slightly
better than the reference. It changes 541 pixels relative to the
reference, despite identical Day and pre-Type2 images. Do not select
settings by that small change. On ordinary 10, G alone removes
82,453 excess codes (96.91%). Even matching both historical inputs
leaves 380 differing overlap pixels and fails strict improvement.
All nine controls keep zero bright leaks.

The last-tap residual with both earlier masks cleared does not follow
the chase view's frame-17/18 split. In 180 paired captures, bright,
medium and large differ only at frames 3, 9, 26, 28, 30 and 40.
The history is equal again at 38 and 39. At 40, just one 80×45
bright texel (68,19) changes from historical RGB (180,159,104) to
(178,157,99). At (67,20) the previous red/green pair is 23/21
and medium 62/56 in both. Large is 57/53 versus 56/52; the stored
pair becomes 24/22 versus 23/21. A second difference in blue at
(69,21) disappears on frame 41. The two remaining components differ
through frame 180 despite equal subsequent medium and large inputs.

Two reciprocal GPU tests isolate that residual. First exchange just
the bright buffer at frame 40. Then, in separate runs, exchange a
single RGB10A2 word before the first reduction. The unmodified
pre-Type2 images on that frame differ in eight pixels, but only
(545,147) is sampled by `main_ds` (both coordinates odd). Its RGB10
is 1023/1023/1002 in F1284 versus 535/546/605 in the diagnostic
05 run. Alpha is 3 in both. The measured 160×90 output changes only
at (136,37), from 255/255/246 to 225/225/221. All 14,400 texels
match the four-tap reduction in both directions.

In all four tests, the six bloom buffers match the recipient at
frame 39 and the donor at **every frame from 40 through 180**.
The meter and adaptation histories agree throughout. The final PNG
matches the donor byte for byte, accounting for all 58 differences
without changing the history. Earlier warmup frames vary across
repeats and are not assumed identical. No Day readback was observed
on frame 40 in the bright-buffer test; do not infer a particular
shadow caster from that word. This isolates the residual in the
no-priority diagnostic, not the much larger ordinary 10 error.

#### What the Charger overlap test measures

The [F1284 test](../log/F1284.md) compares three final images:
the historical base, the same view without the supplemental
`main_body/#Cabin` section, then that second view without opaque
`interior.fx` draws as well. A pixel belongs to the test if **both**
changes exceed eight levels in at least one RGB8 channel. This is a
test of image changes, not a count of intersections between meshes.

The recovered executable reproduced all three Charger PNGs byte for
byte. The meter values are 43, 52 and 85; the exposure multipliers
are 1.9609375, 1.625 and 1.0078125. Keep all 32,338 original pixels
and compare their actual RGB10 words **before** exposure:

| Response to the two removals | Pixels | With opaque coverage in 05 and 10 |
|---|---:|---:|
| Neither | 21,625 | 7,055 |
| Exterior Cabin only | 10,079 | 0 |
| Opaque interior only | 606 | 565 |
| Both | 28 | 28 |

At 21,521 pixels the unexposed RGB is identical in **all five**
images, including 05 and 10. Those pixels account for 83,384 of
10's 85,083 excess error codes (98.00%). This includes the view of
the track through openings. It does not imply identical neighbouring
pixels, shadow maps or inputs to filtering.

All 28 dual-response pixels match the no-Cabin pre-Type2 value with
opaque priority alone or with normal 05. None matches with fallback
shading alone. On 10, four still match. The other 24 are exactly the
`int_main` painted-metal samples of draw 7463. All 192 of their
shadow comparisons place opaque `x0_main_body` paint in front of the
receiver. This identifies the 10 receivers and blockers, not the
historical draw IDs. On these 28 pixels the final absolute RGB8
error totals are 897 / 100 / 1,109 for base / 05 / 10 respectively.
One of the four unchanged 05-to-10 pre-Type2 pixels already differs
from the no-Cabin control at the output of 05.

As an independent check, give **every** image the same exposure G
and bloom texture on frame 180. Retain all other inputs and the
original 32,338-pixel denominator for the errors. Recount the
strict `>8` responses within that same region separately:

| Postprocessing inputs | Both changes >8 | Of those in the opening | Excess codes 05 / 10 |
|---|---:|---:|---:|
| Each image's own | 32,338 | 9,907 | +83,392 / +85,083 |
| Historical base | 157 | 65 | +2,635 / +6,215 |
| Historical no-Cabin | 157 | 65 | +2,403 / +4,600 |

Both common-input runs retain the **same 157 coordinates**, including
all 28 dual-response pixels. Of the 157, the RGB10 responses before
exposure are 2 neither, 80 Cabin only, 47 interior only and 28 both.
At the exposed Swig output the counts are 0, 2, 47 and 108. The earlier
+2,151 result instead changes the candidate alone, keeping the
original no-Cabin target. None of these substitutions qualifies
10: neither the original mask nor its strict improvement rule has
changed.

#### Cross-check against the two other held views

The same archived executable also reproduced the six original Lacetti
and Supra PNGs exactly. The table splits the **original** signed change
in absolute error (10 minus historical base, against the historical
no-Cabin target) by the two actual RGB10 responses before exposure.
Each cell is a pixel count followed by the change in summed RGB8
codes. A negative change is an improvement.

| View | Neither | Cabin only | Interior only | Both | Total |
|---|---:|---:|---:|---:|---:|
| Lacetti left | 103 / −891 | 353 / +495 | 31 / +941 | 530 / −2,752 | 1,017 / −2,207 |
| Supra right | 0 / 0 | 0 / 0 | 0 / 0 | 211 / −5,699 | 211 / −5,699 |
| Charger right | 21,625 / +83,781 | 10,079 / −209 | 606 / +1,299 | 28 / +212 | 32,338 / +85,083 |

Supra's two removals affect the same pixels before and after the
display processing within the test region. On Lacetti the improvement
at the 530 dual responders exceeds the net improvement. On Charger
the largest error increase occurs where neither omission changes the
local RGB10. This three-image group is larger than the five-image
unchanged group above: it places no equality condition on 05 or 10.

#### Which stage produces the joint response?

Keep the original region and both original `>8` comparisons. In each
column below count the pixels that still exceed the threshold twice.
The controls give all three final-frame inputs the base adaptation G,
the base bloom, or both. The last column also disables SMAA. The
captures keep normal warmup and the earlier history. Supra already
has equal G, so its first two and next two columns reuse the same data.

| View | Original | Shared G | Shared bloom | Both | Both, AA off |
|---|---:|---:|---:|---:|---:|
| Lacetti left | 1,017 | 570 | 1,007 | 563 | — |
| Supra right | 211 | 211 | 211 | 211 | — |
| Charger right | 32,338 | 365 | 32,109 | 157 | 156 |

On Charger, the one pixel lost at `(423,37)` is also the only one of
the 157 outside the joint 2×2 Swig footprint of the merge. With shared
G and bloom the no-Cabin and neither RGB8 values are `[231,228,220]`
and `[255,252,243]` with SMAA and both `[255,252,243]` without it.
All three pairs of AA controls have identical pre, Swig and bloom
stores. All 28 dual RGB10 responses remain in the 156.

Do not assume zero motion for a parked car. In the Lacetti
base/no-Cabin pair, 11 Swig pixels change outside the upper-left
2×2 input footprint (17 channels, maximum one RGB10 code). Their
full input words agree there, all alpha codes in each 3×3 are 3,
and in all 11 the pixel to the right changes. Keeping the same live
shader and common G and bloom, the count outside 2×2 is zero at
velocity scale `1e-8`, 11 at `0.05` and 19 at `0.1`. Only eight of
the original 11 recur at `0.1`. All are within 3×3. This tests
sensitivity to displacement; it does not measure individual vectors.

#### Remove the same exterior section under the candidate light

The held mod removes `#Cabin` on `x0_main_body` and `x1_main_body`.
It does not remove paint, glass or door `#Cabin` sections. Repeat
the omission on 10 and compare within 10, retaining the original
historical dual RGB10 sets. The occupied subset uses the real R16F
value 2. A change in the final column can occur without any local
change before exposure.

| View and subset | Pixels | Changed Day RGB | Changed pre RGB10 | Changed final RGB8 (peak) |
|---|---:|---:|---:|---:|
| Lacetti left, occupied | 527 | 6 | 0 | 37 (6) |
| Charger right, occupied | 28 | 0 | 0 | 1 (35) |
| Supra right, all dual | 211 | 0 | 138 | 127 (4) |

On Lacetti, 527 of 530 have opaque cockpit coverage. All 527 darken
in all three RGB10 channels from 05 to 10 at identical receiver
depth. The GPU reports 526 fully blocked and one with seven blocked
taps. All 4,215 blocked samples at 511 addresses match the painted
front-left door. Two addresses admit two triangles of that same
section. The remaining three dual pixels have no opaque coverage and
do not change between 05 and 10 before exposure. The 864 bright edge
pixels form a separate region and none changes RGB10 on omission
within 10.

On Charger, all 28 are `int_main / #Shiny Painted Metal` and all 224
comparisons are blocked by `x0_main_body / #Car Body Paint`. At the
four that did not react to the new shadow, the reconstructed normal
dot sun is negative (−0.565 to −0.408); the stored clamped term is
zero. The other 24 face the sun (0.691 to 0.730). The matched omission
controls explain why the old no-Cabin frame is not an unshadowed
ground truth for these surfaces. They do not replace the original
qualification test.

#### Charger: complete the four omission combinations

The fourth F1284 control removes only the opaque interior. It uses
the exact interior mod from the combined removal, with the original
exterior. The four meter values for intact, no body `#Cabin`, no
interior and neither are 43, 52, 54 and 85. Keep the 32,338 historical
final-image witnesses, but compare the local RGB10 before exposure.

| Response to removing body `#Cabin` | Interior removal changes RGB10 | Pixels |
|---|---|---:|
| Never | Never | 21,625 |
| With or without interior | Never | 10,079 |
| Never | With or without `#Cabin` | 351 |
| Only with interior absent | With or without `#Cabin` | 255 |
| With or without interior | Only with `#Cabin` absent | 28 |

The original order of removals detects the last 28 but misses the
other 255 conditional responses. All 283 are inside the independently
measured occupied region on 10. None of the 21,625 with neither
response in the earlier comparison responds in the reverse order.
These are colour equalities, not a way to identify triangle owners.

#### Charger: the final edge with matched post inputs

Compare **10 against 10**, with and without the body `#Cabin`
section. These are different runs from the historical three-image
threshold test. The complete Day and R16F ownership maps match.
At all 149,893 pixels marked occupied, every RGB10A2 word before
exposure matches. Outside that region 10,424 RGB and 9,389 alpha
codes change. Count a final difference above eight when any RGB8
channel changes by more than eight codes.

| Frame 180 inputs | Changed occupied Swig words | Changed occupied final pixels | Above eight |
|---|---:|---:|---:|
| Each run's own G and bloom | 9,934 | 13,538 | 7,236 |
| Both use intact G and bloom | 0 | 87 | 48 |
| Both use omitted G and bloom | 0 | 87 | 48 |
| Both use intact G and bloom, AA off | 0 | 87 | 48 |

Both donors and AA off give the same 48 locations. With intact G and
bloom, 10,649 Swig words change outside the occupied region. Exactly
87 occupied output pixels read one or more of these words through
the positive half-texel shift in `merge_uv`. The union of the changed
neighbours in those 2×2 footprints is 88 words, all outside. At
`(421,38)` only the centre is occupied. The three other samples turn
white on omission; even without AA the final RGB goes from `[21,18,18]`
to `[172,167,161]`. At `(416,43)`, the sole final response of the 28
above, RGB goes from `[44,42,42]` to `[61,61,61]` with or without AA.

Exchange just those 88 words before merge, retaining the recipient's
scene, coverage, adaptation history and common bloom. With AA off,
both directions recover the donor at **every occupied pixel**. With
SMAA, putting the intact neighbours into the omission does too. In
the opposite direction 40 of 87 differ from the donor, peak 34.
The isolated bright strip has different neighbours on its other side
than the complete omitted frame. The 48 above threshold still agree
as a set. Add one ring of neighbours to the input footprint and
transfer only changed words (176, all outside occupancy). With SMAA
the donor now matches at all 149,893 occupied pixels **both ways**.
No test here suppresses the production sampling offset.

Of the 87 occupied edge responses, 86 fall on the 255 conditional
sites found by reversing the omissions, and one on the 28 found
in the original order. Above eight the split is 47 and one. At all
255 the intact historical, no-Cabin, 05 and 10 local pre-exposure
RGB10 values agree. The historical qualification error on those 255
sites is 18,245 codes for the historical base and 18,246 for 10.
On the other 28 it is 897 and 1,109 respectively. Even setting the
candidate error to zero on all 283 could remove only 19,355 of the
85,083 excess codes, leaving 65,728 elsewhere. This bound applies to
changes confined to those output pixels, not to an upstream change
that also affects metering or other pixels.

#### Supra: isolate the shadow of the removed section

On Supra, 210 of the 211 are occupied. Removing the main-body
`#Cabin` section from the model also removes a **shadow caster**.
To distinguish the two effects, use the normal frame and omit the
section only in the exterior D32 pass. Check all 328 ordered source
triangles, the bound vertex range and the unique instance in that
pass. The equal shader control restores all six stores. The omission
restores the depth immediately before the draw, keeps ownership and
Day byte-identical and reproduces the separate mod run at **every
one of 230,400 RGB10A2 words**. The shadow alone explains all 138
responses inside the original region and all 8,755 across the image.
The largest RGB10 increase is 19 and no channel decreases.

The draw writes 463,464 depth texels. Of the 82,679 whose value
survives to the end of the pass, 82,674 change on omission. The
per-texel maximum of the original post-draw depth and the final
omitted depth recovers the normal final map exactly. Every changed
pixel has opaque cockpit endpoints and at least one blocked GPU
sample at a changed address. Of 70,040 comparisons, 61,324 are such
samples. Reprojection agrees with 70,039 GPU results. At `(634,240)`,
tap 3, the CPU projects 0.000283 mm behind the blocker at `(1902,863)`
while the GPU reports lit. Keep that bit; the projected depth rounds
to the stored D32 value. No depth tolerance enters the image join.

When checking a shadow roster, identify the layer **and its lifetime**.
The Charger frame contains two layer-zero passes in the same texture.
The driver writes at event 1451, but the complete 2048² D32 layer is
zero again at 4897. The driver writes again at 4917. The final depth
at 4975 matches the Day read at 7211 byte for byte. Counting the whole
frame yields 34 draws; counting the surviving pass yields 33, matching
the predicted six door sections, 26 interior sections and one driver.
The Lacetti forward view independently shows the same reuse. The
effective variant rosters match 47/47 Supra, 46/46 Lacetti and 33/33
Charger, including culling and all 16 door normal streams. Only the
Supra expectation is tied to native captures.

#### Separating chase and Charger postprocessing effects

**Same-revision check, F1492.** A clean build and the combined
cockpit candidate (batch06) rendered the same 640×360 chase PNG
byte for byte. Both differ from the historical 05 reference in
68,499 pixels. The warmup transitions were at frames 1/17/33/44
in both, with pipeline counts 0/435/633/652 and 0/470/688/707.
The same-revision forward view with mirrors differed in 120,097
pixels (RGB8 MAE 7.680). The historical gate still fails. These
are diagnostic captures from a build that missed one tachometer.

After fixing the nested tachometer, batch07 repeated both arms on
`58ede95a2`. All four PNGs match their respective batch06 files.
The clean and candidate chase views again match each other. Both
historical camera comparisons still fail.

Batch08 repeated the same comparison on `62617f144` with inward
returns enabled. Both clean images and both candidate images are
byte-identical to their batch07 counterparts. At the same recorded
pose, clean versus candidate differs at 120,097 of 230,400 forward
pixels and zero chase pixels. The two chase images both differ
from the older reference at 68,499 pixels. The fixed chase
comparison therefore still fails, but that difference is already
present in the unmodified build.

Batch12 repeated both arms on `926f7deca` with the LCD material,
the drawn-pose audit and the updated scene loader. The 640×360
Donington chase PNG again matches the clean build byte for byte.
Both differ from 05 at 118,226 pixels. At the same start and pose
as batch08 the clean chase image changed at 83,473 pixels, exactly
as in the candidate. The forward mirror view changes at 116,909
pixels between the two batch12 arms (RGB8 MAE 7.557). Compare
the cockpit against the native client separately: the old camera
equality check is negative for **both** arms.

The batch12 chase transition also fails the historical comparison.
With and without the pipeline trace, all 128 bloom updates reproduce
from their own inputs, the `history.bin` files are identical and
the final PNG matches the clean chase image. The warmup transitions
are still at frames 1/17/33/44; the pipeline counts are now
0/471/690/711. Against 05 both runs differ by 1,008 bloom samples,
381 meter samples and zero adaptation samples. The intermediate
buffers are not interchangeable: the two AO comparisons against 05
differ by nine in their counts.

The six matched side views (Charger, Lacetti and Supra, left and
right at tick 150) were also rendered without the diagnostic layer.
All six candidate PNGs and warmup schedules match their instrumented
counterparts exactly. In the 4,283-pixel upper region of the right
Charger view the clean build has 4,202 bright pixels and the candidate
has one. Median Y′ falls from 247.84 to 16.14. The 159-pixel wedge
has zero bright pixels in **both** builds here. The earlier 79 to
zero change used build 10 as the reference. All six candidate Day
and ownership buffers match batch08.

**Fixed no-Cabin witnesses on the same base.** The following sums
are absolute RGB8 differences from the historical no-Cabin image,
over the complete historical masks. The two right columns use the
same tick, camera and code base. The last column also matches the
separate `variants` render byte for byte.

| View | Pixels | Historical base | Clean `926f7deca` | Batch12 |
|---|---:|---:|---:|---:|
| Lacetti left | 1,017 | 244,051 | 280,460 | 279,244 |
| Supra right | 211 | 5,700 | 5,711 | 87 |
| Charger right | 32,338 | 7,614,904 | 7,555,417 | 9,045,824 |

Lacetti improves by 1,216 on its own base but remains worse than
the historical base. Of the 1,490,407 increase for Charger, 1,057,675
falls on the 2,383 coordinates previously classified as metal over
distant background in batch06. Their median Y′ changes from 215.43
to 16.36. The other 29,955 account for 432,732. This is a fixed
coordinate comparison, not a new depth classification. The historical
test still fails on Lacetti and Charger. None of the three opening
masks has a bright pixel in the candidate.

**Same-source history.** The clean PR112 build also fails the
tick-240 moving-camera check (55,865 samples, P99 0.510601 px).
The six metadata lines through the inverse camera matrix are equal
between builds. The raw fields are not: 2,697 X, 2,759 Y and 2,791
depth entries differ. Equal motion of the reported body is not
proof that all visible surfaces moved identically.

The clean and candidate chase runs enter the same phases at frames
1/17/33/44. In each of two comparisons (plain and pipeline trace),
128 history records, meter and adaptation match. Each recursive
bloom is reproducible. Comparing the builds in plain mode, 4,858
pre-Type2 pixel-frames differ through frame 31, and 60 bloom
pixel-frames through frame 33. With tracing the counts are 12,534
and 108, through frames 32 and 35. Comparing trace against plain
*within* a build also changes intermediate inputs. The final bloom
and PNG agree. Keep the two histories separate.

At frames 16–19 both world maps match exactly in both comparisons.
The first (car) map differs in 33,248 / 32,649 / 32,982 / 40,296
texels in each comparison. The candidate has six fewer entries in
the cascade census in each frame, with the same 3,402-entry dip on
frame 18. During warmup hidden meshes can be made visible. This
interior has three glass and three mirror draws now excluded from
casting; the count alone cannot identify the winning draws.
SSAO differs by 0 bytes in plain mode and 12 on frame 16 with
tracing. The clean build's own trace/plain comparison has that
same count. Do not equate exact final images with identical warmup.

**Lacetti left view.** The historical comparison against a frame
without Cabin has 1,017 samples. RGB8 absolute-error sums for base,
10 and batch07 are 244,051 / 241,844 / 252,474. On frame 180 only,
give the candidate the base exposure G, both G and bloom, or just
bloom. The errors become 252,162 / 252,666 / 252,908 respectively.
Previous 179 records, current pre-Type2 and ownership remain exact.
The +8,423 excess decomposes into +8,615 with shared post inputs,
−504 from bloom and +312 from G. The two post inputs together
slightly reduce the excess.

Ownership changes at none of the 1,017 sites between 10 and batch07.
At 527 occupied sites responding locally to both historical removals,
the candidate improves on the base by 2,565. The other three dual
sites cost 26. The largest increase is +8,685 at 349 fallback sites
that responded only to the historical Cabin removal. These are
historical screen addresses, not a proof of which geometry is now
visible. None of the 281 opening samples is bright in any arm.

At the two recorded view and model transforms, project the indexed
front-facing Cabin triangles again. For each of the 349 addresses
compare the winning receiver depth to that projection (1 mm), and
measure the change in receiver depth between captures. Keep all sites:

| Class | Sites | Error change vs base | Error change vs 10 |
|---|---:|---:|---:|
| Depth change ≤1 cm, front trim in both | 273 | +3,846 | +3,718 |
| Depth change ≤1 cm, other receivers | 48 | +1,357 | +1,125 |
| Depth change >1 cm | 28 | +3,482 | +3,356 |

All 28 large depth changes land on the authored front of the main
body's Cabin section in batch07. In 27 cases a projected triangle
edge crosses the sample centre. Each new centre lies within 0.244 px
of an edge; the largest measured vertex displacement on these
triangles in view space is 0.183 mm. Ten prior samples had clear
depth. At (333,130) the old analytical projection is already inside
by 0.00371 px, while the stored depth disagrees. The post-vertex
check below resolves this discrepancy. The other 273 front-trim sites have median pre-Type2
Y′ change −2.00 in RGB10 units. The same-frame lining toggle changed
no Lacetti depth or colour. The edge result does not explain the
remaining colour changes, and no subset is removed from the gate.

**Matched omissions.** Run the same Cabin removal on 07 at the
same view, warmup and screenshot frame as its normal arm. Compare
the pre-Type2 response with the response to removal on 10. The
ownership image stays bit-identical in each pair on all three cars.
On Lacetti, 347/457 fallback sites and 0/560 occupied sites respond
before Type2. All 527 occupied historical dual responders are in
that second group. Removing the section also removes a shadow
caster: the response alone does not establish a visible draw.

| Responds to removal | All 1,017 | Error change vs base | Of the 349 | Error change vs base |
|---|---:|---:|---:|---:|
| Both 10 and 07 | 335 | +8,040 | 333 | +8,017 |
| Only 10 | 17 | +671 | 16 | +668 |
| Only 07 | 12 | +799 | 0 | 0 |
| Neither | 653 | −1,087 | 0 | 0 |

All 273 steady trim sites and all 28 depth jumps respond in both
builds. Of the 48 other steady receivers, 32 respond twice and 16
only on 10. No lost responder in the 349 matches current front trim.
The original no-Cabin comparison and the new removal test use
different reference images; their absolute errors are not interchangeable.

**Actual raster coverage.** The colour draws at events 3949 (10)
and 4055 (07) use the same 2,112 indices, `grid_cabin_basic` and
back-face culling. In 07 draw 4049 binds the same mesh and has the
same indexed clip positions but culls the front faces for the
lining. Compare the front draws at all 28 depth jumps. With the
post-vertex clip positions, the centre at (333,130) in 10 is only
0.000279 px inside triangle 282. Both captures used the RTX 4070,
driver 621.47. It reports eight subpixel bits. Rounding viewport
vertices to 1/256 px puts that centre **0.000680 px outside** in
10 and **0.222954 px inside** in 07. No cross product at these
centres is zero. This predicts all 56 stored depth decisions: zero
old hits, 28 new hits. The before/after scene stores independently
show zero and 28 front writes. Pixel history at (333,130) changes
from an opaque background and merge to Cabin primitive 282.

All 273 steady trim sites start with equal linear scene colours
before the front draw. That draw writes all of them in both cases.
Of those, 269 differ immediately after it, with a median linear
luma change of −0.000426 over all 273. The 259 with identical Day
codes include 255 differing colours. No later draw changes any of
the 273 sites before the Type2 encoder. The 48 other steady sites
have no writes from this front draw in either frame.

**What changed on the 273 front samples?** Replay the recorded
fragment program at each pose and expose the sampled diffuse value,
incident light and the three direct-light inputs separately. Check
the original linear scene immediately after the draw and before the
encoder, and the original packed pre-Type2 store, after removing each
replacement. Both controls and all restorations match byte for byte.

All 273 normals face away from the sun in both frames (dot product
−0.8633 to −0.8496). Forcing the sun to zero changes no sample.
Incident RGB matches in all 819 half-float components. The filtered
diffuse value changes at exactly the 269 sites whose colour changed,
in all three channels. This includes 255 of 259 sites with the same
Day code. The median change in filtered diffuse luma is −0.00520.

Allow one representable half-float step on either side of each
recorded input and output. Applying the sRGB transfer to the product
of the two input intervals accounts for all 1,638 linear components
in the two stores. Substituting the other frame's filtered diffuse
interval rules out the observed colour at 268 of 269 changed sites
in 10 and all 269 in 07. This isolates the difference to the diffuse
sample, before exposure, bloom or antialiasing.

**Same atlas, different sampling positions.** Both front draws
bind identical indexed UVs and the same ten BC1 levels, starting at
512×512. The 11 high-resolution Lacetti packages contain three
distinct Cabin chains. Six packages match the bound chain, so the
texture alone cannot identify the livery. At both poses the 273
samples use the same two triangles: 261 on primitive 282 and 12 on
284. Read the actual phase-corrected UVs in two replay passes. The
projection of the submitted vertices at integer pixel coordinates
agrees within 0.000454 texel in both frames; using half-integer
coordinates misses by at least 0.0451 texel.

The measured displacement is 0.01745–0.02190 texel, median 0.02142.
The predicted displacement is within 0.000587 texel at every site.
Decode the bound base level and bilinearly sample the projected UVs,
rounding the weights to 1/256. On the 819 RGB changes this predicts
every sign, including the 12 unchanged components. Mean absolute
error in the change is 0.0419 of an RGB8 code, versus 1.3028 for
unchanged sampling positions. The largest error in the change is
0.374 code. The absolute samples can still miss by 2.268 codes.
This explains the small shift on the steady trim without claiming
an exact software match to the hardware BC1 filter.

**The remaining 48 receivers.** In both captures all 48 pixels have
the packed attachment's activity bit set. After the seed, only the
indexed windscreen draw changes their packed RGB (6197 in 10, 6331
in 07). Both draws use the same indexed geometry. This includes all
32 persistent and 16 lost responses to the separate Cabin omission.
The merge gives the observed linear colour within one half-float
step; no later draw changes it. The packed RGB matches the pre-Type2
RGB10 at all 48 sites in each frame. Median luma change is +27.54
RGB10 codes after the windscreen, versus zero between the two
pre-merge scene colours encoded to RGB10.

The captured 10 shader outputs the general lit colour. The 07
shader also has the authored windscreen path introduced upstream
in `96a643715`. To isolate it, keep the 07 pose, draw, textures,
lighting, and blend state fixed. At the final material selection
substitute the already computed general RGB, alpha, or both. The
control and each restored replay reproduce the complete original
packed and pre-Type2 targets.

| 07 pane output | Changed vs live 07, of 48 | MAE vs 10 (RGB10) | Median ΔY′ vs 10 (RGB10) |
|---|---:|---:|---:|
| Authored | 0 | 28.285 | +27.54 |
| General alpha only | 0 | 28.285 | +27.54 |
| General RGB only | 48 | 1.917 | 0 |
| General RGB and alpha | 48 | 1.917 | 0 |

General RGB alone matches the full substitution at all 48 sites.
Alpha alone does affect 5,013 pre-Type2 pixels elsewhere. Forcing
the general material's directional shadow result to zero or one
changes no pre-Type2 word with the authored output selected. The
historical omission mask therefore includes an upstream colour
change on glass. It does not measure visible trim alone. Keep the
authored path and the original negative comparison.

**Charger right view.** The new receiver depth is within 1 mm of
the projected panel at all 5,905 former distant paint sites, 245
near paint sites, 280 additional structural sites and 194 trim
sites previously hidden by the driver. This includes the 4,283
upper-band and 159 wedge sites. The posed ownership pass and the
visible driver's draw agree on all 5,214 indexed clip positions.
Fourteen of the 5,905 final pixels are still bright, one in the
upper band, but all fourteen have near body depth. The strict
zero-bright screen check fails.

A separate line of pinholes remains. A full-frame search for a
background pixel between vertical neighbours covered by exterior
triangles found 70 such pixels with no opaque shell hit. All 70
kept the old distant depth. Each lies between the projected fold
of a two-triangle edge and an open edge of the same painted door
mesh. The projected separation is 0.018–0.549 px, median 0.471.
This is distinct from the 14 bright pixels on covered surfaces.

**Why the historical score gets worse.** Keep all 32,338 sites and
the original no-Cabin target. Compare the historical base with the
batch06 diagnostic at the same pose. For each pixel sum the change
in absolute error over RGB8, so positive means worse. The two
rightmost interventions below restore the candidate's own bloom,
then its own adaptation G, on frame 180. The first column of changes
uses the base's G and bloom for both images. It still includes local
colour, neighbour filtering and AA. No scene colour was fitted.

| Region | Sites | Shared G and bloom | Restore bloom | Restore G | Total |
|---|---:|---:|---:|---:|---:|
| Distant background replaced by inward paint | 2,383 | +975,235 | +88,773 | −1,746 | +1,062,262 |
| All other witnesses | 29,955 | −89,595 | +98,010 | +349,769 | +358,184 |
| Original mask | 32,338 | +885,640 | +186,783 | +348,023 | +1,420,446 |

With the interventions in the opposite order, G contributes +347,900
and bloom +186,906. In the first row, 2,381 sites had no local RGB10
response to either historical removal. The remaining two responded
only to removing the interior. None of the 2,383 responded to both.
The historical MAE still rises from 78.492836 to 93.134496. The
separate opening check still has zero bright sites out of 10,251.

Both removal orders identify 283 conditional sites in total (28 and
255 above). All 283 remain marked occupied. Comparing 10 to batch06,
camera depth moves by at most 3.683 µm and all Day values agree.
Pre-Type2 RGB10 agrees at 282. At (455,4) it goes from (24,26,24) to
(25,26,25); both base and batch06 produce (13,10,10) at the output.

With G and bloom shared, 569 of the 32,338 final pixels differ even
though none of their four Swig inputs changed. This includes 388
outside the changed pre-Type2 footprint plus one neighbour ring.
Re-rendering with AA off, keeping each arm's pre-Type2, Swig and
bloom bytes identical to its own SMAA run, removes all 569. The
same test on the full frame leaves zero changes outside the merge
footprint (870 with SMAA). These interventions explain the spatial
reach of the differences; they do not relax the qualification gate.

**Testing an inward return at the fold.** The two contours start
at the same vertex. On the first six following pairs the displacement
is identical: (−6.676, 3.254, −0.087) mm, to the precision shown.
The offset then tapers. This repeated translation is evidence for an
extruded lip. It is not a constant to use when loading other meshes.

The first trial paired nearby edges without requiring a shared
endpoint. It missed four openings and won 54 unrelated depths.
Following two connected contours from a common endpoint instead
closed all 70 but also put triangles in front of 29 near Soarer
pixels. Those edges had no repeated translation. Compare inverse
depth in the same units: the initial Soarer screen omitted the
near-plane factor and incorrectly reported two trim overlaps.

The next trial welds exact positions within one opaque draw, so a
normal or UV split alone cannot create a hole. From a shared endpoint
it follows an open edge beside a two-face edge, rejecting existing
diagonals, ambiguous branches and wide separations. It requires
two consecutive translated edges within float rounding. It uses
the original points, reverses the boundary winding and submits the
inward face with the panel's cockpit visibility and dent bind.
The strip uses the same opaque-interior priority as the rest of the
lining. The algorithm has no screen, camera or vehicle parameters.

Offline, 20 sections including inactive and combined draws matched
across six of 44 high banks, scanning both LODs. In the 320×180
active draw screen, only four views changed. All 72 samples were
single-pixel gaps between opaque neighbours (22 at the authored
FOV and 14 at +10°, at each LOD). Against the 640×360 Charger
receiver the predicted new depths cover exactly 70 sites,
1.056–1.148 m from the camera, with no additional winners.
The five registered 640×360 wide views predict no new triangles.
The matched receiver test below checks the raster result separately
from deformation.

In batch08 the installed-mesh test finds 30/28 triangles per
Charger door at the two colour levels, 26/18 on the GTO body and
none on the Soarer body. A separate deformation test projects the
strip and its parent through a nonuniform dent and a reset. These
checks cover mesh construction and motion, not raster coverage.

The original comparison to build 10 stopped again at the model
matrix check. Comparing 07 and 08 instead, all five registered
wide views have identical camera and indexed poses, body and shell
rosters, receiver D32, packed body depth, shell depth, Day, ownership,
pre-Type2 words and final PNGs. This checks the prediction of no
extra coverage in these controls, independently of the Charger view.
All nine live 07/08 fixture pairs, including the other four without
depth readbacks, also match byte for byte in the captured stream and
PNG. Warmup phases and all recorded regions match.

The original open-background count of 28,812 includes all 70
pinholes. In both batches 06 and 07, all 28,812 remain distant
and unoccupied. In 08, the 70 predicted points move to the
folded edge, all within 1 mm of the predicted depth. None of the
other 28,742 points becomes occupied or closer. The entire
640×360 receiver changes at exactly those 70 addresses. Both
lighting depth maps, Day and ownership match 07. The same
comparison for Lacetti left, Supra right and the five wide views
finds no depth changes at all. Across these eight comparisons,
41,712 indexed driver positions match between the ownership
and colour draws.

On the slit the median Y′ falls from 104.23 to 23.36 and the
number of bright points from 17 to zero. The separate bright
sample on the upper band is still on metal, 6.08 pixels away.
The original upper-band brightness check therefore still fails.
All 368 final pixel changes between 07 and 08 are on the slit
or one of its eight neighbours. A single additional pre-Type2
change elsewhere (green 449 to 448 at 602,131) does not survive
to the final image. Of the original 32,338 Charger witnesses,
26 are on the slit. Their absolute error against the no-Cabin
reference increases by 7,146 RGB8 codes, the remaining 32,312
by 6,974. Keep the negative result (MAE 93.2800) alongside the
depth measurement. The fallback still has zero bright points in
the 10,251-point opening.

The two equality failures have different causes. In the Donington
chase view, builds 07, 08 and 10 give the same PNG. Relative to 05,
all 26 differing pixels are in the sky above the start lights. Each
changed channel increases by one code. At the same pose, disabling
only bloom makes the two final 05/10 PNGs identical. Disabling only
SMAA leaves every one of the 26 differences intact. This is a result
at the output of the pipeline. Two matched GPU captures narrow it to
one red code in **incoming bloom history**, not a changed shadow in
the current frame.

The 05 and 10 captures reproduce their respective original PNGs
byte for byte. Of 15 paired stores, 11 are identical: Day, linear
scene, unexposed RGB10, quarter-resolution scene, meter, bright,
horizontal blur, medium and large bloom, adaptation and Swig.
The first difference is the previous 80×45 history at (36,14):
(4,5,8) in 05 and (5,5,8) in 10. The next history retains exactly
that one difference. Merge and screenshot transfer differ at the
same 26 sites, all within that texel's 16×16 bilinear footprint.

For red at this texel the two current inputs are 21 and 10 in both
captures. The unrounded current value is
`21 × 0.0779 + 10 × 0.3377 = 5.0129`. At 0.5 history weight the
two mixed values are 4.50645 and 5.00645. The shader truncates to
a 12-bit bucket **before** converting to UNORM8, so these become 4
and 5 respectively. They are the only two fixed points among all
256 possible previous codes with these inputs. Simply waiting more
frames with constant inputs need not make the histories converge.
The calculation reproduces all 10,800 RGB components per capture
and, with only the previous history exchanged in the calculation,
reproduces the opposite store exactly.

With just `GRID_PIPELINE_WARMUP=0`, the builds produce identical chase
PNGs with bloom and SMAA enabled. Both ordinary captures had completed
warmup at frame 44. Skipping warmup also changes 27,174 pixels within
05 and 27,169 within 10 compared with each build's normal output. This
is a startup dependency, not a reason to disable warmup.
See the [matched captures](../log/F1541.md).

**When the residual starts.** The [covered-frame readbacks](../log/F1543.md)
recorded application frames 1–128 in both builds. Both final PNGs
matched the corresponding ordinary capture byte for byte. The first
unexposed RGB10 difference is one red code at (356,204) on frame 2.
The first quarter-size difference is on frame 5. The first three
bloom history differences appear on frame 7 and disappear on frame 8.
None of these is the persistent red difference at (36,14). In a
repeat with RenderDoc, 05's frame-7 RGB10 matched the original 10
instead of the original 05. The transient split cannot be attributed
to the cockpit change from this pair.

| Frame 17 at (36,14), red | 05 | 10 |
|---|---:|---:|
| Previous history | 4 | 4 |
| Medium / large | 21 / 10 | 22 / 10 |
| Mixed, in code units | 4.50645 | 4.54540 |
| Truncated bucket | 72 | 73 |
| Stored history | 4 | 5 |

This is the first split at that address. The five differing red
bright-pass inputs to its blur are on rows 17 and 18, on and below
the red sign to the left of the start lights. At column 36 the horizontal results on those rows are
90 and 10 in 05, 101 and 12 in 10. The vertical filter turns this
into the one-code medium difference. In the calculated 32 combinations
of these five input codes, the history reaches 5 exactly when at least
two of the three inputs at (34–36,17) take their values from 10.
Frame 17 is also the logged transition to Dither; the coincidence alone does not establish a
specific shader or visibility change as its cause.

From frame 24 through 128 only this red component differs in the
history. From frame 33 all measured non-history inputs agree. In a
recursive calculation from the GPU inputs, swapping **only** the
frame-17 medium red code switches the residual for all 112 remaining
samples including frame 17, without changing any other component.
With both repeats included the unmodified calculation matches all
5,529,600 measured components. In the repeated pair the first history
difference of any kind is on frame 17. On that frame both builds
repeat their own six non-history texture stores byte for byte,
despite differences elsewhere during warmup. In all four runs,
the measured red at (36,14) holds its frame-17 value through 128.
Zeroing the history at frame 33 instead would still alter 740 of
3,600 bloom texels per build on frame 128. These are calculations,
not GPU interventions or a passing external-camera comparison.

**Geometry at the three bright inputs.** Their 48 full-resolution
sample centres lie on the red sign, not on the lamps. In each
frame-17 trace three opaque indexed draws have the same four local
positions. Their forward instances also have bit-identical sets of
post-vertex clip coordinates across all six draws, including depth.
Each covers all 48 samples, inside a projected rectangle from
(266.03,129.69) to (293.53,143.47). The other instance is behind
the camera. These are coincident surfaces during covered warmup,
when `pipeline_warmup::step` temporarily makes hidden meshes visible.

RenderDoc replays of the same capture do not consistently assign
the same geometry to an indirect event number. Even the completed
05 scene at the encoder reproduced all 48 live RGB10 values in
only one of three consecutive replays; 10 did so in three of three.
That rules out naming a unique winning draw from a replay event ID.
Matching all four local corners and the two oriented triangles
against the authored object library gives three draws: levels 0,
1 and 2 of the same starting-light assembly. All three reference
the **same material**. At a given corner they agree on position,
normal and U. Their half-precision V coordinates differ by up to
0.002930 on one edge and 0.004852 on the opposite edge. That gives
a testable colour difference even with identical clip positions.
In an instrumented 10, limit those six instances to one level for
frame 17 only. With all levels present, both runs match **48/48**
RGB10 triplets from level 0, 1/48 from level 1 and 2/48 from level 2.
Removing level 0 gives all 48 from level 1. Removing either of the
others still gives all 48 from level 0. Red bright-pass triplets are
122/226/191, 125/230/196 and 120/222/187 respectively when isolated.
Each one-frame intervention preserves the reference 10 PNG and the
4→5 history transition. Removing all three levels throughout covered
frames 2–32 instead gives 35/0/0 and 4→4, changing the PNG.

The original 05 triplet is 99/199/174. At 45 of the 48 full-resolution
sites at least one 05 channel is below **every** isolated 10 level.
None is above the maximum. This holds both for single-frame isolation
and for isolation throughout frames 2–32. So choosing another one of
10's three levels alone cannot recover the input to 05's history.
Full-screen RGB10 changes extend far beyond the sign and reverse
direction on frame 18. Check the light inputs across the phase change
before interpreting a visibility intervention as a fix.

The recovered 05 diagnostic completes the paired experiment: eight
conditions on each build, 2,048 rows and 22,118,400 independently
recomputed history channels. Isolating level 1 for frame 17 keeps the
26-pixel difference. Isolating 0 or 2 for that frame gives identical
final images. Holding **any** one level throughout covered frames
2–32 also gives identical final images, but the level-1 pair still
differs at the critical red sample on frame 17. Its 05 history
subsequently reaches 5. The original 05 and its repeat match none of
the three isolated 05 levels at all 48 samples at the transition.
Agreement after the history has settled is not proof of a draw winner.

**Shadow proxy timing.** The pipeline census finds the transition on
different frames. Both builds report `Dither` at 17. On that frame 05
still has 4,508 ordinary ornament casters, 3,931 in the light lists.
In 10 the corresponding counts are already 400/400. Each build drops
3,402 distinct entities from the union of the cascade lists for one
frame, on 17 in 10 and 18 in 05. The next frame recovers those counts.
The bright pulse moves with the drop. `ornament_lod::shadow_proxies`
reads `Warmup` and `pipeline_warmup::step` changes it. Both run after
`ornament_lod::select` and before visibility propagation, with no
explicit order relative to one another.

Separate live D32 reads corroborate the timing. World layers 1 and 2
are identical between builds at frames 16 and 19. At 17 they differ
at 981,750 and 511,112 texels, at 18 at 981,749 and 511,111. Layer 0
differs on all four frames. Full-screen SSAO matches throughout. This
repeat gives the same history split and final images, but not identical
frame-17 colours: 05 has 102/201/176 at the three bright inputs rather
than 99/199/174. The direct order intervention below tests the
timing separately from this colour variation.

**Changing the D32 input only.** Exchange one or both complete world
layers between the two historical binaries on frame 17, after the
shadow draw and before sampling. The depth copied out before the write
matches the target, and the readback after sampling matches the donor.
For all six runs the other world layers and frames (16–19), focus
layer 0 and SSAO match the target. Each keeps its own normal warm-up
phases and all 128 recorded history rows.

| Target ← donor | Layer(s) | Medium / stored red at (36,14) | Original 26 sites equal donor | Other changed final pixels |
|---|---|---:|---:|---:|
| 05 ← 10 | 1 or 1+2 | 22 / 5 | 26 | 0 |
| 05 ← 10 | 2 | 21 / 4 | 0 | 0 |
| 10 ← 05 | 1 or 1+2 | 21 / 4 | 26 | 43 |
| 10 ← 05 | 2 | 22 / 5 | 0 | 0 |

Layer **1** alone switches the full remaining 112-sample sequence
of this channel in both directions. The additional 43 pixels are
associated with a second history difference, red at (28,22). There
the normal large input reaches 3 exactly once during the transition,
on 17 in 10 and 18 in 05. With 05's layer 1 on 17 and 10's on 18
the large input is 2 on both frames. Medium stays 3 and the stored
red never moves from 0 to 1. This is a consequence of combining the
two frames without the pulse, not part of the original 26-pixel
difference. In the other direction the pulse occurs twice.

Exchanging **only layer 1 on both 17 and 18** reproduces the donor's
entire final PNG and final bloom texture byte for byte both ways.
The red histories at both sites match the donor for frames 17–128.
Meter and adaptation match the donor for all 128 frames. The whole
pre-Type2 store still differs from the donor on 24 frames in the 05
target and 23 in 10; the whole bloom texture differs on 25 and 19
frames respectively. This establishes sufficiency for this final
image without changing exposure, history or the warm-up schedule.

Disabling only `shadow_cull::cull` restores 962 of the 3,402 missing
list entries on the transition frame. It changes **zero** D32 or SSAO
samples in either build over frames 16–19. The phases, persistent
red code and final PNG all repeat. List membership does not establish
a draw. Relative to the other build at each pulse, all changed
reverse-depth texels move farther from the light: 60,373 become clear
in layer 1 and 10,281 in layer 2, on both frames. None move nearer.

The new proxy starts with bounds and a transform, but it does not
start with the warm-up's `NoFrustumCulling` marker. `step` can only
add that marker after the deferred spawn is visible to its query.
Bevy 0.19.1 also tests the bounds in `check_dir_light_mesh_visibility`
before the optional receiver cull. In both census runs, six new shadow
pipelines with tagged layer-29 users appear in render cleanup on
frame 18 in 10, 19 in 05; each reports ready one cleanup later.
`specialize_shadows` retries missing material or instance data, and
`queue_shadows` needs a cache entry for this specific view and entity.
These traces do not distinguish a pending material from a pipeline
miss at an individual draw.

#### Chase: read the same warm-up phase

The order alone switches the final image. In one executable with
the cockpit changes, order `shadow_proxies` before or after `step`
without introducing a deferred-command flush. The two orders preserve
the phase changes at 1, 17, 33 and 44. Each repeats with tracing both
off and on.

| First system | Proxy spawn | Cascade union at 17 / 18 | Last red at (36,14) / (28,22) | Exact PNG and last bloom |
|---|---:|---:|---:|---|
| `shadow_proxies` | 18 | 15,909 / 12,507 | 4 / 1 | 05 |
| `step` | 17 | 12,507 / 15,909 | 5 / 1 | 10 |

World layers 1 and 2 at 16–19 and the full meter and adaptation
sequences match the corresponding reference in all four runs. The
focus layer stays with 10 in either order. The entire pre-Type2
sequence need not match: the last observed differences occur no
later than frame 32. The 26 changed final pixels have a maximum
channel difference of one.

`select` reads the phase before `step`; the latter also applies
mesh ranges for the old phase before it advances. Order the proxy
selection with those readers, before `AdvanceWarmup`. This keeps
shadow and colour selection on the same phase at both boundaries.
No new frame counter, history reset or special case for a route is
needed. This addresses order dependence; it does not eliminate the
first-frame shadow loss in the historical warm-up.

#### Chase: first-frame shadow loss

In a second executable, separate two causes of that loss. All 4,108
new proxies inherit visibility on their first frame. Ordinarily only
706 make the light lists, and none of their 281 new materials has an
`Added` message yet. On the next frame all 4,108 are listed and their
materials have been announced. Compare three interventions at spawn
with advancing first. The early-message experiment sends an additional
announcement; the normal 281 messages still arrive on the next frame.

| At spawn on 17 | Proxies listed | Materials announced | Layer 1 texels matching stable / pulse / neither |
|---|---:|---:|---:|
| Normal | 706 | 0 | 0 / 981,750 / 0 |
| `NoFrustumCulling` | 4,108 | 0 | 0 / 981,750 / 0 |
| Early `Added` | 706 | 281 | 754,820 / 222,858 / 4,072 |
| Both | 4,108 | 281 | 981,750 / 0 / 0 |

Both interventions together reproduce stable depth in all 511,112
affected layer 2 texels as well. Neither world layer changes elsewhere
on that frame. With the opposite order and both interventions at 18,
98,358 layer 1 and 31,769 layer 2 texels match neither state, with
one further change outside the layer 1 support. Equal final images
do not establish equal depth maps.

All three early-announcement runs give the same no-pulse final image
as the earlier single-frame layer-1 exchange into 10: red 4 / 0,
43 changed pixels against 05 and 69 against 10. Bounds alone keep
the normal 10 result. The ordinary read-first control reproduces
05 again. This separates list membership from material publication
and explains why silently removing the pulse would change the
historical camera comparison. Neither intervention is a default.

#### Charger: 05 and 10

For the Charger, count changed **05 vs 10** pixels inside the original
32,338-pixel overlap. Group the sites by the shortest distance to any
changed pre-Type2 RGB10 pixel in the normal pair, counting a diagonal
as one step. Keep that partition fixed for both switch tests.

| Distance | Normal | No bloom | No SMAA |
|---|---:|---:|---:|
| 0 | 59 | 67 | 61 |
| 1 | 74 | 85 | 72 |
| 2 or more | 47 | 61 | 0 |
| Total | 180 | 213 | 133 |

With SMAA off, all 47 distant differences disappear. In all three
pairs, **zero** of the 9,907 overlapping opening pixels differ.
Neither switch removes the change at (354,45), on painted cockpit
metal. Pixel history identifies the same triangle and depth, but its
pre-Type2 RGB10 changes from (113,102,81) to (20,22,28). At (417,45)
the sky and alpha-blend outputs instead agree in the two histories.
There the final RGB8 changes from (246,244,241) to (223,220,218)
with SMAA and stays at (246,244,241) in both images without it.
Thus an edge difference after SMAA is not by itself a witness to an
incorrect shadow receiver. The original, full-effects comparisons
still fail. See the [paired controls](../log/F1548.md).

**What casts the Charger shadow?** Of 87 pixels with different RGB10
in the overlap, 27 reproduce both the black and white endpoints when
the cockpit shader is replaced. All 216 comparison bits at those
sites report shadow and agree with D32 at the actual GPU addresses.
Reprojecting the indexed exterior into those addresses gives a
single matching triangle within 1 mm for 215 samples; one sample
admits two. All candidates belong to the same painted main body.
Substituting the old Day visibility in the diffuse calculation
reconstructs 80/81 old RGB10 components within one code, with a
maximum error below 1.02 codes. This uses the sun measured at the
metal draw for the three door sites as well.

The other 60 sites have zero response to the black/white sweep.
The table uses **10's last RGB-changing draw** at each of the 87
sites. Every last colour re-encodes to its saved RGB10. The final
column sums changes in absolute RGB8 error against the diagnostic
no-cabin image, before division by 97,014. Positive means farther
from that image, not necessarily farther from native lighting.

| Last observed draw | Changed RGB10 sites | Also changed at output | Error sum change |
|---|---:|---:|---:|
| `int_main`, shiny painted metal | 24 | 24 | +941 |
| `int_door_fr`, matt | 3 | 2 | −6 |
| Exterior paint, right mirror geometry | 7 | 7 | +67 |
| Exterior paint, right rear door geometry | 6 | 4 | −20 |
| Lamp merge | 47 | 22 | +37 |
| Total | 87 | 59 | +1,019 |

The exterior triangles also exist in the combined `x0_MPN` geometry.
The component matches preserve the GPU primitive indices. Event 10596
reads `lamp RGB10A2` and `lamp touch mask`. Its 47 sites all have
distance zero in the earlier table; none is one of the 47 distant
SMAA changes. Five lamp sites have gaps between retained draw records.
The last draw is not proof of where the two builds first diverge.

The two exterior paint draws use the same fragment program and bind
the Day mask. At **all 13** sites its red channel differs between 05
and 10. Every nonzero RGB10 component change has the same sign as
the change in visibility. The mirror peak is 134 codes, the door
peak 10. At **all 47** lamp sites the entire Day RGBA texel is
identical; their peak is only three codes. Thus a change in that
particular Day sample cannot explain the lamp group. The receiver
depth and opaque ownership buffers match byte for byte. This is a
same-pixel comparison, not yet a controlled replacement of a texture.

**The 47 merge sites are cockpit glass.** `lamp RGB10A2` is a
shared intermediate attachment. In the new 05 capture and the retained
10 capture, Day and the pre-Type2 RGB10 image each match their own
archived hashes. Both replays have four seed/merge spans. At each of
the 47 sites only the third span writes a nonzero mask. Its linear
background, packed seed and mask agree between builds. In each build
one draw changes the packed word there: `grid_encoded_windscreen`,
150 indices. The following two cover draws leave those words alone.
All 47 packed colours already differ before the fullscreen merge,
with identical two-bit alpha. This locates the difference even for
the five sites with gaps in pixel history. No span touches the 13
exterior paint sites. The pipeline label identifies the shared cockpit
pane program; it does not identify a particular window by itself.

The 50 indexed triangles match only `int_window_f` in the installed
Charger interior, material `#interior glass windows` / `#interior_windscreen.fx`.
Both captures have identical indices and all three vertex attributes.
Of ten bound texture inputs, only layer zero of the directional D32
array differs. The material and globals are identical. View flags are
1 / 3; the second bit selects the cockpit settings for cascade zero.
This matters because changing how the shader reads a depth texture
can change the result even where the stored depth agrees.

**Windscreen receiver controls.** All 47 selected visibility codes
increase by 235–658 on a scale of 1023. With visibility fixed at
zero, half or one, both builds give identical RGB at every selected
site, in both the packed and pre-Type2 stores. The two depth offsets
(55 and 51.25 mm) give identical words at those sites for either
radius on each map. They are not interchangeable over the full frame.

| Change at the selected sites | Changed pixels | Absolute RGB10 sum | Signed channel range |
|---|---:|---:|---:|
| 05 → 10 as captured | 47 | 113 | 0…3 |
| Change map at radius 0.0075 | 36 | 69 | 0…2 |
| Change map at radius 0.0016 | 47 | 183 | 0…5 |
| Narrow radius on 05 map | 27 | 70 | −3…0 |
| Narrow radius on 10 map | 27 | 44 | 0…1 |

With the map changed first, 16 sites respond to both changes. The
sign of the radius effect depends on the map. A radius-only change
does not account for the original difference or establish which
sampling is closer to the native windscreen.

**Paint intervention.** On 10, replace only the sampled Day red in
the captured exterior paint program with a uniform value. Sweep
every observed value from both builds, plus zero and one. For each
site, reading the run with its 05 value reproduces 05 exactly (39/39
RGB10 components); its 10 value reproduces 10 (39/39). All 13 sites
respond to the extremes; none of the 47 windscreen sites do. Restoring
the shader after each run restores the full pre-Type2 image. This
establishes sufficiency of Day for those 13 final paint colours,
including the six whose incoming linear colours also differed.

At (354,45), the receiver is `int_main`, `#Shiny Painted Metal`,
triangle 630. At each of the eight addresses only one projected
source triangle matches D32 within 1 mm: `x0_main_body`, LOD0,
`#Car Body Paint`, triangle 1296 (event 3336). The largest depth
error is below 0.011 mm. The stored depths exceed the biased
receiver by 41.07–60.02 mm. The Day term is fully lit in 10;
the opaque shell alone takes the final direct visibility to zero.
Removing direct light or glint therefore leaves (20,22,28) unchanged.
Removing the environment term gives (11,12,19). Using 05's filtered
Day visibility of 0.866353 with 10's measured diffuse, cosine, sun
and occlusion gives (113.21,102.05,81.37), against (113,102,81)
stored in 05. Thus a real exterior panel accounts for this change;
missing front side glass is not the blocker. This does not establish
native brightness. See the [GPU and geometry checks](../log/F1541.md).

### Depth written by the focused casters

The two Supra frames use seven distinct vertex shader handles, each
created once in calls 0–58501878. The door programs (creations 472,
1230, 1404) read position and normal coefficients from c4 and c5.
The cabin and driver programs (339, 645, 712, 734) read c64 and c65.
In all seven, the first texture coordinate sent to the depth pixel
shader is the sum of a transformed-position dot product and a separate
transformed-normal dot product. The pixel shader remaps this value to
red with `0.5 * value + 0.5`. This is a comparison value in R32F;
the normal term does not move the vertex or select a different winner
in the depth buffer.

For **94/94** submissions, with `L` the world sun direction in the
corresponding interior draw, the two XYZ rows are `-L / 250` and
`0.05 * L / 250` to dump precision. The constant term can be measured
independently. Evaluate the caster position row at the camera eye with
homogeneous W=1, subtract the wedge's c19.z (view-space origin), then
multiply by 250 m. Using the first interior colour PS c20 gives **51.116
and 51.348 mm**; recovering the eye from the model and inverse
model-to-clip transforms gives **51.216 and 51.373 mm**. The two eye
estimates agree within 0.12 mm. The inherited c20 at the wedge draw is
not the eye; substituting it gives about −870 mm. Thus the fixed
mode-1 bias is consistent with **51.25 mm**, plus **50 mm × N·L** for
the transformed caster normal `N`. Do not replace that normal by the
receiver normal, or add the normal term again on the receiver.

The port's signed first-cascade prepass already supplies the latter
term in reverse Z. It needs the **saved** normals: all 187 eligible
LOD1 exterior sections have finite normals. In an independent
angle-weighted reconstruction, 3,580 of 30,737 referenced section
vertices have `50 mm × ‖N_saved − N_smooth‖ > 1 mm`. This bounds the
possible error for a unit sun direction, not an observed depth change.

In a separate Lacetti test, the fitted orthographic transform recovered
from ten retained world/clip pairs also places three independent right
receivers within 0.01 atlas texel of their stored projections. The
two-sided LOD0 door surface reproduces 40/40 left-side blocker depths
within 0.019 mm. Both levels lie between the sun and the trim at all
40 taps, but fall short of the signed comparison by 14.13–72.12 mm.
Neither door covers any of the 24 right-side taps in front of those
receivers. A door-level change alone therefore cannot supply the
missing shadow at these centre wedges. This test excludes other
casters, the neighbouring tent samples and final colour processing.

Tracing all crossings of the LOD0 main body and both front doors also
rejects a rule based on the order of shell surfaces. The same sequence
(door Cabin facing away from the sun, then paint facing it) occurs on
20 of the 40 left trim taps and 16 of the 40 forward controls. The
opaque right rear witness differs: all eight rays cross main-body
matte trim and then paint, with the latter 30.09–43.04 mm towards the
sun. Restoring just the door roster cannot cover this rear witness.
These are geometric observations, not a reason to filter by material.

### 2.4 Mask and smoothing 0x5C04C0 [O]

Binds the shader parameters: `screenDepthMap`, `depthMap0..2` and their inverse sizes, `shadowSamplePos0..3`, `clip2depth0..2`, `shadowRange0..2`, `shadowFade0..2`, `softShadowTechnique`, `discScales`, `pointOfInterest`, the mask shader `csm_wedge_shadow` and the smoothing shader `csm_smooth` (four equal taps, docs/SOURCE_SKY_LIGHTING.md). The final mask is bound to materials as `TShadowMask`.

### 2.5 Cascade ranges per view mode [O]

The split distances are not XML values: they come from a table of four 0x90-byte entries at CSM +0xB98, one per view mode, indexed by CSM +0xDD8.

- Defaults for all four entries: 0x5B4990 (called four times from the plugin init, loop at 0x5CC951). Then 0x5B4620 rewrites mode 1, 0x5B4720 mode 2, 0x5B4860 mode 3.
- The mode: `camera_model_visibility_policy` (0x607BC0) sets 1 while the cockpit interior is shown (`VehicleInteriorPlugin` +0x50) and 0 otherwise; 0x4CD100 sets 2 (front end [I]); 3 skips the cascade passes (0x5C02D0).
- Mode 3 is the front end's loading world [O, a recording of the original]. The track's casters are left
  out, but the front end sends its own: 0x5CCDC0 calls 0x726620 → 0x4CCFB0 for cascades 1 and 2 in every
  mode, and that adds each open front-end world (garage +0x6D, pause +0x6E/+0x70, loading +0x79). The split
  setup 0x5DABC0 takes place and direction of the light from the front end's light library (0x4CD060: node
  +0x2288, rows +0x90 and +0xA0) [D]; in the recording it is the loading world's spotlight. Its table
  (0x5B4860): cascade 1 2.5 m, cascade 2 18 m with a fade over the whole range, disc 0.1 and 0.2 m, depth offsets
  0.015 and 0.06 m, no car map. The writer that sets 3 was not found: the direct stores to +0xDD8 write 0, 1
  and 2. The menu world between two loading scenes used mode 2 (12 and 36 m) in the same recording.
- An entry holds the near distance (+0x20, 0.4 m), cascade 0's far distance (+0x1C, 1600 m) and one 0x1C-byte block per cascade at +0x38, +0x54, +0x70: [0] range, [1] disc inset, [2] far extension, [3] and [4] depth offsets in metres (2.5, below), [5] fade fraction, [6] three flag bytes [?].

| mode 0 (outside views) | block [0], [2], [5] | near | far | fade |
|---|---|---|---|---|
| cascade 0 | 250, 3.75, 0 | 0.4 | 1600 | none; switched by the camera's distance, below |
| cascade 1 | 75, 1.0, 0.2 | 0.4 | 76 | 60.9 to 76 m |
| cascade 2 | 250, 2.0, 0.7 | 59.9 | 252 | 117.5 to 252 m |

- Split setup 0x5DABC0 (loop at 0x5DB4A4, per-cascade structure CSM + 0xE0 + 0x160 i, near at +0xD0, far at +0xD8): cascade 0 from the entry's near to +0x1C; cascade `i > 0` far = range + extension; cascade 2's near = cascade 1's range minus cascade 1's fade share, 75 - 0.2 (76 - 0.4) = 59.88 m.
- Fade (0x5CD5F0, `shadowFade0..2`): with the flag CSM +0xE0C (set to 1 at init, no other writer found) a world cascade fades out in squared camera distance from `near + (1 - fraction)(far - near)` to `far`.
- Mode 1 (cockpit, 0x5B4620) keeps the ranges; cascade 1's fade fraction is 0.27, cascade 2's extension 3.0, cascade 0's extension 0.8.
- Cascade 0 is centred on a point the frame supplies (cascade structure +0x150, CSM +0x230) and serves receivers whose camera distance lies in `max(d - 10, 0)` to that plus 20 m, d being the camera's distance from that point; it is switched off when d exceeds 50 m (`2500 = 50^2`). Cascades 1 and 2 submit the world. The focus-car lists feed cascade 0 through the `car_layer1` and `car_layer2` partitions described above. The two retained cockpit frames establish the Supra roster; the level selection on other cars is still open.
- `(block[2] - block[1]) / block[0] / 2` per cascade is `discScales` (2.6), not `shadowRange`: the loop stores it at +0x80 of each cascade's 0x90-byte record (0x5CE9BB), and 0x5CF606 copies the three into `discScales` (CSM +0x750). Block [1] is 0, 0.5, 0 (0x5B4990 stores +0x3C = 0, +0x58 = 0.5, +0x74 = 0; mode 1's rewrite 0x5B4620 also stores 0 at its +0x3C and +0x74). Before F754 this section read 0.6, 0.5, 0.6; 0.6 is block 2's [4] (+0x80).
- Depth offsets: the cascade pass (0x5CCDC0) calls 0x5BA930 per cascade with block[0], the entry's +0x1C, block[3] and block[4]. 0x5BA930 sets the light-view z row over the range (renderer +0x690..+0x69C), offset by `(z0 + block[3] + block[4] - far) / range`, and a second vector `block[4] / range` times the view's +0xB0 row (+0x6C0). The fixed term is block[3] + block[4] metres: car map 0.005 + 0.05 = 0.055 m, cascade 1 0.25 + 0.15 = 0.4 m, cascade 2 0.3 + 0.6 = 0.9 m (mode 1: car 0.00125 + 0.05). See [the normal-dependent comparison term](#depth-written-by-the-focused-casters) for the mode-1 car map. The two cockpit frames do not establish this term for every world shader.

### 2.6 Mask filter [O]

The mask pass draws one screen-space visibility value per mask pixel (`csm_wedge_shadow`); `csm_smooth` then filters the mask, and materials read it as `TShadowMask` (2.4).

- `maskQuality` (hardware_settings_options.xml: medium 1, high 2; 0x72ECD0 reads it, default 2) adds the pass-config key `shadowMaskQuality0..2` (0xC798A0..0xC798E1). The shader group `csm_wedge_shadow` has three passes: `_1` with passConfigMask 8, `_0`, `_1` [I: key n selects pass n].
- `csm_wedge_shadow_1` (high): the car map (`depthMap0`) takes 8 taps, the centre and seven Poisson points (shader constants, radius up to 1.27); cascades 1 and 2 take 4 taps each (`shadowSamplePos0` and `1`, 0xDAFC38: radius up to 0.64). Each tap is one point sample compared with the receiver's depth (no hardware filter), weighted equally. Cascades blend by `shadowFade1`, the last fades by `shadowFade2`, and the result is the darker of car and world.
- `csm_wedge_shadow_0` (medium): the same 8 car taps; one centre tap per world cascade.
- Tap offsets: `discScales[i] * (sin a, cos a) * p` for the car, `discScales[i] * ((sin a + cos a) p.x, (cos a - sin a) p.y)` for the world, a per-axis scaling by the pixel's angle `a`, not a rotation. The vertex shader gives `a = rotationScale.x x + rotationScale.y y` (clip x, y); `rotationScale = (0.178 pi W, 0.3 pi H)` for a W x H mask (entry +0x28, +0x2C; 0x5CF4A1), so `a` steps 0.356 pi along x and 0.6 pi along y per mask pixel.
- `discScales` (2.5): `(block[2] - block[1]) / range / 2`: car 0.0075, cascade 1 0.0033, cascade 2 0.004 in map coordinates. If a world cascade's map spans 2 x range [I: the decoded clip planes scale by 1 / range], the disc radius is `block[2] - block[1]` in metres: 0.5 m for cascade 1 and 2.0 m for cascade 2, at any map size. The car map's extent is not decoded; 0.0075 of it. (Before F754: 0.0063 and 1.4 m, from a misread block[1].)
- `csm_smooth`: four equal taps at (+-k, +-k) mask pixels, `k` = entry +0x24 (0.5, `TexBias0/1`, 0x5CF8C3), each a bilinear read of the mask: a 1-2-1 tent over the 3 x 3 neighbours [I: bilinear mask sampling], whose angles differ, so the 4 or 8 taps become 36 or 72 per smoothed pixel.

The original therefore softens by a world-sized disc and a screen-space tent, not by the map's texel size: medium and high differ in the world taps, not in the blur.

## 3. Port

| | original | port (baseline preset) | port (enhanced desktop) |
|---|---|---|---|
| maps | 3, 1024 (medium) / 2048 (high) | 4, 2048 | 4, 4096 |
| world casters | cascades 1 and 2 | all four | all four |
| ranges | `shadowRange0..2` [?] | 0.1-10, 8-24.7, 19.7-61.2, 49-150 m (20 % overlap) | first 18 m to the profile's shadow distance |
| sampling | screen-space mask, 4-tap smooth (2.6) | per-fragment Gaussian PCF | per-fragment Gaussian PCF |

The port now uses the original's layout by default (3.2); the table's "port" columns describe `GRID_SHADOW_LAYOUT=bevy`.

### 3.1 Caster culling by receiver (F652)

`crates/grid-app/src/shadow_cull.rs`. Bevy fits cascade `i` to the camera slice from `(1 - overlap) * far(i-1)` (the first from `minimum_distance`) to `far(i)` and samples it only for fragments in that slice (cascade selection and blending by view depth). It keeps a caster whose box meets the cascade's light-space square; the square is fitted to the slice's diagonal, so it also takes casters beside and behind the camera. After Bevy's caster visibility, the port drops a caster from a cascade when one face of that slice, whose normal does not point along the light, has the caster's box wholly outside by more than 10 texels of the cascade. Such a caster's shadow, swept along the light, cannot reach a fragment that samples the cascade, so the picture is bit-identical. `GRID_SHADOW_CULL=0` keeps Bevy's lists.

### 3.2 The original's layout (owner's decision, 2026-10-30)

`crates/grid-app/src/shadow_layout.rs`, on by default; `GRID_SHADOW_LAYOUT=bevy` keeps the four Bevy cascades above (comparisons).

- Three maps of one size from `[video] shadows`: off (no shadow maps), low 512, medium 1024, high 2048 (the desktop default), ultra 4096; the mobile preset (Android) defaults to low (owner, 2026-10-31: an exception to the preset's resolution-only cut), a saved option wins. Off, medium and high are the original's options; the original's low has no shadows, and low 512 and ultra 4096 are the owner's extensions.
- Cascades 1 and 2 are the world's, split by view depth at the mode-0 values of 2.5: 0.4 to 76 m and 60.8 to 252 m (Bevy's blend over the 20 % overlap stands for cascade 1's fade, 60.9 to 76 m in the original). The last cascade fades out from 30 % of its range (118 m) to 252 m in squared view depth, as `shadowFade` does in squared camera distance [I: depth for distance]. With the enhanced profile the world reach is its shadow distance plus 2 m (252 m by default).
- Cascade 0 is the player car's map [I, 2.5]: an orthographic box around the player car's parts (`car0/` source parts and their hulls, as the bumper view's filter finds them) in whole metres plus 0.5 m, texel-snapped, reaching 50 m below the car along the light; only those parts cast into it. It is off while the viewing camera is more than 50 m from the car (the original's switch).
- Shading: an in-memory patch of Bevy 0.19.1's `fetch_directional_shadow` (`bevy_pbr::shadows`, like `clearcoat_prepass`) takes the darker of the car map and the world cascades. The car map reads lit outside its box, so it only adds the car's sharp shadow and self-shadow near the car. The original's receiver shell (camera distance within 10 m before and 10 m beyond the point) is replaced by the box.
- Filter (2.6), per fragment instead of a screen mask: high, low and ultra take the `_1` kernel, medium the `_0` one. The world disc radius is 0.5 m (cascade 1) and 2.0 m (cascade 2), converted to each Bevy cascade's map coordinates by its texel size, so the softness does not change with the map size; the car disc is 0.0075 of the car map. The smooth is evaluated as nine kernels at the neighbours' angles with the tent's weights. Differences: each tap is Bevy's 2x2 hardware comparison instead of a point compare (smoother within a texel), and the smooth does not mix the neighbours' positions (under a pixel's footprint). `GRID_SHADOW_FILTER=bevy` keeps Bevy's Gaussian PCF and `GRID_SHADOW_SOFT` scales the radii (research switches); `GRID_SHADOW_FILTER=fast` takes medium's one world tap and one car disc without the smooth, 1 + 8 compares per fragment instead of up to 108; it was the mobile preset's default from F961 (−4.4 heavy GPU ms on the phone) to F997, which returned every build to the quality's filter: phone runs with `fast` show ~400 ms present stalls and flashing frames (ANDROID_GPU.md section 10). `GRID_SHADOW_FILTER=original` names that default. `world_tap` (the world single tap with the smoothed car) and `car_once` (the smoothed world with the car disc once) are the two halves of `fast` for the phone A/B that finds which one the Adreno driver stalls on (L25, research switches).
- Points of the world cascades (1 January 2027; beyond the original on purpose, owner's decision of 2 January): with the `_1` kernel the world cascades read an even disc of 32 points (`shadow_layout::even_disc`) instead of the original's four at the pixel's angle. The changing angle leaves a hatched pattern wherever a surface lies half in a shadow's edge. The original has it too, faintly, in the light patches on a car's window (Washington, 14.9 s). It casts each tree through one plain card, so such edges are rare; here every leaf casts (row 252), and the pattern covered the whole car under trees. The 32 points spread as widely along each axis as the original's do over all angles, so the softness stays. The player car's screen mask (`day_mask/wedge.wgsl`) takes eight of them per pixel, a different eight for each pixel of a 2 x 2 square; the 1-2-1 tent gives the four kinds equal weight. Everything else reads all 32 per fragment, instead of 36. The car's own map, medium, phones and the `fast` filters keep their points. `GRID_SHADOW_TAPS=original` shows the original's (comparisons).
- Bias (F754): the receiver moves towards the light by the fixed offset of its cascade (outside car 0.055 m, world 0.4 m and 0.9 m) and gets no normal offset. Bevy's `shadow_depth_bias` (0.02) and `shadow_normal_bias` (1.8 texels) apply only with `GRID_SHADOW_BIAS=bevy` (comparisons) or `GRID_SHADOW_FILTER=bevy`. The Day wedge uses the first cascade's signed depth only if the paired hardware depth agrees with the live winner.
- Race view check (F757): race-start chase views of 14 routes (5 opponents ahead, grid position 6, 60 ticks), original offsets vs `GRID_SHADOW_BIAS=bevy`. The cars' contact shadows look the same in both, with no acne and no peter-panning. The only change is a small self-shadow of the rear wing on the boot lid with the original offsets (private `local/water/r-after`, `r-before`, `race-europe.png`, `race-japan.png`, `race-usa.png`, `r-zoom-car.png`). Haruna route 0 has no race grid; its chase views in the route 1 autopilot drive show a normal car shadow.
- Not ported: the mode-1 (cockpit) values (fade 0.27, extensions, car offset 0.00125 + 0.05).
- The performance test's `light_shadows` switch rebuilds the cascade bounds with Bevy's builder (6 to 60 m); with this layout the world cascades then start at 4.8 m. It is a diagnostic switch only.

## 4. Open

- The point cascade 0 is centred on (CSM +0x230), and the correspondence of runtime LOD slots to the source banks for other native cockpit models.
- The remaining fields of a cascade block, `shadowRange0..2`, the world cascades' map extent (2.6 assumes 2 x range), the car map's extent, the mask's size and sampler state, and which pass each `shadowMaskQuality` key selects.
- The cull volume of a cascade pass's visibility query (0x5C02D0 reads pass +0x170).

## Addresses

| address | role |
|---|---|
| 0x5CC6D0 | CSM plugin init: two "Shadow Cascade" passes, caster plugins, map size 0x400 |
| 0x5B43E0 | CSM map size setter (+0x664 width, +0x668 height) |
| 0x601B30 | `hardware_settings_read_graphics`: `shadows size` (128..8192, default 1024) -> 0x5B43E0 |
| 0x5BA1D0 | creates `depthMap0..2` at +0x664 x +0x668 and binds the mask |
| 0x5C02D0 | cascade pass callback: world, vehicles, characters, ornaments, trees with code 0x401 |
| 0x95FE90 | track surface submit: 0x8F7D10 for each visible cell, further lists except for 0x401 |
| 0x8F7D10 | track cell submit: seven lists in the colour pass, only +0x2C in the shadow pass |
| 0x95F840 | `createTrackSurfaceNew`: sorts a cell's nodes by name prefix |
| 0x8F7880 | track cell setup: stores the `SHADOWCASTINGBATCH_` list at +0x2C |
| 0x5C04C0 | shader parameter binding (`depthMap0..2`, `shadowRange0..2`, `csm_wedge_shadow`, `csm_smooth`) |
| 0x5B4990 | cascade mode-table defaults (one 0x90-byte entry) |
| 0x5B4620 | cascade mode table: mode 1 (cockpit) values |
| 0x5B4720 | cascade mode table: mode 2 values |
| 0x5B4860 | cascade mode table: mode 3 values |
| 0x5BA930 | cascade caster pass setup: depth row and offset `(z0 + block[3] + block[4] - far) / range` (+0x690), block[4] vector term (+0x6C0) |
| 0x5DABC0 | per-frame cascade split setup (near +0xD0, far +0xD8 per cascade) |
| 0x607BC0 | sets the cascade mode CSM +0xDD8: 1 with the cockpit interior, else 0 |
| 0x72ECD0 | reads `maskQuality` (default 2) and adds pass-config key `shadowMaskQuality0..2` |
| 0x5CE9BB | per-cascade disc scale `(block[2] - block[1]) / range / 2` |
| 0x5CF606 | copies the three disc scales into `discScales` (CSM +0x750) |
| 0x5CF8C3 | `csm_smooth` tap offsets `TexBias0/1` = +-k / mask size |
| 0xDAFC38 | `shadowSamplePos0..3` (4 x float4 Poisson points) |
