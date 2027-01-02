# Night lights: street lights and car headlight beams

The original's NightLights pass lights every night route (forced-night routes such as Haruna 1/3/6/8/9,
and Le Mans while its timeline says headlights are on) with the track's street lights and every car's
headlight beam. This document records the recovered algorithm and the port (`crates/grid-app/src/night_lights.rs`,
`night_lights.wgsl`). Static analysis only: the original was not run. Decompiles and shader listings stay
private under `local/`.

## 1. Data

| Source | Contents | Reader |
|---|---|---|
| `tracks/<region>/<track>/street_lights.xml` | `light name= position= direction= range= brightness= maprangemultiple=`; parser 0x732970 normalises `direction`, stores brightness and map range ×1024 as i16 (defaults: range 8, brightness 1, map range 2). Unnamed lights (up to 2048) feed the pass; named ones go to a separate table of 32 that nothing found draws. | `grid_formats::street_lights`, `grid_tools::street_lights::load` |
| `tracks/<region>/<track>/headlights.pssg` | `headlight.dds` (BC3): left half the headlight beam cookie, right half the street-light cookie | `night_lights::load_cookie` |
| `daynight.xml` (Le Mans only) | `enableHeadlights`, `lightStrength`, `headlightdirectional`, `lightColour_R/G/B` over time | `grid_tools::time_of_day::Timeline` |

Shipped data: only Le Mans (162 lights; range 5.7..54.4, brightness 0.8..4, one pointing up) and Haruna (4 lights;
range 20, brightness 5) have `street_lights.xml`; both ship
`headlights.pssg`. Without a timeline the values are the defaults of 0x72CF10: `headlightdirectional` 0.3,
`lightStrength` 1, `lightColour` (1, 1, 1).

## 2. Original algorithm [V, static]

**Lamp fade.** 0x73B890 steps a global fade F (docs/LE_MANS.md §3.3); car i has delay d_i (0x727B20).

**Street lights (0x72C460).** Each frame, every unnamed light within ±500 of the camera in x and in z
(a square, not a radius) becomes a projector record:
- weight = `brightness × sat(F / 9)`;
- forward = `direction`; up = `cross(dir, normalize(cross(Y, dir)))`, or (1, 0, 0) when `dir` is vertical;
- range = `range`; cookie = right half of the atlas.

**Headlights (0x736020).** Every car with lights on: weight `1.5 × clamp((F − d_i) · 4, 0.001, 1)`,
range 110 for the focus car (0xDB79D8) and 60 for the others (0xDB79D4), beam forward
`normalize(0, y, 0.9962)` in car space with y = −0.45 in timeline mode (0xDB79DC) and −0.8 in forced
night; cookie = left half. The beam origin is the car model's headlight anchor (`headlight_frame`).

**Shader (NightLights fragments, 0x736D80 binds the records).** Per pixel, for each light with
`v = P − light position`:
- `q = (cross(up, dir)·v, −up·v, dir·v)`; the light reaches P only when `q.z > 0`,
  `0.5 |q.x| < q.z` and `0.5 |q.y| < q.z` (a rectangle of half-angle ratio 2);
- attenuation `sat(1 − |v| / range)`;
- facing `sat((1 − d) · N·L + d)` with d = `headlightdirectional`;
- cookie at `uv = q.xy / q.z × 0.25 + 0.5`, then `u = u × 0.5 + half` (0 headlight, 0.5 street light);
- term = `cookie × attenuation × facing × 3 × min(weight, 1)`.

The terms are summed, saturated, multiplied by `lightColour × lightStrength` and written into the
shadow mask's GBA (docs/SOURCE_SKY_LIGHTING.md, "Shared screen-space lighting mask"); the surface
shader adds that RGB to the diffuse light before albedo and ambient occlusion.

