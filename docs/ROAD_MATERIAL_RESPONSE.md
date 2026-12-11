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
These are observed selected levels, not fixed player/opponent rules.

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
the visual target. The port still uses its existing lighting approximation
without a dynamic `ReflectionMap`.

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
`ReflectionMap`, not ported; the port keeps Bevy's specular on it as the stand-in (59 of
Shibuya's 103 road materials).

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
