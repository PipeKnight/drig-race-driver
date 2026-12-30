# Source road material response contracts

Static source and metadata findings for shared road response and lighting inputs, including the shared G382 linked specular-colour correction; no complete material port.

3 November 2026, G354. Original files, disassembly and numeric captures remain private under ignored `local/`.

## Why family or filenames cannot choose a terrain response

The current `track_surface` path admits six shared surface/infield families. Its dry-ground roughness/reflectance rule is authored; an infield family does not prove grass or soil. In retained Detroit metadata, concrete-, grass- and tarmac-named land materials share the same saved response tuple. Other infield presets overlap ordinary surface presets, and textures occur in both families.

These are representative counterexamples, not a new Detroit-specific rule. Neither shader family, a texture-name list nor the inspected scalar presets establish a general ground semantic. Physical `MECHANICS.roughness` belongs to contact simulation; no render/physical material join was recovered here.

## Separate filtered alpha from RGB and physical roughness

The existing host/shader already retains the filtered alpha of the two diffuse layers, mixed with the saved vertex-red layer weight. RGB filtering and skid colour construction do not replace that alpha. The selected original direct-specular programs use mixed diffuse alpha to weight a Phong term alongside runtime specular colour, Fresnel, macro AO and shadow.

That alpha is not opacity, roughness or a direct GGX conversion. The current SourceBase control adapts Bevy base reflectance using the mask; the default Off control omits that adaptation. Existing dry-ground and grazing controls remain authored choices, not recovered source response. Other reflective/normal-mapped variants require their own program/binder evidence.

| Input | Current shared path | Evidence boundary |
|---|---|---|
| Diffuse layers and alpha | Surface textures100/102 and mixed layer alpha | Actual filtered mask survives independently of RGB |
| Macro/skid inputs | Existing texture104/106 and shared controls | AO scale = `ambientOcclusionScales.x` = lighting.xml `sao_scale` (F738) |
| PhongPower, SpecScale, PhongColour, Fresnel fields, EnvironmentColour | Constants decoded but response fields not retained/uploaded by Definition | Saved fields do not establish their runtime composition |
| Dry-ground response | Authored roughness1/reflectance.25 eligibility | Not a semantic classifier or legacy conversion |
| Optional grazing gain | Guarded authored F0 gain | Not the original Fresnel parameter contract |

## Concrete runtime specular-colour publisher

The selected named publishers at `0x00743220` (case3) and `0x00743750` copy RGB from a lighting object field+0x1E0, append W=1 and submit `specularColour`. The reader `0x0072BB40` targets the same field under lighting XML `specular_colour`; the existing colour pack/reconstruction path connects packed+0x310 back to that RGB field in `0x00730F90`.

This establishes a lighting-object input path. It does not prove an exclusive writer, the selected road pass's active GPU state, or a formula combining saved material SpecScale and PhongColour. Those emitter blocks do not perform that multiplication. An exact-name negative search is not proof no hashed/indirect binder exists. The remaining PhongColour property-lookup leads have no demonstrated road consumer and remain explicitly unproved.

EnvironmentColour is a different saved value. No EnvMapScale formula was recovered from the selected inputs/programs. Reflections, probes, solar shadows and paint response are outside this change.

## Reflective road normals and the `ReflectionMap` contract

The reflective road vertex program passes the saved normal, tangent and binormal independently.
The pixel program samples `TNormalMap` at UV0, decodes `xy = 2 * sample.ag - 1`,
reconstructs the positive Z and normalizes the combination of the three basis vectors.
This normal drives the surface lighting and Fresnel. The reflective road uses the shared
authored basis and BC3 normal path in the port; a missing resource or unusable basis still
falls back to the geometric normal. In the installed Shibuya track package, the 59 reflective
road materials reference eight normal resources. The route and track reflective decals are
a separate material family.

The original reflects a rendered 2D image. `track_surface_reflective.cg.fp` samples slot
2 at `screen_uv + (2 * normal.ag - 1) * trackReflectionScales.y`, where `normal` is
the texture sample and screen UV comes from clip XY/W with a flipped Y. It adds
`ReflectionMap.rgb * diffuseAlpha * Fresnel * trackReflectionScales.x` to lit diffuse
before screen AO and fog; there is no direct Phong lobe. `0x0072BB40` reads the
`track_reflection_scale` and `track_reflection_normal_scale` keys into lighting object
`+0xB4/+0xB8`, and `0x00743750` publishes these as the first two lanes of
`trackReflectionScales`. The installed Shibuya lighting values are 35.838 and 0.081.

The reflection image is bound at runtime: `0x005FB180` passes the `"ReflectionMap"`
semantic and the texture at `renderer[+0xF1C][+0x84]` to the shared material binder.
`0x00602400` creates the `reflections` pass (`0x005F7B40`, code `0x404`,
mask `0x20`), resolves `reflection` and `reflection_blurIntermediate`, and computes
quarter-resolution dimensions from the main target. `0x005F3EC0` prepares the
reflection camera and its draw list; `0x005EC680` dispatches the prepared pass.
The `+0x2C` method (`0x005F3EB0` → `0x005EC6D0`) binds both reflection targets
for fullscreen draws.

The retained Shibuya race frame (Present **93826116**) in the local
reflective-road research archive at `cf6ea52d` confirms the target, scale and
filter chain. In its 1280×1024 scene, all **53** reflective road draws read a
shared **320×256 A8R8G8B8** texture, with final producer **93811259** and seven
distinct normal-map bindings. The original reflected view used a horizontal
plane at **Y = 31.71784**. The frame feeder `0x005FD640` scans the
focused car's wheels with a nonzero `+0xC0` contact token and excludes
deflated (`body + 0x22E0 + wheel`) and detached (`+0x22E4 + wheel`)
wheels. It averages the world Y of each eligible local wheel center,
after applying the local-Y displacement and subtracting current radius,
using the body transform at `+0x15E0`. If no wheel qualifies, it queries
height at the focus X/Z via `0x009ADC00`. The caller supplies absolute
Y = +10,000; the wrapper casts down to absolute Y = −10,000 at the same
X/Z, regardless of focus height. A miss yields zero. The port's
`ground_below` helper starts at focus Y + 0.5 and reaches focus Y − 100
for detached parts, so it does not provide this fallback.

The camera-dependent branch tracks the current camera pointer at
scene-feeder `+0x24`. On a change to a type-2 camera (`camera+0x6C`) whose
virtual name is exactly `Static`, it casts a 40-unit segment through
`0x0096B7F0`. For the ordinary orthonormal camera basis, the matrix
sequence in `0x005FD640` reduces to `eye + 40 * (forward * cos(fov/2)
- up * sin(fov/2))`: the bottom-centre sight ray of the camera's
vertical field of view. The base camera constructor (`0x00817D60`)
passes `(0,0,-1)` to the forward setter `0x0083DC50` at camera `+0x30`
and `(0,1,0)` to the up setter `0x0083DE50` at `+0x10`, confirming
which two basis vectors the ray uses. The camera virtuals at `+0x44`
and `+0x58` supply the eye and FOV. A hit stores `min(wheel_or_terrain_height, hit_y)`
at feeder `+0x18` and clears its live-height flag `+0x28`. The same
type-2 camera then reuses that cached height while the flag is clear.
A miss or an ineligible camera change selects live wheel/terrain height
and sets the flag; other camera types continue using live height.
The renderer receives the selected plane at `+0x574` and live minus
selected at `+0x580`. The direction and cache are static evidence;
the original replay shot's live ray and hit remain unmeasured.
The archived port's unconditional clamp to eye height minus 0.05
does not match this branch.
The audited slice has **83** indexed reflection draws: **64** use
object-family cheap pixel variants and **19** use dedicated
vehicle variants (`car_basic` cheap or reflection programs).
None of the 83 binds the filtered `ReflectionMap` as an input.
An ordinary scene render from a reflected camera, including the road
and decal consumers, would not reproduce that pass selection.

