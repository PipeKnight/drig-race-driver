# Original GRID final-colour merge contracts

Static resource and instruction evidence for the original postprocessing chain;
not a completed renderer port or proof of live effect selection. G348, 2 November 2026.

## Selected resources and current engine gap

The saved ordinary `type2.xml` root selects **CheapFinalMerge**. The saved
`type2_noblur.xml` root selects **FinalMergeNoBlur**. An available block called
Merge2ColourBalance is not thereby the selected final pass. The purchased
`postprocess/shaders/postprocess.nefx` resolves both selected effects to loose SM3
pixel programs, with `vignette.vsh/main_singlePixelOffset` as their vertex program;
these are not entries in the common packed shader collection.

The ordinary merge takes blurred scene, bloom and softening. The no-blur merge
uses unblurred scene and additionally samples the green channel of speedLum's
output, with point filtering for that luminance input. The other three inputs use
linear filtering. Saved output inheritance does not establish runtime target
formats, sRGB state, active quality preset or transition selection.

Current enhanced rendering uses authored Bevy exposure, tonemapping and bloom.
The optional TrackGrade runs after tonemapping and explicitly converts its input
through sRGB for grading. Its current entry point also loads Donington's named
effect instead of resolving a general selected-track chain. These adaptations
must not be presented as the original merge. In particular, changing an arbitrary
bloom or tint multiplier cannot close this gap.

## Finite-input shader algebra

Let W=(0.212500006,0.715399981,0.0720999986), with prepared mix amounts kC/kB/kS.
The ordinary pass computes:

```
A = scene*kC + softening*kS
C = A + bloom*kB*saturate(1-dot(A,W))
```

The no-blur pass first computes S=scene*kC and reads luminance L from the green
channel. Its exposure factor is L, except when toggleThreshold>0 and L>1:

```
weight = saturate(max(S.r,S.g,S.b)-lumThreshold)*lumThresholdScale
factor = 1 + weight*(L-1)
A = S*factor + softening*kS
C = A + bloom*kB*max(1-dot(A,W),0)
```

Threshold scale multiplies **after** saturation. The no-blur bloom gate has no
upper cap, unlike the ordinary gate. Softening follows the thresholded scene.
Both then desaturate toward dot(C,W), multiply by prepared tint, blend toward
vignette colour using a smoothed radial factor, apply contrast and brightness,
and clamp only to the upper maxbrightness value. Output alpha is one. Neither
selected pixel program contains a gamma operation or a lower/nonnegative clamp.
This does not prove gamma is absent elsewhere in the original pipeline.

These equations describe finite-input algebra. Original partial-precision
instructions and different LRP/MAD and smoothstep associations are not bit-parity
contracts, and exceptional-value behavior has not been established. Original
half-texel sampling and vertex clip-position corrections also require deliberate
adaptation rather than copying offsets into Bevy fullscreen coordinates.

## One verified preparation edge: tint

The selected object's constructor at `0x00747C50` creates a parameter subobject
at offset +8. Registration/initialization at `0x00745DC0` gives tintAmount at
parameter+0x24 and packed tintColour at parameter+0x28. Update `0x00747D60`
normalizes unsigned colour bytes by its binary32 reciprocal of 255. Instructions
`0x00748358..0x0074839D` prepare:

```
preparedTint = 1 + tintAmount*(normalizedColour-1)
```

Binding method `0x00748450` maps preMultipliedTint to that prepared field; the
selected ordinary pixel program consumes c9, and no-blur consumes c10. This
supports the current lerp algebra for tint alone; it does not validate its
post-tonemap colour domain. Constructor amount zero yields neutral tint, but is
not proof of active effect defaults or XML override/interpolation behavior.

## Next boundary and retained evidence

Before a normal-path port: resolve upstream luminance preparation,
selected-route effect and chain policy, and actual input/output colour domains.
A small future merge kernel can take explicit prepared samples/uniforms; no new
general render-graph framework is needed. Arithmetic tests, uniform-binding
controls and real rendered comparisons would establish different things; none
has been run for a new implementation here. Row 77 remains open.

