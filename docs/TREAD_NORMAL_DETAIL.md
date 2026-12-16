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

#### Which wheel pixels reach the display-code ceiling?

Four offline replays of the two daytime dirt pairs isolated diffuse,
cube, metallic tint, highlight and emission in the **port**. The probe
publishes the unbounded sum in the existing FP16 target, once intact
and once without each term. Zero and one controls identify its coverage
and measure the affine post-lighting transform. Original and restored
pre-Type2 stores match the saved RGB10 bytes in all four cases. For the
rim, the maximum difference between the sum of recovered terms and the
intact output is 0.00155 in code space. The alternate shader covers all
rim and sidewall samples and none of the road controls. The tread and
brake disc use other variants and are excluded from this measurement.

The table requires at least one full-scale RGB10 channel and a recovered
unbounded maximum above 1.002. A knockout counts as recovery only below
0.998. The uncertainty band avoids classifying values near the FP16
rounding boundary.

| Rim | Covered | Above ceiling | Diffuse alone above ceiling | Recovered without cube |
|---|---:|---:|---:|---:|
| LOD1 clean | 6,911 | 2,727 | 2,615 | 98 |
| LOD1 dirt | 6,911 | 2,606 | 2,522 | 71 |
| LOD0 clean | 6,945 | 2,465 | 2,357 | 87 |
| LOD0 dirt | 6,945 | 2,345 | 2,255 | 82 |

This is not a count of errors. On the F1311 same-triangle LOD1 cohort
with the recorded dirt level, the reference reaches full scale on
**2,492/6,669** rim samples, the port on **2,501**, both on **2,233**.
Only **16/268** port-only full-scale samples drop below 0.998 when the
cube term is removed. There are also **259** reference-only samples.
The difference is spatial; the counts do not support dimming the rim.

On the sidewall the counts are **121/2,530** reference, **251** port,
**107** both. Removing the highlight brings **115/144** port-only
full-scale samples below 0.998. The cube contributes to none of these
pixels. The two dirty same-triangle MAEs are **13.366/19.937 RGB8**
(rim/sidewall). All retained sample separations exceed **0.52 px**.
The next comparison should align the raster centres and check normal,
packed mask and shadow inputs before changing a material coefficient.

Restricting the estimate to four reference neighbours that all share the
same reconstructed triangle and have confirmed final draw ownership leaves
2,062 rim and 1,241 sidewall samples. With the recorded dirt, interpolation
within that face changes MAE from 10.252 to 8.981 and 20.876 to 17.578
respectively. On the smooth subset (four-tap span at most ten display
codes in each channel), the corresponding estimates are 2.938 and 2.959.
Neither smooth subset has a port ceiling hit with all four reference
samples below 254.5. These are interpolated estimates, not new draws.

An independent replay then shifted perspective-correct UVs, normal and
view vector in the saved port fragment, leaving coverage, depth and Day
untouched. The following comparisons use the actual equal-coordinate
RGB10 stores, without interpolating the reference. The same-face columns
also require matching reconstructed triangle and reference draw ownership.

| Sampling offset, both axes | Rim (6,911) | Same face (4,252) | Sidewall (2,545) | Same face (1,938) |
|---|---:|---:|---:|---:|
| Zero | 28.877 | 12.359 | 15.568 | 16.273 |
| −0.5 px | 25.463 | 9.595 | 15.158 | 16.086 |
| −0.25 px | 27.184 | 10.798 | 14.559 | 15.460 |
| +0.5 px | 33.373 | 17.051 | 20.438 | 20.659 |

Shifting only UVs by −0.5 px gives rim MAE 26.666; only the normal
gives 27.884; only the view vector gives 28.878. The combined half-pixel
shift reduces the rim's port-only ceiling count from 532 to 419 but
increases the sidewall's from 122 to 131. This rejects a blanket fragment
offset as a complete fix. The trial does not align the raster coverage
of thin spokes or correct the remaining camera roll.

The geometry-only control keeps the actual pose and derives a 0.030646°
roll from the recorded image-up vector. Counts below require the same
frontmost triangle and a verified reference writer at that pixel.

| CPU projection | Rim (of 6,910 verified) | Sidewall (of 2,545) | Median sample distance, rim / sidewall (px) |
|---|---:|---:|---:|
| Current | 4,252 | 1,938 | 0.811 / 0.798 |
| Roll only | 4,589 | 2,040 | 0.701 / 0.701 |
| Integer centre only | 6,335 | 2,418 | 0.147 / 0.151 |
| Both | 6,883 | 2,538 | 0.007 / 0.008 |

The 2,647 rim pixels newly matched by both corrections account for
73.3% of the *existing* dirty rim absolute RGB error. On the sidewall,
79.4% of error is in the 1,932 pixels that keep the same face across
both projections. These are error partitions, not predicted reductions.
A GPU test must change coverage and depth together: moving only the
transparent finish would test it against a different opaque surface.

The first GPU coverage experiment on the same saved LOD1 frame matched
the wheel section by index offset, base vertex and depth target. It
updated the depth prepass, opaque draw and finish together. The latter
two use byte-identical vertex code but separate shader resources.
Identity and restore reproduced Day, HDR and RGB10 exactly. Before
Type2 the rim MAE was **28.877 / 14.002 / 24.738 / 13.418** for the
unaltered / integer-centred / rolled / combined versions. On the 4,020
rim pixels where Day was identical across every arm, the combined
change still reduced MAE from 29.67 to 12.48. The sidewall's combined
error was **15.382** against **15.568** originally.

The shader resources also serve other geometry. The combined experiment
changed 12,942 Day pixels and 12,436 body-paint pixels, increasing paint
MAE from 6.40 to 10.40. The disc, tread and road control did not change.
This rejects a general replacement of these vertex programs; it does not
isolate a wheel-only correction.

The follow-up separates the three vertex shader resources by ID, and
selects the instance index for each of the two rims and two sidewalls
in **12** draws. The opaque and finish shaders have different indices
even where their bytes are identical. On this stream the combined
change moves **5,825/6,911** rim and **2,381/2,545** sidewall samples,
with **zero** changes on body paint, tread, disc, all three exhaust
surfaces, both arch controls and the road. Day changes on **4,858**
pixels. Rim RGB8 MAE falls from **28.877 to 13.419** and extra
full-scale samples from **532 to 302**. Sidewall MAE falls only from
**15.568 to 15.382**, with **122 to 124** extra full-scale samples.
On the 2,183 sidewall pixels with identical Day in all projection arms
the change is **16.417 to 16.389**. This is a fixed-pose diagnostic,
not a per-wheel camera adjustment in the renderer.

#### Separating sidewall shape from lighting

Ten fragment probes in `local/lighting-integration02/vertex-terms01`
measure the inputs after the same section-scoped alignment. The earlier
all-white reference result used the wrong vertical orientation for Day.
In image space the four-neighbour footprint is fully white at **5,185 of
6,911** rim and **1,298 of 2,545** sidewall samples. These are footprint
counts, not the exact number of white shader reads. The port reads below
one at 4,863 and 1,456 samples.
Forcing white lowers rim MAE to 11.255 but increases excess full-scale
pixels from 302 to 384 and increases sidewall error to 15.479. This
rejects overriding Day. It does not explain the separate shadow mismatch.

The rim's median normal/UV distances to the original triangles are
0.000420/0.000273. On the sidewall they are 0.049903/0.004330. Repeating
the two rounds of circular refinement in the CPU projection brings the
sidewall residual against the measured GPU values to **0.000493/0.000239**.
Moving the positions alone explains the UV change, but leaves 0.013089
median normal error. The parent triangle changes at 560 of 2,545 samples.
The earlier same-face counts describe the unrefined mesh only.

For a controlled alternative, keep the full rounded tread and subdivide
only wall edges shared with its boundary. Two rounds split a triangle
on that edge into four instead of sixteen, leaving all other wall facets
intact. Match both endpoints in either order on the same model, wheel and
joint. In 44 high-detail packages 330 of 338 paired sections have a match
within one micrometre, **20,400** edges in total. No triangle matches
twice. The eight unmatched pairs and 15 single sections need the existing
fallback. A percentage of the maximum radius is not a seam test.

Repeating the census with **open tread edges only** gives the same
20,400 high-detail matches. All eight disjoint pairs belong to `390`;
the 15 unpaired sections are distinct cases. Reconstructing the two
rounds in float32 preserves the orientation of every split face. On
the 330 matching walls this gives **137,888** triangles instead of
1,227,008 under full subdivision, retaining 56,288 original interior
facets. The largest distance between corresponding tread and wall
quarter points is **0.395 µm**. The low-detail packages contain 190
matches in 194 pairs (6,768 edges, maximum gap 0.560 µm) and 342
single sections. The separately loaded LOD2–5 meshes do not currently
undergo circular subdivision. This check is geometric; it cannot
establish that a moving, lit wheel is visually free of seams.

Both LOD1 wall vertex buffers agree with all 120 source positions. The
saved index buffers match both rounds of subdivision exactly. In replay,
collapse redundant triangles in depth, opaque and finish together; verify
the exact list of 305 surviving oriented triangles per wheel. The table
compares pre-Type2 RGB8 MAE against the same saved frame.