The G428 vehicle draws split across the focused Supra (**13** draws)
and two NSXs plus a Skyline (**2** each), independently identified by
their c12 origins and AO-volume transforms. Matching vertex count,
triangle count and vertex stride against both installed geometry banks
identifies an unambiguous section for **18/19** draws. The Supra uses
high-bank **LOD1**, while all six opponent draws match low-bank **LOD5**.
The Supra disc count matches three saved levels, but all contain the
same disc material. The focused set includes paint, metal, cabin,
tyre/rim, disc and light-pod materials. None is a `carglass.fx` draw.
The [vehicle level selector](CAR_LOD.md#vehicle-levels-in-wet-road-reflections)
also explains why the closer NSX switches from eight main-view draws
at LOD4 to two reflected draws at LOD5. Do not copy the main view's
visible batches or assume fixed LOD1 and LOD5 for other models.

The installed shaderpack has **87** exact mask-`0x20` groups, each with
one matching pass. All **83/83** live producer draws match at least one
eligible group by packed pixel-program identity. Aliases prevent a
unique group assignment from that identity alone. Neither reflective
receiver nor any `tree_*` group has such a pass. Saved depth writes,
alpha tests, blending and winding vary among eligible groups. The
producer can use the authored pass table for membership and state
instead of assuming the main-view materials have a common policy.
The installed Shibuya assets illustrate the split: **1,100/1,121**
scenery instances in `objects.pssg` and **1/1** in `sky.pssg` resolve
to an eligible group. None of the **379** `tracksplit.pssg` instances,
the **8/6** route 0/7 `routesplit.pssg` instances, or the eight tree
instances do. These counts describe asset eligibility before visibility
and distance culling, rather than a second measurement of the 83-draw frame.
The two most-used scenery program identities accounted for **37** live
draws. The AO variant applies `1 + c49.z * (occlusion.g - 1)` to
sun, back and ambient before diffuse; the emissive variant scales
back plus ambient by `c49.w` and adds the sampled emissive RGB
after diffuse lighting. Both use the interpolated geometric normal,
retain diffuse alpha, and omit Day, direct Phong and fog. The cheap
vehicle program used on seven draws still keeps a Phong highlight,
packed AO, scratch/dust response and distance fog. The two cheap
material paths are therefore distinct even in the same reflected view.
One horizontal filter and three vertical streaks use lengths
**1.908/2.428** and vertical steps **1/8/64**. The archived replay's CPU
filter comparison measured **0.0694 / 0.0264 / 0.0363 / 0** mean absolute
RGB8 code error over the four outputs. The same saved call stream joins
all **16** `decal_reflective.cg.fp` draws at S5 and all **53** road draws
at S2 to the same texture (`0xfb711e0`), level-zero surface (`0x14275680`),
and last producer (**93811259**). Road and decal consumers therefore need
the same filtered image in this frame. Both samplers clamp U/V, use
linear minification/magnification without mip filtering, and request
1× anisotropy and zero bias.

For the planar producer's ten hardware-instanced G428 draws, six
stream-1 uploads contain **25 unique 32 B records**. The first three
little-endian floats in every record match a unique saved placement
origin exactly: **16** from route 0 `ornaments.bin`, **9** from route 0
`objects.ens`. Draw `93811073` uses the red concrete block; geometry and
program alone had also matched the white variant. The five grandstand
draws reuse the same four placement records. The nine railings are
startup entities, not ornament-file placements. This identifies the
submitted instances independently of the program and geometry; it
does not identify the selection predicates for the other placements.

Select a vehicle's effective shader group before looking up its mask-32
pass. In the retained 19 vehicle draws, a direct lookup of the saved
geometry group gives the wrong program for three `Wheel` and two
diffuse-only sections. The shared `car` and `car_cutout` selectors
(`0x0061B2E0`, `0x0061B730`) test the resolved diffuse and scratch handles,
normal handle and `NormalMapScale`, the three `EnvironmentColour` lanes,
and whether any dust, specular, occlusion or mud handle is present.
They choose an exact flag set or the first superset in source order.
The metallic selector (`0x0061BB80`) instead tests diffuse, scratch and
normal handle presence. Its reduced variants both run the packed cheap
reflection program rather than the full metallic reflection program.
An inherited sampler binding in the D3D9 device state is not evidence that
the current material's corresponding handle was present during selection.
For example, the two NSX wheel draws bind their own diffuse and packed
maps while S1 retains the previous car's binding. The installed shaderpack
has blended depth-writing mask-32 glass passes; the lack of glass in
this retained producer does not establish a general glass exclusion.

The retained G428 vertex-creation catalog confirms the **19/19**
vehicle draws' exact installed vertex bytes. The paired vertex and pixel
programs are present under mask 32 in all **19** cases. Restricting them
to the selector family of the installed geometry section leaves a unique
group candidate for **10** draws; the other **9** retain between two and
six groups. The exact program pair can validate what was submitted even
when it cannot identify a unique effective group.

The two consumers do different shading. The decal decodes normal RGB
as `2 * normal.rgb - 1`; its reflected UV offset uses that sample's XY
and `trackReflectionScales.y`. It adds `ReflectionMap.rgb * specular.g *
Fresnel` before screen AO and fog. Unlike the road it does not multiply
the reflection by `trackReflectionScales.x` and also has a direct
fourth-power Phong term. Fragment coverage is `diffuse.a * vertex.a`
with a `0.01` shader cutoff. The installed decal vertex program passes
the saved normal, tangent and binormal independently, and sends vertex
green to the ambient-occlusion scale (`1 + c49.x * (green - 1)`).
The traced decal colour blends source alpha
against inverse source alpha, tests depth with `LESSEQUAL`, and does
not write depth; its separate alpha factors are both zero. The archived
opt-in renderer is a prototype; its scene and reflections did not meet
the visual target. The [live-map controls](#matched-live-map-control) below
measure the newer scenery producer and both receivers independently.

### Vehicle screen AO fade texture

The reflective road and marking pixel programs sample the same
half-resolution screen AO input with linear/clamp, no mips, and a
half-AO-texel offset from the unperturbed screen UV. They apply the AO
to the sum of authored lighting and reflection before fog.

`0x00975990` initializes a per-vehicle **2×4** `AmbientOcclusionFadeMap`
to white, binds `TFadeMap`, and retains the wrapper at render object
`+0x21FC`. `0x00A08C84` passes the deformation view to `0x00958AF0`,
which copies the wheel bytes from view `+0x540..543` to texels
**0/1/6/7**, leaving the four middle texels white. The byte producer
(`0x009D1820`) is already implemented in `grid-world::deformation_publication`;
the screen AO consumer is still experimental.

`FadeMapTS` transforms the bounds of the first loaded render LOD root
(`0x008F5C50`, eight slots at `+0xF0`, root bounds at `+0xD0/+0xE0`)
into AO-volume space, contracts the X/Z ranges to **85%** about their
midpoints, and maps the contracted ends to `(0.25, 0.125)` and
`(0.75, 0.875)`. The atlas box itself comes from `_AO.pssg`. At G428,
the four native volume matrices give U decreasing with model X and V
decreasing with model Z. The reconstructed fade endpoints match the
applicable saved Supra, two NSX, and Skyline render bounds within
**0.034 / 0.061 / 0.104 / 0.178 mm**, versus **16–67 mm** for collision
bounds. These are fixture-level observations; the first loaded root is
the selection rule.

At original Present **93826116**, all four S2 bindings
(`93814496/93814508/93814519/93814531`) read distinct **2×4 D3DFMT_L8**
textures. Their last complete uploads have **4 B** row pitch; stripping
the row padding gives **32/32** white texels, including all **16** wheel
texels. Across those same texture lifetimes before the volume draws,
all **10** complete writes leave all wheel texels white. This trace
verifies neutral fade but cannot identify asymmetric wheel response.

## Next shared implementation boundary

Establish the actual binder, then retain saved response fields and exact filtered/mixed-alpha provenance alongside their first meaningful consumer. A metadata-only production patch would currently add unused state; the existing alpha already reaches its consumer. Keep unknowns visible and avoid a guessed global roughness, a longer per-track name list or a contact-roughness shortcut. No material, shader, default or optical-parity change is made by these findings.

The current style of authored PBR approximation and the original Phong response are distinct contracts. Rendered representative validation is still required for any future response change.

Private exact program/host-binding audit and cached-material counterexamples: `local/handoff/drafts/road-material-response50/`. Positive lighting publisher, reader and bounded negative binder evidence: `local/handoff/drafts/road-specular-binder51/`. Both reuse the pinned PE, shared master/cache and existing tools; no new original process, GPU run or decompiler project was needed.

## Baseline port of the direct specular (2026-11-03, session fervent-napier)

Asked for by the coordinator after F716: under a low sun (Haruna route 0, sun 22 degrees up) the
baseline road went white. Bevy's GGX (roughness 0.7, F0 4%) stood in for the original's lobe.

### The programs [V static]

`tools/disassemble_packed_grid_shader.py` on `shaderpack.pssg`, the six groups `track_surface.rs`
draws (private: `local/r41/track_surface_simple.cg.fp.asm`, `local/r47/*.cg.fp.asm` in the
fervent-napier worktree). With `I` the normalised eye-to-point direction and `N` the normal:

- `t = saturate(pow(1 + dot(I, N), FresnelPower))`, `fresnel = lerp(FresnelMin, FresnelMax, t)`;
- `R = I - 2 dot(I, N) N`, `lobe = pow(saturate(dot(R, specularDirection)), PhongPower)`;
- `specular = lobe * specularColour * a * fresnel * ao * 4 * shadow`, where `a` is the mixed
  diffuse alpha (the two `TDiffuseAlphaMap` layers by vertex red), `ao = 1 + aoScale.x (macro.a - 1)`
  and `shadow = 1 + shadowStrength (mask.r - 1)`, the same shadow factor the sun's diffuse takes;
- colour `= albedo * (sun sat(N.L) shadow + back (1 - N.L)/2 + ambient) * ao + specular`, then
  the screen AO mask and fog.

`track_surface_simple`, `track_surface`, `track_infield` and `track_infield_dxt5nm` share this
(the last two sample a normal map first; the port has none). `track_infield_wsm` uses `FresnelMax`
alone (no Fresnel curve). `track_surface_reflective` has no Phong lobe: Fresnel weights a
`ReflectionMap` (59 of Shibuya's 103 road materials). The shared forward
Enhanced path now uses that sample; the other paths retain their PBR fallback.

Every material saves `PhongPower`, `FresnelMin`, `FresnelMax` and `FresnelPower` (Haruna's road:
5, 0.5, 1, 2; its walls 10, 0, 1, 1). `SpecScale`, `PhongColour` and `EnvironmentColour` are saved
too but these programs take none of them. The F717 port initially used saved
`specular_colour`, with constructor white when absent. That describes initialization,
not the selected calculated colour: G382 corrects it using the linked copy below.
The existing static direction adapter uses the sun angles when linked and the explicit
`spec_heightangle`/`spec_rotationangle` otherwise; dynamic direction ownership is unchanged.

### Port

`track_surface.wgsl` `source_specular`, on the baseline preset where the F716 fill applies
(`graphics::Phong`, `GRID_BASELINE_SPECULAR=source`, the default; `bevy` keeps Bevy's for review):

- the lobe above, added after Bevy's lighting; the material's reflectance is set to 0, which
  removes Bevy's direct, F90 and ambient specular;
- `specularColour` in the fill's units: one unit = `backlight_suncolour`'s peak = the baseline
  sun's 18,000 lux, divided by pi (Bevy's Lambert); linear like the fill;
- the shadow is the sun's shadow map (the brightest directional light); `shadow_strength` is not
  applied, as for the diffuse;
- `ao = 1 + sao_scale (macro.a - 1)` (F738): `ambientOcclusionScales` (c49) is published by 0x743750 from lighting object +0x160; 0x730F90 packs lane x from +0x298, which 0x72BB40 reads from lighting.xml `sao_scale` (default 0.9 from 0x726A50; y from +0x294 `dao_scale` [I], z `objectao_scale`, w `fixedao_scale`). Routes: 0.58-1.0, seven track-level files without it use 0.9. Until F738 the port used scale 1, which turned ground with macro alpha near 0 black (Washington under the plaza deck after the JVC bridge, row 119).

AUTHORED / open: the enhanced preset keeps its GGX response; `min_specular_power`,
`max_specular_power` and `max_specular_scale` in lighting.xml have no traced consumer here.
F1299 adds the reflective group's normal input; its dynamic `ReflectionMap` is still open.


## Linked packed specular colour (G382)

Existing pinned source closes the initialization-to-consumer gap left by F717.
The XML reader `0x0072BB40` calls `0x00726A50` before reading parameters; that initializer
sets lighting+0x275 (`spec_linked`) to 1. `0x007411E0` supplies white specular RGB when
no `specular_colour` is saved, but the selected calculation `0x00730F90` tests +0x275:
when linked, instruction `0x00730FBA` copies packed SUN+0x2F8 to packed SPEC+0x310,
and the same branch copies the sun height/rotation to the specular angles. Missing
`spec_linked` therefore retains linked mode in this examined reader/calculation path;
missing static specular white is overwritten by packed SUN before publication.

Static packing `0x00742B00` uses max(1,R,G,B), truncated bytes of RGB/peak and alpha255.
The SUN reconstruction multiplies bytes/255 by SUNscale+0x304. In contrast,
`0x007314B1`..`0x00731585` reconstructs SPEC RGB into +0x1E0 using bytes/255 alone:
no SUNscale or derived static specular scale is applied. The existing publishers above
then submit this RGB. Linked specular follows packed SUN bytes, not full effective SUN
RGB; unlinked specular uses its independently packed saved/constructor colour.
This does not prove exclusive writers, native GPU colour domain or x87 boundary parity.

The shared static `effective_lighting::SpecularColour` selector feeds
`graphics::Phong::from_lighting`; raw `Lighting` remains untouched. This stage preserves
the existing authored sun-lux/raw-SUN-peak calibration, direction adapter and BRDF/shadow/
reflection policies. The optional authored gamma adaptation packs/selects first, then
applies pow(2.2) to the selected reconstructed colour; the historical raw-SUN calibration
denominator is unchanged. It is not a recovered original gamma or physical-unit claim.
The separate dynamic lighting experiment is not delivered by this static correction.

Absent values use only the proved constructor defaults above. Present malformed,
negative or nonfinite colours and unsupported noninteger `spec_linked` values are
conservatively refused; this is not parity with the original permissive XML parser.
The selector currently validates saved specular colour even when linked calculation
would later overwrite it; malformed irrelevant-field compatibility is not established.

Prepared regressions cover asymmetric linked/unlinked bytes, missing keys, exclusion
of SUNscale, existing direction/unit/gamma behavior and all 23 purchased lighting files
through the shared reader (including partial frontend/night inputs without invented
complete frames). Their execution and rendered comparisons must be reported separately;
preparing a test is not a passing test. Exact cache/PE evidence is private in
`local/handoff/drafts/source-phong-night176/`; unapplied candidate/test provenance is in
`local/handoff/drafts/source-phong-consumer177/` and `static-phong-corpus179/`.

## Reflective road markings and the filtered reflection

In the recorded Shibuya frame (G428), reflective marking draws beginning at
`93823206` use `SRC_ALPHA / ONE_MINUS_SRC_ALPHA`, depth test with writes off,
and no fixed-function alpha test. `decal_reflective.cg.fp` clips below
`diffuse.a × vertex.a = 0.01` in the fragment program. Its RGB normal decode,
direct and back/ambient illumination, vertex-green AO, fourth-power Phong
lobe and fog share the `decal.fx` equations. Shibuya saves four track
materials and one route material per route, referencing the track package's
same diffuse, normal and specular textures. The reflective family can use the
existing decal loader and compositor for that shared part.

The reflection itself is a separate input. At road draw `93821329`, D3D9
stage 2 binds an `A8R8G8B8` **320×256** texture last written by filter draw
`93811259` in the **1280×1024** view. Pixel c53 is `(35.838, 0.081, 0, 0)`.
The road uses its normal map's A/G lanes for the screen offset and weights
that sample by diffuse alpha and Fresnel; the decal uses the RGB normal's X/Y
lanes for the screen offset and the green specular mask and Fresnel for the
weight. Only the road multiplies the sampled reflection by `c53.x`.
Both apply screen AO and fog after adding the reflection. Both sample screen
AO at the unperturbed screen UV plus half a texel of the AO target; the
reflection samples use the perturbed UV. The reflective road uses no Day
shadow texture and does not double the first skid weight. Those details
differ from the ordinary road path that the port uses for its fallback.

The marking light carries the sun shadow blend in `sun.w`. The initial
timeline upload took this one lane from the fixed preset even when the
sun, fill, specular and fog were sampled at the requested hour. Only the
race event rewrote it. On Le Mans that is **0.881** instead of **0.811760**
at 15:00 or **0** at midnight. The proposed correction shares the complete
clock sample between initial upload and race updates. This affects the
direct term only where visibility is below one. It cannot change a
fully visible night receiver or explain a reflection error on its own.
See [scenery and timeline selection](NIGHT_LIGHTS.md#which-scenery-path-receives-the-light).

#### Ordinary markings under a moving car

The retained Le Mans frame at 260.957 km/h disambiguates two independent
inputs. Shader creations 492 and 535 match the installed volume and ordinary
decal programs byte for byte. Draw 50477257 writes the 640×512 contact
mask. `GetSurfaceLevel` 1493 ties that surface to the S4 texture at
50481942. The three marking draws (50481974, 50481979 and 50481984)
bind the full-size Day texture at S3 and contact at S4. Pixel c50.w is
**0.8117599** (50481962); volume strength and vertex AO are both **0.908**.
The installed ordinary decal multiplies the lit colour by contact before
fog, without changing coverage. This input is independent of the planar
reflection. A route with ordinary markings alone needs no mirror camera.

On the earlier registered port stream, all 14 visible-pass marking
submissions bound the same 112-byte light, with **0.881**. A replacement
of only the direct shadow blend, preserving the separate vertex-AO mix,
brightens 6,496 pre-Type2 pixels and 6,024 final pixels; the eleven
vehicle/control regions do not change. On the 7,010 pixels responding
to the zero-strength control, reference error **increases** from 14.315
to 15.783 RGB8 before Type2, and from 9.907 to 11.074 after merge.
The authoritative clock value alone is not a visual fix. That stream
lacks the ordinary marking contact input. See the [matched
controls](../log/F1504.md).

The stock nine-event replay reproduces all four retained Day, scene, merge
and final PNG hashes. Only the first of the three marking draws changes
resolved RGB8 (**19,999** pixels; the other two change none at this
precision). **19,927** of these still have exactly that colour at the
pre-Type2 scene store. Of these, **7,042** sample non-white contact by
the four-tap footprint. Unlike Day, the saved 640×512 contact image is
already upright: full-image mean error against an independent reconstruction
from the port camera, scene depth and atlas is **0.128** R8 codes as stored,
**23.207** inverted. Do not apply a blanket row flip across render targets.

On the **7,016** pixels where both renders show marking and contact,
replaying the port shader with the projected contact factors gives:

| Input | Pre-Type2 MAE (RGB8) | Merge MAE (RGB8) |
|---|---:|---:|
| Previous port | 12.408 | 9.058 |
| Clock only | 13.791 | 10.181 |
| Projected contact only | 5.747 | 4.121 |
| Clock and projected contact | 5.634 | 3.988 |
| Clock and reference contact | 5.612 | 3.969 |

These are GPU stores using fixed spatial inputs. The final reference gauge
covers part of this region. Separate those pixels using **only the reference**:
compare the entire RGBA value after merge and at presentation. **5,276**
of the 7,016 pixels change between these two stores. On the other **1,740**
the final error drops from **11.531 to 2.130** with clock and projected
contact (2.417 with contact alone, 2.056 with clock and reference contact).
Requiring the surrounding 3×3 neighbourhood to be unchanged retains 1,562
pixels and gives **11.525 to 2.102**. This measures a subset, not the
entire stripe, and does not infer a HUD draw from every changed pixel.

On 3,410 sun-sensitive samples clear of both contact masks, correcting
the clock alone increases pre-Type2 error from 14.896 to 15.029. The
captured port shader computes visibility from the cascades at the fragment.
Replacing that input alone, with the same clock, projected contact, material,
geometry and post-processing, separates the effect of the Day texture:

| Marking visibility on the 3,410 samples | Pre-Type2 | Merge | Final |
|---|---:|---:|---:|
| Fragment cascades | 15.029 | 9.571 | 9.575 |
| Port Day, point | 14.687 | 9.313 | 9.314 |
| Port Day, linear | 14.639 | 9.277 | 9.279 |
| Nested near grid, point | 12.746 | 7.159 | 7.159 |
| Nested near grid, linear | 12.531 | 6.963 | 6.964 |
| Reference Day, linear | 12.308 | 6.831 | 6.833 |
| Fully lit | 18.851 | 12.878 | 12.887 |

These are RGB8-equivalent MAEs from fixed-input GPU replay. The port
linear hypothesis samples (+0.4, −0.4) from integer centres; the separately
registered reference uses (+0.4, −1.4) after reversing its rows. Most of
the improvement comes from the nested near grid, not the linear tap.
On the 1,740 unchanged contact pixels above, point sampling alone worsens
final error to 2.157, while linear gives 2.087 and nested linear 2.000.
These results do not qualify a global shadow change or a moving view.

The same saved frame
binds Day at S2 and contact at S3 for 18 simple road and 13 infield draws.
The installed ordinary road program also reads S3, but has no draw in
this frame. Apply contact once to the complete lit colour before fog.

For the two marking programs, changing only the projected colour in
the screen-light input gives the same increment before the output
blend: `diffuse.rgb × projected.rgb × vertexAO × screenAO × (1 − fog)`.
Here `vertexAO = 1 + sao_scale × (vertexGreen − 1)`. It does not scale
the planar reflection or the specular lobe. Independent arithmetic
checks over 2,048 inputs per program give maximum residuals below
2.5e−16; omitting screen AO or vertex AO gives 0.593 and 0.328.
Coverage and the 104 discarded samples per program are unchanged.
These are program checks, not a night capture. In particular S3 on the
reflective **road** is the vehicle AO input, not a projected-light
texture. Adding this marking term to that road would be incorrect.

#### Reflective marking and road contact

The G428 screen AO bindings are road S3 and marking S4. They point to the
same **640×512 A8R8G8B8** target (`0xfb71d60`), half the scene extent on
each axis. The producer clears it to white (`93814444`) and multiplies
four 12-triangle volume contributions using `ZERO / SRCCOLOR`, depth
writes off and the depth test set to `ALWAYS`. The bound shader
`ambientOcclusion.cg.fp_volume` reads linear depth from Z of the
**1280×1024 RGBA16F** scene input at point clamp. It reconstructs a view
point, transforms it into the unit car volume, discards outside, and
modulates the atlas falloff by the separate fade texture and volume
vertex alpha. The independent program oracle agrees for 2,048 inputs
with 530 coverage discards. The port reconstructs world positions from
the viewer's depth prepass. Ordinary roads retain direct world-position
sampling; both paths use the same atlas and wheel data.

The installed volume vertex shader sets alpha to
`GhostCarValues.x × ambientOcclusionScales.y`. All four native G428
submissions bind **1 × 0.763** at `c16.x` and `c49.y`, respectively.

The producer samples full-size depth at half-size screen UV plus half a
full-size texel: a G428 mask pixel `(x, y)` reads full-size pixel
`(2x + 1, 2y + 1)`. It reconstructs the view ray at the unshifted mask
pixel centre. Both receivers sample the same mask with linear clamp and
no mips, at unperturbed D3D9 screen UV plus half an AO texel. For a
half-size target this maps to the WGPU pixel centre plus half a scene
texel. The mask multiplies the sum of authored lighting and reflection
in display-code space, before fog.

### Signed vehicle AO sampling and receiver controls

The shared `ground_ao` candidate uses the decreasing U and V axes for
the atlas and computes the wheel transform in those same coordinates.
The loader retains bounds for the requested high bundle and the first
low bundle with render parts. Scene preparation picks the bank once,
using the same opponent batch and LOD availability as `scene_setup`.
Missing bounds leave the fade white without disabling the atlas.
`ShownPoses` holds the previous tick's wheel word while interpolating
and uses the current one on a cut. A replay uses the [recorded
deformation](REPLAY.md) even when the live car has since been repaired.
The reflective receivers read the same half-resolution mask, at the
unperturbed pixel phase, before fog.

An asymmetric diagnostic replaces the four white corner bytes with
**23/71/147/209** in row order. The four registered transforms recover
all **16** inputs at the contracted corners, with a maximum coefficient
error of **5.34e-7**. Reversing U alone misses every corner by at least
**47.98** codes. These values test handedness; they are not observations
of damage on the registered cars.

An independent survey of both geometry banks for **44** installed models
recovered signed transforms for **264** bundles. All **1,056** contracted
corners read the intended diagnostic byte; the smallest miss with U
reversed was **12.75** codes. Only the four G428 placements above have
native coefficients to compare against.

Independent pixel-program runs over 2,048 inputs per family confirmed the
road equation and the reflective decal's contribution with nonzero projected
colour, normals, Fresnel, screen AO and a coordinate-dependent reflection.
With a black reflection, the decal result was unchanged. These are arithmetic
checks. An older reflected-view trial (archived in
G589) measured the texture but did not qualify the complete composition.

The four filter draws use clamp, no mips and respectively **linear, point,
linear, point**. Replaying those exact sampler choices on the preserved
inputs yields centered-sample mean absolute RGB8 errors of **0.02673,
0.02645, 0.03022 and 0**. Treating every tap as point sampling gives
**0.07036, 0.02645, 0.03644 and 0** at the same phase. The filter samples
encoded UNORM values; an HDR adapter must encode before interpolation.

The observed road S0/S1 base maps use repeat, trilinear and 4× anisotropic
minification; A/G normal and macro use 2× and the skid map 6×. The
reflective marking uses repeat and 4×/2×/1× for diffuse/normal/specular.
Both receivers sample the same filtered reflection with linear clamp and
no mips. The older registered controls below used the ordinary 2×/1×/1×
samplers for both marking groups.

#### Source texture filters

The pass selects a texture, but the **owning package's `TEXTURE` node**
supplies its filter. Read `maxAnisotropy` as big-endian float bits
(`0x40c00000` means **6**, not an integer limit of 1,086,324,736);
absent corresponds to **1** in the observed materials. Read `wrapS` and
`wrapT` independently: 1 repeats, 2 clamps. Preserve the package part of
the key: route materials can name a track texture.

Across 98 track, route and land packages, the 152 ordinary marking
definitions have **14** filter triples. Just **8** use 2×/1×/1×. The
same shader on Milan uses 8×/4×/2× and 4×/2×/1× on different definitions.
All three Le Mans marking textures use 6×, clamp U and repeat V. The three
trace05 submissions agree, including the inherited U states at 50481914,
50481920 and 50480210. All 12 reflective marking definitions use
4×/2×/1×. All 59 reflective road definitions use 4×/4×/2×/2×/6× for
base A, base B, normal, macro and skids. The 16 and 53 corresponding
G428 draws agree in both addressing and active anisotropy. This is a
sampler-state comparison, not a byte-level draw-to-material join.

The ordinary road normal cannot generally borrow base A's sampler:
only 12 of 181 `track_surface` definitions agree with it; 48 match none
of the other four slots. An experimental separate normal sampler uses
binding 110 only when the device can retain all other supported bindings.
Compare the marking-only and extended road variants separately.

#### What changes the colour of the marking?

On the retained Le Mans frame the 14 marking submissions all use the
same three material texture views. The GPU samplers are **2×/1×/1×**,
repeat on both axes. The standard material also binds a 16× sampler,
but that is not the sampler used by these reads. In fragment module
`e5f1bf60…`, the three `OpSampledImage` instructions `%2619`, `%2631`
and `%2667` pair the images with loads from `%201`, `%203` and `%205`;
the standard material sampler is `%190`.

The following is a sensitivity test on one captured frame, with clock,
contact and the nested, linearly sampled Day control held fixed. No change
to the shadow producer is implied. Measure RGB8 MAE against the reference
on the same 19,326 common pixels throughout. The core is a 3×3 erosion
(15,043 pixels); the edge is the remaining 4,283. Final uses only the
12,110 common pixels where reference merge and final have identical RGBA.

| Samplers changed from 2×/1×/1× | Before Type2 | Core | Edge | Final |
|---|---:|---:|---:|---:|
| None | 7.648 | 7.148 | 9.402 | 5.316 |
| Diffuse to linear | 8.489 | 8.298 | 9.159 | 5.032 |
| Normal and specular to 2× | 7.199 | 6.668 | 9.067 | 5.248 |
| Normal alone to 16× | 7.114 | 6.601 | 8.916 | 5.209 |
| Diffuse RGB alone to 16× | 7.712 | 7.118 | 9.802 | 5.392 |
| Diffuse alpha alone to 16× | 7.726 | 7.106 | 9.904 | 5.395 |
| All three to 16× | 7.325 | 6.586 | 9.920 | 5.406 |

Normal filtering affects 14,761 scene pixels, specular filtering only
seven. Neither changes scene alpha. Changing the diffuse input affects
both colour and coverage: the linear control changes one destination
alpha from 2 to 0 at (1039,644), outside the original support. Keep the
score mask independent of each replacement's coverage. None changes
any of the eleven vehicle and road control masks before Type2. More
filtering on every input is not a general fix. These available samplers
cannot directly test the authored 6×, clamp-U/repeat-V setting.

#### Authored 6× versus the three existing samplers

The next experiment supplied the missing states in a private replay of
the renderer's own frame. For the one material descriptor set, three
slots paired with fallback white textures supplied 6× repeat, 6× clamp U
and 2× clamp U. All repeat V. The test only changes the sampled-image
pairings in the marking fragment program. The unchanged program and
the prior two filter controls reproduce every stored byte. All 14 draws
bind the same three maps; **10 BC3 diffuse, 10 BC1 normal and 9 BC1
specular levels** match the owning package's `lem_decals_01` by SHA-256.
The match is for the port's textures. Reference sampler state is from
the three reference submissions above.

| Marking input | Before Type2 | Core | Edge | Merge | Visible final |
|---|---:|---:|---:|---:|---:|
| Old 2×/1×/1× | 7.648 | 7.148 | 9.402 | 5.035 | 5.316 |
| All 2× | 7.199 | 6.668 | 9.067 | 5.012 | 5.248 |
| Normal alone 6× | 7.113 | 6.601 | 8.912 | 5.003 | 5.201 |
| Diffuse alone 6× | 7.897 | 7.188 | 10.386 | 5.267 | 5.542 |
| All 6× | 7.336 | 6.615 | 9.868 | 5.223 | 5.417 |

As above, use 19,326 common pixels for pre-Type2 and merge, and 12,110
for visible final. Changing U addressing alone at either 2× or 6×
changes **zero bytes** in Day, pre-Type2, merge and final. This frame
does not test a visible U seam. At 6×, normal filtering alone lowers
error on both core and edge. Adding diffuse on top of filtered normal
and specular raises edge error by **0.956** and core error by **0.014**.
The full authored setting changes 17,444 scene pixels, eight outside
the original support. None changes either destination alpha or any of
the eleven control masks. This is a fixed-frame input test, not evidence
for changing all material defaults or reducing texture detail globally.

#### Separating texture detail, registration and motion

The reference camera's measured image-up differs from world-up by a
0.030646° roll about the sight line. The two rasterizers also place
pixel centres half a pixel apart. To estimate the effect, the replay
changed the marking UVs using their original screen derivatives before
discard. It left coverage geometry, depth, normals, light and Day in
place. Explicit derivatives with no shift changed the error by only
−0.00050 RGB8. With all three authored samplers, the centre correction
alone gave 7.029 before Type2, both corrections 4.517 and the inverse
correction 10.207. The direction came from the camera, not a fit to
marking colours. A material-space shift is not a runtime fix.

| With both corrections | Before Type2 | Core | Edge | GPU merge, stationary | Visible final | Estimated moving merge |
|---|---:|---:|---:|---:|---:|---:|
| Old 2×/1×/1× | 6.053 | 5.865 | 6.712 | 4.548 | 4.673 | 2.403 |
| Normal alone 6× | 5.191 | 4.858 | 6.362 | 4.533 | 4.587 | 2.330 |
| All 6× | 4.517 | 4.284 | 5.336 | 4.622 | 4.607 | 2.168 |

These are the same fixed regions as above, with the nested Day control.
The full filter now reduces error on both the 15,043 interior pixels and
the 4,283 boundary pixels before Type2. The stationary merge does not
give the same ranking. Across 18 post-process replays the exposure and
velocity inputs were identical but the bloom history had **15** distinct
values. Reusing the baseline bloom to check all GPU merges gave 130
errors over two codes in the first failing case. With each arm's own
history, the worst mean error was 0.038 RGB8 and the largest error 1.081.

The last column is a separate CPU estimate with baseline bloom and gain
held fixed. It substitutes motion decoded from the reference PNG. Even
excluding 1,177 samples whose vector footprints reach either PNG limit,
the three errors remain ordered 2.266 / 2.183 / 2.055. Neither table
establishes live moving output.

An independent check unprojected the port depth and reprojected the
ground through the two recorded cameras (Presents 50475451 and 50484004).
With the existing 0.05 scale and ten-pixel limit, **19,291 of 19,326**
displacements saturate. Median / p95 vector residual is 0.078 / 0.107 px
against the PNG. The maximum is 0.117 px in the interior but 13.298 px
at the edge. On the reference scene, predicted Swig MAE is 0.256 RGB8,
versus 5.197 with inverted Y and 7.262 at zero motion. Reversing both
axes gives nearly the same blur because of symmetric taps; vector direction
must be checked independently. The 35 unsaturated samples alone do not
justify changing the shutter. A paired camera and wheel render is pending.

### Planar camera height and its clip plane

The original's per-frame update `0x005FD640` publishes to the road-reflection
pass at renderer `+0xF1C`. At `0x005FED34`/`0x005FED3C`, it writes a
horizontal-plane vector `(0, planeY, 0, 0)` at pass `+0x570` and the
difference `wheelGroundY − planeY` at `+0x580`. The height source is the
focused car, not the race grid. Eligible wheels' local centres have their
rolling radius subtracted in local Y before the car matrix is applied;
the routine averages their world Y. The existing renderer's
`wheel_ground::Wheel::point` is the matching shape of input. The original
uses the vertical track query `0x009ADC00` when no wheel qualifies.

The camera caches the lower hit only for a newly selected type-2
`Static` camera, as detailed in the [pass contract](#reflective-road-normals-and-the-reflectionmap-contract).
`0x005F4640` temporarily adds
twice `+0x580` to camera Y for the first submitted list and rebuilds its
view matrices, then restores Y before submitting two other lists.
All three calls go through `0x00877560`, which walks lists already
present in the render job (`+0x10`, `+0x14`, `+0x28`). It queues matching
material passes through `0x008B3500` and closes each batch through
`0x008D6EC0`. This is not a second KD lookup. The archived draw gives an
independently registered **31.71784 m** in one Shibuya frame. Consequently
the old wheel-average-only prototype is a close input reuse for some
cameras, but it does not implement the complete reflected view lifecycle.

The G428 main and reflected scenery draws expose independent projection
constants (`93821285` and `93810531`). Their recovered eye heights are
**33.37005 m** and **30.06564 m**, giving the same **31.71784 m** plane.
Both use a 52° vertical frustum. The reflected projection's depth axis is
parallel to clip W (residual **3.52e−8**), with effective near/far about
**0.4/500 m**; the pass constructor separately stores a 200 m visibility
range. Neither `SetClipPlane` nor `CLIPPLANEENABLE` occurs in the retained
two-frame call stream. An oblique camera projection, as used in the older
prototype, would change the observed depth axis. Any independent clipping
or reflected-geometry selection belongs in its own verification.

### Planar producer draw ownership

The G428 320×256 `A8R8G8B8` reflection surface is cleared to black just
before the geometry pass at `93809793`. Between that clear and the first
filter, 83 indexed draws submit 114 instances. Nineteen draws use the
vehicle reflection finish programs (four variants on four distinct c12
car poses); the other 64 use cheap simple/normal, AO and emissive scenery
programs. No draw in this interval uses the road or marking receiver,
sky, or the ordinary glass or particle programs. The recorded draws use
depth writes with no colour blending. Fifteen leave alpha testing
disabled, 62 use `GREATER 63`, and six use `GREATER 127`; two of those
six set culling to `NONE`. This pass needs separate draw admission;
rendering an ordinary scene with a mirrored camera would include the
receivers and use different colours and coverage.

The shader-pack selector for these writers is `passConfigMask=32`.
Thirty-six scenery declarations with the same program aliases also
publish mask 16 for the car cubes. Reusing the audited cheap scenery
equations is possible where the binding matches, but the cube and planar
geometry gates are separate. The ripple variants have a mask-16 pass
without a mask-32 pass. `glass_simple` has a mask-32 pass that aliases
simple cheap scenery; its ordinary colour pass is different.
Of the 54 rigid scenery draws, 51 match
installed transforms over 37 placements, with a maximum matrix-element
residual of 0.000475. Fourteen joined calls are on non-key features. At the
recorded main or mirrored eye, the corrected signed slot-2 bitmap admits
49 of the 51 joins (the old lookup admits none). The two remaining
placements are submitted with an opaque emissive-LOD program. Both are in
the saved slot-2 tree, and their transformed bounds meet the reflected
clip planes. Their collection owner remains open.

The ten hardware-instanced draws submit 41 section instances in six
instance-buffer slices. Matching vertex/index counts to the purchased
sections and intersecting their mask-32 program aliases identifies nine
prototype owners. Five draws share one stream slice and match grandstand
LOD2: a double-sided `object_simple_mesh` section and four `object_simple`
sections with an authored AO texture, selected as instanced AO cheap. A
second double-sided draw joins the mesh fence at LOD2; two concrete
barrier draws join LOD1 and the railing joins LOD2 by their geometry.
The remaining concrete draw has two identical-size material candidates
(white and red); the recovered instance origins select red. At the reflected view, signed slot-2 PVS and the simple
200 m origin/bounds control admit all four grandstands and all three
fences. That same control does not explain the barrier instance counts
or the railing submission. Geometry alone cannot identify the placements.

All six slices are uploaded before the planar clear (`93809793`), with one
discard lock and five no-overwrite locks on the same vertex buffer. The
five grandstand sections reuse their four records, so the ten draws read
**25 distinct 32-byte records**, **800 bytes** in total. The six `memcpy`
calls are `93809766`, `93809769`, `93809772`, `93809775`, `93809778`, and
`93809781`. The last copy is exactly the nine-record railing slice. The
text lists lengths; the retained binary trace supplied the record bytes.

The geometry/technique join also resolves **51/51** rigid submissions from
the placement comparison. All 51 are compatible with their prototype's
coarsest LOD; **48** resolve to a single level and **39** of those differ
from the ordinary colour selector's level at the registered main eye.
Only two of the four admitted grandstands and one of the three fences
would select the recorded LOD2 in that ordinary view. This is evidence
for selecting planar LOD independently of main-view visibility. It does
not make the car cube's separate `key_feature` gate applicable here.

The railing section has no placement in `ornaments.bin`. Its startup
renderable `objects.pssg#railing_plastic_combo_default_01` resolves through
the ENS template library to the same prototype root. The route has 152 of
these entities, 123 within 200 m by origin; native submits nine instances
in the reflected batch. This establishes a second placement namespace.
The six retained uploads now identify **25/25** placement origins exactly:
16 ornaments and nine railing entities. Each is unique within 1 mm.
The four grandstand instances share one upload across five sections.
This identifies the submitted placements for that frame, not the general
entity culling rule.

**Why the ordinary visibility walk cannot find the railings.** Across
97 installed routes, `ornaments.bin` reserves 228,463 placement IDs but
stores 148,973 transforms. Per prototype, the difference between total
and stored matches the number of `objects.ens` startup instances by
template stem on every route (1,588 route/template pairs). In 218 cases
a single prototype has both stored and external placements. All 79,490
reserved tails have zero XYZ bounds in slot 2 of `track.vis`, and **none**
is referenced by a saved slot-2 node. This is a count join, not evidence
for an ordering of ENS instances within the tail. For instance, Shibuya
route 0 has 382 such positions, including 152 railings starting at ID 319.
Use the startup transform and renderable root for these objects and keep
the intact/broken state. An ordinary slot-2 bitmap lookup cannot admit them.

The two missed glass buildings have a different cause. Both eyes select
leaf 451 (580 IDs); the saved traversal rejects 1139 and 1253 at bits
80 and 82. The observed 37 distinct rigid and 16 instanced ornament
placements give 51/53 hits there. Of 3,198 leaves, 562 admit all 53;
the nearest such cell is at least 15.87 m from the reflected eye. Even
the best of those leaves admits 25 of the 39 extra same-prototype
instanced candidates selected in this view. Switching eyes or nudging
the camera cannot explain both discrepancies. The candidate counts
precede any additional culling by the renderer. Evidence:
`local/lighting-integration03/planar-visibility01/{entities,cells}.json`.

At the reflected eye, testing only the origin against the clip planes
admits six of the nine submitted railings and four others. Transforming
the LOD2 bounds into world-axis boxes admits all nine plus the same four.
The oriented box and a test of the actual indexed vertices each miss
one submission, whose nearest vertex is 0.334 m outside a side plane.
The four extras begin 115.86 m away, still within the authored 200 m
range.

#### Pass-specific ornament distance

The independent source for the tighter limit is [the per-instance
evaluation](TRACK_LOD.md#31-ornament-level-selection-the-part-that-matters-for-buildings).
The `0x005EC880` collector passes two lists to `0x00979430` and then
flushes the slot. The shared `0x0096FBC0` evaluator reads D from type
`+0x3C`. With pass `0x404` and byte `+0x41` clear, it **replaces** D
with `0x428c0000` (70.0 m) before calling `0x00965790`. This is neither
a minimum with D nor the cube's rejection of non-key types. Test the
nearest box corner along the direction to the centre, independently of
the camera's forward far plane.

Using the observed G428 uploads as labels, the numbers below count
distinct placements after the world-box frustum and range tests. The
instance columns include only the prototype families in the six uploads.
The rigid column counts draws over the 37 joined placements.

| Range control | Static instances, hits / selected | ENS railings, hits / selected | Rigid draws found / 51 |
|---|---:|---:|---:|
| Authored D for every type | 16 / 55 | 9 / 13 | 49 |
| Pass 0x404, nearest box side | 16 / 16 | 9 / 9 | 49 |
| Same limits, pivot | 15 / 15 | 8 / 8 | 48 |
| Same limits, centre | 15 / 15 | 9 / 9 | 49 |
| 70 m even for key types | 12 / 12 | 9 / 9 | 27 |

Placement 272's pivot is 87.24 m away but its near side measures 68.63 m;
railing 143 measures 70.10 and 66.68 m respectively. The new distance test
removes 39 and four extras without dropping any joined draw. Across all
static families the candidate pool falls from 191 to 56 before material
filtering. Ignoring PVS admits two more (the glass buildings); the
independent query trace below establishes why. These are CPU
selection results, not measured changes to the rendered map. Evidence:
`local/lighting-integration03/planar-visibility01/ranges.json`.

#### Planar visibility query

The road pass traverses the saved hierarchy **without** its potential
visibility bitmap. The car cube retains its own bitmap test. This is a
pass property, independent of track, building type and camera position.

* `0x005F3EC0` uses pass +0x360 for query P. It refreshes camera matrices
  via `0x005E1070`; `0x0086CF80` copies the camera vector at +0xC0 to
  P+0x130. At `0x005F45D0` it explicitly clears byte P+0x104.
* `0x005F4611` sends job J = pass +0x330 through `0x0086D750` to
  `0x0086D650`. The latter can clear J+0x134 (the same byte) but does
  not enable it. `0x0086D6F0` calls the visibility service with
  P = J+0x30 and the result pointer at J+0x170 = pass +0x4A0.
  `0x005EC880` consumes that result.
* `0x0089BAC0` still looks up a KD leaf. `0x0089BB5E` tests P+0x104
  before using the leaf bitmap at +0x28. The zero branch at `0x0089BB6B`
  supplies a null bitmap. This does not bypass the BVH or its boxes.

`local/planar_query.py` checks 19 instruction sites and replays both
choices on the saved G428 hierarchy. With the same frustum, authored
slot-2 boxes, separate group handling and pass-specific distance:

| Bitmap | BVH nodes visited | Slot-2 IDs in view | Static candidates | Joined rigid draws | Uploaded static instances |
|---|---:|---:|---:|---:|---:|
| On (control) | 217 | 198 | 55 | 49/51 | 16/16 |
| Off (road) | 225 | 202 | 57 | 51/51 | 16/16 |

Only 1139 and 1253 enter the final candidate set. The earlier 56 used
reconstructed world boxes throughout, rather than the stored item boxes
and their ancestors. Both new arms retain four unmatched candidates:
1272, 1798, 1799 and 1816. This is a submission check before material
filtering. It does not establish visible pixel changes. Evidence:
`local/lighting-integration03/planar-visibility01/query.json`.

The other three rigid submissions come from **damage geometry**. For
93811129, 93811134 and 93811139 the last complete uploads to the three
distinct vertex/index pairs match the same 175 vertices (4,900 bytes,
stride 28) and 588 indices (1,176 bytes) after converting the individual
fields' endianness. The three installed sections under the cushion damage
root have identical vertex and index bytes. These hashes identify the
geometry family, not a particular section, entity or time of breakage.
Each pair is bound six times with its own unchanged transform across the
retained interval (world constants at 0 or 68). In the reflected view,
all vertices have **negative clip W** (−49.84 to −43.56). The missing
submissions cannot contribute even one sample to this frame's road map.
Check moving pieces on a different view. Private evidence:
`local/lighting-integration03/planar-piece02/verification.json`.

The extra building (1272) is a distant type, outside the ordinary
slot-2 traversal. A clockwise CPU projection covers 5,626 samples, but
none is nearer than the projected 51 rigid draws. This assumes solid
triangles before alpha testing: it cannot prove occlusion on the GPU
or explain why the original omitted the draw. Treat the separate
[distant-type traversal](TRACK_LOD.md#35-distant-types-and-the-per-pass-flush-0x979590-d)
as a distinct control. Extending the far plane there would also admit
1295, whose coarse geometry has 89 samples ahead of the rigid subset.
In contrast, 1250 wins 1,303 in the rigid subset, and 1,280 differ from
the winding-only raw map. See `local/lighting-integration03/planar-coverage01/`
(`verification.json`, `depth.png`). No per-placement exception follows.

Projecting the 204 triangles at the nine retained transforms covers
99 distinct integer sample locations in the 320×256 raw view, within
`x=0..13, y=112..120`, before depth, winding and alpha tests. The four
extra placements cover 43 locations before those tests. This bounds
the direct footprint of that missing batch, not the area affected by
filtering and distorted sampling at the receivers.

Propagating those 99 locations through every nonzero point and bilinear
tap of the four filters gives 207, 639, 3,702 and 3,702 possible dependent
texels. Even expanding the input footprint by one texel in all directions,
allowing the full ±0.081 horizontal normal displacement, linear sampling
and an extra screen pixel for rounding, the rightmost possible **direct**
receiver is at x=215 (x=251 for the four extra placements). The registered
stripe starts at x=992 and the right road at x=1034. Neither can be fixed
by the railing submission in this view. This bound precedes metering;
it does not exclude a change to global exposure.

On the earlier live map (`8342c3c8…`), 3.24% of absolute filtered-map
error is inside the expanded submitted support. Replacing just the 99 raw
locations with the corresponding recorded raw colours and filtering both
maps on the CPU changes 245 texels, moving map MAE from 1.02135 to 1.02061
RGB8. This substitutes **all** writers at those locations, not just railings.
The same CPU filter on the complete reference raw map agrees with the
recorded final map to 0.06586 RGB8 MAE.

#### Which side of the facade reaches the road?

In the earlier scenery-only build (`8342c3c8…`), substituting recorded
raw colours only where the reference is nonblack and the port is black
reduces the filtered left-road sampling envelope error by 1.646 of
1.894 RGB8. The same substitution does not improve the right road or
marking envelope. Replacing the pixels where **both** maps are nonblack
reduces the latter two errors by 2.259 of 2.263 and 1.323 of 1.349.
These are independent substitutions in a nonlinear filter. The envelopes
bound possible lookups; their errors do not measure screen colour.

The reflected camera reverses handedness. Bevy 0.19.1 propagates the
camera's `invert_culling` flag into `MeshPipelineKey::INVERT_CULLING`,
but `MeshPipeline` still defaults to back-face culling. `StandardMaterial`
consumes the bit in its specialization. A standalone planar writer must
do this itself. The recorded one-sided scenery calls use `D3DCULL_CCW`:
keep clockwise projected triangles in framebuffer coordinates. A
two-sided section still needs both orientations.

To separate orientation from shading, rasterize the 51 joined rigid
draws twice with the recorded camera and integer pixel centres, retaining
the nearest triangle of each winding. Compare only where the same
submission wins both versions. Use the installed position, UV and normal
streams and trilinear diffuse and emission samples; this approximation
omits anisotropy, unjoined draws and alpha rejection. Mean absolute RGB8
error on three well-covered sections:

| Placement | Samples | CCW vs GRID | CW vs GRID | CCW vs earlier port | CW vs earlier port |
|---|---:|---:|---:|---:|---:|
| 1129 | 16,022 | 17.057 | 4.247 | 1.252 | 16.207 |
| 1201 | 794 | 7.027 | 1.810 | 1.883 | 7.171 |
| 1282 | 2,005 | 18.209 | 9.311 | 2.841 | 17.979 |

Across all five tested LOD-emissive sections, GRID agrees better with
clockwise samples. On the other two (1250 and 1156), neither orientation
has a strong correlation with the earlier port. Treat these as unresolved
coverage or material differences, not evidence to tune the global light.

The render target named `unfiltered` is a copy. Event 1164 is a
fullscreen triangle, not a scenery submission. In a replay of the
earlier build, the actual input (`main_texture_a`) has **72** draws,
events 808–1094. Record the last *change of RGB* at each texel, not the
last depth write. **51** draws have at least one such surviving change.
Within the three common-orientation regions above, the dominant GPU
events are 828, 860 and 824 respectively (14,900, 743 and 1,957 samples).
Their triangle counts match; event 860 is instanced. Event 828 binds two
256×128 BC1_UNORM inputs for colour and emission. Substituting reference
RGB only at its **14,999** surviving changes reduces filtered error by
**0.4254 RGB8** over the full map, **2.0289** over `[230:320,130:256]`
and **1.2004** over `[220:320,112:176]` (x then y). These rectangles
are map regions, not receiver samples. This is a sensitivity test, not
an attribution of the whole error to one shader.

On the retained draw stream, flipping clip X for the scenery and
reversing the integer X address *after* the first filter tap's clamp
isolates winding without moving the reflections on the road. Identity
and restore agree byte-for-byte on raw, filtered, Day, RGB10 and merge.
Day is also unchanged in the reversed run. Filtered map MAE halves
from **1.0276 to 0.5099** (CPU filter discrepancy **0.0595** RGB8).
All 63,438 pixels of the control facade keep their pre-Type2 colour.
The first changed scene pixel is on row 428, within the bottom 40
rows of the loose upper-city rectangle.

| Pre-Type2 RGB8 MAE | Black | Earlier winding | Reversed | Saved map |
|---|---:|---:|---:|---:|
| Left road | 5.2412 | 4.9882 | 4.8091 | 2.8193 |
| Right road | 2.7212 | 2.3565 | 1.5238 | 1.5233 |
| Stripe rectangle | 4.1280 | 3.4698 | 1.1182 | 1.1142 |
| 1,500 reflection-positive marking samples | 3.9666 | 3.6283 | 3.4762 | 3.4765 |

Reversing the winding changes 1,042 of the 1,500 marking samples.
The large improvement over the stripe rectangle also includes asphalt.
This replay holds the earlier writer list fixed. It does not evaluate
the new range test or add the missing vehicle reflections.

#### Which omissions matter to the remaining left-road error?

Project the 19 vehicle submissions using their individual palette uploads
and section index ranges. The ambiguous disc uses the same LOD as the
other twelve sections of the nearby car; it wins no projected pixels.
Separately project the six rigid placements that the pivot rejected and
the camera-depth plane retains. For each mask substitute reference RGB
only inside that mask in the winding-corrected **raw** map, then run the
same four filters. The table measures the reduction in map MAE (RGB8),
not the change to road pixels. Road columns bound the possible UV footprint
including displacement and filtering.

| Substitution | Raw pixels | Full | Left | Right | Stripe |
|---|---:|---:|---:|---:|---:|
| Vehicle coverage | 9,795 | 0.23030 | 0.00262 | 0.00081 | 0 |
| Depth-admitted scenery | 3,823 | 0.24595 | 1.51987 | 0 | 0 |
| Union | 13,593 | 0.48123 | 1.52432 | 0.00081 | 0 |

The CPU-filter baseline is **0.51208** overall and **1.54731** inside
the left footprint. Placement 1250 alone accounts for a **1.37211**
reduction there. Contrary to the earlier inference from missing pixels,
the left footprint is primarily sensitive to distant facades. Vehicle
reflections still matter elsewhere. These substitutions use reference
colours, do not establish which draw owned them and cannot validate the
runtime selection or shading. See `winding-receivers02/projection.json`
and the labelled `projection.png` under `local/lighting-integration02/`.

#### Visible car colours in the matched road map

The later `loaded04` comparison uses actual RGB from the reflected
vehicle pass instead of the projected silhouette. In G428 the first
19 draws after the black clear are vehicles. Of the 9,727 nonblack
pixels after draw 93810347, 9,719 still have the same RGB after
93811139. Of these, 9,692 match the end of the player draws and 27
changed during the opponents. This test misses black-on-black writes
and cannot identify an overwrite with exactly the same RGB.

Start with the port's live LOD1, lamps-on map. Substitute only these
retained colours in the raw map. Apply the difference of the two CPU
filter results to the port's recorded GPU result, so the control keeps
its rounding. CPU versus GPU filter MAE before substitution is 0.05954.

| Retained RGB substituted | Raw MAE | Filtered MAE | Changed filtered pixels |
|---|---:|---:|---:|
| None | 2.72037 | 0.25929 | 0 |
| Player | 0.17762 | 0.05183 | 10,016 |
| Opponents | 2.71565 | 0.25889 | 207 |
| Both | 0.17290 | 0.05143 | 10,220 |

These vehicle pixels explain 93.64% of **raw map** absolute error at
this pose. The road reads the filtered image through displaced UVs,
Fresnel, coverage and contact lighting. The percentage does not measure
the error of the visible road, nor does the substitution implement
a vehicle writer.

The saved-map control reproduces the live scene, Swig, merge and final
image exactly. With the vehicle colours substituted, the GPU changes
8,653 / 9,733 / 10,931 / 10,931 RGB pixels at those four stages. Both
cases meter at 23 and use gain 5.8984375. On the 302,260 road pixels
outside both observed marking write sets, pre-Type2 MAE moves from
1.35372 to 1.35144 and final from 1.40168 to 1.39792. On the **3,660
changed final road pixels** the improvement is larger: 2.2311 to
1.9199. Of these, 2,341 improve, 1,193 worsen, and 126 keep the same
absolute error. The stripe and car rectangles stay identical. Paint on
the road changes slightly for the worse (11.2128 to 11.2131 final).
The matched crop is the 124 × 88 window with the greatest sum of
maximum-channel changes on that road mask, independent of reference
error. Only the difference column is amplified.

Evidence: `local/lighting-integration03/planar-vehicle-delta01/`:
`maps.json`, `map-ru.png`, `scores.json`, `receivers.json` and `receivers-ru.png`.

#### Reflected depth versus distance to a pivot

Of the 1,297 and 426 common samples for 1250 and 1156, respectively,
**1,144 and 363** never change from cleared RGB. Both placements pass
the signed visibility bitmap. Their pivots are 216.60 and 206.86 m
from the reflected eye. Their world-axis boxes reach depths **188.42**
and **194.67 m** along its forward axis. Even the nearest point of the
first box is 202.04 m away radially. The bridge at 1235 has its origin
326.57 m away but its near extent is at depth 133.80 m.

At the same eye, retaining the bitmap and projected box test, a
200 m radial cut at the pivot admits **40/51** registered rigid draws.
The nearest point of the world box admits **47/51**. Testing the
box against a plane 200 m along the view admits **49/51**, including
all nine previously rejected by the pivot test. Applying each
prototype's own outer LOD distance separately preserves all 49. The
two remaining bitmap exceptions (1139 and 1253) win no sample in the
clockwise CPU raster of this rigid subset.

World-axis box tests against the side and depth planes also retain
**16/16** known ornament instance positions, including fence 824,
which an oriented-box side test misses. They still admit 39 additional
positions of the five tested prototypes. Applying a minimum size of
0.1 to slot-2 boxes already drops one positive rigid call and one
confirmed instance. The car cube threshold is not justified for this
pass. Neither the submission counts nor the omitted entity population
can be inferred from these positive controls alone.

All 64 scenery draws select trilinear mips. LOD emissive uses a 2×
anisotropic sampler for both inputs. The packed AO writers mostly use 4×
diffuse, with either trilinear or 2× on AO; the emissive auxiliary uses
2×. The mixed policies remain per binding. None of the planar scenery
submissions uses the cube's audited near-face point-mip path.

#### Sampling the reflected scenery

The original **117** sampler uses (64 diffuse, 29 AO, 24 emission) on
**74** texture handles agree with the anisotropy and U/V addressing of
the texture in its owning package. The 51 rigid joins plus ten instanced
draws determine 61 materials by draw; the three remaining draws share the
same damage material for every possible assignment. The initial port's
family defaults disagree on 15 uses: 12 AO maps need 1× instead of 2×,
and three grandstand diffuse maps need 2×, 1× and 8× instead of 4×. The
8× map belongs to the minor-sponsor package, not the track object bank.
Both inputs at 1250 already use the correct 2×. Filter choice therefore
does not explain the missing facade there.

The private follow-up resolves all three roles by `container#texture`,
reuses the ordinary loader's package selection and makes a separate
linear view of each used image with its own sampler. The original
colour image retains its own sampling. Across the 18 track object
packages, 10,281 textures specify or default to 1×, 2×, 4×, 6× or 8×.
The package census is not a per-draw rendering result. See
`local/lighting-integration03/planar-filter02/verification.json`.

**Mip levels behind the samplers.** The 74 reference reflection handles
and the two independent main-view board inputs have 534 uploaded levels.
All end at a four-texel short axis. Of these, 458 match the earlier
package inventory directly. The other 76 belong to 15 reflected maps
where the port kept the base only: thirteen 256×128 BC1 building maps,
one 512×256 BC1 railing and one 128×512 BC3 seating atlas. Comparing
the contiguous full-block prefix with each measured upload recovers all
**91/91** levels of those 15 maps, including the 15 bases. In particular
the nonzero trailing allocation bytes of the building textures are not
part of the measured uploads. Neither an exact allocation length nor
these 15 joins establish the meaning of that unused tail. Evidence:
`local/lighting-integration03/bank-uploads01/verification.json` and
`local/planar_prefix_stream.py`.

The matched Vulkan experiment modifies only 15 planar images, their
views, memory offsets and initial data. It preserves their base blocks,
samplers and material bindings. At 60 draw events, 82 sampled images
have 650 verified levels before and 726 after. The independent AO map
is identical. The unmodified replay reproduces both earlier coverage
settings; removing the coverage variant restores all seven recorded
targets in each replay. The final image is the screenshot transfer,
not the preceding merge re-encoded on the CPU.

| RGB8 MAE versus the corresponding reference, cutoff 127 | Base only | Complete blocks |
|---|---:|---:|
| Raw planar | 2.720374 | 2.681848 |
| Filtered planar | 0.259294 | 0.256523 |
| Asphalt alone, before Type2 | 1.44272 | 1.43542 |
| Asphalt alone, final | 1.53406 | 1.51276 |
| Markings, before Type2 | 6.82713 | 6.82490 |
| Markings, final | 11.48463 | 11.47024 |

With the earlier cutoff 63, the same change also reduces final asphalt
error (1.61274 → 1.59103). Neither threshold changes a pixel on the
1,494-pixel stripe support when varying the mip chain. The reflection
helps the road modestly but cannot account for the stripe residual.
At cutoff 63, 946 changed raw pixels last coloured by one horizontal
glass draw regress from 7.234 to 7.349; do not infer every writer
improves. This is a fixed `loaded02` replay with the earlier laser
clock, not a rebuilt renderer. See `planar-prefix01/replay02/scores.json`
and `replay01/writers.json` under `local/lighting-integration03/`.

The retained **port** capture has a different draw list. In
`local/lighting-integration03/planar-gpu-maps02/verification.json`,
all **602** compressed mip levels of its 74 images match one package
entry each, including shape and format. No ambiguous chain occurs among
these 74. There are 118 distinct uses across 72 draws when an inactive
auxiliary slot repeating the colour texture is excluded. On 28 draws,
30 samplers differ from the texture's policy: 18 AO (2× instead of 1×)
and 12 diffuse (seven need 2×, four need 8× and one needs 1× instead
of 4×). The same two sampler handles serve both correct
and incorrect bindings. Changing their global defaults cannot fix this.

Of the 28,490 texels with a recorded last RGB change, 6,076 were last
changed by one of those 28 draws, including 4,794 for the glass bridge
AO input. Count the union: a draw can disagree on both inputs. This is
a measure of potential reach, not the number of texels that would
change with another sampler. Depth-only or numerically identical writes
do not establish a last RGB change.

The descriptor-only control (`local/lighting-integration03/planar-sample-ab01`,
`verification.json` `26daae14…`, `scores.json` `6a0e7bad…`) split four
sampler combinations from the two shared handles. It compared all 72
draws twice with the same textures, geometry and shaders. Only six
sampler fields differ in the two capture descriptions. Both restores
were exact and Day did not change.

| Orientation | Changed raw / filtered RGB texels | Filtered MAE to G428, before → after (RGB8) |
|---|---:|---:|
| Old | 1,373 / 683 | 1.027580 → 1.028402 |
| Mirrored | 1,393 / 892 | 0.509916 → 0.509595 |

With the mirrored winding, 21 changed raw texels fall on projected
placement 1250, 197 in the six depth regions together, and seven in the
car projections. These regions can overlap. On the fixed historical
knockout-positive masks restricted to y ≥ 468, 17,211 / 270,132 asphalt
and 262 / 6,127 marking pixels changed before Type2. Their errors moved
from 1.942542 to 1.942083 and 6.773803 to 6.772473 RGB8 respectively.
After the merge 15,862 and 472 pixels changed. The 1,500 confirmed
stripe pixels, right-road rectangle and facade did not change at either
stage. The left-road rectangle regressed slightly (4.809089 → 4.810492
before Type2). Correct filtering alone does not explain that residual.

#### Integrated reflection depth and remaining error

The shared `combined05` build (`628d17e2…`) and the earlier winding-only
replay use the same camera. The comparison spans builds, so changes
cannot be attributed solely to depth. The filtered error fell from
0.509916 to 0.328312 RGB8. The four-stage CPU filter reproduced the new
GPU output to 0.061165 RGB8. Raw error inside the six projected
depth regions fell from 27.0453 to 4.2214; placement 1250 alone went
from 32.1931 to 3.4666 over 1,303 samples. Outside both depth and
vehicle projections the error rose from 0.2508 to 0.4817.

The 19 reference car draws project onto 9,795 of 81,920 raw texels.
These contain **81.28% of the remaining absolute RGB error**, including
64.52% in the projected body paint. The raw MAE there for all vehicles
is 21.3957. This is potential coverage before alpha and other occluders,
not observed GPU ownership, and not a prediction of the change to road
colour after filtering. See `planar-sample-ab01/combined05-support.json`
`50665684…`. The next direct comparison needs the actual reflected car
geometry and the same asphalt and marking controls.

#### Integrated receiver controls

`combined05/stores` on `628d17e2…` retained seven distinct runs with
exact transfers to their respective PNGs. The six non-legacy Day hashes
agree. The two road regions have 22,306 and 24,466 positive responses,
with or without marking reflections. Before Type2, black → live → saved
map MAE was **5.242 → 2.820 → 2.819** and **2.728 → 1.522 → 1.522**
RGB8. The live, asphalt-only, marking-only and neutral-contact runs had
identical raw and filtered maps and generated contact masks. GPU reads
of the filtered map were **195/19, 195/0, 0/19, 195/19** respectively.

On the 1,494 stripe pixels positive in both marking knockouts, black /
asphalt only / marking only / both / saved gave pre-grade errors of
3.317 / 2.974 / 3.198 / 2.947 / 2.948. Adding marking reflections
changes these samples by 0.227 RGB8 on average. On all 6,323 positive
marking samples below row 467, adding them to asphalt **increases** error
from 6.796 to 6.830; the saved map gives 6.821. These sample sets depend
on the build. The earlier fixed 1,500-pixel set scores 2.893 with both.
None of the 6,323 samples overlaps contact AO in this pose. Of 310,466
positive asphalt samples, 41,101 darken with AO and none brighten.
Independent renders differ in the upper city; the 3,915 changes outside
the AO support are not evidence of contact shading. Receipts:
`receiver-binding-verification.json` `8d176f32…`, `registered-receivers.json`
`67b41766…`, `stages-ru.json` `9a22e85c…`, `admission.json` `40ac2049…`.

The [sun-shadow control](SUN_SHADOWS.md#track-switch-and-clear-only-visibility)
retained all **195/19** reads, both reflection images and the contact
mask. `combined05/systems-stores01/{verification,scores}.json`
(`7eb55227…/af30901c…`) records the absent Day pass explicitly. The two
captures have their own RGB10 → Swig → FP16 merge → final chains
(`10944 → 11150 → 11164 → 11189` and `10934 → 11140 → 11154 → 11179`).
Both bind gain **5.65234375** at Swig. Relative to the shadowed frame,
before Type2 neither capture changes a single RGB sample in the 310,466
positive asphalt pixels or the 1,494 positive stripe pixels. Only 6/6,323
marking pixels change. The final asphalt error rises from 1.798 to 2.317,
the stripe subset from 7.092 to 8.979 and the mixed rectangle from 1.956
to 3.747. The grade and its inputs must be compared before attributing
this to a change in the reflective materials.

#### Why the stripe changes after exposure

The three retained frames bind different 1×1 exposure textures. These
are the values at the Swig draw, after warm-up. The six-row startup
history does not contain these frames.

| Port frame | Meter before packing¹ | GPU code | Swig gain | Mixed stripe MAE at Swig | Same scene at 5.8583 |
|---|---:|---:|---:|---:|---:|
| Sun maps, markers off | 22.8038 | 23 | 5.87890625 | 2.438 | 2.456 |
| No sun maps, markers off | 23.5710 | 24 | 5.65234375 | 3.469 | 2.457 |
| No sun maps, running lights | 23.7134 | 24 | 5.65234375 | 3.469 | 2.457 |

¹ CPU reduction of the actual quarter-size GPU image, rounding each
intermediate UNORM target. Against the preceding GPU stage, the CPU
reductions to 320, 80 and 8 pixels wide were exact. At 32×32, one, two
and three channel samples respectively differed by one code. The final
meter codes match. Over the three full frames the zero-motion Swig
calculation reproduces RGB10 to one code, including the alpha test
between the centre and side taps. The last column changes only gain in
that calculation. It uses an estimate from the reference, not a measured
FP16 constant or a proposed exposure setting. It explains the change
at Swig; it does not measure bloom or softening at merge.

Against the reference quarter-size image, the unrounded spatial
contributions of upper city / car rectangle / remainder are
+0.236 / −0.716 / −0.017 codes with maps, +0.387 / −0.120 / +0.008
without maps and +0.370 / +0.026 / +0.008 with running lights.
The brightening of the car removes a negative error which previously
offset the upper city. In the last case, replacing the city with its
reference samples reduces the estimated meter to 23.352 (code 23).
Replacing just the 128×128 tile at (640,128) yields **23.510**, also
code 23 under the 12-bit bucket conversion. This is a sensitivity test.
The captured sign clocks differ; see [animated sign samples](STATIC_OBJECT_MATERIALS.md#registered-animated-sign-samples).

**Merge isolation.** Reconstructing the three transfers with the actual
160-byte settings, RGB10 Swig, 320×256 softened image and 160×128 bloom
history gives mean errors 0.0193 / 0.0193 / 0.0195 RGB8 against the
display-encoded FP16 merge. The worst error is 1.081 or less. Independently
reconstructing the two-axis blur from the 320×256 reduction and the
frame's gain misses by at most one UNORM code. The table compares CPU
merges to the reference final, not to the subsequent port screenshot.
For each single-input column, replace just that texture of the sun-map
control with the corresponding no-map texture.

| Fixed sample set | Control | Swig only | Softening only | Bloom only | All three | No maps, restore gain to both exposure passes |
|---|---:|---:|---:|---:|---:|---:|
| Stripe (1,494) | 7.114 | 8.698 | 7.165 | 7.114 | 9.000 | 7.114 |
| Asphalt (310,466) | 1.800 | 1.953 | 2.001 | 1.789 | 2.318 | 1.791 |
| Markings (6,323) | 11.523 | 11.839 | 11.456 | 11.523 | 11.941 | 11.531 |

These are nonlinear errors and do not add. Both no-map frames give the
same road results to this precision. The last column retains the new
frame's bloom. Restoring gain in Swig alone leaves the asphalt at 1.983.
Exposure reaching both Swig and softening explains the road regression
in these frames; fixing an exposure value in play would mask the scene
error. Switching only the sign clock never changes the meter code on
the sun-map frame.

#### Matched receivers and marker lights

`loaded02` used one G428 pose, 214.4888 s on the sign atlases and the
track's own sun-shadow veto. The live GPU events were RGB10 10903, Swig
11109, FP16 merge 11123 and final transfer 11148. No Day pass ran. Four
captures had byte-identical raw, filtered and contact textures. Each
reflective asphalt draw used the surface uniform's `rgb_filter.z = 1`.
The 250 other contact ground draws had zero there. This is why comparing
all 445 ground contact reads to the 195 reflection reads failed. The
live / asphalt only / marking only / neutral-contact binding counts were
195+19 / 195+0 / 0+19 / 195+19. The neutral control had no contact reads.
The GPU filtered map differs from the original by 0.273 RGB8 MAE, from
the CPU filter of its own raw map by 0.0605.

| Before Type2, RGB8 MAE | Pixels | Black | Asphalt only | Marking only | Both | Saved map |
|---|---:|---:|---:|---:|---:|---:|
| Left road | 23,625 | 5.242 | 2.852 | 5.242 | 2.852 | 2.819 |
| Right road | 25,326 | 2.729 | 1.523 | 2.729 | 1.523 | 1.522 |
| Positive stripe subset | 1,494 | 3.317 | 2.974 | 3.198 | 2.947 | 2.948 |
| All positive asphalt | 311,116 | 3.759 | 1.573 | 3.758 | 1.573 | 1.535 |
| All positive markings | 6,323 | 6.980 | 6.792 | 6.964 | 6.819 | 6.827 |

Positive means that the receiver brightened a pixel in both independent
switch pairs. These sets can overlap. The marking contribution on the
stripe subset is 0.227 RGB8; it improves that subset but slightly worsens
the larger marking set versus asphalt alone. Contact darkened 62,879
pixels within its 185,330-pixel support, brightening none. Four HDR
histories in each arm identify the last transparent card as the laser
draw (10507 / 10506), with the same BC3 texture but vertex times
6.552800 / 6.235661 s. Replaying only `laser_uv_offset` at the common
214.4888 s eliminates **all 1,161** changes outside support. Every RGB10
difference inside support is identical. Original, identity, measured-time
and restored pre-Type2 and merge stores are byte-exact in each arm.
See `local/lighting-integration01/loaded02/upper-clock01/verification.json`.

Turning on the running lights changes 8,086 pixels in the car rectangle
before Type2, improving MAE from 2.334 to 1.374. The two road rectangles,
stripe rectangle and paint band are unchanged at that stage. The bound
Swig gain drops from 5.8984375 to 5.65234375. Final car error falls from
5.515 to 2.003, but stripe error rises from 2.032 to 3.761. The CPU
meter estimate from RGB10 is 23.412→23.561. Swapping only the two lamp
rectangles gives 23.563 and the reverse swap 23.411; swapping only the
upper image leaves each predicted code unchanged. These are sensitivity
checks, not a reason to override automatic exposure. Evidence:
`local/lighting-integration01/loaded02/{stores/registered-receivers.json,lamp-stores01/scores.json,lamp-stores01/meter01/meter.json}`.

#### Running lights at two detail levels

The `loaded03` comparison holds the camera, vehicle transform, atlas
time, live road map and grading path fixed. The lamp switch selects
the running-light atlas. It is separate from the projected night lights.
The first two columns use LOD0; the last two use LOD1, the exterior
detail level in the reference. Values are RGB8 mean absolute error
against the corresponding reference stage.

| Region and stage | LOD0 off | LOD0 on | LOD1 off | LOD1 on |
|---|---:|---:|---:|---:|
| Vehicle before Type2 | 2.334 | 1.374 | 2.151 | 1.170 |
| Vehicle final | 5.515 | 2.003 | 5.314 | 1.754 |
| Paint band before Type2 | 0.402 | 0.402 | 0.386 | 0.386 |
| Paint band final | 0.444 | 1.794 | 0.429 | 1.780 |
| Asphalt alone before Type2 | 1.443 | 1.443 | 1.435 | 1.435 |
| Asphalt alone final | 1.534 | 2.101 | 1.513 | 2.089 |
| Positive stripe before Type2 | 2.947 | 2.947 | 2.947 | 2.947 |
| Positive stripe final | 7.125 | 8.979 | 7.125 | 8.979 |

At LOD1 the lamp switch changes 7,983 vehicle pixels before grading
and no pixels in the two road rectangles, paint band or frozen marking
set. At both levels the FP16 gain actually read by Swig drops from
5.8984375 to 5.65234375. A better final lamp match therefore coexists
with a worse stripe match on **identical stripe inputs**. Do not solve
this by increasing the material's emissive term.

The full marking rectangle includes the right edge of the rear wing.
Changing detail level alters 200 RGB10 pixels there, all at x=992…995,
y=553…609. None belong to the 1,494 responsive stripe pixels. Across
the wider 6,323-pixel marking sample only 23 change, all outside the
1,777-pixel interior. Retain the full rectangle for historic comparisons
but use the response masks to discuss the material.

Evidence: `local/lighting-integration01/loaded03/lamp-lod01/`
(`scores.json`, `support.json`, `lamp-lod-ru.png`, `stripe-location.png`).

**Where the stripe changes.** The four GPU readbacks in `meter01` show
code 23 with the lamps off and 24 with them on, at both detail levels.
The 1,494 stripe pixels have the same pre-Type2 RGB10 in all four
frames. Their error at Swig grows from 8.580 to 9.859 RGB8 with the
lamps on. A CPU check of Swig at the bound gain agrees to one RGB10
code over each frame. At a common gain, both lamp states give the
same predicted stripe-rectangle error at each detail level.

The metering input is sparse. In the 320×256 GPU image, ten samples at
full-frame centres x=348…380 step 8 and y=428,436 contribute +0.075318
to the unrounded luminance difference in 8-bit units. In a CPU sensitivity
test, substituting only these reference samples moves LOD0/on from
23.5883 to 23.5102 and LOD1/on from 23.5627 to 23.4845. The CPU
model predicts code 23 in both cases using a 12-bit bucket before
packing. The `down_x4` shader implements that operation explicitly,
but `luminance` writes to the UNORM attachment directly. Omitting both
samples at any one x still predicts 23. Substituting only the remaining samples
in the surrounding rectangle has no effect. These are substitutions in
the meter, not a render with corrected scenery. See `meter01/scores.json`,
`meter01/support.json`, `meter01/board.json` and `meter01/exposure-ru.png`.

The GPU check (`meter01/meter-pass01/verification.json`) runs the actual
fullscreen vertex, reduction and luminance fragments on the saved 320×256
inputs. Baseline and restore reproduce all four smaller targets byte for
byte in all four cases. Replacing just the ten samples changes both lamp-on
codes from 24 to 23, also when any one column is omitted. Both off cases
remain at 23. In 10% steps the first change is at 70% for LOD0, **40%**
for LOD1. At 30% for LOD1 the CPU predicts 23 but the GPU writes 24 from
the same input and identical 8×8 RGB (unrounded 23.532531). The CPU
bucket is therefore not a general model for the final conversion. This
experiment stops at the meter; it does not change exposure history or
render new scenery. See the [board geometry and samplers](STATIC_OBJECT_MATERIALS.md#registered-animated-sign-samples).

The board samples are identical in all four port inputs. Their mean
RGB8 excess over the reference is (+54.5, +62.6, +74.0). In another
32 GPU reductions, replacing just the eight samples without later
events in the LOD1/on pixel history still gives 23 for both lamp-on
cases. Replacing only the other two leaves both at 24. Replacing only
the bottom row gives 24 for LOD0/on and 23 for LOD1/on. Both lamp-off
cases remain at 23 throughout. The identity, full substitution and
restore match the earlier GPU results byte for byte. Evidence:
`meter01/meter-clean01/verification.json`, `board-writes01/chain.json`.

#### Separating marking colour from edge alignment

The broad marking set above includes 5,671 pixels that also respond to
asphalt. Splitting it by **response continuity**, not by geometry, gives
the following errors on the same recorded frame. Interior means all nine
samples of the 3×3 neighbourhood responded to the marking switches.

| Before Type2, RGB8 MAE | Pixels | Black | Asphalt only | Both | Saved map |
|---|---:|---:|---:|---:|---:|
| Marking interior | 1,777 | 1.913 | 1.480 | 1.368 | 1.369 |
| Remaining marking pixels | 4,546 | 8.961 | 8.869 | 8.950 | 8.960 |
| Reference RGB range ≥24 within markings | 4,290 | 4.050 | 3.731 | 3.683 | 3.683 |
| Asphalt response without marking response | 305,445 | 3.689 | 1.467 | 1.467 | 1.428 |

Replacing live with saved reflections changes the remaining marking
pixels by only 0.071 RGB8 on average. A registration test instead
split the non-border marking samples into alternating 32×32 blocks
(3,242 fit / 3,065 held out). On the held-out blocks, sampling the
port at (−½,−½) relative to each reference pixel changed pre-Type2
error from 6.704 to 3.144 and final error from 11.201 to 4.600.
The opposite offset with the same bilinear filter gave 8.981 and
17.382. Sampling the reference at (+½,+½) instead gave 3.721 and
5.643. The best pre-Type2 offset on the discrete fit grid was
(−1,−½), only 0.004 better on holdout than (−½,−½). The latter
also **increased** pre-Type2 interior error from 1.368 to 1.490.
These are image translations, not a correction to material UVs or
the gameplay camera. Check the actual projected geometry next.
See `local/lighting-integration01/loaded02/{wet-colour01,wet-registration01}/metrics.json`.

The registered geometric control reads the same main matrix in c4 and
c8 at all 53 reflective surface and 16 marking draws. Using the fixture's
actual 51.999985843° vertical FOV, eye and look-at, a CPU projection of
the eight sign corners from their model matrices agrees with the recorded
WVP to within 0.00041 px per axis after accounting for the difference
between integer and half-integer sample centres. The predicted displacement
of the **projected geometry** is (+½,+½), opposite to the resampling
offset above. The corresponding maximum residual on synthetic rays at
2–200 m was 0.0106 px. This is a prediction for the camera experiment,
not a measurement of live raster coverage, temporal jitter or MSAA.
See `local/lighting-integration03/wet-camera01/verification.json`.

**Combined cutout and clock check (`loaded03`).** The two isolated controls
predicted 45,171 and 1,162 changed RGB10 pixels respectively, with no
overlap. The combined capture reproduced the predicted image byte for byte.
Contact darkened 62,876 pixels inside its support, none outside, and never
brightened the scene. The live planar map was read by 195 surface and 19
marking draws. Turning either reader off preserved the other reader and
all 195 reflective, 250 ordinary and 19 marking contact reads.

| Before Type2, RGB8 MAE | Black | Asphalt only | Both | Saved map |
|---|---:|---:|---:|---:|
| Left road rectangle | 5.242 | 2.849 | 2.849 | 2.819 |
| Marking rectangle | 4.056 | 1.053 | 1.049 | 1.045 |
| Chromatic marking response, 4,290 pixels | 4.050 | 3.729 | 3.682 | 3.683 |
| Marking interior, 1,777 pixels | 1.913 | 1.480 | 1.368 | 1.369 |
| Remaining marking pixels, 4,546 pixels | 8.961 | 8.875 | 8.961 | 8.960 |
| Asphalt response alone, 305,445 pixels | 3.689 | 1.443 | 1.443 | 1.428 |

The marking rectangle includes the underlying asphalt. Treating its whole
improvement as a decal effect would overstate that contribution. Relative
to `loaded02`, final error on asphalt alone decreased from 1.613 to 1.534,
but on all 6,323 responsive marking pixels it increased from 11.463 to
11.485. The support was frozen: 40 marking pixels stopped responding and
65 started. Their intersection with the old mask is a separate diagnostic.
On the original 3,065 held-out samples the half-pixel translation gave
6.712 → 3.152 before Type2 and 11.216 → 4.565 at final. The pre-Type2
fit still favoured (−1,−½) on the full sample, but (−½,−½) gave less
error on chromatic edges (3.842 vs 4.235).

Evidence: `local/lighting-integration01/loaded03/`:
`combined-controls.json`, `stores/{stages-ru.png,registered-receivers.json}`,
`{wet-colour01,wet-registration01}/metrics.json`. The rear lamps in the
comparison panel are off in the port; the body crop includes that difference.

The window build `c5d9e2dd…` from the same 44 source files passed both
SMAA and native DLAA. The first three post-warmup captures were at
ticks 4645/5271/5896 and 4615/5240/5865, with 483.36 m of travel in
each run. Both resize runs changed 960×540 → 1024×576 → 960×540,
rebinding 108 references at each change. The raw, filtered and contact
textures changed with motion and had the right dimensions after each
resize. Two separate ForcedNight windows also passed. See
`windows/verification.json`, `transitions-01/maps.json` and
`post-verified.json`. These were native-resolution tests.

#### Marking geometry and the remaining edge error

The `loaded04` eight-arm replay confirms the live map on 195 asphalt and
19 marking draws. Isolating either family removes only the other family's
reads. The contact control darkens 62,876 pixels, none outside the 185,330
supported pixels. The three map hashes and 56/59 baseline masks are stable.
The [board correction](STATIC_OBJECT_MATERIALS.md#registered-animated-sign-samples)
affects the lamp-on road through exposure. It does not repair marking edges
in the scene before Type2.

After this correction the four LOD0/LOD1 × running lights off/on captures
all give meter code 23 and gain 5.8984375. Within each LOD switching the
lights changes **zero** stripe, marking edge, marking interior and
historical asphalt-only pixels both before Type2 and in the final frame.
It changes 8,086/7,983 pixels in the car region before Type2. Final car
error falls from 5.515 to 1.898 at LOD0 and from 5.314 to 1.589 at LOD1.
These are marker lamps, not the projected night-light pass. Evidence:
`local/lighting-integration01/loaded04/lamp-complete01/{scores.json,lamp-lod-ru.png}`.

For the LOD1 lamp-on view the 16 original reflective decal draws have
unique vertex/triangle count pairs across the two loaded splits (9,670
triangles). Projecting them with the captured matrix gives the following
diagnostic partition of the frozen edge samples. The columns are mean
absolute RGB8 errors against the original, measured from the render.

| Projected points inside a triangle, diagonal ±¼ px | Pixels | Before Type2 | Swig | Final |
|---|---:|---:|---:|---:|
| Both | 2,838 | 5.41 | 14.52 | 11.58 |
| One | 1,045 | 12.79 | 29.75 | 13.94 |
| Neither | 663 | 17.32 | 35.97 | 22.46 |

The latter two groups account for 61.82% of edge error before Type2.
On the held-out support they account for 57.48% (826 of 3,065 pixels).
All 1,777 interior samples lie inside at both points and at each of the
five other tested offsets. Their pre-Type2 error is 1.37. The projection
uses continuous edges, without culling, depth, filtered alpha or snapping.
Count pairs are a geometry association, not proof of actual colour writes.

The original target itself is **2× MSAA**: calls 1554 and 1556 create
1280×1024 A2B10G10R10 and D24S8 at quality zero. The same device binds
these two handles at 93815002–3. The 16 draws use `LESSEQUAL`, no depth
writes and straight alpha for RGB. Separate alpha uses zero/zero. The
fixed-function alpha test is off; the fragment cutoff still applies.
The port log records single-sample encoded decals even when the lamp
pass has two independent opaque depths. A diagnostic variant separates
translated centres from paired coverage. No result from that variant
is assumed here.

Evidence: `local/lighting-integration01/loaded04/bank-receivers.json`,
`{wet-colour01,wet-registration01}/metrics.json` in that run, and
`local/lighting-integration03/{wet-layers-geometry02/verification.json,wet-layers-geometry02/startup.txt,wet-layers-score01/scores.json,wet-layers-score01/geometry-ru.png}`.

#### Which marking draws actually change colour?

With the same camera and LOD1 running lights, compare the target before
and after **each** reflective marking draw. The original yields 9,707
RGB8 changes at 9,674 distinct pixels. Thirty-three pixels change twice.
Only seven of the 9,674 differ again by the scene endpoint. Neither
capture shows any alpha change across these draws. The original replay
differs from the historical reference by one code at two scene and three
Swig pixels. None intersects the projected geometry, observed writes or
frozen supports. This qualifies the marking comparison only.

On the port, the API call at draw ID minus one can replay the draw itself.
Use the last actual writer to the same RGB10A2 attachment, including the
seed at each span boundary. Recheck all 19 after-images against the first
replay. Eight draws change 7,960 distinct pixels, 73 of them invisible
after rounding both sides to RGB8. The nine sampled atlas chains match
installed bytes, with separate 4×/2×/1× wrap samplers. Twelve draws have
a candidate in the original by atlas and face count, including all eight
that change RGB. The seven unmatched draws cause no observed change;
the first has two possible installed sections. These are associations,
not proofs of identical index buffers.

| Fixed support | Both change RGB | Original only | Port only | Neither |
|---|---:|---:|---:|---:|
| Union of writes | 6,741 | 2,933 | 1,219 | 0 |
| Marking interior | 1,777 | 0 | 0 | 0 |
| Marking edge | 3,830 | 9 | 693 | 14 |
| Held-out marking | 2,737 | 3 | 325 | 0 |
| Stripe | 1,469 | 0 | 25 | 0 |
| Historical asphalt-only | 693 | 2,269 | 223 | 302,260 |

The original changes 4,058 pixels outside the frozen marking mask.
Keep that mask for comparability, but also report the union and the
302,260 road pixels with no observed change on either side. An unchanged
code is not proof of no coverage. Mean scene errors on shared, original-only
and port-only writes are 5.42, 10.38 and 13.81 RGB8 respectively.

Snapping triangle positions to 1/256 pixel and using top-left fill, the
diagonal pair `(-¼,-¼),(+¼,+¼)` covers all 9,707 original changes:
3,689 at one sample and 6,018 at both. Integer, half-integer and opposite
diagonal controls miss 2,102, 2,928 and 493 changes. Clipping triangles
to the exact horizontal viewport before sampling missed `(0,496)` and
`(0,555)` on `!TJ`; limiting evaluated pixels instead preserves the
negative sample at x=0. The single half-integer point covers all 7,960
port changes; the original diagonal misses 1,041. This tests where a
write is possible, not depth acceptance or texture alpha.

Evidence in `local/lighting-integration03/`: `wet-layers-native01/verification.json`,
`wet-layers-port02/{layers,verification}.json`, `wet-layers-join01/{scores.json,writes-ru.png}`
and `wet-lanes-guard01/{geometry,native,port}.json`.

#### Indexed geometry and raster phase

The final upload to each of the 16 original vertex/index buffer pairs
matches the installed indices, positions and primary UVs (17,651 vertices,
9,670 triangles). The UV pair is half precision at byte 16 of the 56-byte
vertex. Read the actual Vulkan index ranges and base vertices instead of
matching by triangle count. All 19 port submissions have a unique ordered
indexed position and UV sequence in the two packages. This resolves event
10390 to `!AY`, not `!LD`. Twelve sequences occur in both submissions;
none of the four original-only or seven port-only draws changes RGB here.
The GPU uses straight source alpha for RGB, zero/zero for alpha and
reverse-Z greater-or-equal with depth writes disabled.

Of 2,976 **per-draw** original changes missing at the corresponding
port draw, 2,928 fall outside its half-integer coverage. The remaining
48 are inside; coverage alone does not establish a passed depth test or
nonzero filtered alpha. Counting **pixels** after taking the union instead
gives 2,933 original-only and 1,219 port-only, as above. See
`wet-native-buffers01/verification.json` and
`wet-lane-read01/centre/{read,scores,topology}.json`.

The `wet-raster04` Vulkan replay uses the earlier `loaded02` LOD0,
lights-off frame. Move the 23 indexed viewports containing 1,310 draws,
not the completed image. The unmodified stream reproduces seven stored
targets. Raw and filtered reflection stay identical across all arms.
Contact AO depends on the shifted depth prepass: exclude the same dilated
union of changed AO samples in all road measurements. It removes no
held-out, interior, edge or stripe samples.

| Raster translation (pixels) | Held-out scene | Swig | Merge | Display |
|---|---:|---:|---:|---:|
| none | 6.704 | 16.836 | 11.200 | 11.201 |
| +½, +½ | 2.159 | 4.687 | 3.402 | 3.397 |
| −½, −½ | 10.501 | 26.939 | 19.275 | 19.273 |
| +½, 0 | 6.311 | 15.997 | 10.997 | 10.997 |
| 0, +½ | 2.508 | 5.737 | 4.408 | 4.405 |

Values are mean absolute errors in RGB8 units. Merge uses the original
display as reference. The positive diagonal reduces stripe display error
7.125 → 1.440 and facade error 5.215 → 2.577, but increases the vehicle
rectangle from 5.515 to 6.863. Do not apply a blanket translation: three
paired viewports already start at +½ and two optical draws shift clip
coordinates. The old `vehicle_interior` label on a background rectangle
is not a vehicle measurement. Use the actual car and lamp rectangles.

`wet-once01` keeps those five existing corrections and translates just
the other 18 viewports. Removing the duplicate coverage translation
alone brings the vehicle display error to 6.584. Bypassing the 22
remaining integer-centre interpolation calls in the ten affected shader
modules brings it to 5.440 (2.280 before Type2). Raw reflection, filtered
reflection and contact AO match the positive arm byte for byte. The
non-lamp part of the rectangle improves from the original baseline
1.687 to 1.607, but the small paint rectangle worsens from 0.444 to
0.666. The held-out marking reaches 3.396 and the whole frame 2.941
versus 11.201 and 4.133. This is a captured-stream experiment, not
qualification of the camera path, LOD1, moving wheels or a new default.
See `wet-raster04/{metrics,stages}.json` and `wet-once01/{scores.json,phase-ru.png}`.

With the `loaded04` banks and a fixed explicit camera basis, the five
subview offsets (zero, positive half, negative half, horizontal, vertical)
give held-out final errors of 11.212, 3.336, 19.167, 11.024 and 4.358.
The positive half gives edge 4.268, stripe 1.436, asphalt-alone 0.998
and car 6.863. All five raw maps agree. Reconstructing the basis itself
changes 6,582 final pixels and the raw map relative to plain; all six
filtered maps agree. Compare shifts against explicit zero. This is the
LOD0 lamps-off camera test in `local/lighting-integration01/paired-display01/projection01/outcomes.json`.
See also the [moving vehicle controls](TREAD_NORMAL_DETAIL.md#moving-lacetti-wheel-history-paint-and-tyre-geometry)
for the effect of shifting paint twice.

#### Registered projection and marking coverage together

The `phase-app01` build uses one offset in the perspective matrix for
the registered main view. It takes the extra half pixel out of the
paired opaque and crowd viewports, the lamp vertex path and the
existing paint and lamp interpolation corrections. With this matrix,
projected planar UVs still need their half-texel correction. The
two-sample marking variant uses the existing independent opaque depths.
The reflection camera is unchanged.

The first encoded replay log is a **warm-up** count, not the number
of marking draws in the captured frame. With the paired variant,
frame 30 has spans 14 + 12 + 6 + 13. At Restore, warm-up removes the
temporary visibility and culling overrides. Frames 31–183 all have
12 + 2 + 5, with both samples and independent backing active. The
independent centre capture has 19 indexed marking draws. Reject a
missing span or a fallback in the settled frames; do not require the
initial count of 45 throughout.

Shibuya, 1280 × 1024, LOD1, lamps on, atlas time 214.4888 s. Each
number is final RGB8 mean absolute error against the same reference.
The 3,065 held-out marking pixels use the pre-existing alternate blocks.

| Variant | Edge | Interior | Stripe | Held out | Facade | Car | Frame |
|---|---:|---:|---:|---:|---:|---:|---:|
| Current | 13.709 | 4.828 | 7.125 | 11.253 | 5.215 | 1.589 | 3.410 |
| Reflection mip prefix | 13.691 | 4.821 | 7.125 | 11.227 | 5.215 | 1.589 | 3.404 |
| Main projection only | 5.628 | 5.901 | 5.521 | 5.629 | 3.067 | 1.648 | 2.592 |
| Projection and prefix | 4.212 | 2.106 | 1.434 | 3.326 | 2.577 | 1.492 | 2.191 |
| Both plus paired markings | 1.606 | 1.853 | 1.388 | 1.463 | 2.577 | 1.492 | 2.146 |

The last two rows have byte-identical raw and filtered reflections
and contact AO. The small paint rectangle worsens from 0.429 to 0.636
versus current even though the full car rectangle improves. Do not
attribute the facade change between projection alone and projection
plus prefix to the road shader from these display frames. Check the
meter, gain and colour before Type2 separately. These are diagnostic
captures; the fixed-pose projection is not a gameplay default.

On the earlier draw masks, final error for common, native-only and
port-only pixels drops from 9.565 / 12.498 / 18.191 to 1.761 / 1.362 /
1.977. The paired step alone changes 31,761 display pixels, none in
the 63,438-pixel facade or 196,344-pixel vehicle control. Of the 4,546
edge pixels, 4,206 improve and 276 worsen between the current and
paired images. The mean absolute residual after removing the per-pixel
RGB mean drops from 2.100 to 0.409 on edges and 0.945 to 0.368 on the
stripe. This measures channel differences separately from brightness.

The previous asphalt mask contains marking writes. Excluding all
observed marking writes in either historical frame leaves 302,260
pixels. Excluding the footprint of 16,240 changed half-resolution AO
samples as well leaves 278,254. Final error here is 1.406 → 0.875 →
0.797 for current, both and paired. The last step changes 17,719
of these pixels. **No historical write does not mean clean asphalt
in a new render**: a different sample can become visible, and the
display includes neighbouring colours. Use a geometry exclusion and
pre-Type2 data for a stricter road control.

Evidence: `local/lighting-integration03/phase-run01/{progress.json,final-controls.json,phase-ru.png}`.

All four independent GPU captures subsequently reproduced their separate
screenshots byte for byte. There is no Day attachment on this route.
The paired sequence is RGB10A2 before Type2 (10923), meter (10993),
FP16 adaptation (11061), Swig (11129), FP16 merge (11143), then final
transfer (11168). Compare against the retained current LOD1 frame,
with the same lighting, camera and animated atlas time. Errors are
in 0–255 codes. Merge is compared in display space to the original
final reference.

| Area | Stage | Current | Projection + prefix | Add marking pair |
|---|---|---:|---:|---:|
| Marking edge | Pre / Swig / merge | 8.842 / 21.149 / 13.706 | 2.678 / 5.743 / 4.215 | 0.994 / 2.426 / 1.611 |
| Marking interior | Pre / Swig / merge | 1.368 / 5.439 / 4.829 | 0.890 / 2.523 / 2.113 | 0.742 / 2.240 / 1.861 |
| Car | Pre / Swig / merge | 1.170 / 1.985 / 1.590 | 1.112 / 1.870 / 1.492 | 1.112 / 1.870 / 1.492 |
| Small paint area | Pre / Swig / merge | 0.386 / 0.657 / 0.430 | 0.343 / 0.558 / 0.631 | 0.343 / 0.558 / 0.631 |

The paint regression first appears at merge in this comparison.
The marking pair changes 4,728 RGB pixels before Type2, 9,812 at
Swig and 31,761 at merge. Of the 278,254 historical road controls
above, only 302 change before Type2. The facade and car do not
change at any of these boundaries when adding the pair.

Projection alone has meter 24 and measured gain 5.65234375. The
other four frames have meter 23 and gain 5.8984375. With projection
fixed, restoring the reflection prefix changes 54,733 RGB pixels
before Type2, **none** on the facade, car or stripe. Swig changes
57,174 / 120,392 / 1,494 on those three regions respectively.
The facade improves from 4.322 to 1.860 **before** Type2 when the
projection moves; it stays at 1.860 when adding the reflection mips.
Likewise the two signs improve from 12.912 / 6.314 to 3.493 / 1.710
before Type2. Evidence: `phase-run01/{stages.json,stages-ru.png}`,
`stores/<arm>/stores/verification.json`, `meters/<arm>/<arm>/meter-replay.json`.

The geometry check `footprint.json` uses the 16 indexed sections,
integer centre plus both diagonal samples, including the guard band.
Of 26,851 pixels in the projected union, 639 have centre coverage only
and 3,967 have paired coverage only. In the first set, moving just the
projection and restoring reflection mips worsens error from 4.073 to
15.892; the pair brings it back to 3.255. In the second set, the same
three errors are 7.529, 5.565 and 2.102. All display changes larger
than three codes from pairing lie within one pixel of the union.
Outside an eight-pixel margin the 228,812 remaining road pixels have
error 1.340 → 0.8384 → 0.8381. Outside 32 pixels there are no display
changes from pairing anywhere. Pairing primarily corrects the markings,
not the colour of the road away from them.

**Reject a global main-camera offset.** The projection and prefix
variant scores 55/59 instead of 56/59. Only `jarama-ordinary` /
`pit-window-far` changes from pass to fail. All three dry scenes report
zero planar receivers and no live road camera. `prepare_writers`
returns before the prefix switch on that path. The result is a useful
test of moving a whole scene even when there is no reflective road.

Recompute the original ranks on the unchanged 180 pixels. Native /
current / shifted luminance P10 is 174.514 / 173.165 / 179.096 and
P90 is 248.759 / 246.326 / 242.730. The median gets closer, but the
range compresses: contrast error −1.46% → −14.29%. Replacing only the
left 80 samples in the current result leaves −1.46%; replacing only
the right 100 gives −15.33%. The two substitutions localize the
failure; they are not render variants. See `phase-run01/gate/`,
`pit.json` and `pit-ru.png`. Keep projection and marking coverage
independently selectable during qualification.

#### Marking-only raster on the three daylight controls

The same executable with only the reflection mip prefix enabled gives
three identical images and the same 59-row TSV as `loaded04`. These
are negative controls for the prefix switch: no planar receiver was
active. With only the marking pair enabled, the projection stays
unchanged. This variant translates the two-sample marking viewport
by half a pixel and omits the duplicate UV correction in that path.
All three runs report independent backing and paired marking spans
on the settled frames: Le Mans 5 + 1, Jarama 8 + 1, Istanbul 1 + 1.
The messages describe submissions, not per-pixel depth choices.

Both variants retain **56/59**, with exactly the original failures
`wire-common-background`, `crowd-left` and `yellow-flag`. The marking
test changes eight regional scores. The four road crops below reproduce
the TSV directly from the three sets of PNGs. The Le Mans asphalt region
includes a white stripe; the result does not isolate a material change.

| Region | Pixels | Current MAE | Marking pair MAE | Better / worse |
|---|---:|---:|---:|---:|
| Istanbul road marking | 1,176 | 8.100 | 2.197 | 838 / 269 |
| Le Mans asphalt | 26,280 | 2.594 | 1.992 | 1,891 / 836 |
| Jarama asphalt in shadow | 5,920 | 0.967 | 0.832 | 161 / 56 |
| Istanbul open road | 2,160 | 1.464 | 1.502 | 65 / 248 |

Evidence: `phase-run01/gate-prefix/compared.json`,
`phase-run01/gate-native/compared.json`, `phase-run01/dry.json` and
`phase-run01/dry-ru.png`. The shared candidate in
`decal-shared01/markings.patch` removes the test switches, separates
the lens and marking spans, checks backing again at each span and
retains the centre draw when lanes or backing are unavailable. The
marking fragment source matches the tested variant. This patch needs
its own build, wet captures, interactive and fallback checks.

#### Material coordinates without moving geometry

The G428 `loaded02` LOD0, lamps-off replays changed only the incoming
UVs in the single-sample fragment programs. For each interpolant `v`,
use `w = position.w` (reciprocal clip W). Extrapolate `v*w` and `w`
separately by subtracting half the sum of their X and Y derivatives,
then divide the two results. The staged WGSL keeps the original UV if
the extrapolated denominator is not positive enough. The replay uses
`OpDPdx` and `OpDPdy` (207 and 208). The translated two-sample views
already supply this phase. Leave them alone, as well as world position,
projected reflection UV, screen coordinates, depth and camera projection.

| Region, RGB MAE | Before Type2, original port | UV0 only | UV1 only | Both | Final, original port → combined |
|---|---:|---:|---:|---:|---:|
| Asphalt outside the 16 px marking margin | 1.575 | 0.404 | 1.574 | 0.403 | 1.421 → 1.000 |
| Held-out asphalt blocks | 1.578 | 0.405 | 1.577 | 0.403 | 1.427 → 0.996 |
| Animated sign 8025 | 12.912 | 10.909 | 4.679 | 3.492 | 15.410 → 2.887 |
| Animated sign 8037 | 6.314 | 4.803 | 2.978 | 1.710 | 5.025 → 0.939 |
| Facade | 4.322 | 2.389 | 4.236 | 2.252 | 5.215 → 3.177 |

The road mask contains 221,712 pixels; alternating 32 × 32 blocks
reserve 110,642 of them. The facade responds only to the mapped
two-UV scenery group, not the road, signs or one-UV scenery controls.
The opposite offset raises the facade error to 6.657 before Type2.
The two one-UV controls behave differently: the mapped group reduces
final frame MAE from 4.133 to 4.126, the basic group raises it to 4.136.
The combined replay excludes the basic group.

The 349,919 changed road, 7,195 sign and 437,830 scenery pixels are
disjoint and predict the combined pre-Type2 RGB exactly. Raw and filtered
maps, contact AO, meter 23 and gain 5.8984375 are unchanged across both
series. Identity and restore reproduce baseline. Combined frame MAE falls
from 2.771 to 1.898 before Type2, 5.056 to 3.888 at Swig, 4.134 to
3.358 at merge and 4.133 to 3.357 at final. Final facade error drops
at 38,592 pixels and increases at 14,744. These are replay measurements,
not qualification of a renderer default or a comparison to LOD1 lamps-on.

Evidence under `local/lighting-integration03/`: `wet-material-phase01/`
and `wet-facade-phase02/` contain verification, scores and labelled panels.
The independent WGSL trial `wet-uv-app02/` targets non-jittered forward
main colour only. `wet-uv-shader01/` checks shader composition. Check
registered application output and the same three F1164 exceptions before
selecting any material family.

The checked sign and mapped fragment modules both contain a kill in
`alpha_discard` and another in the fragment entry point. The opaque
blend bits alone do not rule out an alpha test. On one sample Bevy
sets `MAY_DISCARD` for mask and alpha-to-coverage. The night cutoff can
also run independently of that flag. To separate colour from visibility,
`wet-cutout-phase01` stages the original and shifted material samples,
exchanging only the base alpha between them. The diagnostic requires a
matching depth store and a complete-shift control before scoring.

`wet-uv-masked01` preserves the original PBR base alpha under
`MAY_DISCARD`, including vertex opacity, UV transform and mip bias.
All 60 shader compositions passed and the invalid masked member was
rejected. Composition alone does not establish depth agreement.

The combined experiment `wet-combined01` also applies the
[fixed-fill reflector](STATIC_OBJECT_MATERIALS.md#reflective-scenery-without-an-occlusion-map).
It requires the single-sample, unjittered forward main colour pass,
an RGBA16F target and a compatible vertex layout. Only the reflective
road path with a valid basis qualifies; the animated emitter also
requires UV1. The translated backing and crowd passes remove the UV
adjustment because their viewport already supplies it. Shader checks
passed 90 compositions across six cases and rejected a missing helper.
`wet_combined_run.py check` establishes the 48 comparison regions and
59 dry flags, including an identical-input comparison at all four
colour stages. It does not measure a combined render.

The old LOD0 lamps-off replay improves the 599,040-pixel upper city
from 3.918 to 2.546 before Type2 and 5.597 to 4.111 at final. For
each native RGB component, distance outside the port's local min/max
interval gives a lower bound on error after any convex combination of
nearby samples. The mean bounds at radius two are 0.415 and 0.787.
A zero bound does not establish a match. Just 3,891 pixels responding
to the separate `basic` UV control account for 16.5% and 28.9% of those
bounds. These are response masks, not proof of draw ownership, and
this capture predates the external barrier fix. Evidence:
`local/lighting-integration03/wet-city-residual01/{scores.json,city-ru.png}`.

On the later `loaded04` application, **without** the material UV trial,
the same upper city measures 3.832 before Type2 and 5.400 at final.
On the 3,891 response sites the corresponding errors fall from 30.864
to 22.103 and 74.981 to 55.746. All 721 sites that changed before
Type2 improved. The remaining 3,170 did not change. The LOD and lamp
controls gave the same city pixels. These comparisons separate the
existing scenery changes from the earlier UV replay; the two gains
cannot be added. See [reflective scenery](STATIC_OBJECT_MATERIALS.md#reflective-scenery-without-an-occlusion-map)
and `local/lighting-integration03/wet-city-current01/{scores.json,current-ru.png}`.

#### Joint reflection and marking controls

The registered LOD1, lamps-on comparison uses the unshifted camera, atlas
time 214.4888 and the same contact AO, meter 23 and gain 5.8984375. All
four variants use live reflections. **Prefix** restores the verified mip
levels of the reflected scenery. **Pair** changes the marking raster and
its depth samples. The last 30 observed paired frames used 12, 2 and 5
marking draws in order, with independent backing available in every span.

| RGB MAE, before Type2 / final | Before | Prefix | Pair | Both |
|---|---:|---:|---:|---:|
| Marking edge | 8.842 / 13.709 | 8.839 / 13.691 | 1.016 / 1.645 | 1.010 / 1.632 |
| Colour range above 12 on that edge | 7.322 / 12.112 | 7.323 / 12.121 | 1.058 / 1.670 | 1.059 / 1.669 |
| Held-out blocks | 6.743 / 11.253 | 6.738 / 11.227 | 0.952 / 1.529 | 0.946 / 1.511 |
| Stripe | 2.947 / 7.125 | 2.947 / 7.125 | 0.742 / 1.393 | 0.742 / 1.393 |
| Road outside 16 px | 1.564 / 1.395 | 1.555 / 1.370 | 1.564 / 1.395 | 1.555 / 1.370 |
| Whole frame | 2.535 / 3.410 | 2.533 / 3.404 | 2.480 / 3.301 | 2.478 / 3.295 |

The last arm's raw and filtered reflection match prefix alone. Car,
facade and both signs have identical pre-Type2 RGB in all arms. On
the 251,552 asphalt samples beyond eight pixels from the union of
projected marking coverage, adding the pair to prefix changes **zero**
pre-Type2 or Swig samples. At merge and final it changes 5,010 there
(peak two final codes), 365 beyond 16 px (peak one), none beyond 32 px.
This separates the local marking fix from its wider postprocessing
footprint. The two effects are not exactly additive: 823 pre-Type2
pixels and 10,615 final pixels have different RGB deltas depending on
the other setting. Evidence: `local/lighting-integration03/wet-joint01/`
(`scores.json`, `distance.json`, `joint-ru.png`, trace `73656fc0…`,
events 10926, 11132, 11146 and 11171). These are diagnostic arms of
`phase-app01`, separate from qualification of the shared build.

**Colour of the markings themselves.** Select pixels from the original
draws alone, without requiring the port to draw anything there. Of 9,674
pixels written by at least one of the 16 draws, 9,634 have one RGB change
that survives to pre-Type2. At 4,732 of them the range of the three
signed channel changes is at least eight RGB8 codes. For each pixel
subtract the Rec. 709 weighted RGB error from the three channel errors
before taking mean absolute values. This measures colour separately from
brightness in encoded space, not perceptual hue.

| Colour MAE on those 4,732 sites | Before | Both |
|---|---:|---:|
| Pre-Type2 | 2.016 | 0.317 |
| Swig | 4.297 | 0.620 |
| Merge vs original display | 2.131 | 0.408 |
| Display | 2.130 | 0.406 |
| Display, 2,353 alternate 32 px blocks | 2.156 | 0.382 |

Final RGB MAE is 12.885 → 1.669. Mean signed red-minus-blue error
is −3.055 → +0.057. The display colour improvement holds at thresholds
4, 12, 16 and 24. Six of seven contributing draws improve; the four
samples of 93823303 change from 0.713 to 0.725.

The draw's own contribution can also be estimated by subtracting the
before and after mean of its captured RGB10 samples. Against original
RGB8 draw deltas, colour error is 2.072 at centre, 1.542 for translation
only, 1.808 for two samples only and 0.399 with both and independent
depths. These deltas are not measurements of the subsequent resolve.
The centre lane capture is `loaded04` with the same pre, merge and
display stores as diagnostic centre. Evidence:
`local/lighting-integration03/wet-stripe-colour01/{scores.json,stripes-ru.png}`.

Route 5 is a second wet layout, with Lacetti LOD0, a different camera
and atlas time 72.25. Of 98 surveyed packages, the eight Shibuya routes
are the only layouts with this reflective road and marking combination.
`wet-holdout01` faces a divider; `wet-holdout02` uses the open lane.
Both attached 44 draws. The second view settled at 14, 3 and 5 paired
draws; centre and restore are byte-identical. Prefix changed 15,473
final pixels; the pair then changed 60,710 with identical maps. AO was
identical across all four renders. This checks response and repeatability,
not accuracy against another original frame.

`wet-route-shared02/verification.json` repeats the open lane with
`wet-shared01` and no diagnostic selectors. All 1,310,720 display RGB
pixels match diagnostic joint, versus 72,554 different from centre and
60,710 different from prefix alone. A second run enabling only the map
dump reproduces the same PNG and all three diagnostic joint maps
byte-for-byte. Both runs attach all 44 reflective and contact receivers.

**History budget.** In `wet-span-history02/history.json`, a host check
across five captured spans admits earlier marking samples only when
centre depth, both nonzero lane depths and the entire FP16 resolve
including alpha still match, with a veto for intervening optics. Each
of 12 negative controls rejected all 2,163 eligible instances. The 22
overlapping writes have distinct saved lane colours; another 11 measured
depth failures would pass. Those 11 lie outside the frozen edge, stripe
and paint masks. Of all 33 sites only nine touch the edge; perfect RGB
there would lower edge MAE by at most 0.00892 before Type2. This is a
bound on the observed sites, not a resimulation of subsequent blending.
It does not justify a full-frame history allocation by itself.

#### Live reflection contribution after the marking change

On the joint LOD1 frame with lamps on, zero only the sampled reflection
RGB in the road or marking consumer. Keep the producer, sampler, depth,
coverage and contact AO. The 195 road submissions include 117 single-
sample draws and 78 translated two-sample draws; all 19 marking draws
use two samples. Replacing both programs with identities and restoring
the originals reproduce the live frame byte for byte. Raw and filtered
maps, AO, pre-Type2 alpha, meter 23 and gain 5.8984375 agree across all
arms. Lower RGB MAE is better; merge is compared with the reference
display image, not with a separate reference merge.

| Region and store | Neither | Road only | Marking only | Both |
|---|---:|---:|---:|---:|
| Held-out road, pre-Type2 | 3.3315 | 1.5565 | 3.3315 | 1.5565 |
| Held-out road, final | 8.3067 | 1.3743 | 8.3067 | 1.3743 |
| Coloured marking, pre-Type2 | 2.1735 | 1.0312 | 1.9559 | 0.9084 |
| Coloured marking, Swig | 5.7477 | 2.5461 | 5.2336 | 2.3691 |
| Coloured marking, merge | 9.3946 | 1.8679 | 8.7181 | 1.6723 |
| Coloured marking, final | 9.3793 | 1.8593 | 8.7032 | 1.6695 |
| Held-out coloured marking, final | 9.6235 | 1.6968 | 8.9780 | 1.5021 |
| Full frame, final | 5.3849 | 3.2960 | 5.3793 | 3.2949 |

With the road live, marking reflection changes 4,394 of the 4,732
coloured sites before Type2. It changes none of the 221,712 road
sites beyond the 16-pixel exclusion, and 24 there at display. The road
underneath accounts for most of the reflection response on the stripes.
The marking itself lowers their final chromatic error from 0.4146 to
0.4058 (held-out 0.3971 to 0.3823).

On the same capture, correcting only the **single-sample material UV**
lowers held-out road error from 1.5565 to 0.3828 before Type2 and from
1.3743 to 0.9342 at display. Separately removing the projected half
texel from both translated road passes changes 2,542 pre-Type2 pixels,
all from the later opaque backing, none from the crowd replay. On those
response-selected pixels the pre-Type2 error falls from 1.0341 to
1.0166, but the opposite offset does better at display (1.8640 vs
1.8792). Keep projected UV separate from the material change.
Evidence under `local/lighting-integration03/`: `wet-live-sources02/`,
`wet-live-cross01/{verification.json,scores.json,reflection-ru.png}`
and `wet-backing-planar01/{verification.json,scores.json}`.

#### Spatial detail in wet highlights

The G428 asphalt response is not just a local colour offset. Keep the
same 110,642 held-out road pixels in 171 blocks of 32 × 32. A synthetic
control adds the *mean* live-minus-disabled RGB in each support block
to the disabled result. It matches the live block averages exactly
without using native values; nothing clips on this road sample. Compare
horizontal and vertical pairs only within one block, subtracting signed
RGB differences before taking the absolute error in 8-bit units. The
mean offset then cancels. All columns except the mean control use GPU
stores. The last column changes the single-sample road material UV on
the live path; it is not an independent UV-only test on the disabled path.

| Before Type2 | Disabled | Local mean | Live | Live + road UV |
|---|---:|---:|---:|---:|
| RGB error | 3.332 | 2.168 | 1.557 | 0.383 |
| Chroma error after subtracting Rec.709 weighted RGB error | 0.505 | 0.417 | 0.371 | 0.245 |
| 1 px contrast error (203,733 pairs) | 1.942 | 1.942 | 1.962 | 0.466 |
| 4 px contrast error (176,281 pairs) | 2.669 | 2.669 | 2.226 | 0.499 |
| 8 px contrast error (146,761 pairs) | 2.883 | 2.883 | 2.268 | 0.508 |
| 16 px contrast error (93,061 pairs) | 3.137 | 3.137 | 2.350 | 0.516 |

At four pixels the live map improves 123 blocks and worsens 40; the
net gain survives removing the best block. At one pixel the live map
alone is slightly worse on both halves. On 2,353 held-out chromatic
marking sites, the live map lowers RGB error from 2.234 to 0.893 and
one-pixel contrast error from 0.986 to 0.857. The road UV change leaves
both marking scores the same at this precision.

There is a separate high-frequency discrepancy **after** the scene
store. On the same held-out road pairs, mean absolute one-pixel contrast
in the native and live + UV images is 1.897 / 1.797 before Type2,
1.711 / 2.959 after Swig and 1.173 / 1.649 after merge. The port trial
explicitly uses zero velocity. A CPU check of that filter agrees within
one RGB10 code. Applying it to the native pre-Type2 preview with the
port gain (5.8984375) still gives contrast 3.129. Allowing one RGB8
code either way at input and output, 25,621 held-out sites remain
outside the predicted interval in at least one channel. In the first
164 × 86 highlight crop the count is 6,111 of 14,104. This rejects the
joint zero-motion and port-gain assumption, without identifying which
input differs. The native draw at 93824494 samples point-filtered
FP16 vectors from 93814433 and adaptation from 93824438. Check those
before changing the material or applying any additional softening.

Evidence: `local/lighting-integration03/wet-spatial02/{scores.json,wet-ru.png}`
and `wet-swig-detail01/scores.json`. The two crops were fixed by the
earlier port response, independent of target error. The comparison uses
the native merge before later presentation overlays.

#### Camera motion against the wet road

The original camera moved **38.16 mm** between the two transforms used
in the velocity pass. This is enough for the near road to travel several
pixels. A fixed camera is a poor control for the texture of the highlight
after Swig, even when the scene colour and exposure match.

The typed vertex constant records give one previous matrix (206 uploads
to c12, c64 or c222) and one current matrix (53 uploads at c0 or c4)
in the velocity pass. Eleven other matrices have the same first three
rows but five different translations; exclude those. The current matrix
matches all 43 c4/c8 uploads bound at the 53 reflective ground and 16
marking draws, bit for bit. Using only the first coefficient to identify
the view would have included the eleven translated matrices.

The prediction uses the port's opaque D32 from an earlier registered
capture with identical executable, camera and car pose. Its reversed
projection has clip Z = 0.1 at all 16,806 checked post-vertex positions.
Solve for a stationary point from screen XY and W = 0.1 / depth, then
project it with the previous matrix. Convert the displacement to FP16 UV
as in the Bevy prepass. Use the existing 0.05 scale, unit clamp, 15.7922
pixel extent, alpha partition and five taps. Keep the port's live + UV
scene and gain 5.8984375. No motion texture or reference colours
determine the displacement.

| Swig RGB error | Still GPU | Camera prediction | Rotate 90° | Average four axes |
|---|---:|---:|---:|---:|
| Held-out road (110,642) | 1.797 | 0.517 | 1.412 | 0.912 |
| Other road half (111,070) | 1.827 | 0.522 | 1.414 | 0.915 |
| Held-out coloured markings (2,353) | 2.224 | 2.081 | 4.373 | 3.276 |
| First highlight crop | 3.429 | 0.858 | 2.654 | 1.624 |

The rotated control preserves the length at each site. In the first
crop its contrast strength (3.424) is close to the camera prediction
(3.473) and reference (3.596), yet its RGB error is three times as high
as the prediction. Matching sharpness alone would miss this difference.
On the held-out road the predicted displacement after shutter and
extent has median 3.165 px, p95 7.005 px. RGB improves in 145 blocks,
worsens in 24, and still improves without the best block. One-pixel
contrast error falls from 2.191 to 0.516. The same calculation on native
preview colours gives 0.390 RGB error using native-style coordinates and
centred FP16 encoding, still with the port gain.

This is a static-world calculation, not a moving-car measurement or a
reason to apply more filtering in the material. The ordinary driving
renderer already has a live vector path. Verify the reference velocity
store and the paired renderer before attributing any remaining error to
that path. Evidence: `local/lighting-integration03/wet-motion-pair01/pair.json`
and `wet-motion-score01/{scores.json,motion-ru.png}`.

#### Measured shutter and triangle interpolation

One replay saved the vector attachment at 93814433, scene at 93824229,
adaptation at 93824438, Swig at 93824494 and merge at 93824831. The
float planes round-trip through binary16. Read the vector as `2*RG-1`
and adaptation gain as green, **5.87890625**. The independent previews
differ by at most one RGB8 code and agree everywhere on the clean road.
On the held-out road, 25,545 sites exceed the still-camera interval
with the measured gain. None exceed it with measured motion and gain
on the original scene. This interval allows one code at each end for
the 8-bit scene and Swig previews.

Keeping the port's live reflection and road UV input, the held-out
Swig error is 1.797 still, 1.792 changing gain alone, 0.436 changing
motion alone, 0.433 changing both. The static camera-pair model above
gives 0.517 at unchanged gain. Its direction is close but the magnitude
error grows on the near road. Near the bottom right the reference
motion can be about 20% shorter even where depth agrees closely.

To test interpolation, project the indexed reflective ground with both
typed matrices. For each vertex, let `c` and `p` be the current and
previous clip positions. Compute `n = c.xy*p.w - p.xy*c.w` and
`d = c.w*p.w`. Interpolate **n and d** perspective-correctly, then
divide and convert to pixel displacement. This is different from both
interpolating the two positions before projection and interpolating
already divided displacements. Apply the same 0.05 scale, unit clamp
and 15.7922 px extent. Use centred FP16 for the last three trials.

| Shutter error in pixels, median / p95 | Held road | Other road half |
|---|---:|---:|
| Port depth and projected point, FP16 UV | 0.076 / 1.418 | 0.078 / 1.433 |
| Ground geometry, projected point | 0.069 / 1.400 | 0.071 / 1.418 |
| Interpolate divided displacement | 0.321 / 11.119 | 0.345 / 11.149 |
| Interpolate products then divide | 0.015 / 0.022 | 0.015 / 0.022 |

On the 110,631 covered held-out sites, errors over a pixel drop from
16,470 to 275. With the original point estimate on the 11 uncovered
sites, the full held-out Swig error becomes **0.437**. The corresponding
other-half error is 0.437. The marking error remains 2.072 (2.062 with
measured motion). The geometry trial uses 57 candidate sections for 53
colour draws, including two ambiguous count pairs. It predicts 234,234
of 234,258 sites across the road, markings and two crops. It does not
identify the motion-pass index buffer or the foreground writer at each
site. This is a CPU test of the interpolation rule, not a reason to
change the reprojection vectors shared by temporal antialiasing.

Evidence: `local/lighting-integration03/wet-swig-vectors01/verification.json`,
`wet-swig-detail02/scores.json`, `wet-motion-score02/scores.json` and
`wet-projective-motion01/result.json`.

On the same fixed input, carrying a separate half-float difference
from ordinary UV motion predicts a held-road endpoint error of 0.318
RGB8 versus 0.370 with ordinary motion and 0.318 with measured vectors.
The corresponding marking errors are 1.544, 1.552 and 1.540. This small
additional scene improvement does not justify changing the shared
motion buffer. `wet-projective-grade02/result.json` reproduces the
original masks while filling the complete display crops.

#### What the rear view can test about wheel motion

In the G428 Supra's current palette, the rim, tyre and disc on each
corner rotate together relative to the caliper. Rear left / right
angles are both 166.235°, front left / right −173.929° and 167.867°.
These are current orientations. The motion proxy instead uses four
small increments. The 48 typed writes to c231–236 give the expected
three joint IDs per wheel and one repeated value within each triple:
−0.0492897034, −0.0492897034, −0.0492820740, −0.0492858887 radians.
Thirteen of 14 geometry-matched draws have this register state. The last,
93814395, has twelve 1000 sentinels and zero increments. Register state
alone does not show which shader uses the values.

Compare the closest projected tyre or rim to the blue channel of the
motion store within one half-float spacing. The packed position stream
differs from installed positions by up to 0.42 micrometres; use the
measured stream. Only **one** compatible sample survives, rear-right
tread at (898,738). All other candidates are over 0.6 m farther than the
recorded depth. At that one point, rigid motion, negated upload and raw
upload give 0.929, 0.004 and 1.853 px error. This rear view cannot
qualify the wheel correction. Use the side-on moving Lacetti for visible
wheel work. See `wet-motion-wheels01/result.json` and
`wet-spin-vectors01/result.json` in the same private evidence root.

#### Does the wet highlight survive the final grade?

Yes in the static-world prediction. Feed the original GPU Swig store
through the recovered grade first. On 234,258 sites per configuration
the largest departure from the GPU merge is one RGB8 code in all five
configurations (mean 0.0051–0.0085). The 320×256 reduction agrees
exactly in the live control. MainDS uses offsets −1 and +1, whereas
the next bright-pass reduction samples the adjacent pair −1 and 0.
Using MainDS offsets twice failed this control by up to eight codes.

Now replace only the Swig displacement. The scene, pre-motion bloom and
softening inputs, gain, tint and vignette stay fixed within each row.
The bloom weight still responds to the new Swig colour. G428's exterior
has zero bloom history weight. Errors below compare display codes with
the original merge, before the interface. The first column is a GPU
measurement; the others are CPU calculations.

| Region and port input | Still GPU | Still model | Camera | Rotated 90° |
|---|---:|---:|---:|---:|
| Held-out road, neither reflection read | 8.307 | 8.304 | 8.304 | 8.313 |
| Held-out road, both live reads | 1.374 | 1.376 | 0.865 | 1.139 |
| Held-out road, live + road UV | 0.934 | 0.934 | 0.370 | 0.905 |
| Other road half, live + road UV | 0.941 | 0.941 | 0.374 | 0.898 |
| Held-out road, equal presentation endpoints, live + road UV | 0.821 | 0.821 | 0.408 | 0.798 |
| Held-out coloured markings, live + road UV | 1.487 | 1.487 | 1.552 | 3.003 |

Motion alone cannot recover the missing reflection. With both reads
and corrected road UV, the prediction improves 137 held-out road blocks
and worsens 28; the benefit survives excluding the strongest block.
The two highlight crops respond differently (1.832 → 0.705 and
0.674 → 0.644). The markings need a separate check.

For that check, replace RGB in **only the input to Swig** with the
original 8-bit preview, keeping the port's alpha, gain and both
pre-motion branches. Select the 9,674 pixels changed by the original
marking draws independently of port coverage. The controls below report
the predicted final RGB8 error on the two halves of the coloured subset.
This tests where the error enters, not a way to render the scene.

| Substitution with camera motion | Held-out (2,353) | Other (2,379) |
|---|---:|---:|
| None | 1.552 | 1.658 |
| Marked pixels | 0.560 | 0.591 |
| All other pixels | 1.383 | 1.517 |
| Both | 0.367 | 0.444 |
| Only round the port's marked RGB to 8 bits | 1.556 | 1.681 |
| Only replace alpha | 1.531 | 1.662 |
| Only replace RGB for bloom and softening | 1.529 | 1.614 |

Most of the residual is already present in the marked scene RGB.
Draw 93823293 alone rises from 2.823 to 3.307 on the held-out half and
from 4.754 to 5.306 on the other. Replacing the marked input brings
those errors down to 0.730 and 0.699. That test includes any background
visible through or instead of the marking. It does not isolate a defect
in the paint or its blend factor. Evidence: `wet-motion-merge01` and
`wet-motion-stripe01` in `local/lighting-integration03/`.

#### A foreground silhouette inside the marking mask

Seven pixels at **x = 364–370, y = 593** account for 210.77 of the
424.04 summed pre-grade mean absolute RGB errors over the 286 held-out
coloured sites of draw 93823293. All seven have two geometrically
covered samples, but only one changes RGB in the port. The other sample
sees a surface about 2.53 m from the camera rather than the road at
11.08 m (view-axis depths). At (369,593) the original goes from
22/17/13 to 81/62/49. The port ends at 41/32/25. The discrepancy
is present before Swig, and the later road UV change leaves it intact.

The nearby recorded depth owners **10353 and 10350** correspond to the
two pieces of the rear spoiler, bare metal and paint respectively.
Each index count (432 and 774) is unique among 93 LOD1 pieces. Count
alone is insufficient: projecting the installed indices in the rest pose
also reproduces all 26 measured primitive IDs and their D32 values
within 5.21 × 10⁻⁷. The 24 metal hits use primitives 99 or 129;
the two paint hits use primitive 78. The same calculation predicts
primitive 129 at the seven extra foreground samples, within 4.76 × 10⁻⁷
of the attachment. Those seven are depth predictions, not additional
pixel histories.

For the original pose, match each of the 14 motion draws to a unique
colour draw by stream 0, offset, stride, index buffer and complete draw
range. Require the exact current camera and all 58 three-row joint
matrices to agree at both consumers. Sixteen other draws still have
one of those c12 writes bound but fail the geometry join. Do not treat
them as additional vehicle draws.

Joint 39 moves by **1.435 mm** from the installed transform composed
with the body. Projecting the measured joint instead of the rest joint
removes the seven foreground hits and 13 of the nearby 26 hits. It
does not cover the seven opposite road samples. Substituting the
position stream from the earlier planar draw on the same vertex buffer
does not change coverage in either 47×22 crop; it differs by less than
0.0005 mm on each part. In the two crops the rest transform covers
23 and 24 additional samples respectively. The calculation considers
only these two sections. Check actual depths in the registered run
before assigning a colour improvement to the pose.

Of the 58 current joints, 34 differ from rest by over 0.1 mm.
The boot and spoiler agree in displacement to within 0.007 mm per
axis. The doors, side windows and mirrors agree within 0.011 mm on
each side. All twelve wheel, tyre and disc transforms change rotation;
the four calipers have their own transforms. A rigid camera/body
pair alone does not register these surfaces. The observations describe
the recorded pose; they do not establish which physical process moved
the parts or prescribe offsets for another frame.

This boundary is only part of the stripe residual. On the full
held-out coloured set, substituting the original RGB only where
fewer samples change than the geometric coverage predicts reduces
the modelled merge error from 1.552 to 1.431. Substituting only where
**both** samples change reduces it to 0.954. Draw 93823337 still
dominates the summed error. Preserve valid foreground depth tests.
Evidence under `local/lighting-integration03/`: `wet-motion-owners01`,
`wet-motion-colour01`, `wet-motion-boundary01`, `wet-motion-joints01`
and `wet-motion-panel01/edge-ru.png`.

#### Marking coverage without moving the camera

The following four G428 renders use the same camera, LOD1, lamps on,
atlas time, unfiltered and filtered reflection, contact AO, meter (23)
and gain (5.8984375). Translation means a half-pixel viewport offset on
the marking draw only. For the translated shader the projected reflection
coordinate already has the desired phase; subtracting another half pixel
would shift this input twice. Screen AO still uses the fragment position.

| Marking raster | Edge before Type2 | Edge final | Inside final | Stripe final | Held-out final |
|---|---:|---:|---:|---:|---:|
| Centre | 8.842 | 13.709 | 4.828 | 7.125 | 11.253 |
| Translated centre | 2.785 | 4.289 | 2.030 | 1.454 | 3.439 |
| Two samples | 7.549 | 11.925 | 5.019 | 7.141 | 10.142 |
| Translated pair | 1.016 | 1.645 | 1.743 | 1.393 | 1.529 |

The translated pair reduces frame MAE from 2.5354 to 2.4797 before
Type2 and from 3.4102 to 3.3010 at display. The facade is unchanged.
The first differences in the car rectangle appear at merge, with 16
final pixels changing by at most one code. The scene and Swig car
pixels are identical. These are measurements of the diagnostic variants.

The original changes RGB at 9,674 distinct pixels. Count a port pixel
when at least one sample changes RGB10. Across the 12 matched indexed
position/UV streams, the four omitted original draws contribute zero
RGB changes. The port also submits extra geometry. The translated pair
has 9,652 common, 22 original-only and 289 port-only pixels; the old
centre gives 6,741 / 2,933 / 1,219. The endpoints have different code
precision. These counts do not measure equality of the resulting colour.

F1460 adds two independent decisions to replay planning. A translated
marking cannot share an encoded span with a lens, even when both use
two lanes: the viewport and centre depth policy belong to the span.
The same restriction applies when merging non-adjacent spans. The
small-cover test uses both dimensions, not area or stripe thickness.
At 1280 × 1024 its 64-pixel setting scales to 82 pixels. For the eight
draws with RGB writes out of 19 in `wet-lane-read01/native`, the indexed
post-vertex positions in `wet-pair-clip01` bound four widths from below
at 851, 1,049, 1,058 and 288 pixels after margin and viewport clipping.
The other four cross the eye plane and require the full rectangle.
Thus no colour-writing draw in this saved view is small enough for the
shortcut if the bounds enclose the vertices. This is a geometry check,
not a capture of the new planner. See `lock-migration01/span-budget.json`.

The two settings are not independent **controls** at ba44b416c. The
planner only requests next-frame bounds when span merging is enabled.
Extraction clears the previous bounds, so switching merging off also
leaves the small-cover test with full-view fallback rectangles. Compare
hoisting with both small cutoffs set to zero. Then compare zero and
the default cutoff with merging enabled in both runs. The pair with
merging disabled and different cutoffs is a fallback control only.

Counting each matched draw independently leaves 33 missing writes,
all within the predicted pair coverage. The model also misses one
actual extra write at (173, 521). The corresponding centre-only test
had 2,928 misses outside coverage and 48 inside it. Pixel history for
those **48 centre** misses shows 21 failed depth tests and 27 discarded
fragments. All six common controls passed and all six outside controls
were absent.

The independent two-sample history for the 33 pair misses shows 50
depth failures and 16 absent samples. Seventeen pixels failed depth
on both samples; the other 16 failed on their only covered sample.
No sample passed or reported shader discard. Twelve positive controls
reproduce the changed sample codes, including (173, 521) on lane 1.
Of the 33 misses, 15 used independent depths and 18 fell back to the
centre; 11 of those 18 already had a write from an earlier span.

Of the 289 extra writes, 214 change the mean of the two RGB10 samples
by less than one RGB8 code in every channel. Rounding both means to
RGB8 removes 110 differences, not all 214. This is a sensitivity test,
not a model of the original resolve. The 75 larger extras have final
MAE 18.88 versus 0.98 for the 214 small ones. Only 25 of the 322
per-draw differences overlap the frozen 4,546-pixel edge mask. They
account for 110.7 of 7,476.3 summed final absolute error there (1.48%).
Location alone does not establish the cause of the residual colour.

The actual vertex outputs settle the boundary at (173, 521): primitive
1676 of draw 10876 covers lane 1. Lane 0 is (+¼,+¼) about the translated
centre. This order covers all 65 observed fragments, the reverse only
24. Use 1/256-pixel snapping for the edge test, not the depth plane:
unsnapped interpolation predicts all 50 failures and 15 passes; snapped
interpolation predicts only 44 and 10. Raster depth bias was disabled.

At 15 of 33 missing locations, at least one covered sample lies in
front of the opaque depth but behind the centre depth actually used.
Eleven follow an earlier **marking** span (seed 10494) with its resolved
colour, centre depth and opaque depth pair still intact at seed 10852.
Four have a colour mismatch without a previous sampled write. The
other 18 locations would still fail using the independent depths.
Do not substitute the original opaque colours over an earlier blend.
Two last reported crowd colour writes disagree with the actual depth
attachment; use attachment values, not the last colour writer, to
decide visibility. See `wet-pair-clip01/{verification,depth,owners-score}.json`.

All five sampled spans passed independent checks of both seeded depths,
write history and untouched pixels. Of 9,963 span-pixel RGB changes on
markings, 9,939 used two different opaque depths. The other 24 used
the current scene: centre RGB differed from the reference in all 24,
and 22 also had an earlier sampled write. Seed colour was within one
RGB10 code; resolve within half a code of the two-sample mean. The
separate zero-alpha blend cleared 19 nonzero lane values, producing 14
resolved alpha differences, all accounted for in the pre-Type2 store.

Evidence under `local/lighting-integration03/`: `wet-decal-probe01/`
(`scores.json`, `markings-ru.png`), `wet-lane-read01/*/topology.json`,
`wet-missing01/scores.json`, `wet-lane-read01/native/{codes,budget}.json`,
`wet-pair-history01/scores.json`, `wet-backing01/native/scores.json` and
`planar-vehicle-delta01/receivers.json`.

#### Why a reflection mip can change an unrelated stripe

In the rejected **global projection** test, adding only the mip prefix
changes 54,733 scene RGB pixels and no alpha. The stripe, car and facade
have no scene RGB change, even after expanding to the four Swig inputs.
Changing only exposure in the CPU Swig check changes 1,022,957 RGB10
pixels, including the entire 1,494-pixel stripe. CPU Swig agrees with
the four captured controls within one code. The GPU meter, rather than a
local reflection sample, accounts for the change on the stripe.

Only green at (1, 6) changes in the 8 × 8 reduction, from 19 to 18.
In its 128-texel 320 × 256 input footprint, 48 RGB values differ, 21
in green. Swapping only those 21 green values on the GPU reproduces
the entire opposite 8 × 8 image and meter in both directions (24 ↔ 23).
Swapping the complement does neither. Baseline and restore reproduce all
four reduction levels. Neither nearest rounding of mean luma nor a
12-bit conversion of that unfiltered mean predicts every meter code.
The swap demonstrates sufficiency, not uniqueness. See
`phase-run01/transfer.json` and `phase-run01/prefix-meter01/verification.json`.

The missing step is rounding inside the **sixteen bilinear taps**.
On an RTX 4070, Vulkan 621.47, let S be the sum of the four byte values
of one channel at a 2×2 block. `((257*S + 2) >> 2) / 65535.0` as FP32
matches all 1,021 possible sums, different packings of those sums and
the held inputs. This rounds a half upwards, unlike the final UNORM8
write. Reconstructing the FP32 dot product of the sixteen taps is within
one ULP on 59 distinct captured inputs. The 12-bit display conversion
then predicts all 59 meter values and 20,480 independent scalar stores.
Nearest rounding misses 14 and 8,401 respectively.

The transition to 24 is at `378 * 255 / 4096 = 23.53271484375`.
The phase-only input has arithmetic mean luma 23.5325625, but filtered
luma 23.5331100. With the prefix the changed green tap drops from 4,048
to 3,984 in UNORM16 and luma falls to 23.5219766. The second boundary
case, `lod1-on-upper_clean`, moves from arithmetic 23.5325313 to filtered
23.5329238. Both apparent exceptions are explained without changing
adaptation. The joint input gives 23.4857874, code 23.

The working meter samples the four texel centres per block explicitly
and uses the shared display conversion. In the Vulkan harness it matches
the prior device path byte for byte on all 59 inputs and both sides of
all 255 transitions. This is a portability guard for the last reduction,
not evidence of a visual improvement on this adapter or a cross-device
test. Evidence: `wet-meter-precision02/measurement.json`,
`wet-meter-taps01/scores.json`, `wet-meter-portable01/verification.json`.

#### Coverage cutouts in the reflected scene

The `loaded02` GPU replay identified 60 scenery draws, 96 instances and
82 textures (650 mip levels), with no sampler mismatches. Of 1,218
pixels outside the projected car and distant-depth regions that got
worse since `combined05`, **1,026** last changed RGB at the mesh fence
(event 926). The bridge overlaps these projections but is not the last
colour writer there. This check cannot identify depth-only writes.

Joining by triangle count, diffuse map and position gives 51 rigid
sections, 32 ornament section instances on 16 placements, and 9 prop
instances. All 92 translations are exact. Comparing the original basis
directly fails at placement 163 (maximum difference 0.00021619); passing
the basis through the scale and quaternion decomposition used by
`Transform::from_matrix` predicts the stored axes within 0.000000364
across the 92. Four additional port instances remain: three sections at
one position and a distant building at another. The three native damage
draws are outside the join.

The native draws `93810544` and `93810561` use three fence and four
grandstand instances. Both disable culling and test **GREATER 127**.
The other 62 scenery draws use 63. Port draws 926 and 922 also disable
culling but their material uniforms both held 63. Of 87 mask-32
techniques, only `object_simple_mesh` and its instanced and scenery
variants enable level-2 alpha-to-coverage. Their stored reference is
0.25, just like ordinary single-sided materials. Sidedness alone is
insufficient: the skin variant has coverage disabled.

Replaying the same command stream with the measured cutoff on just
these seven instances gave the following RGB8 MAEs. The identity,
explicit 63 and restored arms reproduce both maps, RGB10 and merge
byte for byte.

| Region | Before | Fence only | Stand only | Both |
|---|---:|---:|---:|---:|
| Raw map | 2.91782 | 2.73508 | 2.90635 | 2.72037 |
| Filtered map | 0.27268 | 0.25975 | 0.27234 | 0.25929 |

The joint change affects 1,245 raw and 2,094 filtered pixels. Outside
both projected regions raw error falls from 0.31773 to 0.10846.
Pre-Type2 asphalt error falls from 1.57320 to 1.54980 on the 311,116
positive samples. The 6,323 positive marking samples worsen slightly,
6.81938 to 6.82713. Merge converted to sRGB versus the native final
changes from 1.80301 to 1.72618 and 11.46133 to 11.48270 respectively.
The right road and stripe rectangles are unchanged. This is a fixed
replay, not a new game screenshot. See
`local/lighting-integration03/loaded02-{planar-maps04,regions01}/` and
`local/lighting-integration01/loaded02/{planar-placements01/join-trs.json,planar-cutout01/scores.json,planar-cutout01/cutout-ru.png}`.

#### Unmatched scenery in the reflected view

The four remaining submissions were isolated in the same captured frame.
The table gives changed pixel counts after omitting one draw at a time.
Depth was read after the last scenery draw, before filtering.

| Placement and section | Event | D32 | Raw RGB | Filtered RGB | Scene RGB10 | Merge |
|---|---:|---:|---:|---:|---:|---:|
| 1295 `!Ec` | 972 | 2 | 2 | 15 | 205 | 179 |
| 1295 `!Dc` | 984 | 26 | 26 | 527 | 12,823 | 11,986 |
| 1272 `!iQ` | 1004 | 0 | 0 | 0 | 0 | 0 |
| 1295 `!Fc` | 1020 | 0 | 0 | 0 | 0 | 0 |

No sample changed depth alone. Making all four sections solid changed
nothing. Section `!Gc` is a separate blended, non-depth-writing pass.
Removing both placements reduced filtered error from 0.27268 to 0.27162
and asphalt error before Type2 from 1.57320 to 1.57187. This measures
their effect, not the reason for the missing original submissions.
See `local/lighting-integration01/loaded02/planar-extra01/scores.json`.

#### Sunlit asphalt and the near shadow map

The two registered Jarama executables reproduced their saved images
exactly. Their Day masks agree over both road rectangles. The material
in the newer build uses the screen mask where the older one read the
cascades directly. The recorded surface had no separate normal texture.
With that surface's shader changed in isolation, the following errors
compare the sRGB-encoded merge to the original **final** image. A native
pre-Type2 image was not available for this comparison.

| Lookup in the recorded draw | Sun, 21,525 pixels | Shade, 5,920 pixels |
|---|---:|---:|
| Earlier build (`combined05`) | 4.312 | 1.059 |
| Screen Day (`loaded02`) | 5.233 | 0.970 |
| Direct cascade | 4.305 | 1.035 |
| Screen Day, white contact | 5.233 | 0.970 |
| Screen Day, macro filter 1× → 6× | 5.233 | 0.970 |

The cascade control changed 20,706 sunlit pixels before Type2; neither
contact nor the macro sampler changed one. It reduced the pre-Type2
difference from the earlier build from 1.768 to 0.072 RGB8. In shade the
screen mask was closer to the original. The evidence points to the
visibility read, not a general change in the colour of the road.

Reconstructing near-map positions from receiver depth and fitting a local
plane to adjacent pixels gave 5,640 blocked taps in the sunlit rectangle.
After undoing the 0.4 m depth bias and evaluating the plane **at each
sampled shadow texel**, all 5,640 were within 7 mm of the road. None of
the 23,585 blocked taps in shade was within 5 cm. The car layer blocked
neither rectangle. These are consistent with self-shadowing in sunlight
and a separate occluder in shade. Changing only the lattice origin left
5,626 blocked taps in sunlight; full resolution left 5,230.

The CPU reconstruction matched the stored wedge on 28,466/28,467
samples including the border. At (128,644) the last tap lies 0.000183
texel from a rounding boundary; the adjacent sample explains the
64-code difference. The tent filter matched exactly on the recorded
wedge. A 1 cm plane rejection in a CPU sensitivity test also reduced
Day error from 3.040 to 2.403 over 19,326 registered Le Mans marking
pixels, with the nested lattice and separate reference phase. These
results do not establish how to handle depth discontinuities or thin
casters. See `local/lighting-integration01/loaded02/`:
`dry-pair01/verification.json`, `dry-surface01/{scores.json,sun-ru.png}`
and `dry-wedge01/{diagnosis,sensitivity}.json`.

A fine-quad CPU test found a failure case for a symmetric 1 cm
threshold: moving the sampled caster 5 mm towards the light would
still reject **all 5,640** taps. Differentiating view positions before
projecting directions reduced the largest positive residual from 0.925
to 0.243 mm. A second test also required continuity across opposing
neighbours in both atlas axes and agreement at the receiver centre.
With a 0.5 mm second-difference limit and a 0.25 mm centre limit it
rejected 4,826 sunlit taps, no shaded taps, and none of the synthetic
1/2/5/10 mm ridges, steps or raised sheets. These controls perturb
stored depths at fixed coverage. They do not prove moving thin-caster
behaviour or establish a production tolerance. See
`local/lighting-integration01/loaded02/plane-precision03/verification.json`.

In a separate synthetic test with exact receiver slopes, D32 sampling
and 512/1024/2048/4096 square atlases, the 0.4 mm centre variant rejected
8,505 / 8,472 / 8,464 / 8,428 false occlusions. It preserved every
tested ridge, step, parallel sheet and inclined sheet with a 5 mm
displacement at the tap, plus the 2 m distant occluder. Deliberately
corrupting the gradient in the tap direction suppressed the correction.
This tests analytic geometry, not screen-quad derivatives at real edges.
See `local/lighting-integration03/plane-synthetic01/verification.json`.

**Geometry check.** Projecting the installed triangles into the saved
Jarama near map places all 5,640 blocked taps (195 distinct texels) on
the same colour draw `!aK` (`track1/2!0`), within 0.211 mm of D32.
They have negative signed area in top-down atlas space. Including both
batch families instead gives 5,630 matches on the corresponding surface
batch `!hK` and ten taps on decal batch `!rK` up to 63.83 mm away.
The opposite winding covers none. In the shaded control none of 23,585
taps agrees with the road within 5 mm. This is a CPU fit, not a GPU draw
ID. The [package census](TRACK_LOD.md#11-track-surface-and-land-o)
distinguishes triangles from shader culling and draw admission.
See `local/lighting-integration03/road-caster01/projection.json`.

**GPU check.** Pixel history and the D32 values immediately before and
after each draw confirm event 2323 (back-face culling) as the last depth
writer at four sunlit texels representing 176 taps. All 1,263 indexed
positions in order match `!aK` alone among 360 distinct position sequences.
The same mesh appears at colour event 4860. At four shaded texels (140
taps), the winners are 2425, 2492, 2434 and 2425, all front-face culled.
In each case an earlier road write loses. This locates the sampled
self-shadow in the ordinary colour geometry, without identifying every
caster from a shared buffer handle. Evidence:
`local/lighting-integration01/loaded02/road-caster-pixels02/{verification,join}.json`.

**Experimental GPU replay.** Baseline, identity, zero tolerance and
restore were byte-identical through the wedge, Day, RGB10 and merge on
both saved frames. With the continuity checks and 0.4 mm centre limit,
Jarama sunlit error fell from 5.2332 to 4.2232 and shade stayed at 0.9697
(sRGB merge versus native final). Among the other 21 masks, only roof
paint changed at merge, by 0.0073 on average, with unchanged Day. Outside
all 23 masks, error over 220,639 changed pixels fell from 4.1073 to
2.8984. All 259 32×32 tiles with at least a quarter of their pixels
changed outside the masks improved, but 13 of 961 eligible 16×16 tiles
worsened. The Le Mans frame changed one wedge pixel and nine Day pixels,
none in the 15 measured regions, with identical scene and merge. Its
near lattice has stride one. This does not qualify a tolerance for
gameplay or replace a registered final-frame gate. See
`local/lighting-integration01/loaded02/day-guard01/` (`scores.json`,
`dry-regions.json`, `holdout.json`, `holdout-ru.png`).

**Why not reject all taps within 1 cm?** The unguarded replay gives a
better sunlit number (4.1381) and changes only three shaded Day pixels
(0.9697 → 0.9683 at merge). But it also changes 1,470 Le Mans Day pixels
instead of nine, despite identical pre-Type2 and merge. Outside the 23
Jarama masks, 16 of 986 eligible 16×16 tiles get worse. The mean over
225,396 changed pixels improves from 4.139 to 2.929.

To check the removed shadows, project the track at both the receiver and
its blocked near texels. Keep only independently reconstructed pixels
outside the cascade blend with an unblocked vehicle cascade. The wedge
change gives the number of rejected taps, not their identities. If there
are `k` rejections among `m` geometry matches and `u` other blocked taps,
between `max(0,k-m)` and `min(k,u)` rejections lack that match.

| Replay | Eligible changed pixels | Rejected taps | Without a track match at both ends within 1 mm |
|---|---:|---:|---:|
| 0.4 mm centre guard | 45,911 | 62,286 | 56–129 |
| 1 cm without guard | 47,608 | 64,695 | 198–561 |

In the sunlit rectangle the road section matches at both ends for all
5,032 guarded and 5,640 unguarded rejections. Of the latter, 2,528 cross
a triangle boundary. Testing for identical triangle IDs would miss them.
Outside that rectangle, an unmatched projection is not proof of a real
thin shadow: the geometry test excludes land, props and vehicles.
Prefer checking caster admission before fitting a tolerance. See
`local/lighting-integration01/loaded02/{day-guard01,day-plane02}/`
(`ground-fit.json`, `receiver-witness.json`, `holdout.json`).

The lower bounds are spatially separate from the ambiguous cases.
The guarded test must have rejected 56 unsupported taps at 56 pixels
in rows 340–415; the unguarded test rejected at least 198 at 189 pixels
in rows 312–441. Neither end matches the projected road at these pixels.
In contrast the ambiguous cases start at rows 472 and 469 respectively,
with a road receiver and a mix of possible blockers. The saved texel
addresses and depths are in `local/lighting-integration03/road-residual01/verification.json`.

**Caster omission control.** The `loaded02/road-receivers01` replay
omits only identified ground instances in the near and far depth passes.
Car, signed and receiver depths are identical. Baseline, identity, zero
and restore agree byte for byte. All 5,640 near taps in the sunlit
rectangle unblock; none of 23,585 in shade move. Omitting surfaces alone
has the same result as omitting both groups in Jarama. Infield alone
changes depth but no screen output.

| Jarama, merge against reference final | Baseline | Without ground casters |
|---|---:|---:|
| Sunlit asphalt | 5.2332 | 4.1381 |
| Shaded asphalt | 0.9697 | 0.9681 |
| Full frame | 2.9788 | 2.7350 |
| Changed pixels outside the 23 masks (235,089) | 4.2374 | 2.9784 |

This is not equivalent to a depth tolerance. None of the 56 guarded or
189 unguarded mandatory unmatched pixels change with ground omission.
All 73 / 358 ambiguous pixels change, but only their road-supported
candidate taps move. The replay supports caster selection as the cause
in the sunlit region; it does not justify removing thin occluders.

At Le Mans, all 15 measured supports are unchanged, including the tyres,
rims, brake discs, exhausts and wheel arches. Outside them, combined
omission changes 4,310 pre-Type2 pixels in rows 482–511. On those pixels
MAE against native pre-Type2 falls from 12.383 to 9.714 (3,292 better,
1,003 worse). At merge, on its own 5,417 changed pixels, MAE falls from
11.063 to 9.266. The largest local regression is near the bright barrier.
See `depth-check.json`, `tolerance-check.json`, `le-mans-margins.json`,
`asphalt-ru.png`, `holdout-ru.png` and `le-mans-ru.png` in that replay.

**Answered on 29 December 2026:** the original's ground casts no sun shadow on any installed
track ([SUN_SHADOWS.md](SUN_SHADOWS.md#the-ground-casts-none)). The caution below was right
for the evidence of its time.

Do not generalise this to disabling ground shadows. An installed geometry
screen found front-facing intersections 2–30 m above receivers along the
track-level sun direction in 19/70 layouts for surfaces, 29/70 for
infield and 7/70 for land. These sets overlap. Haruna has examples of
all three; Detroit route 9 has a surface intersection at 8.38 m.
This tests geometry, not visible shading or time-dependent sun angles.
Check those crossings with actual depth winners before selecting a default.
See `local/lighting-integration03/road-occluders01/verification.json`.

**What else the depth tolerances remove.** Twelve separated near-depth
texels from the fully rejected group were checked against actual D32
changes in the Jarama replay. The winners match four ordered object
position sequences, none of the 366 track/land sequences:

| Depth event | Geometry | Guard samples | Symmetric samples |
|---|---|---:|---:|
| 2456 | Pit building B | 4 | 3 |
| 2492 | Grandstand C | 2 | 1 |
| 2535 | Pit building C | 0 | 1 |
| 2417 | Left start-light post | 0 | 1 |

This identifies casters, not the receiving surfaces. For three events
the number of indices already rules out a ground match. Their position
hashes come from the pixel replay, not the size-filtered ground index.
See `loaded02/road-nonroad01/{verification,join}.json`.

**Reversing the directional pass, CPU control.** The 21 surface draws
on the near layer were projected onto the actual stride-two grid over
the measured depth with those draws omitted. The original winding fit
389,672 of 389,674 affected texels within 1 mm. Of 799,848 near-only
screen pixels, 799,780 agree on all three controls (measured, reprojected
and omitted). On these pixels the reversed result cannot be distinguished
from omitting the surface draws. It removes 5,636 of 5,636 tested sun
taps and preserves 23,585 of 23,585 shade taps. The four remaining sun
taps are outside that agreement set.

The pit wall `!PK` is itself `track_surface_simple.fx`. A different
control projects the 49 `!ZK` triangle centres with 2–30 m crossings
under `!PK`. Of these, 30 fall in the recorded atlas, 21 in the
near-only range, 12 inside the camera frustum. For the 21 centres and
256 disc phases, 17,598 of 21,504 taps are blocked by that wall. Omitting
surfaces loses all of them. The calculated reverse faces retain all
17,598, with zero additions. These are geometric receivers; being inside
the frustum does not prove a visible pixel. Check a camera that sees the
receiving strip and single-sided elevated surfaces before changing
winding. Evidence: `loaded02/road-receivers01/{pit-wall,reverse-near,pit-wall-margin}.json`.

**Counterexample to a family-wide winding change.** An independent ray
test reproduced the retained 2–30 m examples from the layout screen
above. It changes the facing test only for the family of the nearest
front-facing blocker. Along the track sun direction, reversing surfaces
loses the blocker with no replacement on 10/19 sampled layout rays.
These ten share one crossing in Detroit: `!eP` is 8.38 m from the
receiver along the light direction. Counting once per track, receiver
point, receiver draw and original blocker gives:

| Family | Distinct sun examples | No blocker after omission | No blocker after reversing |
|---|---:|---:|---:|
| Surface | 6 | 6 | 1 |
| Infield | 13 | 12 | 7 |
| Land | 3 | 2 | 2 |

This is one retained example per layout and family, not a population
estimate. It does not include scenery outside the ground packages or
prove that a camera can see the receiving point. Keeping the Jarama
pit-wall taps is insufficient to qualify winding for all surfaces.
See `local/lighting-integration03/road-occluders01/crossing-sides.json`.

**Rejected caster offset.** An analytic control kept the original facing
and displaced only the surface caster depths. For a projected triangle
gradient `g` (metres per texel), maximum depth excursion over the rotated
tap set is `sqrt(2) * radius_texels * max(length(g * tap))` (componentwise
product). The comparison lattice adds at most half the stride times
`abs(g.x) + abs(g.y)`. Subtract the existing 0.4 m comparison bias and
clamp the extra offset to 0–0.4 m. Omitting the lattice term left
1,723/5,636 sun taps blocked. Including it left four, preserved 23,585
shade and 17,598 pit-wall taps, but required a median extra **251 mm**
on `!aK`. Moving a parallel sheet 5 mm towards the light while keeping
its footprint still removed 5,622/5,636 blocked taps; at 100 mm it
removed 4,586. A filter-footprint bias alone cannot distinguish close
occluders. These are CPU comparisons on the stored near grid. See
`loaded02/road-receivers01/{disc-bias,disc-controls}.json`.

**Following the surface between taps.** On the same near grid, 82,871
blocked taps have an identified Surface winner and a receiver matching
the submitted surface triangles within 1 mm. Only 68,133 are on the
same triangle. For each tap, trace the straight segment in the light's
image plane from the receiver to the texel centre. At each edge cross
only to a unique, oppositely ordered neighbour with identical endpoints
and the same light-facing orientation. This reaches the winning triangle
in 82,453 cases, including 2,025 across draw boundaries. The other 418
stop at a boundary. Connectivity alone includes creases up to 69.31°.

On the sun patch, 3,108/5,636 taps share a triangle but **all 5,636**
have a direct path, crossing up to three edges, none steeper than 0.329°
relative to its neighbour. At an experimental 0.5° per-edge limit both
the direct walk and a connected-component test admit 81,937 taps overall.
At 5° component membership admits 82,404 vs 82,180 on the direct path:
a connection elsewhere need not describe the local path. In the 0.5°
component trial, the receiver and blocker had **different** keys on all
55 sun and 36 vertical crossing examples, including the one-sided Detroit
example. These include repeated layouts. This is a CPU geometry check,
not an available fragment input. The scalar depth alone does not identify
the two triangles. See `loaded02/road-receivers01/{connectivity,direct-path}.json`
and `local/lighting-integration03/road-occluders01/components.json`.

Replaying the **visibility arithmetic** with those paths, keeping the
separate vehicle minimum, raises the sun patch mean from 238.241 to
254.985 out of 255 (same triangle only: 247.476). Before the 3×3 filter
there are zero changes in the shade patch. After filtering, the changed
sample just outside it at (187,529) adds 4, 8 and 4 codes to the three
neighbours in column 186. Rounding half codes down reproduces both entire
saved GPU masks exactly; ties to even miss 2,439 baseline pixels and
2,300 in the omission control. The intermediate images in
`loaded02/road-receivers01/path-mask-ru.png` are CPU predictions, not
rendered asphalt colours. See `path-mask.json`.

**Geometry lookup on retained depths (experiment).** A compute trial
reconstructs the receiver rather than reading a recorded triangle ID.
In the recorded near projection, bin all front-facing `track_surface*`
triangles in the track split by 8×8 shadow texels. Each 48-byte entry
contains a projected anchor, the two barycentric gradients, depth deltas
and up to three neighbours. Only link opposite, two-owner edges with a
normal difference of at most 0.5°. Reject an ambiguous receiver. Follow
the segment to the sampled texel through at most three such edges. Only
restore light when **both** depths agree with that path within 0.5 mm,
accounting for the recorded near bias. This is a geometric consistency
test; two surfaces with indistinguishable depth remain a risk.

The AABB index used 2,429,852 bytes for the held Jarama footprint.
Rejecting cells strictly outside an edge half-space reduced this to
665,204 bytes (2,370 faces; 72,308 references). Both GPU runs agreed on
every category count. On the 249,021 blocked taps from the agreed
near-only pixels, the compact index restored 81,925 of the 81,937
smooth-path cases and zero others. Eleven misses need a fourth edge.
At screen (118,678) the minimum barycentric weight went from +2.34e−7
to −5.94e−7 in packed float32. Leave the uncertain edge shaded.

| Blocked set | Taps | Restored, 0.5 mm | Restored, 1 mm |
|---|---:|---:|---:|
| Sun | 5,636 | 5,635 | 5,635 |
| Shade | 23,585 | 0 | 0 |
| Pit wall, analytic receivers on saved grid | 17,598 | 0 | 0 |
| Sun depths displaced 1 mm | 5,636 | 0 | 5,629 |
| Displaced 5 or 100 mm, each | 5,636 | 0 | 0 |

Reject the wider tolerance. A zero tolerance restored nothing; stopping
at the first triangle restored only 3,107 sun taps. The index size
excludes diagnostic inputs, the result buffer and setup costs. The
projection and light are frozen, with no runtime upload or frame-time
claim. Local evidence: `local/lighting-integration03/road-tile01/replay01/counts.json`
and `road-tile02/replay01/{counts,comparison,precision}.json`.

The second compute pass starts from the saved full camera D32, the
three shadow layers, signed vehicle pairs and projection parameters.
No sample addresses or oracle labels enter the table. The omission
layer is read only for a separate comparison. With the near-only
projection, both control endpoints agree with the recorded wedge at
799,840/799,848 pixels (eight baseline differences; five omission
differences). Within the compute pass, no result is darker than the
baseline or lighter than omission. The GPU removed 81,959 blocked taps
before the car minimum. The CPU tent on the resulting near pixels and
the recorded wedge elsewhere yields sun 238.241 → 254.997/255.
Only nine sun pixels differ from total omission. Leaving all eight
disputed pixels unchanged gives the same sun and shade readings.
`road-tile02/frame01/{inputs,scores}.json` and `tile-ru.png` document
this mask experiment, not a new colour render.

**Limits of the near projection.** A second layout used all ground
families in the Le Mans track split and land, with a stride-one near
grid rather than Jarama's stride two. Reprojecting the packed triangles
at integer texel centres matched 3,566,133 of 3,566,142 displaced depths
within 0.5 mm; shifting both axes by +0.5 matched none. On Jarama,
389,670 of 389,674 displaced depths agree. A separate 9,555 predictions
on unchanged texels come from three draws absent from that cascade.
Restricting the *diagnostic comparison* to the 21 actual draws removed
all 9,555. Do not equate spatial overlap with submission.

On Le Mans the two control endpoints agree at 775,097/775,107 near-only
pixels. The lookup cleared **no taps**. Neither did ground omission in
that range. The 90 tent differences (18 inside the held masks) in the
unfiltered result come from control reconstruction. All 1,270 actual
wedge differences from ground omission are farther away: 296 in the
60.8–76 m blend and 974 in the far-only range. Nearest: 60.982 m.
See `road-tile02/{grid,membership}.json`, `road-tile03/grid.json` and
`road-tile03/frame01/{scores,ranges}.json` under the same evidence root.

**A second blocker can survive the road.** A separate experiment uses
an immutable XZ grid, computed before choosing a camera or a light.
The query evaluates the triangle in 3D along the light direction and
checks the actual depth at each end, including the near raster phase
and far half-texel centre. At (451,462), (300,469) and (306,469) in the
Jarama frame, simply removing the matching road tap brightened the
wedge even though **all four** taps still failed the depth test in a
real replay omitting ground geometry. The next far winners still block
by 24.6, 184.3 and 224.0 mm respectively. Two receivers are in the
blend. A continuous road and an exact depth match alone do not prove
the receiver should be lit. See `road-world02/conflicts.json`.

The measured UNORM store (`(floor(saturate(x) * 4096) * 255 + 2047) >> 12`)
reduces the baseline disagreement to 10 and 11 pixels out of 1,310,720
on Jarama and Le Mans respectively. Keep the recorded value at disputed
pixels before the tent filter. With that conversion alone the same three
Jarama leaks remain. Requiring the independent depth with ground omitted
to pass the same comparison restores **all three**, without changing any
Le Mans wedge pixels relative to the single-depth experiment.

| Retained frame, both world cascades and blend | Wedge changes | Day changes | Control regions |
|---|---:|---:|---|
| Jarama | 49,192 | 227,317 | Sun mean 238.241 → 255; shade 1.022 → 1.024 (three edge pixels) |
| Le Mans | 1,159 | 5,405 | No changes inside the 15 supports |

Neither result darkens the agreed baseline or exceeds the no-ground
control. The second depth comes from an independent replay, not an
attachment supplied by the live renderer. This verifies a visibility
decision on recorded inputs; it does not establish a cheap live pass,
the final road colour or temporal stability. See the two `secondary01`
comparisons and `secondary-ru.png` under `local/lighting-integration03/road-world02/`.

#### Vehicle inputs to the planar pass

The four detailed car draws (`93809925`, `93809955`, `93809985` and
`93810015`) sample the near vehicle cube and the preceding frame's full
size Day mask. The cube is produced earlier in the current frame. The
Day input is a distinct 1280×1024 texture, sampled at the reflected
clip coordinates with the program's +0.9 offset using the **320×256
reflected viewport** inverse dimensions. Its red lane controls sun
visibility, and GBA contributes projected RGB. The current frame's Day
writer binds that target later (`93814542`). **Both frames are clear-only
on this track**: [the full-size mask holds red one and zero GBA](SUN_SHADOWS.md#track-switch-and-clear-only-visibility).
The G428 draws prove binding order but cannot test history motion or
sampling phase on a varying mask. The remaining fifteen
car draws use three separate finishes without either feedback input.
An independent oracle over four vehicle programs, 2,048 inputs each,
checks the per-finish RGB/alpha arithmetic, including the detailed
program's normal basis, cube direction and alpha divide, and shadow
lookup coordinates. It does not measure rendered fragments or history
publication in the port.

The private WGSL finish trials also ran as Vulkan compute on an RTX 4070.
For each of four variants the 2,048 samples span 408 clear, 1,029 partially
fogged and 611 fully fog-weighted distances. Compare **after** mixing fog
and clamping, before any render-target quantization. Maximum component
error was below 0.000001. Without the ghost multiplier the maximum alpha
error was 0.239856. A separate 1280×1024 RGBA8 texture with varying values
gave maximum sampling error 0.000090 after subtracting the viewport
origin and half-pixel centre, versus 0.909 without centre correction.

The initial analytic visibility never went below the 0.15 floor. The
second trial sampled the variable texture inside the detailed finish at
viewport origin (37,29), with 137 inputs below the floor. Zeroing the
floor changed 107 samples, raising it to 0.65 changed 1,093, and removing
projected RGB changed 1,793. Maximum output error was below 0.000030.
Using a different floor field, permuting projected channels and ignoring
the viewport origin gave maximum errors 0.308, 0.383 and 0.933. This
checks the arithmetic with synthetic inputs, not the live cube, the
graphics pipeline, or allocation and lifetime of the preceding mask.
See `local/lighting-integration03/finish-controls02/fog-corrected.json`
and `finish-margins01/verification.json`.

The separate `planar-day04` host used the checkout's release dependencies
to test when a reflected view could reuse an earlier Day mask. All three
tests passed. A valid sample needs the producer's completion stamp from
the preceding frame, even across a wrapping frame counter. Changing the
viewer, reflected view, light, epoch, either target, extent or texture
view rejects the previous sample. The camera-cut and replay tests include
repeated ticks, backward motion and advances beyond eight ticks. This
only tests the decision on supplied samples. In particular it does not
establish that a small forward seek can be distinguished from playback,
that the shown reverse camera matches the selected camera, or that render
order, binding cleanup and a changing GPU mask work together. Evidence:
`local/lighting-integration03/planar-day04/{pins,verification}.json`.

The follow-up `planar-day05` adds the displayed camera, replay generation
and flash camera to the continuity check. Four host tests passed, including
short lap jumps and same-tick steps using the replay player. Separately,
`finish-draw01` exercises 2,048 synthetic fragments per draw on Vulkan.
The six intended variants stay within one RGBA8 code over fallback → A →
B → A. The wrong viewport origin misses by up to 105 codes. The masked
variant discards 670 samples. Disabling per-wheel emission changes
0/0/1,456/1,440/1,440 samples by display group across the four frames.
These checks use synthetic mesh tags and cube faces, not a reflected
vehicle in the game. Both runs have `verification.json` under
`local/lighting-integration03/`.

The `planar-day-gpu01` host then used real render-world entities, camera
sorting and a sampled texture at binding 39. The earlier reader sampled
the preceding contents before the producer overwrote the same allocation.
Across 42 frames, 19 read the previous stamp, 22 saw the white fallback
and one had no reader. The cases include resizing from 960×540 to
1279×769, skipped producers and removal of the loan. The completion
signals were synthetic and the reader used a dedicated compute binding.
This does not establish an in-game `MeshViewBindGroup` read.
See `local/lighting-integration03/planar-day-gpu01/verification.json`.

Both `track_reflection_*` scales and both blur lengths are present in
twenty purchased lighting files. Nineteen carry the common defaults;
the authored Shibuya values are **35.838**, **0.081**, **1.908** and
**2.428**. Presence of those fields does not select the pass. The
route's applicable material techniques and reflection option select it.
The installed `system/hardware_settings_options.xml` spells the category
`track_relections`; its on/off options write `track_reflections enabled`.
Presets through Low set it off, while Medium, High and Ultra set it on.
The shipped `system/hardware_settings_config.xml` enables it. This switch
is independent of the vehicle cube's `reflections faces` setting.

### Separating asphalt colour from the reflection

In the matched 52° Shibuya control, both measured asphalt regions are
already nearly three times the source brightness in the RGB10 scene
before Type2. The authored reflective base uses the source texture codes,
A/G normal, macro AO, single-weight first skid, and range fog. With a
black planar map and unchanged exposure settings, its final asphalt MAEs
fall from 58.01/64.14 to 18.06/12.52 RGB8. The base is dimmer than the
original with its reflections present. With the facade and marking changes
enabled in the same control, the asphalt MAEs are 13.05/6.01, the facade
MAE is 5.56, and the marking MAE is 10.51; the existing 59-mask acceptance
result remains 56/59 with the same three residuals. The black map isolates
the base material.

The separate real-store replay holds Day byte-identical across the two
asphalt-only arms. Before Type2, left/right asphalt MAE falls from
**29.029/32.825** to **5.293/2.756 RGB8**; the corrected medians are
**14.634/17.774** versus **17.634/19.774** in GRID. The facade has the
same pre-Type2 MAE (**15.982**) in both arms. After the merge its MAE
rises from **19.365** to **26.700**, even though its material was unchanged.
That isolates the exposure interaction. The marking rectangle also moves
under the asphalt-only control, so it cannot establish that the marking
shader received any reflective light.

### Matched live-map control

The scenery-only producer in the registered Shibuya view fills a live
320×256 target. Its filtered store has **0.942 RGB8** MAE from the saved
GRID map; the black control has **1.721**. The four GPU filter passes
agree with the CPU sampler equation at **0.052 RGB8 MAE** in the frame used
for the material comparison. Both arms have byte-identical Day and their
replayed final stores reproduce their respective screenshots exactly.

| Region | Before Type2, black → live MAE (RGB8 equivalent) |
|---|---:|
| Left asphalt | 5.241 → 4.958 |
| Right asphalt | 2.721 → 2.116 |
| Marking rectangle | 4.128 → 1.714 |
| Facade | 4.367 → 4.367 |

RenderDoc confirms that both materials actually sample the same filtered
image. It finds **195 asphalt draw events**, including intermediate
colour/ownership passes, and **19 marking draw events** into the RGB10
scene. The WGSL asphalt and marking texture bindings are **114/108**;
the captured Vulkan descriptors are **26/21**, identified by
`saved_reflection` and `planar_map` and joined by texture resource ID.

A second release selects the coarsest scenery LOD independently of the
main camera and holds the raw and filtered map byte-identical across its
both-live, asphalt-only and marking-only arms. The same-frame Vulkan
bindings are **195/19**, **195/0**, and **0/19** asphalt/marking draw
events respectively. Before Type2, the isolated asphalt control affects
**35,094** pixels across the two asphalt regions; the isolated marking
control raises **1,626** pixels in its rectangle, or **1,640** with asphalt
also enabled. The marking-only rectangle changes from **4.128 to 4.115**
RGB8-equivalent MAE, a small contribution compared with the combined
**4.128 to 3.470**. All five arms have identical Day and exact screenshot
transfers. The coarsest-LOD map's MAE from GRID is **1.028 RGB8**, versus
**0.942** for the earlier main-camera-LOD candidate; verified LOD admission
does not yet compensate for missing scene writers.

The stationary game screen-AO control holds Day and both live planar
stores byte-identical across its neutral and pristine arms. RenderDoc
verifies that **195 asphalt** and **19 marking** draws in each arm bind
the mask written in that frame. The neutral mask is white; the pristine
mask darkens **45,918** texels, all within the registered volume's
projected footprint, which extends below the frame. Before Type2,
**62,824** pixels within the bilinear mask footprint darken and none
brighten. An independent neutral repeat leaves those pixels identical
to the first neutral capture and reproduces the same local attenuation
against pristine. The upper-city region changes on the neutral repeat as
well as on the panel pair. This validates local attenuation and both
bindings; it does not isolate a separate marking contribution or match
the native per-wheel fade and atlas orientation.

To isolate the shadow from frame variation, replace only the mask
fragment output with white on that same pristine draw stream. Identity
and restore reproduce the captured RGB10 and mask. Both white runs are
identical; all five runs preserve Day and the filtered map. **62,824**
of **185,299** pixels in bilinear support darken by up to 247 RGB10
codes, none brighten, and **zero** change outside. Comparing the
replayed white mask with the independently captured white mask reproduces
all **4,400** outside differences exactly, confined to x=404–813,
y=0–425, with no change inside support. This excludes the shadow as
their cause on this capture; it does not identify the origin of the
upper-city variation.

To check the overlap, require an increase from the planar receiver in
both knockouts (alone against black and both against the other receiver)
with no channel falling. Exclude the upper city, which also changes on
the neutral repeat. The two experiments share the camera, vehicle pose,
Day and both planar maps. Of **270,132** such asphalt pixels, **27,937**
lie in bilinear mask support and **27,451** darken. Of **6,127** such
marking pixels, **zero** lie in support. The stripe rectangle has **1,500**
pixels passing both reflection tests and no shadow coverage. This tests
reflection-positive pixels, not every fragment of the marking material.
The registered pose cannot establish marking attenuation from that stripe.

The first SMAA drive-window test presented 204 frames and wrote both
240×135 maps, but ended before startup warm-up removed its black cover
and released drive tick zero. Both same-binary arms subsequently passed
ordinary SMAA presentation beyond warm-up: three nonblack 960×540
swapchain images at 30, 42 and 54 seconds and **2,090/1,546** Presents
for black/live. The car remained stationary in those captures. Startup
timings varied between runs and were not measured under matched cache and
system load. The executable also preserves the **56/59** F1164 compatibility
score and the exact three exceptions on the separate daytime fixtures.

A separate scripted drive in the window completed **902 Presents** with
SMAA and live-vector Type2. The car reached **482.2 m** displacement from
the start; the planar writer selection reported **490 distinct reflected
eye positions**. All three 960×540 swapchain captures remained visible.
This exercises the moving camera and live map together. It does not
compare their dynamic plane or scene coverage to GRID. Vehicle and ENS
writers, the dynamic screen AO fade, and moving-camera parity remain open.

The same hashed planar sources also pass the ordinary stationary Windows
Vulkan run with native DLAA at **960×540 internal and output resolution**.
Both AA modes retain Type2 and the live quarter-resolution map, with
**3,226/3,928** SMAA/DLAA Presents and three nonblack native-sized
swapchain images in each mode.

An independent same-executable control feeds the archived GRID map to
asphalt only. Before Type2, the left/right asphalt MAEs fall from
**5.241/2.721** to **2.819/1.523 RGB8 equivalent**, compared with
**4.958/2.116** using the scenery-only live map. The two binaries'
black-map arms have identical Day and asphalt, marking, facade and
car-region RGB10 words; 3,971 upper-city words differ. In the final frame
of the saved-map pair, the asphalt MAEs fall from **13.049/6.011** to
**2.499/1.240 RGB8**. With the marking receiver unchanged, its rectangle
moves from **4.128 to 1.121** before Type2 and from **10.509 to 2.177**
in the final frame. This directly quantifies the ambiguity of the
area-based marking measurement at both stages.

### Isolated marking response and controlled AO overlap

In the 204×67 stripe rectangle, **1,500** pixels gained reflection in
both marking knockouts (with and without asphalt reflection). On that
subset the pre-Type2 RGB8-equivalent MAE to the registered reference
was **3.967** with a black map, **3.679** for live asphalt alone,
**3.628** with both receivers, and **3.477** with the saved map.
On the other **12,168** pixels replacing the live map with the saved one
reduced MAE from **3.450 to 0.823**. A substantial part of the mixed
rectangle's residual is therefore sensitive to the map producer. The
positive subset is not a segmentation of all painted pixels.

Across the frame below the unstable upper city, none of the **6,127**
repeat-positive marking samples overlapped the registered AO volume.
In an isolated RenderDoc replay, translating only that volume by
`(+2.78909, −0.00848, −8.47527) m` gave a positive control on the stripe.
Enabling only the marking AO factor on top of asphalt AO darkened
**1,855** pixels before Type2 (**1,845** in the rectangle), brightened
none and changed none outside bilinear support. Maximum loss was **260**
RGB10 codes. At the registered volume location the same toggle changed
zero pixels. The displacement is a diagnostic only.

All eight replays held Day and the filtered map byte-identical.
Unmodified, control shader and restored capture had identical RGB10 and
mask hashes. Correcting U changed **11,861** mask texels and **28,459**
pre-Type2 pixels. Nonwhite asymmetric rows changed **51,512** pre-Type2
pixels, with no darkening relative to signed U with neutral fade. The
four computed masks differ from their independent CPU predictions by at
most one UNORM8 code. These are shader replacements on an earlier draw
stream, not a capture of the integrated build or a damaged native car.

### Shared renderer integration

Enhanced forward rendering with track grading creates a single reflected
camera and filter chain on demand for the authored reflective families.
Road and decal preparation can each request it. A route without these
families does not allocate the reflected view or half-resolution mask.
The ordinary view supplies the vertical FOV and viewport; only a validated
reference fixture may override the road plane. Live and replay cameras
select contact height or the vertical track query. A Static director
shot caches its first lower sight-ray hit. The reflective road retains
its encoded maps at zero daylight weight. A timeline updates the common
writer light buffer instead of preparing each material again.

The scene producer currently covers eligible rigid scenery. Complete
entity and vehicle submissions, matching moving frames and the effect of
the new sampler selection still require integrated comparisons.

Headless runs skip the two GPU passes. The reflected camera follows the
viewer after scripted camera overrides and uses the main-pass extent
when it differs from the window. Roads and markings account for sampled
textures and samplers separately. On a constrained device the decal
extension can stop at its original Fresnel binding; its dry shader then
has neither the planar texture nor the screen mask.

Size changes keep image handles but replace the underlying GPU views.
After both producers resize and before asset events, `wet_targets`
marks materials that sample a changed image for re-preparation. A road
or marking sampling both images needs only one refresh. The raw target
is read by a newly built filter bind group each frame. See F742 for the
same stale-view failure mode in a different pass.

### Contact shadows before upscaling

The vehicle contact image is storage, not a measure of the current
render resolution. Bevy can set `MainPassResolutionOverride` in the
render world after the main world has sized the image. Requiring an
exact texture-size match left a white mask under DLSS ([F1569](../log/F1569.md)).

`screen_ao_pass` clears the allocation to white and draws in its upper
left corner at half the **current main-pass** width and height, rounded
down independently, at least one texel. At 1707×960 inside 2560×1440
this means 853×480 valid texels inside 1280×720. Reconstruction, jitter
and depth addressing use the internal scene size and its depth origin.
If the active rectangle does not fit, or depth or the inputs are
unavailable, the clear stands.

Road and marking fragments use `road_contact_uv` before reconstruction
of the output image. They subtract the main-pass viewport origin, map
the native integer pixel centre into the active rectangle, and add half
a mask texel. The upper clamp stops linear filtering at the last valid
texel centre. At native size the active rectangle fills the texture.
This mask is independent of the track's directional shadow setting.

**Window regression check.** With the desktop `dlaa` feature, Vulkan
and the runtime installed, run `--drive --settings settings/race-shibuya.ini
--car bmw --opponent-cars bmw --graphics enhanced --resolution 2560x1440
--aa dlss-quality --drive-ticks 900 --throttle 1 --steering -0.075
--handbrake 635 --input device=keyboard --grade track --motion-shutter 0.05`.
Use separate data directories. Set `GRID_SERIES_SEED=3875819323`,
`GRID_FREE_LOOK=-0.50,0.12`, `GRID_TICK_INTERPOLATION=0`,
`GRID_MAX_TICKS_PER_FRAME=1`, `GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP=1` and
`GRID_WINDOW_SHOT_TICKS=60,231,324,531`. Compare the grid and moving cars
with `GRID_SOURCE_ROAD_DYNAMIC_AO=off` and with native DLAA. Inspect
`planar-ao.rgba`: the red channel must darken beneath visible cars,
with white padding beyond the active rectangle. Check the final window
too: a non-white mask alone does not establish correct sampling. Repeat
at the other scale factors. Restore normal interpolation and frame timing,
then resize a live window from 1440×810 to 1600×900 and back with
`GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP=resizes`.

### Shibuya lighting versus late screen writes

The G428 reference named `original-0093824831.png` is the Type2 **merge**.
It matches an independent replay at that call exactly. Present 93826116
differs at 162,018 pixels, including 31,746 of the 110,642 held-out asphalt
sites, 40,399 of 63,438 facade sites, and zero of 4,732 coloured marking
sites. The speedometer is visible in the road crop. Endpoint equality does
not identify a draw or exclude an intervening write.

Compare the unoverlaid port at merge for lighting. Retain the final image
separately, and report a control on equal reference endpoints. RGB MAE in
display codes for the same Supra LOD1 frame:

| Held-out road | Pre-Type2 | Merge | Final vs Present, all | Final, equal endpoints |
|---|---:|---:|---:|---:|
| Single marking sample, old reflection mips | 1.5651 | 1.4004 | 10.6603 | 1.2225 |
| Paired markings and reflection mip prefix | 1.5565 | 1.3762 | 10.6225 | 1.1968 |
| Also shift single-sample road material UV (GPU replay) | 0.3827 | 0.9367 | 10.3660 | 0.8213 |

The port's display conversion differs from its converted FP16 merge by
at most 0.081 code on each of six variants. Comparing port final against
native merge remains a useful lighting comparison, but is not a measurement
of agreement between the two displayed frames.

### Vehicle contact and reflections on sampler-limited devices (G510)

Shibuya is a useful control. Its track settings disable **directional**
shadow maps. Its vehicle lights can be on with `mode=None`, independently
of the night projector. Neither setting disables the vehicle contact mask.
The missing footprint under the car in the BMW cockpit view had a separate
cause.

On M4 the layout check counted six fragment samplers for StandardMaterial,
reserved six for the view and allowed sixteen in total. With four surface
samplers the planar texture and the screen mask lost their bindings. The
older volume fallback skips reflective asphalt. The same limit disabled
both wet inputs on painted markings. Even sharing a single sampler between
the road targets would still require seventeen.

Keep the regular filter and bindless layout when they fit. Otherwise check
each texture separately and reproduce level-zero bilinear clamp with four
texture loads where the sampler would overflow. The marking layout can keep
its planar sampler. Preserve the active-rectangle transform, including the
odd internal height. Keep the prior fallback if texture slots themselves
are unavailable.

Reproduce with the [G510 settings](GRAPHICS_ARCHITECTURE.md#le-mans-lighting-walking-spectators-and-the-metal-display-clock-g510),
Shibuya, 1,850 ticks, one tick per frame, `GRID_TICK_INTERPOLATION=0`,
`GRID_MAX_TICKS_PER_FRAME=1`, `GRID_WINDOW_TICKS_PER_FRAME=1`,
`GRID_WINDOW_SHOT_TICKS=502,1268,1380,1510,1570,1618,1670`. Use a new
data directory for each run. Tick 1510 is the cockpit at 00:19.15.
The compared runs agreed at all 1,555 logged player poses. One
`GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP=1` readback had 47,177 nonwhite
texels and minimum 60 in the 756×472 contact mask.

Mean RGB8 in half-open output rectangles at tick 1510, origin top left.
Under the centre opponent use x 1600–1698, y 731–741. For nearby asphalt
use the same x and y 772–782. Under the car on the left use x 240–335,
y 850–867.

| Configuration | Centre | Nearby | Left |
|---|---:|---:|---:|
| Previous layout | 56.47 | 67.11 | 37.55 |
| Corrected layout | 21.02 | 96.70 | 4.92 |
| Corrected, `GRID_DIAGNOSTIC_SOURCE_SCREEN_AO=neutral` | 88.19 | 96.41 | 59.13 |
| Corrected, `GRID_DIAGNOSTIC_SOURCE_SCREEN_AO=asphalt` | 20.96 | 96.56 | 4.90 |
| Corrected, `GRID_DIAGNOSTIC_SOURCE_SCREEN_AO=marking` | 88.11 | 96.42 | 59.15 |
| Corrected, `GRID_DIAGNOSTIC_ROAD_PLANAR=off` | 13.82 | 68.18 | 0.57 |

On the line under the player at tick 502, x 1810–1830 and y 1630–1640,
the mean was 49.58 with both receivers, 100.91 with asphalt alone,
51.58 with markings alone and 102.85 with neither. Off the line at
x 1630–1650 in the same rows the means were 29.59, 29.57, 42.18 and
42.18 in the same order.

The adjacent road brightened because it receives reflections again.
Neutralizing the contact term alone changes that control by less than
one code. These checks cover sampled frames on Metal. They do not prove
original-game parity, all lighting conditions or other backends.