Private shader resources and full disassemblies stay outside public source:
`local/handoff/drafts/postprocess-next01/selected-merges01/` and `tint-binder01/`.
The three selected loose programs were disassembled once with the existing tool,
Python 3.14.4 and Microsoft-signed d3dcompiler_47.dll 10.0.26100.9606. Source files,
methods, complete bindings, hashes and the corrected tint address are pinned in
those packets. An independent instruction review confirmed the finite algebra
and its precision limits. No original process, new GPU test or default rendering
change was performed for this research.

## Contrast and vignette preparation (G348 continuation)

Named registration `0x00745DC0`, preparation `0x00747D60` and binder
`0x00748450`, joined to the selected shader constant tables, establish:

- Contrast passes directly from object+0x18 to CheapFinalMerge PS c6 or
  FinalMergeNoBlur PS c7. Brightness passes from object+0x1C to c8 or c9.
  The saved key is misspelled `brighness`; the binder uses `brightness`.
- `vignetteParams1 = (scaleX, scaleY, -0.0-offsetX, offsetY)`;
  `vignetteParams2 = (rotation, 0, 0, 0)`. These bind shared vertex c1/c2;
  vignetteShape binds c0. The negative-zero source constant matters for bit claims.
- Saved vignetteTransition is a scalar tau. The prepared shader vector is
  `(1/tau, 1-1/tau, 0, 0)`, binding Cheap PS c13 or no-blur PS c14.
  Source DIVSS has no local epsilon or clamp; upstream domain admission is unknown.
- Both selected pixel programs consume only prepared vignetteColourTL.rgb,
  normalized from unsigned packed bytes. Other corner colours/link flags and
  vignetteBlendMode exist in common metadata but are not consumed by these two
  programs. A four-corner gradient cannot be inferred from their presence.

For finite inputs, the selected programs form radial=saturate(dot(q,q)),
z=saturate(radial/tau+1-1/tau), and vignette weight=amount*z*z*(3-2*z).
The shared vertex prepares q with rotation, signed offsets, independent scales,
shape and its retained binary32 0.89 constant. Original instruction association,
SINCOS and partial precision remain relevant; these equations are not bit parity.

Constructor contrast=1, brightness=0, amount=0 and transition=1 establish only
initialization, not active XML overrides, interpolation or live uploaded values.
No new kernel, arithmetic test or rendered comparison was run here. Full static
bindings, signs, instructions, input hashes and limitations remain private in
`local/handoff/drafts/postprocess-next02/`. Live chain/route selection, viewport
and sampler dimension preparation, scene/bloom/softening/luminance inputs and
render-target/sRGB domains remain open.

## Dimension-provider association limit (G348 continuation)

A bounded named-binding follow-up located dimension setter `0x0072A920`:
it forms sampler0Dim from two unsigned input words and ones, then sampler0IDim
through RCPPS plus one refinement. Constructor `0x00733A70` installs its table;
caller `0x0073AA00` constructs it and invokes initializer `0x00733B80`.
That actual initializer resolves named depth-prepass resources and motion slots.
This establishes a concrete construction route, not its association with the
selected CheapFinalMerge/FinalMergeNoBlur inputs or exclusive subsystem usage.
The formal class and concrete input descriptor remain unresolved.

Separately, viewportDimensions is registered as semantic index 40; its numeric
producer is not established. Neither route proves window dimensions, a .4/W,H
correction, texture sRGB state or the selected merge render-target domain.
The next direct edge is the selected merge's actual input-handle resolver and
binder. Private source proofs: `postprocess-next03/` and
`postprocess-provider-association04/` under `local/handoff/drafts/`.

## Runtime graph, sampler aliases and output configuration

A bounded follow-up closes the declaration-to-runtime association, while actual
image attachments and their colour domains remain unresolved. The saved Type2
connections are still the selected resource contract: blur.out feeds inColour,
bloom.out feeds inBloom, and softening.out feeds inSoftening. These names are
XML graph aliases, rather than three hardcoded CPU texture bindings.

The generic BlockUnitInput reader preserves each alias and sampler name.
The runtime compiler at `0x008CA010` consumes a normalized description and creates
stages, maps input/output declarations, resolves external resources, wires
internal connections and propagates output configurations. Stage creation
`0x0089B440` consumes the declared shader-group name and optional factory name.
The selected CheapFinalMerge declaration supplies its shader name and no
explicit factory. This is a concrete source path from the saved declaration
to a runtime stage; it is not evidence of live quality or transition selection.

