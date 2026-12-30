# Static object material coverage

Static objects retain a material-instance to source shader-family association when loaded from `objects.pssg`. This is a limited PBR adaptation; it does not execute the original shaders.

## Source illumination of emissive facades

The ordinary `object_simple_emissive`, its scenery alias and its instanced
program, and the `object_lod_emissive` variants use different lighting before
fog. They are separate from timed emissive atlases and `EmissiveTime` materials.
The installed Shibuya object package has 70 near and 18 LOD material
definitions; 68 of the near definitions bind the UV1 occlusion map required by
the selected near AO program. The Le Mans package has 12 near definitions, 11
with that binding.

The [start-light board](RACE_MODE.md#start-lights) can ship without a UV1
occlusion map under the ordinary group name. Select fixed fill for that
binding instead of dropping the board to the standard material. When the
AO map is present, keep the near AO program. The stage also updates the
PBR copy used during a timeline blend.

- Near AO: multiply direct sun, backlight, ambient and projected RGB by
  `1 + objectao_scale × (occlusion.g − 1) + emissive.r` before albedo. The
  environment lobe uses the same AO-plus-red factor.
- Near instanced: no UV1 read. Apply `fixedao_scale` to ambient and backlight,
  and multiply the environment lobe by `1 + emissive.r`.
- LOD: the same fixed-fill path, with no environment lobe. The two LOD pixel
  programs are byte-identical.

All three add emissive RGB and a separate green-mask Phong term before fog.
The experimental mapped material reuses the shared route light and existing emissive,
occlusion and specular resource loading. The ordinary texture filter, static
scenery probe and device/geometry admission remain the same adaptations as
for other mapped materials. Missing inputs retain the standard material.
In the matched Shibuya frame, the pre-Type2 facade median is 29.70 native,
40.13 before, and 30.00 with the authored lighting trial. The trial leaves
both measured road inputs unchanged before Type2; they are already near
three times native brightness. The lower scene meter raises Type2 gain and
therefore increases the final asphalt residual. The trial is not qualified
as the default combination.
Comparison conditions and results are in
[the candidate log](../log/F1521.md).

## Detroit grandstand panels

The owner reported fine dark/light perforation beneath the seats in the Detroit stadium. CPU rays from the saved back-grid camera identify the affected panel as material `gg_building_grandstand_01_j_04`, family `glass_simple.fx`. Its diffuse alpha contains a fine stippled pattern. The separate fence in front is `concrete_fence_white_end_01`, family `object_simple_mesh.fx`; the backing stand also uses that mesh family.

Previously the renderer assigned `Mask(0.5)` to every `objects/` material. That hard threshold turns the panel alpha into discrete holes. Selected source geometry rays put the panel substantially behind the fence and ahead of the backing stand; they do not support a coplanar-overlap diagnosis at these samples.

The saved ordinary `glass_simple` shader pass enables SRC_ALPHA / ONE_MINUS_SRC_ALPHA blending and disables fixed-function alpha testing. The correction selects **only the exact `#glass_simple.fx` family** as `AlphaMode::Blend`. Other object materials retain their existing cutout behavior. Classification uses the source material instance, not a name containing “glass”, a texture filename, or a whole-track override. Car windows and trees use their existing independent paths.

This is source-backed colour coverage, not full pass parity. The saved source pass also writes depth and uses separate-alpha ZERO/ZERO, whereas Bevy StandardMaterial Blend has its own depth/separate-alpha behavior. The exact saved `object_simple.cg.fp` shader was also disassembled: it samples TDiffuseAlphaMap and copies its alpha directly to the output; no texkill/discard or control flow appears in that program. This closes the sampled-alpha contract for this saved variant. Live original pixels, active runtime variant/overrides and a matched original camera have not been observed. The claim “the original shows this exact appearance” therefore requires additional reference evidence.

## Verification and remaining scope

The purchased-resource test identifies the actual Detroit panel and the adjacent fence, then verifies that only the selected source glass changes from Mask to Blend. Native matched-camera checks must verify that the stippled panel improves while the fence keeps its intended openings. Preserve raw controls and input/executable hashes under ignored `local/`.

Other source families have different alpha-test thresholds and can combine testing with blending. A blanket Opaque replacement or universal threshold change is not justified by this panel fix. In particular `object_simple_mesh` has an ordinary saved threshold of zero; mapping that to a Bevy mask requires handling the source GREATER comparison and preserving zero-alpha holes. That separate adaptation remains open.

Physics, object transforms, mesh topology, diffuse textures, ground shading and smoke are unchanged by this correction. Runtime camera/LOD tests and cross-track glass controls qualify general promotion separately from the single-view diagnosis.

## Owner-approved solid backing

The first glass-only native comparison still exposed noisy holes in the backing panel `objects/building_grandstand_01_j_01`. Its source `object_simple_mesh` ordinary pass uses ONE/ZERO replacement, GREATER-zero alpha test and alpha-to-coverage, not glass alpha blending. The owner explicitly permits a solid textured fallback instead of holes. Therefore **only this exact backing material** uses Opaque, retaining source RGB, UVs and geometry. All other mesh-family objects, including the fence, retain their prior behavior. This is an authored fallback, not original MSAA coverage parity. The front glass still uses the separately justified Blend correction.

## Remaining stipple follow-up

The owner identified fine light dots remaining in the first solid-backing comparison. The front glass texture has uniform RGB but stippled alpha, and still blended in that candidate. A follow-up extends the owner-approved solid-cladding fallback to the exact front material `objects/gg_building_grandstand_01_j_04` as well. Both layers keep their original RGB, UV and geometry. Other glass-family members still use Blend. Dots from the foreground fence must be distinguished from cladding transparency; do not call the surface clean solely because the larger holes disappeared. The follow-up requires fresh native views.

## First live original reference and residual fence aliasing

A live original Detroit stadium race was captured after the owner selected the event. In the unobscured right portion, the original shows a coherent fence pattern over the dark stand; the port pose comparison shows sparse points and broken wire detail. This is a preliminary visual observation, not pixel parity: the original is paused, uses 1280x1024 letterboxing, medium quality and 2x MSAA; the static port uses 1280x720 and 4x MSAA. Read-only camera sampling found a plausible chase pose with 52-degree FOV, while the static port uses 45 degrees. The active pause camera is not established. CPU rays associate the original right region with the same panel material identities at another instance of the stand.

The follow-up both-panel Opaque candidate completed two native camera checks and one 3-metre-back check without process errors. Fine foreground points remain. At the original diagnostic camera its panel ROI differs from the previous candidate by mean absolute RGB 0.395 and maximum 10 byte values; solidifying the front panel is therefore not a complete fix for the reported points. An independent sample of ten isolated bright components places the foreground fence first at every ray, with eight having robust nonzero wire coverage above the old threshold in the base texture. GPU mip/sample coverage still needs separate treatment.

Simply changing the fence to Bevy AlphaToCoverage does not establish original parity. Pinned Bevy 0.19.1 sharpens main-pass alpha around 0.5 before coverage, falls back to a hard mask without MSAA, and uses different prepass/shadow coverage. The next fence experiment must account for colour, depth and temporal motion together, preserving genuine zero-alpha openings. Keep the exact panel fallback separate from that work.

## Bounded fence coverage diagnostic

`--object-coverage off|control|a2c|mask35` defaults to `off`. It targets only `objects/concrete_fence_white_end_01`. Active modes require a static rendered Detroit LOD0 reference, a bounded benchmark and no compositor/performance run. Baseline controls require an actual MSAA4 camera. Only Control/Mask35 may also enter an enhanced native DLAA trial, with the optional feature, AA3, default Lacetti and actual MSAA off. Other enhanced Detroit play remains rejected. The solid cladding remains unchanged. `control` changes no material fields; the same-build Off/Control decoded captures were byte-identical. Four native GPU runs completed successfully, including the plausible original chase pose.

The A2C comparison makes the near wire pattern more connected than Mask(0.5), but distant point patterns remain. This is Bevy's sharpened coverage, not a faithful implementation of the original shader, and A2C is not enabled for normal play or DLAA. The owner additionally permits modestly thicker wires; the next isolated experiment can compare a slightly lower cutout threshold while preserving zero-alpha holes, before introducing any derived texture or changing geometry. That thickness experiment is not implemented or verified here.

## Modest thickness trial

The owner permits slightly thicker wires. `mask35` adds an isolated `Mask(0.35)` trial on the same exact fence material. The initial native stage retains the bounded baseline/MSAA4 restrictions; the separate enhanced DLAA stage retains the same static/target/context bounds. It changes no RGB, texture data, mip chain, geometry or cladding. CPU atlas measurements show about 5% more accepted wire-region area at the base mip than Mask(0.5); this is coverage, not a measured world-space wire diameter. Rail/base edges in the same atlas also change slightly. A more aggressive 0.25 cutoff was not selected because the last mip's averaged alpha can admit the whole card. Zero-alpha samples remain rejected at 0.35; preservation of every minified opening is not established. Native evaluation does not establish temporal quality. The enhanced DLAA follow-up is separately tested before any playable/default promotion.

## Ordinary-default trial rejected after moving comparison

A post-main trial promoted Mask(0.35) for the exact Detroit fence to ordinary material setup. Its static Off/Control/explicit-Mask35 captures were identical, and both native MSAA and DLAA outputs exactly matched the previously tested Mask35 controls. The installed 18-package inventory found this exact identity only in Detroit. Those checks establish narrow scope and reproducibility, not moving visual quality.

Two baseline side-chase sequences then exposed the limitation: at the tested distance Mask(0.35) makes more fence coverage visible as isolated points, while the previous Mask(0.5) mostly loses those wires. The old-executable control has an identical tick/spin capture manifest and the sampled vehicle pose/velocity agrees. A connected mesh in the static DLAA comparison does not establish that this ordinary MSAA result is an improvement.

Therefore the universal default promotion was reverted before publication. Ordinary setup keeps Mask(0.5); only the existing bounded `--object-coverage mask35` experiment selects the thicker cutout. Keep the better static DLAA result as a separate candidate. A future actual DLAA moving control and pass-consistent subpixel coverage treatment are needed before selecting a wider ordinary default. No accepted launcher was replaced. The trial's executable and source hashes remain private evidence of a rejected candidate, not a binary for the restored source.
## Bounded moving native DLAA comparison (G258)

Control/Mask35 have a separate opt-in moving diagnostic for solo Lacetti on Detroit route_8/subroute0: reference LOD0, enhanced native DLAA, land off, 1920x1080, no loaded settings/event files, bounded drive and 30–60 captured frames. The static validator and ordinary Mask(.5) default remain unchanged. Capture timing reuses the existing motion contract with eight ticks of headroom. This admission is not interactive route support or proof of temporal quality; actual DLAA preparation, matching traces, visible fence and moving image review are still required. Other render arguments are pinned by the paired private runner, not universally whitelisted by admission.

The bounded G258 pilot completed two native-DLAA 60-frame sequences with identical capture manifests and sampled physics/input traces. Review of the ordered native fence crops finds substantially better near-wire connectivity with Mask35, preserving openings. Distant dots and disappearing thin wire remain. The window covers roughly 15–37 km/h and is not high-speed or real-time temporal acceptance. The ordinary default stays Mask(.5); the experiment is not promoted to an interactive launcher.


## Front-sheet pass isolation (G279; validation in progress)

The owner requests revisiting the solid fallback. The default-off experiment
`--foundation-front off|control|source-front` changes only the exact front sheet
`objects/gg_building_grandstand_01_j_04`. Control retains Opaque and only audits.
SourceFront inherits PBR/texture/geometry and uses explicit source colour
SRC_ALPHA/ONE_MINUS_SRC_ALPHA, separate alpha ZERO/ZERO, depth-write on and A2C
off. Cull remains unchanged; source auxiliary/shadow/prepass parity is not claimed.
Backing and fence remain fixed. The scope is static route8/sub0 baseline reference,
LOD0/native1080/source sky+track/sky reflections/clean settings/1..600 frames.

Both audit arms verify the actual native image/full viewport/no override/MSAA4.
SourceFront additionally joins CPU-main-visible identities to ready sorted-phase
pipelines. GPU-culling candidates are refused as visibility proof. This is one
earlier snapshot, not a final screenshot ticket or completed fragment proof;
Control has no opaque-phase pipeline join. The required crate gate passed379tests and Clippy, followed by a fresh baseline
release and six successful native GPU arms (two poses, Off/Control/SourceFront).
Off and Control decoded images match exactly at both poses. SourceFront replaces
eight material components; two CPU-visible targets join two ready phase entries
at frame3 in each view. The native front remains coherent, but fine dotted/grainy
structures remain, so this is not a complete foundation fix or default promotion.
Changes extend outside the coarse panel ROI; auxiliary/shadow behaviour is not
emulated and the ROI is not a material segmentation mask.

Stored PNGs are RGB. The historical comparison helper expands them to RGBA with
synthetic alpha255; its unchanged alpha is therefore not attachment-alpha proof.
The source-derived ZERO/ZERO alpha state is observed in the ready descriptor,
while screenshot alpha is unavailable. Native channel analysis preserves this
absence explicitly; raw captures remain unchanged. A raw-alpha4x per-sample colour/depth fixture for the separate backing pass
is planned; Bevy A2C sharpening and source D3D9 level2 are not assumed equivalent.

F835: the ZERO/ZERO separate alpha leaves alpha 0 in the 3D colour target
wherever these objects draw. That is harmless only while nothing composites the
target by its alpha. With a render height below native (`render_scale.rs`, the
Mac and phone default) the target is an image shown on the window, and an
alpha-blended display let the window clear colour through every fence post
and wire, also through tyre smoke (backlog row 128). The display now ignores
the image's alpha, so the source alpha state stays as saved.

## G280: isolated per-sample coverage measurement

An explicit desktop-only `--coverage-sample-probe local/.../fresh-result.json`
branches before gameplay/settings/asset-root discovery. It uses no game input,
only an authored64x4 chart, private RGBA8Unorm/Depth32Float4x attachments and a
16KiB storage readback. Four policies compare Opaque, Mask.5, Bevy's sharpened
A2C and rawGT0 hardwareA2C. Each sample is recorded before and after a behind-red
surface. Colour/depth ownership, unwritten sentinel, exact threshold/equality
and alpha0/1 extremes are independently verified. Stored zero alpha is not used
as an opacity/coverage proxy; no screenshot conversion or resolve intervenes.

Actual Vulkan GPU result passes1024sample records and256masks. Covered-sample
histograms for the64pixels in each row are: Opaque4:64; Mask0:36,4:28;
sharpened0:36,2:8,4:20; raw0:23,1:13,2:9,3:8,4:11. Raw and sharpened masks differ
at22/64x positions. Intermediate counts are observations, not universal
alpha-to-sample thresholds. The fixture passes380app tests and Clippy.

This measures the selected adapter's authored4x behaviour. It does not establish
original D3D9level2 mapping, filtered source texture/mip behaviour or a visually
accepted stadium fix. Front/backing/fence ordinary materials are unchanged;
no default or playable promotion. Private evidence: backing-coverage01/sample02,
result SHA561cc284e19d2b399f3b2265ef3a8a839da125aae233d2500b02eee16292cf8e.

## G283: backing coverage experiment and shutdown ordering

The default-off `--foundation-backing control|raw-a2c` experiment selects only
`objects/building_grandstand_01_j_01`, with `--foundation-front source-front`
fixed in both arms. Control and Raw both disable batching and shadow casting
for those selected entities, retaining their previous marker presence for
restoration. Therefore backing-Off is a reference, not a pixel-neutral control.
The fence, front material, geometry, textures and culling remain fixed.
Raw preserves filtered diffuse alpha, discards zero alpha and uses hardware
4x coverage without Bevy's alpha sharpening. Emission and clustered-decals
must be absent; the ready native opaque pipeline and typed ownership are checked.
This does not establish original D3D9 level2 coverage or a complete visual fix.

The first native series stopped after its third process: Raw saved a screenshot
and exited zero but logged actual bind-group/pipeline validation errors after
material restoration. It is a failed run, retained under
`local/graphics/foundation-backing01/static-run01/`; no visual acceptance follows
from that image. Bevy's PostUpdate material collectors ran before the old Last
restore, allowing the new material binding to meet a retained pipeline.

The correction moves restoration and its deferred verification before the native
mesh/material collectors in PostUpdate. A CPU fixture installs actual
MaterialPlugins, warms change detection, delivers ScreenshotCaptured in Update,
and reads native specialization lists for both success and error AppExit.
The previous Last order is its negative control. This fixture passed in the
418-test attempt03; Clippy then rejected its complex test Query signature.
A local test-only lint annotation is the sole subsequent change. The fresh gate,
build and six native runs remain required before accepting the correction.
A shader-layout label alone does not identify the failing entity: the front
adapter never swaps back at shutdown, and no corresponding front patch is justified.

Fresh attempt04 passed the required crate gate: 418 tests and Clippy, followed by
an actual baseline release build. Executable SHA-256:
`c3f44060b5b5647c0daca04e063d94cc683027942644c1eaec67eadf240c4b4e`.
All six native processes in `foundation-backing01/static-run02` completed with
no renderer errors, including after restoration. Control and Raw each selected
eight components, joined two visible ready targets and restored all eight in
both poses. Independent offline re-parsing agrees. Two additional ordinary-Off
captures match the historical G280 controls exactly in native RGB and PNG bytes.
These are bounded static results, not temporal or enhanced/DLAA validation.

Raw restores visible structural depth behind the panel. It also leaves a dense
lower-panel point pattern, more conspicuous than the solid control in both views.
The owner likes the source-pose Raw appearance; the successfully completed fresh
capture is pixel-exact to that liked image from the failed first run. Preserve
this approved visual direction. Remaining points cannot all be assigned to the
backing: front and foreground fence are separate fixed layers. The owner also
notes weak fence visibility in this view; distance/filtering is a hypothesis
requiring near/far controls, not a confirmed cause. Default material settings
remain unchanged pending broader coverage and the fence check.

## G285: foreground fence distance control

The owner noticed the weak foreground mesh in the liked Raw view. A new pair
holds the G283 SourceFront+Raw backing, fence material, AA, FOV and other settings
fixed. The closer authored camera translates eye and look-at by 12 m along a
previously resolved fence ray: the known first hit moves from 17.31 m to 5.31 m.
This is a bounded camera test, not an original matched view or exhaustive
collision survey. Both native processes finish successfully with strict ready
pipeline/restoration checks and no renderer errors. The far repeat is native-RGB
exact to the accepted G283 direction.

The closer image clearly shows connected diamond wire on the right foreground
fence, with visibility receding along the more distant sections. Distance and
minification therefore affect its visibility in this setup. This does not
isolate texture filtering, mip selection, thresholding, sample coverage or
background contrast, nor establish parity with the original. No thickness,
mask, AA or ordinary-material setting was changed. Private evidence:
`local/graphics/foundation-backing01/distance-pair01/`.

## G286: owner-requested approximately doubled wire trial

`--fence-wire-scale 1|2` defaults to 1. Scale 2 clones the diffuse image only for
`objects/concrete_fence_white_end_01`; other materials retain the original shared
image. Its audited 512x512 atlas has wire in [0,512)x[0,384). A radius-one 3x3
alpha maximum, periodic in X and clamped within that wire region in Y, increases
measured base horizontal wire runs from median 5 to 9 texels. This is roughly
1.8x, not an exact projected or perpendicular diameter. Radius two overshoots
at about 13 texels, so it was not selected.

The existing BC decoder supplies RGBA8. All decoded RGB bytes are retained;
only the wire-region alpha and its interior mapped mip alpha change. Guard band,
lower rail and concrete alpha stay unchanged, as do the final 1x1 source mip and
all other material image handles. The original game assets are never written.
Decoded RGB preservation is not a compressed-format sampling identity claim.

Admission reuses the existing static coverage Control validator and refuses
combination with the cutout-threshold pilot. The current baseline build is the
trial target. Feature builds inherit that validator's static native-DLAA
exception; it is not an independently validated enhanced thickness mode.
No moving, general-route or playable-default promotion follows from these
static trials. Keep this small comparison separate from smoke work.
Actual G286 captures complete in four successful native processes. Original-scale near/far images exactly match G285 native RGB; the thicker candidate improves diamond-wire visibility in both views, with residual distant fragmentation. 418 tests passed before the equivalent fixed-size-chunk lint correction; strict Clippy and the release build passed afterward. No extra moving matrix was run for this owner-requested small trial. Evidence: `local/graphics/fence-wire02/gpu01/`.

## Source-family sidedness (G331)

The owner found the Detroit fence visible only from the track side. Saved `object_simple_mesh` shader-group passes (normal, velocity/depth, CSM depth and cheap variants) all specify `cullFaceType=NONE`. The port had assigned Back culling to ordinary objects. Material-instance membership in exactly `#object_simple_mesh.fx` now carries that source policy into shared object material construction, across tracks. Other families keep their previous culling; this is independent of alpha coverage and wire thickness.

The family includes22 Detroit materials, including closed buildings and stand backing. Face-aware Bevy normals preserve current front lighting and flip newly visible back normals; source pixel shader uses vFace too, but exact original winding/sign and lighting equivalence remain unverified. Default547 and combined DLAA/paint555 tests plus strict Clippy pass. Matching native opposite-face captures restore the reverse wire; a420000-pixel front-wire ROI is unchanged. Other newly visible family backfaces and shadows do change the full image. An ordinary12-car Detroit run completes600ticks with default ornament LOD and automatic smoke replay. Static comparison temporarily disables ornament LOD because a separately identified static-reference lifecycle defect leaves its levels hidden; this override is not used by the shipped culling fix. All-track/device, exact source lighting, native-DLAA fence runtime and performance parity remain unverified. Private source evidence and the proposed capture poses are in `local/graphics/fence-sidedness01/`.

## Windowed original Detroit reference (G335)

A fresh original research-copy session reached Demolition Derby, Detroit
Demolition Stadium Long, with Jupiter Eagleray MK5. Temporary fullscreen=false
retained the owner's 1280x1024, medium quality and 2x MSAA settings. Instant
Replay provides an oblique track-side view of occupied stands: the dark
under-stand surface contains visible vertical/diagonal framing and apparent
openings; it is not visually equivalent to our flat opaque fallback. A separate
diamond-wire fence and its posts sit in front of that structure. This supports
restoring structural coverage while keeping foreground fence coverage a separate
problem. It does not prove the exact blend/depth/A2C implementation, establish a
matched-camera pixel comparison, or validate the original fence from its reverse
side. At the time of this reference, the port still had two ordinary opaque grandstand
exceptions. The later G337 shared-family adaptation below replaces them.

Private original captures: `local/graphics/original-stadium02/windowed01/`
`original-replay-foundation01.png` and `original-replay-foundation02.png`.
The game closed normally, and the sole temporary hardware-settings change was
restored with the original SHA-256. Steam installation and profile saves were
not modified by the comparison tools.

## Shared family coverage (G337, selected runtime validation)

The shared adapter selects permanent typed materials from the existing exact
`object_simple_mesh` membership, including placed and breakable parts, and
removes both grandstand-name Opaque exceptions. Ordinary glass-family sheets
return to the existing Blend adaptation. This is separate from source-glass
depth/velocity parity, which remains open. Coverage is shared across the source family; the limits below remain explicit.

The candidate routes actual4x forward attachments to filtered raw-alpha A2C and
actual1x forward/camera-prepass attachments to strict alpha greater than0.25.
The latter borrows a saved cheap source variant's coverage rule while retaining
ordinary PBR RGB; it does not establish original runtime variant selection.
Selected CSM pixel bytecode additionally kills alpha below0.5, with equality
preserved; the local shadow shader now follows this rule, preserving shadow bias
and unclipped-depth behavior. Vertex alpha, source diffuse alpha/UVs and mips
remain part of coverage. Selected actual baseline and native-DLAA runs validate material admission and
shader specialization. Extreme minification and all devices remain unverified.

Normal initial spawning and RawMaterial batching replace diagnostic component
swaps. Deferred, ambiguous point/spot depth roles and4x camera prepasses are
explicitly outside this adapter; the current baseline does not request camera
prepasses and native DLAA requests1x depth/motion. Legacy exact-panel probes
remain incompatible with this adapter rather than silently changing their controls. The original
comparison and selected ordinary, native1x and Donington controls are recorded below.

Corrected source passes553app tests, strictClippy/featurebuild and actual
Detroit wide/opposite-face baseline captures, common baseline native-DLAA wide,
ordinary twelve-car driving and another-track Donington native-DLAA drive.
The enhanced-profile STK request failed CLI admission before rendering; it was
corrected to the existing general baseline DLAA path, with failure evidence kept.
Selected images restore framing/openings and keep the foreground net; fine
patterns remain and extreme-mip/moving-camera/device coverage is not established.
All ordered player/input/handling/deformation records in the matched Detroit
ordinary run equal the previous control. Prepared counts are24parts/8materials
for Detroit and12/4 for Donington, not an inventory of every queued family draw.
Private evidence: local/graphics/foundation-general01/ and
local/graphics/foundation-source-family01/. Fresh-main integration is recorded
separately in G337.

After integrating mainF644, the default crate gate passes555tests and Clippy;
combined DLAA/paint Clippy and release build also pass. Three fresh windowless
runs retain the exact wide static image, preserve all four recorded player
families in ordinary twelve-car driving and render a120-frame native-DLAA BMW
smoke sequence with the new particle material. Selected dense frames obscure
glass/lenses/ground without the prior isolated cutouts. This integration check
has no new Off arm or exhaustive temporal/device claim. Compiled source88dbfa20,
EXEcd2139b4; full hashes/receipts are in G337 and ignored local/graphics/
foundation-source-family01/build03/ and foundation-general01/integration-f644-01/.


## Forward mesh coverage with a deferred view

The shared source mesh material selects forward shading. A camera that publishes
a deferred G-buffer still supplies a forward view binding for that buffer.
G406 distinguishes the forward binding from the prepass that writes it.
The source mesh coverage uses its existing single-sample forward shader in
the mixed view. Two Washington Enhanced controls complete ordinary driving
with and without the deferred view. The descriptor tests also preserve the
existing rejection of true G-buffer writes by this material.

## Animated signs and projected scenery

Static inspection of the shipped rigid programs separates two scenery material inputs from the
display grade. A registered frame establishes two timer values below; the clock origin
and its behaviour over a race remain open.

- **Animated signs.** `object_animated_emissive` uses UV0 for its base and specular maps. The
  emissive sampler uses the separately animated UV1. For `N = numberOfFrames`, `F = frameRate`
  and `P = pauseBetweenFrames`, the vertex program wraps the timer over `N/F + P`, converts the
  elapsed time to a frame, and clamps to `N−1` during the pause. It adds that frame to `UV1.x`
  and divides by `N`; `UV1.y` is unchanged. Before wrapping, it adds the untransformed
  vertex normal's x component when `synchronise <= 0.5`. This is a per-vertex input, so it
  cannot be replaced by a global base-UV scroll.
- **Saved sign cases.** The four racing object libraries have 15 animated-emissive materials
  (Shibuya 9, Haruna 2, Yokohama Docks 3, Milan 1). The Milan `shop_sign_a_01` bank has four
  frames, 1 fps and a one-second pause. Shibuya covers unsynchronized eight-frame signs at
  4/5/10 fps, synchronized flashing lights and directional signs, and a one-frame blimp with a
  saved rate of zero. A port must admit the static-frame case without dividing by the rate.
  The shared object loader now retains the authored UV1, and the animated material selects the
  atlas column at each vertex in forward and deferred colour draws. The base material still uses
   its original UV0 and emission radiance. The forward and deferred layouts bind the scene
   clock at their respective view slots. Depth, motion and shadow variants keep their stock
   vertex program. A static one-frame bank uses UV1 directly; a missing UV1 or invalid atlas
  keeps the existing material. The port uses Bevy scene seconds and zero for an unsaved
  `synchronise` value until the original's effective defaults and timer can be measured.
- **Projected scenery.** `object_projected` passes its authored UV0 straight through to
  `TDiffuseAlphaMap`, with output alpha from that sample. The projected input is `TShadowMask`:
  the program uses its red lane in the direct-sun weight and adds its RGB contribution before
  multiplying by the diffuse. It then applies the distance fog, starting at 30 m. A material
  rename to a scene decal would change the wrong input. Milan's arch and marquee and San
  Francisco's projected meshes give independent scene checks for that screen-space input.
  At the pixel program boundary, the fixed AO scale applies only to ambient and backlight;
  projected RGB comes from the GBA lanes. The mask coordinate uses the post-divide screen position
  and a **0.9-texel** offset, while diffuse uses authored UV0 with unmodified alpha. An
  independent parameterized comparison reproduces this over 2,048 inputs, including a
  position-dependent mask. This does not yet identify the ordinary-window pixel owners.
  Shibuya's installed object library binds this group only to four horizon prototypes.
  G428 includes two rigid calls for `horizon_02_a`: their c0–c3 origins match placements
  1509 and 1510 within 52 µm. Two additional instanced calls submit five and three
  instances. This group is therefore not a source candidate for the nearby lower
  facade materials in that Shibuya object library.

The port's Milan sign completes a full cycle with the same transition indices in the Type2
output and a separate Type2-disabled control. The ordinary Shibuya window admits all nine
materials, and a deferred Milan capture confirms that the composed shader advances the atlas.
For native parity, record the sign texture's UV1 and selected frames through a full cycle
before Type2 and compare the final picture. A synchronized sign, the paused Milan sign and the
static blimp distinguish the shared cases. For projected scenery, compare the sampler
contribution on the same visible surface under light and shade.

### Registered animated sign samples

**Matched GPU follow-up.** With both clocks at 214.4888 s, `loaded02`
compares ordinary PBR against encoded fixed lighting with the recovered
emission levels. This comparison includes both changes. On the fixed
4,004 / 1,908 pixel interiors below, RGB8 MAE fell from 45.856 / 41.030
to 12.912 / 6.314 before Type2 and from 56.767 / 82.327 to 15.410 /
5.025 in the final image. Clipping fell from 879 / 172 to zero on both
interiors, with no change to scene alpha. The facade, stripe and car
rectangles were unchanged before Type2. The bound gain changed from
5.65234375 to 5.8984375.

Under atmosphere event 4978, the two 30-index draws 4951 and 4959 bind
176-byte light blocks and BC1 UNORM base, emission and specular maps
with repeat addressing and 4×, 2× and disabled anisotropy respectively.
For each sign the first eight of ten base levels and all seven emission
levels match the reference uploads by hash. Nine specular levels are
bound; these are not part of that upload comparison. Evidence:
`local/lighting-integration01/loaded02/stores/atlas-light.json` and
`sign-bindings02/validated.json` under the same build. The event numbers
and single-level emission below refer to the earlier control.

The fixed-light replay isolated the texture operations. Identity and
restore reproduced the original scene and merge byte for byte; scene
alpha was constant. Values below are pre-Type2 RGB8 MAE in the same
interiors, with other inputs held fixed.

| Sampling control | First sign | Second sign |
|---|---:|---:|
| Fixed lighting, normal sampling | 12.912 | 6.314 |
| Emission forced to level zero | 19.050 | 9.048 |
| Specular suppressed | 12.912 | 6.314 |
| Diffuse coordinates −½ pixel | 10.909 | 4.804 |
| Emission coordinates −½ pixel | 4.679 | 2.978 |
| Both coordinates −½ pixel | 3.492 | 1.712 |
| Both coordinates +½ pixel | 22.286 | 11.078 |

Forcing emission to level zero brought back five and two clipped
pixels. Specular had no measurable effect **at this angle**. Moving
both samples by minus half the sum of their local derivatives gave
2.891 / 0.945 RGB8 MAE for the sRGB-encoded merge against the reference
final. This probe changed neither triangle coverage nor the camera;
the shared registration hypothesis also has independent support on
[marking edges](ROAD_MATERIAL_RESPONSE.md#separating-marking-colour-from-edge-alignment).
Evidence: `local/lighting-integration01/loaded02/atlas-phase02/{verification.json,scores.json,phase-ru.png}`.

Across 18 installed object packages, four contain animated materials.
All streams of each eligible definition have a normal and at least two
texture-coordinate channels. No definition mixes layouts between its
streams. This checks source attributes, not runtime resolver admission.

| Location | Definitions / eligible | Streams (all) | Map slots / distinct views | Repeated BC bytes |
|---|---:|---:|---:|---:|
| Milan | 1 / 1 | 4 | 3 / 3 | 0 |
| Haruna | 2 / 2 | 8 | 6 / 3 | 54,640 |
| Shibuya | 9 / 8 | 35 | 24 / 19 | 305,888 |
| Yokohama Docks | 3 / 3 | 11 | 9 / 6 | 229,392 |

The Shibuya set matches all eight fixed materials in the registered
`loaded03` log. Three signs share one specular source and two barrier
definitions share three maps. The count assumes full-resolution BC,
by package, source, sampler and mip prefix; it is not measured VRAM.
Identically named chevrons in Yokohama and Shibuya have different
filters and emission levels. Do not share by filename alone. See
`local/lighting-integration03/atlas-consumers01/verification.json`.

The G428 port capture has two layers at each of eight HDR probes. The
last draw (8056) is the three-vertex atmosphere pass. Looking only at
the last draw would miss all the geometry underneath it.

| Port event | Probes | Installed material | Base / emission | Projected reference draw |
|---|---:|---|---|---:|
| 8025 | 4 | `animated_sign_01_shader` | `sign_mix_01_d` / `sign_animated_01_e` | 93816494 |
| 8037 | 2 | `animated_sign_02_shader` | `sign_mix_04_d` / `sign_animated_02_e` | 93816522 |

All ten compressed base levels and the single emission level **in the port**
match the installed payloads for each pair. Both use the animated UV1 vertex function and Bevy's standard
colour fragment. The six points project inside triangles 0 or 1 using
the corresponding saved c4–c7 transform and outside the other sign.
This tests projected geometry, not original per-sample depth ownership.
The two remaining probes near (380,428) pass event 7574, with a bindless
table including the eleven-level `sponsor_event.pssg#sponsor_01_d.tga`.
Table membership alone does not establish a texture lookup.

The later `loaded03` LOD1 lamp-on capture resolves the board's actual
material. For event 4442, instance 366 selects slot 318 (low half of
the word at offset 152, stride 176). Its 124-byte table entry selects
material 318, texture 143 and sampler 143. All 11 BC1 sRGB mip hashes
match `sponsor_event.pssg#sponsor_01_d.tga`. Both axes wrap at 16×.
All 40 HDR probes under the ten [meter samples](ROAD_MATERIAL_RESPONSE.md#running-lights-at-two-detail-levels)
pass the board and atmosphere draws. Four near the upper edge also
pass eight later events. A separate FP16 read before and after each
event shows that only 4442 changes RGB at these positions. Its 40
values survive to the input of `encode_scene_rgb10`. Applying the
display transfer and packing reproduces all 120 RGB10 components and
all 30 MainDS components. This identifies the last colour change in
the **port**, not the reference.

Of twelve 252-index object streams, only `!A/`, `!F/` and `!/+` match
the entire ordered position, normal, UV and index sequences. They are
the direct, alternate and physics references to `sponsor_major_2b`,
`sponsor_01_d!1`. Geometry cannot distinguish these LODs. The similarly
named `sponsor_01_d!2` streams have the same topology but different
attributes. Only placement 1844 covers the probes. Reference draw
93820528 has 168 vertices and 84 triangles; maximum position and basis
residuals are 0.000004 m and 0.000044 respectively, and projected bounds
agree to 0.006 px. Its pixel program is shared with `object_barrier`.
The wrap samplers use 8× and 1×, consistent with the external diffuse
and local `objectstextures.pssg#sponsor_02_s.tga` metadata.

The managed allocations bound at this draw also match by content.
For S0, creation 83770561 supplied **nine** BC1 levels (1024² to 4²)
matching `sponsor_event.pssg#sponsor_01_d.tga`. For S1, creation
83918046 supplied **seven** (256² to 4²) matching the local specular
map. The two smaller package levels of each are absent from these
allocations. Match copies by destination within the lock interval:
interleaved calls can separate a copy from its unlock. This identifies
the maps, not which of the three equivalent geometry aliases was drawn.
See `local/lighting-integration03/bank-uploads01/verification.json`.

In the tested build, `read_maps` skips external packages. The ordinary
barrier branch needs **both** inputs and falls back to standard shading.
Check the full owner-qualified pair, preserving any scene overrides and
the independent probe path. Evidence under
`local/lighting-integration01/loaded03/lamp-lod01/`:
`board-slots01/verification.json`, `board-join01/join.json`,
`board-join01/native-meter.json`, `board-writes01/{verification,chain}.json`,
`board-crop.png`.

**Isolated material attachment.** The proposed resolver looks up both
maps by package and texture name after scene upload. A missing map or
filter leaves the standard material in place. A setup-local cache keys
the encoded views by source handle, filter and optional emission mip
prefix. It publishes only complete sets. This avoids loading the local
half of a mixed pair early, which could bypass an override or convert a
mobile texture to RGBA8 before device selection.

The `bank-attach01` host ran the candidate ordinary selector, binding
and attachment code in a Bevy world with **synthetic parts**, supplied
device flags and actual texture data from the 18 object libraries.
54 complete external pairs × two main instances × two timeline buffer
capabilities produced 216 attachments. Each repeat shared its material
and retained the original shadow base. The other 1,814 parts kept the
standard material, including all 290 route-probe copies. Controls included
unbound pairs, missing specular sources, limited layout, missing UV0,
unlit, blended and untextured parts. This does not test a scene's actual
part population, GPU layout or the board's resulting brightness. See
`local/lighting-integration03/bank-attach01/verification.json`.

**Finalized scenery textures.** For external fixed-light barriers, the
scene now resolves both texture handles after overrides and device selection.
The loader still takes each sampler from its own package. The binding
requires the complete pair, including metadata, and the same layout
capability checks as the local path. Route copies do not inherit that
external main-view material. Animated signs share the scene's encoded-view
cache; the optional mip prefix is part of the key.

The installed-data host (`local/lighting-integration03/bank-installed04/checked.json`)
checked 18 libraries with full and reduced mips on BC, ETC2 and RGBA8
policies. Of 58 definitions requesting external maps, 54 resolved. The
four incomplete Istanbul definitions correctly published nothing.
Sixteen of 311 local/local definitions had nonzero environment colour
without an occlusion map and were already excluded by the material reader.
Across the six configurations the Shibuya board used 8× diffuse and
1× specular. Animated sign requests → distinct handles were 24 → 19
in Shibuya, 6 → 3 in Haruna, 9 → 6 in Yokohama and 3 → 3 in Milan.
These are host-side asset counts, not measured GPU uploads.

**Matched running-light frame.** On the same registered LOD1 Supra,
clock and enabled running lights, the external-pair build (`loaded04`)
restores the red lettering on the blown-out board. All 40 final RGB
samples improve (mean absolute channel error 123.50 → 11.48 on 0–255).
Full-frame error falls from 3.746 to 3.410. The frozen asphalt-only
support improves from 2.089 to 1.513, including a smaller chroma residual
(0.397 → 0.362). The 1,494-pixel stripe improves from 8.979 to 7.125.
Across the broader marking support the 1,777 interior pixels improve
from 7.230 to 4.828 but the 4,546 boundary pixels regress from 13.390 to
13.709. The car rectangle improves from 1.754 to 1.589. These are final
image measurements, including adaptation. In the separate LOD0 lamps-off
control the upper-city error drops from 5.570 to 5.400, while both road
rectangles, the stripe rectangle and the car retain their previous scores.
Evidence: `local/lighting-integration01/loaded04/registered/lighting.json`
and `lamp-lod01/final01/{scores.json,final-ru.png}` under the same run.

`lamp-lod01/partition01/scores.json` separates the effects. The same 750
packed pixels change at both LOD0 lamps-off and LOD1 lamps-on, with
identical old and new values at those locations. RGB changes at 749,
two-bit alpha at 747, all within x=346–600 and y=413–439. The actual
gain stays at 5.8984375 in the first pair and changes from 5.65234375
to 5.8984375 in the second. With the old gain, changing alpha after RGB
changes 300 stationary Swig samples. Neither the changed pixels nor their
four-tap footprint intersects the fixed road, marking, facade or car
supports. With the new gain, all 1,494 stripe samples change in the
second pair. This is a CPU Swig attribution, checked to one RGB10 code
against the old lamp-on GPU store; it does not simulate the bloom chain.

In the LOD1 lamp-on replay, event 4430 has the same indexed geometry as
4442 before the change. It supplies all 40 final HDR RGB values at the
ten downsample centres. Nine later events leave them unchanged. Conversion
reproduces 120 RGB10 components and the next reduction reproduces all 30
RGB8 components. The two bound BC1_UNORM images match the original uploads
through 4×4 (9 diffuse and 7 specular levels); the port also carries 2×2
and 1×1. Both axes repeat. Diffuse uses 8× anisotropy. The Vulkan capture
reports zero for the disabled specular anisotropy field: wgpu-hal 29.0.4
leaves it unset for an authored clamp of one. Preserve the raw field and
check the effective clamp separately. Six wrong-filter, wrap or missing
mip controls failed as intended.

The GPU meter changed from 24 to the original 23. Of 55 changed MainDS
texels, exchanging only the ten on the board reproduced that step in
**both directions**. Exchanging the other 45 left both meter codes alone.
Full exchanges and restores reproduced all four downstream reduction
targets byte for byte. This substitution isolates the meter, not the
adaptation history or bloom. In the actual renders the board's mean
absolute RGB8 error fell from 63.65 to 6.77 before Type2, from 138.64
to 13.66 in Swig and from 123.50 to 11.48 at final. Asphalt, stripe and
vehicle pre-Type2 samples did not change.

Evidence: `local/lighting-integration01/loaded04/lamp-lod01/`:
`board-writer01/checked.json`, `board.json`, `meter01/scores.json`,
`swap01/verification.json` and `board-ru.png`.

Both signs have 8 frames at 4 fps, zero pause and zero synchronise.
The saved vertex c16 timer is 214.4888 s; the port globals buffer holds
8.85814762 s. With the installed local normals these select front-face
columns **1 and 3** respectively, counting from zero. The two measured
reference samplers use repeat and 4×/2× anisotropy for base/emission,
matching their packages. Both port samplers are repeat 16×. Time,
filtering and radiance must be isolated before correcting brightness:
these signs lie inside the [meter-sensitive tile](ROAD_MATERIAL_RESPONSE.md#why-the-stripe-changes-after-exposure).

Substituting only the vertex function's clock argument changes 1,980
RGB10 pixels. The two front quads were projected from the saved geometry
at integer reference pixel centres. Eroding the union of each pair of
triangles by two pixels leaves the following fixed supports. The footprint
is the median pair of singular values of the perspective-correct UV1
gradient in atlas texels per screen pixel, not the sampled mip level.

| Draw | Interior | Footprint | Pre-grade RGB8 MAE, port time → reference time | Mean RGB, reference / matched port |
|---|---:|---:|---:|---:|
| 8025 | 4,004 | 2.69 × 2.67 | 45.25 → 45.62 | 49.34 / 90.31 |
| 8037 | 1,908 | 4.77 × 2.93 | 66.38 → 41.01 | 42.06 / 82.06 |

The changing support over eight clock phases and the reference time
contains 4,259 pixels. Substituting reference time improves its MAE
61.85 → 50.00 before grading and 80.18 → 70.13 at merge versus reference
final. All variants read meter code 23 (CPU estimates 22.779–22.925).
Neither road rectangle, the stripe rectangle, the car nor the separate
facade rectangle changes at either stage in the matched pair. The time
experiment corrects which sign artwork is visible, but leaves both signs
too bright. Both emission maps have only one level in the port capture;
the source packages declare eleven. A declared level count alone does
not specify how much of a padded rectangular chain to upload.

**Isolating the two inputs.** At reference time, zeroing only the RGB of
the emission sample removes all 878 and 172 full-scale pixels in the two
interiors. With only the base sample's RGB zeroed, 869 and 161 remain.
Neither test changes alpha, Day, UV selection or sampler settings. The
shader is shared, so the results below use the same projected interiors
rather than a count of all pixels changed anywhere in the image.

| Colour inputs at fixed time | 8025 mean / MAE | 8037 mean / MAE |
|---|---:|---:|
| Both | 90.31 / 45.62 | 82.06 / 41.01 |
| Base only | 44.93 / 25.82 | 60.70 / 34.43 |
| Emission only | 81.74 / 42.50 | 50.52 / 24.13 |
| Neither | 21.01 / 40.11 | 20.77 / 26.90 |

These are pre-grade RGB8 values after the atmosphere pass. Removing
emission loses the illuminated detail. A single global emissive scale
would also leave the second sign's over-bright base untreated.

**What the reference actually uploads.** For each texture bound at
S0 and S3, start at the last successful creation of that texture address
before the draw. Earlier uses of the same address have different contents.
The four DXT1 managed textures use direct locks. All 30 lock addresses,
pitches, copy sizes, SHA-256 digests and unlock levels match the contiguous
prefix of their respective installed payloads.

| Input | CreateTexture calls | Uploaded levels | Last level | Used / stored bytes per texture |
|---|---|---:|---:|---:|
| Base | 83844802, 83861377 | 8 | 4×4 | 174,760 / 174,776 |
| Emission | 83873522, 83915251 | 7 | 16×4 | 174,752 / 175,800 |

The last emission level starts at offset 174,720 and occupies 32 bytes.
No upload uses the remaining 1,048 bytes. This establishes the usable
prefix on these two atlases, not the encoding of the unused tail or
the validity of arbitrary rectangular payloads.

**Sampler comparison.** On the same submitted frame at 214.4888 seconds,
changing only the two signs' base/emission anisotropy from 16×/16× to
4×/2× retained ten base levels and one emission level. Both address axes
repeat. The control reproduced the fixed-clock image exactly. The change
affected 5,609 scene pixels in the upper city; the road, stripe, separate
facade and car controls were unchanged. Day and scene alpha were identical,
and both meter codes were 23.

| Projected interior | Pre-grade RGB8 MAE | Merge vs reference final MAE | Full-scale pixels before grading |
|---|---:|---:|---:|
| 8025 (4,004 pixels) | 45.624 → 45.607 | 57.188 → 57.100 | 878 → 879 |
| 8037 (1,908 pixels) | 41.009 → 41.027 | 84.798 → 84.827 | 172 → 172 |

The sampler settings alone do not account for the excess light.

**Emission levels in isolation.** Replaying the same two 4×/2× material
bindings with seven emission levels instead of one reproduced all 14
per-level hashes from the upload ledger. The base levels, address modes,
clock, scene alpha, Day and meter (23) were held fixed. The first face's
pre-grade error rose from 45.607 to 47.698, the second from 41.027 to
43.396. Full-scale counts fell to 730 and 171. The merge errors rose to
66.071 and 85.937. Neither the number of clipped pixels nor a correct
upload alone establishes a match.

**Lighting check on the two faces.** A separate CPU calculation uses the
draw transforms and constants, perspective-correct UVs, the measured
animation phase, and the complete-block texture levels. It evaluates
direct light plus fixed AO on ambient and backlight only. It adds
coloured emission before mixing in distance fog. The projected channels
are clear and the specular dot clamps to zero on both faces, so this check
cannot establish the response of either term in a different scene.
The distances average 118.31 and 132.09 m, the fog weights 0.1766 and
0.2000. No light coefficients are fitted in the table.

| Sampling or lighting change | Face 8025 pre-grade RGB8 MAE | Face 8037 |
|---|---:|---:|
| Integer pixel centres, filtered display codes, complete lighting | 0.831 | 1.818 |
| Filter in linear light and encode the sample | 4.623 | 2.427 |
| Omit fog | 8.478 | 6.639 |
| Omit fixed AO | 5.791 | 9.876 |
| Omit emission | 32.561 | 16.144 |
| Use half-integer centres with the same projection | 13.085 | 6.582 |

These are comparisons against the reference on the same eroded interiors.
The trilinear approximation uses the geometric mean of the footprint axes.
The centre test measures registration sensitivity; it does not justify
shifting a scene or material. Compare the forward renderer separately,
including the atmosphere pass, and preserve the ordinary fallback for
unresolved inputs.

## Light beams over the sky

Shibuya's `object_laser` cards are the only ones of their kind in the track archives. The original
draws them with `SRCALPHA`/`INVSRCALPHA` and never sets `SRGBWRITEENABLE`, so the blend runs on
display values. DRIG's targets are linear. The same opacity there made a faint beam over the black
sky about twice as bright as in the original's back buffer.

`display_blend.wgsl` converts a card's display colour and opacity into a premultiplied blend
(`ONE`, `ONE_MINUS_SRC_ALPHA`) of the linear target. The exact result is a curve over the
background; the function returns the line through it at the display values `dark` and 0.9. The beams
use `dark = 0`, which is exact over a black sky. A material that can read the scene should instead
do the sum on display values itself, as the reduced smoke does
([TYRE_SMOKE_RESEARCH.md](TYRE_SMOKE_RESEARCH.md) section 7.4).

## Scenery ripple motion

The Milan07, SF08 and SF12 captures contain 11,228, 28,621 and 21,239
draws using the ripple vertex programs across all passes. Each active
program aliases `object_animated_ripple`, `object_emissive_ripple` and
`object_ripple_no_specular` (or their instanced counterparts). This
identifies the deformation, not emission. Of the Milan submissions
3,925 are instanced. None of the three traces uses the identified
animated-emissive atlas or laser vertex programs in a successful draw.
These captures therefore cannot establish a sign timer during a pause
or replay. The port's atlas still reads render time. The live ripple
clock holds during both; [replay](REPLAY.md#wind-presentation-in-replay)
shows the earlier ripple controls at the displayed race time.

The installed `object_animated_ripple`, `object_emissive_ripple` and
`object_ripple_no_specular` groups share the same vertex programs at each
matching rigid or instanced colour, velocity/depth and shadow entry.
The deformation is in model space. With vertex position `p`, vertex red
`r`, model origin `origin` and the model's unnormalized world Z basis `Z`:

```text
phase = wrap_to_pi(p.x * sinscale + origin.x * origin.z + timer)
offset = r * (sin(phase) * magnitude + dot(Z, winddirection) * windmagnitude)
deformed = (p.x, p.y + abs(offset), p.z + offset)
```

Colour retains the authored UVs and the transformed **undeformed** normal.
The velocity program transforms the same currently deformed point through
the current and previous matrices. It does not evaluate a second ripple
phase for the previous point. The directional caster uses the deformed
position and authored normal for the slope term. These entry points are
separate from cheap reflection techniques: follow the actual group's
pass configuration. `object_emissive_ripple` has mask 16, but no mask 32;
the rigid `object_animated_ripple` likewise has no mask 32, while its
instanced group does.

The six groups receive prepared global controls. `0x0097D400` initializes
their names and endpoints; `0x009790E0` resolves the five parameter slots
and attaches the WindPlugin. Each material update (`0x0095E330`) calls
`0x0095DE20` for ripple. It uses `step = max(abs(step), 0.001)`, samples
the ambient wind service at world origin, and normalizes its direction
when the speed is at least **0.0001**. The target state is:

| Control | Speed ≤ 1 m/s | Speed ≥ 7 m/s |
|---|---:|---:|
| Phase rate (rad/s) | 4 | 12 |
| `magnitude` | 0.10 | 0.20 |
| `sinscale` | 0.80 | 0.80 |
| `windmagnitude` | 0 | 0.80 |

Between the endpoints it interpolates linearly in wind speed. The new
state moves from the previous state toward the target by
`pow(0.01, 1 / (60 * step))`. The phase advances by the resulting rate
times `step` and wraps at `2π`. Direction comes directly from the
normalized query; without the wind service, it is zero and the four
smoothed controls hold their previous values. The separate pixel
`EmissiveTime` remains **3** in the observed Shibuya ripple draws.

In the retained Shibuya G428 consecutive frames, all seven main-colour
ripple draws in each frame receive the same controls. Phase advances
**3.503590 → 3.897045**, `magnitude` **0.1743503 → 0.1745406**, and
`windmagnitude` **0.5948023 → 0.5963253**. The live direction agrees with
the track's saved base direction within **3×10⁻⁷** per component at the
origin. The phase and recovered rate imply about **39.49 ms** for this
render update; this is an inference from shader constants, separate from
the measured Lacetti frame step. None of the **62** matched material
instances in the retained six-package census saves any of the five
vertex controls.

### Placed scenery in the ordinary renderer

The renderer selects the three ripple families above and their instanced
variants by shader group. In the 18 installed object banks, six use the
animated or emissive groups. The placement survey found 427 populated
draw/LOD entries across 44 layouts. In 26 entries every referenced red
weight is zero. Those keep the original static geometry. The survey
found no placed `object_ripple_no_specular` or separate instanced-group
fixture, and no direct rigid entity draw with a ripple material.

`scenery_ripple.rs` takes the original red weights before material
conversion can discard them. It keeps rest coordinates and the spatial
part of the wave shared across placements. Each placement owns the mesh
that receives the displacement. The control update samples the same
activated wind field as [track cloth](CROWD_ANIMATION_RESEARCH.md#field-age-scene-history-and-presentation)
at the origin and uses elapsed scene time before the current delta.
There is no dependency on a cloth actor being nearby or even present.
The controls start at their low-speed endpoints with zero phase, an
initialization choice rather than a measured startup state.

The CPU writes only positions from rest, leaving UVs, normals and
indices in place. The main view, depth and shadow draws can therefore
use the same deformation. Bounds include the maximum excursion for the
placement's Z scale. The separate cheap ornament probe uses the rest
mesh. The scene holds the last deformation during pause and replay and
restores rest geometry on restart. Replay does not carry a wind history.
This material path is distinct from the particle solver, tree-facing
cards and the rigid rods attached to course officials.

## Reflective scenery without an occlusion map

The G428 main view at 214.4888 s has a cluster of overbright sign backs.
The [city comparison](ROAD_MATERIAL_RESPONSE.md) leaves 3,170 unchanged
response pixels after the external barrier fix. Projecting 1,082
stream/placement combinations gave 528 intersections and no skipped
inputs. Matching the native main render target, shader, world transform,
index count and `EnvironmentColour` narrows the union to 3,135 of those
pixels. Footprints overlap. This is a geometric association, not
identification of the last port writer.

The eight placements cover 99.3% of the summed pre-Type2 RGB error
and 99.4% of the display error **within this 3,170-pixel support**.
The remaining 35 sites are at least 14 pixels in Chebyshev distance
from the covered response sites. Reprojecting the same streams at
integer centres and at each of the four ±¼-pixel offsets about the
port centre includes none of the 35. Only four intersect any other
eligible local no-AO reflector in the placement inventory (one pole
and three barrier sites). These are intersections, not a basis for
changing the shading of every building behind the signs. See
`local/lighting-integration03/wet-sign-edges01/edges.json`.

| Native calls | Placement | Surface |
|---|---:|---|
| 93817642 | 1671 | One-way sign |
| 93817661 | 1667 | No-stopping sign D |
| 93817680, 93817687 | 1676, 1677 | No-stopping sign C |
| 93817706, 93817727 | 1674 | Hydrant sign, two materials |
| 93817748 | 1592 | Generator |
| 93817948 | 1658 | Vent |

The 1,748-byte fragment program at creation 761 (`object_simple.cg.fp`,
SHA-256 `f93c6196392a92d80247dbf9f31623e03c40509d232240e24eda1256f8286510`)
reads diffuse, specular green, screen light and the scenery cube. The
fill multiplier is `fixedao_scale` (0.694 here); it does not attenuate
the direct sun. The cube multiplier is `EnvironmentColour` times
`2 * saturate(mask - 0.5) * (0.4 + 0.5 * grazing)`. The interpolated
normal drives the reflection. The diffuse term includes projected light;
specular and the environment contribution precede distance fog.

The old reader required an AO map for a nonzero environment on a plain
surface. Among 18 installed object libraries, 400 reflective `object_simple.fx`
materials in 15 libraries (26 here) have both local colour inputs and
no occlusion sampler. One additional pair uses an external bank and
requires independent binding checks. A declared but unavailable AO
sampler must not select fixed fill. The isolated candidate resolves
the two encoded views together from the final scene banks, keeps their
individual samplers and retains the original alpha mode. It is scoped
to the fixed-light main view. The barrier cutoff is specific to barriers.

Private evidence under `local/lighting-integration03/`: `wet-city-join01/candidates.json`,
`wet-simple-sources01/sources.json`, `wet-simple-app01/pins.json` and
`wet-simple-shader01/verification.json` (45 successful compositions and
one rejected selector). Eligibility and composition do not establish
visible improvement; verify actual bindings, pre-Type2 writes and the
ordinary dry controls before promotion.

**Shared diffuse materials.** `mapped_ornament::attach` keys a mapped
copy by the source shader name as well as the standard material, probe
choice and diagnostic selection. Two placements of one shader still
share a copy. Distinct shaders can select different specular masks
even when the base handle is the same. In the per-material night path,
each created copy follows its base's emissive colour; a one-to-one
lookup would update only the last copy. The shared timeline buffer
supplies its own scale. This is a defensive case: none of the 400
local fixed pairs above demonstrated conflicting specular masks for
one diffuse image within a library.

### Scenery that fell back to the engine's material

`mapped_ornament` gives a scenery material the original's lighting only when it knows the
material's shader group. Every other object material kept Bevy's own material, which adds a
physically based highlight and a stronger sun. On distant pale walls that reads as a glow: the
owner reported a round tower behind the San Francisco start.

A census of the `objects.pssg` of all 15 race tracks, and the disassembled pixel programs, gave:

| Group | Materials | Tracks | What its program does |
|---|---:|---:|---|
| `object_lod.fx` | 482 | 11 | `object_simple` with its specular lobe, fixed fill, no reflection. Its fill also has the factor `backlightColour.w`, which is 1 in a recorded San Francisco race |
| `object_projected.fx` | 122 | 8 | the same without the specular lobe; `horizon_*` buildings |
| `object_animated_ripple.fx` | 58 | 5 | specular lobe, fill not scaled by `fixedao_scale`; bunting and banners |
| `object_catseyes.fx` | 37 | 1 (Haruna) | `object_simple` with a reflection, plus 0.15 of the emissive map unlit |
| `object_emissive_ripple.fx` | 4 | 1 (Shibuya) | the night-emissive program with full fill; `EmissiveTime` is 3 |
| `object_simple_mesh.fx` with an `EnvironmentColour` | 63 | 12 | the program never reads that colour, so it is no reason to refuse the material |
| `object_barrier.fx` with an `EnvironmentColour` | 17 with the bent section | 5 | the same |

All of them now take the shared path (`PlainFill`, `EmissiveProgram::Catseyes` and
`unread_environment` in `mapped_ornament.rs`). Three smaller corrections came out of the same
comparison:

- Every program that reads the reflection cube doubles the lobe above half mask. The port did so
  only for glass and the two simple programs; the emissive, night-emissive and normal-mapped ones
  reflected half as much as they should.
- `object_simple_emissive` materials without an occlusion map (start-light boards, Milan's
  balloons, Shibuya's lit cones) use the fixed fill.
- Under the running clock of Le Mans, barriers and reflectors without an occlusion map take the
  ordinary fixed-fill path. Before, the clock mode refused them.

`every_scenery_group_has_its_program` reads all tracks and fails on a scenery material without a
program. Cloth, light shafts, the laser and the animated signs have materials of their own.
`object_simple_tint.fx` (one Milan Armco material) has no group in the shaderpack. At run time
`mapped_ornament refused=N ...` names what still keeps the engine's material.
`GRID_PLAIN_SCENERY=legacy` restores the old selection for matched pictures.

Left out: Le Mans barriers whose maps are in another bank. The night routes of Haruna run these
programs too, with the light of lamps and headlights added, except on phones
([NIGHT_LIGHTS.md](NIGHT_LIGHTS.md), "Scenery, terrain and road").

### Broken sections run the same pixel programs (row 671)

A tyre wall, an Armco section or a foam post breaks into rigid pieces and one
bent section, which is skinned to the pieces' bodies (docs/DYNAMIC_PROPS_RESEARCH.md,
"Port"). The bent section has its own shader group:

| Bent section | Standing prop | Used by |
|---|---|---|
| `object_simple_skin.fx` | `object_simple.fx` | tyre walls of seven tracks, some Armco, Milan's cushions |
| `object_barrier_skin.fx` | `object_barrier.fx` | Armco and tyre walls of twelve tracks |
| `object_simple_night_emissive_skin.fx` | `object_simple_night_emissive.fx` | foam posts of nine tracks |

In `shaderpack.pssg` each pair differs only in its vertex programs. The pixel
programs of the main pass (mask 1) and of the cheap passes (16, 32) are
byte-identical, with the same alpha test, blending and culling. So the original
draws a prop in the same colours before and after a hit.

The port admitted only the rigid names, and its pipeline refused skinned
meshes. The bent section fell back to the engine's own material: a black tyre
wall turned pale grey and flat. `mapped_ornament::rigid_family` now maps the
three names, the pipeline accepts skinned meshes without a source tangent basis
(no `_skin` group of the game has one), and the standing prop, its rigid pieces
and its bent section take their vertex channels from one function,
`dynamic_props::prepare_mesh`. Giving the section the channels alone, without
the material, changes nothing (the experiment of F1798).

### Keeping cutout depth while correcting material coordinates

The LOD0 lamps-off replay separates the RGB/material coordinates from
`base_color.a` after the standard material lookup. The colour-only arm
retains the original alpha for both the night cutoff and ordinary discard.
Neither projection nor the two-sample backing changes. Measure the main
D32 attachment at draw 4963, the last of four attachment uses from 4951
through the opaque interval. Draw 4978 samples it as a texture and cannot
serve as the depth attachment witness.

| RGB8 MAE | Baseline | Colour only | Alpha only | Both |
|---|---:|---:|---:|---:|
| Upper city before Type2 | 3.918 | 2.543 | 3.223 | 2.547 |
| Upper city at display | 5.597 | 4.109 | 4.857 | 4.112 |
| Facade at display | 5.215 | 3.177 | 4.293 | 3.177 |
| Changed-depth sites before Type2 | 5.220 | 4.863 | 3.190 | 3.236 |
| Changed-depth sites at display | 5.056 | 4.356 | 4.697 | 4.941 |

Colour alone preserves every recorded depth bit. Alpha alone, both and
both plus the road correction give the same 325 nearer depths, all in
the upper city, none in the facade mask. Adding shifted alpha to corrected
colour helps 214 and hurts 96 of those sites before Type2 but helps 114
and hurts 166 at display. Some colour changes also occur where this
depth witness is unchanged. Meter 23, gain 5.8984375, both reflection
maps and screen AO agree across all seven arms. Retain the original
alpha in the masked candidate. This is a fixed-frame shader replay;
it does not establish pipeline eligibility or temporal behaviour.
Evidence: `local/lighting-integration03/wet-cutout-phase02/{verification.json,scores.json,cutout-ru.png}`.

The eight-arm follow-up keeps the corrected road sample in place while
moving alpha for one family at a time. Two-UV scenery accounts for 313
changed depths and 961 pre-Type2 RGB changes, single-UV scenery for
12 and 12, animated signs for zero and zero. The two sets are disjoint
and reproduce all 973 pre-Type2 changes, all 2,467 Swig changes and all
12,196 merge and display changes. Of the 961 two-UV colour changes, 663
have no change in the recorded D32 value. Depth alone would miss them.

With original alpha and corrected road and scenery coordinates, upper
city MAE before Type2 / at display is 3.918 / 5.597 → 2.542 / 4.107.
The held-out asphalt region is 1.578 / 1.427 → 0.403 / 0.996. Whole
frame pre-Type2, Swig, merge and display are 2.771 / 5.056 / 4.134 /
4.133 → 1.896 / 3.887 / 3.356 / 3.355. These are `loaded02` replay
comparisons, not the combined markings or new fixed-reflector build.
Evidence: `local/lighting-integration03/wet-cutout-families01/{scores.json,colour-ru.png}`.

### Opaque scenery samples (G428, 16 December, experimental)

The centre and the two stored opaque lanes come from the LOD1 lights-on
marking replay. The UV-only comparison is a separate LOD0 lights-off replay.
Keep pixels only where both baseline colours agree, the opaque seed matches
the centre in depth and colour, both lane depths are positive, no lens or
later measured span wrote there and the original seed survives to pre-Type2.
Exclude the basic-material response and sites changing between builds or LODs.
This leaves 421,992 of 599,040 upper-city pixels. The two RGB10 samples
differ at 38,358. Their disagreement need not be a silhouette: different
interpolants or texture footprints also affect colour.

| Pre-Type2 RGB MAE, in 8-bit codes | Centre | UV only | Encoded pair | Linear pair |
|---|---:|---:|---:|---:|
| Common | 4.192 | 2.265 | 1.446 | 1.518 |
| Different lanes | 8.048 | 7.117 | 2.111 | 2.923 |
| Same lanes | 3.807 | 1.780 | 1.380 | 1.377 |

The pair columns model a resolve, not a measured native or application
output. Round the mean of the stored codes to nearest, ties to even.
For each normalized display channel `x`, the preceding store is reproduced
by `(floor(16384*x)*1023 + 8191) >> 14` on all 6,801,300 tested channels
on this GPU. Direct rounding misses 112,072 and 112,054 channels in the
two lanes. Among 19,237 held-out different-lane sites (alternating 32-pixel
blocks), UV-only → encoded pair is 6.940 → 2.101. Across 3,586 facade
split sites it is 9.320 → 1.899.

`local/lighting-integration03/wet-city-samples01/{scores.json,samples-ru.png}`
records the model. `wet-city-trial02` marks only eligible private opaque
replay outputs after alpha testing. Require matching centre RGB and depth,
zero main alpha, positive depths, three scenery markers and no lens writes.
Compare unmarked, marker-only, differing-lanes and both-lanes runs, including
true Swig and final and the ordinary dry gate, before considering a default.

#### Fixed lighting and the shared timeline buffer

The first eligibility test in `wet-city-trial02` rejected
`GRID_SHARED_TIMELINE`. That define describes the device's fragment
storage capability. It does not say whether the route has a clock.
`wet-joint01/joint/stdout.log` reports `timeline=false` for the sky and
crowd and `shared_timeline=true` for mapped materials. In the retained
`wet-cutout-families01` replay the two ordinary ornament shaders
(`f119696f`, `f06ddb5b`) each contain three access chains to `timeline`
at reflected Vulkan set 3, binding 26. The atlas shader (`4c922984`)
has none. These binding numbers belong to that capture only.

Within the 38,358 different-lane sites above, 33,463 respond to an
isolated UV change on those two ordinary shader families. The two
responses are disjoint **within this subset** and do not overlap its
road or atlas response. They account for 94.70% of the modeled net
reduction in absolute error (94.56% on held-out blocks). The UV-only
and modeled pair MAEs are 7.511 and 2.077 on the 33,463 sites, or
7.314 and 2.046 on the 16,712 held out. These are response masks;
they do not identify the last writer or prove a new frame result.

`wet-matrix02` therefore carries the actual fixed-light mode in the
material specialization key separately from storage capability. Only
the fixed opaque family and fixed atlas qualify for the marker, with
the same coverage, depth and lens vetoes. A clock-driven material on
a device without fragment storage must also stay excluded. See
`local/lighting-integration03/wet-matrix02/{support.json,matrix.patch}`.

#### Identical lanes can disagree with the centre

The two colour samples can agree with each other while both differ from
the centre. This matters at thin scenery edges. Restrict the earlier
screen-space comparison to ordinary or animated-atlas UV responses,
excluding road and ambiguous responses. Across 388,809 surviving sites
the pre-Type2 RGB errors for shifted UV, replacing only differing lanes,
and considering every pair are 2.311, 1.842 and 1.464 codes. On 194,234
held-out sites the corresponding estimates are 2.262, 1.807 and 1.425.
Of the 28,900 extra changes on held-out sites, 18,018 reduce error and
10,140 increase it. Of 250 affected 32 × 32 blocks, 239 improve and
11 regress. The extra changes account for 45.57% of the net reduction.

Depth gives a separate check. For a common plane, depth is affine in
screen coordinates. At the two diagonal sample offsets ±¼ pixel relative
to the translated viewport, extrapolation to the previous centre (+½,
+½) predicts `(3*z0 - z1)/2`. On equal-colour lanes separated by more
than 32 centre-depth ULPs this ordering agrees within eight ULPs at
169,999 fit sites, versus one for the opposite ordering. The held-out
counts are 169,252 versus one. Of the extra held-out improvement,
94.65% comes from sites **outside** this tolerance. The result is
consistent with a change of surface at the edge, but depth alone cannot
identify the writer. There is no depth threshold in the proposed
renderer. It checks all three ownership markers and the centre guards.

This is a prediction, not a writeback measurement. In
`local/lighting-integration03/wet-matrix-split02/`, `prediction.json`
records the depth sensitivity at 4, 8, 16 and 64 ULPs. `split-ru.png`
shows three windows selected by the port's fit pixels alone. The fixed
reflector changes are outside this model.

#### Lit atlas registration

The first combined executable activated the integer-centre colour
coordinates for the road and the two ordinary ornament families, but
not the lit atlases. Sharing a fragment shader does not share Bevy's
per-view material admission. `MainPassZeroAlphaMaterial` compares
concrete types. `ExtendedMaterial<StandardMaterial, FixedLight>` was
missing from the main view list, so its specialization did not see
`MAIN_PASS_ZERO_ALPHA`. The next diagnostic view includes that type. Keep a
policy-only control: clearing destination alpha can change the Swig
partition independently of where the colour sampler reads.

The rejected run still measures the other families. On G428, the
control, disabled span merge and disabled merge with zero cutoff all
reproduce the earlier scene endpoint. The partial trial binds 518
fixed-fill draws with shared timeline storage. Raw and filtered planar
maps and contact AO match the control. RGB MAE in 8-bit codes at the
scene endpoint before the original overlays:

| Region | Control | Without the sign coordinate change |
|---|---:|---:|
| Reflective scenery | 67.1624 | 4.2342 |
| Facade | 5.2154 | 3.1725 |
| Upper city | 5.3703 | 3.5962 |
| Held-out road | 1.3743 | 0.9341 |
| Sign 8025 | 15.4100 | 15.4066 |
| Sign 8037 | 5.0246 | 5.0363 |
| Frame | 3.2949 | 2.3823 |

These are real final captures, not the pre-Type2 two-sample model.
`local/lighting-integration03/wet-matrix-run02/non-atlas-final.json`
records the rejection and scores. The missing family must still pass
its own activation, alpha, sign and dry-track checks.

The same executable without the material-coordinate changes keeps
56/59 and exactly the accepted exceptions. The combined non-atlas
experiment fails Le Mans `lower-bay`: contrast 11.353 instead of 13
(−12.67%), versus 11.932 in the control. Its RGB8 mean absolute
error improves from 1.38 to 1.21; that does not waive the contrast
check. Le Mans reports zero fixed-fill attachments, while the two
ordinary ornament UV variants are active. Isolate the reflector path
with all coordinate experiments off. See `wet-matrix-run02/`
`stages-non_atlas.json` (renders and dry checks only).

#### Fixed reflectors in the main view

The isolated comparison keeps the original texture coordinates. The
shared path selects `object_simple.fx` with nonzero environment colour
and no declared occlusion sampler. It requires the complete encoded
diffuse/specular pair from the selected scene textures and a scenery
cube. An unresolved AO binding does not turn an AO material into a
fixed reflector. The barrier alpha threshold remains specific to barriers.

On the registered Shibuya view the isolated change reduces reflector
RGB8 MAE from 67.16 to 5.23 and roadside MAE from 17.33 to 10.93.
It preserves the raw and filtered road maps and the AO map. Both
variants pass the same 56/59 dry regions with identical Le Mans images.
See `local/lighting-integration03/wet-matrix-run02/render-fixed.json`.
