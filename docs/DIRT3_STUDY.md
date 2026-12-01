# Dirt 3 study: formats against our readers, lamp halos and windscreen glints

Backlog row 156 (owner request 2026-11-27, F969). This is a read-only study of the owner's own Steam install of
DiRT 3 Complete Edition, at `C:\Program Files (x86)\Steam\steamapps\common\DiRT 3 Complete Edition`.
`game_version.xml` gives build 1.0.0a; the install also has a `FeralShaders/` folder.

The rules (owner, 2026-11-24 and 2026-11-27):
- Dirt 3 files may be studied, but never shipped or copied into the repository or public artifacts.
- Its executables are never run.
- Extracted data stays under ignored `local/`. Here that is `local/dirt3/`: inventories, decoded binary XML, and shader disassembly.
- Anything Dirt 3 suggests is non-original for DRIG. Whether DRIG adopts it is the owner's call.

Markers: **[O]** is an observation from the files. **[I]** is an interpretation that the files do not prove.

## 1. Method and tools

- `tools/survey_ego_install.py` classifies every file by its leading bytes. It walks each raw PSSG file's framing and records:
  - node and attribute names;
  - shader group and program ids;
  - failures.

  It ran on both installs with Python 3.14 (`py -I`). The reports are `local/dirt3/inv-dirt3.json` and `local/dirt3/inv-grid.json`.
- Shader groups were listed from the SHADERGROUP nodes. Programs were disassembled with the D3D9 disassembler that `tools/disassemble_grid_shader.py` already uses. Dirt 3's dx9 programs keep their code in `SHADERPROGRAMCODEBLOCK`, so the packed-shader tool's binary-block path does not apply. The output is in `local/dirt3/shaders/*.asm`.
- `grid-binxml` (our Rust reader, from a main-checkout release build) decoded the little-endian binary XML files. Output is in `local/dirt3/binxml/`.
- Plain-text XML (`light_definitions.xml`, `light_placement.xml`) was read directly.
- `dirt3_game.exe` was only scanned for strings. It was never run.

## 2. Format inventory against our readers

| | GRID (2008) | Dirt 3 CE | Our readers on Dirt 3 |
|---|---|---|---|
| Files | 22,375 | 12,644 | |
| Archive | `win_000.000` + `win_000.nfs`, `raceload.jpk` | no big archive: loose files plus `win_000.nfs` and `compat.bin` (289 MB); `raceload.jpk` and 191 `.jpk` | **[O]** JPK magic is the same; not opened with `grid_formats::jpk` in this study |
| PSSG | 2,152 files (`.pssg`, `.ens`), all raw framing; all walk | 4,524 files, all raw framing (big-endian schema, then nodes) | **[O]** all 4,524 walk without error with the same framing rules `grid_formats::pssg` uses |
| PSSG node types | 123 | 92 | see §2.1 |
| Binary XML (`1a 22 52 72`, little-endian) | 1,001 | 2,089 | **[O]** `grid-binxml` decodes them (e.g. `tracks/generic/night_effects.xml`) |
| Binary XML, big-endian (`72 52 22 1a`) | 0 | 1 (`tracks/generic/lighting_night.xml`) | **[O]** rejected: "expected GRID binary XML magic". The size field (0x15e8 = file length − 8) and tags have the same layout, byte-swapped |
| "\0BXML" containers (`00 42 58 4d 4c`, `01 42 58 4d 4c`) | 0 | 315: track wind (`basewind*.xml`), car damage (`.nd2`), `surface_materials.xml`, `wet_materials_remap.xml`, `ai/catchup.xml`, `system/trigger_system.xml`, cloth (`.clo`) | **[O]** no reader; a different container from GRID's binary XML |
| Plain XML | 765 | 2,278 (incl. `light_definitions.xml`, every `light_placement.xml`) | text |
| Audio | `.wip`, Ogg | `.bdl` banks ("bndl", 272), `.wip`/`.wim`, `.dic` ("DIC1") | not compared |
| Frontend textures | | `.tpk` (427, header `65 00 00 00`) | no reader |
| Shader packs | `shaderpack/shaderpack.pssg` | `dx9/shaderpack/{shaderpack,postprocess,ui}.pssg`, `dx11/shaderpack/…`, `shaderpack_dev` | **[O]** same SHADERGROUP / SHADERGROUPPASS / SHADERPROGRAM schema; dx9 programs are `HLSLBinary` code blocks |