| Sample | Count | Full refinement | Rounded seam |
|---|---:|---:|---:|
| Unadjusted, both walls | 2,545 | 15.568 | 11.691 |
| Unadjusted, smaller wheel | 357 | 15.617 | 18.161 |
| Unadjusted, larger wheel | 2,188 | 15.560 | 10.635 |
| Unadjusted, Day identical | 2,459 | 15.717 | 11.791 |
| Aligned, both walls | 2,545 | 15.382 | 2.208 |
| Aligned, smaller wheel | 357 | 11.399 | 0.826 |
| Aligned, larger wheel | 2,188 | 16.032 | 2.434 |

Unadjusted extra/missing full-scale samples change **122/7 → 26/25**;
aligned **124/5 → 8/3**. The smaller wheel's unadjusted regression is
real at those screen coordinates. In a separate comparison against four
neighbouring reference taps with the same original face and draw owner,
error falls from 10.069 to 3.675 on 134 smaller-wheel samples and
18.487 to 4.624 on 1,107 larger-wheel samples. The registration is a
diagnostic, not a way to discard the screen-space regression. See
`vertex-ab07-shoulder-sections/{scores.json,registered.png}`. This
experiment neither changes projection defaults nor tests moving tyres.

On the LOD0 rest-pose control, two 2,680-vertex sidewalls give 540
surviving triangles each instead of 4,800. Both wheels change
(210/212 and 1,409/1,450 samples); 1,619/1,662 in total, between-arm
MAE 4.277, full-scale samples 124 → 92. None of the other ten masks
changes. This is a second topology check, not a second reference pose.
See `vertex-ab09-shoulder-lod0-sections`.

#### Spatial Day registration and narrow occluders

The saved Day target at 50478933 is vertically reversed relative to the
colour frame at 50482131. Compare **Day red at [1023−y,x]** (BGRA byte
2) with the port at [y,x]. Keep the RGB10, merge and final stores in
their original row order. For the unmodified port the full-image Day
MAE in 8-bit codes is 41.397 raw, 42.477 flipped in X, **7.051 flipped
in Y**, 38.699 flipped on both axes. Outside the eleven masks alone the
corresponding errors are 42.204, 43.794, **6.660**, 39.171. This
establishes orientation, not a subpixel sampler offset. The six old
individual wheel witnesses are white under either orientation. Use
`day-spatial01/scores.json` and the `scores-spatial.json` files in
`vertex-terms01` and `vertex-day-controls{01,-caster02}` instead of
their earlier raw-row Day comparisons. RGB10 colour errors are unaffected.

The shadow at the larger wheel comes from a near-world depth submission,
not the rim material. At event 7575, indexed positions and all ten
texture levels match the same LOD1 facade section. The reference near
draw 50478405 has the same 324 vertices / 162 triangles and shares its
vertex and index buffers with far draw 50477570. The near transform maps
the section within 0.006 fine texel per axis of the port; the expected
0.4 m receiver bias accounts for the depth offset to within 0.5 mm.
This is a projection check, not a byte comparison of the reference buffers.
Of 3,383 depth writes by the port draw, omitting it changes 2,915 final
near texels and none on the car or far layers. Removing the opaque bypass
changes none. Omitting the caster raises paint Day error from 10.300 to
16.496 and paint RGB8 error from 6.405 to 7.03. Do not remove the caster.

The continuous light-space fit has the same centre at 1024 and 2048.
With integer raster centres the 1024 grid therefore uses every second
texel from zero on each axis, without rounding the world origin. In a
CPU projection of this single section, potential occluded rim taps drop
from 2,156 to 62 on the coarser grid. This does not predict final colour
on its own. The separate GPU test below changes the comparison lattice
on the stored 2048 map; it does not rerasterize the atlas at 1024.

| Mask | Reference dim / total | Day MAE 2048 | Day MAE nested | Before Type2, 2048 → nested |
|---|---:|---:|---:|---:|
| Sidewall | 1,103 / 2,545 | 9.726 | 3.139 | 15.568 → 15.112 |
| Rim | 1,319 / 6,911 | 20.960 | 4.117 | 28.877 → 26.450 |
| Tread | 1,693 / 1,856 | 11.351 | 11.125 | 0.962 → 0.941 |
| Brake disc | 117 / 117 | 13.137 | 13.017 | 17.966 → 17.975 |
| Paint | 57,060 / 111,729 | 10.300 | 6.816 | 6.405 → 6.110 |

`vertex-grid01` crosses four mesh/projection controls, two lattices
and point vs four-tap linear Day reads. All 16 combinations have actual
Day, RGB10, linear FP16 merge and final screenshot transfer bytes, plus
exact baseline and restore controls. The linear arm uses the projected
scenery footprint as a diagnostic. At the original projection it raises
nested rim error to 26.558 and excess full-scale pixels from 587 to 597.
The point-read nested grid reduces missing rim clips from 531 to 339,
but raises excess clips from 532 to 587. Paint excess clips fall from
2,142 to 1,733. The road control gains 0.86 Day error on the nested
grid while its final RGB8 error stays 1.671.

Keeping point reads and combining the nested grid with the rounded
seam reduces sidewall pre-Type2/merge/final MAE from
**15.568/14.384/14.389 to 11.306/9.807/9.807**. The smaller sidewall
still regresses at fixed coordinates (final 9.687 → 10.357). The
separate section-aligned diagnostic gives 1.568 before Type2 for
both walls and 0.826 for the smaller. Do not bake that alignment into
the camera. These are stationary port replays; wheel blur and the
time history of the moving reference remain independent variables.
See `vertex-grid01/{registered.png,aligned.png,scores.json}`. The rows
of each panel are Day, scene, merge and final. No global shader, mesh
or shadow-quality default is justified by this frame alone.

#### Sampling the wheel shadow at gradients

The six earlier samples were white. The expanded check adds 256
nonuniform points per role, alternating fitting and validation indices.
At every point the selected draw changes the stored colour and that
colour survives to the pre-Type2 store. The duplicate draw **failed**
the RGB10 check at 48 rim and 19 wall points (maximum deviations 922
and 53 codes). The six old witnesses repeat exactly. The final image
also differs by one code at 11 pixels outside all eleven masks.
Consequently this is a sampling diagnostic, not a verified colour replay.

After flipping the reference Day rows as above, the measured red
samples are consistent with bilinear reads at **(x + 0.4, y − 1.4)**.
For both roles the unconstrained fits on all 128 training points give
(0.3984375, −1.3984375) on a 1/256 grid. On the disjoint RGB-valid
validation points the following are absolute errors in Day codes:

| Read on the flipped reference | Rim (105), mean / max | Wall (119), mean / max |
|---|---:|---:|
| Integer centre | 18.341 / 121.257 | 5.066 / 18.907 |
| (+0.4, +0.4) | 18.879 / 136.457 | 4.890 / 25.600 |
| (+0.4, −0.4) | 10.391 / 76.697 | 3.324 / 12.935 |
| (+0.4, −1.4) | **0.033 / 0.197** | **0.012 / 0.045** |

This offset is relative to the **stored reference**, not the port's
depth raster. In `vertex-grid-phase01` the same 105/119 points on the
port's section-aligned nested grid with the rounded seam have Day MAE
9.820/3.308 at integer centres, **4.009/0.689** at (+0.4, −0.4), and
11.479/3.651 at (+0.4, −1.4). Without section alignment, moving from
integer to (+0.4, −0.4) changes nested rim error from 26.450 to 26.466
before Type2 and from 22.612 to 22.706 at final. Copying the reference
offset directly gives 26.534 and 22.720. Reject a global offset. The
producer and receiver need separate registration.

`phase-comparison.png` uses pairs of pre-Type2 and final rows. From top
to bottom: nested grid, nested grid with seam, and the same with
section-only alignment. `day-gradient01/diagnostic-phase.json` records
the failed controls and the independent sample split. The port replay's
26 arms include original and restore. All point arms reproduce their
four earlier stores exactly; changing only sampling leaves Day intact.

#### Wheel coverage and motion at 260.957 km/h

The original colour and depth targets are **2× MSAA**, quality 0
(calls 1554/1556). The diagnostic duplicate draw uses a private,
single-sample depth buffer. The non-MSAA staging description applies
after resolve. A single-sample shader value need not equal the resolved
colour at a spoke or at the boundary between two tyre triangles.

With the same colour pose and palette, compare triangle ownership at
the centre and at ±(0.25, 0.25) pixels. This predicts split coverage at
46 of the 48 rim failures and 18 of the 19 sidewall failures. Reversing
one diagonal gives 27 and 15. The remaining nominal outliers are rim
(660,744), (650,736) and wall (696,747). The unmodified replay still
fails its original test.

Requiring the same triangle for all three positions and their corner
perturbations through 1/16 pixel leaves 3,927 rim and 1,833 sidewall
pixels. This is a geometric sensitivity check, not a measured hardware
error bound. It uses no RGB threshold for inclusion. Of the gradient
probes retained this way, **none** differs by more than one RGB10 code.
On the 83/97 held-out interior rim/wall probes, the reference Day phase
above has mean errors 0.029/0.012 and maxima 0.197/0.045 codes.
With registration, the nested shadow grid and linear sampling, rim
MAE before Type2 is **0.544** in the interior but **27.148** at split
pixels; 331 excess ceiling hits are split, six are in the interior.
The rest of the footprint is neither class. Lowering the whole lobe
would darken correctly shaded spokes.

Swig is a second, independent source of error. Port draw 14660 actually
uses `swig_live`, but the registered pose is stationary. Maximum motion
is 0.0456 pixels in the frame and 0.0133/0.0136 on the rim/wall.
The source and port alpha partitions agree at all 126,123 mask samples.
Replaying the port's own RGB10 input, signed RG16F vectors and gain
0.990234375 reproduces its Swig store within one code except for two
samples (at most two codes). The port merge reconstruction has MAE
0.0324 RGB8 over the measured masks and wheel crops.