Input mapping `0x008C0950` retains separate runtime strings for graph alias
and shader sampler. Thus the selected inColour/sampler0, inBloom/sampler1 and
inSoftening/sampler2 associations reach runtime port records. Connection wiring
resolves producer and consumer stages and their named ports. Setter
`0x00883830` writes the consumer input's linked producer-output pointer and
clears its external-source pointer. That link identifies a runtime output port;
it is not yet the texture handle subsequently bound for drawing.

Output configuration resolution `0x008BE120` follows the output declaration's
referenced input. For a linked input it inherits the producer output's dimension
and format words; for an external input it obtains those words from the
resolved external resource. Helper `0x008B3320` applies nonzero explicit width
and height overrides, otherwise source scale followed by truncation toward
zero, and preserves format unless an override is specified. Numeric 0x23 acts
as an unspecified-format sentinel in this code; no D3D or DXGI enum name is
inferred from its value.

The selected merge output's config=inColour therefore has a real runtime
inheritance path. Its source reader defaults the two scales to one on that
path. This establishes where dimensions and format come from, but not their
actual values in an active frame. It does not prove Rgba8, Rgba16Float, window
size, padded extents, sRGB state or the viewport/sampler dimension uploads.

## Default-factory association and remaining boundary

The normal PostProcessPlugin resource callback passes its builder to
`0x00728670`, which parses a description, creates a group and invokes the
runtime build route. The group's stored builder is the same object whose
factory field is consulted by stage creation. Builder constructor
`0x008AC4B0` initializes its default-factory pointer at +0x108 to zero.

Stage creation may use a registered default factory at that field, or a generic
fallback when it is null. The actual active factory for selected CheapFinalMerge
has not been proved: constructor initialization does not establish that no
later writer or callback changes it. The fallback must remain conditional
source evidence. A nearby controller interface was checked and rejected as a
factory lead because its first target is an adjust-this destructor thunk.

The remaining source boundary is the actual default-factory registration,
then that selected implementation's output-image allocation and per-frame
port-to-sampler binding. Render-target and sampler sRGB/colour-domain state,
active chain/quality policy and luminance history remain open. These runtime
roles do not justify replacing the current authored grade or adding an unused
source-metadata module. Row 77 remains open; no kernel, Cargo/GPU validation or
original-process observation was performed for this follow-up.

Private evidence is retained in `postprocess-input-resolver70/`,
`postprocess-instantiation71/` and `postprocess-default-factory72/` under
`local/handoff/drafts/`. One shared-master decompile of `0x008CAFC0` completed;
other retained proofs use exact master method bounds or explicitly labelled,
table-authenticated instruction windows. Heuristic disassembly overruns were
rejected and preserved as limitations; neighboring functions are not proof of
the selected runtime path. The existing shader and scalar research was reused.

## External texture registration and CPU backing

The normal initializer registers its named `BackBuffer` resource through
`0x008A82C0`. This stores the resource in a new external-texture wrapper and
inserts that wrapper into the builder's named map. Resolver `0x00892E90`
searches the same map and returns the resource unchanged to the already
recovered external-port wiring. This closes the graph-name-to-resource-object
join; per-frame image-to-sampler binding remains unresolved.

The normal initialization path reaches descriptor setter `0x00BB1E40`, which
populates the resource fields used by the existing width/height/format
inheritance. Its two dimension inputs come through a delegated window
interface; the selected initialization writes internal format code0xC.
These are source preparation roles, not observed dimensions or a D3D/DXGI
format, precision or sRGB identification. The setter conditionally dispatches
resource virtual+0x2C after a descriptor change.

Static type query `0x00B5DB70` returns descriptor `0x00F60EB8`; canonical
constructor `0x00BB0F90` installs table `0x00D473C8`. Its virtual+0x2C entry
`0x00BB3AC0` calculates CPU texture-data sizes, obtains backing memory through
the existing aligned allocator and forwards pointer/size to a resource method.
This narrows the allocation boundary to CPU backing preparation in that
implementation. GPU image creation, upload and sampler colour-space state
are not established by this body. The actual named `backbuffer_placeholder`
lookup accepts the descriptor, but its concrete installed table has not been
observed or proved by the serialized-class/constructor route; this canonical
implementation therefore remains conditional for that resource.

