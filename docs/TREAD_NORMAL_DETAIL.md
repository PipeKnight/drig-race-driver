# Selective source tread normal mapping

16 October 2026 (Europe/Kiev), graphics source5b50cafc18fa. `--normal-detail tread|off`, enabled for enhanced closest-LOD tyres only. Body damage/scratch normals remain unbound.

The source shader/mask audit establishes that LOD0 tread's720vertex occurrences enable normal detail. Saved normal/tangent/binormal and ARGB mask data are now available. The renderer only accepts the exact fully-enabled tread mask, finite vectors and sufficient frame alignment. It orthogonalizes the source tangent against the normal and derives handedness from the saved binormal. This is an authored approximation: original basis skew is not exactly representable by Bevy tangent+sign. Left/right mirrored signs are retained.

Tyre circular refinement now carries tangent data for every new vertex, re-orthogonalizes interpolated tangents against interpolated normals and refuses triangles crossing a tangent-sign seam. It preserves separate source UV seams. Synthetic/source geometry checks verify source vertices, dimensions, transforms, finite unit tangents, normal orthogonality and sign, including all16tyre draws in both LODs. A strengthened test initially assumed LOD1 supplied the same valid frames and failed. The implementation now explicitly limits normal-detail conversion to verifiedLOD0; LOD1 keeps a tested no-normal-map fallback, while retaining smooth silhouette geometry.

`lac_tread_tm_nm.tga` is loaded separately as linear BC1 (`Bc1RgbaUnorm`, `srgb=false`), not through its unused albedo-sRGB handle. Only `Tyre Tread` materials receive this normal texture, and only when all selected tread parts have verified frame data. No source color mask is attached to Bevy's albedo-modulating vertex-color attribute. No arbitrary filenames are interpreted as roughness or body damage.

## GPU and driving checks

Source5b50cafc18fa/exeSHA367a70b1b9e4cb8a986bd9eaa782769f0dcb82526f4f92e9a1448c9aabb4f59d. `tread-normal-off01`/`tread-normal-on01` matched native3840×2160, camera(2.0,0.32,2.0)/target(0.74,0.304,1.36). Both inspected; linear normal binding logged, eight tyre refinements/no skips/errors. Tread effect is subtle at this mostly sidewall view, so it is not a major visual-quality claim. Pixel difference has nonzero full-frame bounds/mean0.06467/max63; temporal image differences are not isolated, and this is not a quality score or proof that only tread pixels changed.

`tread-normal-drive01`: enhanced/source-sky IBL,240ticks/throttle0.25, normal-map and filtering readiness logged, normal exit; complete final motion and handling match the source-tyre control excluding wallclock. `tread-normal-lod1-fallback01`: normal exit, no active-normal binding, valid image. Geometry2tests and release all-target appClippy pass. Existing65format tests pass from G011; no physics code changed.

## Material issue found while inspecting

The new low close-up reveals excessive livery washout with authored layered materials, both with normal-detail off and on. Matched Donington source/procedural IBL and legacy-material controls show that source IBL reduces the washout but the initial lacquer response remains excessive; legacy paint preserves livery much better. This is an art/material limitation, not attributed to the normal texture. Private `grazing-source-layered01`, `grazing-procedural-layered01`, `grazing-source-legacy01` retain the controls. Clearcoat strength/roughness are being tuned before the next final playable manifest update.

Normal mip completeness, finer tyre texture resolution, original mask updates, source-binormal exact representation and body/detail materials remain open. Upscaling workflow/tool provenance: [TEXTURE_UPSCALING.md](TEXTURE_UPSCALING.md).

Follow-up: [clearcoat prepass repair](CLEARCOAT_PREPASS.md) resolves the low-angle washout with a matched stock/fixed GPU comparison. Latest source483941155483 retains tread normals and passes the same240tick motion/handling comparison. The problem was missing geometric coat-normal initialization in the active prepass path, so strength-only art tuning was insufficient. Private release manifest `validation-clearcoat01.json` records the final executable and images.

### Original wheel shading versus the ordinary port

The owner reported pale Lacetti tyres, rims and the outer and inner
exhaust surfaces in a Le Mans chase view at 263 km/h. A census
of the installed high/low model packages (44 each) finds two separate
rubber materials, `Tyre Wall` and `Tyre Tread`, in `car.fx`. The low Supra
package omits the separate tread instance. `Wheel` uses
`carpaint_metallic.fx`, and `Discs` uses `car_light_pod.fx`; neither is rubber.

#### Tyres: sidewall and tread

The native Supra's actual main-colour draws on Jarama, Le Mans and
Istanbul bind different selected programs: sidewall
`fp_dustSpecmapOcclusion`, tread `fp_dustSpecmapOcclusionReflectiveNormal`,
rim `fp_paintDustSpecmapOcclusionReflective`. Their captured bytecode
matches the installed shaderpack byte for byte. The sidewall reads
`TShadowMask` at S2 and tread at S4. Both apply its visibility to
directional lighting and add its other light channels. Both also
multiply the lit diffuse by `1 + scale × (packed_green − 1)`, with
measured scale 0.51 for the sidewall and 0.49 for the tread in all
three captured Supra views. Tread separately consumes the authored
normal map and environment lobe; sidewall has no environment sampler.

The ordinary port binds the model's colour maps and uses stock Bevy
PBR for `Tyre Wall` and `Tyre Tread`. The optional tread normal binding
does not pass the packed green term to that shader. The port can
receive directional shadows, but the verified original's screen-mask
lighting and rubber-specific multiplier are absent. The metallic
finish adapter admits the rim by shader family; that adapter does not
admit `car.fx` rubber. Darkening the shared `wheel_tm` atlas would also
alter the rims, and changing exposure would also alter the scene.

The registered LOD1 Supra renders report four tread parts with a valid
normal texture and four missing tangents, so the optional normal map
is inactive in those views. The same delivery EXE reports the Lacetti
normal map active in its ordinary Jarama drive. Thus normal-map
admission varies by model and LOD; a missing map cannot by itself
explain a report about every car, and supplying it does not restore
the occlusion and light terms.

The installed executable's texture-binding table at `0x00D14E20`
maps the tread's diffuse, normal and packed inputs to `_tread_tm`,
`_tread_tm_nm` and `_tread_tm_m1`. Its `TDustMap` rows for `Wheel`
and `Tyre Wall` both map to `_wheel_tm_m1`. Lacetti and Supra high
general banks supply these maps. Independently decoded mip-zero tread
green values are 16–24/255, giving a lit-diffuse multiplier of
0.541–0.556 at the measured coefficient **for samples in that range**.
That is the size of one missing shader term; final brightness also
depends on the sampled mip, the other lighting terms and postprocess.
The wheel atlas spans rim and sidewall UV islands, so a global median
over it is not a measurement of rubber.

#### Rims and brake discs

The original binds the same S0 diffuse and the same packed texture for
`Wheel` and `Tyre Wall` in all three retained frames. The packed texture
is at S2 in `Wheel` and S1 in `Tyre Wall`; S1 in `Wheel` is the cubemap.
The rim shader uses its packed texture's green for diffuse attenuation
and alpha for reflection weight, with vertex controls and a screen
shadow/light input at S3. In `scene_setup.rs`, metallic `Response.mask`
comes from the per-car body `main_m1` staging, including `Wheel`; the
wheel colour comes from `wheel_tm`. The rim therefore uses the wrong
packed atlas before Type2 even though it already has a source finish.
The mismatch can change both contrast and reflections; its sign and
magnitude in the owner's view depend on the sampled UVs and lighting.

The Jarama `Discs` draw (61295003, `x1_RDS336`, 48 vertices / 40
triangles) has its own program `fp_dustSpecmapOcclusionReflectiveNormalEmisive`.
It samples a normal map at S1, the packed map at S3 and the screen
shadow/light mask at S6. The general binding table at `0x00D14C28`
names `_lights`, `_lights_nm`, `_lights_m1` and `_lights_on` for the
disc's diffuse, normal, packed and emissive slots. The program also
reads the reflection, emissive and crack
slots of the shared lamp-family program; the existence of those slots
does not identify the brightness contribution on a disc. The port
maps `Discs` to `lights` and uses a metallic Bevy material (layered:
metallic 0.95 / roughness 0.48), without the dedicated source disc
normal/occlusion lighting. The captured draw proves a different
material path; no retained material mask establishes a bright brake
disc in the owner's screenshot.

#### Diffuse addressing in the wheel and brake programs

The Jarama replay reports linear minification, magnification and mip
filtering, anisotropy 1, sRGB off and repeat addressing in both axes for
S0 of the rim, sidewall, tread and brake disc. The first compiled wheel
candidate converts S0 to encoded UNORM correctly but applies the existing
paint clamp/4× sampler. This can change the input colour even before
lighting: among the installed LOD1 triangles, 148/200 Lacetti tread
triangles, 200/200 Supra tread triangles and 24/3,776 BMW rim triangles
have saved UVs outside `[0,1]`. Eight of 28 Lacetti LOD2 brake-disc
triangles do as well. These are geometry counts, not counts of visible
pixels in a frame.