**[O]** Track layout is `tracks/locations/<country>/<location>/route_N/`, with per-route light data (§3.1); GRID uses `tracks/<region>/<track>/`. Cars are `cars/models/<id>/`.

### 2.1 PSSG node types

**[O]** Same framing, a different set of node types; each list is the types found in one install only:

- **Only Dirt 3:** `NeAnimPacket_B4`, `NeAnimPacket_L1` and their data nodes (more packed-animation variants), `MATRIXPALETTEJOINTRENDERINSTANCE`, `FEATLASINFO`/`FEATLASINFODATA` and `PNTEXTURESCALING` (frontend).
- **Only GRID:** the older keyed animation nodes (`NEANIMATION`, `NEANIMCHANNEL_*`, `NEANIMKEYS`, `NEANIMKEYDATABLOCK`, …), the `TEMPLATE*` entity, rigid-body, cloth and constraint nodes, `TEXTUREMIPMAP`, `VISIBLERENDERNODE` and `SHADERPROGRAMBINARYCODEBLOCK`.
- **Attributes that differ on shared nodes:**
  - `SHADERGROUPPASS` gains `blendOp`/`blendOpAlpha`, two-sided stencil state and `hullProgram`/`domainProgram` (DX11) in Dirt 3;
  - `MATRIXPALETTERENDERINSTANCE` drops GRID's `streamOffset`/`indexOffset`/`…FromOffset` attributes for `jointCount`;
  - `SHADERPROGRAMCODE` loses `binaryCodeSize`;
  - frontend `FEEVENT*` nodes use `duration` where GRID has `durationIntan`/`durationOuttan`/`durationOverride`.

**[I]** Our PSSG tree reader would open Dirt 3 files structurally. Readers that need the GRID-only attributes would not: mesh streams in `MATRIXPALETTERENDERINSTANCE`, and shader binaries in `SHADERPROGRAMBINARYCODEBLOCK`. Each would need a Dirt 3 path.

### 2.2 Shader groups

**[O]** The main pack has 434 shader groups in Dirt 3 and 366 in GRID; counting all packs and assets, the totals are 815 and 465, of which 136 share a name. The groups that matter here are:

| Group | Dirt 3 | GRID |
|---|---|---|
| `light_volume` (per-light volume mesh) | yes | **no** |
| `volumetrics`, `volumetrics_instanced`, `volumetrics_compose` | yes | **no** |
| `StreakPrePass`, `StreakDS`, `StreakHMerge` (bloom streaks, `postprocess.pssg`) | yes | **no** |
| `streakVerticalBlurPass0..2` (ambient-occlusion blur, not bloom) | yes | yes |
| `interior_windscreen_envFX` | yes | **no** |
| `carglass` | yes (`fp_glass`, `fp_glass_wet`; takes `_TScreenReflection`) | yes (`fp_glass_windows`; no screen reflection input) |
| `car_light_glass` | yes (`headlightEmissiveParams`) | yes (no emissive parameters) |
| `envmap_cube` | yes | yes |

## 3. Lamp halos [O unless marked]

### 3.1 Data

- `tracks/generic/light_definitions.xml` (plain XML) holds 48 `Light_Type` entries: 23 Spot, 19 Omni, 2 Proj_Spot and 4 Proj_Spot_Damage. 30 of them have `hasVolume="1"`. Their attributes:
  - `colour`: RGB, or `lightmap0/1/2` for sponsor colours;
  - `multiplier`, `farAttenEnd`, `falloff`, `hotspot`;
  - `hasVolume`, `hasInfluence`;
  - `volume_curve`, `volume_density_multiplier`, `volume_brightness_multiplier`, `start_distance`;
  - `meshType` (sphere or cone), `Texture`, `rotation_speed`.

  For example, `Core_StreetLight_1` has multiplier 0.75, far attenuation 15 m, falloff 84.3°, hotspot 35.4° and a volume starting 0.6 m from the lamp. Car lamps are entries too: `headlight_glow` has a volume and no influence, with volume density 3.43.