Stock offline replay reproduces the saved scene, merge and final PNGs
exactly, including the small region where the duplicate-draw run
differs. The FP16 velocity and exposure **PNG exports are lossy**.
For a sensitivity test, invert the sRGB transfer on the exported RG
channels and map them from [0,1] to [−1,1]. Fit just one effective gain
on 6,000 non-mask samples. At 1.010, predicted Swig MAE on 6,000
different non-mask samples is 0.271 RGB8 (seven pixels above two codes).
On the original scene, zero versus estimated motion gives 26.731 versus
0.329 on the rim, 11.924 versus 0.311 on the sidewall. Inverting Y
alone gives 14.567 and 11.962. The gain is an estimate, not the value
of the FP16 exposure texel.

The following comparisons hold the **port** gain, bloom history, pose
and material inputs fixed. They change only the indicated inputs to
a CPU reconstruction, measuring merge MAE against the moving reference
in RGB8. The two wheels are separated at x=530.

| Port inputs | Small wall | Large wall | Small rim | Large rim |
|---|---:|---:|---:|---:|
| Zero vectors | 9.707 | 15.160 | 25.625 | 23.490 |
| Estimated vectors | 7.256 | 12.810 | 15.044 | 12.284 |
| + shoulder seam | 9.115 | 5.818 | 15.045 | 12.294 |
| + nested shadow | 9.115 | 5.242 | 15.045 | 10.191 |
| + wheel-only registration control | 0.755 | 4.350 | 5.197 | 3.870 |

Motion alone reduces aggregate rim merge error from 24.014 to 12.962.
It does **not** eliminate the small-sidewall regression from the seam
change. The last row is a registration control, not a camera fix.
`post-frame01/split.png` shows the actual reference and stationary port
merge first, then the four estimated-motion cases. A moving port render
with verified camera and wheel history is still required.

#### Camera, rigid motion and joint rotation

The saved pose at 260.957 km/h gives a separate way to predict vectors
without using the motion PNG as input. Unproject the retained port depth,
assign wheel samples to the nearest corresponding world-space joint, and
transform to the previous model and camera. For each rotating joint apply
the candidate local X rotation before changing the body transform. The
opposite-sign control keeps both cameras and the body motion unchanged.
The other seven masks have identical predictions in both spin cases.

These are **CPU Swig errors on the reference scene**, in RGB8, with the
same estimated gain 1.010. The selected spin is a hypothesis from the
recorded joint values, not a change to physics or a common wheel speed.

| Surface | Pixels | No motion | Camera + body | With local spin | Reverse spin |
|---|---:|---:|---:|---:|---:|
| Sidewall | 2,545 | 11.924 | 6.311 | 0.495 | 5.618 |
| Tread | 1,856 | 0.496 | 0.381 | 0.258 | 0.422 |
| Rim | 6,911 | 26.731 | 20.473 | 1.429 | 17.425 |
| Brake disc | 117 | 12.987 | 5.696 | 0.919 | 7.345 |
| Paint | 111,729 | 2.800 | 0.246 | 0.246 | 0.246 |

With the original port depth, **364** rim predictions miss the decoded
vector by over one pixel. Of these, 362 are where the original port view
and reference would sample different triangles, one where they agree,
and one outside verified reference coverage. The split-sample estimate
accounts for only 191. On the 6,910 verified points, holding the motion
model fixed and changing only the positions from which it is evaluated:

| Position source | Over 1 px | Median / p95 vector error, px | Swig MAE |
|---|---:|---:|---:|
| Captured port depth | 363 | 0.186 / 1.153 | 1.423 |
| Projected rim, original port camera | 361 | 0.186 / 1.139 | 1.418 |
| Measured camera up only | 299 | 0.166 / 0.706 | 1.247 |
| Measured up and integer pixel centres | 21 | 0.051 / 0.102 | 0.347 |
| Reference view-projection matrix | 20 | 0.051 / 0.101 | 0.346 |

This projects the rim alone. It does not account for occlusion by other
parts or establish exact hardware sample locations. Even the last row
has a 14.94 px worst case. Verify a matched pair through the renderer's
actual previous-view and previous-mesh paths before drawing conclusions
about the brightness of moving spokes.

#### Separate the door number from the paint response

The reference Lacetti at 260.957 km/h carries `01`; the earlier stationary
comparison left the door blank. The reference diffuse texture shares
257,542 of 262,144 BC1 blocks with the high-detail `livery_00`. The
decoded RGB8 MAE is 2.03, versus 37.61 for the next closest livery.
This identifies the base livery, not the exact number composition.

In the retained stationary render, the door rectangle (x 425–477,
y 630–710) contributes 4,293 of the 111,729 paint pixels. Its pre-Type2
and merge errors are 37.289 and 30.128 RGB8, versus 5.171 and 4.274 on
the 107,436 other pixels. Keep the full-mask errors (6.405 and 5.267)
alongside the split. These differences do not measure the effect of
adding the number. For that, use the same registered view with and
without `--race-number 01`, and keep the number fixed when changing
camera and wheel history. The scorer reproduced the legacy Swig and
merge with MAE 0.022828 RGB10 and 0.032003 RGB8, respectively, and no
errors above two codes. See `local/lighting-integration03/paired-scorer02/`.

#### Moving Lacetti: wheel history, paint and tyre geometry

The 260.957 km/h comparison now uses two consecutive renderer frames.
Both frames publish 85 car sections, four per wheel. Four sampled rim
and sidewall draws agree with the requested current and previous joint
matrices within 0.000063 per component. The number control changes door
pre-Type2 MAE from 39.159 to 6.318; outside the door it changes from
6.324 to 6.277. Keep `01` on for all motion comparisons.

The original whole-frame gate **failed**. Even with the same current
pose and identical three shadow atlas layers, changing the previous
camera changes 7,489 Day and 105,538 pre-Type2 pixels in the background.
None intersects the 21 supports expanded by seven pixels. The following
four cases share the **same moving camera history**, identical Day,
pre-Type2 and gain, and distinct motion and bloom history. These are
measured merge MAEs in RGB8 units, not a reconstruction:

| Region | Camera only | Rigid car | With spin | Reverse spin |
|---|---:|---:|---:|---:|
| Near rim | 21.103 | 15.228 | 7.021 | 16.046 |
| Far rim | 20.799 | 15.328 | 5.282 | 8.082 |
| Sidewall | 13.729 | 12.937 | 12.280 | 12.817 |
| Tread | 2.917 | 1.433 | 1.436 | 1.407 |
| Disc | 9.568 | 5.678 | 5.098 | 6.558 |

The tree-facing compute pass (event 396) and grass draws (9396, 9500)
both received the **previous** camera in the camera-only capture. Their
right and up vectors agree with that pose, and the eye is 2.035 m behind
the current eye. In the stationary capture both use the current view.
Of 138,232 changed depth pixels, 99,920 also change scene colour.
The capture publishes two poses in Update. Its ordering relative to
these two readers needs a separate check from driving and replay.

Stock d3dretrace 14.0 produced `PX` floats at calls 50477194 and
50482340. Every value round-trips through FP16 and reproduces the
preview PNG after the display transfer. The reference gain is **1.009765625**,
versus **0.990234375** in the port. The colour stages came back as
`P6` RGB8, so these readbacks cannot establish single RGB10 codes.
Against the float vectors, spin's median shutter errors in pixels are
0.0250 rim, 0.0266 sidewall, 0.0209 tread and 0.1465 disc. There are
27 rim errors over one pixel and none in the other three regions.
All 27 fall on split geometry in the isolated rim projection. For all
20 that the CPU centre model also misses, one of the two diagonal
owners gives error at most 0.060 px. Choosing the positive lane alone
still misses one and introduces 131 new errors. This is a geometric
control, not a measurement of hardware sample ownership. For the other
seven errors, the negative diagonal owner predicts the measured **port**
vector within 0.053 px. The input for a hardware check is the post-vertex
geometry and depth of draws 3228 and 3239, not a global wheel offset.

Two independent replays of the **spin** capture restore the baseline
byte for byte and preserve the bound gain:

* With the registered camera already shifted, bypassing the five extra
  paint interpolant shifts reduces pre-Type2 error on the door
  6.318 → 1.610, the rest of the paint 6.277 → 2.697 and the painted arch
  6.050 → 1.030. Exhaust outer/lip/liner go from 10.811/10.857/6.751 to
  11.079/8.030/4.176. All four wheel regions are unchanged before Type2.
* Retain the rounded tread boundary but restore the original inner wall
  facets in motion, base and finish. Near/far sidewall error falls from
  16.133/11.599 to 2.881/1.032 before Type2 and from 12.866/8.689 to
  3.632/1.344 at merge. Wall Day is slightly worse (9.717 → 9.774),
  as are rim and disc at merge (6.594 → 6.663 and 5.098 → 5.213).
  Unlike the earlier stationary case, the far wheel improves. This
  qualifies the replay on this pose, not a general mesh default.

Evidence: `local/lighting-integration01/paired-display01/paired/scores.json`
and `local/lighting-integration03/` under `paired-groups01`, `paired-native01`,
`paired-lanes01`, `paired-vector01`, `paired-facing01`, `paired-paint01`
and `paired-seam01`.