Two further initialization edges do not close the preceding stage-factory gap:
`0x008B07A0` registers parameter handlers, and the+0x108 store in `0x008A82C0`
belongs to its new external-resource wrapper rather than the builder.
The active final-merge factory, input/output colour domains, exposure and
luminance history, and live bloom-chain selection remain open. No runtime
kernel/default change or rendered compatibility follows from this source join.

Private evidence: `local/handoff/drafts/postprocess-registration103/` and
`postprocess-texture-identity104/`. These checks reused exact master instruction
ranges and existing caches; no new Java, original session, GPU test or public
renderer implementation accompanied them.

## Normal effect descriptions and named parameter groups (G373)

The normal host's three conditional payload pairs reach0x00742510. An actual
shared-master decompile plus exact instructions show a serializer adapter:
null destination fails; opening the two-word payload gates a call to destination
virtual+0x40 with the serializer, caller flag and literal1. Normal caller flags
are1,0,0. The payload words' concrete types and these flags' semantic names
remain unresolved. Two later calls pass integer pairs(2,0) and(3,1); these are
not identified exposure, bloom, quality or colour-space enums.

The constructed destination's table0x00CF4938 resolves virtual+0x40 to
0x008AC320. Its actual bounded instructions require PostProcessEffects,
iterate Effect children, read integer id and string name, and create/reuse an
effect object. Optional chain and template attributes follow separate lookup
paths. First-flag virtual+0x30 and lookup-branch virtual+0x48 are observed
calls; reset/removal meanings have not been proved. Child return values are
not checked here, so a host success code does not establish visual application.

Creator0x008A7580 constructs a common0xA4-byte object via0x0087F460 and
registers name/id. It does not choose a different effect class by name. The
constructor installs0x00D0655C; virtual+8 resolves0x00892BC0. A targeted
read-only decompile of that entry returned MISS. The table-authenticated
bounded entry checks Effect then calls0x00892B40. This helper iterates named
ParameterGroup children, resolves each via0x00892AA0 and passes its child
serializer to0x0086AD10. These are actual source dispatch boundaries; the
concrete scalar/colour consumers are now identified below.

Three bounded purchased XML metadata reads match this schema: global effects
has42 children, override2, and the Donington fixture3. The same transition_blur
name has global chain Type4 and fixture Type2. Therefore a global name alone
cannot determine effective route settings. Actual host payload provenance,
overlay order, active effect selection and typed parameter/curve consumers
still need proof. The fixture is not a production route whitelist.

This closes description-to-effect-to-group dispatch, not bloom, exposure,
luminance history, timing units or GPU image/sampler colour domains. Existing
normal grading stays unchanged. No Cargo/GPU/original-window check was needed
for this source-only result; no visual parity or finished postprocess claim.
Private evidence: local/handoff/drafts/postprocess-controller129/,
postprocess-deserializer132/, postprocess-factory133/ and
postprocess-parameters137/. The shared original PE is pinned as in G373.

### Concrete scalar and colour parameter loading

Bounded0x0086AD10 iterates Param children, compares each name with registered
node names, and passes the child's payload to every matching node's virtual+8.
Unknown names produce no write here. Group resolver0x00892AA0 first searches
instantiated groups, then invokes a registered factory and appends its result;
it is not merely a getter.

Reused registration0x00745DC0 joins tintAmount to a scalar node with table
0x00CF2838 and storage parameter+0x24. Its reader0x0086AB10 calls _atof then
stores binary32. tintColour's node uses table0x00CF2844 and parameter+0x28;
reader0x00876BC0 converts four comma/space-delimited integer tokens through
_atol and packs their low bytes in RGBA order. Truncation is not saturation.
Malformed input, locale and exceptional conversion behavior are not a safe
new parser contract.

This closes named XML tint payloads to the storage consumed by the documented
preparation algebra. It does not establish interpolation, effective resource
overlay/selection, clock units or the correct render colour domain. Evidence:
local/handoff/drafts/postprocess-typed-parameters138/. No new decompile was
needed; all retained method windows end at their actual return/padding.


## Resource role order and timeline destinations (G375)

