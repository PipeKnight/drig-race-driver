# Car reflections: the original's environment map and the port plan

Backlog row 100 (owner playtest F657). Research of 31 October 2026, static analysis of the unpacked executable through the master Ghidra project (read-only). The pseudocode is private, under `local/re-cache/`.

Notation: [O] observed in code or data, [I] inferred, [?] open.

The owner's bar: reflections should match the scene geometry. Paint, metal and glass should reflect differently. Cracked or smashed glass should stop reflecting normally. A dented panel should reflect according to its deformed shape.

## 1. The original

### 1.1 Passes

`renderer_create_race_passes` (0x602400) creates two cube render targets, `dynamic_env_map` and `dynamic_env_map_far` [O]:

- **`env map`**: a pass object constructed by 0x5C1880, with vtable 0xCE0778. The renderer keeps it at +0xF20, and the global 0xE5E83C points to it.
- **`far map`**: the same class, stored in the near pass at +0x1940. The near pass also keeps the far cube at +0x19E0.

The cube format code is 0xC in both cases; it is not decoded here [?].

The generic range setter 0x5B51A0 (near, far clip, cull far) is called with:

| Map | Near (m) | Far clip (m) | Cull far (m) |
|---|---|---|---|
| near | 0.1 | 300 | 15 |
| far | 0.1 | 1000 | 600 |

`renderer_frame_render` (0x5FAD10) later overrides one cull distance with the track's `refmap_dist` (docs/TRACK_LOD.md 3.3). `refmap_obj_size` is the reflection passes' minimum object size, at +0x4C, which is copied into the visibility query at +0x150 [O]. That is the only object selection seen: there is no separate "reflection" object list.

[I] Two cube maps with these ranges mean:
- the near map holds the objects within 15 m of the centre, the other cars and nearby barriers;
- the far map holds the scenery out to 600 m;
- for the face states that read the far cube (2 and 3, in 0x5BD1C0 via 0x5B58F0), the far map is composited behind the near one.

Composition, traced statically in F801 [O structure, I meaning]: `env_map_face_buckets` (0x5BD1C0) reads the state of the current face (`this+0x8c`) at `this+0x200+face*0x3E0+0x3D4`.
- State 4 skips the face.
- States 2 and 3, when a far cube is linked at `+0x19E0`, call 0x5B58F0 (far cube, face, matrix at `+0x1960`).
- States 0 and 1 add the near objects' bucket (`param_2+0xC`).
- With `+0x162` set, a far cube linked, or face 5, it also adds the buckets at `+0x28`, `+0x30`, `+0x60` and `+0x5C`, and `+0x2C` when `+0x161` is set.

0x5B58F0 multiplies the face's view basis by the matrix at `+0x1960` and passes the result to 0xB9DC30 with `+0x194C`. The basis comes from 0x5B5630, a switch over the six faces: face 0 has right −Z, up +Y and forward +X, the D3D cube face order. It then makes one begin/bind/draw/end sequence through the device object at `+0x1A18` (vtable +0xC, +0x10, +0x20, +0x24, +0x28, +0x2C) on `+0x1950`, `+0x1944`, `+0x1958` and `+0x1954`, with the call (4,4,3) on `+0x1950` in between. [I] It draws the far cube's face as a background into the near face, and the near objects are drawn over it. Not traced: what 0xB9DC30 is (a shader constant set is likely), which states 0–3 the shipped settings reach, and when the far cube is linked.

The port's ordinary dynamic path builds a near/far pair and publishes the
composited near cube. Static and lower-cost reflection modes use separate
paths.

What the env passes draw: 0x5C1880 sets the pass mask at +0xA8 to 0x10 [D], and a draw uses the shaderpack pass of that mask. The static probes use the same class: `renderer_render_static_env_maps` (0x5FBA30) builds a temporary 0x5C1880 pass before `static_env_probes_render` (0x64C9B0). Among the trees only `tree_lowlod` (the distant cards) has a mask-16 pass, so the reflections show the cards, faced to the cube centre, and no other tree part [I, docs/SOURCE_VEGETATION.md "Trees in reflections (L39)"]. The separate pass named `reflections` (0x5F7B40, mask 0x20) supplies the [planar road reflection](ROAD_MATERIAL_RESPONSE.md); the rear view mirror uses a different pass (0x5F73F0, docs/COCKPIT.md).

In the recorded Shibuya G428 frame, 23 scene car draws bind the six-face near
cube. Its 58 writes consist of five far-map copies, one sky draw and 52
indexed scenery draws; the far cube has five sky draws and 33 indexed scenery
draws. The near scenery includes eight ordinary emissive AO draws, eleven
fixed-fill emissive draws and eight timed ripple draws. These are bytecode
families: the fixed-fill program is shared by several shaderpack groups, so
the program identity alone cannot identify the mesh. The indexed scenery uses
opaque replacement, depth writes and `GREATER 63` alpha test.

The three cheap emissive programs keep the diffuse alpha. Their output RGB is
lit diffuse plus the emissive map; ordinary AO applies only to lit diffuse,
fixed fill scales backlight and ambient, and ripple adds
`emissive.rgb × EmissivePower × EmissiveTime / 3` without the fixed-fill
multiplier. Unlike the matching main-scene receiver, this pass has no
recursive vehicle cube sampling or main-camera Day texture.

Before correcting the split, the matched port frame's full 18-layer capture (far, copied near background,
near final) and final screenshot are byte-identical with ordinary packed
selection and with the writer pass disabled. A diagnostic that forces all
prepared writers changes five near faces, but it does not select the
original's scenery and leaves a large paint residual. The native near cube's
origin derived from 29 draw matrices agrees with the port's origin within
6 mm. Matrix matching joins 48 of 52 native near scenery submissions to
installed placements. For the 42 without the separate group flag, the
port's face frustum and size test alone admit all 42. The previous
`track.vis` lookup chose the wrong bitmap at both probe origins and rejected
all 42.

The 42 submissions span 13 unique installed placements. The bitmap selected
at the native main eye also admits none of these placements. Testing only
the list-bearing node's bit (with no parent pruning) or reversing the bit
order within each byte does not recover them at either eye. Other saved
leaf bitmaps do include all 13, so this is not missing slot-2 data.

The cube query runs through the visibility service's vtable `+0x48` at
`0x0089BAC0`. Its KD leaf reader `0x00879310` selects child `+0x20` if
`eye[axis] + splitOffset > 0`, otherwise `+0x24`. The saved value is a
signed plane offset. The previous port treated it as a coordinate and
reversed the child orientation. Using the source split recovers all 13
placements at the native cube origin without bypassing the bitmap.
`0x00879BD0` uses the BVH node's explicit bit index at `+0x6C`.
`0x005BCEA0` feeds slot 2 from the face job to `0x00979430` and separately
submits group contents through `0x00979590`. Recovering PVS membership
does not supply the missing emissive material writers.

With the corrected split, the live 256² GPU probe changes seven layers
in the matched 18-layer capture: one far layer, two copied near
backgrounds, and four final near faces. Layers 6–11 are background
inputs before near geometry. Layers 12–17 are the final sampled cube.
Whole-car RGB8 MAE versus native moves from 26.13 to 25.75 with the marker lights
held on; median luma moves from 10.49 to 12.64 versus native 31.04.
Both interactive AA modes produce swapchain screenshots and choose near
geometry. The registered F1164 scenes retain their 56/59 result with the
same three residuals.

Joining placement transforms to their installed prototypes resolves all
**80** matrix-matched writes from the two cubes. Near: **21** ordinary AO,
**11** LOD emissive, **8** AO emissive and **8** ripple. Far: **17**, **3**,
**5** and **7**, respectively. The LOD emissive pixel bytecode also has a
catseye alias; none of those 14 matched calls is a catseye placement.

On the signed-PVS baseline, a separate fixed-preset trial enables the
AO emissive, fixed-fill emissive, and ripple writers only in the packed
cube pass. The upper face has no RGB residual from near writes in the
baseline. With the new writers, **19,259** pixels differ from the
candidate's own copied background, and **17,453** final pixels change
even where the copied background RGB is identical between arms. Across the
scene's car crop, MAE goes from **25.75 to 25.27 RGB8**, and median luma
from **12.64 to 13.33** against GRID's **31.04**. This verifies a direct
upper-face writer contribution while leaving a substantial visible
vehicle residual. The trial does not qualify dynamic clock or forced-night
routes.

On the same executable, the upper-face writer-ID capture identifies four
visible LOD2 placements with the same authored IDs and materials as GRID.
The port's instance ordinal was translated through the installed
`ornaments.bin` table. All eight matched native upper-face emissive draws
have a corresponding port candidate prepared, but two more LOD2
submissions and the two ripple sections are absent from the winning
pixel IDs. An offline replay admits all eight through signed PVS, the
upper-face frustum/size gate and the conservative LOD range. Per-draw
GPU evidence is still needed to distinguish later rejection from
occlusion or alpha coverage.

### 1.2 Settings

`system/hardware_settings_options.xml`, category `reflections` [O]:

| Option | faces | size | forceBilinear |
|---|---|---|---|
| low | 0 | 256 | true |
| medium | 6 | 256 | true |
| high | 6 | 256 | true |
| ultra | 6 | 512 | false |

`faces` is clamped to 0..6 and stored at +0x140; with 0 the pass is off [O, 0x602400].

`_TEnvironmentMap` (0x602FE0) binds the dynamic cube when faces > 0. Otherwise it binds the track's static environment map (track manager +0x3F20) [O]. That map is the "low" fallback; `preRegisterRaceUpdateables` (0x6030F0) and the static pass 0x5EABE0 make the same choice [O]. Section 4.4 has how the static map is made.

The shipped default, `system/hardware_settings_config.xml`, is `<reflections faces="6" size="256" forceBilinear="true" />` [O]: the dynamic cube at 256, the port's `original` level.

### 1.3 Update rate

The draw method 0x5BCA80 runs once per frame [O]:
- it increments a frame counter at +0x13C;
- it builds a 6-bit mask with the lowest `faces` bits cleared;
- it draws face `i` when bit `i` of `(mask << (counter·faces mod 6)) mod 63` is clear.

So it draws `faces` faces per frame, round robin [O]. With 6 (every shipped option above low) all six faces are redrawn every frame.

Face 3 (D3D order: −Y, looking down) gets no visibility query [O, 0x5BCC40 and 0x5BD0A0]. It is drawn, but with no objects [I]: only what the face is cleared to or copied from the far map. The port's moving cube does the same: its lower face sees the sky dome alone over the far map's clear colour (26 of 255 on display). `GRID_REFLECTION_FLOOR=1` draws the ground into it, as before (comparisons).

The visibility frustum of a face is the pass's cull distance, ×1.5 on faces flagged at +0x208 when the pass flag +0x160 is set [O]. The 90° projection uses the pass's far clip [O, 0x5BCC40].

### 1.4 Centre

`renderer_frame_cameras` (0x5FBC10) centres the cube on the focused vehicle, the one the camera follows [O]:

- **Usually:** the vehicle position plus 0.5 m up.
- **When the renderer flag +0xF50 is set and the vehicle has locator 10:** that locator's world position plus 1.5 m up. The same flag also enables the ×1.5 cull on the near map. Which camera sets the flag is not traced [?]; [I] it is a cockpit or bumper camera.

There is one cube per frame [O]. All cars bind the same `_TEnvironmentMap` (0x602FE0). [I] So opponents reflect the scene around the focused car, with no parallax correction; none was seen.

### 1.5 Shaders