#### Separating visible rim edges from lighting in motion

The moving **spin** frame has 6,911 rim pixels. Compare the centre
triangle with both predicted diagonal owners after 1/256-pixel snapping.
For a different triangle, require at least two matching world-space
vertices to call it an adjoining face. Test continuity at those vertices
with the saved normals and UV0. These classes do not use the RGB error.

| Class | Pixels | Pre-Type2 MAE (RGB8 scale) | Share of total absolute error |
|---|---:|---:|---:|
| Same triangle | 4,542 | 5.660 | 27.54% |
| Continuous edge | 1,145 | 4.479 | 5.49% |
| Position edge, discontinuous normal or UV | 505 | 52.450 | 28.38% |
| At least one non-adjoining face | 718 | 50.009 | 38.47% |
| Unconfirmed centre | 1 | 115.244 | 0.12% |

The 1,223 discontinuous or non-adjoining pixels account for 272 of
311 extra peak pixels (at least one channel at full scale) but only 28
of 217 missing peaks. The same-triangle group accounts for 168 missing
peaks, 166 of them on the near wheel. Its far/near pre-Type2 MAE is
0.891/6.935. Across both wheels the same-triangle error is 1.153 on
1,076 pixels with both Day values fully lit, versus 7.060 elsewhere.
Here the comparison uses the port point read and the earlier fitted
native (+0.4, −1.4) diagnostic footprint. This association does not by
itself establish which shadow producer or lookup is responsible.

To check how errors survive motion blur, partition the input into same
triangle, continuous edge, other edge and the rest of the image. Substitute
reference RGB on each of the 16 subsets in a CPU replay, holding alpha,
motion, gain and bloom history fixed. Average the marginal reduction in
absolute error over all substitution orders. The CPU control reproduces
the GPU on the four merge inputs to 0.116 RGB10 codes on average, and
merge itself to 0.068 RGB8. The projected regions describe input pixels;
the measurement is over the entire output rim of each wheel.

| Merge MAE | Baseline | All RGB replaced | Same triangle reduction | Continuous | Other edge | Rest |
|---|---:|---:|---:|---:|---:|---:|
| Far | 5.276 | 1.377 | 0.109 | 0.077 | 3.570 | 0.142 |
| Near | 7.002 | 2.419 | 2.568 | 0.407 | 1.483 | 0.125 |

This is a sensitivity test, not a rendered improvement. Reference alpha
alone moves the combined merge result only from 6.578 to 6.566.
Use independent opaque depths and an explicit finish-write mask to
test coverage; test the Day footprint separately. Keep the primary
depth and velocity, and reject pixels covered by a later layer. The
registered camera already supplies the half-pixel translation.

Evidence: `local/lighting-integration03/paired-rim-budget01/{scores.json,rim-ru.png}`.

#### Day sampling on the rotating wheels

The original Day store needs a vertical flip relative to colour. Its
fitted read is (+0.4, −1.4) **after** that flip. Reusing the offset on
the port assumes that the two shadow passes produce the same rows.
Test that assumption against the original observer's odd-numbered
samples after removing the three anchors and samples with RGB errors
over two codes. The fitted reference agrees with these observed reads
within 0.2 of a code. The port results below are CPU reads of the
captured Day channel, in 0–255 visibility codes, not colour errors.

| Support | Point | (+0.4, −1.4) | (+0.4, −0.4) |
|---|---:|---:|---:|
| Rim, 105 held samples | 17.584 | 19.394 | 14.566 |
| Sidewall, 119 held samples | 9.752 | 10.429 | 9.054 |
| Sidewall, same samples after shoulder change | 9.887 | 10.469 | 9.161 |

Over 3,584 near rim pixels predicted to have a single face, the error
against the fitted reference is 26.914, 27.136 and 25.748 respectively.
For 158 of the 166 missing highlights in this group the point read
is more than 16 codes darker than the reference. The small change in
mean error motivates varying the near shadow grid separately from
the receiver. It does not justify changing the shared Day filter.

`local/lighting-integration03/paired-day-samples01/{scores.json,day-ru.png}`
uses 29 fixed supports in both the spin and shoulder captures. The
snapped topology has 524 split and 2,021 same-face sidewall pixels;
the unsnapped prediction has one fewer split. The unconfirmed rim
pixel is in neither class.

The recorded moving frame also permits an independent GPU test of
the rim/sidewall material's Day read. The four inputs below share Day,
velocity and exposure. Point and identity reproduce the captured frame.
The last row forces full visibility to test sensitivity, not as a fix.

| Read | Near same-face rim pre | All rim pre / final | Sidewall pre / final | Recovered / newly lost near highlights |
|---|---:|---:|---:|---:|
| Point | 6.935 | 13.507 / 6.579 | 15.497 / 12.289 | 0 / 0 |
| (+0.4, −0.4) | 6.651 | 13.294 / 6.525 | 15.479 / 12.295 | 20 / 19 |
| (+0.4, −1.4) | 7.034 | 13.531 / 6.699 | 15.482 / 12.257 | 40 / 47 |
| Full visibility | 3.080 | 11.431 / 4.335 | 15.623 / 12.466 | 166 / 0 |

Full visibility also introduces 20 extra near same-face highlights,
61 on the split rim and nine on the sidewall. The smaller offset
recovers only one net near highlight. Neither result supports removing
shadows or tuning global brightness. Tread, disc, paint, three exhaust
surfaces, both arches and road controls show no change before Type2.
`local/lighting-integration03/paired-day-response01/{scores.json,receiver-ru.png}`
uses the retained receiver arms of `paired-day-grid01`. Its interrupted
producer comparison does not establish restoration or a better shadow grid.

#### Joint moving wheel and shadow comparison

On the same spinning view, compare shoulder geometry and a single
paint offset with and without the nested 1024 near-world comparison
grid in the existing 2048 map. The final column also changes the
rim/sidewall Day read to (+0.4, −0.4). These are GPU replays of the
same capture, with matching baseline and restore, constant gain
0.990234375 and identical velocity across all shoulder variants.
The paint change removes a second shift on the already registered
view. It does not justify removing the shift on ordinary views.

| RGB MAE, pre-Type2 / final | Before | Shoulder + paint | Add grid | Also change read |
|---|---:|---:|---:|---:|
| Small sidewall | 11.599 / 8.701 | 1.032 / 1.328 | 1.032 / 1.328 | 1.032 / 1.343 |
| Large sidewall | 16.133 / 12.875 | 2.881 / 3.627 | 2.293 / 2.796 | 2.247 / 2.771 |
| Rim | 13.507 / 6.579 | 13.507 / 6.648 | 10.628 / 3.980 | 10.402 / 3.961 |
| Tread | 0.892 / 1.434 | 0.892 / 1.357 | 0.882 / 1.360 | 0.882 / 1.360 |
| Brake disc | 17.480 / 5.100 | 17.480 / 5.214 | 17.427 / 5.199 | 17.427 / 5.222 |
| Body paint | 6.279 / 8.767 | 2.655 / 6.802 | 2.310 / 6.597 | 2.310 / 6.597 |
| Road control | 0.757 / 1.127 | 0.757 / 1.127 | 0.880 / 1.363 | 0.880 / 1.363 |

With the grid alone added to shoulder and paint, 155 of 166 missing
same-face near highlights return with no new losses. With the new
read as well, 165 return and two other highlights disappear. Both
cases add 13 false maxima there. Of the 339 extra maxima on split
rim pixels in the final variant, 313 have a predicted visibility
error under one code. Normal/UV seams and disjoint faces alone
account for 86.9% of remaining pre-Type2 rim error. They require a
coverage test, not another gain adjustment.

On the 2,288-pixel road control the baseline and reference Day are
uniformly 255; the grid darkens 309 pixels. On the separate 19,326
marking pixels, merge MAE improves from 2.322 to 1.397. Treat the
road regression and brake disc as open. In the full pre-Type2 image
the independent paint and shoulder changes overlap at seven pixels;
28 other pixels differ from a simple splice. None of those pixels
intersect the 29 measurement masks. Evidence:
`local/lighting-integration03/paired-joint01/{verification.json,scores.json,budget.json,combined-ru.png}`.

#### Separating grid, geometry and road receiver effects

`paired-day-grid02` finishes the producer check with the original rotating
geometry. Baseline, point, identity and restore agree across all seven
outputs. Only the producer controls change Day; nested point and both
nested reads have the same Day. Velocity is identical throughout. Among
the 29 masks the held rim/sidewall visibility errors are 17.584/9.752
initially, 9.806/2.821 on the nested grid, 4.053/0.124 with the registered
read and 11.509/3.257 with the flipped read. Rim final MAE falls from
6.579 to 3.933 without mesh changes, but sidewall MAE only falls from
12.289 to 11.512. Removing car shadows raises brake-disc final MAE
from 5.100 to 21.342. The grid alone reproduces the road regression.

`paired-receiver-plane01` predicts the road result using just the
camera-only D32 and the projection parameters. The 102 × 37 depth
neighbourhood matches the stationary control exactly. For local slopes
computed over one, two or four pixels, the largest projected rise along
the light is 0.3825 m on the fine grid and 0.4282 m on the nested grid,
against the existing 0.4 m offset. The latter blocks 38 taps at 37
texels and predicts **all 309 dark pixels** and every Day byte in
the 88 × 26 control. Changing only the X phase is indistinguishable
here. Changing Y yields 582 wrong bytes; zero filter radius misses all
309. This patch cannot establish the horizontal phase.