Actual processing callback0x00733500 distinguishes XML chain descriptions from
binary effect descriptions. For binary descriptions it requires the resource's
allocator to equal the owner's TEMPORARY allocator, then compares the resource
role with exact global/global_override strings. Global fills pending+0x84/+0x88
only when empty; other roles fill+0x8C/+0x90 only when empty; global_override
writes+0x94/+0x98. The role callback and later completion callback together prove
fixed application order global -> other -> global_override, subject to their
existing nonnull/query gates. This is independent of resource arrival order.
The second payload word is not established as length; a separate resource field
supplies the trailing-NUL offset.

Both purchased postprocess datasets, ordinary and no-blur, associate effects.xml
with role global and request one extra byte. Neither declares the override file.
Its existence does not prove it loads, and other is not yet proved to be the
track description. Generated track/override requests remain an explicit gap.

The first flag's selected virtual0x008A76A0 requests an effect-registry clear.
Any nonzero effect+0xA0 rejects it with status13 before cleanup; the deserializer
ignores this return and continues parsing. Thus global loading is not proved
an unconditional successful replacement transaction. On admitted clearing the
routine calls effect lifecycle methods, releases backing and clears indices/map.
The semantic owner of the guard field remains unresolved.

Calls0x00895FB0(2,0)/(3,1) select groups by effect ID and pass the second argument
to their virtual+8. The selected ColourBalance group implementation0x00746230
uses byte+0x64 as a one-time registration latch. Its ten named registrations
forward the incoming0/1 as a destination slot to0x0098D1D0. The latter
retains pointers to scalar/packed-colour storage in two slots; it does not read
or reset their values. The apparent receiver helper0x0098CE10 simply returns
the shared registry address. Do not call these operations effect enable/disable,
exposure enums or per-frame interpolation.

The registry's actual writer is the already researched day/night timeline
manager, as documented below. Active effect selection, output GPU colour
domains and exposure history remain open. No renderer,
normal grade or source asset changes accompany these source contracts. Private
evidence: local/handoff/drafts/postprocess-resource-order142/,
postprocess-clear143/ and postprocess-source-slots144/.

### Actual day/night writer, reusing existing clock research

The registry address0x00E85FE0 is the day/night timeline manager already in
[LE_MANS](LE_MANS.md). Existing0x009ACE90/0x009ACFB0 evidence and the actual
0x0090D5A0 runtime branches close this join. The two registered pointers are
destinations, not source values to blend. With keys present, the same sampled
curve writes both destinations: scalar floats directly, bytes with the source
round/clamp rule, booleans with a strict threshold. With no keys it performs
no target write, preserving the XML-loaded values. The valid finite-input
interpolation contract and clock remain those of the existing time-of-day port.

All ten ColourBalance registration names occur in the purchased Le Mans
timeline; attribute occurrence counts are not expanded key counts or evidence
of successful live loading. Static XML values, optional timeline writes and
prepared shader values are distinct stages. This does not identify the active
effect/chain, port GPU colour-domain or establish that the separate timeline
luminance output is the final-merge exposure texture. Private evidence:
local/handoff/drafts/postprocess-timeline145/. No new Java or renderer change.


A bounded follow-up of the actual first-completion calls0x008B0760,
0x0088EEE0 and0x00883DF0 finds group setup/callbacks and a texture-status report,
not a demonstrated default-factory setter. No direct+0x108 store appears in
those selected bodies, but alias escapes and dynamic callbacks prevent proving
the field remains null. Generic fallback stays conditional. A concrete named
texture binding is retained as a future port-to-sampler lead; it does not close
factory or colour-domain selection. Private evidence:
local/handoff/drafts/postprocess-first-completion146/ (G377).

## Shared Type2 race rendering candidate

The ordinary race view and cockpit select the saved global Type2 effects 2 and
3. The candidate overlays one route description where available, otherwise its
parent track description. It leaves the other effect IDs to their current
consumers. This reuses the purchased files for all supported track paths and
handles text and sectioned binary XML. Route-file selection and the mapping from
the port's camera to these slots are explicit integration choices. Spa's saved
interior brightness spells zero as `0.0.0173`; the original numeric reader
accepts its finite decimal prefix, which the port also reads as zero.