**Light limits [D] (F1440).** Which lights reach the shader depends on the setting
`hardware_settings_config.xml` `headlights headlightQuality` (CMR6Lighting 0x735740; options file:
low 0, medium 1, high 2; restrictions default 1; the shipped config holds 1). The per-frame driver
0x73BAB0 builds up to 25 headlight records (0x736020, buffer of 0x19) and then:
- quality 0 (low): +0x10B34 = 1, +0x10B37 = 0. 0x736E60 binds the first **4** headlight records
  (`headlight` shader +0x80); street lights are not gathered.
- quality 1 (medium, shipped default): +0x10B34 = 0, +0x10B37 = 0. 0x736E60 binds the first **6**
  headlight records (shader +0x88); street lights are not gathered. With fewer records it pads with
  neutral ones. [I] the record at the limit is blended at the cut; not decoded further.
  [D] Its program `nightlights.psh.main` multiplies the sum by `clamp(w, 0, 1) x 2.5`, where the grid
  program `nightlights_bsp.psh.main` uses 3. The facing term counts for the focus car's beams only
  (`light_rightvectorN.w` = 1); the other cars' beams light a surface whatever its direction.
- quality 2 (high): +0x10B37 = 1, the grid path below. Only this path draws street lights. The port
  always behaves like this path (row 374).

The grid path (0x736D80, `nightlights_bind_records(headlights, n_h, street, n_s, proj)`):
1. *Headlight overlap limiter* 0x736B70 with limit 3. Each headlight with weight > 0 becomes a 24-byte
   entry: position x, z; range (+0x34); the horizontal beam direction normalised in x, z; a flag
   `|dir.y| < 0.5` (beam mostly horizontal); and an exempt flag `owner == 0x99C0A0()` ([I] the focus
   car: the first active slot of a 20-slot table). 0x7274C0 then:
   - pads every range by 3 m;
   - builds a symmetric matrix `M[i][j]` = 0x727320, the common scale (0..1) of both ranges at which
     the two lights stop overlapping: 1 when both are exempt, either range is 0, the discs
     `|dxz| > r_i + r_j` miss, or the shape test 0x726CE0 finds a separating axis at full scale;
     otherwise a 6-step bisection from 0.5 (exempt lights keep scale 1). 0x726CE0 tests the
     centre-to-centre axis and, for horizontal beams, the beam axis and the side points
     `centre ± range·scale·perp(dir)` through 0x741F40 (exact shape: row 375);
   - repeats: a non-exempt light that overlaps (`M < 1`) **3 or more** others is *over*, its non-exempt
     partners are *neighbours*; with v = the light's largest M (or, for an over light, its 3rd smallest),
     s = max v over the set, every light in the set gets `range *= 0.9999 s`, and a light whose padded
     range falls below 1 m is removed (row/column set to 1); all of M is then divided by 0.9999 s and
     clamped to 1; the loop ends when no light is over;
   - removes the 3 m pad (clamp at 0).
   0x736B70 writes the result back: range 0 sets the record's weight to 0 (light dropped), otherwise
   record +0x34 and +0xA0 take the new range. So no other car's headlight overlaps 3 or more others;
   crowded beams get shorter before any is dropped, and the focus car's beams are never shortened.
   The entry buffer and the matrices are sized for 25 lights.
2. *Cell lists* 0x72D010, first for the street lights (up to 256 from 0x72C460) with 2 slots and key
   bias 500, then for the headlights with 4 slots and bias 0. The grid is **world space, not screen
   space**: 128 × 128 cells over x and −z, `cell = ((p + origin) × 0.002 + 0.5) × 128` with origin
   +0x10B60 = 125 × a component of the projection input ([I] centred on the camera), so a cell is
   500 / 128 ≈ 3.9 m and the grid covers ±250 m. Each light visits the cells within
   `range × 0.256 + 1` cells, clamped to cells 1..126. A cell is touched when its nearest point lies
   inside the range and either the cell is no more than one cell behind the beam
   (`offset · dir_xz ≥ −1`) or the light points mostly up or down (`|dir.y| > 0.5`). The key is the
   squared cell distance + bias. The light takes the first empty slot among the first `slots`;
   otherwise it replaces the slot with the largest key when its own key is smaller.
   Result per cell: at most **4 lights, at most 2 of them street lights**, nearest first, and a
   headlight wins over a street light unless the street light is more than about √500 ≈ 22 cells
   (87 m) nearer. A light outside the limit draws nothing in that cell; it is neither dimmed nor merged.
   The slots are written as textures: one byte of weight (`weight × 255`), the colour, `+0x30 × 0.5`
   and the projector basis as halves (0x4B22D0), double-buffered by +0x10B70.

