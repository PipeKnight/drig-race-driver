# Graphics audit: black textures, voids and wrong materials on every route

Status: 2026-11-09, Claude Code (session elegant-snyder). Owner's request (2026-11-09): check that
no track has black textures and that water, shadows and the rest are drawn right, so the owner
does not find graphics defects again during testing. This audit covers black or missing textures,
voids (nothing drawn), wrong-material surfaces and floating pieces; water and shadow defects are
the water-shadows session's and are only recorded here.

## The check

`grid-app --route R --scene reference --resolution 1280x720 --graphics-audit DIR --render DIR/final.png`
loads the route as the playable draws it in the default (Baseline) preset, offscreen, and writes:

- `materials.tsv` at load: every drawn track, route, land and object material with its original
  shader group, its diffuse texture, format and size, and the diffuse's mean luminance, mean alpha
  and cut-out fraction (alpha below one half), measured on the mip level at most 256 texels wide,
  decoded on the CPU. Flags: `unbound` / `missing` (no diffuse), `dark` (mean luminance below 0.04),
  `cut_out` (an alpha-tested object or tree diffuse more than 90 % below the mask threshold;
  neither applies to `god_rays*` light-shaft cards, coloured by shader constants, and `cut_out`
  not to blended `glass_simple`),
  `dark_unlit_emissive` (a dark diffuse that binds `TEmissiveMap` in a group whose emissive the
  port does not draw, today only `object_emissive_ripple`; a dark diffuse whose emissive is drawn
  is not flagged `dark`; the `emissive` column has the map and saved `EmissiveMapScale` of every
  material that binds `TEmissiveMap`), `no_uv` (textured draw without UVs), `undecoded` (a format the measure does not read) and
  `unnamed_group` (a shader group the port does not refer to by name, drawn by the generic
  diffuse path; informational). One line `graphics_audit_materials ...` sums the flags.