`paired-receiver-geometry01` checks the same prediction against the
independently indexed Le Mans ground triangles. Three surfaces lie on
each receiver ray, but only `!se:track1!6` is within 0.5 mm of the
receiver (absolute residual 0.030–0.056 mm). The next two lie at
least 0.210 and 1.986 m behind. All 38 predicted blockers lie on the
receiver's own triangle, with no second **ground** blocker. Shifting
both atlas axes by +0.5 predicts 111 additional failures; −0.5 misses
all 38.

`paired-road-taps02/{verification,fit,join}.json` checks the same
38 comparisons on the moving capture, with the original receiver
depth and a 2,048² near layer. Of the four history events at each of
37 texels, only 2432 and 2441 target layer 1. Event 2441 wins all 37,
and its stored depth matches the history exactly. The ordered positions
of its 2,058 indices identify one stream among 498, `!se:track1!6`,
primitive 260. The independently projected source triangle agrees to
0.023–0.089 mm. The coarser samples exceed receiver depth by 1.70–28.18 mm;
the effect reaches 309 Day pixels after filtering. This verifies the
caster, not what it conceals. Check the surviving depth after omitting
only that instance, with the earlier draw as a negative control.

`paired-rim-depth02` matches the indexed post-vertex triangle to the
last motion writer at all 27 outliers, with maximum D32 error
1.214e-7. The centre of the original CPU reconstruction predicts 20
of those triangles. For the other seven the negative diagonal predicts
five exact triangles and all seven velocities within 0.053 px. A close
velocity is not proof of primitive identity.

`paired-rim-register01/registration.json` instead uses the captured
post-vertex XY at the **centre**, keeping reconstructed W. This matches
all seven additional winners. Replacing only W matches none. Six
previous triangles lose coverage; at (645, 798) the old face stays
inside but another one enters in front. Maximum coordinate differences
are 0.0612 px rear and 0.0336 px front. Over 6,910 valid rim pixels
the centre triangle changes on 93 rear and 15 front samples, none
classified as stable. A constant mean shift misses 28 triangles.
The predicted reverse depth agrees to 1e-5 on 6,909 samples; one rear
sample differs by 1.132e-5. This isolates a projection/pose residual
without inferring a different sampling pattern from seven velocities.

#### Exact constants and the remaining rim error

The decimal dump loses up to 0.489 mm in the world palette. Parsing it
back to f32 changes 403/708 palette entries and 9/16 view-projection
entries. `paired-native-constants01/constants.json` recovers the binary
float values of 122 uploads for the same 260.957 km/h frame. All 30 full
motion and colour draws share one VP. Joints 0–57 agree bit for bit
between passes; joint 58 is the steering wheel. Three shorter uploads
are excluded from the palette comparison.

On the rear rim the number of reconstructed centre velocities more than
one pixel from the native store falls from 20 to 3; the other diagonal
samples explain those three. The front has none. This is a host raster
using double arithmetic on exact float inputs, not native post-VS.
The existing application fixture still uses the rounded pose. Against
the **measured port** motion post-VS, the predicted centre disagreements
actually rise from 93 to 267 rear and 15 to 19 front. Reprojecting with
the port's own matrix inputs leaves 21 and 6 respectively. Do not
retune a wheel sampling offset around the old fixture.

Reclassifying the same colour stores with the exact native inputs gives
4,538 stable and 2,372 split samples among 6,910 valid centres. In
`surface_grid_read`, split samples account for 93.32% of the pre-Type2
rim error. Normal/UV seams contribute 39.87% and disjoint faces 51.37%.
Even restricting the split set to the 1,796 samples whose **centre and
both lanes** agree in triangle identity between the two reconstructions
leaves 70.09% of the error. Of 354 excess bright split samples, 327
already agree in Day to within one code. Test lane colour and resolve
independently of Day. Actual application colour lane ownership remains
unmeasured here. Evidence under `local/lighting-integration03/`:
`paired-rim-precision01/precision.json`, `paired-typed-budget01/budget.json`.

**Projection control.** The 59 reconstructed relative joint transforms
from the old text inputs match the existing numerical overlay byte for
byte. Rebuilding the transforms from the typed colour palette and
round-tripping through the body transform gives a maximum matrix error
of 1.11e-7. Five tested FP32 evaluation orders reproduce both recorded
port rim draws. Each fits 141 unique vertices per wheel and reproduces
all 422 withheld vertices per wheel (all 5,286 indexed `xyzw` results,
including repeats). This does not identify a unique instruction order.
The recorded world eye differs by about 0.25 mm from the position
inferred from the uploaded projection. At this scale replacing the
camera by a look direction and FOV is not lossless. With the typed
palette and VP, one matched arithmetic order predicts 18 rear and 10
front centre changes against the double-precision reference, versus
267 and 19 for the old measured port projection. This is a forecast,
not a new capture. See `paired-pose-arithmetic01/verification.json`.

The stored and solved eye fixtures predict 98/22 and 40/12 changed
rear/front centre owners respectively. Both use the same previous eye,
body motion and wheel phase. In a private in-memory model copy, checking
each original transform offset and payload before replacing it changes
1,381 bytes within the 59 matrices. The preflight rechecks the old
capture's 5,286 indexed outputs and 27 motion winners. For each new
capture compare against its own measured view and joint matrices;
reusing the forecast as the view would only test the host arithmetic.

**Colour across a rim edge.** At 1,653 sites the centre and both
predicted lane IDs agree between reconstructions but only one lane
belongs to the centre triangle. At 1,282 sites two independent
checkerboard halves each have a centre on the other triangle within
three pixels. Use the closest such centre in each half, without looking
at the reference colours. The mean estimates the second lane for a
diagnostic comparison only. Pre-Type2 RGB8-equivalent errors:

| Port input | Centre only | Average linear light | Average RGB10 codes |
|---|---:|---:|---:|
| Recorded spin | 28.227 | 13.665 | 7.169 |
| Joint shoulder, paint and Day replay | 26.923 | 13.218 | 5.395 |

Using either neighbour alone for the second contribution gives 6.131
and 5.135 in the last column. At the 34 sites where both diagonal
directions admit two donors but give different face pairs, the
proposed diagonal gives 6.215 versus 28.988 for the opposite one.
There is a separate bound without looking up neighbours: hold the
centre colour fixed and allow any other RGB in [0,1]. At 219 of
1,653 sites linear averaging cannot get within one mean RGB8 code
of the reference, versus 20 for code-space averaging. This supports
measuring the actual two GPU samples, not reconstructing them from
nearby pixels in the renderer. The joint replay's road regression
still excludes it as a default. Evidence: `paired-rim-resolve01/{scores.json,resolve-ru.png}`.

The shoulder-only Rust
suite in `paired-surface-tests02` passed four tests including both
tiers, the disjoint fallback and three models. These do not replace
the matched moving application or ordinary-window tests.

#### Two measured finish samples on the rotating Lacetti

The LOD1 spinning fixture at 260.957 km/h uses the same point-sampled
Day, paint and refined shoulder on both sides. The experimental finish
replay requires both samples to have received a vehicle finish draw,
both backing depths, matching centre colour and depth, unchanged binary
alpha and no intervening lens write. It averages two separately encoded
RGB10 colours. The centre, two FP16 samples and final write were read
back separately. The printed 28 ranges contain 53 GPU draws. The rim
draws are 8992 → 9296 (rear) and 8954 → 9258 (front), with equal mesh
records in each pair. The backing viewport starts at X=0 here because
the camera already supplies the registration shift.

The same capture was replayed with the resolve coverage threshold set
above the maximum possible value. This gave zero accepted writes and
restored the input HDR surface byte for byte. Original, identity and
restore match at all recorded stages. Day, motion and gain (0.990234375)
match with the veto too. Of 17,698 accepted pixels, 17,544 change in
pre-Type2 RGB10, none outside the accepted mask. Swig changes 45,469
pixels and the display changes 42,430, including 31,287 outside the
mask. The columns below are measured before → after RGB8-equivalent MAE
against the original. Each column uses its own original stage.

| Region | Pixels | Pre-Type2 | Swig | Merge | Display |
|---|---:|---:|---:|---:|---:|
| Smaller rim | 1,697 | 14.344 → 1.684 | 8.894 → 3.151 | 5.334 → 1.978 | 5.325 → 1.956 |
| Larger rim | 5,214 | 13.235 → 8.409 | 10.282 → 9.239 | 7.131 → 6.786 | 7.113 → 6.764 |
| Both rims | 6,911 | 13.507 → 6.758 | 9.941 → 7.744 | 6.690 → 5.606 | 6.674 → 5.584 |
| Sidewall | 2,545 | 2.621 → 2.588 | 1.845 → 1.845 | 2.802 → 2.817 | 2.804 → 2.820 |
| Tread | 1,856 | 0.891 → 0.892 | 0.463 → 0.467 | 1.332 → 1.311 | 1.329 → 1.308 |
| Brake disc | 117 | 17.480 → 17.479 | 9.393 → 9.278 | 5.217 → 5.462 | 5.211 → 5.453 |
| Body paint | 111,729 | 2.655 → 2.325 | 2.816 → 2.664 | 2.255 → 2.183 | 6.770 → 6.698 |
| Exhaust outer | 191 | 11.079 → 11.016 | 12.178 → 12.319 | 8.997 → 9.168 | 12.946 → 12.761 |
| Exhaust lip | 51 | 8.030 → 4.650 | 3.056 → 2.455 | 2.570 → 1.762 | 13.863 → 13.000 |
| Exhaust liner | 208 | 4.176 → 4.146 | 4.339 → 4.165 | 2.720 → 2.635 | 7.697 → 7.663 |
| Inner arch | 48 | 0.012 → 0.012 | 0.120 → 0.070 | 0.510 → 0.516 | 0.507 → 0.514 |
| Painted arch edge | 179 | 0.622 → 0.650 | 1.331 → 1.311 | 0.933 → 0.910 | 0.926 → 0.903 |
| Road control | 2,288 | 0.757 → 0.757 | 1.446 → 1.446 | 1.140 → 1.140 | 1.127 → 1.127 |