The old note that the original kept "2 headlights + 4 street lights per cell" in screen cells was
wrong. The port sums every clustered light per pixel instead. That is the same picture wherever no
cell exceeds the limit and no beams overlap 3 or more others (row 238).

## 3. Port

`night_lights::install` runs on every track scene whose `Mode::for_route` is not `None` (not with
collision views, headless runs or the research projector pilots).

- One shadowless Bevy `SpotLight` per unnamed street light and per car slot carries the light through
  Bevy's clustering. Its fields carry the original's values: `shadow_depth_bias` is a marker
  (−31415 headlight, −31416 street light; it also selects the cookie half), `shadow_map_near_z` the
  weight `3 × min(w, 1)`, `radius` the facing bias d, `range` the range, `color` the shared
  `lightColour × lightStrength × unit` (unit = the emissive unit, sun illuminance / π). The cone
  (`atan(2√2)`) encloses the rectangle.
- The patched `bevy_pbr::pbr_functions` spot loop skips Bevy's own lighting for a marked light and sums
  `grid_night_term` (inserted into `bevy_pbr::lighting`); after the loop
  `direct_light += sat(sum) × colour × diffuse_color × diffuse_occlusion`. The patch is pinned to the
  Bevy 0.19.1 source hashes and refuses other versions.
- The cookie atlas rides on each light as a render-world clustered decal (tag `NIGHT`), so the shader
  reads the light's own transform and texture. Without clustered decals (Bevy feature
  `pbr_clustered_decals`, binding arrays on the device) the beam is drawn untextured.
- Timing: driving uses `vehicle_lights::State` (the per-car fade) and `LeMansEvent`'s timeline; a static
  scene snaps the lamps on at its start time (`sky::static_start`) when the route wants them.
- Lights outside ±500 x/z of the camera, with zero weight, or before the shader patch are hidden.

### Which scenery path receives the light?

**Since row 716 the scenery, terrain, road, markings, fences and cloth keep the original's own
programs at night** (next section); the rest of this section records the state before it.

The shared-lighting candidate publishes the projector's colour unit per
view, only for the current main viewer, subview zero, and positive fade.
The renderer prepares the cascades before clearing the directional
shadow sampling flag in that view's uniform. It also withholds the Day
frame marker for that view. These are separate decisions: leaving the
marker active would still let a paint shader see an old Day image.
The other cameras need their normal shadow flags. A cut with no unique
viewer clears the override. Runtime validation is pending.

The standard PBR spot loop and the authored material shaders are distinct
consumers. In particular, adding projected RGB only to `source_screen_light`
cannot fix most night scenery:

- The forced-night path skips mapped ornaments. In the retained Haruna
  route 1 window the log records this skip, zero prepared source decals,
  one street light and one headlight. This is a PBR test, not a test of
  an authored decal or facade.
- Timeline materials switch to PBR at zero source weight. The weight
  is `smoothstep(0.1, 0.6, shadow_strength)`. Sampling the installed
  Le Mans curves at all 86,400 integer seconds gives **zero** static
  samples with both headlights requested and positive source weight.
  At midnight the ordinary PBR loop therefore owns mapped scenery.
  The earlier 15:00 registered run attached 126 static-emission draws,
  1,243 night-emission draws and 39 decal draws. Attachment does not
  establish final pixel ownership.
- During a race the nine-second switch-off can outlast the requested
  interval. A one-update-per-16-ms-tick calculation from 15:00 over
  720 seconds gives 216 overlapping ticks (3.456 seconds), all at
  dawn, with source weight at most 0.02903. At 1,440, 3,600 and 86,400
  seconds it gives none. This is a clock calculation, not a measured
  frame schedule. The decal shader has no such day-weight cutoff.