The graph combines a quarter-resolution scene, an eighth-resolution bright
pass, two bloom filters and the previous bloom frame. It calculates luminance
from the reduced scene, clamps the requested luminance to the effect's bounds,
and advances the adapted exposure using the previous frame's rate and exposure.
Type2 uses the adapted exposure for softening and the full-resolution scene.
The source SwigMotionBlur programs apply exposure before ColourBlend scales
the scene. The port applies that RGB operation to the full-resolution scene
before mixing softening and adding bloom. The Swig branch downsamples the
same camera's input before motion blur for luminance, bloom and softening.
The blurred scene enters the final merge. ColourBalance follows the merge.
The pause waypoint blends to the saved pause description, with the track
tone-map override selected by source track data and the same fade durations.
Flashback and terminal ColourBalance run after the race pass.

The Le Mans clock samples the saved ColourBalance, bloom and ToneMapFast
curves. The named global handler created by `0xC76620` reads the value at
E5EBE8, registered by `0x5E8B10` with the daynight manager. The writer at
`0x9ACFB0` selects the exterior or head-camera luminance factor. FastLumAdapt
uses that factor to scale its limits before computing exposure. The renderer
initializes the prior 1×1 luminance to (0.5, 0.5, 0.5, 1), and bloom history to
black at one eighth size.
DRIG keeps that luminance seed while the loading screen covers the race view
(`track_grade::Covered`): the scene behind it is still black, and metering it washed
out the first seconds of a race.

Desktop playable races default to Enhanced scene rendering with Type2.
Type2 is also available on Baseline; selecting a graphics preset alone does
not opt out of it. The menu, career and direct launchers use the same race
view. `--no-type2` selects the
authored display path; `--no-tint`, `--no-bloom` and `--no-vignette` suppress
individual effects without replacing the merge. Source values still vary with
camera and time of day; a source value of zero is left at zero. Diagnostic
captures can choose `--grade track` or `--grade authored` explicitly.
A zero motion shutter selects FinalMergeNoBlur. A positive shutter selects
CheapFinalMerge and keeps Bevy motion samples. The camera retains float
headroom to the source final merge. Original MainColourTarget selects an
8- or 10-bit integer path by capability. The Shibuya trace below verifies one
native sRGB path. Original optical blur sampling remains open.

The source renderer selects integer format 0x0C or 0x12 in 0x605CB0.
The format names indexed at 0xBB0F40 from table 0xD47338 identify those
as u8x4 and u10x3u2. The source MainColourTarget therefore stores colour
within the normalized range before sampling. SwigMotionBlur has
`config=in`, inheriting that range before CheapFinalMerge, and MainDS
explicitly writes u8x4. The range test keeps float storage, bounds each
main RGB texel before filtering, and bounds Swig's exposed intermediate.
The exact original transfer and bit-depth rounding remain separate
questions (G385).

Stock shader instruction evidence for the threshold, filters, history mix,
luminance and softening is private under
`local/graphics/source-effects01/programs/`. No original shaders are shipped.

### Source bloom exponent and stable display-pass order

Type2 uses Tone_dsX2 for its threshold pass. The shader takes four
bilinear samples and saturates each normalized channel using the saved
lower and upper thresholds. It applies the saved intensity as an
exponent to each normalized sample, then averages the four. The
BloomFromDsX4 constructor at 0x00747620 registers the intensity at
effect+0x20. The named binding at 0x00747778 and typed float handler at
0x00742790 pass it to c3. The timeline writes the same slot. The prior
port used an averaged threshold multiplied by that scalar.

The actual Vulkan A/A control exposed unstable Type2 output with SMAA.
Both fullscreen systems previously followed Bevy tonemapping without a
relative dependency. They both swap the main view target while recording
commands. The normal Type2 path now explicitly finishes its final merge
before SMAA consumes the scene. Current ordered Shibuya and Donington unit-
intensity pairs match at all tested frames. In Haruna, the nonunit exponent
produces a measurable change and the final executable matches the diagnostic
pixel for pixel. The Le Mans captures exercise the nighttime path. Their
generated opponent fields differ across the formula and executable comparisons,
so the measured pixel differences cannot be attributed to bloom alone. Two
repeats of the final executable used the same model order and differed by at
most one RGB code. [G394](../log/G0394.md) records those runs and
[G396](../log/G0396.md) audits their field.