- after the normal warm-up, a camera sweep along the route's gate line (`progress_track.xml`
  gate centres): at the gate nearest each of N equal arc lengths (`--graphics-audit-points N`,
  default 24; 0 writes only `materials.tsv`; a point between two gates can be off the road, and
  the first run put Milan's camera inside a corner building block) a chase view
  (7 m behind, 2.6 m up, looking 12 m ahead) and a view to each side (75 degrees off the road,
  1.6 m up). The heights are over the track collision under each eye (searched from 3 m above
  the gate line, so a bridge overhead is not taken for the road): a gate centre is not always on
  the road, and the first run put Donington's side views under the terrain. Each pose is held 40 frames (ornament fades, shadows and temporal filters settle) and
  measured in process on 8x8-pixel blocks: a block is near-black when 3/4 of its pixels have every
  channel below 6/255 (the defects found were all but pure black,
  authored deep shade under arcades and in forests sits near 13/255 and is not flagged), and undrawn when 3/4 show the clear colour, which this mode sets to a
  magenta sentinel. The largest 4-connected region of each kind is the frame's measure; a frame is
  flagged at a near-black region of 1 % of the frame or an undrawn region of 0.2 %.
  `frames.tsv` has one row per pose, flagged frames are saved full size as `flag-NNN.png` (with
  `GRID_GRAPHICS_AUDIT_FRAMES=all` every other frame too, as `frame-NNN.png`), and
  `sheet.png` has every frame as a 256x144 thumbnail (rows = points, columns = chase/left/right).
  One line `graphics_audit verdict=PASS|FLAG|ERROR ...` ends the run.

`[GRID_EXE=path] sh tools/graphics_audit_all.sh [OUT [POINTS [ROUTE...]]]` runs it over every route folder with a
`track.jpk` except the menu garages under `tracks/frontend` (or the routes given) and prints one verdict line; `OUT/summary.txt` has a line per
route. Floating pieces are measured by the existing collision sweep (docs/FLOATING_AUDIT.md,
`sh tools/float_audit_all.sh`).

`GRID_GRAPHICS_AUDIT_RAYS=FILE` (with `--graphics-audit DIR --graphics-audit-points 0`) explains a
flagged region: each line of FILE is `eye look px py` (the frame's `eye` and `look` columns from
`frames.tsv` and a pixel of the 1280x720 frame, Bevy's default 45-degree vertical field of view).
One line `graphics_audit_ray` per ray gives the collision hit (`track.jpk`, 1 km) and the nearest
hits among all loaded draw instances, every ornament level included. No hit in either: the
original's data has nothing there. A part hit but not drawn: something at run time (draw
distance, ornament level) left it out.

## Emissive objects

Shibuya's `big_screen_*` video walls, many signs and the Le Mans TV drew black: their diffuse is
near black and the picture is in `TEmissiveMap`, which the port did not read. The original's pixel
programs (shaderpack disassembly; the `.asm` listings stay under ignored `local/ga-probe/emissive/`):

| Group | Adds before fog |
|---|---|
| `object_simple_emissive*`, `object_lod_emissive*` | `E.rgb` (unscaled; `EmissiveMapScale` is not read) |
| `object_animated_emissive*` | `E.rgb * EmissiveColour * EmissivePower` (UV scroll not reproduced) |
| `object_simple_night_emissive*` | `E.rgb * k`, `k = EmissiveTime * EmissivePower / 3`; the same program adds `shadowmask.gba * E * k * 15` to the light (street-light mask, unported) |
| `object_emissive_ripple*` (Shibuya inflatable panda and octopus, lantern wires) | The night-emissive program without `ambientOcclusionScales.w` on ambient. Seven draws into the G428 main scene bind `EmissiveTime=3`, positive `EmissivePower` and a nonnull emissive texture; 15 earlier vehicle-cube draws bind time 3 and power 0.8. The original ornament constructor `0x96E430` writes 3.0 to `EmissiveTime` after creating and copying the material instance. The ripple variants have no matching entry in the regular lighting manager's four groups. The port does not yet supply this emission or wind deformation. Their diffuse is bright (mean 0.31 to 0.36). |

For its four night-emissive groups the lighting manager initializes a separate
`EmissiveTime` at `0x9790E0`: the daynight `emissive` curve in timeline mode
(Le Mans), 3.0 in forced night, or zero with a present race context and no
prior forced-night latch. This initialization does not establish that the
manager overwrites every ornament-created material; one night-emissive draw
in the fixed-lit G428 main scene retains 3.0. Raw group counts in
`objects.pssg`: Shibuya simple 70, lod 18, animated 9, night 6,
ripple 4; Haruna lod 7, simple 6, animated 2, night 16; Le Mans simple 12, night 28; every other
circuit and street route 6 to 13 simple, some with 1 to 2 night.

The port (`object_materials::emissive_materials`, `configure_emissive`) sets the Bevy emissive
colour to the original's factor times the light unit, the baseline sun's lux over
`backlight_suncolour`'s peak over pi (`graphics::light_unit`, as `graphics::Phong`), with
`emissive_exposure_weight = 1`, so a map adds next to `albedo * light` what the original adds.
`update_night_emissive` follows the Le Mans clock. `GRID_OBJECT_EMISSIVE=off` leaves all maps out
for matched before/after renders. The start-light board keeps its own path (exposure weight 0).

The night light (street lights from `street_lights.xml`, parser 0x732970, the `shadowmask.gba` term
above) and the car headlight beams are ported for every night route as one shared pass
(docs/NIGHT_LIGHTS.md, `night_lights.rs`).

## Results

Run 2026-11-09 (`local/graphics-audit-2/`, 24 points, exe built from this change before the ray
diagnostic; `GRID_EXE=local/ga-exe2/grid-app.exe sh tools/graphics_audit_all.sh local/graphics-audit-2 24`):
`graphics_audit_all routes=92 flagged=7 errors=0`. Materials pass: no route has an `unbound`,
`missing`, `no_uv` or `undecoded` material; `dark` (1 to 5 per route) and `cut_out` (1 to 5) are
listed per route in `materials.tsv` and were checked below.
Rerun after F781 (`local/graphics-audit-4/`): the same 7 routes flagged, with the same flag counts
within one frame.

| Track | Routes | Flagged | Fixed | Open |
|---|---|---|---|---|
| Donington | 4 | 0 | first run's 3 void flags were the sweep's side cameras under the terrain (sweep grounded) | - |
| Istanbul Park | 4 | 0 | - | - |
| Jarama | 2 | 0 | - | - |
| Le Mans | 2 | 0 | 27 night-emissive and 12 emissive objects drawn (night ones follow the 24 h clock); the timeline's sun and fill levels apply in every scene, and the canopy's dark bands (tree sheets casting sun shadow, which the original's sheets do not) are gone (F781) | - |
| Milan | 6 | 0 | first run's camera-in-building flags (sweep snapped to gates) | r5 arcade floor: authored deep shade (macro AO, F738), not a texture |
| Nürburgring | 4 | 0 | - | - |
| Spa-Francorchamps | 4 | 0 | forest interiors near black were the tree sheets' sun shadow; sheets cast none in the original (F781, docs/SOURCE_VEGETATION.md) | - |
| Haruna | 10 | 5 (r1, 3, 6, 8, 9) | night windows and signs drawn at EmissiveTime 3 | black sky on the forced-night routes (sky scale 0 in the data); the night light (street lights, `shadowmask.gba` light term, headlight projection) is ported (F776); the night sun and fill are at the data's level (F781) |
| Okutama | 6 | 0 | first run's void flags (cameras under terrain) | - |
| Shibuya | 8 | 0 | 100 emissive draws (signs, screens, shop fronts) | `object_emissive_ripple` (4 wind-rippled materials; the original binds emission in G428) |
| Yokohama Docks | 10 | 0 | - | - |
| Detroit | 10 | 2 (r0, r1) | the gap shows the original's clear colour (F781) | a gap in the ground data near (90, 178, 264), see below |
| Long Beach | 6 | 0 | - | - |
| San Francisco | 6 | 0 | first run's void flags (cameras under terrain) | - |
| Washington | 10 | 0 | rows 107, 108, 110, 119 (F699, F702, F738) hold | - |

The first run (`local/ga-probe/summary-old.txt`, 32 flagged routes) also flagged Shibuya's dark
night sky (rgb about 4, 9, 20) and forest shade; the near-black test (every channel below 6/255)
now passes those, and still catches Haruna's pure black.

Emissive maps, matched (`GRID_OBJECT_EMISSIVE=off` on top, default below, same exe and poses):
`local/ga-ab/shibuya-r0-frame0{09,11,35}-off-top-on-bottom.png` (34 of 36 frames change by more
than 1 %) and `local/ga-ab/haruna-r1-frame034-off-top-on-bottom.png` (building windows lit). Le
Mans route 0 starts at 15:00, where the emissive curve is 0: no change, as the data says.

Detroit routes 0 and 1: magenta wedges of 0.22 to 0.29 % of the frame beside the beige mound, seen
by route 1's chase view too. `GRID_GRAPHICS_AUDIT_RAYS` (`local/ga-rays/`): the rays through the
wedge hit no loaded draw and no collision within 1 km; rays beside it hit `track1/3`, `edgestrip1`
and the buildings. Both views' rays cross near (90, 178, 264): the original's data has a hole in
the ground there, and what the player sees through it is the frame's clear colour. The
original's base render pass (0x64BCD0) sets the clear colour (0.14, 0.11, 0.06) at +0x60; the
world pass (0x5C8080, through the layer-owner base 0x64BE80) does not change it, nor do its
vtable hooks (+0x1C 0x5C8570, +0x34 0x5C8A10), and the pass dispatch 0x63AEB0 clears with +0x60
each frame (flags 0xB) [D; I: no other writer of the world pass's +0x60 was searched for
exhaustively]. Since F781 the race scene clears to that colour (sRGB reading [I], as the cockpit)
instead of (0.055, 0.07, 0.095), so the gap shows the original's dark brown. The gap itself is in
the data and stays.

## Coverage of the Enhanced + Type2 default

The F1164 result (56/59 retained regions) checks registered daylight views at Jarama, Le Mans
and Istanbul. The 92-route sweep above detects missing textures and large voids; the separate
[78-route drive audit](GRAPHICS_ROUTE_AUDIT.md) checks that the scene appears and stays on
screen. Neither exercise validates every shader family, its native pass order, animation,
alternate LODs, or twilight and night. A bound base texture can pass both and still have a
wrong normal, mask, reflection, emission, animation, or alpha/depth rule.
In particular, `unnamed_group` uses prefix matching (`object_simple_tint` matches
`object_simple`), and the material report runs before trees are appended. Neither a low count
of `unnamed_group` nor a clean diffuse report measures shader coverage.

The 9 December 2026 read-only census used the local Steam install: all **92** non-frontend
`track.jpk` routes across **15** racing locations. It scanned track and route-split meshes,
land, objects, object types, trees, ground cover, sky, grid and sponsor resources, plus high/low
car geometry and cockpits. Of **447** selected PSSG files, **445** parsed; the two framing errors
are frontend `garage_01/02` `objecttypes.pssg`, outside the 92-route scope. Racing packages
contain **39,294** shader references below recognized draw owners, in **42** groups. This counts
saved sections, including LOD and reusable sections, rather than actual draws made by the
original or the port. It excludes effects banks, cutscenes, the frontend renderer and DLC/mods
not present in the scanned content.

Joining `objects.pssg` prototypes to `ornaments.bin` across all 92 routes examined **227,307**
ornament ordinals. A conservative `vehicle`/forklift name filter joined **6,635 stored static
placements** across all 15 locations, counting a placement once per route, not each mesh or
vehicle in a group. Examples include parked cars at Donington, buses and caravans at Detroit,
service vehicles at Milan and forklifts at Yokohama. Many use `object_simple`; they follow the
scenery renderer, so a race-car material pass does not check them. The placement join is not a
visibility test. The next comparison needs the same instance and near/far LOD in both engines.

| Family | What is supported and what is missing | First matched capture |
|---|---|---|
| Water and wet layers | Seven racing locations have a `water` draw. The port's shader and static cubemap have existing visual checks on all seven, with a separate shallow moving layer on Haruna. Native reflections, animation phase and blends still lack matched measurements. In the current Washington static-reference pilot the water draw spawned, but warm-up ran up to frame 901 in its first phase and released at frame 903; the six probe cameras closed after one frame with `copies=0`. The bound probe was never populated by `copy_faces` in that run. Check the same path under the normal race warm-up before tuning the water colour. | Washington water/buildings; Okutama dam; Haruna stream by day and forced night. |
| Decorative vehicles | Source prototypes and route placements are present. Neither the placement join nor the old Donington overview proves matching paint, glass, per-instance tint or LOD coverage. | Donington parked groups and Detroit buses; compare two distances and both sides of any glass. |
| Architecture and glass | `glass_simple` occurs in 13 racing locations, with **618** saved sections in this census. Le Mans slats and Detroit panels cover only some alpha, depth and LOD combinations. `object_projected` occurs on eight tracks: its source shader projects the screen light/shadow mask, while the port uses generic lighting. | Milan arcades and glass shelters; Washington building LODs; San Francisco projected scenery. |
| Vegetation, ground cover and shafts | Near leaves, distant sheets and ground cover are separate paths. Only impostor cards bind source foliage normal atlases; near foliage uses authored fill/transmission without wind. [Vegetation checks](SOURCE_VEGETATION.md) document remaining foliage-card light and coverage limits. [Shafts](LIGHT_SHAFTS.md) have a dedicated shader with authored distance, phase and colour adaptations. Haruna also uses this family for falling water and fog. | Spa or Okutama overlapping leaves at a LOD switch; Washington trees and shafts; Haruna waterfall/fog. |
| Motion, emissive and rare groups | `object_animated_emissive` occurs on four locations; the port restores emission colour/power and UV1 atlas addressing. `object_animated_ripple` has 132 saved sections on five locations and lacks source wind displacement in the port. Shibuya's `object_emissive_ripple` has 21 saved sections; G428 binds emission in both main and cube draws. Shibuya's `object_laser` material has three saved sections and 16 stored static placements across its routes. The shared laser material scrolls source UV0 with per-placement phase and renders unlit, two-sided alpha without depth writes. Milan's `object_simple_tint` section is under `armco_end_left_default`; the ENS join finds 48 entity instances of that template across six routes, missed by the static placement count. The original's runtime material still needs identification before assigning a tint formula. | Shibuya sign atlas, ornaments, and a matched native laser frame; Milan signs, banners and intact/damaged Armco (route 0 example near 164.8, −0.12, 355.8). |
| Road reflectors and night materials | Haruna is the only scanned location with `object_catseyes` and `decal_catseyes` sections. Shibuya is the only one with `track_surface_reflective` and `decal_reflective` sections. Its reflective road uses the shared layered colour and its authored normals; its live `ReflectionMap` includes scenery, with vehicle and entity coverage still open (see [the native pass contract](ROAD_MATERIAL_RESPONSE.md#reflective-road-normals-and-the-reflectionmap-contract)). The daylight gate does not cover moving headlights, night windows, or timeline changes. | Haruna headlight sweep, Shibuya reflective roads/signs, Le Mans day → dusk → night on the same timeline. |

Use the F1164 masks as a regression check. For new evidence, register one near and one far
view per priority family (and a short sequence for animation), record geometry/material
ownership and colour before Type2, then compare the same final frame. A group is covered only
when the actual relevant draw and mode are observed. Read-only census and placement receipts
are private in `D:/Grid-render-scratch/material-coverage01/`.
