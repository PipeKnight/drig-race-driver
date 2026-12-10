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

#### Le Mans daylight at 260.957 km/h

The [F1269 frame](../log/F1269.md) supplies the original 1280×1024
presented image and its Day, pre-Type2 RGB10 and Type2 merge stores.
For comparing a vehicle in the colour scene, use the actual colour
pass's skin palette, not the model matrix used to join the shadow pass
to telemetry. The two origins differ by **2.0126 m** on this frame.
The corrected pose and the same **52°** vertical projection line up the
car and the background. The port's upright camera omits **0.0306°** of
source roll. The camera's world transform is unchanged; its eye bearing
from the colour-body rear is **40.899°**. The previously reported
**58.920°** is relative to the shadow c226 origin.

The trace joins 18 shadow and colour draws by the bound position and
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
on tread, **17.64** on the disc and **2.88** on the road. Day visibility
red differs by **29.14 / 10.83 / 92.18 / 142.79 / 1.85** codes in those
same regions. The differences are already present in Day and pre-Type2,
but their size does not establish a Day sampler bug: this port
fixture registers the colour palette, while the original Day pass
draws its own shadow geometry and uses its own light state.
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