The original 1,282 donor sites now have actual samples. Their pre-Type2
MAE is 28.227 → 4.907; simulated linear averaging of those same sample
colours gives 10.420. On the 1,796 split sites where all three predicted
triangle IDs agree, pre-Type2 MAE is 29.136 → 4.634. The 4,538 sites
classified as stable from the typed projection regress 5.191 → 5.960
before Type2. All 157 accepted stable sites have a disagreement between
the typed and previously measured port projections; zero of the 4,323
fully matching stable sites were rewritten. These are geometric
classifications, not GPU primitive observations. Requiring one sample
to equal the centre RGB would raise the overall immediate rim error
from 6.756 to 7.597. Neither that filter nor this experimental path
is a qualified default.

Private evidence under `local/lighting-integration03/`:
`paired-finish01/both/{scores.json,spin/stores/resolve.json}`,
`paired-both-compare01/scores.json`, `paired-both-regions01/scores.json`
and `paired-finish-off01/{verification.json,scores.json,wheels-ru.png}`.

#### Separating the wheel finish from bloom

Both indexed rim draws have identical clip coordinates in the single-
and two-sample passes and in the previous motion capture (2,643 vertices
per rim, including repeated indices). At 16 selected points, all 32
sample histories end with the predicted rim writer and the recorded
FP16 colour. Hardware samples 0 and 1 map to the **positive then
negative** diagonal offsets in the host coordinates. That order matches
32/32 primitive IDs, the other order only 2/32. This checks the port's
lane order, not original hardware ownership.

The finish changes 374 RGB texels in the 160×128 bloom history. Cross
the finish with each measured history at `bloom_merge` event 9889:
write the other arm's values only at those 374 positions, then require
the entire map to match its recorded hash. No original-game colour is
injected. Both same-arm controls match the prior GPU outputs exactly.
Day, motion, gain and the selected arm's pre-Type2 and Swig stores are
unchanged. No display differences from the history substitution fall
outside the possible bilinear footprint.

| Display RGB MAE | Centre | History change only | Finish change only | Both |
|---|---:|---:|---:|---:|
| Brake disc | 5.21083 | 5.45869 | 5.15954 | 5.45299 |
| Sidewall | 2.80419 | 2.76136 | 2.86431 | 2.81952 |
| Tread | 1.32866 | 1.30945 | 1.32705 | 1.30783 |
| Rims | 6.67390 | 6.67549 | 5.54768 | 5.58351 |
| Paint | 6.76956 | 6.76597 | 6.70118 | 6.69773 |
| Road control | 1.12719 | 1.12719 | 1.12719 | 1.12719 |

With the earlier history the disc improves. The increase comes from
the bloom contribution, whereas the sidewall follows the opposite
pattern. This does not identify a fault in the bloom shader. Retaining
a stale history is not a fix.
Evidence: `local/lighting-integration03/paired-finish-history03/` and
`paired-finish-bloom01/`, each with `verification.json` and `scores.json`.

#### Which bloom input changes the disc?

The two port arms have the same previous texture and meter. The
current 160×128 bloom output differs at 374 texels. On both arms and
the saved reference, recomputing each stage **from its own measured
inputs** reproduces all bright and bloom-merge bytes. The blur stages
are within one byte. The original viewer's green PNG at call 50482300
is not a scalar exposure measurement; use the separately recorded
floating-point exposure for Swig.

On the 32 bloom texels touched by the 117 disc samples, finish reduces
MainDS MAE from 12.894 to 9.361 and bright error from 8.188 to 6.198.
Medium error rises from 1.104 to 2.219, but the resulting bloom map
error falls from 2.667 to 2.271. Lower map error does not guarantee
lower display error when the scene contribution also differs.

In the host merge with finish on and Swig fixed, the measured bloom
gives disc error 5.436. Substituting just reference medium and large
gives 5.162; substituting just reference previous gives 6.843. For
sidewall the corresponding errors are 2.818, 2.751 and 1.457, and for
tread 1.308, 1.317 and 0.261. The diagnostic camera primes one previous
pose after a static warmup; that does not reproduce an extended moving
history. Do not interpret these substitutions as GPU display captures.

Recompute the complete bloom path from the two recorded pre-Type2
images using disjoint image masks. At fixed finish-on Swig and fixed
previous texture the modeled disc merge changes from 5.157 to 5.436.
Changing only the three scene pixels in the disc mask has zero effect.
The 4,659 changed pixels outside the measured paint, tyre, rim and disc
masks alone take the error to 5.407; omitting those pixels gives 5.080.
These marginal effects are not additive. The disc support is 115 rear
and only two front pixels. Image masks do not identify the writers.
Evidence under `local/lighting-integration03/`: `paired-native-bloom01/`,
`paired-port-bloom01/{verification.json,chain.json}` and
`paired-bloom-budget01/budget.json`.

To find writers beyond the masks, select eight brightening and eight
darkening changes near the rear disc, one per bright texel per sign.
Restoring each odd-coordinate scene pixel individually in the host model
changes exactly the predicted bright texel in the two reductions.
PixelHistory of the actual two-sample backing confirms all 32 final FP16
values. Of the 16 darkening lanes, 13 come from the rear rim (9296)
and three from draw 9310. Of the 16 brightening lanes, 14 come from
the rim, one from the sidewall (9299) and one from 9310. Draw 9310
has 30 indices and the same current transform; the transform alone
cannot identify its material. These are selected witnesses, not a
population estimate. See `paired-bloom-owners01/verification.json`.

#### Visible colour and velocity history at the rear wheel

For each of 53 draws, compare FP16 colour, depth and coverage with the
preceding draw in both samples. This identifies the last observable
change; a subsequent identical write is indistinguishable. Of 4,320
changed odd-coordinate scene pixels, 1,015 can feed the 32 bloom texels
sampled at the measured disc. The set includes changes which cancel during
reduction. All 32 independent PixelHistory witnesses agree on primitive,
event and colour. Ordered positions and UVs, the joint transform and the
30 indices identify draw 9310 as `x1_disc_bl`, paired with 9006.

| Samples at one site | Sites | Centre pre-Type2 MAE | Two-sample pre-Type2 MAE | Modeled disc merge without these changes |
|---|---:|---:|---:|---:|
| Rim / rim | 509 | 33.319 | 10.111 | 5.325 |
| Rim / disc | 54 | 43.937 | 14.264 | 5.208 |
| Rim / wall | 47 | 26.035 | 8.537 | 5.487 |
| Disc / disc | 3 | 1.966 | 1.994 | 5.436 |
| Other | 402 | 4.436 | 2.540 | 5.436 |

The last column keeps measured finish-on Swig and previous bloom fixed.
The host model gives 5.436 with all changes. The marginal effects depend
on order. Excluding mixed edges would lose a real improvement: for the
44 mixed sites where the isolated rim projection agrees at centre and
both samples, pre-Type2 MAE falls from 50.080 to 8.118. For the other ten
it rises from 16.909 to 41.304. Check the projection before changing
resolve rules. See `paired-disc-writers01` and `paired-disc-budget01`
under `local/lighting-integration03/`.

The nine consecutive source presents 6534–6542 separate the previous
visible poses from the motion inputs. On all eight links, previous VP
and c226 equal the preceding VP and colour body exactly. Within each
wheel the rim, tyre and disc have identical transforms. At the final
link the best local-X rotations mapping the current pose back to the
previous visible pose are −0.27505, −0.30091, −0.32354 and −0.32720 rad
(rear left/right, front left/right). The capture's motion convention
uses the negated c234–236 values, about +0.43981 rad. These are distinct
measurements, not interchangeable clocks. The local-X fit also misses
steering and suspension movement. Use the complete visible palettes for
colour history and the separate motion inputs for the vector pass.
`paired-prior-pose01/poses.json` records typed values; the diagnostic
`paired-chronology01` prepares eight held poses, seven held plus one
previous, or eight measured poses, then a velocity-only pose whose
Type2 result must not advance the history slot. Source preparation alone
does not establish the rendered result.

The selective GPU replay `paired-disc-stage01` replaced only MainDS
texels reconstructed from the independent writer masks. With pre-Type2,
velocity, Swig, previous bloom and exposure fixed, resetting 43 MainDS
texels from the mixed rim/disc sites changed 25 of the 32 relevant bloom
texels. Disc final MAE moved from 5.4530 to 5.2051. Resetting the
registered subset alone gives 5.2393, the shifted subset alone 5.3504,
rim/rim 5.3390, all rim contributions 5.1396, and disc/disc 5.4530.
The tyre wall gets worse with the mixed reset (2.8195 → 2.8661). This
isolates a nonlocal contribution, not a justification for discarding edges.