For four installed diffuse atlases, a mip-zero bilinear hold at the atlas
boundary differs under repeat and clamp. The largest differences in one
8-bit channel are 8 for Lacetti tread, 13 for Supra tread, 33 for the BMW
wheel and 111.5 for the Lacetti low-detail lights atlas. The same
address-only hold at the selected mesh triangle centroids shows no
change. The boundary test establishes where addressed texels can differ;
it does not measure a naturally visible seam, mip selection or the
brightness correction.

The sampler follow-up separates the wheel/lights diffuse interpretation
from the paint interpretation in the shared encoded-image cache. A
material that consumes the same diffuse image with a different sampler
gets a separate encoded view of the same colour data. This preserves
authored mips and keeps the sRGB conversion after lighting. The isolated
sampler build retains the original **56/59** passing masks. Its Lacetti
and Supra close-ups confirm the new trilinear repeat/1× runtime binding
and a separate clamp/4× body diffuse control. Average RGB8 changes on
the projected rim interiors are 0.499 (Lacetti) and 0.341 (Supra); tread,
sidewall and disc changes are smaller. Neither close-up has a changed
pixel in the sampled exhaust, arch or control road regions. The
separate low-detail diffuse-bank correction remains open.

The Jarama render-device state gives a different contract for the two
body-atlas programs in the exhaust investigation: the `Matt` and `Shiny
Metal` diffuse maps use clamp and anisotropy 4×. Their normal, scratch
and packed maps use trilinear repeat with anisotropy 1. The source finish
already binds the first three with those policies, but the body packed
map (`_main_m1`) still inherits the port's generic texture sampler.
Keep the diffuse policy separate from the packed-map correction.

#### Exhaust: inner opening and outer metal

The Lacetti node `x0_exhaust_bl` has distinct `Shiny Metal` (122
triangles) and `Matt` (22) sections at LOD0. LOD1 and LOD2 use
`Bare Metal`. The reference Supra at LOD1 uses `Shiny Metal` instead;
BMW samples have both `Matt` and `Bare Metal`, and the STK uses
`Car Body Paint` on part of its exhaust. The same apparent location
does not imply the same material across cars or LODs. A visible
inside/outside pixel still needs to be joined to geometry in the
specific chase frame; a `Matt` entry alone does not establish that
the whole interior uses it.

The four existing Supra exhaust masks compare the matched original and
delivered F1164 final frames (1,249 sampled pixels; unchanged masks).
Y′ and P90−P10 are measured on encoded RGB8:

| Scene / region | Pixels | Median Y′ original → port | P90−P10 original → port | RGB8 MAE |
|---|---:|---:|---:|---:|
| Jarama interior | 221 | 2.000 → 2.000 | 2.000 → 2.000 | 0.015 |
| Jarama lip | 188 | 5.715 → 5.787 | 7.715 → 7.715 | 0.060 |
| Istanbul opening | 440 | 14.000 → 14.000 | 8.213 → 8.213 | 0.246 |
| Le Mans opening | 400 | 18.000 → 18.000 | 6.715 → 6.213 | 0.020 |

Fixed Supra shots do not reproduce the bright pipe. On Le Mans the
residual is −7.485% contrast with the same median. An older Istanbul
Shiny Metal probe on 343 original-owned fragments recorded 21.425 →
24.642 Y′ in RGB10 before Type2; a diffuse-only diagnostic changed MAE
from 2.321 to 1.572 RGB10. This shows the reflection lobe can move the
residual there, but removing it overshot the median (19.369) and is
not a validated fix. The bright outer barrel has no separate mask in
these four comparisons; the Jarama lip only measures its visible edge.

#### Follow-up

Compare the same Lacetti LOD, chase camera, wheel rotation and light in
the two runtimes, with a second car/LOD as a control. Join the winning
fragments to the model's actual maps and separate sunlit and wheel-arch
shadowed rubber, rim and brake, and outer barrel, lip and inner wall.
Compare pre-Type2 and final images alongside road/body controls. Prefer
using the selected original variant and its per-material/livery/LOD
inputs in the shared player and opponent paths. The verified gaps are
in the material stage; no change to exposure, renderer defaults or the
accepted 59-mask suite was made.

The retained native rim and sidewall programs use the interpolated normal
at its supplied length. The port's authored opaque finish now retains
that length for colour, Fresnel and reflection shading, while keeping a
unit normal for the directional shadow receiver and using the saved
normal-map basis where available. In a survey of installed Lacetti
LOD1 geometry, **500/620** sidewall and **1,528/3,524** rim triangle
centroids have an interpolated normal shorter than 0.98. The same
counts in Supra LOD1 are **360/620** and **344/2,664**. Those lengths
bound a difference in the shader input; they do not measure screen
coverage or establish the size of the brightness change.

The matched Lacetti and Supra port close-ups show the largest response
on the rims, with final RGB8 MAE **0.345 / 0.285** and median luma down
about **0.21** on each. In the exact Lacetti LOD0 RenderDoc pair, the
Day mask is byte-identical and the rim/sidewall colour first differs in
pre-Type2 RGB10A2. Tread, disc and the outer pipe, lip and liner remain
identical in this view. The registered comparison keeps **56/59** with
the same accepted exceptions. See [F1248](../log/F1248.md).

The selected 260.957 km/h Lacetti frame also confirms the four individual
colour programs byte-for-byte against the installed shaderpack. S0 uses
linear minification, magnification and mip filtering, wrap, anisotropy 1
and zero mip bias for all four draws. Rim and sidewall share the S0 and
packed texture handles; their packed slots are S2 and S1 respectively.
The four programs read the same Day texture in S3 (rim), S6 (disc), S4
(tread) and S2 (sidewall). These are draw-state observations, not proof
that a particular fragment uses the same mip or has the same owner in
both renderers.

Before/after draw readbacks now identify the exact native RGB writer on
**6,910/6,911** projected rim pixels and **2,544/2,545** sidewall pixels:
each selected draw changes the pixel and its result is present in two
independent pre-Type2 replays. All six inspected pixels with matched
Day red belong to their expected native material. Only nine pixels in
the whole 1280×1024 pre-Type2 buffers disagree between those replays.
The native light direction and shadow-strength uploads also agree with
the installed 15:00 timeline, the clock logged by the fixed port fixture.

The live wheel vertex programs also expose a material-state mismatch.
The installed rim and sidewall vertex programs are byte-identical to
the bound D3D9 programs. Each outputs `saturate(dirtLevel)` in vertex
colour Z; the effective c4.x uploads immediately before these draws
are both **0.3055738**. The sealed port static fixture uses the shared
clean `DIRT_LEVEL = 0`. In the source the packed map's red lane times
this level tints the diffuse toward `DustColour` and reduces the
highlight, metallic or reflection weights where present. An equal
Day sample therefore does not imply equal wheel inputs. Match the
observed dirt level and tint before attributing the remaining difference
to normals, lighting or a cube.

RenderDoc evaluates the authored port writer at all six F1300 points
within **0.001** of their stored linear colour. The worst rim point
`(360,689)` samples encoded diffuse approximately **0.786/0.789/0.786**
and has diffuse lighting **1.638/1.442/1.268** after AO. Phong is zero
at that point; the reflection mixture reduces the sum to
**1.496/1.330/1.183** before it clips to white. The worst sidewall
point `(404,686)` has diffuse **0.293/0.249/0.237** and Phong
**0.163/0.135/0.105**; its cube contribution is zero. The measured
rim lighting and material constants match the D3D9 upload to the
precision of the trace.

The integer-pixel comparison does not register every surface sample.
Perspective projection using the held D3D9 colour matrix and c12
palette puts the port's worst-rim fragment at native
**(360.594, 689.648)**. The actual native pixel `(360,689)` falls on
triangle **542** while the reprojected point and the port writer use
triangle **43**. The reconstructed UV error drops from **0.474798**
to **0.000156**; world-position error drops from **43.69 mm** to
**0.071 mm**. The nearest actual native sample on that triangle,
`(361,690)`, is white like the port, so the former **113.58 RGB8**
single-pixel residual is registration, not a measured material error.
At other same-triangle neighbours one rim witness still differs by
**11.63 RGB8** and the sidewall witnesses by **13.05/14.04/16.53**.
Neighbouring integer samples can retain texture and coverage differences;
this is not a rescore of the full surface masks or proof of native
sampled-texture equality.