[G399](../log/G0399.md) repeats the formula comparison on one exact executable
with a fixed complete 16-car field, matching physics, camera, clock and
capture requests. At ticks 1441 and 1443 the source exponent raises mean luma
by 4.22 and 3.97 RGB codes, respectively. Roughly 10.6 percent of pixels
change by more than eight codes. This quantifies the change in Type2 in
these frames. The exact display transfer of the original remains open.

### Replay Balance before SMAA

The saved Flashback Balance grade is active for selected replay phases. It
previously shared the post-process schedule with SMAA without a dependency.
Both operations replace the current view colour, so their order matters.
[G401](../log/G0401.md) puts Balance after tone mapping and RaceMerge and
before SMAA.

At the same active BMW/Shibuya Flashback state and camera pose, the old
authored order changed nearly the entire image on two A/A frames. With the
ordering dependency, all six active authored frames matched across repeats.
Track-grade repeats matched in both measured arms. The resumed views
confirmed that the Balance pass had no active component or draw. Different
resumed camera hashes prevented exact image comparison in that phase.


### Original Shibuya frame on the D3D9 device

The ordinary Hachiko Drift Circuit race exercised this path on a
windowed 1280×1024 pure D3D9 device. The game rendered the scene to a
multisampled surface and resolved it into A2B10G10R10. The same resolved
texture fed the first MainDS pass and Swig motion blur. MainDS built
8-bit A8R8G8B8 luminance inputs. Swig wrote another A2B10G10R10 texture.
The actual CheapFinalMerge draw sampled that Swig output, the eighth-size
A8R8G8B8 BloomMerge output and the quarter-size softening texture. The
final target was the 8-bit swap chain. This race used CheapFinalMerge.
The trace also contains the created FinalMergeNoBlur program.