The separate PBR candidate gates the contribution of a marked carrier
on the view unit, while still skipping ordinary spot lighting for that
carrier. Otherwise PBR can light a reflection view even when its authored
materials receive no projector. Check the main view and a second view in
the same frame before accepting that change. See the
[clock and view checks](../log/F1504.md).

### Scenery, terrain and road (rows 716 and 718)

[D] The original has no separate night material. Every program adds the mask's GBA (the lamps' light) to
its other lights and multiplies the sum by the albedo, all on display values:
`albedo x (sun x R + back + ambient + lamps)`, with R = 1 at night. Bevy's material sums in linear light,
which lifts weak light strongly (0.3 to about 0.58), so rocks and barriers glowed in the headlights.

| Program | How it takes the lamps |
|---|---|
| `object_simple`, `object_barrier`, `object_lod`, `object_lod_emissive`, `object_projected`, `object_animated_*`, `cloth_front`, `cloth_back` | added to the other lights |
| `object_simple_ao`, `object_simple_dxt5nm_ao`, `object_simple_emissive` | the same, all under the AO weight |
| `object_simple_night_emissive`, `object_emissive_ripple` | only through the emissive map: `lamps x map x power x time / 3 x 15` |
| `object_catseyes` | only through the map: `lamps x map x CatseyesPower` (3 on 36 of Haruna's 37 materials, 2 on one post) |
| `decal`, `decal_reflective` | added to the other lights |
| `decal_catseyes` (all of Haruna's markings) | `lamps x CatseyesPower` (2) |
| `track_infield`, `track_infield_wsm`, `track_infield_dxt5nm`, `track_surface` and their variants | added to the other lights, under the macro AO |
| `tree_foliage`, `tree_facing`, `tree_trunk`, `tree_lowlod` (`_shadowed`) | added to the other lights; the sun is `sat(sat(N.L) + InvFoliageDensity)` |
| `ground_cover_billboard` | 0.3 of the lamps |
| `tree_sheet_shadowed` (distant sheets) | not at all |
| water, `object_simple_ambient`, `god_rays`, `track_surface_reflective` | not at all |

Port: the resource `night_lights::SourceNight` (every night route except on phones, row 955;
`GRID_NIGHT_SCENERY=legacy` turns it off, `source` turns it on there) sets the shader definition `GRID_SOURCE_NIGHT`. A forced
night then has one fixed light, as a day route has, and the timeline materials of Le Mans keep the
original's formula through the night instead of handing over to Bevy's. `view_projected_rgb` in
`night_lights_vehicle.wgsl` supplies the lamps; it returns nothing in views without lamps.

Trees, tree cards and ground cover stay on Bevy's material by day. `mark_foliage` marks them, and the
patched `pbr_functions` takes `grid_night_foliage` instead at night: in full night it returns that colour
before Bevy's sun, ambient light and reflections, since running both hung the Adreno 740 (row 903); while
the share grows it mixes the two. The sun, back and ambient
light come with the view (`AuthoredNightLight`, a DRIG patch in `bevy_pbr`): fixed on a forced night, from
the timeline at Le Mans, where the share grows as the sun's shadow fades.

### Trees and people (row 373)

- [D] Whenever `sat(F) > 0` changes, 0x73B890 calls OrganismPlugin 0x750950 (the crowd) and TreesPlugin
  0x954A80. They rebind every instance between two shader slots. The night slot holds the program's twin
  that reads the lighting mask: `crowd_rd4S` and `crowd_rd4_nocullS` for people (created in 0x75CE70, the
  only two `S` groups in the shader pack), `tree_*_shadowed` for trees (named in 0x970E0A to 0x9702BA).
  Trees also re-read their wind parameters from the new slot.
- [D] `crowd_shadowed.cg.fp` differs from `crowd.cg.fp` in two terms. The sun's factor comes from the mask's
  R in place of the person's stored shade, and the mask's GBA is added to the light before the albedo.
  With NightLights the mask is `(1, L.rgb)`, so at night nobody is shaded and everyone takes the lamps' light.
  The tree twins do the same.
- [D] The switch covers the 3D bodies only. The distant cards use `crowd_billboard.fx`, which has no `S` twin
  and no mask input, so they get no lamps and keep their stored shade. [O] A full-size capture of the
  original at Haruna shows it: some way down the road the people turn dark beside a barrier that is still lit.
- Port: trees use the shared PBR loop and always had the lamps. `crowd_preview.wgsl` returned before that
  loop, so people stayed dark in the beams; `crowd_night` now adds the light to the bodies with the common
  projector (`night_lights_vehicle.wgsl`), and leaves the cards out as the original does. It asks the view's
  `projected_light_unit` in every frame, so a jump in a replay from night to day needs no switch. The lookup
  is compiled on night routes only.
- The original's mask takes the normal from the depth buffer; the port uses the body's own normal.

### Car shadows (ours, row 660)

The original's lamps and beams throw no shadows. With the enhanced look on a computer the cars block
them (`crates/grid-app/src/night_shadows.rs`). The shadow quality sets how many lamps cast at once:
high 8, ultra 16, lower levels and the phone none. `GRID_NIGHT_SHADOWS=0..16` overrides for tests.

- **Which lamps.** Street lamps and beams are ranked by their strength at the cars they reach and by
  the distance to the camera. A lamp keeps its place until another is 1.2 times as important, and
  shadows fade in and out over 0.3 s [authored]. A car does not shade its own beams.
- **Depth.** Each lamp has a tile of 512 texels in one 2048 atlas (R16Float, the distance along the
  lamp's axis, minimum blending), cropped to the cars in its cone. The car is its low-detail shadow
  body; a car that has lost parts is drawn from its separate parts without the lost ones.
- **Receivers.** Everything that takes lamp light through the common receiver (road, scenery, people,
  cars) multiplies a lamp's light by its tile. A car's own surfaces ignore blockers nearer than 6 m
  along the axis, so a car does not shade itself. Trees sum the lamps in their own loop and take no
  car shadows.
- **Edge.** A shadow is sharp where the car touches the road and gets softer with the distance behind
  it: the half shadow is as wide as the lamp times (car to surface) / (lamp to car). One rule for all
  lamps and tracks, also for the derived ones below (`night_shadows/soft.wgsl`): a headlamp is 0.2 m
  wide, a street lamp 0.6 m [authored, chosen from films; `GRID_NIGHT_SIZE=beam,lamp` tries others].
  After the atlas is drawn, `levels.wgsl` makes a half-size copy with mips that holds per texel the
  covered part, 1/distance and its square. A receiver reads a coarse level to find how far the cars in
  front are, then takes four filtered reads from the level that fits the half shadow's width; a half
  shadow under one texel uses 4x4 texels of the atlas. Nothing is random, so nothing crawls. A half
  shadow wider than the widest level fades out. Against an exact round lamp behind a car of boxes
  (numpy, 96 points on the lamp) the wall 20 to 60 m away differs by 0.1 to 0.3 % on average.
- **Night tracks without lamp data** (Shibuya: cars drive with lights on, but there is no
  `street_lights.xml`; its lamp light is painted into the textures). The lamps come from the track's
  own models: a small patch (at most 3 m) that glows in the emissive map, 2.5 to 15 m above the foot of
  a standing ornament at most 8 m wide (`night_shadows/places.rs`). On Shibuya that is 133 lamps, all
  of them `post_lamp_*`; on Yokohama Docks none. No light is added. The shadow only darkens the
  ground's half-size screen mask (`night_shadows/shade.wgsl`): a lamp of height h gives (h/d)^2 at
  distance d, fading out at 5 h, and its shadow takes that part of the sum of all casting lamps and a
  constant rest of 0.2. The remaining light is squared in the mask, which the road applies to
  display codes: stronger than true light, because a true share is hard to see where many lamps light
  one road; the mask never falls below 0.35, so the road does not turn black beside a single lamp
  [authored, chosen from films]. `GRID_NIGHT_SHADE=rest,reach,spread,fall,codes,darkest` tries others.
  Walls and barriers there take no shadow, and beams throw none.

### Open
- night sun shadow (rows 237, 372) [D] (F1440). The mask selector 0x62E0F0 takes the NightLights
  branch when pass +0x53 is set, the pass holds the NightLights plugin (+0xA4) and NightLights
  +0x10BC4 = `sat(F)` > 0. Only the main scene pass sets +0x53 (0x5C8080 "vis:main scene"; the base
  constructor 0x64BCD0 clears it, reflections 0x5F7B40 and 0x5BEBC0 write 0), so "night" is only the
  global lamp fade. The branch draws the NightLights mask (direct factor 1 for every receiver, cars
  included) and skips the CSM mask stage 0x5CD5F0; the cascade depth passes 0x5C02D0 still render
  (docs/SUN_SHADOWS.md). The switch is abrupt: the first frame with F > 0 loses all sun shadow. Forced
  night routes (fade fixed at 9) never show it; on Le Mans it goes when `enableHeadlights` turns on and
  returns once F has fallen to the off value. Day routes keep F ≤ 0 and always use the CSM mask. The
  released port still draws sun shadows at night. A patch for forced night routes (spawn the sun without shadow
  maps) is kept outside the repository; timeline routes need a run-time switch (row 372), since
  toggling `shadow_maps_enabled` at run time panics in Bevy 0.19.1;
- cookie orientation and the brightness unit are checked visually only (see the log entry);
- F781 put the night presets' sun and ambient at their authored level and made Le Mans follow the
  timeline's lighting in static and driving scenes (docs/TRACK_ENVIRONMENT.md §3.2), so the beams now
  read against the original's night level.

## 4. Checks

`sh tools/night_lights_ab.sh [OUT [ROUTE...]]` renders each route with `GRID_NIGHT_LIGHTS=off` and on at
hour 0 from the same 12 audit cameras and as a scripted windowed drive (`--drive --drive-ticks 240
--render`), which runs the driving branch of `night_lights::present`, and diffs the pairs with
`tools/image_ab_compare.ps1`. A forced-night drive must report `night_lights shown ... driving=true`.
`GRID_NIGHT_LIGHTS=force` (developer builds) runs the pass as forced night on any track route
without its own night mode, while the sun, sky and shadows keep the route's lighting: a fixture for
night-only render paths on day routes, not a night look.
Results of the first run are in log entry F776.

## Authored exterior car lamps in ordinary races

[G405](../log/G0405.md) connects the ordinary vehicle-light request to
the existing exterior material receiver. Routes can request the main
vehicle lamps independently from the world projector. The 23 marker-only
routes include Shibuya, Yokohama Docks and daytime Haruna. The separate
night projector path continues to follow Le Mans and Haruna source data.

The main channel follows the existing per-slot request and fade. Both
graphics profiles use the same source high/low geometry and atlas
association with current per-part damage. Ordinary omitted options use
the route request. The existing lamp-off option remains available for
matched controls. Replay keeps the guarded exterior-lamp state while
historical clock, fade and damage representation are established. Exact
source radiometry remains a separate reference check.

## Live exterior lamp damage ownership

The ordinary exterior shader now reads known lamp cluster state by the
source receiver's stable cluster and the physical field slot. Slot zero
reads the player runtime. Each opponent reads its own completed runtime.
The source deformation loader binds the authored LOD0 cluster centres to
the existing deformation owner. High and low material receivers share the
same stable cluster IDs.

An intact cluster continues to emit according to the source lighting
request. A smashed cluster loses that material emission. Vehicles with
unknown cluster data or without source deformation use the existing
graphical estimate. The projector, the texture applied to a cracked or
smashed lamp and the historical replay presentation are separate consumers.