An offline screen-wide triangle replay extends the control to
**6,669/6,911** rim and **2,530/2,545** sidewall pixels with a verified
native writer and a same-triangle integer sample within one pixel.
On the same retained pixels, applying that registration changes
pre-Type2 RGB8 MAE from **27.13 to 13.03** for rim and **17.80 to
22.12** for sidewall; the 90th percentiles change **94.89 → 35.41**
and **46.20 → 55.08**. The clean port's geometry projection agrees
with its GPU fragment positions within **0.02 px** on all six probes.
The registration explains much of the rim discrepancy. A diagnostic
replay of the unchanged native draw instructions writes the sampled
diffuse, packed, Day and rim cube operands alongside the original
fragment output. The extra pass uses private float targets and a
private nearest-depth test. At **6/6** held neighbour points its
quantized result exactly matches the actual RGB10 draw store, and the
unmodified final Present is byte-identical.

All six samples still have Day red **1** in both renderers, but the
diffuse S0 channels differ by **3.67–12.64 RGB8** in absolute value.
Across the three sidewall neighbours, evaluated lighting reproduces the
stored native and clean port RGB to within **0.10 RGB8** using their
own sampled input and normal, with the held port eye ray in both
evaluations. At native `(405,687)` and port `(404,686)`, the normal
vectors differ by **0.12052** in length of the difference. Native red
Phong is **0.05376**; exchanging just the normal yields **0.13129**,
and the complete clean port operands give **0.16307**. The calculated
change from exchanging only S0 is **−15.13/−12.60/−10.90 RGB8** at
that point; the packed map alone gives **+4.99/+4.20/+3.68**. This
accounts for why matching the triangle and Day sample is insufficient
at a steep specular gradient. It does not estimate an all-mask effect
or justify retuning the sidewall constants.

The private phased LOD1 A/B applies the exact level and tint **#3B3834**
to the four wheel roles only, on one executable. The actual Day stores
are byte-identical. Native-relative colour errors, in RGB8-equivalent
MAE, are:

| Wheel role | Pre-Type2 changed pixels | Pre-Type2 clean → dirt | Type2 merge clean → dirt |
|---|---:|---:|---:|
| Sidewall | 2,351/2,545 | 17.82 → 15.57 | 15.74 → 14.38 |
| Tread | 1,848/1,856 | 0.97 → 0.96 | 1.97 → 1.83 |
| Rim | 5,452/6,911 | 28.21 → 28.88 | 23.25 → 23.99 |
| Disc | 101/117 | 17.64 → 17.97 | 7.51 → 7.28 |

Paint, each exhaust surface, both arch surfaces and the road control
are exact between arms before Type2. The merge changes some neighbouring
paint and arch pixels through the shared scene processing. Dirt explains
part of the sidewall error; it does not close the rim residual. This is
a fixed material stimulus with the trace's phase and pose, separate from
the production per-car accumulator or replay transport.

The six matched-Day witnesses also have exact port writer histories.
In every case the stock PBR draw is overwritten by the authored finish
on the same primitive, before the RGB10 encoder. Red Day is 1.0 in both
engines at all six; the residual is already in the finish output. The
worst rim and sidewall witnesses differ by **113.58** and **34.90**
RGB8-equivalent MAE, respectively. These selected pixels rule out the
stock PBR colour and Type2 as the source of those particular residuals;
they do not independently identify the diffuse, normal, packed or cube
operands responsible in the finish.

#### Shared lighting implementation and rendered qualification