- `route_N/light_placement.xml` (plain XML) exists on 103 routes, with 4,657 instances of 25 types in total. Instances are grouped under `<point>` (omni) or `<spot>`, then `<type name=…>`, then `<instance id ornament_id vis_id world="16 floats">`. The world matrix is row-major with the translation last. Lights are tied to ornaments and to visibility cells. The most-placed types are `Kenya_Lantern` (620), `Norway_Stad_Speak_a` (574), `Core_Flood_1` (535) and `Aspen_uplight` (402). There are also jeep head and tail lights placed as static lights.
- 39 routes ship `light_textures.pssg` (one projector texture, e.g. `location.tga`). 14 locations ship `lighting_night.xml`, the night lighting rig; one copy is big-endian binary XML.
- `tracks/generic/night_effects.xml` (little-endian binary XML) holds the night postprocess:
  - tone map: target luminance 1.017, adaptation range 0.01..4;
  - `BloomFromDsX4`: thresholds 0.156..0.832, intensity 1.05, `mixStreak` 0.11, `streakThreshold` 3.0, `streakChromaticity` 0.50;
  - motion blur;
  - a colour-balance tint of (81, 131, 206).

### 3.2 Rendering

The halo is a **mesh drawn per light**, not a screen-space pass.

- `light_volume` draws an engine-built cone or sphere per light, with POSITION, NORMAL and TANGENT streams, in layer `volumetrics`. It has four passes:
  1. `vs_volume` + `fs_volume`, blend `SRC_ALPHA` / `ONE_MINUS_SRC_COLOR` (additive, screen-like): the full-resolution halo.
  2. `vs_volume` + `fs_volume_low_res`, blend `ONE` / `ONE` with op `MAX`: the same halo into a low-resolution buffer.
  3. `vs_volume_env` + `fs_volume_cheap`: halos drawn into the environment map.
  4. `vs_volume_refl` + `fs_volume_cheap`: a reflection pass whose vertex program also takes `distanceFade`.
- `fs_volume` computes, per pixel:
  - **density noise**: (3D noise at one coordinate + 0.25 × 3D noise at a second − 0.5) × `volumeParams.x` + 1, giving drifting dust or mist;
  - **soft intersection**: saturate(volume depth − scene depth × scale), so the volume fades where it meets geometry instead of cutting hard;
  - **edge softness**: |N·V|³ from the interpolated normal and view vector, so the cone's silhouette is transparent and its core dense;
  - the product of these, times the vertex colour. The vertex colour is light colour × multiplier × a profile along the cone axis × fog and haze transmission. `vs_volume` shapes the profile with `instanceVolumeParams` (`volume_curve`, `start_distance`) and fades it by view angle with `coneAxisFadeParams`.
  - Output is encoded as HDR (x·k / (x·a + 1)), so the bloom (and the streaks, through `mixStreak`) spread it further.
- `fs_volume_cheap` keeps only the edge term, scaled by `lightEmitterMultiplier.z`: no noise and no depth.
- `volumetrics_compose` is a full-screen pass. It upsamples the low-resolution volume buffer with a depth-aware blend (`TDepth` against `TDownsampledDepth`), which keeps edges clean at half or quarter cost.
- `volumetrics` and `volumetrics_instanced` are the authored-mesh variant: artist meshes with a COLOR stream and sponsor colours. They use the same family of fragment programs.

**[I]** Most of the soft look comes from these four things together: the |N·V|³ edge, the soft depth intersection, HDR output into bloom, and the streak bloom. The noise adds motion.

## 4. Windscreen glints

- **[O]** `interior_windscreen_envFX` (cockpit windscreen, layer `post_z_clear`), program `interior.cg.fp_windscreen_envFX`:
  1. builds a reflection vector, perturbed by `TRefractionMap`;
  2. samples the cube `_TEnvironmentMap` with it;
  3. **projects the same reflection direction through `viewProjection` to the screen**, and samples `_TScreenReflectionMap` at that screen position, with y flipped and ×0.5 + 0.5;
  4. near the screen edges (saturate(|x|·6 − 6), saturate(|y|·8 − 7)) and behind the camera, it fades from the screen sample back to the cube sample.