`paired-prior-frames01` read six actual 160×128 surfaces per frame across
the nine stored frames. All eight links match exactly: the previous input
is the preceding bloom output. Reconstructing the nine bloom outputs from
their own medium, large and previous images misses just three texels by at
most one code. Starting from the same port history and applying eight
measured prior medium/large pairs on the host leaves previous-image MAE
0.0543 on wall taps and 0.0152 on tread taps. Holding current lighting
and Swig fixed, the predicted **merge** MAE changes as follows:

| Prior layers | Disc | Wall | Tread | Rim |
|---:|---:|---:|---:|---:|
| 0 | 5.4359 | 2.8181 | 1.3084 | 5.5838 |
| 1 | 5.0370 | 2.3145 | 1.1124 | 5.4989 |
| 2 | 5.3219 | 1.8012 | 0.8014 | 5.5298 |
| 4 | 6.3276 | 1.4754 | 0.3585 | 5.6141 |
| 8 | 6.7977 | 1.4566 | 0.2658 | 5.6812 |

The disc improves for a single prior layer but loses that gain with
longer history. This sensitivity calculation uses no reference images
in the renderer. It cannot certify a moving port capture or final colour.

#### Day sampling and the instrument overlay

These are GPU replays of the same 260.957 km/h Lacetti capture, with
point Day sampling or a (+0.4, −0.4) pixel bilinear read. The separate
(+0.4, −1.4) control is **not** the registered read. Geometry, the Day
producer, vectors and exposure stay fixed. All numbers below use two
finish samples. In `paired-finish-phase01` the two modified programs
include the rim and sidewall, but not the disc. `paired-all-phase01`
checks all five programs (nine shader handles, 161 draws), crossing
those two groups independently with centre-only and sampled finish.
The original, point and restored stores match; reapplying just the first
group reproduces the first experiment. These groups are not material
isolation masks.

| Region | Point → registered pre-Type2 | Point → registered merge | Point → registered final | Reference RGB changes after merge |
|---|---:|---:|---:|---:|
| Rim | 6.758 → 6.484 | 5.606 → 5.530 | 5.584 → 5.507 | 0/6,911 |
| Disc | 17.479 → 17.256 | 5.462 → 5.063 | 5.453 → 5.054 | 0/117 |
| Wall | 2.588 → 2.593 | 2.817 → 2.838 | 2.820 → 2.841 | 0/2,545 |
| Tread | 0.892 → 0.879 | 1.311 → 1.312 | 1.308 → 1.309 | 0/1,856 |
| Paint | 2.325 → 2.327 | 2.183 → 2.206 | 6.698 → 6.722 | 15,894/111,729 |
| Exhaust outer | 11.016 → 9.541 | 9.169 → 8.254 | 12.761 → 13.689 | 176/191 |
| Exhaust lip | 4.650 → 5.487 | 1.762 → 2.034 | 13.000 → 11.680 | 31/51 |
| Exhaust liner | 4.146 → 3.866 | 2.635 → 2.563 | 7.663 → 7.365 | 153/208 |

Rim group alone gives disc final 5.444, the other group alone 5.066.
The two arches and road have zero changes across all ten arms. With
eight preceding medium/large layers inserted on the host, disc merge
improves from point 6.798 to registered 6.268, but the registered centre
alone scores 5.738. The wall also still loses. Do not select a global
offset or qualify two samples on the basis of the single-frame disc win.

The raw reference and independent replay agree on both endpoints.
Between merge 50482733 and Present 50484004 there are 151 indexed draws.
The speedometer is visibly superimposed on the rear bumper. Reference
RGB changes at 167,176 sites across the frame. The offscreen port has no
such instruments; the maximum merge-to-screen error in all ten arms is
under 0.1 RGB8 code. Compare full material masks at **merge** for lighting,
and report final separately. Comparing the same port final to the
reference merge gives 9.152 → 8.237 on the outer exhaust. Restricting
final to unchanged reference sites leaves just 15 outer samples, which
get worse (10.356 → 11.156). Identical endpoints cannot exclude a draw
which wrote identical bytes. Do not discard the covered sites at merge.

Evidence under `local/lighting-integration03/`: `paired-all-phase01/phase-ru.png`,
`paired-all-history01/scores.json`, `paired-overlay-split01/{scores.json,overlay-ru.png}`.

#### Midnight comparison

In the separate midnight port comparison no wheel mask reaches full
scale in RGB10. With lights on, 486 rim pixels reach the ceiling at
merge and final. Daytime saturation and nighttime postprocessing are
therefore separate measurements.

The retained F1336 build 08 also ran the same midnight road, eye,
body pose and light switch on **LOD0 at rest joints**. Its two Day
stores match exactly. Before Type2, sidewall, tread, rim and disc change
on all 1,662 / 3,286 / 6,945 / 103 measured pixels (MAE 19.311 / 12.346 /
65.229 / 19.659 RGB8). Body paint changes on 90,709/112,126 pixels at
28.121 MAE. No wheel pixel clips in RGB10; 218 rim pixels reach full
scale after merge and at final. This is a second port receiver check,
not a recorded midnight reference or a spinning LOD0 palette.

The later `combined05` capture uses the projected-light selector, so
the illuminated frame has no Day pass. With the same midnight fixture,
the illuminated rim reaches full scale at **0 / 218 / 218** pixels
on LOD0 and **0 / 422 / 422** on LOD1 (scene RGB10 / FP16 merge /
final). Only the red channel reaches the ceiling. Of those pixels,
186 and 368 have the whole 3×3 neighbourhood inside the respective rim
mask. Their median peak input codes before Type2 are 160.53 and 162.27
on a 0–255 scale. Neither rim has a final pixel with all three channels
at least 250. The paint also reaches the merge ceiling in red only
(3511 / 3440 pixels), but 392 / 362 paint pixels already reach a
channel ceiling before Type2. The masks measure the port's response;
the daytime reference cannot determine whether these midnight colours
are correct. See `local/lighting-integration01/combined05/night-clipping01/clipping.json`.

The intermediate exposed RGB10 buffer explains why a change to the rim
material would be premature. Replaying the same two lit captures gave
the following counts. “Any tap” means one of the four Swig texels used
by the bilinear merge sample reached full scale, restricted to pixels that
also reach full scale at merge.

| Rim pixels | LOD0 | LOD1 |
|---|---:|---:|
| Before exposure | 0 | 0 |
| Exposed Swig, gain 2.0000 / 1.9502 | 443 | 567 |
| FP16 merge | 218 | 422 |
| Both Swig and merge, same array index | 145 | 239 |
| Any tap / all four taps | 197 / 86 | 350 / 136 |

The measured merge weights were 0.8312 for Swig, 1 for bloom and 0
for softening. Reconstructing the passes on 127082 / 126123 role samples
gave Swig MAE 0.0168 / 0.0169 RGB10 codes and merge MAE 0.0254 / 0.0257
RGB8 codes. The CPU merge predicts 218 / 421 clipped rim pixels. Setting
only the Swig gain to one while retaining the actual bloom history, or
omitting just that history, reduces both predicted counts to zero. A
neutral tint instead raises them to 866 / 1156. These are sensitivities
of this one grade, not recommendations to remove bloom, alter exposure
or tune wheel brightness. `night-clipping01/attribution.json` records
the same controls for the other ten roles.

Repeating both midnight pairs on `loaded02` gave identical lit RGB10
inside all 11 masks on both LODs. The four velocity taps per tested rim
and body pixel also matched. On LOD0 the bound gain stayed at 2.0 and
the GPU merge still clipped 218 rim and 3,511 body pixels. On LOD1 the
gain rose from 1.9501953125 to 2.0, with 422 → 488 rim and 3,440 → 3,660
body pixels clipped in red. The following **CPU merge** controls cross
the two measured histories on LOD1:

| Swig | Bloom | Rim | Body |
|---|---|---:|---:|
| Earlier | Earlier | 421 | 3,437 |
| Earlier | Later | 421 | 3,437 |
| Later | Earlier | 488 | 3,660 |
| Later | Later | 488 | 3,660 |
| Earlier scene, later gain | Earlier | 488 | 3,659 |
| Later scene, earlier gain | Later | 420 | 3,438 |

Bloom contributes to clipping in each frame, but exchanging the two
bloom maps alone does not explain the increase. The gain change does,
within the reconstruction error. This comparison is between two port captures, not a match
to an original midnight car. See `local/lighting-integration01/loaded02/`
`night-crossbuild01.json` and `night-clipping01/{attribution,cross}.json`.

The four recorded reduction chains explain why only LOD1 crossed a
meter boundary. The last 8×8 inputs gave luminance 32.626 → 32.541
on LOD1, and 32.507 → 32.434 on LOD0, in 8-bit units. The **actual**
1×1 codes were 33 → 32 and 32 → 32. Replacing just the MainDS band
corresponding to rows 768–895 swapped both predicted LOD1 codes. Its
linear contribution was −0.0751, out of −0.0849 including quantization.
This identifies a region, not its material.

The previous and current FP16 gains already agree in each capture.
Exchanging only the meter for one frame predicts 1.953125 instead
of 1.950195 and 1.999023 instead of 2.0. With a *constant* meter
and the renderer's 0.5 seed, truncation to FP16 reaches the observed
fixed points after 135 and 124 steps; nearest rounding reaches
1.965820 and 2.013672 instead. This is not a recorded startup history:
even the fixed point depends on the initial state. Starting the 33
sequence from 2.0 stops at 1.990234. Do not compensate with a wheel
colour multiplier. See `night-meter02/{cross,equilibrium}.json`.