Constants are per material instance, saved in each car's PSSG (docs/LACETTI_GRAPHICS_MATERIALS.md, docs/CAR_SHADER_MASKS.md). Body paint, rims and the metal groups all use `carpaint_metallic`.

- **Paint** [O, Lacetti `Car Body Paint`]:
  - environment term `EnvironmentColour` ≈ 0.537;
  - Fresnel power 1, min 0.3, max 0.6;
  - specular 300 / 64.
  - The pixel program reads the cube, flips Z, and divides RGB by alpha (an RGBD-style encoding). Scratch alpha and the packed map's alpha mask the reflection.
  - The loader's fallback record (0x99C300) has Fresnel 2 / 0.1 / 0.9.
  - At run time the material tuning (1.6) replaces these saved controls: tuned paint has Fresnel 2.13 / 0.27 / 0.86.
- **Glass** (`carglass`) [O, Lacetti window]: environment ≈ 0.486, Fresnel 0.3–0.7.
- **Cracked glass** uses the `_Cracked` variant with `TDiffuseCrackMap` [O].
- **Smashed glass**: the pane is removed and shards are spawned [O, port damage_parts.rs].
- **Dents**: [I] the deformed vertices and normals feed the same shaders. Nothing separate was seen.

### 1.6 Material tuning

The saved controls of 1.5 are not the ones the original draws with [O, static: 0x99C300, 0x9E7360, 0xA135C0, 0xA10310]:

- **Source.** `raceload.jpk#materials.xml`, binary XML, root `materials`. A decoded private copy is `local/binxml/captured-dependencies/decoded-001.xml`. The vehicle manager's XML dispatch (0x9CA3A0) and a reload of `cars/materials.xml` (0x9CBCE0) both call the loader, 0x99C300.
- **The loader, 0x99C300.** It checks the root's name, then walks the 35 names of the table at 0xE4FD58 (`Car Body Paint`, `Matt`, `Head Lights Pod` … `shiny clipping shader`, with spaces written as `_`). For each name it:
  - presets the record [300, 64, 10, 4, 0.2, 1, 2, 0.1, 0.9];
  - reads the `param` children of the root's elements of that name, with the attributes `specularHighlightPower`, `specularHighlightStrength`, `metallicSpecularPower`, `metallicSpecularScale`, `metallicFalloff`, `occlusionMapScale`, `fresnelPower`, `fresnelMin` and `fresnelMax`;
  - stores the record at vehicle manager + 0x6C + i·0x24.

  At the end it sets the reload flag (+0x558).
- **The submission, 0x9E7360.** It is called every frame at the end of the vehicle manager's update (0xA10310) and runs when the debug editor byte (+0x2C) or the reload flag is set. Then, for each material of the 20 cars, it searches the table in order for the first name that matches the start of the material's name, case-insensitive (`__strnicmp` with the table name's length, 0xA66780). A tuned material gets these values through 0xB9DD10 (set a named vector):
  - `SpecularValues` = (highlight power, highlight strength, vehicle manager +4, +0);
  - `MetallicSpecularValues` = (metallic power, scale, falloff, occlusion scale);
  - `FresnelValues` = (Fresnel power, min, max, 0).

  Then it clears the flag.
- **Floors.** The vehicle manager's constructor (0xA135C0) sets +0 to 0.5 and +4 to 0.25, and also sets the reload flag. Only the debug editor changes +0/+4. So a tuned material draws with `SpecularValues.z` = 0.25 (the occlusion floor) and `.w` = 0.5 (the shadow floor).

**Values** [O, the installed file]:


| Material | Fresnel power / min / max | Occlusion scale |
|---|---|---|
| Car Body Paint | 2.13 / 0.27 / 0.86 | 1.05 |
| Window Glass | 4.35 / 0.34 / 0.81 | 0.76 |
| Head / Rear Lights Glass | 4.07 / 0.20 / 0.84, 4.07 / 0.41 / 0.80 | |
| Head / Rear Lights Pod | 6.20 / 0.24 / 0.65, 4.57 / 0.45 / 0.67 | 0.46 (head) |
| Shiny Metal, Bare Metal, Chrome (in `car.fx`: program `fp_dustSpecmapOcclusionReflectiveNormalScratches`, port `SourceSurface::Metal`) | 4.16 / 0.65 / 0.81, 3.95 / 0.12 / 0.18, 4.07 / 0.81 / 0.80 | 1.09 (chrome) |
| Wheel | 3.24 / 0.29 / 0.40 | |
| Suspension, Cabin, Grills, Tyre Wall | min = max = 0 (no reflection) | |
| Grills Glass, matt clipping shader | never used: `Grills` and `Matt` come first and match the start of the name, so these materials take those records | |
| shiny clipping shader | the loader's fallback, 2 / 0.1 / 0.9 | |

The pssg paint (power 1, 0.3 / 0.6) has a flat weight of 0.45 at every angle. Tuned paint goes from 0.27 facing the camera to 0.86 at grazing angles.

[I] The cars are loaded when the flag is consumed: the update does not tick during the race load.

### 1.7 Sun terms (lighting)

The tuning record's specular and metallic fields light the paint and window glass programs [O, static: `car_basic.cg.fp_paintDustSpecmapOcclusionReflectiveNormalScratches` and `car_basic.cg.fp_glass_windows` in `shaderpack/shaderpack.pssg`, disassembled with `tools/disassemble_packed_grid_shader.py`, private `local/shaders/`]. The registers are c22 `sunDirection` (toward the sun), c23 `SpecularValues` and c26 `MetallicSpecularValues`. With s = max(`GhostCarValues.w`, the shadow mask's red), r the reflected view vector and m1 the packed map:

- **Paint**, after the reflection mix C1 of 4.2:
  - a metal mask m = sat((m1.a − 0.3)·8) darkens the diffuse colour toward grazing angles: albedo ×= 1 + m·(sat(n·v + metallic falloff) − 1);
  - the metallic tint M = m·sun·(diffuse texture·metallic scale + 0.5) replaces the colour by k = pow(sat(sun·r), metallic power)·s·m1.a·dust gate: C2 = C1 + k·(M − C1);
  - the highlight is added: C2 + sun·s·highlight strength·m1.a·dust gate·pow(sat(sun·r), highlight power);
  - then fog.
- **Window glass**:
  - the reflection has the shadow gate env ×= sat(s + `SpecularValues.w`), with s = 1 on back faces (a `vFace` compare);
  - its occlusion term is sat(1 + `SpecularValues.z`) with no occlusion map, so it is 1 at every floor ≥ 0;
  - the highlight is sun·s·highlight strength·0.5·dust gate·pow(sat(sun·r), highlight power);
  - the output alpha rises with the reflection and the highlight by `GhostCarValues.z` (1.8).

**Values** [O, the installed file] (highlight power / strength; metallic power / scale / falloff):

| Material | Highlight | Metallic |
|---|---|---|
| Car Body Paint | 35.65 / 1.16 | 14.16 / 1.20 / 0.25 |
| Window Glass | 509.16 / 1.20 | 1.00 / 0.00 / 0.00 |
| Chrome | 2.70 / 63.58 | 10.16 / 1.48 / 0.09 |
| Shiny Metal | 613.10 / 196.53 | 12.45 / 1.48 / 0.08 |
| Bare Metal | 688.17 / 167.63 | 12.45 / 1.66 / 0.09 |
| Wheel | 610.78 / 38.96 | 7.43 / 1.66 / 0.06 |

An untuned material keeps its saved `SpecularValues` (Lacetti paint 300 / 64, 1.5). [I] The original draws into an 8-bit target, so a sum above 1 clips to white.

### 1.8 Dust, scratches, vertex damage and GhostCarValues

[O, static only: the vertex programs that declare `dirtLevel` (three paint variants: basic, part state and wobble), the pixel programs of 1.7, and the decompiled functions named below; no grid.exe runs.]

- **Vertex controls.** Every paint vertex program writes o7 = (1 − vertex red, 1 − vertex green, sat(dirtLevel), 0). x is the normal-map strength and the damage gate, y the scratch amount, z the dust amount. The saved colours are in docs/CAR_SHADER_MASKS.md: on Lacetti LOD0 paint, 10074 vertices are white (x = y = 0) and 179 are red 0 / green 255 (x = 1, y = 0). No paint vertex has green below 255, so the scratch gate is 1 on a clean car.
- **Paint pixel program.** With d = m1.r·dirtLevel and the dust gate dg = sat(1 − 2d):
  - the reflection weight is sat(2·m1.a)·Fresnel·dg·(1 − scratch.a·y)·sat(1.1 − x);
  - the highlight and the metallic factor k use m1.a·dg;
  - the albedo moves toward `DustColour` by d;
  - the output alpha is the diffuse alpha·`GhostCarValues.x`, and the shadow s = max(`GhostCarValues.w`, mask red).
  - So a red-free vertex (panel gaps, grilles, trim on Lacetti) reflects at 0.1 of the weight even on a clean car.
- **Window glass pixel program.** s = 1 on back faces, else max(`GhostCarValues.w`, mask red). With dust d = dust.r·dirtLevel, dg = sat(1 − 2d) and w = dg·Fresnel:
  - α_a = lerp(a, 1, w·ghost.z);
  - α_b = sat(sat(4.5a)·(α_a + s·strength·0.5·dg·pow(sat(sun·r), power)));
  - α = lerp(α_a, α_b, ghost.z)·ghost.x;
  - the colour is the lit colour mixed toward the environment by w, plus half the highlight·dg.
- **Exterior dust map source.** The general-bank table used by `0x009CAC70`
  contains two rows at `0x00D14D78` and `0x00D14D84`: `_glass_m1.` binds
  `TDustMap` for `Window Glass` and `Grills Glass`. The purchased high and low
  geometry banks each contain `carglass.fx` in 40 of 44 models, with
  `TDustMap` defined at parameter 14 and no saved binding on those material
  instances. Every applicable general bank supplies its model's own BC3
  `glass_m1` texture: **512×256** high and **256×128** low. This is separate
  from the paint `main_m1`, light `lights_m1` and local interior dust maps.
  The stored red gamma flag is zero. In trace05, the selected Lacetti colour
  draw `50482131` binds `TDustMap` on S2: repeat U/V/W, linear min/mag/mip,
  anisotropy **1**, bias **0**, max mip level **0**. Its active vertex c4.x
  (**0.3055738**) matches the exact wheel fixture. The fragment program mixes
  the clean/crack diffuse RGB toward `DustColour` by `dust.r * dirtLevel`,
  then attenuates the Fresnel mix and glint by `sat(1 - 2 * dust)`. Sample
  the mask as linear data. The observed sampler is for this native colour
  draw. S2 `0x4e6285e0` was created at call `17580821`; all **7** tightly
  packed DXT5 mips (**10,922/10,922** blocks) match `lac_glass_m1.tga` in
  `cars/lac/lac_gen_high.pssg` byte for byte. The **256×128** low bank
  has the same texture name but a different extent. This trace witnesses
  the high-bank binding.
- **GhostCarValues.** 0xA14540 sets (1, 1, 1, 0). The per-vehicle loop 0xA18460 rewrites it only when the car's render-record fade (float +0x60, kept at vehicle+0x3a34) changes: x = clamp(1 − fade, 0, 1), y = z = 1, w = 1 while x < 1, else 0. The writer of the fade is not traced. A normal car therefore draws with (1, 1, 1, 0): full alpha, glass alpha raised by its reflection, no shadow floor.
- **Dust and mud set-up.**
  - Each track's `mud.xml` (`MUD` element; all 18 track folders have one) gives `mudcolour` and `dirtcolour` (#3B3834 everywhere), read by 0x9ABE70.
  - The VehicleMudPlugin set-up 0xA10B30 passes them per vehicle as `MudColour` and `DustColour`.
  - Visitor 0xA10710 (vtable 0xD161E8, name table 0xE4FC98: `dirtLevel`, `mudLevels`, `backwardsMudLevels`, the side, front and rear planes) and 0xA108D0 collect the parameter indices of every paint instance per LOD.