The call stream reaches the selected successful Present from device
creation without an sRGB sampler or write-state setter, a state block or
a device reset. The [Direct3D 9 defaults](https://learn.microsoft.com/en-us/windows/win32/direct3d9/gamma)
therefore keep both fixed-function conversions off in this capture.
CheapFinalMerge writes its computed graded value directly. Fifteen of
its scalar and colour register components match the saved exterior
parameters read through the port, including the vignette colour and
premultiplied tint.

The scene itself contains authored emissive, track and vehicle shader
families. The sampled opaque programs use submitted texture codes in
their lighting expressions without a generic RGB transfer at the end.
This describes the observed D3D9 path. The relationship between those
source material codes and the port's linear scene, fullscreen output,
other weather or camera states, and visual parity still need matched
evidence. This record does not change the display presets. See [G428](../log/G0428.md).

### Cockpit exposure experiment (G511, row 655)

**Rejected for normal play.** At the Shibuya start the trial turned a small
lift into visible darkening. Washington already looked darker from the
cockpit and the trial left that discrepancy intact. No rendering change
ships with this report.

**Original GRID reference frames required.** The 10% fidelity check is
pending. For each scene, capture the cockpit and close chase views in the
original PC release of Race Driver: GRID (2008), then capture the same two
views in DRIG. Match the car, track position, lighting, time of day and
field of view. Let exposure settle before taking each reference frame.

Compare DRIG cockpit against GRID cockpit and DRIG chase against GRID
chase on the same visible landmarks. The table below only compares
cameras within DRIG. It cannot establish whether either view meets 10%.

#### What the measurements mean

Each number is the median of the differences between matched exterior
patches in two DRIG views, head camera minus close chase. The unit is one
8-bit grayscale level on a 0–255 scale. Positive values mean the patches
appeared brighter through the windscreen. The baseline was `bc4932d1`.
The last column comes from a local experimental build.

| Scene | Tick | Matches | Baseline | Trial |
|---|---:|---:|---:|---:|
| BMW Shibuya 00:19.15 | 1510 | 61 | +30.6 | +2.0 |
| BMW Shibuya start | 502 | 98 | +6.1 | −20.9 |
| BMW Istanbul Park | 502 | 27 | +2.1 | −8.8 |
| BMW Donington | 502 | 55 | +13.5 | +0.8 |
| BMW Washington | 502 | 35 | −43.2 | −43.2 |
| DBR9 Le Mans day | 502 | 28 | −10.1 | −10.1 |
| DBR9 Le Mans night | 502 | 60 | +10.7 | +6.4 |

For the Shibuya start the signed difference shifted by −27.0 levels and
the absolute gap grew from 6.1 to 20.9. At 00:19.15 the same change reduced
the gap from 30.6 to 2.0. Neither result measures error against GRID (2008).
There are no matched original-game frames in this experiment. Dividing by
255 would measure a fraction of the display range, not a percentage error
against the original. The owner's 10% fidelity target remains unverified.

The comparison used macOS 15.7.7 on Apple silicon, Metal, Enhanced, offscreen
1512×945 with Type2 and no upscaler. The car pose and velocity at each tick
matched across the three captures. OpenCV 4.12 SIFT matches between the
baseline cameras were filtered by a partial affine fit, local correlation
above 0.62 and at most one sample per 26-pixel cell. The same 13×13 patch
centres were used for the trial. Perspective, visibility and view-dependent
reflections differ. A single tick cannot establish behaviour over a lap.

#### What the trial changed

Type2 meters the whole scene including the roof, pillars and dashboard.
The cockpit profile can also apply gain to dark pixels that the chase
profile protects with a threshold. Simply using the chase profile inside
the car raised the sampled Shibuya gain from 3.12 to 6.51 in [G510](../log/G0510.md).

The trial gave extra weight to two upper-middle blocks of the existing
4×4 reduction, limited the boost when only the exterior protected dark
pixels and discarded stale excess gain on a camera cut. It kept the saved
profiles and sampled timeline. A fixed one-third forward weight still
left +23.2 at Shibuya tick 1510. Weighting by profile improved that scene
but failed at the start. A fixed screen region can include different
amounts of cabin, sky and signage as the seat, field of view and road change.

#### Before trying another correction

1. Capture the original PC game and DRIG at the same landmarks, time,
   camera and field of view. Start with both Shibuya scenes and Washington.
   Capture steady views and the transition separately.
2. Compare each camera with its original counterpart. Also compare the
   original and DRIG changes between cameras. Preserve any genuine glass
   attenuation. Record the reference brightness, transfer function,
   aggregation and handling of near-black references before evaluating
   the 10% target. Keep absolute differences for dark patches.
3. Isolate cabin coverage, glass transmission, threshold response, bloom
   and adaptation history. Check the same scenes on Windows and macOS
   without upscaling before testing DLSS and MetalFX. The shared Type2
   path makes Windows relevant. The Windows result is unknown.

#### Repeat the baseline capture

Use a developer build and private data directories. For each pass, write
either `current_camera = chase_close` or `current_camera = head-cam` to
`camera.ini` there. Set `GRID_AUDIO=off`, `GRID_AUTOPILOT=1`,
`GRID_AI_SEED=0x5eed`, `GRID_SERIES_SEED=3875819323` and
`GRID_TICK_INTERPOLATION=0`. Use the same race and version of the data.

```text
grid-app --game-root <GRID> --data-dir <private-dir> --settings settings/race-shibuya.ini --car bmw --drive-ticks 1510 --render <out.png> --render-fixed-step --graphics enhanced --resolution 1512x945 --grade track --motion-shutter 0.05
```

Check the final pose and lap time, active Type2 graph and absence of shader
errors. Compare the same buildings, vehicles and barriers through the glass
at normal size. Do not compare whole-frame averages. Repeat at tick 502
and with other weather and lighting. For night at Le Mans use
`settings/le-mans-24.ini`, car `dbr` and `GRID_RACE_CLOCK_AHEAD=265`.
This samples night and does not test the entire cycle.

For the camera cut, start in `bonnet`, then repeat from `head-cam`.
At 502 ticks replace `--render-fixed-step` with
`--render-fps 60 --input device=keyboard --window-transitions 384:C`.
Set `GRID_DIAGNOSTIC_TYPE2_HISTORY_PATH` to a new file and
`GRID_DIAGNOSTIC_TYPE2_HISTORY_ROWS=462`. Check the first head frame and
return to chase. Ignore incomplete GPU readback records. Repeat on Windows
with the same source revision, then compare the playable upscalers separately.