The shared vehicle finish now selects the model and LOD's linear packed
map for the rim, sidewall, tread and brake disc. `Discs` uses its own lights
normal map and the reflective, non-metallic-tint lighting equation. A
registered cold disc draw writes zero part state. See [brake disc
temperature and emission](#brake-disc-temperature-and-emission) for the
positive state. The accepted vehicle settings remain the baseline for
the comparison.

`Matt` uses the nonreflective source family with its car's body packed
map, the saved normal basis and the general-bank scratch map. Metallic
finishes sample the same kind of scratch input and use its alpha with the
vertex damage control for the diffuse blend and reflection gate. The
metallic fit still needs matched chase evidence: the 343 Istanbul Supra
opening samples have scratch control zero, so adding this operand cannot
explain a brightness difference on those particular clean pixels.

Release `75ed1fb8…` passed 1,018 app tests and retained **56/59**, with
the same passing membership. Two Lacetti Le Mans chase A/B pairs have
equal tick-766 pose and velocity at 236.317 km/h, one pair at LOD0 and
one at LOD1. Both window tests reached GO with the ordinary lighting
path (default bindless behavior and explicitly nonbindless). This
drive does not reproduce the owner's 263 km/h reference.

The fixed Le Mans close-ups use the same camera and light for each
port-to-port pair and CPU-project the installed car triangles with
eroded interiors. Final RGB8 luma inside visible regions:

| Region, statistic | Lacetti LOD0 before → after | Supra LOD1 before → after |
|---|---:|---:|
| Sidewall, median Y′ | 39.57 → 23.14 | 33.28 → 22.07 |
| Tread, median Y′ | 36.07 → 23.86 | 22.14 → 18.07 |
| Rim highlights, P99 Y′ | 143.45 → 107.00 | 169.80 → 104.29 |
| Brake disc, median Y′ | 61.64 → 32.36 | 72.13 → 28.14 |
| Road control, median Y′ | 44.00 → 44.07 | 41.21 → 41.42 |

The Lacetti's rim median increases (70.22 → 76.02) while the prominent
highlights dim. The matte wheel-liner cohort falls from 68.84 to 16.00
Y′; the sampled Bare Metal liner stays at 21.07. The Supra's small
liner sample has only painted geometry and stays near 21.3. On the
Lacetti exhaust, the visible matte section falls from 137.76 to 68.29
Y′, while the nearby Shiny Metal section stays near 59.4. The four
registered Supra exhaust regions retain the original accepted
measurements exactly. These are final-frame controls and projected
asset footprints; they do not prove matched original coverage on the
Lacetti's pipe wall, lip or inner surface.

#### Body packed-map sampling

The original sets repeat, linear minification/magnification and linear
mip filtering at 1× on `_main_m1`. This is S3 on `Matt` and S4 on
`Car Body Paint`, `Bare Metal` and `Shiny Metal`. Retained Jarama draws
`61295046/69/92` and `61295125`, Le Mans draws `182456737/60` and
Istanbul paint draw `247086105` agree. Their diffuse map is a separate
clamp/4× binding. The port's source finish should use the same
repeat/trilinear policy for the body packed map as for the wheel packed
maps; the settings-driven ordinary colour and optional ambient-only
occlusion samplers are separate. The packed-only candidate retains
**56/59** with repeat/trilinear/1× verified in the uploaded body map.
Projected exhaust MAE against the previous port is **0.017** RGB8 on
Lacetti and **0.005** on Supra; wheel/tyre/brake and road controls are
byte-identical. The original-relative Supra exhaust brightness holds
on all four registered regions. Correcting this input does not account
for a large brightness difference on the remaining Lacetti pipe views.

#### Ordinary launcher profile

The qualified original-grade cases above use Enhanced. With the grade
off, the normal launcher now installs the same route light for the
supported wheel, brake, matte and metallic programs. Full-grade paint,
glazing and optical admission remain separate. The launcher-profile
build binds the new material path in both window modes, with one window
through GO and no shader errors; its graded controls retain **56/59**.
In the ungraded Lacetti close-up the sidewall median falls
**68.94→8.43** Y′ and the projected exhaust **132.79→42.09**; the paired
road control stays at **29.93**. The different display path makes these
port-to-port measurements, not a match to the graded original.

#### Brake disc temperature and emission

The original converts each wheel's brake-temperature field from Kelvin
to Celsius in `0x009975D0`. The four-disc loop in `0x009024C0` passes
the wheel records at `vehicle + 0x1990` with stride `0x150`; the getter
reads wheel `+0x13C`, which the port already updates in
[`vehicle_post_force.rs`](../crates/grid-world/src/vehicle_post_force.rs).
Both engines calculate temperature independently for each brake disc; its
verified effect is visual emission. Neither uses this value for brake fade
in the [recovered braking path](VEHICLE_POST_FORCE.md#recovered-boundary-and-order).
Under normal rendering the per-disc positive state ramps from zero at
200 °C to 0.3 at 500 °C, before the state is packed by palette identity.
The pixel program multiplies the sampled emissive RGB by this state
and adds it before fog. The negative state is a separate crack blend.

The filtered three-venue trace retains 16 cold Supra-shaped disc draws
and a nonzero draw at `235692504`. Its palette IDs and draw counts
identify the Skyline LOD2 discs. The captured weights **0.1008979,
0.1055508, 0.1205348, 0.1205348** correspond to roughly **301–321 °C**
under the recovered transfer; this is an inversion of the uploaded
weights, without a simultaneous read of physics memory.

The port maps the authored `disc_*` joint to the same wheel slot that
supplies its motion, for both the player and opponents. The `Discs`
material also occurs on wheel, lamp, bumper, and body joints; the material
alone does not identify a heated disc. Each disc instance receives its
own weight and the shared material uses encoded `_lights_on` from the
matching high or low general bank, with mips and repeat/trilinear sampling.
The [owner's chosen display weight](FIDELITY_BACKLOG.md#intentional-differences-from-the-original)
ramps to `0.50` at 500 °C, while retaining the original per-wheel
temperature input and 200 °C onset. This is a boost to the weight applied
before fog and postprocessing, not a change to the physics or a fixed
multiplier of the final pixel. A stationary viewer without physics has zero
disc state. The negative crack blend remains open.

The Le Mans Lacetti LOD1 replay with the original `0.30` cap shows orange
emission through both near-side rims after the 60-tick braking interval
and pedal release.
At tick 764, the default and nonbindless runs each show **1,233** front-wheel
pixels and **3,475** rear-wheel pixels with a red-channel increase greater
than four codes and at least three codes above the green increase. Both
reach 32 codes of red increase. The cold rolling wheel crops have zero
pixels that meet that criterion; the nearby door and road sample rectangles
are pixel-identical before and after in both poses. The strict rolling
full-frame comparison has background flag differences and sparse small
wheel-region differences. All three static registered images are
byte-identical and retain **56/59** with unchanged membership. The test
measures the port's response under matched inputs, without claiming native
pixel parity for the hot Skyline draw.

#### Chase geometry and low-detail diffuse inputs

The default DRIG drive loads the focus car's LOD0. The original's race LOD
bands normally select LOD1 for the focus car in a chase view
([CAR_LOD.md](CAR_LOD.md#selection-per-frame-0x9f42a0)). This changes
which Lacetti exhaust triangles and material the shader sees. A comparison
of the default DRIG chase before and after the shader change holds LOD0
constant; matching a native chase requires checking its actual LOD and
setting the same one in the controlled port render.

On Lacetti LOD1 all three exhaust surfaces are `Bare Metal`. A matched
ungraded port pair at 2560×2048 isolates the outer barrel, lip and liner
using two-pixel erosion of the projected visible geometry. RGB8 luma
medians are **118.38→28.08** (7,314 outer pixels), **142.01→52.30** (449
lip pixels) and **84.65→7.36** (9,397 liner pixels). This isolates the
material change on the LOD1 geometry; matching the original's moving
Lacetti draw remains a separate check.

The candidate selects the low-detail packed, normal and scratch banks.
The low opponent entities still inherit the high-detail standard colour
handles. Comparing all 44 installed models at the same mip dimensions,
the low `_lights` and livery-00 `_wheel_tm` and `_main` differ from their
high counterparts in 44/44 models each. For Lacetti and Supra, low lights
start at 512×256 and low wheel colour at 256×256, and both differ from the
corresponding high mip. In contrast, the Lacetti and Supra `_tread_tm` and
`_main_m1` low chains match their high counterparts. The warm BMW original
race used only low model/texture packages for the opponent
([separate dependency capture](REFERENCE_DEPENDENCIES.md)). Low-detail
diffuse selection remains a separate input correction; comparing a low
normal or packed-map binding does not validate the diffuse binding.

The low diffuse follow-up selects `lights` and `tread_tm` from each model's
`gen_low` for the authored brake and tread programs. Its rim, sidewall and
body-atlas programs use the individual opponent's low `wheel_tm` and `main`
from the sibling of its selected livery. An active generated team livery,
race-number composite, or explicit texture override retains its current
colour input. The image selection follows the existing low mesh or merged
batch level; the focus car's high-detail bindings are separate. The
moving Donington BMW/Lacetti field verifies the low bindings at LOD2–3,
all six opponent livery uploads and a matched simulation endpoint.
Solo graded controls still pass **56/59** with unchanged membership.

#### Screen-space mask input by lighting mode

A lane-dependency audit of six retained native pixel programs confirms
the same mask contract for the sidewall, tread, rim, brake disc, shiny
metal and matte variants: final RGB depends on mask RG, RB and RA,
respectively. The shader uses red for sun visibility and adds the
projected-light colour from GBA to the diffuse light before the base
texture and occlusion. Output alpha is independent of the mask.

The [source CSM producer](SOURCE_SKY_LIGHTING.md#shared-screen-space-lighting-mask-g332-static-recovery)
writes `(visibility, 0, 0, 0)`. The sealed port Lacetti Day readback agrees
about GBA: all 1,310,720 pixels are zero in all three lanes. Restoring
these inputs therefore cannot correct the daytime Lacetti mismatch.
The source's **alternative** NightLights producer writes
`(1, light.r, light.g, light.b)` instead. In the retained port control,
the existing clustered projector changes **2,288/2,288** road-control
pixels but **0** pre-Type2 pixels in each of the nine registered wheel,
exhaust and arch masks. The rim still changes by **14.06 RGB8 MAE** at
the Type2 merge: that is an indirect scene response. The authored
opaque vehicle receiver uses the same projector term as ordinary PBR,
restores its encoded UNORM8 RGB before diffuse albedo and occlusion,
and selects red = 1 while the shared projector fade is active. The
daytime trace does not identify which lights hit a particular native
wheel or exhaust pixel.
See [F1253](../log/F1253.md).

The fixed Le Mans colour-palette pose below also provides a night control:
the authored lamp at `(1049.11, 22.03, −965.51)` encloses all four wheel
origins at **10.567–12.736 m** within its **29.9519 m** range. A planar
projection of the registered road control also lies in the same lamp
volume. Reuse this pose at **00:00** with the pass off and on to compare
the actual pre-Type2 vehicle response against a lit road. This is a
geometric qualification of the control, separate from the lamp-cookie
sample and the rendered result.

The combined05 midnight check uses this same static pose, camera and
lighting switch at both exterior LODs. Both pairs use the original
reflection setting, Enhanced and Type2. The table gives mean absolute
RGB changes **between the two port settings** before Type2, scaled
to 0–255. Each LOD has its own projected masks.

| Region | LOD0 | LOD1 |
|---|---:|---:|
| Sidewall / tread | 19.31 / 12.35 | 17.62 / 9.98 |
| Rim / disc | 65.23 / 19.66 | 67.57 / 25.52 |
| Body paint | 28.12 | 28.26 |
| Exhaust outer / lip / liner | 39.06 / 84.19 / 54.00 | 48.69 / 53.42 / 21.29 |
| Inner arch / painted edge | 1.34 / 65.26 | 0.00 / 18.05 |
| Road control | 31.33 | 31.33 |

All 2,288 road sites change at each LOD. At LOD1 the 48 inner arch
sites do not change before Type2, but all change at merge and final
(2.85 mean absolute RGB8 change). A final image difference alone
would misidentify that region as a direct lighting response. The
daylight reference does not supply a matched midnight measurement.

#### Le Mans daylight at 260.957 km/h

The [F1269 frame](../log/F1269.md) supplies the original 1280×1024
presented image and its Day, pre-Type2 RGB10 and Type2 merge stores.
For comparing a vehicle in the colour scene, use its current skin
palette. The matrix previously called the “shadow” pose is the previous
model in the motion pass. Its origin differs by **2.0126 m** on this frame.
The corrected pose and the same **52°** vertical projection line up the
car and the background. The port's upright camera omits **0.0306°** of
source roll. The camera's world transform is unchanged; its eye bearing
from the colour-body rear is **40.899°**. The previously reported
**58.920°** is relative to the previous c226 origin.

The offset follows a frame boundary in this trace. Over 24 consecutive
Presents, the same indexed body draw supplies 23 adjacent comparisons.
The c12 body transform matches the **next** frame's c226 in 23/23 pairs
and its own frame's c226 in 0/23 (all 16 values at apitrace print
precision). At `Present 50484004`, colour upload `50479008` matches
history upload `50485142` before `Present 50492552`. The draw target
for all 24 of these first body submissions is the FP16 surface that
feeds Swig input 1 in the selected frame. In 23/23 pairs c222 also
matches the previous view-projection matrix, while c4 and the c12
body match the current colour frame. This does not measure shadow lag.

The **260.956771 km/h** reference is the telemetry joined to the
previous model. Convert a logged physics pose to a model pose with
`physics_pose * model_offset` before measuring displacement. The two
samples marked guide tick 4009 then lie **3.24 mm** from the previous
and **2.90 mm** from the colour transform, respectively. The second
sample reads **260.476811 km/h** with **4.871°** of sideslip. Neither
guide tick nor speed alone identifies the displayed pose. Across the
23 pairs, the next sample's median distance to c12 is **2.16 mm**,
against **2.042 m** for the current one. The closest retained moving
port frame within 0.1 km/h of the requested speed is still **1.092 m**
away and differs by **5.879°** in heading. Keep the aligned static
palette for surface comparisons.

**Continuous motion control.** The headless run `11/near` uses recorded
controls with changes to steering and throttle, starting from the grid.
It reaches tick 4356 with four contacts. Using physical translation
rounded to 1 mm and the vehicle's published basis, the model origin is
10.91 mm from c12. Speed is 260.47016 km/h and heading error is +0.00962°.
At the previous model station the speed error is +0.02179 km/h. The
eight-station comparison interpolates along the colour body's forward
axis, not by frame number. It gives a local heading slope of +0.180°/m
against +0.199°/m and mean absolute errors of 15 mm lateral, 0.063°
heading, 0.138° sideslip and 0.137 km/h. Including same-tick chassis
motion as in `camera::drawn_frame` predicts 10.70 mm and +0.0134° for
the centre sample. This is a pose estimate, not a new rendered match.

The first rendered control (`lacetti-moving-window01`) **failed** the
trajectory check. All 4,372 input commands agree after expanding held
values. The first different velocity is at 1127 (0.0000512 m/s
laterally); by 4290 the positions differ by 5.83 m. The first reported
body contacts occur at 4291, with speed falling from 261.83 to
248.35 km/h. The contact therefore cannot explain the original drift.
At 4356 the displayed model misses by 10.16 m and travels at
228.11 km/h. All 19 images have the requested camera and time, but
none qualifies for the material comparison. This result is specific
to the diagnostic run, not the phased static comparison below.

The separate BP01 control (`lacetti-moving-window02`) changed the
impact response: on tick 4291 the damage RNG advanced and two damage
levels became nonzero. All 4,352 observed poses and velocities, all 19
frame registrations and all 19 PNGs nevertheless matched window01.
This rules out the missing impact parameters for this discrepancy.
It does not imply that disabling damage is generally equivalent.

The short 1,145-tick control repeats all the measured player poses and
velocities. The CLI's applied grip at all four wheels changes from 1.25
to 1.1891304 at completed tick 1127. The first difference in vehicle
velocity occurs at 1127, wheel angular speed at 1128, and wheel angle
at 1132. Brake temperatures agree on all 32 ticks (1104–1135). This
timing motivates a test of the race manager's inputs. The app updates
the reference pilot before pacing, whereas the CLI paces the field
before updating any driver. A human player has no reference pilot;
the soak harness likewise passes `None` even for its chaos autopilot.
Build 02 did not record the app's applied grip.

**Ordering intervention.** Advancing the reference pilot before pacing
in the CLI, just for tick 1127, reproduces the first velocity difference
and changes applied front grip from 1.189130425 to 1.189541340. The
continuous early-pilot run matches 19/19 wheel records and all observed
player positions within the precision of the millimetre-rounded TSV.
Its first velocity check still fails: 4,350/4,352 observed vectors match
the vehicle export. The exceptions at 4291 and 4292 coincide with
three and four reported body contacts. The app reports 68.985228 and
68.491585 m/s, while the vehicle export gives 72.733793 and 69.133969.

The app's `Runtime::velocity()` reads physical-body words at `+0x220`.
The extra field export reads vehicle words at `+0x15c0`. A second
observer read both vectors at the same completed step. Both cars'
field, extra and pacing files remained byte-identical to their
respective uninstrumented runs, for both orders. Of 4,372 ticks, the
two exports differ only for the early-pilot player's car at 4291 and
4292. The other car and both manager-first cars have no such differences.
The physical vectors agree with both application logs on **4,352/4,352**
observations each, comparing all three float32 words including signed
zero. Twenty held-command ticks have no application observation. This
explains the two failed comparisons without changing the FX01 result.

The manager-first baseline first differs from the original app on tick
1127. `Field::tick_with_player` consumes the driver's previous grip
request and writes the pacing inputs. Calling the reference pilot
before that step changes which request is consumed. The normal human,
solo, post-finish and held paths have different contracts: the separate
post-finish driver is not the reference pilot, a solo car has no field,
and countdown ticks skip the manager.

The manager-first diagnostic (build 03) ran the same 4,372 commands
twice. In each run the applied torque and grip matched all 8,744
car-tick records, and the three physical velocity components matched
bit for bit at all 4,352 observed ticks. No pose or wheel override
was used. The closest displayed model is at tick 4356, **10.65 mm**
from the colour pose, including 10.36 mm of vertical error. Speed
is 260.47017 km/h, 0.00664 km/h below the sample for that pose.
The speed error interpolated at the previous model station is
+0.02211 km/h. The heading slope over eight stations is +0.17866°/m
versus +0.19867°/m in the reference. The mean absolute heading and
slip errors are 0.09667° and 0.18598°.

The fixed and tracking cameras agree at 4356 and differ at the other
18 ticks from 4344 through 4362. Only 4362 extends beyond the recorded
camera sequence. The displayed pose, four wheel phases, light, clock
and other non-view registration fields match in all 19 pairs. Despite
the identical central camera, 1,123,237 of 1,310,720 final pixels
change there (RGB8 MAE 4.707, maximum 107). The wheel phases match
between the runs, not between the prototype and the reference.

Both GPU captures reproduce their respective 19 registered images.
Day is identical and the adapted gain is **0.990234375** in both.
Only three pixels differ before Type2, at (897,284), (60,300) and
(886,303); their largest channel difference is 431 RGB10. The
velocity field changes at every pixel and Swig changes at 992,301.
Switching just the velocity field in the CPU five-tap calculation
reproduces the large contrast change. Switching scene or gain at
either end changes zero codes over the 126,123 distinct test pixels.
This attribution applies to these screen regions, not to all pixels.

| Rear rim, mean axial one-pixel luma difference | Before Type2 | Swig | Merge | Final |
|---|---:|---:|---:|---:|
| Reference | 26.031 | 16.980 | 10.959 | 10.959 |
| Fixed view history | 27.977 | 13.920 | 8.912 | 8.912 |
| Tracking view history | 27.977 | 17.236 | 10.834 | 10.834 |

Final RGB8 MAE against the reference, fixed → tracking, on the same
screen masks: sidewall 39.903 → 40.004, tread 2.804 → 1.526, rim
44.128 → 41.743, disc 48.442 → 41.396, body paint 20.897 → 18.042,
outer exhaust 19.604 → 23.194, lip 16.974 → 12.765, liner 20.562 →
8.269, inner arch 14.750 → 8.611, painted edge 28.864 → 26.873,
road 1.463 → 1.344. The sidewall and outer exhaust regress. These
are moving image errors, not comparisons of corresponding texels.

The CPU estimates for the wheel, paint and road regions differ from
Swig by at most two RGB10 codes. Expanding to all eleven masks
exposes one exception, on the exhaust liner at (937,844) with tracking:
red 388 predicted versus 379 measured. The last tap's alpha distance
is 0.200250 at a 0.2 fallback threshold. Rounding interpolation to
seven fractional bits flips that decision but creates three errors
above two codes in the fixed run. No single tested precision from
seven through ten bits explains both frames.

Changing only the comparison operand in the captured shader, while
keeping the equal-valued 0.20 tap weights intact, switches the liner
from (388,337,299) at 0.199 to (379,330,295) at 0.1995. The latter is
also the original result at 0.2. The scene, velocity and gain are
byte-identical across the 12 trials. The 8-bit coordinate estimate
gives 0.200745, outside the measured interval (0.199,0.1995].

Checking the entire 1280 × 1024 image with that estimate finds 3
fixed and 84 tracked pixels with errors above two RGB10 codes. At
all 87, reversing the one decision nearest 0.2 brings the estimate
within two. Some errors require opposite changes to the threshold:
the tracked run has both a rejected tap at an estimated 0.199219
and an accepted one at 0.203125. This rules out a single adjustment
of the CPU comparison threshold as an explanation.

The replay then exported each of the four actual nonnegative
float32 distances as 30 bits in RGB10, with the comparison result
in the two alpha bits. All 10,485,760 decisions agree with the
exported distance compared to float32 0.2. At (937,844) the last
distance is 0.19922179. It accepts the sample, giving (379,330,295)
and reproducing all 12 threshold trials exactly at that pixel.

With the same estimated RGB samples, replacing only the decisions
changes 3 fixed and 85 tracked tap selections. It removes all 3 and
84 errors above two codes, with none newly introduced. Maximum absolute
error is one code fixed and two tracked, both on the entire images
and in the registered regions. This identifies the branch responsible
for the large prediction errors in these Vulkan frames; it neither
determines the hardware sampler's internal precision nor measures the
original D3D9 motion values.

For a separate motion check, read D32 before and after each of the
25 matched motion draws. Select pixels whose depth word changes at
that draw and equals the depth word at the last motion draw. Unproject
the pixel centre at that depth, undo the submitted current model and
apply the submitted previous model and view. Compare the resulting
displacement to the RG16F image consumed by Swig. This avoids treating
an unrefined CPU tyre or a different surface inside an old mask as the
writer. It cannot distinguish a later write at exactly equal depth.

With tracking, all **70,689** selected sites are within 0.25 px:
50,980 paint, 9,674 rim, 5,790 sidewall, 3,471 tread and 774 disc.
Maximum error is 0.1433 px. Of those sites, 1,840 tread pixels also
fall inside the original tread mask. The earlier CPU estimate had
453/1,843 within 0.25 px on a different selection. The new result
checks the prototype against its own submitted history; it does not
measure the reference game's velocity attachment.

The fixed-camera control selects exactly the same sites. Matching the
25 draws by geometry and current and previous transforms removes all
17,586 apparent ownership differences due to draw order. Only (60,300)
changes depth in the full image. On the fixed arm 69,918/70,689 pass
the same 0.25 px test; the maximum error is 0.380 px. At every one
of the 771 misses the largest error points toward zero in the stored
vector, with component magnitudes of 320–369.6875 px. In this range
the horizontal spacing of adjacent half codes at 1280 px is 0.3125 px.
These are raw errors, before any allowance for output quantization.

In a replay of the fixed draws, replace the two output components
with ±(0.25 + ¼ step), then ±(0.25 + ¾ step). Both pairs store
exactly (+0.25, −0.25) at every selected site, consistent with
truncation toward zero at these inputs. Next store `(vx + 0.25, vx)`
in the same target. The second component agrees with the original
horizontal value everywhere. Subtract 0.25 from the first component
offline and keep the original vertical value. This gives finer spacing
near −0.25. On the original 771 misses the median shift is 0.27344 px
and the maximum error falls to 0.13592 px. All 70,689 pass using this
diagnostic readout (maximum 0.20985 px). Depth, identity and restored
velocity images match exactly. The original attachment still has the
coarser values; the diagnostic does not change presentation.

An isolated check of the actual scheduling blocks, using test doubles
for drivers and the race manager, covers 14 combinations of pilot,
field and race state. A separate post-finish driver still passes `None`
to the manager. Its first reset now happens after the manager updates
the opponent it clones. This ordering difference motivated the in-app
cooldown check below. The
held field calls only the opponents' start-throttle path.

In the one-lap Donington control the autopilot finished on tick 6249
and ran for another 51 ticks. The separate replay through player
inputs ended wrecked on tick 2639. All 2,390 recorded input changes
through that tick agree. The 3,592 later control records are absent,
not disagreements. Pose and velocity first differ at 323 (0.754 mm
and 0.04709 m/s), with first gear, four wheel contacts and zero body
contacts on both sides. Gear first differs at 362, body contacts at
693 and wheel contacts at 694. The control was headless and the replay
rendered. Neither demonstrates a player handing over at the finish.

#### First split in the Donington command replay

The two `drive_input` rows on each of ticks 322 and 323 are identical
between runs, including `shift=- hold=0`. The comparison below uses the
16 ms simulation step, not the differing `wall_seconds` timestamps.
Acceleration here means the change in speed over that step.

| Tick | Pilot speed (m/s) | Replay speed (m/s) | Pilot acceleration (m/s²) | Replay acceleration (m/s²) |
|---:|---:|---:|---:|---:|
| 321 | 9.921259 | 9.921259 | 11.1048 | 11.1048 |
| 322 | 10.102924 | 10.102924 | 11.3541 | 11.3541 |
| 323 | 10.335624 | 10.288549 | 14.5437 | 11.6015 |
| 324 | 10.570576 | 10.477206 | 14.6845 | 11.7911 |

The first velocity difference points within 1.48° of the common
tick-322 velocity. Its component along that direction is 0.047074 m/s;
the perpendicular component is 0.001213 m/s. The reported position
difference agrees with 16 ms times the velocity difference to 1.10 µm
at printed precision. Both runs first exceed 10 m/s at tick 322.
One crossing is insufficient to identify a speed threshold.

`drive_assists` records the configuration only. Both report TCS,
stability and braking on, automatic transmission and keyboard input.
At 323, all four wheel brakes are zero and the entire `drive_handling_sample`
record agrees. No per-tick assist activation, torque or grip is available
in these runs. The slip samples match at 300 and differ at 325, with no
intermediate sample.

The frozen build `93ce7b09…` distinguishes the two paths before
`drive_input` is printed. The first unheld tick is 251. With a pilot,
the race manager receives a driver and the pilot supplies a separate
gearbox packet. The recorded player path lacks both. Static dispatch
therefore predicts modes 3 and 4 respectively, even with the same
displayed gear. This is a distinction between the two experiments,
not a recorded change of mode at 323. The pair does not isolate a cause.
See [the channel audit](../log/F1488.md).

#### Isolating the race-start grip factor

The host test replayed all 75 commands from 251 to 325 after a
250-tick countdown. It varied two inputs independently: whether the
race manager received a pilot for car zero, and whether the car received
the pilot's gearbox packet. The commands and the three-car field were
the same in each test. The pilot and player controls each matched **91/91**
available pose and velocity samples in the corresponding app recording
after converting the printed floats back to binary32. The additional
channels below were measured in the host, not the two old app runs.

| Pilot supplied to manager | Gearbox packet | Start factor | Four wheel scales at 323 | Motion through 325 |
|---|---|---:|---|---|
| Yes | AI | 1.25 | all 1.25 | pilot |
| Yes | player | 1.25 | all 1.25 | pilot |
| No | AI | 1.25 | all 1.00 | player |
| No | player | 1.25 | all 1.00 | player |
| Yes | AI | 1.00 (test override) | all 1.00 | player |

`grid-tools/src/ai_pacing.rs` (`Field::tick`, `grip_factor`) applies
the start multiplier to the reference car only when it has a driver
in the manager. The speed test uses **incoming** velocity. At 323 this
is 10.102923 m/s, above 10 m/s for the first time and within the
configured 750 m start interval. The requested scales were all 1.00.
The multiplier raised all four measured wheel grip values by 25%
(ratio error below 0.000002). The torque scale remained 1.00; torque
after the gear ratio was 6301.6343 in both cases and first differed
at 324. All five runs had identical steering history, inactive brake
and traction intervention flags and zero wheel brakes across the 75
ticks. Switching the gearbox packet alone changed the gearbox bytes
from tick 251 but never the trajectory in this interval. Removing only
the start multiplier reproduced the player trajectory even with the AI
packet. This accounts for the first split, not every later difference
in the wrecked run. It does not justify changing player grip.

#### Player-input finish and handoff

The host generated a fresh lap using the ordinary player path for
both factors. The retained build 03 then ran those recorded inputs
with rendering enabled, no autopilot and no AI-reference input mode.
All **5,946** command changes and **5,963** available pose and velocity
samples through the finish agreed. The app accepted lap 1 at tick
6231 (94.172264411 s, no missed gate). The input file requested full
braking, full left lock and the handbrake at 6232. The app instead
reported brake 0.080000006, steering 0.24000001 and handbrake off.
It recorded 12 command changes after the finish, covered 19.602 m
from the line to tick 6255 and completed the script. This confirms
the visible takeover in this test, not the internal reset fields,
physical player input, or a full native motion comparison.

The wheel angles can be compared without guessing how many whole turns
occurred between Presents. The bind rotations of the four sets of rim,
tyre, disc and hub-caliper joints are identity. In row-vector notation
form `R_rotor * inverse(R_hub)` from the same colour upload, then extract
the angle about local X. Across all 24 uploads each rim orientation
equals the tyre and disc orientations on that corner. Reapplying the
angle to the hub reproduces every rotor basis within 1.48 × 10⁻⁷ per
component. This measures **visual rotation modulo 360°**, not native
angular velocity or temperature.

| Wheel | Original colour, Present 50484004 | Headless `11/near`, tick 4356 | Wrapped difference |
|---|---:|---:|---:|
| Rear left | −52.14° | +113.13° | +165.27° |
| Rear right | −131.27° | +39.16° | +170.42° |
| Front left | −148.37° | −98.96° | +49.41° |
| Front right | −150.84° | −165.92° | −15.08° |

The rear-left and front-right errors are 179.65° apart on the circle.
A common phase shift leaves at least one error ≥89.82°. Even allowing
the different measured phase increments between ticks 4355 and 4357,
linear interpolation against this fixed target leaves at least 89.23°.
Do not treat a small body error as a valid rim or tread comparison.

**What changed when the joints were aligned?** In the retained static
LOD1 capture, 45 submitted instances matched high-bank indexed positions
and their model transforms. The 16 tyre submissions use two subdivision
steps. Reversing the shared-edge index patterns recovers the original
155 wall and 50 tread triangles from 2,480 and 800. The comparison tests
the original corners, not the positions of every generated midpoint.
All 32 rotating instances agree with the four reference angles relative
to their submitted calipers within 0.000008°. The P99 difference due
to the camera alone is 0.2134 px over 8,563 section-local vertex samples.

As a static control, projecting the paired model and view histories
against the RG16F velocity store gives worst residual below 0.003132 px
on 54,498 body, 6,911 rim, 2,545 sidewall, 1,856 tread and 117 disc
samples. The model transforms are stationary, but three translation
words in the view-projection matrix differ by one float32 step. This
check does not establish moving wheel history.

These are mean absolute RGB differences on a 0–255 scale at Type2 merge,
before the native HUD. Each row uses the **same screen pixels** in the
three port controls, intersecting all three projected masks. This is a
smaller population than the single-pose scores. All controls use the
same executable, body, camera, clock and livery. The last column changes
the joint palette as a whole; it does not isolate spin alone.

| Region | Pixels | Rest LOD0 vs native | Rest LOD1 vs native | Aligned LOD1 vs native |
|---|---:|---:|---:|---:|
| Sidewall | 536 | 16.47 | 15.75 | 8.32 |
| Tread | 1,730 | 2.57 | 2.50 | 2.07 |
| Rim | 5,639 | 48.56 | 47.49 | 22.51 |
| Disc | 14 | 13.17 | 13.81 | 3.64 |
| Exhaust outer | 140 | 23.16 | 4.96 | 5.19 |
| Exhaust lip | 42 | 32.16 | 12.81 | 12.57 |
| Exhaust liner | 205 | 52.51 | 4.48 | 3.85 |
| Arch inner | 43 | 1.15 | 1.13 | 0.86 |
| Arch painted edge | 50 | 20.47 | 4.07 | 3.88 |
| Body | 111,162 | 5.89 | 5.29 | 5.26 |
| Road | 2,288 | 1.68 | 1.68 | 1.68 |

The large exhaust differences follow the change of geometry level,
whereas rim and sidewall depend more on joint alignment. Only 14 disc
pixels survive the intersection. These projected regions do not prove
individual fragment ownership or general material accuracy.

In the full aligned rim mask (6,911 pixels), the mean absolute luma
difference to four immediate neighbours is 29.55 in the native pre-Type2
store versus 30.96 in the static port. At merge it is 11.95 versus
17.78. Both wheels separately show the larger drop in the moving
reference. This measures a difference in local contrast across the post
chain, not a blur radius. The static control has no wheel motion.

An additional headless replay of the same trace recovered the missing
intermediate at draw **50482396**. The pre-Type2, merge and final PNGs
matched the retained three byte for byte. Swig consumes the resolve of
50482131 and writes the texture read at merge input 0 (50482733).
In these 8-bit snapshots the 1 px rim measure goes **29.55 → 18.63 →
11.95 → 11.95** from pre-Type2 through Swig, merge and final. The
rear wheel alone gives **26.03 → 16.98 → 10.96 → 10.96**. The spoke
softening is already visible at Swig and grows through merge. Exposure
and filtering both contribute to this interval; the snapshots do not
isolate a shutter parameter.

**Motion history matters.** Across the two adjacent presentations ending
at 50484004 the camera moved 2.035 m while the body moved 2.013 m.
At 111,723 projected paint sites the median screen displacement with
both views is 5.81 px; freezing the eye gives 637.05 px. The median
difference between the predicted Swig offset and the quantized motion
image is 0.052 px with both views. The fixed-eye driving control tests
the current pose, not motion-blur parity.

**Register the previous camera by distance.** In a separate projection
test at 111,710 integer raster centres, the saved frame interval spans
2.0051 m along the reference forward axis. The CLI advances 1.1529 m
in the last 16 ms tick. Reusing the exact previous camera with that
shorter body step predicts a median displacement of **162.34 px**;
holding the current camera fixed gives **300.06 px**. Interpolating the
recorded camera position and axes at the prior CLI distance gives
**3.97 px**, compared with **5.81 px** for the measured original pair.
The predicted Swig offset then differs from the decoded motion PNG by
0.97 px at the median. Interpolating screen positions between the two
preceding real ticks at the original distance reduces that estimate to
0.43 px. This latter calculation is a sampling diagnostic only: there
is no rendered frame at fractional tick 4354.262. Neither calculation
replaces the game's actual velocity texture or the wheel measurements.

At this speed c231–233 list the four sets of rim, tyre and disc joints.
Their c234–236 scalars range from −0.439812 to −0.439804 across 24
submissions. Applying the opposite sign as a local X rotation in the
row-vector current-to-previous transform, with the previous body and
camera and integer D3D9 raster centres, gives the following results.
The offset error is measured against the inverse-sRGB decoded **PNG**
of the FP16 vector target. The last two columns compare predicted
Swig output with its PNG, using the same source colour and gain.

| Region | Sites | Median offset error (px) | Swig MAE using successive colour poses (RGB8) | Swig MAE using the uploaded scalar (RGB8) |
|---|---:|---:|---:|---:|
| Rim | 6,911 | 0.067 | 17.83 | 0.44 |
| Sidewall | 2,545 | 0.072 | 5.77 | 0.30 |
| Tread | 1,856 | 0.074 | 0.42 | 0.26 |
| Disc | 117 | 0.164 | 6.91 | 0.53 |

21 rim sites exceed 1 px of offset error. The geometry test selects
the nearest projected triangle of the same role. All 21 switch triangles
for at least one of eight neighbouring samples within ±0.125 px per
axis. At (649,778) the nearer caliper explains the vector and the rim
colour is replaced before the sidewall draw. At the other 20 the rim
colour survives through pre-Type2. Neither the colour evidence nor the
subpixel sensitivity identifies the exact motion primitive.

At 15 nearly stationary intervals the four coefficients were zero.
At a previous-model speed of 10.826 km/h, the magnitudes were
0.15520, 0.18505, 0.36249 and 0.36382 (BL, BR, FL, FR). At the 17
sampled intervals from 95.78 to 260.96 km/h they were all between
0.439804 and 0.439820. These observations do not measure physical
wheel speed. A separate [multi-LOD check](CAR_LOD.md#checking-wheel-motion-across-levels)
found zeros in the two Jarama call windows and much smaller, nonzero
values for the 58-entry Shibuya group. Over that adjacent Shibuya pair
the model moved 37.96 mm; the four rim phases changed by 0.11726–0.11728 rad
relative to the calipers. The later coefficient divided by the phase
change was −0.42029 to −0.42028.

**Angular history during acceleration.** The continuous Lacetti sample
has 57 consecutive submissions, 56 adjacent model joins and 49 intervals
whose endpoints each map to a unique, consecutive telemetry sample within
12 mm. The first plateau is at frame 4518 for both front wheels, 4531 for
rear left and 4534 for rear right. The corresponding previous-model
speeds are 12.86, 26.65 and 29.77 km/h. A single vehicle-speed switch
cannot describe this launch.

Let `a` and `b` be the positive magnitudes of consecutive negative
wheel coefficients. For 65 wheel intervals with both endpoints below
the plateau, regressing the change of angle relative to the caliper
divided by twice the recorded world step gives `45.0941 a + 14.9088 b`
per second. The simpler `60 (0.75 a + 0.25 b)` predicts phase to a
mean absolute error of **0.00104 rad**, versus 0.03769 using only `b`
and 0.01259 with equal weights. One explanation is a 1/60 s angular
offset and two physics steps using the initial spin and an intermediate
spin near the midpoint. The weights reconstruct a phase interval;
they are **not** shader weights or a measurement of the wheel's spin.

The Shibuya control uses neither a fitted exposure nor Lacetti timing.
The [ripple update](STATIC_OBJECT_MATERIALS.md#scenery-ripple-motion)
on the same pair of Presents implies `(3.897045 − 3.503590) /
(4 + 10 × 0.5963253) = 0.03949062 s`. With this duration, the
rounded 60 Hz relation above predicts all four Supra phase changes to
within **0.00000173 rad**. This is a second car but only one interval
with an inferred clock.

On the small-increment Lacetti launch the phase can be unwrapped from
rest. Subtracting `0.43981` from that phase in float32 and taking the
difference from the original float32 phase reproduces **127/127**
plateau uploads within 5×10⁻⁸ rad; adding instead matches 126, and
substituting `0.14π` matches none. Seven neighbouring float32 constants
fit (0.439809829–0.439810008 rad). At speed the wrapped phases no longer
identify the absolute turn, so this test does not infer a turn count,
reverse behaviour or the exact constant used by the original.

The 1×1 exposure PNG
clips green at 255. A search over half-float gains with the port's
threshold transfer favours 1.009765625 on 25,236 flat footprints
outside the masks, with 31 sites off by one RGB8 code. The retained
D3D9 replay subsequently returned `[0, 1.009765625, 0, 0]` at event
50482340, confirming the estimate for this replay. The aligned static
port binds `swig_live` with gain 0.990234375,
but the median rim displacement there is only 0.012 px. Replacing just
those vectors by zero changes the reconstructed rim by 0.046 RGB8 MAE.

The apitrace 14.0 stdout stream contains two `PX` records, four
little-endian binary32 values per pixel, and four `P6` RGB8 records.
Every component in the 1280×1024 motion record and the exposure record
round-trips through binary16 bit-exactly. Top-down sRGB conversion of
motion RGB matches the previous PNG at every pixel. This check cannot
recover or validate an unclipped value from a saturated PNG component.
The other replay's RGB8 stores differ at one scene pixel `(944,822)`,
five blur pixels and two merge pixels. The final images agree exactly.
Keep the intermediate differences even when the displayed result agrees.

**Replay dependency.** Replaying the player's `drive_input` rows alone
does not identify the original port trajectory. With the same player
inputs, two earlier CLI binaries first report the second car following
and braking at tick 767 in the local window; three later controls and
the current CLI do so at 763. In the current CLI, changing the other
car's pedals at 763 changes its velocity immediately, its published
position at 764, and the player's air density and velocity at 765.
Replaying the earlier pedal sequence through 770, recomputing steering
from each preceding state, extends the player velocity match with
governor02 through 772. This isolates an inter-car effect. Governor02
did not log its opponent's inputs, and the experiment does not identify
the exact code change or reproduce the remainder of that drive.

The trace joins 18 motion and colour draws by the bound position and
index buffers, including byte-identical slices in both passes. Native
rim, sidewall and tread triangles each have 100% edge-length triplet
membership in the installed Lacetti LOD1 stream at 20 µm tolerance.
Their triangle counts differ from LOD0. Discs and aerials alone cannot
distinguish the two LODs. Matches on several body streams are partial.
The native paint draw's bound S0 diffuse upload identifies the installed
high `livery_00` as its base: **98.24%** of BC1 blocks in the level-zero
upload equal `lac_main.tga` in that package, with **2.03 RGB8** decoded
MAE against **37.61** for the nearest alternate livery.

The unchanged port renderer reproduced the source's 59 named colour
transforms, including all 12 tyre, rim and disc joints, with a private
asset overlay. With the native palette, the static comparison measures
the following errors on projected regions. The source endpoint is the
Type2 merge before HUD. Errors are RGB8-equivalent mean absolute
channel errors; both port columns use the same palette-projected masks.

| Region | Pixels | Port rest joints | Port colour-pass joints |
|---|---:|---:|---:|
| Tyre sidewall | 2,545 | 50.24 | 15.74 |
| Tyre tread | 1,856 | 2.62 | 1.97 |
| Rim | 6,911 | 48.44 | 23.25 |
| Brake disc | 117 | 54.38 | 7.51 |
| Exhaust outer wall | 191 | 4.45 | 4.63 |
| Exhaust lip | 51 | 13.33 | 11.96 |
| Exhaust liner | 208 | 4.55 | 4.04 |
| Arch inner | 48 | 2.00 | 1.16 |
| Arch painted edge | 179 | 1.68 | 1.93 |
| Body paint | 111,729 | 5.29 | 5.26 |
| Road control | 2,288 | 1.67 | 1.67 |

This measures the effect of registration on the comparison; the static
vehicle supplies neither native motion vectors nor physical wheel speed
or temperature. The separate `--no-type2` run is a control.

A matched GPU capture reproduced the ordinary port PNG byte for byte
and retained its actual Day RGBA8, pre-Type2 RGB10, Type2 merge
RGBA16F and screenshot-transfer stores. The pre-Type2 comparison
measures **28.21 RGB8** on the rim, **17.82** on the sidewall, **0.97**
on tread, **17.64** on the disc and **2.88** on the road. For this
1280×1024 reference, compare native Day red at `(x, 1023-y)` with
port red at `(x, y)`. Both RGB10 scenes stay top-down. This corrects
the saved-order Day comparison in F1277. Of four orientations, reversing
only the native Day rows gives the least error outside the 11 masks
for all three static controls. On aligned LOD1 the outside error drops
from 42.20 to 6.66 codes across 1,184,597 sites. The corresponding
spatial Day errors on rim, sidewall, tread, disc and road are **20.96 /
9.73 / 11.35 / 13.14 / 0.00**. These are direct texels, not the filtered
visibility received by a material. No input or rendered image changed.
The next step is to register shadow ownership, then trace the
wheel fragment's inputs on both engines. Evidence and limits:
[matching run](../log/F1277.md).

## General model binding and explicit basis limits (3 November 2026, G353)

Tread preparation now keeps an independent source key, admitted mesh-frame
readiness and optional linear normal image for each Field model. Vehicle slots
resolve through their existing model namespaces; no other model supplies a
missing image or frame. The shared path preserves the existing authored basis
admission, material response, sampler, shader and profile guards.

Real load/append_car CPU controls use three models and four slots, including
missing-image/frame/parts and invalid-model cases. Combined-feature Clippy and
the exact source control pass; the required grid-app gate passes636tests and
Clippy. This does not verify actual GPU binding, shaded response or lowLOD
readiness for every model.

| Selected LOD0 source | Tread vertex occurrences | Native N/T/B | Minimum admitted-basis alignment | Occurrences below.95 |
|---|---:|---|---:|---:|
| Lacetti |720|present, finite, nonzero|.9887001|0|
| BMW |720|present, finite, nonzero|.9723601|0|
| STK |540|present, finite, nonzero|.8221446|252|

All selected masks are ff00ffff. STK therefore lacks the prepared Bevy tangent
attribute because of substantial original binormal skew, not absent native
vectors or mask rejection. The all-or-none helper refuses each of its four
draws. Keep the.95authored adaptation limit until a reviewed common basis
representation is available; lowering it is not a general source-correct fix.
The numeric audit used decoded source floats and Pythonf64, corroborated by
the actual Rust prepared-frame results; it is not an image-error measurement.

A further shader-scope check finds the saved car.fx primary pixel-program ID
differs from the earlier selected paint pixel program. The shared vertex
program independently transforms T/B/N, but this alone does not establish the
exact active tread pixel decode/pass. Do not generalize paint-PS findings into
tread-PS parity. Full saved-basis, refinement, material-cache/prepass and actual
shader-selection compatibility remain open.

Private evidence: `local/graphics/tread-per-model01/`,
`local/handoff/drafts/tread-admission50/` and `tread-full-basis51/`.

### Actual CPU upload and material consumers

The same production upload and normal-image assignment now have small shared
helpers called by setup and the purchased regression. A fresh headless
App/Assets fixture inspects actual Image and StandardMaterial assets through
MeshMaterial3d handles. It verifies separate model handles, linear BC1 data,
unchanged mips, missing-map clearing and both disabled controls. A distinct
independently authored BMW DDS in memory catches cross-model payload leakage;
the purchased Lacetti/BMW base maps happen to be byte-identical, so equality
alone would hide that defect. Source files are never modified by this control.
STK's existing frame refusal and unrelated material assignment are preserved.

The exact consumer regression and combined-feature all-target Clippy pass
(local/graphics/tread-per-model01/check02): one test, no renderer/window/GPU.
This exercises actual CPU consumers, not the complete setup/spawn/render queues
or visible shader contribution. Representative rendered acceptance remains open.

### Saved basis and sampler qualifications

The exact saved non-paint car.fx pixel program has now been disassembled for the
selected Lacetti primary pass. Its tangent-space decode normalizes the decoded
sample, sums the independently transformed T/B/N vectors, then uses that result
in lighting without an intervening normalization. This is saved-pass evidence,
not a live pass observation or a BMW/STK shader association. Normalized Bevy PBR
input remains an explicit adaptation. See private source-contract52 in
local/handoff/drafts/tread-full-basis51/.

A bounded CPU comparison53 samples only36/4/27 distinct base-mip texels for
Lacetti/BMW/STK at source vertex UVs. BMW's720UV occurrences lie outside0..1;
the declared clamp sampler reaches only four BMW edge texels. Its small numeric
delta cannot establish general filter or visual accuracy. The source helper
still refuses all four STK draws; its orthonormal comparison is counterfactual.
Original GRID sampler addressing remains unproved. Current engine setup uses
ClampToEdge with linear filters; that configuration is not an original-state
capture. Raw results and prior incorrect UV/sign prose are preserved with
transparent corrections in the private comparison53/admission50 packets.

### Mixed-field runtime integration

A bounded four-slot/three-model runtime reaches tick300 and exits0 on Vulkan
RTX4070. Exact linear tread uploads are independently active for Lacetti/BMW;
STK retains its four-draw numeric readiness refusal. The final PNG decodes at
1280x720 and the scene is coherent. This uses ordinary stock normals with the
new full-basis diagnostic disabled. Other wheels are not close in that view;
there is no per-wheel appearance, fullbasis GPU or all-track rendering claim.
The artifact includes G353 and separate default-off G357 source; see G353's
exact source/artifact/failed-preflight/independent-review provenance rather
than treating it as an isolated-parent executable or a performance benchmark.