- **Dirt level.**
  - Surfaces carry `dirtbuildup` and `mudbuildup` rates in `surface_materials.xml`. In the purchased table of 89 materials, 43 have nonzero `dirtbuildup` (0.001–0.05). The decoded dry and wet dirt rates agree on all 89 rows.
  - The career carries `max_maintained_dirt`, `max_maintained_scratches` and `max_maintained_dents` between events (0x63D0B0). [D] The carried dirt is the race's starting dirt on the mud task (0x63D2B0 → 0x98C960); the scratch and dent scalars have no reader [I]. See [CAREER_DAMAGE_CARRY.md](CAREER_DAMAGE_CARRY.md); the port starts an owned career car at its carried dirt.
  - [D] `0x009AC300` registers a 16-byte material component. Its `0x0098CAA0` reader loads the `MUD/dry` and `MUD/wet` children into four floats, in order dry dirt, dry mud, wet dirt, wet mud. The array starts at zero; a missing field keeps zero.
  - [V] On the retained Lacetti/Le Mans trace05 `Present 50484004`, the rim, sidewall, tread and disc draws all receive **0.3055738** at VS c4.x and pass it as saturated colour Z. The corresponding PS c19 (rim, tread, disc) or c17 (sidewall) holds **#3B3834** in encoded RGB. See [the registered comparison](TREAD_NORMAL_DETAIL.md#le-mans-daylight-at-260957-kmh). The matched static port fixture has zero dirt, so the trace is also a dirt-response fixture.
  - [V] Across six earlier-to-later trace05 frames, the same rim and sidewall bindings agree at every sample: **0.0726414 → 0.1418073 → 0.2224258 → 0.269383 → 0.2982058 → 0.3055738**. This establishes buildup within one race on the sampled car, without identifying its update formula or initial value. See [the six-frame trace audit](../log/F1285.md).
  - [D] `0x006044F0` stages the mud plugin during vehicle finalization: job 9 sets plugin `+0x70` to 2, and `0x0086BBE0` calls its `+0x14` method (`0x008F3520` → `0x00A10B30`) and advances the state to 3 on success. The glass consumer `0x009FE020` reads per-car mud record `+0x10`, selected by cockpit car index, and passes it to `_DustAmount`. It has a separate override for the tint and amount. These edges establish setup and consumption; neither is the accumulator.
  - [D] `interior_windscreen` uses `interior.cg.fp_windscreen`. It samples `TDustMap.g` (S4) at the same UV as the diffuse, multiplies by `_DustAmount` (c23.x), and blends clean/cracked diffuse RGB toward `DustColour` (c21) by that product `d`. It blends the selected diffuse alpha `a` toward one: `a + d * (1 - a)`. `_Cracked` selects S0 or S3 before the alpha blend. The alpha register is reused, so `1 - a` does not mean `1 - abs(_Cracked)`. Environment and specular both get `1 - d`. The crack factor is `sat(1 - 10 * (cracked.a - clean.a))` and **one** when intact (`cmp` on `-abs(_Cracked)` picks the constant 1 [D]; until F1846 this text and the port said zero). `materials.xml` replaces the saved `PhongPower` and `FresnelMax` through its `interior glass windows` record (25.1 and 1.0, section 1.6), as for the other cabin materials. These are separate from the exterior glass attenuation.
   - [V] In **44** purchased interiors, **40** have a saved `interior_windscreen` instance, covering **107** saved stream draws. All 40 bind `TDustMap` when resolved by their local `SHADERINPUTDEFINITION` name and have a matching `TEXTURE` in the same package (**39** DXT1, **1** DXT5). The **39** regular layouts use parameter **12**; `n12` has a **21**-parameter layout and binds it at **13**. Four interiors do not use this group. Use the local declaration instead of a fixed slot or texture-name suffix.
   - [V] The Rust material/texture readers resolve all 40 dust maps and preserve their complete mip chains after DDS size validation. The **1,016-byte** excess allocation in `lc7` is zero padding after the mip data. Its admitted map is BC1 **1024×512**, **11** mips; `n12` is BC1 **1024×1024**, **9** mips. Upload the mask as linear data so the stored green value remains a weight.
   - [V] All 40 instances also resolve their clean, cracked and specular maps within their package. The cracked input can alias the clean one. **39** resolve a local environment cube; `gtr` leaves it unsaved and its stored `EnvironmentColour.rgb` is zero. `n12` saves four components for `EnvironmentColour` and `PhongColour`, whose pixel-shader controls use RGB. `FresnelMax` and `PhongPower` are saved as single floats in all 40.
   - [D] `interior_windscreen.interior.cg.vp_windscreen` provides the same `(u + ScrollU, 1 + v + ScrollV)` to all four 2D reads, plus separate world and model normals and the vector from the pane to the eye in world coordinates. The pixel shader uses the model normal with that eye vector for the cube direction. The crack factor also contributes `sat(crackFactor + 0.5)` to direct diffuse; the direct diffuse and Phong terms both retain the **clean** map's `1 - alpha` factor even when the cracked map supplies output opacity. This distinction is separate from the dust blend.
   - [V] Every installed pane saves **zero** `ScrollU` and `ScrollV`. The four local 2D textures share wrap and minification values across each pane; all **160/160** have saved wrap fields `1/1`, minification `5`, and red/green gamma remap **0/0**. Magnification is `1` on **156** and `5` on the four `n12` textures. These are stored codes, independent of the effective D3D9 sampler state.
  - [D] The plugin update slot `+0x18` calls `0x008F1780` → `0x00A00780`. It drains the `VehicleMud` message queue, then passes that same record `+0x10` to `0x009EDDD0` for the focused car and other entries. `0x009EDBF0` writes the float to each resolved material `dirtLevel` parameter of the selected LOD. If that entry's `+0x90` reset flag is set, `0x009EDCF0` zeros its scalar and mud-plane weights first.
  - [D] The worker `0x009AC080` consumes the registered component. Each of four wheels with a valid material reference at `wheel+0xC8` and `abs(wheel +0x104) > 1` contributes the component's `+8` lane. The worker updates its car dirt scalar as `clamp(old + (sum * 0.25) * step, 0, 1)`, even if fewer than four wheels qualify. This branch reads the slot loaded from `MUD/wet/dirtbuildup`; it does not take this value from `MECHANICS/dirt_build_up`. Mud planes have their own speed and slip arithmetic.
  - [D] The race object installs this task at `+0x2198` (`0x0067A749` → `0x009ABF60`). During frame publication `0x005FD640` passes that task to `0x009EDF50`, which copies `task + 0x0C + car * 0x2C` into the corresponding mud display record's `+0x10`, the shared scalar read by the body and cockpit publishers. Thus the worker's output is the published dirt input. This static join does not qualify the exact build-up timing in the port or a replay.
  - [D] The contact producer `0x009C1660` puts the selected ray's material value at `wheel+0xC8` (`0x009C1AB3`) and clears it on reset (`0x009C16C6`). Its packed-shape branch receives the value from `0x00B23800`, whose material lane is selected by the winning triangle. The same value offsets the mechanics component into the `wheel+0xC0` field. The port carries the selected material index through its `+0xC0` token and currently uses `+0xC8` only as a presence token; that third token cannot look up a dirt rate.
  - [D] `0x00632B10` registers the mud task in the main scheduler through `0x0087E2D0`, with order `0x12` and scheduler argument `10`. It receives the frame delta, outside the fixed-period physics sub-scheduler. The separate `mud` replay recordable is registered, but its frame write/read slots do not serialize the task (see [replay channels](REPLAY.md#23-what-is-recorded)).

## 2. The port before this work

- **Default playable:** reflects the source sky only (image-based lighting).
- **`scene_probe.rs`** (Codex), launcher "launchers/Play GRID Graphics Reflections":
  - six Bevy `Camera3d` views at 256, 512 or 1024 render the whole layer-0 scene: every LOD the main camera would pick, a 10 km far plane, foliage and opponents;
  - only the player car is excluded, through layer 1;
  - each frame the faces are copied into a cube that Bevy's `GeneratedEnvironmentMapLight` filters;
  - the light probe covers a 60 m box with parallax correction;
  - it is gated to enhanced graphics with source IBL at Donington with the Lacetti, or the validated BMW route.
- **`paint_environment`:** a paint layer with linear Fresnel, gain 0.5 approved for that launcher. It needs the `paint-specular` build feature.
- **Glass pilot (G224–G228):** opt-in.
- **Dents:** `body_damage::project` recomputes smooth normals after deformation.

### Cost of Codex's probe

Codex's probe cost could not be isolated (31 October 2026; RTX 4070, Vulkan, 3840x2160, 1800 ticks, private `local/reflections/runs/`):
- Bevy's per-pass GPU diagnostics are keyed by pass name, so the six probe cameras' passes collide with the main camera's, and `gpu_pass` shows one view's value.
- The 30-FPS-paced run reports the same frame count for off, 256 and 1024.

What is known from the code [O, bevy_light 0.19.1 `build_directional_light_cascades`; bevy_pbr `prepare_lights`]:
- Every active camera gets its own sun shadow cascades, so the probe adds six cascade sets.
- A view only gets the directional lights whose render layers intersect its own.

The port's probe therefore draws on its own render layer and is timed by its own GPU timestamps (section 3).

## 3. Plan

Approved by the coordinator on 31 October 2026; step 4 waits for the owner. One push and one log entry per step.

1. **Research** (this doc).
2. **Probe in the common build.**
   - One cube per frame centred like the original: the focused car plus 0.5 m.
   - Faces: all except −Y, which takes the sky.
   - Contents: a dedicated probe render layer with the track at the original ranges (near 0.1, far 300/1000 m), opponents and the sky.
   - Sun: a shadowless sun on the probe layer, so the probe has no cascades of its own.
   - Levels are a setting, like shadows:

     | Level | Size | Detail |
     |---|---|---|
     | off | – | sky only, as now |
     | original | 256 | as the original |
     | high | 512 | as the original |
     | ultra | 1024 | finer LOD |

   - Parallax correction only if it clearly helps.
   - The phone stays at 256 unless the measured cost forces 128; report the number first.
   - Off by default until the owner has seen crops.
3. **Per-material response.**
   - Read the saved `EnvironmentColour` / `FresnelValues` of each car material instance, for every car.
   - Paint, rims and metal (`carpaint_metallic`) and glass (`carglass`) each take their own constants. This replaces the authored linear paint layer in the common path.
   - Cracked glass takes the crack map's response; smashed panes stay removed; dents use the recomputed normals.
   - Image-compare every surface that does not reflect.
4. **Owner crops** at 1080p and 4K, levels side by side: paint, glass intact and cracked, a dented panel. The owner then picks the desktop default.
5. **Later:** wet asphalt, mirrors.

## 4. The port (F670)

In track races with scenery, the desktop default is the dynamic `original` cube on a known discrete GPU and `static` on other or uncertain adapters. Android and macOS keep the static sky. Section 4.5 records the first experiment. Sections 4.6–4.9 cover the subsequent performance and motion changes.

Setting `WGPU_BACKEND=vulkan` or `vk` keeps the same adapter probe as leaving the backend unset. A named adapter, a forced fallback adapter or an explicit backend list other than Vulkan alone makes the prediction uncertain. Check the startup log for `car_reflections default` and the actual adapter's `fits` result. In a developer build, use `--car-reflections off|static|original|high|ultra` or `GRID_CAR_REFLECTIONS` to choose a level explicitly.

### 4.1 The cube (`car_reflections.rs`)

- **Cameras:** six Bevy cameras, one per face. Each is HDR (Rgba16Float), unshaded by tonemapping, has no MSAA, and uses the main camera's exposure, sky lighting and fog.
  - Placement: 0.5 m above the player's car origin, as in 0x5FBC10. In a replay, the shown car.
  - Range: near 0.1 m, far 1000 m (the far map).
  - Size by level: 256 (original), 512 (high), 1024 (ultra).
- **Copy:** after each frame, the six face targets are copied into one cube texture. The main view samples it the next frame. The faces must write their targets: with `CameraOutputMode::Skip` Bevy does not draw them (4.3).
- **Layer 27:** the cameras draw only render layer 27.
  - Every mesh on the default layer is also put on layer 27, except the player car's parts and batches, the player's exterior driver (`exterior_driver::PlayerDriver`; before it was marked, the probe inside the car drew the driver's suit into every face), and the overlays.
  - A mesh that leaves the default layer leaves layer 27 too: a batched part, an opponent's hidden detail level.
  - Systems that read a mesh's layers treat "default plus 27" as the default layer (`car_reflections::default_layers`): car batching (`car_batch`) and ornament levels. Overlay children do not count as a part's children for batching. A mesh whose layers are removed is rechecked the same frame. Until F676 the probe's layers and overlays stopped every car from batching: with reflections on, opponents were drawn part by part, without their shadow body's shadow, and the measured cost included that.
- **Lighting:** a copy of the brightest sun, without shadow maps, lights layer 27. The main sun is not on that layer, so the probe has no shadow cascades: Bevy gives a view the cascades of every shadowing sun its layers see. Point and spot lights stay out of the probe.
- **Detail:** the probe draws the main camera's choice of track and car levels; finer levels for ultra are not separate yet.
- **Faces per frame:** all six, as the original. `GRID_CAR_REFLECTIONS_FACES=N` (1–5) redraws only N faces per frame in turn, the others keep their last frame; an option for the owner to weigh, not the default.
- **Dump:** `GRID_CAR_REFLECTIONS_DUMP=N` writes the six faces as one PNG after N copies, to `<data dir>/graphics/`, for checking orientation and contents.
- **Pass timing:** `gpu_passes` sums every camera's pass of one name (it read only the newest measurement before), so the probe's cost shows in the `gpu_pass` lines.

### 4.2 Material response (`car_reflection_overlay.rs/.wgsl`)

`grid_formats::material::read_constants` reads every car's saved shader constants.

Survey of all 44 `*_highLOD.pssg` files (private `local/reflections/constants.json`):

| Shader group | Instances | Materials | EnvironmentColour | Fresnel (min / max / power) |
|---|---|---|---|---|
| `carpaint_metallic` | 168 | paint, wheel, bare and shiny metal | 0.24–1 | e.g. 0.3 / 0.6 / 1 (Lacetti paint), 0.1 / 0.7 / 4 |
| `carglass` | 42 | windows, grill glass | 0.486 / 0.490 | 0.3 / 0.7 / 1, 0.3 / 0.8 / 4 |
| `car_light_glass` | 83 | lamp glass | 0.459 | 0.3 / 0.6 / 1 |
| `car_light_pod` | 175 | lamp pods, discs, grills | 0.62–1 | — |
| `car` | 227 | matt, cabin, tyres, suspension | mostly 0: no reflection | — |

**Every material reflects with its own saved values. Nothing is authored per car.**

**Fresnel**, from the original paint program's arithmetic [O], with c = n·v:
- `t = 1 / (1 + FresnelPower^(20·c − 10))`;
- `weight = mix(FresnelMin, FresnelMax, t)`. Power 1 gives the midpoint at every angle.

**Mix:** the program mixes the lit colour toward the environment colour times EnvironmentColour. [?] How the CPU packs the saved Power/Min/Max into the shader's vector is not traced (docs/LACETTI_GRAPHICS_MATERIALS.md).

**The overlay.** The port draws that mix as a child entity of each reflecting part or batch:
- **Geometry:** the same mesh, in the transparent pass, with depth compare GreaterEqual and no depth write.
- **Blend:** premultiplied, `lit·(1 − w) + env·w` without sun terms (see "Sun terms" below for the full composition).
- **Order:** an opaque or masked part's overlay sorts before every transparent draw (bias −10⁶); a blended pane's overlay just after its pane (+0.01). The original mixes the reflection inside each part's own program, so a reflector, cabin or cage behind glass has its reflection before the glass is blended over it. Until 2 November 2026 every overlay sorted 0.01 in front of its part's bounds centre: glass writes no depth, so an overlay behind a pane passed the depth test and, whenever its centre sorted after the pane's, was laid over the glass. The tail lamps showed the reflector's chrome over the red lamp glass (black while the cube was black), and the order between a window and the cabin parts behind it changed with small camera moves (private `local/reflections/out/ch-lamps.png`, `orbit.png`).
- **Fog and tonemapping:** applied as for the part.
- **What it leaves alone:** the part's own material, and the systems that swap it (batching, damage, lamps).
- **What it follows:** the part's mesh (deformation recomputes the normals, so dents bend the reflection), its layers and its visibility (a smashed pane is hidden).
- **Opponents:** their livery copies carry their part's controls.

**Paint gates** [O, `carpaint_metallic` pixel program, `car-paint-normal-scratches01` private disassembly]. With m1 = the car's packed `main_m1` map (s4, `TDustMap`) and shadow = the screen shadow mask's red (s5):
- `weight ×= sat(2·m1.a)`: the map's alpha masks the reflection (trim, gaps and badges reflect less).
- `env ×= sat(1 + OcclusionMapScale·(m1.g − 1) + SpecularValues.z)`: the green is the ambient occlusion that also darkens the lighting.
- `env ×= sat(shadow + SpecularValues.w)`: where the sun is shadowed, the paint mixes toward a darker environment.
- `weight ×= sat(1 − 2·m1.r·dirt)·(1 − scratch.a·(1 − vertex.g))·sat(1.1 − (1 − vertex.r))`: dust, scratches and the vertex damage masks (1.8). A clean car has 1 for the first two; red-free vertices cut the weight to 0.1.
- No other gate. An earlier note of a fade on downward-facing surfaces was a misreading: the only `sunDirection` terms weigh the lighting and the specular, not the reflection.

The port (F-entry of this change) applies the first three to `carpaint_metallic` parts: each car's own `main_m1` (an opponent its livery's), uploaded linear; the main sun's Bevy shadow at the fragment; `OcclusionMapScale` as saved (1 when absent, the loader's fallback). Dust, scratches and the damage vertex masks are left out (the port has no dirt yet).

**Dust, scratch and damage gates and GhostCarValues** (from F818 on; shared by every car, livery and LOD):
- The car mesh loader stores (1 − red, 1 − green) of each saved vertex colour as the mesh's second UV set (`car_materials::shader_controls`; LOD0 and the low LODs). Bevy's own material ignores it, and the batching key carries it. The overlay reads it as `uv_b`.
- Paint: `weight ×= dg·(1 − y)·sat(1.1 − x)`; dg also scales k and the highlight.
  - dg comes from m1.r·`DIRT_LEVEL`, and `DIRT_LEVEL` is 0: the accumulation is not traced, and a car starts clean.
  - AUTHORED: the scratch map (`_main_sc`) is not bound and counts as alpha 1, so scratches show wherever a vertex sets y. No saved paint vertex does.
  - The original overlay tested here had no `DustColour` albedo tint.

### Rear paint and running lights on a wet track

The registered G428 exterior is a static reference scene. Unlike a race,
it does not automatically request the track's marker lights. Separate
the marker state from the sun-shadow switch and from projected beams.
In this diagnostic, projection was off throughout. The following are
**final** RGB8 mean absolute errors against the same 1280×1024 reference;
the column headings describe the port. The unshadowed cases used a
private `settings.ini` to test the [track switch](SUN_SHADOWS.md#track-switch-and-clear-only-visibility).

| Region | Shadows | Shadows + markers | No shadows | No shadows + markers |
|---|---:|---:|---:|---:|
| Vehicle rectangle | 17.518 | 13.330 | 6.428 | 2.760 |
| Left lamps | 84.808 | 17.955 | 66.435 | 5.765 |
| Right lamps | 85.039 | 19.307 | 66.574 | 6.519 |
| Red paint strip | 42.397 | 42.397 | 1.004 | 1.646 |
| Inner livery | 35.505 | 35.505 | 4.084 | 4.480 |

`local/lighting-integration01/combined05/{lamp01,systems01}/verification.json`
(`4aabba9a…`, `3e342204…`) checks both planar maps, the contact mask and
18 cube layers byte for byte. The brake control with shadows gives 13.436
on the vehicle and 38.510 on the inner livery. These controls distinguish
the rear lights from the diffuse-light deficit. The six-row adaptation
record covers **startup** during pipeline warm-up. It is not the gain
bound in the captured frame.

On independent captures with exact per-run transfers, before Type2 the
vehicle rectangle scores **6.444 / 2.617 / 1.642** with shadows, without
shadows, and without shadows plus markers. The deck scores **8.310 /
1.476 / 1.476**. These rectangles include other materials. See the
[receiver controls](ROAD_MATERIAL_RESPONSE.md#integrated-receiver-controls)
for the effect on the road.

### Dirt on the authored vehicle finish

The port accumulates display dirt from committed solo and field ticks. A
wheel contributes its contact material's `MUD/wet/dirtbuildup` when it has a
valid contact and `abs(spin) > 1`. The per-car mean uses a divisor of four
and the fixed simulation step. The original applies the same accumulation
on its variable-frame task. Display dirt does not affect the forces.

The authored body and wheel finish reads the visible car's scalar from the
shared display texture, multiplies it by that material's packed red, and
uses the encoded track `dirtcolour` for the albedo mix. The same row carries
the four separate brake-disc emission values. Race Restart clears the field;
Flashback restores the accumulated value and resumes it on the new branch.
The [replay stream](REPLAY.md) stores per-car dirt for playback. Exterior and
cockpit glazing need their separate authored dust inputs; projected wet mud
and career carry-over remain separate from this display scalar.
- Shadow: s = max(shadow, `GHOST.w`) for paint and the front of window glass.
- Window glass (tuned `carglass`, program 2, intact or cracked) follows the program's alpha with `GHOST` = (1, 1, 1, 0).
  - The part below already holds a·lit + (1 − a)·background. The overlay returns α·(w·env + 0.5·highlight·dg) with keep = clamp((1 − α)/(1 − a), 0, 1).
  - Without a highlight, keep is exactly 1 − w. The background's share then matches, and the lit share differs by (1 − a)·w·(1 − w) ≤ 0.25 (1 − a) (AUTHORED: one premultiplied blend over the drawn pane).
  - Panes with alpha below 0.22 keep at most their background (clamped).

**Material tuning** (1.6, from this change on): a material whose name starts with a tuned name takes the record's Fresnel power, min and max and, on paint, its occlusion scale, together with the floors `SpecularValues.z` = 0.25 and `.w` = 0.5 (`car_reflection_overlay::Tuning`, read once from the installation's `raceload.jpk`). Other materials keep their saved pssg controls with floors of 0. A tuned material whose min and max are 0 (cabin, grills, suspension, tyre wall) does not reflect.

**Glass floors** (1.7): tuned window glass gates its reflection by the sun's shadow with the 0.5 floor, `env ×= sat(shadow + SpecularValues.w)`, and a back face counts as lit. The 0.25 occlusion floor has no gate on glass: the program's occlusion term has no map and is 1.

**Sun terms** (1.7): the overlay of a tuned `carpaint_metallic` or `carglass` part also draws the record's sun terms (`car_reflection_overlay::Lighting`) with the main sun (the shadow-casting directional light), its shadow at the fragment and the packed map's alpha:
- paint: the metallic darkening, the metallic tint by `pow(sat(sun·r), metallic power)` and the highlight;
- glass: half the highlight.

Composition: the overlay blends premultiplied (source One, destination OneMinusSrcAlpha). It returns the weighted environment, the tint and the highlight as colour, and 1 − the share of the part that stays as alpha, so that `out = lit·keep + colour` with `keep = (1 − w)·darkening·(1 − k)`. Fog is applied to the gain as `fog(colour) − fog(0)·keep`, which equals the earlier `w·fog(env)` where there are no sun terms. Units: the original's sun colour lights the diffuse colour directly, so sun = the light's colour · exposure / π, the scale of Bevy's diffuse term. AUTHORED: the highlight's factor `strength·pow(…)` is clipped at 1 (one lit white). The original clips the whole sum in its 8-bit target; the port's HDR view would otherwise pass the metal and wheel strengths (39–197) to the bloom as light.

The part's own material then has no specular (reflectance 0, metallic 0, no clear coat, no specular texture): its highlight and environment specular would count twice. This is set once per material when its overlay is made, so it applies only while reflections are on; without the overlay (the phone, reflections off) the part keeps Codex's authored lighting (`car_materials.rs`). Untuned materials and the lamp glass and pod programs keep their own lighting.

**Strength against the original** (2 November 2026): the owner's recording of the original, `local/recordings/donington-race-20261009/overview/frame-0050.000.jpg` (clean Lacetti at the start, chase view), against the port at the same view with the cube working (private `local/reflections/out/orig-0050-zoom.png`, `fx-rear-zoom.png`). Both show a highlight along the top edges, the sky on the dark trunk area and a readable livery; the masked port is of about the original's strength, the gates off read chrome-like. By eye only; the original frame is a compressed recording with dirt-free paint at another exposure.

**Diagnostic:** `GRID_CAR_REFLECTIONS_PAINT=x,y,z,w` sets the paint gates for comparisons: x the share of the alpha gate, y the occlusion scale, z and w the two floors. `0,0,1,1` turns them all off (the F670 look).

**Cracked glass** [O, `carglass` passConfigMask 1 and 32: `car_basic.cg.fp_glass_windows`, decoded statically, private `local/reflections/shaders/fp_glass_windows.asm`]: the program blends the diffuse colour and alpha toward `TDiffuseCrackMap` by a per-vertex crack amount (the interpolated normal's w), then mixes the lit colour toward the environment by the same Fresnel weight as intact glass (`FresnelValues`, the cube flipped in Z and divided by alpha, `EnvironmentColour`, the `SpecularValues` z/w floors on the occlusion and the shadow). The normal is the interpolated one: nothing perturbs it. A dust gate `sat(1 − 2·dust)` scales the weight. The output alpha rises with the weight by `GhostCarValues.z` (1 in race, 1.8). The port follows it: a cracked pane reflects like an intact one through its crack-map copy's colour and alpha. Until 2 November 2026 the port turned authored facets on a 48×48 UV grid and cut the weight by 60% where the crack map is opaque; at every level that showed as a square mosaic on the windscreen (private `local/reflections/out/look4-player-check.png`).

**Matt lamp parts on the body** (F2097). `Lights Pod Matt` (`car_light_pod.fx`) is not only a lamp's housing: side lamps, badges, letters and fuel caps have it too. In the low models, and on about 17 cars in the detailed ones, `Rear Lights Pod` and `Head Lights Pod` cover such parts as well. `lamp_linear_trial` draws only the parts on lamp joints; the others now take `SourceSurface::Disc`, the same program with the lamp maps. They are plates cut out by their alpha (the program's test, greater than 0.5), so their base material is masked and the overlay leaves the cut-out part alone. A part with a lamp signal that `lamp_linear_trial` does not draw (the original look) keeps the plain reflection instead, or it would lose its glow (`Response::on_a_lamp`).

**Grilles** (F2206). Eleven cars draw `Grills` with the same lamp program (911, c5r, c6r, ccg, ccx, dbr, imp, mop, sal, spk, zon), so the alpha test leaves only the wire. They take the same path now (`Controls::cut_out_grille`); before, they were solid plates. The Jensen's `Grills` have `car.fx` and stay solid, as in the original.

**AUTHORED:**
- Lamp glass and untuned glass weigh the reflection by the pane's alpha. Tuned window glass follows its program's alpha path (above).

**Plain scenery in the cube** (F2206). The packed cube of the `original` level drew only scenery with an occlusion map, an ambient addend or an emissive map, so most buildings were missing from the paint and the windows: the cube takes each key-feature type at its coarsest level (docs/TRACK_LOD.md, pass 0x402), and there nearly all buildings have `object_lod`. In the original every one of these groups has a pass for the cube (mask 16) [O, shaderpack]:

| Groups | Cheap pixel program | Sides |
|---|---|---|
| `object_simple` without `TOcclusionMap`, `object_simple_dxt5nm`, `object_barrier`, `object_lod` (and its `_scenery` and `_instanced` forms), `object_ripple_no_specular` | `diffuse * (sun * sat(n.l) + fixedao_scale * (back * 0.5 * (1 - n.l) + ambient))`, diffuse alpha, test GREATER 0.25 | one |
| `object_simple_mesh` (wire fences) | the same, the normal turned on the back side | both |
| `object_animated_ripple` and its `_instanced` form (strings of pennants over the road) | the same without `fixedao_scale`; the port leaves them still | one |
| `object_simple_dxt5nm_ao` | that of `object_simple_ao`, byte for byte | one |

`object_simple`, `object_barrier` and the `_instanced` forms are byte-identical from `ps_3_0` on. `object_lod` also multiplies back light and ambient by the back light's w, which is 1 in a recorded race (docs/STATIC_OBJECT_MATERIALS.md) and in the port. The port draws them with the fixed-fill emissive writer and no emission (`CubeFill` in `mapped_ornament.rs`). `GRID_VEHICLE_PACKED_FILL=off` leaves them out, for comparisons. Still missing: cat's eyes, night-emissive objects by day, the ground (`track_infield`), and all plain scenery on routes with a running clock, whose writers are separate (`timeline.rs`).

### 4.3 Object selection and cost (31 October 2026)

**Object selection.** The probe draws a mesh only when it passes the original's reflection object test, seen from the cube's centre (docs/TRACK_LOD.md 3.3): bounding radius / distance ≥ the minimum size, and within the far distance. Meshes are rechosen when the centre has moved 2 m. The route's `route_overrides.xml` `default` gives `refmap_obj_size` and `refmap_dist` (engine defaults 0.2 and 2500, clamped to 500).

| Level | Minimum size | Far distance |
|---|---|---|
| original | route value (Donington 0.5) | route value |
| high | a quarter of the route value | route value |
| ultra | 0.004 (`main_obj_size`, what the main view draws) | 1000 m |

**Setup.** RTX 4070 and i7-12700, Vulkan. Lacetti at Donington, 3600 ticks, 30 FPS-paced offscreen runs. Private `local/reflections/runs/cost2-*` and `cost3-*`. Means per frame after the first 10 s window. The PC was shared with other sessions' builds, so CPU times vary by up to 2× between batches (the enhanced "off" render schedule measured 12.5 and 26 ms).

**Baseline 1920x1080**, one batch (cost3):

| Level | GPU, all passes | Main schedule CPU | Render schedule CPU |
|---|---|---|---|
| off | 2.94 ms | 4.0 ms | 7.4 ms |
| original | +0.0 (noise) | +0.7 ms | +9.2 ms |
| high | +1.0 ms | +2.2 ms | +15.9 ms |
| ultra | +1.9 ms | +2.8 ms | +17.7 ms |

**Enhanced 3840x2160:** GPU +0.5 to +1.3 ms. The CPU is not separable from the load.

**GPU cost.**
- About 0.4–0.6 ms is per view regardless of contents: clustering and bin unpacking for six views.
- Probe passes plus overlays add 0.2–1.2 ms.

**Per-view CPU fixes.** The CPU cost per face view was the main finding:
- Bevy builds every sun's cascades for every active camera and finds their casters on the CPU. Dropping the faces' cascades (`drop_cascades`) cut the render schedule from +28 to about +15 ms (cost → cost2).
- `ClusterConfig::None` on the faces fails Bevy's GPU clustering (an invalid dummy texture, validation errors every frame), so the faces use `ClusterConfig::Single`.
- Even with only Donington's large objects drawn, each face costs about 1.5 ms of render-schedule CPU.

**Profile of the per-view cost** (31 October 2026; `--features profile`, baseline 1080p, original level against off, 3600 ticks, no GPU timestamps; private `local/reflections/runs/prof2-*`). Exclusive CPU per frame, summed over the six faces:

| Where | ms | What it is |
|---|---|---|
| Command buffer finish (`RenderContextState::apply`) | 3.0 | Bevy gives every render-graph system its own wgpu command encoder and finishes it per view; wgpu records and validates there. Eight systems per face: main opaque 0.73, main transparent 0.69, bin unpacking 0.41, early prepass indirect parameters 0.27, upscaling 0.26, main indirect parameters 0.25, early mesh preprocessing 0.23, clearing indirect metadata 0.18. |
| `queue_submit` | 1.7 | Submitting those command buffers (about 8 more per face). |
| Visibility (`check_visibility`) | 0.7 | Every entity tested against every view; runs in the main schedule. |
| Preprocessing setup | 0.8 | Bind groups, binned instance buffers and work items per view. |
| Pass recording | 0.5 | Opaque, transparent and upscaling draws. |
| `copy_faces` | 0.13 | |

- The cost is per view, not per object: original, which draws only Donington's large objects, pays most of it.
- GPU pass timestamps are not the cause: without them, original still adds 9.4 ms to the render schedule (two repeats, `cost4-*`).
- Three of the per-view systems do global work: clearing the indirect metadata and building the indirect parameters walk every view's batches, once per view. Bevy needs that order (each view clears, preprocesses, builds and draws in turn), so it cannot be dropped from outside Bevy.
- The transparent pass cannot be emptied either: the sky dome is a blended material.
- **Withdrawn cut (F676):** the faces skipped their output pass (`CameraOutputMode::Skip`) and `copy_faces` copied each view's own texture. Bevy's `prepare_view_targets` gives a camera with no output attachment and a clear colour no view target ("we can skip rendering entirely"), so the faces were not drawn at all: the cube stayed black, every reflection mixed toward black (the owner's playtest of 31 October: practically no reflection, black lamps), and the measured halving (+4 instead of +9 ms) was the faces not rendering. Found with a copy probe (no face ever had a view target) and a missing cube dump. Reverted in the next entry: the faces write their own targets again, as in F670.

**Cost with the faces drawn and cars batched** (2 November 2026, baseline 1080p, 3600 ticks, no GPU timestamps; private `cost6-*`). Render schedule CPU: off 4.6 ms and original 10.5 ms in quiet runs (main schedule ≤ 3.5 ms), so original adds about 6 ms (about 1 ms per face); 3 and 2 faces per frame 8.8 and 7.4 ms. High and ultra were measured only in loaded runs (main schedule 4.1–4.5 ms): 13.6–14.0 ms, against 6.6 ms for off in a loaded run. One run each; other sessions were building.

**Open items:**
- The per-view cost is Bevy's: a command buffer per render-graph system per view, and the indirect-parameter systems that redo every view's work once per view. Cutting it needs a Bevy change (one encoder per view, or building indirect parameters once).
- Fewer faces per frame is the option `GRID_CAR_REFLECTIONS_FACES` (section 4.1); whether to use it is the owner's decision.
- The phone has not been measured.

**Look.** Private `local/reflections/runs/s2-*`, 1080p enhanced, Lacetti against the Donington pit wall:
- The paint and windows reflect the wall, the barrier and the sky with the scene's geometry.
- The dented rear bumper shows its deformation in the reflection; with reflections off it is hardly visible.
- The paint reads strongly mirror-like, likely stronger than the original's, because the original's gates (4.2) are missing.
- The cube faces (dump) have the sky up and the ground down, and match the scene.
- Not checked yet: cracked and smashed glass in a frame, opponents' cars, the cockpit mirror, replays, the phone.

### 4.4 Static car reflections (F801 and later)

Backlog row 100's complaint (matte paint that reflects nothing) was the port's default `off`: the original always reflects something, the dynamic cube or, at its low setting, the track's static map.

**The original** [O, static analysis]:
- `track_manager_load_scene_nodes` (0x985550) clears the track manager's +0x3F20, then looks for the scene node `static_env_map` in the track's scenes. It takes the node's translation (node +0x80..+0x8C; the zero vector when no node is found) and calls `static_env_probe_create` (0x9853C0), which makes a 128-texel cube named `envmap`, cleared to grey 0.2 (the same kind as the water's probes, docs/WATER.md).
- `renderer_render_static_env_maps` (0x5FBA30) draws every such probe once while the race is set up: six faces, far plane 2000 m, the water hidden (0x64C9B0). With the env pass's `faces` at 0 it points the pass's cube (+0x84) at the static map; 0x5EABE0 does the same.
- `_TEnvironmentMap` (0x602FE0) then binds +0x3F20 when `faces` is 0, so every car samples the static map with the same car programs and constants as the dynamic cube.
- Data [O]: every race track saves a `static_env_map` node, in both land.pssg and tracksplit.pssg at the same world position (all 15 track folders; the test below prints them). For example Donington (290, 0, 183) and Washington (−330, 46, −635); Spa's is at the world origin (0, 0, 0). The frontend garages save one too.

**Current port policy** (`car_reflections::Level::Static`, AUTHORED)
- macOS, Android and integrated GPUs default to a static map. A baked grandstand would follow a car into an open field. Capture only the scene sky dome with its cloud texture and lighting at load time. The material still evaluates its sun highlight separately. Time-of-day changes after loading are not reflected in this frozen sky.
- The six 128×128 faces share the water capture schedule. Their cameras see only the vehicle sky layer at the dome origin. Only upward rays are copied. The lower hemisphere and a two-texel margin above the horizon keep the original's clear colour, 0.2 on display (`GRID_STATIC_SKY_CLEAR=linear`: 0.2 in linear light, as before), so painted landscape at the bottom of the dome stays out. Cars, trees, water and circuit geometry stay out. Dynamic reflection levels retain their moving cameras.
- Fixed scenery keeps its own map at the route's `static_env_map` node. The extra sky cube costs six sky views during warm-up and no new capture passes during the race. Shadow cascades are independent.
- Used where the water's probes are: track scenes with the source land drawn, not collision views. The opt-in local probe (`--reflections probe`) and the paint pilot (`--paint-environment`) replace it; a dynamic level with the probe is still an error.
- The test `every_track_saves_its_static_env_map` (ignored, needs `GRID_GAME_ROOT`) reads every track's node.

The frontend garages take the dynamic cube (the working one: the packed cube has no garage surfaces), centred on the parked team car (docs/GARAGE_WORLD.md "The cars in the garage").

### 4.5 Owner's rule: dynamic on a discrete GPU (7 December 2026), measured and held

**The decision.** The owner, 7 December 2026: on a powerful computer with a dedicated graphics card, dynamic reflections should be on by default. The coordinator's rule: a race that names no level takes `original` (6×256) when the render adapter is a discrete GPU (wgpu `DeviceType::DiscreteGpu`), `static` on any other adapter, on Android and on macOS; `--car-reflections` and `GRID_CAR_REFLECTIONS` always win. Before the switch, the FPS question: is `original` affordable on a discrete GPU at 1280x800 and 2560x1440 against the 100–120+ FPS goal; if not, report the numbers and a fallback first.

**Implementation (written, tested, not merged).** `car_reflections::Level::automatic` knows the adapter before the race app is built from the cached Vulkan enumeration that `texture_upload` already makes and wgpu's own ranking (`texture_upload::certain_vulkan_choice`: with the default high-performance preference a Vulkan discrete GPU always wins). Uncertain cases (a WGPU_* adapter override, no Vulkan discrete adapter) take `static`. A startup system logs the real `RenderAdapterInfo` and whether the assumption fits. Headless runs keep the static map, scenes without the source land keep none. Unit test `a_discrete_gpu_takes_the_original_cube`; on this PC it logged `default=original adapter_type=DiscreteGpu source=vulkan-probe` and `adapter="NVIDIA GeForce RTX 4070" ... fits=true`. Held unmerged because the measurement below fails the condition; the patch is private (`local/refl-ab/discrete-default.patch`).

**FPS** (i7-12700, RTX 4070 driver 32.0.16.2147, release exe of d46fcc4a; windowed, `auto_no_vsync`, native render height, autopilot, 3000 ticks, two runs per level in alternating order, under the exclusive gpu lock; `tools/trace_compare.py`). Median race FPS and median render-schedule CPU per frame:

| Track, size | static | original (6/frame) | original 3/frame | original 2/frame | original 1/frame | high (6/frame) | high 2/frame |
|---|---|---|---|---|---|---|---|
| Donington 1280x800 | 96–104 FPS, 8.9–9.1 ms | 28–30, 33–35 ms | 60–63, 15 ms | 72–73, 13 ms | 73 (one clean run), 13 ms | 46–49, 20–21 ms | 60–67, 14.5 ms |
| Donington 2560x1440 | 98, 9.5 ms | 22–28, 35–44 ms | 59–60, 16 ms | | | 44, 22 ms | |
| Washington 2560x1440 | 58, 16 ms | 11–21, 47–88 ms | 20–42, 23–48 ms | | | 22–32, 31–43 ms | |

- Observation: the cost is CPU in the render schedule, per view, as in 4.3. Resolution barely changes it (Donington `original` 28 FPS at both sizes; GPU time 10–12 ms).
- Observation: `original` costs more than `high` on forward tracks because `original` also runs the packed near and far probes (`packed_far`, `ordinary_packed`), so it draws more views than `high`.
- Some second runs were slower for every level (Donington static 2560 run 2: 60 FPS; Washington run 2s) while another `grid-app.exe` ran outside the locks; the table gives the clean runs where the two differ.
- Verdict: no dynamic level reaches 100 FPS on this PC. The cheapest, one or two faces per frame, costs about 30 FPS at 1280x800 (≈73 against ≈104). A resolution-dependent choice does not help, because the cost does not depend on resolution.

**Look** (matched crops, same exe, seed and tick; private `local/refl-ab/sheets/`). Whole-frame mean absolute difference, static against original: Donington 0.8–1.4, Haruna 0.4–0.7, Washington 3.0–3.2 (0–255 scale). On car crops: 2.5–7.6. With `original`, the glass and the lower paint reflect the actual surroundings (trees, grandstands, the road); with `static`, paint and glass are lighter and uniform because the track's single map is far from the car. Washington tick 1500 differs across the whole frame (16–27): its building textures were in a different state at capture, not reflections.

**Next.** The rule needs one of: (1) the per-view render cost cut first (4.3 open items: one encoder per view, indirect parameters built once), then `original` on a discrete GPU; (2) a cheaper dynamic default on a discrete GPU now, such as `original` at 1 or 2 faces per frame (≈73 FPS at 1280x800 on this PC); (3) `static` stays until (1).


**Outcome (8 December 2026).** Option (2) and then (1): section 4.6 cuts the views drawn per frame, and 4.7 cuts the cost of each view. The discrete-GPU rule from this section is now the default.

### 4.6 Cheaper dynamic reflections: the levers (8 December 2026)

**Request.** Owner, 8 December 2026: dynamic reflections must not cost this much performance. Apply several optimisations at once that do not visibly worsen the picture. Coordinator's targets on the RTX 4070:
- Donington 1280x800: the dynamic default within 10–15% of static.
- Washington: no worse than static minus 15%.

**Where the cost was.** Section 4.3 still applies: `original` draws 17 views per frame:
- six working cube faces;
- six packed near faces (`ordinary_packed`);
- five packed far faces (`packed_far`).

Each view costs a fixed amount of render-schedule CPU, so the cost does not depend on resolution (4.3, 4.5).

**Levers.** Code: `crates/grid-app/src/car_reflections/slice.rs`. Each lever has its own development variable; `0` or `turn` switches that lever alone off.

| Lever (brief) | Setting | Default | What it does |
|---|---|---|---|
| 4 fewer views | `GRID_REFL_WORKING_IDLE` | `1` | The six working faces stay idle while the materials sample the packed near cube. They wake in the same frame the receiver falls back to them. |
| 1 slicing | `GRID_REFL_NEAR_PER_FRAME` | `2` (4.9; `1` before) | Packed near faces redrawn per frame by priority (6 is unsliced). The motion scheduler picks the faces whose content changed most. |
| view face (4.9) | `GRID_REFL_VIEW_FACE` | `extra` | The packed near face that looks from the car toward the camera is redrawn every frame, on top of the faces above. `0` turns it off. |
| 1, 5 slicing and reuse | `GRID_REFL_FAR_EVERY` | `3` | One packed far face every N frames. With the 4.8 scenery lever off, a full far round takes 15 frames and all faces of a round use the heading latched when the round began. With it on (the default), only the four sky faces form the round (12 frames), each drawn with the current heading. |
| scenery face (4.8) | `GRID_REFL_FAR_GEOMETRY_EVERY` | `1` | The far face that holds the scenery beyond 15 m (−Z) is drawn every N frames, outside the sky round, and the far image is refiltered after every far draw. |
| compose (4.8) | `GRID_REFL_COMPOSE` | `1` | Packed near faces store only their near geometry; every frame a compose pass puts it over the current far background. |
| 1 order | `GRID_REFL_ORDER` | `motion` | With fewer than six working faces per frame (`GRID_CAR_REFLECTIONS_FACES`): motion order instead of plain round robin. |

- A sliced cube redraws every face at once when its centre jumps more than 8 m in one frame: a replay seek, a restart, or a change of focused car.
- Routes with a timeline (Le Mans 24's day cycle) and same-frame validity are sliced too (December 2026, [F1446](../log/F1446.md)). Before, they redrew all views every frame. A sliced face keeps its last complete image. The strict writer check, which requires every timeline writer to be queued and bound before a face counts as drawn, still applies to each face as it is drawn. Le Mans 24: 31.8 → 41.7 FPS. The sky band in the player car's body reflection lags the day cycle by up to one slicing round, and the crop shows it slightly flatter (worst 160 px crop: max 81, mean 0.78).
- The render thread's parallel encoder finish (F935/F965, `GRID_BEVY_PARALLEL_FINISH`) was on only on the phone. It is now on on every platform (`mobile.rs` `init_threads`), because every extra view adds encoders to finish.
- Levers 3 (less geometry) and 6 (low resolution with mips) are not used:
  - Resolution does not change the cost (4.5).
  - The views already draw only the selected objects (4.3).

**FPS.** Same setup as 4.5: release exe, windowed, `auto_no_vsync`, native render height, autopilot, 3000 ticks, two runs in alternating order under the exclusive gpu lock. The table gives median race FPS. Private logs: `local/refl-cheap/fps1`, `fps2`, `fps3`.

| Variant | Donington 1280x800 | Washington 1280x800 |
|---|---|---|
| static, no parallel finish (old default) | 94–108 | 85 |
| original, unsliced (old) | 29–31 | 25 |
| original + parallel finish | 48 | 38 |
| + working idle | 44 | 37 |
| + near 2/frame | 54–55 | 46 |
| + near 2, far every 2 | 80 | 67 |
| + near 1, far every 3 | 89–90 | 74 |
| near 2, far 2, parallel finish | 104 | 100 (one run) |
| **static + parallel finish** (fps2) | 133 | 104–106 |
| **default: near 1, far 3, parallel finish** (fps2) | 114 (−14%) | 94–95 (−9%) |
| near 2, far 2, parallel finish (fps2) | 101–105 (−22%) | 88 (−16%) |
| final exe, default (fps3) | 96–111 | 93–96 |
| final exe, static (fps3) | 113–125 | 84–99 |
| final exe, unsliced original (fps3) | 36–41 | 36–38 |

- Observation: the default reaches the targets in the fps2 pair, at −14% on Donington and −9% on Washington.
- fps3 ran on the final exe while other agents' jobs were busy on the PC. Its run-to-run spread is ±10%, so its ratios are less reliable than fps2's.

**Look.** All comparisons use matched frames: the same exe, seed, camera and tick.
- Still crops: private `local/refl-cheap/shots/fin-{don,was,har}-3000-*-{orig,default,static}.png` and the sheets in `local/refl-cheap/sheets/`.
- Motion: `--motion-capture` of 300 frames at a fixed 60 fps of the chase camera from tick 2800 (`--render-fps 60`), shown every second frame at 30 fps (5 s). Animated WebPs place the variants side by side, the full frame and a car crop:
  - `local/refl-cheap/anim/{don,was}-full.webp`: original, default, static;
  - `local/refl-cheap/anim/{don,was}-car.webp`: original, default, static, near 2 + far 2, near 2.
- Car crop against `original`, mean absolute difference on the 0–255 scale:

  | Variant | Donington mean (max) | Washington mean (max) |
  |---|---|---|
  | default | 0.20 (0.29) | 0.07 (0.13) |
  | near 2 + far 2 | 0.18 | 0.06 |
  | near 2 | 0.07 | 0.02 |
  | static | 4.4 | 2.8 |

- Popping: the frame-to-frame change of each variant minus that of `original`, maximum over the sequence. The default stays at or below 0.03 on both tracks; static reaches 0.36. No lag or popping is visible in the WebPs.
- Verdict: the sliced default looks like `original` in motion. It is more than twenty times closer to it than `static` is.

**Default.** When a race names no level, a discrete GPU takes `original` with these levers (the 4.5 rule); any other adapter, Android and macOS take `static`. `--car-reflections` and `GRID_CAR_REFLECTIONS` always win.

### 4.7 One command encoder per view (8 December 2026)

**Request.** Owner, 8 December 2026: cut the per-view cost first.

**The cost.** Upstream Bevy 0.19 gives every render system in a camera schedule its own wgpu command encoder. Each encoder is finished and submitted as its own command buffer, and wgpu does fixed work for each buffer: wgpu-core opens an internal transit buffer and merges the trackers. With `original` unsliced, one frame has 17 views and 256 command buffers; the static map has 21.

**The change.** It is a vendored patch, described in `third_party/README.md` under bevy_render, "CAR_REFLECTIONS 4.7".
- `ViewEncoder` gives all render systems of one `Core3d` or `Core2d` run a single open encoder.
- A system that adds a finished buffer closes the encoder in front of that buffer, so the command order is upstream's.
- Those two schedules run single-threaded while the switch is on, as on the phone since F983, so the systems run in their apply order.
- On by default on every platform (`mobile.rs` `init_threads`); `GRID_BEVY_VIEW_ENCODER=0` restores upstream.

**Test.** `crates/grid-app/tests/view_encoder.rs` runs nine chained render systems that mix encoder steps with added buffers. It checks on the GPU that every step ran right after the one before it, and that the shared run makes 8 buffers where upstream makes 13. It passes on the RTX 4070.

**Pixels.** Shots of the encoder on against off at the same tick and seed: 0 differing pixels in all five pairs (Donington: unsliced original, default, static; Washington: unsliced original, default). Private: `local/refl-cheap/shots/ve-*`.

**Cost.** Release exe sha256 `3978563771f0…`, same setup as 4.6; private logs `local/refl-cheap/fps4`.
- The table gives the median render-schedule CPU per frame (ms) and the command buffers per frame.
- Several runs in this set were held at exactly 60 FPS by a cap outside the game: the display is 165 Hz and the present mode had no vsync. That is most likely the driver's frame cap for a background window while the PC was in use. Its FPS figures are therefore given only for runs that were not capped.

| Variant | Donington render ms (buffers) | Washington render ms (buffers) | FPS, uncapped runs |
|---|---|---|---|
| unsliced original, upstream encoders | 22.1–24.8 (256) | 29.7–33.5 (260) | Don 39–43, Was 29–33 |
| unsliced original, one encoder per view | 12.0–13.8 (23) | 18.5–20.7 (23) | Don 76, Was 45–51 |
| default levers, upstream encoders | 10.6–11.3 (40) | 12.9–13.3 (42) | Don 82–87, Was 71 |
| default levers, one encoder per view | 10.5–10.7 (7) | 11.0–12.6 (7) | Don 85–87, Was 73–84 |
| static, upstream encoders | 8.6–8.9 (21) | 10.8–11.8 (23) | Was 77 |
| static, one encoder per view | 8.6–9.7 (6) | 10.7–12.5 (6) | Don 91, Was 73 |

- Observation: one encoder per view almost halves the unsliced original's render CPU, `r_encode` 10 → 3.3 ms and `r_submit` 5.8 → 3.4 ms on Donington.
- For the default and static it is neutral to slightly better, within the run spread. With the levers on, few views remain to share an encoder.
- With fewer, longer encoders the parallel finish has less to spread, so `r_submit` rises (default 1.8 → 2.8 ms) while `r_encode` falls (3.1 → 1.9 ms).
- Lazy transit buffers (`GRID_WGPU_LAZY_TRANSIT=1`, F943) on top: Donington render 9.7–10.0 ms against 10.5–10.7; the Washington runs were capped. It stays off and was not measured further.
- Defaults kept: the motion check in 4.6 shows the levers at 0.2/255 of the unsliced cube. Unsliced, still 2–3 ms of render CPU more than the default even with one encoder per view, would buy no visible gain.

**Still per view.** Clearing the indirect metadata and building the indirect parameters still walk every view's batches once per view (4.3). The next cut would build them once per frame.

### 4.8 Smooth reflections: the scenery face every frame and composed near faces (18 December 2026)

**Request.** Owner, 16–17 December 2026 (backlog row 440): car-body reflections look choppy, most visibly on Shibuya at night. Wanted: smooth them without a large frame-rate cost.

**Cause (measured).** Motion captures of the chase camera (`--motion-capture`, 240 frames at a fixed 60 fps, 1280x800, from tick 2800, the same exe and seed for every variant) compared with redrawing every packed face every frame (`GRID_REFL_NEAR_PER_FRAME=0 GRID_REFL_FAR_EVERY=0`, "all"). Metric: the number of pixels in the car crop (520,400 to 980,740) that differ from "all" by more than 24/255.
- With the 4.6 levers, the far round redraws the scenery face (−Z, all scenery beyond 15 m) only once every 15 frames, and refilters the far image into the near backgrounds only when the round ends. On Shibuya night, the lit buildings and signs in the rear window and on the boot slide with the car for 15 frames, then snap: the difference builds up to 2548 pixels and drops at once (mean 391).
- Near slicing adds a smaller 6-frame sawtooth: each near face copies its background when it is drawn, so the far image under it is up to 6 frames old.
- Interpretation: on Donington by day the same sawtooth is almost invisible (mean 5 pixels, max 52), because the scenery beyond 15 m is low-contrast sky and grass. Night tracks with bright point lights show it most.

**The change.** Code: `car_reflections/packed_far.rs`, `packed_far/copy.rs`, `copy.wgsl`, the new `compose.wgsl`, and the levers in `slice.rs`.
- Scenery face (`GRID_REFL_FAR_GEOMETRY_EVERY`, default 1). The −Z far face is drawn every N frames outside the round. The four sky-only faces keep the round, one face every `GRID_REFL_FAR_EVERY` frames.
  - Every far face is drawn with the current heading and records it (`FarHeadings`).
  - The refilter (`copy.capture`) reads each far layer with that layer's own heading, so faces drawn at different times still line up. With equal headings the result is identical to before.
  - Once every far face exists, the refilter runs after every far draw instead of once per round.
- Compose (`GRID_REFL_COMPOSE`, default on). A sliced near face is cleared to transparent black instead of being seeded with its background, so its image holds only near geometry.
  - The near-geometry shaders discard texels with alpha ≤ 63/255, so a drawn texel always has alpha above 0.
  - A compose pass (`copy.compose`) writes the published near face: near geometry where alpha is above 0, else the current background from the refilter. It runs for the drawn face, and for all five non-down faces after every refilter.
  - The down face (3) renders its own sky and is not composed.
  - Check: unsliced near faces with compose on against off gave 0 differing pixels over all 240 frames.
- Setting either variable to `0` restores the 4.6 behaviour of that lever.

**Look.** Same crop and metric, Shibuya night (mean / max differing pixels per frame against "all"):

| Variant | Mean | Max |
|---|---|---|
| 4.6 default | 391 | 2548 |
| scenery every frame | 87 | 962 |
| scenery every 2nd frame | 103 | 1021 |
| **scenery every frame + compose (new default)** | **46** | 956 |
| scenery every 2nd frame + compose | 55 | 956 |

- Donington: 4.6 default 5 (max 52), new default 1 (max 20).
- The new default's series stays flat except one spike at frames 26–28 (also present with the scenery face alone) and small 6-frame dips. Those dips come from near geometry within 15 m, which is still up to 6 frames old (one near face per frame).
- Private evidence: matched motion crops `local/refl440/crops/{shib,don}-all-def-g1c.webp` (left to right: all, 4.6 default, new default) and a still `crops/shib-f42-all-def-g1c.png`. Captures in `local/refl440/cap/fx-*`; metrics in `local/refl440/analyze5.txt`.
- Verdict: the new default converges toward "all". It removes the periodic snap and changes nothing else in the look.

**Cost.** Release exe `EC8801C23D3F` (sha256 prefix), RTX 4070, Enhanced, windowed, `auto_no_vsync`, autopilot. Two ABBA runs per track under the exclusive gpu lock. The table gives median race FPS; render_ms is render-schedule CPU and gpu_ms is GPU time per frame. Private logs `local/refl440/t/`, summary `local/refl440/time.log`.

| Track, resolution | 4.6 default FPS (render / gpu ms) | new default FPS (render / gpu ms) | scenery every 2nd + compose | all every frame |
|---|---|---|---|---|
| Donington 1920x1080 | 67.7 (14.23 / 7.59) | 66.1 (14.49 / 7.78) | 66.9 (14.32 / 7.75) | 62.1 (15.42 / 8.29) |
| Donington 2560x1440 | 66.4 (14.57 / 11.41) | 65.3 (14.79 / 11.44) | 65.0 (14.85 / 11.61) | 58.4 (16.50 / 12.16) |
| Shibuya night 1920x1080 | 60.9 (15.91 / 7.31) | 59.8 (16.09 / 7.41) | 60.0 (16.07 / 7.38) | 56.1 (17.22 / 7.90) |
| Shibuya night 2560x1440 | 61.8 (15.52 / 10.76) | 59.8 (16.00 / 10.85) | 60.7 (15.84 / 10.82) | 56.7 (16.98 / 11.28) |

- Observation: the new default costs 1.1–2.0 FPS (render +0.18–0.48 ms, GPU +0.03–0.19 ms). Redrawing everything every frame costs 4.8–8.0 FPS.
- The frame rate in this run is bound by render-thread CPU (row 452), not by the GPU; these runs are below the 100 FPS target for reasons outside this change.
- Scenery every 2nd frame costs about the same within run spread and looks slightly worse, so every frame is the default.

**Platforms.** The levers apply wherever `original` reflections run: the discrete-GPU desktop default. Android and macOS default to `static` (4.6), which this change does not touch.

### 4.9 No jerking silhouettes: the view face every frame and two near faces (18 December 2026)

**Request.** Owner, 18 December 2026 (backlog row 474): at the start of a race, silhouettes reflected in the rear lamps and bumper move across them unevenly, in jerks. Seen on the Aston Martin DBR9 at Le Mans, chase camera, standing start, opponents close by.

**Cause (measured).** Opponents within 15 m are drawn only into the packed near faces. With 4.8's default one near face per frame (the motion scheduler picks by age × weight), each face waits several frames between draws.
- The age log of the old default (`GRID_REFL_AGE_LOG=60`, the longest wait of each near face per 60 frames, order +X −X +Y −Y +Z −Z) on Le Mans gives worst waits of 4–6 frames for the side faces, 6 for the up face and 9–11 for ±Z once the car moves.
- The rear lamps and bumper seen from the chase camera reflect mostly the face that looks from the car toward the camera (the view face, −Z here) and the side faces at the corners. An opponent's silhouette in them stands still for 4–11 frames and then jumps: a sawtooth against "all".
- Row 475's 24-frame beat is a separate thing: the capture clock steps 16.667 ms a frame and the simulation tick is 16 ms, so every 24th frame advances two ticks. On "all" the sky and the rear window change about 1.5× more on those frames and the road does not, so the camera or the far view steps with the extra tick. That is not a reflection defect (row 487).

**The change.** Code: `car_reflections/slice.rs` and `packed_far.rs`.
- View face (`GRID_REFL_VIEW_FACE`, default `extra`): `follow` finds the near face that looks from the cube centre toward the camera (`view_face`) and the scheduler draws it every frame on top of the faces it picks by priority. With the camera inside the car (cockpit) there is none.
- Two near faces per frame by priority (`GRID_REFL_NEAR_PER_FRAME`, default 2 instead of 1).
- Together this is 3 near views a frame, against 6 for unsliced faces.
- `GRID_REFL_AGE_LOG=N` prints `car_reflections near_face_ages` every N frames: each near face's longest wait. The unit test `the_view_face_is_drawn_every_frame_and_no_geometry_face_waits_long` caps the wait of every geometry face at 5 frames for straight, diagonal and standing motion. The down face (3) renders sky only, never near geometry, so its longer wait is harmless.
- `GRID_REFL_VIEW_FACE=0 GRID_REFL_NEAR_PER_FRAME=1` restores 4.8. Check: that combination on the new exe gave 0 differing pixels against the 4.8 default exe on Le Mans, Donington and Shibuya over all frames.

**Longest wait per near face** (frames, the maximum of the 60-frame age lines over 300 frames; 1 = drawn every frame). Same captures as the look table:

| Track, car | 4.8 default (+X −X +Y −Y +Z −Z) | new default | view face |
|---|---|---|---|
| Le Mans, DBR9 | 6 6 6 89 11 11 | 3 3 3 31 4 1 | −Z |
| Donington, middle of the grid | 10 9 6 91 6 6 | 1 4 3 32 3 3 | +X |
| Shibuya night | 6 6 7 108 8 8 | 2 2 3 37 3 1 | −Z |
| Milan, BMW 320si, middle of the grid | 6 6 7 103 6 6 | 3 3 3 41 3 3 | −X, then +Z |

**Look.** Motion captures (`--motion-capture 250,300`, 1920x1080 at a fixed 60 fps, Enhanced, the same exe and seed for every variant), compared with "all" (`GRID_REFL_NEAR_PER_FRAME=0 GRID_REFL_FAR_EVERY=0`). Metric as in 4.8: pixels that differ from "all" by more than 24/255 per frame, frames 150–299, in the rear box (380,540 to 880,660: lamps and bumper) and the car box (300,380 to 980,700). Mean / max per frame:

| Track | 4.8 default rear | new rear | 4.8 default car | new car |
|---|---|---|---|---|
| Le Mans, DBR9 | 251 / 1003 | **50 / 326** | 359 / 1104 | **94 / 364** |
| Donington | 73 / 635 | **26 / 613** | 192 / 1867 | **113 / 2050** |
| Shibuya night | 25 / 82 | **4 / 18** | 120 / 311 | **26 / 168** |
| Milan, BMW 320si | 8 / 104 | **2 / 35** | 101 / 2706 | **38 / 2418** |

- The levers alone on Le Mans (rear mean / max): view face only 127 / 514, two near faces only 106 / 707, both 50 / 326. The view face does most for the centre and right corner, the second face for the sides; the defaults take both.
- The remaining spikes are one or two frames when an overhead object enters the reflection: the start gantry on Donington (frames 192–207, in the boot under the wing) and a bridge on Milan (frame 266, rear window). Both are as large in the 4.8 default; the up face and the far faces still lag one to three frames there (row 488).
- Private evidence: motion crops `local/refl474/anim-{lm,don,shib}-rear.webp` (left to right: 4.8 default, view face only, new default, all), a strip `strip-lm-282-287.png`, captures `cap/fin-*` and `cap/fx-*`, metrics `look2.txt` and `look3.txt`.
- Verdict: the new default converges toward "all"; nothing else in the look changes.

**Cost.** Release exe `0AD6490639E4` with the levers set by environment (the final exe `11065EE4D90E` only changes the defaults; 0 pixels apart). RTX 4070, Enhanced, windowed, `auto_no_vsync`, autopilot, exclusive gpu lock, ABBA order. Median race FPS (render_ms / gpu_ms) of the clean second run; the first run was disturbed by other work on the PC. Private logs `local/refl474/t/`, summaries `time.log` and `time2.log`.

| Track, resolution | 4.8 default | view face only | two near faces only | **new default** |
|---|---|---|---|---|
| Donington 2560x1440 | 64.3 (15.04 / 10.63) | 61.5 (15.75 / 10.95) | 63.4 (15.20 / 10.95) | **62.6 (15.26 / 11.00)** |
| Shibuya night 1920x1080 | 58.8 (16.31 / 7.18) | 57.9 (16.77 / 7.26) | 57.6 (16.69 / 7.23) | **57.4 (16.80 / 7.29)** |
| Shibuya night 2560x1440 | 58.9 (16.31 / 10.55) | 58.0 (16.43 / 10.67) | 55.6 (17.17 / 10.57) | **56.4 (16.64 / 10.66)** |

- Donington 1920x1080: the new default 63.3 (15.10 / 7.46); the 4.8 default did not finish within the lock window, so there is no pair.
- Observation: the new default costs 1.4–2.5 FPS (render +0.2–0.5 ms, GPU +0.1–0.4 ms), about the same as 4.8's change. Each extra near view costs about 0.15 ms of render CPU and 0.05–0.07 ms of GPU. Run spread is about 1 FPS, so the single-lever columns do not rank against each other.
- As in 4.8, these runs are bound by render-thread CPU (row 452).

**Platforms.** As 4.8: only where `original` reflections run (the discrete-GPU desktop default). Android and macOS default to `static`, which this change does not touch.

### 4.10 The recesses without the layer (row 670)

The overlay draws the original's whole car program, not only the mirror image.
Where it is not drawn (the phone's look, `--car-reflections off`, the
Performance test's `reflections`), the parts used to show their colour maps as
they are. Those maps are nearly white in the engine bay, behind the bumpers and
on the rims. The packed map darkens them, and it was read only by the overlay.

`car_baked_shading.rs` applies the terms that do not depend on the light once,
at load, to each colour map that has its own packed map (`lac_main.tga` and
`lac_main_m1.tga`):

- [O] the occlusion `1 + OcclusionMapScale * (green - 1)`;
- [O] the metal gate `saturate((alpha - 0.3) * 8)`; [AUTHORED] its darkening
  `saturate(n·v + falloff)` as the mean over what a viewer sees of a round part;
- [O] the share `mix(FresnelMin, FresnelMax, t) * saturate(2 * alpha)` that the
  reflection replaces; [AUTHORED] t = 0.15 and surroundings of 0.3 of a lit white.

[AUTHORED] Body paint takes only the occlusion. It mostly mirrors the sky, which
gives back about what the other two terms take away; with them the 350Z's roof
turned olive.

Both maps use the same UVs, and the program multiplies encoded values. One atlas
holds the paint, the bare and the shiny metal, so each texel takes the terms of
the material whose triangles cover it. Glass, lamps and materials without the
program keep their texels. Where parts share a place in the atlas, the low levels
of detail (few materials for the whole car) give way to the full car's parts, and
those to its paint. The sun's metallic highlight, the dust, the scratches and the
mirror image stay out.

**The relief and the warmth of the bare metal (row 696).** The pressed ribs, frames
and bolts under the bumpers exist only in the body normal map (`main_nm`), at full
weight on the bare materials and at practically none on the paint of all 44 cars;
without the map the desktop's panel is as smooth as the phone's was. So the bake adds:

- [O] the program's light (sun, back, ambient, as `source_light`) on the mapped
  normal as a share of the light on the smooth panel, [AUTHORED] averaged over the
  car's headings, with the track's light at the start of the race;
- [O] the metal falloff on the mapped normal, [AUTHORED] for a viewer in front.

Their warm colour is the track's sun (Donington 2.16, 1.86, 1.24), which the baseline
draws white. White paint clips to white in that light, darker metal keeps the colour.
It must not go into the map: on Haruna the grid stands in the shade, where the desktop's
metal is bluish and a warm map turned it orange. So the materials that draw the body
atlas with the program's terms, all but the paint, colour the sunlight itself (`SunTint`, by
`attenuation_color` in bevy_pbr's directional loop, in a shader variant that only these
materials take, third_party/README.md): the sun's
colour on [AUTHORED] a metal of 0.4, clipped as in the 8-bit target, decoded and
brought to the brightness of white. The colour is that of the start of the race.
Rims, tyres and brake discs have maps of their own and take neither the colour nor any
other change of row 696: warm wheels looked wrong to the owner on the phone, where the
tyres turned brown too, which the desktop's dust and reflections hide.

The ribs are two to four texels wide. The phone's mip skip took two levels from the
1024 atlas, which blurred them away, so a car's `_main` map now loses one at most
(`texture_upload::image_car`); the livery's letters gain from it too.
`GRID_CAR_RELIEF=0` gives the former look, with both levels skipped.

The maps keep their size and format, so a frame costs nothing. On the phone only
the levels that it uploads are computed. With the layer drawn the maps are left
alone. `GRID_BAKED_CAR_SHADING=0` turns it off for comparisons.