**Which ground input crossed the boundary?** In the same two `loaded02`
night frames, keep the AO image and replace only the sampled contact
factor with white. Identity and restore reproduce the scene, meter and
adaptation. The 441 surface and 14 decal draws were identified by their
bound screen texture and material inputs. All changes were confined to
the AO footprint. No pixel in any of the eleven vehicle/road masks changed
before Type2. The road mask samples a different part of the track.

| White reader | LOD0 changed pixels / GPU code | LOD1 changed pixels / GPU code |
|---|---:|---:|
| Neither | 0 / 32 | 0 / 32 |
| Surface | 104,378 / 34 | 104,922 / 34 |
| Marking | 7,470 / 32 | 7,465 / 33 |
| Both | 104,403 / 34 | 104,945 / 34 |

The marking factor alone lowers the LOD1 linear MainDS estimate by
0.10001; the other changes relative to `combined05` together add 0.02136.
Surface contact has a larger absolute effect but the preceding build
already darkened the ground. In a separate CPU test, exchanging only
the 3,935 marking-responsive pixels in rows 768–895 between builds
changed the predicted codes in both directions (32.534 → code 32 in
the old frame with new pixels; 32.629 → 33 for the reverse). This is
an overlapping response set, not exclusive material coverage. On GPU,
whitening only the marking in LOD1 moved gain from 2 to 1.999023 for
one frame. The experiment identifies a sufficient cause for the meter
step, not the preceding adaptation sequence or a native midnight match.
See `night-contact01/{scores.json,cross.json,night-contact-ru.png}`.

**Measured adaptation during startup.** A separate run recorded frames
1–176 in each case. Each record contains the meter and both FP16 states.
The first input was (0.5, 0.5); every later input matched the preceding
output. All four meters changed briefly at frame 31, then held their
last code from frame 32. The table gives the first frame from which
both adaptation channels matched the earlier Swig observation through
frame 176.

| Port build | LOD | Code from frame 32 | Gain | First stable frame |
|---|---:|---:|---:|---:|
| `combined05` | 1 | 33 | 1.9501953125 | 132 |
| `loaded02` | 1 | 32 | 2 | 122 |
| `combined05` | 0 | 32 | 2 | 122 |
| `loaded02` | 0 | 32 | 2 | 122 |

Starting from the seed and feeding only the recorded meter codes into
the CPU recurrence reproduced both channels in all 704 records with
FP16 truncation. Round-to-nearest missed at least one channel in every
record. Exchanging the first 31 codes between the LOD1 runs moved the
stable frame by two without changing either final gain. Exchanging
frames 32–176 instead exchanged the two gains. This distinguishes the
sustained metering change from a warm-up transient. Each later PNG
matched its earlier capture exactly; frames between record 176 and the
screenshot were not recorded. Evidence: `night-startup01/{startup,chain}.json`
under `local/lighting-integration01/loaded02/`.

**Midnight, `loaded03`.** The four port captures (LOD0/1 × projectors
off/on) match `loaded02` byte for byte in all 14 stored targets:
two Day masks and four sets of pre-Type2, merge and final. The on
cases use the projected-light path, without a Day store. Each pair
keeps its own joint pose; LOD0 has rest joints and LOD1 uses the
registered moving pose.

| Projectors on | Pixels at a channel maximum in final | Already at maximum before Type2 | Below maximum before Type2 |
|---|---:|---:|---:|
| LOD0 rim | 218 / 6,945 | 0 | 218 |
| LOD1 rim | 488 / 6,911 | 0 | 488 |
| LOD0 paint | 3,511 / 112,126 | 333 | 3,178 |
| LOD1 paint | 3,660 / 111,729 | 323 | 3,337 |

The last two columns partition only final saturated pixels. Another
59/39 paint pixels reach a channel maximum before Type2 but leave it
later. None of the four rows contains a pure white final pixel. The
rim difference is already present at the merge output, so reducing the
wheel light coefficient to remove it would change an unclipped earlier
stage. This measures the port, not a midnight reference. See
`local/lighting-integration01/loaded03/night-stages01/{verification.json,night-ru.png}`.

The two endpoints do not identify the first clipping pass. On `loaded02`
the stored Swig RGB10 between them has 443/733 rim pixels at a channel
maximum. Only 145/336 of those screen locations also reach a maximum at
merge. In the final rim and paint masks **only red** reaches 255. Checking
that same channel across the four actual Swig inputs gives a different
partition:

| Final red maximum | Red full at same texel | Red full only at a neighbour | No full red in footprint |
|---|---:|---:|---:|
| LOD0 rim | 20 | 9 | 189 |
| LOD1 rim | 69 | 83 | 336 |
| LOD0 paint | 1,976 | 150 | 1,385 |
| LOD1 paint | 1,995 | 150 | 1,515 |

For 37 of the 488 LOD1 rim pixels **no** channel is full at any input.
The 336 same-position overlaps and the 336 without full red in the
footprint are different sets. These counts use the earlier capture's
actual Swig attachment; `loaded03` has matching endpoints but no separate
Swig readback here. See `night-stages01/{swig.json,swig-ru.png}`.

**Why a red maximum does not identify a bright red input.** For these two
midnight captures the recorded saturation mixes channels before tint.
The red row of the mix is `(0.537886, 0.419805, 0.042309)`. Even if all
three Swig inputs were white everywhere and the vignette had zero weight,
the red output without bloom would be at most
`0.8312 × 0.996308 × 1.081290 + 0.0636 = 0.95905`. Softening is zero.
The first bucket mapping to code 255 starts at 4088/4096 = 0.998046875.
The no-bloom bound applies to this grade only.

Using the four stored taps at each resolution and the measured bloom,
the CPU calculation predicts all 218 and 488 observed rim maxima. In
two 136 × 136 wheel crops the predicted and observed maxima coincide
exactly; the maximum RGB error is one code. On all 127,082 / 126,123
mask-union samples red MAE is 0.0177 / 0.0175, with 3 / 4 disagreements
on reaching 255. This is a reconstruction of the port.

With the actual luminance gate held fixed, subtracting either the red
or the green-plus-blue part of bloom drops every predicted and observed
rim maximum below threshold. Subtracting the green-plus-blue Swig part
does too, but **recomputing** the gate after zeroing those channels
retains 158 / 354 maxima: darker Swig lets more bloom through. Neither
the number of saturated pixels nor the final tint measures the rim's
direct illumination in isolation. Keep the two receiver contributions
and temporal bloom separate. See `local/lighting-integration03/`
`night-red-budget01/{budget.json,panel.json,merge-ru.png}`.

#### Midnight receiver controls and visible differences

The four combinations of projected diffuse RGB and the late authored
reflection multiplier were replayed on one port frame at each LOD.
Both texture stores and the separate linear decode remain active. For
each column below, remove just that contribution from the complete
frame. Values are mean absolute RGB differences in 8-bit units **before**
Type2, in the existing projected masks. They measure sensitivity, not
error against the original.

| Mask | Projected LOD0 / LOD1 | Reflection LOD0 / LOD1 |
|---|---:|---:|
| Sidewall | 19.31 / 17.62 | 0 / 0 |
| Tread | 12.32 / 9.98 | 0 / 0 |
| Rim | 64.91 / 67.26 | 1.06 / 0.89 |
| Brake disc | 18.48 / 24.79 | 0.90 / 0.97 |
| Paint | 27.88 / 28.02 | 1.28 / 1.29 |
| Exhaust outer | 38.05 / 48.36 | 0.52 / 0.04 |
| Exhaust lip | 83.93 / 53.40 | 0.68 / 0.04 |
| Exhaust liner | 54.00 / 21.28 | 0 / 0.03 |
| Arch interior | 1.33 / 0 | 0.01 / 0 |
| Painted arch edge | 65.26 / 18.01 | 0.74 / 1.52 |
| Road control | 0 / 0 | 0 / 0 |

Baseline, unchanged replacement and restoration match byte for byte
at both levels. The original three projector layers, velocity and
pre-Type2 alpha survived all interventions. The gain varied from 2 to
2.0078125. Of the 218 / 488 final red maxima in the rim, removing the
projected term eliminates all; removing only the reflection multiplier
eliminates 59 / 65. This includes the response of bloom and adaptation.
See `local/lighting-integration03/night-finish-terms04/{scores,maxima}.json`.

The independent original comparison is at **15:00**, at 260.957 km/h.
Compare the saved spinning-wheel port image with the original scene
before the instrument overlay. On 48 inner-arch pixels the reference
and port 90th-minus-10th percentile spans are 1.715 and 2.072:
+20.8% but only 0.56 RGB8 mean absolute error. On 179 painted-edge
pixels, median saturation is 9.52% versus 13.04%, with 5.39 RGB8 error.
The sidewall is a larger discrepancy: contrast 100.24 versus 131.04,
12.29 RGB8 error. The separate registered GPU experiment reaches
101.46 and 2.84. It is not the shipping path. Neither view establishes
original midnight agreement. See `wet-closeout01/{summary.json,car-ru.png}`.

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
Use the current colour palette (c12) for the vehicle. The earlier label
“shadow” in the registration data was incorrect: the 18 early draws write
the FP16 **motion** surface consumed by Swig, and c226 is the previous
model. The two origins differ by **2.0126 m** on this frame. Camera history
also matters: the eye moved **2.0347 m**. The first of those draws is
50476617, after previous camera/model uploads 50476605 and 50476611.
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

#### Le Mans daylight: matching the visible surfaces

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
