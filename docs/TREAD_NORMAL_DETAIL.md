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