- **[O]** The strings in `dirt3_game.exe` list `_TScreenReflection` next to `ScreenGrabInverseDimAndLerp`.
- **[O]** The exterior `carglass` pass `fp_glass` declares `_TScreenReflection` but samples only the cube (`_TEnvironmentMap`) and the shadow mask.
- **[I]** `_TScreenReflectionMap` is a grab of the rendered scene colour, probably downscaled. The coloured glints on the windscreen are the lamps and their halos, which are bright in that grab, reflected by direction. Where the reflected direction leaves the screen, the dynamic cube supplies them, and pass 3 of `light_volume` draws the halos into it.
- **[I]** For exterior glass, the glints come from the cube alone.
- **[I]** Not verified: which frame the grab comes from, and its resolution. Confirming either would mean decompiling the Dirt 3 executable, and that is outside this study.

## 5. What GRID has

- **[O]** (docs/NIGHT_LIGHTS.md) GRID's NightLights pass projects `street_lights.xml` lights onto surfaces through the street-light cookie. Le Mans has 162 of these lights and Haruna 4. Car headlight cookies use the same pass. Nothing in GRID draws a visible volume, halo or flare for these lights: no `light_volume` or `volumetrics` group exists, and there is no light-definition table.
- **[O]** GRID's postprocess (`postprocess/type*.xml`) has no streak stage. Its `streakVerticalBlur` groups belong to the ambient-occlusion blur.
- **[O]** GRID's `carglass` reflects only the car's environment cube (`fp_glass_windows`). It has no screen-reflection input.
- **[I]** The difference the owner saw is therefore an engine feature that Dirt 3 added after GRID. GRID's data has nothing for it to read beyond light positions, directions, ranges and brightness.

## 6. What could apply to DRIG

Everything in this section would be **non-original** and optional. It needs the owner's approval, and if approved it would be off by default or behind a setting. None of it can use Dirt 3 data. Where it applies, it applies through shared mechanisms, for every night route and every car:

1. **Light-volume halos from GRID's own light records.** For each light in the NightLights pass, draw a soft cone or sphere. The inputs are:
   - every `street_lights.xml` light: position, direction, range, brightness;
   - every car's headlight and tail-light anchors.

   Shading follows §3.2:
   - |N·V|^p edge;
   - soft depth fade against the scene depth;
   - colour × brightness × axial profile;
   - optional noise;
   - HDR output into the existing bloom.

   It lives in `grid-app` beside `night_lights.rs`, with one shared parameter set: density, start distance and curve. GRID has no values for these, so they are invented defaults to be tuned with matched before/after captures. Cost is one instanced draw per visible light, which is small next to the NightLights pass. Phone builds could use the low-resolution buffer plus a depth-aware upsample, as Dirt 3 does, or drop the effect.
2. **Glints on glass.** The cheapest route reuses the existing dynamic car cube (`car_reflections.rs`): draw the volumes into it as well, as pass 3 of `light_volume` does. Every glass that reflects the cube then shows them, with no change to the glass shaders. The cockpit windscreen's screen-space lookup (§4) is a second, larger step. It needs a scene-colour grab and a glass shader change, and should be judged only after step 1 has been seen.
3. **Bloom streaks** (`StreakPrePass/DS/HMerge`, `mixStreak`). This is a separate optional postprocess stage. It is independent of 1 and 2, and is listed only because Dirt 3's night halos lean on it.
4. **Format notes, only if a Dirt 3 import is ever approved** (content policy F901: read from the owner's install, never shipped). The PSSG walker and JPK magic match. What we lack:
   - a big-endian mode for `grid_formats::binxml`;
   - a "\0BXML" reader;
   - the `NeAnim*` animation packets;
   - Dirt 3's route layout and plain-XML light placement.

   GRID's port does not need any of these.

## 7. Open points

- Which frame `_TScreenReflectionMap` is grabbed from, and its resolution (§4).
- `grid_formats::jpk` and `pssg::read_tree` were not run on Dirt 3 samples. The PSSG claim rests on the Python walker, which uses the same framing rules.
- The audio and `.tpk` formats were not examined.
